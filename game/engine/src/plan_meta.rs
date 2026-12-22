//! A Plan cell's block state: the part of the world's meta byte (`meta.rs`) that says how a block was built
//! (a stair's facing and upside-down bit, a slab's half, a door's facing, half, hinge and open bit, a
//! trapdoor's or gate's facing, a sign's, a bed's, a torch's or ladder's wall, a hanging lantern, a piston's
//! or a power device's facing, a snow layer's depth), and the rules a Plan applies to it.
//!
//! - [`kept`]: what a capture keeps of a cell's meta. Everything else in the byte is the world's running
//!   state (a lever's latch, a water level, a shelf's fill, a crop's kind) and is never part of a design. A
//!   sound Plan's every cell already holds its kept byte (`plan_wash::is_sound`).
//! - [`rotate`]: the byte of a block turned with its Plan, a quarter turn clockwise seen from above
//!   (`plan::rotate_cells`: North to East to South to West), so a stair that faced north faces east.
//! - [`guide_matches`]: whether a block a hand placed matches the Plan's state where a hand can choose it
//!   (the guided build).
//! - [`companion`]: the second cell of a two-cell block (a door's top half, a bed's head), which a Plan does
//!   not hold: a capture leaves it out and the stamp writes it with its first cell, as a hand placement does,
//!   so one door item builds one door.
//!
//! A Plan carries these bytes only from `plan::META_PLAN_VERSION` (`plan_codec`); an older Plan's cells all
//! read 0, which is what every Plan built before block state.

use crate::block::{self, BlockId};
use crate::block_shape::{self, BlockShape};
use crate::meta::{self, Facing, FACING_MASK, STATE_MASK};

/// The aux bits a door keeps: bit 0, the hinge side.
const DOOR_AUX: u8 = 0b0010_0000;

/// What a Plan keeps of meta byte `m` on block `id`: its built state, with the running state cleared. 0 for a
/// block whose byte is no part of how it was built.
pub fn kept(id: BlockId, m: u8) -> u8 {
    if block::is_any_log_block(id) {
        return meta::LogAxis::from_meta(m).meta();
    }
    if id == block::TORCH || id == block::LADDER {
        // The recorded wall (`support::torch_meta`), whole, or nothing.
        return if crate::support::torch_support_dir(m).is_some() { m } else { 0 };
    }
    if id == block::LANTERN {
        return if crate::lantern::is_hanging(m) { crate::lantern::placement_meta([0, -1, 0]) } else { 0 };
    }
    if crate::piston::is_piston(id) || id == block::DISPENSER || id == block::DROPPER {
        return m & FACING_MASK;
    }
    match block_shape::shape_of(id) {
        BlockShape::Stairs | BlockShape::Trapdoor | BlockShape::FenceGate | BlockShape::Bed => m & (FACING_MASK | STATE_MASK),
        BlockShape::Door => m & (FACING_MASK | STATE_MASK | DOOR_AUX),
        BlockShape::Slab | BlockShape::Sign | BlockShape::ItemFrame | BlockShape::Button | BlockShape::Lever => m & FACING_MASK,
        // A power device's facing, as for the other power blocks below.
        BlockShape::Turbine => m & FACING_MASK,
        BlockShape::SnowLayer => m & meta::AUX_MASK,
        BlockShape::Pane | BlockShape::Fence | BlockShape::Wall | BlockShape::PressurePlate => 0,
        BlockShape::FullCube => {
            if block::is_power_block(id) && !block::is_cable(id) {
                m & FACING_MASK
            } else {
                0
            }
        }
    }
}

/// Is kept byte `m` a state block `id` can stand in (`plan_wash::is_sound`, at every admission)? A facing code is
/// one of the six faces (codes 6 and 7 name none: the world would read them as Down, so a door coded 6 would
/// stamp with no top half and never turn). A stair, door, trapdoor or fence gate faces one of the four sides, or
/// Down, its supported zero default (a block built before it had a facing, as the world still holds it: a door
/// that was opened since keeps its open bit); never Up. A stair's half is 0 or 1. Everything else [`kept`] keeps
/// is valid with any of the six faces.
pub fn is_valid_state(id: BlockId, m: u8) -> bool {
    if m & FACING_MASK > Facing::East as u8 {
        return false;
    }
    let sided = meta::facing(m) != Facing::Up;
    match block_shape::shape_of(id) {
        BlockShape::Stairs => sided && meta::state(m) <= 1,
        BlockShape::Door | BlockShape::Trapdoor | BlockShape::FenceGate => sided,
        _ => true,
    }
}

/// `f` turned a quarter turn clockwise seen from above, `n` times. Up and Down stay.
pub fn turn(f: Facing, n: u8) -> Facing {
    let mut f = f;
    for _ in 0..n % 4 {
        f = match f {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
            other => other,
        };
    }
    f
}

/// The wall an open door with facing `f` swings to: the hinge bit picks +X or -X for a door across the Z
/// axis (North, South), +Z or -Z for one across X (`block_shape::door_box`).
fn door_swing(f: Facing, hinge_right: bool) -> Facing {
    match (f, hinge_right) {
        (Facing::North | Facing::South, true) => Facing::East,
        (Facing::North | Facing::South, false) => Facing::West,
        (_, true) => Facing::South,
        (_, false) => Facing::North,
    }
}

