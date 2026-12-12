//! The crossing is built from the same pieces a visitor can move or replace. The two timber
//! approaches frame an open view through the gap from the starting bank to the headrace.

use super::{Cell, JETTY, RIM, SOURCE, STOPPER, Site, TRACK, cell};
use crate::block::{
    ACACIA_PLANKS, AIR, BERRY_BUSH_3, BIRCH_LOG, BIRCH_PLANKS, BUNTING_BLUE, BUNTING_WHITE, BlockId, COBBLESTONE,
    CORNFLOWER, CRAFTING_TABLE, DIRT, GLASS, GRASS, LANTERN, LIMESTONE, OAK_LOG, OAK_PLANKS, PAPER_LANTERN_LIGHT_BLUE,
    PAPER_LANTERN_ORANGE, PAPYRUS_STAGE_3, SAND, SANDSTONE, SLATE, SPRUCE_FENCE_POST, SPRUCE_LOG, SPRUCE_PLANKS,
    STONE_SLAB, WATER,
};
use crate::building_variants::{VShape, id_for_base};

const CLEAR_TOP: i32 = 21;

pub(super) fn contains((x, y, n): Cell) -> bool {
    (-13..=14).contains(&x) && (-4..=CLEAR_TOP).contains(&y) && (-3..=21).contains(&n)
}

/// The pool's outline from the south bank to the north. A shallow shelf surrounds it, including
/// steps out on either side of the breach. Two clear cells above the water under the intact deck.
const POOL: [(i32, i32); 7] = [(-2, 5), (-6, 8), (-9, 10), (-10, 10), (-9, 8), (-9, 6), (-7, 3)];

fn shore_distance(x: i32, n: i32) -> i32 {
    POOL.iter().enumerate().fold(i32::MAX, |best, (row, &(lo, hi))| {
        best.min((n - 5 - row as i32).abs() + (x - x.clamp(lo, hi)).abs())
    })
}

