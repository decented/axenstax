//! A native world save that returned an error: is the world on disk as it was, or as the save wrote it?
//!
//! The commit of a save is one rename. After it come a directory sync, a first save's chunks and the joiners' records,
//! and each can fail with the new `world.dat` already live. The next save or open finishes them (Spec 02 §8.2.1, §8.4).
//! Most callers only log and try again later, so they take the error as words. A caller that tells somebody what
//! became of the thing they asked to have saved needs to know which it was.

use std::path::Path;

/// Why a save returned an error, by what the disk now holds.
#[derive(Debug)]
pub(crate) enum SaveFailure {
    /// Nothing this save wrote will be opened: the last save is still the world.
    NothingChanged(String),
    /// `world.dat` is this save's own, so the next open has everything in it. Something after the commit failed.
    Committed(String),
}

impl SaveFailure {
    /// `why` a save of the world in `dir` failed, sorted by what is on disk. `ours` says whether bytes are the
    /// `world.dat` it wrote. An undo folder means the next open goes back, whatever `world.dat` says now. A disk
    /// that cannot be read shows no commit.
    pub(crate) fn sorted(dir: &Path, ours: impl FnOnce(&[u8]) -> bool, why: String) -> Self {
        let held = matches!(crate::save_transaction::pending(dir), Ok(false))
            && std::fs::read(dir.join("world.dat")).is_ok_and(|bytes| ours(&bytes));
        if held { SaveFailure::Committed(why) } else { SaveFailure::NothingChanged(why) }
    }

    /// Is what was just saved on disk? `Err` only when nothing changed. A failure after the commit is logged, and the
    /// next save or open finishes it.
    pub(crate) fn landed<T>(saved: Result<T, SaveFailure>) -> Result<(), String> {
        match saved {
            Ok(_) => Ok(()),
            Err(SaveFailure::Committed(why)) => {
                log::error!("The world is saved, but what follows a save failed and is tried again at the next one: {why}");
                Ok(())
            }
            Err(SaveFailure::NothingChanged(why)) => Err(why),
        }
    }
}

/// A step before the commit failed.
impl From<String> for SaveFailure {
    fn from(why: String) -> Self {
        SaveFailure::NothingChanged(why)
    }
}

impl From<SaveFailure> for String {
    fn from(failure: SaveFailure) -> Self {
        match failure {
            SaveFailure::NothingChanged(why) | SaveFailure::Committed(why) => why,
        }
    }
}
