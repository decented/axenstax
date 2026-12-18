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

/// Why a native save failed, by cause, read from the reason the writer gave (Spec 02 §8.4). A size refusal is
/// told apart before this ([`crate::save_headroom::size_refusal`]) and keeps its own wording.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// The disk has no room (ENOSPC, a quota, or the free-space check before the save).
    DiskFull,
    /// The operating system refused the game access to the world's folder.
    Permission,
    /// A visitor's record was refused or could not be kept with the save.
    Joiner,
    /// The save journal, its backup or a deletion failed.
    Journal,
    /// Anything else.
    Other,
}

#[cfg(not(target_arch = "wasm32"))]
impl Cause {
    /// The cause of an I/O error, from its kind and the operating system's own code (never its words, which
    /// are translated and carry paths).
    pub(crate) fn of_io(e: &std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match e.kind() {
            K::StorageFull | K::QuotaExceeded => return Cause::DiskFull,
            K::PermissionDenied | K::ReadOnlyFilesystem => return Cause::Permission,
            _ => {}
        }
        match e.raw_os_error() {
            #[cfg(unix)]
            Some(code) if code == libc::ENOSPC || code == libc::EDQUOT => Cause::DiskFull,
            #[cfg(unix)]
            Some(code) if code == libc::EACCES || code == libc::EPERM || code == libc::EROFS => Cause::Permission,
            // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL; ERROR_ACCESS_DENIED, ERROR_WRITE_PROTECT.
            #[cfg(windows)]
            Some(112 | 39) => Cause::DiskFull,
            #[cfg(windows)]
            Some(5 | 19) => Cause::Permission,
            _ => Cause::Other,
        }
    }

