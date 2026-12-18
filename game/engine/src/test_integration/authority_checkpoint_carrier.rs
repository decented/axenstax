//! Carrier narrow fix (note 21): a checkpoint never captures a joined seat's
//! raw bag while its exchange with the client is open. It writes the raw
//! server copy and leaves out the waiting window events (`players.rs`), and a
//! Plan loses its marker there (`plan.rs`, `#[serde(skip)]`), so each of these
//! states is refused with `Unrestorable` instead. The pack-carrier case (an
//! accepted, un-acknowledged Deposit) is driven through the real dispatch in
//! `hosted_server/pack_tests/carrier.rs`.

use super::authority_checkpoint::{fixture, settle};
use crate::authority_checkpoint::CheckpointError;
use crate::item::{Item, ItemStack};
use crate::save::WorldsRootGuard;

fn refused(h: &mut crate::test_harness::TestHost) -> String {
    settle(h);
    h.server.persist_authority().expect("the fixture persists");
    match h.server.checkpoint() {
        Err(CheckpointError::Unrestorable(why)) => why,
        other => panic!("expected an Unrestorable refusal, got {:?}", other.map(|bytes| bytes.len())),
    }
}

#[test]
fn checkpoint_refuses_a_seat_with_waiting_window_events() {
    let _root = WorldsRootGuard::new("carrier-ckpt-waiting");
    let mut h = fixture("carrier-ckpt-waiting", 1);
    let now = h.server.tick_counter;
    crate::window_events::queue(&mut h.server.players[1], crate::window_events::WindowEvent::Grant(ItemStack::new_block(crate::block::STONE, 1)), now);
    let why = refused(&mut h);
    assert!(why.contains("window events"), "{why}");
}

#[test]
fn checkpoint_refuses_a_seat_with_a_plan_in_a_joined_bag() {
    let _root = WorldsRootGuard::new("carrier-ckpt-plan");
    let mut h = fixture("carrier-ckpt-plan", 1);
    h.server.players[1].inventory.set_slot(4, Some(ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::debug_3x3_stone())), count: 1 }));
    let why = refused(&mut h);
    assert!(why.contains("Plan"), "{why}");
}

/// Control: the same fixture with nothing open still checkpoints.
#[test]
fn checkpoint_of_a_quiet_joined_seat_still_succeeds() {
    let _root = WorldsRootGuard::new("carrier-ckpt-quiet");
    let mut h = fixture("carrier-ckpt-quiet", 1);
    settle(&mut h);
    h.server.persist_authority().expect("the fixture persists");
    h.server.checkpoint().expect("a quiet joined seat checkpoints");
}

/// Independent diff review blocker (N5): the gate refuses a fresh capture only. An
/// image an older build wrote with a Plan in a joined seat must still restore
/// (restore re-encodes the rebuilt state for its canonical-bytes check) and
/// re-encode byte for byte, the seat and its Plan back as they were.
#[test]
fn an_older_image_with_a_plan_in_a_joined_seat_restores_byte_for_byte() {
    let _root = WorldsRootGuard::new("carrier-ckpt-old-plan");
    let mut h = fixture("carrier-ckpt-old-plan", 1);
    let plan = ItemStack { item: Item::Plan(Box::new(crate::plan::PlanData::debug_3x3_stone())), count: 1 };
    h.server.players[1].inventory.set_slot(4, Some(plan));
    settle(&mut h);
    h.server.persist_authority().expect("the fixture persists");
    assert!(matches!(h.server.checkpoint(), Err(CheckpointError::Unrestorable(_))), "a fresh capture is refused");
    let bytes = h.server.canonical_form().expect("the image a build before the gate wrote");
    let back = super::authority_checkpoint::restore(&h, &bytes).unwrap_or_else(|e| panic!("an older image still restores: {e:?}"));
    assert_eq!(back.canonical_form().expect("again"), bytes, "and re-encodes byte for byte");
    let seat = &back.players[1];
    assert!(seat.server_simulated, "the joined seat comes back joined");
    assert!(matches!(seat.inventory.slot(4).map(|s| &s.item), Some(Item::Plan(_))), "with its Plan");
}

/// Independent diff review Major 3: a grant the safety valve forced onto the
/// server's copy is still owed by the client, so the checkpoint is refused
/// until the client reports it applied.
#[test]
fn checkpoint_refuses_a_seat_whose_valve_forced_grant_is_unacknowledged() {
    let _root = WorldsRootGuard::new("carrier-ckpt-forced");
    let mut h = fixture("carrier-ckpt-forced", 1);
    let now = h.server.tick_counter;
    let seq = crate::window_events::queue(&mut h.server.players[1], crate::window_events::WindowEvent::Grant(ItemStack::new_block(crate::block::STONE, 1)), now);
    crate::window_events::apply_overdue(&mut h.server.players[1], now + crate::window_events::EVENT_ACK_TIMEOUT_TICKS);
    assert_eq!(h.server.players[1].window_events.waiting(), 0, "the valve applied it to the server's copy");
    let why = refused(&mut h);
    assert!(why.contains("window events"), "{why}");
    let later = h.server.tick_counter;
    crate::window_events::apply_through(&mut h.server.players[1], seq, later);
    settle(&mut h);
    h.server.persist_authority().expect("the fixture persists");
    h.server.checkpoint().expect("once the client reports it, the seat checkpoints");
}
