//! Tier 3 S11 step H2 — the maker lines through the real game (local GPU): a signed-in seat 0 captures a Plan
//! through the path `confirm_capture` takes, its inspect window shows the mark as two words and "Drawn here
//! by", "Show this is mine" is pressed with the frame's real egui pointer input and the claim lands, and the
//! plaque built from it shows the same lines. Rigs from `plaque_window` (S6a F3b).
use super::plaque_window::{boot, click_point, click_words, open_seat_0, painted, plaque_ahead, shown_at};
use super::*;
use crate::block;
use crate::item::Item;
use crate::local_routing::LocalRouting;
use crate::persona_store::Owner;
use crate::plan_claim::{self, SHOW_THIS_IS_MINE};
use crate::world::FaceAttachment;

/// Seat 0 captures a row of three stone blocks laid on Blueprint Paper well away from it, as
/// `GameState::confirm_capture` commits a local seat's capture; the Plan's bag slot.
pub(super) fn capture_at_seat_0(hg: &mut HeadlessGame, x0: i32) -> usize {
    let (y, z) = (70, 400);
    for x in x0..x0 + 3 {
        hg.state.world.set_block(x, y, z, block::STONE);
        hg.state.world.set_face_attachment((x, y, z), crate::mesh::Face::Top.index(), FaceAttachment::BlueprintBlank);
        hg.state.world.set_block(x, y + 1, z, block::STONE);
    }
    let candidate = crate::plan::capture(&hg.state.world, (x0, y, z), "survival").expect("a capture");
    let mut pending = crate::plan::PendingCapture { candidate, parent_match: None, mark_as_derivative: false };
    let state = &mut hg.state;
    let result = crate::plan_tables::commit_capture(
        &mut state.world,
        &mut state.players[0].inventory,
        &mut pending,
        None,
        false,
        &crate::data_dir::data_root(),
        crate::plan_tables::seat_owner(0),
    );
    assert!(result.plan_inserted);
    let mark = result.committed_plan.mark;
    (0..36)
        .find(|&i| matches!(hg.state.players[0].inventory.slot(i).map(|s| &s.item), Some(Item::Plan(p)) if p.mark == mark))
        .expect("the Plan")
}

pub(super) fn held(hg: &HeadlessGame, slot: usize) -> crate::plan::PlanData {
    match &hg.state.players[0].inventory.slot(slot).expect("held").item {
        Item::Plan(p) => *p.clone(),
        _ => panic!("a Plan"),
    }
}

