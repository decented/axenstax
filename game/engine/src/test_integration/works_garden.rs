//! Tier 3 S9-6 — a Great Work's garden, the Grown step (plan §S9-6; Spec W §3.4, §4.1): growth events in the ring
//! since the step began, the planter captured at planting, the set kept current by the funnel, verified bits and
//! the recheck, completion and "Grew the garden".
//!
//! The Lighthouse at `STONE` (8, BASE, 8): its footprint is x and z 2..=14, its garden ring the columns out to
//! -4..=20 round it (456 columns). The rows z -4..=1 are all ring.

use super::works_build::{beats, picked, row, A, B, BASE, PLACE, STONE};
use crate::block::{self, BlockId};
use crate::persona_bound;
use crate::places::state::Cell;
use crate::save::{self, WorldsRootGuard};
use crate::works::garden::{self, DEED_GREW, RECHECK_BUDGET};
use crate::works::state::WorkKey;
use crate::works::{build, def};
use crate::world::World;

/// The tick the Grown step began at.
const T0: u64 = 1_000;

fn npub(k: [u8; 32]) -> String {
    crate::works::state::npub_of(&k)
}

fn at(w: &World) -> usize {
    w.works.at_stone(STONE).expect("the Work")
}

/// The Lighthouse with its stage and step set to `(stage, step)` from tick `T0` (the rows' other steps are S9-4 and
/// S9-5's, tested there), and the index rebuilt.
fn at_step(stage: u8, step: u8) -> World {
    let (mut w, _) = picked();
    let i = at(&w);
    assert!(w.works.grow(i, |r| {
        r.stage = stage;
        r.step = step;
        r.step_started_tick = T0;
    }));
    build::reindex(&mut w);
    w
}

fn at_garden() -> World {
    let w = at_step(2, 0);
    assert!(garden::in_grown(def::work(def::LIGHTHOUSE).unwrap(), &row(&w)).is_some());
    w
}

/// The ring cell of row `r` (z = -4 + r, r < 6), column `x`.
fn ring(x: i32, r: i32) -> Cell {
    (x, BASE, -4 + r)
}

/// A local seat plants `b` at `c` the way the arm does: the judge before the item is taken, the write, the commit.
fn plant(w: &mut World, seat: usize, c: Cell, b: BlockId, tick: u64) -> bool {
    let judged = garden::judge_planting(w, seat, c, b);
    w.place_player_block(c.0, c.1, c.2, b);
    judged.is_some_and(|j| garden::commit_planting_local(w, &j, c, b, tick, || None))
}

/// Ripen each crop at `cells` by the real growth pass (three dry base-cadence passes from `from`).
fn ripen(w: &mut World, cells: &[Cell], from: u64) {
    for c in cells {
        w.set_sky_light_at(c.0, c.1, c.2, 15);
    }
    for k in 0..3 {
        crate::growth::advance_crops(w, from + k * 200, false, cells.iter().copied());
    }
    for c in cells {
        assert!(crate::growth::next_stage(w.get_block(c.0, c.1, c.2)).is_none(), "{c:?} ripe");
    }
}

/// Sow a crop of each family in turn (wheat, carrot, potato) at `n` ring cells, by `seat` (planted), and ripen them.
fn crops(w: &mut World, n: usize, seat: Option<usize>, from_cell: usize) -> Vec<Cell> {
    let kinds = [block::WHEAT_STAGE_0, block::CARROT_STAGE_0, block::POTATO_STAGE_0];
    let cells: Vec<Cell> = (from_cell..from_cell + n).map(|i| ring(-4 + (i % 25) as i32, (i / 25) as i32)).collect();
    for (i, c) in cells.iter().enumerate() {
        let b = kinds[i % 3];
        match seat {
            Some(s) => {
                plant(w, s, *c, b, T0);
            }
            None => w.set_block(c.0, c.1, c.2, b),
        }
    }
    ripen(w, &cells, T0);
    cells
}

fn view(w: &World) -> garden::GardenView {
    garden::view(w, at(w)).expect("the Grown step")
}

