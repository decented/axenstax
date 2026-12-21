//! The crossing is built from the same pieces a visitor can move or replace. The two timber
//! approaches frame an open view through the gap from the starting bank to the headrace.

use super::{BOTHY_SIGN, Cell, JETTY, RIM, SOURCE, STOPPER, Site, TRACK, cell};
use crate::block::{
    ACACIA_PLANKS, AIR, BERRY_BUSH_3, BIRCH_LOG, BIRCH_PLANKS, BUNTING_BLUE, BUNTING_WHITE, BlockId, COBBLESTONE,
    CORNFLOWER, CRAFTING_TABLE, DIRT, GLASS, GRASS, LANTERN, LIMESTONE, OAK_LOG, OAK_PLANKS, PAPER_LANTERN_LIGHT_BLUE,
    PAPER_LANTERN_ORANGE, PAPYRUS_STAGE_3, SAND, SANDSTONE, SLATE, SPRUCE_FENCE_POST, SPRUCE_LOG, SPRUCE_PLANKS,
    STONE_SLAB, WATER,
};
use crate::building_variants::{VShape, id_for_base};
use crate::meta::{self, Facing};

const CLEAR_TOP: i32 = 21;

pub(super) fn contains((x, y, n): Cell) -> bool {
    ((-13..=14).contains(&x) && (-4..=CLEAR_TOP).contains(&y) && (-3..=21).contains(&n))
        || super::shore::contains((x, y, n))
}

/// The pool's outline from the south bank to the north. A shallow shelf surrounds it, including
/// steps out on either side of the breach. Two clear cells above the water under the intact deck.
const POOL: [(i32, i32); 9] = [
    (-2, 5), (-4, 8), (-6, 9), (-8, 10), (-9, 10), (-10, 10), (-9, 8), (-9, 6), (-7, 3),
];

fn shore_distance(x: i32, n: i32) -> i32 {
    POOL.iter().enumerate().fold(i32::MAX, |best, (row, &(lo, hi))| {
        best.min((n - 3 - row as i32).abs() + (x - x.clamp(lo, hi)).abs())
    })
}

