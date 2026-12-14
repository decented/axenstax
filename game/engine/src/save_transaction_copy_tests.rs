//! A save of [`World::save_copy`] leaves the files a save of the world itself would (Spec 02 §8.4).
use super::*;
use crate::biome::{BiomeGenerator, Generator};
use crate::{block, player_slot::PlayerSlot, world::World};
use std::collections::BTreeMap;

const SEED: u32 = 51;
/// Columns along a row: one changed, one changed and then out of range, one mined out, and one
/// nobody touched.
const LIVE: i32 = 0;
const AWAY: i32 = 1;
const MINED: i32 = 2;
const PRISTINE: i32 = 3;
/// Sections above any terrain.
const HIGH: i32 = 12;
const HIGHER: i32 = 13;

fn cell(cx: i32, cy: i32) -> (i32, i32, i32) {
    (cx * 16 + 5, cy * 16 + 5, 5)
}

fn place(w: &mut World, (x, y, z): (i32, i32, i32), free: bool) {
    w.place_player_block_as_deciding(x, y, z, block::OAK_PLANKS, None, free);
}

fn mine(w: &mut World, (x, y, z): (i32, i32, i32)) {
    w.set_block(x, y, z, block::AIR);
    w.set_placed(x, y, z, false);
}

fn seats() -> [PlayerSlot; 1] {
    [PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)]
}

/// Every file under `dir`, by its path from there.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![dir.to_owned()];
    while let Some(at) = waiting.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                found.insert(path.strip_prefix(dir).unwrap().to_owned(), fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn a_save_copy_writes_the_files_the_world_itself_would() {
    let _guard = save::WorldsRootGuard::new("save-copy");
    let terrain = BiomeGenerator::new(SEED, Generator::V2);
    let mut w = World::new();
    for cx in [LIVE, AWAY, MINED, PRISTINE] {
        w.generate_column(cx, 0, &terrain);
    }
    for cx in [LIVE, AWAY, MINED] {
        place(&mut w, cell(cx, HIGH), false);
    }
    // Both folders start from the same two saves, so each journal has files to replace.
    for name in ["world", "copy"] {
        save::save_world(name, &w, &seats(), SEED, &[], &[], None, None).unwrap();
        save::autosave_world(name, &w, &seats(), SEED, &[], &[], None, None).unwrap();
    }

    let (x, y, z) = cell(LIVE, HIGH);
    place(&mut w, (x + 1, y, z), true);
    place(&mut w, cell(LIVE, HIGHER), false);
    let (x, y, z) = cell(AWAY, HIGH);
    place(&mut w, (x + 1, y, z), true);
    mine(&mut w, (x, y, z));
    place(&mut w, cell(AWAY, HIGHER), false);
    assert!(w.evict_column(AWAY, 0));
    mine(&mut w, cell(MINED, HIGH));
    // Built and mined out again between saves: no file was ever written for it.
    place(&mut w, cell(MINED, HIGHER), false);
    mine(&mut w, cell(MINED, HIGHER));
    w.total_ticks += 99;

    let record = save::try_build_world_save(&w, &seats(), SEED, &[], &[], None, None).unwrap();
    let encoded = crate::save_format::encode_world_save(&record).unwrap();
    let meta = save::WorldMeta::new("w");
    let copy = w.save_copy(save::ChunksToWrite::ChangedColumns, usize::MAX).unwrap();
    assert!(!w.knows_disk_chunk((LIVE, HIGHER, 0)));
    let save_as = |name: &str, w: &World| {
        let root = save::world_dir(name);
        write(&root, Target::Autosave, w, &encoded, Some(&meta), &mut |_| Ok(())).unwrap();
        (files(&root.join("autosave")), fs::read(root.join("world_meta.json")).unwrap())
    };
    let from_copy = save_as("copy", &copy);
    assert!(w.knows_disk_chunk((LIVE, HIGHER, 0)), "the world did not learn of a file its copy wrote");
    let from_world = save_as("world", &w);
    assert_eq!(from_copy.0.keys().collect::<Vec<_>>(), from_world.0.keys().collect::<Vec<_>>());
    for (path, bytes) in &from_world.0 {
        // Not `assert_eq!` on the bytes: a failure would print the whole section.
        assert!(from_copy.0[path] == *bytes, "{} differs", path.display());
    }
    assert!(from_copy.1 == from_world.1, "the metadata differs");

    // Every kind of section really was among them.
    let file = |cx: i32, cy: i32| from_world.0.get(&PathBuf::from(format!("chunks/{cx}_{cy}_0.chunk")));
    for cx in [LIVE, AWAY] {
        assert!(file(cx, 0).is_some() && file(cx, HIGHER).is_some(), "column {cx} is whole");
        assert_eq!(file(cx, HIGH).unwrap().len(), crate::chunk_record::FREE_LEN, "column {cx} keeps its free cell");
    }
    assert!(file(MINED, HIGH).is_some_and(|record| record.iter().all(|&b| b == 0)), "recorded as mined out");
    assert!(file(MINED, HIGHER).is_none(), "no file, so nothing to record");
    assert!((0..16).all(|cy| file(PRISTINE, cy).is_none()), "regenerated, never saved");
}

#[test]
fn what_an_old_save_copy_notes_never_reaches_the_next_world() {
    let mut w = World::new();
    w.set_block(1, 65, 1, block::STONE);
    let copy = w.save_copy(save::ChunksToWrite::ChangedColumns, usize::MAX).unwrap();
    copy.note_disk_chunk((0, 4, 0));
    assert!(w.knows_disk_chunk((0, 4, 0)));
    w.forget_disk_chunks();
    assert!(!w.knows_disk_chunk((0, 4, 0)));
    copy.note_disk_chunk((9, 4, 9));
    assert!(!w.knows_disk_chunk((9, 4, 9)));
}
