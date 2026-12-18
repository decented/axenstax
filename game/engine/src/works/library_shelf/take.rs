//! A local seat's copy from a shelf (Spec W §3.7a rules 2, 3 and 7): a plaque copy's payment and store
//! (`plan_copy::take_local`) for the drawing the window names.

use super::{copy_source, view, Library};
use crate::item::{Item, ItemStack};
use crate::plan::PlanData;
use crate::plan_copy::{debit, paper_at, CopyRefusal, Seat};
use crate::plan_tables::DesignHash;
use crate::world::World;

/// `seat` takes a copy of the drawing of `design`, under the price its window showed (`shown_free`). The body is stored
/// before anything is paid, and nothing changes unless every step passes. The caller has asked the world's refused
/// marks. The copy taken comes back, for the seat's folio.
pub fn take_local(world: &mut World, library: &Library, seat: Seat<'_>, design: &DesignHash, shown_free: bool) -> Result<PlanData, CopyRefusal> {
    if !seat.may_take() {
        return Err(CopyRefusal::NotNow);
    }
    let free = view::is_free(library, seat.mode.is_creative());
    let copy = copy_source(world, library, design).map_err(|_| CopyRefusal::LookAgain)?;
    let slot = seat.slot;
    if slot.inventory.free_slot_count() == 0 {
        return Err(CopyRefusal::NoRoom);
    }
    if shown_free && !free {
        return Err(CopyRefusal::LookAgain);
    }
    let paper = if free { None } else { Some(paper_at(slot).ok_or(CopyRefusal::NoPaper)?) };
    if let Err(error) = crate::plan_store::remember_checked(&copy, 0) {
        log::warn!("Could not store a drawing from a Library: {error}");
        return Err(CopyRefusal::NotSaved);
    }
    if let Some(at) = paper {
        debit(slot, at);
    }
    let left = slot.inventory.add_item(ItemStack { item: Item::Plan(Box::new(copy.clone())), count: 1 });
    debug_assert!(left.is_none(), "room was judged before payment");
    Ok(copy)
}
