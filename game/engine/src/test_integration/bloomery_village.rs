//! Tier 3 S5 — Counting and the Village (T §5.4, §5.6, §4.6): working Bloomeries count towards Iron, three of
//! them turn a played Hamlet into a Village, and the Village makes iron free while it is alive.
//!
//! **The played rig.** A Steady (or Sprint) authority with no terrain: grass on the Place's nine middle
//! columns (the S1 farm test's ground, which keeps Life alive), a Hearth and a body. Food is 12 from four
//! crop kinds of 16 cells, a kitchen and a Feast Marker; Wood 9 from three powered Sawmills, each with a tree
//! to fell and a grove of three species; Stone 9 from three powered Stone Mills on natural stone. Nothing
//! sets a rung, a capacity or a stamp: the rungs rise by the real Places step from what the real recount
//! reads, and every stamp is a real output. Time runs in cycles: 950 Places steps (19,000 ticks), each the
//! dedicated server's order for its twenty ticks (the real machine phase, `tick_block_machines`, every four
//! ticks, then the very Places function every path calls, `places_phase::run`, the clock moved with them),
//! then a burst of 1,000 real server ticks (mobs off). So the machine phase runs every four ticks through the
//! whole rise, never only in the bursts (review of the S5 diff, M3). A keeper does, every minute of game time,
//! what a player would have to: it restocks what the machines took (the crops, the saplings of each grove, a
//! lit Bloomery's coal) and empties every machine's output chest, as a player taking its output out. It also
//! supplies the timber: whenever no log stands at a Sawmill's tree spot it writes two grown oak logs there,
//! over a sapling too. So the rig shows the rise with grown timber supplied; it does not show that replanting
//! alone sustains a Sawmill (a sapling that never grew would go unnoticed). The keeper never writes an
//! ingot, a plank, a timer or a stamp. At every recount every machine that has put anything out is asserted
//! still working (its last output within 24,000 ticks), and in the played rig the six lower-rung mills must
//! all have put out by then. The stage is read at the end of each 20,000-tick cycle, so a stage tick the rig
//! reports (a Hamlet at 220,000, a Village at 362,440) is the stage reached by that tick, not the tick it
//! latched.

use std::cell::RefCell;
use std::collections::BTreeMap;

use glam::Vec3;

use super::places::{host, lived_days, place_hearth, FOUNDER};
use super::twin_run::add_joiner;
use crate::authorship::AuthorKey;
use crate::block::{self, BlockId, WoodSpecies};
use crate::chest::{ChestData, ChestTier};
use crate::hands::Hand;
use crate::item::{Item, ItemStack, MaterialId};
use crate::meta::Facing;
use crate::places::state::{Cell, Place, PlaceKey, Rung, Stage};
use crate::places::step::{need_effs, StepReads};
use crate::places_phase;
use crate::places_reads::WorldReads;
use crate::test_harness::TestHost;

const Y: i32 = 64;
const KEY: PlaceKey = PlaceKey::new(2, 2);
const HEARTH: Cell = (40, Y, 40);
const HOME: Vec3 = Vec3::new(40.5, 64.0, 42.5);
const IRON: usize = Rung::Iron.index();
const STONE_MILLS: [Cell; 3] = [(20, Y, 30), (24, Y, 30), (28, Y, 30)];
const SAWMILLS: [Cell; 3] = [(20, Y, 56), (30, Y, 56), (40, Y, 56)];
/// Each within reach of the Stone Mills (decision 5).
const BLOOMERIES: [Cell; 4] = [(32, Y, 34), (36, Y, 34), (40, Y, 34), (36, Y, 37)];
const CROPS: [(BlockId, i32); 4] =
    [(block::WHEAT_STAGE_3, 18), (block::CARROT_STAGE_3, 20), (block::POTATO_STAGE_3, 22), (block::CORN_STAGE_3, 24)];
const GROVE: [(WoodSpecies, i32); 3] = [(WoodSpecies::Oak, 4), (WoodSpecies::Birch, -4), (WoodSpecies::Spruce, 6)];
/// Places steps between bursts, and the burst's real ticks.
const QUICK_STEPS: u32 = 950;
const BURST: u32 = 1_000;

fn up(c: Cell) -> Cell {
    (c.0, c.1 + 1, c.2)
}

fn down(c: Cell) -> Cell {
    (c.0, c.1 - 1, c.2)
}

fn place(h: &TestHost) -> &Place {
    &h.server.world.places.places[&KEY]
}

