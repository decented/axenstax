//! Tier 3 S10a (G3b-1): chat only tightens (build plan S10 decisions 7, 8, 9 and 10; safeguarding
//! spec §7.5, "A shared screen").
//!
//! - **This machine's own seat** ([`own_seat_level`]): the household's say through
//!   `capability::can` (the typed-chat limit is `Blocked`; a `ChatAnyone` grant would be `Anyone`;
//!   otherwise `Approved`), then the guardian policy file folded in behind it (the tighter wins, so
//!   the file can never raise). The world's operator tightens it again at the seat
//!   (`comms::effective_level`). A remote seat is not this household's: the host keeps capping it at
//!   `Approved` (`charter::comms_level`), so `ChatAnyone` cannot work across the wire yet and has no
//!   admin line or request (`capability::offers_step_up`).
//! - **The screen** ([`Screen`], [`screen_level`]): a seat with no persona has no chat, so while one
//!   is present (any seat after the first, or seat 0 signed out) the screen's level is `Blocked`: no
//!   line is sent or shown, and the visible history and what was typed (the recall, its cursor and
//!   any draft) are cleared when the seats change ([`SeatsSeen`]).
//! - **The receive filter** ([`Hearing::keeps`]): a client drops a delivered player line from anyone
//!   who is not a contact it may hear (household approval applies; a hear-only `Ken` row hears), and
//!   shows nothing but system lines at `Blocked`. The world room's lines are left as they are.
//!
//! Every answer here is read from the household at the question ([`send_refusal_now`],
//! [`Hearing::now`]); the host seat's level is re-resolved when the household changes
//! (`HostedServer::resolve_host_seat_chat`). Native only.
#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;

use nostr::PublicKey;

use crate::admin::{AdminPaths, Household, HouseholdStore};
use crate::capability::{self, Capability, Limit, PlayerRef, PolicyCtx};
use crate::chat_ui::ChatState;
use crate::commands::{ChatLine, ChatLineKind};
use crate::comms::{CommsLevel, Tier};
use crate::contacts::Contact;
use crate::online_admission::{approval_allows, Approvals};
use crate::protocol::ChatWireKind;

/// Typed chat is off for this seat (the household's limit, or the guardian policy file).
pub const CHAT_OFF: &str = "Typed chat is turned off for you on this computer.";
/// A seat with no persona is playing on this screen.
pub const SHARED_SCREEN: &str = "Chat is off while someone who isn't signed in is playing on this screen.";

/// The level this machine's household gives `persona`'s own seat, with the guardian policy file's
/// entry (`file`, `charter::file_entry`) folded in: the tighter wins.
pub fn own_seat_level(h: &Household, persona: &PublicKey, file: Option<CommsLevel>, now: u64) -> CommsLevel {
    let me = PlayerRef::Persona(*persona);
    let resolved = if !capability::allowed(h, &me, Limit::TypedChat) {
        CommsLevel::Blocked
    } else if capability::can(&me, Capability::ChatAnyone, &PolicyCtx { household: h, now, operator_allows: true }) {
        CommsLevel::Anyone
    } else {
        CommsLevel::Approved
    };
    resolved.min(file.unwrap_or(resolved))
}

/// The contacts a seat's chat tiers come from: a row counts only where household approval lets it
/// (a row the household has not said yes to reads as a stranger).
pub fn chat_tiers(book: &[Contact], approvals: &Approvals) -> HashMap<[u8; 32], Tier> {
    book.iter().filter(|c| approval_allows(c, approvals)).map(|c| (c.pubkey, c.tier)).collect()
}

/// Who is at this screen: seat 0's persona (`None`: signed out) and how many seats there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub owner: Option<PublicKey>,
    pub seats: usize,
}

impl Screen {
    /// This screen now: the persona signed in, and `seats` local seats.
    pub fn now(seats: usize) -> Screen {
        Screen { owner: current_owner(), seats }
    }

    /// A seat with no persona is present: split-screen seats after the first never have one, and
    /// seat 0 has none while signed out.
    pub fn has_unidentified_seat(&self) -> bool {
        self.seats != 1 || self.owner.is_none()
    }
}

/// What the screen may chat at: the tightest seat's level. A seat with no persona has no chat.
pub fn screen_level(h: &Household, screen: &Screen, file: Option<CommsLevel>, now: u64) -> CommsLevel {
    match screen.owner {
        Some(pk) if !screen.has_unidentified_seat() => own_seat_level(h, &pk, file, now),
        _ => CommsLevel::Blocked,
    }
}

/// Why a typed line is not sent from this screen, if it is not. A screen with no verified owner (a
/// seat after the first, or seat 0 signed out) sends nothing: a connection that was authenticated
/// before the owner left still has a verified identity at the server, so the server's refusal is
/// not relied on (R3, D-R9).
pub fn send_refusal(h: &Household, screen: &Screen, file: Option<CommsLevel>, now: u64) -> Option<&'static str> {
    if screen.has_unidentified_seat() {
        return Some(SHARED_SCREEN);
    }
    (screen_level(h, screen, file, now) == CommsLevel::Blocked).then_some(CHAT_OFF)
}

