//! Tier 3 S3 step C3c (the review of C3b) — a Plan pays per cell, and what that means for a build that is
//! resumed, a ghost that quotes a price, a plaque, an anchor that is taken twice, a cancel with a full bag and
//! the order materials are verified in. Every rule is marked "[D] (S3, review of C3b, 2026-11-18)" in the
//! code and the spec (§6.2, §11.2). The world a save cut leaves is built by hand (stamped blocks standing with
//! their free bits, the anchor as it was at the start), so the replay is the real stamp, run for real.

use super::free_provenance::{free_world, rungs};
use super::plan_paid_cells::{bag, first_x_outside, locked_stone, prepare_site, start, stone_in};
use crate::authorship::AuthorKey;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::hosted_server::NoLendForTest;
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::places::state::Cell;
use crate::plan::{self, CapturedCell, ConstructionAnchorData, PlanData};
use crate::test_harness::TestHost;

const GUEST: AuthorKey = AuthorKey::Local(1);
const Y: i32 = 64;
const ELSEWHERE: [(i32, i32, i32); 1] = [(1000, 1000, 1000)];

/// Three oak planks in a row along x (width 3, depth 1).
fn plank_row() -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = "Three planks".to_string();
    p.width = 3;
    p.depth = 1;
    p.height = 1;
    p.cells = (0..3u8).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: block::OAK_PLANKS, meta: 0 }).collect();
    p
}

fn anchor_data(plan: PlanData, anchor: Cell, locked: Vec<ItemStack>) -> ConstructionAnchorData {
    ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor,
        placed_index: 0,
        locked_materials: locked,
        is_creative_build: false,
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: None,
    }
}

fn locked_planks(h: &TestHost, anchor: Cell) -> u32 {
    h.server.world.construction_anchors[&anchor]
        .locked_materials
        .iter()
        .filter(|s| matches!(s.item, Item::Block(b) if b == block::OAK_PLANKS))
        .map(|s| u32::from(s.count))
        .sum()
}

fn ground_planks(ecs: &hecs::World) -> u32 {
    ecs.query::<&crate::entity::ItemEntity>()
        .iter()
        .filter_map(|(_, it)| match &it.stack.item {
            Item::Block(b) if *b == block::OAK_PLANKS => Some(u32::from(it.stack.count)),
            _ => None,
        })
        .sum()
}

/// The world a save cut leaves: three planks standing at the Plan's cells (the first two inside the Place,
/// the third outside), each with the free bit in `flags`, the anchor as it was at the start (cursor 0) with
/// `locked` planks, started by the guest.
fn after_a_cut(flags: [bool; 3], locked: u8) -> (TestHost, Cell, [Cell; 3]) {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let cells = [(edge - 2, Y, 60), (edge - 1, Y, 60), (edge, Y, 60)];
    for (c, free) in cells.iter().zip(flags) {
        h.server.world.place_player_block_as_deciding(c.0, c.1, c.2, block::OAK_PLANKS, Some(&GUEST), free);
    }
    let locked = if locked > 0 { vec![ItemStack::new_block(block::OAK_PLANKS, locked)] } else { Vec::new() };
    h.server.world.construction_anchors.insert(anchor, anchor_data(plank_row(), anchor, locked));
    h.server.world.authors.set_starter(anchor, Some(&GUEST));
    (h, anchor, cells)
}

fn replay(h: &mut TestHost, anchor: Cell) -> plan::BuildStep {
    let mut all = plan::BuildStep::default();
    for _ in 0..4 {
        let step = plan::tick_build_reporting(&mut h.server.world, anchor);
        all.placed.extend(step.placed);
        all.skipped.extend(step.skipped);
    }
    assert!(plan::build_is_complete(&h.server.world, anchor), "the cursor reached the end");
    all
}

fn free_count(h: &TestHost, cells: &[Cell]) -> usize {
    cells.iter().filter(|c| h.server.world.is_free_cell(c.0, c.1, c.2)).count()
}

fn plank_count(h: &TestHost, cells: &[Cell]) -> usize {
    cells.iter().filter(|c| h.get_block(c.0, c.1, c.2) == block::OAK_PLANKS).count()
}