fn stage_step(w: &World) -> (u8, u8) {
    let r = row(w);
    (r.stage, r.step)
}

/// Grow the sapling at `c` into a tree by the real growth pass (from `from`, on the base cadence).
fn grow_tree(w: &mut World, c: Cell, from: u64) -> Vec<Cell> {
    w.set_block_light_at(c.0, c.1, c.2, 15);
    for k in 0..400u64 {
        let grown = crate::growth::advance_saplings(w, from + k * 200, 7, vec![c]);
        if !grown.is_empty() {
            return grown;
        }
    }
    panic!("the tree grew within 400 passes");
}

// ── What counts ─────────────────────────────────────────────────────────────────────────────

#[test]
fn the_ring_is_the_sites_456_columns_and_its_index_round_trips() {
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    assert_eq!(garden::ring_len(lh), crate::works::state::MAX_GROWN);
    let mut seen = std::collections::BTreeSet::new();
    for x in -10..=26 {
        for z in -10..=26 {
            let i = garden::ring_index(lh, STONE, x, z);
            let inside = (x - 8).abs() <= 12 && (z - 8).abs() <= 12 && !((x - 8).abs() <= 6 && (z - 8).abs() <= 6);
            assert_eq!(i.is_some(), inside, "({x}, {z})");
            if let Some(i) = i {
                assert!(seen.insert(i));
                assert_eq!(garden::ring_column(lh, STONE, i), Some((x, z)));
            }
        }
    }
    assert_eq!(seen.len(), 456);
    assert_eq!(seen.last(), Some(&455));
}

#[test]
fn a_placed_leaf_block_is_not_a_grown_thing() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let c = ring(0, 0);
    w.place_player_block(c.0, c.1, c.2, block::OAK_LEAVES);
    w.place_player_block(c.0 + 1, c.1, c.2, block::OAK_LOG);
    w.place_player_block(c.0 + 2, c.1, c.2, block::WHEAT_STAGE_3);
    beats(&mut w, T0, 3);
    assert_eq!(view(&w).columns, 0, "placed in its grown form: nothing grew");
}

#[test]
fn newly_exposed_grass_or_water_never_counts() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let (g, wa) = (ring(0, 0), ring(3, 0));
    w.set_block(g.0, g.1 - 1, g.2, block::GRASS);
    w.set_block(wa.0, wa.1 - 1, wa.2, block::WATER);
    w.set_block(g.0, g.1, g.2, block::DIRT);
    w.set_block(g.0, g.1, g.2, block::AIR);
    beats(&mut w, T0, 3);
    assert_eq!(view(&w).columns, 0);
}

#[test]
fn a_sapling_that_grows_in_a_previously_living_column_counts() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let c = ring(0, 0);
    w.set_block(c.0, c.1 - 1, c.2, block::GRASS);
    w.set_block(c.0, c.1, c.2, block::SAPLING_OAK);
    grow_tree(&mut w, c, T0);
    let r = row(&w);
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    let i = garden::ring_index(lh, STONE, c.0, c.2).unwrap();
    assert!(r.grown.iter().any(|g| g.0 == i), "the sapling's own column, once grass, counts: {:?}", r.grown);
    assert!(r.grown.iter().all(|g| crate::bloom::kinds::living_kind(w.get_block(c.0, i32::from(g.2), c.2)).is_some() || g.0 != i));
}

#[test]
fn growth_one_tick_before_the_step_does_not_count_and_at_it_does() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let (a, b) = (ring(0, 0), ring(1, 0));
    w.set_block(a.0, a.1, a.2, block::WHEAT_STAGE_2);
    w.set_block(b.0, b.1, b.2, block::WHEAT_STAGE_2);
    garden::grow_crop(&mut w, a, block::WHEAT_STAGE_3, T0 - 1);
    assert_eq!(view(&w).columns, 0, "a tick before the step began");
    assert_eq!(w.get_block(a.0, a.1, a.2), block::WHEAT_STAGE_3, "it still grew");
    garden::grow_crop(&mut w, b, block::WHEAT_STAGE_3, T0);
    assert_eq!(view(&w).columns, 1, "at the tick it began");
}

