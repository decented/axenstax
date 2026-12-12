//! Tier 3 S6b-1 (B5) — the client's read on its own: the head's bounds before any allocation, exact chunk
//! lengths in order, the bad-body matrix, timeouts and the frame's cancel paths.

use super::*;
use crate::plan::{CapturedCell, DerivationLink, DevelopState, PlanKind, PlanLicense};
use crate::plan_body_wire::{chunk_count, CHUNK, MAX_CHUNKS};

const CELL: [i32; 3] = [4, 70, -9];
const GEN: u64 = 7;

fn plan(links: usize) -> PlanData {
    PlanData {
        mark: None,
        version: 1,
        name: "Typed Barn".into(),
        author_npub: "npub1typed".into(),
        license: PlanLicense::default(),
        derivation_chain: (0..links)
            .map(|i| {
                let mut h = [0u8; 32];
                h[..8].copy_from_slice(&(i as u64).to_le_bytes());
                DerivationLink {
                    author_npub: "npub1someone".into(),
                    plan_name: "Old Name".into(),
                    license: PlanLicense::default(),
                    captured_at: 9,
                    plan_hash: crate::plan_wash::link_hash(&h),
                }
            })
            .collect(),
        is_master: true,
        width: 2,
        depth: 1,
        height: 1,
        cells: vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 },
        ],
        authored_in: "survival".into(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    }
}

/// The canonical copy a host hands for `plan(links)`.
fn canonical(links: usize) -> PlanData {
    crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&plan(links)))
}

fn blob_of(body: &PlanData) -> Vec<u8> {
    crate::plan_keep::deflate(&crate::plan_keep::encode(body)).into_vec()
}

fn head(seq: u32, marker: [u8; 32], blob: &[u8]) -> PlanBodyReply {
    PlanBodyReply::Head { seq, cell: CELL, marker, free: false, len: blob.len() as u32, chunks: chunk_count(blob.len()) as u16 }
}

/// Serve `blob` as read `seq` under `marker`: the head, then every chunk. The acks returned.
fn serve(c: &mut PlanReadClient, seq: u32, marker: [u8; 32], blob: &[u8], now: u64) -> Vec<Option<PlanBodyAck>> {
    c.receive(head(seq, marker, blob), now);
    blob.chunks(CHUNK).enumerate().map(|(i, b)| c.receive(PlanBodyReply::Chunk { seq, index: i as u16, bytes: b.to_vec() }, now)).collect()
}

fn reserved() -> usize {
    RESERVED.with(|n| n.get())
}

#[test]
fn a_whole_read_is_acked_chunk_by_chunk_and_verified_in_memory() {
    let body = canonical(600);
    let blob = blob_of(&body);
    assert!(chunk_count(blob.len()) >= 2);
    let mut c = PlanReadClient::default();
    let req = c.open(CELL, 10, GEN);
    assert_eq!(req.cell, CELL);
    let acks = serve(&mut c, req.seq, crate::plan::marker(&body), &blob, 12);
    let want: Vec<_> = (0..chunk_count(blob.len()) as u16).map(|index| Some(PlanBodyAck { seq: req.seq, index })).collect();
    assert_eq!(acks, want, "each chunk acked, in order");
    let v = c.verified().expect("verified");
    assert_eq!((v.seq, v.cell, v.generation, v.at), (req.seq, CELL, GEN, 12));
    assert_eq!(v.body, body);
    assert_eq!(v.quote, Quote { marker: crate::plan::marker(&body), free: false });
    assert_eq!(c.quote_at(CELL), Some(v.quote), "the host's quote for the window");
    assert_eq!(c.reading(), None);
}

