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

/// A chest at `cell` holding `slots` (the rest empty).
fn chest_at(h: &mut TestHost, cell: Cell, slots: Vec<Option<ItemStack>>) {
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

/// A powered Sawmill with a chest below it and one oak tree of `logs` logs two blocks away.
fn mill_and_tree(logs: i32) -> TestHost {
    let mut h = rig(0);
    fit(&mut h, MILL, block::SAWMILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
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
            _ => h.set_block(MILL.0, Y - 1, MILL.2, block::DROPPER),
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
    w.set_block_light_at(at.0, at.1, at.2, 15);
    assert!(w.is_free_cell(at.0, at.1, at.2) && w.is_placed(at.0, at.1, at.2));
    for k in 1..400u64 {
        if !crate::growth::advance_saplings(&mut w, k * crate::growth::CROP_GROWTH_TICKS_PER_STAGE, 7, vec![at]).is_empty() {
            break;
        }
    }
    assert!(block::is_any_log_block(w.get_block(at.0, at.1, at.2)));
    assert!(!w.is_placed(at.0, at.1, at.2) && !w.is_free_cell(at.0, at.1, at.2));
    assert!(w.author_at(at.0, at.1, at.2).is_none());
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
    tree(&mut h, 408, 404, WoodSpecies::Oak, 3);
    beat(&mut h, mill);
    assert_eq!(h.get_block(408, Y + 1, 404), block::AIR, "a hearthless village matches itself");
    // Across the village's edge (its footprint ends at x = 336): a mill inside, a tree outside.
    let edge = (340, Y, 404);
    fit(&mut h, edge, block::SAWMILL, None);
    power(&mut h, edge);
    chest_at(&mut h, below(edge), vec![]);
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

#[test]
fn a_stone_mill_puts_out_one_cobblestone_every_hundred_ticks() {
    // BRIDGE of the test, not of the rule: a Stone Mill stands on natural stone, so the chest it fills is
    // set where its destination rule asks, in the cell below. See the C2 notes (open question).
    let mut h = rig(0);
    fit(&mut h, MILL, block::STONE_MILL, None);
    power(&mut h, MILL);
    chest_at(&mut h, below(MILL), vec![]);
    h.tick(96);
    assert_eq!(record(&h, MILL).last_output_tick, None, "not yet");
    h.tick(8);
    assert_eq!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::COBBLESTONE), 1);
    assert!(record(&h, MILL).last_output_tick.is_some());
    h.tick(100);
    assert_eq!(count_of(h.chest_at(40, Y - 1, 40).unwrap(), block::COBBLESTONE), 2, "every hundred ticks");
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
    works::restore(world);
}

#[test]
fn the_restore_drops_a_stale_record_and_keeps_a_matching_device_and_makes_a_fresh_record() {
    let mut w = World::new();
    let (a, b, c, d) = ((1, Y, 1), (3, Y, 1), (5, Y, 1), (7, Y, 1));
    // A stale Sawmill record at a Stone Mill with its matching device: the record goes, the device stays,
    // and the Stone Mill gets a fresh record.
    w.set_block(a.0, a.1, a.2, block::STONE_MILL);
    w.insert_power_device(a, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::StoneMill, Facing::North));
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
    assert_eq!(w.power_device_at(a).map(|x| x.kind), Some(crate::power::PowerDeviceKind::StoneMill), "its device stayed");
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
    let mut plan = crate::plan::PlanData::debug_3x3_stone();
    plan.cells[0].block_id = replacing;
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
        h.server.world.set_block(mill.0, mill.1, mill.2, works);
        h.server.world.set_placed(mill.0, mill.1, mill.2, true);
        h.server.world.record_author(mill.0, mill.1, mill.2, Some(&FOUNDER));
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
    w.insert_chest((mill.0, mill.1 - 1, mill.2), ChestData::new());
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
