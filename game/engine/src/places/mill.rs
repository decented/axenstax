//! The Works machine's cycle (Tier 3 spec §5, §5.2, §5.3): `sim_machines::step` calls [`tick`] on
//! every path that runs the machine phase (standalone, a lending host, a dedicated server), in
//! every world whatever its pace, over the loaded chunks only, and never from the Places step.
//!
//! Each step sweeps the records of cells that no longer hold their Works block, then walks the
//! records in cell order (a `BTreeMap`; no hash order decides anything). A record's `timer` counts
//! game ticks: while the block is powered (`power::is_block_powered`, the read the Electric Lamp
//! uses to decide that it is lit) each step adds the phase's stride, `sim_clock::MACHINE_BEAT`; at
//! its period (Sawmill 600, Stone Mill 100) the timer resets to 0, whether or not the output
//! committed; unpowered, the timer holds. A beat stages its whole output into a copy of the
//! destination chest (the live chest block's `ChestData`, or a fresh chest of its tier for one nobody
//! has opened; a Sawmill's is below it, a Stone Mill's above it), filled item by item with the hopper's own insert (`hopper::dest_slot` and
//! `hopper::put_one`), and commits only if every item fits: then the world change of the cycle and
//! the chest are written together and `last_output_tick` is stamped. Nothing else stamps it. No deed
//! hook runs on a machine insert.
//!
//! A Bloomery (Tier 3 S5, T §5.4) runs on burn ticks, not on the stride: see [`bloomery_step`]. It
//! is the one kind whose step can change nothing at all (no fuel, no burn, no timer) while it is
//! powered, and the one kind that keeps a remainder past its period.

use super::grove::{self, Tree};
use super::state::Cell;
use super::works::{self, period_of, BLOOMERY_KIND, BLOOMERY_PERIOD, SAWMILL_KIND, STONE_MILL_KIND};
use crate::block;
use crate::chest::{ChestData, ChestTier};
use crate::item::{Item, MaterialId};
use crate::power::PowerDeviceKind;
use crate::protocol::BlockChange;
use crate::sim_clock::MACHINE_BEAT;
use crate::world::World;

/// How far a Stone Mill feeds a Bloomery (T §5.4, decision 5): every axis distance at most this, and
/// the squared distance at most its square.
pub const FEED_REACH: u32 = 16;

