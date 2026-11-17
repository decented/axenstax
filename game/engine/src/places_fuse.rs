//! The lighter of a keg (Tier 3 spec §7.5, "The lighter of a keg"): the rows of
//! `World::places.lighters`, one per burning keg whose fuse a person lit by hand or a blast of
//! such a lighter primed.
//!
//! Every site that starts a fuse (sets `charge` from 0) writes or clears the row at its cell in
//! the same step (`set_lighter`); `sim_machines::step` takes a row for each keg whose fuse ran out
//! (`take_lighter`); and `World::set_block` clears it when the keg leaves the cell. A world with
//! no pace writes no row.

use crate::authorship::AuthorKey;
use crate::places::state::Cell;
use crate::world::World;

impl World {
    /// A fuse starts at the keg at `cell`: its row is the starter's key, or none (`None`, or a
    /// world with no pace). Any earlier row is replaced, so a fuse never carries a row it was
    /// not started with.
    pub fn set_lighter(&mut self, cell: Cell, by: Option<&AuthorKey>) {
        self.places.lighters.remove(&cell);
        if self.pace != 0
            && let Some(key) = by
        {
            self.places.lighters.insert(cell, key.clone());
        }
    }

    /// The keg at `cell`'s fuse ran out: read and remove its row.
    pub fn take_lighter(&mut self, cell: Cell) -> Option<AuthorKey> {
        self.places.lighters.remove(&cell)
    }
}
