//! Tier 3 S6b-2 (Agent 2a) — judging and serving a joined seat's auto-build (plan final §4.3, §4.4, §5.1, §6,
//! §R.1, §R.2 host side, §R.4b to e, §R.5b). Native only.
//!
//! **Judge** ([`HostedServer::judge_build`], at admission and again at the press): the seat may act and is a
//! signed-in persona the author table can record; the anchor within the edit reach with the server copy's item at
//! `hotbar_slot`; the refused-marks list (own mark, carried ancestors and this world's row's ancestors, read now);
//! the keep's admission; the footprint and plaque column within the world (before any arithmetic that could wrap);
//! the placement (`PlacementRule::Flat`, every present body); the play mode and the stamp's own Plot rule on every
//! footprint column and the plaque column, in Creative too; then the quote (empty in Creative), with the mode it
//! was read under.
//!
//! **Serve** ([`HostedServer::serve_plan_build`]): Strict is `NotHere`; `NotNow` as at the head; the offer is spent
//! and must match the press in every field and the mode; `SignInToBuild`, `NoRoomForBuilder` and an unsaveable
//! record (`NotNow`) are asked before any debit; `TooManyBuilds`; the whole judge again (a change since `Ready` is
//! `LookAgain`, and so is a quote that is no longer the one shown); in Survival the probe (`fold_probe`) and the
//! raw-first lock; then the commit with nothing in between, and the numbered outcome.

use super::super::HostedServer;
use super::{BuildOffer, BUILD_OFFER_TICKS};
use crate::item_actions::ItemNote;
use crate::plan::{PlacementCheck, PlacementRule};
use crate::plan_upload_wire::{UploadPurpose, UploadRefusal};
use crate::protocol;

/// Unfinished builds one key may have started in this world (the `TooManyBuilds` toast says "two": change both).
pub(crate) const BUILDS_PER_KEY: usize = 2;

/// `UploadRefusal::Placement`'s detail byte, one per placement refusal (Agent 3 renders the words).
pub(crate) fn placement_detail(check: PlacementCheck) -> u8 {
    match check {
        PlacementCheck::Valid => 0,
        PlacementCheck::VolumeOccupied => 1,
        PlacementCheck::NotFlat => 2,
        PlacementCheck::PlayerInside => 3,
        PlacementCheck::ChunksMissing => 4,
        PlacementCheck::BuildUnderway => 5,
    }
}

/// The detail byte for a build that would leave the world's height (no `PlacementCheck` names it).
pub(crate) const OUT_OF_WORLD: u8 = 6;

#[cfg(test)]
thread_local! {
    /// Test only: an answer the judge gives instead of judging (the ingress tests that need an offer without a
    /// world to judge it in). `None`: the real judge.
    pub(crate) static JUDGE_READY: std::cell::RefCell<Option<Vec<(u16, u32)>>> = const { std::cell::RefCell::new(None) };
}

/// The judge's answer: the quote's rows and the mode read once with it.
type Judged = (Vec<(u16, u32)>, bool);

