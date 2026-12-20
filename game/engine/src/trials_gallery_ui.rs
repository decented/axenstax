//! The lobby's Trials gallery, drawn: a full-screen shelf of big picture cards
//! and a hero view for one opened card. It replaces the old 272-px text column
//! (design: `docs/vision/trials-two-acts.md` Part C, §C.2 in the internal repo).
//!
//! Principles it keeps: a trial is a place you look into, not a row you read;
//! no counts, totals, percentages or "x of y" anywhere; the shelves are shown
//! in a fixed order and nothing is ranked. The data side (rows, card art,
//! built cards) is `trials_gallery`; Play returns the same `MenuAction` the old
//! column did.

use std::collections::HashMap;

use crate::brand;
use crate::menu::MenuAction;
use crate::postcard::Postcard;
use crate::trials::{TrialBests, TrialType};
use crate::trials_diorama_ui::{paint_backdrop, paint_diorama};
use crate::trials_gallery::{build_rows, BuiltRow, Card, CardArt, HintCard, RowKind};

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// The gallery's state, held on `MenuState`. Closed by default.
#[derive(Default)]
pub struct GalleryState {
    built: Option<Vec<BuiltRow>>,
    /// The opened card, as (row, column), when the hero view is showing.
    hero: Option<(usize, usize)>,
    /// The focused card, as (row, column).
    focus: (usize, usize),
    /// Set when the keyboard moved focus: scroll it into view once.
    scroll_to_focus: bool,
    /// Set when the hero just opened: give the Play button keyboard focus.
    hero_fresh: bool,
    /// When (egui time, seconds) a card was opened by a click, so a second
    /// click right after it plays the trial without the hero.
    hero_opened_at: Option<f64>,
    /// Every kept postcard, newest first (read when the gallery opens).
    pub(crate) postcards: Vec<Postcard>,
    /// Textures made from `postcards` (by index) the first time each is drawn;
    /// `None` when one would not decode.
    textures: HashMap<usize, Option<egui::TextureHandle>>,
    /// The album, when it is open over the shelves.
    pub(crate) album: Option<crate::trials_album_ui::AlbumView>,
    /// The bests the shelves were built from; opening a "New" card is
    /// remembered here (and saved, when `persist`).
    bests: TrialBests,
    /// Write `bests` back to the profile when a card is first opened (false
    /// for the screenshot fixtures, which must not touch the profile).
    persist: bool,
    /// Each shelf's sideways scroll as last drawn, for its chevrons.
    row_scroll: Vec<shelves::RowScroll>,
}

impl GalleryState {
    pub(crate) fn bests(&self) -> &TrialBests {
        &self.bests
    }

    pub fn is_open(&self) -> bool {
        self.built.is_some()
    }

    /// Open the gallery on its first card. Reads the player's bests and
    /// postcards afresh.
    pub fn open(&mut self) {
        self.open_with(TrialBests::load(), crate::postcard::load_all());
        self.persist = true;
    }

    /// Open the gallery over these bests and postcards (the screenshot path
    /// passes fixtures, so nothing is read from or written to the profile).
    pub fn open_with(&mut self, bests: TrialBests, mut postcards: Vec<Postcard>) {
        crate::postcard::sort_newest_first(&mut postcards);
        let rows = build_rows(&bests);
        self.focus = (rows.iter().position(|r| !r.cards.is_empty()).unwrap_or(0), 0);
        self.built = Some(rows);
        self.bests = bests;
        self.persist = false;
        self.postcards = postcards;
        self.textures.clear();
        self.album = None;
        self.hero = None;
        self.scroll_to_focus = false;
    }

    /// Rebuild the shelves from the bests held now (the "Show every trial"
    /// switch changed). Focus stays where it was when that card still exists.
    fn rebuild(&mut self) {
        let rows = build_rows(&self.bests);
        let (r, c) = self.focus;
        self.focus = if rows.get(r).is_some_and(|row| c < row.cards.len()) {
            (r, c)
        } else {
            (rows.iter().position(|row| !row.cards.is_empty()).unwrap_or(0), 0)
        };
        self.built = Some(rows);
        self.hero = None;
        self.scroll_to_focus = true;
    }

