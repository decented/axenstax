//! Capacity while a machine rests because its stores are full. Read only.
//! No output stamp, timer, fuel, inventory or deed changes here.

use super::{FeedMemo, PLANKS_PER_LOG, burn_time, destination, fuel_chest, fuel_ticks, iron_ingot, is_fed};
use crate::block;
use crate::chest::{ChestData, ChestTier};
use crate::item::Item;
use crate::places::grove;
use crate::places::state::{Cell, Machine, PlaceKey};
use crate::places::works::{self, BLOOMERY_KIND, BLOOMERY_PERIOD, SAWMILL_KIND, STONE_MILL_KIND};
use crate::power::{PowerDeviceKind, is_block_powered};
use crate::world::World;

/// A single recount builds the feed index only if a stocked Bloomery needs it.
#[derive(Default)]
pub(crate) struct StockCheck {
    feed: Option<FeedMemo>,
}

impl StockCheck {
    /// Called for a standing machine *after* the ordinary output window has expired.
    /// Some carries the current grove mask for a Sawmill, zero for another ready machine.
    pub(crate) fn grove_if_stocked(
        &mut self,
        world: &World,
        place: PlaceKey,
        cell: Cell,
        m: &Machine,
        now: u64,
    ) -> Option<u8> {
        // A player cannot start a new machine by filling its chest. Nor can a
        // future stamp in a damaged save establish a history of production.
        if !matches!(m.kind, STONE_MILL_KIND | BLOOMERY_KIND | SAWMILL_KIND)
            || m.last_output_tick.is_none_or(|t| t > now)
            || !world.is_column_present_at(cell.0, cell.2)
            || !is_block_powered(world, cell)
        {
            return None;
        }
        let dest = destination(world, m.kind, cell)?;
        let chest = world.chest_at(dest)?;
        let tier = ChestTier::from_block(world.get_block(dest.0, dest.1, dest.2))?;
        if chest.tier != tier || chest.slots.len() != tier.slots() {
            return None;
        }
        match m.kind {
            STONE_MILL_KIND => (full_of(chest, Item::Block(block::COBBLESTONE))
                && works::stone_mill_stands_on_natural_stone(world, cell))
            .then_some(0),
            BLOOMERY_KIND => {
                if !full_of(chest, iron_ingot()) || !fuel_for_ingot(world, cell, m.timer) {
                    return None;
                }
                let memo = self.feed.get_or_insert_with(|| {
                    let mut memo = FeedMemo::default();
                    memo.follow(world);
                    memo
                });
                is_fed(world, memo, cell).then_some(0)
            }
            SAWMILL_KIND => stocked_grove(world, place, cell, chest),
            _ => None,
        }
    }
}

pub(crate) fn full_of(chest: &ChestData, product: Item) -> bool {
    let max = product.max_stack();
    chest
        .slots
        .iter()
        .all(|slot| slot.as_ref().is_some_and(|s| s.item == product && s.count == max))
}

/// The fuel it could actually burn before the next ingot, including a part-burnt unit.
/// Apply the same device and fuel chest rules as the machine step without taking anything.
fn fuel_for_ingot(world: &World, cell: Cell, timer: u32) -> bool {
    let kind = PowerDeviceKind::Bloomery;
    if world.power_device_at(cell).is_none_or(|d| d.kind != kind) {
        return false;
    }
    let mut due = BLOOMERY_PERIOD
        .saturating_sub(timer)
        .max(1)
        .saturating_sub(burn_time(world, cell, kind));
    if due == 0 {
        return true;
    }
    let Some(fuel) = fuel_chest(world, cell) else {
        return false;
    };
    for s in fuel.slots.iter().flatten() {
        due = due.saturating_sub(fuel_ticks(&s.item).unwrap_or(0).saturating_mul(u32::from(s.count)));
        if due == 0 {
            return true;
        }
    }
    false
}

/// The stock rule's contents check, independent of the next tree. Shared
/// with the Sawmill's read-only label so a blockage can never pass for stock.
pub(crate) fn plank_store(chest: &ChestData) -> bool {
    let max = usize::from(Item::Block(block::OAK_PLANKS).max_stack());
    let mut planks = 0;
    for stack in chest.slots.iter().flatten() {
        if !matches!(stack.item, Item::Block(b) if block::is_any_planks(b))
            || stack.count == 0
            || usize::from(stack.count) > max
        {
            return false;
        }
        planks += usize::from(stack.count);
    }
    planks * 2 >= chest.slots.len() * max
}

/// Room in empty and matching slots only, as in hopper::dest_slot. The
/// label also asks about mixed chests, which may hold a malformed stack.
pub(crate) fn plank_room(chest: &ChestData, planks: block::BlockId) -> usize {
    let product = Item::Block(planks);
    let max = product.max_stack();
    chest
        .slots
        .iter()
        .map(|slot| match slot {
            None => usize::from(max),
            Some(s) if s.item == product => usize::from(max.saturating_sub(s.count)),
            Some(_) => 0,
        })
        .sum()
}

/// A Sawmill only commits entire trees. A store of mixed planks can be too full
/// for the next tree even with a little room left. Require at least half a chest
/// of planks, no unrelated items, and too little space for that exact batch.
fn stocked_grove(world: &World, place: PlaceKey, cell: Cell, chest: &ChestData) -> Option<u8> {
    if !plank_store(chest) {
        return None;
    }
    let sight = grove::look_in_place(world, cell, place);
    let tree = sight.trees.first()?;
    let room = plank_room(chest, block::planks_block_for(tree.species));
    (sight.grove != 0 && room < PLANKS_PER_LOG * tree.cells.len()).then_some(sight.grove)
}
