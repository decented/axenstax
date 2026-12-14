//! Tier 3 S9-2 — the Works in play (`World::works`) and the reservation that keeps field 69 under its cap
//! (plan §S9-2, B9).
//!
//! Each row holds a [`super::state::bound`]: its encoded size and everything it can still grow by without
//! asking. The table keeps `committed = 8 + Σ bound` and the invariant `committed <= MAX_WORKS_BYTES`, so the
//! encoded field (`8 + Σ encoded <= committed`) never passes the cap and the next load never drops it.
//! - A pick ([`Works::pick`]) asks for its whole reservation ([`super::state::ROW_RESERVE`]).
//! - A refusable append ([`Works::append`]: a `laid` key, a `planted` or `grown` entry, a thanks, a Ribbon)
//!   asks for its entry in its worst form, and is refused when it does not fit.
//! - Non-refusable growth ([`Works::grow`]: a setter, the anchor and starter, `home_as` and its rewrite, a
//!   deed, a raising, the finish) never asks: a Work under way already holds it. A write that would still pass
//!   the cap (only a misuse can) is not made, and logged.
//!
//! Each write encodes the one row it changed, never the whole field. `rev` is runtime only: a fresh value at
//! every write and at every restore (S9-3's windows compare it).

use super::state::{self, SavedWork, SavedWorks, MAX_WORKS_BYTES, TABLE_OVERHEAD};
use crate::places::state::PlaceKey;

/// The refusal of a pick with no room for its row and its reservation.
pub const NO_ROOM_FOR_A_WORK: &str = "This world has no room to record another Work.";
/// The refusal of a refusable append (a thanks, a Ribbon) that does not fit.
pub const NO_ROOM_AT_THE_PLAQUE: &str = "This plaque has no room for more.";

/// Why a pick or a write was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The cap has no room for it (bytes or, for a pick, the [`state::MAX_WORKS`] count).
    NoRoom,
    /// The row it would make is one the reader discards (`state::check_row`, a Work twice, a row moved onto
    /// another Work's identity). No gameplay caller makes one; refused rather than saved and lost (review M2).
    Invalid(&'static str),
}
pub use Refused::NoRoom;

#[derive(Clone, Debug)]
struct Row {
    work: SavedWork,
    rev: u32,
    bytes: u64,
    bound: u64,
}

/// The Works of a world in play. `carried` is a sleeping world's field as it loaded it (a `--no-lend` host,
/// written back unchanged).
#[derive(Clone, Debug)]
pub struct Works {
    rows: Vec<Row>,
    encoded: u64,
    committed: u64,
    next_rev: u32,
    pub(crate) carried: Option<Option<state::SavedWorksBlob>>,
    /// The stage anchors of a sleeping world's carried field (S9-4, `--no-lend`): read once at the restore, so a
    /// Work anchor is still known as one (`works::build::is_work_anchor`) and neither world copy stamps it.
    carried_anchors: Vec<crate::places::state::Cell>,
    /// The sockets of the carried field's Works in their Keystones step (S9-5, `--no-lend`): a Keystone placed into
    /// one is refused with the asleep line, so it never lands there with no setter.
    carried_sockets: Vec<crate::places::state::Cell>,
    /// The stage-build locks waiting for the next machine sweep to spill them at their anchors (S9-4 fix round):
    /// part of the field, counted in `encoded` and `committed` like a row.
    spills: Vec<state::SavedSpill>,
    /// Does this world stay on without its owner (W15)? The session's, never saved: only a Keep's or a dedicated server
    /// sets it ([`Works::set_always_on`]), so the same world opened anywhere else reads `false`.
    always_on: bool,
}

impl Default for Works {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            encoded: TABLE_OVERHEAD,
            committed: TABLE_OVERHEAD,
            next_rev: 1,
            carried: None,
            carried_anchors: Vec::new(),
            carried_sockets: Vec::new(),
            spills: Vec::new(),
            always_on: false,
        }
    }
}

