//! Tier 3 S5 step E2 — the Bloomery's fuel chest for joiners (the S5 plan's decision 2 and its "Three
//! executions" and "Joiners and the fuel chest" groups): Mirror joiners through the real container window
//! ops of a real `HostedServer` (this file's parent rig: the client half is the game's own prediction and
//! mirror), on a dedicated server, on a lending host and on a `--no-lend` host. The Strict halves are in
//! `hosted_server/c3d_container_tests.rs`, the restore in `bloomery.rs`, the client's own executions in
//! `test_game_harness/tests/places.rs`.
//!
//! Every rig: the Bloomery two blocks ahead of the joiners' feet, its Lever east of it, an unpowered Stone
//! Mill four blocks east to feed it, its fuel chest above and an opened empty chest below for the ingots.

use super::*;
use crate::item::Item;
use crate::meta::Facing;
use crate::places::state::Cell;
use crate::places::works;
use crate::power::{PowerDeviceData, PowerDeviceKind};
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::{TestConfig, TestHost};
use crate::world::World;

fn cell(c: [i32; 3]) -> Cell {
    (c[0], c[1], c[2])
}

fn up(c: [i32; 3]) -> [i32; 3] {
    [c[0], c[1] + 1, c[2]]
}

fn down(c: [i32; 3]) -> [i32; 3] {
    [c[0], c[1] - 1, c[2]]
}

/// The Bloomery's cell: two blocks ahead of the joiners' feet.
fn bloomery_cell(rig: &Rig) -> [i32; 3] {
    [rig.at.x.floor() as i32, rig.at.y as i32, rig.at.z.floor() as i32 + 2]
}

fn leaves(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_LEAVES, n)
}

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

fn leaf() -> Item {
    Item::Block(block::OAK_LEAVES)
}

fn coal_item() -> Item {
    Item::Material(MaterialId::Coal)
}

fn iron() -> Item {
    Item::Material(MaterialId::IronIngot)
}

/// A Works block `id` at `c`, as a placement leaves it: the block, its power device and its record.
fn works_block(w: &mut World, c: [i32; 3], id: block::BlockId) {
    w.set_block(c[0], c[1], c[2], id);
    let kind = crate::power::device_kind_for_block(id).expect("a Works device");
    w.insert_power_device(cell(c), PowerDeviceData::new(kind, Facing::North));
    works::follow_block(w, cell(c), block::AIR, id);
}

/// A Bloomery at `b` in `w`: its Lever east of it (latched `on`), with `mill` an unpowered Stone Mill four
/// blocks east, a chest above holding `fuel` from slot 0, and an opened empty chest below.
fn bloomery_in(w: &mut World, b: [i32; 3], fuel: &[ItemStack], on: bool, mill: bool) {
    works_block(w, b, block::BLOOMERY);
    let lever = [b[0] + 1, b[1], b[2]];
    w.set_block(lever[0], lever[1], lever[2], block::LEVER);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    dev.on = on;
    w.insert_power_device(cell(lever), dev);
    if mill {
        works_block(w, [b[0] + 4, b[1], b[2]], block::STONE_MILL);
    }
    let mut chest = ChestData::new();
    for (i, s) in fuel.iter().enumerate() {
        chest.slots[i] = Some(s.clone());
    }
    w.set_block(b[0], b[1] + 1, b[2], block::CHEST);
    w.insert_chest(cell(up(b)), chest);
    w.set_block(b[0], b[1] - 1, b[2], block::CHEST);
    w.insert_chest(cell(down(b)), ChestData::new());
}

/// Throw the Bloomery's Lever to `on`.
fn lever(w: &mut World, b: [i32; 3], on: bool) {
    w.power_device_at_mut((b[0] + 1, b[1], b[2])).expect("the Lever").on = on;
}

/// Units of `item` in the chest at `c`.
fn units(w: &World, c: [i32; 3], item: &Item) -> u32 {
    w.chest_at(cell(c)).map_or(0, |ch| ch.slots.iter().flatten().filter(|s| &s.item == item).map(|s| u32::from(s.count)).sum())
}

fn burn(w: &World, b: [i32; 3]) -> u32 {
    let d = w.power_device_at(cell(b)).expect("the Bloomery's device");
    assert_eq!(d.kind, PowerDeviceKind::Bloomery);
    d.fuel.as_ref().map_or(0, |f| f.fuel_ticks_remaining)
}

