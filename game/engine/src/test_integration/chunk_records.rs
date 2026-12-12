//! Tier 3 S3 step C4 (T §11.2, "Chunk records" and "Interrupted saves") — a chunk's free bits are
//! saved in that chunk's own file, through the one codec (`chunk_record`), at every site that writes,
//! reads or binds a chunk file, so a free block is never read as paid after a save, a load, an
//! export, a handover or a save cut short.
//!
//! The saves are driven at their three real sites through the S1 rig (`places_interrupted::Rig`: the
//! manual save, the autosave and the dedicated server's save, each cut after any number of chunk
//! files and before `world.dat` by `save::SAVE_CUT_AFTER_CHUNKS`). Every interrupted-save test also
//! checks that the standing free blocks still carry their bit after the reload, and that a free block
//! drops nothing and a paid one drops (`break_drops::break_yield`, read the way a break reads it).

use glam::Vec3;

use super::places::{lived_days, place_hearth, FOUNDER};
use super::places_interrupted::{Rig, Site, SITES};
use crate::block::{self, BlockId};
use crate::meta::Facing;
use crate::places::state::{Cell, Machine, PlaceKey};
use crate::places::step::StepReads;
use crate::places::works;
use crate::player_slot::PlayerSlot;
use crate::save::{self, WorldsRootGuard, SAVE_CUT_AFTER_CHUNKS, LEGACY_CUT_AFTER_CHUNKS};
use crate::test_harness::TestHost;
use crate::world::World;

// ── Fixtures ──────────────────────────────────────────────────────────

/// Three chunks (25, 4, 25), (28, 4, 25) and (25, 4, 28) in the rig's world, away from its Hearth cell.
const F1: Cell = (410, 64, 410);
const PF: Cell = (411, 64, 410);
const FP: Cell = (450, 64, 410);
const P2: Cell = (451, 64, 410);
const F3: Cell = (410, 64, 450);
const P3: Cell = (411, 64, 450);

fn put(w: &mut World, c: Cell, b: BlockId, free: bool) {
    w.place_player_block_as_deciding(c.0, c.1, c.2, b, None, free);
}

fn wipe(w: &mut World, c: Cell) {
    w.set_block(c.0, c.1, c.2, block::AIR);
    w.set_placed(c.0, c.1, c.2, false);
}

fn is_free(w: &World, c: Cell) -> bool {
    w.is_free_cell(c.0, c.1, c.2)
}

/// What a break yields at `c` with the bit the world holds: does it drop anything?
fn drops(probe: &TestHost, w: &World, c: Cell) -> bool {
    let y = crate::break_drops::break_yield(
        w,
        &probe.server.registry,
        w.get_block(c.0, c.1, c.2),
        c,
        None,
        0,
        &probe.server.pop_keys(),
        is_free(w, c),
    );
    !y.drops.is_empty() || y.gem.is_some()
}

fn probe() -> TestHost {
    TestHost::start_with(crate::test_harness::TestConfig::default())
}

/// The block and the free bit a cell holds.
fn pair(w: &World, c: Cell) -> (BlockId, bool) {
    (w.get_block(c.0, c.1, c.2), is_free(w, c))
}

/// Every standing block drops nothing when its bit is set and something when it is not.
fn assert_drops_follow_the_bit(p: &TestHost, w: &World, cells: &[Cell], label: &str) {
    for &c in cells {
        if w.get_block(c.0, c.1, c.2) != block::AIR {
            assert_eq!(drops(p, w, c), !is_free(w, c), "{label}: {c:?} drops exactly when it is paid");
        }
    }
}

/// The chunk states the main scenario moves between: one free block stays, one free becomes paid,
/// one paid becomes free, one paid stays, one free is new.
fn state_one(w: &mut World) {
    put(w, F1, block::OAK_LOG, true);
    put(w, PF, block::OAK_LOG, true);
    put(w, FP, block::OAK_LOG, false);
    put(w, P2, block::OAK_LOG, false);
    put(w, P3, block::OAK_LOG, false);
}

fn state_two(w: &mut World) {
    wipe(w, PF);
    put(w, PF, block::OAK_PLANKS, false);
    wipe(w, FP);
    put(w, FP, block::OAK_PLANKS, true);
    put(w, F3, block::OAK_LOG, true);
}

