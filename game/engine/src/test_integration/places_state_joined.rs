//! Tier 3 S1 step 5a — packet 80, `PlaceState`, and what a joined client does with it
//! (T §11.3): a real `HostedServer` and a real `RemoteClient` over the channel transport for the
//! authority's half (the snapshot, changes, `gone`, what a view carries, the lend window), a bare
//! channel pair for the client's map rule fed packets out of order, and the keyless client rule
//! (T §3.1) with the authority's refusal behind it. The Strict half of the keyless rule is
//! `hosted_server/c3d_places_tests.rs`.

use super::places_joined::{cell_beside, edit, founded_by_the_host, key_of, rig, settle, wire};
use super::push_joiner::Joiner;
use crate::authorship::AuthorKey;
use crate::block;
use crate::hosted_server::HostedServer;
use crate::places::state::{Member, PlaceKey, PlaceKind, Rung, RungState};
use crate::places_wire::{PlaceGone, PlaceStatePacket, PlaceView, NO_TURNING};
use crate::protocol::{self, PacketType};
use crate::remote_client::{build_join_request_guest, RemoteClient};
use crate::save::WorldsRootGuard;
use crate::transport::{channel_pair, ChannelServerTransport, ServerTransport};

/// Both joiners acknowledge, the server ticks, both take in: `n` ticks.
fn run(hs: &mut HostedServer, joiners: &mut [&mut Joiner], n: u32) {
    for _ in 0..n {
        for j in joiners.iter_mut() {
            j.ack();
        }
        hs.tick();
        for j in joiners.iter_mut() {
            j.take_in();
        }
    }
}

fn live(j: &Joiner, key: PlaceKey) -> Option<(u32, PlaceView)> {
    j.rc.remote_places().view(key).map(|(inc, v)| (inc, *v))
}

// ── The authority's half ─────────────────────────────────────────────

#[test]
fn place_state_sends_a_full_snapshot_on_join_and_gone_when_a_place_is_forgotten() {
    let (_g, mut hs, mut a, slot_a) = rig("snap", true);
    let cell = cell_beside(&hs, slot_a, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let incarnation = hs.server.world.places.places[&key].incarnation;

    // A second joiner: its connection's first PlaceState is the full snapshot, with the place in it.
    let mut b = Joiner::join(&mut hs, 2, false);
    settle(&mut b, &mut hs);
    let slot_b = b.slot;
    run(&mut hs, &mut [&mut a, &mut b], 25);
    let (inc, v) = live(&b, key).expect("the place is in B's snapshot");
    assert_eq!(hs.place_sent_for_test(slot_b).last_seq(), 1, "one delivery so far: the snapshot, with the place in it");
    assert_eq!((inc, v.incarnation, v.hearth_y, v.you_are_member), (incarnation, incarnation, cell.1 as i16, false));
    assert!(!b.rc.remote_places().is_waiting(), "B took its snapshot");
    assert_eq!(b.rc.remote_places().floor(), 1, "the snapshot is the first packet of the connection");
    // A was already in: it was told as a change, after its own (empty) snapshot, under its own seq.
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation));
    assert_eq!(a.rc.remote_places().floor(), 1);
    assert!(hs.place_sent_for_test(slot_a).last_seq() >= 2, "a change is another delivery");

    // Forgotten: both are told `gone` once, under the incarnation they were told.
    hs.server.world.places.places.remove(&key);
    run(&mut hs, &mut [&mut a, &mut b], 30);
    for (who, j, slot) in [("A", &a, slot_a), ("B", &b, slot_b)] {
        assert_eq!(live(j, key), None, "{who}: the place stops answering");
        let (inc, seq) = j.rc.remote_places().tombstone(key).unwrap_or_else(|| panic!("{who}: a tombstone"));
        assert_eq!(inc, incarnation, "{who}: under the told incarnation");
        assert_eq!(seq, hs.place_sent_for_test(slot).last_seq(), "{who}: it was the last delivery, and sent once");
    }
    assert_eq!(hs.place_sent_for_test(slot_a).told_len(), 0);
}

