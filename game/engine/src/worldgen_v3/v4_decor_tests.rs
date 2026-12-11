//! v4 trees and structures (design §9 and §10; Spec 02 §5.3.10): the §11
//! acceptance numbers over seeds 1, 42 and 1337, the flatness and pad rules,
//! and that v2 and v3 still use their frozen dice.
//!
//! ```text
//! cargo test --lib worldgen_v3::v4_decor_tests -- --nocapture
//! cargo test --release --lib worldgen_v3::v4_decor_tests -- --ignored --nocapture
//! ```

use super::trees;
use crate::biome::{Biome, BiomeGenerator, Generator};
use crate::block;
use crate::chunk::CHUNK_SIZE;
use crate::world::{tree_at_column_cell, World};

const SEEDS: [u32; 3] = [1, 42, 1337];
const CS: i32 = CHUNK_SIZE as i32;

/// The biome of a whole chunk: its centre's, when the four corners agree.
fn chunk_biome(bg: &BiomeGenerator, cx: i32, cz: i32) -> Option<Biome> {
    let b = bg.biome_at(cx * CS + 8, cz * CS + 8);
    let corners = [(0, 0), (CS - 1, 0), (0, CS - 1), (CS - 1, CS - 1)];
    corners.iter().all(|&(dx, dz)| bg.biome_at(cx * CS + dx, cz * CS + dz) == b).then_some(b)
}

fn trees_in_chunk(bg: &BiomeGenerator, cx: i32, cz: i32) -> usize {
    (0..CS)
        .flat_map(|dx| (0..CS).map(move |dz| (cx * CS + dx, cz * CS + dz)))
        .filter(|&(x, z)| tree_at_column_cell(x, z, bg).is_some())
        .count()
}

/// Per-biome tree counts per chunk over a `2·half`-chunk square, every
/// `step`-th chunk each way.
#[derive(Default)]
struct TreeStats {
    /// (chunks, trees, chunks with ≤ 2 trees) per biome index.
    per: [(usize, usize, usize); 13],
}

impl TreeStats {
    fn measure(&mut self, bg: &BiomeGenerator, half: i32, step: usize) {
        for cx in (-half..half).step_by(step) {
            for cz in (-half..half).step_by(step) {
                let Some(b) = chunk_biome(bg, cx, cz) else { continue };
                let n = trees_in_chunk(bg, cx, cz);
                let e = &mut self.per[Biome::ALL.iter().position(|&x| x == b).unwrap()];
                e.0 += 1;
                e.1 += n;
                e.2 += (n <= 2) as usize;
            }
        }
    }

    fn get(&self, b: Biome) -> (usize, f64, f64) {
        let (c, t, sparse) = self.per[Biome::ALL.iter().position(|&x| x == b).unwrap()];
        let c1 = c.max(1) as f64;
        (c, t as f64 / c1, sparse as f64 / c1)
    }

    fn report(&self, label: &str) -> String {
        let mut s = format!("{label}: trees per chunk (chunks, mean, share with <= 2)\n");
        for b in Biome::ALL {
            let (c, mean, sparse) = self.get(b);
            if c > 0 {
                s += &format!("  {b:?}: {c} chunks, {mean:.2}, {:.1} %\n", sparse * 100.0);
            }
        }
        s
    }

    /// The §11 tree bounds, as a list of misses.
    fn check(&self) -> Vec<String> {
        let mut bad = Vec::new();
        let (fc, forest, clearings) = self.get(Biome::Forest);
        if fc < 50 {
            bad.push(format!("only {fc} forest chunks sampled"));
        }
        if !(4.0..=9.0).contains(&forest) {
            bad.push(format!("Forest {forest:.2} trees per chunk, want 4 to 9"));
        }
        if clearings < 0.15 {
            bad.push(format!("{:.1} % of Forest chunks have <= 2 trees, want >= 15 %", clearings * 100.0));
        }
        let (_, plains, _) = self.get(Biome::Plains);
        if plains > 1.5 {
            bad.push(format!("Plains {plains:.2} trees per chunk, want <= 1.5"));
        }
        let (_, savanna, _) = self.get(Biome::Savanna);
        if savanna > 2.5 {
            bad.push(format!("Savanna {savanna:.2} trees per chunk, want <= 2.5"));
        }
        // (A treeless biome's own columns never root a tree: `v4_trees_keep_the_ground_rules`.
        // A chunk labelled by its centre and corners can still hold a treed column.)
        bad
    }
}

