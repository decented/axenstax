//! Standing: who is of a place, and the break rule (Tier 3 spec §3.1, §7.1, §7.5).
//!
//! S1 holds only what the Hearth needs: the standing key of a body, the founder
//! row, the rule for breaking a Hearth and the Hearth window's body. S2 fills the
//! module out (deeds, Welcome). Pure: no `World`.

use crate::authorship::AuthorKey;
use crate::action_wire::BoundedList;
use crate::display_text;
use crate::hearth_wire::{
    GuestToken, HearthViewBody, Name, MAX_GUESTS, MAX_MEMBERS, NAME_LEN, NAME_UNKNOWN, STATE_PLENTIFUL, STATE_SHORT,
    STATE_TURNING,
};

use super::boons::place_boons;
use super::state::{step_of, Place, Rung, RungPhase, Stage};

/// Lived days a member must have been of a place before they may break its Hearth (T §7.5).
pub const NEW_MEMBER_DAYS: u32 = 3;

/// Whose standing is asked about: a local seat, or a joiner and the npub the server verified
/// for it, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body<'a> {
    Seat(u8),
    Joiner { npub: Option<&'a str> },
}

/// The standing key of a body (T §7.1): `AuthorKey::Local(seat)` for every local seat, the
/// verified npub for a joiner, `None` for a joiner with no verified key (it holds no standing
/// anywhere and can found or restore nothing).
pub fn standing_key(body: Body<'_>) -> Option<AuthorKey> {
    match body {
        Body::Seat(seat) => Some(AuthorKey::Local(seat)),
        Body::Joiner { npub } => npub.filter(|n| !n.is_empty()).map(|n| AuthorKey::Npub(n.to_string())),
    }
}

/// Why a Hearth may not be broken (T §3.1, §7.5). One network refusal covers the last three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakRefusal {
    /// A Hamlet or above: "This hearth belongs to the place now."
    Belongs,
    /// A member of fewer than 3 lived days: "Not yet. New people of a place wait three days."
    NotYet,
    /// Anyone else: "Only people of this place can change that."
    Guest,
}

/// Is `key` the founder of `place`?
pub fn is_founder(place: &Place, key: Option<&AuthorKey>) -> bool {
    matches!((&place.founder, key), (Some(f), Some(k)) if f == k)
}

/// Does `key` have a member row in `place` (the founder has one from the day it founded)?
pub fn is_member(place: &Place, key: Option<&AuthorKey>) -> bool {
    key.is_some_and(|k| place.members.contains_key(k))
}

/// Has `key` been a member for at least [`NEW_MEMBER_DAYS`] lived days? Reads the member row's
/// `joined_lived_day` against the world's lived-day counter, and nothing else in the row.
pub fn member_for_three_days(place: &Place, key: Option<&AuthorKey>, lived_day: u32) -> bool {
    key.and_then(|k| place.members.get(k))
        .is_some_and(|m| lived_day.saturating_sub(m.joined_lived_day) >= NEW_MEMBER_DAYS)
}

/// The break rule for the Hearth a standing Place names: only while the place is Wild or Camp,
/// and only by its founder or a member of at least three lived days. Creative bypasses it
/// (the caller's: it never reaches here).
pub fn break_rule(place: &Place, key: Option<&AuthorKey>, lived_day: u32) -> Result<(), BreakRefusal> {
    if place.stage() > Stage::Camp {
        return Err(BreakRefusal::Belongs);
    }
    if is_founder(place, key) || member_for_three_days(place, key, lived_day) {
        return Ok(());
    }
    if is_member(place, key) { Err(BreakRefusal::NotYet) } else { Err(BreakRefusal::Guest) }
}

/// What the Hearth window needs besides the Place (T §11.3): who is looking, how a member is
/// named now, and the present guests (S2 fills them; S1 callers pass none).
pub struct ViewInputs<'a> {
    /// The viewer's standing key: `you_are_member` is whether it has a member row.
    pub viewer: Option<&'a AuthorKey>,
    /// The name the roster shows for a key now (a present player), if any.
    pub current_name: &'a dyn Fn(&AuthorKey) -> Option<String>,
    /// The present, living guests of the place, each with its token and the name shown.
    pub guests: Vec<(GuestToken, String)>,
}

/// A name as the window shows it: sanitised (`display_text::sanitise`, 32 characters and 32
/// bytes), and [`NAME_UNKNOWN`] when nothing is left.
fn shown_name(raw: &str) -> String {
    let clean = display_text::sanitise(raw, NAME_LEN, NAME_LEN);
    if clean.is_empty() { NAME_UNKNOWN.to_string() } else { clean }
}

fn wire_name(shown: &str) -> Name {
    Name::new(shown).unwrap_or_else(|_| Name::new(NAME_UNKNOWN).expect("the unknown name fits"))
}

/// The Hearth window's body for `place`, the one function every path builds it with: the
/// authority for a joiner (the reply of packet 82) and the client for a local seat (no packet).
/// The roll is each member by their current roster name when present, else by the last name
/// the world saw, else "a traveller" (T §7.4), alphabetical by the name shown and never by
/// seniority, at most 64 with `more_members` set past that.
pub fn view_body(place: &Place, input: &ViewInputs<'_>) -> HearthViewBody {
    let mut roll: Vec<String> = place
        .members
        .iter()
        .map(|(key, row)| shown_name(&(input.current_name)(key).unwrap_or_else(|| row.last_name.clone())))
        .collect();
    roll.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    let more_members = roll.len() > MAX_MEMBERS;
    roll.truncate(MAX_MEMBERS);
    let members = roll.iter().map(|n| wire_name(n)).collect();

    let mut guests: Vec<(GuestToken, String)> =
        input.guests.iter().map(|(t, n)| (*t, shown_name(n))).collect();
    guests.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then_with(|| a.0.cmp(&b.0)));
    guests.truncate(MAX_GUESTS);

    let mut materials = [(STATE_SHORT, 0u8); 5];
    for r in Rung::ALL {
        let rung = &place.rungs[r.index()];
        materials[r.index()] = match rung.phase() {
            RungPhase::Scarce => (STATE_SHORT, 0),
            RungPhase::Turning => (STATE_TURNING, step_of(rung)),
            RungPhase::Plentiful => (STATE_PLENTIFUL, 0),
        };
    }
    let you_are_member = is_member(place, input.viewer);
    let guest_rows: Vec<(GuestToken, Name)> = guests.iter().map(|(t, n)| (*t, wire_name(n))).collect();
    let may_welcome = you_are_member && !guest_rows.is_empty();
    HearthViewBody {
        stage: place.stage() as u8,
        alive: place.alive(),
        quiet_line: place.life_known && !place.alive() && place.was_alive,
        materials,
        asks: place.asks,
        free: place_boons(place).free.0,
        members: BoundedList::new(members).expect("at most 64 names"),
        more_members,
        guests: BoundedList::new(guest_rows).expect("at most 16 guests"),
        you_are_member,
        may_welcome,
    }
}
