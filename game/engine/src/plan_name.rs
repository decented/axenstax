//! Tier 3 S14 (B §3.4, decision 09 option B) — names that travel: a maker puts their own name on a Plan file.
//!
//! The name is a **statement the maker signs as themselves**: a Nostr event of kind [`PLAN_NAME_KIND`]
//! (27425, never published, signed by the persona on the player's phone through the play pairing, whose
//! allow list gains this one kind), carrying the Plan's design hash and its mark key and nothing anyone typed:
//!
//! ```text
//! kind 27425, content "", tags [["t","axenstax-plan-name"], ["design", <64 hex>], ["mark", <64 hex>],
//!                                ["proof", <128 hex>]]
//! ```
//!
//! `proof` is the mark's own secret signing `plan_mark::name_message(mark, design, persona)` (review blocker):
//! a persona alone cannot name a Plan whose mark secret it does not keep, so someone holding a copy cannot sign
//! their own statement for it. The statement carries exactly these four tags, once each, and nothing else.
//!
//! The "name" a reader is shown is the signer's persona: their own book's pet name for it when they have one,
//! else a short npub. No display name is carried, so nothing typed crosses (B §3.5).
//!
//! **Who may sign.** Only the maker: a seat signed in as a persona that keeps this Plan's mark secret
//! (`plan_claim::secret_kept`), with the household's `NameTravels` grant (§7.5, off until an admin grants it),
//! and only for a marked Plan. Asked at the press and again when the signature comes back.
//!
//! **What a reader checks** ([`signer_of`]): the event's id and signature, the kind, the `t` tag, and that its
//! design and mark are the admitted Plan's own (recomputed by admission, never read from the file). Anything
//! else is dropped, never refused on: the Plan opens unnamed. The name is shown when the file is opened; the
//! Plan held afterwards carries its mark as before, not the name (stated limit).
//!
//! Native only: the web build makes and reads no Plan files.
#![cfg(not(target_arch = "wasm32"))]

use nostr::{Event, EventBuilder, JsonUtil as _, Kind, PublicKey, Tag, UnsignedEvent};

use crate::plan_mark::MarkKey;
use crate::plan_tables::DesignHash;

/// The kind of a maker's name on a Plan (decision 09: "a statement I make as myself").
pub const PLAN_NAME_KIND: u16 = 27425;
/// The `t` tag's value.
pub const TOPIC: &str = "axenstax-plan-name";
/// The longest name statement a file may carry (its JSON), in bytes.
pub const MAX_NAME_BYTES: usize = 2048;

/// The inspect window's button.
pub const SAVE_WITH_MY_NAME: &str = "Save to file with my name";
/// While the phone is asked.
pub const ASKING_THE_PHONE: &str = "Check your phone to put your name on this Plan.";
/// The phone did not sign (refused, unpaired for this, timed out).
pub const NOT_SIGNED: &str =
    "Your name wasn't put on it. If you paired your phone before names could travel, sign out and pair again.";
/// Said when a named file is opened (`{}`: who drew it, as the reader knows them).
pub const DRAWN_BY: &str = "Drawn by {}.";

/// The unsigned statement for `design` with `mark`, by `persona`, carrying the mark secret's `proof`.
pub fn statement(persona: PublicKey, design: &DesignHash, mark: &MarkKey, proof: &[u8; 64]) -> Result<UnsignedEvent, String> {
    let tags = [
        Tag::parse(["t", TOPIC]).map_err(|e| e.to_string())?,
        Tag::parse(["design", hex::encode(design).as_str()]).map_err(|e| e.to_string())?,
        Tag::parse(["mark", hex::encode(mark.0).as_str()]).map_err(|e| e.to_string())?,
        Tag::parse(["proof", hex::encode(proof).as_str()]).map_err(|e| e.to_string())?,
    ];
    Ok(EventBuilder::new(Kind::Custom(PLAN_NAME_KIND), "").tags(tags).build(persona))
}

