//! Placing and breaking a Hearth (Tier 3 spec §3.1): the judgement and its effect on the table.
//!
//! One authority function judges a Hearth edit, [`judge_placement`] and [`judge_break`], and
//! both paths call it: a local seat's placement and break arms, and a joiner's edit through
//! `HostedServer::validate_block_edit` / `apply_edit_world`. It reads the table and answers;
//! [`apply_placement`] makes the answer true. Pure: no `World`.

use crate::authorship::AuthorKey;
use crate::block::{BlockId, HEARTH};

use super::standing::{self, BreakRefusal};
use super::state::{Cell, FoundRefusal, Place, PlaceKey, PlaceKind, Places, MAX_PLACES, REMOVED_KEPT_DAYS};

/// "This place has a hearth." (a village that already has one).
pub const TOAST_HAS_HEARTH: &str = "This place has a hearth.";
/// Overlap notes name the place that blocks the proposed footprint.
pub const TOAST_CLAIMED: &str = "This land is claimed. Another Hearth overlaps here. Allow 144 blocks east, west, north or south from its centre.";
pub const TOAST_VILLAGE: &str = "This land is claimed by a village. Allow 144 blocks east, west, north or south from its centre.";
/// "This world can't hold another place."
pub const TOAST_FULL: &str = "This world can't hold another place.";
/// What a joiner with no verified key is told when it tries to found a place (its own client; S1 step 5).
pub const TOAST_SIGN_IN: &str = "Sign in to found a place.";
/// A Hamlet or above: the hearth is the place's now.
pub const TOAST_BELONGS: &str = "This hearth belongs to the place now.";
/// A member of fewer than three lived days.
pub const TOAST_NOT_YET: &str = "Not yet. New people of a place wait three days.";
/// A Welcome the authority refused for any reason (T §7.3): the one note.
pub const TOAST_NO_SUCH_GUEST: &str = "That traveller isn't here now.";
/// Anyone else.
pub const TOAST_GUEST: &str = "Only people of this place can change that.";

/// A Hearth placed in a world with no pace, where it founds nothing.
pub const TOAST_NO_PACE: &str = "This world has no pace, so a Hearth is only a block here. You pick a pace when you make a new Survival world.";

/// What to say when `placed` has just gone down in a world at `pace`: [`TOAST_NO_PACE`] for a Hearth that will do
/// nothing, once until `told` is cleared (a world change). A refusal and an ordinary founding say their own piece.
pub fn no_pace_line(placed: BlockId, pace: u8, told: &mut bool) -> Option<&'static str> {
    let say = placed == HEARTH && pace == 0 && !*told;
    *told |= say;
    say.then_some(TOAST_NO_PACE)
}

/// What placing a Hearth does (T §3.1's order, the first match deciding).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Step 1: a kept Removed Place at this column is restored as it was.
    Restore(PlaceKey),
    /// Step 2: inside a village Place with no hearth, this becomes its hearth.
    Village(PlaceKey),
    /// Step 3: a new founding with the next incarnation.
    Found(PlaceKey),
}

/// Why a Hearth edit is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    HasHearth,
    Claimed,
    VillageOverlap,
    Full,
    /// A founding or restore needs a standing key and the placer has none.
    NoKey,
    Belongs,
    NotYet,
    Guest,
}

impl Refusal {
    /// The line a local seat is shown.
    pub const fn toast(self) -> &'static str {
        match self {
            Refusal::HasHearth => TOAST_HAS_HEARTH,
            Refusal::Claimed => TOAST_CLAIMED,
            Refusal::VillageOverlap => TOAST_VILLAGE,
            Refusal::Full => TOAST_FULL,
            Refusal::NoKey => TOAST_SIGN_IN,
            Refusal::Belongs => TOAST_BELONGS,
            Refusal::NotYet => TOAST_NOT_YET,
            Refusal::Guest => TOAST_GUEST,
        }
    }

    /// A placement refusal a joiner's edit reports as `EditRefusal::Claimed`; the rest are
    /// `EditRefusal::NotOfThisPlace`.
    pub const fn is_claim(self) -> bool {
        matches!(self, Refusal::HasHearth | Refusal::Claimed | Refusal::VillageOverlap | Refusal::Full)
    }
}

