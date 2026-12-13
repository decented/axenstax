//! How long a save holds the game after a build of a given size. Opt in, on the disk worlds live on:
//! see "Timing a save after a large build" in `docs/testing/storage-pressure.md`.
use super::*;
use crate::{block, player_slot::PlayerSlot, world::World};

const SIZES: [i32; 4] = [4, 64, 512, 2_000];
const RUNS: usize = 5;
/// Columns along one side of the build.
const SIDE: i32 = 25;

/// Rebuild `sections` whole sections, each unlike any other and unlike its last `turn`.
fn build(w: &mut World, sections: i32, turn: i32) {
    const KINDS: [u16; 5] = [block::STONE, block::GLASS, block::DIRT, block::COBBLESTONE, block::OAK_PLANKS];
    for i in 0..sections {
        let (cx, cz, cy) = (i % SIDE, i / SIDE % SIDE, 4 + i / (SIDE * SIDE));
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
