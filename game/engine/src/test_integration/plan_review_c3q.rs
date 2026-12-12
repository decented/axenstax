//! Tier 3 S3 step C3q (the live-play findings of the review of C3c) — a commission claims its site before it
//! takes any material and a Builder drives only its own anchor, a commission refund counts the actual
//! remainder, a free match in a commission is refunded, the plaque is the Tier 2 plaque again, the ghost's price
//! is current for every seat and Auto debits only the price it showed, a guide uses the stamp's destinations,
//! a settlement writes nothing, and the cancel's refund order is deterministic. Every rule is marked
//! "[D] (S3, review of C3c, 2026-11-19)" in the code and the spec (§6.2, §7.5, §11.2).

use super::builder::{cell, fixture_plan, make_commission, spawn_builder_at};
use super::free_provenance::{free_world, key, rungs};
use super::plan_paid_cells::{bag, first_x_outside, locked_stone, prepare_site, stone_in};
use crate::authorship::AuthorKey;
use crate::block;
use crate::build_guide::{self, BuildGuide, CellStatus};
use crate::build_steps::StepMode;
use crate::builder::{self, BuilderCredit, CommissionRefusal, CommissionStatus, CommissionTickAction, FailureReason};
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::places::state::Cell;
use crate::plan::{self, CapturedCell, ConstructionAnchorData, PlanData};
use crate::test_harness::TestHost;
use crate::villager::VillagerComponent;
use crate::world::World;

const GUEST: AuthorKey = AuthorKey::Local(1);
const Y: i32 = 64;
const ELSEWHERE: [(i32, i32, i32); 1] = [(1000, 1000, 1000)];

fn two_stones() -> PlanData {
    fixture_plan(vec![cell(0, 0, 0, block::STONE), cell(1, 0, 0, block::STONE)])
}

fn anchor_data(plan: PlanData, anchor: Cell, locked: Vec<ItemStack>, credit: Option<BuilderCredit>) -> ConstructionAnchorData {
    ConstructionAnchorData {
        plan,
        rotations: 0,
        anchor,
        placed_index: 0,
        locked_materials: locked,
        is_creative_build: credit.is_some(),
        pace_divider: 1,
        pace_counter: 0,
        builder_credit: credit,
    }
}

fn credit_of(npub: &str) -> BuilderCredit {
    BuilderCredit { villager_name: "Villager #1".to_string(), village_name: None, commissioner_npub: npub.to_string() }
}

fn attach(ecs: &mut hecs::World, villager: hecs::Entity, commission: builder::BuilderCommission) {
    ecs.get::<&mut VillagerComponent>(villager).unwrap().commission = Some(commission);
}

fn commission_cleared(ecs: &hecs::World, villager: hecs::Entity) -> bool {
    ecs.get::<&VillagerComponent>(villager).map(|vc| vc.commission.is_none()).unwrap_or(true)
}

