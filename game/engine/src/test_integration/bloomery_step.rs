//! Tier 3 S5 step E2 — the Bloomery's machine step (T §5.4; the S5 plan's decisions 2 to 6 and its
//! task "The machine step") on the authority: `TestHost`, a dedicated server's machine phase, real ticks.
//! A machine step runs every `MACHINE_BEAT` (4) ticks, and a fresh host's first one is its fourth tick,
//! so "tick 400" below is the hundredth step. The timer is never seeded except in the group of restored
//! states, which sets the record and the device directly, as a save can leave them.
//!
//! Every rig: a Bloomery powered by a latched Lever beside it (east), fed by an unpowered Stone Mill four
//! blocks east (the feed needs the mill standing, nothing of what it needs to work), an opened empty
//! chest below it for the ingots and a chest above it for the fuel. The world has no terrain (the
//! harness default), so nothing natural is near.

use super::places::{host, place_hearth, FOUNDER};
use crate::block::{self, BlockId};
use crate::chest::{ChestData, ChestTier};
use crate::item::{Item, ItemStack, MaterialId};
use crate::meta::Facing;
use crate::places::mill::STAGE_CALLS;
use crate::places::state::{Cell, Machine};
use crate::places::works;
use crate::play_mode::PlayMode;
use crate::power::PowerDeviceKind;
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::TestHost;
use glam::Vec3;

const Y: i32 = 64;
const AT: Cell = (40, Y, 40);
/// The feed: a Stone Mill four blocks east, unpowered and never next to the Bloomery's lever.
const MILL: Cell = (44, Y, 40);

fn up(c: Cell) -> Cell {
    (c.0, c.1 + 1, c.2)
}

fn down(c: Cell) -> Cell {
    (c.0, c.1 - 1, c.2)
}

/// The Lever that powers the machine at `c`: directly east of it.
fn lever(c: Cell) -> Cell {
    (c.0 + 1, c.1, c.2)
}

/// A Survival authority at `pace` whose machine phase runs (a dedicated server's setting).
fn rig(pace: u8) -> TestHost {
    let mut h = host(pace);
    h.server.simulates_block_machines = true;
    h
}

/// A power block `id` at `cell` placed as a seat places one (device, and record for a Works block).
fn fit(h: &mut TestHost, cell: Cell, id: BlockId) {
    h.place_power_block(cell.0, cell.1, cell.2, id, Facing::North);
}

/// A latched Lever beside the machine at `cell`.
fn power(h: &mut TestHost, cell: Cell) {
    let l = lever(cell);
    h.place_power_block(l.0, l.1, l.2, block::LEVER, Facing::North);
    h.toggle_lever(l.0, l.1, l.2);
}

/// Throw the Lever beside the machine at `cell`.
fn switch(h: &mut TestHost, cell: Cell) {
    let l = lever(cell);
    h.toggle_lever(l.0, l.1, l.2);
}

/// A chest block `id` at `cell` with the storage an opened chest of its tier has, holding `stacks` from
/// slot 0.
fn chest(h: &mut TestHost, cell: Cell, id: BlockId, stacks: Vec<ItemStack>) {
    h.set_block(cell.0, cell.1, cell.2, id);
    let mut c = ChestData::for_tier(ChestTier::from_block(id).expect("a chest block"));
    for (i, s) in stacks.into_iter().enumerate() {
        c.slots[i] = Some(s);
    }
    h.server.world.insert_chest(cell, c);
}

/// A Bloomery at `at`, powered, fed by a Stone Mill at `mill` when given, an opened empty chest below,
/// and a chest above holding `fuel`.
fn bloomery_at(h: &mut TestHost, at: Cell, mill: Option<Cell>, fuel: Vec<ItemStack>) {
    fit(h, at, block::BLOOMERY);
    power(h, at);
    if let Some(m) = mill {
        fit(h, m, block::STONE_MILL);
    }
    chest(h, up(at), block::CHEST, fuel);
    chest(h, down(at), block::CHEST, vec![]);
}

/// The standard rig at a pace-zero authority, its first machine step four ticks away, the stage counter
/// at zero.
fn bloomery(fuel: Vec<ItemStack>) -> TestHost {
    let mut h = rig(0);
    bloomery_at(&mut h, AT, Some(MILL), fuel);
    assert_eq!(h.server.falling_tick_counter % MACHINE_BEAT as u32, 0, "the next machine step is four ticks away");
    reset_stages();
    h
}

fn reset_stages() {
    STAGE_CALLS.with(|c| c.set(0));
}

fn stages() -> u32 {
    STAGE_CALLS.with(|c| c.get())
}

fn leaves(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_LEAVES, n)
}

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

fn full_cobble() -> ItemStack {
    ItemStack::new_block(block::COBBLESTONE, 64)
}

fn leaf() -> Item {
    Item::Block(block::OAK_LEAVES)
}

fn iron() -> Item {
    Item::Material(MaterialId::IronIngot)
}

fn record(h: &TestHost, cell: Cell) -> Machine {
    h.server.world.places.machines.get(&cell).cloned().expect("a machine record")
}

fn timer(h: &TestHost, cell: Cell) -> u32 {
    record(h, cell).timer
}

fn stamp(h: &TestHost, cell: Cell) -> Option<u64> {
    record(h, cell).last_output_tick
}

/// The burn time left of the unit burning (0 with no fuel state yet). The device's item slots are
/// asserted empty on every read: it is never a store.
fn burn(h: &TestHost, cell: Cell) -> u32 {
    let d = h.server.world.power_device_at(cell).expect("a Bloomery device");
    assert_eq!(d.kind, PowerDeviceKind::Bloomery);
    d.fuel.as_ref().map_or(0, |f| {
        assert!(f.input.is_none() && f.fuel.is_none() && f.output.is_none() && !f.lit, "item slots stay empty, never lit");
        f.fuel_ticks_remaining
    })
}

/// Set a unit burning with `ticks` left, as a save can leave it.
fn burning(h: &mut TestHost, cell: Cell, ticks: u32) {
    let d = h.server.world.power_device_at_mut(cell).expect("a Bloomery device");
    d.fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: ticks, ..Default::default() });
}

fn set_timer(h: &mut TestHost, cell: Cell, t: u32) {
    h.server.world.places.machines.get_mut(&cell).expect("a record").timer = t;
}

/// Units of `item` in the chest at `cell` (0 with no storage there).
fn count(h: &TestHost, cell: Cell, item: &Item) -> u32 {
    h.server.world.chest_at(cell).map_or(0, |c| {
        c.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum()
    })
}

fn ingots(h: &TestHost, cell: Cell) -> u32 {
    count(h, cell, &iron())
}

fn storage(h: &TestHost, cell: Cell) -> ChestData {
    h.server.world.chest_at(cell).cloned().expect("storage")
}

/// Break a plain block as a seat does: the cell cleared, its storage gone.
fn clear(h: &mut TestHost, cell: Cell) {
    h.set_block(cell.0, cell.1, cell.2, block::AIR);
    h.server.world.remove_block_entity(cell);
}

// ── Machine step ──────────────────────────────────────────────────────

