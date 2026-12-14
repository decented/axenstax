//! Tier 3 S9-4 — a Great Work's stage builds and its Build step (Spec W §3.4, plan §S9-4).
//!
//! A stage with a Plan is raised in one Build step. It completes when the stage's Plan stands, cell for cell
//! (`plan::settles_as`), however its cells got there: a stage build the place's crew stamps, blocks laid by hand, or
//! both.
//!
//! - **The stage build** ([`start_stage_build`]): a member, from the Cornerstone window, starts the
//!   stage's bundled Plan at the stage's own anchor through `plan::start_quoted_build_for` with
//!   [`PlacementRule::Work`] (no flat check; a cell already laid as designed may stand). The anchor and the
//!   starter (`keys::acting`, the participant) are recorded in the row in the same call, and the crew is granted
//!   as for any member's build. The machine sweep stamps it like any other anchor; a resumed build uses the same
//!   sweep. A Work anchor ([`is_work_anchor`]) costs nothing for a cell that already stands as designed, at the
//!   quote, the live stamp and the restore together, and ends with no plaque, no design count and no keep binding
//!   ([`finish_stage_anchor`], the first line of `plan::complete_build`).
//! - **Stop** ([`stop`]) is the payer's only: the anchor's recorded starter must be the seat itself (a local seat's
//!   `AuthorKey::Local`), and the seat's participant the recorded `stage_starter`. It refunds the lock to that
//!   seat's bag and the caller spills what does not fit at the anchor. Every other end of
//!   a Work anchor (the stone broken in the first stage, a restore that drops the Work) spills the lock at the
//!   anchor and puts nothing in anyone's bag ([`cancel_and_spill`]: queued in field 69 and spilled by the next
//!   machine sweep, [`drain_spills`], so a save in between keeps it).
//! - **The Build step scan** ([`scan_beat`], from the works phase): a world-wide budget of [`SCAN_BUDGET`] cells a
//!   beat, round robin over the Works in a Build step with no live stage anchor. A pass completes the step only
//!   when it found every Build cell settled, the stage's `epoch` is the one the pass started with, and every chunk
//!   of the stage volume is loaded at the completing beat. Any write inside an active stage volume
//!   (`World::set_block` → [`cell_written`]) and any chunk of it arriving or leaving ([`volume_chunk_changed`])
//!   bumps the epoch. The index ([`CellIndex`]) is by chunk column, so both hooks are one lookup; it is runtime
//!   only and rebuilt ([`reindex`]) at every pick, step, removal and restore.
//! - **Laid** ([`note_laid`]): an accepted hand placement of a block that settles as the planned block of a Build
//!   cell of the current stage puts that cell in its placer's participant's `laid` entry; any later write to the
//!   cell takes it out again ([`cell_written`]). So an entry is the distinct cells that person laid and that still
//!   hold what they laid, up to `LAID_CAP` (a working figure never shown). At completion "Laid the <stage>" (deed 1)
//!   goes to every participant with 32 cells and to the stage's starter; `laid` and the starter are cleared and the
//!   step advances.

use std::sync::Arc;

use crate::block::{BlockId, BlockRegistry};
use crate::item::ItemStack;
use crate::persona_bound;
use crate::places::state::{Cell, PlaceKey};
use crate::plan::{self, BuildStartError, PlacementRule};
use crate::world::World;

use super::def::{StepDef, WorkDef};
use super::holder::{Holder, WorkRef};
use super::keys;
use super::pick::{Actor, ASLEEP_LINE, LOOK_AGAIN, SIGNED_IN_AGAIN};
use super::state::{SavedWork, WorkKey, LAID_CAP, MAX_DEEDS};

/// Build cells the scan reads a beat, world-wide (plan §S9-4, F13).
pub const SCAN_BUDGET: usize = 512;
/// Deed kind 1: "Laid the <stage>" (plan §5).
pub const DEED_LAID: u8 = 1;
/// The cells a person must lay by hand in one stage for "Laid the <stage>".
pub const LAID_NEEDED: u8 = LAID_CAP;
/// The generic refusal line of a start.
const COULD_NOT_BUILD: &str = "Couldn't build that here.";
/// Stop asked by anyone but the starter.
pub const ONLY_THE_STARTER: &str = "Only the one who started this build can stop it.";

// ── Which build, where ───────────────────────────────────────────────

/// The Build step under way in `w`, if its current step is one: the stage's definition index and Plan name.
pub fn current_build(def: &WorkDef, w: &SavedWork) -> Option<&'static str> {
    if !w.under_way() {
        return None;
    }
    let stage = def.stages.get(usize::from(w.stage))?;
    if !matches!(stage.steps.get(usize::from(w.step)), Some(StepDef::Build)) {
        return None;
    }
    let name = stage.plan.as_deref()?;
    super::def::STAGE_PLAN_SOURCES.iter().find(|(n, _)| *n == name).map(|(n, _)| *n)
}

/// Where the stage build's anchor stands for stage `stage` of a Work whose stone is at `stone`: the stage Plan's
/// `(0, 0, 0)` cell is at `stone + offset`, and a stamp writes one above its anchor (`plan::stamp_destination`).
pub fn stage_anchor_at(def: &WorkDef, stage: u8, stone: Cell) -> Option<Cell> {
    let o = def.stages.get(usize::from(stage))?.offset;
    Some((stone.0 + i32::from(o[0]), stone.1 + i32::from(o[1]) - 1, stone.2 + i32::from(o[2])))
}

