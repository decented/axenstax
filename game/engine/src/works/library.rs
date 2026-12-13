//! The Library's gift (Spec W §3.7a): a shelf with room for so many drawings.
//!
//! It differs from every other gift in one way (rule 7): a quiet place keeps it. Copying goes on at a price and
//! nothing can be added, so [`standing`] answers what stands and whether the place is alive, separately. The
//! drawings and the rules for leaving and copying one are `library_shelf`'s; [`at_plaque`] is where the two meet.

use super::def::{self, GiftKind, LIBRARY};
use super::{library_shelf, raise};
use crate::places::state::{Cell, PlaceKey};
use crate::world::World;

/// The shelf of a Library that stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shelf {
    /// How many drawings it holds: 16 for a lesser Library, 64 for a full one.
    pub capacity: u8,
    /// Is the place alive? A quiet place's shelf can still be copied from, for paper, and takes nothing new.
    pub alive: bool,
}

/// The shelf of the raised Library standing in `place`, whatever world it is opened in. `None` when there is none:
/// never begun, still being raised, its Cornerstone gone, or a later place at the key. `None` says nothing about
/// drawings already kept, which wait for the next Library there; nothing may be dropped because of it. The
/// Cornerstone's chunk must be loaded, as for every gift.
pub fn standing(world: &World, place: PlaceKey) -> Option<Shelf> {
    let (size, alive) = raise::standing(world, place, LIBRARY)?;
    let gift = raise::gift_of(def::work(LIBRARY)?, size).filter(|g| g.kind == GiftKind::Shelf)?;
    Some(Shelf { capacity: gift.drawings, alive })
}

/// The Library whose plaque stands at `cell`, as its shelf's rules ask for it. `None` for any other cell, and for a
/// Library that does not stand ([`standing`]).
pub fn at_plaque(world: &World, cell: Cell) -> Option<library_shelf::Library> {
    let w = world.works.get(super::plaque::at_plaque(world, cell)?)?;
    if w.id != LIBRARY {
        return None;
    }
    let shelf = standing(world, w.place)?;
    let at = library_shelf::ShelfAt { place: w.place, incarnation: w.incarnation };
    Some(library_shelf::Library { at, standing: true, alive: shelf.alive, capacity: usize::from(shelf.capacity) })
}