/// [D] (S3, review of C3c, 2026-11-19) item 4: two seats pick the same commission site. The first confirmation
/// claims it (its Builder is headed there before any anchor exists); the second is refused with its bag
/// untouched. A site where a build already stands (a seat's self-build) is refused the same way, and a
/// different site is the control (accepted, and it takes the materials).
#[test]
fn two_seats_picking_the_same_commission_site_the_second_confirmation_is_refused_with_nothing_taken() {
    let mut world = World::new();
    let mut ecs = hecs::World::new();
    let plan = two_stones();
    let site = [10, 64, 10];
    let first = spawn_builder_at(&mut ecs, glam::Vec3::new(0.5, 64.0, 0.5), [0, 64, 0]);
    let _second = spawn_builder_at(&mut ecs, glam::Vec3::new(3.5, 64.0, 0.5), [3, 64, 0]);
    let mut seat_a = bag(2);
    let mut seat_b = bag(2);
    let locked = builder::confirm_commission_site(&world, &ecs, &plan, site, &mut seat_a).expect("the first confirmation");
    assert_eq!((locked, stone_in(&seat_a)), (vec![(block::STONE, 2)], 0), "it took its two stones");
    let mut commission = make_commission(plan.clone(), site, [0, 64, 0]);
    commission.locked_materials = vec![(block::STONE, 2)];
    attach(&mut ecs, first, commission);

    // The second seat, same site, before the Builder has arrived (no anchor yet).
    assert_eq!(builder::confirm_commission_site(&world, &ecs, &plan, site, &mut seat_b), Err(CommissionRefusal::SiteTaken));
    assert_eq!(stone_in(&seat_b), 2, "nothing was taken from the second bag");
    // A different site is fine, and pays.
    let other = builder::confirm_commission_site(&world, &ecs, &plan, [30, 64, 10], &mut seat_b).expect("another site");
    assert_eq!((other, stone_in(&seat_b)), (vec![(block::STONE, 2)], 0));

    // A build already standing at the site (a seat's self-build) refuses it too, with the bag untouched.
    world.construction_anchors.insert((50, 64, 50), anchor_data(plan.clone(), (50, 64, 50), Vec::new(), None));
    let mut seat_c = bag(2);
    assert_eq!(builder::confirm_commission_site(&world, &ecs, &plan, [50, 64, 50], &mut seat_c), Err(CommissionRefusal::SiteTaken));
    assert_eq!(stone_in(&seat_c), 2);
    // And a short bag is still the old refusal, for a free site.
    let mut seat_d = bag(1);
    assert_eq!(
        builder::confirm_commission_site(&world, &ecs, &plan, [70, 64, 70], &mut seat_d),
        Err(CommissionRefusal::Short(block::STONE, 2, 1))
    );
}

/// [D] (S3, review of C3c, 2026-11-19) item 4: a Builder that arrives and finds an anchor that is not its own
/// commission's (a seat's self-build, another commission's, or the same commissioner's other design) refunds its
/// commission in full through the existing refund path, stands down and NEVER ticks that anchor: its cursor, its
/// locked materials and the cells around it are untouched. Entering `Building` already (the old behaviour after
/// a skipped insertion) is refused the same way. Its own anchor is the control: it is driven.
#[test]
fn a_builder_that_finds_another_builds_anchor_refunds_in_full_and_never_ticks_it() {
    let site = (10, 64, 10);
    let foreign: [(&str, Option<BuilderCredit>); 2] = [
        ("a seat's self-build", None),
        ("another commissioner's build", Some(credit_of("local-player-1"))),
    ];
    for status in [CommissionStatus::PathingToSite, CommissionStatus::Building { progress: 0 }] {
        for (what, credit) in foreign.clone() {
            let mut world = World::new();
            let mut ecs = hecs::World::new();
            let plan = two_stones();
            world.construction_anchors.insert(site, anchor_data(plan.clone(), site, vec![ItemStack::new_block(block::STONE, 2)], credit));
            let villager = spawn_builder_at(&mut ecs, glam::Vec3::new(10.5, 64.0, 10.5), [0, 64, 0]);
            let mut commission = make_commission(plan, [site.0, site.1, site.2], [0, 64, 0]);
            commission.status = status.clone();
            commission.locked_materials = vec![(block::STONE, 2)];
            attach(&mut ecs, villager, commission.clone());
            let mut refund = None;
            for t in 1..=6 {
                for o in builder::process_builder_commissions(&mut ecs, &mut world, t, |_| true) {
                    assert!(o.placed.is_empty(), "{what}/{status:?}: nothing was placed: {:?}", o.placed);
                    if let CommissionTickAction::Refund(intent) = o.action {
                        refund = Some(intent);
                    }
                }
            }
            let intent = refund.unwrap_or_else(|| panic!("{what}/{status:?}: the commission is refunded"));
            assert_eq!(intent.reason, FailureReason::SiteTaken, "{what}/{status:?}");
            assert_eq!(intent.materials, commission.locked_materials, "{what}/{status:?}: in full");
            assert_eq!((intent.fee_sats, intent.fee_fraction), (commission.fee_sats, 1.0), "{what}/{status:?}: the fee in full");
            assert!(commission_cleared(&ecs, villager), "{what}/{status:?}: the Builder stands down");
            let anchor = &world.construction_anchors[&site];
            assert_eq!(anchor.placed_index, 0, "{what}/{status:?}: its cursor was never driven");
            assert_eq!(anchor.locked_materials, vec![ItemStack::new_block(block::STONE, 2)], "{what}/{status:?}: its materials are intact");
            assert_eq!(world.get_block(10, 65, 10), block::AIR, "{what}/{status:?}: no cell was stamped");
        }
    }
    // The control: the commission's own anchor (its commissioner, its design) is driven, never refunded.
    let mut world = World::new();
    let mut ecs = hecs::World::new();
    let plan = two_stones();
    world.construction_anchors.insert(site, anchor_data(plan.clone(), site, Vec::new(), Some(credit_of("local-player-0"))));
    let villager = spawn_builder_at(&mut ecs, glam::Vec3::new(10.5, 64.0, 10.5), [0, 64, 0]);
    let mut commission = make_commission(plan, [site.0, site.1, site.2], [0, 64, 0]);
    commission.status = CommissionStatus::Building { progress: 0 };
    attach(&mut ecs, villager, commission);
    let mut placed = 0;
    for t in 1..=4 {
        for o in builder::process_builder_commissions(&mut ecs, &mut world, t, |_| true) {
            assert!(!matches!(o.action, CommissionTickAction::Refund(_)), "its own anchor is never a refund");
            placed += o.placed.len();
        }
    }
    assert_eq!(placed, 2, "its own anchor is driven");
}

