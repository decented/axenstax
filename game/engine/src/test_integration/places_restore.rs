//! Tier 3 S1 step 4b — restore must not change the future (T §11.1): an uninterrupted run, a run
//! saved and loaded, and a run Keep-checkpointed and restored through the `authority_checkpoint`
//! API make the same decisions at every later step.
//!
//! Three active Places with touched columns, every footprint column loaded in every run, mobs off
//! (the ECS is emptied before each tick), bodies standing still on a stone platform, no Feast. The
//! uninterrupted run's natural-top memo is warm; the restored runs' are cold. Two saves are made in
//! the one run: on the step before a recount (tick 23,200; the next is 23,220) and on the step before
//! a day mark (tick 23,980; the day turns at 24,000). One Place's Shelf began its day full, holds 80
//! at the first save, and falls to 60 just after it; another's does the same round the second.
//! The runs begin at tick 22,000 (the counter is set before anything stands), so the first day
//! mark is two minutes of ticks away, not twenty.

use glam::Vec3;

use super::authority_checkpoint::{persist_and_checkpoint, restore, sign_in};
use super::twin_run::add_joiner;
use crate::authorship::AuthorKey;
use crate::block;
use crate::chest::{ChestData, ChestTier};
use crate::item::ItemStack;
use crate::places::state::{Places, PlaceKey, FOOTPRINT_COLUMNS};
use crate::save::{self, world_dir, WorldMeta, WorldsRootGuard};
use crate::shelf::is_looted;
use crate::test_harness::{TestConfig, TestHost};
use crate::world::World;

const SEED: u32 = 4242;
const NAME: &str = "places-restore-equivalence";
/// The Places' keys. Their footprints (9 x 9 columns) are apart.
const KEYS: [PlaceKey; 3] = [PlaceKey::new(10, 10), PlaceKey::new(20, 10), PlaceKey::new(10, 20)];
/// Where the runs begin, so the first day mark (tick 24,000) and recounts are near.
const START: u64 = 22_000;
const SAVE_BEFORE_RECOUNT: u64 = 23_200;
const SAVE_BEFORE_DAY_MARK: u64 = 23_980;
/// A full wrap of the scan order is 81 steps (1,620 ticks): each run lasts past one.
const END_OF_FIRST: u64 = SAVE_BEFORE_RECOUNT + 1_700;
const END_OF_SECOND: u64 = SAVE_BEFORE_DAY_MARK + 1_700;
/// The first rung's progress each Place starts with: no crop, animal or Works block supplies it, so it falls.
const SEEDED_PROGRESS: u32 = 900_000_000;
/// The Y the platforms, Hearths and Shelves are on.
const Y: i32 = 201;

fn hearth_of(key: PlaceKey) -> (i32, i32, i32) {
    (key.cx * 16 + 8, Y, key.cz * 16 + 8)
}

fn body_of(key: PlaceKey) -> Vec3 {
    let h = hearth_of(key);
    Vec3::new(h.0 as f32 + 2.5, Y as f32, h.2 as f32 + 2.5)
}

/// The Shelf cell of Place `i`.
fn shelf_of(i: usize) -> (i32, i32, i32) {
    let h = hearth_of(KEYS[i]);
    (h.0 - 2, Y, h.2)
}

fn hold(w: &mut World, cell: (i32, i32, i32), held: usize) {
    for (i, slot) in w.chest_at_mut(cell).expect("a Shelf").slots.iter_mut().enumerate() {
        *slot = (i < held).then(|| ItemStack::new_block(block::STONE, 2));
    }
}

/// The scripted events, applied just before tick `tick` runs, in every run alike.
fn script(h: &mut TestHost, tick: u64) {
    let w = &mut h.server.world;
    match tick {
        23_190 => hold(w, shelf_of(1), 17), // 80 of 127
        23_201 => hold(w, shelf_of(1), 13), // 61: under half of the full day's start, looted
        23_970 => hold(w, shelf_of(2), 17),
        23_981 => hold(w, shelf_of(2), 13),
        _ => {}
    }
}

/// One tick, mobs off.
fn step(h: &mut TestHost, tick: u64) {
    script(h, tick);
    h.server.ecs.clear();
    h.server.tick();
    assert_eq!(h.server.tick_counter, tick);
}

/// A server with every footprint column loaded and bodies in the Places (what a server holds round
/// bodies standing in them once streaming has settled).
fn ready(mut h: TestHost) -> TestHost {
    h.server.simulates_block_machines = true;
    for key in KEYS {
        for i in 0..FOOTPRINT_COLUMNS {
            let (cx, cz) = key.column_at(i).unwrap();
            h.server.ensure_column_loaded(cx, cz);
        }
    }
    h
}