#[test]
fn a_planting_before_the_grown_step_counts_with_no_planter() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_step(1, 1);
    let c = ring(0, 0);
    assert!(!plant(&mut w, 0, c, block::WHEAT_STAGE_0, T0), "no Work is growing: nothing to record");
    assert!(row(&w).planted.is_empty());
    let i = at(&w);
    assert!(w.works.grow(i, |r| {
        r.stage = 2;
        r.step = 0;
    }));
    build::reindex(&mut w);
    ripen(&mut w, &[c], T0);
    assert_eq!(row(&w).grown.len(), 1);
    assert_eq!(row(&w).grown[0].3, None, "its growth counts with no planter");
}

// ── The planter ─────────────────────────────────────────────────────────────────────────────

/// Plan (bold) — A plants at seat 0; B signs in there before the growth: the credit is A's.
#[test]
fn the_planter_is_the_key_captured_at_planting_not_the_seat_at_growth() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    let c = ring(0, 0);
    assert!(plant(&mut w, 0, c, block::CARROT_STAGE_0, T0), "recorded");
    assert_eq!(row(&w).planted, vec![(c, WorkKey::Npub(npub(A)))]);
    persona_bound::rebind(2, Some(B));
    ripen(&mut w, &[c], T0);
    let r = row(&w);
    assert_eq!(r.grown.len(), 1);
    assert_eq!(r.grown[0].3, Some(WorkKey::Npub(npub(A))), "A planted it");
    assert!(r.planted.is_empty(), "growth took the entry");
}

/// A sign-in published between the judge (before the item is taken) and the commit records no planter: the planting
/// stands, and its growth counts with nobody.
#[test]
fn a_planting_made_across_a_sign_in_records_no_planter() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    let c = ring(0, 0);
    let judged = garden::judge_planting(&w, 0, c, block::SAPLING_OAK).expect("a planting in the ring");
    w.place_player_block(c.0, c.1, c.2, block::SAPLING_OAK);
    persona_bound::rebind(2, Some(B));
    assert!(!garden::commit_planting_local(&mut w, &judged, c, block::SAPLING_OAK, T0, || None));
    assert!(row(&w).planted.is_empty());
    assert_eq!(w.get_block(c.0, c.1, c.2), block::SAPLING_OAK, "the planting stands");
}

#[test]
fn the_planter_is_read_before_the_sapling_cell_is_cleared() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    let c = ring(2, 0);
    assert!(plant(&mut w, 0, c, block::SAPLING_OAK, T0));
    grow_tree(&mut w, c, T0);
    let r = row(&w);
    assert!(!r.grown.is_empty());
    assert!(r.grown.iter().all(|g| g.3 == Some(WorkKey::Npub(npub(A)))), "every column the tree tops is A's: {:?}", r.grown);
    assert!(r.planted.is_empty());
}

// ── The set stays current ───────────────────────────────────────────────────────────────────

/// Plan (bold) — a ripe crop broken and a ripe crop of the same kind placed by hand in its cell: the column and its
/// credit are gone; so is one written over by the same block.
#[test]
fn a_hand_placed_replacement_of_the_same_kind_drops_the_column_and_its_credit() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    let (a, b) = (ring(0, 0), ring(1, 0));
    plant(&mut w, 0, a, block::WHEAT_STAGE_0, T0);
    plant(&mut w, 0, b, block::WHEAT_STAGE_0, T0);
    ripen(&mut w, &[a, b], T0);
    assert_eq!(view(&w).columns, 2);
    w.set_block(a.0, a.1, a.2, block::AIR);
    w.place_player_block(a.0, a.1, a.2, block::WHEAT_STAGE_3);
    assert_eq!(view(&w).columns, 1, "a hand-placed replacement inherits nothing");
    w.set_block(b.0, b.1, b.2, block::WHEAT_STAGE_3);
    assert_eq!(view(&w).columns, 0, "any write to the top, the same block too");
    assert!(row(&w).grown.is_empty(), "and no credit stays");
    beats(&mut w, T0, 3);
    assert_eq!(view(&w).columns, 0);
}

