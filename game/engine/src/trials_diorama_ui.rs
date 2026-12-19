//! Paints a Trials card's picture: a soft vertical gradient in the shelf
//! colour, a faint cool ground shadow, and the diorama's blocks as isometric
//! cubes (egui meshes of textured triangles, nearest-sampled like the block
//! icons, the same Cider Hill tiles the world draws), shaped blocks as their own
//! boxes, and the scene's illustration layer (`extras`: figures, item pictures
//! and marks). The pure maths (projection, sort, fit) lives in `trials_diorama`.

mod extras;

use crate::trials_diorama::{
    box_faces, cube_bounds, cube_faces, fit_scene, project, scene_bounds, Cube, Fit, Shape as CubeShape, CUBE_H,
    FLAT_LIFT, SHADE_LEFT, SHADE_RIGHT, SHADE_TOP, SPRITE_H, SPRITE_W, TURBINE_SPRITE,
};
use egui::epaint::Vertex;
use egui::{Color32, Mesh, Painter, Pos2, Rect, TextureId, Vec2};

/// Linear blend of two colours (opaque).
pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// A rounded rectangle filled with a top-to-bottom gradient, as one triangle
/// fan (every vertex's colour is a linear function of its height, so the fan
/// shades smoothly). `radii` runs nw, ne, se, sw.
pub(crate) fn gradient_mesh(rect: Rect, radii: [f32; 4], top: Color32, bottom: Color32) -> Mesh {
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut outline: Vec<Pos2> = Vec::new();
    // (corner centre, start angle) for nw, ne, se, sw.
    let corners = [
        (Pos2::new(rect.min.x + radii[0], rect.min.y + radii[0]), PI, radii[0]),
        (Pos2::new(rect.max.x - radii[1], rect.min.y + radii[1]), 1.5 * PI, radii[1]),
        (Pos2::new(rect.max.x - radii[2], rect.max.y - radii[2]), 0.0, radii[2]),
        (Pos2::new(rect.min.x + radii[3], rect.max.y - radii[3]), FRAC_PI_2, radii[3]),
    ];
    for (c, start, r) in corners {
        if r <= 0.0 {
            outline.push(c);
            continue;
        }
        const STEPS: usize = 6;
        for i in 0..=STEPS {
            let a = start + FRAC_PI_2 * (i as f32 / STEPS as f32);
            outline.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    let h = rect.height().max(1e-3);
    let colour_at = |y: f32| lerp_color(top, bottom, (y - rect.min.y) / h);
    let mut mesh = Mesh::default();
    let centre = rect.center();
    mesh.vertices.push(Vertex { pos: centre, uv: egui::epaint::WHITE_UV, color: colour_at(centre.y) });
    for p in &outline {
        mesh.vertices.push(Vertex { pos: *p, uv: egui::epaint::WHITE_UV, color: colour_at(p.y) });
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.indices.extend([0, 1 + i, 1 + (i + 1) % n]);
    }
    mesh
}

/// The card's backdrop: the gradient, `top` lighter than `bottom`.
pub(crate) fn paint_backdrop(painter: &Painter, rect: Rect, radii: [f32; 4], top: Color32, bottom: Color32) {
    painter.add(egui::Shape::mesh(gradient_mesh(rect, radii, top, bottom)));
}

/// One textured quad (corners `[x, y, u, v]` in screen pixels) as a mesh.
pub(crate) fn quad(tex: TextureId, corners: [[f32; 4]; 4], tint: Color32) -> egui::Shape {
    let mut mesh = Mesh::with_texture(tex);
    for c in corners {
        mesh.vertices.push(Vertex { pos: Pos2::new(c[0], c[1]), uv: Pos2::new(c[2], c[3]), color: tint });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    egui::Shape::mesh(mesh)
}

/// One flat-coloured quad (corners `[x, y, ..]` in screen pixels).
pub(crate) fn flat_quad(corners: [[f32; 4]; 4], colour: Color32) -> egui::Shape {
    let mut mesh = Mesh::default();
    for c in corners {
        mesh.vertices.push(Vertex { pos: Pos2::new(c[0], c[1]), uv: egui::epaint::WHITE_UV, color: colour });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    egui::Shape::mesh(mesh)
}

pub(crate) fn scaled(f: &Fit, corners: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    corners.map(|c| {
        let p = f.at([c[0], c[1]]);
        [p[0], p[1], c[2], c[3]]
    })
}

fn line(painter: &Painter, a: [f32; 4], b: [f32; 4], colour: Color32) {
    painter.line_segment([Pos2::new(a[0], a[1]), Pos2::new(b[0], b[1])], egui::Stroke::new(1.0_f32, colour));
}

/// The warm light that rims a block's top from the upper left, and the soft
/// seam under its sides: dark textures (coal, a furnace) still read against the
/// backdrop, and every block catches the same sun.
fn rim(painter: &Painter, top: &[[f32; 4]; 4], left: &[[f32; 4]; 4], right: &[[f32; 4]; 4]) {
    // Top corners: 0 far, 1 right, 2 near, 3 left. The two far edges catch the light.
    line(painter, top[3], top[0], Color32::from_rgba_unmultiplied(0xff, 0xf0, 0xc9, 120));
    line(painter, top[0], top[1], Color32::from_rgba_unmultiplied(0xff, 0xf0, 0xc9, 60));
    for face in [left, right] {
        line(painter, face[3], face[2], Color32::from_black_alpha(46));
    }
    line(painter, left[1], left[2], Color32::from_black_alpha(38));
}

/// The tint a face with `shade` takes (`fluid`: bright, a little see-through).
fn face_tint(shade: u8, fluid: bool) -> Color32 {
    if fluid {
        let (g, a) = (shade as u16 * 85 / 100 + 25, 235u16);
        let p = (g * a / 255) as u8;
        Color32::from_rgba_premultiplied(p, p, p, a as u8)
    } else {
        Color32::from_gray(shade)
    }
}

/// A sprite or picture standing upright on its cell, with a cool contact shadow.
fn standing(painter: &Painter, f: &Fit, pos: [i32; 3], w: f32, h: f32, tex: TextureId, shadow: f32) {
    let [x, y, z] = pos.map(|v| v as f32);
    let [bx, by] = project(x + 0.5, y, z + 0.5);
    let corners = [
        [bx - w / 2.0, by - h, 0.0, 0.0],
        [bx + w / 2.0, by - h, 1.0, 0.0],
        [bx + w / 2.0, by, 1.0, 1.0],
        [bx - w / 2.0, by, 0.0, 1.0],
    ];
    let foot = f.at([bx, by]);
    painter.add(egui::epaint::EllipseShape::filled(
        Pos2::new(foot[0], foot[1]),
        Vec2::new(shadow * f.scale, shadow * 0.4 * f.scale),
        extras::SHADOW,
    ));
    painter.add(quad(tex, scaled(f, corners), Color32::WHITE));
}

/// Paint one block (or one extra) in place. Every texture it needs is in
/// `icons` (checked by the caller).
fn paint_cube(painter: &Painter, f: &Fit, c: &Cube, icons: &[TextureId]) {
    let Some(tex) = (|layer: u32| icons.get(layer as usize).copied())(c.side) else { return };
    let top_tex = icons.get(c.top as usize).copied().unwrap_or(tex);
    match c.shape {
        CubeShape::Cube | CubeShape::Fluid => {
            let fluid = c.shape == CubeShape::Fluid;
            let [top, left, right] = cube_faces(c.pos).map(|face| scaled(f, face));
            painter.add(quad(tex, left, face_tint(SHADE_LEFT, fluid)));
            painter.add(quad(tex, right, face_tint(SHADE_RIGHT, fluid)));
            painter.add(quad(top_tex, top, face_tint(SHADE_TOP, fluid)));
            if fluid {
                extras::surface_shine(painter, &top);
            } else {
                rim(painter, &top, &left, &right);
            }
        }
        CubeShape::Boxes { shape, meta } => {
            let mut boxes = crate::block_shape::render_cuboids(shape, meta);
            boxes.sort_by(|a, b| {
                let d = |x: &crate::block_shape::Aabb| (0..3).map(|i| x.min[i] + x.max[i]).sum::<f32>();
                d(a).total_cmp(&d(b))
            });
            for b in boxes {
                let [top, left, right] = box_faces(c.pos, b.min, b.max).map(|face| scaled(f, face));
                painter.add(quad(tex, left, Color32::from_gray(SHADE_LEFT)));
                painter.add(quad(tex, right, Color32::from_gray(SHADE_RIGHT)));
                painter.add(quad(top_tex, top, Color32::from_gray(SHADE_TOP)));
                rim(painter, &top, &left, &right);
            }
        }
        CubeShape::Flat => {
            let mut top = cube_faces(c.pos)[0];
            for v in &mut top {
                v[1] += (1.0 - FLAT_LIFT) * CUBE_H;
            }
            painter.add(quad(top_tex, scaled(f, top), Color32::from_gray(SHADE_TOP)));
        }
        CubeShape::Sprite => standing(painter, f, c.pos, SPRITE_W, SPRITE_H, tex, 0.4),
        // The whole turbine's picture (as dropped or framed), on its cell.
        CubeShape::Turbine => standing(painter, f, c.pos, TURBINE_SPRITE, TURBINE_SPRITE, tex, 0.3),
        CubeShape::Figure(_) | CubeShape::Item(_) | CubeShape::Mark(_) => {}
    }
}

/// Whether every texture `cubes` needs has been uploaded (the block atlas, and
/// the item pages for any item picture). Before then a picture is not drawn.
pub(crate) fn textures_ready(painter: &Painter, cubes: &[Cube], icons: &[TextureId]) -> bool {
    cubes.iter().all(|c| match c.shape {
        CubeShape::Figure(fig) => extras::figure_layers(&fig).iter().all(|l| (*l as usize) < icons.len()),
        CubeShape::Item(i) => crate::inventory_art::tile_image(painter.ctx(), i.key).is_some(),
        CubeShape::Mark(_) => true,
        _ => (c.top as usize) < icons.len() && (c.side as usize) < icons.len(),
    })
}

/// Paint a diorama centred in `rect`: ground shadow, then the blocks back to
/// front (`cubes` must already be in painter's order). `max_scale_per_height`
/// caps the scale (pixels per unit) at that fraction of `rect`'s height, so a
/// lone block is not blown up to fill the card.
///
/// Returns false, having drawn nothing, while the textures it needs are not
/// uploaded yet: a picture is never drawn as untextured grey boxes. A
/// caller may show its own stand-in.
pub(crate) fn paint_diorama(
    painter: &Painter,
    rect: Rect,
    cubes: &[Cube],
    icons: &[TextureId],
    max_scale_per_height: f32,
) -> bool {
    if cubes.is_empty() || !textures_ready(painter, cubes, icons) {
        return false;
    }
    let Some(f) = fit_scene(cubes, [rect.min.x, rect.min.y], [rect.width(), rect.height()], max_scale_per_height)
    else {
        return false;
    };
    let Some(bounds) = scene_bounds(cubes) else { return false };
    // Ground shadow: a few soft, cool ellipses under the scene's floor.
    let floor = cubes
        .iter()
        .filter(|c| !matches!(c.shape, CubeShape::Figure(_) | CubeShape::Item(_) | CubeShape::Mark(_)))
        .map(|c| cube_bounds(c)[3])
        .fold(f32::MIN, f32::max);
    let floor = if floor == f32::MIN { bounds[3] } else { floor };
    let (left, right) = (bounds[0], bounds[2]);
    let mid = f.at([(left + right) * 0.5, floor]);
    let half = (right - left) * 0.5 * f.scale;
    for (grow, alpha) in [(1.0, 30u8), (0.86, 34), (0.7, 40)] {
        painter.add(egui::epaint::EllipseShape::filled(
            Pos2::new(mid[0], mid[1] - half * 0.06),
            Vec2::new(half * grow * 1.02, half * grow * 0.2),
            Color32::from_rgba_unmultiplied(12, 28, 40, alpha),
        ));
    }
    for c in cubes {
        match c.shape {
            CubeShape::Figure(fig) => extras::paint_figure(painter, &f, &fig, icons),
            CubeShape::Item(i) => extras::paint_item(painter, &f, &i),
            CubeShape::Mark(m) => extras::paint_mark(painter, &f, &m),
            _ => paint_cube(painter, &f, c, icons),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradient_stays_in_its_rect_and_runs_light_to_dark() {
        let rect = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(110.0, 120.0));
        let top = Color32::from_rgb(200, 200, 200);
        let bottom = Color32::from_rgb(40, 40, 40);
        let m = gradient_mesh(rect, [12.0, 12.0, 0.0, 0.0], top, bottom);
        assert!(!m.is_empty());
        for v in &m.vertices {
            assert!(rect.expand(0.01).contains(v.pos), "{:?} outside", v.pos);
            let want = lerp_color(top, bottom, (v.pos.y - rect.min.y) / rect.height());
            assert_eq!(v.color, want);
        }
        let hi = m.vertices.iter().min_by(|a, b| a.pos.y.total_cmp(&b.pos.y)).unwrap();
        let lo = m.vertices.iter().max_by(|a, b| a.pos.y.total_cmp(&b.pos.y)).unwrap();
        assert_eq!(hi.color, top);
        assert_eq!(lo.color, bottom);
        assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
        assert_eq!(m.indices.len() % 3, 0);
    }

    #[test]
    fn square_corners_add_one_point_each() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 10.0));
        let m = gradient_mesh(rect, [0.0; 4], Color32::WHITE, Color32::BLACK);
        // centre + four corners
        assert_eq!(m.vertices.len(), 5);
    }
}
