//! The top of a seat's view during a trial: one place that knows where the minimap, the
//! corner controls and the trial line (badge, race clock, ride meters) are, so Satoshi's
//! briefing and Steps never land on them.
//!
//! Each top-strip element notes the rectangle it painted this pass ([`note`]); the briefing
//! is drawn later in the same pass and reads them back ([`noted`]). The minimap and the
//! touch controls have fixed geometry, so they are reserved whether or not they are drawn
//! this frame.
//!
//! The panels share one look with the Trials gallery ([`paint_panel`]): a deep teal card at
//! about 92% opacity, a one-point border, 10-point corners and a four-point stripe in the
//! trial's shelf colour down its leading edge.

use crate::brand;
use crate::screen::ViewportRect;
use egui::{Color32, Context, Id, Painter, Rect, pos2, vec2};

/// Space between stacked top elements.
pub(crate) const GAP: f32 = 10.0;
/// The briefing's widest outer size.
pub(crate) const BRIEF_MAX_W: f32 = 500.0;
/// The narrowest column the briefing may use beside the minimap.
const BESIDE_MAP_MIN_W: f32 = 280.0;
/// The widest the trial line grows.
pub(crate) const BADGE_MAX_W: f32 = 460.0;
/// A centred trial line needs at least this much width either side of the centre to stay
/// centred; narrower seats move it into the column left of the minimap.
const CENTRED_MIN_W: f32 = 300.0;
/// Margin from the seat's edges.
const EDGE: f32 = 12.0;

pub(crate) const PANEL_FILL: Color32 = Color32::from_rgba_premultiplied(19, 35, 39, 235);
pub(crate) const PANEL_RADIUS: f32 = 10.0;
pub(crate) const STRIPE_W: f32 = 4.0;

/// What is fixed at the top of one seat's view.
#[derive(Clone, Debug)]
pub(crate) struct Top {
    /// The usable part of the seat, in points.
    pub view: Rect,
    /// Where the minimap is (or would be).
    pub map: Rect,
    pub touch: bool,
    /// Touch controls (empty with a keyboard or a pad).
    pub buttons: Vec<Rect>,
    /// The touch Steps card's area: the briefing keeps inside its columns and above its
    /// bottom, which is clear of the thumb controls.
    pub reading: Option<Rect>,
}

/// The minimap with a keyboard or a pad: top-right, eight points in.
pub(crate) fn desktop_map(view: Rect) -> Rect {
    let side = crate::minimap::MINIMAP_DISPLAY_PTS;
    Rect::from_min_size(pos2(view.right() - side - 8.0, view.top() + 8.0), egui::Vec2::splat(side))
}

impl Top {
    pub(crate) fn of(ctx: &Context, viewport: &ViewportRect) -> Self {
        let view = super::ViewportPts::usable(ctx, viewport);
        let view = Rect::from_min_size(pos2(view.x, view.y), vec2(view.width, view.height));
        Self::at(ctx, view, crate::touch_input::is_touch_device())
    }

    pub(crate) fn at(ctx: &Context, view: Rect, touch: bool) -> Self {
        if !touch {
            return Self { view, map: desktop_map(view), touch, buttons: Vec::new(), reading: None };
        }
        let (w, h) = (view.width(), view.height());
        let layout = crate::touch_input::TouchLayout::for_hud(ctx);
        let offset = view.min.to_vec2();
        let map = layout.place_rect(w, crate::touch_input::minimap_rect(w, h)).translate(offset);
        let left_handed = layout == crate::touch_input::TouchLayout::LeftHanded;
        let buttons = crate::touch_input::layout_buttons(w, h, 1.0)
            .into_iter()
            .map(|(_, b)| {
                let (x0, x1) = if left_handed { (w - b.x1, w - b.x0) } else { (b.x0, b.x1) };
                Rect::from_min_max(pos2(x0, b.y0), pos2(x1, b.y1)).translate(offset)
            })
            .collect();
        let reading = Some(crate::touch_input::objective_rect(w, h).translate(offset));
        Self { view, map, touch, buttons, reading }
    }

    /// Where the trial line (badge or clock) goes with a keyboard or a pad: its centre and
    /// widest width. Centred on the view when that leaves it room beside the minimap;
    /// otherwise centred in the column left of the minimap.
    pub(crate) fn line_slot(&self) -> (f32, f32) {
        let centre = self.view.center().x;
        let right = self.map.left() - GAP;
        let half = (centre - (self.view.left() + EDGE)).min(right - centre);
        if 2.0 * half >= CENTRED_MIN_W {
            (centre, (2.0 * half).min(BADGE_MAX_W))
        } else {
            let left = self.view.left() + EDGE;
            ((left + right) * 0.5, (right - left).clamp(80.0, BADGE_MAX_W))
        }
    }

