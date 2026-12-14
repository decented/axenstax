//! What keeps a Library's shelf open to everyone (Spec W §3.7a rule 8). One maker fills at most half of a shelf, the
//! shelves hold at most half of the world's share for kept Plans, a drawing has one block at each spot, and the marks
//! that come with drawings from elsewhere leave room for this world's own captures.
//!
//! Every limit here is asked of a **new** drawing and of nothing else. A save, an import or a handover past one keeps
//! every row it has.

use std::collections::{BTreeMap, BTreeSet};

#[cfg(not(target_arch = "wasm32"))]
use super::ShelfRefusal;
use super::{Library, Shelves, FULL_DRAWINGS};
use crate::plan::PlanData;
use crate::world::World;

/// Who is leaving a drawing.
#[derive(Clone, Copy, Debug)]
pub(super) enum Leaver {
    /// A player on the computer that keeps the world. The shelf is theirs to fill.
    Here([u8; 32]),
    /// Anyone who joined it.
    Visitor([u8; 32]),
}

impl Leaver {
    pub(super) fn persona(self) -> [u8; 32] {
        match self {
            Leaver::Here(p) | Leaver::Visitor(p) => p,
        }
    }

    /// Has this maker's half of the shelf at `library` room for another?
    pub(super) fn has_room(self, world: &World, library: &Library) -> bool {
        match self {
            Leaver::Here(_) => true,
            Leaver::Visitor(p) => visitor_has_room(world, library, &p),
        }
    }
}

/// Is `maker` under half of the shelf at `library`? A row with no maker (an exported world's) is nobody's.
pub(super) fn visitor_has_room(world: &World, library: &Library, maker: &[u8; 32]) -> bool {
    let shelf = world.plan_keep.shelves().rows.get(&library.at);
    let theirs = shelf.into_iter().flat_map(BTreeMap::values).filter(|d| d.maker.as_ref() == Some(maker)).count();
    theirs < library.capacity.min(FULL_DRAWINGS) / 2
}

impl Shelves {
    /// The marker of every body a shelf names, each once.
    pub(crate) fn bodies_named(&self) -> BTreeSet<[u8; 32]> {
        self.rows.values().flat_map(BTreeMap::values).map(|d| d.body).collect()
    }
}

/// Would the bodies the shelves name come to at most half of the keep's share with `len` bytes under `body` added?
///
/// A body counts whether or not a plaque names it too. Bodies *only* a shelf names are then never past half either,
/// in any order: breaking the plaques afterwards moves nothing over the line. One a shelf already holds in as many
/// bytes adds nothing, so it may go on another shelf even in a world past the line.
pub(super) fn shelves_have_room(world: &World, body: &[u8; 32], len: u64) -> bool {
    let stored = |m: &[u8; 32]| world.plan_keep.stored(m).map_or(0, |b| b.len() as u64);
    let named = world.plan_keep.shelves().bodies_named();
    if named.contains(body) && stored(body) >= len {
        return true;
    }
    let others: u64 = named.iter().filter(|m| *m != body).map(stored).sum();
    others.saturating_add(len) <= crate::plan_keep::share() / 2
}

/// Has `plan` at most one block at each spot? Some shipped Plans stamp a spot twice, so `plan_wash::is_sound` lets it
/// by. No capture does, and stacking blocks on one spot is how a small building is made into a very large body.
/// `plan` is sound, so every block is inside its box.
pub(super) fn one_block_a_spot(plan: &PlanData) -> bool {
    let [w, h, d] = [plan.width, plan.height, plan.depth].map(usize::from);
    if plan.cells.len() > w * h * d {
        return false;
    }
    let mut taken = vec![false; w * h * d];
    plan.cells.iter().all(|c| {
        let spot = (usize::from(c.ry) * d + usize::from(c.rz)) * w + usize::from(c.rx);
        taken.get_mut(spot).is_some_and(|t| !std::mem::replace(t, true))
    })
}

/// May the mark that comes with `admitted` join this world's? One already here always may. A new row may while the
/// tables are under three quarters of their cap: rows are never deleted (copies people hold are vouched for by them),
/// so without this, drawings left and taken down again would in time leave ordinary captures unmarked.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn mark_has_room(world: &World, admitted: &crate::plan_file::Admitted) -> bool {
    let Some(mark) = admitted.mark else { return true };
    let tables = &world.plan_tables;
    tables.marks.contains_key(&mark.key) || tables.encoded_bytes() <= crate::plan_tables::MAX_TABLE_BYTES / 4 * 3
}

/// The mark's row of a drawing about to be left joins this world's ([`mark_has_room`], then
/// `plan_file::merge_mark_row`). The caller puts back what was there if the drawing does not stay.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn merge_mark_row(world: &mut World, admitted: &crate::plan_file::Admitted) -> Result<(), ShelfRefusal> {
    let mark = admitted.mark.ok_or(ShelfRefusal::NoMark)?;
    if !world.plan_keep.keeps() {
        return Err(ShelfRefusal::NotKeptHere);
    }
    let design = crate::plan_wash::design_hash(&admitted.plan);
    if world.plan_tables.marks.get(&mark.key).is_some_and(|row| row.design_hash != design) {
        return Err(ShelfRefusal::Failed);
    }
    if mark_has_room(world, admitted) && crate::plan_file::merge_mark_row(world, admitted) {
        Ok(())
    } else {
        Err(ShelfRefusal::MarksFull)
    }
}