const ONE: [(Cell, BlockId, bool); 5] = [
    (F1, block::OAK_LOG, true),
    (PF, block::OAK_LOG, true),
    (FP, block::OAK_LOG, false),
    (P2, block::OAK_LOG, false),
    (P3, block::OAK_LOG, false),
];

const TWO: [(Cell, BlockId, bool); 6] = [
    (F1, block::OAK_LOG, true),
    (PF, block::OAK_PLANKS, false),
    (FP, block::OAK_PLANKS, true),
    (P2, block::OAK_LOG, false),
    (P3, block::OAK_LOG, false),
    (F3, block::OAK_LOG, true),
];

fn assert_state(w: &World, want: &[(Cell, BlockId, bool)], label: &str) {
    for &(c, b, free) in want {
        assert_eq!(pair(w, c), (b, free), "{label}: {c:?}");
        assert!(w.is_placed(c.0, c.1, c.2), "{label}: {c:?} is still placed");
    }
}

const ALL: [Cell; 6] = [F1, PF, FP, P2, P3, F3];

// ── The codec at every writer and reader ──────────────────────────────

#[test]
fn free_provenance_survives_every_chunk_writer_and_reader() {
    let p = probe();
    // The manual save, the first save, the autosave and the server's save, each loaded again.
    for site in SITES {
        let _root = WorldsRootGuard::new(&format!("c4-writers-{site:?}").to_lowercase());
        let mut rig = Rig::new(site, "c4w");
        state_one(rig.world());
        // A third chunk is in the evicted store when it is saved: the writers write it from there.
        assert!(rig.world().evict_column(25, 28), "{site:?}: the column holding P3 is evicted");
        rig.save().expect("a first save (or the first autosave) is whole");
        let w = rig.load();
        assert_state(&w, &ONE, &format!("{site:?} first save"));
        assert_eq!(w.free_cells.len(), 1, "{site:?}: the free bits are the one chunk's");
        // A later save (the manual save over an existing world, the server's non-first save): bits move.
        state_two(rig.world());
        rig.save().expect("a later save is whole");
        let w = rig.load();
        assert_state(&w, &TWO, &format!("{site:?} later save"));
        assert_drops_follow_the_bit(&p, &w, &ALL, &format!("{site:?}"));
    }

    // A Keep checkpoint and its restore: the manifest and the stored records bind the record, so the
    // restore verifies the chunk files it reads and brings the bits back.
    {
        let _root = WorldsRootGuard::new("c4-keep");
        let mut a = super::authority_checkpoint::fixture("c4-keep", 1);
        state_one(&mut a.server.world);
        assert!(a.server.world.evict_column(25, 28));
        let bytes = super::authority_checkpoint::persist_and_checkpoint(&mut a);
        let b = super::authority_checkpoint::restore(&a, &bytes).expect("the checkpoint restores");
        assert_state(&b.world, &ONE, "keep restore");
        assert_eq!(a.server.world.free_cells.len(), b.world.free_cells.len(), "keep restore: the same masks");
    }

    // An export and an import, and the web save and the web play path.
    {
        let mut w = World::new();
        state_one(&mut w);
        assert!(w.evict_column(25, 28));
        let meta = save::WorldMeta::new("c4-export");
        let shared = crate::world_archive::pack_world_for_export(&meta, crate::world_archive::tests::minimal_world_save(42), &w, &[])
            .expect("exports");
        let mut got = World::new();
        crate::world_archive::unpack_world_for_import(&shared, &mut got).expect("imports");
        assert_state(&got, &ONE, "export and import");
        let blob = crate::world_archive::pack_world(&meta, &crate::world_archive::tests::minimal_world_save(42), &w, &[]).expect("packs");
        let mut played = World::new();
        crate::world_archive::unpack_world_to_play(&blob, &mut played).expect("the web play path reads it");
        assert_state(&played, &ONE, "web save and play");
        let mut lenient = World::new();
        crate::world_archive::unpack_world(&blob, &mut lenient).expect("the lenient reader reads it");
        assert_state(&lenient, &ONE, "unpack_world");
    }

    // A handover pack and its import (the pack's three inputs and the import's member check).
    crate::handover::checkpoint::tests::free_provenance_through_a_handover();
}

// ── Interrupted saves ─────────────────────────────────────────────────

