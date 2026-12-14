//! Tier 3 S6b-1 (B3) — packet 81 on a REAL dedicated `HostedServer` and real `RemoteClient`s over the channel
//! transport (rig D): a joiner's read of a plaque's Plan, the host's budgets and the one-use offer. The client
//! half (B5) is not built yet, so each joiner's transport is tapped: every tag-81 frame it receives is copied
//! out, and a read is sent as raw bytes.

use super::*;
use crate::plan::{marker, ArchitectPlaqueData, CapturedCell, DerivationLink, DevelopState, PlanData, PlanKind, PlanLicense};
use crate::plan_body_wire::{NoBody, PlanBodyReply, PlanBodyRequest, CHUNK};
use crate::plan_mark::{Mark, MarkKey};
use crate::save::WorldsRootGuard;
use crate::test_integration::places_joined::{cell_beside, rig, settle};
use crate::test_integration::push_joiner::Joiner;
use crate::transport::{ClientTransport, Packet, ServerTransport};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

type Seen = Arc<Mutex<Vec<PlanBodyReply>>>;
type Grants = Arc<Mutex<Vec<protocol::InventoryGrantPacket>>>;

/// Links in a large body: its canonical copy deflates to several hundred KiB (tens of chunks).
const BIG: usize = 13_000;

/// A client transport that copies out every tag-81 frame it receives (and passes it on), and acks each chunk
/// as the client does once it has checked it (unless `acks` is off).
struct Tap {
    inner: Box<dyn ClientTransport>,
    seen: Seen,
    grants: Grants,
    acks: Arc<AtomicBool>,
    /// The next tag-81 ack goes through though acks are off (a test's own forged or late ack).
    pass: Arc<AtomicBool>,
    /// The client's own acks go through though the tap's are off (the client-read tests).
    client: Arc<AtomicBool>,
}

impl ClientTransport for Tap {
    fn send_to_server(&self, data: &[u8]) {
        // With acks off, the client's own receipt acks (fix round: it acks every chunk) are held back too, so
        // a seat that never acks can be played; a test's `ack_as` passes.
        if !self.acks.load(Ordering::Relaxed)
            && !self.client.load(Ordering::Relaxed)
            && matches!(protocol::deserialize_header(data), Some((PacketType::PlanBody, payload)) if payload.len() == 6)
            && !self.pass.swap(false, Ordering::Relaxed)
        {
            return;
        }
        self.inner.send_to_server(data);
    }
    fn try_recv_from_server(&self) -> Option<Packet> {
        let p = self.inner.try_recv_from_server()?;
        match protocol::deserialize_header(&p) {
            Some((PacketType::PlanBody, payload)) => {
                let reply: PlanBodyReply = protocol::safe_deserialize(payload).expect("a tag-81 reply decodes");
                if let PlanBodyReply::Chunk { seq, index, .. } = reply
                    && self.acks.load(Ordering::Relaxed)
                {
                    let ack = crate::plan_body_wire::PlanBodyAck { seq, index };
                    self.inner.send_to_server(&protocol::serialize_packet(PacketType::PlanBody, &ack));
                }
                self.seen.lock().unwrap().push(reply);
            }
            Some((PacketType::InventoryGrant, payload)) => {
                self.grants.lock().unwrap().push(protocol::safe_deserialize(payload).expect("a grant decodes"));
            }
            _ => {}
        }
        Some(p)
    }
    fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
}

/// A server transport whose queue a test sets (`queued_bytes`), and which counts what it was sent.
struct Slow {
    inner: Box<dyn ServerTransport>,
    queued: Arc<AtomicUsize>,
}

