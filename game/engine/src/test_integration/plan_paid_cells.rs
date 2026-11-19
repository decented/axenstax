//! Tier 3 S3 step C3b (T §6.2) — a Plan build pays per cell. A cell whose destination is free (its
//! material class Plentiful in the Place there) takes no material and is stamped free; a cell that is not
//! free is paid from the materials the build locked. The list the start locks (`places::paid_cells`) and
//! the stamp's own decision, made again for every cell, are driven through the real `plan::start_build`,
//! `plan::tick_build_reporting` and `plan::cancel_build` on a `TestHost` authority's world.
//!
//! The rig founds a Place at the centre of the world with its Wood, Stone and Iron rungs plentiful
//! (`free_provenance::free_world`). The Plan is the 3 x 3 stone one; an "edge" build is anchored so that
//! its three eastern cells stand in the first column outside the Place's footprint, found by probing
//! `free_here` rather than by a hard-coded number.

use super::free_provenance::{free_world, key, rungs};
use crate::authorship::AuthorKey;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::inventory::Inventory;
use crate::item::ItemStack;
use crate::places::{free_here, paid_cells};
use crate::places::state::Cell;
use crate::plan::{self, PlanData};
use crate::test_harness::TestHost;

const GUEST: AuthorKey = AuthorKey::Local(1);
const FLOOR_Y: i32 = 63;
const ELSEWHERE: [(i32, i32, i32); 1] = [(1000, 1000, 1000)];

/// The first x east of the Place where a stone is no longer free (the Place's edge), at row z = 60.
pub(super) fn first_x_outside(h: &TestHost) -> i32 {
    (60..400)
        .find(|&x| !free_here(&h.server.world, (x, FLOOR_Y + 1, 60), block::STONE))
        .expect("the Place ends somewhere")
}

/// A foundation of dirt under a 3 x 3 site at `(x, FLOOR_Y, 60)` and air over it, so `start_build` accepts it.
pub(super) fn prepare_site(h: &mut TestHost, x: i32) -> (i32, i32, i32) {
    let w = &mut h.server.world;
    for dx in 0..3 {
        for dz in 0..3 {
            w.set_block(x + dx, FLOOR_Y, 60 + dz, block::DIRT);
            w.set_block(x + dx, FLOOR_Y + 1, 60 + dz, block::STONE);
            w.set_block(x + dx, FLOOR_Y + 1, 60 + dz, block::AIR);
        }
    }
    (x, FLOOR_Y, 60)
}

/// `n` stone in a fresh bag.
pub(super) fn bag(n: u8) -> Inventory {
    let mut inv = Inventory::new();
    if n > 0 {
        let _ = inv.add_item(ItemStack::new_block(block::STONE, n));
    }
    inv
}

pub(super) fn stone_in(inv: &Inventory) -> u32 {
    plan::inventory_block_count(inv, block::STONE)
}

pub(super) fn locked_stone(h: &TestHost, anchor: (i32, i32, i32)) -> u32 {
    h.server.world.construction_anchors[&anchor]
        .locked_materials
        .iter()
        .filter(|s| matches!(s.item, crate::item::Item::Block(b) if b == block::STONE))
        .map(|s| u32::from(s.count))
        .sum()
}

pub(super) fn start(h: &mut TestHost, anchor: (i32, i32, i32), inv: &mut Inventory) -> Result<(i32, i32, i32), plan::BuildStartError> {
    let reg = crate::block::BlockRegistry::new();
    let r = plan::start_build(&mut h.server.world, &reg, "survival", PlanData::debug_3x3_stone(), 0, anchor, inv, &ELSEWHERE);
    if r.is_ok() {
        h.server.world.authors.set_starter(anchor, Some(&GUEST));
    }
    r
}

/// Run the stamp `ticks` times (two cells each); returns every cell it placed and how many it skipped.
fn run(h: &mut TestHost, anchor: (i32, i32, i32), ticks: usize) -> (Vec<Cell>, usize) {
    let (mut placed, mut skipped) = (Vec::new(), 0);
    for _ in 0..ticks {
        let step = plan::tick_build_reporting(&mut h.server.world, anchor);
        placed.extend(step.placed.into_iter().map(|(x, y, z, _)| (x, y, z)));
        skipped += step.skipped.len();
    }
    (placed, skipped)
}

fn is_free(h: &TestHost, c: Cell) -> bool {
    h.server.world.is_free_cell(c.0, c.1, c.2)
}