/// A power block placed as a seat places one (device, and record for a Works block), with a latched
/// Lever east of it when `powered`.
fn fit(h: &mut TestHost, cell: Cell, id: BlockId, powered: bool) {
    h.place_power_block(cell.0, cell.1, cell.2, id, Facing::North);
    if powered {
        h.place_power_block(cell.0 + 1, cell.1, cell.2, block::LEVER, Facing::North);
        h.toggle_lever(cell.0 + 1, cell.1, cell.2);
    }
}

/// An opened chest at `cell` holding `stacks` from slot 0.
fn chest(h: &mut TestHost, cell: Cell, stacks: Vec<ItemStack>) {
    h.set_block(cell.0, cell.1, cell.2, block::CHEST);
    let mut c = ChestData::for_tier(ChestTier::Wood);
    for (i, s) in stacks.into_iter().enumerate() {
        c.slots[i] = Some(s);
    }
    h.server.world.insert_chest(cell, c);
}

fn coal(n: u8) -> ItemStack {
    ItemStack::new_material(MaterialId::Coal, n)
}

/// A powered Bloomery at `at` with `fuel` in the chest above and an empty chest below.
fn bloomery(h: &mut TestHost, at: Cell, fuel: Vec<ItemStack>) {
    fit(h, at, block::BLOOMERY, true);
    chest(h, up(at), fuel);
    chest(h, down(at), vec![]);
}

fn stamp(h: &TestHost, cell: Cell) -> Option<u64> {
    h.server.world.places.machines[&cell].last_output_tick
}

/// One Places step of real server ticks, mobs off.
fn real_step(h: &mut TestHost) {
    for _ in 0..20 {
        h.server.ecs.clear();
        h.server.tick();
    }
}

/// One Places step of real server ticks, mobs off, the stamps checked at a recount.
fn checked_step(h: &mut TestHost) {
    for _ in 0..20 {
        real_tick(h);
    }
}

/// Real steps until the Place is recounted; returns Iron's need at that recount.
fn real_recount(h: &mut TestHost) -> u32 {
    let before = place(h).counted_tick;
    for _ in 0..70 {
        checked_step(h);
        if place(h).counted_tick != before {
            return need_now(h)[IRON];
        }
    }
    panic!("no recount within 1,400 ticks");
}

/// The needs the latest step used (the world's lived ticks are added before the Places step).
fn need_now(h: &TestHost) -> [u32; 5] {
    need_effs(place(h).land, h.server.world.pace, h.server.world.places.lived_ticks)
}

// ── The played rig ─────────────────────────────────────────────────────

/// The keeper's round, every minute of game time.
const KEEPER_STEPS: u32 = 60;

/// What the machines and the seasons take, put back through the world, and what the machines put out
/// taken out of their chests, as a player would have to: a Stone Mill's chest above it, a Sawmill's below
/// it, and a lit Bloomery's ingots below it with its coal above topped up. It also supplies each
/// Sawmill's timber (two grown oak logs written at its tree spot whenever no log stands there, over a
/// sapling too), so the rig does not show that replanting alone sustains a Sawmill (second review of the
/// S5 diff, 5).
fn keep(h: &mut TestHost) {
    for m in STONE_MILLS {
        empty_chest(h, up(m));
    }
    for m in SAWMILLS {
        empty_chest(h, down(m));
    }
    for b in BLOOMERIES {
        if h.server.world.places.machines.contains_key(&b) {
            take_ingots(h, b);
            if let Some(c) = h.server.world.chest_at_mut(up(b)) {
                let coal_left: u32 = c.slots.iter().flatten().map(|s| u32::from(s.count)).sum();
                if coal_left < 32 {
                    c.slots[0] = Some(coal(64));
                }
            }
        }
    }
    let w = &mut h.server.world;
    for (id, z) in CROPS {
        for x in 16..32 {
            if w.get_block(x, Y, z) != id {
                w.set_block(x, Y, z, id);
            }
        }
    }
    for mill in SAWMILLS {
        // A grown tree for the Sawmill whenever none stands at its spot (a felled one leaves a sapling).
        let tree = (mill.0 + 3, Y, mill.2);
        if block::species_for_log(w.get_block(tree.0, tree.1, tree.2)).is_none() {
            w.set_block(tree.0, Y - 1, tree.2, block::DIRT);
            for dy in 0..2 {
                w.set_block(tree.0, Y + dy, tree.2, block::log_block_for(WoodSpecies::Oak));
            }
        }
        // The grove kept as a player keeps one: a sapling in every row cell. A sapling left there grows,
        // and four grown side by side make one tree and no sapling, which is no grove; so whatever grew in
        // a row cell is cut down by hand (its column cleared) and the sapling planted again.
        for (species, dz) in GROVE {
            for dx in -3..=0 {
                let (x, z) = (mill.0 + dx, mill.2 + dz);
                if w.get_block(x, Y, z) != block::sapling_block_for(species) {
                    for y in Y + 1..Y + 24 {
                        if w.get_block(x, y, z) != block::AIR {
                            w.set_block(x, y, z, block::AIR);
                        }
                    }
                    w.set_block(x, Y, z, block::sapling_block_for(species));
                }
            }
        }
    }
}

