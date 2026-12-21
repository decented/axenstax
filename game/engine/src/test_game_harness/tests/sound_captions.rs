//! Drive the actual muted listener, thunder tick, HUD priority and pause
//! paths. The CPU tests cover attenuation, split views and phone geometry.
use super::*;
use crate::{block, game_window::HEADLESS_UNFOCUSED};
use web_time::{Duration, Instant};

fn caption(state: &crate::GameState) -> Option<&'static str> {
    state
        .sound_captions
        .line(0, Instant::now(), state.rain_effect())
}

fn painted(hg: &HeadlessGame, line: &str) -> bool {
    hg.state
        .renderer
        .egui
        .last_shapes
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Text(text) if text.galley.text() == line))
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_sound_captions_in_silence_and_after_focus_changes() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-sound-captions");
    hg.tickless_frames(2);
    let state = &mut hg.state;
    state.audio = crate::audio::AudioEngine::new_silent();
    state.graphics.audio_muted = true;
    state.graphics.thunder_volume = 0.0;
    state.audio.set_master(0.0, true);
    state.graphics.sound_captions = false;
    state.weather_rain_until = 0;
    state.weather_storm_until = 0;
    state.weather_clear_until = state.tick_counter + 600;
    state.show_debug = false;
    state.show_objective = false;
    state.toast = None;
    state.silence_ambience();
    let eye = state.players[0].player.eye_pos().floor().as_ivec3();
    let (x, y, z) = (eye.x, eye.y + 4, eye.z);
    let original = state.world.get_block(x, y, z);
    state.world.set_block(x, y, z, block::WATER_WHEEL_TURNING);
    state.graphics.reduce_motion = true;
    state.present_ambience(0.25);
    assert!(
        !state
            .wheel_sound
            .heard_by(state.players[0].player.eye_pos())
    );
    state.graphics.reduce_motion = false;
    state.present_ambience(0.25);
    assert!(
        state
            .wheel_sound
            .heard_by(state.players[0].player.eye_pos())
    );
    assert_eq!(caption(state), None);
    assert!(!state.audio.ambience_enabled());
    state.graphics.sound_captions = true;
    state.present_ambience(0.25);
    assert_eq!(caption(state), Some("Wheel clacks"));
    assert!(!state.audio.ambience_enabled());
    hg.tickless_frames(1);
    assert!(painted(&hg, "Wheel clacks"));
    hg.state.toast = Some((
        "An important notice".into(),
        Instant::now() + Duration::from_secs(30),
    ));
    hg.tickless_frames(1);
    assert!(!painted(&hg, "Wheel clacks"));
    hg.state.toast = None;
    hg.state.show_objective = true;
    hg.tickless_frames(1);
    assert!(!painted(&hg, "Wheel clacks"));
    hg.state.show_objective = false;
    hg.state.world.set_block(x, y, z, original);
    hg.state.present_ambience(0.01);
    assert_eq!(caption(&hg.state), None);

    // A strike has already flashed. The caption follows the real queue,
    // even when both master and thunder gain are zero.
    let delay = crate::thunder::delay_ticks(30.0);
    hg.state.thunder_queue.schedule(30.0);
    hg.ticks(delay - 1);
    assert_eq!(caption(&hg.state), None);
    hg.ticks(1);
    assert_eq!(caption(&hg.state), Some("Thunder rolls"));
    hg.state.toast = None;
    hg.tickless_frames(1);
    assert!(painted(&hg, "Thunder rolls"));
    HEADLESS_UNFOCUSED.with(|flag| flag.set(true));
    hg.state.present_ambience(0.05);
    HEADLESS_UNFOCUSED.with(|flag| flag.set(false));
    hg.state.present_ambience(0.05);
    assert_eq!(caption(&hg.state), None);

    // A live loop starts again when play resumes. A past rumble never does.
    hg.state.weather_clear_until = 0;
    hg.state.weather_rain_until = hg.state.tick_counter + 600;
    let eye = hg.state.players[0].player.eye_pos().floor().as_ivec3();
    hg.state
        .world
        .set_block(eye.x, eye.y + 3, eye.z, block::GLASS);
    hg.state.present_ambience(0.05);
    assert_eq!(caption(&hg.state), Some("Rain taps above"));
    hg.state.mode = GameMode::Paused {
        confirm_quit: false,
        confirm_creative: false,
    };
    hg.state.harness_frame();
    assert_eq!(caption(&hg.state), None);
    hg.state.mode = GameMode::Playing;
    hg.state.present_ambience(0.05);
    assert_eq!(caption(&hg.state), Some("Rain taps above"));
    hg.state.graphics.sound_captions = false;
    hg.state.present_ambience(0.05);
    assert_eq!(caption(&hg.state), None);
}

