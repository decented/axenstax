//! What the mill under the crosshair can do, and what the open store can
//! accept. Neither is the Place's capacity reading, which belongs to the Hearth.

use crate::block::{self, BlockId};
use crate::chest::{ChestData, ChestTier};
use crate::item::Item;
use crate::places::mill::{self, stock};
use crate::places::state::Cell;
use crate::places::{grove, works};
use crate::screen::ViewportRect;
use crate::world::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grove {
    TooFew,
    Growing,
    Next { planks: BlockId, count: usize },
}

impl Grove {
    fn read(world: &World, cell: Cell) -> Self {
        let sight = grove::look(world, cell);
        if sight.grove == 0 {
            Self::TooFew
        } else if let Some(tree) = sight.trees.first() {
            Self::Next {
                planks: block::planks_block_for(tree.species),
                count: mill::PLANKS_PER_LOG * tree.cells.len(),
            }
        } else {
            Self::Growing
        }
    }
}

#[derive(Clone, Copy)]
struct Sample {
    cell: Cell,
    tick: u64,
    output: Option<u64>,
    grove: Grove,
}

/// A grove check walks 13 × 13 columns at every height. Do that at most
/// twice a game second per seat, only while looking at a powered Sawmill
/// with an outlet. A new output invalidates the tree it just cut.
#[derive(Default)]
pub(crate) struct MillView {
    sample: Option<Sample>,
}

impl MillView {
    fn grove(&mut self, world: &World, cell: Cell, now: u64, output: Option<u64>) -> Option<Grove> {
        if let Some(sample) = self.sample
            && now.checked_sub(sample.tick).is_some_and(|age| age < 10)
        {
            return (sample.cell == cell && sample.output == output).then_some(sample.grove);
        }
        let grove = Grove::read(world, cell);
        self.sample = Some(Sample {
            cell,
            tick: now,
            output,
            grove,
        });
        Some(grove)
    }

    pub(crate) fn read(&mut self, world: &World, cell: Cell, joined: bool, now: u64) -> Option<Reading> {
        let stone = match world.get_block(cell.0, cell.1, cell.2) {
            block::STONE_MILL => true,
            block::SAWMILL => false,
            _ => return None,
        };
        let name = if stone { "Stone Mill" } else { "Sawmill" };
        let detail = if joined {
            // The client has the blocks, but may lack provenance. It has
            // neither the power sweep nor the inventory of a closed chest.
            joined_detail(world, cell, stone)
        } else {
            self.local_detail(world, cell, now, stone)
        };
        Some(Reading { name, detail })
    }

    fn local_detail(&mut self, world: &World, cell: Cell, now: u64, stone: bool) -> &'static str {
        if stone && !works::stone_mill_stands_on_natural_stone(world, cell) {
            return NEEDS_STONE;
        }
        let kind = if stone {
            works::STONE_MILL_KIND
        } else {
            works::SAWMILL_KIND
        };
        let Some(dest) = mill::destination(world, kind, cell) else {
            return if stone { NEEDS_ABOVE } else { NEEDS_BELOW };
        };
        let Some(machine) = world.places.machines.get(&cell).filter(|m| m.kind == kind) else {
            return "Idle";
        };
        if !crate::power::is_block_powered(world, cell) {
            return "No power";
        }
        // No chest entity is normal before the first insertion or opening.
        // A mismatched one cannot establish a stocked rest.
        let chest = world.chest_at(dest);
        if chest.is_some_and(|c| !valid_store(world, dest, c)) {
            return "Check output chest";
        }
        let produced = machine.last_output_tick.is_some_and(|tick| tick <= now);
        if stone {
            if let Some(chest) = chest
                && crate::hopper::dest_slot(chest, &COBBLE).is_none()
            {
                if produced && stock::full_of(chest, COBBLE) {
                    return "Resting · store full";
                }
                return "No room above";
            }
            return "Powered · output above";
        }
        match self.grove(world, cell, now, machine.last_output_tick) {
            None => "Checking grove",
            Some(Grove::TooFew) => "Needs four trees of one kind",
            Some(Grove::Growing) => "Waiting for a grown tree",
            Some(Grove::Next { planks, count }) => {
                if let Some(chest) = chest
                    && stock::plank_room(chest, planks) < count
                {
                    if produced && stock::plank_store(chest) {
                        return "Resting · well stocked";
                    }
                    return "No room for a whole tree";
                }
                "Powered · output below"
            }
        }
    }
}