/// The Work cells that are never Build cells (sockets, the lamp, the plaque), as world cells.
fn not_build_cells(def: &WorkDef, stone: Cell) -> Vec<Cell> {
    let at = |c: &[i16; 3]| (stone.0 + i32::from(c[0]), stone.1 + i32::from(c[1]), stone.2 + i32::from(c[2]));
    let mut out = vec![at(&def.lamp), at(&def.plaque)];
    for stage in &def.stages {
        for step in &stage.steps {
            if let StepDef::Keystones { sockets, .. } = step {
                out.extend(sockets.iter().map(at));
            }
        }
    }
    out
}

/// The Build cells of the stage under way in `w`: every cell of its stage Plan, where it stands, with its planned
/// block. A socket, the lamp and the plaque cell are never Build cells (they are AIR in every stage Plan,
/// `works_lint`; filtered here too), nor is a cell that holds a never-an-item block.
pub fn build_cells(def: &WorkDef, w: &SavedWork) -> Option<(plan::PlanData, Cell, Vec<(Cell, BlockId)>)> {
    let name = current_build(def, w)?;
    let data = super::def::stage_plan(name)?;
    let anchor = stage_anchor_at(def, w.stage, w.stone)?;
    let skip = not_build_cells(def, w.stone);
    let cells = plan::order_cells_for_build(&data.cells)
        .iter()
        .filter(|c| c.block_id != crate::block::AIR && !super::never_an_item(c.block_id))
        .map(|c| (plan::stamp_destination(anchor, c), c.block_id))
        .filter(|(at, _)| !skip.contains(at))
        .collect();
    Some((data, anchor, cells))
}

/// Is a Plan build at `pos` a Great Work's stage build (some Work row's `stage_anchor`, or one a sleeping world
/// carries back unread)? A field-69 lookup; the anchor's own record is an ordinary anchor.
pub fn is_work_anchor(world: &World, pos: Cell) -> bool {
    world.works.iter().any(|w| w.stage_anchor == Some(pos)) || world.works.carried_anchors().contains(&pos)
}

// ── The cell index and the scan ──────────────────────────────────────

/// One Work in a Build step, as the scan follows it.
#[derive(Clone, Debug)]
struct Scan {
    work: WorkRef,
    stage: u8,
    step: u8,
    /// The stage volume, inclusive.
    min: Cell,
    max: Cell,
    /// The Build cells in stamp order, and the same by cell.
    cells: Arc<Vec<(Cell, BlockId)>>,
    planned: Arc<ahash::AHashMap<Cell, BlockId>>,
    /// Bumped by every write inside the volume and every chunk of it arriving or leaving.
    epoch: u64,
    /// The epoch the pass under way started at.
    pass_epoch: u64,
    /// The next Build cell the pass reads.
    cursor: usize,
}

impl Scan {
    fn holds(&self, c: Cell) -> bool {
        (self.min.0..=self.max.0).contains(&c.0) && (self.min.1..=self.max.1).contains(&c.1) && (self.min.2..=self.max.2).contains(&c.2)
    }
}

/// The Works in a Build step, indexed by the chunk columns their stage volumes touch (`World::works_cells`). Runtime
/// only: rebuilt by [`reindex`] at every pick, step, removal and restore.
#[derive(Clone, Debug, Default)]
pub struct CellIndex {
    columns: ahash::AHashMap<(i32, i32), Vec<usize>>,
    scans: Vec<Scan>,
    next: usize,
    /// Build cells the last beat read (a test reads it; never shown).
    last_reads: usize,
    /// S9-5 — the cells no mover may write (`works::sockets::guarded_cells`): the sockets of a Work in its
    /// Keystones step, a Work's lamp and plaque cells while it is under way.
    guarded: ahash::AHashSet<Cell>,
    /// S9-6 — the garden's index (`works::garden::GardenIndex`): the Works in their Grown step.
    pub garden: super::garden::GardenIndex,
    /// Raised Aqueducts. Independent of the busy check for block writes.
    pub(super) irrigation: super::irrigation::Index,
}

impl CellIndex {
    /// The idle check every hook makes first: no Build step and no Grown step under way.
    pub fn is_empty(&self) -> bool {
        self.scans.is_empty() && self.garden.is_empty()
    }

    /// Empty (a world change).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Is `c` a cell no mover may write (`works::sockets::socket_refuses`)? One lookup.
    pub fn guards(&self, c: Cell) -> bool {
        !self.guarded.is_empty() && self.guarded.contains(&c)
    }

    /// Build cells the last scan beat read, world-wide.
    pub fn last_reads(&self) -> usize {
        self.last_reads
    }

    /// The epoch of the Work `work`'s Build step, if it is indexed.
    pub fn epoch(&self, work: WorkRef) -> Option<u64> {
        self.scans.iter().find(|s| s.work == work).map(|s| s.epoch)
    }

    /// The Build cell at `c` of an indexed stage, with its planned block and the Work.
    fn planned_at(&self, c: Cell) -> Option<(WorkRef, BlockId)> {
        let col = (c.0.div_euclid(16), c.2.div_euclid(16));
        self.columns.get(&col)?.iter().find_map(|&i| {
            let s = &self.scans[i];
            s.planned.get(&c).map(|&b| (s.work, b))
        })
    }
}

fn work_ref(w: &SavedWork) -> WorkRef {
    WorkRef { place: w.place, incarnation: w.incarnation, id: w.id }
}

