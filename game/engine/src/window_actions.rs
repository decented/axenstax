//! Actual playing-screen window entry points with pre-prediction reservation.
use crate::{GameState, game_sounds::{self, Cue}, window::{ClickCtx, ClickResult, WindowClick}, action_identity::InventoryMode};

/// What a crafting-screen close did ([`GameState::close_crafting`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CraftClose {
    /// The grid and cursor went back; the screen closed.
    Closed,
    /// A full bag kept some of them; the screen stays open.
    Refused,
    /// C3d run 8 — a frozen Strict window (dead body, unanswered Respawn):
    /// nothing was sent and nothing changed.
    Frozen,
}

impl GameState {
    pub(crate) fn strict_window_connection(&self) -> bool {
        self.remote_client.as_ref().is_some_and(|r| r.inventory_mode == InventoryMode::Strict)
    }
    /// C3d run 6 — a Strict joiner whose body is dead, or whose Respawn is
    /// still unanswered: its crafting screen sends no `Close` (the server's
    /// correction `Replace` is the guarantee; this avoids flicker).
    ///
    /// C3d run 8 (review LOW-1) — one gate for closing, forced closing,
    /// guide navigation and the return-the-grid `Close` on opening.
    /// Esc while frozen pauses ([`Self::esc_crafting`]): a never-answered
    /// Respawn can't trap the player in a modal with no pause menu.
    fn strict_window_frozen(&self, pidx: usize) -> bool {
        if self.pack_window_frozen(pidx) { return true; }
        if pidx == 0 && self.remote_client.as_ref().is_some_and(|r| !r.personal_ready()) { return true; }
        pidx == 0
            && self.strict_window_connection()
            && (self.players[0].is_dead() || self.remote_client.as_ref().is_some_and(|r| r.respawn_unanswered()))
    }
    fn window_action_failed(&mut self, error: String) {
        log::warn!("Joined window action could not be retained: {error}");
        self.toast = Some(("Inventory action is waiting; try again.".into(), web_time::Instant::now() + web_time::Duration::from_secs(2)));
    }
    /// F, or a tap on the off-hand box: swap player `pidx`'s selected hotbar
    /// slot with its off-hand, as a window click (`WindowClick::SwapHands`),
    /// so a joined client's server copy swaps by the same rule.
    pub(crate) fn swap_hands(&mut self, pidx: usize) -> ClickResult {
        let slot = self.players[pidx].hotbar_slot;
        let result = self.apply_window_click(pidx, &WindowClick::SwapHands { slot });
        // The food in hand moved with the swap: the bite still shown (F keeps the
        // selected slot number, so the slot check cannot see it) is no longer in
        // the hand it was drawn in.
        if result == ClickResult::Done {
            self.eating.remove(&pidx);
        }
        result
    }

    pub(crate) fn apply_window_click(&mut self, pidx: usize, click: &WindowClick) -> ClickResult {
        let result = self.apply_window_click_inner(pidx, click);
        // Tier 3 S8g — a hook moved out of the off-hand lets go at this commit.
        self.grapple_hands_committed(pidx);
        if let Some(cue) = game_sounds::actions::window_cue(click, &result) {
            self.seat_cue(pidx, cue);
        }
        result
    }
    fn apply_window_click_inner(&mut self, pidx: usize, click: &WindowClick) -> ClickResult {
        if self.pack_window_frozen(pidx) { return ClickResult::Refused; }
        if pidx == 0 && self.remote_client.as_ref().is_some_and(|r| !r.personal_ready()) { return ClickResult::Refused; }
        if !self.strict_window_connection() {
            let p = &mut self.players[pidx];
            return p.crafting_ui.apply_click(&mut p.inventory, &mut p.armour_slots, &mut p.offhand, click, self.is_creative, p.player.eye_pos(), |cell| self.world.get_block(cell[0], cell[1], cell[2]));
        }
        let p = &mut self.players[pidx];
        let ctx = ClickCtx::new(self.is_creative, p.crafting_ui.station(), p.player.eye_pos(), |cell| self.world.get_block(cell[0], cell[1], cell[2]));
        let result = p.crafting_ui.apply_joined_click(self.remote_client.as_mut().expect("strict connection"), &mut p.inventory, &mut p.armour_slots, &mut p.offhand, click, &ctx, &self.registry);
        match result { Ok(result) => result, Err(error) => { self.window_action_failed(error); ClickResult::Refused } }
    }
    /// Close player `pidx`'s crafting screen (Esc, E, a pause): the grid and
    /// cursor go back to the bag. In Strict a reserved action, and nothing
    /// at all while the window is frozen (the one gate).
    pub(crate) fn close_crafting(&mut self, pidx: usize) -> CraftClose {
        let was_open = self.players[pidx].crafting_ui.open;
        let closed = self.close_crafting_inner(pidx);
        self.grapple_hands_committed(pidx); // Tier 3 S8g
        if was_open && closed == CraftClose::Closed {
            self.seat_cue(pidx, Cue::new("leaf", crate::audio::Sound::Place, "Inventory closes").scaled(0.32, 0.87));
        }
        closed
    }
    fn close_crafting_inner(&mut self, pidx: usize) -> CraftClose {
        if self.strict_window_frozen(pidx) { return CraftClose::Frozen; }
        let closed = if !self.strict_window_connection() {
            let p = &mut self.players[pidx];
            p.crafting_ui.close(&mut p.inventory, &mut p.armour_slots, &mut p.offhand)
        } else {
            let p = &mut self.players[pidx];
            let result = p.crafting_ui.close_joined(self.remote_client.as_mut().expect("strict connection"), &mut p.inventory, &mut p.armour_slots, &mut p.offhand, &self.registry);
            match result {
                Ok(closed) => closed,
                Err(error) => {
                    self.window_action_failed(error);
                    return CraftClose::Refused;
                }
            }
        };
        if closed {
            CraftClose::Closed
        } else {
            self.toast = Some((
                "Inventory full — make room to close crafting".to_string(),
                web_time::Instant::now() + web_time::Duration::from_secs(2),
            ));
            CraftClose::Refused
        }
    }

