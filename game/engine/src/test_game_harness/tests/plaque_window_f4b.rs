//! Tier 3 S6a step F4b — the plaque window in a Survival Place where Wood is free (local GPU): the price a
//! free-Wood Place gives through the real window, the button's "Free here", a copy with no paper anywhere, and
//! a "Free here" that ends before the press. F3b's rigs (`plaque_window.rs`). The Place is founded the way a
//! seat founds one (`places_edit::judge`, the block, `places_edit::apply`) and its rungs are set by hand, as
//! the in-crate `free_provenance::free_world` rig sets them (the step that turns them is S1's); every frame
//! after that is the game's own, and each test asserts the price the frame drew before it relies on it.
use super::plaque_window::{boot, click_point, copies, design, open_seat_0, paper, paper_count, plaque_ahead, pointer, second_seat, shown_at, tap_a};
use super::*;
use crate::block;
use crate::local_routing::LocalRouting;
use crate::play_mode::PlayMode;
use crate::places::state::{RungState, FULL};
use crate::plan_copy::{COSTS_ONE_PAPER, FREE_HERE};
use crate::plan_ui::TAKE_A_COPY;

/// Found a Place at `cell` as seat 0 founds one, in a world of pace 2 that has lived four days, and turn its
/// rungs plentiful and its Life high: Wood is free inside it.
fn free_wood_place(hg: &mut HeadlessGame, cell: (i32, i32, i32)) {
    let w = &mut hg.state.world;
    w.pace = 2;
    for _ in 0..4 {
        let next = 1000 + w.use_record.lived_day() + 1;
        w.use_record.begin_day(next);
    }
    let who = crate::authorship::AuthorKey::Local(0);
    let old = w.get_block(cell.0, cell.1, cell.2);
    let edit = crate::places_edit::judge(w, cell, old, block::HEARTH, Some(&who), false).expect("a Hearth may be placed");
    w.place_player_block_as(cell.0, cell.1, cell.2, block::HEARTH, Some(&who));
    crate::places_edit::apply(w, edit, cell, Some(&who), false);
    wood(hg, true);
}

/// The one Place's Food, Wood, Stone and Iron rungs plentiful (`on`) or short, and its Life high.
fn wood(hg: &mut HeadlessGame, on: bool) {
    let p = hg.state.world.places.places.values_mut().find(|p| !p.removed()).expect("the Place");
    p.life_known = true;
    p.life = 1000;
    for r in 0..4 {
        p.rungs[r] = RungState { progress: if on { FULL } else { 0 }, plentiful: on };
    }
}

/// A Hearth cell three blocks east of seat 0's feet, on the pad.
fn beside(hg: &HeadlessGame) -> (i32, i32, i32) {
    let feet = hg.state.players[0].player.pos;
    (feet.x.floor() as i32 + 3, feet.y.floor() as i32, feet.z.floor() as i32)
}

/// No Blueprint Paper anywhere seat `seat` could pay from: bag, off-hand, crafting grid and cursor emptied.
fn no_paper_anywhere(hg: &mut HeadlessGame, seat: usize) {
    let s = &mut hg.state.players[seat];
    s.inventory = crate::inventory::Inventory::new();
    s.offhand = None;
    s.crafting_ui.cursor_item = None;
    for row in s.crafting_ui.grid.iter_mut() {
        for c in row.iter_mut() {
            *c = None;
        }
    }
}

/// A Survival world with a free-Wood Place round seat 0, and a plaque of `name` ahead of it: the cell and award.
fn free_world(tag: &str, name: &str) -> (HeadlessGame, (i32, i32, i32), crate::plan::PlanData) {
    let mut hg = boot(tag, LocalRouting::Standalone);
    let hearth = beside(&hg);
    free_wood_place(&mut hg, hearth);
    let (cell, award) = plaque_ahead(&mut hg, 0, &design(name, 3));
    assert!(crate::places::copy_is_free(&hg.state.world, cell.0, cell.2), "Wood is free at the plaque");
    (hg, cell, award)
}

/// Decision 8 — the button's line reads "Free here" in a Survival Place where Wood is free, and in Creative.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_plaque_button_reads_free_here_in_a_free_wood_place_and_in_creative() {
    let (mut hg, cell, _) = free_world("free-label", "Free Label");
    hg.state.players[0].inventory.set_slot(5, Some(paper(1)));
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, TAKE_A_COPY).is_some(), "the button");
    assert!(shown_at(&hg, FREE_HERE).is_some(), "a free-Wood Place: \"Free here\"");
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_none());

    let mut hg = boot("free-label-creative", LocalRouting::Standalone);
    hg.state.is_creative = true;
    hg.state.world.places.creative = true;
    let (cell, _) = plaque_ahead(&mut hg, 0, &design("Creative Label", 3));
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, FREE_HERE).is_some(), "Creative: \"Free here\"");

    // The control: the same Survival world with no Place reads one paper.
    let mut hg = boot("free-label-paid", LocalRouting::Standalone);
    let (cell, _) = plaque_ahead(&mut hg, 0, &design("Paid Label", 3));
    hg.state.players[0].inventory.set_slot(5, Some(paper(1)));
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some() && shown_at(&hg, FREE_HERE).is_none(), "no Place: one paper");
}

