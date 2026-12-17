//! A joined maker leaving a drawing in a Library (Spec W §3.7a): the authority's half of `UploadPurpose::Leave`.
//!
//! The body comes up as any upload does, under the same buckets, caps and strikes. It is judged, the maker's game is
//! asked to sign a fresh challenge, and the signature that answers it is served at the end of a tick: the drawing is
//! held back, the world is saved, and only then is it on the shelf and the maker told so. A save that changes nothing
//! withdraws it and takes back the mark's row with it. One upload token buys at most one save, and the whole server's shelves save
//! at most once in `SHELF_SAVE_TICKS`: a signed drawing waits its turn for as long as that takes.

use super::super::super::HostedServer;
use super::super::{Leaving, PROVE_TICKS};
use super::UploadRefusal;
use crate::hosted_server::plan_body::Who;
use crate::plan_file::Admitted;
use crate::plan_upload_wire::PlanUploadDown;
use crate::works::library_shelf::{self, proof, Library, ShelfRefusal};
use crate::works_wire::WorkTarget;

impl HostedServer {
    /// May joiner `i` leave anything on the shelf at `plaque`: signed in, its window standing, in a world its server saves?
    pub(super) fn may_leave_here(&self, i: usize, plaque: [i32; 3]) -> Result<(), UploadRefusal> {
        if self.server.players.get(i).is_none_or(|sp| sp.verified_pubkey.is_none()) {
            return Err(UploadRefusal::SignIn);
        }
        if !self.saves_its_own_world() {
            return Err(UploadRefusal::NoUploads);
        }
        if !self.work_view_stands(i, WorkTarget::Shelf(plaque)) {
            return Err(UploadRefusal::OutOfReach);
        }
        Ok(())
    }

    fn shelf_says(&mut self, i: usize, seq: u32, why: ShelfRefusal) {
        self.upload_none(i, seq, UploadRefusal::Shelf, why.to_wire());
    }

    /// Who is leaving and where, read now, or why not.
    fn leaver(&self, i: usize, plaque: [i32; 3]) -> Result<([u8; 32], Library), (UploadRefusal, u8)> {
        self.may_leave_here(i, plaque).map_err(|why| (why, 0))?;
        let persona = self.server.players.get(i).and_then(|sp| sp.verified_pubkey).ok_or((UploadRefusal::SignIn, 0))?;
        let library = self.library_at(plaque).ok_or((UploadRefusal::Shelf, ShelfRefusal::NoLibrary.to_wire()))?;
        Ok((persona, library))
    }

    fn refuses_drawing(&mut self, admitted: &Admitted) -> bool {
        let path = crate::refused_marks::path(&crate::save::world_dir(&self.server.world_name));
        crate::plan_file::ancestry_refused(&self.server.world, admitted, self.plan_uploads.refused.now(&path))
    }

    /// The body of upload `seq` is in: judge it, then ask its maker's game for proof.
    pub(super) fn ask_for_proof(&mut self, i: usize, seq: u32, who: Who, plaque: [i32; 3], mut admitted: Admitted, now: u64) {
        let (persona, library) = match self.leaver(i, plaque) {
            Ok(found) => found,
            Err((why, detail)) => return self.upload_none(i, seq, why, detail),
        };
        if self.refuses_drawing(&admitted) {
            return self.upload_none(i, seq, UploadRefusal::RefusedMark, 0);
        }
        // 2026-12 security review (A4): a drawing left in a Library is a Plan brought in from outside, so the server's
        // plans-from-outside policy decides, as for a joiner's auto-build (a design this world already keeps is not from outside).
        if !self.server.plans_from_outside.admits(self.outside_who(i)) && !self.design_kept_here(&admitted.plan) {
            return self.upload_none(i, seq, UploadRefusal::RefusedMark, self.outside_detail());
        }
        if !library_shelf::limits::mark_has_room(&self.server.world, &admitted) {
            return self.shelf_says(i, seq, ShelfRefusal::MarksFull);
        }
        // The body came in the form every copy has. Its sender says it is their own, and the signature decides.
        admitted.plan.is_master = true;
        let reserved = crate::plan_wash::encoded_len(&admitted.plan) as usize;
        if self.plan_uploads.charged().saturating_add(reserved) > super::HOST_UPLOAD_BYTES {
            return self.upload_none(i, seq, UploadRefusal::Busy, 0);
        }
        let proof = match proof::ask_to_leave(&mut self.server.world, &self.server.ecs, &library, &admitted.plan, persona) {
            Ok(proof) => proof,
            Err(why) => return self.shelf_says(i, seq, why),
        };
        let sent = self.upload_reply(i, &PlanUploadDown::Challenge { seq, proof });
        if let Some(seat) = self.plan_uploads.seats.get_mut(&i).filter(|_| sent) {
            seat.leaving = Some(Leaving { seq, who, plaque, admitted, proof, sig: None, reserved, at: now });
        }
    }

