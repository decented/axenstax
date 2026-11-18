//! Tier 3 S2 step B4b — the Shelf hook (T §7.2) on a Mirror joiner: a guest's gift to a Commons
//! Shelf through the real window ops of a real `HostedServer`, judged for its own day at the day
//! mark or at the guest's next transfer. The joiner is verified, so a guest of the Place until it
//! is admitted.

use super::*;
use crate::authorship::AuthorKey;
use crate::places::standing::{DEED_GAVE, GAVE_NEEDED};
use crate::places::state::{Pending, PlaceKey};
use crate::play_mode::PlayMode;
use crate::test_integration::places::{place_hearth, FOUNDER};

const PK: [u8; 32] = [0x72; 32];

fn guest() -> AuthorKey {
    AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&PK))
}

/// A Survival dedicated server with a pace, Place A founded by the founder beside the joiner, one
/// verified joiner (a guest of it) and an empty Commons Shelf within its reach.
fn shelf_rig(tag: &str) -> (Rig, [i32; 3]) {
    let mut rig = Rig::dedicated(tag, 1);
    rig.hs.server.set_play_mode(PlayMode::Survival);
    rig.world().pace = 2;
    rig.sp(0).verified_pubkey = Some(PK);
    let (x, y, z) = (rig.at.x.floor() as i32, rig.at.y as i32, rig.at.z.floor() as i32);
    place_hearth(rig.world(), (x + 4, y, z + 4), &FOUNDER).expect("a Place");
    let cell = rig.place(2, 0, block::COMMONS_SHELF);
    rig.world().insert_chest((cell[0], cell[1], cell[2]), ChestData::for_tier(ChestTier::Shelf));
    rig.tick();
    (rig, cell)
}

fn row(rig: &Rig) -> Option<Pending> {
    rig.world_ref().places.places[&PlaceKey::new(2, 2)].pending.get(&guest()).cloned()
}

fn shelf_items(rig: &Rig, cell: [i32; 3]) -> u32 {
    let chest = rig.world_ref().chest_at((cell[0], cell[1], cell[2])).expect("the shelf");
    chest.slots.iter().flatten().map(|s| u32::from(s.count)).sum()
}

/// A Places step on the first step of world day `day`, with the joiner standing in the place.
fn day_mark(rig: &mut Rig, day: u64) {
    let at = rig.at;
    let s = &mut rig.hs.server;
    crate::places_phase::run(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, &[at], &[], day * 24_000);
}

fn give_to_shelf(rig: &mut Rig, n: u8, slot: usize) {
    rig.give(0, slot, Item::Block(block::STONE), n);
    rig.step(0, "gift", ContainerClick::Deposit { slot, all: true });
}

/// A guest gives four to a Shelf: the row exists with the net and the Shelf holds them; the day
/// mark after that day records Gave.
#[test]
fn a_mirror_joiners_shelf_gift_of_four_records_gave() {
    let (mut rig, cell) = shelf_rig("shelf-gift");
    rig.open(0, cell);
    assert!(row(&rig).is_none(), "nothing yet");
    give_to_shelf(&mut rig, 4, 10);
    assert_eq!(shelf_items(&rig, cell), 4);
    let r = row(&rig).expect("the transfer made the row");
    assert_eq!((r.gave_day, r.gave_net, r.earned), (0, 4, 0), "the gift stands as the day's net, nothing earned yet");
    day_mark(&mut rig, 1);
    assert_eq!(row(&rig).map(|r| r.earned & DEED_GAVE), Some(DEED_GAVE), "the closed day reached {GAVE_NEEDED}");
}

/// Taking back what was given nets nothing: no Gave. The same gift left on the Shelf earns it the
/// next day, so the pipeline is not simply dead.
#[test]
fn giving_and_taking_back_at_a_shelf_earns_no_deed() {
    let (mut rig, cell) = shelf_rig("shelf-back");
    rig.open(0, cell);
    give_to_shelf(&mut rig, 4, 10);
    rig.step(0, "take it back", ContainerClick::TakeAll);
    assert_eq!(shelf_items(&rig, cell), 0);
    assert_eq!(row(&rig).map(|r| (r.gave_net, r.earned)), Some((0, 0)), "the row records the net of the day");
    day_mark(&mut rig, 1);
    assert_eq!(row(&rig).map(|r| r.earned & DEED_GAVE), Some(0), "no deed for a gift taken back");
    // Control: the same gift, kept on the Shelf, is the deed. The server's own counter moves to day 1
    // first, as it would by now, so the gift is judged for the day it was made on (the real clock, not
    // a day mark's).
    rig.hs.server.tick_counter = 24_000 + 1;
    give_to_shelf(&mut rig, 4, 10);
    assert_eq!(row(&rig).map(|r| (r.gave_day, r.gave_net)), Some((1, 4)), "the control's gift stands as day 1's net");
    rig.tick();
    day_mark(&mut rig, 2);
    assert_eq!(row(&rig).map(|r| r.earned & DEED_GAVE), Some(DEED_GAVE));
}

