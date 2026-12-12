//! Tier 3 S3 step C2 — the mill machine (T §5, §5.2, §5.3, §5.6, §11.2) on the authority
//! (`TestHost`, a dedicated server's machine phase): the record that follows the block, the timer, the
//! output staged whole into the chest below (or through one hopper), the Sawmill's felling and grove,
//! what counts, and a Plan's stamp. The joiner and local-seat halves are in `places_joined.rs`,
//! `hosted_server/c3d_places_tests.rs` and `test_game_harness/tests/places.rs`.
//!
//! The mills run on power: a Lever beside the mill, latched on, is the cheapest source, and the read is
//! `power::is_block_powered`, the Electric Lamp's. A "beat" below sets the record's timer one step short
//! of its period and ticks four times (one machine step), so no test waits 600 ticks.

use super::places::{host, lived_days, place_hearth, FOUNDER};
use crate::authorship::AuthorKey;
use crate::block::{self, WoodSpecies};
use crate::chest::ChestData;
use crate::item::{Item, ItemStack};
use crate::meta::Facing;
use crate::places::state::{Cell, Machine, PlaceKey};
use crate::places::step::StepReads;
use crate::places::{capacity, works};
use crate::sim_clock::MACHINE_BEAT;
use crate::test_harness::TestHost;
use crate::world::World;

const Y: i32 = 64;
const MILL: Cell = (40, Y, 40);
const GUEST: AuthorKey = AuthorKey::Local(1);

/// A Survival authority at `pace` whose machine phase runs (a dedicated server's setting).
fn rig(pace: u8) -> TestHost {
    let mut h = host(pace);
    h.server.simulates_block_machines = true;
    h
}

/// A mill of kind `id` at `cell` placed as a seat places a power block (device and record), by `by`
/// when given (placed bit and recorded author).
fn fit(h: &mut TestHost, cell: Cell, id: block::BlockId, by: Option<&AuthorKey>) {
    h.place_power_block(cell.0, cell.1, cell.2, id, Facing::North);
    if let Some(key) = by {
        h.server.world.set_placed(cell.0, cell.1, cell.2, true);
        h.server.world.record_author(cell.0, cell.1, cell.2, Some(key));
    }
}

/// A latched Lever beside `cell`: the mill reads it as power.
fn power(h: &mut TestHost, cell: Cell) {
    h.place_power_block(cell.0 + 1, cell.1, cell.2, block::LEVER, Facing::North);
    h.toggle_lever(cell.0 + 1, cell.1, cell.2);
}

/// A real chest at `cell` (the block, and its storage as an opened chest has it) holding `slots` (the
/// rest empty). A destination is the live chest BLOCK (T §5), so a fixture that wants one places it.
fn chest_at(h: &mut TestHost, cell: Cell, slots: Vec<Option<ItemStack>>) {
    h.set_block(cell.0, cell.1, cell.2, block::CHEST);
    let mut chest = ChestData::new();
    for (i, s) in slots.into_iter().enumerate() {
        chest.slots[i] = s;
    }
    h.server.world.insert_chest(cell, chest);
}

fn below(cell: Cell) -> Cell {
    (cell.0, cell.1 - 1, cell.2)
}

/// A trunk of `logs` logs of `species` rooted on dirt at `(x, Y, z)`.
fn tree(h: &mut TestHost, x: i32, z: i32, species: WoodSpecies, logs: i32) {
    h.set_block(x, Y - 1, z, block::DIRT);
    for i in 0..logs {
        h.set_block(x, Y + i, z, block::log_block_for(species));
    }
}

fn record(h: &TestHost, cell: Cell) -> Machine {
    h.server.world.places.machines.get(&cell).cloned().expect("a machine record")
}

/// One machine step with the record one step short of its beat.
fn beat(h: &mut TestHost, cell: Cell) {
    let m = h.server.world.places.machines.get_mut(&cell).expect("a record");
    m.timer = works::period_of(m.kind).expect("a period") - MACHINE_BEAT as u32;
    h.tick(4);
}

fn count_of(chest: &ChestData, id: block::BlockId) -> u32 {
    chest
        .slots
        .iter()
        .flatten()
        .filter(|s| matches!(s.item, Item::Block(b) if b == id))
        .map(|s| u32::from(s.count))
        .sum()
}

fn full_stack() -> Option<ItemStack> {
    Some(ItemStack::new_block(block::COBBLESTONE, 64))
}

/// Four saplings of `species` in the mill's reach (to the north of it, off every fixture's trees): the
/// species is in the mill's grove (T §5.2: at least 4 saplings or grown trees), so a beat may fell.
fn grove(h: &mut TestHost, species: WoodSpecies) {
    grove_near(h, MILL, species);
}

/// [`grove`] for the mill at `mill`.
fn grove_near(h: &mut TestHost, mill: Cell, species: WoodSpecies) {
    for i in 0..4 {
        h.set_block(mill.0 - 3 + i, mill.1, mill.2 - 4, block::sapling_block_for(species));
    }
}

/// A powered Sawmill with a chest below it, an oak grove and one oak tree of `logs` logs two blocks away.
fn mill_and_tree(logs: i32) -> TestHost {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
    grove(&mut h, WoodSpecies::Oak);
    tree(&mut h, 42, 40, WoodSpecies::Oak, logs);
    h
}

fn set_free(w: &mut World, c: Cell) {
    let cs = 16;
    let key = (c.0.div_euclid(cs), c.1.div_euclid(cs), c.2.div_euclid(cs));
    let idx = (c.0.rem_euclid(cs) + c.2.rem_euclid(cs) * 16 + c.1.rem_euclid(cs) * 256) as usize;
    w.free_cells.entry(key).or_insert([0; crate::chunk::PLACED_WORDS])[idx / 64] |= 1 << (idx % 64);
}

// ── The cycle and its output ──────────────────────────────────────────

#[test]
fn a_sawmill_fells_the_nearest_grown_tree_into_the_chest_below() {
    let mut h = mill_and_tree(3);
    tree(&mut h, 45, 40, WoodSpecies::Oak, 2); // farther: left standing
    beat(&mut h, MILL);
    for i in 0..3 {
        let c = (42, Y + i, 40);
        assert_eq!(h.get_block(c.0, c.1, c.2), if i == 0 { block::SAPLING_OAK } else { block::AIR }, "{c:?}");
    }
    assert_eq!(h.get_block(45, Y, 40), block::OAK_LOG, "the farther tree stands");
    assert_eq!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::OAK_PLANKS), 12, "4 planks a log");
    let m = record(&h, MILL);
    assert_eq!((m.timer, m.last_output_tick.is_some_and(|t| h.server.tick_counter - t < 4)), (0, true), "stamped by the committed output only");
    assert!(
        h.server.pending_block_changes.iter().any(|c| (c.x, c.y, c.z) == (42, Y, 40) && c.new_block == block::SAPLING_OAK),
        "the replanted cell rides the machine phase's change list"
    );
    assert!(h.server.pending_block_changes.iter().any(|c| (c.x, c.y, c.z) == (42, Y + 2, 40) && c.new_block == block::AIR));
}

/// The tree's leaves are left to the built leaf decay: the felled logs are handed to the pass that owns
/// decay, so the unsupported leaves fall as a hand-felled tree's do.
#[test]
fn a_felled_trees_leaves_are_left_to_leaf_decay() {
    let mut h = mill_and_tree(3);
    h.set_block(42, Y + 3, 40, block::OAK_LEAVES);
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y, 40), block::SAPLING_OAK);
    h.tick(500);
    assert_eq!(h.get_block(42, Y + 3, 40), block::AIR, "the leaf with no log to hold it decayed");
}

#[test]
fn a_mill_outputs_through_one_hopper_into_the_chest_below() {
    let mut h = mill_and_tree(2);
    h.server.world.remove_block_entity(below(MILL));
    h.set_block(MILL.0, Y - 1, MILL.2, block::HOPPER);
    chest_at(&mut h, (MILL.0, Y - 2, MILL.2), vec![]);
    beat(&mut h, MILL);
    assert_eq!(count_of(h.chest_at(40, Y - 2, 40).unwrap(), block::OAK_PLANKS), 8, "through the hopper, into the chest under it");
    assert_eq!(h.get_block(42, Y, 40), block::SAPLING_OAK);

    // Two hoppers, or a hopper over no chest, or a dropper: no destination, nothing happens.
    for build in [0, 1, 2] {
        let mut h = mill_and_tree(2);
        h.server.world.remove_block_entity(below(MILL));
        match build {
            0 => {
                h.set_block(MILL.0, Y - 1, MILL.2, block::HOPPER);
                h.set_block(MILL.0, Y - 2, MILL.2, block::HOPPER);
                chest_at(&mut h, (MILL.0, Y - 3, MILL.2), vec![]);
            }
            1 => h.set_block(MILL.0, Y - 1, MILL.2, block::HOPPER),
            _ => {
                // A dropper with real storage: still no destination (T §5).
                h.set_block(MILL.0, Y - 1, MILL.2, block::DROPPER);
                h.server.world.insert_dispenser(below(MILL), crate::dispenser::DispenserData::new());
            }
        }
        beat(&mut h, MILL);
        assert_eq!(h.get_block(42, Y + 1, 40), block::OAK_LOG, "case {build}: no destination, no felling");
        assert_eq!(record(&h, MILL).last_output_tick, None);
    }
}

#[test]
fn a_mill_with_a_full_chest_idles() {
    let mut h = mill_and_tree(2);
    chest_at(&mut h, below(MILL), vec![full_stack(); 27]);
    let before = h.chest_at(40, Y - 1, 40).unwrap().clone();
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y + 1, 40), block::OAK_LOG, "nothing felled");
    assert_eq!(*h.chest_at(40, Y - 1, 40).unwrap(), before, "nothing written");
    let m = record(&h, MILL);
    assert_eq!((m.timer, m.last_output_tick), (0, None), "the timer reset at the beat all the same; no output was stamped");
    // Room appears: the next beat takes the tree.
    h.server.world.chest_at_mut(below(MILL)).unwrap().slots[0] = None;
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y + 1, 40), block::AIR);
    assert!(record(&h, MILL).last_output_tick.is_some());
}

/// 64 logs (two trunks of 32 side by side, the first rooted) is 256 planks, four stacks of 64.
#[test]
fn a_sixty_four_log_tree_fills_four_stacks_or_is_left_standing() {
    for &species in block::ALL_WOOD_SPECIES {
        let planks = block::planks_block_for(species);
        let partial = |n: u8| Some(ItemStack::new_block(planks, n));
        // (what the chest holds, whether the tree is felled). 23 full slots leave 4 for the rest.
        let cases: [(&str, Vec<Option<ItemStack>>, bool); 3] = [
            ("four empty slots", vec![full_stack(); 23], true),
            ("room in fragments that add up (2 empty + 4 x 32)", {
                let mut v = vec![full_stack(); 21];
                v.extend([partial(32), partial(32), partial(32), partial(32)]);
                v
            }, true),
            ("one plank short (3 empty + 63)", {
                let mut v = vec![full_stack(); 23];
                v.push(partial(1));
                v
            }, false),
        ];
        for (label, slots, felled) in cases {
            let mut h = rig(0);
            fit(&mut h, MILL, block::SAWMILL, None);
            power(&mut h, MILL);
            let mut slots = slots;
            slots.truncate(27);
            chest_at(&mut h, below(MILL), slots);
            grove(&mut h, species);
            tree(&mut h, 42, 40, species, 32);
            for i in 0..32 {
                h.set_block(43, Y + i, 40, block::log_block_for(species));
            }
            let before = h.chest_at(40, Y - 1, 40).unwrap().clone();
            beat(&mut h, MILL);
            let stands = h.get_block(43, Y + 31, 40) == block::log_block_for(species);
            assert_eq!(!stands, felled, "{species:?}, {label}");
            if felled {
                assert_eq!(h.get_block(42, Y, 40), block::sapling_block_for(species), "{species:?}: replanted at the root");
                let planks_in = count_of(h.chest_at(40, Y - 1, 40).unwrap(), planks) - count_of(&before, planks);
                assert_eq!(planks_in, 256, "{species:?}: 4 planks a log, every one a real item");
                assert!(record(&h, MILL).last_output_tick.is_some());
            } else {
                assert_eq!(*h.chest_at(40, Y - 1, 40).unwrap(), before, "{species:?}: nothing written to the chest");
                assert_eq!(h.get_block(42, Y, 40), block::log_block_for(species), "{species:?}: not even the root");
                assert_eq!(record(&h, MILL).last_output_tick, None, "{species:?}: and no stamp");
            }
        }
    }
}

#[test]
fn a_sixty_five_log_tree_is_left_standing() {
    let mut h = mill_and_tree(32);
    for i in 0..32 {
        h.set_block(43, Y + i, 40, block::OAK_LOG);
    }
    h.set_block(44, Y, 40, block::OAK_LOG); // the 65th
    beat(&mut h, MILL);
    assert_eq!(h.get_block(43, Y + 31, 40), block::OAK_LOG);
    assert_eq!(record(&h, MILL).last_output_tick, None);
}

// ── Power and the timer ───────────────────────────────────────────────

#[test]
fn an_unpowered_mill_counts_nothing_in_the_worlds_first_minute() {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    chest_at(&mut h, below(MILL), vec![]);
    tree(&mut h, 42, 40, WoodSpecies::Oak, 2);
    h.server.world.places.machines.get_mut(&MILL).unwrap().timer = 300;
    h.tick(1200);
    let m = record(&h, MILL);
    assert_eq!((m.timer, m.last_output_tick), (300, None), "the timer holds while unpowered: it neither advances nor resets");
    assert_eq!(h.get_block(42, Y + 1, 40), block::OAK_LOG);
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = crate::places_reads::WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], 1200);
    assert_eq!(reads.count_reads(PlaceKey::new(2, 2)).sawmills, 0, "it counts nothing");
    // Power returns: it resumes at once from where it was.
    power(&mut h, MILL);
    h.tick(4);
    assert_eq!(record(&h, MILL).timer, 304);
}

