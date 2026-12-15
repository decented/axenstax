//! Colour drift by position (The Look, 2026-12-15; Spec 03 §4.7d).
//!
//! The CPU twin of `shader.wgsl`'s `drift_hash`, `drift_octave`, `drift` and
//! `drift_tint`, kept here so the field is tested. Big fields read as one flat
//! colour; this lays a slow colour field over world x/z so a meadow or a forest
//! has broad patches, warmer here and cooler there, never a per-block speckle.
//!
//! - **The field** ([`drift`]): value noise from integer hashing on a
//!   [`DRIFT_CELL`]-block lattice, bilinear with smoothstep, plus a second octave
//!   on [`DRIFT_CELL_FINE`] blocks at half weight, normalised to -1..=1. It is
//!   read at the world position, so it never moves with the camera.
//!   Zero-mean by construction (revised after blind look round 4, where the
//!   plain value noise averaged a little negative over the views, so the field
//!   read cooler on the whole): each 2 x 2 block of lattice points shares one
//!   hashed value with alternating signs ([`value`]), so every row pair and
//!   column pair of a block cancels and a large patch averages to zero in both
//!   octaves.
//! - **Plants and leaves** ([`PLANT_LAYERS`]: grass top and side, tall grass and
//!   its tufts, every leaves layer) gain `d * DRIFT_GREEN` times the texel's own
//!   green (as `canopy_colour` weights its shift), before the canopy season shift,
//!   so browns and flowers barely move. +d is a warmer yellow-green, -d a cooler
//!   blue-green.
//! - **Ground and rock** ([`ROCK_LAYERS`]: dirt, stone and its variants, sand,
//!   gravel, snow, sandstone) change brightness only, `1 + d * DRIFT_ROCK`, with
//!   the field read [`DRIFT_ROCK_OFFSET`] blocks along x, so rock and grass patches
//!   don't line up. An ore block's stone drifts with the stone; its nuggets don't.
//! - **Everything else** (planks, built blocks, ore nuggets, water, items,
//!   avatars) is unchanged. The classic look keeps the drift: it is shading, not
//!   a tile.
//! - **Presets**: on from Medium up, off on Potato and Low (the Colour drift
//!   setting, `GraphicsSettings::colour_drift`, carried in `camera_pos.w` as
//!   `camera::VIEW_COLOUR_DRIFT`); off returns the texel untouched on a uniform
//!   branch, so the hashes are not run.

#![cfg_attr(not(test), allow(dead_code))]

use crate::block;
use glam::{IVec2, Vec2, Vec3};

/// Blocks between lattice points of the broad octave...
pub const DRIFT_CELL: f32 = 48.0;
/// ...and of the half-weight fine one.
pub const DRIFT_CELL_FINE: f32 = 19.0;
/// Hash salt of the fine octave, so its lattice values are not the broad one's.
pub const DRIFT_FINE_SALT: u32 = 0x9E37_79B9;
/// What a plant texel gains per unit of drift, times its own green. The blue
/// term was -0.035 until the round-4 revision.
pub const DRIFT_GREEN: [f32; 3] = [0.045, 0.02, -0.02];
/// A ground or rock texel's brightness change per unit of drift.
pub const DRIFT_ROCK: f32 = 0.04;
/// How far along x the ground and rock read the field.
pub const DRIFT_ROCK_OFFSET: f32 = 1000.0;

/// Layers that drift as plants. The shader holds those below 32 as a bit mask
/// ([`DRIFT_PLANT_LOW`]) and tests the rest one by one.
pub const PLANT_LAYERS: &[u32] = &[
    block::TEX_GRASS_TOP,
    block::TEX_GRASS_SIDE,
    block::TEX_OAK_LEAVES,
    23, 24, 25, // grass top variants (`look_art::VARIANTS`)
    64, 65, // tall grass tufts (`look_art::TALL_GRASS`)
    block::TEX_TALL_GRASS,
    block::TEX_RUBBER_LEAVES,
    block::TEX_BIRCH_LEAVES,
    block::TEX_SPRUCE_LEAVES,
    block::TEX_JUNGLE_LEAVES,
    block::TEX_ACACIA_LEAVES,
    block::TEX_DARK_OAK_LEAVES,
];

