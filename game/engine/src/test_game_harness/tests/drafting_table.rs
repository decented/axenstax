//! Tier 3 S11 step H3b-2 (decision 9; rulings R-H3b1-1, R-H3b1-3) — the Drafting Table window through the real
//! game (local GPU): a signed-in seat 0 right-clicks a table that no Builder has claimed, through the frame's
//! real click arm; the window opens with the table's own two actions; "Draw" is pressed with the frame's real
//! egui pointer input; one Blueprint Paper is taken and the drawn Plan (washed: its generated name) is in the
//! bag. Rigs from `plaque_window` (S6a F3b) and `plan_maker` (S11 H2).
use super::plan_maker::capture_at_seat_0;
use super::plaque_window::{boot, click_words, look_at, painted, paper, paper_count, shown_at};
use super::*;
use crate::block;
use crate::item::Item;
use crate::local_routing::LocalRouting;

fn words(hg: &HeadlessGame) -> Vec<String> {
    painted(hg).into_iter().map(|p| p.0).collect()
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_drafting_table_draws_from_the_folio_without_a_builder() {
    let pk = nostr::Keys::generate().public_key().to_bytes();
    crate::save::with_signed_in_persona(Some(&hex::encode(pk)), || {
        let mut hg = boot("drafting-table", LocalRouting::Standalone);
        // A capture enters seat 0's folio; the Plan itself leaves the bag, so the draw is the only Plan there.
        let slot = capture_at_seat_0(&mut hg, 400);
        let plan = super::plan_maker::held(&hg, slot);
        let design = crate::plan_wash::design_hash(&plan);
        let generated = crate::plan_wash::name_of(&design);
        hg.state.players[0].inventory.set_slot(slot, None);
        hg.state.players[0].inventory.set_slot(20, Some(paper(2)));
        hg.state.players[0].hotbar_slot = 8;
        assert!(hg.state.players[0].inventory.hotbar_slot(8).is_none(), "an empty hand");

        // A Drafting Table two blocks ahead, and no villager anywhere.
        let eye = hg.state.players[0].player.eye_pos();
        let cell = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32 - 2);
        hg.state.world.set_block(cell.0, cell.1, cell.2 + 1, block::AIR);
        hg.state.world.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
        look_at(&mut hg, 0, cell);
        hg.frames(2);
        right_click(&mut hg);
        let opened = hg.state.players[0].open_drafting.as_ref().map(|w| (w.cell, w.builder.is_none(), w.signed_in));
        assert_eq!(opened, Some((cell, true, true)), "the right-click opened the table's own window, no Builder");
        hg.frames(4);
        assert!(shown_at(&hg, crate::drafting::DRAW_FROM_YOUR_FOLIO).is_some(), "{:?}", words(&hg));
        assert!(shown_at(&hg, crate::plan_file_action::OPEN_A_PLAN_FILE).is_some(), "{:?}", words(&hg));
        assert!(shown_at(&hg, &generated).is_some(), "the entry by its generated name: {:?}", words(&hg));
        assert!(shown_at(&hg, crate::drafting_ui::COMMISSION_A_BUILD).is_none(), "no Builder, no commission");

        click_words(&mut hg, crate::drafting_ui::DRAW, 0);
        assert_eq!(paper_count(&hg, 0), 1, "one paper");
        let drawn: Vec<_> = (0..36)
            .filter_map(|i| match hg.state.players[0].inventory.slot(i).map(|s| &s.item) {
                Some(Item::Plan(p)) => Some(p.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(drawn.len(), 1, "the drawn Plan is in the bag");
        assert_eq!((crate::plan_wash::design_hash(&drawn[0]), drawn[0].mark, drawn[0].name.as_str()), (design, plan.mark, generated.as_str()));
        assert!(!drawn[0].is_master);
        hg.frames(2);
        assert!(shown_at(&hg, crate::drafting::DRAWN).is_some(), "{:?}", words(&hg));
        click_words(&mut hg, "Close", 0);
        assert!(hg.state.players[0].open_drafting.is_none(), "closed");
    });
}

/// S11b (S11-04) — a Drafting Table window belongs to the persona it was opened for. Persona A opens it (A's
/// folio listed); the computer then switches to persona B. A Draw pressed before the next frame takes nothing
/// (no paper, no Plan, no folio for B), and the next frame closes the window. Opened again by A, then signed
/// out: the next frame closes it too. Control: A's own window stays open and draws.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_table_window_left_open_across_a_sign_in_change_draws_nothing() {
    let a = nostr::Keys::generate().public_key().to_bytes();
    let b = nostr::Keys::generate().public_key().to_bytes();
    crate::save::with_signed_in_persona(Some(&hex::encode(a)), || {
        let mut hg = boot("drafting-switch", LocalRouting::Standalone);
        let slot = capture_at_seat_0(&mut hg, 400);
        hg.state.players[0].inventory.set_slot(slot, None);
        hg.state.players[0].inventory.set_slot(20, Some(paper(2)));
        let eye = hg.state.players[0].player.eye_pos();
        let cell = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32 - 2);
        hg.state.world.set_block(cell.0, cell.1, cell.2 + 1, block::AIR);
        hg.state.world.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
        let plans = |hg: &HeadlessGame| {
            (0..36).filter(|i| matches!(hg.state.players[0].inventory.slot(*i).map(|s| &s.item), Some(Item::Plan(_)))).count()
        };
        let open = |hg: &mut HeadlessGame| {
            hg.state.open_drafting_window(0, cell, None);
            hg.frames(2);
            let listed = hg.state.players[0].open_drafting.as_ref().map(|w| w.folio.entries().len());
            assert_eq!(listed, Some(1), "A's window, A's folio");
        };
        let b_folio = crate::folio::path(&crate::data_dir::data_root(), &b);

        open(&mut hg);
        crate::save::with_signed_in_persona(Some(&hex::encode(b)), || {
            assert_eq!(hg.state.draw_folio_entry(0, 0), crate::plan_file_action::SOMEONE_ELSE_NOW, "B draws nothing from A's window");
            assert_eq!((paper_count(&hg, 0), plans(&hg)), (2, 0), "nothing paid, nothing drawn");
            assert!(!b_folio.exists(), "nothing in B's folio");
            hg.frames(2);
            assert!(hg.state.players[0].open_drafting.is_none(), "the window closed at the switch");
        });

        open(&mut hg);
        crate::save::with_signed_in_persona(None, || {
            assert_eq!(hg.state.draw_folio_entry(0, 0), crate::plan_file_action::SOMEONE_ELSE_NOW, "signed out: nothing");
            hg.frames(2);
            assert!(hg.state.players[0].open_drafting.is_none(), "the window closed at the sign-out");
        });
        assert_eq!((paper_count(&hg, 0), plans(&hg)), (2, 0));

        open(&mut hg);
        hg.frames(2);
        assert!(hg.state.players[0].open_drafting.is_some(), "control: A's own window stays open");
        assert_eq!(hg.state.draw_folio_entry(0, 0), crate::drafting::DRAWN, "control: and draws");
        assert_eq!((paper_count(&hg, 0), plans(&hg)), (1, 1));
    });
}
