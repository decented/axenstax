//! Tier 3 S8a — the Gas Works through the save: layout revision 16 (footer 84, still 68 fields), every
//! writer and its opener, a genuine footer-83 world, the restore's clamps and its clear of a future stamp,
//! and a charge across a reopen and an authority checkpoint restore.

use crate::block::{self, BlockId};
use crate::chest::ChestData;
use crate::item::ItemStack;
use crate::meta::Facing;
use crate::places::state::{Cell, Machine};
use crate::places::works::{self, GAS_WORKS_KIND};
use crate::power::{PowerDeviceData, PowerDeviceKind};
use crate::save::{self, world_dir, WorldsRootGuard};
use crate::save_format::{
    allowed_field_counts, footer_bytes, split_save_footer, SAVE_FORMAT_VERSION, SAVE_LAYOUT_REVISION, WORLD_SAVE_FIELD_COUNT,
};
use crate::server::GameServer;
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::TestHost;
use crate::world::World;

/// High above the terrain near the load centre, so a reopened world's generation never touches them.
const AT: Cell = (8, 120, 8);
const PAST: Cell = (12, 120, 8);
const NOW: Cell = (16, 120, 8);
const BLOOM: Cell = (4, 120, 8);
const CLOCK: u64 = 30_000;

fn new_world(name: &str) -> GameServer {
    let mut s = GameServer::new(0, name.into(), 42);
    s.world.pace = 0;
    s
}

fn works_at(w: &mut World, cell: Cell, id: BlockId, m: Machine) {
    w.set_block(cell.0, cell.1, cell.2, id);
    w.insert_power_device(cell, PowerDeviceData::new(crate::power::device_kind_for_block(id).expect("a Works device"), Facing::North));
    w.places.machines.insert(cell, m);
}

fn burning(w: &mut World, cell: Cell, ticks: u32) {
    w.power_device_at_mut(cell).expect("a device").fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: ticks, ..Default::default() });
}

fn burn_at(w: &World, cell: Cell) -> u32 {
    w.power_device_at(cell).and_then(|d| d.fuel.as_ref()).map_or(0, |f| f.fuel_ticks_remaining)
}

fn powered(w: &mut World, cell: Cell) {
    let lever = (cell.0 + 1, cell.1, cell.2);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    dev.on = true;
    w.insert_power_device(lever, dev);
}

fn world_dat(name: &str) -> Vec<u8> {
    std::fs::read(world_dir(name).join("world.dat")).expect("world.dat")
}

fn reopen(name: &str) -> TestHost {
    let mut back = GameServer::new(0, name.into(), 42);
    back.initial_load().expect("the world opens");
    back.simulates_block_machines = true;
    TestHost::adopt(back)
}

fn record(w: &World, cell: Cell) -> Machine {
    w.places.machines.get(&cell).cloned().expect("a machine record")
}

fn gas(stamp: Option<u64>, timer: u32) -> Machine {
    Machine { kind: GAS_WORKS_KIND, last_output_tick: stamp, timer, grove: 0 }
}

/// A Gas Works's record and device as saved and restored: a stamp before the saved clock and one equal to it
/// are kept, a stamp ahead of it is cleared; a timer of 2,500 comes back at 1,999, and 48,000 burn ticks at
/// one coal's 4,800 (a Bloomery's too). A real save and reopen through the server's opener.
#[test]
fn restore_clears_a_future_stamp_and_keeps_a_past_one() {
    let _root = WorldsRootGuard::new("gas-works-future");
    let name = "future";
    let mut s = new_world(name);
    s.tick_counter = CLOCK;
    works_at(&mut s.world, AT, block::GAS_WORKS, gas(Some(CLOCK + 10_000), 2_500));
    works_at(&mut s.world, PAST, block::GAS_WORKS, gas(Some(CLOCK - 5_000), 10));
    works_at(&mut s.world, NOW, block::GAS_WORKS, gas(Some(CLOCK), 1_999));
    works_at(&mut s.world, BLOOM, block::BLOOMERY, Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(CLOCK + 10_000), timer: 5, grove: 0 });
    for c in [AT, BLOOM] {
        burning(&mut s.world, c, 48_000);
    }
    s.try_save().expect("the world saves");
    let saved = save::read_world_save(&world_dat(name)).expect("readable");
    assert_eq!(saved.clock().map(|c| c.tick_counter), Some(CLOCK), "the clock is saved");
    let rows = saved.places.map(|p| p.machines).unwrap_or_default();
    let row = rows.iter().find(|r| r.cell == AT).expect("the Gas Works's row");
    assert_eq!((row.kind, row.last_output_tick, row.timer), (GAS_WORKS_KIND, Some(CLOCK + 10_000), 2_500), "saved as it stood");
    let h = reopen(name);
    let w = &h.server.world;
    assert_eq!(h.server.tick_counter, CLOCK, "the counter is the saved one");
    assert_eq!(record(w, AT), gas(None, 1_999), "the future stamp cleared, the timer clamped");
    assert_eq!(record(w, PAST), gas(Some(CLOCK - 5_000), 10), "a past stamp kept");
    assert_eq!(record(w, NOW), gas(Some(CLOCK), 1_999), "a stamp equal to the counter kept");
    assert_eq!(record(w, BLOOM).last_output_tick, Some(CLOCK + 10_000), "a Bloomery's future stamp is not cleared (T §15)");
    assert_eq!((burn_at(w, AT), burn_at(w, BLOOM)), (4_800, 4_800), "one coal's burn at most, both kinds");
    assert_eq!(w.power_device_at(AT).map(|d| d.kind), Some(PowerDeviceKind::GasWorks));
}

