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
/// moved by a piston and is never lit (T §5, §7.5)? The Hearth and every Works block
/// (`works::is_works_block`: from S3 the Sawmill and the Stone Mill, from S5 the Bloomery; the Gas
/// Works joins by the same table), and from S9-1 the Great Works blocks keyed by id (the Foundation Stone,
/// a Keystone and the Work Plaque, `crate::works::is_work_keyed`). Blast resistance
/// (`explosion::blast_resistance`), the piston's pushable check (`piston::is_pushable`) and fire
/// (`hosted_server`'s FIRE-edit refusal and its Strict twin) read this and nothing else; the Works
/// blocks are also not `block::flammable`, so spread never takes them.
pub const fn is_cell_keyed(id: BlockId) -> bool {
    id == block::HEARTH || super::works::is_works_block(id) || crate::works::is_work_keyed(id)
}

/// The standing (not Removed) Place whose Hearth is this cell: a founded place's own Hearth, or
/// a village's hearth. A Hearth block no standing Place names is an ordinary block.
pub fn standing_hearth_at(places: &Places, cell: Cell) -> Option<&Place> {
    let (cx, cz) = (PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2));
    places.place_at_column(cx, cz).filter(|p| !p.removed() && p.hearth == Some(cell))
}

/// Does the cell hold stored items a stamp or a plaque must never destroy [D] (S3, review of C2,
/// 2026-11-18)? EVERY block that holds a player's items [D] (S3, review of C3b, 2026-11-18), not "what a
/// blast spills today": a chest block of any tier (a Commons Shelf included, opened or not: an unopened chest
/// has no `ChestData` yet, and a mill fills it), or any block entity at the cell that holds items (a chest's
/// data, a furnace in any lit state, a vendor's stock, an auction lot, a grave, a dispenser or dropper, a
/// composter, a campfire's food, an item frame), a Steam Generator that holds fuel, a Drying Rack that holds
/// a log, and a saved Latent Print (a recoverable Plan). An empty Steam Generator or Drying Rack holds nothing
/// to lose and is not a store. Signs, hives, tip jars and the other power devices hold no item stack and are
/// not containers here. The blast's spill (`explosion::spill_block_contents`) deletes the contents of most
/// of these today (a predating loss, left as it is in S3); the pin test
/// `the_stamp_predicate_recognises_every_item_holding_store` fixes THIS list, and records what a blast spills
/// beside it without ever deciding it.
pub fn holds_stored_items(world: &World, cell: Cell, block_here: BlockId) -> bool {
    use crate::world::BlockEntityData as E;
    let generator_has_fuel = world.power_device_at(cell).and_then(|d| d.fuel.as_ref()).is_some_and(|f| {
        [&f.input, &f.fuel, &f.output].into_iter().flatten().any(|s| s.count > 0)
    });
    generator_has_fuel
        || world.drying_racks.get(&cell).is_some_and(|r| r.occupied_slots() > 0)
        || world.latent_print_at(cell).is_some()
        || crate::chest::ChestTier::from_block(block_here).is_some()
        || matches!(
            world.block_entities.get(&cell),
            Some(
                E::Chest(_)
                    | E::Furnace(_)
                    | E::Vendor(_)
                    | E::Auction(_)
                    | E::Grave(_)
                    | E::Dispenser(_)
                    | E::Composter(_)
                    | E::Campfire(_)
                    | E::ItemFrame(_)
            )
        )
}

/// A Plan stamp skips, at no material cost (T §5.3, §7.5): a cell of the Plan that is a Hearth
/// (founding is by hand only); a cell already holding a Hearth, of any Place or none (a pace-0 or
/// operator-placed Hearth is skipped as a standing one is: it guards the block id itself, review of
/// C2, C2g); a cell holding a container (`holds_stored_items`, the same no-cost skip, so a stamp never
/// destroys stored items); a cell that already holds a Works block other than the one it would
/// stamp there (a mill placed ahead of the stamp is never erased, whatever the Plan has there: the
/// destination guard of the one predicate, `is_cell_keyed`'s Works half); and a Stone Mill of the
/// Plan whose cell has no natural stone under it (the one placement rule, on every path). The cell
/// that already holds exactly the Works block the Plan would stamp is not skipped but settled before
/// this is asked (`plan::tick_build`). Checked before any material is taken. `is_place_block` stays
/// Hearth-only, so a mill that is in the Plan remains buildable.
pub fn plan_skips(world: &World, plan_block: BlockId, cell: Cell, standing_block: BlockId) -> bool {
    plan_block == block::HEARTH
        || standing_block == block::HEARTH
        || holds_stored_items(world, cell, standing_block)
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
    guest_rule(world, cell, by, creative, true)
}

/// [`guest_may_not_break`] for a path that may NOT ask the Works judge [D] (S3, review of C2, 2026-11-18):
/// the exemption of the keyed blocks (a Works block has its own judge, `hearth::judge_works_break`) is
/// only right where that judge is asked afterwards. A `--no-lend` host's joiner edits are not judged by it
/// (`HostedServer::judge_hearth_edit` returns before `places_edit::judge`), so there the generic rule
/// answers for a mill, as it did before the mill was exempt. BRIDGE: delete with `--no-lend`.
pub fn guest_may_not_break_unjudged(world: &World, cell: Cell, by: Option<&AuthorKey>, creative: bool) -> bool {
    guest_rule(world, cell, by, creative, false)
}

fn guest_rule(world: &World, cell: Cell, by: Option<&AuthorKey>, creative: bool, works_judged: bool) -> bool {
    if creative || world.pace == 0 || world.places.creative || world.places.places.is_empty() {
        return false;
    }
    let Some(author) = world.author_at(cell.0, cell.1, cell.2) else {
        return false;
    };
    // The Hearth is exempt on every path (a guest's Hearth break keeps its own refusal); a Works block only
    // where its own judge is asked next.
    let here = world.get_block(cell.0, cell.1, cell.2);
    // Tier 3 S9-1: the Great Works blocks are keyed by their cell but have no judge of their own yet, so the
    // exemption is the Works machines' (`places::works::is_works_block`), not every keyed block.
    let exempt = here == block::HEARTH || (works_judged && super::works::is_works_block(here));
    if exempt || Some(author) == by {
        return false;
    }
    let Some(place) = world.places.place_at_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2)) else {
        return false;
    };
    !(is_founder(place, by) || is_member(place, by))
}