impl Site<'_> {
    pub(super) fn post(&mut self, x: i32, n: i32, bottom: i32, top: i32, id: BlockId) {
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
            (0, -10, 6),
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
                // The railway starts two steps below the grassy brow. Keep both
                // shoulders open so the river is already visible at eye height.
                if (-1..=3).contains(&x) && n < 0 {
                    let high = n <= -2 && (0..=2).contains(&x);
                    self.grade(x, n, if high { 2 } else { 1 }, GRASS);
                    continue;
                }
                if n <= 1 || ((-1..=3).contains(&x) && (n == 2 || n >= 11)) {
                    self.grade(x, n, 0, GRASS);
                    continue;
                }
                // A level walk beside each terminus, stepping up towards the quarry.
                if n == 12 && x >= 4 {
                    self.grade(x, n, if x >= 6 { 1 } else { 0 }, GRASS);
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
        for (x, n) in [(-10, 7), (-7, 5), (8, 10), (11, 8)] {
            self.grade(x, n, -3, SAND);
            self.put((x, -4, n), SANDSTONE);
            self.put((x, -2, n), PAPYRUS_STAGE_3);
        }
        for (x, n) in [(-8, -1), (-4, 15), (6, 0), (4, 14)] {
            self.put((x, 1, n), BERRY_BUSH_3);
        }
        for (x, n) in [(-8, 1), (-10, 3), (-11, 4), (-3, 15), (4, 1), (6, 1)] {
            self.put((x, 1, n), CORNFLOWER);
        }
    }

    /// Open on the track side. A stone back and chimney, a low orange eave over the supply box
    /// and a real roof over the dry floor. Leave the central sightline above the spawn open.
    pub(super) fn bothy(&mut self) {
        let eave = id_for_base(SPRUCE_PLANKS, VShape::Slab).unwrap_or(SPRUCE_PLANKS);
        for n in -2..=4 {
            for x in -7..=-2 {
                // The last row is an overhang above the water.
                if n < 4 {
                    self.put((x, 0, n), if x == -7 { SLATE } else { SPRUCE_PLANKS });
                }
                // Trim the waterside corner to open a view of the landing.
                if x == -2 && n >= 2 {
                    continue;
                }
                let rise = (x + 7).min(-2 - x);
                self.put((x, 4 + rise, n), if rise == 0 { eave } else { SPRUCE_PLANKS });
                if rise > 0 {
                    self.put((x, 3 + rise, n), OAK_LOG);
                }
            }
        }
        for n in -1..=3 {
            self.post(-7, n, if n == 0 { 3 } else { 1 }, 3, LIMESTONE);
        }
        // The fire sits beside a through passage. A few flat stones round
        // the corner give way to grass that takes wear on the west bank.
        for (x, n) in [(-8, 0), (-9, 0), (-9, 1), (-10, 2), (-11, 2), (-12, 3)] {
            self.put((x, 0, n), LIMESTONE);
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
        self.post(-3, 3, -3, -1, OAK_LOG);
        self.put((-2, 3, 1), PAPER_LANTERN_ORANGE);
        self.sign(
            BOTHY_SIGN,
            "Millrace Crossing\nBoards and bread by the fire. The left bank goes round.\nTo settle, craft a Hearth and Use it.",
        );
    }

    pub(super) fn crossing(&mut self) {
        for n in 0..=13 {
            if n == 7 || n == 8 {
                continue;
            }
            if (3..=11).contains(&n) {
                // The near boards hide a straight cut from the grassy brow.
                // Leave a ragged edge to the west and the broken post in
                // the water. The centre line still takes just two boards.
                let boards = match n {
                    6 => SPRUCE_PLANKS,
                    9 => BIRCH_PLANKS,
                    _ => OAK_PLANKS,
                };
                for x in 0..=1 {
                    if x == 0 && (4..=6).contains(&n) {
                        continue;
                    }
                    self.put((x, 0, n), boards);
                }
            }
            self.put((2, 0, n), SPRUCE_PLANKS);
            self.put((2, 1, n), TRACK);
        }
        // The storm took the near parapet. Leave flush stumps at the
        // lip, with the two intact lamps across the breach.
        for x in [-1, 3] {
            self.post(x, 6, -3, 0, OAK_LOG);
            for n in 9..=11 {
                if n == 10 {
                    self.put((x, 0, n), OAK_PLANKS);
                    self.put((x, 1, n), SPRUCE_FENCE_POST);
                } else {
                    self.post(x, n, -3, 1, OAK_LOG);
                }
            }
            self.put((x, 2, 9), LANTERN);
        }
        self.put((3, 0, 0), OAK_PLANKS);
        self.sign(
            (3, 1, 1),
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
                // Beyond the dark sleepers at the fork each branch picks up
                // the timber of its destination.
                let timber = match x {
                    ..=-2 => BIRCH_PLANKS,
                    6.. => ACACIA_PLANKS,
                    _ => SPRUCE_PLANKS,
                };
                self.put((x, y, 13), timber);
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

    /// A lower, older way to the landing. The two ends still line up,
    /// but one of the dark stones on the bed has slipped sideways. Keep
    /// every water source, the reeds and the way out via the west steps.
    pub(super) fn west_grove(&mut self) {
        use crate::block::{BIRCH_LEAVES, DARK_OAK_LEAVES, DARK_OAK_LOG};

        for n in [3, 4] {
            self.put((-9, 0, n), LIMESTONE);
        }
        self.put((-9, -1, 5), BIRCH_PLANKS);
        for (x, n) in [(-9, 6), (-8, 5)] {
            self.put((x, -2, n), SLATE);
            self.put((x, -1, n), BIRCH_LOG);
        }
        for n in [6, 10] {
            self.post(-10, n, -2, -1, SLATE);
            self.put((-10, 0, n), LIMESTONE);
        }
        self.put((-10, 1, 6), STONE_SLAB);
        for (x, n) in [(-9, 7), (-8, 8), (-9, 9)] {
            self.put((x, -4, n), SLATE);
        }

        // Dark oak, spreading low over the remains of the south pier.
        // Leave the walk at x = -12 open right under the two crowns.
        self.post(-11, 5, 1, 5, DARK_OAK_LOG);
        for at in [(-11, 5, 4), (-10, 4, 5), (-9, 4, 5), (-9, 4, 6)] {
            self.put(at, DARK_OAK_LOG);
        }
        self.bough((-9, 4, 6), DARK_OAK_LEAVES);
        self.bough((-11, 5, 4), DARK_OAK_LEAVES);
        for at in [(-8, 3, 6), (-9, 3, 7), (-10, 4, 4), (-12, 4, 5)] {
            self.put(at, DARK_OAK_LEAVES);
        }

        // The higher birch leans over the path in two steps. Keep one
        // strip of sky between the low bough and the pale, rising stem.
        self.post(-13, 8, 1, 4, BIRCH_LOG);
        self.post(-12, 8, 4, 6, BIRCH_LOG);
        self.post(-11, 8, 6, 8, BIRCH_LOG);
        self.put((-12, 6, 9), BIRCH_LOG);
        self.bough((-12, 6, 9), BIRCH_LEAVES);
        self.bough((-11, 8, 8), BIRCH_LEAVES);
        for at in [(-12, 5, 10), (-10, 7, 8), (-11, 10, 8)] {
            self.put(at, BIRCH_LEAVES);
        }
    }

    /// A flattened crown around a real branch. Omit the corners and
    /// retain the timber, so ordinary leaf support and felling apply.
    fn bough(&mut self, (x, y, n): Cell, leaf: BlockId) {
        for dy in 0..=1 {
            for dx in -2i32..=2 {
                for dn in -1i32..=1 {
                    let at = (x + dx, y + dy, n + dn);
                    if dx.abs() + dn.abs() + dy > 2 || !contains(at) {
                        continue;
                    }
                    let (wx, wy, wz) = cell(at);
                    if self.0.get_block(wx, wy, wz) == AIR {
                        self.put(at, leaf);
                    }
                }
            }
        }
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
        // The cable trench drops two blocks. Pick out the neighbouring
        // single lifts in the same pale stone as the walk back to the bothy.
        for n in 14..=17 {
            self.put((11, 15 - n, n), LIMESTONE);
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
            "Quarry steps\nCobble gathers in the box\non top of the mill.\n8 round a campfire make a Hearth.",
        );
        // An open loading bay over the high box. Keep three cells free
        // over the end rail, with the quarry steps open on the mill side.
        for n in 12..=14 {
            self.post(13, n, 2, 5, SPRUCE_LOG);
            for x in 10..=13 {
                self.put((x, 6, n), ACACIA_PLANKS);
                self.put((x, 7, n), STONE_SLAB);
            }
        }
        self.put((11, 5, 13), PAPER_LANTERN_ORANGE);
        // A steep slate roof belongs to the quarry. Its timber frame leaves
        // the wheel and lamp open to the bridge, even before the light comes on.
        let slate = id_for_base(SLATE, VShape::Stairs).expect("slate stairs");
        for x in 3..=11 {
            let rise = (x - 3).min(11 - x);
            let y = 6 + rise;
            if rise > 0 {
                self.put((x, 6, 17), ACACIA_PLANKS);
                self.post(x, 17, 7, y - 1, if x == 7 { SPRUCE_LOG } else { LIMESTONE });
            }
            for n in 16..=19 {
                let at = (x, y, n);
                if x == 7 {
                    self.put(at, SLATE);
                } else {
                    self.put(at, slate);
                    let uphill = if x < 7 { Facing::East } else { Facing::West };
                    self.0.set_meta(cell(at), meta::with_facing(0, uphill));
                }
            }
        }
        for x in [4, 10] {
            self.post(x, 18, 3, 6, SPRUCE_LOG);
        }
    }

    /// An older way out of the cutting, tucked against the east face.
    /// One bay still sheds rain. Beyond the broken pillars the same
    /// slate lines the bend back towards the orange light at home.
    pub(super) fn quarry_walk(&mut self) {
        // Step down once from the loading bay. Two abreast past the
        // reeds, then level all the way to the bothy. Leave grass
        // between the stones for the paths that people actually take.
        for (n, lo, hi) in [
            (10, 13, 14),
            (9, 11, 14),
            (8, 13, 14),
            (7, 13, 14),
            (6, 11, 14),
            (5, 11, 13),
            (4, 10, 12),
            (3, 8, 11),
            (2, 4, 9),
        ] {
            for x in lo..=hi {
                self.grade(x, n, 0, GRASS);
            }
        }
        // The last step out of the pool turns north onto the ledge.
        // The two lower steps and all the water sources stay put.
        self.put((12, -1, 8), LIMESTONE);
        for (x, n) in [(12, 11), (13, 10), (12, 9), (13, 9), (13, 7), (13, 6), (9, 3), (7, 2), (4, 2)] {
            self.put((x, 0, n), LIMESTONE);
        }
        for (x, n) in [(11, 9), (14, 9), (14, 10)] {
            self.post(x, n, 0, 2, LIMESTONE);
            self.put((x, 3, n), SLATE);
        }
        let slate = id_for_base(SLATE, VShape::Stairs).expect("slate stairs");
        for x in 11..=14 {
            self.put((x, 4, 9), SLATE);
            if x > 11 {
                let lip = (x, 4, 10);
                self.put(lip, slate);
                self.0.set_meta(cell(lip), meta::with_facing(0, Facing::South));
            }
        }
        self.post(11, 6, 0, 1, LIMESTONE);
        self.post(14, 6, 0, 2, LIMESTONE);
        for (x, n) in [(12, 6), (12, 5), (11, 5), (10, 4)] {
            self.put((x, 0, n), SLATE);
        }
    }
}