/// [D] (S3, review of C3c, 2026-11-19) item 5: a refund counts what `add_item` actually could not place. Two
/// planks come back with room for one in the bag: one goes in, ONE is the overflow, and the player ends with
/// exactly two more (the bag's one and the overflow's one), not three.
#[test]
fn a_commission_refund_of_two_planks_with_room_for_one_hands_back_exactly_two() {
    let mut inv = Inventory::new();
    for i in 0..36 {
        let stack = if i == 0 { ItemStack::new_block(block::OAK_PLANKS, 63) } else { ItemStack::new_block(block::STONE, 64) };
        inv.set_slot(i, Some(stack));
    }
    let before = plan::inventory_block_count(&inv, block::OAK_PLANKS);
    let overflow = builder::refund_locked_materials(&[(block::OAK_PLANKS, 2)], &mut inv);
    assert_eq!(overflow, vec![(block::OAK_PLANKS, 1)], "only the plank that did not fit overflows");
    let in_bag = plan::inventory_block_count(&inv, block::OAK_PLANKS) - before;
    let spilled: u32 = overflow.iter().map(|&(_, n)| n).sum();
    assert_eq!(in_bag + spilled, 2, "the player ends with exactly the two planks of the refund");
    // A stack that is wholly beyond the first chunk is counted too (300 units: a 255 chunk, then 45).
    let mut empty = Inventory::new();
    for i in 0..36 {
        empty.set_slot(i, Some(ItemStack::new_block(block::STONE, 64)));
    }
    let overflow = builder::refund_locked_materials(&[(block::OAK_PLANKS, 300)], &mut empty);
    assert_eq!(overflow, vec![(block::OAK_PLANKS, 300)], "a full bag returns everything, the later chunks included");
}

