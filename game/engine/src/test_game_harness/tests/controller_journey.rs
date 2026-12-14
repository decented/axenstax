//! Real menu, load, fixed ticks, ray, mining yield, placement, exit and
//! resume. Device numbers here are physical, even when seats change.

use super::*;
use crate::block;
use gilrs::Button::{DPadDown, DPadLeft, DPadUp, LeftTrigger2, RightTrigger2, South, Start};

// Device zero was unplugged at Home. The first player uses the second
// device, then another device appears with a fresh hardware index.
const FIRST: usize = 1;
const SECOND: usize = 2;

fn navigate(game: &mut HeadlessGame, keys: &[Button]) {
    for &button in keys {
        press(game, FIRST, button);
        game.tickless_frames(2);
    }
}

fn enter(game: &mut HeadlessGame) {
    press(game, FIRST, South);
    assert!(matches!(game.state.mode, GameMode::Loading(_)));
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(game.state.mode, GameMode::Playing) {
        assert!(Instant::now() < deadline, "did not enter the local world");
        game.ui_frames(1);
    }
    assert_eq!(game.state.players.len(), 1);
    assert_eq!(game.state.p1_gamepad, Some(0));
    assert_eq!(game.state.world.get_block(201, 68, -202), crate::rail::TRACK);
}

// The injected clock only paces the normal frame loop. Never reposition
// either player, supply a block, call a menu action or edit a voxel here.
fn prime(game: &mut HeadlessGame) {
    game.state.reset_tick_timing();
    game.state.play_timing.test_now = Some(game.state.last_tick);
    game.ui_frames(1);
}

