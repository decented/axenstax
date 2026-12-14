//! Opt-in native rehearsal. See docs/testing/performance-route.md. No world
//! readback, output or frame limiter inside the timed loop.

use super::{HOME, SEED, START, TRACK, WHEEL, block, cell, feet, new_world, read, save};
use crate::graphics_settings::{FrameLimit, GraphicsPreset, GraphicsSettings};
use crate::local_routing::{LocalRouting, SessionMode};
use crate::test_game_harness::HeadlessGame;
use crate::weather::{self, Sky};
use crate::world_exit::{ExitTo, SaveChoice};
use crate::{GameMode, GameState};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

mod drive;

const SIZE: (u32, u32) = (1920, 1080);
// Cumulative deadlines keep the clock running over both transitions.
const WARM: [u64; 3] = [6, 14, 20];
const SMOKE: [u64; 3] = [12, 24, 40];
const FULL: [u64; 3] = [180, 360, 600];

fn boot() -> HeadlessGame {
    let mut s = pollster::block_on(GameState::new_headless_routed(SIZE.0, SIZE.1, LocalRouting::SoloHosted));
    s.graphics = GraphicsSettings::from_preset(GraphicsPreset::Medium);
    // The native frame pacer sleeps even without a window. Keep all the
    // Medium quality dials but remove its software 60 Hz cap.
    s.graphics.frame_limit = FrameLimit::Uncapped;
    s.graphics.controls_card_seen = true;
    s.graphics.auto_quality = false;
    s.graphics.audio_muted = true;
    s.sync_graphics_to_engine();
    // Standalone headless screenshots omit inventory textures. Populate
    // the ordinary HUD handles before any UI pass, as on a window.
    let r = &mut s.renderer;
    r.egui
        .upload_block_textures(&r.device, &r.queue, &crate::texture_registry::base_textures(), 16);
    r.egui.headless_screen = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(SIZE.0 as f32, SIZE.1 as f32),
    ));
    s.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
    HeadlessGame { state: s }
}

/// Start on untouched v4 terrain through the ordinary one-shot Crossing load.
/// Keep mobs out of the way of a repeatable mouse target. Repair the two
/// sleepers and choose the upper line before measuring, in both copies.
fn load(hg: &mut HeadlessGame, folder: &str) -> Value {
    let started = Instant::now();
    let (mut meta, pref) = new_world();
    meta.difficulty = "peaceful".into();
    meta.mobs_enabled = false;
    save::save_world_meta(folder, &meta).unwrap();
    assert!(matches!(hg.state.mode, GameMode::Menu(_)));
    hg.state.test_menu_action = Some(crate::menu::MenuAction::LoadWorld(folder.into(), pref));
    while !matches!(hg.state.mode, GameMode::Playing) {
        hg.frames(1);
        assert!(started.elapsed() < Duration::from_secs(180), "Millrace did not load");
    }
    let entry = started.elapsed();
    let s = &mut hg.state;
    assert_eq!(s.session_mode(), SessionMode::LocalAuthority);
    let hs = s.hosted_server.as_ref().unwrap();
    assert!(hs.local_only() && hs.lends_host_world() && !hs.has_remote_clients());
    assert_eq!(s.players.len(), 1);
    assert!(!s.world.mobs_enabled);
    assert_eq!(s.difficulty, "peaceful");
    assert_eq!(s.players[0].spawn_pos, feet(START));
    assert_eq!(s.biome_gen.seed, SEED);
    assert_eq!(read(&s.world, WHEEL), block::WATER_WHEEL);
    assert_eq!(read(&s.world, HOME), TRACK);
    assert_eq!(s.play_mode, crate::play_mode::PlayMode::Survival);
    assert!(s.players[0].riding.is_none());
    for (at, id) in [
        ((2, 0, 7), block::OAK_PLANKS),
        ((2, 0, 8), block::OAK_PLANKS),
        ((2, 1, 7), TRACK),
        ((2, 1, 8), TRACK),
        ((3, 1, 13), TRACK),
    ] {
        assert_eq!(read(&s.world, at), block::AIR, "expected a fresh broken crossing");
        let (x, y, z) = cell(at);
        s.world.set_block(x, y, z, id);
        s.world.set_placed(x, y, z, true);
        crate::lighting::update_for_block_change(&mut s.world, (x, y, z), block::AIR, id, &s.registry);
        s.rebuild_chunks_for_lighting(x, y, z);
    }
    s.sync_graphics_to_engine();
    s.write_clock(10000, 0);
    s.write_weather(weather::command_window(Sky::Rain, 480, s.tick_counter));
    s.reset_tick_timing();
    // Drain the first submission (including any pending atlas uploads)
    // separately. Leave the usual streaming and rebuild budgets in effect.
    let first = Instant::now();
    s.harness_frame();
    s.renderer.rehearse_frame();
    assert_eq!((s.renderer.width, s.renderer.height), SIZE);
    assert_eq!(s.renderer.world_render_size(), SIZE);
    assert_eq!(s.graphics.frame_limit, FrameLimit::Uncapped);
    assert!(!s.graphics.auto_quality);
    assert_eq!(s.effective_render_distance(), 7);
    json!({"entry_s":entry.as_secs_f64(),"first_completed_frame_ms":first.elapsed().as_secs_f64()*1000.0})
}

