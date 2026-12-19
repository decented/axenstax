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

/// Every bundled trial that lays an arena, `(token, def)`: First Light, the
/// Explorer trials and the seeded runs.
fn arena_trials() -> Vec<(&'static str, crate::scenario::ScenarioDef)> {
    let mut out = vec![("onboarding", crate::scenario::named_builtin_def("onboarding").expect("bundled"))];
    for (name, bytes) in crate::scenario::EXPLORER_CHALLENGES {
        out.push((name, crate::scenario::load_scenario_def(bytes).expect("bundled trial parses")));
    }
    for name in ["hash-dash", "satori-rush"] {
        out.push((name, crate::scenario::named_builtin_def(name).expect("a built-in run")));
    }
    out.retain(|(_, d)| d.arena.is_some());
    out
}

fn arena_id(name: &str) -> Option<crate::block::BlockId> {
    crate::commands::builtins::give::resolve_item(name, 1).ok().and_then(|s| s.item.as_block())
}

/// Half-angles of the opening view the checks below count as "in front of
/// the player": a little inside the default camera's, so a subject on the
/// very edge of a wide window does not count.
const VIEW_HALF_YAW: f32 = 45.0;
const VIEW_HALF_PITCH: f32 = 32.0;

/// Whether cell `at` (an offset from the spawn cell) is in the opening view
/// of `seat`, standing on the spawn.
fn in_view(seat: &crate::player_slot::PlayerSlot, at: [i32; 3]) -> bool {
    let target = seat.player.pos.floor() + glam::IVec3::from_array(at).as_vec3() + glam::Vec3::splat(0.5);
    let d = target - seat.player.eye_pos();
    let yaw_to = (-d.x).atan2(-d.z);
    let mut dyaw = (yaw_to - seat.camera.yaw).to_degrees();
    while dyaw > 180.0 {
        dyaw -= 360.0;
    }
    while dyaw < -180.0 {
        dyaw += 360.0;
    }
    let pitch_to = d.y.atan2(d.x.hypot(d.z));
    dyaw.abs() <= VIEW_HALF_YAW && (pitch_to - seat.camera.pitch).to_degrees().abs() <= VIEW_HALF_PITCH
}

/// Art pass M1: every trial opens on its first activity. Each arena has an
/// authored `look`; standing on the spawn and turned by it, the player sees at
/// least half of what the arena laid (the columns of its single blocks and its
/// creatures, not its floors); nothing the arena laid stands in the player's face along that
/// sightline; and a night-locked trial lights its work area with a lamp the
/// player can see before switching anything on.
#[test]
fn every_trial_opens_facing_its_arena() {
    let registry = crate::block::BlockRegistry::new();
    let mut bad = Vec::new();
    for (token, def) in arena_trials() {
        let arena = def.arena.as_ref().unwrap();
        let Some(look) = arena.look else {
            bad.push(format!("{token}: no `look`, so the trial opens facing wherever the world spawn faces"));
            continue;
        };
        let spawn = glam::vec3(0.5, 70.0, 0.5);
        let mut seat = crate::player_slot::PlayerSlot::new(0, spawn, 16.0 / 10.0);
        crate::arena_build::face_look(arena, &mut seat);

        // What the arena laid, by column: a column is seen when any of its
        // cells is (a tree counts once, crown and all).
        let mut columns: std::collections::BTreeMap<(i32, i32), bool> = std::collections::BTreeMap::new();
        for at in arena.blocks.iter().map(|b| b.at).chain(arena.mobs.iter().map(|m| m.at)) {
            *columns.entry((at[0], at[2])).or_default() |= in_view(&seat, at);
        }
        let seen = columns.values().filter(|&&v| v).count();
        if seen * 2 < columns.len() {
            bad.push(format!(
                "{token}: the opening view (look {look:?}) shows {seen} of the {} columns the arena laid blocks or creatures in",
                columns.len()
            ));
        }

        // Solid cells the arena lays, for the sightline.
        let mut solid = std::collections::HashSet::new();
        for f in &arena.fills {
            let Some(id) = arena_id(&f.block) else { continue };
            if !registry.is_solid(id) {
                continue;
            }
            for x in f.from[0].min(f.to[0])..=f.from[0].max(f.to[0]) {
                for y in f.from[1].min(f.to[1])..=f.from[1].max(f.to[1]) {
                    for z in f.from[2].min(f.to[2])..=f.from[2].max(f.to[2]) {
                        solid.insert([x, y, z]);
                    }
                }
            }
        }
        for b in &arena.blocks {
            match arena_id(&b.block) {
                Some(id) if registry.is_solid(id) => {
                    solid.insert(b.at);
                }
                _ => {
                    solid.remove(&b.at);
                }
            }
        }
        let eye = seat.player.eye_pos() - spawn.floor();
        let dir = seat.camera.forward();
        for step in 1..=25 {
            let p = eye + dir * (step as f32 * 0.1);
            let cell = [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32];
            if solid.contains(&cell) {
                bad.push(format!("{token}: an arena block at {cell:?} stands in the player's face along the look"));
                break;
            }
        }

        if def.time_lock.as_deref() == Some("night") {
            let lit: Vec<[i32; 3]> = arena
                .blocks
                .iter()
                .filter(|b| arena_id(&b.block).is_some_and(|id| registry.light_emission(id) > 0))
                .map(|b| b.at)
                .collect();
            if !lit.iter().any(|&at| in_view(&seat, at)) {
                bad.push(format!("{token}: a night trial with no light in its opening view (lights at {lit:?})"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
