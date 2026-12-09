//! Who may join an online-hosted world — the whole rule, in one pure function.
//!
//! Named `online_admission` because `crate::admission` already exists and means
//! something else entirely (capacity: is the server full). This module is about
//! *identity*: is this person somebody the host actually knows, or somebody
//! holding an invite the host just minted.
//!
//! The rule (spec §3.3):
//!
//! ```text
//! admit(offer, contacts, approvals, active_bearer, claims, letters, now) =
//!     if counts(persona's row, approvals)             -> Accept(AlreadyContact)
//!        (Kin or Kith, and approved where the household says so: S10 decision 5)
//!     else if not approved where the household says so -> Refuse(NotAContact)
//!     else if persona holds an open letter (S13)      -> Accept(ByLetter)
//!     else if bearer is claimed by somebody else      -> Refuse(BearerInvalid)
//!     else if bearer is this persona's, or the live
//!          unclaimed one, and is unexpired            -> Accept(ByInvite)
//!     else                                            -> Refuse(...)
//! ```
//!
//! **Ken does not admit.** Ken is one-way recognition — I pinned you, you did
//! not pin me — and `comms.rs` already treats it as hear-only. Pinning somebody
//! must not hand them a key to your house either.
//!
//! Refusals are mostly **never sent**. A stranger gets silence, because an
//! answer is itself information ("yes, somebody is hosting here"). Only
//! `ProtocolMismatch` and `Full` go on the wire, and only to somebody who was
//! already entitled to reach the host.
#![cfg(not(target_arch = "wasm32"))]

use crate::comms::Tier;
use crate::contacts::Contact;
use crate::invite::BEARER_LEN;

/// Why a join was admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmitReason {
    /// Already in the host's book at Kin or Kith.
    AlreadyContact,
    /// Presented the session's live bearer, or one they already own. The caller
    /// records the claim and a session allowlist entry, and no contact row: an
    /// invite lets one person into this world, it doesn't make them a friend.
    ByInvite,
    /// Tier 3 S13 — holds an open letter for this world (`letters`: the host's 30-day pass, read from
    /// `<world dir>/letters.json`). Like an invite: an allowlist entry and no contact row.
    ByLetter,
}

/// Why a join was refused. `ProtocolMismatch` and `Full` are decided by the
/// caller (they are not identity questions) but live here so one enum covers
/// every refusal that can appear in an `Answer`.
///
/// Every variant here is one the host actually produces. A `HostBusy` was
/// carried for a while and never emitted by anything; a refusal nobody can
/// send is a wire word with no meaning, and the joiner's `on_answer` would map
/// it to "they didn't answer" anyway. Add one back the same day something
/// produces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAContact,
    BearerInvalid,
    BearerExpired,
    ProtocolMismatch,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    Accept(AdmitReason),
    Refuse(Refusal),
}

/// The invite a host currently has open. Minting a fresh invite replaces this,
/// which is what "retires the old bearer" means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveBearer {
    pub bearer: [u8; BEARER_LEN],
    pub expires_at: u64,
}

/// A bearer that has let somebody in, and the one persona it now opens for.
///
/// In memory only, in the `OnlineHost`: a root host's bearer dies with that
/// host, so its owner does too. Kept after a fresh invite replaces the live
/// bearer, so inviting a second friend doesn't lock the first out of reconnecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BearerClaim {
    pub bearer: [u8; BEARER_LEN],
    pub owner: [u8; 32],
    pub expires_at: u64,
    /// The handover context of the link this bearer came in, which is what its
    /// owner offers and must be answered with after the live link has moved on.
    pub context: Option<crate::rendezvous::payload::HandoverContext>,
}

/// Whether a tier is close enough to play in someone's world.
///
/// An explicit enumeration rather than `tier <= Kith`: `Tier` is deliberately
/// not `Ord` (see the derive comment in `comms.rs`), so reordering the variants
/// cannot silently widen this.
pub fn admits_play(tier: Tier) -> bool {
    matches!(tier, Tier::Kin | Tier::Kith)
}

/// What household approval adds to the play rule, for the persona whose book
/// this is (Tier 3 S10 decision 5). Built from the household by
/// `persona_gate::approvals_for`; asked at every reader of the book (the
/// friends column's Join, the online host's allowlist and `set_book`, and
/// [`admit`]) through [`counts`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Approvals {
    /// No household approval applies: this machine has no admin, the player is
    /// an admin, or the book is the install's (a process with no sign-in).
    NotNeeded,
    /// A player who is not an admin, on a machine that has one: a contact counts
    /// once an admin approved it for this player. With "New contacts need my yes"
    /// switched off by an admin's signed record, a row that is this persona's own
    /// counts without one; a row nobody has said is theirs never does.
    Needed { switch_on: bool, approved: Vec<[u8; 32]> },
}