/// [D] (S3, review of C3c, 2026-11-19) item 6: a commission paid for every cell outside the anchor. A FREE block
/// that stands at one of its cells (a hand placement that cost nothing) took none of the commission's materials,
/// so its unit is reported to the commission's refund path once (`skipped_materials`), and nothing is stamped
/// over it. A PAID block standing at the other cell keeps the commission's unit (the self-build rule), so only
/// the free one is refunded.
#[test]
fn a_free_block_standing_at_a_commissioned_cell_is_refunded_once() {
    let mut h = free_world();
    let anchor = (60, 63, 60);
    let plan = two_stones();
    h.server.world.set_block(60, 63, 60, block::DIRT);
    h.server.world.set_block(61, 63, 60, block::DIRT);
    // Hand placements ahead of the Builder: the first free (the Place gives stone), the second paid.
    h.server.world.place_player_block_as_deciding(60, Y, 60, block::STONE, None, true);
    h.server.world.place_player_block_as_deciding(61, Y, 60, block::STONE, None, false);
    h.server.world.construction_anchors.insert(anchor, anchor_data(plan.clone(), anchor, Vec::new(), Some(credit_of("local-player-0"))));
    let villager = spawn_builder_at(&mut h.server.ecs, glam::Vec3::new(60.5, 64.0, 60.5), [0, 64, 0]);
    let mut commission = make_commission(plan, [anchor.0, anchor.1, anchor.2], [0, 64, 0]);
    commission.status = CommissionStatus::Building { progress: 0 };
    attach(&mut h.server.ecs, villager, commission);
    let mut refunded: Vec<(block::BlockId, u32)> = Vec::new();
    for t in 1..=12 {
        for o in builder::process_builder_commissions(&mut h.server.ecs, &mut h.server.world, t, |_| true) {
            assert!(o.placed.is_empty(), "both cells hold their block: nothing is stamped over them");
            refunded.extend(o.skipped_materials);
        }
    }
    assert_eq!(refunded, vec![(block::STONE, 1)], "the free block's unit comes back once; the paid block keeps its unit");
}

/// Tier 3 S9-1 recheck (Codex, item 1) — a saved Plan body holding a Ribbon cell (only the dev build before the
/// fix could save one reaches a commission without a Plan file's admission). The stamp skips the Ribbon cell, and
/// neither the skipped-cell refund nor a refund of locked materials hands a Ribbon or a Work Plaque back
/// (`works::never_an_item`, the shared skip).
#[test]
fn a_commission_over_a_ribbon_cell_refunds_no_never_item() {
    let mut h = free_world();
    let anchor = (60, 63, 60);
    let plan = fixture_plan(vec![cell(0, 0, 0, block::STONE), cell(1, 0, 0, block::RIBBON)]);
    h.server.world.set_block(60, 63, 60, block::DIRT);
    h.server.world.set_block(61, 63, 60, block::DIRT);
    h.server.world.construction_anchors.insert(anchor, anchor_data(plan.clone(), anchor, Vec::new(), Some(credit_of("local-player-0"))));
    let villager = spawn_builder_at(&mut h.server.ecs, glam::Vec3::new(60.5, 64.0, 60.5), [0, 64, 0]);
    let mut commission = make_commission(plan, [anchor.0, anchor.1, anchor.2], [0, 64, 0]);
    commission.status = CommissionStatus::Building { progress: 0 };
    attach(&mut h.server.ecs, villager, commission);
    let mut refunded: Vec<(block::BlockId, u32)> = Vec::new();
    for t in 1..=12 {
        for o in builder::process_builder_commissions(&mut h.server.ecs, &mut h.server.world, t, |_| true) {
            refunded.extend(o.skipped_materials);
        }
    }
    assert_ne!(h.server.world.get_block(61, Y, 60), block::RIBBON, "the stamp skips the Ribbon cell");
    assert!(!refunded.iter().any(|(b, _)| crate::works::never_an_item(*b)), "no never item is refunded: {refunded:?}");
    let mut inv = Inventory::new();
    let overflow = builder::refund_locked_materials(&[(block::RIBBON, 2), (block::WORK_PLAQUE, 1), (block::STONE, 1)], &mut inv);
    assert!(overflow.is_empty(), "nothing spills");
    for b in crate::works::NEVER_AN_ITEM {
        assert_eq!(plan::inventory_block_count(&inv, b), 0, "{b}: none in the bag");
    }
    assert_eq!(plan::inventory_block_count(&inv, block::STONE), 1, "the stone comes back");
}

