//! Tier 3 S6b-2 (Agent 1b) — packet 86 through the real ingress: a real dedicated `HostedServer`, signed joiners
//! over the channel transport, and a server-side tap that records every tag-86 reply (and can hold the seat's
//! queue at the headroom). Plan final §3.2 to §3.4, §10, §R.A1, §R.A2.

use super::build::JUDGE_READY;
use super::*;
use crate::hosted_server::plan_body::QUEUE_HEADROOM;
use crate::hosted_server::HostedServer;
use crate::plan::{CapturedCell, DevelopState, PlanData, PlanKind, PlanLicense};
use crate::plan_upload_wire::{PlanUploadDown, PlanUploadUp, UploadRefusal, CHUNK, MAX_BODY};
use crate::protocol::{self, PacketType};
use crate::save::WorldsRootGuard;
use crate::test_integration::places_joined::{cell_beside, rig, settle};
use crate::test_integration::push_joiner::Joiner;
use crate::transport::{Packet, ServerTransport};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

type Seen = Arc<Mutex<Vec<PlanUploadDown>>>;
type Outcomes = Arc<Mutex<Vec<protocol::ItemActionOutcomePacket>>>;

#[path = "plan_build_tests.rs"]
mod build;

#[path = "plan_capture_tests.rs"]
mod capture;

/// The seat's server transport, tapped: every tag-86 frame sent is recorded; `queued` is what it reports.
struct Cap {
    inner: Box<dyn ServerTransport>,
    seen: Seen,
    outcomes: Outcomes,
    queued: Arc<AtomicUsize>,
}

impl ServerTransport for Cap {
    fn send_to_client(&self, data: &[u8]) {
        match protocol::deserialize_header(data) {
            Some((PacketType::PlanUpload, payload)) => self.seen.lock().unwrap().push(protocol::safe_deserialize(payload).expect("a tag-86 reply decodes")),
            Some((PacketType::ItemActionOutcome, payload)) => self.outcomes.lock().unwrap().push(protocol::safe_deserialize(payload).expect("an outcome decodes")),
            _ => {}
        }
        self.inner.send_to_client(data);
    }
    fn try_recv_from_client(&self) -> Option<Packet> {
        self.inner.try_recv_from_client()
    }
    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
    fn queued_bytes(&self) -> Option<usize> {
        Some(self.queued.load(Ordering::Relaxed))
    }
}

struct Up {
    j: Joiner,
    seen: Seen,
    outcomes: Outcomes,
    queued: Arc<AtomicUsize>,
    /// A lending host's own world and ECS: `run` lends them to the server for every tick.
    host: Option<crate::sim_lend::OwnedSimParts>,
}