/// [D] (S3, review of C3b, 2026-11-18) item 1, the reviewer's case: a three-plank Plan, two cells free and
/// one paid, one plank locked; a save cut leaves the three planks standing (two with the free bit, one
/// without) and the anchor as it was at the start. The replay settles each standing plank by its OWN bit: the
/// two free ones consume nothing, the paid one consumes the one locked plank. Exactly one paid plank stands,
/// the lock is spent exactly once, nothing is refunded twice, and nothing is written (no free bit changes).
/// Run with `--no-lend` (nothing is free now) and without.
///
/// Tightened in C3r (the review of C3c, its table row 1): the lock is read right after the first two cells (two
/// free matches consumed nothing, so it is still one), and every destination's block and bit after the replay.
/// The stamp-time settlement is what this drives (the world is built by hand, with no restore); the mixed cut
/// the restore reconciles is the second half, and `plan_cut_matrix.rs` runs it on real files.
#[test]
fn a_replay_settles_each_standing_plank_by_its_own_bit() {
    for no_lend in [true, false] {
        let _flag = no_lend.then(NoLendForTest::on);
        let (mut h, anchor, cells) = after_a_cut([true, true, false], 1);
        let first = plan::tick_build_reporting(&mut h.server.world, anchor);
        assert_eq!(first.placed.len() + first.skipped.len(), 0, "no_lend {no_lend}: the first two cells are settled, not written: {first:?}");
        assert_eq!(locked_planks(&h, anchor), 1, "no_lend {no_lend}: two free matches consumed nothing: the lock is still one");
        let mut step = replay(&mut h, anchor);
        step.placed.extend(first.placed);
        let states: Vec<_> = cells.iter().map(|c| (h.get_block(c.0, c.1, c.2), h.server.world.is_free_cell(c.0, c.1, c.2))).collect();
        assert_eq!(states, [(block::OAK_PLANKS, true), (block::OAK_PLANKS, true), (block::OAK_PLANKS, false)], "no_lend {no_lend}: every destination");
        assert!(step.placed.is_empty() && step.skipped.is_empty(), "no_lend {no_lend}: nothing is written or skipped: {step:?}");
        assert_eq!(plank_count(&h, &cells), 3, "no_lend {no_lend}");
        assert_eq!(free_count(&h, &cells), 2, "no_lend {no_lend}: the free bits are unchanged");
        assert_eq!(plank_count(&h, &cells) - free_count(&h, &cells), 1, "no_lend {no_lend}: exactly one paid plank stands");
        assert_eq!(locked_planks(&h, anchor), 0, "no_lend {no_lend}: the one locked plank paid for it");
        let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
        assert!(done.leftovers.is_empty(), "no_lend {no_lend}: nothing is refunded for a plank that stands: {:?}", done.leftovers);
    }
    // The mixed cut of BLOCKER 1 (review of C3c): the inside chunk is old (its two cells are air), the outside one
    // is new (its paid plank stands), the anchor is from the start. The restore presettles the standing plank
    // ([D] (S3, review of C3c, 2026-11-19)), so under `--no-lend` the two air cells find nothing locked and are
    // skipped: one locked plank stays one paid plank.
    for no_lend in [true, false] {
        let _flag = no_lend.then(NoLendForTest::on);
        let (mut h, anchor, cells) = after_a_cut([true, true, false], 1);
        for c in &cells[..2] {
            h.server.world.set_block(c.0, c.1, c.2, block::AIR);
            h.server.world.set_placed(c.0, c.1, c.2, false);
        }
        plan::presettle_on_restore(&mut h.server.world);
        assert_eq!(locked_planks(&h, anchor), 0, "mixed, no_lend {no_lend}: the restore debited the standing paid plank");
        plan::tick_build_reporting(&mut h.server.world, anchor);
        assert_eq!(locked_planks(&h, anchor), 0, "mixed, no_lend {no_lend}: right after the first two cells");
        replay(&mut h, anchor);
        let states: Vec<_> = cells.iter().map(|c| (h.get_block(c.0, c.1, c.2), h.server.world.is_free_cell(c.0, c.1, c.2))).collect();
        let inside = if no_lend { (block::AIR, false) } else { (block::OAK_PLANKS, true) };
        assert_eq!(states, [inside, inside, (block::OAK_PLANKS, false)], "mixed, no_lend {no_lend}: every destination");
        let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
        assert!(done.leftovers.is_empty(), "mixed, no_lend {no_lend}: {:?}", done.leftovers);
    }
}