/// [`send_refusal`] on this machine now, for a screen of `seats` seats.
pub fn send_refusal_now(seats: usize) -> Option<&'static str> {
    let screen = Screen::now(seats);
    let file = screen.owner.and_then(|pk| crate::charter::file_entry(&pk.to_bytes()));
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    send_refusal(store.household(), &screen, file, crate::keeps::unix_now())
}

/// What a screen may hear: its level, its own key (the server echoes a speaker's own line back),
/// and the book with the household's approvals.
#[derive(Clone, Debug)]
pub struct Hearing {
    level: CommsLevel,
    me: Option<[u8; 32]>,
    book: Vec<Contact>,
    approvals: Approvals,
    /// The names in `book`, for the look-alike warning on a delivered line (decision 12).
    known: crate::look_alike::Known,
}

impl Hearing {
    pub fn of(h: &Household, screen: &Screen, book: Vec<Contact>, file: Option<CommsLevel>, now: u64) -> Hearing {
        let level = screen_level(h, screen, file, now);
        let approvals = crate::persona_gate::approvals_for(h, screen.owner.as_ref());
        let known = crate::look_alike::Known::from_book(&book);
        Hearing { level, me: screen.owner.map(|pk| pk.to_bytes()), book, approvals, known }
    }

    /// This machine now, for a screen of `seats` seats (read once per batch of delivered lines).
    pub fn now(seats: usize) -> Hearing {
        let screen = Screen::now(seats);
        let file = screen.owner.and_then(|pk| crate::charter::file_entry(&pk.to_bytes()));
        let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
        Hearing::of(store.household(), &screen, crate::contacts::load_local_book(), file, crate::keeps::unix_now())
    }

    /// Whether a delivered line of `kind` from `from` is shown on this screen.
    pub fn keeps(&self, kind: ChatWireKind, from: Option<[u8; 32]>) -> bool {
        match kind {
            ChatWireKind::System => true,
            _ if self.level == CommsLevel::Blocked => false,
            // The world room is untouched: its lines come from the room's own members.
            ChatWireKind::Room => true,
            ChatWireKind::Player => match from {
                None => false,
                Some(pk) if Some(pk) == self.me => true,
                Some(pk) => self.level == CommsLevel::Anyone || self.hears(&pk),
            },
        }
    }

    /// The look-alike warning for a delivered line (Tier 3 S10 decision 12): `Some` when the speaker's
    /// name looks like a name this screen's contacts hold under another key. A system line has no
    /// speaker, and the screen's own key never warns.
    pub fn look_alike(&self, from: Option<[u8; 32]>, name: &str) -> Option<String> {
        let key = from.filter(|pk| Some(*pk) != self.me)?;
        crate::look_alike::note(&self.known, name, &key)
    }

    /// The screen's level.
    pub fn level(&self) -> CommsLevel {
        self.level
    }

    /// The screen's own persona.
    pub fn me(&self) -> Option<[u8; 32]> {
        self.me
    }

    /// Every key this screen hears at `Approved` (Tier 3 books: the writers whose signs and books it
    /// reads), by the one rule [`Self::keeps`] uses.
    pub fn heard_keys(&self) -> Vec<[u8; 32]> {
        self.book.iter().map(|c| c.pubkey).filter(|pk| self.hears(pk)).collect()
    }

    /// A contact this screen may hear: any tier but a stranger's, where household approval lets it.
    fn hears(&self, pk: &[u8; 32]) -> bool {
        crate::contacts::find(&self.book, pk)
            .is_some_and(|c| !matches!(c.tier, Tier::Stranger) && approval_allows(c, &self.approvals))
    }
}

/// Remembers who was at the screen, to hide the visible history when the seats change.
#[derive(Debug, Default)]
pub struct SeatsSeen(Option<Screen>);

impl SeatsSeen {
    /// Note `screen`; when it differs from the last one seen, hide what was said before and forget
    /// what the last player typed: the up-arrow recall, its cursor and any draft (R3), so a new seat
    /// cannot bring the previous player's lines back into the input.
    pub fn note(&mut self, screen: Screen, chat: &mut ChatState) {
        if self.0.is_some_and(|seen| seen != screen) {
            hide_history(&mut chat.log);
            chat.forget_typed();
        }
        self.0 = Some(screen);
    }
}

/// Take every chat line (players', the room's and the player's own typed lines) off the screen;
/// command output and system notices stay.
pub fn hide_history(log: &mut Vec<ChatLine>) {
    log.retain(|l| !matches!(l.kind, ChatLineKind::Player | ChatLineKind::Room | ChatLineKind::Echo));
}

fn current_owner() -> Option<PublicKey> {
    crate::save::current_owner_pubkey().and_then(|hex| PublicKey::from_hex(&hex).ok())
}

#[cfg(test)]
#[path = "chat_rules_tests.rs"]
mod tests;
