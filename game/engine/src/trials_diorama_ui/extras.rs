//! Paints a card's illustration layer: figures (an animal's own model, face by
//! face, from the block atlas), item pictures (the inventory artwork, turned and
//! mirrored as the scene asks) and the small drawn marks. Geometry comes from
//! `trials_diorama::{figure, extras}`.

use super::{flat_quad, quad, scaled};
use crate::trials_diorama::extras::{self as geo, ItemArt, Mark, MarkKind};
use crate::trials_diorama::figure::{self, FaceFill, Figure};
use crate::trials_diorama::{project, Fit};
use egui::epaint::Vertex;
use egui::{Color32, Mesh, Painter, Pos2, Shape, Stroke, TextureId, Vec2};

/// A soft, cool contact shadow (never pure black).
pub(super) const SHADOW: Color32 = Color32::from_rgba_premultiplied(5, 11, 16, 56);

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn alpha(c: [u8; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a)
}

fn shade(c: Color32, s: u8) -> Color32 {
    let m = |v: u8| (v as u16 * s as u16 / 255) as u8;
    Color32::from_rgba_premultiplied(m(c.r()), m(c.g()), m(c.b()), c.a())
}

fn pos(p: [f32; 2]) -> Pos2 {
    Pos2::new(p[0], p[1])
}

/// The atlas layers a figure draws with.
pub(super) fn figure_layers(fig: &Figure) -> Vec<u32> {
    figure::faces(fig)
        .iter()
        .filter_map(|f| match f.fill {
            FaceFill::Layer(l) => Some(l),
            FaceFill::Colour(_) => None,
        })
        .collect()
}

/// A figure, face by face, back to front, standing on a cool shadow.
pub(super) fn paint_figure(painter: &Painter, f: &Fit, fig: &Figure, icons: &[TextureId]) {
    let faces = figure::faces(fig);
    let b = figure::bounds(fig);
    let foot = geo::screen(fig.at);
    let w = (b[2] - b[0]) * 0.42 * f.scale;
    let c = f.at(foot);
    painter.add(egui::epaint::EllipseShape::filled(pos(c), Vec2::new(w, w * 0.36), SHADOW));
    for face in faces {
        let corners = scaled(f, face.corners);
        match face.fill {
            FaceFill::Layer(l) => {
                if let Some(t) = icons.get(l as usize) {
                    painter.add(quad(*t, corners, Color32::from_gray(face.shade)));
                }
            }
            FaceFill::Colour(c) => {
                painter.add(flat_quad(corners, shade(rgb(c), face.shade)));
            }
        }
    }
}

