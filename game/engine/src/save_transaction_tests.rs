//! Interrupt the real later-save journal, leaving it for a fresh reader.
//! The older mixed-chunk fixtures exercise imported pre-journal worlds separately.
use super::*;
use crate::{block, player_slot::PlayerSlot, world::World};

fn slot() -> PlayerSlot {
    PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)
}

fn write_as(name: &str, w: &World, target: Target) -> Result<(), String> {
    let seats = &[slot()];
    match target {
        Target::Manual => save::save_world(name, w, seats, 51, &[], &[], None, None),
        Target::Supersede => save::save_world_superseding_autosave(name, w, seats, 51, &[], &[], None, None),
        Target::Autosave => save::autosave_world(name, w, seats, 51, &[], &[], None, None),
        Target::Dedicated => {
            let save = save::try_build_world_save(w, seats, 51, &[], &[], None, None)?;
            let encoded = crate::save_format::encode_world_save(&save)?;
            write(&save::world_dir(name), target, w, &encoded, None, &mut |_| Ok(()))
        }
    }
}

fn loaded(name: &str, target: Target) -> World {
    let mut back = World::new();
    if target == Target::Autosave {
        save::load_autosave(name, &mut back).unwrap();
    } else {
        save::load_world(name, &mut back).unwrap();
    }
    back
}

fn previous(name: &str) -> World {
    let mut w = World::new();
    w.set_block(1, 65, 1, block::STONE);
    w.set_block(32, 65, 1, block::GLASS);
    write_as(name, &w, Target::Manual).unwrap();
    write_as(name, &w, Target::Autosave).unwrap();
    w
}

fn edit(w: &mut World) {
    w.set_block(1, 65, 1, block::AIR);
    w.set_block(32, 65, 1, block::STONE);
    w.set_block(65, 65, 1, block::DIRT);
    w.set_block(66, 65, 1, block::CHEST);
    let mut chest = crate::chest::ChestData::new();
    chest.slots[0] = Some(crate::item::ItemStack::new_block(block::STONE, 7));
    w.insert_chest((66, 65, 1), chest);
    w.total_ticks += 123;
}

#[test]
fn interrupted_later_save_recovers_one_generation_including_removals_and_metadata() {
    every_interruption_recovers();
}

/// Links are refused while the save runs and again while it is undone.
#[test]
fn a_filesystem_without_links_recovers_the_same_way_from_copies() {
    let refused = without_links(every_interruption_recovers);
    assert!(refused > 100, "{refused}");
}

/// Every link `f` asks for is refused. How many it asked for.
fn without_links(f: impl FnOnce()) -> usize {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            REFUSED_LINKS.set(None);
        }
    }
    let _restore = Restore;
    REFUSED_LINKS.set(Some(0));
    f();
    REFUSED_LINKS.get().unwrap()
}