/// Run `check` for every cut point of a save: the setup state is saved whole, the change is made in
/// memory, and the save of it is cut after `k` chunk files, for every `k` until a save is whole. `check`
/// gets `k` (`usize::MAX` for the whole save) and the world a fresh start loads. Returns how many
/// saves were cut.
fn for_every_cut(
    site: Site,
    tag: &str,
    setup: impl Fn(&mut World),
    change: impl Fn(&mut World),
    mut check: impl FnMut(usize, &World),
) -> usize {
    for k in 0.. {
        let mut rig = Rig::new(site, &format!("{tag}-{k}"));
        setup(rig.world());
        rig.save().expect("the first save is whole");
        change(rig.world());
        SAVE_CUT_AFTER_CHUNKS.with(|c| c.set(Some(k)));
        let result = rig.save();
        SAVE_CUT_AFTER_CHUNKS.with(|c| c.set(None));
        let whole = result.is_ok();
        check(if whole { usize::MAX } else { k }, &rig.load());
        if whole {
            return k;
        }
    }
    unreachable!()
}

#[test]
fn an_interrupted_save_never_reads_a_free_block_as_paid() {
    let p = probe();
    let _root = WorldsRootGuard::new("c4-interrupted");
    for site in SITES {
        let cuts = for_every_cut(site, "c4-int", state_one, state_two, |k, w| {
            let label = format!("{site:?}, cut after {k} chunk file(s)");
            assert_state(w, if k == usize::MAX { &TWO } else { &ONE }, &label);
            // All chunks agree with the same save, including their free bits.
            let x_new = w.get_block(PF.0, PF.1, PF.2) == block::OAK_PLANKS;
            let y_new = w.get_block(FP.0, FP.1, FP.2) == block::OAK_PLANKS;
            let z_new = w.get_block(F3.0, F3.1, F3.2) == block::OAK_LOG;
            for (c, b_one, f_one, b_two, f_two, new) in [
                (F1, block::OAK_LOG, true, block::OAK_LOG, true, x_new),
                (PF, block::OAK_LOG, true, block::OAK_PLANKS, false, x_new),
                (FP, block::OAK_LOG, false, block::OAK_PLANKS, true, y_new),
                (P2, block::OAK_LOG, false, block::OAK_LOG, false, y_new),
                (P3, block::OAK_LOG, false, block::OAK_LOG, false, z_new),
                (F3, block::AIR, false, block::OAK_LOG, true, z_new),
            ] {
                let want = if new { (b_two, f_two) } else { (b_one, f_one) };
                assert_eq!(pair(w, c), want, "{label}: {c:?} (chunk {})", if new { "new" } else { "old" });
            }
            // The standing free blocks kept their bit (F1 in both versions), and the rule at a break.
            assert!(is_free(w, F1), "{label}: the free block that stood throughout is still free");
            assert_drops_follow_the_bit(&p, w, &ALL, &label);
            if k == 0 {
                assert!(!x_new && !y_new && !z_new, "{label}: nothing was written");
            }
            if k == usize::MAX {
                assert!(x_new && y_new && z_new, "{label}: the whole save is the new state");
            }
        });
        assert!(cuts >= 3, "{site:?}: the loop cut the save at several points ({cuts})");
    }
}

