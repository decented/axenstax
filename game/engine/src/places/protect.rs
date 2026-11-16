//! What a place protects (Tier 3 spec §7.5): the Place blocks.
//!
//! The Hearth, and from S3 the Works blocks, hold against every blast, piston and fire, and
//! are never moved or burnt whoever asks. Every engine path that destroys or moves a block asks
//! [`is_place_block`] (one predicate; S3 adds its ids here and nowhere else) and, where the
//! question is "does a standing Place name this cell", [`standing_hearth_at`].

use super::state::{Cell, Place, PlaceKey, Places};
use crate::block::{self, BlockId};

/// Is this one of the blocks a place protects: a Hearth now, the Works blocks from S3?
pub const fn is_place_block(id: BlockId) -> bool {
    id == block::HEARTH
}

/// The standing (not Removed) Place whose Hearth is this cell: a founded place's own Hearth, or
/// a village's hearth. A Hearth block no standing Place names is an ordinary block.
pub fn standing_hearth_at(places: &Places, cell: Cell) -> Option<&Place> {
    let (cx, cz) = (PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2));
    places.place_at_column(cx, cz).filter(|p| !p.removed() && p.hearth == Some(cell))
}

/// A Plan stamp skips a cell of the Plan that is a Hearth (founding is by hand only), and a
/// cell already holding a standing Place's Hearth, at no material cost (T §7.5).
pub fn plan_skips(places: &Places, plan_block: BlockId, cell: Cell, standing_block: BlockId) -> bool {
    plan_block == block::HEARTH || (standing_block == block::HEARTH && standing_hearth_at(places, cell).is_some())
}
