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
    show(
        ctx,
        viewport,
        Id::new("trial_done"),
        postcard,
        Actions::Race(TrialDoneAction::BackToTrials, TrialDoneAction::TryAgain),
        false,
        |ui| {
            ui.label(RichText::new("Well done!").size(25.0).strong().color(brand::LANTERN));
            ui.label(RichText::new(name).size(16.0).color(brand::STONE));
            let colour = if is_best {
                Color32::from_rgb(150, 255, 160)
            } else {
                Color32::WHITE
            };
            ui.label(RichText::new(headline).size(20.0).strong().color(colour));
        },
    )
    .unwrap_or(TrialDoneAction::None)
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
    show(
        ctx,
        viewport,
        Id::new(("scenario_end", player_index)),
        postcard,
        actions,
        recovery.is_some(),
        |ui| {
            ui.label(RichText::new(name).size(18.0).color(brand::STONE));
            ui.label(RichText::new(headline).size(24.0).strong().color(brand::LANTERN));
            // A Trial is already named above the headline.
            if !detail.is_empty() {
                ui.label(RichText::new(detail).size(17.0).color(Color32::WHITE));
            }
            if let Some(rec) = recovery {
                let (_, _, end_line) = crate::scenario::trial_satoshi_lines_for_display(scenario.display_name());
                crate::place_trial_ui::draw_recovery(ui, &rec, end_line);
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

impl<T> Actions<T> {
    /// (has a primary row, how many buttons share the other rows)
    fn shape(&self) -> (bool, usize) {
        match self {
            Actions::Race(..) => (false, 2),
            Actions::Trial { next, .. } => (next.is_some(), 3),
            Actions::Menu(..) => (false, 1),
        }
    }

    fn rows(&self, width: f32) -> usize {
        let (primary, rest) = self.shape();
        usize::from(primary) + rest.div_ceil(per_row(rest, width).max(1))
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

fn show<T>(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    id: Id,
    postcard: PostcardSlot,
    actions: Actions<T>,
    recovery: bool,
    details: impl FnOnce(&mut Ui),
) -> Option<T> {
    let safe = crate::craft_ui::viewport_points(ctx, viewport);
    let has_card = postcard != PostcardSlot::None;
    let beside = has_card && safe.width() >= 550.0 && (safe.height() < 500.0 || recovery);
    let cap = match (has_card, beside, recovery) {
        (false, _, false) => vec2(420.0, 234.0),
        (false, _, true) => vec2(420.0, 470.0),
        (_, true, false) => vec2(656.0, 268.0),
        (_, true, true) => vec2(680.0, 464.0),
        (_, false, false) => vec2(420.0, 424.0),
        (_, false, true) => vec2(420.0, 680.0),
    };
    // The cap's room for one row of buttons; more rows grow the panel.
    let footer_for = |rows: usize| rows as f32 * HIT + rows.saturating_sub(1) as f32 * GAP;
    let first = (safe.size() - Vec2::splat(16.0)).min(cap).max(Vec2::splat(1.0));
    let extra = footer_for(actions.rows((first.x - 24.0).min(440.0))) - HIT;
    let size = (safe.size() - Vec2::splat(16.0)).min(cap + vec2(0.0, extra)).max(Vec2::splat(1.0));
    let panel = Rect::from_center_size(safe.center(), size);
    let inside = panel.shrink(12.0);
    let width = inside.width().min(440.0);
    let rows = footer_rows(actions, width);
    let footer = footer_for(rows.len());
    let mut body = inside;
    body.max.y -= footer + GAP;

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
        .fixed_pos(panel.min)
        .default_size(size)
        .movable(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.set_clip_rect(panel);
            ui.painter().rect_filled(panel, 10.0, brand::SURFACE);
            let inline = has_card && body.height() < 144.0;
            if has_card && !inline {
                let photo = postcard_rect(body, beside);
                draw_postcard_slot(ui, postcard, photo);
                if beside {
                    body.min.x = photo.right() + GAP;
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
                                let w = (ui.available_width() - 10.0).min(196.0);
                                let size = vec2(w, w * 9.0 / 16.0) + Vec2::splat(10.0);
                                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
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

/// Preserve the 16:9 picture inside the paper border. Reserve at least half
/// the body for details on a narrow screen.
fn postcard_rect(body: Rect, beside: bool) -> Rect {
    let available = if beside {
        vec2(body.width() * 0.46, body.height())
    } else {
        vec2(body.width(), body.height() * 0.5)
    };
    let width = (available.x - 10.0).min((available.y - 10.0) * 16.0 / 9.0).min(288.0);
    let size = vec2(width, width * 9.0 / 16.0) + Vec2::splat(10.0);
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
