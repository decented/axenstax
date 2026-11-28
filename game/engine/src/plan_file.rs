//! Tier 3 S11 step H3a (decision 6; round 3 T3, T4, T5, T8) — the `.axeplan` file, and the one admission path
//! every Plan body arriving from outside this world goes through (a file now; a folio draw from H3b).
//!
//! **The file** (B §3.3): `"AXPL" | version 1 | bincode of (PlanData, Option<Mark>, ancestors)`, where the
//! ancestors are each generation's `Option<(design hash, mark)>`, oldest first, at most
//! [`plan_tables::MAX_ANCESTORS`]. It holds blocks, sizes, hashes and marks, and no word anyone typed:
//! - [`encode`] writes the Plan in its **file form** ([`file_form`]): every text field blank (the name, each
//!   link's name, every author, `authored_in`), every `captured_at` zero, no licence, not a Master, developed,
//!   and every link's `plan_hash` rebuilt from design hashes ([`rebuild_chain`]), never the content hash of a
//!   private title. The mark and its ancestors come from this world's `plan_marks` row for the item's mark
//!   key, each checked first; with no good row the file is unmarked. The generated name is never written.
//! - [`decode`] reads at most [`MAX_FILE_BYTES`] (checked before the read and on the stream,
//!   [`read_capped`]), with the bounded decoder (bad lengths and trailing bytes refused, more than
//!   [`plan_tables::MAX_ANCESTORS`] ancestors refused before they are read), and blanks the same fields again.
//!
//! **Admission** ([`admit`], pure; then [`record`] once the Plan is held): blank again; `plan_wash::is_sound`
//! before anything else is done with the body (T5); the mark checked against the recomputed design hash and
//! dropped (never refused on) when it fails, each ancestor likewise; every chain `plan_hash` rebuilt as
//! `SHA-256("AxeNStax/plan-file-link/v1" || design hash)` (T3, T4); then washed (`plan_wash::washed`: the
//! generated name, not a Master). [`record`] adds the mark's row to a keeping world's `plan_marks` (never a
//! maker row: a Plan that only arrived has no drawer here) within the table cap, else the Plan arrives
//! unmarked, and remembers the body.
//!
//! **Native only** (decision 13, T8): the web build has no file, no folio and no way to check a mark, so none
//! of this compiles there; a world that passes through the web already loses its marks
//! (`plan_tables::scrub_marks`).

use std::io::Read;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};

use crate::plan::{DevelopState, PlanData, PlanLicense, MARKED_PLAN_VERSION};
use crate::plan_keep::KeepRole;
use crate::plan_mark::Mark;
use crate::plan_tables::{DesignHash, MarkRow, PlanTables, MAX_ANCESTORS};
use crate::world::World;

/// The file's first four bytes.
pub const MAGIC: &[u8; 4] = b"AXPL";
/// The file format's version (not the Plan's).
pub const FILE_VERSION: u8 = 1;
/// The largest file read or written: 512 KiB (decision 6).
pub const MAX_FILE_BYTES: u64 = 512 * 1024;
/// The file name extension.
#[cfg_attr(not(test), allow(dead_code))] // BRIDGE: H3b's picker names the file with it; remove the allow there.
pub const FILE_EXT: &str = "axeplan";
/// The domain of a rebuilt chain link's hash (T3).
const LINK_DOMAIN: &[u8] = b"AxeNStax/plan-file-link/v1";

/// One generation of a Plan's lineage: the design hash its mark signed and that mark, or `None` (unmarked, or
/// a mark that did not check out).
pub type Ancestor = Option<(DesignHash, Mark)>;

/// Why a file or an incoming body was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRefusal {
    /// Larger than [`MAX_FILE_BYTES`].
    TooLarge,
    /// The file could not be read.
    Unreadable,
    /// Not a Plan file, or one this build cannot read, or damaged.
    Malformed,
    /// The Plan in it is not a sound body (`plan_wash::is_sound`).
    Unsound,
}

