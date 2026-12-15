//! The water look (Spec 03 §4.7b): the CPU twin of `shader.wgsl`'s water
//! constants, `fs_water`'s surface colour and the underwater fog, with the tests
//! that hold them to what the owner asked for after the 2026-12-10 playtest
//! (water that reads as clear blue water at a glance, from above and from the
//! side, still translucent over a shallow seabed, and a blue underwater fog that
//! fades with distance).
//!
//! The shader is the renderer; this file is the one place the numbers are
//! written down for a reader and checked, line for line, against `shader.wgsl`.
#![cfg_attr(not(test), allow(dead_code))]

use glam::Vec3;

/// The surface colour in linear light: Minecraft's default water tint, #3F76E4.
pub const WATER_COLOUR: [f32; 3] = [0.0497, 0.1812, 0.7758];
/// The generated water texture's mean linear luminance (`texture_gen::gen_water`).
pub const WATER_TEX_LUMA: f32 = 0.139;
/// How much of what lies behind the surface it hides.
pub const WATER_ALPHA: f32 = 0.72;
/// The underwater fog colour by day, linear.
pub const UNDERWATER_FOG_COLOUR: [f32; 3] = [0.02, 0.1, 0.35];
/// Where the underwater fog starts and where it is whole, in blocks from the eye.
pub const UNDERWATER_FOG_START: f32 = 2.0;
pub const UNDERWATER_FOG_END: f32 = 40.0;
/// The share of the day fog colour kept at night.
pub const UNDERWATER_NIGHT: f32 = 0.2;
/// The tint on everything seen from under water, before the fog.
pub const UNDERWATER_TINT: [f32; 3] = [0.45, 0.7, 1.0];

const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// `fs_water`'s colour before fog for a texel `tex` (linear) under `light` (the
/// one light rule's output, `world_light::world_light`).
pub fn surface(tex: Vec3, light: Vec3) -> Vec3 {
    Vec3::from_array(WATER_COLOUR) * (tex.dot(LUMA) / WATER_TEX_LUMA) * light
}

/// What a viewer sees of the water surface over `behind` (linear, straight alpha
/// blending as the water pipeline does).
pub fn over(surface: Vec3, behind: Vec3) -> Vec3 {
    surface * WATER_ALPHA + behind * (1.0 - WATER_ALPHA)
}

/// `underwater_fog_colour` at sky brightness `b`.
pub fn underwater_fog_colour(b: f32) -> Vec3 {
    Vec3::from_array(UNDERWATER_FOG_COLOUR) * b.max(UNDERWATER_NIGHT)
}

