//! The trial line at the top of the view with a keyboard or a pad: the running trial's
//! badge and a race's clock. Both use the gallery's card ([`trial_top::paint_panel`]) and
//! read in one order: which trial (a small line in the shelf's colour, with the progress
//! at its right), then what to do now (the larger line). A race's clock reads name, time,
//! a distance bar with the distance under it, then the best time.
//!
//! On touch the same states go through [`super::touch_trial`], one line in the strip
//! between the corner controls.

use super::trial_top::{self, Top};
use crate::brand;
use crate::scenario::{Objective, ScenarioState, Scoring};
use crate::screen::ViewportRect;
use egui::{Color32, Context, FontId, Galley, Id, Rect, pos2, vec2};
use std::sync::Arc;

const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 8.0;
/// The trial line's own sizes (Spec: badge main 16, secondary 14, race time 26).
const MAIN: f32 = 16.0;
const SECONDARY: f32 = 14.0;
const CLOCK: f32 = 26.0;
const TOP_INSET: f32 = 12.0;

/// What the badge says, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Badge {
    /// The trial's short title.
    pub title: String,
    /// Progress, at the right of the title line ("1 / 3", "12 mined").
    pub progress: Option<String>,
    /// What to do now, or the run's state ("Done").
    pub main: Option<String>,
    /// `main` is a clock: drawn large.
    pub clock: bool,
}

