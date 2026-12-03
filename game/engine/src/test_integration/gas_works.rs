//! Tier 3 S8a — the Gas Works (block 388, record kind 3, `PowerDeviceKind::GasWorks` tag 18; T §5.5) on the
//! authority: `TestHost` with its machine phase on (a dedicated server's order: inbound, then the machine
//! phase every `MACHINE_BEAT` ticks, then the Places step), real ticks. A fresh host's first machine step is
//! its fourth tick. The joiners' fuel chest is in `shared_containers/gas_works_fuel.rs`, the client's own
//! executions (standalone and `--solo-hosted`) in `test_game_harness/tests/places.rs`.
//!
//! Every rig: a Gas Works powered by a latched Lever beside it (east) and a chest above it for the fuel.
//! It needs no feed and no destination (it makes no item). The world has no terrain (the harness default).

use super::places::{host, place_hearth, FOUNDER};
use crate::block::{self, BlockId};
use crate::chest::{ChestData, ChestTier};
use crate::item::{Item, ItemStack, MaterialId};
use crate::meta::Facing;
use crate::places::state::{Cell, Machine, Place, PlaceKey, Rung, RungState, Stage, FULL};
use crate::places::works::{self, GAS_WORKS_KIND, GAS_WORKS_PERIOD, GAS_WORKS_REST, WORKING_TICKS};
use crate::places::step::StepReads;
use crate::places_reads::WorldReads;
use crate::power::PowerDeviceKind;
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::TestHost;
use glam::Vec3;

const Y: i32 = 64;
const AT: Cell = (40, Y, 40);
const AIR: usize = Rung::Air.index();

fn up(c: Cell) -> Cell {
    (c.0, c.1 + 1, c.2)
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

fn fit(h: &mut TestHost, cell: Cell, id: BlockId) {
    h.place_power_block(cell.0, cell.1, cell.2, id, Facing::North);
}

fn power(h: &mut TestHost, cell: Cell) {
    let l = lever(cell);
    h.place_power_block(l.0, l.1, l.2, block::LEVER, Facing::North);
    h.toggle_lever(l.0, l.1, l.2);
}

fn switch(h: &mut TestHost, cell: Cell) {
    let l = lever(cell);
    h.toggle_lever(l.0, l.1, l.2);
}

/// A chest block `id` at `cell` with an opened chest's storage, holding `stacks` from slot 0.
fn chest(h: &mut TestHost, cell: Cell, id: BlockId, stacks: Vec<ItemStack>) {
    h.set_block(cell.0, cell.1, cell.2, id);
    let mut c = ChestData::for_tier(ChestTier::from_block(id).expect("a chest block"));
    for (i, s) in stacks.into_iter().enumerate() {
        c.slots[i] = Some(s);
    }
    h.server.world.insert_chest(cell, c);
}

/// A Gas Works at `at`, powered, with a chest above holding `fuel`.
fn gas_works_at(h: &mut TestHost, at: Cell, fuel: Vec<ItemStack>) {
    fit(h, at, block::GAS_WORKS);
    power(h, at);
    chest(h, up(at), block::CHEST, fuel);
}

/// The standard rig at a pace-zero authority, its first machine step four ticks away.
fn gas_works(fuel: Vec<ItemStack>) -> TestHost {
    let mut h = rig(0);
    gas_works_at(&mut h, AT, fuel);
    assert_eq!(h.server.falling_tick_counter % MACHINE_BEAT as u32, 0, "the next machine step is four ticks away");
    h
}

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

fn planks(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_PLANKS, n)
}

fn leaves(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_LEAVES, n)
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

/// The burn time left of the unit burning (0 with no fuel state yet); the item slots are never a store.
fn burn(h: &TestHost, cell: Cell) -> u32 {
    let d = h.server.world.power_device_at(cell).expect("a Gas Works device");
    assert_eq!(d.kind, PowerDeviceKind::GasWorks);
    d.fuel.as_ref().map_or(0, |f| {
        assert!(f.input.is_none() && f.fuel.is_none() && f.output.is_none() && !f.lit, "item slots stay empty, never lit");
        f.fuel_ticks_remaining
    })
}

fn burning(h: &mut TestHost, cell: Cell, ticks: u32) {
    let d = h.server.world.power_device_at_mut(cell).expect("a Gas Works device");
    d.fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: ticks, ..Default::default() });
}

fn set_timer(h: &mut TestHost, cell: Cell, t: u32) {
    h.server.world.places.machines.get_mut(&cell).expect("a record").timer = t;
}

fn set_stamp(h: &mut TestHost, cell: Cell, s: Option<u64>) {
    h.server.world.places.machines.get_mut(&cell).expect("a record").last_output_tick = s;
}

/// Units of `item` in the chest at `cell` (0 with no storage there).
fn count(h: &TestHost, cell: Cell, item: &Item) -> u32 {
    h.server.world.chest_at(cell).map_or(0, |c| c.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum())
}

fn coal_item() -> Item {
    Item::Material(MaterialId::Coal)
}

/// Every item anywhere in a chest of the world: the Gas Works makes none.
fn items_in_chests(h: &TestHost) -> u32 {
    h.server
        .world
        .block_entities
        .values()
        .filter_map(|e| match e {
            crate::world::BlockEntityData::Chest(c) => Some(c.slots.iter().flatten().map(|s| u32::from(s.count)).sum::<u32>()),
            _ => None,
        })
        .sum()
}