fn bodies(h: &mut TestHost) {
    while h.server.players.len() < KEYS.len() {
        let at = body_of(KEYS[h.server.players.len()]);
        add_joiner(h, at);
    }
    for (sp, key) in h.server.players.iter_mut().zip(KEYS) {
        sp.connected = true;
        if !sp.is_present_and_alive() {
            sp.enter_world();
        }
        sp.player.pos = body_of(key);
    }
    sign_in(h);
}

fn the_run() -> TestHost {
    let mut h = ready(TestHost::start_seeded(
        TestConfig { seed: SEED, world_name: NAME.into(), do_initial_load: true, ..TestConfig::default() },
        1,
    ));
    let mut meta = WorldMeta::new(NAME);
    meta.pace = 2;
    meta.seed = SEED;
    meta.worldgen_version = h.server.world.generator.version();
    save::save_world_meta(NAME, &meta).unwrap();
    h.server.world.pace = 2;
    h.server.tick_counter = START;
    let founder = AuthorKey::Npub("npub1founder".into());
    for (i, key) in KEYS.into_iter().enumerate() {
        let hearth = hearth_of(key);
        let w = &mut h.server.world;
        for x in hearth.0 - 3..=hearth.0 + 3 {
            for z in hearth.2 - 3..=hearth.2 + 3 {
                w.set_block(x, Y - 1, z, block::STONE);
            }
        }
        // Touched columns: a stone in each of the five columns along the footprint's x axis.
        for dx in -2..=2 {
            w.set_block((key.cx + dx) * 16 + 3, Y, key.cz * 16 + 3, block::STONE);
        }
        super::places::place_hearth(w, hearth, &founder).expect("the Hearth founds a Place");
        // A rung part-way up, so the fall each step (which reads the Place's `strain2`) is a state to compare.
        w.places.places.get_mut(&key).expect("the Place").rungs[0].progress = SEEDED_PROGRESS;
        if i > 0 {
            let cell = shelf_of(i);
            w.place_player_block(cell.0, cell.1, cell.2, block::COMMONS_SHELF);
            w.insert_chest(cell, ChestData::for_tier(ChestTier::Shelf));
            hold(w, cell, 27);
        }
    }
    bodies(&mut h);
    h
}

/// A run loaded from the world folder the save wrote (a restart of the server).
fn loaded() -> TestHost {
    let mut h = ready(TestHost::start_seeded(
        TestConfig { seed: SEED, world_name: NAME.into(), do_initial_load: true, ..TestConfig::default() },
        1,
    ));
    bodies(&mut h);
    h
}

/// A run restored from a Keep checkpoint.
fn checkpointed(from: &TestHost, bytes: &[u8]) -> TestHost {
    let mut h = ready(TestHost::adopt(restore(from, bytes).expect("the checkpoint restores")));
    bodies(&mut h);
    h
}

fn table(h: &TestHost) -> Places {
    let mut p = h.server.world.places.clone();
    p.creative = false;
    p
}

fn shelf_bytes(h: &TestHost) -> [u8; 2] {
    [1, 2].map(|i| h.server.world.meta_at(shelf_of(i).0, shelf_of(i).1, shelf_of(i).2))
}

/// The restored run is, in what the Places step decides, the uninterrupted one.
fn agree(label: &str, a: &TestHost, r: &TestHost) {
    assert_eq!(r.server.tick_counter, a.server.tick_counter, "{label}: the clock");
    assert_eq!(shelf_bytes(a), shelf_bytes(r), "{label}: the Shelves' bytes and looted marks");
    let (ta, tr) = (table(a), table(r));
    if ta != tr {
        for key in KEYS {
            assert_eq!(ta.places.get(&key), tr.places.get(&key), "{label}: the Place at {key:?}");
        }
        assert_eq!(ta, tr, "{label}: the table");
    }
}

fn all_columns_loaded(h: &TestHost, label: &str) {
    for key in KEYS {
        for i in 0..FOOTPRINT_COLUMNS {
            let (cx, cz) = key.column_at(i).unwrap();
            assert!(h.server.world.column_holds_blocks(cx, cz), "{label}: column ({cx}, {cz}) is loaded");
        }
    }
}

