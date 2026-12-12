//! Torn Sail, on the natural beach south-west of the fire. The uprights
//! share one short beam over the water. The second spar has come down.

use super::{Cell, Site, cell};
use crate::block::{
    BIRCH_PLANKS, LIMESTONE, OAK_TRAPDOOR, PAPER_LANTERN_RED, SAIL_RED, SAIL_WHITE, SANDSTONE, SPRUCE_FENCE_POST,
    SPRUCE_LOG, SPRUCE_PLANKS,
};
use crate::meta::{self, Facing};

pub(super) const HATCH: Cell = (-13, -3, -14);
pub(super) const BLIGHT: Cell = (-12, -3, -8);
pub(super) const BEDS_SIGN: Cell = (-12, -3, -6);

/// The foreshore lies two blocks below the pool. Leave sea level (−5)
/// and everything beneath it alone, including the sand under the hatch.
pub(super) fn contains((x, y, n): Cell) -> bool {
    match n {
        -15..=-13 => (-22..=-9).contains(&x) && (-4..=7).contains(&y),
        -9..=-4 if (-15..=-11).contains(&x) => (-4..=-3).contains(&y),
        -12..=-1 => (-10..=-9).contains(&x) && (-3..=-1).contains(&y),
        4..=5 => (-15..=-14).contains(&x) && (-2..=-1).contains(&y),
        _ => false,
    }
}

impl Site<'_> {
    /// Grey hemp and its one exposed neighbour lie between stone
    /// crosspieces, the path and water. The other beds can still
    /// supply enough fibre and dye for a red sail on a late visit.
    pub(super) fn sail_beds(&mut self) {
        use crate::block::{
            AIR, BLIGHTED_CROP, FIELD_POPPY, HEMP_STAGE_0, HEMP_STAGE_1, HEMP_STAGE_2, HEMP_STAGE_3, SLATE,
            TILLED_SOIL, WATER,
        };
        for n in -9..=-4 {
            for x in -15..=-11 {
                // Step down one block off the path onto the pale rim.
                // A pair of dark crosspieces brackets the affected bed.
                let at = (x, -3, n);
                let (base, above) = match at {
                    BLIGHT => (TILLED_SOIL, BLIGHTED_CROP),
                    (-12 | -14, _, -7) => (TILLED_SOIL, HEMP_STAGE_2),
                    (-12, _, -5) => (TILLED_SOIL, HEMP_STAGE_0),
                    (-14, _, -5) => (TILLED_SOIL, HEMP_STAGE_3),
                    (-14, _, -6 | -8) => (TILLED_SOIL, FIELD_POPPY),
                    (-14, _, -9) => (TILLED_SOIL, HEMP_STAGE_1),
                    (-13, _, -8..=-5) => (WATER, AIR),
                    (-12, _, -9 | -6) | (-13, _, -9 | -4) => (SLATE, AIR),
                    _ => (LIMESTONE, AIR),
                };
                self.put((x, -4, n), base);
                self.put(at, above);
            }
        }
        self.0.set_meta(cell(BLIGHT), crate::blight::CropKind::Hemp.index());
        self.sign(BEDS_SIGN, "Sailmaker's beds\nPull grey hemp. Sow a mix.\nHemp for canvas. Poppy for red.");
        self.0.set_meta(cell(BEDS_SIGN), meta::with_facing(0, Facing::East));
    }

    pub(super) fn torn_sail(&mut self) {
        // Two steps down from the bothy door. Leave the sand between
        // the old sleepers and pick up the same limestone at the grove.
        for x in [-10, -9] {
            self.post(x, -1, if x == -10 { -2 } else { -1 }, -1, LIMESTONE);
            self.put((x, -2, -2), LIMESTONE);
            for n in [-6, -8] {
                self.put((x, -3, n), SPRUCE_PLANKS);
            }
            for n in -12..=-9 {
                self.put((x, -3, n), SANDSTONE);
            }
        }
        for n in [4, 5] {
            self.put((-15, -2, n), LIMESTONE);
            self.post(-14, n, -2, -1, LIMESTONE);
        }

        // A single lid between the pale ends. Fold it against the post
        // on the south side. There is room to walk out to the north
        // beneath the lid even if a companion closes it overhead.
        for n in -15..=-13 {
            for x in -18..=-9 {
                if x != HATCH.0 {
                    let end = x == -14 || x == -12;
                    self.put((x, -3, n), if end { BIRCH_PLANKS } else { SPRUCE_PLANKS });
                }
            }
        }
        for x in [-16, -14, -12] {
            for n in [-15, -13] {
                self.put((x, -4, n), SPRUCE_LOG);
            }
        }
        self.post(-13, -15, -4, -1, SPRUCE_LOG);
        self.put(HATCH, OAK_TRAPDOOR);
        let lid = meta::with_state(meta::with_facing(0, Facing::South), 0b10);
        self.0.set_meta(cell(HATCH), lid);

        // The mast still holds the high yard, a torn corner of striped
        // canvas and a lamp over two casting positions. Keep the middle
        // of the seaward edge open to the fishing line.
        self.post(-18, -15, -3, 6, SPRUCE_LOG);
        self.put((-18, 7, -15), SPRUCE_FENCE_POST);
        for x in -19..=-13 {
            self.put((x, 5, -15), SPRUCE_LOG);
        }
        for x in -17..=-13 {
            self.put((x, 4, -15), SAIL_RED);
            if x != -13 {
                self.put((x, 3, -15), SAIL_WHITE);
            }
        }
        for x in [-17, -16, -14] {
            self.put((x, 2, -15), SAIL_RED);
        }
        self.post(-18, -13, -3, 2, SPRUCE_LOG);
        self.put((-18, 1, -14), SPRUCE_LOG);
        for n in -15..=-13 {
            self.put((-17, 1, n), SPRUCE_PLANKS);
        }
        self.put((-17, 0, -15), PAPER_LANTERN_RED);

        // Match the stripe in the scraps caught on the fallen spar.
        self.put((-19, 0, -13), SPRUCE_LOG);
        for step in 2..=4 {
            self.post(-18 - step, -13, 1 - step, 2 - step, SPRUCE_LOG);
        }
        self.put((-22, -4, -13), SPRUCE_LOG);
        for (x, y) in [(-21, -3), (-20, -2)] {
            self.put((x, y, -13), SAIL_RED);
            self.put((x, y - 1, -13), SAIL_WHITE);
        }
        self.put((-20, -4, -13), SAIL_RED);
    }
}