/// An item's picture, upright, turned and mirrored as asked, over a small
/// shadow on the surface under it.
pub(super) fn paint_item(painter: &Painter, f: &Fit, i: &ItemArt) {
    let Some((tex, uv)) = crate::inventory_art::tile_image(painter.ctx(), i.key) else { return };
    if let Some(y) = i.shadow {
        let [x, _, z] = geo::blocks(i.at);
        let s = f.at(project(x, y as f32 / 16.0, z));
        let r = geo::item_half(i) * 0.55 * f.scale;
        painter.add(egui::epaint::EllipseShape::filled(pos(s), Vec2::new(r, r * 0.4), SHADOW));
    }
    let c = f.at(geo::screen(i.at));
    let h = geo::item_half(i) * f.scale;
    let (sin, cos) = (i.turn as f32).to_radians().sin_cos();
    let (u0, u1) = if i.flip { (uv.max.x, uv.min.x) } else { (uv.min.x, uv.max.x) };
    let corners = [(-1.0, -1.0, u0, uv.min.y), (1.0, -1.0, u1, uv.min.y), (1.0, 1.0, u1, uv.max.y), (-1.0, 1.0, u0, uv.max.y)];
    let mut mesh = Mesh::with_texture(tex);
    for (dx, dy, u, v) in corners {
        let (x, y) = (dx * h, dy * h);
        mesh.vertices.push(Vertex {
            pos: Pos2::new(c[0] + x * cos - y * sin, c[1] + x * sin + y * cos),
            uv: Pos2::new(u, v),
            color: Color32::WHITE,
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));
}

/// A water surface's pale shine: a light line along its far edges and a few
/// glints, so water reads as water at a glance.
pub(super) fn surface_shine(painter: &Painter, top: &[[f32; 4]; 4]) {
    let mist = [0xe8, 0xf6, 0xf8];
    let p = |i: usize| Pos2::new(top[i][0], top[i][1]);
    painter.line_segment([p(3), p(0)], Stroke::new(1.0_f32, alpha(mist, 150)));
    painter.line_segment([p(0), p(1)], Stroke::new(1.0_f32, alpha(mist, 90)));
    let at = |a: f32, b: f32| {
        // A point a of the way from far to near, b from left to right.
        let l = p(0) + (p(3) - p(0)) * a;
        let r = p(1) + (p(2) - p(1)) * a;
        l + (r - l) * b
    };
    let w = (p(1).x - p(3).x).abs() * 0.12;
    for (a, b, len) in [(0.35, 0.3, 1.0), (0.6, 0.62, 0.7)] {
        let c = at(a, b);
        painter.line_segment([c - Vec2::new(w * len, 0.0), c + Vec2::new(w * len, 0.0)], Stroke::new(1.0_f32, alpha(mist, 120)));
    }
}

fn stroke(points: Vec<Pos2>, width: f32, colour: Color32) -> Shape {
    Shape::line(points, Stroke::new(width, colour))
}

/// A quadratic curve from `a` to `b` through the sag control point.
fn curve(a: Pos2, b: Pos2, ctrl: Pos2) -> Vec<Pos2> {
    (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            Pos2::new(
                u * u * a.x + 2.0 * u * t * ctrl.x + t * t * b.x,
                u * u * a.y + 2.0 * u * t * ctrl.y + t * t * b.y,
            )
        })
        .collect()
}

