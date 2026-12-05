//! Tier 3 S8g-2 step 1 — the rope's wire bounds and its one intake (plan §8.1, §8.2, §8.7).
//! The joiner path (`RemoteClient::poll`) is driven in `remote_client.rs`'s tests; the host
//! loopback calls the same [`intake`] (its game-loop half is a GPU test, step 6).

use super::*;
use crate::protocol::{self, PlayerState, MAX_ROPE_ENTRIES};

fn player(index: u32, at: [f32; 3]) -> PlayerState {
    PlayerState {
        player_index: index,
        x: at[0],
        y: at[1],
        z: at[2],
        yaw: 0.0,
        pitch: 0.0,
        health: 20.0,
        held_kind: 0,
        held_id: 0,
        anim_state: 0,
        flags: 0,
        held_tool: protocol::HeldWire::NO_TOOL,
        off_kind: 0,
        off_id: 0,
        off_tool: protocol::HeldWire::NO_TOOL,
        skin_key: 0,
    }
}

pub(crate) fn body(rope: Option<RopeWire>) -> OwnBody {
    OwnBody { epoch: 1, epoch_from: 5, velocity: [0.1, -0.2, 0.0], on_ground: false, flying: false, in_water: false, rope }
}

pub(crate) fn rope(cell: [i32; 3], face: u8, length: f32) -> RopeWire {
    RopeWire { cell, face, length, taut: true }
}

/// An update for players 0 and 3, standing at (0, 64, 0) and (10, 64, 0).
pub(crate) fn update() -> StateUpdatePacket {
    let mut s = StateUpdatePacket::default();
    s.players = vec![player(0, [0.0, 64.0, 0.0]), player(3, [10.0, 64.0, 0.0])];
    s
}

fn peers(list: Vec<PeerRope>) -> Option<crate::action_wire::BoundedList<PeerRope, MAX_ROPE_ENTRIES>> {
    Some(crate::action_wire::BoundedList::new(list).unwrap())
}

fn peer(index: u32, cell: [i32; 3], face: u8) -> PeerRope {
    PeerRope { index, cell, face }
}

fn take(s: &mut StateUpdatePacket) -> (OwnBodyIntake, PeerIntake) {
    intake(s, &mut IntakeLog::default())
}

#[test]
fn a_valid_body_and_list_are_taken_out_of_the_update() {
    let mut s = update();
    s.own_body = Some(body(Some(rope([0, 80, 0], 3, 14.0))));
    s.player_ropes = peers(vec![peer(3, [10, 80, 0], 3)]);
    let (own, peers) = take(&mut s);
    assert_eq!(own, OwnBodyIntake::Valid(body(Some(rope([0, 80, 0], 3, 14.0)))));
    assert_eq!(peers, PeerIntake::List(vec![peer(3, [10, 80, 0], 3)]));
    assert!(s.own_body.is_none() && s.player_ropes.is_none(), "both fields are taken out");
    let (own, peers) = take(&mut update());
    assert_eq!((own, peers), (OwnBodyIntake::Absent, PeerIntake::Unchanged));
}

/// F7/F11 boundaries: length 1.0 and 26.0 in, 0.99 and 26.01 out; face 5 in, 6 out; a length
/// or velocity that is not a number out.
#[test]
fn face_6_and_non_finite_length_refused() {
    let judge = |b: OwnBody| {
        let mut s = update();
        s.own_body = Some(b);
        take(&mut s).0
    };
    for length in [1.0, 26.0] {
        assert!(matches!(judge(body(Some(rope([0, 80, 0], 5, length)))), OwnBodyIntake::Valid(_)), "{length} in");
    }
    for length in [0.99, 26.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(judge(body(Some(rope([0, 80, 0], 0, length)))), OwnBodyIntake::Invalid, "{length} out");
    }
    assert_eq!(judge(body(Some(rope([0, 80, 0], 6, 10.0)))), OwnBodyIntake::Invalid, "face 6 out");
    let mut fast = body(None);
    fast.velocity[1] = f32::NAN;
    assert_eq!(judge(fast), OwnBodyIntake::Invalid, "a velocity that is not a number");
    // A peer entry with face 6 rejects its list.
    let mut s = update();
    s.player_ropes = peers(vec![peer(3, [10, 80, 0], 6)]);
    assert_eq!(take(&mut s).1, PeerIntake::Invalid);
}