#[test]
fn a_felled_tree_loses_its_column() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let c = ring(2, 0);
    w.set_block(c.0, c.1, c.2, block::SAPLING_OAK);
    grow_tree(&mut w, c, T0);
    let before = view(&w).columns;
    assert!(before > 0);
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    let g = row(&w).grown[0].clone();
    let (x, z) = garden::ring_column(lh, STONE, g.0).unwrap();
    w.set_block(x, i32::from(g.2), z, block::AIR);
    assert_eq!(view(&w).columns, before - 1);
    assert!(!row(&w).grown.iter().any(|e| e.0 == g.0));
}

#[test]
fn a_growing_stage_keeps_its_planting_and_a_harvest_drops_it() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    let (a, b) = (ring(0, 0), ring(1, 0));
    plant(&mut w, 0, a, block::WHEAT_STAGE_0, T0);
    plant(&mut w, 0, b, block::WHEAT_STAGE_0, T0);
    w.set_sky_light_at(a.0, a.1, a.2, 15);
    crate::growth::advance_crops(&mut w, T0, false, [a]);
    assert_eq!(w.get_block(a.0, a.1, a.2), block::WHEAT_STAGE_1);
    assert_eq!(row(&w).planted.len(), 2, "a later stage of the same crop keeps the planting");
    w.set_block(b.0, b.1, b.2, block::AIR);
    assert_eq!(row(&w).planted, vec![(a, WorkKey::Npub(npub(A)))], "a harvest drops it");
    w.set_block(a.0, a.1, a.2, block::CARROT_STAGE_2);
    assert!(row(&w).planted.is_empty(), "another crop's stage is no growth of this one");
}

// ── Completion ──────────────────────────────────────────────────────────────────────────────

/// Plan, F11 — 3 kinds over 24 columns completes and 23 does not; a planter with 4 columns in the set grew the garden
/// and one with 3 did not.
#[test]
fn three_kinds_over_24_columns_completes_and_23_does_not() {
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    crops(&mut w, 20, Some(0), 0);
    persona_bound::rebind(2, Some(B));
    crops(&mut w, 3, Some(0), 20);
    assert_eq!((view(&w).columns, view(&w).kinds_now), (23, 3));
    beats(&mut w, T0, 3);
    assert_eq!(stage_step(&w), (2, 0), "23 columns do not");
    persona_bound::rebind(3, None);
    crops(&mut w, 1, Some(1), 23);
    beats(&mut w, T0 + 100, 1);
    assert_eq!(stage_step(&w), (3, 0), "24 do");
    let r = row(&w);
    let grew: Vec<&WorkKey> = r.deeds.iter().filter(|d| d.0 == DEED_GREW).map(|d| &d.2).collect();
    assert_eq!(grew, vec![&WorkKey::Npub(npub(A))], "A planted 20, B 3, Home 1");
    assert!(r.grown.is_empty() && r.planted.is_empty(), "the working figures clear");
    assert_eq!(r.step_started_tick, T0 + 100);
}

#[test]
fn two_kinds_over_40_columns_does_not() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let cells: Vec<Cell> = (0..40).map(|i| ring(-4 + (i % 25), i / 25)).collect();
    for (i, c) in cells.iter().enumerate() {
        w.set_block(c.0, c.1, c.2, if i % 2 == 0 { block::WHEAT_STAGE_0 } else { block::CARROT_STAGE_0 });
    }
    ripen(&mut w, &cells, T0);
    assert_eq!((view(&w).columns, view(&w).kinds_now), (40, 2));
    beats(&mut w, T0, 3);
    assert_eq!(stage_step(&w), (2, 0));
}

