//! Per-persona stores (Tier 3 S10 decision 4).
//!
//! Each persona keeps its own contacts mirror, `keeps.json`, `my_servers.json`
//! and Signet contacts grant and snapshot in `profile/personas/<npub hex>/`, so
//! a sibling on the same computer sees none of another's. Signed out is an
//! empty book that writes nowhere. A process with no interactive sign-in (the
//! dedicated server, a Keep's world) keeps reading the install-level files.
//!
//! On the first run the install-level mirror, `keeps.json` and
//! `my_servers.json` are **copied** into the folder of the persona signed in
//! then (or the first to sign in); the install-level files stay, for the
//! dedicated server, and the client stops reading them. The Signet contacts
//! grant is never migrated (it names no owner): its blocks are carried, once,
//! into a machine-wide list that every persona's book refuses until an admin
//! clears it (or, with no admin, a persona that re-paired the sync).
//!
//! Native only: the web taster has no contacts, Keeps or Signet sync.
#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use crate::signet_contacts::store::StorePaths;

/// `profile/personas/`, beside the install-level profile files.
pub const PERSONAS_DIR: &str = "personas";
/// `profile/personas/migrated.json`: written last by the first-run copy.
pub const MIGRATION_RECORD: &str = "migrated.json";
/// `profile/carried-signet-blocks.json`: the install grant's blocks, carried.
pub const CARRIED_BLOCKS: &str = "carried-signet-blocks.json";

const MIRROR_FILE: &str = "contacts.json";
const KEEPS_FILE: &str = "keeps.json";
const MY_SERVERS_FILE: &str = "my_servers.json";

/// Whose files a reader opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The install-level files: a process with no interactive sign-in.
    Install,
    /// One persona's folder.
    Persona([u8; 32]),
    /// Nobody: an empty book, and nothing is written.
    SignedOut,
}

/// Where a reader's files are: the data root and whose they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stores {
    pub root: PathBuf,
    pub owner: Owner,
}

/// `profile/personas/<npub hex>/` under `root`.
pub fn persona_dir(root: &Path, persona: &[u8; 32]) -> PathBuf {
    root.join("profile").join(PERSONAS_DIR).join(hex::encode(persona))
}

impl Stores {
    /// The interactive client's stores: the persona signed in now, or nobody.
    pub fn current() -> Stores {
        Stores { root: crate::data_dir::data_root(), owner: signed_in_owner() }
    }

    /// The install-level files under the real data root.
    #[cfg(test)]
    pub fn install() -> Stores {
        Stores::install_at(crate::data_dir::data_root())
    }

    pub fn install_at(root: PathBuf) -> Stores {
        Stores { root, owner: Owner::Install }
    }

    pub fn persona_at(root: PathBuf, persona: [u8; 32]) -> Stores {
        Stores { root, owner: Owner::Persona(persona) }
    }

    #[cfg(test)]
    pub fn signed_out_at(root: PathBuf) -> Stores {
        Stores { root, owner: Owner::SignedOut }
    }

    fn profile(&self) -> PathBuf {
        self.root.join("profile")
    }

    /// The folder this reader's per-persona files live in (`None` signed out).
    fn dir_for_profile_files(&self) -> Option<PathBuf> {
        match self.owner {
            Owner::Install => Some(self.profile()),
            Owner::Persona(pk) => Some(persona_dir(&self.root, &pk)),
            Owner::SignedOut => None,
        }
    }

    /// The folder `keeps.json` and `my_servers.json` live in: the data root
    /// itself for the install files, the persona folder otherwise.
    fn dir_for_root_files(&self) -> Option<PathBuf> {
        match self.owner {
            Owner::Install => Some(self.root.clone()),
            Owner::Persona(pk) => Some(persona_dir(&self.root, &pk)),
            Owner::SignedOut => None,
        }
    }

    /// The contacts mirror (`contacts.json`).
    pub fn contacts_mirror(&self) -> Option<PathBuf> {
        self.dir_for_profile_files().map(|d| d.join(MIRROR_FILE))
    }

    /// Tier 3 S12c — the ways home (`home_lines.json`): `None` signed out.
    pub fn home_lines(&self) -> Option<PathBuf> {
        self.dir_for_profile_files().map(|d| d.join(crate::home_lines::FILE_NAME))
    }

