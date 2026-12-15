//! One light rule for every lit world surface (Spec 03 §4.7).
//!
//! The CPU twin of `shader.wgsl`'s `sky_shade`, `sky_term`, `face_shade`,
//! `block_term` and `world_light`, kept here so the rule is tested. A surface
//! carries two light channels, block light (torches, lava, lamps) and sky
//! light, each 0..=1. They light it in two different ways:
//!
//! - **Sky term.** Sky light, scaled by the day's brightness (`sun.w`), times
//!   the sun-and-ambient shade of the face. Night darkens it.
//! - **Block term.** Block light in a warm colour times a fixed per-face shade
//!   (top 1.0, bottom 0.5, north/south 0.8, east/west 0.6, Minecraft's), with
//!   no time input at all. A torch lights a room the same at noon and midnight.
//!
//! The surface takes the per-channel maximum of the two. Before 2026-11-12 the
//! two channels were merged first (`max(block, sky * sun.w)`) and the result
//! multiplied by the sun-and-ambient shade, so torchlight was scaled by the sun:
//! at midnight a stone floor next to a torch showed about a fifth of its colour.
//!
//! **Carried light (off-hand plan slice 4).** A light a player holds adds one input
//! to the block channel before the rule above runs: the surface's block level
//! becomes the max of its voxel block light and every carried light's level less
//! one per block of distance ([`carried_block`], the twin of `shader.wgsl`'s
//! `carried_block`; the sources and the 8-light cap are in `carried_light.rs`).
//! Presentation only: no remesh, no simulation effect, no occlusion.
//!
//! **Torch tone (The Look, 2026-12-15).** Where the block term outshines the sky's
//! light, the texture colour is pulled part way towards its own luminance before
//! it is lit ([`torch_tone`], the twin of `shader.wgsl`'s `torch_tone`): up to
//! [`TORCH_DESATURATE`] (45%, towards a warm amber grey) where block light is all there is, none where the
//! sky's light is at least as bright. Firelight is warm and low in saturation, so
//! torchlit grass reads olive-gold rather than neon. The sky side of the test is
//! the sky's real light (`sky_shade · sky · sun.w`, without the cave floor), so a
//! covered torchlit room has the same tone at noon and midnight, and a face with
//! no block light is untouched. Water and avatars keep the plain rule.
//!
//! **Warm sun, cool shade (The Look, 2026-12-15).** The sun leans warm and the
//! day's ambient leans cool, each scaled so its luminance is what it was, so noon
//! is no brighter or darker but a sunlit face reads warm and a shaded one cool. A
//! low sun turns golden ([`key_light_colour`]: towards [`SUN_LOW`] below a light
//! height of [`SUN_LOW_TO`]); the moon keeps the old neutral [`MOON_COLOUR`]. The
//! shader tells the two apart by the sign bit of the sky clarity it carries in
//! `cam_up.w` (`camera::Sky::apply`); here it is the `sun_up` argument.
//! Revised the same day after a blind look round read the first pick cooler,
//! not warmer: the ambient keeps only three tenths of its first cool shift, on
//! every face (leaves included), and the sun leans further warm, so a sunlit top
//! or side face is at least 4% redder over blue than before the pass and a face
//! turned from the sun at most 4% bluer over red.
//!
//! The colour drift and the height haze, the other two parts of that pass, are
//! in [`drift`] and [`haze`].
//!
//! Avatars use the same rule. Their `light` channel is the fade alpha, so the
//! block level rides in bits 20..23 of `tex_layer` ([`avatar_block_bits`]) and
//! `sky_light` carries sky already scaled by the day's brightness.

// The shader is the live caller of the light rule; Rust calls only the avatar
// packing helpers, the rest is here for its tests.
#![cfg_attr(not(test), allow(dead_code))]

use glam::Vec3;

pub mod drift;
pub mod haze;

