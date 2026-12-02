//! Tier 3 S11 step H3b-1 (decision 8; B §3.3) — the folio: every Plan a signed-in persona has held, on its own
//! device, at `profile/personas/<npub>/folio.json`. A signed-out seat keeps none (decision 5: signed-out seats
//! share one device and cannot be told apart later).
//!
//! An entry ([`FolioEntry`]) holds the design hash, the body marker (to find the body in `plan_store` after a
//! restart), the generated name (never the name a player typed) and the mark set: the mark and its ancestors,
//! as this world vouched for them when the Plan was held ([`entry_for`]). It is recorded on acquisition, for the
//! seat that acquired it ([`record`]): own captures, gifts (a Plan picked up), plaque copies, Plans drawn at a
//! Drafting Table (`drafting`), and opened files (H3b-2, through the same `drafting::hold_admitted`).
//!
//! At most [`MAX_ENTRIES`], oldest dropped; one entry per (design hash, mark key), the newest acquisition
//! replacing the older. The read is bounded ([`MAX_FOLIO_BYTES`], checked before the read and on the stream);
//! a missing or corrupt file starts empty, while a file that is there and cannot be read now, or is past the
//! bound, is an error to a writer, so it is never overwritten (H1a's rule for the secrets file). The file is
//! written atomically and private (0600, `plan_mark::write_private_atomic`). A drawn body is never trusted
//! from here: it goes through `plan_file::admit`, which checks every mark.
//!
//! Native only (decision 13, T8): the web keeps no folio.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_file::Ancestor;
use crate::plan_mark::{Mark, MarkKey};
use crate::plan_tables::{DesignHash, PlanTables, MAX_ANCESTORS};

/// The folio's name in a persona's folder.
pub const FOLIO_FILE: &str = "folio.json";
/// At most this many entries; the oldest go first (decision 8).
pub const MAX_ENTRIES: usize = 1_024;
/// The file is read only up to this size, before any parsing (decision 8, R14). A full folio of the largest
/// entries (32 ancestors each) fits under it (`a_full_folio_of_the_largest_entries_fits_its_read_bound`).
pub const MAX_FOLIO_BYTES: u64 = 12 * 1024 * 1024;
const FOLIO_VERSION: u8 = 1;

/// One Plan the persona has held (decision 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolioEntry {
    pub design_hash: DesignHash,
    /// The held body's `plan::marker`: its key in `plan_store`.
    pub marker: [u8; 32],
    /// The generated name (`plan_wash::name_of` of the design hash), never a typed one.
    pub name: String,
    pub mark: Option<Mark>,
    /// Oldest first, at most [`MAX_ANCESTORS`].
    pub ancestors: Vec<Ancestor>,
}

/// `profile/personas/<npub hex>/folio.json` under `root`.
pub fn path(root: &Path, persona: &[u8; 32]) -> PathBuf {
    crate::persona_store::persona_dir(root, persona).join(FOLIO_FILE)
}

/// Decision 8 — the entry for `plan`, held in a world with `tables`, carrying the mark key `mark` (the item's
/// own, or for a plaque copy the plaque row's: the copy's body is the keep's, which is never marked). The mark
/// set is what this world vouches for (`plan_file::vouched_for`): the key's `plan_marks` row, when it signed
/// this body's design hash and checks out; otherwise the entry is unmarked.
pub fn entry_for(plan: &PlanData, mark: Option<MarkKey>, tables: &PlanTables) -> FolioEntry {
    let design_hash = crate::plan_wash::design_hash(plan);
    let (mark, ancestors) = crate::plan_file::vouched_for(&design_hash, mark, tables);
    FolioEntry {
        design_hash,
        marker: crate::plan::marker(plan),
        name: crate::plan_wash::name_of(&design_hash),
        mark,
        ancestors,
    }
}

