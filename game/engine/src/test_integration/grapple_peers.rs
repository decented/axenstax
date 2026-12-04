//! Tier 3 S8g-2 step 4 — other players' ropes (plan `s8g2-plan-final.md` §8.3-8.6, §10, owner
//! call 3): the peer list a server builds once a tick, roster-wide, for the first packet of the
//! tick only; a host's own seats' ropes sampled by the host (`HostedServer::sync_local_ropes`,
//! lending and owning alike, seat 0 included); the joiners' ropes a `--no-lend` host draws from
//! its loopback; and a peer rope as a picture only (a cell and a face, drawn straight, moving
//! nothing).

use glam::{IVec3, Vec3};

use super::joiner_authority::{send_guest_join, settle_chunk_push};
use crate::block;
use crate::grapple::{Rope, HAND};
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::protocol::{self, PeerRope, StateUpdatePacket};
use crate::rope_wire::{PeerIntake, PeerRopeView};
use crate::sim_lend::OwnedSimParts;
use crate::transport::{ChannelClientTransport, ClientTransport};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Dedicated,
    Lending,
    Owning,
}

struct Rig {
    hs: HostedServer,
    host: Option<OwnedSimParts>,
}

/// Where the joiners stand (`joiners_act::floor_and_stand`).
const FLOOR: Vec3 = Vec3::new(40.5, 80.0, 40.5);

impl Rig {
    fn new(kind: Kind, tag: &str) -> Self {
        let name = format!("grapple-peers-{tag}-{}", std::process::id());
        let (hs, host) = match kind {
            Kind::Dedicated => (HostedServer::start(0, name, 42, 0, RemoteTransport::WebSocket { port: 0 }).expect("starts"), None),
            Kind::Owning => (HostedServer::start(1, name, 42, 0, RemoteTransport::WebSocket { port: 0 }).expect("starts"), None),
            Kind::Lending => {
                let (hs, host) = super::lent_world::start_lent(&name);
                (hs, Some(host))
            }
        };
        let mut rig = Rig { hs, host };
        rig.hs.server.column_streamer = None;
        rig.hs.server.column_refill_per_tick = 0;
        rig.hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        rig
    }

    fn tick(&mut self) {
        match self.host.as_mut() {
            Some(host) => host.lend_tick(&mut self.hs),
            None => self.hs.tick(),
        }
    }

    fn world_mut(&mut self) -> &mut crate::world::World {
        match self.host.as_mut() {
            Some(host) => &mut host.world,
            None => &mut self.hs.server.world,
        }
    }

    /// A guest joins and stands on the floor at [`FLOOR`], an anchor block 6 above it.
    fn join(&mut self, name: &str) -> (ChannelClientTransport, usize) {
        let client = self.hs.attach_test_remote();
        send_guest_join(&client, name);
        self.tick();
        let slot = match self.host.as_mut() {
            Some(host) => crate::hosted_server::tests::join_installed(&mut self.hs, &client, |hs| host.lend_tick(hs)),
            None => crate::hosted_server::tests::join_installed(&mut self.hs, &client, HostedServer::tick),
        }
        .player_index as usize;
        match self.host.as_mut() {
            Some(host) => settle_chunk_push(&mut self.hs, &client, |hs| host.lend_tick(hs)),
            None => settle_chunk_push(&mut self.hs, &client, HostedServer::tick),
        }
        let mut world = std::mem::replace(self.world_mut(), crate::world::World::new());
        super::joiners_act::floor_and_stand(&mut world, &mut self.hs, slot);
        for x in 38..=42 {
            world.set_block(x, 86, 40, block::STONE);
        }
        *self.world_mut() = world;
        for cx in 1..=3 {
            for cz in 1..=3 {
                self.hs.server.loaded_columns.insert((cx, cz));
            }
        }
        drain(&client);
        (client, slot)
    }

    /// Hang joiner `slot` from the block above it (its server body's rope).
    fn hang(&mut self, slot: usize, x: i32) -> Rope {
        // A rope out with no hook in the copy's off-hand is let go: give it one.
        let sp = &mut self.hs.server.players[slot];
        sp.offhand = Some(crate::item::ItemStack::new_tool(crate::crafting::Tool::new(
            crate::crafting::ToolType::GrapplingHook,
            crate::crafting::ToolMaterial::Wood,
        )));
        let p = &mut sp.player;
        let mut rope = Rope { cell: IVec3::new(x, 86, 40), face: 3, length: 0.0, taut: false };
        rope.length = (p.pos + HAND - rope.anchor()).length() + 0.5;
        p.rope = Some(rope);
        rope
    }
}

