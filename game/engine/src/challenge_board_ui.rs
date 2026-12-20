//! The Trials board (feature-coverage Phase 6, Solo Buildout Wave 6).
//!
//! The in-game **menu** for the trial system (`scenario.rs`): the J-key board
//! lists the trials the gallery lists, shelf by shelf with short titles (and
//! every one when the gallery's "Show every trial" switch is on), and starts
//! one on click. Pure render: it returns which challenge to start (by its
//! `scenario` name) + a close request; the game loop owns the provisioning
//! (`GameState::start_scenario`) so the board and the `/scenario` command can't
//! drift.

use crate::brand;
use crate::trials_gallery::CardArt;
use crate::window_pad;
use egui::RichText;
use std::collections::HashMap;
use std::sync::Arc;

/// What the board is asking the game loop to do this frame.
#[derive(Default)]
pub struct ChallengeBoardResult {
    /// The challenge `name` (the `/scenario <name>` key) the player chose to
    /// start, if any.
    pub start: Option<String>,
    pub close_requested: bool,
}

/// One row of the board, as the caller supplies it.
pub struct ChallengeRow {
    /// The `/scenario <name>` key (stable id used to start it).
    pub name: &'static str,
    /// The human display name.
    pub display: String,
}

/// The window's title, and the line under it.
pub const BOARD_TITLE: &str = "Trials";
pub const BOARD_PICK: &str = "Pick a trial";

/// The board's rows for these bests: what the gallery lists (see
/// `trials_gallery::board_rows`), in gallery order.
pub fn board_rows(bests: &crate::trials::TrialBests) -> Vec<ChallengeRow> {
    crate::trials_gallery::board_rows(bests, crate::graphics_settings::show_every_trial())
        .into_iter()
        .map(|(name, display, _)| ChallengeRow { name, display })
        .collect()
}

/// The shelf a row sits on, for its header.
#[cfg(test)]
fn shelf_of(name: &str) -> &'static str {
    kind_of(name).map_or("", |k| k.title())
}

/// The gallery row a board row belongs to (its colour and emblem).
fn kind_of(name: &str) -> Option<crate::trials_gallery::RowKind> {
    crate::trials::TRIAL_ORDER
        .iter()
        .find(|(_, r)| matches!(r, crate::trials::TrialRef::Challenge(t) if *t == name))
        .map(|(t, r)| crate::trials_gallery::row_kind_of(*t, *r))
}

/// Every challenge's card picture by token, made once and kept on the context.
fn card_arts(ctx: &egui::Context) -> Arc<HashMap<&'static str, CardArt>> {
    let id = egui::Id::new("trials_board_card_arts");
    if let Some(arts) = ctx.data(|d| d.get_temp::<Arc<HashMap<&'static str, CardArt>>>(id)) {
        return arts;
    }
    let arts: Arc<HashMap<&'static str, CardArt>> = Arc::new(
        crate::trials_gallery::build_rows_with(&crate::trials::TrialBests::default(), true)
            .into_iter()
            .flat_map(|r| r.cards)
            .filter(|c| c.race_id.is_none())
            .map(|c| (c.token, c.art))
            .collect(),
    );
    ctx.data_mut(|d| d.insert_temp(id, arts.clone()));
    arts
}

/// The board's widest, and the room it leaves round itself.
const MAX_W: f32 = 520.0;
const MARGIN: f32 = 16.0;
/// One row: a little picture, the title, and Start.
const ROW_H: f32 = 48.0;
const THUMB: egui::Vec2 = egui::vec2(48.0, 32.0);
const START_W: f32 = 76.0;

