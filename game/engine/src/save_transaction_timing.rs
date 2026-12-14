//! How long a save holds the game after a build of a given size. Opt in, on the disk worlds live on:
//! see "Timing a save after a large build" in `docs/testing/storage-pressure.md`.
use super::*;
use crate::{authorship::AuthorKey, background_save, block, player_slot::PlayerSlot, world::World};
use std::{collections::BTreeMap, ffi::OsString, time::{Duration, Instant, SystemTime}};

const SIZES: [i32; 4] = [4, 64, 512, 2_000];
const RUNS: usize = 5;
/// Columns along one side of the build.
const SIDE: i32 = 25;
/// The same for a build of up to 10,000 sections, which would otherwise pass the world's top.
const WIDE: i32 = 50;

fn build(w: &mut World, sections: i32, turn: i32) {
    build_on(w, SIDE, sections, turn);
}

/// The section `i` of a build `side` columns wide.
fn section(side: i32, i: i32) -> (i32, i32, i32) {
    (i % side, 4 + i / (side * side), i / side % side)
}

/// Rebuild `sections` whole sections, each unlike any other and unlike its last `turn`.
fn build_on(w: &mut World, side: i32, sections: i32, turn: i32) {
    const KINDS: [u16; 5] = [block::STONE, block::GLASS, block::DIRT, block::COBBLESTONE, block::OAK_PLANKS];
    for i in 0..sections {
        let (cx, cy, cz) = section(side, i);
        for n in 0..16 * 16 * 16_i32 {
            let pick = (n ^ (n >> 5)).wrapping_mul(7).wrapping_add(i + turn) % KINDS.len() as i32;
            w.set_block(cx * 16 + n % 16, cy * 16 + n / 256, cz * 16 + n / 16 % 16, KINDS[pick as usize]);
        }
    }
}

fn load() -> String {
    fs::read_to_string("/proc/loadavg").map_or_else(|_| "?".into(), |l| l.split(' ').take(1).collect())
}

/// Refuse a temporary folder in memory, where a sync costs nothing.
#[cfg(target_os = "linux")]
fn on_a_disk(path: &Path) {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid C string, and a zeroed buffer of the type the call fills.
    let info = unsafe {
        let mut info: libc::statfs = std::mem::zeroed();
        assert_eq!(libc::statfs(path.as_ptr(), &mut info), 0);
        info
    };
    assert_ne!(info.f_type, libc::TMPFS_MAGIC, "set TMPDIR to a folder on a disk");
}

#[test]
#[ignore = "a timing on a real disk, see docs/testing/storage-pressure.md"]
fn a_save_after_a_large_build() {
    println!("SAVE target sections bytes run load total_ms stages_ms");
    for target in [Target::Supersede, Target::Autosave, Target::Dedicated] {
        for sections in SIZES {
            let _guard = save::WorldsRootGuard::new("save-timing");
            let root = save::world_dir("w");
            let mut w = World::new();
            build(&mut w, sections, 0);
            let seats = &[PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)];
            let save_as = |w: &World| match target {
                Target::Autosave => save::autosave_world("w", w, seats, 51, &[], &[], None, None),
                Target::Dedicated => {
                    let record = save::try_build_world_save(w, seats, 51, &[], &[], None, None)?;
                    let encoded = crate::save_format::encode_world_save(&record)?;
                    write(&root, target, w, &encoded, None, &mut |_| Ok(()))
                }
                _ => save::save_world_superseding_autosave("w", w, seats, 51, &[], &[], None, None),
            };
            save::save_world("w", &w, seats, 51, &[], &[], None, None).unwrap();
            #[cfg(target_os = "linux")]
            on_a_disk(&root);
            save_as(&w).unwrap();
            for run in 1..=RUNS {
                build(&mut w, sections, run as i32);
                w.total_ticks += 1;
                let before = load();
                let ((total, saved), stages) = rehearsal_timing::frame(|| {
                    let start = std::time::Instant::now();
                    let saved = save_as(&w);
                    (start.elapsed(), saved)
                });
                saved.unwrap();
                let chunks = target.dir(&root).join("chunks");
                let bytes: u64 = fs::read_dir(chunks).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
                let stages: Vec<String> = stages
                    .iter()
                    .map(|s| format!("{}={:.1}", s["stage"].as_str().unwrap(), s["elapsed_ms"].as_f64().unwrap()))
                    .collect();
                println!(
                    "SAVE {target:?} {sections} {bytes} {run} {before} {:.1} {}",
                    total.as_secs_f64() * 1000.0,
                    stages.join("; ")
                );
            }
        }
    }
}