/// [D] (S3, review of C3c, 2026-11-19) item 7: the plaque is the Tier 2 plaque again (see
/// `a_wholly_free_builds_plaque_and_a_paid_builds_plaque_each_drop_exactly_one_masons_mark`, in `plan_review_c3c`).
/// It converts to nothing: no recipe, Barter table or fuel names `ARCHITECT_PLAQUE` (a source search found none),
/// and the three fuel tables are pinned here.
#[test]
fn the_plaque_burns_in_no_fire() {
    let id = block::ARCHITECT_PLAQUE;
    assert_eq!(crate::campfire::fuel_value(None, Some(id)), None, "no campfire fuel");
    assert_eq!(crate::furnace::fuel_value(None, Some(id)), None, "no furnace fuel");
    assert_eq!(crate::building_variants::fuel_ticks(id), None, "no building-variant fuel");
}

/// [D] (S3, review of C3c, 2026-11-19) item 8: the ghost's quote is the destination's CURRENT initial lock, from
/// the same call as the tint. A Place slips while the ghost is held still: the quote, the rendered line and the
/// tint all change (three stones to nine). Auto then refuses to debit a price it did not show: the bag and the
/// world are untouched and the new quote comes back for the panel to ask again; with the new quote it debits.
#[test]
fn the_ghost_price_follows_a_place_that_slips_and_auto_never_debits_a_price_it_did_not_show() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let anchor = prepare_site(&mut h, edge - 2);
    let design = PlanData::debug_3x3_stone();
    let reg = crate::block::BlockRegistry::new();
    let frame = |h: &TestHost, inv: &Inventory| plan::ghost_frame(&h.server.world, &reg, &design, anchor, 0, &ELSEWHERE, false, inv, false);

    let before = frame(&h, &bag(3));
    assert_eq!(before.quote, vec![(block::STONE, 3)]);
    assert!(before.sufficient);
    assert_eq!(before.tint, plan::GhostTint::Green);
    assert_eq!(crate::plan_ui::ghost_price_line(&before.quote, &reg), "Locks at the start: 3\u{00D7} Stone.");

    rungs(&mut h, false); // the Place slips while the ghost is still: same anchor, same turn
    let after = frame(&h, &bag(3));
    assert_eq!(after.quote, vec![(block::STONE, 9)], "the quote follows the slip");
    assert!(!after.sufficient);
    assert_eq!(after.tint, plan::GhostTint::Yellow);
    assert_eq!(crate::plan_ui::ghost_price_line(&after.quote, &reg), "Locks at the start: 9\u{00D7} Stone.");
    assert_ne!(before.quote, after.quote, "the price shown changed");

    // The Auto panel kept the first quote; the bag holds enough for the new price.
    let mut inv = bag(9);
    let refused = plan::start_quoted_build(&mut h.server.world, &reg, "survival", design.clone(), 0, anchor, &mut inv, &ELSEWHERE, &before.quote);
    assert_eq!(refused, Err(plan::BuildStartError::PriceChanged(vec![(block::STONE, 9)])), "it asks again with the new quote");
    assert_eq!(stone_in(&inv), 9, "nothing was debited");
    assert!(h.server.world.construction_anchors.is_empty(), "and no build was started");
    let started = plan::start_quoted_build(&mut h.server.world, &reg, "survival", design.clone(), 0, anchor, &mut inv, &ELSEWHERE, &after.quote);
    assert_eq!(started, Ok(anchor), "with the quote it shows now, it debits");
    assert_eq!((stone_in(&inv), locked_stone(&h, anchor)), (0, 9));
    // Creative locks nothing and is never refused for a price.
    let mut h = free_world();
    let anchor = prepare_site(&mut h, 60);
    let mut creative = bag(0);
    assert_eq!(
        plan::start_quoted_build(&mut h.server.world, &reg, "creative", design, 0, anchor, &mut creative, &ELSEWHERE, &[]),
        Ok(anchor)
    );
}

