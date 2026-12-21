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
//! powered, and the one kind that keeps a remainder past its period. A Gas Works (Tier 3 S8a, T §5.5)
//! burns the same way from the same chest-above draw and makes no item: see [`gas_works_step`].

pub(crate) mod stock;

use super::grove::{self, Tree};
use super::state::Cell;
use super::works::{
    self, period_of, BLOOMERY_KIND, BLOOMERY_PERIOD, GAS_WORKS_KIND, GAS_WORKS_PERIOD, GAS_WORKS_REST, SAWMILL_KIND,
    STONE_MILL_KIND,
};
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
    /// Test only: how many Works records the feed search ([`is_fed`]) has looked at on this thread.
    /// No behaviour depends on it.
    pub(crate) static FEED_VISITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test only: how many feed searches ran (a Bloomery the memo did not already know to be unfed).
    pub(crate) static FEED_SEARCHES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test only: how many height comparisons the feed search made (the binary search for a column's
    /// first record in height, and the walk up to its last). No behaviour depends on it.
    pub(crate) static FEED_HEIGHT_CHECKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test only: the most height comparisons any one feed search made since a test last set it to 0.
    pub(crate) static FEED_MAX_HEIGHT_CHECKS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test only: the lower-bound probes made by the binary search for a column's first record in height
    /// (each call of its predicate), counted apart from the walk. No behaviour depends on it.
    pub(crate) static FEED_PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test only: how many lower-bound searches of a non-empty column ran since a test last set it to 0.
    pub(crate) static FEED_PROBED_COLUMNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Test only: the first lower-bound search since a test last cleared it whose probes fell outside
    /// `1..=ceil(log2(len)) + 1`, as `(len, probes)` (fifth review of the S5 diff, 2: a walk makes no probe).
    pub(crate) static FEED_PROBES_OUT_OF_BOUNDS: std::cell::Cell<Option<(usize, u64)>> = const { std::cell::Cell::new(None) };
}

/// One height comparison of the feed search (counted in a test build only).
#[inline]
fn count_height_check() {
    #[cfg(test)]
    FEED_HEIGHT_CHECKS.with(|v| v.set(v.get() + 1));
}

/// The feed search's runtime memo (decision 5; review of the S5 diff, M2). Session only: never saved,
/// digested or sent, emptied by `World::clear` and on every Places restore, and it never changes what a
/// machine does on any beat (a test build checks every answer against the plain search over the
/// whole table).
///
/// It is keyed by the table itself: `mills` is the cell of every Stone Mill record, in cell order,
/// as the last machine step found them. Whenever that list differs, the column index is rebuilt and
/// every remembered failure forgotten. `unfed` holds the Bloomeries with no Stone Mill RECORD of any
/// state within reach, which only a change of that list can alter; a Bloomery with such a record in
/// reach that does not feed it (its block gone in an evicted column, or its column not present) is
/// never remembered, so it is asked again on the next beat, from the few records near it. Each column's
/// records are kept in height order, so a search looks only at the ones within the reach's height
/// (decision 5 bounds every axis), and a Bloomery's `unfed` entry is forgotten where its Works record
/// is removed or changes kind ([`FeedMemo::forget`], called from every removal in `works`), so the set
/// holds no dead cells and costs nothing on a beat (second and third reviews of the S5 diff).
#[derive(Debug, Default)]
pub struct FeedMemo {
    mills: Vec<Cell>,
    /// The `mills` by chunk column (`x >> 4`, `z >> 4`), each column's in `(y, x, z)` order.
    by_column: std::collections::BTreeMap<(i32, i32), Vec<Cell>>,
    unfed: std::collections::BTreeSet<Cell>,
}

impl FeedMemo {
    /// Forget everything (a new world, a restore).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The Works record at `cell` is removed or changes kind: forget it if it was remembered as unfed.
    /// A dead entry would never change an answer (unfed depends only on the cell and the Stone Mill
    /// records), but it would be kept for the rest of the session.
    pub(crate) fn forget(&mut self, cell: Cell) {
        self.unfed.remove(&cell);
    }