/// A body that is not the canonical unmarked copy its head named is refused, and nothing is kept.
#[test]
fn every_body_that_is_not_the_canonical_copy_is_refused() {
    let good = canonical(3);
    let mut marked = good.clone();
    marked.set_mark(crate::plan_mark::MarkKey([0x33; 32]));
    let mut master = good.clone();
    master.is_master = true;
    let mut forged = good.clone();
    forged.derivation_chain[0].plan_hash = [0x99; 32];
    let mut v3 = good.clone();
    v3.version = crate::plan::MARKED_PLAN_VERSION + 1;
    let mut typed = good.clone();
    typed.name = "Grandma's Secret Barn".into();
    let raw = plan(3);
    let cases: Vec<(&str, Vec<u8>, [u8; 32])> = vec![
        ("marked", blob_of(&marked), crate::plan::marker(&marked)),
        ("a Master", blob_of(&master), crate::plan::marker(&master)),
        ("a forged link hash", blob_of(&forged), crate::plan::marker(&forged)),
        ("a version this build does not read", blob_of(&v3), crate::plan::marker(&v3)),
        ("a typed name", blob_of(&typed), crate::plan::marker(&typed)),
        ("never washed", blob_of(&raw), crate::plan::marker(&raw)),
        ("another marker than the head's", blob_of(&good), [0x42; 32]),
        ("not deflate", vec![0xff; 300], crate::plan::marker(&good)),
        ("a byte after the body", {
            let mut bytes = crate::plan_keep::encode(&good);
            bytes.push(0);
            crate::plan_keep::deflate(&bytes).into_vec()
        }, crate::plan::marker(&good)),
    ];
    for (what, blob, marker) in cases {
        let mut c = PlanReadClient::default();
        let seq = c.open(CELL, 0, GEN).seq;
        serve(&mut c, seq, marker, &blob, 1);
        assert!(c.verified().is_none(), "{what}");
        assert_eq!(c.stopped_at(CELL), Some(ReadStop::NotKept), "{what}");
    }
}

/// A head out of bounds, for another plaque, or a second head stops the read before anything is reserved; a
/// head for another read is dropped unread.
#[test]
fn a_bad_head_stops_the_read_before_anything_is_allocated() {
    let len_for = |chunks: u16| u32::from(chunks) * CHUNK as u32;
    let bad = [
        ("an empty body", PlanBodyReply::Head { seq: 1, cell: CELL, marker: [1; 32], free: false, len: 0, chunks: 0 }),
        ("past the bound", PlanBodyReply::Head { seq: 1, cell: CELL, marker: [1; 32], free: false, len: MAX_BODY as u32 + 1, chunks: MAX_CHUNKS + 1 }),
        ("too few chunks for its length", PlanBodyReply::Head { seq: 1, cell: CELL, marker: [1; 32], free: false, len: len_for(3), chunks: 2 }),
        ("too many chunks for its length", PlanBodyReply::Head { seq: 1, cell: CELL, marker: [1; 32], free: false, len: len_for(3), chunks: 4 }),
        ("another plaque", PlanBodyReply::Head { seq: 1, cell: [0, 0, 0], marker: [1; 32], free: false, len: 10, chunks: 1 }),
    ];
    for (what, h) in bad {
        let before = reserved();
        let mut c = PlanReadClient::default();
        assert_eq!(c.open(CELL, 0, GEN).seq, 1);
        c.receive(h, 1);
        assert_eq!(c.stopped_at(CELL), Some(ReadStop::LookAgain), "{what}");
        assert_eq!(reserved(), before, "{what}: nothing reserved");
    }
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    c.receive(PlanBodyReply::Head { seq: seq + 1, cell: CELL, marker: [1; 32], free: false, len: 10, chunks: 1 }, 1);
    assert_eq!(c.reading(), Some(CELL), "another read's head is dropped unread");
    c.receive(PlanBodyReply::Head { seq, cell: CELL, marker: [1; 32], free: false, len: 10, chunks: 1 }, 1);
    c.receive(PlanBodyReply::Head { seq, cell: CELL, marker: [1; 32], free: false, len: 10, chunks: 1 }, 1);
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::LookAgain), "a second head");
}

