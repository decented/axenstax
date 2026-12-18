//! Tier 3 S12a step J2 — a Gate join (`JoinRequestPacket::via_gate`) at the far host: who is seated (D6),
//! and where they arrive (D7). On a real lending host (`lent_world`): an owning host with screen seats is the
//! `--no-lend` bridge, where the Gate is off (J1a's `a_no_lend_host_has_no_gate`), and a dedicated server
//! has no host seat to set a line; both refuse every Gate join, even over a saved line naming the rider
//! (`a_gate_join_to_a_dedicated_or_no_lend_server_is_refused`). The arch's column may be evicted, and is
//! read through.
//!
//! The near end (the rider's own arch and lamp, the departure) is the rider's client's (J3b); the trigger is
//! the cart's (J3a). These tests send the Gate join itself.

use crate::comms::Tier;
use crate::contacts::{Contact, SignetBlocks};
use crate::gates::{self, Cell};
use crate::hosted_server::tests::{send_signed_join_via, InitialPackets};
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::protocol::{self, PacketType};
use crate::save::WorldsRootGuard;
use crate::sim_lend::OwnedSimParts;
use crate::transport::{ChannelClientTransport, ClientTransport as _, ServerTransport as _};
use crate::world::World;
use glam::Vec3;

/// The rider's secret key, and another contact's.
pub(crate) const RIDER: [u8; 32] = [0x5A; 32];
pub(crate) const OTHER: [u8; 32] = [0x5B; 32];
const NOT_NEEDED: crate::online_admission::Approvals = crate::online_admission::Approvals::NotNeeded;
/// The host's own seat (local seat 0 of the machine that owns the world).
const HOST_SEAT: gates::Seat = gates::Seat { slot: 0, local_seats: 1 };
/// The arch's buffer cell of track, high above any terrain.
const BUFFER: Cell = (30, 120, -13);

pub(crate) fn persona_of(secret: [u8; 32]) -> [u8; 32] {
    nostr::Keys::new(nostr::SecretKey::from_slice(&secret).unwrap()).public_key().to_bytes()
}

pub(crate) fn contact(secret: [u8; 32], tier: Tier) -> Contact {
    Contact {
        pubkey: persona_of(secret),
        display_name: Some("a pet name".into()),
        tier,
        scope: crate::contacts::Scope::Own,
        runtime_pubkey: Some([0xC7; 32]),
        added_via: crate::contacts::AddedVia::Paste,
        added_at: 1_700_000_000,
        last_joined: None,
    }
}

/// The host's book reaches its server as the game loop pushes it.
/// S11b (S12a-04): a push is made from the host's files, so they say the same; D6 reads them again at a Gate
/// join (`HostedServer::set_line_reader_for_test`, never this process's own files).
pub(crate) fn push(hs: &mut HostedServer, book: &[Contact], blocks: SignetBlocks) {
    crate::game_loop::push_book_to_hosted_world_with(None, Some(hs), book, &blocks, &NOT_NEEDED);
    let files = hs.line_contacts_for_test().clone();
    hs.set_line_reader_for_test(Box::new(move |_, _| files.clone()));
}

pub(crate) fn known() -> SignetBlocks {
    SignetBlocks::Known(Vec::new())
}

/// A lending host (the shape a host has: an owning host with screen seats is the `--no-lend` bridge, where
/// the Gate is off): its world lent to its server for every tick.
pub(crate) fn start_lent(name: &str) -> (HostedServer, OwnedSimParts) {
    let (mut hs, host) = super::lent_world::start_prepared_lent(name);
    hs.server.difficulty = crate::survival::Difficulty::Peaceful;
    (hs, host)
}

/// An arch as R-J1a-1 has it, with `buffer` its cell of track: a stone floor, a straight run-up of 16
/// track cells along -z into the buffer, two posts across the track, the keystone (the Gate Arch) at
/// buffer + (0, 3, 0) with the two cells between clear, and the lamp beside the first run-up cell.
/// Returns the keystone. J3a's layout check (`gates::layout_of`) accepts exactly this, with 16 run-up cells.
pub(crate) fn build_arch(w: &mut World, (x, y, z): Cell) -> Cell {
    for dz in -18..=2 {
        for dx in -2..=2 {
            w.set_block(x + dx, y - 1, z + dz, crate::block::STONE);
            for dy in 0..=5 {
                w.set_block(x + dx, y + dy, z + dz, crate::block::AIR);
            }
        }
    }
    for dz in -16..=0 {
        w.set_block(x, y, z + dz, crate::rail::TRACK);
    }
    for dy in 0..=3 {
        w.set_block(x - 1, y + dy, z, crate::block::STONE);
        w.set_block(x + 1, y + dy, z, crate::block::STONE);
    }
    w.set_block(x, y + 3, z, crate::block::GATE_ARCH);
    w.set_block(x + 1, y, z - 16, crate::block::SIGNAL_LAMP);
    let keystone = (x, y + 3, z);
    assert_eq!(gates::buffer_of(keystone), (x, y, z));
    keystone
}

/// The host's seat sets the line at `keystone` to `secret`'s persona, through the one setter.
pub(crate) fn set_line(w: &mut World, keystone: Cell, secret: [u8; 32], book: &[Contact]) {
    crate::gates_host::set_line_from_book(w, HOST_SEAT, keystone, &persona_of(secret), book, &[], &NOT_NEEDED)
        .expect("the host sets a line to a Kin contact");
}

/// Where a body stands on the buffer under the arch.
fn under_arch(buffer: Cell) -> Vec3 {
    Vec3::new(buffer.0 as f32 + 0.5, buffer.1 as f32, buffer.2 as f32 + 0.5)
}

/// What a join came to: seated (its initial packets) or refused (the reason and the JoinReject's bytes).
pub(crate) enum Outcome {
    Seated(Box<Seated>),
    Refused { reason: String, packet: Vec<u8> },
}

pub(crate) struct Seated {
    accept: protocol::JoinAcceptPacket,
    sync: Option<protocol::InventorySyncPacket>,
    personal: Option<protocol::PersonalSnapshot>,
}

impl Seated {
    pub(crate) fn slot(&self) -> usize {
        self.accept.player_index as usize
    }
    pub(crate) fn spawn(&self) -> Vec3 {
        Vec3::new(self.accept.spawn_x, self.accept.spawn_y, self.accept.spawn_z)
    }
}

impl Outcome {
    pub(crate) fn seated(self) -> Seated {
        match self {
            Outcome::Seated(s) => *s,
            Outcome::Refused { reason, .. } => panic!("refused: {reason}"),
        }
    }
    pub(crate) fn refused(self) -> (String, Vec<u8>) {
        match self {
            Outcome::Refused { reason, packet } => (reason, packet),
            Outcome::Seated(s) => panic!("seated on slot {}", s.slot()),
        }
    }
}

pub(crate) fn outcome(client: &ChannelClientTransport) -> Outcome {
    let (mut accept, mut sync, mut personal) = (None, None, None);
    while let Some(pkt) = client.try_recv_from_server() {
        match protocol::deserialize_header(&pkt) {
            Some((PacketType::JoinReject, body)) => {
                let reason = protocol::safe_deserialize::<protocol::JoinRejectPacket>(body).unwrap().reason;
                return Outcome::Refused { reason, packet: pkt.to_vec() };
            }
            Some((PacketType::JoinAccept, body)) => accept = Some(protocol::safe_deserialize(body).unwrap()),
            Some((PacketType::InventorySync, body)) if sync.is_none() => sync = Some(protocol::safe_deserialize(body).unwrap()),
            Some((PacketType::PersonalSync, body)) => {
                if let protocol::PersonalSyncPacket::Snapshot(s) = protocol::safe_deserialize(body).unwrap()
                    && personal.is_none()
                {
                    personal = Some(s);
                }
            }
            _ => {}
        }
    }
    Outcome::Seated(Box::new(Seated { accept: accept.expect("neither JoinAccept nor JoinReject"), sync, personal }))
}

/// A signed join by `secret` over a bound transport (a twin could be replaced), through one lent tick; a
/// seated join installs its personal state as a real client does.
pub(super) fn join(
    hs: &mut HostedServer,
    host: &mut OwnedSimParts,
    secret: [u8; 32],
    binding: u8,
    via_gate: bool,
) -> (ChannelClientTransport, Outcome) {
    let client = hs.attach_test_remote_with_binding(Some([binding; 32]));
    send_signed_join_via(&client, secret, Some([binding; 32]), via_gate);
    host.lend_tick(hs);
    let out = outcome(&client);
    if let Outcome::Seated(s) = &out {
        let initial = InitialPackets {
            accept: s.accept.clone(),
            sync: s.sync.clone().expect("the join's Sync1"),
            personal: s.personal.clone().expect("the join's Personal2"),
        };
        crate::hosted_server::tests::install_initial_personal(hs, &client, &initial, |hs| host.lend_tick(hs));
    }
    (client, out)
}

/// What the rider's client shows for a refusal's bytes: a real `RemoteClient` reading them.
fn shown(packet: &[u8]) -> String {
    let (srv, client) = crate::transport::channel_pair();
    let mut rc = crate::remote_client::RemoteClient::from_transport(
        Box::new(client),
        crate::remote_client::build_join_request_guest("Rider", 0),
        None,
    );
    srv.send_to_client(packet);
    rc.poll();
    match &rc.state {
        crate::remote_client::ConnectionState::Failed(text) => text.clone(),
        _ => panic!("the client did not fail"),
    }
}