    /// The tag [`Io`] leaves in a reason, so the cause survives the plain `String` the writers return.
    fn tag(self) -> &'static str {
        match self {
            Cause::DiskFull => " [cause: disk full]",
            Cause::Permission => " [cause: permission]",
            _ => "",
        }
    }

    /// The tag for a refusal that is not an I/O error but means a full disk (the free-space check).
    pub(crate) const DISK_FULL_TAG: &'static str = " [cause: disk full]";

    /// The cause behind `why`, the writer's own words. A tag left at the source by [`Io`] decides first; the
    /// journal's own prefix and the joiner stage's fixed sentences come next. Only when a reason reached here
    /// with no tag (an error with no `io::Error` behind it) are the operating system's English phrases read.
    /// Paths are never read.
    pub(crate) fn of(why: &str) -> Self {
        if why.contains("[cause: disk full]") {
            return Cause::DiskFull;
        }
        if why.contains("[cause: permission]") {
            return Cause::Permission;
        }
        let lower = why.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
        if has(&["no space left on device", "disk quota exceeded"]) {
            Cause::DiskFull
        } else if has(&["permission denied", "read-only file system"]) {
            Cause::Permission
        } else if has(&["joiner records ", "joiner recovery", "joiner record belongs", "transferred player record", "too many joiner records"]) {
            Cause::Joiner
        } else if why.starts_with("save transaction ") || why.contains("Recovery pending: ") || why.contains("an earlier save needs recovery") {
            Cause::Journal
        } else {
            Cause::Other
        }
    }

    /// One plain sentence for the cause, then that the world is still open, that the last save is safe, and one
    /// thing to try. `None` for [`Cause::Other`], which shows the writer's own reason instead.
    pub(crate) fn plain(self) -> Option<&'static str> {
        Some(match self {
            Cause::DiskFull => {
                "The disk is full, so this world couldn't be saved. Your world is still open and your last save is safe. Free some disk space, then save again."
            }
            Cause::Permission => {
                "The game isn't allowed to write to this world's folder, so it couldn't be saved. Your world is still open and your last save is safe. Check that the folder isn't read-only, then save again."
            }
            Cause::Joiner => {
                "A visitor's record couldn't be saved with the world. Your world is still open and your last save is safe. Save again; if it fails again, leave and open the world again to put the record right."
            }
            Cause::Journal => {
                "The game couldn't finish its safety copy while saving. Your world is still open and your last save is safe. Close anything else using the world's folder, then save again."
            }
            Cause::Other => return None,
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn told(why: &str) -> String {
        crate::world_exit::save_failed_toast(why)
    }

    fn says_it_all(toast: &str) {
        assert!(toast.contains("still open"), "{toast}");
        assert!(toast.contains("last save is safe"), "{toast}");
        assert!(!toast.contains("os error"), "{toast}");
    }

    #[test]
    fn a_full_disk_is_named_with_what_to_try() {
        for why in [
            "write /w/world.dat.tmp: No space left on device (os error 28)",
            "create /w/chunks/x.tmp: Disk quota exceeded (os error 122)",
        ] {
            assert_eq!(Cause::of(why), Cause::DiskFull, "{why}");
            let toast = told(why);
            assert!(toast.contains("disk is full"), "{toast}");
            assert!(toast.contains("Free some disk space"), "{toast}");
            says_it_all(&toast);
        }
    }

    #[test]
    fn a_refused_folder_is_named_with_what_to_try() {
        for why in ["create /w/a.tmp: Permission denied (os error 13)", "save transaction /w: Read-only file system (os error 30)"] {
            assert_eq!(Cause::of(why), Cause::Permission, "{why}");
            let toast = told(why);
            assert!(toast.contains("isn't allowed to write"), "{toast}");
            assert!(toast.contains("read-only"), "{toast}");
            says_it_all(&toast);
        }
    }

    #[test]
    fn a_journal_or_deletion_failure_is_named_with_what_to_try() {
        for why in [
            "save transaction /w/.undo: incomplete backup",
            "save transaction /w/chunks/c.bin: Device or resource busy (os error 16)",
            "interrupted. Recovery pending: x",
        ] {
            assert_eq!(Cause::of(why), Cause::Journal, "{why}");
            let toast = told(why);
            assert!(toast.contains("safety copy"), "{toast}");
            assert!(toast.contains("then save again"), "{toast}");
            says_it_all(&toast);
        }
    }

    #[test]
    fn a_refused_joiner_record_is_named_with_what_to_try() {
        for why in ["The joiner records do not match the manual save.", "Too many joiner records for a recoverable autosave."] {
            assert_eq!(Cause::of(why), Cause::Joiner, "{why}");
            let toast = told(why);
            assert!(toast.contains("visitor's record"), "{toast}");
            assert!(toast.contains("open the world again"), "{toast}");
            says_it_all(&toast);
        }
    }

    #[test]
    fn anything_else_keeps_its_own_reason() {
        let why = "refusing to write: existing world_meta.json is damaged";
        assert_eq!(Cause::of(why), Cause::Other);
        assert_eq!(told(why), "Couldn't save: refusing to write: existing world_meta.json is damaged. The world is still open and your last save is safe.");
    }

    #[test]
    fn the_cause_is_read_from_the_io_error_and_never_from_a_path() {
        let full = std::io::Error::from_raw_os_error(libc::ENOSPC);
        let denied = std::io::Error::from_raw_os_error(libc::EACCES);
        let other = std::io::Error::other("busy");
        let at = |e: &std::io::Error, folder: &str| format!("write /w/{folder}/a.tmp: {}", Io(e));
        for folder in ["chunks", "joiner records", "save transaction undo"] {
            assert_eq!(Cause::of(&at(&full, folder)), Cause::DiskFull, "{folder}");
            assert_eq!(Cause::of(&at(&denied, folder)), Cause::Permission, "{folder}");
            assert_eq!(Cause::of(&at(&other, folder)), Cause::Other, "{folder}");
        }
        // Words in another language still tell: the code does.
        let why = format!("write /w/a.tmp: Aucun espace disponible sur le périphérique{}", Cause::DiskFull.tag());
        assert_eq!(Cause::of(&why), Cause::DiskFull);
        assert_eq!(Cause::of_io(&std::io::Error::from(std::io::ErrorKind::StorageFull)), Cause::DiskFull);
        assert_eq!(Cause::of_io(&std::io::Error::from_raw_os_error(libc::EROFS)), Cause::Permission);
    }

    #[test]
    fn the_size_refusal_keeps_its_own_wording() {
        let why = crate::save_format::with_world_dat_cap(1, || crate::save_format::check_world_dat_size(&[0; 2]).unwrap_err());
        assert_eq!(Cause::of(&why), Cause::Other);
        assert!(told(&why).starts_with("This world is too big to save."));
    }
}

/// An I/O error as a reason: the operating system's words, then a tag naming the cause when it is one the player
/// is told about ([`Cause::of_io`]). Every write in a save journals through this, so the cause is read from
/// the error and not from its words.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Io<'a>(pub &'a std::io::Error);

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Display for Io<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", self.0, Cause::of_io(self.0).tag())
    }
}