/// Say that players placed every `nth` cell of the build: a host and a visitor, section about.
fn claim(w: &mut World, side: i32, sections: i32, nth: i32) {
    let placers = [AuthorKey::Local(0), AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&[7; 32]))];
    for i in 0..sections {
        let (cx, cy, cz) = section(side, i);
        let placer = &placers[i as usize % placers.len()];
        for n in (0..16 * 16 * 16_i32).step_by(nth as usize) {
            let (x, y, z) = (cx * 16 + n % 16, cy * 16 + n / 256, cz * 16 + n / 16 % 16);
            w.set_placed(x, y, z, true);
            w.record_author(x, y, z, Some(placer));
        }
    }
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// The three parts of an autosave that stay on the game's thread. A thread of its own does the rest.
#[test]
#[ignore = "a timing, see docs/testing/storage-pressure.md"]
fn the_parts_of_a_save_that_must_stay_on_the_game_thread() {
    println!("HOLD sections placed_one_in record_bytes section_bytes run load copy_ms record_ms encode_ms");
    // 0: nobody placed any of it.
    for (sections, nth) in [(500, 0), (2_000, 0), (5_000, 0), (10_000, 0), (2_000, 8), (2_000, 1)] {
        let mut w = World::new();
        build_on(&mut w, WIDE, sections, 0);
        if nth > 0 {
            claim(&mut w, WIDE, sections, nth);
        }
        let seats = &[PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)];
        for run in 1..=RUNS {
            let before = load();
            let start = Instant::now();
            let copy = w.save_copy(save::ChunksToWrite::ChangedColumns, usize::MAX).unwrap();
            let copied = start.elapsed();
            let start = Instant::now();
            let record = save::try_build_world_save(&w, seats, 51, &[], &[], None, None).unwrap();
            let built = start.elapsed();
            let start = Instant::now();
            let encoded = crate::save_format::encode_world_save(&record).unwrap();
            let encode = start.elapsed();

            assert_eq!(copy.persistable_chunks().count(), sections as usize);
            let rows = record.block_authors.as_ref().map_or(0, |a| a.chunks.iter().map(|c| c.3.len()).sum::<usize>());
            assert_eq!(rows, if nth == 0 { 0 } else { (sections * 4096 / nth) as usize });
            crate::save_format::check_world_dat_size(&encoded).expect("a world the game would save");
            println!(
                "HOLD {sections} {nth} {} {} {run} {before} {:.1} {:.1} {:.1}",
                encoded.len(),
                sections as usize * size_of::<crate::chunk::Chunk>(),
                ms(copied),
                ms(built),
                ms(encode)
            );
        }
    }
}

/// When each section's file in the autosave was written.
fn autosaved(root: &Path) -> BTreeMap<OsString, SystemTime> {
    fs::read_dir(root.join("autosave/chunks"))
        .into_iter()
        .flatten()
        .map(|f| f.unwrap())
        .map(|f| (f.file_name(), f.metadata().unwrap().modified().unwrap()))
        .collect()
}

/// A manual save drops the autosave it supersedes, so the next autosave has no files to match and
/// writes every section the world has saved, however little changed. `held_ms` is all the game waits for.
#[test]
#[ignore = "a timing on a real disk, see docs/testing/storage-pressure.md"]
fn the_first_autosave_after_a_manual_save() {
    const SECTIONS: i32 = 2_000;
    println!("FIRST autosave written run load held_ms total_ms stages_ms");
    let _guard = save::WorldsRootGuard::new("first-autosave");
    let root = save::world_dir("w");
    let mut w = World::new();
    build(&mut w, SECTIONS, 0);
    let seats = &[PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)];
    save::save_world("w", &w, seats, 51, &[], &[], None, None).unwrap();
    #[cfg(target_os = "linux")]
    on_a_disk(&root);

    let mut changes = 0;
    let mut one_block_then_autosave = |w: &mut World, kind: &str, run: usize| {
        changes += 1;
        w.set_block(0, 64, 0, if changes % 2 == 1 { block::OAK_LOG } else { block::STONE });
        w.total_ticks += 1;
        let before = autosaved(&root);
        let busy = load();
        let ((held, total, done), mut stages) = rehearsal_timing::frame(|| {
            let start = Instant::now();
            let job = background_save::take("w", w, seats, 51, &background_save::tests::parts(), None);
            let running = background_save::Running::start(job.unwrap().expect("few enough to copy")).unwrap();
            let held = start.elapsed();
            let done = running.finish();
            (held, start.elapsed(), done)
        });
        done.saved.unwrap();
        stages.extend(done.stages);
        let after = autosaved(&root);
        assert_eq!(after.len(), SECTIONS as usize);
        let written = after.iter().filter(|(name, at)| before.get(*name) != Some(*at)).count();
        let stages: Vec<String> = stages
            .iter()
            .map(|s| format!("{}={:.1}", s["stage"].as_str().unwrap(), s["elapsed_ms"].as_f64().unwrap()))
            .collect();
        println!("FIRST {kind} {written} {run} {busy} {:.1} {:.1} {}", ms(held), ms(total), stages.join("; "));
        written
    };
    for run in 1..=RUNS {
        save::save_world_superseding_autosave("w", &w, seats, 51, &[], &[], None, None).unwrap();
        assert!(!root.join("autosave").exists());
        assert_eq!(one_block_then_autosave(&mut w, "first", run), SECTIONS as usize);
        assert_eq!(one_block_then_autosave(&mut w, "next", run), 1);
    }
}