    /// Everything the briefing must not cover: the minimap, the touch controls and what
    /// the trial line painted this pass.
    fn obstacles(&self, above: Option<Rect>) -> Vec<Rect> {
        let mut out = vec![self.map];
        out.extend(self.buttons.iter().copied());
        out.extend(above);
        out
    }

    /// The briefing's place: below the trial line and the minimap, inside the seat, clear
    /// of every control and above the crosshair. `height_for(width)` measures the card at
    /// a width. `None` when no column has room: the introduction then stays in Steps.
    pub(crate) fn brief_rect(&self, above: Option<Rect>, height_for: impl Fn(f32) -> f32) -> Option<Rect> {
        // Full width under everything; on touch also the steps' own column, between the
        // corner buttons, which can sit higher. Never past the crosshair.
        let (left, right) = (self.view.left() + EDGE, self.view.right() - EDGE);
        let limit = self.view.center().y - 16.0;
        let obstacles = self.obstacles(above);
        let mut columns = vec![(left, right)];
        if let Some(r) = self.reading {
            columns.push((r.left(), r.right()));
        }
        let beside = self.map.left() - GAP;
        if beside - left >= BESIDE_MAP_MIN_W && beside < right {
            columns.push((left, beside));
        }
        let mut best: Option<Rect> = None;
        for (l, r) in columns {
            let width = (r - l).min(BRIEF_MAX_W);
            if width < 120.0 {
                continue;
            }
            // Centre on the view when the column allows it, else on the column.
            let mid = self.view.center().x.clamp(l + width * 0.5, r - width * 0.5);
            let x = mid - width * 0.5;
            let mut top = self.view.top() + 8.0;
            for o in &obstacles {
                let overlaps = o.right() > x && o.left() < x + width;
                if overlaps && o.top() < self.view.center().y {
                    top = top.max(o.bottom() + GAP);
                }
            }
            let rect = Rect::from_min_size(pos2(x, top), vec2(width, height_for(width)));
            let fits = rect.bottom() <= limit
                && self.view.contains_rect(rect)
                && obstacles.iter().all(|o| !o.intersects(rect));
            if fits && best.is_none_or(|b| rect.bottom() < b.bottom()) {
                best = Some(rect);
            }
        }
        best
    }
}

fn key(viewport: &ViewportRect) -> Id {
    Id::new(("trial_top_noted", viewport.x, viewport.y))
}

/// Note a rectangle a top-strip element painted in this pass.
pub(crate) fn note(ctx: &Context, viewport: &ViewportRect, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let slot = d.get_temp_mut_or_insert_with(key(viewport), || (pass, rect));
        *slot = if slot.0 == pass { (pass, slot.1.union(rect)) } else { (pass, rect) };
    });
}

/// Everything top-strip elements painted in this pass, as one rectangle.
pub(crate) fn noted(ctx: &Context, viewport: &ViewportRect) -> Option<Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Rect)>(key(viewport)))
        .filter(|(at, _)| *at == pass)
        .map(|(_, r)| r)
}

/// The gallery's card look, with the shelf stripe down the leading edge.
pub(crate) fn paint_panel(painter: &Painter, rect: Rect, accent: Color32) {
    painter.rect_filled(rect.translate(vec2(0.0, 2.0)), PANEL_RADIUS, Color32::from_black_alpha(70));
    painter.rect_filled(rect, PANEL_RADIUS, PANEL_FILL);
    let r = PANEL_RADIUS as u8;
    let stripe = Rect::from_min_max(rect.min, pos2(rect.left() + STRIPE_W, rect.bottom()));
    painter.rect_filled(stripe, egui::CornerRadius { nw: r, sw: r, ne: 0, se: 0 }, accent);
    painter.rect_stroke(
        rect,
        PANEL_RADIUS,
        egui::Stroke::new(1.0_f32, brand::BORDER),
        egui::StrokeKind::Inside,
    );
}

/// The shelf colour of the trial running under `display` (its challenge name); the
/// lantern gold when it is not a bundled trial.
pub(crate) fn accent_for(display: &str) -> Color32 {
    crate::postcard::token_for_challenge(display)
        .and_then(crate::postcard::row_of)
        .map(|row| rgb(row.color_rgb()))
        .unwrap_or(brand::LANTERN)
}

/// The races' colour (the gallery's "Against the clock" row).
pub(crate) fn clock_accent() -> Color32 {
    rgb(crate::trials_gallery::RowKind::Clock.color_rgb())
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
#[path = "trial_top_tests.rs"]
mod tests;
