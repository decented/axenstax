//! Phase B2a — the server pushes chunks to joiners (`chunk_push` on the
//! server, `chunk_intake` on the joiner; Spec 04 §4.1).
//!
//! These drive REAL joins through `HostedServer::tick` (channel transport, no
//! sockets) with a joiner built the way the game loop builds one: a
//! `RemoteClient`, a `World` it has generated nothing into, and a
//! `ChunkIntake` that applies the server's pushes in order with its block
//! changes and acknowledges them on its inputs.
//!
//! What they pin: an edit the joiner never saw reaches it inside a push; a
//! joiner whose generator differs from the host's gets every chunk in its
//! range; a tick never sends past the per-client budget and the credit
//! window; changes to chunks not yet sent never reach the joiner; the
//! sent-set dies with the connection; a lending host's push reads the host's
//! own world; a dropped column comes back afresh; and an outbox overflow is
//! healed by pushing the chunk again. From the B2a review: a chunk with heavy
//! side data never wedges the stream (HIGH-1); a hitch of more than ten
//! inputs in a tick still delivers their acks and drops (HIGH-2); a lowered
//! render distance never starts a push/drop churn (MEDIUM-1); columns go
//! whole, even as the body moves (LOW-3); and a spawn ring heavier than the
//! credit window still arrives before any acknowledgement (LOW-4).

use super::push_joiner::{
    assert_chunk_matches, columns_within, fill_with_signs, move_body, start_host, Joiner,
};
use crate::block;
use crate::chunk::CHUNK_SIZE;
use crate::hosted_server::HostedServer;
use crate::protocol::{self, BlockChange};
use crate::remote_client::build_join_request_guest;
use crate::state_outbox::CLIENT_TICK_BUDGET_BYTES;
use crate::transport::ClientTransport;
use crate::world::MAX_CHUNK_Y;

#[test]
fn a_host_edit_far_from_spawn_reaches_a_late_joiner() {
    let mut hs = start_host("far-edit");
    // Before anyone joins: the host builds five columns east of where a
    // joiner will stand — glass in the sky, a sign under it.
    let host = hs.server.players[0].player.pos;
    let (x, z) = (host.x.floor() as i32 + 3 + 5 * 16, host.z.floor() as i32);
    hs.server.world.set_block(x, 90, z, block::GLASS);
    hs.server.world.set_block(x, 89, z, block::OAK_PLANKS);
    let mut sign = crate::sign::SignData::new();
    sign.set_text("built before you came");
    hs.server.world.insert_sign((x, 89, z), sign);

    let mut j = Joiner::join(&mut hs, 6, false);
    j.settle(&mut hs);

    assert_eq!(j.world.get_block(x, 90, z), block::GLASS, "the far edit is in the joiner's world");
    assert_eq!(j.world.get_block(x, 89, z), block::OAK_PLANKS);
    assert_eq!(
        j.world.sign_at((x, 89, z)).map(|s| s.text.as_str()),
        Some("built before you came"),
        "with the sign's text"
    );
    let me = j.column(&hs);
    for col in columns_within(me, 6) {
        assert!(j.intake.column_complete(col), "column {col:?} pushed whole");
    }
    // …and a later edit there reaches it as a plain change.
    hs.server.world.set_block(x, 91, z, block::STONE);
    hs.server.pending_block_changes.push(BlockChange::with_meta(x, 91, z, block::STONE, 0));
    hs.tick();
    j.take_in();
    assert_eq!(j.world.get_block(x, 91, z), block::STONE);
}

#[test]
fn a_joiner_with_another_generator_gets_every_chunk_in_range_and_nothing_beyond() {
    let mut hs = start_host("mismatch");
    let mut j = Joiner::join(&mut hs, 3, true);
    assert!(hs.server.players[j.slot].worldgen_mismatch());
    j.settle(&mut hs);
    let me = j.column(&hs);
    let range = columns_within(me, 3);
    for &col in &range {
        assert!(j.intake.column_complete(col), "column {col:?} pushed");
        for cy in 0..=MAX_CHUNK_Y {
            assert_chunk_matches(&hs.server.world, &j.world, (col.0, cy, col.1));
        }
    }
    assert_eq!(
        hs.chunk_push_for_test(j.slot).sent_len(),
        range.len() * (MAX_CHUNK_Y as usize + 1),
        "exactly the joiner's range, every chunk of it"
    );
    // This joiner generates nothing: everything it holds was pushed, and it
    // holds exactly its range — on every side.
    assert_eq!(j.loaded.len(), range.len());
    assert!(j.loaded.iter().all(|&(x, z)| (x - me.0).abs() <= 3 && (z - me.1).abs() <= 3));
    assert!(j.intake.part_pushed_columns(&j.loaded).is_empty(), "no half column anywhere");
}

