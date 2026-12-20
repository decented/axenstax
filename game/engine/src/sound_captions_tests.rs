use super::*;
use crate::block::{AIR, WATER_WHEEL, WATER_WHEEL_TURNING};
use crate::protocol::BlockChange;
use crate::world::World;
use ahash::AHashSet;

#[test]
fn a_joined_wheel_is_captioned_only_in_range_of_the_live_voice() {
    let mut world = World::new();
    let mut columns = AHashSet::from_iter([(-2, -1)]);
    let mut wheel = WheelSound::default();
    let mut captions = Captions::default();
    let rain = Rain::default();
    let now = Instant::now();
    let at = Vec3::new(-16.5, 65.5, -0.5);
    let eyes = [at + Vec3::Y * 28.0, at + Vec3::X * 5.0, at + Vec3::Z * 20.0];
    let mut frame = |world: &World, loaded: &AHashSet<_>, dt| {
        let gain = wheel.advance(world, loaded, eyes.into_iter(), dt);
        captions.listen(eyes.into_iter(), &rain, &wheel, now);
        (gain, [0, 1, 2].map(|i| captions.line(i, now, Effect::Drops)))
    };
    let swap = |world: &mut World, id| {
        world.apply_remote_block_change(&BlockChange::with_meta(-17, 65, -1, id, 0));
    };
    let quiet = (0.0, [None; 3]);
    swap(&mut world, WATER_WHEEL);
    assert_eq!(frame(&world, &columns, 0.25), quiet);
    swap(&mut world, WATER_WHEEL_TURNING);
    assert_eq!(frame(&world, &columns, 0.01), quiet, "no early scan");
    let (gain, lines) = frame(&world, &columns, 0.25);
    assert!(gain > 0.0);
    assert_eq!(lines, [None, Some("Wheel clacks"), Some("Wheel clacks")]);
    for block in [WATER_WHEEL, AIR] {
        swap(&mut world, block);
        assert_eq!(frame(&world, &columns, 0.01), quiet);
        swap(&mut world, WATER_WHEEL_TURNING);
        assert_eq!(frame(&world, &columns, 0.25).1, lines);
    }
    columns.clear();
    assert_eq!(frame(&world, &columns, 0.01), quiet);
    columns.insert((-2, -1));
    assert_eq!(frame(&world, &columns, 0.25).1, lines);
    assert!(world.evict_column(-2, -1));
    assert_eq!(frame(&world, &columns, 0.01), quiet);
}

#[test]
fn a_second_wheel_does_not_give_the_shared_voice_a_second_location() {
    let mut world = World::new();
    let columns = AHashSet::from_iter([(0, 0), (4, 0)]);
    world.set_block(0, 65, 0, WATER_WHEEL_TURNING);
    world.set_block(64, 65, 0, WATER_WHEEL_TURNING);
    let mut wheel = WheelSound::default();
    let a = Vec3::new(0.5, 65.5, 7.5);
    let b = Vec3::new(64.5, 65.5, 2.5);
    let mut voice = |world: &World| {
        assert!(wheel.advance(world, &columns, [a, b].into_iter(), 0.25) > 0.0);
        [wheel.heard_by(a), wheel.heard_by(b)]
    };
    assert_eq!(voice(&world), [false, true]);
    world.set_block(64, 65, 0, WATER_WHEEL);
    assert_eq!(voice(&world), [true, false]);
}

