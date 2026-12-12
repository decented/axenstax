//! Tier 3 S3 step C3r (T §6.2, T §11.2, the review of C3c) — a Plan build stays item-conserving across any
//! cut save. Every restore presettles each build's remaining cells that already stand exactly as designed
//! (`plan::presettle_on_restore`, [D] (S3, review of C3c, 2026-11-19)): a paid one debits its unit from the
//! lock there and then, before any stamp, guard, edit or cancel can spend or return it; a save adds those
//! debits back for the cells still standing (`plan::anchor_for_save`), so the next restore derives them
//! again.
//!
//! The matrix runs on C4's real files: a session starts a row of planks across a Place's edge, stamps it
//! through the production machine phase (`GameServer::tick`, so completion, the plaque and the leftovers'
//! spill are the real ones), and has its next save cut after every chunk file and before `world.dat`; either
//! chunk the row spans is then left new or has its old file put back, and the dedicated server (with one
//! local seat, whose bag is saved and restored) opens the folder. For every combination of row, chunk ages,
//! replay mode and an action after the restore, the build runs to its end (or is cancelled) and the units are
//! counted from the reopened world, never from a test variable:
//!
//!   paid planks of the Plan standing + planks on the ground (the leftovers' spill) + planks in the seat's
//!   bag (a cancel's refund, and what the player mined) <= units locked at the start
//!
//! [D] (S3, review of C3r, 2026-11-19): counted from the actual bag and ground items after the reload, with
//! completion driven by `tick_construction`, and 24 rows that mine nothing named as such (`nothing stands to
//! mine`).

use glam::Vec3;

use super::free_provenance::{free_world, key, rungs};
use super::places_interrupted::{Rig, Site, SITES};
use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::entity::ItemEntity;
use crate::hosted_server::NoLendForTest;
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::places::free_here;
use crate::places::state::Cell;
use crate::player_slot::PlayerSlot;
use crate::plan::{self, CapturedCell, ConstructionAnchorData, PlanData};
use crate::save::{self, WorldsRootGuard, LEGACY_CUT_AFTER_CHUNKS};
use crate::test_harness::TestHost;
use crate::world::World;

const GUEST: AuthorKey = AuthorKey::Local(1);
const PLANK: BlockId = block::OAK_PLANKS;
const FLOOR_Y: i32 = 63;
const Y: i32 = 64;
const Z: i32 = 60;
const ELSEWHERE: [(i32, i32, i32); 1] = [(1000, 1000, 1000)];

// ── The rows ──────────────────────────────────────────────────────────

/// The two rows across the Place's edge, along x (stamp order is west to east, inside first).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    /// Two free cells inside, one paid outside, one plank locked. Stamped whole before the cut.
    OnePaid,
    /// Three free cells inside, two paid outside, two planks locked. Stamped up to the first paid cell before
    /// the cut, so a unit is still locked after the restore presettles the first (the plaque's centre cell is
    /// a free one in both rows).
    TwoPaid,
}

impl Row {
    fn free(self) -> i32 {
        match self {
            Row::OnePaid => 2,
            Row::TwoPaid => 3,
        }
    }
    fn paid(self) -> u32 {
        match self {
            Row::OnePaid => 1,
            Row::TwoPaid => 2,
        }
    }
    fn len(self) -> i32 {
        self.free() + self.paid() as i32
    }
    /// Cells the session stamps before the cut (two per tick).
    fn stamped_before_cut(self) -> usize {
        match self {
            Row::OnePaid => 3,
            Row::TwoPaid => 4,
        }
    }
    fn plan(self) -> PlanData {
        let mut p = PlanData::debug_3x3_stone();
        p.name = format!("{self:?} row");
        p.width = self.len() as u8;
        p.depth = 1;
        p.height = 1;
        p.cells = (0..self.len() as u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: PLANK, meta: 0 }).collect();
        p
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Age {
    New,
    Old,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Normal,
    NoLend,
    PlaceRemoved,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Nothing,
    /// Mine the first paid plank standing ahead of the cursor (none stands when the outside chunk is old).
    Mine,
    Cancel,
    /// One tick (two cells, short of the first paid cell), a whole save, and a second restore.
    SaveAndRestore,
    /// Mine as above, then a whole save and a second restore.
    MineSaveAndRestore,
}

#[derive(Clone, Copy, Debug)]
struct Case {
    row: Row,
    inside: Age,
    outside: Age,
    mode: Mode,
    action: Action,
}

impl Case {
    fn name(&self) -> String {
        let label = if matches!(self.action, Action::Mine | Action::MineSaveAndRestore) && self.outside == Age::Old {
            " [nothing stands to mine]"
        } else {
            ""
        };
        format!(
            "{:?} row, inside chunk {:?}, outside chunk {:?}, {:?} replay, then {:?}{label}",
            self.row, self.inside, self.outside, self.mode, self.action
        )
    }