impl HostedServer {
    /// §4.3 — judge a Build of `admitted` at `anchor`, turned `rot`, for slot `i` holding `hotbar_slot`. Holds
    /// nothing and changes nothing.
    pub(super) fn judge_build(&mut self, i: usize, anchor: [i32; 3], rot: u8, hotbar_slot: u8, admitted: &crate::plan_file::Admitted) -> Result<Judged, (UploadRefusal, u8)> {
        #[cfg(test)]
        if let Some(rows) = JUDGE_READY.with(|r| r.borrow().clone()) {
            return Ok((rows, self.server.play_mode.is_creative()));
        }
        let none = |why| Err((why, 0));
        // Step 1: the head's step-3 and step-4 rechecks.
        if self.upload_not_now(i) {
            return none(UploadRefusal::NotNow);
        }
        let Some(key) = self.build_key(i) else { return none(UploadRefusal::SignIn) };
        if !self.server.world.authors.can_record(&key) {
            return none(UploadRefusal::NoRoomForBuilder);
        }
        // 2026-12 security review (A4): the host's `plans_from_outside` (decision 11). A design this world
        // already keeps behind a plaque is not from outside (a copy taken here); any other needs the policy's yes.
        // Refused with the words a refused mark gets ("This world doesn't take that Plan."): no new wire code. On a
        // dedicated server the detail says its operator has not opened it to Plans from outside (final review, L8).
        if !self.server.plans_from_outside.admits(self.outside_who(i)) && !self.design_kept_here(&admitted.plan) {
            return Err((UploadRefusal::RefusedMark, self.outside_detail()));
        }
        // Step 2: the edit rule's reach, the anchor bounded first.
        if rot > 3 || hotbar_slot > 8 {
            return none(UploadRefusal::Malformed);
        }
        if !self.anchor_in_reach(i, anchor, hotbar_slot) {
            return none(UploadRefusal::OutOfReach);
        }
        // Step 3: refused marks, read now.
        let path = crate::refused_marks::path(&crate::save::world_dir(&self.server.world_name));
        let refused = self.plan_uploads.refused.now(&path).clone();
        if crate::plan_file::ancestry_refused(&self.server.world, admitted, &refused) {
            return none(UploadRefusal::RefusedMark);
        }
        // Step 4: the keep.
        let plan = &admitted.plan;
        match crate::plan_keep::would_fit(&self.server.world, &self.server.ecs, plan) {
            Ok(()) => {}
            Err(crate::plan_keep::KeepRefusal::KeepFull) => return none(UploadRefusal::KeepFull),
            Err(crate::plan_keep::KeepRefusal::DesignTooLong) => return none(UploadRefusal::DesignTooLong),
        }
        // §4.2: the footprint and the plaque column, before any arithmetic that could wrap.
        let a = (anchor[0], anchor[1], anchor[2]);
        let Some(columns) = crate::plan::footprint_columns(plan, a, rot) else { return none(UploadRefusal::Malformed) };
        let Some(plaque) = crate::plan::plaque_columns(plan, a, rot) else { return none(UploadRefusal::Malformed) };
        let top = a.1.checked_add(1).and_then(|y| y.checked_add(i32::from(plan.height)));
        if a.1 < 0 || top.is_none_or(|t| t > crate::world::WORLD_HEIGHT) || *plaque.heights.end() >= crate::world::WORLD_HEIGHT {
            return Err((UploadRefusal::Placement, OUT_OF_WORLD));
        }
        // Step 5: the placement, with every present body.
        let bodies: Vec<(i32, i32, i32)> = self
            .server
            .players
            .iter()
            .filter(|sp| sp.is_present_and_alive())
            .map(|sp| {
                let p = sp.player.pos;
                (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
            })
            .collect();
        let check = crate::plan::validate_placement_for(&self.server.world, &self.server.registry, plan, a, rot, &bodies, PlacementRule::Flat);
        if check != PlacementCheck::Valid {
            return Err((UploadRefusal::Placement, placement_detail(check)));
        }
        // Step 6: the play mode, then the stamp's own Plot rule on every footprint column and the plaque column
        // (in Creative too, §R.4d).
        if !self.server.play_mode.can_edit_world() {
            return none(UploadRefusal::ForeignPlot);
        }
        let world = &self.server.world;
        if columns.iter().chain(std::iter::once(&plaque.column)).any(|&(x, z)| crate::plan::stamp_plot_refuses(world, x, z, &key)) {
            return none(UploadRefusal::ForeignPlot);
        }
        // Step 7: the quote, with the mode read once (§R.4b).
        let creative = self.server.play_mode.is_creative();
        let rows = if creative {
            Vec::new()
        } else {
            crate::plan::quote_rows(&crate::places::paid_cells_for(world, plan, a, rot, PlacementRule::Flat))
        };
        Ok((rows, creative))
    }

    /// The detail of a refusal by `plans_from_outside`: on a dedicated server (no host seat), that its operator
    /// has not opened it to Plans from outside ([`crate::plan_upload_wire::OUTSIDE_CLOSED`]); elsewhere none.
    pub(super) fn outside_detail(&self) -> u8 {
        if self.num_local_players == 0 { crate::plan_upload_wire::OUTSIDE_CLOSED } else { 0 }
    }

    /// A4 — joined slot `i` as `plans_from_outside` sees it: never the host or a seat on its computer; its tier in
    /// the host's book when this server has a host seat (a home host's seat 0), else none (a dedicated server).
    pub(super) fn outside_who(&self, i: usize) -> crate::plans_from_outside::Who {
        let contact = (self.num_local_players > 0)
            .then(|| self.server.players.get(i).and_then(|sp| sp.verified_pubkey))
            .flatten()
            .and_then(|pk| self.server.players.first().map(|host| host.tier_of(&pk)));
        crate::plans_from_outside::Who { host: false, local_seat: i < self.num_local_players, contact }
    }

    /// A4 — whether this world keeps `plan`'s design behind a plaque (so a copy of it was taken here, not brought in).
    /// Reads the kept bodies, as `plan_keep::counted_as` does; asked only for a Build the policy would refuse.
    /// Fix round 2 (R1-L6): the kept designs are read once per change of the keep (`PlanKeep::revision`), so a
    /// joiner repeating refused uploads no longer has every kept body decoded on the tick each time.
    pub(super) fn design_kept_here(&mut self, plan: &crate::plan::PlanData) -> bool {
        let keep = &self.server.world.plan_keep;
        if !keep.keeps() {
            return false;
        }
        // Keyed by the revision and the bound markers both, so a keep replaced by another world's (whose
        // revision count may happen to match) is read again.
        let revision = keep.revision();
        let markers: std::collections::BTreeSet<[u8; 32]> = keep.bindings().map(|(_, binding)| binding.marker).collect();
        if self.kept_designs.as_ref().is_none_or(|k| k.revision != revision || k.markers != markers) {
            let designs = markers
                .iter()
                .filter_map(|marker| {
                    keep.stored(marker)
                        .and_then(|b| crate::plan_copy::checked(b, *marker))
                        .map(|body| crate::plan_wash::design_hash(&body))
                })
                .collect();
            self.kept_designs = Some(crate::hosted_server::KeptDesigns { revision, markers, designs });
        }
        let design = crate::plan_wash::design_hash(plan);
        self.kept_designs.as_ref().is_some_and(|k| k.designs.contains(&design))
    }

    /// The author key a joined build records: slot `i`'s verified persona (`None`: a guest).
    fn build_key(&self, i: usize) -> Option<crate::authorship::AuthorKey> {
        let pk = self.server.players.get(i)?.verified_pubkey?;
        Some(crate::authorship::AuthorKey::Npub(super::super::pubkey_to_npub(&pk)))
    }

    /// §4.4 — slot `i`'s `PlanBuild` (request `seq`). Always answered; one call judges and commits.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn serve_plan_build(&mut self, i: usize, seq: u32, upload_seq: u32, anchor: [i32; 3], rot: u8, marker: [u8; 32], hotbar_slot: u8, quote: [u8; 32]) {
        match self.judge_plan_build(i, upload_seq, anchor, rot, marker, hotbar_slot, quote) {
            Ok((offer, key)) => self.commit_plan_build(i, seq, offer, key),
            Err(note) => self.refuse_item_action(i, seq, note),
        }
    }