impl Up {
    fn tap(hs: &mut HostedServer, j: Joiner) -> Self {
        let (seen, queued): (Seen, _) = (Default::default(), Arc::new(AtomicUsize::new(0)));
        let outcomes: Outcomes = Default::default();
        let inner = std::mem::replace(&mut hs.transports[j.slot], Box::new(crate::transport::ClosedTransport));
        hs.transports[j.slot] = Box::new(Cap { inner, seen: seen.clone(), outcomes: outcomes.clone(), queued: queued.clone() });
        Up { j, seen, outcomes, queued, host: None }
    }
    fn send(&self, up: &PlanUploadUp) {
        self.j.rc.send_raw(&protocol::serialize_packet(PacketType::PlanUpload, up));
    }
    fn take(&self) -> Vec<PlanUploadDown> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

fn run(hs: &mut HostedServer, us: &mut [&mut Up], n: u32) {
    for _ in 0..n {
        for u in us.iter_mut() {
            u.j.ack();
        }
        match us.iter_mut().find_map(|u| u.host.as_mut()) {
            Some(host) => host.lend_tick(hs),
            None => hs.tick(),
        }
        for u in us.iter_mut() {
            u.j.take_in();
        }
    }
}

fn setup(tag: &str) -> (WorldsRootGuard, HostedServer, Up) {
    let (g, mut hs, j, _) = rig(&format!("pu-{tag}"), true);
    let u = Up::tap(&mut hs, j);
    (g, hs, u)
}

/// Another signed joiner, tapped, standing where slot `at` stands.
fn another(hs: &mut HostedServer, at: usize, secret: u8) -> Up {
    let mut j = Joiner::join_signed(hs, 2, [secret; 32]);
    settle(&mut j, hs);
    hs.server.players[j.slot].player.pos = hs.server.players[at].player.pos;
    Up::tap(hs, j)
}

fn build_head(hs: &HostedServer, u: &Up, seq: u32, len: u32, form_marker: [u8; 32]) -> PlanUploadUp {
    let a = cell_beside(hs, u.j.slot, 2, 0, 0);
    let chunks = crate::plan_upload_wire::chunk_count(len as usize) as u16;
    PlanUploadUp::Head(UploadHead {
        seq,
        purpose: UploadPurpose::Build { anchor: [a.0, a.1, a.2], rot: 0, hotbar_slot: 0 },
        form_marker,
        len,
        chunks,
    })
}

fn far_head(hs: &HostedServer, u: &Up, seq: u32) -> PlanUploadUp {
    let mut h = build_head(hs, u, seq, 100, [0; 32]);
    if let PlanUploadUp::Head(UploadHead { purpose: UploadPurpose::Build { anchor, .. }, .. }) = &mut h {
        anchor[0] += 100;
    }
    h
}

fn nones(r: &[PlanUploadDown]) -> Vec<(u32, UploadRefusal)> {
    r.iter().filter_map(|d| if let PlanUploadDown::None { seq, why, .. } = d { Some((*seq, UploadRefusal::from_wire(*why))) } else { None }).collect()
}

fn acks(r: &[PlanUploadDown]) -> usize {
    r.iter().filter(|d| matches!(d, PlanUploadDown::Ack { .. })).count()
}

/// A small Plan in its file form, deflated as the client sends it, and its form marker.
fn body() -> (Vec<u8>, [u8; 32]) {
    body_of(
        (2, 1, 1),
        vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 },
        ],
    )
}

/// A Plan of `cells` in a `(width, depth, height)` box, in its file form as the client sends it, and its form marker.
fn body_of((width, depth, height): (u8, u8, u8), cells: Vec<CapturedCell>) -> (Vec<u8>, [u8; 32]) {
    let plan = PlanData {
        mark: None,
        version: 1,
        name: String::new(),
        author_npub: String::new(),
        license: PlanLicense::default(),
        derivation_chain: Vec::new(),
        is_master: false,
        width,
        depth,
        height,
        cells,
        authored_in: "survival".into(),
        develop_state: DevelopState::Developed,
        kind: PlanKind::Building,
        marker: None,
    };
    let incoming = crate::plan_file::Incoming { plan: crate::plan_file::file_form(&plan, &[]), mark: None, ancestors: Vec::new() };
    let form = crate::plan::marker(&incoming.plan);
    (crate::plan_keep::deflate(&bincode::serialize(&incoming).unwrap()).to_vec(), form)
}

/// Send `blob` as upload `seq`, a chunk a tick, and tick until it is admitted.
fn upload(hs: &mut HostedServer, u: &mut Up, seq: u32, blob: &[u8], form: [u8; 32]) {
    u.send(&build_head(hs, u, seq, blob.len() as u32, form));
    run(hs, &mut [u], 1);
    for (index, bytes) in blob.chunks(CHUNK).enumerate() {
        u.send(&PlanUploadUp::Chunk { seq, index: index as u16, bytes: bytes.to_vec() });
        run(hs, &mut [u], 1);
    }
    run(hs, &mut [u], 2);
}

