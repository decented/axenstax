//! The Trials island (§C.3) through the real game: launched the way the
//! gallery's "Walk the island" launches it, built as its columns load, a
//! doorway walked into (the card opens, stepping out closes it), its trial
//! launched with Play, finished, and "Back to Trials" landing back at that
//! doorway; "Back to menu" from a trial goes to the lobby. With
//! `ISLAND_SHOTS_OUT=<dir>` it also writes the island's screenshots there.
use super::*;
use crate::trials_island_build as build;
use crate::trials_island_layout::{ring, GROUND_Y};

/// Queue a lobby Play of `def` and pump frames until its world is in play.
pub(super) fn play_from_lobby(hg: &mut HeadlessGame, def: crate::scenario::ScenarioDef) {
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::PlayScenario { def: Box::new(def) }, web_time::Instant::now()));
    pump_until_playing(hg);
}

fn pump_until_playing(hg: &mut HeadlessGame) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    loop {
        hg.state.update_and_render();
        if matches!(hg.state.mode, GameMode::Playing) && hg.state.pending_menu_action.is_none() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never reached Playing");
    }
}

/// Pump until the island visit has built every column and placed the player.
pub(super) fn settle_island(hg: &mut HeadlessGame) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        hg.frames(5);
        let done = hg.state.island.as_ref().is_some_and(|v| {
            v.pending.is_empty() && v.arrival == crate::trials_island_flow::Arrival::Done
        });
        if done && hg.state.dirty_mesh_chunks.is_empty() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the island never finished building");
    }
}

/// Every layout cell in the island world matches the layout.
fn mismatches(hg: &HeadlessGame) -> usize {
    let v = hg.state.island.as_ref().expect("on the island");
    let cs = crate::chunk::CHUNK_SIZE as i32;
    v.layout
        .columns(cs)
        .into_iter()
        .flat_map(|(cx, cz)| v.layout.column_cells(cx, cz, cs))
        .filter(|((x, y, z), b)| hg.state.world.get_block(*x, *y, *z) != *b)
        .count()
}

/// Stand player 0 at `pos` looking along `yaw`/`pitch` (flying, so it stays).
fn pose(hg: &mut HeadlessGame, pos: [f32; 3], yaw: f32, pitch: f32) {
    let p = &mut hg.state.players[0];
    p.player.pos = glam::Vec3::from(pos);
    p.player.velocity = glam::Vec3::ZERO;
    p.player.flying = true;
    p.camera.yaw = yaw;
    p.camera.pitch = pitch;
}

