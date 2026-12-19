//! The shelves: one heading and one sideways row of picture cards per shelf.
//!
//! On a narrow screen (a phone held upright) two whole cards fill the width, so
//! a shelf never shows a card cut in half, and chevrons beside the heading page
//! along it. Swiping, the arrow keys and a pad still move along a shelf too.

use super::*;

/// How far past a card's own rect its paint can reach (the focus lift and
/// ring): a card this close to the view is still painted.
const PAINT_MARGIN: f32 = 24.0;

/// One card's size on the shelves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CardSize {
    pub(crate) w: f32,
    pub(crate) h: f32,
    /// Height of the picture part; the rest is the title.
    pub(crate) art_h: f32,
    pub(crate) gap: f32,
}

/// Below this usable width the cards split it two ways.
pub(crate) const NARROW: f32 = 420.0;
/// Room left at each end of a row, so a lifted card is never clipped.
const EDGE: f32 = 6.0;
/// Room under each card's picture for a two-line title.
const TITLE_H: f32 = 46.0;

impl CardSize {
    pub(crate) const WIDE: CardSize = CardSize { w: CARD_W, h: CARD_H, art_h: ART_H, gap: CARD_GAP };

    /// The card for a row this wide.
    pub(crate) fn for_width(width: f32) -> CardSize {
        if width >= NARROW {
            return Self::WIDE;
        }
        let gap = 12.0;
        let w = ((width - 2.0 * EDGE - gap) / 2.0).floor().max(96.0);
        let art_h = (w * 0.545).round();
        CardSize { w, h: art_h + TITLE_H, art_h, gap }
    }

    fn pitch(self) -> f32 {
        self.w + self.gap
    }
}

/// Where a shelf's sideways scroll stood last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RowScroll {
    pub(crate) offset: f32,
    pub(crate) max: f32,
    pub(crate) view: f32,
    pub(crate) pitch: f32,
}

impl RowScroll {
    /// The offset one page on (`dir` 1) or back (-1), on a card's edge.
    fn paged(self, dir: f32) -> f32 {
        let pitch = self.pitch.max(1.0);
        let page = ((self.view / pitch).floor() * pitch).max(pitch);
        let target = ((self.offset + dir * page) / pitch).round() * pitch;
        target.clamp(0.0, self.max)
    }
}

/// What the shelves view found this frame.
#[derive(Default)]
pub(crate) struct ShelfResult {
    pub(crate) opened: Option<(usize, usize)>,
    pub(crate) hovered: Option<(usize, usize)>,
    /// A chevron paged a shelf: focus the first card now in view.
    pub(crate) paged: Option<(usize, usize)>,
    pub(crate) scrolls: Vec<RowScroll>,
}

/// A chevron beside a shelf's heading: a round button a finger can reach.
fn chevron(ui: &mut egui::Ui, glyph: &str, enabled: bool, colour: egui::Color32, hint: &str) -> bool {
    let text = egui::RichText::new(glyph).size(24.0).strong().color(if enabled { colour } else { with_alpha(colour, 70) });
    ui.add_enabled(
        enabled,
        egui::Button::new(text)
            .min_size(egui::Vec2::splat(crate::ui_safe_area::HIT))
            .corner_radius(egui::CornerRadius::same((crate::ui_safe_area::HIT / 2.0) as u8))
            .fill(brand::SURFACE)
            .stroke(egui::Stroke::new(1.0_f32, with_alpha(colour, if enabled { 140 } else { 50 }))),
    )
    .on_hover_text(hint)
    .clicked()
}