#[test]
fn a_place_founded_again_at_the_same_key_replaces_the_old_one_on_the_joiner() {
    let (_g, mut hs, mut a, slot) = rig("again", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let first = hs.server.world.places.places[&key].incarnation;
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(first));
    // Forgotten, then founded again at the same key: a new, larger incarnation.
    hs.server.world.places.places.remove(&key);
    run(&mut hs, &mut [&mut a], 30);
    assert!(a.rc.remote_places().tombstone(key).is_some());
    hs.server.world.set_block(cell.0, cell.1, cell.2, block::AIR);
    founded_by_the_host(&mut hs, cell);
    let second = hs.server.world.places.places[&key].incarnation;
    assert!(second > first, "a new incarnation");
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(second), "the joiner shows the new one");
    assert_eq!(a.rc.remote_places().tombstone(key), None, "and holds no tombstone for the key");

    // The map rule alone, fed a delayed view of the old incarnation (a bare pair, packets by hand).
    let (srv, mut rc) = bare_client();
    send(&srv, 1, true, vec![view(key, 1, 1)], vec![]);
    send(&srv, 2, false, vec![], vec![gone(key, 1)]);
    send(&srv, 3, false, vec![view(key, 2, 2)], vec![]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((2, 2)));
    send(&srv, 2, false, vec![view(key, 1, 7)], vec![]); // delayed, lower seq
    send(&srv, 9, false, vec![view(key, 1, 8)], vec![]); // even a higher seq: a lower incarnation loses
    send(&srv, 9, false, vec![], vec![gone(key, 1)]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((2, 2)), "the old incarnation never replaces the new one");
}

#[test]
fn leaving_and_reentering_a_place_with_no_change_shows_it_again() {
    // The authority: a removed Place is `gone`, and restored (the same incarnation) it is told afresh.
    let (_g, mut hs, mut a, slot) = rig("reenter", true);
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    let incarnation = hs.server.world.places.places[&key].incarnation;
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation));
    super::places::break_hearth(&mut hs.server.world, (cell.0, cell.1, cell.2), Some(&AuthorKey::Local(0)), false).expect("the founder breaks it");
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(a.rc.remote_places().tombstone(key).map(|(i, _)| i), Some(incarnation), "gone while removed");
    super::places::place_hearth(&mut hs.server.world, cell, &AuthorKey::Local(0)).expect("restored");
    assert_eq!(hs.server.world.places.places[&key].incarnation, incarnation, "the same incarnation");
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(live(&a, key).map(|(i, _)| i), Some(incarnation), "shown again, with nothing else changed");
    assert_eq!(a.rc.remote_places().tombstone(key), None);

    // The map rule alone: a gone, then the same incarnation at a higher seq, then a delayed copy of the gone.
    let (srv, mut rc) = bare_client();
    send(&srv, 1, true, vec![view(key, 1, 1)], vec![]);
    send(&srv, 2, false, vec![], vec![gone(key, 1)]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), None, "gone: a tombstone");
    send(&srv, 3, false, vec![view(key, 1, 1)], vec![]);
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((1, 1)), "shown again");
    send(&srv, 2, false, vec![], vec![gone(key, 1)]); // the delayed copy
    rc.poll();
    assert_eq!(stage_of(&rc, key), Some((1, 1)), "a delayed copy of the gone is ignored");
}

