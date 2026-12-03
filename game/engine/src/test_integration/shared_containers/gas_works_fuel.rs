//! Tier 3 S8a — the Gas Works's fuel chest for Mirror joiners, and its charge on the two server executions
//! (a dedicated server and a lending host), through the real container window ops of a real `HostedServer`
//! (this file's parent rig). The Strict halves are in `hosted_server/c3d_container_tests.rs`, the
//! authority's own rules in `test_integration/gas_works.rs`, the client's own executions (standalone and
//! `--solo-hosted`) in `test_game_harness/tests/places.rs`.
//!
//! Every rig: the Gas Works two blocks ahead of the joiners' feet, its Lever east of it, its fuel chest
//! above. It needs no feed and nothing below it.

use super::*;
use crate::item::Item;
use crate::meta::Facing;
use crate::places::state::Cell;
use crate::places::works::{self, GAS_WORKS_PERIOD};
use crate::power::{PowerDeviceData, PowerDeviceKind};
use crate::sim_clock::MACHINE_BEAT;
use crate::world::World;

fn cell(c: [i32; 3]) -> Cell {
    (c[0], c[1], c[2])
}

fn up(c: [i32; 3]) -> [i32; 3] {
    [c[0], c[1] + 1, c[2]]
}

fn gas_works_cell(rig: &Rig) -> [i32; 3] {
    [rig.at.x.floor() as i32, rig.at.y as i32, rig.at.z.floor() as i32 + 2]
}

fn planks(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_PLANKS, n)
}

fn plank() -> Item {
    Item::Block(block::OAK_PLANKS)
}

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

fn coal_item() -> Item {
    Item::Material(MaterialId::Coal)
}