impl ServerTransport for Slow {
    fn send_to_client(&self, data: &[u8]) {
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

struct Reader {
    j: Joiner,
    seen: Seen,
    grants: Grants,
    acks: Arc<AtomicBool>,
    pass: Arc<AtomicBool>,
    client: Arc<AtomicBool>,
    seq: u32,
}

impl Reader {
    fn tap(mut j: Joiner) -> Self {
        let seen: Seen = Default::default();
        let grants: Grants = Default::default();
        let acks = Arc::new(AtomicBool::new(true));
        let pass = Arc::new(AtomicBool::new(false));
        let client = Arc::new(AtomicBool::new(false));
        let (s, g, k, p, c) = (seen.clone(), grants.clone(), acks.clone(), pass.clone(), client.clone());
        j.rc.wrap_transport_for_test(move |inner| Box::new(Tap { inner, seen: s, grants: g, acks: k, pass: p, client: c }));
        Reader { j, seen, grants, acks, pass, client, seq: 0 }
    }
    /// Ack each chunk as it arrives (the client's way), or not (a seat that stops acking).
    fn acks(&self, on: bool) {
        self.acks.store(on, Ordering::Relaxed);
    }
    /// The tap's acks off, the client's own on: the client's read carries itself.
    fn client_acks_only(&self) {
        self.acks.store(false, Ordering::Relaxed);
        self.client.store(true, Ordering::Relaxed);
    }
    /// Send an ack as a modified client could.
    fn ack_as(&mut self, seq: u32, index: u16) {
        let ack = crate::plan_body_wire::PlanBodyAck { seq, index };
        self.pass.store(true, Ordering::Relaxed);
        self.j.rc.send_raw(&protocol::serialize_packet(PacketType::PlanBody, &ack));
    }
    fn read(&mut self, cell: (i32, i32, i32)) -> u32 {
        self.seq += 1;
        self.read_as(self.seq, cell);
        self.seq
    }
    fn read_as(&mut self, seq: u32, cell: (i32, i32, i32)) {
        let req = PlanBodyRequest { seq, cell: [cell.0, cell.1, cell.2], shelf: None };
        self.j.rc.send_raw(&protocol::serialize_packet(PacketType::PlanBody, &req));
    }
    fn take(&self) -> Vec<PlanBodyReply> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }
}

fn run(hs: &mut HostedServer, rs: &mut [&mut Reader], n: u32) {
    for _ in 0..n {
        for r in rs.iter_mut() {
            r.j.ack();
        }
        hs.tick();
        for r in rs.iter_mut() {
            r.j.take_in();
        }
    }
}

fn link(name: &str, author: &str, hash: [u8; 32]) -> DerivationLink {
    DerivationLink { author_npub: author.into(), plan_name: name.into(), license: PlanLicense::default(), captured_at: 9, plan_hash: hash }
}

/// A player's Plan with a typed title and an author, and `links` typed ancestors (each with its own hash, so a
/// long chain deflates poorly).
fn typed_plan(links: usize) -> PlanData {
    let mut p = PlanData {
        mark: None,
        version: 1,
        name: "Grandma's Secret Barn".into(),
        author_npub: "npub1typedauthor".into(),
        license: PlanLicense::default(),
        derivation_chain: Vec::new(),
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
    };
    p.derivation_chain = (0..links)
        .map(|i| {
            let mut h = [0u8; 32];
            h[..8].copy_from_slice(&(i as u64).to_le_bytes());
            link("Old Typed Name", "npub1someone", crate::plan_wash::link_hash(&h))
        })
        .collect();
    p
}

/// A plaque at `cell` built from `plan`, bound by the keep's own install; returns the kept (washed) body.
fn plaque(hs: &mut HostedServer, cell: (i32, i32, i32), plan: &PlanData) -> PlanData {
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::ARCHITECT_PLAQUE);
    hs.server.world.architect_plaques.insert(cell, ArchitectPlaqueData::from_plan(plan));
    crate::plan_keep::install_built(&mut hs.server.world, cell, plan);
    let kept = crate::plan_wash::washed(plan);
    assert_eq!(hs.server.world.plan_keep.binding(cell).map(|b| b.marker), Some(marker(&kept)), "bound");
    kept
}

/// One dedicated Survival server, a signed joiner (tapped) and a plaque two blocks east of it.
fn setup(tag: &str, plan: &PlanData) -> (WorldsRootGuard, HostedServer, Reader, (i32, i32, i32), PlanData) {
    let (g, mut hs, j, slot) = rig(&format!("pb-{tag}"), true);
    let cell = cell_beside(&hs, slot, 2, 1, 0);
    let kept = plaque(&mut hs, cell, plan);
    (g, hs, Reader::tap(j), cell, kept)
}