/// [D] (S3, review of C3b, 2026-11-18) item 1: a cell that was paid at the start and stamped FREE in the lost
/// session (the Place was lifted) carries the free bit, so its replay consumes nothing and its locked unit is
/// refunded ONCE at completion, never twice, though the decision made now says paid (the cell is outside the
/// Place today).
#[test]
fn a_paid_at_start_cell_stamped_free_in_the_lost_session_is_refunded_once() {
    let (mut h, anchor, cells) = after_a_cut([true, true, true], 1);
    replay(&mut h, anchor);
    assert_eq!(free_count(&h, &cells), 3);
    assert_eq!(locked_planks(&h, anchor), 1, "a free block consumed nothing");
    let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
    let units: u32 = done.leftovers.iter().map(|s| u32::from(s.count)).sum();
    assert_eq!((done.leftovers.len(), units), (1, 1), "one plank refunded: {:?}", done.leftovers);
    let mut ecs = hecs::World::new();
    plan::spill_leftovers(&mut ecs, anchor, done.leftovers);
    assert_eq!(ground_planks(&ecs), 1, "and thrown once");
}

/// A resumed Plan whose standing block is a paid one that nothing is locked for any more (the lock was already
/// spent before the cut): it is settled and stands; nothing is skipped, nothing consumed, nothing refunded.
#[test]
fn a_standing_paid_block_with_no_unit_left_settles_at_no_cost() {
    let (mut h, anchor, cells) = after_a_cut([true, true, false], 0);
    let step = replay(&mut h, anchor);
    assert!(step.skipped.is_empty() && step.placed.is_empty(), "{step:?}");
    assert_eq!(plank_count(&h, &cells), 3);
    let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
    assert!(done.leftovers.is_empty());
}

/// The replay of C2h's three-way settlement reads one rule: a Works block and a container consume by the
/// standing block's bit as a plain block does. A free standing container takes nothing; a paid one takes the
/// locked unit.
#[test]
fn a_container_and_a_works_block_settle_by_the_standing_bit_too() {
    for (standing_free, consumed) in [(false, 1u8), (true, 0)] {
        let mut h = free_world();
        let anchor = prepare_site(&mut h, 60);
        let chest = (60, Y, 60);
        h.server.world.place_player_block_as_deciding(chest.0, chest.1, chest.2, block::CHEST, Some(&GUEST), standing_free);
        h.server.world.insert_chest(chest, crate::chest::ChestData::new());
        let mut p = PlanData::debug_3x3_stone();
        p.cells.retain(|c| (c.rx, c.rz) == (0, 0));
        p.cells[0].block_id = block::CHEST;
        p.width = 1;
        p.depth = 1;
        let locked = vec![ItemStack::new_block(block::CHEST, 1)];
        h.server.world.construction_anchors.insert(anchor, anchor_data(p, anchor, locked));
        h.server.world.authors.set_starter(anchor, Some(&GUEST));
        plan::tick_build_reporting(&mut h.server.world, anchor);
        let left: u8 = h.server.world.construction_anchors[&anchor].locked_materials.iter().map(|s| s.count).sum();
        assert_eq!(1 - left, consumed, "chest free {standing_free}");
    }
    // A Works block: a Sawmill standing where the Plan stamps one.
    for (standing_free, consumed) in [(false, 1u8), (true, 0)] {
        let mut h = free_world();
        let anchor = prepare_site(&mut h, 60);
        let at = (60, Y, 60);
        h.server.world.place_player_block_as_deciding(at.0, at.1, at.2, block::SAWMILL, Some(&GUEST), standing_free);
        let mut p = PlanData::debug_3x3_stone();
        p.cells.retain(|c| (c.rx, c.rz) == (0, 0));
        p.cells[0].block_id = block::SAWMILL;
        p.width = 1;
        p.depth = 1;
        let locked = vec![ItemStack::new_block(block::SAWMILL, 1)];
        h.server.world.construction_anchors.insert(anchor, anchor_data(p, anchor, locked));
        h.server.world.authors.set_starter(anchor, Some(&GUEST));
        plan::tick_build_reporting(&mut h.server.world, anchor);
        let left: u8 = h.server.world.construction_anchors[&anchor].locked_materials.iter().map(|s| s.count).sum();
        assert_eq!(1 - left, consumed, "sawmill free {standing_free}");
    }
}