/// Rebuild the cell index from the Works (a pick, a step, a removal, a restore). A Work still in the same Build
/// step keeps its scan state (its epoch, pass and cursor).
pub fn reindex(world: &mut World) {
    let old = std::mem::take(&mut world.works_cells.scans);
    let mut scans = Vec::new();
    for w in world.works.iter() {
        let Some(def) = super::def::work(w.id) else { continue };
        let Some((data, anchor, cells)) = build_cells(def, w) else { continue };
        let work = work_ref(w);
        if let Some(kept) = old.iter().find(|s| s.work == work && s.stage == w.stage && s.step == w.step) {
            scans.push(kept.clone());
            continue;
        }
        let min = (anchor.0, anchor.1 + 1, anchor.2);
        let max = (
            anchor.0 + i32::from(data.width) - 1,
            anchor.1 + i32::from(data.height),
            anchor.2 + i32::from(data.depth) - 1,
        );
        let planned = cells.iter().copied().collect();
        scans.push(Scan { work, stage: w.stage, step: w.step, min, max, cells: Arc::new(cells), planned: Arc::new(planned), epoch: 0, pass_epoch: 0, cursor: 0 });
    }
    let mut columns: ahash::AHashMap<(i32, i32), Vec<usize>> = ahash::AHashMap::new();
    for (i, s) in scans.iter().enumerate() {
        for cx in s.min.0.div_euclid(16)..=s.max.0.div_euclid(16) {
            for cz in s.min.2.div_euclid(16)..=s.max.2.div_euclid(16) {
                columns.entry((cx, cz)).or_default().push(i);
            }
        }
    }
    let (next, last_reads) = (world.works_cells.next, world.works_cells.last_reads);
    let guarded = super::sockets::guarded_cells(world);
    let garden = std::mem::take(&mut world.works_cells.garden);
    let irrigation = super::irrigation::Index::new(world);
    world.works_cells = CellIndex { columns, scans, next, last_reads, guarded, garden: Default::default(), irrigation };
    // S9-6 — and the garden's (a Work still in its Grown step keeps its verified bits).
    super::garden::reindex(world, garden);
    // S9-7 — and the halos of the raised Works (the gift), with their bucket index.
    super::raise::rebuild_halos(world);
}

/// `World::set_block` wrote `cell` (a real change): a stage volume that holds it starts its pass again, and a Build
/// cell's `laid` entry goes (whoever laid it no longer stands in it; a hand placement records its placer right after
/// this write, `note_laid`). One lookup.
pub fn cell_written(world: &mut World, cell: Cell) {
    let idx = &mut world.works_cells;
    let Some(list) = idx.columns.get(&(cell.0.div_euclid(16), cell.2.div_euclid(16))) else { return };
    let mut laid_in: Option<WorkRef> = None;
    for &i in list {
        let scan = &mut idx.scans[i];
        if scan.holds(cell) {
            scan.epoch = scan.epoch.wrapping_add(1);
            if scan.planned.contains_key(&cell) {
                laid_in = Some(scan.work);
            }
        }
    }
    if let Some(work) = laid_in {
        forget_laid(world, work, cell);
    }
}

/// Take `cell` out of the `laid` record of `work`'s row, if it is in it (an entry left with no cell goes).
fn forget_laid(world: &mut World, work: WorkRef, cell: Cell) {
    let Some(at) = world.works.find(work.place, work.incarnation, work.id) else { return };
    if !world.works.get(at).is_some_and(|w| w.laid.iter().any(|(_, cs)| cs.contains(&cell))) {
        return;
    }
    world.works.grow(at, |w| {
        for (_, cs) in &mut w.laid {
            cs.retain(|c| *c != cell);
        }
        w.laid.retain(|(_, cs)| !cs.is_empty());
    });
}

/// An awake restore's check of the Laid credit against the plan (fix round 2, recheck major; from
/// `works::save::reconcile`, after [`reindex`]): a credited Build cell of its Work's current stage whose loaded block
/// no longer settles as the planned one leaves its entry (an entry left with no cell goes). A
/// cell in a chunk that is not loaded keeps its credit. So a write a sleeping (`--no-lend`) world carried unseen
/// keeps no credit; the same block type laid again there does (a limit of the `--no-lend` bridge).
pub fn prune_laid(world: &mut World) {
    let mut gone: Vec<(usize, Vec<Cell>)> = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        if w.laid.is_empty() {
            continue;
        }
        let work = work_ref(w);
        let stale: Vec<Cell> = w
            .laid
            .iter()
            .flat_map(|(_, cs)| cs.iter().copied())
            .filter(|&c| match world.works_cells.planned_at(c) {
                Some((at_work, planned)) if at_work == work => {
                    world.get_chunk(c.0.div_euclid(16), c.1.div_euclid(16), c.2.div_euclid(16)).is_some()
                        && !plan::settles_as(world.get_block(c.0, c.1, c.2), planned)
                }
                _ => false,
            })
            .collect();
        if !stale.is_empty() {
            gone.push((at, stale));
        }
    }
    for (at, stale) in gone {
        world.works.grow(at, |w| {
            for (_, cs) in &mut w.laid {
                cs.retain(|c| !stale.contains(c));
            }
            w.laid.retain(|(_, cs)| !cs.is_empty());
        });
    }
}

