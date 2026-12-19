//! The Wind Turbine's shape in the world (blocks 318 and 319; the Windmill
//! until 2026-12): a slim pale mast up the middle of the cell on a small foot,
//! an iron nacelle near the top with a white nose, and a rotor of three long
//! thin blades in a vertical plane in front of it.
//!
//! The body is ordinary shaped-block cuboids (`block_shape::BlockShape::Turbine`,
//! meshed by the shaped path into the opaque terrain), each showing a plain
//! window of the iron block's tile ([`BODY`]). The rotor is one cut-out picture
//! (the block's side layer, `turbine_art`) on two back-to-back quads in the
//! chunk's cutout bucket ([`rotor_quads`]), so the real sky shows between the
//! blades and the turning twin's blades turn when `renderer::turbine` rewrites
//! that one layer. Eight vertices a turbine for the rotor, nothing per frame.
//!
//! The rotor faces the player who placed it: the block's meta keeps the power
//! device's facing (`placement_meta::device_facing`, the way the player looked),
//! and the rotor looks back the other way. A facing that is not one of the four
//! sides (a turbine set by a command or a test with meta 0) faces south.
//!
//! The block still collides and is clicked as a whole cell (`collision_aabbs`
//! gives the full cube), so it stands, stacks and is broken as before.

use crate::block_shape::Aabb;
use crate::meta::Facing;

/// One block pixel, in block units.
const PX: f32 = 1.0 / 16.0;

/// A body part in turbine space, in block pixels: `across` runs left to right
/// as a player facing the rotor sees it, `y` up from the floor, `along` from
/// the back of the turbine toward the rotor; `across` and `along` are measured
/// from the middle of the cell.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub across: [f32; 2],
    pub y: [f32; 2],
    pub along: [f32; 2],
    /// The iron tile's texels it shows on every face, `[x0, y0, x1, y1]` (half
    /// open): plain windows of `assets/look/blocks/iron_block.png`, so the mast is
    /// its pale steel, the nacelle and foot its mid steel and the nose its white.
    pub window: [f32; 4],
}

/// Plain light steel (the iron tile's main colour).
const LIGHT: [f32; 4] = [5.0, 9.0, 7.0, 11.0];
/// Mid steel.
const MID: [f32; 4] = [8.0, 13.0, 11.0, 15.0];
/// Dark steel.
const DARK: [f32; 4] = [2.0, 2.0, 4.0, 4.0];
/// The white of the tile's highlight streak.
const WHITE: [f32; 4] = [10.0, 4.0, 12.0, 5.0];

/// The hub's height from the floor, in pixels.
pub const HUB_Y: f32 = 11.5;
/// Where the rotor turns, in pixels in front of the mast's middle.
pub const ROTOR_ALONG: f32 = 3.75;
/// The rotor picture's side, in block units: its 16 texels a little larger than
/// block pixels, so the blades reach just past the cell's sides and top.
pub const ROTOR_SIZE: f32 = 1.25;
/// The front and back rotor quads' distance from the rotor plane (block units).
const ROTOR_GAP: f32 = 0.004;

/// The body, bottom to top: the foot, the mast in two tapering lengths, the
/// nacelle and its nose (which pokes through the rotor's hub).
pub const BODY: [Part; 5] = [
    Part { across: [-3.0, 3.0], y: [0.0, 1.0], along: [-3.0, 3.0], window: DARK },
    Part { across: [-1.5, 1.5], y: [1.0, 6.5], along: [-1.5, 1.5], window: LIGHT },
    Part { across: [-1.0, 1.0], y: [6.5, 10.5], along: [-1.0, 1.0], window: LIGHT },
    Part { across: [-1.25, 1.25], y: [10.25, 12.75], along: [-3.25, 3.25], window: MID },
    Part { across: [-0.75, 0.75], y: [10.75, 12.25], along: [3.25, 4.5], window: WHITE },
];

/// The way the rotor looks (`out`, toward the player who placed it) and the
/// picture's right as a player in front of it sees it, both horizontal unit
/// vectors with `right x up = out`.
fn axes(facing: Facing) -> ([f32; 3], [f32; 3]) {
    match facing {
        Facing::South => ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]),
        Facing::West => ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        Facing::East => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        // North, and the vertical faces a turbine never records by hand.
        _ => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    }
}

/// The direction the rotor faces for a turbine with meta facing `facing`.
#[cfg(test)]
pub fn rotor_out(facing: Facing) -> [f32; 3] {
    axes(facing).0
}

