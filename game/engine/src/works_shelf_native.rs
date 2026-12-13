//! The half of the shelf's window the browser has none of: leaving and taking down on this computer, and everything a
//! joined seat does.

use crate::plan_copy::CopyRefusal;
use crate::works::library_shelf::{self, proof, Library, ShelfRefusal};
use crate::works_shelf_client as maker;
use crate::works_shelf_ui::{Copies, ShelfOutcome, View};
use crate::works_wire::{WorkBody, WorkItemOp};
use crate::GameState;

impl GameState {
    /// Local seat `pidx` leaves the Master in bag slot `at` on this world's own shelf: proved, saved, and only then there.
    pub(super) fn leave_drawing_here(&mut self, pidx: usize, library: &Library, at: usize) -> Result<(), ShelfRefusal> {
        let owner = crate::plan_tables::seat_owner(pidx);
        let crate::persona_store::Owner::Persona(persona) = owner else { return Err(ShelfRefusal::NotYours) };
        let root = crate::data_dir::data_root();
        let plan = maker::plan_at(&self.players[pidx], at).cloned().ok_or(ShelfRefusal::NotKeepable)?;
        let admitted = maker::admitted_here(&plan, &self.world.plan_tables, &root, persona)?;
        let key = plan.mark.ok_or(ShelfRefusal::NoMark)?;
        let path = self.refused_marks_path();
        if crate::plan_file::ancestry_refused(&self.world, &admitted, self.refused_marks.now(&path)) {
            return Err(ShelfRefusal::NotKeepable);
        }
        let before = self.world.plan_tables.marks.get(&key).cloned();
        if !crate::plan_file::merge_mark_row(&mut self.world, &admitted) {
            return Err(ShelfRefusal::WorldFull);
        }
        let why = match proof::leave_as_local_seat(&mut self.world, &self.ecs, library, &root, owner, &plan) {
            Ok(left) => {
                if self.save_live_world().is_ok() {
                    library_shelf::settle(&mut self.world, left);
                    return Ok(());
                }
                library_shelf::withdraw(&mut self.world, left);
                ShelfRefusal::NotSaved
            }
            Err(why) => why,
        };
        match before {
            Some(row) => self.world.plan_tables.marks.insert(key, row),
            None => self.world.plan_tables.marks.remove(&key),
        };
        Err(why)
    }

