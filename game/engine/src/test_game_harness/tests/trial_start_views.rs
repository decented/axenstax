//! Trials P2-1 and P2-6: the first view a player gets when a trial launches,
//! shot through the real launch (the gallery's Play: a lobby `PlayScenario`),
//! for every dressed arena, every race, and the seeded timed runs. Each dressed
//! arena's spawn is checked against the renderer-free proof
//! (`test_integration::dressed_arenas`), so what that test proves is what a
//! player gets.
//!
//! Run: TRIAL_SHOTS_OUT=<dir> cargo test --lib -- --ignored --test-threads=1 --nocapture game_harness_trial_start_views
//! Optional: TRIAL_SHOTS=fish,sprint (default: every dressed trial, the races,
//! scavenger, hash-dash and satori-rush); TRIAL_SHOTS_BEFORE=1
//! shoots each arena as the flat version it was (`before/<token>.png`);
//! TRIAL_SHOTS_SPIN=1 adds three more quarter turns (`<token>-turnN.png`).
use super::torch_diag::settle;
use super::*;
use crate::graphics_settings::{GraphicsPreset, GraphicsSettings};


/// Frames until the streamer stops adding meshes.
pub(super) fn stream_in(hg: &mut HeadlessGame) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
    let (mut last, mut still) = (usize::MAX, 0);
    while still < 4 {
        hg.frames(20);
        let n = hg.state.renderer.chunk_meshes.len();
        if n == last && hg.state.dirty_mesh_chunks.is_empty() {
            still += 1;
        } else {
            still = 0;
        }
        last = n;
        assert!(std::time::Instant::now() < deadline, "streaming never settled");
    }
}

/// Launch `def` as the gallery's Play does and wait for the trial (its arena,
/// or its race) to be in place.
pub(super) fn launch(hg: &mut HeadlessGame, def: crate::scenario::ScenarioDef) {
    let has_arena = def.arena.is_some();
    let race = def.trial_race.is_some();
    hg.state.arena_spawn = None;
    hg.state.active_trial = None;
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::PlayScenario { def: Box::new(def) }, web_time::Instant::now()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
    loop {
        hg.state.update_and_render();
        if matches!(hg.state.mode, GameMode::Playing) && hg.state.pending_menu_action.is_none() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never reached Playing");
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        hg.frames(5);
        let ready = if has_arena {
            hg.state.arena_spawn.is_some()
        } else if race {
            hg.state.active_trial.is_some()
        } else {
            hg.state.scenario.is_some()
        };
        if ready {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the trial never started");
    }
}

fn defs(before: bool) -> Vec<(String, crate::scenario::ScenarioDef)> {
    let want: Option<Vec<String>> =
        std::env::var("TRIAL_SHOTS").ok().map(|v| v.split(',').map(|t| t.trim().to_string()).collect());
    let mut out: Vec<(String, crate::scenario::ScenarioDef)> = crate::test_integration::dressed_arenas::dressed_trials()
        .into_iter()
        .map(|(t, d)| (t.to_string(), d))
        .collect();
    if !before {
        for d in crate::trials::CATALOG {
            out.push((d.id.to_string(), crate::trials::race_scenario_def(d)));
        }
        for t in ["scavenger", "hash-dash", "satori-rush"] {
            if !out.iter().any(|(have, _)| have == t) {
                out.push((t.to_string(), crate::scenario::named_builtin_def(t).unwrap()));
            }
        }
    }
    if let Some(w) = want {
        out.retain(|(t, _)| w.contains(t));
    }
    if before {
        for (_, d) in &mut out {
            d.world_type = Some("flat".to_string());
            d.arena_seed = None;
            if let Some(a) = &mut d.arena {
                a.pad = None;
                a.look = None;
            }
        }
    }
    out
}

#[test]
#[ignore = "needs a GPU adapter holding the atlas; writes pictures — run: cargo test -- --ignored game_harness_trial_start_views"]
fn game_harness_trial_start_views() {
    isolate_saves();
    let before = std::env::var("TRIAL_SHOTS_BEFORE").is_ok_and(|v| v == "1");
    let out = std::env::var("TRIAL_SHOTS_OUT")
        .unwrap_or_else(|_| std::env::temp_dir().join("axenstax-trial-shots").display().to_string());
    let dir = if before { format!("{out}/before") } else { out };
    std::fs::create_dir_all(&dir).unwrap();
    let mut hg = HeadlessGame::boot_into_world("harness-trial-views-home");
    let mut g = GraphicsSettings::from_preset(GraphicsPreset::High);
    g.controls_card_seen = true;
    g.show_debug_hud = false;
    hg.state.graphics = g;
    hg.state.sync_graphics_to_engine();
    let mut bad = Vec::new();
    for (token, def) in defs(before) {
        assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Abandon, crate::world_exit::ExitTo::Lobby));
        let dressed = !before && def.arena.as_ref().is_some_and(|a| a.pad.is_some());
        let seed = def.arena_seed;
        launch(&mut hg, def);
        if dressed {
            // The real launch's arena origin is the one the proof built on.
            let sp = hg.state.arena_spawn.expect("arena laid");
            let got = (sp.x.floor() as i32, sp.y.floor() as i32, sp.z.floor() as i32);
            let (_, _, want) = crate::test_integration::dressed_arenas::launch_world(seed.unwrap(), 2);
            if got != want {
                bad.push(format!("{token}: the launch built at {got:?}, the proof at {want:?}"));
            }
        }
        stream_in(&mut hg);
        settle(&mut hg);
        hg.state.renderer.upload_viewmodel_vertices(0, &[]);
        hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
        let path = format!("{dir}/{token}.png");
        for _ in 0..2 {
            hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
        }
        let p = &hg.state.players[0];
        eprintln!(
            "TRIALSHOT {path} pos={:?} yaw={:.2} pitch={:.2} seed={seed:?}",
            p.player.pos, p.camera.yaw, p.camera.pitch
        );
        if std::env::var("TRIAL_SHOTS_SPIN").is_ok_and(|v| v == "1") {
            // Four turns, to choose a start facing from.
            let yaw = hg.state.players[0].camera.yaw;
            for q in 1..4 {
                hg.state.players[0].camera.yaw = yaw + q as f32 * std::f32::consts::FRAC_PI_2;
                hg.frames(2);
                let path = format!("{dir}/{token}-turn{q}.png");
                for _ in 0..2 {
                    hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
