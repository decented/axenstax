//! The Trials gallery's little block dioramas: the pure side. A trial's
//! `card_art` is either one item name or a short list of blocks on a small
//! integer grid; this module holds that data shape, the isometric projection,
//! the painter's-order sort and the fit-to-card maths. No drawing and no block
//! registry here, so all of it is unit-tested; `trials_diorama_ui` paints it.
//!
//! The view: x grows to the lower right, z to the lower left, y is up. A cube
//! shows its top, its +z face (left on screen) and its +x face (right).
//!
//! Over the blocks a card may carry an illustration layer (UI only, never
//! built on the island): figures (`figure`: an animal drawn from its own
//! model), the game's item pictures and a few drawn marks (`extras`). Each
//! trial's whole picture is authored in `scenes`.

pub mod extras;
pub mod figure;
pub mod scenes;

use serde::{Deserialize, Serialize};

/// Most blocks one diorama may hold (`trials_lint` enforces it on bundled trials).
pub const MAX_DIORAMA_BLOCKS: usize = 8;

/// Grid coordinates stay in `-MAX_COORD..=MAX_COORD`, so a card stays one small scene.
pub const MAX_COORD: i32 = 6;

/// One block of a diorama: a `/give`-style block name and its grid cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DioramaBlock {
    pub block: String,
    /// `[x, y, z]`: x to the lower right, z to the lower left, y up.
    pub at: [i32; 3],
}

/// A trial's `card_art`: the original single name, or a diorama.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CardArtDef {
    /// `"furnace"`: one item or block (a block is drawn as a lone cube).
    Name(String),
    /// `[{ "block": "furnace", "at": [0, 0, 0] }, ...]`
    Diorama(Vec<DioramaBlock>),
}

/// How one block is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A full cube: top, left and right faces.
    Cube,
    /// A cut-out sprite (crops, torches, doors) standing in its cell.
    Sprite,
    /// A flat tile lying on the cell floor (rails, plates).
    Flat,
    /// A liquid: a cube drawn bright, with no side shading, a little see-through.
    Fluid,
    /// The Wind Turbine: its whole front-on picture (`side`, mast, foot and
    /// rotor; `turbine_art::item_sprite`), standing in its cell, the rotor above.
    Turbine,
    /// A shaped block (a fence post, a gate, a door, a lever, a slab...) drawn
    /// as the boxes the world draws it with (`block_shape::render_cuboids`).
    Boxes { shape: crate::block_shape::BlockShape, meta: u8 },
    /// An animal or person standing in the scene (`figure`).
    Figure(figure::Figure),
    /// An item's inventory picture (`extras::ItemArt`).
    Item(extras::ItemArt),
    /// A small drawn mark (`extras::Mark`).
    Mark(extras::Mark),
}

/// A diorama block resolved to what the painter needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cube {
    pub pos: [i32; 3],
    pub top: u32,
    pub side: u32,
    pub shape: Shape,
}

/// Face shading: top full, left (+z) 86%, right (+x) 74%. Light enough that
/// the Cider Hill tiles keep their colour on every face.
pub const SHADE_TOP: u8 = 255;
pub const SHADE_LEFT: u8 = 220;
pub const SHADE_RIGHT: u8 = 188;

/// Cube height against its half-width (the top diamond is `1.0` tall, `2.0` wide).
pub const CUBE_H: f32 = 1.0;

/// Screen position (unit scale: a cube is 2 wide) of a grid point. Larger
/// `x + z` is nearer the viewer (lower on screen).
pub fn project(x: f32, y: f32, z: f32) -> [f32; 2] {
    [x - z, (x + z) * 0.5 - y * CUBE_H]
}

/// A block's or extra's paint-order key, in sixteenths: its centre's nearness
/// to the viewer (`x + y + z`), then its height, then x. For whole blocks this
/// is the old cell order (far cells first, lower before higher).
pub fn depth_key(c: &Cube) -> (i32, i32, i32) {
    let cell = |p: [i32; 3]| ((p[0] + p[1] + p[2]) * 16 + 24, p[1] * 16 + 8, p[0] * 16 + 8);
    let point = |a: [i16; 3], order: i16| {
        let [x, y, z] = a.map(i32::from);
        (x + y + z + i32::from(order), y, x)
    };
    match c.shape {
        // A figure stands on its foot: count from the middle of its body.
        Shape::Figure(f) => {
            let (d, y, x) = point(f.at, f.order);
            (d + 8, y, x)
        }
        Shape::Item(i) => point(i.at, i.order),
        Shape::Mark(m) => point(m.at, m.order),
        _ => cell(c.pos),
    }
}

/// Back-to-front painter's order: far first, then lower before higher.
/// Cubes with equal depth never overlap on screen, so ties are harmless.
pub fn sort_back_to_front(cubes: &mut [Cube]) {
    cubes.sort_by_key(depth_key);
}

