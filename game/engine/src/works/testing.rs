//! Tier 3 S9-2 — Work rows built without gameplay, for this step's tests and the later steps' (plan §S9-2,
//! "`works::testing`"). Test builds only.

use super::state::{SavedWork, SavedWorks, Setter, Thanks, WorkKey};
use crate::places::state::{Cell, PlaceKey};

/// A well-formed npub of `key` (bech32 of the 32 bytes, as NIP-19 writes it; whether the key is a curve point
/// does not matter to field 69, which checks the form only).
pub(crate) fn npub_of(key: &[u8; 32]) -> String {
    use super::state::{polymod, BECH32};
    let mut data = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in key {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            data.push(((acc >> bits) & 31) as u8);
        }
    }
    data.push(((acc << (5 - bits)) & 31) as u8);
    let hrp = b"npub";
    let expanded: Vec<u8> = hrp.iter().map(|c| c >> 5).chain([0]).chain(hrp.iter().map(|c| c & 31)).chain(data.iter().copied()).chain([0; 6]).collect();
    let m = polymod(expanded.into_iter()) ^ 1;
    data.extend((0..6).map(|i| ((m >> (5 * (5 - i))) & 31) as u8));
    let mut s = String::from("npub1");
    s.extend(data.iter().map(|d| BECH32[usize::from(*d)] as char));
    s
}

/// A valid npub, distinct per `n`.
pub(crate) fn npub(n: u8) -> String {
    npub_of(&[n; 32])
}

pub(crate) fn person(n: u8) -> WorkKey {
    WorkKey::Npub(npub(n))
}

/// The Lighthouse just chosen at `stone`, in the Place at `place`, incarnation 1.
pub(crate) fn chosen(place: PlaceKey, stone: Cell) -> SavedWork {
    SavedWork::chosen(super::def::LIGHTHOUSE, place, 1, stone, 100, 3)
}

/// A Work under way with every field set: persons, the home credit, a carried home credit, hands, a washed
/// socket, every working figure, deeds, thanks, Ribbons and a raising (never all together in play; a wash or a
/// round trip must handle each).
pub(crate) fn full(place: PlaceKey, stone: Cell) -> SavedWork {
    let mut w = chosen(place, stone);
    w.stage = 1;
    w.step = 1;
    w.step_started_tick = 4_000;
    w.stage_anchor = Some((stone.0 + 1, stone.1, stone.2));
    w.stage_starter = Some(WorkKey::Home);
    w.last_hand_day = 5;
    w.hands_ready = 1;
    w.hands_used_keystones = 1;
    w.sockets = vec![(0, Setter::Person(person(1))), (1, Setter::Hand), (2, Setter::Person(WorkKey::Home)), (3, Setter::Washed)];
    w.laid = vec![(person(1), 32), (WorkKey::Home, 7)];
    w.planted = vec![((stone.0 + 8, stone.1, stone.2), WorkKey::Home), ((stone.0 + 9, stone.1, stone.2), person(2))];
    w.grown = vec![(3, 1, stone.1 as i16, Some(person(2))), (4, 2, stone.1 as i16, None)];
    w.deeds = vec![(0, 0, WorkKey::Home), (1, 0, person(1)), (2, 1, WorkKey::Someone)];
    w.thanks = vec![Thanks { from: person(2), to: WorkKey::Home, part: 0, day: 4 }];
    w.ribbons = vec![((stone.0 + 2, stone.1 + 1, stone.2), person(2))];
    w.raisings = Vec::new();
    w
}

/// A raised Work (lesser), with its raising and an unbound home credit.
pub(crate) fn raised(place: PlaceKey, stone: Cell) -> SavedWork {
    let mut w = full(place, stone);
    w.stage = 2;
    w.step = 0;
    w.finished_day = Some(9);
    w.size = 1;
    w.raisings = vec![(9, 1)];
    w
}

/// A field of these rows.
pub(crate) fn field(works: Vec<SavedWork>) -> SavedWorks {
    SavedWorks { works }
}