/// Every `StateUpdate` the client has been sent since the last call, decoded whole (the rope
/// fields included), in order.
fn drain(client: &ChannelClientTransport) -> Vec<StateUpdatePacket> {
    let mut out = Vec::new();
    while let Some(pkt) = client.try_recv_from_server() {
        if let Some((protocol::PacketType::StateUpdate, payload)) = protocol::deserialize_header(&pkt) {
            out.push(protocol::safe_deserialize::<StateUpdatePacket>(payload).expect("decodes"));
        }
    }
    out
}

/// One tick's updates for `client`: the peer list the first carries.
fn one_tick(rig: &mut Rig, client: &ChannelClientTransport) -> (Vec<StateUpdatePacket>, Option<Vec<PeerRope>>) {
    drain(client);
    rig.tick();
    let ups = drain(client);
    let first = ups.first().and_then(|u| u.player_ropes.clone()).map(|l| l.into_vec());
    (ups, first)
}

fn indexes(list: &Option<Vec<PeerRope>>) -> Vec<u32> {
    list.as_ref().expect("a list in the tick's first packet").iter().map(|p| p.index).collect()
}

fn seat(pos: Vec3) -> (Vec3, f32, f32, f32) {
    (pos, 0.0, 0.0, 20.0)
}

/// A rope 6 blocks above `pos`, on a cell nothing needs to hold (a seat's rope is the host's).
fn above(pos: Vec3) -> Rope {
    let cell = IVec3::new(pos.x.floor() as i32, pos.y as i32 + 7, pos.z.floor() as i32);
    let mut rope = Rope { cell, face: 3, length: 0.0, taut: false };
    rope.length = (pos + HAND - rope.anchor()).length();
    rope
}

/// Plan §8.6 — a host's own seats' ropes reach a joiner, on a lending and an owning host: seat
/// 0 (which sends input over the loopback) and seat 1 (which sends none). A seat that is dead,
/// or whose sample puts its anchor past the gate, is in no list.
#[test]
fn trusted_seat_ropes_relayed_lending_and_owning() {
    for kind in [Kind::Lending, Kind::Owning] {
        let mut rig = Rig::new(kind, &format!("trusted-{kind:?}"));
        let (s0, s1) = (Vec3::new(10.5, 90.0, 10.5), Vec3::new(14.5, 90.0, 10.5));
        rig.hs.sync_local_slots(&[seat(s0), seat(s1)]);
        rig.hs.server.players[0].player.pos = s0;
        let (client, _) = rig.join("Watcher");
        let (r0, r1) = (above(s0), above(s1));
        rig.hs.sync_local_slots(&[seat(s0), seat(s1)]);
        rig.hs.server.players[0].player.pos = s0;
        rig.hs.sync_local_ropes(&[(s0, true, Some(r0)), (s1, true, Some(r1))]);
        let (_, list) = one_tick(&mut rig, &client);
        let list = list.expect("a list");
        assert_eq!(
            list,
            vec![
                PeerRope { index: 0, cell: r0.cell.to_array(), face: 3 },
                PeerRope { index: 1, cell: r1.cell.to_array(), face: 3 },
            ],
            "{kind:?}: both seats' ropes, slot 0 included"
        );
        // Seat 1 dead; seat 0's sample with its anchor past the gate.
        let far = Rope { cell: IVec3::new(10, 120, 10), ..r0 };
        rig.hs.sync_local_ropes(&[(s0, true, Some(far)), (s1, false, Some(r1))]);
        let (_, list) = one_tick(&mut rig, &client);
        assert_eq!(list, Some(Vec::new()), "{kind:?}: none");
        // A good sample, but the position the roster broadcasts has since moved 40 away: the
        // builder judges the entry against that position, as the receiver will, and drops it.
        rig.hs.sync_local_ropes(&[(s0, true, None), (s1, true, Some(r1))]);
        rig.hs.server.players[1].player.pos = s1 + Vec3::new(40.0, 0.0, 0.0);
        let (ups, list) = one_tick(&mut rig, &client);
        let broadcast = ups[0].players.iter().find(|p| p.player_index == 1).map(|p| p.x);
        assert_eq!(broadcast, Some(s1.x + 40.0), "{kind:?}: the roster says where seat 1 is");
        assert_eq!(list, Some(Vec::new()), "{kind:?}: never an entry the receiver would reject");
    }
}