/// Every chunk but the last is exactly `CHUNK` long and they come in order; anything else stops the read, and a
/// chunk for another read is dropped unread.
#[test]
fn a_chunk_of_the_wrong_length_or_order_stops_the_read() {
    // At least three chunks.
    let body = canonical(2_000);
    let blob = blob_of(&body);
    let m = crate::plan::marker(&body);
    let last = (chunk_count(blob.len()) - 1) as u16;
    let cases: Vec<(&str, u16, Vec<u8>)> = vec![
        ("a short middle chunk", 0, blob[..CHUNK - 1].to_vec()),
        ("a long middle chunk", 0, blob[..CHUNK + 1].to_vec()),
        ("out of order", 1, blob[CHUNK..2 * CHUNK].to_vec()),
        ("past the end", last + 1, vec![0; 10]),
    ];
    for (what, index, bytes) in cases {
        let mut c = PlanReadClient::default();
        let seq = c.open(CELL, 0, GEN).seq;
        c.receive(head(seq, m, &blob), 1);
        // Fix round (B4-B9 review): acked on receipt all the same (it has left the host's queue).
        assert_eq!(c.receive(PlanBodyReply::Chunk { seq, index, bytes }, 1), Some(PlanBodyAck { seq, index }), "{what}: acked on receipt");
        assert_eq!(c.stopped_at(CELL), Some(ReadStop::LookAgain), "{what}");
    }
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    assert_eq!(c.receive(PlanBodyReply::Chunk { seq, index: 0, bytes: blob[..CHUNK].to_vec() }, 1), Some(PlanBodyAck { seq, index: 0 }));
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::LookAgain), "a chunk before the head");
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    c.receive(head(seq, m, &blob), 1);
    assert_eq!(c.receive(PlanBodyReply::Chunk { seq: seq + 1, index: 0, bytes: blob[..CHUNK].to_vec() }, 1), Some(PlanBodyAck { seq: seq + 1, index: 0 }));
    assert_eq!(c.reading(), Some(CELL), "another read's chunk is acked and dropped unread");
    // No read open: its chunks are acked on receipt (fix round, B4-B9 review) and nothing is taken.
    let mut idle = PlanReadClient::default();
    let acks = serve(&mut idle, 1, m, &blob, 1);
    assert!(acks.iter().all(Option::is_some), "acked on receipt");
    assert!(idle.verified().is_none() && idle.reading().is_none(), "no read open: nothing taken");
}

#[test]
fn a_quiet_host_times_the_read_out() {
    // Enough chunks (at a quarter of the read's time apart, within the gap) to outlast the read.
    let body = canonical(8_000);
    let blob = blob_of(&body);
    let m = crate::plan::marker(&body);
    // No head within the gap.
    let mut c = PlanReadClient::default();
    c.open(CELL, 100, GEN);
    c.frame(100 + CHUNK_GAP_TICKS, Some(CELL), GEN);
    assert_eq!(c.reading(), Some(CELL), "at the gap: still open");
    c.frame(101 + CHUNK_GAP_TICKS, Some(CELL), GEN);
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::TryAgain));
    // Chunks keep coming, but the whole read runs past its time.
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    c.receive(head(seq, m, &blob), 0);
    let mut now = 0;
    for (i, b) in blob.chunks(CHUNK).enumerate().take(chunk_count(blob.len()) - 1) {
        now = (i as u64 + 1) * (READ_TIMEOUT_TICKS / 4);
        c.receive(PlanBodyReply::Chunk { seq, index: i as u16, bytes: b.to_vec() }, now);
        c.frame(now, Some(CELL), GEN);
        if now > READ_TIMEOUT_TICKS {
            break;
        }
    }
    assert!(now > READ_TIMEOUT_TICKS, "the fixture runs past the read's time");
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::TryAgain));
    assert!(c.verified().is_none());
}

/// The window closing (or moving to another plaque) drops the read and a verified body, saying nothing; a new
/// sign-in drops them and says "Look again".
#[test]
fn the_frame_drops_the_read_when_its_window_or_sign_in_changes() {
    let body = canonical(3);
    let blob = blob_of(&body);
    let m = crate::plan::marker(&body);
    for (what, window, generation, line) in [
        ("closed", None, GEN, None),
        ("another plaque", Some([0, 0, 0]), GEN, None),
        ("signed in as another", Some(CELL), GEN + 1, Some(ReadStop::LookAgain)),
    ] {
        // While reading.
        let mut c = PlanReadClient::default();
        c.open(CELL, 0, GEN);
        c.frame(1, window, generation);
        assert_eq!(c.reading(), None, "{what}: reading");
        assert_eq!(c.stopped_at(CELL), line, "{what}");
        // Verified, waiting for its take.
        let mut c = PlanReadClient::default();
        let seq = c.open(CELL, 0, GEN).seq;
        serve(&mut c, seq, m, &blob, 1);
        assert!(c.verified().is_some());
        c.frame(2, window, generation);
        assert!(c.verified().is_none(), "{what}: verified");
    }
    // An open window at its plaque under the same sign-in keeps it.
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    serve(&mut c, seq, m, &blob, 1);
    c.frame(2, Some(CELL), GEN);
    assert!(c.verified().is_some());
}