/// Width of a sprite on screen, in the same unit scale.
pub const SPRITE_W: f32 = 1.0;
/// Height of a sprite on screen.
pub const SPRITE_H: f32 = 1.1;
/// How far a flat tile sits above its cell floor.
pub const FLAT_LIFT: f32 = 0.04;
/// The Wind Turbine's whole picture's side on screen (unit scale): it stands
/// about 1.6 blocks tall, its rotor above the cell (`turbine_shape`).
pub const TURBINE_SPRITE: f32 = 1.7;

/// A block's screen bounds `[min_x, min_y, max_x, max_y]` (unit scale), or
/// `None` for a soft mark that may spill past the picture's edge (a glow).
pub fn element_bounds(c: &Cube) -> Option<[f32; 4]> {
    match c.shape {
        Shape::Figure(f) => Some(figure::bounds(&f)),
        Shape::Item(i) => Some(extras::item_bounds(&i)),
        Shape::Mark(m) => extras::mark_bounds(&m),
        _ => Some(cube_bounds(c)),
    }
}

/// A block's screen bounds `[min_x, min_y, max_x, max_y]` (unit scale). A
/// shaped block counts its whole cell; extras count their own reach.
pub fn cube_bounds(c: &Cube) -> [f32; 4] {
    let (x, y, z) = (c.pos[0] as f32, c.pos[1] as f32, c.pos[2] as f32);
    match c.shape {
        Shape::Figure(_) | Shape::Item(_) | Shape::Mark(_) => {
            element_bounds(c).unwrap_or_else(|| {
                let p = project(x + 0.5, y + 0.5, z + 0.5);
                [p[0], p[1], p[0], p[1]]
            })
        }
        // A shaped block reaches only as far as its own boxes (a slab is half
        // a cube high, a plate hardly anything).
        Shape::Boxes { shape, meta } => {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for aabb in crate::block_shape::render_cuboids(shape, meta) {
                for face in box_faces(c.pos, aabb.min, aabb.max) {
                    for p in face {
                        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
                    }
                }
            }
            if b[0] > b[2] {
                let p = project(x + 0.5, y, z + 0.5);
                return [p[0], p[1], p[0], p[1]];
            }
            b
        }
        Shape::Cube | Shape::Fluid => [
            x - z - 1.0,
            (x + z) * 0.5 - (y + 1.0) * CUBE_H,
            x - z + 1.0,
            (x + z + 2.0) * 0.5 - y * CUBE_H,
        ],
        Shape::Flat => [
            x - z - 1.0,
            (x + z) * 0.5 - (y + FLAT_LIFT) * CUBE_H,
            x - z + 1.0,
            (x + z + 2.0) * 0.5 - (y + FLAT_LIFT) * CUBE_H,
        ],
        Shape::Sprite => {
            let [bx, by] = project(x + 0.5, y, z + 0.5);
            [bx - SPRITE_W / 2.0, by - SPRITE_H, bx + SPRITE_W / 2.0, by]
        }
        Shape::Turbine => {
            let [bx, by] = project(x + 0.5, y, z + 0.5);
            [bx - TURBINE_SPRITE / 2.0, by - TURBINE_SPRITE, bx + TURBINE_SPRITE / 2.0, by]
        }
    }
}

/// The union of every block's screen bounds, or `None` for an empty diorama.
pub fn scene_bounds(cubes: &[Cube]) -> Option<[f32; 4]> {
    cubes.iter().filter_map(element_bounds).reduce(|a, b| {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
    })
}

/// Where the scene lands in a box: the scale (pixels per unit) and the screen
/// point that unit-scale `(0, 0)` maps to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f32,
    pub origin: [f32; 2],
}

/// Fit `bounds` into a box of `avail` pixels (width, height) whose centre is
/// `centre`, leaving `margin` (0..0.5) of each side empty, centred, and never
/// scaled past `max_scale` (so a lone cube is not blown up to fill a hero).
pub fn fit(bounds: [f32; 4], centre: [f32; 2], avail: [f32; 2], margin: f32, max_scale: f32) -> Fit {
    let bw = (bounds[2] - bounds[0]).max(1e-3);
    let bh = (bounds[3] - bounds[1]).max(1e-3);
    let keep = 1.0 - 2.0 * margin.clamp(0.0, 0.45);
    let scale = (avail[0] * keep / bw).min(avail[1] * keep / bh).min(max_scale).max(0.0);
    let cx = (bounds[0] + bounds[2]) * 0.5;
    let cy = (bounds[1] + bounds[3]) * 0.5;
    Fit { scale, origin: [centre[0] - cx * scale, centre[1] - cy * scale] }
}

/// The clear border, in pixels, every picture keeps round its scene.
pub const MARGIN_PX: f32 = 6.0;