// ── The machine step ──────────────────────────────────────────────────

/// A record at timer 1,999 with a unit burning four ticks charges on the next step: stamped with that tick,
/// remainder 3, no item anywhere, and no destination needed (nothing stands below it). Then, from an empty
/// bank, nine planks (240 each) are the first charge: stamped 1,996 ticks after the first four-burn step,
/// with 160 burn ticks left and the chest empty.
#[test]
fn a_gas_works_charges_at_2000_burn_ticks_and_keeps_the_remainder() {
    let mut h = gas_works(vec![]);
    set_timer(&mut h, AT, GAS_WORKS_PERIOD - 1);
    burning(&mut h, AT, 4);
    let before = items_in_chests(&h);
    let t0 = h.server.tick_counter;
    h.tick(4);
    assert_eq!(stamp(&h, AT), Some(t0 + 4), "charged on the step that reached 2,000");
    assert_eq!((timer(&h, AT), burn(&h, AT)), (3, 0), "the remainder kept");
    assert_eq!(items_in_chests(&h), before, "no item made");
    assert_eq!(h.get_block(AT.0, AT.1 - 1, AT.2), block::AIR, "and no destination below it");

    let mut h = gas_works(vec![planks(9)]);
    let t0 = h.server.tick_counter;
    h.tick(4);
    let first = h.server.tick_counter;
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &Item::Block(block::OAK_PLANKS))), (4, 236, 8), "the first four-burn step");
    h.tick(1_992);
    assert_eq!(stamp(&h, AT), None, "not yet");
    h.tick(4);
    assert_eq!(stamp(&h, AT), Some(first + 1_996), "1,996 ticks after the first four-burn step");
    assert_eq!(stamp(&h, AT), Some(t0 + 2_000));
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &Item::Block(block::OAK_PLANKS))), (0, 160, 0), "nine planks, 160 burn ticks left");
}

/// Power lost while a unit burns: nothing draws, the burn time and the timer hold. An empty feed: nothing at
/// all. Two burn ticks left over an empty chest: the timer advances by exactly two, then holds.
#[test]
fn an_unpowered_or_unfuelled_gas_works_holds_its_timer_and_burn() {
    let mut h = gas_works(vec![coal(2)]);
    h.tick(40);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &coal_item())), (40, 4_760, 1));
    switch(&mut h, AT);
    assert!(!crate::power::is_block_powered(&h.server.world, AT));
    h.tick(400);
    assert_eq!((timer(&h, AT), burn(&h, AT), count(&h, up(AT), &coal_item())), (40, 4_760, 1), "unpowered: everything holds");
    switch(&mut h, AT);
    h.tick(4);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (44, 4_756), "powered again, it carries on");

    let mut h = gas_works(vec![]);
    h.tick(400);
    assert_eq!((timer(&h, AT), burn(&h, AT), stamp(&h, AT)), (0, 0, None), "no fuel: nothing");
    assert!(h.server.world.power_device_at(AT).is_some_and(|d| d.fuel.is_none()), "no fuel state was made");

    let mut h = gas_works(vec![]);
    set_timer(&mut h, AT, 10);
    burning(&mut h, AT, 2);
    h.tick(4);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (12, 0), "two burn ticks, exactly");
    h.tick(400);
    assert_eq!((timer(&h, AT), burn(&h, AT)), (12, 0), "then it holds");
}

/// A record rests at beat entry while its last charge is under 12,000 ticks old on `tick_counter`: at age
/// 11,999 nothing is drawn and nothing burns (bank and chest untouched); at 12,000 it draws. No stamp, and a
/// stamp ahead of the counter, are not resting.
#[test]
fn a_gas_works_rests_while_its_charge_is_under_12000_ticks_old() {
    // The beat's tick: the clock moved on (a multiple of the beat, as a restore aligns it).
    let base = 100_000u64;
    let beat = base + MACHINE_BEAT;
    let run = |s: Option<u64>| {
        let mut h = gas_works(vec![coal(3)]);
        h.server.tick_counter = base;
        set_stamp(&mut h, AT, s);
        burning(&mut h, AT, 100);
        h.tick(4);
        assert_eq!(h.server.tick_counter, beat);
        (burn(&h, AT), count(&h, up(AT), &coal_item()), timer(&h, AT))
    };
    assert_eq!(run(Some(beat - (GAS_WORKS_REST - 1))), (100, 3, 0), "age 11,999: resting, bank and chest untouched");
    assert_eq!(run(Some(beat - GAS_WORKS_REST)), (96, 3, 4), "age 12,000: it burns");
    assert_eq!(run(None), (96, 3, 4), "no stamp: it burns");
    assert_eq!(run(Some(beat + 50)), (96, 3, 4), "a stamp ahead of the counter is not resting");
    // And the resting record draws nothing even with an empty bank.
    let mut h = gas_works(vec![coal(3)]);
    h.server.tick_counter = base;
    set_stamp(&mut h, AT, Some(beat - 1));
    h.tick(400);
    assert_eq!((burn(&h, AT), count(&h, up(AT), &coal_item()), timer(&h, AT)), (0, 3, 0), "nothing drawn while resting");
    // The predicate the step reads.
    let m = |s| Machine { kind: GAS_WORKS_KIND, last_output_tick: s, timer: 0, grove: 0 };
    assert!(crate::places::mill::gas_works_resting(&m(Some(0)), 11_999));
    assert!(!crate::places::mill::gas_works_resting(&m(Some(0)), 12_000));
    assert!(!crate::places::mill::gas_works_resting(&m(None), 5));
    assert!(!crate::places::mill::gas_works_resting(&m(Some(10)), 5));
}

