//! Read a Plan without placing it. The Site Board uses the same drawing as
//! Inspect. The only state kept here is a seat's choice of view.

use crate::block::BlockId;
use crate::brand;
use crate::plan::{CapturedCell, PlanData};
use egui::{Color32, Mesh, Pos2, Rect, vec2};

mod comparison;
pub(crate) use comparison::{compare, draw_pair, view_controls};

// At most 12 vertices per cell. Larger designs keep the existing text
// footprint. Never pass a cell outside its advertised box to rotate_cells.
pub(crate) const MAX_CELLS: usize = 1024;

#[derive(Clone, Copy, Default)]
pub(crate) struct View {
    turns: u8,
    layer: Option<u8>,
}

fn drawable(plan: &PlanData) -> bool {
    (1..=MAX_CELLS).contains(&plan.cells.len())
        && plan
            .cells
            .iter()
            .all(|c| c.rx < plan.width && c.ry < plan.height && c.rz < plan.depth)
}

/// Draw individual blocks and their shadows as one mesh. A slice looks
/// straight down, with room for the grid even when the whole layer is empty.
fn drawing(plan: &PlanData, view: View, area: Rect, colour: impl Fn(BlockId) -> [f32; 3]) -> Mesh {
    draw_cells(&plan.cells, [plan.width, plan.depth, plan.height], view, area, colour)
}

/// When comparing two drawings, turn both around the same corner of the
/// same box. A shorter wall should still look shorter after a quarter turn.
fn draw_cells(
    cells: &[CapturedCell],
    [width, depth, height]: [u8; 3],
    view: View,
    area: Rect,
    colour: impl Fn(BlockId) -> [f32; 3],
) -> Mesh {
    let mut cells = crate::plan::rotate_cells(cells, view.turns, width, depth);
    let mut w = f32::from(width);
    let mut d = f32::from(depth);
    if view.turns % 2 == 1 {
        std::mem::swap(&mut w, &mut d);
    }
    let mut mesh = Mesh::default();
    if let Some(y) = view.layer {
        let unit = (area.width() / w).min(area.height() / d);
        let origin = area.center() - 0.5 * unit * vec2(w, d);
        let square = |x: u8, z: u8| {
            Rect::from_min_size(
                origin + unit * vec2(f32::from(x), f32::from(z)),
                egui::Vec2::splat(unit),
            )
            .shrink((unit * 0.07).min(0.8))
        };
        if w * d <= MAX_CELLS as f32 {
            for x in 0..w as u8 {
                for z in 0..d as u8 {
                    mesh.add_colored_rect(square(x, z), brand::SURFACE_HOVER);
                }
            }
        }
        for cell in cells.iter().filter(|c| c.ry == y) {
            mesh.add_colored_rect(square(cell.rx, cell.rz), tint(colour(cell.block_id), 1.0));
        }
        return mesh;
    }
    // Orthographic projection from the positive corner. Each ray through
    // the image crosses faces in increasing x + y + z order.
    let h = f32::from(height);
    let unit = (area.width() / (w + d)).min(area.height() / (0.5 * (w + d) + h));
    let origin = area.center() + unit * vec2((d - w) * 0.5, h * 0.5 - (w + d) * 0.25);
    let right = unit * vec2(1.0, 0.5);
    let left = unit * vec2(-1.0, 0.5);
    let down = vec2(0.0, unit);
    cells.sort_unstable_by_key(|c| u16::from(c.rx) + u16::from(c.ry) + u16::from(c.rz));
    for CapturedCell {
        rx,
        ry,
        rz,
        block_id,
        ..
    } in cells
    {
        let top =
            origin + f32::from(rx) * right + f32::from(rz) * left - (1.0 + f32::from(ry)) * down;
        let base = colour(block_id);
        let front = top + right + left;
        quad(
            &mut mesh,
            [top + left, front, front + down, top + left + down],
            tint(base, 0.74),
        );
        quad(
            &mut mesh,
            [front, top + right, top + right + down, front + down],
            tint(base, 0.50),
        );
        quad(
            &mut mesh,
            [top, top + right, front, top + left],
            tint(base, 1.08),
        );
    }
    mesh
}