    /// An opened hero view clears its card's "New" mark, remembered (and
    /// saved once) so it stays gone.
    fn note_hero_opened(&mut self) {
        let Some((r, c)) = self.hero else { return };
        let Some(card) = self.built.as_mut().and_then(|rows| rows.get_mut(r)?.cards.get_mut(c)) else {
            return;
        };
        if !card.is_new {
            return;
        }
        card.is_new = false;
        if self.bests.mark_card_opened(card.token) && self.persist {
            self.bests.save();
        }
    }

    /// Back to the world list.
    pub fn close(&mut self) {
        self.built = None;
        self.hero = None;
        self.album = None;
        self.postcards.clear();
        self.textures.clear();
    }

    /// Open the album over the gallery.
    pub fn open_album(&mut self) {
        self.album = Some(crate::trials_album_ui::AlbumView::default());
    }

    /// Show one trial's hero view in an open gallery (the screenshot path).
    /// `key` is `"race:<id>"` or `"ch:<token>"` (a bare token means the
    /// challenge). Unknown keys leave the gallery on its shelves.
    pub fn focus_hero(&mut self, key: &str) {
        let key = &if key.contains(':') { key.to_string() } else { format!("ch:{key}") };
        let found = self.built.as_ref().and_then(|rows| {
            rows.iter().enumerate().find_map(|(r, row)| {
                row.cards.iter().position(|c| c.key == *key).map(|c| (r, c))
            })
        });
        if let Some(pos) = found {
            self.focus = pos;
            self.hero = Some(pos);
            self.hero_fresh = true;
        }
    }

