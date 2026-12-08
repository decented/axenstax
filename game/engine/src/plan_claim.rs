//! Tier 3 S11 step H2 (decision 2's display rule, decision 7, decision 10's "Naming your copy"; T9) — the
//! maker lines a plaque and a Plan's inspect window show, "Show this is mine", and naming your copy.
//!
//! - **The maker lines** ([`maker_lines_for`]): the mark the item or plaque carries, as two words only; "Drawn here
//!   by <name>" from the design's `plan_makers` row; "<name> holds this mark" for that one mark. <name> is
//!   worked out each time it is shown ([`shown_name`]) and is never saved: the tables hold keys only.
//! - **"Show this is mine"** (decision 7): the authority opens a challenge with a fresh nonce ([`challenge`]),
//!   the seat signs it with the secret kept for the mark ([`sign`]), and the authority accepts it once
//!   ([`accept`]): on success `holds[mark] = claimant`, and `drew` is untouched. The three are separate so
//!   S6b can put its wire between them; a local seat calls them in turn. Only a signed-in persona keeps mark
//!   secrets, so only it can claim.
//! - **Naming your copy** ([`name_copy`]): the holder renames the Plan item they hold; the name lives in this
//!   world (H3a blanks it when the Plan is written to a file).
//!
//! The challenges are runtime only ([`ClaimDesk`] on `World.plan_tables`): never saved, not in the live
//! digest, and dropped with the world. Nothing here is on an authority tick.

// The web build makes no marks and keeps no secrets (decision 13): only the lines are used there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::BTreeMap;

use crate::authorship::AuthorKey;
use crate::plan::PlanData;
use crate::plan_mark::MarkKey;
use crate::plan_tables::{DesignHash, Drew, PlanTables};

/// How a persona key is shown when no roster name is known for it (decision 2).
pub const SOMEONE_WHO_PLAYED_HERE: &str = "someone who played here";
/// The "Drawn here by" line shown to the persona who drew the design (ruling R-H2-1).
pub const DRAWN_HERE_BY_YOU: &str = "Drawn here by you";
/// The holder line shown to the persona who holds the mark (ruling R-H3a-3).
pub const YOU_HOLD_THIS_MARK: &str = "You hold this mark";
/// The button (decision 7).
pub const SHOW_THIS_IS_MINE: &str = "Show this is mine";
/// The inspect window's naming row (decision 10).
pub const NAME_YOUR_COPY: &str = "Name your copy";
/// Said once a claim is recorded.
pub const SHOWN_AS_YOURS: &str = "This mark now shows as yours in this world.";
/// The most a Plan's name holds, in characters: the capture dialog's limit.
pub const PLAN_NAME_CHARS: usize = 64;
/// The most open challenges the desk keeps; the oldest goes first.
pub const MAX_OPEN_CHALLENGES: usize = 16;

/// How a local seat key is shown (decision 2): "player <n> on this computer", counted from 1. Never the
/// roster name of whoever sits there now: a seat changes hands.
pub fn seat_words(seat: u8) -> String {
    format!("player {} on this computer", u16::from(seat) + 1)
}

/// The name `key` is shown by: a persona key's roster name when `roster` knows one now (sanitised), else
/// [`SOMEONE_WHO_PLAYED_HERE`]; a seat key is always [`seat_words`].
pub fn shown_name(key: &AuthorKey, roster: &dyn Fn(&AuthorKey) -> Option<String>) -> String {
    match key {
        AuthorKey::Npub(_) => roster(key)
            .map(|n| crate::display_text::sanitise_line(&n))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| SOMEONE_WHO_PLAYED_HERE.to_string()),
        AuthorKey::Local(seat) => seat_words(*seat),
    }
}

