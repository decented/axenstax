//! Tier 3 S6a step F3c — the plaque window's press under a changed line (local GPU): a seat turned away, a
//! wall put on the line, a Reach Claw put away; the copy button under a 32-link lineage on a split
//! viewport; the tip control in seat 1's window. Rigs from `plaque_window` (F3b).
use super::plaque_window::{
    boot, click_point, copies, design, look_at, open_seat_0, painted, paper, paper_count, plaque_ahead, second_seat,
    shown_all, shown_at, tap_a,
};
use super::*;
use crate::block;
use crate::item::{ItemStack, MaterialId};
use crate::local_routing::LocalRouting;
use crate::plan::{ArchitectPlaqueData, DerivationLink};
use crate::plan_ui::{PRESS_A, TAKE_A_COPY};
use glam::Vec3;

fn bag(hg: &HeadlessGame, seat: usize) -> Vec<Option<ItemStack>> {
    hg.state.players[seat].inventory.slots_iter().map(|s| s.cloned()).collect()
}

/// `a_seat_that_has_turned_away_takes_nothing_until_it_looks_back` — a controller seat standing still with
/// a clear line turns its camera away with the window open and presses A: paper and inventory unchanged;
/// it turns back and one press buys one copy.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_that_has_turned_away_takes_nothing_until_it_looks_back() {
    let mut hg = boot("turned-away", LocalRouting::Standalone);
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Turned", 3));
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    assert!(shown_at(&hg, PRESS_A).is_some(), "seat 1's window offers the copy");
    hg.state.players[1].camera.yaw += std::f32::consts::PI;
    let before = bag(&hg, 1);
    tap_a(&mut hg, 0);
    assert_eq!(bag(&hg, 1), before, "turned away: paper and inventory unchanged");
    assert_eq!(hg.state.players[1].pending_plaque, Some(cell), "the window stays");
    look_at(&mut hg, 1, cell);
    hg.frames(2);
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "looked back: one press, one copy");
}

/// `a_wall_placed_between_the_seat_and_the_plaque_stops_the_copy_until_it_is_removed` — stone is put on
/// seat 1's line while its window is open (written into the world, as another seat's placement lands):
/// A takes nothing and the plaque, the price line and the held item are unchanged; with the stone gone,
/// one press buys.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_wall_placed_between_the_seat_and_the_plaque_stops_the_copy_until_it_is_removed() {
    let mut hg = boot("wall", LocalRouting::Standalone);
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Walled", 3));
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].hotbar_slot = 5;
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    let wall = (cell.0, cell.1, cell.2 + 1);
    hg.state.world.set_block(wall.0, wall.1, wall.2, block::STONE);
    hg.frames(2);
    let (before, held) = (bag(&hg, 1), hg.state.players[1].inventory.hotbar_slot(5).cloned());
    tap_a(&mut hg, 0);
    assert_eq!(bag(&hg, 1), before, "a wall on the line: nothing taken");
    assert_eq!(hg.state.players[1].inventory.hotbar_slot(5).cloned(), held, "the held item unchanged");
    assert_eq!(hg.state.world.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE, "the plaque unchanged");
    assert!(shown_at(&hg, crate::plan_copy::COSTS_ONE_PAPER).is_some(), "the price line unchanged");
    hg.state.world.set_block(wall.0, wall.1, wall.2, block::AIR);
    hg.frames(2);
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "the wall gone: one press buys");
}

/// `a_seat_holding_a_reach_claw_copies_from_the_plaque_it_could_open_and_not_after_putting_the_claw_away` —
/// a plaque face 6.75 blocks off along z, its centre 7.25, seat 0 standing still: holding the claw, the
/// right-click opens the window and the drawn button buys (a distance-to-centre check would refuse);
/// with the claw put away, the same click buys nothing.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_holding_a_reach_claw_copies_from_the_plaque_it_could_open_and_not_after_putting_the_claw_away() {
    let mut hg = boot("claw", LocalRouting::Standalone);
    let p = hg.state.players[0].player.pos;
    let feet = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let eye_h = hg.state.players[0].player.eye_pos().y - p.y;
    let cell = (feet.0, (p.y + eye_h).floor() as i32, feet.2 - 8);
    let w = &mut hg.state.world;
    for z in cell.2 - 1..=feet.2 + 1 {
        w.set_block(cell.0, feet.1 - 1, z, block::STONE);
        for y in feet.1..feet.1 + 3 {
            w.set_block(cell.0, y, z, block::AIR);
        }
    }
    w.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
    let plan = design("Clawed", 3);
    w.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&plan));
    crate::plan_keep::install_built(w, cell, &plan);
    let award = crate::plan_wash::washed(&plan);
    hg.state.players[0].player.pos = Vec3::new(cell.0 as f32 + 0.5, p.y, cell.2 as f32 + 0.5 + 7.25);
    hg.state.players[0].player.velocity = Vec3::ZERO;
    let eye = hg.state.players[0].player.eye_pos();
    assert!((eye.z - (cell.2 as f32 + 1.0) - 6.75).abs() < 1e-3, "the face 6.75 off");
    hg.state.players[0].inventory.set_slot(0, Some(ItemStack::new_material(MaterialId::ReachClaw, 1)));
    hg.state.players[0].inventory.set_slot(1, Some(paper(2)));
    hg.state.players[0].hotbar_slot = 0;
    look_at(&mut hg, 0, cell);
    let held = crate::item::Item::Material(MaterialId::ReachClaw);
    let reach = crate::game_loop::seat_reach(Some(&held));
    assert!(reach > 6.76 && reach < 7.25, "the claw's reach lies between the face and the centre: {reach}");
    open_seat_0(&mut hg, cell);
    let at = shown_at(&hg, TAKE_A_COPY).expect("the button").center();
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "holding the claw: one copy");
    hg.state.players[0].hotbar_slot = 7;
    hg.frames(2);
    let before = bag(&hg, 0);
    click_point(&mut hg, at);
    assert_eq!(bag(&hg, 0), before, "the claw put away: nothing");
}

