//! Tier 3 S9-6 — a Great Work's garden: the Grown step (Spec W §3.4; plan §S9-6).
//!
//! **The rule.** `kinds` different living kinds over `cells` columns of the garden ring (the columns round the
//! footprint, out to the site's clear radius: 456 for the Lighthouse), **grown** since the step began. Counted by
//! growth events, never by a scan: a sapling becoming a tree ([`sapling_grows`] then [`tree_grew`]) and a crop
//! reaching its last stage ([`grow_crop`], by the growth pass, bone meal or fertiliser, by hand, by a dispenser or
//! by a joiner's use). Nothing else is growth: exposed grass or water, spread, a placed leaf or log, a placed ripe
//! crop. A column is recorded once, with its first event: `(ring index, kind, top y, planter)` in
//! `SavedWork::grown` (at most 456). Attribution is by the column that grew (S9-6 carry-in): a canopy topping a ring
//! column counts wherever its trunk stands, and where two Works' rings overlap a column counts in each.
//!
//! **The planter is captured at planting.** An accepted planting of a sapling or a crop seed in a ring column of a
//! Work in its Grown step records `(cell, participant)` in `SavedWork::planted` (at most 512, a refusable append:
//! past it the planting is not recorded and its growth counts with no planter). A local seat's stamp is taken
//! before the item is taken ([`judge_planting`]); the commit after the write ([`commit_planting_local`]) records
//! under that stamp and records nothing when the sign-in changed in between (a planting is never refused, so the
//! re-check IS the commit). A joiner's planting records its verified persona ([`note_planted`]); a keyless joiner's
//! records nobody. Growth never resolves a seat: it takes the entry the planting left. A planting before the step,
//! or outside the ring, records nothing.
//!
//! **The set stays current.** The `World::set_block` funnel ([`cell_written`]) drops a `planted` entry on any write
//! to its cell except a later stage of the same crop family, and a `grown` column on ANY write to its top cell
//! (felling, decay, harvest, a hand-placed block of the same kind): a replacement never inherits a count or a
//! credit. Each entry has a runtime verified bit: a restore marks every entry unverified, and a ring chunk arriving
//! or leaving marks that column's entries unverified. [`beat`] re-reads up to [`RECHECK_BUDGET`] unverified entries
//! a beat, world-wide, round robin: one whose top no longer holds its kind in a grown form at its y is dropped (a
//! missing section of a present chunk column reads as air), else verified. The
//! step completes at the beat when no entry is unverified, every ring chunk column is loaded, and the set has at
//! least `kinds` kinds over at least `cells` columns (kind counts are kept as entries come and go). "Grew the
//! garden" (deed 3) goes to each planter with at least [`GREW_NEEDED`] columns in the set; then `grown` and
//! `planted` clear and the step advances.
//!
//! `planted` and `grown` are working figures: never shown, never sent, dropped at every boundary (`works::save`).

use std::collections::VecDeque;

use crate::block::{self, BlockId};
use crate::persona_bound::{self, Stamp};
use crate::places::state::Cell;
use crate::world::World;

use super::def::{StepDef, WorkDef};
use super::holder::WorkRef;
use super::keys;
use super::state::{SavedWork, WorkKey, MAX_DEEDS};

/// Deed kind 3: "Grew the garden" (plan §5).
pub const DEED_GREW: u8 = 3;
/// The counted columns a planter needs for "Grew the garden".
pub const GREW_NEEDED: usize = 4;
/// Unverified entries re-read a beat, world-wide (plan §S9-6, F13).
pub const RECHECK_BUDGET: usize = 64;

// ── The ring ─────────────────────────────────────────────────────────

/// `(half x, half z, radius)`: the footprint's half sides and the ring's width.
fn dims(def: &WorkDef) -> (i32, i32, i32) {
    (i32::from(def.footprint[0]) / 2, i32::from(def.footprint[1]) / 2, i32::from(def.site.clear_radius))
}