    /// Back, Inventory and the touch Close chip share one pointer rule. A
    /// refusal keeps the grid and its controls available for making space.
    pub(crate) fn close_crafting_from_ui(&mut self, pidx: usize) -> CraftClose {
        let outcome = self.close_crafting(pidx);
        if pidx == 0 && outcome == CraftClose::Closed && !self.p0_ui_modal_open() {
            self.capture_cursor();
        }
        outcome
    }
    /// Back steps out of the recipe currently being read before attempting
    /// to return a grid or a carried item. A frozen window still reaches Pause.
    pub(crate) fn esc_crafting(&mut self) {
        if !self.strict_window_frozen(0) && self.players[0].crafting_ui.pinned_recipe_stack.pop().is_some() {
            return;
        }
        self.close_inventory_or_pause();
    }

    /// The explicit Close button always addresses the whole inventory.
    pub(crate) fn close_inventory_or_pause(&mut self) {
        if self.close_crafting_from_ui(0) == CraftClose::Frozen {
            self.pause_game();
        }
    }
    pub(crate) fn force_close_crafting(&mut self, pidx: usize, new_tick: bool) -> bool {
        let closed = self.force_close_crafting_inner(pidx, new_tick);
        self.grapple_hands_committed(pidx); // Tier 3 S8g
        closed
    }
    fn force_close_crafting_inner(&mut self, pidx: usize, new_tick: bool) -> bool {
        // The one gate, before the pacing: a frozen window's tries are not refusals.
        if self.strict_window_frozen(pidx) { return false; }
        if !self.strict_window_connection() {
            let p = &mut self.players[pidx];
            return p.crafting_ui.force_close(&mut p.inventory, &mut p.armour_slots, &mut p.offhand, new_tick);
        }
        let p = &mut self.players[pidx];
        let result = p.crafting_ui.force_close_joined(self.remote_client.as_mut().expect("strict connection"), &mut p.inventory, &mut p.armour_slots, &mut p.offhand, &self.registry, new_tick);
        match result { Ok(closed) => closed, Err(error) => { self.window_action_failed(error); false } }
    }
    /// Open player `pidx`'s 2×2 grid (E) or the crafting table at `table`:
    /// in Strict the open is a reserved action before the screen changes.
    ///
    /// C3d run 8 (review H1) — a grid holding items goes back to the bag
    /// first, by a real `Close` over the real grid (`CraftingUi::open_crafting`
    /// / `open_joined`); that `Close` passes the one gate, so a frozen window
    /// opens nothing. Before personal initialisation it opens nothing either,
    /// as clicks are refused then: a Mirror open dropped before ready would
    /// leave the client at a station the server's copy never adopted.
    pub(crate) fn open_crafting(&mut self, pidx: usize, table: Option<[i32; 3]>) {
        if self.pack_window_frozen(pidx) || self.players[pidx].crafting_ui.grid_holds_items() && self.strict_window_frozen(pidx) { return; }
        if pidx == 0 && self.remote_client.as_ref().is_some_and(|r| !r.personal_ready()) { return; }
        let p = &mut self.players[pidx];
        let opened = if !self.remote_client.as_ref().is_some_and(|r| r.inventory_mode == InventoryMode::Strict) {
            let opened = p.crafting_ui.open_crafting(table, &mut p.inventory, &mut p.armour_slots, &mut p.offhand);
            self.grapple_hands_committed(pidx); // Tier 3 S8g
            opened
        } else {
            let result = p.crafting_ui.open_joined(self.remote_client.as_mut().expect("strict connection"), table, &mut p.inventory, &mut p.armour_slots, &mut p.offhand, &self.registry);
            match result {
                Ok(opened) => opened,
                Err(error) => { self.window_action_failed(error); false }
            }
        };
        if opened {
            self.seat_cue(pidx, if table.is_some() {
                Cue::new("place", crate::audio::Sound::Place, "Crafting table opened").scaled(0.38, 1.05)
            } else {
                Cue::new("leaf", crate::audio::Sound::Place, "Inventory opens").scaled(0.36, 1.22)
            });
        }
    }
    /// A joiner asks to open the shared container at `cell` (logged in
    /// Mirror, a reserved action in Strict).
    pub(crate) fn ask_open_container(&mut self, pidx: usize, cell: [i32; 3]) {
        if self.pack_window_frozen(pidx) { return; }
        if pidx == 0 && self.remote_client.as_ref().is_some_and(|r| !r.personal_ready()) { return; }
        let p = &mut self.players[pidx];
        if !self.remote_client.as_ref().is_some_and(|r| r.inventory_mode == InventoryMode::Strict) {
            p.crafting_ui.log_open_container(cell, &p.inventory, &p.armour_slots, &p.offhand);
            return;
        }
        let result = p.crafting_ui.open_container_joined(self.remote_client.as_mut().expect("strict connection"), cell, &p.inventory, &p.armour_slots, &p.offhand);
        if let Err(error) = result { self.window_action_failed(error); }
    }
    /// One click on player `pidx`'s shared container mirror. In Strict the
    /// action is reserved before the mirror or the window changes; a failed
    /// reservation changes nothing (`Refused`).
    pub(crate) fn apply_shared_container_click(&mut self, pidx: usize, mirror: &mut crate::container_window::SharedContainer, click: &crate::container_window::ContainerClick, ctx: &ClickCtx) -> crate::container_window::ContainerApplied {
        let applied = self.apply_shared_container_click_inner(pidx, mirror, click, ctx);
        self.grapple_hands_committed(pidx); // Tier 3 S8g
        // Pack operations wait for authority and have no local prediction.
        if mirror.pack_session.is_none() && let Some(cue) = game_sounds::actions::container_cue(&applied.result) {
            self.seat_cue(pidx, cue);
        }
        applied
    }
    fn apply_shared_container_click_inner(&mut self, pidx: usize, mirror: &mut crate::container_window::SharedContainer, click: &crate::container_window::ContainerClick, ctx: &ClickCtx) -> crate::container_window::ContainerApplied {
        let refused = || crate::container_window::ContainerApplied { result: ClickResult::Refused, touched: Vec::new() };
        if self.pack_window_frozen(pidx) { return refused(); }
        if let Some(session) = mirror.pack_session {
            let operation = crate::pack_wire::PackOperation::Click { incarnation: session.incarnation, revision: session.revision, click: click.clone() };
            return if self.request_pack_action(pidx, mirror.target, operation) { crate::container_window::ContainerApplied { result: ClickResult::Done, touched: Vec::new() } } else { refused() };
        }
        let Some(cell) = mirror.block_cell() else { return refused() };
        let p = &mut self.players[pidx];
        if !self.remote_client.as_ref().is_some_and(|r| r.inventory_mode == InventoryMode::Strict) {
            return p.crafting_ui.apply_container_click(&mut p.inventory, &mut p.armour_slots, &mut p.offhand, mirror.as_mut(), click, ctx);
        }
        let result = p.crafting_ui.apply_container_click_joined(self.remote_client.as_mut().expect("strict connection"), &mut p.inventory, &mut p.armour_slots, &mut p.offhand, mirror.as_mut(), cell, click, ctx, &self.registry);
        match result {
            Ok(applied) => applied,
            Err(error) => { self.window_action_failed(error); crate::container_window::ContainerApplied { result: ClickResult::Refused, touched: Vec::new() } }
        }
    }
    /// Player `pidx`'s shared container screen closed: a `Close` click (a
    /// reserved action in Strict).
    pub(crate) fn close_shared_container(&mut self, pidx: usize) {
        self.close_shared_container_inner(pidx);
        self.grapple_hands_committed(pidx); // Tier 3 S8g
    }
    fn close_shared_container_inner(&mut self, pidx: usize) {
        if self.players[pidx].shared_container.as_ref().is_some_and(|mirror| mirror.pack_session.is_some()) { self.request_pack_close(pidx); return; }
        if self.pack_window_frozen(pidx) { return; }
        let p = &mut self.players[pidx];
        if !self.remote_client.as_ref().is_some_and(|r| r.inventory_mode == InventoryMode::Strict) {
            p.crafting_ui.close_container(&mut p.inventory, &mut p.armour_slots, &mut p.offhand);
            return;
        }
        let result = p.crafting_ui.close_container_joined(self.remote_client.as_mut().expect("strict connection"), &mut p.inventory, &mut p.armour_slots, &mut p.offhand, &self.registry);
        if let Err(error) = result { self.window_action_failed(error); }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "needs a GPU adapter holding the block atlas"]
    fn game_harness_back_and_close_keep_a_refused_crafting_grid_interactive() {
        use crate::{block, item::ItemStack, test_game_harness::HeadlessGame};
        let _root = crate::save::WorldsRootGuard::new("craft-close-refused");
        let mut game = HeadlessGame::boot_into_world("craft-close-refused");
        let state = &mut game.state;
        state.open_crafting(0, None);
        state.release_cursor();
        let p = &mut state.players[0];
        for i in 0..36 {
            p.inventory.set_slot(i, Some(ItemStack::new_block(block::STONE, 64)));
        }
        p.crafting_ui.cursor_item = Some(ItemStack::new_block(block::DIRT, 1));
        p.crafting_ui.pinned_recipe_stack = vec![1, 2];
        for expected in [Some(1), None] {
            state.esc_crafting();
            let craft = &state.players[0].crafting_ui;
            assert_eq!(craft.pinned_recipe(), expected);
            assert!(craft.open && craft.cursor_item.is_some());
            assert!(!state.input.cursor_captured);
            assert!(state.toast.as_ref().is_none_or(|(line, _)| !line.contains("make room")));
        }
        state.esc_crafting();
        assert!(state.players[0].crafting_ui.open);
        assert!(!state.input.cursor_captured);
        assert_eq!(state.close_crafting_from_ui(0), super::CraftClose::Refused);
        assert!(!state.input.cursor_captured);
        assert!(state.players[0].crafting_ui.cursor_item.is_some());
        assert!(state.toast.as_ref().is_some_and(|(line, _)| line.contains("make room")));
        state.players[0].inventory.set_slot(0, None);
        assert_eq!(state.close_crafting_from_ui(0), super::CraftClose::Closed);
        assert!(!state.players[0].crafting_ui.open);
        assert!(state.players[0].crafting_ui.cursor_item.is_none());
        assert_eq!(state.players[0].inventory.hotbar_block_id(0), Some(block::DIRT));
        assert!(state.input.cursor_captured);
    }