/// Review minor (steps 3-4) — the production wiring of seat 0's position: on a lending and an
/// owning host the host client's seat 0 moves by the input it sends over its loopback
/// (`network_send_input`), and the list builder gates its sampled rope against the position that
/// input set. Seat 0 moves 40 blocks: a rope sampled at the new place is listed only because the
/// loopback input moved the server's seat there first (a stale position would put the anchor
/// past the gate and drop it).
#[test]
fn trusted_seat_position_comes_through_the_real_loopback() {
    for kind in [Kind::Lending, Kind::Owning] {
        let mut rig = Rig::new(kind, &format!("loopback-pos-{kind:?}"));
        let s0 = Vec3::new(10.5, 90.0, 10.5);
        let moved = s0 + Vec3::new(40.0, 0.0, 0.0);
        let send = |rig: &Rig, at: Vec3, tick: u64| {
            let input = protocol::InputPacket { tick, x: at.x, y: at.y, z: at.z, health: 20.0, ..Default::default() };
            rig.hs.local_transports[0].send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
        };
        send(&rig, s0, 1);
        rig.tick();
        let (client, _) = rig.join("Watcher");
        send(&rig, s0, 2);
        rig.tick();
        assert!((rig.hs.server.players[0].player.pos - s0).length() < 1e-4, "{kind:?}: the loopback set seat 0");
        // The host's seat 0 moves; its input and its sampled rope go out in the same frame.
        send(&rig, moved, 3);
        rig.hs.sync_local_ropes(&[(moved, true, Some(above(moved)))]);
        let (ups, list) = one_tick(&mut rig, &client);
        let broadcast = ups[0].players.iter().find(|p| p.player_index == 0).map(|p| p.x);
        assert_eq!(broadcast, Some(moved.x), "{kind:?}: the roster says where seat 0 now is");
        assert_eq!(
            list,
            Some(vec![PeerRope { index: 0, cell: above(moved).cell.to_array(), face: 3 }]),
            "{kind:?}: listed against the position the loopback input set"
        );
    }
}

/// A seat that dies after its rope was sampled (a hit the server lands between two samples)
/// leaves the list at once: the builder skips the dead whatever their last sample held. And a
/// sample whose anchor is past the gate from the sampled position is never stored at all (on
/// the wire the builder's own gate would also drop it; this pins `sync_local_ropes`' half).
#[test]
fn a_seat_dead_since_its_sample_leaves_the_list() {
    for kind in [Kind::Lending, Kind::Owning] {
        let mut rig = Rig::new(kind, &format!("dead-since-{kind:?}"));
        let s0 = Vec3::new(10.5, 90.0, 10.5);
        rig.hs.sync_local_slots(&[seat(s0)]);
        rig.hs.server.players[0].player.pos = s0;
        let (_client, _) = rig.join("Watcher");
        rig.hs.sync_local_slots(&[seat(s0)]);
        rig.hs.server.players[0].player.pos = s0;
        let far = Rope { cell: IVec3::new(10, 120, 10), ..above(s0) };
        rig.hs.sync_local_ropes(&[(s0, true, Some(far))]);
        assert!(rig.hs.server.players[0].trusted_rope.is_none(), "{kind:?}: a sample past the gate is not stored");
        rig.hs.sync_local_ropes(&[(s0, true, Some(above(s0)))]);
        assert_eq!(rig.hs.peer_rope_list().len(), 1, "{kind:?}: control, the live seat's rope");
        rig.hs.server.players[0].combat.dead = true;
        assert!(rig.hs.peer_rope_list().is_empty(), "{kind:?}: dead since the sample, no entry");
    }
}

/// A second seat that leaves takes its rope out of the list, and back without a rope it has
/// none: never the rope it had before it left.
#[test]
fn second_seat_leave_rejoin_no_stale_rope() {
    for kind in [Kind::Lending, Kind::Owning] {
        let mut rig = Rig::new(kind, &format!("seat-leave-{kind:?}"));
        let (s0, s1) = (Vec3::new(10.5, 90.0, 10.5), Vec3::new(14.5, 90.0, 10.5));
        rig.hs.sync_local_slots(&[seat(s0), seat(s1)]);
        let (client, _) = rig.join("Watcher");
        rig.hs.server.players[0].player.pos = s0;
        rig.hs.sync_local_slots(&[seat(s0), seat(s1)]);
        rig.hs.sync_local_ropes(&[(s0, true, None), (s1, true, Some(above(s1)))]);
        assert_eq!(indexes(&one_tick(&mut rig, &client).1), vec![1], "{kind:?}");
        // Seat 1 leaves.
        rig.hs.sync_local_slots(&[seat(s0)]);
        rig.hs.sync_local_ropes(&[(s0, true, None)]);
        assert_eq!(indexes(&one_tick(&mut rig, &client).1), Vec::<u32>::new(), "{kind:?}: gone with the seat");
        // Back, no rope.
        rig.hs.sync_local_slots(&[seat(s0), seat(s1)]);
        rig.hs.sync_local_ropes(&[(s0, true, None), (s1, true, None)]);
        assert_eq!(indexes(&one_tick(&mut rig, &client).1), Vec::<u32>::new(), "{kind:?}: no stale rope");
    }
}

