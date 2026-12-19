//! The top of a trial's view must never stack its pieces on one another: the trial line
//! (badge or race clock), Satoshi's briefing, the minimap and, on touch, every control.
//! Checked at desktop (1280 x 800), tablet (834 x 1112) and phone (390 x 844) sizes, for
//! both input paths (keyboard or pad, and touch), with the longest introduction any trial
//! has and a long step.
use super::*;
use crate::scenario;

const SIZES: [(f32, f32); 4] = [(1280.0, 800.0), (834.0, 1112.0), (390.0, 844.0), (844.0, 390.0)];

/// The longest introduction Satoshi gives any trial, on either input path.
fn longest_intro() -> String {
    let mut all: Vec<String> = scenario::challenge_listing()
        .into_iter()
        .flat_map(|(token, display)| {
            [
                scenario::trial_satoshi_for_display(&display).0.to_string(),
                scenario::trial_satoshi_touch(token).0.to_string(),
            ]
        })
        .collect();
    for (_, r) in crate::trials::TRIAL_ORDER {
        if let crate::trials::TrialRef::Race(id) = r {
            all.push(scenario::trial_satoshi(id).0.to_string());
        }
    }
    all.into_iter().max_by_key(|s| s.chars().count()).unwrap()
}

fn long_badge() -> super::super::trial_badge::Badge {
    super::super::trial_badge::Badge {
        title: "Catch the Wind".into(),
        progress: Some("1 / 3".into()),
        main: Some("Build a Wind Turbine up on top of the leaf canopy where the breeze is clear  (0/1)".into()),
        clock: false,
    }
}

struct Pieces {
    top: Top,
    line: Vec<Rect>,
    brief: Option<Rect>,
    hint: String,
}

fn lay_out((w, h): (f32, f32), touch: bool) -> Pieces {
    let ctx = Context::default();
    crate::egui_integration::configure_style_for(&ctx, touch);
    let viewport = ViewportRect::full(w as u32, h as u32);
    let mut out = None;
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h))),
            ..Default::default()
        };
        let _ = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx();
            let view = crate::craft_ui::viewport_points(ctx, &viewport);
            let top = Top::at(ctx, view, touch);
            let mut line = Vec::new();
            if touch {
                // The touch strip: a long step, then a race clock line.
                line.push(super::super::touch_trial::draw_accent(ctx, &viewport, "Step 2 · ".to_owned() + &"Walk the river bank ".repeat(8), brand::LANTERN));
            } else {
                line.push(super::super::trial_badge::rect_on(ctx, &top, &long_badge()));
                let (clock, _, _) = super::super::trial_badge::clock_place(ctx, &top, "Cross Country", brand::LANTERN, 1234, Some(4321), 12, 60);
                line.push(clock);
            }
            let above = line.iter().copied().reduce(Rect::union);
            let keys = crate::keybindings::Bindings::defaults();
            let hint = super::super::brief::hint_line(&keys, touch);
            let brief = super::super::brief::place(ctx, &top, above, "Catch the Wind", &longest_intro(), &hint);
            out = Some(Pieces { top, line, brief, hint });
        });
    }
    out.unwrap()
}

