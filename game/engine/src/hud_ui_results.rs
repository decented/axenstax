//! Race and scenario results share a bounded panel. The postcard and controls
//! stay put while long results (including a Place's flower) scroll separately.

use super::{ScenarioEndAction, scenario_result_text};
use crate::brand;
use crate::postcard_flow::PostcardSlot;
use crate::screen::ViewportRect;
use crate::trials::TrialDoneAction;
use egui::{Color32, Id, Rect, RichText, Ui, Vec2, pos2, vec2};

/// A Race keeps its own retry route, even though the controls look the same.
pub fn draw_trial_complete(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    name: &str,
    headline: &str,
    is_best: bool,
    postcard: PostcardSlot,
) -> TrialDoneAction {
    let result = RaceResult::parse(headline, is_best);
    let accent = super::trial_top::clock_accent();
    let certificate = postcard == PostcardSlot::None;
    show(
        ctx,
        viewport,
        Id::new("trial_done"),
        postcard,
        Actions::Race(TrialDoneAction::BackToTrials, TrialDoneAction::TryAgain),
        false,
        |ui| {
            let inner = |ui: &mut Ui| {
                ui.label(RichText::new("Well done!").size(25.0).strong().color(brand::LANTERN));
                title_row(ui, name, 16.0, brand::STONE, accent);
                ui.label(RichText::new(&result.time).size(32.0).strong().color(Color32::WHITE));
                if let Some(flag) = &result.flag {
                    best_flag(ui, flag);
                }
                for line in &result.lines {
                    ui.label(RichText::new(line).size(16.0).color(brand::STONE));
                }
            };
            if certificate {
                // No picture: a small certificate, framed in the lantern gold.
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0_f32, brand::with_alpha(brand::LANTERN, 140)))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(18, 10))
                    .show(ui, |ui| ui.vertical_centered(inner));
            } else {
                inner(ui);
            }
        },
    )
    .unwrap_or(TrialDoneAction::None)
}

/// A race's headline ("0:41.20   ⭐ new best!", then any rival line) as parts.
#[derive(Debug, PartialEq)]
pub(crate) struct RaceResult {
    pub time: String,
    /// "New best" or "First time", shown as a gold flag and a green label.
    pub flag: Option<String>,
    pub lines: Vec<String>,
}

impl RaceResult {
    pub(crate) fn parse(headline: &str, is_best: bool) -> Self {
        let mut lines = headline.lines();
        let first = lines.next().unwrap_or_default();
        let (time, note) = first.split_once("   ").map_or((first, ""), |(t, n)| (t.trim(), n.trim()));
        let plain = note.trim_start_matches('\u{2b50}').trim();
        let mut rest: Vec<String> = Vec::new();
        let flag = if is_best && plain.eq_ignore_ascii_case("first time!") {
            Some("First time".to_owned())
        } else if is_best && (plain.eq_ignore_ascii_case("new best!") || plain.is_empty()) {
            Some("New best".to_owned())
        } else {
            if let Some(best) = plain.strip_prefix("(your best ").and_then(|b| b.strip_suffix(')')) {
                rest.push(format!("Your best {best}"));
            } else if !plain.is_empty() {
                rest.push(plain.to_owned());
            }
            None
        };
        rest.extend(lines.map(str::to_owned).filter(|l| !l.trim().is_empty()));
        Self { time: time.to_owned(), flag, lines: rest }
    }
}

/// The trial's name beside a small embossed medallion in its shelf's colour.
fn title_row(ui: &mut Ui, name: &str, size: f32, colour: Color32, accent: Color32) {
    let galley = ui.painter().layout_no_wrap(name.to_owned(), egui::FontId::proportional(size), colour);
    let badge = 20.0;
    let w = badge + 8.0 + galley.size().x;
    let h = galley.size().y.max(badge);
    let (rect, _) = ui.allocate_exact_size(vec2(w.min(ui.available_width()), h), egui::Sense::hover());
    let medal = Rect::from_center_size(pos2(rect.left() + badge * 0.5, rect.center().y), Vec2::splat(badge));
    emblem(ui.painter(), medal, accent);
    ui.painter().galley(pos2(medal.right() + 8.0, rect.center().y - galley.size().y * 0.5), galley, colour);
}

