//! Tier 3 S6a step F4 — the plaque window's presses after the review (local GPU): controller A buys what the
//! seat was shown in the last drawn frame (finding 1), and a click whose down and up come in one frame is not
//! lost (finding 8). F3b's rigs (`plaque_window.rs`) throughout.
use super::plaque_window::{boot, copies, design, open_seat_0, paper, paper_count, plaque_ahead, second_seat, shown_at, tap_a};
use super::*;
use crate::local_routing::LocalRouting;
use crate::plan_ui::TAKE_A_COPY;

/// Seat 1 (its pad is pad 0: seat 0 is the keyboard) with two paper and its window open at a plaque of
/// `plan`, drawn for three frames.
fn seat_one_window(tag: &str, plan: &crate::plan::PlanData) -> (HeadlessGame, (i32, i32, i32), crate::plan::PlanData) {
    let mut hg = boot(tag, LocalRouting::Standalone);
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, plan);
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    (hg, cell, award)
}

/// Decision 9, the controller leg (review finding 1) — seat 1's window shows design A; another design with
/// the same two-word name is finished over the same plaque before the A press. The press submits what was
/// drawn (A), so the rule answers `LookAgain`: nothing is debited and no Plan is taken. The next press buys B.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_shown_one_design_is_not_sold_another_built_over_the_plaque_before_the_press() {
    let (a, b) = (design("Twin Tower", 3), design("Twin Tower", 4));
    assert_ne!(crate::plan::marker(&crate::plan_wash::washed(&a)), crate::plan::marker(&crate::plan_wash::washed(&b)), "two designs");
    let (mut hg, cell, _) = seat_one_window("a-swap", &a);
    hg.state.world.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&b));
    crate::plan_keep::install_built(&mut hg.state.world, cell, &b);
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "shown A, built B: nothing taken");
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some(crate::plan_copy::CopyRefusal::LookAgain.words()), "look again");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_wash::washed(&b)]), "the next press buys B");
}

/// Decision 9, the controller leg (review finding 1) — seat 1's window shows "Free here" (a Creative world);
/// the price rises to one paper (the world turned Survival) before the A press. The press submits what was
/// drawn (free), so the rule answers `LookAgain` and takes no paper; the next press pays one. (A free-Wood
/// Place in a `HeadlessGame` is left; the price rise here is the Creative switch F3b's click test uses.)
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_shown_free_is_not_charged_when_the_price_rises_before_its_a_press() {
    let mut hg = boot("a-price", LocalRouting::Standalone);
    hg.state.is_creative = true;
    hg.state.world.places.creative = true;
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Free Then Paid", 3));
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    assert!(shown_at(&hg, crate::plan_copy::FREE_HERE).is_some(), "shown free");
    hg.state.is_creative = false;
    hg.state.world.places.creative = false;
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "shown free, now paid: nothing taken");
    assert!(shown_at(&hg, crate::plan_copy::COSTS_ONE_PAPER).is_some(), "the line redraws");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![award]), "the next press pays one");
}

/// Decision 10 (review finding 8) — a quick click whose down and up reach egui in one frame buys one copy
/// for one paper, under the quote drawn in that frame.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_click_whose_down_and_up_come_in_one_frame_buys_one_copy() {
    let mut hg = boot("quick-click", LocalRouting::Standalone);
    let (cell, award) = plaque_ahead(&mut hg, 0, &design("Quick Click", 3));
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    let at = shown_at(&hg, TAKE_A_COPY).expect("the button").center();
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerMoved(at)];
    hg.frames(1);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
    hg.frames(1);
    hg.frames(1);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![award]), "one paper for one Plan");
}
