//! Writing that other players can read (signs and books) sits behind the same rules as typed chat.
//!
//! A sign or a book is a way to put words in front of other players, so it is treated as chat
//! (Spec 08 §9.7, the world-chat foundation's "What counts as chat"). One gate for both:
//!
//! * **Who may write** ([`write_refusal`]): a seat whose typed chat is allowed, asked of the same
//!   resolver typed chat uses (`chat_rules::send_refusal_now`: the household's typed-chat limit,
//!   the guardian policy file, and "a seat with no persona has no chat" on a shared screen). A
//!   joined seat never writes: a sign's text and a book's pages only ever start on the machine
//!   that owns the world, under that household's rules (a joiner has no wire to send them on).
//! * **Who may read** ([`Reader::shows`]): a screen whose chat level is `Blocked` sees no words
//!   another player wrote, only its own and the game's (the chat receive filter's rule at
//!   `Blocked`). Words whose writer is not on record (a sign from before writers were kept) count
//!   as another player's.
//!
//! The web build has no persona and no chat: there, writing stays on the device (nothing is sent),
//! the writer is not recorded, and nothing is hidden.

use serde::{Deserialize, Serialize};

/// The writer of a sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Writer {
    /// The game's own words (a trial's signs).
    Game,
    /// A persona, by its public key.
    Persona([u8; 32]),
}

/// Writing is off for this seat (the household's typed-chat limit, or the guardian policy file).
pub const WRITING_OFF: &str = "Writing is off on this computer.";
/// A seat with no persona is playing on this screen.
pub const WRITING_OFF_SHARED: &str = "Writing is off while someone who isn't signed in is playing on this screen.";
/// A joined seat: signs and books are written on the host's own screen.
pub const WRITING_JOINED: &str = "Signs and books are written on the host's own screen.";
/// Shown in place of words another player wrote, for a screen whose chat is off.
pub const OTHERS_HIDDEN: &str = "Writing from other players is hidden.";

/// What the typed-chat resolver says about this screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatSays {
    /// Typed chat is allowed.
    Open,
    /// Typed chat is off for this seat.
    Off,
    /// A seat with no persona is playing on this screen.
    SharedScreen,
}

/// Why a seat may not write a sign or a book now, if it may not.
pub fn write_refusal(chat: ChatSays, joined: bool) -> Option<&'static str> {
    if joined {
        return Some(WRITING_JOINED);
    }
    match chat {
        ChatSays::Open => None,
        ChatSays::Off => Some(WRITING_OFF),
        ChatSays::SharedScreen => Some(WRITING_OFF_SHARED),
    }
}

/// What a screen may read of other players' writing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Reader {
    /// The screen's chat level is `Blocked`.
    pub blocked: bool,
    /// The screen's own persona (its own writing is always shown).
    pub me: Option<[u8; 32]>,
}

impl Reader {
    /// Whether words by `writer` are shown. `None`: the writer is not on record, read as another
    /// player's.
    pub fn shows(&self, writer: Option<&Writer>) -> bool {
        if !self.blocked {
            return true;
        }
        match writer {
            Some(Writer::Game) => true,
            Some(Writer::Persona(k)) => self.me.as_ref() == Some(k),
            None => false,
        }
    }

    /// Whether a book's words are shown: a blank book hides nothing.
    pub fn shows_book(&self, book: &crate::book::BookData) -> bool {
        (book.is_blank() && book.title.as_deref().is_none_or(|t| t.trim().is_empty()))
            || self.shows(book.writer.map(Writer::Persona).as_ref())
    }
}

/// The typed-chat resolver's answer for this machine now, for a screen of `seats` seats.
#[cfg(not(target_arch = "wasm32"))]
pub fn chat_says_now(seats: usize) -> ChatSays {
    match crate::chat_rules::send_refusal_now(seats) {
        None => ChatSays::Open,
        Some(r) if r == crate::chat_rules::SHARED_SCREEN => ChatSays::SharedScreen,
        Some(_) => ChatSays::Off,
    }
}

/// The web build: no chat and no persona; writing stays on the device.
#[cfg(target_arch = "wasm32")]
pub fn chat_says_now(_seats: usize) -> ChatSays {
    ChatSays::Open
}

/// The persona writing on this screen now (seat 0's, signed in), as a writer key. `None` on the web.
#[cfg(not(target_arch = "wasm32"))]
pub fn writer_now() -> Option<[u8; 32]> {
    crate::save::current_owner_pubkey()
        .and_then(|hex| nostr::PublicKey::from_hex(&hex).ok())
        .map(|pk| pk.to_bytes())
}

#[cfg(target_arch = "wasm32")]
pub fn writer_now() -> Option<[u8; 32]> {
    None
}

