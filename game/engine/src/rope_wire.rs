//! Tier 3 S8g-2 — the grappling hook's rope on the wire (plan `s8g2-plan-final.md` §1, §8.1, §8.2,
//! §8.4; Spec 04 "The rope on the wire").
//!
//! A `StateUpdate` carries two rope fields: `own_body`, the addressed joiner's own server body
//! (its epoch, velocity, flags and rope), and `player_ropes`, every peer's rope as a cell and a
//! face (the first packet of a tick only). [`intake`] is the ONE place a client reads them, on
//! both network paths: a joiner's (`RemoteClient::poll`, before the update becomes its latest)
//! and a host's loopback (`game_loop`). It takes both fields out of the packet and judges them;
//! nothing else in the update is touched, so a bad rope never costs a block change, a view or an
//! entity delta.
//!
//! - `own_body`: [`OwnBodyIntake::Absent`] keeps the position-only reconcile; an invalid one
//!   ([`OwnBodyIntake::Invalid`]: a face past 5, a length that is not a number or outside
//!   [`MIN_LEN`]..=[`MAX_LEN`], a velocity that is not a number, a cell outside the wire domain)
//!   skips the reconcile for that update, never falls back to the position-only path.
//! - `player_ropes`: absent means unchanged; one bad entry (a face past 5, a cell outside the
//!   domain, an index twice, an index not in this update's roster, an anchor past
//!   [`PEER_GATE`] from that player's broadcast feet) rejects the WHOLE list for that update
//!   ([`PeerIntake::Invalid`]: draw none until the next valid list).
//!
//! The list's length is bounded before allocation (`action_wire::BoundedList`,
//! [`crate::protocol::MAX_ROPE_ENTRIES`]); a prefix past it fails the packet's decode.

use std::collections::HashMap;

use crate::grapple::{CUT_SLACK, HAND, MAX_LEN, MIN_LEN};
use crate::protocol::{OwnBody, PeerRope, RopeWire, StateUpdatePacket};

/// The farthest a peer rope's anchor may lie from that player's broadcast feet: the server's own
/// invariant at send time is `|anchor - hand| <= length + CUT_SLACK <= 28` (the stretch cut, run
/// again after the tick's last body write, `GameServer::hold_bodies_in_range`), so
/// `|anchor - feet| <= 26 + 2 + 1.2 = 29.2`; plus 1e-3 of float slack. The server's list builder
/// applies the same predicate, so a valid sender never sends an entry a receiver drops.
pub const PEER_GATE: f32 = MAX_LEN + CUT_SLACK + HAND.y + 1e-3;

/// What a `StateUpdate`'s `own_body` said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum OwnBodyIntake {
    /// None sent (a host's own seat, an older shape): the position-only reconcile.
    #[default]
    Absent,
    /// A body every value of which is in range.
    Valid(OwnBody),
    /// A body with a value out of range: this update is not reconciled at all.
    Invalid,
}

impl OwnBodyIntake {
    /// Does this update reconcile the own body? Every update but one with an invalid body (which
    /// is skipped, not taken as position only).
    pub fn reconciles(&self) -> bool {
        !matches!(self, Self::Invalid)
    }

    /// The valid body, if any (the reconcile's echo).
    pub fn body(&self) -> Option<&OwnBody> {
        match self {
            Self::Valid(body) => Some(body),
            _ => None,
        }
    }
}

/// What a `StateUpdate`'s `player_ropes` said.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PeerIntake {
    /// No list (a later packet of the tick): the last list stands.
    #[default]
    Unchanged,
    /// A list with a bad entry: draw none until the next valid list.
    Invalid,
    /// A valid list (empty: no rope out).
    List(Vec<PeerRope>),
}

impl PeerIntake {
    /// Keep the newest word of several updates read in one poll: a later list (valid or not)
    /// replaces an earlier one, and a later packet with no list leaves it.
    pub fn merge(&mut self, later: PeerIntake) {
        if later != PeerIntake::Unchanged {
            *self = later;
        }
    }
}

/// The peer ropes a client draws: the last valid list, or none after an invalid one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PeerRopeView {
    entries: Vec<PeerRope>,
}

impl PeerRopeView {
    pub fn apply(&mut self, intake: PeerIntake) {
        match intake {
            PeerIntake::Unchanged => {}
            PeerIntake::Invalid => self.entries.clear(),
            PeerIntake::List(list) => self.entries = list,
        }
    }

    /// The ropes the last valid list named.
    // Read by the tests; the draw reads `lines`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn entries(&self) -> &[PeerRope] {
        &self.entries
    }

    /// Tier 3 S8g-2 (plan §8.5, owner call 3) — the peer ropes to draw, each straight from its
    /// player's hand (`feet + HAND`) to its anchor: only an entry whose player this client draws
    /// as another player (`drawn`, the roster less this client's own seats, whose ropes it draws
    /// from its own bodies), and with a finite position. Only the cell and face travel; the
    /// anchor needs no terrain here. Drawing is all a peer rope does: nothing here moves a body.
    pub fn lines(&self, drawn: &[crate::protocol::PlayerState]) -> Vec<(glam::Vec3, glam::Vec3)> {
        self.entries
            .iter()
            .filter_map(|peer| {
                let p = drawn.iter().find(|p| p.player_index == peer.index)?;
                let feet = glam::Vec3::new(p.x, p.y, p.z);
                feet.is_finite().then(|| (feet + HAND, peer_anchor(peer)))
            })
            .collect()
    }
}

