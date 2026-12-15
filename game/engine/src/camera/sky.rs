//! The sky and the key light share one arc. Only the brightness is gameplay
//! data. Keep its clock and curve exact, including the night floor.

use super::CameraUniform;
use glam::{Vec2, Vec3};

// Southward lean (Z per unit of Y), also in vs_sky. Noon stays close to
// the old top-face exposure. The horizon is due east at dawn, west at dusk.
const LEAN: f32 = 0.58;

#[derive(Clone, Copy)]
pub(crate) struct Sky {
    pub(crate) brightness: f32,
    pub(crate) light: Vec3,
    sun: Vec3,
}

impl Sky {
    pub(crate) fn at(world_time: u32) -> Self {
        let t = (world_time as f32 / 24000.0) * std::f32::consts::TAU;
        let elevation = (t - std::f32::consts::FRAC_PI_2).sin();
        let brightness = if elevation > 0.0 { 0.15 + 0.85 * elevation } else { 0.15 + 0.15 * elevation.max(-1.0) };

        // Using cos(t) for X as well as -cos(t) for elevation used to
        // retrace the morning light in the afternoon. Use quadrature.
        let up = elevation / (1.0 + LEAN * LEAN).sqrt();
        let sun = Vec3::new(t.sin(), up, up * LEAN);
        let mut light = if up >= 0.0 { sun } else { -sun };
        // When both discs are hidden in the haze, turn the light along the
        // horizon via south. A hard hand-off would flash east and west walls.
        if light.y < 0.035 {
            let k = light.y / 0.035;
            let blend = k * k * (3.0 - 2.0 * k);
            let bearing = Vec2::Y.lerp(Vec2::new(light.x, light.z), blend).normalize();
            let horizontal = bearing * (1.0 - light.y * light.y).sqrt();
            light.x = horizontal.x;
            light.z = horizontal.y;
        }
        Self { brightness: brightness.clamp(0.05, 1.0), light, sun }
    }

    /// The sun, not the moon, is the key light (the sign `apply` gives `cam_up.w`).
    pub(crate) fn sun_up(self) -> bool {
        self.sun.y >= 0.0
    }

    /// Two unused billboard components suffice. Light Y always gives the
    /// absolute height. Keep the sun's own X even in the brief hand-off so
    /// the twilight glow stays put. Zero clarity leaves just graded sky.
    pub(crate) fn apply(self, camera: &mut CameraUniform, brightness: f32, clarity: f32) {
        camera.sun_dir = self.light.extend(brightness).to_array();
        camera.cam_right[3] = self.sun.x;
        camera.cam_up[3] = if self.sun_up() { clarity } else { -clarity };
    }

    /// The Clouds setting (Spec 03 §6.3) rides in the clarity's magnitude, so it
    /// needs no new binding: on adds [`CLOUDS_ON`], keeping the sign (day or
    /// night). Call after [`Sky::apply`]. The shader takes it back off.
    pub(crate) fn clouds(camera: &mut CameraUniform, on: bool) {
        if on {
            let w = camera.cam_up[3];
            camera.cam_up[3] = CLOUDS_ON.copysign(w) + w;
        }
    }
}

/// Added to the magnitude of `cam_up.w` while the cloud layer is on. Clarity
/// is 0..=1, so a magnitude of 1.5 or more means clouds.
pub(crate) const CLOUDS_ON: f32 = 2.0;

/// The cloud layer (Spec 03 §6.3). The shader draws it; these are its CPU
/// twins, kept here so the cover is tested.
pub(crate) mod cloud {
    #![cfg_attr(not(test), allow(dead_code))]

    /// World height of the clouds' underside...
    pub(crate) const CLOUD_BASE: f32 = 160.0;
    /// ...but never nearer than this above the eye, so a flyer never reaches them.
    pub(crate) const CLOUD_CLEARANCE: f32 = 40.0;
    /// Blocks a cloud cell spans in x and z.
    pub(crate) const CLOUD_CELL: f32 = 12.0;
    /// Share of cells filled in fair weather, and in full rain.
    pub(crate) const CLOUD_COVER: f32 = 0.28;
    /// How much of the sky a cloud hides: a little shows through, so a bank is soft.
    pub(crate) const CLOUD_OPACITY: f32 = 0.85;
    pub(crate) const CLOUD_COVER_WET: f32 = 0.8;