/// Layers that drift as ground and rock (all below 32: [`DRIFT_ROCK_LOW`]).
pub const ROCK_LAYERS: &[u32] = &[
    block::TEX_STONE,
    block::TEX_DIRT,
    block::TEX_SAND,
    block::TEX_GRAVEL,
    block::TEX_SANDSTONE,
    block::TEX_SNOW,
    26, 27, // dirt variants
    28, 29, // stone variants
];

/// Layers at 32 and above that drift as ground and rock, tested one by one: the
/// stones and the worn path, which drew the stone and dirt tiles until they had
/// their own (2026-12-15), so they drift as they did.
pub const ROCK_LAYERS_HIGH: &[u32] = &[
    block::TEX_LIMESTONE,
    block::TEX_MARBLE,
    block::TEX_GRANITE,
    block::TEX_SLATE,
    block::TEX_WORN_PATH_TOP,
];

/// The shader's rock test, word for word (`drift_tint`).
pub fn shader_rock_line() -> String {
    let mut s = "let rock = f32(((DRIFT_ROCK_LOW & bit) != 0u)".to_string();
    for l in ROCK_LAYERS_HIGH {
        s += &format!(" | (layer == {l}u)");
    }
    s + ");"
}

const fn low_mask(layers: &[u32]) -> u32 {
    let mut mask = 0;
    let mut i = 0;
    while i < layers.len() {
        if layers[i] < 32 {
            mask |= 1 << layers[i];
        }
        i += 1;
    }
    mask
}

/// The plant layers below 32, one bit each (`shader.wgsl` `DRIFT_PLANT_LOW`).
pub const DRIFT_PLANT_LOW: u32 = low_mask(PLANT_LAYERS);
/// The rock layers below 32, one bit each (`shader.wgsl` `DRIFT_ROCK_LOW`).
pub const DRIFT_ROCK_LOW: u32 = low_mask(ROCK_LAYERS);

/// The drift classes of a layer, (plant, rock), each 0 or 1, as `drift_tint`
/// works them out: a mask bit below 32, the listed plant layers above.
pub fn class(layer: u32) -> (f32, f32) {
    let bit = if layer < 32 { 1u32 << layer } else { 0 };
    let plant = DRIFT_PLANT_LOW & bit != 0
        || layer == 64
        || layer == 65
        || layer == 103
        || layer == 192
        || layer.wrapping_sub(421) < 5;
    let rock = DRIFT_ROCK_LOW & bit != 0 || ROCK_LAYERS_HIGH.contains(&layer);
    (f32::from(u8::from(plant)), f32::from(u8::from(rock)))
}

/// A lattice point's value, -1..=1 (`shader.wgsl` `drift_hash`).
pub fn hash(c: IVec2, salt: u32) -> f32 {
    let mut h = (c.x as u32).wrapping_mul(73_856_093) ^ (c.y as u32).wrapping_mul(83_492_791) ^ salt;
    h = (h ^ (h >> 13)).wrapping_mul(1_540_483_477);
    h ^= h >> 15;
    (h & 0xFFFF) as f32 * (2.0 / 65535.0) - 1.0
}

/// A lattice point's value (`shader.wgsl` `drift_value`): the hash of its 2 x 2
/// block, negated on the block's odd diagonal, so each block sums to zero.
pub fn value(c: IVec2, salt: u32) -> f32 {
    let sign = 1 - 2 * ((c.x ^ c.y) & 1);
    hash(IVec2::new(c.x >> 1, c.y >> 1), salt) * sign as f32
}

/// One octave: smoothstep-bilinear value noise on a `cell`-block lattice.
pub fn octave(xz: Vec2, cell: f32, salt: u32) -> f32 {
    let p = xz / cell;
    let i = p.floor().as_ivec2();
    let f = p - p.floor();
    let s = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let a = value(i, salt);
    let b = value(i + IVec2::new(1, 0), salt);
    let c = value(i + IVec2::new(0, 1), salt);
    let d = value(i + IVec2::new(1, 1), salt);
    let lerp = |p: f32, q: f32, t: f32| p + (q - p) * t;
    lerp(lerp(a, b, s.x), lerp(c, d, s.x), s.y)
}

