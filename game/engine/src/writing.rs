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
//! * **Who may read** ([`Reader::shows`]): typed chat's receive filter, applied to the writer. A
//!   screen whose chat level is `Blocked` sees no words another player wrote, only its own and the
//!   game's; at `Approved` it sees the words of writers its chat would hear, and none whose writer
//!   cannot be judged (not on record, or a joiner's view, which never names the writer); at
//!   `Anyone` it sees everything.
//! * **When**: the gate and the reader are asked again while an editor is open
//!   ([`refusal_cached`], [`reader_cached`]), and an editor closes, its draft unsaved, when the
//!   seats or the persona change ([`WriteSession`]). Words become readable by others only when a
//!   draft is published (the sign editor's or the book window's Done, or signing), and the guardian
//!   copy is queued then.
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
/// A joined seat's capture: its Plan keeps the name the capture gave it.
pub const PLAN_NAME_JOINED: &str = "You can't name a Plan in someone else's world.";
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

/// How much of other players' writing a screen may read: typed chat's receive level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ReadLevel {
    /// Typed chat hears anyone: every writing is shown.
    #[default]
    Anyone,
    /// Typed chat hears approved contacts only: writing by them is shown, and writing whose writer
    /// cannot be judged here (not on record, or a joiner's view that names no writer) is hidden.
    Approved,
    /// Typed chat hears nobody: only this screen's own and the game's words are shown.
    Blocked,
}

/// What a screen may read of other players' writing: typed chat's receive filter
/// (`chat_rules::Hearing::keeps`) applied to the writer of a sign or a book.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Reader {
    /// The screen's chat level.
    pub level: ReadLevel,
    /// The screen's own persona (its own writing is always shown).
    pub me: Option<[u8; 32]>,
    /// At `Approved`: the keys typed chat would hear (contacts above stranger, with the household's
    /// approval where it is needed).
    pub heard: Vec<[u8; 32]>,
}

impl Reader {
    /// A reader that sees everything (the web build, and a screen whose chat hears anyone).
    pub fn open(me: Option<[u8; 32]>) -> Self {
        Reader { level: ReadLevel::Anyone, me, heard: Vec::new() }
    }

    /// A reader whose chat hears nobody.
    pub fn blocked(me: Option<[u8; 32]>) -> Self {
        Reader { level: ReadLevel::Blocked, me, heard: Vec::new() }
    }

    /// A reader whose chat hears `heard` only.
    pub fn approved(me: Option<[u8; 32]>, heard: Vec<[u8; 32]>) -> Self {
        Reader { level: ReadLevel::Approved, me, heard }
    }

    /// Whether the screen's chat is off.
    pub fn is_blocked(&self) -> bool {
        self.level == ReadLevel::Blocked
    }

    /// Whether words by `writer` are shown. `None`: the writer is not on record (or not sent), so
    /// it cannot be judged: shown only to a reader that hears anyone.
    pub fn shows(&self, writer: Option<&Writer>) -> bool {
        match writer {
            Some(Writer::Game) => true,
            Some(Writer::Persona(k)) if self.me.as_ref() == Some(k) => true,
            _ if self.level == ReadLevel::Anyone => true,
            Some(Writer::Persona(k)) => self.level == ReadLevel::Approved && self.heard.contains(k),
            None => false,
        }
    }

    /// Whether a book's words are shown: a blank book hides nothing.
    pub fn shows_book(&self, book: &crate::book::BookData) -> bool {
        (book.is_blank() && book.title.as_deref().is_none_or(|t| t.trim().is_empty()))
            || self.shows(book.writer.map(Writer::Persona).as_ref())
    }
}

/// The writing session an editor was opened in: the screen's seat count and persona. An open sign
/// editor or book window closes, its draft unsaved, when either changes (a seat joins or leaves,
/// someone signs in or out), as typed chat forgets a draft when the seats change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteSession {
    pub seats: usize,
    pub me: Option<[u8; 32]>,
}

