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

/// Tier 3 S13 — `contacts` and the holders of this world's open `letters` (`letters::Letters::holders`): a
/// letter holder counts on the line list as a contact does, so a line may name them (D13), the lamp of the
/// line naming them is lit for them, and their Gate join is seated (D6). A holder is left out when blocked,
/// or when the household would not let an invite admit them (`online_admission::invite_may_admit`).
pub fn with_letters(contacts: &LineContacts, letters: &[[u8; 32]], blocked: &[[u8; 32]], approvals: &Approvals) -> LineContacts {
    let mut keys: Vec<Persona> = contacts.keys().to_vec();
    keys.extend(
        letters
            .iter()
            .filter(|pk| !blocked.contains(pk) && crate::online_admission::invite_may_admit(pk, approvals))
            .copied(),
    );
    LineContacts::from_keys(keys)
}

/// S11b (S12a-04) — the host's current Kin/Kith list read now from this machine's files, as a book push
/// makes it (`game_loop::push_book_to_hosted_world`): the book `source` names with its Signet blocks, and
/// the household's approvals for the persona signed in. Signet blocks that cannot be read count nobody
/// (R-J1b-2), as a push does. D6 reads it at a Gate join (`HostedServer::gate_line_for`).
pub fn read_line_contacts(source: &crate::persona_store::BookSource, letters: &[[u8; 32]]) -> LineContacts {
    read_line_contacts_with(source, &crate::persona_gate::approvals_now(), letters)
}

/// [`read_line_contacts`] with the household's approvals given (a test gives them, so no other test's
/// household counts; the book and its blocks are still read from `source`'s files).
///
/// Tier 3 S13: with this world's open `letters` (read now by the caller) through [`with_letters`] on the same
/// read, so a holder newly blocked or no longer approved counts for nothing at once (review, Codex major).
pub fn read_line_contacts_with(source: &crate::persona_store::BookSource, approvals: &Approvals, letters: &[[u8; 32]]) -> LineContacts {
    match crate::contacts::load_book_with_blocks(&source.stores()) {
        (book, SignetBlocks::Known(blocked)) => with_letters(&line_contacts(&book, &blocked, approvals), letters, &blocked, approvals),
        (_, SignetBlocks::Unreadable) => LineContacts::default(),
    }
}

/// D13 — set the line at `cell` to the contact row of `destination` in `book`, for `seat`. The row must be
/// one of the host's current Kin/Kith contacts ([`line_contacts`]); the line stores the row's persona key
/// and nothing else of it (no runtime key, no pet name).
#[cfg(test)]
pub fn set_line_from_book(
    world: &mut World,
    seat: Seat,
    cell: Cell,
    destination: &Persona,
    book: &[Contact],
    blocked: &[[u8; 32]],
    approvals: &Approvals,
) -> Result<u64, LineRefusal> {
    set_line_with_letters(world, seat, cell, destination, book, blocked, approvals, &[])
}

/// Tier 3 S13 — [`set_line_from_book`], where a holder of one of this world's open `letters` may be named
/// too ([`with_letters`]).
#[allow(clippy::too_many_arguments)] // the book's three reads, the letters, and the line
pub fn set_line_with_letters(
    world: &mut World,
    seat: Seat,
    cell: Cell,
    destination: &Persona,
    book: &[Contact],
    blocked: &[[u8; 32]],
    approvals: &Approvals,
    letters: &[[u8; 32]],
) -> Result<u64, LineRefusal> {
    let contacts = with_letters(&line_contacts(book, blocked, approvals), letters, blocked, approvals);
    let persona = crate::contacts::find(book, destination).map_or(*destination, |row| row.pubkey);
    gates::set_line_as(world, seat, cell, persona, &contacts)
}

/// [`set_line_from_book`] with this machine's book, blocks and household now. Signet blocks that cannot be
/// read refuse the line (a block exists and is not known: never the same as nobody).
///
/// Tier 3 S13: `letters` is this world's open letters (`letters::holders_at`), whose holders may be named too.
pub fn set_line_here(
    world: &mut World,
    seat: Seat,
    cell: Cell,
    destination: &Persona,
    letters: &[[u8; 32]],
) -> Result<u64, LineRefusal> {
    let (book, blocks) = crate::contacts::load_local_book_with_blocks();
    let SignetBlocks::Known(blocked) = blocks else {
        return Err(LineRefusal::NotAContact);
    };
    set_line_with_letters(world, seat, cell, destination, &book, &blocked, &crate::persona_gate::approvals_now(), letters)
}