struct Judge;
impl Judge {
    fn ready(rows: Vec<(u16, u32)>) -> Self {
        JUDGE_READY.with(|r| *r.borrow_mut() = Some(rows));
        Judge
    }
}
impl Drop for Judge {
    fn drop(&mut self) {
        JUDGE_READY.with(|r| *r.borrow_mut() = None);
    }
}

#[test]
fn an_upload_sender_that_ignores_credit_is_closed() {
    let (_g, mut hs, mut u) = setup("credit");
    let len = (5 * CHUNK + 1) as u32;
    u.send(&build_head(&hs, &u, 1, len, [0; 32]));
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(hs.upload_charged_for_test(), len as usize, "the head reserves its len");
    for index in 0..5u16 {
        u.send(&PlanUploadUp::Chunk { seq: 1, index, bytes: vec![7; CHUNK] });
    }
    run(&mut hs, &mut [&mut u], 1);
    let r = u.take();
    assert_eq!(acks(&r), 4, "four chunks a tick");
    assert_eq!(nones(&r), vec![(1, UploadRefusal::Malformed)], "the fifth is a strike");
    assert_eq!(hs.upload_charged_for_test(), 0, "the upload ended and its bytes came back");
    assert_eq!(hs.upload_seat_for_test(u.j.slot).map(|s| s.strikes), Some(1));
}

#[test]
fn rejected_heads_cost_attempts_and_no_work() {
    let (_g, mut hs, mut u) = setup("attempts");
    for seq in 1..=7 {
        u.send(&far_head(&hs, &u, seq));
        run(&mut hs, &mut [&mut u], 1);
    }
    let mut want: Vec<_> = (1..=6).map(|s| (s, UploadRefusal::OutOfReach)).collect();
    want.push((7, UploadRefusal::Busy));
    assert_eq!(nones(&u.take()), want, "six attempts, then Busy");
    assert_eq!(hs.upload_decodes_for_test().1, 0, "no body was inflated");
    assert_eq!(hs.upload_charged_for_test(), 0);
}

#[test]
fn three_strikes_silence_the_seat() {
    let (_g, mut hs, mut u) = setup("strikes");
    for seq in 1..=3 {
        u.send(&build_head(&hs, &u, seq, MAX_BODY as u32 + 1, [0; 32]));
        run(&mut hs, &mut [&mut u], 1);
    }
    assert_eq!(nones(&u.take()), (1..=3).map(|s| (s, UploadRefusal::TooLarge)).collect::<Vec<_>>());
    let decodes = hs.upload_decodes_for_test().0;
    for seq in 10..110 {
        u.send(&build_head(&hs, &u, seq, 100, [0; 32]));
        run(&mut hs, &mut [&mut u], 1);
    }
    assert!(u.take().is_empty(), "100 heads, no reply");
    assert_eq!(hs.upload_decodes_for_test().0, decodes, "and no decode");
}

#[test]
fn a_slow_reader_never_grows_the_reply_queue() {
    let (_g, mut hs, mut u) = setup("slow");
    let len = (2 * CHUNK) as u32;
    u.send(&build_head(&hs, &u, 1, len, [0; 32]));
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(hs.upload_charged_for_test(), len as usize);
    u.queued.store(QUEUE_HEADROOM, Ordering::Relaxed);
    u.send(&PlanUploadUp::Chunk { seq: 1, index: 0, bytes: vec![1; CHUNK] });
    run(&mut hs, &mut [&mut u], 3);
    assert!(u.take().is_empty(), "nothing goes past the headroom");
    assert_eq!(hs.upload_charged_for_test(), 0, "the upload was dropped and its bytes released");
    assert_eq!(hs.upload_seat_for_test(u.j.slot).map(|s| s.strikes), Some(0), "not a strike");
}

