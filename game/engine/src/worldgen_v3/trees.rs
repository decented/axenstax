//! The v4 trees (terrain design §9, Spec 02 §5.3.10): jittered-grid
//! candidates in place of v2's per-column dice, so trees keep their spacing
//! and gather into groves with clearings between.
//!
//! Each biome has a cell size `S` and an acceptance `p` ([`grid`]). The world
//! is split into square cells of every size in [`SIZES`]; each cell holds one
//! candidate at a hash-jittered spot. A candidate of size `S` is a tree when the
//! biome at its spot has that `S` (one grid per biome, so a spot never gets two
//! trees) and its roll is under `p · clump`, where `clump = 2 · smoothstep(−0.3,
//! 0.5, fbm2(x/96, z/96))` (0..2: groves and clearings). Then the ground rules:
//! no tree under water, above the mountain tree line, where the 2D slope is 3 or
//! more, on anything but the biome's own ground (grass; the tundra's snow), or
//! within [`VILLAGE_CLEARING`] of a village anchor.
//!
//! Pure (seed and noise only), so a column asks about its neighbours' trees
//! before they are generated and the result never depends on column order.
//! v4 only: v2 and v3 are frozen with v2's per-column dice
//! (`world::tree_at_column_cell`).

use super::climate::Fbm;
use super::spline::smoothstep;
use super::Terrain;
use crate::biome::{Biome, BiomeGenerator, SEA_LEVEL};
use crate::block::{self, WoodSpecies};

/// Every cell size a biome uses, smallest first.
pub const SIZES: [i32; 5] = [5, 6, 7, 9, 12];
/// No mountain tree at or above this surface y (§9: "below y 135").
pub const MOUNTAIN_TREE_LINE: i32 = 135;
/// No tree where the 2D slope is this or more (the same step that makes a
/// rock face, `surface::CLIFF_SLOPE`).
pub const MAX_SLOPE: f64 = 3.0;
/// No tree closer than this (Chebyshev) to a village anchor, so the village
/// stands in a clearing instead of under the canopy.
pub const VILLAGE_CLEARING: i32 = 36;
/// The clump field's seed salt and wavelength (§9: fbm2(x/96, z/96)).
const CLUMP_SALT: u32 = 31_301;
const CLUMP_WAVELENGTH: f64 = 96.0;

/// The grove-and-clearing field of one v4 world.
pub struct Clump(Fbm);

impl Clump {
    pub fn new(seed: u32) -> Self {
        Self(Fbm::new(seed.wrapping_add(CLUMP_SALT), 2, CLUMP_WAVELENGTH))
    }

    /// `2 · smoothstep(−0.3, 0.5, fbm2)`, in 0..=2.
    pub fn at(&self, x: i32, z: i32) -> f64 {
        2.0 * smoothstep(-0.3, 0.5, self.0.get(x as f64, z as f64))
    }
}

/// A biome's cell size and acceptance (§9), or `None` for a treeless one.
pub fn grid(biome: Biome) -> Option<(i32, f64)> {
    match biome {
        Biome::Jungle => Some((5, 0.9)),
        // §9 says 6 / 0.8; tuned to 5 / 1.1, because 6 / 0.8 gave 3.1 trees per
        // Forest chunk (and 6 / 1.3 gave 3.5: p · clump saturates at 1 in a
        // grove, and about half of all Forest chunks are clearings), under §11's
        // 4 to 9.
        Biome::Forest | Biome::BirchForest => Some((5, 1.1)),
        Biome::Taiga => Some((7, 0.75)),
        Biome::Savanna => Some((12, 0.25)),
        Biome::Plains => Some((12, 0.12)),
        Biome::SnowyTundra => Some((12, 0.08)),
        Biome::Mountains => Some((9, 0.15)),
        Biome::Desert | Biome::Ocean | Biome::DeepOcean | Biome::River | Biome::Beach => None,
    }
}

