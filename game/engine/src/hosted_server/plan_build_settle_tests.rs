//! Tier 3 S6b-2 (Agent 2b1) — the client half of a joined build's settlement against the real host: the build
//! record (`plan_build_client`) on a client bag that mirrors the joiner's copy, cut after the commit and before the
//! outcome or ack. Plan final §5.2 to §5.4 rows C1, C2, C3, C8, C9, §R.1, §R.2. Dedicated only (lent: Agent 2b2).

use super::*;
use crate::inventory::Inventory;
use crate::plan_build_client::{BuildAnswered, PlanBuildsClient};
use crate::window_events::{effective_window_and_debt, WindowEvent};

const STONE: u16 = crate::block::STONE;
const PLANK: u16 = crate::block::OAK_PLANKS;

/// The joined client's side: its bag (a mirror of the copy's window when the cut starts), its records and its
/// inbox's frontier.
struct Client {
    bag: Inventory,
    builds: PlanBuildsClient,
    frontier: u32,
    installs: u64,
}

impl Client {
    fn mirror(hs: &HostedServer, slot: usize) -> Self {
        Client { bag: effective_window_and_debt(&hs.server.players[slot]).window.inv, builds: PlanBuildsClient::default(), frontier: 0, installs: 0 }
    }
    fn send(&mut self, seq: u32, a: [i32; 3], rows: &[(u16, u32)]) {
        assert!(self.builds.sent(seq, a, rows.to_vec(), &mut self.bag, 1, 1, self.installs));
    }
    fn outcome(&mut self, out: &protocol::ItemActionOutcomePacket) -> BuildAnswered {
        self.builds.on_outcome(out, &mut self.bag, self.frontier, self.installs)
    }
    /// A canonical window numbered `event` (a `Replace`) installed.
    fn install(&mut self, event: u32, inv: &Inventory) {
        self.bag = inv.clone();
        self.frontier = self.frontier.max(event);
        self.installs += 1;
    }
    fn count(&self, id: u16) -> u32 {
        crate::plan::inventory_block_count(&self.bag, id)
    }
}

fn effective(hs: &HostedServer, slot: usize, id: u16) -> u32 {
    crate::plan::inventory_block_count(&effective_window_and_debt(&hs.server.players[slot]).window.inv, id)
}

/// The client's bag equals the copy's effective window, block by block.
fn assert_twins(hs: &HostedServer, slot: usize, c: &Client, why: &str) {
    for id in [STONE, PLANK] {
        assert_eq!(c.count(id), effective(hs, slot, id), "{why}: block {id}");
    }
}

/// Press the rig's two-cell body (1 stone, 1 plank) with the client's record made at the send.
fn press_recorded(hs: &mut HostedServer, u: &mut Up, c: &mut Client, seq: u32, a: [i32; 3]) -> protocol::ItemActionOutcomePacket {
    let (marker, rows) = quote(hs, u, 1, a, 0, 0).expect("Ready");
    c.send(seq, a, &rows);
    let out = press(hs, u, seq, 1, a, 0, marker, 0, &rows);
    assert!(out.accepted, "{:?}", refused(&out));
    assert!(out.window_event > 0);
    out
}

/// C1 — the outcome arrives after the panel closed and the ledger evicted the request: the record applies the
/// lock at N and the bags are equal.
#[test]
fn c1_an_evicted_ledger_entry_still_settles_by_the_record() {
    let (_g, mut hs, mut u, a) = ready_rig("s-c1");
    let slot = u.j.slot;
    give(&mut hs, slot, STONE, 3);
    give(&mut hs, slot, PLANK, 2);
    let mut c = Client::mirror(&hs, slot);
    let mut ledger = crate::joiner_actions::JoinerActions::default();
    let pending = |kind| crate::joiner_actions::Pending { kind, mob: None, hotbar_slot: 0, held: None, hand: crate::hands::Hand::Main };
    let seq = ledger.record(pending(crate::joiner_actions::Asked::PlanBuild { anchor: a }), 0);
    let out = press_recorded(&mut hs, &mut u, &mut c, seq, a);
    assert!(hs.server.players[slot].lock_unsaved.get(), "§R.2 (b): set at the commit");
    for _ in 0..300 {
        ledger.record(pending(crate::joiner_actions::Asked::Eat), 0);
    }
    assert!(ledger.take(seq).is_none(), "the ledger evicted the build's request");
    let answered = c.outcome(&out);
    assert_eq!(answered, BuildAnswered::Accepted { took: 0, short: 0 }, "the send-time prediction already took the lock");
    assert!(crate::plan_build_client::settle_ledger(&answered, &mut ledger, seq), "the record answered it");
    assert_eq!(c.builds.len(), 0);
    crate::window_events::apply_through(&mut hs.server.players[slot], out.window_event, 0);
    assert_twins(&hs, slot, &c, "C1");
    assert_eq!((c.count(STONE), c.count(PLANK)), (2, 1));
}