/// Fit a whole scene into the box at `min` of `size` pixels: centred, at
/// least [`MARGIN_PX`] clear on every side, and never scaled past
/// `max_scale_per_height` of the box's height per unit. `None` for an empty
/// scene.
pub fn fit_scene(cubes: &[Cube], min: [f32; 2], size: [f32; 2], max_scale_per_height: f32) -> Option<Fit> {
    let bounds = scene_bounds(cubes)?;
    let margin = (MARGIN_PX / size[0].min(size[1]).max(1.0)).max(0.05);
    let centre = [min[0] + size[0] * 0.5, min[1] + size[1] * 0.5];
    Some(fit(bounds, centre, size, margin, size[1] * max_scale_per_height))
}

impl Fit {
    /// A unit-scale point on screen.
    pub fn at(&self, p: [f32; 2]) -> [f32; 2] {
        [self.origin[0] + p[0] * self.scale, self.origin[1] + p[1] * self.scale]
    }
}

/// The four corners of each visible face of a cube at `pos`, in unit-scale
/// screen space, with the texture corner (u, v) each one takes. Order: top,
/// left (+z), right (+x). Each face is `[(x, y, u, v); 4]`, wound the same way.
pub fn cube_faces(pos: [i32; 3]) -> [[[f32; 4]; 4]; 3] {
    box_faces(pos, [0.0; 3], [1.0; 3])
}