/// A chunk of column `(cx, cz)` arrived or left (`insert_chunk`, `remove_chunk`, `evict_column`, a restore of the
/// column): every stage volume in it starts its pass again. One lookup.
pub fn volume_chunk_changed(world: &mut World, cx: i32, cz: i32) {
    // S9-6 — and a garden ring's entries in that column are unverified until re-read.
    super::garden::chunk_changed(world, cx, cz);
    let idx = &mut world.works_cells;
    let Some(list) = idx.columns.get(&(cx, cz)) else { return };
    for &i in list {
        idx.scans[i].epoch = idx.scans[i].epoch.wrapping_add(1);
    }
}

/// Is every chunk of the volume `min ..= max` live now?
fn volume_loaded(world: &World, min: Cell, max: Cell) -> bool {
    for cx in min.0.div_euclid(16)..=max.0.div_euclid(16) {
        for cy in min.1.div_euclid(16)..=max.1.div_euclid(16) {
            for cz in min.2.div_euclid(16)..=max.2.div_euclid(16) {
                if world.get_chunk(cx, cy, cz).is_none() {
                    return false;
                }
            }
        }
    }
    true
}

/// One scan beat (from the works phase): read at most [`SCAN_BUDGET`] Build cells world-wide, round robin, and
/// complete each Build step whose pass found every cell settled, at an unchanged epoch, with its volume loaded.
pub fn scan_beat(world: &mut World, tick: u64) {
    world.works_cells.last_reads = 0;
    let n = world.works_cells.scans.len();
    if n == 0 {
        return;
    }
    let mut budget = SCAN_BUDGET;
    let start = world.works_cells.next % n;
    world.works_cells.next = (start + 1) % n;
    let mut finished = Vec::new();
    for k in 0..n {
        if budget == 0 {
            break;
        }
        let i = (start + k) % n;
        let s = world.works_cells.scans[i].clone();
        // A live stage anchor is the crew's: the pass waits until it ends.
        let anchored = world.works.find(s.work.place, s.work.incarnation, s.work.id).and_then(|at| world.works.get(at)).is_none_or(|w| w.stage_anchor.is_some());
        if anchored {
            world.works_cells.scans[i].cursor = 0;
            continue;
        }
        let mut cursor = s.cursor;
        let pass_epoch = if cursor == 0 { s.epoch } else { s.pass_epoch };
        let mut broke = false;
        while budget > 0 && cursor < s.cells.len() {
            let (c, planned) = s.cells[cursor];
            budget -= 1;
            if !plan::settles_as(world.get_block(c.0, c.1, c.2), planned) {
                broke = true;
                break;
            }
            cursor += 1;
        }
        let scan = &mut world.works_cells.scans[i];
        scan.pass_epoch = pass_epoch;
        scan.cursor = if broke { 0 } else { cursor };
        if !broke && cursor >= s.cells.len() {
            scan.cursor = 0;
            if scan.epoch == pass_epoch && volume_loaded(world, s.min, s.max) {
                finished.push(s.work);
            }
        }
    }
    world.works_cells.last_reads = SCAN_BUDGET - budget;
    for work in finished {
        if let Some(at) = world.works.find(work.place, work.incarnation, work.id) {
            complete_step(world, at, tick);
        }
    }
}

/// Advance `w` past its current step (the next step of the stage, or the next stage's first).
pub(super) fn advance(def: &WorkDef, w: &mut SavedWork) {
    // S9-6 — the garden's working figures belong to one Grown step: whatever a row held before it is not "grown since
    // the step began", and nothing is kept after it.
    w.planted.clear();
    w.grown.clear();
    let steps = def.stages.get(usize::from(w.stage)).map_or(0, |s| s.steps.len());
    w.step = w.step.saturating_add(1);
    if usize::from(w.step) >= steps && usize::from(w.stage) + 1 < def.stages.len() {
        w.stage += 1;
        w.step = 0;
    }
}

/// The Build step of row `at` is done (the scan): "Laid the <stage>" for each participant with `laid >= 32` and for
/// the stage's starter, `laid` and the starter cleared, the step advanced; a guest named by a deed has lent the place
/// a hand (`standing::note_lent_a_hand`).
pub fn complete_step(world: &mut World, at: usize, tick: u64) {
    let Some(w) = world.works.get(at).cloned() else { return };
    let Some(def) = super::def::work(w.id) else { return };
    let mut who: Vec<WorkKey> = Vec::new();
    let named = w.laid.iter().filter(|(_, cells)| cells.len() >= usize::from(LAID_NEEDED)).map(|(k, _)| k).chain(w.stage_starter.iter());
    for k in named {
        if let Some(p) = keys::participant(&w, k)
            && !who.contains(&p)
        {
            who.push(p);
        }
    }
    let stage = w.stage;
    let day = place_day(world, &w);
    let written = who.clone();
    world.works.grow(at, |row| {
        for k in written {
            if row.deeds.len() < MAX_DEEDS && !row.deeds.contains(&(DEED_LAID, stage, k.clone())) {
                row.deeds.push((DEED_LAID, stage, k));
            }
        }
        row.laid.clear();
        row.stage_starter = None;
        row.stage_starter_proven = false;
        advance(def, row);
        row.step_started_tick = tick;
        // S9-5 — a step's villager hands count from the day it began (the first comes on the next alive day).
        row.last_hand_day = day;
    });
    lent_a_hand(world, w.place, w.incarnation, &who);
    reindex(world);
}

/// The day mark of `w`'s Place now (0 when the Place is gone): where a step's villager hands start counting.
pub(super) fn place_day(world: &World, w: &SavedWork) -> u32 {
    world.places.places.get(&w.place).filter(|p| p.incarnation == w.incarnation).map_or(0, |p| p.day_marked)
}

