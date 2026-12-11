//! Tier 3 S6a step F3b — the plaque window through the real game (local GPU): the window drawn by the
//! frame's own plaque arm (`plaque_game::draw_plaque_window`), pressed with the frame's real egui pointer
//! input (`headless_events`), and the seats' controllers pressed through the gamepad backend's own press
//! handlers (`press_a_for_test`, applied after the frame's reset, so A gives one press edge and then holds).
//!
//! Rigs a later step should reuse: `boot`, `plaque_ahead`, `open_seat_0`, `second_seat`, `click_words`,
//! `shown_at`, `copies`, `paper_count`.
use super::*;
use crate::block;
use crate::item::{Item, ItemStack};
use crate::local_routing::LocalRouting;
use crate::plan::{CapturedCell, PlanData};
use crate::plan_ui::{PRESS_A, TAKE_A_COPY};
use crate::play_mode::PlayMode;
use glam::Vec3;

pub(super) fn unique(tag: &str) -> String {
    format!("plaque-window-{tag}-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-")
}

/// A Survival world with no pace (every copy costs one paper), peaceful, no mobs, seat 0 on a cleared pad.
pub(super) fn boot(tag: &str, routing: LocalRouting) -> HeadlessGame {
    isolate_saves();
    let name = unique(tag);
    let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
    let mut hg = HeadlessGame::boot_into_world_routed(&name, routing);
    hg.state.difficulty = "peaceful".into();
    hg.state.ecs.clear();
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.world.village_anchors.clear();
    hg.state.world.pace = 0;
    clear_pad(&mut hg, None);
    hg
}

/// A design of `n` stone cells in a row, its own self link in its chain.
pub(super) fn design(name: &str, n: u8) -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = name.into();
    p.cells = (0..n).map(|rx| CapturedCell { rx, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }).collect();
    (p.width, p.depth, p.height) = (n, 1, 1);
    p.derivation_chain = vec![crate::plan::DerivationLink {
        author_npub: String::new(),
        plan_name: name.into(),
        license: crate::plan::PlanLicense::default(),
        captured_at: 0,
        plan_hash: crate::plan::content_hash(&p),
    }];
    p
}

/// A plaque with its lineage row (as a finished build leaves it), bound to `plan`, two blocks north of
/// `seat`'s feet at eye height, and the seat looking at it. Returns the cell and the award.
pub(super) fn plaque_ahead(hg: &mut HeadlessGame, seat: usize, plan: &PlanData) -> ((i32, i32, i32), PlanData) {
    let eye = hg.state.players[seat].player.eye_pos();
    let cell = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32 - 2);
    let w = &mut hg.state.world;
    w.set_block(cell.0, cell.1, cell.2 + 1, block::AIR);
    w.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
    w.architect_plaques.insert(cell, crate::plan::ArchitectPlaqueData::from_plan(plan));
    crate::plan_keep::install_built(w, cell, plan);
    look_at(hg, seat, cell);
    (cell, crate::plan_wash::washed(plan))
}

pub(super) fn look_at(hg: &mut HeadlessGame, seat: usize, cell: (i32, i32, i32)) {
    let at = Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5, cell.2 as f32 + 0.5);
    let d = (at - hg.state.players[seat].player.eye_pos()).normalize();
    let cam = &mut hg.state.players[seat].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
}

pub(super) fn paper(n: u8) -> ItemStack {
    ItemStack::new_block(block::BLUEPRINT_PAPER, n)
}

/// Blueprint Paper anywhere in `seat`'s bag.
pub(super) fn paper_count(hg: &HeadlessGame, seat: usize) -> u32 {
    let inv = &hg.state.players[seat].inventory;
    (0..36).filter_map(|i| inv.slot(i)).filter(|s| s.item == Item::Block(block::BLUEPRINT_PAPER)).map(|s| s.count as u32).sum()
}

