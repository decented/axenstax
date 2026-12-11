//! Tier 3 S11 step H3a (decision 6; round 3 T3, T4, T5, T8) — the `.axeplan` file, and the one admission path
//! every Plan body arriving from outside this world goes through (a file now; a folio draw from H3b).
//!
//! **The file** (B §3.3): `"AXPL" | version 1 | bincode of (PlanData, Option<Mark>, ancestors)`, where the
//! ancestors are each generation's `Option<(design hash, mark)>`, oldest first, at most
//! [`plan_tables::MAX_ANCESTORS`]. It holds blocks, sizes, hashes and marks, and no word anyone typed:
//! - [`encode`] writes the Plan in its **file form** ([`file_form`]): every text field blank (the name, each
//!   link's name, every author, `authored_in`), every `captured_at` zero, no licence, not a Master, its develop
//!   state kept (a Latent Plan's file opens Latent: `plan_file_action::open_bytes`), and every link's `plan_hash` rebuilt from design hashes ([`rebuild_chain`]), never the content hash of a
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

use crate::plan::{PlanData, PlanLicense, MARKED_PLAN_VERSION};
use crate::plan_keep::KeepRole;
use crate::plan_mark::Mark;
use crate::plan_tables::{DesignHash, MarkRow, PlanTables, MAX_ANCESTORS};
use crate::world::World;

/// The file's first four bytes.
pub const MAGIC: &[u8; 4] = b"AXPL";
/// The file format's version (not the Plan's).
pub const FILE_VERSION: u8 = 1;
/// Tier 3 S14 — a file carrying its maker's signed name (`plan_name`) after the body: `magic | 2 | Incoming |
/// Option<String>`. Read by every build of S14 on; [`decode`] reads both and drops the name.
pub const NAMED_FILE_VERSION: u8 = 2;
/// The largest file read or written: 512 KiB (decision 6).
pub const MAX_FILE_BYTES: u64 = 512 * 1024;
/// The file name extension.
pub const FILE_EXT: &str = "axeplan";

/// One generation of a Plan's lineage (`plan_wash::Ancestor`).
pub use crate::plan_wash::Ancestor;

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

// The chain-link rule lives in `plan_wash` (compiled for the web as well), because a plaque copy is rebuilt by
// it there too (S11b, S11-03). Re-exported here under its old paths.
pub use crate::plan_wash::rebuild_chain;
#[cfg(test)]
pub(crate) use crate::plan_wash::{link_hash, unpaired_link_hash};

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

/// The body a file holds for `plan` with `ancestors`: blank ([`blank`]), no licence, not a Master, its develop
/// state as it is (not text; review m5: saving a Latent Plan does not skip developing), and the chain rebuilt
/// ([`rebuild_chain`]). Two Plans of one design, one lineage and one develop state have one file form whatever
/// they were called.
pub fn file_form(plan: &PlanData, ancestors: &[Ancestor]) -> PlanData {
    let mut body = plan.clone();
    blank(&mut body);
    body.marker = None;
    body.license = PlanLicense::default();
    body.is_master = false;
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
pub fn encode(plan: &PlanData, tables: &PlanTables) -> Result<Vec<u8>, FileRefusal> {
    encode_incoming(&incoming_for(plan, tables, Keyed::OnBody)?)
}

/// Whether the vouched mark's key goes on the body too: a `.axeplan` file's does ([`encode`], unchanged); a
/// packet-86 upload's never does ([`upload_body`]): the host admits only file form, and the key travels in
/// `Incoming.mark` alone (S6b-2 fix F1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyed {
    OnBody,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    MarkOnly,
}

