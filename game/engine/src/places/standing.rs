//! Standing: who is of a place, and the break rule (Tier 3 spec §3.1, §7.1, §7.5).
//!
//! S1 holds only what the Hearth needs: the standing key of a body, the founder
//! row, and the rule for breaking a Hearth. S2 fills the module out (deeds, the
//! roll, Welcome). Pure: no `World`.

use crate::authorship::AuthorKey;

use super::state::{Place, Stage};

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