/// The Bloomery's draw (decision 6): only a live chest BLOCK directly above, of any tier but the Commons
/// Shelf, with its storage, and only the first slot holding a fuel. A Shelf, an unopened chest, stale storage
/// under a block that is no chest and a chest off the axis give nothing; a stone before two fuel slots: the
/// first fuel slot gives, the second is untouched.
#[test]
fn a_gas_works_draws_only_the_first_fuel_slot_of_the_chest_above() {
    // A Commons Shelf above.
    let mut h = gas_works(vec![]);
    chest(&mut h, up(AT), block::COMMONS_SHELF, vec![leaves(5)]);
    h.tick(40);
    assert_eq!((burn(&h, AT), timer(&h, AT), count(&h, up(AT), &Item::Block(block::OAK_LEAVES))), (0, 0, 5), "a Shelf gives nothing");
    // An unopened chest above (no storage yet).
    let mut h = gas_works(vec![]);
    h.server.world.remove_block_entity(up(AT));
    assert!(h.server.world.chest_at(up(AT)).is_none());
    h.tick(40);
    assert_eq!((burn(&h, AT), timer(&h, AT)), (0, 0), "an unopened chest gives nothing");
    // Stale storage under a block that is no chest.
    let mut h = gas_works(vec![coal(1)]);
    h.server.world.set_block(AT.0, AT.1 + 1, AT.2, block::STONE);
    assert!(h.server.world.chest_at(up(AT)).is_some(), "the storage is left");
    h.tick(40);
    assert_eq!((burn(&h, AT), timer(&h, AT)), (0, 0), "stale storage under stone gives nothing");
    // A chest off the axis (beside the Gas Works's fuel cell), the cell above empty.
    let mut h = gas_works(vec![]);
    h.server.world.remove_block_entity(up(AT));
    h.set_block(AT.0, AT.1 + 1, AT.2, block::AIR);
    chest(&mut h, (AT.0 - 1, AT.1 + 1, AT.2), block::CHEST, vec![coal(1)]);
    chest(&mut h, (AT.0 - 1, AT.1, AT.2), block::CHEST, vec![coal(1)]);
    h.tick(40);
    assert_eq!((burn(&h, AT), timer(&h, AT)), (0, 0), "a chest off the axis gives nothing");
    // A non-fuel slot before two fuel slots.
    let mut h = gas_works(vec![ItemStack::new_block(block::COBBLESTONE, 64), leaves(2), coal(1)]);
    h.tick(4);
    let c = h.server.world.chest_at(up(AT)).expect("the fuel chest").clone();
    assert_eq!(c.slots[0], Some(ItemStack::new_block(block::COBBLESTONE, 64)), "the stone stays");
    assert_eq!(c.slots[1], Some(leaves(1)), "the first fuel slot gave one");
    assert_eq!(c.slots[2], Some(coal(1)), "the second is untouched");
    assert_eq!((burn(&h, AT), timer(&h, AT)), (16, 4));
}

/// Conservation between beats: coal taken out of the chest after a draw is never burnt. The unit already
/// burning burns out (4,800 ticks), then nothing more.
#[test]
fn fuel_taken_from_the_chest_between_beats_is_not_burnt() {
    let mut h = gas_works(vec![coal(3)]);
    h.tick(4);
    assert_eq!((count(&h, up(AT), &coal_item()), burn(&h, AT)), (2, 4_796), "one drawn");
    // Between two beats, the two left are taken out.
    h.tick(2);
    h.server.world.chest_at_mut(up(AT)).expect("the fuel chest").slots[0] = None;
    h.tick(2);
    assert_eq!(burn(&h, AT), 4_792, "the next beat burnt the unit already burning");
    // Run on through two charges and two rests: the one coal (4,800) is 2,000 + 2,000 + 800, never more.
    let mut charges = Vec::new();
    for _ in 0..450 {
        h.tick(100);
        if let Some(s) = stamp(&h, AT)
            && charges.last() != Some(&s)
        {
            charges.push(s);
        }
    }
    assert_eq!(charges.len(), 2, "two charges from the one coal drawn: {charges:?}");
    assert_eq!((timer(&h, AT), burn(&h, AT)), (800, 0), "and 800 burn ticks towards a third: 4,800 exactly");
    assert_eq!(count(&h, up(AT), &coal_item()), 0);
}

