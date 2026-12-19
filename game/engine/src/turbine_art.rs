//! The Wind Turbine's face (blocks 318 and 319; the Windmill until 2026-12): a
//! slim pale mast on a green rise, a small nacelle and three long thin blades
//! with red tips, against a patch of sky in a steel frame. Drawn in the Cider
//! Hill palette (sky `#89CEF2`, the iron block's steel, the meadow green, the
//! battery's red) with flat colours and no noise, so the procedural tile and the
//! built-in look's tile are the same picture (`assets/look/blocks/windmill*.png`
//! are written from here, and a test holds them to it).
//!
//! One painter, [`face`], draws every picture: the still turbine (blades parked
//! in a Y), the turning one (a third of the way on, with a faint trail behind each
//! tip, which is what a player who asks for reduced motion sees), and the
//! [`STEPS`] frames `renderer::turbine` cycles on the turning layer.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_6, TAU};

const SIZE: usize = 16;

const FRAME: [u8; 3] = [0x77, 0x83, 0x8F];
const SKY: [u8; 3] = [0x89, 0xCE, 0xF2];
const TRAIL: [u8; 3] = [0xC4, 0xE6, 0xF4];
const WHITE: [u8; 3] = [0xFF, 0xFB, 0xE6];
const STEEL: [u8; 3] = [0xAA, 0xB8, 0xBD];
const GREEN: [u8; 3] = [0x82, 0xA9, 0x36];
const RED: [u8; 3] = [0xBD, 0x46, 0x25];

/// The hub, in pixel-centre coordinates (pixel `x` spans `x - 0.5..x + 0.5`).
const HUB: (f32, f32) = (7.0, 6.0);
/// A blade's length from the hub, in pixels; the last [`TIP`] of it is red.
const BLADE: f32 = 5.6;
const TIP: f32 = 1.4;

/// Frames in one third of a turn (the blades repeat every third).
pub const STEPS: usize = 12;
/// Game ticks a frame shows: a third of a turn in 24 ticks, a whole turn in
/// 3.6 s, about the pace of a real turbine.
pub const STEP_TICKS: u64 = 2;

/// Whether pixel offset `(qx, qy)` from the hub lies on a blade pointing along
/// `angle` (radians, clockwise from +x since y runs down), and how far out.
fn on_blade(qx: f32, qy: f32, angle: f32) -> Option<f32> {
    let (dy, dx) = angle.sin_cos();
    let along = qx * dx + qy * dy;
    let across = (qx * dy - qy * dx).abs();
    let width = 0.62 - 0.2 * (along / BLADE);
    (along > 0.9 && along <= BLADE && across <= width).then_some(along)
}

/// The face with the blades turned `spin` radians clockwise from parked (one
/// blade straight up). `trail` adds the faint wake behind each tip.
pub fn face(spin: f32, trail: bool) -> Vec<u8> {
    let mut px = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let edge = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
            // A low green rise along the bottom, a step higher in the middle.
            let ground = if (4..=11).contains(&x) { 13 } else { 14 };
            let (qx, qy) = (x as f32 - HUB.0, y as f32 - HUB.1);
            let mut c = SKY;
            if (y >= 8 && x == 7) || (y >= 10 && x == 8) {
                // The mast: one lit column, widening at the foot with a shaded one.
                c = if x == 7 { WHITE } else { STEEL };
            }
            // The rotor turns in front of the mast.
            for k in 0..3 {
                let angle = spin - FRAC_PI_2 + k as f32 * TAU / 3.0;
                if trail {
                    for lag in [0.2, 0.4] {
                        if on_blade(qx, qy, angle - lag).is_some_and(|t| t > BLADE * 0.55) && c == SKY {
                            c = TRAIL;
                        }
                    }
                }
                if let Some(t) = on_blade(qx, qy, angle) {
                    c = if t > BLADE - TIP { RED } else { WHITE };
                }
            }
            // The nacelle behind the hub, and the hub's nose.
            if (6..=8).contains(&x) && (5..=7).contains(&y) {
                c = if x == 7 && y == 6 { WHITE } else { STEEL };
            }
            if edge {
                c = FRAME;
            } else if y >= ground {
                c = GREEN;
            }
            let i = (y * SIZE + x) * 4;
            px[i..i + 3].copy_from_slice(&c);
            px[i + 3] = 255;
        }
    }
    px
}

/// The still turbine (block 318): blades parked in a Y.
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
    fn a_turbine_is_opaque_and_reads_as_a_turbine() {
        let pixel = |p: &[u8], x: usize, y: usize| -> [u8; 3] { p[(y * SIZE + x) * 4..][..3].try_into().unwrap() };
        for p in [idle(), turning(), step(0), step(5)] {
            assert_eq!(p.len(), SIZE * SIZE * 4);
            assert!(p.chunks_exact(4).all(|c| c[3] == 255), "an opaque block face");
            // The mast's foot, the sky round it, the frame and the ground.
            assert_eq!(pixel(&p, 7, 12), WHITE, "the mast");
            assert_eq!(pixel(&p, 8, 12), STEEL, "the mast's shaded foot");
            assert_eq!(pixel(&p, 13, 12), SKY);
            assert_eq!(pixel(&p, 0, 9), FRAME);
            assert_eq!(pixel(&p, 7, 13), GREEN);
            assert_eq!(pixel(&p, 7, 6), WHITE, "the hub's nose");
            let colours: std::collections::BTreeSet<[u8; 3]> =
                p.chunks_exact(4).map(|c| [c[0], c[1], c[2]]).collect();
            assert!(colours.len() <= 7, "a flat tile: {} colours", colours.len());
            let red = p.chunks_exact(4).filter(|c| c[..3] == RED).count();
            assert!((3..=9).contains(&red), "three red tips, {red} red pixels");
        }
        // Parked, one blade points straight up and ends in red, and the mast is clear.
        let idle = idle();
        for y in 8..13 {
            assert_eq!(pixel(&idle, 7, y), WHITE, "mast at y {y}");
        }
        assert_eq!(pixel(&idle, 7, 2), WHITE);
        assert_eq!(pixel(&idle, 7, 1), RED);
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