fn holds_persona(hs: &HostedServer, secret: [u8; 32]) -> Vec<usize> {
    let p = persona_of(secret);
    (0..hs.server.players.len()).filter(|&i| hs.server.players[i].verified_pubkey == Some(p)).collect()
}

// ── Who is seated (D6) ──────────────────────────────────────────────

/// D6 — a Gate join is seated only at a host whose working arch names the rider: with no arch, with the
/// working arch naming someone else, and once the arch naming the rider is broken, it is refused with the
/// one sentence; while the arch names the rider, it is seated, under that arch. (The rider's own end, its
/// arch and lamp at home, is the departure's: J3b.)
#[test]
fn a_line_needs_an_arch_at_both_ends() {
    let _g = WorldsRootGuard::new("gate-join-both-ends");
    let (mut hs, mut host) = start_lent("gate-both-ends");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kith)];
    push(&mut hs, &book, known());

    let (_c, out) = join(&mut hs, &mut host, RIDER, 11, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "no arch in this world");

    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, OTHER, &book);
    let (_c, out) = join(&mut hs, &mut host, RIDER, 12, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "the working arch names somebody else");

    set_line(&mut host.world, keystone, RIDER, &book);
    let (c, out) = join(&mut hs, &mut host, RIDER, 13, true);
    let seated = out.seated();
    assert!(seated.spawn().distance(under_arch(run_up(2))) < 1.0, "seated, in the arrival cart (S12c): {}", seated.spawn());
    drop(c);
    host.lend_tick(&mut hs);
    host.lend_tick(&mut hs);

    host.world.set_block(keystone.0, keystone.1, keystone.2, crate::block::STONE);
    assert!(gates::working_arch(&host.world).is_none(), "the line went with its arch");
    let (_c, out) = join(&mut hs, &mut host, RIDER, 14, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "the arch that named the rider is gone");
}

/// A lending host restarted over its saved world still holds its line, and seats the rider under it. The
/// fixture's owning server loads the file with its keep asleep (an owning server with a local seat is a
/// `--no-lend` host's), so the rows it carried must be woken when the world is lent, as the host client's
/// own load (keep role `Keeps`) would install them.
#[test]
fn a_lent_hosts_line_survives_its_restart() {
    let _g = WorldsRootGuard::new("gate-join-restart");
    let book = vec![contact(RIDER, Tier::Kin)];
    let keystone = {
        let (hs, mut host) = start_lent("gate-restart");
        let keystone = build_arch(&mut host.world, BUFFER);
        set_line(&mut host.world, keystone, RIDER, &book);
        let quests = crate::quest_npcs::capture(host.world.quest_scope, &host.ecs).unwrap();
        let seat = crate::player_slot::PlayerSlot::new(0, hs.server.players[0].player.pos, 1.0);
        crate::save::save_world_superseding_autosave(
            &hs.server.world_name,
            &host.world,
            std::slice::from_ref(&seat),
            hs.server.seed,
            &[],
            &[],
            quests.as_ref(),
            None,
        )
        .expect("the host saves its world");
        keystone
    };
    let (mut hs, mut host) = start_lent("gate-restart");
    assert_eq!(
        host.world.gates.line_at(keystone).map(|l| l.destination),
        Some(persona_of(RIDER)),
        "the saved line is the lent world's after the restart"
    );
    push(&mut hs, &book, known());
    let (_c, out) = join(&mut hs, &mut host, RIDER, 15, true);
    assert!(out.seated().spawn().distance(under_arch(run_up(2))) < 1.0, "seated under the arch after the restart");
}

/// A rider who left a lending host, saved with the world the host saves, comes back after the host's
/// restart to the window they left with: the record and the reopened world agree.
#[test]
fn a_departed_riders_window_is_theirs_again_after_the_hosts_restart() {
    use crate::save;
    let _g = WorldsRootGuard::new("gate-join-restart-window");
    let book = vec![contact(RIDER, Tier::Kin)];
    let obsidian = crate::item::ItemStack::new_block(crate::block::OBSIDIAN, 13);
    {
        let (mut hs, mut host) = start_lent("gate-restart-window");
        push(&mut hs, &book, known());
        let (c, out) = join(&mut hs, &mut host, RIDER, 61, false);
        let slot = out.seated().slot();
        hs.server.players[slot].inventory.set_slot(0, Some(obsidian.clone()));
        drop(c);
        for _ in 0..200 {
            if hs.remote_connections() == 0 {
                break;
            }
            host.lend_tick(&mut hs);
        }
        assert_eq!(hs.remote_connections(), 0, "the rider left");
        let s = &hs.server;
        let seats = [crate::player_slot::PlayerSlot::new(0, s.players[0].player.pos, 1.0)];
        let quests = crate::quest_npcs::capture(host.world.quest_scope, &host.ecs).unwrap();
        s.save_with_joiners(
            || save::check_world_save_size(&host.world, &seats, s.seed, &[], &[], quests.as_ref(), None),
            |hook| {
                save::save_world_superseding_autosave_with(
                    &s.world_name, &host.world, &seats, s.seed, &[], &[], quests.as_ref(), None, hook,
                )
            },
        )
        .expect("the host saves its world with the departed rider");
        let bytes = std::fs::read(s.joiner_path(persona_of(RIDER))).unwrap();
        let window = crate::joiner_save::JoinerSave::decode(&bytes).unwrap().window().unwrap();
        assert!(save::serialize_inventory_raw(&window.inv).contains(&save::SavedSlot::Block {
            block_id: crate::block::OBSIDIAN,
            count: 13
        }), "the record holds the stack");
    }
    let (mut hs, mut host) = start_lent("gate-restart-window");
    push(&mut hs, &book, known());
    let (_c, out) = join(&mut hs, &mut host, RIDER, 62, false);
    let slot = out.seated().slot();
    let sp = &hs.server.players[slot];
    assert!(!sp.personal_read_failed, "the record was read");
    let held = crate::window_events::effective_inventory(sp);
    assert_eq!(held.slot(0), Some(&obsidian), "the window is the one the rider left with");
}

/// D6 [R2-m1, R-J1b-1, R-J1b-2] — whatever the cause, a refused Gate join gets the same bytes, and the
/// rider's client shows the one sentence: the working arch naming somebody else (the control), the rider
/// not in the host's book, a Ken contact, Signet blocks the host cannot read, and a guest. A refused rider
/// is never seated as itself.
#[test]
fn a_gate_join_from_a_non_contact_gets_the_same_refusal() {
    let _g = WorldsRootGuard::new("gate-join-same-refusal");
    let (mut hs, mut host) = start_lent("gate-same-refusal");
    let keystone = build_arch(&mut host.world, BUFFER);
    let kin = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &kin, known());

    let mut packets = Vec::new();
    // The control: a Kin rider, but the line names OTHER.
    set_line(&mut host.world, keystone, OTHER, &kin);
    packets.push(("no arch names the rider", join(&mut hs, &mut host, RIDER, 21, true).1.refused()));
    set_line(&mut host.world, keystone, RIDER, &kin);
    assert!(gates::line_for_rider(&host.world, Some(&persona_of(RIDER)), hs.line_contacts_for_test()).is_some());

    push(&mut hs, &[contact(OTHER, Tier::Kin)], known());
    packets.push(("not in the book", join(&mut hs, &mut host, RIDER, 22, true).1.refused()));
    push(&mut hs, &[contact(RIDER, Tier::Ken), contact(OTHER, Tier::Kin)], known());
    packets.push(("a Ken contact", join(&mut hs, &mut host, RIDER, 23, true).1.refused()));
    push(&mut hs, &kin, SignetBlocks::Unreadable);
    packets.push(("blocks unreadable", join(&mut hs, &mut host, RIDER, 24, true).1.refused()));
    push(&mut hs, &kin, known());

    let guest = hs.attach_test_remote();
    let req = protocol::JoinRequestPacket { via_gate: true, ..crate::remote_client::build_join_request_guest("Rider", 0) };
    guest.send_to_server(&protocol::serialize_packet(PacketType::JoinRequest, &req));
    host.lend_tick(&mut hs);
    packets.push(("a guest", outcome(&guest).refused()));

    let (_, first) = &packets[0];
    for (cause, (reason, packet)) in &packets {
        assert_eq!(reason, gates::NO_LINE, "{cause}");
        assert_eq!(packet, &first.1, "{cause}: the same bytes as every other cause");
        assert_eq!(shown(packet), gates::NO_LINE, "{cause}: the rider's client shows the one sentence");
    }
    assert!(holds_persona(&hs, RIDER).is_empty(), "no refused join was seated as the rider");

    // And the same rider, a Kin contact again with the line naming them, is seated.
    let (_c, out) = join(&mut hs, &mut host, RIDER, 25, true);
    let _ = out.seated();
}