/// The byte of block `id` with kept state `m` turned with its Plan `n` quarter turns clockwise. The facing
/// turns; a door's hinge bit is chosen again so it still swings to the same wall, turned (the hinge bit names
/// a world axis, so it flips on some turns). Anything with no facing is unchanged.
pub fn rotate(id: BlockId, m: u8, n: u8) -> u8 {
    let n = n % 4;
    if block::is_any_log_block(id) {
        use meta::LogAxis;
        // Opposite ends are equivalent. Only odd turns swap the two axes.
        return match (LogAxis::from_meta(m), n % 2) {
            (LogAxis::X, 1) => LogAxis::Z.meta(),
            (LogAxis::Z, 1) => LogAxis::X.meta(),
            (axis, _) => axis.meta(),
        };
    }
    let f = meta::facing(m);
    if n == 0 || m == 0 || !has_facing(id) || matches!(f, Facing::Up | Facing::Down) {
        return m;
    }
    let turned = meta::with_facing(m, turn(f, n));
    if !block_shape::is_door(id) {
        return turned;
    }
    let swing = turn(door_swing(f, block_shape::door_hinge_right(m)), n);
    let right = door_swing(turn(f, n), true) == swing;
    meta::with_aux(turned, (meta::aux(turned) & !1) | u8::from(right))
}

/// Does block `id` keep a facing in its state (everything [`kept`] keeps but a lantern's hanging bit and a
/// snow layer's depth)?
fn has_facing(id: BlockId) -> bool {
    id == block::TORCH || id == block::LADDER || kept(id, FACING_MASK) != 0
}

/// Does a block standing with meta `world_m` match a Plan cell of the same block with kept state `plan_m`,
/// in what a hand chooses when it places one: the facing, a stair's or trapdoor's upper half, a door's half?
/// A door's hinge and open bit, a gate's open bit and anything a hand cannot choose are not asked.
pub fn guide_matches(id: BlockId, plan_m: u8, world_m: u8) -> bool {
    let top_bit = meta::with_state(0, 0b10);
    let mask = match block_shape::shape_of(id) {
        BlockShape::Stairs => FACING_MASK | STATE_MASK,
        BlockShape::Trapdoor | BlockShape::Door => FACING_MASK | top_bit,
        BlockShape::FenceGate => FACING_MASK,
        _ => 0xff,
    };
    kept(id, plan_m) & mask == kept(id, world_m) & mask
}

/// Does a Plan of `version` hold its cells' block state? Only from `plan::META_PLAN_VERSION`: an older Plan's
/// cells all read 0, which says nothing about how a block was built.
pub fn plan_has_state(version: u8) -> bool {
    version >= crate::plan::META_PLAN_VERSION
}

/// The second cell of the two-cell block `id` whose first cell has kept state `m` at `cell`, and that cell's
/// meta: a door's bottom half writes its top half above it (`use_edits::door_top_meta`), a bed's foot its head
/// one cell the way it points (`bed::head_meta`). `None` for any other block or cell (a door's top half, a
/// bed's head, a single bed), or past `i32`'s range.
pub fn companion(id: BlockId, cell: [i32; 3], m: u8) -> Option<([i32; 3], u8)> {
    if block_shape::is_door(id) {
        if block_shape::door_is_top(m) || matches!(meta::facing(m), Facing::Up | Facing::Down) {
            return None;
        }
        return Some(([cell[0], cell[1].checked_add(1)?, cell[2]], crate::use_edits::door_top_meta(m)));
    }
    if crate::bed::is_bed(id)
        && let crate::bed::BedPart::Foot(f) = crate::bed::part(m)
    {
        return Some((crate::bed::other_half(cell, m)?, crate::bed::head_meta(f)));
    }
    None
}

/// Is a cell holding `(id, m)` the second cell of a two-cell block (a door's top half, a bed's head)? A capture
/// leaves one out when its first cell is captured with it: the stamp writes it from the first.
pub fn is_second_cell(id: BlockId, m: u8) -> bool {
    (block_shape::is_door(id) && block_shape::door_is_top(m))
        || (crate::bed::is_bed(id) && matches!(crate::bed::part(m), crate::bed::BedPart::Head(_)))
}

/// The boxes a Plan's ghost draws for block `id` with state `m` standing at `at` (world cell), as `(min, size)`
/// in world space: the block's own shape where its state gives it one (a stair's step, a door's panel, a
/// slab's half: `block_shape::render_cuboids`), a whole cell otherwise, and its second cell's shape too (a
/// door's top half, a bed's head), so the ghost shows which way each block will face.
pub fn ghost_boxes(id: BlockId, m: u8, at: (i32, i32, i32)) -> Vec<([f32; 3], [f32; 3])> {
    let mut out = Vec::new();
    let mut add = |id: BlockId, m: u8, at: (i32, i32, i32)| {
        let shape = block_shape::shape_of(id);
        let boxes = if block_shape::is_connecting(shape) || shape == BlockShape::FullCube {
            Vec::new()
        } else {
            block_shape::render_cuboids(shape, m)
        };
        let base = [at.0 as f32, at.1 as f32, at.2 as f32];
        if boxes.is_empty() {
            out.push((base, [1.0, 1.0, 1.0]));
        }
        for b in boxes {
            out.push((
                [base[0] + b.min[0], base[1] + b.min[1], base[2] + b.min[2]],
                [b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]],
            ));
        }
    };
    add(id, m, at);
    if let Some((c, cm)) = companion(id, [at.0, at.1, at.2], m) {
        add(id, cm, (c[0], c[1], c[2]));
    }
    out
}

#[cfg(test)]
#[path = "plan_meta/tests.rs"]
mod tests;