/// Decision 8 — a seat with no paper anywhere (bag, off-hand, grid, cursor) takes a free copy, in Creative and
/// in a Survival Place where Wood is free: the button is enabled and one Plan is awarded. The same Survival seat
/// at a plaque outside the free area is refused for want of paper and given nothing.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_with_no_paper_anywhere_takes_a_free_copy() {
    let mut hg = boot("no-paper-creative", LocalRouting::Standalone);
    hg.state.is_creative = true;
    hg.state.world.places.creative = true;
    let (cell, award) = plaque_ahead(&mut hg, 0, &design("No Paper Creative", 3));
    no_paper_anywhere(&mut hg, 0);
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, FREE_HERE).is_some(), "Creative: free");
    super::plaque_window::click_words(&mut hg, TAKE_A_COPY, 0);
    assert_eq!(copies(&hg, 0), vec![crate::plan_copy::handed_unmarked(&award)], "Creative: one Plan with no paper");

    let (mut hg, cell, award) = free_world("no-paper-wood", "No Paper Wood");
    no_paper_anywhere(&mut hg, 0);
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, FREE_HERE).is_some(), "free Wood: free");
    super::plaque_window::click_words(&mut hg, TAKE_A_COPY, 0);
    assert_eq!(copies(&hg, 0), vec![crate::plan_copy::handed_unmarked(&award)], "free Wood: one Plan with no paper");

    // Outside the free area: the Place stands 200 blocks east, Wood free there and not at the plaque.
    let mut hg = boot("no-paper-outside", LocalRouting::Standalone);
    let far = { let b = beside(&hg); (b.0 + 200, b.1, b.2) };
    free_wood_place(&mut hg, far);
    assert!(crate::places::copy_is_free(&hg.state.world, far.0, far.2), "Wood is free at the far Place");
    let (cell, _) = plaque_ahead(&mut hg, 0, &design("No Paper Outside", 3));
    assert!(!crate::places::copy_is_free(&hg.state.world, cell.0, cell.2), "and not at the plaque");
    no_paper_anywhere(&mut hg, 0);
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, crate::plan_copy::CopyRefusal::NoPaper.words()).is_some(), "outside: the line asks for paper");
    assert!(shown_at(&hg, FREE_HERE).is_none(), "and does not read free");
    let shown = crate::plan_copy::Shown { marker: hg.state.world.plan_keep.binding(cell).expect("bound").marker, mark: None, free: false };
    assert_eq!(hg.state.take_plaque_copy(0, cell, shown), Err(crate::plan_copy::CopyRefusal::NoPaper), "outside: no paper, no copy");
    assert!(copies(&hg, 0).is_empty(), "nothing given");
}

/// Decision 9 — a seat shown "Free here" is not charged when Wood stops being free before the press: through
/// the real window's pointer (Wood ends between the press and the release over the button) and seat 1's
/// controller A (Wood ends after the frame that drew the window): `LookAgain`, nothing taken, the line
/// redraws to one paper, and the next press pays one.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seat_shown_free_here_is_not_charged_when_wood_stops_being_free_before_the_press() {
    let (mut hg, cell, award) = free_world("wood-ends-pointer", "Wood Ends Pointer");
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, FREE_HERE).is_some(), "shown free");
    let at = shown_at(&hg, TAKE_A_COPY).expect("the button").center();
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(true));
    wood(&mut hg, false);
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(false));
    hg.frames(2);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "pointer: shown free, Wood ended: nothing taken");
    // Read off the bag and the redrawn offer, never the toast, whose life is wall-clock (review 3 of S6a).
    assert_eq!(hg.state.players[0].plaque_drawn.map(|(_, s)| s.free), Some(false), "pointer: the paid offer is drawn now");
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some(), "pointer: the line redraws");
    super::plaque_window::click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "pointer: the next press pays one");

    let (mut hg, _, _) = free_world("wood-ends-pad", "Wood Ends Pad");
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Wood Ends Pad Two", 3));
    assert!(crate::places::copy_is_free(&hg.state.world, cell.0, cell.2), "Wood is free at seat 1's plaque");
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    assert!(shown_at(&hg, FREE_HERE).is_some(), "seat 1 shown free");
    wood(&mut hg, false);
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "controller: shown free, Wood ended: nothing taken");
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some(), "controller: the line redraws");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "controller: the next press pays one");
}