/// Twenty leaves are 400 burn ticks: the ingot comes on the step that reaches 400 (tick 400), `stage` is
/// called then and never before, and there is no second ingot.
#[test]
fn twenty_leaves_make_exactly_one_ingot_at_tick_four_hundred() {
    let mut h = bloomery(vec![leaves(20)]);
    let t0 = h.server.tick_counter;
    h.tick(396);
    assert_eq!(stages(), 0, "stage is not called through tick 396");
    assert_eq!(ingots(&h, down(AT)), 0);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (396, 4), "396 burn ticks; the last leaf has 4 left");
    assert_eq!(count(&h, up(AT), &leaf()), 0, "all twenty drawn, one at a time");
    assert_eq!(stamp(&h, AT), None);
    h.tick(4);
    assert_eq!(stages(), 1, "stage is called exactly once, at tick 400");
    assert_eq!(ingots(&h, down(AT)), 1);
    assert_eq!(stamp(&h, AT), Some(t0 + 400), "the output tick");
    assert_eq!(h.server.tick_counter, t0 + 400);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (0, 0));
    h.tick(400);
    assert_eq!((ingots(&h, down(AT)), stages(), stamp(&h, AT)), (1, 1, Some(t0 + 400)), "no second ingot");
    assert_eq!(timer(&h, AT), 0, "with no fuel the timer holds");
}

/// The machine runs whatever the pace and the play mode: a pace-zero world makes its first ingot at tick
/// 400 from twenty leaves, and so does a Steady world switched to Creative mid-burn, while its Place's
/// state stays frozen.
#[test]
fn a_bloomery_works_at_pace_zero_and_through_a_switch_to_creative() {
    let mut h = bloomery(vec![leaves(20)]);
    assert_eq!(h.server.world.pace, 0);
    let t0 = h.server.tick_counter;
    h.tick(400);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 400)), "pace zero: the first ingot at tick 400");
    assert_eq!(count(&h, up(AT), &leaf()), 0, "and the twenty leaves taken");

    let mut h = rig(2);
    h.teleport_player(0, Vec3::new(40.5, 70.0, 40.5));
    bloomery_at(&mut h, AT, Some(MILL), vec![leaves(20)]);
    place_hearth(&mut h.server.world, (36, Y, 36), &FOUNDER).expect("a Place round the Bloomery");
    assert_eq!(h.server.falling_tick_counter % MACHINE_BEAT as u32, 0);
    let t0 = h.server.tick_counter;
    h.tick(200);
    assert!(h.server.world.places.lived_ticks > 0, "the Place lives while the world is in Survival");
    assert_eq!(timer(&h, AT), 200);
    h.set_play_mode(PlayMode::Creative);
    h.tick(4);
    assert!(h.server.world.places.creative, "Creative is seen");
    let frozen = (h.server.world.places.places.clone(), h.server.world.places.lived_ticks);
    h.tick(196);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 400)), "Creative: the first ingot at tick 400");
    assert_eq!(count(&h, up(AT), &leaf()), 0, "and the twenty leaves taken, as in Survival");
    let now = (h.server.world.places.places.clone(), h.server.world.places.lived_ticks);
    assert_eq!(now, frozen, "the Place's state stays frozen");
}

/// One leaf, then nothing through tick 40 with power, feed and room kept: the timer holds at 20. The
/// other nineteen leaves then bring the first ingot at tick 420.
#[test]
fn a_part_made_ingot_waits_through_a_gap_in_the_fuel() {
    let mut h = bloomery(vec![leaves(1)]);
    let t0 = h.server.tick_counter;
    h.tick(20);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (20, 0));
    h.tick(20);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (20, 0, 0), "the timer holds at 20 through tick 40");
    assert_eq!(stamp(&h, AT), None);
    h.server.world.chest_at_mut(up(AT)).expect("the fuel chest").slots[0] = Some(leaves(19));
    h.tick(376);
    assert_eq!((timer(&h, AT), ingots(&h, down(AT))), (396, 0));
    h.tick(4);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 420)), "the first ingot at tick 420");
    assert_eq!(timer(&h, AT), 0);
}

/// The fuel table is the furnace's: a wooden slab burns 120 ticks and a stick 40.
#[test]
fn a_wooden_slab_buys_120_ticks_and_a_stick_40() {
    use crate::building_variants::{id_of, VShape, OAK};
    let slab = id_of(OAK, VShape::Slab).expect("an oak slab");
    assert_eq!(crate::furnace::fuel_value(None, Some(slab)), Some(120));
    assert_eq!(crate::furnace::fuel_value(Some(MaterialId::Stick), None), Some(40));
    let mut h = bloomery(vec![ItemStack::new_block(slab, 1)]);
    h.tick(128);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (120, 0), "a wooden slab buys 120 ticks");
    assert_eq!(count(&h, up(AT), &Item::Block(slab)), 0);
    h.server.world.chest_at_mut(up(AT)).expect("the fuel chest").slots[3] = Some(ItemStack::new_material(MaterialId::Stick, 1));
    h.tick(48);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (160, 0), "a stick buys 40");
    assert_eq!(ingots(&h, down(AT)), 0);
}

/// One coal (4,800 ticks) makes twelve ingots, the last at tick 4,800, and ten planks (240 each) six.
#[test]
fn one_coal_makes_twelve_ingots_and_ten_planks_six() {
    let mut h = bloomery(vec![coal(1)]);
    let t0 = h.server.tick_counter;
    h.tick(4796);
    assert_eq!(ingots(&h, down(AT)), 11);
    h.tick(4);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (12, Some(t0 + 4800)), "one coal: twelve ingots");
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &Item::Material(MaterialId::Coal))), (0, 0, 0));
    h.tick(400);
    assert_eq!(ingots(&h, down(AT)), 12, "and no thirteenth");

    let planks = Item::Block(block::OAK_PLANKS);
    let mut h = bloomery(vec![ItemStack::new_block(block::OAK_PLANKS, 10)]);
    let t0 = h.server.tick_counter;
    h.tick(2400);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (6, Some(t0 + 2400)), "ten planks: six ingots");
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &planks)), (0, 0, 0));
    h.tick(400);
    assert_eq!(ingots(&h, down(AT)), 6, "and no seventh");
}

/// One coal; the chest above is broken after the first draw, power, feed and room kept: the unit burning
/// burns out, the twelfth ingot comes at tick 4,800, and there is no thirteenth.
#[test]
fn a_unit_already_burning_burns_out_after_the_fuel_chest_is_removed() {
    let mut h = bloomery(vec![coal(1)]);
    let t0 = h.server.tick_counter;
    h.tick(4);
    assert_eq!((count(&h, up(AT), &Item::Material(MaterialId::Coal)), burn(&h, AT), timer(&h, AT)), (0, 4796, 4), "the coal was drawn");
    clear(&mut h, up(AT));
    h.tick(4792);
    assert_eq!(ingots(&h, down(AT)), 11);
    h.tick(4);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (12, Some(t0 + 4800)), "the twelfth at tick 4,800");
    h.tick(400);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT), timer(&h, AT)), (12, Some(t0 + 4800), 0), "no thirteenth");
}

