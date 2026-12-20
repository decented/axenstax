//! Drive the actual muted listener, thunder tick, HUD priority and pause
//! paths. The CPU tests cover attenuation, split views and phone geometry.
use super::*;
use crate::{block, game_window::HEADLESS_UNFOCUSED};
use web_time::{Duration, Instant};

fn caption(state: &crate::GameState) -> Option<&'static str> {
    state.sound_captions.line(0, Instant::now(), state.rain_effect())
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
    assert!(!state.wheel_sound.heard_by(state.players[0].player.eye_pos()));
    state.graphics.reduce_motion = false;
    state.present_ambience(0.25);
    assert!(state.wheel_sound.heard_by(state.players[0].player.eye_pos()));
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
    hg.state.world.set_block(eye.x, eye.y + 3, eye.z, block::GLASS);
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

/// Exercise the same renderer, input and menu transitions as a player.
/// A virtual output can capture this run without access to the microphone.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_audio_world_lobby_and_trials() {
    use winit::keyboard::KeyCode;
    isolate_saves();
    let mut hg=HeadlessGame::boot_into_world("harness-sound-walk");
    let state=&mut hg.state;
    state.graphics.audio_quality=1;
    state.graphics.audio_muted=false;
    state.graphics.master_volume=0.85;
    state.graphics.music_volume=1.;
    state.graphics.ambience_volume=1.;
    state.graphics.effects_volume=1.;
    state.audio.configure(&state.graphics);
    let listen=std::env::var_os("AXENSTAX_LISTEN").is_some();
    let play=|hg:&mut HeadlessGame,seconds:u64|{
        let until=Instant::now()+Duration::from_secs(if listen{seconds}else{0});
        loop{
            hg.frames(2);
            if Instant::now()>=until{break}
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    hg.state.input.key_pressed(KeyCode::KeyW);
    play(&mut hg,6);
    hg.state.input.key_released(KeyCode::KeyW);
    assert!(matches!(hg.state.audio.test_theme(),Some("woodland"|"cave_music")));
    hg.state.weather_rain_until=hg.state.tick_counter+360;
    play(&mut hg,3);
    for quality in [0,2,1]{
        hg.state.graphics.audio_quality=quality;
        hg.state.audio.configure(&hg.state.graphics);
        hg.frames(2);
    }
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save,crate::world_exit::ExitTo::Lobby));
    play(&mut hg,6);
    assert_eq!(hg.state.audio.test_theme(),Some("lobby"));
    super::trials_island::play_from_lobby(&mut hg,crate::scenario::trials_island_def());
    play(&mut hg,6);
    assert_eq!(hg.state.audio.test_theme(),Some("trials"));
    hg.state.graphics.audio_muted=true;
    hg.state.audio.configure(&hg.state.graphics);
    assert!(!hg.state.audio.ambience_enabled());
}