/// The wire cell domain: MAX_COORD + 1 in, + 2 out, on each horizontal axis; y in the world's
/// chunk range.
#[test]
fn the_wire_cell_domain_is_max_coord_plus_one_and_the_chunk_range() {
    let limit = crate::commands::builtins::tp::MAX_COORD as i32;
    for c in [limit + 1, -(limit + 1)] {
        assert!(cell_in_domain([c, 64, 0]) && cell_in_domain([0, 64, c]), "{c} in");
    }
    for c in [limit + 2, -(limit + 2), i32::MIN, i32::MAX] {
        assert!(!cell_in_domain([c, 64, 0]) && !cell_in_domain([0, 64, c]), "{c} out");
    }
    let top = (crate::world::MAX_CHUNK_Y + 1) * 16;
    assert!(cell_in_domain([0, 0, 0]) && cell_in_domain([0, top - 1, 0]));
    assert!(!cell_in_domain([0, -1, 0]) && !cell_in_domain([0, top, 0]));
    let judge = |cell| {
        let mut s = update();
        s.own_body = Some(body(Some(rope(cell, 3, 10.0))));
        take(&mut s).0
    };
    assert_eq!(judge([limit + 2, 80, 0]), OwnBodyIntake::Invalid);
    assert!(matches!(judge([limit + 1, 80, 0]), OwnBodyIntake::Valid(_)));
}

#[test]
fn duplicate_and_unknown_peer_index_reject_the_list() {
    let judge = |list| {
        let mut s = update();
        s.player_ropes = peers(list);
        take(&mut s).1
    };
    let good = peer(3, [10, 80, 0], 3);
    assert_eq!(judge(vec![good, peer(0, [0, 80, 0], 3)]), PeerIntake::List(vec![good, peer(0, [0, 80, 0], 3)]));
    assert_eq!(judge(vec![good, good]), PeerIntake::Invalid, "an index twice");
    assert_eq!(judge(vec![good, peer(7, [0, 80, 0], 3)]), PeerIntake::Invalid, "an index not in the roster");
    let limit = crate::commands::builtins::tp::MAX_COORD as i32;
    assert_eq!(judge(vec![good, peer(0, [limit + 2, 80, 0], 3)]), PeerIntake::Invalid, "a cell outside the domain");
    assert_eq!(judge(Vec::new()), PeerIntake::List(Vec::new()), "an empty list is valid: no rope out");
}

/// Plan §8.4: the gate is 29.2 (+ 1e-3): an anchor 29.2 from the feet passes, 29.21 does not.
#[test]
fn peer_gate_29_2_in_29_21_out() {
    // Player 3 stands at (10, 64, 0); the anchor of the bottom face of (x, 93, 0) is
    // (x + 0.5, 93, 0.5): 29 up and 0.5 across, so x sets the distance.
    let feet = glam::Vec3::new(10.0, 64.0, 0.0);
    let gate_case = |want: f32| {
        // Place the body so the anchor of (10, 93, 0)'s bottom face is exactly `want` away.
        let anchor = glam::Vec3::new(10.5, 93.0, 0.5);
        let dir = (feet - anchor).normalize();
        anchor + dir * want
    };
    for (want, inside) in [(29.2, true), (29.21, false)] {
        let at = gate_case(want);
        let mut s = update();
        s.players[1] = player(3, at.to_array());
        s.player_ropes = peers(vec![peer(3, [10, 93, 0], 3)]);
        let got = take(&mut s).1;
        assert_eq!(matches!(got, PeerIntake::List(_)), inside, "{want}: {got:?}");
        assert_eq!(peer_within_gate(&peer(3, [10, 93, 0], 3), at), inside, "{want}: the builder's predicate");
    }
}

/// One bad entry: none drawn until the next valid list; a packet with no list keeps the last.
#[test]
fn an_invalid_list_clears_the_view_and_absence_keeps_it() {
    let mut view = PeerRopeView::default();
    let good = peer(3, [10, 80, 0], 3);
    view.apply(PeerIntake::List(vec![good]));
    view.apply(PeerIntake::Unchanged);
    assert_eq!(view.entries(), &[good]);
    view.apply(PeerIntake::Invalid);
    assert!(view.entries().is_empty());
    let mut merged = PeerIntake::List(vec![good]);
    merged.merge(PeerIntake::Unchanged);
    assert_eq!(merged, PeerIntake::List(vec![good]));
    merged.merge(PeerIntake::Invalid);
    assert_eq!(merged, PeerIntake::Invalid);
}

