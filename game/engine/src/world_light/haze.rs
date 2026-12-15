//! Height haze (The Look, 2026-12-15; Spec 03 §5.5).
//!
//! The CPU twin of the haze in `shader.wgsl`'s `world_fog`. Distance fog alone
//! fades a far peak and a far valley alike; aerial haze fades far, LOW ground
//! towards the fog colour sooner, so valleys read deep and mountains stand out:
//!
//! `haze = HAZE_MAX * smoothstep(fog_start * HAZE_START, fog_end, dist)
//!        * (1 - smoothstep(SEA + HAZE_LOW, SEA + HAZE_HIGH, y))
//!        * smoothstep(HAZE_SKY_FROM, HAZE_SKY_TO, sky)`
//!
//! and the land fog mixes by `max(fog, haze)`, into the same sky-graded fog
//! colour, so the haze matches the horizon. `SEA` is [`crate::biome::SEA_LEVEL`].
//! Land only: under water the blue water fog is unchanged, and the water surface
//! keeps its own fog. Fog off pushes both ends a billion blocks out, so the haze
//! is off with it. Clouds keep their own distance fade.
//!
//! **Outdoors only** (revised after blind look round 4): the last factor reads
//! the surface's own sky channel, so caves, rooms and overhangs get no haze. In
//! the first version a cave's far end glowed pale blue-grey and competed with
//! its torches. [`HAZE_MAX`] fell from 0.35 to 0.22 at the same time. The haze
//! has no time input, so it is the same share by day and at dusk; the fog
//! distances it spans are the render distance's and do not change with the time
//! either.

#![cfg_attr(not(test), allow(dead_code))]

/// The most the haze takes of a surface's colour (0.35 in the first version).
pub const HAZE_MAX: f32 = 0.22;
/// The haze starts at this share of the fog's start distance...
pub const HAZE_START: f32 = 0.35;
/// ...and is whole on ground below the sea level plus this...
pub const HAZE_LOW: f32 = 4.0;
/// ...and gone above the sea level plus this.
pub const HAZE_HIGH: f32 = 56.0;
/// No haze on a surface whose sky channel is at or below this...
pub const HAZE_SKY_FROM: f32 = 0.3;
/// ...and the whole haze at or above this one.
pub const HAZE_SKY_TO: f32 = 0.8;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The sea level the haze is measured from (`shader.wgsl` `HAZE_SEA`).
pub fn sea() -> f32 {
    crate::biome::SEA_LEVEL as f32
}

/// The plain distance fog's share at `dist` (`world_fog`'s `f`).
pub fn distance_fog(dist: f32, fog_start: f32, fog_end: f32) -> f32 {
    ((dist - fog_start) / (fog_end - fog_start)).clamp(0.0, 1.0)
}

/// The haze's share for a surface at height `y`, `dist` blocks from the eye,
/// with sky channel `sky` (0..=1, not scaled by the day).
pub fn haze(dist: f32, y: f32, sky: f32, fog_start: f32, fog_end: f32) -> f32 {
    HAZE_MAX
        * smoothstep(fog_start * HAZE_START, fog_end, dist)
        * (1.0 - smoothstep(sea() + HAZE_LOW, sea() + HAZE_HIGH, y))
        * smoothstep(HAZE_SKY_FROM, HAZE_SKY_TO, sky)
}