#[test]
fn a_free_block_moved_across_a_chunk_border_survives_an_interrupted_save() {
    // No classed block can fall (T §6.2: only Wood, Stone and Iron are classed, and none of them is a
    // falling block), so the fall is covered by the pure carry test
    // `falling_blocks::tests::a_forced_free_bit_travels_with_a_falling_block`. The piston case is driven
    // here: a free log at x = 415 (chunk 25) is pushed to x = 416 (chunk 26).
    let p = probe();
    let (piston, log, beyond) = ((414, 64, 420), (415, 64, 420), (416, 64, 420));
    let setup = |w: &mut World| {
        w.set_block(piston.0, piston.1, piston.2, block::PISTON);
        w.set_meta(piston, 5); // facing +X
        put(w, log, block::OAK_LOG, true);
        put(w, (417, 64, 420), block::OAK_LOG, false); // keeps the second chunk non-empty
    };
    let push = |w: &mut World| {
        crate::piston::extend(w, piston, 5);
    };
    let logs = |w: &World| [log, beyond].into_iter().filter(|c| w.get_block(c.0, c.1, c.2) == block::OAK_LOG).collect::<Vec<_>>();
    let _root = WorldsRootGuard::new("c4-border");
    for site in SITES {
        // Every cut point of the real save.
        let cuts = for_every_cut(site, "c4-border", setup, push, |k, w| {
            assert_eq!(logs(w), vec![if k == usize::MAX { beyond } else { log }]);
            for c in logs(w) {
                assert!(is_free(w, c), "{site:?}, cut after {k}: the log at {c:?} is free");
                assert!(!drops(&p, w, c), "{site:?}, cut after {k}: the log at {c:?} drops nothing");
            }
        });
        assert!(cuts >= 2, "{site:?}: cut at more than one point");

        // The two deterministic cuts: only the first chunk written, then only the second. The cut save
        // writes both chunk files (world.dat is the old one); the old file of the one that "did not make
        // it" is put back over its new one.
        for (new_one, old_one, label) in [((25, 4, 26), (26, 4, 26), "only the first chunk"), ((26, 4, 26), (25, 4, 26), "only the second chunk")] {
            let mut rig = Rig::new(site, &format!("c4-border-{label}"));
            setup(rig.world());
            rig.save().expect("whole");
            let old_files = rig.chunk_files();
            push(rig.world());
            LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(old_files.len())));
            assert!(rig.save().is_err(), "{site:?}: the save was cut after every chunk file");
            LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
            let name = format!("{}_{}_{}.chunk", old_one.0, old_one.1, old_one.2);
            let keep_old: Vec<_> = old_files.iter().filter(|(path, _)| path.file_name().is_some_and(|n| *n == *name)).cloned().collect();
            assert_eq!(keep_old.len(), 1, "{site:?}: the old file of chunk {old_one:?} exists");
            rig.put_back_chunk_files(&keep_old);
            let w = rig.load();
            let standing = logs(&w);
            // Only the first chunk new: the head stands at 415 and nothing at 416 (in neither chunk).
            // Only the second new: the old first chunk still holds the log at 415 and the new one has it at 416.
            let expected = if new_one == (25, 4, 26) { 0 } else { 2 };
            assert_eq!(standing.len(), expected, "{site:?}, {label}: the log is in neither chunk or in both");
            for c in standing {
                assert!(is_free(&w, c), "{site:?}, {label}: the log at {c:?} is free");
                assert!(!drops(&p, &w, c), "{site:?}, {label}: and drops nothing");
            }
        }
    }
}

#[test]
fn repeated_interrupted_autosaves_keep_free_provenance() {
    let p = probe();
    let _root = WorldsRootGuard::new("c4-repeat");
    let name = "c4-repeat";
    let slot = PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0);
    let manual = |w: &World| save::save_world(name, w, std::slice::from_ref(&slot), 42, &[], &[], None, None);
    let autosave = |w: &World| save::autosave_world(name, w, std::slice::from_ref(&slot), 42, &[], &[], None, None);
    let snapshot = |w: &World| ALL.map(|c| pair(w, c));
    let mut history: Vec<[(BlockId, bool); 6]> = Vec::new();

    let mut w = World::new();
    state_one(&mut w);
    manual(&w).expect("the manual save");
    let manual_state = snapshot(&w);
    history.push(manual_state);

    // A whole autosave first, so there is an autosave to be cut over; then three cut at different points.
    state_two(&mut w);
    autosave(&w).expect("a whole autosave");
    history.push(snapshot(&w));
    let loaded = |label: &str| {
        let mut got = World::new();
        save::load_autosave(name, &mut got).unwrap_or_else(|e| panic!("{label}: the autosave loads: {e}"));
        got
    };
    let changes: [&dyn Fn(&mut World); 3] = [
        &|w| {
            wipe(w, F1);
            put(w, F1, block::OAK_PLANKS, false);
        },
        &|w| {
            wipe(w, P2);
            put(w, P2, block::OAK_LOG, true);
            wipe(w, F3);
            put(w, F3, block::OAK_PLANKS, false);
        },
        &|w| {
            wipe(w, P3);
            put(w, P3, block::OAK_LOG, true);
            wipe(w, PF);
            put(w, PF, block::OAK_LOG, true);
        },
    ];
    for (k, change) in changes.iter().enumerate() {
        change(&mut w);
        history.push(snapshot(&w));
        SAVE_CUT_AFTER_CHUNKS.with(|c| c.set(Some(k)));
        let cut = autosave(&w);
        SAVE_CUT_AFTER_CHUNKS.with(|c| c.set(None));
        // [D] (S3, review of C4, 2026-11-19): each requested cut is the cut that stopped the save,
        // at the requested count, not a save that finished.
        let err = cut.expect_err(&format!("cut {k}: the autosave was cut short"));
        assert!(err.contains(&format!("save cut short after {k} chunk file(s)")), "cut {k}: the cut was {err:?}");
        let got = loaded(&format!("cut {k}"));
        assert_eq!(snapshot(&got), history[1], "the last complete autosave");
        // Each cell is a (block, bit) that existed, and a
        // standing free block still carries its bit.
        for (i, c) in ALL.iter().enumerate() {
            let seen = pair(&got, *c);
            assert!(history.iter().any(|s| s[i] == seen), "cut {k}: {c:?} reads {seen:?}, which no state of the world held");
        }
        assert_drops_follow_the_bit(&p, &got, &ALL, &format!("cut {k}"));
    }
    autosave(&w).expect("a whole autosave");
    let got = loaded("whole");
    assert_eq!(snapshot(&got), snapshot(&w), "the whole autosave is the last state");
    assert_drops_follow_the_bit(&p, &got, &ALL, "whole");
    // The manual save is untouched by any of it.
    let mut from_manual = World::new();
    save::load_world(name, &mut from_manual).expect("the manual save loads");
    assert_eq!(snapshot(&from_manual), manual_state, "the manual save still holds its own state");
    assert!(is_free(&from_manual, F1) && is_free(&from_manual, PF));
}