#[test]
fn frames_past_the_tick_cap_are_not_decoded_at_the_ingress() {
    let (_g, mut hs, mut u) = setup("tick-cap");
    for seq in 1..=20 {
        u.send(&far_head(&hs, &u, seq));
    }
    let before = hs.upload_decodes_for_test().0;
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(hs.upload_decodes_for_test().0 - before, 1, "one head a tick is decoded; the rest stop at the gate");
}

#[test]
fn retained_bytes_follow_the_upload_len_across_seats() {
    let (_g, mut hs, mut a) = setup("retained");
    let at = a.j.slot;
    let mut others: Vec<Up> = (0..4).map(|k| another(&mut hs, at, 0x71 + k)).collect();
    let full = MAX_BODY as u32;
    a.send(&build_head(&hs, &a, 1, full, [0; 32]));
    for o in others.iter().take(3) {
        o.send(&build_head(&hs, o, 1, full, [0; 32]));
    }
    let mut all: Vec<&mut Up> = std::iter::once(&mut a).chain(others.iter_mut()).collect();
    run(&mut hs, &mut all, 1);
    assert_eq!(hs.upload_charged_for_test(), 4 * full as usize, "four seats at 1 MiB");
    let fifth = &others[3];
    fifth.send(&build_head(&hs, fifth, 1, 1, [0; 32]));
    let mut all: Vec<&mut Up> = std::iter::once(&mut a).chain(others.iter_mut()).collect();
    run(&mut hs, &mut all, 1);
    assert_eq!(nones(&others[3].take()), vec![(1, UploadRefusal::Busy)], "a fifth is Busy");
    a.send(&PlanUploadUp::Cancel { seq: 1 });
    let mut all: Vec<&mut Up> = std::iter::once(&mut a).chain(others.iter_mut()).collect();
    run(&mut hs, &mut all, 1);
    assert_eq!(hs.upload_charged_for_test(), 3 * full as usize, "a cancel releases its len");
    assert!(a.take().is_empty(), "a cancel has no reply");
}

#[test]
fn retained_bytes_follow_the_admitted_body() {
    let (_g, mut hs, mut u) = setup("admitted");
    let _judge = Judge::ready(vec![(1, 5), (4, 2)]);
    let (blob, form) = body();
    upload(&mut hs, &mut u, 1, &blob, form);
    let r = u.take();
    let Some(PlanUploadDown::Ready { seq: 1, marker, rows }) = r.iter().find(|d| matches!(d, PlanUploadDown::Ready { .. })).cloned() else {
        panic!("no Ready in {r:?}")
    };
    assert_eq!(rows.0, vec![(1, 5), (4, 2)]);
    let offer = hs.upload_seat_for_test(u.j.slot).and_then(|s| s.offer.clone()).expect("an offer");
    assert_eq!(offer.marker, marker);
    let charge = crate::plan_wash::encoded_len(&offer.plan) as usize + 2 * QUOTE_ROW_CHARGE;
    assert_eq!(hs.upload_charged_for_test(), charge, "the admitted body's charge, not the upload's len");
    assert_eq!(hs.take_build_offer(u.j.slot).map(|o| o.reserved), Some(charge));
    assert_eq!(hs.upload_charged_for_test(), 0, "released at spend");
    upload(&mut hs, &mut u, 2, &blob, form);
    assert!(hs.upload_charged_for_test() > 0);
    run(&mut hs, &mut [&mut u], BUILD_OFFER_TICKS as u32 + 2);
    assert_eq!(hs.upload_charged_for_test(), 0, "released at expiry");
}

