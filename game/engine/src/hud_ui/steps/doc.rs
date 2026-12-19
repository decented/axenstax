//! Steps as rows, not one paragraph: each task line gets its own row with a 22-point
//! marker column (a gold outlined diamond for the step to do now, a tick for a finished
//! one, a muted dot for the rest) and a hanging indent when it wraps; route names read as
//! small headings; Satoshi's lines sit under a thin divider beside his portrait.
//!
//! The text grammar is the one the game builds for Steps
//! (`objective_progress::task_text_for_controls` plus "Satoshi: ..." and "Satoshi's tip:
//! ..." paragraphs). A line that matches none of it is drawn as plain text, so any other
//! reader content still shows.

use crate::brand;
use egui::{Color32, FontId, Galley, Painter, Pos2, Rangef, Rect, Stroke, TextFormat, pos2, vec2};
use std::sync::Arc;

/// The marker column's width.
pub(crate) const MARKER_W: f32 = 22.0;
/// An indented route step's extra left offset.
const ROUTE_INDENT: f32 = 14.0;
/// Space between two task rows.
const STEP_GAP: f32 = 8.0;
const LIST_GAP: f32 = 4.0;
const PARA_GAP: f32 = 10.0;
/// The portrait beside Satoshi's lines.
const FACE: f32 = 26.0;
const DONE_GREEN: Color32 = Color32::from_rgb(150, 220, 150);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Marker {
    Now,
    Done,
    Later,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Title,
    Progress,
    Task(Marker),
    Heading,
    Satoshi,
    Plain,
}

/// One parsed line of the Steps text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub kind: Kind,
    pub indent: bool,
    pub text: String,
}

/// Parse the Steps body. `touch` accepts the touch words "Done" and "Now" as markers.
pub(crate) fn parse(steps: &str, touch: bool) -> Vec<Option<Line>> {
    steps
        .lines()
        .map(|raw| {
            if raw.trim().is_empty() {
                return None;
            }
            let indent = raw.starts_with("   ");
            let line = raw.trim_start();
            let task = |m: Marker, rest: &str| Some(Line { kind: Kind::Task(m), indent, text: rest.trim_start().to_owned() });
            for (mark, m) in [("\u{2713} ", Marker::Done), ("\u{279C} ", Marker::Now), ("\u{2022} ", Marker::Later)] {
                if let Some(rest) = line.strip_prefix(mark) {
                    return task(m, rest);
                }
            }
            if touch {
                for (mark, m) in [("Done ", Marker::Done), ("Now ", Marker::Now)] {
                    if let Some(rest) = line.strip_prefix(mark) {
                        return task(m, rest);
                    }
                }
            }
            if line.starts_with("Satoshi's tip:") || line.starts_with("Satoshi:") {
                return Some(Line { kind: Kind::Satoshi, indent: false, text: line.to_owned() });
            }
            // "Ways to finish:" and a route's name: a short line ending in a colon.
            if line.ends_with(':') && line.len() <= 60 {
                return Some(Line { kind: Kind::Heading, indent, text: line.trim_end_matches(':').to_owned() });
            }
            Some(Line { kind: Kind::Plain, indent, text: line.to_owned() })
        })
        .collect()
}

/// A laid-out piece of the card.
pub(crate) struct Item {
    pub kind: Kind,
    /// Top-left, relative to the content's top-left.
    pub at: Pos2,
    pub galley: Arc<Galley>,
    /// A divider above this item (Satoshi's block), at this y.
    pub divider: Option<f32>,
}

pub(crate) struct Doc {
    pub items: Vec<Item>,
    pub height: f32,
}

impl Doc {
    /// Every text row's vertical span, top to bottom, in content coordinates.
    pub(crate) fn rows(&self) -> Vec<Rangef> {
        let mut out: Vec<Rangef> = self
            .items
            .iter()
            .flat_map(|it| it.galley.rows.iter().map(move |r| Rangef::new(it.at.y + r.rect().top(), it.at.y + r.rect().bottom())))
            .collect();
        out.sort_by(|a, b| a.min.total_cmp(&b.min));
        out
    }