/// An embossed shelf medallion: a disc in the shelf colour with a lit upper rim, a
/// shaded lower rim and a raised centre.
pub(crate) fn emblem(painter: &egui::Painter, rect: Rect, accent: Color32) {
    let c = rect.center();
    let r = rect.width() * 0.5;
    let shade = |f: f32| Color32::from_rgb((accent.r() as f32 * f) as u8, (accent.g() as f32 * f) as u8, (accent.b() as f32 * f) as u8);
    let lit = |t: f32| {
        Color32::from_rgb(
            (accent.r() as f32 + (255.0 - accent.r() as f32) * t) as u8,
            (accent.g() as f32 + (255.0 - accent.g() as f32) * t) as u8,
            (accent.b() as f32 + (255.0 - accent.b() as f32) * t) as u8,
        )
    };
    painter.circle_filled(c + vec2(0.0, 1.5), r, Color32::from_black_alpha(110));
    painter.circle_filled(c, r, shade(0.55));
    painter.circle_filled(c - vec2(0.0, 1.0), r - 1.5, lit(0.35));
    painter.circle_filled(c, r - 3.0, accent);
    painter.circle_filled(c, r * 0.32, shade(0.7));
    painter.circle_filled(c - vec2(0.0, 0.8), r * 0.22, lit(0.6));
}

/// A gold pennant and a compact green label ("New best").
fn best_flag(ui: &mut Ui, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(15.0), Color32::from_rgb(16, 40, 22));
    let flag = 18.0;
    let pill = galley.size() + vec2(16.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(flag + 8.0 + pill.x, pill.y.max(flag)), egui::Sense::hover());
    let p = ui.painter();
    let x = rect.left() + 3.0;
    let (top, bottom) = (rect.center().y - flag * 0.5, rect.center().y + flag * 0.5);
    p.line_segment([pos2(x, top), pos2(x, bottom)], egui::Stroke::new(2.0_f32, brand::STONE));
    p.add(egui::Shape::convex_polygon(
        vec![pos2(x + 1.0, top), pos2(x + flag - 2.0, top + 5.0), pos2(x + 1.0, top + 10.0)],
        brand::LANTERN,
        egui::Stroke::NONE,
    ));
    let pill_rect = Rect::from_min_size(pos2(rect.left() + flag + 8.0, rect.center().y - pill.y * 0.5), pill);
    p.rect_filled(pill_rect, pill.y * 0.5, Color32::from_rgb(130, 214, 140));
    p.galley(pill_rect.min + vec2(8.0, 3.0), galley, Color32::from_rgb(16, 40, 22));
}

/// A finished scenario's card. A Trial (a Challenge) offers Next (when
/// `settled` names one), Keep playing, Try again and Back to Trials, and says
/// in one line what the run unlocked; an Experience offers Back to Menu.
pub fn draw_scenario_end_screen(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    scenario: &crate::scenario::ScenarioState,
    postcard: PostcardSlot,
    settled: Option<&crate::trials_loop::Settled>,
) -> ScenarioEndAction {
    let challenge = scenario.def().kind == crate::scenario::ScenarioKind::Challenge;
    let actions = if challenge {
        let next = settled.and_then(|s| s.next.as_ref()).map(|n| format!("Next: {}", n.title));
        Actions::Trial { next: next.map(|label| (label, ScenarioEndAction::Next)), keep: ScenarioEndAction::KeepPlaying, again: ScenarioEndAction::TryAgain, back: ScenarioEndAction::BackToTrials }
    } else {
        Actions::Menu(ScenarioEndAction::BackToMenu)
    };
    let new_line = settled.and_then(crate::trials_loop::Settled::new_line);
    let name = if challenge {
        crate::trials_loop::trial_title(scenario.display_name())
    } else {
        scenario.display_name()
    };
    let (headline, detail) = scenario_result_text(scenario);
    let recovery = scenario.place_recovery();
    let accent = super::trial_top::accent_for(scenario.display_name());
    show(
        ctx,
        viewport,
        Id::new(("scenario_end", player_index)),
        postcard,
        actions,
        recovery.is_some(),
        |ui| {
            title_row(ui, name, 18.0, brand::STONE, accent);
            ui.label(RichText::new(&headline).size(24.0).strong().color(brand::LANTERN));
            // A Trial is already named above the headline.
            if !detail.is_empty() {
                ui.label(RichText::new(&detail).size(17.0).color(Color32::WHITE));
            }
            if let Some(rec) = &recovery {
                let (_, _, end_line) = crate::scenario::trial_satoshi_lines_for_display(scenario.display_name());
                crate::place_trial_ui::draw_recovery(ui, rec, end_line);
            }
            if let Some(route) = scenario.completed_route() {
                ui.label(
                    RichText::new(format!("You did it by: {route}"))
                        .size(17.0)
                        .color(Color32::from_rgb(170, 230, 170)),
                );
            }
            if let Some(line) = &new_line {
                ui.label(RichText::new(line).size(17.0).strong().color(brand::LANTERN));
            }
        },
    )
    .unwrap_or(ScenarioEndAction::None)
}