    /// This world's owner takes the drawing of `design` down. What to tell them.
    pub(super) fn take_drawing_down_here(&mut self, library: &Library, design: &[u8; 32]) -> &'static str {
        match library_shelf::take_down(&mut self.world, library.at, design, library_shelf::Remover::Owner) {
            Err(why) => why.words(),
            Ok(taken) => match self.save_live_world() {
                Ok(()) => maker::TAKEN_DOWN,
                Err(_) => {
                    library_shelf::put_back(&mut self.world, taken);
                    library_shelf::STILL_HERE
                }
            },
        }
    }

    /// Draw joined seat 0's shelf window at `plaque`, if the server has sent its body. `false`: nothing to draw yet.
    pub(crate) fn draw_joined_shelf(&mut self, plaque: [i32; 3], viewport: &crate::screen::ViewportRect) -> bool {
        let Some(rc) = self.remote_client.as_ref() else { return false };
        let (Some(WorkBody::Shelf(shelf)), Some((opening, offer))) = (rc.work_body().cloned(), rc.work_opening_offer()) else { return false };
        let strict = rc.inventory_mode == crate::action_identity::InventoryMode::Strict;
        let ready = rc.personal_ready() && !rc.pack_request_pending();
        let reading = rc.plan_read().reading_drawing().or(self.works_windows.shelf.copying.filter(|_| self.plan_takes.taking_at() == Some(plaque)));
        let stopped = rc.plan_read().stopped_at(plaque).map(|why| why.words()).filter(|w| !w.is_empty());
        let copies = match reading {
            _ if strict => Copies::None,
            Some(design) => Copies::Taking(design),
            None if !ready => Copies::Offered { blocked: Some(crate::works_join_game::WAITING) },
            None => Copies::Offered { blocked: self.copy_blocked(0, shelf.free) },
        };
        let desk = &mut self.works_windows.shelf;
        let own = if shelf.may_leave {
            desk.own(&self.players[0], &crate::data_dir::data_root(), crate::plan_tables::seat_owner(0))
        } else {
            Vec::new()
        };
        let view = View { shelf: &shelf, copies, said: desk.said.or(stopped), own: &own, leaving: desk.leaving.is_some() };
        match crate::works_shelf_ui::draw(&self.renderer.egui.ctx, viewport, 0, &view) {
            ShelfOutcome::InProgress => {}
            ShelfOutcome::Closed => self.close_joined_work(0),
            ShelfOutcome::Copy(at) => {
                if let Some(row) = shelf.rows.as_slice().get(at) {
                    self.press_shelf_copy(plaque, row.design);
                }
            }
            ShelfOutcome::Leave(slot) => self.works_windows.shelf.said = self.press_leave(plaque, slot).err(),
            ShelfOutcome::TakeDown(at) => {
                self.works_windows.shelf.said = None;
                if let Ok(slot) = u8::try_from(at) {
                    self.send_work_op(0, plaque, opening, WorkItemOp::TakeDown { offer, slot });
                }
            }
        }
        true
    }

    /// Joined seat 0 asks for a copy of the drawing of `design`: the read opens now, and the take follows as a plaque
    /// copy's does (`plan_take_frame`).
    pub(crate) fn press_shelf_copy(&mut self, plaque: [i32; 3], design: [u8; 32]) {
        let opening = self.players[0].plaque_opening;
        self.works_windows.shelf.said = None;
        self.works_windows.shelf.copying = Some(design);
        if let Some(rc) = self.remote_client.as_mut() {
            rc.open_plan_read_in(plaque, Some(design), crate::signet::native_signer::generation(), opening);
        }
    }

    /// Joined seat 0 presses "Leave it here" on the Master in bag slot `at`: its body goes up.
    pub(crate) fn press_leave(&mut self, plaque: [i32; 3], at: usize) -> Result<(), &'static str> {
        if self.works_windows.shelf.leaving.is_some() {
            return Ok(());
        }
        let crate::persona_store::Owner::Persona(persona) = crate::plan_tables::seat_owner(0) else {
            return Err(library_shelf::view::SIGN_IN_TO_LEAVE);
        };
        let plan = maker::plan_at(&self.players[0], at).ok_or(CopyRefusal::LookAgain.words())?;
        let rc = self.remote_client.as_mut().ok_or(crate::plan_upload_wire::UploadRefusal::NotNow.words())?;
        let root = crate::data_dir::data_root();
        let leaving = maker::send_drawing(rc, plaque, plan, &self.world.plan_tables, &root, persona, crate::signet::native_signer::generation())?;
        self.works_windows.shelf.leaving = Some(leaving);
        Ok(())
    }

    /// Each frame, before the Plan Build panel's: the drawing joined seat 0 is leaving ([`maker::leaving_frame`]).
    pub(crate) fn joined_shelf_frame(&mut self) {
        if self.works_windows.shelf.leaving.is_none() {
            return;
        }
        let Some(rc) = self.remote_client.as_mut() else {
            self.works_windows.shelf.leaving = None;
            return;
        };
        let window = self.players.first().and_then(|p| p.copy_window());
        let open = self.works_windows.shelf.leaving.is_some_and(|l| window == Some(l.plaque));
        if let Some(said) = maker::leaving_frame(&mut self.works_windows.shelf.leaving, rc, open, &crate::data_dir::data_root()) {
            if open {
                self.works_windows.shelf.said = Some(said);
            } else {
                self.shelf_toast(said);
            }
        }
    }
}