    /// Paint the part of the card between `span` (content y) at `origin`, clipped to
    /// `clip`.
    pub(crate) fn paint(&self, ctx: &egui::Context, painter: &Painter, origin: Pos2, span: Rangef, clip: Rect) {
        let painter = painter.with_clip_rect(clip);
        let shift = vec2(origin.x, origin.y - span.min);
        for it in &self.items {
            let top = it.at.y;
            let bottom = top + it.galley.size().y;
            if bottom < span.min || top > span.max {
                continue;
            }
            if let Some(y) = it.divider {
                let y = y + shift.y;
                painter.line_segment(
                    [pos2(origin.x, y), pos2(clip.right(), y)],
                    Stroke::new(1.0_f32, brand::with_alpha(brand::BORDER, 255)),
                );
            }
            let pos = it.at + shift;
            let first = it.galley.rows.first().map_or(it.galley.size().y, |r| r.rect().height());
            let mid = pos.y + first * 0.5;
            match it.kind {
                Kind::Task(m) => paint_marker(&painter, pos2(pos.x - MARKER_W + 9.0, mid), m),
                Kind::Satoshi => {
                    let face = Rect::from_min_size(pos2(pos.x - FACE - 8.0, pos.y), egui::Vec2::splat(FACE));
                    super::super::satoshi_face::paint_portrait(ctx, &painter, face);
                }
                _ => {}
            }
            painter.galley(pos, it.galley.clone(), brand::STONE);
        }
    }
}

fn paint_marker(painter: &Painter, c: Pos2, m: Marker) {
    match m {
        Marker::Now => {
            let r = 6.0;
            let pts = vec![pos2(c.x, c.y - r), pos2(c.x + r, c.y), pos2(c.x, c.y + r), pos2(c.x - r, c.y)];
            painter.add(egui::Shape::convex_polygon(pts, brand::with_alpha(brand::LANTERN, 60), Stroke::new(2.0_f32, brand::LANTERN)));
        }
        Marker::Done => {
            let s = Stroke::new(2.2_f32, DONE_GREEN);
            painter.line_segment([pos2(c.x - 5.0, c.y), pos2(c.x - 1.5, c.y + 4.0)], s);
            painter.line_segment([pos2(c.x - 1.5, c.y + 4.0), pos2(c.x + 5.5, c.y - 4.5)], s);
        }
        Marker::Later => {
            painter.circle_filled(c, 2.6, brand::MUTED_TEXT);
        }
    }
}

