//! CP15 (CP14 review HIGH-1): the ONE place that re-syncs an existing file
//! or a directory by path. Every handover record, import and save-fence path
//! goes through these, never `File::open(..)` + `sync_all` of its own
//! (`tests::no_file_open_sync_outside_this_module` pins that). CP16 (CP15
//! review HIGH-1): no `sync_all`/`sync_data` call exists anywhere in the
//! engine's source but here (`tests::no_sync_call_outside_this_module`), so
//! a read-only handle opened in one file can't be flushed in another; a
//! handle opened for writing is synced through `sync_written`.
//!
//! Windows: `FlushFileBuffers` refuses a handle without write access, so a
//! read-only `File::open` + `sync_all` of a file always fails there (every
//! re-persist of an identical record failed, so nothing was ever published).
//! The file is opened with write access there (no create, no truncate), and
//! read-only elsewhere. A directory can't be opened for a flush on Windows:
//! its sync is skipped there; the rename before it is NTFS-journaled, as
//! the world saves rely on.
use std::path::Path;

/// fsync the existing file at `path` (never creates or truncates it).
pub fn sync_file(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    tests::record_sync();
    #[cfg(windows)]
    let f = std::fs::OpenOptions::new().write(true).open(path)?;
    #[cfg(not(windows))]
    let f = std::fs::File::open(path)?;
    f.sync_all()
}

/// CP17 (CP16 review MEDIUM-1): a file handle opened WITH write access.
/// Only this module makes one (`open_written` forces `write(true)` onto
/// the caller's options), so `sync_written` can't be handed a read-only
/// handle: `sync_written(&File::open(p)?)` doesn't compile. It reads,
/// writes and seeks as the `File` it wraps. CP19 (CP17 review LOW-2): no
/// `DerefMut`, so the inner handle can't be swapped for a read-only one
/// (`*w = File::open(p)?`); `&File` (metadata, `set_len`) is all `Deref`
/// gives. Windows: a caller's `access_mode` could still narrow the access
/// `open_written` asks for; no caller sets one.
pub struct Written {
    file: std::fs::File,
    /// What the tests' step log ([`tests::log_steps`]) names it by.
    #[cfg(test)]
    path: std::path::PathBuf,
}
impl std::ops::Deref for Written {
    type Target = std::fs::File;
    fn deref(&self) -> &std::fs::File {
        &self.file
    }
}
impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        #[cfg(test)]
        tests::maybe_enospc("write")?;
        self.file.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}
