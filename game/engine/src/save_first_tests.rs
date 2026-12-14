//! A world's first save, and a fork, on the disk before anything relies on them.
//!
//! Killing the process can't show a missing sync: the kernel still holds the bytes and the next
//! read finds them. So these read the order of the syncs, renames and deletes
//! (`fsync::tests::log_steps`), and fail the syncs one at a time.
use super::*;
use crate::fsync::tests::{fail_batched_sync, fail_directory_on_match, log_steps};
use crate::world_open::{AutosavePolicy, OpenedFrom, OpenedWorld, open_world};
use std::path::Path;
use std::time::Duration;

type Step = (&'static str, PathBuf);

/// One more than a group holds, so a first save syncs two.
const SECTIONS: i32 = crate::save_transaction::BATCH as i32 + 1;

fn world_of(sections: i32, block: u16) -> World {
    let mut w = World::new();
    for i in 0..sections {
        w.set_block(i * 16 + 3, 65, 3, block);
    }
    w
}

fn slot() -> crate::player_slot::PlayerSlot {
    crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)
}

fn keep(name: &str, w: &World) -> Result<(), String> {
    save_world(name, w, &[slot()], 5, &[], &[], None, None)
}

fn supersede(name: &str, w: &World) -> Result<(), String> {
    save_world_superseding_autosave(name, w, &[slot()], 5, &[], &[], None, None)
}

/// An unsaved world, as the Create dialog leaves it, with `w` in its autosave.
fn autosave(name: &str, w: &World) {
    if !world_dir(name).join("world_meta.json").exists() {
        save_world_meta(name, &WorldMeta::new(name)).unwrap();
    }
    autosave_world(name, w, &[slot()], 5, &[], &[], None, None).unwrap();
}

/// What a player gets: which copy opened, and the block at `(3, 65, 3)` of every section.
fn opened(name: &str, sections: i32) -> (OpenedFrom, Vec<u16>) {
    let mut back = World::new();
    match open_world(name, &mut back, AutosavePolicy::Prefer).unwrap_or_else(|e| panic!("{name}: {e}")) {
        OpenedWorld::Loaded { from, .. } => (from, (0..sections).map(|i| back.get_block(i * 16 + 3, 65, 3)).collect()),
        OpenedWorld::New => panic!("{name}: nothing to open"),
    }
}

fn at(steps: &[Step], what: &str, path: &Path) -> Option<usize> {
    steps.iter().position(|(w, p)| *w == what && p == path)
}

/// `path` was renamed in, and its temporary was synced before that. When it was renamed.
fn synced_then_renamed(steps: &[Step], path: &Path) -> usize {
    let renamed = at(steps, "rename", path).unwrap_or_else(|| panic!("{} was never renamed in", path.display()));
    let synced = at(steps, "sync", &temp_beside(path));
    assert!(synced.is_some_and(|i| i < renamed), "{} was renamed in before its bytes were on the disk", path.display());
    renamed
}

/// `folder` was synced between the steps `after` and `before`.
fn synced_between(steps: &[Step], folder: &Path, after: usize, before: usize) {
    assert!(
        steps[after + 1..before].iter().any(|(w, p)| *w == "sync" && p == folder),
        "{} was not synced between steps {after} and {before}: {steps:?}",
        folder.display()
    );
}

/// Every file of a first save is on the disk before `world.dat` commits it, the commit is
/// before `chunks/` is published, and the older autosave goes only after the commit is.
#[test]
fn a_first_save_is_on_the_disk_before_it_commits_and_before_the_autosave_goes() {
    for writer in ["client", "supersede", "server", "import"] {
        let _g = WorldsRootGuard::new("first-order");
        let dir = world_dir("w");
        let w = world_of(SECTIONS, crate::block::STONE);
        if writer == "supersede" {
            autosave("w", &world_of(SECTIONS, crate::block::GLASS));
        }
        let (result, steps) = log_steps(|| match writer {
            "client" => keep("w", &w),
            "supersede" => supersede("w", &w),
            "server" => {
                let mut server = crate::server::GameServer::new(0, "w".into(), 5);
                server.world = world_of(SECTIONS, crate::block::STONE);
                server.try_save()
            }
            _ => write_world_folder("w", &WorldMeta::new("w"), &minimal_world_save_for_tests(5), &w),
        });
        result.unwrap_or_else(|e| panic!("{writer}: {e}"));

        let staging = dir.join(STAGED_CHUNKS);
        let commit = synced_then_renamed(&steps, &dir.join("world.dat"));
        let mut sections = 0;
        let mut last = 0;
        for (_, path) in steps.iter().filter(|(w, p)| *w == "rename" && p.starts_with(&staging)) {
            last = last.max(synced_then_renamed(&steps, path));
            sections += 1;
        }
        assert_eq!(sections, SECTIONS, "{writer}");
        for folder in [&staging, &dir, &worlds_root()] {
            synced_between(&steps, folder, last, commit);
        }
        let published = at(&steps, "rename", &dir.join("chunks")).expect("published");
        synced_between(&steps, &dir, commit, published);
        synced_between(&steps, &dir, published, steps.len());
        let dropped = at(&steps, "drop", &dir.join("autosave"));
        assert_eq!(dropped.is_some(), writer == "supersede");
        if let Some(dropped) = dropped {
            synced_between(&steps, &dir, commit, dropped);
            assert!(!dir.join("autosave").exists());
        }
        assert_eq!(opened("w", SECTIONS).1, vec![crate::block::STONE; SECTIONS as usize], "{writer}");
    }
}

