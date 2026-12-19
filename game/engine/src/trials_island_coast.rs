//! The Trials island's coastline (part of `trials_island_layout`): smooth,
//! seeded noise and the rounded outline the shape bends with it, so the main
//! island and the Bloom isle read as islands, not slabs. Pure and integer
//! seeded; the only float work is `+ - * / sqrt`, which is exact everywhere,
//! so every build lays the same coast.

/// A well-mixed hash of a cell and a seed.
pub fn hash(seed: u32, x: i32, z: i32) -> u32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x9E37_79B1) ^ (z as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}

/// A cell's hash as a number in `0..1`.
pub fn unit(seed: u32, x: i32, z: i32) -> f32 {
    (hash(seed, x, z) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth value noise in `0..1`, its hills about `cell` blocks across.
pub fn smooth(seed: u32, x: i32, z: i32, cell: i32) -> f32 {
    let (cx, cz) = (x.div_euclid(cell), z.div_euclid(cell));
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let fx = ease(x.rem_euclid(cell) as f32 / cell as f32);
    let fz = ease(z.rem_euclid(cell) as f32 / cell as f32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let top = lerp(unit(seed, cx, cz), unit(seed, cx + 1, cz), fx);
    let bottom = lerp(unit(seed, cx, cz + 1), unit(seed, cx + 1, cz + 1), fx);
    lerp(top, bottom, fz)
}

/// Two octaves of [`smooth`], stretched so the full `-1..1` is reached: broad
/// bays and headlands with smaller coves on them.
pub fn wobble(seed: u32, x: i32, z: i32) -> f32 {
    let n = smooth(seed, x, z, 11) * 0.7 + smooth(seed ^ 0x5bd1_e995, x, z, 5) * 0.3;
    ((n - 0.5) * 3.2).clamp(-1.0, 1.0)
}

/// A rectangle (`x0..=x1` by `z0..=z1`) with its corners rounded over
/// `r` blocks: how far outside its edge a cell is (negative inside).
pub fn outside(x: i32, z: i32, x0: i32, x1: i32, z0: i32, z1: i32, r: i32) -> f32 {
    let dx = (x0 + r - x).max(x - (x1 - r)).max(0) as f32;
    let dz = (z0 + r - z).max(z - (z1 - r)).max(0) as f32;
    if dx > 0.0 || dz > 0.0 {
        (dx * dx + dz * dz).sqrt() - r as f32
    } else {
        // Inside the shrunk rectangle: minus the distance to its nearest edge.
        -(r as f32) - ((x - x0 - r).min(x1 - r - x).min(z - z0 - r).min(z1 - r - z)) as f32
    }
}

/// `0` within `near` blocks of `t = 0`, `1` from `far` on, linear between.
pub fn ramp(t: i32, near: i32, far: i32) -> f32 {
    ((t - near) as f32 / (far - near) as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_stays_in_range_and_is_repeatable() {
        for z in -40..40 {
            for x in -40..40 {
                let n = smooth(7, x, z, 11);
                assert!((0.0..=1.0).contains(&n));
                let w = wobble(7, x, z);
                assert!((-1.0..=1.0).contains(&w));
                assert_eq!(w, wobble(7, x, z));
            }
        }
    }

    #[test]
    fn noise_reaches_both_ends() {
        let all: Vec<f32> = (-200..200).flat_map(|z| (-200..200).map(move |x| wobble(3, x, z))).collect();
        assert!(all.iter().any(|w| *w < -0.95) && all.iter().any(|w| *w > 0.95));
    }

    #[test]
    fn a_rounded_rectangle_is_rounded() {
        // Edge midpoints sit on the outline; a square corner is cut off.
        assert_eq!(outside(10, 0, -10, 10, -10, 10, 4), 0.0);
        assert!(outside(9, 0, -10, 10, -10, 10, 4) < 0.0);
        assert!(outside(10, 10, -10, 10, -10, 10, 4) > 1.0);
        assert!(outside(0, 0, -10, 10, -10, 10, 4) <= -10.0);
    }
}