#[test]
fn a_place_view_carries_a_stage_and_bits_and_nothing_that_names_anyone() {
    use super::joiner_authority::{join_guest_accept, start_open_server};
    let _g = WorldsRootGuard::new("places-state-view");
    let mut hs = start_open_server("places-state-view");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hs.server.world.pace = 2;
    let (client, slot, _) = join_guest_accept(&mut hs, "Visitor");
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let key = founded_by_the_host(&mut hs, cell);
    {
        let p = hs.server.world.places.places.get_mut(&key).unwrap();
        p.members.insert(
            AuthorKey::Npub("npub1secretmemberxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".into()),
            Member { joined_seq: 1, joined_lived_day: 0, last_name: "Secret Name".into() },
        );
        p.life_known = true;
        p.life = 900;
        p.rungs[Rung::Food.index()] = RungState { progress: 1_000_000_000, plentiful: true };
        p.rungs[Rung::Wood.index()] = RungState { progress: 1_000_000_000, plentiful: true };
        p.rungs[Rung::Stone.index()] = RungState { progress: 1_000_000_000, plentiful: true };
        p.rungs[Rung::Iron.index()] = RungState { progress: 700_123_456, plentiful: false };
    }
    let mut seen: Vec<(PlaceStatePacket, Vec<u8>)> = Vec::new();
    take(&mut hs, &client, &mut seen, 30);
    let (packet, _) = seen.iter().rev().find(|(p, _)| p.places.iter().any(|v| v.key() == key)).expect("the place was sent");
    let v = *packet.places.iter().find(|v| v.key() == key).unwrap();
    // Stage, aliveness, bits, the free classes, safety and the Turning rung's one step.
    let place = &hs.server.world.places.places[&key];
    assert_eq!((v.stage, v.alive, v.plentiful, v.free), (2, true, 0b0111, 0b0011), "Hamlet, alive, Food+Wood+Stone, Wood+Stone free");
    assert_eq!((v.safe, v.fed, v.turning, v.step), (true, true, Rung::Iron.index() as u8, 1));
    assert_eq!(v, crate::places_wire::view_of(place, false), "the very view the table gives");
    // Nothing that names anyone: not a name, not a key, not a progress value, in any byte.
    for (_, payload) in &seen {
        let text = String::from_utf8_lossy(payload);
        assert!(!text.contains("Secret") && !text.contains("npub1") && !text.contains("Local"), "a name or key on the wire");
        assert!(!payload.windows(4).any(|w| w == 700_123_456u32.to_le_bytes()), "a progress value on the wire");
    }

    // The step is 0 to 3 for the Turning rung, whatever its progress, never the progress itself. (Creative
    // pauses the Places system, so the progress set here stays put; a view carries the same either way.)
    hs.server.set_play_mode(crate::play_mode::PlayMode::Creative);
    for (progress, want) in [(500_000_000u32, 0u8), (624_999_999, 0), (625_000_000, 1), (750_000_000, 2), (875_000_000, 3), (999_999_999, 3)] {
        hs.server.world.places.places.get_mut(&key).unwrap().rungs[Rung::Iron.index()] = RungState { progress, plentiful: false };
        take(&mut hs, &client, &mut seen, 220);
        let last = seen.iter().rev().flat_map(|(p, _)| p.places.iter()).find(|v| v.key() == key).copied().expect("a view");
        assert_eq!((last.turning, last.step), (Rung::Iron.index() as u8, want), "progress {progress}");
    }
    hs.server.world.places.places.get_mut(&key).unwrap().rungs[Rung::Iron.index()] = RungState { progress: 100, plentiful: false };
    take(&mut hs, &client, &mut seen, 220);
    let last = seen.iter().rev().flat_map(|(p, _)| p.places.iter()).find(|v| v.key() == key).copied().unwrap();
    assert_eq!((last.turning, last.step), (NO_TURNING, 0), "no rung Turning: step 0");
}

/// Tick the server `n` times, collecting each PlaceState packet (decoded, and its raw payload).
fn take(hs: &mut HostedServer, client: &crate::transport::ChannelClientTransport, seen: &mut Vec<(PlaceStatePacket, Vec<u8>)>, n: u32) {
    use crate::transport::ClientTransport;
    for _ in 0..n {
        hs.tick();
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((PacketType::PlaceState, payload)) = protocol::deserialize_header(&pkt)
                && let Ok(p) = protocol::safe_deserialize::<PlaceStatePacket>(payload)
            {
                seen.push((p, payload.to_vec()));
            }
        }
    }
}

// ── The client's map rule, fed by hand ───────────────────────────────