/// What has been seen of one Bloomery of the played rig (fifth review of the S5 diff, 4): the iron
/// ingots taken out of its output chest, the cycles it has completed, and its last stamp seen.
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    ingots: u32,
    cycles: u32,
    stamp: Option<u64>,
}

thread_local! {
    /// Test only, per test thread: the [`Tally`] of each of [`BLOOMERIES`]. Emptied by each rig's setup.
    static TALLY: RefCell<BTreeMap<Cell, Tally>> = RefCell::default();
}

/// Each completed cycle stamps its Bloomery, and the record keeps only the last stamp, so the cycles are
/// counted by looking at every step: a stamp that differs from the last one seen is one more completed
/// cycle. A cycle takes 400 burn ticks and a look comes at least every 20 ticks, so none is missed. This
/// is the count of completed cycles the stamps imply that the ingots are checked against.
fn watch_bloomeries(h: &TestHost) {
    TALLY.with_borrow_mut(|tally| {
        for b in BLOOMERIES {
            let Some(stamp) = h.server.world.places.machines.get(&b).and_then(|m| m.last_output_tick) else { continue };
            let seen = tally.entry(b).or_default();
            if seen.stamp != Some(stamp) {
                seen.cycles += 1;
                seen.stamp = Some(stamp);
            }
        }
    });
}

fn tally(b: Cell) -> Tally {
    TALLY.with_borrow(|t| t.get(&b).copied().unwrap_or_default())
}

/// The iron ingots in the chest at `cell`.
fn ingots_in(h: &TestHost, cell: Cell) -> u32 {
    let ingot = Item::Material(MaterialId::IronIngot);
    h.server.world.chest_at(cell).map_or(0, |c| c.slots.iter().flatten().filter(|s| s.item == ingot).map(|s| u32::from(s.count)).sum())
}

/// The keeper takes a Bloomery's output: it counts the iron ingots in the chest below, empties it, and
/// checks that every completed cycle seen so far has given its ingot (fifth review of the S5 diff, 4: a
/// stamp is not an ingot).
fn take_ingots(h: &mut TestHost, b: Cell) {
    let taken = ingots_in(h, down(b));
    empty_chest(h, down(b));
    let seen = TALLY.with_borrow_mut(|t| {
        let seen = t.entry(b).or_default();
        seen.ingots += taken;
        *seen
    });
    assert!(seen.ingots >= seen.cycles, "the Bloomery at {b:?} completed {} cycles but only {} iron ingots were taken from its chest", seen.cycles, seen.ingots);
}

/// Take everything out of the chest at `cell`, if there is one with storage.
fn empty_chest(h: &mut TestHost, cell: Cell) {
    if let Some(c) = h.server.world.chest_at_mut(cell) {
        c.slots.iter_mut().for_each(|s| *s = None);
    }
}

/// The lower-rung mills of the played rig (none on a plain Place, which has no Sawmill).
fn lower_rung_mills(h: &TestHost) -> Vec<Cell> {
    let played = h.server.world.places.machines.contains_key(&SAWMILLS[0]);
    if played { STONE_MILLS.iter().chain(SAWMILLS.iter()).copied().collect() } else { Vec::new() }
}