/// [D] (S3, review of C3b, 2026-11-18) item 10: a lit twin standing where the Plan stamps its unlit block is
/// the same block, so the cell is settled (written never, contents untouched, its locked unit used) rather than
/// skipped and refunded. A lit furnace holding coal, and a lit cable (no container at all).
#[test]
fn a_lit_variant_settles_as_its_base_block() {
    let coal = ItemStack::new_material(crate::item::MaterialId::Coal, 2);
    let first = (60, Y, 60);
    // A lit furnace with coal in it, where the Plan stamps a furnace.
    let mut h = super::places::host(0);
    h.set_block(first.0, first.1, first.2, block::FURNACE_LIT);
    h.server.world.insert_furnace(first, crate::furnace::FurnaceData { input: Some(coal.clone()), ..Default::default() });
    let step = stamp_first(&mut h, block::FURNACE);
    assert!(step.skipped.is_empty(), "settled, not skipped (and so not refunded): {:?}", step.skipped);
    assert!(!step.placed.iter().any(|&(x, y, z, _)| (x, y, z) == first), "nothing is written over it");
    assert_eq!(h.get_block(first.0, first.1, first.2), block::FURNACE_LIT, "it stays lit");
    assert_eq!(h.server.world.furnace_at(first).and_then(|f| f.input.as_ref()).map(|s| s.count), Some(2), "its coal is untouched");
    let done = plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("done");
    assert!(!done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::FURNACE)), "no second furnace comes back: {:?}", done.leftovers);
    // A lit cable where the Plan stamps a cable: the plain case.
    let mut h = super::places::host(0);
    h.set_block(first.0, first.1, first.2, block::CABLE_LIT);
    let step = stamp_first(&mut h, block::CABLE);
    assert!(!step.placed.iter().any(|&(x, y, z, _)| (x, y, z) == first), "the lit cable is not stamped over");
    assert_eq!(h.get_block(first.0, first.1, first.2), block::CABLE_LIT);
    let done = plan::complete_build(&mut h.server.world, (60, 63, 60)).expect("done");
    assert!(!done.leftovers.iter().any(|s| matches!(s.item, Item::Block(b) if b == block::CABLE)), "its cable was used: {:?}", done.leftovers);
}

/// A 3 x 3 stone Plan with `first` swapped in for its first cell, locked as a Survival start locks it, stamped
/// to the end at (60, 63, 60).
fn stamp_first(h: &mut TestHost, first: block::BlockId) -> plan::BuildStep {
    let anchor = (60, 63, 60);
    let mut design = PlanData::debug_3x3_stone();
    design.cells[0].block_id = first;
    let locked = vec![ItemStack::new_block(block::STONE, 8), ItemStack::new_block(first, 1)];
    h.server.world.construction_anchors.insert(anchor, anchor_data(design, anchor, locked));
    let mut all = plan::BuildStep::default();
    for _ in 0..12 {
        let step = plan::tick_build_reporting(&mut h.server.world, anchor);
        all.placed.extend(step.placed);
        all.skipped.extend(step.skipped);
    }
    all
}