/// C2 — 300 unnumbered carriers ahead of the lock in the client's inbox: the lock lands at N on both copies.
#[test]
fn c2_unnumbered_carriers_ahead_of_the_lock_leave_it_at_n() {
    let (_g, mut hs, mut u, a) = ready_rig("s-c2");
    let slot = u.j.slot;
    give(&mut hs, slot, STONE, 1);
    give(&mut hs, slot, PLANK, 1);
    let mut c = Client::mirror(&hs, slot);
    let out = press_recorded(&mut hs, &mut u, &mut c, 2, a);
    let unnumbered = |seq| crate::remote_client::RequestOutcome::Item(protocol::ItemActionOutcomePacket { seq, accepted: false, consume_held: 0, note: 0, window_event: 0, wear_held: false, bite_after: 0 });
    let mut inbox = crate::window_events::WindowInbox::default();
    let mut items: Vec<_> = (100..400).map(unnumbered).collect();
    items.push(crate::remote_client::RequestOutcome::Item(out.clone()));
    inbox.add(items, Vec::new(), Vec::new());
    let (ordered, _) = inbox.take_ordered();
    assert_eq!(ordered.len(), 301);
    let mut ours = 0;
    for item in ordered {
        if let crate::window_events::InboxItem::Outcome(crate::remote_client::RequestOutcome::Item(o)) = item {
            match c.outcome(&o) {
                BuildAnswered::NotOurs => {}
                BuildAnswered::Accepted { took, short } => {
                    ours += 1;
                    assert_eq!((took, short), (0, 0), "the prediction at send was the whole lock");
                }
                other => panic!("{other:?}"),
            }
        }
    }
    assert_eq!(ours, 1, "the lock lands once");
    crate::window_events::apply_through(&mut hs.server.players[slot], out.window_event, 0);
    assert_twins(&hs, slot, &c, "C2");
}

/// C3 — the joiner dies in the tick after the commit, before the ack: the death `Replace` is built from the
/// effective window (the lock is not in it), drops plus the anchor equal the stone before, and the client record
/// is not applied twice, whichever of the two it hears first.
#[test]
fn c3_a_death_after_the_commit_replaces_and_the_record_applies_once() {
    for replace_first in [false, true] {
        let (_g, mut hs, mut u, a) = ready_rig(if replace_first { "s-c3b" } else { "s-c3a" });
        let slot = u.j.slot;
        give(&mut hs, slot, STONE, 8 + 3);
        let mut c = Client::mirror(&hs, slot);
        let before = c.count(STONE);
        let (marker, rows) = quote_with(&mut hs, &mut u, 1, a, 0, 0, tall()).expect("Ready");
        c.send(2, a, &rows);
        let out = press(&mut hs, &mut u, 2, 1, a, 0, marker, 0, &rows);
        assert!(out.accepted, "{:?}", refused(&out));
        hs.server.world.construction_anchors.get_mut(&(a[0], a[1], a[2])).expect("building").pace_divider = u8::MAX;
        hs.server.players[slot].combat.health = 0.0;
        hs.server.players[slot].combat.dead = true;
        hs.tick();
        let sp = &hs.server.players[slot];
        let (m, window) = sp
            .window_events
            .numbered()
            .find_map(|(seq, e)| if let WindowEvent::Replace { window, .. } = e { Some((seq, window.inv.clone())) } else { None })
            .expect("a death Replace");
        assert!(m > out.window_event, "the Replace is numbered after the lock");
        // The bag goes to a grave (or spills on the ground when no cell takes one): count both.
        let ground: u32 = hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().filter(|(_, e)| e.stack.item == crate::item::Item::Block(STONE)).map(|(_, e)| u32::from(e.stack.count)).sum();
        let graved: u32 = hs.server.world.iter_graves().flat_map(|(_, g)| g.slots.iter().flatten()).filter(|s| s.item == crate::item::Item::Block(STONE)).map(|s| u32::from(s.count)).sum();
        let dropped = ground + graved;
        assert_eq!(dropped, 3, "the stone the lock did not take went with the death");
        let locked: u32 = anchor_at(&hs, a).map_or(0, |d| d.locked_materials.iter().map(|s| u32::from(s.count)).sum());
        let stamped = (1..=8).filter(|dy| hs.server.world.get_block(a[0], a[1] + dy, a[2]) == STONE).count() as u32;
        assert_eq!(dropped + locked + stamped + crate::plan::inventory_block_count(&window, STONE), before, "conserved through the death");
        if replace_first {
            c.install(m, &window);
            assert_eq!(c.outcome(&out), BuildAnswered::Covered, "a Replace at or above N already holds the lock");
        } else {
            assert_eq!(c.outcome(&out), BuildAnswered::Accepted { took: 0, short: 0 });
            c.install(m, &window);
        }
        assert_eq!(c.builds.len(), 0, "the record is gone");
        assert_eq!(c.count(STONE), crate::plan::inventory_block_count(&window, STONE), "the record was not applied twice");
    }
}