#[test]
fn a_mill_counts_for_24000_ticks_after_its_last_output_whatever_the_clock_says() {
    let m = |t: Option<u64>| Machine { kind: 0, last_output_tick: t, timer: 0, grove: 0 };
    assert!(!works::is_working(&m(None), 5), "a block that never put anything out never counts");
    assert!(works::is_working(&m(Some(1000)), 1000), "the tick of the output itself");
    assert!(works::is_working(&m(Some(1000)), 1000 + 23_999));
    assert!(!works::is_working(&m(Some(1000)), 1000 + 24_000), "24,000 ticks old is lapsed");
    assert!(!works::is_working(&m(Some(1000)), 999), "a stamp ahead of the counter never counts");
    // Through the count: only the world's tick counter is read, not the day clock.
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    h.server.world.places.machines.get_mut(&MILL).unwrap().last_output_tick = Some(500);
    h.server.world_time = 123;
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let at = |tick, memo: &mut crate::bloom::natural::NaturalCache| {
        let reads = crate::places_reads::WorldReads::new(&h.server.world, memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], tick);
        reads.count_reads(PlaceKey::new(2, 2)).sawmills
    };
    assert_eq!(at(500 + 23_999, &mut memo), 1);
    assert_eq!(at(500 + 24_000, &mut memo), 0);
}

#[test]
fn a_mill_in_a_pace_zero_world_works_and_keeps_its_timer_across_a_restart() {
    use super::places_interrupted::{Rig, Site};
    let _root = crate::save::WorldsRootGuard::new("mill-pace0");
    let mut rig = Rig::new(Site::Folder, "mill-pace0");
    rig.world().pace = 0;
    let cell = (10, 64, 10);
    let w = rig.world();
    w.set_block(cell.0, cell.1, cell.2, block::STONE_MILL);
    w.insert_power_device(cell, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::StoneMill, Facing::North));
    w.places.machines.insert(cell, Machine { kind: 1, last_output_tick: Some(777), timer: 52, grove: 0 });
    assert!(crate::places_save::capture(rig.world()).is_some(), "a pace-0 world with a record still writes the field");
    rig.save().expect("the world saves");
    let back = rig.load();
    assert_eq!(
        back.places.machines.get(&cell),
        Some(&Machine { kind: 1, last_output_tick: Some(777), timer: 52, grove: 0 }),
        "the timer and the stamp carry on from the saved values"
    );
    // And a mill at pace 0 works in a live world.
    let mut h = rig_with_pace_zero_mill();
    beat(&mut h, MILL);
    assert!(record(&h, MILL).last_output_tick.is_some(), "it puts out in a world with no turn");
}

fn rig_with_pace_zero_mill() -> TestHost {
    let h = mill_and_tree(2);
    assert_eq!(h.server.world.pace, 0);
    h
}

#[test]
fn a_mill_outside_every_place_works_and_counts_for_none() {
    let mut h = rig(2);
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, (200, Y, 200), &FOUNDER).expect("a Place elsewhere");
    fit(&mut h, MILL, block::SAWMILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
    grove(&mut h, WoodSpecies::Oak);
    tree(&mut h, 42, 40, WoodSpecies::Oak, 2);
    beat(&mut h, MILL);
    assert!(record(&h, MILL).last_output_tick.is_some(), "it works");
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = crate::places_reads::WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], h.server.tick_counter);
    let elsewhere = PlaceKey::new(12, 12);
    assert_eq!(reads.count_reads(elsewhere).sawmills, 0, "and counts for the only Place there is: none");
}

// ── What a mill may fell ──────────────────────────────────────────────

/// A felled-or-not control for each rule: the same rig without the obstacle fells the tree.
fn felled(h: &TestHost) -> bool {
    h.get_block(42, Y + 1, 40) == block::AIR
}

/// A Place round the mill (pace 2, Wood, Stone and Iron plentiful and alive), and, when `log` is set, the
/// middle log of the tree at (42, Y+1, 40) replaced by one a seat places the way the local arm does
/// (`TestHost::place_held`): free where the place gives wood free. Returns whether that log was free.
fn a_place_round_the_mill(h: &mut TestHost, log: bool) -> bool {
    h.server.world.pace = 2;
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, (44, Y, 44), &FOUNDER).expect("a Place");
    let p = h.server.world.places.places.get_mut(&PlaceKey::new(2, 2)).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in 0..3 {
        p.rungs[r] = crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true };
    }
    if !log {
        return false;
    }
    h.set_block(42, Y + 1, 40, block::AIR);
    h.server.players[0].inventory.set_slot(0, Some(ItemStack::new_block(block::OAK_LOG, 2)));
    h.server.players[0].hotbar_slot = 0;
    h.place_held(crate::hands::Hand::Main, (42, Y + 1, 40), &FOUNDER).expect("a log in hand").1
}

#[test]
fn a_sawmill_never_fells_a_player_built_or_free_tree_or_reaches_into_a_plot() {
    type Setup = fn(&mut TestHost);
    let cases: [(&str, Setup, Option<AuthorKey>); 8] = [
        ("control", |_| {}, None),
        ("a Place round a natural tree (a control)", |h| { a_place_round_the_mill(h, false); }, None),
        ("a placed log", |h| h.server.world.set_placed(42, Y + 1, 40, true), None),
        ("a free log (the bit alone)", |h| set_free(&mut h.server.world, (42, Y + 1, 40)), None),
        ("a really placed free log", |h| {
            assert!(a_place_round_the_mill(h, true), "placed free");
            assert!(h.server.world.is_free_cell(42, Y + 1, 40));
        }, None),
        ("any Plot, a mill with no author", |h| {
            crate::plot::register_claim(&mut h.server.world.plots, crate::plot::PlotOwner::LocalPlayer(0), 50, Y, 40);
        }, None),
        ("a Plot that is not the author's", |h| {
            crate::plot::register_claim(&mut h.server.world.plots, crate::plot::PlotOwner::LocalPlayer(1), 50, Y, 40);
        }, Some(FOUNDER)),
        ("a Plot that is the author's own (a control)", |h| {
            crate::plot::register_claim(&mut h.server.world.plots, crate::plot::PlotOwner::LocalPlayer(0), 50, Y, 40);
        }, Some(FOUNDER)),
    ];
    for (label, setup, author) in cases {
        let mut h = mill_and_tree(3);
        if let Some(key) = &author {
            h.server.world.set_placed(MILL.0, MILL.1, MILL.2, true);
            h.server.world.record_author(MILL.0, MILL.1, MILL.2, Some(key));
        }
        setup(&mut h);
        beat(&mut h, MILL);
        let free_to_fell = matches!(label, "control" | "a Place round a natural tree (a control)" | "a Plot that is the author's own (a control)");
        assert_eq!(felled(&h), free_to_fell, "{label}");
        if !free_to_fell {
            assert_eq!(h.get_block(42, Y, 40), block::OAK_LOG, "{label}: a tree is felled whole or not at all");
            assert_eq!(record(&h, MILL).last_output_tick, None, "{label}");
        }
    }
}

#[test]
fn a_sawmill_fells_a_tree_grown_from_a_planted_sapling() {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
    grove(&mut h, WoodSpecies::Birch);
    let at = (42, Y, 40);
    h.set_block(at.0, Y - 1, at.2, block::DIRT);
    // A player plants the sapling: its placed bit is set.
    h.server.world.place_player_block(at.0, at.1, at.2, block::SAPLING_BIRCH);
    assert!(h.server.world.is_placed(at.0, at.1, at.2));
    h.server.world.set_block_light_at(at.0, at.1, at.2, 15);
    let mut grown = Vec::new();
    for k in 1..400u64 {
        grown = crate::growth::advance_saplings(&mut h.server.world, k * crate::growth::CROP_GROWTH_TICKS_PER_STAGE, 7, vec![at]);
        if !grown.is_empty() {
            break;
        }
    }
    assert!(!grown.is_empty(), "the roll lands");
    assert_eq!(h.get_block(at.0, at.1, at.2), block::BIRCH_LOG, "a birch trunk grew");
    for &(x, y, z) in &grown {
        assert!(!h.server.world.is_placed(x, y, z), "({x},{y},{z}) is natural, whoever planted the sapling");
        assert!(!h.server.world.is_free_cell(x, y, z));
    }
    beat(&mut h, MILL);
    assert_eq!(h.get_block(at.0, at.1, at.2), block::SAPLING_BIRCH, "the mill felled it and replanted");
    assert!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::BIRCH_PLANKS) >= 4);
}

#[test]
fn growth_clears_the_free_bit_the_placed_bit_and_the_author_of_every_cell_it_writes() {
    let mut w = World::new();
    let at = (3, 21, 3);
    for x in -2..=8 {
        for z in -2..=8 {
            w.set_block(x, 20, z, block::GRASS);
        }
    }
    w.place_player_block_as(at.0, at.1, at.2, block::SAPLING_OAK, Some(&FOUNDER));
    set_free(&mut w, at);
    // Stale provenance on cells the tree will write that are not its root: the second trunk cell and the
    // cell above it (left by something that was there and went, as a free or placed bit can outlive its block).
    let stale = [(at.0, at.1 + 1, at.2), (at.0, at.1 + 2, at.2)];
    for &(x, y, z) in &stale {
        w.set_placed(x, y, z, true);
        w.record_author(x, y, z, Some(&FOUNDER));
        set_free(&mut w, (x, y, z));
    }
    w.set_block_light_at(at.0, at.1, at.2, 15);
    assert!(w.is_free_cell(at.0, at.1, at.2) && w.is_placed(at.0, at.1, at.2));
    let mut grown = Vec::new();
    for k in 1..400u64 {
        grown = crate::growth::advance_saplings(&mut w, k * crate::growth::CROP_GROWTH_TICKS_PER_STAGE, 7, vec![at]);
        if !grown.is_empty() {
            break;
        }
    }
    assert!(block::is_any_log_block(w.get_block(at.0, at.1, at.2)));
    assert!(!w.is_placed(at.0, at.1, at.2) && !w.is_free_cell(at.0, at.1, at.2));
    assert!(w.author_at(at.0, at.1, at.2).is_none());
    for &(x, y, z) in &stale {
        assert!(grown.contains(&(x, y, z)), "the tree writes ({x},{y},{z})");
        assert!(
            !w.is_placed(x, y, z) && !w.is_free_cell(x, y, z) && w.author_at(x, y, z).is_none(),
            "({x},{y},{z}): a non-root cell the growth writes is cleaned too"
        );
    }
    assert!(w.free_cells.is_empty(), "the emptied mask is dropped with its chunk entry");
}

#[test]
fn a_mill_never_reaches_across_a_place_edge() {
    // Place A's Hearth is at (40, 64, 40): its footprint is columns -2 to 6, so x runs to 111 and the
    // next column (112) is outside every Place.
    let setups = |mill: Cell, root_x: i32| {
        let mut h = rig(2);
        lived_days(&mut h.server.world, 4);
        place_hearth(&mut h.server.world, (40, Y, 40), &FOUNDER).expect("A");
        fit(&mut h, mill, block::SAWMILL, None);
        power(&mut h, mill);
        chest_at(&mut h, below(mill), vec![]);
        grove_near(&mut h, mill, WoodSpecies::Oak);
        tree(&mut h, root_x, mill.2, WoodSpecies::Oak, 3);
        h
    };
    let fells = |h: &mut TestHost, mill: Cell, root_x: i32| {
        beat(h, mill);
        h.get_block(root_x, Y + 1, mill.2) == block::AIR
    };
    // Inside A, tree inside A: the control.
    let mut h = setups((108, Y, 40), 106);
    assert!(fells(&mut h, (108, Y, 40), 106), "the same Place: felled");
    // A mill in A, a tree five blocks away across the edge (outside every Place): left standing.
    let mut h = setups((108, Y, 40), 113);
    assert!(!fells(&mut h, (108, Y, 40), 113), "a mill in a Place never fells outside it");
    // A mill outside every Place, a tree across the edge in A: left standing.
    let mut h = setups((116, Y, 40), 110);
    assert!(!fells(&mut h, (116, Y, 40), 110), "a mill outside every Place never fells inside one");
    // Outside and outside: none matches none.
    let mut h = setups((116, Y, 40), 119);
    assert!(fells(&mut h, (116, Y, 40), 119), "no Place matches no Place");
    // Two Places side by side: a mill in A fells nothing in B.
    let mut h = setups((108, Y, 40), 113);
    place_hearth(&mut h.server.world, (184, Y, 40), &GUEST).expect("B");
    h.set_block(113, Y - 1, 40, block::DIRT);
    assert!(!fells(&mut h, (108, Y, 40), 113), "nor into the Place next door");
}

