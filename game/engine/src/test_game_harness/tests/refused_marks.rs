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
    let button = shown_at(&hg, TAKE_A_COPY).unwrap();

    // Added by hand while the window is open, then the button where it was is pressed.
    std::fs::write(&list, format!("{}\n", hex::encode(key.0))).unwrap();
    super::plaque_window::click_point(&mut hg, button.center());
    assert_eq!((paper_count(&hg, 0), copies(&hg, 0).len()), (3, 0), "refused: nothing paid, nothing taken");
    assert_eq!(hg.state.players[0].pending_plaque, Some(cell), "the window stays open");
    hg.frames(2);
    assert!(shown_at(&hg, REFUSED_HERE).is_some(), "the window says why: {:?}", words(&hg));
    assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "and offers no copy");
    assert!(shown_at(&hg, REFUSE_THIS_MARK).is_none(), "nor the button for a mark already refused");
    // The press itself reads the list (not only the offer): a press under the window's last offer is refused.
    let shown = hg.state.players[0].plaque_drawn.map(|(_, s)| s);
    if let Some(shown) = shown {
        assert!(hg.state.take_plaque_copy(0, cell, shown).is_err());
    }
    let shown = crate::plan_copy::Shown { marker: crate::plan::marker(&award), free: false };
    assert_eq!(hg.state.take_plaque_copy(0, cell, shown), Err(crate::plan_copy::CopyRefusal::RefusedMark), "at the press");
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