fn step(game: &mut HeadlessGame, ticks: u32) {
    let before = game.state.tick_counter;
    for _ in 0..ticks {
        game.state.play_timing.test_now = Some(game.state.last_tick + Duration::from_millis(50));
        game.ui_frames(1);
    }
    assert_eq!(game.state.tick_counter - before, u64::from(ticks));
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_controller_millrace_dig_place_save_quit_resume_and_join() {
    let _root = crate::save::WorldsRootGuard::new("controller-millrace");
    let mut game = HeadlessGame {
        state: pollster::block_on(GameState::new_headless(1280, 720)),
    };
    game.state.gamepad = GamepadSystem::offline_for_test();
    game.state.mode = GameMode::Menu(Box::new(MenuState::new()));
    game.state.graphics.controls_card_seen = false;
    game.state.gamepad.connection_for_test(0, false);
    game.state.gamepad.connection_for_test(FIRST, true);
    game.tickless_frames(5);
    navigate(&mut game, &[DPadDown, South]);
    assert!(matches!(&game.state.mode, GameMode::Menu(m) if matches!(m.dialog, MenuDialog::Create { .. })));
    navigate(&mut game, &[DPadDown, DPadDown, DPadLeft, South, DPadUp, DPadUp]);
    assert!(matches!(&game.state.mode, GameMode::Menu(m) if matches!(&m.dialog,
        MenuDialog::Create { world_type, .. } if world_type == crate::millrace::OPTION)));
    enter(&mut game);
    assert!(game.state.controls_card_open);
    // Avoid a settings write. The player still needs to dismiss the real card.
    game.state.graphics.controls_card_seen = true;
    game.tickless_frames(3);
    let folder = game.state.world_name.clone();
    for trigger in [LeftTrigger2, RightTrigger2] {
        game.state.gamepad.trigger_for_test(FIRST, trigger, 1.0);
    }
    press(&mut game, FIRST, South);
    assert!(!game.state.controls_card_open);
    prime(&mut game);
    let start = game.state.players[0].player.pos;
    game.state.gamepad.axis_for_test(FIRST, Axis::LeftStickX, -1.0);
    step(&mut game, 10);
    game.state.gamepad.axis_for_test(FIRST, Axis::LeftStickX, 0.0);
    game.state.gamepad.axis_for_test(FIRST, Axis::RightStickY, -1.0);
    step(&mut game, 8);
    game.state.gamepad.axis_for_test(FIRST, Axis::RightStickY, 0.0);
    step(&mut game, 2);
    let player = &game.state.players[0];
    assert!(start.x - player.player.pos.x > 0.5);
    assert_eq!(player.break_progress, 0, "held through Controls");
    assert!(!player.crafting_ui.open && player.player.on_ground);
    // Look down from the brow at the first step below it, clear of the cart.
    let [x, y, z] = player.target_block.expect("looking at the grassy step");
    assert_eq!((x, y, z), (199, 68, -201));
    assert_eq!(game.state.world.get_block(x, y, z), block::GRASS);
    assert!(!game.state.world.is_placed(x, y, z));
    assert!(player.inventory.hotbar_slot(player.hotbar_slot).is_none());
    for trigger in [LeftTrigger2, RightTrigger2] {
        game.state.gamepad.trigger_for_test(FIRST, trigger, 0.0);
    }
    step(&mut game, 1);
    game.state.gamepad.trigger_for_test(FIRST, RightTrigger2, 1.0);
    let cost = crate::crafting::break_time_ticks(block::GRASS, None);
    step(&mut game, cost - 1);
    assert_eq!(game.state.world.get_block(x, y, z), block::GRASS);
    assert_eq!(game.state.players[0].break_progress, cost - 1);
    step(&mut game, 1);
    game.state.gamepad.trigger_for_test(FIRST, RightTrigger2, 0.0);
    step(&mut game, 1);
    assert_eq!(game.state.world.get_block(x, y, z), block::AIR);
    let player = &game.state.players[0];
    let drop = player
        .placeable_id_for(crate::hands::Hand::Main)
        .expect("real mining yield");
    assert_eq!(player.inventory.hotbar_slot(player.hotbar_slot).unwrap().count, 1);
    game.state.gamepad.trigger_for_test(FIRST, LeftTrigger2, 1.0);
    step(&mut game, 1);
    assert_eq!(game.state.world.get_block(x, y, z), drop);
    assert!(game.state.world.is_placed(x, y, z));
    let player = &game.state.players[0];
    assert!(player.inventory.hotbar_slot(player.hotbar_slot).is_none());
    let saved_position = player.player.pos;
    game.state.reset_tick_timing();
    // Keep both triggers squeezed until the first playable frame after reload.
    game.state.gamepad.trigger_for_test(FIRST, RightTrigger2, 1.0);
    navigate(&mut game, &[Start, DPadDown, DPadDown, South]);
    assert!(matches!(&game.state.mode, GameMode::Menu(m) if m.worlds.len() == 1));
    assert!(crate::save::world_dir(&folder).join("world.dat").is_file());
    game.tickless_frames(5);
    navigate(&mut game, &[DPadDown]);
    enter(&mut game);
    assert_eq!(game.state.world_name, folder);
    assert!(!game.state.controls_card_open);
    assert!(game.state.players[0].player.pos.distance(saved_position) < 0.05);
    assert!(game.state.world.is_placed(x, y, z));
    assert_eq!(game.state.world.get_block(x, y, z), drop);
    prime(&mut game);
    step(&mut game, 3);
    assert_eq!(game.state.players[0].break_progress, 0, "held through Save and Quit");
    for trigger in [LeftTrigger2, RightTrigger2] {
        game.state.gamepad.trigger_for_test(FIRST, trigger, 0.0);
    }
    step(&mut game, 1);
    game.state.gamepad.trigger_for_test(FIRST, RightTrigger2, 1.0);
    step(&mut game, 2);
    assert_eq!(game.state.players[0].breaking_pos, Some([x, y, z]));
    assert_eq!(
        game.state.players[0].break_progress, 2,
        "RT must work immediately on return"
    );
    game.state.gamepad.trigger_for_test(FIRST, RightTrigger2, 0.0);
    game.state.reset_tick_timing();

    // Device zero still absent. A new pad must not need its slot number.
    game.state.gamepad.connection_for_test(SECOND, true);
    press(&mut game, FIRST, Start);
    assert!(matches!(game.state.mode, GameMode::Paused { .. }));
    for pressed in [true, false] {
        game.state.gamepad.button_for_test(SECOND, South, pressed);
    }
    press(&mut game, FIRST, Button::East);
    assert!(matches!(game.state.mode, GameMode::Playing));
    assert_eq!(game.state.players.len(), 1, "a menu press cannot join");
    press(&mut game, SECOND, South);
    assert_eq!(game.state.players.len(), 2);
    prime(&mut game);
    let yaw = game.state.players[0].camera.yaw;
    game.state.gamepad.axis_for_test(SECOND, Axis::RightStickX, 1.0);
    step(&mut game, 4);
    assert_eq!(game.state.players[0].camera.yaw, yaw);
    let other_yaw = game.state.players[1].camera.yaw;
    assert!(other_yaw < -0.4);
    game.state.reset_tick_timing();
    // Even a simultaneous Start and A on P1 must leave the unplug pause up.
    game.state.gamepad.connection_for_test(SECOND, false);
    game.state.gamepad.button_for_test(FIRST, Start, true);
    press(&mut game, FIRST, South);
    assert!(matches!(game.state.mode, GameMode::Paused { .. }));
    game.state.gamepad.button_for_test(FIRST, Start, false);
    game.state.gamepad.connection_for_test(SECOND, true);
    game.tickless_frames(3);
    press(&mut game, FIRST, South);
    assert!(matches!(game.state.mode, GameMode::Playing));
    prime(&mut game);
    step(&mut game, 3);
    assert_eq!(game.state.players.len(), 2);
    assert_eq!(game.state.players[1].camera.yaw, other_yaw, "unplug released the stick");
    game.state.reset_tick_timing();
}