#[test]
fn v4_trees_meet_the_acceptance_bounds() {
    // 3 seeds, 192×192 chunks (3072² blocks) each, every 3rd chunk.
    let mut pooled = TreeStats::default();
    for seed in SEEDS {
        let bg = BiomeGenerator::new(seed, Generator::V4);
        let mut m = TreeStats::default();
        m.measure(&bg, 96, 3);
        println!("{}", m.report(&format!("seed {seed}")));
        let bad = m.check();
        assert!(bad.is_empty(), "seed {seed}: §11 tree bounds missed: {bad:?}");
        pooled.measure(&bg, 96, 3);
    }
    println!("{}", pooled.report("pooled"));
}

#[test]
#[ignore]
fn v4_tree_metrics_full_region() {
    // Every chunk of a 4096² block square per seed.
    for seed in SEEDS {
        let bg = BiomeGenerator::new(seed, Generator::V4);
        let mut m = TreeStats::default();
        m.measure(&bg, 128, 1);
        println!("{}", m.report(&format!("seed {seed}")));
        assert!(m.check().is_empty(), "seed {seed}: {:?}", m.check());
        // The same region with v3's frozen dice, for comparison.
        let mut v3 = TreeStats::default();
        v3.measure(&BiomeGenerator::new(seed, Generator::V3), 128, 1);
        println!("{}", v3.report(&format!("seed {seed}, v3 (frozen dice)")));
    }
}

#[test]
fn v4_trees_keep_the_ground_rules() {
    for seed in SEEDS {
        let bg = BiomeGenerator::new(seed, Generator::V4);
        let t = bg.v3().unwrap();
        let mut seen = 0;
        for x in (-1500..1500).step_by(3) {
            for z in (-1500..1500).step_by(7) {
                let Some((species, surface)) = tree_at_column_cell(x, z, &bg) else { continue };
                seen += 1;
                let biome = bg.biome_at(x, z);
                let (size, _) = trees::grid(biome).unwrap_or_else(|| panic!("tree in {biome:?} at ({x},{z})"));
                assert!(trees::candidate(seed, size, x, z).is_some());
                assert_eq!(surface, bg.surface_y(x, z));
                assert!(surface >= crate::biome::SEA_LEVEL, "underwater tree at ({x},{z})");
                assert!(t.lattice.slope(x, z, t.height2d(x, z)) < trees::MAX_SLOPE);
                let ground = crate::world::terrain_block_at(&bg, x, surface, z);
                assert!(matches!(ground, block::GRASS | block::SNOW), "tree on {ground} at ({x},{z})");
                if biome == Biome::Mountains {
                    assert_eq!(species, crate::block::WoodSpecies::Spruce);
                    assert!(surface < trees::MOUNTAIN_TREE_LINE);
                }
            }
        }
        assert!(seen > 100, "seed {seed}: only {seen} trees sampled");
    }
}

#[test]
fn v2_and_v3_keep_their_frozen_tree_dice() {
    // v3 and v4 share every 2D query, so a difference in trees can only come
    // from the dispatch; v2 and v3 still roll per column.
    let bg3 = BiomeGenerator::new(42, Generator::V3);
    let bg4 = BiomeGenerator::new(42, Generator::V4);
    assert!(bg3.v3().unwrap().clump().is_none(), "v3 builds no tree field");
    let (mut differ, mut v3_trees) = (0, 0);
    for x in (-600..600).step_by(2) {
        for z in (-600..600).step_by(5) {
            let a = tree_at_column_cell(x, z, &bg3);
            v3_trees += a.is_some() as usize;
            differ += (a != tree_at_column_cell(x, z, &bg4)) as usize;
        }
    }
    assert!(v3_trees > 0 && differ > 0);
}

/// The first `n` v4 village layouts of `seed` within 24 grid cells of the origin.
fn v4_villages(seed: u32, n: usize) -> (BiomeGenerator, Vec<((i32, i32), crate::village_gen::VillageLayout)>) {
    let bg = BiomeGenerator::new(seed, Generator::V4);
    let mut out = Vec::new();
    'search: for r in 0..24i32 {
        for gx in -r..=r {
            for gz in -r..=r {
                if gx.abs().max(gz.abs()) != r {
                    continue;
                }
                if let Some(l) = crate::village_gen::layout_for_cell(seed, gx, gz, &bg) {
                    out.push(((gx, gz), l));
                    if out.len() >= n {
                        break 'search;
                    }
                }
            }
        }
    }
    (bg, out)
}

