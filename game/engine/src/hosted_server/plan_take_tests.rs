//! Tier 3 S6b-1 (B4) — `ItemAction::PlanCopy` on rig D (a real dedicated `HostedServer` and a real tapped
//! `RemoteClient`): every way a take is refused against its read's one-use offer, the price rules, the believed
//! paper, and the numbered outcome then the grant at the next number.

use super::*;
use crate::item::{Item, ItemStack};
use crate::item_actions::ItemNote;
use crate::remote_client::RequestOutcome;

fn paper() -> Item {
    Item::Block(crate::block::BLUEPRINT_PAPER)
}

/// What the head of a finished read quoted.
#[derive(Clone, Copy, Debug)]
struct Quote {
    seq: u32,
    marker: [u8; 32],
    free: bool,
}

/// Read the plaque at `cell` to its end (the offer opens at the last chunk).
fn offered(hs: &mut HostedServer, a: &mut Reader, cell: (i32, i32, i32)) -> Quote {
    let seq = a.read(cell);
    for _ in 0..40 {
        run(hs, &mut [a], 1);
        if hs.plan_offer(a.j.slot).is_some() {
            break;
        }
    }
    let replies = a.take();
    let Some(PlanBodyReply::Head { marker, free, .. }) = replies.iter().find(|r| matches!(r, PlanBodyReply::Head { .. })).cloned() else {
        panic!("no head in {replies:?}")
    };
    assert_eq!(hs.plan_offer(a.j.slot).map(|o| o.read_seq), Some(seq), "the offer opened");
    Quote { seq, marker, free }
}

/// The answer to one take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Answer {
    accepted: bool,
    note: ItemNote,
    consume_held: u8,
    window_event: u32,
}

const LOOK_AGAIN: Answer = Answer { accepted: false, note: ItemNote::LookAgain, consume_held: 0, window_event: 0 };

/// Send a take (request number `seq`) as the client builds it, then one tick; the server's answer.
fn take_as(hs: &mut HostedServer, a: &mut Reader, seq: u32, read_seq: u32, cell: (i32, i32, i32), marker: [u8; 32], free: bool) -> Answer {
    send_take(a, seq, read_seq, cell, marker, free);
    run(hs, &mut [a], 1);
    answer(a, seq)
}

fn send_take(a: &mut Reader, seq: u32, read_seq: u32, cell: (i32, i32, i32), marker: [u8; 32], free: bool) {
    let pkt = protocol::ItemActionPacket {
        seq,
        action: protocol::ItemAction::PlanCopy { read_seq, cell: [cell.0, cell.1, cell.2], marker, free, hotbar_slot: 0 },
        events_applied: 0,
        hand: crate::hands::Hand::Main,
    };
    a.j.rc.send_item_action(&pkt);
}

fn answer(a: &Reader, seq: u32) -> Answer {
    a.j.rc
        .pending_outcomes
        .iter()
        .find_map(|o| match o {
            RequestOutcome::Item(out) if out.seq == seq => Some(Answer {
                accepted: out.accepted,
                note: ItemNote::from_wire(out.note),
                consume_held: out.consume_held,
                window_event: out.window_event,
            }),
            _ => None,
        })
        .unwrap_or_else(|| panic!("take {seq} was answered"))
}

/// The take of `q`, at its own quote.
fn take(hs: &mut HostedServer, a: &mut Reader, seq: u32, q: Quote, cell: (i32, i32, i32)) -> Answer {
    take_as(hs, a, seq, q.seq, cell, q.marker, q.free)
}

/// Blueprint Paper and Plans in the server's effective copy of slot `slot`'s window.
fn held(hs: &HostedServer, slot: usize) -> (u32, u32) {
    let inv = crate::window_events::effective_inventory(&hs.server.players[slot]);
    let count = |want: &dyn Fn(&Item) -> bool| inv.slots_iter().flatten().filter(|s| want(&s.item)).map(|s| u32::from(s.count)).sum::<u32>();
    (count(&|i| *i == paper()), count(&|i| matches!(i, Item::Plan(_))))
}

fn give_paper(hs: &mut HostedServer, slot: usize, n: u8) {
    hs.server.players[slot].inventory.set_slot(0, Some(ItemStack { item: paper(), count: n }));
}

