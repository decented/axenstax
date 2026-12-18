//! Inspect, Study and back in the real frame loop. Each of two local
//! players has a different pair of plans and one simulated controller.
use super::{
    HeadlessGame,
    plaque_window::{boot, click_point, copies, design, second_seat, shown_at},
};
use crate::{
    gamepad::GamepadSystem,
    item::{Item, ItemStack},
    local_routing::LocalRouting,
};
use gilrs::Button;

fn press(game: &mut HeadlessGame, seat: usize, button: Button) {
    for down in [true, false] {
        game.state.gamepad.button_for_test(seat, button, down);
    }
    game.tickless_frames(3);
}

fn studying(game: &HeadlessGame, seat: usize) -> bool {
    game.state.players[seat]
        .plan_study
        .as_ref()
        .is_some_and(|s| s.open())
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_plan_study_belongs_to_one_seat_and_back_visits_inspect_first() {
    let mut game = boot("study-split", LocalRouting::Standalone);
    game.state.gamepad = GamepadSystem::offline_for_test();
    game.state.p1_gamepad = Some(0);
    game.state.gamepad.pad_for_test(0);
    game.state.gamepad.pad_for_test(1);
    second_seat(&mut game);
    for seat in 0..2 {
        let p = &mut game.state.players[seat];
        p.inventory.clear();
        for (slot, width) in [(0, 3), (11 + seat, 4), (30 + seat, 5)] {
            let mut plan = design("Held drawing", width);
            if slot != 0 {
                plan.height = 2;
                plan.cells[0].ry = 1;
            }
            p.inventory.set_slot(
                slot,
                Some(ItemStack {
                    item: Item::Plan(Box::new(plan)),
                    count: 1,
                }),
            );
        }
        p.hotbar_slot = 0;
        p.pending_inspect = Some(0);
    }
    game.state.release_cursor();
    game.tickless_frames(6);
    let original = copies(&game, 1);
    let debug = game.state.show_debug;
    press(&mut game, 1, Button::West);
    assert!(studying(&game, 1) && !studying(&game, 0));
    assert!(shown_at(&game, "Slot 13").is_some());
    assert!(shown_at(&game, "Slot 12").is_none());
    let other_back = shown_at(&game, "B · Back").unwrap();
    click_point(&mut game, other_back.center());
    assert!(
        studying(&game, 1),
        "the first seat's mouse cannot close the other's Study"
    );
    press(&mut game, 1, Button::DPadRight);
    assert!(shown_at(&game, "Slot 32").is_some());
    press(&mut game, 1, Button::North);
    press(&mut game, 1, Button::DPadUp);
    assert!(shown_at(&game, "Empty").is_some());
    press(&mut game, 1, Button::DPadDown);
    assert!(shown_at(&game, "Empty").is_none());
    assert_eq!(game.state.show_debug, debug);
    assert_eq!(copies(&game, 1), original, "Down must not drop a Plan");

    press(&mut game, 0, Button::West);
    assert!(studying(&game, 0) && studying(&game, 1));
    assert!(game.state.close_topmost_ui_panel());
    assert!(!studying(&game, 0) && studying(&game, 1));
    assert!(game.state.p0_ui_modal_open() && !game.state.input.cursor_captured);
    press(&mut game, 1, Button::East);
    assert!(!studying(&game, 1));
    assert_eq!(game.state.players[1].pending_inspect, Some(0));
    press(&mut game, 1, Button::East);
    assert!(game.state.players[1].pending_inspect.is_none());
    assert!(!game.state.players[1].crafting_ui.open);
    assert!(!game.state.input.cursor_captured);
    press(&mut game, 0, Button::East);
    assert!(game.state.input.cursor_captured);
    assert!(
        game.state
            .players
            .iter()
            .all(|p| p.pending_inspect.is_none()
                && p.plan_study.is_none()
                && p.ghost_state.is_none()
                && !p.crafting_ui.open)
    );
}
