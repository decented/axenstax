//! The Railway Station: a ready-made Plan for a working Gate Arch (spec B §5.8). Built from it, the station
//! is what `gates::layout_of` asks for, in any of the four turns a Plan can be placed in: the Gate Arch
//! keystone, two clear cells under it, the buffer (a TRACK terminus) on the stone deck, full stone posts
//! either side from the buffer up to the keystone, sixteen straight level run-up cells, and the Signal Lamp
//! beside the last of them. Round that sits a small country station: the arch as its front door (two stone
//! towers with a hood and lanterns, open behind so the keystone and its two clear cells are seen), the line on a
//! gravel ballast bed and open to view (lamp posts, no fence), a raised platform with a stone edge, plank
//! boards and steps up at the far end, and a waiting room with windows, a door and a desk lamp under one
//! pitched roof that runs on over the platform as its canopy, with a chimney.
//!
//! It is one of the Plans every client resolves without a stored body (`plan_store::builtin_plans`), so its
//! awarded form is a shipped Plan a plaque may keep, as Satoshi's Starter Hut is. A Plan carries each cell's
//! block state (`plan_meta`), so the station uses real stairs (benches with their backs to the wall, a stepped
//! pitched roof, steps up to the platform) and a door on the waiting room, and they all turn with the Plan.
//! The door is its bottom half: the build writes the top half with it, as a hand does, for one door.
//!
//! A seat draws it at a Drafting Table for 1 Blueprint Paper (`drafting::draw_ready_made`). Building it costs
//! what building it by hand costs: every cell is the real block, the Gate Arch and the Signal Lamp included.

use std::collections::BTreeMap;

use crate::block::{self, BlockId};
use crate::building_variants::{id_of, VShape};
use crate::meta::{self, Facing};
use crate::plan::{CapturedCell, PlanData};

/// The Plan's name, as the bag and the Drafting Table show it.
pub const RAILWAY_STATION: &str = "Railway Station";
/// One line under the name at the Drafting Table.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the Drafting Table window is native only
pub const RAILWAY_STATION_LINE: &str =
    "A station with a working Gate Arch and its run-up. You still need a friend at the other end of the line.";

/// Across the track (x), along it (z) and up (y), in cells.
pub const WIDTH: u8 = 8;
pub const DEPTH: u8 = 20;
pub const HEIGHT: u8 = 10;

/// The track's column across the Plan, and the buffer's row along it.
const TRACK_X: u8 = 1;
const BUFFER_Z: u8 = 1;
/// The deck is row 0; the track, the platform and the posts' feet stand on row 1.
const TRACK_Y: u8 = 1;
/// The keystone, in Plan cells (before any turn).
pub const KEYSTONE: (u8, u8, u8) = (TRACK_X, TRACK_Y + crate::gates::KEYSTONE_ABOVE_BUFFER as u8, BUFFER_Z);
/// The last run-up cell, beside the Signal Lamp.
const LAMP_Z: u8 = BUFFER_Z + crate::gates::RUN_UP_CELLS as u8;

fn spruce(shape: VShape) -> BlockId {
    id_of(2, shape).expect("spruce has slabs, stairs and doors")
}

/// A stair's state: its tall back toward `back` (the way it climbs), right way up.
fn stair(back: Facing) -> u8 {
    meta::with_facing(0, back)
}

/// The waiting room door's bottom half, in Plan cells (before any turn).
pub const DOOR: (u8, u8, u8) = (4, 2, 8);

