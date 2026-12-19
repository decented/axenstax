//! The end card's flower for a `Place` trial (living world spec §6.1): two
//! petals, life and people, drawn with egui shapes. A petal's size is that
//! term's share of the recovery. Ideas and time are not built, so they are not
//! drawn at all (no closed buds). One sentence and Satoshi's end line go under
//! it.

use crate::place_trial::Recovery;

/// Overall size of the flower's canvas.
const CANVAS: f32 = 150.0;
/// An open petal's length at a share of 0 and at a share of 1.
const OPEN_MIN: f32 = 16.0;
const OPEN_MAX: f32 = 62.0;

/// The four directions, clockwise from the top: life, ideas, people, time.
/// Only life (top) and people (bottom) are drawn.
const DIRS: [(f32, f32); 4] = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];

/// The outline of one petal rooted at `root`, pointing along the unit vector
/// `dir`: an ellipse `len` long and `width` wide at its fullest.
pub fn petal_outline(root: egui::Pos2, dir: (f32, f32), len: f32, width: f32) -> Vec<egui::Pos2> {
    const STEPS: usize = 28;
    let (dx, dy) = dir;
    let (nx, ny) = (-dy, dx);
    (0..STEPS)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / STEPS as f32;
            // Along the petal 0..len, across it -width/2..width/2.
            let along = len * 0.5 * (1.0 + t.cos());
            let across = width * 0.5 * t.sin();
            egui::pos2(root.x + dx * along + nx * across, root.y + dy * along + ny * across)
        })
        .collect()
}

/// The length of an open petal at `share` (0..=1).
pub fn open_petal_len(share: f32) -> f32 {
    OPEN_MIN + (OPEN_MAX - OPEN_MIN) * share.clamp(0.0, 1.0)
}

/// Draw the flower, then the sentence and Satoshi's line, centred in `ui`.
pub fn draw_recovery(ui: &mut egui::Ui, recovery: &Recovery, satoshi_line: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(CANVAS, CANVAS), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let centre = rect.center();
    let sizes = recovery.petals();
    // Life and people only: the petals that exist.
    let colours = [egui::Color32::from_rgb(236, 138, 170), egui::Color32::from_rgb(244, 190, 120)];
    for (i, colour) in [0usize, 2].into_iter().zip(colours) {
        let len = open_petal_len(sizes[i]);
        painter.add(egui::Shape::convex_polygon(
            petal_outline(centre, DIRS[i], len, len * 0.62),
            colour,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 120)),
        ));
    }
    painter.circle_filled(centre, 7.0, egui::Color32::from_rgb(252, 226, 130));
    ui.add_space(6.0);
    ui.label(egui::RichText::new(recovery.sentence()).size(17.0).color(egui::Color32::from_rgb(170, 230, 170)));
    if !satoshi_line.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(satoshi_line).size(15.0).italics().color(egui::Color32::from_rgb(210, 220, 255)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place_trial::{recovery, Terms};

    #[test]
    fn a_petal_runs_from_its_root_out_along_its_direction() {
        let root = egui::pos2(10.0, 10.0);
        let pts = petal_outline(root, (0.0, -1.0), 40.0, 20.0);
        let top = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let bottom = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((bottom - 10.0).abs() < 1e-3, "rooted at the centre: {bottom}");
        assert!((top - (-30.0)).abs() < 1e-3, "40 long: {top}");
        let left = pts.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let right = pts.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!(((right - left) - 20.0).abs() < 0.6, "about 20 wide");
    }

    #[test]
    fn bigger_share_means_a_longer_open_petal() {
        assert!(open_petal_len(0.8) > open_petal_len(0.2));
        assert_eq!(open_petal_len(7.0), open_petal_len(1.0), "clamped");
        let r = recovery(Terms { life: 0.0, people: 0.0 }, Terms { life: 0.6, people: 0.0 });
        let p = r.petals();
        assert!(p[0] > p[2] && p[1] == 0.0 && p[3] == 0.0);
    }

    #[test]
    fn the_flower_draws_exactly_two_petals_and_the_centre() {
        let ctx = egui::Context::default();
        let r = recovery(Terms { life: 0.05, people: 0.0 }, Terms { life: 0.7, people: 0.4 });
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw_recovery(ui, &r, ""));
        });
        let polygons = out.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::Path(_))).count();
        assert_eq!(polygons, 2, "life and people only");
    }

    #[test]
    fn the_flower_draws_without_panicking_in_a_headless_egui_pass() {
        let ctx = egui::Context::default();
        let r = recovery(Terms { life: 0.05, people: 0.0 }, Terms { life: 0.7, people: 0.4 });
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw_recovery(ui, &r, "Look at it."));
        });
    }
}