#[test]
fn a_saved_and_restored_world_makes_the_same_later_decisions() {
    let _root = WorldsRootGuard::new("places-restore");
    let mut a = the_run();
    // (name, run, the tick it ends at)
    let mut restored: Vec<(&str, TestHost, u64)> = Vec::new();
    // What the uninterrupted run held at each save: (Life, first rung's progress) per Place.
    let mut at_save: Vec<[(u16, u32); 3]> = Vec::new();
    let held = |a: &TestHost| KEYS.map(|k| {
        let p = &a.server.world.places.places[&k];
        (p.life, p.rungs[0].progress)
    });
    for tick in START + 1..=END_OF_SECOND {
        step(&mut a, tick);
        for (_, r, end) in restored.iter_mut() {
            if tick <= *end {
                step(r, tick);
            }
        }
        // The saves are where they say: a recount is due on the very next step, and the day turns on it.
        let counted = |a: &TestHost| KEYS.map(|k| a.server.world.places.places[&k].counted_tick);
        let day_marked = |a: &TestHost| KEYS.map(|k| a.server.world.places.places[&k].day_marked);
        if tick == SAVE_BEFORE_RECOUNT {
            for (key, c) in KEYS.into_iter().zip(counted(&a)) {
                let due = c.expect("counted at its first step") + 1_200;
                assert!(due > tick && due <= tick + 20, "{key:?}: the recount is due on the next step, counted {c:?}");
            }
        }
        if tick == SAVE_BEFORE_RECOUNT + 20 {
            assert!(counted(&a).iter().all(|c| *c == Some(tick)), "the step after the first save recounts");
        }
        if tick == SAVE_BEFORE_DAY_MARK {
            assert_eq!(day_marked(&a), [0; 3], "no day mark yet: the day turns at the next step");
        }
        if tick == SAVE_BEFORE_DAY_MARK + 20 {
            assert_eq!(day_marked(&a), [1; 3], "the day mark is taken on the step after the second save");
        }
        if tick % 20 == 0 {
            for (label, r, end) in &restored {
                if tick <= *end {
                    agree(&format!("{label} at {tick}"), &a, r);
                }
            }
        }
        if tick == SAVE_BEFORE_RECOUNT || tick == SAVE_BEFORE_DAY_MARK {
            let first = tick == SAVE_BEFORE_RECOUNT;
            let bytes = persist_and_checkpoint(&mut a);
            at_save.push(held(&a));
            // Save and load: the folder the save wrote, opened as a restart opens it.
            let l = loaded();
            // Checkpoint and restore: the Keep's own API.
            let c = checkpointed(&a, &bytes);
            let (ll, cl, end) = if first {
                ("loaded before the recount", "restored before the recount", END_OF_FIRST)
            } else {
                ("loaded before the day mark", "restored before the day mark", END_OF_SECOND)
            };
            for (label, r) in [(ll, &l), (cl, &c)] {
                all_columns_loaded(r, label);
                agree(&format!("{label}, straight after the restore"), &a, r);
                assert_eq!(r.server.players.iter().filter(|p| p.is_present_and_alive()).count(), KEYS.len(), "{label}: bodies");
            }
            restored.push((ll, l, end));
            restored.push((cl, c, end));
        }
    }
    all_columns_loaded(&a, "uninterrupted");

    // The comparison was not idle: in the window after the saves the runs recounted, took the day
    // mark, and the Shelves turned looted.
    let w = &a.server.world;
    assert_eq!(restored.len(), 4);
    for key in KEYS {
        let p = &w.places.places[&key];
        assert_eq!(p.day_marked, 1, "{key:?}: the day mark");
        assert!(p.counted_tick.is_some_and(|t| t > SAVE_BEFORE_DAY_MARK + 400), "{key:?}: recounted after both saves");
        assert!(p.columns.iter().filter(|c| c.scanned()).count() >= 81, "{key:?}: every column scanned");
    }
    assert!(is_looted(shelf_bytes(&a)[0]) && is_looted(shelf_bytes(&a)[1]), "both Shelves fell to 60: looted");
    let end = held(&a);
    assert_eq!(at_save.len(), 2);
    for (i, key) in KEYS.into_iter().enumerate() {
        assert!(end[i].1 < at_save[1][i].1 && at_save[1][i].1 < at_save[0][i].1, "{key:?}: the rung kept falling after each save");
        assert!(w.places.places[&key].life_known, "{key:?}: Life is known");
    }
    assert!(end != at_save[1] && end != at_save[0], "Life and progress moved after each save");
    let strain = |i: usize| w.places.places[&KEYS[i]].strain2;
    assert!(strain(1) > strain(0) && strain(2) > strain(0), "a looted Shelf strains the Place at its day mark");
    let _ = world_dir(NAME);
}
