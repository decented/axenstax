//! Back in a seat's Great Work, Gate Arch or Hearth window (the Cornerstone, the Work Plaque and its Library shelf, a
//! joined seat's window of any of them, the arch, the Hearth).
//!
//! Back is B on a controller or the Inventory key on seat 0's keyboard. It is taken before any seat's frame is read, so
//! a seat that is riding can still close a Work Plaque that opened by itself, and it closes one window of one seat and
//! opens nothing. The Architect's Plaque keeps its own rule (`plaque_game::plaque_back_press`), which this follows.

use crate::local_join::ui_pad_index;
use crate::player_intent::PlayerIntent;
use crate::GameState;

impl GameState {
    /// Has seat `pidx` one of these windows open?
    pub(crate) fn place_window_open(&self, pidx: usize) -> bool {
        self.players.get(pidx).is_some_and(|p| {
            p.open_joined_work.is_some()
                || p.open_work_plaque.is_some()
                || p.open_work_stone.is_some()
                || p.open_arch.is_some()
                || p.open_hearth.is_some()
        })
    }

    /// Spend this frame's Back presses on the seats' open windows, before anything else reads them.
    pub(crate) fn place_windows_back(&mut self, intents: &mut [PlayerIntent]) {
        let pads: Vec<Option<usize>> =
            (0..self.players.len()).map(|pidx| ui_pad_index(pidx, self.p1_gamepad, self.players.len())).collect();
        for pidx in 0..pads.len().min(intents.len()) {
            // The controls card over seat 0's window reads its own Back.
            let covered = pidx == 0 && self.controls_card_open;
            if covered || !intents[pidx].toggle_inventory || !self.place_window_open(pidx) {
                continue;
            }
            self.place_window_back_press(pidx);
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
        if self.players[pidx].open_joined_work.is_some() {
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
