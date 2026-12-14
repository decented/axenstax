//! Tier 3 S9-8 — the one resolver that turns a [`WorkKey`] into text (plan §3 "Names: one resolver, at display,
//! never stored"; hazard F10).
//!
//! Field 69 holds keys and no name. Every surface that shows a person of a Work (the plaque's deed lines, its
//! thanks page and offer, a Ribbon's window, and S9-9's joined `WorkBody`) asks [`label`] at the moment it draws,
//! so a renamed giver's Ribbon follows the new name. Dedupe, compare and route by key, never by this text.
//!
//! An `Npub` is its live roster name (`Places::roster`, the bodies present now), else the Place's member or pending
//! row `last_name` (field 64), else "a traveller". `Home` unbound and a sofa seat are each "a home player" (a seat
//! may hold another person tomorrow, so it never has a name); `Someone` (a carried one of either) is "someone who was
//! here". A host-local label (a seat's "Player 2", the roster name of a local seat, a
//! contact-book name) is never used, on either route: the roster is read only under `AuthorKey::Npub`.

use super::state::WorkKey;
use crate::authorship::AuthorKey;
use crate::places::state::PlaceKey;
use crate::world::World;

/// How an unnamed persona reads.
pub const A_TRAVELLER: &str = "a traveller";
/// How the unbound home credit and a sofa seat read.
pub const A_HOME_PLAYER: &str = "a home player";
/// How a carried home credit reads.
pub const SOMEONE_WHO_WAS_HERE: &str = "someone who was here";

/// Who a label is drawn for: a local seat of this machine, or a joined seat's view (S9-9). Both read the same
/// names; the route is carried so the joined `WorkBody` and the local window are one function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Local,
    Joined,
}

/// The text `key` shows now in the Place at `place` (see the module doc). Sanitised as a Place row keeps a name.
pub fn label(world: &World, place: PlaceKey, key: &WorkKey, route: Route) -> String {
    // Both routes read the same sources: no seat label is ever reached, whoever draws it.
    let _ = route;
    match key {
        WorkKey::Home | WorkKey::Seat(_) => A_HOME_PLAYER.to_string(),
        WorkKey::Someone => SOMEONE_WHO_WAS_HERE.to_string(),
        WorkKey::Npub(n) => {
            let author = AuthorKey::Npub(n.clone());
            let live = crate::places::standing::clean_name(world.places.roster.name_of(&author));
            if !live.is_empty() {
                return live;
            }
            let row = world.places.places.get(&place).and_then(|p| {
                p.members.get(&author).map(|m| m.last_name.as_str()).or_else(|| p.pending.get(&author).map(|q| q.last_name.as_str()))
            });
            let kept = crate::places::standing::clean_name(row.unwrap_or(""));
            if kept.is_empty() { A_TRAVELLER.to_string() } else { kept }
        }
    }
}
