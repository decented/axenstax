//! Real spread/retract order, including the local bucket's immediate wake.

use super::*;
use crate::block::{AIR, STONE, WATER};

const X: i32 = 15;
const Z: i32 = 8;
const Y: i32 = 10;

fn floor() -> World {
    let mut world = World::new();
    for x in 0..32 {
        for z in 0..16 {
            world.set_block(x, Y - 1, z, STONE);
        }
    }
    world
}

fn pour(world: &mut World, water: &mut WaterSystem, x: i32, y: i32) {
    world.set_block(x, y, Z, WATER);
    water.add_source(x, y, Z);
}

fn collect(world: &mut World, water: &mut WaterSystem, y: i32) {
    collect_at(world, water, X, y);
}

fn collect_at(world: &mut World, water: &mut WaterSystem, x: i32, y: i32) {
    assert!(water.is_source(x, y, Z));
    water.remove_source(x, y, Z);
    world.set_block(x, y, Z, AIR);
    water.notify_block_removed(x, y, Z, world);
}

fn settle(world: &mut World, water: &mut WaterSystem) {
    for _ in 0..128 {
        water.tick_spread(world);
        assert!(water.tick_retract(world).len() <= RETRACT_BUDGET);
        if water.spread_queue.is_empty() && water.retract_queue.is_empty() {
            return;
        }
    }
    panic!("water did not settle");
}

fn assert_dry(world: &World, top: i32) {
    for y in Y..=top {
        for x in 0..32 {
            for z in 0..16 {
                assert_eq!(world.get_block(x, y, z), AIR, "water left at {x},{y},{z}");
                assert_eq!(world.meta_at(x, y, z), 0, "flow meta left at {x},{y},{z}");
            }
        }
    }
}

#[test]
fn bucket_drains_the_seventh_block_even_below_a_long_drop() {
    for top in [Y, Y + 2, Y + 14] {
        let mut w = floor();
        let mut water = WaterSystem::new();
        pour(&mut w, &mut water, X, top);
        settle(&mut w, &mut water);
        assert_eq!(level_at(&w, X + 7, Y, Z), 7);
        assert_eq!(w.get_block(X + 8, Y, Z), AIR);
        collect(&mut w, &mut water, top);
        settle(&mut w, &mut water);
        assert_dry(&w, top);
    }
}

#[test]
fn collecting_while_the_landing_is_spreading_does_not_leave_a_sheet() {
    let mut w = floor();
    let mut water = WaterSystem::new();
    let top = Y + 12;
    pour(&mut w, &mut water, X, top);
    water.tick_spread(&mut w);
    assert!(!water.spread_queue.is_empty());
    assert_eq!(w.get_block(X, Y, Z), WATER);
    collect(&mut w, &mut water, top);
    settle(&mut w, &mut water);
    assert_dry(&w, top);
}

#[test]
fn a_column_rescan_resumes_a_drain_without_the_old_queue() {
    for steps in [0, 1] {
        let mut w = floor();
        let mut water = WaterSystem::new();
        pour(&mut w, &mut water, X, Y);
        settle(&mut w, &mut water);
        collect(&mut w, &mut water, Y);
        for _ in 0..steps {
            water.tick_spread(&mut w);
            water.tick_retract(&mut w);
        }
        assert!(!water.retract_queue.is_empty());
        let mut reopened = WaterSystem::new();
        for cx in [1, 0] {
            reopened.register_column_sources(cx, 0, &w);
        }
        settle(&mut w, &mut reopened);
        assert_dry(&w, Y);
    }
}

#[test]
fn an_evicted_rim_waits_until_restore_to_drain() {
    let mut w = floor();
    let mut water = WaterSystem::new();
    pour(&mut w, &mut water, X, Y);
    settle(&mut w, &mut water);
    water.forget_column(1, 0);
    assert!(w.evict_column(1, 0));
    collect(&mut w, &mut water, Y);
    settle(&mut w, &mut water);
    assert!(!w.is_column_present_at(X + 1, Z));
    assert_eq!(level_at(&w, X + 1, Y, Z), 1, "the dormant column was untouched");
    assert!(w.restore_column(1, 0));
    water.register_column_sources(1, 0, &w);
    settle(&mut w, &mut water);
    assert_dry(&w, Y);
}

#[test]
fn another_source_keeps_its_own_reach_but_cannot_feed_uphill() {
    let mut w = floor();
    let mut water = WaterSystem::new();
    let top = Y + 2;
    pour(&mut w, &mut water, X, top);
    pour(&mut w, &mut water, X + 6, Y);
    settle(&mut w, &mut water);
    assert!(crate::fluids::is_falling_at(&w, X, Y, Z));
    collect(&mut w, &mut water, top);
    settle(&mut w, &mut water);
    assert!(water.is_source(X + 6, Y, Z));
    for y in Y + 1..=top {
        assert_eq!(w.get_block(X, y, Z), AIR, "the lower pool cannot feed the fall");
    }
    for x in X - 7..=X + 13 {
        let distance = (x - X - 6).unsigned_abs();
        if distance <= 7 {
            assert_eq!(w.get_block(x, Y, Z), WATER, "retained at {x}");
            assert_eq!(u32::from(level_at(&w, x, Y, Z)), distance);
        } else {
            assert_eq!(w.get_block(x, Y, Z), AIR, "beyond the second source at {x}");
        }
    }
}

