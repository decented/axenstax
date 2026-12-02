//! Tier 3 S11 step H4 (decision 11; B §3.6) — who may bring a Plan in from outside this world, and the one
//! gate a Plan from outside passes before payment.
//!
//! `plans_from_outside: host | members | anyone` is the host's choice about its own world, never the maker's:
//! **`anyone`** on a home host (its joiners are already its contacts), **`host`** on a dedicated server
//! (`--plans-from-outside`, else `AXENSTAX_PLANS_FROM_OUTSIDE`). A home host sets it on the hosting panel. It is
//! a runtime policy, never world state (as `standing_deeds`).
//! - `host`: the host's own seat only (local seat 0).
//! - `members`: the host, every local seat on this computer, and the host's contacts at Kin or Kith
//!   (`online_admission::admits_play`: a Ken contact or a stranger is not a member).
//! - `anyone`: everyone who can play here.
//!
//! It governs **admission only**: a file open and a folio draw. Never a plaque copy (the Plan is already in
//! this world) and never an export ("send Plans out" is a capability limit, `plan_file_action`).
//!
//! [`Outside::check`] is that gate, with the refused marks (`refused_marks`, decision 12) as they are at the
//! action: `drafting::hold_admitted` asks it first, before room, paper or the store.
//!
//! Native only (decision 13): the web build makes and reads no marks or files.
#![cfg(not(target_arch = "wasm32"))]

use crate::comms::Tier;
use crate::plan_file::{Admitted, Ancestor};
use crate::refused_marks::Refused;

/// The dedicated server's flag.
pub const FLAG: &str = "--plans-from-outside";
/// Its environment variable.
pub const ENV: &str = "AXENSTAX_PLANS_FROM_OUTSIDE";
/// The hosting panel's row.
pub const LABEL: &str = "Plans from outside";
/// What the choice means, under it.
pub const HINT: &str = "Who may open a Plan file or draw from their folio in this world. Saving a Plan to a file is not affected.";
/// Said to a seat the policy does not admit.
pub const NOT_FROM_YOU: &str = "The host of this world doesn't take Plans from outside from you.";

/// Decision 11.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlansFromOutside {
    Host,
    Members,
    Anyone,
}

impl PlansFromOutside {
    /// A home host's default.
    pub const HOME: PlansFromOutside = PlansFromOutside::Anyone;
    /// A dedicated server's default.
    pub const DEDICATED: PlansFromOutside = PlansFromOutside::Host;
    /// All three, in the panel's order.
    pub const ALL: [PlansFromOutside; 3] = [PlansFromOutside::Host, PlansFromOutside::Members, PlansFromOutside::Anyone];

    /// The word the flag and the panel use.
    pub fn word(self) -> &'static str {
        match self {
            PlansFromOutside::Host => "host",
            PlansFromOutside::Members => "members",
            PlansFromOutside::Anyone => "anyone",
        }
    }

    /// The panel's words for it.
    pub fn shown(self) -> &'static str {
        match self {
            PlansFromOutside::Host => "Only me",
            PlansFromOutside::Members => "My Kin and Kith, and this computer",
            PlansFromOutside::Anyone => "Anyone playing here",
        }
    }

    /// The flag's word read (case and spaces ignored).
    pub fn from_word(word: &str) -> Option<PlansFromOutside> {
        let w = word.trim().to_ascii_lowercase();
        PlansFromOutside::ALL.into_iter().find(|p| p.word() == w)
    }

    /// Decision 11 — does this policy admit `who`?
    pub fn admits(self, who: Who) -> bool {
        match self {
            PlansFromOutside::Anyone => true,
            PlansFromOutside::Host => who.host,
            PlansFromOutside::Members => {
                who.host || who.local_seat || who.contact.is_some_and(crate::online_admission::admits_play)
            }
        }
    }
}

/// Who is bringing a Plan in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Who {
    /// The host's own seat.
    pub host: bool,
    /// A seat on the host's own computer.
    pub local_seat: bool,
    /// A joined player's tier in the host's contacts (S6b's joiners; `None` for a local seat or a stranger).
    pub contact: Option<Tier>,
}

impl Who {
    /// Local seat `seat` of the host's computer: seat 0 is the host.
    pub fn local(seat: usize) -> Who {
        Who { host: seat == 0, local_seat: true, contact: None }
    }
}

/// The dedicated server's choice: `--plans-from-outside`, else `env`, else [`PlansFromOutside::DEDICATED`].
/// The command line wins over the environment. A word that is not one of the three, or a flag with no value,
/// refuses to start (the message names the flag): never a guess.
pub fn dedicated_choice(args: &[String], env: Option<&str>) -> Result<PlansFromOutside, String> {
    let needs = || format!("refusing to start: {FLAG} / {ENV} needs host, members or anyone");
    let at = args.iter().position(|a| a == FLAG);
    let given = match at {
        Some(i) => Some(args.get(i + 1).filter(|v| !v.trim().is_empty() && !v.starts_with("--")).ok_or_else(needs)?.clone()),
        None => env.map(str::to_string).filter(|s| !s.trim().is_empty()),
    };
    match given {
        None => Ok(PlansFromOutside::DEDICATED),
        Some(word) => PlansFromOutside::from_word(&word).ok_or_else(needs),
    }
}

/// Why a Plan from outside was not taken. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutsideRefusal {
    /// `plans_from_outside` does not admit this seat.
    NotFromYou,
    /// Its mark, or an ancestor's, is on the host's list.
    RefusedMark,
}

impl OutsideRefusal {
    /// What the player is told.
    pub fn words(self) -> &'static str {
        match self {
            OutsideRefusal::NotFromYou => NOT_FROM_YOU,
            OutsideRefusal::RefusedMark => crate::refused_marks::REFUSED_HERE,
        }
    }
}

/// The world's policy and its refused marks, as they are at the action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    pub policy: PlansFromOutside,
    pub refused: Refused,
}

impl Outside {
    /// A world open to anyone, refusing nothing (tests).
    #[cfg(test)]
    pub fn open() -> Outside {
        Outside { policy: PlansFromOutside::Anyone, refused: Refused::default() }
    }

    /// Decisions 10, 11, 12 — may `who` bring in `admitted` (a file open or a folio draw, after admission:
    /// its marks are the ones that checked out)? Asked before any payment. `row` (S11b, S11-08) is the
    /// lineage of this world's row the held Plan will be bound to (`plan_file::row_ancestors`), judged with
    /// the carried one, as the plaque route judges a row.
    pub fn check(&self, who: Who, admitted: &Admitted, row: &[Ancestor]) -> Result<(), OutsideRefusal> {
        if !self.policy.admits(who) {
            return Err(OutsideRefusal::NotFromYou);
        }
        let ancestors = admitted.ancestors.iter().chain(row).flatten().map(|(_, m)| &m.key);
        if self.refused.refuses(admitted.mark.as_ref().map(|m| &m.key), ancestors) {
            return Err(OutsideRefusal::RefusedMark);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "plans_from_outside_tests.rs"]
mod tests;
