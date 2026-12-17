//! Tier 3 S6b-1 — the independent review of B1 to B3, fixes 1 (the credit window, the Keep pipe's queue), 2 (a freeze
//! keeps each connection's read numbers and read bucket), 3 (a held refusal is the current read's) and 6 (the
//! canonical encoding's size is known before it is built), on rig D. Fix 4 is in `ws_transport.rs`, fix 5 in
//! `plan_take_tests.rs`.

use super::*;
use crate::plan_body_wire::PlanBodyAck;

fn chunk_bytes(replies: &[PlanBodyReply]) -> usize {
    replies.iter().filter_map(|r| if let PlanBodyReply::Chunk { bytes, .. } = r { Some(bytes.len()) } else { None }).sum()
}

fn chunk_ids(replies: &[PlanBodyReply]) -> Vec<u16> {
    replies.iter().filter_map(|r| if let PlanBodyReply::Chunk { index, .. } = r { Some(*index) } else { None }).collect()
}

// ── Fix 1: the credit window ────────────────────────────────────────────────────────────────────

/// A seat whose transport cannot tell its queue (the channel, as Fray) and which never acks gets one window of
/// chunks and then nothing more; it is never disconnected, and the read ends at its deadline as before.
#[test]
fn a_seat_that_never_acks_gets_one_window_and_is_never_disconnected() {
    let (_g, mut hs, mut a, cell, _) = setup("win-none", &typed_plan(BIG));
    let slot = a.j.slot;
    assert_eq!(hs.transports[slot].queued_bytes(), None, "the window alone paces this seat");
    a.acks(false);
    let seq = a.read(cell);
    let mut got = 0;
    for _ in 0..40 {
        run(&mut hs, &mut [&mut a], 1);
        got += chunk_bytes(&a.take());
    }
    assert_eq!(got, PLAN_WINDOW_BYTES, "exactly one window");
    assert!(hs.plan_sending(slot), "the read waits for credit");
    assert!(!hs.disconnected[slot] && !hs.transports[slot].is_closed());
    run(&mut hs, &mut [&mut a], SEND_DEADLINE_TICKS as u32);
    let replies = a.take();
    assert_eq!(chunk_bytes(&replies), 0, "still nothing past the window");
    assert_eq!(nones(&replies), vec![(seq, NoBody::TimedOut)], "the read ends as it always has");
    assert!(!hs.disconnected[slot] && !hs.transports[slot].is_closed(), "nothing disconnects");
}

/// Acks move the stream along to its offer, never more than a window ahead of them.
#[test]
fn acks_advance_a_read_to_its_offer() {
    let (_g, mut hs, mut a, cell, kept) = setup("win-acks", &typed_plan(BIG));
    let slot = a.j.slot;
    let seq = a.read(cell);
    let mut all = Vec::new();
    for _ in 0..200 {
        run(&mut hs, &mut [&mut a], 1);
        let r = a.take();
        assert!(chunk_bytes(&r) <= PLAN_WINDOW_BYTES, "a window a round trip");
        all.extend(r);
        if hs.plan_offer(slot).is_some() {
            break;
        }
    }
    assert_eq!(hs.plan_offer(slot).map(|o| o.read_seq), Some(seq));
    assert_eq!(body_of(&all), crate::plan_copy::canonical_copy(&kept));
}