    /// The saved Keeps (`keeps.json`).
    pub fn keeps(&self) -> Option<PathBuf> {
        self.dir_for_root_files().map(|d| d.join(KEEPS_FILE))
    }

    /// My Servers (`my_servers.json`).
    pub fn my_servers(&self) -> Option<PathBuf> {
        self.dir_for_root_files().map(|d| d.join(MY_SERVERS_FILE))
    }

    /// The Signet contacts grant and snapshot.
    pub fn signet(&self) -> Option<StorePaths> {
        self.dir_for_profile_files().map(|d| StorePaths::in_profile(&d))
    }

    /// The persona whose stores these are, if any.
    pub fn persona(&self) -> Option<[u8; 32]> {
        match self.owner {
            Owner::Persona(pk) => Some(pk),
            Owner::Install | Owner::SignedOut => None,
        }
    }
}

/// The persona signed in now (`save::current_owner_pubkey`, so a test's
/// `with_signed_in_persona` reaches it), or nobody.
fn signed_in_owner() -> Owner {
    crate::save::current_owner_pubkey()
        .and_then(|h| hex::decode(h).ok())
        .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
        .map_or(Owner::SignedOut, Owner::Persona)
}

/// Which stores a hosted world's own contacts book is read from. A server with
/// no local seat has nobody signed in at it (the dedicated server, a Keep's
/// world): it reads the install files. Any other reads the persona signed in
/// on this client at each read, never a cached one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BookSource {
    SignedInPlayer,
    Install(PathBuf),
}

impl BookSource {
    pub fn for_local_seats(local_seats: usize) -> BookSource {
        if local_seats == 0 {
            BookSource::Install(crate::data_dir::data_root())
        } else {
            BookSource::SignedInPlayer
        }
    }

    pub fn stores(&self) -> Stores {
        match self {
            BookSource::SignedInPlayer => Stores::current(),
            BookSource::Install(root) => Stores::install_at(root.clone()),
        }
    }
}

// ─── First-run copy ──────────────────────────────────────────────────────────

#[derive(serde::Serialize, serde::Deserialize)]
struct MigrationRecord {
    v: u32,
    /// The persona the install files were copied to (hex).
    copied_to: String,
    at: u64,
}

fn migration_record_path(root: &Path) -> PathBuf {
    root.join("profile").join(PERSONAS_DIR).join(MIGRATION_RECORD)
}

/// Whether the first-run copy has run on this install.
pub fn migrated(root: &Path) -> bool {
    migration_record_path(root).exists()
}

/// The first-run copy, for `persona` (the one signed in now). Copies the
/// install-level mirror, `keeps.json` and `my_servers.json` into its folder,
/// never over a file already there, leaves the originals where they are, and
/// writes the record last. Returns whether it copied (false once it has run).
/// The Signet grant and snapshot are never copied.
pub fn migrate_for(root: &Path, persona: &[u8; 32], now: u64) -> Result<bool, String> {
    if migrated(root) {
        return Ok(false);
    }
    let from = Stores::install_at(root.to_path_buf());
    let to = Stores::persona_at(root.to_path_buf(), *persona);
    let pairs = [
        (from.contacts_mirror(), to.contacts_mirror()),
        (from.keeps(), to.keeps()),
        (from.my_servers(), to.my_servers()),
    ];
    for (src, dst) in pairs {
        let (Some(src), Some(dst)) = (src, dst) else { continue };
        if dst.exists() {
            continue;
        }
        match std::fs::read(&src) {
            Ok(bytes) => crate::runtime_identity::write_0600(&dst, &bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("read {}: {e}", src.display())),
        }
    }
    let record = MigrationRecord { v: 1, copied_to: hex::encode(persona), at: now };
    let json = serde_json::to_vec_pretty(&record).map_err(|e| format!("serialise migration record: {e}"))?;
    crate::runtime_identity::write_0600(&migration_record_path(root), &json)?;
    Ok(true)
}