/// Unpowered, the Bloomery takes no fuel and its timer holds; powered again, it carries on where it was.
#[test]
fn an_unpowered_bloomery_takes_no_fuel_and_holds_its_timer() {
    let mut h = bloomery(vec![leaves(20)]);
    let t0 = h.server.tick_counter;
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (40, 0, 18));
    switch(&mut h, AT);
    assert!(!crate::power::is_block_powered(&h.server.world, AT), "unpowered");
    h.tick(200);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (40, 0, 18), "no fuel taken, the timer held");
    assert_eq!((stamp(&h, AT), stages()), (None, 0));
    switch(&mut h, AT);
    h.tick(360);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 600)), "the remaining 360 after the gap");
}

/// With no Stone Mill in reach (one stands 17 blocks off on one axis) it takes no fuel and holds its
/// timer; a mill put in reach starts it.
#[test]
fn a_bloomery_with_no_mill_in_reach_takes_no_fuel_and_holds_its_timer() {
    let mut h = rig(0);
    bloomery_at(&mut h, AT, None, vec![leaves(20)]);
    fit(&mut h, (AT.0 + 17, Y, AT.2), block::STONE_MILL);
    reset_stages();
    let t0 = h.server.tick_counter;
    h.tick(200);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (0, 0, 20), "no fuel taken, the timer held");
    assert_eq!((stamp(&h, AT), stages()), (None, 0));
    fit(&mut h, MILL, block::STONE_MILL);
    h.tick(400);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 600)));
}

/// Every axis at most 16 and the squared distance at most 256: 16 straight up (or along one axis) feeds;
/// 12 and 12 on a diagonal (squared 288) does not, nor does 17 on one axis.
#[test]
fn a_mill_sixteen_blocks_straight_up_feeds_and_one_on_a_diagonal_outside_the_sphere_does_not() {
    let cases = [
        ((AT.0, Y + 16, AT.2), true, "16 straight up"),
        ((AT.0 + 16, Y, AT.2), true, "16 along x"),
        ((AT.0 + 12, Y + 12, AT.2), false, "12 and 12 on a diagonal, squared 288"),
        ((AT.0, Y + 17, AT.2), false, "17 straight up"),
        ((AT.0 + 17, Y, AT.2), false, "17 along x"),
        ((AT.0, Y, AT.2 - 17), false, "17 along z"),
    ];
    for (mill, feeds, what) in cases {
        let mut h = rig(0);
        bloomery_at(&mut h, AT, Some(mill), vec![leaves(20)]);
        h.tick(8);
        let want = if feeds { (8, 12, 19) } else { (0, 0, 20) };
        assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), want, "{what}");
    }
}

/// Offset (12, 0, 10): squared distance 244, inside the sphere, so it feeds (a sum-of-axes rule, 22, would
/// refuse it).
#[test]
fn a_mill_at_offset_12_0_10_feeds() {
    let mut h = rig(0);
    bloomery_at(&mut h, AT, Some((AT.0 + 12, Y, AT.2 + 10)), vec![leaves(20)]);
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (8, 12, 19), "fed");
}

/// The feeding mill's column (a persisted neighbour) is evicted: `get_block` still reads the mill there,
/// but the column is not present, so burning stops; it resumes when the column is loaded again.
#[test]
fn a_mill_in_an_evicted_column_feeds_nothing_until_it_is_loaded_again() {
    let mill = (49, Y, 40); // column (3, 2); the Bloomery, its lever and chests are in column (2, 2)
    let mut h = rig(0);
    bloomery_at(&mut h, AT, Some(mill), vec![leaves(20)]);
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (8, 12), "fed while the column is in");
    assert!(h.server.world.evict_column(3, 2), "the mill's column is persisted, so it is evicted, not dropped");
    assert_eq!(h.get_block(mill.0, mill.1, mill.2), block::STONE_MILL, "get_block still reads the mill");
    assert!(!h.server.world.is_column_present_at(mill.0, mill.2));
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (8, 12, 19), "burning stopped");
    assert!(h.server.world.places.machines.contains_key(&mill), "the mill's record is kept while it is out");
    assert!(h.server.world.restore_column(3, 2));
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (16, 4), "it resumes on reload");
}

/// A mill that was broken feeds nothing, and neither does another Works block put in its cell.
#[test]
fn a_removed_mill_feeds_nothing() {
    let mut h = bloomery(vec![leaves(20)]);
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (8, 12));
    h.break_power_block(MILL.0, MILL.1, MILL.2);
    h.tick(40);
    assert!(!h.server.world.places.machines.contains_key(&MILL), "its record went with it");
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (8, 12, 19), "a removed mill feeds nothing");
    fit(&mut h, MILL, block::SAWMILL);
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (8, 12), "a Sawmill in its cell is no feed");
    fit(&mut h, MILL, block::STONE_MILL);
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (16, 4), "a Stone Mill there again feeds");
}

/// The stocked Bloomery's column is evicted part-way through a burn, its lever and feed mill in a live
/// neighbouring column: both chests, the burn time, the timer and the stamp hold; on reload the ingot comes
/// on the exact tick the remaining burn allows.
#[test]
fn a_bloomery_in_an_evicted_column_does_nothing_until_it_is_loaded_again() {
    let at = (47, Y, 40); // column (2, 2)
    let mill = (52, Y, 40); // column (3, 2), with the lever at (48, Y, 40)
    let mut h = rig(0);
    bloomery_at(&mut h, at, Some(mill), vec![leaves(20)]);
    assert_eq!((lever(at).0.div_euclid(16), mill.0.div_euclid(16), at.0.div_euclid(16)), (3, 3, 2));
    let t0 = h.server.tick_counter;
    h.tick(12);
    assert_eq!((timer(&h, at), burn(&h, at), count(&h, up(at), &leaf())), (12, 8, 19), "part-way through a leaf");
    let (fuel, out, rec) = (storage(&h, up(at)), storage(&h, down(at)), record(&h, at));
    assert!(h.server.world.evict_column(2, 2));
    assert!(crate::power::is_block_powered(&h.server.world, at), "its lever still stands");
    h.tick(100);
    assert_eq!((storage(&h, up(at)), storage(&h, down(at))), (fuel, out), "both chests hold");
    assert_eq!((record(&h, at), burn(&h, at)), (rec, 8), "the timer, the stamp and the burn time hold");
    assert!(h.server.world.restore_column(2, 2));
    h.tick(384);
    assert_eq!((timer(&h, at), ingots(&h, down(at))), (396, 0));
    h.tick(4);
    assert_eq!((ingots(&h, down(at)), stamp(&h, at)), (1, Some(t0 + 500)), "the 388 ticks left after reload: tick 500");
}