/// The chunk columns the site square round `stone` touches, x then z, by checked arithmetic: `None` when a bound
/// passes `i32` (S9-7 carry-in; `state::check_row` refuses such a stone, through `def::fits_world`).
fn ring_chunks(def: &WorkDef, stone: Cell) -> Option<(std::ops::RangeInclusive<i32>, std::ops::RangeInclusive<i32>)> {
    let (hx, hz, r) = dims(def);
    let (ex, ez) = (hx.checked_add(r)?, hz.checked_add(r)?);
    let xs = stone.0.checked_sub(ex)?.div_euclid(16)..=stone.0.checked_add(ex)?.div_euclid(16);
    let zs = stone.2.checked_sub(ez)?.div_euclid(16)..=stone.2.checked_add(ez)?.div_euclid(16);
    Some((xs, zs))
}

/// The ring's columns: the site square less the footprint (456 for the Lighthouse).
pub fn ring_len(def: &WorkDef) -> usize {
    let (hx, hz, r) = dims(def);
    let (sx, sz) = (2 * (hx + r) + 1, 2 * (hz + r) + 1);
    (sx * sz - (2 * hx + 1) * (2 * hz + 1)).max(0) as usize
}

/// The ring index of column `(x, z)` for a Work whose stone is at `stone`: rows by z, columns by x, the footprint
/// skipped. `None` outside the ring. No allocation.
pub fn ring_index(def: &WorkDef, stone: Cell, x: i32, z: i32) -> Option<u16> {
    // S9-6 carry-in — widened: a saved row may name any `i32` column (field 69's row check asks here), and
    // `i32::MIN - 0` or its `abs` must be a refusal, never an overflow.
    let (hx, hz, r) = dims(def);
    let (hx, hz, r) = (i64::from(hx), i64::from(hz), i64::from(r));
    let (dx, dz) = (i64::from(x) - i64::from(stone.0), i64::from(z) - i64::from(stone.2));
    if dx.abs() > hx + r || dz.abs() > hz + r || (dx.abs() <= hx && dz.abs() <= hz) {
        return None;
    }
    let (sx, ix) = (2 * (hx + r) + 1, 2 * hx + 1);
    let (row, col) = (dz + hz + r, dx + hx + r);
    let i = if row < r {
        row * sx + col
    } else if row <= r + 2 * hz {
        let within = if col < r { col } else { col - ix };
        r * sx + (row - r) * (sx - ix) + within
    } else {
        r * sx + (2 * hz + 1) * (sx - ix) + (row - r - 2 * hz - 1) * sx + col
    };
    u16::try_from(i).ok()
}

/// The column `(x, z)` of ring index `i` ([`ring_index`]'s inverse).
pub fn ring_column(def: &WorkDef, stone: Cell, i: u16) -> Option<(i32, i32)> {
    let (hx, hz, r) = dims(def);
    let (sx, ix) = (2 * (hx + r) + 1, 2 * hx + 1);
    let i = i32::from(i);
    let top = r * sx;
    let middle = (2 * hz + 1) * (sx - ix);
    let (row, col) = if i < top {
        (i / sx, i % sx)
    } else if i < top + middle {
        let j = i - top;
        let k = j % (sx - ix);
        (r + j / (sx - ix), if k < r { k } else { k + ix })
    } else {
        let j = i - top - middle;
        (r + 2 * hz + 1 + j / sx, j % sx)
    };
    if row > 2 * (hz + r) {
        return None;
    }
    Some((stone.0.checked_add(col - hx - r)?, stone.2.checked_add(row - hz - r)?))
}

/// Is `w` in its Grown step? `(kinds, cells)` when it is.
pub fn in_grown(def: &WorkDef, w: &SavedWork) -> Option<(u8, u16)> {
    if !w.under_way() {
        return None;
    }
    match def.stages.get(usize::from(w.stage))?.steps.get(usize::from(w.step))? {
        StepDef::Grown { kinds, cells } => Some((*kinds, *cells)),
        _ => None,
    }
}

/// Is `b` a planting (a sapling, or a crop that still has a stage to grow)?
pub fn is_planting(b: BlockId) -> bool {
    block::is_sapling_block(b) || crate::growth::next_stage(b).is_some()
}

/// Is `now` a later stage of the crop `was` (its growth, bone meal or fertiliser)?
fn later_stage(was: BlockId, now: BlockId) -> bool {
    let mut b = was;
    while let Some(n) = crate::growth::next_stage(b) {
        if n == now {
            return true;
        }
        b = n;
    }
    false
}