/// A Place whose Hearth is broken is Removed and counts as no Place; a village is a Place whether or
/// not it has a hearth, so it matches itself and nothing else.
#[test]
fn a_removed_place_is_no_place_and_a_hearthless_village_is_one() {
    // Removed: a mill and a tree both under the old footprint, and a tree outside it, all match none.
    let mut h = rig(2);
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, (40, Y, 40), &FOUNDER).expect("A");
    super::places::break_hearth(&mut h.server.world, (40, Y, 40), Some(&FOUNDER), false).expect("broken");
    assert!(h.server.world.places.places.values().all(|p| p.removed()));
    fit(&mut h, (108, Y, 40), block::SAWMILL, None);
    power(&mut h, (108, Y, 40));
    chest_at(&mut h, below((108, Y, 40)), vec![]);
    grove_near(&mut h, (108, Y, 40), WoodSpecies::Oak);
    tree(&mut h, 113, 40, WoodSpecies::Oak, 3); // outside the old footprint
    beat(&mut h, (108, Y, 40));
    assert_eq!(h.get_block(113, Y + 1, 40), block::AIR, "a Removed Place is no Place: it matches the open land beyond it");

    // A village with no hearth: inside it, felled; across its edge, not.
    let mut h = rig(2);
    h.server.world.village_anchors.insert((0, 0), [400, 64, 400]);
    h.server.world.make_village_places();
    let village = PlaceKey::new(25, 25);
    assert_eq!(h.server.world.places.places[&village].hearth, None);
    let mill = (404, Y, 404);
    fit(&mut h, mill, block::SAWMILL, None);
    power(&mut h, mill);
    chest_at(&mut h, below(mill), vec![]);
    grove_near(&mut h, mill, WoodSpecies::Oak);
    tree(&mut h, 408, 404, WoodSpecies::Oak, 3);
    beat(&mut h, mill);
    assert_eq!(h.get_block(408, Y + 1, 404), block::AIR, "a hearthless village matches itself");
    // Across the village's edge (its footprint ends at x = 336): a mill inside, a tree outside.
    let edge = (340, Y, 404);
    fit(&mut h, edge, block::SAWMILL, None);
    power(&mut h, edge);
    chest_at(&mut h, below(edge), vec![]);
    grove_near(&mut h, edge, WoodSpecies::Oak);
    tree(&mut h, 334, 404, WoodSpecies::Oak, 3);
    beat(&mut h, edge);
    assert_eq!(h.get_block(334, Y + 1, 404), block::OAK_LOG, "a village's mill never reaches outside it");
}

#[test]
fn a_mill_records_its_grove_at_each_beat_and_two_mills_over_one_wood_count_one_species() {
    let mut h = rig(2);
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, (36, Y, 36), &FOUNDER).expect("a Place");
    let mills = [(40, Y, 40), (44, Y, 40)];
    for m in mills {
        fit(&mut h, m, block::SAWMILL, None);
        power(&mut h, m);
    }
    // Four oak saplings in reach of both, and three birch (not enough).
    for i in 0..4 {
        h.set_block(42, Y, 36 + i, block::SAPLING_OAK);
    }
    for i in 0..3 {
        h.set_block(42, Y + 1, 36 + i, block::SAPLING_BIRCH);
    }
    for m in mills {
        beat(&mut h, m);
        assert_eq!(record(&h, m).grove, 0b1, "oak only: bit 0 of ALL_WOOD_SPECIES, recorded at the beat (no tree, no output)");
    }
    // Give both a working stamp, as an output would.
    let now = h.server.tick_counter;
    for m in mills {
        h.server.world.places.machines.get_mut(&m).unwrap().last_output_tick = Some(now);
    }
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = crate::places_reads::WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], now);
    let counted = reads.count_reads(PlaceKey::new(2, 2));
    assert_eq!((counted.sawmills, counted.grove_mask), (2, 0b1), "two working mills, the grove ORed");
    let (cap, gaps) = capacity::count(&[], &counted);
    assert_eq!(cap[1], 2 * 2 + 1, "two mills over one oak wood give a grove term of 1, not 2");
    assert_eq!((gaps.working[1], gaps.grove), (2, 1));
}

fn above(cell: Cell) -> Cell {
    (cell.0, cell.1 + 1, cell.2)
}

/// A powered Stone Mill on natural stone, the way a seat can place one (T §5.3), with `Y - 1` natural stone.
fn stone_mill_on_stone() -> TestHost {
    let mut h = rig(0);
    h.set_block(MILL.0, Y - 1, MILL.2, block::STONE);
    fit(&mut h, MILL, block::STONE_MILL, None);
    power(&mut h, MILL);
    h
}

/// T §5, §5.3 [D] (S3, review of C2): a Stone Mill stands on natural stone, so its destination is the chest
/// directly ABOVE it.
#[test]
fn a_stone_mill_puts_out_one_cobblestone_every_hundred_ticks() {
    let mut h = stone_mill_on_stone();
    assert!(works::stone_mill_stands_on_natural_stone(&h.server.world, MILL), "the placement rule holds here");
    chest_at(&mut h, above(MILL), vec![]);
    h.tick(96);
    assert_eq!(record(&h, MILL).last_output_tick, None, "not yet");
    h.tick(8);
    assert_eq!(count_of(h.chest_at(40, Y + 1, 40).unwrap(), block::COBBLESTONE), 1);
    assert!(record(&h, MILL).last_output_tick.is_some());
    h.tick(100);
    assert_eq!(count_of(h.chest_at(40, Y + 1, 40).unwrap(), block::COBBLESTONE), 2, "every hundred ticks");
    assert_eq!(h.get_block(MILL.0, Y - 1, MILL.2), block::STONE, "the stone under it is not consumed");
}

/// [D] (S3, review of C2, 2026-11-18): the placement rule is asked on every production cycle, before
/// output is staged. A powered Stone Mill with a chest above it whose natural stone is mined away makes
/// nothing, and placed stone put back under it is no support either.
#[test]
fn a_stone_mill_makes_nothing_while_it_does_not_stand_on_natural_stone() {
    let mut h = stone_mill_on_stone();
    chest_at(&mut h, above(MILL), vec![]);
    let cobble = |h: &TestHost| count_of(h.chest_at(40, Y + 1, 40).unwrap(), block::COBBLESTONE);
    h.tick(104);
    assert_eq!(cobble(&h), 1, "control: on natural stone it works");
    // The stone under it is mined away; the chest is still above it and the lever still on.
    h.set_block(MILL.0, Y - 1, MILL.2, block::AIR);
    assert!(!works::stone_mill_stands_on_natural_stone(&h.server.world, MILL));
    h.tick(250);
    assert_eq!(cobble(&h), 1, "no stone under it: no cobblestone over two and a half cycles");
    // Placed stone put back is not natural stone.
    h.server.world.place_player_block(MILL.0, Y - 1, MILL.2, block::STONE);
    h.tick(250);
    assert_eq!(cobble(&h), 1, "placed stone does not feed it either");
}

#[test]
fn a_stone_mill_with_a_full_chest_on_top_idles_and_a_chest_below_is_never_its_destination() {
    let mut h = stone_mill_on_stone();
    chest_at(&mut h, above(MILL), vec![full_stack(); 27]);
    let before = h.chest_at(40, Y + 1, 40).unwrap().clone();
    h.tick(200);
    assert_eq!(*h.chest_at(40, Y + 1, 40).unwrap(), before, "a full chest on top takes nothing");
    assert_eq!(record(&h, MILL).last_output_tick, None);
    // A chest below it (by a direct write: the placement rule keeps one off natural stone) is no destination.
    let mut h = stone_mill_on_stone();
    chest_at(&mut h, below(MILL), vec![]);
    h.tick(200);
    assert_eq!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::COBBLESTONE), 0, "never the chest below");
    assert_eq!(record(&h, MILL).last_output_tick, None);
    // And a Sawmill never fills a chest above it.
    let mut h = mill_and_tree(2);
    h.server.world.remove_block_entity(below(MILL));
    h.set_block(MILL.0, Y - 1, MILL.2, block::STONE);
    chest_at(&mut h, above(MILL), vec![]);
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y + 1, 40), block::OAK_LOG, "a Sawmill's destination is below it: nothing felled");
    assert_eq!(count_of(h.chest_at(40, Y + 1, 40).unwrap(), block::OAK_PLANKS), 0);
}

// ── The destination is the live chest block (T §5) ────────────────────

/// A chest nobody has opened has no `ChestData`; the mill stages into a fresh chest of its tier's size and
/// installs it when the whole output fits. Every chest tier and a Commons Shelf are destinations.
#[test]
fn a_mill_fills_a_chest_nobody_has_opened_and_a_shelf() {
    use crate::chest::ChestTier;
    for tier in [ChestTier::Wood, ChestTier::Copper, ChestTier::Iron, ChestTier::Diamond, ChestTier::Satori, ChestTier::Shelf] {
        let mut h = mill_and_tree(2);
        h.server.world.remove_block_entity(below(MILL));
        h.set_block(MILL.0, Y - 1, MILL.2, tier.block_id());
        assert!(h.chest_at(40, Y - 1, 40).is_none(), "{tier:?}: never opened, so no storage");
        beat(&mut h, MILL);
        assert_eq!(h.get_block(42, Y + 1, 40), block::AIR, "{tier:?}: the tree was felled");
        let chest = h.chest_at(40, Y - 1, 40).expect("the chest was installed");
        assert_eq!((chest.tier, chest.slots.len()), (tier, tier.slots()), "{tier:?}: a fresh chest of its tier's size");
        assert_eq!(count_of(chest, block::OAK_PLANKS), 8, "{tier:?}");
    }
    // A Stone Mill fills an unopened chest above it.
    let mut h = stone_mill_on_stone();
    h.set_block(MILL.0, Y + 1, MILL.2, block::CHEST);
    h.tick(104);
    assert_eq!(count_of(h.chest_at(40, Y + 1, 40).expect("installed"), block::COBBLESTONE), 1);
    // And one through a hopper, which has none either.
    let mut h = mill_and_tree(2);
    h.server.world.remove_block_entity(below(MILL));
    h.set_block(MILL.0, Y - 1, MILL.2, block::HOPPER);
    h.set_block(MILL.0, Y - 2, MILL.2, block::CHEST);
    beat(&mut h, MILL);
    assert_eq!(count_of(h.chest_at(40, Y - 2, 40).expect("installed"), block::OAK_PLANKS), 8);
}

#[test]
fn a_mill_filling_a_shelf_records_no_gave_deed() {
    let mut h = mill_and_tree(2);
    let world = &mut h.server.world;
    world.pace = 2;
    place_hearth(world, (36, Y, 40), &FOUNDER).expect("a Place");
    world.record_author(MILL.0, MILL.1, MILL.2, Some(&FOUNDER));
    world.remove_block_entity(below(MILL));
    h.set_block(MILL.0, Y - 1, MILL.2, block::COMMONS_SHELF);
    beat(&mut h, MILL);
    let chest = h.chest_at(MILL.0, Y - 1, MILL.2).expect("the mill filled the Shelf");
    assert_eq!(count_of(chest, block::OAK_PLANKS), 8);
    for place in h.server.world.places.places.values() {
        assert!(place.pending.values().all(|row| row.gave_net == 0));
    }
}

/// Storage left at a cell whose block is no longer a chest is never a destination.
#[test]
fn storage_at_a_cell_that_holds_no_chest_is_never_a_destination() {
    for block_there in [block::AIR, block::STONE, block::OAK_PLANKS] {
        let mut h = mill_and_tree(2);
        h.set_block(MILL.0, Y - 1, MILL.2, block_there);
        h.server.world.insert_chest(below(MILL), ChestData::new());
        beat(&mut h, MILL);
        assert_eq!(h.get_block(42, Y + 1, 40), block::OAK_LOG, "block {block_there}: nothing felled");
        assert_eq!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::OAK_PLANKS), 0, "block {block_there}: nothing written");
        assert_eq!(record(&h, MILL).last_output_tick, None);
    }
}

// ── The grove (T §5.2) ────────────────────────────────────────────────

/// "A mill with no grove idles": a lone oak with no other tree or sapling in reach is not felled, the
/// grove is recorded as empty, and nothing is staged.
#[test]
fn a_sawmill_with_no_grove_idles() {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
    tree(&mut h, 42, 40, WoodSpecies::Oak, 3);
    let before = h.chest_at(40, Y - 1, 40).unwrap().clone();
    // A saved grove from earlier beats (oak and spruce): the idle beat must clear it, not keep it (an early
    // return before the grove is recorded would leave a stale non-zero value that still counts).
    h.server.world.places.machines.get_mut(&MILL).unwrap().grove = 0b101;
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y, 40), block::OAK_LOG, "the lone oak stands");
    assert_eq!(*h.chest_at(40, Y - 1, 40).unwrap(), before);
    let m = record(&h, MILL);
    assert_eq!((m.grove, m.last_output_tick, m.timer), (0, None, 0), "the grove was recorded, empty; no output; the beat reset the timer");
    // Control: three more oaks in reach make four, and the nearest is taken.
    for (x, z) in [(44, 44), (36, 44), (44, 36)] {
        tree(&mut h, x, z, WoodSpecies::Oak, 1);
    }
    beat(&mut h, MILL);
    assert_eq!(record(&h, MILL).grove, 0b1);
    assert_eq!(h.get_block(42, Y, 40), block::SAPLING_OAK, "four grown trees make an oak grove");
}