/// A joiner hanging from a rope leaves; the next joiner takes its slot (a fresh body): no list
/// names that slot's old rope.
#[test]
fn peer_clear_after_slot_reuse() {
    let mut rig = Rig::new(Kind::Dedicated, "reuse");
    let (watcher, _) = rig.join("Watcher");
    let (climber, slot) = rig.join("Climber");
    let rope = rig.hang(slot, 40);
    let (_, list) = one_tick(&mut rig, &watcher);
    assert_eq!(list, Some(vec![PeerRope { index: slot as u32, cell: rope.cell.to_array(), face: 3 }]));
    climber.send_to_server(&protocol::serialize_packet(protocol::PacketType::Disconnect, &()));
    rig.tick();
    rig.tick();
    let (_, list) = one_tick(&mut rig, &watcher);
    assert_eq!(list, Some(Vec::new()), "left: none");
    let (_, again) = rig.join("Newcomer");
    assert_eq!(again, slot, "the freed slot is reused");
    for _ in 0..3 {
        let (_, list) = one_tick(&mut rig, &watcher);
        assert_eq!(list, Some(Vec::new()), "the new body has no rope");
    }
}

/// Plan §8.6 — a `--no-lend` host decodes its loopback through the one intake, so it draws a
/// joiner's rope as a joiner does: from the hand of the joiner it draws, to the anchor.
#[test]
fn no_lend_host_draws_its_joiners_rope() {
    let mut rig = Rig::new(Kind::Owning, "no-lend-draw");
    let (_client, slot) = rig.join("Climber");
    let rope = rig.hang(slot, 40);
    rig.tick();
    let mut view = PeerRopeView::default();
    let mut log = Default::default();
    let mut drawn = Vec::new();
    for pkt in std::iter::from_fn(|| rig.hs.local_transports[0].try_recv_from_server()) {
        let Some((protocol::PacketType::StateUpdate, payload)) = protocol::deserialize_header(&pkt) else { continue };
        let mut state = crate::rope_wire::decode_state(payload, &mut log).expect("decodes");
        let (own, peers) = crate::rope_wire::intake(&mut state, &mut log);
        assert_eq!(own, crate::rope_wire::OwnBodyIntake::Absent, "a host's own seat gets no own body");
        view.apply(peers);
        drawn = state.players.into_iter().filter(|p| crate::pure_helpers::is_remote_player_index(p.player_index, 1)).collect();
    }
    let feet = rig.hs.server.players[slot].player.pos;
    let lines = view.lines(&drawn);
    assert_eq!(lines.len(), 1, "the joiner's rope is drawn");
    assert!((lines[0].0 - (feet + HAND)).length() < 1e-3, "from its hand");
    assert_eq!(lines[0].1, rope.anchor(), "to its anchor");
}

/// Each joiner's own body (with its rope) goes to that joiner alone; the host's loopback has
/// none.
#[test]
fn own_body_only_to_its_owner() {
    let mut rig = Rig::new(Kind::Owning, "own-body");
    let (a, sa) = rig.join("A");
    let (b, sb) = rig.join("B");
    rig.hang(sa, 40);
    drain(&a);
    drain(&b);
    rig.hs.server.players[sa].body_epoch = 7;
    rig.hs.server.players[sb].body_epoch = 9;
    rig.tick();
    for (client, slot, epoch) in [(&a, sa, 7), (&b, sb, 9)] {
        let ups = drain(client);
        assert!(!ups.is_empty());
        for u in &ups {
            let own = u.own_body.as_ref().expect("in every packet");
            assert_eq!(own.epoch, epoch, "slot {slot}: its own body");
            assert_eq!(own.rope.is_some(), slot == sa);
        }
    }
    let mut loopback = 0;
    while let Some(pkt) = rig.hs.local_transports[0].try_recv_from_server() {
        if let Some((protocol::PacketType::StateUpdate, payload)) = protocol::deserialize_header(&pkt) {
            loopback += 1;
            assert!(protocol::safe_deserialize::<StateUpdatePacket>(payload).unwrap().own_body.is_none());
        }
    }
    assert!(loopback > 0);
}