/// Another (guest) joiner, tapped, standing where slot `at` stands.
fn another(hs: &mut HostedServer, at: usize) -> Reader {
    let mut j = Joiner::join(hs, 2, false);
    settle(&mut j, hs);
    hs.server.players[j.slot].player.pos = hs.server.players[at].player.pos;
    Reader::tap(j)
}

fn nones(replies: &[PlanBodyReply]) -> Vec<(u32, NoBody)> {
    replies.iter().filter_map(|r| if let PlanBodyReply::None { seq, why } = r { Some((*seq, NoBody::from_wire(*why))) } else { None }).collect()
}

fn chunks(replies: &[PlanBodyReply]) -> usize {
    replies.iter().filter(|r| matches!(r, PlanBodyReply::Chunk { .. })).count()
}

/// The body a head and its chunks carry, inflated and decoded as the client will.
fn body_of(replies: &[PlanBodyReply]) -> PlanData {
    let Some(PlanBodyReply::Head { len, chunks, .. }) = replies.iter().find(|r| matches!(r, PlanBodyReply::Head { .. })) else {
        panic!("no head in {replies:?}")
    };
    assert!(crate::plan_body_wire::head_in_bounds(*len, *chunks));
    let mut blob = Vec::new();
    for (i, r) in replies.iter().filter(|r| matches!(r, PlanBodyReply::Chunk { .. })).enumerate() {
        let PlanBodyReply::Chunk { index, bytes, .. } = r else { unreachable!() };
        assert_eq!(usize::from(*index), i, "in order");
        assert_eq!(Some(bytes.len()), crate::plan_body_wire::chunk_len(*len, *index), "exact length");
        blob.extend_from_slice(bytes);
    }
    assert_eq!(blob.len(), *len as usize);
    let payload = crate::plan_keep::inflate_bounded(&blob, crate::plan_body_wire::MAX_BODY).expect("inflates");
    crate::bounded::decode(&payload, crate::plan_body_wire::MAX_BODY, crate::bounded::Trailing::Reject).expect("decodes")
}

fn refuse_file(hs: &HostedServer, keys: &[MarkKey]) {
    let dir = crate::save::world_dir(&hs.server.world_name);
    std::fs::create_dir_all(&dir).unwrap();
    let text: String = keys.iter().map(|k| format!("{}\n", hex::encode(k.0))).collect();
    std::fs::write(crate::refused_marks::path(&dir), text).unwrap();
}

#[test]
fn a_read_gets_a_head_then_exact_chunks_of_the_canonical_copy_then_an_offer() {
    let (_g, mut hs, mut a, cell, kept) = setup("whole", &typed_plan(600));
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 12);
    let replies = a.take();
    let canonical = crate::plan_copy::canonical_copy(&kept);
    let Some(PlanBodyReply::Head { seq: s, cell: c, marker: m, free, len, chunks: n }) = replies.first().cloned() else {
        panic!("a head first: {replies:?}")
    };
    assert_eq!((s, c, m, free), (seq, [cell.0, cell.1, cell.2], marker(&canonical), false), "survival, outside any Place: paid");
    assert!(n >= 2, "more than one chunk ({len} bytes)");
    let body = body_of(&replies);
    assert_eq!(body, canonical, "the canonical unmarked copy");
    assert!(crate::plan_copy::is_canonical_copy(&body));
    let offer = hs.plan_offer(a.j.slot).expect("the offer opens at the last chunk");
    assert_eq!((offer.read_seq, offer.of.cell, offer.id.marker, offer.free), (seq, [cell.0, cell.1, cell.2], m, false));
    assert_eq!(offer.source, marker(&kept), "the bound source marker");
    assert_eq!(hs.plan_live_bytes(), 0, "its bytes are freed");
    assert!(nones(&replies).is_empty());
}