/// Block-local point (0..1, the cell's middle at 0.5) for turbine-space pixels.
fn point(facing: Facing, across: f32, y: f32, along: f32) -> [f32; 3] {
    let (out, right) = axes(facing);
    [
        0.5 + (right[0] * across + out[0] * along) * PX,
        y * PX,
        0.5 + (right[2] * across + out[2] * along) * PX,
    ]
}

/// The body's boxes in block space, in [`BODY`]'s order (`render_cuboids`).
pub fn body(facing: Facing) -> Vec<Aabb> {
    BODY.iter()
        .map(|p| {
            let a = point(facing, p.across[0], p.y[0], p.along[0]);
            let b = point(facing, p.across[1], p.y[1], p.along[1]);
            Aabb::new(
                [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])],
                [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])],
            )
        })
        .collect()
}

/// The iron tile window body box `index` shows.
pub fn body_window(index: usize) -> [f32; 4] {
    BODY.get(index).map_or(LIGHT, |p| p.window)
}

/// One rotor quad: block-local corners wound counter-clockwise seen from the
/// side its `normal` points to, and each corner's UV in the rotor picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotorQuad {
    pub corners: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub normal: [f32; 3],
}

/// The rotor's two quads: the front, facing the way the rotor looks, and the
/// back a hair behind it. The back shows the same picture in the same place, so
/// from behind a player sees the rotor's mirror image, as with a real one, and
/// each side is shaded by its own normal.
pub fn rotor_quads(facing: Facing) -> [RotorQuad; 2] {
    let (out, right) = axes(facing);
    let h = ROTOR_SIZE * 0.5;
    // The picture's hub is half a texel left of and above its middle
    // (`turbine_art::HUB`), so the quad's middle sits that far right and down.
    let shift = (8.0 - (crate::turbine_art::HUB + 0.5)) * ROTOR_SIZE / 16.0;
    let hub = point(facing, 0.0, HUB_Y, ROTOR_ALONG);
    let centre = [hub[0] + right[0] * shift, hub[1] - shift, hub[2] + right[2] * shift];
    let at = |r: f32, u: f32, gap: f32| -> [f32; 3] {
        [
            centre[0] + right[0] * r + out[0] * gap,
            centre[1] + u,
            centre[2] + right[2] * r + out[2] * gap,
        ]
    };
    let back = out.map(|c| -c);
    [
        RotorQuad {
            corners: [at(-h, -h, ROTOR_GAP), at(h, -h, ROTOR_GAP), at(h, h, ROTOR_GAP), at(-h, h, ROTOR_GAP)],
            uvs: [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            normal: out,
        },
        RotorQuad {
            corners: [at(h, -h, -ROTOR_GAP), at(-h, -h, -ROTOR_GAP), at(-h, h, -ROTOR_GAP), at(h, h, -ROTOR_GAP)],
            uvs: [[1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]],
            normal: back,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    const SIDES: [Facing; 4] = [Facing::North, Facing::South, Facing::West, Facing::East];

    #[test]
    fn the_rotor_looks_back_at_the_player_who_placed_it() {
        // `device_facing` is the way the player looked when placing it.
        for f in SIDES {
            let (dx, _, dz) = f.offset();
            assert_eq!(rotor_out(f), [-dx as f32, 0.0, -dz as f32], "{f:?}");
        }
        assert_eq!(rotor_out(Facing::Down), rotor_out(Facing::North), "an unplaced turbine faces south");
        assert_eq!(rotor_out(Facing::Up), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn the_body_is_a_slim_mast_in_the_cell_with_the_nacelle_on_top() {
        for f in SIDES {
            let boxes = body(f);
            assert_eq!(boxes.len(), BODY.len());
            for b in &boxes {
                for k in 0..3 {
                    assert!(b.min[k] >= 0.0 && b.max[k] <= 1.0 && b.min[k] < b.max[k], "{f:?} {b:?}");
                }
            }
            // The mast is slim (at most 3 pixels) and centred, from the foot to the nacelle.
            for mast in &boxes[1..3] {
                assert!(mast.max[0] - mast.min[0] <= 3.0 * PX + 1e-6, "{f:?} {mast:?}");
                assert!(((mast.max[0] + mast.min[0]) * 0.5 - 0.5).abs() < 1e-6);
                assert!(((mast.max[2] + mast.min[2]) * 0.5 - 0.5).abs() < 1e-6);
            }
            assert_eq!(boxes[1].min[1], boxes[0].max[1], "the mast stands on its foot");
            assert!(boxes[3].min[1] <= boxes[2].max[1], "the nacelle sits on the mast");
            // The nose points the way the rotor looks.
            let nose = boxes[4];
            let middle = Vec3::new((nose.min[0] + nose.max[0]) * 0.5, 0.0, (nose.min[2] + nose.max[2]) * 0.5)
                - Vec3::new(0.5, 0.0, 0.5);
            assert!(middle.dot(Vec3::from(rotor_out(f))) > 0.2, "{f:?}");
        }
    }

    #[test]
    fn the_rotor_is_upright_in_front_of_the_nacelle_and_round_its_nose() {
        for f in SIDES {
            let out = Vec3::from(rotor_out(f));
            let [front, back] = rotor_quads(f);
            assert_eq!(Vec3::from(front.normal), out);
            assert_eq!(Vec3::from(back.normal), -out);
            for q in [front, back] {
                // Counter-clockwise seen from its normal's side.
                let c = q.corners.map(Vec3::from);
                assert!((c[1] - c[0]).cross(c[2] - c[0]).dot(Vec3::from(q.normal)) > 0.0, "{f:?}");
                // A vertical square ROTOR_SIZE across, its picture's hub on the nose.
                let centre = c.iter().copied().sum::<Vec3>() / 4.0;
                let texel = ROTOR_SIZE / 16.0;
                let uv_hub = (crate::turbine_art::HUB + 0.5) / 16.0;
                // Bilinear position of `uv_hub` on the quad (corner 3 is uv (0,0) on the front).
                let at = |u: f32, v: f32| {
                    let top = c[3] + (c[2] - c[3]) * u;
                    let bottom = c[0] + (c[1] - c[0]) * u;
                    top + (bottom - top) * v
                };
                if q.normal == front.normal {
                    let p = at(uv_hub, uv_hub);
                    assert!((p.y - HUB_Y * PX).abs() < 1e-5, "{f:?} {p:?}");
                    let nose = body(f)[4];
                    let mid = (Vec3::from(nose.min) + Vec3::from(nose.max)) * 0.5;
                    let off = (p - mid) - out * (p - mid).dot(out);
                    assert!(off.length() < 1e-4, "the hub sits on the nose: {f:?} {off:?}");
                }
                assert!((centre.y - HUB_Y * PX + texel * 0.5).abs() < 1e-5);
                assert!(((c[2] - c[0]).y - ROTOR_SIZE).abs() < 1e-5);
                for p in c {
                    assert!((p - centre).dot(out).abs() < 0.01, "flat, facing out");
                }
            }
            // The front and back show each texel at the same place.
            for (i, j) in [(0, 1), (1, 0), (2, 3), (3, 2)] {
                assert_eq!(front.uvs[i], back.uvs[j]);
                let d = Vec3::from(front.corners[i]) - Vec3::from(back.corners[j]);
                assert!((d.length() - 2.0 * ROTOR_GAP).abs() < 1e-5);
            }
            // The plane is in front of the nacelle and the nose crosses it.
            let nacelle = body(f)[3];
            let nose = body(f)[4];
            let plane = (Vec3::from(front.corners[0]) - Vec3::new(0.5, 0.0, 0.5)).dot(out);
            let reach = |b: Aabb| {
                [Vec3::from(b.min), Vec3::from(b.max)].map(|p| (p - Vec3::new(0.5, 0.0, 0.5)).dot(out))
            };
            let [n0, n1] = reach(nacelle);
            assert!(n0.max(n1) < plane);
            let [s0, s1] = reach(nose);
            assert!(s0.min(s1) < plane && plane < s0.max(s1));
            // The picture's top is up, and its left on a viewer's left.
            assert_eq!(front.uvs[3], [0.0, 0.0]);
            assert!(Vec3::from(front.corners[3]).y > Vec3::from(front.corners[0]).y);
        }
    }

    #[test]
    fn the_blades_reach_only_a_little_past_the_cell() {
        let reach = ROTOR_SIZE * 0.5;
        assert!(HUB_Y * PX - reach > 0.05, "the lowest tip clears the floor");
        assert!(HUB_Y * PX + reach < 1.35, "the top tip barely leaves the cell");
        assert!(reach - 0.5 < 0.15, "the sides only just");
    }
}