/// The guests among `who` have lent the place a hand (T §7.2, `DEED_LENT_A_HAND`). A `Home` or `Seat`
/// participant is the machine's own, never a guest row.
pub(super) fn lent_a_hand(world: &mut World, place: PlaceKey, incarnation: u32, who: &[WorkKey]) {
    let lived_day = world.use_record.lived_day();
    let names: Vec<(crate::authorship::AuthorKey, String)> = who
        .iter()
        .filter_map(|k| match k {
            WorkKey::Npub(n) => {
                let key = crate::authorship::AuthorKey::Npub(n.clone());
                let name = world.places.roster.name_of(&key).to_string();
                Some((key, name))
            }
            _ => None,
        })
        .collect();
    if let Some(p) = world.places.places.get_mut(&place).filter(|p| p.incarnation == incarnation) {
        for (key, name) in &names {
            crate::places::standing::note_lent_a_hand(p, key, name, lived_day);
        }
    }
}

// ── Laid ─────────────────────────────────────────────────────────────

/// Does a block `placed` at `cell` settle as the planned block of a Build cell of a current stage?
pub fn lays_a_build_cell(world: &World, cell: Cell, placed: BlockId) -> bool {
    !world.works_cells.is_empty() && world.works_cells.planned_at(cell).is_some_and(|(_, planned)| plan::settles_as(placed, planned))
}

/// An accepted hand placement of `placed` at `cell` by the raw key `raw` (`keys::local` fed by a proven persona,
/// or `keys::joiner`), made after the block is written: when it settles as a Build cell's planned block of the
/// current stage, the cell goes into the placer's participant's `laid` entry (`keys::acting`, which binds an unbound
/// home credit for a proven local persona). A cell is in one entry at most, the latest placer's (the write took it
/// out of any other, [`cell_written`]), so laying one cell again and again is one cell; an entry stops at
/// [`LAID_CAP`] cells. A new person's entry is a refusable append, counted as full from its first cell; nothing is
/// recorded when it does not fit. True when the cell was recorded.
pub fn note_laid(world: &mut World, cell: Cell, placed: BlockId, raw: &WorkKey, local_seat: bool, owner: Option<&str>) -> bool {
    if world.works_cells.is_empty() {
        return false;
    }
    let Some((work, planned)) = world.works_cells.planned_at(cell) else { return false };
    if !plan::settles_as(placed, planned) {
        return false;
    }
    let Some(at) = world.works.find(work.place, work.incarnation, work.id) else { return false };
    let Some(who) = keys::acting(&mut world.works, at, raw, local_seat, owner) else { return false };
    // The write that put the block there already took the cell out of every entry; a placement that wrote nothing
    // new (the same block over itself) may still find it in another's, which it leaves.
    let Some(row) = world.works.get(at) else { return false };
    if row.laid.iter().any(|(_, cs)| cs.contains(&cell)) {
        return false;
    }
    match row.laid.iter().position(|(k, _)| *k == who) {
        Some(i) if row.laid[i].1.len() < usize::from(LAID_CAP) => world.works.grow(at, |w| w.laid[i].1.push(cell)),
        Some(_) => false,
        None => world.works.append(at, |w| w.laid.push((who, vec![cell]))).is_ok(),
    }
}

/// The local placement arm's call (`game_loop`, right after a seat's accepted placement is written): on a world this
/// machine plays itself (never a joined client's, whose server records it), [`note_laid_local`] with the world's
/// saved owner read from `world_name`'s metadata only when the home credit could bind. True when recorded.
pub fn after_local_placement(world: &mut World, joined: bool, seat: usize, cell: Cell, placed: BlockId, world_name: &str) -> bool {
    if joined || world.works_cells.is_empty() {
        return false;
    }
    note_laid_local(world, seat, cell, placed, || super::pick::saved_owner(world_name))
}

/// What commit name a local Laid takes.
const LAID_WHAT: &str = "works::laid";

/// Inside the commit: seat `seat` as the persona the commit handed.
fn laid_as_seat(world: &mut World, seat: usize, persona: Option<[u8; 32]>, cell: Cell, placed: BlockId, owner: impl FnOnce() -> Option<String>) -> bool {
    let raw = keys::local(seat, persona);
    let owner = if matches!(raw, WorkKey::Npub(_)) { owner() } else { None };
    note_laid(world, cell, placed, &raw, true, owner.as_deref())
}

/// [`note_laid`] for local seat `seat`'s accepted placement: the persona is the one a `persona_bound` commit hands
/// (one read, `Stamp::at`, then the commit under it), never a separate read, so an offline cached or unproven
/// sign-in is the home credit here. `owner` (the world's saved owner as an npub) is read only when the home credit
/// could bind.
pub fn note_laid_local(world: &mut World, seat: usize, cell: Cell, placed: BlockId, owner: impl FnOnce() -> Option<String>) -> bool {
    if !lays_a_build_cell(world, cell, placed) {
        return false;
    }
    let (stamp, _) = persona_bound::Stamp::at(seat);
    persona_bound::commit_at(seat, stamp, LAID_WHAT, |persona| laid_as_seat(world, seat, persona, cell, placed, owner)).unwrap_or(false)
}