fn tint(base: [f32; 3], shade: f32) -> Color32 {
    let [r, g, b] = crate::minimap::cell_colour(base.map(|c| (c * 0.85 + 0.15).min(1.0)), shade);
    Color32::from_rgb(r, g, b)
}

fn quad(mesh: &mut Mesh, points: [Pos2; 4], colour: Color32) {
    let i = mesh.vertices.len() as u32;
    for p in points {
        mesh.colored_vertex(p, colour);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// Returns false for a Plan needing the text footprint instead.
pub(crate) fn show(
    ui: &mut egui::Ui,
    id: egui::Id,
    plan: &PlanData,
    colour: impl Fn(BlockId) -> [f32; 3],
) -> bool {
    if !drawable(plan) {
        return false;
    }
    let mut view = ui.data(|d| d.get_temp::<View>(id)).unwrap_or_default();
    view.layer = view.layer.filter(|&y| y < plan.height);
    let w = ui.available_width();
    let (panel, _) =
        ui.allocate_exact_size(vec2(w, (w * 0.5).clamp(106.0, 158.0)), egui::Sense::hover());
    ui.horizontal_wrapped(|ui| {
        if ui.button("Turn view").clicked() {
            view.turns = (view.turns + 1) % 4;
        }
        if ui
            .button(if view.layer.is_some() {
                "Whole"
            } else {
                "Layers"
            })
            .clicked()
        {
            view.layer = if view.layer.is_some() { None } else { Some(0) };
        }
        if let Some(y) = view.layer.as_mut() {
            if ui.add_enabled(*y > 0, egui::Button::new("Down")).clicked() {
                *y -= 1;
            }
            if ui
                .add_enabled(*y + 1 < plan.height, egui::Button::new("Up"))
                .clicked()
            {
                *y += 1;
            }
            let n = plan.cells.iter().filter(|c| c.ry == *y).count();
            ui.label(format!("Layer {} of {} · {n} blocks", *y + 1, plan.height));
        }
    });
    if ui.is_rect_visible(panel) && panel.width() > 20.0 {
        let painter = ui.painter_at(panel);
        painter.rect_filled(panel, 4.0, brand::DEEP_FRONTIER);
        painter.rect_stroke(panel, 4.0, (1.0, brand::BORDER), egui::StrokeKind::Inside);
        painter.add(egui::Shape::mesh(drawing(
            plan,
            view,
            panel.shrink(10.0),
            colour,
        )));
    }
    ui.data_mut(|d| d.insert_temp(id, view));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawing_is_bounded_for_each_quarter_turn_and_layer() {
        let mut plan = PlanData::small_hut();
        plan.width += 2;
        let bytes = crate::plan::content_hash(&plan);
        for turns in 0..4 {
            for layer in [None, Some(0), Some(1), Some(2)] {
                let view = View { turns, layer };
                for w in [82.0, 180.0, 420.0] {
                    let rect = Rect::from_min_size(egui::pos2(65.0, 128.0), vec2(w, 92.0));
                    let mesh = drawing(&plan, view, rect, |_| [0.7, 0.48, 0.3]);
                    assert!(!mesh.vertices.is_empty() && mesh.is_valid());
                    assert!(
                        mesh.vertices
                            .iter()
                            .all(|v| rect.expand(0.01).contains(v.pos))
                    );
                    assert!(mesh.vertices.len() <= 12 * MAX_CELLS);
                }
            }
        }
        assert_eq!(bytes, crate::plan::content_hash(&plan));
    }

    #[test]
    fn refuse_out_of_bounds_cells_before_rotation_and_fall_back_for_large_drawings() {
        let mut plan = PlanData::small_hut();
        assert!(drawable(&plan));
        let cell = plan.cells[0];
        plan.cells[0].rx = plan.width;
        assert!(!drawable(&plan));
        plan.cells = vec![cell; MAX_CELLS + 1];
        assert!(!drawable(&plan));
        plan.cells.clear();
        assert!(!drawable(&plan));
    }
}
