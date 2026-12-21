//! Optional live views for art review. Set AXENSTAX_VALLEY_SHOTS to a private output directory
//! and run the ignored millrace_shots test. The fixture uses an isolated save folder.

use super::*;
use crate::test_game_harness::HeadlessGame;
use std::path::Path;
use std::time::{Duration, Instant};

mod canopy;
mod coast;
mod paths;
mod sky;
mod wheel;

fn boot() -> HeadlessGame {
    let (meta, pref) = new_world();
    let folder = "millrace-review";
    save::save_world_meta(folder, &meta).unwrap();
    from_menu(folder, pref)
}

fn from_menu(folder: &str, pref: SpawnPref) -> HeadlessGame {
    from_menu_at(folder, pref, 1280, 720)
}

fn from_menu_at(folder: &str, pref: SpawnPref, width: u32, height: u32) -> HeadlessGame {
    let mut hg = HeadlessGame {
        state: pollster::block_on(crate::GameState::new_headless(width, height)),
    };
    hg.state.mode = crate::GameMode::Menu(Box::new(crate::menu::MenuState::new()));
    hg.state.graphics.controls_card_seen = true;
    hg.state.test_menu_action = Some(crate::menu::MenuAction::LoadWorld(folder.to_string(), pref));
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(hg.state.mode, crate::GameMode::Playing) {
        hg.frames(1);
        assert!(Instant::now() < deadline, "load did not reach the crossing");
    }
    assert_eq!(hg.state.players[0].spawn_pos, feet(START));
    assert_eq!(hg.state.pending_spawn_pref, SpawnPref::Default);
    assert_eq!(read(&hg.state.world, WHEEL), block::WATER_WHEEL);
    assert_eq!(hg.state.world.pace, 2);
    assert!(!hg.state.world.satoshi.enabled);
    hg
}

fn snap(hg: &mut HeadlessGame, out: &Path, name: &str, view: Option<(Cell, Cell)>) {
    if let Some((from, at)) = view {
        assert!(
            spawn_safety::can_stand_exactly(&hg.state.world, &hg.state.registry, feet(from)),
            "no footing for {name} at {from:?}"
        );
        let p = &mut hg.state.players[0];
        p.player.pos = feet(from);
        p.player.velocity = Vec3::ZERO;
        p.player.reset_fall();
        p.camera.position = p.player.eye_pos();
        let d = (feet(at) + 0.5 * Vec3::Y - p.camera.position).normalize();
        p.camera.yaw = (-d.x).atan2(-d.z);
        p.camera.pitch = d.y.asin();
    }
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        hg.tickless_frames(3);
        if hg.state.dirty_mesh_chunks.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "unsettled meshes at {name}");
    }
    let path = out.join(format!("{name}.png"));
    for _ in 0..2 {
        hg.state
            .renderer
            .render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
    }
    assert!(path.metadata().is_ok_and(|m| m.len() > 1024), "missing view {name}");
    eprintln!("Millrace view {}", path.display());
}

/// Keep the same overcast and rain overlay for the matched pairs.
fn in_weather(hg: &mut HeadlessGame, out: &Path, name: &str, camera: (Cell, Cell), wet: bool) -> image::RgbImage {
    use crate::weather::Weather;
    let s = &mut hg.state;
    let tick = s.tick_counter;
    s.write_weather(if wet {
        Weather::from_ticks_left(tick, 1200, 0)
    } else {
        Weather::CLEAR
    });
    s.present_ambience(2.1);
    snap(hg, out, name, Some(camera));
    let path = out.join(format!("{name}.png"));
    let s = &mut hg.state;
    if wet {
        assert_eq!(s.rain.sky_clarity(), 0.0);
        let view = s.rain.view(0).expect("a wet view");
        let effect = s.rain_effect();
        let vp = crate::screen::ViewportRect {
            x: 0,
            y: 0,
            width: s.renderer.width,
            height: s.renderer.height,
        };
        s.renderer.render_view_to_png(path.to_str().unwrap(), 0, |ctx, _| {
            crate::hud_ui::draw_rain_overlay(ctx, &vp, tick, view, effect);
        });
    } else {
        assert_eq!(s.rain.sky_clarity(), 1.0);
    }
    image::open(path).unwrap().to_rgb8()
}

fn edit(hg: &mut HeadlessGame, at: Cell, id: BlockId) {
    let s = &mut hg.state;
    let (x, y, z) = cell(at);
    let old = s.world.get_block(x, y, z);
    s.world.set_block(x, y, z, id);
    s.world.set_placed(x, y, z, id != block::AIR);
    if id == block::AIR {
        s.water.notify_block_removed(x, y, z, &s.world);
    }
    crate::lighting::update_for_block_change(&mut s.world, (x, y, z), old, id, &s.registry);
    s.rebuild_chunks_for_lighting(x, y, z);
}

fn send(hg: &mut HeadlessGame, from: Cell, stop: Cell) {
    let s = &mut hg.state;
    let id = cart::dispatch_cart(&mut s.ecs, &mut s.world, cell(from), Vec3::NEG_Z).unwrap();
    for _ in 0..400 {
        cart::tick_carts(&mut s.ecs, &mut s.world);
        let cart = s.ecs.get::<&cart::CartData>(id).unwrap();
        if cart.speed == 0.0 {
            assert_eq!(cart.cell, cell(stop));
            return;
        }
    }
    panic!("cart from {from:?} did not reach {stop:?}");
}

