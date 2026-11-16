//! The joined client's place map (T §11.3).

use super::state::PlaceKey;
use crate::places_client::{Delivery, RemotePlaces, HELD_CAP, MAP_CAP};

fn k(n: i32) -> PlaceKey {
    PlaceKey::new(n, 0)
}

fn views(seq: u32, full: bool, v: &[(i32, u32, &'static str)]) -> Delivery<&'static str> {
    Delivery { seq, full, views: v.iter().map(|&(n, inc, view)| (k(n), inc, view)).collect(), gone: vec![] }
}

fn gone(seq: u32, g: &[(i32, u32)]) -> Delivery<&'static str> {
    Delivery { seq, full: false, views: vec![], gone: g.iter().map(|&(n, inc)| (k(n), inc)).collect() }
}

/// A map past its first snapshot, so rules apply.
fn taken() -> RemotePlaces<&'static str> {
    let mut m = RemotePlaces::default();
    m.receive(views(1, true, &[]));
    m
}

#[test]
fn a_place_view_is_taken_by_incarnation_then_sequence() {
    let mut m = taken();
    m.receive(views(5, false, &[(1, 3, "a")]));
    assert_eq!(m.view(k(1)), Some((3, &"a")));
    // The same incarnation: only a higher seq replaces it.
    m.receive(views(4, false, &[(1, 3, "older")]));
    m.receive(views(5, false, &[(1, 3, "same seq")]));
    assert_eq!(m.view(k(1)), Some((3, &"a")));
    m.receive(views(6, false, &[(1, 3, "b")]));
    assert_eq!(m.view(k(1)), Some((3, &"b")));
    // A lower incarnation is ignored whatever its seq; a higher one replaces it whatever its seq.
    m.receive(views(99, false, &[(1, 2, "old place")]));
    assert_eq!(m.view(k(1)), Some((3, &"b")));
    m.receive(views(7, false, &[(1, 4, "new place")]));
    assert_eq!(m.view(k(1)), Some((4, &"new place")));
    // A gone is taken by the same rule and turns the entry into a tombstone.
    m.receive(gone(8, &[(1, 3)]));
    assert_eq!(m.view(k(1)), Some((4, &"new place")), "a gone for an older incarnation is ignored");
    m.receive(gone(9, &[(1, 4)]));
    assert_eq!(m.view(k(1)), None, "the place stops answering");
    assert_eq!(m.tombstone(k(1)), Some((4, 9)));
    // A delayed view never undoes a newer gone ...
    m.receive(views(8, false, &[(1, 4, "late")]));
    assert_eq!(m.view(k(1)), None);
    // ... a place that came back is shown again, and a Place founded again at the key replaces it.
    m.receive(views(10, false, &[(1, 4, "back")]));
    assert_eq!(m.view(k(1)), Some((4, &"back")));
    m.receive(gone(11, &[(1, 4)]));
    m.receive(views(12, false, &[(1, 5, "refounded")]));
    assert_eq!(m.view(k(1)), Some((5, &"refounded")));
    // A gone for a key never seen is kept: it stops an older view arriving after it.
    m.receive(gone(13, &[(2, 7)]));
    m.receive(views(12, false, &[(2, 7, "late")]));
    assert_eq!(m.view(k(2)), None);
    assert_eq!(m.live().count(), 1);
}

#[test]
fn changes_before_the_first_full_snapshot_wait_for_it() {
    let mut m: RemotePlaces<&'static str> = RemotePlaces::default();
    assert!(m.is_waiting());
    m.receive(views(3, false, &[(1, 1, "c")]));
    m.receive(views(2, false, &[(1, 1, "b")]));
    m.receive(gone(4, &[(2, 1)]));
    assert!(m.is_waiting() && m.is_empty() && m.held_len() == 3, "nothing is applied while waiting");
    // The snapshot's first packet: applied first, then the held ones in seq order.
    m.receive(views(1, true, &[(1, 1, "snap"), (2, 1, "snap2")]));
    assert!(!m.is_waiting() && m.held_len() == 0);
    assert_eq!(m.floor(), 1);
    assert_eq!(m.view(k(1)), Some((1, &"c")), "seq 2 then 3 landed after the snapshot");
    assert_eq!(m.view(k(2)), None, "the held gone (seq 4) landed after it too");
    // A held packet below the snapshot's seq is ignored.
    let mut m: RemotePlaces<&'static str> = RemotePlaces::default();
    m.receive(views(2, false, &[(1, 1, "before the snapshot")]));
    m.receive(views(5, true, &[(3, 1, "snap")]));
    assert_eq!(m.view(k(1)), None);
    assert_eq!(m.view(k(3)), Some((1, &"snap")));
    // At most 256 are held; past that the oldest is dropped.
    let mut m: RemotePlaces<&'static str> = RemotePlaces::default();
    for i in 0..(HELD_CAP as u32 + 10) {
        m.receive(views(i + 2, false, &[(i as i32, 1, "h")]));
    }
    assert_eq!(m.held_len(), HELD_CAP);
    m.receive(views(1, true, &[]));
    assert_eq!(m.view(k(0)), None, "the oldest ten were dropped");
    assert_eq!(m.view(k(9)), None);
    assert_eq!(m.view(k(10)), Some((1, &"h")));
    assert_eq!(m.len(), HELD_CAP);
}

#[test]
fn a_duplicate_or_older_full_snapshot_drops_nothing() {
    let mut m = RemotePlaces::default();
    m.receive(views(10, true, &[(1, 1, "a"), (2, 1, "b")]));
    m.receive(views(12, false, &[(1, 1, "a2")]));
    // The same snapshot again, and an older one: ignored whole, nothing dropped.
    m.receive(views(10, true, &[(3, 1, "dup")]));
    m.receive(views(7, true, &[(4, 1, "older")]));
    assert_eq!(m.floor(), 10);
    assert_eq!(m.len(), 2);
    assert_eq!(m.view(k(1)), Some((1, &"a2")));
    assert_eq!(m.view(k(2)), Some((1, &"b")));
    assert_eq!(m.view(k(3)), None);
    // A newer one is taken, dropping only the entries older than it.
    m.receive(views(15, true, &[(5, 1, "e")]));
    assert_eq!(m.floor(), 15);
    assert_eq!(m.view(k(1)), None, "seq 12 is older than 15");
    assert_eq!(m.view(k(2)), None);
    assert_eq!(m.view(k(5)), Some((1, &"e")));
    m.receive(views(20, false, &[(6, 1, "f")]));
    m.receive(views(18, true, &[(7, 1, "g")]));
    assert_eq!(m.view(k(6)), Some((1, &"f")), "the delivery at seq 20 is newer than the snapshot at 18");
    assert_eq!(m.view(k(7)), Some((1, &"g")));
    // A packet below the floor is ignored whole.
    m.receive(views(17, false, &[(8, 1, "stale")]));
    assert_eq!(m.view(k(8)), None);
}

#[test]
fn tombstones_past_the_cap_raise_the_floor() {
    let cap = MAP_CAP as i32;
    let mut m = taken();
    // One live view and then tombstones, one a packet.
    m.receive(views(2, false, &[(-1, 1, "live")]));
    for i in 0..cap {
        m.receive(gone(3 + i as u32, &[(i, 1)]));
    }
    assert_eq!(m.len(), MAP_CAP, "live views and tombstones together: 1 + 2,047");
    assert_eq!(m.tombstone(k(0)), None, "the lowest seq went first");
    assert_eq!(m.tombstone(k(1)), Some((1, 4)));
    assert_eq!(m.floor(), 3, "the floor rose to the highest seq dropped");
    // An old packet for the dropped key is still ignored, by the floor rule.
    m.receive(views(2, false, &[(0, 1, "old")]));
    assert_eq!(m.view(k(0)), None);
    // The live view is never dropped.
    assert_eq!(m.view(k(-1)), Some((1, &"live")));
    // Another goes in and another is dropped, and the floor keeps rising.
    m.receive(gone(3 + cap as u32, &[(cap, 1)]));
    assert_eq!(m.len(), MAP_CAP);
    assert_eq!(m.floor(), 4);
    // With no tombstone left to drop the live views stay (interest bounds them).
    let mut small = RemotePlaces::with_cap(2);
    small.receive(views(1, true, &[]));
    small.receive(views(2, false, &[(1, 1, "a"), (2, 1, "b"), (3, 1, "c")]));
    assert_eq!(small.len(), 3);
    assert_eq!(small.floor(), 1);
    small.clear();
    assert!(small.is_waiting() && small.is_empty() && small.floor() == 0);
}

#[test]
fn held_packets_are_applied_in_sequence_order_not_arrival_order() {
    // Cap 2. In sequence order (2 view B, 3 gone A, 4 gone C, 5 gone D) the cap drops
    // A's tombstone, then C's, and B stays live. In arrival order the cap would
    // raise the floor to 4 before B (seq 2) and A's gone (seq 3) were applied,
    // so both would be skipped and A would stay live: only the sort tells them apart.
    let mut m = RemotePlaces::with_cap(2);
    m.receive(gone(4, &[(3, 1)]));
    m.receive(gone(5, &[(4, 1)]));
    m.receive(views(2, false, &[(2, 1, "B")]));
    m.receive(gone(3, &[(1, 1)]));
    assert!(m.is_waiting() && m.held_len() == 4);
    m.receive(views(1, true, &[(1, 1, "A")]));
    assert_eq!(m.view(k(2)), Some((1, &"B")), "B is live");
    assert_eq!(m.view(k(1)), None, "A is gone");
    assert_eq!(m.tombstone(k(1)), None, "A's tombstone was the lowest seq and went first");
}
