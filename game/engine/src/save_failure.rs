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
    /// The cause behind `why`, the writer's own words. An I/O error's text ends with the operating system's own
    /// code, `(os error N)`, which is the same in every language: the last such code in the reason decides. The
    /// journal's `save transaction` prefix and the joiner stage's fixed sentences count only at the very start of
    /// the reason. Nothing else is read, and no path is.
    pub(crate) fn of(why: &str) -> Self {
        if let Some(code) = last_os_error(why) {
            match Self::of_code(code) {
                Cause::Other => {}
                cause => return cause,
            }
        }
        const JOINER: &[&str] = &[
            "The joiner records ",
            "The joiner recovery data ",
            "A joiner record belongs ",
            "Too many joiner records",
            "Too many joiner recovery records",
            "Missing transferred player record",
            "Unbound transferred player record",
        ];
        if JOINER.iter().any(|lead| why.starts_with(lead)) {
            Cause::Joiner
        } else if why.starts_with("save transaction ") || why.contains(". Recovery pending: ") || why.ends_with("an earlier save needs recovery") {
            Cause::Journal
        } else {
            Cause::Other
        }
    }

    /// What an operating system error code means for a save.
    fn of_code(code: i32) -> Self {
        #[cfg(unix)]
        {
            match code {
                c if c == libc::ENOSPC || c == libc::EDQUOT => Cause::DiskFull,
                c if c == libc::EACCES || c == libc::EPERM || c == libc::EROFS => Cause::Permission,
                _ => Cause::Other,
            }
        }
        #[cfg(windows)]
        {
            match code {
                // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL; ERROR_ACCESS_DENIED, ERROR_WRITE_PROTECT.
                112 | 39 => Cause::DiskFull,
                5 | 19 => Cause::Permission,
                _ => Cause::Other,
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = code;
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
                "A visitor's record couldn't be saved. The world is still open and your last save is safe. Try saving again."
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

    #[cfg(unix)]
    #[test]
    fn a_full_disk_is_named_with_what_to_try() {
        for code in [libc::ENOSPC, libc::EDQUOT] {
            let why = &format!("write /w/world.dat.tmp: {}", std::io::Error::from_raw_os_error(code));
            assert_eq!(Cause::of(why), Cause::DiskFull, "{why}");
            let toast = told(why);
            assert!(toast.contains("disk is full"), "{toast}");
            assert!(toast.contains("Free some disk space"), "{toast}");
            says_it_all(&toast);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_refused_folder_is_named_with_what_to_try() {
        for code in [libc::EACCES, libc::EROFS] {
            let why = &format!("save transaction /w: {}", std::io::Error::from_raw_os_error(code));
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
            assert!(toast.contains("Try saving again."), "{toast}");
            says_it_all(&toast);
        }
    }

    #[test]
    fn anything_else_keeps_its_own_reason() {
        let why = "refusing to write: existing world_meta.json is damaged";
        assert_eq!(Cause::of(why), Cause::Other);
        assert_eq!(told(why), "Couldn't save: refusing to write: existing world_meta.json is damaged. The world is still open and your last save is safe. Try saving again.");
    }

    #[test]
    fn the_cause_is_the_last_os_code_and_never_a_path_or_words() {
        let say = |code: i32, folder: &str| format!("write /w/{folder}/a.tmp: {}", std::io::Error::from_raw_os_error(code));
        for folder in ["chunks", "The joiner records x", "save transaction undo", "No space left on device"] {
            #[cfg(unix)]
            {
                assert_eq!(Cause::of(&say(libc::ENOSPC, folder)), Cause::DiskFull, "{folder}");
                assert_eq!(Cause::of(&say(libc::EDQUOT, folder)), Cause::DiskFull, "{folder}");
                assert_eq!(Cause::of(&say(libc::EACCES, folder)), Cause::Permission, "{folder}");
                assert_eq!(Cause::of(&say(libc::EROFS, folder)), Cause::Permission, "{folder}");
                assert_eq!(Cause::of(&say(libc::EBUSY, folder)), Cause::Other, "{folder}");
            }
            #[cfg(windows)]
            {
                assert_eq!(Cause::of(&say(112, folder)), Cause::DiskFull, "{folder}");
                assert_eq!(Cause::of(&say(5, folder)), Cause::Permission, "{folder}");
                assert_eq!(Cause::of(&say(32, folder)), Cause::Other, "{folder}");
            }
        }
        // A code earlier in the text, or only words, tell nothing.
        assert_eq!(Cause::of("No space left on device"), Cause::Other);
        assert_eq!(Cause::of("write /w/(os error 28)/a.tmp: busy"), Cause::Other);
        // Words in another language still tell: the code does.
        #[cfg(unix)]
        assert_eq!(Cause::of(&format!("write a: Aucun espace disponible (os error {})", libc::ENOSPC)), Cause::DiskFull);
    }

    #[test]
    fn the_size_refusal_keeps_its_own_wording() {
        let why = crate::save_format::with_world_dat_cap(1, || crate::save_format::check_world_dat_size(&[0; 2]).unwrap_err());
        assert_eq!(Cause::of(&why), Cause::Other);
        assert!(told(&why).starts_with("This world is too big to save."));
    }
}

/// The last `(os error N)` in `why`: how `std` ends the text of an error that has an operating system code.
#[cfg(not(target_arch = "wasm32"))]
fn last_os_error(why: &str) -> Option<i32> {
    const OPEN: &str = "(os error ";
    let from = why.rfind(OPEN)? + OPEN.len();
    let digits = &why[from..];
    let end = digits.find(')')?;
    // `std` puts the code last, or just before a sentence of ours: a code inside a path is followed by more path.
    matches!(digits[end + 1..].chars().next(), None | Some('.')).then_some(())?;
    digits[..end].parse().ok()
}
