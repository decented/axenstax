//! The Works blocks' machine record (Tier 3 spec §5, §5.6, §11.2): which block is a Works block, the
//! record that follows it, the "working" rule, and the placement rule of the Stone Mill.
//!
//! The record (`state::Machine`, keyed by the block's cell in `Places::machines`) is made wherever
//! the block's power device is made and dropped wherever the device is dropped ([`follow_block`],
//! called by the local place and break arms, `finish_edit_world`, `worldedit::write_cell`, the Plan
//! stamp and the `TestHost` helpers; never by `chunk_intake.rs`, because records are authority
//! state). Two sweeps catch every other route: [`sweep`] (each machine step, loaded cells only)
//! and [`restore`] (every restore, after the chunks and devices are in). The cycle itself is
//! `mill.rs`; the Sawmill's trees are `grove.rs`. Integers and ordered maps only.

use super::state::{Cell, Machine, PlaceKey};
use crate::block::{self, BlockId};
use crate::world::World;

/// `Machine::kind` of a Sawmill (the saved kinds: 0 Sawmill, 1 Stone Mill, 2 Bloomery, 3 Gas Works).
pub const SAWMILL_KIND: u8 = 0;
/// `Machine::kind` of a Stone Mill.
pub const STONE_MILL_KIND: u8 = 1;
/// `Machine::kind` of a Bloomery (Tier 3 S5).
pub const BLOOMERY_KIND: u8 = 2;
/// A Sawmill's beat, in game ticks of powered time (T §5.2).
pub const SAWMILL_PERIOD: u32 = 600;
/// A Stone Mill's beat, in game ticks of powered time (T §5.3).
pub const STONE_MILL_PERIOD: u32 = 100;
/// A Bloomery's cycle, in burn ticks: one iron ingot per 400 (T §5.4). A restored record's timer is
/// clamped below it ([`restore`]).
pub const BLOOMERY_PERIOD: u32 = 400;
/// A Works block counts towards capacity for this many ticks after its last output (T §5.6).
pub const WORKING_TICKS: u64 = 24_000;

/// The longest burn one unit of fuel gives a Bloomery: one coal's, from the furnace's fuel table (T §5.4,
/// decision 3). A restored Bloomery's burn time left is clamped to it ([`restore`]).
pub fn longest_unit_burn_ticks() -> u32 {
    crate::furnace::fuel_value(Some(crate::item::MaterialId::Coal), None).unwrap_or(0)
}

/// The record kind of a Works block, `None` for any other block.
pub const fn kind_of_block(id: BlockId) -> Option<u8> {
    match id {
        block::SAWMILL => Some(SAWMILL_KIND),
        block::STONE_MILL => Some(STONE_MILL_KIND),
        block::BLOOMERY => Some(BLOOMERY_KIND),
        _ => None,
    }
}

/// The block a record of `kind` stands for, `None` for a kind this build has no block for yet (the
/// Gas Works): such a record never matches a block, so a sweep drops it.
pub const fn block_of_kind(kind: u8) -> Option<BlockId> {
    match kind {
        SAWMILL_KIND => Some(block::SAWMILL),
        STONE_MILL_KIND => Some(block::STONE_MILL),
        BLOOMERY_KIND => Some(block::BLOOMERY),
        _ => None,
    }
}

/// Is this block a Works block (one that keeps a machine record)?
pub const fn is_works_block(id: BlockId) -> bool {
    kind_of_block(id).is_some()
}

/// The ticks of powered time one cycle of `kind` takes, `None` for a kind with no block yet.
pub const fn period_of(kind: u8) -> Option<u32> {
    match kind {
        SAWMILL_KIND => Some(SAWMILL_PERIOD),
        STONE_MILL_KIND => Some(STONE_MILL_PERIOD),
        BLOOMERY_KIND => Some(BLOOMERY_PERIOD),
        _ => None,
    }
}

/// A fresh record: timer 0, no output yet, grove 0 (T §5.6).
pub const fn fresh(kind: u8) -> Machine {
    Machine { kind, last_output_tick: None, timer: 0, grove: 0 }
}

/// The one "working" rule (T §5.6): the record has put an item out within the last 24,000 ticks of
/// the world's monotonic `tick_counter`. `None` never counts, and a stamp ahead of the counter
/// (`checked_sub` is `None`) does not either.
pub fn is_working(m: &Machine, tick_counter: u64) -> bool {
    m.last_output_tick
        .and_then(|t| tick_counter.checked_sub(t))
        .is_some_and(|age| age < WORKING_TICKS)
}

/// Does the record at `cell` stand over a block of its own kind?
pub fn holds_its_kind(world: &World, cell: Cell, m: &Machine) -> bool {
    block_of_kind(m.kind) == Some(world.get_block(cell.0, cell.1, cell.2))
}

