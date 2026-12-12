//! Exercise the same overlay and physical touch events as play. Nothing
//! here changes the process-wide touch device flag or needs a GPU.
use super::*;
use egui::{Pos2, Rect, Shape, Vec2, pos2, vec2};

fn paint(ctx: &egui::Context, touch: &TouchInput, surface: Vec2, safe: Rect) -> egui::FullOutput {
    let scale = touch.pixels_per_point;
    ctx.set_pixels_per_point(scale);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, surface / scale)),
        safe_area_insets: Some(crate::ui_safe_area::egui_insets(surface, safe, scale)),
        ..Default::default()
    };
    let mut out = egui::FullOutput::default();
    // Let the Area finish its measuring pass and fade in.
    for _ in 0..12 {
        out = ctx.run_ui(raw.clone(), |ui| {
            touch.begin_hud(ui.ctx());
            draw_touch_overlay(ui.ctx(), touch);
        });
    }
    out
}

#[test]
fn left_handed_hit_targets_follow_the_paint_across_cutouts_and_rotation() {
    let ctx = egui::Context::default();
    let mut touch = TouchInput::new();
    touch.set_left_handed(true);
    touch.objective = Some(false);
    touch.grapple_shown = true;
    // Window pixels, insets (left, top, right, bottom) and display scale.
    for (surface, [l, t, r, b], scale) in [
        (vec2(2400.0, 1080.0), [103.0, 0.0, 0.0, 72.0], 3.0),
        (vec2(2400.0, 1080.0), [0.0, 0.0, 103.0, 72.0], 3.0),
        (vec2(2400.0, 1080.0), [80.0, 10.0, 52.0, 53.0], 2.625),
        (vec2(1080.0, 2400.0), [0.0, 103.0, 0.0, 72.0], 2.75),
        (vec2(1200.0, 720.0), [40.0, 24.0, 0.0, 56.0], 2.0),
        (vec2(1536.0, 1152.0), [0.0, 0.0, 0.0, 48.0], 2.0),
        (vec2(1152.0, 1536.0), [0.0, 0.0, 0.0, 0.0], 2.0),
        (vec2(960.0, 1920.0), [0.0, 0.0, 0.0, 0.0], 3.0),
    ] {
        let safe = Rect::from_min_max(pos2(l, t), surface.to_pos2() - vec2(r, b));
        touch.set_safe_rect(safe, scale);
        assert!(touch.joystick_id.is_none() && touch.look_id.is_none());
        let out = paint(&ctx, &touch, surface, safe);
        let screen = ctx.content_rect();
        let (w, h) = (screen.width(), screen.height());
        let layout = TouchLayout::for_hud(&ctx);
        assert!(layout == TouchLayout::LeftHanded);
        let offset = screen.min.to_vec2();
        let map = layout.place_rect(w, minimap_rect(w, h)).translate(offset);
        assert!(screen.contains_rect(map) && map.right() < screen.center().x);
        let (hint_anchor, hint_width) = layout.hint(w, h);
        let hint = Rect::from_min_size(
            hint_anchor + offset - vec2(hint_width / 2.0, 0.0),
            vec2(hint_width, 44.0),
        );
        assert!(screen.contains_rect(hint) && !map.intersects(hint));
        let ring = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Circle(c) if (c.radius - joy_radius(h)).abs() < 0.01 => Some(c.center),
                _ => None,
            })
            .expect("idle stick");
        assert!(ring.x > screen.center().x);
        let stick = Rect::from_center_size(ring, Vec2::splat(joy_radius(h) * 2.0));
        assert!(screen.contains_rect(stick));
        let bar = crate::hud_ui::hotbar_geom(screen.left(), screen.top(), w, h);
        let (x, y, side) = layout.offhand(&bar);
        let swap = Rect::from_min_size(pos2(x, y), Vec2::splat(side));
        assert!(
            screen.contains_rect(swap)
                && swap.left() > bar.x + bar.total_w
                && !swap.intersects(stick)
        );
        let counts = crate::hud_ui::vital_counts_origin(
            screen.left(),
            screen.top(),
            w,
            h,
            76.0,
            34.0,
            Some(layout),
        );
        let status = Rect::from_min_size(counts, vec2(76.0, 34.0));
        assert!(!status.intersects(stick) && status.max.x < screen.center().x);

        let buttons: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Rect(b) if b.fill == button_fill(false) => Some(b.rect),
                _ => None,
            })
            .collect();
        assert_eq!(buttons.len(), 11, "painted buttons at {screen:?}");
        for ((kind, standard), rect) in layout_buttons(w, h, 1.0).into_iter().zip(buttons) {
            assert!(
                screen.contains_rect(rect)
                    && (rect.right() + standard.x0 - screen.right()).abs() < 0.1
            );
            assert!(!rect.intersects(map) && !rect.intersects(stick) && !rect.intersects(swap));
            assert!(
                !rect.intersects(status) && !rect.intersects(hint),
                "{kind:?} at {screen:?}"
            );
            for p in [
                rect.center(),
                rect.min + Vec2::splat(1.0),
                rect.max - Vec2::splat(1.0),
            ] {
                let hit = touch.classify_zone(p.x * scale, p.y * scale);
                assert!(
                    matches!(hit, TouchZone::Button(k) if k == kind),
                    "{kind:?} at {p:?} on {screen:?}"
                );
            }
        }
        for i in 0..9 {
            let x = bar.x + i as f32 * (bar.slot + bar.gap) + bar.slot / 2.0;
            touch.on_touch_start(1, x * scale, (bar.y + bar.slot / 2.0) * scale);
            assert_eq!(touch.hotbar_select.take(), Some(i));
            touch.on_touch_end(1);
        }
        touch.on_touch_start(2, swap.center().x * scale, swap.center().y * scale);
        assert!(touch.to_intent().swap_hands);
        touch.on_touch_end(2);
        touch.end_frame();

        // Start beyond the usable edge, then drive and look simultaneously.
        touch.on_touch_start(3, safe.right() + 1.0, ring.y * scale);
        assert!(touch.joystick_id.is_none() && touch.look_id.is_none());
        touch.on_touch_start(4, ring.x * scale, ring.y * scale);
        touch.on_touch_move(4, (ring.x + joy_radius(h)) * scale, ring.y * scale);
        let gaze = screen.center() * scale;
        touch.on_touch_start(5, gaze.x, gaze.y);
        touch.on_touch_move(5, gaze.x + 20.0, gaze.y - 10.0);
        let intent = touch.to_intent();
        assert!(intent.move_right > 0.99 && intent.sprint);
        assert!(intent.look_dx > 0.0 && intent.look_dy < 0.0);
        // Deliberately hold both fingers through the next change of posture.
    }
    touch.set_left_handed(false);
    touch.begin_hud(&ctx);
    assert!(TouchLayout::for_hud(&ctx) == TouchLayout::Standard);
}