/// The shade's ambient part at night (`sun.w` = 0).
pub const SKY_AMBIENT_NIGHT: [f32; 3] = [0.12, 0.13, 0.18];
/// What the ambient part gains per unit of `sun.w`: the neutral (0.29, 0.29,
/// 0.30) moved three tenths of the way to (0.27, 0.29, 0.335), (0.284, 0.29,
/// 0.3105), scaled to the neutral's luminance (0.2907), so shade leans gently
/// cool without getting darker. The whole shift, (0.2716, 0.2917, 0.337), read
/// too blue in a blind look round (2026-12-15), and even half of it lets a face
/// turned from the noon sun go 6% bluer over red, past the 4% the revision
/// allows. Before 2026-12-15 the neutral one; before that (0.28, 0.29, 0.32).
pub const SKY_AMBIENT_DAY: [f32; 3] = [0.2845, 0.2905, 0.3111];
/// The sun's colour at full brightness: (1.0, 0.93, 0.74) scaled to the luminance
/// of the (1.0, 0.98, 0.9) it replaced (0.9785). The first revision's
/// (1.0, 0.94, 0.78) left the lit grass no warmer than before once the ambient
/// had cooled.
pub const SUN_COLOUR: [f32; 3] = [1.0508, 0.9773, 0.7776];
/// The colour a low sun turns towards: (1.0, 0.78, 0.55) scaled to the luminance
/// of [`SUN_COLOUR`], so dawn and dusk faces go golden, not brighter.
pub const SUN_LOW: [f32; 3] = [1.2077, 0.942, 0.6642];
/// The sun is wholly [`SUN_LOW`] with the light at or below this height (y of
/// the unit light direction)...
pub const SUN_LOW_FROM: f32 = 0.05;
/// ...and wholly [`SUN_COLOUR`] at or above this one.
pub const SUN_LOW_TO: f32 = 0.35;
/// The moon's light colour, the sun's before 2026-12-15 (night is untouched).
pub const MOON_COLOUR: [f32; 3] = [1.0, 0.98, 0.9];
/// How much the direct sun adds on a face turned to it.
pub const SUN_WEIGHT: f32 = 0.6;
/// The lowest sky level a face shows (a sealed cave is not pitch black).
pub const LIGHT_FLOOR: f32 = 0.08;
/// Block light's warm colour.
pub const BLOCK_LIGHT_COLOUR: [f32; 3] = [1.0, 0.9, 0.7];
/// Fixed per-face shade of block light: top, bottom, north/south (Z), east/west (X).
pub const FACE_SHADE_TOP: f32 = 1.0;
pub const FACE_SHADE_BOTTOM: f32 = 0.5;
pub const FACE_SHADE_Z: f32 = 0.8;
pub const FACE_SHADE_X: f32 = 0.6;

/// How far a texture colour moves towards its own luminance where block light
/// is all that lights it ([`torch_tone`]).
pub const TORCH_DESATURATE: f32 = 0.45;
/// The warm grey a torchlit colour is pulled towards, per unit of its luminance
/// (its own luminance is 1, so the pull keeps brightness).
pub const TORCH_AMBER: [f32; 3] = [1.22, 0.98, 0.64];
/// Linear luminance weights (`shader.wgsl` `LUMA`).
pub const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Avatar vertices: the skin layer is the low 16 bits of `tex_layer`...
pub const AVATAR_LAYER_MASK: u32 = 0xFFFF;
/// ...and the block-light level (0..=15) sits at bits 20..23.
pub const AVATAR_BLOCK_SHIFT: u32 = 20;
pub const AVATAR_BLOCK_MASK: u32 = 0xF;
/// The four block-level bits in place, for clearing them.
pub const AVATAR_BLOCK_BITS: u32 = AVATAR_BLOCK_MASK << AVATAR_BLOCK_SHIFT;

/// Levels a carried light spans (`shader.wgsl` `CARRIED_LEVELS`): a light of
/// level `L` lights a surface `d` blocks away at `(L - d) / CARRIED_LEVELS`.
pub const CARRIED_LEVELS: f32 = 15.0;
/// Most carried lights the uniform holds (`shader.wgsl` `CARRIED_MAX`).
pub const CARRIED_MAX: usize = 8;