#[test]
fn a_tick_never_sends_past_the_budget_or_the_credit_window() {
    let mut hs = start_host("pacing");
    let client = hs.attach_test_remote();
    let mut req = build_join_request_guest("Paced", 0);
    req.render_distance = 8;
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
    let mut received = 0u32; // chunk packets
    let mut acked = 0u32;
    let mut first_packets = 0usize; // chunks (not continuations)
    let mut seq = 1;
    for tick in 0..400 {
        hs.tick();
        let mut bytes = 0usize;
        while let Some(pkt) = client.try_recv_from_server() {
            let (t, payload) = protocol::deserialize_header(&pkt).unwrap();
            // The join handshake is not the push: its JoinAccept, and the
            // mandatory initial Sync1 and Personal2 every join now sends.
            if !matches!(
                t,
                protocol::PacketType::JoinAccept
                    | protocol::PacketType::Challenge
                    | protocol::PacketType::InventorySync
                    | protocol::PacketType::PersonalSync
            ) {
                bytes += pkt.len();
            }
            if t == protocol::PacketType::ChunkData {
                received += 1;
                let c: protocol::ChunkDataPacket = protocol::safe_deserialize(payload).unwrap();
                first_packets += usize::from(!c.compressed_blocks.is_empty());
            }
        }
        assert!(bytes <= CLIENT_TICK_BUDGET_BYTES, "tick {tick}: {bytes} bytes");
        // The window is checked between columns: one may pass it.
        assert!(
            received - acked <= crate::chunk_push::CHUNK_WINDOW_PACKETS + MAX_CHUNK_Y as u32 + 1,
            "tick {tick}: {} chunk packets unacknowledged",
            received - acked
        );
        // A slow client: it acknowledges every fourth tick only.
        if tick % 4 == 3 {
            acked = received;
            let input = protocol::InputPacket {
                tick: seq,
                health: 20.0,
                chunk_ack: acked,
                ..Default::default()
            };
            seq += 1;
            client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
        }
    }
    assert_eq!(first_packets, 17 * 17 * (MAX_CHUNK_Y as usize + 1), "the whole radius-8 range arrived");
}

#[test]
fn changes_to_chunks_not_yet_sent_never_reach_the_joiner() {
    let mut hs = start_host("filter");
    let mut j = Joiner::join(&mut hs, 8, false);
    // No acknowledgement: the push stops at its window (the spawn ring + a bit).
    for _ in 0..10 {
        hs.tick();
        j.take_in();
    }
    let me = j.column(&hs);
    let cs = CHUNK_SIZE as i32;
    let near = (me.0 * cs + 8, 90, me.1 * cs + 8);
    let far = ((me.0 + 7) * cs + 8, 90, me.1 * cs + 8);
    assert!(j.intake.column_complete(me));
    assert!(!j.intake.holds_pushed((me.0 + 7, me.1)), "the far column is not sent yet");
    for (x, y, z) in [near, far] {
        hs.server.world.set_block(x, y, z, block::GLASS);
        hs.server.pending_block_changes.push(BlockChange::with_meta(x, y, z, block::GLASS, 0));
    }
    hs.tick();
    j.take_in();
    let seen = |c: (i32, i32, i32)| j.changes_seen.iter().any(|b| (b.x, b.y, b.z) == c);
    assert!(seen(near), "a change in a sent chunk is sent");
    assert!(!seen(far), "a change in an unsent chunk is not");
    assert_eq!(j.world.get_block(far.0, far.1, far.2), block::AIR, "and nothing landed there");
    // Once the joiner acknowledges, the push reaches the far column — with
    // the change in it.
    j.settle(&mut hs);
    assert_eq!(j.world.get_block(far.0, far.1, far.2), block::GLASS);
}