/// A full iron chest, then a missing one: no fuel taken, nothing stamped, burn time and timer held. Once
/// room is made the ingot comes after the remaining ticks.
#[test]
fn a_bloomery_with_a_full_or_missing_iron_chest_takes_no_fuel_and_stamps_nothing() {
    for missing in [false, true] {
        let what = if missing { "missing" } else { "full" };
        let mut h = bloomery(vec![leaves(20)]);
        let t0 = h.server.tick_counter;
        h.tick(12);
        assert_eq!((timer(&h, AT), burn(&h, AT)), (12, 8));
        if missing {
            clear(&mut h, down(AT));
        } else {
            chest(&mut h, down(AT), block::CHEST, vec![full_cobble(); 27]);
        }
        h.tick(100);
        assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (12, 8, 19), "{what}: everything held");
        assert_eq!((stamp(&h, AT), stages()), (None, 0), "{what}: nothing stamped, nothing staged");
        if missing {
            h.set_block(AT.0, Y - 1, AT.2, block::CHEST);
        } else {
            h.server.world.chest_at_mut(down(AT)).expect("the iron chest").slots[26] = None;
        }
        h.tick(388);
        assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 500)), "{what}: after the 388 ticks left");
    }
}

/// Every slot occupied, one stack of 63 ingots: it reads 64 at tick 400 with one stamp, and then the
/// chest has no room, so the burn time and the timer hold.
#[test]
fn a_bloomery_tops_up_a_stack_of_63_ingots_in_a_chest_with_no_empty_slot() {
    let mut h = bloomery(vec![coal(1)]);
    let mut slots = vec![ItemStack::new_material(MaterialId::IronIngot, 63)];
    slots.extend(std::iter::repeat_n(full_cobble(), 26));
    chest(&mut h, down(AT), block::CHEST, slots);
    let t0 = h.server.tick_counter;
    h.tick(400);
    let out = storage(&h, down(AT));
    assert_eq!(out.slots[0], Some(ItemStack::new_material(MaterialId::IronIngot, 64)), "topped up to 64");
    assert_eq!((stamp(&h, AT), stages()), (Some(t0 + 400), 1), "one stamp");
    assert_eq!((timer(&h, AT), burn(&h, AT)), (0, 4400));
    h.tick(100);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (0, 4400), "no room: burn time and timer hold");
    assert_eq!((stamp(&h, AT), stages(), storage(&h, down(AT))), (Some(t0 + 400), 1, out));
}

/// A blocked machine (a full chest) and an idle one (no fuel) never stage, so never copy the iron chest.
/// (The room check itself borrows the live chest; that one line is for the review to read.)
#[test]
fn a_blocked_or_idle_bloomery_never_copies_its_iron_chest() {
    let mut h = bloomery(vec![leaves(20)]);
    chest(&mut h, down(AT), block::CHEST, vec![full_cobble(); 27]);
    h.tick(800);
    assert_eq!((stages(), count(&h, up(AT), &leaf()), timer(&h, AT)), (0, 20, 0), "blocked: never staged");
    let mut h = bloomery(vec![]);
    h.tick(800);
    assert_eq!((stages(), timer(&h, AT)), (0, 0), "idle: never staged");
    let mut h = bloomery(vec![]);
    set_timer(&mut h, AT, 399);
    h.tick(40);
    assert_eq!((stages(), timer(&h, AT)), (0, 399), "one tick short with nothing to burn: never staged");
}

/// An unopened chest below (no storage yet) has room and is installed with the ingot; so is an unopened
/// chest below one hopper.
#[test]
fn a_bloomery_outputs_into_an_unopened_chest_and_through_one_hopper() {
    let mut h = bloomery(vec![leaves(20)]);
    h.server.world.remove_block_entity(down(AT));
    assert!(h.server.world.chest_at(down(AT)).is_none(), "never opened, so no storage");
    let t0 = h.server.tick_counter;
    h.tick(400);
    let out = storage(&h, down(AT));
    assert_eq!((out.tier, ingots(&h, down(AT)), stamp(&h, AT)), (ChestTier::Wood, 1, Some(t0 + 400)), "installed with the ingot");

    let mut h = bloomery(vec![leaves(20)]);
    h.server.world.remove_block_entity(down(AT));
    h.set_block(AT.0, Y - 1, AT.2, block::HOPPER);
    let under = down(down(AT));
    h.set_block(under.0, under.1, under.2, block::CHEST);
    let t0 = h.server.tick_counter;
    h.tick(400);
    assert_eq!((ingots(&h, under), stamp(&h, AT)), (1, Some(t0 + 400)), "through one hopper");
}

/// A stocked ordinary chest above and an unopened Commons Shelf below: one ingot and its stamp at tick
/// 400. The Shelf is refused as a fuel source only, never as a destination.
#[test]
fn a_bloomery_fills_an_unopened_commons_shelf_below_it() {
    let mut h = bloomery(vec![leaves(20)]);
    h.server.world.remove_block_entity(down(AT));
    h.set_block(AT.0, Y - 1, AT.2, block::COMMONS_SHELF);
    let t0 = h.server.tick_counter;
    h.tick(400);
    let shelf = storage(&h, down(AT));
    assert_eq!((shelf.tier, ingots(&h, down(AT)), stamp(&h, AT)), (ChestTier::Shelf, 1, Some(t0 + 400)));
}

/// A chest of stone, then leaves, then coal: the leaves burn first, then the coal; the stone stays.
#[test]
fn a_bloomery_takes_the_first_fuel_slot_and_leaves_other_items() {
    let stone = ItemStack::new_block(block::STONE, 5);
    let mut h = bloomery(vec![stone.clone(), leaves(2), coal(1)]);
    h.tick(40);
    let c = storage(&h, up(AT));
    assert_eq!((c.slots[0].clone(), c.slots[1].clone(), c.slots[2].clone()), (Some(stone.clone()), None, Some(coal(1))), "the two leaves first");
    assert_eq!((timer(&h, AT), burn(&h, AT)), (40, 0));
    h.tick(4);
    let c = storage(&h, up(AT));
    assert_eq!((c.slots[0].clone(), c.slots[2].clone()), (Some(stone), None), "then the coal; the stone stays");
    assert_eq!((timer(&h, AT), burn(&h, AT)), (44, 4796));
}

/// A restored slot can hold a stack of count 0: zero coal in slot 0 and one leaf in slot 1 buy exactly
/// 20 ticks, and the empty stack is left as it was.
#[test]
fn a_restored_stack_of_zero_coal_buys_nothing() {
    let mut h = bloomery(vec![coal(0), leaves(1)]);
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (20, 0), "exactly 20 ticks");
    let c = storage(&h, up(AT));
    assert_eq!((c.slots[0].clone(), c.slots[1].clone()), (Some(coal(0)), None));
}

/// Each chest tier but the Shelf, fuel in its last slot only: drawn.
#[test]
fn a_bloomery_draws_fuel_from_the_last_slot_of_every_chest_tier() {
    for tier in ChestTier::ALL {
        assert_ne!(tier, ChestTier::Shelf);
        let mut h = bloomery(vec![]);
        h.set_block(AT.0, Y + 1, AT.2, tier.block_id());
        let mut c = ChestData::for_tier(tier);
        let last = tier.slots() - 1;
        c.slots[last] = Some(leaves(1));
        h.server.world.insert_chest(up(AT), c);
        h.tick(4);
        assert_eq!((timer(&h, AT), burn(&h, AT)), (4, 16), "{tier:?}");
        assert_eq!(storage(&h, up(AT)).slots[last], None, "{tier:?}: its last slot gave the leaf");
    }
}