/// Plan (bold), the deadlock case — 70 columns saved and reopened: every entry is unverified, the recheck takes 64 a
/// beat, and the step completes on the second beat with no single-beat full recheck.
#[test]
fn a_garden_of_65_or_more_columns_completes_after_a_restore() {
    let _g = WorldsRootGuard::new("works-garden-restore");
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    crops(&mut w, 70, None, 0);
    assert_eq!(view(&w).columns, 70);
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("garden-restore", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("garden-restore", &mut back).unwrap();
    let work = crate::works::holder::WorkRef { place: PLACE, incarnation: 1, id: def::LIGHTHOUSE };
    assert_eq!(back.works_cells.garden.unverified_of(work), 70, "a restore marks every entry unverified");
    beats(&mut back, T0, 1);
    assert_eq!(back.works_cells.garden.last_checks(), RECHECK_BUDGET);
    assert_eq!(stage_step(&back), (2, 0), "6 still unverified");
    beats(&mut back, T0 + 20, 1);
    assert_eq!(stage_step(&back), (3, 0), "completed on the second beat");
}

#[test]
fn the_recheck_verifies_at_most_64_a_beat_world_wide() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let cells = crops(&mut w, 100, None, 0);
    garden::invalidate_all(&mut w);
    // A stale entry: its top no longer holds its kind (a write the funnel never saw).
    let works = std::mem::take(&mut w.works);
    w.set_block(cells[0].0, cells[0].1, cells[0].2, block::AIR);
    w.works = works;
    let work = crate::works::holder::WorkRef { place: PLACE, incarnation: 1, id: def::LIGHTHOUSE };
    beats(&mut w, T0, 1);
    assert_eq!(w.works_cells.garden.last_checks(), 64);
    assert_eq!(w.works_cells.garden.unverified_of(work), 36);
    assert_eq!(view(&w).columns, 99, "the stale entry was dropped when it was re-read");
    beats(&mut w, T0 + 20, 1);
    assert_eq!(w.works_cells.garden.last_checks(), 36);
    assert_eq!(stage_step(&w), (3, 0));
}

#[test]
fn an_evicted_ring_chunk_holds_completion_until_reverified() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let cells = crops(&mut w, 24, None, 0);
    let (cx, cz) = (cells[0].0.div_euclid(16), cells[0].2.div_euclid(16));
    assert!(w.evict_column(cx, cz), "the ring chunk column is evicted");
    beats(&mut w, T0, 3);
    assert_eq!(stage_step(&w), (2, 0), "held while the column is out");
    assert!(w.restore_column(cx, cz));
    let work = crate::works::holder::WorkRef { place: PLACE, incarnation: 1, id: def::LIGHTHOUSE };
    assert!(w.works_cells.garden.unverified_of(work) > 0, "the column's entries wait to be re-read");
    beats(&mut w, T0 + 100, 2);
    assert_eq!(stage_step(&w), (3, 0));
}

// ── The restore and the row ─────────────────────────────────────────────────────────────────

#[test]
fn the_restore_drops_a_planting_whose_cell_holds_no_plant() {
    let _g = WorldsRootGuard::new("works-garden-planted");
    let _p = persona_bound::bound_as(1, Some(A));
    let mut w = at_garden();
    let (a, b) = (ring(0, 0), ring(1, 0));
    plant(&mut w, 0, a, block::SAPLING_OAK, T0);
    plant(&mut w, 0, b, block::SAPLING_OAK, T0);
    let works = std::mem::take(&mut w.works);
    w.set_block(b.0, b.1, b.2, block::STONE);
    w.works = works;
    let slot = crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(8.0, 90.0, 8.0), 1.0);
    save::save_world("garden-planted", &w, std::slice::from_ref(&slot), 42, &[], &[], None, None).unwrap();
    let mut back = World::new();
    save::load_world("garden-planted", &mut back).unwrap();
    assert_eq!(row(&back).planted, vec![(a, WorkKey::Npub(npub(A)))]);
}