/// [D] (S3, review of C3c, 2026-11-19) item 9: a guide opened by the confirmation checks its first layer where
/// the stamp writes it (`plan::stamp_destination`, one above the anchor), and its "go and gather" list counts
/// only the paid destinations plus one of each block kind a free cell needs in hand.
#[test]
fn a_guide_opened_by_the_confirmation_uses_the_stamps_destinations_and_gathers_only_what_they_cost() {
    let mut h = free_world();
    let edge = first_x_outside(&h);
    let design = PlanData::debug_3x3_stone();
    // Positions: every cell of the guide stands at the stamp's destination, at every turn.
    let anchor = prepare_site(&mut h, edge - 2);
    for rot in 0..4u8 {
        let cells = plan::rotate_cells(&design.cells, rot, design.width, design.depth);
        let guide = BuildGuide::for_stamp("Stones".into(), [anchor.0, anchor.1, anchor.2], cells.clone(), StepMode::Layers, crate::plan::META_PLAN_VERSION);
        for c in &cells {
            let at = plan::stamp_destination(anchor, c);
            assert_eq!([guide.origin[0] + i32::from(c.rx), guide.origin[1] + i32::from(c.ry), guide.origin[2] + i32::from(c.rz)], [at.0, at.1, at.2], "rot {rot}");
        }
    }
    // A build that stands as stamped is Correct in every cell; the guide checks them where they stand.
    let cells = plan::rotate_cells(&design.cells, 0, design.width, design.depth);
    for c in &cells {
        let at = plan::stamp_destination(anchor, c);
        h.server.world.set_block(at.0, at.1, at.2, block::STONE);
    }
    let guide = BuildGuide::for_stamp("Stones".into(), [anchor.0, anchor.1, anchor.2], cells.clone(), StepMode::Layers, crate::plan::META_PLAN_VERSION);
    let statuses = guide.verify(|x, y, z| (h.server.world.get_block(x, y, z), h.server.world.meta_at(x, y, z)));
    assert!(statuses.iter().all(|(_, s)| *s == CellStatus::Correct), "every cell is Correct at the stamp's height: {statuses:?}");
    for c in &cells {
        let at = plan::stamp_destination(anchor, c);
        h.server.world.set_block(at.0, at.1, at.2, block::AIR);
    }

    // Gathering: six destinations are free, three are paid (nothing held).
    let guide = BuildGuide::for_stamp("Stones".into(), [anchor.0, anchor.1, anchor.2], cells.clone(), StepMode::Layers, crate::plan::META_PLAN_VERSION);
    assert_eq!(build_guide::gather_list(&guide, &h.server.world, |_| 0), vec![(block::STONE, 3)], "the paid three, not the nine");
    assert_eq!(build_guide::gather_list(&guide, &h.server.world, |_| 2), vec![(block::STONE, 1)], "two held: one short");
    assert!(build_guide::gather_list(&guide, &h.server.world, |_| 3).is_empty(), "three held: nothing to gather");
    // Wholly free destinations: nothing is paid, but a hand that holds none places nothing free, so ONE is asked for.
    let inside = prepare_site(&mut h, 60);
    let free_guide = BuildGuide::for_stamp("Stones".into(), [inside.0, inside.1, inside.2], cells, StepMode::Layers, crate::plan::META_PLAN_VERSION);
    assert_eq!(build_guide::gather_list(&free_guide, &h.server.world, |_| 0), vec![(block::STONE, 1)], "one of the kind, to hold");
    assert!(build_guide::gather_list(&free_guide, &h.server.world, |_| 1).is_empty(), "holding one is enough");
}

/// A 4 x 4 stone Plan (sixteen cells) in a row of foundations at (60, 63, 60), stones lifted off.
fn sixteen_stones(h: &mut TestHost) -> (PlanData, Cell) {
    let mut plan = PlanData::debug_3x3_stone();
    plan.width = 4;
    plan.depth = 4;
    plan.height = 1;
    plan.cells = (0..4u8).flat_map(|x| (0..4u8).map(move |z| CapturedCell { rx: x, ry: 0, rz: z, block_id: block::STONE, meta: 0 })).collect();
    for dx in 0..4 {
        for dz in 0..4 {
            h.server.world.set_block(60 + dx, Y - 1, 60 + dz, block::DIRT);
        }
    }
    (plan, (60, Y - 1, 60))
}

