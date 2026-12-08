//! The blimp on the GPU (ignored: needs a GPU adapter). `game_harness_blimp_shots` stands the player on a marble
//! pad and photographs one blimp resting on the pad and one aloft, from the side, so its model can be judged by eye.
//! The window size is `BL_SIZE` (`1280x720` by default); the folder `BL_SHOTS_OUT`.
//!
//! Run: BL_SHOTS_OUT=<dir> cargo test --lib -- --ignored --test-threads=1 --nocapture game_harness_blimp_shots
use super::torch_diag::{ground_y, place, set_time, settle};
use super::*;
use crate::block;

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_blimp_shots() {
    isolate_saves();
    let out = std::env::var("BL_SHOTS_OUT").unwrap_or_else(|_| {
        std::env::temp_dir().join(format!("axenstax-bl-shots-{}", std::process::id())).display().to_string()
    });
    std::fs::create_dir_all(&out).unwrap();
    let size = std::env::var("BL_SIZE").unwrap_or_else(|_| "1280x720".to_string());
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .expect("BL_SIZE is <width>x<height>");
    let mut hg = HeadlessGame::boot_into_world_sized("harness-blimp-shots", w, h, crate::local_routing::LocalRouting::Standalone);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    settle(&mut hg);
    let p = hg.state.players[0].player.pos;
    let (tx, tz) = (p.x.floor() as i32, p.z.floor() as i32);
    let gy = ground_y(&hg, tx, tz, p.y.floor() as i32 + 12);
    for dx in -12..=12 {
        for dz in -14..=4 {
            let (x, z) = (tx + dx, tz + dz);
            if hg.state.world.get_block(x, gy, z) != block::MARBLE {
                place(&mut hg, x, gy, z, block::MARBLE);
            }
            for dy in 1..=14 {
                if hg.state.world.get_block(x, gy + dy, z) != block::AIR {
                    place(&mut hg, x, gy + dy, z, block::AIR);
                }
            }
        }
    }
    settle(&mut hg);
    set_time(&mut hg, 6000);
    // One resting on the pad, 8 ahead and 4 to the left; one aloft, 8 ahead and 4 to the right, 6 up.
    let rest = crate::blimp::spawn(&mut hg.state.ecs, glam::Vec3::new(tx as f32 - 3.5, (gy + 1) as f32, tz as f32 - 7.5), crate::blimp::GAS_FULL);
    let aloft = crate::blimp::spawn(&mut hg.state.ecs, glam::Vec3::new(tx as f32 + 4.5, (gy + 7) as f32, tz as f32 - 7.5), crate::blimp::GAS_FULL);
    let stand = |hg: &mut HeadlessGame, pitch: f32| {
        let p = &mut hg.state.players[0];
        p.player.pos = glam::Vec3::new(tx as f32 + 0.5, (gy + 1) as f32, tz as f32 + 0.5);
        p.player.velocity = glam::Vec3::ZERO;
        p.player.flying = false;
        p.camera.yaw = 0.0;
        p.camera.pitch = pitch;
        p.camera.position = p.player.eye_pos();
    };
    let snap = |hg: &mut HeadlessGame, name: &str| {
        let path = format!("{out}/{size}-{name}.png");
        for _ in 0..2 {
            hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
        }
        eprintln!("BLSHOT {path}");
    };
    stand(&mut hg, 0.15);
    hg.frames(4);
    assert!(hg.state.ecs.contains(rest) && hg.state.ecs.contains(aloft), "both blimps stand");
    snap(&mut hg, "blimp-rest-and-aloft");
    stand(&mut hg, 0.45);
    hg.frames(2);
    snap(&mut hg, "blimp-aloft-up");
}