/// A section or record that can't be made durable stops the save before its commit: the
/// autosave is still the world, and the next save works.
#[test]
fn a_failed_file_sync_in_a_first_save_keeps_the_autosave_and_commits_nothing() {
    let sections = 4;
    let mut failures = 0;
    for nth in 1.. {
        assert!(nth < 20, "the save never ran out of files to sync");
        let _g = WorldsRootGuard::new("first-file-sync");
        let dir = world_dir("w");
        autosave("w", &world_of(sections, crate::block::GLASS));
        let w = world_of(sections, crate::block::STONE);
        fail_batched_sync(Some(nth));
        let result = supersede("w", &w);
        if !fail_batched_sync(None) {
            result.unwrap();
            break;
        }
        let error = result.unwrap_err();
        assert!(error.contains("injected file sync failure"), "{nth}: {error}");
        if dir.join("world.dat").exists() {
            // Only the world's info, written after the world itself was safe.
            assert!(error.contains("world_meta.json"), "{nth}: {error}");
            assert_eq!(opened("w", sections), (OpenedFrom::LastSave, vec![crate::block::STONE; 4]), "{nth}");
            continue;
        }
        failures += 1;
        assert!(!dir.join("chunks").exists(), "{nth}: nothing was published");
        assert_eq!(opened("w", sections), (OpenedFrom::Autosave, vec![crate::block::GLASS; 4]), "{nth}");
        supersede("w", &w).unwrap_or_else(|e| panic!("{nth}: the next save: {e}"));
        assert_eq!(opened("w", sections), (OpenedFrom::LastSave, vec![crate::block::STONE; 4]), "{nth}");
    }
    assert_eq!(failures, sections + 1, "each section and the world record had a turn");
}

/// The folders that name the staged sections are durable before the commit, or there is none.
#[test]
fn a_failed_folder_sync_before_a_first_saves_commit_keeps_the_autosave() {
    for folder in ["staging", "world", "worlds"] {
        let _g = WorldsRootGuard::new("first-folder-before");
        let dir = world_dir("w");
        autosave("w", &world_of(2, crate::block::GLASS));
        let w = world_of(2, crate::block::STONE);
        let path = match folder {
            "staging" => dir.join(STAGED_CHUNKS),
            "world" => dir.clone(),
            _ => worlds_root(),
        };
        let fault = fail_directory_on_match(&path, 1);
        let error = supersede("w", &w).unwrap_err();
        assert_eq!(fault.failures(), 1, "{folder}");
        drop(fault);
        assert!(error.contains("directory sync failure"), "{folder}: {error}");
        assert!(!dir.join("world.dat").exists() && !dir.join("chunks").exists(), "{folder}");
        assert_eq!(opened("w", 2), (OpenedFrom::Autosave, vec![crate::block::GLASS; 2]), "{folder}");
        supersede("w", &w).unwrap();
        assert_eq!(opened("w", 2), (OpenedFrom::LastSave, vec![crate::block::STONE; 2]), "{folder}");
    }
}

/// `world.dat` is in but its name can't be made durable: the save says it failed and the
/// autosave stays, as a power cut could still lose the new name. The next open, or the next
/// save, finishes the world.
#[test]
fn a_failed_folder_sync_after_a_first_saves_commit_keeps_the_autosave_and_finishes_later() {
    for next in ["open", "save"] {
        let _g = WorldsRootGuard::new("first-folder-after");
        let dir = world_dir("w");
        autosave("w", &world_of(3, crate::block::GLASS));
        let mut w = world_of(3, crate::block::STONE);
        let fault = fail_directory_on_match(&dir, 2);
        let error = supersede("w", &w).unwrap_err();
        assert!(error.contains("directory sync failure"), "{error}");
        assert!(fault.failures() > 0);
        assert!(dir.join("world.dat").is_file(), "committed");
        assert!(dir.join("autosave/world.dat").is_file(), "the older copy is kept");
        // Still failing: nothing is published over a commit that may not last.
        assert!(supersede("w", &w).is_err());
        assert!(dir.join(STAGED_CHUNKS).is_dir() && !dir.join("chunks").exists());
        drop(fault);
        let mut want = vec![crate::block::STONE; 3];
        if next == "save" {
            // A section mined out since is deleted, as it was noted at the commit.
            w.set_block(3, 65, 3, crate::block::AIR);
            want[0] = crate::block::AIR;
            supersede("w", &w).unwrap();
            assert!(!dir.join("chunks/0_4_0.chunk").exists());
        }
        assert_eq!(opened("w", 3), (OpenedFrom::LastSave, want), "{next}");
        assert!(!dir.join(STAGED_CHUNKS).exists() && !dir.join("autosave").exists(), "{next}");
    }
}