    fn all() -> Vec<Case> {
        let mut out = Vec::new();
        for row in [Row::OnePaid, Row::TwoPaid] {
            for inside in [Age::New, Age::Old] {
                for outside in [Age::New, Age::Old] {
                    for mode in [Mode::Normal, Mode::NoLend, Mode::PlaceRemoved] {
                        for action in [Action::Nothing, Action::Mine, Action::Cancel, Action::SaveAndRestore, Action::MineSaveAndRestore] {
                            out.push(Case { row, inside, outside, mode, action });
                        }
                    }
                }
            }
        }
        out
    }
}

// ── Fixtures ──────────────────────────────────────────────────────────

/// The first x east of the Place where a plank is not free (the Place's edge, a chunk line), at row `Z`.
fn edge(h: &TestHost) -> i32 {
    (60..400).find(|&x| !free_here(&h.server.world, (x, Y, Z), PLANK)).expect("the Place ends somewhere")
}

fn chunk_of(c: Cell) -> (i32, i32, i32) {
    (c.0.div_euclid(16), c.1.div_euclid(16), c.2.div_euclid(16))
}

fn planks_in(inv: &Inventory) -> u32 {
    plan::inventory_block_count(inv, PLANK)
}

fn units(stacks: &[ItemStack]) -> u32 {
    stacks.iter().filter(|s| matches!(s.item, Item::Block(b) if b == PLANK)).map(|s| u32::from(s.count)).sum()
}

fn locked(w: &World, anchor: Cell) -> u32 {
    w.construction_anchors.get(&anchor).map_or(0, |d| units(&d.locked_materials))
}

fn state(w: &World, c: Cell) -> (BlockId, bool) {
    (w.get_block(c.0, c.1, c.2), w.is_free_cell(c.0, c.1, c.2))
}

fn paid_standing(w: &World, cells: &[Cell]) -> u32 {
    cells.iter().filter(|c| state(w, **c) == (PLANK, false)).count() as u32
}

/// Planks the seat's bag holds now.
fn bag(h: &TestHost) -> u32 {
    planks_in(&h.server.players[0].inventory)
}

/// Plank items lying on the ground (what a completion's spill put there).
fn ground(h: &TestHost) -> u32 {
    h.server
        .ecs
        .query::<&ItemEntity>()
        .iter()
        .filter_map(|(_, it)| match &it.stack.item {
            Item::Block(b) if *b == PLANK => Some(u32::from(it.stack.count)),
            _ => None,
        })
        .sum()
}

/// The player mines `c` by hand, as a break reads it (`break_drops::break_yield` with the cell's own bit, the
/// cell then cleared) and keeps what it yields in the seat's bag: returns the planks it yielded.
fn mine(h: &mut TestHost, c: Cell) -> u32 {
    let y = {
        let w = &h.server.world;
        crate::break_drops::break_yield(w, &h.server.registry, w.get_block(c.0, c.1, c.2), c, None, 0, &h.server.pop_keys(), w.is_free_cell(c.0, c.1, c.2))
    };
    h.server.world.set_block(c.0, c.1, c.2, y.replacement);
    h.server.world.set_placed(c.0, c.1, c.2, false);
    let yielded = units(&y.drops);
    for stack in y.drops {
        assert!(h.server.players[0].inventory.add_item(stack).is_none(), "the bag has room");
    }
    yielded
}

/// A dirt foundation under a one-deep row of `len` cells at `(x, FLOOR_Y, Z)`, air over it.
fn prepare(h: &mut TestHost, x: i32, len: i32) -> Cell {
    let w = &mut h.server.world;
    for dx in 0..len {
        w.set_block(x + dx, FLOOR_Y, Z, block::DIRT);
        w.set_block(x + dx, Y, Z, block::STONE);
        w.set_block(x + dx, Y, Z, block::AIR);
    }
    (x, FLOOR_Y, Z)
}

fn start(h: &mut TestHost, row: Row, anchor: Cell, n: u32) -> Inventory {
    start_plan(h, row.plan(), anchor, n)
}

fn start_plan(h: &mut TestHost, design: PlanData, anchor: Cell, n: u32) -> Inventory {
    let mut inv = Inventory::new();
    let _ = inv.add_item(ItemStack::new_block(PLANK, n as u8));
    let reg = crate::block::BlockRegistry::new();
    plan::start_build(&mut h.server.world, &reg, "survival", design, 0, anchor, &mut inv, &ELSEWHERE).expect("the start locks the paid cells");
    h.server.world.authors.set_starter(anchor, Some(&GUEST));
    inv
}

/// Run the machine phase, one tick at a time, until the build at `anchor` is gone (completed and its plaque
/// placed, its leftovers spilled): the production `tick_construction`.
fn run_to_completion(h: &mut TestHost, anchor: Cell, label: &str) -> Result<(), String> {
    h.server.simulates_block_machines = true;
    for _ in 0..200 {
        if !h.server.world.construction_anchors.contains_key(&anchor) {
            return Ok(());
        }
        h.tick(1);
    }
    Err(format!("{label}: the build never completed"))
}

/// Save the authority's world whole.
fn save_whole(h: &mut TestHost, label: &str) {
    h.server.try_save().unwrap_or_else(|e| panic!("{label}: a whole save: {e}"));
}

/// Construct a pre-journal save interrupted between the chunks and `world.dat`.
/// These worlds must still be readable after the upgrade.
fn save_cut(h: &mut TestHost, label: &str) {
    let total = h.server.world.persistable_chunks().filter(|(_, c)| !c.is_empty()).count();
    LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(total)));
    let cut = h.server.try_save().is_err();
    LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
    assert!(cut, "{label}: the save was cut after every chunk file");
}

/// The chunk file of `k` in the world folder `name`, and its bytes now (`None`: no file).
fn chunk_file(name: &str, k: (i32, i32, i32)) -> (std::path::PathBuf, Option<Vec<u8>>) {
    let path = save::world_dir(name).join("chunks").join(format!("{}_{}_{}.chunk", k.0, k.1, k.2));
    let bytes = std::fs::read(&path).ok();
    (path, bytes)
}

/// Put an old chunk file back over what a later save wrote (or remove the file the old save did not have).
fn put_back(old: &(std::path::PathBuf, Option<Vec<u8>>)) {
    match &old.1 {
        Some(bytes) => std::fs::write(&old.0, bytes).expect("the old chunk file written back"),
        None => std::fs::remove_file(&old.0).expect("the cut save wrote this chunk file"),
    }
}

/// The dedicated server opens the folder (no centre columns generated: the saved chunks are the world). The
/// pace is the meta's (these saves write none) and the rungs are set as the start set them; in the
/// `PlaceRemoved` mode the Place is then removed, so nothing is free.
fn reload(name: &str, mode: Mode, label: &str) -> TestHost {
    // One local seat, so the bag the save wrote is the bag counted afterwards.
    let mut server = crate::server::GameServer::new(1, name.to_string(), 42);
    server.initial_load_generating(false).unwrap_or_else(|e| panic!("{label}: the folder opens: {e}"));
    server.simulates_block_machines = true;
    let mut h = TestHost::adopt(server);
    h.server.world.pace = 2;
    rungs(&mut h, true);
    if mode == Mode::PlaceRemoved {
        h.server.world.places.remove_place(key(), 4);
    }
    h
}

// ── The matrix ────────────────────────────────────────────────────────

/// What one combination counted, from the reopened world: never a test variable.
#[derive(Debug, Default, PartialEq)]
struct Count {
    paid_standing: u32,
    /// Plank items lying on the ground at the end (the completion's spill, read from the ECS).
    ground: u32,
    /// Planks in the seat's bag at the end: what a cancel refunded and what the player mined, as the
    /// reopened inventory holds them.
    bag: u32,
    /// What a cancel could not fit in the bag (the caller of `cancel_build` spills it).
    rest: u32,
}

impl Count {
    fn total(&self) -> u32 {
        self.paid_standing + self.ground + self.bag + self.rest
    }
}

