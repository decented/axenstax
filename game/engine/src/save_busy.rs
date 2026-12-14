//! World folders that a save thread is writing to (Spec 02 §8.4). A caller that
//! found the world's save lock held used to be refused, because nothing in this
//! process ever saved at the same time. Now it waits for the save to finish.
//!
//! The mark is set before the thread starts and cleared when it is dropped, so
//! a thread that panics or never starts leaves nobody waiting. The save thread
//! never waits for the game, so the two cannot wait for each other.
//!
//! Folders are compared as `save::world_dir` spells them.

// Nothing but the tests saves on another thread yet.
#![cfg_attr(not(test), allow(dead_code))]

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};

static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static FINISHED: Condvar = Condvar::new();

thread_local! {
    /// This thread is the one saving, so it has nothing to wait for.
    static SAVING: Cell<bool> = const { Cell::new(false) };
}

fn folders() -> MutexGuard<'static, Vec<PathBuf>> {
    FOLDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A folder being saved into. Dropping it lets everyone waiting go on.
pub(crate) struct Busy(PathBuf);

/// Mark `dir` before starting the thread that will save into it.
pub(crate) fn mark(dir: &Path) -> Busy {
    folders().push(dir.to_path_buf());
    Busy(dir.to_path_buf())
}

impl Busy {
    /// Do the save on this thread, which does not wait for itself.
    pub(crate) fn run<T>(self, save: impl FnOnce() -> T) -> T {
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                SAVING.set(self.0);
            }
        }
        let _restore = Restore(SAVING.replace(true));
        save()
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let mut list = folders();
        if let Some(i) = list.iter().position(|dir| *dir == self.0) {
            list.swap_remove(i);
        }
        FINISHED.notify_all();
    }
}

/// Wait for a save thread to finish with `dir`.
pub(crate) fn wait(dir: &Path) {
    if SAVING.get() {
        return;
    }
    let mut list = folders();
    while list.iter().any(|busy| busy == dir) {
        #[cfg(test)]
        tests::note_waiting(dir);
        list = FINISHED.wait(list).unwrap_or_else(|e| e.into_inner());
    }
}

#[cfg(test)]
#[path = "save_busy_tests.rs"]
pub(crate) mod tests;