pub(crate) fn draw_shelves(
    ui: &mut egui::Ui,
    rows: &[BuiltRow],
    focus: (usize, usize),
    scroll_to_focus: bool,
    icons: &[egui::TextureId],
    art: &HashMap<String, egui::TextureId>,
    last: &[RowScroll],
) -> ShelfResult {
    let mut out = ShelfResult::default();
    let still = crate::egui_integration::reduce_motion(ui.ctx());
    let pointer_moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    egui::ScrollArea::vertical().id_salt("trials_gallery_rows").auto_shrink([false, false]).show(ui, |ui| {
        let size = CardSize::for_width(ui.available_width());
        // Keyboard focus lands a card on a page edge on a phone, a little inside on a desktop.
        let peek = if size == CardSize::WIDE { 28.0 } else { EDGE };
        // The page's visible height: a focused card brings its heading along only when both fit.
        let view_h = ui.clip_rect().height();
        for (ri, row) in rows.iter().enumerate() {
            let colour = rgb(row.kind.color_rgb());
            let was = last.get(ri).copied().unwrap_or_default();
            let mut jump = None;
            ui.add_space(6.0);
            let head_top = ui.cursor().min.y;
            ui.horizontal(|ui| {
                // Chevrons are finger-sized; a heading without them stays short.
                ui.set_min_height(if was.max > 0.5 { crate::ui_safe_area::HIT } else { 30.0 });
                emblem::show(ui, row.kind, 24.0);
                ui.add_space(2.0);
                ui.label(egui::RichText::new(row.kind.title()).size(20.0).strong().color(colour));
                if was.max > 0.5 {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(EDGE);
                        if chevron(ui, "\u{203A}", was.offset < was.max - 0.5, colour, "More this way") {
                            jump = Some(was.paged(1.0));
                        }
                        if chevron(ui, "\u{2039}", was.offset > 0.5, colour, "Back this way") {
                            jump = Some(was.paged(-1.0));
                        }
                    });
                }
            });
            if let Some(t) = jump
                && !row.cards.is_empty()
            {
                let col = ((t / size.pitch()).round() as usize).min(row.cards.len() - 1);
                out.paged = Some((ri, col));
            }
            let mut area = egui::ScrollArea::horizontal().id_salt(("trials_gallery_row", ri)).auto_shrink([false, true]);
            if let Some(t) = jump {
                area = area.horizontal_scroll_offset(t);
            }
            let mut page_target = None;
            let shown = area.show(ui, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = size.gap;
                    ui.add_space(EDGE);
                    for (ci, card) in row.cards.iter().enumerate() {
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(size.w, size.h), egui::Sense::click());
                        let is_focus = focus == (ri, ci);
                        let lift = if still {
                            0.0
                        } else {
                            ui.ctx().animate_bool_with_time_and_easing(
                                resp.id, is_focus, 0.14, egui::emath::easing::cubic_out,
                            )
                        };
                        if resp.clicked() {
                            out.opened = Some((ri, ci));
                        }
                        if resp.hovered() && pointer_moved {
                            out.hovered = Some((ri, ci));
                        }
                        if is_focus && scroll_to_focus {
                            // Along the shelf here; down the page below, once this shelf's
                            // own scroll has taken (and dropped) both targets.
                            let mut want = egui::Rect::from_min_max(
                                egui::pos2(rect.min.x - peek, head_top),
                                rect.max + egui::vec2(peek, 8.0),
                            );
                            if want.height() > view_h {
                                want = rect.expand2(egui::vec2(peek, 4.0));
                            }
                            ui.scroll_to_rect(want, None);
                            page_target = Some(want);
                        }
                        // Only a card on screen is painted (its lift and focus ring
                        // reach a little past it): the shelves hold every trial,
                        // and an off-screen card's figures cost every frame.
                        if ui.is_rect_visible(rect.expand(PAINT_MARGIN)) {
                            paint_card(ui.painter(), rect, card, lift, icons, art.get(card.token).copied(), size);
                            if still && is_focus {
                                steady_focus(ui.painter(), rect, 12);
                            }
                        }
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    }
                    // Frosted nudges toward what is still hidden: look, don't click.
                    for hint in &row.hints {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(size.w, size.h), egui::Sense::hover());
                        let resp = ui.interact(rect, egui::Id::new(("trial_hint", hint.token)), egui::Sense::hover());
                        if ui.is_rect_visible(rect.expand(PAINT_MARGIN)) {
                            paint_hint_card(ui.painter(), rect, hint, row.kind, resp.hovered(), icons, size);
                        }
                    }
                    if !row.cards.is_empty() || !row.hints.is_empty() {
                        // Back from the last gap to the same narrow end as the start.
                        ui.add_space(EDGE - size.gap);
                    }
                });
                ui.add_space(10.0);
            });
            if let Some(want) = page_target {
                ui.scroll_to_rect(want, None);
            }
            out.scrolls.push(RowScroll {
                offset: shown.state.offset.x,
                max: (shown.content_size.x - shown.inner_rect.width()).max(0.0),
                view: shown.inner_rect.width(),
                pitch: size.pitch(),
            });
        }
        ui.add_space(16.0);
    });
    out
}