/// On a recount tick of the Place (its `counted_tick` is this tick): every Works record in its footprint
/// that has put anything out is still working (its last output within 24,000 ticks), and in the played rig,
/// from the second minute on, every lower-rung mill has put out (review of the S5 diff, M3).
fn check_stamps(h: &TestHost) {
    let now = h.server.tick_counter;
    if place(h).counted_tick != Some(now) {
        return;
    }
    for (&c, m) in &h.server.world.places.machines {
        let in_place = KEY.contains_column(PlaceKey::column_of(c.0), PlaceKey::column_of(c.2));
        if in_place && let Some(t) = m.last_output_tick {
            if !crate::places::works::is_working(m, now) {
                let w = &h.server.world;
                let sight = crate::places::grove::look(w, c);
                let column: Vec<_> = (Y - 1..Y + 6).map(|y| w.get_block(c.0 + 3, y, c.2)).collect();
                let out = w.chest_at(down(c)).map(|ch| ch.slots.iter().flatten().count());
                panic!(
                    "the machine at {c:?} last put out at {t}, {} ticks before the recount at {now} (record {m:?}, grove {:#b}, trees {:?}, tree spot column {column:?}, chest slots used {out:?})",
                    now - t,
                    sight.grove,
                    sight.trees.iter().map(|t| (t.root, t.cells.len())).collect::<Vec<_>>()
                );
            }
        }
    }
    if now >= 1_200 {
        for c in lower_rung_mills(h) {
            assert!(h.server.world.places.machines[&c].last_output_tick.is_some(), "the mill at {c:?} has put out by the recount at {now}");
        }
    }
}

/// One Places step's twenty ticks in the dedicated server's order: the real machine phase every four
/// ticks, then the Places step (`places_phase::run`). Nothing else of the server tick runs.
fn quick_step(h: &mut TestHost) {
    for _ in 0..5 {
        h.server.tick_counter += 4;
        h.server.tick_block_machines();
    }
    watch_bloomeries(h);
    h.server.pending_block_changes.clear();
    let _ = h.server.world.take_log_falls();
    let s = &mut h.server;
    places_phase::run(&mut s.world, &s.ecs, &s.biome_gen, &s.registry, &[HOME], &[], s.tick_counter);
    check_stamps(h);
}

/// One real server tick, mobs off, with the stamps checked if it was a recount.
fn real_tick(h: &mut TestHost) {
    h.server.ecs.clear();
    h.server.tick();
    watch_bloomeries(h);
    check_stamps(h);
}

/// One cycle: Places steps with the machine phase, then a burst of real ticks; the keeper on its round.
fn cycle(h: &mut TestHost) {
    for n in 0..QUICK_STEPS {
        if n % KEEPER_STEPS == 0 {
            keep(h);
        }
        quick_step(h);
    }
    keep(h);
    for n in 0..BURST {
        if n % (20 * KEEPER_STEPS) == 0 {
            keep(h);
        }
        real_tick(h);
    }
    keep(h);
    assert!(h.server.players[0].is_present_and_alive(), "the body is still there");
}

/// Everything the lower rungs need, built; the clock is still at 0.
fn the_ground(pace: u8) -> TestHost {
    TALLY.with_borrow_mut(BTreeMap::clear);
    let mut h = host(pace);
    h.server.simulates_block_machines = true;
    for x in 16..64 {
        for z in 16..64 {
            h.server.world.set_block(x, Y - 1, z, block::GRASS);
        }
    }
    h.teleport_player(0, HOME);
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("a Place");
    // Food: four crop kinds (8), a kitchen (2), a Feast Marker (2).
    h.server.world.set_block(40, Y, 46, block::CAMPFIRE);
    h.insert_chest_with(44, Y, 46, &[ItemStack::new_material(MaterialId::Bread, 3)]);
    h.set_block(46, Y, 46, block::FEAST_MARKER);
    // Stone: three powered Stone Mills on natural stone, each with a chest on top.
    for m in STONE_MILLS {
        h.server.world.set_block(m.0, Y - 1, m.2, block::STONE);
        fit(&mut h, m, block::STONE_MILL, true);
        chest(&mut h, up(m), vec![]);
    }
    // Wood: three powered Sawmills, a chest below each; the keeper gives each a tree and its grove.
    for m in SAWMILLS {
        fit(&mut h, m, block::SAWMILL, true);
        chest(&mut h, down(m), vec![]);
    }
    keep(&mut h);
    h
}

/// A Place that became a Hamlet by play at `pace`: cycles until Food, Wood and Stone are Plentiful.
fn played_hamlet(pace: u8) -> TestHost {
    let mut h = the_ground(pace);
    let started = std::time::Instant::now();
    for _ in 0..40 {
        cycle(&mut h);
        if place(&h).stage() == Stage::Hamlet {
            break;
        }
    }
    let p = place(&h);
    eprintln!(
        "played hamlet at pace {pace}: tick {}, lived {}, land {:?}, life {}, capacity {:?}, needs {:?}, {:?}",
        h.server.tick_counter, h.server.world.places.lived_ticks, p.land, p.life, p.capacity, need_now(&h), started.elapsed()
    );
    assert_eq!(p.stage(), Stage::Hamlet, "a Hamlet by play");
    assert!(p.alive(), "alive");
    assert_eq!(p.capacity[..3], [12, 9, 9], "the lower rungs are supplied by what stands");
    h
}