/// One drawn mark.
pub(super) fn paint_mark(painter: &Painter, f: &Fit, m: &Mark) {
    let a = pos(f.at(geo::screen(m.at)));
    let b = pos(f.at(geo::screen(m.to)));
    let s = m.scale() * f.scale;
    let col = rgb(m.colour);
    let px = (f.scale / 18.0).clamp(1.0, 3.0);
    match m.kind {
        MarkKind::Glow => {
            for (r, a8) in [(1.0, 22u8), (0.72, 30), (0.48, 40), (0.26, 52)] {
                painter.circle_filled(a, s * r, alpha(m.colour, a8));
            }
        }
        MarkKind::Sparks => {
            for (dx, dy, k) in [(-0.3, -0.2, 1.0), (0.25, -0.38, 0.8), (0.4, 0.05, 0.6), (-0.1, -0.5, 0.7), (0.05, -0.12, 1.1)] {
                let c = a + Vec2::new(dx, dy) * s;
                let r = 0.07 * s * k;
                painter.line_segment([c - Vec2::new(r, 0.0), c + Vec2::new(r, 0.0)], Stroke::new(px, col));
                painter.line_segment([c - Vec2::new(0.0, r), c + Vec2::new(0.0, r)], Stroke::new(px, col));
            }
        }
        MarkKind::Line => {
            let mid = geo::sag_point([a.x, a.y], [b.x, b.y], 0.0);
            let ctrl = Pos2::new(mid[0], mid[1] + s * 2.0);
            painter.add(stroke(curve(a, b, ctrl), px.max(1.2), col));
        }
        MarkKind::Bobber => {
            let r = 0.13 * s;
            painter.circle_filled(a + Vec2::new(0.0, r * 0.25), r, rgb([0xff, 0xf0, 0xc9]));
            painter.add(egui::epaint::CircleShape::filled(a, r * 0.98, col));
            painter.rect_filled(egui::Rect::from_min_max(a + Vec2::new(-r, 0.0), a + Vec2::new(r, r * 1.1)), 0.0, rgb([0xff, 0xf0, 0xc9]));
            painter.circle_stroke(a + Vec2::new(0.0, r * 0.1), r * 1.05, Stroke::new(1.0_f32, Color32::from_black_alpha(110)));
            painter.line_segment([a - Vec2::new(0.0, r * 1.7), a - Vec2::new(0.0, r)], Stroke::new(1.0_f32, rgb([0x30, 0x3a, 0x39])));
        }
        MarkKind::Flag => {
            let top = a - Vec2::new(0.0, 1.3 * s);
            painter.line_segment([a, top], Stroke::new(px.max(1.5), rgb([0x6b, 0x4a, 0x30])));
            let cloth = vec![top, top + Vec2::new(0.68 * s, 0.2 * s), top + Vec2::new(0.0, 0.42 * s)];
            painter.add(Shape::convex_polygon(cloth.clone(), col, Stroke::new(1.0_f32, shade(col, 150))));
            painter.line_segment([top + Vec2::new(0.06 * s, 0.06 * s), top + Vec2::new(0.4 * s, 0.17 * s)], Stroke::new(1.0_f32, alpha([0xff, 0xf0, 0xc9], 120)));
        }
        MarkKind::Speed => {
            let dir = (a - b).normalized();
            let dir = if dir.x.is_finite() && dir.length() > 0.5 { dir } else { Vec2::new(-1.0, 0.0) };
            let n = Vec2::new(-dir.y, dir.x);
            for (off, len) in [(-0.22, 0.7), (0.0, 1.0), (0.22, 0.55)] {
                let c = a + n * off * s + dir * 0.15 * s;
                painter.line_segment([c, c + dir * len * s * 0.8], Stroke::new(px.max(1.5), alpha(m.colour, 220)));
            }
        }
        MarkKind::Motion => {
            for dx in [-0.22, 0.22] {
                let c = a + Vec2::new(dx * s, 0.12 * s);
                painter.line_segment([c, c + Vec2::new(0.0, 0.38 * s)], Stroke::new(px.max(1.5), alpha(m.colour, 200)));
            }
        }
        MarkKind::Ripple => {
            for (r, a8) in [(0.45, 200u8), (0.85, 120)] {
                painter.add(egui::epaint::EllipseShape::stroke(a, Vec2::new(r * s, r * s * 0.5), Stroke::new(px.max(1.2), alpha(m.colour, a8))));
            }
        }
        MarkKind::Fall => {
            let w = 0.14 * s;
            let n = Vec2::new(w, 0.0);
            let body = vec![a - n, a + n, b + n * 1.3, b - n * 1.3];
            painter.add(Shape::convex_polygon(body, alpha([0x4f, 0x8f, 0xd6], 200), Stroke::NONE));
            painter.line_segment([a - n * 0.3, b - n * 0.4], Stroke::new(px, alpha(m.colour, 220)));
            painter.add(egui::epaint::EllipseShape::stroke(b, Vec2::new(w * 2.6, w * 1.0), Stroke::new(px, alpha(m.colour, 180))));
        }
        MarkKind::Eyes => {
            for dx in [-0.2, 0.2] {
                let c = a + Vec2::new(dx * s, 0.0);
                painter.add(egui::epaint::EllipseShape::filled(c, Vec2::new(0.11 * s, 0.14 * s), Color32::WHITE));
                painter.add(egui::epaint::EllipseShape::stroke(c, Vec2::new(0.11 * s, 0.14 * s), Stroke::new(1.0_f32, Color32::from_black_alpha(140))));
                painter.circle_filled(c + Vec2::new(0.02 * s, 0.03 * s), 0.055 * s, col);
            }
        }
        MarkKind::Book => paint_book(painter, f, m),
        MarkKind::Awning => paint_awning(painter, f, m),
        MarkKind::Stripe => {
            // A chequer two squares deep, from `at` to `to`, lying on the ground.
            let [x0, y0, z0] = geo::blocks(m.at);
            let [x1, _, z1] = geo::blocks(m.to);
            let steps = 6;
            for i in 0..steps {
                for j in 0..2 {
                    let t0 = i as f32 / steps as f32;
                    let t1 = (i + 1) as f32 / steps as f32;
                    let (w0, w1) = (j as f32 * 0.16, (j + 1) as f32 * 0.16);
                    let along = |t: f32| (x0 + (x1 - x0) * t, z0 + (z1 - z0) * t);
                    // Across the line: perpendicular to it on the ground.
                    let (dx, dz) = (x1 - x0, z1 - z0);
                    let len = (dx * dx + dz * dz).sqrt().max(1e-3);
                    let (ax, az) = (-dz / len, dx / len);
                    let corner = |t: f32, w: f32| {
                        let (x, z) = along(t);
                        let p = f.at(project(x + ax * w, y0 + 0.01, z + az * w));
                        [p[0], p[1], 0.0, 0.0]
                    };
                    let q = [corner(t0, w0), corner(t1, w0), corner(t1, w1), corner(t0, w1)];
                    let light = (i + j) % 2 == 0;
                    painter.add(flat_quad(q, if light { rgb([0xff, 0xf0, 0xc9]) } else { col }));
                }
            }
        }
    }
}