    /// C3d review M1 — a crafting window mutation on the playing screen
    /// (click, close, Esc close, forced close) enters ONLY through the
    /// reserving entry points above, which allocate the Strict action
    /// before predicting and send no legacy `WindowOp` in Strict. The Esc
    /// chain used to call `crafting_ui.close` directly. Since C3d shared
    /// containers the opens, the container open, its clicks and its close
    /// are covered too.
    #[test]
    fn c3d_crafting_window_mutations_enter_only_through_reserving_entry_points() {
        let direct = [".crafting_ui.close(", ".crafting_ui.force_close(", ".crafting_ui.apply_click("];
        // lib.rs's `AXENSTAX_AUTO_INVENTORY` pre-open runs at boot, before
        // any connection, so the open guard reads the in-play files only.
        let opens = [
            ".crafting_ui.open_player_crafting(", ".crafting_ui.open_table_crafting(", ".crafting_ui.log_open_container(",
            ".crafting_ui.close_container(",
        ];
        // game_loop.rs's `apply_container_click` sites act on the world's OWN
        // containers (single-player, a host: `ctx.shared == false`), never a
        // joiner's mirror; the shared container's clicks live in
        // container_client.rs, guarded below.
        let shared = [".crafting_ui.apply_container_click("];
        for (file, source, guarded) in [
            ("lib.rs", include_str!("lib.rs"), &direct[..]),
            ("game_loop.rs", include_str!("game_loop.rs"), &[&direct[..], &opens[..]].concat()[..]),
            ("container_client.rs", include_str!("container_client.rs"), &[&direct[..], &opens[..], &shared[..]].concat()[..]),
            ("player_slot.rs", include_str!("player_slot.rs"), &[&direct[..], &opens[..]].concat()[..]),
        ] {
            for call in guarded {
                assert!(!source.contains(call), "{file} mutates the crafting window directly ({call}); use GameState::apply_window_click / close_crafting / force_close_crafting");
            }
        }
        let entry = include_str!("window_actions.rs");
        let production = &entry[..entry.find("#[cfg(test)]").expect("this test module")];
        assert!(production.contains("crafting_ui.close_joined(") && production.contains("crafting_ui.force_close_joined(") && production.contains("crafting_ui.apply_joined_click(") && production.contains("crafting_ui.open_joined(") && production.contains("crafting_ui.apply_container_click_joined(") && production.contains("crafting_ui.close_container_joined(") && production.contains("crafting_ui.open_container_joined("), "the Strict arms reserve through the joined entry points");
    }
}
