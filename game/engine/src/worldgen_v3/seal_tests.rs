//! The sea-floor seal (Spec 02 §5.3.9; `Terrain::touches_water`,
//! `BiomeGenerator::carver_keeps`).
//!
//! The carvers that run after the terrain fill (ravines and mineshafts, from
//! `World::decorate_column_v2`) used to write air into cells that held water or
//! sat next to it, so a ravine whose body ran under a river or the sea, or a
//! shaft corridor under a shallow sea floor, left a dry pocket open to the water
//! above (2026-12-10 playtest: "water physics doesn't work"). Freshly generated
//! water does not flow until a block next to it changes, so the pocket stays dry.
//! v4 keeps the seal; v2 and v3 are frozen with the old carvers, which the v3
//! half of each test shows.

use crate::biome::{Biome, BiomeGenerator, Generator, SEA_LEVEL};
use crate::block;
use crate::chunk::CHUNK_SIZE;
use crate::world::{terrain_block_at, World};
use std::collections::BTreeSet;

const SEED: u32 = 20_261_210;
const CS: i32 = CHUNK_SIZE as i32;

fn chunk_of(x: i32, z: i32) -> (i32, i32) {
    (x.div_euclid(CS), z.div_euclid(CS))
}

/// Generates `chunks` and their eight neighbours with generator `g`, then counts the
/// air cells at or below sea level inside `chunks` that have water on a face.
fn dry_cells_touching_water(g: Generator, chunks: &BTreeSet<(i32, i32)>) -> usize {
    let bg = BiomeGenerator::new(SEED, g);
    let mut w = World::new();
    let ring: BTreeSet<(i32, i32)> =
        chunks.iter().flat_map(|&(cx, cz)| (-1..=1).flat_map(move |dx| (-1..=1).map(move |dz| (cx + dx, cz + dz)))).collect();
    for &(cx, cz) in &ring {
        w.generate_column(cx, cz, &bg);
    }
    let mut n = 0;
    for &(cx, cz) in chunks {
        for x in cx * CS..(cx + 1) * CS {
            for z in cz * CS..(cz + 1) * CS {
                for y in 1..=SEA_LEVEL {
                    if w.get_block(x, y, z) != block::AIR {
                        continue;
                    }
                    let wet = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
                        .iter()
                        .any(|&(dx, dy, dz)| w.get_block(x + dx, y + dy, z + dz) == block::WATER);
                    n += wet as usize;
                }
            }
        }
    }
    n
}

/// Up to four chunks holding a cell that `cells` carves and the v4 fill keeps
/// wet or next to water.
fn wet_chunks(t: &super::Terrain, cells: impl Iterator<Item = (i32, i32, i32)>) -> BTreeSet<(i32, i32)> {
    let mut out = BTreeSet::new();
    for (x, y, z) in cells {
        if out.len() >= 4 {
            break;
        }
        if t.touches_water(x, y, z) {
            out.insert(chunk_of(x, z));
        }
    }
    out
}

/// The first ravine near the origin whose body meets water, as the chunks it does so in.
fn ravine_meeting_water() -> BTreeSet<(i32, i32)> {
    let bg = BiomeGenerator::new(SEED, Generator::V4);
    let t = bg.v3().unwrap();
    for r in 0..12i32 {
        for (gx, gz) in (-r..=r).flat_map(|a| [(a, -r), (a, r), (-r, a), (r, a)]) {
            let Some(l) = crate::ravine_gen::layout_for_ravine_cell(SEED, gx, gz, &bg) else { continue };
            let reach = (l.half_len + l.max_half_width).ceil() as i32 + 1;
            let cells = (l.anchor_x - reach..=l.anchor_x + reach)
                .flat_map(|x| (l.anchor_z - reach..=l.anchor_z + reach).map(move |z| (x, z)))
                .flat_map(|(x, z)| (l.floor_y..=(SEA_LEVEL + 1).min(l.top_y)).map(move |y| (x, y, z)))
                .filter(|&(x, y, z)| {
                    crate::ravine_gen::is_inside(&l, x, y, z) && y <= bg.terrain_height(x, z).min(l.top_y)
                });
            let chunks = wet_chunks(t, cells);
            if !chunks.is_empty() {
                return chunks;
            }
        }
    }
    panic!("no ravine meets water within 12 grid rings of the origin for seed {SEED}");
}