/// The pure list: only the cells whose destination is not free are counted, after rotation and at the
/// anchor the stamp will use. Every cell inside the Place counts none; the three outside count 3; a Place
/// that is short, or a world in Creative, counts all nine.
#[test]
fn paid_cells_counts_only_cells_whose_destination_is_not_free() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let plan = PlanData::debug_3x3_stone();
    let count = |h: &TestHost, x: i32, rot: u8| {
        paid_cells(&h.server.world, &plan, (x, FLOOR_Y, 60), rot).get(&block::STONE).copied().unwrap_or(0)
    };
    assert_eq!(count(&h, 60, 0), 0, "a Plan wholly inside a Place whose Stone is plentiful costs nothing");
    assert_eq!(count(&h, edge - 2, 0), 3, "the three cells in the first column outside are paid");
    // An asymmetric Plan whose price changes with rotation [D] (S3, review of C3b, 2026-11-18): a row of three
    // stones along x. Turned a quarter, the row runs along z and lies wholly inside the Place's column.
    let mut row = plan.clone();
    row.width = 3;
    row.depth = 1;
    row.cells.retain(|c| c.rz == 0);
    let row_count = |h: &TestHost, rot: u8| {
        paid_cells(&h.server.world, &row, (edge - 1, FLOOR_Y, 60), rot).get(&block::STONE).copied().unwrap_or(0)
    };
    assert_eq!(row_count(&h, 0), 2, "the row's last two cells are outside the Place");
    assert_eq!(row_count(&h, 1), 0, "after a quarter turn all three are inside: the price follows the rotation");
    assert_eq!(count(&h, edge, 0), 9, "a Plan wholly outside pays for all nine");
    // The cell's own class counts: wood is free there too, a Plan of nothing in a class pays in full.
    let mut mixed = plan.clone();
    mixed.cells[0].block_id = block::DIRT; // in no class
    let paid = paid_cells(&h.server.world, &mixed, (60, FLOOR_Y, 60), 0);
    assert_eq!((paid.get(&block::DIRT).copied(), paid.get(&block::STONE).copied()), (Some(1), None));
    // The Place short of Stone: every cell is paid.
    rungs(&mut h, false);
    assert_eq!(count(&h, 60, 0), 9, "a Place whose Stone is short frees nothing");
    // Creative frees nothing either (it charges nothing anyway): the old count, every cell.
    rungs(&mut h, true);
    h.server.world.places.creative = true;
    assert_eq!(count(&h, 60, 0), 9, "no free cell in Creative");
}

/// A build over the Place's edge asks for, locks and spends exactly the three outside cells; the six inside
/// are stamped free with nothing taken, and a bag one short of the paid cells is refused with that count.
#[test]
fn a_plan_build_over_the_edge_pays_only_for_cells_outside() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    // One short of the three paid cells: refused, and the bag is untouched.
    let mut short = bag(2);
    assert_eq!(start(&mut h, anchor, &mut short), Err(plan::BuildStartError::MissingMaterials(block::STONE, 3, 2)));
    assert_eq!(stone_in(&short), 2);
    assert!(!h.server.world.construction_anchors.contains_key(&anchor));
    // The preview's sufficiency check reads the same list.
    let paid = paid_cells(&h.server.world, &PlanData::debug_3x3_stone(), anchor, 0);
    assert!(!plan::inventory_has_materials(&paid, &short) && plan::inventory_has_materials(&paid, &bag(3)));
    // Exactly three stones: enough, and all three are locked.
    let mut inv = bag(3);
    start(&mut h, anchor, &mut inv).expect("three stones pay for three cells");
    assert_eq!(stone_in(&inv), 0, "three taken at the start, not nine");
    assert_eq!(locked_stone(&h, anchor), 3);
    let (placed, skipped) = run(&mut h, anchor, 5);
    assert_eq!((placed.len(), skipped), (9, 0), "all nine cells were stamped");
    for c in &placed {
        let outside = c.0 >= edge;
        assert_eq!(is_free(&h, *c), !outside, "{c:?}: free exactly when inside the Place");
        assert_eq!(h.server.world.get_block(c.0, c.1, c.2), block::STONE);
    }
    assert!(h.server.world.construction_anchors[&anchor].locked_materials.is_empty(), "the three locked stones were spent, one per paid cell");
    let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
    assert!(done.leftovers.is_empty(), "nothing is left over");
}

/// Cancelling refunds what is still locked, which is the paid cells not yet placed: before any stamp, only
/// the three paid stones (never the nine the old rule locked); part-way, minus the paid cells already stamped
/// [D] (S3, review of C3b, 2026-11-18): four ticks stamp the six free cells and TWO of the three paid ones, so
/// exactly one stone comes back (a refund of the whole initial lock would give three).
#[test]
fn cancelling_a_plan_build_refunds_only_paid_cells() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let mut inv = bag(9);
    start(&mut h, anchor, &mut inv).unwrap();
    assert_eq!(stone_in(&inv), 6, "only the three paid cells were taken of nine");
    assert!(plan::cancel_build(&mut h.server.world, anchor, &mut inv).is_empty());
    assert_eq!(stone_in(&inv), 9, "a cancel before any stamp refunds exactly the three it took");
    assert!(!h.server.world.construction_anchors.contains_key(&anchor));
    // Part-way: stamp four ticks, then cancel.
    let anchor = prepare_site(&mut h, edge - 2);
    let mut inv = bag(3);
    start(&mut h, anchor, &mut inv).unwrap();
    let (placed, _) = run(&mut h, anchor, 4);
    let paid_so_far = placed.iter().filter(|c| c.0 >= edge).count() as u32;
    assert_eq!(paid_so_far, 2, "the six free cells and two paid ones are stamped");
    assert_eq!(locked_stone(&h, anchor), 1);
    assert!(plan::cancel_build(&mut h.server.world, anchor, &mut inv).is_empty());
    assert_eq!(stone_in(&inv), 1, "exactly the one still-locked stone comes back");
    for c in &placed {
        assert_eq!(h.server.world.get_block(c.0, c.1, c.2), block::STONE, "what was stamped stays");
    }
}

