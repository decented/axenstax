//! Tier 3 S11 step H4 (decision 12; ruling R-H3b2-4) — through the real game (local GPU): a refusal added
//! while the plaque window is open applies at once (no stale answer, nothing paid), the host's "Refuse this
//! mark" button writes the list; and the Drafting Table window closes when its seat leaves reach or the table
//! goes. Rigs from `plaque_window` (S6a F3b).
use super::plaque_window::{boot, click_words, copies, design, open_seat_0, painted, paper, paper_count, plaque_ahead, shown_at};
use super::*;
use crate::block;
use crate::local_routing::LocalRouting;
use crate::plan_copy::COSTS_ONE_PAPER;
use crate::plan_mark::MarkKey;
use crate::plan_ui::TAKE_A_COPY;
use crate::refused_marks::{REFUSED_HERE, REFUSE_THIS_MARK};
use glam::Vec3;

fn words(hg: &HeadlessGame) -> Vec<String> {
    painted(hg).into_iter().map(|p| p.0).collect()
}

/// `a_refusal_added_while_the_plaque_window_is_open_applies` — seat 0 (the host) opens a marked plaque's
/// window: the copy is offered with its price, and "Refuse this mark". The host's refused-marks file gains the
/// mark while the window stays open: the very next press takes nothing (paper and bag unchanged) and the window
/// says why; the file emptied again, the window offers the copy and one press buys one. Then the host's own
/// "Refuse this mark" writes the mark into the file, and the window stops offering copies.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_refusal_added_while_the_plaque_window_is_open_applies() {
    let mut hg = boot("refused-open", LocalRouting::Standalone);
    let (cell, award) = plaque_ahead(&mut hg, 0, &design("Refused Barn", 3));
    let key = MarkKey([0x5A; 32]);
    hg.state.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(key);
    hg.state.players[0].inventory.set_slot(5, Some(paper(3)));
    let list = crate::refused_marks::path(&crate::save::world_dir(&hg.state.world_name));
    let _ = std::fs::remove_file(&list);
    open_seat_0(&mut hg, cell);
    assert!(shown_at(&hg, COSTS_ONE_PAPER).is_some() && shown_at(&hg, TAKE_A_COPY).is_some(), "{:?}", words(&hg));
    assert!(shown_at(&hg, REFUSE_THIS_MARK).is_some(), "the host is offered the button: {:?}", words(&hg));
    let drawn = hg.state.players[0].plaque_drawn.map(|(_, s)| s).expect("the window recorded the offer it drew");

    // Added by hand while the window is open. A press under the offer the window last drew (the button the
    // seat saw) is refused at the press: nothing paid, nothing taken, the window open.
    std::fs::write(&list, format!("{}\n", hex::encode(key.0))).unwrap();
    assert_eq!(hg.state.take_plaque_copy(0, cell, drawn), Err(crate::plan_copy::CopyRefusal::RefusedMark), "at the press");
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (3, 0), "refused: nothing paid, nothing taken");
    assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "the window stays open");
    hg.frames(2);
    assert!(shown_at(&hg, REFUSED_HERE).is_some(), "the window says why: {:?}", words(&hg));
    assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "and offers no copy");
    assert!(shown_at(&hg, REFUSE_THIS_MARK).is_none(), "nor the button for a mark already refused");
    let shown = crate::plan_copy::Shown { marker: crate::plan::marker(&award), mark: Some(key), free: false };
    assert_eq!(hg.state.take_plaque_copy(0, cell, shown), Err(crate::plan_copy::CopyRefusal::RefusedMark));
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (3, 0));

    // Emptied by hand: the open window offers the copy again, and it buys one.
    std::fs::write(&list, "# nothing refused\n").unwrap();
    hg.frames(2);
    click_words(&mut hg, TAKE_A_COPY, 0);
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (2, 1), "one paper for one Plan");

    // The host's own button.
    click_words(&mut hg, REFUSE_THIS_MARK, 0);
    let text = std::fs::read_to_string(&list).unwrap();
    assert!(text.starts_with("# nothing refused\n") && text.contains(&hex::encode(key.0)), "the button wrote the mark: {text}");
    hg.frames(2);
    assert!(shown_at(&hg, REFUSED_HERE).is_some() && shown_at(&hg, TAKE_A_COPY).is_none(), "{:?}", words(&hg));
    assert!(!words(&hg).iter().any(|w| w.contains(&hex::encode(key.0))), "a mark is never shown as hex");
    let _ = std::fs::remove_file(&list);
}