impl Works {
    /// Empty (a world change). `rev` keeps counting, so no later row reuses a value a window still holds. Staying
    /// on without its owner is the server's, not the world's contents, and stays.
    pub fn clear(&mut self) {
        let (next_rev, always_on) = (self.next_rev, self.always_on);
        *self = Self { next_rev, always_on, ..Self::default() };
    }

    /// This world's server runs it without its owner: a Keep's or a dedicated one (`HostedServer::start_inner`).
    pub(crate) fn set_always_on(&mut self) {
        self.always_on = true;
    }

    /// Does this world stay on when its owner is away?
    pub const fn always_on(&self) -> bool {
        self.always_on
    }

    /// The stage anchors of the carried field (a sleeping world's), empty otherwise.
    pub fn carried_anchors(&self) -> &[crate::places::state::Cell] {
        &self.carried_anchors
    }

    /// The Keystones-step sockets of the carried field (a sleeping world's), empty otherwise.
    pub fn carried_sockets(&self) -> &[crate::places::state::Cell] {
        &self.carried_sockets
    }

    /// Record a sleeping world's carried field, its stage anchors (S9-4) and its open Keystones steps' sockets
    /// (S9-5): the field is decoded only to read them, and carried back byte for byte whatever it holds.
    pub(crate) fn carry(&mut self, blob: Option<state::SavedWorksBlob>) {
        let saved = blob.as_ref().and_then(|b| super::save::decode(b).ok());
        self.carried_anchors = saved.as_ref().map(|s| s.works.iter().filter_map(|w| w.stage_anchor).collect()).unwrap_or_default();
        self.carried_sockets = saved
            .as_ref()
            .map(|s| {
                s.works
                    .iter()
                    .filter_map(|w| super::def::work(w.id).filter(|d| super::sockets::in_keystones(d, w).is_some()).map(|d| super::sockets::socket_cells(d, w.stone)))
                    .flatten()
                    .collect()
            })
            .unwrap_or_default();
        self.carried = Some(blob);
    }

    /// The idle check every beat and hook makes first.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// The field's encoded size now (the blob's `rows.len()` once captured).
    pub fn encoded_bytes(&self) -> u64 {
        self.encoded
    }

    /// The encoded size plus every Work's unspent reservation: never past [`MAX_WORKS_BYTES`].
    pub fn committed_bytes(&self) -> u64 {
        self.committed
    }

    fn fresh_rev(&mut self) -> u32 {
        let rev = self.next_rev;
        self.next_rev = self.next_rev.wrapping_add(1).max(1);
        rev
    }

    fn row(&mut self, work: SavedWork) -> Row {
        let rev = self.fresh_rev();
        Row { bytes: state::encoded(&work), bound: state::bound(&work), work, rev }
    }

    /// The rows, in the order they were chosen.
    pub fn iter(&self) -> impl Iterator<Item = &SavedWork> {
        self.rows.iter().map(|r| &r.work)
    }

    /// Row `at`'s runtime revision.
    pub fn rev(&self, at: usize) -> Option<u32> {
        self.rows.get(at).map(|r| r.rev)
    }

    /// The row of Work `id` in the Place at `place` of incarnation `incarnation`. A row of an earlier Place at
    /// the same key is never this Place's (a later Place there has another incarnation).
    pub fn find(&self, place: PlaceKey, incarnation: u32, id: u8) -> Option<usize> {
        self.rows.iter().position(|r| r.work.place == place && r.work.incarnation == incarnation && r.work.id == id)
    }

    /// The row whose Foundation Stone stands at `cell`.
    pub fn at_stone(&self, cell: crate::places::state::Cell) -> Option<usize> {
        self.rows.iter().position(|r| r.work.stone == cell)
    }

    pub fn get(&self, at: usize) -> Option<&SavedWork> {
        self.rows.get(at).map(|r| &r.work)
    }