fn bare_client() -> (ChannelServerTransport, RemoteClient) {
    let (srv, client) = channel_pair();
    let rc = RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
    (srv, rc)
}

fn view(key: PlaceKey, incarnation: u32, stage: u8) -> PlaceView {
    PlaceView {
        cx: key.cx,
        cz: key.cz,
        incarnation,
        hearth_y: 70,
        stage,
        alive: true,
        plentiful: 0,
        free: 0,
        safe: false,
        fed: false,
        turning: NO_TURNING,
        step: 0,
        you_are_member: false,
    }
}

fn gone(key: PlaceKey, incarnation: u32) -> PlaceGone {
    PlaceGone { cx: key.cx, cz: key.cz, incarnation }
}

fn send(srv: &ChannelServerTransport, seq: u32, full: bool, places: Vec<PlaceView>, gone: Vec<PlaceGone>) {
    let packet = PlaceStatePacket { seq, full, places, gone };
    srv.send_to_client(&protocol::serialize_packet(PacketType::PlaceState, &packet));
}

/// The live view's (incarnation, stage), if there is one.
fn stage_of(rc: &RemoteClient, key: PlaceKey) -> Option<(u32, u8)> {
    rc.remote_places().view(key).map(|(inc, v)| (inc, v.stage))
}

#[test]
fn a_delayed_place_state_never_undoes_a_newer_one() {
    let k = PlaceKey::new(0, 0);
    let l = PlaceKey::new(20, 20);
    let (srv, mut rc) = bare_client();
    // A change (seq 2) arrives before the initial full snapshot (seq 1): held, then landed after it.
    send(&srv, 2, false, vec![view(k, 1, 2)], vec![]);
    rc.poll();
    assert!(rc.remote_places().is_waiting(), "waiting for the snapshot");
    assert_eq!((rc.remote_places().held_len(), stage_of(&rc, k)), (1, None), "held, applied to nothing");
    send(&srv, 1, true, vec![view(k, 1, 1), view(l, 1, 1)], vec![]);
    rc.poll();
    assert!(!rc.remote_places().is_waiting());
    assert_eq!(stage_of(&rc, k), Some((1, 2)), "the held change landed after the snapshot");
    assert_eq!(stage_of(&rc, l), Some((1, 1)));
    // Later changes, then a duplicate of the full snapshot: ignored whole, and nothing is dropped.
    send(&srv, 3, false, vec![view(l, 1, 3)], vec![]);
    rc.poll();
    send(&srv, 1, true, vec![view(k, 1, 1)], vec![]);
    rc.poll();
    assert_eq!(stage_of(&rc, k), Some((1, 2)), "the duplicate snapshot undoes nothing");
    assert_eq!(stage_of(&rc, l), Some((1, 3)), "and drops nothing");
    assert_eq!(rc.remote_places().floor(), 1);
    // A delayed older change for a key is ignored too.
    send(&srv, 2, false, vec![view(l, 1, 9)], vec![]);
    send(&srv, 2, false, vec![], vec![gone(k, 1)]);
    rc.poll();
    assert_eq!((stage_of(&rc, l), stage_of(&rc, k)), (Some((1, 3)), Some((1, 2))));
}

// ── The keyless client rule ──────────────────────────────────────────