/// How much of the fog colour a land surface takes: the larger of the two.
pub fn land_fog(dist: f32, y: f32, sky: f32, fog_start: f32, fog_end: f32) -> f32 {
    distance_fog(dist, fog_start, fog_end).max(haze(dist, y, sky, fog_start, fog_end))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The High preset's fog (render distance 10).
    const START: f32 = 128.0;
    const END: f32 = 160.0;

    #[test]
    fn far_low_ground_fades_sooner_than_far_peaks() {
        let valley = sea();
        let peak = sea() + 80.0;
        for dist in [90.0, 100.0, 127.0] {
            let low = land_fog(dist, valley, 1.0, START, END);
            let high = land_fog(dist, peak, 1.0, START, END);
            assert!(low > high + 0.05, "{dist} blocks: valley {low}, peak {high}");
            assert_eq!(high, 0.0, "before the fog starts a peak is clear");
        }
        // At the far edge the fog takes everything, haze or not.
        assert_eq!(land_fog(END, valley, 1.0, START, END), 1.0);
        assert_eq!(land_fog(END, peak, 1.0, START, END), 1.0);
        // The haze never passes HAZE_MAX and rises with distance.
        let mut last = 0.0;
        for d in 0..=160 {
            let h = haze(d as f32, valley, 1.0, START, END);
            assert!(h <= HAZE_MAX + 1e-6 && h >= last - 1e-6, "{d}: {h}");
            last = h;
        }
    }

    #[test]
    fn near_ground_and_high_ground_get_no_haze() {
        for y in [sea() - 20.0, sea(), sea() + 30.0, sea() + 100.0] {
            assert_eq!(haze(START * HAZE_START, y, 1.0, START, END), 0.0, "height {y}");
            assert_eq!(haze(10.0, y, 1.0, START, END), 0.0, "height {y}");
        }
        for d in [60.0, 120.0, 159.0] {
            assert_eq!(haze(d, sea() + HAZE_HIGH, 1.0, START, END), 0.0, "{d} blocks above the haze");
        }
        // Whole below SEA + HAZE_LOW, half way between, by the curve.
        let d = 150.0;
        assert_eq!(haze(d, sea() + HAZE_LOW, 1.0, START, END), haze(d, sea() - 30.0, 1.0, START, END));
        let mid = haze(d, sea() + 0.5 * (HAZE_LOW + HAZE_HIGH), 1.0, START, END);
        assert!((mid - 0.5 * haze(d, sea(), 1.0, START, END)).abs() < 1e-5, "half way up: {mid}");
    }

    #[test]
    fn caves_rooms_and_overhangs_get_no_haze() {
        // Far, low ground before the distance fog starts: the haze is all it takes.
        let (dist, y) = (120.0, sea());
        assert_eq!(distance_fog(dist, START, END), 0.0);
        let open = haze(dist, y, 1.0, START, END);
        assert!(open > 0.1 && open <= HAZE_MAX, "open sky: {open}");
        // A cave (sky 0) and a room or overhang (sky up to HAZE_SKY_FROM) get none;
        // the plain distance fog is all a cave's far end takes.
        for sky in [0.0, 0.1, 0.2, HAZE_SKY_FROM] {
            assert_eq!(haze(dist, y, sky, START, END), 0.0, "sky {sky}");
            assert_eq!(land_fog(dist, y, sky, START, END), distance_fog(dist, START, END), "sky {sky}");
        }
        // It rises with the sky channel to the whole haze at HAZE_SKY_TO.
        let mut last = 0.0;
        for step in 0..=15 {
            let h = haze(dist, y, step as f32 / 15.0, START, END);
            assert!(h >= last - 1e-6, "sky {step}/15: {h}");
            last = h;
        }
        assert_eq!(haze(dist, y, HAZE_SKY_TO, START, END), open);
    }

    #[test]
    fn the_haze_is_the_same_by_day_and_at_dusk() {
        // No time input: the haze reads only distance, height, the sky channel
        // (raw, never scaled by the day) and the fog distances, which come from
        // the render distance alone.
        let src = include_str!("../shader.wgsl");
        let fog = &src[src.find("fn world_fog(").unwrap()..];
        let fog = &fog[..fog.find("\n}\n").unwrap()];
        let line = fog.lines().find(|l| l.contains("let haze")).unwrap();
        assert!(!line.contains("sun_dir") && !line.contains("brightness"), "{line}");
        // Terrain, plants and transparent solids pass the raw channel; an avatar's
        // is scaled by the day on the CPU, so the shader unscales it.
        assert_eq!(src.matches("world_fog(lit, in.world_pos, in.sky_light)").count(), 3);
        assert!(src.contains("world_fog(lit, in.world_pos, min(in.sky_light / max(camera.sun_dir.w, 0.05), 1.0))"));
    }

    #[test]
    fn fog_off_leaves_the_haze_off() {
        let off = crate::camera::fog_disabled();
        for dist in [10.0, 200.0, 2000.0, 20000.0] {
            assert_eq!(land_fog(dist, sea(), 1.0, off[0], off[1]), 0.0, "{dist}");
        }
    }

    #[test]
    fn shader_carries_the_same_haze() {
        let src = include_str!("../shader.wgsl");
        let expect = [
            format!("const HAZE_MAX: f32 = {HAZE_MAX:?};"),
            format!("const HAZE_START: f32 = {HAZE_START:?};"),
            format!("const HAZE_SEA: f32 = {:?};", sea()),
            format!("const HAZE_LOW: f32 = {HAZE_LOW:?};"),
            format!("const HAZE_HIGH: f32 = {HAZE_HIGH:?};"),
            format!("const HAZE_SKY_FROM: f32 = {HAZE_SKY_FROM:?};"),
            format!("const HAZE_SKY_TO: f32 = {HAZE_SKY_TO:?};"),
            "let haze = HAZE_MAX * smoothstep(camera.fog.x * HAZE_START, camera.fog.y, dist) * (1.0 - smoothstep(HAZE_SEA + HAZE_LOW, HAZE_SEA + HAZE_HIGH, world_pos.y)) * smoothstep(HAZE_SKY_FROM, HAZE_SKY_TO, sky);".to_string(),
            "return mix(lit, sky_horizon(), max(f, haze));".to_string(),
        ];
        for line in &expect {
            assert!(src.contains(line.as_str()), "shader.wgsl is missing `{line}`");
        }
        // Land only: the underwater fog returns before the haze is worked out.
        let fog = &src[src.find("fn world_fog(").unwrap()..];
        let fog = &fog[..fog.find("\n}\n").unwrap()];
        assert!(fog.find("return underwater_fog(lit, dist);").unwrap() < fog.find("let haze").unwrap());
        // Terrain, plants, transparent solids and avatars all fog through world_fog.
        assert!(src.matches("world_fog(lit, in.world_pos, ").count() >= 4);
    }
}