impl From<BreakRefusal> for Refusal {
    fn from(r: BreakRefusal) -> Self {
        match r {
            BreakRefusal::Belongs => Refusal::Belongs,
            BreakRefusal::NotYet => Refusal::NotYet,
            BreakRefusal::Guest => Refusal::Guest,
        }
    }
}

/// A removed Place whose kept days ran out but that no Places step has forgotten yet. Outside
/// Creative it counts as gone (a placement may found over it); in Creative the whole system is
/// frozen, so it is still kept.
fn expired(place: &Place, lived_day: u32, creative: bool) -> bool {
    !creative && place.removed() && lived_day.saturating_sub(place.removed_lived_day) >= REMOVED_KEPT_DAYS
}

/// The column key of a Hearth cell.
pub fn key_of(cell: Cell) -> PlaceKey {
    PlaceKey::new(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2))
}

/// Judge placing a Hearth at `cell`: `Ok(None)` when it is an ordinary block (a world with no
/// pace), else the placement, else the refusal. `key` is the placer's standing key
/// ([`standing::standing_key`]): steps 1 and 3 need one, step 2 does not. `creative` is the play
/// mode of the path that asks, passed in rather than read from `places.creative` (which the tick
/// writes at its start, so a path that judges between a mode switch and the next tick would see
/// the old mode): in Creative nothing expires.
pub fn judge_placement(
    places: &Places,
    pace: u8,
    cell: Cell,
    key: Option<&AuthorKey>,
    lived_day: u32,
    creative: bool,
) -> Result<Option<Placement>, Refusal> {
    if pace == 0 {
        return Ok(None);
    }
    let at = key_of(cell);
    let live = |p: &&Place| !expired(p, lived_day, creative);
    // 1. Its column is the key of a Removed Place still kept.
    if places.places.get(&at).filter(live).is_some_and(|p| p.removed()) {
        return if key.is_some() { Ok(Some(Placement::Restore(at))) } else { Err(Refusal::NoKey) };
    }
    // 2. Inside a village Place's footprint.
    if let Some(p) = places.place_at_column(at.cx, at.cz).filter(live)
        && p.kind == PlaceKind::Village
    {
        return if p.hearth.is_some() { Err(Refusal::HasHearth) } else { Ok(Some(Placement::Village(p.key))) };
    }
    // 3. A new founding.
    if key.is_none() {
        return Err(Refusal::NoKey);
    }
    let reach = (super::state::FOOTPRINT - 1) as i32;
    let lo = PlaceKey::new(at.cx.saturating_sub(reach), i32::MIN);
    let hi = PlaceKey::new(at.cx.saturating_add(reach), i32::MAX);
    if let Some((_, place)) = places.places.range(lo..=hi).find(|(k, p)| at.overlaps(**k) && live(p)) {
        return Err(if place.kind == PlaceKind::Village { Refusal::VillageOverlap } else { Refusal::Claimed });
    }
    let held = places.places.values().filter(|p| live(p)).count();
    if held >= MAX_PLACES || places.next_incarnation == u32::MAX {
        return Err(Refusal::Full);
    }
    Ok(Some(Placement::Found(at)))
}