/// The first mineshaft near the origin whose corridors meet water in the v3 fill
/// (v3's flooded caves hold water down to y 11, so a v3 shaft meets it often; the v4
/// fill holds water only in the sea, which a shaft at y 16 to 41 rarely reaches).
fn mineshaft_meeting_water() -> BTreeSet<(i32, i32)> {
    let bg = BiomeGenerator::new(SEED, Generator::V3);
    let wet = |x: i32, y: i32, z: i32| terrain_block_at(&bg, x, y, z) == block::WATER;
    for r in 0..16i32 {
        for (gx, gz) in (-r..=r).flat_map(|a| [(a, -r), (a, r), (-r, a), (r, a)]) {
            let Some(l) = crate::mineshaft_gen::layout_for_mineshaft_cell(SEED, gx, gz, &bg) else { continue };
            let mut chunks = BTreeSet::new();
            for (x, y, z) in crate::mineshaft_gen::tunnel_cells(&l) {
                if chunks.len() >= 4 {
                    break;
                }
                let touches = wet(x, y, z)
                    || [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
                        .iter()
                        .any(|&(dx, dy, dz)| wet(x + dx, y + dy, z + dz));
                if touches {
                    chunks.insert(chunk_of(x, z));
                }
            }
            if !chunks.is_empty() {
                return chunks;
            }
        }
    }
    panic!("no mineshaft meets water within 16 grid rings of the origin for seed {SEED}");
}

#[test]
fn ravines_leave_no_dry_pocket_under_water_in_v4() {
    let chunks = ravine_meeting_water();
    let v3 = dry_cells_touching_water(Generator::V3, &chunks);
    let v4 = dry_cells_touching_water(Generator::V4, &chunks);
    // The cause, kept in frozen v3: the ravine carves air beside the water.
    assert!(v3 > 0, "v3 (frozen) shows the old breach in {chunks:?}");
    assert_eq!(v4, 0, "v4: {v4} dry cells below sea level touch water in {chunks:?} (v3 had {v3})");
}

#[test]
fn mineshafts_leave_no_dry_pocket_under_water_in_v4() {
    let chunks = mineshaft_meeting_water();
    let v3 = dry_cells_touching_water(Generator::V3, &chunks);
    let v4 = dry_cells_touching_water(Generator::V4, &chunks);
    assert!(v3 > 0, "v3 (frozen) shows the old breach in {chunks:?}");
    assert_eq!(v4, 0, "v4: {v4} dry cells below sea level touch water in {chunks:?} (v3 had {v3})");
}

/// Ocean, deep-ocean and river floors near the origin: no air cell below sea level
/// touches water anywhere in them.
#[test]
fn sea_and_river_floors_hold_no_dry_cell_in_v4() {
    let bg = BiomeGenerator::new(SEED, Generator::V4);
    let mut found: [Option<(i32, i32)>; 3] = [None; 3];
    'search: for r in 0..80i32 {
        for (cx, cz) in (-r..=r).flat_map(|a| [(a, -r), (a, r), (-r, a), (r, a)]) {
            let k = match bg.biome_at(cx * CS + 8, cz * CS + 8) {
                Biome::Ocean => 0,
                Biome::DeepOcean => 1,
                Biome::River => 2,
                _ => continue,
            };
            found[k].get_or_insert((cx, cz));
            if found.iter().all(Option::is_some) {
                break 'search;
            }
        }
    }
    let chunks: BTreeSet<(i32, i32)> = found.iter().flatten().copied().collect();
    assert!(!chunks.is_empty(), "no sea or river near the origin for seed {SEED}");
    assert_eq!(dry_cells_touching_water(Generator::V4, &chunks), 0, "in {chunks:?}");
}