/// D6 [R1-2, R2-m1] — a refused Gate join from a persona already live in the world (over a bound
/// transport, where a plain join would replace it) leaves the live twin seated and sent nothing, its
/// sidecar byte for byte, and gives the refused slot no identity. The control: a plain join from the same
/// persona does replace the twin, so the rig would see a mutation.
#[test]
fn a_refused_gate_join_leaves_a_live_twin_and_its_sidecar_untouched() {
    let _g = WorldsRootGuard::new("gate-join-twin");
    let (mut hs, mut host) = start_lent("gate-twin");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, OTHER, &book);

    let (twin_client, out) = join(&mut hs, &mut host, RIDER, 31, false);
    let twin = out.seated().slot();
    hs.server.players[twin].inventory.set_slot(7, Some(crate::item::ItemStack::new_block(crate::block::STONE, 5)));
    hs.server.save_joiner(twin).unwrap();
    let record = hs.server.joiner_path(persona_of(RIDER));
    let before = std::fs::read(&record).expect("the twin's sidecar");
    let (pos, health) = (hs.server.players[twin].player.pos, hs.server.players[twin].combat.health);
    while twin_client.try_recv_from_server().is_some() {}

    let (_c, out) = join(&mut hs, &mut host, RIDER, 32, true);
    assert_eq!(out.refused().0, gates::NO_LINE);
    let refused_slot = hs.server.players.len() - 1;
    assert_ne!(refused_slot, twin);
    assert_eq!(holds_persona(&hs, RIDER), vec![twin], "only the twin holds the persona");
    let sp = &hs.server.players[twin];
    assert!(sp.connected && sp.is_in_world(), "the twin is still seated");
    assert_eq!((sp.player.pos, sp.combat.health), (pos, health));
    assert!(sp.inventory.slot(7).is_some_and(|s| s.count == 5), "its window as it was");
    let told: Vec<_> = std::iter::from_fn(|| twin_client.try_recv_from_server())
        .filter(|p| matches!(protocol::deserialize_header(p), Some((PacketType::JoinReject, _))))
        .collect();
    assert!(told.is_empty(), "the twin was sent no refusal");
    assert_eq!(std::fs::read(&record).unwrap(), before, "the sidecar byte for byte");

    // The control: a plain join replaces the twin (and saves its sidecar on the way).
    let (_c, out) = join(&mut hs, &mut host, RIDER, 33, false);
    let fresh = out.seated().slot();
    assert_ne!(fresh, twin);
    let replaced: Vec<String> = std::iter::from_fn(|| twin_client.try_recv_from_server())
        .filter_map(|p| match protocol::deserialize_header(&p) {
            Some((PacketType::JoinReject, body)) => {
                Some(protocol::safe_deserialize::<protocol::JoinRejectPacket>(body).unwrap().reason)
            }
            _ => None,
        })
        .collect();
    assert_eq!(replaced, vec!["You joined this world again from another connection.".to_string()], "the rig sees a replacement");
}

/// D6 — a plain join (`via_gate: false`) is untouched: a rider the working arch names arrives where any
/// join would (its join spawn), not under the arch, and a persona who is not a contact is seated as before.
#[test]
fn a_plain_join_is_unchanged() {
    let _g = WorldsRootGuard::new("gate-join-plain");
    let (mut hs, mut host) = start_lent("gate-plain");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);

    let (_c, out) = join(&mut hs, &mut host, RIDER, 41, false);
    let seated = out.seated();
    let sp = &hs.server.players[seated.slot()];
    assert_eq!(sp.player.pos, sp.spawn_pos, "at its join spawn");
    assert_eq!(seated.spawn(), sp.spawn_pos, "and the client starts there");
    assert!(seated.spawn().distance(under_arch(BUFFER)) > 2.0, "not under the arch");

    let (_c, out) = join(&mut hs, &mut host, OTHER, 42, false);
    let seated = out.seated();
    assert_eq!(hs.server.players[seated.slot()].verified_pubkey, Some(persona_of(OTHER)), "a non-contact is seated as before");
}

// ── Where a Gate join arrives (D7) ──────────────────────────────────

/// D7 [R2-7], S12c — on a lending host, a seated Gate join's body and its client (the `JoinAccept` position)
/// ride out of the arch in a cart; everything else is restored as for a plain join of the same record:
/// the bed spawn, the health, the window (Sync1 equal) and the existing spawn protection. A rider whose
/// saved life is dead gets no override: restored dead, where a plain join would be.
#[test]
fn an_arrival_stands_inside_the_arch_and_keeps_bed_death_and_inventory() {
    let _g = WorldsRootGuard::new("gate-join-arrival");
    let (mut hs, mut host) = start_lent("gate-arrival");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let (x, y, z) = BUFFER;
    let bed = Vec3::new(x as f32 + 2.5, y as f32, z as f32 - 5.5);
    let leave = |hs: &mut HostedServer, host: &mut OwnedSimParts, c: ChannelClientTransport| {
        drop(c);
        host.lend_tick(hs);
        host.lend_tick(hs);
    };

    // The record: a window, a bed spawn, a hurt body.
    let (c, out) = join(&mut hs, &mut host, RIDER, 51, false);
    let i = out.seated().slot();
    hs.server.players[i].inventory.set_slot(7, Some(crate::item::ItemStack::new_block(crate::block::STONE, 5)));
    hs.server.players[i].spawn_pos = bed;
    hs.server.players[i].combat.health = 8.0;
    leave(&mut hs, &mut host, c);

    // A plain join of it: the ordinary restore.
    let (c, out) = join(&mut hs, &mut host, RIDER, 52, false);
    let plain = out.seated();
    let p = &hs.server.players[plain.slot()];
    let (plain_protection, plain_sync) = (p.spawn_protection, plain.sync.clone().unwrap());
    assert_eq!(p.spawn_pos, bed);
    assert!(plain.spawn().distance(under_arch(BUFFER)) > 2.0, "a plain join is not put under the arch");
    leave(&mut hs, &mut host, c);

    // The Gate join of the same record.
    let (c, out) = join(&mut hs, &mut host, RIDER, 53, true);
    let gate = out.seated();
    let sp = &hs.server.players[gate.slot()];
    // S12c — it rides out of the arch in a cart (`an_arrival_rides_out_of_the_arch_in_a_cart`).
    assert!(sp.riding.is_some(), "the server's body is seated in a cart");
    assert!(sp.player.pos.distance(under_arch(run_up(2))) < 1.5, "two cells out on the run-up");
    assert!(gate.spawn().distance(under_arch(run_up(2))) < 1.0, "and so is the client, from its JoinAccept");
    assert_eq!(sp.spawn_pos, bed, "the bed spawn is its own");
    assert!((sp.combat.health - 8.0).abs() < 0.01 && !sp.combat.dead, "the health restored");
    assert_eq!(gate.sync.clone().unwrap(), plain_sync, "the window restored as for a plain join");
    assert!(sp.inventory.slot(7).is_some_and(|s| s.count == 5));
    assert_eq!(sp.spawn_protection, plain_protection, "the existing protection, its existing length");
    assert!(sp.spawn_protection + 3 >= crate::spawn_protection::PROTECTION_TICKS, "armed at the join");

    // A dead life: restored dead, with no override.
    let i = gate.slot();
    // It dies at its bed, not under the arch: what a death leaves where the body is would fill the arch's
    // clear cells, and an arch that is not laid out (J3a's `gates::layout_of`) carries no line.
    hs.server.players[i].player.pos = bed;
    hs.server.players[i].combat.health = 0.0;
    hs.server.players[i].combat.dead = true;
    host.lend_tick(&mut hs);
    host.lend_tick(&mut hs);
    leave(&mut hs, &mut host, c);
    assert!(gates::layout_valid(&host.world, keystone), "the arch still stands laid out");
    let (_c, out) = join(&mut hs, &mut host, RIDER, 54, true);
    let dead = out.seated();
    let sp = &hs.server.players[dead.slot()];
    assert!(sp.combat.dead, "restored dead");
    assert!(dead.spawn().distance(under_arch(BUFFER)) > 2.0, "no override for a dead life: {}", dead.spawn());
    assert_eq!(sp.spawn_pos, bed);
}

/// D7 [R2-7] — when no body can stand on the buffer (no ground under it), nor in the arrival cart's cell, a
/// seated Gate join stands on ground near the arch (rail polish, `gates::arrival_ground`: here the next run-up
/// cell, whose deck is still there), never in the air over the missing deck. The head cell blocked is no longer an arrival case: the
/// two cells over the buffer are part of the arch's layout (R-J1a-1, J3a's `gates::layout_of`), so a filled
/// one takes the line out of work and the Gate join is refused like any other. On a lending host whose arch
/// column the host has streamed out (evicted, read through), the arrival is still under the arch: "not
/// readable" is not "not loaded".
#[test]
fn a_blocked_arrival_falls_back() {
    let _g = WorldsRootGuard::new("gate-join-blocked");
    let (mut hs, mut host) = start_lent("gate-blocked");
    let riders: [[u8; 32]; 2] = [[0x61; 32], [0x62; 32]];
    let book: Vec<Contact> = riders.iter().map(|s| contact(*s, Tier::Kin)).collect();
    push(&mut hs, &book, known());
    let (x, y, z) = BUFFER;
    // The head cell blocked: the arch is not laid out, so there is no line to arrive by.
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, riders[0], &book);
    host.world.set_block(x, y + 1, z, crate::block::STONE);
    assert!(!gates::layout_valid(&host.world, keystone), "the head cell blocked: not laid out");
    assert!(gates::working_arch(&host.world).is_none(), "the line is out of work");
    let (_c, out) = join(&mut hs, &mut host, riders[0], 70 + riders[0][0], true);
    assert_eq!(out.refused().0, gates::NO_LINE, "refused like any other Gate join with no line");
    // No ground under the buffer: the line works, the body cannot stand there.
    let what = "no ground under the buffer";
    let secret = riders[1];
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, secret, &book);
    host.world.set_block(x, y - 1, z, crate::block::AIR);
    // S12c — nor in the arrival's cart two cells out.
    host.world.set_block(x, y - 1, z - 2, crate::block::AIR);
    assert!(gates::working_arch(&host.world).is_some(), "{what}: the line still stands");
    let (_c, out) = join(&mut hs, &mut host, secret, 70 + secret[0], true);
    let seated = out.seated();
    let sp = &hs.server.players[seated.slot()];
    assert!(sp.riding.is_none(), "{what}: no cart");
    assert_eq!(sp.player.pos, under_arch(run_up(1)), "{what}: on the deck next to the arch, not over the gap");
    assert_eq!(seated.spawn(), sp.player.pos, "{what}: and the client starts there");
    assert!(crate::spawn_safety::can_stand_exactly(&host.world, &hs.server.registry, sp.player.pos), "{what}: on ground");

    // A lending host, the arch's column streamed out: read through, the arrival stands.
    drop((hs, host));
    let (mut hs, mut host) = start_lent("gate-evicted");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
    assert!(host.world.evict_column(cx, cz), "an edited column is kept when it streams out");
    assert!(host.world.is_column_evicted(cx, cz));
    let (_c, out) = join(&mut hs, &mut host, RIDER, 81, true);
    let seated = out.seated();
    let sp = &hs.server.players[seated.slot()];
    assert!(sp.riding.is_some(), "an evicted column reads through: the cart goes out");
    assert!(seated.spawn().distance(under_arch(run_up(2))) < 1.5, "two cells out: {}", seated.spawn());
    assert!(host.world.is_column_evicted(cx, cz), "read through: the join brought nothing back");
}