/// An open book lying flat: two cream pages over a brown cover, a few ruled lines.
fn paint_book(painter: &Painter, f: &Fit, m: &Mark) {
    let c = geo::screen(m.at);
    let s = m.scale();
    let pages = geo::book_pages(c, s);
    let cover = geo::book_pages([c[0], c[1] + 0.06 * s], s * 1.08);
    let to_screen = |q: [[f32; 2]; 4]| q.map(|p| pos(f.at(p))).to_vec();
    for q in cover {
        painter.add(Shape::convex_polygon(to_screen(q), rgb(m.colour), Stroke::NONE));
    }
    for (k, q) in pages.iter().enumerate() {
        let fill = if k == 0 { rgb([0xff, 0xf0, 0xc9]) } else { rgb([0xf4, 0xe4, 0xbc]) };
        painter.add(Shape::convex_polygon(to_screen(*q), fill, Stroke::new(1.0_f32, Color32::from_black_alpha(70))));
        // Ruled lines across the page.
        for t in [0.3, 0.5, 0.7] {
            let l = [q[0][0] + (q[3][0] - q[0][0]) * t, q[0][1] + (q[3][1] - q[0][1]) * t];
            let r = [q[1][0] + (q[2][0] - q[1][0]) * t, q[1][1] + (q[2][1] - q[1][1]) * t];
            let (l, r) = ([l[0] + (r[0] - l[0]) * 0.15, l[1] + (r[1] - l[1]) * 0.15], [l[0] + (r[0] - l[0]) * 0.85, l[1] + (r[1] - l[1]) * 0.85]);
            painter.line_segment([pos(f.at(l)), pos(f.at(r))], Stroke::new(1.0_f32, alpha([0x8a, 0x55, 0x33], 120)));
        }
    }
}

/// A striped cream and copper awning sloping out from the top front edge of a block.
fn paint_awning(painter: &Painter, f: &Fit, m: &Mark) {
    let [x, y, z] = geo::blocks(m.at);
    let len = m.scale();
    let stripes = (len * 6.0).round().max(2.0) as usize;
    for i in 0..stripes {
        let (t0, t1) = (i as f32 / stripes as f32 * len, (i + 1) as f32 / stripes as f32 * len);
        let p = |dx: f32, dy: f32, dz: f32| {
            let s = f.at(project(x + dx, y + dy, z + dz));
            [s[0], s[1], 0.0, 0.0]
        };
        let q = [p(t0, 0.0, 0.0), p(t1, 0.0, 0.0), p(t1, -0.35, 0.45), p(t0, -0.35, 0.45)];
        let colour = if i % 2 == 0 { rgb([0xff, 0xf0, 0xc9]) } else { rgb(m.colour) };
        painter.add(flat_quad(q, colour));
        // The scalloped hem.
        let hem = [p(t0, -0.35, 0.45), p(t1, -0.35, 0.45), p(t1, -0.43, 0.47), p(t0, -0.43, 0.47)];
        painter.add(flat_quad(hem, shade(colour, 200)));
    }
}