/// Decision 8 — record `entry` in the folio of the seat whose stores are `owner` under `root`: a signed-in
/// persona's folio gains it as its newest entry (replacing one of the same design and mark key); a signed-out
/// seat, or a process with no interactive sign-in, records nothing and writes nothing. `false` when nothing was
/// recorded (signed out, the body not in the Plan store, or the file could not be locked, read or written: the
/// Plan is still held).
pub fn record(root: &Path, owner: Owner, entry: FolioEntry) -> bool {
    let Owner::Persona(persona) = owner else { return false };
    // S11b, S11-14 (ruling R15) — an entry whose body this computer does not hold (its store write failed)
    // would only be refused at the draw ("no longer on this computer"): it is not written. The Plan itself is
    // still held, and its next store write is retried as it moves.
    if crate::plan_store::resolve(entry.marker).is_none() {
        log::warn!("folio: a Plan whose body is not stored on this computer was not added");
        return false;
    }
    let path = path(root, &persona);
    // S11b, S11-09 — held across the reread, the insert and the replace (another copy of the game, the same
    // persona).
    let _held = match crate::save::lock_beside(&path) {
        Ok(held) => held,
        Err(e) => {
            log::warn!("folio: {} could not be locked ({e}); this Plan was not added", path.display());
            return false;
        }
    };
    let mut folio = match Folio::read(&path) {
        Ok(f) => f,
        Err(e) => {
            log::warn!("folio: {} could not be read ({e}); this Plan was not added", path.display());
            return false;
        }
    };
    folio.insert(entry);
    match folio.save(&path) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("folio: a Plan was not added: {e}");
            false
        }
    }
}

/// Decision 8 — gifts: each Plan in `grants` (the client's pickup pass: `(seat, stack)`, the seat's real index)
/// recorded for the seat that picked it up, whose stores `owner_of` gives. Returns how many were recorded.
pub fn note_pickups(
    root: &Path,
    tables: &PlanTables,
    grants: &[(usize, crate::item::ItemStack)],
    owner_of: impl Fn(usize) -> Owner,
) -> usize {
    grants
        .iter()
        .filter_map(|(seat, stack)| match &stack.item {
            crate::item::Item::Plan(plan) if plan.marker.is_none() => Some((*seat, plan)),
            _ => None,
        })
        .filter(|(seat, plan)| record(root, owner_of(*seat), entry_for(plan, plan.mark, tables)))
        .count()
}

/// Decision 8 — a plaque copy, just taken (`plan_copy::take_local`) at the plaque at `cell`, recorded for the
/// seat whose stores are `owner`: the body bound there, with the plaque row's mark set (the kept body itself
/// is never marked).
pub fn note_plaque_copy(world: &mut crate::world::World, cell: (i32, i32, i32), root: &Path, owner: Owner) -> bool {
    if !matches!(owner, Owner::Persona(_)) {
        return false;
    }
    let mark = world.architect_plaques.get(&cell).and_then(|p| p.mark);
    let Ok(body) = crate::plan_copy::body_for(world, cell) else { return false };
    // The body as the seat holds it (ruling R-H3b1-2: the copy carries the plaque's mark key).
    let body = crate::plan_copy::with_plaque_mark(world, cell, body);
    record(root, owner, entry_for(&body, mark, &world.plan_tables))
}

/// The folio of `owner` under `root`, for showing: empty when signed out, missing, unreadable, corrupt or of
/// another version (the file itself is left as it is: [`record`] never writes over it).
pub fn load(root: &Path, owner: Owner) -> Folio {
    match owner {
        Owner::Persona(persona) => Folio::read(&path(root, &persona)).unwrap_or_default(),
        Owner::SignedOut | Owner::Install => Folio::default(),
    }
}

/// One persona's folio, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folio {
    entries: Vec<FolioEntry>,
}

impl Folio {
    /// The entries, oldest first.
    pub fn entries(&self) -> &[FolioEntry] {
        &self.entries
    }

    /// Keep `entry` as the newest, dropping one of the same (design hash, mark key) and the oldest past
    /// [`MAX_ENTRIES`].
    pub fn insert(&mut self, entry: FolioEntry) {
        let key = (entry.design_hash, entry.mark.map(|m| m.key));
        self.entries.retain(|e| (e.design_hash, e.mark.map(|m| m.key)) != key);
        self.entries.push(entry);
        if self.entries.len() > MAX_ENTRIES {
            self.entries.drain(..self.entries.len() - MAX_ENTRIES);
        }
    }