/// Lay out the card's content `width` wide. `size(points)` scales for large guide text.
pub(crate) fn layout(
    ctx: &egui::Context,
    width: f32,
    title: &str,
    progress: &str,
    steps: &str,
    touch: bool,
    size: impl Fn(f32) -> f32,
) -> Doc {
    let lines = parse(steps, touch);
    let tasks = lines.iter().flatten().any(|l| matches!(l.kind, Kind::Task(Marker::Now | Marker::Done)));
    let mut items = Vec::new();
    let mut y = 0.0;
    ctx.fonts_mut(|f| {
        // A divided item sits `gap` below the last one, with its divider half way.
        let mut push = |kind, x: f32, text: egui::text::LayoutJob, gap: f32, divider: bool, min_h: f32, y: &mut f32| {
            let mut job = text;
            job.wrap.max_width = (width - x).max(40.0);
            let galley = f.layout_job(job);
            let divider = divider.then_some(*y + gap * 0.5);
            let at = pos2(x, *y + if divider.is_some() { gap } else { 0.0 });
            *y = at.y + galley.size().y.max(min_h);
            items.push(Item { kind, at, galley, divider });
        };
        let simple = |text: &str, pts: f32, colour: Color32| {
            egui::text::LayoutJob::single_section(text.to_owned(), TextFormat::simple(FontId::proportional(size(pts)), colour))
        };
        push(Kind::Title, 0.0, simple(title, 20.0, brand::LANTERN), 0.0, false, 0.0, &mut y);
        if !progress.is_empty() {
            y += 2.0;
            push(Kind::Progress, 0.0, simple(progress, 15.0, DONE_GREEN), 0.0, false, 0.0, &mut y);
        }
        let mut gap = PARA_GAP;
        let mut previous: Option<Kind> = Some(Kind::Progress);
        for line in &lines {
            let Some(line) = line else {
                gap = gap.max(PARA_GAP);
                continue;
            };
            let base = if line.indent { ROUTE_INDENT } else { 0.0 };
            match line.kind {
                Kind::Task(m) => {
                    let between = if matches!(previous, Some(Kind::Task(_))) { if tasks { STEP_GAP } else { LIST_GAP } } else { 0.0 };
                    y += gap.max(between);
                    let colour = match m {
                        Marker::Done => brand::MUTED_TEXT,
                        _ => brand::STONE,
                    };
                    push(line.kind, base + MARKER_W, simple(&line.text, 15.0, colour), 0.0, false, 0.0, &mut y);
                }
                Kind::Heading => {
                    y += gap.max(STEP_GAP);
                    push(Kind::Heading, base, simple(&line.text, 14.0, brand::COPPER), 0.0, false, 0.0, &mut y);
                }
                Kind::Satoshi => {
                    let (label, rest) = match line.text.split_once(':') {
                        Some((l, r)) => (l, r.trim_start()),
                        None => ("Satoshi", line.text.as_str()),
                    };
                    let mut job = simple(&format!("{label}  "), 14.0, brand::LANTERN);
                    job.append(rest, 0.0, TextFormat::simple(FontId::proportional(size(15.0)), brand::STONE));
                    let space = gap.max(PARA_GAP) * 2.0;
                    push(Kind::Satoshi, FACE + 8.0, job, space, true, FACE, &mut y);
                }
                Kind::Plain | Kind::Title | Kind::Progress => {
                    y += if matches!(previous, Some(Kind::Plain)) && gap < PARA_GAP { 2.0 } else { gap };
                    push(Kind::Plain, base, simple(&line.text, 15.0, brand::STONE), 0.0, false, 0.0, &mut y);
                }
            }
            previous = Some(line.kind);
            gap = 0.0;
        }
    });
    Doc { items, height: y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_grammar_reads_as_rows() {
        let text = "Satoshi: Welcome.\n\nWays to finish:\nCook and eat:\n   \u{2713} 1. Catch a fish\n   \u{279C} 2. Cook it  (0/1)\n\u{2022} 3. Eat\n\nSatoshi's tip: Try the river.";
        let kinds: Vec<_> = parse(text, false).into_iter().map(|l| l.map(|l| (l.kind, l.indent))).collect();
        assert_eq!(kinds, vec![
            Some((Kind::Satoshi, false)),
            None,
            Some((Kind::Heading, false)),
            Some((Kind::Heading, false)),
            Some((Kind::Task(Marker::Done), true)),
            Some((Kind::Task(Marker::Now), true)),
            Some((Kind::Task(Marker::Later), false)),
            None,
            Some((Kind::Satoshi, false)),
        ]);
        let touch = parse("Done 1. Dig\nNow 2. Craft", true);
        assert_eq!(touch[1].as_ref().unwrap().kind, Kind::Task(Marker::Now));
        assert_eq!(touch[1].as_ref().unwrap().text, "2. Craft");
        assert_eq!(parse("Now 2. Craft", false)[0].as_ref().unwrap().kind, Kind::Plain);
    }

    #[test]
    fn a_wrapped_step_hangs_under_its_own_text_not_its_marker() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        let long = "\u{279C} 1. ".to_owned() + &"Walk along the river bank ".repeat(6);
        let doc = layout(&ctx, 240.0, "Title", "", &long, false, |p| p);
        let task = doc.items.iter().find(|i| matches!(i.kind, Kind::Task(_))).unwrap();
        assert!(task.galley.rows.len() > 1);
        assert_eq!(task.at.x, MARKER_W, "every wrapped row starts at the text column");
    }
}
