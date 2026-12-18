//! Later native saves (Spec 02 §8.4). Keep the previous files until every
//! replacement is durable. A crash with an undo directory always goes back,
//! including if world.dat was renamed or a rollback was itself interrupted.
//! The next open recovers BEFORE choosing between the manual and automatic saves.
//!
//! Existing files are only ever replaced by rename or unlinked. Hard links
//! therefore pin old contents cheaply. Filesystems without them use copies.
//! The manifest contains typed coordinates, never a path supplied by a file.
//!
//! A change that needs a disk wait belongs in a group that already has one. Two
//! orders may not be merged: the undo directory is durable before the first
//! live change, and every live change is durable before it is released.

use crate::{fsync, joiner_stage, save, save_busy, save_failure, save_fence};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Timing collected only by the native rehearsal on its own thread.
#[cfg(test)]
pub(crate) mod rehearsal_timing {
    use std::{cell::RefCell, time::Instant};

    thread_local! {
        static ACTIVE: RefCell<Option<Vec<serde_json::Value>>> = const { RefCell::new(None) };
    }

    pub(crate) struct Span {
        stage: &'static str,
        start: Option<Instant>,
    }

    pub(crate) fn span(stage: &'static str) -> Span {
        let active = ACTIVE.with(|slot| slot.borrow().is_some());
        Span { stage, start: active.then(Instant::now) }
    }

    impl Drop for Span {
        fn drop(&mut self) {
            if let Some(start) = self.start {
                ACTIVE.with(|slot| {
                    if let Some(log) = slot.borrow_mut().as_mut() {
                        log.push(serde_json::json!({
                            "stage": self.stage,
                            "elapsed_ms": start.elapsed().as_secs_f64() * 1000.0,
                        }));
                    }
                });
            }
        }
    }

    /// Add what another thread timed to this one's log, if it keeps one.
    pub(crate) fn add(stages: Vec<serde_json::Value>) {
        ACTIVE.with(|slot| {
            if let Some(log) = slot.borrow_mut().as_mut() {
                log.extend(stages);
            }
        });
    }

    pub(crate) fn frame<T>(play: impl FnOnce() -> T) -> (T, Vec<serde_json::Value>) {
        ACTIVE.with(|slot| assert!(slot.replace(Some(Vec::new())).is_none()));
        let result = play();
        let timings = ACTIVE.with(|slot| slot.take().unwrap_or_default());
        (result, timings)
    }
}

const PREP: &str = ".save-preparing";
const UNDO: &str = ".save-undo";
const MAGIC: &[u8] = b"AXUNDO\x01";
/// What the preflight allows for the metadata file, which is only encoded once the journal is running.
const META_ALLOWANCE: u64 = 64 * 1024;
const MAX_MANIFEST: u64 = 64 * 1024 * 1024;
/// Sections staged and synced together. Bounds the open files and the space
/// their temporaries need beside the sections they replace. Below the 256 open
/// files some systems allow a process.
pub(crate) const BATCH: usize = 128;
type Key = (i32, i32, i32);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum Target {
    Manual,
    Supersede,
    Autosave,
    Dedicated,
}

