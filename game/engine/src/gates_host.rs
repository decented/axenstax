//! Tier 3 S12a (D5, D13) — the lines and this machine's book: who the host's current Kin/Kith contacts are
//! ([`line_contacts`], pushed to a hosted world with every book push and read by the lamp and D6), and the
//! one setter both host paths call ([`set_line_from_book`]: a plain local world and a lending host).
//!
//! The rule is `gates`' (cross-platform); this module only reads the book, which is native-only. A row's
//! runtime key and pet name never leave here: the line takes the row's persona key alone (D2, D5).
#![cfg(not(target_arch = "wasm32"))]

use crate::contacts::{Contact, SignetBlocks};
use crate::gates::{self, Cell, LineContacts, LineRefusal, Persona, Seat};
use crate::online_admission::{counts, Approvals};
use crate::world::World;

/// The host's current Kin/Kith contacts that count: the book's rule (`online_admission::counts`: the play
/// rule and household approval), minus every block. Persona keys only.
pub fn line_contacts(book: &[Contact], blocked: &[[u8; 32]], approvals: &Approvals) -> LineContacts {
    LineContacts::from_keys(
        book.iter()
            .filter(|c| counts(c, approvals) && !blocked.contains(&c.pubkey))
            .map(|c| c.pubkey)
            .collect(),
    )
}

/// D13 — set the line at `cell` to the contact row of `destination` in `book`, for `seat`. The row must be
/// one of the host's current Kin/Kith contacts ([`line_contacts`]); the line stores the row's persona key
/// and nothing else of it (no runtime key, no pet name).
// BRIDGE: the one production caller is the arch window (J3b); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
pub fn set_line_from_book(
    world: &mut World,
    seat: Seat,
    cell: Cell,
    destination: &Persona,
    book: &[Contact],
    blocked: &[[u8; 32]],
    approvals: &Approvals,
) -> Result<u64, LineRefusal> {
    let contacts = line_contacts(book, blocked, approvals);
    let persona = crate::contacts::find(book, destination).map_or(*destination, |row| row.pubkey);
    gates::set_line_as(world, seat, cell, persona, &contacts)
}

/// [`set_line_from_book`] with this machine's book, blocks and household now. Signet blocks that cannot be
/// read refuse the line (a block exists and is not known: never the same as nobody).
// BRIDGE: the one production caller is the arch window (J3b); remove the allow then.
#[cfg_attr(not(test), allow(dead_code))]
pub fn set_line_here(world: &mut World, seat: Seat, cell: Cell, destination: &Persona) -> Result<u64, LineRefusal> {
    let (book, blocks) = crate::contacts::load_local_book_with_blocks();
    let SignetBlocks::Known(blocked) = blocks else {
        return Err(LineRefusal::NotAContact);
    };
    set_line_from_book(world, seat, cell, destination, &book, &blocked, &crate::persona_gate::approvals_now())
}