/// A peer's rope is a picture: a body walking through where it hangs moves exactly as it does
/// where no rope hangs, on the server and in the joined client's prediction (which never reads
/// the peer list).
#[test]
fn peer_rope_no_physics_effect() {
    let track = |with_rope: bool| {
        let mut rig = Rig::new(Kind::Dedicated, &format!("no-physics-{with_rope}"));
        let (_hanger, hanger) = rig.join("Hanger");
        let (walker_client, walker) = rig.join("Walker");
        // The hanger stands 3 ahead of the walker, its rope's line across the walker's path.
        rig.hs.server.players[hanger].player.pos = FLOOR + Vec3::new(0.0, 0.0, 3.0);
        if with_rope {
            rig.hang(hanger, 40);
        }
        let mut track = Vec::new();
        for seq in 1..=40u64 {
            let input = protocol::InputPacket { tick: seq, yaw: std::f32::consts::PI, move_forward: 1.0, health: 20.0, ..Default::default() };
            walker_client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
            rig.tick();
            let p = &rig.hs.server.players[walker].player;
            track.push((p.pos, p.velocity));
        }
        let peers = drain(&walker_client).into_iter().filter_map(|u| u.player_ropes.map(|l| l.into_vec())).last();
        (track, peers.is_some_and(|l| !l.is_empty()))
    };
    let (free, saw_none) = track(false);
    let (beside, saw_rope) = track(true);
    assert!(!saw_none && saw_rope, "the walker was told of the rope only where it hung");
    assert!((free.last().unwrap().0.z - FLOOR.z) > 3.5, "the walker passed the hanger's line");
    assert_eq!(free, beside, "the same track, step for step");
}

/// Every `StateUpdate` on the host's loopback since the last call, decoded raw.
fn loopback(rig: &Rig) -> Vec<StateUpdatePacket> {
    drain(&rig.hs.local_transports[0])
}

/// Owner call 3 — a peer list carries a cell and a face per rope (no length, no slack), in the
/// tick's first packet only; a rope let go leaves an empty list (none), on a joiner and on the
/// host's loopback, and both views clear.
#[test]
fn peer_packets_carry_visual_only_and_clear() {
    let mut rig = Rig::new(Kind::Owning, "visual-clear");
    let (watcher, _) = rig.join("Watcher");
    let (_climber, slot) = rig.join("Climber");
    let rope = rig.hang(slot, 40);
    loopback(&rig);
    // A backlog (the loopback hears every change): the tick takes several packets there.
    for n in 0..9000 {
        rig.hs.server.pending_block_changes.push(protocol::BlockChange { x: 1000 + n % 64, y: 100, z: n / 64, new_block: block::STONE, meta: 0 });
    }
    let (ups, list) = one_tick(&mut rig, &watcher);
    let host_ups = loopback(&rig);
    let entry = PeerRope { index: slot as u32, cell: rope.cell.to_array(), face: 3 };
    assert_eq!(list, Some(vec![entry]), "a cell and a face (the type has nothing else)");
    assert!(host_ups.len() > 1, "a tick of several packets: {}", host_ups.len());
    assert_eq!(host_ups[0].player_ropes.clone().map(|l| l.into_vec()), Some(vec![entry]));
    assert!(host_ups[1..].iter().chain(ups.iter().skip(1)).all(|u| u.player_ropes.is_none()), "later packets carry no list");
    let mut view = PeerRopeView::default();
    let mut host_view = PeerRopeView::default();
    let mut log = Default::default();
    for mut u in ups {
        view.apply(crate::rope_wire::intake(&mut u, &mut log).1);
    }
    for mut u in host_ups {
        host_view.apply(crate::rope_wire::intake(&mut u, &mut log).1);
    }
    assert_eq!((view.entries(), host_view.entries()), (&[entry][..], &[entry][..]));
    // Later ticks with no list change nothing; then the rope is let go.
    rig.hs.server.players[slot].player.cut_rope();
    let (ups, list) = one_tick(&mut rig, &watcher);
    assert_eq!(list, Some(Vec::new()), "an empty list: none");
    for mut u in ups {
        view.apply(crate::rope_wire::intake(&mut u, &mut log).1);
    }
    for mut u in loopback(&rig) {
        host_view.apply(crate::rope_wire::intake(&mut u, &mut log).1);
    }
    assert!(view.entries().is_empty() && host_view.entries().is_empty(), "cleared, joiner and host");
    assert_eq!(PeerIntake::Unchanged, PeerIntake::default());
}
