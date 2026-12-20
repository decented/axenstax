//! Exercise the real viewport conversion, text shaping and clipping. A
//! galley can contain the last line even when only the first is painted.

use super::*;
use crate::screen::ViewportRect;
use egui::{Event, Pos2, RawInput, Shape, Vec2, pos2};

fn key_event(key: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat,
        modifiers: egui::Modifiers::NONE,
    }
}

fn tap(key: Key) -> Vec<Event> {
    vec![key_event(key, true, false), key_event(key, false, false)]
}

struct Reader {
    ctx: Context,
    raw: RawInput,
    seat: ViewportRect,
    steps: String,
    keys: Bindings,
    controls: Controls,
}

struct Page {
    hint: String,
    rows: Vec<(String, usize)>,
    total_rows: usize,
}

impl Reader {
    fn new(size: Vec2, scale: f32, safe: Rect, seat: ViewportRect, large: bool) -> Self {
        let ctx = Context::default();
        crate::egui_integration::configure_style_for(&ctx, false);
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size / scale)),
            safe_area_insets: Some(crate::ui_safe_area::egui_insets(size, safe, scale)),
            ..Default::default()
        };
        raw.viewports.get_mut(&raw.viewport_id).unwrap().native_pixels_per_point = Some(scale);
        let steps = format!(
            "{}{}\nSatoshi's tip: Keep going until the mill comes into view.",
            (0..34).map(|i| format!("Follow the towpath and turn at bridge {i}.\n")).collect::<String>(),
            "Unbroken".repeat(14)
        );
        Self {
            ctx,
            raw,
            seat,
            steps,
            keys: Bindings::defaults(),
            controls: Controls {
                large,
                ..Default::default()
            },
        }
    }

    fn draw(&self, events: Vec<Event>, progress: &str) -> egui::FullOutput {
        self.ctx.begin_pass(RawInput {
            events,
            ..self.raw.clone()
        });
        let safe = crate::craft_ui::viewport_points(&self.ctx, &self.seat);
        paint(
            &self.ctx,
            safe,
            "Millrace Crossing",
            &self.steps,
            progress,
            &self.keys,
            self.controls,
        );
        self.ctx.end_pass()
    }

    fn settle(&self) {
        for _ in 0..3 {
            let _ = self.draw(vec![], "1 / 9");
        }
    }

    /// Every text row of the card, as (text, row) keys, laid out as `paint` does.
    fn all_rows(&self, progress: &str) -> Vec<(String, usize)> {
        let safe = crate::craft_ui::viewport_points(&self.ctx, &self.seat);
        let (_, _, _, line) = super::geometry(safe, self.controls.large);
        let doc = super::doc::layout(&self.ctx, line, "Millrace Crossing", progress, &self.steps, false, |p| {
            crate::controls::guide_size(self.controls.large, p)
        });
        let mut keys: Vec<_> = doc
            .items
            .iter()
            .flat_map(|it| (0..it.galley.rows.len()).map(|i| (it.galley.text().to_owned(), i)))
            .collect();
        keys.sort();
        keys
    }

    fn read(&self, events: Vec<Event>, progress: &str) -> Page {
        let output = self.draw(events, progress);
        let safe = crate::craft_ui::viewport_points(&self.ctx, &self.seat);
        let rect = self.ctx.memory(|m| m.area_rect(Id::new("objective_panel"))).unwrap();
        assert!(safe.contains_rect(rect), "{rect:?} outside {safe:?}");
        let mut rows = Vec::new();
        let mut hint = None;
        let mut saw_title = false;
        for s in output.shapes {
            let Shape::Text(t) = s.shape else { continue };
            let text = t.galley.text();
            if text.ends_with(" close") {
                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                assert!(
                    s.clip_rect.expand(1.0).contains_rect(bounds),
                    "footer {text} clipped at {rect:?}"
                );
                hint = Some(text.to_owned());
                continue;
            }
            saw_title |= text == "Millrace Crossing";
            assert!(!t.galley.elided);
            if text.starts_with("Follow the towpath") {
                assert_eq!(
                    t.galley.job.sections.last().unwrap().format.font_id.size,
                    if self.controls.large { 21.0 } else { 15.0 }
                );
            }
            for (i, row) in t.galley.rows.iter().enumerate() {
                let line = row.rect().translate(t.pos.to_vec2());
                if line.intersect(s.clip_rect).height() > 1.0 {
                    assert!(
                        s.clip_rect.expand(1.0).contains_rect(line),
                        "row {i} of {text:?} clipped in {rect:?}: {line:?} vs {:?}",
                        s.clip_rect
                    );
                    rows.push((text.to_owned(), i));
                }
            }
        }
        let _ = saw_title;
        assert!(!rows.is_empty());
        let total_rows = self.all_rows(progress).len();
        Page {
            hint: hint.expect("missing page controls"),
            rows,
            total_rows,
        }
    }
}