/// The standing (not Removed) Place whose footprint holds `(x, z)`, as the guest rule's own lookup
/// (`Places::place_at_column`) answers it. A Place whose Hearth is gone (Removed) is no Place, so
/// two cells outside every Place, or in a Place and in none, differ from two cells of one Place
/// (T §5.2, "the same Place").
pub fn place_key_at(world: &World, x: i32, z: i32) -> Option<PlaceKey> {
    world
        .places
        .place_at_column(PlaceKey::column_of(x), PlaceKey::column_of(z))
        .filter(|p| !p.removed())
        .map(|p| p.key)
}

/// Mark the Place whose footprint holds `cell` due for a recount (T §4.2: placing or breaking a
/// Works block inside the Place sets its `counted_tick` to `None`).
fn mark_recount_due(world: &mut World, cell: Cell) {
    if let Some(key) = place_key_at(world, cell.0, cell.2)
        && let Some(place) = world.places.places.get_mut(&key)
    {
        place.counted_tick = None;
    }
}

/// Remove the Works record at `cell`, and forget it in the Bloomery feed memo (third review of the S5
/// diff, 1). Every removal of a record in this module goes through here (a change of kind is a removal
/// then a fresh record; a record overwritten in [`follow_block`] is forgotten there the same way), so the
/// memo never keeps a dead cell and needs no prune on a beat. The restore's and
/// [`ensure_device_and_record`]'s inserts only fill an empty cell.
fn remove_record(world: &mut World, cell: Cell) {
    world.places.machines.remove(&cell);
    world.bloomery_feed.forget(cell);
}

/// The record follows the block at `cell` turning from `old` into `new` (T §5.6, "A machine
/// record's life"). Keyed on a change of Works kind, so a same-kind re-place keeps its record: the
/// old kind's record goes, the new kind's fresh one is made. The caller makes or drops the power
/// device by the same rule (`power::device_kind_for_block`).
pub fn follow_block(world: &mut World, cell: Cell, old: BlockId, new: BlockId) {
    let (was, is) = (kind_of_block(old), kind_of_block(new));
    if was == is {
        return;
    }
    if was.is_some() {
        remove_record(world, cell);
    }
    if let Some(kind) = is {
        // A record still at the cell is overwritten (its block was cleared by a route that did not tell
        // the table, and another Works block placed before the sweep): it goes through the forget like
        // any removal (fourth review of the S5 diff, 1).
        if world.places.machines.insert(cell, fresh(kind)).is_some() {
            world.bloomery_feed.forget(cell);
        }
    }
    mark_recount_due(world, cell);
}

/// The machine step's sweep: every record whose cell lies in a loaded column and no longer holds its
/// Works block is dropped (a route that cleared the cell without telling the table). A cell in an
/// unloaded column reads as air, which is no evidence, so it is left. Returns how many went.
pub fn sweep(world: &mut World) -> usize {
    let gone: Vec<Cell> = world
        .places
        .machines
        .iter()
        .filter(|(c, m)| world.is_column_present_at(c.0, c.2) && !holds_its_kind(world, **c, m))
        .map(|(&c, _)| c)
        .collect();
    for &c in &gone {
        remove_record(world, c);
        mark_recount_due(world, c);
    }
    gone.len()
}

/// The restore check (T §11.2, "Interrupted saves"), run in the restore function that runs the Hearth
/// sweep, after the chunks and the devices are in. First the power devices are checked against the
/// blocks (`power::reconcile_devices_with_blocks`: a device whose kind does not fit the block at its
/// cell is dropped, a power block with no device gets a fresh one), power is seeded once from what is
/// left, then the records: a record whose
/// cell holds no Works block of its kind is dropped, a Works block with no record gets a fresh one, and
/// then every Bloomery record's timer is clamped to at most `BLOOMERY_PERIOD - 1` (after the fresh
/// records, so a Bloomery whose saved record was missing or of another kind is clamped too) and every
/// Bloomery power device's burn time left, standing or not, to [`longest_unit_burn_ticks`] (Tier 3 S5). A cell whose column is not in memory has no chunk file and regenerates from worldgen, which
/// places no Works block, so it counts as missing. Returns `(records dropped, records made)`.
pub fn restore(world: &mut World) -> (usize, usize) {
    let (dropped, _made) = crate::power::reconcile_devices_with_blocks(world);
    // The restore's one power seed, from the devices that survived the check [D] (S3, review of C2,
    // 2026-11-18): nothing seeds power before this, so a device the check dropped was never enqueued;
    // the consumers beside it are (a powered rail saved lit next to a lever that is gone is set right).
    crate::power::reseed_on_load(world, &dropped);
    let stale: Vec<Cell> = world
        .places
        .machines
        .iter()
        .filter(|(c, m)| !holds_its_kind(world, **c, m))
        .map(|(&c, _)| c)
        .collect();
    for &c in &stale {
        remove_record(world, c);
        log::warn!("places: dropped a machine record at {c:?}: no Works block of its kind stands there");
    }
    let mut missing: Vec<(Cell, u8)> = Vec::new();
    for (id, kind) in [(block::SAWMILL, SAWMILL_KIND), (block::STONE_MILL, STONE_MILL_KIND), (block::BLOOMERY, BLOOMERY_KIND)] {
        for (chunk, c) in world.persistable_chunks() {
            let cs = crate::chunk::CHUNK_SIZE as i32;
            let origin = (chunk.0 * cs, chunk.1 * cs, chunk.2 * cs);
            c.for_each_cell_of(id, |x, y, z| {
                let cell = (origin.0 + x as i32, origin.1 + y as i32, origin.2 + z as i32);
                if !world.places.machines.contains_key(&cell) {
                    missing.push((cell, kind));
                }
            });
        }
    }
    missing.sort_unstable();
    missing.dedup();
    for &(cell, kind) in &missing {
        world.places.machines.insert(cell, fresh(kind));
    }
    // Tier 3 S5: a Bloomery's timer is at most `BLOOMERY_PERIOD - 1` in any save, so the step that reaches
    // the period puts out one ingot and never two. The mills' timers are restored as they were saved.
    // Its burn time left is at most the longest single unit's (coal's): the device keeps only the unit
    // burning, so a save can never hold more (review of the S5 diff, m6). The timer clamp runs after the
    // missing records are made, so a Bloomery whose saved record was missing or of another kind is
    // clamped too (second review, 1). The burn clamp is asked of every Bloomery power device in the table,
    // not of the records: a device whose block stands, and one left in a column that is not in memory (the
    // device check leaves it, and the next save would write it again), keep no longer burn either (third
    // review, 2). The value lives in `world.dat`'s device rows, so no column is marked edited for it.
    for m in world.places.machines.values_mut().filter(|m| m.kind == BLOOMERY_KIND) {
        m.timer = m.timer.min(BLOOMERY_PERIOD - 1);
    }
    let longest = longest_unit_burn_ticks();
    for entity in world.block_entities.values_mut() {
        if let crate::world::BlockEntityData::PowerDevice(d) = entity
            && d.kind == crate::power::PowerDeviceKind::Bloomery
            && let Some(fuel) = d.fuel.as_mut()
        {
            fuel.fuel_ticks_remaining = fuel.fuel_ticks_remaining.min(longest);
        }
    }
    (stale.len(), missing.len())
}