#[test]
fn a_later_pour_strengthens_existing_flow_before_the_first_source_is_taken() {
    for start in [0, X] {
        let mut w = floor();
        let mut water = WaterSystem::new();
        let end = start + 8;
        for x in start..=end {
            w.set_block(x, Y, Z - 1, STONE);
            w.set_block(x, Y, Z + 1, STONE);
        }
        w.set_block(start - 1, Y, Z, STONE);
        w.set_block(end + 1, Y, Z, STONE);
        pour(&mut w, &mut water, start, Y);
        settle(&mut w, &mut water);
        assert_eq!(level_at(&w, end - 1, Y, Z), 7);
        assert_eq!(w.get_block(end, Y, Z), AIR);
        pour(&mut w, &mut water, end, Y);
        settle(&mut w, &mut water);
        assert_eq!(level_at(&w, end - 1, Y, Z), 1);
        collect_at(&mut w, &mut water, start, Y);
        settle(&mut w, &mut water);
        assert_eq!(w.get_block(start, Y, Z), AIR);
        assert!(water.is_source(end, Y, Z));
        for x in start + 1..end {
            assert_eq!(w.get_block(x, Y, Z), WATER, "missing flow at {x}");
            assert_eq!(level_at(&w, x, Y, Z), (end - x) as u8);
            assert!(!water.is_source(x, Y, Z));
        }
        collect_at(&mut w, &mut water, end, Y);
        settle(&mut w, &mut water);
        for x in start..=end {
            assert_eq!(w.get_block(x, Y, Z), AIR, "orphan at {x}");
            assert_eq!(w.meta_at(x, Y, Z), 0);
        }
    }
}

fn saved_edge() -> World {
    let mut w = World::new();
    for level in 1..=7 {
        let x = X + 1 - level;
        w.set_block(x, Y - 1, Z, STONE);
        w.set_block(x, Y, Z, WATER);
        w.set_meta((x, Y, Z), crate::fluids::flow_meta(level as u8));
    }
    w
}

#[test]
fn a_missing_pristine_neighbour_gets_a_chance_to_supply_the_saved_edge() {
    for lake in [false, true] {
        let mut w = saved_edge();
        let mut water = WaterSystem::new();
        water.register_column_sources(0, 0, &w);
        water.retract_queue.push_back((X - 1, Y, Z));
        settle(&mut w, &mut water);
        assert_eq!(level_at(&w, X, Y, Z), 1);
        assert_eq!(level_at(&w, X - 6, Y, Z), 7);
        assert!(!w.is_column_present_at(X + 1, Z));
        w.with_worldgen(|w| {
            w.set_block(X + 1, Y - 1, Z, STONE);
            if lake {
                w.set_block(X + 1, Y, Z, WATER);
            }
        });
        water.register_column_sources(1, 0, &w);
        settle(&mut w, &mut water);
        assert_eq!(water.is_source(X + 1, Y, Z), lake);
        for x in X - 6..=X {
            assert_eq!(w.get_block(x, Y, Z), if lake { WATER } else { AIR });
            assert_eq!(level_at(&w, x, Y, Z), if lake { (X + 1 - x) as u8 } else { 0 });
        }
    }
}

#[test]
fn joined_registration_indexes_only_sources_and_leaves_unsupported_flow_to_the_host() {
    let mut w = saved_edge();
    let mut water = WaterSystem::new();
    w.set_block(4, Y, Z, WATER);
    w.set_block(6, Y, Z, WATER);
    w.set_meta((6, Y, Z), crate::fluids::falling_meta());
    w.set_block(X, Y, Z, AIR);
    w.set_meta((X, Y, Z), 0);
    water.register_joined_column_sources(0, 0, &w);
    assert_eq!(water.digest_view(), (vec![(4, Y, Z)], vec![], vec![]));
    settle(&mut w, &mut water);
    assert_eq!(w.get_block(6, Y, Z), WATER);
    assert_eq!(level_at(&w, X - 1, Y, Z), 2);
}

#[test]
fn surviving_flow_refills_a_collected_source_and_reaches_past_the_old_rim() {
    let mut w = floor();
    let mut water = WaterSystem::new();
    pour(&mut w, &mut water, X, Y);
    settle(&mut w, &mut water);
    crate::fluids::place_source(&mut w, &mut water, &mut crate::lava::LavaSystem::new(), (X + 4, Y, Z), WATER);
    assert_eq!(w.meta_at(X + 4, Y, Z), 0);
    settle(&mut w, &mut water);
    assert_eq!(level_at(&w, X + 11, Y, Z), 7);
    collect(&mut w, &mut water, Y);
    settle(&mut w, &mut water);
    assert_eq!(w.get_block(X, Y, Z), WATER);
    assert_eq!(level_at(&w, X, Y, Z), 4);
    collect_at(&mut w, &mut water, X + 4, Y);
    settle(&mut w, &mut water);
    assert_dry(&w, Y);
}

#[test]
fn a_queued_six_cannot_extend_a_rim_that_is_now_seven() {
    let mut w = floor();
    let mut water = WaterSystem::new();
    pour(&mut w, &mut water, X, Y);
    settle(&mut w, &mut water);
    water.spread_queue.push_back((X + 7, Y, Z, 6));
    settle(&mut w, &mut water);
    assert_eq!(w.get_block(X + 8, Y, Z), AIR);
    assert_eq!(w.get_block(X + 7, Y, Z + 1), AIR);
}