    /// Record a Work just chosen, with its whole reservation; refused when the field has no room for both or
    /// for one more Work, or when the reader would discard the row (`state::check_row`, the same Work of the same
    /// Place's incarnation twice).
    pub fn pick(&mut self, work: SavedWork) -> Result<usize, Refused> {
        state::check_row(&work).map_err(Refused::Invalid)?;
        if self.find(work.place, work.incarnation, work.id).is_some() {
            return Err(Refused::Invalid("a Work twice in one Place"));
        }
        if self.rows.len() >= state::MAX_WORKS {
            return Err(NoRoom);
        }
        let row = self.row(work);
        if self.committed.saturating_add(row.bound) > MAX_WORKS_BYTES {
            return Err(NoRoom);
        }
        self.encoded += row.bytes;
        self.committed += row.bound;
        self.rows.push(row);
        Ok(self.rows.len() - 1)
    }

    /// Apply `edit` to row `at` as a copy, and keep it when the reader would keep it (`state::check_row`, the
    /// same Work of the same Place's incarnation) and `fits(old, new bound)`.
    fn write(
        &mut self,
        at: usize,
        edit: impl FnOnce(&mut SavedWork),
        fits: impl FnOnce(u64, u64, u64) -> bool,
    ) -> Result<(), Refused> {
        let Some(old) = self.rows.get(at) else { return Err(Refused::Invalid("no such row")) };
        let (mut work, old_bytes, old_bound) = (old.work.clone(), old.bytes, old.bound);
        let identity = (work.place, work.incarnation, work.id);
        edit(&mut work);
        if (work.place, work.incarnation, work.id) != identity {
            return Err(Refused::Invalid("a row moved onto another Work"));
        }
        state::check_row(&work).map_err(Refused::Invalid)?;
        let (bytes, bound) = (state::encoded(&work), state::bound(&work));
        let committed = self.committed - old_bound + bound;
        if !fits(old_bound, bound, committed) {
            return Err(NoRoom);
        }
        self.encoded = self.encoded - old_bytes + bytes;
        self.committed = committed;
        let rev = self.fresh_rev();
        self.rows[at] = Row { work, rev, bytes, bound };
        Ok(())
    }

    /// A refusable append (or any write that may grow what the row holds): made only when it fits and the
    /// reader would keep it.
    pub fn append(&mut self, at: usize, edit: impl FnOnce(&mut SavedWork)) -> Result<(), Refused> {
        self.write(at, edit, |_, _, committed| committed <= MAX_WORKS_BYTES)
    }

    /// Non-refusable growth: drawn on the row's own reservation, never asked. A write that would take the
    /// field past the cap anyway (an append made through here, or a cap broken), or that makes a row the reader
    /// would discard (a key that is not an npub, review M2), is not made and is logged: no legal sequence reaches
    /// it (`no_write_sequence_takes_field_69_past_its_cap`, `the_table_refuses_a_write_the_reader_would_discard`).
    pub fn grow(&mut self, at: usize, edit: impl FnOnce(&mut SavedWork)) -> bool {
        match self.write(at, edit, |old, new, committed| new <= old || committed <= MAX_WORKS_BYTES) {
            Ok(()) => true,
            Err(e) => {
                log::error!("works: a write that should have fit its reservation was not recorded ({e:?})");
                false
            }
        }
    }

    /// Remove row `at` (a cancelled Work, a reconcile), releasing everything it held.
    pub fn remove(&mut self, at: usize) -> Option<SavedWork> {
        if at >= self.rows.len() {
            return None;
        }
        let row = self.rows.remove(at);
        self.encoded -= row.bytes;
        self.committed -= row.bound;
        Some(row.work)
    }