fn timer(w: &World, b: [i32; 3]) -> u32 {
    w.places.machines[&cell(b)].timer
}

fn stamp(w: &World, b: [i32; 3]) -> Option<u64> {
    w.places.machines[&cell(b)].last_output_tick
}

/// The burn ticks every unit drawn so far has bought: 400 an ingot put out, the timer, and the burn time
/// left of the unit burning. A unit drawn is in one of the three, so this is units drawn times its value.
fn bought(w: &World, b: [i32; 3]) -> u32 {
    400 * units(w, down(b), &iron()) + timer(w, b) + burn(w, b)
}

/// The fuel chest's slot `i` as joiner `n`'s mirror shows it.
fn mirror_slot(rig: &Rig, n: usize, i: usize) -> Option<ItemStack> {
    match &rig.cs[n].mirror.as_ref().expect("a container is open").contents {
        container_window::ContainerData::Chest(c) => c.slots[i].clone(),
        _ => None,
    }
}

/// Units of `item` in the server's copy of joiner `n`'s window.
fn server_units(rig: &Rig, n: usize, item: &Item) -> u32 {
    let sp = &rig.hs.server.players[rig.cs[n].slot];
    window_units(&sp.inventory, &sp.cursor, &sp.craft_grid, &sp.armour, item)
}

/// A lending host with two joiners.
fn lent_two(tag: &str) -> Rig {
    let (mut hs, mut host) = start_lent(&format!("bloomery-{tag}"));
    let a = join_guest_lent(&mut hs, &mut host, "Keeper0");
    let b = join_guest_lent(&mut hs, &mut host, "Keeper1");
    Rig::stand(hs, Some(host), vec![a, b])
}