    /// The texture for postcard `i`, made on first use.
    pub(crate) fn postcard_texture(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureId> {
        if !self.textures.contains_key(&i) {
            let tex = self
                .postcards
                .get(i)
                .and_then(|p| crate::postcard_flow::texture_from_png(ctx, &format!("postcard_{i}"), &p.png));
            self.textures.insert(i, tex);
        }
        self.textures.get(&i).and_then(|t| t.as_ref().map(|t| t.id()))
    }

    /// Each trial's newest postcard, as a texture, keyed by token.
    fn newest_textures(&mut self, ctx: &egui::Context) -> HashMap<String, egui::TextureId> {
        let mut firsts: Vec<(String, usize)> = Vec::new();
        for (i, p) in self.postcards.iter().enumerate() {
            if !firsts.iter().any(|(t, _)| *t == p.token) {
                firsts.push((p.token.clone(), i));
            }
        }
        firsts
            .into_iter()
            .filter_map(|(token, i)| self.postcard_texture(ctx, i).map(|t| (token, t)))
            .collect()
    }

    /// A trial's title by token, for the album's captions.
    pub(crate) fn title_of(&self, token: &str) -> Option<String> {
        self.built.as_ref()?.iter().flat_map(|r| &r.cards).find(|c| c.token == token).map(|c| c.title.clone())
    }
}

/// What a gallery frame asks of the lobby.
pub struct GalleryOutput {
    /// Play (or ghost export / import) pressed: hand to the caller as usual.
    pub action: MenuAction,
    /// "How it works" pressed: open the info modal for this trial key.
    pub how_it_works: Option<String>,
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

const CARD_W: f32 = 200.0;
const CARD_H: f32 = 150.0;
/// Height of the picture part of a card; the rest is the title.
const ART_H: f32 = 104.0;
const CARD_GAP: f32 = 16.0;
/// A second click this soon after opening a card plays it.
const DOUBLE_CLICK_SECS: f64 = 0.6;
/// How much a lifted card grows.
const LIFT_SCALE: f32 = 0.06;

const TEXT: egui::Color32 = brand::STONE;
const MUTED: egui::Color32 = brand::MUTED_TEXT;
const RIVAL_ORANGE: egui::Color32 = egui::Color32::from_rgb(255, 165, 60);
const DONE_GREEN: egui::Color32 = egui::Color32::from_rgb(110, 200, 120);

fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

fn mix(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn with_alpha(c: egui::Color32, a: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// The art backdrop's two colours: light at the top, deeper at the bottom, both
/// the shelf's colour over the surface.
fn backdrop_colours(shelf: egui::Color32) -> (egui::Color32, egui::Color32) {
    (
        mix(mix(brand::SURFACE, shelf, 0.48), egui::Color32::WHITE, 0.07),
        mix(brand::SURFACE, shelf, 0.17),
    )
}

/// Paint a card's picture into `rect`: a shelf-coloured gradient (rounded by
/// `radii`, nw/ne/se/sw), then the picture: an isometric block diorama, a flat
/// swatch, or the shelf's emblem. This is the one place the picture is made, so
/// real arena art can replace it here later without touching the layout.
pub(crate) fn paint_art(
    painter: &egui::Painter,
    rect: egui::Rect,
    radii: [f32; 4],
    art: &CardArt,
    shelf: egui::Color32,
    kind: RowKind,
    icons: &[egui::TextureId],
    postcard: Option<egui::TextureId>,
) {
    let (top, bottom) = backdrop_colours(shelf);
    paint_backdrop(painter, rect, radii, top, bottom);
    let centre = rect.center();
    let icon_px = rect.height() * 0.62;
    // A soft glow behind the picture lifts dark textures off the backdrop.
    painter.circle_filled(centre, rect.height() * 0.46, with_alpha(egui::Color32::WHITE, 9));
    painter.circle_filled(centre, rect.height() * 0.32, with_alpha(egui::Color32::WHITE, 10));
    match art {
        CardArt::Diorama(cubes) => {
            paint_diorama(painter, rect, cubes, icons, DIORAMA_MAX_SCALE);
        }
        CardArt::Swatch { rgb: c } => {
            let base = rgb(*c);
            let r = egui::Rect::from_center_size(centre, egui::Vec2::splat(icon_px * 0.82));
            let cr = egui::CornerRadius::same(10);
            painter.rect_filled(
                r.translate(egui::vec2(0.0, 4.0)),
                cr,
                egui::Color32::from_black_alpha(70),
            );
            painter.rect_filled(r, cr, base);
            let inner = r.shrink(r.width() * 0.16);
            painter.rect_filled(inner, egui::CornerRadius::same(6), mix(base, egui::Color32::WHITE, 0.22));
            painter.rect_stroke(
                r,
                cr,
                egui::Stroke::new(2.0_f32, mix(base, egui::Color32::BLACK, 0.45)),
                egui::StrokeKind::Inside,
            );
        }
        CardArt::Shelf => {
            let side = emblem::crisp_side(icon_px * 0.9);
            emblem::paint(painter, egui::Rect::from_center_size(centre, egui::Vec2::splat(side)), emblem::for_row(kind), 1.0);
        }
    }
    // A finished trial keeps its cover; its newest postcard sits in a corner.
    if let Some(tex) = postcard {
        paint_postcard_inset(painter, rect, tex);
    }
}

/// A postcard's small inset on a card's picture: 54 x 32 on a shelf card (larger,
/// in proportion, on a bigger picture), bottom left, with a paper edge.
pub(crate) fn postcard_inset_rect(rect: egui::Rect) -> egui::Rect {
    let k = (rect.height() / ART_H).clamp(0.5, 2.0);
    let size = egui::vec2(54.0, 32.0) * k;
    let m = 7.0 * k;
    egui::Rect::from_min_size(egui::pos2(rect.min.x + m, rect.max.y - m - size.y), size)
}

fn paint_postcard_inset(painter: &egui::Painter, rect: egui::Rect, tex: egui::TextureId) {
    if rect.height() < 48.0 {
        return;
    }
    let inset = postcard_inset_rect(rect);
    let paper = inset.expand(2.0);
    painter.rect_filled(paper.translate(egui::vec2(1.0, 2.0)), egui::CornerRadius::same(4), egui::Color32::from_black_alpha(90));
    painter.rect_filled(paper, egui::CornerRadius::same(4), egui::Color32::from_rgb(255, 240, 201));
    paint_picture(painter, inset, [3.0; 4], tex);
}

/// The part of a 16:9 postcard that covers a rect of another aspect (centred).
pub(crate) fn cover_uv(rect: egui::Rect) -> egui::Rect {
    let img = crate::postcard::POSTCARD_W as f32 / crate::postcard::POSTCARD_H as f32;
    let want = rect.width() / rect.height().max(1.0);
    if want > img {
        let h = img / want;
        egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - h / 2.0), egui::pos2(1.0, 0.5 + h / 2.0))
    } else {
        let w = want / img;
        egui::Rect::from_min_max(egui::pos2(0.5 - w / 2.0, 0.0), egui::pos2(0.5 + w / 2.0, 1.0))
    }
}

/// Paint a postcard filling `rect` (cropped to cover it), rounded by `radii`.
pub(crate) fn paint_picture(painter: &egui::Painter, rect: egui::Rect, radii: [f32; 4], tex: egui::TextureId) {
    let cr = egui::CornerRadius {
        nw: radii[0] as u8,
        ne: radii[1] as u8,
        se: radii[2] as u8,
        sw: radii[3] as u8,
    };
    painter.add(egui::Shape::Rect(
        egui::epaint::RectShape::filled(rect, cr, egui::Color32::WHITE).with_texture(tex, cover_uv(rect)),
    ));
}

/// A lone block is drawn no taller than this fraction of the art's height.
const DIORAMA_MAX_SCALE: f32 = 0.36;

/// A small "done" mark in a card's corner.
fn paint_done_mark(painter: &egui::Painter, centre: egui::Pos2) {
    painter.circle_filled(centre, 11.0, DONE_GREEN);
    painter.circle_stroke(centre, 11.0, egui::Stroke::new(1.5_f32, egui::Color32::from_black_alpha(90)));
    painter.add(egui::Shape::line(
        vec![
            centre + egui::vec2(-5.0, 0.0),
            centre + egui::vec2(-1.5, 4.0),
            centre + egui::vec2(5.0, -4.0),
        ],
        egui::Stroke::new(2.5_f32, egui::Color32::WHITE),
    ));
}

/// Make focus visible without moving the picture, even in a monochrome view.
pub(crate) fn steady_focus(painter: &egui::Painter, rect: egui::Rect, radius: u8) {
    painter.rect_stroke(rect, egui::CornerRadius::same(radius),
        egui::Stroke::new(3.0_f32, brand::STONE), egui::StrokeKind::Inside);
    painter.rect_stroke(rect.shrink(3.0), egui::CornerRadius::same(radius.saturating_sub(3)),
        egui::Stroke::new(1.5_f32, brand::DEEP_FRONTIER), egui::StrokeKind::Inside);
}

mod shelves;
use shelves::{ShelfResult, draw_shelves};
mod tile;
pub use tile::{TileHit, draw_trials_tile};
pub(crate) mod emblem;

/// The quiet per-device switch's label.
pub const SHOW_EVERY_TRIAL: &str = "Show every trial";

/// What the hero view found this frame.
#[derive(Default)]
pub(crate) struct HeroResult {
    pub(crate) action: Option<MenuAction>,
    pub(crate) how_it_works: bool,
}

mod hero;
pub(crate) use hero::draw_hero;

/// Draw the gallery full-screen for one frame. `modal_open` is true while the
/// "How it works" modal is up: the gallery then ignores the keyboard so Escape
/// closes only the modal.
pub fn draw(
    ctx: &egui::Context,
    st: &mut GalleryState,
    icons: &[egui::TextureId],
    modal_open: bool,
) -> GalleryOutput {
    let mut out = GalleryOutput { action: MenuAction::None, how_it_works: None };
    if st.is_open() && st.album.is_some() {
        crate::trials_album_ui::draw(ctx, st, modal_open);
        return out;
    }
    let Some(row_lens) = st.built.as_ref().map(|rows| rows.iter().map(|r| r.cards.len()).collect::<Vec<_>>()) else {
        return out;
    };

    // Keyboard. Arrows move between and across rows, Enter opens, Escape backs out.
    if !modal_open {
        let none = egui::Modifiers::NONE;
        if st.hero.is_some() {
            if ctx.input_mut(|i| i.consume_key(none, egui::Key::Escape)) {
                st.hero = None;
            }
        } else {
            let (esc, enter, left, right, up, down) = ctx.input_mut(|i| {
                (
                    i.consume_key(none, egui::Key::Escape),
                    i.consume_key(none, egui::Key::Enter),
                    i.consume_key(none, egui::Key::ArrowLeft),
                    i.consume_key(none, egui::Key::ArrowRight),
                    i.consume_key(none, egui::Key::ArrowUp),
                    i.consume_key(none, egui::Key::ArrowDown),
                )
            });
            if esc {
                st.close();
                return out;
            }
            let (mut r, mut c) = st.focus;
            let last_row = row_lens.len().saturating_sub(1);
            if left {
                c = c.saturating_sub(1);
            }
            if right {
                c = (c + 1).min(row_lens[r].saturating_sub(1));
            }
            // A row can hold only frosted hints (no card to focus): skip it.
            if up && let Some(n) = (0..r).rev().find(|&n| row_lens[n] > 0) {
                r = n;
            }
            if down && let Some(n) = (r + 1..=last_row).find(|&n| row_lens[n] > 0) {
                r = n;
            }
            c = c.min(row_lens[r].saturating_sub(1));
            if (r, c) != st.focus {
                st.focus = (r, c);
                st.scroll_to_focus = true;
            }
            if enter && row_lens.get(r).is_some_and(|&count| c < count) {
                st.hero = Some(st.focus);
                st.hero_fresh = true;
            }
        }
    }

    let art = st.newest_textures(ctx);
    let mut back = false;
    let mut album = false;
    let mut island = false;
    let mut switch: Option<bool> = None;
    let mut shelf_result = ShelfResult::default();
    let mut hero_result = HeroResult::default();
    let hero_pos = st.hero;
    let fresh = std::mem::take(&mut st.hero_fresh);
    let scroll_to_focus = std::mem::take(&mut st.scroll_to_focus);
    let focus = st.focus;
    let last_scrolls = std::mem::take(&mut st.row_scroll);
    let mut drew_shelves = false;

    #[allow(deprecated)]
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(brand::DEEP_FRONTIER))
        .show(ctx, |ui| crate::ui_safe_area::inside(ui, |ui| {
            // Short portrait rows must leave the gallery exits reachable.
            let stacked = ui.available_width() < 420.0;
            let mut links = |ui: &mut egui::Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Album").size(15.0).color(TEXT))
                                .min_size(egui::vec2(0.0, crate::ui_safe_area::HIT))
                                .corner_radius(egui::CornerRadius::same(6)),
                        )
                        .on_hover_text("Every postcard from the trials you have finished.")
                        .clicked()
                    {
                        album = true;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Walk the island").size(15.0).color(TEXT))
                                .min_size(egui::vec2(0.0, crate::ui_safe_area::HIT))
                                .corner_radius(egui::CornerRadius::same(6)),
                        )
                        .on_hover_text("A little island with a doorway for each trial you can play.")
                        .clicked()
                    {
                        island = true;
                    }
                });
            };
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("\u{2039}  Back").size(15.0).color(TEXT))
                            .min_size(egui::vec2(0.0, crate::ui_safe_area::HIT))
                            .corner_radius(egui::CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    back = true;
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Trials").size(26.0).strong().color(brand::COPPER));
                if !stacked {
                    links(ui);
                }
            });
            if stacked {
                ui.horizontal(links);
            }
            let Some(rows) = st.built.as_ref() else { return };
            match hero_pos.and_then(|(r, c)| rows.get(r).and_then(|row| row.cards.get(c))) {
                Some(card) => {
                    hero_result = draw_hero(ui, card, icons, fresh, art.get(card.token).copied(), true)
                }
                None => {
                    // The line and the quiet switch share a row when there is room (a landscape
                    // phone keeps its height for the shelves).
                    let mut line_and_switch = |ui: &mut egui::Ui| {
                        ui.label(egui::RichText::new("Pick one to look into it, then play.").size(15.0).color(MUTED));
                        let mut on = crate::graphics_settings::show_every_trial();
                        ui.scope(|ui| {
                            ui.spacing_mut().interact_size.y = crate::ui_safe_area::HIT;
                            if ui
                                .checkbox(&mut on, egui::RichText::new(SHOW_EVERY_TRIAL).size(15.0).color(MUTED))
                                .on_hover_text("Opens every trial on this device. It does not change your progress.")
                                .changed()
                            {
                                switch = Some(on);
                            }
                        });
                    };
                    if stacked {
                        line_and_switch(ui);
                    } else {
                        ui.horizontal(|ui| {
                            ui.set_min_height(crate::ui_safe_area::HIT);
                            line_and_switch(ui);
                        });
                    }
                    shelf_result = draw_shelves(ui, rows, focus, scroll_to_focus, icons, &art, &last_scrolls);
                    drew_shelves = true;
                }
            }
        }));

    st.row_scroll = if drew_shelves { std::mem::take(&mut shelf_result.scrolls) } else { last_scrolls };
    if modal_open {
        return out;
    }
    if album {
        st.open_album();
        return out;
    }
    if island {
        out.action = MenuAction::PlayScenario { def: Box::new(crate::scenario::trials_island_def()) };
        return out;
    }
    if back {
        if st.hero.is_some() {
            st.hero = None;
        } else {
            st.close();
            return out;
        }
    }
    if let Some(on) = switch {
        crate::graphics_settings::set_show_every_trial(on);
        st.rebuild();
    }
    if let Some(pos) = shelf_result.hovered {
        st.focus = pos;
    }
    if let Some(pos) = shelf_result.paged {
        st.focus = pos;
    }
    if let Some(pos) = shelf_result.opened {
        st.focus = pos;
        st.hero = Some(pos);
        st.hero_fresh = true;
    }
    st.note_hero_opened();
    if let Some(a) = hero_result.action {
        out.action = a;
    }
    // A second click right after opening a card plays it, hero skipped.
    let now = ctx.input(|i| i.time);
    if let Some(at) = st.hero_opened_at
        && now - at > DOUBLE_CLICK_SECS
    {
        st.hero_opened_at = None;
    }
    if shelf_result.opened.is_some() {
        st.hero_opened_at = Some(now);
    } else if st.hero_opened_at.is_some()
        && matches!(out.action, MenuAction::None)
        && ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
        && let Some(card) = st.hero.and_then(|(r, c)| st.built.as_ref()?.get(r)?.cards.get(c))
    {
        out.action = MenuAction::PlayScenario { def: Box::new(card.def.clone()) };
    }
    // "Play again" is remembered once the trial has started in its world
    // (`GameState::note_trial_started`), not here.
    if matches!(out.action, MenuAction::PlayScenario { .. }) {
        st.hero_opened_at = None;
    }
    if hero_result.how_it_works
        && let Some(card) = hero_pos.and_then(|(r, c)| st.built.as_ref()?.get(r)?.cards.get(c))
    {
        out.how_it_works = Some(card.key.clone());
    }
    out
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
pub(crate) mod shots;

#[cfg(test)]
mod tests {
    #[test]
    fn no_counts_or_money_words_in_the_gallery_copy() {
        // The gallery never shows how many there are, nor frames play as money.
        for src in [
            include_str!("trials_gallery_ui.rs"),
            include_str!("trials_gallery_ui/hero.rs"),
            include_str!("trials_gallery.rs"),
            include_str!("trials_album_ui.rs"),
            include_str!("postcard.rs"),
            include_str!("postcard_flow.rs"),
            include_str!("trials_island_ui.rs"),
            include_str!("trials_island_flow.rs"),
            include_str!("trials_island_build.rs"),
            include_str!("trials_island_layout.rs"),
        ] {
            let body = src.split("#[cfg(test)]").next().unwrap();
            let hits = crate::copy_lint::banned_in(body, crate::copy_lint::BANNED_MONEY_WORDS);
            assert!(hits.is_empty(), "money words in gallery copy: {hits:?}");
            for bad in [" of {", "{}%", "{}/{}", "{} of"] {
                assert!(!body.contains(bad), "gallery copy must not show counts ({bad})");
            }
        }
    }
}