    /// The end of a tick: forget challenges nobody answered, then serve the oldest answer, once a shelf may save again.
    pub(super) fn tick_leaving(&mut self, now: u64) {
        let late: Vec<(usize, u32)> = self
            .plan_uploads
            .seats
            .iter_mut()
            .filter_map(|(&i, seat)| {
                let l = seat.leaving.as_ref().filter(|l| l.sig.is_none() && now.saturating_sub(l.at) > PROVE_TICKS)?;
                let seq = l.seq;
                seat.leaving = None;
                Some((i, seq))
            })
            .collect();
        for (i, seq) in late {
            self.shelf_says(i, seq, ShelfRefusal::Stale);
        }
        if !self.plan_uploads.shelf_may_save(now) {
            return;
        }
        let next = self
            .plan_uploads
            .seats
            .iter()
            .filter_map(|(&i, seat)| seat.leaving.as_ref().filter(|l| l.sig.is_some()).map(|l| (l.at, i)))
            .min();
        let Some((_, i)) = next else { return };
        let Some(l) = self.plan_uploads.seats.get_mut(&i).and_then(|seat| seat.leaving.take()) else { return };
        let here = self.server.players.get(i).map(|sp| Who { attach_gen: sp.attach_gen, life: sp.respawns });
        if here != Some(l.who) {
            return; // its connection or life ended: dropped without a word
        }
        let seq = l.seq;
        match self.leave_drawing(i, l) {
            Ok(()) => {
                self.upload_reply(i, &PlanUploadDown::Taken { seq });
            }
            Err((why, detail)) => self.upload_none(i, seq, why, detail),
        }
    }

    /// Check the answer, take the drawing, save the world, and put the drawing on the shelf.
    fn leave_drawing(&mut self, i: usize, l: Leaving) -> Result<(), (UploadRefusal, u8)> {
        let no = |why: ShelfRefusal| (UploadRefusal::Shelf, why.to_wire());
        if self.upload_not_now(i) {
            return Err((UploadRefusal::NotNow, 0));
        }
        let (persona, library) = self.leaver(i, l.plaque)?;
        if self.refuses_drawing(&l.admitted) {
            return Err((UploadRefusal::RefusedMark, 0));
        }
        let Leaving { admitted, proof: p, sig: Some(sig), .. } = l else { return Err(no(ShelfRefusal::Stale)) };
        let world = &mut self.server.world;
        // The mark's row goes in only for a signature that checks out, and comes out again if the drawing does not stay.
        let before = world.plan_tables.marks.get(&p.mark).cloned();
        if crate::plan_mark::verify_shelf(&p, &sig) {
            library_shelf::limits::merge_mark_row(world, &admitted).map_err(no)?;
        }
        let outcome = match proof::leave(world, &self.server.ecs, &library, &admitted.plan, persona, &p.nonce, &sig) {
            Ok(left) => {
                let began = std::time::Instant::now();
                let saved = self.server.save_landed();
                self.plan_uploads.shelf_saved(self.server_tick, began.elapsed());
                if let Err(why) = saved {
                    log::error!("A drawing was not left in its Library: the world was not saved: {why}");
                    library_shelf::withdraw(&mut self.server.world, left);
                    ShelfRefusal::NotSaved
                } else {
                    library_shelf::settle(&mut self.server.world, left);
                    return Ok(());
                }
            }
            Err(why) => why,
        };
        match before {
            Some(row) => self.server.world.plan_tables.marks.insert(p.mark, row),
            None => self.server.world.plan_tables.marks.remove(&p.mark),
        };
        Err(no(outcome))
    }
}