/// Ten planks in the chest, the chest above the Gas Works fed by a hopper: the hopper puts nothing into a
/// chest nobody has opened (no storage); once it is opened, fuel flows and the charge follows.
#[test]
fn a_hopper_fills_the_fuel_chest_only_once_it_is_opened() {
    let mut h = gas_works(vec![]);
    // The fuel chest unopened: its storage removed.
    h.server.world.remove_block_entity(up(AT));
    // A hopper above it, a chest of planks above the hopper.
    let hopper = (AT.0, AT.1 + 2, AT.2);
    h.set_block(hopper.0, hopper.1, hopper.2, block::HOPPER);
    chest(&mut h, (AT.0, AT.1 + 3, AT.2), block::CHEST, vec![planks(10)]);
    h.tick(200);
    assert!(h.server.world.chest_at(up(AT)).is_none(), "the hopper fed nothing into an unopened chest");
    assert_eq!((burn(&h, AT), timer(&h, AT)), (0, 0), "and nothing burns");
    // Opened.
    h.server.world.insert_chest(up(AT), ChestData::new());
    let t_open = h.server.tick_counter;
    h.tick(400);
    assert!(timer(&h, AT) > 0, "fuel flowed and burns");
    for _ in 0..1_000 {
        if stamp(&h, AT).is_some() {
            break;
        }
        h.tick(4);
    }
    let s = stamp(&h, AT).expect("the charge follows");
    assert!(s > t_open + 1_990 && s < t_open + 2_400, "within the hopper's pace of the first draw ({})", s - t_open);
}

// ── Break and replace (F4) ───────────────────────────────────────────

fn charged_mid_burn() -> (TestHost, Machine, u32) {
    let mut h = gas_works(vec![coal(2)]);
    h.tick(2_000);
    h.tick(8);
    let m = record(&h, AT);
    assert!(m.last_output_tick.is_some(), "charged");
    let b = burn(&h, AT);
    assert!(b > 0);
    (h, m, b)
}

/// A same-kind overwrite keeps the record (timer and stamp) and the device (its burn) on every route that can
/// write a Gas Works over a Gas Works: a seat's placement, an operator write, a Plan settling the cell and the
/// restore. The fuel chest spills nothing.
#[test]
fn a_same_kind_overwrite_keeps_the_charge() {
    let (mut h, m, b) = charged_mid_burn();
    let chest_before = h.server.world.chest_at(up(AT)).cloned();
    let kept = |h: &TestHost, how: &str| {
        assert_eq!(h.get_block(AT.0, AT.1, AT.2), block::GAS_WORKS, "{how}");
        assert_eq!(record(h, AT).timer, m.timer, "{how}: the timer");
        assert_eq!(record(h, AT).last_output_tick, m.last_output_tick, "{how}: the stamp");
        assert_eq!(burn(h, AT), b, "{how}: the burn");
        assert_eq!(h.server.world.chest_at(up(AT)).cloned(), chest_before, "{how}: no spill, the chest as it was");
    };
    h.place_power_block(AT.0, AT.1, AT.2, block::GAS_WORKS, Facing::North);
    kept(&h, "a seat's same-kind placement");
    let mut changed = Vec::new();
    assert!(!crate::worldedit::write_cell(&mut h.server.world, [AT.0, AT.1, AT.2], block::GAS_WORKS, &mut changed));
    kept(&h, "an operator write of the block that stands");
    works::ensure_device_and_record(&mut h.server.world, AT);
    kept(&h, "a Plan settling the cell");
    let now = h.server.tick_counter;
    works::restore(&mut h.server.world, now);
    kept(&h, "the restore");
    assert!(works::is_working(&record(&h, AT), h.server.tick_counter), "still working");
}

/// A real break drops the charge, even when a Gas Works is put back in the same tick: `GAS_WORKS -> AIR ->
/// GAS_WORKS` through a seat's break and placement, and through an operator's writes. The device (its burn)
/// and the record (timer and stamp) come back fresh, it stops counting as working, and the fuel chest spills
/// nothing.
#[test]
fn a_break_and_replace_in_one_tick_drops_the_charge() {
    for route in ["seat", "operator"] {
        let (mut h, _, _) = charged_mid_burn();
        let chest_before = h.server.world.chest_at(up(AT)).cloned();
        let tick = h.server.tick_counter;
        if route == "seat" {
            h.break_power_block(AT.0, AT.1, AT.2);
            h.place_power_block(AT.0, AT.1, AT.2, block::GAS_WORKS, Facing::North);
        } else {
            let mut changed = Vec::new();
            assert!(crate::worldedit::write_cell(&mut h.server.world, [AT.0, AT.1, AT.2], block::AIR, &mut changed));
            assert!(crate::worldedit::write_cell(&mut h.server.world, [AT.0, AT.1, AT.2], block::GAS_WORKS, &mut changed));
        }
        assert_eq!(h.server.tick_counter, tick, "{route}: within one tick");
        assert_eq!(record(&h, AT).timer, 0, "{route}: the timer is fresh");
        assert_eq!(record(&h, AT).last_output_tick, None, "{route}: the stamp is dropped");
        assert_eq!(burn(&h, AT), 0, "{route}: the burn is dropped");
        assert_eq!(record(&h, AT), works::fresh(GAS_WORKS_KIND), "{route}: a fresh record");
        assert!(!works::is_working(&record(&h, AT), h.server.tick_counter), "{route}: no longer working");
        assert_eq!(h.server.world.chest_at(up(AT)).cloned(), chest_before, "{route}: no spill");
    }
}

// ── The day clock (Major 5) ───────────────────────────────────────────

