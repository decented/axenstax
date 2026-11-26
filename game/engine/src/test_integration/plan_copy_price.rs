//! Tier 3 S6a step F1b — the price predicate of decision 8, `places::copy_is_free(world, x, z)`, one term at a
//! time: Creative first (free whatever the pace and the `--no-lend` flag), then free Wood at the plaque's own
//! column, asked through `boons::class_free_at` (a live Place, not removed, alive, its Wood rung Plentiful),
//! never at pace 0 and never in a `--no-lend` process. The plan's named Price tests, which assert the drawn
//! quote and the debit together, need `plan_copy::take_local` and are step F3's
//! (`a_copy_is_priced_at_the_plaques_cell_not_the_takers` among them).
//!
//! The rig is `free_provenance::free_world`: a Survival authority with pace 2 and a founded Place whose Food,
//! Wood, Stone and Iron rungs are Plentiful.

use super::free_provenance::{free_world, key, rungs};
use super::places::FOUNDER;
use crate::block;
use crate::places::state::{Cell, Rung, RungState, FULL};
use crate::places::{copy_is_free, free_here};
use crate::test_harness::TestHost;

const Y: i32 = 64;
const HEARTH: Cell = (44, Y, 44);
const INSIDE: Cell = (42, Y, 42);
const OUTSIDE: Cell = (4000, Y, 4000);

fn free_at(h: &TestHost, c: Cell) -> bool {
    copy_is_free(&h.server.world, c.0, c.2)
}

fn set_rung(h: &mut TestHost, m: Rung, plentiful: bool) {
    let p = h.server.world.places.places.get_mut(&key()).expect("the Place");
    p.rungs[m.index()] = RungState { progress: if plentiful { FULL } else { 0 }, plentiful };
}

#[test]
fn a_copy_is_free_inside_a_place_whose_wood_is_free_and_not_at_a_plaque_outside_it() {
    let h = free_world();
    assert!(free_at(&h, INSIDE), "Wood is free at the plaque's column");
    assert!(!free_at(&h, OUTSIDE), "no Place there");
    // Asked at the plaque's column, whoever asks: the predicate takes the plaque's cell and nothing else.
    assert!(free_here(&h.server.world, INSIDE, block::OAK_PLANKS) && !free_here(&h.server.world, OUTSIDE, block::OAK_PLANKS));
}

#[test]
fn free_stone_or_iron_without_free_wood_leaves_a_copy_paid() {
    let mut h = free_world();
    set_rung(&mut h, Rung::Wood, false);
    assert!(free_here(&h.server.world, INSIDE, block::STONE), "Stone is still free there");
    assert!(!free_at(&h, INSIDE), "only Wood makes a copy free");
    set_rung(&mut h, Rung::Wood, true);
    assert!(free_at(&h, INSIDE), "the control: Wood back, free again");
}

#[test]
fn a_place_gone_quiet_or_whose_hearth_is_broken_gives_no_free_copy() {
    let mut h = free_world();
    h.server.world.places.places.get_mut(&key()).unwrap().life = 100;
    assert!(!free_at(&h, INSIDE), "quiet: the Wood latch alone is not enough");
    rungs(&mut h, true);
    assert!(free_at(&h, INSIDE), "alive again");
    super::places::break_hearth(&mut h.server.world, HEARTH, Some(&FOUNDER), true).expect("broken");
    assert!(h.server.world.places.places.get(&key()).is_none_or(|p| p.removed()), "the Place is removed");
    assert!(!free_at(&h, INSIDE), "a removed Place gives nothing");
}

#[test]
fn a_survival_copy_is_never_free_at_pace_zero_or_in_a_no_lend_process() {
    let mut h = free_world();
    h.server.world.pace = 0;
    assert!(!free_at(&h, INSIDE), "pace 0");
    h.server.world.pace = 2;
    assert!(free_at(&h, INSIDE));
    let _flag = crate::hosted_server::NoLendForTest::on();
    assert!(!free_at(&h, INSIDE), "--no-lend");
}

#[test]
fn a_creative_copy_is_free_at_any_pace_anywhere_and_in_a_no_lend_process() {
    let mut h = free_world();
    h.server.world.places.creative = true;
    for pace in [0, 1, 2] {
        h.server.world.pace = pace;
        assert!(free_at(&h, INSIDE) && free_at(&h, OUTSIDE), "pace {pace}");
    }
    let _flag = crate::hosted_server::NoLendForTest::on();
    assert!(free_at(&h, INSIDE) && free_at(&h, OUTSIDE), "--no-lend");
}