fn mix(mut h: u64) -> u64 {
    // splitmix64's finaliser.
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

/// The candidate of the size-`s` grid cell holding `(x, z)`, if it sits exactly
/// at `(x, z)`: its roll in [0, 1).
pub fn candidate(seed: u32, s: i32, x: i32, z: i32) -> Option<f64> {
    let (gx, gz) = (x.div_euclid(s), z.div_euclid(s));
    let h = mix(
        (seed as u64) << 32
            ^ (s as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (gx as u32 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (gz as u32 as u64).wrapping_mul(0x1656_67B1_9E37_79F9).rotate_left(17),
    );
    let jx = (h % s as u64) as i32;
    let jz = ((h >> 16) % s as u64) as i32;
    if gx * s + jx != x || gz * s + jz != z {
        return None;
    }
    // The top 24 bits, independent of the jitter's low bits.
    Some((h >> 40) as f64 / (1u64 << 24) as f64)
}

/// The tree rooted at column `(x, z)` of a v4 world: its species and the y of
/// the block it stands on.
pub fn tree_at(bg: &BiomeGenerator, t: &Terrain, x: i32, z: i32) -> Option<(WoodSpecies, i32)> {
    let clump = t.clump()?;
    let seed = t.seed();
    for s in SIZES {
        let Some(roll) = candidate(seed, s, x, z) else { continue };
        let biome = bg.biome_at(x, z);
        let (size, p) = grid(biome)?;
        if size != s {
            continue;
        }
        if roll >= p * clump.at(x, z) {
            return None;
        }
        let surface = bg.surface_y(x, z);
        if surface < SEA_LEVEL {
            return None;
        }
        if biome == Biome::Mountains && surface >= MOUNTAIN_TREE_LINE {
            return None;
        }
        if t.lattice.slope(x, z, t.height2d(x, z)) >= MAX_SLOPE {
            return None;
        }
        // Grass, or the tundra's own snow (the peaks' snow cap is not tundra).
        // A cave mouth at the surface reads as air and has no tree.
        let ground = crate::world::terrain_block_at(bg, x, surface, z);
        let wanted = if biome == Biome::SnowyTundra { block::SNOW } else { block::GRASS };
        if ground != wanted {
            return None;
        }
        // A village stands in a clearing: no tree within reach of its buildings
        // (workshops sit up to 22 blocks out, 10 wide).
        if crate::village_gen::village_site_within(seed, x, z, VILLAGE_CLEARING, bg) {
            return None;
        }
        let species = match biome {
            Biome::Mountains => WoodSpecies::Spruce,
            _ => {
                let pool = crate::biome::biome_properties(biome).tree_species;
                pool[crate::world::species_pick_for(x, z, seed, pool.len())]
            }
        };
        return Some((species, surface));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grid_cell_has_exactly_one_candidate() {
        for s in SIZES {
            for gx in -3..3 {
                for gz in -3..3 {
                    let n = (0..s)
                        .flat_map(|dx| (0..s).map(move |dz| (gx * s + dx, gz * s + dz)))
                        .filter(|&(x, z)| candidate(77, s, x, z).is_some())
                        .count();
                    assert_eq!(n, 1, "size {s} cell ({gx},{gz})");
                }
            }
        }
    }

    #[test]
    fn rolls_are_in_range_and_vary_with_the_seed() {
        let rolls = |seed| {
            (0..600)
                .flat_map(|x| (0..60).map(move |z| (x, z)))
                .filter_map(|(x, z)| candidate(seed, 6, x, z).map(|r| (x, z, r)))
                .collect::<Vec<_>>()
        };
        let a = rolls(1);
        assert!(a.iter().all(|&(_, _, r)| (0.0..1.0).contains(&r)));
        let mean = a.iter().map(|r| r.2).sum::<f64>() / a.len() as f64;
        assert!((mean - 0.5).abs() < 0.06, "mean roll {mean}");
        assert_ne!(a, rolls(2));
    }

    #[test]
    fn treeless_biomes_have_no_grid() {
        for b in [Biome::Desert, Biome::Ocean, Biome::DeepOcean, Biome::River, Biome::Beach] {
            assert!(grid(b).is_none(), "{b:?}");
        }
        for b in Biome::ALL {
            if let Some((s, _)) = grid(b) {
                assert!(SIZES.contains(&s), "{b:?}");
            }
        }
    }
}