/// A Commons Shelf above, stocked, gives nothing (taking from it would read as looting); nor does a hopper
/// above, under a stocked chest (a hopper holds nothing, and it cannot push into a Bloomery).
#[test]
fn a_bloomery_never_takes_fuel_from_a_commons_shelf_or_a_hopper() {
    let mut h = bloomery(vec![]);
    chest(&mut h, up(AT), block::COMMONS_SHELF, vec![leaves(20)]);
    assert_eq!(storage(&h, up(AT)).tier, ChestTier::Shelf);
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &leaf())), (0, 0, 20), "the Shelf gives nothing");

    let mut h = bloomery(vec![]);
    h.server.world.remove_block_entity(up(AT));
    h.set_block(AT.0, Y + 1, AT.2, block::HOPPER);
    let top = up(up(AT));
    chest(&mut h, top, block::CHEST, vec![leaves(20)]);
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, top, &leaf())), (0, 0, 20), "nothing through a hopper");
}

/// The chain: a Sawmill standing on the fuel chest fills it with planks. First, with no Stone Mill near,
/// the planks stay and the timer stays 0: a Sawmill is fuel and never ore. Then an unpowered Stone Mill in
/// reach: one of the species' planks advances the timer by exactly 240.
#[test]
fn a_sawmill_on_the_fuel_chest_feeds_planks_that_burn_240_ticks_each() {
    let bloom = (40, Y - 2, 40);
    let saw = up(up(bloom)); // (40, Y, 40), on the fuel chest at (40, Y - 1, 40)
    let mut h = rig(0);
    bloomery_at(&mut h, bloom, None, vec![]);
    fit(&mut h, saw, block::SAWMILL);
    power(&mut h, saw);
    for i in 0..4 {
        h.set_block(saw.0 - 3 + i, Y, saw.2 - 4, block::SAPLING_OAK);
    }
    h.set_block(42, Y - 1, 40, block::DIRT);
    for i in 0..2 {
        h.set_block(42, Y + i, 40, block::OAK_LOG);
    }
    let planks = Item::Block(block::OAK_PLANKS);
    set_timer(&mut h, saw, works::SAWMILL_PERIOD - MACHINE_BEAT as u32);
    h.tick(4);
    assert_eq!(count(&h, up(bloom), &planks), 8, "the Sawmill stocked the fuel chest: 4 planks a log");
    h.tick(40);
    assert_eq!((count(&h, up(bloom), &planks), timer(&h, bloom), burn(&h, bloom)), (8, 0, 0), "no Stone Mill: the planks stay");

    fit(&mut h, (bloom.0, bloom.1, bloom.2 + 4), block::STONE_MILL);
    h.tick(240);
    assert_eq!((count(&h, up(bloom), &planks), timer(&h, bloom), burn(&h, bloom)), (7, 240, 0), "one plank: exactly 240");
    h.tick(4);
    assert_eq!((count(&h, up(bloom), &planks), timer(&h, bloom), burn(&h, bloom)), (6, 244, 236), "then the next");
}

/// A hopper fills an opened fuel chest from the chest above it, and the Bloomery burns what arrives; an
/// unopened fuel chest has no storage, and the hopper skips it.
#[test]
fn a_hopper_fills_an_opened_fuel_chest_and_skips_an_unopened_one() {
    let hopper = up(up(AT));
    let source = up(hopper);
    let mut h = bloomery(vec![]);
    h.set_block(hopper.0, hopper.1, hopper.2, block::HOPPER);
    chest(&mut h, source, block::CHEST, vec![leaves(20)]);
    h.tick(80);
    let (left, arrived) = (count(&h, source, &leaf()), count(&h, up(AT), &leaf()));
    let drawn = (timer(&h, AT) + burn(&h, AT)) / 20;
    assert!(left < 20 && timer(&h, AT) > 0, "the hopper moved leaves and the Bloomery burns them: {left} left, timer {}", timer(&h, AT));
    assert_eq!(left + arrived + drawn, 20, "every leaf accounted for");

    let mut h = bloomery(vec![]);
    h.server.world.remove_block_entity(up(AT));
    h.set_block(hopper.0, hopper.1, hopper.2, block::HOPPER);
    chest(&mut h, source, block::CHEST, vec![leaves(20)]);
    h.tick(80);
    assert_eq!(count(&h, source, &leaf()), 20, "the hopper skips an unopened chest");
    assert!(h.server.world.chest_at(up(AT)).is_none(), "which stays unopened");
    assert_eq!((timer(&h, AT), burn(&h, AT)), (0, 0));
}

// ── Restored states that whole fuel items cannot reach ────────────────

/// Timer 398 and four burn ticks: one ingot, timer 2 (a reset would read 0), and no fuel drawn.
#[test]
fn a_bloomery_at_timer_398_with_four_burn_ticks_puts_out_one_ingot_and_keeps_timer_2() {
    let mut h = bloomery(vec![leaves(5)]);
    set_timer(&mut h, AT, 398);
    burning(&mut h, AT, 4);
    let t0 = h.server.tick_counter;
    h.tick(4);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT), stages()), (1, Some(t0 + 4), 1));
    assert_eq!((timer(&h, AT), burn(&h, AT)), (2, 0), "the remainder is kept");
    assert_eq!(count(&h, up(AT), &leaf()), 5, "no fuel drawn");
}

/// Two burn ticks left and an empty chest: the timer gains two, not the whole stride, and then stops.
#[test]
fn a_bloomery_with_two_burn_ticks_and_an_empty_chest_adds_two_and_stops() {
    let mut h = bloomery(vec![]);
    set_timer(&mut h, AT, 100);
    burning(&mut h, AT, 2);
    h.tick(4);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (102, 0), "two burn ticks, two added");
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (102, 0), "and then it stops");
}

/// Timer 398, two burn ticks left and one leaf: the leaf is drawn in the middle of the step, so after one
/// step there is one ingot, timer 2, 18 burn ticks left and an empty fuel slot.
#[test]
fn a_bloomery_draws_its_next_unit_in_the_middle_of_a_step() {
    let mut h = bloomery(vec![leaves(1)]);
    set_timer(&mut h, AT, 398);
    burning(&mut h, AT, 2);
    h.tick(4);
    assert_eq!(ingots(&h, down(AT)), 1);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (2, 18));
    assert_eq!(storage(&h, up(AT)).slots[0], None, "the fuel slot is empty");
}

// ── A burning unit while blocked ──────────────────────────────────────

/// The last leaf partly burnt, the fuel chest empty: unpowered, unfed and with no room in turn, each for
/// several steps, the burn time, the timer and the stamp do not change; unblocked, the ingot comes on the
/// exact tick the remaining burn allows.
#[test]
fn a_part_burnt_unit_does_not_burn_down_while_the_bloomery_is_unpowered_unfed_or_has_no_room() {
    let mut h = bloomery(vec![leaves(20)]);
    let t0 = h.server.tick_counter;
    h.tick(388);
    assert_eq!(count(&h, up(AT), &leaf()), 0, "the fuel chest is empty");
    let held = |h: &TestHost, what: &str| {
        assert_eq!((timer(h, AT), burn(h, AT), stamp(h, AT)), (388, 12, None), "{what}");
    };
    held(&h, "the last leaf, partly burnt");
    switch(&mut h, AT);
    h.tick(40);
    held(&h, "unpowered");
    switch(&mut h, AT);
    h.break_power_block(MILL.0, MILL.1, MILL.2);
    h.tick(40);
    held(&h, "unfed");
    fit(&mut h, MILL, block::STONE_MILL);
    let out = storage(&h, down(AT));
    chest(&mut h, down(AT), block::CHEST, vec![full_cobble(); 27]);
    h.tick(40);
    held(&h, "no room");
    h.server.world.insert_chest(down(AT), out);
    h.tick(8);
    assert_eq!((timer(&h, AT), burn(&h, AT), stamp(&h, AT)), (396, 4, None));
    h.tick(4);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT)), (1, Some(t0 + 520)), "the 12 burn ticks left, after 120 blocked");
}