#[test]
fn a_copy_carries_no_text_its_maker_typed() {
    let mut plan = typed_plan(3);
    plan.set_mark(MarkKey([0x6b; 32]));
    let (_g, mut hs, mut a, cell, _) = setup("privacy", &plan);
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(MarkKey([0x6b; 32]));
    a.read(cell);
    run(&mut hs, &mut [&mut a], 6);
    let replies = a.take();
    let body = body_of(&replies);
    let bytes = crate::plan_keep::encode(&body);
    let npub_hex = hex::encode(b"npub1typedauthor");
    for (what, needle) in [
        ("the title", b"Grandma's Secret Barn".to_vec()),
        ("a typed link name", b"Old Typed Name".to_vec()),
        ("the author", b"npub1typedauthor".to_vec()),
        ("an ancestor's author", b"npub1someone".to_vec()),
        ("the mark key", vec![0x6b; 32]),
    ] {
        assert!(!bytes.windows(needle.len()).any(|w| w == needle.as_slice()), "{what} is not in the copy");
    }
    assert!(!hex::encode(&bytes).contains(&npub_hex));
    assert!(body.mark.is_none() && !body.is_master && body.author_npub.is_empty());
}

#[test]
fn a_read_that_does_not_rise_is_dropped_and_counted() {
    let (_g, mut hs, mut a, cell, _) = setup("seq", &typed_plan(1));
    a.read_as(5, cell);
    run(&mut hs, &mut [&mut a], 4);
    let _ = a.take();
    a.read_as(5, cell);
    a.read_as(4, cell);
    run(&mut hs, &mut [&mut a], 4);
    assert!(a.take().is_empty(), "nothing answered");
    assert_eq!(hs.plan_dropped_seqs(a.j.slot), 2);
}

#[test]
fn a_second_read_while_one_is_sending_is_busy_and_a_new_read_spends_the_offer() {
    let (_g, mut hs, mut a, cell, _) = setup("busy", &typed_plan(BIG));
    let first = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert!(hs.plan_sending(a.j.slot), "sending");
    let second = a.read(cell);
    run(&mut hs, &mut [&mut a], 1);
    assert!(nones(&a.take()).contains(&(second, NoBody::Busy)));
    run(&mut hs, &mut [&mut a], 40);
    assert_eq!(hs.plan_offer(a.j.slot).map(|o| o.read_seq), Some(first));
    // A new read spends the offer at once.
    a.read((cell.0 + 30, cell.1, cell.2));
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(hs.plan_offer(a.j.slot), None, "one read in flight per seat");
}

#[test]
fn a_seat_has_six_reads_then_one_every_ten_seconds() {
    let (_g, mut hs, mut a, cell, _) = setup("bucket", &typed_plan(1));
    let stone = (cell.0, cell.1 - 1, cell.2);
    hs.server.world.set_block(stone.0, stone.1, stone.2, crate::block::STONE);
    let seqs: Vec<u32> = (0..7).map(|_| a.read(stone)).collect();
    run(&mut hs, &mut [&mut a], 1);
    let told = nones(&a.take());
    assert_eq!(told[..6], seqs[..6].iter().map(|&s| (s, NoBody::NotThatBlock)).collect::<Vec<_>>()[..]);
    assert_eq!(told[6], (seqs[6], NoBody::Busy), "the seventh finds the bucket empty");
    run(&mut hs, &mut [&mut a], READ_REFILL_TICKS);
    let next = a.read(stone);
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(next, NoBody::NotThatBlock)], "one back after 10 s");
}

#[test]
fn a_read_is_refused_out_of_reach_not_a_plaque_not_kept_and_asleep() {
    let (_g, mut hs, mut a, cell, _) = setup("refusals", &typed_plan(1));
    let slot = a.j.slot;
    // Just inside and just outside the reach a container open uses, along x from the eye.
    let eye = hs.server.players[slot].player.eye_pos();
    let reach = |x: i32| crate::container_window::container_in_server_reach(eye, [x, eye.y.floor() as i32, eye.z.floor() as i32]);
    let inside = (eye.x.floor() as i32..).take_while(|&x| reach(x)).last().unwrap();
    let (yy, zz) = (eye.y.floor() as i32, eye.z.floor() as i32);
    for (x, ok) in [(inside, true), (inside + 1, false)] {
        hs.server.world.set_block(x, yy, zz, crate::block::ARCHITECT_PLAQUE);
        let seq = a.read((x, yy, zz));
        run(&mut hs, &mut [&mut a], 2);
        let why = nones(&a.take());
        if ok {
            assert_eq!(why, vec![(seq, NoBody::NotKept)], "in reach: an unbound plaque is not kept");
        } else {
            assert_eq!(why, vec![(seq, NoBody::OutOfReach)], "one block further is out of reach");
        }
        hs.server.world.set_block(x, yy, zz, crate::block::AIR);
    }
    let stone = (cell.0, cell.1 - 1, cell.2);
    hs.server.world.set_block(stone.0, stone.1, stone.2, crate::block::STONE);
    let seq = a.read(stone);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotThatBlock)]);
    hs.server.world.plan_keep.set_role(crate::plan_keep::KeepRole::Asleep);
    run(&mut hs, &mut [&mut a], READ_REFILL_TICKS);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::Asleep)], "a two-world --no-lend host's keep sleeps");
}