// ─── The carried Signet blocks ───────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct CarriedFile {
    v: u32,
    /// Hex pubkeys the install-level Signet grant blocked when it was carried.
    #[serde(default)]
    blocked: Vec<String>,
    /// The install-level Signet files could not be read when they were carried:
    /// its blocks exist and are not known (every book reads as unreadable).
    #[serde(default)]
    unreadable: bool,
    /// Who cleared it (hex). A cleared list stays on disk, so the carry never
    /// runs again.
    #[serde(default)]
    cleared_by: Option<String>,
}

pub(crate) fn carried_path(root: &Path) -> PathBuf {
    root.join("profile").join(CARRIED_BLOCKS)
}

/// The machine-wide carried blocks, as a book reads them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Carried {
    Known(Vec<[u8; 32]>),
    /// Blocks exist and are not known: fail closed, as an unreadable Signet does.
    Unreadable,
}

fn load_carried(root: &Path) -> Result<Option<CarriedFile>, String> {
    match std::fs::read(carried_path(root)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| format!("carried blocks: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("carried blocks: {e}")),
    }
}

fn save_carried(root: &Path, file: &CarriedFile) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(file).map_err(|e| format!("serialise carried blocks: {e}"))?;
    crate::signet_contacts::store::write_atomic_0600(&carried_path(root), &json)
}

fn pubkeys(hexes: &[String]) -> Vec<[u8; 32]> {
    hexes
        .iter()
        .filter_map(|h| hex::decode(h).ok())
        .filter_map(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
        .collect()
}

/// The carried blocks every persona's book refuses. No list yet (nothing was
/// carried on this install, or the carry has not run) is nobody. A list that
/// cannot be read is [`Carried::Unreadable`], never nobody.
pub fn carried_blocks(root: &Path) -> Carried {
    match load_carried(root) {
        Ok(None) => Carried::Known(Vec::new()),
        Ok(Some(f)) if f.cleared_by.is_some() => Carried::Known(Vec::new()),
        Ok(Some(f)) if f.unreadable => Carried::Unreadable,
        Ok(Some(f)) => Carried::Known(pubkeys(&f.blocked)),
        Err(e) => {
            log::warn!("[contacts] {e}; no new world can be hosted until it is cleared");
            Carried::Unreadable
        }
    }
}

/// Carry the install-level Signet grant's blocks into the machine-wide list,
/// once (a list already on disk, cleared or not, is left alone). Reads the
/// install grant and snapshot and never changes them. A grant whose files
/// cannot be read is carried as [`Carried::Unreadable`]: tightening only.
/// An install with no grant carries an empty list.
pub fn carry_signet_blocks_once(root: &Path, now: u64) -> Result<(), String> {
    use crate::signet_contacts::SignetRead;
    if load_carried(root).map(|f| f.is_some()).unwrap_or(true) {
        return Ok(());
    }
    let install = StorePaths::in_profile(&root.join("profile"));
    let file = match crate::signet_contacts::read_book_part_at(&install, now) {
        SignetRead::Value(part) => {
            CarriedFile { v: 1, blocked: part.blocked.iter().map(hex::encode).collect(), ..Default::default() }
        }
        SignetRead::Absent => CarriedFile { v: 1, ..Default::default() },
        SignetRead::Unreadable(why) => {
            log::warn!("[contacts] the old Signet contacts files could not be read ({why}); carried as unreadable");
            CarriedFile { v: 1, unreadable: true, ..Default::default() }
        }
    };
    save_carried(root, &file)
}

/// A persona finished pairing the Signet sync in its own folder. With no admin
/// on this computer, that re-pair clears the carried list (the persona signed in
/// when the sync is next paired). With an admin, it changes nothing: only an
/// admin clears the list, and a re-pair made then never counts later (removing
/// an admin never loosens).
pub fn note_signet_repaired(root: &Path, persona: &[u8; 32], household: &crate::admin::Household) {
    if household.has_admin() {
        return;
    }
    let Ok(Some(mut file)) = load_carried(root) else { return };
    if file.cleared_by.is_some() {
        return;
    }
    file.blocked.clear();
    file.unreadable = false;
    file.cleared_by = Some(hex::encode(persona));
    if let Err(e) = save_carried(root, &file) {
        log::warn!("[contacts] could not clear the carried Signet blocks after the re-pair: {e}");
    }
}

/// Why a clear of the carried blocks was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClearRefused {
    /// This computer has an admin, and `by` is not one.
    NotAnAdmin,
    /// No admin here: nobody clears the list by hand; the next re-pair of the
    /// Signet sync clears it ([`note_signet_repaired`]).
    NoAdmin,
    Io(String),
}

