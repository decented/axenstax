//! No device, network transport or real save directory. Step the normal
//! native button/axis handlers, render frames and fixed player physics.

use super::{HeadlessGame, clear_pad};
use crate::gamepad::GamepadSystem;
use crate::menu::{MenuDialog, MenuState};
use crate::{GameMode, GameState};
use gilrs::{Axis, Button};
use glam::Vec3;
use std::time::{Duration, Instant};

#[path = "controller_journey.rs"]
mod journey;

fn press(game: &mut HeadlessGame, seat: usize, button: Button) {
    for pressed in [true, false] {
        game.state.gamepad.button_for_test(seat, button, pressed);
    }
    game.tickless_frames(1);
}

pub(super) fn open_first_world(game: &mut HeadlessGame) {
    game.tickless_frames(5);
    press(game, 0, Button::DPadDown);
    game.tickless_frames(1);
    press(game, 0, Button::South);
    game.tickless_frames(5);
    assert!(
        matches!(&game.state.mode, GameMode::Menu(m) if matches!(m.dialog, MenuDialog::Create { .. }))
    );
}

/// Start focuses Resume. Walk the visible button column using the same
/// discrete presses as a physical D-pad and activate the selected button.
fn pause_choice(game: &mut HeadlessGame, down: u8) {
    press(game, 0, Button::Start);
    assert!(matches!(game.state.mode, GameMode::Paused { .. }));
    game.tickless_frames(3);
    for _ in 0..down {
        press(game, 0, Button::DPadDown);
        game.tickless_frames(2);
    }
    press(game, 0, Button::South);
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_controller_home_create_first_spawn_inventory_pause_and_back() {
    let _root = crate::save::WorldsRootGuard::new("controller-home");
    let mut game = HeadlessGame {
        state: pollster::block_on(GameState::new_headless(1280, 720)),
    };
    game.state.gamepad = GamepadSystem::offline_for_test();
    game.state.mode = GameMode::Menu(Box::new(MenuState::new()));
    game.state.graphics.controls_card_seen = false;
    open_first_world(&mut game);
    press(&mut game, 0, Button::East);
    assert!(matches!(&game.state.mode, GameMode::Menu(m) if matches!(m.dialog, MenuDialog::None)));
    assert!(crate::save::list_world_entries().is_empty());
    open_first_world(&mut game);
    press(&mut game, 0, Button::South);
    assert!(matches!(game.state.mode, GameMode::Loading(_)));
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(game.state.mode, GameMode::Playing) {
        assert!(Instant::now() < deadline, "did not enter the local world");
        game.ui_frames(1);
    }
    assert_eq!(game.state.p1_gamepad, Some(0));
    assert!(game.state.controls_card_open);
    // Suppress the profile write on dismissal while keeping the real card.
    game.state.graphics.controls_card_seen = true;
    game.tickless_frames(3);
    press(&mut game, 0, Button::DPadDown);
    press(&mut game, 0, Button::South);
    assert!(!game.state.controls_card_open);
    assert_eq!(game.state.players.len(), 1);
    assert!(
        !game
            .state
            .gamepad
            .take_tick_intent(0, 0.05)
            .unwrap()
            .jump_held
    );
    press(&mut game, 0, Button::East);
    assert!(game.state.players[0].crafting_ui.open);
    let yaw = game.state.players[0].camera.yaw;
    game.state.gamepad.axis_for_test(0, Axis::RightStickX, 1.0);
    game.tickless_frames(2);
    assert_eq!(game.state.players[0].camera.yaw, yaw);
    game.state.gamepad.axis_for_test(0, Axis::RightStickX, 0.0);
    press(&mut game, 0, Button::DPadRight);
    press(&mut game, 0, Button::South);
    assert!(game.state.players[0].crafting_ui.open);
    assert_eq!(game.state.players.len(), 1);
    press(&mut game, 0, Button::East);
    assert!(!game.state.players[0].crafting_ui.open);
    pause_choice(&mut game, 0);
    assert!(matches!(game.state.mode, GameMode::Playing));
    assert!(
        !game
            .state
            .gamepad
            .take_tick_intent(0, 0.05)
            .unwrap()
            .jump_held
    );
    pause_choice(&mut game, 4);
    assert!(game.state.controls_card_open);
    game.tickless_frames(2);
    press(&mut game, 0, Button::East);
    assert!(!game.state.controls_card_open && !game.state.players[0].crafting_ui.open);
    pause_choice(&mut game, 5);
    assert!(game.state.settings_panel.open);
    game.tickless_frames(2);
    press(&mut game, 0, Button::East);
    assert!(matches!(game.state.mode, GameMode::Paused { .. }));
    assert!(!game.state.settings_panel.open);
    press(&mut game, 0, Button::East);
    assert!(matches!(game.state.mode, GameMode::Playing));
    pause_choice(&mut game, 3);
    assert!(matches!(
        game.state.mode,
        GameMode::Paused {
            confirm_quit: true,
            ..
        }
    ));
    press(&mut game, 0, Button::East);
    assert!(matches!(
        game.state.mode,
        GameMode::Paused {
            confirm_quit: false,
            ..
        }
    ));
    press(&mut game, 0, Button::East);
    assert!(matches!(game.state.mode, GameMode::Playing));
    assert!(!game.state.players[0].crafting_ui.open);
}

fn run_sticks(game: &mut HeadlessGame, spawn: Vec3, fps: u32) -> Vec<Vec3> {
    let start = Instant::now();
    game.state.reset_tick_timing();
    game.state.last_tick = start;
    let tick = game.state.tick_counter;
    for (seat, player) in game.state.players.iter_mut().enumerate() {
        player.player = crate::physics::Player::new(spawn);
        player.player.on_ground = true;
        player.camera.yaw = 0.0;
        player.camera.pitch = 0.0;
        let pads = &mut game.state.gamepad;
        pads.axis_for_test(seat, Axis::LeftStickY, if seat == 0 { 1.0 } else { -1.0 });
        pads.axis_for_test(seat, Axis::RightStickX, if seat == 0 { 0.17 } else { -1.0 });
        pads.axis_for_test(
            seat,
            Axis::RightStickY,
            if seat == 0 { 0.55 } else { -0.55 },
        );
    }
    // Exactly half a second through the real frame clock, including an
    // initial zero-delta sample. Ten ticks of walking at all three rates.
    for frame in 0..=fps / 2 {
        game.state.play_timing.test_now =
            Some(start + Duration::from_secs_f64(f64::from(frame) / f64::from(fps)));
        game.ui_frames(1);
    }
    assert_eq!(game.state.tick_counter - tick, 10);
    game.state
        .players
        .iter()
        .enumerate()
        .map(|(seat, player)| {
            let yaw = if seat == 0 { -0.03125 } else { 1.25 };
            let pitch = if seat == 0 { 0.625 } else { -0.625 };
            assert!(
                (player.camera.yaw - yaw).abs() < 1e-5,
                "seat {seat}, {fps} fps, yaw {}",
                player.camera.yaw
            );
            assert!(
                (player.camera.pitch - pitch).abs() < 1e-5,
                "seat {seat}, {fps} fps, pitch {}",
                player.camera.pitch
            );
            let travel = player.player.pos - spawn;
            assert!(
                if seat == 0 {
                    travel.z < -0.4
                } else {
                    travel.z > 0.4
                },
                "seat {seat}, {fps} fps: {travel:?}"
            );
            travel
        })
        .collect()
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_controller_solo_and_couch_sticks_at_30_60_120_fps() {
    let _root = crate::save::WorldsRootGuard::new("controller-feel");
    let mut game = HeadlessGame::boot_into_world("controller-feel");
    game.state.gamepad = GamepadSystem::offline_for_test();
    game.state
        .set_play_mode(crate::play_mode::PlayMode::Creative);
    let [x, y, z] = clear_pad(&mut game, None);
    let spawn = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
    for (owner, count) in [(None, 1), (Some(0), 1), (Some(0), 2)] {
        game.state.p1_gamepad = owner;
        if count == 2 {
            press(&mut game, 1, Button::South);
            let tick = game.state.gamepad.take_tick_intent(1, 0.05).unwrap();
            assert!(!tick.jump_pressed && !tick.jump_held && !tick.toggle_flight);
        }
        assert_eq!(game.state.players.len(), count);
        let reference = run_sticks(&mut game, spawn, 30);
        for fps in [60, 120] {
            let travelled = run_sticks(&mut game, spawn, fps);
            for (a, b) in reference.iter().zip(travelled) {
                // Turning while moving samples the previous rendered aim
                // at each tick. Bound the positional difference, not just
                // the number of input events delivered.
                assert!(
                    a.distance(b) < 0.08,
                    "seat motion {a:?} vs {b:?} at {fps} fps"
                );
            }
        }
    }
    // A tap released between ticks still reaches the next one. Another
    // player's open inventory cannot suppress it or rotate their view.
    game.state.players[0].crafting_ui.open = true;
    game.state.players[1].player = crate::physics::Player::new(spawn);
    game.state.players[1].player.on_ground = true;
    game.state.gamepad.pad_for_test(1).last_a_time = None;
    press(&mut game, 1, Button::South);
    game.tickless_frames(4);
    game.ticks(1);
    assert!(game.state.players[1].player.velocity.y > 0.0);
    assert!(!game.state.players[1].player.flying);
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_controller_steps_only_use_the_playing_first_seat() {
    use winit::keyboard::KeyCode;
    let _root = crate::save::WorldsRootGuard::new("controller-steps");
    let mut game = HeadlessGame::boot_into_world_sized(
        "controller-steps", 640, 360, crate::local_routing::LocalRouting::Standalone,
    );
    game.state.gamepad = GamepadSystem::offline_for_test();
    game.state.graphics.large_guide_text = true;
    game.state.graphics.key_bindings.clear();
    game.state.input.set_bindings(crate::keybindings::Bindings::defaults().into());
    game.state.p1_gamepad = None;
    let footer = |game: &HeadlessGame| {
        game.state.renderer.egui.last_shapes.iter().find_map(|s| {
            let egui::Shape::Text(t) = &s.shape else { return None };
            let text = t.galley.text();
            (text.ends_with(" close") && text.contains(" next ")).then(|| text.to_owned())
        })
    };

    // H is a UI edge, including frames without a simulation tick.
    let help = |game: &mut HeadlessGame| {
        game.state.press_key(KeyCode::KeyH);
        game.state.input.key_released(KeyCode::KeyH);
        game.tickless_frames(3);
    };
    help(&mut game);
    assert!(footer(&game).unwrap().ends_with("H close"));
    help(&mut game);
    assert!(!game.state.show_objective);
    // A solo keyboard player can also use the spare pad.
    press(&mut game, 0, Button::DPadLeft);
    game.tickless_frames(3);
    let first = footer(&game).unwrap();
    assert!(first.starts_with("1/") && first.contains("D-pad right"));
    game.state.gamepad.button_for_test(0, Button::DPadRight, true);
    game.tickless_frames(1);
    let second = footer(&game).unwrap();
    assert!(second.starts_with("2/"));
    game.state.gamepad.button_for_test(0, Button::DPadRight, false);
    game.tickless_frames(3);
    assert_eq!(footer(&game).as_ref(), Some(&second));

    press(&mut game, 0, Button::East);
    assert!(game.state.players[0].crafting_ui.open && footer(&game).is_none());
    press(&mut game, 0, Button::DPadLeft);
    assert!(game.state.show_objective && game.state.players[0].crafting_ui.pad_focus.is_some());
    press(&mut game, 0, Button::East);
    game.tickless_frames(3);
    assert_eq!(footer(&game).as_ref(), Some(&first));
    press(&mut game, 0, Button::DPadLeft);
    assert!(!game.state.show_objective);
    for btn in [Button::Start, Button::DPadLeft, Button::Start] {
        press(&mut game, 0, btn);
        assert!(!game.state.show_objective);
    }
    assert!(matches!(game.state.mode, GameMode::Playing));

    // In couch play the keyboard player's former bonus pad belongs to
    // the second seat. It cannot open, dismiss or page the first's help.
    press(&mut game, 0, Button::South);
    assert_eq!(game.state.players.len(), 2);
    press(&mut game, 0, Button::DPadLeft);
    assert!(!game.state.show_objective);
    help(&mut game);
    let keyboard = footer(&game).unwrap();
    for button in [Button::DPadRight, Button::DPadLeft] {
        press(&mut game, 0, button);
        assert_eq!(footer(&game).as_ref(), Some(&keyboard));
    }

    // Now give each seat its own pad, with the same first-seat rule.
    game.state.p1_gamepad = Some(0);
    press(&mut game, 1, Button::DPadLeft);
    assert!(game.state.show_objective);
    press(&mut game, 0, Button::DPadLeft);
    assert!(!game.state.show_objective);
    game.state.controls_card_open = true;
    press(&mut game, 0, Button::DPadLeft);
    assert!(!game.state.show_objective);
    press(&mut game, 0, Button::East);
    assert!(!game.state.controls_card_open);
    press(&mut game, 0, Button::DPadLeft);
    game.tickless_frames(3);
    let assigned = footer(&game).unwrap();
    assert!(assigned.starts_with("1/") && assigned.contains("D-pad right"));
    press(&mut game, 1, Button::DPadRight);
    assert_eq!(footer(&game).as_ref(), Some(&assigned));
}