impl Site<'_> {
    fn post(&mut self, x: i32, n: i32, bottom: i32, top: i32, id: BlockId) {
        for y in bottom..=top {
            self.put((x, y, n), id);
        }
    }

    /// Cut back the bank to a walking surface. Never repave the untouched stone below the mill.
    fn grade(&mut self, x: i32, n: i32, height: i32, surface: BlockId) {
        self.post(x, n, height + 1, CLEAR_TOP, AIR);
        self.put((x, height, n), surface);
        for y in (-3..height).rev() {
            let (wx, wy, wz) = cell((x, y, n));
            if self.0.get_block(wx, wy, wz) == AIR {
                self.put((x, y, n), if surface == GRASS { DIRT } else { SLATE });
            }
        }
    }

    pub(super) fn landscape(&mut self) {
        // Keep the outer woods. A continuous dry walk around the west tip and the unpaved
        // paths back to the fire pick up wear from actual footfalls.
        for (n, west, east) in [
            (-3, -6, 2),
            (-2, -8, 4),
            (-1, -8, 5),
            (0, -8, 6),
            (1, -10, 7),
            (2, -12, 8),
            (3, -12, 10),
            (4, -13, 11),
            (5, -13, 12),
            (6, -13, 13),
            (7, -13, 13),
            (8, -13, 13),
            (9, -13, 13),
            (10, -13, 12),
            (11, -13, 13),
            (12, -13, 13),
            (13, -13, 13),
            (14, -12, 14),
            (15, -11, 14),
            (16, -9, 14),
            (17, -6, 14),
            (18, -3, 14),
            (19, 0, 14),
            (20, 2, 13),
            (21, 4, 11),
        ] {
            for x in west..=east {
                if (-1..=3).contains(&x) && (n <= 4 || n >= 11) {
                    self.grade(x, n, 0, GRASS);
                    continue;
                }
                if x == -2 && n == 12 {
                    self.grade(x, n, -1, GRASS);
                    continue;
                }
                match shore_distance(x, n) {
                    0 => {
                        self.grade(x, n, -4, SANDSTONE);
                        self.put((x, -3, n), WATER);
                    }
                    1 => self.grade(x, n, -2, SAND),
                    2 => self.grade(x, n, -1, GRASS),
                    _ if (x >= 6 && n >= 12) || (x >= 4 && n >= 16) => self.grade(x, n, 1, GRASS),
                    _ if x <= -3 && (11..=14).contains(&n) => self.grade(x, n, -1, GRASS),
                    _ => self.grade(x, n, 0, GRASS),
                }
            }
        }
        // Low stepping stones on each shore give a way out from the bed without swimming up
        // a vertical face. Reeds grow on sand at the waterline, as a planted reed would.
        for (x, n, outward) in [(-10, 9, -1), (11, 7, 1)] {
            for step in 0..=2 {
                self.grade(x + outward * step, n, -3 + step, LIMESTONE);
            }
        }
        for (x, n) in [(-10, 7), (-5, 5), (8, 10), (11, 8)] {
            self.grade(x, n, -3, SAND);
            self.put((x, -4, n), SANDSTONE);
            self.put((x, -2, n), PAPYRUS_STAGE_3);
        }
        for (x, n) in [(-8, 0), (-8, -1), (-4, 15), (5, 2), (4, 14)] {
            self.put((x, 1, n), BERRY_BUSH_3);
        }
        for (x, n) in [(-8, 1), (-9, 3), (-10, 4), (-3, 15), (4, 1), (6, 1)] {
            self.put((x, 1, n), CORNFLOWER);
        }
    }

    /// Open on the track side. A stone back and chimney, a low orange eave over the supply box
    /// and a real roof over the dry floor. Leave the central sightline above the spawn open.
    pub(super) fn bothy(&mut self) {
        let eave = id_for_base(SPRUCE_PLANKS, VShape::Slab).unwrap_or(SPRUCE_PLANKS);
        for n in -2..=4 {
            for x in -7..=-2 {
                self.put((x, 0, n), if x == -7 { SLATE } else { SPRUCE_PLANKS });
                let rise = (x + 7).min(-2 - x);
                self.put((x, 4 + rise, n), if rise == 0 { eave } else { SPRUCE_PLANKS });
                if rise > 0 {
                    self.put((x, 3 + rise, n), OAK_LOG);
                }
            }
        }
        for n in -1..=3 {
            self.post(-7, n, 1, if n == 1 { 2 } else { 3 }, LIMESTONE);
        }
        for n in [-1, 3] {
            for x in -6..=-3 {
                self.put((x, 3, n), SPRUCE_LOG);
            }
            self.post(-6, n, 1, 3, OAK_LOG);
            self.post(-3, n, 1, 3, OAK_LOG);
        }
        self.put((-5, 0, 1), SLATE);
        self.post(-6, 1, 1, 7, SLATE);
        self.put((-6, 8, 1), STONE_SLAB);
        self.put((-6, 1, 2), CRAFTING_TABLE);
        self.put((-2, 3, 2), PAPER_LANTERN_ORANGE);
        self.sign(
            (-1, 1, 3),
            "Millrace Crossing\nBoards and bread by the fire.\nThe left bank goes round.",
        );
    }

    pub(super) fn crossing(&mut self) {
        for n in 0..=13 {
            if n == 7 || n == 8 {
                continue;
            }
            if (4..=11).contains(&n) {
                for x in -1..=3 {
                    self.put((x, 0, n), if x == 2 { SPRUCE_PLANKS } else { OAK_PLANKS });
                }
                for x in [-1, 3] {
                    if matches!(n, 4 | 6 | 9 | 11) {
                        self.post(x, n, -3, 1, OAK_LOG);
                    } else {
                        self.put((x, 1, n), SPRUCE_FENCE_POST);
                    }
                }
            } else {
                self.put((2, 0, n), SPRUCE_PLANKS);
            }
            self.put((2, 1, n), TRACK);
        }
        // One plank still juts out over the deep side of the pool.
        self.put((-1, 0, 7), OAK_PLANKS);
        for (x, n) in [(-1, 4), (3, 11)] {
            self.put((x, 2, n), LANTERN);
        }
        self.put((3, 0, 0), OAK_PLANKS);
        self.sign(
            (3, 1, 2),
            "Freight\nCarts take the load in the\nbox beside the last rail.",
        );

        for x in JETTY.0..=RIM.0 {
            if x == 2 {
                continue;
            }
            let y = if x <= -3 {
                -1
            } else if x >= 6 {
                1
            } else {
                0
            };
            if x == 1 || x == 3 {
                self.put((x, 0, 13), BIRCH_PLANKS);
            } else {
                self.put((x, y, 13), SPRUCE_PLANKS);
                self.put((x, y + 1, 13), TRACK);
            }
        }
        self.sign(
            (2, 1, 14),
            "Landing left, mill right.\nRail on one pale board runs\nthrough. Both park the cart.",
        );
    }

    /// A low, blue-trimmed shelter spanning the terminus, with open space for casting out from
    /// the jetty. Leave three clear cells over the rail and both sides of the dismount.
    pub(super) fn landing(&mut self) {
        for n in 10..=14 {
            for x in -11..=-6 {
                if (n >= 11 || (-9..=-7).contains(&x)) && (n != 13 || x < JETTY.0) {
                    self.post(x, n, -3, -1, BIRCH_PLANKS);
                }
                if n >= 11 {
                    self.put((x, if n == 11 { 3 } else { 4 }, n), SPRUCE_PLANKS);
                }
            }
        }
        for x in [-11, -6] {
            for n in [11, 14] {
                self.post(x, n, -3, 3, BIRCH_LOG);
            }
        }
        for x in -10..=-7 {
            self.put((x, 2, 11), if x % 2 == 0 { BUNTING_BLUE } else { BUNTING_WHITE });
            self.put((x, 3, 12), BIRCH_LOG);
        }
        self.put((-6, 3, 12), PAPER_LANTERN_LIGHT_BLUE);
        self.put((-8, 3, 14), PAPER_LANTERN_LIGHT_BLUE);
        self.post(-9, 10, -3, -1, BIRCH_LOG);
        self.post(-7, 10, -3, -1, BIRCH_LOG);
    }

    pub(super) fn millrace(&mut self) {
        // Cut steps down to the quarry face, opening the stone seam. A person can watch the
        // wheel from the ramp and follow the lit cable down into the cutting.
        for x in 8..=12 {
            for n in 15..=17 {
                let floor = 15 - n;
                self.grade(x, n, floor, SLATE);
            }
        }
        self.post(8, 16, -2, 1, SLATE);
        for x in 9..=10 {
            self.grade(x, 14, 0, SLATE);
            self.grade(x, 15, -1, SLATE);
            self.grade(x, 16, -3, SLATE);
        }
        // A narrow, lined race. The one cobble between spring and channel is the only obstruction.
        for n in 17..=19 {
            for x in 4..=10 {
                if n == 17 && x == 10 {
                    continue;
                }
                self.post(x, n, -2, 1, SLATE);
                if n == 18 && (5..=9).contains(&x) {
                    self.put((x, 2, n), AIR);
                } else {
                    self.put((x, 2, n), LIMESTONE);
                }
            }
        }
        for x in 5..=7 {
            self.put((x, 2, 17), GLASS);
        }
        self.put(SOURCE, WATER);
        self.put(STOPPER, COBBLESTONE);
        self.sign(
            (4, 3, 17),
            "Mill spring\nOne cobble holds it back.\nOnly a current turns the wheel.",
        );
        self.sign(
            (12, 2, 14),
            "Quarry steps\nCobble gathers in the box\non top of the mill.",
        );
        // High gantry and warm trim pick out the silent wheel across the pool.
        for x in 4..=10 {
            self.put((x, 6, 17), ACACIA_PLANKS);
            self.put((x, 6, 18), SPRUCE_PLANKS);
        }
        for x in [4, 10] {
            self.post(x, 18, 3, 5, SPRUCE_LOG);
            self.put((x, 7, 18), STONE_SLAB);
        }
    }
}
