//! Tier 3 S6b-1 (B5) — the joined client's read on rig D: a real `RemoteClient` reads a real host's plaque
//! through its receive arm, acks each chunk itself (the tap's acks are off), verifies the canonical copy and
//! writes nothing; its read is dropped at its own death, when its link is parked for a handover, and when
//! the connection ends.

use super::*;

/// The sign-in generation these reads are opened and framed under (the game's own is never read).
const GEN: u64 = 7;

/// Poll the client's read along until it is verified (or `ticks` run out).
fn read_through(hs: &mut HostedServer, a: &mut Reader, cell: (i32, i32, i32), ticks: u32) -> bool {
    assert!(a.j.rc.open_plan_read_at([cell.0, cell.1, cell.2], GEN));
    for _ in 0..ticks {
        run(hs, &mut [&mut *a], 1);
        if a.j.rc.plan_read().verified().is_some() {
            return true;
        }
    }
    false
}

#[test]
fn a_joined_client_reads_acks_and_verifies_the_copy_and_writes_nothing() {
    let (_g, mut hs, mut a, cell, kept) = setup("client-read", &typed_plan(BIG));
    a.client_acks_only();
    let canonical = crate::plan_copy::canonical_copy(&kept);
    let store = crate::plan_store::root_for_test();
    let files = |dir: &std::path::Path| std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0);
    let before = files(&store);
    assert!(read_through(&mut hs, &mut a, cell, 300), "the client's own acks carry the read to its end");
    let v = a.j.rc.plan_read().verified().unwrap();
    assert_eq!(v.body, canonical);
    assert_eq!(v.quote.marker, marker(&canonical));
    assert_eq!(hs.plan_offer(a.j.slot).map(|o| o.read_seq), Some(v.seq), "the host's offer is this read's");
    assert_eq!(files(&store), before, "a read writes nothing");
    assert!(crate::plan_store::resolve(marker(&canonical)).is_none(), "and stores nothing");
}

#[test]
fn the_seats_own_death_drops_its_read() {
    let (_g, mut hs, mut a, cell, _) = setup("client-death", &typed_plan(BIG));
    a.client_acks_only();
    assert!(a.j.rc.open_plan_read_at([cell.0, cell.1, cell.2], GEN));
    run(&mut hs, &mut [&mut a], 1);
    assert!(a.j.rc.plan_read().reading().is_some());
    let me = a.j.rc.player_index().unwrap();
    let ev = protocol::PlayerEventPacket { player_index: me, event: protocol::PlayerEventType::DiedOf { cause: protocol::WireDamageCause::Fall, kept_at_hearth: false }, window_event: 0 };
    hs.transports[a.j.slot].send_to_client(&protocol::serialize_packet(PacketType::PlayerEvent, &ev));
    a.j.take_in();
    assert!(a.j.rc.plan_read().reading().is_none(), "dropped at the seat's death");
    // Another player's death is not ours.
    assert!(a.j.rc.open_plan_read_at([cell.0, cell.1, cell.2], GEN));
    let ev = protocol::PlayerEventPacket { player_index: me + 1, event: protocol::PlayerEventType::DiedOf { cause: protocol::WireDamageCause::Fall, kept_at_hearth: false }, window_event: 0 };
    hs.transports[a.j.slot].send_to_client(&protocol::serialize_packet(PacketType::PlayerEvent, &ev));
    a.j.take_in();
    assert!(a.j.rc.plan_read().reading().is_some());
}

#[test]
fn a_link_parked_for_a_handover_drops_the_read() {
    let (_g, mut hs, mut a, cell, _) = setup("client-park", &typed_plan(BIG));
    let at = [cell.0, cell.1, cell.2];
    a.client_acks_only();
    assert!(a.j.rc.open_plan_read_at(at, GEN));
    a.j.rc.plan_read_frame_at(Some(at), GEN);
    assert!(a.j.rc.plan_read().reading().is_some(), "its window is open at its plaque");
    let _link = a.j.rc.park_transport();
    a.j.rc.plan_read_frame_at(Some(at), GEN);
    assert!(a.j.rc.plan_read().reading().is_none(), "a link parked for a handover drops it");
    assert!(!a.j.rc.open_plan_read_at(at, GEN), "and opens none");
    let _ = &mut hs;
}

#[test]
fn an_ended_connection_drops_the_read() {
    let (_g, _hs, mut a, cell, _) = setup("client-ended", &typed_plan(1));
    let at = [cell.0, cell.1, cell.2];
    assert!(a.j.rc.open_plan_read_at(at, GEN));
    a.j.rc.state = crate::remote_client::ConnectionState::Disconnected;
    a.j.rc.plan_read_frame_at(Some(at), GEN);
    assert!(a.j.rc.plan_read().reading().is_none(), "an ended connection drops it");
}
