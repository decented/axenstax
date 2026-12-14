//! A capture can compare against a matched Master before spending paper.
//! Study shares the view controls and drawing, never the parent test.

use super::{View, draw_cells, drawable};
use crate::{
    block::BlockId,
    brand,
    gamepad::GamepadState,
    plan::{PlanData, PlanKind},
};
use egui::{Align2, Color32, FontId, Rect, StrokeKind, vec2};
use std::collections::HashMap;

#[derive(Default, Debug, PartialEq, Eq)]
struct Difference {
    kept: usize,
    changed: usize,
    added: usize,
    removed: usize,
}

/// Compare actual cells, including orientation. Positions are relative to
/// each drawing's north-west corner, independent of the camera.
fn difference(old: &PlanData, new: &PlanData, layer: Option<u8>) -> Option<Difference> {
    let index = |plan: &PlanData| {
        let mut cells = HashMap::new();
        for c in &plan.cells {
            if layer.is_some_and(|y| y != c.ry) {
                continue;
            }
            if cells
                .insert((c.rx, c.ry, c.rz), (c.block_id, c.meta))
                .is_some()
            {
                return None;
            }
        }
        Some(cells)
    };
    let mut before = index(old)?;
    let mut counts = Difference::default();
    for (at, cell) in index(new)? {
        match before.remove(&at) {
            Some(previous) if previous == cell => counts.kept += 1,
            Some(_) => counts.changed += 1,
            None => counts.added += 1,
        }
    }
    counts.removed = before.len();
    Some(counts)
}

fn comparable(old: &PlanData, new: &PlanData) -> bool {
    old.is_master
        && [old, new]
            .iter()
            .all(|p| p.kind == PlanKind::Building && drawable(p))
}

pub(crate) fn compare(
    ui: &mut egui::Ui,
    id: egui::Id,
    old: &PlanData,
    new: &PlanData,
    colour: impl Fn(BlockId) -> [f32; 3],
) {
    if !comparable(old, new) {
        return;
    }
    // A dismissed capture can be followed by a different drawing on the
    // same seat. Never bring a previous layer into a fresh comparison.
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui
        .data(|d| d.get_temp::<(u64, View)>(id))
        .filter(|(seen, _)| *seen + 1 == pass);
    let mut open = last.is_some();
    let mut view = last.map(|(_, view)| view).unwrap_or_default();
    let height = old.height.max(new.height);
    view.layer = view.layer.filter(|&y| y < height);
    let controls = ui.horizontal_wrapped(|ui| {
        let toggle = ui.button(if open {
            "Hide comparison"
        } else {
            "Compare drawings"
        });
        if toggle.clicked() {
            open = !open;
            if open {
                // The toggle can be the last visible row. Bring the two
                // drawings into view together, without a fling past them.
                toggle.scroll_to_me_animation(
                    Some(egui::Align::Min),
                    egui::style::ScrollAnimation::none(),
                );
            }
        }
        if open {
            view_controls(ui, &mut view, height, None);
        }
    });
    if !open {
        ui.data_mut(|d| d.remove::<(u64, View)>(id));
        return;
    }
    ui.data_mut(|d| d.insert_temp(id, (pass, view)));

    draw_pair(
        ui,
        [old, new],
        ["Master", "New"],
        view,
        controls.response.rect.height(),
        colour,
    );
}

/// In-game controllers use their own seat's edges. The keyboard seat
/// can also move focus between the buttons with Tab and use Enter.
pub(crate) fn view_controls(
    ui: &mut egui::Ui,
    view: &mut View,
    height: u8,
    pad: Option<&GamepadState>,
) {
    if ui.button("Turn both").clicked() || pad.is_some_and(|p| p.x_pressed) {
        view.turns = (view.turns + 1) % 4;
    }
    if ui
        .button(if view.layer.is_some() {
            "Whole"
        } else {
            "Layers"
        })
        .clicked()
        || pad.is_some_and(|p| p.y_pressed)
    {
        view.layer = if view.layer.is_some() { None } else { Some(0) };
    }
    if let Some(y) = &mut view.layer {
        let lower = ui.add_enabled(*y > 0, egui::Button::new("Down"));
        let higher = ui.add_enabled(*y + 1 < height, egui::Button::new("Up"));
        if lower.clicked() || pad.is_some_and(|p| p.dpad_down) {
            *y = y.saturating_sub(1);
        } else if higher.clicked() || pad.is_some_and(|p| p.dpad_up) {
            *y = (*y + 1).min(height - 1);
        }
    }
}