/// Each invalid kind is logged once per connection.
#[derive(Clone, Copy, Debug, Default)]
pub struct IntakeLog {
    own: bool,
    peers: bool,
    undecodable: bool,
}

/// Is a rope cell inside the wire domain? Every coordinate within `MAX_COORD + 1` of the origin
/// (a body is held within `MAX_COORD`, and the cell a hand there reaches is one past it at most),
/// and `y` in the world's chunk range.
pub fn cell_in_domain(cell: [i32; 3]) -> bool {
    crate::grapple::cell_in_domain(glam::IVec3::from_array(cell))
}

/// A rope as the wire carries it.
pub fn to_wire(rope: &crate::grapple::Rope) -> RopeWire {
    RopeWire { cell: rope.cell.to_array(), face: rope.face, length: rope.length, taut: rope.taut }
}

/// The `own_body` a server sends joiner `sp` (stamped per recipient in every packet).
pub fn own_body_of(sp: &crate::server::ServerPlayer) -> OwnBody {
    let p = &sp.player;
    OwnBody {
        epoch: sp.body_epoch,
        epoch_from: sp.epoch_from,
        velocity: p.velocity.to_array(),
        on_ground: p.on_ground,
        flying: p.flying,
        in_water: p.in_water,
        rope: p.rope.as_ref().map(to_wire),
    }
}

/// A wire rope as the step holds it (judged by [`rope_valid`] first).
#[cfg_attr(not(test), allow(dead_code))] // read by the reconcile (S8g-2 step 3)
pub fn from_wire(rope: &RopeWire) -> crate::grapple::Rope {
    crate::grapple::Rope { cell: glam::IVec3::from_array(rope.cell), face: rope.face, length: rope.length, taut: rope.taut }
}

/// A wire rope every value of which is one a server sends.
pub fn rope_valid(rope: &RopeWire) -> bool {
    rope.face < 6 && rope.length.is_finite() && (MIN_LEN..=MAX_LEN).contains(&rope.length) && cell_in_domain(rope.cell)
}

/// An own body every value of which is one a server sends.
pub fn own_body_valid(body: &OwnBody) -> bool {
    body.velocity.iter().all(|v| v.is_finite()) && body.rope.as_ref().is_none_or(rope_valid)
}

/// The anchor of a peer rope, from its cell and face (`grapple::Rope::anchor`).
fn peer_anchor(peer: &PeerRope) -> glam::Vec3 {
    crate::grapple::Rope { cell: glam::IVec3::from_array(peer.cell), face: peer.face, length: MIN_LEN, taut: false }.anchor()
}

/// Is every entry of a peer list valid against the update's roster?
fn peers_valid(peers: &[PeerRope], roster: &[crate::protocol::PlayerState]) -> bool {
    let feet: HashMap<u32, glam::Vec3> = roster.iter().map(|p| (p.player_index, glam::Vec3::new(p.x, p.y, p.z))).collect();
    let mut seen = std::collections::HashSet::with_capacity(peers.len());
    peers.iter().all(|peer| {
        peer.face < 6
            && cell_in_domain(peer.cell)
            && seen.insert(peer.index)
            && feet.get(&peer.index).is_some_and(|f| f.is_finite() && peer_within_gate(peer, *f))
    })
}

/// Is a peer rope's anchor within [`PEER_GATE`] of its player's feet? The server's list builder
/// asks the same.
pub fn peer_within_gate(peer: &PeerRope, feet: glam::Vec3) -> bool {
    (peer_anchor(peer) - feet).length() <= PEER_GATE
}

/// Decode a `StateUpdate` payload on either receive path. A payload that fails to decode (a peer
/// list past its bound, a body cut short, anything else) says nothing valid about peer ropes, so
/// it clears them as an invalid list does (`Err(PeerIntake::Invalid)`, logged once): an old rope
/// never stays drawn behind an undecodable update (S8g-2 fix round, M3/M4).
pub fn decode_state(payload: &[u8], log: &mut IntakeLog) -> Result<StateUpdatePacket, PeerIntake> {
    crate::protocol::safe_deserialize::<StateUpdatePacket>(payload).map_err(|_| {
        if !log.undecodable {
            log.undecodable = true;
            log::warn!("a state update failed to decode; no peer rope is drawn until the next valid list");
        }
        PeerIntake::Invalid
    })
}

/// Take the rope fields out of `state` and judge them (the module docs).
pub fn intake(state: &mut StateUpdatePacket, log: &mut IntakeLog) -> (OwnBodyIntake, PeerIntake) {
    let own = match state.own_body.take() {
        None => OwnBodyIntake::Absent,
        Some(body) if own_body_valid(&body) => OwnBodyIntake::Valid(body),
        Some(_) => {
            if !log.own {
                log.own = true;
                log::warn!("a state update's own body was out of range; that update is not reconciled");
            }
            OwnBodyIntake::Invalid
        }
    };
    let peers = match state.player_ropes.take() {
        None => PeerIntake::Unchanged,
        Some(list) => {
            let list = list.into_vec();
            if peers_valid(&list, &state.players) {
                PeerIntake::List(list)
            } else {
                if !log.peers {
                    log.peers = true;
                    log::warn!("a state update's peer rope list had an invalid entry; no peer rope is drawn until the next valid list");
                }
                PeerIntake::Invalid
            }
        }
    };
    (own, peers)
}

#[cfg(test)]
#[path = "rope_wire_tests.rs"]
pub(crate) mod tests;