/// An ack for another read, an older read, a chunk not sent or past the end adds no credit, nor does a repeat; an
/// ack for a later chunk already sent is cumulative (fix round 2: it covers every chunk owed before it too), so it
/// can free at most what was sent.
#[test]
fn forged_and_repeated_acks_add_no_credit() {
    let (_g, mut hs, mut a, cell, _) = setup("win-forged", &typed_plan(BIG));
    a.acks(false);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    let window = PLAN_WINDOW_BYTES / CHUNK;
    assert_eq!(chunk_ids(&a.take()), (0..window as u16).collect::<Vec<_>>());
    for (s, index, what) in [
        (seq + 1, 0, "another read"),
        (seq.wrapping_sub(1), 0, "an older read"),
        (seq, window as u16, "a chunk not sent yet"),
        (seq, u16::MAX, "a chunk past the end"),
    ] {
        a.ack_as(s, index);
        run(&mut hs, &mut [&mut a], 2);
        assert!(chunk_ids(&a.take()).is_empty(), "{what}");
    }
    a.ack_as(seq, 0);
    a.ack_as(seq, 0);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(chunk_ids(&a.take()), vec![window as u16], "one ack, one chunk: the repeat adds nothing");
    // Chunks 1 and `window` are owed: an ack for `window` covers 1 too (cumulative), and frees exactly two.
    a.ack_as(seq, window as u16);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(chunk_ids(&a.take()), vec![window as u16 + 1, window as u16 + 2], "cumulative, never past what was sent");
    a.ack_as(seq, 1);
    run(&mut hs, &mut [&mut a], 2);
    assert!(chunk_ids(&a.take()).is_empty(), "an ack for a chunk already covered adds nothing");
}

/// An ack that runs ahead of the stream (for the chunk about to be sent) adds no credit; once that chunk is sent, a
/// later ack covers it (cumulative, fix round 2), so the window never runs past what was sent.
#[test]
fn an_ack_ahead_of_the_stream_adds_no_credit() {
    let (_g, mut hs, mut a, cell, _) = setup("win-ahead", &typed_plan(BIG));
    a.acks(false);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    let window = (PLAN_WINDOW_BYTES / CHUNK) as u16;
    assert_eq!(chunk_ids(&a.take()), (0..window).collect::<Vec<_>>());
    // Every sent chunk acked, and in the same poll an ack for the next, not yet sent.
    for index in 0..=window {
        a.ack_as(seq, index);
    }
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(chunk_ids(&a.take()), (window..2 * window).collect::<Vec<_>>(), "the real acks free one window, the early one nothing");
    run(&mut hs, &mut [&mut a], 4);
    assert!(chunk_ids(&a.take()).is_empty(), "the early ack left no credit behind");
    a.ack_as(seq, 2 * window - 1);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(chunk_ids(&a.take()), (2 * window..3 * window).collect::<Vec<_>>(), "one later ack covers the window");
}

/// A read that ends (a change, a freeze, a new life) frees its bytes in flight at once; its chunks' credit stays
/// owed until acked (fix round, B4-B9 review: `an_ended_reads_unacked_chunks_hold_the_window_until_they_are_acked`),
/// and every read of the connection, before and after, shares one window.
#[test]
fn a_reads_end_frees_its_bytes_but_not_its_chunks_credit() {
    let (_g, mut hs, mut a, cell, _) = setup("win-release", &typed_plan(BIG));
    let slot = a.j.slot;
    a.acks(false);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    assert_eq!(chunk_bytes(&a.take()), PLAN_WINDOW_BYTES, "a whole window");
    hs.freeze_plan_bodies();
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotNow)]);
    assert_eq!(hs.plan_live_bytes(), 0, "its bytes in flight are free");
    let next = a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert_eq!(chunk_bytes(&a.take()), 0, "the frozen read's chunks are still owed");
    // A new life last: the host alone (the rig's client does not follow a faked respawn).
    hs.server.players[slot].respawns += 1;
    hs.tick();
    assert!(!hs.plan_sending(slot), "read {next} ended with its life");
    assert_eq!(hs.plan_live_bytes(), 0);
}

/// Fix round (B4-B9 review) — the credit is the seat's, not the read's: chunks of a read that ended unacked may
/// still sit in the transport's queue (Fray's cannot be seen), so a new read gets no chunk until the old ones are
/// acked (the client acks on receipt), and so a seat never has more than one window of Plan chunks unacked.
#[test]
fn an_ended_reads_unacked_chunks_hold_the_window_until_they_are_acked() {
    let (_g, mut hs, mut a, cell, _) = setup("win-carried", &typed_plan(BIG));
    a.acks(false);
    let first = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    assert_eq!(chunk_bytes(&a.take()), PLAN_WINDOW_BYTES);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(first, NoBody::Changed)]);
    plaque(&mut hs, cell, &typed_plan(BIG));
    let second = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    assert_eq!(chunk_bytes(&a.take()), 0, "the ended read's chunks are still owed");
    a.ack_as(first, 0);
    a.ack_as(first, 1);
    run(&mut hs, &mut [&mut a], 2);
    let r = a.take();
    assert!(r.iter().all(|r| !matches!(r, PlanBodyReply::Chunk { seq, .. } if *seq != second)));
    assert_eq!(chunk_ids(&r), vec![0, 1], "acked: the new read gets one window");
}