    /// Test only: how many Bloomeries the memo remembers as unfed.
    #[cfg(test)]
    pub(crate) fn unfed_len(&self) -> usize {
        self.unfed.len()
    }

    /// Bring the memo up to the table: when the Stone Mill records differ from the ones it was built
    /// on, rebuild the column index and forget every failure.
    fn follow(&mut self, world: &World) {
        let mut same = true;
        let mut n = 0usize;
        for (&cell, _) in world.places.machines.iter().filter(|(_, m)| m.kind == STONE_MILL_KIND) {
            same &= self.mills.get(n) == Some(&cell);
            n += 1;
        }
        if same && n == self.mills.len() {
            return;
        }
        self.mills = world.places.machines.iter().filter(|(_, m)| m.kind == STONE_MILL_KIND).map(|(&c, _)| c).collect();
        self.by_column.clear();
        for &mill in &self.mills {
            self.by_column.entry((mill.0 >> 4, mill.2 >> 4)).or_default().push(mill);
        }
        for column in self.by_column.values_mut() {
            column.sort_unstable_by_key(|&(x, y, z)| (y, x, z));
        }
        self.unfed.clear();
    }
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

/// One machine step's work for the Works blocks, telling no one what it made.
#[cfg(test)]
pub fn tick(world: &mut World, tick_counter: u64, changes: &mut Vec<BlockChange>) {
    tick_reporting(world, tick_counter, changes, |_, _| {});
}

/// One machine step's work for the Works blocks. `committed` receives the record kind and cell of
/// each output or gas charge this step, in cell order. The local presentation consumes these beats;
/// only actual item outputs count towards Trials. Nothing reads them for the world's own rules.
pub fn tick_reporting(
    world: &mut World,
    tick_counter: u64,
    changes: &mut Vec<BlockChange>,
    mut committed: impl FnMut(u8, Cell),
) {
    works::sweep(world);
    // Tier 3 S6a (decision 4 b) — the plaque bindings' and rows' sweep, in the same place and manner.
    crate::plan_keep::sweep(world);
    let cells: Vec<Cell> = world.places.machines.keys().copied().collect();
    let mut memo = std::mem::take(&mut world.bloomery_feed);
    if world.places.machines.values().any(|m| m.kind == BLOOMERY_KIND) {
        memo.follow(world);
    }
    for cell in cells {
        let Some(machine) = world.places.machines.get(&cell) else { continue };
        let (kind, timer) = (machine.kind, machine.timer);
        let Some(period) = period_of(kind) else { continue };
        if !world.is_column_present_at(cell.0, cell.2) || !crate::power::is_block_powered(world, cell) {
            continue;
        }
        if kind == BLOOMERY_KIND {
            if bloomery_step(world, &mut memo, cell, timer, tick_counter) {
                committed(kind, cell);
            }
            continue;
        }
        if kind == GAS_WORKS_KIND {
            if gas_works_step(world, cell, timer, tick_counter) {
                committed(kind, cell);
            }
            continue;
        }
        let timer = timer.saturating_add(MACHINE_BEAT as u32);
        if let Some(m) = world.places.machines.get_mut(&cell) {
            m.timer = if timer >= period { 0 } else { timer };
        }
        if timer < period {
            continue;
        }
        let made = match kind {
            SAWMILL_KIND => sawmill_beat(world, cell, tick_counter, changes),
            STONE_MILL_KIND => stone_mill_beat(world, cell, tick_counter),
            _ => false,
        };
        if made {
            committed(kind, cell);
        }
    }
    world.bloomery_feed = memo;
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
///
/// Returns whether an ingot was committed this step.
fn bloomery_step(world: &mut World, memo: &mut FeedMemo, cell: Cell, timer: u32, tick_counter: u64) -> bool {
    if !is_fed(world, memo, cell) || !has_room(world, cell) {
        return false;
    }
    let burnt = burn_a_beat(world, cell, PowerDeviceKind::Bloomery);
    if burnt == 0 {
        return false;
    }
    let mut timer = timer.saturating_add(burnt);
    let mut made = false;
    if timer >= BLOOMERY_PERIOD {
        let staged = stage(world, BLOOMERY_KIND, cell, &iron_ingot(), 1);
        debug_assert!(staged.is_some(), "room for one ingot was found at the start of this step");
        if let Some(staged) = staged {
            commit(world, staged);
            stamp(world, cell, tick_counter);
            timer -= BLOOMERY_PERIOD;
            made = true;
        }
    }
    if let Some(m) = world.places.machines.get_mut(&cell) {
        m.timer = timer;
    }
    made
}

/// Up to [`MACHINE_BEAT`] burn ticks of the `kind` device at `cell` (a Bloomery's or a Gas Works's): when
/// the burn time is 0, one unit of the first fuel in the chest directly above is drawn and the burn time
/// set to its value ([`draw_fuel`]), or the beat stops if there is none; each burn tick takes one from the
/// burn time. A chest that gave a unit is written back once (`insert_chest`), and the device's burn time
/// is written when any burn tick ran. Returns the burn ticks run (0: nothing changed at all).
fn burn_a_beat(world: &mut World, cell: Cell, kind: PowerDeviceKind) -> u32 {
    let mut burn = burn_time(world, cell, kind);
    let mut drawn: Option<ChestData> = None;
    let mut burnt = 0u32;
    for _ in 0..MACHINE_BEAT {
        if burn == 0 {
            match draw_fuel(world, cell, kind, &mut drawn) {
                Some(ticks) => burn = ticks,
                None => break,
            }
        }
        burn -= 1;
        burnt += 1;
    }
    if burnt == 0 {
        return 0;
    }
    if let Some(chest) = drawn {
        world.insert_chest(fuel_chest_cell(cell), chest);
    }
    // A burn tick ran, so a `kind` device stands here: its burn time was read from it, or a unit was
    // drawn, which needs it.
    if let Some(device) = world.power_device_at_mut(cell).filter(|d| d.kind == kind) {
        device.fuel.get_or_insert_with(Default::default).fuel_ticks_remaining = burn;
    }
    burnt
}

/// Is a Gas Works record resting (T §5.5, owner call 1): its last charge is under [`GAS_WORKS_REST`] ticks
/// old on the authority's `tick_counter`, the counter its stamp was written with. No stamp, or a stamp
/// ahead of the counter (`checked_sub` is `None`), is not resting.
pub fn gas_works_resting(m: &super::state::Machine, tick_counter: u64) -> bool {
    m.last_output_tick
        .and_then(|t| tick_counter.checked_sub(t))
        .is_some_and(|age| age < GAS_WORKS_REST)
}

/// A powered Gas Works's step (Tier 3 S8a, T §5.5), after its column was found present and its block
/// powered. At the beat's entry, a resting record ([`gas_works_resting`]) does nothing at all: no fuel is
/// drawn and no burn time falls. Otherwise up to [`MACHINE_BEAT`] burn ticks, exactly the Bloomery's
/// ([`burn_a_beat`]: the chest directly above, the first fuel slot, the furnace's values), each adding one
/// to the record's timer. On the step the timer reaches [`GAS_WORKS_PERIOD`], and only then, the record is
/// stamped with `tick_counter` (a charge: no item, no destination) and the remainder (`timer - 2000`) kept.
/// It needs no feed and no room. A charge counts as working for `works::WORKING_TICKS` (the one rule).
fn gas_works_step(world: &mut World, cell: Cell, timer: u32, tick_counter: u64) -> bool {
    if world.places.machines.get(&cell).is_some_and(|m| gas_works_resting(m, tick_counter)) {
        return false;
    }
    let burnt = burn_a_beat(world, cell, PowerDeviceKind::GasWorks);
    if burnt == 0 {
        return false;
    }
    let mut timer = timer.saturating_add(burnt);
    let charged = timer >= GAS_WORKS_PERIOD;
    if charged {
        stamp(world, cell, tick_counter);
        timer -= GAS_WORKS_PERIOD;
    }
    if let Some(m) = world.places.machines.get_mut(&cell) {
        m.timer = timer;
    }
    charged
}

/// Decision 5: a Stone Mill record within [`FEED_REACH`] on every axis and within the sphere of that
/// radius (squared distance at most 256), whose block still stands (`works::holds_its_kind`; it need
/// not be powered or working) in a column that is present (`get_block` reads through to an evicted
/// column, so the block alone would feed from one).
///
/// Its cost depends on what is near, not on the table (review of the S5 diff, M2): only the Stone Mill
/// records of the chunk columns within reach, and of those only the ones within [`FEED_REACH`] of its
/// height, are looked at, through the [`FeedMemo`]'s column index,
/// and a Bloomery with no Stone Mill record at all within reach is remembered and not searched again
/// until the Stone Mill records change. The memo is up to date with the table ([`FeedMemo::follow`]).
fn is_fed(world: &World, memo: &mut FeedMemo, cell: Cell) -> bool {
    let fed = if memo.unfed.contains(&cell) {
        false
    } else {
        #[cfg(test)]
        FEED_SEARCHES.with(|v| v.set(v.get() + 1));
        #[cfg(test)]
        let checks_before = FEED_HEIGHT_CHECKS.with(|v| v.get());
        let reach = FEED_REACH as i32;
        let (low, high) = (cell.1.saturating_sub(reach), cell.1.saturating_add(reach));
        let (mut any_in_reach, mut fed) = (false, false);
        'columns: for cx in (cell.0.saturating_sub(reach) >> 4)..=(cell.0.saturating_add(reach) >> 4) {
            for cz in (cell.2.saturating_sub(reach) >> 4)..=(cell.2.saturating_add(reach) >> 4) {
                let column = memo.by_column.get(&(cx, cz)).map(Vec::as_slice).unwrap_or_default();
                // The column is in height order: only the records within the reach's height are looked at.
                #[cfg(test)]
                let probes_before = FEED_PROBES.with(|v| v.get());
                let from = column.partition_point(|m| {
                    count_height_check();
                    #[cfg(test)]
                    FEED_PROBES.with(|v| v.set(v.get() + 1));
                    m.1 < low
                });
                #[cfg(test)]
                if !column.is_empty() {
                    let probes = FEED_PROBES.with(|v| v.get()) - probes_before;
                    let bound = u64::from(usize::BITS - (column.len() - 1).leading_zeros()) + 1;
                    FEED_PROBED_COLUMNS.with(|v| v.set(v.get() + 1));
                    if !(1..=bound).contains(&probes) && FEED_PROBES_OUT_OF_BOUNDS.with(|v| v.get()).is_none() {
                        FEED_PROBES_OUT_OF_BOUNDS.with(|v| v.set(Some((column.len(), probes))));
                    }
                }
                for &mill in column[from..].iter().take_while(|m| {
                    count_height_check();
                    m.1 <= high
                }) {
                    #[cfg(test)]
                    FEED_VISITS.with(|v| v.set(v.get() + 1));
                    if !within_feed_reach(cell, mill) {
                        continue;
                    }
                    any_in_reach = true;
                    let Some(m) = world.places.machines.get(&mill) else { continue };
                    if works::holds_its_kind(world, mill, m) && world.is_column_present_at(mill.0, mill.2) {
                        fed = true;
                        break 'columns;
                    }
                }
            }
        }
        #[cfg(test)]
        {
            let checks = FEED_HEIGHT_CHECKS.with(|v| v.get()) - checks_before;
            FEED_MAX_HEIGHT_CHECKS.with(|v| v.set(v.get().max(checks)));
        }
        if !any_in_reach {
            memo.unfed.insert(cell);
        }
        fed
    };
    #[cfg(test)]
    assert_eq!(fed, is_fed_over_the_whole_table(world, cell), "the feed memo answered {fed} for the Bloomery at {cell:?}");
    fed
}

/// Test only: decision 5 asked of every Works record in the table, with no index and no memo. Every
/// answer [`is_fed`] gives in a test build is checked against it.
#[cfg(test)]
fn is_fed_over_the_whole_table(world: &World, cell: Cell) -> bool {
    world.places.machines.iter().any(|(&mill, m)| {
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

/// The fuel chest of a Bloomery or a Gas Works: the cell directly above it.
fn fuel_chest_cell(cell: Cell) -> Cell {
    (cell.0, cell.1 + 1, cell.2)
}

/// The burn time left of the unit burning: the `kind` device's `fuel_ticks_remaining`, 0 when the cell
/// holds no such device or the device has no fuel state yet.
fn burn_time(world: &World, cell: Cell, kind: PowerDeviceKind) -> u32 {
    world
        .power_device_at(cell)
        .filter(|d| d.kind == kind)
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

/// Use the live block for the fuel source. A stranded chest record or a
/// Commons Shelf cannot establish capacity or supply a burn.
fn fuel_chest(world: &World, cell: Cell) -> Option<&ChestData> {
    let above = fuel_chest_cell(cell);
    let tier = ChestTier::from_block(world.get_block(above.0, above.1, above.2))?;
    if tier == ChestTier::Shelf { return None; }
    world.chest_at(above)
}

/// Decision 6: take one unit of fuel for the Bloomery (or, from Tier 3 S8a, the Gas Works) at `cell`, and
/// give its burn ticks. Only when the cell holds a power device of that `kind` (to keep the burn time in) and the cell directly above holds a
/// live chest BLOCK of any tier but the Commons Shelf with its `ChestData` (the block decides, never the
/// stored tier: a cut save can leave stocked `ChestData` under another block). The first slot in index
/// order holding at least one unit of a fuel gives it; other items stay. The live chest is read without
/// copying; it is copied into `drawn` only when a unit is taken, and later draws in the same step take
/// from that copy, which the caller writes back once.
fn draw_fuel(world: &World, cell: Cell, kind: PowerDeviceKind, drawn: &mut Option<ChestData>) -> Option<u32> {
    if !world.power_device_at(cell).is_some_and(|d| d.kind == kind) {
        return None;
    }
    let live = fuel_chest(world, cell)?;
    let (slot, ticks) = drawn.as_ref().unwrap_or(live).slots.iter().enumerate().find_map(|(i, s)| {
        let stack = s.as_ref().filter(|st| st.count > 0)?;
        fuel_ticks(&stack.item).map(|t| (i, t))
    })?;
    crate::hopper::take_one(drawn.get_or_insert_with(|| live.clone()), slot);
    Some(ticks)
}

/// A Stone Mill's beat (T §5.3): one cobblestone, without consuming the block under it, when the
/// destination can take it. Returns whether the output committed.
fn stone_mill_beat(world: &mut World, cell: Cell, tick_counter: u64) -> bool {
    // [D] (S3, review of C2, 2026-11-18) — asked on every cycle, before anything is staged: a Stone Mill
    // whose natural stone has gone (mined away, or replaced by a placed block) makes nothing, and the beat
    // passes as it does for a mill with no destination (the timer was reset by the caller).
    if !works::stone_mill_stands_on_natural_stone(world, cell) {
        return false;
    }
    let Some(staged) = stage(world, STONE_MILL_KIND, cell, &Item::Block(block::COBBLESTONE), 1) else { return false };
    commit(world, staged);
    stamp(world, cell, tick_counter);
    true
}

/// A Sawmill's beat (T §5.2): record the grove, then fell the nearest grown tree if its whole output
/// fits. Nothing is felled or written unless the output commits. Returns whether it committed.
fn sawmill_beat(world: &mut World, cell: Cell, tick_counter: u64, changes: &mut Vec<BlockChange>) -> bool {
    let sight = grove::look(world, cell);
    if let Some(m) = world.places.machines.get_mut(&cell) {
        m.grove = sight.grove;
    }
    // A mill with no grove idles (T §5.2, J11, J12): the grove is recorded first, then nothing is staged.
    if sight.grove == 0 {
        return false;
    }
    let Some(tree) = sight.trees.into_iter().next() else { return false };
    let planks = Item::Block(block::planks_block_for(tree.species));
    let Some(staged) = stage(world, SAWMILL_KIND, cell, &planks, PLANKS_PER_LOG * tree.cells.len()) else { return false };
    commit(world, staged);
    fell(world, cell, &tree, changes);
    stamp(world, cell, tick_counter);
    true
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