/// The Plans in `seat`'s bag.
pub(super) fn copies(hg: &HeadlessGame, seat: usize) -> Vec<PlanData> {
    let inv = &hg.state.players[seat].inventory;
    (0..36).filter_map(|i| inv.slot(i)).filter_map(|s| match &s.item { Item::Plan(p) => Some(p.clone()), _ => None }).collect()
}

/// Seat 0 opens the plaque it looks at with a real right-click, and the window settles.
pub(super) fn open_seat_0(hg: &mut HeadlessGame, cell: (i32, i32, i32)) {
    right_click(hg);
    assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "the right-click opened the plaque window");
    hg.frames(4);
}

/// A second seat two blocks east of seat 0, as a controller's A press seats one.
pub(super) fn second_seat(hg: &mut HeadlessGame) {
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + Vec3::new(2.0, 0.0, 0.0)), 1);
    hg.state.players[1].hotbar_slot = 0;
}

/// Every painted text, its screen rect and its clip.
pub(super) fn painted(hg: &HeadlessGame) -> Vec<(String, egui::Rect, egui::Rect)> {
    fn walk(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(String, egui::Rect, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()), clip)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    hg.state.renderer.egui.last_shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut out));
    out
}

/// Every place `words` was painted wholly inside its clip, left to right.
pub(super) fn shown_all(hg: &HeadlessGame, words: &str) -> Vec<egui::Rect> {
    let mut v: Vec<egui::Rect> = painted(hg).into_iter().filter(|(t, r, clip)| t == words && clip.contains_rect(*r)).map(|(_, r, _)| r).collect();
    v.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    v
}

pub(super) fn shown_at(hg: &HeadlessGame, words: &str) -> Option<egui::Rect> {
    shown_all(hg, words).into_iter().next()
}