fn every_interruption_recovers() {
    for target in [Target::Manual, Target::Supersede, Target::Autosave, Target::Dedicated] {
        for step in [
            Cut::Prepared,
            Cut::Deleted,
            Cut::Chunk(1),
            Cut::Chunk(2),
            Cut::Data,
            Cut::Meta,
        ] {
            let _guard = save::WorldsRootGuard::new("undo");
            let name = "w";
            let root = save::world_dir(name);
            let mut w = previous(name);
            let records =
                || ["world.dat", "world_meta.json", "autosave/world.dat"].map(|p| fs::read(root.join(p)).unwrap());
            let old = records();
            let times = || ["world.dat", "autosave/world.dat"].map(|p| fs::metadata(root.join(p)).unwrap().modified().unwrap());
            let saved_at = times();
            edit(&mut w);
            CUT.set(Some(step));
            let result = write_as(name, &w, target);
            CUT.set(None);
            assert!(result.unwrap_err().contains("interrupted"), "{target:?} {step:?}");
            assert!(pending(&root).unwrap());
            for _ in 0..2 {
                let back = loaded(name, target);
                assert_eq!(back.get_block(1, 65, 1), block::STONE);
                assert_eq!(back.get_block(32, 65, 1), block::GLASS);
                assert_eq!(back.get_block(65, 65, 1), block::AIR);
                assert!(back.chest_at((66, 65, 1)).is_none());
                assert_eq!(records(), old);
                // The newer of the two copies is the one a world opens from.
                assert_eq!(times(), saved_at, "{target:?} {step:?}");
                assert_eq!(temporaries(&root), Vec::<PathBuf>::new(), "{target:?} {step:?}");
                assert!(!pending(&root).unwrap());
            }
            write_as(name, &w, target).unwrap();
            let back = loaded(name, target);
            assert_eq!(back.get_block(1, 65, 1), block::AIR);
            assert_eq!(back.get_block(32, 65, 1), block::STONE);
            assert_eq!(back.get_block(65, 65, 1), block::DIRT);
            assert_eq!(back.chest_at((66, 65, 1)).unwrap().slots[0].as_ref().unwrap().count, 7);
            assert_eq!(save::has_autosave(name), target != Target::Supersede);
        }
    }
}

#[test]
fn final_sync_failure_then_mining_and_retry_cannot_duplicate_a_paid_plank() {
    for target in [Target::Manual, Target::Supersede, Target::Autosave, Target::Dedicated] {
        let _guard = save::WorldsRootGuard::new("undo-final-sync");
        let root = save::world_dir("w");
        let mut w = previous("w");
        w.set_block(1, 81, 1, block::OAK_PLANKS);
        w.set_placed(1, 81, 1, true);
        assert!(!w.knows_disk_chunk((0, 5, 0)));
        {
            // Sync the undo decision and live files, then fail the commit sync.
            let fault = fsync::tests::fail_directory_on_match(&root, 3);
            let error = write_as("w", &w, target).unwrap_err();
            assert!(error.contains("directory sync failure"), "{target:?}: {error}");
            assert_eq!(fault.failures(), 1);
            assert!(!pending(&root).unwrap());
            assert!(root.join(PREP).is_dir());
            assert!(target.dir(&root).join("chunks/0_5_0.chunk").is_file());
            let undo = root.join(PREP).join("manifest");
            let before = fs::read(&undo).unwrap();
            assert!(write_as("w", &w, target).is_err());
            assert!(!pending(&root).unwrap());
            assert_eq!(fs::read(undo).unwrap(), before);
        }

        // Keep playing without reloading. Move that section's only block into
        // a chest, then unload the column before retrying the failed save.
        let mut chest = crate::chest::ChestData::new();
        chest.slots[0] = Some(crate::item::ItemStack::new_block(w.get_block(1, 81, 1), 1));
        w.set_block(1, 81, 1, block::AIR);
        w.set_block(33, 65, 1, block::CHEST);
        w.insert_chest((33, 65, 1), chest);
        assert!(w.evict_column(0, 0));
        write_as("w", &w, target).unwrap();
        let back = loaded("w", target);
        assert_eq!(back.get_block(1, 81, 1), block::AIR, "{target:?}");
        assert_eq!(back.get_block(1, 65, 1), block::STONE);
        assert_eq!(back.get_block(33, 65, 1), block::CHEST);
        let chest = back.chest_at((33, 65, 1)).unwrap();
        assert_eq!(chest.slots[0], Some(crate::item::ItemStack::new_block(block::OAK_PLANKS, 1)));
        assert!(!root.join(PREP).exists());
    }
}

