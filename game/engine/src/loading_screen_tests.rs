//! Inspect the actual egui output, including clipping, on the first painted frame.
use super::*;
use egui::{Context, Rect, Shape, pos2, vec2};

fn paint(
    ctx: &Context,
    state: &LoadingState,
    size: egui::Vec2,
    ppp: f32,
    progress: f32,
    signer: bool,
) -> (Rect, egui::FullOutput) {
    let content = Rect::from_min_size(pos2(34.0, 8.0), size);
    let full = content.max.to_vec2() + vec2(7.0, 24.0);
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, full)),
        safe_area_insets: Some(crate::ui_safe_area::egui_insets(full, content, 1.0)),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&input.viewport_id)
        .unwrap()
        .native_pixels_per_point = Some(ppp);
    ctx.begin_pass(input);
    draw_loading_screen(ctx, state, progress, load_status(signer));
    (content, ctx.end_pass())
}

fn surface(output: &egui::FullOutput, colour: egui::Color32) -> Option<Rect> {
    output.shapes.iter().find_map(|s| match &s.shape {
        Shape::Rect(r) if r.fill == colour => Some(r.rect),
        _ => None,
    })
}

#[test]
fn every_loading_tip_and_signer_fit_the_usable_surface() {
    for (w, h, ppp, touch) in [
        (766.0, 336.0, 3.0, true),
        (866.0, 387.0, 2.75, true),
        (580.0, 320.0, 2.0, true),
        (768.0, 552.0, 1.5, true),
        (320.0, 580.0, 2.0, true),
        (387.0, 866.0, 2.75, true),
        (552.0, 768.0, 1.25, true),
        (1280.0, 720.0, 1.0, false),
        (1920.0, 1080.0, 1.25, false),
    ] {
        let ctx = Context::default();
        crate::egui_integration::configure_style_for(&ctx, touch);
        let mut state = LoadingState::for_device("test".into(), touch);
        for i in 0..state.cards.len() {
            state.pos = i;
            let card = state.current_card().unwrap();
            for signer in [false, true] {
                let (usable, output) = paint(&ctx, &state, vec2(w, h), ppp, 0.5, signer);
                assert!((output.pixels_per_point - ppp).abs() < 0.01);
                let frame = surface(&output, brand::SURFACE).expect("tip surface");
                let bar = surface(&output, brand::BORDER).expect("progress track");
                assert!(
                    usable.contains_rect(frame) && usable.contains_rect(bar),
                    "{w}x{h} {}",
                    card.title
                );
                let mut text = Vec::new();
                let mut images = 0;
                for s in &output.shapes {
                    match &s.shape {
                        Shape::Text(t) => {
                            let rect = t.galley.rect.translate(t.pos.to_vec2());
                            let copy = t.galley.text();
                            assert!(
                                usable.contains_rect(rect) && s.clip_rect.contains_rect(rect),
                                "{w}x{h} {copy} {rect:?}"
                            );
                            text.push((copy, rect));
                        }
                        Shape::Mesh(_) => {
                            let rect = s.shape.visual_bounding_rect();
                            assert!(usable.contains_rect(rect) && rect.bottom() < bar.top());
                            images += 1;
                        }
                        _ => {}
                    }
                }
                assert_eq!(images, 2, "mark and wordmark");
                let find = |copy: &str| text.iter().find(|(t, _)| *t == copy).map(|(_, r)| *r);
                let label = find("TIP").expect("plain text label");
                let title = find(&card.title).expect("complete title");
                let body = find(&card.body).expect("complete wrapped body");
                assert!(
                    frame.contains_rect(label)
                        && frame.contains_rect(title)
                        && frame.contains_rect(body)
                );
                assert!(
                    bar.bottom() < frame.top()
                        && label.bottom() < title.top()
                        && title.bottom() < body.top()
                );
                let status = find(SIGNER_WAIT_STATUS);
                assert_eq!(status.is_some(), signer);
                if let Some(status) = status {
                    assert!(bar.bottom() < status.top() && status.bottom() < frame.top());
                }
            }
        }
    }
}

#[test]
fn progress_paints_only_the_completed_share_even_without_a_card() {
    let ctx = Context::default();
    let mut state = LoadingState::new("empty".into());
    state.order.clear();
    for (progress, expected) in [
        (-1.0, 0.0),
        (0.0, 0.0),
        (0.25, 0.25),
        (1.0, 1.0),
        (2.0, 1.0),
    ] {
        let (_, output) = paint(&ctx, &state, vec2(580.0, 320.0), 2.0, progress, true);
        let bar = surface(&output, brand::BORDER).unwrap();
        let filled = surface(&output, brand::COPPER).map_or(0.0, |r| r.width());
        assert!((filled / bar.width() - expected).abs() < 0.001);
        assert!(surface(&output, brand::SURFACE).is_none());
    }
}

#[test]
fn reduce_motion_steadies_the_loading_mark_but_leaves_progress_live() {
    let ctx = Context::default();
    let state = LoadingState::new("test".into());
    let render = |time, progress, still| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(766.0, 336.0))),
            time: Some(time),
            ..Default::default()
        };
        ctx.begin_pass(input);
        crate::egui_integration::set_reduce_motion(&ctx, still);
        draw_loading_screen(&ctx, &state, progress, None);
        let out = ctx.end_pass();
        let mark = out
            .shapes
            .iter()
            .find(|s| matches!(s.shape, Shape::Mesh(_)))
            .unwrap();
        (
            mark.shape.visual_bounding_rect(),
            surface(&out, brand::COPPER).unwrap(),
        )
    };
    let (rest, bar) = render(0.0, 0.25, true);
    let (same, more) = render(0.9, 0.75, true);
    assert_eq!(rest, same);
    assert!(more.width() > bar.width());
    let (moving, _) = render(2.5, 0.75, false);
    assert!((moving.center().y - rest.center().y).abs() > 1.0);
}