fn mm_ss(ticks: u32) -> String {
    let secs = ticks / 20;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The badge for a running (or just finished) scenario; `None` when the scenario shows no
/// badge (free roam, or its blocking end card owns the screen).
pub(crate) fn content(scenario: &ScenarioState, card_closed: bool) -> Option<Badge> {
    let title = crate::trials_loop::trial_title(scenario.display_name()).to_string();
    let badge = |progress: Option<String>, main: Option<String>, clock: bool| Some(Badge { title: title.clone(), progress, main, clock });
    let objective = &scenario.def().objective;
    if matches!(objective, Objective::FreeRoam) {
        return None;
    }
    // "Keep playing" closed the end card: the finished run reads "Done", whatever kind.
    if scenario.is_ended() && card_closed && scenario.shows_blocking_end_card() {
        return badge(None, Some("Done".into()), false);
    }
    match objective {
        Objective::FreeRoam => None,
        Objective::Timed { .. } => {
            if scenario.is_ended() {
                return None;
            }
            let score = match scenario.def().scoring {
                Scoring::Work => Some(format!("Score {}", scenario.score())),
                Scoring::BlocksMined => Some(format!("{} mined", scenario.score())),
                Scoring::InventoryVariety => Some(format!("{} different", scenario.score())),
                Scoring::None => None,
            };
            badge(score, Some(mm_ss(scenario.remaining_ticks())), true)
        }
        Objective::FirstSatori => {
            if scenario.is_ended() {
                let t = scenario.result_tick().unwrap_or_else(|| scenario.elapsed_ticks());
                badge(Some(format!("{}  \u{b7}  Day {}", mm_ss(t), t / 24_000 + 1)), Some("Genesis Block!".into()), false)
            } else {
                badge(None, Some(mm_ss(scenario.elapsed_ticks())), true)
            }
        }
        _ if scenario.is_ended() => {
            if scenario.shows_blocking_end_card() {
                None
            } else {
                badge(None, Some("Complete!".into()), false)
            }
        }
        // A place coming back to life reads in words, never a number.
        Objective::Place { .. } => badge(None, scenario.place_stage_phrase().map(str::to_owned), false),
        _ => {
            let progress = scenario.objective_progress().map(|(d, t)| format!("{d} / {t}"));
            let step = scenario.current_step_status().and_then(|(index, done, total)| {
                let tasks = crate::scenario::cached_trial_tasks(scenario.display_name())?;
                let line = tasks.lines.get(index)?;
                Some(if total > 1 && !matches!(objective, Objective::Action { .. }) { format!("{line}  ({done}/{total})") } else { line.clone() })
            });
            badge(progress, step, false)
        }
    }
}

struct Laid {
    title: Arc<Galley>,
    progress: Option<Arc<Galley>>,
    main: Option<Arc<Galley>>,
    size: egui::Vec2,
}

fn lay_out(ctx: &Context, badge: &Badge, accent: Color32, max_w: f32) -> Laid {
    let inner = (max_w - 2.0 * PAD_X - trial_top::STRIPE_W).max(60.0);
    ctx.fonts_mut(|f| {
        let progress = badge
            .progress
            .as_ref()
            .map(|p| f.layout_no_wrap(p.clone(), FontId::proportional(SECONDARY), brand::MUTED_TEXT));
        let room = inner - progress.as_ref().map_or(0.0, |g| g.size().x + 12.0);
        let mut job = egui::text::LayoutJob::single_section(
            badge.title.clone(),
            egui::TextFormat::simple(FontId::proportional(if badge.main.is_some() { SECONDARY } else { MAIN }), lighten(accent)),
        );
        job.wrap = egui::text::TextWrapping { max_width: room.max(40.0), max_rows: 1, break_anywhere: false, overflow_character: Some('\u{2026}') };
        let title = f.layout_job(job);
        let main = badge.main.as_ref().map(|m| {
            let size = if badge.clock { CLOCK } else { MAIN };
            let mut job = egui::text::LayoutJob::single_section(m.clone(), egui::TextFormat::simple(FontId::proportional(size), brand::STONE));
            job.wrap = egui::text::TextWrapping { max_width: inner, max_rows: 3, break_anywhere: false, overflow_character: Some('\u{2026}') };
            f.layout_job(job)
        });
        let first_w = title.size().x + progress.as_ref().map_or(0.0, |g| g.size().x + 12.0);
        let w = first_w.max(main.as_ref().map_or(0.0, |g| g.size().x)).max(if badge.clock { 120.0 } else { 0.0 });
        let h = title.size().y.max(progress.as_ref().map_or(0.0, |g| g.size().y))
            + main.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
        Laid { title, progress, main, size: vec2(w + 2.0 * PAD_X + trial_top::STRIPE_W, h + 2.0 * PAD_Y) }
    })
}

/// The shelf colour, lifted so a dark shelf colour still reads as text on the card.
fn lighten(c: Color32) -> Color32 {
    let lift = |v: u8| (v as f32 + (255.0 - v as f32) * 0.25) as u8;
    Color32::from_rgb(lift(c.r()), lift(c.g()), lift(c.b()))
}

/// Where the badge goes on a seat, and its laid-out text.
fn place(ctx: &Context, top: &Top, badge: &Badge, accent: Color32) -> (Rect, Laid) {
    let (centre, max_w) = top.line_slot();
    let laid = lay_out(ctx, badge, accent, max_w);
    let rect = Rect::from_min_size(pos2(centre - laid.size.x * 0.5, top.view.top() + TOP_INSET), laid.size);
    (rect, laid)
}

/// The badge's rectangle on a seat (for layout checks).
#[cfg(test)]
pub(crate) fn rect_on(ctx: &Context, top: &Top, badge: &Badge) -> Rect {
    place(ctx, top, badge, brand::LANTERN).0
}

/// Paint the badge in the trial-line slot; returns its rectangle.
pub(crate) fn paint(ctx: &Context, viewport: &ViewportRect, player_index: usize, badge: &Badge, accent: Color32) -> Rect {
    let top = Top::of(ctx, viewport);
    let (rect, laid) = place(ctx, &top, badge, accent);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new(("scenario_hud", player_index))));
    trial_top::paint_panel(&painter, rect, accent);
    let left = rect.left() + trial_top::STRIPE_W + PAD_X;
    let right = rect.right() - PAD_X;
    let mut y = rect.top() + PAD_Y;
    let line_h = laid.title.size().y.max(laid.progress.as_ref().map_or(0.0, |g| g.size().y));
    if let Some(p) = laid.progress {
        painter.galley(pos2(right - p.size().x, y + (line_h - p.size().y) * 0.5), p, brand::MUTED_TEXT);
    }
    painter.galley(pos2(left, y + (line_h - laid.title.size().y) * 0.5), laid.title, brand::STONE);
    y += line_h + 2.0;
    if let Some(m) = laid.main {
        painter.galley(pos2(left, y), m, brand::STONE);
    }
    trial_top::note(ctx, viewport, rect);
    rect
}