#[test]
fn a_joiner_with_no_key_founds_no_place_but_sets_a_village_hearth() {
    use crate::places::hearth::TOAST_SIGN_IN;
    use crate::places::state::Place;
    use crate::places_client::keyless_hearth_refused;
    let (_g, mut hs, mut j, slot) = rig("keyless-rule", false);
    assert!(j.rc.is_keyless(), "its JoinRequest carried no auth_event");
    assert_eq!(TOAST_SIGN_IN, "Sign in to found a place.");
    let cell = cell_beside(&hs, slot, 2, 0, 0);
    let (x, z) = (cell.0, cell.2);
    run(&mut hs, &mut [&mut j], 30);
    // Outside every live Place it was told of: its client places nothing, takes nothing, shows the line.
    assert!(keyless_hearth_refused(j.rc.is_keyless(), hs.server.world.pace, j.rc.remote_places(), x, z));
    // A founding sent anyway is refused by the authority and undone.
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::AIR, "refused and undone");
    assert!(hs.server.world.places.places.is_empty(), "no Place");
    // A signed-in client of the same world is not held by it.
    assert!(!keyless_hearth_refused(false, hs.server.world.pace, j.rc.remote_places(), x, z));
    // A world with no pace: a Hearth is an ordinary block, keyless or not.
    assert!(!keyless_hearth_refused(true, 0, j.rc.remote_places(), x, z));

    // Inside a village Place it was told of: it places as anyone does, and its Hearth is the village's.
    let key = key_of(cell);
    hs.server.world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
    run(&mut hs, &mut [&mut j], 30);
    assert!(live(&j, key).is_some(), "told of the village");
    assert!(!keyless_hearth_refused(j.rc.is_keyless(), hs.server.world.pace, j.rc.remote_places(), x, z), "inside a live Place");
    wire(&mut j, &mut hs, edit(cell, block::HEARTH));
    assert_eq!(hs.server.world.get_block(cell.0, cell.1, cell.2), block::HEARTH);
    let p = &hs.server.world.places.places[&key];
    assert_eq!((p.kind, p.hearth), (PlaceKind::Village, Some(cell)), "the village's hearth");
    assert!(p.founder.is_none() && p.members.is_empty(), "no standing given");
    // The footprint is the whole 9 x 9: a column four away is inside, five away is not.
    assert!(!keyless_hearth_refused(true, 2, j.rc.remote_places(), x + 4 * 16, z));
    assert!(keyless_hearth_refused(true, 2, j.rc.remote_places(), x + 5 * 16, z));
}

// ── The lend window ──────────────────────────────────────────────────

#[test]
fn a_lent_worlds_place_state_reaches_its_joiner() {
    use super::lent_world::{join_guest_lent, start_lent};
    use crate::transport::ClientTransport;
    let _g = WorldsRootGuard::new("places-state-lent");
    let (mut hs, mut host) = start_lent("places-state");
    host.world.pace = 2;
    let (client, slot) = join_guest_lent(&mut hs, &mut host, "Visitor");
    // The place is the host's: its table is the lent world's, founded as the host's seat does.
    let cell = {
        let at = hs.server.players[slot].player.pos;
        (at.x.floor() as i32 + 2, at.y.floor() as i32, at.z.floor() as i32)
    };
    super::places::place_hearth(&mut host.world, cell, &AuthorKey::Local(0)).expect("the host's Hearth");
    let key = key_of(cell);
    let incarnation = host.world.places.places[&key].incarnation;
    let mut seen: Vec<PlaceStatePacket> = Vec::new();
    for _ in 0..40 {
        host.lend_tick(&mut hs);
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((PacketType::PlaceState, payload)) = protocol::deserialize_header(&pkt)
                && let Ok(p) = protocol::safe_deserialize::<PlaceStatePacket>(payload)
            {
                seen.push(p);
            }
        }
    }
    let told = seen.iter().flat_map(|p| p.places.iter()).find(|v| v.key() == key).expect("the lent world's place reached its joiner");
    assert_eq!((told.incarnation, told.hearth_y), (incarnation, cell.1 as i16));
    assert!(seen.windows(2).all(|w| w[1].seq == w[0].seq + 1), "consecutive seqs on one connection");
    // Forgotten on the host's table: `gone`, under the told incarnation.
    host.world.places.places.remove(&key);
    seen.clear();
    for _ in 0..40 {
        host.lend_tick(&mut hs);
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((PacketType::PlaceState, payload)) = protocol::deserialize_header(&pkt)
                && let Ok(p) = protocol::safe_deserialize::<PlaceStatePacket>(payload)
            {
                seen.push(p);
            }
        }
    }
    let gones: Vec<_> = seen.iter().flat_map(|p| p.gone.iter().copied()).collect();
    assert_eq!(gones, vec![gone(key, incarnation)], "one gone, once");
}
