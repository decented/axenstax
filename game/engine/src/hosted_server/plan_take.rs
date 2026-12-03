//! Tier 3 S6b-1 (B4) — `ItemAction::PlanCopy` (17): a Mirror joiner's take of the copy its read was offered
//! (plan §4.3). One call judges and commits (F2):
//!
//! 1. the seat may take now (`plan_read_not_now`), else `NotNow`;
//! 2. **the offer** is taken out (spent, whatever follows) and must name this connection, life, read, cell and
//!    canonical marker, and be at most [`OFFER_LIFE_TICKS`] old, else `LookAgain` (a replay, a stale or tampered
//!    take, a take with no read: nothing paid);
//! 3. reach, else `OutOfReach`; 4. the plaque, its kept body, the world's refused marks (own and ancestors) and
//!    the canonical copy's marker again, else `LookAgain`;
//! 5. room for the Plan in the seat's effective window, else `InventoryFull`;
//! 6. the price: the take must quote the offer's; a copy quoted paid and free now is taken free, one quoted free
//!    and paid now is `LookAgain`;
//! 7. paid: one Blueprint Paper, believed within the believed bound (`window_ops::believe_pay`), else
//!    `NothingToTake`;
//! 8. a **numbered** `Take` of what the server's copy owes (0 when believed or free: a numbered no-op) as window
//!    event N, carried by the outcome; 9. the Plan placeholder granted as event N + 1.

use super::*;
use crate::item_actions::ItemNote;

/// What a Plan copy's owed take says in a shortfall's log line.
const HOW: &str = "for a Plan copy";

impl HostedServer {
    /// Slot `i`'s `PlanCopy` (request `seq`). Always answered.
    pub(crate) fn serve_plan_copy(
        &mut self,
        i: usize,
        seq: u32,
        read_seq: u32,
        cell: [i32; 3],
        marker: [u8; 32],
        free: bool,
        hotbar_slot: u8,
    ) {
        if std::hint::black_box(true) {
            return self.refuse_item_action(i, seq, ItemNote::LookAgain); // RED stub
        }
        match self.judge_plan_copy(i, read_seq, cell, marker, free) {
            Ok(free_now) => self.pay_and_grant_plan_copy(i, seq, marker, free_now, hotbar_slot),
            Err(note) => self.refuse_item_action(i, seq, note),
        }
    }

    /// Steps 1 to 6: `Ok(free)` the take may go at that price.
    fn judge_plan_copy(&mut self, i: usize, read_seq: u32, cell: [i32; 3], marker: [u8; 32], free: bool) -> Result<bool, ItemNote> {
        if self.plan_read_not_now(i) {
            return Err(ItemNote::NotNow);
        }
        // The offer is spent here, whatever the answer.
        let offer = self.take_plan_offer(i).ok_or(ItemNote::LookAgain)?;
        let now = self.server_tick;
        if self.plan_who(i) != Some(offer.who)
            || offer.read_seq != read_seq
            || offer.cell != cell
            || offer.marker != marker
            || now.saturating_sub(offer.issued_at) > OFFER_LIFE_TICKS
        {
            return Err(ItemNote::LookAgain);
        }
        match self.plan_cell_check(i, cell) {
            Ok(()) => {}
            Err(NoBody::OutOfReach) => return Err(ItemNote::OutOfReach),
            Err(_) => return Err(ItemNote::LookAgain),
        }
        let c = (cell[0], cell[1], cell[2]);
        let body = crate::plan_copy::body_for(&mut self.server.world, c).map_err(|_| ItemNote::LookAgain)?;
        let path = crate::refused_marks::path(&crate::save::world_dir(&self.server.world_name));
        if self.plan_bodies.refused.now(&path).refuses_plaque(&self.server.world, c) {
            return Err(ItemNote::LookAgain);
        }
        let canonical = crate::plan_copy::canonical_copy(&body);
        if crate::plan::marker(&canonical) != offer.marker {
            return Err(ItemNote::LookAgain);
        }
        let placeholder = plan_stack(marker);
        let mut inv = crate::window_events::effective_inventory(&self.server.players[i]);
        if inv.add_item(placeholder).is_some() {
            return Err(ItemNote::InventoryFull);
        }
        let free_now = crate::places::copy_is_free(&self.server.world, c.0, c.2) || self.hearth_creative();
        if free != offer.free || (offer.free && !free_now) {
            return Err(ItemNote::LookAgain);
        }
        Ok(free_now)
    }

    /// Steps 7 to 9: pay (or not), the numbered outcome, then the grant at the next number.
    fn pay_and_grant_plan_copy(&mut self, i: usize, seq: u32, marker: [u8; 32], free: bool, hotbar_slot: u8) {
        let now = self.server.tick_counter;
        let paper = crate::item::Item::Block(crate::block::BLUEPRINT_PAPER);
        let mut owed = 0u8;
        if !free {
            let paid = crate::window_ops::believe_pay(&mut self.server.players[i], &paper, 1, now);
            match paid {
                Ok(believed) => {
                    if believed > 0 {
                        self.note_believed_use(i, believed, 0, now);
                    }
                    owed = u8::from(believed == 0);
                }
                Err(short) => {
                    self.note_believed_use(i, 0, short, now);
                    return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
                }
            }
        }
        let sp = &mut self.server.players[i];
        let slot = if hotbar_slot < 9 { usize::from(hotbar_slot) } else { sp.hotbar_slot };
        let take = crate::window_events::WindowEvent::Take { slot, hand: crate::hands::Hand::Main, item: paper, n: owed, how: HOW };
        let n = crate::window_events::queue(sp, take, now);
        let grant = crate::window_events::queue(sp, crate::window_events::WindowEvent::Grant(plan_stack(marker)), now);
        debug_assert_eq!(grant, n + 1, "nothing between the outcome's event and the grant's");
        self.send_item_outcome(
            i,
            &protocol::ItemActionOutcomePacket {
                seq,
                accepted: true,
                consume_held: u8::from(!free),
                note: ItemNote::None.to_wire(),
                window_event: n,
                wear_held: false,
                bite_after: 0,
            },
        );
        let pkt = protocol::InventoryGrantPacket {
            item_kind: protocol::item_kind::PLAN,
            item_id: 0,
            count: 1,
            full_item: protocol::WireItem::Plan { marker, developed: true },
            window_event: grant,
        };
        self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::InventoryGrant, &pkt));
    }
}

/// One Plan placeholder naming `marker` (the server never holds a joiner's Plan body).
fn plan_stack(marker: [u8; 32]) -> crate::item::ItemStack {
    crate::item::ItemStack { item: crate::item::Item::Plan(crate::plan::PlanData::marker_placeholder(marker, true)), count: 1 }
}