#[test]
#[ignore = "art review, needs a GPU adapter holding the atlas and AXENSTAX_VALLEY_SHOTS"]
fn game_harness_millrace_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_VALLEY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _worlds = save::WorldsRootGuard::new("millrace");
    let mut hg = boot();
    hg.ticks(2);
    assert_eq!(hg.state.players[0].player.pos, feet(START));
    assert_eq!(hg.state.players[0].camera.pitch, sightlines::PITCH);
    snap(&mut hg, out, "01-arrival", None);
    hg.state.write_clock(12000, 0);
    snap(&mut hg, out, "02-bothy", Some(((1, 1, 0), STORE)));
    snap(&mut hg, out, "03-west-bank", Some(((-12, 1, 7), (1, 1, 10))));
    snap(&mut hg, out, "03a-grove", Some(((1, 1, 6), (-11, 3, 7))));
    snap(&mut hg, out, "03b-old-steps", Some(((-8, 0, 5), (-9, -2, 8))));
    snap(&mut hg, out, "04-return-view", Some(((1, 1, 11), (0, 1, 2))));
    snap(&mut hg, out, "04a-break", Some(((1, 1, 6), (1, -1, 8))));
    snap(&mut hg, out, "04b-west-door", Some(((-1, 1, 0), (-8, 1, 0))));
    snap(&mut hg, out, "05-spring", Some(((5, 3, 19), STOPPER)));
    edit(&mut hg, STOPPER, block::AIR);
    hg.ticks(144);
    assert_eq!(read(&hg.state.world, LIGHT), block::ELECTRIC_LAMP_LIT);
    assert!(hg.state.world.chest_at(cell(OUTPUT)).unwrap().occupied() > 0);
    snap(&mut hg, out, "06-mill", Some(((8, 2, 14), WHEEL)));
    wheel::compare(&mut hg, out);
    snap(&mut hg, out, "07-output", Some(((12, 0, 16), OUTPUT)));
    // Same standing views before any repair. The way home should read by
    // the existing lights alone, even with the middle of the bridge gone.
    let bay = Some(((11, 2, 12), (13, 2, 8)));
    let bend = Some(((13, 1, 9), (11, 1, 4)));
    snap(&mut hg, out, "07a-quarry-walk", bay);
    snap(&mut hg, out, "07b-bothy-bend", bend);
    hg.state.write_clock(22400, 0);
    snap(&mut hg, out, "07c-quarry-walk-night", bay);
    snap(&mut hg, out, "07d-bothy-bend-night", bend);
    hg.state.write_clock(12000, 0);
    for n in 4..=6 {
        edit(&mut hg, (0, 0, n), block::OAK_PLANKS);
    }
    for n in [7, 8] {
        for x in 0..=2 {
            edit(&mut hg, (x, 0, n), block::OAK_PLANKS);
        }
        edit(&mut hg, (2, 1, n), TRACK);
    }
    edit(&mut hg, (3, 1, 13), TRACK);
    send(&mut hg, HOME, RIM);
    snap(&mut hg, out, "08-upper-line", Some(((6, 2, 12), (10, 3, 15))));
    send(&mut hg, RIM, HOME);
    edit(&mut hg, (3, 1, 13), block::AIR);
    edit(&mut hg, (1, 1, 13), TRACK);
    send(&mut hg, HOME, JETTY);
    snap(&mut hg, out, "09-landing", Some(((-2, 0, 12), JETTY)));
    send(&mut hg, JETTY, HOME);
    edit(&mut hg, (3, 1, 13), TRACK);
    send(&mut hg, HOME, (2, 1, 13));
    snap(&mut hg, out, "10-fork", Some(((1, 1, 10), (2, 1, 13))));
    hg.state.write_clock(22400, 0);
    snap(&mut hg, out, "11-lamps", Some(((0, 1, 0), (1, 1, 12))));
}

mod contact_shading;

/// Look back up the cutting with and without the wheel light. The cable
/// and the walkable steps converge here, particularly in a narrow view.
#[test]
#[ignore = "art review, needs a GPU adapter and AXENSTAX_VALLEY_SHOTS"]
fn game_harness_millrace_quarry_return() {
    use crate::graphics_settings::GraphicsPreset;
    let Some(dir) = std::env::var_os("AXENSTAX_VALLEY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _worlds = save::WorldsRootGuard::new("millrace-quarry-return");
    let (mut meta, pref) = new_world();
    meta.mobs_enabled = false;
    save::save_world_meta("quarry-return", &meta).unwrap();
    let mut hg = from_menu_at("quarry-return", pref, 960, 720);
    hg.state.graphics.apply_preset(GraphicsPreset::Potato);
    hg.state.graphics.auto_quality = false;
    hg.state.graphics.reduce_motion = true;
    hg.state.graphics.audio_muted = true;
    hg.state.graphics.brightness = 1.0;
    hg.state.sync_graphics_to_engine();
    hg.ticks(2);
    for (state, wheel) in [("stopped", block::WATER_WHEEL), ("running", block::WATER_WHEEL_TURNING)] {
        if state == "running" {
            hg.state.write_weather(crate::weather::Weather::CLEAR);
            edit(&mut hg, STOPPER, block::AIR);
            hg.ticks(144);
            assert!(hg.state.world.chest_at(cell(OUTPUT)).unwrap().occupied() > 0);
        }
        assert_eq!(read(&hg.state.world, WHEEL), wheel);
        for (sky, time, wet) in [("day", 12_000, false), ("rain", 22_400, true)] {
            hg.state.write_clock(time, 0);
            for (view, from, at) in [
                ("climb", (11, -1, 17), (11, 0, 14)),
                ("descent", (11, 2, 12), OUTPUT),
                ("bend", (13, 1, 9), (11, 1, 4)),
            ] {
                let name = format!("{state}-{sky}-{view}");
                in_weather(&mut hg, out, &name, (from, at), wet);
            }
        }
    }
}