/// A dedicated server with one joiner, and a lending host with one.
fn both_executions(tag: &str) -> [(&'static str, Rig); 2] {
    [("dedicated", Rig::dedicated(&format!("bloomery-{tag}"), 1)), ("lent", Rig::lent(&format!("bloomery-{tag}")))]
}

/// Tick with joiner 0 hearing nothing until the Bloomery draws a unit from its fuel chest (whose `item`
/// count stands at `from`), within two machine steps.
fn hold_until_drawn(rig: &mut Rig, b: [i32; 3], item: &Item, from: u32) {
    for _ in 0..2 * MACHINE_BEAT {
        rig.tick_holding(Some(0));
        if units(rig.world_ref(), up(b), item) < from {
            return;
        }
    }
    panic!("no draw within two machine steps");
}

// ── Three executions: the lent one ─────────────────────────────────────────────

/// The lending host's machine phase runs the Bloomery once a step on the host's world (one owner, the
/// server side of the lend window; one phase a step, never two: a doubled phase would burn eight ticks a
/// step and put the ingot out at 196, not 396, ticks after the first draw). A seat has one open container,
/// so one joiner opens the fuel chest and the other the iron chest before the cycle: each is pushed its
/// slot's changes, read here from that client's own mirror, never from the host world.
#[test]
fn a_lent_hosts_bloomery_cycle_runs_once_a_step_and_two_joiners_each_watching_a_chest_see_it() {
    use crate::sim_lend::{SimSide, SimSystem};
    let mut rig = lent_two("lent-cycle");
    let b = bloomery_cell(&rig);
    bloomery_in(rig.world(), b, &[leaves(20)], false, true);
    rig.open(0, up(b));
    rig.open(1, down(b));
    assert!(rig.cs[0].mirror.is_some() && rig.cs[1].mirror.is_some(), "each joiner has its chest open");
    assert_eq!(mirror_slot(&rig, 0, 0), Some(leaves(20)), "joiner 0 sees the twenty leaves");
    assert_eq!(mirror_slot(&rig, 1, 0), None, "joiner 1 sees the empty iron chest");
    assert_eq!(SimSystem::Machines.lent_owner(), SimSide::Server, "one owner: the server side of the window");
    let pushed = [rig.cs[0].slot_sets.len(), rig.cs[1].slot_sets.len()];
    let phases = |rig: &Rig| rig.host.as_ref().expect("a lending host").world.sim_tally.get(SimSystem::Machines);
    lever(rig.world(), b, true);

    // The first draw: one step, one leaf, four burn ticks.
    let mut first = None;
    for _ in 0..2 * MACHINE_BEAT {
        rig.tick();
        if units(rig.world_ref(), up(b), &leaf()) < 20 {
            first = Some(rig.hs.server.tick_counter);
            break;
        }
    }
    let t1 = first.expect("the first draw within two steps");
    assert_eq!((units(rig.world_ref(), up(b), &leaf()), burn(rig.world_ref(), b), timer(rig.world_ref(), b)), (19, 16, 4));
    assert_eq!(mirror_slot(&rig, 0, 0), Some(leaves(19)), "joiner 0's mirror follows the draw");

    // On to the output, one phase a step.
    let from = phases(&rig);
    let mut out = None;
    for _ in 0..400 {
        let before = phases(&rig);
        rig.tick();
        assert!(phases(&rig) - before <= 1, "never two machine phases in one tick");
        if units(rig.world_ref(), down(b), &iron()) > 0 {
            out = Some(rig.hs.server.tick_counter);
            break;
        }
    }
    let out = out.expect("an ingot");
    assert_eq!(out, t1 + 396, "the first ingot 396 ticks after the first draw: one phase a step");
    assert_eq!(phases(&rig) - from, 99, "99 machine phases from the step after the first draw to the output");
    assert_eq!(stamp(rig.world_ref(), b), Some(out), "the output tick stamped");
    assert_eq!((units(rig.world_ref(), down(b), &iron()), units(rig.world_ref(), up(b), &leaf())), (1, 0));

    // What each client was pushed, read from its own mirror.
    assert_eq!(mirror_slot(&rig, 0, 0), None, "joiner 0 saw every leaf go");
    assert_eq!(mirror_slot(&rig, 1, 0), Some(ItemStack::new_material(MaterialId::IronIngot, 1)), "joiner 1 saw the ingot come");
    let fuel_pushes = &rig.cs[0].slot_sets[pushed[0]..];
    assert_eq!(fuel_pushes.len(), 20, "one push for each of the twenty draws");
    assert!(fuel_pushes.iter().all(|s| s.reason == slot_set_reason::CHANGED && s.sets.iter().all(|(at, _)| *at == WireWindowSlot::Container(0))));
    let iron_pushes = &rig.cs[1].slot_sets[pushed[1]..];
    assert_eq!(iron_pushes.len(), 1, "one push for the ingot");
    assert_eq!(iron_pushes[0].reason, slot_set_reason::CHANGED);
    assert!(iron_pushes[0].sets.iter().all(|(at, _)| *at == WireWindowSlot::Container(0)));
    rig.assert_lockstep(0, "the fuel chest's joiner");
    rig.assert_lockstep(1, "the iron chest's joiner");
}

// ── Joiners and the fuel chest (Mirror) ────────────────────────────────────────

/// The Mirror half (the Strict half is in `hosted_server/c3d_container_tests.rs`): a joiner deposits twenty
/// leaves it holds through the container window as built; client bag, server copy and chest agree, the
/// deposit is covered by the server's copy so the believed bucket is untouched, and the Bloomery burns the
/// twenty into one ingot. Dedicated and lent.
#[test]
fn a_joiner_fills_the_fuel_chest_in_mirror_and_in_strict_and_the_bloomery_burns_it() {
    for (why, mut rig) in both_executions("fill") {
        let b = bloomery_cell(&rig);
        bloomery_in(rig.world(), b, &[], false, true);
        rig.give(0, 3, leaf(), 20);
        rig.open(0, up(b));
        let bucket = format!("{:?}", rig.sp(0).container_sent.believed);
        rig.step(0, "the deposit", ContainerClick::Deposit { slot: 3, all: true });
        assert_eq!((rig.cs[0].count(&leaf()), server_units(&rig, 0, &leaf())), (0, 0), "{why}: the bag gave all twenty, on both copies");
        assert_eq!(units(rig.world_ref(), up(b), &leaf()), 20, "{why}: the chest holds them");
        assert_eq!(mirror_slot(&rig, 0, 0), Some(leaves(20)), "{why}: and so does the mirror");
        assert_eq!(rig.tally(0).container_believed, 0, "{why}: nothing believed");
        assert_eq!(format!("{:?}", rig.sp(0).container_sent.believed), bucket, "{why}: the believed bucket untouched");
        let now = rig.hs.server.tick_counter;
        assert!(rig.sp(0).container_sent.believed.can_take(crate::window_ops::BELIEVED_BUCKET_UNITS, now), "{why}: and full");

        lever(rig.world(), b, true);
        for _ in 0..420 {
            rig.tick();
        }
        let w = rig.world_ref();
        assert_eq!((units(w, down(b), &iron()), units(w, up(b), &leaf()), burn(w, b), timer(w, b)), (1, 0, 0, 0), "{why}: burnt into one ingot");
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the joiner saw the chest empty");
        rig.assert_lockstep(0, &format!("{why}: after the burn"));
    }
}

/// The Mirror half: a deposit the server refuses never reaches the chest, so the Bloomery has nothing to
/// burn. The joiner has spent its believed bucket on a chest of fish it caught (held by its client only),
/// then deposits leaves its server copy does not hold: refused past the bound and corrected; the fuel chest
/// stays empty and, powered and fed, the burn time and timer stay 0. Dedicated and lent.
#[test]
fn a_refused_deposit_changes_neither_the_chest_nor_the_burn_time() {
    for (why, mut rig) in both_executions("refused") {
        let b = bloomery_cell(&rig);
        bloomery_in(rig.world(), b, &[], true, true);
        let scratch = rig.place(-2, 2, block::CHEST);
        rig.world().insert_chest(cell(scratch), ChestData::new());
        let eye = rig.eye(0);
        rig.cs[0].inv.set_slot(0, Some(fish(64)));
        rig.open(0, scratch);
        rig.cs[0].click(ContainerClick::Deposit { slot: 0, all: true }, eye);
        rig.cs[0].flush();
        rig.tick();
        assert_eq!(rig.tally(0).container_believed, 64, "{why}: the bucket is spent on the fish");
        rig.cs[0].close();
        rig.cs[0].flush();
        rig.tick();

        rig.cs[0].inv.set_slot(1, Some(leaves(64)));
        rig.open(0, up(b));
        rig.cs[0].click(ContainerClick::Deposit { slot: 1, all: true }, eye);
        assert_eq!(rig.cs[0].count(&leaf()), 0, "{why}: predicted: the leaves went in");
        rig.cs[0].flush();
        rig.tick();
        rig.tick();
        let t = rig.tally(0);
        assert_eq!((t.container_believed, t.container_refused), (64, 1), "{why}: refused past the bound");
        assert_eq!(rig.cs[0].count(&leaf()), 64, "{why}: corrected: the leaves came back");
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the mirror shows the real, empty chest");
        for _ in 0..10 * MACHINE_BEAT {
            rig.tick();
        }
        let w = rig.world_ref();
        assert_eq!((units(w, up(b), &leaf()), burn(w, b), timer(w, b), stamp(w, b)), (0, 0, 0, None), "{why}: no fuel, no burn, no timer");
    }
}

/// Conservation (decision 2): the Bloomery burns only what is in its chest. A joiner deposits thirty leaves,
/// deposits ten more between two draws of the same stack, and later takes back what is left; after each case
/// the units committed to the chest equal the units burnt (from the ingots, the timer and the burn time left)
/// plus the units left plus the units taken back. Dedicated and lent.
#[test]
fn the_bloomery_draws_only_what_is_in_the_chest() {
    for (why, mut rig) in both_executions("conserve") {
        let b = bloomery_cell(&rig);
        bloomery_in(rig.world(), b, &[], true, true);
        rig.give(0, 3, leaf(), 30);
        rig.give(0, 4, leaf(), 10);
        rig.open(0, up(b));
        let check = |rig: &Rig, committed: u32, taken: u32, what: &str| {
            let w = rig.world_ref();
            let (spent, left) = (bought(w, b), units(w, up(b), &leaf()));
            assert_eq!(spent % 20, 0, "{why}, {what}: whole leaves drawn ({spent} burn ticks)");
            assert_eq!(committed, spent / 20 + left + taken, "{why}, {what}: committed = burnt + left + taken back");
        };

        rig.step(0, "thirty in", ContainerClick::Deposit { slot: 3, all: true });
        check(&rig, 30, 0, "the first deposit");
        // Land the second deposit between two draws of the same stack.
        for _ in 0..2 * MACHINE_BEAT {
            rig.tick();
        }
        let drawn = units(rig.world_ref(), up(b), &leaf());
        assert!(drawn < 30 && drawn > 20, "{why}: drawing from the stack ({drawn} left)");
        rig.step(0, "ten more", ContainerClick::Deposit { slot: 4, all: true });
        check(&rig, 40, 0, "the second deposit");
        for _ in 0..30 * MACHINE_BEAT {
            rig.tick();
            check(&rig, 40, 0, "burning");
        }
        let left = units(rig.world_ref(), up(b), &leaf());
        assert!(left > 0, "{why}: some left to take back");
        rig.step(0, "the rest out", ContainerClick::Withdraw { slot: 0, all: true });
        let taken = rig.cs[0].count(&leaf());
        assert_eq!((taken, server_units(&rig, 0, &leaf())), (left, left), "{why}: taken back on both copies");
        check(&rig, 40, taken, "taken back");
        for _ in 0..10 * MACHINE_BEAT {
            rig.tick();
        }
        check(&rig, 40, taken, "burnt out");
        assert_eq!(burn(rig.world_ref(), b), 0, "{why}: the last unit burnt out");
        assert_eq!(rig.world_total(&leaf(), up(b)), (taken, taken), "{why}: the client and the server agree on what is left");
    }
}

/// Decision 2 (the Mirror rule as built): a click made on a view the machine has already changed is rerun
/// against the live chest and the prediction corrected. A deposit onto the stack being drawn from (coal, so
/// exactly one unit is drawn) and, in a second chest, a take of it; bag, chest and burn time are asserted
/// once settled. Dedicated and lent.
#[test]
fn a_mirror_click_made_before_the_machines_slot_update_arrives_settles_exactly() {
    for (why, mut rig) in both_executions("stale-deposit") {
        let b = bloomery_cell(&rig);
        bloomery_in(rig.world(), b, &[coal(4)], false, true);
        rig.give(0, 2, coal_item(), 3);
        rig.open(0, up(b));
        lever(rig.world(), b, true);
        hold_until_drawn(&mut rig, b, &coal_item(), 4);
        assert_eq!(mirror_slot(&rig, 0, 0), Some(coal(4)), "{why}: the joiner has not heard of the draw");
        let eye = rig.eye(0);
        assert_eq!(rig.cs[0].click(ContainerClick::Deposit { slot: 2, all: true }, eye), ClickResult::Done);
        assert_eq!(mirror_slot(&rig, 0, 0), Some(coal(7)), "{why}: predicted on four");
        rig.cs[0].flush();
        rig.tick();
        rig.tick();
        rig.report(0);
        let w = rig.world_ref();
        assert_eq!((units(w, up(b), &coal_item()), bought(w, b)), (6, 4800), "{why}: three left and three in; one coal burning");
        assert_eq!((rig.cs[0].count(&coal_item()), server_units(&rig, 0, &coal_item())), (0, 0), "{why}: the bag gave its three, on both copies");
        assert_eq!(mirror_slot(&rig, 0, 0), Some(coal(6)), "{why}: the mirror corrected to the live chest");
        assert_eq!(rig.world_total(&coal_item(), up(b)), (6, 6));
    }
    for (why, mut rig) in both_executions("stale-take") {
        let b = bloomery_cell(&rig);
        bloomery_in(rig.world(), b, &[coal(4)], false, true);
        rig.open(0, up(b));
        lever(rig.world(), b, true);
        hold_until_drawn(&mut rig, b, &coal_item(), 4);
        let eye = rig.eye(0);
        assert_eq!(rig.cs[0].click(ContainerClick::Withdraw { slot: 0, all: true }, eye), ClickResult::Done);
        assert_eq!(rig.cs[0].count(&coal_item()), 4, "{why}: predicted: all four taken");
        rig.cs[0].flush();
        rig.tick();
        rig.tick();
        rig.report(0);
        let w = rig.world_ref();
        assert_eq!((units(w, up(b), &coal_item()), bought(w, b)), (0, 4800), "{why}: the chest gave its three; one coal burning");
        assert_eq!((rig.cs[0].count(&coal_item()), server_units(&rig, 0, &coal_item())), (3, 3), "{why}: corrected to the three the chest held");
        let takes: Vec<_> = rig.cs[0].slot_sets.iter().flat_map(|s| s.take.iter()).map(|(_, s)| s.clone()).collect();
        assert_eq!(takes, vec![crate::inventory::stack_to_wire(&coal(1))], "{why}: one correction takes back the one the machine drew");
        assert_eq!(mirror_slot(&rig, 0, 0), None, "{why}: the mirror shows the empty slot");
        assert_eq!(rig.world_total(&coal_item(), up(b)), (3, 3));
    }
}

// ── `--no-lend`: the known limit (decision 2(c), decision 5) ─────────────────────

/// One logical tick of a `--no-lend` host: the host client runs the machines on its own copy (`host`, a
/// `GameServer` standing in for the host's `GameState`), the server's copy is mirrored from it
/// (`mirror_host_world_state`, as `tick_hosted_server` does), then the server ticks and the joiner hears it.
fn no_lend_tick(rig: &mut Rig, host: &mut TestHost) {
    host.tick(1);
    rig.hs.mirror_host_world_state(&host.server.world);
    rig.tick();
}

/// The host's copy of a `--no-lend` world: a world of its own that runs its machines (an owning server has
/// `simulates_block_machines` off: its host client runs them), Survival at pace 2, its one seat where the
/// joiner stands.
fn no_lend_host(name: &str, at: Vec3) -> TestHost {
    let mut host = TestHost::start_with(TestConfig { world_name: name.into(), ..TestConfig::default() });
    host.server.simulates_block_machines = true;
    host.server.world.pace = 2;
    host.server.players[0].player.pos = at;
    host
}

/// An owning server with a host seat (`--no-lend`; Strict cannot be selected there) and one Mirror joiner.
fn no_lend_rig(tag: &str) -> Rig {
    let hs = super::super::joiner_authority::start_open_server(&format!("bloomery-{tag}"));
    assert!(hs.mirrors_host_plots(), "an owning server with a host seat");
    let mut hs = hs;
    let joined = super::super::joiner_authority::join_guest(&mut hs, "Keeper0");
    Rig::stand(hs, None, vec![joined])
}

/// KNOWN LIMIT (decision 2(c), decision 5, T §15; BRIDGE test: delete with `--no-lend`). On a `--no-lend`
/// host the host's client runs the machines on its own copy of the world while a joiner's chest clicks land
/// in the server's copy, which the next mirror pass overwrites. Pinned as it is, not fixed:
/// 1. a joiner's fuel leaves its bag and never burns; an ingot a joiner took reappears in the chest (one
///    ingot made, one in the bag and one in the chest: exactly one duplicated, and it stays one);
/// 2. a Stone Mill a joiner places has its record only in the server's copy, so a host-built Bloomery
///    beside it is unfed (no Plan stamp intervening) until a reopen makes the record;
/// 3. a Place the host founded this session is in the host's Place table only: after the host's recount
///    names a current ask, which the host's own board draws as a row, a Mirror joiner holding the board's
///    column has been sent no Place view of it (so its board has no rows),
///    because packet 80 reads the server's copy (a Place in that copy, the control, is sent).
#[test]
fn a_no_lend_mirror_joiners_fuel_and_ingots_follow_the_known_limit() {
    let _root = crate::save::WorldsRootGuard::new("bloomery-no-lend");

    // 1. Fuel and ingots across the mirror pass.
    let mut rig = no_lend_rig("no-lend-fuel");
    let mut host = no_lend_host("bloomery-no-lend-host", rig.at);
    let b = bloomery_cell(&rig);
    bloomery_in(&mut host.server.world, b, &[leaves(25)], false, true);
    bloomery_in(rig.world(), b, &[leaves(25)], false, true);
    rig.hs.mirror_host_world_state(&host.server.world);
    rig.give(0, 3, leaf(), 5);
    rig.open(0, up(b));
    rig.step(0, "the joiner's five leaves", ContainerClick::Deposit { slot: 3, all: true });
    assert_eq!(units(rig.world_ref(), up(b), &leaf()), 30, "the server's copy took the five");
    no_lend_tick(&mut rig, &mut host);
    assert_eq!(units(rig.world_ref(), up(b), &leaf()), 25, "the mirror pass put the host's chest back over them");
    assert_eq!(units(&host.server.world, up(b), &leaf()), 25, "they never reached the host's chest");
    assert_eq!((rig.cs[0].count(&leaf()), server_units(&rig, 0, &leaf())), (0, 0), "and they left the joiner's bag");
    assert_eq!(mirror_slot(&rig, 0, 0), Some(leaves(25)), "the joiner is shown the host's chest");

    lever(&mut host.server.world, b, true);
    for _ in 0..2 * 400 {
        no_lend_tick(&mut rig, &mut host);
        if units(&host.server.world, down(b), &iron()) > 0 {
            break;
        }
    }
    assert_eq!(units(&host.server.world, down(b), &iron()), 1, "the host's machine made one ingot");
    no_lend_tick(&mut rig, &mut host);
    assert_eq!(units(rig.world_ref(), down(b), &iron()), 1, "mirrored into the server's copy");
    rig.cs[0].close();
    rig.cs[0].flush();
    rig.tick();
    rig.open(0, down(b));
    let eye = rig.eye(0);
    rig.cs[0].click(ContainerClick::Withdraw { slot: 0, all: true }, eye);
    rig.cs[0].flush();
    rig.tick();
    rig.report(0);
    assert_eq!((rig.cs[0].count(&iron()), server_units(&rig, 0, &iron())), (1, 1), "the joiner took the ingot");
    assert_eq!(units(rig.world_ref(), down(b), &iron()), 0, "out of the server's copy");
    for _ in 0..3 {
        no_lend_tick(&mut rig, &mut host);
    }
    assert_eq!(units(rig.world_ref(), down(b), &iron()), 1, "the next mirror pass put it back: the known duplicate");
    assert_eq!(units(&host.server.world, down(b), &iron()), 1, "the host's chest never lost it");
    assert_eq!((rig.cs[0].count(&iron()), server_units(&rig, 0, &iron())), (1, 1), "and the joiner keeps its one: one ingot made, two held");
    for _ in 0..40 {
        no_lend_tick(&mut rig, &mut host);
    }
    assert_eq!(
        (units(rig.world_ref(), down(b), &iron()), units(&host.server.world, down(b), &iron()), rig.cs[0].count(&iron())),
        (1, 1, 1),
        "it stays one duplicate, no more"
    );

    // 3. The Place view (same host and rig): the host founds a Place and puts up a Site Board; the
    // server's copy hears the blocks as the host's edits, not the Place.
    let (x, y, z) = (rig.at.x.floor() as i32, rig.at.y as i32, rig.at.z.floor() as i32);
    for fx in x - 8..=x + 8 {
        for fz in z - 8..=z + 8 {
            if [fx, y - 1, fz] != down(b) {
                host.server.world.set_block(fx, y - 1, fz, block::STONE);
            }
        }
    }
    let hearth = (x + 4, y, z - 4);
    let board = (x - 2, y, z - 2);
    let host_key = crate::places::state::PlaceKey::new(hearth.0.div_euclid(16), hearth.2.div_euclid(16));
    super::super::places::place_hearth(&mut host.server.world, hearth, &crate::authorship::AuthorKey::Local(0)).expect("the host founds a Place");
    host.server.world.set_block(board.0, board.1, board.2, block::SITE_BOARD);
    // One world, one pace and mode: the server's copy has the host's (pace 2, Survival). The host's seat
    // stands where its client stands (beside the joiner), so its edits are in reach.
    rig.world().pace = 2;
    rig.hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    rig.hs.server.players[0].player.pos = rig.at + Vec3::new(1.0, 0.0, 0.0);
    super::super::joiner_authority::send_host_edits(&rig.hs, 1, &[(hearth, block::HEARTH), (board, block::SITE_BOARD)]);
    no_lend_tick(&mut rig, &mut host);
    assert_eq!(rig.world_ref().get_block(hearth.0, hearth.1, hearth.2), block::HEARTH, "the host's Hearth edit reached the server's copy");
    assert!(rig.world_ref().places.places.is_empty(), "as a block: the server's copy founded no Place from it");
    let mut named = None;
    for _ in 0..400 {
        no_lend_tick(&mut rig, &mut host);
        let place = &host.server.world.places.places[&host_key];
        if place.counted_tick.is_some()
            && let Some(&ask) = place.asks.iter().find(|&&a| crate::hearth_ui::ask_words(a).is_some())
        {
            named = Some(ask);
            break;
        }
    }
    let ask = named.expect("the host's recount names a current ask");
    // The host's own board draws it: its rendered rows (the window the host's seat draws, reading the
    // host's Place table through `site_board_client::board_rows`) name that ask, unticked.
    let host_rows = super::super::site_board_rows::drawn_rows(&host.server.world, None, board);
    let words = crate::hearth_ui::ask_words(ask).expect("a named ask");
    assert!(host_rows.contains(&(words, false)), "the host's board shows \"{words}\": {host_rows:?}");
    assert_eq!(rig.world_ref().get_block(board.0, board.1, board.2), block::SITE_BOARD, "the server's copy holds the board");
    assert!(
        rig.world_ref().places.place_at_column(host_key.cx, host_key.cz).is_none(),
        "the server's copy holds no Place there"
    );
    // The control: a Place in the server's own copy, in the joiner's interest, is sent.
    let control = (x - 10, y, z + 6);
    rig.world().set_block(control.0, control.1 - 1, control.2, block::STONE);
    rig.world().set_block(control.0, control.1, control.2, block::AIR);
    super::super::places::place_hearth(rig.world(), control, &super::super::places::FOUNDER).expect("a Place in the server's copy");
    let control_key = (control.0.div_euclid(16), control.2.div_euclid(16));
    assert_ne!(control_key, (host_key.cx, host_key.cz));
    for _ in 0..3 * 20 {
        no_lend_tick(&mut rig, &mut host);
    }
    assert!(rig.cs[0].place_views.contains(&control_key), "the control: a Place of the server's copy reaches the joiner");
    assert!(
        !rig.cs[0].place_views.contains(&(host_key.cx, host_key.cz)),
        "the host's Place (current ask {ask}, \"{}\") was never sent: packet 80 reads the server's copy",
        crate::hearth_ui::ask_words(ask).unwrap_or_default()
    );
    drop(rig);
    drop(host);

    // 2. A host-built Bloomery beside a joiner-placed Stone Mill: unfed until a reopen.
    let mut rig = no_lend_rig("no-lend-feed");
    let name = "bloomery-no-lend-feed";
    let mut host = no_lend_host(name, rig.at);
    let b = bloomery_cell(&rig);
    bloomery_in(&mut host.server.world, b, &[leaves(20)], true, false);
    bloomery_in(rig.world(), b, &[leaves(20)], true, false);
    let mill = [b[0] + 3, b[1], b[2]];
    let stone_mill = Item::Block(block::STONE_MILL);
    rig.give(0, 0, stone_mill.clone(), 1);
    rig.place_from_hotbar(0, mill, block::STONE_MILL, &stone_mill);
    rig.tick();
    assert_eq!(rig.world_ref().get_block(mill[0], mill[1], mill[2]), block::STONE_MILL, "the joiner's Stone Mill was accepted");
    assert_eq!(rig.world_ref().places.machines.get(&cell(mill)).map(|m| m.kind), Some(works::STONE_MILL_KIND), "with its record, in the server's copy");
    for bc in super::super::joiner_authority::block_changes_seen(&rig.hs.local_transports[0]) {
        host.server.world.apply_remote_block_change(&bc);
    }
    assert_eq!(host.server.world.get_block(mill[0], mill[1], mill[2]), block::STONE_MILL, "the host's copy has the block");
    assert!(!host.server.world.places.machines.contains_key(&cell(mill)), "and no record");
    for _ in 0..10 * MACHINE_BEAT {
        no_lend_tick(&mut rig, &mut host);
    }
    let w = &host.server.world;
    assert_eq!((units(w, up(b), &leaf()), burn(w, b), timer(w, b)), (20, 0, 0), "unfed: powered, with fuel and room, it takes nothing");
    host.server.try_save().expect("the host's world saves");
    drop(host);
    let mut back = crate::server::GameServer::new(0, name.into(), 42);
    back.initial_load().expect("the host's world reopens");
    back.simulates_block_machines = true;
    let mut back = TestHost::adopt(back);
    assert!(back.server.world.is_column_present_at(mill[0], mill[2]), "the mill's column is loaded");
    assert_eq!(back.server.world.places.machines.get(&cell(mill)).map(|m| m.kind), Some(works::STONE_MILL_KIND), "the reopen made the mill's record");
    back.tick(10 * MACHINE_BEAT as u32);
    let w = &back.server.world;
    assert!(units(w, up(b), &leaf()) < 20 && timer(w, b) > 0, "fed after the reopen: it burns");
}