/// Place the Bloomeries `cells` (coal above) and run real steps until each has put out an ingot: stamped,
/// and a real iron ingot made for every cycle seen, at least one (fifth review of the S5 diff, 4).
fn light(h: &mut TestHost, cells: &[Cell]) {
    for &c in cells {
        bloomery(h, c, vec![coal(64)]);
    }
    for _ in 0..25 {
        checked_step(h);
    }
    for &c in cells {
        assert!(stamp(h, c).is_some(), "{c:?} has put out its first ingot");
        let (seen, made) = (tally(c), tally(c).ingots + ingots_in(h, down(c)));
        assert!(made >= 1 && made >= seen.cycles, "{c:?} is stamped, but made {made} iron ingots in {} cycles", seen.cycles);
    }
}

/// Real recounts until one sees `capacity` Iron; returns Iron's need there.
fn recount_at_iron(h: &mut TestHost, capacity: u16) -> u32 {
    for _ in 0..3 {
        let need = real_recount(h);
        if place(h).capacity[IRON] == capacity {
            return need;
        }
    }
    panic!("no recount saw Iron {capacity}: {:?}", place(h).capacity);
}

/// The played Steady Hamlet, then two Bloomeries, then the third, then the rise to a Village. The
/// assertions of `three_working_bloomeries_turn_a_played_hamlet_into_a_village` are made on the way.
fn played_village() -> TestHost {
    let mut h = played_hamlet(2);
    assert!(h.server.world.places.lived_ticks >= 126_000, "Food, Wood and Stone took at least 126,000 active ticks");
    light(&mut h, &BLOOMERIES[..2]);
    let need = recount_at_iron(&mut h, 6);
    eprintln!("steady: Iron need {need} at the two-Bloomery recount (lived {})", h.server.world.places.lived_ticks);
    assert!((7..=8).contains(&need), "the measured Iron need is 7 or 8, not {need}");
    let p = place(&h);
    assert!(u32::from(p.capacity[IRON]) < need, "two give 6, below the need");
    assert!(p.asks.contains(&11), "ask 11 shows: {:?}", p.asks);
    assert_eq!(p.closed_asks & (1 << 11), 0);
    light(&mut h, &BLOOMERIES[2..3]);
    let need = recount_at_iron(&mut h, 9);
    assert!((7..=8).contains(&need), "and at the three-Bloomery recount: {need}");
    let p = place(&h);
    assert!(!p.asks.contains(&11), "the third closes it: {:?}", p.asks);
    assert_ne!(p.closed_asks & (1 << 11), 0, "ask 11 is ticked as closed");
    for _ in 0..20 {
        if place(&h).rungs[IRON].is_plentiful() {
            break;
        }
        cycle(&mut h);
    }
    let p = place(&h);
    eprintln!("steady village at tick {}, lived {}", h.server.tick_counter, h.server.world.places.lived_ticks);
    for b in &BLOOMERIES[..3] {
        let (seen, made) = (tally(*b), tally(*b).ingots + ingots_in(&h, down(*b)));
        eprintln!("steady village: the Bloomery at {b:?}: {seen:?}, {made} ingots made");
        assert!(seen.cycles > 1 && made >= seen.cycles, "the Bloomery at {b:?}: {made} ingots made in {} cycles", seen.cycles);
    }
    assert!(p.rungs[IRON].is_plentiful(), "Iron reaches Plentiful");
    assert_eq!(p.stage(), Stage::Village);
    assert!(p.rungs[..3].iter().all(|r| r.is_plentiful()), "the lower rungs stayed Plentiful");
    assert!(p.alive());
    h
}

/// The played rig (module note): the machine phase runs every four ticks through the rise, and the keeper
/// supplies grown timber at each Sawmill's tree spot (it writes logs, over a sapling too), so this shows the
/// rise with that timber supplied, not that replanting alone sustains a Sawmill. The stage is read at the end
/// of each 20,000-tick cycle, so each stage tick printed is the stage reached by that tick.
#[test]
fn three_working_bloomeries_turn_a_played_hamlet_into_a_village() {
    let h = played_village();
    assert_eq!(place(&h).capacity[IRON], 9);
}