/// Plan §8.2: an invalid own body skips the update's reconcile; it is never the position-only
/// path, which an absent body keeps.
#[test]
fn invalid_own_body_skips_reconcile_not_position_only() {
    assert!(OwnBodyIntake::Absent.reconciles());
    assert!(OwnBodyIntake::Valid(body(None)).reconciles());
    assert!(!OwnBodyIntake::Invalid.reconciles());
}

/// Plan §8.1: a peer list's length prefix past 256 fails the decode before anything is
/// allocated for it (`BoundedList`), so the whole update is refused, however large the prefix.
#[test]
fn oversized_rope_list_prefix_refused_before_allocation() {
    let mut s = update();
    s.player_ropes = peers((0..MAX_ROPE_ENTRIES as u32).map(|i| peer(i, [0, 80, 0], 3)).collect());
    let at_bound = bincode::serialize(&s).unwrap();
    let back: StateUpdatePacket = protocol::safe_deserialize(&at_bound).expect("256 entries decode");
    assert_eq!(back.player_ropes.map(|l| l.as_slice().len()), Some(MAX_ROPE_ENTRIES));
    // The list is the last field: its prefix sits 8 + 256 * 17 bytes from the end.
    let prefix_at = at_bound.len() - 8 - MAX_ROPE_ENTRIES * 17;
    assert_eq!(&at_bound[prefix_at..prefix_at + 8], &(MAX_ROPE_ENTRIES as u64).to_le_bytes());
    for prefix in [MAX_ROPE_ENTRIES as u64 + 1, 1 << 40, u64::MAX] {
        let mut bytes = at_bound.clone();
        bytes[prefix_at..prefix_at + 8].copy_from_slice(&prefix.to_le_bytes());
        assert!(protocol::safe_deserialize::<StateUpdatePacket>(&bytes).is_err(), "prefix {prefix}");
    }
}

/// A body cut short anywhere fails the decode (bincode is positional; the whole update goes).
#[test]
fn truncated_own_body_refused() {
    let mut s = update();
    s.own_body = Some(body(Some(rope([0, 80, 0], 3, 14.0))));
    let bytes = bincode::serialize(&s).unwrap();
    assert!(protocol::safe_deserialize::<StateUpdatePacket>(&bytes).is_ok());
    // own_body, then player_ropes' None (one byte), close the packet: cut into the body.
    for cut in 2..=30 {
        assert!(protocol::safe_deserialize::<StateUpdatePacket>(&bytes[..bytes.len() - cut]).is_err(), "cut {cut}");
    }
}

/// Fix round (M3/M4) — the decode both receive paths share: an update that fails to decode
/// (truncated, or a list past its bound) clears the drawn peer ropes, as an invalid list does; the
/// next update with no list leaves them cleared. The host loopback composes exactly this:
/// `decode_state`, then `PeerRopeView::apply`.
#[test]
fn an_undecodable_update_clears_the_drawn_peer_ropes() {
    let mut log = IntakeLog::default();
    let mut view = PeerRopeView::default();
    let mut shown = update();
    shown.player_ropes =
        Some(crate::action_wire::BoundedList::new(vec![protocol::PeerRope { index: 3, cell: [10, 80, 0], face: 3 }]).unwrap());
    let bytes = bincode::serialize(&shown).unwrap();
    let mut state = decode_state(&bytes, &mut log).expect("decodes");
    view.apply(intake(&mut state, &mut log).1);
    assert_eq!(view.entries().len(), 1, "shown");
    let cut = decode_state(&bytes[..bytes.len() - 3], &mut log);
    assert_eq!(cut.as_ref().err(), Some(&PeerIntake::Invalid));
    view.apply(cut.unwrap_err());
    assert!(view.entries().is_empty(), "a truncated update clears them");
    let mut none = decode_state(&bincode::serialize(&update()).unwrap(), &mut log).unwrap();
    view.apply(intake(&mut none, &mut log).1);
    assert!(view.entries().is_empty(), "and a later update with no list does not bring them back");
}