fn run(s: &mut GameState, deadlines: [u64; 3]) -> Value {
    let mut drive = drive::Drive::new(s);
    let first_tick = s.hosted_server.as_ref().unwrap().server_tick_for_test();
    let mut samples = Vec::with_capacity(240_000);
    let mut ends = [(0, 0); 3];
    let mut draws = 0u64;
    let mut culled = 0u64;
    let mut autosaves = Vec::new();
    s.reset_tick_timing();
    s.play_timing.route.start();
    let start = Instant::now();
    let mut last = start;
    for (leg, seconds) in deadlines.into_iter().enumerate() {
        drive.begin(s, leg);
        let until = start + Duration::from_secs(seconds);
        let mut progress = drive.progress(leg);
        let mut changed_at = s.tick_counter;
        while last < until {
            let before = s.autosave_counter;
            let (wait, save_timings) = crate::save_transaction::rehearsal_timing::frame(|| drive.frame(s, leg));
            if drive.progress(leg) != progress {
                progress = drive.progress(leg);
                changed_at = s.tick_counter;
            }
            assert!(
                s.tick_counter - changed_at < 400,
                "no progress on leg {leg} for 20 simulation seconds"
            );
            // One frame takes the world's moment. A later one hears how the save
            // thread got on, its stages named "save thread: ...".
            let attempted_autosave = s.autosave_counter < before;
            let heard_back = !attempted_autosave && !save_timings.is_empty();
            draws += u64::from(s.renderer.last_draw_stats.draw_calls);
            culled += u64::from(s.renderer.last_draw_stats.culled);
            let now = Instant::now();
            if attempted_autosave || heard_back {
                autosaves.push(json!({
                    "attempted": attempted_autosave,
                    "frame": samples.len() + 1,
                    "start_ms": (last - start).as_secs_f64() * 1000.0,
                    "frame_ms": (now - last).as_secs_f64() * 1000.0,
                    "leg": (["rain", "build", "cart"][leg]),
                    "tick": s.tick_counter,
                    "save_timings": save_timings,
                }));
            }
            samples.push((now - last, wait));
            last = now;
            assert!(
                s.play_timing.route.running(),
                "interrupted or exceeded the live recorder's bounds"
            );
        }
        ends[leg] = (samples.len(), s.play_timing.route.tick_counts().0);
    }
    // The elapsed time of the final submission is counted at its full
    // length. A live start-to-start interval for that frame does not exist.
    assert_eq!(s.session_mode(), SessionMode::LocalAuthority);
    let server_ticks = s.hosted_server.as_ref().unwrap().server_tick_for_test() - first_tick;
    assert_eq!(server_ticks, ends[2].1 as u64, "count the actual authority ticks");
    assert!(draws > 0 && culled > 0, "missing world render or frustum culling");
    let mut report = s.play_timing.route.rehearsal_report(&samples, ends);
    report["actions"] = drive.evidence(deadlines == FULL);
    report["autosave_counter_wraps"] = json!(autosaves.iter().filter(|save| save["attempted"] == true).count());
    report["autosave_attempts"] = json!(autosaves);
    report["draw_calls"] = json!(draws);
    report["culled"] = json!(culled);
    report
}