    /// §4.4 steps 1 to 6.
    #[allow(clippy::too_many_arguments)]
    fn judge_plan_build(&mut self, i: usize, upload_seq: u32, anchor: [i32; 3], rot: u8, marker: [u8; 32], hotbar_slot: u8, quote: [u8; 32]) -> Result<(BuildOffer, crate::authorship::AuthorKey), ItemNote> {
        // Step 1.
        if self.strict_slot(i) {
            return Err(ItemNote::NotHere);
        }
        if self.upload_not_now(i) {
            return Err(ItemNote::NotNow);
        }
        // Step 2: the offer is spent here, whatever follows.
        let offer = self.take_build_offer(i).ok_or(ItemNote::LookAgain)?;
        let who = self.server.players.get(i).map(|sp| super::super::plan_body::Who { attach_gen: sp.attach_gen, life: sp.respawns });
        if who != Some(offer.who)
            || offer.upload_seq != upload_seq
            || offer.purpose != (UploadPurpose::Build { anchor, rot, hotbar_slot })
            || offer.marker != marker
            || offer.quote != quote
            || self.server.play_mode.is_creative() != offer.creative
            || self.server_tick.saturating_sub(offer.at) > BUILD_OFFER_TICKS
        {
            return Err(ItemNote::LookAgain);
        }
        // Step 3: before any debit.
        let key = self.build_key(i).ok_or(ItemNote::SignInToBuild)?;
        if !self.server.world.authors.can_record(&key) {
            return Err(ItemNote::NoRoomForBuilder);
        }
        if self.server.joiner_slot(i).is_err() {
            return Err(ItemNote::NotNow); // §R.2 (a): the record could not be saved after the debit
        }
        // Step 4.
        let world = &self.server.world;
        let started = world.construction_anchors.keys().filter(|&&at| world.authors.starter(at) == Some(&key)).count();
        if started >= BUILDS_PER_KEY {
            return Err(ItemNote::TooManyBuilds);
        }
        // The 2026-12 security review: the world's sites together stay within what the restore keeps. No note of
        // its own (the wire is unchanged): "Try again in a moment", once a site has finished.
        if !crate::plan::sites_have_room(world, offer.plan.cells.len()) {
            return Err(ItemNote::InAMoment);
        }
        // Step 5: the whole judge again, under this borrow.
        let admitted = crate::plan_file::Admitted { plan: offer.plan.clone(), mark: offer.mark, ancestors: offer.ancestors.clone() };
        let (rows, creative) = self.judge_build(i, anchor, rot, hotbar_slot, &admitted).map_err(|_| ItemNote::LookAgain)?;
        if creative != offer.creative || crate::plan_upload_wire::quote_digest(&rows) != quote {
            return Err(ItemNote::LookAgain);
        }
        // Step 6 (§R.1): the lock first on a probe, every waiting event folded after it.
        if !creative && crate::window_events::fold_probe(&self.server.players[i], &rows).is_err() {
            return Err(ItemNote::NeedsMaterials);
        }
        Ok((BuildOffer { rows, ..offer }, key))
    }