impl std::io::Read for Written {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}
impl std::io::Seek for Written {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

/// Open `path` with `options` AND write access (forced here, whatever the
/// caller set). CP19 (CP17 review LOW-1): a caller must NOT set `append`:
/// std's Windows mapping drops the write access whenever `append` is set
/// (FILE_APPEND_DATA without FILE_WRITE_DATA), so the handle would be the
/// append-only one `FlushFileBuffers` documents against. The ledger opens
/// read + write with no `append` and seeks to the end before each write.
pub fn open_written(options: &mut std::fs::OpenOptions, path: &Path) -> std::io::Result<Written> {
    #[cfg(test)]
    tests::maybe_enospc("create")?;
    let file = options.write(true).open(path)?;
    Ok(Written {
        file,
        #[cfg(test)]
        path: path.to_path_buf(),
    })
}

/// CP16 (CP15 review HIGH-1): fsync a handle this code itself opened with
/// write access (`open_written`). Every other sync goes through
/// `sync_file` by path, so no read-only handle is ever flushed.
pub fn sync_written(f: &Written) -> std::io::Result<()> {
    #[cfg(test)]
    tests::record_sync();
    f.file.sync_all()?;
    #[cfg(test)]
    tests::step("sync", &f.path);
    Ok(())
}

/// Make every file in `files` durable, as one `sync_written` of each would, and
/// return only when all of them are. On failure, the index of a file that failed.
///
/// A save used to wait for one whole journal commit per file (about 6.5 ms each
/// on the reference laptop's ext4), which froze a frame for a quarter of a
/// second. Here every file's data is handed to the disk first, and the syncs
/// run side by side so the filesystem can settle them in shared commits. The
/// hint is only a head start: the result is each file's own `sync_all`.
///
/// The threads only wait. After the shared commit each sync still flushes the
/// drive, and the kernel merges the flushes that wait together. On the same
/// laptop 64 small files took 24 ms with 8 threads and 10 ms with 64.
#[cfg(not(target_arch = "wasm32"))]
pub fn sync_batch(files: &[&Written]) -> Result<(), (usize, std::io::Error)> {
    use std::sync::{Mutex, atomic::{AtomicUsize, Ordering}};
    const WORKERS: usize = 64;
    #[cfg(target_os = "linux")]
    if files.len() > 1 {
        use std::os::fd::AsRawFd;
        for f in files {
            // SAFETY: the handle is open for the whole call, and the range (the
            // whole file) and flag are plain integers. A refusal is ignored,
            // because `sync_all` below is what makes the file durable.
            unsafe { libc::sync_file_range(f.file.as_raw_fd(), 0, 0, libc::SYNC_FILE_RANGE_WRITE) };
        }
    }
    #[cfg(test)]
    {
        // One wait for the caller, however many files share it.
        tests::record_sync();
        for i in 0..files.len() {
            tests::before_batched_sync().map_err(|e| (i, e))?;
            tests::maybe_enospc("sync").map_err(|e| (i, e))?;
        }
    }
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<(usize, std::io::Error)>> = Mutex::new(None);
    let work = || {
        while let Some((i, f)) = {
            let i = next.fetch_add(1, Ordering::Relaxed);
            files.get(i).map(|f| (i, f))
        } {
            if let Err(e) = f.file.sync_all() {
                failed.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert((i, e));
            }
        }
    };
    run_sync_workers(WORKERS.min(files.len()), work);
    failed.into_inner().unwrap_or_else(|p| p.into_inner()).map_or(Ok(()), Err)?;
    #[cfg(test)]
    files.iter().for_each(|f| tests::step("sync", &f.path));
    Ok(())
}

/// Keep each native handle until join. Dropping it immediately after
/// spawning detached a fast worker while the rest of the batch started.
/// The caller still drains the queue if the OS refuses another thread.
#[cfg(not(target_arch = "wasm32"))]
fn run_sync_workers(count: usize, work: impl Fn() + Sync) {
    std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(count.saturating_sub(1));
        for _ in 1..count {
            let builder = std::thread::Builder::new().name("save-sync".into());
            let Ok(worker) = builder.spawn_scoped(scope, &work) else { break };
            workers.push(worker);
        }
        // Finish every join even if a worker panics. Propagate a panic only
        // after the other handles have been reclaimed.
        let mut failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&work)).err();
        for worker in workers {
            if let Err(payload) = worker.join() {
                failure.get_or_insert(payload);
            }
        }
        if let Some(payload) = failure {
            std::panic::resume_unwind(payload);
        }
    });
}

/// CP17 (CP16 review LOW-6): fsync the existing REGULAR file at `path`,
/// and only if the file opened is the one checked: never through a symlink
/// (`O_NOFOLLOW` on Unix), and on Unix the opened handle's device and inode
/// must be the checked path's. Write access on Windows, as `sync_file`.
/// CP19 (CP17 review LOW-9): on Unix the open is also `O_NONBLOCK` (a FIFO
/// swapped in between the check and the open can't hang the caller; the
/// flag is harmless on a regular file) and the handle is refused by fstat
/// unless it is a regular file. Only the last path component is protected
/// from a symlink. Windows: no identity check (std has no stable file-index
/// API), so a link planted between the check and the open is followed; the
/// check-then-open race is closed on Unix only.
pub fn sync_regular(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    tests::record_sync();
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not the regular file checked");
    let before = std::fs::symlink_metadata(path)?;
    if !before.is_file() {
        return Err(bad());
    }
    #[cfg(test)]
    tests::between_check_and_open(path);
    let mut options = std::fs::OpenOptions::new();
    #[cfg(windows)]
    options.write(true);
    #[cfg(not(windows))]
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = options.open(path)?;
    let after = f.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return Err(bad());
        }
    }
    if !after.is_file() {
        return Err(bad());
    }
    f.sync_all()
}