/// A 2 x 2 Dark Oak is ONE tree, not four: it counts once towards the 4, and is felled whole in one beat.
#[test]
fn a_two_by_two_dark_oak_is_one_tree() {
    let dark = |h: &mut TestHost, height: i32| {
        for (x, z) in [(42, 40), (43, 40), (42, 41), (43, 41)] {
            h.set_block(x, Y - 1, z, block::DIRT);
            for i in 0..height {
                h.set_block(x, Y + i, z, block::DARK_OAK_LOG);
            }
        }
    };
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
    dark(&mut h, 2);
    // Two saplings and the 2 x 2 trunk: three, not six.
    for i in 0..2 {
        h.set_block(MILL.0 - 3 + i, Y, MILL.2 - 4, block::SAPLING_DARK_OAK);
    }
    let sight = crate::places::grove::look(&h.server.world, MILL);
    assert_eq!(sight.trees.len(), 1, "four grounded logs are one connected tree");
    assert_eq!(sight.trees[0].cells.len(), 8);
    assert_eq!(sight.grove, 0, "three is short of four");
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y, 40), block::DARK_OAK_LOG, "it idles");
    // One more sapling makes four: the whole trunk is felled in one beat.
    h.set_block(MILL.0 + 1, Y, MILL.2 - 4, block::SAPLING_DARK_OAK);
    beat(&mut h, MILL);
    assert_eq!(record(&h, MILL).grove, 1 << 5, "Dark Oak is bit 5");
    for (x, z) in [(42, 40), (43, 40), (42, 41), (43, 41)] {
        assert_eq!(h.get_block(x, Y + 1, z), block::AIR, "({x},{z}) felled with the rest");
    }
    assert_eq!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::DARK_OAK_PLANKS), 32, "8 logs, 4 planks each");
}

// ── Leaf decay a mill sets off obeys the mill's rules (T §5.2) ────────

#[test]
fn a_felled_trees_placed_leaf_and_a_leaf_across_a_place_edge_survive_the_decay() {
    let mut h = mill_and_tree(3);
    h.set_block(42, Y + 3, 40, block::OAK_LEAVES); // natural: decays
    h.set_block(41, Y + 3, 40, block::OAK_LEAVES);
    h.server.world.set_placed(41, Y + 3, 40, true); // a decorative leaf a player placed against the trunk
    h.set_block(43, Y + 3, 40, block::OAK_LEAVES);
    set_free(&mut h.server.world, (43, Y + 3, 40)); // and a free one
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y, 40), block::SAPLING_OAK, "felled");
    h.tick(600);
    assert_eq!(h.get_block(42, Y + 3, 40), block::AIR, "the natural leaf with no log to hold it decayed");
    assert_eq!(h.get_block(41, Y + 3, 40), block::OAK_LEAVES, "the placed leaf survives");
    assert_eq!(h.get_block(43, Y + 3, 40), block::OAK_LEAVES, "and so does the free one");

    // The rules are asked again when the leaf is removed: a natural leaf queued by the felling that a player
    // replaces with a placed one before it decays stays.
    let mut h = mill_and_tree(3);
    h.set_block(42, Y + 3, 40, block::OAK_LEAVES);
    beat(&mut h, MILL);
    assert_eq!(h.get_block(42, Y, 40), block::SAPLING_OAK, "felled");
    h.tick(8); // the leaf is queued and scheduled (the delay is at least 27 ticks), not yet gone
    assert_eq!(h.get_block(42, Y + 3, 40), block::OAK_LEAVES);
    h.server.world.set_placed(42, Y + 3, 40, true);
    h.tick(600);
    assert_eq!(h.get_block(42, Y + 3, 40), block::OAK_LEAVES, "a leaf that stopped being natural while queued is left alone");

    // A canopy leaf across a Place edge: the mill is in Place A (its footprint ends at x = 111), the trunk
    // is in A, one leaf is in A and one is outside every Place.
    let mut h = rig(2);
    lived_days(&mut h.server.world, 4);
    place_hearth(&mut h.server.world, (40, Y, 40), &FOUNDER).expect("A");
    let mill = (108, Y, 40);
    fit(&mut h, mill, block::SAWMILL, None);
    power(&mut h, mill);
    chest_at(&mut h, below(mill), vec![]);
    grove_near(&mut h, mill, WoodSpecies::Oak);
    tree(&mut h, 109, 40, WoodSpecies::Oak, 3);
    h.set_block(110, Y + 3, 40, block::OAK_LEAVES); // in A
    h.set_block(112, Y + 3, 40, block::OAK_LEAVES); // across the edge
    beat(&mut h, mill);
    assert_eq!(h.get_block(109, Y, 40), block::SAPLING_OAK, "felled");
    h.tick(600);
    assert_eq!(h.get_block(110, Y + 3, 40), block::AIR, "the leaf in the mill's Place decayed");
    assert_eq!(h.get_block(112, Y + 3, 40), block::OAK_LEAVES, "the leaf across the Place's edge is left alone");
}

// ── Records follow the block ──────────────────────────────────────────

#[test]
fn a_filled_over_mill_leaves_no_record() {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    h.server.world.places.machines.get_mut(&MILL).unwrap().timer = 40;
    let mut changed = Vec::new();
    crate::worldedit::region_set(&mut h.server.world, [39, Y, 39], [41, Y, 41], block::STONE, &mut changed);
    assert!(h.server.world.places.machines.is_empty(), "the record went with the block");
    assert!(h.server.world.power_device_at(MILL).is_none(), "and the device");
    // The same write over a Sawmill with a Stone Mill: the old record goes, a fresh one of the new kind is made.
    fit(&mut h, MILL, block::SAWMILL, None);
    h.server.world.places.machines.get_mut(&MILL).unwrap().timer = 40;
    crate::worldedit::write_cell(&mut h.server.world, [MILL.0, MILL.1, MILL.2], block::STONE_MILL, &mut changed);
    assert_eq!(record(&h, MILL), works::fresh(works::STONE_MILL_KIND));
    // And a route that tells nobody: the machine step sweeps the orphan, and no count sees it first.
    h.server.world.set_block(MILL.0, MILL.1, MILL.2, block::AIR);
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    h.server.world.places.machines.get_mut(&MILL).unwrap().last_output_tick = Some(1);
    let reads = crate::places_reads::WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], 2);
    assert_eq!(reads.count_reads(PlaceKey::new(2, 2)).stone_mills, 0, "an orphan never counts, even before a sweep");
    h.tick(4);
    assert!(h.server.world.places.machines.is_empty(), "the machine step dropped it");
}

/// Review of C2 (operator writes and the harness): a cell outside the world's height is rejected before any
/// side effect, a write of the block that already stands keeps device and record, and the harness's placement
/// of the same kind keeps both too.
#[test]
fn an_operator_write_rejects_a_cell_off_the_world_and_a_same_kind_write_changes_nothing() {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    h.server.world.places.machines.get_mut(&MILL).unwrap().timer = 40;
    let mut changed = Vec::new();
    // Above the ceiling and below the floor: nothing is written, made or notified.
    for y in [crate::world::WORLD_HEIGHT, crate::world::WORLD_HEIGHT + 40, -1] {
        assert!(!crate::worldedit::write_cell(&mut h.server.world, [MILL.0, y, MILL.2], block::SAWMILL, &mut changed), "y {y}");
        assert!(!h.server.world.places.machines.contains_key(&(MILL.0, y, MILL.2)), "y {y}: no record");
        assert!(h.server.world.power_device_at((MILL.0, y, MILL.2)).is_none(), "y {y}: no device");
    }
    assert!(changed.is_empty());
    assert_eq!(h.server.world.places.machines.len(), 1);
    // The block already there: the write returns early and the cell keeps its device and its record.
    let mut dev = h.server.world.power_device_at(MILL).unwrap().clone();
    dev.charge = 7;
    h.server.world.insert_power_device(MILL, dev);
    assert!(!crate::worldedit::write_cell(&mut h.server.world, [MILL.0, MILL.1, MILL.2], block::SAWMILL, &mut changed));
    assert_eq!(h.server.world.power_device_at(MILL).map(|d| d.charge), Some(7), "the device is kept");
    assert_eq!(record(&h, MILL).timer, 40, "and the record");
    // The harness's same-kind placement keeps both as the real arms do (the device follows a kind change).
    h.place_power_block(MILL.0, MILL.1, MILL.2, block::SAWMILL, Facing::North);
    assert_eq!(h.server.world.power_device_at(MILL).map(|d| d.charge), Some(7), "the harness keeps the device");
    assert_eq!(record(&h, MILL).timer, 40, "and the record");
    h.place_power_block(MILL.0, MILL.1, MILL.2, block::STONE_MILL, Facing::North);
    assert_eq!(h.server.world.power_device_at(MILL).map(|d| (d.kind, d.charge)), Some((crate::power::PowerDeviceKind::StoneMill, 0)), "a kind change makes a fresh device");
    assert_eq!(record(&h, MILL), works::fresh(works::STONE_MILL_KIND), "and a fresh record");
}

#[test]
fn a_same_kind_replace_keeps_the_record_and_a_kind_change_makes_a_fresh_one() {
    let mut w = World::new();
    let cell = (5, Y, 5);
    works::follow_block(&mut w, cell, block::AIR, block::SAWMILL);
    w.places.machines.get_mut(&cell).unwrap().timer = 77;
    works::follow_block(&mut w, cell, block::SAWMILL, block::SAWMILL);
    assert_eq!(w.places.machines[&cell].timer, 77, "a same-kind re-place keeps it");
    works::follow_block(&mut w, cell, block::SAWMILL, block::STONE_MILL);
    assert_eq!(w.places.machines[&cell], works::fresh(works::STONE_MILL_KIND));
    works::follow_block(&mut w, cell, block::STONE_MILL, block::AIR);
    assert!(w.places.machines.is_empty());
}

// ── The restore ───────────────────────────────────────────────────────

fn restored(world: &mut World) {
    works::restore(world, 0);
}

#[test]
fn the_restore_drops_a_stale_record_and_keeps_a_matching_device_and_makes_a_fresh_record() {
    let mut w = World::new();
    let (a, b, c, d) = ((1, Y, 1), (3, Y, 1), (5, Y, 1), (7, Y, 1));
    // A stale Sawmill record at a Stone Mill with its matching device: the record goes, the device stays,
    // and the Stone Mill gets a fresh record.
    w.set_block(a.0, a.1, a.2, block::STONE_MILL);
    // The saved device carries non-default state: a restore that rebuilt it from defaults would lose it.
    let mut saved = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::StoneMill, Facing::East);
    saved.on = true;
    saved.charge = 9;
    w.insert_power_device(a, saved.clone());
    w.places.machines.insert(a, Machine { kind: 0, last_output_tick: Some(9), timer: 5, grove: 3 });
    // A record over bare air with a stray Works device: both go.
    w.set_block(b.0, b.1, b.2, block::STONE);
    w.insert_power_device(b, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, Facing::North));
    w.places.machines.insert(b, works::fresh(0));
    // A Sawmill with no record and no device gets both.
    w.set_block(c.0, c.1, c.2, block::SAWMILL);
    // A Sawmill with a record keeps it untouched.
    w.set_block(d.0, d.1, d.2, block::SAWMILL);
    w.places.machines.insert(d, Machine { kind: 0, last_output_tick: Some(4), timer: 6, grove: 1 });
    restored(&mut w);
    assert_eq!(w.places.machines[&a], works::fresh(works::STONE_MILL_KIND), "the stale record went; the Stone Mill's is fresh");
    assert_eq!(format!("{:?}", w.power_device_at(a)), format!("{:?}", Some(&saved)), "its device stayed, with the state it was saved with");
    assert!(!w.places.machines.contains_key(&b), "the stale record went");
    assert!(w.power_device_at(b).is_none(), "and a Works device the cell's block does not call for");
    assert_eq!(w.places.machines[&c], works::fresh(works::SAWMILL_KIND));
    assert_eq!(w.power_device_at(c).map(|x| x.kind), Some(crate::power::PowerDeviceKind::Sawmill), "a device where it had none");
    assert_eq!(w.places.machines[&d], Machine { kind: 0, last_output_tick: Some(4), timer: 6, grove: 1 });
}

#[test]
fn a_save_with_no_places_field_still_gives_its_works_blocks_records() {
    use super::places_interrupted::{Rig, Site};
    let _root = crate::save::WorldsRootGuard::new("mill-nofield");
    let mut rig = Rig::new(Site::Folder, "mill-nofield");
    rig.world().pace = 0;
    let cell = (10, 64, 10);
    rig.world().set_block(cell.0, cell.1, cell.2, block::SAWMILL);
    rig.save().expect("saves");
    let back = rig.load();
    assert_eq!(back.places.machines.get(&cell), Some(&works::fresh(0)), "a Works block with no record gets a fresh one");
    assert_eq!(back.power_device_at(cell).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Sawmill));
}

/// T §11.2, the machine row: at every restore a power device whose kind does not fit the block now at its
/// cell is dropped, then a power block with no device gets a fresh one. Only a cell whose column is in memory
/// is judged.
#[test]
fn the_restore_checks_every_device_against_its_block() {
    use crate::power::{PowerDeviceData, PowerDeviceKind};
    let mut w = World::new();
    let (wrong, fine, bare, away) = ((1, Y, 1), (3, Y, 1), (5, Y, 1), (500, Y, 500));
    // A lamp's device under a Sawmill: dropped, and the Sawmill gets its own, with a record.
    w.set_block(wrong.0, wrong.1, wrong.2, block::SAWMILL);
    w.insert_power_device(wrong, PowerDeviceData::new(PowerDeviceKind::ElectricLamp, Facing::North));
    // A lit lamp with its (non-default) device: kept as it is.
    w.set_block(fine.0, fine.1, fine.2, block::ELECTRIC_LAMP_LIT);
    let mut lamp = PowerDeviceData::new(PowerDeviceKind::ElectricLamp, Facing::West);
    lamp.on = true;
    w.insert_power_device(fine, lamp.clone());
    // A lever with no device at all: a fresh one of its kind, facing from its meta.
    w.set_block(bare.0, bare.1, bare.2, block::LEVER);
    w.set_meta(bare, crate::meta::with_facing(0, Facing::South));
    // A device in a column that is not loaded: left as it is, though no block stands under it.
    let far = PowerDeviceData::new(PowerDeviceKind::Battery, Facing::North);
    w.insert_power_device(away, far.clone());
    assert!(!w.is_column_present_at(away.0, away.2));
    restored(&mut w);
    assert_eq!(w.power_device_at(wrong).map(|d| d.kind), Some(PowerDeviceKind::Sawmill), "the Sawmill's own device, no lamp");
    assert_eq!(w.places.machines.get(&wrong), Some(&works::fresh(works::SAWMILL_KIND)), "and its record");
    assert_eq!(format!("{:?}", w.power_device_at(fine)), format!("{:?}", Some(&lamp)), "a fitting device is untouched");
    let made = w.power_device_at(bare).expect("a fresh device");
    assert_eq!((made.kind, made.facing, made.on), (PowerDeviceKind::Lever, Facing::South, false));
    assert_eq!(format!("{:?}", w.power_device_at(away)), format!("{:?}", Some(&far)), "a device in an unloaded column is left as it is");
}