/// The reverse transition [D] (S3, review of C3b, 2026-11-18): paid at the start (the Place's Stone was short:
/// all nine locked), free at the stamp (it is plentiful now). Every cell is stamped free, takes nothing, and
/// completion hands the nine retained units back exactly once.
#[test]
fn a_build_paid_at_the_start_and_free_at_the_stamp_spills_the_retained_lock_once() {
    let mut h = free_world();
    rungs(&mut h, false);
    let anchor = prepare_site(&mut h, 60);
    let mut inv = bag(9);
    start(&mut h, anchor, &mut inv).unwrap();
    assert_eq!((stone_in(&inv), locked_stone(&h, anchor)), (0, 9), "paid for every cell at the start");
    rungs(&mut h, true);
    let (placed, skipped) = run(&mut h, anchor, 5);
    assert_eq!((placed.len(), skipped), (9, 0));
    assert!(placed.iter().all(|c| is_free(&h, *c)), "every cell is free now");
    assert_eq!(locked_stone(&h, anchor), 9, "free cells took nothing");
    let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
    let units: u32 = done.leftovers.iter().map(|s| u32::from(s.count)).sum();
    assert_eq!(units, 9, "the nine come back: {:?}", done.leftovers);
    let mut ecs = hecs::World::new();
    plan::spill_leftovers(&mut ecs, anchor, done.leftovers);
    let on_ground: u32 = ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_, it)| u32::from(it.stack.count)).sum();
    assert_eq!(on_ground, 9, "thrown exactly once");
}

/// The Place slips between the start and the stamp: a build that started free (nothing locked) finds every cell
/// paid now with nothing locked for it, so each is skipped at no cost (nothing
/// conjured); and a build that locked three finds its six inside cells paid now and skips them, stamping only
/// the three it holds material for.
#[test]
fn a_plan_build_whose_place_slips_skips_unpaid_cells() {
    // Wholly free at the start.
    let mut h = free_world();
    let anchor = prepare_site(&mut h, 60);
    let mut inv = bag(0);
    start(&mut h, anchor, &mut inv).expect("free cells need no stone");
    assert_eq!(locked_stone(&h, anchor), 0);
    rungs(&mut h, false); // the Place slips: its Stone is short now
    let (placed, skipped) = run(&mut h, anchor, 5);
    assert!(placed.is_empty(), "no cell was stamped: {placed:?}");
    assert_eq!(skipped, 9, "all nine skipped");
    for dx in 0..3 {
        assert_eq!(h.server.world.get_block(60 + dx, FLOOR_Y + 1, 60), block::AIR, "no block was conjured");
    }
    assert_eq!(stone_in(&inv), 0);
    // Three locked, six inside slip to paid: only the three material-backed cells are placed.
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let mut inv = bag(3);
    start(&mut h, anchor, &mut inv).unwrap();
    rungs(&mut h, false);
    let (placed, skipped) = run(&mut h, anchor, 5);
    assert_eq!(placed.len(), 3, "the three locked stones place three cells");
    assert_eq!(skipped, 6, "the other six are skipped, unpaid");
    assert!(placed.iter().all(|c| !is_free(&h, *c)), "and the Place being short, none is free");
    assert_eq!(locked_stone(&h, anchor), 0);
}

/// A Plan stamped in a free Place marks its free cells, and breaking them drops nothing; it earns the starter
/// no Built deed for them. The control is the same Plan in a Place whose Stone is short: paid cells, no bit,
/// a drop for a good pickaxe and a deed row for the guest who started it.
#[test]
fn a_plan_stamped_in_a_free_place_sets_the_free_bit_and_breaking_them_drops_nothing() {
    for free in [true, false] {
        let mut h = free_world();
        rungs(&mut h, free);
        let anchor = prepare_site(&mut h, 60);
        let mut inv = bag(if free { 0 } else { 9 });
        start(&mut h, anchor, &mut inv).unwrap();
        let (placed, skipped) = run(&mut h, anchor, 5);
        assert_eq!((placed.len(), skipped), (9, 0), "free {free}");
        let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Diamond);
        h.server.players[0].inventory.set_slot(1, Some(ItemStack::new_tool(pick)));
        h.server.players[0].hotbar_slot = 1;
        for c in &placed {
            assert_eq!(is_free(&h, *c), free, "{c:?}: the free bit follows the decision made at the stamp");
        }
        assert_eq!(locked_stone(&h, anchor), 0, "free {free}");
        let row = h.server.world.places.places[&key()].pending.get(&GUEST).cloned();
        assert_eq!(row.is_some(), !free, "free {free}: a Built deed row only for the paid stamp");
        let y = h.break_held(placed[0]);
        assert_eq!(y.drops.is_empty(), free, "free {free}: breaking a stamped cell {y:?}");
    }
}