#[test]
fn left_handed_plan_and_steps_labels_trigger_only_the_action_they_name() {
    let ctx = egui::Context::default();
    let mut touch = TouchInput::new();
    let surface = vec2(2400.0, 1080.0);
    let safe = Rect::from_min_max(pos2(103.0, 0.0), pos2(2400.0, 1008.0));
    touch.set_safe_rect(safe, 3.0);
    touch.set_left_handed(true);
    touch.set_positioning_plan(true);
    touch.objective = Some(false);
    let out = paint(&ctx, &touch, surface, safe);
    for label in ["Turn", "Build", "Cancel", "Steps"] {
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        touch.on_touch_start(6, pos.x * 3.0, pos.y * 3.0);
        touch.on_touch_end(6);
        let frame = touch.to_intent();
        assert_eq!(frame.rotate_ghost_cw, label == "Turn");
        assert_eq!(frame.break_block, label == "Build");
        assert_eq!(frame.place_block, label == "Cancel");
        assert_eq!(touch.take_objective_pressed(), label == "Steps");
        let tick = touch.take_tick_intent();
        assert!(!tick.toggle_inventory && !tick.break_block && !tick.place_block && !tick.use_held);
        touch.end_frame();
    }
    touch.set_pause_only(true);
    let out = paint(&ctx, &touch, surface, safe);
    let mut buttons = out.shapes.iter().filter_map(|s| match &s.shape {
        Shape::Rect(b) if b.fill == button_fill(false) => Some(b.rect),
        _ => None,
    });
    let pause = buttons.next().expect("Pause still available").center();
    assert!(buttons.next().is_none() && pause.x > ctx.content_rect().center().x);
    touch.on_touch_start(7, pause.x * 3.0, pause.y * 3.0);
    assert!(touch.take_pause_pressed());
}

#[test]
fn reduce_motion_rain_cue_leaves_both_control_layouts_and_the_view_clear() {
    for (w, h) in [
        (580.0, 320.0),
        (765.0, 344.0),
        (766.0, 336.0),
        (866.0, 387.0),
        (768.0, 576.0),
        (576.0, 768.0),
        (320.0, 580.0),
        (387.0, 866.0),
    ] {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
        for layout in [TouchLayout::Standard, TouchLayout::LeftHanded] {
            let badge = layout.rain_cue(w, h);
            assert!(screen.contains_rect(badge));
            assert!(!badge.intersects(objective_rect(w, h)));
            assert!(!badge.intersects(layout.place_rect(w, minimap_rect(w, h))));
            assert!(!badge.intersects(Rect::from_center_size(
                layout.stick(w, h),
                Vec2::splat(2.0 * joy_radius(h))
            )));
            assert!(!badge.contains(screen.center()));
            for (kind, b) in layout.buttons(w, h, 1.0) {
                let bounds = Rect::from_min_max(pos2(b.x0, b.y0), pos2(b.x1, b.y1));
                assert!(!badge.intersects(bounds), "rain covers {kind:?} at {w}×{h}");
            }
        }
    }
}
