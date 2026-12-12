//! Terrain v3 and v4 at the world spawn, on the GPU (ignored: needs a GPU
//! adapter holding the atlas). For each seed a new world of each generator is
//! entered through the real flow, then shot at noon from above the start, looking
//! out four ways, so the owner can compare v4's trees and structures (design §9 and
//! §10, Spec 02 §5.3.10) with v3's.
//!
//! Run: TERRAIN_SHOTS_OUT=<dir> cargo test --lib -- --ignored --nocapture game_harness_terrain_v4_shots
use super::torch_diag::{pose_eye, set_time, settle};
use super::*;
use crate::biome::{BiomeGenerator, Generator};

const SEEDS: [u32; 3] = [1, 42, 1337];

fn boot(name: &str, seed: u32, generator: Generator) -> HeadlessGame {
    let _ = crate::save::delete_world(name);
    let state = pollster::block_on(crate::GameState::new_headless_routed(
        1280,
        720,
        crate::local_routing::LocalRouting::Standalone,
    ));
    let mut hg = HeadlessGame { state };
    hg.state.biome_gen = BiomeGenerator::new(seed, generator);
    hg.state.world.generator = generator;
    hg.state.world.satoshi.enabled = false;
    hg.enter_world(name);
    hg
}

#[test]
#[ignore = "screenshots; needs a GPU adapter holding the atlas"]
fn game_harness_terrain_v4_shots() {
    isolate_saves();
    let Ok(dir) = std::env::var("TERRAIN_SHOTS_OUT") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    for seed in SEEDS {
        for generator in [Generator::V3, Generator::V4] {
            let v = generator.version();
            let mut hg = boot(&format!("harness-terrain-v{v}-{seed}"), seed, generator);
            hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
            settle(&mut hg);
            set_time(&mut hg, 12000);
            settle(&mut hg);
            let p = hg.state.players[0].player.pos;
            let eye = [p.x, p.y + 14.0, p.z];
            for (i, name) in ["north", "east", "south", "west"].iter().enumerate() {
                pose_eye(&mut hg, eye, i as f32 * std::f32::consts::FRAC_PI_2, -0.3);
                hg.frames(3);
                settle(&mut hg);
                let path = format!("{dir}/seed-{seed}-v{v}-{name}.png");
                for _ in 0..2 {
                    hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
                }
                eprintln!("TERRAINSHOT {path} at {p:?}");
            }
        }
    }
}
