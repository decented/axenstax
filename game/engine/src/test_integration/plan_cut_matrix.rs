//! Tier 3 S3 step C3r (T §6.2, T §11.2, the review of C3c) — a Plan build stays item-conserving across any
//! cut save. Every restore presettles each build's remaining cells that already stand exactly as designed
//! (`plan::presettle_on_restore`, [D] (S3, review of C3c, 2026-11-19)): a paid one debits its unit from the
//! lock there and then, before any stamp, guard, edit or cancel can spend or return it; a save adds those
//! debits back for the cells still standing (`plan::anchor_for_save`), so the next restore derives them
//! again.
//!
//! The matrix runs on C4's real files: a session starts a row of planks across a Place's edge, stamps it,
//! and has its next save cut after every chunk file and before `world.dat`; either chunk the row spans is
//! then left new or has its old file put back, and the dedicated server opens the folder. For every
//! combination of row, chunk ages, replay mode and an action after the restore, the build runs to its end
//! (or is cancelled) and the units are counted:
//!
//!   paid planks of the Plan standing + units returned (the lock left at completion, thrown as leftovers,
//!   or a cancel's refund to bag or ground) + planks the player mined == units locked at the start
//!
//! (the brief's invariant is "<="; no combination loses a unit, so each is pinned exactly, which also
//! catches a unit debited twice).

use glam::Vec3;

