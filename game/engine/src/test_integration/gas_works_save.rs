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
    allowed_field_counts, split_save_footer, SAVE_FORMAT_VERSION, SAVE_LAYOUT_REVISION, WORLD_SAVE_FIELD_COUNT,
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
/// `world.dat` and its one chunk file as the footer-83 writer (53c18fde) wrote them: see the footer test.
const FOOTER_83_WORLD: &[u8] = include_bytes!("gas_works_fixtures/footer83_world.dat");
const FOOTER_83_CHUNK: &[u8] = include_bytes!("gas_works_fixtures/footer83_chunk_0_7_0.chunk");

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

/// An authority checkpoint restore of a cable-fed Gas Works a few beats before its charge charges on the same
/// tick as the run that never stopped, tick for tick: the checkpoint restores the energised cable map.
#[test]
fn an_authority_checkpoint_restores_a_gas_works_to_the_same_charge_tick() {
    let mut h = super::authority_checkpoint::fixture("gas-works-ckpt", 0);
    // Fed through a cable run (S8a diff review, 2): the energised cable map is what the checkpoint carries and
    // an ordinary reopen rebuilds, so a restore that dropped it would leave this machine unpowered for a tick.
    cable_fed(&mut h.server.world, 0, 10);
    for _ in 0..4 {
        h.tick(1);
    }
    assert!(crate::power::is_block_powered(&h.server.world, AT), "fed through the cable");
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

// ── A cable-fed Gas Works across a reopen (S8a diff review, 2) ────────

/// A Gas Works at `AT` fed by a cable run from a latched Lever three blocks east, `planks` planks in the chest
/// above, and `padding` x `padding` unrelated (off) Levers two apart at x < 0, which sort before every device of
/// the rig in cell order. A reopen's power rebuild (`power::reseed_on_load`) queues each device and its six
/// neighbours in that order and drains `power::POWER_BUDGET` (1,024) cells a tick, after the machine phase, so
/// the padding decides how many ticks the cable stays dark after a reopen.
fn cable_fed(w: &mut World, padding: i32, planks: u8) {
    works_at(w, AT, block::GAS_WORKS, works::fresh(GAS_WORKS_KIND));
    for dx in 1..=2 {
        w.set_block(AT.0 + dx, AT.1, AT.2, block::CABLE);
    }
    let lever = (AT.0 + 3, AT.1, AT.2);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    dev.on = true;
    w.insert_power_device(lever, dev);
    w.mark_dirty(lever);
    w.notify_neighbours(lever);
    for i in 0..padding {
        for k in 0..padding {
            let c = (-2 - 2 * i, AT.1 + 4, 2 * k);
            w.set_block(c.0, c.1, c.2, block::LEVER);
            w.insert_power_device(c, PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North));
        }
    }
    let mut fuel = ChestData::new();
    fuel.slots[0] = Some(ItemStack::new_block(block::OAK_PLANKS, planks));
    w.set_block(AT.0, AT.1 + 1, AT.2, block::CHEST);
    w.insert_chest((AT.0, AT.1 + 1, AT.2), fuel);
}

/// Every burn tick the planks bought: 2,000 a charge, the timer, the burn left and the planks still in the chest.
fn bought(s: &GasState, charges: u32) -> u32 {
    charges * works::GAS_WORKS_PERIOD + s.1 + s.2 + 240 * s.0[0].as_ref().map_or(0, |st| u32::from(st.count))
}

/// After a reopen: the ticks until the cable feeds the Gas Works again, and the cells the rebuild queued.
fn rebuild(h: &mut TestHost) -> (u64, usize) {
    let queued = h.server.world.scheduler.pending_len();
    for t in 0..200u64 {
        if crate::power::is_block_powered(&h.server.world, AT) {
            return (t, queued);
        }
        h.tick(1);
    }
    panic!("the cable never came back");
}