/// Rewritten by Agent 2a-finish from 1b's stub-era `a_build_before_the_judge_lands_is_not_now_and_holds_nothing`:
/// the real judge refuses an admitted body (here its anchor is the joiner's own feet cell, a `Placement`), and a
/// refusal after admission holds nothing.
#[test]
fn a_build_the_judge_refuses_after_admission_holds_nothing() {
    let (_g, mut hs, mut u) = setup("judge-refuses");
    let (blob, form) = body();
    upload(&mut hs, &mut u, 1, &blob, form);
    let r = u.take();
    assert_eq!(acks(&r), blob.len().div_ceil(CHUNK));
    assert_eq!(nones(&r), vec![(1, UploadRefusal::Placement)]);
    assert!(hs.upload_seat_for_test(u.j.slot).and_then(|s| s.offer.as_ref()).is_none(), "no offer");
    assert_eq!(hs.upload_decodes_for_test().1, 1, "admitted once");
    assert_eq!(hs.upload_charged_for_test(), 0);
}

#[test]
fn a_body_with_the_wrong_form_marker_is_a_strike() {
    let (_g, mut hs, mut u) = setup("wrong-marker");
    let (blob, _) = body();
    upload(&mut hs, &mut u, 1, &blob, [9; 32]);
    assert_eq!(nones(&u.take()), vec![(1, UploadRefusal::WrongMarker)]);
    assert_eq!(hs.upload_seat_for_test(u.j.slot).map(|s| s.strikes), Some(1));
}

#[test]
fn heads_answer_not_now_sign_in_and_capture_without_a_pending_capture() {
    let (_g, mut hs, mut u) = setup("not-now");
    let slot = u.j.slot;
    let capture = |seq, mint_seq| PlanUploadUp::Head(UploadHead { seq, purpose: UploadPurpose::Capture { mint_seq }, form_marker: [0; 32], len: 10, chunks: 1 });
    u.send(&capture(1, 5));
    run(&mut hs, &mut [&mut u], 1);
    hs.server.players[slot].inventory_mode = crate::action_identity::InventoryMode::Strict;
    u.send(&build_head(&hs, &u, 2, 10, [0; 32]));
    run(&mut hs, &mut [&mut u], 1);
    hs.server.players[slot].inventory_mode = crate::action_identity::InventoryMode::Mirror;
    hs.server.players[slot].verified_pubkey = None;
    u.send(&build_head(&hs, &u, 3, 10, [0; 32]));
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(nones(&u.take()), vec![(1, UploadRefusal::NotNow), (2, UploadRefusal::NotNow), (3, UploadRefusal::SignIn)]);
    let seat = hs.upload_seat_for_test(slot).unwrap();
    assert_eq!(seat.bucket.clone().try_take(UPLOADS_DEEP, hs.server_tick), true, "none of them spent an attempt");
}

#[test]
fn a_capture_upload_with_its_pending_capture_is_taken_once() {
    let (_g, mut hs, mut u) = setup("capture");
    let slot = u.j.slot;
    let seat = hs.upload_seat_mut_for_test(slot).unwrap();
    let (attach_gen, life) = (seat.attach_gen, seat.life);
    seat.pending.push(PendingCapture { attach_gen, life, mint_seq: 5, design_hash: [0; 32], at: 0 });
    assert_eq!(hs.upload_charged_for_test(), PENDING_CHARGE);
    let (blob, form) = body();
    u.send(&PlanUploadUp::Head(UploadHead { seq: 1, purpose: UploadPurpose::Capture { mint_seq: 5 }, form_marker: form, len: blob.len() as u32, chunks: 1 }));
    run(&mut hs, &mut [&mut u], 1);
    u.send(&PlanUploadUp::Chunk { seq: 1, index: 0, bytes: blob.clone() });
    run(&mut hs, &mut [&mut u], 3);
    let r = u.take();
    assert!(r.contains(&PlanUploadDown::Taken { seq: 1 }), "{r:?}");
    assert_eq!(hs.upload_charged_for_test(), 0, "the pending capture is spent");
}

// ── Freeze (plan final §10, §R.A2) ─────────────────────────────────

/// Put `ups` in slot `slot`'s inbound queue, in order, ahead of anything there (as frames already received).
fn queue(hs: &mut HostedServer, slot: usize, ups: Vec<PlanUploadUp>) {
    for up in ups.iter().rev() {
        hs.inbound[slot].push_front(protocol::serialize_packet(PacketType::PlanUpload, up));
    }
}

