//! Tier 3 S6a step F4 — the plaque window's presses after the review (local GPU): controller A buys what the
//! seat was shown in the last drawn frame (finding 1), and a click whose down and up come in one frame is not
//! lost (finding 8). F3b's rigs (`plaque_window.rs`) throughout.
use super::plaque_window::{boot, click_point, copies, design, open_seat_0, paper, paper_count, plaque_ahead, pointer, second_seat, shown_at, tap_a};
use super::*;
use crate::block;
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
/// Two designs with distinct markers chosen to draw the same two-word name: the same typed name in their
/// lineage rows, and the same washed two-word name (`plan_wash::name_of` of the design hash) that a copy of
/// either is called by. The first such pair among rows of three cells of stone, dirt, cobblestone and gravel:
/// one size, so the two windows lay out alike and the button stays under the pointer.
pub(super) fn twin_designs() -> (crate::plan::PlanData, crate::plan::PlanData) {
    let kinds = [block::STONE, block::DIRT, block::COBBLESTONE, block::GRAVEL];
    let candidates: Vec<_> = (0..64usize)
        .map(|k| {
            let mut p = design("Twin Tower", 3);
            for (i, c) in p.cells.iter_mut().enumerate() {
                c.block_id = kinds[(k >> (2 * i)) & 3];
            }
            p.derivation_chain[0].plan_hash = crate::plan::content_hash(&p);
            p
        })
        .collect();
    for (i, a) in candidates.iter().enumerate() {
        for b in &candidates[i + 1..] {
            let (wa, wb) = (crate::plan_wash::washed(a), crate::plan_wash::washed(b));
            if wa.name == wb.name && crate::plan::marker(&wa) != crate::plan::marker(&wb) {
                return (a.clone(), b.clone());
            }
        }
    }
    panic!("no two rows of stone draw the same two-word name");
}

/// The texts painted in the plaque window: what the seat reads (its lineage, the button and its line).
fn drawn_words(hg: &HeadlessGame) -> Vec<String> {
    let mut v: Vec<String> = super::plaque_window::painted(hg).into_iter().map(|(t, _, _)| t).filter(|t| t.contains("Twin Tower")).collect();
    assert!(!v.is_empty(), "the lineage is drawn");
    v.sort();
    v
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_shown_one_design_is_not_sold_another_built_over_the_plaque_before_the_press() {
    let (a, b) = twin_designs();
    let (wa, wb) = (crate::plan_wash::washed(&a), crate::plan_wash::washed(&b));
    assert_ne!(crate::plan::marker(&wa), crate::plan::marker(&wb), "two designs");
    assert_eq!((&wa.name, &a.name), (&wb.name, &b.name), "that draw the same two-word name");

    // Signed in: a signed-out screen shows every Plan's name as "Plan", and this leg reads the lineage's names.
    let _signed_in = crate::save::signed_in_as(Some(&nostr::Keys::generate().public_key().to_hex()));
    // The pointer leg (seat 0): the window drawn for A, B finished over the plaque before the click.
    let mut hg = boot("click-swap", LocalRouting::Standalone);
    let (cell, _) = plaque_ahead(&mut hg, 0, &a);
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    let words_a = drawn_words(&hg);
    let at = shown_at(&hg, TAKE_A_COPY).expect("the button").center();
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(true));
    hg.state.world.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&b));
    crate::plan_keep::install_built(&mut hg.state.world, cell, &b);
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(false));
    hg.frames(2);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "pointer: shown A, built B: nothing taken");
    // Read off the bag and the redrawn offer, never the toast, whose life is wall-clock (review 3 of S6a).
    assert_eq!(hg.state.players[0].plaque_drawn.map(|(_, s)| s), Some(crate::plan_copy::Shown { marker: crate::plan::marker(&wb), mark: None, free: false }), "pointer: B is drawn now");
    assert_eq!(shown_at(&hg, TAKE_A_COPY).map(|r| r.center()), Some(at), "the button where it was");
    assert_eq!(drawn_words(&hg), words_a, "B's lineage reads as A's did");
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&wb)]), "pointer: the next click buys B");

    // The controller leg (seat 1, its own pad).
    let (mut hg, cell, _) = seat_one_window("a-swap", &a);
    hg.state.world.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(&b));
    crate::plan_keep::install_built(&mut hg.state.world, cell, &b);
    tap_a(&mut hg, 0);
    // The purchase's outcome is read off the bag (nothing debited, nothing taken), not off the toast, whose
    // life is wall-clock (review 2 of S6a).
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "shown A, built B: nothing taken");
    assert_eq!(hg.state.players[1].plaque_drawn.map(|(_, s)| s), Some(crate::plan_copy::Shown { marker: crate::plan::marker(&wb), mark: None, free: false }), "B is drawn now");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&crate::plan_wash::washed(&b))]), "the next press buys B");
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
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "the next press pays one");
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
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "one paper for one Plan");
}