/// A ripe crop: a crop with no stage after it.
fn is_ripe(b: BlockId) -> bool {
    crate::growth::is_crop(b) && crate::growth::next_stage(b).is_none()
}

/// A counted column's top in its grown form (S9-6 carry-in): a ripe crop, or a tree's log or leaf. The recheck asks
/// this beside the kind, so an immature crop of the same family in a counted cell is no grown column.
pub fn is_grown_form(b: BlockId) -> bool {
    is_ripe(b) || crate::bloom::kinds::is_tree_part(b)
}

fn work_ref(w: &SavedWork) -> WorkRef {
    WorkRef { place: w.place, incarnation: w.incarnation, id: w.id }
}

// ── The runtime index ────────────────────────────────────────────────

/// One Work's kind counts (kept as entries come and go, so the completion check reads two numbers).
#[derive(Clone, Debug)]
struct Tally {
    by_kind: Box<[u16; 256]>,
    distinct: u16,
    columns: u16,
}

impl Default for Tally {
    fn default() -> Self {
        Self { by_kind: Box::new([0; 256]), distinct: 0, columns: 0 }
    }
}

impl Tally {
    fn add(&mut self, kind: u8) {
        let n = &mut self.by_kind[usize::from(kind)];
        if *n == 0 {
            self.distinct += 1;
        }
        *n += 1;
        self.columns += 1;
    }

    fn sub(&mut self, kind: u8) {
        let n = &mut self.by_kind[usize::from(kind)];
        if *n == 0 {
            return;
        }
        *n -= 1;
        if *n == 0 {
            self.distinct -= 1;
        }
        self.columns -= 1;
    }
}

/// The garden's runtime index (in `World::works_cells`, rebuilt with the Build index by `works::build::reindex`):
/// the Works in their Grown step, the top cell of each counted column and each planted cell (the funnel's O(1)
/// lookups), the ring's chunk columns (the chunk hook's), the verified bits and the recheck queue. Never saved.
#[derive(Clone, Debug, Default)]
pub struct GardenIndex {
    works: Vec<WorkRef>,
    /// Every Work whose counted column has this top (two Works' rings may overlap: S9-6 carry-in).
    tops: ahash::AHashMap<Cell, Vec<(WorkRef, u16)>>,
    /// Every Work with a planted entry at this cell.
    planted: ahash::AHashMap<Cell, Vec<WorkRef>>,
    columns: ahash::AHashMap<(i32, i32), Vec<WorkRef>>,
    tallies: ahash::AHashMap<WorkRef, Tally>,
    unverified: ahash::AHashSet<(WorkRef, u16)>,
    queue: VecDeque<(WorkRef, u16)>,
    /// Entries the last beat re-read, world-wide (a test reads it; never shown).
    last_checks: usize,
}

impl GardenIndex {
    /// No Work in its Grown step.
    pub fn is_empty(&self) -> bool {
        self.works.is_empty()
    }

    /// Unverified entries the last beat re-read, world-wide.
    pub fn last_checks(&self) -> usize {
        self.last_checks
    }

    /// Unverified entries of `work` now.
    pub fn unverified_of(&self, work: WorkRef) -> usize {
        self.unverified.iter().filter(|(w, _)| *w == work).count()
    }

    fn mark(&mut self, work: WorkRef, i: u16) {
        if self.unverified.insert((work, i)) {
            self.queue.push_back((work, i));
        }
    }
}

/// The ring column's top cell for entry `g` of a Work at `stone`.
fn top_of(def: &WorkDef, stone: Cell, g: &(u16, u8, i16, Option<WorkKey>)) -> Option<Cell> {
    ring_column(def, stone, g.0).map(|(x, z)| (x, i32::from(g.2), z))
}