/// The visible faces of the box `min..max` (block-local, `[0, 1]` each way)
/// in the cell at `pos`, as [`cube_faces`]. Each face shows the window of the
/// tile under it, as the world's mesher textures a shaped block's boxes (a
/// fence post shows the middle strip of the plank tile).
pub fn box_faces(pos: [i32; 3], min: [f32; 3], max: [f32; 3]) -> [[[f32; 4]; 4]; 3] {
    let (x, y, z) = (pos[0] as f32, pos[1] as f32, pos[2] as f32);
    let p = |lx: f32, ly: f32, lz: f32, u: f32, v: f32| {
        let s = project(x + lx, y + ly, z + lz);
        [s[0], s[1], u, v]
    };
    let ([x0, y0, z0], [x1, y1, z1]) = (min, max);
    let top = [
        p(x0, y1, z0, x0, z0),
        p(x1, y1, z0, x1, z0),
        p(x1, y1, z1, x1, z1),
        p(x0, y1, z1, x0, z1),
    ];
    let left = [
        p(x0, y1, z1, x0, 1.0 - y1),
        p(x1, y1, z1, x1, 1.0 - y1),
        p(x1, y0, z1, x1, 1.0 - y0),
        p(x0, y0, z1, x0, 1.0 - y0),
    ];
    let right = [
        p(x1, y1, z1, 1.0 - z1, 1.0 - y1),
        p(x1, y1, z0, 1.0 - z0, 1.0 - y1),
        p(x1, y0, z0, 1.0 - z0, 1.0 - y0),
        p(x1, y0, z1, 1.0 - z1, 1.0 - y0),
    ];
    [top, left, right]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(x: i32, y: i32, z: i32) -> Cube {
        Cube { pos: [x, y, z], top: 0, side: 0, shape: Shape::Cube }
    }

    #[test]
    fn card_art_parses_the_single_name_form() {
        let a: CardArtDef = serde_json::from_str("\"furnace\"").unwrap();
        assert_eq!(a, CardArtDef::Name("furnace".to_string()));
    }

    #[test]
    fn card_art_parses_the_diorama_form() {
        let a: CardArtDef = serde_json::from_str(
            r#"[{"block":"furnace","at":[0,1,0]},{ "block": "stone", "at": [0, 0, -1] }]"#,
        )
        .unwrap();
        assert_eq!(
            a,
            CardArtDef::Diorama(vec![
                DioramaBlock { block: "furnace".into(), at: [0, 1, 0] },
                DioramaBlock { block: "stone".into(), at: [0, 0, -1] },
            ])
        );
    }

    #[test]
    fn card_art_rejects_a_malformed_diorama() {
        assert!(serde_json::from_str::<CardArtDef>(r#"[{"block":"stone"}]"#).is_err());
        assert!(serde_json::from_str::<CardArtDef>(r#"[{"block":"stone","at":[1,2]}]"#).is_err());
        assert!(serde_json::from_str::<CardArtDef>("7").is_err());
    }

    #[test]
    fn card_art_round_trips_in_both_forms() {
        for src in ["\"bone\"", r#"[{"block":"hay_bale","at":[1,0,2]}]"#] {
            let a: CardArtDef = serde_json::from_str(src).unwrap();
            let back: CardArtDef = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
            assert_eq!(a, back);
        }
    }

    #[test]
    fn nearer_cells_are_lower_on_screen() {
        let a = project(0.0, 0.0, 0.0);
        assert!(project(1.0, 0.0, 0.0)[1] > a[1]);
        assert!(project(0.0, 0.0, 1.0)[1] > a[1]);
        assert!(project(0.0, 1.0, 0.0)[1] < a[1]);
        // x runs right, z runs left.
        assert!(project(1.0, 0.0, 0.0)[0] > a[0]);
        assert!(project(0.0, 0.0, 1.0)[0] < a[0]);
    }

    #[test]
    fn sort_paints_far_and_low_first() {
        let mut v = vec![cube(1, 1, 1), cube(0, 0, 0), cube(1, 0, 0), cube(0, 1, 0), cube(2, 0, 2)];
        sort_back_to_front(&mut v);
        let depth: Vec<i32> = v.iter().map(|c| c.pos[0] + c.pos[1] + c.pos[2]).collect();
        assert!(depth.windows(2).all(|w| w[0] <= w[1]), "{depth:?}");
        assert_eq!(v[0].pos, [0, 0, 0]);
        assert_eq!(v.last().unwrap().pos, [2, 0, 2]);
    }

    #[test]
    fn sort_puts_a_block_on_top_after_the_block_it_sits_on() {
        let mut v = vec![cube(0, 1, 0), cube(0, 0, 0)];
        sort_back_to_front(&mut v);
        assert_eq!(v[0].pos, [0, 0, 0]);
        assert_eq!(v[1].pos, [0, 1, 0]);
    }

    #[test]
    fn a_lone_cube_is_two_wide_and_two_tall() {
        let b = scene_bounds(&[cube(0, 0, 0)]).unwrap();
        assert_eq!(b, [-1.0, -1.0, 1.0, 1.0]);
    }

    #[test]
    fn bounds_cover_every_block_and_an_empty_scene_has_none() {
        assert_eq!(scene_bounds(&[]), None);
        let b = scene_bounds(&[cube(0, 0, 0), cube(3, 2, 0)]).unwrap();
        assert_eq!((b[1], b[2]), (-1.5, 4.0), "{b:?}");
        for c in [cube(0, 0, 0), cube(3, 2, 0)] {
            let cb = cube_bounds(&c);
            assert!(b[0] <= cb[0] && b[1] <= cb[1] && b[2] >= cb[2] && b[3] >= cb[3]);
        }
    }

    #[test]
    fn fit_centres_the_scene_and_fills_the_tighter_axis() {
        let b = [-1.0, -1.0, 1.0, 1.0];
        // A wide box: the height limits the scale.
        let f = fit(b, [100.0, 50.0], [200.0, 100.0], 0.0, 1000.0);
        assert_eq!(f.scale, 50.0);
        assert_eq!(f.at([0.0, 0.0]), [100.0, 50.0]);
        // A tall box: the width limits it.
        let f = fit(b, [0.0, 0.0], [40.0, 400.0], 0.0, 1000.0);
        assert_eq!(f.scale, 20.0);
    }

    #[test]
    fn fit_keeps_a_margin_and_honours_the_scale_cap() {
        let b = [-1.0, -1.0, 1.0, 1.0];
        let f = fit(b, [0.0, 0.0], [100.0, 100.0], 0.1, 1000.0);
        assert!((f.scale - 40.0).abs() < 1e-4, "{}", f.scale);
        let f = fit(b, [0.0, 0.0], [100.0, 100.0], 0.0, 12.0);
        assert_eq!(f.scale, 12.0);
    }

    #[test]
    fn fit_centres_an_off_origin_scene() {
        let b = [2.0, 4.0, 6.0, 8.0];
        let f = fit(b, [10.0, 10.0], [100.0, 100.0], 0.0, 1000.0);
        let c = f.at([4.0, 6.0]);
        assert!((c[0] - 10.0).abs() < 1e-3 && (c[1] - 10.0).abs() < 1e-3, "{c:?}");
    }

    #[test]
    fn cube_faces_share_the_front_corner_and_use_the_full_texture() {
        let [top, left, right] = cube_faces([0, 0, 0]);
        // The near top corner is shared by all three faces.
        assert_eq!(top[2][..2], left[1][..2]);
        assert_eq!(top[2][..2], right[0][..2]);
        // The left and right faces share the near vertical edge.
        assert_eq!(left[1][..2], right[0][..2]);
        assert_eq!(left[2][..2], right[3][..2]);
        for face in [top, left, right] {
            let us: Vec<f32> = face.iter().map(|v| v[2]).collect();
            let vs: Vec<f32> = face.iter().map(|v| v[3]).collect();
            assert!(us.contains(&0.0) && us.contains(&1.0) && vs.contains(&0.0) && vs.contains(&1.0));
        }
    }

    #[test]
    fn shading_orders_top_over_left_over_right() {
        assert!(SHADE_TOP > SHADE_LEFT && SHADE_LEFT > SHADE_RIGHT);
    }
}