/// The roster name a maker line asks for (decision 2), for `key` now: a joiner's by its npub while it is in
/// the world (`joiner`, the authority's roster), or, for the persona signed in at seat 0 now (`seat_0`: that
/// persona's npub and seat 0's roster name), seat 0's. A seat key has none ([`seat_words`]).
pub fn present_name(
    key: &AuthorKey,
    joiner: &dyn Fn(&AuthorKey) -> Option<String>,
    seat_0: Option<(&str, Option<String>)>,
) -> Option<String> {
    let AuthorKey::Npub(npub) = key else { return None };
    joiner(key).or_else(|| seat_0.filter(|(own, _)| *own == npub.as_str()).and_then(|(_, name)| name))
}

fn capitalised(s: String) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => s,
    }
}

/// The line a mark shows as (B §3.2): its two words, never hex.
pub fn mark_line(mark: &MarkKey) -> String {
    format!("Made by the hand of {}", crate::plan_mark::two_words(mark))
}

/// S11b, S11-02 (T8) — the mark an item or plaque of design `design` that carries `mark` is shown with: only a
/// mark this world has a row for, signed over that same design (a row is checked as it arrives: a capture
/// signs it, an import or a Plan file keeps only rows that check out). A key with no row behind it (a native
/// world that passed through the web, which keeps no marks; a hand-edited save) shows as unmarked: no "Made by
/// the hand of" line, no holder line and no claim. The key itself stays on the item: it is part of the item's
/// identity (`plan::marker`), and it names nobody.
pub fn shown_mark(tables: &PlanTables, design: Option<&DesignHash>, mark: Option<MarkKey>) -> Option<MarkKey> {
    mark.filter(|key| tables.marks.get(key).is_some_and(|row| design == Some(&row.design_hash)))
}

/// Decision 2 — the maker lines for an item or plaque whose body has design hash `design` and which carries
/// `mark`: the mark's two words, "Drawn here by <name>" when this world knows who first drew the design, and
/// "<name> holds this mark" when someone has shown that mark is theirs. A design first drawn signed out shows
/// no "Drawn here by" line: there is nobody to name (and the word "anonymous" is never shown, B §3.7).
#[cfg(test)]
pub fn maker_lines(
    tables: &PlanTables,
    design: Option<&DesignHash>,
    mark: Option<MarkKey>,
    roster: &dyn Fn(&AuthorKey) -> Option<String>,
) -> Vec<String> {
    maker_lines_for(tables, design, mark, roster, None)
}

/// The maker lines as `viewer` (the persona key of the seat looking, if it is signed in) sees them: when the
/// viewer is the one who drew the design, the line is [`DRAWN_HERE_BY_YOU`] (ruling R-H2-1), and when the viewer
/// holds the mark (it proved it keeps the mark's secret, decision 7), the holder line is [`YOU_HOLD_THIS_MARK`]
/// (ruling R-H3a-3); never a roster name or the fallback for the viewer's own key.
pub fn maker_lines_for(
    tables: &PlanTables,
    design: Option<&DesignHash>,
    mark: Option<MarkKey>,
    roster: &dyn Fn(&AuthorKey) -> Option<String>,
    viewer: Option<&AuthorKey>,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(mark) = mark {
        lines.push(mark_line(&mark));
    }
    let row = design.and_then(|h| tables.makers.get(h));
    if let Some(Drew::Key(drew)) = row.and_then(|r| r.drew.as_ref()) {
        // Only a persona key is a viewer: a seat proves nobody.
        if matches!(drew, AuthorKey::Npub(_)) && viewer == Some(drew) {
            lines.push(DRAWN_HERE_BY_YOU.to_string());
        } else {
            lines.push(format!("Drawn here by {}", shown_name(drew, roster)));
        }
    }
    if let (Some(row), Some(mark)) = (row, mark)
        && let Some(holder) = row.holds.get(&mark)
    {
        if matches!(holder, AuthorKey::Npub(_)) && viewer == Some(holder) {
            lines.push(YOU_HOLD_THIS_MARK.to_string());
        } else {
            lines.push(capitalised(format!("{} holds this mark", shown_name(holder, roster))));
        }
    }
    lines
}

