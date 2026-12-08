//! Tier 3 S11 (decisions 2, 3, 15; round 3 T2, T7, T8, T9) — the world's two Plan tables.
//!
//! - **`plan_makers`** (`WorldSave` field 66): by design hash, who first drew that design in this world
//!   ([`MakerRow::drew`], set once and never overwritten) and who has shown they hold each mark of it
//!   ([`MakerRow::holds`], H2's claims). `drew` is the persona's key when the capturing seat is signed in,
//!   else [`Drew::Anonymous`] (T7): signed-out seats share one device and cannot be told apart later. Names
//!   players, so a world export drops the table and an import clears it; a handover maps only persona keys
//!   and never a seat ([`neutralise`]).
//! - **`plan_marks`** (field 67): by mark key, the row a mark needs to be checked anywhere: the design hash it
//!   signed, the signature, and its ancestors' (design hash, mark) pairs in derivation-chain order (oldest
//!   first, at most [`MAX_ANCESTORS`]). Names nobody. An export keeps it, after checking every mark against
//!   its design hash and dropping a bad one ([`scrub_marks`]).
//!
//! **Which worlds hold them** (decision 15, the keep's role, `plan_keep::KeepRole`): `Keeps` reads and
//! writes them; `Asleep` (a two-world `--no-lend` host) saves back exactly what it loaded; `Off` (a joined
//! client's world) holds none. Both enter the live digest and the Keep checkpoint.
//!
//! **Saved as one byte blob each**, the bincode of the sorted map: handover's bounded decoder charges every
//! sequence element 128 bytes and more, so a row-per-element form of a full table would pass its budget
//! (the keep's bodies are blobs for the same reason). An empty table saves as `None`.
//!
//! **Bounded** (T9): both tables together stay within [`MAX_TABLE_BYTES`] encoded. The check runs before a
//! capture commits ([`PlanTables::fits_capture`]): past it a capture still captures, but gets no mark and
//! no row.
//!
//! Nothing here is on an authority tick: a mark is made by the capturing client ([`prepare_capture`]).

// The web build makes no marks (decision 13, T8): the capture half is native only.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::authorship::AuthorKey;
use crate::plan::PlanData;
use crate::plan_keep::KeepRole;
use crate::plan_mark::{Mark, MarkKey};
use crate::world::World;

/// A Plan's design hash (`plan_wash::design_hash`).
pub type DesignHash = [u8; 32];

/// T9 — the most both tables may hold together, encoded.
pub const MAX_TABLE_BYTES: u64 = 2 * 1024 * 1024;
/// T9 — the most generations of ancestors a mark row carries; the oldest go first.
pub const MAX_ANCESTORS: usize = 32;

/// Who first drew a design in this world (T7).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Drew {
    /// A signed-out capture: there is no proven identity to name, now or after a handover.
    Anonymous,
    /// A proven key: the capturing persona's npub (or, from S6b, a verified joiner's).
    Key(AuthorKey),
}

/// Decision 2 — one design's row in `plan_makers`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MakerRow {
    /// The first capture of this design here; `None` for a design only claimed so far. Set once.
    pub drew: Option<Drew>,
    /// Each mark of this design someone has shown is theirs, bound to the key that proved it (H2).
    pub holds: BTreeMap<MarkKey, AuthorKey>,
}

/// T2 — one mark's row in `plan_marks`: what it signed, its signature, and its ancestors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkRow {
    pub design_hash: DesignHash,
    #[serde(with = "crate::plan_mark::sig64")]
    pub sig: [u8; 64],
    /// Each ancestor's (design hash, mark) in derivation-chain order, oldest first; `None` for an ancestor
    /// that was unmarked (or whose mark did not check out).
    pub ancestors: Vec<Option<(DesignHash, Mark)>>,
}

impl MarkRow {
    /// The mark this row is for, under `key`.
    pub fn mark(&self, key: MarkKey) -> Mark {
        Mark { key, sig: self.sig }
    }
}