#[test]
fn a_freeze_fill_of_seven_heads_sends_one_reply() {
    let (_g, mut hs, mut u) = setup("fill-seven");
    let slot = u.j.slot;
    let heads = (1..=7).map(|seq| far_head(&hs, &u, seq)).collect();
    queue(&mut hs, slot, heads);
    hs.absorb_plan_uploads_for_test(slot);
    assert_eq!(hs.inbound[slot].len(), 0, "nothing tag-86 remains queued");
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(nones(&u.take()), vec![(7, UploadRefusal::NotNow)], "one NotNow for the seat");
    assert_eq!(hs.upload_seat_for_test(slot).map(|s| s.retired_floor), Some(7));
    assert_eq!(hs.upload_decodes_for_test().0, 0, "read by the prefix only");
}

#[test]
fn a_head_absorbed_in_a_fill_is_never_served_after() {
    let (_g, mut hs, mut u) = setup("fill-abort");
    let slot = u.j.slot;
    let head = build_head(&hs, &u, 4, 10, [0; 32]);
    queue(&mut hs, slot, vec![head]);
    hs.absorb_plan_uploads_for_test(slot);
    let _ = u.take();
    u.send(&build_head(&hs, &u, 4, 10, [0; 32]));
    run(&mut hs, &mut [&mut u], 2);
    assert!(u.take().is_empty(), "the retired seq is dropped at the gate");
    assert!(hs.upload_seat_for_test(slot).is_some_and(|s| s.live.is_none()));
}

#[test]
fn a_cancel_before_its_head_in_a_fill_retires_both() {
    let (_g, mut hs, mut u) = setup("fill-cancel");
    let slot = u.j.slot;
    let head = build_head(&hs, &u, 3, 10, [0; 32]);
    queue(&mut hs, slot, vec![PlanUploadUp::Cancel { seq: 3 }, head, PlanUploadUp::Chunk { seq: 3, index: 0, bytes: vec![0; 10] }]);
    hs.absorb_plan_uploads_for_test(slot);
    assert_eq!(hs.inbound[slot].len(), 0);
    assert_eq!(hs.upload_seat_for_test(slot).map(|s| (s.retired_floor, s.live.is_some())), Some((3, false)));
}

#[test]
fn the_freeze_retires_every_upload_offer_and_pending_capture() {
    let (_g, mut hs, mut u) = setup("freeze");
    let slot = u.j.slot;
    u.send(&build_head(&hs, &u, 1, 100, [0; 32]));
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(hs.upload_charged_for_test(), 100);
    hs.freeze_plan_uploads_for_test();
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(nones(&u.take()), vec![(1, UploadRefusal::NotNow)]);
    assert_eq!(hs.upload_charged_for_test(), 0);
    assert_eq!(hs.upload_seat_for_test(slot).map(|s| s.retired_floor), Some(1));
}

#[test]
fn a_released_seat_holds_nothing() {
    let (_g, mut hs, mut u) = setup("release");
    u.send(&build_head(&hs, &u, 1, 100, [0; 32]));
    run(&mut hs, &mut [&mut u], 1);
    assert_eq!(hs.upload_charged_for_test(), 100);
    hs.release_slot_for_test(u.j.slot);
    assert_eq!(hs.upload_charged_for_test(), 0);
    assert!(hs.upload_seat_for_test(u.j.slot).is_none());
}