type ClockText = (Arc<Galley>, Arc<Galley>, Option<Arc<Galley>>, Arc<Galley>);

/// The distance bar's height.
const CLOCK_BAR: f32 = 6.0;

/// Where the race clock goes on a seat, its text width, and its laid-out text.
#[allow(clippy::too_many_arguments)]
pub(crate) fn clock_place(
    ctx: &Context,
    top: &Top,
    name: &str,
    accent: Color32,
    elapsed_ticks: u32,
    best_ticks: Option<u32>,
    blocks_done: u32,
    blocks_total: u32,
) -> (Rect, f32, ClockText) {
    let (centre, max_w) = top.line_slot();
    let width = max_w.min(220.0);
    let inner = width - 2.0 * PAD_X - trial_top::STRIPE_W;
    let (name_g, time_g, dist_g, best_g) = ctx.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::single_section(name.to_owned(), egui::TextFormat::simple(FontId::proportional(SECONDARY), lighten(accent)));
        job.wrap = egui::text::TextWrapping { max_width: inner, max_rows: 1, break_anywhere: false, overflow_character: Some('\u{2026}') };
        let best = match best_ticks {
            Some(t) => format!("Best {}", crate::trials::format_time(t)),
            None => "First run".to_owned(),
        };
        (
            f.layout_job(job),
            f.layout_no_wrap(crate::trials::format_time(elapsed_ticks), FontId::proportional(CLOCK), brand::STONE),
            (blocks_total > 0).then(|| f.layout_no_wrap(format!("{blocks_done} / {blocks_total} blocks"), FontId::proportional(SECONDARY), brand::MUTED_TEXT)),
            f.layout_no_wrap(best, FontId::proportional(SECONDARY), brand::LANTERN),
        )
    });
    let bar_h = CLOCK_BAR;
    let rows = name_g.size().y + 2.0 + time_g.size().y + 4.0
        + dist_g.as_ref().map_or(0.0, |g| bar_h + 4.0 + g.size().y + 2.0)
        + best_g.size().y;
    let rect = Rect::from_min_size(pos2(centre - width * 0.5, top.view.top() + TOP_INSET), vec2(width, rows + 2.0 * PAD_Y));
    (rect, inner, (name_g, time_g, dist_g, best_g))
}