#[test]
fn the_sent_set_dies_with_the_connection_and_a_new_joiner_starts_afresh() {
    let mut hs = start_host("reuse");
    let mut j = Joiner::join(&mut hs, 2, false);
    j.settle(&mut hs);
    let slot = j.slot;
    assert_eq!(hs.chunk_push_for_test(slot).sent_len(), 25 * (MAX_CHUNK_Y as usize + 1));
    j.rc.disconnect();
    hs.tick();
    assert!(hs.slot_is_free(slot));
    assert_eq!(hs.chunk_push_for_test(slot).sent_len(), 0, "released with the slot");

    let mut next = Joiner::join(&mut hs, 2, false);
    assert_eq!(next.slot, slot, "the freed slot is reused");
    next.settle(&mut hs);
    assert_eq!(next.intake.applied() as usize, 25 * (MAX_CHUNK_Y as usize + 1), "everything again, from the start");
    assert!(next.intake.column_complete(next.column(&hs)));
}

#[test]
fn a_lending_hosts_push_reads_the_hosts_own_world_inside_the_lend_window() {
    let (mut hs, mut host) = super::lent_world::start_lent("chunk-push");
    // A mechanism test: where the push reads the world. Every chunk is
    // pushed, so each can be compared (B2b's touched mode notes most).
    hs.set_chunk_sync(crate::chunk_push::ChunkSync::All);
    // The host client's world (lent to the server each tick) carries a
    // marker the server's own between-window world can't have.
    let at = hs.server.players[0].player.pos;
    let (x, z) = (at.x.floor() as i32 + 3, at.z.floor() as i32);
    host.world.set_block(x, 92, z, block::DIAMOND_BLOCK);
    let mut j = Joiner::join_with(&mut hs, 2, false, |hs| host.lend_tick(hs));
    j.settle_with(&mut hs, |hs| host.lend_tick(hs));
    assert_eq!(j.world.get_block(x, 92, z), block::DIAMOND_BLOCK, "pushed from the host's world");
    let me = j.column(&hs);
    for col in columns_within(me, 2) {
        for cy in 0..=MAX_CHUNK_Y {
            assert_chunk_matches(&host.world, &j.world, (col.0, cy, col.1));
        }
    }
    assert!(
        (0..=MAX_CHUNK_Y).all(|cy| !hs.server.world.has_chunk(me.0, cy, me.1)),
        "outside the window the server holds no world to push from"
    );
}

#[test]
fn a_column_the_joiner_lets_go_of_is_pushed_afresh() {
    let mut hs = start_host("drop");
    let mut j = Joiner::join(&mut hs, 2, false);
    j.settle(&mut hs);
    let me = j.column(&hs);
    let col = (me.0 + 2, me.1);
    let cs = CHUNK_SIZE as i32;
    let cell = (col.0 * cs + 3, 93, col.1 * cs + 3);
    j.let_go(col);
    // While it is gone the server changes it; the joiner reports the drop.
    hs.server.world.set_block(cell.0, cell.1, cell.2, block::GLASS);
    // (The change is made with no broadcast: only a fresh push can carry it,
    // and only a drop the server took makes it push the column again.)
    j.settle(&mut hs);
    assert!(!hs.chunk_push_for_test(j.slot).has_sent((col.0, 0, col.1)), "the drop was taken");
    assert!(
        !j.intake.holds_pushed(col),
        "let go inside the radius: not pushed straight back (no churn)"
    );
    // The body walks off until the column is out of range, and comes back.
    move_body(&mut hs, j.slot, -5);
    j.settle(&mut hs);
    move_body(&mut hs, j.slot, 5);
    j.settle(&mut hs);
    assert!(j.intake.column_complete(col), "pushed again once back in range");
    assert_eq!(j.world.get_block(cell.0, cell.1, cell.2), block::GLASS, "with what changed meanwhile");
}

#[test]
fn a_chunk_with_heavy_side_data_never_wedges_the_joiners_stream() {
    // Review HIGH-1: about 50 KiB of signs in one chunk. It used to go as one
    // packet that never fitted what was left of a tick, holding back every
    // change and push behind it for good.
    let mut hs = start_host("heavy");
    let host = hs.server.players[0].player.pos;
    let home = crate::chunk_stream::column_of(host);
    let heavy = (home.0 + 1, 5, home.1);
    fill_with_signs(&mut hs.server.world, heavy, 400);
    let mut j = Joiner::join(&mut hs, 3, false);
    j.settle(&mut hs);
    let me = j.column(&hs);
    for col in columns_within(me, 3) {
        assert!(j.intake.column_complete(col), "column {col:?}: the push flowed past the heavy chunk");
    }
    let cs = CHUNK_SIZE as i32;
    for i in [0, 199, 399] {
        let at = (heavy.0 * cs + i % cs, heavy.1 * cs + i / (cs * cs), heavy.2 * cs + (i / cs) % cs);
        assert!(
            j.world.sign_at(at).is_some_and(|s| s.text.starts_with(&format!("{i:03}"))),
            "sign {i} arrived"
        );
    }
    // And later changes still reach it.
    let far = ((me.0 - 3) * cs + 2, 95, me.1 * cs + 2);
    hs.server.world.set_block(far.0, far.1, far.2, block::GLASS);
    hs.server.pending_block_changes.push(BlockChange::with_meta(far.0, far.1, far.2, block::GLASS, 0));
    hs.tick();
    j.take_in();
    assert_eq!(j.world.get_block(far.0, far.1, far.2), block::GLASS);
}