/// The station's cells, in build order (`plan::order_cells_for_build` sorts by layer anyway).
pub fn station_cells() -> Vec<CapturedCell> {
    let spruce_slab = spruce(VShape::Slab);
    let spruce_stairs = spruce(VShape::Stairs);
    let mut grid: BTreeMap<(u8, u8, u8), (BlockId, u8)> = BTreeMap::new();
    let mut put_state = |x: u8, y: u8, z: u8, b: BlockId, m: u8| {
        grid.insert((y, x, z), (b, m));
    };
    macro_rules! put {
        ($x:expr, $y:expr, $z:expr, $b:expr) => {
            put_state($x, $y, $z, $b, 0)
        };
    }

    // The deck: cobblestone under everything, and a gravel ballast bed under the line from behind the arch to
    // the far end, so the track reads against it.
    for x in 0..WIDTH {
        for z in 0..DEPTH {
            put!(x, 0, z, if x == TRACK_X && z <= LAMP_Z + 1 { block::GRAVEL } else { block::COBBLESTONE });
        }
    }

    // The track: the buffer under the keystone, then the run-up to the lamp. Nothing else is track.
    for z in BUFFER_Z..=LAMP_Z {
        put!(TRACK_X, TRACK_Y, z, crate::rail::TRACK);
    }

    // The arch, the station's front door: two stone piers two cells deep either side of the buffer (full
    // blocks from the buffer up to the keystone, as `layout_of` needs), rising one above it into towers, the
    // Gate Arch keystone set in their face with stone behind it, and nothing else behind the opening, so the
    // keystone and the two clear cells under it are seen from the approach and from the platform. A stone hood
    // over the opening, a slab between the towers, and a lantern on a wall cap on each. On the platform side a
    // lower buttress, stepped down with stairs.
    for z in 0..=BUFFER_Z {
        for y in 1..=6 {
            put!(0, y, z, block::STONE);
            put!(2, y, z, block::STONE);
        }
        put!(1, 5, z, block::STONE);
        put!(1, 6, z, block::STONE_SLAB);
        for y in 1..=3 {
            put!(3, y, z, block::STONE);
        }
        put_state(3, 4, z, block::STONE_STAIRS, stair(Facing::West));
    }
    put!(1, 4, 0, block::STONE);
    put!(KEYSTONE.0, KEYSTONE.1, KEYSTONE.2, block::GATE_ARCH);
    for x in 0..=2 {
        put_state(x, 5, BUFFER_Z + 1, block::STONE_STAIRS, stair(Facing::North));
    }
    for x in [0, 2] {
        put!(x, 7, BUFFER_Z, block::COBBLESTONE_WALL);
        put!(x, 8, BUFFER_Z, block::LANTERN);
    }
    // Lamps either side of the arch at eye height: on the deck beside the line, and on the platform.
    put!(0, 1, BUFFER_Z + 1, block::COBBLESTONE_WALL);
    put!(0, 2, BUFFER_Z + 1, block::LANTERN);
    put!(3, 2, BUFFER_Z + 1, block::COBBLESTONE_WALL);
    put!(3, 3, BUFFER_Z + 1, block::LANTERN);

    // The lineside, open to view: two lamp posts, then the Signal Lamp under a slab hood beside the last
    // run-up cell (on the deck, at track level), and a lamp post behind it.
    for z in [7, 12] {
        put!(0, 1, z, block::FENCE_POST);
        put!(0, 2, z, block::FENCE_POST);
        put!(0, 3, z, block::LANTERN);
    }
    put!(0, TRACK_Y, LAMP_Z, block::SIGNAL_LAMP);
    put!(0, 2, LAMP_Z, block::STONE_SLAB);
    put!(0, 1, LAMP_Z + 1, block::FENCE_POST);
    put!(0, 2, LAMP_Z + 1, block::FENCE_POST);
    put!(0, 3, LAMP_Z + 1, block::LANTERN);

    // The platform: a stone edge by the track and plank boards, one block above the deck, from the arch to the
    // far end.
    for z in 2..=18 {
        put!(2, 1, z, block::STONE);
        put!(3, 1, z, block::OAK_PLANKS);
        put!(4, 1, z, block::OAK_PLANKS);
    }
    // Steps up from the deck at the far end, climbing north onto the platform.
    for x in 2..=4 {
        put_state(x, 1, 19, block::STONE_STAIRS, stair(Facing::North));
    }
    // Benches (stairs with their backs to the east, facing the track) and a lamp at the far end.
    for z in [4, 15, 16] {
        put_state(4, 2, z, spruce_stairs, stair(Facing::East));
    }
    put!(4, 2, 18, block::COBBLESTONE_WALL);
    put!(4, 3, 18, block::LANTERN);

    // The waiting room (x 4 to 7, z 5 to 12): a plank floor at platform level, a cobblestone course and plank
    // walls between spruce log corners, a door onto the platform, glass pane windows.
    for x in 4..=7 {
        for z in 5..=12 {
            put!(x, 1, z, block::OAK_PLANKS);
        }
    }
    for y in 2..=4 {
        for x in 4..=7 {
            for z in 5..=12 {
                let edge_x = x == 4 || x == 7;
                let edge_z = z == 5 || z == 12;
                if !(edge_x || edge_z) {
                    continue;
                }
                let b = if edge_x && edge_z {
                    block::SPRUCE_LOG
                } else if y == 2 {
                    block::COBBLESTONE
                } else {
                    block::OAK_PLANKS
                };
                put!(x, y, z, b);
            }
        }
    }
    for z in [6, 7, 10, 11] {
        put!(4, 3, z, block::GLASS_PANE);
    }
    for z in [7, 10] {
        put!(7, 3, z, block::GLASS_PANE);
    }
    for x in [5, 6] {
        put!(x, 3, 5, block::GLASS_PANE);
        put!(x, 3, 12, block::GLASS_PANE);
    }
    // Inside: benches along the back wall (their backs to it) and a ticket desk with a lamp.
    for z in [6, 7, 10, 11] {
        put_state(6, 2, z, spruce_stairs, stair(Facing::East));
    }
    put!(6, 2, 9, block::SPRUCE_PLANKS);
    put!(6, 3, 9, block::LANTERN);
    // The door onto the platform: its bottom half, closed, under the lintel. The build writes the top half.
    put_state(DOOR.0, DOOR.1 + 1, DOOR.2, block::AIR, 0);
    put_state(DOOR.0, DOOR.1, DOOR.2, spruce(VShape::Door), meta::with_facing(0, Facing::East));

    // One roof over the waiting room and the platform: spruce stairs pitched up from an eave over the track
    // (three clear cells over the rails under it) and from the room's back wall to a ridge capped with slabs,
    // overhanging the room at each end. A spruce beam on the room's front wall carries it, on spruce fence
    // posts where the room ends; the room has a plank ceiling; a chimney rises through the back slope.
    for z in 3..=13 {
        put_state(1, 5, z, spruce_stairs, stair(Facing::East));
        put_state(2, 6, z, spruce_stairs, stair(Facing::East));
        put_state(3, 7, z, spruce_stairs, stair(Facing::East));
        put!(4, 5, z, block::SPRUCE_PLANKS);
        put!(4, 6, z, block::SPRUCE_PLANKS);
        put!(4, 7, z, block::SPRUCE_PLANKS);
        put!(4, 8, z, spruce_slab);
        put_state(5, 7, z, spruce_stairs, stair(Facing::West));
        put_state(6, 6, z, spruce_stairs, stair(Facing::West));
        put_state(7, 5, z, spruce_stairs, stair(Facing::West));
    }
    for z in 5..=12 {
        put!(5, 5, z, block::OAK_PLANKS);
        put!(5, 6, z, block::OAK_PLANKS);
        put!(6, 5, z, block::OAK_PLANKS);
    }
    for z in [3, 13] {
        for y in 2..=4 {
            put!(4, y, z, block::SPRUCE_FENCE_POST);
        }
    }
    for y in 6..=9 {
        put!(6, y, 10, block::COBBLESTONE);
    }

    grid.into_iter().filter(|(_, (b, _))| *b != block::AIR).map(|((ry, rx, rz), (block_id, meta))| CapturedCell { rx, ry, rz, block_id, meta }).collect()
}

/// The Railway Station Plan, made in code as Satoshi's Starter Hut is (`PlanData::built_in_from_cells`).
/// Made once (the Plan store asks for its built-in Plans on every resolve).
pub fn railway_station_plan() -> PlanData {
    static STATION: std::sync::LazyLock<PlanData> = std::sync::LazyLock::new(|| {
        PlanData::built_in_from_cells(RAILWAY_STATION.to_string(), WIDTH, DEPTH, HEIGHT, station_cells())
    });
    STATION.clone()
}

/// Every Plan the Drafting Table offers ready-made, in the order it lists them.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the Drafting Table window is native only
pub fn ready_made() -> Vec<(PlanData, &'static str)> {
    vec![(railway_station_plan(), RAILWAY_STATION_LINE)]
}

#[cfg(test)]
#[path = "station_plan/tests.rs"]
mod tests;