/// Rebuild the garden index from the rows (`works::build::reindex`, at every pick, step, removal and restore). A
/// Work the old index followed keeps its unverified entries; a Work it did not follow starts with every entry
/// unverified (only a restore brings one with entries).
pub fn reindex(world: &mut World, old: GardenIndex) {
    let mut idx = GardenIndex { last_checks: old.last_checks, ..GardenIndex::default() };
    for w in world.works.iter() {
        let Some(def) = super::def::work(w.id) else { continue };
        if in_grown(def, w).is_none() {
            continue;
        }
        let work = work_ref(w);
        idx.works.push(work);
        let known = old.works.contains(&work);
        let tally = idx.tallies.entry(work).or_default();
        for g in &w.grown {
            let Some(top) = top_of(def, w.stone, g) else { continue };
            idx.tops.entry(top).or_default().push((work, g.0));
            tally.add(g.1);
            if !known || old.unverified.contains(&(work, g.0)) {
                idx.unverified.insert((work, g.0));
            }
        }
        for (c, _) in &w.planted {
            idx.planted.entry(*c).or_default().push(work);
        }
        let Some((xs, zs)) = ring_chunks(def, w.stone) else { continue };
        for cx in xs {
            for cz in zs.clone() {
                idx.columns.entry((cx, cz)).or_default().push(work);
            }
        }
    }
    // The queue in the old order first, then the rest in a stable order.
    let mut queue: VecDeque<(WorkRef, u16)> = old.queue.into_iter().filter(|e| idx.unverified.contains(e)).collect();
    let mut rest: Vec<(WorkRef, u16)> = idx.unverified.iter().copied().filter(|e| !queue.contains(e)).collect();
    rest.sort();
    queue.extend(rest);
    idx.queue = queue;
    world.works_cells.garden = idx;
}

/// A restore: every entry of every Work in its Grown step is unverified (its blocks were not watched while saved).
pub fn invalidate_all(world: &mut World) {
    let entries: Vec<(WorkRef, u16)> = world
        .works
        .iter()
        .filter(|w| super::def::work(w.id).is_some_and(|d| in_grown(d, w).is_some()))
        .flat_map(|w| {
            let work = work_ref(w);
            w.grown.iter().map(move |g| (work, g.0))
        })
        .collect();
    for (work, i) in entries {
        world.works_cells.garden.mark(work, i);
    }
}

/// A chunk of column `(cx, cz)` arrived or left (from `works::build::volume_chunk_changed`): the entries of every
/// ring column in it are unverified. One lookup when no ring is there.
pub fn chunk_changed(world: &mut World, cx: i32, cz: i32) {
    let Some(list) = world.works_cells.garden.columns.get(&(cx, cz)) else { return };
    let list = list.clone();
    for work in list {
        let Some(at) = world.works.find(work.place, work.incarnation, work.id) else { continue };
        let Some(w) = world.works.get(at) else { continue };
        let Some(def) = super::def::work(w.id) else { continue };
        let hits: Vec<u16> = w
            .grown
            .iter()
            .filter(|g| ring_column(def, w.stone, g.0).is_some_and(|(x, z)| x.div_euclid(16) == cx && z.div_euclid(16) == cz))
            .map(|g| g.0)
            .collect();
        for i in hits {
            world.works_cells.garden.mark(work, i);
        }
    }
}

// ── The funnel ───────────────────────────────────────────────────────

/// `World::set_block` wrote `now` over `was` at `cell` (any write, whatever the block): every counted column whose
/// top is `cell` is dropped (each Work's whose ring holds it), and every planted entry at `cell` is dropped unless
/// `now` is a later stage of the same crop. Two lookups; an empty index asks nothing.
pub fn cell_written(world: &mut World, cell: Cell, was: BlockId, now: BlockId) {
    let g = &world.works_cells.garden;
    if g.is_empty() {
        return;
    }
    if let Some(list) = g.tops.get(&cell).cloned() {
        for (work, i) in list {
            drop_grown(world, work, i);
        }
    }
    if !later_stage(was, now)
        && let Some(list) = world.works_cells.garden.planted.get(&cell).cloned()
    {
        for work in list {
            take_planted(world, work, cell);
        }
    }
}

/// Take `work`'s planted entry at `cell` out of its row (and the index): its planter, if there was one.
fn take_planted(world: &mut World, work: WorkRef, cell: Cell) -> Option<WorkKey> {
    let idx = &mut world.works_cells.garden.planted;
    if let Some(list) = idx.get_mut(&cell) {
        list.retain(|w| *w != work);
        if list.is_empty() {
            idx.remove(&cell);
        }
    }
    let at = world.works.find(work.place, work.incarnation, work.id)?;
    let key = world.works.get(at)?.planted.iter().find(|(c, _)| *c == cell).map(|(_, k)| k.clone())?;
    world.works.grow(at, |w| w.planted.retain(|(c, _)| *c != cell));
    Some(key)
}