#[test]
fn a_plaque_whose_own_or_ancestor_mark_is_refused_is_not_read() {
    let (_g, mut hs, mut a, cell, kept) = setup("refused", &typed_plan(2));
    let (own, parent, other) = (MarkKey([0x11; 32]), MarkKey([0x22; 32]), MarkKey([0x33; 32]));
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(own);
    let design = crate::plan_wash::design_hash(&kept);
    hs.server.world.plan_tables.marks.insert(
        own,
        crate::plan_tables::MarkRow { design_hash: design, sig: [0; 64], ancestors: vec![None, Some(([5; 32], Mark { key: parent, sig: [0; 64] }))] },
    );
    for (list, refused) in [(vec![other], false), (vec![parent], true), (vec![own], true)] {
        refuse_file(&hs, &list);
        let seq = a.read(cell);
        run(&mut hs, &mut [&mut a], 6);
        let replies = a.take();
        if refused {
            assert_eq!(nones(&replies), vec![(seq, NoBody::RefusedMark)], "{list:?}");
            assert_eq!(chunks(&replies), 0);
        } else {
            assert!(nones(&replies).is_empty(), "an unrelated mark refuses nothing");
            assert!(chunks(&replies) > 0);
        }
    }
}

#[test]
fn a_mark_refused_while_streaming_stops_the_send() {
    let (_g, mut hs, mut a, cell, _) = setup("refused-mid", &typed_plan(BIG));
    let own = MarkKey([0x44; 32]);
    hs.server.world.architect_plaques.get_mut(&cell).unwrap().mark = Some(own);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    let before = chunks(&a.take());
    assert!(before > 0 && hs.plan_sending(a.j.slot), "part way: {before} chunks");
    refuse_file(&hs, &[own]);
    run(&mut hs, &mut [&mut a], 10);
    let after = a.take();
    assert_eq!(nones(&after), vec![(seq, NoBody::RefusedMark)]);
    assert_eq!(chunks(&after), 0, "no further chunk of a refused body leaves");
    assert!(!hs.plan_sending(a.j.slot) && hs.plan_offer(a.j.slot).is_none());
}

#[test]
fn a_plaque_broken_while_streaming_stops_the_send() {
    let (_g, mut hs, mut a, cell, _) = setup("broken-mid", &typed_plan(BIG));
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert!(chunks(&a.take()) > 0);
    hs.server.world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
    run(&mut hs, &mut [&mut a], 10);
    let after = a.take();
    assert_eq!(nones(&after), vec![(seq, NoBody::Changed)]);
    assert_eq!(chunks(&after), 0);
    assert_eq!(hs.plan_live_bytes(), 0);
}

#[test]
fn a_plaque_rebound_to_another_design_while_streaming_stops_the_send() {
    let (_g, mut hs, mut a, cell, _) = setup("rebound-mid", &typed_plan(BIG));
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert!(chunks(&a.take()) > 0);
    let mut other = typed_plan(BIG);
    other.cells[0].block_id = crate::block::OAK_PLANKS;
    crate::plan_keep::install_built(&mut hs.server.world, cell, &other);
    run(&mut hs, &mut [&mut a], 10);
    let after = a.take();
    assert_eq!(nones(&after), vec![(seq, NoBody::Changed)], "the bound source marker changed");
    assert_eq!(chunks(&after), 0);
}