enum Actions<T> {
    /// A Race: Back to Trials, Try again.
    Race(T, T),
    /// A Trial: Next (primary, when there is one), Keep playing, Try again,
    /// Back to Trials.
    Trial { next: Option<(String, T)>, keep: T, again: T, back: T },
    Menu(T),
}

const HIT: f32 = 48.0;
const GAP: f32 = 10.0;
/// The narrowest a button in a shared row may be.
const MIN_BUTTON: f32 = 128.0;

/// One button of the footer.
struct Choice<T> {
    label: String,
    colour: Color32,
    action: T,
}

/// How many of `n` shared buttons go in one row of `width`.
fn per_row(n: usize, width: f32) -> usize {
    let fits = |k: usize| width >= k as f32 * MIN_BUTTON + (k as f32 - 1.0) * GAP;
    if fits(n) {
        n
    } else if fits(2) {
        2
    } else {
        1
    }
}

/// The footer's buttons as rows. A primary button (a Trial's Next) has its
/// own full-width row on top; the rest share a row when each gets at least
/// `MIN_BUTTON`, else go two to a row, else one to a row.
fn footer_rows<T>(actions: Actions<T>, width: f32) -> Vec<Vec<Choice<T>>> {
    let choice = |label: &str, colour, action| Choice { label: label.to_string(), colour, action };
    let (primary, rest) = match actions {
        Actions::Race(back, again) => {
            (None, vec![choice("Back to Trials", brand::FOREST, back), choice("Try again", brand::DEEP_ROCK, again)])
        }
        Actions::Trial { next, keep, again, back } => {
            let keep_colour = if next.is_some() { brand::DEEP_ROCK } else { brand::FOREST };
            (
                next.map(|(label, action)| Choice { label, colour: brand::FOREST, action }),
                vec![
                    choice("Keep playing", keep_colour, keep),
                    choice("Try again", brand::DEEP_ROCK, again),
                    choice("Back to Trials", brand::DEEP_ROCK, back),
                ],
            )
        }
        Actions::Menu(back) => (None, vec![choice("Back to Menu", brand::FOREST, back)]),
    };
    let per_row = per_row(rest.len(), width);
    let mut rows: Vec<Vec<Choice<T>>> = primary.into_iter().map(|p| vec![p]).collect();
    let mut rest = rest.into_iter().peekable();
    while rest.peek().is_some() {
        rows.push(rest.by_ref().take(per_row.max(1)).collect());
    }
    rows
}

/// Space between the result and its buttons.
const RESULT_GAP: f32 = 22.0;
/// The panel's inner margin.
const MARGIN: f32 = 12.0;