/// `Terrain::water_at` is exactly where the v4 fill leaves water (it is the
/// seal's only input, so it must not drift from the fill).
#[test]
fn water_at_matches_the_v4_fill() {
    let bg = BiomeGenerator::new(SEED, Generator::V4);
    let t = bg.v3().unwrap();
    let chunks = ravine_meeting_water();
    let &(cx, cz) = chunks.iter().next().unwrap();
    let mut wet = 0;
    for x in (cx * CS..(cx + 1) * CS).step_by(3) {
        for z in (cz * CS..(cz + 1) * CS).step_by(3) {
            for y in 0..=SEA_LEVEL + 2 {
                let fill = terrain_block_at(&bg, x, y, z) == block::WATER;
                assert_eq!(t.water_at(x, y, z), fill, "({x},{y},{z})");
                wet += fill as usize;
            }
        }
    }
    assert!(wet > 0, "the sampled chunk holds water");
}

/// v2 and v3 are frozen: the seal never answers for them.
#[test]
fn only_v4_keeps_the_seal() {
    let chunks = ravine_meeting_water();
    let &(cx, cz) = chunks.iter().next().unwrap();
    let (x, z) = (cx * CS + 8, cz * CS + 8);
    for g in [Generator::V2, Generator::V3] {
        let bg = BiomeGenerator::new(SEED, g);
        assert!((1..=SEA_LEVEL + 1).all(|y| !bg.carver_keeps(x, y, z)), "{g:?}");
    }
    let bg = BiomeGenerator::new(SEED, Generator::V4);
    let t = bg.v3().unwrap();
    assert!((1..=SEA_LEVEL + 3).all(|y| bg.carver_keeps(x, y, z) == t.touches_water(x, y, z)));
    assert!(!bg.carver_keeps(x, SEA_LEVEL + 2, z), "nothing above sea level + 1 touches water");
}

/// A v4 shaft whose walkway or beam meets a cell the seal keeps: its seed, layout and those cells. Searched over
/// a few seeds (a v4 shaft sits under its junction's surface, so only an arm running under a deeper sea or river
/// reaches the water).
fn v4_shaft_fitting_meeting_water() -> (u32, crate::mineshaft_gen::MineshaftLayout, Vec<(i32, i32, i32)>) {
    for seed in [SEED, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16] {
        let bg = BiomeGenerator::new(seed, Generator::V4);
        for r in 0..24i32 {
            for (gx, gz) in (-r..=r).flat_map(|a| [(a, -r), (a, r), (-r, a), (r, a)]) {
                let Some(l) = crate::mineshaft_gen::layout_for_mineshaft_cell(seed, gx, gz, &bg) else { continue };
                let kept: Vec<_> = crate::mineshaft_gen::written_cells(&l)
                    .into_iter()
                    .filter(|&(x, y, z)| (y == l.ay - 1 || y == l.ay + 2) && bg.carver_keeps(x, y, z))
                    .collect();
                if !kept.is_empty() {
                    return (seed, l, kept);
                }
            }
        }
    }
    panic!("no v4 shaft's walkway or beam meets water in the searched seeds");
}

/// Every write a v4 shaft makes (not only the hollowing: the walkway, the posts, the beams and the loot chest
/// with its record) leaves a cell the seal keeps as it was.
#[test]
fn mineshaft_fittings_keep_the_seal_in_v4() {
    let (seed, layout, _) = v4_shaft_fitting_meeting_water();
    let bg = BiomeGenerator::new(seed, Generator::V4);
    let kept: Vec<_> =
        crate::mineshaft_gen::written_cells(&layout).into_iter().filter(|&(x, y, z)| bg.carver_keeps(x, y, z)).collect();
    let mut w = World::new();
    for &(x, y, z) in &kept {
        w.set_block(x, y, z, block::WATER);
    }
    let columns: BTreeSet<(i32, i32)> = kept.iter().map(|&(x, _, z)| chunk_of(x, z)).collect();
    for &(cx, cz) in &columns {
        crate::mineshaft_gen::place_mineshafts_for_column(&mut w, cx, cz, &bg, seed);
    }
    for &(x, y, z) in &kept {
        assert_eq!(w.get_block(x, y, z), block::WATER, "({x},{y},{z}) is kept by the seal (seed {seed})");
        assert!(w.chest_at((x, y, z)).is_none(), "no chest record at a kept cell ({x},{y},{z})");
    }
}