/// fsync the directory at `path`, making the renames done in it durable
/// (a no-op on Windows, see the module comment).
pub fn sync_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    {
        tests::record_sync();
        tests::before_directory_sync(path)?;
        tests::maybe_enospc("directory sync")?;
    }
    #[cfg(windows)]
    let _ = path;
    #[cfg(not(windows))]
    std::fs::File::open(path)?.sync_all()?;
    #[cfg(test)]
    tests::step("sync", path);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn save_sync_joins_fast_workers_before_propagating_a_panic() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let finished = AtomicUsize::new(0);
        let caller = std::thread::current().id();
        for panic_on_caller in [false, true] {
            finished.store(0, Ordering::Relaxed);
            let result = std::panic::catch_unwind(|| super::run_sync_workers(4, || {
                finished.fetch_add(1, Ordering::Relaxed);
                if (std::thread::current().id() == caller) == panic_on_caller {
                    panic!("injected save worker failure");
                }
            }));
            assert!(result.is_err());
            assert_eq!(finished.load(Ordering::Relaxed), 4);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn save_sync_repeated_batches_keep_the_failing_file_index() {
        use std::io::Write;
        let _guard = crate::save::WorldsRootGuard::new("sync-workers");
        let dir = crate::save::world_dir("batch");
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<_> = (0..70u8).map(|index| {
            let mut file = super::open_written(
                std::fs::OpenOptions::new().create_new(true), &dir.join(index.to_string()),
            ).unwrap();
            file.write_all(&[index]).unwrap();
            file
        }).collect();
        let batch: Vec<_> = files.iter().collect();
        for len in [0, 1, 2, 70, 70, 70] {
            super::sync_batch(&batch[..len]).unwrap();
        }
        assert!(fail_batched_sync(Some(67)));
        assert_eq!(super::sync_batch(&batch).unwrap_err().0, 66);
        assert!(fail_batched_sync(None));
        super::sync_batch(&batch).unwrap();
    }

    struct DirectoryFailure {
        path: std::path::PathBuf,
        remaining: usize,
        failed: usize,
    }
    thread_local! {
        static DIRECTORY_FAILURE: std::cell::RefCell<Option<DirectoryFailure>> = const { std::cell::RefCell::new(None) };
    }
    /// Scoped to this thread; cannot migrate into a worker or another test.
    pub(crate) struct DirectoryFault {
        previous: Option<DirectoryFailure>,
        path: std::path::PathBuf,
        _thread: std::marker::PhantomData<std::rc::Rc<()>>,
    }
    impl DirectoryFault {
        pub(crate) fn failures(&self) -> usize {
            DIRECTORY_FAILURE.with(|active| {
                active
                    .borrow()
                    .as_ref()
                    .filter(|fault| fault.path == self.path)
                    .map_or(0, |fault| fault.failed)
            })
        }
    }
    impl Drop for DirectoryFault {
        fn drop(&mut self) {
            DIRECTORY_FAILURE.with(|active| *active.borrow_mut() = self.previous.take());
        }
    }
    /// Fail the nth matching directory sync and every subsequent matching call
    /// until Drop. Paths used by other tests and earlier fixture work are inert.
    pub(crate) fn fail_directory_on_match(path: &std::path::Path, nth: usize) -> DirectoryFault {
        assert!(nth > 0);
        let previous = DIRECTORY_FAILURE.with(|active| {
            active.replace(Some(DirectoryFailure {
                path: path.to_path_buf(),
                remaining: nth,
                failed: 0,
            }))
        });
        DirectoryFault {
            previous,
            path: path.to_path_buf(),
            _thread: std::marker::PhantomData,
        }
    }
    pub(super) fn before_directory_sync(path: &std::path::Path) -> std::io::Result<()> {
        DIRECTORY_FAILURE.with(|active| {
            let mut active = active.borrow_mut();
            let Some(fault) = active.as_mut().filter(|fault| fault.path == path) else {
                return Ok(());
            };
            if fault.remaining > 1 {
                fault.remaining -= 1;
                return Ok(());
            }
            fault.remaining = 0;
            fault.failed = fault.failed.saturating_add(1);
            Err(std::io::Error::other(
                "injected persistent directory sync failure",
            ))
        })
    }

    struct Enospc {
        at: usize,
        seen: usize,
        fired: Option<&'static str>,
    }
    thread_local! {
        static ENOSPC: std::cell::RefCell<Option<Enospc>> = const { std::cell::RefCell::new(None) };
    }
    /// Make the nth write boundary this thread reaches (a file create, a write, a sync, a rename:
    /// everything that [`maybe_enospc`] is called at) fail once with "No space left on device".
    /// `None` disarms it. Returns the boundary that fired, if one did since it was armed.
    pub(crate) fn inject_enospc(nth: Option<usize>) -> Option<&'static str> {
        assert_ne!(nth, Some(0));
        let old = ENOSPC.replace(nth.map(|at| Enospc { at, seen: 0, fired: None }));
        old.and_then(|e| e.fired)
    }
    /// A write boundary: fails with the operating system's own full-disk error when it is the armed one.
    pub(crate) fn maybe_enospc(boundary: &'static str) -> std::io::Result<()> {
        ENOSPC.with_borrow_mut(|armed| {
            let Some(e) = armed.as_mut() else { return Ok(()) };
            e.seen += 1;
            if e.seen != e.at {
                return Ok(());
            }
            e.fired = Some(boundary);
            #[cfg(unix)]
            let raw = libc::ENOSPC;
            #[cfg(not(unix))]
            let raw = 112;
            Err(std::io::Error::from_raw_os_error(raw))
        })
    }

    thread_local! {
        static SYNC_COUNT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }
    pub(super) fn record_sync() {
        SYNC_COUNT.with(|n| {
            if let Some(count) = n.get() { n.set(Some(count + 1)); }
        });
    }
    thread_local! {
        static BATCH_FAILURE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }
    /// Fail the nth file this thread syncs through a batch (a lone file is a
    /// batch of one), once. Returns whether the previous fault was reached.
    pub(crate) fn fail_batched_sync(nth: Option<usize>) -> bool {
        assert_ne!(nth, Some(0));
        BATCH_FAILURE.replace(nth).is_none()
    }
    pub(super) fn before_batched_sync() -> std::io::Result<()> {
        match BATCH_FAILURE.get() {
            Some(1) => {
                BATCH_FAILURE.set(None);
                Err(std::io::Error::other("injected file sync failure"))
            }
            Some(n) => {
                BATCH_FAILURE.set(Some(n - 1));
                Ok(())
            }
            None => Ok(()),
        }
    }

    thread_local! {
        static STEPS: std::cell::RefCell<Option<Vec<(&'static str, std::path::PathBuf)>>> = const { std::cell::RefCell::new(None) };
    }
    /// Note one completed step for [`log_steps`]: "sync" here, "rename" and "drop" in `save`.
    pub(crate) fn step(what: &'static str, path: &std::path::Path) {
        STEPS.with_borrow_mut(|steps| {
            if let Some(steps) = steps { steps.push((what, path.to_path_buf())); }
        });
    }
    /// Everything this thread made durable, renamed into place or dropped while `action` ran,
    /// in order. Killing a process cannot show a missing sync, because the kernel still holds
    /// the bytes. This can: each step must come after the syncs it depends on.
    pub(crate) fn log_steps<R>(action: impl FnOnce() -> R) -> (R, Vec<(&'static str, std::path::PathBuf)>) {
        struct Restore(Option<Vec<(&'static str, std::path::PathBuf)>>);
        impl Drop for Restore {
            fn drop(&mut self) { STEPS.set(self.0.take()); }
        }
        let restore = Restore(STEPS.replace(Some(Vec::new())));
        let result = action();
        let steps = STEPS.take().unwrap();
        drop(restore);
        (result, steps)
    }

    /// Count the times this thread waits for a sync (a batch is one wait), restoring the previous counter
    /// on both return and unwind. Fixture setup and other tests are excluded.
    pub(crate) fn count_syncs<R>(action: impl FnOnce() -> R) -> (R, usize) {
        struct Restore(Option<usize>);
        impl Drop for Restore {
            fn drop(&mut self) { SYNC_COUNT.with(|n| n.set(self.0)); }
        }
        let restore = Restore(SYNC_COUNT.with(|n| n.replace(Some(0))));
        let result = action();
        let count = SYNC_COUNT.with(|n| n.get().unwrap());
        drop(restore);
        (result, count)
    }
    thread_local! {
        static SWAP: std::cell::Cell<Option<fn(&std::path::Path)>> = const { std::cell::Cell::new(None) };
    }
    /// Test hook: runs between `sync_regular`'s check and its open.
    pub(super) fn between_check_and_open(path: &std::path::Path) {
        if let Some(f) = SWAP.with(|s| s.take()) {
            f(path);
        }
    }

    /// CP19 (CP17 review LOW-9): a file swapped between the check and the
    /// open is refused: another regular file (a different inode) by the
    /// identity compare, a FIFO promptly (never a hang) by `O_NONBLOCK` and
    /// the fstat.
    #[cfg(unix)]
    #[test]
    fn sync_regular_refuses_a_file_swapped_after_the_check() {
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let d = std::env::temp_dir().join(format!("axenstax-fsync-swap-{}", hex::encode(r)));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("member");
        std::fs::write(&p, b"x").unwrap();
        SWAP.with(|s| s.set(Some(|p| {
            let side = p.with_extension("new");
            std::fs::write(&side, b"y").unwrap();
            std::fs::rename(&side, p).unwrap();
        })));
        assert!(super::sync_regular(&p).is_err(), "a regular file swapped in after the check was synced");
        let (tx, rx) = std::sync::mpsc::channel();
        let q = d.join("member");
        std::thread::spawn(move || {
            SWAP.with(|s| s.set(Some(|p| {
                std::fs::remove_file(p).unwrap();
                let c = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
                assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
            })));
            let _ = tx.send(super::sync_regular(&q).is_err());
        });
        let refused = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("a FIFO swapped in after the check hung the sync");
        assert!(refused, "a FIFO swapped in after the check was synced");
        std::fs::remove_dir_all(d).unwrap();
    }
    /// No `File::open(..)` followed (within the statement's next lines) by
    /// `sync_all`/`sync_data` anywhere in the engine's source but here.
    #[test]
    fn no_file_open_sync_outside_this_module() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![root.clone()];
        let mut offenders = Vec::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p == root.join("fsync.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                for (i, l) in lines.iter().enumerate() {
                    if !l.contains("File::open(") {
                        continue;
                    }
                    let window = lines[i..(i + 6).min(lines.len())].join("\n");
                    if window.contains("sync_all") || window.contains("sync_data") {
                        offenders.push(format!("{}:{}", p.display(), i + 1));
                    }
                }
            }
        }
        assert!(offenders.is_empty(), "File::open + sync outside crate::fsync (read-only handles can't be flushed on Windows): {offenders:?}");
    }

    /// CP16 (CP15 review HIGH-1): the guard above can be dodged by opening a
    /// file in one place and syncing it in another (the import's receipt did
    /// exactly that). So: no `sync_all(`/`sync_data(` call anywhere in the
    /// engine's source outside this module.
    #[test]
    fn no_sync_call_outside_this_module() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        // CP17 (CP16 review MEDIUM-1): exempt by full path, not basename.
        let this = root.join("fsync.rs");
        let mut stack = vec![root];
        let mut offenders = Vec::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p == this {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                offenders.extend(sync_identifiers(&text).into_iter().map(|i| format!("{}:{}", p.display(), i + 1)));
            }
        }
        assert!(offenders.is_empty(), "a file sync outside crate::fsync (use sync_file by path, or sync_written for a handle opened for writing): {offenders:?}");
    }

    /// CP17 (CP16 review MEDIUM-1): the lines naming `sync_all`/`sync_data`
    /// as an identifier, however spaced or referenced (`.sync_all (`, a
    /// split line, `File::sync_all` with no call), not inside a longer
    /// identifier.
    fn sync_identifiers(text: &str) -> Vec<usize> {
        let words = [concat!("sync_", "all"), concat!("sync_", "data")];
        let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let mut out = Vec::new();
        for (i, l) in text.lines().enumerate() {
            let hit = words.iter().any(|w| {
                l.match_indices(w).any(|(at, _)| {
                    !l[..at].chars().next_back().is_some_and(ident) && !l[at + w.len()..].chars().next().is_some_and(ident)
                })
            });
            if hit {
                out.push(i);
            }
        }
        out
    }

    /// CP17: the scan catches the dodges the CP16 review listed, and not
    /// a longer identifier.
    #[test]
    fn sync_scan_catches_spaced_and_referenced_syncs() {
        let all = concat!("sync_", "all");
        for dodge in [format!("f.{all} ()"), format!("f.{all}\n    ()"), format!(".map(std::fs::File::{all})")] {
            assert_eq!(sync_identifiers(&dodge), vec![0], "{dodge}");
        }
        assert!(sync_identifiers(&format!("fn my_{all}_helper() {{}}")).is_empty());
    }

    /// CP17 (CP16 review LOW-6): `sync_regular` syncs the regular file
    /// checked, never a symlink's target.
    #[cfg(unix)]
    #[test]
    fn sync_regular_refuses_a_symlink() {
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let d = std::env::temp_dir().join(format!("axenstax-fsync-{}", hex::encode(r)));
        std::fs::create_dir_all(&d).unwrap();
        let real = d.join("member");
        std::fs::write(&real, b"x").unwrap();
        assert!(super::sync_regular(&real).is_ok());
        let link = d.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(super::sync_regular(&link).is_err(), "a symlink's target was synced");
        std::fs::remove_dir_all(d).unwrap();
    }
}