pub(super) fn pointer(hg: &mut HeadlessGame, at: egui::Pos2, pressed: Option<bool>) {
    let mut ev = vec![egui::Event::PointerMoved(at)];
    if let Some(pressed) = pressed {
        ev.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    hg.state.renderer.egui.headless_events = ev;
    hg.frames(1);
}

/// A press and release of the primary button at `at`, through the frame's real egui input.
pub(super) fn click_point(hg: &mut HeadlessGame, at: egui::Pos2) {
    pointer(hg, at, None);
    pointer(hg, at, Some(true));
    pointer(hg, at, Some(false));
    hg.state.renderer.egui.headless_events = vec![egui::Event::PointerGone];
    hg.frames(2);
}

pub(super) fn click_words(hg: &mut HeadlessGame, words: &str, nth: usize) {
    let r = *shown_all(hg, words).get(nth).unwrap_or_else(|| panic!("\"{words}\" #{nth} shown: {:?}", painted(hg).iter().map(|p| &p.0).collect::<Vec<_>>()));
    click_point(hg, r.center());
}

/// One A press on pad `pad`, released two frames later.
pub(super) fn tap_a(hg: &mut HeadlessGame, pad: usize) {
    hg.state.gamepad.press_a_for_test(pad);
    hg.frames(1);
    hg.state.gamepad.release_a_for_test(pad);
    hg.frames(2);
}

pub(super) fn tap_b(hg: &mut HeadlessGame, pad: usize) {
    hg.state.gamepad.press_b_for_test(pad);
    hg.frames(3);
}

/// Decision 10 — the window takes a copy on each local routing (standalone, `--solo-hosted`), by an egui
/// press and release on the drawn button: one paper, one Plan, the award. A disabled button (no paper)
/// pressed the same way does nothing. A finished plaque whose row is gone while its binding survives (review
/// of S6a, finding 4), a plaque with no binding, and a hand-placed Mason's Mark (a plaque block with no row
/// and no binding) open a window that stays open with the "not kept" line and no button, and Close
/// recaptures the cursor. (The lending host's own seat and the two-world host's asleep line are left.)
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_plaque_window_takes_a_copy_on_each_routing() {
    for routing in [LocalRouting::Standalone, LocalRouting::SoloHosted] {
        let mut hg = boot(&format!("routing-{routing:?}"), routing);
        let (cell, award) = plaque_ahead(&mut hg, 0, &design(&format!("Routed {routing:?}"), 3));
        hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
        open_seat_0(&mut hg, cell);
        assert!(!hg.state.input.cursor_captured, "{routing:?}: the window freed the pointer");
        assert!(shown_at(&hg, crate::plan_copy::COSTS_ONE_PAPER).is_some(), "{routing:?}: the price line");
        click_words(&mut hg, TAKE_A_COPY, 0);
        assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "{routing:?}: one paper for one Plan");
        assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "{routing:?}: the window stays open");
        // No paper: the button is disabled with its reason, and a press does nothing.
        hg.state.players[0].inventory.set_slot(5, None);
        hg.frames(2);
        assert!(shown_at(&hg, "You need Blueprint Paper").is_some(), "{routing:?}: the reason");
        click_words(&mut hg, TAKE_A_COPY, 0);
        assert_eq!(copies(&hg, 0).len(), 1, "{routing:?}: a disabled button takes nothing");
        click_words(&mut hg, "Close", 0);
        assert_eq!(hg.state.players[0].pending_plaque, None);
        assert!(hg.state.input.cursor_captured, "{routing:?}: Close recaptures the cursor");

        // A plaque with no binding, then a Mason's Mark with no row. The copy went to the first free slot,
        // the selected one: an empty hand opens the plaque again (a held Plan's right-click is its own).
        hg.state.players[0].hotbar_slot = 7;
        let row = hg.state.world.architect_plaques.remove(&cell).expect("the plaque's row");
        for what in ["bound, no row", "unbound", "no row"] {
            match what {
                "bound, no row" => assert!(hg.state.world.plan_keep.binding(cell).is_some(), "{routing:?}: still bound"),
                "unbound" => {
                    hg.state.world.architect_plaques.insert(cell, row.clone());
                    crate::plan_keep::unbind(&mut hg.state.world, cell);
                }
                _ => {
                    hg.state.world.architect_plaques.remove(&cell);
                }
            }
            open_seat_0(&mut hg, cell);
            hg.frames(3);
            assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "{routing:?} {what}: the window stays open");
            assert!(shown_at(&hg, "This Plan was not kept here.").is_some(), "{routing:?} {what}: the line");
            assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "{routing:?} {what}: no button");
            click_words(&mut hg, "Close", 0);
            assert!(hg.state.input.cursor_captured, "{routing:?} {what}: Close recaptures the cursor");
        }
    }
}

/// Decision 10 — the mouse is seat 0's. Both seats' plaques open, the cursor released: a press on seat 1's
/// button and on seat 1's Close change nothing; a press on seat 0's button buys for seat 0; seat 1 buys
/// with its own pad and closes with its own B, and the cursor is still released (only seat 0's close
/// recaptures it); seat 0 then buys again with the mouse. (The tip-control leg is left.)
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_pointer_press_takes_a_copy_only_in_seat_zeros_window() {
    let mut hg = boot("pointer", LocalRouting::Standalone);
    second_seat(&mut hg);
    let (cell0, award0) = plaque_ahead(&mut hg, 0, &design("Seat Zero", 3));
    let (cell1, award1) = plaque_ahead(&mut hg, 1, &design("Seat One", 4));
    for seat in 0..2 {
        hg.state.players[seat].inventory.set_slot(5, Some(paper(3)));
    }
    open_seat_0(&mut hg, cell0);
    hg.state.players[1].pending_plaque = Some(cell1);
    hg.frames(4);
    assert_eq!(shown_all(&hg, TAKE_A_COPY).len(), 2, "both windows draw the button");
    assert_eq!(shown_all(&hg, PRESS_A).len(), 1, "seat 1's reads Press A");
    let seat1_x = shown_at(&hg, PRESS_A).unwrap().center().x;
    let right = |v: Vec<egui::Rect>| v.into_iter().min_by(|a, b| (a.center().x - seat1_x).abs().total_cmp(&(b.center().x - seat1_x).abs())).unwrap();
    let at = right(shown_all(&hg, TAKE_A_COPY)).center();
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (3, 0), "a click on seat 1's button buys nothing");
    let at = right(shown_all(&hg, "Close")).center();
    click_point(&mut hg, at);
    assert_eq!(hg.state.players[1].pending_plaque, Some(cell1), "a click on seat 1's Close leaves it open");
    let left = |v: Vec<egui::Rect>| v.into_iter().max_by(|a, b| (a.center().x - seat1_x).abs().total_cmp(&(b.center().x - seat1_x).abs())).unwrap();
    let at = left(shown_all(&hg, TAKE_A_COPY)).center();
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (2, vec![crate::plan_copy::handed_unmarked(&award0)]), "seat 0's button buys for seat 0");
    assert_eq!(copies(&hg, 1).len(), 0);
    // Seat 1's own pad (pad 0: seat 0 is the keyboard).
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (2, vec![crate::plan_copy::handed_unmarked(&award1)]), "seat 1's A buys for seat 1");
    tap_b(&mut hg, 0);
    assert_eq!(hg.state.players[1].pending_plaque, None, "seat 1's B closes its window");
    assert!(!hg.state.players[1].crafting_ui.open, "and opens no crafting");
    assert!(!hg.state.input.cursor_captured, "seat 1's close leaves the pointer released");
    let at = shown_at(&hg, TAKE_A_COPY).expect("seat 0's window still open").center();
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (1, 2), "seat 0 buys again with the mouse");
}