/// The line a verified ancestor's mark shows as on a plaque (B §3.2): its two words, never hex.
#[cfg(not(target_arch = "wasm32"))]
pub fn after_design_line(mark: &MarkKey) -> String {
    format!("After a design by {}", crate::plan_mark::two_words(mark))
}

/// S11b, S11-16 (ruling R2; B §3.2, "so 'after a design by Amber Heron' survives washing") — one line, "After a
/// design by <two words>", for each verified ancestor mark the row of `mark` carries, oldest first, each mark
/// once (by its key, not its words). Only when this world vouches for the row itself (it signed `design` and its mark checks out,
/// `plan_file::vouched_for`), and only ancestors whose own mark checks out against the design it carries.
/// Never a key, an npub or a name. Native only: the web reads no marks.
#[cfg(not(target_arch = "wasm32"))]
pub fn after_design_lines(tables: &PlanTables, design: Option<&DesignHash>, mark: Option<MarkKey>) -> Vec<String> {
    let Some(design) = design else { return Vec::new() };
    let (vouched, ancestors) = crate::plan_file::vouched_for(design, mark, tables);
    if vouched.is_none() {
        return Vec::new();
    }
    // S11b G1 (S11-16) — once per verified mark, by its key: two marks showing the same two words are two lines.
    let mut seen: Vec<MarkKey> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for (_, ancestor) in ancestors.into_iter().flatten() {
        if !seen.contains(&ancestor.key) {
            seen.push(ancestor.key);
            lines.push(after_design_line(&ancestor.key));
        }
    }
    lines
}

/// Does `holder` already hold `mark` of `design` here?
pub fn holds(tables: &PlanTables, design: &DesignHash, mark: &MarkKey, holder: &AuthorKey) -> bool {
    tables.makers.get(design).and_then(|r| r.holds.get(mark)) == Some(holder)
}

/// Decision 10 — name the copy `plan` is: `name` cut to the capture dialog's limit. `false` (nothing changed)
/// for a name with nothing in it, or for a joined client's stand-in (a body it does not hold). The mark key and
/// the design hash do not cover the name, so neither changes.
pub fn name_copy(plan: &mut PlanData, name: &str) -> bool {
    let name: String = name.trim().chars().take(PLAN_NAME_CHARS).collect();
    if name.trim().is_empty() || plan.marker.is_some() || plan.name == name {
        return false;
    }
    plan.name = name;
    true
}

/// What a seat's open window has already looked up, so a frame does no file read or inflate of its own: whether
/// the seat's persona keeps the secret for a mark, and a kept body's design hash. Each is a fact about its key
/// (a persona and a mark key; a keep marker), so neither goes stale under it.
#[derive(Clone, Debug, Default)]
pub struct SeatCache {
    pub secret: Option<([u8; 32], MarkKey, bool)>,
    pub kept_design: Option<([u8; 32], DesignHash)>,
    /// S11b, S11-16 — the "After a design by" lines worked out for a mark's row as it stood (each ancestor's
    /// signature is checked once per row, not once per frame).
    pub after_design: Option<(MarkKey, crate::plan_tables::MarkRow, Vec<String>)>,
    /// S11b, ruling R12; G1 (S11-03) — the keys the plaque window reads build counts under
    /// (`plan_keep::plaque_count_keys`), for a (cell, row key, bound body).
    #[allow(clippy::type_complexity)]
    pub count_keys: Option<(crate::plan_keep::CountKeysStamp, Vec<[u8; 32]>)>,
}

// ── "Show this is mine" ─────────────────────────────────────────────

/// Why a claim did not land, in the words the seat is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimRefusal {
    /// This world does not keep Plan records (asleep, or a joined client's world).
    NotKeptHere,
    /// No secret for this mark is kept for this persona on this computer.
    NotYours,
    /// The challenge is not open: never opened, already used, or forgotten.
    Stale,
    /// The proof does not check out.
    Failed,
    /// T9 — the world's Plan records are full.
    Full,
    /// No fresh nonce could be made.
    NoNonce,
}