/// A server transport that forwards what it is sent to the joiner and copies it into a Keep pipe whose stdout
/// does not read: its queue is the pipe's, shared by the whole world process.
struct Piped {
    inner: Box<dyn ServerTransport>,
    pipe: crate::keep_pipe::PipeServerTransport,
    /// Each tag-81 frame: the pipe's queue before it and its length.
    plan_frames: Arc<Mutex<Vec<(usize, usize)>>>,
}

impl ServerTransport for Piped {
    fn send_to_client(&self, data: &[u8]) {
        if matches!(protocol::deserialize_header(data), Some((PacketType::PlanBody, _))) {
            self.plan_frames.lock().unwrap().push((self.pipe.queued_bytes().unwrap(), data.len()));
        }
        self.pipe.send_to_client(data);
        self.inner.send_to_client(data);
    }
    fn try_recv_from_client(&self) -> Option<Packet> {
        self.inner.try_recv_from_client()
    }
    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
    fn queued_bytes(&self) -> Option<usize> {
        self.pipe.queued_bytes()
    }
}

/// A Keep's pipe reports its queue: a stalled Keep never has Plan frames put past the headroom, so they never
/// take it to its cap; the read waits, and finishes once the Keep reads again.
#[test]
fn a_stalled_keep_pipe_holds_plan_frames_at_the_headroom() {
    use crate::keep_pipe::tests::{Blocked, Capture};
    let (_g, mut hs, mut a, cell, _) = setup("keep-stall", &typed_plan(BIG));
    let slot = a.j.slot;
    let (open, gate) = std::sync::mpsc::channel::<()>();
    let out = crate::keep_pipe::spawn_writer_bounded(Blocked { gate, into: Capture::default() }, crate::keep_pipe::OUT_QUEUE_CAP).unwrap();
    let pipe = crate::keep_pipe::test_peer(3, out.clone());
    let plan_frames: Arc<Mutex<Vec<(usize, usize)>>> = Default::default();
    let inner = std::mem::replace(&mut hs.transports[slot], Box::new(crate::transport::ClosedTransport));
    hs.transports[slot] = Box::new(Piped { inner, pipe, plan_frames: plan_frames.clone() });
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 120);
    let frames = std::mem::take(&mut *plan_frames.lock().unwrap());
    assert!(!frames.is_empty(), "the head went while there was room");
    for (before, len) in &frames {
        assert!(before + len <= QUEUE_HEADROOM, "a Plan frame took the pipe past the headroom ({before} + {len})");
    }
    assert!(hs.plan_sending(slot), "the read waits for the Keep");
    assert!(!out.overflowed());
    drop(open);
    assert!(out.flush(std::time::Duration::from_secs(10)));
    for _ in 0..200 {
        run(&mut hs, &mut [&mut a], 1);
        if hs.plan_offer(slot).is_some() {
            break;
        }
    }
    assert_eq!(hs.plan_offer(slot).map(|o| o.read_seq), Some(seq), "it finishes once the Keep reads");
}

// ── Fix 2: the freeze keeps read numbers and the bucket ─────────────────────────────────────────