/// Tier 3 S6b-2 (Agent 3) — a joined Auto's upload body (plan final §11): [`encode`]'s `Incoming`, as
/// `plan_keep::deflate(bincode(..))` the host inflates, and the form marker its head carries.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn upload_body(plan: &PlanData, tables: &PlanTables) -> Result<(Vec<u8>, [u8; 32]), FileRefusal> {
    let incoming = incoming_for(plan, tables, Keyed::MarkOnly)?;
    let form = crate::plan::marker(&incoming.plan);
    let bytes = bincode::serialize(&incoming).map_err(|_| FileRefusal::Malformed)?;
    Ok((crate::plan_keep::deflate(&bytes).to_vec(), form))
}

/// The `Incoming` [`encode`] writes for `plan` held in a world with `tables`.
fn incoming_for(plan: &PlanData, tables: &PlanTables, keyed: Keyed) -> Result<Incoming, FileRefusal> {
    // Tier 3 S9-1 fix round — written without a Work Plaque or a Ribbon cell, as admission strips them.
    let mut stripped = plan.clone();
    crate::works::scrub::strip_cells(&mut stripped.cells);
    let plan = &stripped;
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
    if let Some(m) = mark.filter(|_| keyed == Keyed::OnBody) {
        body.set_mark(m.key);
    }
    Ok(Incoming { plan: body, mark, ancestors })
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
pub fn read_file(path: &std::path::Path) -> Result<Vec<u8>, FileRefusal> {
    let f = std::fs::File::open(path).map_err(|_| FileRefusal::Unreadable)?;
    let declared = f.metadata().map_err(|_| FileRefusal::Unreadable)?.len();
    read_capped(f, declared)
}

/// Decision 6 — a file's contents, with the bounded decoder, and blanked again (a hand-edited file cannot
/// smuggle text in). Checks the format only: [`admit`] judges the body. A named file (S14) is read too; its
/// name is dropped here ([`decode_named`] keeps it).
pub fn decode(bytes: &[u8]) -> Result<Incoming, FileRefusal> {
    decode_named(bytes).map(|(incoming, _)| incoming)
}

/// Tier 3 S14 — [`decode`], with the name statement a version-2 file carries (unchecked: `plan_name::signer_of`
/// checks it against the admitted Plan). A version-1 file has none.
pub fn decode_named(bytes: &[u8]) -> Result<(Incoming, Option<String>), FileRefusal> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FileRefusal::TooLarge);
    }
    let rest = bytes.strip_prefix(MAGIC.as_slice()).ok_or(FileRefusal::Malformed)?;
    let (&version, payload) = rest.split_first().ok_or(FileRefusal::Malformed)?;
    // S11b G3b (H3) — the limit really kept (`bounded::decode`).
    let (mut incoming, name) = match version {
        FILE_VERSION => (
            crate::bounded::decode::<Incoming>(payload, MAX_FILE_BYTES, crate::bounded::Trailing::Reject)
                .map_err(|_| FileRefusal::Malformed)?,
            None,
        ),
        NAMED_FILE_VERSION => crate::bounded::decode::<(Incoming, Option<String>)>(
            payload,
            MAX_FILE_BYTES,
            crate::bounded::Trailing::Reject,
        )
        .map_err(|_| FileRefusal::Malformed)?,
        _ => return Err(FileRefusal::Malformed),
    };
    blank(&mut incoming.plan);
    Ok((incoming, name))
}

/// Tier 3 S14 — [`encode`]'s file with the maker's signed name statement `name` after the body (version 2).
pub fn encode_named(plan: &PlanData, tables: &PlanTables, name: &str) -> Result<Vec<u8>, FileRefusal> {
    let incoming = incoming_for(plan, tables, Keyed::OnBody)?;
    let mut bytes = MAGIC.to_vec();
    bytes.push(NAMED_FILE_VERSION);
    bincode::serialize_into(&mut bytes, &(&incoming, Some(name))).map_err(|_| FileRefusal::Malformed)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FileRefusal::TooLarge);
    }
    Ok(bytes)
}