/// What a charge-equivalence run carries: the fuel chest, burn, timer, stamp.
type GasState = (Vec<Option<ItemStack>>, u32, u32, Option<u64>);

fn state(h: &TestHost) -> GasState {
    let w = &h.server.world;
    let fuel = w.chest_at((AT.0, AT.1 + 1, AT.2)).map(|c| c.slots.clone()).unwrap_or_default();
    let m = record(w, AT);
    (fuel, burn_at(w, AT), m.timer, m.last_output_tick)
}

/// A powered Gas Works at `AT` with ten planks in the chest above, fresh.
fn stocked(w: &mut World) {
    works_at(w, AT, block::GAS_WORKS, works::fresh(GAS_WORKS_KIND));
    powered(w, AT);
    let mut fuel = ChestData::new();
    fuel.slots[0] = Some(ItemStack::new_block(block::OAK_PLANKS, 10));
    w.set_block(AT.0, AT.1 + 1, AT.2, block::CHEST);
    w.insert_chest((AT.0, AT.1 + 1, AT.2), fuel);
}

fn run_to_timer(h: &mut TestHost, at_least: u32) {
    for _ in 0..2_500 {
        if record(&h.server.world, AT).timer >= at_least {
            assert_eq!(record(&h.server.world, AT).last_output_tick, None, "before the charge");
            return;
        }
        h.tick(1);
    }
    panic!("the timer never reached {at_least}");
}

/// Ticks until the Gas Works charges, the tick it stamped.
fn until_charged(h: &mut TestHost) -> u64 {
    for _ in 0..200 {
        if let Some(s) = record(&h.server.world, AT).last_output_tick {
            return s;
        }
        h.tick(1);
    }
    panic!("no charge within 200 ticks");
}

/// A Gas Works saved a few beats before its charge and reopened charges once, at most two beats from the run
/// that never stopped, and the fuel burnt matches; then both rest.
#[test]
fn a_reopen_shifts_a_charge_by_at_most_two_beats_and_never_loses_one() {
    let _root = WorldsRootGuard::new("gas-works-reopen");
    let name = "reopen";
    let mut s = new_world(name);
    stocked(&mut s.world);
    s.try_save().expect("the world saves");
    let mut a = reopen(name);
    run_to_timer(&mut a, GAS_WORKS_PERIOD_LESS_THREE_BEATS);
    a.server.try_save().expect("saved before the charge");
    let mut b = reopen(name);
    let (ta, tb) = (until_charged(&mut a), until_charged(&mut b));
    assert!(ta.abs_diff(tb) <= 2 * MACHINE_BEAT, "the charge moved by at most two beats ({ta} vs {tb})");
    // Run both well past the charge: each charged exactly once and burnt the same.
    while a.server.tick_counter < ta.max(tb) + 400 {
        a.tick(1);
    }
    while b.server.tick_counter < a.server.tick_counter {
        b.tick(1);
    }
    let (sa, sb) = (state(&a), state(&b));
    assert_eq!((sa.3, sb.3), (Some(ta), Some(tb)), "one charge each, never a second");
    let bought = |s: &GasState| 2_000 + s.1 + s.2 + 240 * s.0[0].as_ref().map_or(0, |st| u32::from(st.count));
    assert_eq!(bought(&sa), bought(&sb), "the same fuel, burnt or left");
    assert_eq!(bought(&sa), 2_400, "ten planks in all");
}

const GAS_WORKS_PERIOD_LESS_THREE_BEATS: u32 = works::GAS_WORKS_PERIOD - 3 * MACHINE_BEAT as u32;

/// An authority checkpoint restore of a Gas Works a few beats before its charge charges on the same tick as
/// the run that never stopped, tick for tick.
#[test]
fn an_authority_checkpoint_restores_a_gas_works_to_the_same_charge_tick() {
    let mut h = super::authority_checkpoint::fixture("gas-works-ckpt", 0);
    stocked(&mut h.server.world);
    run_to_timer(&mut h, GAS_WORKS_PERIOD_LESS_THREE_BEATS);
    let bytes = super::authority_checkpoint::persist_and_checkpoint(&mut h);
    let restored = super::authority_checkpoint::restore(&h, &bytes).expect("the checkpoint restores");
    let mut r = TestHost::adopt(restored);
    assert!(r.server.simulates_block_machines, "the restored authority runs its machine phase");
    assert_eq!(state(&h), state(&r), "straight after the restore");
    for t in 1..=40 {
        h.tick(1);
        r.tick(1);
        assert_eq!(state(&h), state(&r), "tick {t} after the restore");
    }
    assert!(state(&r).3.is_some(), "charged, on the same tick");
}

