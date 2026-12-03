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
    h.server.players[1].inventory.set_slot(4, Some(ItemStack { item: Item::Plan(crate::plan::PlanData::debug_3x3_stone()), count: 1 }));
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
