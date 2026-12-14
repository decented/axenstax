//! One process at a time has a world open (Spec 02 §8.4). The game holds this lock from
//! opening a world of its own until it has left it, and the dedicated server for as long as
//! it runs; two of them on one folder would each save over the other's changes.
//!
//! It is an advisory lock on `.<folder>.session`, beside the world's folder: separate from
//! `.<folder>.lock`, which a save holds only while it writes, and outside the folder, so
//! deleting the world doesn't remove a file somebody holds. A world a home Keep has run
//! already has a lock of its own (`keep_world::LOCK_FILE`); that one is taken instead, so
//! the game never holds two. A starting Keep takes both ([`open_for_keep`]). The operating system lets go when the process ends, however it
//! ends. The file stays, empty.
use crate::handover::live::world_lock::{self, LiveLock, LockError};
use std::path::{Path, PathBuf};

/// What the player is told.
pub(crate) const OPEN_ELSEWHERE: &str =
    "This world is open in another copy of the game, or on a server, on this device. Close it there first, then try again.";

/// A world held open, until this is dropped. Shared inside one process, so the session can
/// export or fork its own world. Empty where the folder gives no lock.
#[derive(Default)]
pub(crate) struct WorldSession(#[allow(dead_code)] Option<LiveLock>);

fn lock_path(dir: &Path) -> PathBuf {
    let keep = dir.join(crate::keep_world::LOCK_FILE);
    if keep.is_file() {
        return keep;
    }
    session_path(dir)
}

fn session_path(dir: &Path) -> PathBuf {
    let root = dir.parent().unwrap_or(Path::new("."));
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    root.join(format!(".{}.session", dir.file_name().unwrap_or_default().to_string_lossy()))
}

/// Hold the world folder `dir`, or say it is open elsewhere. Never makes `dir`. A folder
/// that can't be locked (read-only, or a filesystem without locks) stops nobody playing:
/// it is logged, and the world opens as it did before this lock.
pub(crate) fn open(dir: &Path) -> Result<WorldSession, String> {
    if let Some(root) = dir.parent() {
        // The first world of all. A failure shows below.
        let _ = std::fs::create_dir_all(root);
    }
    hold(&lock_path(dir))
}

fn hold(path: &Path) -> Result<WorldSession, String> {
    match world_lock::acquire_session(path) {
        Ok(lock) => Ok(WorldSession(Some(lock))),
        Err(LockError::HeldElsewhere) => Err(OPEN_ELSEWHERE.to_owned()),
        Err(why) => {
            log::warn!("{} can't be locked ({why:?}); nothing here stops another copy of the game opening this world too", path.display());
            Ok(WorldSession(None))
        }
    }
}

/// What a home Keep holds beside its own lock, taken before it: a game that opened this world before any Keep had run it
/// holds only `.<folder>.session`, and the Keep's new lock file would not show that.
pub(crate) fn open_for_keep(dir: &Path) -> Result<WorldSession, String> {
    hold(&session_path(dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handover::live::world_lock::tests::ChildHolder;
    use crate::save::{self, WorldsRootGuard, world_dir};

    fn saved(name: &str) {
        let mut w = crate::world::World::new();
        w.set_block(1, 65, 1, crate::block::STONE);
        save::write_world_folder(name, &save::WorldMeta::new(name), &save::minimal_world_save_for_tests(5), &w).unwrap();
    }

    /// Another process's try, as it would see this one's hold.
    fn free_to_others(path: &Path) -> bool {
        std::fs::File::options().read(true).write(true).open(path).unwrap().try_lock().is_ok()
    }

    #[test]
    fn a_world_open_in_another_process_cannot_be_opened_changed_or_copied_here() {
        let _g = WorldsRootGuard::new("session-elsewhere");
        saved("w");
        let dir = world_dir("w");
        let before = std::fs::read(dir.join("world.dat")).unwrap();
        let entries = save::list_world_entries();
        assert_eq!(entries.len(), 1, "a world open elsewhere keeps its card");
        let target = save::lobby::Target::capture(&entries[0]).unwrap();
        let other = ChildHolder::hold_session(&dir);

        for (what, refused) in [
            ("open", open(&dir).map(|_| ())),
            ("delete", target.delete(entries.first())),
            ("rename", target.edit(entries.first(), "Mine".into(), String::new())),
            ("fork", save::fork_world("w", "w").map(|_| ())),
            ("export", crate::native_world_io::export_world_native("w").map(|_| ())),
            ("arena", crate::world_open::plan_arena_folder(crate::scenario::ArenaMode::Reuse, "w").map(|_| ())),
        ] {
            assert_eq!(refused.unwrap_err(), OPEN_ELSEWHERE, "{what}");
        }
        assert_eq!(std::fs::read(dir.join("world.dat")).unwrap(), before);
        assert_eq!(save::list_world_entries().len(), 1, "no fork was made");
        // Another world is nobody's business.
        assert!(open(&world_dir("other")).is_ok());

        // Killed, it lets go: a crash leaves nothing to clear up.
        other.kill();
        let held = open(&dir).unwrap();
        assert!(save::fork_world("w", "w").is_ok(), "this process's own world forks");
        assert!(crate::native_world_io::export_world_native("w").is_ok(), "and exports");
        drop(held);
        target.delete(entries.first()).unwrap();
    }

    #[test]
    fn a_session_is_held_until_its_last_holder_lets_go_and_saves_go_on_under_it() {
        let _g = WorldsRootGuard::new("session-hold");
        let dir = world_dir("w");
        let first = open(&dir).unwrap();
        assert!(!dir.exists(), "taking the lock makes no world");
        let path = lock_path(&dir);
        assert!(!free_to_others(&path));
        let second = open(&dir).unwrap();
        saved("w");
        saved("w");
        drop(first);
        assert!(!free_to_others(&path));
        drop(second);
        assert!(free_to_others(&path));
    }

    /// A filesystem without locks, a worlds folder that can't be written and a lock that can't be
    /// opened each let the player in.
    #[test]
    fn a_folder_that_cannot_be_locked_still_opens() {
        let _g = WorldsRootGuard::new("session-unsupported");
        saved("w");
        world_lock::NO_LOCKING.set(true);
        let unsupported = open(&world_dir("w"));
        world_lock::NO_LOCKING.set(false);
        assert!(unsupported.unwrap().0.is_none());

        saved("blocked");
        std::fs::create_dir(lock_path(&world_dir("blocked"))).unwrap();
        assert!(open(&world_dir("blocked")).unwrap().0.is_none());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            saved("read-only");
            let root = save::worlds_root();
            let mode = std::fs::metadata(&root).unwrap().permissions();
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();
            let session = open(&world_dir("read-only"));
            std::fs::set_permissions(&root, mode).unwrap();
            assert!(session.is_ok());
        }
    }

    /// A Keep's world has one lock, the Keep's.
    #[test]
    fn a_keeps_world_is_held_by_the_keeps_own_lock() {
        let _g = WorldsRootGuard::new("session-keep");
        saved("w");
        let dir = world_dir("w");
        let keep = std::fs::File::create(dir.join(crate::keep_world::LOCK_FILE)).unwrap();
        keep.try_lock().unwrap();
        assert_eq!(open(&dir).err().as_deref(), Some(OPEN_ELSEWHERE));
        keep.unlock().unwrap();
        let held = open(&dir).unwrap();
        assert!(keep.try_lock().is_err(), "a Keep can't start on a world open here");
        drop(held);
        assert!(!save::worlds_root().join(".w.session").exists());
        drop(keep);

        // The other way round: the game is in a world no Keep has run, so there is no lock file of the Keep's to meet.
        saved("new to keeps");
        let dir = world_dir("new to keeps");
        let game = ChildHolder::hold_session(&dir);
        assert_eq!(open_for_keep(&dir).err().as_deref(), Some(OPEN_ELSEWHERE));
        assert!(!dir.join(crate::keep_world::LOCK_FILE).exists(), "and the Keep leaves no lock file behind");
        game.kill();
        assert!(open_for_keep(&dir).is_ok());
    }
}
