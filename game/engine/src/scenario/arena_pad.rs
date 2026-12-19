//! An arena's pad (`ArenaSetup::pad`): the level ground a trial on a natural
//! world stands on. The data only; `arena_build::pad` lays it.
//!
//! The pad's floor is the cell under the spawn's feet (`dy = -1`). Every
//! column of the footprint gets the `floor` block there, solid ground under it
//! down to the first solid natural cell, and open air above it for `clear`
//! cells. A ring `blend` cells wide round the footprint is graded 1:1 towards
//! the land round it, so the pad sits in the scenery instead of in a pit or on
//! a plinth. Corners are `[dx, dz]` offsets from the spawn, inclusive.

use serde::{Deserialize, Serialize};

/// The most columns a pad's footprint may cover (64 x 64): a bundled pad is a
/// few hundred, and this stops a hostile community def from stalling the
/// first tick (the lint checks it too).
pub const MAX_PAD_COLUMNS: i64 = 64 * 64;
/// The highest `clear` a pad may ask for.
pub const MAX_PAD_CLEAR: i32 = 48;
/// The widest `blend` ring a pad may ask for.
pub const MAX_PAD_BLEND: i32 = 12;
/// How far below the floor a pad fills a gap (a dip, a cave mouth) before it
/// stops: deeper than any dip a chosen spot has, shallow enough to stay cheap.
pub const MAX_PAD_FILL_DEPTH: i32 = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaPad {
    /// One corner of the footprint, `[dx, dz]` from the spawn.
    pub from: [i32; 2],
    /// The opposite corner, `[dx, dz]` from the spawn.
    pub to: [i32; 2],
    /// The top block of the floor, a `/give`-style block name.
    #[serde(default = "default_floor")]
    pub floor: String,
    /// The block a gap under the floor is filled with.
    #[serde(default = "default_under")]
    pub under: String,
    /// Cells of open air kept above the floor (`dy` 0 to `clear - 1`).
    #[serde(default = "default_clear")]
    pub clear: i32,
    /// Width of the graded ring round the footprint; 0 for a hard edge.
    #[serde(default = "default_blend")]
    pub blend: i32,
}

fn default_floor() -> String {
    "grass".to_string()
}

fn default_under() -> String {
    "dirt".to_string()
}

fn default_clear() -> i32 {
    24
}

fn default_blend() -> i32 {
    4
}

impl ArenaPad {
    /// The footprint's corners, low then high: `([x0, z0], [x1, z1])`.
    pub fn bounds(&self) -> ([i32; 2], [i32; 2]) {
        (
            [self.from[0].min(self.to[0]), self.from[1].min(self.to[1])],
            [self.from[0].max(self.to[0]), self.from[1].max(self.to[1])],
        )
    }

    /// Whether the column `[dx, dz]` is on the footprint.
    #[cfg(test)]
    pub fn covers(&self, dx: i32, dz: i32) -> bool {
        let (lo, hi) = self.bounds();
        (lo[0]..=hi[0]).contains(&dx) && (lo[1]..=hi[1]).contains(&dz)
    }

    /// Columns on the footprint.
    pub fn columns(&self) -> i64 {
        let (lo, hi) = self.bounds();
        (hi[0] - lo[0] + 1) as i64 * (hi[1] - lo[1] + 1) as i64
    }

    /// `clear` and `blend` held to their caps (a community def can ask for
    /// anything; the lint refuses a bundled one that asks for too much).
    pub fn clear_cells(&self) -> i32 {
        self.clear.clamp(2, MAX_PAD_CLEAR)
    }

    pub fn blend_cells(&self) -> i32 {
        self.blend.clamp(0, MAX_PAD_BLEND)
    }
}