/// Layout revision 16 makes footer 84 with 68 fields. Through each writer and its opener (the server's, the
/// folder writer, the autosave and the record builder) a Gas Works's record (kind 3) and device (tag 18, its
/// burn) come back as saved. A genuine footer-83 world (a Bloomery, no Gas Works) loads and is written back at
/// 84.
#[test]
fn footer_84_round_trips_every_writer_and_a_genuine_footer_83_loads() {
    assert_eq!((WORLD_SAVE_FIELD_COUNT, SAVE_LAYOUT_REVISION, SAVE_FORMAT_VERSION), (68, 16, 84));
    assert_eq!(allowed_field_counts(84), &[68]);
    assert_eq!(allowed_field_counts(83), &[68], "footer 83 is still in the table");
    let _root = WorldsRootGuard::new("gas-works-footer");
    let name = "footer84";
    let m = gas(Some(77), 1_234);
    let mut s = new_world(name);
    s.tick_counter = 1_000;
    works_at(&mut s.world, AT, block::GAS_WORKS, m.clone());
    burning(&mut s.world, AT, 321);
    let check = |w: &World, how: &str| {
        assert_eq!(w.get_block(AT.0, AT.1, AT.2), block::GAS_WORKS, "{how}: the block");
        assert_eq!(w.power_device_at(AT).map(|d| d.kind), Some(PowerDeviceKind::GasWorks), "{how}: the device");
        assert_eq!(burn_at(w, AT), 321, "{how}: its burn");
        assert_eq!(record(w, AT), m, "{how}: the record");
    };
    let saved_row = |ws: &save::WorldSave, how: &str| {
        let rows = ws.places.as_ref().map(|p| p.machines.clone()).unwrap_or_default();
        let row = rows.iter().find(|r| r.cell == AT).unwrap_or_else(|| panic!("{how}: the record row"));
        assert_eq!((row.kind, row.last_output_tick, row.timer), (GAS_WORKS_KIND, Some(77), 1_234), "{how}: the saved row");
        let dev = ws.power_devices.iter().find(|d| (d.x, d.y, d.z) == AT).unwrap_or_else(|| panic!("{how}: the device row"));
        assert_eq!(bincode::serialize(&dev.data.kind).unwrap(), 18u32.to_le_bytes(), "{how}: kind tag 18");
    };

    // The record builder. Every writer is given the clock its real caller passes (the restore reads it).
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 80.0, 0.0), 1.0);
    let clock = s.saved_clock();
    let rec = save::build_world_save(&s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).expect("a record");
    saved_row(&rec, "the record builder");

    // The server's writer and opener.
    s.try_save().expect("the world saves");
    let bytes = world_dat(name);
    assert_eq!(split_save_footer(&bytes).1, Some(84), "written at footer 84");
    saved_row(&save::read_world_save(&bytes).expect("readable"), "the server's writer");
    check(&reopen(name).server.world, "the server's opener");

    // The folder writer and opener.
    save::save_world("folder", &s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).unwrap();
    let bytes = world_dat("folder");
    assert_eq!(split_save_footer(&bytes).1, Some(84));
    saved_row(&save::read_world_save(&bytes).expect("readable"), "the folder writer");
    let mut w = World::new();
    save::load_world("folder", &mut w).unwrap();
    assert_eq!(record(&w, AT), m, "the folder opener: the record");
    assert_eq!(burn_at(&w, AT), 321, "the folder opener: the burn");

    // The autosave.
    save::autosave_world("auto", &s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).unwrap();
    let mut w = World::new();
    let (auto, _) = save::load_autosave("auto", &mut w).unwrap();
    saved_row(&auto, "the autosave writer");
    assert_eq!(record(&w, AT), m, "the autosave opener: the record");

    // A genuine footer-83 world: a Bloomery (block 384) and its record, no Gas Works, footer 83.
    let name = "footer83";
    let mut s = new_world(name);
    let bm = Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(9), timer: 12, grove: 0 };
    works_at(&mut s.world, BLOOM, block::BLOOMERY, bm.clone());
    s.try_save().expect("the world saves");
    let bytes = world_dat(name);
    let mut body = split_save_footer(&bytes).0.to_vec();
    body.extend_from_slice(&footer_bytes(83));
    std::fs::write(world_dir(name).join("world.dat"), body).expect("rewritten at 83");
    assert!(save::world_open_refusal(name).is_none(), "footer 83 is not refused");
    let h = reopen(name);
    assert_eq!(record(&h.server.world, BLOOM), bm, "it loads as saved");
    h.server.try_save().expect("saves again");
    assert_eq!(split_save_footer(&world_dat(name)).1, Some(SAVE_FORMAT_VERSION), "and is written back at 84");
}
