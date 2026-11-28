//! Test rig for household records (S10a): a fresh profile directory, a store over it, and records
//! signed with local `Keys` (no network, no signer). Later S10a steps reuse it.

use std::path::{Path, PathBuf};

use nostr::{Event, Keys, PublicKey, Timestamp};

use super::{AdminPaths, Body, HouseholdStore, RecordError, Request};
use crate::capability::{self, Capability, GrantScope, PlayerRef, PolicyCtx};

/// A household on a temporary data root.
pub(crate) struct Rig {
    pub dir: PathBuf,
    pub paths: AdminPaths,
    pub store: HouseholdStore,
    /// The last `created_at` handed out: strictly increasing, so two identical bodies signed by
    /// one key are two records (an id already in the history is ignored).
    clock: u64,
}

pub(crate) fn now() -> u64 {
    Timestamp::now().as_secs()
}

/// A fresh, empty directory for one test.
pub(crate) fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("axenstax-admin-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

impl Rig {
    /// No system record.
    pub(crate) fn new(name: &str) -> Rig {
        Rig::with_system(name, None)
    }

    /// With `system` as the whole-computer record's path.
    pub(crate) fn with_system(name: &str, system: Option<PathBuf>) -> Rig {
        let dir = fresh_dir(name);
        let paths = AdminPaths::in_profile(&dir.join("profile"), system);
        let store = HouseholdStore::open(paths.clone());
        Rig { dir, paths, store, clock: 0 }
    }

    /// A rig over `paths` as they are (this process's machine household, for a test that drives a path which
    /// asks `AdminPaths::for_this_machine`; such a test is `#[ignore]`d and run alone, never in parallel).
    pub(crate) fn over(paths: AdminPaths) -> Rig {
        let dir = paths.user.parent().map(Path::to_path_buf).unwrap_or_default();
        let store = HouseholdStore::open(paths.clone());
        Rig { dir, paths, store, clock: 0 }
    }

    /// The game closes and opens again: its `Once` grants end (D-G4a-1), and a new store opens
    /// over the same files.
    pub(crate) fn restart(&mut self) {
        super::end_once_grants_at(&self.paths);
        self.store = HouseholdStore::open(self.paths.clone());
    }

    /// The request for `body`, made against the household as it stands, as the admin page makes
    /// it (a revoke of a grant names its line).
    pub(crate) fn request(&mut self, body: Body) -> Request {
        let install = self.store.install_id();
        self.clock = now().max(self.clock + 1);
        self.store.household().request(&install, self.clock, body)
    }

    /// `body` signed by `by`, showing exactly the request built from it.
    pub(crate) fn signed(&mut self, by: &Keys, body: Body) -> Event {
        let req = self.request(body);
        sign_with(by, &req)
    }

    /// Sign and keep `body`.
    pub(crate) fn add(&mut self, by: &Keys, body: Body) -> Result<(), RecordError> {
        let ev = self.signed(by, body);
        self.store.add_record(ev)
    }

    pub(crate) fn claim(&mut self, by: &Keys) -> Result<(), RecordError> {
        self.add(by, Body::AdminClaim { ask_each_time: false })
    }

    /// A standing grant of `cap` to `to` (`None` for a machine-wide line).
    pub(crate) fn grant(
        &mut self,
        by: &Keys,
        to: Option<PublicKey>,
        cap: Capability,
        scope: GrantScope,
    ) -> Result<(), RecordError> {
        self.add(by, Body::Grant { subject: to, capability: cap, scope, expires: None })
    }

    pub(crate) fn can(&mut self, who: PlayerRef, cap: Capability) -> bool {
        let ctx = PolicyCtx { household: self.store.household(), now: now(), operator_allows: true };
        capability::can(&who, cap, &ctx)
    }

    pub(crate) fn profile(&self) -> &Path {
        self.paths.user.parent().unwrap()
    }

    /// Append `ev` to `grants.json` unchecked, as a hand edit of the file would (S10a G2b: an
    /// unsigned or non-admin change). Its sequence number comes after everything kept so far.
    pub(crate) fn append_unchecked(&mut self, ev: Event) {
        let path = self.paths.grants.clone();
        let mut f: super::GrantsFile = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap(),
            Err(_) => super::GrantsFile { version: super::GRANTS_FILE_VERSION, records: Vec::new() },
        };
        let seq = self.store.next_seq() + 1_000;
        f.records.push(super::Row { seq, event: ev });
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, serde_json::to_vec(&f).unwrap()).unwrap();
    }
}

/// Sign `req` with a local key (what the permissions pairing does on the admin's phone).
pub(crate) fn sign_with(by: &Keys, req: &Request) -> Event {
    req.unsigned(by.public_key()).unwrap().sign_with_keys(by).unwrap()
}

/// Write `events` as a whole-computer record at `path`, for `install_id`.
pub(crate) fn write_system_record(path: &Path, install_id: &str, events: &[Event]) {
    let records = events.iter().map(|e| super::Row { seq: 0, event: e.clone() }).collect();
    let f = super::AdminFile { version: super::ADMIN_FILE_VERSION, install_id: install_id.to_string(), records };
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_vec(&f).unwrap()).unwrap();
}