impl Target {
    fn dir(self, root: &Path) -> PathBuf {
        if self == Self::Autosave {
            root.join("autosave")
        } else {
            root.to_owned()
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
enum Entry {
    Data,
    Meta,
    OldAutosave,
    JoinerCopies,
    Chunk(Key),
}

impl Entry {
    fn path(&self, root: &Path, target: Target) -> PathBuf {
        match *self {
            Self::Data => target.dir(root).join("world.dat"),
            Self::Meta => root.join("world_meta.json"),
            Self::JoinerCopies => root.join("autosave").join(joiner_stage::COPIES),
            Self::OldAutosave => root.join("autosave/world.dat"),
            Self::Chunk((x, y, z)) => target.dir(root).join("chunks").join(format!("{x}_{y}_{z}.chunk")),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Journal {
    target: Target,
    entries: Vec<(Entry, bool)>,
}

impl Journal {
    // Detect a damaged coordinate or presence flag even when the result
    // would still parse. Unknown journal versions require another reader.
    fn encode(&self) -> Result<Vec<u8>, String> {
        let mut bytes = MAGIC.to_vec();
        bytes.resize(MAGIC.len() + 32, 0);
        serde_json::to_writer(&mut bytes, self).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_MANIFEST {
            return Err("too many files for one recoverable save".into());
        }
        let (header, payload) = bytes.split_at_mut(MAGIC.len() + 32);
        header[MAGIC.len()..].copy_from_slice(&Sha256::digest(payload));
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let (checksum, payload) = bytes
            .strip_prefix(MAGIC)
            .and_then(|b| b.split_at_checked(32))
            .ok_or("unknown or truncated recovery manifest")?;
        if checksum != &Sha256::digest(payload)[..] {
            return Err("damaged recovery manifest".into());
        }
        serde_json::from_slice(payload).map_err(|e| e.to_string())
    }
}

fn headers(target: Target) -> impl Iterator<Item = Entry> {
    [
        Some(Entry::Data),
        (target != Target::Dedicated).then_some(Entry::Meta),
        (target == Target::Supersede).then_some(Entry::OldAutosave),
        (target == Target::Autosave).then_some(Entry::JoinerCopies),
    ]
    .into_iter()
    .flatten()
}

// Check the whole manifest and all sources before touching any live record.
// A malformed or incomplete backup must remain available for repair.
fn validate(root: &Path, journal: &Journal) -> Result<(), String> {
    let pending = root.join(UNDO);
    let mut required = headers(journal.target);
    let mut seen = std::collections::HashSet::new();
    for (i, (entry, existed)) in journal.entries.iter().enumerate() {
        let valid = if let Some(expected) = required.next() {
            expected == *entry
        } else {
            matches!(entry, Entry::Chunk(key) if seen.insert(*key))
        };
        let old = pending.join(i.to_string());
        if !valid || exists(&old, false)? != *existed {
            return Err(err(&pending, "inconsistent backup"));
        }
        exists(&entry.path(root, journal.target), false)?;
        if *existed && matches!(entry, Entry::Data | Entry::OldAutosave) {
            let version = crate::save_format::file_footer_version(&old)?;
            crate::save_format::check_version(version).map_err(|e| e.to_string())?;
        }
    }
    if required.next().is_some() {
        return Err(err(&pending, "incomplete backup"));
    }
    Ok(())
}

fn err(path: &Path, e: impl std::fmt::Display) -> String {
    format!("save transaction {}: {e}", path.display())
}

fn sync(dir: &Path) -> Result<(), String> {
    fsync::sync_dir(dir).map_err(|e| err(dir, save_failure::Io(&e)))
}

fn exists(path: &Path, directory: bool) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if (directory && m.is_dir()) || (!directory && m.is_file()) => Ok(true),
        Ok(_) => Err(err(path, "unexpected file type")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(err(path, save_failure::Io(&e))),
    }
}

/// A backup that had to be copied. Not durable until [`sync_copies`].
struct Copied(PathBuf, fsync::Written);

/// Keep the file at `from` under `to`. A link needs no sync of its own: the file
/// is already durable (every writer of a live file syncs it before the rename that
/// made it live, a first save and a fork included), and the folder's sync covers the new name.
fn pin(from: &Path, to: &Path) -> Result<Option<Copied>, String> {
    if link(from, to).is_ok() {
        return Ok(None);
    }
    // Preserve the timestamp used to choose the recovery copy, even after rollback.
    let copy = || -> io::Result<fsync::Written> {
        let mut src = fs::File::open(from)?;
        let info = src.metadata()?;
        let mut dst = fsync::open_written(fs::OpenOptions::new().create_new(true), to)?;
        io::copy(&mut src, &mut dst)?;
        dst.set_modified(info.modified()?)?;
        dst.set_permissions(info.permissions())?;
        Ok(dst)
    };
    copy().map(|file| Some(Copied(to.to_owned(), file))).map_err(|e| err(to, save_failure::Io(&e)))
}

fn link(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if let Some(n) = REFUSED_LINKS.get() {
        REFUSED_LINKS.set(Some(n + 1));
        return Err(io::Error::new(io::ErrorKind::Unsupported, "links refused (test)"));
    }
    fs::hard_link(from, to)
}

/// Make `files` durable and close them: Windows refuses to rename a folder with
/// an open file in it.
fn sync_copies(files: Vec<Copied>) -> Result<(), String> {
    let handles: Vec<_> = files.iter().map(|f| &f.1).collect();
    fsync::sync_batch(&handles).map_err(|(i, e)| err(&files[i].0, save_failure::Io(&e)))
}

fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(err(path, save_failure::Io(&e))),
        _ => Ok(()),
    }
}

// No live edits precede the durable publication of the undo directory.
fn prepare(root: &Path, target: Target, keys: impl Iterator<Item = Key>) -> Result<Journal, String> {
    let prep = root.join(PREP);
    let pending = root.join(UNDO);
    // Also check the fence before creating a directory in a world being handed over.
    save_fence::commit(&prep, || {
        if exists(&prep, true)? {
            fs::remove_dir_all(&prep).map_err(|e| err(&prep, save_failure::Io(&e)))?;
        }
        joiner_stage::create_private_dir(&prep)
    })?;
    let mut entries = Vec::new();
    let mut written = Vec::new();
    for entry in headers(target).chain(keys.map(Entry::Chunk)) {
        let live = entry.path(root, target);
        let present = exists(&live, false)?;
        if present {
            written.extend(pin(&live, &prep.join(entries.len().to_string()))?);
            if written.len() == BATCH {
                sync_copies(std::mem::take(&mut written))?;
            }
        }
        entries.push((entry, present));
    }
    let journal = Journal { target, entries };
    let bytes = journal.encode().map_err(|e| err(&prep, e))?;
    // No reader looks in here before the rename below, so the manifest takes its
    // own name at once. Renaming it into place as well cost another disk wait.
    let path = prep.join("manifest");
    save_fence::check(&path)?;
    let mut file = fsync::open_written(fs::OpenOptions::new().create_new(true), &path).map_err(|e| err(&path, save_failure::Io(&e)))?;
    file.write_all(&bytes).map_err(|e| format!("write {}: {}", path.display(), save_failure::Io(&e)))?;
    written.push(Copied(path, file));
    sync_copies(written)?;
    sync(&prep)?;
    #[cfg(test)]
    interrupt(Cut::Pinned)?;
    save_fence::commit(&pending, || {
        #[cfg(test)]
        fsync::tests::maybe_enospc("rename").map_err(|e| err(&pending, save_failure::Io(&e)))?;
        fs::rename(&prep, &pending).map_err(|e| err(&pending, save_failure::Io(&e)))
    })?;
    sync(root)?;
    Ok(journal)
}

// Once the rename is durable, cleanup can be interrupted without changing
// the decision. Never recursively remove an active rollback directory.
fn finish(root: &Path, on_visible: impl FnOnce()) -> Result<(), String> {
    let prep = root.join(PREP);
    save_fence::commit(&prep, || {
        #[cfg(test)]
        fsync::tests::maybe_enospc("rename").map_err(|e| err(root, save_failure::Io(&e)))?;
        fs::rename(root.join(UNDO), &prep).map_err(|e| err(root, save_failure::Io(&e)))
    })?;
    on_visible();
    sync(root)?;
    #[cfg(test)]
    interrupt(Cut::Committed)?;
    if let Err(e) = fs::remove_dir_all(&prep) {
        log::warn!("save transaction cleanup {}: {e}", prep.display());
    }
    Ok(())
}

/// Make the generation being committed distinguishable from its peer.
/// The filesystem can assign identical times to two renames, and a
/// clock adjustment can even give the later write an older time. Keep
/// the existing reader rule for saves written by earlier versions.
/// Set on the staged record, so one sync covers its bytes and its time.
pub(crate) fn order_world_data(root: &Path, target: Target, record: &save::StagedFile) -> Result<(), String> {
    // A superseding save removes the autosave before committing.
    let peer = match target {
        Target::Autosave => root.join("world.dat"),
        Target::Manual | Target::Dedicated => root.join("autosave/world.dat"),
        Target::Supersede => return Ok(()),
    };
    let previous = match fs::metadata(&peer).and_then(|meta| meta.modified()) {
        Ok(previous) => previous,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(err(&peer, error)),
    };
    let path = Entry::Data.path(root, target);
    let file = record.file().ok_or_else(|| err(&path, "the record is already closed"))?;
    let modified = || file.metadata().and_then(|meta| meta.modified()).map_err(|error| err(&path, error));
    if modified()? > previous {
        return Ok(());
    }
    for offset in [std::time::Duration::from_nanos(1), std::time::Duration::from_secs(2)] {
        let next = previous.checked_add(offset).ok_or_else(|| err(&path, "save time is out of range"))?;
        file.set_modified(next).map_err(|error| err(&path, error))?;
        if modified()? > previous {
            return Ok(());
        }
    }
    Err(err(&path, "could not order the save timestamps"))
}

fn sync_live(root: &Path, target: Target) -> Result<(), String> {
    let dir = target.dir(root);
    sync(&dir.join("chunks"))?;
    if matches!(target, Target::Autosave | Target::Supersede) && exists(&root.join("autosave"), true)? {
        sync(&root.join("autosave"))?;
    }
    sync(root)
}

fn rollback(root: &Path, journal: &Journal) -> Result<(), String> {
    let pending = root.join(UNDO);
    let scratch = pending.join("restore");
    // A staged joiner record belongs to this uncommitted attempt even if
    // its world.dat bytes would happen to match the old save.
    joiner_stage::remove_staging(root)?;
    for (i, (entry, existed)) in journal.entries.iter().enumerate() {
        let path = entry.path(root, journal.target);
        save_fence::commit(&path, || {
            // A process that stopped between staging and renaming leaves this
            // beside the live file. It belongs to the attempt being undone.
            let _ = fs::remove_file(save::temp_beside(&path));
            if !existed {
                return remove(&path);
            }
            let old = pending.join(i.to_string());
            if !exists(&old, false)? {
                return Err(err(&old, "missing backup"));
            }
            remove(&scratch)?;
            sync_copies(pin(&old, &scratch)?.into_iter().collect())?;
            fs::rename(&scratch, &path).map_err(|e| err(&path, save_failure::Io(&e)))
        })?;
        #[cfg(test)]
        interrupt(Cut::Restored(i + 1))?;
    }
    sync_live(root, journal.target)?;
    finish(root, || {})
}

fn lock(root: &Path) -> Result<fs::File, String> {
    let until = Instant::now() + LAST_SAVE_WAIT.get();
    loop {
        if let Some(held) = save::try_lock_beside(root).map_err(|e| err(root, save_failure::Io(&e)))? {
            return Ok(held);
        }
        if Instant::now() >= until {
            return Err(err(root, "world save in progress"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

thread_local! {
    static LAST_SAVE_WAIT: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
}

/// Run the save a server makes as it stops. Nothing tries that one again later, so on this thread it waits up to half
/// a minute for whoever holds the world's save lock (the console's export reads the whole world under it).
pub(crate) fn last_save<T>(save: impl FnOnce() -> T) -> T {
    let before = LAST_SAVE_WAIT.replace(Duration::from_secs(30));
    let saved = save();
    LAST_SAVE_WAIT.set(before);
    saved
}

fn check_dirs(root: &Path, target: Target) -> Result<(), String> {
    if matches!(target, Target::Autosave | Target::Supersede) {
        exists(&root.join("autosave"), true)?;
    }
    exists(&target.dir(root).join("chunks"), true)?;
    Ok(())
}

pub(crate) fn pending(root: &Path) -> Result<bool, String> {
    exists(&root.join(UNDO), true)
}

pub(crate) fn recover(root: &Path) -> Result<(), String> {
    // First: until that save has made its journal there is nothing here to see.
    save_busy::wait(root);
    if !pending(root)? && !exists(&root.join(PREP), true)? {
        return Ok(());
    }
    exists(root, true)?;
    let _held = lock(root)?;
    if !pending(root)? {
        // PREP can also be the result of a visible but unsynced commit.
        // Confirm it before a reader selects or publishes any sidecars.
        return sync(root);
    }
    save::refuse_write_over_newer_save(root)?;
    if let Some((_, why)) = save::unrunnable_generator_in(root) {
        return Err(why);
    }
    let path = root.join(UNDO).join("manifest");
    let bytes = crate::bounded::read_regular_file(&path, MAX_MANIFEST)
        .map_err(|e| err(&path, e))?
        .ok_or_else(|| err(&path, "missing manifest"))?;
    let journal = Journal::decode(&bytes).map_err(|e| err(&path, e))?;
    check_dirs(root, journal.target)?;
    validate(root, &journal)?;
    rollback(root, &journal)
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Cut {
    Pinned,
    Prepared,
    Deleted,
    Chunk(usize),
    Replaced,
    Data,
    Meta,
    Committed,
    Restored(usize),
}

#[cfg(test)]
thread_local! {
    pub(crate) static CUT: std::cell::Cell<Option<Cut>> = const { std::cell::Cell::new(None) };
    /// Refuse every hard link, as some filesystems do, and count the refusals.
    static REFUSED_LINKS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    // Only the isolated Linux worker arms this. Stop with the transaction and lock still live.
    #[cfg(target_os = "linux")]
    pub(crate) static PROCESS_LOSS: std::cell::Cell<Option<(Cut, fn() -> !)>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn interrupt(step: Cut) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if let Some((at, stop)) = PROCESS_LOSS.get()
        && step == at
    {
        stop();
    }
    if CUT.get() == Some(step) {
        Err(format!("interrupted at {step:?}"))
    } else {
        Ok(())
    }
}

/// Apply a later save. Staging sidecars is inside the transaction, publishing
/// them is outside it and remains recoverable through the world.dat digest.
pub(crate) fn write(
    root: &Path,
    target: Target,
    world: &crate::world::World,
    encoded: &[u8],
    meta: Option<&save::WorldMeta>,
    before_commit: &mut save::BeforeCommit<'_>,
) -> Result<(), String> {
    crate::save_format::check_world_dat_size(encoded)?;
    save_busy::wait(root);
    let _held = lock(root)?;
    let dir = target.dir(root);
    let chunks = dir.join("chunks");
    check_dirs(root, target)?;
    save_fence::check(root)?;
    exists(root, true)?;
    if pending(root)? {
        return Err(err(root, "an earlier save needs recovery"));
    }
    // Before moving orphaned files or reusing PREP, confirm that its
    // previous name cannot return after a crash with the backups missing.
    if exists(&root.join(PREP), true)? {
        sync(root)?;
    }
    let which = if target == Target::Dedicated {
        save::ChunksToWrite::EveryHeldChunk
    } else {
        save::ChunksToWrite::ChangedColumns
    };
    // A crash while retiring an autosave can leave its chunks without a
    // commit. Preserve them apart, never mix them into the next autosave.
    if target == Target::Autosave && !exists(&Entry::Data.path(root, target), false)? {
        if exists(&chunks, true)? {
            save::quarantine_corrupt(&chunks)?;
        }
        let copies = dir.join(joiner_stage::COPIES);
        if exists(&copies, false)? {
            save::quarantine_corrupt(&copies)?;
        }
    }
    // An absent autosave file cannot tell a fresh session which manual
    // sections were mined out. Keep those as ordinary all-air records until
    // the next manual save can safely delete the old files (Spec 02 §8.2).
    let mut deletes = Vec::new();
    let mut keep_air = Vec::new();
    for (key, chunk) in save::known_empty_chunks(world) {
        if target == Target::Autosave {
            keep_air.push((key, chunk));
        } else {
            deletes.push(key);
        }
    }
    // Avoid syncing thousands of identical chunks on each autosave. Compare
    // the complete record, including the free-cell and authorship data.
    #[cfg(test)]
    let sections = rehearsal_timing::span("compare sections");
    // Only what this save newly writes. The journal's backups are hard links where the filesystem has them
    // and cost nothing, and a save must never be refused for room it could do without.
    let mut need = encoded.len() as u64 + if meta.is_some() { META_ALLOWANCE } else { 0 };
    let writes: Vec<_> = save::chunks_to_write(world, which)
        .filter(|(_, c)| !c.is_empty())
        .chain(keep_air)
        .map(|(key, chunk)| {
            let path = Entry::Chunk(key).path(root, target);
            let bytes = world.chunk_record_bytes(key, chunk);
            let same =
                matches!(crate::bounded::read_regular_file(&path, bytes.len() as u64), Ok(Some(old)) if old == bytes);
            if !same {
                need += bytes.len() as u64;
            }
            (key, chunk, !same)
        })
        .collect();
    #[cfg(test)]
    drop(sections);
    let keys = writes
        .iter()
        .filter_map(|(key, _, changed)| changed.then_some(*key))
        .chain(deletes.iter().copied());
    // The free-disk preflight: no save data is written above this line. The lock file and, for an orphaned
    // autosave, the quarantine rename (which keeps every byte) can come first. Counted: only the new record and
    // sections, since the journal's backups are links.
    crate::save_headroom::check_free_space(root, need)?;
    fs::create_dir_all(&chunks).map_err(|e| err(&chunks, save_failure::Io(&e)))?;
    #[cfg(test)]
    let preparing = rehearsal_timing::span("prepare recovery");
    let journal = match prepare(root, target, keys) {
        Ok(journal) => journal,
        Err(e) => {
            if !save_fence::is_up(root) {
                let _ = fs::remove_dir_all(root.join(PREP));
            }
            return Err(e);
        }
    };
    #[cfg(test)]
    drop(preparing);
    #[cfg(test)]
    let mut written = 0;
    let apply = || -> Result<(), String> {
        #[cfg(test)]
        let _apply = rehearsal_timing::span("write replacement files");
        #[cfg(test)]
        let joiners = rehearsal_timing::span("prepare joiner recovery");
        before_commit(encoded)?;
        if target == Target::Autosave {
            joiner_stage::mark_autosave(root, encoded)?;
        }
        #[cfg(test)]
        drop(joiners);
        #[cfg(test)]
        interrupt(Cut::Prepared)?;
        #[cfg(test)]
        let chunks = rehearsal_timing::span("delete and replace sections and records");
        for key in deletes {
            let path = Entry::Chunk(key).path(root, target);
            save_fence::commit_quiet(&path, || remove(&path))?;
        }
        #[cfg(test)]
        interrupt(Cut::Deleted)?;
        #[cfg(test)]
        save::save_cut(0)?;
        let mut rest = &writes[..];
        loop {
            // Count only what changed: a dedicated save lists every held section.
            let mut changed = 0;
            let full = rest.iter().position(|w| {
                changed += usize::from(w.2);
                changed > BATCH
            });
            let batch;
            (batch, rest) = rest.split_at(full.unwrap_or(rest.len()));
            let staged = batch
                .iter()
                .filter(|(.., changed)| *changed)
                .map(|(key, chunk, _)| {
                    let path = Entry::Chunk(*key).path(root, target);
                    save::StagedFile::write(&path, &world.chunk_record_bytes(*key, chunk))
                })
                .collect::<Result<Vec<_>, _>>()?;
            // The world record and its metadata share the last sections' wait.
            // The undo directory decides which generation opens, not their order.
            let record = if rest.is_empty() {
                let data = save::StagedFile::write(&dir.join("world.dat"), encoded)?;
                order_world_data(root, target, &data)?;
                let details = meta
                    .map(|meta| save::StagedFile::write(&Entry::Meta.path(root, target), &save::world_meta_bytes(meta)?))
                    .transpose()?;
                Some((data, details))
            } else {
                None
            };
            let last = record.iter().flat_map(|(data, details)| std::iter::once(data).chain(details));
            save::sync_staged(staged.iter().chain(last))?;
            let mut staged = staged.into_iter();
            for (.., changed) in batch {
                if *changed && let Some(file) = staged.next() {
                    file.commit()?;
                    // Chunk(n) also counts records the comparison left untouched.
                    #[cfg(test)]
                    interrupt(Cut::Replaced)?;
                }
                #[cfg(test)]
                {
                    written += 1;
                    save::save_cut(written)?;
                    interrupt(Cut::Chunk(written))?;
                }
            }
            if let Some((data, details)) = record {
                data.commit()?;
                #[cfg(test)]
                interrupt(Cut::Data)?;
                if let Some(details) = details {
                    details.commit()?;
                }
                break;
            }
        }
        if target == Target::Supersede {
            let path = root.join("autosave/world.dat");
            save_fence::commit(&path, || remove(&path))?;
        }
        #[cfg(test)]
        interrupt(Cut::Meta)?;
        #[cfg(test)]
        drop(chunks);
        #[cfg(test)]
        let _live_folders = rehearsal_timing::span("sync live folders");
        sync_live(root, target)
    };
    if let Err(e) = apply() {
        #[cfg(test)]
        if e.starts_with("interrupted at ") {
            // A process cut leaves the real journal for the next open.
            return Err(e);
        }
        #[cfg(test)]
        if e.starts_with("save cut short after ") && save::LEGACY_CUT_AFTER_CHUNKS.get().is_some() {
            // Explicitly construct legacy, pre-journal fixtures for the compatibility tests.
            finish(root, || {})?;
            return Err(e);
        }
        return match rollback(root, &journal) {
            Ok(()) => Err(e),
            Err(why) => Err(format!("{e}. Recovery pending: {why}")),
        };
    }
    #[cfg(test)]
    let _commit = rehearsal_timing::span("finish the transaction");
    finish(root, || {
        // The rename makes these sections live even if the final sync fails.
        // A player who keeps playing can mine one out before the next save.
        for (key, _, _) in writes {
            world.note_disk_chunk(key);
        }
    })?;
    if target == Target::Supersede {
        save::clear_autosave_in(root);
    }
    Ok(())
}

#[cfg(test)]
#[path = "save_transaction_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "save_transaction_disk_tests.rs"]
mod disk;

#[cfg(test)]
#[path = "save_transaction_copy_tests.rs"]
mod copy;

#[cfg(test)]
#[path = "save_transaction_timing.rs"]
mod timing;