/// T §11.2, "Interrupted saves": the chunk holds a Sawmill the player placed after the last whole save, and
/// `world.dat` still holds the Electric Lamp that stood there. The restore keeps the Sawmill's device and a
/// fresh record, and no lamp, so a power update cannot turn the Sawmill back into a lamp.
#[test]
fn an_interrupted_save_that_leaves_a_sawmill_over_a_lamps_device_loads_a_sawmill() {
    use super::places_interrupted::{Rig, SITES};
    let _root = crate::save::WorldsRootGuard::new("mill-cut-lamp");
    for site in SITES {
        let mut rig = Rig::new(site, "mill-cut-lamp");
        let cell = (402, 64, 400);
        rig.world().pace = 0;
        rig.world().set_block(cell.0, cell.1, cell.2, block::ELECTRIC_LAMP);
        rig.world().insert_power_device(cell, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::ElectricLamp, Facing::North));
        rig.save().expect("the first save is whole");
        // The lamp is broken and a Sawmill placed in its cell, as the arms do.
        rig.world().block_entities.remove(&cell);
        rig.world().set_block(cell.0, cell.1, cell.2, block::SAWMILL);
        rig.world().insert_power_device(cell, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, Facing::North));
        works::follow_block(rig.world(), cell, block::ELECTRIC_LAMP, block::SAWMILL);
        // Killed after the chunk files, before world.dat: the new chunk under the old record.
        rig.save_cut_after(1);
        let mut w = rig.load();
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::SAWMILL, "{site:?}: the new chunk came back");
        assert_eq!(w.power_device_at(cell).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Sawmill), "{site:?}: a Sawmill device, no lamp");
        assert_eq!(w.places.machines.get(&cell), Some(&works::fresh(works::SAWMILL_KIND)), "{site:?}: and a record");
        // A power update does not turn it back into a lamp.
        for now in 1..4 {
            crate::power::power_tick(&mut w, now, &[], crate::wind::WindSample::CALM, &crate::block::BlockRegistry::new());
        }
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::SAWMILL, "{site:?}: still a Sawmill after a power tick");
    }
}

/// [D] (S3, review of C2, 2026-11-18): the restore reconciles every device against its block FIRST and seeds
/// power once from the devices that survived, so a device the check drops is never enqueued. The chunk holds
/// stone where a lamp stood and `world.dat` still holds the lamp's device; a lever elsewhere is the survivor
/// that proves power was seeded at all.
#[test]
fn the_restore_seeds_power_once_from_the_devices_that_survive_the_check() {
    use super::places_interrupted::{Rig, SITES};
    let _root = crate::save::WorldsRootGuard::new("mill-cut-seed");
    for site in SITES {
        let mut rig = Rig::new(site, "mill-cut-seed");
        let (stale, survivor) = ((402, 64, 400), (410, 64, 400));
        rig.world().pace = 0;
        rig.world().set_block(stale.0, stale.1, stale.2, block::ELECTRIC_LAMP);
        rig.world().insert_power_device(stale, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::ElectricLamp, Facing::North));
        rig.world().set_block(survivor.0, survivor.1, survivor.2, block::LEVER);
        rig.world().insert_power_device(survivor, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, Facing::North));
        rig.save().expect("the first save is whole");
        // The lamp is broken and stone put there; killed after the chunk files, before world.dat.
        rig.world().block_entities.remove(&stale);
        rig.world().set_block(stale.0, stale.1, stale.2, block::STONE);
        rig.save_cut_after(1);
        crate::power::SEED_CALLS.with(|c| c.set(0));
        let mut w = rig.load();
        assert_eq!(crate::power::SEED_CALLS.with(|c| c.get()), 1, "{site:?}: the restore seeds power exactly once");
        assert_eq!(w.get_block(stale.0, stale.1, stale.2), block::STONE, "{site:?}: the new chunk came back");
        assert!(w.power_device_at(stale).is_none(), "{site:?}: the stale lamp device is dropped");
        let pending = w.scheduler.take_pending(usize::MAX);
        assert!(pending.contains(&survivor), "{site:?}: the surviving lever was seeded: {pending:?}");
        assert!(!pending.contains(&stale), "{site:?}: the dropped device's cell was never enqueued: {pending:?}");
    }
}

/// [D] (S3, review of C2g, 2026-11-18) item 4: when the restore's reconciliation drops a device, the consumers
/// next to it are woken. A powered track beside its only lever; the lever is removed and a save cut after the
/// chunk file, before `world.dat`; on the restore the track still reads "powered" from its own saved
/// metadata, and after one power tick it is unpowered as a cart sees it.
#[test]
fn a_restore_that_drops_a_lever_wakes_the_powered_track_beside_it() {
    use super::places_interrupted::{Rig, SITES};
    let cart_sees_power = |w: &World, c: Cell| w.get_block(c.0, c.1, c.2) == crate::rail::TRACK && crate::meta::state(w.meta_at(c.0, c.1, c.2)) != 0;
    let _root = crate::save::WorldsRootGuard::new("mill-cut-rail");
    for site in SITES {
        let mut rig = Rig::new(site, "mill-cut-rail");
        let (track, lever) = ((402, 64, 400), (403, 64, 400));
        rig.world().pace = 0;
        rig.world().set_block(track.0, track.1, track.2, crate::rail::TRACK);
        rig.world().set_meta(track, crate::meta::with_state(0, 1));
        rig.world().set_block(lever.0, lever.1, lever.2, block::LEVER);
        rig.world().insert_power_device(lever, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, Facing::North));
        rig.save().expect("the first save is whole");
        // The lever is broken; killed after the chunk file, before world.dat.
        rig.world().block_entities.remove(&lever);
        rig.world().set_block(lever.0, lever.1, lever.2, block::AIR);
        rig.save_cut_after(1);
        let mut w = rig.load();
        assert!(w.power_device_at(lever).is_none(), "{site:?}: the stale lever device is dropped");
        assert!(cart_sees_power(&w, track), "{site:?}: the track still reads powered from its saved metadata");
        let reg = crate::block::BlockRegistry::new();
        crate::power::power_tick(&mut w, 1, &[], crate::wind::WindSample::CALM, &reg);
        assert!(!cart_sees_power(&w, track), "{site:?}: after one power tick no lever drives it, and a cart sees it unpowered");
    }
}

/// [D] (S3, review of C3b, 2026-11-18) item 11: a lit cable run saved beside a lever the restore dropped. The
/// restore wakes the dropped device's neighbours (`power::reseed_on_load`), and the cable is recomputed, but
/// `recompute` compares the cable's new state with the `energised` map (cleared by the reseed), not with the
/// block it stands as, so an undriven `CABLE_LIT` is not swapped back: it stays lit. This is NOT the consumers'
/// one-line wake (the cable is already woken); the fix is a change to `recompute`'s comparison, so it is
/// written into spec §15 as a residual and pinned here exactly: when `recompute` reads the block, this
/// assertion flips and the spec line goes.
#[test]
fn a_lit_cable_run_beside_a_dropped_lever_stays_lit_after_a_restore_known_residual() {
    let (cable, lever) = ((6, 70, 5), (5, 70, 5));
    let mut w = World::new();
    w.set_block(cable.0, cable.1, cable.2, block::CABLE_LIT);
    crate::power::reseed_on_load(&mut w, &[lever]);
    let pending = w.scheduler.take_pending(usize::MAX);
    assert!(pending.contains(&cable), "the cable beside the dropped lever IS woken: {pending:?}");
    let mut w = World::new();
    w.set_block(cable.0, cable.1, cable.2, block::CABLE_LIT);
    crate::power::reseed_on_load(&mut w, &[lever]);
    let reg = crate::block::BlockRegistry::new();
    crate::power::power_tick(&mut w, 1, &[], crate::wind::WindSample::CALM, &reg);
    assert_eq!(w.get_block(cable.0, cable.1, cable.2), block::CABLE_LIT, "residual: nothing drives it, and it is not swapped back");
}

// ── A Plan's stamp ────────────────────────────────────────────────────

fn plan_anchor(plan: crate::plan::PlanData, at: Cell, locked: Vec<ItemStack>) -> crate::plan::ConstructionAnchorData {
    crate::plan::ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor: at,
        placed_index: 0,
        locked_materials: locked,
        is_creative_build: false,
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: None,
    }
}

/// A 3 x 3 stone Plan with `replacing` swapped in for its first cell, at anchor (60, 63, 60).
fn stamp(h: &mut TestHost, replacing: block::BlockId) -> (Vec<Cell>, Vec<block::BlockId>) {
    stamp_cell(h, 0, replacing)
}

/// [`stamp`] with `replacing` swapped in for cell number `index` of the Plan (4 is its centre, at
/// (61, 64, 61), where the plaque goes).
fn stamp_cell(h: &mut TestHost, index: usize, replacing: block::BlockId) -> (Vec<Cell>, Vec<block::BlockId>) {
    let mut plan = crate::plan::PlanData::debug_3x3_stone();
    plan.cells[index].block_id = replacing;
    let anchor = (60, 63, 60);
    let locked = vec![ItemStack::new_block(block::STONE, 8), ItemStack::new_block(replacing, 1)];
    h.server.world.construction_anchors.insert(anchor, plan_anchor(plan, anchor, locked));
    let (mut placed, mut skipped) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        let step = crate::plan::tick_build_reporting(&mut h.server.world, anchor);
        placed.extend(step.placed.into_iter().map(|(x, y, z, _)| (x, y, z)));
        skipped.extend(step.skipped);
    }
    (placed, skipped)
}

#[test]
fn a_plan_built_mill_gets_its_device_and_record() {
    let mut h = rig(0);
    let (placed, _) = stamp(&mut h, block::SAWMILL);
    let cell = (60, 64, 60);
    assert!(placed.contains(&cell));
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::SAWMILL);
    assert_eq!(h.server.world.power_device_at(cell).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Sawmill), "its device");
    assert_eq!(record(&h, cell), works::fresh(works::SAWMILL_KIND), "and a fresh record");
}

/// A Plan-built power block had no device before (the stamp made none): a Water Wheel or a lamp is inert.
#[test]
fn a_plan_built_power_block_has_its_device() {
    for (id, kind) in [
        (block::WATER_WHEEL, crate::power::PowerDeviceKind::WaterWheel),
        (block::ELECTRIC_LAMP, crate::power::PowerDeviceKind::ElectricLamp),
    ] {
        let mut h = rig(0);
        stamp(&mut h, id);
        assert_eq!(h.server.world.power_device_at((60, 64, 60)).map(|d| d.kind), Some(kind), "block {id}");
    }
}

#[test]
fn a_plan_built_stone_mill_over_placed_ground_is_skipped_at_no_cost() {
    // Over placed stone: skipped, and its item is never taken.
    let mut h = rig(0);
    h.server.world.place_player_block(60, 63, 60, block::STONE);
    let (placed, skipped) = stamp(&mut h, block::STONE_MILL);
    assert_eq!(h.get_block(60, 64, 60), block::AIR);
    assert!(!placed.contains(&(60, 64, 60)));
    assert_eq!(skipped, vec![block::STONE_MILL]);
    let left = &h.server.world.construction_anchors.get(&(60, 63, 60)).map(|a| a.locked_materials.clone()).unwrap_or_default();
    assert!(left.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::STONE_MILL) && s.count == 1), "the mill's item was never taken: {left:?}");
    assert!(h.server.world.places.machines.is_empty());
    // Over natural stone it is built (the control), and over natural deepslate.
    for under in [block::STONE, block::PURE_DEEPSLATE] {
        let mut h = rig(0);
        h.set_block(60, 63, 60, under);
        let (placed, skipped) = stamp(&mut h, block::STONE_MILL);
        assert!(placed.contains(&(60, 64, 60)) && skipped.is_empty());
        assert!(h.server.world.places.machines.contains_key(&(60, 64, 60)));
    }
}

/// A mill someone placed in a cell the build has not reached yet is never stamped over, whatever the
/// Plan has there; and the completion plaque never goes onto a mill.
#[test]
fn a_mill_placed_ahead_of_a_plan_stamp_survives_with_its_device_and_record() {
    let mut h = rig(0);
    let ahead = (62, 64, 62); // the last cell the build reaches
    fit(&mut h, ahead, block::SAWMILL, None);
    h.server.world.places.machines.get_mut(&ahead).unwrap().timer = 31;
    let (placed, skipped) = stamp(&mut h, block::STONE);
    assert!(!placed.contains(&ahead), "{placed:?}");
    assert_eq!(skipped, vec![block::STONE], "skipped at no cost");
    assert_eq!(h.get_block(ahead.0, ahead.1, ahead.2), block::SAWMILL, "the mill stands");
    assert_eq!(h.server.world.power_device_at(ahead).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Sawmill), "with its device");
    assert_eq!(record(&h, ahead).timer, 31, "and its own record");
}