fn shot(hg: &mut HeadlessGame, name: &str, ui: impl Fn(&egui::Context)) {
    let Ok(dir) = std::env::var("ISLAND_SHOTS_OUT") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/{name}.png");
    // Twice: egui settles its sizing pass on the first.
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(&path, 0, |ctx, _| ui(ctx));
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_trials_island_doorway_launches_a_trial_and_comes_back_to_it() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-island-home");
    hg.state.graphics.controls_card_seen = true;
    // A fresh player who has kept one Mine postcard.
    hg.state.trial_bests = crate::trials::TrialBests::default();
    hg.state.trial_bests.cards_opened.insert("sprint".to_string());
    let rgba = crate::postcard::fixture_rgba("mine", 0);
    assert!(crate::postcard::save("mine", &rgba, 1_000).is_some());
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));

    // Walk the island (the gallery's button sends this very action).
    play_from_lobby(&mut hg, crate::scenario::trials_island_def());
    assert_eq!(hg.state.world_name, build::island_folder());
    assert!(hg.state.world.has_flat_floor(), "the island is a flat world");
    settle_island(&mut hg);
    assert!(hg.state.scenario.is_none(), "no scenario runs on the island");
    assert_eq!(mismatches(&hg), 0, "the island is built as laid out");
    assert_eq!(hg.state.world.get_block(0, GROUND_Y, 0), crate::block::MARBLE, "the plaza has a floor");
    let p = hg.state.players[0].player.pos;
    assert!(ring(p.x.floor() as i32, p.z.floor() as i32) <= 1, "a visit starts on the plaza: {p:?}");
    let island = hg.state.island.as_ref().unwrap();
    let sprint = island.layout.doorway("sprint").expect("the clock corner has the sprint doorway").clone();
    let mine = island.layout.doorway("mine").expect("the front shelf has Mine").clone();
    assert!(island.layout.doorway("dye").is_none(), "a locked trial has no doorway");
    let near = |s: &&crate::trials_island_layout::SignSpot| {
        let d = |i: usize, j: usize| (s.pos[i] as f32 + 0.5 - mine.return_pos[j]).abs();
        d(0, 0) + d(2, 2)
    };
    let mine_sign = island.layout.signs.iter().min_by(|a, b| near(a).total_cmp(&near(b))).cloned();
    assert!(hg.state.world.exhibits.iter().any(|e| e.image_ref == build::exhibit_ref("mine")), "Mine's postcard hangs");
    assert!(!hg.state.world.exhibits.iter().any(|e| e.image_ref == build::exhibit_ref("craft")));

    // Nothing in the built area can be broken: aiming at it protects it.
    assert!(hg.state.island_protects(Some([mine.open_min[0], GROUND_Y, mine.open_min[1]])));
    let beyond = island.layout.shape.island_r() + 3;
    assert!(!hg.state.island_protects(Some([beyond, GROUND_Y, 0])));

    // Screenshots: the island from above, a doorway, and its open card.
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    pose(&mut hg, [34.0, 122.0, 34.0], std::f32::consts::FRAC_PI_4, -0.78);
    hg.frames(3);
    shot(&mut hg, "island-overview", |_| {});
    let back = [mine.return_pos[0], mine.return_pos[1] + 2.5, mine.return_pos[2] + 7.0];
    pose(&mut hg, back, mine.return_yaw + 0.2, -0.22);
    hg.frames(3);
    shot(&mut hg, "island-doorway", |ctx| {
        if let Some(s) = &mine_sign {
            let vp = crate::screen::ViewportRect { x: 0, y: 0, width: 1280, height: 720 };
            crate::hud_ui::draw_sign_text(ctx, &vp, 0, &s.text, false);
        }
    });
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    hg.state.players[0].player.flying = false;

    // Walk into the Mine doorway: the card opens; step out: it closes.
    pose(&mut hg, mine.return_pos, mine.return_yaw, 0.0);
    hg.ticks(1);
    assert!(!hg.state.island_card_open(), "standing in front opens nothing");
    let inside = [mine.open_min[0] as f32 + 0.5, mine.return_pos[1], mine.open_min[1] as f32 + 0.5];
    let inside = [(inside[0] + mine.open_max[0] as f32 + 0.5) / 2.0, inside[1], (inside[2] + mine.open_max[1] as f32 + 0.5) / 2.0];
    pose(&mut hg, inside, mine.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    assert!(hg.state.island_card_open(), "walking into the doorway opens its card");
    assert!(hg.state.cursor_must_be_free(), "the card's Play can be clicked");
    if std::env::var("ISLAND_SHOTS_OUT").is_ok() {
        let textures = crate::texture_gen::generate_textures();
        let r = &mut hg.state.renderer;
        r.egui.upload_block_textures(&r.device, &r.queue, &textures, 16);
    }
    hg.frames(2);
    assert!(hg.state.island_card_open(), "the card stays open while standing in the doorway");
    {
        let st = &mut hg.state;
        let open = st.island.as_ref().unwrap().card.as_ref().unwrap();
        let (card, tex) = (&open.card, open.postcard.as_ref().map(|t| t.id()));
        if let Ok(dir) = std::env::var("ISLAND_SHOTS_OUT") {
            let path = format!("{dir}/island-hero-card.png");
            for _ in 0..2 {
                st.renderer.render_view_to_png(&path, 0, |ctx, _| {
                    crate::trials_island_ui::draw_card(ctx, card, tex, false);
                });
            }
        }
    }
    pose(&mut hg, mine.return_pos, mine.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    assert!(!hg.state.island_card_open(), "stepping out closes the card");

    // The sprint doorway: walk in, press Play.
    let into = [sprint.open_min[0] as f32 + 0.5, sprint.return_pos[1], sprint.open_min[1] as f32 + 0.5];
    pose(&mut hg, sprint.return_pos, sprint.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    pose(&mut hg, into, sprint.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    assert!(hg.state.island_card_open(), "the sprint card opens");
    hg.state.island_play("sprint");
    assert!(hg.state.island.is_none(), "Play leaves the island");
    pump_until_playing(&mut hg);
    assert_eq!(hg.state.world_name, "exp-the-sprint", "Play launched the sprint arena");
    assert!(hg.state.island_return.is_some(), "the trial knows its way back");
    hg.ticks(2);
    let finish = hg.state.active_trial.as_ref().expect("the race is armed").finish;
    hg.state.players[0].player.pos = glam::Vec3::from(finish);
    hg.ticks(2);
    assert!(hg.state.trial_outcome.is_some(), "the race is finished");

    // Back to Trials: to the island, at the sprint doorway.
    hg.state.back_to_trials();
    pump_until_playing(&mut hg);
    assert_eq!(hg.state.world_name, build::island_folder(), "back on the island");
    settle_island(&mut hg);
    let p = hg.state.players[0].player.pos;
    let want = glam::Vec3::from(sprint.return_pos);
    assert!(p.distance(want) < 0.6, "back at the sprint doorway: {p:?}, want {want:?}");
    assert!(!hg.state.island_card_open(), "arriving by the doorway opens nothing");
    assert_eq!(mismatches(&hg), 0, "the island is rebuilt unchanged");
    hg.ticks(200);
    assert_eq!(mismatches(&hg), 0, "nothing on the island flows or burns");

    // A trial left by "Back to menu" (the pause menu's Save & Quit) goes to the lobby.
    pose(&mut hg, sprint.return_pos, sprint.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    pose(&mut hg, into, sprint.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    hg.state.island_play("sprint");
    pump_until_playing(&mut hg);
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    assert!(hg.state.island_return.is_none(), "Back to menu forgets the island");
    hg.frames(5);
    assert!(matches!(hg.state.mode, GameMode::Menu(_)), "and stays in the lobby");
}

/// Tier 3 S8g-1, independent diff review major 4: Play from a doorway stands the player at the
/// doorway before the save. When that save fails, play stays on the island, and the grapple
/// rope the player had out is let go at that relocation (not carried to the doorway).
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_trials_island_failed_leave_lets_go_of_a_grapple_rope() {
    use std::os::unix::fs::PermissionsExt;
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-island-rope");
    hg.state.graphics.controls_card_seen = true;
    hg.state.trial_bests = crate::trials::TrialBests::default();
    hg.state.trial_bests.cards_opened.insert("sprint".to_string());
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, crate::scenario::trials_island_def());
    settle_island(&mut hg);
    let sprint = hg.state.island.as_ref().unwrap().layout.doorway("sprint").expect("the sprint doorway").clone();
    let into = [sprint.open_min[0] as f32 + 0.5, sprint.return_pos[1], sprint.open_min[1] as f32 + 0.5];
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    pose(&mut hg, sprint.return_pos, sprint.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    pose(&mut hg, into, sprint.return_yaw, 0.0);
    hg.state.players[0].player.flying = false;
    hg.ticks(1);
    assert!(hg.state.island_card_open(), "the sprint card opens");
    // A rope out, hooked to the floor under the feet.
    let feet = hg.state.players[0].player.pos;
    let cell = glam::IVec3::new(feet.x.floor() as i32, (feet.y - 0.5).floor() as i32, feet.z.floor() as i32);
    assert!(hg.state.registry.is_solid(hg.state.world.get_block(cell.x, cell.y, cell.z)), "a floor to hook");
    let mut rope = crate::grapple::Rope { cell, face: 2, length: 0.0, taut: false };
    rope.length = (feet + crate::grapple::HAND - rope.anchor()).length() + 1.0;
    hg.state.players[0].player.rope = Some(rope);
    // The island's save fails: its folder is read-only.
    let dir = crate::save::world_dir(&hg.state.world_name);
    std::fs::create_dir_all(&dir).unwrap();
    let was = std::fs::metadata(&dir).unwrap().permissions();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    hg.state.island_play("sprint");
    std::fs::set_permissions(&dir, was).unwrap();
    assert!(hg.state.island.is_some(), "the failed save keeps play on the island (the case is live)");
    let at = hg.state.players[0].player.pos;
    assert!(at.distance(glam::Vec3::from(sprint.return_pos)) < 0.01, "stood at the doorway: {at}");
    assert_eq!(hg.state.players[0].player.rope, None, "the relocation let go of the rope");
}

/// The island's picture set, every trial open: `landing` (the first view from
/// the plaza, facing north), `aerial` (the whole island from above, and
/// `aerial-se` from the first set's pose), `bloom` (the Bloom district, from in
/// front of the Grey Quarry's doorway) and `bridge` (the way over to it).
/// Run: ISLAND_SHOTS_OUT=<dir> cargo test --lib -- --ignored --test-threads=1 game_harness_trials_island_picture_set
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_trials_island_picture_set() {
    use super::torch_diag::{pose_eye, settle};
    let Ok(dir) = std::env::var("ISLAND_SHOTS_OUT") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-island-pictures");
    use crate::graphics_settings::{GraphicsPreset, GraphicsSettings};
    let mut g = GraphicsSettings::from_preset(GraphicsPreset::High);
    g.controls_card_seen = true;
    g.show_debug_hud = false;
    hg.state.graphics = g;
    hg.state.sync_graphics_to_engine();
    let mut bests = crate::trials::TrialBests::default();
    for (_, r) in crate::trials::TRIAL_ORDER {
        let (crate::trials::TrialRef::Race(t) | crate::trials::TrialRef::Challenge(t)) = r;
        bests.unlocked.insert(t.to_string());
        bests.cards_opened.insert(t.to_string());
    }
    hg.state.trial_bests = bests;
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, crate::scenario::trials_island_def());
    settle_island(&mut hg);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    let aim = |eye: glam::Vec3, at: glam::Vec3| {
        let d = (at - eye).normalize();
        ((-d.x).atan2(-d.z), d.y.clamp(-1.0, 1.0).asin())
    };
    let gq = hg.state.island.as_ref().unwrap().layout.doorway("grey-quarry").expect("the Grey Quarry doorway").clone();
    let gq_at = glam::Vec3::new((gq.open_min[0] + gq.open_max[0]) as f32 / 2.0 + 0.5, (GROUND_Y + 3) as f32, (gq.open_min[1] + gq.open_max[1]) as f32 / 2.0 + 0.5);
    let back = glam::Vec3::from(gq.return_pos) - gq_at;
    let back = glam::Vec3::new(back.x, 0.0, back.z).normalize();
    let bloom_eye = gq_at + back * 14.0 + glam::Vec3::new(0.0, 5.0, 0.0);
    let eye_y = (GROUND_Y + 1) as f32 + 1.62;
    let shape = hg.state.island.as_ref().unwrap().layout.shape;
    let isle = -(shape.isle_near() as f32);
    let v = glam::Vec3::new;
    // `aerial` frames the whole island from high in the south-east (at Ultra's
    // reach, so the far isle is not lost in the fog); `aerial-se` is the pose
    // the first picture set used; `bridge` looks up the Make avenue's far end.
    let mut views = vec![
        ("landing".to_string(), v(0.5, eye_y, 0.5), v(0.5, eye_y - 1.5, -30.0), GraphicsPreset::High),
        ("aerial".to_string(), v(34.0, 190.0, 58.0), v(0.0, GROUND_Y as f32, isle / 4.0), GraphicsPreset::Ultra),
        ("aerial-se".to_string(), v(62.0, 150.0, 62.0), v(0.0, GROUND_Y as f32, -12.0), GraphicsPreset::Ultra),
        ("bloom".to_string(), bloom_eye, gq_at, GraphicsPreset::High),
        ("bridge".to_string(), v(0.5, eye_y + 3.0, isle + 18.0), v(0.5, eye_y, isle - 6.0), GraphicsPreset::High),
        ("shore".to_string(), v(24.0, eye_y + 6.0, shape.island_r() as f32 + 6.0), v(24.0, GROUND_Y as f32, shape.land_r() as f32 - 6.0), GraphicsPreset::High),
        ("compass".to_string(), v(0.5, GROUND_Y as f32 + 9.0, 5.5), v(0.5, GROUND_Y as f32, 0.5), GraphicsPreset::High),
        ("coast-west".to_string(), v(-(shape.island_r() as f32) - 4.0, eye_y + 10.0, -30.0), v(-(shape.land_r() as f32) + 8.0, GROUND_Y as f32, -8.0), GraphicsPreset::High),
    ];
    // Each district's doorway from along its walkway, so its arch, diorama and sign are in view.
    for token in ["craft", "farmhand", "wind-turbine", "kill", "grey-quarry", "sprint"] {
        let Some(dw) = hg.state.island.as_ref().unwrap().layout.doorway(token).cloned() else { continue };
        let at = v((dw.open_min[0] + dw.open_max[0]) as f32 / 2.0 + 0.5, (GROUND_Y + 2) as f32, (dw.open_min[1] + dw.open_max[1]) as f32 / 2.0 + 0.5);
        let f = v(-dw.return_yaw.sin(), 0.0, -dw.return_yaw.cos());
        let side = v(-f.z, 0.0, f.x);
        let eye = glam::Vec3::from(dw.return_pos) - f * 2.0 - side * 5.0 + v(0.0, 2.6, 0.0);
        views.push((format!("door-{token}"), eye, at + side * 2.0, GraphicsPreset::High));
    }
    for (name, eye, at, preset) in views {
        let mut g = GraphicsSettings::from_preset(preset);
        g.controls_card_seen = true;
        g.show_debug_hud = false;
        hg.state.graphics = g;
        hg.state.sync_graphics_to_engine();
        let (yaw, pitch) = aim(eye, at);
        for _ in 0..4 {
            pose_eye(&mut hg, eye.to_array(), yaw, pitch);
            hg.frames(30);
        }
        settle(&mut hg);
        pose_eye(&mut hg, eye.to_array(), yaw, pitch);
        hg.state.renderer.upload_viewmodel_vertices(0, &[]);
        hg.state.renderer.upload_viewmodel_skin_vertices(0, &[]);
        let path = format!("{dir}/{name}.png");
        for _ in 0..2 {
            hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
        }
        eprintln!("ISLANDSHOT {path}");
    }
    let v = hg.state.island.as_ref().unwrap();
    let cs = crate::chunk::CHUNK_SIZE as i32;
    let wrong: Vec<_> = v
        .layout
        .columns(cs)
        .into_iter()
        .flat_map(|(cx, cz)| v.layout.column_cells(cx, cz, cs))
        .filter(|((x, y, z), b)| hg.state.world.get_block(*x, *y, *z) != *b)
        .take(8)
        .map(|((x, y, z), b)| (x, y, z, b, hg.state.world.get_block(x, y, z)))
        .collect();
    assert!(wrong.is_empty(), "the island is built as laid out after the tour: {wrong:?}");
}
