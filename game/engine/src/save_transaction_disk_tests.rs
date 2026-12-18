//! A full disk at every write boundary inside a save (Spec 02 §8.4, "A full disk"). The last save and the
//! autosave stay byte for byte, the player is told it is the disk, and a retry once there is room commits once.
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
            if boundary == "directory sync" && !pending(&root).unwrap() && root.join(PREP).exists() {
                // Only the folder's last sync, after the commit rename, can leave the NEW generation live. The
                // next save finishes the cleanup, and changes nothing else: the whole tree is the retry's.
                let landed = tree(&root);
                write_as("w", &w, target).unwrap();
                no_leftovers(&root);
                let mut settled = landed;
                settled.retain(|k, _| !k.starts_with(PREP));
                let mut after = tree(&root);
                after.retain(|k, _| !k.starts_with(PREP));
                if target == Target::Supersede {
                    // Retiring the autosave comes after the commit; the retry is what finishes it.
                    settled.retain(|k, _| !k.starts_with("autosave"));
                    after.retain(|k, _| !k.starts_with("autosave"));
                }
                // The same files, byte for byte. The world record and its metadata carry the time they were
                // written, so those two are judged by what they load as, and no other file may differ.
                assert_eq!(after.keys().collect::<Vec<_>>(), settled.keys().collect::<Vec<_>>(), "{target:?} {nth}");
                let changed: Vec<_> = after.iter().filter(|(k, v)| settled[*k] != **v).map(|(k, _)| k.as_str()).collect();
                assert!(
                    changed.iter().all(|k| k.ends_with("world.dat") || *k == "world_meta.json"),
                    "{target:?} {nth}: the retry changed {changed:?}"
                );
                serde_json::from_slice::<serde_json::Value>(&after["world_meta.json"]).unwrap();
                assert_eq!(loaded("w", target).get_block(3, 65, 3), block::GLASS, "{target:?} {nth}");
                continue;
            }
            if pending(&root).unwrap() {
                // A failure while publishing the undo folder, or in the folder sync straight after it, leaves the
                // journal behind with nothing else changed: the next open or save puts the last save back
                // (Spec 02 §8.2.1). Every other failure before the commit rolls back on the spot.
                assert!(["rename", "directory sync"].contains(&boundary), "{target:?} {nth}: {boundary}");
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