/// Decision 8 — a guest who may not edit there still takes a copy (split-screen): seat 0's plaque stands in
/// its own Plot inside its own Place (founded by seat 0; Wood not free, so a copy costs paper). Seat 1, an
/// ordinary Survival guest, is refused by the engine's Plot edit check at that cell (shown first), then buys
/// through its own plaque window with its own controller's A: its paper is debited and it holds the award.
/// (The plaque is installed as a finished build leaves it, `plaque_ahead`, not built by ticks.)
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_guest_who_may_not_edit_there_still_takes_a_copy() {
    let mut hg = boot("guest-copy", LocalRouting::Standalone);
    let hearth = beside(&hg);
    free_wood_place(&mut hg, hearth);
    wood(&mut hg, false);
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Guest Copy", 3));
    hg.state.world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::LocalPlayer(0), cell.0, cell.1, cell.2));
    let place = hg.state.world.places.places.values().find(|p| !p.removed()).expect("seat 0's Place");
    assert!(place.alive(), "a live Place");
    assert!(!crate::places::copy_is_free(&hg.state.world, cell.0, cell.2), "Wood is not free: a copy costs paper");
    assert!(!crate::plot::is_in_foreign_plot(&hg.state.world.plots, cell.0, cell.2, 0), "seat 0's own Plot");
    assert!(crate::plot::is_in_foreign_plot(&hg.state.world.plots, cell.0, cell.2, 1), "seat 1 may not edit there");
    assert_eq!(hg.state.play_mode, PlayMode::Survival, "an ordinary Survival guest");
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some(), "seat 1's window: one paper");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "seat 1 paid one paper and holds the award");
}

/// Decision 10 — the GPU form of `the_plaque_window_lies_inside_an_offset_seat_at_half_and_double_scale`: in
/// the game's own frame, at `pixels_per_point` 0.5 and 2.0, seat 1's window (the offset seat) paints its
/// button, its price line and Close inside that seat's bounds (`hearth_ui::window_placement` of seat 1's
/// viewport at that scale), and wholly inside their clip.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_plaque_window_lies_inside_an_offset_seat_at_half_and_double_scale() {
    for ppp in [0.5_f32, 2.0] {
        let mut hg = boot(&format!("scale-{}", (ppp * 10.0) as u32), LocalRouting::Standalone);
        second_seat(&mut hg);
        let (cell, _) = plaque_ahead(&mut hg, 1, &design("Scaled Window", 3));
        hg.state.players[1].inventory.set_slot(5, Some(paper(1)));
        hg.state.renderer.egui.ctx.set_pixels_per_point(ppp);
        hg.state.players[1].pending_plaque = Some(cell);
        hg.frames(5);
        assert_eq!(hg.state.renderer.egui.ctx.pixels_per_point(), ppp, "the frame kept the scale");
        let viewport = hg.state.screens[1].viewport;
        assert!(viewport.x > 0, "seat 1 is offset: {viewport:?}");
        let (_, bounds) = crate::hearth_ui::window_placement(&viewport, ppp);
        for words in [TAKE_A_COPY, COSTS_ONE_PAPER, "Close"] {
            let r = shown_at(&hg, words).unwrap_or_else(|| panic!("{ppp}: \"{words}\" painted inside its clip"));
            assert!(bounds.contains_rect(r), "{ppp}: \"{words}\" {r:?} inside seat 1's bounds {bounds:?}");
        }
    }
}

/// Review 2 of S6a — a quick click (down and up in one frame) on a window last painted "Free here", in the
/// very frame Wood stops being free: the click is taken under what was painted, never the fresh quote that
/// frame makes, so the rule answers `LookAgain` and nothing is debited; the next click pays one.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_one_frame_click_shown_free_here_is_not_charged_when_wood_ends_in_that_frame() {
    let (mut hg, cell, award) = free_world("wood-ends-quick", "Wood Ends Quick");
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    let at = shown_at(&hg, TAKE_A_COPY).expect("the button").center();
    pointer(&mut hg, at, None);
    assert!(shown_at(&hg, FREE_HERE).is_some(), "the last painted frame reads free");
    wood(&mut hg, false);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
    hg.frames(1);
    hg.frames(1);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "shown free, Wood ended in the click's frame: nothing taken");
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some(), "the line redraws");
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "the next click pays one");
}