#[test]
fn the_completion_plaque_never_goes_onto_a_mill() {
    let mut h = rig(0);
    stamp(&mut h, block::STONE);
    // The build is stamped; before it completes, a mill stands on the plaque's first cell.
    let centre = (61, 64, 61);
    fit(&mut h, centre, block::STONE_MILL, None);
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert_eq!(h.get_block(centre.0, centre.1, centre.2), block::STONE_MILL, "the mill stands");
    assert!(h.server.world.power_device_at(centre).is_some() && h.server.world.places.machines.contains_key(&centre));
    assert_eq!(done.plaque, Some((61, 65, 61)), "the plaque went to the next free cell up");
}

/// Review of C2: the completion plaque is written with the same power-device cleanup as any block
/// replacement, so a Plan built with an Electric Lamp at its centre leaves no lamp device behind and
/// a power update never turns the plaque back into a lamp.
#[test]
fn the_plaque_over_a_stamped_lamp_leaves_no_device_and_is_never_a_lamp_again() {
    let mut h = rig(0);
    let centre = (61, 64, 61);
    stamp_cell(&mut h, 4, block::ELECTRIC_LAMP);
    assert_eq!(h.get_block(centre.0, centre.1, centre.2), block::ELECTRIC_LAMP, "the stamp built the lamp");
    assert!(h.server.world.power_device_at(centre).is_some(), "with its device");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert_eq!(done.plaque, Some(centre), "the plaque goes on the centre cell");
    assert_eq!(h.get_block(centre.0, centre.1, centre.2), block::ARCHITECT_PLAQUE);
    assert!(h.server.world.power_device_at(centre).is_none(), "the lamp's device did not outlive its block");
    h.tick(40);
    assert_eq!(h.get_block(centre.0, centre.1, centre.2), block::ARCHITECT_PLAQUE, "and a power update never turns it back into a lamp");
}

/// Review of C2: the stamp removes the cell's old device before it writes the new block, so the cleanup
/// cannot delete a block entity that the write itself makes (a hive's), and a lamp stamped over by a
/// non-power block leaves no device.
#[test]
fn a_stamp_over_a_lamp_removes_the_old_device_and_keeps_what_the_write_makes() {
    let mut h = rig(0);
    h.server.world.set_block(60, 64, 60, block::ELECTRIC_LAMP);
    h.server.world.insert_power_device((60, 64, 60), crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::ElectricLamp, Facing::North));
    stamp(&mut h, block::BEE_HIVE);
    assert_eq!(h.get_block(60, 64, 60), block::BEE_HIVE);
    assert!(h.server.world.power_device_at((60, 64, 60)).is_none(), "no lamp device under a hive");
    assert!(h.server.world.hive_at((60, 64, 60)).is_some(), "and the hive entity the write made is kept");
}

/// Review of C2 (the interrupted-save resume): the Plan's mill reached disk with its chunk, and the Plan's
/// cursor and locked materials did not. On resume the cell already holds exactly the Works block the stamp
/// would write: it is settled as stamped (its locked material consumed, never refunded), with its device
/// and record made if missing. Another Works block there is still skipped at no cost.
#[test]
fn a_plan_resumed_after_an_interrupted_save_does_not_refund_a_mill_it_already_built() {
    let cell = (60, 64, 60);
    // The mill stands with its device and record (timer kept), and the locked mill is still in the anchor.
    let mut h = rig(0);
    fit(&mut h, cell, block::SAWMILL, None);
    h.server.world.places.machines.get_mut(&cell).unwrap().timer = 31;
    let (placed, skipped) = stamp(&mut h, block::SAWMILL);
    assert!(skipped.is_empty(), "settled, not skipped: {skipped:?}");
    assert!(!placed.contains(&cell), "nothing is written over it");
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::SAWMILL);
    assert_eq!(record(&h, cell).timer, 31, "its own record is kept");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert!(
        !done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::SAWMILL)),
        "the locked mill is consumed, never handed back: {:?}",
        done.leftovers
    );
    // Missing device and record are made.
    let mut h = rig(0);
    h.server.world.set_block(cell.0, cell.1, cell.2, block::SAWMILL);
    stamp(&mut h, block::SAWMILL);
    assert_eq!(h.server.world.power_device_at(cell).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Sawmill));
    assert_eq!(record(&h, cell), works::fresh(works::SAWMILL_KIND));
    // A different Works block there is skipped, at no cost: its item comes back.
    let mut h = rig(0);
    fit(&mut h, cell, block::STONE_MILL, None);
    let (placed, skipped) = stamp(&mut h, block::SAWMILL);
    assert!(!placed.contains(&cell));
    assert_eq!(skipped, vec![block::SAWMILL]);
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::STONE_MILL, "the other mill stands");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert!(done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::SAWMILL) && s.count == 1), "{:?}", done.leftovers);
}

/// [D] (S3, review of C2, 2026-11-18) MAJOR 1: a resumed Plan settles an exact Works match BEFORE any
/// guard for a new write. The Stone Mill's natural stone was mined away before the reload (so the
/// placement rule would skip it), or the cell lies in a Plot that is not the starter's (so the Plot guard
/// would): either way the cell already holds the very mill the stamp would write, no write happens
/// there, and its locked mill is consumed, never handed back.
#[test]
fn a_resumed_plan_settles_an_exact_mill_match_before_any_guard_for_a_new_write() {
    let cell = (60, 64, 60);
    let hands_back_a_mill = |done: &crate::plan::CompletedBuild, id: block::BlockId| {
        done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == id))
    };
    // The Stone Mill stands; the natural stone under it was mined away before the reload.
    let mut h = rig(0);
    h.set_block(cell.0, cell.1 - 1, cell.2, block::STONE);
    fit(&mut h, cell, block::STONE_MILL, None);
    h.set_block(cell.0, cell.1 - 1, cell.2, block::AIR);
    assert!(!works::stone_mill_stands_on_natural_stone(&h.server.world, cell));
    let (placed, skipped) = stamp(&mut h, block::STONE_MILL);
    assert!(!placed.contains(&cell) && !skipped.contains(&block::STONE_MILL), "settled, not skipped: {skipped:?}");
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::STONE_MILL, "the mill stands");
    assert!(h.server.world.places.machines.contains_key(&cell), "with its record");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert!(!hands_back_a_mill(&done, block::STONE_MILL), "the locked mill is consumed, not refunded: {:?}", done.leftovers);

    // The Sawmill stands in a Plot that is not the starter's: the Plot guard would skip a write there, but
    // nothing is written.
    let mut h = rig(0);
    fit(&mut h, cell, block::SAWMILL, None);
    h.server.world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub("npub1other".into()), 61, 64, 61));
    h.server.world.authors.set_starter((60, 63, 60), Some(&AuthorKey::Npub("npub1starter".into())));
    let (placed, skipped) = stamp(&mut h, block::SAWMILL);
    assert!(!placed.contains(&cell), "nothing written");
    assert!(!skipped.contains(&block::SAWMILL), "settled, not skipped by the Plot guard: {skipped:?}");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert!(!hands_back_a_mill(&done, block::SAWMILL), "consumed, not refunded: {:?}", done.leftovers);
}

/// [D] (S3, review of C2, 2026-11-18) MAJOR 2: a Plan stamp never destroys stored items. A chest of any
/// tier (opened or not), a Shelf, or a furnace on the Plan's path is skipped at no cost, as a Hearth is. The
/// headline case: a Stone Mill filled the chest above it; a stamp of a lamp reaches that cell.
#[test]
fn a_stamp_skips_a_container_at_no_cost_and_keeps_a_mill_filled_chest() {
    let cell = (60, 64, 60);
    // A Stone Mill on natural stone fills the unopened chest above it, then the Plan reaches that chest.
    let mut h = rig(0);
    h.set_block(60, 62, 60, block::STONE);
    fit(&mut h, (60, 63, 60), block::STONE_MILL, None);
    power(&mut h, (60, 63, 60));
    h.set_block(cell.0, cell.1, cell.2, block::CHEST);
    beat(&mut h, (60, 63, 60));
    assert_eq!(count_of(h.chest_at(60, 64, 60).expect("the mill installed the chest"), block::COBBLESTONE), 1);
    let (placed, skipped) = stamp(&mut h, block::ELECTRIC_LAMP);
    assert!(!placed.contains(&cell), "nothing is written over the chest");
    assert!(skipped.contains(&block::ELECTRIC_LAMP), "skipped at no cost: {skipped:?}");
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::CHEST, "the chest stands");
    assert_eq!(count_of(h.chest_at(60, 64, 60).expect("and its data"), block::COBBLESTONE), 1, "with what the mill put in it");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert!(
        done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::ELECTRIC_LAMP) && s.count == 1),
        "the lamp's material was never taken: {:?}",
        done.leftovers
    );
    // The other containers: an opened stocked chest, a bare chest block, a Shelf, a furnace.
    for (what, id) in [("a stocked chest", block::CHEST), ("an unopened chest", block::CHEST), ("a Shelf", block::COMMONS_SHELF), ("a furnace", block::FURNACE)] {
        let mut h = rig(0);
        h.set_block(cell.0, cell.1, cell.2, id);
        match what {
            "a stocked chest" => {
                let mut c = ChestData::new();
                c.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 3));
                h.server.world.insert_chest(cell, c);
            }
            "a Shelf" => h.server.world.insert_chest(cell, ChestData::for_tier(crate::chest::ChestTier::Shelf)),
            "a furnace" => h.server.world.insert_furnace(cell, crate::furnace::FurnaceData::default()),
            _ => {}
        }
        let (placed, skipped) = stamp(&mut h, block::STONE);
        assert!(!placed.contains(&cell) && skipped == vec![block::STONE], "{what}: skipped at no cost ({placed:?}, {skipped:?})");
        assert_eq!(h.get_block(cell.0, cell.1, cell.2), id, "{what}: still there");
        if what == "a stocked chest" {
            assert_eq!(count_of(h.chest_at(60, 64, 60).unwrap(), block::DIAMOND_BLOCK), 3, "{what}: its items");
        }
    }
}

/// [D] (S3, review of C2, 2026-11-18) MAJOR 2: the completion plaque is never written over a container. It
/// follows the rule it already follows for a Hearth or a Works block: it goes to the next free cell up.
#[test]
fn the_completion_plaque_never_goes_over_a_stocked_chest() {
    let mut h = rig(0);
    stamp(&mut h, block::STONE);
    let centre = (61, 64, 61);
    let mut c = ChestData::new();
    c.slots[0] = Some(ItemStack::new_block(block::DIAMOND_BLOCK, 5));
    h.set_block(centre.0, centre.1, centre.2, block::CHEST);
    h.server.world.insert_chest(centre, c);
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert_eq!(h.get_block(centre.0, centre.1, centre.2), block::CHEST, "the chest stands");
    assert_eq!(count_of(h.chest_at(61, 64, 61).expect("with its data"), block::DIAMOND_BLOCK), 5, "and its contents");
    assert_eq!(done.plaque, Some((61, 65, 61)), "the plaque went to the next free cell up");
}

/// [D] (S3, review of C2, 2026-11-18) MINOR 3: the stamp's Hearth skip guards the Hearth block id itself,
/// so a Hearth no standing Place names (a pace-0 world's, or an operator's) is skipped at no cost.
#[test]
fn a_stamp_skips_a_hearth_no_place_names_at_no_cost() {
    let cell = (60, 64, 60);
    let mut h = rig(0);
    h.set_block(cell.0, cell.1, cell.2, block::HEARTH);
    assert!(crate::places::protect::standing_hearth_at(&h.server.world.places, cell).is_none(), "no Place names it");
    let (placed, skipped) = stamp(&mut h, block::STONE);
    assert!(!placed.contains(&cell) && skipped == vec![block::STONE], "skipped at no cost ({placed:?}, {skipped:?})");
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::HEARTH, "the Hearth stands");
    let done = crate::plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("completed");
    assert!(done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::STONE) && s.count == 1), "its stone came back: {:?}", done.leftovers);
}

// ── Who may break a mill (T §7.5) ─────────────────────────────────────

#[test]
fn a_guest_cannot_break_a_mill_and_a_member_of_three_days_can() {
    use crate::places::hearth::Refusal;
    use crate::places::state::Member;
    let mut h = rig(2);
    lived_days(&mut h.server.world, 5);
    place_hearth(&mut h.server.world, (40, Y, 40), &FOUNDER).expect("a Place");
    let mill = (44, Y, 44);
    fit(&mut h, mill, block::SAWMILL, Some(&FOUNDER));
    let today = h.server.world.use_record.lived_day();
    let key = PlaceKey::new(2, 2);
    let place = h.server.world.places.places.get_mut(&key).unwrap();
    place.members.insert(AuthorKey::Npub("npub1new".into()), Member { joined_seq: 1, joined_lived_day: today, last_name: "New".into() });
    place.members.insert(AuthorKey::Npub("npub1old".into()), Member { joined_seq: 2, joined_lived_day: today - 3, last_name: "Old".into() });
    let judge = |h: &TestHost, who: Option<&AuthorKey>, creative: bool| {
        crate::places_edit::judge(&h.server.world, mill, block::SAWMILL, block::AIR, who, creative).map(|_| ())
    };
    assert_eq!(judge(&h, Some(&GUEST), false), Err(Refusal::Guest), "a guest cannot");
    assert_eq!(judge(&h, None, false), Err(Refusal::Guest), "nor a keyless one");
    assert_eq!(judge(&h, Some(&AuthorKey::Npub("npub1new".into())), false), Err(Refusal::NotYet), "a member of fewer than three days waits");
    assert_eq!(judge(&h, Some(&AuthorKey::Npub("npub1old".into())), false), Ok(()), "a member of three days can");
    assert_eq!(judge(&h, Some(&FOUNDER), false), Ok(()), "and so can the founder");
    assert_eq!(judge(&h, Some(&GUEST), true), Ok(()), "Creative bypasses");
    // No stage rule: a Hamlet's Hearth belongs to the place, but its founder still breaks a mill.
    for r in 0..3 {
        h.server.world.places.places.get_mut(&key).unwrap().rungs[r] = crate::places::state::RungState { progress: crate::places::state::FULL, plentiful: true };
    }
    assert_eq!(judge(&h, Some(&FOUNDER), false), Ok(()));
    // Outside every Place, and in a world with no pace, a mill is broken as any block is.
    let outside = (300, Y, 300);
    let free = crate::places_edit::judge(&h.server.world, outside, block::SAWMILL, block::AIR, Some(&GUEST), false);
    assert!(free.is_ok());
    h.server.world.places = crate::places::state::Places::default();
    assert!(judge(&h, Some(&GUEST), false).is_ok(), "no Places, no rule");
}