/// [D] (S3, review of C3b, 2026-11-18) item 2: a nine-stone Plan whose six destinations are free is placed by a
/// player holding three stones. Through the UI's own functions: Inspect offers the ghost whatever the bag
/// holds, the ghost quotes and tints from the destination's list, the confirmation chooses to build (not to
/// lay a guide), and the start locks exactly the three. A commission's site pick quotes the commission's own
/// nine.
#[test]
fn a_nine_stone_plan_with_six_free_destinations_is_placed_by_a_player_holding_three() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let design = PlanData::debug_3x3_stone();
    let mut inv = bag(3);
    // Inspect.
    assert!(crate::plan_ui::inspect_place_enabled(&design, &inv, false), "Inspect offers the ghost with three stones in the bag");
    // The ghost.
    let price = plan::ghost_price(&h.server.world, &design, anchor, 0, false);
    assert_eq!(price.get(&block::STONE).copied(), Some(3), "the destination's price, not the Plan's nine");
    let sufficient = plan::inventory_has_materials(&price, &inv);
    assert!(sufficient);
    let check = plan::validate_placement(&h.server.world, &crate::block::BlockRegistry::new(), &design, anchor, 0, &ELSEWHERE);
    assert_eq!(plan::ghost_tint(check, sufficient, false), plan::GhostTint::Green);
    // The confirmation.
    assert_eq!(plan::ghost_confirm(false, false, sufficient), plan::GhostConfirm::Choose, "a build, not a guide");
    // The build the choice starts takes exactly the three.
    start(&mut h, anchor, &mut inv).expect("three stones pay for three cells");
    assert_eq!((stone_in(&inv), locked_stone(&h, anchor)), (0, 3));
    // A bag of two is short HERE: the confirmation lays a guide.
    let short = plan::inventory_has_materials(&price, &bag(2));
    assert!(!short);
    assert_eq!(plan::ghost_confirm(false, false, short), plan::GhostConfirm::BuildGuide);
    // A commission's site pick quotes the commission's nine, and keeps the site.
    let commission = plan::ghost_price(&h.server.world, &design, anchor, 0, true);
    assert_eq!(commission.get(&block::STONE).copied(), Some(9));
    assert!(!plan::inventory_has_materials(&commission, &bag(3)));
    assert_eq!(plan::ghost_confirm(true, false, false), plan::GhostConfirm::CommissionSite);
}

/// [D] (S3, review of C3c, 2026-11-19) item 7: the plaque is written by the paid writer and drops exactly one
/// Mason's Mark (`ARCHITECT_PLAQUE`) whatever the build cost: a wholly free build's and a paid build's alike.
/// (C3c's rule that a plaque took the free bit of the cell it replaced, and its tests, are gone.)
#[test]
fn a_wholly_free_builds_plaque_and_a_paid_builds_plaque_each_drop_exactly_one_masons_mark() {
    let pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Diamond);
    let centre = (61, Y, 61);
    for free in [true, false] {
        let mut h = free_world();
        rungs(&mut h, free);
        let anchor = prepare_site(&mut h, 60);
        let mut inv = bag(if free { 0 } else { 9 });
        start(&mut h, anchor, &mut inv).unwrap();
        for _ in 0..5 {
            plan::tick_build_reporting(&mut h.server.world, anchor);
        }
        let done = plan::complete_build(&mut h.server.world, anchor).expect("done");
        assert_eq!(done.plaque, Some(centre), "free {free}");
        assert_eq!(h.get_block(centre.0, centre.1, centre.2), block::ARCHITECT_PLAQUE);
        assert!(!h.server.world.is_free_cell(centre.0, centre.1, centre.2), "free {free}: the plaque is written paid");
        h.server.players[0].inventory.set_slot(1, Some(ItemStack::new_tool(pick.clone())));
        h.server.players[0].hotbar_slot = 1;
        let y = h.break_held(centre);
        assert_eq!(y.drops, vec![ItemStack::new_block(block::ARCHITECT_PLAQUE, 1)], "free {free}: exactly one Mason's Mark");
    }
}

/// [D] (S3, review of C3b, 2026-11-18) item 4: two local seats confirm the same anchor before the first stamp.
/// The second is refused in placement validation before any material leaves its bag, and the first build's
/// locked materials are still the only record.
#[test]
fn a_second_start_at_an_occupied_anchor_is_refused_before_any_material_is_taken() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let reg = crate::block::BlockRegistry::new();
    let mut first = bag(3);
    let mut second = bag(5);
    plan::start_build(&mut h.server.world, &reg, "survival", PlanData::debug_3x3_stone(), 0, anchor, &mut first, &ELSEWHERE).expect("the first seat starts");
    assert_eq!(locked_stone(&h, anchor), 3);
    let refused = plan::start_build(&mut h.server.world, &reg, "survival", PlanData::debug_3x3_stone(), 0, anchor, &mut second, &ELSEWHERE);
    assert_eq!(refused, Err(plan::BuildStartError::Placement(plan::PlacementCheck::BuildUnderway)));
    assert_eq!(stone_in(&second), 5, "nothing was taken from the second bag");
    assert_eq!(locked_stone(&h, anchor), 3, "and the first build's lock is intact");
    assert!(!plan::placement_check_message(plan::PlacementCheck::BuildUnderway).is_empty());
}