impl Approvals {
    /// Nobody counts (the restricted policy: a household file that cannot be read).
    pub fn nobody() -> Approvals {
        Approvals::Needed { switch_on: true, approved: Vec::new() }
    }
}

/// The book's rule (S10 decision 5): the play rule ([`admits_play`]: `Kin` or
/// `Kith`, so a `Stranger` visit row and a hear-only `Ken` row never count)
/// **and** household approval for a player who is not an admin.
pub fn counts(c: &Contact, approvals: &Approvals) -> bool {
    admits_play(c.tier) && approval_allows(c, approvals)
}

/// The household half of [`counts`], whatever the row's tier: chat reads it too (Tier 3 S10a
/// G3b-1, `chat_rules`), where a hear-only `Ken` row still hears.
pub fn approval_allows(c: &Contact, approvals: &Approvals) -> bool {
    match approvals {
        Approvals::NotNeeded => true,
        Approvals::Needed { switch_on, approved } => {
            approved.contains(&c.pubkey) || (!*switch_on && !c.needs_approval_whatever_the_switch())
        }
    }
}

/// [`counts`] for whoever `book` holds under `pubkey` (nobody: `false`).
pub fn counts_in(book: &[Contact], pubkey: &[u8; 32], approvals: &Approvals) -> bool {
    crate::contacts::find(book, pubkey).is_some_and(|c| counts(c, approvals))
}

/// Whether household approval lets an invite admit `persona` (Tier 3 S10a; see [`admit`]).
pub fn invite_may_admit(persona: &[u8; 32], approvals: &Approvals) -> bool {
    match approvals {
        Approvals::NotNeeded => true,
        Approvals::Needed { approved, .. } => approved.contains(persona),
    }
}