/// A Bloomery with a unit burning is no source: a lamp beside it on the side away from the lever (it
/// could only be lit through the Bloomery) stays dark, with the lever on and once it is off, and the burn
/// time holds once the lever is off. A lamp beside the lever is the control.
#[test]
fn a_bloomery_with_fuel_burning_powers_nothing() {
    let mut h = bloomery(vec![coal(1)]);
    let dark = (AT.0 - 1, Y, AT.2);
    let control = (AT.0 + 2, Y, AT.2);
    h.place_power_block(dark.0, dark.1, dark.2, block::ELECTRIC_LAMP, Facing::Up);
    h.place_power_block(control.0, control.1, control.2, block::ELECTRIC_LAMP, Facing::Up);
    h.tick(8);
    assert_eq!(burn(&h, AT), 4792, "a unit burning");
    assert_eq!(h.get_block(control.0, control.1, control.2), block::ELECTRIC_LAMP_LIT, "control: the lever lights its neighbour");
    assert_eq!(h.get_block(dark.0, dark.1, dark.2), block::ELECTRIC_LAMP, "not through the Bloomery");
    switch(&mut h, AT);
    h.tick(20);
    assert_eq!(h.get_block(control.0, control.1, control.2), block::ELECTRIC_LAMP, "the lever is off");
    assert_eq!(h.get_block(dark.0, dark.1, dark.2), block::ELECTRIC_LAMP, "the burning Bloomery lights nothing");
    assert_eq!((burn(&h, AT), timer(&h, AT)), (4792, 8), "and its burn time holds");
}

// ── A cut save on the output side ─────────────────────────────────────

/// The block below is a chest but its cell still holds an old sign: no destination. Powered, fed, fuel
/// above: the sign, the fuel, the burn time, the timer and the stamp all hold. (The unopened-chest test
/// is the positive control.)
#[test]
fn a_stale_sign_under_a_chest_block_below_a_bloomery_is_no_destination() {
    let mut h = bloomery(vec![leaves(20)]);
    let mut sign = crate::sign::SignData::new();
    sign.text = "old".into();
    h.server.world.remove_block_entity(down(AT));
    h.server.world.insert_sign(down(AT), sign.clone());
    assert_eq!(h.get_block(AT.0, Y - 1, AT.2), block::CHEST);
    h.tick(40);
    assert_eq!(h.server.world.sign_at(down(AT)), Some(&sign), "the sign holds");
    assert!(h.server.world.chest_at(down(AT)).is_none());
    assert_eq!((count(&h, up(AT), &leaf()), burn(&h, AT), timer(&h, AT), stamp(&h, AT)), (20, 0, 0, None));
}

// ── Cut saves at the fuel draw ────────────────────────────────────────

/// Stocked storage at the cell above under a block that is not a chest gives no fuel: the block decides.
#[test]
fn stocked_chest_data_under_a_block_that_is_not_a_chest_gives_no_fuel() {
    for block_there in [block::AIR, block::STONE, block::OAK_PLANKS] {
        let mut h = bloomery(vec![leaves(20)]);
        h.set_block(AT.0, Y + 1, AT.2, block_there);
        h.tick(40);
        assert_eq!((count(&h, up(AT), &leaf()), burn(&h, AT), timer(&h, AT)), (20, 0, 0), "block {block_there}");
    }
}

/// A Commons Shelf block over stocked wood-tier storage: the live block decides, not the saved tier.
/// With power, feed and room, the leaf stays and the burn time and timer stay 0.
#[test]
fn a_commons_shelf_block_over_stocked_wood_chest_data_gives_no_fuel() {
    let mut h = bloomery(vec![leaves(20)]);
    h.set_block(AT.0, Y + 1, AT.2, block::COMMONS_SHELF);
    assert_eq!(storage(&h, up(AT)).tier, ChestTier::Wood, "the stored tier says wood");
    h.tick(40);
    assert_eq!((count(&h, up(AT), &leaf()), burn(&h, AT), timer(&h, AT)), (20, 0, 0));
}

/// The Bloomery's cell holds another entity (a sign) where its device should be: it reads powered, but
/// with nowhere to keep a burn time it takes no fuel.
#[test]
fn a_bloomery_cell_holding_another_entity_takes_no_fuel_though_it_reads_powered() {
    let mut h = bloomery(vec![leaves(20)]);
    h.server.world.insert_sign(AT, crate::sign::SignData::new());
    assert_eq!(h.get_block(AT.0, AT.1, AT.2), block::BLOOMERY);
    assert!(h.server.world.power_device_at(AT).is_none(), "no device: the cell holds a sign");
    assert!(crate::power::is_block_powered(&h.server.world, AT), "it reads powered");
    h.tick(40);
    assert_eq!((count(&h, up(AT), &leaf()), timer(&h, AT), stamp(&h, AT)), (20, 0, None), "no fuel taken");
    assert!(h.server.world.sign_at(AT).is_some() && h.server.world.power_device_at(AT).is_none());
}

// ── Three executions: the dedicated one ───────────────────────────────

/// A dedicated server runs the machine phase inside its own tick (`tick_block_machines`), once every four
/// ticks and never twice in one: twenty leaves give the first ingot at tick 400 (a doubled phase would give
/// it at 200), its stamp that tick, the twenty leaves taken and `stage` called once.
#[test]
fn a_dedicated_bloomery_cycle_puts_out_one_ingot_at_its_tick() {
    use crate::sim_lend::SimSystem;
    let mut h = bloomery(vec![leaves(20)]);
    assert!(h.server.simulates_block_machines && !h.server.lent, "a dedicated server's own machine phase");
    let t0 = h.server.tick_counter;
    let phases = |h: &TestHost| h.server.world.sim_tally.get(SimSystem::Machines);
    let from = phases(&h);
    for _ in 0..399 {
        let before = phases(&h);
        h.tick(1);
        assert!(phases(&h) - before <= 1, "never two machine phases in one tick");
        assert_eq!(ingots(&h, down(AT)), 0, "no ingot before tick 400");
    }
    h.tick(1);
    assert_eq!(phases(&h) - from, 100, "one phase every four ticks");
    assert_eq!(h.server.tick_counter, t0 + 400);
    assert_eq!((ingots(&h, down(AT)), stamp(&h, AT), stages()), (1, Some(t0 + 400), 1), "the first ingot at tick 400");
    assert_eq!(count(&h, up(AT), &leaf()), 0, "the twenty leaves taken");
}