/// Decision 10 — A on the seat's own controller, on the press: A held across several drawn frames buys
/// exactly one copy; released and pressed again, a second.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_held_across_frames_buys_one_copy() {
    let mut hg = boot("held-a", LocalRouting::Standalone);
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Held A", 3));
    hg.state.players[1].inventory.set_slot(5, Some(paper(2)));
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    hg.state.gamepad.press_a_for_test(0);
    hg.frames(8);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "held for eight frames: one copy");
    hg.state.gamepad.release_a_for_test(0);
    hg.frames(2);
    tap_a(&mut hg, 0);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (0, 2), "pressed again: a second");
}

/// Decision 10 — with seat 1's plaque window open and each seat owning a pad, seat 0's A neither buys nor
/// closes it and seat 0's B does not close it; seat 1's A debits seat 1 alone; seat 1's B closes the
/// window and opens no crafting.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_seat_two_takes_a_copy_with_its_own_controller_while_seat_one_plays() {
    let mut hg = boot("own-pad", LocalRouting::Standalone);
    hg.state.p1_gamepad = Some(0);
    hg.state.gamepad.pad_for_test(0);
    hg.state.gamepad.pad_for_test(1);
    second_seat(&mut hg);
    let (cell, award) = plaque_ahead(&mut hg, 1, &design("Own Pad", 3));
    for seat in 0..2 {
        hg.state.players[seat].inventory.set_slot(5, Some(paper(2)));
    }
    hg.state.players[1].pending_plaque = Some(cell);
    hg.frames(3);
    tap_a(&mut hg, 0);
    tap_b(&mut hg, 0);
    assert_eq!(hg.state.players[1].pending_plaque, Some(cell), "seat 0's A and B leave seat 1's window open");
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "and buy nothing");
    if hg.state.players[0].crafting_ui.open {
        hg.state.players[0].crafting_ui.open = false;
    }
    tap_a(&mut hg, 1);
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "seat 1's A buys for seat 1");
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "and seat 0 alone is untouched");
    tap_b(&mut hg, 1);
    assert_eq!(hg.state.players[1].pending_plaque, None, "seat 1's B closes it");
    assert!(!hg.state.players[1].crafting_ui.open, "and opens no crafting");
}