#[test]
fn a_hitch_of_more_than_ten_inputs_in_a_tick_still_delivers_acks_and_drops() {
    // Review HIGH-2: the server reads at most ten packets a tick from a
    // client; the ack and drops of the ones past that used to be lost.
    let mut hs = start_host("hitch");
    let mut j = Joiner::join(&mut hs, 8, false);
    for _ in 0..5 {
        hs.tick();
        j.take_in();
    }
    let push = hs.chunk_push_for_test(j.slot);
    assert!(push.pushed() > push.acked(), "the window is waiting on an ack");
    let me = j.column(&hs);
    let col = (me.0 + 1, me.1);
    assert!(j.intake.column_complete(col));
    j.let_go(col);
    // A frame hitch: eleven stale inputs, then the one with the ack and drop.
    for _ in 0..11 {
        let input = protocol::InputPacket { health: 20.0, ..Default::default() };
        j.rc.send_input(&input).expect("connected");
    }
    let last = j.input();
    assert_eq!(last.chunk_drops.len(), 1);
    j.rc.send_input(&last).expect("connected");
    hs.tick();
    let push = hs.chunk_push_for_test(j.slot);
    assert_eq!(push.acked(), last.chunk_ack, "the twelfth input's ack was taken");
    assert!(!push.has_sent((col.0, 0, col.1)), "and its drop");
    assert!(j.take_in() > 0, "the window reopened");
}

/// FU1 — the input carrying a joiner's column-mismatch switch (and the drop
/// of the column it let go of) arrives past the per-tick budget and waits. A
/// waiting input's acks and drops are taken on arrival, but not this one's
/// ahead of its switch: taken first, the drop held the column off for 5 s,
/// where in order the switch comes first and the column is pushed again at
/// once (B2b, Spec 04 §4.1).
#[test]
fn a_waiting_mismatch_report_still_has_its_column_pushed_again_at_once() {
    let mut hs = super::push_joiner::start_dedicated("mismatch-burst");
    hs.server.set_sim_distance(3);
    let mut j = Joiner::join(&mut hs, 3, false);
    hs.forge_note_hashes_for_test(j.slot);
    for _ in 0..200 {
        if j.intake.column_mismatch().is_some() {
            break;
        }
        j.ack();
        hs.tick();
        j.take_in();
    }
    let m = j.intake.column_mismatch().expect("a forged note was caught");
    let bad = (m.cx, m.cz);
    // A frame hitch: eleven stale inputs, then the one with the switch and drop.
    for _ in 0..11 {
        let input = protocol::InputPacket { health: 20.0, ..Default::default() };
        j.rc.send_input(&input).expect("connected");
    }
    let last = j.input();
    assert!(last.column_mismatch.is_some());
    assert!(last.chunk_drops.iter().any(|d| (d.cx, d.cz) == bad), "it carries the drop");
    j.rc.send_input(&last).expect("connected");
    hs.tick();
    assert!(!hs.chunk_push_for_test(j.slot).pushes_everything(), "the twelfth input waits");
    j.take_in();
    hs.tick();
    assert!(hs.chunk_push_for_test(j.slot).pushes_everything(), "the server switched");
    for _ in 0..60 {
        if j.intake.column_complete(bad) {
            break;
        }
        j.take_in();
        j.ack();
        hs.tick();
    }
    assert!(j.intake.column_complete(bad), "the column it let go of was pushed again, not held off");
}