impl ClaimRefusal {
    pub fn words(self) -> &'static str {
        match self {
            ClaimRefusal::NotKeptHere => "This world doesn't keep Plan records here.",
            ClaimRefusal::NotYours => "This mark wasn't made by you on this computer.",
            ClaimRefusal::Stale => "That check has run out. Try again.",
            ClaimRefusal::Failed => "That didn't check out.",
            ClaimRefusal::Full => "This world's Plan records are full, so this can't be recorded.",
            ClaimRefusal::NoNonce => "That couldn't be checked just now. Try again.",
        }
    }
}

/// Decision 7 — what the authority asked a claimant to sign, as the authority recorded it. The proof is
/// checked against this record, never against anything the claimant sends back but its signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Challenge {
    pub nonce: [u8; 32],
    pub mark: MarkKey,
    pub design_hash: DesignHash,
    pub world_session: [u8; 32],
    /// The claiming persona's x-only key.
    pub claimant: [u8; 32],
}

/// The authority's open challenges and this world session's id. Runtime only.
#[derive(Clone, Debug, Default)]
pub struct ClaimDesk {
    session: Option<[u8; 32]>,
    /// Oldest first, at most [`MAX_OPEN_CHALLENGES`].
    open: BTreeMap<u64, Challenge>,
    next: u64,
}

impl ClaimDesk {
    /// The challenge `nonce` opened, taken: a nonce is good for one proof only, whatever that proof is.
    fn take(&mut self, nonce: &[u8; 32]) -> Option<Challenge> {
        let at = self.open.iter().find(|(_, c)| &c.nonce == nonce).map(|(&at, _)| at)?;
        self.open.remove(&at)
    }