/// The documented bound (T §15): a reopened, cable-fed machine is late by at most the ticks its power rebuild
/// takes, rounded up to a beat, and two beats more; never early. `rebuilt` must itself be within the queue's
/// drain, `ceil(queued / 1,024)` ticks and the tick the energising recompute runs in.
fn assert_within_bound(how: &str, unbroken: u64, reopened: u64, (rebuilt, queued): (u64, usize)) {
    let drain = queued.div_ceil(crate::power::POWER_BUDGET) as u64;
    assert!(rebuilt <= drain + 1, "{how}: the rebuild took {rebuilt} ticks for {queued} queued cells ({drain} to drain)");
    let bound = rebuilt.div_ceil(MACHINE_BEAT) * MACHINE_BEAT + 2 * MACHINE_BEAT;
    assert!(reopened >= unbroken, "{how}: never early ({reopened} against {unbroken})");
    assert!(reopened - unbroken <= bound, "{how}: {} ticks late, past the bound of {bound} (rebuild {rebuilt})", reopened - unbroken);
}

/// A cable-fed Gas Works behind 3,600 Levers that sort before it, saved three ways and reopened: an ordinary save
/// a few beats before its charge, an autosave on the tick before the charging tick, and a save while it rests.
/// The power rebuild keeps its cable dark for more than two beats after each reopen, so its charge is late by
/// more than the adjacent-Lever bound, but within the documented one (the rebuild's ticks, rounded up to a beat,
/// plus two beats). Each reopened copy charges exactly once a cycle, burns the same fuel, and never resets its
/// timer or its working window; the resting copy's second charge is bounded the same way.
#[test]
fn a_cable_fed_reopen_delays_a_charge_by_the_power_rebuild_and_never_loses_one() {
    let _root = WorldsRootGuard::new("gas-works-cable");
    let name = "cable";
    let build = || {
        let mut s = new_world(name);
        cable_fed(&mut s.world, 60, 20);
        s.simulates_block_machines = true;
        TestHost::adopt(s)
    };
    // The unbroken run's charge tick, from an identical world that is never saved.
    let mut probe = build();
    run_to_timer(&mut probe, GAS_WORKS_PERIOD_LESS_THREE_BEATS);
    let charge_at = until_charged(&mut probe);
    drop(probe);

    let mut a = build();
    run_to_timer(&mut a, GAS_WORKS_PERIOD_LESS_THREE_BEATS);
    // (1) An ordinary save a few beats before the charge.
    a.server.try_save().expect("saved before the charge");
    let saved = state(&a);
    let mut b = reopen(name);
    assert_eq!(state(&b), saved, "reopened as saved: the timer is not reset");
    assert!(!crate::power::is_block_powered(&b.server.world, AT), "the cable is dark at the reopen");
    let rebuilt_b = rebuild(&mut b);
    assert!(rebuilt_b.0 > 2 * MACHINE_BEAT, "the rebuild outlasts two beats ({} ticks), the case under test", rebuilt_b.0);

    // (2) The autosave on the tick before the charging tick, opened through its own opener.
    while a.server.tick_counter + 1 < charge_at {
        a.tick(1);
    }
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 80.0, 0.0), 1.0);
    save::autosave_world(name, &a.server.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&a.server.saved_clock())).expect("autosaved");
    let before_charge = state(&a);
    let mut c = {
        let mut back = GameServer::new(0, name.into(), 42);
        let (auto, _) = save::load_autosave(name, &mut back.world).expect("the autosave opens");
        back.restore_saved_clock(auto.clock());
        back.simulates_block_machines = true;
        TestHost::adopt(back)
    };
    assert_eq!((c.server.tick_counter, state(&c)), (charge_at - 1, before_charge), "the autosave as it stood");
    let rebuilt_c = rebuild(&mut c);

    let ta = until_charged(&mut a);
    assert_eq!(ta, charge_at, "the unbroken run charges where the probe did");
    let (tb, tc) = (until_charged(&mut b), until_charged(&mut c));
    assert_within_bound("the ordinary save", ta, tb, rebuilt_b);
    assert_within_bound("the autosave", ta, tc, rebuilt_c);

    // (3) A save while it rests, 600 ticks after the charge.
    while a.server.tick_counter < ta + 600 {
        a.tick(1);
    }
    a.server.try_save().expect("saved while resting");
    let resting = state(&a);
    let mut d = reopen(name);
    assert_eq!(state(&d), resting, "the resting copy reopens with its stamp, timer and burn");
    assert!(works::is_working(&record(&d.server.world, AT), d.server.tick_counter), "still working: the window is not reset");
    let rebuilt_d = rebuild(&mut d);

    // Every copy on to past the second charge: exactly two charges each, the fuel the same.
    let second = |h: &mut TestHost, first: u64| -> u64 {
        for _ in 0..16_000 {
            let s = record(&h.server.world, AT).last_output_tick.expect("charged once");
            assert!(works::is_working(&record(&h.server.world, AT), h.server.tick_counter), "the working window never lapses");
            if s != first {
                return s;
            }
            h.tick(1);
        }
        panic!("no second charge");
    };
    let a2 = second(&mut a, ta);
    assert_eq!(a2, ta + 12_000 + 1_996, "the unbroken run's second charge");
    let d2 = second(&mut d, ta);
    assert_within_bound("the resting save", a2, d2, rebuilt_d);
    let (b2, c2) = (second(&mut b, tb), second(&mut c, tc));
    assert_eq!((b2 - tb, c2 - tc), (13_996, 13_996), "a reopened copy's next cycle is the ordinary one");
    let end = [a2, b2, c2, d2].into_iter().max().unwrap() + 400;
    for h in [&mut a, &mut b, &mut c, &mut d] {
        while h.server.tick_counter < end {
            h.tick(1);
        }
    }
    for (how, h, s2) in [("unbroken", &a, a2), ("ordinary save", &b, b2), ("autosave", &c, c2), ("resting save", &d, d2)] {
        let st = state(h);
        assert_eq!(st.3, Some(s2), "{how}: two charges, never a third");
        assert_eq!(bought(&st, 2), 20 * 240, "{how}: twenty planks, burnt or left");
    }
}