/// Through the real `handover_freeze` (its quiescence check passed) with an offer live: the offer goes (told
/// NotNow), and after the handover is aborted the same connection's old read number is still refused and its
/// read bucket has not filled again.
#[test]
fn an_aborted_handover_keeps_read_numbers_and_the_read_bucket() {
    let (_g, mut hs, mut a, cell, _) = setup("freeze-keeps", &typed_plan(1));
    let slot = a.j.slot;
    if hs.server.players[slot].verified_pubkey.is_none() {
        hs.server.players[slot].verified_pubkey = Some([0x42; 32]);
    }
    // Spend all but one read on a block that is not a plaque, then open an offer with the last.
    let stone = (cell.0, cell.1 - 1, cell.2);
    hs.server.world.set_block(stone.0, stone.1, stone.2, crate::block::STONE);
    for _ in 1..READS_DEEP {
        a.read(stone);
    }
    run(&mut hs, &mut [&mut a], 1);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    let _ = a.take();
    assert_eq!(hs.plan_offer(slot).map(|o| o.read_seq), Some(seq), "an offer is live before the freeze");
    let (generation, key) = hs.handover_seat(slot).expect("a live seat");
    let lease = hs.handover_bind(slot, generation, key, [8; 16]).expect("bound");
    hs.handover_freeze(None).expect("the quiescence check passes");
    assert!(hs.handover_frozen());
    assert!(hs.plan_offer(slot).is_none(), "the offer went with the freeze");
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotNow)], "told once");
    drop(lease);
    hs.handover_release();
    assert!(!hs.handover_frozen(), "aborted: play resumes");
    let dropped = hs.plan_dropped_seqs(slot);
    a.read_as(seq, cell);
    run(&mut hs, &mut [&mut a], 2);
    assert!(a.take().is_empty(), "an old read number opens nothing");
    assert_eq!(hs.plan_dropped_seqs(slot), dropped + 1);
    assert!(hs.plan_offer(slot).is_none());
    let next = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(nones(&a.take()), vec![(next, NoBody::Busy)], "the bucket did not fill again");
}

// ── Fix 3: a held refusal is the current read's ───────────────────────────────────────────────

/// Read 1 streams; read 2 is refused Busy while the queue is full (held); the plaque breaks, which stops read 1
/// while the queue is still full. Read 1's refusal must not replace read 2's: once the queue drains the client
/// hears of read 2, the one it waits on.
#[test]
fn an_older_reads_refusal_never_replaces_the_current_reads_held_one() {
    let (_g, mut hs, mut a, cell, _) = setup("held-current", &typed_plan(BIG));
    let slot = a.j.slot;
    let queued = Arc::new(AtomicUsize::new(0));
    let inner = std::mem::replace(&mut hs.transports[slot], Box::new(crate::transport::ClosedTransport));
    hs.transports[slot] = Box::new(Slow { inner, queued: queued.clone() });
    let first = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert!(hs.plan_sending(slot));
    queued.store(QUEUE_HEADROOM, Ordering::Relaxed);
    let second = a.read(cell);
    run(&mut hs, &mut [&mut a], 1);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    run(&mut hs, &mut [&mut a], 1);
    assert!(!hs.plan_sending(slot), "read 1 stopped");
    let _ = a.take();
    queued.store(0, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 2);
    let told = nones(&a.take());
    assert!(told.contains(&(second, NoBody::Busy)), "the current read is answered: {told:?}");
    assert!(!told.iter().any(|&(s, _)| s == first), "read 1 is superseded, its answer not held: {told:?}");
}

// ── Fix 6: the canonical encoding's size is known before it is built ───────────────────────────

/// A two-cell Plan with `links` typed ancestors, each hash picked (of 16 tries) for the shortest name the wash
/// gives it, so a kept body's lineage names run short and its canonical copy's rebuilt ones do not.
fn short_named_plan(links: usize) -> PlanData {
    let mut p = typed_plan(0);
    p.derivation_chain = (0..links)
        .map(|i| {
            let hash = (0..16u8)
                .map(|salt| {
                    let mut h = [0u8; 32];
                    h[..8].copy_from_slice(&(i as u64).to_le_bytes());
                    h[8] = salt;
                    crate::plan_wash::link_hash(&h)
                })
                .min_by_key(|h| crate::plan_wash::name_of(h).len())
                .unwrap();
            link("Old Typed Name", "npub1someone", hash)
        })
        .collect();
    p
}