/// The publish's own sync is the save's too.
#[test]
fn a_failed_folder_sync_after_a_first_saves_publish_is_reported_and_the_world_is_whole() {
    let _g = WorldsRootGuard::new("first-folder-publish");
    let dir = world_dir("w");
    save_world_meta("w", &WorldMeta::new("w")).unwrap();
    let w = world_of(2, crate::block::STONE);
    let fault = fail_directory_on_match(&dir, 3);
    let error = keep("w", &w).unwrap_err();
    assert!(error.contains("directory sync failure"), "{error}");
    drop(fault);
    assert!(dir.join("chunks").is_dir());
    assert_eq!(opened("w", 2).1, vec![crate::block::STONE; 2]);
    keep("w", &w).unwrap();
}

/// A clock put back between the autosave and the first save can't make the older copy win.
#[test]
fn a_first_save_is_timed_later_than_an_autosave_from_a_fast_clock() {
    let _g = WorldsRootGuard::new("first-time");
    let dir = world_dir("w");
    autosave("w", &world_of(1, crate::block::GLASS));
    let ahead = SystemTime::now() + Duration::from_secs(3600);
    fs::File::options().write(true).open(dir.join("autosave/world.dat")).unwrap().set_modified(ahead).unwrap();
    // Left in place, as when it can't be deleted.
    keep("w", &world_of(1, crate::block::STONE)).unwrap();
    assert!(dir.join("autosave/world.dat").is_file());
    assert_eq!(opened("w", 1), (OpenedFrom::LastSave, vec![crate::block::STONE]));
}

/// A source with a save and an autosave.
fn fork_source() {
    let w = world_of(SECTIONS, crate::block::STONE);
    keep("src", &w).unwrap();
    autosave("src", &w);
}

#[test]
fn a_fork_is_on_the_disk_before_it_is_reported_done() {
    let _g = WorldsRootGuard::new("fork-order");
    fork_source();
    let (name, steps) = log_steps(|| fork_world("src", "Src"));
    let dir = world_dir(&name.unwrap());
    let end = steps.len();
    let mut files = 0;
    for (_, path) in steps.iter().filter(|(w, _)| *w == "rename") {
        assert!(path.starts_with(&dir), "{}", path.display());
        let renamed = synced_then_renamed(&steps, path);
        synced_between(&steps, path.parent().unwrap(), renamed, end);
        files += 1;
    }
    // Both copies of every section, both saves and the info.
    assert_eq!(files, 2 * SECTIONS + 3);
    let commit = at(&steps, "rename", &dir.join("world.dat")).unwrap();
    for folder in [dir.join("chunks"), dir.join("autosave/chunks"), dir.join("autosave")] {
        synced_between(&steps, &folder, 0, commit);
    }
    synced_between(&steps, &worlds_root(), commit, end);
    for rel in FORKED_SAVES {
        let time = |root: &Path| fs::metadata(root.join(rel)).unwrap().modified().unwrap();
        assert_eq!(time(&dir), time(&world_dir("src")), "{rel} keeps its time");
    }
}

#[test]
fn a_fork_that_cannot_be_made_durable_is_refused_and_removed() {
    let _g = WorldsRootGuard::new("fork-sync");
    fork_source();
    let would_be = world_dir(&sanitize_folder_name("Src (fork)"));
    for folder in [worlds_root(), would_be.clone(), would_be.join("chunks")] {
        let fault = fail_directory_on_match(&folder, 1);
        let error = fork_world("src", "Src").unwrap_err();
        assert!(fault.failures() > 0 && error.contains("directory sync failure"), "{error}");
        drop(fault);
        assert!(!would_be.exists(), "{}: the part copy is removed", folder.display());
    }
    // The first of a group, the first of the next, and the last files written.
    for nth in [1, SECTIONS as usize, 2 * SECTIONS as usize + 3] {
        fail_batched_sync(Some(nth));
        let error = fork_world("src", "Src").unwrap_err();
        assert!(fail_batched_sync(None) && error.contains("injected file sync failure"), "{nth}: {error}");
        assert!(!would_be.exists(), "{nth}: the part copy is removed");
    }
    fork_world("src", "Src").unwrap();
}