// ── The feed search's cost (review of the S5 diff, M2) ────────────────

fn feed_counts() -> (u64, u64) {
    use crate::places::mill::{FEED_SEARCHES, FEED_VISITS};
    (FEED_SEARCHES.with(|c| c.get()), FEED_VISITS.with(|c| c.get()))
}

/// One machine step (four ticks); the feed searches it ran and the Works records they looked at.
fn feed_work_of_one_step(h: &mut TestHost) -> (u64, u64) {
    let (s0, v0) = feed_counts();
    h.tick(MACHINE_BEAT as u32);
    let (s1, v1) = feed_counts();
    (s1 - s0, v1 - v0)
}

/// 1,000 powered Bloomeries along one north–south strip (one x, z four apart) with no Stone Mill: the feed
/// search looks only at the Stone Mill records of the chunk columns in reach, and a Bloomery with none in
/// reach is not searched again while the Stone Mill records stay as they are. So a step's work is bounded
/// by what is near, not by the table: the first step searches each Bloomery once and looks at no record,
/// and the next steps search nothing. A Stone Mill placed far off (out of every Bloomery's reach) changes
/// the records, so each is searched once more and still none is fed; one placed in reach of the stocked
/// Bloomery in the middle of the strip is found on the very next step, which draws its first leaf. In a
/// test build every answer is also checked against the plain search over the whole table (`is_fed`).
#[test]
fn a_thousand_powered_bloomeries_with_no_stone_mill_do_bounded_feed_work_and_a_mill_placed_later_is_found_next_step() {
    let mut h = rig(0);
    let strip: Vec<Cell> = (0..1_000).map(|i| (40, Y, 40 + 4 * i)).collect();
    for &at in &strip {
        fit(&mut h, at, block::BLOOMERY);
        power(&mut h, at);
    }
    let middle = strip[500];
    chest(&mut h, up(middle), block::CHEST, vec![leaves(20)]);
    chest(&mut h, down(middle), block::CHEST, vec![]);
    h.tick(MACHINE_BEAT as u32);
    let (searches, visits) = feed_work_of_one_step(&mut h);
    assert_eq!((searches, visits), (0, 0), "a step with nothing changed searches nothing");
    // A Stone Mill far off: the records changed, so every Bloomery is searched once more, finding nothing.
    fit(&mut h, (400, Y, 40), block::STONE_MILL);
    let (searches, visits) = feed_work_of_one_step(&mut h);
    assert_eq!((searches, visits), (1_000, 0), "each searched once, no record near any");
    assert_eq!(feed_work_of_one_step(&mut h), (0, 0), "and then nothing again");
    assert_eq!((burn(&h, middle), count(&h, up(middle), &leaf())), (0, 20), "still unfed");
    // A Stone Mill four blocks east of the middle one: found on the next step.
    fit(&mut h, (middle.0 + 4, Y, middle.2), block::STONE_MILL);
    let (searches, visits) = feed_work_of_one_step(&mut h);
    assert_eq!(searches, 1_000, "the records changed: each Bloomery is searched once");
    assert!(visits <= 20, "only the Bloomeries with the new mill's columns in reach look at it ({visits})");
    assert_eq!((timer(&h, middle), burn(&h, middle), count(&h, up(middle), &leaf())), (4, 16, 19), "fed on the next step");
    let (searches, _) = feed_work_of_one_step(&mut h);
    assert!(searches <= 20, "after that only the Bloomeries with a mill in reach are searched ({searches})");
    assert_eq!((timer(&h, middle), burn(&h, middle)), (8, 12));
    the_feed_memo_has_no_pass_over_its_remembered_cells();
}

/// Fourth review of the S5 diff, 4: a per-beat prune of the memo would read the machine table for every
/// remembered cell on every beat, which the counters above cannot see. So the memo's source is checked:
/// `unfed` (private to `places/mill.rs`) is only ever touched one cell at a time (`contains`, `insert`,
/// `remove`) or whole (`clear`, and the test-only `len`); any other use (a `retain`, an `iter`, a borrow of
/// the set) fails here. Fifth review, 1: the source is read with all its whitespace (line breaks too)
/// removed, and every `.unfed` is counted whatever its receiver, so a use split over lines or reached
/// through another name is seen too.
fn the_feed_memo_has_no_pass_over_its_remembered_cells() {
    let src: String = include_str!("../places/mill.rs").chars().filter(|c| !c.is_whitespace()).collect();
    let allowed = [".unfed.contains(&cell)", ".unfed.insert(cell)", ".unfed.remove(&cell)", ".unfed.clear()", ".unfed.len()"];
    let mut uses = 0;
    for (i, _) in src.match_indices(".unfed") {
        let rest = &src[i..];
        // `.unfed_len()` and the like are other names.
        if rest[".unfed".len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
            continue;
        }
        assert!(
            allowed.iter().any(|a| rest.starts_with(a)),
            "the feed memo's `unfed` set is used other than one cell at a time: {}",
            rest.chars().take(48).collect::<String>()
        );
        uses += 1;
    }
    assert_eq!(uses, 5, "the five uses of `unfed`: contains, insert, remove, clear, len");
}