/// `underwater_fog`: colour `c` seen from under water `dist` blocks away.
pub fn underwater_fog(c: Vec3, dist: f32, b: f32) -> Vec3 {
    let f = ((dist - UNDERWATER_FOG_START) / (UNDERWATER_FOG_END - UNDERWATER_FOG_START)).clamp(0.0, 1.0);
    (c * Vec3::from_array(UNDERWATER_TINT)).lerp(underwater_fog_colour(b), f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::compute_sun;
    use crate::world_light::world_light;

    const NOON: u32 = 12000;

    fn lin(c: u8) -> f32 {
        let s = c as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    }

    /// Mean linear colour of the generated water texture.
    fn water_texture_mean() -> Vec3 {
        let tex = crate::texture_gen::generate_textures();
        let t = &tex[crate::block::TEX_WATER as usize];
        let mut sum = Vec3::ZERO;
        for px in t.chunks_exact(4) {
            sum += Vec3::new(lin(px[0]), lin(px[1]), lin(px[2]));
        }
        sum / (t.len() / 4) as f32
    }

    /// Open water at noon, seen from above, with no block light.
    fn noon_top() -> Vec3 {
        let (sun, b) = compute_sun(NOON);
        surface(water_texture_mean(), world_light(Vec3::Y, 0.0, 1.0, sun, b, true))
    }

    #[test]
    fn texture_luma_constant_matches_the_generated_texture() {
        let mean = water_texture_mean().dot(LUMA);
        assert!((mean - WATER_TEX_LUMA).abs() / WATER_TEX_LUMA < 0.03, "mean luma {mean}");
    }

    /// From above at noon the surface is clearly blue and bright enough to read
    /// (the old rule left it at the 0.08 floor: near black).
    #[test]
    fn open_water_by_day_is_a_clear_blue() {
        let c = noon_top();
        assert!(c.z > 0.5, "blue channel {c}");
        assert!(c.z > 3.0 * c.y && c.y > 2.0 * c.x, "blue first, then green: {c}");
        // The old fs_water: texture * (0.3, 0.5, 0.9) * max((0.3 + 0.7 b) * 0.08, 0).
        let (_, b) = compute_sun(NOON);
        let old = water_texture_mean() * Vec3::new(0.3, 0.5, 0.9) * ((0.3 + 0.7 * b) * 0.08);
        assert!(c.z > 10.0 * old.z, "new {c} against old {old}");
    }

    /// Seen from the side the water is still blue (darker than the top, as every
    /// side face is).
    #[test]
    fn water_from_the_side_is_blue() {
        let (sun, b) = compute_sun(NOON);
        for n in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let c = surface(water_texture_mean(), world_light(n, 0.0, 1.0, sun, b, true));
            assert!(c.z > 0.25 && c.z > 3.0 * c.y.max(c.x), "normal {n}: {c}");
        }
    }

    /// Over a sand seabed the water reads blue yet still lets the sand through.
    #[test]
    fn shallow_water_over_sand_is_blue_and_translucent() {
        let sand = Vec3::new(lin(219), lin(207), lin(160));
        let (sun, b) = compute_sun(NOON);
        let lit_sand = sand * world_light(Vec3::Y, 0.0, 1.0, sun, b, true);
        let seen = over(noon_top(), lit_sand);
        assert!(seen.z > seen.x * 1.8 && seen.z > seen.y * 1.4, "blue over sand: {seen}");
        assert!(WATER_ALPHA <= 0.8, "the seabed must show through");
        // Some of the sand's own colour survives: a lighter seabed reads lighter.
        let over_dark = over(noon_top(), Vec3::splat(0.02));
        assert!(seen.x - over_dark.x > 0.1, "sand shows through: {seen} vs {over_dark}");
    }

    /// Under water the fog is blue and fades with distance into a whole fog by
    /// UNDERWATER_FOG_END; at night it dims but never to black.
    #[test]
    fn underwater_fog_is_blue_and_fades_with_distance() {
        let fog = underwater_fog_colour(1.0);
        assert!(fog.z > 3.0 * fog.y && fog.y > 2.0 * fog.x, "{fog}");
        let stone = Vec3::splat(0.3);
        let mut last = f32::MAX;
        for d in [0.0, 8.0, 16.0, 32.0, 40.0] {
            let gap = (underwater_fog(stone, d, 1.0) - fog).length();
            assert!(gap <= last, "the fog thickens with distance at {d}");
            last = gap;
        }
        assert!(last < 1e-6, "whole at UNDERWATER_FOG_END");
        let near = underwater_fog(stone, 0.0, 1.0);
        assert!(near.z > near.x, "near things take a blue tint: {near}");
        assert!(underwater_fog_colour(0.0).z > 0.05, "night water is dark blue, not black");
    }

    /// `shader.wgsl` carries the same numbers, and every lit world surface and the
    /// water take the shared fog.
    #[test]
    fn shader_carries_the_same_constants() {
        let src = include_str!("shader.wgsl");
        let v = |c: [f32; 3]| format!("vec3<f32>({:?}, {:?}, {:?})", c[0], c[1], c[2]);
        for line in [
            format!("const WATER_COLOUR: vec3<f32> = {};", v(WATER_COLOUR)),
            format!("const WATER_TEX_LUMA: f32 = {WATER_TEX_LUMA:?};"),
            format!("const WATER_ALPHA: f32 = {WATER_ALPHA:?};"),
            format!("const UNDERWATER_FOG_COLOUR: vec3<f32> = {};", v(UNDERWATER_FOG_COLOUR)),
            format!("const UNDERWATER_FOG_START: f32 = {UNDERWATER_FOG_START:?};"),
            format!("const UNDERWATER_FOG_END: f32 = {UNDERWATER_FOG_END:?};"),
            format!("const UNDERWATER_NIGHT: f32 = {UNDERWATER_NIGHT:?};"),
            format!("const UNDERWATER_TINT: vec3<f32> = {};", v(UNDERWATER_TINT)),
        ] {
            assert!(src.contains(line.as_str()), "shader.wgsl is missing `{line}`");
        }
        assert!(src.contains("return vec4<f32>(apply_user_brightness(final_color), WATER_ALPHA);"));
        assert!(src.contains("WATER_COLOUR * ripple * world_light(in.normal, carried_block(in.world_pos, in.light), in.sky_light)"));
        // No surface keeps the old hard-coded underwater pair or tint.
        for old in ["vec3<f32>(0.1, 0.3, 0.6)", "vec3<f32>(0.4, 0.6, 0.9)", "fog_start = 16.0;"] {
            assert!(!src.contains(old), "shader.wgsl still has `{old}`");
        }
        assert!(src.matches("world_fog(lit, in.world_pos, ").count() >= 4, "plant, block, avatar, transparent");
    }
}