/// [D] (S3, review of C3b, 2026-11-18) item 5: a cancellation whose refund does not fit the bag hands the rest
/// back for spilling, exactly once, through the leftovers path.
#[test]
fn a_cancelled_build_spills_the_refund_that_does_not_fit_exactly_once() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let mut inv = bag(3);
    start(&mut h, anchor, &mut inv).unwrap();
    assert_eq!(locked_stone(&h, anchor), 3);
    // A full bag: tools everywhere but slot 0, which holds 62 stones (room for two).
    for i in 1..36 {
        inv.set_slot(i, Some(ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Wood))));
    }
    inv.set_slot(0, Some(ItemStack::new_block(block::STONE, 62)));
    let rest = plan::cancel_build(&mut h.server.world, anchor, &mut inv);
    assert_eq!(stone_in(&inv), 64, "two of the three fit");
    let units: u32 = rest.iter().map(|s| u32::from(s.count)).sum();
    assert_eq!((rest.len(), units), (1, 1), "one stone is handed back: {rest:?}");
    let mut ecs = hecs::World::new();
    plan::spill_leftovers(&mut ecs, anchor, rest);
    let on_ground: u32 = ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, it)| matches!(it.stack.item, Item::Block(b) if b == block::STONE))
        .map(|(_, it)| u32::from(it.stack.count))
        .sum();
    assert_eq!(on_ground, 1, "and thrown once");
    // The anchor is gone: a second cancel hands out nothing.
    assert!(plan::cancel_build(&mut h.server.world, anchor, &mut inv).is_empty());
    assert_eq!(stone_in(&inv), 64);
}

/// [D] (S3, review of C3b, 2026-11-18) item 6: materials are verified and locked in block-id order, whatever
/// the map's order: the first shortage a refusal names, and the order of the locked stacks. Many keys, many
/// maps (each with its own hash order, built in both insertion orders), fed to the production function.
#[test]
fn verification_and_locking_follow_block_id_order_whatever_the_map_order() {
    let ids: Vec<block::BlockId> = (1..=14).collect();
    let short_from = 4; // ids 1..=3 are held, the rest are not
    let make = |forward: bool| {
        let mut m = ahash::AHashMap::new();
        let order: Vec<_> = if forward { ids.clone() } else { ids.iter().rev().copied().collect() };
        for b in order {
            m.insert(b, 2u32);
        }
        m
    };
    let mut held = Inventory::new();
    for &b in &ids[..3] {
        let _ = held.add_item(ItemStack::new_block(b, 2));
    }
    for attempt in 0..8 {
        let res = plan::lock_materials_for_mode("survival", &make(attempt % 2 == 0), &mut held.clone());
        assert_eq!(res.unwrap_err(), plan::BuildStartError::MissingMaterials(short_from, 2, 0), "attempt {attempt}: the lowest short id is named");
    }
    let mut rich = Inventory::new();
    for &b in &ids {
        let _ = rich.add_item(ItemStack::new_block(b, 2));
    }
    for attempt in 0..8 {
        let locked = plan::lock_materials_for_mode("survival", &make(attempt % 2 == 0), &mut rich.clone()).expect("enough");
        let order: Vec<block::BlockId> = locked.iter().filter_map(|s| if let Item::Block(b) = s.item { Some(b) } else { None }).collect();
        assert_eq!(order, ids, "attempt {attempt}: locked in id order");
    }
}

