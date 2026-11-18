//! What a place protects (Tier 3 spec §7.5): the Place blocks, and what a blast or a flame spares.
//!
//! The Hearth, and from S3 the Works blocks, hold against every blast, piston and fire, and
//! are never moved or burnt whoever asks. Every engine path that destroys or moves a block asks
//! [`is_cell_keyed`] (one predicate; the later Works blocks add their ids here and nowhere else),
//! [`is_place_block`] (the Hearth alone) where the question is the Plan skip, and, where the
//! question is "does a standing Place name this cell", [`standing_hearth_at`].
//!
//! The one predicate for an authored block against blasts and flames is [`spares`]: every blast
//! (`explosion::resolve_blast`), every ignition (`FireSystem::ignite`), the spread step of
//! `FireSystem::tick`, a hand strike's refusal and a joiner's `FIRE` edit ask it, and nothing
//! else decides. Against a guest's hands the one predicate is [`guest_may_not_break`] (the guest
//! rule, T §7.5): a joiner's break (`remote_authored_allows`), a seat's (the local break path and
//! `commons_blocks_local_edit`) and a Plan stamp ask it.

use super::standing::{is_founder, is_member};
use super::state::{Cell, Place, PlaceKey, Places};
use crate::authorship::AuthorKey;
use crate::block::{self, BlockId};
use crate::world::World;

/// Is this the Hearth, the one block a Plan never stamps and the plaque never replaces (T §7.5)?
/// The Hearth only: the Plan skip reads this, and a Works block is not skipped by it (a Works cell
/// has its own placement rule, and `plan_skips` holds it). What blasts, pistons and fire read is
/// [`is_cell_keyed`].
pub const fn is_place_block(id: BlockId) -> bool {
    id == block::HEARTH
}

/// Is this a block whose state is keyed by its cell, so that it holds against every blast, is never
/// moved by a piston and is never lit (T §5, §7.5)? The Hearth, and from S3 the Sawmill and the
/// Stone Mill (the Bloomery and the Gas Works join it later). Blast resistance
/// (`explosion::blast_resistance`), the piston's pushable check (`piston::is_pushable`) and fire
/// (`hosted_server`'s FIRE-edit refusal and its Strict twin) read this and nothing else; the Works
/// blocks are also not `block::flammable`, so spread never takes them.
pub const fn is_cell_keyed(id: BlockId) -> bool {
    id == block::HEARTH || id == block::SAWMILL || id == block::STONE_MILL
}

/// The standing (not Removed) Place whose Hearth is this cell: a founded place's own Hearth, or
/// a village's hearth. A Hearth block no standing Place names is an ordinary block.
pub fn standing_hearth_at(places: &Places, cell: Cell) -> Option<&Place> {
    let (cx, cz) = (PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2));
    places.place_at_column(cx, cz).filter(|p| !p.removed() && p.hearth == Some(cell))
}

/// A Plan stamp skips, at no material cost (T §5.3, §7.5): a cell of the Plan that is a Hearth
/// (founding is by hand only); a cell already holding a standing Place's Hearth; a cell that already
/// holds a Works block (a mill placed ahead of the stamp is never erased, whatever the Plan has
/// there: the destination guard of the one predicate, `is_cell_keyed`'s Works half); and a Stone
/// Mill of the Plan whose cell has no natural stone under it (the one placement rule, on every path).
/// Checked before any material is taken. `is_place_block` stays Hearth-only, so a mill that is in
/// the Plan remains buildable.
pub fn plan_skips(world: &World, plan_block: BlockId, cell: Cell, standing_block: BlockId) -> bool {
    plan_block == block::HEARTH
        || (standing_block == block::HEARTH && standing_hearth_at(&world.places, cell).is_some())
        || (super::works::is_works_block(standing_block) && standing_block != plan_block)
        || super::works::placement_refusal(world, plan_block, cell).is_some()
}

/// Does a blast or a flame at `cell`, lit by `by`, leave the block there standing (T §7.5)? True
/// when the world has a pace and is in Survival (`World::places.creative` is false), the cell lies
/// inside a Place (of any kind: a Place whose Hearth was broken keeps its footprint and its rows
/// until it is forgotten), holds a block with a recorded author, and `by` is neither that Place's
/// founder nor one of its members. `None` is never of a place. Asked per affected cell, of that
/// cell's own Place, at the moment the blast or flame resolves.
pub fn spares(world: &World, cell: Cell, by: Option<&AuthorKey>) -> bool {
    if world.pace == 0 || world.places.creative || world.places.places.is_empty() {
        return false;
    }
    if world.author_at(cell.0, cell.1, cell.2).is_none() {
        return false;
    }
    let Some(place) = world.places.place_at_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2)) else {
        return false;
    };
    !(is_founder(place, by) || is_member(place, by))
}

/// The guest rule (T §7.5, J24): "Inside a place, in Survival, a guest may place blocks but may not
/// break, harvest, blast or burn a block another player placed; people of the place may." True when
/// `by` (the standing key of whoever acts, `None` for a joiner with no verified key or a build whose
/// starter is unknown) may not break or build over the block at `cell`: the world has a pace and is
/// in Survival (`creative` is the asking path's play mode, which is also read from
/// `World::places.creative`), the cell lies inside a Place (of any kind, as [`spares`]), holds a block
/// with a recorded author who is somebody else, and `by` is neither that Place's founder nor one of
/// its members. A guest's own block and every natural block are free. The Hearth and the Works blocks
/// are not judged here: each has its own rule (`places_edit::judge`, §3.1), which a caller asks
/// next, so a guest's Hearth break keeps its own refusal.
pub fn guest_may_not_break(world: &World, cell: Cell, by: Option<&AuthorKey>, creative: bool) -> bool {
    if creative || world.pace == 0 || world.places.creative || world.places.places.is_empty() {
        return false;
    }
    let Some(author) = world.author_at(cell.0, cell.1, cell.2) else {
        return false;
    };
    if is_cell_keyed(world.get_block(cell.0, cell.1, cell.2)) || Some(author) == by {
        return false;
    }
    let Some(place) = world.places.place_at_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2)) else {
        return false;
    };
    !(is_founder(place, by) || is_member(place, by))
}