#[test]
fn a_lowered_render_distance_never_starts_a_push_and_drop_churn() {
    // Review MEDIUM-1: the push radius followed the JOIN render distance, so
    // a joiner that lowered its own kept unloading what the server pushed
    // straight back — push, unload, drop, push — the whole session long.
    let mut hs = start_host("churn");
    let mut j = Joiner::join(&mut hs, 6, false);
    j.settle(&mut hs);
    assert_eq!(j.unload_beyond(&hs, 6 + crate::chunk_stream::UNLOAD_HYSTERESIS), 0);
    // First a client that keeps less than it says (a stale render distance:
    // it still sends 6 but keeps 5): the server holds the columns it lets go
    // of inside the radius off; it does not push them back.
    assert!(j.unload_beyond(&hs, 5) > 0);
    j.play(&mut hs, 5, 5);
    assert_eq!(j.play(&mut hs, 60, 5), 0, "nothing pushed back: no churn");
    // Then the real thing: render distance 2, so it keeps 2 + 2. The radius
    // follows, so nothing comes back either.
    j.render_distance = 2;
    let keep = 2 + crate::chunk_stream::UNLOAD_HYSTERESIS;
    assert!(j.unload_beyond(&hs, keep) > 0);
    j.play(&mut hs, 5, keep);
    assert_eq!(j.play(&mut hs, 60, keep), 0, "no churn at the lower radius");
    assert_eq!(
        hs.chunk_push_for_test(j.slot).radius(crate::chunk_stream::LENT_JOINER_SIM_DISTANCE),
        2,
        "the radius follows the client's current render distance"
    );
    assert_eq!(j.intake.pending_drops(), 0, "every report applied and retired");
    // And raising it again pushes the wider range.
    j.render_distance = 6;
    j.play(&mut hs, 60, 6 + crate::chunk_stream::UNLOAD_HYSTERESIS);
    let me = j.column(&hs);
    for col in columns_within(me, 6) {
        assert!(j.intake.column_complete(col), "column {col:?} pushed again at render distance 6");
    }
}

#[test]
fn columns_go_whole_even_while_the_body_moves() {
    // Review LOW-3: the plan used to stop mid-column, and a column then left
    // at the frontier stayed half-pushed.
    let mut hs = start_host("frontier");
    let mut j = Joiner::join(&mut hs, 4, false);
    for step in 0..60 {
        if step % 3 == 0 && step < 30 {
            move_body(&mut hs, j.slot, 1);
        }
        // A slow client: acknowledges every other tick.
        if step % 2 == 0 {
            j.ack();
        }
        hs.tick();
        j.take_in();
        assert!(
            hs.chunk_push_for_test(j.slot).sent_columns_are_whole(),
            "step {step}: the server never leaves a half column sent"
        );
    }
    j.settle(&mut hs);
    assert!(j.intake.part_pushed_columns(&j.loaded).is_empty(), "the joiner holds no half column");
}

#[test]
fn a_spawn_ring_heavier_than_the_credit_window_arrives_with_no_ack() {
    // Review LOW-4: a loading joiner sends no input, so no ack; a ring
    // needing more than 64 packets used to wait out the 30 s loading limit.
    let mut hs = start_host("heavy-ring");
    let host = hs.server.players[0].player.pos;
    let home = crate::chunk_stream::column_of(host);
    for col in columns_within(home, 1) {
        for cy in 0..=MAX_CHUNK_Y {
            fill_with_signs(&mut hs.server.world, (col.0, cy, col.1), 300);
        }
    }
    let mut j = Joiner::join(&mut hs, 2, false);
    assert_eq!(j.column(&hs), home, "the joiner stands in the host's column");
    let mut packets = 0;
    for _ in 0..200 {
        hs.tick();
        packets += j.take_in();
        if columns_within(j.column(&hs), 1).iter().all(|&c| j.intake.column_complete(c)) {
            break;
        }
    }
    assert!(packets > crate::chunk_push::CHUNK_WINDOW_PACKETS, "{packets}: more than the window");
    for col in columns_within(j.column(&hs), 1) {
        assert!(j.intake.column_complete(col), "ring column {col:?} arrived without an ack");
    }
}

#[test]
fn an_outbox_overflow_is_healed_by_pushing_the_chunks_again() {
    let mut hs = start_host("resync");
    let mut j = Joiner::join(&mut hs, 1, false);
    j.settle(&mut hs);
    let me = j.column(&hs);
    let cs = CHUNK_SIZE as i32;
    // One tick changes every cell of four chunks of each ring column (the
    // upper four of the old 96-block world): ~147,000 changes, past the
    // queue's 2 MiB bound (all fourteen above cy 1 of the 256-block world
    // would also pass the transport's 8 MiB close).
    let mut burst = Vec::new();
    for col in columns_within(me, 1) {
        for cy in 2..=5 {
            for x in col.0 * cs..(col.0 + 1) * cs {
                for y in cy * cs..(cy + 1) * cs {
                    for z in col.1 * cs..(col.1 + 1) * cs {
                        hs.server.world.set_block(x, y, z, block::GLASS);
                        burst.push(BlockChange::with_meta(x, y, z, block::GLASS, 0));
                    }
                }
            }
        }
    }
    hs.server.pending_block_changes.extend(burst);
    let before = j.intake.applied();
    j.settle(&mut hs);
    assert!(j.intake.applied() > before, "the overflowed chunks were pushed again");
    for col in columns_within(me, 1) {
        for cy in 0..=MAX_CHUNK_Y {
            assert_chunk_matches(&hs.server.world, &j.world, (col.0, cy, col.1));
        }
    }
}

