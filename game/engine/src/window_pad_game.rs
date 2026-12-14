//! Back in a seat's Great Work, Gate Arch or Hearth window (the Cornerstone, the Work Plaque and its Library shelf, a
//! joined seat's window of any of them, the arch, the Hearth), its controller menu and its choice of how to build a
//! Plan. The Map, the Challenges and the list of every item have keys of their own to close them, so there only a
//! controller's B is Back (`pad_panel`).
//!
//! Back is B on a controller or the Inventory key on seat 0's keyboard. It is taken before any seat's frame is read, so
//! a seat that is riding can still close a Work Plaque that opened by itself, and it closes one window of one seat and
//! opens nothing. The Architect's Plaque keeps its own rule (`plaque_game::plaque_back_press`), which this follows.

use crate::local_join::ui_pad_index;
use crate::window_pad::{self, PadInput};
use crate::player_intent::PlayerIntent;
use crate::GameState;

impl GameState {
    /// The one of these windows seat `pidx` is shown, in the order the frame draws them, and this opening of it.
    fn place_window(&self, pidx: usize) -> Option<egui::Id> {
        let p = self.players.get(pidx)?;
        Some(if let Some(page) = p.pad_menu {
            egui::Id::new(("pad menu", page == crate::pad_menu::PadMenu::Main))
        } else if let Some((_, anchor, rotation, _)) = &p.pending_build_choice {
            egui::Id::new(("build choice", anchor, rotation))
        } else if let Some(target) = p.open_joined_work {
            egui::Id::new(("joined work", target))
        } else if let Some(w) = &p.open_work_plaque {
            egui::Id::new(("work plaque", w.holder.opening, w.shelf))
        } else if let Some(w) = &p.open_work_stone {
            egui::Id::new(("cornerstone", w.holder.opening))
        } else if let Some(arch) = p.open_arch {
            egui::Id::new(("gate arch", arch))
        } else {
            egui::Id::new(("hearth", p.open_hearth?))
        })
    }

    /// The Map or the Challenges over player one's game, or seat `pidx`'s list of every item, and whether it is a
    /// list of hundreds.
    fn pad_panel(&self, pidx: usize) -> Option<(egui::Id, bool)> {
        if pidx == 0 && self.map_screen.open {
            Some((egui::Id::new("map"), false))
        } else if pidx == 0 && self.challenge_board_open {
            Some((egui::Id::new("challenges"), false))
        } else {
            self.players.get(pidx)?.explorer_state.as_ref().map(|_| (egui::Id::new("every item"), true))
        }
    }

    /// Close what [`Self::pad_panel`] names, and say whether there was one.
    pub(crate) fn close_pad_panel(&mut self, pidx: usize) -> bool {
        if pidx == 0 && self.map_screen.open {
            self.map_screen.open = false;
        } else if pidx == 0 && self.challenge_board_open {
            self.challenge_board_open = false;
        } else if self.players[pidx].explorer_state.take().is_none() {
            return false;
        }
        if pidx == 0 && !self.p0_ui_modal_open() {
            self.capture_cursor();
        }
        true
    }

    /// Does seat `pidx`'s own controller drive an open [`Self::pad_panel`], so its other buttons are not play's?
    pub(crate) fn pad_panel_driven(&self, pidx: usize) -> bool {
        self.pad_panel(pidx).is_some() && self.seat_pad(pidx).is_some()
    }

    fn seat_pad(&self, pidx: usize) -> Option<&crate::gamepad::GamepadState> {
        self.plaque_pad(pidx).and_then(|i| self.gamepad.gamepads().get(i)).filter(|pad| pad.connected)
    }

    pub(crate) fn place_window_open(&self, pidx: usize) -> bool {
        self.place_window(pidx).is_some()
    }

    /// Is pad `pad`'s A for one of these windows, so it must not seat a new player?
    pub(crate) fn place_window_claims_pad(&self, pad: usize) -> bool {
        (0..self.players.len()).any(|pidx| {
            (self.place_window_open(pidx) || self.pad_panel(pidx).is_some()) && self.plaque_pad(pidx) == Some(pad)
        })
    }