/// One table in a save: the bincode of its sorted map, as one blob.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTable {
    #[serde(with = "crate::plan_keep_save::blob")]
    pub rows: Vec<u8>,
}

/// The two tables of a world, and (asleep) the two fields exactly as they were loaded.
#[derive(Clone, Debug, Default)]
pub struct PlanTables {
    pub makers: BTreeMap<DesignHash, MakerRow>,
    pub marks: BTreeMap<MarkKey, MarkRow>,
    carried: Option<(Option<SavedTable>, Option<SavedTable>)>,
    /// H2 — the open "Show this is mine" challenges and this world session's id. Runtime only: never saved,
    /// not in the live digest.
    pub desk: crate::plan_claim::ClaimDesk,
}

/// What a local capture adds to the tables once its Plan is in the bag ([`PlanTables::record`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
    pub design_hash: DesignHash,
    pub drew: Drew,
    pub mark: Mark,
    pub ancestors: Vec<Option<(DesignHash, Mark)>>,
}

fn encoded_len<T: Serialize>(t: &T) -> u64 {
    bincode::serialized_size(t).unwrap_or(u64::MAX)
}

impl PlanTables {
    /// Forget everything (a world reset or a restore).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Both tables' encoded size together.
    pub fn encoded_bytes(&self) -> u64 {
        encoded_len(&self.makers).saturating_add(encoded_len(&self.marks))
    }

    /// The rows `prepared` would add.
    fn added_bytes(&self, design_hash: &DesignHash, drew: &Drew, mark_row: &MarkRow) -> u64 {
        let mark = encoded_len(&(MarkKey([0; 32]), mark_row));
        let maker = match self.makers.get(design_hash) {
            None => encoded_len(&(design_hash, MakerRow { drew: Some(drew.clone()), holds: BTreeMap::new() })),
            // `None` is one tag byte; `Some(drew)` replaces it.
            Some(row) if row.drew.is_none() => encoded_len(&Some(drew)).saturating_sub(1),
            Some(_) => 0,
        };
        mark.saturating_add(maker)
    }

    /// T9 — would a capture of `design_hash` by `drew`, with `ancestors`, keep both tables within
    /// [`MAX_TABLE_BYTES`]? Asked before the capture commits.
    pub fn fits_capture(&self, design_hash: &DesignHash, drew: &Drew, ancestors: &[Option<(DesignHash, Mark)>]) -> bool {
        let row = MarkRow { design_hash: *design_hash, sig: [0; 64], ancestors: ancestors.to_vec() };
        self.encoded_bytes().saturating_add(self.added_bytes(design_hash, drew, &row)) <= MAX_TABLE_BYTES
    }

    /// T9 — would adding `row` (an arriving Plan's mark row, `plan_file::record`) keep both tables within
    /// [`MAX_TABLE_BYTES`]? No maker row comes with it.
    pub fn fits_mark_row(&self, row: &MarkRow) -> bool {
        self.encoded_bytes().saturating_add(encoded_len(&(MarkKey([0; 32]), row))) <= MAX_TABLE_BYTES
    }

    /// T9 — would recording that `holder` holds `mark` of `design_hash` keep both tables within
    /// [`MAX_TABLE_BYTES`]? Asked before a claim commits; past it the claim is refused.
    pub fn fits_claim(&self, design_hash: &DesignHash, mark: MarkKey, holder: &AuthorKey) -> bool {
        let old = self.makers.get(design_hash);
        let mut row = old.cloned().unwrap_or_default();
        row.holds.insert(mark, holder.clone());
        let before = old.map_or(0, |r| encoded_len(&(design_hash, r)));
        let after = encoded_len(&(design_hash, &row));
        self.encoded_bytes().saturating_sub(before).saturating_add(after) <= MAX_TABLE_BYTES
    }

