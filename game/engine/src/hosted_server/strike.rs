//! Tier 3 S2 step B1 — the authority's half of a Mirror joiner's hand strike
//! (`docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md` §7.5, "Hand lighting").
//!
//! A joiner holding flint and steel or the Magnesium Firestarter struck a Blasting Keg or a
//! flammable block (`ItemAction::UseBlock` at the cell, the request `send_light` already uses).
//! `serve_strike` sits at the top of `serve_block_use` and takes the request when the claimed
//! item is one of those two (`hand_strike::hand_lighter`, not a stick) and the cell holds a block
//! a strike answers (`tool_uses::strike_lights`: not a door, trapdoor or fence gate, whose own Use
//! keeps the click). It is judged as a block use is (alive, in reach, `remote_may_touch`) but by
//! its own function, since `judge_block_use` names no keg and answers with other notes: every
//! refusal here is the existing `ItemNote::NotHere`, and a refused strike takes and wears nothing.
//!
//! The lighter is the one in the hand the request names (`req.hand`): its claim is believed
//! within the same bound the campfire lighting uses (`believe_pay` for the Firestarter,
//! `believe_request_tool` for flint and steel), and flint and steel wears through the outcome,
//! from that hand, only when the strike took (the Firestarter never wears). A lit fire reaches
//! everyone as a block change; a lit fuse is the machine sweep's to count down.
//!
//! Step B2: the joiner's verified npub (`joiner_author_key`) is the striker's key, passed to
//! `hand_strike::strike` for the keg's lighter row and `ignite`'s `by`; a joiner with no verified
//! key has none, so its keg spares as a guest's does. A strike that spares the striker (a guest's,
//! on a player-built block in a place, or on another player's keg) is refused before anything is
//! believed or paid, with `NotHere`.
use super::*;
use crate::item_actions::ItemNote;

impl HostedServer {
    /// Serve joiner `i`'s strike of the block at `cell` with `held` (in `hand`, from hotbar slot
    /// `hotbar_slot`), if it is one. `false` when it is not a strike (no lighter claimed, or a
    /// block a strike does not answer), and nothing was done: the caller carries on as for any
    /// block use. `true` when the request was answered here, accepted or refused.
    pub(super) fn serve_strike(
        &mut self,
        i: usize,
        seq: u32,
        cell: [i32; 3],
        hotbar_slot: u8,
        hand: crate::hands::Hand,
        held: Option<&crate::item::Item>,
    ) -> bool {
        let Some(held) = held else { return false };
        let Some(lighter) = crate::hand_strike::hand_lighter(Some(held)) else { return false };
        let pos = (cell[0], cell[1], cell[2]);
        let block_at = self.server.world.get_block(pos.0, pos.1, pos.2);
        if !crate::tool_uses::strike_lights(block_at) {
            return false;
        }
        let flame = block_at != crate::block::BLASTING_KEG;
        // Judged as a block use is: alive, in reach of the server's body, and the play mode and
        // plot rules let it touch the cell. A flame on a block is a break of it, so the Commons
        // rule (a block someone else built is theirs) holds as it does for a joiner's edit.
        let may = self.server.players.get(i).is_some_and(|sp| {
            sp.server_simulated
                && sp.is_present_and_alive()
                && crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell)
                && self.remote_may_touch(sp, pos.0, pos.2).is_ok()
        }) && (!flame || self.remote_authored_allows(i, pos.0, pos.1, pos.2, false).is_ok());
        if !may {
            self.refuse_item_action(i, seq, ItemNote::NotHere);
            return true;
        }
        // A guest's strike on a block that spares it (T §7.5) is refused before anything is believed
        // or paid: nothing lit, nothing worn.
        let by = self.joiner_author_key(i);
        if crate::hand_strike::guest_refused(&self.server.world, pos, by.as_ref()) {
            self.refuse_item_action(i, seq, ItemNote::NotHere);
            return true;
        }
        // Nothing to take (a fuse already burning, the fire cap): refused, nothing worn.
        if !crate::hand_strike::would_take(&self.server.world, &self.server.fire, pos) {
            self.refuse_item_action(i, seq, ItemNote::NotHere);
            return true;
        }
        // The believed-tool bound the campfire lighting uses: a lighter the server's copy of the
        // window does not hold is believed within the joiner's bound and refused past it.
        let creative = self.server.play_mode.is_creative();
        let now = self.server.tick_counter;
        let believed = match (held, lighter) {
            (crate::item::Item::Tool(tool), crate::block_use::Lighter::FlintAndSteel) => self.believe_request_tool(i, tool),
            (item @ crate::item::Item::Material(_), crate::block_use::Lighter::Firestarter) if !creative => {
                let believed = self
                    .server
                    .players
                    .get_mut(i)
                    .map(|sp| crate::window_ops::believe_pay(sp, item, 1, now));
                match believed {
                    Some(Ok(n)) => {
                        if n > 0 {
                            self.note_believed_request(i, 0, n, false, now);
                        }
                        true
                    }
                    _ => {
                        self.note_believed_request(i, 0, 0, true, now);
                        false
                    }
                }
            }
            _ => true,
        };
        if !believed {
            // Past the believed-tool bound: a refused strike answers `NotHere` (T §7.5), like every
            // other refusal here, and takes and wears nothing.
            self.refuse_item_action(i, seq, ItemNote::NotHere);
            return true;
        }
        let server = &mut self.server;
        let tick = server.tick_counter;
        let Some(struck) = crate::hand_strike::strike(&mut server.world, &mut server.fire, &server.registry, pos, tick, by.as_ref()) else {
            self.refuse_item_action(i, seq, ItemNote::NotHere);
            return true;
        };
        if struck == crate::hand_strike::Struck::Flame {
            let (x, y, z) = pos;
            let meta = self.server.world.meta_at(x, y, z);
            self.pending_block_changes.push(protocol::BlockChange { x, y, z, new_block: crate::block::FIRE, meta });
        }
        if self.lends_host_world() {
            self.lent_edit_cells.push(pos);
        }
        // Flint and steel wears through the outcome, from the hand it was claimed in.
        let mut window_event = 0;
        let mut wear_held = false;
        if let (crate::item::Item::Tool(tool), crate::block_use::Lighter::FlintAndSteel) = (held, lighter) {
            let slot = self.action_slot(i, hotbar_slot);
            if let Some(sp) = self.server.players.get_mut(i) {
                let event = crate::window_events::WindowEvent::WearWeapon { hand, slot, tool: *tool };
                window_event = crate::window_events::queue(sp, event, now);
                wear_held = window_event != 0;
            }
        }
        self.send_item_outcome(
            i,
            &protocol::ItemActionOutcomePacket {
                seq,
                accepted: true,
                consume_held: 0,
                note: ItemNote::None.to_wire(),
                window_event,
                wear_held,
                bite_after: 0,
            },
        );
        true
    }
}