/// [`note_laid_local`] with seat 0 reading and committing on `publication` (`Stamp::at_on`, `commit_at_on`: the
/// native body of `Stamp::at` and `commit_at`); every other seat has no persona, as there.
#[cfg(not(target_arch = "wasm32"))]
pub fn note_laid_local_on(
    publication: &crate::signet::native_signer::Publication,
    world: &mut World,
    seat: usize,
    cell: Cell,
    placed: BlockId,
    owner: impl FnOnce() -> Option<String>,
) -> bool {
    if !lays_a_build_cell(world, cell, placed) {
        return false;
    }
    if seat != 0 {
        return laid_as_seat(world, seat, None, cell, placed, owner);
    }
    let (stamp, _) = persona_bound::Stamp::at_on(publication, seat);
    persona_bound::commit_at_on(publication, stamp, LAID_WHAT, |persona| laid_as_seat(world, seat, persona, cell, placed, owner)).unwrap_or(false)
}

// ── Starting a stage build ───────────────────────────────────────────

/// Why a stage build was not started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartRefusal {
    /// A `--no-lend` process.
    Asleep,
    /// No Work at the stone now, or it changed since the window opened.
    LookAgain,
    /// The Work's step under way is no Build step.
    NotNow,
    /// The stage is already being built.
    UnderWay,
    /// The seat is not one of the place's people.
    NotAMember,
    /// Seat 0's sign-in changed since the window opened.
    SignedIn,
    /// The starter could not be recorded beside the anchor (the authorship key table is full): nothing is taken,
    /// since nobody could Stop the build (fix round 2).
    Unrecorded,
    /// The Plan build refused (placement, materials, the price changed).
    Start(BuildStartError),
}

impl StartRefusal {
    /// The line the window shows.
    pub fn line(&self) -> &'static str {
        match self {
            StartRefusal::Asleep => ASLEEP_LINE,
            StartRefusal::LookAgain => LOOK_AGAIN,
            StartRefusal::NotNow => "There is nothing to build for this Work now.",
            StartRefusal::UnderWay => "This stage is already being built.",
            StartRefusal::NotAMember => "Only people of this place can start a stage. To join them, help here in different ways: build, plant, fill the shelf or share a Feast.",
            StartRefusal::SignedIn => SIGNED_IN_AGAIN,
            StartRefusal::Unrecorded => COULD_NOT_BUILD,
            StartRefusal::Start(BuildStartError::Placement(check)) => plan::placement_check_message(*check),
            StartRefusal::Start(BuildStartError::MissingMaterials(..)) => "You don't have the blocks for it yet.",
            StartRefusal::Start(BuildStartError::PriceChanged(_)) => "The price has changed. Look again.",
            StartRefusal::Start(e) => e.keep_words().unwrap_or(COULD_NOT_BUILD),
        }
    }
}

/// What a stage build is started with.
#[derive(Clone, Debug)]
pub struct StageStart<'a> {
    /// The Foundation Stone's cell.
    pub stone: Cell,
    /// "survival" or "creative".
    pub mode: &'a str,
    /// The quote the window showed (`stage_quote`).
    pub quoted: &'a [(BlockId, u32)],
    /// Every local body's block position (none may stand inside the stage).
    pub positions: &'a [(i32, i32, i32)],
    /// The world's saved owner as an npub (for `keys::acting`).
    pub owner: Option<String>,
}

/// The row at `stone`, its definition, and the Build step's Plan and anchor, if a Build step is under way there.
fn build_here(world: &World, stone: Cell) -> Result<(usize, &'static WorkDef, plan::PlanData, Cell), StartRefusal> {
    let at = world.works.at_stone(stone).ok_or(StartRefusal::LookAgain)?;
    let w = world.works.get(at).ok_or(StartRefusal::LookAgain)?;
    let def = super::def::work(w.id).ok_or(StartRefusal::LookAgain)?;
    let (data, anchor, _) = build_cells(def, w).ok_or(StartRefusal::NotNow)?;
    Ok((at, def, data, anchor))
}

/// What the stage build at `stone` would lock now: the quote rows of its stage Plan under the Work rule (a cell
/// already laid as designed, or free here, costs nothing). `None` when no Build step is under way there.
pub fn stage_quote(world: &World, stone: Cell) -> Option<Vec<(BlockId, u32)>> {
    let (_, _, data, anchor) = build_here(world, stone).ok()?;
    Some(plan::quote_rows(&crate::places::paid_cells_for(world, &data, anchor, 0, PlacementRule::Work)))
}

