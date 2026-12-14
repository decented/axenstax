//! Whoever touches a world's folder during a save on another thread waits for
//! it, and then does its own work in full.
use super::*;
use crate::save::{self, WorldsRootGuard};
use crate::{block, world::World};
use std::time::Duration;

static WAITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static ARRIVED: Condvar = Condvar::new();

pub(super) fn note_waiting(dir: &Path) {
    WAITING.lock().unwrap().push(dir.to_path_buf());
    ARRIVED.notify_all();
}

/// Has anyone waited for `dir`? Gives up after half a minute.
pub(crate) fn someone_waits(dir: &Path) -> bool {
    let list = WAITING.lock().unwrap();
    let (mut list, _) = ARRIVED
        .wait_timeout_while(list, Duration::from_secs(30), |list| !list.iter().any(|d| d == dir))
        .unwrap();
    let seen = list.iter().any(|d| d == dir);
    list.retain(|d| d != dir);
    seen
}

/// Run `save` on another thread, stopped where it first changes the folder, and
/// `play` on this one. The save goes on only once `play` waits for it.
pub(crate) fn during_a_save<T>(
    name: &str,
    save: impl FnOnce() -> Result<(), String> + Send,
    play: impl FnOnce() -> T,
) -> (T, Result<(), String>) {
    let (root, dir) = (save::worlds_root(), save::world_dir(name));
    let busy = mark(&dir);
    let held = crate::save_fence::hold::hold(&dir);
    std::thread::scope(|threads| {
        let saving = threads.spawn(move || busy.run(|| save::with_worlds_root(&root, save)));
        assert!(held.wait_arrived(), "the save never reached its first change");
        threads.spawn(|| {
            let waited = someone_waits(&dir);
            held.release();
            assert!(waited, "nothing waited for the save");
        });
        let played = play();
        (played, saving.join().unwrap())
    })
}

fn seats() -> [crate::player_slot::PlayerSlot; 1] {
    [crate::player_slot::PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)]
}

/// A world saved once by hand, then built on.
fn built_on(name: &str) -> World {
    let mut world = World::new();
    world.set_block(1, 65, 1, block::STONE);
    save::save_world(name, &world, &seats(), 51, &[], &[], None, None).unwrap();
    world.set_block(40, 65, 1, block::GLASS);
    world.total_ticks += 123;
    world
}

fn autosave(name: &str, world: &World) -> Result<(), String> {
    save::autosave_world(name, world, &seats(), 51, &[], &[], None, None)
}

fn assert_no_journal(dir: &Path) {
    for left in [".save-undo", ".save-preparing", "joiners.new"] {
        assert!(!dir.join(left).exists(), "{left}");
    }
}

/// The first Satori found while the world saves. Refusing the write lost it, and
/// letting it land before the save's own metadata lost it as well.
#[test]
fn world_information_changed_during_a_save_keeps_both_changes() {
    let _root = WorldsRootGuard::new("busy-meta");
    let world = built_on("w");
    let ticks = world.total_ticks;
    let (written, saved) = during_a_save(
        "w",
        move || autosave("w", &world),
        || {
            let mut meta = save::load_world_meta("w");
            meta.genesis_block_found = true;
            save::save_world_meta("w", &meta)
        },
    );
    saved.unwrap();
    written.unwrap();
    let meta = save::load_world_meta("w");
    assert!(meta.genesis_block_found, "the change made during the save");
    assert_eq!(meta.total_ticks, ticks, "the save's own change");
    assert_no_journal(&save::world_dir("w"));
}

/// A handover's freeze hears of the whole save, not half of one.
#[test]
fn a_freeze_during_a_save_waits_for_all_of_it() {
    let _root = WorldsRootGuard::new("busy-freeze");
    let dir = save::world_dir("w");
    let world = built_on("w");
    let ((), saved) = during_a_save("w", move || autosave("w", &world), || crate::save_fence::raise(&dir));
    saved.expect("the save finished before the freeze");
    assert!(crate::save_fence::is_up(&dir));
    assert_no_journal(&dir);
    assert!(save::has_autosave("w"));
    crate::save_fence::forget(&dir);
    let mut back = World::new();
    save::load_autosave("w", &mut back).unwrap();
    assert_eq!(back.get_block(40, 65, 1), block::GLASS);
}

/// A save on this thread starts only once the other has finished.
#[test]
fn a_second_save_waits_its_turn() {
    let _root = WorldsRootGuard::new("busy-second");
    let world = built_on("w");
    let mut newer = World::new();
    newer.set_block(1, 65, 1, block::DIRT);
    let (second, first) = during_a_save("w", move || autosave("w", &world), || {
        save::save_world_superseding_autosave("w", &newer, &seats(), 51, &[], &[], None, None)
    });
    first.unwrap();
    second.unwrap();
    assert!(!save::has_autosave("w"), "the later save replaced it");
    let mut back = World::new();
    save::load_world("w", &mut back).unwrap();
    assert_eq!(back.get_block(1, 65, 1), block::DIRT);
}

/// A save that panics, and one whose thread never started.
#[test]
fn a_save_that_dies_leaves_nobody_waiting() {
    let _root = WorldsRootGuard::new("busy-dies");
    let dir = save::world_dir("w");
    let busy = mark(&dir);
    let died: std::thread::Result<()> =
        std::thread::spawn(move || busy.run(|| panic!("the save thread died (test)"))).join();
    assert!(died.is_err());
    wait(&dir);
    drop(mark(&dir));
    wait(&dir);
    assert!(!folders().contains(&dir));
}