/// The live race clock (keyboard or pad): name, time, a six-point distance bar with the
/// distance under it, and the best time.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_clock(
    ctx: &Context,
    viewport: &ViewportRect,
    name: &str,
    accent: Color32,
    elapsed_ticks: u32,
    best_ticks: Option<u32>,
    blocks_done: u32,
    blocks_total: u32,
) -> Rect {
    let top = Top::of(ctx, viewport);
    let (rect, inner, laid) = clock_place(ctx, &top, name, accent, elapsed_ticks, best_ticks, blocks_done, blocks_total);
    let (name_g, time_g, dist_g, best_g) = laid;
    let bar_h = CLOCK_BAR;
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("trial_clock")));
    trial_top::paint_panel(&painter, rect, accent);
    let left = rect.left() + trial_top::STRIPE_W + PAD_X;
    let mid = (left + rect.right() - PAD_X) * 0.5;
    let mut y = rect.top() + PAD_Y;
    let h = name_g.size().y;
    painter.galley(pos2(mid - name_g.size().x * 0.5, y), name_g, brand::STONE);
    y += h + 2.0;
    let h = time_g.size().y;
    painter.galley(pos2(mid - time_g.size().x * 0.5, y), time_g, brand::STONE);
    y += h + 4.0;
    if let Some(dist) = dist_g {
        let track = Rect::from_min_size(pos2(left, y), vec2(inner, bar_h));
        painter.rect_filled(track, 3.0, brand::with_alpha(brand::BORDER, 255));
        let frac = (blocks_done as f32 / blocks_total.max(1) as f32).clamp(0.0, 1.0);
        if frac > 0.0 {
            let fill = Rect::from_min_size(track.min, vec2((inner * frac).max(bar_h), bar_h));
            painter.rect_filled(fill, 3.0, accent);
        }
        y += bar_h + 4.0;
        let h = dist.size().y;
        painter.galley(pos2(mid - dist.size().x * 0.5, y), dist, brand::MUTED_TEXT);
        y += h + 2.0;
    }
    painter.galley(pos2(mid - best_g.size().x * 0.5, y), best_g, brand::LANTERN);
    trial_top::note(ctx, viewport, rect);
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{ChallengeEvent, named_builtin_def};

    #[test]
    fn narrow_badges_keep_the_campfire_and_count_raiders_once() {
        let ctx = Context::default();
        crate::egui_integration::configure_style_for(&ctx, false);
        ctx.begin_pass(Default::default());
        let top = Top::at(&ctx, Rect::from_min_size(egui::Pos2::ZERO, vec2(390.0, 844.0)), false);
        for token in ["first-hearth", "kill"] {
            let run = ScenarioState::new(named_builtin_def(token).unwrap());
            let badge = content(&run, false).unwrap();
            let (rect, laid) = place(&ctx, &top, &badge, brand::LANTERN);
            assert!(!rect.intersects(top.map));
            let main = laid.main.unwrap();
            assert!(!main.elided, "{token}");
            if token == "kill" {
                assert_eq!(badge.progress.as_deref(), Some("0 / 3"));
                assert!(!main.text().contains('/'));
            } else {
                assert!(main.text().contains("campfire"));
            }
        }
        let _ = ctx.end_pass();
    }

    #[test]
    fn a_stepped_trial_names_itself_then_the_step_to_do_now() {
        let mut run = ScenarioState::new(named_builtin_def("onboarding").unwrap());
        let b = content(&run, false).unwrap();
        assert_eq!(b.title, "First Light");
        assert_eq!(b.progress.as_deref(), Some("0 / 4"));
        assert_eq!(b.main.as_deref(), Some("Dig up 4 blocks  (0/4)"));
        run.on_event(ChallengeEvent::BreakBlock { block: Some(crate::block::STONE) });
        assert_eq!(content(&run, false).unwrap().main.as_deref(), Some("Dig up 4 blocks  (1/4)"));
    }

    #[test]
    fn a_finished_trial_after_keep_playing_reads_done_for_every_kind() {
        for token in ["onboarding", "scavenger"] {
            let mut run = ScenarioState::new(named_builtin_def(token).unwrap());
            // Scavenger runs out of time; First Light is played through.
            for _ in 0..200_000 {
                if run.tick() {
                    break;
                }
            }
            if !run.is_ended() {
                for ev in [ChallengeEvent::BreakBlock { block: Some(crate::block::STONE) }; 4] {
                    run.on_event(ev);
                }
                run.on_event(ChallengeEvent::CraftItem { item: None });
                for _ in 0..6 {
                    run.on_event(ChallengeEvent::PlaceBlock { block: Some(crate::block::DIRT) });
                }
                run.on_event(ChallengeEvent::CookAtCampfire);
            }
            assert!(run.shows_blocking_end_card(), "{token}");
            assert_eq!(content(&run, false), None, "{token}: the end card owns the screen");
            assert_eq!(content(&run, true).unwrap().main.as_deref(), Some("Done"), "{token}");
        }
    }

    #[test]
    fn the_quarry_badge_uses_words_and_free_roam_has_none() {
        let quarry = ScenarioState::new(named_builtin_def("grey-quarry").unwrap());
        let b = content(&quarry, false).unwrap();
        assert!(b.progress.is_none());
        assert!(b.main.iter().all(|m| !m.contains('/') && !m.contains('%')), "{b:?}");
        assert!(content(&ScenarioState::new(named_builtin_def("trials-island").unwrap()), false).is_none());
    }
}