/// Start the stage build of the Work at `s.stone` for `actor` (plan §S9-4), a local seat or a joiner: Works awake, a
/// Build step under way with no stage anchor, the actor one of the place's people; then `plan::start_quoted_build_for` with the
/// Work rule (the quote compared, the lock taken); then, in the same call, the anchor's starter and crew as for any
/// member's build, and `stage_anchor` and `stage_starter` (the participant, `keys::acting`) in the row.
pub fn start_stage_build(
    world: &mut World,
    registry: &BlockRegistry,
    actor: &Actor,
    inventory: &mut crate::inventory::Inventory,
    s: &StageStart<'_>,
) -> Result<Cell, StartRefusal> {
    if super::pick::asleep() {
        return Err(StartRefusal::Asleep);
    }
    let (at, _, data, anchor) = build_here(world, s.stone)?;
    let w = world.works.get(at).ok_or(StartRefusal::LookAgain)?;
    if w.stage_anchor.is_some() {
        return Err(StartRefusal::UnderWay);
    }
    let member = world
        .places
        .places
        .get(&w.place)
        .filter(|p| !p.removed() && p.incarnation == w.incarnation)
        .is_some_and(|p| crate::places::standing::is_member(p, Some(&actor.standing)));
    if !member {
        return Err(StartRefusal::NotAMember);
    }
    // The payer must be recordable before anything is taken, or no one could Stop the build (fix round 2).
    if !world.authors.can_record(&actor.standing) {
        return Err(StartRefusal::Unrecorded);
    }
    plan::start_quoted_build_for(world, registry, s.mode, data, 0, anchor, inventory, s.positions, s.quoted, PlacementRule::Work)
        .map_err(StartRefusal::Start)?;
    world.authors.set_starter(anchor, Some(&actor.standing));
    crate::places::crews::grant_after_start(world, anchor, Some(&actor.standing));
    let starter = keys::acting(&mut world.works, at, &actor.key, actor.at_home(), s.owner.as_deref());
    let proven = matches!(actor.key, WorkKey::Npub(_)) && starter.as_ref() == Some(&actor.key);
    world.works.grow(at, |row| {
        row.stage_anchor = Some(anchor);
        row.stage_starter = starter;
        row.stage_starter_proven = proven;
    });
    Ok(anchor)
}

/// What a local commit is named.
const START_WHAT: &str = "works::start_stage";
const STOP_WHAT: &str = "works::stop_stage";

/// The window's start for local seat `seat` (plan §3, F1, F2): inside `persona_bound::commit_at` under the holder's
/// stamp, the key from the binding that commit hands, the Work at the stone still the one the holder saw.
pub fn commit_start_local(
    world: &mut World,
    registry: &BlockRegistry,
    seat: usize,
    holder: &Holder,
    inventory: &mut crate::inventory::Inventory,
    s: &StageStart<'_>,
) -> Result<Cell, StartRefusal> {
    if s.stone != holder.stone {
        return Err(StartRefusal::LookAgain);
    }
    let Ok(seat8) = u8::try_from(seat) else { return Err(StartRefusal::LookAgain) };
    persona_bound::commit_at(seat, holder.stamp, START_WHAT, |persona| {
        if !holder.sees(world) {
            return Err(StartRefusal::LookAgain);
        }
        let actor = Actor { key: keys::local(seat, persona), standing: crate::authorship::AuthorKey::Local(seat8) };
        start_stage_build(world, registry, &actor, inventory, s)
    })
    .unwrap_or(Err(StartRefusal::SignedIn))
}

// ── Stop, and the other ends of a Work anchor ────────────────────────

/// Why a Stop was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopRefusal {
    /// No stage build at the stone (or the window is stale).
    LookAgain,
    /// The seat is not the starter's participant.
    NotTheStarter,
    /// Seat 0's sign-in changed since the window opened.
    SignedIn,
}

impl StopRefusal {
    pub const fn line(self) -> &'static str {
        match self {
            StopRefusal::LookAgain => LOOK_AGAIN,
            StopRefusal::NotTheStarter => ONLY_THE_STARTER,
            StopRefusal::SignedIn => SIGNED_IN_AGAIN,
        }
    }
}

/// The payer key of local seat `seat`: the anchor starter a local start records (`AuthorKey::Local(seat)`), so two
/// seats are two payers.
pub fn local_payer(seat: usize) -> Option<crate::authorship::AuthorKey> {
    u8::try_from(seat).ok().map(crate::authorship::AuthorKey::Local)
}

/// Is `payer` (the body's standing key: `AuthorKey::Local(seat)` for a local seat, a joiner's verified npub) with the
/// raw key `raw` the one who paid for the stage build of row `w` (fix round, review major 2)? Both must hold: the
/// anchor's recorded starter (`Authorship::starter`, saved beside the anchor) is `payer`, so the refund goes only
/// into the bag that paid, never another seat's that is also the home credit; and `raw`'s participant is the
/// recorded `stage_starter`, so another person later at the same seat is not the payer. When a proven persona
/// started it (`stage_starter_proven`, fix round 2), `raw` must be that persona itself, proven at the seat now: the
/// home credit bound to it is not (a signed-out occupant of seat 0). A sofa seat has no second record to match: the
/// anchor's starter names the seat itself, also on a build it started before it was a person of its own (the row then
/// says `Home`). A starter neither record holds (a carried home
/// credit, a handover's or a wash's copy) can stop nothing.
fn is_payer(world: &World, w: &SavedWork, payer: &crate::authorship::AuthorKey, raw: &WorkKey) -> bool {
    let Some(anchor) = w.stage_anchor else { return false };
    let Some(starter) = &w.stage_starter else { return false };
    if world.authors.starter(anchor) != Some(payer) {
        return false;
    }
    if w.stage_starter_proven {
        raw == starter
    } else if let WorkKey::Seat(seat) = raw {
        *payer == crate::authorship::AuthorKey::Local(*seat)
    } else {
        keys::participant(w, raw).as_ref() == Some(starter)
    }
}

/// May the body with standing key `payer` and raw key `raw` stop the stage build of the Work at `stone` (it paid for
/// it, [`is_payer`])? `None` when no stage build is under way there.
pub fn may_stop(world: &World, stone: Cell, payer: &crate::authorship::AuthorKey, raw: &WorkKey) -> Option<bool> {
    let w = world.works.get(world.works.at_stone(stone)?)?;
    w.stage_anchor?;
    Some(is_payer(world, w, payer, raw))
}

