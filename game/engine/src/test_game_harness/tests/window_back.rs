//! A controller's Back (B) in the Great Work, Gate Arch and joined Work windows, through the real game: it closes the
//! window of the seat that pressed it, and nothing else opens or closes on that press.
use super::great_works_raise::{aim, both, centre, joined_site, local_raised, local_site};
use super::plaque_window::tap_b;
use super::*;
use crate::block;
use crate::local_routing::LocalRouting;
use crate::works_wire::WorkTarget;
use glam::Vec3;

/// Seats 0 and 1 at a raised Work, each on a controller of its own.
fn two_pads_at_a_raised_work(tag: &str) -> (HeadlessGame, crate::places::state::Cell, crate::places::state::Cell) {
    let (mut hg, stone, plaque, _) = local_raised(tag);
    hg.state.p1_gamepad = Some(0);
    hg.state.gamepad.pad_for_test(0);
    hg.state.gamepad.pad_for_test(1);
    assert_eq!(hg.state.add_local_seat(hg.state.players[0].player.pos + Vec3::new(1.0, 0.0, 0.0)), 1);
    hg.frames(2);
    (hg, stone, plaque)
}

fn nothing_else_opened(hg: &HeadlessGame, seat: usize) {
    let p = &hg.state.players[seat];
    assert!(!p.crafting_ui.open, "seat {seat}: no inventory on the same press");
    assert!(!hg.state.seat_modal_open(seat), "seat {seat}: free to play");
}

/// Raising day opens the Work Plaque for every seat near it. Each seat's own B closes its own.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_each_seats_back_closes_the_work_plaque_that_opened_by_itself() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, plaque) = two_pads_at_a_raised_work("pad-back-raising");
    for seat in 0..2 {
        hg.state.works_windows.raising_queue[seat] = Some(plaque);
    }
    hg.logical_ticks(1);
    for seat in 0..2 {
        assert!(hg.state.players[seat].open_work_plaque.as_ref().is_some_and(|w| w.raising_day), "seat {seat}'s opened");
    }
    tap_b(&mut hg, 1);
    assert!(hg.state.players[1].open_work_plaque.is_none(), "seat 1's B closed its own");
    nothing_else_opened(&hg, 1);
    assert!(hg.state.players[0].open_work_plaque.is_some(), "and not seat 0's");
    tap_b(&mut hg, 0);
    assert!(hg.state.players[0].open_work_plaque.is_none(), "seat 0's B closed seat 0's");
    nothing_else_opened(&hg, 0);
    tap_b(&mut hg, 1);
    assert!(hg.state.players[1].crafting_ui.open, "with no window open B is the inventory again");
    assert!(hg.state.world.works.at_stone(stone).is_some());
}

/// A seat riding when the plaque opens is not left behind it: B closes the window, though a riding seat's B does
/// nothing else.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_riding_seats_back_closes_the_work_plaque() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, _, plaque) = two_pads_at_a_raised_work("pad-back-riding");
    hg.state.open_work_plaque(1, plaque);
    let cart = hg.state.ecs.spawn(());
    hg.state.players[1].riding = Some(cart);
    // One frame with no tick inside it, so the stand-in ride lasts the press.
    hg.state.tick_accumulator = web_time::Duration::ZERO;
    hg.state.last_tick = web_time::Instant::now();
    hg.state.gamepad.press_b_for_test(1);
    hg.frames(1);
    assert!(hg.state.players[1].open_work_plaque.is_none());
    assert!(!hg.state.players[1].crafting_ui.open);
}

/// One pad named for two seats (seat one left after its pad went): B closes the lower seat's window alone, opens
/// nothing for the higher, and never closes the higher seat's window.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_back_on_a_shared_pad_closes_the_lower_seats_work_window_only() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, plaque) = two_pads_at_a_raised_work("pad-back-shared");
    hg.state.p1_gamepad = Some(1);
    assert_eq!(crate::local_join::ui_pad_index(1, hg.state.p1_gamepad, 2), Some(1), "pad 1 is named for both");
    hg.state.open_work_plaque(0, plaque);
    tap_b(&mut hg, 1);
    assert!(hg.state.players[0].open_work_plaque.is_none(), "the lower seat's closed");
    assert!(!hg.state.players[1].crafting_ui.open, "and the press opened nothing for the higher seat");
    // Seat 1 stands by the stone, in its window's reach.
    hg.state.players[1].player.pos = Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32, stone.2 as f32 - 2.5);
    hg.state.open_work_plaque(0, plaque);
    hg.state.open_work_stone(1, [stone.0, stone.1, stone.2]);
    tap_b(&mut hg, 1);
    assert!(hg.state.players[0].open_work_plaque.is_none());
    assert!(hg.state.players[1].open_work_stone.is_some(), "one B, one seat's window");
    hg.state.players[0].crafting_ui.open = false;
    tap_b(&mut hg, 1);
    assert!(hg.state.players[1].open_work_stone.is_some(), "the press is not the higher seat's own");
    assert!(!hg.state.players[1].crafting_ui.open, "nor spent on its inventory");
}