    /// Tier 3 S6b-2 (plan final §2, §7.4) — `drew` first drew `design_hash` here: written only when the design has
    /// no `drew` yet (never overwritten) and only within [`MAX_TABLE_BYTES`]. `true` when written.
    pub fn credit_maker(&mut self, design_hash: &DesignHash, drew: Drew) -> bool {
        if self.makers.get(design_hash).is_some_and(|r| r.drew.is_some()) {
            return false;
        }
        let maker = match self.makers.get(design_hash) {
            None => encoded_len(&(design_hash, MakerRow { drew: Some(drew.clone()), holds: BTreeMap::new() })),
            // `None` is one tag byte; `Some(drew)` replaces it.
            Some(_) => encoded_len(&Some(&drew)).saturating_sub(1),
        };
        if self.encoded_bytes().saturating_add(maker) > MAX_TABLE_BYTES {
            return false;
        }
        self.makers.entry(*design_hash).or_default().drew = Some(drew);
        true
    }

    /// Decisions 2 and 3 — a committed local capture: its mark row, and its design's `drew` if this world has
    /// none yet (never overwritten).
    pub fn record(&mut self, prepared: Prepared) {
        let Prepared { design_hash, drew, mark, ancestors } = prepared;
        self.marks.insert(mark.key, MarkRow { design_hash, sig: mark.sig, ancestors });
        let row = self.makers.entry(design_hash).or_default();
        if row.drew.is_none() {
            row.drew = Some(drew);
        }
    }

    /// Decision 3, T9 — a Save As child's ancestors: the parent's own ancestors (or, when this world holds no
    /// row for the parent's mark, one `None` per generation its chain names), then the parent's own (design
    /// hash, mark), the newest [`MAX_ANCESTORS`] kept.
    pub fn ancestors_for_child(&self, parent: &PlanData) -> Vec<Option<(DesignHash, Mark)>> {
        let row = parent.mark.and_then(|key| self.marks.get(&key).map(|row| (key, row)));
        let mut out = match row {
            Some((_, row)) => row.ancestors.clone(),
            None => vec![None; parent.derivation_chain.len().saturating_sub(1)],
        };
        out.push(row.map(|(key, row)| (row.design_hash, row.mark(key))));
        let extra = out.len().saturating_sub(MAX_ANCESTORS);
        out.drain(..extra);
        out
    }
}

// ── Saving ───────────────────────────────────────────────────────────

fn to_saved<T: Serialize>(map: &T, empty: bool) -> Option<SavedTable> {
    (!empty).then(|| SavedTable { rows: bincode::serialize(map).expect("a plan table encodes") })
}

/// T9 — a saved table decoded with the cap as its limit (the plain `bincode::deserialize` layout: fixed-width
/// integers, little endian, trailing bytes allowed, as `bincode::serialize` writes it). S11b G1 (S11-11):
/// through `bounded::decode`, because bincode 1.3's slice `deserialize` replaces a configured limit with none.
pub(crate) fn decode_table<T: serde::de::DeserializeOwned>(rows: &[u8]) -> bincode::Result<T> {
    crate::bounded::decode(rows, MAX_TABLE_BYTES, crate::bounded::Trailing::Allow)
}

/// S11b G1 (S11-11, T9) — a save's two tables past the cap together, dropped (both), as an archive import and
/// a load leave them; `true` when they were. The checkpoint receiver runs it before anything is written.
pub fn drop_over_cap(makers: &mut Option<SavedTable>, marks: &mut Option<SavedTable>) -> bool {
    if !over_cap(makers, marks) {
        return false;
    }
    log::warn!("plan tables: tables past the {MAX_TABLE_BYTES}-byte cap were dropped");
    *makers = None;
    *marks = None;
    true
}

