//! The end card's flower for a `Place` trial (living world spec §6.1): two
//! petals, life and people, the two terms the game really measures. A petal's
//! length is that term's share of the recovery. Ideas and time are not built,
//! so they are not drawn at all (no closed buds).
//!
//! The flower is drawn as a little plant: two notched, tapering petals opening
//! at 35 degrees either side of upright, a golden centre, a curved stem with two
//! leaves, and a caption under each side naming its term. One sentence and
//! Satoshi's end line go under it.

use crate::place_trial::Recovery;
use egui::{Color32, Pos2, Stroke, pos2, vec2};

/// The flower's canvas.
const CANVAS_W: f32 = 150.0;
const CANVAS_H: f32 = 124.0;
/// An open petal's length at a share of 0 and at a share of 1.
const OPEN_MIN: f32 = 24.0;
const OPEN_MAX: f32 = 50.0;
/// Each petal opens this far from upright (life to the left, people to the right).
const SPREAD_DEG: f32 = 35.0;

const LIFE: Color32 = Color32::from_rgb(236, 138, 170);
const PEOPLE: Color32 = Color32::from_rgb(244, 190, 120);
const STEM: Color32 = Color32::from_rgb(78, 122, 62);
/// The proposed moss green.
const LEAF: Color32 = Color32::from_rgb(112, 150, 83);
const CENTRE: Color32 = Color32::from_rgb(252, 214, 110);

/// The unit direction `deg` degrees clockwise from straight up (screen y grows down).
pub fn petal_dir(deg: f32) -> (f32, f32) {
    let r = deg.to_radians();
    (r.sin(), -r.cos())
}

/// The outline of one petal rooted at `root`, pointing along the unit vector `dir`:
/// narrow at the root, fullest about two thirds out, `width` across there, with a small
/// notch in the middle of its broad end. The outline is star-shaped about a point on its
/// axis, so it fills as a fan ([`petal_mesh`]).
pub fn petal_outline(root: Pos2, dir: (f32, f32), len: f32, width: f32) -> Vec<Pos2> {
    const STEPS: usize = 16;
    const FULLEST: f32 = 0.65;
    let (dx, dy) = dir;
    let (nx, ny) = (-dy, dx);
    let at = |along: f32, across: f32| pos2(root.x + dx * along + nx * across, root.y + dy * along + ny * across);
    // Half-width along the petal: widening from the root to its fullest, then a
    // rounded lobe that ends a third of the full width out from the axis.
    let half = |t: f32| {
        let f = if t <= FULLEST {
            (std::f32::consts::FRAC_PI_2 * t / FULLEST).sin()
        } else {
            let u = (t - FULLEST) / (1.0 - FULLEST);
            (1.0 - 0.88 * u * u).max(0.0).sqrt()
        };
        width * 0.5 * f
    };
    let notch = len * 0.12;
    let mut out = Vec::with_capacity(2 * STEPS + 2);
    out.push(at(0.0, 0.0));
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        out.push(at(len * t, half(t)));
    }
    out.push(at(len - notch, 0.0));
    for i in (1..=STEPS).rev() {
        let t = i as f32 / STEPS as f32;
        out.push(at(len * t, -half(t)));
    }
    out
}

/// Fill an outline from a point inside it (a fan), with a darker rim.
fn petal_mesh(outline: &[Pos2], hub: Pos2, colour: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(hub, colour);
    let rim = Color32::from_rgb(
        (colour.r() as f32 * 0.86) as u8,
        (colour.g() as f32 * 0.86) as u8,
        (colour.b() as f32 * 0.86) as u8,
    );
    for p in outline {
        mesh.colored_vertex(*p, rim);
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    mesh
}

/// The length of an open petal at `share` (0..=1).
pub fn open_petal_len(share: f32) -> f32 {
    OPEN_MIN + (OPEN_MAX - OPEN_MIN) * share.clamp(0.0, 1.0)
}

/// The two petals that exist, as (term name, direction in degrees, length, colour).
pub fn petals(recovery: &Recovery) -> [(&'static str, f32, f32, Color32); 2] {
    let sizes = recovery.petals();
    [
        ("life", -SPREAD_DEG, open_petal_len(sizes[0]), LIFE),
        ("people", SPREAD_DEG, open_petal_len(sizes[2]), PEOPLE),
    ]
}

fn leaf(painter: &egui::Painter, base: Pos2, dir: (f32, f32), len: f32) {
    let (dx, dy) = dir;
    let (nx, ny) = (-dy, dx);
    let pts: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let w = len * 0.28 * (std::f32::consts::PI * t).sin();
            pos2(base.x + dx * len * t + nx * w, base.y + dy * len * t + ny * w)
        })
        .chain((1..12).rev().map(|i| {
            let t = i as f32 / 12.0;
            let w = len * 0.14 * (std::f32::consts::PI * t).sin();
            pos2(base.x + dx * len * t - nx * w, base.y + dy * len * t - ny * w)
        }))
        .collect();
    painter.add(egui::Shape::convex_polygon(pts, LEAF, Stroke::new(1.0_f32, STEM)));
    painter.line_segment([base, pos2(base.x + dx * len * 0.8, base.y + dy * len * 0.8)], Stroke::new(1.0_f32, STEM));
}