#[test]
fn recovered_mined_section_keeps_one_plank_in_the_bag_even_after_interrupted_supersession() {
    use crate::item::ItemStack;

    fn reopen(target: Target) -> (World, PlayerSlot) {
        let mut w = World::new();
        let (saved, _) = if target == Target::Autosave {
            save::load_autosave("w", &mut w).unwrap()
        } else {
            save::load_world("w", &mut w).unwrap()
        };
        let mut player = slot();
        save::restore_inventory(&mut player.inventory, &saved.players[0].inventory);
        assert_eq!(w.get_block(1, 65, 1), block::STONE);
        (w, player)
    }

    let plank = ItemStack::new_block(block::OAK_PLANKS, 1);
    for evicted in [false, true] {
        let _guard = save::WorldsRootGuard::new("undo-plank");
        let root = save::world_dir("w");
        let old = root.join("chunks/0_5_0.chunk");
        {
            let mut w = World::new();
            // The sibling keeps the column present when the upper section is mined out.
            w.set_block(1, 65, 1, block::STONE);
            w.set_block(1, 81, 1, block::OAK_PLANKS);
            w.set_placed(1, 81, 1, true);
            write_as("w", &w, Target::Manual).unwrap();
            let mut player = slot();
            let mined = w.get_block(1, 81, 1);
            w.set_block(1, 81, 1, block::AIR);
            assert!(player.inventory.add_block(mined));
            if evicted {
                assert!(w.evict_column(0, 0));
            }
            save::autosave_world("w", &w, &[player], 51, &[], &[], None, None).unwrap();
        }

        // A fresh reader must still see both generations after each simulated crash.
        for cut in [Some(Cut::Deleted), Some(Cut::Meta), None] {
            let (manual, empty) = reopen(Target::Manual);
            assert_eq!(manual.get_block(1, 81, 1), block::OAK_PLANKS);
            assert_eq!(empty.inventory.slots_iter().flatten().count(), 0);
            let (recovered, player) = reopen(Target::Autosave);
            assert_eq!(recovered.get_block(1, 81, 1), block::AIR);
            assert_eq!(player.inventory.slots_iter().flatten().collect::<Vec<_>>(), [&plank]);
            CUT.set(cut);
            let result = save::save_world_superseding_autosave("w", &recovered, &[player], 51, &[], &[], None, None);
            CUT.set(None);
            if cut.is_some() {
                assert!(result.unwrap_err().contains("interrupted"));
                assert!(pending(&root).unwrap());
            } else {
                result.unwrap();
            }
            assert!(!old.exists());
        }

        assert!(!save::has_autosave("w"));
        let (back, player) = reopen(Target::Manual);
        assert_eq!(back.get_block(1, 81, 1), block::AIR);
        assert_eq!(player.inventory.slots_iter().flatten().collect::<Vec<_>>(), [&plank]);
    }
}

#[test]
fn a_refilled_autosave_section_survives_and_unknown_manual_files_stay_untouched() {
    let _guard = save::WorldsRootGuard::new("undo-refill");
    let root = save::world_dir("w");
    let mut w = previous("w");
    let other = root.join("chunks/0_3_0.chunk");
    let original = fs::read(root.join("chunks/2_4_0.chunk")).unwrap();
    fs::write(&other, &original).unwrap();
    // Air written over air cannot entitle recovery to delete an unseen file.
    w.set_block(1, 49, 1, block::AIR);
    w.set_block(1, 65, 1, block::AIR);
    write_as("w", &w, Target::Autosave).unwrap();
    assert!(!root.join("autosave/chunks/0_3_0.chunk").exists());
    let mut back = loaded("w", Target::Autosave);
    assert!(back.get_chunk(0, 4, 0).is_some_and(|chunk| chunk.is_empty()));
    back.set_block(1, 65, 1, block::DIRT);
    write_as("w", &back, Target::Autosave).unwrap();
    let latest = loaded("w", Target::Autosave);
    assert_eq!(latest.get_block(1, 65, 1), block::DIRT);
    write_as("w", &latest, Target::Supersede).unwrap();
    assert_eq!(fs::read(&other).unwrap(), original);
    assert_eq!(loaded("w", Target::Manual).get_block(1, 65, 1), block::DIRT);
}