/// Stop the stage build of the Work at `stone` for the body with standing key `payer` and raw key `raw` (M3, fix
/// round major 2): only the one who paid ([`is_payer`]). The lock goes back into `inventory`, the payer's own bag
/// (`plan::cancel_build`); the anchor and what did not fit are returned for the caller to spill there
/// (`plan::spill_leftovers`). `stage_anchor` is cleared in the same call.
pub fn stop(
    world: &mut World,
    stone: Cell,
    payer: &crate::authorship::AuthorKey,
    raw: &WorkKey,
    inventory: &mut crate::inventory::Inventory,
) -> Result<(Cell, Vec<ItemStack>), StopRefusal> {
    let at = world.works.at_stone(stone).ok_or(StopRefusal::LookAgain)?;
    let w = world.works.get(at).ok_or(StopRefusal::LookAgain)?;
    let anchor = w.stage_anchor.ok_or(StopRefusal::LookAgain)?;
    if !is_payer(world, w, payer, raw) {
        return Err(StopRefusal::NotTheStarter);
    }
    let rest = plan::cancel_build(world, anchor, inventory);
    world.works.grow(at, |row| row.stage_anchor = None);
    Ok((anchor, rest))
}

/// The window's Stop for local seat `seat`, under the holder's stamp (the key from the commit's binding), into that
/// seat's own bag.
pub fn commit_stop_local(
    world: &mut World,
    seat: usize,
    holder: &Holder,
    inventory: &mut crate::inventory::Inventory,
) -> Result<(Cell, Vec<ItemStack>), StopRefusal> {
    let Some(payer) = local_payer(seat) else { return Err(StopRefusal::LookAgain) };
    persona_bound::commit_at(seat, holder.stamp, STOP_WHAT, |persona| {
        if !holder.sees(world) {
            return Err(StopRefusal::LookAgain);
        }
        stop(world, holder.stone, &payer, &keys::local(seat, persona), inventory)
    })
    .unwrap_or(Err(StopRefusal::SignedIn))
}

/// `plan::complete_build`'s first line: when `anchor` is a Great Work's stage anchor, end it here: the anchor, its
/// presettled cells, crew and author starter go, the row's `stage_anchor` is cleared, and the leftovers come back
/// for the caller to spill at the anchor. No plaque, no design count, no keep binding. The starter stays in field
/// 69 until the step completes. `None` for any other anchor.
pub fn finish_stage_anchor(world: &mut World, anchor: Cell) -> Option<plan::CompletedBuild> {
    if !is_work_anchor(world, anchor) {
        return None;
    }
    let data = world.construction_anchors.remove(&anchor)?;
    world.presettled.remove(&anchor);
    crate::places::crews::scrub(world, anchor);
    world.authors.clear_starter(anchor);
    clear_stage_anchor(world, anchor);
    let leftovers = data.locked_materials.into_iter().filter(|s| s.count > 0).collect();
    Some(plan::CompletedBuild { plaque: None, leftovers, recovered: Vec::new() })
}

fn clear_stage_anchor(world: &mut World, anchor: Cell) {
    let rows: Vec<usize> = (0..world.works.len()).filter(|&i| world.works.get(i).is_some_and(|w| w.stage_anchor == Some(anchor))).collect();
    for at in rows {
        world.works.grow(at, |w| w.stage_anchor = None);
    }
}

/// End a Work anchor with no bag (the stone broken in the first stage, a restore that drops its Work): the anchor,
/// presettled cells, crew and starter go, and the whole lock is queued to spill at the anchor ([`drain_spills`]).
/// Nothing goes into anyone's bag. The queue is part of field 69 (`Works::queue_spill`), so a save before the
/// sweep keeps the lock, and a reopened world spills it at its first sweep (S9-4 fix round, review blocker). The
/// callers remove the Work's row first, so the spill fits in the room the row gave back.
pub fn cancel_and_spill(world: &mut World, anchor: Cell) {
    world.presettled.remove(&anchor);
    crate::places::crews::scrub(world, anchor);
    world.authors.clear_starter(anchor);
    clear_stage_anchor(world, anchor);
    if let Some(data) = world.construction_anchors.remove(&anchor) {
        world.works.queue_spill(anchor, &data.locked_materials);
    }
}

/// Spill every queued lock at its anchor (the machine sweep, on every path, before it stamps). The queue leaves
/// field 69 as it is spilled, so each lock is spilled once.
pub fn drain_spills(world: &mut World, ecs: &mut hecs::World) {
    for spill in world.works.take_spills() {
        let mut stacks = Vec::new();
        for (b, mut n) in spill.lock {
            while n > 0 {
                let k = n.min(u32::from(u8::MAX));
                n -= k;
                stacks.push(ItemStack::new_block(b, k as u8));
            }
        }
        plan::spill_leftovers(ecs, spill.anchor, stacks);
    }
}

/// The restore's lines for S9-4 (`works::save::reconcile`): a `stage_anchor` with no construction anchor becomes
/// `None`; a construction anchor at the anchor of a Work the restore dropped (`dropped`) is cancelled and spilled.
pub fn reconcile(world: &mut World, dropped: &[Cell]) {
    for &anchor in dropped {
        if world.construction_anchors.contains_key(&anchor) && !is_work_anchor(world, anchor) {
            cancel_and_spill(world, anchor);
        }
    }
    let stale: Vec<Cell> = world.works.iter().filter_map(|w| w.stage_anchor).filter(|a| !world.construction_anchors.contains_key(a)).collect();
    for a in stale {
        clear_stage_anchor(world, a);
    }
}
