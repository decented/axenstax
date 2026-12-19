//! Satoshi's spoken introduction when a trial starts: his portrait, a short squared tail
//! and a speech bubble, placed by [`super::trial_top`] below the trial line and the
//! minimap and clear of every control. Display-only and self-dismissing.
//!
//! On a seat with no room for it the card is not drawn: the introduction is read in Steps
//! instead. On every input path (keyboard, pad, touch) Steps opens with the introduction at
//! its top, and the first Steps to close over it ends it (`game_loop` clears it), so it
//! cannot pop back over play; the check here is a second guard for the frame between.

use super::satoshi_face;
use super::trial_top::{self, Top};
use crate::brand;
use crate::keybindings::{Action, Bindings};
use crate::screen::ViewportRect;
use egui::{Color32, Context, FontId, Galley, Id, Rect, Stroke, pos2, vec2};
use std::sync::Arc;

/// The portrait's outer size.
pub(crate) const PORTRAIT: f32 = 40.0;
/// From the portrait's right edge to the bubble.
const TAIL_GAP: f32 = 10.0;
const PAD: f32 = 12.0;
const BUBBLE_FILL: Color32 = trial_top::PANEL_FILL;

struct Text {
    name: Arc<Galley>,
    intro: Arc<Galley>,
    hint: Arc<Galley>,
}

pub(crate) fn hint_line(keys: &Bindings, touch: bool) -> String {
    if touch {
        "Tap Steps to read the steps again".to_owned()
    } else {
        format!("Press {} any time for the steps", keys.hint(Action::Help))
    }
}

fn lay_out(ctx: &Context, width: f32, title: &str, intro: &str, hint: &str) -> Text {
    let text_w = (width - PORTRAIT - TAIL_GAP - 2.0 * PAD).max(40.0);
    ctx.fonts_mut(|f| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = text_w;
        job.append("Satoshi", 0.0, egui::TextFormat::simple(FontId::proportional(16.0), brand::LANTERN));
        if !title.is_empty() && title != "Satoshi" {
            job.append(
                &format!("  \u{b7}  {title}"),
                0.0,
                egui::TextFormat::simple(FontId::proportional(14.0), brand::MUTED_TEXT),
            );
        }
        Text {
            name: f.layout_job(job),
            intro: f.layout(intro.to_owned(), FontId::proportional(15.0), brand::STONE, text_w),
            hint: f.layout(hint.to_owned(), FontId::proportional(13.0), brand::MUTED_TEXT, text_w),
        }
    })
}

fn height(text: &Text) -> f32 {
    let body = text.name.size().y + 4.0 + text.intro.size().y + 6.0 + text.hint.size().y;
    (body + 2.0 * PAD).max(PORTRAIT + 8.0)
}

/// Where the card goes this pass, measured at its real width; `None` when it has no room.
pub(crate) fn place(ctx: &Context, top: &Top, above: Option<Rect>, title: &str, intro: &str, hint: &str) -> Option<Rect> {
    top.brief_rect(above, |w| height(&lay_out(ctx, w, title, intro, hint)))
}

/// Steps note the pass they were last drawn in, so a returning introduction can tell
/// that the player has just read it there.
pub(crate) fn note_steps_drawn(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(Id::new("steps_drawn_pass"), pass));
}

/// Has the player just closed Steps over this introduction? (See the module note.)
fn read_in_steps(ctx: &Context, title: &str, intro: &str) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let key = Id::new(("satoshi_brief_seen", title, intro));
    let steps = ctx.data(|d| d.get_temp::<u64>(Id::new("steps_drawn_pass")));
    ctx.data_mut(|d| {
        let (last, read) = d.get_temp::<(u64, bool)>(key).unwrap_or((0, false));
        let continuing = last > 0 && last + 1 >= pass;
        let read = if continuing {
            read
        } else {
            // The card is (re)appearing: was Steps, which carries the introduction, just drawn?
            steps.is_some_and(|s| s + 1 >= pass && s < pass)
        };
        d.insert_temp(key, (pass, read));
        read
    })
}

/// Draw the introduction for player 0's seat. Returns the card's rectangle, or `None`
/// when it is not drawn.
pub fn draw(ctx: &Context, viewport: &ViewportRect, title: &str, intro: &str, keys: &Bindings) -> Option<Rect> {
    let top = Top::of(ctx, viewport);
    if read_in_steps(ctx, title, intro) {
        return None;
    }
    let hint = hint_line(keys, top.touch);
    let rect = place(ctx, &top, trial_top::noted(ctx, viewport), title, intro, &hint)?;
    let text = lay_out(ctx, rect.width(), title, intro, &hint);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("satoshi_brief")));
    let portrait = Rect::from_min_size(rect.min + vec2(0.0, 4.0), egui::Vec2::splat(PORTRAIT));
    let bubble = Rect::from_min_max(pos2(portrait.right() + TAIL_GAP, rect.top()), rect.max);
    let edge = Stroke::new(1.0_f32, brand::with_alpha(brand::LANTERN, 150));
    painter.rect_filled(bubble.translate(vec2(0.0, 2.0)), trial_top::PANEL_RADIUS, Color32::from_black_alpha(70));
    painter.rect_filled(bubble, trial_top::PANEL_RADIUS, BUBBLE_FILL);
    painter.rect_stroke(bubble, trial_top::PANEL_RADIUS, edge, egui::StrokeKind::Inside);
    satoshi_face::paint_tail(&painter, bubble.left(), portrait.center().y, BUBBLE_FILL, edge);
    satoshi_face::paint_portrait(ctx, &painter, portrait);
    let mut at = bubble.min + vec2(PAD, PAD);
    let name_h = text.name.size().y;
    painter.galley(at, text.name, brand::LANTERN);
    at.y += name_h + 4.0;
    let intro_h = text.intro.size().y;
    painter.galley(at, text.intro, brand::STONE);
    at.y += intro_h + 6.0;
    painter.galley(at, text.hint, brand::MUTED_TEXT);
    Some(rect)
}
