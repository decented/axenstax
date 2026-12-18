//! A full disk, met before a save starts (the free-space preflight) and at every write boundary inside it
//! (Spec 02 §8.4, "A full disk"). Either way the last save and the autosave stay byte for byte, the player is
//! told it is the disk, and a retry once there is room commits exactly once.
use super::*;
use crate::{block, player_slot::PlayerSlot, save_failure::Cause, world::World};
use std::collections::BTreeMap;

const TARGETS: [Target; 4] = [Target::Manual, Target::Supersede, Target::Autosave, Target::Dedicated];
const SECTIONS: i32 = 3;

fn write_as(name: &str, w: &World, target: Target) -> Result<(), String> {
    let seats = &[PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)];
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

fn wide(w: &mut World, block: u16) {
    for i in 0..SECTIONS {
        w.set_block(i * 16 + 3, 65, 3, block);
    }
}

/// Every file and folder under `dir` with its bytes: a refused save must not even make a folder.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(at) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = p.strip_prefix(root).unwrap().display().to_string();
            if p.is_dir() {
                out.insert(format!("{name}/"), Vec::new());
                walk(root, &p, out);
            } else {
                out.insert(name, fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn told(why: &str) {
    assert_eq!(Cause::of(why), Cause::DiskFull, "{why}");
    let toast = crate::world_exit::save_failed_toast(why);
    assert!(toast.contains("still open") && toast.contains("last save is safe"), "{toast}");
    assert!(toast.contains("Free some disk space"), "{toast}");
}

/// A world saved and autosaved as stone, then changed to glass in memory.
fn setup(name: &str) -> World {
    let mut w = World::new();
    wide(&mut w, block::STONE);
    write_as(name, &w, Target::Manual).unwrap();
    write_as(name, &w, Target::Autosave).unwrap();
    wide(&mut w, block::GLASS);
    w.total_ticks += 7;
    w
}

fn no_leftovers(root: &Path) {
    assert!(!pending(root).unwrap());
    assert!(!root.join(PREP).exists() && !root.join(UNDO).exists());
    for at in ["", "chunks", "autosave", "autosave/chunks"] {
        for e in fs::read_dir(root.join(at)).into_iter().flatten().flatten() {
            assert!(e.path().extension().is_none_or(|x| x != "tmp"), "{}", e.path().display());
        }
    }
}

#[test]
fn too_little_free_space_refuses_every_save_before_it_changes_anything() {
    for target in TARGETS {
        let _guard = save::WorldsRootGuard::new("disk-preflight");
        let root = save::world_dir("w");
        let w = setup("w");
        let before = tree(&root);
        let why = crate::save_headroom::with_free_bytes(Some(0), || write_as("w", &w, target)).unwrap_err();
        told(&why);
        assert_eq!(tree(&root), before, "{target:?}: a refused save changed the world folder");
        // Room for the save, once it is counted with its backup, is room enough.
        crate::save_headroom::with_free_bytes(Some(1 << 40), || write_as("w", &w, target)).unwrap();
        assert_eq!(loaded("w", target).get_block(3, 65, 3), block::GLASS, "{target:?}");
        no_leftovers(&root);
    }
}

#[test]
fn a_save_that_just_fits_goes_ahead_and_one_byte_short_does_not() {
    let _guard = save::WorldsRootGuard::new("disk-preflight-edge");
    let root = save::world_dir("w");
    let w = setup("w");
    let before = tree(&root);
    // What the save asks for, read from a refusal.
    crate::save_headroom::with_free_bytes(Some(0), || write_as("w", &w, Target::Manual)).unwrap_err();
    let need = crate::save_headroom::last_need().unwrap();
    let why = crate::save_headroom::with_free_bytes(Some(need - 1), || write_as("w", &w, Target::Manual)).unwrap_err();
    told(&why);
    assert_eq!(tree(&root), before);
    crate::save_headroom::with_free_bytes(Some(need), || write_as("w", &w, Target::Manual)).unwrap();
    assert_eq!(loaded("w", Target::Manual).get_block(3, 65, 3), block::GLASS);
}

#[test]
fn the_journals_backups_are_not_counted_as_room_the_save_needs() {
    let _guard = save::WorldsRootGuard::new("disk-preflight-backups");
    let root = save::world_dir("w");
    let w = setup("w");
    let live: usize = tree(&root).iter().filter(|(k, _)| !k.starts_with("autosave")).map(|(_, v)| v.len()).sum();
    // A dedicated save writes no metadata: it needs the new files, margin aside, and not the old ones as well.
    crate::save_headroom::with_free_bytes(Some(0), || write_as("w", &w, Target::Dedicated)).unwrap_err();
    let need = crate::save_headroom::last_need().unwrap() - (1 << 20);
    assert!(need <= live as u64 + 1024, "need {need} for {live} live bytes: the backups were counted");
}

#[test]
fn a_refused_save_over_an_orphaned_autosave_keeps_every_byte_of_it() {
    let _guard = save::WorldsRootGuard::new("disk-preflight-orphan");
    let root = save::world_dir("w");
    let w = setup("w");
    // An autosave whose record is gone: its sections are quarantined before any save of it begins.
    fs::remove_file(root.join("autosave/world.dat")).unwrap();
    let contents = |t: BTreeMap<String, Vec<u8>>| {
        let mut all: Vec<Vec<u8>> = t.into_iter().filter(|(k, v)| !k.ends_with('/') && !v.is_empty()).map(|(_, v)| v).collect();
        all.sort();
        all
    };
    let before = contents(tree(&root));
    let why = crate::save_headroom::with_free_bytes(Some(0), || write_as("w", &w, Target::Autosave)).unwrap_err();
    told(&why);
    assert_eq!(contents(tree(&root)), before, "a refused save lost or changed saved bytes");
}

#[test]
fn a_free_space_probe_that_fails_never_blocks_a_save() {
    let _guard = save::WorldsRootGuard::new("disk-preflight-probe");
    let w = setup("w");
    crate::save_headroom::with_free_bytes(None, || write_as("w", &w, Target::Manual)).unwrap();
    assert_eq!(loaded("w", Target::Manual).get_block(3, 65, 3), block::GLASS);
}

#[test]
fn a_full_disk_at_each_write_boundary_leaves_the_last_save_alone_and_a_retry_commits_once() {
    for target in TARGETS {
        let mut boundaries = std::collections::BTreeSet::new();
        for nth in 1.. {
            assert!(nth < 400, "{target:?}: the save never ran out of boundaries");
            let _guard = save::WorldsRootGuard::new("disk-boundaries");
            let root = save::world_dir("w");
            let w = setup("w");
            let before = tree(&root);
            fsync::tests::inject_enospc(Some(nth));
            let result = write_as("w", &w, target);
            let Some(boundary) = fsync::tests::inject_enospc(None) else {
                result.unwrap();
                break;
            };
            boundaries.insert(boundary);
            told(&result.unwrap_err());
            if boundary == "directory sync" {
                // The new generation is already live when the folder's last sync fails: the world is whole,
                // either generation, and the next save finishes the cleanup.
                if pending(&root).unwrap() {
                    // The folder's sync after the undo folder was published: the journal is live, nothing
                    // else is, and the next open or save puts the last save back.
                    recover(&root).unwrap();
                }
                let back = loaded("w", target);
                let first = back.get_block(3, 65, 3);
                assert!(first == block::STONE || first == block::GLASS, "{target:?} {nth}");
                for i in 0..SECTIONS {
                    assert_eq!(back.get_block(i * 16 + 3, 65, 3), first, "{target:?} {nth} section {i}");
                }
                write_as("w", &w, target).unwrap();
                no_leftovers(&root);
                assert_eq!(loaded("w", target).get_block(3, 65, 3), block::GLASS, "{target:?} {nth}");
                continue;
            }
            if pending(&root).unwrap() {
                // Only the last rename, the one that publishes the new generation, can leave the journal
                // behind: the next open or save puts the last save back (Spec 02 §8.2.1).
                assert_eq!(boundary, "rename", "{target:?} {nth}");
                recover(&root).unwrap();
            }
            no_leftovers(&root);
            assert_eq!(tree(&root), before, "{target:?} {nth} ({boundary}): the last save changed");
            // The disk has room again: the retry commits, once.
            write_as("w", &w, target).unwrap();
            no_leftovers(&root);
            let back = loaded("w", target);
            for i in 0..SECTIONS {
                assert_eq!(back.get_block(i * 16 + 3, 65, 3), block::GLASS, "{target:?} {nth} section {i}");
            }
        }
        for boundary in ["create", "write", "sync", "rename", "directory sync"] {
            assert!(boundaries.contains(boundary), "{target:?}: no {boundary} boundary was tried: {boundaries:?}");
        }
    }
}