/// A caption under the flower: a tiny swatch in the petal's colour and the term's name.
fn caption(painter: &egui::Painter, at: Pos2, align_right: bool, text: &str, colour: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(12.0), crate::brand::MUTED_TEXT);
    let w = galley.size().x + 12.0;
    let left = if align_right { at.x - w } else { at.x };
    painter.circle_filled(pos2(left + 4.0, at.y), 4.0, colour);
    painter.galley(pos2(left + 12.0, at.y - galley.size().y * 0.5), galley, crate::brand::MUTED_TEXT);
}

/// Draw the flower, then the sentence and Satoshi's line, centred in `ui`.
pub fn draw_recovery(ui: &mut egui::Ui, recovery: &Recovery, satoshi_line: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(CANVAS_W, CANVAS_H), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let centre = pos2(rect.center().x, rect.top() + 62.0);
    // The stem, curving gently down to the ground line, with its two leaves.
    let ground = pos2(rect.center().x + 6.0, rect.bottom() - 18.0);
    let bend = pos2(rect.center().x - 10.0, (centre.y + ground.y) * 0.5);
    painter.add(egui::epaint::QuadraticBezierShape::from_points_stroke(
        [centre, bend, ground],
        false,
        Color32::TRANSPARENT,
        Stroke::new(3.0_f32, STEM),
    ));
    leaf(&painter, pos2(bend.x + 2.0, bend.y + 4.0), petal_dir(-120.0), 20.0);
    leaf(&painter, pos2(ground.x - 2.0, ground.y - 10.0), petal_dir(115.0), 17.0);
    for (_, deg, len, colour) in petals(recovery) {
        let dir = petal_dir(deg);
        let outline = petal_outline(centre, dir, len, len * 0.62);
        let hub = pos2(centre.x + dir.0 * len * 0.45, centre.y + dir.1 * len * 0.45);
        painter.add(egui::Shape::mesh(petal_mesh(&outline, hub, colour)));
        painter.add(egui::Shape::closed_line(outline, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 110))));
    }
    painter.circle_filled(centre, 7.5, Color32::from_rgb(196, 140, 52));
    painter.circle_filled(centre - vec2(0.0, 0.8), 5.8, CENTRE);
    painter.circle_filled(centre - vec2(1.6, 2.2), 1.6, Color32::from_rgb(255, 244, 200));
    // Name the two real terms, each on its own side.
    let y = rect.bottom() - 6.0;
    caption(&painter, pos2(rect.center().x - 8.0, y), true, "life", LIFE);
    caption(&painter, pos2(rect.center().x + 8.0, y), false, "people", PEOPLE);
    ui.add_space(6.0);
    ui.label(egui::RichText::new(recovery.sentence()).size(17.0).color(Color32::from_rgb(170, 230, 170)));
    if !satoshi_line.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(satoshi_line).size(15.0).italics().color(Color32::from_rgb(210, 220, 255)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place_trial::{recovery, Terms};

    #[test]
    fn a_petal_runs_from_its_root_out_along_its_direction_with_a_notched_end() {
        let root = pos2(10.0, 10.0);
        let pts = petal_outline(root, (0.0, -1.0), 40.0, 20.0);
        assert_eq!(pts[0], root, "rooted at the centre");
        let top = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!((top - (10.0 - 40.0)).abs() < 1e-3, "40 long: {top}");
        let left = pts.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let right = pts.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!(((right - left) - 20.0).abs() < 0.5, "about 20 wide: {}", right - left);
        // The middle of the broad end dips back towards the root.
        let notch = pts[pts.len() / 2];
        assert_eq!(pts.len() % 2, 0);
        assert!((notch.x - 10.0).abs() < 1e-3 && notch.y > top + 3.0, "{notch:?}");
    }

    #[test]
    fn the_two_petals_open_either_side_of_upright_and_grow_with_their_share() {
        assert!(open_petal_len(0.8) > open_petal_len(0.2));
        assert_eq!(open_petal_len(7.0), open_petal_len(1.0), "clamped");
        let r = recovery(Terms { life: 0.0, people: 0.0 }, Terms { life: 0.6, people: 0.0 });
        let [life, people] = petals(&r);
        assert_eq!((life.0, people.0), ("life", "people"));
        assert_eq!((life.1, people.1), (-35.0, 35.0));
        assert!(life.2 > people.2, "life did the work");
        let (x, y) = petal_dir(-35.0);
        assert!(x < 0.0 && y < 0.0, "life opens up and to the left");
    }

    #[test]
    fn the_flower_draws_exactly_two_petals_and_names_both_terms() {
        let ctx = egui::Context::default();
        let r = recovery(Terms { life: 0.05, people: 0.0 }, Terms { life: 0.7, people: 0.4 });
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| draw_recovery(ui, &r, "Look at it."));
        });
        let meshes = out.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::Mesh(_))).count();
        assert_eq!(meshes, 2, "life and people only");
        let texts: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "life") && texts.iter().any(|t| t == "people"), "{texts:?}");
    }
}