/// Drop counted column `i` of `work` (the row, its top, its tally and its verified bit).
fn drop_grown(world: &mut World, work: WorkRef, i: u16) {
    let Some(at) = world.works.find(work.place, work.incarnation, work.id) else { return };
    let Some(w) = world.works.get(at) else { return };
    let Some(def) = super::def::work(w.id) else { return };
    let Some(g) = w.grown.iter().find(|g| g.0 == i).cloned() else { return };
    let idx = &mut world.works_cells.garden;
    if let Some(top) = top_of(def, w.stone, &g)
        && let Some(list) = idx.tops.get_mut(&top)
    {
        list.retain(|e| *e != (work, i));
        if list.is_empty() {
            idx.tops.remove(&top);
        }
    }
    if let Some(t) = idx.tallies.get_mut(&work) {
        t.sub(g.1);
    }
    idx.unverified.remove(&(work, i));
    world.works.grow(at, |w| w.grown.retain(|e| e.0 != i));
}

// ── Plantings ────────────────────────────────────────────────────────

/// Every Work in its Grown step whose ring holds column `(x, z)`, as of `tick`: its row and ring index (S9-6
/// carry-in: two Works' rings may overlap, and a column that grew counts for each). Empty when none; no allocation
/// then.
fn growing_at(world: &World, x: i32, z: i32, tick: Option<u64>) -> Vec<(usize, u16)> {
    if world.works_cells.garden.is_empty() {
        return Vec::new();
    }
    let col = (x.div_euclid(16), z.div_euclid(16));
    let Some(list) = world.works_cells.garden.columns.get(&col) else { return Vec::new() };
    list.iter().filter_map(|work| {
        let at = world.works.find(work.place, work.incarnation, work.id)?;
        let w = world.works.get(at)?;
        let def = super::def::work(w.id)?;
        in_grown(def, w)?;
        if tick.is_some_and(|t| t < w.step_started_tick) {
            return None;
        }
        ring_index(def, w.stone, x, z).map(|i| (at, i))
    })
    .collect()
}

/// A local planting's stamp, taken before the item is taken: the seat and its sign-in (one read).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlantJudged {
    pub seat: usize,
    pub stamp: Stamp,
}

/// The local planting arm's judge, BEFORE the item is taken: `None` when `placed` at `cell` is no planting in the
/// ring of a Work in its Grown step (nothing to record); else the seat's stamp (`Stamp::at`, one read), which
/// [`commit_planting_local`] records under.
pub fn judge_planting(world: &World, seat: usize, cell: Cell, placed: BlockId) -> Option<PlantJudged> {
    if !is_planting(placed) || growing_at(world, cell.0, cell.2, None).is_empty() {
        return None;
    }
    Some(PlantJudged { seat, stamp: Stamp::at(seat).0 })
}

const PLANT_WHAT: &str = "works::planted";

/// After the write of a judged local planting: inside the seat's commit under the judged stamp (a sign-in changed
/// since the judge records nothing: the planting stands and its growth counts with no planter), the participant
/// of the persona that commit hands (`keys::acting`, which binds an unbound home credit for a proven persona;
/// `owner` is read only then) goes into `planted`. True when recorded.
pub fn commit_planting_local(world: &mut World, judged: &PlantJudged, cell: Cell, placed: BlockId, tick: u64, owner: impl FnOnce() -> Option<String>) -> bool {
    let seat = judged.seat;
    persona_bound::commit_at(seat, judged.stamp, PLANT_WHAT, |persona| {
        let raw = keys::local(seat, persona);
        let owner = if matches!(raw, WorkKey::Npub(_)) { owner() } else { None };
        note_planted(world, cell, placed, &raw, true, owner.as_deref(), tick)
    })
    .unwrap_or_else(|_| {
        log::info!("works: a planting at {cell:?} was made under another sign-in; recorded with no planter");
        false
    })
}

