//! What a Library shelf's window shows (Spec W §3.7a rules 4, 6 and 7), for a local seat and for packet 85 alike:
//! the drawings by name, what a copy costs now, and what the person looking may leave or take down. It names nobody
//! and counts nothing but the shelf's own room.

use super::{has_room, limits, list, price, Library, Price, ShelfRefusal};
use crate::plan_tables::DesignHash;
use crate::works_wire::{text, Shelf, ShelfRow, MAX_SHELF_ROWS};
use crate::world::World;

/// Said while the place is quiet.
pub const QUIET: &str = "This place is quiet. Every drawing stays, and a copy takes 1 Blueprint Paper. More can be left when it wakes.";
/// Said to someone who is not signed in.
pub const SIGN_IN_TO_LEAVE: &str = "Sign in to leave a drawing of your own.";
/// Said to a visitor in a world whose host saves it, not its server: nothing could tell them their drawing was kept.
pub const LEAVE_WHERE_ALWAYS_ON: &str = "Visitors leave drawings here while this world runs on a Keep or a dedicated server.";
/// Said to a seat that can look, and take and leave nothing (a Strict seat).
pub const LOOK_ONLY: &str = "Copies and drawings here are for the host's own screen for now.";

/// Who is looking.
#[derive(Clone, Copy, Debug, Default)]
pub struct Looker<'a> {
    /// The persona the authority verified, if there is one.
    pub persona: Option<&'a [u8; 32]>,
    /// The world's owner, who may take any drawing down (rule 5).
    pub owner: bool,
    /// At the computer that keeps the world, where nobody is held to half of a shelf.
    pub here: bool,
    /// Copies cost nothing wherever this looker is (Creative).
    pub creative: bool,
    /// Why this looker can leave nothing here, whatever the shelf would say.
    pub barred: Option<&'static str>,
}

/// Is a copy at `library` free for a looker who is `creative`?
pub fn is_free(library: &Library, creative: bool) -> bool {
    creative || price(library) == Price::Free
}

/// The shelf at `library` as `who` sees it, and the designs behind its rows in the order shown.
pub fn shelf(world: &World, library: &Library, who: &Looker<'_>) -> Result<(Shelf, Vec<DesignHash>), ShelfRefusal> {
    let mut drawings = list(world, library, who.persona)?;
    drawings.truncate(MAX_SHELF_ROWS);
    let designs = drawings.iter().map(|d| d.design).collect();
    let rows = drawings
        .into_iter()
        .map(|d| ShelfRow { design: d.design, name: text(&d.name), after: d.after.as_deref().map(text), yours: d.yours || who.owner })
        .collect();
    let room = has_room(world, library);
    let why = if !library.alive {
        // The quiet line says it.
        None
    } else if who.barred.is_some() {
        who.barred
    } else if who.persona.is_none() {
        Some(SIGN_IN_TO_LEAVE)
    } else if !room {
        Some(ShelfRefusal::ShelfFull.words())
    } else if !who.here && who.persona.is_some_and(|p| !limits::visitor_has_room(world, library, p)) {
        Some(ShelfRefusal::MakersShare.words())
    } else {
        None
    };
    let shelf = Shelf {
        rows: crate::action_wire::BoundedList::new(rows).expect("truncated to the bound"),
        free: is_free(library, who.creative),
        quiet: (!library.alive).then(|| text(QUIET)),
        room: text(&format!("The shelf has room for {} drawings.", library.capacity)),
        may_leave: library.alive && room && why.is_none(),
        note: why.map(text),
    };
    Ok((shelf, designs))
}
