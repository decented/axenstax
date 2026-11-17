//! The world-facing half of standing (Tier 3 spec §7.2): what a cell holds as the deed checks read
//! it, and the hooks the engine's edit paths call so the seen sets stay true. The rules themselves
//! are the pure functions in [`super::standing`]; this file only reads and writes the `World`.
//! Re-exported from `places::standing` (the spec's path for the hooks).

use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::world::World;

use super::standing::{self, CellFacts, DeedKind};
use super::state::{Cell, PlaceKey};

/// The deed a block counts for, if it is one a player placed: a crop or a sapling is Tended, any
/// other block Built.
pub fn deed_kind_of_block(id: BlockId) -> DeedKind {
    if crate::growth::is_crop(id) || block::is_sapling_block(id) { DeedKind::Tended } else { DeedKind::Built }
}

/// BRIDGE: free provenance (T §6.2) is S3's; nothing writes `World::free_cells` yet, so no cell is
/// free. S3 reads its mask here and nowhere else.
fn cell_is_free(_world: &World, _cell: Cell) -> bool {
    false
}

/// One cell as the day mark reads it (T §7.2): the recorded author of the block there, and the deed
/// its block counts for (a paid, player-placed block, or a crop or sapling). `None` when the cell's
/// column is not held: nothing can be said of it. Reads nothing of the Place table.
pub fn cell_facts(world: &World, cell: Cell) -> Option<CellFacts> {
    if !crate::places_phase::column_loaded(world, cell) {
        return None;
    }
    let id = world.get_block(cell.0, cell.1, cell.2);
    let author = world.author_at(cell.0, cell.1, cell.2).cloned();
    let kind = (id != block::AIR && world.is_placed(cell.0, cell.1, cell.2))
        .then(|| deed_kind_of_block(id))
        .filter(|k| *k == DeedKind::Tended || !cell_is_free(world, cell));
    Some(CellFacts { author, kind })
}


/// Nothing is judged where there is no turn (pace 0) or in Creative (T §7.2), or where no Place stands.
fn off(world: &World) -> bool {
    world.pace == 0 || world.places.creative || world.places.places.is_empty()
}

/// The key of the Place whose footprint holds `cell`, if any.
fn place_key_at(world: &World, cell: Cell) -> Option<PlaceKey> {
    world.places.place_at_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2)).map(|p| p.key)
}

/// A block `key` is recorded as the author of has just been placed or planted at `cell` (T §7.2).
/// Called beside every `World::record_author` call that names its actor (the local placement and
/// planting arms, `apply_edit_world` for a joiner, the Plan stamp), after the author is recorded.
/// `free` is the placement's own free decision (S2 passes `false`; S3 the decision it has just
/// made). Does nothing for a free placement, in Creative, with no pace, outside a standing Place, for
/// the founder or a member, or when the cell does not now read as a paid block (or crop or sapling)
/// recorded under `key`. Otherwise it makes the guest's pending row if it has none and adds the
/// cell to the row's seen set. `name` is the roster name now (only a row it makes takes it).
pub fn note_author(world: &mut World, cell: Cell, key: &AuthorKey, name: &str, free: bool) {
    if free || off(world) {
        return;
    }
    let Some(pk) = place_key_at(world, cell) else { return };
    let Some(facts) = cell_facts(world, cell) else { return };
    let Some(kind) = facts.kind.filter(|_| facts.author.as_ref() == Some(key)) else { return };
    let lived_day = world.use_record.lived_day();
    // `cell_facts` never reads the Place table, so it can come out while the set is pruned.
    let mut places = std::mem::take(&mut world.places);
    if let Some(place) = places.places.get_mut(&pk) {
        let qualifies = |c: Cell| cell_facts(world, c).map(|f| f.qualifies(key, kind));
        standing::note_placed(place, key, name, kind, cell, lived_day, &qualifies);
    }
    world.places = places;
}

/// An accepted hand edit by `by` is about to change `cell` (T §7.2): just before the change, at
/// every site that applies one, so the cell is read as it stands. Another player's seen set marks
/// it kept if it still qualifies; the guest's own edit takes it out. Not called for a transformation
/// (`use_edits::keeps_author`), which is no clearing.
pub fn note_cleared(world: &mut World, cell: Cell, by: &AuthorKey) {
    if off(world) {
        return;
    }
    let Some(pk) = place_key_at(world, cell) else { return };
    let held = world.places.places.get(&pk).is_some_and(|p| p.pending.values().any(|r| r.seen.kind_of(cell).is_some()));
    if !held {
        return;
    }
    let facts = cell_facts(world, cell);
    if let Some(place) = world.places.places.get_mut(&pk) {
        standing::cell_cleared(place, cell, by, facts.as_ref());
    }
}

/// `cells` left the world's hands without an identified actor, or were vacated or filled by a
/// movement (a piston, a fall), a Plan stamp or an operator's region command: they leave every seen
/// set, with no kept credit (T §7.2). Only cells actually vacated or filled, never a refused target.
pub fn forget_cells(world: &mut World, cells: &[Cell]) {
    if off(world) {
        return;
    }
    for &cell in cells {
        let Some(pk) = place_key_at(world, cell) else { continue };
        if let Some(place) = world.places.places.get_mut(&pk)
            && !place.pending.is_empty()
        {
            standing::forget_cell(place, cell);
        }
    }
}

/// A living body in the world and the name the roster shows for it (T §7.2).
#[derive(Clone, Debug)]
pub struct PresentName {
    pub pos: glam::Vec3,
    pub key: AuthorKey,
    pub name: String,
}

/// At each Places step: the name of every present body with a standing key, written into its member
/// row or pending row in the Place it stands in, when it changed (T §7.2).
pub fn refresh_names(world: &mut World, present: &[PresentName]) {
    if off(world) {
        return;
    }
    for who in present {
        let cell = (who.pos.x.floor() as i32, who.pos.y.floor() as i32, who.pos.z.floor() as i32);
        let Some(pk) = place_key_at(world, cell) else { continue };
        if let Some(place) = world.places.places.get_mut(&pk)
            && !place.removed()
        {
            standing::refresh_name(place, &who.key, &who.name);
        }
    }
}