/// S11b, S12a-10 — R-J3a-2: ANYTHING in the arch's two interior cells (buffer + (0,1,0), (0,2,0)) takes the
/// line out of work, not only a solid block: water at buffer+1, or a torch at buffer+2, and the arch is not laid
/// out, its line is out of work, and a Gate join by the Kin rider the line names is refused with `NO_LINE`.
/// The control: the cells cleared to air, a rider the line names is seated.
#[test]
fn a_non_solid_block_in_the_arch_leaves_no_line() {
    let _g = WorldsRootGuard::new("gate-join-non-solid");
    let (mut hs, mut host) = start_lent("gate-non-solid");
    let riders: [[u8; 32]; 3] = [[0x64; 32], [0x65; 32], [0x66; 32]];
    let book: Vec<Contact> = riders.iter().map(|s| contact(*s, Tier::Kin)).collect();
    push(&mut hs, &book, known());
    let (x, y, z) = BUFFER;
    for (secret, (dy, what, name)) in riders.iter().zip([(1, crate::block::WATER, "water"), (2, crate::block::TORCH, "a torch")]) {
        let keystone = build_arch(&mut host.world, BUFFER);
        set_line(&mut host.world, keystone, *secret, &book);
        host.world.set_block(x, y + dy, z, what);
        assert!(!gates::layout_valid(&host.world, keystone), "{name} at buffer+{dy}: not laid out");
        assert!(gates::working_arch(&host.world).is_none(), "{name} at buffer+{dy}: the line is out of work");
        let (_c, out) = join(&mut hs, &mut host, *secret, 70 + secret[0], true);
        assert_eq!(out.refused().0, gates::NO_LINE, "{name} at buffer+{dy}: refused with no line");
    }
    // The control: the interior cleared, the line works and its rider is seated.
    let secret = riders[2];
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, secret, &book);
    assert!(gates::working_arch(&host.world).is_some(), "the cleared arch works");
    let (_c, out) = join(&mut hs, &mut host, secret, 70 + secret[0], true);
    let _seated = out.seated();
}

/// D6, D7 — nothing in the inventory crosses a Gate: the join request has no field that could carry an
/// item (its whole shape is pinned here), and a fresh rider arriving by the Gate is given what any fresh
/// joiner of this world is given, no more.
#[test]
fn nothing_in_the_inventory_crosses_a_gate() {
    let req = crate::remote_client::build_join_request_guest("Rider", 0);
    // Every field a join request carries. A new one fails to compile here: decide whether it could carry
    // anything across a Gate before adding it to this list.
    let protocol::JoinRequestPacket {
        protocol_version: _,
        player_name: _,
        auth_event: _,
        handle_credential: _,
        skin_key: _,
        client_nonce_hex: _,
        worldgen_version: _,
        ws_host: _,
        render_distance: _,
        generator_fingerprints: _,
        via_gate,
        // S12d: a persona key only (where the rider says it came from), never an item.
        arriving_from,
    } = req;
    assert!(!via_gate, "a plain join by default");
    assert_eq!(arriving_from, None, "and from nowhere");

    let _g = WorldsRootGuard::new("gate-join-nothing-crosses");
    let (mut hs, mut host) = start_lent("gate-nothing-crosses");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let (_c, out) = join(&mut hs, &mut host, RIDER, 91, true);
    let gate = out.seated();
    assert!(gate.spawn().distance(under_arch(run_up(2))) < 1.0, "a Gate arrival, in its cart (S12c)");
    let (_c, out) = join(&mut hs, &mut host, OTHER, 92, false);
    let plain = out.seated();
    assert_eq!(gate.sync, plain.sync, "the same window a fresh plain joiner is given");
}

// ── A server that is not a lending home host (D6, D13) ──────────────

/// A world on disk, `name`, holding a whole arch at `BUFFER` whose saved line names RIDER, saved by its owner.
fn saved_world_naming_the_rider(name: &str, book: &[Contact]) -> Cell {
    let mut h = super::plan_keep_save::fresh(name);
    let keystone = build_arch(&mut h.server.world, BUFFER);
    set_line(&mut h.server.world, keystone, RIDER, book);
    h.server.try_save().unwrap();
    keystone
}

/// A signed join by `secret` to an owning server (it ticks itself), through one tick; a seated join
/// installs its personal state as a real client does.
fn join_owned(hs: &mut HostedServer, secret: [u8; 32], binding: u8, via_gate: bool) -> (ChannelClientTransport, Outcome) {
    let client = hs.attach_test_remote_with_binding(Some([binding; 32]));
    send_signed_join_via(&client, secret, Some([binding; 32]), via_gate);
    hs.tick();
    let out = outcome(&client);
    if let Outcome::Seated(s) = &out {
        let initial = InitialPackets {
            accept: s.accept.clone(),
            sync: s.sync.clone().expect("the join's Sync1"),
            personal: s.personal.clone().expect("the join's Personal2"),
        };
        crate::hosted_server::tests::install_initial_personal(hs, &client, &initial, |hs| hs.tick());
    }
    (client, out)
}

/// Every packet 84 (the Gate ride) `client` was sent.
fn rides_told(client: &ChannelClientTransport) -> usize {
    let mut n = 0;
    while let Some(pkt) = client.try_recv_from_server() {
        if matches!(protocol::deserialize_header(&pkt), Some((PacketType::GateEntered, _))) {
            n += 1;
        }
    }
    n
}

/// Seat joiner `slot` of an owning server on a fresh cart at the start of the run-up into `BUFFER`, set it
/// off towards the arch (+z), and let the server roll it until it stops.
fn ride_the_run_up(hs: &mut HostedServer, slot: usize) {
    let start = (BUFFER.0, BUFFER.1, BUFFER.2 - 16);
    let id = crate::cart::spawn_cart(&mut hs.server.ecs, start);
    let server = &mut hs.server;
    server.players[slot].riding = Some(id);
    assert_eq!(crate::cart::dispatch_cart(&mut server.ecs, &mut server.world, start, Vec3::Z), Some(id));
    crate::riding::mount(&mut server.ecs, id, &mut server.players[slot].ride);
    for _ in 0..400 {
        hs.tick();
        if hs.server.ecs.get::<&crate::cart::CartData>(id).unwrap().speed <= 0.0 {
            break;
        }
    }
    assert_eq!(hs.server.ecs.get::<&crate::cart::CartData>(id).unwrap().cell, BUFFER, "the cart rolled the run-up to the arch");
}