#[test]
fn a_played_sprint_hamlet_at_need_4_asks_for_a_bloomery_with_one_and_not_with_two() {
    let mut h = played_hamlet(1);
    light(&mut h, &BLOOMERIES[..1]);
    let need = recount_at_iron(&mut h, 3);
    eprintln!("sprint: Iron need {need} (lived {})", h.server.world.places.lived_ticks);
    assert_eq!(need, 4, "the measured need at the recount");
    assert!(place(&h).asks.contains(&11), "one gives 3: ask 11 shows: {:?}", place(&h).asks);
    light(&mut h, &BLOOMERIES[1..2]);
    let need = recount_at_iron(&mut h, 6);
    assert_eq!(need, 4);
    let p = place(&h);
    assert!(!p.asks.contains(&11), "two give 6: it is gone: {:?}", p.asks);
    assert_eq!(p.closed_asks & (1 << 11), 0, "not closed: fewer than three still work, so its gap is open");
}

#[test]
fn a_seeded_hamlet_at_need_9_needs_all_three_bloomeries() {
    let mut h = played_hamlet(2);
    // Seeded: the world's lived ticks are set back to 0 directly, so Iron's need is its full 9.
    h.server.world.places.lived_ticks = 0;
    light(&mut h, &BLOOMERIES[..2]);
    assert_eq!(recount_at_iron(&mut h, 6), 9, "the need is 9");
    assert!(place(&h).asks.contains(&11));
    let before = place(&h).rungs[IRON].progress;
    for _ in 0..10 {
        checked_step(&mut h);
    }
    assert_eq!(place(&h).rungs[IRON].progress, before, "two (6) do not raise it");
    light(&mut h, &BLOOMERIES[2..3]);
    assert_eq!(recount_at_iron(&mut h, 9), 9);
    let p = place(&h);
    assert!(!p.asks.contains(&11) && p.closed_asks & (1 << 11) != 0, "the third closes ask 11");
    let before = p.rungs[IRON].progress;
    checked_step(&mut h);
    assert!(place(&h).rungs[IRON].progress > before, "three (9) meet the need of 9 and it rises");
}

// ── Counting on a plain Place ─────────────────────────────────────────

/// A Steady Place with a body and a stone floor, no rung touched; machines run.
fn plain() -> TestHost {
    TALLY.with_borrow_mut(BTreeMap::clear);
    let mut h = host(2);
    h.server.simulates_block_machines = true;
    for x in 36..46 {
        for z in 38..46 {
            h.server.world.set_block(x, Y - 1, z, block::STONE);
        }
    }
    h.teleport_player(0, HOME);
    place_hearth(&mut h.server.world, HEARTH, &FOUNDER).expect("a Place");
    h
}

fn leaves(n: u8) -> ItemStack {
    ItemStack::new_block(block::OAK_LEAVES, n)
}

fn count_at(h: &TestHost, key: PlaceKey, tick: u64) -> u8 {
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], tick);
    reads.count_reads(key).bloomeries
}

#[test]
fn a_fourth_bloomery_adds_no_capacity() {
    let mut h = plain();
    fit(&mut h, (28, Y, 30), block::STONE_MILL, false);
    light(&mut h, &BLOOMERIES);
    real_recount(&mut h);
    real_recount(&mut h);
    assert_eq!(count_at(&h, KEY, h.server.tick_counter), 4, "four work");
    assert_eq!(place(&h).capacity[IRON], 9, "and Iron is still 9");
}

#[test]
fn a_bloomery_fed_across_a_place_edge_counts_for_its_own_place_only() {
    let mut h = plain();
    // Place B east of A: A's last column is 6 (x 96 to 111), B's first is 7.
    let b_key = PlaceKey::new(11, 2);
    let b_hearth = (184, Y, 40);
    for x in 180..190 {
        h.server.world.set_block(x, Y - 1, 40, block::STONE);
    }
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, b_hearth, &AuthorKey::Local(1)).expect("Place B");
    let b_body = add_joiner(&mut h, Vec3::new(184.5, 64.0, 40.5));
    assert!(h.server.players[b_body].is_present_and_alive());
    // A powered Bloomery just inside A; an unpowered Stone Mill that never produced just inside B, three blocks
    // away, the natural stone under it mined away before the first machine step.
    let at = (110, Y, 40);
    let mill = (113, Y, 40);
    h.server.world.set_block(mill.0, Y - 1, mill.2, block::STONE);
    fit(&mut h, mill, block::STONE_MILL, false);
    h.server.world.set_block(mill.0, Y - 1, mill.2, block::AIR);
    bloomery(&mut h, at, vec![leaves(20)]);
    let t0 = h.server.tick_counter;
    for _ in 0..20 {
        real_step(&mut h);
    }
    assert_eq!(stamp(&h, at), Some(t0 + 400), "one ingot at tick 400");
    assert_eq!(stamp(&h, mill), None, "the mill never produced");
    let ka = |h: &TestHost| h.server.world.places.places[&KEY].counted_tick;
    let kb = |h: &TestHost| h.server.world.places.places[&b_key].counted_tick;
    let (a0, b0) = (ka(&h), kb(&h));
    for _ in 0..70 {
        if ka(&h) != a0 && kb(&h) != b0 {
            break;
        }
        real_step(&mut h);
    }
    assert!(ka(&h) != a0 && kb(&h) != b0, "both Places recounted");
    assert_eq!(h.server.world.places.places[&KEY].capacity[IRON], 3, "Iron 3 in A");
    assert_eq!(h.server.world.places.places[&b_key].capacity[IRON], 0, "and 0 in B");
}