#[test]
fn reads_are_prepared_one_a_tick_front_first() {
    let (_g, mut hs, mut a, cell, _) = setup("fifo", &typed_plan(1));
    let mut b = another(&mut hs, a.j.slot);
    a.read(cell);
    b.read(cell);
    run(&mut hs, &mut [&mut a, &mut b], 1);
    let (ra, rb) = (a.take(), b.take());
    assert!(matches!(ra.first(), Some(PlanBodyReply::Head { .. })), "the first read is prepared this tick");
    assert!(rb.is_empty(), "the second waits in the FIFO");
    run(&mut hs, &mut [&mut a, &mut b], 1);
    assert!(matches!(b.take().first(), Some(PlanBodyReply::Head { .. })), "and is prepared the next tick");
}

#[test]
fn a_slow_reader_holds_its_frames_until_its_queue_drains_and_is_never_disconnected() {
    let (_g, mut hs, mut a, cell, _) = setup("slow", &typed_plan(BIG));
    let slot = a.j.slot;
    let queued = Arc::new(AtomicUsize::new(QUEUE_HEADROOM));
    let inner = std::mem::replace(&mut hs.transports[slot], Box::new(crate::transport::ClosedTransport));
    hs.transports[slot] = Box::new(Slow { inner, queued: queued.clone() });
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 5);
    assert!(a.take().is_empty(), "a queue at the headroom: not even the head");
    assert!(hs.plan_sending(slot));
    // Room for the head only.
    queued.store(QUEUE_HEADROOM - 100, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 2);
    let r = a.take();
    assert_eq!((r.len(), chunks(&r)), (1, 0), "the head fits, a chunk does not");
    // A chunk's frame is 19 bytes of header and the chunk: projected exactly at the headroom it goes, a byte
    // over it waits.
    let frame = 19 + CHUNK;
    queued.store(QUEUE_HEADROOM - frame + 1, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(chunks(&a.take()), 0, "one byte over the headroom, projected: waits");
    queued.store(QUEUE_HEADROOM - frame, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(chunks(&a.take()), SEAT_CHUNKS_PER_TICK.min(PLAN_WINDOW_BYTES / CHUNK), "at the headroom, projected: goes (the fake queue does not grow)");
    queued.store(0, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 30);
    assert_eq!(hs.plan_offer(slot).map(|o| o.read_seq), Some(seq), "it finishes once the queue drains");
    assert!(!hs.transports[slot].is_closed() && !hs.disconnected[slot], "never disconnected by this path");
}

#[test]
fn a_held_refusal_goes_once_the_queue_has_room() {
    let (_g, mut hs, mut a, cell, _) = setup("held", &typed_plan(1));
    let slot = a.j.slot;
    let queued = Arc::new(AtomicUsize::new(QUEUE_HEADROOM));
    let inner = std::mem::replace(&mut hs.transports[slot], Box::new(crate::transport::ClosedTransport));
    hs.transports[slot] = Box::new(Slow { inner, queued: queued.clone() });
    let stone = (cell.0, cell.1 - 1, cell.2);
    hs.server.world.set_block(stone.0, stone.1, stone.2, crate::block::STONE);
    let seq = a.read(stone);
    run(&mut hs, &mut [&mut a], 3);
    assert!(a.take().is_empty(), "held");
    queued.store(0, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotThatBlock)]);
}

#[test]
fn a_send_past_its_deadline_times_out_and_frees_its_bytes() {
    let (_g, mut hs, mut a, cell, _) = setup("deadline", &typed_plan(BIG));
    let slot = a.j.slot;
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_sending(slot));
    let queued = Arc::new(AtomicUsize::new(QUEUE_HEADROOM));
    let inner = std::mem::replace(&mut hs.transports[slot], Box::new(crate::transport::ClosedTransport));
    hs.transports[slot] = Box::new(Slow { inner, queued: queued.clone() });
    run(&mut hs, &mut [&mut a], SEND_DEADLINE_TICKS as u32 - 2);
    assert!(hs.plan_sending(slot), "still within its deadline");
    run(&mut hs, &mut [&mut a], 3);
    assert!(!hs.plan_sending(slot), "past it");
    assert_eq!(hs.plan_live_bytes(), 0, "its bytes are freed");
    let _ = a.take();
    queued.store(0, Ordering::Relaxed);
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::TimedOut)], "told once its queue has room");
}