    /// How many challenges are open.
    pub fn open_count(&self) -> usize {
        self.open.len()
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::persona_store::Owner;
    use crate::plan_keep::KeepRole;
    use crate::world::World;

    fn fresh() -> Option<[u8; 32]> {
        let mut b = [0u8; 32];
        getrandom::fill(&mut b).ok()?;
        Some(b)
    }

    /// The key a claimant is recorded under: the bech32 npub `drew` uses (`hosted_server::verified_npub`).
    pub fn claimant_key(claimant: &[u8; 32]) -> Option<AuthorKey> {
        crate::hosted_server::verified_npub(Some(*claimant)).map(AuthorKey::Npub)
    }

    /// Decision 7, the authority's half — open a challenge for `claimant` to show `mark` (of the body whose
    /// design hash is `design_hash`, as the authority holds it) is theirs: a fresh nonce, recorded with
    /// everything the proof must sign. Only a world that keeps the Plan tables takes claims.
    pub fn challenge(world: &mut World, mark: MarkKey, design_hash: DesignHash, claimant: [u8; 32]) -> Result<Challenge, ClaimRefusal> {
        if world.plan_keep.role() != KeepRole::Keeps {
            return Err(ClaimRefusal::NotKeptHere);
        }
        // Tier 3 S6b-2 (m4): a claim naming a mark whose row signed another design is refused.
        if world.plan_tables.marks.get(&mark).is_some_and(|row| row.design_hash != design_hash) {
            return Err(ClaimRefusal::Failed);
        }
        let desk = &mut world.plan_tables.desk;
        let world_session = match desk.session {
            Some(s) => s,
            None => {
                let s = fresh().ok_or(ClaimRefusal::NoNonce)?;
                desk.session = Some(s);
                s
            }
        };
        let nonce = fresh().ok_or(ClaimRefusal::NoNonce)?;
        let c = Challenge { nonce, mark, design_hash, world_session, claimant };
        desk.open.insert(desk.next, c);
        desk.next += 1;
        while desk.open.len() > MAX_OPEN_CHALLENGES {
            desk.open.pop_first();
        }
        Ok(c)
    }

    /// Decision 7, the seat's half — sign `c` with the secret kept for its mark by the seat's persona under
    /// `root`. A signed-out seat keeps no secrets, and a persona that is not the challenge's claimant cannot
    /// sign for it.
    pub fn sign(root: &std::path::Path, owner: Owner, c: &Challenge) -> Result<[u8; 64], ClaimRefusal> {
        let Owner::Persona(persona) = owner else { return Err(ClaimRefusal::NotYours) };
        if persona != c.claimant {
            return Err(ClaimRefusal::NotYours);
        }
        let secrets = crate::plan_mark::MarkSecrets::load(&crate::plan_mark::secrets_path(root, &persona));
        let secret = secrets.secret_for(&c.mark).ok_or(ClaimRefusal::NotYours)?;
        crate::plan_mark::sign_claim(secret, &c.nonce, &c.design_hash, &c.world_session, &c.claimant)
            .map_err(|_| ClaimRefusal::Failed)
    }

    /// Does this persona keep the secret for `mark` under `root`? (Whether the seat is offered the button.)
    pub fn secret_kept(root: &std::path::Path, owner: Owner, mark: &MarkKey) -> bool {
        let Owner::Persona(persona) = owner else { return false };
        crate::plan_mark::MarkSecrets::load(&crate::plan_mark::secrets_path(root, &persona)).secret_for(mark).is_some()
    }

    /// Decision 7, T9, the authority's half — `claimant`'s proof `sig` for the challenge `nonce` opened. The
    /// challenge is used up whatever happens. On success the design's row records `holds[mark] = claimant`
    /// (a design with no row yet gets one with no `drew`); `drew` is never touched. Refused when the
    /// challenge is not open or not this claimant's, the signature fails, or the tables are full.
    pub fn accept(world: &mut World, claimant: [u8; 32], nonce: &[u8; 32], sig: &[u8; 64]) -> Result<(), ClaimRefusal> {
        let c = world.plan_tables.desk.take(nonce).ok_or(ClaimRefusal::Stale)?;
        if c.claimant != claimant {
            return Err(ClaimRefusal::Stale);
        }
        if world.plan_keep.role() != KeepRole::Keeps {
            return Err(ClaimRefusal::NotKeptHere);
        }
        if !crate::plan_mark::verify_claim(&c.mark, &c.nonce, &c.design_hash, &c.world_session, &c.claimant, sig) {
            return Err(ClaimRefusal::Failed);
        }
        let holder = claimant_key(&c.claimant).ok_or(ClaimRefusal::Failed)?;
        if !world.plan_tables.fits_claim(&c.design_hash, c.mark, &holder) {
            log::warn!("plan tables: full; a claim was refused");
            return Err(ClaimRefusal::Full);
        }
        world.plan_tables.makers.entry(c.design_hash).or_default().holds.insert(c.mark, holder);
        Ok(())
    }

    /// A local seat's whole claim: the authority's challenge, the seat's signature, the authority's check,
    /// in turn (the seat and the authority are one process). `owner` is the seat's stores
    /// (`plan_tables::seat_owner`).
    pub fn claim_as_local_seat(
        world: &mut World,
        root: &std::path::Path,
        owner: Owner,
        mark: MarkKey,
        design_hash: DesignHash,
    ) -> Result<(), ClaimRefusal> {
        let Owner::Persona(persona) = owner else { return Err(ClaimRefusal::NotYours) };
        let c = challenge(world, mark, design_hash, persona)?;
        let sig = match sign(root, owner, &c) {
            Ok(sig) => sig,
            Err(refusal) => {
                // Nothing will answer this challenge.
                world.plan_tables.desk.take(&c.nonce);
                return Err(refusal);
            }
        };
        accept(world, persona, &c.nonce, &sig)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(test)]
mod tests;