/// Run one combination; returns its count (or the first broken expectation).
fn run(i: usize, case: Case) -> Result<Count, String> {
    let label = case.name();
    let _root = WorldsRootGuard::new(&format!("c3r-matrix-{i}"));
    let row = case.row;

    // The session: start, a whole save, stamps through the machine phase, and the next save cut before
    // `world.dat`.
    let mut h = free_world();
    h.server.simulates_block_machines = true;
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let (inside, outside) = (chunk_of(cells[0]), chunk_of(cells[cells.len() - 1]));
    if cells.iter().any(|c| chunk_of(*c) != if c.0 < e { inside } else { outside }) || inside == outside {
        return Err(format!("{label}: the row does not span exactly two chunks at the edge"));
    }
    let bag_at_start = start(&mut h, row, anchor, row.paid());
    let start_units = locked(&h.server.world, anchor);
    if (start_units, planks_in(&bag_at_start)) != (row.paid(), 0) {
        return Err(format!("{label}: the start locked {start_units}, not the {} paid cells", row.paid()));
    }
    let name = h.server.world_name.clone();
    save_whole(&mut h, &label);
    let old = [chunk_file(&name, inside), chunk_file(&name, outside)];
    // The machine phase runs once in four server ticks, and stamps two cells a phase: two phases.
    h.tick(8);
    // A one-paid row completes in its second tick (its plaque takes the centre cell), as production does.
    let stamped = cells
        .iter()
        .filter(|c| matches!(h.server.world.get_block(c.0, c.1, c.2), b if b == PLANK || b == block::ARCHITECT_PLAQUE))
        .count();
    if stamped != row.stamped_before_cut() {
        return Err(format!("{label}: {stamped} cells stamped before the cut"));
    }
    save_cut(&mut h, &label);
    drop(h);
    if case.inside == Age::Old {
        put_back(&old[0]);
    }
    if case.outside == Age::Old {
        put_back(&old[1]);
    }

    // The replay.
    let _no_lend = (case.mode == Mode::NoLend).then(NoLendForTest::on);
    let mut h = reload(&name, case.mode, &label);
    let inside_free_now = free_here(&h.server.world, cells[0], PLANK);
    if inside_free_now != (case.mode == Mode::Normal) {
        return Err(format!("{label}: the inside cells are free now: {inside_free_now}"));
    }
    // What the cut left standing: the inside chunk's free planks (the plaque on the centre cell of a
    // one-paid row, which its second tick completed), and the outside chunk's first paid plank.
    for (j, c) in cells.iter().enumerate() {
        let want = if (j as i32) < row.free() {
            match (case.inside, row, j) {
                (Age::New, Row::OnePaid, 1) => (block::ARCHITECT_PLAQUE, false),
                (Age::New, _, _) => (PLANK, true),
                (Age::Old, _, _) => (block::AIR, false),
            }
        } else if j as i32 == row.free() && case.outside == Age::New {
            (PLANK, false)
        } else {
            (block::AIR, false)
        };
        if state(&h.server.world, *c) != want {
            return Err(format!("{label}: cell {j} after the reload is {:?}, not {want:?}", state(&h.server.world, *c)));
        }
    }
    let presettled_paid = u32::from(case.outside == Age::New);
    if locked(&h.server.world, anchor) != start_units - presettled_paid {
        return Err(format!("{label}: the lock after the restore is {}, not {}", locked(&h.server.world, anchor), start_units - presettled_paid));
    }
    if bag(&h) != 0 {
        return Err(format!("{label}: the bag holds {} planks after the reload", bag(&h)));
    }

    let mut count = Count::default();
    let first_paid = cells[row.free() as usize];
    let standing_paid = state(&h.server.world, first_paid) == (PLANK, false);
    if matches!(case.action, Action::Mine | Action::MineSaveAndRestore) {
        // The rows labelled "nothing stands to mine" have no paid plank to mine: they run as the matching
        // Nothing / SaveAndRestore case.
        if standing_paid != (case.outside == Age::New) {
            return Err(format!("{label}: a paid plank to mine exactly when the outside chunk is new"));
        }
        if standing_paid {
            let mined = mine(&mut h, first_paid);
            if mined != 1 || bag(&h) != 1 {
                return Err(format!("{label}: mining the paid plank yielded {mined}, and the bag holds {}", bag(&h)));
            }
        }
    }
    match case.action {
        Action::Cancel => {
            let rest = plan::cancel_build(&mut h.server.world, anchor, &mut h.server.players[0].inventory);
            count.rest = units(&rest);
            count.bag = bag(&h);
            count.paid_standing = paid_standing(&h.server.world, &cells);
            return Ok(count);
        }
        Action::SaveAndRestore | Action::MineSaveAndRestore => {
            if case.action == Action::SaveAndRestore {
                h.tick(4);
            }
            let before = locked(&h.server.world, anchor);
            save_whole(&mut h, &label);
            drop(h);
            h = reload(&name, case.mode, &label);
            if locked(&h.server.world, anchor) != before {
                return Err(format!("{label}: the lock after the second restore is {}, not the {before} it was before the save", locked(&h.server.world, anchor)));
            }
        }
        Action::Nothing | Action::Mine => {}
    }
    run_to_completion(&mut h, anchor, &label)?;
    count.paid_standing = paid_standing(&h.server.world, &cells);
    count.ground = ground(&h);
    count.bag = bag(&h);
    Ok(count)
}