#[test]
fn every_wrapped_line_is_reachable_in_safe_insets_and_small_split_seats() {
    for (w, h, scale, insets, split) in [
        (2400, 1080, 3.0, [103.0, 0.0, 0.0, 72.0], false),
        (1536, 1152, 2.0, [0.0, 0.0, 0.0, 48.0], false),
        (960, 2080, 3.0, [0.0, 85.0, 0.0, 75.0], false),
        (1280, 720, 2.0, [0.0, 0.0, 0.0, 0.0], true),
    ] {
        let [l, t, r, b] = insets;
        let size = vec2(w as f32, h as f32);
        let safe = Rect::from_min_max(pos2(l, t), (size - vec2(r, b)).to_pos2());
        let seat = if split {
            ViewportRect {
                x: w / 2,
                y: h / 2,
                width: w / 2,
                height: h / 2,
            }
        } else {
            ViewportRect::full(w, h)
        };
        for large in [false, true] {
            let reader = Reader::new(size, scale, safe, seat, large);
            reader.settle();
            let mut page = reader.read(vec![], "1 / 9");
            assert!(page.hint.starts_with("1/") && page.hint.contains("PgDn"));
            let mut seen = Vec::new();
            let mut last_page = Vec::new();
            for _ in 0..page.total_rows {
                seen.extend(page.rows.clone());
                last_page = page.rows.clone();
                page = reader.read(tap(Key::PageDown), "2 / 9");
                if page.hint.starts_with("1/") {
                    break;
                }
            }
            seen.sort();
            seen.dedup();
            // Every row of every line was fully shown on some page (the first page
            // showed "1 / 9" as its progress; later pages "2 / 9").
            let mut want = reader.all_rows("2 / 9");
            want.extend(reader.all_rows("1 / 9"));
            want.sort();
            want.dedup();
            for row in &want {
                if row.0 == "1 / 9" || row.0 == "2 / 9" {
                    continue;
                }
                assert!(seen.contains(row), "{row:?} never shown");
            }
            let last = reader.read(tap(Key::PageUp), "2 / 9");
            assert_eq!(last.rows, last_page, "Page Up from the first page turns to the last");
            // Hide for one game pass then reopen. No page or click lingers.
            reader.ctx.begin_pass(reader.raw.clone());
            let _ = reader.ctx.end_pass();
            assert!(reader.read(vec![], "2 / 9").hint.starts_with("1/"));
        }
    }
}

#[test]
fn steps_respect_remaps_repeat_release_and_single_page_updates() {
    let size = vec2(580.0, 320.0);
    let mut reader = Reader::new(
        size,
        1.0,
        Rect::from_min_size(Pos2::ZERO, size),
        ViewportRect::full(580, 320),
        true,
    );
    reader.keys.rebind(Action::Help, Binding::Key(KeyCode::PageDown));
    reader.keys.rebind(Action::Drop, Binding::Key(KeyCode::PageUp));
    let f2 = Binding::Key(KeyCode::F2);
    assert!(f2.is_fixed() && reader.keys.actions_for(f2).next().is_none());
    reader.settle();
    let first = reader.read(tap(Key::PageDown), "1 / 9");
    assert!(first.hint.starts_with("1/") && first.hint.ends_with("F2 next    Page Down close"));
    assert_eq!(reader.read(tap(Key::PageUp), "1 / 9").rows, first.rows);
    let next = reader.read(vec![key_event(Key::F2, true, false)], "1 / 9");
    assert!(next.hint.starts_with("2/"));
    for event in [key_event(Key::F2, true, true), key_event(Key::F2, false, false)] {
        assert_eq!(reader.read(vec![event], "1 / 9").rows, next.rows);
    }
    reader.steps = "Go to the mill.".to_owned();
    let short = reader.read(vec![], "3 / 9");
    assert_eq!(short.hint, "Page Down close");
    assert_eq!(short.rows.len(), short.total_rows, "a short card shows every row");
}

#[test]
fn touch_opens_on_whole_rows_between_the_controls() {
    let ctx = Context::default();
    crate::egui_integration::configure_style_for(&ctx, true);
    ctx.begin_pass(Default::default());
    for (w, h) in [
        (390.0, 844.0), (844.0, 390.0), (834.0, 1112.0),
        (568.0, 360.0), (480.0, 320.0),
    ] {
        let panel = crate::touch_input::objective_rect(w, h);
        assert!(!panel.intersects(crate::touch_input::minimap_rect(w, h)));
        for (kind, b) in crate::touch_input::layout_buttons(w, h, 1.0) {
            let button = Rect::from_min_max(pos2(b.x0, b.y0), pos2(b.x1, b.y1));
            assert!(!panel.intersects(button), "{kind:?} on {w} by {h}");
        }
        if h > w {
            assert!(panel.height() > 300.0);
        }
        for large in [false, true] {
            let body = doc::layout(&ctx, panel.width() - 27.0 - super::super::trial_top::STRIPE_W,
                "First Hearth", "Steps done: 0 / 3",
                &"Now Craft a Hearth from cobblestone and a campfire\n".repeat(40),
                true, |p| guide_size(large, p));
            let room = panel.height() - 18.0;
            let end = touch_height(&body, room);
            assert!(end >= body.rows()[0].max && end + 24.0 <= room, "{w} × {h}");
            assert!(body.rows().iter().all(|r| r.max <= end || r.min >= end));
            assert_eq!(touch_height(&body, body.height), body.height);
        }
    }
    let _ = ctx.end_pass();
}