    /// Read `path`: missing, it starts empty. A file that is there and is not understood is an error, so a
    /// writer never overwrites it ([`load`] shows it as empty): one that cannot be read now (an I/O error other
    /// than not found), is past [`MAX_FOLIO_BYTES`], is not a folio, or has another version (a later build's).
    /// A row that does not parse is dropped; its name is always the generated one (a hand-edited name is not
    /// believed); past [`MAX_ENTRIES`] only the newest are kept.
    pub fn read(path: &Path) -> std::io::Result<Folio> {
        let Some(bytes) = read_bounded(path)? else { return Ok(Folio::default()) };
        let not_understood = |why: &str| {
            log::warn!("folio: {} {why}; it is left as it is", path.display());
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("folio: {why}"))
        };
        let file = serde_json::from_slice::<FolioFile>(&bytes).map_err(|_| not_understood("is not a folio"))?;
        if file.version != FOLIO_VERSION {
            return Err(not_understood("is a version this build does not know"));
        }
        let mut entries: Vec<FolioEntry> = file.entries.iter().filter_map(EntryRow::entry).collect();
        if entries.len() > MAX_ENTRIES {
            entries.drain(..entries.len() - MAX_ENTRIES);
        }
        Ok(Folio { entries })
    }

    /// The file's bytes as [`save`](Self::save) writes them.
    pub fn to_bytes(&self) -> std::io::Result<Vec<u8>> {
        let file = FolioFile { version: FOLIO_VERSION, entries: self.entries.iter().map(EntryRow::from_entry).collect() };
        serde_json::to_vec(&file).map_err(std::io::Error::other)
    }

    /// Write durably and privately (0600, atomic, the folder synced). Refused past [`MAX_FOLIO_BYTES`] (it
    /// would not be read back).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let bytes = self.to_bytes()?;
        if bytes.len() as u64 > MAX_FOLIO_BYTES {
            return Err(std::io::Error::other("a folio past its read bound"));
        }
        crate::plan_mark::write_private_atomic(path, &bytes)
    }
}

/// The file's bytes if it is there (`None`: missing); past [`MAX_FOLIO_BYTES`] by its size, or by the read,
/// which stops one byte past the bound, is an error.
fn read_bounded(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let too_large = || std::io::Error::other("a folio past its read bound");
    if f.metadata()?.len() > MAX_FOLIO_BYTES {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    f.take(MAX_FOLIO_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FOLIO_BYTES {
        return Err(too_large());
    }
    Ok(Some(bytes))
}

#[derive(Serialize, Deserialize)]
struct FolioFile {
    version: u8,
    entries: Vec<EntryRow>,
}

#[derive(Serialize, Deserialize)]
struct MarkHex {
    key: String,
    sig: String,
}

#[derive(Serialize, Deserialize)]
struct AncestorHex {
    design: String,
    key: String,
    sig: String,
}

#[derive(Serialize, Deserialize)]
struct EntryRow {
    design: String,
    marker: String,
    name: String,
    mark: Option<MarkHex>,
    ancestors: Vec<Option<AncestorHex>>,
}

fn hex_n<const N: usize>(s: &str) -> Option<[u8; N]> {
    hex::decode(s).ok()?.try_into().ok()
}

fn mark_from(key: &str, sig: &str) -> Option<Mark> {
    Some(Mark { key: MarkKey(hex_n(key)?), sig: hex_n(sig)? })
}

impl EntryRow {
    fn from_entry(e: &FolioEntry) -> EntryRow {
        EntryRow {
            design: hex::encode(e.design_hash),
            marker: hex::encode(e.marker),
            name: e.name.clone(),
            mark: e.mark.map(|m| MarkHex { key: hex::encode(m.key.0), sig: hex::encode(m.sig) }),
            ancestors: e
                .ancestors
                .iter()
                .map(|a| {
                    a.map(|(d, m)| AncestorHex { design: hex::encode(d), key: hex::encode(m.key.0), sig: hex::encode(m.sig) })
                })
                .collect(),
        }
    }

    /// The entry this row is, or `None` when any field does not parse or it names too many ancestors.
    fn entry(&self) -> Option<FolioEntry> {
        if self.ancestors.len() > MAX_ANCESTORS {
            return None;
        }
        let design_hash = hex_n(&self.design)?;
        let mark = match &self.mark {
            Some(m) => Some(mark_from(&m.key, &m.sig)?),
            None => None,
        };
        let mut ancestors = Vec::with_capacity(self.ancestors.len());
        for a in &self.ancestors {
            ancestors.push(match a {
                Some(a) => Some((hex_n(&a.design)?, mark_from(&a.key, &a.sig)?)),
                None => None,
            });
        }
        Some(FolioEntry {
            design_hash,
            marker: hex_n(&self.marker)?,
            name: crate::plan_wash::name_of(&design_hash),
            mark,
            ancestors,
        })
    }
}

#[cfg(test)]
mod tests;
