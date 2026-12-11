//! Top-down maps of v3 and v4 side by side (ignored; writes PNGs).
//!
//! For each seed, every column of a square round the world spawn is generated
//! with both generators (`World::generate_column`, so trees, villages and
//! hideouts are in) and the top block of each column is drawn in its map colour
//! (the minimap's: `BlockDef::color`, relief-shaded against the column to the
//! north; water darker with depth). v3 is on the left, v4 on the right, the
//! spawn marked with a red cross.
//!
//! ```text
//! V4_MAPS_OUT=<dir> cargo test --release --lib worldgen_v3::v4_maps -- --ignored --nocapture
//! ```

use crate::biome::{BiomeGenerator, Generator};
use crate::block::{self, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::world::World;

const SEEDS: [u32; 3] = [1, 42, 1337];
const CS: i32 = CHUNK_SIZE as i32;

/// The top block and its y of every column of `chunks × chunks` chunks whose
/// north-west chunk is `(cx0, cz0)`, row by row (`[z][x]`).
fn tops(bg: &BiomeGenerator, cx0: i32, cz0: i32, chunks: i32) -> Vec<(block::BlockId, i32, i32)> {
    let n = (chunks * CS) as usize;
    let mut out = vec![(block::AIR, 0, 0); n * n];
    for cz in cz0..cz0 + chunks {
        // One world per chunk row: decoration writes only inside its own
        // column, so each column is complete on its own and memory stays small.
        let mut w = World::new();
        for cx in cx0..cx0 + chunks {
            w.generate_column(cx, cz, bg);
        }
        for x in cx0 * CS..(cx0 + chunks) * CS {
            for z in cz * CS..(cz + 1) * CS {
                let (y, b) = w.highest_block(x, z).unwrap_or((0, block::AIR));
                // Water depth: down to the first non-water cell.
                let mut depth = 0;
                if b == block::WATER {
                    while depth < 40 && w.get_block(x, y - depth - 1, z) == block::WATER {
                        depth += 1;
                    }
                }
                let i = (z - cz0 * CS) as usize * n + (x - cx0 * CS) as usize;
                out[i] = (b, y, depth);
            }
        }
    }
    out
}

fn draw(img: &mut image::RgbImage, ox: u32, scale: u32, n: usize, tops: &[(block::BlockId, i32, i32)], reg: &BlockRegistry) {
    for z in 0..n {
        for x in 0..n {
            let (b, y, depth) = tops[z * n + x];
            let north = if z > 0 { tops[(z - 1) * n + x].1 } else { y };
            let mut shade = crate::minimap::relief_shade(y as i16, north as i16);
            if b == block::WATER {
                shade = 1.0 - (depth as f32 / 40.0) * 0.6;
            }
            let rgb = crate::minimap::cell_colour(reg.get(b).color, shade);
            for dx in 0..scale {
                for dz in 0..scale {
                    img.put_pixel(ox + x as u32 * scale + dx, z as u32 * scale + dz, image::Rgb(rgb));
                }
            }
        }
    }
}

fn mark(img: &mut image::RgbImage, cx: u32, cz: u32) {
    for d in 0..9u32 {
        for (x, z) in [(cx + d, cz + 4), (cx + 4, cz + d)] {
            if x >= 4 && z >= 4 && x - 4 < img.width() && z - 4 < img.height() {
                img.put_pixel(x - 4, z - 4, image::Rgb([230, 20, 20]));
            }
        }
    }
}

/// One side-by-side map: `chunks` chunks square round the spawn, `scale` px a block.
fn side_by_side(seed: u32, chunks: i32, scale: u32, path: &std::path::Path) {
    let spawn = crate::spawn_search::world_spawn_column(&BiomeGenerator::new(seed, Generator::V3));
    side_by_side_at(seed, (spawn.x, spawn.z), chunks, scale, path);
}

/// [`side_by_side`] round any block column `centre` (marked with the cross).
fn side_by_side_at(seed: u32, centre: (i32, i32), chunks: i32, scale: u32, path: &std::path::Path) {
    let reg = BlockRegistry::new();
    let spawn = crate::spawn_search::SpawnColumn { x: centre.0, z: centre.1, kind: crate::spawn_search::SpawnKind::Preferred };
    let (sx, sz) = spawn.chunk();
    let (cx0, cz0) = (sx - chunks / 2, sz - chunks / 2);
    let n = (chunks * CS) as usize;
    let gap = 8u32;
    let side = n as u32 * scale;
    let mut img = image::RgbImage::from_pixel(side * 2 + gap, side, image::Rgb([255, 255, 255]));
    for (k, generator) in [Generator::V3, Generator::V4].into_iter().enumerate() {
        let bg = BiomeGenerator::new(seed, generator);
        let t = tops(&bg, cx0, cz0, chunks);
        let ox = k as u32 * (side + gap);
        draw(&mut img, ox, scale, n, &t, &reg);
        mark(
            &mut img,
            ox + (spawn.x - cx0 * CS) as u32 * scale + scale / 2,
            (spawn.z - cz0 * CS) as u32 * scale + scale / 2,
        );
    }
    img.save(path).unwrap();
    println!("map {} (seed {seed}, centre ({}, {}), {} blocks square)", path.display(), spawn.x, spawn.z, n);
}

#[test]
#[ignore]
fn v4_maps_side_by_side() {
    let Ok(dir) = std::env::var("V4_MAPS_OUT") else { return };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    for seed in SEEDS {
        // 1,024 blocks round the spawn at a pixel a block, then 256 blocks at four.
        side_by_side(seed, 64, 1, &dir.join(format!("seed-{seed}-v3-v4-wide.png")));
        side_by_side(seed, 16, 4, &dir.join(format!("seed-{seed}-v3-v4-close.png")));
        // The nearest v4 village to the origin, 128 blocks at four pixels a block.
        let bg4 = BiomeGenerator::new(seed, Generator::V4);
        let village = (0..24i32).find_map(|r| {
            (-r..=r)
                .flat_map(|a| [(a, -r), (a, r), (-r, a), (r, a)])
                .find_map(|(gx, gz)| crate::village_gen::village_site(seed, gx, gz, &bg4))
        });
        if let Some([x, _, z]) = village {
            side_by_side_at(seed, (x, z), 8, 4, &dir.join(format!("seed-{seed}-v3-v4-village.png")));
        }
    }
}