// ── Mills ─────────────────────────────────────────────────────────────

const MILL: Cell = (402, 64, 400);
const BESIDE: Cell = (404, 64, 400);
const NOW: u64 = 1000;

fn fit_mill(w: &mut World) {
    w.set_block(MILL.0, MILL.1, MILL.2, block::SAWMILL);
    w.insert_power_device(MILL, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, Facing::North));
    works::follow_block(w, MILL, block::AIR, block::SAWMILL);
    // A mill that put out wood a few ticks ago is working.
    w.places.machines.insert(MILL, Machine { kind: works::SAWMILL_KIND, last_output_tick: Some(NOW - 10), timer: 3, grove: 1 });
}

fn sawmills_counted(p: &TestHost, w: &World) -> u8 {
    let ecs = hecs::World::new();
    let mut memo = crate::bloom::natural::NaturalCache::default();
    let reads = crate::places_reads::WorldReads::new(w, &mut memo, &p.server.biome_gen, &p.server.registry, &ecs, &[], NOW);
    reads.count_reads(PlaceKey::new(PlaceKey::column_of(MILL.0), PlaceKey::column_of(MILL.2))).sawmills
}

#[test]
fn an_interrupted_save_after_breaking_a_mill_drops_its_record_and_counts_nothing() {
    let p = probe();
    let _root = WorldsRootGuard::new("c4-mill-break");
    for site in SITES {
        let cuts = for_every_cut(
            site,
            "c4-mill-break",
            |w| {
                w.pace = 0;
                fit_mill(w);
                put(w, BESIDE, block::OAK_LOG, true);
            },
            |w| {
                // The mill is broken as the arms break it: block, device and record.
                w.block_entities.remove(&MILL);
                w.set_block(MILL.0, MILL.1, MILL.2, block::AIR);
                works::follow_block(w, MILL, block::SAWMILL, block::AIR);
            },
            |k, w| {
                let label = format!("{site:?}, cut after {k}");
                let standing = w.get_block(MILL.0, MILL.1, MILL.2) == block::SAWMILL;
                if standing {
                    // The chunk is the old one: the mill, its record and its count are as the commit held them.
                    assert!(w.places.machines.contains_key(&MILL), "{label}: the old chunk's mill has its record");
                    assert_eq!(sawmills_counted(&p, w), 1, "{label}: and counts");
                } else {
                    assert!(!w.places.machines.contains_key(&MILL), "{label}: the record of a mill that is gone is dropped");
                    assert!(w.power_device_at(MILL).is_none(), "{label}: and its device");
                    assert_eq!(sawmills_counted(&p, w), 0, "{label}: and nothing is counted");
                }
                assert!(is_free(w, BESIDE), "{label}: the free log beside it keeps its bit");
                assert!(!drops(&p, w, BESIDE), "{label}: and drops nothing");
                if k == 0 {
                    assert!(standing, "{label}: nothing was written");
                }
                if k == usize::MAX {
                    assert!(!standing, "{label}: the whole save has no mill");
                }
            },
        );
        assert!(cuts >= 1, "{site:?}: the save was cut");
    }
}