/// [D] (S3, review of C3b, 2026-11-18) item 7: a cell is drawn where it is stamped, and a build counts only when
/// a cell of it holds its planned block at completion, read off the world.
#[test]
fn the_ghost_draws_where_the_stamp_writes_and_a_build_counts_only_when_a_cell_stands() {
    // The one destination function, at every rotation, is where the stamp writes.
    let mut h = free_world();
    let anchor = prepare_site(&mut h, 60);
    let design = plank_row();
    let reg = crate::block::BlockRegistry::new();
    let mut inv = bag(0);
    for rot in 0..4u8 {
        let mut hh = free_world();
        let a = prepare_site(&mut hh, 60);
        let mut wanted: Vec<Cell> = plan::rotate_cells(&design.cells, rot, design.width, design.depth)
            .iter()
            .map(|c| plan::stamp_destination(a, c))
            .collect();
        wanted.sort_unstable();
        assert!(wanted.iter().all(|c| c.1 == a.1 + 1), "rot {rot}: one above the foundation cell");
        let mut inv = bag(0);
        plan::start_build(&mut hh.server.world, &reg, "survival", design.clone(), rot, a, &mut inv, &ELSEWHERE).expect("starts");
        hh.server.world.authors.set_starter(a, Some(&GUEST));
        let mut placed: Vec<Cell> = Vec::new();
        for _ in 0..3 {
            placed.extend(plan::tick_build_reporting(&mut hh.server.world, a).placed.into_iter().map(|(x, y, z, _)| (x, y, z)));
        }
        placed.sort_unstable();
        assert_eq!(placed, wanted, "rot {rot}: the stamp writes where the ghost draws");
    }
    // A build that skipped every cell (the Place slipped) counts for nothing; one that has a cell standing counts.
    let count = |h: &TestHost, p: &PlanData| h.server.world.plan_builds.counts(&crate::plan_builds::build_key(p)).built;
    let stones = PlanData::debug_3x3_stone();
    start(&mut h, anchor, &mut inv).unwrap();
    rungs(&mut h, false);
    for _ in 0..5 {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    plan::complete_build(&mut h.server.world, anchor).expect("done");
    assert_eq!(count(&h, &stones), 0, "nothing was built: no credit");
    // The same slip, but a stone of the Plan already stands where its first cell goes (settled, never stamped).
    let mut h = free_world();
    let anchor = prepare_site(&mut h, 60);
    let mut inv = bag(0);
    start(&mut h, anchor, &mut inv).unwrap();
    h.server.world.place_player_block_as_deciding(60, Y, 60, block::STONE, Some(&GUEST), true);
    rungs(&mut h, false);
    for _ in 0..5 {
        plan::tick_build_reporting(&mut h.server.world, anchor);
    }
    plan::complete_build(&mut h.server.world, anchor).expect("done");
    assert_eq!(count(&h, &stones), 1, "one cell holds its block: the build counts");
}

#[test]
fn stopping_with_a_chest_uses_only_the_unspent_lock_and_preserves_provenance() {
    use crate::plan_stop::{choices, stop};
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let at = prepare_site(&mut h, edge - 2);
    let mut inv = bag(3);
    start(&mut h, at, &mut inv).unwrap();
    let w = &mut h.server.world;
    let chest = (at.0 - 1, Y, at.2);
    w.set_block(chest.0, chest.1, chest.2, block::CHEST);
    w.insert_chest(chest, crate::chest::ChestData::new());
    let job = choices(w, chest, &GUEST)[0];
    let step = plan::tick_build_reporting(w, at);
    assert_eq!(step.placed.len(), 2);
    let before: Vec<_> = step.placed.iter().map(|&(x, y, z, _)| (w.is_free_cell(x, y, z), w.author_at(x, y, z).cloned())).collect();
    let paid = before.iter().filter(|(free, _)| !free).count();
    stop(w, chest, &GUEST, job).unwrap();
    let returned = w.chest_at(chest).unwrap().slots[0].as_ref().unwrap();
    assert_eq!(returned.item, Item::Block(block::STONE));
    assert_eq!(usize::from(returned.count) + paid, 3, "the free cells are worth no return");
    for (&(x, y, z, _), state) in step.placed.iter().zip(before) {
        assert_eq!(w.get_block(x, y, z), block::STONE);
        assert_eq!((w.is_free_cell(x, y, z), w.author_at(x, y, z).cloned()), state);
    }

    // A crash left two free blocks and one paid block standing ahead of the
    // saved cursor. The restore debits exactly that paid block.
    let (mut h, at, _) = after_a_cut([true, true, false], 1);
    let w = &mut h.server.world;
    plan::presettle_on_restore(w);
    assert!(w.presettled.contains_key(&at));
    w.set_block(chest.0, chest.1, chest.2, block::CHEST);
    w.insert_chest(chest, crate::chest::ChestData::new());
    let job = choices(w, chest, &GUEST)[0];
    stop(w, chest, &GUEST, job).unwrap();
    assert_eq!(w.chest_at(chest).unwrap().occupied(), 0);
    assert!(!w.presettled.contains_key(&at));
}