impl WriteSession {
    /// Whether an editor opened in this session may go on writing now: the same seats and persona,
    /// and the gate (`refusal_now`, asked again) still open.
    pub fn may_go_on(&self, seats: usize, me: Option<[u8; 32]>, refusal_now: Option<&'static str>) -> bool {
        self.seats == seats && self.me == me && refusal_now.is_none()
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
    reader_of(&crate::chat_rules::Hearing::now(seats))
}

/// The reader for typed chat's hearing `h`: its level, its persona and, at `Approved`, the keys it hears.
#[cfg(not(target_arch = "wasm32"))]
pub fn reader_of(h: &crate::chat_rules::Hearing) -> Reader {
    use crate::comms::CommsLevel;
    match h.level() {
        CommsLevel::Blocked => Reader::blocked(h.me()),
        CommsLevel::Anyone => Reader::open(h.me()),
        CommsLevel::Approved => Reader::approved(h.me(), h.heard_keys()),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn reader_now(_seats: usize) -> Reader {
    Reader::open(None)
}

/// How often, in ticks, a screen's reader is read again for the sign readout (once a second).
pub const READER_REFRESH_TICKS: u64 = 20;

thread_local! {
    static READER_CACHE: std::cell::RefCell<Option<(usize, u64, Reader)>> = const { std::cell::RefCell::new(None) };
    static REFUSAL_CACHE: std::cell::Cell<Option<(usize, u64, Option<&'static str>)>> = const { std::cell::Cell::new(None) };
}

/// [`reader_now`], read at most once a [`READER_REFRESH_TICKS`] per screen shape: the sign readout
/// and an open book window ask every frame, and the household lives in files.
pub fn reader_cached(seats: usize, tick: u64) -> Reader {
    READER_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        match c.as_ref() {
            Some((n, at, r)) if *n == seats && tick.wrapping_sub(*at) < READER_REFRESH_TICKS => r.clone(),
            _ => {
                let r = reader_now(seats);
                *c = Some((seats, tick, r.clone()));
                r
            }
        }
    })
}

/// The writing gate ([`write_refusal`] over [`chat_says_now`]) for a screen of `seats` seats, read at
/// most once a [`READER_REFRESH_TICKS`]: an open editor asks it every frame, so a guardian turning
/// typed chat off closes it within a second.
pub fn refusal_cached(seats: usize, tick: u64, joined: bool) -> Option<&'static str> {
    if joined {
        return Some(WRITING_JOINED);
    }
    REFUSAL_CACHE.with(|c| match c.get() {
        Some((n, at, r)) if n == seats && tick.wrapping_sub(at) < READER_REFRESH_TICKS => r,
        _ => {
            let r = write_refusal(chat_says_now(seats), false);
            c.set(Some((seats, tick, r)));
            r
        }
    })
}

/// The generic label shown in place of a Plan's name on a screen whose typed chat is off.
pub const PLAN_LABEL: &str = "Plan";

thread_local! {
    static PLAN_NAMES_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Set, once a frame, whether this screen hides Plan names (its reader is `Blocked`). Presentation
/// only: the stored name and the Plan's hash are untouched.
pub fn set_plan_names_hidden(hidden: bool) {
    PLAN_NAMES_HIDDEN.with(|c| c.set(hidden));
}

/// Whether this screen hides Plan names now (`display_text::plan_name`).
pub fn plan_names_hidden() -> bool {
    PLAN_NAMES_HIDDEN.with(|c| c.get())
}

/// A player-typed name (a Plan's, at capture or when a copy is named) where it may be shared: the
/// typed name past the writing gate, else `default` (the name the game gave it).
pub fn typed_name(typed: &str, default: &str, refusal: Option<&'static str>) -> String {
    if refusal.is_some() { default.to_string() } else { typed.to_string() }
}

/// Whether `text` is words this build itself writes on a sign as the game's (Millrace Crossing's,
/// `millrace::SIGN_TEXTS`). A "the game's" mark lets words past a reader whose chat is off, so a
/// mark that comes from outside this build (a host's pushed chunk, a received or imported world) is
/// believed only on these words (the 2026-12 security review). The trial island's signs are not
/// here: the island writes them again from its local layout on each visit.
pub fn is_game_sign_text(text: &str) -> bool {
    crate::millrace::SIGN_TEXTS.contains(&text)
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
        let open = Reader::open(Some(ME));
        let blocked = Reader::blocked(Some(ME));
        for w in [None, Some(Writer::Game), Some(Writer::Persona(ME)), Some(Writer::Persona(YOU))] {
            assert!(open.shows(w.as_ref()), "a reader whose chat hears anyone sees everything");
        }
        assert!(blocked.shows(Some(&Writer::Persona(ME))));
        assert!(blocked.shows(Some(&Writer::Game)));
        assert!(!blocked.shows(Some(&Writer::Persona(YOU))));
        assert!(!blocked.shows(None), "a writer not on record is another player");
        let nobody = Reader::blocked(None);
        assert!(!nobody.shows(Some(&Writer::Persona(ME))));
    }

    #[test]
    fn the_reading_rule_holds_for_signs() {
        let blocked = Reader::blocked(Some(ME));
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
        assert_eq!(sign_text_for(&Reader::open(Some(ME)), &s), "Hello from over there");
    }

    #[test]
    fn the_reading_rule_holds_for_books() {
        let blocked = Reader::blocked(Some(ME));
        let mut mine = BookData::blank();
        mine.write_page(0, "mine", Some(&ME)).unwrap();
        let mut yours = BookData::blank();
        yours.write_page(0, "yours", Some(&YOU)).unwrap();
        yours.sign("Yours", Some(&YOU)).unwrap();
        assert!(blocked.shows_book(&mine));
        assert!(!blocked.shows_book(&yours));
        assert!(blocked.shows_book(&BookData::blank()), "a blank book hides nothing");
        assert!(Reader::open(Some(ME)).shows_book(&yours));
    }

    /// Review finding 4 — an `Approved` reader reads what its chat would hear, and nothing it
    /// cannot judge (before the fix it read every writer).
    #[test]
    fn an_approved_reader_reads_only_writers_its_chat_would_hear() {
        const FRIEND: [u8; 32] = [3; 32];
        let r = Reader::approved(Some(ME), vec![FRIEND]);
        assert!(r.shows(Some(&Writer::Persona(FRIEND))), "a heard contact");
        assert!(!r.shows(Some(&Writer::Persona(YOU))), "a stranger's words are hidden, as their chat would be");
        assert!(!r.shows(None), "a writer not on record (or a joiner's view) cannot be judged: hidden");
        assert!(r.shows(Some(&Writer::Persona(ME))) && r.shows(Some(&Writer::Game)));
        let mut s = crate::sign::SignData::new();
        s.set_text("from a stranger");
        s.writer = Some(Writer::Persona(YOU));
        assert_eq!(sign_text_for(&r, &s), OTHERS_HIDDEN);
        let mut book = BookData::blank();
        book.write_page(0, "hi", Some(&YOU)).unwrap();
        assert!(!r.shows_book(&book));
    }

    /// Review finding 1 — an open editor goes on only in its own session with the gate still open.
    #[test]
    fn an_open_editor_stops_when_the_gate_closes_or_the_seats_or_persona_change() {
        let s = WriteSession { seats: 1, me: Some(ME) };
        assert!(s.may_go_on(1, Some(ME), None));
        assert!(!s.may_go_on(1, Some(ME), Some(WRITING_OFF)), "typed chat turned off while open");
        assert!(!s.may_go_on(2, Some(ME), None), "a seat joined the screen");
        assert!(!s.may_go_on(1, Some(YOU), None), "another persona signed in");
        assert!(!s.may_go_on(1, None, None), "signed out");
    }

    /// Review finding 2 — a typed Plan name passes the writing gate, and a screen whose chat is off
    /// sees the generic label wherever a Plan's name is shown.
    #[test]
    fn plan_names_follow_the_writing_gate_and_the_reader() {
        assert_eq!(typed_name("bum face", "Plan: 3×3", Some(WRITING_OFF_SHARED)), "Plan: 3×3");
        assert_eq!(typed_name("My house", "Plan: 3×3", None), "My house");
        set_plan_names_hidden(true);
        assert_eq!(crate::display_text::plan_name("bum face"), PLAN_LABEL);
        let plan = crate::item::Item::Plan({
            let mut p = crate::plan::PlanData::debug_3x3_stone();
            p.name = "bum face".into();
            Box::new(p)
        });
        assert_eq!(plan.name(&crate::block::BlockRegistry::new()), PLAN_LABEL, "a framed or bagged Plan too");
        set_plan_names_hidden(false);
        assert_eq!(crate::display_text::plan_name("My house"), "My house");
    }
}