/// Ruling R-H3b2-4 — the Drafting Table window closes when its seat walks out of the reach a container window
/// uses (`container_window::container_in_reach`), when the table is gone, and when the seat dies.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_drafting_table_window_closes_when_its_seat_leaves_reach() {
    let mut hg = boot("drafting-reach", LocalRouting::Standalone);
    let eye = hg.state.players[0].player.eye_pos();
    let cell = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32 - 2);
    hg.state.world.set_block(cell.0, cell.1, cell.2 + 1, block::AIR);
    hg.state.world.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
    let home = hg.state.players[0].player.pos;
    for how in ["walks away", "table gone", "dies"] {
        hg.state.world.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
        hg.state.players[0].player.pos = home;
        hg.state.open_drafting_window(0, cell, None);
        hg.frames(3);
        assert_eq!(hg.state.players[0].open_drafting.as_ref().map(|w| w.cell), Some(cell), "{how}: open within reach");
        match how {
            "walks away" => hg.state.players[0].player.pos = home + Vec3::new(0.0, 0.0, 12.0),
            "table gone" => {
                hg.state.world.set_block(cell.0, cell.1, cell.2, block::AIR);
            }
            _ => hg.state.players[0].combat.dead = true,
        }
        hg.frames(2);
        assert!(hg.state.players[0].open_drafting.is_none(), "{how}: the window closed");
        if how == "dies" {
            break;
        }
    }
}

/// Mutation survivor (H4 3, folio form) — a folio draw asks the refused marks as they are at the press, not as
/// last read: seat 0 (signed in) draws its own capture at a Drafting Table, which reads the list (allowed). A
/// refusal of the capture's mark is then added to the file by hand, with nothing else reading it in between (no
/// plaque window, no hosting panel): the next draw is refused, with nothing taken (paper, bag and folio as they
/// were). Emptied again, the draw goes ahead.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_refusal_added_after_the_list_was_read_refuses_the_next_folio_draw() {
    use crate::item::Item;
    let pk = nostr::Keys::generate().public_key().to_bytes();
    crate::save::with_signed_in_persona(Some(&hex::encode(pk)), || {
        let mut hg = boot("refused-folio", LocalRouting::Standalone);
        let slot = super::plan_maker::capture_at_seat_0(&mut hg, 400);
        let key = super::plan_maker::held(&hg, slot).mark.expect("a signed-in capture is marked");
        hg.state.players[0].inventory.set_slot(slot, None);
        hg.state.players[0].inventory.set_slot(20, Some(paper(3)));
        let list = crate::refused_marks::path(&crate::save::world_dir(&hg.state.world_name));
        let _ = std::fs::remove_file(&list);
        let eye = hg.state.players[0].player.eye_pos();
        let cell = (eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32 - 2);
        hg.state.world.set_block(cell.0, cell.1, cell.2 + 1, block::AIR);
        hg.state.world.set_block(cell.0, cell.1, cell.2, block::DRAFTING_TABLE);
        hg.state.open_drafting_window(0, cell, None);
        hg.frames(2);
        let plans = |hg: &HeadlessGame| {
            (0..36).filter(|i| matches!(hg.state.players[0].inventory.slot(*i).map(|s| &s.item), Some(Item::Plan(_)))).count()
        };
        let folio_file = crate::folio::path(&crate::data_dir::data_root(), &pk);

        assert_eq!(hg.state.draw_folio_entry(0, 0), crate::drafting::DRAWN, "allowed: the list (none) was read");
        assert_eq!((paper_count(&hg, 0), plans(&hg)), (2, 1));

        std::fs::write(&list, format!("{}\n", hex::encode(key.0))).unwrap();
        let folio_before = std::fs::read(&folio_file).unwrap();
        assert_eq!(hg.state.draw_folio_entry(0, 0), REFUSED_HERE, "the list as it is at the press");
        assert_eq!((paper_count(&hg, 0), plans(&hg)), (2, 1), "refused: nothing paid, nothing taken");
        assert_eq!(std::fs::read(&folio_file).unwrap(), folio_before, "the folio unchanged");

        std::fs::write(&list, "# nothing refused\n").unwrap();
        assert_eq!(hg.state.draw_folio_entry(0, 0), crate::drafting::DRAWN, "emptied: the draw goes ahead");
        assert_eq!((paper_count(&hg, 0), plans(&hg)), (1, 2));
        let _ = std::fs::remove_file(&list);
    });
}
