//! The household's files, how they read and write, the household resolved from them, and the
//! store every change goes through.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use nostr::{Event, EventId, PublicKey};
use serde::{Deserialize, Serialize};

use super::once::{keep_once, once_generation, once_rows_at};
use super::paths::AdminPaths;
use super::records::{Body, Request};
use super::verify::{verify_record, Membership, RecordError, VerifiedRecord};
use crate::capability::GrantScope;

/// Version of `admin.json` and the whole-computer record (2: rows carry their sequence number).
/// Any other version reads as damaged (fail closed).
pub(super) const ADMIN_FILE_VERSION: u32 = 2;

/// Version of `grants.json` (3, S10a review fix D-R10: a revoke of a grant names its line). In a
/// version 2 file a bare revoke of a grant ended the whole line; read with today's meaning (it
/// withdraws exactly its record) it would bring the line's other grants back. So any other
/// version, version 2 included, reads as damaged: the restricted policy, no migration.
pub(super) const GRANTS_FILE_VERSION: u32 = 3;

/// One kept record and its place in the household's history. The sequence number is shared by
/// `admin.json` and `grants.json`, so the two files fold in the order their records were accepted.
/// Sequence numbers are allocated on disk only, under the writers' lock. A `Once` grant (memory
/// only) takes none: its `seq` is the household's disk high-water mark when it was granted (S10a
/// review fix D-R2), so it folds after every disk row it saw and before every disk row written
/// later, by this game or another copy of it (which cannot see this game's `Once` table).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Row {
    /// 0 for a row of a whole-computer record written without one (folded first).
    #[serde(default)]
    pub(super) seq: u64,
    pub(super) event: Event,
}

/// `admin.json` (and the system record).
#[derive(Serialize, Deserialize, Default)]
pub(super) struct AdminFile {
    pub(super) version: u32,
    pub(super) install_id: String,
    pub(super) records: Vec<Row>,
}

/// `grants.json`.
#[derive(Serialize, Deserialize, Default)]
pub(super) struct GrantsFile {
    pub(super) version: u32,
    pub(super) records: Vec<Row>,
}

/// How one file read.
enum FileRead<T> {
    /// Confirmed not there (`NotFound`).
    Absent,
    Value(T),
    /// Any other read error, or contents that are not a file the game wrote.
    Damaged(String),
}