fn grants(a: &Reader) -> Vec<protocol::InventoryGrantPacket> {
    std::mem::take(&mut *a.grants.lock().unwrap())
}

/// The grant a take's acceptance sends: the Plan placeholder naming `marker`, at `event`.
fn assert_granted(a: &Reader, marker: [u8; 32], event: u32) {
    let g = grants(a);
    assert_eq!(g.len(), 1, "one grant: {g:?}");
    assert_eq!(g[0].item_kind, protocol::item_kind::PLAN);
    assert_eq!(g[0].count, 1);
    assert_eq!(g[0].full_item, protocol::WireItem::Plan { marker, developed: true }, "it names the canonical copy");
    assert_eq!(g[0].window_event, event, "the grant is the event after the outcome's");
}

// ── Paid, believed and free ──────────────────────────────────────────────────────────────────────

/// A paid copy with the paper in the server's copy: one paper taken at the outcome's numbered event N, the
/// Plan granted at N + 1, nothing believed.
#[test]
fn a_paid_copy_debits_at_its_numbered_event_before_the_grant() {
    let (_g, mut hs, mut a, cell, kept) = setup("take-paid", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 3);
    let q = offered(&mut hs, &mut a, cell);
    assert!(!q.free, "Survival, no Place: paid");
    assert_eq!(q.marker, marker(&crate::plan_copy::canonical_copy(&kept)));
    let before = hs.server.players[slot].window_events.last_number();
    let got = take(&mut hs, &mut a, 900, q, cell);
    assert!(got.accepted && got.note == ItemNote::None, "{got:?}");
    assert_eq!(got.consume_held, 1, "the client spends its paper");
    assert_eq!(got.window_event, before + 1, "the outcome carries the next number");
    assert_granted(&a, q.marker, got.window_event + 1);
    assert_eq!(held(&hs, slot), (2, 1), "one paper gone, one Plan in");
    assert_eq!(hs.server.players[slot].possession.use_believed, 0, "nothing believed");
}

/// The wire order of a take's answer: the client hears the numbered outcome before the grant at the next number
/// (mutation check of B4: a grant sent first, at the right number, is told apart only by this order).
struct Order {
    inner: Box<dyn crate::transport::ClientTransport>,
    seen: Arc<Mutex<Vec<PacketType>>>,
}

impl crate::transport::ClientTransport for Order {
    fn send_to_server(&self, data: &[u8]) {
        self.inner.send_to_server(data);
    }
    fn try_recv_from_server(&self) -> Option<Packet> {
        let p = self.inner.try_recv_from_server()?;
        if let Some((t @ (PacketType::ItemActionOutcome | PacketType::InventoryGrant), _)) = protocol::deserialize_header(&p) {
            self.seen.lock().unwrap().push(t);
        }
        Some(p)
    }
    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
}

