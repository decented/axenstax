//! A phone only has one strip between the corner controls and the map.
//! Put the useful part first. The full objective stays available in Steps.

use crate::scenario::{Objective, ScenarioState, Scoring};
use crate::{brand, screen::ViewportRect};

pub(super) fn short_name(display: &str) -> &str {
    display.split_once(" — ").map_or(display, |(name, _)| name)
}

pub(crate) fn status(run: &ScenarioState) -> Option<String> {
    let name = short_name(run.display_name());
    if run.is_ended() && run.shows_blocking_end_card() {
        return None;
    }
    match &run.def().objective {
        Objective::FreeRoam => None,
        Objective::Timed { .. } => {
            let secs = run.remaining_ticks() / 20;
            let time = format!("{}:{:02}", secs / 60, secs % 60);
            Some(match run.def().scoring {
                Scoring::Work => format!("{time} · Score {}", run.score()),
                Scoring::BlocksMined => format!("{time} · {} mined", run.score()),
                Scoring::InventoryVariety => format!("{time} · {} different", run.score()),
                Scoring::None => time,
            })
        }
        Objective::FirstSatori => {
            let ticks = run.result_tick().unwrap_or_else(|| run.elapsed_ticks());
            let time = format!("{}:{:02}", ticks / 1200, ticks / 20 % 60);
            Some(if run.is_ended() {
                format!("Genesis Block! · {time} · Day {}", 1 + ticks / 24_000)
            } else {
                time
            })
        }
        _ if run.is_ended() => Some(format!("{name} complete!")),
        Objective::Place { .. } => Some(run.place_stage_phrase().unwrap_or(name).to_string()),
        _ => {
            let (index, done, total) = run.current_step_status()?;
            if let Some(tasks) = crate::scenario::cached_trial_tasks(run.display_name())
                && let Some(step) = tasks.lines.get(index)
            {
                // "Dig up 4 blocks" should advance on every dig. Only the
                // full Steps card counts how many whole tasks are complete.
                return Some(if total > 1 {
                    format!("{done}/{total} · {step}")
                } else if tasks.ordered && tasks.lines.len() > 1 {
                    format!("Step {} · {step}", index + 1)
                } else {
                    step.clone()
                });
            }
            let (done, total) = run.objective_progress()?;
            Some(format!("{done}/{total} · {name}"))
        }
    }
}

/// Draw a measured, non-interactive badge. Use the same safe rectangle as
/// the other touch hints, including when Android already cropped the window.
pub(crate) fn draw(ctx: &egui::Context, viewport: &ViewportRect, label: String) -> egui::Rect {
    draw_accent(ctx, viewport, label, brand::LANTERN)
}

