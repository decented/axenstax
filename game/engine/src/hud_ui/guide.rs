//! Share the guide's verification and shopping list across the desktop panel
//! and the Steps card. With Steps closed the phone only reads the
//! cursor already driving the ghosts, without scanning the plan every frame.

use crate::block::{BlockId, BlockRegistry};
use crate::build_guide::{self, BuildGuide};
use crate::build_steps::{self, StepMode};
use crate::inventory::Inventory;
use crate::plan_ui::display_block_name;
use crate::screen::ViewportRect;
use crate::world::World;

pub(super) struct Report {
    pub correct: u32,
    pub missing: u32,
    pub wrong: u32,
    pub total: u32,
    pub layer: Option<(usize, usize)>,
    pub step_needs: Vec<(BlockId, u32)>,
    pub short: Vec<(BlockId, u32)>,
    pub remaining: Vec<(BlockId, u32)>,
}

pub(super) fn report(guide: &BuildGuide, world: &World, inventory: Option<&Inventory>) -> Report {
    let cells = guide.cells.as_slice();
    let statuses = guide.verify(|x, y, z| (world.get_block(x, y, z), world.meta_at(x, y, z)));
    let (correct, missing, wrong) = build_guide::summarize(&statuses);
    let remaining = build_guide::remaining_materials(cells, guide.origin, |x, y, z| world.get_block(x, y, z));
    let step_needs = guide
        .steps
        .get(guide.current_step)
        .filter(|_| guide.mode.is_stepped())
        .map(|step| build_steps::step_materials(step, cells, &statuses))
        .unwrap_or_default();
    let layer = if guide.mode.is_stepped() {
        None
    } else {
        build_guide::layer_progress(&statuses)
    };
    // A free destination still needs one pattern block in hand. The guide
    // already accounts for this and for the paid cells at their exact sites.
    let short = match inventory {
        Some(inv) => build_guide::gather_list(guide, world, |b| crate::plan::inventory_block_count(inv, b)),
        None => Vec::new(),
    };
    Report {
        correct,
        missing,
        wrong,
        total: cells.len() as u32,
        layer,
        step_needs,
        short,
        remaining,
    }
}

fn badge(guide: &BuildGuide, registry: &BlockRegistry) -> String {
    let index = guide.current_step;
    let total = guide.steps.len();
    if let Some(step) = guide.steps.get(index) {
        let number = index + 1;
        if guide.mode == StepMode::BlockByBlock
            && let Some(cell) = step.first().and_then(|&i| guide.cells.get(i))
        {
            let block = display_block_name(registry, cell.block_id);
            return format!("Block {number}/{total} · {block}");
        }
        if guide.mode == StepMode::Layers {
            return format!("Layer {number}/{total} · Steps for materials");
        }
    }
    // Whole-plan guides have no cursor. An exhausted cursor alone also
    // cannot prove completion if an earlier block has since been removed.
    "Build guide · Steps for materials".to_owned()
}

pub(crate) fn draw_badge(ctx: &egui::Context, viewport: &ViewportRect, guide: &BuildGuide, registry: &BlockRegistry) {
    super::touch_trial::draw(ctx, viewport, badge(guide, registry));
}

