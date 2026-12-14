//! The Workshop mannequin on touch. This only edits the existing draft.
//! Close returns to the real ray test. Pin, Undo and Redo return to that
//! same frame handler too, so the modal cannot swallow the requested action.

use super::SkinPanelResult;
use crate::SkinPaintSession;
use crate::block::BlockRegistry;
use crate::craft_ui::panel;
use crate::item::{DYES, Item, dye_skin_color};
use crate::screen::ViewportRect;
use crate::skin_paint::{PaintTool, hex_of};
use crate::skin_uv::ArmModel;
use egui::{Button, Color32, Stroke, Ui, vec2};

const HEIGHT: f32 = 44.0;

pub(super) fn draw(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    session: &mut SkinPaintSession,
    registry: &BlockRegistry,
) -> SkinPanelResult {
    let mut out = SkinPanelResult::default();
    let close = panel::show(
        ctx,
        viewport,
        egui::Id::new(("touch_skin_paint", session.project_id)),
        &format!("Paint  ·  {}", session.tool.label()),
        "Close",
        vec2(566.0, 646.0),
        |ui| {
            ui.spacing_mut().button_padding.x = 6.0;
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.spacing_mut().interact_size.y = HEIGHT;
            ui.spacing_mut().scroll.floating = false;
            // Keep Pin away from Close. No scrolling is needed to finish
            // or to back out of a change on a short phone.
            let size = vec2(cell_width(ui, 3), HEIGHT);
            ui.horizontal(|ui| {
                out.pin = ui.add(Button::new("Pin").min_size(size)).clicked();
                out.undo = ui
                    .add_enabled(!session.undo.is_empty(), Button::new("Undo").min_size(size))
                    .clicked();
                out.redo = ui
                    .add_enabled(!session.redo.is_empty(), Button::new("Redo").min_size(size))
                    .clicked();
            });
            panel::scroll(ui, false).show(ui, |ui| {
                ui.label("Choose a colour. Close, aim and tap Dab. Pin saves and wears this look.");
                let cols = if ui.available_width() >= 502.0 { 8 } else { 4 };
                for row in DYES.chunks(cols) {
                    ui.horizontal(|ui| {
                        let width = cell_width(ui, cols);
                        for &dye in row {
                            if let Some(c) = dye_skin_color(dye, registry) {
                                let name = Item::Material(dye).name(registry);
                                swatch(ui, session, c, name.trim_end_matches(" Dye"), width);
                            }
                        }
                    });
                }
                tools(ui, session);
                mix(ui, session);
                if !session.recent.is_empty() {
                    ui.label("Recent colours");
                    for row in session.recent.clone().chunks(cols) {
                        ui.horizontal(|ui| {
                            let width = cell_width(ui, cols);
                            for &c in row {
                                swatch(ui, session, c, &hex_of(c), width);
                            }
                        });
                    }
                }
            });
        },
    );
    out.close = close || out.pin || out.undo || out.redo;
    out
}

fn cell_width(ui: &Ui, columns: usize) -> f32 {
    let gap = ui.spacing().item_spacing.x;
    ((ui.available_width() + gap) / columns as f32 - gap).floor().max(1.0)
}

/// A named swatch with a two-tone ring, legible against both black and white.
fn swatch(ui: &mut Ui, session: &mut SkinPaintSession, c: [u8; 4], name: &str, width: f32) {
    let (rect, press) = ui.allocate_exact_size(vec2(width, HEIGHT), egui::Sense::click());
    if press.clicked() {
        session.set_color(c);
    }
    let p = ui.painter();
    p.rect_filled(rect, 5.0, Color32::from_rgb(c[0], c[1], c[2]));
    let mut caption = rect.shrink(3.0);
    caption.min.y = rect.bottom() - 21.0;
    p.rect_filled(caption, 2.0, Color32::from_black_alpha(200));
    p.text(
        caption.center(),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(11.0),
        Color32::WHITE,
    );
    if session.picked_color == Some(c) && session.tool != PaintTool::Eraser {
        p.rect_stroke(rect, 5.0, Stroke::new(3.0_f32, Color32::BLACK), egui::StrokeKind::Inside);
        p.rect_stroke(rect, 5.0, Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Inside);
    }
}

fn choice(ui: &mut Ui, label: &str, selected: bool, width: f32) -> bool {
    let mut button = Button::new(label).min_size(vec2(width, HEIGHT));
    if selected {
        button = button
            .fill(crate::brand::FOREST)
            .stroke(Stroke::new(2.0_f32, crate::brand::LANTERN));
    }
    ui.add(button).clicked()
}

fn tools(ui: &mut Ui, session: &mut SkinPaintSession) {
    use PaintTool::{Brush, Darken, Eraser, Fill, Lighten, Noise};
    ui.label("Tools");
    let third = cell_width(ui, 3);
    for row in [[Brush, Fill, Eraser], [Lighten, Darken, Noise]] {
        ui.horizontal(|ui| {
            for tool in row {
                if choice(ui, tool.label(), tool == session.tool, third) {
                    session.tool = tool;
                }
            }
        });
    }
    ui.label(match session.tool {
        Brush => "A bare hand without a colour rubs out paint.",
        Fill => "Fill a patch of one colour on this face.",
        Eraser => "Remove clothes or restore the original body colour.",
        Lighten | Darken | Noise => "Change the shade under the brush. Ignores the chosen colour.",
    });
    ui.horizontal(|ui| {
        for size in 1..=3 {
            if choice(ui, &format!("Size {size}"), session.brush == size, third) {
                session.brush = size;
            }
        }
    });
    let half = cell_width(ui, 2);
    ui.horizontal(|ui| {
        if choice(ui, "Body", !session.clothes_on, half) {
            session.clothes_on = false;
        }
        if choice(ui, "Clothes", session.clothes_on, half) {
            session.clothes_on = true;
        }
    });
    ui.horizontal(|ui| {
        if choice(ui, "Mirror", session.mirror, half) {
            session.mirror = !session.mirror;
        }
        if choice(ui, "Grid", session.grid.on, half) {
            session.grid.on = !session.grid.on;
            session.grid.invalidate();
        }
    });
    ui.horizontal(|ui| {
        if choice(ui, "Limbs together", !session.limbs_apart, half) {
            session.limbs_apart = false;
        }
        if choice(ui, "Limbs apart", session.limbs_apart, half) {
            session.limbs_apart = true;
        }
    });
    ui.horizontal(|ui| {
        for (label, model) in [("Classic arms", ArmModel::Classic), ("Slim arms", ArmModel::Slim)] {
            if choice(ui, label, session.arm_model == model, half) && session.arm_model != model {
                session.arm_model = model;
                session.grid.invalidate();
            }
        }
    });
}

/// The desktop hex field and colour popup need a keyboard or a precise
/// pointer. These sliders can choose the same opaque colours with a finger.
fn mix(ui: &mut Ui, session: &mut SkinPaintSession) {
    let mut c = session.picked_color.unwrap_or([255; 4]);
    ui.label(format!("Mix a colour  {}", hex_of(c)));
    for (index, channel) in ["Red", "Green", "Blue"].iter().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 96.0).max(60.0);
            if ui
                .add(egui::Slider::new(&mut c[index], 0..=255).show_value(false))
                .changed()
            {
                c[3] = 255;
                session.set_color(c);
            }
            ui.label(format!("{channel}  {}", c[index]));
        });
    }
}

#[cfg(test)]
#[path = "hud_ui_touch_paint_tests.rs"]
mod tests;