#[test]
fn a_blocked_deletion_fails_without_touching_other_files_and_missing_is_fine() {
    for target in [Target::Manual, Target::Supersede, Target::Autosave, Target::Dedicated] {
        let _guard = save::WorldsRootGuard::new("undo-deletes");
        let root = save::world_dir("w");
        let mut w = previous("w");
        let dir = target.dir(&root);
        let gone = dir.join("chunks/0_4_0.chunk");
        let bytes = fs::read(&gone).unwrap();
        let other = dir.join("chunks/2_4_0.chunk");
        let old = fs::read(&other).unwrap();
        edit(&mut w);
        assert!(w.evict_column(0, 0));
        fs::remove_file(&gone).unwrap();
        fs::create_dir(&gone).unwrap();
        let why = write_as("w", &w, target).unwrap_err();
        assert!(why.contains("0_4_0.chunk"), "{target:?}: {why}");
        assert_eq!(fs::read(&other).unwrap(), old);
        fs::remove_dir(&gone).unwrap();
        fs::write(&gone, bytes).unwrap();
        write_as("w", &w, target).unwrap();
        if target == Target::Autosave {
            assert!(loaded("w", target).get_chunk(0, 4, 0).is_some_and(|chunk| chunk.is_empty()));
            assert_eq!(loaded("w", Target::Manual).get_block(1, 65, 1), block::STONE);
        } else {
            assert!(!gone.exists());
        }
        write_as("w", &w, target).unwrap();
        assert_eq!(loaded("w", target).get_block(1, 65, 1), block::AIR);
    }
}

#[test]
fn failed_joiner_staging_cannot_delete_a_chunk_or_publish_an_identical_digest() {
    let _guard = save::WorldsRootGuard::new("undo-stage");
    let root = save::world_dir("w");
    let mut w = previous("w");
    let old = fs::read(root.join("world.dat")).unwrap();
    edit(&mut w);
    let result = save::save_world_superseding_autosave_with("w", &w, &[slot()], 51, &[], &[], None, None, &mut |_| {
        joiner_stage::stage(
            &root,
            &[joiner_stage::Row {
                name: "npub1test.dat".into(),
                bytes: vec![1],
            }],
            &old,
        )?;
        Err("staging refused".into())
    });
    assert_eq!(result, Err("staging refused".into()));
    assert!(root.join("chunks/0_4_0.chunk").is_file());
    assert!(!root.join(joiner_stage::STAGED_JOINERS).exists());
    assert!(save::has_autosave("w"));
}

#[test]
fn a_damaged_backup_or_manifest_blocks_all_live_changes_until_repaired() {
    let _guard = save::WorldsRootGuard::new("undo-damaged");
    let root = save::world_dir("w");
    let mut w = previous("w");
    let old = fs::read(root.join("world.dat")).unwrap();
    edit(&mut w);
    CUT.set(Some(Cut::Data));
    let result = write_as("w", &w, Target::Manual);
    CUT.set(None);
    assert!(result.unwrap_err().contains("interrupted"));
    let mut bound = World::new();
    assert!(crate::world_open::open_bound_world("w", &mut bound).is_err());
    assert!(pending(&root).unwrap(), "a checkpoint restore must never write");
    let current = fs::read(root.join("world.dat")).unwrap();
    assert_ne!(current, old);
    let undo = root.join(UNDO);
    let manifest = undo.join("manifest");
    let original = fs::read(&manifest).unwrap();
    let mut journal = Journal::decode(&original).unwrap();
    let mut damaged = original.clone();
    damaged[MAGIC.len()] ^= 1;
    fs::write(&manifest, damaged).unwrap();
    assert!(recover(&root).unwrap_err().contains("damaged recovery manifest"));
    assert_eq!(fs::read(root.join("world.dat")).unwrap(), current);
    fs::write(&manifest, &original).unwrap();
    let last = journal
        .entries
        .iter()
        .rposition(|(e, present)| matches!(e, Entry::Chunk(_)) && *present)
        .unwrap();
    let backup = undo.join(last.to_string());
    fs::rename(&backup, undo.join("aside")).unwrap();
    assert!(recover(&root).is_err());
    assert_eq!(fs::read(root.join("world.dat")).unwrap(), current);
    fs::rename(undo.join("aside"), backup).unwrap();
    journal.entries.push((Entry::Data, false));
    fs::write(&manifest, journal.encode().unwrap()).unwrap();
    assert!(save::world_open_refusal("w").is_some());
    assert!(save::save_world_meta("w", &save::WorldMeta::new("changed")).is_err());
    assert_eq!(fs::read(root.join("world.dat")).unwrap(), current);
    assert!(pending(&root).unwrap());
    fs::write(manifest, original).unwrap();
    recover(&root).unwrap();
    assert_eq!(fs::read(root.join("world.dat")).unwrap(), old);
}

