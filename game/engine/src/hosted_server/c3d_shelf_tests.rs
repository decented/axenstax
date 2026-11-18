//! Tier 3 S2 step B4b — the Shelf hook (T §7.2) for a Strict joiner: a guest's gift to a Commons
//! Shelf through the real typed window ops of a real `HostedServer` is noted after the op commits.

use super::c3d_container_tests::{join_as, Joiner};
use super::c3d_tests::KEY;
use super::tests::start_room_test_server;
use super::*;
use crate::action_identity::InventoryMode;
use crate::authorship::AuthorKey;
use crate::container_window::{ContainerClick, ContainerKind};
use crate::item::ItemStack;
use crate::places::standing::DEED_GAVE;
use crate::places::state::PlaceKey;

/// A Strict, verified joiner (a guest of the Place founded beside it) with an empty Commons Shelf
/// in reach and open. Returns the server, the joiner, the shelf and the Place's key.
fn strict_shelf(tag: &str) -> (HostedServer, Joiner, [i32; 3], PlaceKey) {
    let mut hs = start_room_test_server(tag, 0);
    hs.select_inventory_mode(InventoryMode::Strict).expect("a dedicated server selects Strict");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hs.server.world.pace = 2;
    let mut j = join_as(&mut hs, KEY, 17);
    let eye = hs.server.players[j.i].player.eye_pos();
    let (x, y, z) = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
    let hearth = (x + 4, y, z + 4);
    crate::test_integration::places::place_hearth(&mut hs.server.world, hearth, &crate::test_integration::places::FOUNDER).expect("a Place");
    let key = PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    let cell = [x + 1, y - 1, z];
    hs.server.world.set_block(cell[0], cell[1], cell[2], crate::block::COMMONS_SHELF);
    let kind = ContainerKind::of_block(crate::block::COMMONS_SHELF).expect("a container");
    crate::container_window::ensure_container(&mut hs.server.world, cell, kind);
    let digest = Joiner::digest(&hs, j.i);
    j.op(&mut hs, protocol::WireWindowOp::OpenContainer { cell }, digest, true);
    j.apply_all(&mut hs);
    (hs, j, cell, key)
}

/// The key the joiner's signed join verified (`KEY` is the secret it signed with).
fn guest(hs: &HostedServer, i: usize) -> AuthorKey {
    let npub = verified_npub(hs.server.players[i].verified_pubkey).expect("a signed join is verified");
    AuthorKey::Npub(npub)
}

/// A Strict guest gives four: the op is accepted, the Shelf holds them, and the row records the day's
/// net of four; the day mark after that day records Gave.
#[test]
fn a_strict_joiners_shelf_gift_of_four_records_gave() {
    let _g = crate::save::WorldsRootGuard::new("c3d-shelf-strict");
    let (mut hs, mut j, cell, key) = strict_shelf("c3d-shelf-strict");
    let who = guest(&hs, j.i);
    let row = |hs: &HostedServer| hs.server.world.places.places[&key].pending.get(&who).cloned();
    assert!(row(&hs).is_none(), "no transfer yet");
    hs.server.players[j.i].inventory.set_slot(10, Some(ItemStack::new_block(crate::block::STONE, 4)));
    let deposit = j.click(&mut hs, ContainerClick::Deposit { slot: 10, all: true });
    let (heard, _) = super::c3d_container_tests::heard_with_opens(&j.client);
    assert_eq!(
        heard.receipts.last().map(|r| (r.action, r.fate)),
        Some((deposit, crate::action_identity::ActionFate::Accepted)),
        "the deposit is accepted (rejects: {:?})",
        heard.rejects
    );
    let shelf = hs.server.world.chest_at((cell[0], cell[1], cell[2])).expect("the shelf");
    assert_eq!(shelf.slots.iter().flatten().map(|s| u32::from(s.count)).sum::<u32>(), 4, "the gift is on the Shelf");
    let r = row(&hs).expect("the committed op made the row");
    assert_eq!((r.gave_net, r.earned), (4, 0));
    // The day mark after that day records Gave.
    let (at, s) = (hs.server.players[j.i].player.pos, &mut hs.server);
    crate::places_phase::run(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, &[at], &[], 24_000);
    assert_eq!(row(&hs).map(|r| r.earned), Some(DEED_GAVE), "Gave, a Strict joiner's gift judged for its own day");
}

/// A contested op counts nothing: another player's three items reach the Shelf in the slot the guest is
/// about to empty, while the guest's mirror still shows its own four. The guest's click is judged
/// against the real Shelf, differs from what it predicted (a take of 7, not 4) and commits nothing, so
/// the day's net stays the guest's own four and the Shelf keeps all seven.
#[test]
fn a_contested_strict_shelf_op_commits_and_counts_nothing() {
    let _g = crate::save::WorldsRootGuard::new("c3d-shelf-contested");
    let (mut hs, mut j, cell, key) = strict_shelf("c3d-shelf-contested");
    let who = guest(&hs, j.i);
    let row = |hs: &HostedServer| hs.server.world.places.places[&key].pending.get(&who).cloned();
    hs.server.players[j.i].inventory.set_slot(10, Some(ItemStack::new_block(crate::block::STONE, 4)));
    j.click(&mut hs, ContainerClick::Deposit { slot: 10, all: true });
    assert_eq!(row(&hs).map(|r| r.gave_net), Some(4), "the first gift is counted");
    // Someone else's three, in the same stack, that the guest has not been told of.
    let stack = hs.server.world.chest_at_mut((cell[0], cell[1], cell[2])).and_then(|c| c.slots[0].as_mut()).expect("the guest's four");
    stack.count += 3;
    let take = j.click(&mut hs, ContainerClick::Withdraw { slot: 0, all: true });
    let (heard, _) = super::c3d_container_tests::heard_with_opens(&j.client);
    assert_eq!(j.row(&mut hs, take), Some((take, crate::action_identity::ActionFate::NormalisedAcceptedNoop)), "the take is contested");
    assert!(heard.rejects.iter().any(|m| m == crate::strict_admission::StrictTeardown::Unconfirmed.reason()), "the correction follows: {:?}", heard.rejects);
    let shelf = hs.server.world.chest_at((cell[0], cell[1], cell[2])).expect("the shelf");
    assert_eq!(shelf.slots.iter().flatten().map(|s| u32::from(s.count)).sum::<u32>(), 7, "nothing left the Shelf");
    assert_eq!(row(&hs).map(|r| r.gave_net), Some(4), "a contested op counts nothing");
}