/// Lay out the details once, invisibly, at the body's width: the panel is sized to what
/// they really need (a short result gets a compact card, a long one scrolls).
fn measure(ui: &mut Ui, at: Rect, details: &impl Fn(&mut Ui)) -> f32 {
    let mut m = ui.new_child(egui::UiBuilder::new().max_rect(at).sizing_pass().invisible());
    m.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
    m.spacing_mut().item_spacing.y = 6.0;
    m.vertical_centered(|ui| {
        ui.add_space(4.0);
        details(ui);
        ui.add_space(4.0);
    });
    m.min_rect().height()
}

fn show<T>(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    id: Id,
    postcard: PostcardSlot,
    actions: Actions<T>,
    recovery: bool,
    details: impl Fn(&mut Ui),
) -> Option<T> {
    let safe = crate::craft_ui::viewport_points(ctx, viewport);
    let has_card = postcard != PostcardSlot::None;
    let beside = has_card && safe.width() >= 550.0 && (safe.height() < 500.0 || recovery);
    let cap_w = match (has_card, beside, recovery) {
        (true, true, true) => 680.0,
        (true, true, false) => 656.0,
        _ => 420.0,
    };
    let room = (safe.size() - Vec2::splat(16.0)).max(Vec2::splat(1.0));
    let width = room.x.min(cap_w);
    let inner_w = width - 2.0 * MARGIN;
    let button_w = inner_w.min(440.0);
    let rows = footer_rows(actions, button_w);
    // The cap's room for one row of buttons; more rows grow the panel.
    let footer = rows.len() as f32 * HIT + rows.len().saturating_sub(1) as f32 * GAP;
    // The most the body may take; past it the details scroll.
    let body_room = (room.y - 2.0 * MARGIN - footer - RESULT_GAP).max(1.0);
    let inline = has_card && body_room < 144.0;
    let photo_w = if beside { inner_w * 0.46 } else { inner_w };
    let photo = if has_card && !inline { postcard_size(photo_w, body_room, beside) } else { Vec2::ZERO };
    let detail_w = if beside { inner_w - photo.x - GAP } else { inner_w };

    ctx.layer_painter(egui::LayerId::new(egui::Order::Background, id.with("shade")))
        .rect_filled(safe, 0.0, Color32::from_black_alpha(165));
    // A second attempt opens at the top, even if the last run ended
    // with its recovery sentence scrolled into view.
    let pass = ctx.cumulative_pass_nr();
    let fresh = ctx.data_mut(|d| {
        let key = id.with("last_result");
        let last = d.get_temp::<u64>(key);
        d.insert_temp(key, pass);
        last.is_none_or(|previous| pass.saturating_sub(previous) > 1)
    });
    let mut action = None;
    egui::Area::new(id)
        .fixed_pos(safe.min)
        .movable(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let probe = Rect::from_min_size(safe.min, vec2(detail_w.max(1.0), 10_000.0));
            let wanted = measure(ui, probe, &details) + if inline { inline_photo(detail_w).y + 6.0 } else { 0.0 };
            let content = if !has_card || inline {
                wanted
            } else if beside {
                wanted.max(photo.y)
            } else {
                photo.y + GAP + wanted
            };
            let height = (2.0 * MARGIN + content.min(body_room) + RESULT_GAP + footer).min(room.y);
            let size = vec2(width, height);
            let panel = Rect::from_center_size(safe.center(), size);
            let inside = panel.shrink(MARGIN);
            let mut body = inside;
            body.max.y -= footer + RESULT_GAP;
            ui.set_clip_rect(panel);
            // The Area is this panel, for hit-testing and its recorded rectangle.
            ui.allocate_rect(Rect::from_min_max(safe.min, panel.max), egui::Sense::hover());
            ui.painter().rect_filled(panel, 10.0, brand::SURFACE);
            ui.painter().rect_stroke(panel, 10.0, egui::Stroke::new(1.0_f32, brand::BORDER), egui::StrokeKind::Inside);
            if has_card && !inline {
                let photo = postcard_rect(body, beside, photo);
                draw_postcard_slot(ui, postcard, photo);
                if beside {
                    body.min.x = photo.right() + GAP;
                    // Centre short details beside the picture.
                    let spare = body.height() - wanted;
                    if spare > 0.0 {
                        body = body.shrink2(vec2(0.0, spare * 0.5));
                    }
                } else {
                    body.min.y = photo.bottom() + GAP;
                }
            }

            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(body);
                ui.style_mut().interaction.selectable_labels = false;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.spacing_mut().item_spacing.y = 6.0;
                crate::craft_ui::panel::scroll(ui, fresh)
                    .id_salt("result_details")
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(4.0);
                            // On a very short split-screen seat keep the photo
                            // with the scrolling details instead of dropping it.
                            if inline {
                                let (rect, _) = ui.allocate_exact_size(inline_photo(ui.available_width()), egui::Sense::hover());
                                draw_postcard_slot(ui, postcard, rect);
                            }
                            details(ui);
                            ui.add_space(4.0);
                        });
                    });
            });

            let button = |ui: &mut Ui, rect: Rect, label: &str, colour| {
                let button = egui::Button::new(RichText::new(label).size(16.0).color(Color32::WHITE))
                    .min_size(rect.size())
                    .truncate()
                    .fill(colour);
                ui.put(rect, button).clicked()
            };
            // Rows from the top of the footer down; a lone button in a row
            // keeps the old single-button width.
            let solo = rows.len() == 1 && rows[0].len() == 1;
            let width = inside.width().min(440.0);
            let mut top = inside.bottom() - footer;
            for row in rows {
                let n = row.len() as f32;
                let w = if solo { width.min(280.0) } else { (width - (n - 1.0) * GAP) / n };
                let left = inside.center().x - (n * w + (n - 1.0) * GAP) * 0.5;
                for (i, c) in row.into_iter().enumerate() {
                    let rect = Rect::from_min_size(pos2(left + i as f32 * (w + GAP), top), vec2(w, HIT));
                    if button(ui, rect, &c.label, c.colour) {
                        action = Some(c.action);
                    }
                }
                top += HIT + GAP;
            }
        });
    action
}