impl FileRefusal {
    #[cfg_attr(not(test), allow(dead_code))] // BRIDGE: H3b's Drafting Table window shows these (via `drafting::DrawRefusal::words`); remove the allow there.
    pub fn words(self) -> &'static str {
        match self {
            FileRefusal::TooLarge => "That Plan file is too large to open.",
            FileRefusal::Unreadable => "That file couldn't be read.",
            FileRefusal::Malformed => "That isn't a Plan file this game can open.",
            FileRefusal::Unsound => "The Plan in that file can't be built.",
        }
    }
}

/// What a file carries after the magic and the version, and what an incoming body is admitted from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Incoming {
    pub plan: PlanData,
    pub mark: Option<Mark>,
    #[serde(deserialize_with = "bounded_ancestors")]
    pub ancestors: Vec<Ancestor>,
}

/// The ancestors, refused before any is read when there are more than [`MAX_ANCESTORS`]: one byte each in a
/// file, far more in memory.
fn bounded_ancestors<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Ancestor>, D::Error> {
    struct V;
    impl<'de> Visitor<'de> for V {
        type Value = Vec<Ancestor>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {MAX_ANCESTORS} ancestors")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Ancestor>, A::Error> {
            if seq.size_hint().is_some_and(|n| n > MAX_ANCESTORS) {
                return Err(serde::de::Error::invalid_length(seq.size_hint().unwrap_or(0), &self));
            }
            let mut out = Vec::new();
            while let Some(a) = seq.next_element::<Ancestor>()? {
                if out.len() == MAX_ANCESTORS {
                    return Err(serde::de::Error::invalid_length(MAX_ANCESTORS + 1, &self));
                }
                out.push(a);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(V)
}

/// A Plan as it stands once admitted ([`admit`]), and the marks [`record`] gives this world.
#[derive(Clone, Debug, PartialEq)]
pub struct Admitted {
    /// Washed, with the mark key when its mark checked out.
    pub plan: PlanData,
    /// The mark, checked against the Plan's design hash.
    pub mark: Option<Mark>,
    /// Each generation checked; a failing one is `None`.
    pub ancestors: Vec<Ancestor>,
}

// ── Chain links ──────────────────────────────────────────────────────

/// T3, ruling R-H3a-1 — a rebuilt link's hash wherever its design hash is known (the ancestor's, where its
/// (design hash, mark) is carried, and the Plan's own link's): `SHA-256("AxeNStax/plan-file-link/v1" || design
/// hash)`. So a parent's own link and a derivative's link to it meet, in any world both arrive in.
pub fn link_hash(design: &DesignHash) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(LINK_DOMAIN);
    h.update(design);
    h.finalize().into()
}

/// T3 — a rebuilt earlier link's hash where no pair is carried: `SHA-256("AxeNStax/plan-file-link/v1" || child's
/// design hash || link index as a little-endian u32)`.
pub fn unpaired_link_hash(child: &DesignHash, index: u32) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(LINK_DOMAIN);
    h.update(child);
    h.update(index.to_le_bytes());
    h.finalize().into()
}

/// T3, T4, ruling R-H3a-1 — give every link of `plan`'s chain a hash built from design hashes only. The Plan's
/// own (last) link is [`link_hash`] of its own design hash. The ancestors are in chain order, oldest first, and
/// stand for the links before it, aligned at the end (a carried list may have lost its oldest generations, or
/// name more than the chain does); an earlier link with no carried pair is [`unpaired_link_hash`]. An empty
/// chain gets one link, the Plan's own.
pub fn rebuild_chain(plan: &mut PlanData, ancestors: &[Ancestor]) {
    if plan.derivation_chain.is_empty() {
        plan.derivation_chain.push(crate::plan::DerivationLink {
            author_npub: String::new(),
            plan_name: String::new(),
            license: PlanLicense::default(),
            captured_at: 0,
            plan_hash: [0; 32],
        });
    }
    let child = crate::plan_wash::design_hash(plan);
    let own = plan.derivation_chain.len() - 1;
    for (i, link) in plan.derivation_chain.iter_mut().enumerate() {
        // Ancestor `j` stands for link `i` when `own - i == ancestors.len() - j`.
        let pair = (i < own)
            .then(|| (ancestors.len() + i).checked_sub(own))
            .flatten()
            .and_then(|j| ancestors.get(j).copied().flatten());
        link.plan_hash = match pair {
            Some((design, _)) => link_hash(&design),
            None if i == own => link_hash(&child),
            None => unpaired_link_hash(&child, u32::try_from(i).unwrap_or(u32::MAX)),
        };
    }
}