/// Both callers have bounded, non-empty Building Plans. Titles come
/// from the caller so Study never implies a Master or a relationship.
pub(crate) fn draw_pair(
    ui: &mut egui::Ui,
    [old, new]: [&PlanData; 2],
    titles: [&str; 2],
    view: View,
    controls_height: f32,
    colour: impl Fn(BlockId) -> [f32; 3],
) {
    let height = old.height.max(new.height);
    let size = [old.width.max(new.width), old.depth.max(new.depth), height];
    let Some(diff) = difference(old, new, view.layer) else {
        ui.label("These drawings have overlapping blocks.");
        return;
    };
    let width = ui.available_width();
    // Leave room for the counts on short phones. The enclosing scroll
    // area owns the clip even when the content grows taller than the pane.
    let caption_height = ui.text_style_height(&egui::TextStyle::Body).max(ui.spacing().interact_size.y);
    let caption_room = caption_height + ui.spacing().item_spacing.y * 2.0;
    let room = (ui.clip_rect().height() - controls_height - caption_room).max(94.0);
    let (area, _) = ui.allocate_exact_size(
        vec2(width, (width * 0.38).clamp(112.0, 176.0).min(room)),
        egui::Sense::hover(),
    );
    if width > 64.0 && ui.is_rect_visible(area) {
        let middle = area.center().x;
        for (plan, title, left, right) in [
            (old, titles[0], area.left(), middle - 3.0),
            (new, titles[1], middle + 3.0, area.right()),
        ] {
            let panel = Rect::from_x_y_ranges(left..=right, area.y_range());
            let painter = ui.painter_at(panel);
            painter.rect_filled(panel, 4.0, brand::DEEP_FRONTIER);
            painter.rect_stroke(panel, 4.0, (1.0, brand::BORDER), StrokeKind::Inside);
            painter.text(
                panel.center_top() + vec2(0.0, 5.0),
                Align2::CENTER_TOP,
                title,
                FontId::proportional(14.0),
                brand::LANTERN,
            );
            let mut space = panel.shrink(8.0);
            space.min.y += 20.0;
            if view
                .layer
                .is_some_and(|y| !plan.cells.iter().any(|c| c.ry == y))
            {
                painter.text(
                    space.center(),
                    Align2::CENTER_CENTER,
                    "Empty",
                    FontId::proportional(13.0),
                    Color32::LIGHT_GRAY,
                );
            } else {
                painter.add(egui::Shape::mesh(draw_cells(
                    &plan.cells,
                    size,
                    view,
                    space,
                    &colour,
                )));
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(format!(
            "{} kept · {} changed · {} added · {} removed",
            diff.kept, diff.changed, diff.added, diff.removed
        ));
        if let Some(y) = view.layer {
            ui.label(format!("Layer {} of {height}", y + 1));
        }
    });
    ui.weak("Compared from the same corner. Turning a block counts as a change.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{block, plan::CapturedCell};

    #[test]
    fn compare_a_redrawn_roof_by_cell_with_facing_and_per_floor_totals() {
        let mut old = PlanData::debug_3x3_stone();
        old.cells[0].block_id = block::STONE_STAIRS;
        let mut new = old.clone();
        new.cells[0].meta = 1;
        new.cells[1].block_id = block::OAK_PLANKS;
        new.cells.pop();
        new.height = 2;
        new.cells.push(CapturedCell {
            ry: 1,
            ..new.cells[2]
        });
        new.cells.reverse();
        let lower = Difference {
            kept: 6,
            changed: 2,
            added: 0,
            removed: 1,
        };
        assert_eq!(
            difference(&old, &new, None),
            Some(Difference { added: 1, ..lower })
        );
        assert_eq!(difference(&old, &new, Some(0)), Some(lower));
        assert_eq!(
            difference(&old, &new, Some(1)),
            Some(Difference {
                added: 1,
                ..Default::default()
            })
        );
        new.cells.push(new.cells[0]);
        assert!(difference(&old, &new, None).is_none());
    }

    #[test]
    fn a_copy_never_offers_a_parent_and_a_drawing_is_bounded() {
        let mut old = PlanData::debug_3x3_stone();
        let new = old.clone();
        assert!(comparable(&old, &new));
        old.is_master = false;
        assert!(!comparable(&old, &new));
        old.is_master = true;
        old.kind = PlanKind::Art;
        assert!(!comparable(&old, &new));
        old.kind = PlanKind::Building;
        old.cells = vec![old.cells[0]; super::super::MAX_CELLS + 1];
        assert!(!comparable(&old, &new));
    }

    #[test]
    fn same_corner_aligns_a_short_pier_and_a_long_one_after_every_turn() {
        let cell = PlanData::debug_3x3_stone().cells[0];
        let longer = [cell, CapturedCell { rx: 4, ..cell }];
        let area = Rect::from_min_size(egui::pos2(12.0, 17.0), vec2(100.0, 132.0));
        for turns in 0..4 {
            for layer in [None, Some(0)] {
                let render = |cells: &[CapturedCell]| {
                    draw_cells(cells, [5, 2, 1], View { turns, layer }, area, |_| {
                        [1.0, 0.0, 0.0]
                    })
                };
                let a = render(&[cell]);
                let b = render(&longer);
                assert!(!a.vertices.is_empty() && b.vertices.len() > a.vertices.len());
                for v in a.vertices {
                    assert!(
                        b.vertices
                            .iter()
                            .any(|w| v.pos == w.pos && v.color == w.color)
                    );
                    assert!(area.expand(0.01).contains(v.pos));
                }
            }
        }
    }
}