/// A client body that leaves its server body behind: the joiner's inputs
/// carry no movement, so its SERVER body stays at the start while its client
/// body goes 21 columns along +x and back, its streamer unloading round the
/// client body every tick. (A client-side ride did this until MP-D2c-1 put
/// rides on the server; the push must still follow the server body.)
/// Returns the columns it let go of.
fn ride(hs: &mut HostedServer, j: &mut Joiner, rd: i32, keep_near_server: bool) -> usize {
    let start = j.column(hs);
    let mut dropped = 0;
    let legs = (0..=21).chain((0..21).rev());
    for step in legs {
        for _ in 0..2 {
            let input = crate::protocol::InputPacket {
                move_forward: 0.0,
                move_right: 0.0,
                sprint: false,
                sneak: false,
                jump: false,
                toggle_flight: false,
                ..j.input()
            };
            j.rc.send_input(&input).expect("connected");
            hs.tick();
            j.take_in();
            dropped += j.unload_round((start.0 + step, start.1), rd, keep_near_server);
        }
    }
    assert_eq!(j.column(hs), start, "the server body never moved");
    dropped
}

#[test]
fn a_ride_never_lets_go_of_what_the_server_keeps_sending() {
    // B2a verify NEW-1, client half: the push follows the server body, which
    // a ride leaves at the start. The client keeps what lies near it.
    let mut hs = start_host("ride-keep");
    let mut j = Joiner::join(&mut hs, 6, false);
    j.settle(&mut hs);
    let start = j.column(&hs);
    let sent = hs.chunk_push_for_test(j.slot).sent_len();
    assert_eq!(ride(&mut hs, &mut j, 6, true), 0, "nothing near the server body was let go of");
    assert_eq!(hs.chunk_push_for_test(j.slot).sent_len(), sent);
    for col in columns_within(start, 6) {
        assert!(j.intake.column_complete(col), "column {col:?} kept");
    }
}

#[test]
fn columns_let_go_of_during_a_ride_come_back_once_the_hold_runs_out() {
    // B2a verify NEW-1, server half: a client that did let go of them (an
    // older one) found them held off for good — stale or void round the
    // start once it got off. The hold now runs out.
    let mut hs = start_host("ride-expire");
    let mut j = Joiner::join(&mut hs, 6, false);
    j.settle(&mut hs);
    let start = j.column(&hs);
    assert!(ride(&mut hs, &mut j, 6, false) > 0, "the old client let go round the start");
    let missing = |j: &Joiner| columns_within(start, 6).into_iter().filter(|&c| !j.intake.column_complete(c)).count();
    assert!(missing(&j) > 0, "back at the start, with holes");
    let budget = crate::chunk_push::HELD_OFF_PLANS as usize + 40;
    for tick in 0..=budget {
        if missing(&j) == 0 {
            return;
        }
        assert!(tick < budget, "{} columns still missing {tick} ticks after getting off", missing(&j));
        j.ack();
        hs.tick();
        j.take_in();
    }
}

/// Fix round 2 (R1-M4): a link that writes slower than the server's tick budget, counting its unwritten bytes as
/// the WebSocket transport does and closing past the same 8 MiB bound.
struct SlowLink(std::sync::Arc<std::sync::Mutex<SlowState>>);

struct SlowState {
    /// The far end: what the link has written reaches the joiner through it.
    wire: crate::transport::ChannelServerTransport,
    pending: std::collections::VecDeque<Vec<u8>>,
    queued: usize,
    most: usize,
    closed: bool,
    credit: usize,
}

