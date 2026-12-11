//! The Railway Station: a ready-made Plan for a working Gate Arch (spec B §5.8). Built from it, the station
//! is what `gates::layout_of` asks for, in any of the four turns a Plan can be placed in: the Gate Arch
//! keystone, two clear cells under it, the buffer (a TRACK terminus) on the stone deck, full stone posts
//! either side from the buffer up to the keystone, sixteen straight level run-up cells, and the Signal Lamp
//! beside the last of them. Round that sits a small country station: a raised platform with plank boards and
//! a stone edge, a canopy on posts, a waiting room with windows, a desk lamp and a pitched roof, a lineside
//! fence with lanterns, lanterns on the arch, and a lamp post by the signal.
//!
//! It is one of the Plans every client resolves without a stored body (`plan_store::builtin_plans`), so its
//! awarded form is a shipped Plan a plaque may keep, as Satoshi's Starter Hut is. A Plan carries block ids and
//! no state, so only blocks that look right with no facing are used: bottom slabs, connecting fences, walls
//! and panes, standing lanterns, upright logs. No stairs and no doors (the house has an open doorway).
//!
//! A seat draws it at a Drafting Table for 1 Blueprint Paper (`drafting::draw_ready_made`). Building it costs
//! what building it by hand costs: every cell is the real block, the Gate Arch and the Signal Lamp included.

use std::collections::BTreeMap;

use crate::block::{self, BlockId};
use crate::building_variants::{id_of, VShape};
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
pub const HEIGHT: u8 = 8;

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
    id_of(2, shape).expect("spruce has slabs")
}

/// The station's cells, in build order (`plan::order_cells_for_build` sorts by layer anyway).
pub fn station_cells() -> Vec<CapturedCell> {
    let spruce_slab = spruce(VShape::Slab);
    let mut grid: BTreeMap<(u8, u8, u8), BlockId> = BTreeMap::new();
    let mut put = |x: u8, y: u8, z: u8, b: BlockId| {
        grid.insert((y, x, z), b);
    };

    // The deck: cobblestone under everything.
    for x in 0..WIDTH {
        for z in 0..DEPTH {
            put(x, 0, z, block::COBBLESTONE);
        }
    }

    // The track: the buffer under the keystone, then the run-up to the lamp. Nothing else is track.
    for z in BUFFER_Z..=LAMP_Z {
        put(TRACK_X, TRACK_Y, z, crate::rail::TRACK);
    }

    // The end wall behind the arch, capped with slabs.
    for x in 0..=3 {
        for y in 1..=4 {
            put(x, y, 0, block::COBBLESTONE);
        }
        put(x, 5, 0, block::STONE_SLAB);
    }
    // The arch: stone posts either side of the buffer up to the keystone (full blocks, as `layout_of` needs),
    // a stone pier on the platform side, the keystone, a slab cornice, and a lantern on a wall cap over each post.
    for y in 1..=4 {
        put(0, y, BUFFER_Z, block::STONE);
        put(2, y, BUFFER_Z, block::STONE);
        put(3, y, BUFFER_Z, block::STONE);
    }
    put(KEYSTONE.0, KEYSTONE.1, KEYSTONE.2, block::GATE_ARCH);
    put(1, 5, BUFFER_Z, block::STONE_SLAB);
    put(3, 5, BUFFER_Z, block::STONE_SLAB);
    for x in [0, 2] {
        put(x, 5, BUFFER_Z, block::COBBLESTONE_WALL);
        put(x, 6, BUFFER_Z, block::LANTERN);
    }

    // The lineside: a fence with lanterns, a gap, then the Signal Lamp under a slab hood beside the last
    // run-up cell (on the deck, at track level), and a lamp post behind it.
    for z in 3..=15 {
        put(0, 1, z, block::FENCE_POST);
    }
    for z in [4, 8, 12] {
        put(0, 2, z, block::LANTERN);
    }
    put(0, TRACK_Y, LAMP_Z, block::SIGNAL_LAMP);
    put(0, 2, LAMP_Z, block::STONE_SLAB);
    put(0, 1, LAMP_Z + 1, block::FENCE_POST);
    put(0, 2, LAMP_Z + 1, block::FENCE_POST);
    put(0, 3, LAMP_Z + 1, block::LANTERN);

    // The platform: a stone edge by the track and plank boards, one block above the deck, from the arch to the
    // far end, with a slab step down at the end.
    for z in 2..=18 {
        put(2, 1, z, block::STONE);
        put(3, 1, z, block::OAK_PLANKS);
        put(4, 1, z, block::OAK_PLANKS);
    }
    for x in 2..=4 {
        put(x, 1, 19, block::STONE_SLAB);
    }
    // Benches and a lamp at the far end.
    for z in [3, 15, 16] {
        put(4, 2, z, spruce_slab);
    }
    put(4, 2, 18, block::COBBLESTONE_WALL);
    put(4, 3, 18, block::LANTERN);

    // The canopy: spruce on two spruce fence posts and the waiting room's wall, its edge a slab over the
    // track (three clear cells over the rails under it).
    for z in 2..=13 {
        put(1, 5, z, spruce_slab);
        for x in 2..=4 {
            put(x, 5, z, block::SPRUCE_PLANKS);
        }
    }
    for z in [2, 13] {
        for y in 2..=4 {
            put(4, y, z, block::SPRUCE_FENCE_POST);
        }
    }

    // The waiting room (x 4 to 7, z 5 to 12): a plank floor at platform level, a cobblestone course and plank
    // walls between spruce log corners, an open doorway onto the platform, glass pane windows.
    for x in 4..=7 {
        for z in 5..=12 {
            put(x, 1, z, block::OAK_PLANKS);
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
                put(x, y, z, b);
            }
        }
    }
    for z in [6, 7, 10, 11] {
        put(4, 3, z, block::GLASS_PANE);
    }
    for z in [7, 10] {
        put(7, 3, z, block::GLASS_PANE);
    }
    for x in [5, 6] {
        put(x, 3, 5, block::GLASS_PANE);
        put(x, 3, 12, block::GLASS_PANE);
    }
    // Inside: benches along the back wall and a ticket desk with a lamp.
    for z in [6, 7, 10, 11] {
        put(6, 2, z, spruce_slab);
    }
    put(6, 2, 9, block::SPRUCE_PLANKS);
    put(6, 3, 9, block::LANTERN);
    // The roof: pitched across, over-hanging each end by one, and a chimney.
    for z in 4..=13 {
        for x in 4..=7 {
            put(x, 5, z, block::SPRUCE_PLANKS);
        }
        put(4, 6, z, spruce_slab);
        put(5, 6, z, block::SPRUCE_PLANKS);
        put(6, 6, z, block::SPRUCE_PLANKS);
        put(7, 6, z, spruce_slab);
        put(5, 7, z, spruce_slab);
        put(6, 7, z, spruce_slab);
    }
    put(7, 6, 11, block::COBBLESTONE);
    put(7, 7, 11, block::COBBLESTONE);
    // The doorway onto the platform: two cells open, the lintel stays.
    for y in [2, 3] {
        grid.remove(&(y, 4, 8));
    }

    grid.into_iter().map(|((ry, rx, rz), block_id)| CapturedCell { rx, ry, rz, block_id }).collect()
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
