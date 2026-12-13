//! Optional, isolated review of the model from standing height at Low quality.
//! Set AXENSTAX_LIBRARY_SHOTS to a private output directory.

use crate::graphics_settings::GraphicsPreset;
use crate::places::state::Cell;
use crate::test_game_harness::HeadlessGame;
use crate::works::aqueduct::routes::{feet, stand};
use crate::works::def::LIBRARY;
use crate::{block, save};
use glam::Vec3;
use std::path::Path;

// The forest on seed 5, with a level clearing open to the south.
const STONE: Cell = (200, 67, -200);

fn snap(hg: &mut HeadlessGame, out: &Path, label: &str, from: Cell, target: Cell) {
    let at = |(x, y, z): Cell| feet((STONE.0 + x, STONE.1 + y, STONE.2 + z));
    let pos = at(from);
    assert!(crate::spawn_safety::can_stand_exactly(&hg.state.world, &hg.state.registry, pos), "{label}");
    let p = &mut hg.state.players[0];
    p.player.pos = pos;
    p.player.velocity = Vec3::ZERO;
    p.player.reset_fall();
    p.camera.position = p.player.eye_pos();
    let dir = (at(target) + Vec3::Y * 0.5 - p.camera.position).normalize();
    p.camera.yaw = (-dir.x).atan2(-dir.z);
    p.camera.pitch = dir.y.asin();
    hg.tickless_frames(3);
    let path = out.join(format!("{label}.png"));
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
    }
    assert!(path.metadata().is_ok_and(|m| m.len() > 1024), "missing {label}");
    eprintln!("Library view {}", path.display());
}

#[test]
#[ignore = "art review, needs a GPU holding the atlas and AXENSTAX_LIBRARY_SHOTS"]
fn game_harness_library_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_LIBRARY_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _root = save::WorldsRootGuard::new("library-shots");
    let name = "library-review";
    let mut meta = save::WorldMeta::new(name);
    meta.seed = 5;
    meta.worldgen_version = 4;
    meta.pace = 2;
    save::save_world_meta(name, &meta).unwrap();
    let mut hg = HeadlessGame::boot_into_world_sized(name, 1024, 768, crate::local_routing::LocalRouting::Standalone);
    let s = &mut hg.state;
    s.graphics.auto_quality = false;
    s.graphics.apply_preset(GraphicsPreset::Low);
    s.graphics.fov_y = 70.0;
    s.sync_graphics_to_engine();
    s.write_weather(crate::weather::Weather::CLEAR);
    s.write_clock(12000, 0);
    for cx in 11..=13 {
        for cz in -14..=-11 {
            if !s.loaded_columns.contains(&(cx, cz)) {
                s.load_one_column(cx, cz);
            }
        }
    }
    s.ecs.clear();
    let (x, y, z) = STONE;
    let cells = || (x - 15..=x + 15).flat_map(move |wx| (z - 12..=z + 30).map(move |wz| (wx, wz)));
    let before: std::collections::HashMap<_, _> =
        cells().flat_map(|(wx, wz)| (y - 5..y + 45).map(move |wy| (wx, wy, wz))).map(|c| (c, s.world.get_block(c.0, c.1, c.2))).collect();
    for (wx, wz) in cells() {
        for wy in y - 5..y + 45 {
            let id = match wy - y {
                -1 => block::GRASS,
                ..=-2 => block::DIRT,
                _ => block::AIR,
            };
            if s.world.get_block(wx, wy, wz) != id {
                s.world.set_block(wx, wy, wz, id);
            }
        }
    }
    crate::works::site::check_ground(&s.world, &s.registry, crate::works::def::work(LIBRARY).unwrap(), STONE).unwrap();
    stand(&mut s.world, LIBRARY, STONE, 3, true);
    let changes: Vec<_> = before
        .into_iter()
        .filter_map(|(c, old)| {
            let new = s.world.get_block(c.0, c.1, c.2);
            (new != old).then_some((c, old, new))
        })
        .collect();
    crate::lighting::relight_stamped(&mut s.world, &s.registry, &changes);
    for cx in 11..=13 {
        for cz in -14..=-11 {
            for cy in 3..=7 {
                s.mark_chunk_dirty((cx, cy, cz));
            }
        }
    }
    s.process_dirty_meshes(usize::MAX);
    snap(&mut hg, out, "01-from-the-fields", (-6, 0, 27), (0, 8, 0));
    snap(&mut hg, out, "02-the-door", (0, 0, 11), (0, 3, 0));
    snap(&mut hg, out, "03-from-the-corner", (14, 0, 14), (0, 8, 0));
    snap(&mut hg, out, "04-inside-the-door", (0, 0, 4), (0, 2, -4));
    snap(&mut hg, out, "05-at-the-lectern", (1, 0, -1), (0, 1, -3));
    snap(&mut hg, out, "06-the-west-cases", (3, 0, 2), (-5, 2, -4));
    snap(&mut hg, out, "07-up-into-the-lantern", (3, 0, 2), (0, 12, 0));
    hg.state.write_clock(19000, 0);
    snap(&mut hg, out, "08-at-dusk", (-6, 0, 22), (0, 8, 0));
    snap(&mut hg, out, "09-inside-at-night", (0, 0, 4), (0, 2, -4));
}