impl SlowState {
    /// Write up to `rate` more bytes to the joiner (whole frames; unspent rate carries over while frames wait).
    fn drain(&mut self, rate: usize) {
        use crate::transport::ServerTransport as _;
        self.credit += rate;
        while let Some(front) = self.pending.front() {
            if front.len() > self.credit {
                break;
            }
            let frame = self.pending.pop_front().expect("a frame");
            self.credit -= frame.len();
            self.queued -= frame.len();
            self.wire.send_to_client(&frame);
        }
        if self.pending.is_empty() {
            self.credit = 0;
        }
    }
}

impl crate::transport::ServerTransport for SlowLink {
    fn send_to_client(&self, data: &[u8]) {
        let mut st = self.0.lock().unwrap();
        if st.closed {
            return;
        }
        if st.queued + data.len() > crate::network::MAX_OUTBOUND_QUEUE_BYTES {
            st.closed = true;
            return;
        }
        st.queued += data.len();
        st.most = st.most.max(st.queued);
        st.pending.push_back(data.to_vec());
    }
    fn try_recv_from_client(&self) -> Option<crate::transport::Packet> {
        self.0.lock().unwrap().wire.try_recv_from_client()
    }
    fn is_closed(&self) -> bool {
        let st = self.0.lock().unwrap();
        st.closed || st.wire.is_closed()
    }
    fn queued_bytes(&self) -> Option<usize> {
        Some(self.0.lock().unwrap().queued)
    }
}

/// Fix round 2 (R1-M4): an honest joiner on a slow link gets its whole first push without being disconnected.
/// The spawn ring is pushed whatever the credit window, so a sign-heavy spawn (here about 10 MB of signs) on a
/// link slower than the tick budget (after the join, 12 s at 2 KB a tick, about 320 kbit/s; then 64 KB a tick) used to
/// queue past the transport's 8 MiB bound, and the server dropped the joiner mid-join. The server now holds the
/// joiner's outbox while its transport is backed up.
#[test]
fn a_slow_link_gets_a_heavy_spawn_ring_without_being_disconnected() {
    let mut hs = start_host("slow-link");
    let host = hs.server.players[0].player.pos;
    let spawn = crate::chunk_stream::column_of(host + glam::Vec3::new(3.0, 0.0, 0.0));
    for col in columns_within(spawn, 1) {
        hs.server.ensure_column_loaded(col.0, col.1);
        for cy in 5..=7 {
            fill_with_signs(&mut hs.server.world, (col.0, cy, col.1), 3_000);
        }
    }
    let (wire, client) = crate::transport::channel_pair();
    let link = std::sync::Arc::new(std::sync::Mutex::new(SlowState {
        wire,
        pending: Default::default(),
        queued: 0,
        most: 0,
        closed: false,
        credit: 0,
    }));
    hs.attach_test_remote_transport(Box::new(SlowLink(link.clone())));
    let mut ticks = 0usize;
    let mut tick = {
        let link = link.clone();
        move |hs: &mut HostedServer| {
            hs.tick();
            ticks += 1;
            // The join's own ticks (its accept, Sync1 and Personal2) are read in one go; then the slow link.
            let rate = match ticks {
                0..=2 => usize::MAX / 2,
                3..=240 => 2 * 1024,
                _ => 64 * 1024,
            };
            link.lock().unwrap().drain(rate);
        }
    };
    let mut j = Joiner::join_over(&mut hs, client, 4, &mut tick);
    let ring = columns_within(spawn, 1);
    for _ in 0..3_000 {
        j.ack();
        tick(&mut hs);
        j.take_in();
        assert!(!link.lock().unwrap().closed, "the slow link was never disconnected");
        if ring.iter().all(|&col| j.intake.column_complete(col)) && link.lock().unwrap().pending.is_empty() {
            break;
        }
    }
    for col in ring {
        assert!(j.intake.column_complete(col), "spawn-ring column {col:?} arrived whole");
        for cy in 5..=7 {
            assert_chunk_matches(&hs.server.world, &j.world, (col.0, cy, col.1));
            let cs = CHUNK_SIZE as i32;
            for i in (0..3_000).step_by(97) {
                let at = (col.0 * cs + i % cs, cy * cs + i / (cs * cs), col.1 * cs + (i / cs) % cs);
                assert_eq!(
                    j.world.sign_at(at).map(|s| s.text.clone()),
                    hs.server.world.sign_at(at).map(|s| s.text.clone()),
                    "the sign at {at:?}"
                );
            }
        }
    }
    let most = link.lock().unwrap().most;
    assert!(most < crate::network::MAX_OUTBOUND_QUEUE_BYTES / 2, "the link never held more than {most} bytes");
}