#[test]
fn a_refusal_stops_the_read_or_drops_the_body_waiting_for_its_take() {
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    c.receive(PlanBodyReply::None { seq: seq + 1, why: NoBody::RefusedMark.to_wire() }, 1);
    assert_eq!(c.reading(), Some(CELL), "another read's refusal");
    c.receive(PlanBodyReply::None { seq, why: NoBody::RefusedMark.to_wire() }, 1);
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::Refused(NoBody::RefusedMark)));
    assert_eq!(ReadStop::Refused(NoBody::RefusedMark).words(), CopyRefusal::RefusedMark.words());
    let body = canonical(3);
    let seq = c.open(CELL, 0, GEN).seq;
    serve(&mut c, seq, crate::plan::marker(&body), &blob_of(&body), 1);
    assert!(c.verified().is_some());
    c.receive(PlanBodyReply::None { seq, why: NoBody::Changed.to_wire() }, 2);
    assert!(c.verified().is_none(), "the host let the offer go");
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::Refused(NoBody::Changed)));
}

#[test]
fn a_new_read_drops_the_last_and_its_late_replies() {
    let body = canonical(3);
    let blob = blob_of(&body);
    let m = crate::plan::marker(&body);
    let mut c = PlanReadClient::default();
    let first = c.open(CELL, 0, GEN).seq;
    let second = c.open(CELL, 1, GEN).seq;
    assert!(second > first, "read numbers rise");
    let _acked_on_receipt = serve(&mut c, first, m, &blob, 2);
    assert!(c.verified().is_none(), "the first read's replies are dropped (its chunks acked on receipt only)");
    assert_eq!(c.reading(), Some(CELL));
    serve(&mut c, second, m, &blob, 3);
    assert_eq!(c.verified().map(|v| v.seq), Some(second));
}

/// Fix round (B4-B9 review) — a chunk is acked on RECEIPT, whatever becomes of it: the ack is the host's proof
/// that the chunk has left its queue, so a chunk of a read that was dropped (the window closed, a death) or of
/// no read at all is still acked, and the host's credit for it comes back.
#[test]
fn every_chunk_is_acked_on_receipt_even_after_its_read_ended() {
    let body = canonical(2_000);
    let blob = blob_of(&body);
    assert!(chunk_count(blob.len()) >= 3);
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    c.receive(head(seq, crate::plan::marker(&body), &blob), 1);
    assert_eq!(c.receive(PlanBodyReply::Chunk { seq, index: 0, bytes: blob[..CHUNK].to_vec() }, 1), Some(PlanBodyAck { seq, index: 0 }));
    c.cancel();
    assert_eq!(
        c.receive(PlanBodyReply::Chunk { seq, index: 1, bytes: blob[CHUNK..2 * CHUNK].to_vec() }, 2),
        Some(PlanBodyAck { seq, index: 1 }),
        "a dropped read's chunk is still acked"
    );
    assert_eq!(
        c.receive(PlanBodyReply::Chunk { seq: seq + 9, index: 0, bytes: vec![1; 10] }, 2),
        Some(PlanBodyAck { seq: seq + 9, index: 0 }),
        "and a chunk of no read here (the host credits only what it sent)"
    );
    assert!(c.verified().is_none() && c.reading().is_none(), "nothing of them is taken");
}

/// Fix round (B4-B9 review; plan §5.2 step 2) — once the head has come, a read the window cannot take stops at
/// once, before the paid body streams: paid and no paper says "You need Blueprint Paper"; no free bag slot says
/// "Make room for the Plan first". A free copy needs no paper.
#[test]
fn a_read_the_window_cannot_take_stops_at_its_head() {
    let body = canonical(600);
    let blob = blob_of(&body);
    let m = crate::plan::marker(&body);
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    c.check_head(false, true);
    assert_eq!(c.reading(), Some(CELL), "no head yet: nothing to judge");
    c.receive(head(seq, m, &blob), 1);
    c.check_head(false, true);
    assert_eq!(c.reading(), None, "paid, no paper: stopped before the body");
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::NeedPaper));
    assert_eq!(ReadStop::NeedPaper.words(), crate::plan_copy::CopyRefusal::NoPaper.words());
    let seq = c.open(CELL, 2, GEN).seq;
    c.receive(PlanBodyReply::Head { seq, cell: CELL, marker: m, free: true, len: blob.len() as u32, chunks: chunk_count(blob.len()) as u16 }, 3);
    c.check_head(false, true);
    assert_eq!(c.reading(), Some(CELL), "a free copy needs no paper");
    c.check_head(true, false);
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::NoRoom), "no room: stopped");
}

