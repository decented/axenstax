//! Tier 3 S8b P1 — the authority's half of the blimp: a joiner's `ItemAction::PlaceBlimp` and a joiner's
//! punch at a blimp (`blimp.rs` holds the shared rules). Cloned from `serve_place_cart`.

use super::*;

impl HostedServer {
    /// Joiner `i` makes an empty blimp standing at `cell` from the Envelope claimed from `hotbar_slot`
    /// (`held`). Judged as a cart placement is (present and alive, within the server body's reach, the
    /// play mode, plots and Places allow it) and by `blimp::can_place` on the server's world. Paid by an
    /// owed take; an Envelope is never believed (`window_ops::never_believed`), so one the server's copy
    /// lacks is refused (`NothingToTake`). In Creative nothing is taken.
    pub(super) fn serve_place_blimp(
        &mut self,
        i: usize,
        seq: u32,
        cell: [i32; 3],
        hotbar_slot: u8,
        hand: crate::hands::Hand,
        held: Option<crate::item::Item>,
    ) {
        use crate::item_actions::ItemNote;
        let now = self.server.tick_counter;
        let creative = self.server.play_mode.is_creative();
        let judged = (|| {
            let sp = self.server.players.get(i).ok_or(ItemNote::NotNow)?;
            if !sp.server_simulated || !sp.is_present_and_alive() {
                return Err(ItemNote::NotNow);
            }
            if !self.server.play_mode.can_edit_world() {
                return Err(ItemNote::NotHere);
            }
            if !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
                return Err(ItemNote::OutOfReach);
            }
            if self.remote_may_touch(sp, cell[0], cell[2]).is_err() {
                return Err(ItemNote::NotHere);
            }
            if !held.as_ref().is_some_and(crate::blimp::is_envelope) {
                return Err(ItemNote::NothingToTake);
            }
            if !crate::blimp::can_place(&self.server.world, &self.server.ecs, cell) {
                return Err(ItemNote::NotHere);
            }
            Ok(())
        })();
        if let Err(note) = judged {
            return self.refuse_item_action(i, seq, note);
        }
        let Some(item) = held else { return };
        let Some(sp) = self.server.players.get_mut(i) else { return };
        let believed = if creative {
            0
        } else {
            match crate::window_ops::believe_pay(sp, &item, 1, now) {
                Ok(n) => n,
                Err(over) => {
                    self.note_believed_use(i, 0, over, now);
                    return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
                }
            }
        };
        crate::blimp::place(&mut self.server.ecs, cell);
        // Review fix 5 — in Creative nothing is taken: no owed take and nothing consumed.
        let window_event = if creative {
            0
        } else if believed > 0 {
            self.note_believed_use(i, believed, 0, now);
            0
        } else {
            let slot = self.action_slot(i, hotbar_slot);
            self.shadow_take_owed(i, slot, hand, &item, 1, "placing a blimp")
        };
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: u8::from(!creative),
            note: 0,
            window_event,
            wear_held: false,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
    }
}
