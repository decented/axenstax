//! Packet 83, `GateState` (Tier 3 S12a, decision D5): the authority telling each joiner the lines in its
//! pushed columns. Per arch a cell, a lamp byte and a `has_line` bit, nothing else: never the persona a line
//! names, a runtime key or a pet name (the pet name is drawn only on the host's own machine, from its book).
//!
//! * The lamp is per viewer ([`crate::gates::lamp_for`]): `LitForYou` goes only to the joiner whose
//!   verified persona the working arch names, while that persona is on the host's current Kin/Kith list
//!   (`HostedServer::set_line_contacts`); every other viewer of the working arch sees `Lit`, and every other
//!   line is `Dark`. An arch the joiner is not told of has no line.
//! * [`GateSent`] is the authority's per-joiner state (the `PlaceSent` pattern): the delivery number `seq`,
//!   whether the connection's one full snapshot went, and what each arch was last told as. It is reset with
//!   the slot's chunk push, so a reused slot starts again from a full snapshot for the persona it now holds.
//!   Never saved.
//! * [`RemoteGates`] is the joined client's map: what it was last told per arch, ordered by `seq` per arch.
//!
//! The planning is pure over the world's lines, the joiner's pushed columns, its verified persona and the
//! host's list, so it runs unchanged on a lending host, `--solo-hosted` and a dedicated server (whose list is
//! empty: nobody there sees `LitForYou`). A `--no-lend` host's world holds no line to tell (the Gate is off).

// The web taster has no joiners (no multiplayer), so the authority's half is never built there.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::gates::{self, Cell, Lamp, LineContacts, Persona};
use crate::world::World;

/// At most this many views, and this many `gone` entries, in one packet.
pub const MAX_PER_PACKET: usize = 64;
/// Changes after the snapshot go out at most this often (ticks): once a second.
pub const BEAT_TICKS: u64 = 20;

/// One arch as a joiner is told of it. Nothing here names anyone or holds a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchView {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// [`Lamp::to_wire`]: Dark 0, Lit 1, LitForYou 2.
    pub lamp: u8,
    /// The arch has a line ("A line to another world."). Every view the authority sends today has one: a
    /// line that is cleared, or whose arch goes, is sent as `gone`.
    pub has_line: bool,
}

impl ArchView {
    pub const fn cell(&self) -> Cell {
        (self.x, self.y, self.z)
    }
}

/// A told arch that is gone from this joiner's view: its line cleared or retired, or out of interest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchGone {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// The payload of packet 84, `PacketType::GateEntered`, authority to ONE joiner (D11): the joiner's cart
/// entered the buffer of the working arch whose keystone is here, after a full run-up, and the line there
/// names it (its lamp is `LitForYou`, D3, D5). The keystone's cell alone: the joiner already knows the arch
/// from its `GateState`. What its client does with it (the way home) is the client's (J3b, D8).
///
/// Native only (J4): the web taster joins nobody, so nothing there sends or reads it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateEnteredPacket {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[cfg(not(target_arch = "wasm32"))]
impl GateEnteredPacket {
    pub const fn keystone(&self) -> Cell {
        (self.x, self.y, self.z)
    }
}

/// The payload of `PacketType::GateState`, authority to joiner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateStatePacket {
    pub seq: u32,
    pub full: bool,
    pub arches: Vec<ArchView>,
    pub gone: Vec<ArchGone>,
}

/// Every line of `world` in the columns `held`, as `viewer` (its verified persona; `None` a guest) is told
/// of it, by cell. On a server that honours no line (`honours` false: a dedicated server, a `--no-lend`
/// host; R-F1-2) every saved line is told dark, with no line.
pub fn views_for(
    world: &World,
    held: &BTreeSet<(i32, i32)>,
    viewer: Option<&Persona>,
    contacts: &LineContacts,
    honours: bool,
) -> BTreeMap<Cell, ArchView> {
    let working: BTreeSet<Cell> = gates::working_arches(world).into_iter().map(|(c, _)| c).collect();
    world
        .gates
        .lines()
        .filter(|((x, _, z), _)| held.contains(&(x.div_euclid(16), z.div_euclid(16))))
        .map(|(cell, line)| {
            let (lamp, has_line) =
                if honours { (gates::lamp_for(working.contains(&cell), &line, viewer, contacts), true) } else { (Lamp::Dark, false) };
            (cell, ArchView { x: cell.0, y: cell.1, z: cell.2, lamp: lamp.to_wire(), has_line })
        })
        .collect()
}