fn v3(c: [f32; 3]) -> Vec3 {
    Vec3::from_array(c)
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The key light's colour (`shader.wgsl` `key_light_colour`) for a unit light
/// direction `l`: the moon's when `sun_up` is false, else the sun's, mixed towards
/// [`SUN_LOW`] by `1 - smoothstep(SUN_LOW_FROM, SUN_LOW_TO, l.y)`.
pub fn key_light_colour(l: Vec3, sun_up: bool) -> Vec3 {
    if !sun_up {
        return v3(MOON_COLOUR);
    }
    let low = 1.0 - smoothstep(SUN_LOW_FROM, SUN_LOW_TO, l.y);
    v3(SUN_COLOUR).lerp(v3(SUN_LOW), low)
}

/// The sun-and-ambient shade of a face with normal `n` (`shader.wgsl` `sky_shade`).
/// `sun_dir` need not be normalised; `brightness` is `sun.w`; `sun_up` is false
/// while the moon is the light (`camera::sun_is_up`).
pub fn sky_shade(n: Vec3, sun_dir: Vec3, brightness: f32, sun_up: bool) -> Vec3 {
    let ambient = v3(SKY_AMBIENT_NIGHT) + v3(SKY_AMBIENT_DAY) * brightness;
    let l = sun_dir.normalize();
    let ndotl = n.dot(l).max(0.0);
    ambient + key_light_colour(l, sun_up) * brightness * ndotl * SUN_WEIGHT
}

/// The sky term for a sky level already scaled by the day's brightness.
pub fn sky_term(n: Vec3, sky_level: f32, sun_dir: Vec3, brightness: f32, sun_up: bool) -> Vec3 {
    sky_shade(n, sun_dir, brightness, sun_up) * sky_level.clamp(LIGHT_FLOOR, 1.0)
}

/// Fixed per-face shade of block light. Axis normals give the table values;
/// any other normal mixes them by the squares of its components (they sum to
/// one for a unit normal), and a zero normal gives 1.0.
pub fn face_shade(n: Vec3) -> f32 {
    let n2 = n * n;
    let len2 = n2.x + n2.y + n2.z;
    let y_shade = if n.y > 0.0 { FACE_SHADE_TOP } else { FACE_SHADE_BOTTOM };
    let weighted = n2.x * FACE_SHADE_X + n2.y * y_shade + n2.z * FACE_SHADE_Z;
    if len2 > 1e-6 { weighted / len2.max(1e-6) } else { 1.0 }
}

/// The block channel of a surface at `p` under `lights`: the max of its voxel
/// block level (0..=1, or the emissive sentinel above 1.5, which always wins)
/// and each carried light's level less one per block of distance, as a 0..=1
/// level. Only the first [`CARRIED_MAX`] lights count, like the uniform.
pub fn carried_block(lights: &[crate::carried_light::CarriedLight], p: Vec3, block_level: f32) -> f32 {
    lights.iter().take(CARRIED_MAX).fold(block_level, |level, l| {
        level.max((l.level - (p - l.pos).length()).max(0.0) / CARRIED_LEVELS)
    })
}

/// The block term: warm block light times the face's fixed shade. No time input.
pub fn block_term(n: Vec3, block_level: f32) -> Vec3 {
    v3(BLOCK_LIGHT_COLOUR) * (block_level.min(1.0) * face_shade(n))
}

/// The one light rule: what a face with normal `n` and channels
/// `(block_level, sky_level)` multiplies its texture colour by.
pub fn world_light(n: Vec3, block_level: f32, sky_level: f32, sun_dir: Vec3, brightness: f32, sun_up: bool) -> Vec3 {
    sky_term(n, sky_level * brightness, sun_dir, brightness, sun_up).max(block_term(n, block_level))
}

/// How much the block term outshines the sky's light on a face, 0..=1: 0 where
/// the sky's light (`sky_shade · clamp(sky · sun.w, 0, 1)`, no cave floor) is at
/// least as bright as the block term or there is no block light, 1 where block
/// light is all there is.
pub fn block_dominance(n: Vec3, block_level: f32, sky_level: f32, sun_dir: Vec3, brightness: f32, sun_up: bool) -> f32 {
    let luma = v3(LUMA);
    let sky = sky_shade(n, sun_dir, brightness, sun_up).dot(luma) * (sky_level * brightness).clamp(0.0, 1.0);
    let block = block_term(n, block_level).dot(luma);
    ((block - sky) / block.max(1e-4)).clamp(0.0, 1.0)
}

/// The texture colour `c` as the light rule takes it: pulled towards its own
/// luminance by [`TORCH_DESATURATE`] times the block term's dominance.
pub fn torch_tone(c: Vec3, n: Vec3, block_level: f32, sky_level: f32, sun_dir: Vec3, brightness: f32, sun_up: bool) -> Vec3 {
    let k = TORCH_DESATURATE * block_dominance(n, block_level, sky_level, sun_dir, brightness, sun_up);
    c.lerp(v3(TORCH_AMBER) * c.dot(v3(LUMA)), k)
}

/// A lit surface: the toned texture colour times the one light rule.
pub fn lit_colour(c: Vec3, n: Vec3, block_level: f32, sky_level: f32, sun_dir: Vec3, brightness: f32, sun_up: bool) -> Vec3 {
    torch_tone(c, n, block_level, sky_level, sun_dir, brightness, sun_up) * world_light(n, block_level, sky_level, sun_dir, brightness, sun_up)
}

/// The rule before 2026-11-12, kept for the tests that pin the change: the
/// channels merged first, then the merged value scaled by the sun-and-ambient shade.
pub fn legacy_light(n: Vec3, block_level: f32, sky_level: f32, sun_dir: Vec3, brightness: f32, sun_up: bool) -> Vec3 {
    let merged = block_level.max(sky_level * brightness);
    sky_shade(n, sun_dir, brightness, sun_up) * merged.clamp(LIGHT_FLOOR, 1.0)
}

/// The bits an avatar vertex carries for a block-light level of `block_level`
/// (0..=1): the level rounded to 0..=15, shifted to bits 20..23.
pub fn avatar_block_bits(block_level: f32) -> u32 {
    let level = (block_level * 15.0).round().clamp(0.0, 15.0) as u32;
    (level & AVATAR_BLOCK_MASK) << AVATAR_BLOCK_SHIFT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{compute_sun, sun_is_up};

    /// The light direction, brightness and whether the sun is up at `t`.
    fn sun(t: u32) -> (Vec3, f32, bool) {
        let (dir, b) = compute_sun(t);
        (dir, b, sun_is_up(t))
    }

    const NOON: u32 = 12000;
    const DUSK: u32 = 19000;
    const MIDNIGHT: u32 = 0;

    fn normals() -> [Vec3; 6] {
        [Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X]
    }

    fn luma(c: Vec3) -> f32 {
        0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
    }

    #[test]
    fn block_light_is_the_same_at_noon_and_midnight() {
        let level = 14.0 / 15.0;
        let (noon_dir, noon_b, noon_up) = sun(NOON);
        let (night_dir, night_b, night_up) = sun(MIDNIGHT);
        for n in normals() {
            let noon = world_light(n, level, 0.0, noon_dir, noon_b, noon_up);
            let night = world_light(n, level, 0.0, night_dir, night_b, night_up);
            assert_eq!(noon, night, "normal {n}: torchlight must not change with the time of day");
            assert_eq!(noon, block_term(n, level), "normal {n}: under cover the block term decides");
            // The old rule scaled the same torchlight by the sun.
            let old_noon = legacy_light(n, level, 0.0, noon_dir, noon_b, noon_up);
            let old_night = legacy_light(n, level, 0.0, night_dir, night_b, night_up);
            assert!(luma(old_night) < luma(old_noon) * 0.5, "normal {n}: the old rule dimmed torchlight at night");
        }
    }

    #[test]
    fn faces_keep_minecraft_shade_order_under_block_light() {
        let level = 14.0 / 15.0;
        let top = luma(block_term(Vec3::Y, level));
        let z = luma(block_term(Vec3::Z, level));
        let x = luma(block_term(Vec3::X, level));
        let bottom = luma(block_term(Vec3::NEG_Y, level));
        assert!(top > z && z > x && x > bottom, "top {top} > z {z} > x {x} > bottom {bottom}");
        assert_eq!(face_shade(Vec3::ZERO), 1.0, "a zero normal is unshaded");
        // A non-axis unit normal mixes by the squared components.
        let d = Vec3::new(1.0, 1.0, 0.0).normalize();
        assert!((face_shade(d) - 0.5 * (FACE_SHADE_X + FACE_SHADE_TOP)).abs() < 1e-6);
        // An unnormalised normal shades the same as its unit direction.
        assert!((face_shade(Vec3::new(0.0, 0.0, 3.0)) - FACE_SHADE_Z).abs() < 1e-6);
    }

    #[test]
    fn without_block_light_nothing_changes() {
        for t in [NOON, DUSK, MIDNIGHT] {
            let (dir, b, up) = sun(t);
            for n in normals() {
                for sky in [0.0, 7.0 / 15.0, 1.0] {
                    let new = world_light(n, 0.0, sky, dir, b, up);
                    let old = legacy_light(n, 0.0, sky, dir, b, up);
                    assert!(
                        (new - old).abs().max_element() < 1e-6,
                        "time {t} normal {n} sky {sky}: {new} vs legacy {old}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_floor_by_a_torch_shows_most_of_its_colour_at_midnight() {
        let emission = crate::block::BlockRegistry::new().light_emission(crate::block::TORCH);
        // The air cell beside the torch holds one level less than it emits.
        let level = f32::from(emission - 1) / 15.0;
        for t in [MIDNIGHT, NOON] {
            let (dir, b, up) = sun(t);
            // Under cover (no sky) and in the open.
            for sky in [0.0, 1.0] {
                let floor_top = world_light(Vec3::Y, level, sky, dir, b, up);
                assert!(luma(floor_top) >= 0.7, "time {t} sky {sky}: luma {} of the texture", luma(floor_top));
            }
        }
    }

    #[test]
    fn avatar_block_bits_round_trip_the_level() {
        for level in 0..=15u32 {
            let bits = avatar_block_bits(level as f32 / 15.0);
            assert_eq!(bits & !AVATAR_BLOCK_BITS, 0, "only bits 20..23 are set");
            assert_eq!((bits >> AVATAR_BLOCK_SHIFT) & AVATAR_BLOCK_MASK, level);
        }
        assert_eq!(avatar_block_bits(2.0), 15 << AVATAR_BLOCK_SHIFT, "above 1 clamps to 15");
        assert_eq!(avatar_block_bits(-1.0), 0, "below 0 clamps to 0");
        // The skin layer (low 16 bits) is untouched by the level.
        let packed = 3 | avatar_block_bits(1.0);
        assert_eq!(packed & AVATAR_LAYER_MASK, 3);
    }

    fn light(x: f32, level: f32) -> crate::carried_light::CarriedLight {
        crate::carried_light::CarriedLight { pos: Vec3::new(x, 0.0, 0.0), level }
    }

    #[test]
    fn a_carried_light_falls_off_one_level_per_block_and_stops_at_zero() {
        let lights = [light(0.0, 14.0)];
        for d in 0..=14 {
            let got = carried_block(&lights, Vec3::new(d as f32, 0.0, 0.0), 0.0);
            assert!((got - (14 - d) as f32 / 15.0).abs() < 1e-6, "distance {d}: {got}");
        }
        assert_eq!(carried_block(&lights, Vec3::new(14.5, 0.0, 0.0), 0.0), 0.0, "past its level there is none");
        assert_eq!(carried_block(&lights, Vec3::new(40.0, 3.0, 0.0), 0.0), 0.0);
        // Distance is Euclidean, from the light, in any direction.
        let diag = carried_block(&lights, Vec3::new(3.0, 4.0, 0.0), 0.0);
        assert!((diag - 9.0 / 15.0).abs() < 1e-6, "3-4-5 is 5 blocks: {diag}");
        // A lantern's 15 reaches one level further than a torch's 14.
        let lantern = [light(0.0, 15.0)];
        assert!(carried_block(&lantern, Vec3::new(4.0, 0.0, 0.0), 0.0) > carried_block(&lights, Vec3::new(4.0, 0.0, 0.0), 0.0));
    }

    #[test]
    fn the_block_channel_is_the_max_of_voxel_and_carried_light() {
        let lights = [light(0.0, 12.0)];
        let near = Vec3::new(2.0, 0.0, 0.0); // carried: 10/15
        let far = Vec3::new(10.0, 0.0, 0.0); // carried: 2/15
        assert!((carried_block(&lights, near, 0.0) - 10.0 / 15.0).abs() < 1e-6, "carried lights a dark cell");
        assert!((carried_block(&lights, near, 0.9) - 0.9).abs() < 1e-6, "a brighter voxel level wins");
        assert!((carried_block(&lights, far, 0.5) - 0.5).abs() < 1e-6, "a dim carried light never lowers a lit cell");
        assert!((carried_block(&lights, near, 5.0 / 15.0) - 10.0 / 15.0).abs() < 1e-6, "the brighter of the two");
        // Several lights: the brightest at the point counts, they do not add.
        let two = [light(0.0, 12.0), light(4.0, 12.0)];
        assert!((carried_block(&two, Vec3::new(2.0, 0.0, 0.0), 0.0) - 10.0 / 15.0).abs() < 1e-6, "max, not sum");
        // The emissive sentinel (> 1.5) stays what it was.
        assert_eq!(carried_block(&lights, near, 2.0), 2.0);
    }

    #[test]
    fn no_carried_light_changes_nothing() {
        for level in [0.0, 0.3, 1.0, 2.0] {
            assert_eq!(carried_block(&[], Vec3::new(1.0, 2.0, 3.0), level), level);
        }
    }

    #[test]
    fn only_the_first_eight_lights_count() {
        // The ninth light is the only one near the point: it is ignored, like the
        // uniform's eight slots.
        let mut lights: Vec<_> = (0..8).map(|i| light(100.0 + i as f32, 14.0)).collect();
        lights.push(light(0.0, 14.0));
        assert_eq!(carried_block(&lights, Vec3::new(1.0, 0.0, 0.0), 0.0), 0.0);
        lights.swap(0, 8); // now the near one is among the first eight
        assert!(carried_block(&lights, Vec3::new(1.0, 0.0, 0.0), 0.0) > 0.8);
    }

    #[test]
    fn a_carried_torch_lights_a_dark_cave_and_never_dims_a_lit_one_through_the_one_rule() {
        let (dir, b, up) = sun(MIDNIGHT);
        let torch = [light(0.0, 14.0)];
        let p = Vec3::new(3.0, 0.0, 0.0);
        for n in normals() {
            // Under cover: no sky, no voxel light. The carried light lights it.
            let dark = world_light(n, 0.0, 0.0, dir, b, up);
            let lit = world_light(n, carried_block(&torch, p, 0.0), 0.0, dir, b, up);
            assert!(luma(lit) > luma(dark) * 4.0, "normal {n}: {} vs {}", luma(lit), luma(dark));
            // The block term is the one rule's: warm, face-shaded, no time input.
            assert_eq!(lit, block_term(n, 11.0 / 15.0), "normal {n}");
            // A surface already lit brighter by the sky keeps its colour.
            let (noon_dir, noon_b, noon_up) = sun(NOON);
            let day = world_light(n, 0.0, 1.0, noon_dir, noon_b, noon_up);
            let day_with = world_light(n, carried_block(&torch, p, 0.0), 1.0, noon_dir, noon_b, noon_up);
            assert!(day_with.min_element() >= day.min_element() - 1e-6 && day_with.cmpge(day).all(), "normal {n}: a carried light only adds");
        }
    }


    /// Linear grass green, about the Cider Hill grass top.
    const GRASS: Vec3 = Vec3::new(0.20, 0.45, 0.08);

    fn saturation(c: Vec3) -> f32 {
        let (hi, lo) = (c.max_element(), c.min_element());
        if hi <= 0.0 { 0.0 } else { (hi - lo) / hi }
    }

    #[test]
    fn torchlit_grass_reads_warm_not_neon() {
        let level = 13.0 / 15.0;
        for t in [DUSK, MIDNIGHT] {
            let (dir, b, up) = sun(t);
            for sky in [0.0, 1.0] {
                let plain = GRASS * world_light(Vec3::Y, level, sky, dir, b, up);
                let toned = lit_colour(GRASS, Vec3::Y, level, sky, dir, b, up);
                assert!(
                    saturation(toned) < saturation(plain) * 0.85,
                    "time {t} sky {sky}: {} vs {}",
                    saturation(toned),
                    saturation(plain)
                );
                // Warmer: red gains on green.
                assert!(toned.x / toned.y > plain.x / plain.y, "time {t} sky {sky}");
                // The tone keeps the colour's own brightness.
                assert!((luma(toned) - luma(plain)).abs() < 0.05 * luma(plain), "time {t} sky {sky}");
            }
        }
        // Under cover the pull is the full TORCH_DESATURATE (45%).
        let (dir, b, up) = sun(MIDNIGHT);
        assert_eq!(block_dominance(Vec3::Y, level, 0.0, dir, b, up), 1.0);
        let lum = GRASS.dot(Vec3::from_array(LUMA));
        let want = GRASS.lerp(Vec3::from_array(TORCH_AMBER) * lum, TORCH_DESATURATE);
        assert!((torch_tone(GRASS, Vec3::Y, level, 0.0, dir, b, up) - want).abs().max_element() < 1e-6);
    }

    #[test]
    fn the_torch_tone_leaves_daylight_and_unlit_faces_alone() {
        for t in [NOON, DUSK, MIDNIGHT] {
            let (dir, b, up) = sun(t);
            for n in normals() {
                for sky in [0.0, 7.0 / 15.0, 1.0] {
                    // No block light: exactly the plain rule, the cave floor included.
                    assert_eq!(lit_colour(GRASS, n, 0.0, sky, dir, b, up), GRASS * world_light(n, 0.0, sky, dir, b, up));
                }
            }
        }
        // Noon in the open: the sky outshines a torch on a top face, so nothing moves.
        let (dir, b, up) = sun(NOON);
        let level = 13.0 / 15.0;
        assert_eq!(block_dominance(Vec3::Y, level, 1.0, dir, b, up), 0.0);
        assert_eq!(lit_colour(GRASS, Vec3::Y, level, 1.0, dir, b, up), GRASS * world_light(Vec3::Y, level, 1.0, dir, b, up));
        // Between the two the pull rises smoothly with the block light.
        let (dir, b, up) = sun(DUSK);
        let mut last = 0.0;
        for step in 0..=15 {
            let d = block_dominance(Vec3::Y, step as f32 / 15.0, 1.0, dir, b, up);
            assert!((0.0..=1.0).contains(&d) && d >= last - 1e-6, "level {step}: {d} after {last}");
            last = d;
        }
    }

    #[test]
    fn a_covered_torchlit_room_has_the_same_tone_at_noon_and_midnight() {
        let level = 14.0 / 15.0;
        let (noon_dir, noon_b, noon_up) = sun(NOON);
        let (night_dir, night_b, night_up) = sun(MIDNIGHT);
        for n in normals() {
            assert_eq!(
                lit_colour(GRASS, n, level, 0.0, noon_dir, noon_b, noon_up),
                lit_colour(GRASS, n, level, 0.0, night_dir, night_b, night_up),
                "normal {n}"
            );
        }
    }

    /// The day ambient and the sun before the warm-sun change (a58ee336), the
    /// "before" the revision is measured against.
    const BEFORE_AMBIENT_DAY: Vec3 = Vec3::new(0.29, 0.29, 0.30);
    const BEFORE_SUN: Vec3 = Vec3::new(1.0, 0.98, 0.9);
    /// The look harness's morning clock (`test_game_harness/tests/look_shots.rs`).
    const MORNING: u32 = 9000;

    /// The shade before the warm-sun change (2026-12-15), for the tests that pin it.
    fn old_shade(n: Vec3, dir: Vec3, b: f32) -> Vec3 {
        let ambient = v3(SKY_AMBIENT_NIGHT) + BEFORE_AMBIENT_DAY * b;
        ambient + BEFORE_SUN * b * n.dot(dir.normalize()).max(0.0) * SUN_WEIGHT
    }

    #[test]
    fn noon_is_no_brighter_or_darker_on_any_face() {
        let (dir, b, up) = sun(NOON);
        for n in normals() {
            let (new, old) = (luma(sky_shade(n, dir, b, up)), luma(old_shade(n, dir, b)));
            assert!((new - old).abs() < 0.01 * old, "normal {n}: luma {new} vs {old}");
        }
        // Each colour keeps the luminance of the one it replaced.
        assert!((luma(v3(SUN_COLOUR)) - luma(BEFORE_SUN)).abs() < 1e-3);
        assert!((luma(v3(SKY_AMBIENT_DAY)) - luma(BEFORE_AMBIENT_DAY)).abs() < 1e-3);
        assert!((luma(v3(SUN_LOW)) - luma(v3(SUN_COLOUR))).abs() < 1e-3);
    }

    #[test]
    fn a_sunlit_face_is_warm_and_a_shaded_face_cool() {
        let (dir, b, up) = sun(NOON);
        // A face turned to the sun; a face turned from it takes the ambient alone.
        let lit = sky_shade(dir.normalize(), dir, b, up);
        let shade = sky_shade(-dir, dir, b, up);
        assert!(lit.x > lit.z, "sunlit: {lit}");
        assert!(shade.z > shade.x, "shaded: {shade}");
        // Both further than before: warmer in the sun, cooler in the shade.
        let (old_lit, old_shade) = (old_shade(dir.normalize(), dir, b), old_shade(-dir, dir, b));
        assert!(lit.x / lit.z > old_lit.x / old_lit.z, "{lit} vs {old_lit}");
        assert!(shade.z / shade.x > old_shade.z / old_shade.x, "{shade} vs {old_shade}");
        // Night is as it was.
        assert_eq!(SKY_AMBIENT_NIGHT, [0.12, 0.13, 0.18]);
    }

    /// The revision's measured target (look round 4): on lit grass in the open
    /// (sky 1) at the harness's morning and noon, the top face and the side face
    /// turned most to the sun are at least 4% redder over blue than before the
    /// warm-sun change, at the same luminance (within 1%); a face turned from the
    /// sun is at most 4% bluer over red (cool shade, gently).
    #[test]
    fn sunlit_grass_reads_warmer_than_before_and_shade_only_gently_cooler() {
        for t in [MORNING, NOON] {
            let (dir, b, up) = sun(t);
            let l = dir.normalize();
            let sides = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
            let toward = sides.into_iter().max_by(|p, q| p.dot(l).total_cmp(&q.dot(l))).unwrap();
            let away = -toward;
            assert!(toward.dot(l) > 0.3 && away.dot(l) < 0.0, "time {t}: {toward} faces the sun");
            let before = |n: Vec3| GRASS * old_shade(n, dir, b) * b.clamp(LIGHT_FLOOR, 1.0);
            let now = |n: Vec3| lit_colour(GRASS, n, 0.0, 1.0, dir, b, up);
            for (name, n) in [("top", Vec3::Y), ("sun side", toward)] {
                let (new, old) = (now(n), before(n));
                let warmer = (new.x / new.z) / (old.x / old.z) - 1.0;
                let lum = luma(new) / luma(old) - 1.0;
                eprintln!("time {t} {name} {n}: r/b {:+.2}%, luma {:+.3}%", warmer * 100.0, lum * 100.0);
                assert!(warmer >= 0.04, "time {t} {name}: r/b up only {warmer}");
                assert!(lum.abs() < 0.01, "time {t} {name}: luma moved {lum}");
            }
            let (new, old) = (now(away), before(away));
            let cooler = (new.z / new.x) / (old.z / old.x) - 1.0;
            let lum = luma(new) / luma(old) - 1.0;
            eprintln!("time {t} away {away}: b/r {:+.2}%, luma {:+.3}%", cooler * 100.0, lum * 100.0);
            assert!(cooler > 0.0 && cooler <= 0.04, "time {t} away: b/r moved {cooler}");
            assert!(lum.abs() < 0.01, "time {t} away: luma moved {lum}");
        }
        // The ambient is the neutral moved three tenths of the way to the first
        // revision's (0.27, 0.29, 0.335), at the neutral's luminance.
        let towards = BEFORE_AMBIENT_DAY.lerp(Vec3::new(0.27, 0.29, 0.335), 0.3);
        let scaled = towards * (luma(BEFORE_AMBIENT_DAY) / luma(towards));
        assert!((v3(SKY_AMBIENT_DAY) - scaled).abs().max_element() < 1e-3, "{scaled}");
    }

    #[test]
    fn a_low_sun_turns_golden_and_the_moon_never_does() {
        let golden = |l: Vec3, up: bool| {
            let c = key_light_colour(l.normalize(), up);
            c.z / c.x
        };
        let high = golden(Vec3::new(0.0, 0.9, 0.5), true);
        let mid = golden(Vec3::new(0.95, 0.2, 0.1), true);
        let low = golden(Vec3::new(1.0, 0.02, 0.0), true);
        assert!(low < mid && mid < high, "blue over red falls as the sun sinks: {low} {mid} {high}");
        assert!((key_light_colour(Vec3::new(1.0, 0.02, 0.0).normalize(), true) - v3(SUN_LOW)).abs().max_element() < 1e-6);
        assert_eq!(key_light_colour(Vec3::new(0.0, 0.9, 0.5).normalize(), true), v3(SUN_COLOUR));
        // The moon keeps its colour at any height.
        for y in [0.01, 0.2, 0.9] {
            assert_eq!(key_light_colour(Vec3::new(0.5, y, 0.2).normalize(), false), v3(MOON_COLOUR));
        }
        // Over a whole day: dawn and dusk are golden, noon is not; the luminance
        // of the key light never changes while the sun is up.
        for t in (6250..18000).step_by(250) {
            let (dir, _, up) = sun(t);
            assert!(up, "time {t}: the sun is up");
            let c = key_light_colour(dir.normalize(), up);
            assert!((luma(c) - luma(v3(SUN_COLOUR))).abs() < 1e-3, "time {t}: {c}");
        }
        let (dawn, _, dawn_up) = sun(6300);
        assert!(key_light_colour(dawn.normalize(), dawn_up).z < v3(SUN_COLOUR).z * 0.9, "dawn is golden");
        for t in [19000, 0, 5000] {
            let (dir, _, up) = sun(t);
            assert!(!up, "time {t}: the moon is the light");
            assert_eq!(key_light_colour(dir.normalize(), up), v3(MOON_COLOUR));
        }
    }

    #[test]
    fn shader_carries_the_same_constants() {
        let src = include_str!("shader.wgsl");
        let vec3 = |c: [f32; 3]| format!("vec3<f32>({:?}, {:?}, {:?})", c[0], c[1], c[2]);
        let expect = [
            format!("const SKY_AMBIENT_NIGHT: vec3<f32> = {};", vec3(SKY_AMBIENT_NIGHT)),
            format!("const SKY_AMBIENT_DAY: vec3<f32> = {};", vec3(SKY_AMBIENT_DAY)),
            format!("const SUN_COLOUR: vec3<f32> = {};", vec3(SUN_COLOUR)),
            format!("const SUN_LOW: vec3<f32> = {};", vec3(SUN_LOW)),
            format!("const SUN_LOW_FROM: f32 = {SUN_LOW_FROM:?};"),
            format!("const SUN_LOW_TO: f32 = {SUN_LOW_TO:?};"),
            format!("const MOON_COLOUR: vec3<f32> = {};", vec3(MOON_COLOUR)),
            // The key light, as `key_light_colour` and `sky_shade` do it.
            "let night = (bitcast<u32>(camera.cam_up.w) >> 31u) == 1u;".to_string(),
            "let low = 1.0 - smoothstep(SUN_LOW_FROM, SUN_LOW_TO, l.y);".to_string(),
            "return select(mix(SUN_COLOUR, SUN_LOW, low), MOON_COLOUR, night);".to_string(),
            "return ambient + key_light_colour(l) * b * ndotl * SUN_WEIGHT;".to_string(),
            format!("const SUN_WEIGHT: f32 = {SUN_WEIGHT:?};"),
            format!("const LIGHT_FLOOR: f32 = {LIGHT_FLOOR:?};"),
            format!("const BLOCK_LIGHT_COLOUR: vec3<f32> = {};", vec3(BLOCK_LIGHT_COLOUR)),
            format!("const FACE_SHADE_TOP: f32 = {FACE_SHADE_TOP:?};"),
            format!("const FACE_SHADE_BOTTOM: f32 = {FACE_SHADE_BOTTOM:?};"),
            format!("const FACE_SHADE_Z: f32 = {FACE_SHADE_Z:?};"),
            format!("const FACE_SHADE_X: f32 = {FACE_SHADE_X:?};"),
            format!("const AVATAR_LAYER_MASK: u32 = 0x{AVATAR_LAYER_MASK:X}u;"),
            format!("const AVATAR_BLOCK_SHIFT: u32 = {AVATAR_BLOCK_SHIFT}u;"),
            format!("const AVATAR_BLOCK_MASK: u32 = 0x{AVATAR_BLOCK_MASK:X}u;"),
            format!("const CARRIED_MAX: u32 = {CARRIED_MAX}u;"),
            format!("const CARRIED_LEVELS: f32 = {CARRIED_LEVELS:?};"),
            format!("const TORCH_DESATURATE: f32 = {TORCH_DESATURATE:?};"),
            format!("const LUMA: vec3<f32> = {};", vec3(LUMA)),
            // The torch tone, as `block_dominance` and `torch_tone` do it.
            "let sky = dot(sky_shade(n), LUMA) * clamp(sky_level * camera.sun_dir.w, 0.0, 1.0);".to_string(),
            "let dominance = clamp((block - sky) / max(block, 0.0001), 0.0, 1.0);".to_string(),
            "return mix(c, TORCH_AMBER * dot(c, LUMA), TORCH_DESATURATE * dominance);".to_string(),
            format!("const TORCH_AMBER: vec3<f32> = vec3<f32>({:?}, {:?}, {:?});", TORCH_AMBER[0], TORCH_AMBER[1], TORCH_AMBER[2]),
            // The carried-light fall-off: one level per block, as `carried_block` does.
            "level = max(level, max(l.w - distance(p, l.xyz), 0.0) / CARRIED_LEVELS);".to_string(),
        ];
        for line in &expect {
            assert!(src.contains(line.as_str()), "shader.wgsl is missing `{line}`");
        }
        // No fragment function may keep the old merged-channel rule.
        for old in [
            "max(in.light, in.sky_light * camera.sun_dir.w)",
            "max(in.light, in.sky_light * brightness)",
            "max(in.light, 0.08)",
        ] {
            assert!(!src.contains(old), "shader.wgsl still merges the channels the old way: `{old}`");
        }
        // Every fragment function that lights a world surface goes through the rule.
        assert!(src.matches("world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light)").count() >= 4);
        // Every face takes the one day ambient (no separate leaf ambient since the
        // round-4 revision).
        assert!(!src.contains("SKY_AMBIENT_DAY_LEAF") && !src.contains("world_light_with("));
        // Terrain, plants, decals and transparent solids take the torch tone first,
        // with the same block channel; water and avatars do not.
        assert_eq!(src.matches(", in.normal, carried_block(in.world_pos, in.light), in.sky_light) * world_light(").count(), 4);
        // ...and so does the water's block term and the avatar's block level.
        assert!(
            src.contains("WATER_COLOUR * ripple * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light)"),
            "water takes the light rule, sky channel and carried light included (Spec 03 §4.7b)"
        );
        assert!(src.contains("let block_level = carried_block(in.world_pos, f32("), "an avatar takes carried light");
        // No fragment function may feed the voxel channel straight to the rule again.
        assert!(!src.contains("world_light(in.normal, in.light, in.sky_light)"), "a surface skips carried light");
    }
}