use super::free_provenance::{free_world, key, rungs};
use super::places_interrupted::{Rig, Site, SITES};
use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::hosted_server::NoLendForTest;
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::places::free_here;
use crate::places::state::Cell;
use crate::player_slot::PlayerSlot;
use crate::plan::{self, CapturedCell, ConstructionAnchorData, PlanData};
use crate::save::{self, WorldsRootGuard, SAVE_CUT_AFTER_CHUNKS};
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
        p.cells = (0..self.len() as u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: PLANK }).collect();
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
        format!(
            "{:?} row, inside chunk {:?}, outside chunk {:?}, {:?} replay, then {:?}",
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

/// The player mines `c` by hand, as a break reads it (`break_drops::break_yield` with the cell's own bit, the
/// cell then cleared): returns the planks it yields.
fn mine(h: &mut TestHost, c: Cell) -> u32 {
    let y = {
        let w = &h.server.world;
        crate::break_drops::break_yield(w, &h.server.registry, w.get_block(c.0, c.1, c.2), c, None, 0, &h.server.pop_keys(), w.is_free_cell(c.0, c.1, c.2))
    };
    h.server.world.set_block(c.0, c.1, c.2, y.replacement);
    h.server.world.set_placed(c.0, c.1, c.2, false);
    units(&y.drops)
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
    let mut inv = Inventory::new();
    let _ = inv.add_item(ItemStack::new_block(PLANK, n as u8));
    let reg = crate::block::BlockRegistry::new();
    plan::start_build(&mut h.server.world, &reg, "survival", row.plan(), 0, anchor, &mut inv, &ELSEWHERE).expect("the start locks the paid cells");
    h.server.world.authors.set_starter(anchor, Some(&GUEST));
    inv
}

/// Save the authority's world whole.
fn save_whole(h: &mut TestHost, label: &str) {
    h.server.try_save().unwrap_or_else(|e| panic!("{label}: a whole save: {e}"));
}

/// Save with the cut after every chunk file and before `world.dat`.
fn save_cut(h: &mut TestHost, label: &str) {
    let total = h.server.world.persistable_chunks().filter(|(_, c)| !c.is_empty()).count();
    SAVE_CUT_AFTER_CHUNKS.with(|c| c.set(Some(total)));
    let cut = h.server.try_save().is_err();
    SAVE_CUT_AFTER_CHUNKS.with(|c| c.set(None));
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
    let mut server = crate::server::GameServer::new(0, name.to_string(), 42);
    server.initial_load_generating(false).unwrap_or_else(|e| panic!("{label}: the folder opens: {e}"));
    let mut h = TestHost::adopt(server);
    h.server.world.pace = 2;
    rungs(&mut h, true);
    if mode == Mode::PlaceRemoved {
        h.server.world.places.remove_place(key(), 4);
    }
    h
}

// ── The matrix ────────────────────────────────────────────────────────

/// What one combination counted.
#[derive(Debug, Default, PartialEq)]
struct Count {
    paid_standing: u32,
    /// Units handed back: the cancel's refund (bag and remainder), or the lock left at completion (the
    /// leftovers, thrown on the ground).
    returned: u32,
    mined: u32,
}

impl Count {
    fn total(&self) -> u32 {
        self.paid_standing + self.returned + self.mined
    }
}

/// Run one combination; returns its count (or the first broken expectation).
fn run(i: usize, case: Case) -> Result<Count, String> {
    let label = case.name();
    let _root = WorldsRootGuard::new(&format!("c3r-matrix-{i}"));
    let row = case.row;

    // The session: start, a whole save, stamps, and the next save cut before `world.dat`.
    let mut h = free_world();
    let e = edge(&h);
    let anchor = prepare(&mut h, e - row.free(), row.len());
    let cells: Vec<Cell> = (0..row.len()).map(|dx| (anchor.0 + dx, Y, Z)).collect();
    let (inside, outside) = (chunk_of(cells[0]), chunk_of(cells[cells.len() - 1]));
    if cells.iter().any(|c| chunk_of(*c) != if c.0 < e { inside } else { outside }) || inside == outside {
        return Err(format!("{label}: the row does not span exactly two chunks at the edge"));
    }
    let mut bag = start(&mut h, row, anchor, row.paid());
    let start_units = locked(&h.server.world, anchor);
    if (start_units, planks_in(&bag)) != (row.paid(), 0) {
        return Err(format!("{label}: the start locked {start_units}, not the {} paid cells", row.paid()));
    }
    let name = h.server.world_name.clone();
    save_whole(&mut h, &label);
    let old = [chunk_file(&name, inside), chunk_file(&name, outside)];
    for _ in 0..2 {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    let stamped = cells.iter().filter(|c| h.server.world.get_block(c.0, c.1, c.2) == PLANK).count();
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
    // What the cut left standing: the inside chunk's free planks, and the outside chunk's first paid plank.
    for (j, c) in cells.iter().enumerate() {
        let want = if (j as i32) < row.free() {
            if case.inside == Age::New { (PLANK, true) } else { (block::AIR, false) }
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

    let mut count = Count::default();
    let first_paid = cells[row.free() as usize];
    let standing_paid = state(&h.server.world, first_paid) == (PLANK, false);
    if matches!(case.action, Action::Mine | Action::MineSaveAndRestore) {
        if standing_paid != (case.outside == Age::New) {
            return Err(format!("{label}: a paid plank to mine exactly when the outside chunk is new"));
        }
        if standing_paid {
            count.mined = mine(&mut h, first_paid);
            if count.mined != 1 {
                return Err(format!("{label}: mining the paid plank yielded {}", count.mined));
            }
        }
    }
    match case.action {
        Action::Cancel => {
            let rest = plan::cancel_build(&mut h.server.world, anchor, &mut bag);
            count.returned = planks_in(&bag) + units(&rest);
            count.paid_standing = paid_standing(&h.server.world, &cells);
            return Ok(count);
        }
        Action::SaveAndRestore | Action::MineSaveAndRestore => {
            if case.action == Action::SaveAndRestore {
                plan::tick_build_reporting(&mut h.server.world, anchor);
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
    let mut ticks = 0;
    while !plan::build_is_complete(&h.server.world, anchor) {
        plan::tick_build_reporting(&mut h.server.world, anchor);
        ticks += 1;
        if ticks > 50 {
            return Err(format!("{label}: the build never completed"));
        }
    }
    // Counted before the plaque goes over the centre cell (a free one in both rows).
    count.paid_standing = paid_standing(&h.server.world, &cells);
    let done = plan::complete_build(&mut h.server.world, anchor).ok_or_else(|| format!("{label}: no completion"))?;
    count.returned = units(&done.leftovers);
    Ok(count)
}

/// [D] (S3, review of C3c, 2026-11-19) — the acceptance matrix: 2 rows x the inside chunk new or old x the
/// outside chunk new or old (the anchor and `world.dat` always old) x replay mode (normal, `--no-lend`, the
/// Place removed before the replay) x the action after the restore (nothing, mining a standing paid plank
/// ahead of the cursor, cancel, a whole save and a second restore before the cursor reaches it, or mining and
/// then that save and restore): 120 combinations. Every one ends with exactly the units locked at the start,
/// counted as paid planks standing, units left locked, units returned and planks mined: no unit made, and
/// none lost. A Mine case whose outside chunk is old has no paid plank standing to mine (asserted), so it runs
/// as the matching Nothing case.
#[test]
fn every_cut_of_a_plan_row_across_a_place_edge_conserves_every_locked_unit() {
    let cases = Case::all();
    assert_eq!(cases.len(), 120);
    let mut failures = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        match run(i, *case) {
            Ok(count) => {
                let start = case.row.paid();
                eprintln!("{}: {count:?} of {start}", case.name());
                if count.total() != start {
                    failures.push(format!("{}: {count:?} totals {}, not the {start} locked at the start", case.name(), count.total()));
                }
            }
            Err(e) => failures.push(e),
        }
    }
    assert!(failures.is_empty(), "{} of {} combinations broke:\n{}", failures.len(), cases.len(), failures.join("\n"));
}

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