#[test]
fn a_plan_build_press_spends_the_offer() {
    let (_g, mut hs, mut u) = setup("press");
    let _judge = Judge::ready(Vec::new());
    let (blob, form) = body();
    upload(&mut hs, &mut u, 1, &blob, form);
    assert!(hs.upload_charged_for_test() > 0);
    let marker = hs.upload_seat_for_test(u.j.slot).and_then(|s| s.offer.as_ref()).map(|o| o.marker).unwrap();
    let a = cell_beside(&hs, u.j.slot, 2, 0, 0);
    let action = protocol::ItemAction::PlanBuild { upload_seq: 1, anchor: [a.0, a.1, a.2], rot: 0, marker, hotbar_slot: 0, quote: crate::plan_upload_wire::quote_digest(&[]) };
    let pkt = protocol::ItemActionPacket { seq: 1, action, events_applied: 0, hand: crate::hands::Hand::Main };
    u.j.rc.send_item_action(&pkt);
    run(&mut hs, &mut [&mut u], 2);
    assert_eq!(hs.upload_charged_for_test(), 0, "the press spent the offer (BRIDGE: LookAgain until Agent 2's serve)");
}

/// S6b-2 fix F1 (review major 2) — a verified marked copy taken in a friend's world keeps its mark row through
/// the take (`plan_copy::receive_marked_rows`, recorded in the seat's tables as `plan_take_game` does), so its
/// later upload for a Build is still marked: in file form, the key in `Incoming.mark` only, admitted with its
/// mark (never `NotFileForm`).
#[test]
fn a_marked_copy_taken_then_uploaded_for_a_build_keeps_its_mark() {
    let (_g, mut hs, mut u) = setup("marked-copy");
    let _judge = Judge::ready(vec![(1, 1), (4, 1)]);
    // The body a host's packet 81 hands a marked copy: file form, the mark beside it.
    let mut b = [0u8; 32];
    b[0] = 5;
    b[31] = 1;
    let secret = crate::plan_mark::MarkSecret::from_bytes(b);
    let mut kept = PlanData::from_imported(
        "Kept".into(),
        2,
        1,
        1,
        vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: crate::block::OAK_PLANKS, meta: 0 },
        ],
    );
    kept.authored_in = "survival".into();
    kept.version = crate::plan::MARKED_PLAN_VERSION;
    kept.set_mark(secret.key().unwrap());
    let file = crate::plan_file::file_form(&kept, &[]);
    let m = crate::plan_mark::sign_mark(&secret, &crate::plan_wash::design_hash(&file)).unwrap();
    let sent = crate::plan_file::Incoming { plan: file, mark: Some(m), ancestors: Vec::new() };
    // The head names the body as the host keeps it (admitted: washed, its key set), not the file form on the wire.
    let head_marker = crate::plan::marker(&crate::plan_file::admit(sent.clone()).expect("admits").plan);
    // The client's receive and take.
    let (copy, (key, row)) = crate::plan_copy::receive_marked_rows(sent, head_marker, false).expect("a verified marked copy");
    assert_eq!((copy.mark, key), (Some(m.key), m.key));
    let mut seat_tables = crate::plan_tables::PlanTables::default();
    seat_tables.marks.insert(key, row);
    // Its upload for a Build.
    let (blob, form) = crate::plan_file::upload_body(&copy, &seat_tables).expect("an upload body");
    upload(&mut hs, &mut u, 1, &blob, form);
    let r = u.take();
    assert!(nones(&r).is_empty(), "admitted, not refused: {r:?}");
    assert!(r.iter().any(|d| matches!(d, PlanUploadDown::Ready { seq: 1, .. })), "a Ready: {r:?}");
    let offer = hs.upload_seat_for_test(u.j.slot).and_then(|s| s.offer.clone()).expect("an offer");
    assert_eq!(offer.mark, Some(m), "the offer keeps the copy's mark");
    // Without the row (the take dropped it) the same copy goes unmarked.
    let (blob, form) = crate::plan_file::upload_body(&copy, &crate::plan_tables::PlanTables::default()).unwrap();
    upload(&mut hs, &mut u, 2, &blob, form);
    let offer = hs.upload_seat_for_test(u.j.slot).and_then(|s| s.offer.clone()).expect("an offer");
    assert_eq!(offer.mark, None);
}