/// A kept body within the keep's bound whose canonical copy encodes past it (rebuilding the lineage lengthens
/// its generated names; the review's two-cell, 15,000-link fixture): `TooLarge`, and no encoding was built.
#[test]
fn a_canonical_copy_too_large_to_encode_is_refused_before_it_is_encoded() {
    let plan = short_named_plan(15_000);
    let kept = crate::plan_wash::washed(&plan);
    let canonical = crate::plan_copy::canonical_copy(&kept);
    let (kept_len, canonical_len) = (crate::plan_wash::encoded_len(&kept), crate::plan_wash::encoded_len(&canonical));
    assert!(kept_len <= MAX_BODY && canonical_len > MAX_BODY, "the fixture: kept {kept_len}, canonical {canonical_len}");
    let (_g, mut hs, mut a, cell, _) = setup("too-large-host", &plan);
    let encodes = WIRE_ENCODES.with(|n| n.get());
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::TooLarge)]);
    assert_eq!(WIRE_ENCODES.with(|n| n.get()), encodes, "refused by its size, not after building it");
}

// Fix 1's wire: an ack is six bytes and is never taken for a read, nor a read for an ack.
#[test]
fn an_ack_and_a_read_are_told_apart_by_their_length() {
    let ack = protocol::serialize_packet(PacketType::PlanBody, &PlanBodyAck { seq: 7, index: 3 });
    let (_, payload) = protocol::deserialize_header(&ack).unwrap();
    assert_eq!(payload.len(), 6);
    assert!(protocol::safe_deserialize::<PlanBodyRequest>(payload).is_err());
    let read = protocol::serialize_packet(PacketType::PlanBody, &PlanBodyRequest { seq: 7, cell: [1, 2, 3], shelf: None });
    let (_, payload) = protocol::deserialize_header(&read).unwrap();
    assert!(protocol::safe_deserialize::<PlanBodyAck>(payload).is_err());
}

/// Fix round 2 (recheck) — acks are cumulative: a lost ack of the oldest chunk owed does not stall the seat for
/// the life of its connection; an ack of a later chunk owed gives back the credit of every chunk up to it. An ack
/// naming a chunk that is not owed still gives back nothing.
#[test]
fn a_lost_oldest_ack_is_covered_by_a_later_one() {
    let (_g, mut hs, mut a, cell, _) = setup("win-cumulative", &typed_plan(BIG));
    a.acks(false);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    assert_eq!(chunk_ids(&a.take()), vec![0, 1], "a whole window");
    a.ack_as(seq, 7);
    run(&mut hs, &mut [&mut a], 2);
    assert!(chunk_ids(&a.take()).is_empty(), "an ack of a chunk not owed gives nothing back");
    // The ack of chunk 0 is lost; chunk 1's comes.
    a.ack_as(seq, 1);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(chunk_ids(&a.take()), vec![2, 3], "the later ack covered the lost one: a whole window again");
}

/// Fix round 2 (recheck) — a cancel from the client stops the host's send of that read at once (no refusal is
/// sent back for it); its chunks already sent stay owed until acked. A cancel of another read does nothing.
#[test]
fn a_cancel_stops_the_send() {
    let (_g, mut hs, mut a, cell, _) = setup("cancel", &typed_plan(BIG));
    let slot = a.j.slot;
    a.acks(false);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert!(hs.plan_sending(slot));
    let cancel = crate::plan_body_wire::PlanBodyCancel { seq: seq + 5 };
    a.j.rc.send_raw(&protocol::serialize_packet(PacketType::PlanBody, &cancel));
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_sending(slot), "another read's cancel does nothing");
    let cancel = crate::plan_body_wire::PlanBodyCancel { seq };
    a.j.rc.send_raw(&protocol::serialize_packet(PacketType::PlanBody, &cancel));
    run(&mut hs, &mut [&mut a], 1);
    assert!(!hs.plan_sending(slot), "the send stopped");
    assert!(nones(&a.take()).is_empty(), "and nothing is said back");
}