/// Layout revision 16 makes footer 84 with 68 fields. Through each writer and its opener (the server's, the
/// folder writer, the native autosave, the record builder and the web save with the browser's reload) a Gas
/// Works's block, record (kind 3, timer and stamp) and device (tag 18, its burn) come back as saved. A genuine
/// footer-83 world, emitted by the footer-83 writer, loads whole and is written back at 84.
#[test]
fn footer_84_round_trips_every_writer_and_a_genuine_footer_83_loads() {
    // S9-2 has since taken the build to footer 86 (field 69, layout revision 17); footer 84's row stays.
    assert_eq!((WORLD_SAVE_FIELD_COUNT, SAVE_LAYOUT_REVISION, SAVE_FORMAT_VERSION), (70, 19, 89));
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
        assert_eq!(dev.data.fuel.as_ref().map(|f| f.fuel_ticks_remaining), Some(321), "{how}: the device row's burn");
    };

    // The record builder. Every writer is given the clock its real caller passes (the restore reads it).
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 80.0, 0.0), 1.0);
    let clock = s.saved_clock();
    let rec = save::build_world_save(&s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).expect("a record");
    saved_row(&rec, "the record builder");

    // The server's writer and opener.
    s.try_save().expect("the world saves");
    let bytes = world_dat(name);
    assert_eq!(split_save_footer(&bytes).1, Some(89), "written at footer 89");
    saved_row(&save::read_world_save(&bytes).expect("readable"), "the server's writer");
    check(&reopen(name).server.world, "the server's opener");

    // The folder writer and opener.
    save::save_world("folder", &s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).unwrap();
    let bytes = world_dat("folder");
    assert_eq!(split_save_footer(&bytes).1, Some(89));
    saved_row(&save::read_world_save(&bytes).expect("readable"), "the folder writer");
    let mut w = World::new();
    save::load_world("folder", &mut w).unwrap();
    assert_eq!(record(&w, AT), m, "the folder opener: the record");
    assert_eq!(burn_at(&w, AT), 321, "the folder opener: the burn");

    // The autosave: its own footer, and the block, device, burn, timer and stamp through its opener.
    save::autosave_world("auto", &s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).unwrap();
    let auto_bytes = std::fs::read(world_dir("auto").join("autosave").join("world.dat")).expect("autosave/world.dat");
    assert_eq!(split_save_footer(&auto_bytes).1, Some(89), "the autosave is written at footer 89");
    let mut w = World::new();
    let (auto, _) = save::load_autosave("auto", &mut w).unwrap();
    saved_row(&auto, "the autosave writer");
    check(&w, "the autosave opener");

    // The web save (the browser store's blob): the same record builder, packed as the web writer packs it, and
    // unpacked by the web's play path into a fresh world.
    let web = save::try_build_world_save(&s.world, std::slice::from_ref(&slot), 42, &[], &[], None, Some(&clock)).expect("the web record");
    saved_row(&web, "the web writer");
    let blob = crate::world_archive::pack_world(&save::WorldMeta::new("web"), &web, &s.world, &[]).expect("packed");
    let mut w = World::new();
    let (_, unpacked, _) = crate::world_archive::unpack_world_to_play(&blob, &mut w).expect("the browser reload");
    // The web play path applies the record to the unpacked chunks next (`game_loop`'s local-world load).
    save::apply_world_save_state(&mut w, &unpacked);
    saved_row(&unpacked, "the browser reload's record");
    check(&w, "the browser reload");

    // A genuine footer-83 world, emitted by the footer-83 writer (the build before S8a, 53c18fde): a Bloomery
    // (block 384) with its record (timer 12, stamp 29,000), its device (1,234 burn ticks) and its fuel chest
    // above (five coal), the clock at 30,000; no Gas Works.
    let name = "footer83";
    let dir = world_dir(name);
    std::fs::create_dir_all(dir.join("chunks")).expect("the world folder");
    std::fs::write(dir.join("world.dat"), FOOTER_83_WORLD).expect("world.dat");
    std::fs::write(dir.join("chunks").join("0_7_0.chunk"), FOOTER_83_CHUNK).expect("its chunk");
    assert_eq!(split_save_footer(FOOTER_83_WORLD).1, Some(83), "the fixture is footer 83");
    assert!(save::world_open_refusal(name).is_none(), "footer 83 is not refused");
    let bm = Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(29_000), timer: 12, grove: 0 };
    let opened = |h: &TestHost, how: &str| {
        let w = &h.server.world;
        assert_eq!(h.server.tick_counter, 30_000, "{how}: the clock");
        assert_eq!(w.get_block(BLOOM.0, BLOOM.1, BLOOM.2), block::BLOOMERY, "{how}: the block");
        assert_eq!(record(w, BLOOM), bm, "{how}: the record as saved");
        assert_eq!(w.power_device_at(BLOOM).map(|d| d.kind), Some(PowerDeviceKind::Bloomery), "{how}: the device");
        assert_eq!(burn_at(w, BLOOM), 1_234, "{how}: its burn");
        let coal = w.chest_at((BLOOM.0, BLOOM.1 + 1, BLOOM.2)).and_then(|c| c.slots[0].clone());
        assert_eq!(coal, Some(ItemStack::new_material(crate::item::MaterialId::Coal, 5)), "{how}: the fuel chest");
    };
    let h = reopen(name);
    opened(&h, "footer 83");
    h.server.try_save().expect("saves again");
    assert_eq!(split_save_footer(&world_dat(name)).1, Some(SAVE_FORMAT_VERSION), "and is written back at this build's footer");
    opened(&reopen(name), "written back at 84");
}