/// Render the Trials board: a panel in the middle of the screen over a dimmed
/// game, the trials shelf by shelf, each with its picture and a Start button.
///
/// `rows` come from [`board_rows`].
/// `active` describes the running challenge, if one is live:
/// `(display_name, (done, total) leaves, elapsed_seconds)`.
pub fn show_challenge_board(
    ctx: &egui::Context,
    rows: &[ChallengeRow],
    active: Option<(&str, (u32, u32), u32)>,
    keys: &crate::keybindings::Bindings,
) -> ChallengeBoardResult {
    let mut result = ChallengeBoardResult::default();
    let pad = window_pad::begin(ctx, 0);
    let touch = crate::touch_input::is_touch_device();
    let start_h = if touch { crate::ui_safe_area::HIT } else { 40.0 };
    let safe = crate::ui_safe_area::rect(ctx);
    let width = (safe.width() - 2.0 * MARGIN).clamp(160.0, MAX_W);
    let max_h = (safe.height() - 2.0 * MARGIN).max(160.0);
    let icons = crate::egui_integration::block_texture_handles(ctx);
    let arts = card_arts(ctx);

    // Dim the game behind the board.
    ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("trials_board_scrim")))
        .rect_filled(ctx.content_rect(), 0.0, egui::Color32::from_black_alpha(150));

    egui::Window::new(BOARD_TITLE)
        .id(egui::Id::new("challenge_board"))
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(safe.center())
        .min_width(width - 2.0 * (PAD + 1.0))
        .max_width(width - 2.0 * (PAD + 1.0))
        .max_height(max_h - 2.0 * (PAD + 1.0))
        .frame(
            egui::Frame::new()
                .fill(brand::SURFACE)
                .stroke(egui::Stroke::new(1.0_f32, brand::BORDER))
                .corner_radius(egui::CornerRadius::same(16))
                .inner_margin(egui::Margin::same(PAD as i8))
                .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(120) }),
        )
        .show(ctx, |ui| {
            let inner = ui.available_width();
            ui.horizontal(|ui| {
                ui.label(RichText::new(BOARD_TITLE).size(26.0).strong().color(brand::COPPER));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Close").size(15.0).color(brand::STONE))
                                .min_size(egui::vec2(72.0, start_h))
                                .corner_radius(10.0),
                        )
                        .clicked()
                    {
                        result.close_requested = true;
                    }
                });
            });
            ui.label(RichText::new(BOARD_PICK).size(16.0).strong().color(brand::STONE));
            ui.label(
                RichText::new(board_guide(touch, pad, keys))
                .size(15.0)
                .color(brand::MUTED_TEXT),
            );
            ui.add_space(8.0);

            // The running trial, if any, in the gallery's Play green.
            if let Some((name, (done, total), secs)) = active {
                egui::Frame::new()
                    .fill(mix(brand::SURFACE, brand::FOREST, 0.55))
                    .stroke(egui::Stroke::new(1.0_f32, brand::FOREST))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(inner - 24.0);
                        ui.label(RichText::new(format!("Playing: {name}")).size(16.0).strong().color(brand::LANTERN));
                        if total > 0 {
                            ui.label(RichText::new(format!("Progress: {done} / {total}")).size(15.0).color(brand::STONE));
                        }
                        ui.label(RichText::new(format!("{secs}s so far")).size(15.0).color(brand::MUTED_TEXT));
                    });
                ui.add_space(8.0);
            }

            // The scenario's name is "Title \u{2014} premise"; rows carry the title.
            let active_display = active.map(|(n, _, _)| n.split_once(" \u{2014} ").map_or(n, |(h, _)| h));
            let mut last_shelf = None;
            // The list is longer than a small screen: it scrolls, and the banner above stays.
            let list_h = (max_h - 2.0 * (PAD + 1.0) - ui.min_rect().height() - 8.0).max(80.0);
            egui::ScrollArea::vertical()
                .max_height(list_h)
                .min_scrolled_height(list_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                window_pad::scroll(ui);
                ui.spacing_mut().item_spacing.y = 4.0;
                for row in rows {
                    let kind = kind_of(row.name);
                    if kind != last_shelf {
                        last_shelf = kind;
                        if let Some(kind) = kind {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                crate::trials_gallery_ui::emblem::show(ui, kind, 24.0);
                                ui.label(RichText::new(kind.title()).size(18.0).strong().color(rgb(kind.color_rgb())));
                            });
                            ui.add_space(2.0);
                        }
                    }
                    let is_active = active_display == Some(row.display.as_str());
                    draw_row(ui, row, kind, is_active, arts.get(row.name), &icons, start_h, &mut result);
                }
                ui.add_space(6.0);
            });
        });
    window_pad::end(ctx, 0);

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        result.close_requested = true;
    }
    result
}

/// The board's inner margin.
const PAD: f32 = 18.0;

