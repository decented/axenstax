//! The Wind Turbine's shape in the world (blocks 318 and 319; the Windmill
//! until 2026-12): a tall slim pale mast up the middle of the cell on a small
//! foot, a short nacelle near the top with a white nose, and a rotor of three
//! long blades in a vertical plane in front of it, the hub at 14.25 block pixels
//! and the blades about 11 pixels long, so the rotor stands half a block above
//! the cell and a few pixels past its sides.
//!
//! The body is ordinary shaped-block cuboids (`block_shape::BlockShape::Turbine`,
//! meshed by the shaped path into the opaque terrain), each showing a plain
//! window of the iron block's tile ([`BODY`]). The rotor is one 32 x 32 cut-out
//! picture (`turbine_art`) at one texel to a block pixel, kept in the atlas as
//! four quarters ([`rotor_layers`]) and hung on four quads facing out and four
//! back to back with them in the chunk's cutout bucket ([`rotor_quads`]), so the
//! real sky shows between the blades and the turning twin's blades turn when
//! `renderer::turbine` rewrites those layers. 32 vertices a turbine for the
//! rotor, nothing per frame.
//!
//! The rotor faces the player who placed it: the block's meta keeps the power
//! device's facing (`placement_meta::device_facing`, the way the player looked),
//! and the rotor looks back the other way. A facing that is not one of the four
//! sides (a turbine set by a command or a test with meta 0) faces south.
//!
//! The block still collides and is clicked as a whole cell (`collision_aabbs`
//! gives the full cube), so it stands, stacks and is broken as before. Under a
//! solid block the rotor would pass through that block ([`rotor_shows`]), so the
//! turbine draws its parked rotor instead ([`parked_quads`]): the three blades
//! folded down round the mast and a small collar on the nose, wholly inside the
//! cell, on a layer of its own that never turns. A chunk's culling box
//! reaches a block past its cube (`camera::chunk_cull_box`), so a rotor hanging
//! over a chunk's edge is not culled at the screen's edge.

use crate::block_shape::Aabb;
use crate::meta::Facing;
use glam::Vec3;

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
pub const HUB_Y: f32 = 14.25;
/// Where the rotor turns, in pixels in front of the mast's middle.
pub const ROTOR_ALONG: f32 = 2.6;
/// The front and back rotor quads' distance from the rotor plane (block units).
const ROTOR_GAP: f32 = 0.004;

/// The body, bottom to top: the foot, the mast in two tapering lengths, the
/// nacelle and its nose (which pokes through the rotor's hub). The mast is half a
/// pixel deeper (front to back) than it is wide, so it does not read as a sliver
/// side on; from the front it is as slim as ever.
pub const BODY: [Part; 5] = [
    Part { across: [-2.5, 2.5], y: [0.0, 1.0], along: [-2.5, 2.5], window: DARK },
    Part { across: [-1.125, 1.125], y: [1.0, 7.0], along: [-1.375, 1.375], window: LIGHT },
    Part { across: [-0.75, 0.75], y: [7.0, 13.25], along: [-1.0, 1.0], window: LIGHT },
    Part { across: [-0.875, 0.875], y: [13.25, 15.25], along: [-2.5, 2.0], window: MID },
    Part { across: [-0.625, 0.625], y: [13.625, 14.875], along: [2.0, 3.25], window: WHITE },
];

/// The rotor's atlas layers for turbine block `id`: the turning picture's
/// quarters for the turning twin, the still one's otherwise
/// (`block::TEX_TURBINE_ROTOR*`, top left, top right, bottom left, bottom right).
pub fn rotor_layers(id: crate::block::BlockId) -> [u32; 4] {
    if id == crate::block::WINDMILL_TURNING {
        crate::block::TEX_TURBINE_ROTOR_TURNING
    } else {
        crate::block::TEX_TURBINE_ROTOR
    }
}