/// Two rigs side by side; one has its day clock set, sped up and slept through (the night skip writes the day
/// clock only). The charges, the stamps, the rests and the working window are the same in both: they run on
/// `tick_counter` only.
#[test]
fn the_day_clock_never_moves_a_charge() {
    let mut a = gas_works(vec![coal(8)]);
    let mut b = gas_works(vec![coal(8)]);
    let mut stamps = (Vec::new(), Vec::new());
    for step in 0..(30_000 / 100) {
        match step {
            10 => b.server.world_time = 18_000,      // `/time set night`
            40 => b.server.world_time_step = 50,      // `/time speed 50`
            60 => b.server.world_time_step = 1,
            150 => b.server.world_time = 0,           // slept: the night skip
            200 => b.server.world_time = 23_999,
            _ => {}
        }
        a.tick(100);
        b.tick(100);
        for (h, v) in [(&a, &mut stamps.0), (&b, &mut stamps.1)] {
            if let Some(s) = stamp(h, AT)
                && v.last() != Some(&s)
            {
                v.push(s);
            }
        }
        assert_eq!(record(&a, AT), record(&b, AT), "step {step}: the record");
        assert_eq!(burn(&a, AT), burn(&b, AT), "step {step}: the burn");
        assert_eq!(
            works::is_working(&record(&a, AT), a.server.tick_counter),
            works::is_working(&record(&b, AT), b.server.tick_counter),
            "step {step}: the working window"
        );
    }
    assert_ne!(a.server.world_time, b.server.world_time, "the day clocks differ");
    assert_eq!(stamps.0, stamps.1);
    assert!(stamps.0.len() >= 3, "charged, rested, charged again ({:?})", stamps.0);
    // The beat arithmetic: the second charge 13,996 after the first, while powered and fuelled.
    assert_eq!(stamps.0[1] - stamps.0[0], 12_000 + 1_996, "from rest: resumes at 12,000, charges at 13,996");
    assert!(stamps.0[1] - stamps.0[0] < WORKING_TICKS, "a working Gas Works never lapses");
}

// ── Counting for Air ─────────────────────────────────────────────────

const KEY: PlaceKey = PlaceKey::new(2, 2);
const HEARTH: Cell = (40, Y, 40);
const HOME: Vec3 = Vec3::new(40.5, 64.0, 42.5);

/// A Steady Place with a body and a stone floor; machines run.
fn plain() -> TestHost {
    let mut h = rig(2);
    for x in 36..46 {
        for z in 38..46 {
            h.server.world.set_block(x, Y - 1, z, block::STONE);
        }
    }
    h.teleport_player(0, HOME);
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("a Place");
    h
}

fn place(h: &TestHost) -> &Place {
    &h.server.world.places.places[&KEY]
}

/// Life seeded alive (the place's own input; these fixtures are bare, so it eases down over a run).
/// Air is also put back just short of turning (one rise step at s = 6 is about 111,000 billionths): before the
/// first charge was counted Air had no capacity and fell, which is the fixture's wait, not the rule under test.
fn revive(w: &mut crate::world::World, key: PlaceKey) {
    let p = w.places.places.get_mut(&key).expect("the Place");
    assert!(!p.rungs[AIR].plentiful, "Air has not turned yet");
    p.rungs[AIR].progress = FULL - 100_000;
    p.life = 1_000;
    p.life_known = true;
    p.was_alive = true;
}

/// The uncapped count of working Gas Works the world gives the recount of `key` at `tick`.
fn count_at(h: &TestHost, key: PlaceKey, tick: u64) -> u8 {
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], tick);
    reads.count_reads(key).gas_works
}

/// One Places step of real server ticks, mobs off.
fn real_step(h: &mut TestHost) {
    for _ in 0..20 {
        h.server.ecs.clear();
        h.server.tick();
    }
}

/// Real steps until the Place is recounted.
fn real_recount(h: &mut TestHost) {
    let before = place(h).counted_tick;
    for _ in 0..70 {
        real_step(h);
        if place(h).counted_tick != before {
            return;
        }
    }
    panic!("no recount within 1,400 ticks");
}

/// Real steps until the Gas Works at `at` is stamped.
fn until_charged(h: &mut TestHost, at: Cell) -> u64 {
    for _ in 0..120 {
        if let Some(s) = stamp(h, at) {
            return s;
        }
        real_step(h);
    }
    panic!("no charge at {at:?} within 2,400 ticks");
}

/// The world's count and the capacity it gives: 0, 3, 6 and 6 for none to three working Gas Works, the
/// uncapped count kept (3 for the third), at a real recount each time.
#[test]
fn a_third_working_gas_works_adds_no_air() {
    let mut h = plain();
    real_recount(&mut h);
    assert_eq!((count_at(&h, KEY, h.server.tick_counter), place(&h).capacity[AIR]), (0, 0));
    let cells = [(37, Y, 36), (41, Y, 36), (45, Y, 36)];
    for (n, &c) in cells.iter().enumerate() {
        gas_works_at(&mut h, c, vec![coal(4)]);
        until_charged(&mut h, c);
        real_recount(&mut h);
        let want = [3u16, 6, 6][n];
        assert_eq!(count_at(&h, KEY, h.server.tick_counter), n as u8 + 1, "the uncapped count with {} working", n + 1);
        assert_eq!(place(&h).capacity[AIR], want, "{} working Gas Works give {want}", n + 1);
        assert_eq!(crate::places::capacity::air(n as u8 + 1), want);
    }
}