const NEEDS_STONE: &str = "Needs natural stone below";
const NEEDS_ABOVE: &str = "Needs a chest above";
const NEEDS_BELOW: &str = "Needs a chest below";
const COBBLE: Item = Item::Block(block::COBBLESTONE);

fn joined_detail(world: &World, (x, y, z): Cell, stone: bool) -> &'static str {
    let at = |y| world.get_block(x, y, z);
    if stone {
        if !works::is_stone_or_deepslate(at(y - 1)) {
            return NEEDS_STONE;
        }
        if ChestTier::from_block(at(y + 1)).is_none() {
            return NEEDS_ABOVE;
        }
        "Check the chest above"
    } else {
        let outlet = if at(y - 1) == block::HOPPER { y - 2 } else { y - 1 };
        if ChestTier::from_block(at(outlet)).is_none() {
            return NEEDS_BELOW;
        }
        "Check the chest below"
    }
}

fn valid_store(world: &World, cell: Cell, chest: &ChestData) -> bool {
    chest.tier.block_id() == world.get_block(cell.0, cell.1, cell.2) && chest.slots.len() == chest.tier.slots()
}

/// Use only the slots already visible in this seat's open window. A joined
/// mirror can tell whether one cobble fits, but cannot know the next tree.
pub(crate) fn store_note(world: &World, cell: Cell, chest: &ChestData) -> Option<&'static str> {
    if !valid_store(world, cell, chest) {
        return None;
    }
    let (x, y, z) = cell;
    let above = world.get_block(x, y + 1, z);
    let saw = above == block::SAWMILL || (above == block::HOPPER && world.get_block(x, y + 2, z) == block::SAWMILL);
    let stone = world.get_block(x, y - 1, z) == block::STONE_MILL;
    match (stone, saw) {
        (false, false) => None,
        (true, true) => Some("Shared by Stone Mill and Sawmill"),
        (true, false) => Some(if stock::full_of(chest, COBBLE) {
            "Stone Mill · store full"
        } else if crate::hopper::dest_slot(chest, &COBBLE).is_none() {
            "Stone Mill · no room for cobblestone"
        } else {
            "Stone Mill · room for cobblestone"
        }),
        (false, true) => Some(
            if chest
                .slots
                .iter()
                .all(|slot| slot.as_ref().is_some_and(|s| s.count == s.item.max_stack()))
            {
                if stock::plank_store(chest) {
                    "Sawmill · store full"
                } else {
                    "Sawmill · no room for planks"
                }
            } else {
                "Sawmill · one whole tree at a time"
            },
        ),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    name: &'static str,
    detail: &'static str,
}

impl Reading {
    pub(crate) fn draw(&self, ctx: &egui::Context, viewport: &ViewportRect, seat: usize) {
        let safe = crate::craft_ui::viewport_points(ctx, viewport);
        let centre_y = (viewport.y as f32 + viewport.height as f32 * 0.5) / ctx.pixels_per_point().max(0.5);
        self.paint(ctx, safe, centre_y, seat, crate::touch_input::is_touch_device());
    }

    /// Paint directly. This label has no hit target and follows the same
    /// in-reach crosshair on touch, pad and mouse, even at low detail.
    fn paint(&self, ctx: &egui::Context, safe: egui::Rect, centre_y: f32, seat: usize, touch: bool) -> egui::Rect {
        let painter = ctx
            .layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new(("mill", seat))))
            .with_clip_rect(safe);
        let width = if touch {
            crate::touch_input::objective_rect(safe.width(), safe.height()).width()
        } else {
            safe.width()
        };
        let colour = egui::Color32::WHITE;
        let text = format!("{}\n{}", self.name, self.detail);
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
}

#[cfg(test)]
mod tests;