/// Clear the carried blocks by hand: only an admin, on a computer that has one.
/// With no admin the list is cleared by the next re-pair of the Signet sync.
pub fn clear_carried_blocks(root: &Path, by: &[u8; 32], household: &crate::admin::Household) -> Result<(), ClearRefused> {
    if !household.has_admin() {
        return Err(ClearRefused::NoAdmin);
    }
    let Ok(pk) = nostr::PublicKey::from_slice(by) else { return Err(ClearRefused::NotAnAdmin) };
    if !household.is_admin(&pk) {
        return Err(ClearRefused::NotAnAdmin);
    }
    let mut file = load_carried(root).map_err(ClearRefused::Io)?.unwrap_or(CarriedFile { v: 1, ..Default::default() });
    if file.cleared_by.is_some() {
        // Already cleared: a replayed clear changes nothing (S10a review fix D-R12).
        return Ok(());
    }
    file.blocked.clear();
    file.unreadable = false;
    file.cleared_by = Some(hex::encode(by));
    save_carried(root, &file).map_err(ClearRefused::Io)
}

// ─── Persona changes ─────────────────────────────────────────────────────────

/// Startup, before any store is read: carry the old Signet blocks, and run the
/// first-run copy for the persona signed in now, if any.
pub fn boot(root: &Path, now: u64) {
    if let Err(e) = carry_signet_blocks_once(root, now) {
        log::warn!("[contacts] could not carry the old Signet blocks: {e}");
    }
    if let Owner::Persona(pk) = signed_in_owner() {
        settle_persona(root, &pk, now);
    }
}

/// Make a persona's folder ready: carry the blocks first (so none is missed),
/// then the first-run copy, then the folder itself.
fn settle_persona(root: &Path, persona: &[u8; 32], now: u64) {
    if let Err(e) = carry_signet_blocks_once(root, now) {
        log::warn!("[contacts] could not carry the old Signet blocks: {e}");
    }
    if let Err(e) = migrate_for(root, persona, now) {
        log::warn!("[contacts] could not copy the old contacts, Keeps and servers: {e}");
    }
    if let Err(e) = std::fs::create_dir_all(persona_dir(root, persona)) {
        log::warn!("[contacts] could not make the persona's folder: {e}");
    }
}

/// Notices when the signed-in persona changes (a sign-in, a sign-out, a
/// different persona), polled once a frame on the main thread.
#[derive(Debug, Default)]
pub struct PersonaWatch {
    seen: Option<Owner>,
    menu_reload: bool,
}

impl PersonaWatch {
    /// The new owner when it differs from the last poll (the first poll always
    /// reports).
    pub fn poll(&mut self, now: Owner) -> Option<Owner> {
        if self.seen == Some(now) {
            return None;
        }
        self.seen = Some(now);
        Some(now)
    }

    /// `true` once after a persona change: the lobby re-reads its Keeps and
    /// servers lists, so one persona's list is never saved into another's folder.
    pub fn take_menu_reload(&mut self) -> bool {
        std::mem::take(&mut self.menu_reload)
    }

    /// One poll of the signed-in persona (`save::current_owner_pubkey`). On
    /// every change, sign-in and sign-out alike: the contacts column re-reads
    /// (`contacts_dirty`), the lobby re-reads its lists, a new persona's folder
    /// is settled (first-run copy), and the Signet worker is re-pointed.
    /// Returns whether it changed.
    pub fn tick(&mut self, root: &Path, contacts_dirty: &mut bool, now: u64) -> bool {
        let Some(owner) = self.poll(signed_in_owner()) else { return false };
        *contacts_dirty = true;
        self.menu_reload = true;
        if let Owner::Persona(pk) = owner {
            settle_persona(root, &pk, now);
        }
        crate::signet_contacts::repoint(&Stores { root: root.to_path_buf(), owner });
        true
    }
}

#[cfg(test)]
#[path = "persona_store_tests.rs"]
mod tests;