/// S11b G3b (S11-11, T9) — are both tables, together, past [`MAX_TABLE_BYTES`] as a save holds them (so
/// [`drop_over_cap`] drops them)? Measured without decoding either table: a check that would decode one
/// (`names_a_seat`) asks this first.
pub fn over_cap(makers: &Option<SavedTable>, marks: &Option<SavedTable>) -> bool {
    saved_bytes(makers, marks) > MAX_TABLE_BYTES
}

/// S11b, S11-11 (T9) — both tables' encoded size as a save holds them, measured as
/// [`PlanTables::encoded_bytes`] measures the tables in play (an absent table is an empty map), so a world
/// this build kept within the cap is never over it on the way back in.
fn saved_bytes(makers: &Option<SavedTable>, marks: &Option<SavedTable>) -> u64 {
    let len = |t: &Option<SavedTable>| match t {
        Some(t) => t.rows.len() as u64,
        None => encoded_len(&BTreeMap::<DesignHash, MakerRow>::new()),
    };
    len(makers).saturating_add(len(marks))
}

fn from_saved<T: for<'de> Deserialize<'de> + Default>(saved: &Option<SavedTable>, what: &str) -> T {
    match saved {
        None => T::default(),
        Some(t) => decode_table(&t.rows).unwrap_or_else(|e| {
            log::warn!("plan tables: the saved {what} could not be read ({e}); it starts empty");
            T::default()
        }),
    }
}

/// Field 66 of a save of `world`: a keeping world writes its table (`None` when empty); a sleeping world
/// writes back what it loaded; a joined client's world writes none.
pub fn capture_makers(world: &World) -> Option<SavedTable> {
    let t = &world.plan_tables;
    match (world.plan_keep.role(), &t.carried) {
        (KeepRole::Off, _) => None,
        (KeepRole::Asleep, Some((makers, _))) => makers.clone(),
        _ => to_saved(&t.makers, t.makers.is_empty()),
    }
}

/// Field 67 of a save of `world`, as [`capture_makers`].
pub fn capture_marks(world: &World) -> Option<SavedTable> {
    let t = &world.plan_tables;
    match (world.plan_keep.role(), &t.carried) {
        (KeepRole::Off, _) => None,
        (KeepRole::Asleep, Some((_, marks))) => marks.clone(),
        _ => to_saved(&t.marks, t.marks.is_empty()),
    }
}

/// Put a save's tables back on `world`, by its keep role (fixed when the world was entered).
pub fn restore(world: &mut World, save: &crate::save::WorldSave) {
    world.plan_tables.clear();
    // S11b, S11-11 (T9) — tables past the cap together (a hand-made save, or a checkpoint member, which this
    // same load restores) are not read: the world starts with none, as a world whose tables were cleared.
    if saved_bytes(&save.plan_makers, &save.plan_marks) > MAX_TABLE_BYTES {
        log::warn!("plan tables: the saved tables are past the {MAX_TABLE_BYTES}-byte cap; they start empty");
        return;
    }
    match world.plan_keep.role() {
        KeepRole::Off => {}
        KeepRole::Asleep => world.plan_tables.carried = Some((save.plan_makers.clone(), save.plan_marks.clone())),
        KeepRole::Keeps => {
            world.plan_tables.makers = from_saved(&save.plan_makers, "maker table");
            world.plan_tables.marks = from_saved(&save.plan_marks, "mark table");
        }
    }
}

// ── Leaving the machine ──────────────────────────────────────────────