/// Decision 10 — a solo keyboard seat's unowned first pad: A takes a copy and seats no second player, on
/// standalone and `--solo-hosted`.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_on_the_first_pad_takes_a_copy_for_a_solo_keyboard_seat_and_makes_no_second_seat() {
    for routing in [LocalRouting::Standalone, LocalRouting::SoloHosted] {
        let mut hg = boot(&format!("solo-a-{routing:?}"), routing);
        assert_eq!(hg.state.p1_gamepad, None);
        hg.state.gamepad.pad_for_test(0);
        let (cell, award) = plaque_ahead(&mut hg, 0, &design(&format!("Solo {routing:?}"), 3));
        hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
        open_seat_0(&mut hg, cell);
        tap_a(&mut hg, 0);
        assert_eq!(hg.state.players.len(), 1, "{routing:?}: no second seat");
        assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "{routing:?}: one copy");
    }
}

/// Decision 10 — only the window's own pad is claimed: seat 0 owns pad 0 and has its plaque open; A on
/// pad 1 seats player two, the plaque stays open and no copy is bought.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_on_another_pad_still_joins_a_second_player_while_a_plaque_is_open() {
    let mut hg = boot("join-other", LocalRouting::Standalone);
    hg.state.p1_gamepad = Some(0);
    hg.state.gamepad.pad_for_test(0);
    hg.state.gamepad.pad_for_test(1);
    let (cell, _) = plaque_ahead(&mut hg, 0, &design("Join Other", 3));
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    tap_a(&mut hg, 1);
    assert_eq!(hg.state.players.len(), 2, "pad 1 seated player two");
    assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "the plaque stays open");
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 0), "no copy bought");
}

/// Decision 10 — three controller seats, pad 0 disconnected, seat one (P1) removed from the pause menu, so
/// the engine names pad 1 for both remaining seats. With both plaque windows open one A buys one copy for
/// the lower seat and one B closes only its window; with only the higher seat's open, A and B on the
/// shared pad leave it open and its inventory untouched.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_one_pad_shared_by_two_seats_after_a_seat_is_removed_acts_for_the_lower_seat_only() {
    let mut hg = boot("shared-pad", LocalRouting::Standalone);
    hg.state.p1_gamepad = Some(0);
    for pad in 0..3 {
        hg.state.gamepad.pad_for_test(pad);
    }
    second_seat(&mut hg);
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + Vec3::new(-2.0, 0.0, 0.0)), 2);
    hg.state.gamepad.pad_for_test(0).connected = false;
    hg.state.remove_local_seat(0);
    assert_eq!(hg.state.p1_gamepad, Some(1));
    assert_eq!(crate::local_join::ui_pad_index(1, hg.state.p1_gamepad, 2), Some(1), "pad 1 is named for both");
    let (cell0, award0) = plaque_ahead(&mut hg, 0, &design("Lower", 3));
    let (cell1, _) = plaque_ahead(&mut hg, 1, &design("Higher", 4));
    for seat in 0..2 {
        hg.state.players[seat].inventory.set_slot(5, Some(paper(2)));
    }
    hg.state.players[0].pending_plaque = Some(cell0);
    hg.state.players[1].pending_plaque = Some(cell1);
    hg.frames(3);
    tap_a(&mut hg, 1);
    assert_eq!(copies(&hg, 0), vec![crate::plan_copy::handed_unmarked(&award0)], "one A buys for the lower seat");
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "and not the higher");
    tap_b(&mut hg, 1);
    assert_eq!(hg.state.players[0].pending_plaque, None, "one B closes the lower seat's window");
    assert_eq!(hg.state.players[1].pending_plaque, Some(cell1), "and only that one");
    hg.state.players[0].crafting_ui.open = false;
    tap_a(&mut hg, 1);
    tap_b(&mut hg, 1);
    assert_eq!(hg.state.players[1].pending_plaque, Some(cell1), "the higher seat's window stays open");
    assert_eq!((paper_count(&hg, 1), copies(&hg, 1).len()), (2, 0), "its inventory untouched");
    assert!(!hg.state.players[1].crafting_ui.open);
}