/// Whether a turbine with `above` in the cell over it draws its rotor. The rotor
/// stands about 0.7 of a block above its cell, so under a solid block it would
/// pass through it: a roofed turbine (which the wind cannot reach, and which
/// turns nothing, `power::windmill_is_exposed`) shows its parked rotor
/// ([`parked_quads`]) instead. Only the look changes.
pub fn rotor_shows(above: crate::block::BlockId, registry: &crate::block::BlockRegistry) -> bool {
    !registry.is_solid(above)
}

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
/// side its `normal` points to, each corner's UV in its layer, and which quarter
/// of the picture it shows (an index into [`rotor_layers`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotorQuad {
    pub corners: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub normal: [f32; 3],
    pub quarter: usize,
}

/// The parked rotor: a turbine with a solid block straight over it folds its
/// blades down round the mast inside its own cell, so nothing passes into the
/// block above. Each blade, in turbine pixels: where its root sits round the hub
/// (`across`, `y` from the hub's middle) and the way it points, root to tip
/// (`across`, `y`, `along`; made a unit vector). The middle blade hangs straight
/// down in front of the mast, the outer two splay a little and sweep back along
/// its sides, all three with their red tips low.
const PARKED_BLADES: [([f32; 2], [f32; 3]); 3] = [
    ([0.0, -1.1], [0.0, -1.0, -0.07]),
    ([-0.95, -0.55], [-0.36, -1.0, -0.5]),
    ([0.95, -0.55], [0.36, -1.0, -0.5]),
];
/// A parked blade's length, root to tip, and how far behind the rotor plane its
/// root sits (the collar covers it), in pixels.
const PARKED_LENGTH: f32 = 11.0;
const PARKED_ROOT_BACK: f32 = 0.3;
/// The parked collar's half side, in pixels: it reaches 15.85 pixels up, under
/// the cell's top.
const PARKED_COLLAR: f32 = 1.6;

/// The parked rotor's eight quads ([`PARKED_BLADES`] and the collar, each once
/// facing out and once a hair behind facing back), all on one layer
/// (`block::TEX_TURBINE_ROTOR_PARKED`, so `quarter` is 0). It does not turn.
pub fn parked_quads(facing: Facing) -> [RotorQuad; 8] {
    use crate::turbine_art::{PARKED_BLADE, PARKED_COLLAR as COLLAR_TEXELS, TILE};
    let (out, right) = axes(facing);
    // Turbine-space pixels (across, y, along) to a block-local point or direction.
    let at = |v: Vec3| point(facing, v.x, v.y, v.z);
    let dir = |v: Vec3| {
        [right[0] * v.x + out[0] * v.z, v.y, right[2] * v.x + out[2] * v.z]
    };
    let t = TILE as f32;
    let uv = |r: [usize; 4]| [r[0] as f32 / t, r[1] as f32 / t, r[2] as f32 / t, r[3] as f32 / t];
    // A rectangle round `centre`: `a` to its right half way, `b` to its top half
    // way, showing texels `[u0, v0, u1, v1]` (v0 at the top), front then back.
    let pair = |centre: Vec3, a: Vec3, b: Vec3, [u0, v0, u1, v1]: [f32; 4]| -> [RotorQuad; 2] {
        let n = a.cross(b).normalize();
        let gap = n * (ROTOR_GAP / PX);
        let corner = |sa: f32, sb: f32, g: Vec3| at(centre + a * sa + b * sb + g);
        let front = RotorQuad {
            corners: [corner(-1.0, -1.0, gap), corner(1.0, -1.0, gap), corner(1.0, 1.0, gap), corner(-1.0, 1.0, gap)],
            uvs: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            normal: dir(n),
            quarter: 0,
        };
        let back = RotorQuad {
            corners: [corner(1.0, -1.0, -gap), corner(-1.0, -1.0, -gap), corner(-1.0, 1.0, -gap), corner(1.0, 1.0, -gap)],
            uvs: [[u1, v1], [u0, v1], [u0, v0], [u1, v0]],
            normal: dir(-n),
            quarter: 0,
        };
        [front, back]
    };
    let hub = Vec3::new(0.0, HUB_Y, ROTOR_ALONG);
    let mut quads = Vec::with_capacity(8);
    let blade = uv(PARKED_BLADE);
    let half_width = (PARKED_BLADE[2] - PARKED_BLADE[0]) as f32 * 0.5;
    for (root, way) in PARKED_BLADES {
        let d = Vec3::from(way).normalize();
        // Its face looks out from the rotor and a little to its own side, and
        // its pale trailing edge is on the outside.
        let side = if root[0] < 0.0 { -1.0 } else if root[0] > 0.0 { 1.0 } else { 0.0 };
        let look = Vec3::new(0.45 * side, 0.0, 1.0);
        let n = (look - d * look.dot(d)).normalize();
        // `a x d = n`: the front quad faces `n`; the texels' right is `+a`.
        let a = d.cross(n) * half_width;
        let texels = if a.x * side < 0.0 { [blade[2], blade[1], blade[0], blade[3]] } else { blade };
        let start = hub + Vec3::new(root[0], root[1], -PARKED_ROOT_BACK);
        let centre = start + d * (PARKED_LENGTH * 0.5);
        quads.extend(pair(centre, a, d * (PARKED_LENGTH * 0.5), texels));
    }
    quads.extend(pair(
        hub,
        Vec3::new(PARKED_COLLAR, 0.0, 0.0),
        Vec3::new(0.0, PARKED_COLLAR, 0.0),
        uv(COLLAR_TEXELS),
    ));
    quads.try_into().expect("eight quads")
}