#[test]
fn standing_still_does_not_repeat_and_no_old_line_survives_its_source() {
    let mut seat = Seat::default();
    let now = Instant::now();
    seat.listen(Some(Sound::Wash), true, now);
    assert_eq!(seat.line(now, Effect::Drops, false), Some("Wheel and rain"));
    for effect in [Effect::Still, Effect::Streaks] {
        // A still Rain badge or low-detail label already names the wash.
        assert_eq!(seat.line(now, effect, false), Some("Wheel clacks"));
    }
    assert_eq!(seat.line(now, Effect::Streaks, true), Some("Wheel and rain"));
    assert_eq!(seat.line(now, Effect::Still, true), Some("Wheel clacks"));
    let later = now + ONSET;
    seat.listen(Some(Sound::Wash), true, later);
    assert_eq!(seat.line(later, Effect::Drops, false), None);
    seat.listen(Some(Sound::Patter), true, later);
    assert_eq!(seat.line(later, Effect::Drops, false), Some("Rain taps above"));
    assert_eq!(seat.line(later, Effect::Still, false), Some("Rain taps above"));
    seat.listen(None, true, later);
    assert_eq!(
        seat.line(later, Effect::Drops, false),
        None,
        "quiet wheel after the caption expired"
    );
    seat.listen(None, false, later);
    seat.listen(None, true, later);
    assert_eq!(seat.line(later, Effect::Drops, false), Some("Wheel clacks"));
    seat.listen(Some(Sound::Patter), true, later);
    assert_eq!(seat.line(later, Effect::Drops, false), Some("Wheel · soft rain"));
    seat.listen(None, false, later);
    assert_eq!(seat.line(later, Effect::Drops, false), None);
}

#[test]
fn thunder_has_one_short_window_with_no_backlog_or_departed_seats() {
    let now = Instant::now();
    let mut captions = Captions::default();
    let rain = Rain::default();
    let wheel = WheelSound::default();
    captions.listen([Vec3::X, Vec3::Y].into_iter(), &rain, &wheel, now);
    captions.seats[0].listen(Some(Sound::Wash), false, now);
    assert_eq!(captions.line(0, now, Effect::Drops), Some("Rain falls"));
    captions.thunder(now);
    for i in [0, 1] {
        assert_eq!(captions.line(i, now, Effect::Drops), Some("Thunder rolls"));
        assert_eq!(captions.line(i, now + ONSET, Effect::Drops), None);
    }
    assert_eq!(captions.line(1, now + RUMBLE, Effect::Drops), None);
    captions.listen([Vec3::X].into_iter(), &rain, &wheel, now);
    assert_eq!(captions.line(1, now, Effect::Drops), None);
    captions.clear();
    captions.listen([Vec3::X].into_iter(), &rain, &wheel, now);
    assert_eq!(captions.line(0, now, Effect::Drops), None);
}

const LINES: [&str; 6] = [
    "Wheel clacks",
    "Rain falls",
    "Rain taps above",
    "Wheel and rain",
    "Wheel · soft rain",
    "Thunder rolls",
];

fn words_fit(output: &egui::FullOutput, rect: Rect, expected: &str) {
    assert!(
        output.shapes.iter().any(|s| {
            let egui::Shape::Text(t) = &s.shape else {
                return false;
            };
            let bounds = t.galley.rect.translate(t.pos.to_vec2());
            t.galley.text() == expected && rect.contains_rect(bounds) && s.clip_rect.contains_rect(bounds)
        }),
        "missing or clipped {expected} at {rect:?}"
    );
}