#[test]
fn a_bloomery_counts_at_age_23999_and_not_at_24000_and_never_before_its_first_ingot() {
    let mut h = plain();
    let at = (40, Y, 36);
    fit(&mut h, (44, Y, 36), block::STONE_MILL, false);
    bloomery(&mut h, at, vec![leaves(20)]);
    let t0 = h.server.tick_counter;
    h.tick(396);
    assert_eq!(stamp(&h, at), None);
    assert_eq!(count_at(&h, KEY, h.server.tick_counter), 0, "never before its first ingot");
    h.tick(4);
    let s = stamp(&h, at).expect("the first ingot");
    assert_eq!(s, t0 + 400);
    assert_eq!(count_at(&h, KEY, s), 1, "it counts from its output tick");
    assert_eq!(count_at(&h, KEY, s + 23_999), 1, "at age 23,999");
    assert_eq!(count_at(&h, KEY, s + 24_000), 0, "and not at 24,000");
}

fn drops_after_its_last_ingot(evicted: bool) {
    let mut h = plain();
    // The Bloomery and its feed in column (4, 2); the body stays in column (2, 2).
    let at = (72, Y, 40);
    fit(&mut h, (76, Y, 40), block::STONE_MILL, false);
    bloomery(&mut h, at, vec![]);
    // The Place recounts at 20 + 1,200k. Fuel goes in at tick 820, so the 20 leaves' one ingot comes at tick
    // 1,220: a real recount on the output tick itself. Production then stops with no Works block touched.
    h.tick(820);
    assert_eq!(place(&h).counted_tick, Some(20));
    h.server.world.chest_at_mut(up(at)).unwrap().slots[0] = Some(leaves(20));
    h.tick(400);
    let s = stamp(&h, at).expect("the ingot");
    assert_eq!(s, 1_220);
    assert_eq!(place(&h).counted_tick, Some(s), "a recount on the output tick");
    assert_eq!(place(&h).capacity[IRON], 3);
    if evicted {
        assert!(h.server.world.evict_column(4, 2), "the Bloomery's column is evicted");
    }
    while h.server.tick_counter < s + 22_800 {
        real_step(&mut h);
    }
    assert_eq!(place(&h).counted_tick, Some(s + 22_800));
    assert_eq!(place(&h).capacity[IRON], 3, "evicted {evicted}: still counted at the recount before expiry");
    while h.server.tick_counter < s + 24_000 {
        real_step(&mut h);
    }
    assert_eq!(place(&h).counted_tick, Some(s + 24_000), "counted_tick == last_output_tick + 24,000");
    assert_eq!(place(&h).capacity[IRON], 0, "evicted {evicted}: dropped at expiry");
    assert_eq!(stamp(&h, at), Some(s), "no ingot since");
    if evicted {
        assert!(!h.server.world.column_holds_blocks(4, 2), "and the column stayed evicted");
    }
}

/// Review of the S5 diff, M1 (pinned, T §15): the dedicated server runs the machine step before the Places
/// step, so a first ingot that lands on a recount tick is counted by that very recount. The fixture of
/// [`drops_after_its_last_ingot`]: returns Iron's capacity at the recount on the output tick and at the
/// next one. The standalone client's order (the Places step first) is the other half of
/// `test_game_harness::tests::places::game_harness_a_first_ingot_on_a_recount_tick_counts_at_once_on_dedicated_and_one_recount_later_standalone`.
pub(crate) fn dedicated_first_ingot_on_a_recount_tick() -> (u16, u16) {
    let mut h = plain();
    let at = (72, Y, 40);
    fit(&mut h, (76, Y, 40), block::STONE_MILL, false);
    bloomery(&mut h, at, vec![]);
    h.tick(820);
    assert_eq!(place(&h).counted_tick, Some(20));
    h.server.world.chest_at_mut(up(at)).unwrap().slots[0] = Some(leaves(20));
    h.tick(400);
    let s = stamp(&h, at).expect("the ingot");
    assert_eq!((s, place(&h).counted_tick), (1_220, Some(1_220)), "the first ingot on a recount tick");
    let at_once = place(&h).capacity[IRON];
    h.tick(1_200);
    assert_eq!(place(&h).counted_tick, Some(2_420), "the next recount");
    (at_once, place(&h).capacity[IRON])
}