/// What the authority keeps per joiner connection.
#[derive(Debug, Default)]
pub struct GateSent {
    /// The last delivery number used (the first packet of a connection is 1).
    seq: u32,
    snapshot_sent: bool,
    told: BTreeMap<Cell, ArchView>,
}

impl GateSent {
    /// S11b G3a (S12a-04) — whether [`Self::plan`] at `tick` would look at the lines at all (the
    /// connection's snapshot is not sent yet, or it is the beat), so the caller reads the host's current
    /// list only then.
    pub fn due(&self, tick: u64) -> bool {
        !self.snapshot_sent || tick.is_multiple_of(BEAT_TICKS)
    }

    /// This tick's packets for the joiner, in `seq` order (none when nothing is due or changed).
    ///
    /// `held`: every column the joiner has been pushed; interest is the lines in them. The first packet of
    /// a connection is the one full snapshot, sent as soon as the joiner holds a column (even with no line
    /// in interest); after it, changes go out on the beat ([`BEAT_TICKS`]), and a told arch that leaves
    /// interest or loses its line gets one `gone`. `honours`: whether this server honours a line at all
    /// ([`views_for`]).
    pub fn plan(
        &mut self,
        tick: u64,
        world: &World,
        held: impl IntoIterator<Item = (i32, i32)>,
        viewer: Option<&Persona>,
        contacts: &LineContacts,
        honours: bool,
    ) -> Vec<GateStatePacket> {
        let mut held = held.into_iter().peekable();
        if !self.snapshot_sent {
            if held.peek().is_none() {
                self.told.clear();
                return Vec::new();
            }
        } else if !tick.is_multiple_of(BEAT_TICKS) {
            return Vec::new();
        }
        let held: BTreeSet<(i32, i32)> = held.collect();
        let now = views_for(world, &held, viewer, contacts, honours);
        let views: Vec<ArchView> = now.iter().filter(|(c, v)| self.told.get(c) != Some(v)).map(|(_, v)| *v).collect();
        let gone: Vec<ArchGone> = self
            .told
            .keys()
            .filter(|c| !now.contains_key(c))
            .map(|&(x, y, z)| ArchGone { x, y, z })
            .collect();
        let full = !self.snapshot_sent;
        if !full && views.is_empty() && gone.is_empty() {
            return Vec::new();
        }
        self.told = now;
        self.snapshot_sent = true;
        let count = views.len().div_ceil(MAX_PER_PACKET).max(gone.len().div_ceil(MAX_PER_PACKET)).max(usize::from(full));
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            self.seq = self.seq.saturating_add(1);
            out.push(GateStatePacket {
                seq: self.seq,
                full: full && i == 0,
                arches: views.iter().skip(i * MAX_PER_PACKET).take(MAX_PER_PACKET).copied().collect(),
                gone: gone.iter().skip(i * MAX_PER_PACKET).take(MAX_PER_PACKET).copied().collect(),
            });
        }
        out
    }
}

/// The joined client's map of the arches it was told of. Ordered per arch by the packet's `seq`: a view
/// or `gone` older than the last one applied to its arch is ignored, so packets may arrive in any order.
/// A full snapshot drops every arch last told before it.
#[derive(Debug, Default)]
pub struct RemoteGates {
    /// Per arch: the `seq` it was last told under, and its view (`None`: gone).
    arches: BTreeMap<Cell, (u32, Option<ArchView>)>,
}

impl RemoteGates {
    /// Apply one received packet (at most [`MAX_PER_PACKET`] of each list are read).
    pub fn receive(&mut self, packet: GateStatePacket) {
        let seq = packet.seq;
        if packet.full {
            self.arches.retain(|_, (s, _)| *s > seq);
        }
        for v in packet.arches.into_iter().take(MAX_PER_PACKET) {
            self.put(v.cell(), seq, Some(v));
        }
        for g in packet.gone.into_iter().take(MAX_PER_PACKET) {
            self.put((g.x, g.y, g.z), seq, None);
        }
    }

    fn put(&mut self, cell: Cell, seq: u32, view: Option<ArchView>) {
        match self.arches.get(&cell) {
            Some((s, _)) if *s >= seq => {}
            _ => {
                self.arches.insert(cell, (seq, view));
            }
        }
    }

