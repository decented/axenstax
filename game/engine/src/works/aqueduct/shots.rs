//! Optional, isolated review of the model from standing height at Low quality.
//! Set AXENSTAX_AQUEDUCT_SHOTS to a private output directory.

use super::routes::{feet, model};
use crate::graphics_settings::GraphicsPreset;
use crate::places::state::Cell;
use crate::test_game_harness::HeadlessGame;
use crate::{block, save};
use glam::Vec3;
use std::path::Path;

// The forest on seed 5. Prepare an ordinary level bank and a sightline from
// the fields on its south side. Leave the surrounding terrain in view.
const STONE: Cell = (200, 67, -200);

fn snap(hg: &mut HeadlessGame, out: &Path, label: &str, from: Cell, target: Cell) {
    let at = |(x, y, z): Cell| feet((STONE.0 + x, STONE.1 + y, STONE.2 + z));
    let pos = at(from);
    assert!(
        crate::spawn_safety::can_stand_exactly(&hg.state.world, &hg.state.registry, pos),
        "{label}"
    );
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
        hg.state
            .renderer
            .render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
    }
    assert!(path.metadata().is_ok_and(|m| m.len() > 1024), "missing {label}");
    eprintln!("Aqueduct view {}", path.display());
}

#[test]
#[ignore = "art review, needs a GPU holding the atlas and AXENSTAX_AQUEDUCT_SHOTS"]
fn game_harness_aqueduct_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_AQUEDUCT_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _root = save::WorldsRootGuard::new("aqueduct-shots");
    let name = "aqueduct-review";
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
        for cz in -14..=-12 {
            if !s.loaded_columns.contains(&(cx, cz)) {
                s.load_one_column(cx, cz);
            }
        }
    }
    s.ecs.clear();
    let (x, y, z) = STONE;
    let mut changes = Vec::new();
    for wx in x - 15..=x + 15 {
        for wz in z - 8..=z + 21 {
            for wy in y - 5..=s.world.column_top_y(wx, wz).max(y - 1) {
                let old = s.world.get_block(wx, wy, wz);
                let id = match wy - y {
                    -1 => block::GRASS,
                    ..=-2 => block::DIRT,
                    _ => block::AIR,
                };
                if old != id {
                    s.world.set_block(wx, wy, wz, id);
                    changes.push(((wx, wy, wz), old, id));
                }
            }
        }
    }
    crate::works::site::check_ground(&s.world, &s.registry, crate::works::def::work(4).unwrap(), STONE).unwrap();
    for finished in [false, true] {
        let s = &mut hg.state;
        model(&mut s.world, STONE, finished);
        for wx in x - 10..=x + 10 {
            for wz in z - 3..=z + 3 {
                for wy in y..y + 12 {
                    let id = s.world.get_block(wx, wy, wz);
                    if id != block::AIR {
                        changes.push(((wx, wy, wz), block::AIR, id));
                    }
                }
            }
        }
        crate::lighting::relight_stamped(&mut s.world, &s.registry, &changes);
        changes.clear();
        for cx in 11..=13 {
            for cz in -14..=-12 {
                for cy in 3..=5 {
                    s.mark_chunk_dirty((cx, cy, cz));
                }
            }
        }
        s.process_dirty_meshes(usize::MAX);
        if !finished {
            snap(&mut hg, out, "01-socket-from-the-bank", (-3, 0, 5), (-3, 2, 1));
        }
    }
    snap(&mut hg, out, "02-three-arches", (0, 0, 19), (0, 5, 0));
    snap(&mut hg, out, "03-west-spillway", (-15, 0, 8), (-8, 5, 0));
    snap(&mut hg, out, "04-north-steps", (13, 0, -6), (6, 4, -3));
    snap(&mut hg, out, "05-along-the-channel", (-6, 10, 0), (1, 9, 1));
    snap(&mut hg, out, "06-under-the-arch", (6, 0, -2), (5, 3, 2));
    hg.state.write_clock(19000, 0);
    snap(&mut hg, out, "07-lamp-at-dusk", (6, 9, 2), (0, 9, 2));
}