/// The persona that signed `json` as the maker of the Plan whose admitted design is `design` and mark is
/// `mark`; `None` for anything that does not check out (a Plan with no checked mark has no name).
pub fn signer_of(json: &str, design: &DesignHash, mark: Option<&MarkKey>) -> Option<[u8; 32]> {
    let mark = mark?;
    if json.len() > MAX_NAME_BYTES {
        return None;
    }
    let event = Event::from_json(json).ok()?;
    if event.verify().is_err() || event.kind != Kind::Custom(PLAN_NAME_KIND) || !event.content.is_empty() {
        return None;
    }
    // Exactly the four tags, once each, two fields each (review major: no other tag carries anything).
    let tags: Vec<&[String]> = event.tags.iter().map(|t| t.as_slice()).collect();
    if tags.len() != 4 || tags.iter().any(|s| s.len() != 2) {
        return None;
    }
    let tag = |name: &str| {
        let mut found = tags.iter().filter(|s| s[0] == name);
        match (found.next(), found.next()) {
            (Some(s), None) => Some(s[1].as_str()),
            _ => None,
        }
    };
    if tag("t") != Some(TOPIC)
        || tag("design") != Some(hex::encode(design).as_str())
        || tag("mark") != Some(hex::encode(mark.0).as_str())
    {
        return None;
    }
    let proof: [u8; 64] = hex::decode(tag("proof")?).ok()?.try_into().ok()?;
    let persona = event.pubkey.to_bytes();
    crate::plan_mark::verify_name(mark, design, &persona, &proof).then_some(persona)
}

/// The persona whose name the Plan file `bytes` carries and checks out against the Plan as admitted here (its
/// recomputed design hash and checked mark); `None` for an unnamed file, or a name that does not check out.
pub fn named_by(bytes: &[u8]) -> Option<[u8; 32]> {
    let (incoming, name) = crate::plan_file::decode_named(bytes).ok()?;
    let name = name?;
    let admitted = crate::plan_file::admit(incoming).ok()?;
    let design = crate::plan_wash::design_hash(&admitted.plan);
    signer_of(&name, &design, admitted.mark.as_ref().map(|m| &m.key))
}

/// Whether the persona signed in may put their name on a Plan now: the household's `NameTravels` grant for
/// them (§7.5; off for everyone until an admin grants it), read from the files at the question.
pub fn may_name_now(persona: &PublicKey) -> bool {
    let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
    may_name(store.household(), persona)
}

/// [`may_name_now`] against `household` as the caller read it (the final write asks it under the household
/// writers' lock, review major).
pub fn may_name(household: &crate::admin::Household, persona: &PublicKey) -> bool {
    use crate::capability::{Capability, PlayerRef, PolicyCtx};
    let now = crate::letters::now_secs();
    crate::capability::can(&PlayerRef::Persona(*persona), Capability::NameTravels, &PolicyCtx { household, now, operator_allows: true })
}

/// Said when the household has not given this player `NameTravels`.
pub const NAMES_OFF: &str = "Putting your name on Plans needs a grown-up's yes on this computer.";

