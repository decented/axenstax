//! Walk the route before saving. Take matched, stationary views outside the
//! walk only. The second set uses a new game loading the save from the menu.

use super::super::paths::{WAYS, Way, check_ground, towards};
use super::*;
use crate::graphics_settings::GraphicsPreset;
use crate::world_exit::{ExitTo, SaveChoice};
use winit::keyboard::KeyCode;

fn walk(hg: &mut HeadlessGame, way: Way) {
    let s = &mut hg.state;
    // Undo only the inspection viewpoint and weather. No further staging
    // until after the real exit and reload.
    s.write_weather(crate::weather::Weather::CLEAR);
    s.write_clock(12_000, 1);
    s.players[0].player = crate::physics::Player::new(feet(START));
    s.players[0].camera.position = s.players[0].player.eye_pos();
    s.players[0].camera.pitch = -0.1;
    s.input.release_all_inputs();
    s.input
        .set_bindings(std::sync::Arc::new(crate::keybindings::Bindings::defaults()));
    s.input.cursor_captured = true;
    let work = s.world.total_work;
    let begin = s.tick_counter;
    assert!(s.hosted_server.is_none() && !s.is_creative);
    for dest in way.journey() {
        let mut steps = 0;
        while let Some((yaw, forward, jump)) = towards(&hg.state.players[0].player, dest) {
            steps += 1;
            let s = &mut hg.state;
            assert!(steps < 160, "stuck at {:?} towards {dest:?}", s.players[0].player.pos);
            assert!(!s.players[0].combat.dead);
            s.players[0].camera.yaw = yaw;
            for (key, down) in [(KeyCode::KeyW, forward), (KeyCode::Space, jump)] {
                if s.input.is_held(key) != down {
                    if down {
                        s.input.key_pressed(key);
                    } else {
                        s.input.key_released(key);
                    }
                }
            }
            // This accelerated walk condenses seconds between turns into
            // milliseconds on the input clock. Discard false double-taps.
            s.input.sprinting = false;
            hg.ticks(1);
        }
    }
    let s = &mut hg.state;
    s.input.release_all_inputs();
    assert_eq!(s.world.total_work, work);
    check_ground(&s.world, &s.registry, way);
    eprintln!("{way:?} walk took {} simulation ticks", s.tick_counter - begin);
}

/// The stock grass top has a green cast and the dirt top a red one.
/// Sample the top face itself, away from the crosshair and grass edges.
/// A real eye is still needed to judge the whole line along the walk.
fn grass_cast(hg: &HeadlessGame, image: &image::RgbImage, floor: Cell) -> i32 {
    let matrix = hg.state.renderer.player_gpu[0].last_view_proj;
    let clip = matrix * (feet(floor) + Vec3::Y).extend(1.0);
    assert!(clip.w > 0.0);
    let x = ((1.0 + clip.x / clip.w) * 0.5 * image.width() as f32) as u32;
    let y = ((1.0 - clip.y / clip.w) * 0.5 * image.height() as f32) as u32;
    assert!((12..image.width() - 12).contains(&x) && (12..image.height() - 12).contains(&y));
    let mut total = 0;
    for u in x - 12..x + 12 {
        for v in y - 12..y + 12 {
            let pixel = image.get_pixel(u, v);
            total += i32::from(pixel[1]) - i32::from(pixel[0]);
        }
    }
    total / (24 * 24)
}

fn inspect(hg: &mut HeadlessGame, out: &Path, route: Way, reopened: bool) {
    let s = &mut hg.state;
    s.graphics.apply_preset(GraphicsPreset::Medium);
    s.graphics.reduce_motion = true;
    s.graphics.auto_quality = false;
    s.graphics.audio_muted = true;
    s.graphics.brightness = 1.0;
    s.graphics.fov_y = 70.0;
    s.sync_graphics_to_engine();
    s.write_clock(12_000, 0);
    let stage = if reopened { "return" } else { "before" };
    for way in WAYS {
        for (sky, wet) in [("day", false), ("rain", true)] {
            let name = format!("{}-{stage}-{}-{sky}", route.name(), way.name());
            let image = in_weather(hg, out, &name, way.view(), wet);
            let cast = grass_cast(hg, &image, way.view().1);
            if reopened && way == route {
                assert!(cast < -5, "expected a dirt top in {name}, got G - R = {cast}");
            } else {
                assert!(cast > 5, "expected grass in {name}, got G - R = {cast}");
            }
        }
    }
}

#[test]
#[ignore = "GPU comparison, stock textures and a fresh AXENSTAX_PATH_SHOTS directory"]
fn game_harness_millrace_path_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_PATH_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir(out).expect("use a fresh output directory");
    let _worlds = save::WorldsRootGuard::new("millrace-path-shots");
    for way in WAYS {
        let (mut meta, pref) = new_world();
        meta.difficulty = "peaceful".into();
        meta.mobs_enabled = false;
        meta.time_lock = "day".into();
        save::save_world_meta(way.name(), &meta).unwrap();
        let mut hg = from_menu(way.name(), pref);
        inspect(&mut hg, out, way, false);
        walk(&mut hg, way);
        assert!(hg.state.leave_world(SaveChoice::Save, ExitTo::Lobby));
        drop(hg);
        let mut back = from_menu(way.name(), SpawnPref::Default);
        check_ground(&back.state.world, &back.state.registry, way);
        inspect(&mut back, out, way, true);
    }
}