/// The Steps card can scroll or page, so keep every material and put
/// the immediate task before the shopping list and the whole plan.
pub(crate) fn steps_text(
    guide: &BuildGuide,
    world: &World,
    registry: &BlockRegistry,
    inventory: Option<&Inventory>,
) -> String {
    let Report {
        correct,
        missing,
        wrong,
        total,
        layer,
        step_needs,
        short,
        remaining,
    } = report(guide, world, inventory);
    let name = crate::display_text::plan_name(&guide.name);
    let mut text = format!(
        "{name} · {}\nBuilt {correct}/{total} · Missing {missing} · Wrong {wrong}",
        guide.mode.label()
    );
    if let Some((n, count)) = layer {
        text.push_str(&format!("\nLayer {n}/{count}"));
    } else if guide.mode.is_stepped() && guide.current_step < guide.steps.len() {
        text.push_str(&format!("\nStep {}/{}", guide.current_step + 1, guide.steps.len()));
    }
    for (label, list) in [
        ("This step", step_needs),
        ("Go and gather", short),
        ("Still needed", remaining),
    ] {
        if !list.is_empty() {
            text.push_str(&format!("\n{label}"));
            for (block, n) in list {
                text.push_str(&format!("\n{n} × {}", display_block_name(registry, block)));
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{DIRT, GLASS, OAK_PLANKS};
    use crate::egui_integration::{configure_style_for, touch_events};

    fn hut(mode: StepMode) -> BuildGuide {
        let plan = crate::plan::PlanData::small_hut();
        BuildGuide::for_stamp(plan.name, [2, 60, 3], plan.cells, mode, plan.version)
    }

    #[test]
    fn follow_the_plan_badge_names_the_glowing_block_or_layer() {
        let registry = BlockRegistry::new();
        let mut guide = hut(StepMode::BlockByBlock);
        let planks = display_block_name(&registry, OAK_PLANKS);
        assert_eq!(badge(&guide, &registry), format!("Block 1/23 · {planks}"));
        guide.current_step = guide
            .steps
            .iter()
            .position(|step| guide.cells[step[0]].block_id == GLASS)
            .unwrap();
        assert!(badge(&guide, &registry).ends_with(&display_block_name(&registry, GLASS)));
        guide.set_mode(StepMode::Layers);
        assert_eq!(badge(&guide, &registry), "Layer 1/3 · Steps for materials");
        guide.current_step = guide.steps.len();
        assert_eq!(badge(&guide, &registry), "Build guide · Steps for materials");
        guide.set_mode(StepMode::Whole);
        assert_eq!(badge(&guide, &registry), "Build guide · Steps for materials");
    }

    #[test]
    fn follow_the_plan_steps_distinguish_the_layer_bag_and_whole_hut() {
        let registry = BlockRegistry::new();
        let mut world = World::new();
        let mut bag = Inventory::new();
        assert!(bag.add_block(OAK_PLANKS));
        let guide = hut(StepMode::Layers);
        world.set_block(2, 61, 3, OAK_PLANKS);
        world.set_block(2, 61, 4, DIRT);
        let text = steps_text(&guide, &world, &registry, Some(&bag));
        let planks = display_block_name(&registry, OAK_PLANKS);
        let glass = display_block_name(&registry, GLASS);
        assert!(text.contains("Built 1/23 · Missing 21 · Wrong 1"), "{text}");
        assert!(
            text.contains(&format!(
                "Step 1/3\nThis step\n6 × {planks}\nGo and gather\n5 × {planks}"
            )),
            "{text}"
        );
        assert!(
            text.contains(&format!("Still needed\n20 × {planks}\n2 × {glass}")),
            "{text}"
        );
        let creative = steps_text(&guide, &world, &registry, None);
        assert!(!creative.contains("gather") && !creative.contains("/buildguide"));
        assert!(creative.contains(&format!("Still needed\n20 × {planks}\n2 × {glass}")));
    }

    #[test]
    fn follow_the_plan_steps_scroll_to_the_last_material_between_the_controls() {
        let registry = BlockRegistry::new();
        let guide = hut(StepMode::Layers);
        let details = steps_text(&guide, &World::new(), &registry, Some(&Inventory::new()));
        let sizes = [(765.0, 344.0, 3.0), (768.0, 576.0, 2.0), (320.0, 650.0, 3.0), (580.0, 320.0, 2.0), (568.0, 360.0, 2.0), (480.0, 320.0, 2.0)];
        for ((w, h, scale), large) in sizes.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
            let panel = crate::touch_input::objective_rect(w, h);
            for (kind, r) in crate::touch_input::layout_buttons(w, h, 1.0) {
                let button = egui::Rect::from_min_max(egui::pos2(r.x0, r.y0), egui::pos2(r.x1, r.y1));
                assert!(!button.intersects(panel), "{kind:?} {button:?} on {bounds:?}");
            }
            let ctx = egui::Context::default();
            configure_style_for(&ctx, true);
            ctx.set_pixels_per_point(scale);
            let frame = |events| {
                let raw = egui::RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                };
                let out = ctx.run_ui(raw, |ui| {
                    super::super::draw_touch_steps(ui.ctx(), panel, "Follow the Plan", &details, "Steps done: 0 / 1", None, large);
                });
                out.shapes.iter().find_map(|s| {
                    let egui::Shape::Text(t) = &s.shape else { return None };
                    if !t.galley.text().contains("Still needed") {
                        return None;
                    }
                    assert_eq!(t.galley.job.sections[0].format.font_id.size, if large { 21.0 } else { 15.0 });
                    let text = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(text.width() <= s.clip_rect.width() + 1.0);
                    assert!(panel.expand(1.0).contains_rect(s.clip_rect), "{:?}", s.clip_rect);
                    Some(text.bottom() <= s.clip_rect.bottom() + 1.0 && !t.galley.elided)
                })
            };
            for events in touch_events::tap(egui::pos2(1.0, 1.0)) {
                let _ = frame(events);
            }
            for _ in 0..5 {
                let _ = frame(vec![]);
            }
            // On the wide card the thumb lands beyond the longest line.
            // The whole card must scroll, even through the blank column.
            let start = panel.center() + egui::vec2(panel.width() * 0.26, 0.0);
            let dy = egui::vec2(0.0, panel.height() * 0.32);
            for _ in 0..24 {
                if frame(vec![]) == Some(true) {
                    break;
                }
                for events in touch_events::drag(start + dy, start - dy, 9) {
                    let _ = frame(events);
                }
            }
            assert_eq!(frame(vec![]), Some(true), "unreachable last material on {bounds:?}");
        }
    }
}