/// An accepted planting of `placed` at `cell` by the raw key `raw` (a local seat's from [`commit_planting_local`],
/// or a joiner's verified persona, `keys::joiner`), made after the block is written: in a ring column of a Work in
/// its Grown step at or after the step began, `(cell, participant)` goes into that Work's `planted` (each such Work's,
/// where rings overlap; a refusable append; past the cap or the reserve it is not recorded, one log line). True when
/// recorded in at least one.
pub fn note_planted(world: &mut World, cell: Cell, placed: BlockId, raw: &WorkKey, local_seat: bool, owner: Option<&str>, tick: u64) -> bool {
    if !is_planting(placed) || world.get_block(cell.0, cell.1, cell.2) != placed {
        return false;
    }
    let mut any = false;
    for (at, _) in growing_at(world, cell.0, cell.2, Some(tick)) {
        any |= note_planted_in(world, at, cell, raw, local_seat, owner);
    }
    any
}

fn note_planted_in(world: &mut World, at: usize, cell: Cell, raw: &WorkKey, local_seat: bool, owner: Option<&str>) -> bool {
    let Some(who) = keys::acting(&mut world.works, at, raw, local_seat, owner) else { return false };
    let Some(w) = world.works.get(at) else { return false };
    let work = work_ref(w);
    if w.planted.iter().any(|(c, _)| *c == cell) {
        return false;
    }
    if world.works.append(at, |w| w.planted.push((cell, who))).is_err() {
        log::info!("works: a planting at {cell:?} was not recorded (the garden's record is full)");
        return false;
    }
    world.works_cells.garden.planted.entry(cell).or_default().push(work);
    true
}

// ── Growth ───────────────────────────────────────────────────────────

/// The planters a growing sapling leaves: each Work (growing at the sapling's column) that recorded its planting, with
/// its planter. Empty, and no allocation, when there is none.
pub type SaplingPlanters = Vec<(WorkRef, WorkKey)>;

/// Take the planted entry of each Work at `cell`, the planter in one Work's row and the index.
fn take_planters_at(world: &mut World, growing: &[(usize, u16)], cell: Cell) -> SaplingPlanters {
    let mut out = Vec::new();
    for &(at, _) in growing {
        let Some(w) = world.works.get(at) else { continue };
        let work = work_ref(w);
        if world.works_cells.garden.planted.get(&cell).is_some_and(|l| l.contains(&work))
            && let Some(key) = take_planted(world, work, cell)
        {
            out.push((work, key));
        }
    }
    out
}

/// A sapling at `cell` is about to grow (growth.rs, BEFORE the AIR write over it): take its planted entries, one per
/// Work in its Grown step at `tick` whose ring holds the cell. Pass the answer to [`tree_grew`].
pub fn sapling_grows(world: &mut World, cell: Cell, tick: u64) -> SaplingPlanters {
    let growing = growing_at(world, cell.0, cell.2, Some(tick));
    take_planters_at(world, &growing, cell)
}

/// A tree grew (growth.rs, after its loop): `written` is every cell it wrote, the sapling's included. Attribution is
/// by the column that grew (S9-6 carry-in): each column whose top cell is now one of this growth's log or leaf cells is
/// recorded, once, in every Work in its Grown step at `tick` whose ring holds it, wherever the trunk stands, with the
/// kind of that top and the planter that Work recorded for the sapling (`planters`, from [`sapling_grows`]; none when
/// it recorded none).
pub fn tree_grew(world: &mut World, written: &[Cell], planters: SaplingPlanters, tick: u64) {
    if world.works_cells.garden.is_empty() {
        return;
    }
    // The highest written cell of each column.
    let mut tops: Vec<Cell> = Vec::new();
    for &c in written {
        match tops.iter_mut().find(|t| t.0 == c.0 && t.2 == c.2) {
            Some(t) if t.1 < c.1 => *t = c,
            Some(_) => {}
            None => tops.push(c),
        }
    }
    tops.sort();
    for top in tops {
        let b = world.get_block(top.0, top.1, top.2);
        let Some(kind) = crate::bloom::kinds::living_kind(b) else { continue };
        let growing = growing_at(world, top.0, top.2, Some(tick));
        if growing.is_empty() {
            continue;
        }
        let ceiling = world.column_top_y(top.0, top.2);
        if (top.1 + 1..=ceiling).any(|y| world.get_block(top.0, y, top.2) != block::AIR) {
            continue;
        }
        for (at, _) in growing {
            let Some(work) = world.works.get(at).map(work_ref) else { continue };
            let planter = planters.iter().find(|(w, _)| *w == work).map(|(_, k)| k.clone());
            record(world, at, top, kind, planter);
        }
    }
}