#[test]
fn a_planting_or_column_twice_or_outside_the_ring_is_refused_by_the_row_check() {
    let _p = persona_bound::bound_as(1, None);
    let w = at_garden();
    let mut r = row(&w);
    r.planted = vec![(ring(0, 0), WorkKey::Home), (ring(0, 0), WorkKey::Home)];
    assert_eq!(crate::works::state::check_row(&r), Err("a planting twice or outside the garden ring"));
    r.planted = vec![(STONE, WorkKey::Home)];
    assert!(crate::works::state::check_row(&r).is_err(), "the footprint is no ring");
    r.planted.clear();
    r.grown = vec![(456, 1, BASE as i16, None)];
    assert_eq!(crate::works::state::check_row(&r), Err("a grown column twice or outside the garden ring"));
    r.grown = vec![(3, 1, BASE as i16, None), (3, 2, BASE as i16, None)];
    assert!(crate::works::state::check_row(&r).is_err());
    r.grown = vec![(455, 1, BASE as i16, None)];
    assert!(crate::works::state::check_row(&r).is_ok());
}

/// The cap: past 512 plantings a planting is not recorded and its growth counts with no planter.
#[test]
fn past_512_plantings_a_planting_is_not_recorded() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let i = at(&w);
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    let full: Vec<(Cell, WorkKey)> = (0..512).map(|k| {
        let (x, z) = garden::ring_column(lh, STONE, (k % 456) as u16).unwrap();
        ((x, BASE + 2 + (k / 456) as i32, z), WorkKey::Home)
    }).collect();
    assert!(w.works.grow(i, |r| r.planted = full));
    build::reindex(&mut w);
    let c = ring(0, 0);
    w.set_block(c.0, c.1, c.2, block::WHEAT_STAGE_0);
    assert!(!garden::note_planted(&mut w, c, block::WHEAT_STAGE_0, &WorkKey::Home, true, None, T0), "the row is at its cap");
    assert_eq!(row(&w).planted.len(), 512);
}

// ── Mutation round ─────────────────────────────────────────────────────────────────────────

/// A tree that grows under something in a column does not top that column: only a column whose topmost block is one
/// of the tree's cells counts.
#[test]
fn a_tree_column_under_a_roof_does_not_count() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    let c = ring(2, 0);
    w.set_block(c.0, c.1 + 24, c.2, block::STONE);
    w.set_block(c.0, c.1, c.2, block::SAPLING_OAK);
    grow_tree(&mut w, c, T0);
    let lh = def::work(def::LIGHTHOUSE).unwrap();
    let i = garden::ring_index(lh, STONE, c.0, c.2).unwrap();
    let r = row(&w);
    assert!(!r.grown.is_empty(), "the other columns of its canopy count");
    assert!(!r.grown.iter().any(|g| g.0 == i), "the trunk's column has a roof above it");
}

/// The ring's chunk columns must all be present: an evicted ring column with no counted column in it still holds the
/// step.
#[test]
fn an_evicted_ring_column_with_nothing_counted_holds_completion() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_garden();
    crops(&mut w, 24, None, 0);
    // (20, 20) is ring, chunk column (1, 1); the crops are all in z -4..=1, chunk row cz -1 and 0.
    assert!(w.evict_column(1, 1));
    beats(&mut w, T0, 3);
    assert_eq!(stage_step(&w), (2, 0), "held while a ring column is out");
    assert!(w.restore_column(1, 1));
    beats(&mut w, T0 + 100, 2);
    assert_eq!(stage_step(&w), (3, 0));
}

/// Whatever a row held in `planted` and `grown` before its Grown step is gone when a step begins (`build::advance`).
#[test]
fn garden_figures_from_before_the_step_are_cleared_when_it_begins() {
    let _p = persona_bound::bound_as(1, None);
    let mut w = at_step(1, 1);
    let i = at(&w);
    assert!(w.works.grow(i, |r| {
        r.planted = vec![(ring(0, 0), WorkKey::Home)];
        r.grown = vec![(0, 1, BASE as i16, Some(WorkKey::Home))];
    }));
    crate::works::sockets::complete(&mut w, i, T0);
    assert_eq!(stage_step(&w), (2, 0));
    let r = row(&w);
    assert!(r.planted.is_empty() && r.grown.is_empty(), "nothing from before counts");
}