/// The plan's wording: a guest gives 4, everyone leaves for three days, the guest comes back and
/// takes 4 out before the next Places step: the gift counted for its own day, the withdrawal for
/// today.
#[test]
fn a_shelf_gift_is_judged_for_its_own_day_after_an_empty_spell() {
    let (mut rig, cell) = shelf_rig("shelf-spell");
    rig.open(0, cell);
    give_to_shelf(&mut rig, 4, 10);
    assert_eq!(row(&rig).map(|r| (r.gave_day, r.gave_net)), Some((0, 4)));
    // Three days pass with nobody in the place (no Places step runs): the world's clock moves on
    // to just after the start of day 3, and the next step tick is a long way off.
    rig.hs.server.tick_counter = 3 * 24_000 + 1;
    rig.step(0, "take it out", ContainerClick::TakeAll);
    let r = row(&rig).expect("a row");
    assert_eq!(r.earned & DEED_GAVE, DEED_GAVE, "day 0's gift was judged for day 0 and counted");
    assert_eq!((r.gave_day, r.gave_net), (3, -4), "the withdrawal belongs to today");
}

/// A refused op counts nothing: the joiner's body is out of reach of the Shelf when its deposit
/// arrives, so the server refuses it; the Shelf is as it was and no row is made.
#[test]
fn a_refused_shelf_op_counts_nothing() {
    let (mut rig, cell) = shelf_rig("shelf-refused");
    rig.open(0, cell);
    rig.give(0, 10, Item::Block(block::STONE), 4);
    let eye = rig.eye(0);
    rig.cs[0].click(ContainerClick::Deposit { slot: 10, all: true }, eye);
    // The body moves away on the server before the op arrives.
    rig.sp(0).player.pos += Vec3::new(0.0, 0.0, 60.0);
    rig.cs[0].flush();
    rig.tick();
    assert_eq!(shelf_items(&rig, cell), 0, "the Shelf took nothing");
    assert!(row(&rig).is_none(), "a refused op makes no row and counts nothing");
    assert!(rig.tally(0).container_refused > 0, "the server did refuse it");
}

/// A refusal after the op was staged counts nothing either: the joiner's believed-deposit bound is spent
/// by a first gift, so a second deposit of items its server copy does not hold is refused past it, after
/// the shelf's side of it (a delta of 64) is worked out. The Shelf and the day's net stay as the first
/// gift left them.
#[test]
fn a_shelf_deposit_refused_past_the_believed_bound_counts_nothing() {
    let (mut rig, cell) = shelf_rig("shelf-believed");
    rig.open(0, cell);
    for slot in [10, 11] {
        rig.cs[0].inv.set_slot(slot, Some(ItemStack::new_block(block::STONE, 64))); // the client's only
    }
    let eye = rig.eye(0);
    rig.cs[0].click(ContainerClick::Deposit { slot: 10, all: true }, eye);
    rig.cs[0].flush();
    rig.tick();
    assert_eq!(shelf_items(&rig, cell), 64, "the first stack is believed");
    let r = row(&rig).expect("and noted");
    assert_eq!((r.gave_net, rig.tally(0).container_believed), (64, 64));
    // The bound is spent: the second deposit is refused after it was staged.
    rig.cs[0].click(ContainerClick::Deposit { slot: 11, all: true }, eye);
    rig.cs[0].flush();
    rig.tick();
    assert_eq!(rig.tally(0).container_refused, 1, "the server refused it past the bound");
    assert_eq!(shelf_items(&rig, cell), 64, "the Shelf took nothing");
    assert_eq!(row(&rig).map(|r| r.gave_net), Some(64), "and nothing was counted for it");
}