/// A dedicated server's Gas Works counts for Air from a real charge (no injected stamp): Air 0 at the recount
/// before it, 3 at the recount after.
#[test]
fn a_dedicated_server_gas_works_counts_for_air() {
    let mut h = plain();
    gas_works_at(&mut h, (40, Y, 36), vec![planks(9)]);
    real_recount(&mut h);
    assert_eq!(stamp(&h, (40, Y, 36)), None);
    assert_eq!(place(&h).capacity[AIR], 0, "nothing working yet");
    let s = until_charged(&mut h, (40, Y, 36));
    real_recount(&mut h);
    assert!(place(&h).counted_tick.is_some_and(|t| t >= s));
    assert_eq!(place(&h).capacity[AIR], 3, "one working Gas Works gives 3");
    assert_eq!(place(&h).rungs[AIR].progress, 0, "Air does not turn before Iron is Plentiful");
}

/// The footprint's last included column counts, its first excluded column does not; a Gas Works record over a
/// cell that holds another Works block counts for nothing.
#[test]
fn a_gas_works_outside_the_footprint_counts_for_no_place() {
    let mut h = plain();
    let col = |x: i32| PlaceKey::column_of(x);
    let last_in = (96..200).rev().find(|&x| KEY.contains_column(col(x), col(40))).expect("an included column");
    assert!(!KEY.contains_column(col(last_in + 1), col(40)), "the next x is outside");
    let (inside, outside) = ((last_in, Y, 40), (last_in + 1, Y, 44));
    gas_works_at(&mut h, inside, vec![coal(1)]);
    gas_works_at(&mut h, outside, vec![coal(1)]);
    let (a, b) = (until_charged(&mut h, inside), until_charged(&mut h, outside));
    let now = h.server.tick_counter;
    assert!(now >= a && now >= b);
    assert_eq!(count_at(&h, KEY, now), 1, "the last included column counts, the first excluded does not");
    // A record of the Gas Works's kind over a Bloomery: it holds no block of its kind.
    let wrong = (37, Y, 44);
    fit(&mut h, wrong, block::BLOOMERY);
    h.server.world.places.machines.insert(wrong, Machine { kind: GAS_WORKS_KIND, last_output_tick: Some(now), timer: 0, grove: 0 });
    assert_eq!(count_at(&h, KEY, now), 1, "a mismatched record counts for nothing");
}

/// One Gas Works, nine planks: one charge only. It counts at age 23,999 and not at 24,000; a recount that
/// falls exactly on the expiry drops it, and one before it keeps it. The charge is aligned on a recount tick
/// (dedicated order: the machine before the Places step, so it counts at once).
#[test]
fn a_gas_works_stops_counting_24000_ticks_after_its_last_charge() {
    let mut h = plain();
    let at = (40, Y, 36);
    gas_works_at(&mut h, at, vec![]);
    h.tick(420);
    assert_eq!(place(&h).counted_tick, Some(20));
    // Fuel lands so the first four-burn step is 424: the charge at 424 + 1,996 = 2,420, a recount tick.
    h.server.world.chest_at_mut(up(at)).unwrap().slots[0] = Some(planks(9));
    h.tick(2_000);
    let s = stamp(&h, at).expect("charged");
    assert_eq!(s, 2_420);
    assert_eq!(place(&h).counted_tick, Some(s), "a recount on the charge tick");
    assert_eq!(place(&h).capacity[AIR], 3, "counted at once");
    assert_eq!(count_at(&h, KEY, s + 23_999), 1, "at age 23,999");
    assert_eq!(count_at(&h, KEY, s + 24_000), 0, "and not at 24,000");
    while h.server.tick_counter < s + 22_800 {
        real_step(&mut h);
    }
    assert_eq!(place(&h).counted_tick, Some(s + 22_800));
    assert_eq!(place(&h).capacity[AIR], 3, "a recount before the expiry keeps it");
    while h.server.tick_counter < s + 24_000 {
        real_step(&mut h);
    }
    assert_eq!(place(&h).counted_tick, Some(s + WORKING_TICKS), "a recount aligned on the expiry");
    assert_eq!(place(&h).capacity[AIR], 0, "drops it");
    assert_eq!(stamp(&h, at), Some(s), "with no charge since (160 burn ticks were all it had)");
}

/// `plain()` grassed over, its lower four rungs seeded Plentiful, Air seeded just short of turning (one step of
/// the rise with Air met) and Life alive: an early-Steady Village.
fn early_steady_village() -> TestHost {
    let mut h = plain();
    for x in 24..60 {
        for z in 24..60 {
            if h.server.world.get_block(x, Y - 1, z) == block::AIR {
                h.server.world.set_block(x, Y - 1, z, block::GRASS);
            }
        }
    }
    {
        let p = h.server.world.places.places.get_mut(&KEY).expect("the Place");
        for r in 0..4 {
            p.rungs[r] = RungState { progress: FULL, plentiful: true };
        }
        p.rungs[AIR] = RungState { progress: FULL - 50_000, plentiful: false };
        p.life = 1_000;
        p.life_known = true;
        p.was_alive = true;
    }
    assert_eq!(place(&h).stage(), Stage::Village);
    h
}