/// The prediction has no authority to announce a completed drop. An honest
/// drop lands once, while a mismatched claim is corrected without a drop.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_strict_drop_feedback_is_neutral_on_acceptance_and_refusal() {
    use crate::action_identity::InventoryMode;
    use crate::item::{ItemStack, MaterialId};

    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode("strict-drop-feedback", InventoryMode::Strict);
    let boundary = hg.state.remote_client.as_ref().unwrap().applied_window_boundary();
    crate::window_events::apply_through(&mut server.server.players[slot], boundary, 0);
    let sticks = ItemStack::new_material(MaterialId::Stick, 5);
    hg.state.players[0].inventory.set_slot(0, Some(sticks.clone()));
    server.server.players[slot].inventory.set_slot(0, Some(sticks));
    hg.state.graphics.sound_captions = true;
    hg.state.audio = crate::audio::AudioEngine::new_silent();
    hg.state.players[0].drop_ready_tick = 0;
    hg.state.sound_captions.clear();

    hg.state.send_drop_request(0, 0);
    assert_eq!(caption(&hg.state), Some("Drop queued"));
    assert_eq!(hg.state.players[0].inventory.slot(0).map(|s| s.count), Some(4));
    assert_eq!(server.server.players[slot].possession.drops, 0);
    for _ in 0..6 { harness_step(&mut server, &mut hg); }
    assert_eq!(server.server.players[slot].possession.drops, 1);
    assert_eq!(server.server.players[slot].inventory.slot(0).map(|s| s.count), Some(4));
    assert_eq!(hg.state.players[0].inventory.slot(0).map(|s| s.count), Some(4));
    assert_ne!(caption(&hg.state), Some("Item dropped"));

    // The authority still holds the sticks. Make the fixture's client claim
    // stone in that slot; the server's actual refusal must restore its copy.
    hg.state.players[0].inventory.set_slot(0, Some(ItemStack::new_block(block::STONE, 2)));
    hg.state.players[0].drop_ready_tick = 0;
    hg.state.sound_captions.clear();
    hg.state.send_drop_request(0, 0);
    assert_eq!(caption(&hg.state), Some("Drop queued"));
    assert_eq!(hg.state.players[0].inventory.slot(0).map(|s| s.count), Some(1));
    for _ in 0..6 { harness_step(&mut server, &mut hg); }
    let sp = &server.server.players[slot];
    assert_eq!(sp.possession.drops, 1, "the refused request must not throw another item");
    assert_eq!(sp.strict_refusals.other, 1);
    let expected = ItemStack::new_material(MaterialId::Stick, 4);
    assert_eq!(sp.inventory.slot(0), Some(&expected));
    assert_eq!(hg.state.players[0].inventory.slot(0), Some(&expected));
    assert_ne!(caption(&hg.state), Some("Item dropped"));

    // An empty hand reserves no action and has no pending feedback.
    hg.state.sound_captions.clear();
    hg.state.players[0].drop_ready_tick = 0;
    hg.state.send_drop_request(0, 1);
    assert_eq!(caption(&hg.state), None);
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_tool_warnings_belong_to_the_acting_seat() {
    use crate::crafting::{Tool, ToolMaterial, ToolType};
    use crate::item::ItemStack;

    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-tool-warning-seats");
    let pos = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(pos + glam::Vec3::new(2.0, 0.0, 0.0)), 1);
    hg.state.graphics.sound_captions = true;
    hg.state.audio = crate::audio::AudioEngine::new_silent();
    hg.state.sound_captions.clear();
    hg.state.toast = None;

    let mut pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Stone);
    pick.durability = pick.max_durability() / 10 + 1;
    hg.state.players[1].inventory.set_slot(0, Some(ItemStack::new_tool(pick)));
    let wear = hg.state.players[1].inventory.use_hotbar_tool(0);
    hg.state.handle_tool_use(1, wear);
    let line = |hg: &HeadlessGame, seat| hg.state.sound_captions.line(seat, Instant::now(), hg.state.rain_effect());
    assert_eq!(line(&hg, 0), None);
    assert_eq!(line(&hg, 1), Some("Tool nearly broken"));
    assert!(hg.state.players[0].tool_warning.is_none());
    let message = "Your Stone Pickaxe is almost broken — repair or replace soon.";
    assert_eq!(hg.state.players[1].tool_warning.as_ref().map(|(msg, _)| msg.as_str()), Some(message));
    assert!(hg.state.toast.is_none());
    hg.tickless_frames(2);
    assert!(painted(&hg, message));
    let ctx = &hg.state.renderer.egui.ctx;
    let right = crate::craft_ui::viewport_points(ctx, &hg.state.screens[1].viewport);
    let toast = ctx.memory(|m| m.area_rect(egui::Id::new(("tool_warning", 1usize)))).expect("seat one's warning was drawn");
    assert!(right.contains_rect(toast), "the warning stays in seat one's viewport: {toast:?}");
    assert!(ctx.memory(|m| m.area_rect(egui::Id::new(("tool_warning", 0usize)))).is_none());

    hg.state.sound_captions.clear();
    hg.state.players[1].tool_warning = None;
    pick.durability = 1;
    hg.state.players[0].inventory.set_slot(0, Some(ItemStack::new_tool(pick)));
    let wear = hg.state.players[0].inventory.use_hotbar_tool(0);
    hg.state.handle_tool_use(0, wear);
    assert_eq!(line(&hg, 0), Some("Tool breaks"));
    assert_eq!(line(&hg, 1), None);
    assert_eq!(hg.state.players[0].tool_warning.as_ref().map(|(msg, _)| msg.as_str()), Some("Your Stone Pickaxe broke!"));
    assert!(hg.state.players[1].tool_warning.is_none());
    assert!(hg.state.toast.is_none());
}

