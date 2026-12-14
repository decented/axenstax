//! A Library's shelf for a joined seat (Spec W §3.7a): the body packet 85 carries, and a drawing taken down.
//! Leaving one is `shelf_leave`'s (packet 86), and a copy is a plaque copy's read and take under another subject
//! (`plan_body`). The rules are `works::library_shelf`'s; nothing here decides what a shelf allows.

use super::*;
use crate::item_actions::ItemNote;
use crate::works::library_shelf::{self, view, Library, ShelfRefusal};
use crate::works_wire::{OfferKeys, WorkBody, WorkTarget};

impl HostedServer {
    /// The Library whose plaque stands at `cell`, read now.
    pub(super) fn library_at(&self, cell: [i32; 3]) -> Option<Library> {
        crate::works::library::at_plaque(&self.server.world, (cell[0], cell[1], cell[2]))
    }

    /// Does this server save the world itself, so that it can tell a visitor their drawing is in the save? A Keep and a
    /// dedicated server do. A host's world is saved by its own client, in its own time.
    pub(super) fn saves_its_own_world(&self) -> bool {
        stays_on_without_its_owner(self.host_world, self.num_local_players)
    }

    /// The shelf of the Library whose plaque is at `cell`, as joiner `i` sees it, with the offer behind its rows and the
    /// Place's incarnation.
    pub(super) fn shelf_body(&self, i: usize, cell: [i32; 3]) -> Option<(WorkBody, OfferKeys, u32)> {
        let library = self.library_at(cell)?;
        // A Strict seat takes and leaves nothing here, so it is shown nothing of its own to take down.
        let strict = self.strict_slot(i);
        let persona = self.server.players.get(i)?.verified_pubkey.filter(|_| !strict);
        let who = view::Looker {
            persona: persona.as_ref(),
            owner: !strict && self.owns_shelves(i),
            here: false,
            creative: self.hearth_creative(),
            barred: if strict {
                Some(view::LOOK_ONLY)
            } else {
                (!self.saves_its_own_world()).then_some(view::LEAVE_WHERE_ALWAYS_ON)
            },
        };
        let (shelf, designs) = view::shelf(&self.server.world, &library, &who).ok()?;
        Some((WorkBody::Shelf(shelf), OfferKeys { designs, ..OfferKeys::default() }, library.at.incarnation))
    }

    /// Is joiner `i` this world's owner, as this server knows it? Only a server paired with its operator can tell, and
    /// only over a join bound to its channel (`has_operator_privileges`). A dedicated server takes WebSocket joins, which
    /// carry no such binding, and a Keep is never told whose it is. So today neither knows its owner in play: the owner
    /// takes a drawing down with the world open on their own computer.
    #[cfg(not(target_arch = "wasm32"))]
    fn owns_shelves(&self, i: usize) -> bool {
        self.operator_pubkey().is_some_and(|op| self.has_operator_privileges(i, op))
    }

    #[cfg(target_arch = "wasm32")]
    fn owns_shelves(&self, _i: usize) -> bool {
        false
    }

    /// `WorkItemOp::TakeDown`: the drawing at `slot` of the shelf joiner `i` has open under `opening` (its offer already
    /// checked) comes down, for the persona who left it or the owner. The world is saved at once and the drawing is put
    /// back if nothing was saved. Where a host's client saves the world, it comes down now and is saved with everything else.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn take_drawing_down(&mut self, i: usize, opening: u32, slot: u8) -> Result<(), ItemNote> {
        let open = self.work_slots.get(i).and_then(|s| s.open()).filter(|o| o.opening == opening).ok_or(ItemNote::LookAgain)?;
        let (target, incarnation) = (open.target, open.incarnation);
        let design = *open.designs.get(usize::from(slot)).ok_or(ItemNote::LookAgain)?;
        let Some(target @ WorkTarget::Shelf(cell)) = target else { return Err(ItemNote::LookAgain) };
        if !self.work_view_stands(i, target) || self.plan_read_not_now(i) {
            return Err(ItemNote::LookAgain);
        }
        let library = self.library_at(cell).filter(|l| l.at.incarnation == incarnation).ok_or(ItemNote::LookAgain)?;
        let persona = self.server.players.get(i).and_then(|sp| sp.verified_pubkey).ok_or(ItemNote::SignInToHelp)?;
        let who = if self.owns_shelves(i) { library_shelf::Remover::Owner } else { library_shelf::Remover::Persona(persona) };
        // Every press writes the world, so it costs what an upload does, and it waits its turn among every seat's. A
        // press that came too soon is free.
        let now = self.server_tick;
        if self.saves_its_own_world() && !self.plan_uploads.shelf_may_save(now) {
            return Err(ItemNote::InAMoment);
        }
        if !self.upload_seat(i).is_some_and(|s| s.bucket.try_take(1, now)) {
            return Err(ItemNote::InAMoment);
        }
        let taken = library_shelf::take_down(&mut self.server.world, library.at, &design, who).map_err(|why| match why {
            ShelfRefusal::NotAllowed => ItemNote::NotYourDrawing,
            _ => ItemNote::LookAgain,
        })?;
        if self.saves_its_own_world() {
            let began = std::time::Instant::now();
            let saved = self.server.save_landed();
            self.plan_uploads.shelf_saved(now, began.elapsed());
            if let Err(why) = saved {
                log::error!("A drawing stays on its Library's shelf: the world was not saved: {why}");
                library_shelf::put_back(&mut self.server.world, taken);
                return Err(ItemNote::DrawingStays);
            }
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn take_drawing_down(&mut self, _i: usize, _opening: u32, _slot: u8) -> Result<(), ItemNote> {
        Err(ItemNote::LookAgain)
    }
}
