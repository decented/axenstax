//! Playtest 2026-12-14: a parrot on the shoulder slid its owner left at 2 blocks a second,
//! through an open inventory and across a restart, and nothing got it down. Through the real
//! game: nobody is moved at any heading, a reload keeps it so, and sneak and Use with an
//! empty hand brings the parrot down, at home and on somebody else's server.
use super::*;
use crate::companion::{CompanionData, CompanionState};
use crate::mob::MobType;
use crate::play_mode::PlayMode;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

const HEADINGS: u32 = 8;

fn parrot(hg: &HeadlessGame) -> hecs::Entity {
    let found: Vec<_> = hg.state.ecs.query::<&CompanionData>().iter().filter(|(_, d)| d.is_tamed()).map(|(e, _)| e).collect();
    assert_eq!(found.len(), 1, "one tamed parrot");
    found[0]
}

fn state_of(ecs: &hecs::World, e: hecs::Entity) -> CompanionState {
    ecs.get::<&CompanionData>(e).unwrap().state
}

/// How far the body moves over a second at each heading.
fn drift(hg: &mut HeadlessGame) -> f32 {
    let mut worst: f32 = 0.0;
    for n in 0..HEADINGS {
        hg.state.players[0].camera.yaw = std::f32::consts::TAU * n as f32 / HEADINGS as f32;
        let from = hg.state.players[0].player.pos;
        hg.ticks(20);
        let d = hg.state.players[0].player.pos - from;
        worst = worst.max(d.x.hypot(d.z));
    }
    worst
}

fn empty_hands(hg: &mut HeadlessGame) {
    let p = &mut hg.state.players[0];
    p.inventory = crate::inventory::Inventory::new();
    p.hotbar_slot = 0;
    p.offhand = None;
    hg.state.input.cursor_captured = true;
}

fn press_use(hg: &mut HeadlessGame) {
    hg.state.input.mouse_button_pressed(MouseButton::Right);
    hg.frames(1);
    hg.state.input.mouse_button_released(MouseButton::Right);
    hg.frames(1);
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_parrot_on_the_shoulder_moves_nobody_and_comes_down() {
    isolate_saves();
    let name = format!("parrot-shoulder-{}", std::process::id());
    let mut hg = HeadlessGame::boot_into_world(&name);
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.ecs.clear();
    clear_pad(&mut hg, None);
    hg.ticks(5);
    let at = hg.state.players[0].player.pos;
    let pet = crate::entity::spawn_mob(&mut hg.state.ecs, MobType::Parrot, at);
    {
        let mut d = hg.state.ecs.get::<&mut CompanionData>(pet).unwrap();
        d.ownership.owner_pubkey = crate::tameable::local_owner_key(0);
        d.state = CompanionState::Perch;
    }
    assert!(drift(&mut hg) < 1e-3, "nobody is moved by the parrot on their shoulder");
    hg.state.players[0].crafting_ui.open = true;
    assert!(drift(&mut hg) < 1e-3, "nor with the bag open");
    hg.state.players[0].crafting_ui.open = false;

    // The world comes back with the parrot still up there, and nobody moves.
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    hg.reopen_world(&name);
    let pet = parrot(&hg);
    assert_eq!(state_of(&hg.state.ecs, pet), CompanionState::Perch, "still on the shoulder");
    assert!(drift(&mut hg) < 1e-3, "nobody is moved after a reload");

    // Use alone leaves it; sneak and Use brings it down, once.
    empty_hands(&mut hg);
    let ahead = hg.state.players[0].player.eye_pos() + glam::Vec3::new(0.0, 0.2, -1.0);
    aim_at(&mut hg, ahead);
    press_use(&mut hg);
    assert_eq!(state_of(&hg.state.ecs, pet), CompanionState::Perch, "a plain Use is not the gesture");
    hg.ticks(10);
    hg.state.input.key_pressed(KeyCode::ShiftLeft);
    press_use(&mut hg);
    hg.state.input.key_released(KeyCode::ShiftLeft);
    assert_eq!(state_of(&hg.state.ecs, pet), CompanionState::Follow, "down, and following");
    assert_eq!(hg.state.toast.as_ref().map(|t| t.0.as_str()), Some("Parrot: Follow"));
    hg.ticks(5);
    assert!(drift(&mut hg) < 1e-3, "and it nudges nobody along once it is down");
}

/// The same on somebody else's server, whose copy of the body is the real one.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_joiners_parrot_comes_down_from_the_shoulder() {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client("parrot-joined");
    server.server.players[slot].verified_pubkey = Some([7; 32]);
    let key = server.server.players[slot].pet_owner_key().expect("signed in");
    crate::remote_mobs::purge_private_mobs(&mut server.server.ecs);
    let at = server.server.players[slot].player.pos;
    let pet = crate::entity::spawn_mob(&mut server.server.ecs, MobType::Parrot, at);
    {
        let mut d = server.server.ecs.get::<&mut CompanionData>(pet).unwrap();
        d.ownership.owner_pubkey = key;
        d.state = CompanionState::Perch;
    }
    for _ in 0..10 {
        harness_step(&mut server, &mut hg);
    }
    let from = server.server.players[slot].player.pos;
    for _ in 0..40 {
        harness_step(&mut server, &mut hg);
    }
    let d = server.server.players[slot].player.pos - from;
    assert!(d.x.hypot(d.z) < 1e-3, "the server moves nobody: {d:?}");

    empty_hands(&mut hg);
    hg.state.input.key_pressed(KeyCode::ShiftLeft);
    harness_step(&mut server, &mut hg);
    press_use(&mut hg);
    settle(&mut server, &mut hg);
    hg.state.input.key_released(KeyCode::ShiftLeft);
    assert_eq!(state_of(&server.server.ecs, pet), CompanionState::Follow, "down on the server");
}