/// Fix round 2 (recheck) — the head is judged the moment it arrives, before any chunk in the same poll: a paid
/// one-chunk Plan whose head and chunk come together is never inflated or verified for a window with no paper,
/// and a read the client stops itself is told to the host (a cancel), once; a refusal from the host is not.
#[test]
fn a_head_is_judged_before_its_chunks_and_a_local_stop_is_cancelled() {
    let body = canonical(3);
    let blob = blob_of(&body);
    assert_eq!(chunk_count(blob.len()), 1);
    let m = crate::plan::marker(&body);
    let mut c = PlanReadClient::default();
    c.set_window(false, true);
    let seq = c.open(CELL, 0, GEN).seq;
    let acks = serve(&mut c, seq, m, &blob, 1);
    assert_eq!(acks, vec![Some(PlanBodyAck { seq, index: 0 })], "the chunk is still acked");
    assert!(c.verified().is_none(), "never verified without paper");
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::NeedPaper));
    assert_eq!(c.take_cancels(), vec![seq], "the host is told to stop");
    assert!(c.take_cancels().is_empty(), "once");
    // A refusal from the host needs no cancel.
    c.set_window(true, true);
    let seq = c.open(CELL, 2, GEN).seq;
    c.receive(PlanBodyReply::None { seq, why: NoBody::Changed.to_wire() }, 3);
    assert!(c.take_cancels().is_empty());
    // A window closed mid-read: cancelled.
    let seq = c.open(CELL, 4, GEN).seq;
    c.frame(5, None, GEN);
    assert_eq!(c.take_cancels(), vec![seq]);
}

/// Fix round 3 (recheck minor) — a verified body dropped without its take (the window closed or moved, a new
/// sign-in, a new read, the take gate stopping it) tells the host, so its offer goes; so does a body that failed
/// its check. A body handed to the take, or one the host let go, sends nothing.
#[test]
fn a_verified_body_dropped_without_its_take_is_cancelled() {
    let body = canonical(3);
    let blob = blob_of(&body);
    let m = crate::plan::marker(&body);
    let verified = |c: &mut PlanReadClient| {
        let seq = c.open(CELL, 0, GEN).seq;
        serve(c, seq, m, &blob, 1);
        assert!(c.verified().is_some());
        let _ = c.take_cancels();
        seq
    };
    for (what, window, generation) in [("closed", None, GEN), ("another plaque", Some([0, 0, 0]), GEN), ("signed in as another", Some(CELL), GEN + 1)] {
        let mut c = PlanReadClient::default();
        let seq = verified(&mut c);
        c.frame(2, window, generation);
        assert_eq!(c.take_cancels(), vec![seq], "{what}");
    }
    let mut c = PlanReadClient::default();
    let seq = verified(&mut c);
    c.open(CELL, 3, GEN);
    assert_eq!(c.take_cancels(), vec![seq], "a new read");
    let mut c = PlanReadClient::default();
    let seq = verified(&mut c);
    c.abandon_verified();
    assert_eq!(c.take_cancels(), vec![seq], "the take gate stopped it");
    let mut c = PlanReadClient::default();
    let _ = verified(&mut c);
    assert!(c.take_verified().is_some());
    assert!(c.take_cancels().is_empty(), "handed to the take: no cancel");
    let mut c = PlanReadClient::default();
    let seq = verified(&mut c);
    c.receive(PlanBodyReply::None { seq, why: NoBody::Changed.to_wire() }, 2);
    assert!(c.take_cancels().is_empty(), "the host let it go: no cancel");
    // A body that fails its check.
    let other = canonical(4);
    let mut c = PlanReadClient::default();
    let seq = c.open(CELL, 0, GEN).seq;
    serve(&mut c, seq, crate::plan::marker(&other), &blob, 1);
    assert_eq!(c.stopped_at(CELL), Some(ReadStop::NotKept));
    assert_eq!(c.take_cancels(), vec![seq], "a failed check");
}
