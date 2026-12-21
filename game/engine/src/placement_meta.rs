//! The meta a hand placement stamps on its block, hoisted out of the game
//! loop's place arm (C3d run 9) so a Strict client's typed `Edit` carries it
//! BEFORE anything is predicted, and the place arm writes the same value.
//! Pure: the placed block, clicked face, look and (for a furnace) placer position. The
//! order is the place arm's: a shaped block's orientation, then a piston's,
//! dispenser's or dropper's look facing, then a directional power device's
//! axis facing (a cable or a signal input keeps what came before).
use crate::block::{self, BlockId};

/// The meta placing `placed` on `face` while looking along `fwd` stamps;
/// `None` when it stamps none (the cell keeps the meta it had, as
/// `World::set_block` leaves it).
pub fn placement_meta(placed: BlockId, face: [i32; 3], fwd: glam::Vec3) -> Option<u8> {
    let mut stamped = None;
    // Living world S6 (review SF1) — a Commons Shelf's byte is the authority's
    // (fill and looted), so a new shelf starts at 0 whatever the cell held
    // (`World::set_block` leaves the old meta: flowing water's aux, a broken
    // stair's facing).
    if placed == block::COMMONS_SHELF {
        stamped = Some(0);
    }
    // Off-hand slice 4 — a lantern hangs when the click was on the underside of a
    // block (`lantern::placement_meta`), and stands on any other face.
    if placed == block::LANTERN {
        stamped = Some(crate::lantern::placement_meta(face));
    }
    // pt1124 review 11 — a torch records the face it was placed against, so it
    // drops when that block goes (`support::torch_meta`); a face that is not one
    // of the six stamps 0 (the any-neighbour rule), never a stale byte.
    if placed == block::TORCH {
        stamped = Some(crate::support::torch_meta(face).unwrap_or(0));
    }
    // Playtest 12-01 (owner) — a ladder records the wall it was placed on
    // (`support::ladder_meta`), drawn against it and dropped when it goes; a
    // top or bottom face, which `ladder_refusal` refuses, stamps 0 (no wall),
    // never a stale byte.
    if placed == block::LADDER {
        stamped = Some(crate::support::ladder_meta(face).unwrap_or(0));
    }
    // A beam extends along the clicked normal. Write zero on either
    // horizontal surface, including when replacing a previous orientation.
    if block::is_any_log_block(placed) {
        use crate::meta::LogAxis;
        let axis = match face {
            [-1 | 1, 0, 0] => LogAxis::X,
            [0, 0, -1 | 1] => LogAxis::Z,
            _ => LogAxis::Y,
        };
        return Some(axis.meta());
    }
    // F1 — shaped-block orientation (slab half / stair facing) from the
    // clicked face + camera, so it renders + collides correctly.
    if crate::block_shape::is_shaped(placed) {
        let m = match crate::block_shape::shape_of(placed) {
            // A hand-placed snow layer starts at one
            // thin layer (AUX 0 = 1/8 block).
            crate::block_shape::BlockShape::SnowLayer => 0,
            crate::block_shape::BlockShape::Slab => {
                let f = crate::block_shape::slab_placement_facing(
                    face, 0.5,
                );
                crate::meta::with_facing(0, f)
            }
            crate::block_shape::BlockShape::Stairs => {
                let (f, top) = crate::block_shape::stairs_placement(
                    fwd.x, fwd.z, face,
                );
                let base = crate::meta::with_facing(0, f);
                if top {
                    crate::meta::with_state(base, 1)
                } else {
                    base
                }
            }
            crate::block_shape::BlockShape::FenceGate => {
                // Faces the player's axis; placed closed.
                let f = crate::block_shape::facing_from_forward(
                    fwd.x, fwd.z,
                );
                crate::meta::with_facing(0, f)
            }
            crate::block_shape::BlockShape::Trapdoor => {
                // Hinges to the wall the player faces; a
                // click on a block's underside mounts it
                // at the ceiling (state bit 1).
                let f = crate::block_shape::facing_from_forward(
                    fwd.x, fwd.z,
                );
                let base = crate::meta::with_facing(0, f);
                if matches!(face, [0, -1, 0]) {
                    crate::meta::with_state(base, 0b10)
                } else {
                    base
                }
            }
            // Connecting shapes derive their
            // geometry from live neighbours, so
            // they store no orientation meta.
            crate::block_shape::BlockShape::Pane
            | crate::block_shape::BlockShape::Fence
            | crate::block_shape::BlockShape::Wall => 0,
            crate::block_shape::BlockShape::Door => {
                // Bottom half: faces the player,
                // left hinge, closed. The top half
                // is placed by the door block below.
                let f = crate::block_shape::facing_from_forward(
                    fwd.x, fwd.z,
                );
                crate::meta::with_facing(0, f)
            }
            // Buttons + levers mount on the face
            // the player clicked (protrude along
            // its outward normal); placed off.
            crate::block_shape::BlockShape::Button
            | crate::block_shape::BlockShape::Lever => {
                let f = crate::block_shape::facing_from_face_normal(
                    face,
                );
                crate::meta::with_facing(0, f)
            }
            // Pressure plates always lie on the floor.
            crate::block_shape::BlockShape::PressurePlate => 0,
            // Sign board faces across the player's
            // view so the text reads toward them.
            crate::block_shape::BlockShape::Sign => {
                let f = crate::block_shape::facing_from_forward(
                    fwd.x, fwd.z,
                );
                crate::meta::with_facing(0, f)
            }
            // Item frame mounts on the clicked wall.
            crate::block_shape::BlockShape::ItemFrame => {
                let f = crate::block_shape::facing_from_face_normal(
                    face,
                );
                crate::meta::with_facing(0, f)
            }
            // Playtest 12-01 (P3) — the clicked cell is a bed's FOOT, pointing the
            // way the player looks; the head goes one cell that way (`bed`).
            crate::block_shape::BlockShape::Bed => {
                crate::bed::foot_meta(crate::block_shape::facing_from_forward(fwd.x, fwd.z))
            }
            // The Wind Turbine faces the way the player looks: the power
            // device stamp below writes it.
            crate::block_shape::BlockShape::Turbine
            | crate::block_shape::BlockShape::FullCube => 0,
        };
        stamped = Some(m);
    }
    // A furnace opens towards the builder. Use the opposite of their look
    // when directly above or below the centre (see placement_meta_in).
    if matches!(placed, block::FURNACE | block::FURNACE_LIT) {
        stamped = Some(crate::block_shape::facing_from_forward(fwd.x, fwd.z).opposite().to_bits());
    }
    // P11 — a piston is a plain FullCube, but it must remember which way to
    // push (pitch included, so up/down pistons work); a dispenser or dropper
    // takes the same facing stamp.
    if crate::piston::is_piston(placed) || placed == block::DISPENSER || placed == block::DROPPER {
        stamped = Some(crate::meta::with_facing(0, crate::piston::facing_from_look(fwd.x, fwd.y, fwd.z)));
    }
    // Spec 48 — a directional power device faces the player's dominant
    // horizontal axis. Wave 2c — an input device (button/lever/plate) keeps
    // its clicked-face facing above.
    if block::is_power_block(placed) && !block::is_cable(placed) && !crate::block_shape::is_signal_input(placed) {
        stamped = Some(crate::meta::with_facing(0, device_facing(fwd)));
    }
    stamped
}

