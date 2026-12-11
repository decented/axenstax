//! Water on the GPU (ignored: needs a GPU adapter holding the atlas).
//!
//! Builds a walled basin at the spawn: a shallow half (sand two cells under the surface)
//! and a deep half (sand nine cells under), with marble and cobblestone markers on both
//! floors, then shoots it at noon from above, from the side at the shore, and from
//! under the surface looking across and up. Used for the before and after shots of
//! the water look (Spec 03 §4.7b, `water_look.rs`).
//!
//! Run: WATER_SHOTS_OUT=<dir> cargo test --lib -- --ignored --nocapture game_harness_water_shots
use super::torch_diag::{ground_y, pose_eye, set_time, settle};
use super::*;
use crate::block;

/// Writes a block without relighting or remeshing (the stage is lit once at the end by
/// `lighting::relight_stamped`, then remeshed), so a few thousand edits stay fast.
fn put(hg: &mut HeadlessGame, stamp: &mut Vec<crate::lighting::CellChange>, x: i32, y: i32, z: i32, id: block::BlockId) {
    let prev = hg.state.world.get_block(x, y, z);
    if prev == id {
        return;
    }
    hg.state.world.set_block(x, y, z, id);
    hg.state.world.set_placed(x, y, z, true);
    stamp.push(((x, y, z), prev, id));
}

fn snap(hg: &mut HeadlessGame, dir: &str, name: &str) {
    let path = format!("{dir}/{name}.png");
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
    }
    eprintln!("WATERSHOT {path} underwater_eye={}", {
        let e = hg.state.players[0].camera.position;
        hg.state.world.is_water(e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32)
    });
}

#[test]
#[ignore = "screenshots; needs a GPU adapter holding the atlas"]
fn game_harness_water_shots() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-water-shots");
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    hg.state.players[0].player.flying = true;
    settle(&mut hg);
    let p = hg.state.players[0].player.pos;
    let (cx, cz) = (p.x.floor() as i32, p.z.floor() as i32);
    let gy = ground_y(&hg, cx, cz, p.y.floor() as i32 + 12);

    // The basin: 21 x 21 inside, a stone wall round it whose top is level with the
    // water's top cell (gy), cleared 12 high above.
    const R: i32 = 11;
    let mut stamp = Vec::new();
    for dx in -R..=R {
        for dz in -R..=R {
            let (x, z) = (cx + dx, cz + dz);
            for y in gy - 10..=gy + 12 {
                put(&mut hg, &mut stamp, x, y, z, block::AIR);
            }
            put(&mut hg, &mut stamp, x, gy - 10, z, block::STONE);
            if dx.abs() == R || dz.abs() == R {
                for y in gy - 9..=gy {
                    put(&mut hg, &mut stamp, x, y, z, block::STONE);
                }
                continue;
            }
            // Shallow half (north, dz < 0): sand at gy - 2, water gy - 1..=gy.
            // Deep half: sand at gy - 9, water gy - 8..=gy.
            let floor = if dz < 0 { gy - 2 } else { gy - 9 };
            for y in gy - 9..floor {
                put(&mut hg, &mut stamp, x, y, z, block::STONE);
            }
            // Markers on the floor every fourth cell: marble and cobblestone, so the
            // seabed has something to read through the water.
            let marker = (dx.rem_euclid(4) == 0 && dz.rem_euclid(4) == 0)
                .then_some(if (dx / 4 + dz / 4) % 2 == 0 { block::MARBLE } else { block::COBBLESTONE });
            put(&mut hg, &mut stamp, x, floor, z, marker.unwrap_or(block::SAND));
            for y in floor + 1..=gy {
                put(&mut hg, &mut stamp, x, y, z, block::WATER);
            }
        }
    }
    // Clear trees round the basin so the shots look in from outside unblocked.
    for dx in -R - 8..=R + 8 {
        for dz in -R - 8..=R + 8 {
            if dx.abs() <= R && dz.abs() <= R {
                continue;
            }
            for y in gy + 1..=gy + 30 {
                put(&mut hg, &mut stamp, cx + dx, y, cz + dz, block::AIR);
            }
        }
    }
    // Light and mesh the whole stage once.
    crate::lighting::relight_stamped(&mut hg.state.world, &hg.state.registry, &stamp);
    for dx in (-R - 24..=R + 24).step_by(8) {
        for dz in (-R - 24..=R + 24).step_by(8) {
            for y in (gy - 16..=gy + 32).step_by(8) {
                hg.state.rebuild_chunks_for_lighting(cx + dx, y, cz + dz);
            }
        }
    }
    settle(&mut hg);
    set_time(&mut hg, 12000);
    settle(&mut hg);

    let Ok(dir) = std::env::var("WATER_SHOTS_OUT") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let (fx, fz, top) = (cx as f32 + 0.5, cz as f32 + 0.5, gy as f32 + 1.0);

    // From above: high over the south wall, looking north and down over both halves
    // (deep half nearer, shallow half beyond).
    pose_eye(&mut hg, [fx, top + 12.0, fz + R as f32 + 2.0], 0.0, -0.8);
    hg.frames(3);
    snap(&mut hg, &dir, "above");
    // From the side: on the east shore, eye just over the surface, looking west.
    pose_eye(&mut hg, [fx + R as f32 + 2.0, top + 1.2, fz], std::f32::consts::FRAC_PI_2, -0.2);
    hg.frames(3);
    snap(&mut hg, &dir, "side");
    // Under the surface in the deep half, looking north and down across its floor.
    pose_eye(&mut hg, [fx, top - 4.0, fz + 9.0], 0.0, -0.35);
    hg.frames(3);
    snap(&mut hg, &dir, "underwater_across");
    // Under the surface, looking up at it.
    pose_eye(&mut hg, [fx, top - 3.0, fz + 4.0], 0.0, 1.0);
    hg.frames(3);
    snap(&mut hg, &dir, "underwater_up");
}
