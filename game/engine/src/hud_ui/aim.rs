//! One short, non-interactive reading for the current in-reach target.
//! The caller has already resolved this seat's competing hints.
use crate::screen::ViewportRect;

pub(crate) fn draw(ctx: &egui::Context, viewport: &ViewportRect, seat: usize, text: String) {
    let safe = crate::craft_ui::viewport_points(ctx, viewport);
    let centre_y = (viewport.y as f32 + viewport.height as f32 * 0.5) / ctx.pixels_per_point().max(0.5);
    paint(ctx, safe, centre_y, seat, crate::touch_input::is_touch_device(), text);
}

/// Paint directly. This label has no hit target and follows the same
/// in-reach crosshair on touch, pad and mouse, even at low detail.
fn paint(ctx: &egui::Context, safe: egui::Rect, centre_y: f32, seat: usize, touch: bool, text: String) -> egui::Rect {
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new(("aim_hint", seat)),
        ))
        .with_clip_rect(safe);
    let width = if touch {
        crate::touch_input::objective_rect(safe.width(), safe.height()).width()
    } else {
        safe.width()
    };
    let colour = egui::Color32::WHITE;
    let mut job =
        egui::text::LayoutJob::simple(text, egui::FontId::proportional(14.0), colour, (width - 24.0).max(40.0));
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    let size = galley.size() + egui::vec2(18.0, 10.0);
    let bottom = centre_y - (safe.height() * 0.08).clamp(22.0, 56.0);
    let bounds = egui::Rect::from_center_size(egui::pos2(safe.center().x, bottom - size.y * 0.5), size);
    if safe.contains_rect(bounds) {
        painter.rect_filled(bounds, 6.0, egui::Color32::from_black_alpha(220));
        painter.galley(bounds.center() - galley.rect.center().to_vec2(), galley, colour);
    }
    bounds
}

#[cfg(test)]
pub(crate) fn assert_legible(lines: &[String]) {
    for (w, h, scale, split) in [
        (800, 360, 3, false),
        (360, 640, 3, false),
        (580, 320, 3, false),
        (768, 576, 2, false),
        (768, 1024, 2, false),
        (1024, 768, 2, false),
        (640, 360, 1, true),
        (640, 360, 2, true),
    ] {
        let ctx = egui::Context::default();
        let touch = !split;
        crate::egui_integration::configure_style_for(&ctx, touch);
        ctx.set_pixels_per_point(scale as f32);
        let mut viewport = ViewportRect::full(w * scale, h * scale);
        if split {
            viewport.width /= 2;
            viewport.height /= 2;
            viewport.x = viewport.width;
            viewport.y = viewport.height;
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, h as f32),
            )),
            safe_area_insets: touch.then_some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                left: 34.0,
                right: 0.0,
                top: 0.0,
                bottom: 24.0,
            })),
            ..Default::default()
        };
        for expected in lines {
            let mut rect = egui::Rect::NOTHING;
            let output = ctx.run_ui(input.clone(), |ui| {
                let safe = crate::craft_ui::viewport_points(ui.ctx(), &viewport);
                let centre_y = (viewport.y as f32 + viewport.height as f32 * 0.5) / scale as f32;
                rect = paint(ui.ctx(), safe, centre_y, 0, touch, expected.clone());
                assert!(safe.contains_rect(rect), "{rect:?} at {safe:?}");
                assert!(rect.bottom() <= centre_y - 20.0);
                if touch {
                    for (kind, b) in crate::touch_input::layout_buttons(safe.width(), safe.height(), 1.0) {
                        let button = egui::Rect::from_min_max(egui::pos2(b.x0, b.y0), egui::pos2(b.x1, b.y1));
                        assert!(
                            !rect.intersects(button.translate(safe.min.to_vec2())),
                            "{kind:?} at {safe:?}"
                        );
                    }
                    let map = crate::touch_input::minimap_rect(safe.width(), safe.height());
                    assert!(!rect.intersects(map.translate(safe.min.to_vec2())));
                }
            });
            assert!(
                output.shapes.iter().any(|s| {
                    let egui::Shape::Text(t) = &s.shape else { return false };
                    let bounds = t.galley.rect.translate(t.pos.to_vec2());
                    t.galley.text() == expected.as_str()
                        && rect.contains_rect(bounds)
                        && s.clip_rect.contains_rect(bounds)
                }),
                "legible words at {w} × {h}"
            );
        }
    }
}