#[cfg(test)]
thread_local! {
    /// Test only: how many times [`stage`] has run on this thread. Nothing reads it but tests (S5's
    /// Bloomery tests count the copies of an iron chest a step makes); no behaviour depends on it.
    pub(crate) static STAGE_CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Planks a log is worth (T §5.2).
pub const PLANKS_PER_LOG: usize = 4;

/// A destination chest with the whole output already in it, not yet written to the world.
struct Staged {
    dest: Cell,
    chest: ChestData,
}

/// Is the block at `cell` a chest of any tier (a Commons Shelf is the `Shelf` tier), and is its
/// cell free of any other block entity? The block decides, never the entity: a `ChestData` left at a
/// cell whose block is no longer a chest is not a destination, and a chest nobody has opened yet (it
/// has no `ChestData` until it is first opened) is one.
fn chest_tier_at(world: &World, cell: Cell) -> Option<ChestTier> {
    let tier = ChestTier::from_block(world.get_block(cell.0, cell.1, cell.2))?;
    (world.chest_at(cell).is_some() || !world.block_entities.contains_key(&cell)).then_some(tier)
}

/// The chest a mill of `kind` at `mill` fills (T §5, §5.3). A Sawmill: the chest directly below it,
/// or, when the cell directly below holds a hopper, the chest directly below that hopper. A Stone
/// Mill stands on natural stone, so it fills the chest directly ABOVE it, with no hopper variant
/// [D] (S3, review of C2, 2026-11-18). Nothing else is a destination (a hopper holds no items, and
/// dispensers and droppers are not destinations). Any chest tier counts, a Commons Shelf included.
pub fn destination(world: &World, kind: u8, mill: Cell) -> Option<Cell> {
    if kind == STONE_MILL_KIND {
        let above = (mill.0, mill.1 + 1, mill.2);
        return chest_tier_at(world, above).map(|_| above);
    }
    let below = (mill.0, mill.1 - 1, mill.2);
    if chest_tier_at(world, below).is_some() {
        return Some(below);
    }
    if world.get_block(below.0, below.1, below.2) == block::HOPPER {
        let under = (below.0, below.1 - 1, below.2);
        if chest_tier_at(world, under).is_some() {
            return Some(under);
        }
    }
    None
}

/// Stage `count` of `item` into a copy of the destination chest (its `ChestData`, or a fresh, empty
/// chest of its tier's size when it has never been opened), one unit at a time with the hopper's own
/// insert. `None` when there is no destination or any unit does not fit.
fn stage(world: &World, kind: u8, mill: Cell, item: &Item, count: usize) -> Option<Staged> {
    #[cfg(test)]
    STAGE_CALLS.with(|calls| calls.set(calls.get() + 1));
    let dest = destination(world, kind, mill)?;
    let mut chest = match world.chest_at(dest) {
        Some(chest) => chest.clone(),
        None => ChestData::for_tier(chest_tier_at(world, dest)?),
    };
    for _ in 0..count {
        let slot = crate::hopper::dest_slot(&chest, item)?;
        crate::hopper::put_one(&mut chest, slot, item.clone());
    }
    Some(Staged { dest, chest })
}

/// Write a staged output into the world (installing the chest's `ChestData` if it had none).
fn commit(world: &mut World, staged: Staged) {
    world.insert_chest(staged.dest, staged.chest);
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
        if kind == BLOOMERY_KIND {
            bloomery_step(world, cell, timer, tick_counter);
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

/// The one item a Bloomery puts out.
fn iron_ingot() -> Item {
    Item::Material(MaterialId::IronIngot)
}

/// A powered Bloomery's step (T §5.4, decisions 3 to 6), after its column was found present and its
/// block powered. It must also be fed (a standing Stone Mill in reach, [`is_fed`]) and its destination
/// must have room for one iron ingot ([`has_room`]); otherwise nothing changes at all: no fuel is
/// taken, the burn time of a unit already burning does not fall, and the timer holds (decision 4, the
/// exception to T §5's cycle rule). Every check reads the world without marking anything edited.
///
/// Then up to [`MACHINE_BEAT`] burn ticks: when the burn time is 0, one unit of the first fuel in the
/// chest directly above is drawn and the burn time set to its value ([`draw_fuel`]), or the step stops
/// if there is none; each burn tick takes one from the burn time and adds one to the timer. The burn
/// time is `fuel_ticks_remaining` in the Bloomery device's `fuel` (its item slots stay empty, and
/// `furnace::tick_burner` is not used). A chest that gave a unit is written back once, at the end of
/// the step (`insert_chest`). On the step the timer reaches [`BLOOMERY_PERIOD`], and only then, one
/// ingot is staged and committed, the record stamped, and the remainder (`timer - 400`) kept.
fn bloomery_step(world: &mut World, cell: Cell, timer: u32, tick_counter: u64) {
    if !is_fed(world, cell) || !has_room(world, cell) {
        return;
    }
    let mut burn = burn_time(world, cell);
    let mut drawn: Option<ChestData> = None;
    let mut burnt = 0u32;
    for _ in 0..MACHINE_BEAT {
        if burn == 0 {
            match draw_fuel(world, cell, &mut drawn) {
                Some(ticks) => burn = ticks,
                None => break,
            }
        }
        burn -= 1;
        burnt += 1;
    }
    if burnt == 0 {
        return;
    }
    if let Some(chest) = drawn {
        world.insert_chest(fuel_chest_cell(cell), chest);
    }
    // A burn tick ran, so a `Bloomery` device stands here: its burn time was read from it, or a
    // unit was drawn, which needs it.
    if let Some(device) = world.power_device_at_mut(cell).filter(|d| d.kind == PowerDeviceKind::Bloomery) {
        device.fuel.get_or_insert_with(Default::default).fuel_ticks_remaining = burn;
    }
    let mut timer = timer.saturating_add(burnt);
    if timer >= BLOOMERY_PERIOD {
        let staged = stage(world, BLOOMERY_KIND, cell, &iron_ingot(), 1);
        debug_assert!(staged.is_some(), "room for one ingot was found at the start of this step");
        if let Some(staged) = staged {
            commit(world, staged);
            stamp(world, cell, tick_counter);
            timer -= BLOOMERY_PERIOD;
        }
    }
    if let Some(m) = world.places.machines.get_mut(&cell) {
        m.timer = timer;
    }
}

/// Decision 5: a Stone Mill record within [`FEED_REACH`] on every axis and within the sphere of that
/// radius (squared distance at most 256), whose block still stands (`works::holds_its_kind`; it need
/// not be powered or working) in a column that is present (`get_block` reads through to an evicted
/// column, so the block alone would feed from one). Records are walked in cell order.
fn is_fed(world: &World, cell: Cell) -> bool {
    let reach = FEED_REACH as i32;
    let low = (cell.0.saturating_sub(reach), i32::MIN, i32::MIN);
    let high = (cell.0.saturating_add(reach), i32::MAX, i32::MAX);
    world.places.machines.range(low..=high).any(|(&mill, m)| {
        m.kind == STONE_MILL_KIND
            && within_feed_reach(cell, mill)
            && works::holds_its_kind(world, mill, m)
            && world.is_column_present_at(mill.0, mill.2)
    })
}

/// Every axis distance at most [`FEED_REACH`], and the squared distance at most its square.
fn within_feed_reach(a: Cell, b: Cell) -> bool {
    let d = [a.0.abs_diff(b.0), a.1.abs_diff(b.1), a.2.abs_diff(b.2)];
    d.iter().all(|&axis| axis <= FEED_REACH) && d.iter().map(|axis| axis * axis).sum::<u32>() <= FEED_REACH * FEED_REACH
}

/// Room for one iron ingot at the Bloomery's destination: the cell [`destination`] names (S4's rule,
/// which refuses a chest block whose cell holds some other entity), read from the live chest without
/// copying it; a chest with no `ChestData` yet has room.
fn has_room(world: &World, cell: Cell) -> bool {
    let Some(dest) = destination(world, BLOOMERY_KIND, cell) else { return false };
    world.chest_at(dest).is_none_or(|chest| crate::hopper::dest_slot(chest, &iron_ingot()).is_some())
}

/// The Bloomery's fuel chest: the cell directly above it.
fn fuel_chest_cell(cell: Cell) -> Cell {
    (cell.0, cell.1 + 1, cell.2)
}

/// The burn time left of the unit burning: the `Bloomery` device's `fuel_ticks_remaining`, 0 when the
/// cell holds no such device or the device has no fuel state yet.
fn burn_time(world: &World, cell: Cell) -> u32 {
    world
        .power_device_at(cell)
        .filter(|d| d.kind == PowerDeviceKind::Bloomery)
        .and_then(|d| d.fuel.as_ref())
        .map_or(0, |f| f.fuel_ticks_remaining)
}

/// The burn ticks one unit of `item` gives: the furnace's fuel table, nothing of its own.
fn fuel_ticks(item: &Item) -> Option<u32> {
    let ticks = match item {
        Item::Material(m) => crate::furnace::fuel_value(Some(*m), None),
        Item::Block(b) => crate::furnace::fuel_value(None, Some(*b)),
        _ => None,
    };
    ticks.filter(|&t| t > 0)
}

/// Decision 6: take one unit of fuel for the Bloomery at `cell`, and give its burn ticks. Only when the
/// cell holds a `Bloomery` power device (to keep the burn time in) and the cell directly above holds a
/// live chest BLOCK of any tier but the Commons Shelf with its `ChestData` (the block decides, never the
/// stored tier: a cut save can leave stocked `ChestData` under another block). The first slot in index
/// order holding at least one unit of a fuel gives it; other items stay. The live chest is read without
/// copying; it is copied into `drawn` only when a unit is taken, and later draws in the same step take
/// from that copy, which the caller writes back once.
fn draw_fuel(world: &World, cell: Cell, drawn: &mut Option<ChestData>) -> Option<u32> {
    if !world.power_device_at(cell).is_some_and(|d| d.kind == PowerDeviceKind::Bloomery) {
        return None;
    }
    let above = fuel_chest_cell(cell);
    let tier = ChestTier::from_block(world.get_block(above.0, above.1, above.2))?;
    if tier == ChestTier::Shelf {
        return None;
    }
    let live = world.chest_at(above)?;
    let (slot, ticks) = drawn.as_ref().unwrap_or(live).slots.iter().enumerate().find_map(|(i, s)| {
        let stack = s.as_ref().filter(|st| st.count > 0)?;
        fuel_ticks(&stack.item).map(|t| (i, t))
    })?;
    crate::hopper::take_one(drawn.get_or_insert_with(|| live.clone()), slot);
    Some(ticks)
}

/// A Stone Mill's beat (T §5.3): one cobblestone, without consuming the block under it, when the
/// destination can take it.
fn stone_mill_beat(world: &mut World, cell: Cell, tick_counter: u64) {
    // [D] (S3, review of C2, 2026-11-18) — asked on every cycle, before anything is staged: a Stone Mill
    // whose natural stone has gone (mined away, or replaced by a placed block) makes nothing, and the beat
    // passes as it does for a mill with no destination (the timer was reset by the caller).
    if !works::stone_mill_stands_on_natural_stone(world, cell) {
        return;
    }
    let Some(staged) = stage(world, STONE_MILL_KIND, cell, &Item::Block(block::COBBLESTONE), 1) else { return };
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
    // A mill with no grove idles (T §5.2, J11, J12): the grove is recorded first, then nothing is staged.
    if sight.grove == 0 {
        return;
    }
    let Some(tree) = sight.trees.into_iter().next() else { return };
    let planks = Item::Block(block::planks_block_for(tree.species));
    let Some(staged) = stage(world, SAWMILL_KIND, cell, &planks, PLANKS_PER_LOG * tree.cells.len()) else { return };
    commit(world, staged);
    fell(world, cell, &tree, changes);
    stamp(world, cell, tick_counter);
}

/// Clear a tree's logs to air, set a sapling of its species at the root, and send the cells out
/// through the machine phase's change list. Its leaves are left to the built leaf decay: each felled log
/// is noted with the mill that felled it (`World::note_log_fall`) for the pass that owns decay to hear of,
/// and the leaves that note brings down are held to the mill's felling rules (`grove::may_decay_leaf`).
fn fell(world: &mut World, mill: Cell, tree: &Tree, changes: &mut Vec<BlockChange>) {
    for &(x, y, z) in &tree.cells {
        world.set_block(x, y, z, block::AIR);
        world.note_log_fall((x, y, z), mill);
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