#[test]
fn the_briefing_clock_badge_minimap_and_controls_never_overlap() {
    for size in SIZES {
        for touch in [false, true] {
            let p = lay_out(size, touch);
            let at = format!("{size:?} touch={touch}");
            let fixed: Vec<Rect> = std::iter::once(p.top.map).chain(p.top.buttons.iter().copied()).collect();
            for line in &p.line {
                assert!(p.top.view.contains_rect(*line), "{at}: trial line {line:?} leaves the view");
                for f in &fixed {
                    assert!(!line.intersects(*f), "{at}: trial line {line:?} meets {f:?}");
                }
            }
            if let Some(brief) = p.brief {
                assert!(p.top.view.contains_rect(brief), "{at}: briefing {brief:?} leaves the view");
                assert!(brief.width() <= BRIEF_MAX_W + 0.5, "{at}: {brief:?}");
                for other in p.line.iter().chain(fixed.iter()) {
                    assert!(!brief.intersects(*other), "{at}: briefing {brief:?} meets {other:?}");
                }
                for line in &p.line {
                    assert!(brief.top() >= line.bottom() + GAP - 0.5, "{at}: briefing not below the trial line");
                }
                assert!(brief.bottom() <= p.top.view.center().y, "{at}: briefing covers the crosshair");
            }
            // Desktop and tablet always have room for the introduction.
            if size.0 >= 834.0 && size.1 >= 800.0 {
                assert!(p.brief.is_some(), "{at}: no room for the briefing");
            }
            // A finger is never told to press a key.
            if touch {
                assert!(!p.hint.contains("Press"), "{at}: {}", p.hint);
            }
        }
    }
}

#[test]
fn a_phone_portrait_still_gets_the_briefing_below_the_map() {
    for touch in [false, true] {
        let p = lay_out((390.0, 844.0), touch);
        let brief = p.brief.unwrap_or_else(|| {
            panic!("touch={touch}: no briefing on a portrait phone; map {:?} line {:?} buttons {:?}", p.top.map, p.line, p.top.buttons)
        });
        assert!(brief.top() >= p.top.map.bottom(), "touch={touch}: {brief:?} vs map {:?}", p.top.map);
    }
}

#[test]
fn the_trial_line_moves_left_of_the_minimap_on_a_narrow_keyboard_window() {
    let ctx = Context::default();
    let wide = Top::at(&ctx, Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0)), false);
    assert_eq!(wide.line_slot().0, 640.0, "centred on a wide window");
    let narrow = Top::at(&ctx, Rect::from_min_size(egui::Pos2::ZERO, vec2(390.0, 844.0)), false);
    let (centre, width) = narrow.line_slot();
    assert!(centre + width * 0.5 <= narrow.map.left() - GAP + 0.5, "{centre} {width} vs {:?}", narrow.map);
}

#[test]
fn the_trial_text_has_every_glyph_it_draws() {
    let ctx = Context::default();
    crate::egui_integration::configure_style_for(&ctx, false);
    let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
    let keys = crate::keybindings::Bindings::defaults();
    let mut texts = vec![super::super::brief::hint_line(&keys, false), super::super::brief::hint_line(&keys, true), longest_intro()];
    for (token, _) in scenario::challenge_listing() {
        let Some(def) = scenario::named_builtin_def(token) else { continue };
        let run = scenario::ScenarioState::new(def);
        if let Some(b) = super::super::trial_badge::content(&run, false) {
            texts.extend([Some(b.title), b.progress, b.main].into_iter().flatten());
        }
    }
    for text in texts {
        for c in text.chars().filter(|c| !c.is_whitespace()) {
            let ok = ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(15.0), c));
            assert!(ok, "{c:?} ({:04X}) has no glyph, in {text:?}", c as u32);
        }
    }
}

/// The shelf colour is read every frame for every seat while a trial runs, and
/// again by the end card: it must never parse the bundled scenarios again
/// (review 2, N2). The listing is parsed once for the whole process.
#[test]
fn the_shelf_colour_never_parses_the_scenarios_again() {
    let (_, display) = scenario::challenge_listing()
        .into_iter()
        .find(|(_, d)| crate::postcard::token_for_challenge(d).is_some())
        .expect("a bundled challenge on a shelf");
    for _ in 0..200 {
        let _ = super::accent_for(&display);
        let _ = crate::postcard::token_for_challenge(&display);
    }
    assert_eq!(scenario::LISTING_BUILDS.load(std::sync::atomic::Ordering::Relaxed), 1, "parsed once");
    assert_ne!(super::accent_for(&display), crate::brand::LANTERN, "a bundled trial has its shelf colour");
}
