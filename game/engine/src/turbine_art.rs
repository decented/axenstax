//! The Wind Turbine's rotor picture (blocks 318 and 319; the Windmill until
//! 2026-12): three long thin white blades with red tips round a steel hub, on a
//! clear background, so the real sky shows between the blades. The mesher hangs
//! it on the rotor quads in front of the turbine's mast (`turbine_shape`); the
//! mast and nacelle are cuboids of the iron tile. Drawn in the Cider Hill palette
//! (the iron block's white and steel, the battery's red) with flat colours and no
//! noise, so the procedural tile and the built-in look's tile are the same
//! picture (`assets/look/blocks/windmill*.png` are written from here, and a test
//! holds them to it).
//!
//! One painter, [`face`], draws every picture: the still rotor (blades parked
//! in a Y), the turning one (a twelfth of a turn on, with a faint wake behind
//! each tip, which is what a player who asks for reduced motion sees), and the
//! [`STEPS`] frames `renderer::turbine` cycles on the turning layer. The hub is
//! a pixel's middle ([`HUB`], half a texel off the tile's, which the rotor quads
//! allow for), so every blade has a one-pixel spine at any angle.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_6, TAU};

const SIZE: usize = 16;

const WHITE: [u8; 3] = [0xFF, 0xFB, 0xE6];
const LIGHT: [u8; 3] = [0xD3, 0xDA, 0xD7];
const STEEL: [u8; 3] = [0xAA, 0xB8, 0xBD];
const RED: [u8; 3] = [0xBD, 0x46, 0x25];
const TRAIL: [u8; 3] = [0xC4, 0xE6, 0xF4];

/// The hub, pixel (7, 7), in pixel-centre coordinates (pixel `x` spans
/// `x - 0.5..x + 0.5`): its middle is texel `HUB + 0.5` of the tile.
pub const HUB: f32 = 7.0;
/// The hub's radius: a white boss in a ring of steel.
const HUB_R: f32 = 1.5;
/// A blade's length from the hub, in pixels; the last [`TIP`] of it is red.
const BLADE: f32 = 6.9;
const TIP: f32 = 2.0;

/// Frames in one third of a turn (the blades repeat every third).
pub const STEPS: usize = 12;
/// Game ticks a frame shows: a third of a turn in 24 ticks, a whole turn in
/// 3.6 s, about the pace of a real turbine.
pub const STEP_TICKS: u64 = 2;

/// Whether pixel offset `(qx, qy)` from the hub lies on a blade pointing along
/// `angle` (radians, clockwise from +x since y runs down): how far out, and
/// which side of the blade's spine it falls (positive: the trailing edge).
fn on_blade(qx: f32, qy: f32, angle: f32) -> Option<(f32, f32)> {
    let (dy, dx) = angle.sin_cos();
    let along = qx * dx + qy * dy;
    let across = qx * dy - qy * dx;
    // A blade is broad at its root and fine at its tip.
    let width = 1.05 - 0.55 * (along / BLADE);
    (along > HUB_R - 0.4 && along <= BLADE && across.abs() <= width).then_some((along, across))
}

/// The rotor with its blades turned `spin` radians clockwise from parked (one
/// blade straight up). `trail` adds the faint wake behind each tip. RGBA, clear
/// (all zero) off the rotor.
pub fn face(spin: f32, trail: bool) -> Vec<u8> {
    let mut px = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (qx, qy) = (x as f32 - HUB, y as f32 - HUB);
            let mut c = None;
            for k in 0..3 {
                let angle = spin - FRAC_PI_2 + k as f32 * TAU / 3.0;
                if trail && c.is_none() {
                    // A short arc at the tip's radius, just behind it.
                    let behind = (angle - qy.atan2(qx)).rem_euclid(TAU);
                    let r = qx.hypot(qy);
                    if (BLADE - 1.6..=BLADE + 0.2).contains(&r) && (0.18..0.62).contains(&behind) {
                        c = Some(TRAIL);
                    }
                }
                if let Some((t, side)) = on_blade(qx, qy, angle) {
                    // The trailing edge of the broad root is a shade darker.
                    c = Some(if t > BLADE - TIP {
                        RED
                    } else if side > 0.35 && t < BLADE * 0.55 {
                        LIGHT
                    } else {
                        WHITE
                    });
                    break;
                }
            }
            // The hub: a steel ring round a white boss.
            let r = qx.hypot(qy);
            if r < HUB_R {
                c = Some(if r < 1.0 { WHITE } else { STEEL });
            }
            if let Some(c) = c {
                let i = (y * SIZE + x) * 4;
                px[i..i + 3].copy_from_slice(&c);
                px[i + 3] = 255;
            }
        }
    }
    px
}

/// The still turbine's rotor (block 318): blades parked in a Y.
pub fn idle() -> Vec<u8> {
    face(0.0, false)
}