/// Decisions 2, 7 and 10 — the inspect window and the plaque window show the mark as two words, "Drawn here by"
/// and, once "Show this is mine" has been pressed and checked, the holder line ("You hold this mark" to the
/// holder, ruling R-H3a-3); never the mark's hex.
/// The button is gone once the seat holds the mark. Naming the copy keeps its mark and design.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_drawn_here_by_shows_on_the_plaque_and_the_inspect_window() {
    let pk = nostr::Keys::generate().public_key().to_bytes();
    crate::save::with_signed_in_persona(Some(&hex::encode(pk)), || {
        let mut hg = boot("maker-lines", LocalRouting::Standalone);
        assert_eq!(crate::plan_tables::seat_owner(0), Owner::Persona(pk));
        let slot = capture_at_seat_0(&mut hg, 400);
        let plan = held(&hg, slot);
        let mark = plan.mark.expect("a signed-in capture is marked");
        let hash = crate::plan_wash::design_hash(&plan);
        let mark_line = plan_claim::mark_line(&mark);
        // Ruling R-H2-1: the drawer, looking, is told "you", never the roster fallback.
        let drawn = plan_claim::DRAWN_HERE_BY_YOU;
        let fallback = "Drawn here by someone who played here";
        // Ruling R-H3a-3: the holder, looking, is told "You hold this mark", never the roster fallback.
        let holds = plan_claim::YOU_HOLD_THIS_MARK;
        let holds_fallback = "Someone who played here holds this mark";

        // The inspect window.
        hg.state.players[0].pending_inspect = Some(slot);
        hg.frames(4);
        assert!(shown_at(&hg, &mark_line).is_some(), "the mark's two words: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
        assert!(shown_at(&hg, drawn).is_some(), "who drew it here");
        assert!(shown_at(&hg, fallback).is_none(), "the drawer is never shown the fallback");
        assert!(shown_at(&hg, holds).is_none(), "nobody holds it yet");
        click_words(&mut hg, SHOW_THIS_IS_MINE, 0);
        let me = plan_claim::claimant_key(&pk).unwrap();
        assert!(plan_claim::holds(&hg.state.world.plan_tables, &hash, &mark, &me), "the press claimed the mark");
        hg.frames(2);
        assert!(shown_at(&hg, holds).is_some(), "the inspect window says who holds the mark");
        assert!(shown_at(&hg, holds_fallback).is_none(), "the holder is never shown the fallback");
        assert!(shown_at(&hg, SHOW_THIS_IS_MINE).is_none(), "no button once it is held");
        let hex = hex::encode(mark.0);
        assert!(painted(&hg).iter().all(|(t, _, _)| !t.to_lowercase().contains(&hex[..8])), "no hex of the mark");

        // Naming the copy: the name only.
        assert!(hg.state.name_held_copy(0, slot, "Stone Row"));
        let named = held(&hg, slot);
        assert_eq!((named.name.as_str(), named.mark, crate::plan_wash::design_hash(&named)), ("Stone Row", Some(mark), hash));
        hg.state.players[0].pending_inspect = None;
        hg.frames(2);

        // The plaque built from it carries the mark.
        hg.state.players[0].hotbar_slot = 8;
        let (cell, _) = plaque_ahead(&mut hg, 0, &named);
        assert_eq!(hg.state.world.architect_plaques[&cell].mark, Some(mark));
        open_seat_0(&mut hg, cell);
        for line in [mark_line.as_str(), drawn, holds] {
            assert!(shown_at(&hg, line).is_some(), "the plaque shows {line:?}: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
        }
        assert!(shown_at(&hg, fallback).is_none(), "the plaque never shows the drawer the fallback");
        assert!(shown_at(&hg, holds_fallback).is_none(), "the plaque never shows the holder the fallback");
        assert!(shown_at(&hg, SHOW_THIS_IS_MINE).is_none(), "already held");
        assert!(painted(&hg).iter().all(|(t, _, _)| !t.to_lowercase().contains(&hex[..8])), "no hex of the mark");
        click_words(&mut hg, "Close", 0);

        // A second capture of the shape: its own mark, the same drawer, nobody holding it; its plaque offers the
        // claim, and the press through the plaque window lands it.
        let second_slot = capture_at_seat_0(&mut hg, 420);
        let second = held(&hg, second_slot);
        let other = second.mark.expect("marked");
        assert_ne!(other, mark);
        let (cell, _) = plaque_ahead(&mut hg, 0, &second);
        open_seat_0(&mut hg, cell);
        assert!(shown_at(&hg, &plan_claim::mark_line(&other)).is_some());
        assert!(shown_at(&hg, drawn).is_some(), "the design's drawer, the first capture's");
        assert!(shown_at(&hg, holds).is_none(), "this mark is not held");
        click_words(&mut hg, SHOW_THIS_IS_MINE, 0);
        assert!(plan_claim::holds(&hg.state.world.plan_tables, &hash, &other, &me), "the plaque's press claimed its mark");
        hg.frames(2);
        assert!(shown_at(&hg, holds).is_some());
        assert_eq!(hg.state.world.plan_tables.makers[&hash].holds.len(), 2, "each mark its own claim");
    });
}

/// S11b (S11-05) — an unsent "Name your copy" draft belongs to one opening of the inspect window, by one persona.
/// Persona A types into the field (the draft is painted), closes without pressing; the computer switches to
/// persona B, who opens the same Plan: the field shows the Plan's own name, and undo in the field does not
/// bring A's text back. Then B types, closes and opens again: B's own unsent draft is gone too.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_name_draft_is_not_shown_after_the_window_closes() {
    let a = nostr::Keys::generate().public_key().to_bytes();
    let b = nostr::Keys::generate().public_key().to_bytes();
    let name = "Amber Heron";
    let drafted = |hg: &HeadlessGame, typed: &str| painted(hg).iter().any(|(t, _, _)| t.contains(typed));
    let type_in = |hg: &mut HeadlessGame, typed: &str| {
        let field = shown_at(hg, name).unwrap_or_else(|| panic!("the field: {:?}", painted(hg).iter().map(|p| &p.0).collect::<Vec<_>>()));
        click_point(hg, field.center());
        hg.state.renderer.egui.headless_events = vec![egui::Event::Text(typed.to_string())];
        hg.frames(2);
        assert!(drafted(hg, typed), "typed: {:?}", painted(hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    };
    let reopen = |hg: &mut HeadlessGame, slot: usize| {
        hg.state.players[0].pending_inspect = None;
        hg.frames(2);
        hg.state.players[0].pending_inspect = Some(slot);
        hg.frames(3);
    };
    let (mut hg, slot) = crate::save::with_signed_in_persona(Some(&hex::encode(a)), || {
        let mut hg = boot("name-draft", LocalRouting::Standalone);
        let slot = capture_at_seat_0(&mut hg, 400);
        assert!(hg.state.name_held_copy(0, slot, name));
        hg.state.players[0].pending_inspect = Some(slot);
        hg.frames(4);
        type_in(&mut hg, "Secret Den");
        hg.state.players[0].pending_inspect = None;
        hg.frames(2);
        (hg, slot)
    });
    crate::save::with_signed_in_persona(Some(&hex::encode(b)), || {
        hg.state.players[0].pending_inspect = Some(slot);
        hg.frames(3);
        assert!(!drafted(&hg, "Secret Den"), "A's draft is not shown to B");
        assert!(shown_at(&hg, name).is_some(), "the field shows the Plan's own name");
        let field = shown_at(&hg, name).unwrap();
        click_point(&mut hg, field.center());
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        let key = |pressed| egui::Event::Key { key: egui::Key::Z, physical_key: Some(egui::Key::Z), pressed, repeat: false, modifiers: ctrl };
        hg.state.renderer.egui.headless_events = vec![key(true), key(false)];
        hg.frames(2);
        assert!(!drafted(&hg, "Secret Den"), "undo does not bring A's draft back");

        type_in(&mut hg, "Hidden Barn");
        reopen(&mut hg, slot);
        assert!(!drafted(&hg, "Hidden Barn"), "closed and opened again: the unsent draft is gone");
        assert!(shown_at(&hg, name).is_some());
    });
}

/// S11b G1, S11-05 — Escape closing the inspect window and Use opening it again on the same slot in one frame
/// (before the frame sees the window shut) still starts a fresh draft: the closing itself drops it.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_name_draft_is_gone_after_a_same_frame_close_and_reopen() {
    let a = nostr::Keys::generate().public_key().to_bytes();
    let name = "Amber Heron";
    let drafted = |hg: &HeadlessGame, typed: &str| painted(hg).iter().any(|(t, _, _)| t.contains(typed));
    crate::save::with_signed_in_persona(Some(&hex::encode(a)), || {
        let mut hg = boot("name-draft-same-frame", LocalRouting::Standalone);
        let slot = capture_at_seat_0(&mut hg, 400);
        assert!(hg.state.name_held_copy(0, slot, name));
        hg.state.players[0].pending_inspect = Some(slot);
        hg.frames(4);
        let field = shown_at(&hg, name).unwrap_or_else(|| panic!("the field: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>()));
        click_point(&mut hg, field.center());
        hg.state.renderer.egui.headless_events = vec![egui::Event::Text("Secret Den".to_string())];
        hg.frames(2);
        assert!(drafted(&hg, "Secret Den"), "typed");
        // Escape, then Use on the same slot, between two frames.
        assert!(hg.state.close_topmost_ui_panel(), "Escape closes the inspect window");
        assert_eq!(hg.state.players[0].pending_inspect, None);
        hg.state.players[0].pending_inspect = Some(slot);
        hg.frames(3);
        assert!(!drafted(&hg, "Secret Den"), "the unsent draft did not survive the close");
        assert!(shown_at(&hg, name).is_some(), "the field shows the Plan's own name");
    });
}

/// S11b, S11-16 (ruling R2) — a derivative's plaque window shows "After a design by <two words>" for the verified
/// parent mark its row carries, through the seat's real maker view and the drawn window; never the key's hex.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_derivative_plaque_shows_after_a_design_by_its_parent() {
    let mut hg = boot("after-a-design", LocalRouting::Standalone);
    let plan = super::plaque_window::design("Annexe", 3);
    let (cell, _) = plaque_ahead(&mut hg, 0, &plan);
    let sign = |design: &[u8; 32]| crate::plan_mark::sign_mark(&crate::plan_mark::fresh_secret().unwrap(), design).unwrap();
    let (d_parent, d_child) = ([0x21; 32], crate::plan_wash::design_hash(&plan));
    let (parent, child) = (sign(&d_parent), sign(&d_child));
    let row = crate::plan_tables::MarkRow { design_hash: d_child, sig: child.sig, ancestors: vec![None, Some((d_parent, parent))] };
    hg.state.world.plan_tables.marks.insert(child.key, row);
    hg.state.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(child.key);
    let line = format!("After a design by {}", crate::plan_mark::two_words(&parent.key));
    let lines = hg.state.plaque_maker(0, cell).lines;
    assert_eq!(lines.iter().filter(|l| l.starts_with("After a design by")).collect::<Vec<_>>(), vec![&line], "one line, the verified parent's: {lines:?}");
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, &line).is_some(), "drawn in the plaque window: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    let hex = hex::encode(parent.key.0);
    assert!(painted(&hg).iter().all(|(t, _, _)| !t.contains(&hex)), "never the key's hex");
}