/// Exercise the same renderer, input and menu transitions as a player.
/// A virtual output can capture this run without access to the microphone.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_audio_world_lobby_and_trials() {
    use winit::keyboard::KeyCode;
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-sound-walk");
    let state = &mut hg.state;
    state.graphics.audio_quality = 1;
    state.graphics.audio_muted = false;
    state.graphics.master_volume = 0.85;
    state.graphics.music_volume = 1.;
    state.graphics.ambience_volume = 1.;
    state.graphics.effects_volume = 1.;
    state.audio.configure(&state.graphics);
    let listen = std::env::var_os("AXENSTAX_LISTEN").is_some();
    let play = |hg: &mut HeadlessGame, seconds: u64| {
        let until = Instant::now() + Duration::from_secs(if listen { seconds } else { 0 });
        loop {
            hg.frames(2);
            if Instant::now() >= until {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    hg.state.input.key_pressed(KeyCode::KeyW);
    play(&mut hg, 6);
    hg.state.input.key_released(KeyCode::KeyW);
    assert!(matches!(
        hg.state.audio.test_theme(),
        Some("woodland" | "cave_music")
    ));
    // Use the actual listener and mixer. A single changed cell must
    // reshape the mix within one probe, without waiting on a decoder.
    let eye = hg.state.players[0].player.eye_pos().floor().as_ivec3();
    let at = eye + glam::IVec3::X;
    let previous = hg.state.world.get_block(at.x, at.y, at.z);
    let air = hg.state.world.get_block(eye.x, eye.y, eye.z);
    hg.state.world.set_block(eye.x, eye.y, eye.z, block::AIR);
    hg.state.world.set_block(at.x, at.y, at.z, block::CAMPFIRE);
    hg.state.audio.test_environment();
    hg.state.update_soundscape();
    assert!(hg.state.audio.test_environment()[6] > 0.);
    hg.state.world.set_block(eye.x, eye.y, eye.z, block::WATER);
    hg.state.update_soundscape();
    let submerged = hg.state.audio.test_environment();
    assert!(submerged[5] > 0.);
    assert_eq!(submerged[6], 0.);
    hg.state.world.set_block(eye.x, eye.y, eye.z, air);
    hg.state.world.set_block(at.x, at.y, at.z, previous);
    hg.state.weather_rain_until = hg.state.tick_counter + 360;
    play(&mut hg, 3);
    for quality in [0, 2, 1] {
        hg.state.graphics.audio_quality = quality;
        hg.state.audio.configure(&hg.state.graphics);
        hg.frames(2);
    }
    assert!(hg.state.leave_world(
        crate::world_exit::SaveChoice::Save,
        crate::world_exit::ExitTo::Lobby
    ));
    play(&mut hg, 6);
    assert_eq!(hg.state.audio.test_theme(), Some("lobby"));
    super::trials_island::play_from_lobby(&mut hg, crate::scenario::trials_island_def());
    // A render can precede the first simulation tick. Exercise that state
    // even when the adapter was slow enough to initialise the visit already.
    let visit = hg.state.island.take();
    hg.state.update_soundscape();
    assert_eq!(hg.state.audio.test_theme(), Some("trials"), "before the first island tick");
    hg.state.island = visit;
    play(&mut hg, 6);
    assert_eq!(hg.state.audio.test_theme(), Some("trials"));
    hg.state.graphics.audio_muted = true;
    hg.state.audio.configure(&hg.state.graphics);
    assert!(!hg.state.audio.ambience_enabled());
}