#[test]
fn a_mill_placed_since_the_last_commit_loads_with_a_fresh_record() {
    let p = probe();
    let _root = WorldsRootGuard::new("c4-mill-place");
    for site in SITES {
        for_every_cut(
            site,
            "c4-mill-place",
            |w| {
                w.pace = 0;
                put(w, BESIDE, block::OAK_LOG, true);
            },
            fit_mill,
            |k, w| {
                let label = format!("{site:?}, cut after {k}");
                if k == usize::MAX {
                    // The whole save: the record the world held.
                    assert_eq!(w.places.machines.get(&MILL).map(|m| m.last_output_tick), Some(Some(NOW - 10)), "{label}: the saved record");
                } else if w.get_block(MILL.0, MILL.1, MILL.2) == block::SAWMILL {
                    // The new chunk under the old record: a record the commit never held is made fresh,
                    // never the in-memory one (its last output, its timer, its grove are gone).
                    assert_eq!(w.places.machines.get(&MILL), Some(&works::fresh(works::SAWMILL_KIND)), "{label}: a fresh record");
                    assert_eq!(w.power_device_at(MILL).map(|d| d.kind), Some(crate::power::PowerDeviceKind::Sawmill), "{label}: and its device");
                    assert_eq!(sawmills_counted(&p, w), 0, "{label}: a fresh mill has put nothing out, so it counts nothing yet");
                } else {
                    assert!(!w.places.machines.contains_key(&MILL), "{label}: no mill, no record");
                }
                assert!(is_free(w, BESIDE), "{label}: the free log beside it keeps its bit");
            },
        );
    }
}

// ── A resumed Plan, with real files ───────────────────────────────────

use super::free_provenance::{free_world, rungs};
use super::plan_paid_cells::{bag, first_x_outside, locked_stone, prepare_site, start, stone_in};
use crate::plan;

/// The cut states a Plan's replay starts from: every chunk file new (`world.dat` still the one from the
/// start), every one old, and the two mixes, where one of the two chunks the Plan spans is new and the
/// other is the old file put back.
#[derive(Clone, Copy, Debug)]
enum PlanCut {
    AllNew,
    AllOld,
    FreeChunkNewPaidChunkOld,
    PaidChunkNewFreeChunkOld,
}