/// Decision 3, T8 — the mark table as it may leave this machine or arrive on it: every mark checked against
/// the design hash its row holds; a row whose own mark fails goes, and an ancestor whose mark fails becomes
/// `None` in its place (the order is the derivation chain's). The web build cannot check a mark, so it keeps
/// none. A table that cannot be read goes whole.
pub fn scrub_marks(marks: &mut Option<SavedTable>) {
    #[cfg(target_arch = "wasm32")]
    {
        *marks = None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(saved) = marks.as_ref() else { return };
        // S11b, S11-11 (T9) — past the cap (with the maker table, which every caller has dropped by now), the
        // table goes whole, before it is decoded or a mark is checked.
        if saved_bytes(&None, marks) > MAX_TABLE_BYTES {
            log::warn!("plan tables: a mark table past the {MAX_TABLE_BYTES}-byte cap was dropped");
            *marks = None;
            return;
        }
        let Ok(mut table) = decode_table::<BTreeMap<MarkKey, MarkRow>>(&saved.rows) else {
            log::warn!("plan tables: a mark table that cannot be read was dropped");
            *marks = None;
            return;
        };
        let before = table.len();
        table.retain(|key, row| crate::plan_mark::verify_mark(&row.mark(*key), &row.design_hash));
        let mut bad = before - table.len();
        for row in table.values_mut() {
            // T9 — the oldest past 32 go before any is checked.
            let extra = row.ancestors.len().saturating_sub(MAX_ANCESTORS);
            row.ancestors.drain(..extra);
            for a in &mut row.ancestors {
                if a.as_ref().is_some_and(|(hash, mark)| !crate::plan_mark::verify_mark(mark, hash)) {
                    *a = None;
                    bad += 1;
                }
            }
        }
        if bad > 0 {
            log::warn!("plan tables: {bad} mark(s) that did not check out were dropped");
        }
        *marks = to_saved(&table, table.is_empty());
    }
}

/// Decision 2, R1 — a world export: no maker rows, and only marks that check out.
pub fn scrub_for_export(makers: &mut Option<SavedTable>, marks: &mut Option<SavedTable>) {
    *makers = None;
    scrub_marks(marks);
}

/// Decision 2, R1 — a world arriving from outside: any incoming maker row is cleared (a hand-made file's
/// keys would otherwise become this world's credit), and its marks are checked as an export checks them.
pub fn scrub_for_import(makers: &mut Option<SavedTable>, marks: &mut Option<SavedTable>) {
    scrub_for_export(makers, marks);
}

/// The saved maker table, decoded under the cap (S11b G1, S11-11: a table past it is never decoded, and reads
/// as empty: every path that keeps a save drops it, [`drop_over_cap`], [`restore`]).
fn makers_of(saved: &Option<SavedTable>) -> Option<BTreeMap<DesignHash, MakerRow>> {
    saved.as_ref().map(|t| {
        if t.rows.len() as u64 > MAX_TABLE_BYTES {
            return BTreeMap::new();
        }
        decode_table(&t.rows).unwrap_or_default()
    })
}

/// T7 — a handover's copy: persona keys stay as they are; a seat key is never mapped to the source's npub (a
/// seat proves nobody): a `drew` by seat becomes [`Drew::Anonymous`] (the design keeps its first capture) and
/// a `holds` entry by seat is dropped. A row left with nothing goes. A table that cannot be read goes whole.
pub fn neutralise(makers: &mut Option<SavedTable>) {
    let Some(mut table) = makers_of(makers) else { return };
    for row in table.values_mut() {
        if matches!(row.drew, Some(Drew::Key(AuthorKey::Local(_)))) {
            row.drew = Some(Drew::Anonymous);
        }
        row.holds.retain(|_, k| !matches!(k, AuthorKey::Local(_)));
    }
    table.retain(|_, row| row.drew.is_some() || !row.holds.is_empty());
    *makers = to_saved(&table, table.is_empty());
}

/// Does the saved maker table still name a seat (a handover's copy that was never neutralised)?
pub fn names_a_seat(makers: &Option<SavedTable>) -> bool {
    makers_of(makers).is_some_and(|t| {
        t.values().any(|row| {
            matches!(row.drew, Some(Drew::Key(AuthorKey::Local(_))))
                || row.holds.values().any(|k| matches!(k, AuthorKey::Local(_)))
        })
    })
}

// ── A local capture ──────────────────────────────────────────────────