    /// §4.4 step 7 and 8, §5.1 with §R.1: nothing in between. The raw copy is debited first (the host's earliest
    /// write), `LockMaterials` is numbered for the client, then the anchor, its starter and its crew.
    fn commit_plan_build(&mut self, i: usize, seq: u32, offer: BuildOffer, key: crate::authorship::AuthorKey) {
        let UploadPurpose::Build { anchor, rot, .. } = offer.purpose else { return self.refuse_item_action(i, seq, ItemNote::LookAgain) };
        let a = (anchor[0], anchor[1], anchor[2]);
        let now = self.server.tick_counter;
        let (locked, n) = if offer.creative {
            (Vec::new(), 0)
        } else {
            let sp = &mut self.server.players[i];
            let Ok(locked) = crate::plan::lock_rows(&offer.rows, &mut sp.inventory) else {
                // The probe proved it; a short lock here is a bug, refused with nothing taken.
                log::error!("joined build: the lock fell short after its probe on slot {i}");
                return self.refuse_item_action(i, seq, ItemNote::NeedsMaterials);
            };
            let n = crate::window_events::queue(sp, crate::window_events::WindowEvent::LockMaterials { rows: offer.rows.clone() }, now);
            // §R.2 (b): until a record captured after this debit is published, a save that cannot capture this
            // seat stops before its commit.
            sp.lock_unsaved.set(true);
            (locked, n)
        };
        // Plan final §5.1 step 4, §7.4 — the offer's verified mark and ancestors join this world's row within the cap
        // (`merge_mark_row`: inserted or extended, never shrunk), before the anchor binds its plaque to it. No maker
        // row: a build never credits the uploader.
        // A row this world could not write (the table filled since the quote, or the key is bound to another
        // design) leaves the Plan unmarked, so the plaque never names an unwritten or foreign row (review major 3).
        let mut plan = offer.plan;
        if offer.mark.is_some() {
            let admitted = crate::plan_file::Admitted { plan: plan.clone(), mark: offer.mark, ancestors: offer.ancestors.clone() };
            if !crate::plan_file::merge_mark_row(&mut self.server.world, &admitted) {
                plan.mark = None;
            }
        }
        crate::plan::insert_build(&mut self.server.world, plan, rot, a, locked, offer.creative);
        self.server.world.authors.set_starter(a, Some(&key));
        crate::places::crews::grant_after_start(&mut self.server.world, a, Some(&key));
        self.send_item_outcome(
            i,
            &protocol::ItemActionOutcomePacket {
                seq,
                accepted: true,
                consume_held: 0,
                note: ItemNote::None.to_wire(),
                window_event: n,
                wear_held: false,
                bite_after: 0,
            },
        );
    }
}
