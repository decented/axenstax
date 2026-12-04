//! Tier 3 S6a (decision 10) — the client's half of the plaque window: what it offers a seat, the copy
//! taken through it (the pointer, the seat's own controller A), the back press that closes it, and the
//! pad it claims from the press-A-to-join rule. The rule itself is `plan_copy::take_local`.
//!
//! The window is drawn by `plan_ui::show_plaque_dialog`; a joined seat gets the small window
//! (`plan_ui::show_joined_plaque_window`) and never reaches a copy. The window does not close itself
//! when its seat turns away, walks off or dies: the press is refused by the rule, and the window stays.

use crate::plan_copy::{self, CopyRefusal, Seat};
use crate::plan_ui::{CopyOffer, PlaqueDialogOutcome, PlaqueView};

impl crate::GameState {
    /// The pad whose presses count for seat `pidx`'s plaque window ([`crate::local_join::owning_pad`]).
    pub(crate) fn plaque_pad(&self, pidx: usize) -> Option<usize> {
        crate::local_join::owning_pad(pidx, self.p1_gamepad, self.players.len())
    }

    /// Did seat `pidx`'s own controller press A this frame (the press edge, never the hold)?
    fn plaque_a_pressed(&self, pidx: usize) -> bool {
        self.plaque_pad(pidx)
            .and_then(|gi| self.gamepad.gamepads().get(gi))
            .is_some_and(|g| g.connected && g.a_pressed)
    }

    /// Is pad `pad` claimed by an open plaque window this frame? Its A is the window's, so the
    /// press-A-to-join rule must not seat a new player with it. Only that pad: another pad still joins.
    pub(crate) fn plaque_claims_pad(&self, pad: usize) -> bool {
        (0..self.players.len()).any(|pidx| self.players[pidx].pending_plaque.is_some() && self.plaque_pad(pidx) == Some(pad))
    }

    /// Seat `pidx`'s plaque window closes (`PlayerSlot::close_plaque`); seat 0's close recaptures the pointer.
    pub(crate) fn close_plaque_window(&mut self, pidx: usize) {
        self.players[pidx].close_plaque();
        if pidx == 0 {
            self.capture_cursor();
        }
    }

    /// Seat `pidx` pressed back/inventory (B on its controller, the Inventory key on seat 0's keyboard)
    /// with its plaque window open: the press is spent on the window (crafting never opens over it), and
    /// closes it only when the press is the seat's own: seat 0, or a seat whose pad no lower seat names.
    pub(crate) fn plaque_back_press(&mut self, pidx: usize) -> bool {
        if self.players[pidx].pending_plaque.is_none() {
            return false;
        }
        if pidx == 0 || self.plaque_pad(pidx).is_some() {
            self.close_plaque_window(pidx);
        }
        true
    }

    /// What the window offers seat `pidx` at the plaque at `cell`, from the rule's own quote.
    pub(crate) fn plaque_offer(&mut self, pidx: usize, cell: (i32, i32, i32)) -> CopyOffer {
        let mode = self.play_mode;
        let seat = Seat::local(&mut self.players[pidx], pidx, mode);
        let web = seat.web;
        match plan_copy::quote(&mut self.world, &seat, cell) {
            // Tier 3 S11 H4 (decision 12) — a refused mark's plaque stops offering copies: the list read again
            // each frame the window is drawn (bounded, 64 KiB), and again at the press (`take_plaque_copy`).
            #[cfg(not(target_arch = "wasm32"))]
            Ok(_) if self.refuses_plaque_now(cell) => CopyOffer::Line(crate::refused_marks::REFUSED_HERE),
            Ok(quote) => CopyOffer::Button(quote),
            Err(CopyRefusal::NotNow) if !plan_copy::offered(pidx, web) => CopyOffer::Line(plan_copy::FIRST_PLAYER_ONLY),
            Err(CopyRefusal::NotNow) => CopyOffer::Nothing,
            Err(refusal) => CopyOffer::Line(refusal.words()),
        }
    }