    /// Before the frame's windows are drawn: offer each seat's own pad to the one it has open. A seat whose pad a lower
    /// seat names too is offered none, and the controls card over seat 0's window has seat 0's.
    pub(crate) fn offer_window_pads(&self, dt: f32) {
        if !matches!(self.mode, crate::GameMode::Playing) || self.handover_holds_play() {
            return;
        }
        for pidx in 0..self.players.len() {
            let covered = pidx == 0 && self.controls_card_open;
            // The Map or the Challenges over another window of the seat's: both are drawn, so neither has the pad until
            // B closes the one on top.
            let over = pidx == 0 && (self.map_screen.open || self.challenge_board_open);
            let under = self.players[pidx].explorer_state.is_some() || self.place_window_open(pidx);
            if covered || (over && under) {
                continue;
            }
            let window = self.place_window(pidx).map(|id| (id, false)).or_else(|| self.pad_panel(pidx));
            if let (Some((window, long_list)), Some(pad)) = (window, self.seat_pad(pidx)) {
                let input = PadInput::from_gamepad(pad, dt);
                let input = if long_list { input.for_long_list() } else { input };
                window_pad::offer(&self.renderer.egui.ctx, pidx, window, input);
            }
        }
    }

    /// Spend this frame's Back presses on the seats' open windows, before anything else reads them.
    pub(crate) fn place_windows_back(&mut self, intents: &mut [PlayerIntent]) {
        let pads: Vec<Option<usize>> =
            (0..self.players.len()).map(|pidx| ui_pad_index(pidx, self.p1_gamepad, self.players.len())).collect();
        for pidx in 0..pads.len().min(intents.len()) {
            // The controls card over seat 0's window reads its own Back.
            let covered = pidx == 0 && self.controls_card_open;
            if covered || !intents[pidx].toggle_inventory {
                continue;
            }
            let pad_b = self.seat_pad(pidx).is_some_and(|pad| pad.b_pressed);
            if pad_b && self.close_pad_panel(pidx) {
                // The panel on top took it.
            } else if self.place_window_open(pidx) {
                self.place_window_back_press(pidx);
            } else {
                continue;
            }
            spend(intents, &pads, pidx);
        }
    }

    /// Seat `pidx`'s Back closes the window it is shown, when the press is the seat's own: seat 0, or a seat whose pad
    /// no lower seat names ([`crate::local_join::owning_pad`]).
    fn place_window_back_press(&mut self, pidx: usize) {
        if pidx != 0 && self.plaque_pad(pidx).is_none() {
            return;
        }
        // In the order the frame draws them.
        if self.players[pidx].pad_menu.is_some() {
            self.pad_menu_back(pidx);
        } else if self.players[pidx].pending_build_choice.is_some() {
            self.players[pidx].pending_build_choice = None;
            if pidx == 0 {
                self.capture_cursor();
            }
        } else if self.players[pidx].open_joined_work.is_some() {
            self.close_joined_work(pidx);
        } else if self.players[pidx].open_work_plaque.is_some() {
            self.close_work_plaque(pidx);
        } else if self.players[pidx].open_work_stone.is_some() {
            self.close_work_stone(pidx);
        } else if self.players[pidx].open_arch.take().is_some() {
            if pidx == 0 {
                self.capture_cursor();
            }
        } else {
            self.hearth_back_press(pidx);
        }
    }
}

/// The Back press of seat `pidx` is spent: for it, and for any higher seat that names the same pad.
fn spend(intents: &mut [PlayerIntent], pads: &[Option<usize>], pidx: usize) {
    for (seat, intent) in intents.iter_mut().enumerate().skip(pidx) {
        if seat == pidx || (pads[pidx].is_some() && pads.get(seat) == Some(&pads[pidx])) {
            intent.toggle_inventory = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(seats: usize) -> Vec<PlayerIntent> {
        vec![PlayerIntent { toggle_inventory: true, ..PlayerIntent::default() }; seats]
    }

    fn left(intents: &[PlayerIntent]) -> Vec<bool> {
        intents.iter().map(|i| i.toggle_inventory).collect()
    }

    #[test]
    fn a_spent_back_press_reaches_no_other_seat_on_the_same_pad() {
        let pads = |p1: Option<usize>, seats: usize| (0..seats).map(|s| ui_pad_index(s, p1, seats)).collect::<Vec<_>>();
        // Each seat its own pad: another seat's press on the same frame is its own.
        let mut each = pressed(3);
        spend(&mut each, &pads(Some(0), 3), 1);
        assert_eq!(left(&each), [true, false, true]);
        // After a pad went, seats 0 and 1 name pad 1: seat 0's press is not seat 1's too.
        let mut shared = pressed(3);
        spend(&mut shared, &pads(Some(1), 3), 0);
        assert_eq!(left(&shared), [false, false, true]);
        // A keyboard seat names no pad, so it spends nobody's.
        let mut keyboard = pressed(2);
        spend(&mut keyboard, &pads(None, 2), 0);
        assert_eq!(left(&keyboard), [false, true]);
    }
}