/// The Cornerstone and the Hearth still close on B, in seat 1's own window.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_back_still_closes_the_cornerstone_and_the_hearth() {
    let _signed_out = crate::persona_bound::bound_as(1, None);
    let (mut hg, stone, _) = local_site("pad-back-stone", LocalRouting::Standalone);
    assert_eq!(hg.state.add_local_seat(Vec3::new(stone.0 as f32 + 0.5, stone.1 as f32, stone.2 as f32 - 2.5)), 1);
    hg.state.gamepad.pad_for_test(0);
    hg.frames(2);
    hg.state.open_work_stone(1, [stone.0, stone.1, stone.2]);
    tap_b(&mut hg, 0);
    assert!(hg.state.players[1].open_work_stone.is_none());
    nothing_else_opened(&hg, 1);
    hg.state.players[1].open_hearth = Some((stone.0 + 8, stone.1, stone.2));
    hg.state.gamepad.press_b_for_test(0);
    hg.frames(1);
    assert!(hg.state.players[1].open_hearth.is_none());
    nothing_else_opened(&hg, 1);
}

/// The Gate Arch, which only seat 0 opens.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_back_closes_the_gate_arch() {
    let mut h = super::gate_crossing::at_home("pad-back-arch");
    let s = &mut h.hg.state;
    s.gamepad.pad_for_test(0);
    s.open_arch_window(0, h.keystone);
    let _ = super::gate_crossing::painted_until(s, &[crate::gate_travel_ui::ARCH_TITLE]);
    assert!(s.players[0].open_arch.is_some());
    s.gamepad.press_b_for_test(0);
    s.harness_frame();
    s.harness_frame();
    assert!(s.players[0].open_arch.is_none(), "B closed the arch window");
    assert!(!s.players[0].crafting_ui.open, "and opened no inventory");
    assert!(s.world.gates.line_at(h.keystone).is_some(), "and left the line alone");
    super::gate_crossing::finish();
}

/// A joined seat's window: B closes it, tells the server, and opens no inventory.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_back_closes_a_joined_seats_work_window() {
    const KEY: u8 = 1;
    let (mut hg, mut server, _slot, stone) = joined_site("pad-back-joined", KEY);
    let place = crate::places::state::PlaceKey::new(stone.0.div_euclid(16), stone.2.div_euclid(16));
    let row = crate::works::testing::raised(place, stone);
    let plaque = crate::works::plaque::plaque_cell(&row).expect("a plaque cell");
    server.server.world.works.pick(row).expect("the row fits");
    both(&mut hg, &mut server, plaque, block::WORK_PLAQUE);
    hg.state.gamepad.pad_for_test(0);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    for (cell, want) in [(stone, WorkTarget::Stone([stone.0, stone.1, stone.2])), (plaque, WorkTarget::Plaque([plaque.0, plaque.1, plaque.2]))] {
        aim(&mut hg, 0, centre(cell));
        right_click(&mut hg);
        for _ in 0..4 {
            harness_step(&mut server, &mut hg);
        }
        assert_eq!(hg.state.players[0].open_joined_work, Some(want));
        hg.state.gamepad.press_b_for_test(0);
        for _ in 0..4 {
            harness_step(&mut server, &mut hg);
        }
        assert_eq!(hg.state.players[0].open_joined_work, None, "B closed {want:?}");
        assert!(hg.state.remote_client.as_ref().unwrap().work_target().is_none(), "and the server was told");
        assert!(!hg.state.players[0].crafting_ui.open, "and no inventory opened");
        // The server takes one opening each 20 ticks.
        for _ in 0..21 {
            harness_step(&mut server, &mut hg);
        }
    }
}