/// The drift field at world `xz`, -1..=1.
pub fn drift(xz: Vec2) -> f32 {
    (octave(xz, DRIFT_CELL, 0) + 0.5 * octave(xz, DRIFT_CELL_FINE, DRIFT_FINE_SALT)) / 1.5
}

/// A texel `c` of texture layer `layer` at world `xz`, with the colour drift.
pub fn tint(c: Vec3, layer: u32, xz: Vec2) -> Vec3 {
    let (plant, rock) = class(layer);
    let d = drift(xz + Vec2::new(rock * DRIFT_ROCK_OFFSET, 0.0));
    (c + plant * d * c.y * Vec3::from_array(DRIFT_GREEN)) * (1.0 + rock * d * DRIFT_ROCK)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linear grass green, about the Cider Hill grass top.
    const GRASS: Vec3 = Vec3::new(0.20, 0.45, 0.08);
    /// Linear stone grey.
    const STONE: Vec3 = Vec3::new(0.30, 0.30, 0.31);

    fn luma(c: Vec3) -> f32 {
        c.dot(Vec3::from_array(super::super::LUMA))
    }

    fn patch(step: usize) -> impl Iterator<Item = Vec2> {
        (-1024..1024).step_by(step).flat_map(move |x| (-1024..1024).step_by(step).map(move |z| Vec2::new(x as f32, z as f32)))
    }

    #[test]
    fn the_field_stays_in_range_and_its_hash_is_even() {
        let mut sum = 0.0;
        let mut n = 0;
        for x in -60..60 {
            for z in -60..60 {
                let h = hash(IVec2::new(x, z), 0);
                assert!((-1.0..=1.0).contains(&h), "hash {h}");
                sum += h;
                n += 1;
            }
        }
        assert!((sum / n as f32).abs() < 0.03, "hash mean {}", sum / n as f32);
        for p in patch(16) {
            let d = drift(p + Vec2::splat(0.37));
            assert!((-1.0..=1.0).contains(&d), "{p}: {d}");
        }
    }

    #[test]
    fn each_block_of_lattice_points_sums_to_zero() {
        for salt in [0, DRIFT_FINE_SALT] {
            for bx in -40..40 {
                for bz in -40..40 {
                    let c = IVec2::new(2 * bx, 2 * bz);
                    let v = [c, c + IVec2::X, c + IVec2::Y, c + IVec2::ONE].map(|p| value(p, salt));
                    assert_eq!(v[0], v[3], "{c}");
                    assert_eq!(v[1], v[2], "{c}");
                    assert_eq!(v[0], -v[1], "{c}");
                    assert_eq!(v[0], hash(IVec2::new(bx, bz), salt), "{c}");
                }
            }
        }
    }

    /// The revision's check (look round 4): drift must not cool a field on
    /// average, so the mean blue of a grass top or leaf patch 512 blocks square,
    /// every block sampled, is unchanged within 0.2%, wherever the patch lies.
    #[test]
    fn a_512_block_patch_keeps_its_mean_blue() {
        let mut worst: f32 = 0.0;
        for (ox, oz) in [(-256, -256), (0, 0), (-1700, 900), (3000, -2500), (-9000, -7000), (40_000, 12_345)] {
            let (mut sum, mut field) = (Vec3::ZERO, 0.0);
            for x in ox..ox + 512 {
                for z in oz..oz + 512 {
                    let p = Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
                    sum += tint(GRASS, block::TEX_GRASS_TOP, p);
                    field += drift(p);
                }
            }
            let n = 512.0 * 512.0;
            let mean = sum / n;
            let blue = (mean.z - GRASS.z).abs() / GRASS.z;
            worst = worst.max(blue);
            assert!(blue < 0.002, "patch at ({ox}, {oz}): mean blue {} against {} ({blue}), field mean {}", mean.z, GRASS.z, field / n);
            assert!(((mean - GRASS) / GRASS).abs().max_element() < 0.002, "patch at ({ox}, {oz}): {mean}");
        }
        eprintln!("worst 512-block patch: mean blue moved {:.3}%", worst * 100.0);
    }

    #[test]
    fn a_large_patch_keeps_its_mean_colour() {
        for (layer, c) in [(block::TEX_GRASS_TOP, GRASS), (block::TEX_OAK_LEAVES, GRASS), (block::TEX_STONE, STONE)] {
            let (mut sum, mut n) = (Vec3::ZERO, 0.0);
            for p in patch(4) {
                sum += tint(c, layer, p);
                n += 1.0;
            }
            let mean = sum / n;
            let rel = ((mean - c) / c).abs().max_element();
            assert!(rel < 0.005, "layer {layer}: mean {mean} against {c} ({rel})");
        }
    }

    #[test]
    fn neighbouring_blocks_differ_by_under_half_a_percent() {
        for (layer, c) in [(block::TEX_GRASS_TOP, GRASS), (block::TEX_STONE, STONE)] {
            for p in patch(7) {
                let a = tint(c, layer, p);
                for q in [p + Vec2::X, p + Vec2::Y] {
                    let b = tint(c, layer, q);
                    assert!((luma(a) - luma(b)).abs() < 0.005 * luma(a), "layer {layer} at {p}: {a} vs {b}");
                    assert!((a - b).abs().max_element() < 0.005, "layer {layer} at {p}: {a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn blocks_a_cell_apart_can_differ_by_the_full_amount() {
        let widest = patch(6).map(|p| (drift(p) - drift(p + Vec2::new(DRIFT_CELL, 0.0))).abs()).fold(0.0, f32::max);
        assert!(widest > 1.2, "widest change over {DRIFT_CELL} blocks: {widest}");
        // A warm patch is yellower and a cool one bluer.
        let warm = GRASS + GRASS.y * Vec3::from_array(DRIFT_GREEN);
        let cool = GRASS - GRASS.y * Vec3::from_array(DRIFT_GREEN);
        assert!(warm.x / warm.z > GRASS.x / GRASS.z && cool.z / cool.x > GRASS.z / GRASS.x);
    }

    #[test]
    fn rock_and_grass_read_offset_fields_and_others_never_drift() {
        let p = Vec2::new(10.0, 20.0);
        let grass = tint(GRASS, block::TEX_GRASS_TOP, p);
        assert_eq!(grass, GRASS + drift(p) * GRASS.y * Vec3::from_array(DRIFT_GREEN));
        let stone = tint(STONE, block::TEX_STONE, p);
        assert_eq!(stone, STONE * (1.0 + drift(p + Vec2::new(DRIFT_ROCK_OFFSET, 0.0)) * DRIFT_ROCK));
        // Rock changes brightness only.
        assert!((stone.x / stone.z - STONE.x / STONE.z).abs() < 1e-6);
        // Planks, cobblestone, water, ores (their own layer: the nuggets) and items.
        for layer in [block::TEX_OAK_PLANKS, block::TEX_COBBLESTONE, block::TEX_WATER, block::TEX_COAL_ORE, 220, 500] {
            for q in patch(64) {
                assert_eq!(tint(GRASS, layer, q), GRASS, "layer {layer}");
            }
        }
    }

    #[test]
    fn the_classes_are_the_listed_layers_and_every_leaves_layer() {
        for layer in 0..1024 {
            let want = (
                f32::from(u8::from(PLANT_LAYERS.contains(&layer))),
                f32::from(u8::from(ROCK_LAYERS.contains(&layer) || ROCK_LAYERS_HIGH.contains(&layer))),
            );
            assert_eq!(class(layer), want, "layer {layer}");
        }
        // Every leaves and grass layer the atlas has is a plant; the ground names are rock.
        for (i, key) in crate::texture_registry::texture_keys().iter().enumerate() {
            let i = i as u32;
            if key.starts_with("blocks/") && (key.ends_with("_leaves") || key.contains("grass")) {
                assert_eq!(class(i).0, 1.0, "{key} ({i}) drifts as a plant");
            }
            let ground = ["stone", "stone_b", "stone_c", "dirt", "dirt_b", "dirt_c", "sand", "gravel", "sandstone", "snow"];
            if ground.iter().any(|g| *key == format!("blocks/{g}")) {
                assert_eq!(class(i).1, 1.0, "{key} ({i}) drifts as ground");
            }
        }
    }

    #[test]
    fn shader_carries_the_same_drift() {
        let src = include_str!("../shader.wgsl");
        let expect = [
            format!("const DRIFT_CELL: f32 = {DRIFT_CELL:?};"),
            format!("const DRIFT_CELL_FINE: f32 = {DRIFT_CELL_FINE:?};"),
            format!("const DRIFT_FINE_SALT: u32 = 0x{DRIFT_FINE_SALT:08X}u;"),
            format!(
                "const DRIFT_GREEN: vec3<f32> = vec3<f32>({:?}, {:?}, {:?});",
                DRIFT_GREEN[0], DRIFT_GREEN[1], DRIFT_GREEN[2]
            ),
            format!("const DRIFT_ROCK: f32 = {DRIFT_ROCK:?};"),
            format!("const DRIFT_ROCK_OFFSET: f32 = {DRIFT_ROCK_OFFSET:?};"),
            format!("const DRIFT_PLANT_LOW: u32 = 0x{DRIFT_PLANT_LOW:08X}u;"),
            format!("const DRIFT_ROCK_LOW: u32 = 0x{DRIFT_ROCK_LOW:08X}u;"),
            // The hash, the octave and the field, as `hash`, `octave` and `drift` do them.
            "var h = (u32(c.x) * 73856093u) ^ (u32(c.y) * 83492791u) ^ salt;".to_string(),
            "return f32(h & 0xFFFFu) * (2.0 / 65535.0) - 1.0;".to_string(),
            "return drift_hash(c >> vec2<u32>(1u), salt) * f32(1 - 2 * ((c.x ^ c.y) & 1));".to_string(),
            "let a = drift_value(i, salt);".to_string(),
            "let d = drift_value(i + vec2<i32>(1, 1), salt);".to_string(),
            "let s = f * f * (3.0 - 2.0 * f);".to_string(),
            "return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);".to_string(),
            "return (drift_octave(xz, DRIFT_CELL, 0u) + 0.5 * drift_octave(xz, DRIFT_CELL_FINE, DRIFT_FINE_SALT)) / 1.5;".to_string(),
            // The classes, as `class` does them.
            "let plant = f32(((DRIFT_PLANT_LOW & bit) != 0u) | (layer == 64u) | (layer == 65u) | (layer == 103u) | (layer == 192u) | ((layer - 421u) < 5u));".to_string(),
            shader_rock_line(),
            "let d = drift(xz + vec2<f32>(rock * DRIFT_ROCK_OFFSET, 0.0));".to_string(),
            "return (c + plant * d * c.g * DRIFT_GREEN) * (1.0 + rock * d * DRIFT_ROCK);".to_string(),
            // Off (Potato and Low): a uniform branch skips the field, not a multiply by 0.
            "if ((view_flags() & VIEW_COLOUR_DRIFT) == 0u) {\n        return c;\n    }".to_string(),
            // Where it is applied: the block's own texel (an ore's stone), and tall grass.
            "let base = vec4<f32>(drift_tint(texel.rgb, u32(select(raw, 0, ore >= 0)), in.world_pos.xz), texel.a);".to_string(),
            "let tex_color = vec4<f32>(drift_tint(texel.rgb, in.tex_layer & LEAF_LAYER_MASK, in.world_pos.xz), texel.a);".to_string(),
        ];
        for line in &expect {
            assert!(src.contains(line.as_str()), "shader.wgsl is missing `{line}`");
        }
        // The plant layers above 32 in the shader line are the listed ones.
        let high: Vec<u32> = PLANT_LAYERS.iter().copied().filter(|&l| l >= 32).collect();
        assert_eq!(high, [64, 65, 103, 192, 421, 422, 423, 424, 425]);
        assert!(ROCK_LAYERS.iter().all(|&l| l < 32));
        // Drift goes before the canopy season shift: sample_block feeds both callers.
        let sample = src.find("fn sample_block(").unwrap();
        let canopy = src.find("fn canopy_colour(").unwrap();
        assert!(src[sample..canopy].contains("drift_tint("), "the drift is in sample_block");
        assert_eq!(src.matches("drift_tint(").count(), 3, "one definition and two callers");
        // The off switch is the function's first statement, so both callers skip the hashes.
        let def = src.find("fn drift_tint(").unwrap();
        let body = &src[def..];
        let first = body[body.find('{').unwrap() + 1..].trim_start();
        assert!(first.starts_with("if ((view_flags() & VIEW_COLOUR_DRIFT) == 0u) {"), "{}", &first[..60]);
    }
}