#[test]
fn a_first_ingot_on_a_recount_tick_counts_at_once_on_a_dedicated_server() {
    assert_eq!(dedicated_first_ingot_on_a_recount_tick(), (3, 3));
}

#[test]
fn a_places_recount_drops_a_bloomery_24000_ticks_after_its_last_ingot() {
    drops_after_its_last_ingot(false);
    drops_after_its_last_ingot(true);
}

// ── Free iron ─────────────────────────────────────────────────────────

fn hold(h: &mut TestHost, item: ItemStack) {
    h.server.players[0].inventory.set_slot(0, Some(item));
    h.server.players[0].hotbar_slot = 0;
}

fn held(h: &TestHost) -> u8 {
    h.server.players[0].inventory.slot(0).map_or(0, |s| s.count)
}

/// Would a break with a stone pickaxe give anything?
fn drops(h: &TestHost, c: Cell) -> bool {
    let w = &h.server.world;
    let y = crate::break_drops::break_yield(
        w,
        &h.server.registry,
        w.get_block(c.0, c.1, c.2),
        c,
        Some(&crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Stone)),
        0,
        &h.server.pop_keys(),
        w.is_free_cell(c.0, c.1, c.2),
    );
    !y.drops.is_empty() || y.gem.is_some()
}

#[test]
fn iron_is_free_inside_the_village_and_costs_one_outside() {
    let mut h = played_village();
    for (i, id) in [block::IRON_BLOCK, block::IRON_BARS, crate::rail::TRACK].into_iter().enumerate() {
        let inside = (44 + i as i32, Y, 42);
        h.server.world.set_block(inside.0, Y - 1, inside.2, block::STONE);
        hold(&mut h, ItemStack::new_block(id, 4));
        assert_eq!(h.place_held(Hand::Main, inside, &FOUNDER), Some((id, true)), "block {id} is free inside the Village");
        assert_eq!(held(&h), 4, "block {id}: nothing taken");
        assert!(h.server.world.is_free_cell(inside.0, inside.1, inside.2));
        assert!(!drops(&h, inside), "block {id}: the free block drops nothing");
        let outside = (300 + i as i32, Y, 40);
        h.server.world.set_block(outside.0, Y - 1, outside.2, block::STONE);
        assert_eq!(h.place_held(Hand::Main, outside, &FOUNDER), Some((id, false)), "block {id} is paid outside");
        assert_eq!(held(&h), 3, "block {id}: one taken outside");
        assert!(!h.server.world.is_free_cell(outside.0, outside.1, outside.2));
        assert!(drops(&h, outside), "block {id}: the paid block drops");
    }
}

#[test]
fn a_village_that_goes_quiet_charges_for_iron_while_iron_is_still_plentiful() {
    let mut h = played_village();
    // Life falls: the grass that held it up is stripped to bare stone, and the machines run on.
    for x in 16..64 {
        for z in 16..64 {
            if h.server.world.get_block(x, Y - 1, z) == block::GRASS {
                h.server.world.set_block(x, Y - 1, z, block::STONE);
            }
        }
    }
    for _ in 0..10 {
        if place(&h).quiet() {
            break;
        }
        cycle(&mut h);
    }
    let p = place(&h);
    assert!(p.quiet(), "the Place is quiet (Life {})", p.life);
    assert!(p.rungs[IRON].is_plentiful(), "Iron is still Plentiful");
    let cell = (44, Y, 42);
    h.server.world.set_block(cell.0, Y - 1, cell.2, block::STONE);
    hold(&mut h, ItemStack::new_block(block::IRON_BLOCK, 4));
    assert_eq!(h.place_held(Hand::Main, cell, &FOUNDER), Some((block::IRON_BLOCK, false)), "paid while quiet");
    assert_eq!(held(&h), 3, "it costs one");
    assert!(!h.server.world.is_free_cell(cell.0, cell.1, cell.2), "its free bit is clear");
}