/// Constant-time 16-byte comparison. A bearer is a shared secret, and the
/// number of relay round-trips an attacker can drive is not something this
/// process controls, so the comparison does not short-circuit on the first
/// differing byte. No new dependency — it is four lines.
pub(crate) fn bearer_eq(a: &[u8; BEARER_LEN], b: &[u8; BEARER_LEN]) -> bool {
    let mut diff = 0u8;
    for i in 0..BEARER_LEN {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// The admission decision. Pure: `now` is unix seconds, injected.
pub fn admit(
    persona: &[u8; 32],
    offered: Option<[u8; BEARER_LEN]>,
    book: &[Contact],
    approvals: &Approvals,
    active: Option<&ActiveBearer>,
    claims: &[BearerClaim],
    letters: &[[u8; 32]],
    now: u64,
) -> Admission {
    if counts_in(book, persona, approvals) {
        return Admission::Accept(AdmitReason::AlreadyContact);
    }
    // Tier 3 S10a: an invite lets in only somebody the household lets this host's world take.
    // For a player who is not an admin on a machine with one, that is a persona an admin has
    // approved for them, whatever the switch says (an invitee is nobody's contact row, so
    // nothing has vouched for them). Refused as somebody with no invite is: in silence.
    if !invite_may_admit(persona, approvals) {
        return Admission::Refuse(Refusal::NotAContact);
    }
    // Tier 3 S13: a letter (the host's own pass, already open at `now`) admits its holder as an invite does,
    // and needs no bearer. The household's approval was asked just above, as for an invite.
    if letters.contains(persona) {
        return Admission::Accept(AdmitReason::ByLetter);
    }
    // A claimed bearer opens for its owner until it expires and for nobody else.
    // `BearerInvalid` is never sent, so a second persona hears what somebody
    // with no invite hears: nothing.
    if let Some(claim) = offered.and_then(|o| claims.iter().find(|c| bearer_eq(&c.bearer, &o))) {
        return if now > claim.expires_at {
            Admission::Refuse(Refusal::BearerExpired)
        } else if claim.owner == *persona {
            Admission::Accept(AdmitReason::ByInvite)
        } else {
            Admission::Refuse(Refusal::BearerInvalid)
        };
    }
    match (offered, active) {
        (Some(offered), Some(active)) if bearer_eq(&offered, &active.bearer) => {
            if now <= active.expires_at {
                Admission::Accept(AdmitReason::ByInvite)
            } else {
                Admission::Refuse(Refusal::BearerExpired)
            }
        }
        // A bearer was presented but it isn't the live one (or there is no live
        // one at all).
        (Some(_), _) => Admission::Refuse(Refusal::BearerInvalid),
        (None, _) => Admission::Refuse(Refusal::NotAContact),
    }
}

/// Whether a refusal may be put on the wire at all.
///
/// Silence is the default. `NotAContact` and the bearer refusals would tell a
/// stranger that somebody is hosting here and that their guess was close, so
/// they are never sent. `ProtocolMismatch` and `Full` are actionable facts for
/// somebody who already got through the door once.
pub fn is_reply_worthy(r: Refusal) -> bool {
    matches!(r, Refusal::ProtocolMismatch | Refusal::Full)
}

/// The wire spelling of a refusal, for the `Answer.reason` field.
pub fn refusal_wire(r: Refusal) -> &'static str {
    match r {
        Refusal::NotAContact => "not-a-contact",
        Refusal::BearerInvalid => "bearer-invalid",
        Refusal::BearerExpired => "bearer-expired",
        Refusal::ProtocolMismatch => "protocol-mismatch",
        Refusal::Full => "full",
    }
}

/// Inverse of [`refusal_wire`]. Unknown text yields `None` rather than a
/// default, so a future refusal kind reads as "unexplained" and not as "full".
pub fn refusal_from_wire(s: &str) -> Option<Refusal> {
    match s {
        "not-a-contact" => Some(Refusal::NotAContact),
        "bearer-invalid" => Some(Refusal::BearerInvalid),
        "bearer-expired" => Some(Refusal::BearerExpired),
        "protocol-mismatch" => Some(Refusal::ProtocolMismatch),
        "full" => Some(Refusal::Full),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comms::{Tier, ALL_TIERS};
    use crate::contacts::{AddedVia, Contact};

    const ALICE: [u8; 32] = [1u8; 32];
    const BEARER: [u8; 16] = [7u8; 16];
    const WRONG: [u8; 16] = [8u8; 16];

    fn book_at(tier: Tier) -> Vec<Contact> {
        vec![Contact {
            pubkey: ALICE,
            display_name: Some("Alice".to_string()),
            tier,
            scope: crate::contacts::Scope::Own,
            runtime_pubkey: None,
            added_via: AddedVia::Kenspeckle,
            added_at: 0,
            last_joined: None,
        }]
    }

    fn active() -> ActiveBearer {
        ActiveBearer { bearer: BEARER, expires_at: 1_000 }
    }

    #[test]
    fn every_tier_is_decided_and_only_kin_and_kith_play() {
        // Exhaustive over the tier axis, so adding a tier later fails here
        // rather than silently defaulting somebody in.
        for tier in ALL_TIERS {
            let got = admit(&ALICE, None, &book_at(tier), &Approvals::NotNeeded, Some(&active()), &[], &[], 500);
            match tier {
                Tier::Kin | Tier::Kith => {
                    assert_eq!(got, Admission::Accept(AdmitReason::AlreadyContact), "{tier:?}")
                }
                // Ken is hear-only in comms; it is not "play in my world".
                Tier::Ken | Tier::Stranger => {
                    assert_eq!(got, Admission::Refuse(Refusal::NotAContact), "{tier:?}")
                }
            }
        }
    }

    #[test]
    fn a_stranger_with_the_live_bearer_is_admitted() {
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, Some(&active()), &[], &[], 500),
            Admission::Accept(AdmitReason::ByInvite)
        );
    }

    #[test]
    fn the_bearer_is_valid_up_to_and_including_its_expiry_second() {
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, Some(&active()), &[], &[], 1_000),
            Admission::Accept(AdmitReason::ByInvite)
        );
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, Some(&active()), &[], &[], 1_001),
            Admission::Refuse(Refusal::BearerExpired)
        );
    }

    #[test]
    fn a_wrong_bearer_is_invalid_not_expired() {
        assert_eq!(
            admit(&ALICE, Some(WRONG), &[], &Approvals::NotNeeded, Some(&active()), &[], &[], 500),
            Admission::Refuse(Refusal::BearerInvalid)
        );
    }

    #[test]
    fn a_bearer_with_no_invite_open_is_invalid() {
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, None, &[], &[], 500),
            Admission::Refuse(Refusal::BearerInvalid)
        );
    }

    #[test]
    fn a_stranger_with_no_bearer_is_simply_not_a_contact() {
        assert_eq!(
            admit(&ALICE, None, &[], &Approvals::NotNeeded, Some(&active()), &[], &[], 500),
            Admission::Refuse(Refusal::NotAContact)
        );
    }

    #[test]
    fn being_a_contact_beats_a_wrong_bearer() {
        // A Kith friend who pasted a stale link still gets in.
        assert_eq!(
            admit(&ALICE, Some(WRONG), &book_at(Tier::Kith), &Approvals::NotNeeded, Some(&active()), &[], &[], 500),
            Admission::Accept(AdmitReason::AlreadyContact)
        );
    }

    fn claim(owner: [u8; 32]) -> BearerClaim {
        BearerClaim { bearer: BEARER, owner, expires_at: 1_000, context: None }
    }

    #[test]
    fn a_claimed_bearer_opens_for_its_owner_alone_until_it_expires() {
        const BOB: [u8; 32] = [2u8; 32];
        let claims = [claim(ALICE)];
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, Some(&active()), &claims, &[], 1_000),
            Admission::Accept(AdmitReason::ByInvite)
        );
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, Some(&active()), &claims, &[], 1_001),
            Admission::Refuse(Refusal::BearerExpired)
        );
        let refused = admit(&BOB, Some(BEARER), &[], &Approvals::NotNeeded, Some(&active()), &claims, &[], 500);
        assert_eq!(refused, Admission::Refuse(Refusal::BearerInvalid));
        assert!(!is_reply_worthy(Refusal::BearerInvalid), "silence, as with no invite");
    }

    #[test]
    fn a_claim_outlives_the_live_bearer_for_its_owner_only() {
        // A fresh invite has replaced the live bearer. The owner still gets in on
        // the old one; the old one is no use to anybody else, and the owner's
        // claim says nothing about the new bearer.
        const NEW: [u8; 16] = [9u8; 16];
        const BOB: [u8; 32] = [2u8; 32];
        let live = ActiveBearer { bearer: NEW, expires_at: 2_000 };
        let claims = [claim(ALICE)];
        assert_eq!(
            admit(&ALICE, Some(BEARER), &[], &Approvals::NotNeeded, Some(&live), &claims, &[], 500),
            Admission::Accept(AdmitReason::ByInvite)
        );
        assert_eq!(
            admit(&BOB, Some(BEARER), &[], &Approvals::NotNeeded, Some(&live), &claims, &[], 500),
            Admission::Refuse(Refusal::BearerInvalid)
        );
        assert_eq!(
            admit(&BOB, Some(NEW), &[], &Approvals::NotNeeded, Some(&live), &claims, &[], 500),
            Admission::Accept(AdmitReason::ByInvite)
        );
    }

    #[test]
    fn a_claim_does_nothing_for_someone_who_presents_no_bearer() {
        assert_eq!(
            admit(&ALICE, None, &[], &Approvals::NotNeeded, Some(&active()), &[claim(ALICE)], &[], 500),
            Admission::Refuse(Refusal::NotAContact),
            "a reconnect needs the link: the claim isn't a standing right"
        );
    }

    #[test]
    fn only_protocol_mismatch_and_full_are_ever_answered() {
        // The host stays SILENT to strangers — an answer would confirm it is
        // there and hosting. Only the two refusals that are useful to a person
        // who is already entitled to know get sent.
        assert!(is_reply_worthy(Refusal::ProtocolMismatch));
        assert!(is_reply_worthy(Refusal::Full));
        for r in [
            Refusal::NotAContact,
            Refusal::BearerInvalid,
            Refusal::BearerExpired,
        ] {
            assert!(!is_reply_worthy(r), "{r:?} must never be sent");
        }
    }

    #[test]
    fn refusal_wire_round_trips() {
        for r in [
            Refusal::NotAContact,
            Refusal::BearerInvalid,
            Refusal::BearerExpired,
            Refusal::ProtocolMismatch,
            Refusal::Full,
        ] {
            assert_eq!(refusal_from_wire(refusal_wire(r)), Some(r));
        }
        assert_eq!(refusal_from_wire("something-else"), None);
    }

    /// Tier 3 S13 — a letter admits its holder with no bearer, and only while the household lets an invite
    /// admit them; a contact is still a contact; somebody without one still hears nothing.
    #[test]
    fn a_letter_admits_its_holder_as_an_invite_would() {
        const BOB: [u8; 32] = [2u8; 32];
        let letters = [ALICE];
        assert_eq!(
            admit(&ALICE, None, &[], &Approvals::NotNeeded, Some(&active()), &[], &letters, 500),
            Admission::Accept(AdmitReason::ByLetter)
        );
        assert_eq!(
            admit(&BOB, None, &[], &Approvals::NotNeeded, Some(&active()), &[], &letters, 500),
            Admission::Refuse(Refusal::NotAContact)
        );
        assert_eq!(
            admit(&ALICE, None, &book_at(Tier::Kith), &Approvals::NotNeeded, Some(&active()), &[], &letters, 500),
            Admission::Accept(AdmitReason::AlreadyContact)
        );
        let unapproved = Approvals::Needed { switch_on: true, approved: vec![] };
        assert_eq!(
            admit(&ALICE, None, &[], &unapproved, Some(&active()), &[], &letters, 500),
            Admission::Refuse(Refusal::NotAContact),
            "on an administered machine a letter, like an invite, needs the admin's yes for that persona"
        );
        let approved = Approvals::Needed { switch_on: true, approved: vec![ALICE] };
        assert_eq!(
            admit(&ALICE, None, &[], &approved, Some(&active()), &[], &letters, 500),
            Admission::Accept(AdmitReason::ByLetter)
        );
    }
}