// ── The file form ────────────────────────────────────────────────────

/// Decision 6 — every text field blank, every `captured_at` zero, and the mark key cleared (the file's own
/// mark field is the one read).
fn blank(plan: &mut PlanData) {
    plan.name.clear();
    plan.author_npub.clear();
    plan.authored_in.clear();
    plan.mark = None;
    for link in &mut plan.derivation_chain {
        link.plan_name.clear();
        link.author_npub.clear();
        link.captured_at = 0;
    }
}

/// The body a file holds for `plan` with `ancestors`: blank ([`blank`]), no licence, not a Master, developed,
/// and the chain rebuilt ([`rebuild_chain`]). Two Plans of one design and one lineage have one file form
/// whatever they were called.
pub fn file_form(plan: &PlanData, ancestors: &[Ancestor]) -> PlanData {
    let mut body = plan.clone();
    blank(&mut body);
    body.marker = None;
    body.license = PlanLicense::default();
    body.is_master = false;
    body.develop_state = DevelopState::Developed;
    for link in &mut body.derivation_chain {
        link.license = PlanLicense::default();
    }
    rebuild_chain(&mut body, ancestors);
    body
}

/// Each ancestor checked against the design hash it carries (a failing one becomes `None` in its place), the
/// newest [`MAX_ANCESTORS`] kept.
fn checked_ancestors(ancestors: &[Ancestor]) -> Vec<Ancestor> {
    let from = ancestors.len().saturating_sub(MAX_ANCESTORS);
    ancestors[from..]
        .iter()
        .map(|a| a.filter(|(design, mark)| crate::plan_mark::verify_mark(mark, design)))
        .collect()
}

/// The mark and ancestors this world can vouch for on `plan`: its mark key's `plan_marks` row, when that row
/// signed this body's design hash and its mark checks out.
fn vouched(plan: &PlanData, tables: &PlanTables) -> (Option<Mark>, Vec<Ancestor>) {
    vouched_for(&crate::plan_wash::design_hash(plan), plan.mark, tables)
}

/// The mark and ancestors this world can vouch for on a body of design hash `design` carrying the mark key
/// `key`: the key's `plan_marks` row, when that row signed `design` and its mark checks out (a file's, and a
/// folio entry's, mark set: `folio::entry_for`).
pub(crate) fn vouched_for(design: &DesignHash, key: Option<crate::plan_mark::MarkKey>, tables: &PlanTables) -> (Option<Mark>, Vec<Ancestor>) {
    let row = key.and_then(|key| tables.marks.get(&key).map(|row| (key, row)));
    match row {
        Some((key, row)) if row.design_hash == *design && crate::plan_mark::verify_mark(&row.mark(key), design) => {
            (Some(row.mark(key)), checked_ancestors(&row.ancestors))
        }
        _ => (None, Vec::new()),
    }
}