#[test]
fn v4_village_and_hideout_sites_pass_the_flatness_test() {
    use crate::village_gen::{flat_site, VILLAGE_FLAT_RADIUS};
    let (mut v3_sites, mut v4_sites) = (0, 0);
    for seed in SEEDS {
        let bg4 = BiomeGenerator::new(seed, Generator::V4);
        let bg3 = BiomeGenerator::new(seed, Generator::V3);
        for gx in -12..12 {
            for gz in -12..12 {
                let s3 = crate::village_gen::village_site(seed, gx, gz, &bg3);
                let s4 = crate::village_gen::village_site(seed, gx, gz, &bg4);
                v3_sites += s3.is_some() as usize;
                v4_sites += s4.is_some() as usize;
                if let Some([x, _, z]) = s4 {
                    assert_eq!(s3, s4, "v4 keeps v3's site when it is flat");
                    assert!(flat_site(&bg4, x, z, VILLAGE_FLAT_RADIUS));
                } else if let Some([x, _, z]) = s3 {
                    assert!(!flat_site(&bg4, x, z, VILLAGE_FLAT_RADIUS), "v4 dropped a flat site");
                }
            }
        }
        for gx in -6..6 {
            for gz in -6..6 {
                if let Some([x, _, z]) = crate::brigand_hideout_gen::hideout_site(seed, gx, gz, &bg4) {
                    assert!(flat_site(&bg4, x, z, crate::brigand_hideout_gen::HIDEOUT_FLAT_RADIUS));
                }
            }
        }
    }
    println!("village sites, 3 seeds x 24x24 cells: v3 {v3_sites}, v4 {v4_sites}");
    assert!(v4_sites > 20, "flatness left only {v4_sites} villages");
}

/// Generates the 7×7 chunk columns round a village in `order`.
fn generate_around(bg: &BiomeGenerator, anchor: [i32; 3], reverse: bool) -> World {
    let (cx, cz) = (anchor[0].div_euclid(CS), anchor[2].div_euclid(CS));
    let mut cols: Vec<(i32, i32)> = (-3..=3).flat_map(|dx| (-3..=3).map(move |dz| (cx + dx, cz + dz))).collect();
    if reverse {
        cols.reverse();
    }
    let mut w = World::new();
    for (x, z) in cols {
        w.generate_column(x, z, bg);
    }
    w
}

#[test]
fn v4_village_buildings_stand_on_levelled_pads_in_any_column_order() {
    let mut checked = 0;
    for seed in SEEDS {
        let (bg, villages) = v4_villages(seed, 1);
        let Some((_, layout)) = villages.into_iter().next() else { panic!("seed {seed}: no v4 village") };
        let a = generate_around(&bg, layout.anchor_world, false);
        let b = generate_around(&bg, layout.anchor_world, true);
        let [ax, ay, az] = layout.anchor_world;
        for x in ax - 40..ax + 40 {
            for z in az - 40..az + 40 {
                for y in ay - 20..ay + 30 {
                    assert_eq!(a.get_block(x, y, z), b.get_block(x, y, z), "seed {seed}: order at ({x},{y},{z})");
                }
            }
        }
        // Under every house floor the pad is solid: nothing floats.
        for house in &layout.houses {
            let [ox, oy, oz] = house.origin;
            for x in ox..ox + 3 {
                for z in oz..oz + 3 {
                    let below = a.get_block(x, oy - 1, z);
                    assert!(
                        !matches!(below, block::AIR | block::WATER),
                        "seed {seed}: house at {:?} floats over {below} at ({x},{},{z})",
                        house.origin,
                        oy - 1
                    );
                    checked += 1;
                }
            }
        }
        // The village stands in a clearing.
        for x in ax - 30..ax + 30 {
            for z in az - 30..az + 30 {
                assert!(tree_at_column_cell(x, z, &bg).is_none(), "seed {seed}: tree at ({x},{z}) in the village");
            }
        }
        // The campfire stands where the layout put it.
        let [fx, fy, fz] = layout.campfire;
        assert_eq!(a.get_block(fx, fy + 1, fz), block::CAMPFIRE, "seed {seed}");
    }
    assert!(checked > 0);
}

#[test]
fn v4_spawn_is_found_within_64_chunks_for_many_seeds() {
    use crate::spawn_search::{is_preferred, world_spawn_column, SpawnKind, SEARCH_CHUNKS};
    for seed in 0..40u32 {
        let bg = BiomeGenerator::new(seed.wrapping_mul(2_654_435_761), Generator::V4);
        let col = world_spawn_column(&bg);
        assert_eq!(col.kind, SpawnKind::Preferred, "seed {seed}: {col:?}");
        assert!(col.distance_chunks() <= SEARCH_CHUNKS);
        assert!(is_preferred(&bg, col.x, col.z));
    }
}