#[test]
fn an_offer_goes_after_its_life_at_a_new_read_and_at_a_new_life() {
    let (_g, mut hs, mut a, cell, _) = setup("offer-life", &typed_plan(1));
    let slot = a.j.slot;
    let open = |hs: &mut HostedServer, a: &mut Reader| {
        let seq = a.read(cell);
        run(hs, &mut [a], 3);
        let _ = a.take();
        assert_eq!(hs.plan_offer(a.j.slot).map(|o| o.read_seq), Some(seq), "opened");
        seq
    };
    // Its life: kept while 600 ticks old, gone the tick after.
    open(&mut hs, &mut a);
    let issued = hs.plan_offer(slot).unwrap().issued_at;
    while hs.server_tick < issued + OFFER_LIFE_TICKS {
        run(&mut hs, &mut [&mut a], 1);
    }
    assert!(hs.plan_offer(slot).is_some(), "within its life");
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_offer(slot).is_none(), "past its life");
    // A new read spends it, whatever that read's answer.
    open(&mut hs, &mut a);
    let stone = (cell.0, cell.1 - 1, cell.2);
    hs.server.world.set_block(stone.0, stone.1, stone.2, crate::block::STONE);
    let seq = a.read(stone);
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_offer(slot).is_none(), "spent by the next read");
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotThatBlock)]);
    // A new life alone ends an offer (defence in depth: a real respawn follows a death, which ends it first).
    // Last: the rig's client is not told of the new life, so it is not driven again.
    run(&mut hs, &mut [&mut a], READ_REFILL_TICKS);
    open(&mut hs, &mut a);
    hs.server.players[slot].respawns += 1;
    hs.tick();
    assert!(hs.server.players[slot].is_in_world(), "the seat is still here: the life, not a release, ended it");
    assert!(hs.plan_offer(slot).is_none(), "another life");
}

#[test]
fn an_offer_goes_at_death_told_not_now() {
    let (_g, mut hs, mut a, cell, _) = setup("offer-death", &typed_plan(1));
    let slot = a.j.slot;
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert!(hs.plan_offer(slot).is_some(), "opened");
    let _ = a.take();
    hs.server.players[slot].combat.dead = true;
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_offer(slot).is_none(), "death");
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotNow)]);
}

#[test]
fn an_offer_goes_when_its_slot_is_released() {
    let (_g, mut hs, mut a, cell, _) = setup("offer-release", &typed_plan(1));
    let slot = a.j.slot;
    a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert!(hs.plan_offer(slot).is_some(), "opened");
    hs.release_slot(slot, None);
    assert!(hs.plan_offer(slot).is_none() && hs.plan_idle(), "released");
}

#[test]
fn a_reused_slot_starts_afresh() {
    let (_g, mut hs, mut a, cell, _) = setup("reuse", &typed_plan(1));
    let slot = a.j.slot;
    a.read(cell);
    run(&mut hs, &mut [&mut a], 3);
    assert!(hs.plan_offer(slot).is_some());
    hs.server.players[slot].attach_gen += 1;
    run(&mut hs, &mut [&mut a], 1);
    assert!(hs.plan_offer(slot).is_none(), "another connection's offer is dropped without a word");
    assert!(nones(&a.take()).is_empty());
}

#[test]
fn a_handover_freeze_drops_plan_sends_and_offers() {
    let (_g, mut hs, mut a, cell, _) = setup("freeze", &typed_plan(BIG));
    let mut b = another(&mut hs, a.j.slot);
    let sa = a.read(cell);
    run(&mut hs, &mut [&mut a, &mut b], 1);
    let sb = b.read(cell);
    run(&mut hs, &mut [&mut a, &mut b], 1);
    let _ = (a.take(), b.take());
    assert!(hs.plan_sending(a.j.slot) || hs.plan_queued() > 0);
    hs.freeze_plan_bodies();
    assert!(hs.plan_idle(), "nothing is left");
    run(&mut hs, &mut [&mut a, &mut b], 1);
    assert!(nones(&a.take()).contains(&(sa, NoBody::NotNow)));
    assert!(nones(&b.take()).contains(&(sb, NoBody::NotNow)));
}