/// Fix round 3 (R3-M1): a joiner whose spawn ring (about 10 MB of signs) is still queued, over a [`SlowLink`]
/// written at 2 KB a tick from its join on. The link from the server's side, and the joiner.
fn slow_heavy_join(tag: &str) -> (HostedServer, std::sync::Arc<std::sync::Mutex<SlowState>>, Joiner) {
    let mut hs = start_host(tag);
    let host = hs.server.players[0].player.pos;
    let spawn = crate::chunk_stream::column_of(host + glam::Vec3::new(3.0, 0.0, 0.0));
    for col in columns_within(spawn, 1) {
        hs.server.ensure_column_loaded(col.0, col.1);
        for cy in 5..=7 {
            fill_with_signs(&mut hs.server.world, (col.0, cy, col.1), 3_000);
        }
    }
    let (wire, client) = crate::transport::channel_pair();
    let link = std::sync::Arc::new(std::sync::Mutex::new(SlowState {
        wire,
        pending: Default::default(),
        queued: 0,
        most: 0,
        closed: false,
        credit: 0,
    }));
    hs.attach_test_remote_transport(Box::new(SlowLink(link.clone())));
    let mut ticks = 0usize;
    let tick = {
        let link = link.clone();
        move |hs: &mut HostedServer| {
            hs.tick();
            ticks += 1;
            link.lock().unwrap().drain(if ticks <= 2 { usize::MAX / 2 } else { 2 * 1024 });
        }
    };
    let j = Joiner::join_over(&mut hs, client, 4, tick);
    (hs, link, j)
}

/// Fix round 3 (R3-M1): a joiner whose link takes nothing more (a client that stopped reading, or a dead
/// socket) is held, then closed 30 s on, told why, and its queue let go of; before the fix it was held for
/// ever, its queued chunks and deltas kept in memory.
#[test]
fn a_link_that_never_drains_is_closed_and_its_queue_let_go() {
    let (mut hs, link, j) = slow_heavy_join("stalled-link");
    let slot = j.slot;
    let mut held_from = None;
    let mut closed_at = None;
    for t in 0..3 * crate::state_outbox::HOLD_STALL_TICKS {
        hs.tick();
        link.lock().unwrap().drain(0);
        if held_from.is_none() && link.lock().unwrap().queued > crate::state_outbox::TRANSPORT_HOLD_BYTES {
            held_from = Some(t);
        }
        if hs.slot_is_free(slot) {
            closed_at = Some(t);
            break;
        }
    }
    let held_from = held_from.expect("the link backed up past the hold");
    let closed_at = closed_at.expect("a link that never drains is closed");
    assert!(
        closed_at >= held_from + crate::state_outbox::HOLD_STALL_TICKS
            && closed_at <= held_from + crate::state_outbox::HOLD_STALL_TICKS + 2,
        "closed 30 s after the hold began (held at {held_from}, closed at {closed_at})"
    );
    let st = link.lock().unwrap();
    assert!(!st.closed, "closed by the server's own rule, not the transport's bound");
    let last = st.pending.back().expect("the refusal was written");
    let (kind, body) = protocol::deserialize_header(last).expect("a framed packet");
    assert_eq!(kind, protocol::PacketType::JoinReject);
    let reject: protocol::JoinRejectPacket = protocol::safe_deserialize(body).expect("a refusal");
    assert_eq!(reject.reason, crate::hosted_server::FELL_BEHIND_REASON);
    assert_eq!(hs.queued_state_bytes(slot), 0, "its queue is let go of");
}

/// Fix round 3 (R3-M1): a slow link that keeps draining is held as long as it needs and never closed: 75 s at
/// 2 KB a tick (about 320 kbit/s) with its spawn ring still going out.
#[test]
fn a_slow_link_that_keeps_draining_is_never_closed() {
    let (mut hs, link, j) = slow_heavy_join("slow-draining");
    let slot = j.slot;
    let mut held = 0;
    for _ in 0..(75 * 20) {
        hs.tick();
        link.lock().unwrap().drain(2 * 1024);
        if link.lock().unwrap().queued > crate::state_outbox::TRANSPORT_HOLD_BYTES {
            held += 1;
        }
        assert!(!hs.slot_is_free(slot), "a draining link is never closed");
        assert!(!link.lock().unwrap().closed);
    }
    assert!(held > 2 * crate::state_outbox::HOLD_STALL_TICKS, "held for more than a minute ({held} ticks)");
    assert!(!link.lock().unwrap().pending.is_empty(), "still draining at the end");
}
