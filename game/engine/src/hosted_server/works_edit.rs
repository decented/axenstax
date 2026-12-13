//! A joiner's Foundation Stone and Keystone (Spec W §3.3, §3.4, §7): the authority's rules for the two blocks a person
//! places to raise a Great Work, the same in Mirror and Strict, on a dedicated server and on a host that lends its
//! world.
//!
//! - **The Foundation Stone** is an ordinary block any signed-in joiner may place; what it may begin is judged when a
//!   Work is chosen at it (`works::pick`).
//! - **A Keystone** is an ordinary block too, except into a socket of a Work in its Keystones step: there
//!   `works::sockets::judge_joined` says whose it is, as the persona the server verified and never as the home credit.
//! - **Keyless** joiners place neither: nobody could be named for it.
//! - **Asleep** (`--no-lend`): neither, as no Work can be raised there.
//!
//! **Custody.** The judge runs in `validate_block_edit_as`, before Mirror settles the placement and before Strict stages
//! it, so a refusal takes nothing from the server's copy. A Mirror client has already taken the block from its own
//! bag, so it is handed back ([`HostedServer::refund_refused_work_block`]). The setter is written in the one shared
//! world half (`apply_edit_world`), right after the block: both land or neither does.

use super::*;
use crate::works::sockets::{self, Judged};

/// `RefusedUse::kind` for a refused placement: no use, so the client has nothing to undo and only shows the note. Not a
/// `UseKind`.
pub(crate) const PLACEMENT_NOTICE: u8 = u8::MAX;

/// Is `b` one of the two blocks a person places to raise a Great Work?
pub(crate) const fn is_work_block(b: crate::block::BlockId) -> bool {
    matches!(b, crate::block::WORK_STONE | crate::block::WORK_KEYSTONE)
}

impl HostedServer {
    /// Why joiner `i` may not place the Foundation Stone or Keystone of `bc`. `None` for any other block, and for a
    /// placement these rules allow (every ordinary edit rule still applies).
    pub(super) fn work_placement_refusal(&self, i: usize, bc: &protocol::BlockChange, held: (u8, u16)) -> Option<EditRefusal> {
        if !is_work_block(bc.new_block) {
            return None;
        }
        if self.mirrors_host_plots() || crate::works::pick::asleep() {
            return Some(EditRefusal::WorksAsleep);
        }
        if self.server.players.get(i).and_then(|sp| sp.verified_pubkey).is_none() {
            return Some(EditRefusal::SignIn);
        }
        // The block comes from the hand the edit names, as an honest placement's does: never out of a tool or a use.
        if !self.server.play_mode.is_creative()
            && crate::joiner_inventory::Hand::from_wire(held.0, held.1, &self.server.registry) != crate::joiner_inventory::Hand::Places(bc.new_block)
        {
            return Some(EditRefusal::Malformed);
        }
        self.joined_keystone(i, bc)?.err().map(EditRefusal::Socket)
    }

    /// The judge's word on joiner `i`'s Keystone into a Great Work's socket; `None` when `bc` is no such placement.
    pub(super) fn joined_keystone(&self, i: usize, bc: &protocol::BlockChange) -> Option<Result<Judged, sockets::Refusal>> {
        if bc.new_block != crate::block::WORK_KEYSTONE {
            return None;
        }
        let raw = crate::works::keys::joiner(self.server.players.get(i)?.verified_pubkey);
        sockets::judge_joined(&self.server.world, (bc.x, bc.y, bc.z), raw.as_ref())
    }

    /// The Foundation Stone or Keystone of joiner `i`'s refused Mirror placement `bc`, back to its client (the rule a
    /// refused bed follows, [`HostedServer::refund_placement`]), whatever refused it.
    pub(super) fn refund_refused_work_block(&mut self, i: usize, bc: &protocol::BlockChange, tag: Option<&protocol::EditTag>, edit_hand: crate::edit_queue::Hand, slot: usize) {
        if is_work_block(bc.new_block) {
            self.refund_placement(i, bc, tag, edit_hand, slot);
        }
    }

    /// Tell joiner `i` why its Foundation Stone or Keystone was not placed: its client has the block's send-back and has
    /// nothing else to undo. Silent where the reason has no words.
    pub(super) fn tell_refused_work_block(&mut self, i: usize, bc: &protocol::BlockChange, why: EditRefusal) {
        let note = why.note();
        if !is_work_block(bc.new_block) || note == crate::item_actions::ItemNote::None {
            return;
        }
        if let Some(sp) = self.server.players.get_mut(i) {
            sp.refused_uses.push(protocol::RefusedUse { x: bc.x, y: bc.y, z: bc.z, kind: PLACEMENT_NOTICE, note: note.to_wire() });
        }
    }
}