#[test]
fn captions_clear_the_two_line_trial_map_rain_reticle_and_both_touch_layouts() {
    use crate::touch_input::TouchInput;
    for (w, h, scale) in [
        (580, 320, 2),
        (765, 344, 3),
        (866, 387, 3),
        (768, 576, 2),
        (576, 768, 2),
        (320, 580, 2),
        (387, 866, 3),
        (1024, 768, 1),
        (1366, 1024, 2),
    ] {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, true);
        let full = ViewportRect::full((w + 34) * scale, (h + 24) * scale);
        let (w, h) = (w as f32, h as f32);
        let safe = Rect::from_min_size(pos2(34.0, 0.0), vec2(w, h));
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(w + 34.0, h + 24.0));
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            safe_area_insets: Some(crate::ui_safe_area::egui_insets(screen.size(), safe, 1.0)),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&input.viewport_id)
            .unwrap()
            .native_pixels_per_point = Some(scale as f32);
        for left in [false, true] {
            let mut phone = TouchInput::new();
            phone.set_left_handed(left);
            for line in LINES {
                let mut drawn = Rect::NOTHING;
                let out = ctx.run_ui(input.clone(), |ui| {
                    phone.begin_hud(ui.ctx());
                    let layout = TouchLayout::for_hud(ui.ctx());
                    let message = "Step one. Return to the old crossing and take the path beside the river.";
                    let trial = crate::hud_ui::touch_trial::draw(ui.ctx(), &full, message.to_owned());
                    drawn = paint(ui.ctx(), &full, Some(layout), true, line).unwrap();
                    assert!(
                        safe.contains_rect(drawn) && !drawn.intersects(trial),
                        "{line} at {safe:?}"
                    );
                    let local = drawn.translate(-safe.min.to_vec2());
                    let on_side = |rect| layout.place_rect(w, rect);
                    assert!(!local.intersects(on_side(touch_input::minimap_rect(w, h))));
                    assert!(!local.intersects(layout.rain_cue(w, h)));
                    let shelter = Rect::from_center_size(pos2(w * 0.5, h * 0.26), vec2(120.0, 32.0));
                    let reticle = Rect::from_center_size(pos2(w * 0.5, h * 0.5), vec2(40.0, 40.0));
                    assert!(!local.intersects(shelter) && !local.intersects(reticle));
                    let diameter = egui::Vec2::splat(2.0 * touch_input::joy_radius(h));
                    let stick = Rect::from_center_size(touch_input::joystick_home(w, h), diameter);
                    assert!(!local.intersects(on_side(stick)));
                    for (kind, b) in touch_input::layout_buttons(w, h, 1.0) {
                        let button = on_side(Rect::from_min_max(pos2(b.x0, b.y0), pos2(b.x1, b.y1)));
                        assert!(!local.intersects(button), "{kind:?} under {line} at {safe:?}");
                    }
                });
                words_fit(&out, drawn, line);
            }
        }
    }
}

#[test]
fn split_screen_captions_stay_in_their_own_view_and_yield_to_a_crowded_clock() {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(640.0, 360.0))),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&input.viewport_id)
        .unwrap()
        .native_pixels_per_point = Some(2.0);
    for line in LINES {
        let mut rect = Rect::NOTHING;
        let out = ctx.run_ui(input.clone(), |ui| {
            let vp = ViewportRect {
                x: 640,
                y: 360,
                width: 640,
                height: 360,
            };
            let safe = crate::craft_ui::viewport_points(ui.ctx(), &vp);
            assert_eq!(safe.size(), vec2(320.0, 180.0));
            rect = paint(ui.ctx(), &vp, None, false, line).unwrap();
            assert!(safe.contains_rect(rect));
            let under_cover = Rect::from_center_size(
                pos2(safe.center().x, safe.top() + safe.height() * 0.26),
                vec2(120.0, 32.0),
            );
            assert!(!rect.intersects(under_cover));
            assert!(rect.right() < safe.right() - crate::minimap::MINIMAP_DISPLAY_PTS - 8.0);
            assert!(paint(ui.ctx(), &vp, None, true, line).is_none());
        });
        words_fit(&out, rect, line);
    }
}

#[test]
fn action_captions_are_local_and_damage_takes_precedence_without_a_backlog() {
    let mut captions = Captions::default();
    let now = Instant::now();
    captions.event(1, "Steps on wood", false, now);
    assert_eq!(captions.line(0, now, Effect::Drops), None);
    assert_eq!(captions.line(1, now, Effect::Drops), Some("Steps on wood"));
    captions.event(1, "You take damage", true, now);
    captions.event(1, "Soft footsteps", false, now);
    assert_eq!(captions.line(1, now, Effect::Drops), Some("You take damage"));
    assert_eq!(captions.line(1, now + ONSET, Effect::Drops), None);
}
