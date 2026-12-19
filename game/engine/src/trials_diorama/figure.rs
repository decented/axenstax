//! A Trials card's figures: an animal or person drawn from the very boxes the
//! world renders it with (`entity_model::mob_model`, each face its own texture
//! layer), stood on the diorama, turned, and split into the faces the
//! isometric painter shows. Pure maths (no drawing), so it is unit-tested;
//! `trials_diorama_ui` paints the faces.

use super::{project, SHADE_LEFT, SHADE_RIGHT, SHADE_TOP};
use crate::mob::MobType;
use glam::Vec3;

/// What a figure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureKind {
    /// A mob, drawn with its own model and coat.
    Mob(MobType),
    /// A plain person-shaped mannequin, half painted coral and half turquoise
    /// (the wardrobe's paint, before the player picks a look).
    Mannequin,
}

/// A figure placed in a diorama.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    pub kind: FigureKind,
    /// Its foot, in sixteenths of a block (`[x, y, z]`, the diorama's axes).
    pub at: [i16; 3],
    /// Which way its face looks, in degrees: 0 toward the lower left of the
    /// card (+z), 90 toward the lower right (+x), 45 straight out of the card.
    pub face: i16,
    /// Its size, in percent of the world's.
    pub scale: u16,
    /// Sixteenths added to its paint-order depth (to settle a close call).
    pub order: i16,
}

/// How one face is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceFill {
    /// A texture layer (the block atlas), the same one the world draws.
    Layer(u32),
    /// A flat colour (the mannequin's paint).
    Colour([u8; 3]),
}

/// One visible face of a figure, in unit-scale screen space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FigureFace {
    /// `[x, y, u, v]` corners: top left, top right, bottom right, bottom left
    /// of the face as seen from outside it.
    pub corners: [[f32; 4]; 4],
    pub fill: FaceFill,
    /// The light the face catches (255 = full).
    pub shade: u8,
    /// Nearness to the viewer, for back-to-front order.
    pub depth: f32,
}

/// A box of a figure, in model space (foot at the origin, front toward -z).
struct PartBox {
    origin: Vec3,
    size: Vec3,
    /// `[+x, -x, +y, -y, +z, -z]`, as `entity_model::ModelPart::tex_faces`.
    fill: [FaceFill; 6],
}

const WOOD: [u8; 3] = [0xc9, 0xa5, 0x7a];
const CORAL: [u8; 3] = [0xe5, 0x72, 0x5a];
const TURQUOISE: [u8; 3] = [0x4b, 0xbc, 0xb7];

fn painted(origin: [f32; 3], size: [f32; 3], c: [u8; 3]) -> PartBox {
    PartBox { origin: Vec3::from(origin), size: Vec3::from(size), fill: [FaceFill::Colour(c); 6] }
}

/// The mannequin: the player's proportions (a 0.5 head, a 0.75 body, 0.25
/// limbs), its left half coral and its right half turquoise.
fn mannequin() -> Vec<PartBox> {
    vec![
        painted([0.0, 1.75, 0.0], [0.5, 0.5, 0.5], WOOD),
        painted([-0.125, 1.125, 0.0], [0.25, 0.75, 0.25], CORAL),
        painted([0.125, 1.125, 0.0], [0.25, 0.75, 0.25], TURQUOISE),
        painted([-0.375, 1.125, 0.0], [0.25, 0.75, 0.25], CORAL),
        painted([0.375, 1.125, 0.0], [0.25, 0.75, 0.25], TURQUOISE),
        painted([-0.125, 0.375, 0.0], [0.25, 0.75, 0.25], CORAL),
        painted([0.125, 0.375, 0.0], [0.25, 0.75, 0.25], TURQUOISE),
        // A small stand under its feet, so it reads as a mannequin.
        painted([0.0, -0.03, 0.0], [0.7, 0.06, 0.45], [0x7a, 0x55, 0x3a]),
    ]
}

fn parts(kind: FigureKind) -> Vec<PartBox> {
    match kind {
        FigureKind::Mannequin => mannequin(),
        FigureKind::Mob(mob) => crate::entity_model::mob_model(mob)
            .iter()
            .map(|p| PartBox { origin: p.origin, size: p.size, fill: p.tex_faces.map(FaceFill::Layer) })
            .collect(),
    }
}

/// The four corners (top left, top right, bottom right, bottom left, as seen
/// from outside) and outward normal of face `i` (`[+x, -x, +y, -y, +z, -z]`)
/// of a box with half extents `h`, centred on the origin.
fn face_corners(i: usize, h: Vec3) -> ([Vec3; 4], Vec3) {
    let v = Vec3::new;
    match i {
        0 => ([v(h.x, h.y, h.z), v(h.x, h.y, -h.z), v(h.x, -h.y, -h.z), v(h.x, -h.y, h.z)], Vec3::X),
        1 => ([v(-h.x, h.y, -h.z), v(-h.x, h.y, h.z), v(-h.x, -h.y, h.z), v(-h.x, -h.y, -h.z)], -Vec3::X),
        2 => ([v(-h.x, h.y, -h.z), v(h.x, h.y, -h.z), v(h.x, h.y, h.z), v(-h.x, h.y, h.z)], Vec3::Y),
        3 => ([v(-h.x, -h.y, h.z), v(h.x, -h.y, h.z), v(h.x, -h.y, -h.z), v(-h.x, -h.y, -h.z)], -Vec3::Y),
        4 => ([v(-h.x, h.y, h.z), v(h.x, h.y, h.z), v(h.x, -h.y, h.z), v(-h.x, -h.y, h.z)], Vec3::Z),
        _ => ([v(h.x, h.y, -h.z), v(-h.x, h.y, -h.z), v(-h.x, -h.y, -h.z), v(h.x, -h.y, -h.z)], -Vec3::Z),
    }
}