fn read_file<T: for<'de> Deserialize<'de>>(path: &Path, valid: impl Fn(&T) -> bool) -> FileRead<T> {
    match std::fs::read(path) {
        Ok(b) => match serde_json::from_slice::<T>(&b) {
            Ok(v) if valid(&v) => FileRead::Value(v),
            Ok(_) => FileRead::Damaged(format!("{}: unknown version or no install id", path.display())),
            Err(e) => FileRead::Damaged(format!("{}: {e}", path.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => FileRead::Absent,
        Err(e) => FileRead::Damaged(format!("{}: {e}", path.display())),
    }
}

/// Write `v` durably: a private (0600) temporary file beside `path`, synced, renamed over it, then
/// the directory synced. A crash leaves the old file or the new one, never a torn one.
fn write_durable<T: Serialize>(path: &Path, v: &T) -> Result<(), RecordError> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(v).map_err(|e| RecordError::Io(e.to_string()))?;
    let dir = path.parent().ok_or_else(|| RecordError::Io(format!("{}: no folder", path.display())))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", random_install_id()));
    fn commit(dir: &Path, tmp: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = crate::fsync::open_written(&mut opts, tmp)?;
        f.write_all(bytes)?;
        crate::fsync::sync_written(&f)?;
        drop(f);
        std::fs::rename(tmp, path)?;
        crate::fsync::sync_dir(dir)?;
        Ok(())
    }
    let result = commit(dir, &tmp, path, &bytes);
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map_err(|e| RecordError::Io(format!("{}: {e}", path.display())))
}

/// What a file looked like when it was last read: a writer's rename gives a new inode, and any
/// change moves the length or the time. Compared before every policy read (F5). The change time
/// (`ctime`) moves on a chmod or an in-place write whose modification time was put back, and an
/// open-for-read probe sees a file that became unreadable (S10a G2b-fix: a read failure is the
/// restricted policy, so it must be noticed).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stamp {
    Absent,
    Present { len: u64, modified: Option<std::time::SystemTime>, inode: u64, changed: (i64, i64), readable: bool },
    Error(std::io::ErrorKind),
}

fn stamp(path: Option<&Path>) -> Stamp {
    let Some(path) = path else { return Stamp::Absent };
    match std::fs::metadata(path) {
        Ok(m) => {
            #[cfg(unix)]
            let (inode, changed) = {
                use std::os::unix::fs::MetadataExt;
                (m.ino(), (m.ctime(), m.ctime_nsec()))
            };
            #[cfg(not(unix))]
            let (inode, changed) = (0, (0, 0));
            let readable = std::fs::File::open(path).is_ok();
            Stamp::Present { len: m.len(), modified: m.modified().ok(), inode, changed, readable }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Stamp::Absent,
        Err(e) => Stamp::Error(e.kind()),
    }
}

fn stamps(paths: &AdminPaths) -> [Stamp; 3] {
    [stamp(paths.system.as_deref()), stamp(Some(&paths.user)), stamp(Some(&paths.grants))]
}

/// Where the membership was read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// No record anywhere: no admin.
    None,
    /// `profile/admin.json`.
    User,
    /// The whole-computer record (the per-user one is ignored).
    System,
    /// A whole-computer record is there but cannot be read, or holds a damaged row. Fails closed:
    /// the machine counts as administered, nobody is an admin, the per-user record is still ignored.
    SystemUnreadable,
    /// No whole-computer record, and `profile/admin.json` cannot be read or holds a damaged row.
    /// Fails closed the same way (never "no admin": no claim, no default LAN play).
    UserUnreadable,
}

fn random_install_id() -> String {
    use nostr::prelude::rand::rngs::OsRng;
    use nostr::prelude::rand::RngCore;
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

/// The household as resolved from the records: membership, and every other verified record that
/// still counts. Capability, limit and approval questions are answered from it at each call
/// (`capability::can` and friends).
#[derive(Clone, Debug)]
pub struct Household {
    source: Source,
    install_id: Option<String>,
    membership: Membership,
    /// The ids of the membership records that were folded (claims, adds, removals). They are not
    /// among `records`, but a revoke naming one is a revoke of the wrong kind of row (D-R23).
    membership_ids: HashSet<EventId>,
    records: Vec<VerifiedRecord>,
    /// The sequence number each of `records` was kept with (same order).
    seqs: Vec<u64>,
    /// `grants.json` read cleanly (absent counts as clean).
    policy_readable: bool,
}

impl Household {
    /// Whether this machine has an admin (a locked household, whose record cannot be read, counts).
    pub fn has_admin(&self) -> bool {
        self.locked() || matches!(self.source, Source::System) || !self.membership.is_empty()
    }
    /// The membership could not be read: administered, nobody is an admin, nothing is written.
    pub fn locked(&self) -> bool {
        matches!(self.source, Source::SystemUnreadable | Source::UserUnreadable)
    }
    /// The restricted policy is in force (the membership is locked, or `grants.json` could not be
    /// read): every limit on, no grant, no approval.
    pub fn restricted(&self) -> bool {
        self.locked() || !self.policy_readable
    }
    pub fn source(&self) -> Source {
        self.source
    }
    pub fn membership(&self) -> &Membership {
        &self.membership
    }
    pub fn is_admin(&self, pk: &PublicKey) -> bool {
        self.membership.is_admin(pk)
    }
    pub fn install_id(&self) -> Option<&str> {
        self.install_id.as_deref()
    }
    /// Whether `id` names one of the membership records (claim, add, removal) that were folded.
    pub(crate) fn is_membership_record(&self, id: EventId) -> bool {
        self.membership_ids.contains(&id)
    }
    /// The non-membership records that count (grants, revokes, approvals, limits, switches,
    /// admins I know), in acceptance order. Empty under the restricted policy.
    pub(crate) fn records(&self) -> &[VerifiedRecord] {
        &self.records
    }

    /// The sequence number record `id` was kept with.
    pub(crate) fn seq_of(&self, id: EventId) -> Option<u64> {
        self.records.iter().position(|r| r.id() == id).map(|i| self.seqs[i])
    }

    /// The request for `body` made against this household as it stands (S10a review fixes): a
    /// revoke of a grant names the grant's line ([`Body::RevokeGrant`], D-R1), and a `limits`
    /// record names the limit set it replaces (`Request::base`, D-R8). The admin page and the test
    /// rig both build their requests here; [`HouseholdStore::add_record`] refuses a revoke of a
    /// grant that names no line, and a `limits` record whose set has changed since.
    pub fn request(&self, install_id: &str, created_at: u64, body: Body) -> Request {
        let body = match body {
            Body::Revoke { record } => match self.grant_line(record) {
                Some((subject, capability)) => Body::RevokeGrant { record, subject, capability },
                None => Body::Revoke { record },
            },
            other => other,
        };
        let base = match &body {
            Body::Limits { subject, .. } => Some(crate::capability::limits_base(self, subject.as_ref())),
            _ => None,
        };
        Request { base, ..Request::new(install_id, created_at, body) }
    }

    /// The line (persona and capability) of the grant `id`, if it is one of the records that count.
    fn grant_line(&self, id: EventId) -> Option<(Option<PublicKey>, crate::capability::Capability)> {
        self.records.iter().find(|r| r.id() == id).and_then(|r| match r.body() {
            Body::Grant { subject, capability, .. } => Some((*subject, *capability)),
            _ => None,
        })
    }
}

/// Records that a removal ends for good (D-G1-1): what a removed admin let happen. Their revokes,
/// limits and switch-on (tightening) keep counting. A kept `clear-carried` record that has not
/// finished its clear is one of them (S10a review fix D-R24): it is the removed admin's say-so, so it
/// ends with their removal and an admin added again signs a new one.
fn ends_with_removal(r: &VerifiedRecord) -> bool {
    matches!(
        r.body(),
        Body::Grant { .. }
            | Body::Approve { .. }
            | Body::AdminsIKnow { .. }
            | Body::ApprovalSwitch { on: false }
            | Body::ClearCarried
            | Body::ChatCopy { to: Some(_), .. }
    )
}

/// The outcome of folding every row in acceptance order.
struct Fold {
    membership: Membership,
    membership_ids: HashSet<EventId>,
    /// Each with the sequence number it was kept with.
    records: Vec<(u64, VerifiedRecord)>,
    membership_damaged: bool,
    policy_damaged: bool,
}

/// Which list a row came from (also the tie-break order for equal sequence numbers: a `Once` grant
/// whose mark is N folds after the disk row N it saw).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Origin {
    Membership,
    Grants,
    Once,
}

/// Fold the membership rows, `grants.json`'s rows and this game's `Once` grants together, in
/// sequence order: each record is verified against the membership in force when it was accepted.
/// A repeated id is ignored; a damaged row marks its file damaged; a whole record that does not
/// count here (another install, a non-admin, a second claim) is skipped.
///
/// 2026-12 security review: a membership record's own file wins. A copy of one in `grants.json` (or the
/// `Once` table) is dropped before the fold, and a record in the wrong file reserves no id, so a copy
/// placed ahead of the real record cannot make the real one "repeated" (an admin removal in the
/// whole-computer record holds whatever the profile folder holds).
fn fold(membership_rows: &[Row], grant_rows: &[Row], once_rows: &[Row], install: &str) -> Fold {
    let membership_on_disk: HashSet<EventId> = membership_rows.iter().map(|r| r.event.id).collect();
    let mut all: Vec<(u64, Origin, usize, &Event)> = Vec::new();
    for (origin, rows) in [(Origin::Membership, membership_rows), (Origin::Grants, grant_rows), (Origin::Once, once_rows)] {
        all.extend(
            rows.iter()
                .enumerate()
                .filter(|(_, r)| origin == Origin::Membership || !membership_on_disk.contains(&r.event.id))
                .map(|(i, r)| (r.seq, origin, i, &r.event)),
        );
    }
    all.sort_by_key(|&(seq, origin, i, _)| (seq, origin, i));
    let mut out = Fold {
        membership: Membership::default(),
        membership_ids: HashSet::new(),
        records: Vec::new(),
        membership_damaged: false,
        policy_damaged: false,
    };
    let mut seen = HashSet::new();
    for (seq, origin, _, ev) in all {
        if seen.contains(&ev.id) {
            log::warn!("[admin] record {} repeated; ignored", ev.id);
            continue;
        }
        match verify_record(ev, install, &out.membership) {
            Ok(rec) => {
                let is_membership = rec.request.role().is_membership();
                if is_membership != (origin == Origin::Membership) {
                    // Reserves nothing: the record may still count from its own file.
                    log::warn!("[admin] record {} is in the wrong file; ignored", ev.id);
                    continue;
                }
                seen.insert(ev.id);
                if is_membership {
                    if let Body::AdminRemove { subject } = rec.body() {
                        let gone = *subject;
                        out.records.retain(|(_, r)| !(r.signer() == gone && ends_with_removal(r)));
                    }
                    out.membership.apply(&rec);
                    out.membership_ids.insert(rec.id());
                } else if origin == Origin::Grants && is_once(&rec) {
                    // A Once grant read from disk ended when the game that got it closed.
                } else {
                    out.records.push((seq, rec));
                }
            }
            Err(e) if e.is_damage() => {
                seen.insert(ev.id);
                log::warn!("[admin] record {} is damaged ({e:?}); failing closed", ev.id);
                match origin {
                    Origin::Membership => out.membership_damaged = true,
                    Origin::Grants | Origin::Once => out.policy_damaged = true,
                }
            }
            Err(e) => {
                seen.insert(ev.id);
                log::warn!("[admin] record {} ignored: {e:?}", ev.id)
            }
        }
    }
    out
}

/// The household's records on disk and in memory. Every change goes through [`add_record`], which
/// verifies the record against the household as it stands and re-resolves it at once; every read
/// goes through [`household`], which re-reads the files first if either changed.
///
/// [`add_record`]: HouseholdStore::add_record
/// [`household`]: HouseholdStore::household
pub struct HouseholdStore {
    paths: AdminPaths,
    source: Source,
    install_id: Option<String>,
    membership_rows: Vec<Row>,
    grant_rows: Vec<Row>,
    grants_readable: bool,
    /// This household's place in the process's `Once` table ([`ONCE_GRANTS`]): its `grants.json`
    /// path, so every store opened on the same profile reads the same `Once` grants (D-G4a-1).
    once_key: PathBuf,
    /// This household's `Once` grants as of the last resolve, and the table's generation then: a
    /// newer generation re-resolves at the next question.
    once_rows: Vec<Row>,
    once_seen: u64,
    stamps: [Stamp; 3],
    resolved: Household,
    /// Test only: called between the re-read and the write, with the lock held.
    #[cfg(test)]
    pub(crate) pause_before_commit: Option<Box<dyn Fn() + Send>>,
    /// Test only: the next write of `grants.json` fails with this error (and nothing is written).
    #[cfg(test)]
    pub(crate) fail_grants_write: Option<String>,
}

/// What the files hold right now.
struct Disk {
    source: Source,
    install_id: Option<String>,
    membership_rows: Vec<Row>,
    grant_rows: Vec<Row>,
    grants_readable: bool,
    stamps: [Stamp; 3],
}

/// Read the files. The system path is read directly; only a confirmed `NotFound` falls back to the
/// per-user record. Any other error, or an invalid file, locks the membership; an unreadable or
/// invalid `grants.json` is the restricted policy. Nothing here writes.
fn read_disk(paths: &AdminPaths) -> Disk {
    // Stamped before reading: a write that lands after this is seen as a change next time.
    let stamps = stamps(paths);
    let valid_admin = |f: &AdminFile| f.version == ADMIN_FILE_VERSION && !f.install_id.is_empty();
    let user = |paths: &AdminPaths| match read_file(&paths.user, valid_admin) {
        FileRead::Value(f) => (Source::User, Some(f)),
        FileRead::Absent => (Source::None, None),
        FileRead::Damaged(e) => {
            log::warn!("[admin] {e}; the household is locked until it is fixed");
            (Source::UserUnreadable, None)
        }
    };
    let (source, admin_file) = match paths.system.as_deref().map(|p| read_file(p, valid_admin)) {
        Some(FileRead::Value(f)) => (Source::System, Some(f)),
        Some(FileRead::Damaged(e)) => {
            log::warn!("[admin] {e}; the household is locked until it is fixed");
            (Source::SystemUnreadable, None)
        }
        Some(FileRead::Absent) | None => user(paths),
    };
    let (install_id, membership_rows) = match admin_file {
        Some(f) => (Some(f.install_id), f.records),
        None => (None, Vec::new()),
    };
    let (grant_rows, grants_readable) =
        match read_file(&paths.grants, |f: &GrantsFile| f.version == GRANTS_FILE_VERSION) {
            FileRead::Value(f) => (f.records, true),
            FileRead::Absent => (Vec::new(), true),
            FileRead::Damaged(e) => {
                log::warn!("[admin] {e}; the restricted policy holds until it is fixed");
                (Vec::new(), false)
            }
        };
    Disk { source, install_id, membership_rows, grant_rows, grants_readable, stamps }
}

impl HouseholdStore {
    /// Read the records: the system record first (when present the per-user one is ignored), then
    /// `grants.json`. A `Once` grant found on disk is dropped (it ended when the game that got it
    /// closed).
    pub fn open(paths: AdminPaths) -> HouseholdStore {
        let disk = read_disk(&paths);
        let mut store = HouseholdStore {
            paths: paths.clone(),
            source: disk.source,
            install_id: disk.install_id,
            membership_rows: disk.membership_rows,
            grant_rows: disk.grant_rows,
            grants_readable: disk.grants_readable,
            once_key: paths.grants.clone(),
            once_rows: Vec::new(),
            once_seen: 0,
            stamps: disk.stamps,
            resolved: Household {
                source: Source::None,
                install_id: None,
                membership: Membership::default(),
                membership_ids: HashSet::new(),
                records: Vec::new(),
                seqs: Vec::new(),
                policy_readable: true,
            },
            #[cfg(test)]
            pause_before_commit: None,
            #[cfg(test)]
            fail_grants_write: None,
        };
        store.resolve();
        store
    }

    /// Re-read both files (keeping this game's `Once` grants and an install id not yet written),
    /// so the household is what is on disk now, not a snapshot another store (another screen, or
    /// another copy of the game) has since moved past.
    fn reload(&mut self) {
        let disk = read_disk(&self.paths);
        self.source = disk.source;
        if disk.install_id.is_some() {
            self.install_id = disk.install_id;
        }
        self.membership_rows = disk.membership_rows;
        self.grant_rows = disk.grant_rows;
        self.grants_readable = disk.grants_readable;
        self.stamps = disk.stamps;
        self.resolve();
    }

    /// The household as it stands now: re-read first if either file changed since the last read
    /// (F5), so a revoke made through another store or another copy of the game holds at the next
    /// question; re-resolved if the process's `Once` table changed (a `Once` grant kept, or ended,
    /// through another store).
    pub fn household(&mut self) -> &Household {
        if stamps(&self.paths) != self.stamps {
            self.reload();
        } else if once_generation() != self.once_seen {
            self.resolve();
        }
        &self.resolved
    }

    /// This install's id, made (in memory, written with the first claim) when there is none yet.
    /// Every request is made for it (a record carries only its [`install_commitment`]).
    pub fn install_id(&mut self) -> String {
        self.install_id.get_or_insert_with(random_install_id).clone()
    }

    fn resolve(&mut self) {
        (self.once_seen, self.once_rows) = once_rows_at(&self.once_key);
        let mut source = if self.source == Source::User && self.membership_rows.is_empty() {
            Source::None
        } else {
            self.source
        };
        let mut policy_readable = self.grants_readable;
        let (mut membership, mut records, mut membership_ids) = (Membership::default(), Vec::new(), HashSet::new());
        if let Some(install) = &self.install_id {
            let f = fold(&self.membership_rows, &self.grant_rows, &self.once_rows, install);
            if f.membership_damaged {
                source = if source == Source::System { Source::SystemUnreadable } else { Source::UserUnreadable };
            }
            policy_readable &= !f.policy_damaged;
            membership = f.membership;
            membership_ids = f.membership_ids;
            records = f.records;
        }
        let (mut seqs, mut records): (Vec<u64>, Vec<VerifiedRecord>) = records.into_iter().unzip();
        if matches!(source, Source::SystemUnreadable | Source::UserUnreadable) {
            membership = Membership::default();
            membership_ids.clear();
        }
        if matches!(source, Source::SystemUnreadable | Source::UserUnreadable) || !policy_readable {
            records.clear();
            seqs.clear();
        }
        self.resolved =
            Household { source, install_id: self.install_id.clone(), membership, membership_ids, records, seqs, policy_readable };
    }

    /// The writers' lock: one advisory lock file in the profile, held until the returned file is
    /// dropped.
    fn lock(&self) -> Result<std::fs::File, RecordError> {
        let path = self.paths.lock_file();
        let io = |e: std::io::Error| RecordError::Io(format!("{}: {e}", path.display()));
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(io)?;
        f.lock().map_err(io)?;
        Ok(f)
    }

    /// Run `f` under the writers' lock, on the household as it is on disk now (re-read
    /// unconditionally once the lock is held). S10a G2b-fix: the sign-in's final policy read and
    /// its commit, the cached publication at startup, and every deletion of the sign-in files run
    /// here, so a claim or revoke by another copy of the game is ordered before or after them,
    /// never between. `f` must not await, and must not call [`add_record`](Self::add_record)
    /// (a second hold of the lock from this process would wait for ever).
    pub(crate) fn under_writers_lock<R>(&mut self, f: impl FnOnce(&mut HouseholdStore) -> R) -> Result<R, RecordError> {
        let _lock = self.lock()?;
        self.reload();
        Ok(f(self))
    }

    /// The writers' lock file (tests: a second open of it must not get the lock while a commit
    /// runs).
    #[cfg(test)]
    pub(crate) fn lock_path(&self) -> PathBuf {
        self.paths.lock_file()
    }

    fn holds(&self, id: EventId) -> bool {
        self.membership_rows.iter().chain(&self.grant_rows).chain(&self.once_rows).any(|r| r.event.id == id)
    }

    /// The highest sequence number on disk (as last read: under the writers' lock, what is there).
    fn disk_high_water(&self) -> u64 {
        self.membership_rows.iter().chain(&self.grant_rows).map(|r| r.seq).max().unwrap_or(0)
    }

    /// The next disk sequence number. `Once` grants take none (D-R2), so another copy of the game,
    /// which cannot see them, allocates exactly what this one would.
    pub(super) fn next_seq(&self) -> u64 {
        self.disk_high_water() + 1
    }

    /// Tests: a store opened by another copy of the game on the same profile. It has its own
    /// process's `Once` table, so it sees none of this game's `Once` grants.
    #[cfg(test)]
    pub(crate) fn open_in_another_game(paths: AdminPaths) -> HouseholdStore {
        let mut store = HouseholdStore::open(paths);
        store.once_key = store.once_key.with_extension("another-game");
        store.resolve();
        store
    }

    /// Keep `ev`: under the writers' lock, re-read the files, verify it against the household as it
    /// stands on disk, and write it durably: membership records in `admin.json`, a `Once` grant in
    /// memory only, everything else in `grants.json`. The household is re-resolved at once, so a
    /// revoke stops its grant at the next question. While the restricted policy is in force (a
    /// locked household, or a `grants.json` that cannot be read) every record is refused and
    /// nothing is written, a membership change included: it would take effect once the grants
    /// file read again (S10a review). An id already in the history is ignored
    /// ([`RecordError::Duplicate`]).
    pub fn add_record(&mut self, ev: Event) -> Result<(), RecordError> {
        let _lock = self.lock()?;
        self.reload();
        self.keep_locked(ev, false)
    }

    /// Keep a signed `clear-carried` record, then clear the carried blocks with `clear`, in one
    /// hold of the writers' lock (S10a review fixes D-R7, D-R12). The record is verified against
    /// the membership on disk now and written first; only then is `clear` given its signer and the
    /// household (with the record in it). A cached key is never authority: only a signed record
    /// clears. When the record cannot be written nothing is cleared (the error is returned). When
    /// the clear fails the record stays ([`ClearOutcome::Pending`]) and
    /// [`finish_clear_carried`](Self::finish_clear_carried) finishes it later; `clear` must
    /// therefore change nothing on a list already cleared. A replay of the record is a
    /// [`RecordError::Duplicate`].
    pub fn clear_carried(
        &mut self,
        ev: Event,
        clear: impl FnOnce(&PublicKey, &Household) -> Result<(), String>,
    ) -> Result<ClearOutcome, RecordError> {
        let _lock = self.lock()?;
        self.reload();
        let signer = ev.pubkey;
        self.keep_locked(ev, true)?;
        Ok(match clear(&signer, &self.resolved) {
            Ok(()) => ClearOutcome::Cleared,
            Err(why) => ClearOutcome::Pending(why),
        })
    }

    /// Finish a kept `clear-carried` record whose clear did not complete (S10a review fix D-R12):
    /// under the writers' lock, the latest such record that counts and whose signer is still an
    /// admin is handed to `clear` (a no-op on a list already cleared). A record whose signer is no
    /// longer an admin lapses, and the blocks stay: removing an admin never loosens. Returns
    /// whether a record was found. Nothing is locked or written when there is none.
    pub fn finish_clear_carried(
        &mut self,
        clear: impl FnOnce(&PublicKey, &Household) -> Result<(), String>,
    ) -> Result<bool, RecordError> {
        fn latest(h: &Household) -> Option<PublicKey> {
            h.records()
                .iter()
                .rev()
                .find(|r| matches!(r.body(), Body::ClearCarried) && h.is_admin(&r.signer()))
                .map(|r| r.signer())
        }
        if latest(self.household()).is_none() {
            return Ok(false);
        }
        let _lock = self.lock()?;
        self.reload();
        let Some(by) = latest(&self.resolved) else { return Ok(false) };
        clear(&by, &self.resolved).map_err(RecordError::Io)?;
        Ok(true)
    }

    /// [`add_record`](Self::add_record) and [`clear_carried`](Self::clear_carried), with the
    /// writers' lock held and the files just re-read. `carried`: the caller is `clear_carried`.
    fn keep_locked(&mut self, ev: Event, carried: bool) -> Result<(), RecordError> {
        if self.resolved.locked() {
            return Err(RecordError::Unreadable);
        }
        let install = self.install_id.clone().ok_or(RecordError::OtherInstall)?;
        if self.holds(ev.id) {
            return Err(RecordError::Duplicate);
        }
        let rec = verify_record(&ev, &install, &self.resolved.membership)?;
        let is_membership = rec.request.role().is_membership();
        if is_membership && self.source == Source::System {
            return Err(RecordError::LockedForTheComputer);
        }
        if self.resolved.restricted() {
            return Err(RecordError::Unreadable);
        }
        if let Body::Revoke { record } = rec.body()
            && self.resolved.grant_line(*record).is_some()
        {
            return Err(RecordError::Malformed("a revoke of a grant names its line".into()));
        }
        // D-R11: a revoke withdraws a permission only, on the line it signs. A target here of any
        // other kind (a limits row, a switch, another revoke) or on another line is refused. A
        // target no longer here (a `Once` grant after a restart) is kept: it ends the line it signs.
        if crate::capability::revoke_target(&self.resolved, rec.body())
            == crate::capability::RevokeTarget::Mismatch
        {
            return Err(RecordError::Malformed("a revoke names a permission on the line it signs".into()));
        }
        // D-R8: a limits record replaces the whole set for its subject, so it must have been made
        // from the set that is in force now (read under the lock); otherwise another grown-up's
        // change would be silently undone.
        if let Body::Limits { subject, .. } = rec.body()
            && rec.request.base != Some(crate::capability::limits_base(&self.resolved, subject.as_ref()))
        {
            return Err(RecordError::SettingsChanged);
        }
        #[cfg(test)]
        if let Some(pause) = &self.pause_before_commit {
            pause();
        }
        if matches!(rec.body(), Body::ClearCarried) != carried {
            return Err(RecordError::Malformed("a clear-carried record is kept by clear_carried only".into()));
        }
        let once = is_once(&rec);
        let seq = if once { self.disk_high_water() } else { self.next_seq() };
        let row = Row { seq, event: ev };
        if is_membership {
            let mut rows = self.membership_rows.clone();
            rows.push(row);
            write_durable(
                &self.paths.user,
                &AdminFile { version: ADMIN_FILE_VERSION, install_id: install, records: rows },
            )?;
        } else if once {
            keep_once(&self.once_key, row);
        } else {
            #[cfg(test)]
            if let Some(why) = self.fail_grants_write.take() {
                return Err(RecordError::Io(why));
            }
            let mut rows = self.grant_rows.clone();
            rows.push(row);
            write_durable(&self.paths.grants, &GrantsFile { version: GRANTS_FILE_VERSION, records: rows })?;
        }
        // Still under the lock: read back what was written.
        self.reload();
        Ok(())
    }
}

/// How a kept `clear-carried` record ended ([`HouseholdStore::clear_carried`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearOutcome {
    Cleared,
    /// The record is kept, but clearing the carried file failed (why): the blocks stay until
    /// [`HouseholdStore::finish_clear_carried`] finishes it.
    Pending(String),
}

fn is_once(r: &VerifiedRecord) -> bool {
    matches!(r.body(), Body::Grant { scope: GrantScope::Once, .. })
}