/// [`placement_meta`] for a placement into `cell` of `world`, the one call both
/// the place arm and a Strict client's typed `Edit` make, so the byte stamped
/// and the byte sent agree. pt1124 review 11 — a torch put against a block that
/// holds nothing (a flower, another torch: the block at `cell - face`) records
/// no face and keeps the any-neighbour rule (meta 0).
pub fn placement_meta_in(
    world: &crate::world::World,
    registry: &block::BlockRegistry,
    placed: BlockId,
    cell: [i32; 3],
    face: [i32; 3],
    fwd: glam::Vec3,
    placer: glam::Vec3,
) -> Option<u8> {
    // A glancing click can be on a different axis from the player. Choose
    // the nearest side from the cell centre once, before prediction.
    if matches!(placed, block::FURNACE | block::FURNACE_LIT) {
        let dx = placer.x - (cell[0] as f32 + 0.5);
        let dz = placer.z - (cell[2] as f32 + 0.5);
        if dx != 0.0 || dz != 0.0 {
            return Some(crate::block_shape::facing_from_forward(dx, dz).to_bits());
        }
    }
    if placed == block::TORCH && !registry.is_solid(world.get_block(cell[0] - face[0], cell[1] - face[1], cell[2] - face[2])) {
        return Some(0);
    }
    placement_meta(placed, face, fwd)
}