/// [D] (S3, review of C3c, 2026-11-19) item 10: a settlement writes nothing and changes no authorship: it does
/// not note the starter and does not touch the seen set. A replay over sixteen paid stones the starter placed by
/// hand (the seen set cleared by the reload) makes no Built row and no seen entry; the control stamps the same
/// sixteen from nothing, which does.
#[test]
fn a_replay_over_sixteen_hand_placed_paid_matches_makes_no_built_deed() {
    let cells: Vec<Cell> = (0..4).flat_map(|dx| (0..4).map(move |dz| (60 + dx, Y, 60 + dz))).collect();
    let run = |hand_placed: bool| -> (TestHost, usize) {
        let mut h = free_world();
        rungs(&mut h, false); // the Place's Stone is short: every stone is a paid one
        let (plan, anchor) = sixteen_stones(&mut h);
        if hand_placed {
            for c in &cells {
                h.server.world.place_player_block_as_deciding(c.0, c.1, c.2, block::STONE, Some(&GUEST), false);
            }
        }
        let mut data = anchor_data(plan, anchor, vec![ItemStack::new_block(block::STONE, 16)], None);
        data.is_creative_build = false;
        h.server.world.construction_anchors.insert(anchor, data);
        h.server.world.authors.set_starter(anchor, Some(&GUEST));
        for _ in 0..10 {
            plan::tick_build_reporting(&mut h.server.world, anchor);
        }
        let seen = cells.iter().filter(|c| crate::places::standing::seen_unkept_by(&h.server.world, **c, &GUEST)).count();
        (h, seen)
    };
    let (stamped, seen_after_stamp) = run(false);
    assert!(seen_after_stamp > 0, "control: a stamp of paid stones is noted for its starter ({seen_after_stamp})");
    assert!(stamped.server.world.places.places[&key()].pending.get(&GUEST).is_some(), "control: and makes the starter's row");
    let (replayed, seen_after_replay) = run(true);
    assert_eq!(seen_after_replay, 0, "a settlement touches no seen set");
    assert!(replayed.server.world.places.places[&key()].pending.get(&GUEST).is_none(), "and makes no Built row");
    assert!(cells.iter().all(|c| replayed.server.world.author_at(c.0, c.1, c.2) == Some(&GUEST)), "authorship is as it was");
}

/// [D] (S3, review of C3c, 2026-11-19) item 12: a cancel fills the bag in block-id order whatever order the
/// anchor saved its locked stacks in. The bag has ONE empty slot: with stone (id 1) before dirt (id 2) the stone
/// takes it and the dirt is the remainder, in either input order. The same production function is fed both orders.
#[test]
fn a_cancel_refunds_in_block_id_order_whatever_order_the_locked_stacks_were_saved_in() {
    let mut results = Vec::new();
    for dirt_first in [false, true] {
        let mut world = World::new();
        let anchor = (60, 63, 60);
        let mut locked = vec![ItemStack::new_block(block::STONE, 1), ItemStack::new_block(block::DIRT, 1)];
        if dirt_first {
            locked.reverse();
        }
        world.construction_anchors.insert(anchor, anchor_data(two_stones(), anchor, locked, None));
        let mut inv = Inventory::new();
        for i in 0..35 {
            inv.set_slot(i, Some(ItemStack::new_block(block::OAK_PLANKS, 64)));
        }
        let remainder = plan::cancel_build(&mut world, anchor, &mut inv);
        results.push((
            plan::inventory_block_count(&inv, block::STONE),
            plan::inventory_block_count(&inv, block::DIRT),
            remainder.iter().map(|s| (s.item.clone(), s.count)).collect::<Vec<(Item, u8)>>(),
        ));
    }
    assert_eq!(results[0], results[1], "both input orders end alike");
    assert_eq!(results[0], (1, 0, vec![(Item::Block(block::DIRT), 1)]), "stone took the last slot; the dirt is the remainder");
}