/// [D] (S3, review of C3c, 2026-11-19) — the acceptance matrix: 2 rows x the inside chunk new or old x the
/// outside chunk new or old (the anchor and `world.dat` always old) x replay mode (normal, `--no-lend`, the
/// Place removed before the replay) x the action after the restore (nothing, mining a standing paid plank
/// ahead of the cursor, cancel, a whole save and a second restore before the cursor reaches it, or mining and
/// then that save and restore): 120 combinations. Each ends with at most the units locked at the start,
/// counted from the reopened world as paid planks standing, planks on the ground (the completion's spill)
/// and planks in the seat's bag (a cancel's refund, and what was mined, after the save's reload where there
/// was one). A case labelled "nothing stands to mine" has no paid plank to mine (asserted) and runs as the
/// matching Nothing / SaveAndRestore case.
///
/// [D] (S3, review of C3r, 2026-11-19): the stamps and the completion are the machine phase's
/// (`GameServer::tick`), the lock and the bag are read after each reload, and a combination that loses a unit
/// must be named in `ACCEPTED_LOSSES` with its reason; a unit made fails the test.
#[test]
fn every_cut_of_a_plan_row_across_a_place_edge_conserves_every_locked_unit() {
    let cases = Case::all();
    assert_eq!(cases.len(), 120);
    assert_eq!(cases.iter().filter(|c| c.name().ends_with("[nothing stands to mine]")).count(), 24, "24 rows mine nothing, and say so");
    let mut failures = Vec::new();
    let mut lost = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        match run(i, *case) {
            Ok(count) => {
                let start = case.row.paid();
                eprintln!("{}: {count:?} of {start}", case.name());
                if count.total() > start {
                    failures.push(format!("{}: {count:?} totals {}, more than the {start} locked at the start", case.name(), count.total()));
                } else if count.total() < start {
                    lost.push(format!("{}: {count:?} totals {}, of the {start} locked at the start", case.name(), count.total()));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    eprintln!("{} combination(s) lose a unit:\n{}", lost.len(), lost.join("\n"));
    assert!(failures.is_empty(), "{} of {} combinations broke:\n{}", failures.len(), cases.len(), failures.join("\n"));
    let unaccepted: Vec<_> = lost.iter().filter(|l| !ACCEPTED_LOSSES.iter().any(|(case, _)| l.starts_with(case))).collect();
    assert!(unaccepted.is_empty(), "a combination loses a unit and is not accepted:\n{}", unaccepted.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
}

/// The combinations that lose a unit, by case name, each with the reason it is accepted (a loss, never a
/// gain; §15). Empty when no combination loses one.
const ACCEPTED_LOSSES: &[(&str, &str)] = &[
    (
        "OnePaid row, inside chunk New, outside chunk Old, NoLend replay",
        "the session's completion put the plaque on the centre cell (free then); the replay, with nothing free now, stamps the centre PAID with the one unit and the completion's plaque overrides it (T §15: the plaque takes its cell)",
    ),
    (
        "OnePaid row, inside chunk New, outside chunk Old, PlaceRemoved replay",
        "the same: the plaque overrides the centre cell the replay paid for",
    ),
];

// ── The review's finding 2: a foreign Plot restored by the cut ────────

/// [D] (S3, review of C3c, 2026-11-19), the review's finding 2: the Plan is saved before it stamps while a
/// foreign Plot covers its site; the Plot's owner removes it, the Plan stamps its row (the paid plank too),
/// and a save is cut after the chunk files, so the reload brings back the old Plot and the anchor from the
/// start. The restore presettles the standing paid plank before any guard is asked, so the Plot guard the
/// replay meets has nothing to refund: one locked unit stays one paid plank, nothing comes back with the
/// leftovers. The controls show the guard is really there: the starter survived the reload and the Plot covers
/// the paid cell, foreign to the starter.
#[test]
fn a_foreign_plot_restored_by_a_cut_refunds_nothing_for_a_paid_plank_that_stands() {
    let _root = WorldsRootGuard::new("c3r-plot");
    let row = Row::OnePaid;
    let mut h = free_world();
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let _bag = start(&mut h, row, anchor, 1);
    h.server.world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::LocalPlayer(0), e, Y, Z));
    let name = h.server.world_name.clone();
    save_whole(&mut h, "plot");
    h.server.world.plots.clear();
    for _ in 0..2 {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    assert_eq!(state(&h.server.world, cells[2]), (PLANK, false), "the paid plank was stamped while no Plot stood");
    save_cut(&mut h, "plot");
    drop(h);

    let mut h = reload(&name, Mode::Normal, "plot");
    assert_eq!(h.server.world.authors.starter(anchor), Some(&GUEST), "control: the starter survived the reload");
    assert!(crate::plot::is_in_plot_foreign_to_author(&h.server.world.plots, cells[2].0, cells[2].2, &GUEST), "control: the old Plot is back over the paid cell");
    assert_eq!(state(&h.server.world, cells[2]), (PLANK, false), "the paid plank stands");
    assert_eq!(locked(&h.server.world, anchor), 0, "the restore presettled it: its unit is debited before any guard is asked");
    while !plan::build_is_complete(&h.server.world, anchor) {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    let states: Vec<_> = cells.iter().map(|c| state(&h.server.world, *c)).collect();
    assert_eq!(states, [(PLANK, true), (PLANK, true), (PLANK, false)], "every destination after the replay");
    let done = plan::complete_build(&mut h.server.world, anchor).expect("completed");
    assert!(done.leftovers.is_empty(), "nothing is refunded for the paid plank that stands: {:?}", done.leftovers);
}

// ── Every restore site ────────────────────────────────────────────────

fn slot() -> PlayerSlot {
    PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0)
}

/// Save `w` at `site` under `name`, whole, and open it again there.
fn save_and_open(site: Site, name: &str, w: World) -> World {
    match site {
        Site::Folder => {
            save::save_world(name, &w, std::slice::from_ref(&slot()), 42, &[], &[], None, None).expect("saved");
            let mut back = World::new();
            save::load_world(name, &mut back).expect("opened");
            back
        }
        Site::Autosave => {
            save::autosave_world(name, &w, std::slice::from_ref(&slot()), 42, &[], &[], None, None).expect("saved");
            let mut back = World::new();
            save::load_autosave(name, &mut back).expect("opened");
            back
        }
        Site::Server => {
            let mut s = crate::server::GameServer::new(0, name.to_string(), 42);
            s.world = w;
            s.try_save().expect("saved");
            let mut back = crate::server::GameServer::new(0, name.to_string(), 42);
            back.initial_load().expect("opened");
            std::mem::replace(&mut back.world, World::new())
        }
    }
}

/// [D] (S3, review of C3c, 2026-11-19) — the presettlement runs at every restore: the native folder load, the
/// autosave load and the dedicated server's open (C2h's restore sites), and the handover pack's record
/// (`save::build_world_save`) adds the debits back as every save does. A three-plank Plan with nothing free
/// (no Place), three planks locked, saved whole at the start; one tick stamps two paid planks and the next save
/// is cut before `world.dat`. Each site's restore debits the two standing planks (one unit left); a whole save
/// of that world writes the three back, and a second restore there debits them again, so the lock is one after
/// every restore; the build then ends with three paid planks and nothing refunded.
#[test]
fn every_restore_site_presettles_and_every_save_adds_the_debits_back() {
    let _root = WorldsRootGuard::new("c3r-sites");
    for site in SITES {
        let mut rig = Rig::new(site, "c3r-sites");
        let anchor = (400, 63, 420);
        let cells: Vec<Cell> = (0..3).map(|dx| (anchor.0 + dx, anchor.1 + 1, anchor.2)).collect();
        let w = rig.world();
        w.set_block(anchor.0, anchor.1, anchor.2, block::DIRT);
        w.construction_anchors.insert(
            anchor,
            ConstructionAnchorData {
                plan: Row::OnePaid.plan(),
                rotations: 0,
                anchor,
                placed_index: 0,
                locked_materials: vec![ItemStack::new_block(PLANK, 3)],
                is_creative_build: false,
                pace_divider: 1,
                pace_counter: 0,
                builder_credit: None,
            },
        );
        rig.save().expect("the first save is whole");
        plan::tick_build_reporting(rig.world(), anchor);
        assert_eq!(locked(rig.world(), anchor), 1, "{site:?}: two paid planks stamped");
        let files = rig.world().persistable_chunks().filter(|(_, c)| !c.is_empty()).count();
        rig.save_cut_after(files);

        let w = rig.load();
        assert_eq!(locked(&w, anchor), 1, "{site:?}: the restore debited the two standing paid planks");
        assert_eq!(w.presettled.get(&anchor).map(|s| s.len()), Some(2), "{site:?}: both are presettled");
        let record = save::build_world_save(&w, std::slice::from_ref(&slot()), 42, &[], &[], None, None).expect("a record");
        let saved = record.construction_anchors.iter().find(|a| (a.x, a.y, a.z) == anchor).expect("the anchor is saved");
        assert_eq!(units(&saved.data.locked_materials), 3, "{site:?}: the handover's record adds both debits back");
        assert_eq!(locked(&w, anchor), 1, "{site:?}: the save changed nothing in memory");

        let mut w = save_and_open(site, &format!("c3r-sites-again-{site:?}").to_lowercase(), w);
        assert_eq!(locked(&w, anchor), 1, "{site:?}: a second restore after a whole save debits each plank once, not twice");
        while !plan::build_is_complete(&w, anchor) {
            plan::tick_build_reporting(&mut w, anchor);
        }
        assert_eq!(paid_standing(&w, &cells), 3, "{site:?}: three paid planks from three units");
        let done = plan::complete_build(&mut w, anchor).expect("completed");
        assert!(done.leftovers.is_empty(), "{site:?}: nothing refunded: {:?}", done.leftovers);
    }
}

// ── The review's finding 11: an attachment a cut restores onto a stamped block ──

/// [D] (S3, review of C3c, 2026-11-19), the review's finding 11, a documented limit (T §15), pinned: a captured
/// Plan laid on a solid block at a paid destination (away from the plaque), saved whole with the anchor from the
/// start; the stamp replaces the block (handing the Plan back once, in the session the cut then loses) and the
/// next save is cut after the chunk files. The reload brings the stamped plank back from its chunk and the old
/// record lays the Plan on it again; the plank is presettled and settled, never written, so nothing is recovered
/// from it: the Plan stays attached to the stamped plank, still there to peel, and nothing is spilled. The
/// Plan exists once either way (the session's spill is gone with the session); this pins that it is RETAINED,
/// not spilled. A spill would need to tell a restored attachment from one laid on an exact match since.
#[test]
fn a_cut_replay_leaves_a_laid_plan_attached_to_the_stamped_block_known_limit() {
    use crate::world::FaceAttachment;
    let _root = WorldsRootGuard::new("c3r-attach");
    let row = Row::OnePaid;
    let mut h = free_world();
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let _bag = start(&mut h, row, anchor, 1);
    let p = cells[2];
    let mut design = PlanData::debug_3x3_stone();
    design.name = "laid ahead of the stamp".to_string();
    h.server.world.set_block(p.0, p.1, p.2, block::DIRT);
    h.server.world.set_face_attachment(p, 2, FaceAttachment::Blueprint(Box::new(design.clone())));
    let name = h.server.world_name.clone();
    save_whole(&mut h, "attach");
    let mut handed_back = Vec::new();
    for _ in 0..2 {
        handed_back.extend(plan::tick_build_reporting(&mut h.server.world, anchor).recovered);
    }
    assert_eq!(state(&h.server.world, p), (PLANK, false), "the stamp replaced the dirt with the paid plank");
    assert_eq!(handed_back.len(), 1, "the session's stamp handed the laid Plan back once: {handed_back:?}");
    save_cut(&mut h, "attach");
    drop(h);

    let mut h = reload(&name, Mode::Normal, "attach");
    assert_eq!(state(&h.server.world, p), (PLANK, false), "the stamped plank came back from its chunk");
    assert!(matches!(h.server.world.face_attachment_at(p, 2), Some(FaceAttachment::Blueprint(d)) if **d == design), "the old record laid the Plan on it again");
    let mut recovered = Vec::new();
    while !plan::build_is_complete(&h.server.world, anchor) {
        recovered.extend(plan::tick_build_reporting(&mut h.server.world, anchor).recovered);
    }
    assert!(recovered.is_empty(), "the settled plank is never written, so nothing is recovered from it: {recovered:?}");
    assert!(matches!(h.server.world.face_attachment_at(p, 2), Some(FaceAttachment::Blueprint(d)) if **d == design), "retained: the Plan stays attached to the stamped plank");
    let done = plan::complete_build(&mut h.server.world, anchor).expect("completed");
    assert!(done.leftovers.is_empty() && done.recovered.is_empty(), "nothing refunded or spilled: {done:?}");
    assert_eq!(state(&h.server.world, p), (PLANK, false), "one paid plank from the one unit");
}

// ── A handover's successor and a Keep restore open a Plan ─────────────

/// [D] (S3, review of C3r, 2026-11-19): the two restore sites the sites test above reaches only through a
/// record: a handover's successor opens the handed-over Plan (the pack, the import and the working copy's
/// load; `handover::checkpoint::tests`), and a Keep restore of a checkpoint whose bound section holds the
/// Plan's standing paid planks. Each presettles them from the saved lock (three locked, two standing: one
/// left) and each build ends with three paid planks and nothing returned.
#[test]
fn a_successor_and_a_keep_restore_presettle_a_handed_over_plan() {
    crate::handover::checkpoint::tests::a_handed_over_plan_is_presettled_by_the_successor();

    let _root = WorldsRootGuard::new("c3s-keep-plan");
    let mut a = super::authority_checkpoint::fixture("c3s-keep-plan", 1);
    super::twin_run::run_to(&mut a, 20);
    let (cx, cz) = *a.server.loaded_columns.iter().min().expect("a column is held");
    let anchor = (cx * 16 + 1, 120, cz * 16 + 1);
    let cells: Vec<Cell> = (0..3).map(|dx| (anchor.0 + dx, anchor.1 + 1, anchor.2)).collect();
    let mut design = PlanData::debug_3x3_stone();
    (design.width, design.depth, design.height) = (3, 1, 1);
    design.cells = (0..3u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: PLANK, meta: 0 }).collect();
    {
        let w = &mut a.server.world;
        w.set_block(anchor.0, anchor.1, anchor.2, block::DIRT);
        w.place_player_block(cells[0].0, cells[0].1, cells[0].2, PLANK);
        w.place_player_block(cells[1].0, cells[1].1, cells[1].2, PLANK);
        w.construction_anchors.insert(
            anchor,
            ConstructionAnchorData {
                plan: design,
                rotations: 0,
                anchor,
                placed_index: 0,
                locked_materials: vec![ItemStack::new_block(PLANK, 3)],
                is_creative_build: false,
                pace_divider: 1,
                pace_counter: 0,
                builder_credit: None,
            },
        );
    }
    let bytes = super::authority_checkpoint::persist_and_checkpoint(&mut a);
    let b = super::authority_checkpoint::restore(&a, &bytes).expect("the checkpoint restores");
    let mut w = b.world;
    assert_eq!(locked(&w, anchor), 1, "Keep's restore debited the two standing paid planks, once");
    assert_eq!(w.presettled.get(&anchor).map(|s| s.len()), Some(2), "both are presettled");
    while !plan::build_is_complete(&w, anchor) {
        plan::tick_build_reporting(&mut w, anchor);
    }
    assert_eq!(paid_standing(&w, &cells), 3, "three paid planks from three units");
    let done = plan::complete_build(&mut w, anchor).expect("completed");
    assert!(done.leftovers.is_empty(), "nothing is returned: {:?}", done.leftovers);
}

// ── The review of C3r: B2, an identical replacement, and B1, a displaced plank ──

fn one_plank_plan() -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = "one plank".to_string();
    (p.width, p.depth, p.height) = (1, 1, 1);
    p.cells = vec![CapturedCell { rx: 0, ry: 0, rz: 0, block_id: PLANK, meta: 0 }];
    p
}

#[derive(Clone, Copy, Debug)]
enum Replace {
    /// A sticky piston pushes another, already paid plank into the mined cell and pulls it out again.
    Piston,
    /// The player places another paid plank there and takes it away again.
    ByHand,
}

/// [D] (S3, review of C3r, 2026-11-19), the review's BLOCKER 2 and its by-hand variant: a paid plank stands on
/// a Plan's destination ahead of the cursor, with its unit debited by the restore. The player mines it and
/// keeps the item. Another paid plank is put into the cell (pushed there by a sticky piston, or placed by
/// hand), a CLEAN save is made, the plank leaves the cell again, and the next save is cut after the chunk
/// files. Retire-on-write took the cell out of the presettled set the moment it was mined, so the clean save
/// adds nothing back: the reload finds an empty cell, the lock empty and the mined plank in the bag, and the
/// build ends with at most the one unit locked at the start. (Before it, the identical replacement stood for
/// the cell at the clean save, one unit was added back, and the reload gave one mined plank and one locked:
/// two from one.)
fn identical_replacement_run(how: Replace) {
    let label = format!("{how:?}");
    let _root = WorldsRootGuard::new(&format!("c3s-b2-{how:?}").to_lowercase());
    let mut h = free_world();
    let e = edge(&h);
    let px = e + 4;
    let anchor = prepare(&mut h, px, 1);
    let p = (px, Y, Z);
    let piston_at = (px - 2, Y, Z);
    let spare = (px - 1, Y, Z);
    let _ = start_plan(&mut h, one_plank_plan(), anchor, 1);
    {
        let w = &mut h.server.world;
        w.place_player_block(p.0, p.1, p.2, PLANK);
        w.set_block(piston_at.0, piston_at.1, piston_at.2, block::STICKY_PISTON);
        w.set_meta(piston_at, 5);
        w.place_player_block(spare.0, spare.1, spare.2, PLANK);
    }
    assert_eq!(locked(&h.server.world, anchor), 1, "{label}: one plank locked");
    let name = h.server.world_name.clone();
    save_whole(&mut h, &label);
    drop(h);

    let mut h = reload(&name, Mode::Normal, &label);
    assert_eq!(locked(&h.server.world, anchor), 0, "{label}: the restore debited the standing plank");
    assert_eq!(h.server.world.presettled.get(&anchor).map(|s| s.len()), Some(1), "{label}: it is presettled");
    assert_eq!(mine(&mut h, p), 1, "{label}: mining it yields the unit");
    assert!(h.server.world.presettled.get(&anchor).is_none(), "{label}: a mined presettled cell leaves the set at once");
    match how {
        Replace::Piston => {
            crate::piston::extend(&mut h.server.world, piston_at, 5);
            assert_eq!(state(&h.server.world, p), (PLANK, false), "{label}: the spare plank was pushed into the cell");
        }
        Replace::ByHand => h.server.world.place_player_block(p.0, p.1, p.2, PLANK),
    }
    save_whole(&mut h, &label);
    match how {
        Replace::Piston => {
            crate::piston::retract(&mut h.server.world, piston_at, 5, true);
        }
        Replace::ByHand => {
            h.server.world.set_block(p.0, p.1, p.2, block::AIR);
            h.server.world.set_placed(p.0, p.1, p.2, false);
        }
    }
    assert_eq!(state(&h.server.world, p), (block::AIR, false), "{label}: the replacement left the cell");
    save_cut(&mut h, &label);
    drop(h);

    let mut h = reload(&name, Mode::Normal, &label);
    assert_eq!(state(&h.server.world, p), (block::AIR, false), "{label}: the planned cell is empty after the cut");
    let (lock, kept) = (locked(&h.server.world, anchor), bag(&h));
    assert_eq!(kept, 1, "{label}: the mined plank is in the reopened bag");
    assert!(lock + kept <= 1, "{label}: {lock} locked and {kept} mined from one unit");
    run_to_completion(&mut h, anchor, &label).expect("completes");
    let total = paid_standing(&h.server.world, &[p]) + ground(&h) + bag(&h);
    assert!(total <= 1, "{label}: {total} planks from the one unit locked");
}

#[test]
fn a_piston_pushed_replacement_cannot_revive_a_mined_cells_debit() {
    identical_replacement_run(Replace::Piston);
}

#[test]
fn a_replacement_placed_by_hand_cannot_revive_a_mined_cells_debit() {
    identical_replacement_run(Replace::ByHand);
}

/// [D] (S3, review of C3r, 2026-11-19), the review's BLOCKER 1, a documented limit (T §15), pinned: a Plan
/// stamps its paid plank (cell 3 of a five-cell row, two locked), a plain piston pushes that plank out of the
/// footprint and retracts, and the next save is cut after the chunk files. Both cells are in one chunk, so
/// the cut leaves the displaced plank written and the planned cell empty; the old record still holds the unit
/// (the cursor is at the start). The restore sees air at the destination, so nothing is presettled and the
/// replay stamps a second paid plank there: three paid planks (two in the row, the displaced one) from two
/// units. No mechanism tells a plank the Plan stamped from one it never did; it is the same class as the
/// interrupted-save exceptions (§11.2), with the same trigger: atomic saves.
#[test]
fn a_pre_journal_piston_displacement_can_still_duplicate_a_paid_plank() {
    displaced_paid_plank(true);
}

#[test]
fn a_journalled_save_never_duplicates_a_displaced_paid_plank() {
    displaced_paid_plank(false);
}

fn displaced_paid_plank(legacy: bool) {
    let _root = WorldsRootGuard::new("c3s-b1");
    let row = Row::TwoPaid;
    let mut h = free_world();
    h.server.simulates_block_machines = true;
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let _bag = start(&mut h, row, anchor, row.paid());
    let name = h.server.world_name.clone();
    save_whole(&mut h, "b1");
    h.tick(8);
    let paid_cell = cells[row.free() as usize];
    assert_eq!(state(&h.server.world, paid_cell), (PLANK, false), "the first paid plank was stamped");
    assert_eq!(locked(&h.server.world, anchor), 1, "one unit is still locked");
    let (piston_at, displaced) = ((paid_cell.0, Y, Z - 1), (paid_cell.0, Y, Z + 1));
    let south = crate::meta::with_facing(0, crate::meta::Facing::South);
    assert_eq!(crate::piston::facing_delta(south), (0, 0, 1), "the piston faces the plank");
    h.server.world.set_block(piston_at.0, piston_at.1, piston_at.2, block::PISTON);
    h.server.world.set_meta(piston_at, south);
    crate::piston::extend(&mut h.server.world, piston_at, south);
    crate::piston::retract(&mut h.server.world, piston_at, south, false);
    assert_eq!(state(&h.server.world, paid_cell), (block::AIR, false), "the planned cell is empty again");
    assert_eq!(state(&h.server.world, displaced), (PLANK, false), "the stamped plank stands outside the footprint");
    assert_eq!(chunk_of(paid_cell), chunk_of(displaced), "both cells are in one chunk");
    if legacy {
        save_cut(&mut h, "b1");
    } else {
        use crate::save_transaction::{CUT, Cut};
        CUT.set(Some(Cut::Data));
        let result = h.server.try_save();
        CUT.set(None);
        assert!(result.unwrap_err().contains("interrupted"));
    }
    drop(h);

    let mut h = reload(&name, Mode::Normal, "b1");
    assert_eq!(state(&h.server.world, displaced), (if legacy { PLANK } else { block::AIR }, false));
    assert_eq!(state(&h.server.world, paid_cell), (block::AIR, false), "and the planned cell empty");
    assert_eq!(locked(&h.server.world, anchor), 2, "so no unit was presettled: both are still locked");
    run_to_completion(&mut h, anchor, "b1").expect("completes");
    let in_row = paid_standing(&h.server.world, &cells);
    let total = in_row + paid_standing(&h.server.world, &[displaced]) + ground(&h);
    assert_eq!(in_row, 2, "the replay stamped both paid cells");
    assert_eq!(total, if legacy { 3 } else { 2 }, "only a legacy cut can leave the displaced plank");
}

// ── Tier 3 S7 (T §8, test T12): the cut matrix's rows at the crew's pace ──

/// The Place's founder, who has a member row: the crew rows' starter.
const FOUNDER: AuthorKey = AuthorKey::Local(0);

/// A start by the founder, granted the place's crew, as a seat's Auto start makes it (`plan::start_build`, the
/// starter key, `places::crews::grant_after_start`), locking from the seat's own bag on the authority
/// (`players[0].inventory`, the bag a save writes and a reload restores) after `bag` is put in it, so one bag
/// is followed through the start, every save and reload, and the end.
fn start_crewed(h: &mut TestHost, design: PlanData, anchor: Cell, bag: &[ItemStack]) {
    h.server.players[0].inventory = Inventory::new();
    for s in bag {
        assert!(h.server.players[0].inventory.add_item(s.clone()).is_none());
    }
    let reg = crate::block::BlockRegistry::new();
    let inv = &mut h.server.players[0].inventory;
    plan::start_build(&mut h.server.world, &reg, "survival", design, 0, anchor, inv, &ELSEWHERE).expect("the start locks the paid cells");
    h.server.world.authors.set_starter(anchor, Some(&FOUNDER));
    assert!(crate::places::crews::grant_after_start(&mut h.server.world, anchor, Some(&FOUNDER)), "the founder's build has a crew");
}

/// Hearth items in the seat's bag.
fn hearths_in_bag(h: &TestHost) -> u32 {
    plan::inventory_block_count(&h.server.players[0].inventory, block::HEARTH)
}

/// One machine beat of the production phase (`GameServer::tick`): ticks until the build's cursor moves; the
/// cursor after it (the plan's length once completed).
fn crew_beat(h: &mut TestHost, anchor: Cell, len: usize) -> usize {
    h.server.simulates_block_machines = true;
    let at = |h: &TestHost| h.server.world.construction_anchors.get(&anchor).map_or(len, |d| d.placed_index);
    let before = at(h);
    for _ in 0..4 {
        h.tick(1);
        if at(h) != before {
            return at(h);
        }
    }
    panic!("no beat in four ticks");
}

fn hearths_on_ground(h: &TestHost) -> u32 {
    h.server
        .ecs
        .query::<&ItemEntity>()
        .iter()
        .filter_map(|(_, it)| matches!(it.stack.item, Item::Block(b) if b == block::HEARTH).then_some(u32::from(it.stack.count)))
        .sum()
}

fn states_of(h: &TestHost, cells: &[Cell]) -> Vec<(BlockId, bool)> {
    cells.iter().map(|c| state(&h.server.world, *c)).collect()
}

/// T12a — a crew's beat across the Place's edge, mixed free and paid: the two-paid row (three free inside, two
/// paid outside) stamps four cells on its first beat, the three free ones free and the first paid one with a
/// locked unit; the last beat the second. At the end every destination's block and free bit (the plaque on the
/// centre cell, the free cells free, both paid cells paid), the lock gone, two paid planks from the bag's two
/// units, nothing on the ground or back in the bag.
#[test]
fn a_crews_mixed_beat_across_a_place_edge_conserves_every_unit() {
    let _root = WorldsRootGuard::new("s7-cut-mixed");
    let row = Row::TwoPaid;
    let mut h = free_world();
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    start_crewed(&mut h, row.plan(), anchor, &[ItemStack::new_block(PLANK, 2)]);
    assert_eq!((locked(&h.server.world, anchor), bag_of(&h)), (2, 0), "the start took the bag's two units");
    assert_eq!(crew_beat(&mut h, anchor, cells.len()), 4, "four cursor entries on the first beat");
    assert_eq!(states_of(&h, &cells), vec![(PLANK, true), (PLANK, true), (PLANK, true), (PLANK, false), (block::AIR, false)]);
    assert_eq!(locked(&h.server.world, anchor), 1, "one unit for the one paid cell");
    run_to_completion(&mut h, anchor, "mixed").expect("completes");
    assert_eq!(
        states_of(&h, &cells),
        vec![(PLANK, true), (PLANK, true), (block::ARCHITECT_PLAQUE, false), (PLANK, false), (PLANK, false)],
        "every destination's final block and bit"
    );
    assert_eq!(locked(&h.server.world, anchor), 0, "the lock is gone with the build");
    assert_eq!((paid_standing(&h.server.world, &cells), ground(&h), bag_of(&h)), (2, 0, 0), "no double debit, no double spill");
}

fn bag_of(h: &TestHost) -> u32 {
    planks_in(&h.server.players[0].inventory)
}

/// T12b — a protected skip in a crew's beat: a Plan's Hearth cell is never stamped (T §7.5), costs nothing and
/// comes back once, on the ground, with the leftovers (never also into the bag); the rest of the beat is
/// stamped as usual. At the end every destination's block and bit, the lock gone, and the bag's two planks and
/// one Hearth accounted for exactly: two paid planks standing, one Hearth on the ground, none in the bag.
#[test]
fn a_crews_beat_skips_a_protected_cell_at_no_cost() {
    let _root = WorldsRootGuard::new("s7-cut-skip");
    let mut h = free_world();
    let e = edge(&h);
    let len = 5;
    let anchor = prepare(&mut h, e - 3, len);
    let cells: Vec<Cell> = (0..len).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let mut design = Row::TwoPaid.plan();
    design.cells[1].block_id = block::HEARTH;
    start_crewed(&mut h, design, anchor, &[ItemStack::new_block(PLANK, 2), ItemStack::new_block(block::HEARTH, 1)]);
    let hearth_locked = |h: &TestHost| {
        h.server.world.construction_anchors.get(&anchor).map_or(0, |d| {
            d.locked_materials.iter().filter(|s| matches!(s.item, Item::Block(b) if b == block::HEARTH)).map(|s| u32::from(s.count)).sum::<u32>()
        })
    };
    assert_eq!((locked(&h.server.world, anchor), hearth_locked(&h)), (2, 1));
    assert_eq!((bag_of(&h), hearths_in_bag(&h)), (0, 0), "the start took the bag's planks and Hearth");
    assert_eq!(crew_beat(&mut h, anchor, len as usize), 4);
    assert_eq!(states_of(&h, &cells), vec![(PLANK, true), (block::AIR, false), (PLANK, true), (PLANK, false), (block::AIR, false)], "the Hearth cell is skipped");
    assert_eq!((locked(&h.server.world, anchor), hearth_locked(&h)), (1, 1), "the skip took nothing");
    run_to_completion(&mut h, anchor, "skip").expect("completes");
    assert_eq!(
        states_of(&h, &cells),
        vec![(PLANK, true), (block::AIR, false), (block::ARCHITECT_PLAQUE, false), (PLANK, false), (PLANK, false)],
        "every destination's final block and bit"
    );
    assert_eq!((locked(&h.server.world, anchor), hearth_locked(&h)), (0, 0), "the lock is gone with the build");
    assert_eq!(
        (paid_standing(&h.server.world, &cells), ground(&h), bag_of(&h), hearths_on_ground(&h), hearths_in_bag(&h)),
        (2, 0, 0, 1, 0),
        "two planks stand, the Hearth comes back once"
    );
}

/// T12c — a cut and a reload with a crew's paid cell already standing: the session's first beat stamped the
/// first paid plank (one unit left), the next save is cut after the chunk files, so the reload has the old
/// record (both units locked, the crew row, the bag the start emptied). The restore presettles the standing
/// paid plank (one unit), the crew row comes back, and the build ends at the crew's pace with every
/// destination's block and bit as designed, two paid planks from the bag's two units, nothing on the ground
/// and nothing back in the reopened bag.
#[test]
fn a_cut_save_mid_crew_presettles_the_standing_paid_cell_once() {
    let _root = WorldsRootGuard::new("s7-cut-reload");
    let row = Row::TwoPaid;
    let mut h = free_world();
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    start_crewed(&mut h, row.plan(), anchor, &[ItemStack::new_block(PLANK, 2)]);
    assert_eq!(bag_of(&h), 0, "the start took the bag's two units");
    let name = h.server.world_name.clone();
    save_whole(&mut h, "crew cut");
    assert_eq!(crew_beat(&mut h, anchor, cells.len()), 4);
    assert_eq!(state(&h.server.world, cells[3]), (PLANK, false), "the first paid plank stands");
    save_cut(&mut h, "crew cut");
    drop(h);
    let mut h = reload(&name, Mode::Normal, "crew cut");
    assert_eq!(bag_of(&h), 0, "the reopened bag is the one the start emptied");
    assert!(h.server.world.places.crews.contains(&anchor), "the crew row came back with the old record");
    assert_eq!(h.server.world.construction_anchors[&anchor].placed_index, 0, "the old record's cursor");
    assert_eq!(locked(&h.server.world, anchor), 1, "the restore presettled the standing paid plank's unit");
    assert_eq!(crew_beat(&mut h, anchor, cells.len()), 4, "the crew's pace after the reload");
    assert_eq!(locked(&h.server.world, anchor), 1, "the presettled cells took nothing more");
    run_to_completion(&mut h, anchor, "crew cut").expect("completes");
    assert_eq!(
        states_of(&h, &cells),
        vec![(PLANK, true), (PLANK, true), (block::ARCHITECT_PLAQUE, false), (PLANK, false), (PLANK, false)],
        "the free cells free, the plaque on the centre cell, the paid cells paid"
    );
    assert_eq!(locked(&h.server.world, anchor), 0, "the lock is gone with the build");
    assert_eq!((paid_standing(&h.server.world, &cells), ground(&h), bag_of(&h)), (2, 0, 0), "two from two");
}

/// T12d — slip: a crew's build of six free cells and nothing locked, its Place no longer plentiful before the
/// first beat. The crew keeps four a beat; every formerly free destination is now paid with no locked unit,
/// so it is skipped and costs nothing: four cursor entries on the first beat, and at the end every one of the
/// six destinations (the last beat's included) still air with no free bit and the plaque on its cell, no
/// debit, nothing on the ground or in the bag.
#[test]
fn a_slipped_crews_beat_skips_formerly_free_cells_with_no_unit() {
    let _root = WorldsRootGuard::new("s7-cut-slip");
    let mut h = free_world();
    let e = edge(&h);
    let len = 6;
    let anchor = prepare(&mut h, e - 10, len);
    let cells: Vec<Cell> = (0..len).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let mut design = Row::OnePaid.plan();
    design.width = len as u8;
    design.cells = (0..len as u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: PLANK, meta: 0 }).collect();
    start_crewed(&mut h, design, anchor, &[]);
    assert_eq!(locked(&h.server.world, anchor), 0, "every cell was free at the start");
    rungs(&mut h, false);
    assert!(!free_here(&h.server.world, cells[0], PLANK), "slipped: nothing is free now");
    assert_eq!(crew_beat(&mut h, anchor, cells.len()), 4, "the crew keeps four cursor entries");
    assert!(cells[..4].iter().all(|c| state(&h.server.world, *c) == (block::AIR, false)), "all four skipped");
    assert_eq!(locked(&h.server.world, anchor), 0);
    run_to_completion(&mut h, anchor, "slip").expect("completes");
    let centre = (len / 2) as usize;
    let want: Vec<(BlockId, bool)> = (0..len as usize).map(|i| if i == centre { (block::ARCHITECT_PLAQUE, false) } else { (block::AIR, false) }).collect();
    assert_eq!(states_of(&h, &cells), want, "every destination skipped, the final beat's included");
    assert_eq!((paid_standing(&h.server.world, &cells), ground(&h), bag_of(&h)), (0, 0, 0));
}