/// The turning turbine's resting picture (block 319): blades a twelfth of a turn
/// on, each tip trailing a wake. The atlas holds this; `renderer::turbine`
/// replaces it with the moving [`step`] frames while motion is allowed.
pub fn turning() -> Vec<u8> {
    face(FRAC_PI_6, true)
}

/// Frame `i` (mod [`STEPS`]) of the blades turning: no trail, the motion is real.
pub fn step(i: usize) -> Vec<u8> {
    face((i % STEPS) as f32 * TAU / 3.0 / STEPS as f32, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(png: &[u8]) -> Vec<u8> {
        image::load_from_memory(png).unwrap().to_rgba8().into_raw()
    }

    const IDLE_PNG: &[u8] = include_bytes!("../assets/look/blocks/windmill.png");
    const TURNING_PNG: &[u8] = include_bytes!("../assets/look/blocks/windmill_turning.png");

    /// The built-in look's tiles are this painter's pictures, so the classic and
    /// the built-in look show the same turbine, and `renderer::turbine` finds its
    /// own resting picture in the atlas in either.
    #[test]
    fn the_look_tiles_are_the_painters_pictures() {
        assert_eq!(decode(IDLE_PNG), idle(), "rewrite with `write_turbine_tiles`");
        assert_eq!(decode(TURNING_PNG), turning(), "rewrite with `write_turbine_tiles`");
    }

    #[test]
    fn a_rotor_is_cut_out_and_reads_as_a_turbine() {
        let pixel = |p: &[u8], x: usize, y: usize| -> [u8; 4] { p[(y * SIZE + x) * 4..][..4].try_into().unwrap() };
        for p in [idle(), turning(), step(0), step(5), step(7)] {
            assert_eq!(p.len(), SIZE * SIZE * 4);
            // Each texel is the rotor or wholly clear, and the sky shows all round it.
            assert!(p.chunks_exact(4).all(|c| c[3] == 255 || c == [0; 4]), "a clean cut-out");
            for i in 0..SIZE {
                for (x, y) in [(i, SIZE - 1), (SIZE - 1, i), (0, 0), (0, SIZE - 1), (SIZE - 1, 0)] {
                    assert_eq!(pixel(&p, x, y), [0; 4], "clear at ({x}, {y})");
                }
            }
            let art = p.chunks_exact(4).filter(|c| c[3] == 255).count();
            assert!((24..=72).contains(&art), "three thin blades, {art} texels");
            assert_eq!(pixel(&p, 7, 7)[..3], WHITE, "the hub's boss");
            assert_eq!(pixel(&p, 8, 7)[..3], STEEL, "the hub's ring");
            let colours: std::collections::BTreeSet<[u8; 3]> =
                p.chunks_exact(4).filter(|c| c[3] == 255).map(|c| [c[0], c[1], c[2]]).collect();
            assert!(colours.len() <= 5, "flat colours: {}", colours.len());
            let red = p.chunks_exact(4).filter(|c| c[..3] == RED).count();
            assert!((3..=12).contains(&red), "three red tips, {red} red pixels");
        }
        // Parked, one blade points straight up from the hub and ends in red.
        let idle = idle();
        for y in 3..6 {
            assert_eq!(pixel(&idle, 7, y)[..3], WHITE, "blade at y {y}");
        }
        assert_eq!(pixel(&idle, 7, 6)[..3], STEEL, "the hub's ring");
        assert_eq!(pixel(&idle, 7, 2)[..3], RED);
        assert_eq!(pixel(&idle, 7, 1)[..3], RED);
        assert_eq!(pixel(&idle, 7, 0), [0; 4]);
        // The wake behind the turning picture's tips sets it apart from every frame.
        assert!(turning().chunks_exact(4).any(|c| c[..3] == TRAIL));
    }

    #[test]
    fn the_steps_move_every_frame_and_come_round_in_a_third_of_a_turn() {
        let frames: Vec<Vec<u8>> = (0..STEPS).map(step).collect();
        assert_eq!(frames[0], idle(), "frame 0 is the parked Y");
        assert_eq!(step(STEPS), frames[0]);
        for i in 0..STEPS {
            let next = &frames[(i + 1) % STEPS];
            let moved = frames[i].chunks_exact(4).zip(next.chunks_exact(4)).filter(|(a, b)| a != b).count();
            assert!(moved >= 4, "step {i} to the next moves {moved} pixels");
            assert!(!frames[..i].contains(&frames[i]), "step {i} repeats an earlier one");
            assert_ne!(frames[i], turning(), "the resting picture is not a frame");
        }
    }

    /// Writes the two built-in look tiles from the painter. Run after changing it:
    /// `cargo test --lib write_turbine_tiles -- --ignored`.
    #[test]
    #[ignore = "writes the turbine tiles into assets/look/blocks"]
    fn write_turbine_tiles() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/look/blocks");
        for (name, rgba) in [("windmill.png", idle()), ("windmill_turning.png", turning())] {
            image::RgbaImage::from_raw(SIZE as u32, SIZE as u32, rgba).unwrap().save(dir.join(name)).unwrap();
        }
    }
}