/// Decision 6 — the `.axeplan` bytes for the Plan item `plan` held in a world with `tables`. Refused for a
/// body that is not sound (a joined client's stand-in among them) or a file past [`MAX_FILE_BYTES`].
#[cfg_attr(not(test), allow(dead_code))] // BRIDGE: H3b's "Save to file" worker calls it; remove the allow there.
pub fn encode(plan: &PlanData, tables: &PlanTables) -> Result<Vec<u8>, FileRefusal> {
    if !crate::plan_wash::is_sound(plan, crate::plan_wash::blocks()) {
        return Err(FileRefusal::Unsound);
    }
    // A vouched mark signed this body's design hash, which covers the version: only a marked-version body
    // carries one, and its key goes on the body as on the item. An unmarked Plan carries no lineage.
    let (mark, ancestors) = match vouched(plan, tables) {
        (Some(m), ancestors) if plan.version >= MARKED_PLAN_VERSION => (Some(m), ancestors),
        _ => (None, Vec::new()),
    };
    let mut body = file_form(plan, &ancestors);
    if let Some(m) = mark {
        body.set_mark(m.key);
    }
    encode_incoming(&Incoming { plan: body, mark, ancestors })
}

/// The file bytes of `incoming` exactly as given (no blanking): [`encode`]'s last step, and a test's way to
/// build a hand-edited file.
pub(crate) fn encode_incoming(incoming: &Incoming) -> Result<Vec<u8>, FileRefusal> {
    let mut bytes = MAGIC.to_vec();
    bytes.push(FILE_VERSION);
    bincode::serialize_into(&mut bytes, incoming).map_err(|_| FileRefusal::Malformed)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FileRefusal::TooLarge);
    }
    Ok(bytes)
}

/// Write `bytes` to `path` durably: a temporary file beside it, synced, renamed over it, the folder synced.
#[cfg_attr(not(test), allow(dead_code))] // BRIDGE: H3b's "Save to file" worker calls it; remove the allow there.
pub fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("a Plan file past its bound".into());
    }
    crate::save::write_atomic_unique_tmp(path, bytes)?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        crate::fsync::sync_dir(dir).map_err(|e| format!("sync {}: {e}", dir.display()))?;
    }
    Ok(())
}

// ── Reading ──────────────────────────────────────────────────────────

/// Decision 6 — at most [`MAX_FILE_BYTES`] from `reader`, whose length is `declared` (a file's size as its
/// metadata gives it): a declared length past the bound is refused before a byte is read, and the read
/// itself stops one byte past the bound (a file that grows in between, or a size that lied, is refused).
pub fn read_capped(reader: impl Read, declared: u64) -> Result<Vec<u8>, FileRefusal> {
    if declared > MAX_FILE_BYTES {
        return Err(FileRefusal::TooLarge);
    }
    let mut bytes = Vec::new();
    reader.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|_| FileRefusal::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FileRefusal::TooLarge);
    }
    Ok(bytes)
}

/// The bytes of the file at `path`, read through [`read_capped`].
#[cfg_attr(not(test), allow(dead_code))] // BRIDGE: H3b's "Open a Plan file" worker calls it; remove the allow there.
pub fn read_file(path: &std::path::Path) -> Result<Vec<u8>, FileRefusal> {
    let f = std::fs::File::open(path).map_err(|_| FileRefusal::Unreadable)?;
    let declared = f.metadata().map_err(|_| FileRefusal::Unreadable)?.len();
    read_capped(f, declared)
}

/// Decision 6 — a file's contents, with the bounded decoder, and blanked again (a hand-edited file cannot
/// smuggle text in). Checks the format only: [`admit`] judges the body.
pub fn decode(bytes: &[u8]) -> Result<Incoming, FileRefusal> {
    use bincode::Options;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FileRefusal::TooLarge);
    }
    let rest = bytes.strip_prefix(MAGIC.as_slice()).ok_or(FileRefusal::Malformed)?;
    let (&version, payload) = rest.split_first().ok_or(FileRefusal::Malformed)?;
    if version != FILE_VERSION {
        return Err(FileRefusal::Malformed);
    }
    let mut incoming: Incoming = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_FILE_BYTES)
        .reject_trailing_bytes()
        .deserialize(payload)
        .map_err(|_| FileRefusal::Malformed)?;
    blank(&mut incoming.plan);
    Ok(incoming)
}