// ── A guest's keg and a piston, inside a place ────────────────────────

#[test]
fn a_mill_survives_a_guests_keg_and_a_piston() {
    use super::places_blasts::{at, built, strike, two_places};
    for works in [block::SAWMILL, block::STONE_MILL] {
        let mut h = two_places();
        let mill = (111, Y, 45);
        // Unauthored on purpose: a guest's blast spares an authored block of a place's people anyway
        // (`places::protect::spares`), so only the blast resistance of the keyed predicate can save this one.
        h.server.world.set_block(mill.0, mill.1, mill.2, works);
        h.server.world.insert_power_device(
            mill,
            crate::power::PowerDeviceData::new(crate::power::device_kind_for_block(works).unwrap(), Facing::North),
        );
        works::follow_block(&mut h.server.world, mill, block::AIR, works);
        h.server.world.places.machines.get_mut(&mill).unwrap().timer = 33;
        // A guest's own keg beside it, lit: it goes off.
        let keg = (110, Y, 45);
        built(&mut h, keg, block::BLASTING_KEG, &GUEST);
        assert!(strike(&mut h, keg, &GUEST));
        // A piston pushing a stone column at the mill.
        h.server.world.set_block(106, Y, 50, block::PISTON);
        h.server.world.set_meta((106, Y, 50), 5);
        for x in 107..111 {
            built(&mut h, (x, Y, 50), block::STONE, &FOUNDER);
        }
        h.server.world.set_block(111, Y, 50, works);
        assert!(crate::piston::extend(&mut h.server.world, (106, Y, 50), 5).is_empty(), "block {works} stops the piston");
        h.tick(340);
        assert_eq!(at(&h, keg), block::AIR, "the keg was used up");
        assert_eq!(at(&h, mill), works, "the mill stands");
        assert!(h.server.world.power_device_at(mill).is_some(), "with its device");
        assert_eq!(h.server.world.places.machines[&mill].timer, 33, "and its record untouched (it is unpowered, so it holds)");
    }
}

// ── A lending host ────────────────────────────────────────────────────

/// On a lent world the machine phase is the authority's, once a step: the timer advances by the stride
/// once per phase, not twice (the host client's own phase stays out), and a felled tree and its
/// replanted cell reach a joiner through the host's broadcast.
#[test]
fn a_lent_hosts_mill_cycle_runs_once_a_step_and_its_output_reaches_a_joiner() {
    use super::joiner_authority::{block_changes_seen, cell_beside};
    use super::lent_world::{join_guest_lent, start_lent};
    use crate::sim_lend::SimSystem;
    let (mut hs, mut host) = start_lent("mill");
    let (client, slot) = join_guest_lent(&mut hs, &mut host, "Miller");
    let mill = cell_beside(&hs, slot, 2, 14, 0);
    let w = &mut host.world;
    w.set_block(mill.0, mill.1, mill.2, block::SAWMILL);
    w.insert_power_device(mill, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, Facing::North));
    works::follow_block(w, mill, block::AIR, block::SAWMILL);
    let lever = (mill.0 + 1, mill.1, mill.2);
    w.set_block(lever.0, lever.1, lever.2, block::LEVER);
    let mut dev = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, Facing::North);
    dev.on = true;
    w.insert_power_device(lever, dev);
    w.set_block(mill.0, mill.1 - 1, mill.2, block::CHEST);
    w.insert_chest((mill.0, mill.1 - 1, mill.2), ChestData::new());
    for i in 0..4 {
        w.set_block(mill.0 - 3 + i, mill.1, mill.2 - 4, block::SAPLING_OAK);
    }
    let root = (mill.0 + 2, mill.1 + 0, mill.2 + 1);
    w.set_block(root.0, root.1 - 1, root.2, block::DIRT);
    for i in 0..3 {
        w.set_block(root.0, root.1 + i, root.2, block::OAK_LOG);
    }
    let machines_before = host.world.sim_tally.get(SimSystem::Machines);
    for _ in 0..8 {
        host.lend_tick(&mut hs);
    }
    let steps = host.world.sim_tally.get(SimSystem::Machines) - machines_before;
    assert_eq!(steps, 2, "two machine phases in eight ticks");
    assert_eq!(host.world.places.machines[&mill].timer, 2 * MACHINE_BEAT as u32, "each phase advanced the timer once, by the stride");
    let _ = block_changes_seen(&client);
    host.world.places.machines.get_mut(&mill).unwrap().timer = 600 - MACHINE_BEAT as u32;
    let mut heard = Vec::new();
    for _ in 0..4 {
        host.lend_tick(&mut hs);
        heard.extend(block_changes_seen(&client));
    }
    assert!(host.world.places.machines[&mill].last_output_tick.is_some(), "the beat put out");
    // A natural tree nearer than ours may be the one it took: any tree, felled whole and replanted.
    let chest = host.world.chest_at((mill.0, mill.1 - 1, mill.2)).unwrap();
    let planks: u32 = chest.slots.iter().flatten().filter(|s| matches!(s.item, Item::Block(b) if block::is_any_planks(b))).map(|s| u32::from(s.count)).sum();
    assert!(planks >= 4 && planks % 4 == 0, "4 planks a log: {planks}");
    assert!(heard.iter().any(|c| block::is_sapling_block(c.new_block)), "the joiner heard the replanted cell");
    assert!(heard.iter().any(|c| c.new_block == block::AIR), "and a felled log");
}


// ── Tier 3 S5: the Bloomery's record, on every route (T §5.6, §11.2) ──────────

/// A Bloomery's device with `burn` ticks left of a unit partly burnt: `fuel_ticks_remaining`, the item
/// slots empty (the machine keeps only the burning unit's burn time there, never a store).
fn burning(h: &mut TestHost, cell: Cell, burn: u32) {
    let d = h.server.world.power_device_at_mut(cell).expect("a Bloomery device");
    assert_eq!(d.kind, crate::power::PowerDeviceKind::Bloomery);
    d.fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: burn, ..Default::default() });
}

/// The burn time a device at `cell` holds, `None` with no device or no fuel state.
fn burn_left(w: &World, cell: Cell) -> Option<u32> {
    w.power_device_at(cell)?.fuel.as_ref().map(|f| f.fuel_ticks_remaining)
}

fn device_kind(w: &World, cell: Cell) -> Option<crate::power::PowerDeviceKind> {
    w.power_device_at(cell).map(|d| d.kind)
}

/// A same-kind replace keeps the device (the burn time of the unit burning) and the record (timer and
/// stamp) on every route that can write a Bloomery over a Bloomery: a seat's placement (the harness keys
/// it as the real arms do), an operator write, the record's own rule, a Plan settling a cell it already
/// stamped, and the restore. A kind change is the control: both come back fresh. Unpowered throughout.
#[test]
fn a_same_kind_replace_keeps_a_bloomerys_burn_time_and_progress() {
    let mut h = rig(0);
    fit(&mut h, MILL, block::BLOOMERY, None);
    burning(&mut h, MILL, 150);
    let saved = Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(77), timer: 200, grove: 0 };
    h.server.world.places.machines.insert(MILL, saved.clone());
    let kept = |h: &TestHost, how: &str| {
        assert_eq!(h.get_block(MILL.0, MILL.1, MILL.2), block::BLOOMERY, "{how}");
        assert_eq!(device_kind(&h.server.world, MILL), Some(crate::power::PowerDeviceKind::Bloomery), "{how}: its device");
        assert_eq!(burn_left(&h.server.world, MILL), Some(150), "{how}: the burn time is kept");
        assert_eq!(record(h, MILL), saved, "{how}: the timer and the stamp are kept");
    };
    h.place_power_block(MILL.0, MILL.1, MILL.2, block::BLOOMERY, Facing::North);
    kept(&h, "a seat's same-kind placement");
    let mut changed = Vec::new();
    assert!(!crate::worldedit::write_cell(&mut h.server.world, [MILL.0, MILL.1, MILL.2], block::BLOOMERY, &mut changed));
    kept(&h, "an operator write of the block that stands");
    works::follow_block(&mut h.server.world, MILL, block::BLOOMERY, block::BLOOMERY);
    kept(&h, "the record's rule");
    works::ensure_device_and_record(&mut h.server.world, MILL);
    kept(&h, "a Plan settling the cell");
    works::restore(&mut h.server.world, 0);
    kept(&h, "the restore");
    h.tick(8);
    kept(&h, "two machine steps, unpowered");
    // The control: a kind change makes a fresh device and a fresh record.
    h.place_power_block(MILL.0, MILL.1, MILL.2, block::SAWMILL, Facing::North);
    assert_eq!(device_kind(&h.server.world, MILL), Some(crate::power::PowerDeviceKind::Sawmill));
    assert_eq!(burn_left(&h.server.world, MILL), None, "no burn time on a fresh device");
    assert_eq!(record(&h, MILL), works::fresh(works::SAWMILL_KIND));
}

#[test]
fn a_plan_built_bloomery_gets_its_device_and_record() {
    let mut h = rig(0);
    let (placed, skipped) = stamp(&mut h, block::BLOOMERY);
    let cell = (60, 64, 60);
    assert!(placed.contains(&cell) && skipped.is_empty(), "{placed:?} {skipped:?}");
    assert_eq!(h.get_block(cell.0, cell.1, cell.2), block::BLOOMERY);
    assert_eq!(device_kind(&h.server.world, cell), Some(crate::power::PowerDeviceKind::Bloomery), "its device");
    assert_eq!(burn_left(&h.server.world, cell), None, "with no burn time");
    assert_eq!(record(&h, cell), works::fresh(works::BLOOMERY_KIND), "and a fresh record");
}

/// An operator's write over a Bloomery (one cell, or a region fill) drops its record and its device,
/// burning unit and all; a write of another Works kind makes that kind's own fresh device and record,
/// and a write of a Bloomery over it makes a fresh Bloomery.
#[test]
fn an_operator_write_over_a_bloomery_drops_its_record_and_device() {
    let mut h = rig(0);
    let mut changed = Vec::new();
    let at = [MILL.0, MILL.1, MILL.2];
    fit(&mut h, MILL, block::BLOOMERY, None);
    burning(&mut h, MILL, 90);
    assert!(crate::worldedit::write_cell(&mut h.server.world, at, block::STONE, &mut changed));
    assert!(h.server.world.places.machines.is_empty(), "the record went with the block");
    assert!(h.server.world.power_device_at(MILL).is_none(), "and the device");
    fit(&mut h, MILL, block::BLOOMERY, None);
    burning(&mut h, MILL, 90);
    crate::worldedit::region_set(&mut h.server.world, [39, Y, 39], [41, Y, 41], block::STONE, &mut changed);
    assert!(h.server.world.places.machines.is_empty(), "a region fill: the record went");
    assert!(h.server.world.power_device_at(MILL).is_none(), "and the device");
    fit(&mut h, MILL, block::BLOOMERY, None);
    burning(&mut h, MILL, 90);
    assert!(crate::worldedit::write_cell(&mut h.server.world, at, block::STONE_MILL, &mut changed));
    assert_eq!(record(&h, MILL), works::fresh(works::STONE_MILL_KIND), "another kind: its own fresh record");
    assert_eq!(device_kind(&h.server.world, MILL), Some(crate::power::PowerDeviceKind::StoneMill));
    assert_eq!(burn_left(&h.server.world, MILL), None, "and no burn time carried over");
    assert!(crate::worldedit::write_cell(&mut h.server.world, at, block::BLOOMERY, &mut changed));
    assert_eq!(record(&h, MILL), works::fresh(works::BLOOMERY_KIND), "a written Bloomery: a fresh record");
    assert_eq!(device_kind(&h.server.world, MILL), Some(crate::power::PowerDeviceKind::Bloomery));
    assert_eq!(burn_left(&h.server.world, MILL), None);
}