    /// The cell hash, as `shader.wgsl` `cloud_hash`: 0..1 from the cell's integer coordinates.
    pub(crate) fn cloud_hash(x: i32, z: i32) -> f32 {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
        h ^= h >> 16;
        (h & 0xFFFF) as f32 / 65536.0
    }

    /// The sum the cover is judged on (`cloud_value`): the cell's own hash plus
    /// the hash of its 3 x 3 block of cells, so clouds gather into banks.
    pub(crate) fn cloud_value(x: i32, z: i32) -> f32 {
        cloud_hash(x, z) + cloud_hash(x.div_euclid(3) + 7919, z.div_euclid(3) - 7919)
    }

    /// The threshold on [`cloud_value`] that fills `cover` of the cells: the
    /// inverse of the sum of two uniforms (`cloud_threshold`).
    pub(crate) fn cloud_threshold(cover: f32) -> f32 {
        let p = cover.clamp(0.0, 1.0);
        if p <= 0.5 { (2.0 * p).sqrt() } else { 2.0 - (2.0 * (1.0 - p)).sqrt() }
    }

    /// Is the cloud cell `(x, z)` filled at this cover?
    pub(crate) fn cloud_filled(x: i32, z: i32, cover: f32) -> bool {
        cloud_value(x, z) < cloud_threshold(cover)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::cloud::*;
    use crate::camera::{Camera, CameraMode, compute_sun};

    #[test]
    fn dawn_is_east_and_dusk_west_for_both_halves_of_the_cycle() {
        let mut previous = Sky::at(23999);
        let mut uniform = CameraUniform::from_camera(&Camera::new(Vec3::ZERO, 1.0));
        for time in 0..24_000 {
            let sky = Sky::at(time);
            // Preserve every gameplay threshold bit for bit.
            let t = (time as f32 / 24000.0) * std::f32::consts::TAU;
            let height = (t - std::f32::consts::FRAC_PI_2).sin();
            let old = if height > 0.0 { 0.15 + 0.85 * height } else { 0.15 + 0.15 * height.max(-1.0) };
            assert_eq!(compute_sun(time).1.to_bits(), old.clamp(0.05, 1.0).to_bits());
            assert!(sky.light.is_normalized() && sky.sun.is_normalized());
            assert!(sky.light.y >= 0.0);
            assert!(previous.light.distance(sky.light) < 0.025, "wall flash at {time}");
            assert!(previous.sun.distance(sky.sun) < 0.0003, "sky jump at {time}");
            // Reconstruct the signed orbit exactly as the vertex shader does.
            sky.apply(&mut uniform, sky.brightness, 0.75);
            let y = uniform.sun_dir[1].copysign(uniform.cam_up[3]);
            let disc = Vec3::new(uniform.cam_right[3], y, y * LEAN);
            assert_eq!(disc, sky.sun);
            if y.abs() >= 0.035 {
                assert_eq!(sky.light, if y < 0.0 { -disc } else { disc });
            }
            previous = sky;
        }
        assert!(Sky::at(6000).sun.distance(Vec3::X) < 1e-6);
        assert!(Sky::at(18000).sun.distance(Vec3::NEG_X) < 1e-6);
        for time in [12000, 0] {
            let light = Sky::at(time).light;
            assert!(light.z > 0.49 && (0.86..0.87).contains(&light.y));
        }
        let shader = include_str!("../shader.wgsl");
        assert!(shader.contains(&format!("const SKY_LEAN: f32 = {LEAN};")));
    }

    #[test]
    fn the_clouds_setting_rides_in_the_clarity_and_keeps_its_sign() {
        let mut uniform = CameraUniform::from_camera(&Camera::new(Vec3::ZERO, 1.0));
        for (time, clarity) in [(12000, 1.0), (12000, 0.4), (0, 0.75), (0, 0.0), (12000, 0.0)] {
            let sky = Sky::at(time);
            sky.apply(&mut uniform, sky.brightness, clarity);
            let plain = uniform.cam_up[3];
            Sky::clouds(&mut uniform, false);
            assert_eq!(uniform.cam_up[3].to_bits(), plain.to_bits(), "off changes nothing");
            Sky::clouds(&mut uniform, true);
            let w = uniform.cam_up[3];
            // The shader's decode: magnitude past 1.5 is clouds, the rest is clarity.
            assert!(w.abs() >= 1.5, "{time} {clarity}");
            assert!((w.abs() - CLOUDS_ON - clarity).abs() < 1e-6, "{time} {clarity}");
            assert_eq!(w.is_sign_negative(), plain.is_sign_negative(), "day or night is kept");
        }
        let shader = include_str!("../shader.wgsl");
        for line in [
            format!("const CLOUDS_ON: f32 = {CLOUDS_ON:?};"),
            format!("const CLOUD_BASE: f32 = {CLOUD_BASE:?};"),
            format!("const CLOUD_CLEARANCE: f32 = {CLOUD_CLEARANCE:?};"),
            format!("const CLOUD_CELL: f32 = {CLOUD_CELL:?};"),
            format!("const CLOUD_COVER: f32 = {CLOUD_COVER:?};"),
            format!("const CLOUD_COVER_WET: f32 = {CLOUD_COVER_WET:?};"),
            format!("const CLOUD_OPACITY: f32 = {CLOUD_OPACITY:?};"),
        ] {
            assert!(shader.contains(&line), "shader.wgsl is missing `{line}`");
        }
    }

    #[test]
    fn about_a_quarter_of_cloud_cells_fill_in_fair_weather_and_most_in_rain() {
        for cover in [CLOUD_COVER, CLOUD_COVER_WET, 0.1, 0.5] {
            let n = 256;
            let filled = (-n / 2..n / 2)
                .flat_map(|x| (-n / 2..n / 2).map(move |z| (x, z)))
                .filter(|&(x, z)| cloud_filled(x, z, cover))
                .count();
            let share = filled as f32 / (n * n) as f32;
            assert!((share - cover).abs() < 0.03, "cover {cover}: {share}");
        }
        assert!(!cloud_filled(5, -9, 0.0) && cloud_filled(5, -9, 1.0));
        // Cells next to each other agree more often than chance: clouds gather.
        let (mut same, mut pairs) = (0, 0);
        for x in -100..100 {
            for z in -100..100 {
                pairs += 1;
                if cloud_filled(x, z, CLOUD_COVER) == cloud_filled(x + 1, z, CLOUD_COVER) {
                    same += 1;
                }
            }
        }
        let chance = CLOUD_COVER * CLOUD_COVER + (1.0 - CLOUD_COVER) * (1.0 - CLOUD_COVER);
        assert!(same as f32 / pairs as f32 > chance + 0.03, "{same}/{pairs} vs {chance}");
    }

    #[test]
    fn sky_rays_track_the_render_eye_for_split_orbit_and_zoom() {
        for (aspect, zoom, mode) in [
            (16.0 / 9.0, false, CameraMode::FirstPerson),
            (8.0 / 9.0, true, CameraMode::OverShoulder),
            (4.0 / 3.0, false, CameraMode::OrbitBehind),
        ] {
            let mut camera = Camera::new(Vec3::new(200.5, 70.0, -200.5), aspect);
            camera.yaw = 1.3;
            camera.pitch = 0.4;
            camera.mode = mode;
            camera.set_zoom(zoom);
            camera.apply_free_look(0.2, -0.1);
            let vp = camera.view_projection_matrix();
            let right = vp.row(0).truncate();
            let up = vp.row(1).truncate();
            let forward = vp.row(3).truncate();
            let ray = |p: Vec2| forward + right * p.x / right.length_squared() + up * p.y / up.length_squared();
            for at in [Vec2::ZERO, Vec2::new(-0.83, 0.6), Vec2::new(0.97, -0.85)] {
                // The triangle corners have equal w, so the GPU interpolation is affine.
                let r = ray(Vec2::NEG_ONE);
                let d = r
                    + (ray(Vec2::new(3.0, -1.0)) - r) * (at.x + 1.0) * 0.25
                    + (ray(Vec2::new(-1.0, 3.0)) - r) * (at.y + 1.0) * 0.25;
                let clip = vp * d.normalize().extend(0.0);
                assert!((clip.truncate().truncate() / clip.w).distance(at) < 0.0001);
                if at == Vec2::ZERO {
                    assert!(d.distance(camera.orbit_forward()) < 0.0001);
                }
            }
        }
    }
}