/// A Gas Works at `g` in `w`, as a placement leaves it, its Lever east of it latched `on`, and a chest above
/// holding `fuel` from slot 0.
fn gas_works_in(w: &mut World, g: [i32; 3], fuel: &[ItemStack], on: bool) {
    w.set_block(g[0], g[1], g[2], block::GAS_WORKS);
    w.insert_power_device(cell(g), PowerDeviceData::new(PowerDeviceKind::GasWorks, Facing::North));
    works::follow_block(w, cell(g), block::AIR, block::GAS_WORKS);
    let lever = [g[0] + 1, g[1], g[2]];
    w.set_block(lever[0], lever[1], lever[2], block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    dev.on = on;
    w.insert_power_device(cell(lever), dev);
    let mut chest = ChestData::new();
    for (i, s) in fuel.iter().enumerate() {
        chest.slots[i] = Some(s.clone());
    }
    w.set_block(g[0], g[1] + 1, g[2], block::CHEST);
    w.insert_chest(cell(up(g)), chest);
}

fn lever(w: &mut World, g: [i32; 3], on: bool) {
    w.power_device_at_mut((g[0] + 1, g[1], g[2])).expect("the Lever").on = on;
}

fn units(w: &World, c: [i32; 3], item: &Item) -> u32 {
    w.chest_at(cell(c)).map_or(0, |ch| ch.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum())
}

fn burn(w: &World, g: [i32; 3]) -> u32 {
    let d = w.power_device_at(cell(g)).expect("the Gas Works's device");
    assert_eq!(d.kind, PowerDeviceKind::GasWorks);
    d.fuel.as_ref().map_or(0, |f| f.fuel_ticks_remaining)
}

fn timer(w: &World, g: [i32; 3]) -> u32 {
    w.places.machines[&cell(g)].timer
}

fn stamp(w: &World, g: [i32; 3]) -> Option<u64> {
    w.places.machines[&cell(g)].last_output_tick
}

/// The burn ticks every unit drawn has bought, within one cycle (at most one charge, so no rest yet): 2,000
/// for the charge, the timer and the burn time left of the unit burning.
fn bought(w: &World, g: [i32; 3]) -> u32 {
    stamp(w, g).map_or(0, |_| GAS_WORKS_PERIOD) + timer(w, g) + burn(w, g)
}

fn mirror_slot(rig: &Rig, n: usize, i: usize) -> Option<ItemStack> {
    match &rig.cs[n].mirror.as_ref().expect("a container is open").contents {
        container_window::ContainerData::Chest(c) => c.slots[i].clone(),
        _ => None,
    }
}

fn server_units(rig: &Rig, n: usize, item: &Item) -> u32 {
    let sp = &rig.hs.server.players[rig.cs[n].slot];
    window_units(&sp.inventory, &sp.cursor, &sp.craft_grid, &sp.armour, item)
}

fn both_executions(tag: &str) -> [(&'static str, Rig); 2] {
    [("dedicated", Rig::dedicated(&format!("gas-works-{tag}"), 1)), ("lent", Rig::lent(&format!("gas-works-{tag}")))]
}

fn hold_until_drawn(rig: &mut Rig, g: [i32; 3], item: &Item, from: u32) {
    for _ in 0..2 * MACHINE_BEAT {
        rig.tick_holding(Some(0));
        if units(rig.world_ref(), up(g), item) < from {
            return;
        }
    }
    panic!("no draw within two machine steps");
}

/// The two server executions each run the Gas Works once a step on their own order: a lending host with two
/// joiners (one owner, the server side of the window, never two machine phases in a tick) and a dedicated
/// server. Nine planks: the charge exactly 1,996 ticks after the first draw, once, with 160 burn ticks left;
/// then it rests (nothing burns for the rest of the window). Joiner 0 watching the fuel chest is pushed each
/// draw. The standalone and `--solo-hosted` executions are the GPU companion in
/// `test_game_harness/tests/places.rs`.
#[test]
fn standalone_lent_and_dedicated_each_charge_once_per_cycle_on_their_own_order() {
    use crate::sim_lend::{SimSide, SimSystem};
    let lent = {
        let (mut hs, mut host) = start_lent("gas-works-cycle");
        let a = join_guest_lent(&mut hs, &mut host, "Keeper0");
        let b = join_guest_lent(&mut hs, &mut host, "Keeper1");
        Rig::stand(hs, Some(host), vec![a, b])
    };
    for (why, mut rig) in [("lent", lent), ("dedicated", Rig::dedicated("gas-works-cycle-ded", 1))] {
        let g = gas_works_cell(&rig);
        gas_works_in(rig.world(), g, &[planks(9)], false);
        rig.open(0, up(g));
        assert_eq!(mirror_slot(&rig, 0, 0), Some(planks(9)), "{why}: the joiner sees the nine planks");
        assert_eq!(SimSystem::Machines.lent_owner(), SimSide::Server);
        let phases = |rig: &Rig| rig.host.as_ref().map(|h| h.world.sim_tally.get(SimSystem::Machines));
        let pushed = rig.cs[0].slot_sets.len();
        lever(rig.world(), g, true);
        let mut first = None;
        for _ in 0..2 * MACHINE_BEAT {
            rig.tick();
            if units(rig.world_ref(), up(g), &plank()) < 9 {
                first = Some(rig.hs.server.tick_counter);
                break;
            }
        }
        let t1 = first.unwrap_or_else(|| panic!("{why}: the first draw within two steps"));
        assert_eq!((burn(rig.world_ref(), g), timer(rig.world_ref(), g)), (236, 4), "{why}: one step, four burn ticks");
        let from = phases(&rig);
        let mut charged = None;
        for _ in 0..2_100 {
            let before = phases(&rig);
            rig.tick();
            if let (Some(a), Some(b)) = (before, phases(&rig)) {
                assert!(b - a <= 1, "{why}: never two machine phases in one tick");
            }
            if stamp(rig.world_ref(), g).is_some() {
                charged = Some(rig.hs.server.tick_counter);
                break;
            }
        }
        let charged = charged.unwrap_or_else(|| panic!("{why}: a charge"));
        assert_eq!(charged, t1 + 1_996, "{why}: 1,996 ticks after the first draw: one phase a step");
        if let (Some(a), Some(b)) = (from, phases(&rig)) {
            assert_eq!(b - a, 499, "{why}: 499 machine phases from the step after the first draw to the charge");
        }
        assert_eq!(stamp(rig.world_ref(), g), Some(charged), "{why}: the charge tick stamped");
        assert_eq!((units(rig.world_ref(), up(g), &plank()), timer(rig.world_ref(), g), burn(rig.world_ref(), g)), (0, 0, 160), "{why}: nine planks, 160 left");
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the joiner saw every plank go");
        let fuel_pushes = &rig.cs[0].slot_sets[pushed..];
        assert_eq!(fuel_pushes.len(), 9, "{why}: one push for each of the nine draws");
        // Resting: nothing burns for a while after the charge.
        for _ in 0..400 {
            rig.tick();
        }
        assert_eq!((stamp(rig.world_ref(), g), timer(rig.world_ref(), g), burn(rig.world_ref(), g)), (Some(charged), 0, 160), "{why}: resting");
        rig.assert_lockstep(0, &format!("{why}: after the charge"));
        // The second cycle (S8a diff review, 3): nine more planks while it rests; it resumes on the step at age
        // 12,000 and charges again at age 13,996, once, on this execution's own order.
        rig.world().chest_at_mut(cell(up(g))).expect("the fuel chest").slots[0] = Some(planks(9));
        let (from, from_tick) = (phases(&rig), rig.hs.server.tick_counter);
        let mut again = None;
        for _ in 0..14_100 {
            rig.tick();
            if stamp(rig.world_ref(), g) != Some(charged) {
                again = stamp(rig.world_ref(), g);
                break;
            }
        }
        let again = again.unwrap_or_else(|| panic!("{why}: a second charge"));
        assert_eq!(again, charged + 12_000 + 1_996, "{why}: the second charge at age 13,996");
        assert_eq!(rig.hs.server.tick_counter, again, "{why}: stamped on the tick it charged");
        if let (Some(a), Some(b)) = (from, phases(&rig)) {
            assert_eq!(b - a, (again - from_tick) / MACHINE_BEAT, "{why}: one machine phase a step through the rest");
        }
        let left = burn(rig.world_ref(), g) + 240 * units(rig.world_ref(), up(g), &plank());
        assert_eq!((timer(rig.world_ref(), g), left), (0, 160 + 9 * 240 - 2_000), "{why}: the second 2,000 burn ticks");
        rig.assert_lockstep(0, &format!("{why}: after the second charge"));
    }
}

/// The tick of the first draw after the Lever is thrown, counted on a fresh rig of the kind `make` builds (fresh
/// rigs of one kind run alike), with one coal in the chest and nothing burning.
fn ticks_to_first_draw(make: impl Fn() -> Rig) -> usize {
    let mut rig = make();
    let g = gas_works_cell(&rig);
    gas_works_in(rig.world(), g, &[coal(1)], false);
    rig.open(0, up(g));
    lever(rig.world(), g, true);
    for n in 1..=2 * MACHINE_BEAT as usize {
        rig.tick();
        if units(rig.world_ref(), up(g), &coal_item()) == 0 {
            return n;
        }
    }
    panic!("no draw within two machine steps");
}

/// Same-beat order (S8a diff review, 3), the Mirror half; the Strict half on a real client is in
/// `hosted_server/c3d_bloomery_client_tests.rs`. The chest holds the last coal and nothing burns; the joiner's
/// take of it is sent so it lands in the very tick whose machine step draws it. A dedicated server runs inbound
/// clicks before the machine: the take wins, the coal is in the joiner's bag on both copies and nothing burns. A
/// lending host runs the early machine phase before the inbound pass: the draw wins, the coal is in the burn
/// bank, and the take is corrected to nothing. One coal either way, never two and never none.
#[test]
fn a_take_of_the_last_coal_on_the_draw_beat_follows_each_executions_order() {
    let kinds: [(&str, fn() -> Rig, fn() -> Rig); 2] = [
        ("dedicated", || Rig::dedicated("gas-works-last-probe", 1), || Rig::dedicated("gas-works-last", 1)),
        ("lent", || Rig::lent("gas-works-last-probe"), || Rig::lent("gas-works-last")),
    ];
    for (why, probe, make) in kinds {
        let n = ticks_to_first_draw(probe);
        let mut rig = make();
        let g = gas_works_cell(&rig);
        gas_works_in(rig.world(), g, &[coal(1)], false);
        rig.open(0, up(g));
        lever(rig.world(), g, true);
        for _ in 1..n {
            rig.tick();
        }
        assert_eq!((units(rig.world_ref(), up(g), &coal_item()), bought(rig.world_ref(), g)), (1, 0), "{why}: the draw is the next tick's");
        assert_eq!(mirror_slot(&rig, 0, 0), Some(coal(1)), "{why}: the joiner sees the last coal");
        let eye = rig.eye(0);
        assert_eq!(rig.cs[0].click(ContainerClick::Withdraw { slot: 0, all: true }, eye), ClickResult::Done);
        rig.cs[0].flush();
        rig.tick();
        rig.tick();
        rig.report(0);
        let w = rig.world_ref();
        assert_eq!(units(w, up(g), &coal_item()), 0, "{why}: the chest is empty");
        let (bag, copy) = (rig.cs[0].count(&coal_item()), server_units(&rig, 0, &coal_item()));
        if why == "dedicated" {
            assert_eq!((bag, copy, bought(w, g)), (1, 1, 0), "{why}: the take was first; nothing burns");
        } else {
            assert_eq!((bag, copy, bought(w, g)), (0, 0, 4_800), "{why}: the draw was first; the coal is in the burn bank");
        }
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the joiner's view of the chest");
        assert_eq!(rig.world_total(&coal_item(), up(g)), (bag, bag), "{why}: the client and the server agree");
    }
}

/// The Mirror half (the Strict half is in `hosted_server/c3d_container_tests.rs`): a joiner deposits nine
/// planks it holds through the container window as built; client bag, server copy and chest agree, nothing is
/// believed, and the Gas Works burns the nine into one charge. Dedicated and lent.
#[test]
fn a_joiner_fuels_the_chest_mirror_and_strict_and_the_charge_follows() {
    for (why, mut rig) in both_executions("fuel") {
        let g = gas_works_cell(&rig);
        gas_works_in(rig.world(), g, &[], false);
        rig.give(0, 3, plank(), 9);
        rig.open(0, up(g));
        rig.step(0, "the deposit", ContainerClick::Deposit { slot: 3, all: true });
        assert_eq!((rig.cs[0].count(&plank()), server_units(&rig, 0, &plank())), (0, 0), "{why}: the bag gave all nine, on both copies");
        assert_eq!(units(rig.world_ref(), up(g), &plank()), 9, "{why}: the chest holds them");
        assert_eq!(mirror_slot(&rig, 0, 0), Some(planks(9)), "{why}: and so does the mirror");
        assert_eq!(rig.tally(0).container_believed, 0, "{why}: nothing believed");
        lever(rig.world(), g, true);
        for _ in 0..2_010 {
            rig.tick();
        }
        let w = rig.world_ref();
        assert!(stamp(w, g).is_some(), "{why}: charged");
        assert_eq!((units(w, up(g), &plank()), timer(w, g), burn(w, g)), (0, 0, 160), "{why}: burnt into one charge");
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the joiner saw the chest empty");
        rig.assert_lockstep(0, &format!("{why}: after the charge"));
    }
}

/// Conservation (the Mirror half; the Strict half is in `hosted_server/c3d_container_tests.rs`): a deposit
/// made onto the coal being drawn, and a take of it, each on a view the machine has already changed, are
/// rerun against the live chest and the prediction corrected; then a deposit between two draws and a later
/// take of what is left. After each, the units committed equal the units burnt plus the units left plus the
/// units taken back, and client and server agree. Dedicated and lent.
#[test]
fn a_contested_fuel_slot_conserves_every_unit_mirror_and_strict() {
    for (why, mut rig) in both_executions("stale-deposit") {
        let g = gas_works_cell(&rig);
        gas_works_in(rig.world(), g, &[coal(4)], false);
        rig.give(0, 2, coal_item(), 3);
        rig.open(0, up(g));
        lever(rig.world(), g, true);
        hold_until_drawn(&mut rig, g, &coal_item(), 4);
        assert_eq!(mirror_slot(&rig, 0, 0), Some(coal(4)), "{why}: the joiner has not heard of the draw");
        let eye = rig.eye(0);
        assert_eq!(rig.cs[0].click(ContainerClick::Deposit { slot: 2, all: true }, eye), ClickResult::Done);
        rig.cs[0].flush();
        rig.tick();
        rig.tick();
        rig.report(0);
        let w = rig.world_ref();
        assert_eq!((units(w, up(g), &coal_item()), bought(w, g)), (6, 4_800), "{why}: three left and three in; one coal burning");
        assert_eq!((rig.cs[0].count(&coal_item()), server_units(&rig, 0, &coal_item())), (0, 0), "{why}: the bag gave its three, on both copies");
        assert_eq!(mirror_slot(&rig, 0, 0), Some(coal(6)), "{why}: the mirror corrected to the live chest");
        assert_eq!(rig.world_total(&coal_item(), up(g)), (6, 6));
    }
    for (why, mut rig) in both_executions("stale-take") {
        let g = gas_works_cell(&rig);
        gas_works_in(rig.world(), g, &[coal(4)], false);
        rig.open(0, up(g));
        lever(rig.world(), g, true);
        hold_until_drawn(&mut rig, g, &coal_item(), 4);
        let eye = rig.eye(0);
        assert_eq!(rig.cs[0].click(ContainerClick::Withdraw { slot: 0, all: true }, eye), ClickResult::Done);
        assert_eq!(rig.cs[0].count(&coal_item()), 4, "{why}: predicted: all four taken");
        rig.cs[0].flush();
        rig.tick();
        rig.tick();
        rig.report(0);
        let w = rig.world_ref();
        assert_eq!((units(w, up(g), &coal_item()), bought(w, g)), (0, 4_800), "{why}: the chest gave its three; one coal burning");
        assert_eq!((rig.cs[0].count(&coal_item()), server_units(&rig, 0, &coal_item())), (3, 3), "{why}: corrected to the three the chest held");
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the mirror shows the empty slot");
        assert_eq!(rig.world_total(&coal_item(), up(g)), (3, 3));
    }
    for (why, mut rig) in both_executions("conserve") {
        let g = gas_works_cell(&rig);
        gas_works_in(rig.world(), g, &[], true);
        rig.give(0, 3, plank(), 20);
        rig.give(0, 4, plank(), 10);
        rig.open(0, up(g));
        let check = |rig: &Rig, committed: u32, taken: u32, what: &str| {
            let w = rig.world_ref();
            let (spent, left) = (bought(w, g), units(w, up(g), &plank()));
            assert_eq!(spent % 240, 0, "{why}, {what}: whole planks drawn ({spent} burn ticks)");
            assert_eq!(committed, spent / 240 + left + taken, "{why}, {what}: committed = burnt + left + taken back");
        };
        rig.step(0, "twenty in", ContainerClick::Deposit { slot: 3, all: true });
        check(&rig, 20, 0, "the first deposit");
        for _ in 0..61 * MACHINE_BEAT {
            rig.tick();
        }
        let drawn = units(rig.world_ref(), up(g), &plank());
        assert!(drawn < 20 && drawn > 10, "{why}: drawing from the stack ({drawn} left)");
        rig.step(0, "ten more", ContainerClick::Deposit { slot: 4, all: true });
        check(&rig, 30, 0, "the second deposit");
        for _ in 0..200 {
            rig.tick();
            check(&rig, 30, 0, "burning");
        }
        let left = units(rig.world_ref(), up(g), &plank());
        assert!(left > 0, "{why}: some left to take back");
        rig.step(0, "the rest out", ContainerClick::Withdraw { slot: 0, all: true });
        let taken = rig.cs[0].count(&plank());
        assert_eq!((taken, server_units(&rig, 0, &plank())), (left, left), "{why}: taken back on both copies");
        check(&rig, 30, taken, "taken back");
        for _ in 0..70 * MACHINE_BEAT {
            rig.tick();
        }
        check(&rig, 30, taken, "burnt out");
        assert_eq!(burn(rig.world_ref(), g), 0, "{why}: the last unit burnt out");
        assert_eq!(rig.world_total(&plank(), up(g)), (taken, taken), "{why}: the client and the server agree");
    }
}
