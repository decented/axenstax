//! Run the ignored test with AXENSTAX_LIGHTHOUSE_SHOTS set to a private output
//! directory. Keep the ordinary Lantern lit even in the comparison frame.

use super::*;
use crate::save;
use crate::test_game_harness::HeadlessGame;
use std::path::Path;

fn take(hg: &mut HeadlessGame, out: &Path, name: &str, lit: bool) -> image::RgbaImage {
    hg.tickless_frames(3);
    let renderer = &mut hg.state.renderer;
    assert_eq!(!renderer.player_gpu[0].lighthouse_vertices.is_empty(), lit, "{name}");
    let path = out.join(format!("{name}.png"));
    for _ in 0..2 {
        renderer.render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
    }
    eprintln!("Lighthouse view {}", path.display());
    image::open(path).unwrap().to_rgba8()
}

#[test]
#[ignore = "art review, needs a GPU holding the atlas and AXENSTAX_LIGHTHOUSE_SHOTS"]
fn game_harness_lighthouse_shots() {
    let Some(dir) = std::env::var_os("AXENSTAX_LIGHTHOUSE_SHOTS").filter(|s| !s.is_empty()) else {
        return;
    };
    let out = Path::new(&dir);
    std::fs::create_dir_all(out).unwrap();
    let _root = save::WorldsRootGuard::new("lighthouse-shots");
    let name = "lantern";
    let mut meta = save::WorldMeta::new(name);
    meta.seed = 120;
    meta.worldgen_version = 4;
    meta.pace = 2;
    save::save_world_meta(name, &meta).unwrap();
    let mut hg = HeadlessGame::boot_into_world_sized(name, 1024, 768, crate::local_routing::LocalRouting::Standalone);
    let s = &mut hg.state;
    s.graphics.auto_quality = false;
    s.graphics.fog = true;
    s.graphics.particles = crate::graphics_settings::ParticleLevel::Off;
    s.graphics.render_distance = 6;
    s.sync_effective_quality();
    s.world.places = Default::default();
    s.ecs.clear();
    let (cx, cz) = crate::chunk_stream::column_of(s.players[0].player.pos);
    let key = PlaceKey::new(cx, cz);
    let (x, z) = (cx * 16 + 8, cz * 16 + 8);
    let y = (s.players[0].player.pos.y.ceil() as i32 + 3).clamp(80, 160);
    // A raised causeway through the real terrain. Make the road clear enough
    // to see the top of the tower and leave the rest of the landscape alone.
    let mut changed = Vec::new();
    for col in cz..=cz + 5 {
        if !s.loaded_columns.contains(&(cx, col)) {
            s.load_one_column(cx, col);
        }
    }
    for dz in -7..=75 {
        let side: i32 = if dz <= 7 { 7 } else { 2 };
        for dx in -side..=side {
            for h in -1..=40 {
                let cell = (x + dx, y + h, z + dz);
                let previous = s.world.get_block(cell.0, cell.1, cell.2);
                let block = match h {
                    -1 if dz <= 7 => block::COBBLESTONE,
                    -1 if dx.abs() <= 1 || dz % 6 == 0 => block::OAK_PLANKS,
                    _ => block::AIR,
                };
                if block != previous {
                    s.world.set_block(cell.0, cell.1, cell.2, block);
                    changed.push((cell, previous, block));
                }
            }
        }
    }
    raise_at(&mut s.world, (x, y, z), false);
    changed.push(((x, y + 34, z), block::AIR, raise::LAMP_BLOCK));
    crate::lighting::relight_stamped(&mut s.world, &s.registry, &changed);
    for col in cz..=cz + 5 {
        for cy in (y - 1).div_euclid(16)..=(y + 40).div_euclid(16) {
            s.mark_chunk_dirty((cx, cy, col));
        }
    }
    s.process_dirty_meshes(128);
    let p = &mut s.players[0];
    p.player.pos = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 72.5);
    p.player.velocity = Vec3::ZERO;
    p.camera.position = p.player.eye_pos();
    p.camera.yaw = 0.04;
    p.camera.pitch = 0.18;

    s.write_clock(0, 0);
    let lit = take(&mut hg, out, "01-return-in-fog", true);
    hg.state.world.places.places.get_mut(&key).unwrap().life_known = false;
    let quiet = take(&mut hg, out, "02-same-lantern-quiet-place", false);
    let point = Vec3::new(x as f32 + 0.5, y as f32 + 35.0, z as f32 + 4.0);
    let ndc = hg.state.renderer.player_gpu[0].last_view_proj.project_point3(point);
    let px = ((ndc.x + 1.0) * 0.5 * lit.width() as f32) as u32;
    let py = ((1.0 - ndc.y) * 0.5 * lit.height() as f32) as u32;
    let brighter = lit
        .enumerate_pixels()
        .filter(|&(i, j, p)| {
            let base = quiet.get_pixel(i, j);
            i.abs_diff(px) <= 22 && j.abs_diff(py) <= 14 && p[0] > base[0].saturating_add(30) && p[0] > p[2]
        })
        .count();
    assert!(
        brighter >= 12,
        "the night signal should reach the picture through fog ({brighter} brighter pixels)"
    );

    hg.state.world.places.places.get_mut(&key).unwrap().life_known = true;
    hg.state.graphics.render_distance = 10;
    hg.state.sync_effective_quality();
    take(&mut hg, out, "03-return-on-a-clear-night", true);
    hg.state.write_clock(12000, 0);
    take(&mut hg, out, "04-day", false);
}