/// C8 — the `MAX_PENDING_EVENTS` valve forces N before the ack: raw equals effective, no double take.
#[test]
fn c8_the_valve_forcing_n_takes_nothing_twice() {
    let (_g, mut hs, mut u, a) = ready_rig("s-c8");
    let slot = u.j.slot;
    give(&mut hs, slot, STONE, 2);
    give(&mut hs, slot, PLANK, 2);
    let mut c = Client::mirror(&hs, slot);
    let out = press_recorded(&mut hs, &mut u, &mut c, 2, a);
    let raw_after_commit = held(&hs, slot, STONE);
    let sp = &mut hs.server.players[slot];
    for _ in 0..crate::window_events::MAX_PENDING_EVENTS {
        crate::window_events::queue(sp, WindowEvent::LockMaterials { rows: Vec::new() }, 0);
    }
    assert!(sp.window_events.numbered().all(|(seq, _)| seq > out.window_event), "the valve applied N");
    assert_eq!(held(&hs, slot, STONE), raw_after_commit, "applying N by the valve takes nothing more");
    assert_eq!(held(&hs, slot, STONE), effective(&hs, slot, STONE), "raw equals effective");
    assert_eq!(c.outcome(&out), BuildAnswered::Accepted { took: 0, short: 0 });
    assert_twins(&hs, slot, &c, "C8");
}

/// C9 — client drift (its bag lacks 1 stone): it takes what is there and logs once; the next canonical window
/// corrects it; the host's copy is untouched.
#[test]
fn c9_a_drifted_client_takes_what_is_there_and_the_next_window_corrects_it() {
    let (_g, mut hs, mut u, a) = ready_rig("s-c9");
    let slot = u.j.slot;
    give(&mut hs, slot, STONE, 1);
    give(&mut hs, slot, PLANK, 1);
    let mut c = Client::mirror(&hs, slot);
    assert!(crate::plan::lock_rows(&[(STONE, 1)], &mut c.bag).is_ok(), "the drift");
    let out = press_recorded(&mut hs, &mut u, &mut c, 2, a);
    let host = (held(&hs, slot, STONE), held(&hs, slot, PLANK));
    assert_eq!(c.outcome(&out), BuildAnswered::Accepted { took: 0, short: 1 });
    assert_eq!(c.builds.shorts, 1, "logged once");
    assert_eq!((held(&hs, slot, STONE), held(&hs, slot, PLANK)), host, "the host's copy is untouched");
    c.install(out.window_event + 1, &effective_window_and_debt(&hs.server.players[slot]).window.inv);
    assert_twins(&hs, slot, &c, "C9 after the next canonical window");
}

/// §5.4's `a_lock_is_computed_from_the_effective_window`, as §R.1 changed it: the lock is judged on the raw copy
/// (a lock needing a waiting grant is `NeedsMaterials`, `a_lock_needing_a_waiting_grant_is_needs_materials`); a
/// waiting grant the lock does not need stays waiting, is applied after the lock on both copies at its ack, and the
/// copies agree.
#[test]
fn a_lock_is_computed_from_the_effective_window() {
    let (_g, mut hs, mut u, a) = ready_rig("s-eff");
    let slot = u.j.slot;
    give(&mut hs, slot, STONE, 1);
    give(&mut hs, slot, PLANK, 1);
    let mut c = Client::mirror(&hs, slot);
    let g = crate::window_events::queue(&mut hs.server.players[slot], WindowEvent::Grant(ItemStack::new_block(STONE, 1)), 0);
    let out = press_recorded(&mut hs, &mut u, &mut c, 2, a);
    assert!(g < out.window_event);
    assert_eq!(effective(&hs, slot, STONE), 1, "the effective window holds the waiting grant, not the lock");
    // The client applies the grant at its turn, then the lock.
    c.bag.add_item(ItemStack::new_block(STONE, 1));
    assert_eq!(c.outcome(&out), BuildAnswered::Accepted { took: 0, short: 0 });
    crate::window_events::apply_through(&mut hs.server.players[slot], out.window_event, 0);
    assert_eq!(held(&hs, slot, STONE), 1);
    assert_twins(&hs, slot, &c, "after the grant and the lock");
}