    /// Every arch this client was told of with its lamp not `Dark`, by keystone: what its Signal Lamp draws
    /// (R-J3b2-3).
    pub fn lit(&self) -> impl Iterator<Item = (Cell, Lamp)> + '_ {
        self.arches
            .iter()
            .filter_map(|(cell, (_, view))| view.as_ref().map(|v| (*cell, Lamp::from_wire(v.lamp))))
            .filter(|(_, lamp)| *lamp != Lamp::Dark)
    }

    /// The lamp and `has_line` this client was told for the arch at `cell`: `(Dark, false)` when it was told
    /// of no line there (the hover line reads it, `GameState::gate_hover_line`).
    pub fn at(&self, cell: Cell) -> (Lamp, bool) {
        match self.arches.get(&cell) {
            Some((_, Some(v))) => (Lamp::from_wire(v.lamp), v.has_line),
            _ => (Lamp::Dark, false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ArchView` has exactly these fields, and no name or key among them: 14 bincode bytes. `ArchGone` is
    /// the cell alone (12).
    #[test]
    fn an_arch_view_destructures_exhaustively_and_is_14_bytes() {
        let v = ArchView { x: 1, y: -2, z: 3, lamp: Lamp::LitForYou.to_wire(), has_line: true };
        let ArchView { x, y, z, lamp, has_line } = v;
        assert_eq!((x, y, z, lamp, has_line), (1, -2, 3, 2, true));
        let bytes = bincode::serialize(&v).expect("a view serialises");
        assert_eq!(bytes.len(), 14);
        assert_eq!(&bytes[12..], &[2, 1], "the lamp byte, then the line bit");
        assert_eq!(bincode::deserialize::<ArchView>(&bytes).expect("and back"), v);
        let ArchGone { x, y, z } = ArchGone { x: 1, y: 2, z: 3 };
        assert_eq!((x, y, z), (1, 2, 3));
        assert_eq!(bincode::serialize(&ArchGone { x, y, z }).unwrap().len(), 12);
        // Packet 84 is the keystone's cell alone (12).
        let GateEnteredPacket { x, y, z } = GateEnteredPacket { x: 4, y: 5, z: 6 };
        assert_eq!(bincode::serialize(&GateEnteredPacket { x, y, z }).unwrap().len(), 12);
        for (lamp, byte) in [(Lamp::Dark, 0), (Lamp::Lit, 1), (Lamp::LitForYou, 2)] {
            assert_eq!(lamp.to_wire(), byte);
            assert_eq!(Lamp::from_wire(byte), lamp);
        }
        assert_eq!(Lamp::from_wire(9), Lamp::Dark, "an unknown lamp opens nothing");
    }

    /// The client's map: a later `seq` wins per arch, an older packet arriving late changes nothing, `gone`
    /// clears, and a full snapshot drops what was told before it.
    #[test]
    fn the_client_map_orders_by_seq_per_arch() {
        let view = |x, lamp: Lamp| ArchView { x, y: 70, z: 0, lamp: lamp.to_wire(), has_line: true };
        let mut m = RemoteGates::default();
        m.receive(GateStatePacket { seq: 2, full: false, arches: vec![view(1, Lamp::Lit)], gone: vec![] });
        m.receive(GateStatePacket { seq: 1, full: true, arches: vec![view(1, Lamp::Dark), view(5, Lamp::Dark)], gone: vec![] });
        assert_eq!(m.at((1, 70, 0)), (Lamp::Lit, true), "the snapshot arrived late: the newer view stands");
        assert_eq!(m.at((5, 70, 0)), (Lamp::Dark, true));
        m.receive(GateStatePacket { seq: 3, full: false, arches: vec![], gone: vec![ArchGone { x: 5, y: 70, z: 0 }] });
        assert_eq!(m.at((5, 70, 0)), (Lamp::Dark, false), "gone: no line");
        m.receive(GateStatePacket { seq: 2, full: false, arches: vec![view(5, Lamp::Lit)], gone: vec![] });
        assert_eq!(m.at((5, 70, 0)), (Lamp::Dark, false), "an older view does not come back");
        assert_eq!(m.at((9, 9, 9)), (Lamp::Dark, false), "never told: no line");
    }
}
