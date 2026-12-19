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
/// The furthest the footprint or its blend ring may reach from the spawn, on
/// either axis: inside the ground a fresh arena has round its spawn. A pad that
/// reaches further is not laid (and fails the lint).
pub const MAX_PAD_REACH: i64 = 48;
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

    /// Columns on the footprint (widened, so any corners count without overflow).
    pub fn columns(&self) -> i64 {
        let (lo, hi) = self.bounds();
        (i64::from(hi[0]) - i64::from(lo[0]) + 1).saturating_mul(i64::from(hi[1]) - i64::from(lo[1]) + 1)
    }

    /// Everything the pad writes, the footprint grown by its blend ring, as
    /// offsets from the spawn (widened): `([x0, z0], [x1, z1])`.
    pub fn reach_bounds(&self) -> ([i64; 2], [i64; 2]) {
        let (lo, hi) = self.bounds();
        let b = i64::from(self.blend_cells());
        (
            [i64::from(lo[0]) - b, i64::from(lo[1]) - b],
            [i64::from(hi[0]) + b, i64::from(hi[1]) + b],
        )
    }

    /// Whether the pad is within its caps: at most [`MAX_PAD_COLUMNS`] on the
    /// footprint, and nothing it writes (ring included) further than
    /// [`MAX_PAD_REACH`] from the spawn.
    pub fn within_limits(&self) -> bool {
        let (lo, hi) = self.reach_bounds();
        self.columns() <= MAX_PAD_COLUMNS
            && lo.iter().chain(hi.iter()).all(|v| (-MAX_PAD_REACH..=MAX_PAD_REACH).contains(v))
    }

    /// The world columns the pad writes round `origin` (spawn x, z), low then
    /// high corner, or `None` when they leave the world's coordinates.
    pub fn world_reach(&self, origin: (i32, i32)) -> Option<((i32, i32), (i32, i32))> {
        let (lo, hi) = self.reach_bounds();
        let at = |o: i32, d: i64| i32::try_from(i64::from(o).checked_add(d)?).ok();
        Some(((at(origin.0, lo[0])?, at(origin.1, lo[1])?), (at(origin.0, hi[0])?, at(origin.1, hi[1])?)))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(from: [i32; 2], to: [i32; 2]) -> ArenaPad {
        ArenaPad { from, to, floor: default_floor(), under: default_under(), clear: 24, blend: 4 }
    }

    #[test]
    fn a_small_pad_far_from_the_spawn_is_over_its_reach() {
        assert!(pad([-2, -2], [2, 2]).within_limits());
        assert!(pad([-44, -44], [44, -40]).within_limits(), "44 out plus a 4-cell ring is 48");
        let far = pad([10_000, 10_000], [10_002, 10_002]);
        assert!(far.columns() <= MAX_PAD_COLUMNS, "the column cap alone lets it through");
        assert!(!far.within_limits(), "its reach does not");
        assert!(!pad([45, 0], [46, 1]).within_limits(), "the ring reaches 50");
    }

    #[test]
    fn extreme_corners_neither_overflow_nor_pass() {
        let wide = pad([i32::MIN, i32::MIN], [i32::MAX, i32::MAX]);
        assert!(wide.columns() > MAX_PAD_COLUMNS);
        assert!(!wide.within_limits());
        let edge = pad([i32::MAX - 1, 0], [i32::MAX, 1]);
        assert!(!edge.within_limits());
        assert_eq!(edge.world_reach((10, 0)), None, "past the world's coordinates");
        assert_eq!(pad([-2, -2], [2, 2]).world_reach((100, -100)), Some(((94, -106), (106, -94))));
    }
}
