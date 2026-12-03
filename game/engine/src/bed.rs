//! Playtest 12-01 (owner, "Two-block bed") — the bed is two cells: a FOOT
//! where the player clicked and a HEAD one cell further the way they looked,
//! so the pillow points away from them (Spec 05 §6.4, Spec 02 meta table).
//!
//! Both halves are block [`crate::block::BED`]; the meta byte says which half
//! and which way the bed points (no new block id, no save field):
//!
//! ```text
//!   facing (bits 0..2) — N/S/W/E: the direction from the foot to the head.
//!   state bit 0 (0b0000_1000) — set on the FOOT, clear on the HEAD.
//! ```
//!
//! A bed whose facing is Down or Up is a **single** (part-less) bed: every bed
//! placed before the two-cell bed (its meta is 0), and every BED written
//! without meta (worldedit, a Plan build, a village). It keeps its old look
//! (a full cube), sleeps and drops one bed; nothing is migrated.
//!
//! The other half of a bed is found by [`crate::two_cell::companion`], the
//! one rule doors use too.

use crate::block::{self, BlockId};
use crate::meta::{self, Facing};
use crate::world::World;

/// The meta `state` value that marks the FOOT half.
const FOOT_STATE: u8 = 1;

/// Which part of a bed a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedPart {
    /// A part-less bed (vertical facing, e.g. meta 0): one full-cube cell.
    Single,
    /// The pillow end, pointing `Facing` (away from the foot).
    Head(Facing),
    /// The end the player clicked; its head is one cell toward `Facing`.
    Foot(Facing),
}

/// The part a bed cell's meta `m` names.
pub fn part(m: u8) -> BedPart {
    let f = meta::facing(m);
    if matches!(f, Facing::Down | Facing::Up) {
        return BedPart::Single;
    }
    if meta::state(m) & FOOT_STATE != 0 { BedPart::Foot(f) } else { BedPart::Head(f) }
}

/// The meta of a foot half pointing `f` (horizontal).
pub fn foot_meta(f: Facing) -> u8 {
    meta::with_state(meta::with_facing(0, f), FOOT_STATE)
}

/// The meta of a head half pointing `f` (horizontal).
pub fn head_meta(f: Facing) -> u8 {
    meta::with_facing(0, f)
}

/// The cell the other half of a bed cell at `cell` with meta `m` stands in,
/// `None` for a single bed or past `i32`'s range.
pub fn other_half(cell: [i32; 3], m: u8) -> Option<[i32; 3]> {
    let (f, sign) = match part(m) {
        BedPart::Single => return None,
        BedPart::Foot(f) => (f, 1),
        BedPart::Head(f) => (f, -1),
    };
    let (dx, _, dz) = f.offset();
    Some([cell[0].checked_add(dx * sign)?, cell[1], cell[2].checked_add(dz * sign)?])
}

/// Is the bed cell with meta `b` the matching other half of one with meta
/// `a`? Same facing, opposite part.
pub fn halves_match(a: u8, b: u8) -> bool {
    match (part(a), part(b)) {
        (BedPart::Foot(fa), BedPart::Head(fb)) | (BedPart::Head(fa), BedPart::Foot(fb)) => fa == fb,
        _ => false,
    }
}

/// Is `m` the meta of a two-cell bed's foot (what a placement writes into the
/// clicked cell)? Its head, if so.
pub fn placed_head(foot: [i32; 3], m: u8) -> Option<[i32; 3]> {
    matches!(part(m), BedPart::Foot(_)).then(|| other_half(foot, m)).flatten()
}

/// The toast a refused bed placement shows.
pub const NO_ROOM_TOAST: &str = "No room for the bed: it needs two free blocks side by side on solid ground.";

