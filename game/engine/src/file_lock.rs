//! S11b G1 (hazard H1, S11-09) — the one way this crate takes an exclusive advisory lock on a lock file that
//! other processes take too (`save::lock_beside` for the Plan stores, `server_policy::lock` for the identity
//! directory's policy files).
//!
//! The lock file is opened for reading and writing, created if missing and never truncated: `File::lock` on
//! Windows (`LockFileEx`) needs a handle with read or write access, and an append-only handle has neither, so
//! an `append(true)` open fails to lock there. The lock is held until the returned file is dropped.
//! (`keep_world` and the handover locks open theirs correctly and map their own errors; they can move here
//! later.)

use std::fs;
use std::io;
use std::path::Path;

/// Wait for, and take, an exclusive lock on `lock_file` (created with `mode` on Unix). With
/// `read_only_fallback`, a lock file another user's process made under a mode this one cannot write is opened
/// read-only instead (Unix `flock` locks it all the same).
pub(crate) fn lock_exclusive(lock_file: &Path, mode: u32, read_only_fallback: bool) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let file = match options.open(lock_file) {
        Ok(file) => file,
        Err(e) if read_only_fallback && e.kind() == io::ErrorKind::PermissionDenied => fs::File::open(lock_file)?,
        Err(e) => return Err(e),
    };
    file.lock()?;
    Ok(file)
}

/// [`lock_exclusive`] without waiting: `Ok(None)` when another holder has the lock now. On Unix the lock file
/// is opened without waiting either (`O_NONBLOCK`), so a special file there cannot hold the caller up.
pub(crate) fn try_lock_exclusive(lock_file: &Path, mode: u32) -> io::Result<Option<fs::File>> {
    let mut options = fs::OpenOptions::new();
    options.create(true).read(true).write(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(mode).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let file = options.open(lock_file)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Seek as _, Write as _};

    /// The lock file is readable and writable through the held handle (an append-only one cannot be read),
    /// keeps what it held, and is let go on drop.
    #[test]
    fn the_lock_file_is_opened_for_reading_and_writing_and_never_truncated() {
        let dir = std::env::temp_dir().join(format!("axenstax-file-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".x.lock");
        fs::write(&path, b"kept").unwrap();
        {
            let mut held = lock_exclusive(&path, 0o600, false).expect("locked");
            let mut text = String::new();
            held.read_to_string(&mut text).expect("reads");
            assert_eq!(text, "kept");
            held.seek(io::SeekFrom::Start(0)).unwrap();
            held.write_all(b"k").expect("writes");
        }
        assert!(lock_exclusive(&path, 0o600, false).is_ok(), "let go on drop");
        let _ = fs::remove_dir_all(&dir);
    }
}