/// A Plan build resumed from a real, cut save. The Plan's 3 x 3 cells straddle the Place's edge: six are
/// free (inside), three are paid (outside), and the two groups lie in two chunks. Four ticks stamp eight
/// cells (six free, two paid) before the save, which is cut after its chunk files and before
/// `world.dat`, so the anchor on disk is still the one from the start. The replay then runs with the
/// server's own world reloaded from the files, with or without `--no-lend`.
fn replayed_plan(cut: PlanCut, no_lend: bool) {
    use crate::hosted_server::NoLendForTest;
    let label = format!("{cut:?}, no_lend {no_lend}");
    let _root = WorldsRootGuard::new(&format!("c4-plan-{cut:?}-{no_lend}").to_lowercase());
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let mut inv = bag(5);
    start(&mut h, anchor, &mut inv).expect("the start locks the three paid cells");
    assert_eq!((stone_in(&inv), locked_stone(&h, anchor)), (2, 3), "{label}: three taken, once, at the start");
    let chunk_of = |x: i32, y: i32, z: i32| (x.div_euclid(16), y.div_euclid(16), z.div_euclid(16));
    let (free_chunk, paid_chunk) = (chunk_of(edge - 1, 64, 60), chunk_of(edge, 64, 60));
    assert_ne!(free_chunk, paid_chunk, "{label}: the free cells and the paid ones are in two chunks");
    let name = h.server.world_name.clone();
    h.server.try_save().expect("the save at the start is whole");
    let dir = save::world_dir(&name);
    let chunk_file = |k: (i32, i32, i32)| dir.join("chunks").join(format!("{}_{}_{}.chunk", k.0, k.1, k.2));
    // The chunks over the foundation are all air at the start, so they have no file yet: "old" is no file.
    let old: Vec<_> = [free_chunk, paid_chunk].into_iter().map(|k| (chunk_file(k), std::fs::read(chunk_file(k)).ok())).collect();

    for _ in 0..4 {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    let cells: Vec<Cell> = (0..3).flat_map(|dx| (0..3).map(move |dz| (anchor.0 + dx, anchor.1 + 1, anchor.2 + dz))).collect();
    let stamped = |w: &World| cells.iter().filter(|c| w.get_block(c.0, c.1, c.2) == block::STONE).count();
    assert_eq!(stamped(&h.server.world), 8, "{label}: eight cells stamped before the cut");
    let free_cells = |w: &World| cells.iter().filter(|c| is_free(w, **c)).count();
    assert_eq!(free_cells(&h.server.world), 6, "{label}: six of them free");

    // The cut: every chunk file written, then `world.dat` not.
    let total = h.server.world.persistable_chunks().filter(|(_, c)| !c.is_empty()).count();
    LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(total)));
    assert!(h.server.try_save().is_err(), "{label}: cut after every chunk file");
    LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
    let put_back = |keys: &[(i32, i32, i32)]| {
        for (path, bytes) in old.iter().filter(|(p, _)| keys.iter().any(|k| *p == chunk_file(*k))) {
            match bytes {
                Some(bytes) => std::fs::write(path, bytes).unwrap(),
                None => std::fs::remove_file(path).expect("the cut save wrote the chunk file"),
            }
        }
    };
    let (free_standing_on_disk, paid_standing_on_disk) = match cut {
        PlanCut::AllNew => (true, true),
        PlanCut::AllOld => {
            put_back(&[free_chunk, paid_chunk]);
            (false, false)
        }
        PlanCut::FreeChunkNewPaidChunkOld => {
            put_back(&[paid_chunk]);
            (true, false)
        }
        PlanCut::PaidChunkNewFreeChunkOld => {
            put_back(&[free_chunk]);
            (false, true)
        }
    };

    // The reload from the real files, and the replay.
    let _no_lend = no_lend.then(NoLendForTest::on);
    let mut server = crate::server::GameServer::new(0, name, 42);
    server.initial_load().expect("the cut save loads");
    let mut h = TestHost::adopt(server);
    // The pace is the meta's (these saves write none), set as a menu-made world carries it, and the Place's
    // rungs are set as the start set them.
    h.server.world.pace = 2;
    rungs(&mut h, true);
    let loaded_free = free_cells(&h.server.world);
    assert_eq!(loaded_free, if free_standing_on_disk { 6 } else { 0 }, "{label}: the standing free blocks still carry their bit after the reload");
    let loaded_stamped = stamped(&h.server.world);
    assert_eq!(loaded_stamped, 6 * usize::from(free_standing_on_disk) + 2 * usize::from(paid_standing_on_disk), "{label}: the cells that stand are the chunks' own");
    // world.dat still holds the three locked units; the restore presettled each paid block standing ahead of the
    // cursor against them ([D] (S3, review of C3c, 2026-11-19)), so each of those took its unit at the load.
    let presettled = 2 * u32::from(paid_standing_on_disk);
    assert_eq!(locked_stone(&h, anchor), 3 - presettled, "{label}: the restore debited one unit for each standing paid block");

    let mut took = presettled;
    while !plan::build_is_complete(&h.server.world, anchor) {
        let before = locked_stone(&h, anchor);
        plan::tick_build_reporting(&mut h.server.world, anchor);
        took += before - locked_stone(&h, anchor);
    }
    assert_eq!(took, 3, "{label}: exactly the three paid cells' units are consumed, once");
    // Paid blocks stand for the units used, and no unit became two: the non-free stone is the three units.
    let paid_standing = cells.iter().filter(|c| h.server.world.get_block(c.0, c.1, c.2) == block::STONE && !is_free(&h.server.world, **c)).count();
    assert_eq!(paid_standing, 3, "{label}: three paid blocks, from three units");
    if !no_lend {
        assert_eq!(free_cells(&h.server.world), 6, "{label}: the six cells inside the Place are free again");
    }
    let done = plan::complete_build(&mut h.server.world, anchor).expect("completed");
    assert!(done.leftovers.is_empty(), "{label}: no unit is refunded twice: {:?}", done.leftovers);
    assert_eq!(stone_in(&inv), 2, "{label}: the bag was charged once, at the start");
}

#[test]
fn a_plan_build_resumed_from_real_files_after_an_interrupted_save_pays_nothing_twice() {
    for no_lend in [false, true] {
        replayed_plan(PlanCut::AllNew, no_lend);
        replayed_plan(PlanCut::AllOld, no_lend);
        replayed_plan(PlanCut::FreeChunkNewPaidChunkOld, no_lend);
    }
}