/// Paint one card. `lift` runs 0..1 (eased): the card grows and its shadow deepens.
fn paint_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    card: &Card,
    lift: f32,
    icons: &[egui::TextureId],
    postcard: Option<egui::TextureId>,
    size: CardSize,
) {
    let shelf = rgb(card.row.color_rgb());
    let r = egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 + LIFT_SCALE * lift));
    let cr = egui::CornerRadius::same(12);
    painter.add(
        egui::Shadow {
            offset: [0, (3.0 + 7.0 * lift) as i8],
            blur: (6.0 + 14.0 * lift) as u8,
            spread: 0,
            color: egui::Color32::from_black_alpha((70.0 + 80.0 * lift) as u8),
        }
        .as_shape(r, cr),
    );
    painter.rect_filled(r, cr, brand::SURFACE);
    let art_rect = egui::Rect::from_min_size(r.min, egui::vec2(r.width(), r.height() * size.art_h / size.h));
    paint_art(painter, art_rect, [12.0, 12.0, 0.0, 0.0], &card.art, shelf, card.row, icons, postcard);
    // The shelf-colour band between picture and title.
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(r.min.x, art_rect.max.y), egui::vec2(r.width(), 3.0)),
        0.0,
        shelf,
    );
    // Title under the art: up to two lines.
    let mut job = egui::text::LayoutJob::simple(
        card.title.clone(),
        egui::FontId::proportional(15.0),
        TEXT,
        r.width() - 20.0,
    );
    job.wrap.max_rows = 2;
    let galley = painter.layout_job(job);
    painter.galley(egui::pos2(r.min.x + 10.0, art_rect.max.y + 9.0), galley, TEXT);
    // Frame in the shelf colour: soft at rest, full when lifted.
    painter.rect_stroke(
        r,
        cr,
        egui::Stroke::new(2.0_f32, mix(mix(brand::BORDER, shelf, 0.55), shelf, lift)),
        egui::StrokeKind::Inside,
    );
    if card.done || postcard.is_some() {
        paint_done_mark(painter, egui::pos2(r.max.x - 18.0, r.min.y + 18.0));
    }
    if card.is_new {
        paint_new_badge(painter, egui::pos2(r.min.x + 9.0, r.min.y + 9.0));
    }
}

/// The quiet "New" mark: a small warm pill in a card's top-left corner.
fn paint_new_badge(painter: &egui::Painter, top_left: egui::Pos2) {
    let galley = painter.layout_no_wrap(
        "New".to_string(),
        egui::FontId::proportional(12.0),
        brand::DEEP_FRONTIER,
    );
    let pill = egui::Rect::from_min_size(top_left, galley.size() + egui::vec2(16.0, 6.0));
    painter.rect_filled(pill.translate(egui::vec2(0.0, 1.5)), egui::CornerRadius::same(9), egui::Color32::from_black_alpha(80));
    painter.rect_filled(pill, egui::CornerRadius::same(9), brand::LANTERN);
    painter.galley(pill.min + egui::vec2(8.0, 3.0), galley, brand::DEEP_FRONTIER);
}

/// Paint a frosted hint card: the hidden trial's picture under a milky veil,
/// no title, one italic line of nudge. It is a hint, not a button: hovering
/// only warms its frame a little.
fn paint_hint_card(
    painter: &egui::Painter,
    rect: egui::Rect,
    hint: &HintCard,
    kind: RowKind,
    hovered: bool,
    icons: &[egui::TextureId],
    size: CardSize,
) {
    let shelf = rgb(kind.color_rgb());
    let cr = egui::CornerRadius::same(12);
    painter.add(
        egui::Shadow { offset: [0, 3], blur: 6, spread: 0, color: egui::Color32::from_black_alpha(60) }
            .as_shape(rect, cr),
    );
    painter.rect_filled(rect, cr, brand::SURFACE);
    let art_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), rect.height() * size.art_h / size.h));
    paint_art(painter, art_rect, [12.0, 12.0, 0.0, 0.0], &hint.art, shelf, kind, icons, None);
    // The frost: a milky veil, with a few soft pale pools in it.
    let veil_cr = egui::CornerRadius { nw: 12, ne: 12, se: 0, sw: 0 };
    let veil = mix(mix(brand::SURFACE, shelf, 0.25), egui::Color32::WHITE, 0.5);
    painter.rect_filled(art_rect, veil_cr, with_alpha(veil, if hovered { 190 } else { 205 }));
    let frost = painter.with_clip_rect(art_rect);
    let c = art_rect.center();
    for (dx, dy, rad, a) in [(-0.26, -0.12, 0.34, 26u8), (0.22, 0.1, 0.4, 22), (0.02, -0.34, 0.24, 20)] {
        frost.circle_filled(
            c + egui::vec2(art_rect.width() * dx, art_rect.height() * dy),
            art_rect.height() * rad,
            with_alpha(egui::Color32::WHITE, a),
        );
    }
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(rect.min.x, art_rect.max.y), egui::vec2(rect.width(), 3.0)),
        0.0,
        with_alpha(shelf, 90),
    );
    // The hint, in italics.
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = rect.width() - 20.0;
    job.wrap.max_rows = 2;
    job.append(
        &hint.hint,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(15.0),
            color: if hovered { TEXT } else { MUTED },
            italics: true,
            ..Default::default()
        },
    );
    let galley = painter.layout_job(job);
    painter.galley(egui::pos2(rect.min.x + 10.0, art_rect.max.y + 8.0), galley, MUTED);
    painter.rect_stroke(
        rect,
        cr,
        egui::Stroke::new(
            1.5_f32,
            with_alpha(mix(brand::BORDER, shelf, if hovered { 0.7 } else { 0.25 }), if hovered { 230 } else { 150 }),
        ),
        egui::StrokeKind::Inside,
    );
}

