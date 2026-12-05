//! Tier 3 S9-3 — who did something in a Work, and the one participant rule (plan §3, review "New 1").
//!
//! A [`WorkKey`] is the only identity field 69 holds. This module makes one from a body and turns a raw key
//! into the canonical participant every count stores:
//! - a local seat ([`local`]): seat 0 signed in with a PROVEN persona (`persona_bound::proven_persona`: a live QR
//!   pairing or an answered challenge) is that persona's `Npub` (taken from ONE read of the sign-in,
//!   `persona_bound::Stamp::at`, never from `Stamp::now`); every other local seat, seat 0 signed out, and seat 0
//!   signed in from the offline cache or an unproven pasted pairing, is `Home`, the one home credit;
//! - a joiner ([`joiner`]): the npub the server verified, or no key at all (no deed, hold or thanks);
//! - [`participant`]: `Npub` stays itself; `Home` is the Work's `home_as` once bound; `Someone` (a carried home
//!   credit) is never a person.
//!
//! `home_as` binds once ([`bind_home`]), and only to a persona proven at that moment ([`home_for`]): on an owned
//! world only when that persona IS the saved owner (the saved owner alone binds nothing: a world's first save
//! claims whatever key is published, an offline cached one included), on an unowned world to the first proven
//! persona. In S9-3 the pick is the only production write that binds it; [`acting`] is
//! the entry later local actions (S9-4 on) will take, binding an unbound home credit to the first proven persona
//! that acts in that Work at a local seat, and has no production caller yet. In that same call every `Home` in the
//! row becomes that npub, so the home credit and the persona at the keyboard are one person for that Work. Once
//! bound it never changes.

use super::state::{npub_of, SavedWork, WorkKey};
use super::table::Works;

/// The key of local seat `seat`, whose persona (from `persona_bound::Stamp::at`, or the binding a seat-0 commit is
/// handed) is `persona`: seat 0 signed in is that persona; every other local seat, and seat 0 signed out, is the
/// home credit.
pub fn local(seat: usize, persona: Option<[u8; 32]>) -> WorkKey {
    match persona {
        Some(key) if seat == 0 => WorkKey::Npub(npub_of(&key)),
        _ => WorkKey::Home,
    }
}

/// The key of a joiner: the npub the server verified for it (`ServerPlayer::verified_pubkey`), or none (a joiner
/// with no verified key holds no deed, no hold and no thanks).
pub fn joiner(verified: Option<[u8; 32]>) -> Option<WorkKey> {
    verified.map(|key| WorkKey::Npub(npub_of(&key)))
}

/// The world's owner persona (`WorldMeta.owner_pubkey`, lowercase hex) as an npub, if it is a 32-byte key.
pub fn owner_npub(owner_hex: Option<&str>) -> Option<String> {
    let mut key = [0u8; 32];
    hex::decode_to_slice(owner_hex?, &mut key).ok()?;
    Some(npub_of(&key))
}

/// Who the home credit may be bound to now (S9-3 owner-path fix, the participant rule): `proven` is a raw local key
/// made from a persona proven at this moment (`local` fed by the persona a `persona_bound` commit hands, which is
/// `proven_persona`). Its npub, when the world has no owner or `owner` (the saved owner, as an npub) is that same
/// npub; otherwise nobody. The saved owner is never bound on its own: it may have been claimed by an unproven key.
pub fn home_for(owner: Option<&str>, proven: &WorkKey) -> Option<String> {
    let WorkKey::Npub(n) = proven else { return None };
    match owner {
        Some(o) if o != n => None,
        _ => Some(n.clone()),
    }
}

/// The participant rule: the canonical key a raw key counts as in `work`. Every place that records or counts a
/// person stores only what this returns. `Npub(n)` is itself; `Home` is `Npub(home_as)` once the Work's home
/// credit is bound, else `Home`; `Someone` is never a person (`None`).
pub fn participant(work: &SavedWork, raw: &WorkKey) -> Option<WorkKey> {
    match raw {
        WorkKey::Npub(_) => Some(raw.clone()),
        WorkKey::Home => Some(work.home_as.clone().unwrap_or(WorkKey::Home)),
        WorkKey::Someone => None,
    }
}

/// Bind row `at`'s home credit to `npub` (plan §3): `home_as` becomes it and every `Home` in the row becomes it,
/// in one write that bumps `rev` (`Works::grow`, inside the row's own reservation). A deed the rewrite makes twice
/// (the home credit's and the persona's own) is kept once, the first; two `laid` entries of one person become one,
/// their cells joined up to [`super::state::LAID_CAP`] (a cell sits in one entry at most, so none is dropped twice). Nothing when `npub` is not a well-formed npub, when the row is already bound
/// (`home_as` never changes) or when there is no such row. `true` when it bound.
pub fn bind_home(works: &mut Works, at: usize, npub: &str) -> bool {
    if !super::state::is_npub(npub) || works.get(at).is_none_or(|w| w.home_as.is_some()) {
        return false;
    }
    works.grow(at, |w| {
        w.rewrite_home(npub);
        let mut seen = std::collections::BTreeSet::new();
        w.deeds.retain(|d| seen.insert(d.clone()));
        let mut laid: Vec<(WorkKey, Vec<crate::places::state::Cell>)> = Vec::with_capacity(w.laid.len());
        for (k, cells) in w.laid.drain(..) {
            match laid.iter_mut().find(|(seen, _)| *seen == k) {
                Some((_, mine)) => {
                    for c in cells {
                        if mine.len() < usize::from(super::state::LAID_CAP) && !mine.contains(&c) {
                            mine.push(c);
                        }
                    }
                }
                None => laid.push((k, cells)),
            }
        }
        w.laid = laid;
    })
}

/// A body acted in row `at`'s Work (plan §3): the entry every later action (S9-4 on) takes before it records a
/// person; no production caller in S9-3, where the pick binds by itself. `raw` must come from [`local`] fed by a
/// proven persona (`persona_bound`), or [`joiner`]. A verified
/// persona acting at a LOCAL seat binds an unbound home credit to itself first ([`bind_home`]) when [`home_for`]
/// allows it (`owner`: the world's saved owner as an npub; a persona that is not the owner never binds it); a
/// joiner never binds it. Returns the participant the action counts as (`None` for `Someone`, or for no row).
pub fn acting(works: &mut Works, at: usize, raw: &WorkKey, local_seat: bool, owner: Option<&str>) -> Option<WorkKey> {
    if local_seat
        && works.get(at).is_some_and(|w| w.home_as.is_none())
        && let Some(n) = home_for(owner, raw)
    {
        bind_home(works, at, &n);
    }
    participant(works.get(at)?, raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::testing;

    #[test]
    fn a_local_seat_is_its_persona_only_at_seat_0_and_a_joiner_is_its_verified_key() {
        assert_eq!(local(0, Some([7; 32])), WorkKey::Npub(testing::npub(7)));
        assert_eq!(local(0, None), WorkKey::Home);
        assert_eq!(local(1, Some([7; 32])), WorkKey::Home, "seat 1 signs nobody in");
        assert_eq!(joiner(Some([3; 32])), Some(testing::person(3)));
        assert_eq!(joiner(None), None, "a keyless joiner has no key");
        assert_eq!(owner_npub(Some(&hex::encode([9u8; 32]))), Some(testing::npub(9)));
        assert_eq!(owner_npub(Some("not hex")), None);
        assert_eq!(owner_npub(None), None);
    }
}