/// The rotor's eight quads: each quarter of the picture once facing the way the
/// rotor looks (the first four) and once a hair behind it facing back. The back
/// shows the same picture in the same place, so from behind a player sees the
/// rotor's mirror image, as with a real one, and each side is shaded by its own
/// normal. Each quad leaves out the picture's clear margin (`turbine_art::MARGIN`).
pub fn rotor_quads(facing: Facing) -> [RotorQuad; 8] {
    use crate::turbine_art::{HUB, MARGIN, TILE};
    let (out, right) = axes(facing);
    let hub = point(facing, 0.0, HUB_Y, ROTOR_ALONG);
    let mid = HUB + 0.5;
    // Picture texel `(tx, ty)` (y down, one texel a block pixel) on the plane
    // `gap` in front of it.
    let at = |tx: f32, ty: f32, gap: f32| -> [f32; 3] {
        let (r, u) = ((tx - mid) * PX, (mid - ty) * PX);
        [hub[0] + right[0] * r + out[0] * gap, hub[1] + u, hub[2] + right[2] * r + out[2] * gap]
    };
    let back = out.map(|c| -c);
    let t = TILE as f32;
    let m = MARGIN as f32 / t;
    std::array::from_fn(|i| {
        let quarter = i % 4;
        let (ox, oy) = ((quarter % 2) as f32 * t, (quarter / 2) as f32 * t);
        // The quarter's drawn part, in its own UVs: the margin is on its outer sides.
        let (u0, u1) = if quarter % 2 == 0 { (m, 1.0) } else { (0.0, 1.0 - m) };
        let (v0, v1) = if quarter / 2 == 0 { (m, 1.0) } else { (0.0, 1.0 - m) };
        let tx = |u: f32| ox + u * t;
        let ty = |v: f32| oy + v * t;
        if i < 4 {
            RotorQuad {
                corners: [
                    at(tx(u0), ty(v1), ROTOR_GAP),
                    at(tx(u1), ty(v1), ROTOR_GAP),
                    at(tx(u1), ty(v0), ROTOR_GAP),
                    at(tx(u0), ty(v0), ROTOR_GAP),
                ],
                uvs: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
                normal: out,
                quarter,
            }
        } else {
            RotorQuad {
                corners: [
                    at(tx(u1), ty(v1), -ROTOR_GAP),
                    at(tx(u0), ty(v1), -ROTOR_GAP),
                    at(tx(u0), ty(v0), -ROTOR_GAP),
                    at(tx(u1), ty(v0), -ROTOR_GAP),
                ],
                uvs: [[u1, v1], [u0, v1], [u0, v0], [u1, v0]],
                normal: back,
                quarter,
            }
        }
    })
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
            // The mast is slim (2.25 pixels, then 1.5, across; half a pixel more
            // front to back) and centred, from the foot to the nacelle.
            for (mast, w) in boxes[1..3].iter().zip([2.25, 1.5]) {
                let out = rotor_out(f);
                let (along, across) = if out[0] != 0.0 { (0, 2) } else { (2, 0) };
                assert!((mast.max[across] - mast.min[across] - w * PX).abs() < 1e-6, "{f:?} {mast:?}");
                assert!((mast.max[along] - mast.min[along] - (w + 0.5) * PX).abs() < 1e-6, "{f:?} {mast:?}");
                assert!(((mast.max[0] + mast.min[0]) * 0.5 - 0.5).abs() < 1e-6);
                assert!(((mast.max[2] + mast.min[2]) * 0.5 - 0.5).abs() < 1e-6);
            }
            assert_eq!(boxes[1].min[1], boxes[0].max[1], "the mast stands on its foot");
            assert!(boxes[3].min[1] <= boxes[2].max[1], "the nacelle sits on the mast");
            assert!(boxes[2].max[1] - boxes[1].min[1] > 0.75, "a tall mast");
            // A short, slim nacelle: 4.5 pixels long and 2 high.
            let n = boxes[3];
            let long = (n.max[0] - n.min[0]).max(n.max[2] - n.min[2]);
            assert!((long - 4.5 * PX).abs() < 1e-5 && (n.max[1] - n.min[1] - 2.0 * PX).abs() < 1e-5, "{f:?} {n:?}");
            // The nose points the way the rotor looks.
            let nose = boxes[4];
            let middle = Vec3::new((nose.min[0] + nose.max[0]) * 0.5, 0.0, (nose.min[2] + nose.max[2]) * 0.5)
                - Vec3::new(0.5, 0.0, 0.5);
            assert!(middle.dot(Vec3::from(rotor_out(f))) > 0.15, "{f:?}");
        }
    }

    /// Where picture texel `(tx, ty)` lands on quad `q` (bilinear in its UVs).
    fn texel_on(q: &RotorQuad, tx: f32, ty: f32) -> Option<Vec3> {
        use crate::turbine_art::TILE;
        let t = TILE as f32;
        let (ox, oy) = ((q.quarter % 2) as f32 * t, (q.quarter / 2) as f32 * t);
        let (u, v) = ((tx - ox) / t, (ty - oy) / t);
        let (us, vs) = (q.uvs.map(|c| c[0]), q.uvs.map(|c| c[1]));
        let (umin, umax) = (us.iter().copied().fold(1.0, f32::min), us.iter().copied().fold(0.0, f32::max));
        let (vmin, vmax) = (vs.iter().copied().fold(1.0, f32::min), vs.iter().copied().fold(0.0, f32::max));
        if !(umin..=umax).contains(&u) || !(vmin..=vmax).contains(&v) {
            return None;
        }
        // Corners 3 and 0 hold the smaller u on the front, the larger on the back.
        let c = q.corners.map(Vec3::from);
        let (lu, ru) = (q.uvs[3][0], q.uvs[2][0]);
        let s = (u - lu) / (ru - lu);
        let top = c[3] + (c[2] - c[3]) * s;
        let bottom = c[0] + (c[1] - c[0]) * s;
        Some(top + (bottom - top) * ((v - q.uvs[3][1]) / (q.uvs[0][1] - q.uvs[3][1])))
    }

    #[test]
    fn the_rotor_is_upright_in_front_of_the_nacelle_and_round_its_nose() {
        use crate::turbine_art::{HUB, SIZE};
        for f in SIDES {
            let out = Vec3::from(rotor_out(f));
            let quads = rotor_quads(f);
            let nose = body(f)[4];
            let nose_mid = (Vec3::from(nose.min) + Vec3::from(nose.max)) * 0.5;
            for (i, q) in quads.iter().enumerate() {
                assert_eq!(q.quarter, i % 4);
                assert_eq!(Vec3::from(q.normal), if i < 4 { out } else { -out });
                // Counter-clockwise seen from its normal's side, upright and flat.
                let c = q.corners.map(Vec3::from);
                assert!((c[1] - c[0]).cross(c[2] - c[0]).dot(Vec3::from(q.normal)) > 0.0, "{f:?} {i}");
                assert!(c[3].y > c[0].y && (c[3] - c[0]).dot(Vec3::X + Vec3::Z).abs() < 1e-6);
                let centre = c.iter().copied().sum::<Vec3>() / 4.0;
                for p in c {
                    assert!((p - centre).dot(out).abs() < 0.01, "flat, facing out");
                }
                // A texel is a block pixel.
                let tall = c[3].y - c[0].y;
                let texels = (q.uvs[0][1] - q.uvs[3][1]) * 16.0;
                assert!((tall - texels * PX).abs() < 1e-5, "{f:?} {i}");
            }
            // The picture's hub sits on the nose, at the hub's height, on every quarter
            // that holds it, and each quarter meets the next without a gap.
            let hub = HUB + 0.5;
            for q in &quads[..4] {
                if let Some(p) = texel_on(q, hub, hub) {
                    assert!((p.y - HUB_Y * PX).abs() < 1e-5, "{f:?} {p:?}");
                    let off = (p - nose_mid) - out * (p - nose_mid).dot(out);
                    assert!(off.length() < 1e-4, "the hub sits on the nose: {f:?} {off:?}");
                }
            }
            for (tx, ty) in [(4.0, 16.0), (16.0, 4.0), (16.0, 28.0), (28.0, 16.0), (16.0, 16.0)] {
                let at: Vec<Vec3> = quads[..4].iter().filter_map(|q| texel_on(q, tx, ty)).collect();
                assert!(!at.is_empty(), "texel ({tx}, {ty}) is drawn");
                assert!(at.windows(2).all(|w| (w[0] - w[1]).length() < 1e-5), "the quarters meet at ({tx}, {ty})");
            }
            // The front and back show each texel at the same place.
            for (front, back) in quads[..4].iter().zip(&quads[4..]) {
                for (tx, ty) in [(5.0, 5.0), (20.0, 9.0), (12.0, 25.0), (27.0, 27.0)] {
                    if let (Some(a), Some(b)) = (texel_on(front, tx, ty), texel_on(back, tx, ty)) {
                        assert!(((a - b).length() - 2.0 * ROTOR_GAP).abs() < 1e-5);
                    }
                }
            }
            // The plane is in front of the nacelle and the nose crosses it.
            let reach = |b: Aabb| [Vec3::from(b.min), Vec3::from(b.max)].map(|p| (p - Vec3::new(0.5, 0.0, 0.5)).dot(out));
            let plane = (Vec3::from(quads[0].corners[0]) - Vec3::new(0.5, 0.0, 0.5)).dot(out);
            let [n0, n1] = reach(body(f)[3]);
            assert!(n0.max(n1) < plane);
            let [s0, s1] = reach(nose);
            assert!(s0.min(s1) < plane && plane < s0.max(s1));
            // The picture's left is a viewer's left: texel x grows along `right`.
            let a = texel_on(&quads[0], 8.0, 8.0).unwrap();
            let b = texel_on(&quads[1], 24.0, 8.0).unwrap();
            let right = out.cross(Vec3::Y) * -1.0;
            assert!((b - a).dot(right) > 0.9, "{f:?}");
            assert_eq!(SIZE, 32);
        }
    }

    #[test]
    fn the_rotor_stands_half_a_block_proud_and_clears_the_floor() {
        use crate::turbine_art::{HUB, MARGIN, SIZE};
        let mid = HUB + 0.5;
        // The quads' extent round the hub, in block units.
        let lo = (mid - MARGIN as f32) * PX;
        let hi = (SIZE as f32 - MARGIN as f32 - mid) * PX;
        assert!(HUB_Y * PX - hi > 0.03, "the lowest quad clears the floor");
        assert!(HUB_Y * PX + lo < 1.7, "the rotor stands about half a block above the cell");
        assert!(lo.max(hi) - 0.5 < 0.36, "past the sides only a little");
        // The blades are 10.5 to 11.5 pixels long: the art fills the quads.
        assert!((10.5..=12.5).contains(&(lo.min(hi) / PX)));
    }

    #[test]
    fn each_turbine_shows_its_own_rotor() {
        use crate::block;
        assert_eq!(rotor_layers(block::WINDMILL), block::TEX_TURBINE_ROTOR);
        assert_eq!(rotor_layers(block::WINDMILL_TURNING), block::TEX_TURBINE_ROTOR_TURNING);
        let all: std::collections::BTreeSet<u32> =
            block::TEX_TURBINE_ROTOR.iter().chain(&block::TEX_TURBINE_ROTOR_TURNING).copied().collect();
        assert_eq!(all.len(), 8, "eight layers of their own");
    }
    /// A rotor over a chunk's edge stays inside its chunk's culling box, so it
    /// is never culled while it is on screen (review 2, N8).
    #[test]
    fn a_rotor_at_a_chunks_edge_is_inside_its_culling_box() {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        for f in SIDES {
            for cell in [[0, 0, 0], [cs - 1, cs - 1, cs - 1], [0, cs - 1, cs - 1], [cs - 1, cs - 1, 0]] {
                let (min, max) = crate::camera::chunk_cull_box(0, 0, 0);
                for q in rotor_quads(f) {
                    for c in q.corners {
                        let p = Vec3::from(c) + Vec3::new(cell[0] as f32, cell[1] as f32, cell[2] as f32);
                        assert!(p.cmpge(min).all() && p.cmple(max).all(), "{f:?} at {cell:?}: {p:?} outside {min:?}..{max:?}");
                    }
                }
            }
        }
    }

    /// The rotor stands above its cell; under a solid block it would pass through
    /// that block, so the parked rotor is drawn instead (review 2, N8; art
    /// review 2, §3). The power rules do not look at it.
    #[test]
    fn a_roofed_turbine_parks_its_rotor_inside_its_cell() {
        use crate::block::{self, BlockRegistry};
        let top = rotor_quads(Facing::North).iter().flat_map(|q| q.corners).map(|c| c[1]).fold(0.0_f32, f32::max);
        assert!(top > 1.0, "the rotor stands above its cell ({top})");
        let registry = BlockRegistry::new();
        let count = |m: &crate::mesh::ChunkMeshes, layers: &[u32]| {
            m.cutout.vertices.iter().filter(|v| v.tex_layer & crate::mesh::CUTOUT_FLAG != 0 && layers.contains(&(v.tex_layer & 0xffff))).count()
        };
        let parked = [block::TEX_TURBINE_ROTOR_PARKED];
        for id in [block::WINDMILL, block::WINDMILL_TURNING] {
            let mut world = crate::world::World::new();
            world.set_block(5, 5, 5, id);
            let open = crate::mesh::build_chunk_meshes(0, 0, 0, &world, &registry);
            assert_eq!(count(&open, &rotor_layers(id)), 32, "in the open the rotor is drawn");
            assert_eq!(count(&open, &parked), 0, "and not the parked one");
            world.set_block(5, 6, 5, block::STONE);
            let roofed = crate::mesh::build_chunk_meshes(0, 0, 0, &world, &registry);
            assert_eq!(count(&roofed, &rotor_layers(id)), 0, "under stone the turning rotor is not drawn");
            assert_eq!(count(&roofed, &parked), 32, "under stone the parked rotor is");
            // Every parked vertex is inside the turbine's own cell.
            for v in roofed.cutout.vertices.iter().filter(|v| v.tex_layer & 0xffff == parked[0]) {
                for (k, c) in v.position.iter().enumerate() {
                    let lo = [5.0, 5.0, 5.0][k];
                    assert!((lo..=lo + 1.0).contains(c), "{id}: {:?} outside the cell", v.position);
                }
            }
            // A roof two blocks up leaves the rotor turning in the open.
            world.set_block(5, 6, 5, block::AIR);
            world.set_block(5, 7, 5, block::STONE);
            let high = crate::mesh::build_chunk_meshes(0, 0, 0, &world, &registry);
            assert_eq!(count(&high, &rotor_layers(id)), 32);
            assert_eq!(count(&high, &parked), 0);
        }
        assert!(rotor_shows(block::TORCH, &registry), "a torch on top lets the rotor show");
        // The parked rotor never turns: the blade cycler does not write its layer.
        assert!(!block::TEX_TURBINE_ROTOR_TURNING.contains(&block::TEX_TURBINE_ROTOR_PARKED));
        assert!(!block::TEX_TURBINE_ROTOR.contains(&block::TEX_TURBINE_ROTOR_PARKED));
    }

    /// The parked rotor: three blades and a collar, each a quad facing out and
    /// one back to back with it, wholly inside the cell (under the cell's top,
    /// clear of its sides), the blades' red tips low and the collar on the nose.
    #[test]
    fn the_parked_rotor_folds_down_inside_the_cell_round_the_nose() {
        use crate::turbine_art::{PARKED_BLADE, PARKED_COLLAR, TILE};
        for f in SIDES {
            let out = Vec3::from(rotor_out(f));
            let quads = parked_quads(f);
            for (i, q) in quads.iter().enumerate() {
                assert_eq!(q.quarter, 0);
                let c = q.corners.map(Vec3::from);
                let n = Vec3::from(q.normal);
                assert!((n.length() - 1.0).abs() < 1e-5);
                assert!((c[1] - c[0]).cross(c[2] - c[0]).dot(n) > 0.0, "{f:?} {i}: counter-clockwise from its normal");
                for p in c {
                    assert!((p - c[0]).dot(n).abs() < 1e-5, "{f:?} {i}: flat");
                    for k in 0..3 {
                        assert!((0.0..=1.0).contains(&p[k]), "{f:?} {i}: {p:?} outside the cell");
                    }
                    assert!(p.y < 1.0 - 0.005, "{f:?} {i}: under the block above ({})", p.y);
                }
                // Front quads look out of the rotor; their backs the other way.
                if i % 2 == 0 {
                    assert!(n.dot(out) > 0.5, "{f:?} {i}: faces out");
                    assert_eq!(quads[i + 1].normal, (-n).to_array());
                }
            }
            // The three blades: one texel a block pixel, tips (v0) below the roots.
            let t = TILE as f32;
            for q in &quads[..6] {
                let c = q.corners.map(Vec3::from);
                let long = (c[3] - c[0]).length();
                let texels = (PARKED_BLADE[3] - PARKED_BLADE[1]) as f32;
                assert!((long - texels * PX).abs() < 1e-4, "{f:?}: {long}");
                assert!((q.uvs[0][1] - q.uvs[3][1]) * t - texels < 1e-4);
                assert!(c[3].y < c[0].y - 8.0 * PX, "{f:?}: the tip hangs low");
            }
            // The collar sits on the nose, at the hub's height, square to the rotor's look.
            let nose = body(f)[4];
            let nose_mid = (Vec3::from(nose.min) + Vec3::from(nose.max)) * 0.5;
            let collar = quads[6].corners.map(Vec3::from);
            let mid = collar.iter().copied().sum::<Vec3>() / 4.0;
            assert!((mid.y - HUB_Y * PX).abs() < 1e-5);
            let off = (mid - nose_mid) - out * (mid - nose_mid).dot(out);
            assert!(off.length() < 1e-4, "{f:?}: the collar sits on the nose");
            assert_eq!(quads[6].uvs[3], [PARKED_COLLAR[0] as f32 / t, PARKED_COLLAR[1] as f32 / t]);
            // The blades fan out to either side and sweep back, clear of the mast.
            let tip = |q: &RotorQuad| (Vec3::from(q.corners[2]) + Vec3::from(q.corners[3])) * 0.5;
            let right = out.cross(Vec3::Y) * -1.0;
            let centre = Vec3::new(0.5, 0.0, 0.5);
            let (t0, t1, t2) = (tip(&quads[0]) - centre, tip(&quads[2]) - centre, tip(&quads[4]) - centre);
            assert!(t0.dot(right).abs() < 1e-4, "{f:?}: the middle blade hangs straight");
            assert!(t1.dot(right) < -3.0 * PX && t2.dot(right) > 3.0 * PX, "{f:?}: the outer blades splay");
            assert!(t1.dot(out) < 0.0 && t2.dot(out) < 0.0, "{f:?}: and sweep back");
            assert!(t0.dot(out) > 1.375 * PX, "{f:?}: the middle blade is in front of the mast");
        }
    }
}