#[test]
fn lobby_finishes_a_second_interruption_during_rollback_before_editing_meta() {
    let _guard = save::WorldsRootGuard::new("undo-lobby");
    let root = save::world_dir("w");
    let mut w = previous("w");
    let mut meta = save::try_load_world_meta("w").unwrap();
    meta.display_name = "Original".to_owned();
    save::save_world_meta("w", &meta).unwrap();
    edit(&mut w);
    CUT.set(Some(Cut::Meta));
    let result = write_as("w", &w, Target::Supersede);
    CUT.set(None);
    assert!(result.unwrap_err().contains("interrupted"));
    assert!(!root.join("autosave/world.dat").exists());
    CUT.set(Some(Cut::Restored(1)));
    let partial = recover(&root);
    CUT.set(None);
    assert!(partial.unwrap_err().contains("interrupted"));
    assert!(pending(&root).unwrap());
    let entry = save::list_world_entries()
        .into_iter()
        .find(|e| e.folder_name == "w")
        .unwrap();
    assert_eq!(entry.meta.display_name, "Original");
    assert!(save::has_autosave("w"));
    assert!(!pending(&root).unwrap());
    meta.display_name = "Now edited".to_owned();
    save::save_world_meta("w", &meta).unwrap();
    assert_eq!(loaded("w", Target::Manual).get_block(1, 65, 1), block::STONE);
    assert_eq!(save::try_load_world_meta("w").unwrap().display_name, "Now edited");
}

/// A world's first save of any kind is an automatic one, cut short. Undone, there is nothing to
/// open, so no card; committed, the world is listed.
#[test]
fn an_interrupted_first_autosave_is_listed_only_once_it_committed() {
    for (cut, listed) in [(Cut::Prepared, false), (Cut::Data, false), (Cut::Meta, false), (Cut::Committed, true)] {
        let _guard = save::WorldsRootGuard::new("undo-first-autosave");
        let root = save::world_dir("w");
        save::save_world_meta("w", &save::WorldMeta::new("w")).unwrap();
        let mut w = World::new();
        w.set_block(1, 65, 1, block::STONE);
        CUT.set(Some(cut));
        let result = write_as("w", &w, Target::Autosave);
        CUT.set(None);
        assert!(result.unwrap_err().contains("interrupted"), "{cut:?}");
        assert_eq!(save::list_world_entries().len(), usize::from(listed), "{cut:?}");
        assert!(!pending(&root).unwrap() && root.join("world_meta.json").is_file(), "{cut:?}");
        write_as("w", &w, Target::Autosave).unwrap();
        assert_eq!(save::list_world_entries().len(), 1, "{cut:?}");
        assert_eq!(loaded("w", Target::Autosave).get_block(1, 65, 1), block::STONE);
    }
}

fn wide(w: &mut World, sections: i32, block: u16) {
    for i in 0..sections {
        w.set_block(i * 16 + 3, 65, 3, block);
    }
}

fn temporaries(root: &Path) -> Vec<PathBuf> {
    ["", "chunks", "autosave", "autosave/chunks"]
        .iter()
        .filter_map(|at| fs::read_dir(root.join(at)).ok())
        .flatten()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|x| x == "tmp"))
        .collect()
}