/// Decisions 2, 3, 5; T7, T9 — before a local seat's capture commits: give `plan` (a new capture, already
/// at `plan::MARKED_PLAN_VERSION`) a fresh mark and say what its rows will be, or `None` (the Plan stays
/// unmarked): in a world that does not keep, past the table cap, or when no key could be made. `owner` is
/// the capturing seat's stores (signed out for any seat but the signed-in one). Native only.
#[cfg(not(target_arch = "wasm32"))]
pub fn prepare_capture(
    world: &World,
    plan: &mut PlanData,
    parent: Option<&PlanData>,
    root: &std::path::Path,
    owner: crate::persona_store::Owner,
) -> Option<Prepared> {
    if world.plan_keep.role() != KeepRole::Keeps {
        return None;
    }
    // The persona's npub as a verified joiner's author key is written (`hosted_server::verified_npub`), so one
    // person is one key whether they captured here at a seat or, from S6b, joined.
    let drew = match owner {
        crate::persona_store::Owner::Persona(pk) => {
            crate::hosted_server::verified_npub(Some(pk)).map_or(Drew::Anonymous, |n| Drew::Key(AuthorKey::Npub(n)))
        }
        crate::persona_store::Owner::SignedOut | crate::persona_store::Owner::Install => Drew::Anonymous,
    };
    let ancestors = parent.map(|p| world.plan_tables.ancestors_for_child(p)).unwrap_or_default();
    // The mark is not in the design hash, so the hash, and the rows' size, are known before the key is made.
    let design_hash = crate::plan_wash::design_hash(plan);
    if !world.plan_tables.fits_capture(&design_hash, &drew, &ancestors) {
        log::warn!("plan tables: full; this capture is not marked");
        return None;
    }
    match crate::plan_mark::mark_plan(plan, root, owner) {
        Ok(minted) => Some(Prepared { design_hash, drew, mark: minted.mark, ancestors }),
        Err(e) => {
            log::warn!("plan marks: no mark for this capture: {e:?}");
            None
        }
    }
}

/// The stores a local seat captures as: the signed-in persona is seat 0's; every other seat is signed out.
#[cfg(not(target_arch = "wasm32"))]
pub fn seat_owner(seat: usize) -> crate::persona_store::Owner {
    if seat == 0 { crate::persona_store::Stores::current().owner } else { crate::persona_store::Owner::SignedOut }
}

/// Spec 24 Phase 5 with S11 — commit a pending capture for a local seat as `plan::commit_capture_with_paper`
/// does, marking it first ([`prepare_capture`]) and writing its rows only once the Plan is in the bag. A
/// joined client's world (role `Off`) marks nothing and writes no row (S6b). A capture whose Plan would not
/// fit is never marked.
#[cfg(not(target_arch = "wasm32"))]
pub fn commit_capture(
    world: &mut World,
    inventory: &mut crate::inventory::Inventory,
    pending: &mut crate::plan::PendingCapture,
    parent: Option<&PlanData>,
    consume_paper: bool,
    root: &std::path::Path,
    owner: crate::persona_store::Owner,
) -> crate::plan::CommitResult {
    let parent = parent.filter(|_| pending.mark_as_derivative);
    let prepared = crate::plan_mint::plan_fits(inventory)
        .then(|| prepare_capture(world, &mut pending.candidate.data, parent, root, owner))
        .flatten();
    let result = crate::plan::commit_capture_with_paper(world, inventory, pending, parent, consume_paper);
    if let Some(prepared) = prepared.filter(|_| result.plan_inserted) {
        world.plan_tables.record(prepared);
    }
    // Decision 8 — an own capture enters the capturing persona's folio (nothing signed out; a joined
    // client's capture, in a world that keeps no tables, is S6b's).
    if result.plan_inserted && world.plan_keep.role() != KeepRole::Off {
        let plan = &result.committed_plan;
        crate::folio::record(root, owner, crate::folio::entry_for(plan, plan.mark, &world.plan_tables));
    }
    result
}