/// Decision 9 — a click begun on one quote and released on another buys nothing: the price rises from free
/// to one paper between down and up (a Creative world turned Survival), and a fresh click buys what is
/// then shown; design B replaces design A at the same price, `LookAgain`, and a fresh click buys B.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_click_begun_on_one_quote_and_released_on_another_buys_nothing() {
    let mut hg = boot("click-across", LocalRouting::Standalone);
    let (cell, award) = plaque_ahead(&mut hg, 0, &design("Across A", 3));
    hg.state.players[0].inventory.set_slot(5, Some(paper(3)));
    hg.state.is_creative = true;
    hg.state.world.places.creative = true;
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, crate::plan_copy::FREE_HERE).is_some());
    let at = shown_at(&hg, TAKE_A_COPY).unwrap().center();
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(true));
    hg.state.is_creative = false;
    hg.state.world.places.creative = false;
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(false));
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (3, 0), "shown free, now paid: nothing taken");
    assert!(shown_at(&hg, crate::plan_copy::COSTS_ONE_PAPER).is_some(), "the line redraws");
    click_point(&mut hg, at);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (2, vec![crate::plan_copy::handed_unmarked(&award)]), "a fresh click pays one");

    // Design B over the plaque at the same price.
    let b = design("Across B", 5);
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(true));
    crate::plan_keep::install_built(&mut hg.state.world, cell, &b);
    pointer(&mut hg, at, None);
    pointer(&mut hg, at, Some(false));
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 1), "another design: nothing taken");
    click_point(&mut hg, at);
    assert_eq!(paper_count(&hg, 0), 1);
    assert_eq!(copies(&hg, 0).last(), Some(&crate::plan_copy::handed_unmarked(&crate::plan_wash::washed(&b))), "the fresh click buys B");
}

/// Decision 1 (commit 70a94767) — `a_copy_is_not_a_master`'s capture-dialog leg, through the real driver:
/// with a capture dialog open on a matching Master, the seat swaps a plaque copy into that Master's slot
/// before Confirm; on the next redraw the "derived from" box is gone and the capture holds no parent.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_plaque_copy_swapped_into_the_parents_slot_drops_the_derived_from_box() {
    let mut hg = boot("save-as", LocalRouting::Standalone);
    let feet = hg.state.players[0].player.pos.as_ivec3();
    let (x, y, z) = (feet.x + 2, feet.y - 1, feet.z + 2);
    for dx in 0..2 {
        hg.state.world.set_block(x + dx, y, z, block::DIRT);
        hg.state.world.set_face_attachment((x + dx, y, z), crate::mesh::Face::Top.index(), crate::world::FaceAttachment::BlueprintBlank);
        hg.state.world.set_block(x + dx, y + 1, z, block::STONE);
    }
    let candidate = crate::plan::capture(&hg.state.world, (x, y, z), "survival").expect("a capture");
    let master = PlanData { name: "The Master".into(), is_master: true, ..design("The Master", 2) };
    let copy = crate::plan_wash::washed(&master);
    assert!(!copy.is_master, "a plaque copy is never a Master");
    hg.state.players[0].inventory.set_slot(3, Some(ItemStack { item: Item::Plan(master), count: 1 }));
    hg.state.players[0].pending_capture = Some(crate::plan::PendingCapture {
        candidate,
        parent_match: Some((3, crate::plan::ParentMatchKind::ContentHash)),
        mark_as_derivative: true,
    });
    hg.frames(3);
    let boxed = |hg: &HeadlessGame| painted(hg).iter().any(|(t, _, _)| t.starts_with("Mark as derivative of"));
    let p = hg.state.players[0].pending_capture.as_ref().expect("the dialog is open");
    assert!(p.parent_match.is_some() && p.mark_as_derivative && boxed(&hg), "a Master in the slot: the box");
    hg.state.players[0].inventory.set_slot(3, Some(ItemStack { item: Item::Plan(copy), count: 1 }));
    hg.frames(2);
    let p = hg.state.players[0].pending_capture.as_ref().expect("still open");
    assert_eq!((p.parent_match, p.mark_as_derivative), (None, false), "the copy is no parent");
    assert!(!boxed(&hg), "the box is gone on the next redraw");
}