#[test]
fn a_file_that_cannot_be_made_durable_undoes_the_whole_save_wherever_it_falls() {
    every_failed_sync_is_undone(0);
}

#[test]
fn a_copied_backup_that_cannot_be_made_durable_stops_the_save_before_it_changes_anything() {
    // Each section and the world record is also copied into the journal.
    without_links(|| every_failed_sync_is_undone(6));
}

fn every_failed_sync_is_undone(copies: i32) {
    const SECTIONS: i32 = 5;
    for target in [Target::Manual, Target::Supersede, Target::Autosave, Target::Dedicated] {
        let _guard = save::WorldsRootGuard::new("undo-batch-sync");
        let root = save::world_dir("w");
        let mut w = World::new();
        wide(&mut w, SECTIONS, block::STONE);
        write_as("w", &w, Target::Manual).unwrap();
        write_as("w", &w, Target::Autosave).unwrap();
        wide(&mut w, SECTIONS, block::GLASS);
        w.total_ticks += 7;
        let mut failures = 0;
        for nth in 1.. {
            assert!(nth < 40, "{target:?}: the save never ran out of files to sync");
            fsync::tests::fail_batched_sync(Some(nth));
            let result = write_as("w", &w, target);
            if !fsync::tests::fail_batched_sync(None) {
                result.unwrap();
                break;
            }
            let error = result.unwrap_err();
            assert!(error.contains("injected file sync failure"), "{target:?} {nth}: {error}");
            failures += 1;
            assert!(!pending(&root).unwrap(), "{target:?} {nth}");
            assert_eq!(temporaries(&root), Vec::<PathBuf>::new(), "{target:?} {nth}");
            let back = loaded("w", target);
            for i in 0..SECTIONS {
                assert_eq!(back.get_block(i * 16 + 3, 65, 3), block::STONE, "{target:?} {nth} section {i}");
            }
        }
        // The manifest, every section and the world record each had a turn.
        assert!(failures >= SECTIONS + 2 + copies, "{target:?}: {failures}");
        assert_eq!(loaded("w", target).get_block(3, 65, 3), block::GLASS);
    }
}

#[test]
fn a_save_stopped_in_its_second_batch_recovers_every_section_and_sweeps_its_temporaries() {
    let sections = BATCH as i32 + 6;
    let _guard = save::WorldsRootGuard::new("undo-two-batches");
    let root = save::world_dir("w");
    let mut w = World::new();
    wide(&mut w, sections, block::STONE);
    write_as("w", &w, Target::Manual).unwrap();
    wide(&mut w, sections, block::GLASS);
    CUT.set(Some(Cut::Chunk(BATCH + 2)));
    let result = write_as("w", &w, Target::Manual);
    CUT.set(None);
    assert!(result.unwrap_err().contains("interrupted"));
    assert!(pending(&root).unwrap());
    // A lost process leaves what it staged. Unwinding here already removed it.
    let key = format!("{}_4_0.chunk", sections - 1);
    let stray = root.join("chunks").join(format!("{key}.tmp"));
    assert!(root.join("chunks").join(key).is_file());
    fs::write(&stray, b"half a section").unwrap();
    let back = loaded("w", Target::Manual);
    for i in 0..sections {
        assert_eq!(back.get_block(i * 16 + 3, 65, 3), block::STONE, "section {i}");
    }
    assert_eq!(temporaries(&root), Vec::<PathBuf>::new());
    write_as("w", &w, Target::Manual).unwrap();
    let back = loaded("w", Target::Manual);
    assert!((0..sections).all(|i| back.get_block(i * 16 + 3, 65, 3) == block::GLASS));
}