/// An early-Steady Village (seeded as above) with a body in it: Air's need is 6, so one Gas Works (3) leaves it short and asks 12 at a
/// real recount, and Air holds; the second (6) meets it, ask 12 closes at the next recount and Air turns: a
/// Town.
#[test]
fn one_gas_works_leaves_an_early_steady_village_short_and_two_make_a_town() {
    let mut h = early_steady_village();
    let need = |h: &TestHost| crate::places::step::need_effs(place(h).land, 2, h.server.world.places.lived_ticks)[AIR];
    let a = (38, Y, 36);
    gas_works_at(&mut h, a, vec![coal(4)]);
    until_charged(&mut h, a);
    real_recount(&mut h);
    let p = place(&h);
    assert!(p.alive(), "Life is alive");
    assert_eq!(need(&h), 6, "early Steady: Air's need is 6");
    assert_eq!(p.capacity[AIR], 3);
    assert!(p.asks.contains(&12), "ask 12 is shown: {:?}", p.asks);
    assert_eq!(p.stage(), Stage::Village, "one leaves it short");
    let held = p.rungs[AIR].progress;
    real_step(&mut h);
    assert_eq!(place(&h).rungs[AIR].progress, held, "3 holds Air, never raises it");

    let b = (42, Y, 36);
    gas_works_at(&mut h, b, vec![coal(4)]);
    until_charged(&mut h, b);
    real_recount(&mut h);
    let p = place(&h);
    assert_eq!(need(&h), 6);
    assert_eq!(p.capacity[AIR], 6);
    assert!(!p.asks.contains(&12), "the second closes ask 12: {:?}", p.asks);
    assert_ne!(p.closed_asks & (1 << 12), 0, "ask 12 is ticked as closed at this recount");
    // Life is the place's own input, not this test's: a bare fixture's Life eases down over the two charges,
    // so it is set alive again here (the rule needs `alive` for any rise).
    revive(&mut h.server.world, KEY);
    assert!(place(&h).alive());
    for _ in 0..5 {
        if place(&h).stage() == Stage::Town {
            break;
        }
        real_step(&mut h);
    }
    let p = place(&h);
    assert_eq!(
        p.stage(),
        Stage::Town,
        "two meet the base Air need: a Town (alive {}, life {}, rungs {:?}, capacity {:?}, need {:?})",
        p.alive(),
        p.life,
        p.rungs,
        p.capacity,
        need(&h)
    );
    real_recount(&mut h);
    assert_eq!(place(&h).closed_asks & (1 << 12), 0, "the closed tick lasts one recount");
}

// ── A save whose clock fell back (S8a diff review, 1) ────────────────

/// A save whose clock fell back between the Place's last recount and a later charge of both its Gas Works: the
/// two stamps stand ahead of the saved counter, and both machines are unpowered. The restore clears both stamps
/// AND the Place's recount, so the six Air cached at that recount is not carried into the reopened world: the
/// first Places step after the real reopen recounts (Air 0, ask 12 shown again), and the Village, Air just short
/// of turning, stays a Village. The folder opener the other native paths share (`save::load_world`, the same
/// `places_save::restore`) leaves the recount due too.
#[test]
fn a_cleared_future_stamp_supplies_no_air_after_a_reopen() {
    let _root = crate::save::WorldsRootGuard::new("gas-works-stale-air");
    let mut h = early_steady_village();
    let (a, b) = ((38, Y, 36), (42, Y, 36));
    for c in [a, b] {
        gas_works_at(&mut h, c, vec![coal(4)]);
        until_charged(&mut h, c);
    }
    real_recount(&mut h);
    assert_eq!(place(&h).capacity[AIR], 6, "two working Gas Works counted");
    let counted = place(&h).counted_tick.expect("a recount");
    // The damaged save: both charges stamped ahead of the clock it carries, the power off, Air just short.
    let clock = h.server.tick_counter;
    assert!(clock - counted < crate::places::step::RECOUNT_TICKS, "the cached count is still in date at the saved clock");
    for c in [a, b] {
        switch(&mut h, c);
        set_stamp(&mut h, c, Some(clock + 5_000));
    }
    {
        let p = h.server.world.places.places.get_mut(&KEY).expect("the Place");
        p.rungs[AIR] = RungState { progress: FULL - 50_000, plentiful: false };
        p.life = 1_000;
        p.life_known = true;
        p.was_alive = true;
    }
    h.server.try_save().expect("the world saves");
    let name = h.server.world_name.clone();
    let mut meta = crate::save::WorldMeta::new(&name);
    meta.pace = 2;
    meta.seed = 42;
    meta.worldgen_version = h.server.world.generator.version();
    crate::save::save_world_meta(&name, &meta).expect("the meta");

    let mut back = TestHost::start_with(crate::test_harness::TestConfig { world_name: name.clone(), do_initial_load: true, ..Default::default() });
    back.server.simulates_block_machines = true;
    back.teleport_player(0, HOME);
    assert_eq!((back.server.world.pace, back.server.tick_counter), (2, clock), "the pace and the saved clock");
    for c in [a, b] {
        assert_eq!(stamp(&back, c), None, "the future stamp at {c:?} cleared");
        assert!(!crate::power::is_block_powered(&back.server.world, c), "and it stays unpowered");
    }
    assert_eq!(place(&back).counted_tick, None, "the restore made the Place's recount due");
    real_step(&mut back);
    let p = place(&back);
    assert!(p.counted_tick.is_some_and(|t| t >= clock), "recounted at the first step after the reopen");
    assert_eq!(p.capacity[AIR], 0, "no working Gas Works: no Air");
    assert!(p.asks.contains(&12), "ask 12 is shown again: {:?}", p.asks);
    for _ in 0..10 {
        real_step(&mut back);
    }
    assert_eq!(place(&back).stage(), Stage::Village, "Air never turned on the stale count: {:?}", place(&back).rungs[AIR]);
    assert!(!place(&back).rungs[AIR].plentiful);

    let mut w = crate::world::World::new();
    crate::save::load_world(&name, &mut w).expect("the folder opener");
    assert_eq!(w.places.places[&KEY].counted_tick, None, "the folder opener: the recount is due");
    assert_eq!(w.places.machines[&a].last_output_tick, None);
}

