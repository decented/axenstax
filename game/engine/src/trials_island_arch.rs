//! The Trials island's doorways (part of `trials_island_layout`): each
//! district builds its arches its own way round the same clear opening (three
//! wide, four high), so a district reads from across the island. Pure.
//!
//! In a plot's own frame (`u` along the row, `v` back from the walkway), the
//! plinth is `u` 0..=4 by `v` 1..=3, the pillars stand at `u` 0 and 4 on
//! `v` 2, and the opening is `u` 1..=3 on `v` 2, kept clear from the floor to
//! four blocks up. The postcard hangs on the front of the lintel (`v` 1, five
//! and six up), so nothing stands there.

use super::{District, Frame, GROUND_Y};
use crate::block::{self, BlockId};

/// A plot's cell `(u, v)` as a north-frame `(x, z)`.
pub(super) type At<'a> = &'a dyn Fn(i32, i32) -> (i32, i32);

/// Write one cell of the arch at plot cell `(u, v)`, `h` above the floor.
fn put(f: &mut Frame<'_>, at: At<'_>, u: i32, v: i32, h: i32, b: BlockId) {
    let (x, z) = at(u, v);
    f.own(x, GROUND_Y + h, z, b);
}

/// The arch of a district's doorway, its plinth included.
pub(super) fn district_arch(f: &mut Frame<'_>, district: District, at: At<'_>) {
    for u in 0..=4 {
        for v in 1..=3 {
            put(f, at, u, v, 0, district.colour());
        }
    }
    let pillars = |f: &mut Frame<'_>, b: BlockId| {
        for u in [0, 4] {
            for h in 1..=4 {
                put(f, at, u, 2, h, b);
            }
        }
    };
    let lintel = |f: &mut Frame<'_>, h: i32, row: [BlockId; 5]| {
        for (u, b) in (0..).zip(row) {
            if b != block::AIR {
                put(f, at, u, 2, h, b);
            }
        }
    };
    let colour = district.colour();
    match district {
        // Oak columns with copper capitals, a cream lintel.
        District::Make => {
            pillars(f, block::OAK_LOG);
            for u in [0, 4] {
                put(f, at, u, 3, 4, block::GRANITE);
                put(f, at, u, 2, 5, block::GRANITE);
            }
            lintel(f, 5, [block::GRANITE, block::LIMESTONE, block::LIMESTONE, block::LIMESTONE, block::GRANITE]);
            lintel(f, 6, [block::AIR, colour, colour, colour, block::AIR]);
            put(f, at, 2, 2, 7, district.lantern());
        }
        // Pale timber, leaves gathered on its outer corners, a green lantern.
        District::Tend => {
            pillars(f, block::BIRCH_LOG);
            lintel(f, 5, [block::BIRCH_PLANKS; 5]);
            lintel(f, 6, [block::BIRCH_LEAVES, colour, colour, colour, block::BIRCH_LEAVES]);
            for u in [0, 4] {
                put(f, at, u, 3, 5, block::BIRCH_LEAVES);
                put(f, at, u, 3, 4, block::BIRCH_LEAVES);
                put(f, at, u, 1, 4, block::BIRCH_LEAVES);
            }
            put(f, at, 2, 2, 7, district.lantern());
        }
        // Deep stone piers banded in copper, a gold lamp.
        District::Tech => {
            for u in [0, 4] {
                for v in 1..=3 {
                    for h in 1..=4 {
                        put(f, at, u, v, h, if h == 3 { block::GRANITE } else { block::SLATE });
                    }
                }
            }
            lintel(f, 5, [block::SLATE; 5]);
            lintel(f, 6, [colour; 5]);
            put(f, at, 2, 2, 7, block::PAPER_LANTERN_YELLOW);
        }
        // Dark cobble with buttresses, violet standards, a studded, crenellated top.
        District::Brave => {
            pillars(f, block::COBBLED_DEEPSLATE);
            for u in [0, 4] {
                for v in [1, 3] {
                    for h in 1..=2 {
                        put(f, at, u, v, h, block::COBBLED_DEEPSLATE);
                    }
                }
                put(f, at, u, 1, 3, block::BANNER_PURPLE);
            }
            lintel(f, 5, [block::COBBLED_DEEPSLATE, block::IRON_BLOCK, block::COBBLED_DEEPSLATE, block::IRON_BLOCK, block::COBBLED_DEEPSLATE]);
            lintel(f, 6, [block::COBBLED_DEEPSLATE, colour, block::COBBLED_DEEPSLATE, colour, block::COBBLED_DEEPSLATE]);
            put(f, at, 2, 2, 7, district.lantern());
        }
        // Pale pink stone, trailing leaves and pink lanterns.
        District::Bloom => {
            pillars(f, block::SALT_BLOCK);
            lintel(f, 5, [block::MARBLE; 5]);
            lintel(f, 6, [block::JUNGLE_LEAVES, colour, colour, colour, block::JUNGLE_LEAVES]);
            for u in [0, 4] {
                for h in 3..=5 {
                    put(f, at, u, 3, h, block::JUNGLE_LEAVES);
                }
                put(f, at, u, 1, 4, block::JUNGLE_LEAVES);
                put(f, at, u, 2, 7, block::PAPER_LANTERN_PINK);
            }
            put(f, at, 2, 2, 7, district.lantern());
        }
        District::Clock => {}
    }
}

/// The clock corner's doorway over the track: cream pillars, a red and cream
/// chequered beam, a red and a white flag at its ends. `along` runs across the
/// track (`0..=4`, outer edge first); `at` gives the north-frame cell.
pub(super) fn clock_arch(f: &mut Frame<'_>, at: At<'_>) {
    for k in 0..=4 {
        if k == 0 || k == 4 {
            for h in 1..=4 {
                put(f, at, k, 0, h, block::LIMESTONE);
            }
            put(f, at, k, 0, 0, District::Clock.colour());
        }
        let (a, b) = (District::Clock.colour(), block::LIMESTONE);
        put(f, at, k, 0, 5, if k % 2 == 0 { a } else { b });
        put(f, at, k, 0, 6, if k % 2 == 0 { b } else { a });
    }
    put(f, at, 0, 0, 7, block::BANNER_RED);
    put(f, at, 4, 0, 7, block::BANNER_WHITE);
    put(f, at, 2, 0, 7, District::Clock.lantern());
}

/// The shelf's emblem beside a doorway's sign: its banner on a post.
pub(super) fn emblem(f: &mut Frame<'_>, district: District, x: i32, z: i32) {
    f.own(x, GROUND_Y + 1, z, block::FENCE_POST);
    f.own(x, GROUND_Y + 2, z, district.banner());
}