/// Write crop stage `next` at `cell` (every crop-growth writer's one call: the growth pass, bone meal and fertiliser
/// by hand, a dispenser, a joiner's use). When `next` is ripe, for each Work in its Grown step at `tick` whose ring
/// holds `cell` (each, where rings overlap), that Work's planted entry is taken before the write and, after it, the
/// column is recorded with the crop's kind, the crop cell as its top and that planter.
pub fn grow_crop(world: &mut World, cell: Cell, next: BlockId, tick: u64) {
    let growing = if is_ripe(next) { growing_at(world, cell.0, cell.2, Some(tick)) } else { Vec::new() };
    let planters = take_planters_at(world, &growing, cell);
    world.set_block(cell.0, cell.1, cell.2, next);
    let Some(kind) = crate::bloom::kinds::living_kind(next) else { return };
    for (at, _) in growing {
        let Some(work) = world.works.get(at).map(work_ref) else { continue };
        let planter = planters.iter().find(|(w, _)| *w == work).map(|(_, k)| k.clone());
        record(world, at, cell, kind, planter);
    }
}

/// Record column `top` of row `at` with `kind` and `planter` (once per column; a refusable append, not recorded
/// past the cap or the reserve). Verified at once: it was just written.
fn record(world: &mut World, at: usize, top: Cell, kind: u8, planter: Option<WorkKey>) {
    let Some(w) = world.works.get(at) else { return };
    let Some(def) = super::def::work(w.id) else { return };
    let Some(i) = ring_index(def, w.stone, top.0, top.2) else { return };
    let Ok(y) = i16::try_from(top.1) else { return };
    if w.grown.iter().any(|g| g.0 == i) {
        return;
    }
    let work = work_ref(w);
    if world.works.append(at, |w| w.grown.push((i, kind, y, planter))).is_err() {
        log::info!("works: a grown column at {top:?} was not recorded (the garden's record is full)");
        return;
    }
    let idx = &mut world.works_cells.garden;
    idx.tops.entry(top).or_default().push((work, i));
    idx.tallies.entry(work).or_default().add(kind);
}

// ── The beat and the step's end ──────────────────────────────────────

/// Is every chunk column of `w`'s ring present? (A counted top's section need not be live: a save omits an empty
/// section, and the recheck reads a missing section of a present column as air. S9-6 carry-in.)
fn ring_loaded(world: &World, def: &WorkDef, w: &SavedWork) -> bool {
    let Some((xs, zs)) = ring_chunks(def, w.stone) else { return false };
    for cx in xs {
        for cz in zs.clone() {
            if !world.is_column_present_at(cx * 16, cz * 16) {
                return false;
            }
        }
    }
    true
}

/// One works beat for the garden (from the works phase): re-read up to [`RECHECK_BUDGET`] unverified entries
/// world-wide, round robin (an entry whose top does not hold its kind, in a grown form ([`is_grown_form`]), at its y
/// is dropped; one whose chunk column is not present waits at the back of the queue; a missing section of a present
/// column is air, so its entry is dropped: S9-6 carry-in, a save omits an empty section), then complete each Work in its Grown step with no unverified entry, its ring
/// loaded, and at least `kinds` kinds over at least `cells` columns.
pub fn beat(world: &mut World, tick: u64) {
    world.works_cells.garden.last_checks = 0;
    if world.works_cells.garden.is_empty() {
        return;
    }
    let mut checks = 0;
    let mut waiting: Vec<(WorkRef, u16)> = Vec::new();
    while checks < RECHECK_BUDGET {
        let Some((work, i)) = world.works_cells.garden.queue.pop_front() else { break };
        if !world.works_cells.garden.unverified.contains(&(work, i)) {
            continue;
        }
        checks += 1;
        let entry = world.works.find(work.place, work.incarnation, work.id).and_then(|at| {
            let w = world.works.get(at)?;
            let def = super::def::work(w.id)?;
            let g = w.grown.iter().find(|g| g.0 == i)?;
            Some((top_of(def, w.stone, g)?, g.1))
        });
        let Some((top, kind)) = entry else {
            world.works_cells.garden.unverified.remove(&(work, i));
            continue;
        };
        if world.get_chunk(top.0.div_euclid(16), top.1.div_euclid(16), top.2.div_euclid(16)).is_none() && !world.is_column_present_at(top.0, top.2) {
            waiting.push((work, i));
            continue;
        }
        let b = world.get_block(top.0, top.1, top.2);
        if crate::bloom::kinds::living_kind(b) == Some(kind) && is_grown_form(b) {
            world.works_cells.garden.unverified.remove(&(work, i));
        } else {
            drop_grown(world, work, i);
        }
    }
    world.works_cells.garden.queue.extend(waiting);
    world.works_cells.garden.last_checks = checks;
    let mut done = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        let Some(def) = super::def::work(w.id) else { continue };
        let Some((kinds, cells)) = in_grown(def, w) else { continue };
        let work = work_ref(w);
        let g = &world.works_cells.garden;
        let Some(t) = g.tallies.get(&work) else { continue };
        if t.distinct >= u16::from(kinds) && t.columns >= cells && g.unverified_of(work) == 0 && ring_loaded(world, def, w) {
            done.push(at);
        }
    }
    for at in done.into_iter().rev() {
        complete(world, at, tick);
    }
}