#[test]
fn the_outcome_reaches_the_client_before_the_grant() {
    let (_g, mut hs, mut a, cell, _) = setup("take-order", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    let q = offered(&mut hs, &mut a, cell);
    let seen: Arc<Mutex<Vec<PacketType>>> = Default::default();
    let s = seen.clone();
    a.j.rc.wrap_transport_for_test(move |inner| Box::new(Order { inner, seen: s }));
    let got = take(&mut hs, &mut a, 905, q, cell);
    assert!(got.accepted, "{got:?}");
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(*seen.lock().unwrap(), vec![PacketType::ItemActionOutcome, PacketType::InventoryGrant]);
}

/// A paid copy the server's copy holds no paper for: believed (one unit of the bound), still a numbered `Take`
/// of nothing, so no shortfall is logged, and the client spends its own paper.
#[test]
fn a_believed_copy_is_numbered_and_logs_no_shortfall() {
    let (_g, mut hs, mut a, cell, _) = setup("take-believed", &typed_plan(1));
    let slot = a.j.slot;
    let q = offered(&mut hs, &mut a, cell);
    let got = take(&mut hs, &mut a, 901, q, cell);
    assert!(got.accepted, "{got:?}");
    assert_eq!(got.consume_held, 1);
    assert_ne!(got.window_event, 0, "numbered even when believed");
    assert_granted(&a, q.marker, got.window_event + 1);
    assert_eq!(held(&hs, slot), (0, 1));
    let p = &hs.server.players[slot].possession;
    assert_eq!(p.use_believed, 1, "one paper believed");
    assert_eq!(p.use_refused, 0);
}

/// Past the believed bound, a paid copy with no paper in the server's copy is refused and says so.
#[test]
fn a_copy_past_the_believed_bound_is_refused_and_says_so() {
    let (_g, mut hs, mut a, cell, _) = setup("take-bound", &typed_plan(1));
    let slot = a.j.slot;
    let q = offered(&mut hs, &mut a, cell);
    let now = hs.server.tick_counter;
    while hs.server.players[slot].container_sent.believed.try_take(1, now) {}
    let got = take(&mut hs, &mut a, 902, q, cell);
    assert_eq!((got.accepted, got.note), (false, ItemNote::NothingToTake));
    assert!(grants(&a).is_empty());
    assert_eq!(held(&hs, slot), (0, 0));
    assert_eq!(hs.server.players[slot].possession.use_refused, 1);
}

/// A host in Creative quotes free: a numbered `Take` of nothing, no paper spent, the grant next.
#[test]
fn a_free_copy_is_still_a_numbered_outcome() {
    let (_g, mut hs, mut a, cell, _) = setup("take-free", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    hs.server.play_mode = crate::play_mode::PlayMode::Creative;
    let q = offered(&mut hs, &mut a, cell);
    assert!(q.free);
    let got = take(&mut hs, &mut a, 903, q, cell);
    assert!(got.accepted && got.consume_held == 0, "{got:?}");
    assert_ne!(got.window_event, 0);
    assert_granted(&a, q.marker, got.window_event + 1);
    assert_eq!(held(&hs, slot), (1, 1), "the paper stays");
}

/// The price moves between the read and the take: quoted paid and free now is taken free; quoted free and
/// paid now is `LookAgain`, nothing paid.
#[test]
fn a_price_that_moved_since_the_quote_is_taken_free_or_looked_at_again() {
    let (_g, mut hs, mut a, cell, _) = setup("take-price", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 2);
    let q = offered(&mut hs, &mut a, cell);
    hs.server.play_mode = crate::play_mode::PlayMode::Creative;
    let got = take(&mut hs, &mut a, 904, q, cell);
    assert!(got.accepted && got.consume_held == 0, "fell to free: {got:?}");
    assert_eq!(held(&hs, slot), (2, 1));
    let _ = grants(&a);
    run(&mut hs, &mut [&mut a], READ_REFILL_TICKS);
    let q = offered(&mut hs, &mut a, cell);
    assert!(q.free);
    hs.server.play_mode = crate::play_mode::PlayMode::Survival;
    assert_eq!(take(&mut hs, &mut a, 905, q, cell), LOOK_AGAIN, "rose to paid");
    assert_eq!(held(&hs, slot), (2, 1), "nothing paid");
}

/// No room in the server's copy for the Plan: `InventoryFull`, the paper kept.
#[test]
fn a_copy_with_no_room_on_the_host_is_refused_and_keeps_the_paper() {
    let (_g, mut hs, mut a, cell, _) = setup("take-full", &typed_plan(1));
    let slot = a.j.slot;
    let q = offered(&mut hs, &mut a, cell);
    let inv = &mut hs.server.players[slot].inventory;
    let n = inv.slots_iter().count();
    for s in 0..n {
        inv.set_slot(s, Some(ItemStack { item: if s == 0 { paper() } else { Item::Block(crate::block::STONE) }, count: 64 }));
    }
    let got = take(&mut hs, &mut a, 906, q, cell);
    assert_eq!((got.accepted, got.note), (false, ItemNote::InventoryFull));
    assert_eq!(held(&hs, slot), (64, 0));
    assert!(grants(&a).is_empty());
}

// ── The offer ──────────────────────────────────────────────────────────────────────────────────

/// A take with no read on this connection finds no offer: `LookAgain`, nothing paid.
#[test]
fn a_take_with_no_offer_is_refused_and_pays_nothing() {
    let (_g, mut hs, mut a, cell, kept) = setup("take-none", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    let m = marker(&crate::plan_copy::canonical_copy(&kept));
    assert_eq!(take_as(&mut hs, &mut a, 907, 1, cell, m, false), LOOK_AGAIN);
    assert_eq!(held(&hs, slot), (1, 0));
    assert!(grants(&a).is_empty());
}

/// The same take twice (one packet replayed, and again in a later tick): the first is accepted, every other
/// finds the offer spent. One paper, one Plan.
#[test]
fn a_replayed_take_spends_no_second_paper() {
    let (_g, mut hs, mut a, cell, _) = setup("take-replay", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 3);
    let q = offered(&mut hs, &mut a, cell);
    send_take(&mut a, 908, q.seq, cell, q.marker, q.free);
    send_take(&mut a, 909, q.seq, cell, q.marker, q.free);
    run(&mut hs, &mut [&mut a], 1);
    assert!(answer(&a, 908).accepted);
    assert_eq!(answer(&a, 909), LOOK_AGAIN, "replayed in the same tick");
    assert_eq!(take(&mut hs, &mut a, 910, q, cell), LOOK_AGAIN, "replayed a tick later");
    assert_eq!(held(&hs, slot), (2, 1));
    assert_eq!(grants(&a).len(), 1);
}

/// A take while the offer is exactly `OFFER_LIFE_TICKS` old is served; one tick later the offer is gone.
#[test]
fn an_offer_older_than_its_life_is_refused() {
    let (_g, mut hs, mut a, cell, _) = setup("take-life", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 2);
    let q = offered(&mut hs, &mut a, cell);
    let issued = hs.plan_offer(slot).unwrap().issued_at;
    while hs.server_tick < issued + OFFER_LIFE_TICKS {
        run(&mut hs, &mut [&mut a], 1);
    }
    assert!(take(&mut hs, &mut a, 911, q, cell).accepted, "at its life");
    let _ = grants(&a);
    let q = offered(&mut hs, &mut a, cell);
    let issued = hs.plan_offer(slot).unwrap().issued_at;
    while hs.server_tick < issued + OFFER_LIFE_TICKS + 1 {
        run(&mut hs, &mut [&mut a], 1);
    }
    assert_eq!(take(&mut hs, &mut a, 912, q, cell), LOOK_AGAIN, "past it");
    assert_eq!(held(&hs, slot), (1, 1));
}

/// A take that differs from its offer in any field it names is `LookAgain` and spends the offer: the read
/// number, the cell, the marker, the quoted price.
#[test]
fn a_take_that_differs_from_its_offer_is_refused() {
    let (_g, mut hs, mut a, cell, _) = setup("take-tamper", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 4);
    let other = (cell.0, cell.1 + 1, cell.2);
    let mut seq = 920;
    for case in 0..4 {
        let q = offered(&mut hs, &mut a, cell);
        let (read_seq, at, mut m, free) = (q.seq, cell, q.marker, q.free);
        let got = match case {
            0 => take_as(&mut hs, &mut a, seq, read_seq + 1, at, m, free),
            1 => take_as(&mut hs, &mut a, seq, read_seq, other, m, free),
            2 => {
                m[0] ^= 1;
                take_as(&mut hs, &mut a, seq, read_seq, at, m, free)
            }
            _ => take_as(&mut hs, &mut a, seq, read_seq, at, m, !free),
        };
        assert_eq!(got, LOOK_AGAIN, "case {case}");
        assert!(hs.plan_offer(slot).is_none(), "case {case}: the offer is spent");
        seq += 1;
    }
    assert_eq!(held(&hs, slot), (4, 0), "nothing paid");
    assert!(grants(&a).is_empty());
}

/// Another connection in the same slot (a new attachment) cannot spend the last one's offer.
#[test]
fn a_reused_slot_cannot_spend_the_last_joiners_offer() {
    let (_g, mut hs, mut a, cell, _) = setup("take-attach", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    let q = offered(&mut hs, &mut a, cell);
    hs.server.players[slot].attach_gen += 1;
    send_take(&mut a, 930, q.seq, cell, q.marker, q.free);
    hs.tick();
    a.j.take_in();
    assert_eq!(answer(&a, 930), LOOK_AGAIN);
    assert_eq!(held(&hs, slot), (1, 0));
}

/// A new life between the read and the take (the take arrives in the tick the life changed): `LookAgain`.
#[test]
fn a_respawn_between_read_and_take_spends_no_offer() {
    let (_g, mut hs, mut a, cell, _) = setup("take-life-change", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    let q = offered(&mut hs, &mut a, cell);
    hs.server.players[slot].respawns += 1;
    send_take(&mut a, 931, q.seq, cell, q.marker, q.free);
    hs.tick();
    a.j.take_in();
    assert_eq!(answer(&a, 931), LOOK_AGAIN);
    assert_eq!(held(&hs, slot), (1, 0));
}

// ── The world between the read and the take ─────────────────────────────────────────────────────

/// The plaque broken between the offer and the take: `LookAgain`, nothing paid.
#[test]
fn a_plaque_broken_between_read_and_take_answers_look_again() {
    let (_g, mut hs, mut a, cell, _) = setup("take-broken", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    let q = offered(&mut hs, &mut a, cell);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    assert_eq!(take(&mut hs, &mut a, 940, q, cell), LOOK_AGAIN);
    assert_eq!(held(&hs, slot), (1, 0));
}

/// Rebuilt with another design between the offer and the take: `LookAgain`. Rebuilt with the IDENTICAL design
/// (same canonical marker, same price): it is the same Plan, so the take is served (pinned by canonical
/// marker, not by design alone).
#[test]
fn a_plaque_rebuilt_between_read_and_take_hands_the_same_copy_only_for_the_same_design() {
    let (_g, mut hs, mut a, cell, _) = setup("take-rebuilt", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 2);
    let q = offered(&mut hs, &mut a, cell);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    let mut other = typed_plan(1);
    other.cells[1].block_id = crate::block::COBBLESTONE;
    plaque(&mut hs, cell, &other);
    assert_eq!(take(&mut hs, &mut a, 941, q, cell), LOOK_AGAIN, "another design");
    run(&mut hs, &mut [&mut a], READ_REFILL_TICKS);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    plaque(&mut hs, cell, &typed_plan(1));
    let q = offered(&mut hs, &mut a, cell);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    plaque(&mut hs, cell, &typed_plan(1));
    let got = take(&mut hs, &mut a, 942, q, cell);
    assert!(got.accepted, "the identical design: {got:?}");
    assert_granted(&a, q.marker, got.window_event + 1);
    assert_eq!(held(&hs, slot), (1, 1));
}

/// The plaque's mark refused in the world's file between the offer and the take: `LookAgain`.
#[test]
fn a_mark_refused_between_offer_and_take_answers_look_again() {
    let key = MarkKey([0x5a; 32]);
    let (_g, mut hs, mut a, cell, _) = setup("take-refused", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(key);
    let q = offered(&mut hs, &mut a, cell);
    refuse_file(&hs, &[key]);
    send_take(&mut a, 943, q.seq, cell, q.marker, q.free);
    hs.tick();
    a.j.take_in();
    assert_eq!(answer(&a, 943), LOOK_AGAIN);
    assert_eq!(held(&hs, slot), (1, 0));
}

/// A binding left on a cell that is no longer a plaque (a write no hook saw) is retired by the machine step's
/// real `plan_keep::sweep`; a take after it is `LookAgain`.
#[test]
fn a_binding_retired_by_the_sweep_between_read_and_take_answers_look_again() {
    let (_g, mut hs, mut a, cell, _) = setup("take-sweep", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 1);
    let q = offered(&mut hs, &mut a, cell);
    let binding = hs.server.world.plan_keep.binding(cell).expect("bound");
    let row = hs.server.world.architect_plaques[&cell].clone();
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    // As a raw chunk write leaves it: air, with the binding and the row still there.
    hs.server.world.architect_plaques.insert(cell, row);
    hs.server.world.plan_keep.bind_raw(cell, binding);
    assert!(hs.server.world.plan_keep.binding(cell).is_some());
    assert!(crate::plan_keep::sweep(&mut hs.server.world) >= 1, "the machine step's sweep");
    assert_eq!(hs.server.world.plan_keep.binding(cell), None, "the sweep retired it");
    assert_eq!(take(&mut hs, &mut a, 944, q, cell), LOOK_AGAIN);
    assert_eq!(held(&hs, slot), (1, 0));
}

// ── Strict ──────────────────────────────────────────────────────────────────────────────────────

/// A typed `PlanCopy` from a Strict seat (an honest client sends none) is refused as a world fact, `NotHere`,
/// with no correction; the seat stays.
#[test]
fn a_strict_seats_typed_take_is_refused_and_the_seat_stays() {
    use crate::action_identity::ActionFate;
    use crate::action_wire::ActionIntent;
    let mut r = super::super::c3d_strict_tests::strict_rig("plan-take-strict");
    let action = r.next();
    let req = protocol::ItemActionPacket {
        seq: action.seq as u32,
        action: protocol::ItemAction::PlanCopy { read_seq: 1, cell: [40, 80, 42], marker: [7; 32], free: false, hotbar_slot: 0 },
        events_applied: action.events_applied,
        hand: crate::hands::Hand::Main,
    };
    r.send(action, ActionIntent::Item(req));
    r.hs.tick();
    let row = r.row(action).expect("a terminal result");
    assert_eq!(row.fate, ActionFate::Refused);
    assert_eq!(r.sp().strict_refusals.world_fact, 1, "a world-fact refusal, nothing corrected");
    assert!(!r.hs.disconnected[r.i] && r.sp().connected, "the seat stays");
    let (outs, _) = super::super::c3d_strict_tests::outcomes(&r.client);
    let out = outs.iter().find(|o| o.seq == action.seq as u32).expect("the outcome");
    assert_eq!((out.accepted, ItemNote::from_wire(out.note)), (false, ItemNote::NotHere));
}

// ── Independent review of B1 to B3, fix 5: an equivalent replacement, whatever the tick order ──────────

/// `typed_plan(1)` with another lineage hash: another kept body (another source marker), the same canonical copy.
fn relineaged() -> crate::plan::PlanData {
    let mut p = typed_plan(1);
    p.derivation_chain[0].plan_hash = crate::plan_wash::link_hash(&[0x77; 32]);
    p
}

/// A plaque rebuilt with a body of another lineage but the same canonical copy and price keeps the offer: a
/// take after the host's next tick (the recheck has run) and a take in the same tick are both served.
#[test]
fn an_equivalent_replacement_keeps_the_offer_whatever_the_tick_order() {
    let (_g, mut hs, mut a, cell, kept) = setup("take-equivalent", &typed_plan(1));
    let slot = a.j.slot;
    give_paper(&mut hs, slot, 2);
    let other = crate::plan_wash::washed(&relineaged());
    assert_ne!(marker(&other), marker(&kept), "another source");
    assert_eq!(
        marker(&crate::plan_copy::canonical_copy(&other)),
        marker(&crate::plan_copy::canonical_copy(&kept)),
        "the same canonical copy"
    );
    // Replaced, then a tick (the recheck sees the new source), then the take.
    let q = offered(&mut hs, &mut a, cell);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    plaque(&mut hs, cell, &relineaged());
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_offer(slot).is_some(), "the recheck kept the offer");
    let got = take(&mut hs, &mut a, 950, q, cell);
    assert!(got.accepted, "after a tick: {got:?}");
    let _ = grants(&a);
    // Replaced, and the take in the same tick.
    let q = offered(&mut hs, &mut a, cell);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    plaque(&mut hs, cell, &typed_plan(1));
    let got = take(&mut hs, &mut a, 951, q, cell);
    assert!(got.accepted, "in the same tick: {got:?}");
    assert_eq!(held(&hs, slot), (0, 2));
}

/// An offer quoted free whose copy costs paper now is dropped at the host's tick and the client told (as a take
/// in that tick is `LookAgain`): the price is judged the same way whenever it is looked at.
#[test]
fn an_offer_quoted_free_is_dropped_at_the_tick_once_the_copy_costs_paper() {
    let (_g, mut hs, mut a, cell, _) = setup("take-price-tick", &typed_plan(1));
    let slot = a.j.slot;
    hs.server.play_mode = crate::play_mode::PlayMode::Creative;
    let q = offered(&mut hs, &mut a, cell);
    assert!(q.free);
    hs.server.play_mode = crate::play_mode::PlayMode::Survival;
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_offer(slot).is_none(), "dropped at the tick");
    assert_eq!(nones(&a.take()), vec![(q.seq, NoBody::Changed)]);
}