#[test]
#[ignore = "opt in with AXENSTAX_REHEARSAL=smoke or full and a native Vulkan adapter"]
fn game_harness_millrace_performance_rehearsal() {
    let Some(mode) = std::env::var_os("AXENSTAX_REHEARSAL") else {
        return;
    };
    let (deadlines, default_runs) = match mode.to_str() {
        Some("smoke") => (SMOKE, 1),
        Some("full") => {
            assert!(!cfg!(debug_assertions), "run full measurements with --release");
            (FULL, 3)
        }
        _ => panic!("AXENSTAX_REHEARSAL must be smoke or full"),
    };
    let runs = std::env::var("AXENSTAX_REHEARSAL_RUNS").map_or(default_runs, |v| v.parse::<u32>().expect("run count"));
    assert!((1..=3).contains(&runs), "choose one to three repetitions");
    let rev = std::env::var("AXENSTAX_REHEARSAL_REV").ok();
    if let Some(id) = &rev {
        assert!(
            (7..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "supply a build revision"
        );
    }
    for n in 1..=runs {
        let _worlds = save::WorldsRootGuard::new(&format!("itinerary-{}-{n}", std::process::id()));
        let start = Instant::now();
        let mut hg = boot();
        let init = start.elapsed();
        let warm_load = load(&mut hg, "practice");
        let warm = run(&mut hg.state, WARM);
        assert!(hg.state.leave_world(SaveChoice::Discard, ExitTo::Lobby));
        let fresh_load = load(&mut hg, "timed");
        let result = run(&mut hg.state, deadlines);
        let s = &hg.state;
        let adapter = &s.renderer.rehearsal_adapter;
        let record = json!({
            "mode":mode.to_str(), "run":n,"runs":runs,"revision":rev,
            "version":env!("CARGO_PKG_VERSION"), "save_format":crate::save_format::SAVE_FORMAT_VERSION,
            "debug_assertions":cfg!(debug_assertions),
            "machine": {
                "os":std::env::consts::OS,"arch":std::env::consts::ARCH,
                "parallelism":std::thread::available_parallelism().ok().map(|n| n.get()),
                "adapter":adapter.name,"backend":format!("{:?}",adapter.backend),
                "adapter_class":format!("{:?}",adapter.device_type),"driver":adapter.driver,
            }, "settings": {
                "base_preset":"Medium", "preset_label":s.graphics.preset().label(),
                "render_distance":s.effective_render_distance(),"contact_shading":s.registry.contact_shading(),
                "fov":s.graphics.fov_y,"audio_muted":s.graphics.audio_muted,
                "mobs_enabled":s.world.mobs_enabled,"difficulty":s.difficulty,
                "offscreen_uncapped":true, "auto_quality":s.graphics.auto_quality,
                "players":s.players.len(),"solo_hosted":true, "seed":SEED, "generator":s.world.generator.version(),
            },
            "init_s":init.as_secs_f64(),"practice_load":warm_load,
            "practice_frames":warm["total"]["frames"]["n"],"measured_load":fresh_load,"measured":result
        });
        eprintln!("AXENSTAX_REHEARSAL {record}");
    }
}