/// The mix whose paid chunk is new and whose free chunk is old, under `--no-lend`: the old free cells are
/// decided paid again, and before C3r they took the unit a paid cell stands for (BLOCKER 1 of the review of
/// C3c). The restore now presettles the two standing paid blocks first [D] (S3, review of C3c, 2026-11-19), so
/// the free cells find one unit left, not three.
#[test]
fn a_plan_build_resumed_from_a_mixed_cut_under_no_lend_pays_nothing_twice() {
    replayed_plan(PlanCut::PaidChunkNewFreeChunkOld, true);
}

#[test]
fn a_plan_build_resumed_from_a_mixed_cut_with_the_free_chunk_old_pays_nothing_twice_when_lent() {
    replayed_plan(PlanCut::PaidChunkNewFreeChunkOld, false);
}

// ── Old worlds, and leaving one ───────────────────────────────────────

#[test]
fn a_pre_s3_world_folder_with_8704_byte_chunks_loads_with_no_free_bits_and_nothing_else_changed() {
    let _root = WorldsRootGuard::new("c4-pre-s3");
    for site in SITES {
        let mut rig = Rig::new(site, "pre");
        state_one(rig.world());
        state_two(rig.world());
        rig.save().expect("whole");
        let now = rig.load();
        assert!(!now.free_cells.is_empty(), "{site:?}: the S3 save carries free bits");
        let files = rig.chunk_files();
        let mut longer = 0;
        for (path, bytes) in &files {
            if bytes.len() == crate::chunk_record::FREE_LEN {
                longer += 1;
                std::fs::write(path, &bytes[..crate::chunk_record::WIRE_LEN]).unwrap();
            }
        }
        assert!(longer > 0, "{site:?}: some chunk files had a free section to strip");
        let before = rig.load();
        assert!(before.free_cells.is_empty(), "{site:?}: an 8,704-byte chunk loads with no free bit");
        for (path, _) in &files {
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            let key: Vec<i32> = name.split('_').map(|s| s.parse().unwrap()).collect();
            let key = (key[0], key[1], key[2]);
            let (a, b) = (now.get_chunk(key.0, key.1, key.2), before.get_chunk(key.0, key.1, key.2));
            assert_eq!(a.map(|c| c.wire_bytes()), b.map(|c| c.wire_bytes()), "{site:?}: chunk {key:?} is the same blocks and placed bits");
        }
        for c in ALL {
            assert_eq!(now.get_block(c.0, c.1, c.2), before.get_block(c.0, c.1, c.2), "{site:?}: {c:?}");
        }
    }
}

#[test]
fn a_world_left_with_free_cells_and_a_mill_leaves_neither_in_the_next_world() {
    let _root = WorldsRootGuard::new("c4-next-world");
    let slot = PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0);
    // The world being left: free cells, a Place and a mill, at coordinates the next world also uses.
    let mut w = World::new();
    w.pace = 2;
    lived_days(&mut w, 4);
    place_hearth(&mut w, (440, 64, 440), &FOUNDER).expect("a Place");
    state_one(&mut w);
    fit_mill(&mut w);
    assert!(!w.free_cells.is_empty() && !w.places.machines.is_empty() && !w.places.places.is_empty());
    // The world being entered: a saved one with a block at the same coordinates and nothing else.
    let mut other = World::new();
    other.set_block(F1.0, F1.1 - 5, F1.2, block::STONE);
    other.set_block(MILL.0, MILL.1 - 5, MILL.2, block::STONE);
    save::save_world("c4-next-world-b", &other, std::slice::from_ref(&slot), 7, &[], &[], None, None).expect("saves");
    // Leaving clears the world as a world change does, then the next world loads into it.
    w.clear();
    crate::world_exit::clear_per_world_fields(&mut w);
    save::load_world("c4-next-world-b", &mut w).expect("the next world loads");
    assert!(w.free_cells.is_empty(), "no free bit came with us");
    assert!(w.places.machines.is_empty() && w.places.places.is_empty(), "no mill record and no Place");
    for c in [F1, PF, FP, P2, P3, F3, BESIDE] {
        assert!(!is_free(&w, c), "{c:?} is not free in the next world");
    }
    assert_eq!(w.get_block(MILL.0, MILL.1, MILL.2), block::AIR, "and the mill is not there");
    assert!(w.power_device_at(MILL).is_none());
}