/// The toast a refused ladder placement shows.
pub const LADDER_NEEDS_A_WALL: &str = "A ladder goes on the side of a solid block.";

/// Playtest 12-01 (owner) — why a ladder may not go into `cell` from a click
/// on `face` (the clicked face's outward normal: the clicked block is at
/// `cell - face`), or `None` when it may: only on the side of a solid block,
/// never a floor, a ceiling, air or a non-solid block. Judged before the item
/// is taken; the authority's support pass drops one whose wall is gone.
pub fn ladder_refusal(world: &crate::world::World, registry: &block::BlockRegistry, cell: [i32; 3], face: [i32; 3]) -> Option<&'static str> {
    let on_a_side = crate::support::ladder_meta(face).is_some();
    let wall = world.get_block(cell[0] - face[0], cell[1] - face[1], cell[2] - face[2]);
    (!on_a_side || !registry.is_solid(wall)).then_some(LADDER_NEEDS_A_WALL)
}

/// A directional power device's facing: the dominant horizontal axis of `fwd`.
pub fn device_facing(fwd: glam::Vec3) -> crate::meta::Facing {
    if fwd.x.abs() > fwd.z.abs() {
        if fwd.x > 0.0 { crate::meta::Facing::East } else { crate::meta::Facing::West }
    } else if fwd.z > 0.0 {
        crate::meta::Facing::South
    } else {
        crate::meta::Facing::North
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Playtest 12-01 (P3) — a bed's clicked cell is its FOOT, pointing the way
    /// the player looks (the head goes one cell further that way), whatever face
    /// was clicked; the triage's failing test.
    #[test]
    fn a_bed_faces_the_way_the_player_looks() {
        use crate::meta::Facing;
        assert_eq!(placement_meta(block::BED, [0, 1, 0], glam::Vec3::X), Some(crate::bed::foot_meta(Facing::East)));
        assert_eq!(placement_meta(block::BED, [0, 1, 0], glam::Vec3::NEG_Z), Some(crate::bed::foot_meta(Facing::North)));
        assert_eq!(placement_meta(block::BED, [1, 0, 0], glam::Vec3::new(-0.2, -0.6, 0.9)), Some(crate::bed::foot_meta(Facing::South)));
        assert_eq!(placement_meta(block::BED, [0, 1, 0], glam::Vec3::NEG_X), Some(crate::bed::foot_meta(Facing::West)));
    }

    #[test]
    fn plain_blocks_stamp_nothing_and_directional_blocks_face_the_look() {
        let north = glam::Vec3::new(0.0, 0.0, -1.0);
        assert_eq!(placement_meta(block::COBBLESTONE, [0, 1, 0], north), None, "a full cube keeps the cell's meta");
        assert_eq!(placement_meta(block::COMMONS_SHELF, [0, 1, 0], north), Some(0), "a new shelf starts with a clean byte");
        let piston = placement_meta(block::DISPENSER, [0, 1, 0], glam::Vec3::new(0.0, -1.0, 0.0));
        assert_eq!(piston, Some(crate::meta::with_facing(0, crate::piston::facing_from_look(0.0, -1.0, 0.0))), "a dispenser faces the look, pitch included");
        assert_eq!(device_facing(glam::Vec3::new(1.0, 0.0, 0.2)), crate::meta::Facing::East);
        assert_eq!(device_facing(north), crate::meta::Facing::North);
    }

    #[test]
    fn a_lantern_hangs_when_placed_under_a_block_and_stands_on_top_of_one() {
        let north = glam::Vec3::new(0.0, 0.0, -1.0);
        let hung = placement_meta(block::LANTERN, [0, -1, 0], north).expect("a lantern always stamps its meta");
        assert!(crate::lantern::is_hanging(hung), "clicking the underside of a block hangs it");
        for face in [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]] {
            let m = placement_meta(block::LANTERN, face, north).expect("stamps");
            assert!(!crate::lantern::is_hanging(m), "face {face:?} stands it");
        }
        // It stamps over whatever the cell held: a cell that was a hanging lantern's
        // is not still hanging for a lantern placed on top of a block.
        assert_eq!(placement_meta(block::LANTERN, [0, 1, 0], north), Some(0));
        // Review 11 — a torch records the face it was placed against: on a floor
        // (clicked the top face) it hangs on the cell below, on a wall on that wall.
        let on_floor = placement_meta(block::TORCH, [0, 1, 0], north).expect("a torch always stamps");
        assert_eq!(crate::support::torch_support_dir(on_floor), Some((0, -1, 0)));
        let on_wall = placement_meta(block::TORCH, [1, 0, 0], north).expect("stamps");
        assert_eq!(crate::support::torch_support_dir(on_wall), Some((-1, 0, 0)));
        assert_eq!(crate::support::torch_support_dir(0), None, "a torch from before records nothing");
        // Against a block that holds nothing, no face is recorded.
        let reg = block::BlockRegistry::new();
        let mut w = crate::world::World::new();
        w.set_block(0, 64, 0, block::STONE);
        let solid = placement_meta_in(&w, &reg, block::TORCH, [0, 65, 0], [0, 1, 0], north, glam::Vec3::ZERO).unwrap();
        assert_eq!(crate::support::torch_support_dir(solid), Some((0, -1, 0)));
        w.set_block(0, 64, 0, block::TORCH);
        assert_eq!(placement_meta_in(&w, &reg, block::TORCH, [0, 65, 0], [0, 1, 0], north, glam::Vec3::ZERO), Some(0));
    }

    /// Playtest 12-01 (owner): a ladder fixes to the wall it was placed on,
    /// the block behind the clicked side face, and holds by it. A ladder from
    /// before (meta 0: world-gen, a save) records no wall and holds on its own.
    #[test]
    fn a_ladder_takes_the_wall_it_was_placed_on() {
        let reg = block::BlockRegistry::new();
        let north = glam::Vec3::new(0.0, 0.0, -1.0);
        for (face, wall) in [([1, 0, 0], (-1, 0, 0)), ([-1, 0, 0], (1, 0, 0)), ([0, 0, 1], (0, 0, -1)), ([0, 0, -1], (0, 0, 1))] {
            let m = placement_meta(block::LADDER, face, north).expect("a ladder always stamps");
            assert_eq!(reg.attachment(block::LADDER, m), Some(block::Attachment::Toward(wall)), "clicked face {face:?}");
        }
        assert_eq!(reg.attachment(block::LADDER, 0), None, "a ladder from before holds on its own");
    }

    /// Playtest 12-01 (owner): a ladder goes only on the side of a solid block:
    /// not on a floor or a ceiling, not on air, not on a non-solid block.
    #[test]
    fn a_ladder_is_refused_on_a_floor_a_ceiling_air_or_a_non_solid_face() {
        let reg = block::BlockRegistry::new();
        let mut w = crate::world::World::new();
        w.set_block(0, 64, 0, block::STONE);
        w.set_block(5, 64, 0, block::LADDER);
        assert_eq!(ladder_refusal(&w, &reg, [1, 64, 0], [1, 0, 0]), None, "the side of stone takes a ladder");
        assert_eq!(ladder_refusal(&w, &reg, [0, 64, 1], [0, 0, 1]), None, "any side");
        assert!(ladder_refusal(&w, &reg, [0, 65, 0], [0, 1, 0]).is_some(), "not on top of a block");
        assert!(ladder_refusal(&w, &reg, [0, 63, 0], [0, -1, 0]).is_some(), "not under one");
        assert!(ladder_refusal(&w, &reg, [3, 64, 0], [1, 0, 0]).is_some(), "not against air");
        assert!(ladder_refusal(&w, &reg, [6, 64, 0], [1, 0, 0]).is_some(), "not against a non-solid block (a ladder)");
    }
}