/// The Grown step of row `at` is done: "Grew the garden" (deed 3) for each planter's participant with at least
/// [`GREW_NEEDED`] columns in the set; `grown` and `planted` cleared; the step advances; a guest so named has lent
/// the place a hand.
pub fn complete(world: &mut World, at: usize, tick: u64) {
    let Some(w) = world.works.get(at).cloned() else { return };
    let Some(def) = super::def::work(w.id) else { return };
    let mut counts: Vec<(WorkKey, usize)> = Vec::new();
    for g in &w.grown {
        let Some(p) = g.3.as_ref().and_then(|k| keys::participant(&w, k)) else { continue };
        match counts.iter_mut().find(|(k, _)| *k == p) {
            Some((_, n)) => *n += 1,
            None => counts.push((p, 1)),
        }
    }
    let who: Vec<WorkKey> = counts.into_iter().filter(|(_, n)| *n >= GREW_NEEDED).map(|(k, _)| k).collect();
    let stage = w.stage;
    let day = super::build::place_day(world, &w);
    let written = who.clone();
    world.works.grow(at, |row| {
        for k in written {
            if row.deeds.len() < MAX_DEEDS && !row.deeds.contains(&(DEED_GREW, stage, k.clone())) {
                row.deeds.push((DEED_GREW, stage, k));
            }
        }
        row.grown.clear();
        row.planted.clear();
        super::build::advance(def, row);
        row.step_started_tick = tick;
        row.last_hand_day = day;
    });
    super::build::lent_a_hand(world, w.place, w.incarnation, &who);
    super::build::reindex(world);
}

/// The restore's line for S9-6 (`works::save::reconcile`): a planted entry whose resident cell holds no sapling and
/// no crop is dropped (a cell not resident is no evidence), and every counted column is marked unverified (after
/// the reindex, [`invalidate_all`]).
pub fn reconcile(world: &mut World) {
    let mut gone: Vec<(usize, Cell)> = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        for (c, _) in &w.planted {
            let (cx, cy, cz) = World::block_to_chunk(c.0, c.1, c.2);
            let b = world.get_block(c.0, c.1, c.2);
            if world.chunk_for_block_read(cx, cy, cz).is_some() && !(block::is_sapling_block(b) || crate::growth::is_crop(b)) {
                gone.push((at, *c));
            }
        }
    }
    for (at, cell) in gone {
        world.works.grow(at, |w| w.planted.retain(|(c, _)| *c != cell));
    }
}

/// The garden's view in the Cornerstone window: how many columns grown and kinds among them, of how many (numbers
/// about the Work, never about a person).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GardenView {
    pub columns: u16,
    pub cells: u16,
    pub kinds_now: u16,
    pub kinds: u8,
}

/// The Grown step's view of row `at`, if it is in that step.
pub fn view(world: &World, at: usize) -> Option<GardenView> {
    let w = world.works.get(at)?;
    let def = super::def::work(w.id)?;
    let (kinds, cells) = in_grown(def, w)?;
    let t = world.works_cells.garden.tallies.get(&work_ref(w));
    Some(GardenView { columns: t.map_or(0, |t| t.columns), cells, kinds_now: t.map_or(0, |t| t.distinct), kinds })
}
