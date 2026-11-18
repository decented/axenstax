//! The Works machine's cycle (Tier 3 spec §5, §5.2, §5.3): `sim_machines::step` calls [`tick`] on
//! every path that runs the machine phase (standalone, a lending host, a dedicated server), in
//! every world whatever its pace, over the loaded chunks only, and never from the Places step.
//!
//! Each step sweeps the records of cells that no longer hold their Works block, then walks the
//! records in cell order (a `BTreeMap`; no hash order decides anything). A record's `timer` counts
//! game ticks: while the block is powered (`power::is_block_powered`, the read the Electric Lamp
//! uses to decide that it is lit) each step adds the phase's stride, `sim_clock::MACHINE_BEAT`; at
//! its period (Sawmill 600, Stone Mill 100) the timer resets to 0, whether or not the output
//! committed; unpowered, the timer holds. A beat stages its whole output into a clone of the
//! destination chest, filled item by item with the hopper's own insert (`hopper::dest_slot` and
//! `hopper::put_one`), and commits only if every item fits: then the world change of the cycle and
//! the chest are written together and `last_output_tick` is stamped. Nothing else stamps it. No deed
//! hook runs on a machine insert.

use super::grove::{self, Tree};
use super::state::Cell;
use super::works::{self, period_of, SAWMILL_KIND, STONE_MILL_KIND};
use crate::block;
use crate::chest::ChestData;
use crate::item::Item;
use crate::protocol::BlockChange;
use crate::sim_clock::MACHINE_BEAT;
use crate::world::World;

/// Planks a log is worth (T §5.2).
pub const PLANKS_PER_LOG: usize = 4;

/// A destination chest with the whole output already in it, not yet written to the world.
struct Staged {
    dest: Cell,
    chest: ChestData,
}

/// The chest a mill at `mill` fills (T §5): the chest directly below it, or, when the cell directly
/// below holds a hopper, the chest directly below that hopper. Nothing else is a destination (a
/// hopper holds no items, and dispensers and droppers are not destinations). A Commons Shelf is a
/// chest tier and counts, as it does for a hopper (`World::chest_at` is tier-agnostic).
pub fn destination(world: &World, mill: Cell) -> Option<Cell> {
    let below = (mill.0, mill.1 - 1, mill.2);
    if world.chest_at(below).is_some() {
        return Some(below);
    }
    if world.get_block(below.0, below.1, below.2) == block::HOPPER {
        let under = (below.0, below.1 - 1, below.2);
        if world.chest_at(under).is_some() {
            return Some(under);
        }
    }
    None
}

/// Stage `count` of `item` into a clone of the destination chest, one unit at a time with the hopper's
/// own insert. `None` when there is no destination or any unit does not fit.
fn stage(world: &World, mill: Cell, item: &Item, count: usize) -> Option<Staged> {
    let dest = destination(world, mill)?;
    let mut chest = world.chest_at(dest)?.clone();
    for _ in 0..count {
        let slot = crate::hopper::dest_slot(&chest, item)?;
        crate::hopper::put_one(&mut chest, slot, item.clone());
    }
    Some(Staged { dest, chest })
}

/// Write a staged output into the world.
fn commit(world: &mut World, staged: Staged) {
    if let Some(chest) = world.chest_at_mut(staged.dest) {
        *chest = staged.chest;
    }
}

/// One machine step's work for the Works blocks.
pub fn tick(world: &mut World, tick_counter: u64, changes: &mut Vec<BlockChange>) {
    works::sweep(world);
    let cells: Vec<Cell> = world.places.machines.keys().copied().collect();
    for cell in cells {
        let Some(machine) = world.places.machines.get(&cell) else { continue };
        let (kind, timer) = (machine.kind, machine.timer);
        let Some(period) = period_of(kind) else { continue };
        if !world.is_column_present_at(cell.0, cell.2) || !crate::power::is_block_powered(world, cell) {
            continue;
        }
        let timer = timer.saturating_add(MACHINE_BEAT as u32);
        if let Some(m) = world.places.machines.get_mut(&cell) {
            m.timer = if timer >= period { 0 } else { timer };
        }
        if timer < period {
            continue;
        }
        match kind {
            SAWMILL_KIND => sawmill_beat(world, cell, tick_counter, changes),
            STONE_MILL_KIND => stone_mill_beat(world, cell, tick_counter),
            _ => {}
        }
    }
}

/// A Stone Mill's beat (T §5.3): one cobblestone, without consuming the block under it, when the
/// destination can take it.
fn stone_mill_beat(world: &mut World, cell: Cell, tick_counter: u64) {
    let Some(staged) = stage(world, cell, &Item::Block(block::COBBLESTONE), 1) else { return };
    commit(world, staged);
    stamp(world, cell, tick_counter);
}

/// A Sawmill's beat (T §5.2): record the grove, then fell the nearest grown tree if its whole output
/// fits. Nothing is felled or written unless the output commits.
fn sawmill_beat(world: &mut World, cell: Cell, tick_counter: u64, changes: &mut Vec<BlockChange>) {
    let sight = grove::look(world, cell);
    if let Some(m) = world.places.machines.get_mut(&cell) {
        m.grove = sight.grove;
    }
    let Some(tree) = sight.trees.into_iter().next() else { return };
    let planks = Item::Block(block::planks_block_for(tree.species));
    let Some(staged) = stage(world, cell, &planks, PLANKS_PER_LOG * tree.cells.len()) else { return };
    commit(world, staged);
    fell(world, &tree, changes);
    stamp(world, cell, tick_counter);
}

/// Clear a tree's logs to air, set a sapling of its species at the root, and send the cells out
/// through the machine phase's change list. Its leaves are left to the built leaf decay: each felled log
/// is noted (`World::note_log_fall`) for the pass that owns decay to hear of, as a hand-felled log is.
fn fell(world: &mut World, tree: &Tree, changes: &mut Vec<BlockChange>) {
    for &(x, y, z) in &tree.cells {
        world.set_block(x, y, z, block::AIR);
        world.note_log_fall((x, y, z));
    }
    let (rx, ry, rz) = tree.root;
    world.set_block(rx, ry, rz, block::sapling_block_for(tree.species));
    changes.extend(crate::block_machines::cell_changes(world, &tree.cells));
}

/// The record's one stamp: output committed at `tick_counter`.
fn stamp(world: &mut World, cell: Cell, tick_counter: u64) {
    if let Some(m) = world.places.machines.get_mut(&cell) {
        m.last_output_tick = Some(tick_counter);
    }
}