/// What a reader calls `persona`: their own book's pet name for it, else a short npub (never hex).
pub fn reader_name(book: &[crate::contacts::Contact], persona: &[u8; 32]) -> String {
    crate::contacts::find(book, persona)
        .and_then(|row| row.display_name.clone())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| {
            PublicKey::from_slice(persona)
                .ok()
                .and_then(|pk| nostr::ToBech32::to_bech32(&pk).ok())
                .map_or_else(|| "someone".to_string(), |npub| crate::friends_ui::short_npub(&npub))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_mark::{fresh_secret, sign_name, MarkSecret};
    use nostr::Keys;

    const DESIGN: DesignHash = [7u8; 32];

    fn mark() -> (MarkSecret, MarkKey) {
        let secret = fresh_secret().unwrap();
        let key = secret.key().unwrap();
        (secret, key)
    }

    /// The statement `keys` signs, with the proof `secret` gives for `persona` (normally `keys`' own).
    fn signed_with(keys: &Keys, secret: &MarkSecret, design: &DesignHash, persona: &[u8; 32], extra: Option<Tag>) -> String {
        let key = secret.key().unwrap();
        let proof = sign_name(secret, design, persona).unwrap();
        let mut unsigned = statement(keys.public_key(), design, &key, &proof).unwrap();
        if let Some(tag) = extra {
            unsigned = EventBuilder::new(Kind::Custom(PLAN_NAME_KIND), "")
                .tags(unsigned.tags.iter().cloned().chain([tag]))
                .build(keys.public_key());
        }
        unsigned.sign_with_keys(keys).unwrap().as_json()
    }

    fn signed(keys: &Keys, secret: &MarkSecret, design: &DesignHash) -> String {
        signed_with(keys, secret, design, &keys.public_key().to_bytes(), None)
    }

    #[test]
    fn the_maker_s_statement_names_them_for_this_design_and_mark_only() {
        let keys = Keys::generate();
        let (secret, key) = mark();
        let json = signed(&keys, &secret, &DESIGN);
        assert_eq!(signer_of(&json, &DESIGN, Some(&key)), Some(keys.public_key().to_bytes()));
        assert_eq!(signer_of(&json, &[8u8; 32], Some(&key)), None, "another design");
        assert_eq!(signer_of(&json, &DESIGN, Some(&mark().1)), None, "another mark");
        assert_eq!(signer_of(&json, &DESIGN, None), None, "no checked mark, no name");
    }

    /// Review blocker — a persona that does not keep the mark's secret cannot name the Plan: its own statement
    /// for the public design and mark has no proof, and the maker's proof is for the maker's persona.
    #[test]
    fn a_holder_of_a_copy_cannot_sign_their_own_name_onto_it() {
        let maker = Keys::generate();
        let taker = Keys::generate();
        let (secret, key) = mark();
        let stolen = signed_with(&taker, &secret, &DESIGN, &maker.public_key().to_bytes(), None);
        assert_eq!(signer_of(&stolen, &DESIGN, Some(&key)), None, "the maker's proof does not name the taker");
        let (own_secret, _) = mark();
        let own = signed_with(&taker, &own_secret, &DESIGN, &taker.public_key().to_bytes(), None);
        assert_eq!(signer_of(&own, &DESIGN, Some(&key)), None, "a proof by another mark's secret");
    }

    /// Review major — a statement with any tag beyond its four (or one twice) names nobody.
    #[test]
    fn a_statement_carrying_anything_else_names_nobody() {
        let keys = Keys::generate();
        let (secret, key) = mark();
        let pk = keys.public_key().to_bytes();
        for extra in [Tag::parse(["note", "hello"]).unwrap(), Tag::parse(["t", TOPIC]).unwrap()] {
            let json = signed_with(&keys, &secret, &DESIGN, &pk, Some(extra));
            assert_eq!(signer_of(&json, &DESIGN, Some(&key)), None);
        }
    }

    #[test]
    fn a_tampered_or_foreign_statement_names_nobody() {
        let keys = Keys::generate();
        let (secret, key) = mark();
        let json = signed(&keys, &secret, &DESIGN);
        let forged = json.replace(&keys.public_key().to_hex(), &Keys::generate().public_key().to_hex());
        assert_eq!(signer_of(&forged, &DESIGN, Some(&key)), None, "the signature no longer checks out");
        let other_kind = EventBuilder::new(Kind::Custom(1), "")
            .tags([Tag::parse(["t", TOPIC]).unwrap()])
            .build(keys.public_key())
            .sign_with_keys(&keys)
            .unwrap()
            .as_json();
        assert_eq!(signer_of(&other_kind, &DESIGN, Some(&key)), None);
        assert_eq!(signer_of("not json", &DESIGN, Some(&key)), None);
        assert_eq!(signer_of(&"x".repeat(MAX_NAME_BYTES + 1), &DESIGN, Some(&key)), None);
    }

    #[test]
    fn a_reader_sees_their_own_pet_name_or_a_short_npub() {
        let keys = Keys::generate();
        let pk = keys.public_key().to_bytes();
        let shown = reader_name(&[], &pk);
        assert!(shown.starts_with("npub1"), "{shown}");
        assert!(!shown.contains(&keys.public_key().to_hex()), "never hex");
    }
}