/// Review 2 of S6a — every way the window closes clears what it last drew: Escape (`close_topmost_ui_panel`,
/// as the key runs it) closes the window, the same plaque is opened again, and an A press in the reopened
/// window's first frame (before it has drawn any offer) buys nothing; a press once it has drawn buys one.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_an_a_press_in_a_window_reopened_after_escape_buys_nothing_before_it_is_drawn() {
    let mut hg = boot("escape-reopen", LocalRouting::Standalone);
    hg.state.gamepad.pad_for_test(0);
    let (cell, award) = plaque_ahead(&mut hg, 0, &design("Escape Reopen", 3));
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    assert!(hg.state.players[0].plaque_drawn.is_some(), "the window drew its offer");
    assert!(hg.state.close_topmost_ui_panel(), "Escape closes the window");
    assert_eq!(hg.state.players[0].pending_plaque, None);
    assert_eq!((hg.state.players[0].plaque_drawn, hg.state.players[0].plaque_press), (None, None), "and clears what it drew");
    hg.state.players[0].pending_plaque = Some(cell);
    hg.state.gamepad.press_a_for_test(0);
    hg.frames(1);
    hg.state.gamepad.release_a_for_test(0);
    hg.frames(2);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "A on the reopened window's first frame buys nothing");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "once drawn, A buys one");
}

/// Review 3 of S6a (finding 4) — a seat's first-ever plaque window on a fresh game: its first frame is egui's
/// invisible sizing pass, which paints no offer and records none. An A press on the next frame (the first
/// painted one) buys nothing; nor does a pointer click in the sizing frame or a one-frame click on the first
/// painted frame (the button's place learnt from an identical game's second frame). Once the offer has been painted, A and a
/// click each buy one.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_seats_first_ever_plaque_window_sells_nothing_before_it_is_painted() {
    let plan = design("First Open", 3);
    let fresh = |tag: &str| {
        let mut hg = boot(tag, LocalRouting::Standalone);
        let (cell, award) = plaque_ahead(&mut hg, 0, &plan);
        hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
        (hg, cell, award)
    };
    let open = |hg: &mut HeadlessGame, cell| {
        hg.state.players[0].pending_plaque = Some(cell);
        hg.state.release_cursor();
    };

    // The controller.
    let (mut hg, cell, award) = fresh("first-open-a");
    hg.state.gamepad.pad_for_test(0);
    open(&mut hg, cell);
    hg.frames(1);
    assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "the first frame paints no button");
    assert_eq!(hg.state.players[0].plaque_drawn, None, "and records no offer");
    hg.state.gamepad.press_a_for_test(0);
    hg.frames(1);
    hg.state.gamepad.release_a_for_test(0);
    hg.frames(2);
    assert!(shown_at(&hg, TAKE_A_COPY).is_some(), "the window is painted now");
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "A on the first painted frame buys nothing");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "once painted, A buys one");

    // The pointer: where an identical game's new window paints its button on its second frame.
    let at = {
        let (mut hg, cell, _) = fresh("first-open-measure");
        open(&mut hg, cell);
        hg.frames(2);
        shown_at(&hg, TAKE_A_COPY).expect("the button").center()
    };
    let (mut hg, cell, award) = fresh("first-open-click");
    open(&mut hg, cell);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
    hg.frames(1);
    assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "the sizing frame paints no button");
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerMoved(at), button(true), button(false)];
    hg.frames(1);
    assert_eq!(shown_at(&hg, TAKE_A_COPY).map(|r| r.center()), Some(at), "the first painted frame draws the button there");
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerGone];
    hg.frames(2);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "clicks before and on the first painted frame buy nothing");
    let at = shown_at(&hg, TAKE_A_COPY).expect("the button").center();
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "once painted, a click buys one");
}

/// Review of F6 (finding 2) — the GPU form of `a_window_whose_price_is_clipped_records_no_offer_and_sells_nothing`:
/// at 8 points per pixel the game's 1280 x 720 screen is a seat 90 points high, too short for the window, so
/// its price line is not painted whole. (The frame lays its seats out from the screen every frame, so the
/// scale is what makes the seat short.) The frame records no offer, and A on the next frame leaves the bag as
/// it was. Back at one point per pixel, the window paints and records the offer, and A buys one.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_plaque_window_clipped_by_a_short_viewport_sells_nothing_to_a() {
    let mut hg = boot("clipped-viewport", LocalRouting::Standalone);
    hg.state.gamepad.pad_for_test(0);
    let (cell, award) = plaque_ahead(&mut hg, 0, &design("Clipped Offer", 3));
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    hg.state.renderer.egui.ctx.set_pixels_per_point(8.0);
    hg.state.players[0].pending_plaque = Some(cell);
    hg.state.release_cursor();
    hg.frames(4);
    assert_eq!(hg.state.renderer.egui.ctx.pixels_per_point(), 8.0, "the frame kept the scale");
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_none(), "the short seat clips the price line");
    assert_eq!(hg.state.players[0].plaque_drawn, None, "so the frame records no offer");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "A next frame buys nothing");
    assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "and the window is still open");
    hg.state.renderer.egui.ctx.set_pixels_per_point(1.0);
    hg.frames(3);
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some(), "the full seat paints the price");
    assert!(hg.state.players[0].plaque_drawn.is_some(), "and records the offer");
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "now A buys one");
}
