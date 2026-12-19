//! The lobby tile that opens the gallery: the six shelf emblems in a strip of
//! coloured bands, then the title, and "Play again" once a trial has been played.

use super::*;

/// The shelves, then the clock, as the gallery shows them.
const BANDS: [RowKind; 6] = [
    RowKind::Shelf(TrialType::Make),
    RowKind::Shelf(TrialType::Tend),
    RowKind::Shelf(TrialType::Tech),
    RowKind::Shelf(TrialType::Brave),
    RowKind::Shelf(TrialType::Bloom),
    RowKind::Clock,
];

/// The height under the bands for the title and its line (times `scale`).
const TEXT_H: f32 = 96.0;

/// The rects of the tile's bands, left to right, for a tile at `rect`.
pub(crate) fn band_rects(rect: egui::Rect, scale: f32) -> Vec<egui::Rect> {
    let art = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.max.x, (rect.max.y - TEXT_H * scale).max(rect.min.y + 24.0)),
    );
    let inner = art.shrink(12.0 * scale);
    let gap = 6.0 * scale;
    let n = BANDS.len() as f32;
    let seg = (inner.width() - gap * (n - 1.0)) / n;
    (0..BANDS.len())
        .map(|i| {
            egui::Rect::from_min_size(
                egui::pos2(inner.min.x + (seg + gap) * i as f32, inner.min.y),
                egui::vec2(seg, inner.height()),
            )
        })
        .collect()
}

/// The emblem's side in a band: as large as sits well, kept on whole pixels.
pub(crate) fn band_emblem_side(band: egui::Rect) -> f32 {
    emblem::crisp_side((band.width() * 0.72).min((band.height() - 6.0) * 0.7))
}

/// The big "Trials" tile on the home page, beside Continue (home page
/// overhaul spec §3): the six shelf emblems in their colours across the top,
/// then the title and its line. `scale` is the lobby's large-screen scale.
pub fn draw_trials_tile(ui: &mut egui::Ui, size: egui::Vec2, scale: f32, again: Option<&str>) -> TileHit {
    let mut hit = TileHit::None;
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    let cr = egui::CornerRadius::same(16);
    let hot = resp.hovered() || resp.has_focus();
    painter.rect_filled(rect, cr, if hot { brand::SURFACE_HOVER } else { brand::SURFACE });
    for (kind, r) in BANDS.iter().zip(band_rects(rect, scale)) {
        let c = rgb(kind.color_rgb());
        let (top, bottom) = backdrop_colours(c);
        paint_backdrop(painter, r, [10.0; 4], top, bottom);
        let strip = egui::Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 5.0), r.max);
        painter.rect_filled(strip, egui::CornerRadius { nw: 0, ne: 0, se: 10, sw: 10 }, c);
        let side = band_emblem_side(r);
        let centre = egui::pos2(r.center().x, r.center().y - 2.5);
        // A soft pool of light under the emblem lifts it off the band.
        painter.circle_filled(centre, side * 0.62, with_alpha(egui::Color32::WHITE, 14));
        emblem::paint(painter, egui::Rect::from_center_size(centre, egui::Vec2::splat(side)), emblem::for_row(*kind), 1.0);
    }
    let text_h = TEXT_H * scale;
    let tx = rect.min.x + 18.0 * scale;
    painter.text(
        egui::pos2(tx, rect.max.y - text_h + 34.0 * scale),
        egui::Align2::LEFT_CENTER,
        "Trials",
        egui::FontId::proportional(26.0 * scale),
        brand::COPPER,
    );
    if let Some(title) = again {
        // One press to run the last trial again, in place of the tagline.
        let h = (crate::ui_safe_area::HIT).max(30.0 * scale);
        let y = rect.max.y - text_h + 68.0 * scale;
        let pill = egui::Rect::from_min_max(
            egui::pos2(tx - 6.0 * scale, y - h / 2.0),
            egui::pos2(rect.max.x - 56.0 * scale, y + h / 2.0),
        );
        let pr = ui.interact(pill, resp.id.with("play_again"), egui::Sense::click());
        let warm = pr.hovered() || pr.has_focus();
        let painter = ui.painter();
        if warm {
            painter.rect_filled(pill, egui::CornerRadius::same(10), mix(brand::SURFACE_HOVER, brand::COPPER, 0.18));
        }
        painter.rect_stroke(
            pill,
            egui::CornerRadius::same(10),
            egui::Stroke::new(1.0_f32, with_alpha(brand::COPPER, if warm { 200 } else { 90 })),
            egui::StrokeKind::Inside,
        );
        let icon = egui::Rect::from_center_size(egui::pos2(pill.min.x + 20.0 * scale, pill.center().y), egui::Vec2::splat(16.0 * scale));
        paint_replay_arrow(painter, icon, brand::COPPER);
        let text_x = icon.max.x + 9.0 * scale;
        let mut job = egui::text::LayoutJob::simple(
            again_label(title),
            egui::FontId::proportional(15.0 * scale),
            TEXT,
            (pill.max.x - text_x - 10.0 * scale).max(1.0),
        );
        job.wrap.max_rows = 1;
        let galley = painter.layout_job(job);
        painter.galley(egui::pos2(text_x, pill.center().y - galley.size().y / 2.0), galley, TEXT);
        if pr.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            hit = TileHit::PlayAgain;
        }
    } else {
        ui.painter().text(
            egui::pos2(tx, rect.max.y - text_h + 68.0 * scale),
            egui::Align2::LEFT_CENTER,
            "Little trials. Pick one and play.",
            egui::FontId::proportional(15.0 * scale),
            MUTED,
        );
    }
    let painter = ui.painter();
    painter.text(
        egui::pos2(rect.max.x - 18.0 * scale, rect.max.y - text_h / 2.0),
        egui::Align2::RIGHT_CENTER,
        "\u{203A}",
        egui::FontId::proportional(34.0 * scale),
        brand::COPPER,
    );
    painter.rect_stroke(rect, cr, egui::Stroke::new(1.0_f32, brand::BORDER), egui::StrokeKind::Inside);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && hit == TileHit::None {
        hit = TileHit::Open;
    }
    hit
}

/// A small "go round again" arrow: most of a circle, its head at the top.
fn paint_replay_arrow(painter: &egui::Painter, rect: egui::Rect, colour: egui::Color32) {
    let c = rect.center();
    let r = rect.width() * 0.36;
    let w = (rect.width() * 0.13).max(1.5);
    // From the top, round clockwise to just short of the top again.
    let (a0, a1) = (-80.0_f32.to_radians(), 215.0_f32.to_radians());
    let steps = 18;
    let pts: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / steps as f32;
            c + egui::vec2(a.cos(), a.sin()) * r
        })
        .collect();
    painter.add(egui::Shape::line(pts, egui::Stroke::new(w, colour)));
    // The head, at the start of the arc, pointing back along it (anticlockwise).
    let tip = c + egui::vec2(a0.cos(), a0.sin()) * r;
    let along = egui::vec2(a0.sin(), -a0.cos());
    let out = egui::vec2(a0.cos(), a0.sin());
    let s = rect.width() * 0.3;
    painter.add(egui::Shape::convex_polygon(
        vec![tip + along * s, tip - out * s * 0.75, tip + out * s * 0.75],
        colour,
        egui::Stroke::NONE,
    ));
}

/// What a press on the home Trials tile asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileHit {
    None,
    /// Open the gallery.
    Open,
    /// Run the last trial again.
    PlayAgain,
}

/// The pill's words for the last trial played.
pub fn again_label(title: &str) -> String {
    format!("Play again: {title}")
}