/// Second review of the S5 diff, finding 2: decision 5 bounds the reach on every axis, so the feed search
/// looks only at the Stone Mill records within the reach's height. Eighty Stone Mills stand in the first
/// chunk column every search visits ((1, 1)), on x and z within reach of the Bloomeries, but 17 to 56 blocks
/// above or below them; the usable mill stands in a later column ((2, 2)). 24 powered Bloomeries, each with a
/// mill in reach (so each is searched every step): a step looks at one record per Bloomery, the usable mill,
/// and none of the eighty, and finds the height window by a binary search, not a walk (third and fourth
/// reviews: at most 16 height comparisons in any one search, where a walk past the forty below would make
/// over 40). The
/// stocked one of them is fed from it. Then (third review, 3) the column must be in height order, not cell
/// order: a Bloomery at (40, 64, 40) with Stone Mills at (38, 90, 40), out of height, and (40, 48, 40),
/// exactly 16 below; in cell order the high one comes first and the walk would stop before the low one.
#[test]
fn stone_mills_out_of_the_reachs_height_in_the_first_column_searched_are_never_looked_at() {
    let mut h = rig(0);
    let deep: Vec<Cell> = (0..40).map(|k| (30, Y - 17 - k, 30)).chain((0..40).map(|k| (30, Y + 17 + k, 30))).collect();
    for &m in &deep {
        fit(&mut h, m, block::STONE_MILL);
    }
    fit(&mut h, (44, Y, 40), block::STONE_MILL);
    let bloomeries: Vec<Cell> = [33, 36, 39].into_iter().flat_map(|x| (0..8).map(move |i| (x, Y, 33 + 2 * i))).collect();
    for &at in &bloomeries {
        fit(&mut h, at, block::BLOOMERY);
        power(&mut h, at);
    }
    let first = bloomeries[0];
    chest(&mut h, up(first), block::CHEST, vec![leaves(20)]);
    chest(&mut h, down(first), block::CHEST, vec![]);
    h.tick(MACHINE_BEAT as u32);
    // The most height comparisons any one search made (fourth review, 3: a cap per search, not an average).
    crate::places::mill::FEED_MAX_HEIGHT_CHECKS.with(|c| c.set(0));
    crate::places::mill::FEED_PROBED_COLUMNS.with(|c| c.set(0));
    crate::places::mill::FEED_PROBES_OUT_OF_BOUNDS.with(|c| c.set(None));
    let (searches, visits) = feed_work_of_one_step(&mut h);
    let most = crate::places::mill::FEED_MAX_HEIGHT_CHECKS.with(|c| c.get());
    let probed = crate::places::mill::FEED_PROBED_COLUMNS.with(|c| c.get());
    let out_of_bounds = crate::places::mill::FEED_PROBES_OUT_OF_BOUNDS.with(|c| c.get());
    let n = bloomeries.len() as u64;
    assert_eq!(searches, n, "each Bloomery has a mill in reach, so each is searched every step");
    assert_eq!(visits, n, "one record looked at per Bloomery, the usable mill, never the {} out of height", deep.len());
    assert!((1..=16).contains(&most), "a binary search for the height window, not a walk: one search made {most} height comparisons");
    // Fifth review, 2: the lower bound is found by probes of a binary search, counted apart from the walk
    // after it. Every search of a non-empty column makes at least one and at most ceil(log2(len)) + 1; a
    // linear scan for the first record in height makes none.
    assert!(probed >= n, "each search looked up the eighty-mill column at least: {probed} lookups of a non-empty column");
    assert_eq!(out_of_bounds, None, "a lower-bound search of a column of (len, probes) made probes outside 1..=ceil(log2(len)) + 1");
    assert_eq!((timer(&h, first), burn(&h, first), count(&h, up(first), &leaf())), (8, 12, 19), "the stocked one is fed from the later column");

    // The column in height order: the only mill in reach is the low one, after the high one in cell order.
    let mut h = rig(0);
    let at = (40, Y, 40);
    fit(&mut h, (38, 90, 40), block::STONE_MILL);
    fit(&mut h, (40, 48, 40), block::STONE_MILL);
    fit(&mut h, at, block::BLOOMERY);
    power(&mut h, at);
    chest(&mut h, up(at), block::CHEST, vec![leaves(20)]);
    chest(&mut h, down(at), block::CHEST, vec![]);
    h.tick(MACHINE_BEAT as u32);
    let (searches, visits) = feed_work_of_one_step(&mut h);
    assert_eq!((searches, visits), (1, 1), "searched, and the mill 16 below looked at");
    assert_eq!((timer(&h, at), burn(&h, at), count(&h, up(at), &leaf())), (8, 12, 19), "fed by the mill 16 below");
}

/// Second review of the S5 diff, finding 4: the memo forgets a Bloomery whose record has gone. In a world
/// with no Stone Mill one Bloomery stands throughout while another is placed, powered, remembered as unfed
/// and broken at fifty cells in turn: the memo is never larger than the live Bloomeries, and is back to the
/// one that stands after each break.
#[test]
fn powering_and_removing_a_bloomery_at_many_cells_keeps_the_feed_memo_to_the_live_bloomeries() {
    let mut h = rig(0);
    let stays = (40, Y, 40);
    fit(&mut h, stays, block::BLOOMERY);
    power(&mut h, stays);
    let live = |h: &TestHost| h.server.world.places.machines.values().filter(|m| m.kind == works::BLOOMERY_KIND).count();
    let memo = |h: &TestHost| h.server.world.bloomery_feed.unfed_len();
    for i in 0..50 {
        let at = (48 + 2 * (i % 8), Y, 48 + 2 * (i / 8));
        fit(&mut h, at, block::BLOOMERY);
        power(&mut h, at);
        h.tick(MACHINE_BEAT as u32);
        assert_eq!((live(&h), memo(&h)), (2, 2), "{at:?}: both remembered as unfed");
        h.break_power_block(at.0, at.1, at.2);
        let l = lever(at);
        h.break_power_block(l.0, l.1, l.2);
        assert_eq!((live(&h), memo(&h)), (1, 1), "{at:?}: the broken one is forgotten at its removal, not on a beat");
        h.tick(MACHINE_BEAT as u32);
        assert_eq!((live(&h), memo(&h)), (1, 1), "{at:?}: and stays forgotten");
    }
    // Fourth review, 1: a remembered Bloomery's block cleared without telling the table, and a Sawmill
    // placed there before the sweep: its record is overwritten, and forgotten all the same.
    let at = (70, Y, 70);
    fit(&mut h, at, block::BLOOMERY);
    power(&mut h, at);
    h.tick(MACHINE_BEAT as u32);
    assert_eq!((live(&h), memo(&h)), (2, 2), "both remembered as unfed");
    h.set_block(at.0, at.1, at.2, block::AIR);
    fit(&mut h, at, block::SAWMILL);
    assert_eq!(h.server.world.places.machines.get(&at).map(|m| m.kind), Some(works::SAWMILL_KIND), "the record overwritten");
    assert_eq!((live(&h), memo(&h)), (1, 1), "the overwritten Bloomery is forgotten");
    // Fifth review, 3: a remembered Bloomery's block cleared without telling the table and left as air:
    // the next machine step's sweep drops its record, and the memo forgets it with the record.
    let at = (74, Y, 74);
    fit(&mut h, at, block::BLOOMERY);
    power(&mut h, at);
    h.tick(MACHINE_BEAT as u32);
    assert_eq!((live(&h), memo(&h)), (2, 2), "both remembered as unfed");
    h.set_block(at.0, at.1, at.2, block::AIR);
    assert_eq!((live(&h), memo(&h)), (2, 2), "the table was not told: the record and the memo entry stay until the sweep");
    h.tick(MACHINE_BEAT as u32);
    assert!(!h.server.world.places.machines.contains_key(&at), "the sweep dropped the record");
    assert_eq!((live(&h), memo(&h)), (1, 1), "the Bloomery cleared to air is forgotten at the sweep");
}

#[test]
fn stored_iron_needs_a_feed_and_enough_fuel_to_finish_another_ingot() {
    use crate::places::step::StepReads;
    let mut h = bloomery(vec![leaves(20)]);
    h.tick(400);
    let then = stamp(&h, AT).unwrap();
    let stocked = |h: &TestHost| {
        let ecs = hecs::World::new();
        let mut memo = crate::bloom::natural::NaturalCache::default();
        let reads = crate::places_reads::WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], then + 24_000);
        reads.count_reads(crate::places::state::PlaceKey::new(2, 2)).bloomeries
    };
    chest(&mut h, down(AT), block::CHEST, vec![ItemStack { item: iron(), count: 64 }; 27]);
    chest(&mut h, up(AT), block::CHEST, vec![leaves(19)]);
    assert_eq!(stocked(&h), 0, "not enough fuel");
    burning(&mut h, AT, 20);
    assert_eq!(stocked(&h), 1, "a part-burnt unit still counts");
    assert_eq!((burn(&h, AT), stamp(&h, AT)), (20, Some(then)));
    assert_eq!(count(&h, up(AT), &leaf()), 19);
    h.break_power_block(MILL.0, MILL.1, MILL.2);
    assert_eq!(stocked(&h), 0, "the feed is gone");
}