// ── A joiner's view (packet 80) ──────────────────────────────────────

/// A dedicated server's early-Steady Village (seeded as above) told to a real joined client: with one working
/// Gas Works its `PlaceView` carries ask 12 and stage Village; with two, ask 12 is gone and ticked as closed,
/// and once Air turns the view reads Town with Air's Plentiful bit. Read from the views the client received.
#[test]
fn a_joiner_reads_ask_12_and_town_from_the_place_view() {
    use super::places_joined::{cell_beside, founded_by_the_host, rig as joined_rig};
    use crate::places_wire::{view_of, BEAT_TICKS};
    let (_g, mut hs, mut j, slot) = joined_rig("gas-works-view", false);
    hs.server.simulates_block_machines = true;
    let hearth = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, hearth);
    let run = |hs: &mut crate::hosted_server::HostedServer, j: &mut super::push_joiner::Joiner, n: u32| {
        for _ in 0..n {
            j.ack();
            hs.tick();
            j.take_in();
        }
    };
    let place = |hs: &crate::hosted_server::HostedServer| hs.server.world.places.places[&key].clone();
    run(&mut hs, &mut j, 40);
    {
        let p = hs.server.world.places.places.get_mut(&key).expect("the Place");
        for r in 0..4 {
            p.rungs[r] = RungState { progress: FULL, plentiful: true };
        }
        p.rungs[AIR] = RungState { progress: FULL - 50_000, plentiful: false };
        p.life = 1_000;
        p.life_known = true;
        p.was_alive = true;
    }
    let charge = |hs: &mut crate::hosted_server::HostedServer, j: &mut super::push_joiner::Joiner, dx: i32| {
        let c = cell_beside(hs, slot, dx, 0, -3);
        let w = &mut hs.server.world;
        w.set_block(c.0, c.1, c.2, block::GAS_WORKS);
        w.insert_power_device(c, crate::power::PowerDeviceData::new(PowerDeviceKind::GasWorks, Facing::North));
        works::follow_block(w, c, block::AIR, block::GAS_WORKS);
        let l = lever(c);
        w.set_block(l.0, l.1, l.2, block::LEVER);
        let mut dev = crate::power::PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
        dev.on = true;
        w.insert_power_device(l, dev);
        w.set_block(c.0, c.1 + 1, c.2, block::CHEST);
        let mut fuel = ChestData::new();
        fuel.slots[0] = Some(coal(2));
        w.insert_chest(up(c), fuel);
        for _ in 0..2_100 {
            if hs.server.world.places.machines[&c].last_output_tick.is_some() {
                return;
            }
            run(hs, j, 1);
        }
        panic!("no charge");
    };
    let recount = |hs: &mut crate::hosted_server::HostedServer, j: &mut super::push_joiner::Joiner| {
        let before = hs.server.world.places.places[&key].counted_tick;
        for _ in 0..1_400 {
            run(hs, j, 1);
            if hs.server.world.places.places[&key].counted_tick != before {
                return;
            }
        }
        panic!("no recount");
    };
    let told = |hs: &mut crate::hosted_server::HostedServer, j: &mut super::push_joiner::Joiner| {
        run(hs, j, 2 * BEAT_TICKS as u32);
        let want = view_of(&hs.server.world.places.places[&key], false);
        let got = j.rc.remote_places().view(key).map(|(_, v)| *v);
        assert_eq!(got, Some(want), "the joiner holds the Place as it stands");
        want
    };
    charge(&mut hs, &mut j, -2);
    recount(&mut hs, &mut j);
    assert_eq!(place(&hs).capacity[AIR], 3);
    let v = told(&mut hs, &mut j);
    assert!(v.asks.contains(&12), "one Gas Works: the joiner reads ask 12: {:?}", v.asks);
    assert_eq!(v.stage, Stage::Village as u8, "and a Village");
    assert_eq!(v.plentiful & (1 << AIR), 0);

    charge(&mut hs, &mut j, 2);
    recount(&mut hs, &mut j);
    assert_eq!(place(&hs).capacity[AIR], 6);
    let v = told(&mut hs, &mut j);
    assert!(!v.asks.contains(&12), "two: ask 12 is gone: {:?}", v.asks);
    assert_ne!(v.closed_asks & (1 << 12), 0, "and ticked as closed");
    revive(&mut hs.server.world, key);
    for _ in 0..10 {
        if place(&hs).stage() == Stage::Town {
            break;
        }
        run(&mut hs, &mut j, 20);
    }
    let p = place(&hs);
    assert_eq!(p.stage(), Stage::Town, "the authority's Place is a Town (alive {}, rungs {:?}, capacity {:?})", p.alive(), p.rungs, p.capacity);
    let v = told(&mut hs, &mut j);
    assert_eq!(v.stage, Stage::Town as u8, "the joiner reads Town");
    assert_ne!(v.plentiful & (1 << AIR), 0, "with Air Plentiful");
}
