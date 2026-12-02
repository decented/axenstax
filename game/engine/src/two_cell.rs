//! Playtest 12-01 (P3) — the ONE companion rule for blocks that stand in two
//! cells: a door (its other half above or below, `block_shape::door_is_top`)
//! and a two-cell bed (its other half beside it, `bed::other_half`).
//!
//! Breaking either half removes both and yields what the broken half yields
//! (one door, one bed): every seat's break arm, the server's joiner break
//! (`clear_pair`), the Commons/guest/plot preflight of the other half and a
//! refused edit's send-back all ask this module, so a door and a bed follow
//! one rule. A half whose companion is missing (a lone bed half left by a
//! blast, a stamped door) is no pair: it breaks alone.

use crate::block::BlockId;
use crate::block_shape::{door_is_top, is_door};
use crate::world::World;

/// Does block `id` stand in two cells?
pub fn is_two_cell(id: BlockId) -> bool {
    is_door(id) || crate::bed::is_bed(id)
}

/// Where the other half of the two-cell block `id` with meta `m` at `cell`
/// stands, `None` for a block with no other half (a single bed, any other
/// block) or past `i32`'s range.
pub fn other_half(id: BlockId, cell: [i32; 3], m: u8) -> Option<[i32; 3]> {
    if is_door(id) {
        let dy = if door_is_top(m) { -1 } else { 1 };
        return Some([cell[0], cell[1].checked_add(dy)?, cell[2]]);
    }
    if crate::bed::is_bed(id) {
        return crate::bed::other_half(cell, m);
    }
    None
}

/// Is `(other, om)` the matching half of `(id, m)`? A door's: any door with
/// the other half bit; a bed's: a bed with the same facing and the other part.
pub fn halves_match(id: BlockId, m: u8, other: BlockId, om: u8) -> bool {
    if is_door(id) {
        return is_door(other) && door_is_top(om) != door_is_top(m);
    }
    crate::bed::is_bed(id) && crate::bed::is_bed(other) && crate::bed::halves_match(m, om)
}

/// The live other half of the block that stood at `cell` as `(id, m)` (read
/// before the cell changed, so a break can still find its pair after the
/// primary is gone).
pub fn companion_of(world: &World, cell: [i32; 3], id: BlockId, m: u8) -> Option<[i32; 3]> {
    let o = other_half(id, cell, m)?;
    halves_match(id, m, world.get_block(o[0], o[1], o[2]), world.meta_at(o[0], o[1], o[2])).then_some(o)
}

/// The live other half of the two-cell block standing at `cell` now.
pub fn companion(world: &World, cell: [i32; 3]) -> Option<[i32; 3]> {
    companion_of(world, cell, world.get_block(cell[0], cell[1], cell[2]), world.meta_at(cell[0], cell[1], cell[2]))
}

/// Does an edit turning `old` into `new` take a two-cell block's pair with it (a door broken or
/// replaced by a non-door, a bed by a non-bed)? A door over a door, or a bed over a bed, is a change
/// of the cell itself (a meta flip), not a break of the pair.
pub fn replaces_pair(old: BlockId, new: BlockId) -> bool {
    (is_door(old) && !is_door(new)) || (crate::bed::is_bed(old) && !crate::bed::is_bed(new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{AIR, BED, OAK_DOOR, STONE};
    use crate::meta::Facing;

    #[test]
    fn a_door_pair_is_its_vertical_halves() {
        let mut w = World::new();
        let m = crate::meta::with_facing(0, Facing::North);
        w.set_block(0, 70, 0, OAK_DOOR);
        w.set_meta((0, 70, 0), m);
        w.set_block(0, 71, 0, OAK_DOOR);
        w.set_meta((0, 71, 0), crate::use_edits::door_top_meta(m));
        assert_eq!(companion(&w, [0, 70, 0]), Some([0, 71, 0]));
        assert_eq!(companion(&w, [0, 71, 0]), Some([0, 70, 0]));
        w.set_meta((0, 71, 0), m);
        assert_eq!(companion(&w, [0, 70, 0]), None, "equal half bits: no pair");
    }

    #[test]
    fn a_bed_pair_is_its_horizontal_halves() {
        let mut w = World::new();
        w.set_block(0, 70, 0, BED);
        w.set_meta((0, 70, 0), crate::bed::foot_meta(Facing::East));
        w.set_block(1, 70, 0, BED);
        w.set_meta((1, 70, 0), crate::bed::head_meta(Facing::East));
        assert_eq!(companion(&w, [0, 70, 0]), Some([1, 70, 0]), "the foot's head");
        assert_eq!(companion(&w, [1, 70, 0]), Some([0, 70, 0]), "the head's foot");
        // A bed beside it pointing the other way, or a single bed, is no pair.
        w.set_meta((1, 70, 0), crate::bed::head_meta(Facing::West));
        assert_eq!(companion(&w, [0, 70, 0]), None);
        w.set_meta((1, 70, 0), 0);
        assert_eq!(companion(&w, [0, 70, 0]), None);
        assert_eq!(companion(&w, [1, 70, 0]), None, "a single bed has no other half");
        w.set_block(1, 70, 0, STONE);
        assert_eq!(companion(&w, [0, 70, 0]), None, "a lone foot breaks alone");
    }

    #[test]
    fn a_broken_half_still_finds_its_pair_from_what_stood_there() {
        let mut w = World::new();
        let foot = crate::bed::foot_meta(Facing::South);
        w.set_block(0, 70, 1, BED);
        w.set_meta((0, 70, 1), crate::bed::head_meta(Facing::South));
        w.set_block(0, 70, 0, AIR);
        assert_eq!(companion_of(&w, [0, 70, 0], BED, foot), Some([0, 70, 1]));
        assert!(is_two_cell(BED) && is_two_cell(OAK_DOOR) && !is_two_cell(STONE));
    }
}