/// Make a judged placement true, once its block stands at `cell`. A restore takes no new
/// incarnation and gives the placer nothing; step 2 founds nothing; step 3 founds with the
/// next incarnation and the placer as founder and first member on `lived_day`. Returns whether
/// the table changed as judged (it always does for a placement judged just before, on the same table).
/// `creative` is the same mode [`judge_placement`] was given: in Creative nothing expires.
pub fn apply_placement(
    places: &mut Places,
    placement: Placement,
    cell: Cell,
    key: Option<&AuthorKey>,
    lived_day: u32,
    creative: bool,
) -> bool {
    if !creative {
        places.expire_removed(lived_day);
    }
    match placement {
        Placement::Restore(at) => match places.places.get_mut(&at) {
            Some(p) if p.removed() => {
                p.kind = PlaceKind::Hearth;
                p.hearth = Some(cell);
                p.removed_lived_day = 0;
                // S5 decision 8: a revived Place starts with no closed-ask ticks. A village Place that
                // stood throughout keeps its ticks when a Hearth is attached again (the arm below).
                p.closed_asks = 0;
                p.waiting_for_time = false;
                p.stocked = false;
                true
            }
            _ => false,
        },
        Placement::Village(at) => match places.places.get_mut(&at) {
            Some(p) if p.kind == PlaceKind::Village && p.hearth.is_none() => {
                p.hearth = Some(cell);
                true
            }
            _ => false,
        },
        Placement::Found(at) => match places.found_hearth(at, key.cloned(), cell, lived_day) {
            Ok(_) => true,
            Err(FoundRefusal::Claimed | FoundRefusal::Full) => false,
        },
    }
}

/// What breaking the Hearth at `cell` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Break {
    /// No standing Place names this Hearth: an ordinary block.
    Ordinary,
    /// The Place it names loses it (a village keeps its Place; a founded Place becomes Removed).
    Allowed(PlaceKey),
}

/// Judge breaking the Hearth at `cell`: only a Hearth a standing Place names is protected. The
/// founder, or a member of three lived days, may, while the place is Wild or Camp; Creative bypasses.
pub fn judge_break(
    places: &Places,
    cell: Cell,
    key: Option<&AuthorKey>,
    lived_day: u32,
    creative: bool,
) -> Result<Break, Refusal> {
    let Some(place) = super::protect::standing_hearth_at(places, cell) else {
        return Ok(Break::Ordinary);
    };
    if creative {
        return Ok(Break::Allowed(place.key));
    }
    standing::break_rule(place, key, lived_day).map(|()| Break::Allowed(place.key)).map_err(Refusal::from)
}

/// Judge breaking (or building over) a Works block at `cell` (T §5, §7.5): inside a Place of any kind
/// (the guest rule's lookup: a Place whose Hearth was broken keeps its footprint and rows until it
/// is forgotten) only the founder, or a member of at least three lived days, may; a member of fewer
/// days is refused with `NotYet`, a guest with `Guest`. Outside every Place, and in Creative, it is an
/// ordinary block. There is no stage rule here (that is the Hearth's).
pub fn judge_works_break(
    places: &Places,
    cell: Cell,
    key: Option<&AuthorKey>,
    lived_day: u32,
    creative: bool,
) -> Result<(), Refusal> {
    if creative {
        return Ok(());
    }
    let Some(place) = places.place_at_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2)) else {
        return Ok(());
    };
    if standing::is_founder(place, key) || standing::member_for_three_days(place, key, lived_day) {
        Ok(())
    } else if standing::is_member(place, key) {
        Err(Refusal::NotYet)
    } else {
        Err(Refusal::Guest)
    }
}

impl Places {
    /// The Hearth at `cell` is gone, by whatever path: the standing Place that names it loses it
    /// at once. A founded Place becomes Removed on `lived_day` (kept three lived days, its state
    /// as it was); a village's hearth becomes `None` and the village stays. Idempotent.
    pub fn hearth_cleared(&mut self, cell: Cell, lived_day: u32) -> Option<PlaceKey> {
        let key = super::protect::standing_hearth_at(self, cell).map(|p| (p.key, p.kind))?;
        match key.1 {
            PlaceKind::Village => {
                if let Some(p) = self.places.get_mut(&key.0) {
                    p.hearth = None;
                }
            }
            _ => {
                self.remove_place(key.0, lived_day);
                if let Some(p) = self.places.get_mut(&key.0) {
                    p.hearth = None;
                }
            }
        }
        Some(key.0)
    }
}
