//! Panels reached from the inventory and workstations. The rendering viewport
//! uses pixels. All sizes here are in egui points, within that seat's content.

use crate::screen::ViewportRect;

/// Let Android lay out the first frame for fingers, even before egui sees a tap.
/// A touch event alone is sufficient on other targets, including headless tests.
pub(crate) fn touch(ctx: &egui::Context) -> bool {
    (crate::touch_input::TOUCH_PLATFORM && crate::touch_input::is_touch_device()) || ctx.input(|i| i.has_touch_screen())
}

/// Fit a row of nine without relying on a horizontal scroll bar. Calculate
/// this *inside* the scroll area so its bar is already out of the budget.
pub(crate) fn nine_columns(ui: &mut egui::Ui, max_slot: f32) -> f32 {
    let width = ui.available_width();
    let gap = if width < 320.0 { 2.0 } else { 4.0 };
    ui.spacing_mut().item_spacing.x = gap;
    ((width - 8.0 * gap) / 9.0).floor().clamp(1.0, max_slot)
}

/// A centred bounded panel with a pinned exit. Give the body its actual
/// height this frame, including immediately after turning or resizing.
pub(crate) fn show(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    id: egui::Id,
    title: &str,
    exit: &str,
    cap: egui::Vec2,
    contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    let area = super::viewport_points(ctx, viewport);
    let size = (area.size() - egui::Vec2::splat(16.0))
        .max(egui::Vec2::splat(1.0))
        .min(cap);
    let panel = egui::Rect::from_center_size(area.center(), size);
    ctx.layer_painter(egui::LayerId::new(egui::Order::Background, id.with("shade")))
        .rect_filled(area, 0.0, super::OVERLAY_BG);
    let mut leave = false;
    egui::Area::new(id)
        .fixed_pos(panel.min)
        .default_size(size)
        .constrain(false)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.set_clip_rect(panel);
            ui.painter().rect_filled(panel, 8.0, crate::brand::SURFACE);
            ui.scope_builder(egui::UiBuilder::new().max_rect(panel.shrink(8.0)), |ui| {
                // Text selection must not grab a drag intended to scroll a list.
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(title).size(18.0).strong().color(super::TITLE_COLOR));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        leave = ui
                            .add(egui::Button::new(exit).min_size(egui::vec2(76.0, 44.0)))
                            .clicked();
                    });
                });
                contents(ui);
            });
        });
    leave
}

/// Keep search beside Clear and above the scrolling results. Touch fields
/// use the same asynchronous OS keyboard and cancellation path as the lobby.
pub(crate) fn search(ui: &mut egui::Ui, query: &mut String, caption: &str, focus: &mut bool) -> bool {
    let before = query.clone();
    let first = std::mem::take(focus);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 86.0).max(32.0);
        if crate::touch_input::is_touch_device() && crate::touch_input::OS_KEYBOARD_PROMPT {
            ui.scope(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                crate::menu::menu_text_field_tall(ui, query, caption, caption, width, 15.0, 44.0);
            });
        } else {
            let edit = ui.add_sized([width, 44.0], egui::TextEdit::singleline(query).hint_text(caption));
            if first && !touch(ui.ctx()) {
                edit.request_focus();
            }
        }
        if ui
            .add_enabled(
                !query.is_empty(),
                egui::Button::new("Clear").min_size(egui::vec2(64.0, 44.0)),
            )
            .clicked()
        {
            query.clear();
        }
    });
    first || *query != before
}

/// Only the rows below the pinned controls scroll. On very short seats
/// the default minimum scroll height would push the last row out of reach.
pub(crate) fn scroll(ui: &egui::Ui, reset: bool) -> egui::ScrollArea {
    let list = egui::ScrollArea::vertical()
        .max_height(ui.available_height().max(1.0))
        .min_scrolled_height(1.0)
        .auto_shrink([false, false]);
    if reset { list.vertical_scroll_offset(0.0) } else { list }
}