/// The file at `path`, read ([`read_file`]), decoded ([`decode`]) and admitted ([`admit`]).
#[cfg_attr(not(test), allow(dead_code))] // BRIDGE: H3b's "Open a Plan file" worker calls it; remove the allow there.
pub fn open(path: &std::path::Path) -> Result<Admitted, FileRefusal> {
    admit(decode(&read_file(path)?)?)
}

// ── Admission ────────────────────────────────────────────────────────

/// T3, T4, T5 — the one admission path for a Plan body from outside this world (a file, a folio draw). Pure:
/// nothing in any world changes; [`record`] does that once the Plan is held. In order: blank again; a Plan
/// version newer than this build knows (above [`MARKED_PLAN_VERSION`]) refused as [`FileRefusal::Malformed`]
/// (ruling R-H3a-2: one this build cannot read); refused unless sound; the mark kept only when it checks out against the recomputed design hash (a version-1 body
/// carries none), each ancestor likewise (`None` in its place), the newest [`MAX_ANCESTORS`]; every chain
/// hash rebuilt ([`rebuild_chain`]); washed (the generated name, not a Master); the mark key put back.
pub fn admit(incoming: Incoming) -> Result<Admitted, FileRefusal> {
    let Incoming { mut plan, mark, ancestors } = incoming;
    blank(&mut plan);
    plan.marker = None;
    if plan.version > MARKED_PLAN_VERSION {
        return Err(FileRefusal::Malformed);
    }
    if !crate::plan_wash::is_sound(&plan, crate::plan_wash::blocks()) {
        return Err(FileRefusal::Unsound);
    }
    let design = crate::plan_wash::design_hash(&plan);
    let mark = mark.filter(|m| plan.version >= MARKED_PLAN_VERSION && crate::plan_mark::verify_mark(m, &design));
    let ancestors = checked_ancestors(&ancestors);
    rebuild_chain(&mut plan, &ancestors);
    let mut plan = crate::plan_wash::washed(&plan);
    if let Some(m) = mark {
        plan.set_mark(m.key);
    }
    debug_assert_eq!(crate::plan_wash::design_hash(&plan), design, "admission keeps the design");
    Ok(Admitted { plan, mark, ancestors })
}

/// Decision 3, T9 — the admitted Plan, now held in `world`: its mark's row joins a keeping world's
/// `plan_marks` (a row already there for that key stays as it is, when it signed the same design), within the
/// table cap; otherwise the Plan is held unmarked. No maker row is written. The body is remembered, and the
/// Plan as held is returned.
pub fn record(world: &mut World, admitted: Admitted) -> PlanData {
    let plan = held_plan(world, &admitted);
    let Admitted { plan: arrived, mark, ancestors } = admitted;
    if let (Some(m), Some(_)) = (mark, plan.mark) {
        let design_hash = crate::plan_wash::design_hash(&arrived);
        world.plan_tables.marks.entry(m.key).or_insert(MarkRow { design_hash, sig: m.sig, ancestors });
    } else if mark.is_some() {
        log::warn!("plan tables: full, or not kept here; an arriving Plan is held unmarked");
    }
    crate::plan_store::remember(&plan);
    plan
}

/// The Plan [`record`] will hold for `admitted` in `world`, changing nothing: its mark key kept only in a
/// keeping world where the mark's row is already there for the same design, or fits under the table cap.
/// A Drafting Table action stores exactly this body before it takes payment (`drafting::hold_admitted`).
pub fn held_plan(world: &World, admitted: &Admitted) -> PlanData {
    let mut plan = admitted.plan.clone();
    if let Some(m) = admitted.mark {
        let design_hash = crate::plan_wash::design_hash(&plan);
        let tables = &world.plan_tables;
        let kept = world.plan_keep.role() == KeepRole::Keeps
            && match tables.marks.get(&m.key) {
                Some(row) => row.design_hash == design_hash,
                None => tables.fits_mark_row(&MarkRow { design_hash, sig: m.sig, ancestors: admitted.ancestors.clone() }),
            };
        if !kept {
            plan.mark = None;
        }
    }
    plan
}

#[cfg(test)]
mod tests;
