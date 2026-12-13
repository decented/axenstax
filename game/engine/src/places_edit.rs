//! A Hearth edit on a `World` (Tier 3 spec §3.1, §7.5): the glue between the pure judgement in
//! `places::hearth` and the engine's two places that ask it.
//!
//! [`judge`] is the ONE authority function: a local seat's placement and break arms
//! (`game_loop.rs`) and a joiner's edit (`HostedServer::validate_block_edit`, then
//! `apply_edit_world`) all call it with the standing key of whoever acts, so a refused Hearth
//! leaves neither a block nor a Place and the two paths cannot disagree. [`apply`] makes a
//! judged placement true once its block stands. A broken Hearth needs no apply of its own:
//! [`World::set_block`] tells the table (`World::hearth_cleared`), so every path that clears a
//! Hearth's cell (a break by any seat, an operator's `worldedit::write_cell`) removes its Place
//! at once.

use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::places::hearth::{self, Break, Placement, Refusal};
use crate::places::state::{Cell, PlaceKey};
use crate::places::village;
use crate::places::works;
use crate::world::World;

/// What a Hearth edit is, once judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HearthEdit {
    /// Not a Hearth edit that touches the table (an ordinary block in a world with no pace, a
    /// Hearth no standing Place names, an edit of anything else).
    None,
    /// A Hearth placed: restore, village hearth or founding.
    Place(Placement),
    /// The Hearth a standing Place names is broken (the allowed case; set_block does the rest).
    Break(PlaceKey),
}

/// Judge the edit that turns the block `old` at `cell` into `new`, by someone with standing key
/// `key` (`places::standing::standing_key`). `creative` is the play mode of the path that asks:
/// it bypasses the break rule, and in it a removed Place never expires (T §2.3).
pub fn judge(
    world: &World,
    cell: Cell,
    old: BlockId,
    new: BlockId,
    key: Option<&AuthorKey>,
    creative: bool,
) -> Result<HearthEdit, Refusal> {
    let lived_day = world.use_record.lived_day();
    if new == block::HEARTH && old != block::HEARTH {
        return Ok(match hearth::judge_placement(&world.places, world.pace, cell, key, lived_day, creative)? {
            Some(p) => HearthEdit::Place(p),
            None => HearthEdit::None,
        });
    }
    if old == block::HEARTH && new != block::HEARTH {
        return Ok(match hearth::judge_break(&world.places, cell, key, lived_day, creative)? {
            Break::Allowed(k) => HearthEdit::Break(k),
            Break::Ordinary => HearthEdit::None,
        });
    }
    // Tier 3 S3 (§5, §7.5) — a Works block inside a Place is broken (or built over) only by the
    // Place's founder or a member of three lived days; Creative bypasses. No stage rule: that is the
    // Hearth's.
    if works::is_works_block(old) && new != old {
        hearth::judge_works_break(&world.places, cell, key, lived_day, creative)?;
    }
    Ok(HearthEdit::None)
}

/// Make a judged placement true, once its Hearth block stands at `cell`: nothing is done unless
/// the cell holds a Hearth, so a write the world dropped (a cell above its top) founds, restores
/// or becomes nothing, on every path that calls this. `creative` is the mode the placement was
/// judged in. A judged break needs nothing: the table was told when the cell changed.
pub fn apply(world: &mut World, edit: HearthEdit, cell: Cell, key: Option<&AuthorKey>, creative: bool) {
    if let HearthEdit::Place(p) = edit {
        if world.get_block(cell.0, cell.1, cell.2) != block::HEARTH {
            log::warn!("places: a judged Hearth placement at {cell:?} found no Hearth standing; no Place changes");
            return;
        }
        let lived_day = world.use_record.lived_day();
        let shelved = crate::works::library_shelf::shelved_places(world);
        if !hearth::apply_placement(&mut world.places, p, cell, key, lived_day, creative) {
            log::warn!("places: a judged Hearth placement at {cell:?} no longer held; it stands as an ordinary block");
        }
        crate::works::library_shelf::drop_ended(world, &shelved);
    }
}

impl World {
    /// The block at `cell` was a Hearth and is no longer: whatever standing Place named it loses it
    /// now (a founded Place becomes Removed on the current lived day, a village's hearth is
    /// cleared). Called by `set_block`, so no path that clears the cell can miss it.
    pub(crate) fn hearth_cleared(&mut self, cell: Cell) {
        if self.places.places.is_empty() {
            return;
        }
        let lived_day = self.use_record.lived_day();
        self.places.hearth_cleared(cell, lived_day);
    }

    /// The Places system's village sweep (T §3.2, `places_phase::run`): a Village Place for every
    /// worldgen village anchor that has none, in sorted grid order. Authority only, and only in a
    /// world with a pace; returns how many it made.
    pub fn make_village_places(&mut self) -> usize {
        if self.pace == 0 || self.village_anchors.is_empty() {
            return 0;
        }
        let mut grid: Vec<(&(i32, i32), &[i32; 3])> = self.village_anchors.iter().collect();
        grid.sort_unstable_by_key(|(g, _)| **g);
        let keys: Vec<PlaceKey> = grid.into_iter().map(|(_, a)| village::anchor_key(*a)).collect();
        village::make_village_places(&mut self.places, self.pace, &keys)
    }
}