/// A 32-link chain: 31 ancestors by distinct authors, then the plan's own link.
fn long_row(plan: &crate::plan::PlanData) -> ArchitectPlaqueData {
    let own = plan.derivation_chain[0].clone();
    let mut chain: Vec<DerivationLink> = (0..31)
        .map(|i| DerivationLink { author_npub: format!("npub1author{i:02}qqqqqqqqqqqqqqqqqqqqqqqqq"), plan_name: format!("Ancestor {i}"), ..own.clone() })
        .collect();
    chain.push(own);
    ArchitectPlaqueData { chain, ..ArchitectPlaqueData::from_plan(plan) }
}

/// `the_copy_button_is_reachable_under_a_thirty_two_link_lineage_on_a_split_viewport` — two seats, each
/// window over a 32-link lineage: both buttons are drawn wholly inside their clip, seat 1's to the right;
/// seat 0's drawn button is clicked and buys, and seat 1's A buys for seat 1.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_copy_button_is_reachable_under_a_thirty_two_link_lineage_on_a_split_viewport() {
    let mut hg = boot("long-row", LocalRouting::Standalone);
    second_seat(&mut hg);
    let p0 = design("Long Zero", 3);
    let p1 = design("Long One", 4);
    let (cell0, award0) = plaque_ahead(&mut hg, 0, &p0);
    let (cell1, award1) = plaque_ahead(&mut hg, 1, &p1);
    hg.state.world.architect_plaques.insert(cell0, long_row(&p0));
    hg.state.world.architect_plaques.insert(cell1, long_row(&p1));
    for seat in 0..2 {
        hg.state.players[seat].inventory.set_slot(5, Some(paper(2)));
    }
    open_seat_0(&mut hg, cell0);
    hg.state.players[1].pending_plaque = Some(cell1);
    hg.frames(4);
    let buttons = shown_all(&hg, TAKE_A_COPY);
    assert_eq!(buttons.len(), 2, "both buttons drawn inside their clip: {:?}", painted(&hg).len());
    let seat1 = shown_at(&hg, PRESS_A).expect("seat 1's window").center().x;
    assert!(buttons[0].max.x < buttons[1].min.x && seat1 > buttons[0].max.x, "one in each seat, seat 1's on the right: {buttons:?}");
    click_point(&mut hg, buttons[0].center());
    assert_eq!(copies(&hg, 0), vec![crate::plan_copy::handed_unmarked(&award0)], "seat 0's button buys");
    tap_a(&mut hg, 0);
    assert_eq!(copies(&hg, 1), vec![crate::plan_copy::handed_unmarked(&award1)], "seat 1's A buys");
}

/// `a_pointer_press_takes_a_copy_only_in_seat_zeros_window`'s tip-control leg — on a legacy plaque with a
/// named author and tips enabled, a press on seat 1's visible tip control fires no tip (no toast, its
/// window stays), and the same control in seat 0's window does.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_pointer_press_on_seat_ones_tip_control_fires_no_tip() {
    let mut hg = boot("tip-leg", LocalRouting::Standalone);
    second_seat(&mut hg);
    hg.state.sats_policy.bitcoin_enabled = true;
    for seat in 0..2 {
        hg.state.players[seat].charter_allows_sats = true;
    }
    let plan = design("Tipped", 3);
    let (cell0, _) = plaque_ahead(&mut hg, 0, &plan);
    let (cell1, _) = plaque_ahead(&mut hg, 1, &plan);
    let link = DerivationLink { author_npub: "npub1legacyauthorqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq".into(), ..plan.derivation_chain[0].clone() };
    for cell in [cell0, cell1] {
        hg.state.world.architect_plaques.insert(cell, ArchitectPlaqueData { chain: vec![link.clone()], ..ArchitectPlaqueData::from_plan(&plan) });
    }
    open_seat_0(&mut hg, cell0);
    hg.state.players[1].pending_plaque = Some(cell1);
    hg.frames(4);
    let tips = shown_all(&hg, "Tip 1 sat");
    assert_eq!(tips.len(), 2, "each window draws its tip control");
    hg.state.toast = None;
    click_point(&mut hg, tips[1].center());
    assert!(hg.state.toast.is_none(), "seat 1's tip control fires nothing");
    assert_eq!(hg.state.players[1].pending_plaque, Some(cell1));
    click_point(&mut hg, tips[0].center());
    assert!(hg.state.toast.is_some(), "seat 0's fires its tip");
}