/// T §11.2: at every restore a Bloomery with no record gets a fresh one (and a device where it had none),
/// a Bloomery record over a cell that holds no Bloomery is dropped, and a matching device keeps its burn
/// time.
#[test]
fn the_restore_makes_a_fresh_record_for_a_bloomery_without_one_and_drops_one_without_its_block() {
    use crate::power::{PowerDeviceData, PowerDeviceKind};
    let mut w = World::new();
    let (bare, stale, kept) = ((1, Y, 1), (3, Y, 1), (5, Y, 1));
    // A Bloomery with neither a record nor a device.
    w.set_block(bare.0, bare.1, bare.2, block::BLOOMERY);
    // A Bloomery record over stone: no Bloomery stands there.
    w.set_block(stale.0, stale.1, stale.2, block::STONE);
    w.places.machines.insert(stale, Machine { kind: works::BLOOMERY_KIND, last_output_tick: Some(9), timer: 5, grove: 0 });
    // A Bloomery with a device partly burnt and no record.
    w.set_block(kept.0, kept.1, kept.2, block::BLOOMERY);
    let mut dev = PowerDeviceData::new(PowerDeviceKind::Bloomery, Facing::East);
    dev.fuel = Some(crate::furnace::FurnaceData { fuel_ticks_remaining: 37, ..Default::default() });
    w.insert_power_device(kept, dev);
    let (dropped, made) = works::restore(&mut w, 0);
    assert_eq!((dropped, made), (1, 2));
    assert_eq!(w.places.machines.get(&bare), Some(&works::fresh(works::BLOOMERY_KIND)), "a fresh record");
    assert_eq!(device_kind(&w, bare), Some(PowerDeviceKind::Bloomery), "and a device where it had none");
    assert!(!w.places.machines.contains_key(&stale), "a record with no Bloomery under it is dropped");
    assert_eq!(w.places.machines.get(&kept), Some(&works::fresh(works::BLOOMERY_KIND)));
    assert_eq!(burn_left(&w, kept), Some(37), "a matching device keeps its burn time");
}

/// T §11.2, "Interrupted saves": the chunk holds a Bloomery placed after the last whole save, and
/// `world.dat` still holds the Stone Mill's device and record that stood there. The restore keeps a
/// Bloomery device and a fresh Bloomery record, nothing of the mill's, and a power update leaves it a
/// Bloomery.
#[test]
fn an_interrupted_save_that_leaves_a_bloomery_over_a_mills_device_loads_a_bloomery() {
    use super::places_interrupted::{Rig, SITES};
    let _root = crate::save::WorldsRootGuard::new("bloomery-cut-mill");
    for site in SITES {
        let mut rig = Rig::new(site, "bloomery-cut-mill");
        let cell = (402, 64, 400);
        rig.world().pace = 0;
        rig.world().set_block(cell.0, cell.1, cell.2, block::STONE_MILL);
        rig.world().insert_power_device(cell, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::StoneMill, Facing::North));
        rig.world().places.machines.insert(cell, Machine { kind: works::STONE_MILL_KIND, last_output_tick: Some(12), timer: 60, grove: 0 });
        rig.save().expect("the first save is whole");
        // The mill is broken and a Bloomery placed in its cell, as the arms do.
        rig.world().block_entities.remove(&cell);
        rig.world().set_block(cell.0, cell.1, cell.2, block::BLOOMERY);
        rig.world().insert_power_device(cell, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Bloomery, Facing::North));
        works::follow_block(rig.world(), cell, block::STONE_MILL, block::BLOOMERY);
        // Killed after the chunk files, before world.dat: the new chunk under the old device and record.
        rig.save_cut_after(1);
        let mut w = rig.load();
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::BLOOMERY, "{site:?}: the new chunk came back");
        assert_eq!(device_kind(&w, cell), Some(crate::power::PowerDeviceKind::Bloomery), "{site:?}: a Bloomery device, not the mill's");
        assert_eq!(w.places.machines.get(&cell), Some(&works::fresh(works::BLOOMERY_KIND)), "{site:?}: and a fresh Bloomery record");
        for now in 1..4 {
            crate::power::power_tick(&mut w, now, &[], crate::wind::WindSample::CALM, &crate::block::BlockRegistry::new());
        }
        assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::BLOOMERY, "{site:?}: still a Bloomery after a power tick");
    }
}

/// A Bloomery is blast-proof and never moved by a piston (it is cell-keyed as every Works block is): an
/// unpowered one with a unit partly burnt keeps its exact burn time, its timer and its device through a
/// guest's keg going off beside it and a piston pushing at it.
#[test]
fn a_bloomery_survives_a_guests_keg_and_a_piston() {
    use super::places_blasts::{at, built, strike, two_places};
    let mut h = two_places();
    let bloomery = (111, Y, 45);
    // Unauthored on purpose, as the mills' test: only the blast resistance of the keyed predicate saves it.
    h.server.world.set_block(bloomery.0, bloomery.1, bloomery.2, block::BLOOMERY);
    h.server.world.insert_power_device(bloomery, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Bloomery, Facing::North));
    works::follow_block(&mut h.server.world, bloomery, block::AIR, block::BLOOMERY);
    burning(&mut h, bloomery, 123);
    h.server.world.places.machines.get_mut(&bloomery).unwrap().timer = 33;
    let device_before = format!("{:?}", h.server.world.power_device_at(bloomery));
    let keg = (110, Y, 45);
    built(&mut h, keg, block::BLASTING_KEG, &GUEST);
    assert!(strike(&mut h, keg, &GUEST));
    h.server.world.set_block(106, Y, 50, block::PISTON);
    h.server.world.set_meta((106, Y, 50), 5);
    for x in 107..111 {
        built(&mut h, (x, Y, 50), block::STONE, &FOUNDER);
    }
    h.server.world.set_block(111, Y, 50, block::BLOOMERY);
    assert!(crate::piston::extend(&mut h.server.world, (106, Y, 50), 5).is_empty(), "the Bloomery stops the piston");
    h.tick(340);
    assert_eq!(at(&h, keg), block::AIR, "the keg was used up");
    assert_eq!(at(&h, bloomery), block::BLOOMERY, "the Bloomery stands");
    assert_eq!(burn_left(&h.server.world, bloomery), Some(123), "its exact burn time");
    assert_eq!(format!("{:?}", h.server.world.power_device_at(bloomery)), device_before, "its device unchanged");
    assert_eq!(h.server.world.places.machines[&bloomery].timer, 33, "and its timer (it is unpowered, so it holds)");
    assert_eq!(at(&h, (111, Y, 50)), block::BLOOMERY, "the pushed-at Bloomery stands too");
}

/// A Bloomery's device keeps only the burn time of the unit burning, never an item. A burning Bloomery,
/// fuel chest above and iron chest below, is broken by a joiner's accepted edit (the authority's real
/// route, Mirror, which is where a broken container's contents would spill): no item comes out of it but
/// the block, the device, the record and the burning unit go, and both chests are exactly as they were,
/// then and through the steps after.
#[test]
fn a_broken_bloomery_spills_nothing_and_leaves_both_chests_as_they_were() {
    use super::places_joined::{cell_beside, edit, rig as joined_rig, wire};
    use crate::power::{PowerDeviceData, PowerDeviceKind};
    let (_g, mut hs, mut j, slot) = joined_rig("bloomery-spill", true);
    hs.server.simulates_block_machines = true;
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let (lever, feed) = ((cell.0 + 1, cell.1, cell.2), (cell.0, cell.1, cell.2 + 3));
    let w = &mut hs.server.world;
    for (c, id, kind) in [(cell, block::BLOOMERY, PowerDeviceKind::Bloomery), (lever, block::LEVER, PowerDeviceKind::Lever), (feed, block::STONE_MILL, PowerDeviceKind::StoneMill)] {
        let old = w.get_block(c.0, c.1, c.2);
        w.set_block(c.0, c.1, c.2, id);
        let mut dev = PowerDeviceData::new(kind, Facing::North);
        dev.on = kind == PowerDeviceKind::Lever;
        w.insert_power_device(c, dev);
        works::follow_block(w, c, old, id);
    }
    let mut fuel = ChestData::new();
    fuel.slots[0] = Some(ItemStack::new_block(block::OAK_LEAVES, 20));
    let mut out = ChestData::new();
    out.slots[4] = Some(ItemStack::new_material(crate::item::MaterialId::IronIngot, 3));
    for (c, data) in [(above(cell), fuel), (below(cell), out)] {
        w.set_block(c.0, c.1, c.2, block::CHEST);
        w.insert_chest(c, data);
    }
    let items = |hs: &crate::hosted_server::HostedServer| -> Vec<ItemStack> {
        hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_, e)| e.stack.clone()).collect()
    };
    let before = items(&hs);
    for _ in 0..12 {
        j.ack();
        hs.tick();
        j.take_in();
    }
    let left = burn_left(&hs.server.world, cell).expect("a unit burning");
    assert!(left > 0 && left < 20, "part-way through a leaf: {left}");
    let (fuel, out) = (hs.server.world.chest_at(above(cell)).cloned(), hs.server.world.chest_at(below(cell)).cloned());
    assert_eq!(fuel.as_ref().and_then(|c| c.slots[0].as_ref()).map(|s| s.count), Some(19), "one leaf drawn");
    wire(&mut j, &mut hs, edit(cell, block::AIR));
    let w = &hs.server.world;
    assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::AIR, "the break was accepted");
    assert!(w.power_device_at(cell).is_none(), "the device went, and the burning unit with it");
    assert!(!w.places.machines.contains_key(&cell), "and the record");
    let spilled: Vec<ItemStack> = items(&hs).into_iter().filter(|s| !before.contains(s)).collect();
    assert!(spilled.iter().all(|s| s.item == Item::Block(block::BLOOMERY)), "nothing but the block itself: {spilled:?}");
    assert_eq!((w.chest_at(above(cell)).cloned(), w.chest_at(below(cell)).cloned()), (fuel.clone(), out.clone()), "both chests as they were");
    for _ in 0..40 {
        j.ack();
        hs.tick();
        j.take_in();
    }
    let w = &hs.server.world;
    assert_eq!((w.chest_at(above(cell)).cloned(), w.chest_at(below(cell)).cloned()), (fuel, out), "and through the steps after");
}

/// Run the actual authority read, advancing the counter without changing the
/// world's day, the machine's output history or its store.
fn supply(h: &TestHost, at: Cell, now: u64) -> capacity::CountReads {
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = crate::places_reads::WorldReads::new(&h.server.world, &mut memo, &h.server.biome_gen, &h.server.registry, &ecs, &[], now);
    reads.count_reads(PlaceKey::new(PlaceKey::column_of(at.0), PlaceKey::column_of(at.2)))
}

#[test]
fn a_working_stone_mill_can_rest_without_losing_its_supply_or_creating_output() {
    let mut h = stone_mill_on_stone();
    let dest = above(MILL);
    chest_at(&mut h, dest, vec![full_stack(); 27]);
    assert_eq!(supply(&h, MILL, 99_000).stone_mills, 0, "pre-filling a new machine buys nothing");
    h.server.world.chest_at_mut(dest).unwrap().slots[0].as_mut().unwrap().count -= 1;
    beat(&mut h, MILL);
    let produced = record(&h, MILL).last_output_tick.unwrap();
    let now = produced + works::WORKING_TICKS;
    let before = h.server.world.chest_at(dest).unwrap().clone();
    let active = supply(&h, MILL, now - 1);
    assert_eq!((active.stone_mills, active.stocked), (1, false));
    for tick in [now, now + 1_200, now + 240_000] {
        let counted = supply(&h, MILL, tick);
        assert_eq!((counted.stone_mills, counted.stocked), (1, true));
        assert_eq!(record(&h, MILL).last_output_tick, Some(produced));
        assert_eq!(h.server.world.chest_at(dest), Some(&before));
    }
    assert_eq!(supply(&h, MILL, produced - 1).stone_mills, 0, "a future stamp cannot count");
    h.toggle_lever(MILL.0 + 1, MILL.1, MILL.2);
    assert_eq!(supply(&h, MILL, now).stone_mills, 0, "no power");
    h.toggle_lever(MILL.0 + 1, MILL.1, MILL.2);
    h.server.world.chest_at_mut(dest).unwrap().slots[0] = Some(ItemStack::new_block(block::DIRT, 64));
    assert_eq!(supply(&h, MILL, now).stone_mills, 0, "blocked by an unrelated item");
    h.server.world.insert_chest(dest, before.clone());
    h.set_block(dest.0, dest.1, dest.2, block::AIR);
    assert_eq!(supply(&h, MILL, now).stone_mills, 0, "chest data without a chest");
    h.set_block(dest.0, dest.1, dest.2, block::CHEST);
    h.server.world.insert_chest(dest, before);
    assert_eq!(supply(&h, MILL, now).stone_mills, 1);
    h.set_block(MILL.0, Y - 1, MILL.2, block::AIR);
    assert_eq!(supply(&h, MILL, now).stone_mills, 0, "lost its bed");
    h.server.world.place_player_block(MILL.0, Y - 1, MILL.2, block::STONE);
    assert_eq!(supply(&h, MILL, now).stone_mills, 0, "a placed bed is not natural");
}

#[test]
fn stored_planks_count_only_with_a_real_grove_and_too_little_room_for_the_whole_tree() {
    let mut h = mill_and_tree(2);
    beat(&mut h, MILL);
    let now = record(&h, MILL).last_output_tick.unwrap() + works::WORKING_TICKS;
    let mut store = vec![Some(ItemStack::new_block(block::OAK_PLANKS, 64)); 27];
    store[0] = Some(ItemStack::new_block(block::OAK_PLANKS, 57));
    chest_at(&mut h, below(MILL), store);
    assert_eq!(supply(&h, MILL, now).sawmills, 0, "a sapling cannot be felled");
    tree(&mut h, 42, 40, WoodSpecies::Oak, 2);
    let counted = supply(&h, MILL, now);
    assert_eq!((counted.sawmills, counted.grove_mask, counted.stocked), (1, 1, true));
    assert_eq!(h.get_block(42, Y, 40), block::OAK_LOG, "the recount did not fell it");
    h.server.world.chest_at_mut(below(MILL)).unwrap().slots[0].as_mut().unwrap().count -= 1;
    assert_eq!(supply(&h, MILL, now).sawmills, 0, "the next batch fits, wait for its real output");
    chest_at(&mut h, below(MILL), vec![full_stack(); 27]);
    assert_eq!(supply(&h, MILL, now).sawmills, 0, "cobble in the plank store");
}
