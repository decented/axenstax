//! Rig Studio for a short screen. Close and Spawn stay fixed, with the
//! motion and the first parts directly beneath them. The skeleton picker
//! comes last because changing shape clears the current assignments.

use egui::{Button, RichText, Ui, vec2};

use super::{AIR, AnimClip, BlockRegistry, RigStudioResult, RigStudioState, SkeletonKind};
use crate::{brand, ui_safe_area::HIT};

pub(super) fn show(
    ctx: &egui::Context,
    state: &RigStudioState,
    registry: &BlockRegistry,
    held_name: Option<&str>,
) -> RigStudioResult {
    let mut result = RigStudioResult::default();
    let safe = ctx.content_rect().shrink(8.0);
    let size = safe.size().min(vec2(680.0, 540.0));
    let frame = egui::Frame::new()
        .fill(brand::DEEP_FRONTIER)
        .stroke(egui::Stroke::new(1.0_f32, brand::BORDER))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(10));
    let inner = size - frame.total_margin().sum();
    egui::Area::new(egui::Id::new("rig_studio_touch"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(safe.center())
        .default_size(size)
        .movable(false)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(inner.x.max(1.0));
                ui.style_mut().interaction.selectable_labels = false;
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let top = ui.cursor().top();
                let title = RichText::new("Rig Studio")
                    .strong()
                    .size(18.0)
                    .color(brand::LANTERN);
                let stacked = inner.x < 266.0;
                if stacked {
                    ui.label(title.clone());
                }
                ui.horizontal(|ui| {
                    if !stacked {
                        ui.label(title);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let width = ((ui.available_width() - 8.0) * 0.5).clamp(64.0, 108.0);
                        let size = vec2(width, HIT);
                        let spawn = Button::new(
                            RichText::new("Spawn")
                                .size(16.0)
                                .strong()
                                .color(brand::STONE),
                        )
                        .fill(brand::FOREST)
                        .min_size(size);
                        let built = state.assigned.iter().any(|&block| block != AIR);
                        result.spawn = ui.add_enabled(built, spawn).clicked();
                        result.close_requested = ui
                            .add(Button::new(RichText::new("Close").size(16.0)).min_size(size))
                            .clicked();
                    });
                });
                let height = (inner.y - (ui.cursor().top() - top) - 1.0).max(1.0);
                egui::ScrollArea::vertical()
                    .id_salt("rig_studio_parts")
                    .min_scrolled_height(1.0)
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        editor(ui, state, registry, held_name, &mut result);
                    });
            });
        });
    if result.close_requested || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return RigStudioResult {
            close_requested: true,
            ..Default::default()
        };
    }
    result
}

fn editor(
    ui: &mut Ui,
    state: &RigStudioState,
    registry: &BlockRegistry,
    held_name: Option<&str>,
    result: &mut RigStudioResult,
) {
    let tip = match held_name {
        Some(name) => format!("Tap a part to build it with {name}."),
        None => "Close and select a block on the hotbar to build a part.".to_owned(),
    };
    ui.label(RichText::new(tip).size(15.0));
    ui.columns(AnimClip::PICKER.len(), |columns| {
        for (col, clip) in columns.iter_mut().zip(AnimClip::PICKER) {
            let selected = state.clip == clip;
            let button = Button::new(RichText::new(clip.name()).size(15.0))
                .selected(selected)
                .min_size(vec2(col.available_width(), HIT));
            if col.add(button).clicked() && !selected {
                result.set_clip = Some(clip);
            }
        }
    });
    let count = if ui.available_width() >= 414.0 { 3 } else { 2 };
    for (row, group) in state.skeleton.parts().chunks(count).enumerate() {
        ui.columns(count, |columns| {
            for (i, (col, part)) in columns.iter_mut().zip(group).enumerate() {
                let index = row * count + i;
                let block = state.assigned.get(index).copied().unwrap_or(AIR);
                let label = part_label(part.name);
                let text = if block == AIR {
                    label.to_owned()
                } else {
                    format!(
                        "{label}\n{}",
                        crate::item::Item::Block(block).name(registry)
                    )
                };
                let button = Button::new(RichText::new(text).size(15.0))
                    .wrap()
                    .min_size(vec2(col.available_width(), 50.0));
                if col.add_enabled(held_name.is_some(), button).clicked() {
                    result.set_part = Some(index);
                }
            }
        });
    }
    ui.separator();
    ui.label(RichText::new("Changing the skeleton clears your parts.").size(15.0));
    ui.horizontal_wrapped(|ui| {
        for kind in SkeletonKind::ALL {
            let label = match kind {
                SkeletonKind::Biped => "Biped",
                SkeletonKind::Quadruped => "Quadruped",
                SkeletonKind::Bird => "Bird",
                SkeletonKind::Fish => "Fish",
                SkeletonKind::SwayingPlant => "Swaying plant",
            };
            let selected = kind == state.skeleton;
            let button = Button::new(RichText::new(label).size(15.0))
                .selected(selected)
                .min_size(vec2(76.0, HIT));
            if ui.add(button).clicked() && !selected {
                result.select = Some(kind);
            }
        }
    });
}

fn part_label(name: &str) -> &str {
    match name {
        "head" => "Head",
        "body" => "Body",
        "beak" => "Beak",
        "tail" => "Tail",
        "arm_l" => "Left arm",
        "arm_r" => "Right arm",
        "leg_l" => "Left leg",
        "leg_r" => "Right leg",
        "leg_fl" => "Front left leg",
        "leg_fr" => "Front right leg",
        "leg_bl" => "Back left leg",
        "leg_br" => "Back right leg",
        "wing_l" => "Left wing",
        "wing_r" => "Right wing",
        "fin_l" => "Left fin",
        "fin_r" => "Right fin",
        "base" => "Base",
        "segment_1" => "Segment 1",
        "segment_2" => "Segment 2",
        "segment_3" => "Segment 3",
        _ => name,
    }
}