/// D6, D13 (M1) — only a lending home host honours a line. A dedicated server (no host seat) and an owning
/// `--no-lend` host (a BRIDGE), each opening a saved world whose working arch names the rider and given a
/// book where the rider is Kin, refuse the rider's Gate join with the one sentence and seat nothing; a
/// plain join by the same rider is seated, and its ride over the run-up into that arch is told nothing
/// (no packet 84). The dedicated server's own world does keep the line (a working arch naming the rider,
/// the lamp's predicate true), so the refusal is the explicit check, not an empty book or a sleeping world.
#[test]
fn a_gate_join_to_a_dedicated_or_no_lend_server_is_refused() {
    let _g = WorldsRootGuard::new("gate-join-not-a-lending-host");
    let book = vec![contact(RIDER, Tier::Kin)];
    for (local_seats, name) in [(0usize, "gate-dedicated"), (1, "gate-no-lend")] {
        let keystone = saved_world_naming_the_rider(name, &book);
        let mut hs = HostedServer::start(local_seats, name.into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        assert!(!hs.lends_host_world(), "{name}: not a lending host");
        push(&mut hs, &book, known());
        if local_seats == 0 {
            assert_eq!(gates::working_arch(&hs.server.world).map(|(c, _)| c), Some(keystone), "{name}: the saved line is kept");
            assert_eq!(
                gates::line_for_rider(&hs.server.world, Some(&persona_of(RIDER)), hs.line_contacts_for_test()),
                Some(keystone),
                "{name}: the line names a current Kin contact"
            );
        }

        let (gate, out) = join_owned(&mut hs, RIDER, 0x71, true);
        let (reason, packet) = out.refused();
        assert_eq!(reason, gates::NO_LINE, "{name}: a Gate join is refused with the one sentence");
        assert_eq!(shown(&packet), gates::NO_LINE, "{name}: and the rider's client shows it");
        assert!(holds_persona(&hs, RIDER).iter().all(|&i| i < local_seats), "{name}: nobody is seated as the rider");
        assert_eq!(rides_told(&gate), 0, "{name}: no packet 84 to the refused join");

        let (plain, out) = join_owned(&mut hs, RIDER, 0x72, false);
        let slot = out.seated().slot();
        let _ = rides_told(&plain);
        ride_the_run_up(&mut hs, slot);
        for _ in 0..5 {
            hs.tick();
        }
        assert_eq!(rides_told(&plain), 0, "{name}: a ride into an arch here is told nothing");
        drop((gate, plain));
    }
}

/// A plain signed join to an owning server (it ticks itself), and every packet it is sent from then on.
struct Watcher {
    client: ChannelClientTransport,
    slot: usize,
    log: Vec<Vec<u8>>,
}

impl Watcher {
    fn join(hs: &mut HostedServer, secret: [u8; 32], binding: u8) -> Watcher {
        let client = hs.attach_test_remote_with_binding(Some([binding; 32]));
        send_signed_join_via(&client, secret, Some([binding; 32]), false);
        let mut w = Watcher { client, slot: usize::MAX, log: Vec::new() };
        watch(hs, &mut [&mut w], 1);
        let persona = persona_of(secret);
        w.slot = hs.server.players.iter().position(|p| p.verified_pubkey == Some(persona)).expect("joined, verified");
        w
    }

    /// Its GateState packets, in the order sent.
    fn gate_states(&self) -> Vec<crate::gates_wire::GateStatePacket> {
        self.log
            .iter()
            .filter_map(|pkt| match protocol::deserialize_header(pkt) {
                Some((PacketType::GateState, body)) => Some(protocol::safe_deserialize(body).expect("a GateState decodes")),
                _ => None,
            })
            .collect()
    }
}

fn watch(hs: &mut HostedServer, watchers: &mut [&mut Watcher], ticks: u32) {
    for _ in 0..ticks {
        hs.tick();
        for w in watchers.iter_mut() {
            while let Some(pkt) = w.client.try_recv_from_server() {
                w.log.push(pkt);
            }
        }
    }
}

/// R-F1-2 (D5, D6, D13) — a server that honours no line tells every viewer each saved line's lamp dark and
/// no line, in its first full snapshot and in the changed-only packets after it. A dedicated server whose
/// saved working arch names the rider (a current Kin contact, so a lending host would tell it `LitForYou`)
/// tells the rider and a second viewer, both standing under that arch, the arch with `Dark` and no line; a
/// second line set after they joined reaches them in a later packet, dark and no line too. An owning
/// `--no-lend` host (its world asleep, holding no line to honour) tells them nothing lit and no line either.
#[test]
fn a_server_that_honours_no_lines_shows_every_lamp_dark() {
    use crate::gates::Lamp;
    let _g = WorldsRootGuard::new("gate-join-honours-no-lines");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    let second_buffer = (BUFFER.0 - 10, BUFFER.1, BUFFER.2);
    for (local_seats, name) in [(0usize, "gate-dark-dedicated"), (1, "gate-dark-no-lend")] {
        let keystone = saved_world_naming_the_rider(name, &book);
        let mut hs = HostedServer::start(local_seats, name.into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        assert!(!hs.honours_lines(), "{name}: honours no line");
        push(&mut hs, &book, known());
        let dedicated = local_seats == 0;
        if dedicated {
            assert_eq!(
                gates::line_for_rider(&hs.server.world, Some(&persona_of(RIDER)), hs.line_contacts_for_test()),
                Some(keystone),
                "{name}: the world keeps a working line naming a current Kin contact"
            );
        }
        let mut rider = Watcher::join(&mut hs, RIDER, 0x81);
        let mut other = Watcher::join(&mut hs, OTHER, 0x82);
        for w in [&rider, &other] {
            hs.server.players[w.slot].player.pos = under_arch(BUFFER);
        }
        watch(&mut hs, &mut [&mut rider, &mut other], 30);
        if dedicated {
            let k2 = build_arch(&mut hs.server.world, second_buffer);
            set_line(&mut hs.server.world, k2, OTHER, &book);
            assert_eq!(hs.server.world.gates.lines().count(), 2, "{name}: two saved lines");
            let before = (rider.gate_states().len(), other.gate_states().len());
            watch(&mut hs, &mut [&mut rider, &mut other], 45);
            for (w, n) in [(&rider, before.0), (&other, before.1)] {
                let later: Vec<_> = w.gate_states().into_iter().skip(n).collect();
                assert!(
                    later.iter().any(|p| !p.full && p.arches.iter().any(|v| (v.x, v.y, v.z) == k2)),
                    "{name}: the line set after the join reaches slot {} in a changed-only packet",
                    w.slot
                );
            }
        }
        for w in [&rider, &other] {
            let states = w.gate_states();
            assert!(states.first().is_some_and(|p| p.full && p.seq == 1), "{name}: slot {} had its full snapshot", w.slot);
            for p in &states {
                for v in &p.arches {
                    assert_eq!(
                        (Lamp::from_wire(v.lamp), v.has_line),
                        (Lamp::Dark, false),
                        "{name}: slot {} is told every lamp dark and no line (seq {}, full {})",
                        w.slot,
                        p.seq,
                        p.full
                    );
                }
            }
            if dedicated {
                assert!(
                    states.iter().any(|p| p.arches.iter().any(|v| (v.x, v.y, v.z) == keystone)),
                    "{name}: slot {} holds the arch's column and is told of its line",
                    w.slot
                );
            }
            let mut told = crate::gates_wire::RemoteGates::default();
            states.into_iter().for_each(|p| told.receive(p));
            assert_eq!(told.at(keystone), (Lamp::Dark, false), "{name}: slot {} reads the arch dark, no line", w.slot);
        }
    }
}

// ── What other players are told of an arrival (S11b, S12a-01, R5) ───

/// The rider's row in the host's own book, under a pet name only the host chose.
const PET_MARKER: &str = "pet-name-marker-Hollyhock";

/// S11b (S12a-01, R5) — a lending host whose own book (the files its server reads: an install store on a
/// temporary root) calls the rider [`PET_MARKER`], and OTHER, a non-contact, already seated. The book is
/// pushed too, so a Gate join is honoured. Returns OTHER's client.
fn host_with_a_pet_name(tag: &str) -> (HostedServer, OwnedSimParts, ChannelClientTransport, Vec<Contact>, std::path::PathBuf) {
    let (mut hs, mut host) = start_lent(tag);
    let root = std::env::temp_dir().join(format!("axenstax-pet-name-{tag}-{:?}", std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&root);
    let stores = crate::persona_store::Stores::install_at(root.clone());
    let mirror = stores.contacts_mirror().expect("the install store has a mirror");
    std::fs::create_dir_all(mirror.parent().unwrap()).unwrap();
    let book = vec![Contact { display_name: Some(PET_MARKER.into()), ..contact(RIDER, Tier::Kin) }];
    crate::contacts::save_mirror(&mirror, &book).expect("write the host's book");
    assert_eq!(
        crate::contacts::load_book(&stores).iter().find(|c| c.pubkey == persona_of(RIDER)).and_then(|c| c.display_name.clone()).as_deref(),
        Some(PET_MARKER),
        "control: the server's book names the rider by the pet name"
    );
    hs.book_source = crate::persona_store::BookSource::Install(root.clone());
    push(&mut hs, &book, known());
    let (watcher, out) = join(&mut hs, &mut host, OTHER, 0x91, false);
    let _ = out.seated();
    for _ in 0..3 {
        host.lend_tick(&mut hs);
    }
    while watcher.try_recv_from_server().is_some() {}
    (hs, host, watcher, book, root)
}

/// What OTHER was told after the rider's join: every packet's bytes, and the names its `Joined` events carry.
fn told_after_join(hs: &mut HostedServer, host: &mut OwnedSimParts, watcher: &ChannelClientTransport) -> (Vec<Vec<u8>>, Vec<String>) {
    for _ in 0..5 {
        host.lend_tick(hs);
    }
    let mut packets = Vec::new();
    let mut joined = Vec::new();
    while let Some(pkt) = watcher.try_recv_from_server() {
        if let Some((PacketType::PlayerEvent, body)) = protocol::deserialize_header(&pkt)
            && let Ok(ev) = protocol::safe_deserialize::<protocol::PlayerEventPacket>(body)
            && let protocol::PlayerEventType::Joined { name, .. } = ev.event
        {
            joined.push(name);
        }
        packets.push(pkt.to_vec());
    }
    (packets, joined)
}

/// What a signed test join types for itself (`join_with_auth`), which the world tags with the npub suffix.
const TYPED_TAGGED: &str = "client-asserted-name-";

fn holds_marker(packets: &[Vec<u8>]) -> bool {
    packets.iter().any(|p| p.windows(PET_MARKER.len()).any(|w| w == PET_MARKER.as_bytes()))
}

/// S11b (S12a-01, R5) — a Gate arrival tells the other players no pet name: the host's book name for the
/// rider stays on the host's machine, and OTHER's `Joined` event names the rider by the name its client
/// typed, tagged (no signed handle was presented). No packet OTHER receives holds the pet name's bytes.
#[test]
fn a_gate_arrival_tells_others_no_pet_name() {
    let _g = WorldsRootGuard::new("gate-join-pet-name");
    let (mut hs, mut host, watcher, book, root) = host_with_a_pet_name("gate-pet-name");
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let (_rider, out) = join(&mut hs, &mut host, RIDER, 0x92, true);
    let seated = out.seated();
    assert!(seated.spawn().distance(under_arch(run_up(2))) < 1.0, "control: a Gate arrival, in its cart (S12c)");
    let (packets, joined) = told_after_join(&mut hs, &mut host, &watcher);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(joined.len(), 1, "OTHER is told of the arrival once: {joined:?}");
    assert!(!holds_marker(&packets), "no packet to another player holds the host's pet name: {joined:?}");
    assert!(joined[0].starts_with(TYPED_TAGGED), "the name the rider's client typed, tagged: {joined:?}");
}

/// S11b (S12a-01, R5) — the same for a plain contact join: the rider is in the host's book under a pet
/// name, and another player is told only the rider's own typed name, tagged.
#[test]
fn a_contact_join_tells_others_no_pet_name() {
    let _g = WorldsRootGuard::new("gate-join-pet-name-plain");
    let (mut hs, mut host, watcher, _book, root) = host_with_a_pet_name("plain-pet-name");
    let (_rider, out) = join(&mut hs, &mut host, RIDER, 0x93, false);
    let _ = out.seated();
    let (packets, joined) = told_after_join(&mut hs, &mut host, &watcher);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(joined.len(), 1, "OTHER is told of the join once: {joined:?}");
    assert!(!holds_marker(&packets), "no packet to another player holds the host's pet name: {joined:?}");
    assert!(joined[0].starts_with(TYPED_TAGGED), "the name the rider's client typed, tagged: {joined:?}");
}

// ── Admission on the host's current book (S11b, S12a-04) ────────────

/// S11b (S12a-04) — D6 asks the host's files again at the Gate join, not only the last push: the household
/// revokes the approval for the rider after the push (approvals switched on, nobody approved), with no push
/// since, and the Gate join is refused with the one sentence. The control: with the files as pushed, the
/// same rider is seated.
#[test]
fn a_gate_join_after_a_revoke_not_yet_pushed_is_refused() {
    let _g = WorldsRootGuard::new("gate-join-revoked");
    let (mut hs, mut host) = start_lent("gate-revoked");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);

    let revoked = crate::online_admission::Approvals::Needed { switch_on: true, approved: Vec::new() };
    let files = crate::gates_host::line_contacts(&book, &[], &revoked);
    assert!(!files.holds(&persona_of(RIDER)), "control: the household's files no longer count the rider");
    hs.set_line_reader_for_test(Box::new(move |_, _| files.clone()));
    assert!(hs.line_contacts_for_test().holds(&persona_of(RIDER)), "the last push still does");
    let (_c, out) = join(&mut hs, &mut host, RIDER, 0x94, true);
    assert_eq!(out.refused().0, gates::NO_LINE, "refused on the files as they are now");
    assert!(holds_persona(&hs, RIDER).is_empty(), "and not seated");

    push(&mut hs, &book, known());
    let (_c, out) = join(&mut hs, &mut host, RIDER, 0x95, true);
    let _ = out.seated();
}

// ── S12c: a cart on arrival (spec B §5.4) ───────────────────────────

/// Run-up cell `k` of the arch at [`BUFFER`] (its run-up goes along -z).
fn run_up(k: i32) -> Cell {
    (BUFFER.0, BUFFER.1, BUFFER.2 - k)
}

/// The cart joiner `i` rides on the server, and its data.
fn ridden_cart(hs: &HostedServer, host: &OwnedSimParts, i: usize) -> Option<(hecs::Entity, crate::cart::CartData)> {
    let e = hs.server.players[i].riding?;
    let cart = (*host.ecs.get::<&crate::cart::CartData>(e).ok()?).clone();
    Some((e, cart))
}

/// The `own_riding` of the latest StateUpdate the client was sent.
fn own_riding(client: &ChannelClientTransport) -> Option<Option<u32>> {
    let mut last = None;
    while let Some(pkt) = client.try_recv_from_server() {
        if let Some((PacketType::StateUpdate, body)) = protocol::deserialize_header(&pkt) {
            let s: protocol::StateUpdatePacket = protocol::safe_deserialize(body).unwrap();
            last = Some(s.own_riding);
        }
    }
    last
}

/// S12c (spec B §5.4) — a seated Gate join arrives in a fresh cart the authority spawns on the run-up two
/// cells out from the buffer, seated in it, rolling AWAY from the arch at cart speed; its client hears it
/// rides that cart (`own_riding`), and the spawn protection is the existing one.
#[test]
fn an_arrival_rides_out_of_the_arch_in_a_cart() {
    let _g = WorldsRootGuard::new("gate-join-cart");
    let (mut hs, mut host) = start_lent("gate-cart");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let carts_before = host.ecs.query::<&crate::cart::CartData>().iter().count();

    let (c, out) = join(&mut hs, &mut host, RIDER, 91, true);
    let seated = out.seated();
    let i = seated.slot();
    let (e, cart) = ridden_cart(&hs, &host, i).expect("the joiner rides a cart");
    assert_eq!(host.ecs.query::<&crate::cart::CartData>().iter().count(), carts_before + 1, "one fresh cart");
    let start = cart.cell;
    assert!(start == run_up(2) || start == run_up(3), "on the run-up two cells out (or one hop on): {start:?}");
    assert!(cart.speed > 0.0 && (cart.speed - crate::cart::CART_SPEED).abs() < 1e-6, "rolling at cart speed");
    let sp = &hs.server.players[i];
    assert!(seated.spawn().distance(under_arch(run_up(2))) < 1.0, "near run-up cell 2: {}", seated.spawn());
    assert!(sp.spawn_protection + 3 >= crate::spawn_protection::PROTECTION_TICKS, "the existing protection");

    for _ in 0..40 {
        host.lend_tick(&mut hs);
    }
    let (e2, cart) = ridden_cart(&hs, &host, i).expect("still seated after two seconds");
    assert_eq!(e, e2);
    let k = cart.cell.2;
    assert!(k < run_up(3).2, "rolled away from the arch: {:?}", cart.cell);
    let id = host.ecs.get::<&crate::entity::ProtocolId>(e).expect("broadcast with a wire id").0;
    assert_eq!(own_riding(&c), Some(Some(id)), "its client is told it rides that cart");

    // Rail polish (spec B §5.4) — it brakes on the lamp's cell, where the ride back starts, and the rider stays
    // seated there (an ordinary park would end the ride) until it hops off.
    for _ in 0..400 {
        host.lend_tick(&mut hs);
    }
    let (e3, cart) = ridden_cart(&hs, &host, i).expect("still seated, stopped by the lamp");
    assert_eq!((e3, cart.cell, cart.speed), (e, run_up(16), 0.0), "stopped on the lamp's cell, never past it");
    assert_eq!(own_riding(&c), Some(Some(id)), "its client is still told it rides");
    hs.server.players[i].seat_input.jump = true;
    host.lend_tick(&mut hs);
    hs.server.players[i].seat_input.jump = false;
    assert!(hs.server.players[i].riding.is_none(), "a jump gets the rider out");
    let body = hs.server.players[i].player.pos;
    assert!(crate::spawn_safety::can_stand_exactly(&host.world, &hs.server.registry, body), "on its feet by the lamp: {body}");
    assert!(host.ecs.get::<&crate::cart::HoldsRider>(e).is_err(), "the hold ends with the ride");
    host.lend_tick(&mut hs);
    assert_eq!(own_riding(&c), Some(None), "its client is told it is off");
}

/// Rail polish (spec B §5.4) — when a body cannot stand on the lamp's cell (no deck there), the arrival cart
/// brakes on the furthest run-up cell where one can, so the rider never gets out over a drop.
#[test]
fn an_arrival_brakes_where_the_rider_can_get_out() {
    let _g = WorldsRootGuard::new("gate-join-cart-brake");
    let (mut hs, mut host) = start_lent("gate-cart-brake");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    for k in 12..=16 {
        let (x, y, z) = run_up(k);
        host.world.set_block(x, y - 1, z, crate::block::AIR);
    }
    let (_c, out) = join(&mut hs, &mut host, RIDER, 93, true);
    let i = out.seated().slot();
    for _ in 0..400 {
        host.lend_tick(&mut hs);
    }
    let (_, cart) = ridden_cart(&hs, &host, i).expect("seated");
    assert_eq!((cart.cell, cart.speed), (run_up(11), 0.0), "stopped on the last run-up cell with a deck under it");
}

/// Rail polish (spec B §5.4) — `gates::arrival_ground` over an arch built in the air with no deck at all: on
/// ground under the run-up, never in the air over it; nothing when there is no ground within reach below.
#[test]
fn an_arrival_with_no_deck_lands_on_the_ground_below() {
    let mut world = World::new();
    let keystone = build_arch(&mut world, BUFFER);
    let (x, y, z) = BUFFER;
    for dz in -18..=2 {
        for dx in -2..=2 {
            world.set_block(x + dx, y - 1, z + dz, crate::block::AIR);
        }
    }
    let layout = gates::layout_of(&world, keystone).expect("still laid out: the deck is no part of the layout");
    fn stands(w: &World) -> impl Fn(Vec3) -> bool + '_ {
        move |at: Vec3| crate::spawn_safety::can_stand_exactly(w, crate::plan_wash::blocks(), at)
    }
    assert_eq!(gates::arrival_ground_in(&world, crate::plan_wash::blocks(), &layout), None, "no ground within reach: the caller keeps its own safe place");
    for dz in -10..=2 {
        for dx in -3..=3 {
            world.set_block(x + dx, y - 11, z + dz, crate::block::STONE);
        }
    }
    let at = gates::arrival_ground_in(&world, crate::plan_wash::blocks(), &layout).expect("ground below");
    assert_eq!(at, Vec3::new(x as f32 + 0.5, (y - 10) as f32, z as f32 + 0.5), "on the ground under the arch");
    assert!(gates::spawn_arrival_cart(&world, &mut hecs::World::new(), keystone, stands(&world)).is_none(), "and no cart over the drop");
}

/// Rail polish (spec B §5.4) — a platform of bottom slabs beside a run-up with no deck is ground too: the search
/// tries each cell's collision tops (half a cell up on a bottom slab), not only whole-cell heights.
#[test]
fn an_arrival_finds_a_slab_platform_beside_a_floating_run_up() {
    let mut world = World::new();
    let keystone = build_arch(&mut world, BUFFER);
    let (x, y, z) = BUFFER;
    for dz in -18..=2 {
        for dx in -2..=2 {
            world.set_block(x + dx, y - 1, z + dz, crate::block::AIR);
        }
    }
    for dz in -8..=-2 {
        for dx in [-2, 2] {
            world.set_block(x + dx, y - 1, z + dz, crate::block::STONE_SLAB);
        }
    }
    let layout = gates::layout_of(&world, keystone).expect("laid out");
    let at = gates::arrival_ground_in(&world, crate::plan_wash::blocks(), &layout).expect("the slab platform holds a body");
    assert_eq!(at.y, y as f32 - 0.5, "on the slabs' tops, half a cell below the run-up's level: {at:?}");
    assert!([x - 2, x + 2].contains(&(at.x.floor() as i32)), "beside the run-up: {at:?}");
    assert!(crate::spawn_safety::can_stand_exactly(&world, crate::plan_wash::blocks(), at));
}

/// Rail polish — the arrival cart brakes on the lamp's cell, else the furthest run-up cell the caller accepts,
/// else where it starts.
#[test]
fn the_arrival_stop_is_the_furthest_good_cell() {
    let mut world = World::new();
    let keystone = build_arch(&mut world, BUFFER);
    let layout = gates::layout_of(&world, keystone).unwrap();
    assert_eq!(gates::arrival_stop_cell(&layout, |_| true), run_up(16), "the lamp's cell");
    assert_eq!(gates::arrival_stop_cell(&layout, |c| c.2 > run_up(9).2), run_up(8));
    assert_eq!(gates::arrival_stop_cell(&layout, |_| false), run_up(gates::ARRIVAL_RUN_UP_CELL), "where it starts");
}

/// S12c — the arrival falls back to the buffer when the cart cannot go out (a cart already stands on the
/// cell two out), and nothing new is spawned.
#[test]
fn an_arrival_with_the_cart_cell_taken_stands_at_the_buffer() {
    let _g = WorldsRootGuard::new("gate-join-cart-taken");
    let (mut hs, mut host) = start_lent("gate-cart-taken");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    crate::cart::spawn_cart(&mut host.ecs, run_up(2));
    let carts_before = host.ecs.query::<&crate::cart::CartData>().iter().count();
    let (_c, out) = join(&mut hs, &mut host, RIDER, 92, true);
    let seated = out.seated();
    let sp = &hs.server.players[seated.slot()];
    assert!(sp.riding.is_none(), "not seated");
    assert_eq!(sp.player.pos, under_arch(BUFFER), "stands on the buffer");
    assert_eq!(host.ecs.query::<&crate::cart::CartData>().iter().count(), carts_before, "no cart spawned");
}

/// Fix round 1 (review major) — a Gate join refused after the gate check (here at the handshake's last
/// refusal before `JoinAccept`) leaves no arrival cart in the host's world: the cart is placed only once
/// nothing can refuse the join.
#[test]
fn a_gate_join_refused_before_its_accept_leaves_no_cart() {
    let _g = WorldsRootGuard::new("gate-join-cart-refused");
    let (mut hs, mut host) = start_lent("gate-cart-refused");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let carts_before = host.ecs.query::<&crate::cart::CartData>().iter().count();
    crate::hosted_server::gate_join::REFUSE_BEFORE_ACCEPT.with(|r| r.set(true));
    let (_c, out) = join(&mut hs, &mut host, RIDER, 93, true);
    assert!(matches!(out, Outcome::Refused { .. }), "the join is refused");
    host.lend_tick(&mut hs);
    assert_eq!(host.ecs.query::<&crate::cart::CartData>().iter().count(), carts_before, "no cart left behind");
    // Control: the same join, not refused, rides out in one.
    let (_c, out) = join(&mut hs, &mut host, RIDER, 94, true);
    assert!(hs.server.players[out.seated().slot()].riding.is_some(), "control: seated in a cart");
}

// ── S12d: joiners ride out ──────────────────────────────────────────

/// A third persona: the host of the world a joiner rides on out of.
const FROM: [u8; 32] = [0x5C; 32];

/// A signed join by `secret` over a bound transport, `via_gate` and saying it came from `from`'s world,
/// through one lent tick (as [`join`]).
fn join_from(
    hs: &mut HostedServer,
    host: &mut OwnedSimParts,
    secret: [u8; 32],
    binding: u8,
    from: Option<[u8; 32]>,
) -> (ChannelClientTransport, Outcome) {
    let client = hs.attach_test_remote_with_binding(Some([binding; 32]));
    crate::hosted_server::tests::send_signed_join_from(&client, secret, Some([binding; 32]), true, from);
    host.lend_tick(hs);
    let out = outcome(&client);
    (client, out)
}

/// S12d (spec B §5.3) — a joiner riding on out of host FROM's world is seated at the far host when one of its
/// working arches names FROM and FROM is on its current line list, whoever the joiner is (the door let them
/// in); the arrival rides out of THAT arch in a cart. The arch naming the rider itself is not needed.
#[test]
fn a_rider_from_a_named_world_is_seated_at_that_arch() {
    let _g = WorldsRootGuard::new("gate-join-from-named");
    let (mut hs, mut host) = start_lent("gate-from-named");
    let book = vec![contact(RIDER, Tier::Kin), contact(FROM, Tier::Kith)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, FROM, &book);

    let (_c, out) = join_from(&mut hs, &mut host, RIDER, 81, Some(persona_of(FROM)));
    let seated = out.seated();
    assert!(seated.spawn().distance(under_arch(run_up(2))) < 1.0, "in the cart on the arch naming FROM: {}", seated.spawn());
    let (_, cart) = ridden_cart(&hs, &host, seated.slot()).expect("seated in the arrival cart");
    assert!(cart.cell == run_up(2) || cart.cell == run_up(3), "on that arch's run-up: {:?}", cart.cell);
    assert_eq!(gates::line_for_rider(&host.world, Some(&persona_of(FROM)), hs.line_contacts_for_test()), Some(keystone));
}

/// S12d — a ride on is refused with the one sentence when no working arch names the world it says it came
/// from, when that host is no longer on the line list, and when it names the rider itself (today's rule: here
/// the line names FROM, not the rider). A guest never rides on.
#[test]
fn a_rider_from_a_world_no_arch_names_is_refused() {
    let _g = WorldsRootGuard::new("gate-join-from-refused");
    let (mut hs, mut host) = start_lent("gate-from-refused");
    let book = vec![contact(RIDER, Tier::Kin), contact(FROM, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, FROM, &book);

    let (_c, out) = join_from(&mut hs, &mut host, RIDER, 82, Some(persona_of(OTHER)));
    assert_eq!(out.refused().0, gates::NO_LINE, "no arch names OTHER");
    let (_c, out) = join_from(&mut hs, &mut host, RIDER, 83, Some(persona_of(RIDER)));
    assert_eq!(out.refused().0, gates::NO_LINE, "from itself: today's rule, and no arch names the rider");
    assert!(holds_persona(&hs, RIDER).is_empty(), "nothing seated");

    // FROM dropped from the host's book: the line still names FROM, but FROM is not on the line list now.
    push(&mut hs, &[contact(RIDER, Tier::Kin), contact(FROM, Tier::Ken)], known());
    let (_c, out) = join_from(&mut hs, &mut host, RIDER, 84, Some(persona_of(FROM)));
    assert_eq!(out.refused().0, gates::NO_LINE, "FROM is no longer a current contact");

    // Control: back on the list, seated.
    push(&mut hs, &book, known());
    let (_c, out) = join_from(&mut hs, &mut host, RIDER, 85, Some(persona_of(FROM)));
    let _ = out.seated();
}

/// S12d — a dedicated server and a `--no-lend` host honour no line: a ride on, from a world their saved
/// working arch names, is refused with the one sentence.
#[test]
fn a_ride_on_to_a_dedicated_server_is_refused() {
    let _g = WorldsRootGuard::new("gate-join-from-dedicated");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    let name = "gate-from-dedicated";
    saved_world_naming_the_rider(name, &book);
    let mut hs = HostedServer::start(0, name.into(), 42, 0, RemoteTransport::WebSocket { port: 0 }).unwrap();
    push(&mut hs, &book, known());
    let client = hs.attach_test_remote_with_binding(Some([86; 32]));
    crate::hosted_server::tests::send_signed_join_from(&client, OTHER, Some([86; 32]), true, Some(persona_of(RIDER)));
    hs.tick();
    assert_eq!(outcome(&client).refused().0, gates::NO_LINE);
}

/// S12d (protocol 118) — every packet 83 of a connection carries its one random salt, two connections carry
/// different ones, and each line's view carries `dest_tag(salt, the persona it names)`: matched by a client
/// that holds that persona, by nobody else; the lamp and line bit are as before.
#[test]
fn the_lines_carry_a_tag_under_the_connections_salt() {
    let _g = WorldsRootGuard::new("gate-join-tags");
    let (mut hs, mut host) = start_lent("gate-tags");
    let book = vec![contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin), contact(FROM, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    let column = (keystone.0.div_euclid(16), keystone.2.div_euclid(16));
    let mut clients = Vec::new();
    for (secret, binding) in [(RIDER, 87u8), (OTHER, 88)] {
        let (c, out) = join(&mut hs, &mut host, secret, binding, false);
        hs.hold_column_for_test(out.seated().slot(), column);
        clients.push(c);
    }
    // The line is set once both are seated, so it reaches them as a change on the beat.
    set_line(&mut host.world, keystone, FROM, &book);
    for _ in 0..25 {
        host.lend_tick(&mut hs);
    }
    let mut seen = Vec::new();
    for c in &clients {
        let mut salts = Vec::new();
        let mut tag = None;
        while let Some(pkt) = c.try_recv_from_server() {
            if let Some((PacketType::GateState, body)) = protocol::deserialize_header(&pkt) {
                let p = protocol::safe_deserialize::<crate::gates_wire::GateStatePacket>(body).unwrap();
                salts.push(p.salt);
                if let Some(v) = p.arches.iter().find(|v| v.cell() == keystone) {
                    assert_eq!(gates::Lamp::from_wire(v.lamp), gates::Lamp::Lit, "a line not naming them");
                    tag = Some(v.dest_tag);
                }
            }
        }
        assert!(!salts.is_empty(), "told of the lines");
        assert!(salts.iter().all(|s| *s == salts[0]), "one salt per connection");
        let (salt, tag) = (salts[0], tag.expect("told of the arch"));
        assert_eq!(tag, crate::gates_wire::dest_tag(&salt, &persona_of(FROM)));
        assert_eq!(crate::gates_wire::match_tag(&salt, &tag, &[persona_of(OTHER), persona_of(FROM)]), Some(persona_of(FROM)));
        assert_eq!(crate::gates_wire::match_tag(&salt, &tag, &[persona_of(OTHER)]), None);
        seen.push(salt);
    }
    assert_ne!(seen[0], seen[1], "each connection its own salt");
}

// ── S12e: arrival carts do not pile up ──────────────────────────────

/// The carts in `host`'s world.
fn carts(host: &OwnedSimParts) -> usize {
    host.ecs.query::<&crate::cart::CartData>().iter().count()
}

/// Joiner `i` gets off its cart on the server, as a hop off does.
fn hop_off(hs: &mut HostedServer, host: &mut OwnedSimParts, i: usize) {
    let sp = &mut hs.server.players[i];
    if let Some(cart) = sp.riding.take() {
        crate::riding::unmount(&mut host.ecs, cart, &mut sp.ride);
    }
}

/// S12e (spec B §5.4) — one arrival after another reuses the arrival cart left on the run-up instead of
/// stacking a fresh one each time: the second arrival rides the same cart, and the world holds one.
#[test]
fn a_second_arrival_reuses_the_arrival_cart() {
    let _g = WorldsRootGuard::new("gate-join-cart-reuse");
    let (mut hs, mut host) = start_lent("gate-cart-reuse");
    let book = vec![contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, BUFFER);
    set_line(&mut host.world, keystone, RIDER, &book);
    let before = carts(&host);

    let (_c, out) = join(&mut hs, &mut host, RIDER, 71, true);
    let first = out.seated().slot();
    let (cart, _) = ridden_cart(&hs, &host, first).expect("arrives in a cart");
    hop_off(&mut hs, &mut host, first);
    for _ in 0..300 {
        host.lend_tick(&mut hs);
    }
    let parked = (*host.ecs.get::<&crate::cart::CartData>(cart).unwrap()).clone();
    assert_eq!(parked.speed, 0.0, "the empty arrival cart parked at the run-up's end: {:?}", parked.cell);

    let (_c2, out) = join(&mut hs, &mut host, RIDER, 72, true);
    let second = out.seated().slot();
    let (again, data) = ridden_cart(&hs, &host, second).expect("the second arrival rides a cart");
    assert_eq!(again, cart, "the same cart, sent back to the arch for the arrival");
    assert!(data.cell == run_up(2) || data.cell == run_up(3), "two cells out, rolling away: {:?}", data.cell);
    assert!(data.speed > 0.0);
    assert_eq!(carts(&host), before + 1, "no pile: one arrival cart in the world");
}

/// S12e — the arrival takes the empty cart a crossing left parked on the buffer (it rode through and stayed
/// behind), but never a cart someone rides, a cart carrying anything, or a cart someone placed on the run-up.
#[test]
fn an_arrival_takes_only_an_empty_cart_left_by_a_crossing() {
    let _g = WorldsRootGuard::new("gate-cart-which");
    let mut world = World::new();
    let keystone = build_arch(&mut world, BUFFER);
    let mut ecs = hecs::World::new();
    let stands = |_: Vec3| true;

    // Someone's own cart, parked mid run-up: never taken, a fresh one comes.
    let placed = crate::cart::spawn_cart(&mut ecs, run_up(8));
    // A cart with cargo on the buffer: never taken.
    let laden = crate::cart::spawn_cart(&mut ecs, BUFFER);
    ecs.get::<&mut crate::cart::CartData>(laden).unwrap().cargo.slots[0] =
        Some(crate::item::ItemStack::new_block(crate::block::STONE, 3));
    let fresh = gates::spawn_arrival_cart(&world, &mut ecs, keystone, stands).expect("a fresh cart");
    assert!(fresh != placed && fresh != laden);
    assert_eq!(ecs.query::<&crate::cart::CartData>().iter().count(), 3);
    assert_eq!(ecs.get::<&crate::cart::CartData>(placed).unwrap().cell, run_up(8), "the placed cart is not moved");
    assert_eq!(ecs.get::<&crate::cart::CartData>(laden).unwrap().cell, BUFFER, "the laden cart is not moved");

    // The fresh cart, now ridden and parked on the buffer: not taken while someone rides it.
    ecs.get::<&mut crate::cart::CartData>(fresh).unwrap().cell = BUFFER;
    ecs.get::<&mut crate::cart::CartData>(fresh).unwrap().speed = 0.0;
    let mut ride = crate::riding::RideState::default();
    crate::riding::mount(&mut ecs, fresh, &mut ride);
    let other = gates::spawn_arrival_cart(&world, &mut ecs, keystone, stands).expect("another cart");
    assert_ne!(other, fresh, "a ridden cart is never taken");
    crate::riding::unmount(&mut ecs, fresh, &mut ride);
    let _ = ecs.despawn(other);

    // Review major 1 — someone's own cart placed on the buffer (it never rolled in): not taken.
    let _ = ecs.despawn(fresh);
    let on_buffer = crate::cart::spawn_cart(&mut ecs, BUFFER);
    let other = gates::spawn_arrival_cart(&world, &mut ecs, keystone, stands).expect("another cart");
    assert_ne!(other, on_buffer, "a cart placed on the buffer is never taken");
    assert_eq!(ecs.get::<&crate::cart::CartData>(on_buffer).unwrap().cell, BUFFER, "and not moved");
    let _ = ecs.despawn(other);
    let _ = ecs.despawn(on_buffer);

    // An empty, unridden cart a crossing left on the buffer (no mark: the world was saved and reopened). Review
    // major 2: saved on the hop into the buffer, so still with its speed; it rolled in from the run-up.
    let left = crate::cart::spawn_cart_from(
        &mut ecs,
        crate::cart::CartData { cell: BUFFER, came_from: Some(run_up(1)), speed: crate::cart::CART_SPEED, ..Default::default() },
    );
    let n = ecs.query::<&crate::cart::CartData>().iter().count();
    let taken = gates::spawn_arrival_cart(&world, &mut ecs, keystone, stands).expect("a cart");
    assert_eq!(taken, left, "the cart a crossing left on the buffer is taken, rolling or parked");
    assert_eq!(ecs.query::<&crate::cart::CartData>().iter().count(), n, "nothing new spawned");
    let data = (*ecs.get::<&crate::cart::CartData>(taken).unwrap()).clone();
    assert_eq!(data.cell, run_up(2));
    assert_eq!(data.came_from, Some(run_up(1)));
    assert!(data.speed > 0.0);
}