    /// Seat `pidx` takes a copy at `cell` under what it was `shown`; a refusal says why (a silent one
    /// says nothing), and the window stays open to redraw what is now true.
    pub(crate) fn take_plaque_copy(&mut self, pidx: usize, cell: (i32, i32, i32), shown: plan_copy::Shown) -> Result<(), CopyRefusal> {
        let mode = self.play_mode;
        // Tier 3 S11 H4 (decision 12) — at the copy action, before any payment, against the refused marks as
        // they are now (read again: an open window keeps no stale answer). Its own mark or a carried ancestor's.
        #[cfg(not(target_arch = "wasm32"))]
        let refused = self.refuses_plaque_now(cell);
        let seat = Seat::local(&mut self.players[pidx], pidx, mode);
        #[cfg(not(target_arch = "wasm32"))]
        let taken = if refused {
            Err(CopyRefusal::RefusedMark)
        } else {
            plan_copy::take_local(&mut self.world, &self.registry, seat, cell, shown)
        };
        #[cfg(target_arch = "wasm32")]
        let taken = plan_copy::take_local(&mut self.world, &self.registry, seat, cell, shown);
        // Tier 3 S11 H3b-1 (decision 8) — a plaque copy enters the folio of the seat that took it.
        #[cfg(not(target_arch = "wasm32"))]
        if taken.is_ok() {
            crate::folio::note_plaque_copy(&mut self.world, cell, &crate::data_dir::data_root(), crate::plan_tables::seat_owner(pidx));
        }
        if let Err(refusal) = taken {
            let words = refusal.words();
            if !words.is_empty() {
                self.toast = Some((words.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
            }
        }
        taken
    }

    /// S11b, ruling R12; G1 (S11-03) — the keys the plaque at `cell` reads its build counts under
    /// (`plan_keep::plaque_count_keys`), worked out once per (cell, row key, bound body) for seat `pidx`: it
    /// reads every kept body.
    fn plaque_count_keys(&mut self, pidx: usize, cell: (i32, i32, i32)) -> Vec<crate::plan_builds::PlanHash> {
        crate::plan_keep::cached_count_keys(&mut self.players[pidx].maker_cache.count_keys, &self.world, cell)
    }

    /// Draw seat `pidx`'s plaque window at `cell` and act on it: a copy (pointer or A), Close. A tip is
    /// handed back to the caller, which routes it as before.
    pub(crate) fn draw_plaque_window(
        &mut self,
        pidx: usize,
        cell: (i32, i32, i32),
        viewport: &crate::screen::ViewportRect,
    ) -> PlaqueDialogOutcome {
        let ctx = self.renderer.egui.ctx.clone();
        if self.joined() {
            // Decision 10, with S6b-1 (B8): the small window. A Mirror seat 0 gets the button: a press reads the
            // plaque's Plan from the host (packet 81), and a verified copy is taken by `plan_take_frame`.
            let offer = self.joined_copy_offer(pidx, cell);
            let (mut outcome, rects) = crate::plan_ui::show_joined_plaque_window(&ctx, viewport, pidx, offer);
            if outcome == PlaqueDialogOutcome::InProgress
                && matches!(offer, crate::plan_ui::JoinedCopy::Button { blocked: None, .. })
                && rects.painted
                && self.plaque_a_pressed(pidx)
            {
                outcome = PlaqueDialogOutcome::TakeCopy(crate::plan_copy::Shown { marker: [0; 32], mark: None, free: false });
            }
            match outcome {
                PlaqueDialogOutcome::Closed => self.close_plaque_window(pidx),
                PlaqueDialogOutcome::TakeCopy(_) => self.press_joined_copy(cell),
                _ => {}
            }
            return PlaqueDialogOutcome::InProgress;
        }
        let plaque = self.world.architect_plaques.get(&cell).cloned();
        let offer = self.plaque_offer(pidx, cell);
        let tip_eligible = self.players[pidx].charter_allows_sats
            && self.sats_policy.bitcoin_enabled
            && !crate::nostrich_vow::is_vow_active(self.players[pidx].nostrich_vow.as_ref());
        // Living world Tier 2 S4 — the build counts live on the machine that owns the world.
        let keys = self.plaque_count_keys(pidx, cell);
        let counts = crate::plan_keep::counts_under(&self.world, &keys);
        // Tier 3 S11 H2 — who drew this design here, who holds its mark, and the seat's claim.
        let maker = self.plaque_maker(pidx, cell);
        let view = PlaqueView {
            plaque: plaque.as_ref(),
            tip_eligible,
            tips_visible: crate::economy::sats_ui_visible(self.sats_policy.bitcoin_enabled, self.players[pidx].charter_allows_sats),
            procgen_source: self.world.procgen_plaque_sources.contains(&cell),
            counts,
            offer,
            maker_lines: maker.lines,
            claim: maker.claim.is_some(),
            refuse: self.refuse_offer(pidx, cell),
        };
        // What the seat was shown: the live button its window drew in the last frame it was drawn, never the
        // offer made now. The pointer's press (recorded on its down edge, or a one-frame click) and A on the
        // seat's own controller both buy that (review of S6a, finding 1; review 2). A design finished over the
        // plaque, or a price that rose, since that frame is the rule's `LookAgain`, and nothing is taken.
        let drawn = self.players[pidx].plaque_drawn.filter(|(at, _)| *at == cell).map(|(_, shown)| shown);
        let mut press = self.players[pidx].plaque_press.filter(|(at, _)| *at == cell).map(|(_, shown)| shown);
        let (mut outcome, rects) = crate::plan_ui::show_plaque_dialog(&ctx, viewport, pidx, &view, &mut press, drawn);
        self.players[pidx].plaque_press = press.map(|shown| (cell, shown));
        // Recorded as drawn only when the frame painted it: a window's first-ever frame is egui's invisible
        // sizing pass, and an offer never seen is never bought (review 3 of S6a, finding 4).
        self.players[pidx].plaque_drawn =
            crate::plan_ui::painted(&offer).filter(|_| rects.painted).map(|shown| (cell, shown));
        if outcome == PlaqueDialogOutcome::InProgress
            && let Some(shown) = drawn
            && self.plaque_a_pressed(pidx)
        {
            outcome = PlaqueDialogOutcome::TakeCopy(shown);
        }
        match outcome {
            PlaqueDialogOutcome::Closed => self.close_plaque_window(pidx),
            PlaqueDialogOutcome::TakeCopy(shown) => {
                let _ = self.take_plaque_copy(pidx, cell, shown);
            }
            PlaqueDialogOutcome::ShowMine => {
                if let Some((mark, design)) = maker.claim {
                    self.press_show_this_is_mine(pidx, mark, design);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            PlaqueDialogOutcome::RefuseMark => {
                if let Some(key) = plaque.as_ref().and_then(|p| p.mark)
                    && self.may_refuse_marks(pidx)
                {
                    let said = self.refuse_mark(crate::refused_marks::Refusal::Key(key));
                    self.toast = Some((said.to_string(), web_time::Instant::now() + web_time::Duration::from_secs(3)));
                }
            }
            #[cfg(target_arch = "wasm32")]
            PlaqueDialogOutcome::RefuseMark => {}
            PlaqueDialogOutcome::InProgress | PlaqueDialogOutcome::TipLink(_) => {}
        }
        outcome
    }

    /// Tier 3 S6b-1 (B8) — what a joined seat's window offers at `cell` (plan §5.1).
    #[cfg(not(target_arch = "wasm32"))]
    fn joined_copy_offer(&self, pidx: usize, cell: (i32, i32, i32)) -> crate::plan_ui::JoinedCopy {
        use crate::plan_ui::JoinedCopy;
        let Some(rc) = self.remote_client.as_ref() else { return JoinedCopy::HostOnly };
        if pidx != 0 || rc.inventory_mode == crate::action_identity::InventoryMode::Strict {
            return JoinedCopy::HostOnly;
        }
        if !rc.personal_ready() || rc.pack_request_pending() {
            return JoinedCopy::Waiting;
        }
        let at = [cell.0, cell.1, cell.2];
        let read = rc.plan_read();
        let guess = self.is_creative
            || crate::places_client::boons_at(rc.remote_places(), self.world.pace, self.is_creative, cell.0, cell.2)
                .free
                .contains(crate::places::boons::Material::Wood);
        let free = read.quote_at(at).map_or(guess, |q| q.free);
        let blocked = if read.reading() == Some(at) || read.verified().is_some_and(|v| v.cell == at) || self.plan_takes.taking_at() == Some(at) {
            Some(crate::plan_ui::TAKING_A_COPY)
        } else if self.players[pidx].inventory.free_slot_count() == 0 {
            Some(crate::plan_copy::CopyRefusal::NoRoom.words())
        } else {
            None
        };
        let said = read.stopped_at(at).map(|why| why.words()).filter(|w| !w.is_empty());
        JoinedCopy::Button { free, blocked, said }
    }

    #[cfg(target_arch = "wasm32")]
    fn joined_copy_offer(&self, _pidx: usize, _cell: (i32, i32, i32)) -> crate::plan_ui::JoinedCopy {
        crate::plan_ui::JoinedCopy::HostOnly
    }

    /// Tier 3 S6b-1 (B8) — seat 0 pressed "Take a copy" in a joined window: read the plaque (any earlier read
    /// goes). The take follows when the copy is verified (`plan_take_frame`).
    #[cfg(not(target_arch = "wasm32"))]
    fn press_joined_copy(&mut self, cell: (i32, i32, i32)) {
        let opening = self.players[0].plaque_opening;
        if let Some(rc) = self.remote_client.as_mut() {
            rc.open_plan_read_in([cell.0, cell.1, cell.2], crate::signet::native_signer::generation(), opening);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn press_joined_copy(&mut self, _cell: (i32, i32, i32)) {}

    /// Tier 3 S11 H4 (decision 12) — is a copy of the plaque at `cell` refused by this world's list as it is now
    /// (read again; past its bound or unreadable, the last good list)?
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn refuses_plaque_now(&mut self, cell: (i32, i32, i32)) -> bool {
        let path = self.refused_marks_path();
        self.refused_marks.now(&path).refuses_plaque(&self.world, cell)
    }

    /// Tier 3 S11 H4 (decision 12) — may seat `pidx` refuse marks in this world? The host: seat 0 of a game that
    /// is not joined to someone else's.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn may_refuse_marks(&self, pidx: usize) -> bool {
        pidx == 0 && !self.joined()
    }

    /// The "Refuse this mark" button for seat `pidx` at the plaque at `cell`: the host, a plaque that carries a
    /// mark, and that mark not refused already.
    fn refuse_offer(&self, pidx: usize, cell: (i32, i32, i32)) -> Option<&'static str> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let key = self.world.architect_plaques.get(&cell).and_then(|p| p.mark)?;
            (self.may_refuse_marks(pidx) && !self.refused_marks.last().refuses_key(&key))
                .then_some(crate::refused_marks::REFUSE_THIS_MARK)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (pidx, cell);
            None
        }
    }
}