/// The light a face with outward normal `n` catches: the same three levels
/// as a cube's faces, blended for a face turned between them.
pub fn face_shade(n: Vec3) -> u8 {
    if n.y > 0.5 {
        return SHADE_TOP;
    }
    let (x, z) = (n.x.max(0.0), n.z.max(0.0));
    let t = if x + z > 1e-4 { z / (x + z) } else { 0.5 };
    (SHADE_RIGHT as f32 + (SHADE_LEFT as f32 - SHADE_RIGHT as f32) * t).round() as u8
}

/// The view looks down `-VIEW`: a face is seen when its normal points along it.
const VIEW: Vec3 = Vec3::new(1.0, 1.0, 1.0);

/// Every face of `f` the viewer sees, back to front, in unit-scale screen space.
pub fn faces(f: &Figure) -> Vec<FigureFace> {
    let s = f.scale as f32 / 100.0;
    let foot = Vec3::new(f.at[0] as f32, f.at[1] as f32, f.at[2] as f32) / 16.0;
    // Turn the model (front -z) so its front looks along (sin face, 0, cos face).
    let a = (f.face as f32 + 180.0).to_radians();
    let (sin, cos) = a.sin_cos();
    let turn = |p: Vec3| Vec3::new(p.x * cos + p.z * sin, p.y, -p.x * sin + p.z * cos);
    let mut out = Vec::new();
    for part in parts(f.kind) {
        let h = part.size * 0.5;
        for i in [0, 1, 2, 4, 5] {
            let (corners, normal) = face_corners(i, h);
            let n = turn(normal);
            if n.dot(VIEW) <= 1e-3 {
                continue;
            }
            let world = corners.map(|c| foot + turn(part.origin + c) * s);
            let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let mut screen = [[0.0; 4]; 4];
            for (k, w) in world.iter().enumerate() {
                let p = project(w.x, w.y, w.z);
                screen[k] = [p[0], p[1], uv[k][0], uv[k][1]];
            }
            let centre = (world[0] + world[2]) * 0.5;
            out.push(FigureFace { corners: screen, fill: part.fill[i], shade: face_shade(n), depth: centre.dot(VIEW) });
        }
    }
    out.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    out
}

/// A figure's screen bounds `[min_x, min_y, max_x, max_y]` (unit scale).
pub fn bounds(f: &Figure) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for face in faces(f) {
        for c in face.corners {
            b = [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0]), b[3].max(c[1])];
        }
    }
    if b[0] > b[2] {
        let p = project(f.at[0] as f32 / 16.0, f.at[1] as f32 / 16.0, f.at[2] as f32 / 16.0);
        return [p[0], p[1], p[0], p[1]];
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wolf(face: i16) -> Figure {
        Figure { kind: FigureKind::Mob(MobType::Wolf), at: [8, 16, 8], face, scale: 100, order: 0 }
    }

    #[test]
    fn every_drawn_mob_has_faces_and_shows_no_underside() {
        for mob in [MobType::Wolf, MobType::Horse, MobType::Cow, MobType::Sheep, MobType::Parrot, MobType::Blimp] {
            let f = Figure { kind: FigureKind::Mob(mob), at: [0, 0, 0], face: 20, scale: 100, order: 0 };
            let faces = faces(&f);
            assert!(!faces.is_empty(), "{mob:?}");
            assert!(faces.iter().all(|x| x.shade >= SHADE_RIGHT), "{mob:?}");
        }
    }

    #[test]
    fn faces_come_back_to_front() {
        let f = faces(&wolf(30));
        assert!(f.windows(2).all(|w| w[0].depth <= w[1].depth));
    }

    #[test]
    fn a_figure_turned_toward_the_viewer_shows_its_front() {
        // The wolf's head front (its -z face) is drawn when it looks out of the
        // card. Other faces may share its tile, so count them.
        let head_front = |face: i16| {
            let layer = crate::entity_model::mob_model(MobType::Wolf)[1].tex_faces[5];
            faces(&wolf(face)).iter().filter(|x| x.fill == FaceFill::Layer(layer)).count()
        };
        assert!(head_front(30) > head_front(225), "a wolf looking into the card shows its back");
    }

    #[test]
    fn scale_grows_the_bounds_about_the_foot() {
        let small = bounds(&wolf(30));
        let big = bounds(&Figure { scale: 200, ..wolf(30) });
        assert!(big[2] - big[0] > 1.9 * (small[2] - small[0]));
        // The foot stays put: both stand on the same point.
        let foot = project(0.5, 1.0, 0.5);
        assert!(small[3] >= foot[1] - 0.2 && big[3] >= foot[1] - 0.2);
    }

    #[test]
    fn the_mannequin_is_two_coloured() {
        let f = Figure { kind: FigureKind::Mannequin, at: [0, 0, 0], face: 45, scale: 100, order: 0 };
        let fills: Vec<FaceFill> = faces(&f).iter().map(|x| x.fill).collect();
        assert!(fills.contains(&FaceFill::Colour(CORAL)) && fills.contains(&FaceFill::Colour(TURQUOISE)));
    }

    #[test]
    fn side_faces_shade_between_left_and_right() {
        assert_eq!(face_shade(Vec3::Y), SHADE_TOP);
        assert_eq!(face_shade(Vec3::Z), SHADE_LEFT);
        assert_eq!(face_shade(Vec3::X), SHADE_RIGHT);
        let mid = face_shade(Vec3::new(1.0, 0.0, 1.0).normalize());
        assert!(mid > SHADE_RIGHT && mid < SHADE_LEFT);
    }
}