/// One row: the trial's picture, its title, and Start (or that it is running).
#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &mut egui::Ui,
    row: &ChallengeRow,
    kind: Option<crate::trials_gallery::RowKind>,
    is_active: bool,
    art: Option<&CardArt>,
    icons: &[egui::TextureId],
    start_h: f32,
    result: &mut ChallengeBoardResult,
) {
    let h = ROW_H.max(start_h + 4.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    let shelf = kind.map_or(brand::BORDER, |k| rgb(k.color_rgb()));
    let painter = ui.painter();
    if is_active {
        painter.rect_filled(rect, 10.0, mix(brand::SURFACE, brand::FOREST, 0.6));
        painter.rect_stroke(rect, 10.0, egui::Stroke::new(1.0_f32, brand::FOREST), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_filled(rect, 10.0, brand::SURFACE_HOVER);
    }
    let thumb = egui::Rect::from_min_size(egui::pos2(rect.min.x + 6.0, rect.center().y - THUMB.y / 2.0), THUMB);
    match (art, kind) {
        (Some(art), Some(kind)) => {
            crate::trials_gallery_ui::paint_art(painter, thumb, [6.0; 4], art, shelf, kind, icons, None);
            painter.rect_stroke(thumb, 6.0, egui::Stroke::new(1.0_f32, with_alpha(shelf, 160)), egui::StrokeKind::Inside);
        }
        _ => {
            painter.rect_filled(thumb, 6.0, mix(brand::SURFACE, shelf, 0.3));
        }
    }
    let button = egui::Rect::from_min_size(
        egui::pos2(rect.max.x - 6.0 - START_W, rect.center().y - start_h / 2.0),
        egui::vec2(START_W, start_h),
    );
    let text_x = thumb.max.x + 12.0;
    let mut job = egui::text::LayoutJob::simple_singleline(row.display.clone(), egui::FontId::proportional(16.0), brand::STONE);
    job.wrap.max_width = (button.min.x - 10.0 - text_x).max(1.0);
    job.wrap.max_rows = 1;
    let galley = painter.layout_job(job);
    painter.galley(egui::pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, brand::STONE);
    if is_active {
        painter.text(button.center(), egui::Align2::CENTER_CENTER, "Playing", egui::FontId::proportional(15.0), brand::LANTERN);
        return;
    }
    let start = egui::Button::new(RichText::new("Start").size(15.0).strong().color(egui::Color32::WHITE))
        .fill(brand::FOREST)
        .corner_radius(10.0)
        .min_size(button.size());
    let pressed = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(button)
                .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
            |ui| window_pad::button(ui, row.name, (), true, start),
        )
        .inner;
    if pressed {
        result.start = Some(row.name.to_string());
    }
}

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

const TOUCH_GUIDE: &str = "Choose a trial to start. Swipe to see more.";

fn board_guide(touch: bool, pad: &str, keys: &crate::keybindings::Bindings) -> String {
    if touch {
        TOUCH_GUIDE.to_string()
    } else if pad.is_empty() {
        format!(
            "Press {} to close. Progress shows for the one you are playing.",
            keys.hint(crate::keybindings::Action::Challenges)
        )
    } else {
        pad.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trials::TrialBests;

    #[test]
    fn the_touch_board_never_mentions_a_keyboard() {
        let keys = crate::keybindings::Bindings::default();
        let touch = board_guide(true, "", &keys);
        assert_eq!(touch, TOUCH_GUIDE);
        assert!(!touch.contains("Press") && touch.contains("Swipe"), "{touch}");
        assert!(board_guide(false, "", &keys).starts_with("Press "));
    }

    #[test]
    fn the_board_lists_what_the_gallery_lists() {
        let fresh = TrialBests::default();
        for (bests, show_all) in [
            (fresh.clone(), false),
            (fresh.clone(), true),
            (crate::trials_gallery::fixture_bests("several"), false),
        ] {
            let gallery: Vec<&str> = crate::trials_gallery::build_rows_with(&bests, show_all)
                .iter()
                .flat_map(|r| r.cards.iter())
                .filter(|c| c.race_id.is_none())
                .map(|c| c.token)
                .collect();
            let board: Vec<&str> = crate::trials_gallery::board_rows(&bests, show_all)
                .iter()
                .map(|(t, _, _)| *t)
                .collect();
            assert_eq!(board, gallery, "show_all = {show_all}");
        }
    }

    #[test]
    fn every_board_row_resolves_and_has_a_short_title() {
        for (token, title, shelf) in crate::trials_gallery::board_rows(&TrialBests::default(), true) {
            assert!(crate::scenario::named_builtin_def(token).is_some(), "{token}");
            assert!(!title.contains('\u{2014}') && !title.is_empty(), "{token}: {title}");
            assert!(!shelf.is_empty());
            assert_eq!(shelf_of(token), shelf);
        }
    }

    #[test]
    fn no_player_text_here_says_challenge() {
        for text in [BOARD_TITLE, BOARD_PICK] {
            assert!(!text.to_lowercase().contains("challenge"), "{text}");
        }
        // The window's own literals, read from this file's source.
        let src = include_str!("challenge_board_ui.rs");
        let body = &src[..src.find("#[cfg(test)]").unwrap()];
        for line in body.lines().filter(|l| !l.trim_start().starts_with("//")) {
            if let Some(start) = line.find('"') {
                assert!(
                    !line[start..].to_lowercase().contains("challenge") || line.contains("Action::Challenges") || line.contains("Id::new("),
                    "player text mentions a challenge: {line}"
                );
            }
        }
    }
}