/// [`draw`] on the gallery's card, with the trial's shelf colour down its leading edge.
pub(crate) fn draw_accent(ctx: &egui::Context, viewport: &ViewportRect, label: String, accent: egui::Color32) -> egui::Rect {
    let (anchor, width) = super::touch_hint(ctx, super::ViewportPts::usable(ctx, viewport));
    let painter = ctx.layer_painter(egui::LayerId::background());
    let mut job = egui::text::LayoutJob::single_section(
        label,
        egui::TextFormat::simple(egui::FontId::proportional(15.0), brand::STONE),
    );
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: 2,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let text = painter.layout_job(job);
    let stripe = super::trial_top::STRIPE_W;
    let pos = anchor + egui::vec2(-0.5 * text.size().x + 0.5 * stripe, 5.0);
    let rect = egui::Rect::from_min_size(pos, text.size()).expand2(egui::vec2(9.0, 5.0));
    let rect = egui::Rect::from_min_max(rect.min - egui::vec2(stripe, 0.0), rect.max);
    super::trial_top::paint_panel(&painter, rect, accent);
    painter.galley(pos, text, brand::STONE);
    super::trial_top::note(ctx, viewport, rect);
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{ChallengeEvent, named_builtin_def};

    #[test]
    fn first_light_follows_the_current_step_and_uses_words_for_markers() {
        let mut run = ScenarioState::new(named_builtin_def("onboarding").unwrap());
        assert_eq!(short_name(run.display_name()), "First Light");
        assert_eq!(status(&run).as_deref(), Some("0/4 · Dig up 4 blocks"));
        for count in 1..=4 {
            run.on_event(ChallengeEvent::BreakBlock {
                block: Some(crate::block::STONE),
            });
            if count < 4 {
                assert_eq!(status(&run).unwrap(), format!("{count}/4 · Dig up 4 blocks"));
            }
        }
        assert_eq!(status(&run).as_deref(), Some("Step 2 · Craft your first item"));
        let tasks = crate::scenario::trial_tasks_for_display(run.display_name()).unwrap();
        let text = crate::objective_progress::task_text_for_controls(
            &tasks,
            &run.step_status(),
            run.current_step(),
            &run.place_notes(),
            true,
        );
        assert!(
            text.starts_with("Done 1. Dig up 4 blocks\nNow 2. Craft your first item"),
            "{text}"
        );
        assert!(!text.contains('\u{279C}'));
        run.on_event(ChallengeEvent::CraftItem { item: None });
        let place_line = tasks.lines[2].clone();
        for count in 0..6 {
            assert_eq!(status(&run).unwrap(), format!("{count}/6 · {place_line}"));
            run.on_event(ChallengeEvent::PlaceBlock {
                block: Some(crate::block::DIRT),
            });
        }
        assert_eq!(status(&run).as_deref(), Some("Step 4 · Cook a meal on the campfire"));
        run.on_event(ChallengeEvent::CookAtCampfire);
        assert!(run.is_ended() && run.shows_blocking_end_card());
        assert_eq!(status(&run), None, "the result card now owns the screen");
    }

    #[test]
    fn the_quarry_keeps_its_words_and_the_island_has_no_badge() {
        let quarry = ScenarioState::new(named_builtin_def("grey-quarry").unwrap());
        let label = status(&quarry).unwrap();
        assert!(!label.contains('/') && !label.contains('%'), "{label}");
        assert!(
            status(&ScenarioState::new(
                named_builtin_def("trials-island").unwrap()
            ))
            .is_none()
        );
    }

    #[test]
    fn a_long_trial_badge_clears_the_minimap_and_all_controls_at_device_scale() {
        for (width, height, scale) in [
            (2297, 1029, 3.0),
            (2268, 1017, 2.625),
            (1536, 1104, 2.0),
            (1280, 960, 2.0),
            (960, 1950, 3.0),
            (960, 540, 1.5),
        ] {
            let viewport = ViewportRect::full(width, height);
            let screen = egui::vec2(width as f32, height as f32) / scale;
            let visible = egui::Rect::from_min_size(egui::Pos2::ZERO, screen);
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style_for(&ctx, true);
            ctx.set_pixels_per_point(scale);
            let raw = egui::RawInput {
                screen_rect: Some(visible),
                ..Default::default()
            };
            let output = ctx.run_ui(raw, |ui| {
                let badge = draw(ui.ctx(), &viewport, "A very long objective ".repeat(60));
                assert!(
                    visible.contains_rect(badge) && badge.height() <= 54.0,
                    "{badge:?}"
                );
                let map = crate::touch_input::minimap_rect(screen.x, screen.y);
                assert!(!map.intersects(badge), "map {map:?}, badge {badge:?}");
                for (kind, r) in crate::touch_input::layout_buttons(screen.x, screen.y, 1.0) {
                    let button =
                        egui::Rect::from_min_max(egui::pos2(r.x0, r.y0), egui::pos2(r.x1, r.y1));
                    assert!(
                        !button.intersects(badge),
                        "{kind:?} {button:?}, badge {badge:?} on {screen:?}"
                    );
                }
            });
            assert!(
                output
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.elided && t.galley.rows.len() == 2))
            );
        }
    }
}