    /// Keep only the rows `keep` accepts; how many went.
    pub fn retain(&mut self, mut keep: impl FnMut(&SavedWork) -> bool) -> usize {
        let before = self.rows.len();
        let (mut encoded, mut committed) = (self.encoded, self.committed);
        self.rows.retain(|r| {
            let k = keep(&r.work);
            if !k {
                encoded -= r.bytes;
                committed -= r.bound;
            }
            k
        });
        (self.encoded, self.committed) = (encoded, committed);
        before - self.rows.len()
    }

    /// Install a decoded, validated field (a restore): every row gets a fresh `rev`; the waiting spills wait on.
    pub(crate) fn install(&mut self, saved: SavedWorks) {
        self.clear();
        for work in saved.works {
            let row = self.row(work);
            self.encoded += row.bytes;
            self.committed += row.bound;
            self.rows.push(row);
        }
        for spill in saved.spills {
            let bytes = state::spill_encoded(&spill);
            self.encoded += bytes;
            self.committed += bytes;
            self.spills.push(spill);
        }
    }

    /// Queue a stage build's lock to spill at `anchor` at the next machine sweep (S9-4 fix round): the stone
    /// broken, or a restore that dropped the Work. Block stacks only (a lock holds nothing else); the same kind is
    /// added up. Made right after the Work's row went, so it fits in the room that row gave back
    /// (only a Work under way has a stage build, its bound is at least [`state::ROW_RESERVE`], and
    /// [`state::SPILL_RESERVE`] is less); a spill that would still not fit (only a
    /// misuse can) or that the reader would discard is not made, and logged. True when queued.
    pub(crate) fn queue_spill(&mut self, anchor: crate::places::state::Cell, lock: &[crate::item::ItemStack]) -> bool {
        let mut kinds: std::collections::BTreeMap<crate::block::BlockId, u32> = std::collections::BTreeMap::new();
        for stack in lock.iter().filter(|s| s.count > 0) {
            match stack.item {
                crate::item::Item::Block(b) => {
                    let n = kinds.entry(b).or_default();
                    *n = n.saturating_add(u32::from(stack.count));
                }
                ref other => log::error!("works: a stage lock held a non-block item ({other:?}); it is not spilled"),
            }
        }
        if kinds.is_empty() {
            return false;
        }
        let spill = state::SavedSpill { anchor, lock: kinds.into_iter().collect() };
        let bytes = state::spill_encoded(&spill);
        if let Err(why) = state::check_spill(&spill) {
            log::error!("works: a stage lock at {anchor:?} could not be queued ({why})");
            return false;
        }
        if self.spills.len() >= state::MAX_SPILLS {
            log::error!("works: a stage lock at {anchor:?} found {} spills waiting and was not queued", self.spills.len());
            return false;
        }
        if self.committed.saturating_add(bytes) > MAX_WORKS_BYTES {
            log::error!("works: a stage lock at {anchor:?} did not fit the field and was not queued");
            return false;
        }
        self.encoded += bytes;
        self.committed += bytes;
        self.spills.push(spill);
        true
    }

    /// The waiting spills, taken (the machine sweep spills them).
    pub(crate) fn take_spills(&mut self) -> Vec<state::SavedSpill> {
        let spills = std::mem::take(&mut self.spills);
        let bytes: u64 = spills.iter().map(state::spill_encoded).sum();
        self.encoded -= bytes;
        self.committed -= bytes;
        spills
    }

    /// The waiting spills.
    pub fn spills(&self) -> &[state::SavedSpill] {
        &self.spills
    }

    /// Every row gets a fresh `rev` (a restore's end, a wash).
    pub(crate) fn refresh_revs(&mut self) {
        for at in 0..self.rows.len() {
            let rev = self.fresh_rev();
            self.rows[at].rev = rev;
        }
    }

    /// The rows as a field holds them.
    pub fn to_saved(&self) -> SavedWorks {
        SavedWorks { works: self.rows.iter().map(|r| r.work.clone()).collect(), spills: self.spills.clone() }
    }
}