#[test]
fn strict_spectator_and_dead_seats_are_not_read_for() {
    let (_g, mut hs, mut a, cell, _) = setup("not-now", &typed_plan(1));
    let slot = a.j.slot;
    hs.server.players[slot].inventory_mode = crate::action_identity::InventoryMode::Strict;
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotNow)], "a Strict seat (O1)");
    hs.server.players[slot].inventory_mode = crate::action_identity::InventoryMode::Mirror;
    hs.server.set_play_mode(crate::play_mode::PlayMode::Spectator);
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 2);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotNow)], "a Spectator (O5)");
    hs.server.set_play_mode(crate::play_mode::PlayMode::Survival);
    hs.server.players[slot].combat.dead = true;
    let seq = a.read(cell);
    run(&mut hs, &mut [&mut a], 1);
    assert_eq!(nones(&a.take()), vec![(seq, NoBody::NotNow)], "dead");
}

#[test]
fn the_host_holds_two_mib_at_most_and_puts_eight_chunks_a_tick_on_all_queues() {
    let (_g, mut hs, mut a, cell, _) = setup("budget", &typed_plan(BIG));
    let mut readers = vec![a];
    let at = readers[0].j.slot;
    for _ in 0..5 {
        let r = another(&mut hs, at);
        readers.push(r);
    }
    for r in readers.iter_mut() {
        r.read(cell);
    }
    let mut finished = 0;
    let mut most_live = 0;
    let mut ticks = 0;
    while finished < readers.len() && ticks < SEND_DEADLINE_TICKS as u32 {
        let mut refs: Vec<&mut Reader> = readers.iter_mut().collect();
        run(&mut hs, &mut refs, 1);
        ticks += 1;
        let live = hs.plan_live_bytes();
        assert!(live <= HOST_BYTES_IN_FLIGHT, "{live} bytes in flight");
        most_live = most_live.max(live);
        let per_seat: Vec<usize> = readers.iter().map(|r| chunks(&r.take())).collect();
        assert!(per_seat.iter().all(|&n| n <= SEAT_CHUNKS_PER_TICK), "{per_seat:?}");
        assert!(per_seat.iter().sum::<usize>() <= HOST_CHUNKS_PER_TICK, "{per_seat:?}");
        finished = readers.iter().filter(|r| hs.plan_offer(r.j.slot).is_some()).count();
    }
    assert_eq!(finished, readers.len(), "every read finishes ({ticks} ticks)");
    assert!(most_live > HOST_BYTES_IN_FLIGHT / 2, "more than one body was in flight at once ({most_live})");
}

#[test]
fn a_body_is_too_large_past_either_bound() {
    let canonical = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&typed_plan(500)));
    let encoded = crate::plan_keep::encode(&canonical).len() as u64;
    let deflated = crate::plan_keep::deflate(&crate::plan_keep::encode(&canonical)).len() as u64;
    assert!(wire_blob(&canonical, encoded, deflated).is_some(), "at both bounds");
    assert!(wire_blob(&canonical, encoded - 1, u64::MAX).is_none(), "its encoding one byte over");
    assert!(wire_blob(&canonical, u64::MAX, deflated - 1).is_none(), "its deflated bytes one byte over");
}

#[test]
fn an_idle_host_does_nothing_for_plan_bodies() {
    let (_g, mut hs, mut a, _, _) = setup("idle", &typed_plan(1));
    run(&mut hs, &mut [&mut a], 5);
    assert!(hs.plan_idle());
    assert!(a.take().is_empty());
}

#[path = "plan_take_tests.rs"]
mod take;

#[path = "plan_body_fix_tests.rs"]
mod fixes;

#[path = "plan_read_client_tests.rs"]
mod client;

#[path = "plan_take_client_tests.rs"]
mod client_take;

#[path = "plan_body_o6_tests.rs"]
mod o6;

#[path = "plan_body_joined_copy_tests.rs"]
mod joined_copy;