/// This screen's reader now: `Blocked` exactly when typed chat would hear nothing
/// (`chat_rules::screen_level`).
#[cfg(not(target_arch = "wasm32"))]
pub fn reader_now(seats: usize) -> Reader {
    use crate::admin::{AdminPaths, HouseholdStore};
    let screen = crate::chat_rules::Screen::now(seats);
    let file = screen.owner.and_then(|pk| crate::charter::file_entry(&pk.to_bytes()));
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    let level = crate::chat_rules::screen_level(store.household(), &screen, file, crate::keeps::unix_now());
    Reader { blocked: level == crate::comms::CommsLevel::Blocked, me: screen.owner.map(|pk| pk.to_bytes()) }
}

#[cfg(target_arch = "wasm32")]
pub fn reader_now(_seats: usize) -> Reader {
    Reader::default()
}

/// How often, in ticks, a screen's reader is read again for the sign readout (once a second).
pub const READER_REFRESH_TICKS: u64 = 20;

thread_local! {
    static READER_CACHE: std::cell::Cell<Option<(usize, u64, Reader)>> = const { std::cell::Cell::new(None) };
}

/// [`reader_now`], read at most once a [`READER_REFRESH_TICKS`] per screen shape: the sign readout
/// asks every frame, and the household lives in files.
pub fn reader_cached(seats: usize, tick: u64) -> Reader {
    READER_CACHE.with(|c| match c.get() {
        Some((n, at, r)) if n == seats && tick.wrapping_sub(at) < READER_REFRESH_TICKS => r,
        _ => {
            let r = reader_now(seats);
            c.set(Some((seats, tick, r)));
            r
        }
    })
}

/// The text a reader sees on a sign: the words, or [`OTHERS_HIDDEN`] in their place.
pub fn sign_text_for<'a>(reader: &Reader, sign: &'a crate::sign::SignData) -> &'a str {
    if sign.text.trim().is_empty() || reader.shows(sign.writer.as_ref()) {
        &sign.text
    } else {
        OTHERS_HIDDEN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::BookData;

    const ME: [u8; 32] = [1; 32];
    const YOU: [u8; 32] = [2; 32];

    #[test]
    fn the_gate_is_the_same_for_signs_and_books() {
        assert_eq!(write_refusal(ChatSays::Open, false), None);
        assert_eq!(write_refusal(ChatSays::Off, false), Some(WRITING_OFF));
        assert_eq!(write_refusal(ChatSays::SharedScreen, false), Some(WRITING_OFF_SHARED));
        for chat in [ChatSays::Open, ChatSays::Off, ChatSays::SharedScreen] {
            assert_eq!(write_refusal(chat, true), Some(WRITING_JOINED), "a joined seat never writes");
        }
    }

    #[test]
    fn a_blocked_reader_sees_only_its_own_and_the_games_words() {
        let open = Reader { blocked: false, me: Some(ME) };
        let blocked = Reader { blocked: true, me: Some(ME) };
        for w in [None, Some(Writer::Game), Some(Writer::Persona(ME)), Some(Writer::Persona(YOU))] {
            assert!(open.shows(w.as_ref()), "an open reader sees everything");
        }
        assert!(blocked.shows(Some(&Writer::Persona(ME))));
        assert!(blocked.shows(Some(&Writer::Game)));
        assert!(!blocked.shows(Some(&Writer::Persona(YOU))));
        assert!(!blocked.shows(None), "a writer not on record is another player");
        let nobody = Reader { blocked: true, me: None };
        assert!(!nobody.shows(Some(&Writer::Persona(ME))));
    }

    #[test]
    fn the_reading_rule_holds_for_signs() {
        let blocked = Reader { blocked: true, me: Some(ME) };
        let mut s = crate::sign::SignData::new();
        s.set_text("Hello from over there");
        assert_eq!(sign_text_for(&blocked, &s), OTHERS_HIDDEN, "no writer on record: another player's");
        s.writer = Some(Writer::Persona(YOU));
        assert_eq!(sign_text_for(&blocked, &s), OTHERS_HIDDEN);
        s.writer = Some(Writer::Persona(ME));
        assert_eq!(sign_text_for(&blocked, &s), "Hello from over there", "its own writing");
        s.writer = Some(Writer::Game);
        assert_eq!(sign_text_for(&blocked, &s), "Hello from over there", "the game's words");
        s.writer = Some(Writer::Persona(YOU));
        assert_eq!(sign_text_for(&Reader { blocked: false, me: Some(ME) }, &s), "Hello from over there");
    }

    #[test]
    fn the_reading_rule_holds_for_books() {
        let blocked = Reader { blocked: true, me: Some(ME) };
        let mut mine = BookData::blank();
        mine.write_page(0, "mine", Some(&ME)).unwrap();
        let mut yours = BookData::blank();
        yours.write_page(0, "yours", Some(&YOU)).unwrap();
        yours.sign("Yours", Some(&YOU)).unwrap();
        assert!(blocked.shows_book(&mine));
        assert!(!blocked.shows_book(&yours));
        assert!(blocked.shows_book(&BookData::blank()), "a blank book hides nothing");
        assert!(Reader { blocked: false, me: Some(ME) }.shows_book(&yours));
    }
}