#[test]
fn a_bigger_change_does_not_make_the_autosave_wait_more_often() {
    let waits = |sections: i32| {
        let _guard = save::WorldsRootGuard::new("undo-waits");
        let mut w = World::new();
        wide(&mut w, sections, block::STONE);
        write_as("w", &w, Target::Manual).unwrap();
        write_as("w", &w, Target::Autosave).unwrap();
        wide(&mut w, sections, block::GLASS);
        let (result, waits) = fsync::tests::count_syncs(|| write_as("w", &w, Target::Autosave));
        result.unwrap();
        waits
    };
    let small = waits(2);
    // The journal's files, its folder and the world folder. The replacements. The
    // three live folders. The release.
    assert_eq!(small, 8);
    assert_eq!(waits(BATCH as i32), small);
    assert_eq!(waits(BATCH as i32 + 1), small + 1);
    // Copied backups share waits too.
    without_links(|| {
        assert_eq!(waits(2), small);
        assert_eq!(waits(2 * BATCH as i32), small + 3);
    });
}

#[test]
fn a_dedicated_save_shares_one_wait_between_changes_scattered_over_a_large_world() {
    let waits = |gap: i32| {
        let _guard = save::WorldsRootGuard::new("undo-scattered");
        let mut w = World::new();
        wide(&mut w, 3 * BATCH as i32, block::STONE);
        write_as("w", &w, Target::Dedicated).unwrap();
        for i in 0..3 {
            w.set_block(i * gap * 16 + 3, 65, 3, block::GLASS);
        }
        let (result, waits) = fsync::tests::count_syncs(|| write_as("w", &w, Target::Dedicated));
        result.unwrap();
        waits
    };
    assert_eq!(waits(BATCH as i32), waits(1));
}

/// A console's export holds the world's save lock while it reads. An autosave comes round again, so it fails at once;
/// the save a server makes as it stops waits for the export to finish.
#[test]
fn a_stopping_servers_last_save_waits_for_whoever_is_reading_the_world() {
    let _g = save::WorldsRootGuard::new("last-save-waits");
    let mut w = previous("w");
    edit(&mut w);
    let held = save::try_lock_beside(&save::world_dir("w")).unwrap().expect("nobody is saving");
    assert!(write_as("w", &w, Target::Dedicated).unwrap_err().contains("world save in progress"));
    let reader = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    last_save(|| write_as("w", &w, Target::Dedicated)).expect("saved once the reader let go");
    reader.join().unwrap();
    assert_eq!(loaded("w", Target::Dedicated).get_block(32, 65, 1), block::STONE, "the edit is in it");
    let _held = save::try_lock_beside(&save::world_dir("w")).unwrap().expect("let go again");
    assert!(write_as("w", &w, Target::Dedicated).is_err(), "and only that one save waits");
}

/// Starting a program copies every open file of this process, the save lock's too, into the new process until the
/// program begins (Spec 02 §8.4). A copy of the lock stands in for it here: starting real programs would hold every
/// other running test's locks the same way.
#[test]
fn a_lock_still_held_by_a_starting_program_does_not_stop_the_next_open_or_save() {
    let _guard = save::WorldsRootGuard::new("undo-starting-program");
    let root = save::world_dir("w");
    let mut w = previous("w");
    edit(&mut w);
    CUT.set(Some(Cut::Chunk(1)));
    let result = write_as("w", &w, Target::Manual);
    CUT.set(None);
    assert!(result.unwrap_err().contains("interrupted"));
    let starting = |held: fs::File| {
        let copy = held.try_clone().unwrap();
        drop(held);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(copy);
        })
    };
    let program = starting(save::try_lock_beside(&root).unwrap().expect("nobody is saving"));
    assert_eq!(loaded("w", Target::Manual).get_block(1, 65, 1), block::STONE, "the interrupted save is undone");
    program.join().unwrap();
    let program = starting(save::try_lock_beside(&root).unwrap().expect("nobody is saving"));
    write_as("w", &w, Target::Manual).expect("saved once the program began");
    program.join().unwrap();
    assert_eq!(loaded("w", Target::Manual).get_block(65, 65, 1), block::DIRT, "the edit is in it");
}