/// The file at `path`, read ([`read_file`]), decoded ([`decode`]) and admitted ([`admit`]), in one step. The
/// game splits these (the read on the picker's worker, after its check; decode and admission when the bytes
/// reach the game: `plan_file_action::open_bytes`), so only the tests use it whole.
#[cfg(test)]
pub fn open(path: &std::path::Path) -> Result<Admitted, FileRefusal> {
    admit(decode(&read_file(path)?)?)
}

// ── Admission ────────────────────────────────────────────────────────

/// T3, T4, T5 — the one admission path for a Plan body from outside this world (a file, a folio draw). Pure:
/// nothing in any world changes; [`record`] does that once the Plan is held. In order: blank again; a Plan
/// version newer than this build knows (above [`crate::plan::NEWEST_PLAN_VERSION`]) refused as [`FileRefusal::Malformed`]
/// (ruling R-H3a-2: one this build cannot read); refused unless sound; the mark kept only when it checks out against the recomputed design hash (a version-1 body
/// carries none), each ancestor likewise (`None` in its place), the newest [`MAX_ANCESTORS`]; every chain
/// hash rebuilt ([`rebuild_chain`]); washed (the generated name, not a Master); the mark key put back.
pub fn admit(incoming: Incoming) -> Result<Admitted, FileRefusal> {
    let Incoming { mut plan, mark, ancestors } = incoming;
    blank(&mut plan);
    // Tier 3 S9-1 fix round — no Plan carries a Work Plaque or a Ribbon (capture leaves them out): a file's are
    // stripped here, before the soundness check (nothing else left: unsound) and the design hash (so a mark
    // signed over them no longer checks out).
    crate::works::scrub::strip_cells(&mut plan.cells);
    plan.marker = None;
    if plan.version > crate::plan::NEWEST_PLAN_VERSION {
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
    if !merge_mark_row(world, &admitted) && admitted.mark.is_some() && plan.mark.is_none() {
        log::warn!("plan tables: full, or not kept here; an arriving Plan is held unmarked");
    }
    crate::plan_store::remember(&plan);
    plan
}

/// Tier 3 S6b-2 (plan final §2, §7.4) — the mark-row half of [`record`]: `admitted`'s verified mark joins a keeping
/// world's `plan_marks` within the table cap ([`held_plan`]'s rule). A row already there for that key and the same
/// design is **extended**, never shrunk (S11b G1, R17); a row for another design stays. `true` when the row is (now)
/// this design's. No maker row is written.
pub fn merge_mark_row(world: &mut World, admitted: &Admitted) -> bool {
    let Some(m) = admitted.mark else { return false };
    if held_plan(world, admitted).mark.is_none() {
        return false;
    }
    let design_hash = crate::plan_wash::design_hash(&admitted.plan);
    match world.plan_tables.marks.get(&m.key) {
        None => {
            world.plan_tables.marks.insert(m.key, MarkRow { design_hash, sig: m.sig, ancestors: admitted.ancestors.clone() });
            true
        }
        // S11b G1 (R17, S11-08 in reverse order) — a row first recorded from a shorter lineage (a file whose
        // ancestry was stripped) is extended by a fuller one, so a later plaque copy is refused for every
        // ancestor this world has seen. G3b: [`held_plan`] held the Plan unmarked when the fuller row is past
        // the table cap, so here it always fits.
        Some(row) if row.design_hash == design_hash => {
            if let Ok(Some(fuller)) = extended_row(&world.plan_tables, row, &admitted.ancestors) {
                world.plan_tables.marks.insert(m.key, fuller);
            }
            true
        }
        Some(_) => false,
    }
}

/// S11b G1 (R17) — two lineages of one mark (each oldest first, ending at the parent) laid over each other from
/// their newest ends: the longer one's length, each place the known ancestor where either names one (where both
/// do and they differ, the row's own, `kept`, stays there). S11b G3b (R17) — and every verified ancestor the
/// arrival names that the row does not yet (one it names at a place the row already fills with another) goes
/// before the oldest, so the row keeps both rows' marks. The newest [`MAX_ANCESTORS`] kept.
fn merged_ancestors(kept: &[Ancestor], arrived: &[Ancestor]) -> Vec<Ancestor> {
    let len = kept.len().max(arrived.len());
    let at = |v: &[Ancestor], i: usize| (i + v.len()).checked_sub(len).and_then(|j| v.get(j).copied().flatten());
    let mut out: Vec<Ancestor> = (0..len).map(|i| at(kept, i).or_else(|| at(arrived, i))).collect();
    let mut displaced: Vec<Ancestor> = Vec::new();
    for a in arrived.iter().flatten() {
        let named = |v: &[Ancestor]| v.iter().flatten().any(|(_, m)| m.key == a.1.key);
        if !named(&out) && !named(&displaced) {
            displaced.push(Some(*a));
        }
    }
    out.splice(0..0, displaced);
    let extra = out.len().saturating_sub(MAX_ANCESTORS);
    out.drain(..extra);
    out
}

/// S11b G3b (R17 at the cap) — `row` (this world's row for an arriving mark, same design) extended by the
/// arrival's verified `arrived` lineage ([`merged_ancestors`]): `Ok(None)` adds nothing, `Ok(Some(fuller))` is
/// the row to write, `Err(())` would take both tables past [`crate::plan_tables::MAX_TABLE_BYTES`]. Asked by
/// [`held_plan`] (past the cap the Plan is held unmarked, as any mark the tables cannot hold) and by [`record`],
/// so the check is the commit.
fn extended_row(tables: &PlanTables, row: &MarkRow, arrived: &[Ancestor]) -> Result<Option<MarkRow>, ()> {
    let merged = merged_ancestors(&row.ancestors, arrived);
    if merged == row.ancestors {
        return Ok(None);
    }
    let fuller = MarkRow { ancestors: merged, ..row.clone() };
    let grows = bincode::serialized_size(&fuller).unwrap_or(u64::MAX).saturating_sub(bincode::serialized_size(row).unwrap_or(0));
    if tables.encoded_bytes().saturating_add(grows) <= crate::plan_tables::MAX_TABLE_BYTES {
        Ok(Some(fuller))
    } else {
        Err(())
    }
}

/// Tier 3 S6b-2 (plan final §2, §4.1) — is `admitted` refused here by the refused-marks list? Its own mark, the
/// ancestors it carries, AND the ancestors this world's existing row for its mark key holds (whatever design that
/// row binds), so an upload that strips its ancestry is still refused for an ancestor this world already knows.
/// Landed by Agent 2a for the joined build's judge (Agent 4 owns the contract and may move it).
pub fn ancestry_refused(world: &World, admitted: &Admitted, refused: &crate::refused_marks::Refused) -> bool {
    let key = admitted.mark.as_ref().map(|m| m.key);
    let carried = admitted.ancestors.iter().flatten().map(|(_, m)| &m.key);
    let row = key.and_then(|k| world.plan_tables.marks.get(&k)).map(|r| r.ancestors.as_slice()).unwrap_or(&[]);
    refused.refuses(key.as_ref(), carried.chain(row.iter().flatten().map(|(_, m)| &m.key)))
}

/// S11b, S11-08 — the ancestors of this world's row for `admitted`'s mark when [`held_plan`] binds the held Plan
/// to that row (a keeping world that already holds the row for the same design; [`record`] keeps it); none
/// otherwise. The refused-marks check reads them beside the carried ones.
pub fn row_ancestors<'w>(world: &'w World, admitted: &Admitted) -> &'w [Ancestor] {
    let Some(m) = admitted.mark else { return &[] };
    if world.plan_keep.role() != KeepRole::Keeps {
        return &[];
    }
    match world.plan_tables.marks.get(&m.key) {
        Some(row) if row.design_hash == crate::plan_wash::design_hash(&admitted.plan) => &row.ancestors,
        _ => &[],
    }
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
                Some(row) => row.design_hash == design_hash && extended_row(tables, row, &admitted.ancestors).is_ok(),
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