/// A Works block that already stands at `cell` gets whatever of its device and record it lacks (a Plan
/// that settles a cell it had already stamped before an interrupted save, T §11.2, "Plan"): a power
/// device from `power::device_kind_for_block`, a record from [`fresh`]. Never replaces either.
pub fn ensure_device_and_record(world: &mut World, cell: Cell) {
    let id = world.get_block(cell.0, cell.1, cell.2);
    let Some(kind) = kind_of_block(id) else { return };
    if world.power_device_at(cell).is_none()
        && !world.block_entities.contains_key(&cell)
        && let Some(device) = crate::power::device_kind_for_block(id)
    {
        let facing = crate::meta::facing(world.meta_at(cell.0, cell.1, cell.2));
        world.insert_power_device(cell, crate::power::PowerDeviceData::new(device, facing));
        world.mark_dirty(cell);
    }
    if let std::collections::btree_map::Entry::Vacant(vacant) = world.places.machines.entry(cell) {
        vacant.insert(fresh(kind));
        mark_recount_due(world, cell);
    }
}

/// Stone or deepslate: the blocks a Stone Mill may stand on, once they are natural (T §5.3).
pub fn is_stone_or_deepslate(id: BlockId) -> bool {
    id == block::STONE || block::is_pure_deepslate_family(id)
}

/// The Stone Mill's one placement rule (T §5.3): the cell below must hold stone or deepslate that is
/// not placed (free implies placed, so "not placed" covers both). Inside a Place or not.
pub fn stone_mill_stands_on_natural_stone(world: &World, cell: Cell) -> bool {
    is_stone_or_deepslate(world.get_block(cell.0, cell.1 - 1, cell.2)) && !world.is_placed(cell.0, cell.1 - 1, cell.2)
}

/// What a placement of `id` at `cell` is refused with, before any item is taken (T §5.3): the Stone
/// Mill over anything but natural stone. `None` for every other block.
pub fn placement_refusal(world: &World, id: BlockId, cell: Cell) -> Option<&'static str> {
    (id == block::STONE_MILL && !stone_mill_stands_on_natural_stone(world, cell)).then_some(TOAST_NEEDS_NATURAL_STONE)
}

/// The reason a Strict client gives for a Stone Mill placement its server refused, from the client's OWN
/// view of the cell below the target [D] (S3, review of C2, 2026-11-18): the natural-stone line only when
/// that cell is not a stone the mill could stand on. Provenance is ignored (a client may not know it, and
/// a refusal over stone it sees was the server's other rule, a Plot or a guest's, or placed stone), and then
/// no reason is given: the generic refusal path answers.
pub fn strict_refusal_line(world: &World, target: [i32; 3]) -> Option<&'static str> {
    (!is_stone_or_deepslate(world.get_block(target[0], target[1] - 1, target[2]))).then_some(TOAST_NEEDS_NATURAL_STONE)
}

/// The line a Stone Mill placed over anything but natural stone is refused with, on every path.
pub const TOAST_NEEDS_NATURAL_STONE: &str = "This needs natural stone under it.";