/// Why a bed may not be placed with its foot in `foot` pointing `f`, or
/// `None` when it may: the head cell (one step toward `f`) must be AIR, and
/// both cells must stand on a solid block. Judged before the bed is taken, by
/// every seat and by the server for a joiner (with its own world).
pub fn placement_refusal(world: &World, registry: &block::BlockRegistry, foot: [i32; 3], f: Facing) -> Option<&'static str> {
    let Some(head) = other_half(foot, foot_meta(f)) else { return Some(NO_ROOM_TOAST) };
    let supported = |c: [i32; 3]| c[1].checked_sub(1).is_some_and(|y| registry.is_solid(world.get_block(c[0], y, c[2])));
    let fits = (0..crate::world::WORLD_HEIGHT).contains(&head[1])
        && world.get_block(head[0], head[1], head[2]) == block::AIR
        && supported(foot)
        && supported(head);
    (!fits).then_some(NO_ROOM_TOAST)
}

/// Is `id` a bed block (both halves and the single bed)?
pub fn is_bed(id: BlockId) -> bool {
    id == block::BED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legacy_bed_is_a_single_bed() {
        assert_eq!(part(0), BedPart::Single, "every bed placed before the two-cell bed");
        assert_eq!(part(meta::with_facing(0, Facing::Up)), BedPart::Single);
        assert_eq!(other_half([0, 70, 0], 0), None);
    }

    #[test]
    fn foot_and_head_metas_round_trip_and_differ() {
        for f in [Facing::North, Facing::South, Facing::West, Facing::East] {
            assert_eq!(part(foot_meta(f)), BedPart::Foot(f));
            assert_eq!(part(head_meta(f)), BedPart::Head(f));
            assert_ne!(foot_meta(f), head_meta(f));
            assert!(halves_match(foot_meta(f), head_meta(f)));
            assert!(halves_match(head_meta(f), foot_meta(f)));
            assert!(!halves_match(foot_meta(f), foot_meta(f)), "two feet are no pair");
            assert!(!halves_match(foot_meta(f), head_meta(f.opposite())), "a head the other way is no pair");
            assert!(!halves_match(0, head_meta(f)), "a single bed has no half");
        }
    }

    #[test]
    fn the_head_is_one_step_the_way_the_bed_points() {
        let foot = [10, 70, 10];
        assert_eq!(placed_head(foot, foot_meta(Facing::North)), Some([10, 70, 9]));
        assert_eq!(placed_head(foot, foot_meta(Facing::South)), Some([10, 70, 11]));
        assert_eq!(placed_head(foot, foot_meta(Facing::West)), Some([9, 70, 10]));
        assert_eq!(placed_head(foot, foot_meta(Facing::East)), Some([11, 70, 10]));
        assert_eq!(placed_head(foot, head_meta(Facing::East)), None, "a head places no second half");
        assert_eq!(other_half([11, 70, 10], head_meta(Facing::East)), Some(foot), "and back from the head");
        assert_eq!(other_half([i32::MAX, 70, 0], foot_meta(Facing::East)), None, "checked arithmetic");
    }

    #[test]
    fn a_bed_needs_a_free_supported_second_cell() {
        let reg = block::BlockRegistry::new();
        let mut w = World::new();
        for x in 0..4 {
            w.set_block(x, 69, 0, block::STONE);
        }
        assert_eq!(placement_refusal(&w, &reg, [1, 70, 0], Facing::East), None, "room and floor");
        w.set_block(2, 70, 0, block::STONE);
        assert_eq!(placement_refusal(&w, &reg, [1, 70, 0], Facing::East), Some(NO_ROOM_TOAST), "the head cell is taken");
        w.set_block(2, 70, 0, block::AIR);
        w.set_block(2, 69, 0, block::AIR);
        assert_eq!(placement_refusal(&w, &reg, [1, 70, 0], Facing::East), Some(NO_ROOM_TOAST), "the head would float");
        assert_eq!(placement_refusal(&w, &reg, [1, 70, 0], Facing::West), None, "the other way has room");
        assert_eq!(placement_refusal(&w, &reg, [1, 70, 1], Facing::West), Some(NO_ROOM_TOAST), "the foot would float");
    }
}