/// The picture inside its paper border, kept with the scrolling details on a very short seat.
fn inline_photo(width: f32) -> Vec2 {
    let w = (width - 10.0).min(196.0).max(1.0);
    vec2(w, w * 9.0 / 16.0) + Vec2::splat(10.0)
}

/// The postcard's size in its paper border for `width` across: 16:9, at most 288 wide,
/// and never more than half of a stacked card's body (`body_room`), so details keep room.
fn postcard_size(width: f32, body_room: f32, beside: bool) -> Vec2 {
    let tall = if beside { body_room } else { body_room * 0.5 };
    let w = (width - 10.0).min((tall - 10.0) * 16.0 / 9.0).min(288.0).max(1.0);
    vec2(w, w * 9.0 / 16.0) + Vec2::splat(10.0)
}

/// Place the picture (`size`, from [`postcard_size`]): beside the details, centred
/// down the body, or above them, centred across.
fn postcard_rect(body: Rect, beside: bool, size: Vec2) -> Rect {
    let origin = if beside {
        pos2(body.left(), body.center().y - size.y * 0.5)
    } else {
        pos2(body.center().x - size.x * 0.5, body.top())
    };
    Rect::from_min_size(origin, size)
}

fn draw_postcard_slot(ui: &Ui, slot: PostcardSlot, rect: Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect.translate(vec2(0.0, 3.0)), 6.0, Color32::from_black_alpha(90));
    painter.rect_filled(rect, 6.0, Color32::from_rgb(245, 240, 228));
    let inner = rect.shrink(5.0);
    if let PostcardSlot::Ready(tex) = slot {
        painter.add(egui::Shape::Rect(
            egui::epaint::RectShape::filled(inner, egui::CornerRadius::same(3), Color32::WHITE)
                .with_texture(tex, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))),
        ));
    } else {
        painter.rect_filled(inner, 3.0, Color32::from_rgb(58, 66, 74));
        painter.text(
            inner.center(),
            egui::Align2::CENTER_CENTER,
            "Developing…",
            egui::FontId::proportional(14.0),
            Color32::from_rgb(190, 196, 200),
        );
    }
}

#[cfg(test)]
#[path = "hud_ui_result_tests.rs"]
mod tests;
