//! Tier 3 S6b-1 (B3) — packet 81, `PlanBody`: the authority's half of a joined seat's read of the Plan behind an
//! Architect Plaque. Native only (the web build has no joined play).
//!
//! * **Arrival** ([`HostedServer::handle_plan_body_request`]), in both inventory modes (it changes no window,
//!   block or standing, like the Hearth view): a non-rising read number is dropped and counted; a seat that may
//!   not read now, has spent its read bucket, already has a read in flight, is out of reach or is not looking at a
//!   plaque is answered `None { why }` at once. Otherwise the read joins the host FIFO (one per seat). A new read
//!   drops the seat's offer.
//! * **Preparation** (each tick, [`PREPARE_PER_TICK`] reads, front first): the read is checked again, the kept body
//!   looked up (`plan_copy::body_for`), the plaque's marks checked against this world's own `refused-marks.txt`,
//!   and the canonical unmarked copy (`plan_copy::canonical_copy`) encoded and deflated, each bounded by
//!   `plan_body_wire::MAX_BODY`. It becomes a send only when the host's bytes in flight **with it** stay within
//!   [`HOST_BYTES_IN_FLIGHT`] (admitted by projection); until then it waits at the front, under the same deadline.
//! * **Sending** (each tick, round robin): every live send and offer is rechecked first (the seat, its connection
//!   and life, alive, reach, the plaque, the bound source marker, the keep's role, the refused list); a failure
//!   is told once and stops all further frames (frames already queued may still arrive). Then the head and the
//!   chunks, at most [`SEAT_CHUNKS_PER_TICK`] a seat and [`HOST_CHUNKS_PER_TICK`] in all, and EVERY tag-81 frame
//!   only while the seat's projected transport queue stays within [`QUEUE_HEADROOM`] (a refusal that cannot go yet
//!   is held, the newest per seat). Nothing here ever closes a connection.
//! * **The offer**: when the last chunk is queued the send becomes a one-use offer for that seat's connection,
//!   life, read, cell, canonical marker and quoted price, which lives [`OFFER_LIFE_TICKS`]. Step B4 spends it.
//!
//! In memory only: nothing here is saved, and a handover freeze drops it all (`freeze_plan_bodies`).

use super::*;
use crate::plan_body_wire::{NoBody, PlanBodyAck, PlanBodyReply, PlanBodyRequest, MAX_BODY};
use crate::protocol::PacketType;
use std::collections::{BTreeMap, VecDeque};

/// The most bytes of Plan bodies held for live sends on one host.
pub(crate) const HOST_BYTES_IN_FLIGHT: usize = 2 * 1024 * 1024;
/// Reads prepared (inflated, checked, re-encoded and deflated) in one tick.
pub(crate) const PREPARE_PER_TICK: usize = 1;
/// Chunks put on all queues together in one tick.
pub(crate) const HOST_CHUNKS_PER_TICK: usize = 8;
/// Chunks put on one seat's queue in one tick.
pub(crate) const SEAT_CHUNKS_PER_TICK: usize = 4;
/// A tag-81 frame goes only while the seat's transport queue, with the frame, stays within this many bytes.
pub(crate) const QUEUE_HEADROOM: usize = 256 * 1024;
/// A read not sent in full this many ticks after it was queued (waiting) or started (sending) is timed out.
pub(crate) const SEND_DEADLINE_TICKS: u64 = 600;
/// An offer lives this many ticks after its last chunk was queued.
pub(crate) const OFFER_LIFE_TICKS: u64 = 600;
/// A seat's reads: this many at once...
pub(crate) const READS_DEEP: u32 = 6;
/// ... and one back every this many ticks (10 s).
pub(crate) const READ_REFILL_TICKS: u32 = 200;

/// Independent review of B1 to B3, fix 1 — a seat's credit window: chunk bytes sent and not yet acked
/// (`PlanBodyAck`). Two chunks (32 KiB): see the notes for the number.
pub(crate) const PLAN_WINDOW_BYTES: usize = 2 * crate::plan_body_wire::CHUNK;

#[cfg(test)]
thread_local! {
    /// Test only: canonical encodings built by [`wire_blob`] on this thread.
    pub(crate) static WIRE_ENCODES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

type ReadBucket = crate::window_ops::Bucket<READS_DEEP, READ_REFILL_TICKS>;

/// The connection and life a read, a send and an offer belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Who {
    pub attach_gen: u32,
    pub life: u32,
}

/// What a read is of, and everything after it: the Plan behind the Architect Plaque at `cell`, or with `shelf` the drawing
/// of that design on the shelf of the Library whose Work Plaque is there (Spec W §3.7a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Subject {
    pub cell: [i32; 3],
    pub shelf: Option<[u8; 32]>,
}

#[derive(Debug)]
struct Read {
    slot: usize,
    who: Who,
    seq: u32,
    of: Subject,
    queued_at: u64,
}

/// The front read, prepared, waiting for room in the host's bytes in flight.
#[derive(Debug)]
struct Prepared {
    read: Read,
    /// The kept body's marker the plaque was bound to when prepared (the cheap recheck compares it).
    source: [u8; 32],
    /// The kept body's design hash (the cheap recheck of the mark and ancestry, §R.4g).
    design: [u8; 32],
    /// Tier 3 S6b-2 (§9) — the copy handed: its marker (what the head names and the take must name), mark and
    /// ancestry.
    id: crate::plan_copy::JoinedCopyId,
    free: bool,
    blob: Box<[u8]>,
}

#[derive(Debug)]
struct Sending {
    who: Who,
    seq: u32,
    of: Subject,
    source: [u8; 32],
    design: [u8; 32],
    id: crate::plan_copy::JoinedCopyId,
    free: bool,
    blob: Box<[u8]>,
    head_sent: bool,
    next: u16,
    started_at: u64,
}

/// A one-use offer: what a take of this read must match (`plan_take.rs` spends it, whatever the outcome).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub who: Who,
    pub read_seq: u32,
    pub of: Subject,
    pub source: [u8; 32],
    pub design: [u8; 32],
    /// Tier 3 S6b-2 (§9) — the copy offered; the take rebuilds it and compares every field.
    pub id: crate::plan_copy::JoinedCopyId,
    pub free: bool,
    pub issued_at: u64,
}

#[derive(Debug, Default)]
struct Seat {
    attach_gen: u32,
    last_seq: Option<u32>,
    bucket: ReadBucket,
    send: Option<Sending>,
    offer: Option<Offer>,
    /// A refusal that could not go yet (the queue was over the headroom): the newest per seat.
    held: Option<(u32, NoBody)>,
    /// Reads whose number did not rise, dropped unanswered.
    dropped_seqs: u32,
    /// Fix round (B4-B9 review) — the seat's chunks sent and not yet acked, oldest first `(read, index, bytes)`,
    /// across reads and lives of this connection: a read that ends leaves its chunks owed (they may still be in
    /// the transport's queue), so their credit comes back only by their acks. At most [`PLAN_WINDOW_BYTES`].
    owed: VecDeque<(u32, u16, usize)>,
}

impl Seat {
    fn owed_bytes(&self) -> usize {
        self.owed.iter().map(|(_, _, n)| n).sum()
    }
}

/// The host's reads, sends and offers (one per `HostedServer`).
#[derive(Debug, Default)]
pub(crate) struct PlanBodies {
    seats: BTreeMap<usize, Seat>,
    fifo: VecDeque<Read>,
    staged: Option<Prepared>,
    rotate_from: usize,
    refused: crate::refused_marks::Kept,
}

impl PlanBodies {
    fn live_bytes(&self) -> usize {
        self.seats.values().filter_map(|s| s.send.as_ref()).map(|s| s.blob.len()).sum()
    }

    /// Anything to do this tick (F13: an idle host checks this and nothing more).
    fn busy(&self) -> bool {
        !self.fifo.is_empty()
            || self.staged.is_some()
            || self.seats.values().any(|s| s.send.is_some() || s.offer.is_some() || s.held.is_some())
    }

    /// Does slot `slot` have a read queued, prepared or sending?
    fn in_flight(&self, slot: usize) -> bool {
        self.fifo.iter().any(|r| r.slot == slot)
            || self.staged.as_ref().is_some_and(|p| p.read.slot == slot)
            || self.seats.get(&slot).is_some_and(|s| s.send.is_some())
    }
}

/// The deflated store encoding of a canonical copy, or `None` past either bound: its bincode (what the client
/// inflates to and decodes) within `max_encoded`, and the deflated bytes (what the wire carries) within
/// `max_deflated`.
pub(crate) fn wire_blob(canonical: &crate::plan::PlanData, max_encoded: u64, max_deflated: u64) -> Option<Box<[u8]>> {
    // Independent review of B1 to B3, fix 6: the size is known before the encoding is built (rebuilding a kept body's
    // lineage can lengthen its names past the bound its kept body was within).
    if crate::plan_wash::encoded_len(canonical) > max_encoded {
        return None;
    }
    let bytes = crate::plan_keep::encode(canonical);
    #[cfg(test)]
    WIRE_ENCODES.with(|n| n.set(n.get() + 1));
    if bytes.len() as u64 > max_encoded {
        return None;
    }
    let blob = crate::plan_keep::deflate(&bytes);
    (blob.len() as u64 <= max_deflated).then_some(blob)
}

/// Tier 3 S6b-2 (§9) — [`wire_blob`] for a marked copy: the deflated bincode of its `Incoming`, within the
/// same bounds.
pub(crate) fn marked_wire_blob(incoming: &crate::plan_file::Incoming, max_encoded: u64, max_deflated: u64) -> Option<Box<[u8]>> {
    let bytes = bincode::serialize(incoming).ok()?;
    if bytes.len() as u64 > max_encoded {
        return None;
    }
    let blob = crate::plan_keep::deflate(&bytes);
    (blob.len() as u64 <= max_deflated).then_some(blob)
}

/// What a recheck of a live read, send or offer found.
enum Still {
    Good,
    /// Another connection holds the slot (or none): dropped without a word.
    Gone,
    Stop(NoBody),
    /// The plaque is bound to another kept body now (this source marker): the same Plan to a reader only if its
    /// canonical copy is the one quoted ([`HostedServer::plan_recheck`]).
    Rebound([u8; 32]),
}

impl HostedServer {
    /// Slot `i`'s connection and life, for a server-simulated joiner.
    fn plan_who(&self, i: usize) -> Option<Who> {
        let sp = self.server.players.get(i)?;
        (i >= self.num_local_players && sp.server_simulated).then_some(Who { attach_gen: sp.attach_gen, life: sp.respawns })
    }

    /// §4.1 step 1 — a seat that may not read a Plan now: not alive in the world, a Spectator, a Strict seat
    /// (O1), waiting on its death or its first personal window, or the host frozen for a handover.
    pub(super) fn plan_read_not_now(&self, i: usize) -> bool {
        let Some(sp) = self.server.players.get(i) else { return true };
        !sp.is_present_and_alive()
            || self.server.play_mode.is_spectator()
            || self.strict_slot(i)
            || self.joiner_requests_blocked(i)
            || self.handover_frozen()
    }

    /// §4.1 steps 4 and 5 — the cell within the reach a container open uses, and a plaque. A Library's shelf is read while its window stands.
    fn plan_cell_check(&self, i: usize, of: Subject) -> Result<(), NoBody> {
        let cell = of.cell;
        if of.shelf.is_some() {
            return self.shelf_check(i, cell);
        }
        let Some(sp) = self.server.players.get(i) else { return Err(NoBody::NotNow) };
        if !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
            return Err(NoBody::OutOfReach);
        }
        if self.server.world.get_block(cell[0], cell[1], cell[2]) != crate::block::ARCHITECT_PLAQUE {
            return Err(NoBody::NotThatBlock);
        }
        Ok(())
    }

    /// The live recheck of a send or an offer (§4.2): the seat and its connection and life, alive and allowed,
    /// reach, the plaque, the keep keeping and still binding the source marker there, and no refused mark.
    fn plan_still(&self, i: usize, who: Who, of: Subject, source: &[u8; 32], refused: &crate::refused_marks::Refused) -> Still {
        match self.plan_who(i) {
            Some(now) if now.attach_gen == who.attach_gen => {
                if now.life != who.life || self.plan_read_not_now(i) {
                    return Still::Stop(NoBody::NotNow);
                }
            }
            _ => return Still::Gone,
        }
        if let Err(why) = self.plan_cell_check(i, of) {
            return Still::Stop(if why == NoBody::NotThatBlock { NoBody::Changed } else { why });
        }
        let Some((bound, key)) = self.plan_bound(of) else { return Still::Stop(NoBody::Changed) };
        if self.server.world.plan_keep.role() != crate::plan_keep::KeepRole::Keeps {
            return Still::Stop(NoBody::Changed);
        }
        if key.is_some_and(|key| refused.refuses_recorded(&self.server.world, key)) {
            return Still::Stop(NoBody::RefusedMark);
        }
        if bound != *source {
            return Still::Rebound(bound);
        }
        Still::Good
    }

    /// [`Self::plan_still`], with a rebound plaque judged by its canonical copy (independent review of B1 to B3, fix 5):
    /// a body of another lineage whose canonical copy has the quoted `marker` is the same Plan, so the read, send
    /// or offer goes on under the new source (returned); any other is `Changed`. The take judges the same way, so
    /// what a reader gets never depends on whether the host ticked between the rebuild and the take.
    /// Tier 3 S6b-2 (§9, §R.4g): both arms compare the copy's [`crate::plan_copy::JoinedCopyId`], so a mark row
    /// added, removed or re-signed, or its ancestry changed, is `Changed` whether or not the binding changed.
    #[allow(clippy::too_many_arguments)]
    fn plan_recheck(
        &mut self,
        i: usize,
        who: Who,
        of: Subject,
        source: [u8; 32],
        design: &[u8; 32],
        id: &crate::plan_copy::JoinedCopyId,
        refused: &crate::refused_marks::Refused,
    ) -> (Still, [u8; 32]) {
        match self.plan_still(i, who, of, &source, refused) {
            Still::Rebound(now) => {
                let same = self.plan_source(of).is_ok_and(|(body, key)| {
                    crate::plan_copy::joined_copy_id(&crate::plan_copy::joined_copy(&self.server.world, key, body), of.shelf.is_some()) == *id
                });
                if same { (Still::Good, now) } else { (Still::Stop(NoBody::Changed), source) }
            }
            Still::Good if crate::plan_copy::joined_marks(&self.server.world, self.plan_bound(of).and_then(|(_, key)| key), design) != (id.mark, id.ancestry) => {
                (Still::Stop(NoBody::Changed), source)
            }
            v => (v, source),
        }
    }

    /// The kept body `of` names now and the mark recorded beside it: a plaque's binding and row, or a shelf's drawing.
    fn plan_bound(&self, of: Subject) -> Option<([u8; 32], Option<crate::plan_mark::MarkKey>)> {
        let world = &self.server.world;
        if let Some(design) = of.shelf {
            return crate::works::library_shelf::named(world, &self.library_at(of.cell)?, &design).ok();
        }
        let c = (of.cell[0], of.cell[1], of.cell[2]);
        Some((world.plan_keep.binding(c)?.marker, world.architect_plaques.get(&c).and_then(|p| p.mark)))
    }

    /// The body a copy of `of` is made from, checked as at every use, and the mark recorded beside it.
    fn plan_source(&mut self, of: Subject) -> Result<(crate::plan::PlanData, Option<crate::plan_mark::MarkKey>), crate::plan_copy::CopyRefusal> {
        use crate::plan_copy::CopyRefusal;
        if let Some(design) = of.shelf {
            let library = self.library_at(of.cell).ok_or(CopyRefusal::NotKept)?;
            return crate::works::library_shelf::kept(&mut self.server.world, &library, &design).map_err(|_| CopyRefusal::NotKept);
        }
        let c = (of.cell[0], of.cell[1], of.cell[2]);
        let body = crate::plan_copy::body_for(&mut self.server.world, c)?;
        Ok((body, self.server.world.architect_plaques.get(&c).and_then(|p| p.mark)))
    }

    /// Can joiner `i` read the shelf of the Library whose plaque is at `cell`: while its window would stand.
    fn shelf_check(&self, i: usize, cell: [i32; 3]) -> Result<(), NoBody> {
        if self.work_view_stands(i, crate::works_wire::WorkTarget::Shelf(cell)) {
            return Ok(());
        }
        Err(if self.library_at(cell).is_some() { NoBody::OutOfReach } else { NoBody::NotThatBlock })
    }

    /// Is a copy of `of` free here now: at a plaque a Place's free Wood, at a shelf a lively place, and a Creative host
    /// anywhere?
    pub(super) fn plan_free_here(&self, of: Subject) -> bool {
        if of.shelf.is_some() {
            return self.library_at(of.cell).is_some_and(|l| crate::works::library_shelf::view::is_free(&l, self.hearth_creative()));
        }
        let cell = of.cell;
        crate::places::copy_is_free(&self.server.world, cell[0], cell[2]) || self.hearth_creative()
    }

    /// Would a `len`-byte frame to slot `i` keep its queue within the headroom? A transport that cannot tell
    /// (an in-process channel, Fray) is paced by the credit window and the per-tick caps alone; one that can
    /// must pass both.
    pub(super) fn plan_frame_fits(&self, i: usize, len: usize) -> bool {
        self.transports.get(i).is_none_or(|t| t.queued_bytes().is_none_or(|q| q.saturating_add(len) <= QUEUE_HEADROOM))
    }

    /// Answer read `seq` of slot `i` with `None { why }` now if its queue has room, else hold it. Only the seat's
    /// current read (its last read number) is held, one per seat: the refusal of a read a newer one superseded is
    /// dropped and never replaces the current read's (independent review of B1 to B3, fix 3).
    fn plan_refuse(&mut self, i: usize, seq: u32, why: NoBody) {
        let pkt = protocol::serialize_packet(PacketType::PlanBody, &PlanBodyReply::None { seq, why: why.to_wire() });
        let fits = self.plan_frame_fits(i, pkt.len());
        if fits {
            self.send_to_joined_slot(i, &pkt);
        }
        let Some(seat) = self.plan_bodies.seats.get_mut(&i) else { return };
        if seat.last_seq != Some(seq) {
            return;
        }
        seat.held = (!fits).then_some((seq, why));
    }

    /// Slot `i`'s state for the connection that holds it now (a new connection starts afresh).
    fn plan_seat(&mut self, i: usize, attach_gen: u32) -> &mut Seat {
        let seat = self.plan_bodies.seats.entry(i).or_default();
        if seat.attach_gen != attach_gen {
            *seat = Seat { attach_gen, ..Seat::default() };
        }
        seat
    }

    /// A joiner's `PlanBodyRequest` (§4.1).
    pub(super) fn handle_plan_body_request(&mut self, i: usize, req: &PlanBodyRequest) {
        let Some(who) = self.plan_who(i) else { return };
        let now = self.server_tick;
        let seat = self.plan_seat(i, who.attach_gen);
        if seat.last_seq.is_some_and(|last| req.seq <= last) {
            seat.dropped_seqs = seat.dropped_seqs.saturating_add(1);
            return;
        }
        seat.last_seq = Some(req.seq);
        // One read at a time and a one-use offer: any new read spends the seat's offer, whatever its answer.
        seat.offer = None;
        if self.plan_read_not_now(i) {
            return self.plan_refuse(i, req.seq, NoBody::NotNow);
        }
        if !self.plan_seat(i, who.attach_gen).bucket.try_take(1, now) || self.plan_bodies.in_flight(i) {
            return self.plan_refuse(i, req.seq, NoBody::Busy);
        }
        let of = Subject { cell: req.cell, shelf: req.shelf };
        if let Err(why) = self.plan_cell_check(i, of) {
            return self.plan_refuse(i, req.seq, why);
        }
        self.plan_bodies.fifo.push_back(Read { slot: i, who, seq: req.seq, of, queued_at: now });
    }

    /// Independent review of B1 to B3, fix 1, with both fix rounds — slot `i` acks a chunk (the client acks on receipt).
    /// Acks are cumulative over the chunks this connection still owes, oldest first, whatever read they were and
    /// whether it has ended: an ack naming an owed chunk gives back the credit of it and of every chunk owed before
    /// it (a lost ack is covered by a later one, fix round 2); an ack naming no owed chunk (a repeat, another
    /// read's, a chunk not sent) gives back nothing. An ack checks order only: it does not prove receipt.
    pub(super) fn handle_plan_body_ack(&mut self, i: usize, ack: &PlanBodyAck) {
        let Some(who) = self.plan_who(i) else { return };
        let Some(seat) = self.plan_bodies.seats.get_mut(&i).filter(|s| s.attach_gen == who.attach_gen) else { return };
        if let Some(at) = seat.owed.iter().position(|&(seq, index, _)| seq == ack.seq && index == ack.index) {
            seat.owed.drain(..=at);
        }
    }

    /// Fix round 2 (recheck) — a Plan ack or cancel waiting in slot `i`'s inbound queue is taken out and applied now;
    /// a cancel whose read request is still queued ahead of it keeps its place behind it (fix round 3).
    /// The handover freeze calls this wherever it reads or checks a seat's queue: a late ack (the recipient acks a
    /// chunk queued before the freeze, even after dropping its read) is no gameplay, so it never blocks the
    /// precommit or the settlement, and its credit still comes back.
    pub(super) fn absorb_plan_acks(&mut self, i: usize) {
        use crate::plan_body_wire::PlanBodyCancel;
        // Tier 3 S6b-2 (§10) — every fill that reads a seat's queue takes every tag-86 frame out too.
        self.absorb_plan_uploads(i);
        let Some(queue) = self.inbound.get_mut(i) else { return };
        // Fix round 3: a cancel stays in its place behind a queued request for the read it cancels (applied now, it
        // would find no read and do nothing, and that request would be served after an abort). Requests seen so far,
        // oldest first, as the queue is walked in order.
        let mut requested: Vec<u32> = Vec::new();
        let taken = queue.extract(|p| {
            let Some((PacketType::PlanBody, payload)) = protocol::deserialize_header(p) else { return false };
            if protocol::safe_deserialize::<PlanBodyAck>(payload).is_ok() {
                return true;
            }
            if let Ok(cancel) = protocol::safe_deserialize::<PlanBodyCancel>(payload) {
                return !requested.contains(&cancel.seq);
            }
            if let Ok(req) = protocol::safe_deserialize::<PlanBodyRequest>(payload) {
                requested.push(req.seq);
            }
            false
        });
        for p in taken {
            let Some((_, payload)) = protocol::deserialize_header(&p) else { continue };
            if let Ok(ack) = protocol::safe_deserialize::<PlanBodyAck>(payload) {
                self.handle_plan_body_ack(i, &ack);
            } else if let Ok(cancel) = protocol::safe_deserialize::<PlanBodyCancel>(payload) {
                self.handle_plan_body_cancel(i, cancel.seq);
            }
        }
    }

    /// Fix round 2 (recheck) — slot `i` stopped its read `seq` itself: whatever of it is queued, prepared, sending,
    /// offered or held is dropped without a word. Chunks already sent stay owed until acked. A cancel of any
    /// other read does nothing.
    pub(super) fn handle_plan_body_cancel(&mut self, i: usize, seq: u32) {
        let Some(who) = self.plan_who(i) else { return };
        self.plan_bodies.fifo.retain(|r| !(r.slot == i && r.seq == seq));
        if self.plan_bodies.staged.as_ref().is_some_and(|p| p.read.slot == i && p.read.seq == seq) {
            self.plan_bodies.staged = None;
        }
        let Some(seat) = self.plan_bodies.seats.get_mut(&i).filter(|s| s.attach_gen == who.attach_gen) else { return };
        if seat.send.as_ref().is_some_and(|s| s.seq == seq) {
            seat.send = None;
        }
        if seat.offer.is_some_and(|o| o.read_seq == seq) {
            seat.offer = None;
        }
        if seat.held.is_some_and(|(s, _)| s == seq) {
            seat.held = None;
        }
    }

    /// §4.1 preparation of the front read: `Ok` the prepared read, `Err(None)` dropped without a word (its
    /// connection or life is gone), `Err(Some(why))` refused.
    fn plan_prepare(&mut self, read: Read, refused: &crate::refused_marks::Refused) -> Result<Prepared, (Read, Option<NoBody>)> {
        match self.plan_who(read.slot) {
            Some(now) if now == read.who => {}
            _ => return Err((read, None)),
        }
        if self.plan_read_not_now(read.slot) {
            return Err((read, Some(NoBody::NotNow)));
        }
        if let Err(why) = self.plan_cell_check(read.slot, read.of) {
            return Err((read, Some(why)));
        }
        let (body, key) = match self.plan_source(read.of) {
            Ok(found) => found,
            Err(crate::plan_copy::CopyRefusal::Asleep) => return Err((read, Some(NoBody::Asleep))),
            Err(_) => return Err((read, Some(NoBody::NotKept))),
        };
        if key.is_some_and(|key| refused.refuses_recorded(&self.server.world, key)) {
            return Err((read, Some(NoBody::RefusedMark)));
        }
        let source = crate::plan::marker(&body);
        let design = crate::plan_wash::design_hash(&body);
        let copy = crate::plan_copy::joined_copy(&self.server.world, key, body);
        let id = crate::plan_copy::joined_copy_id(&copy, read.of.shelf.is_some());
        let blob = match &copy {
            crate::plan_copy::JoinedCopy::Unmarked(canonical) => wire_blob(canonical, MAX_BODY, MAX_BODY),
            crate::plan_copy::JoinedCopy::Marked { incoming, .. } => marked_wire_blob(incoming, MAX_BODY, MAX_BODY),
        };
        let Some(blob) = blob else {
            return Err((read, Some(NoBody::TooLarge)));
        };
        let free = self.plan_free_here(read.of);
        Ok(Prepared { read, source, design, id, free, blob })
    }

    /// The per-tick work (§4.2), after the broadcast: held refusals, the recheck of every live send and offer,
    /// preparation, then the head and chunks under the host's and each seat's budgets.
    pub(super) fn tick_plan_bodies(&mut self) {
        if !self.plan_bodies.busy() {
            return;
        }
        let now = self.server_tick;
        // The refused list, read once this tick, only because something is live (F13).
        let path = crate::refused_marks::path(&crate::save::world_dir(&self.server.world_name));
        let refused = self.plan_bodies.refused.now(&path).clone();

        // Held refusals first, each only once its queue has room.
        let held: Vec<(usize, u32, NoBody)> =
            self.plan_bodies.seats.iter_mut().filter_map(|(&i, s)| s.held.take().map(|(seq, why)| (i, seq, why))).collect();
        for (i, seq, why) in held {
            self.plan_refuse(i, seq, why);
        }

        // Recheck every live send and offer; time out late sends, let old offers go.
        let slots: Vec<usize> = self.plan_bodies.seats.keys().copied().collect();
        for i in slots {
            let Some(seat) = self.plan_bodies.seats.get(&i) else { continue };
            if let Some(s) = &seat.send {
                let (who, seq, of, source, design, id, started_at) = (s.who, s.seq, s.of, s.source, s.design, s.id, s.started_at);
                let (verdict, source) = match self.plan_recheck(i, who, of, source, &design, &id, &refused) {
                    (Still::Good, _) if now.saturating_sub(started_at) > SEND_DEADLINE_TICKS => (Still::Stop(NoBody::TimedOut), source),
                    v => v,
                };
                match verdict {
                    Still::Good => {
                        if let Some(s) = self.plan_bodies.seats.get_mut(&i).and_then(|s| s.send.as_mut()) {
                            s.source = source;
                        }
                    }
                    Still::Gone | Still::Rebound(_) => self.plan_bodies.seats.get_mut(&i).into_iter().for_each(|s| s.send = None),
                    Still::Stop(why) => {
                        self.plan_bodies.seats.get_mut(&i).into_iter().for_each(|s| s.send = None);
                        self.plan_refuse(i, seq, why);
                    }
                }
            }
            let Some(offer) = self.plan_bodies.seats.get(&i).and_then(|s| s.offer) else { continue };
            if now.saturating_sub(offer.issued_at) > OFFER_LIFE_TICKS {
                self.plan_bodies.seats.get_mut(&i).into_iter().for_each(|s| s.offer = None);
                continue;
            }
            let (verdict, source) = match self.plan_recheck(i, offer.who, offer.of, offer.source, &offer.design, &offer.id, &refused) {
                // The price as the take judges it: quoted free and paid now is no longer this offer.
                (Still::Good, _) if offer.free && !self.plan_free_here(offer.of) => (Still::Stop(NoBody::Changed), offer.source),
                v => v,
            };
            match verdict {
                Still::Good => {
                    if let Some(o) = self.plan_bodies.seats.get_mut(&i).and_then(|s| s.offer.as_mut()) {
                        o.source = source;
                    }
                }
                Still::Gone | Still::Rebound(_) => self.plan_bodies.seats.get_mut(&i).into_iter().for_each(|s| s.offer = None),
                Still::Stop(why) => {
                    self.plan_bodies.seats.get_mut(&i).into_iter().for_each(|s| s.offer = None);
                    self.plan_refuse(i, offer.read_seq, why);
                }
            }
        }

        // Preparation, front first: the staged read (prepared, waiting for room) before any new one.
        let mut prepared = 0;
        loop {
            if self.plan_bodies.staged.is_none() {
                if prepared == PREPARE_PER_TICK {
                    break;
                }
                let Some(read) = self.plan_bodies.fifo.pop_front() else { break };
                if now.saturating_sub(read.queued_at) > SEND_DEADLINE_TICKS {
                    if self.plan_who(read.slot) == Some(read.who) {
                        self.plan_refuse(read.slot, read.seq, NoBody::TimedOut);
                    }
                    continue;
                }
                prepared += 1;
                match self.plan_prepare(read, &refused) {
                    Ok(p) => self.plan_bodies.staged = Some(p),
                    Err((_, None)) => continue,
                    Err((read, Some(why))) => {
                        self.plan_refuse(read.slot, read.seq, why);
                        continue;
                    }
                }
            }
            let Some(mut p) = self.plan_bodies.staged.take() else { break };
            // The staged read is rechecked as a send would be (the world moved while it waited).
            let (verdict, source) = match self.plan_recheck(p.read.slot, p.read.who, p.read.of, p.source, &p.design, &p.id, &refused) {
                (Still::Good, _) if now.saturating_sub(p.read.queued_at) > SEND_DEADLINE_TICKS => (Still::Stop(NoBody::TimedOut), p.source),
                v => v,
            };
            p.source = source;
            match verdict {
                Still::Gone | Still::Rebound(_) => continue,
                Still::Stop(why) => {
                    self.plan_refuse(p.read.slot, p.read.seq, why);
                    continue;
                }
                Still::Good => {}
            }
            // Admitted by projection: the host's bytes in flight WITH this body within the bound.
            if self.plan_bodies.live_bytes() + p.blob.len() > HOST_BYTES_IN_FLIGHT {
                self.plan_bodies.staged = Some(p);
                break;
            }
            let Prepared { read, source, design, id, free, blob } = p;
            let seat = self.plan_seat(read.slot, read.who.attach_gen);
            seat.send = Some(Sending {
                who: read.who,
                seq: read.seq,
                of: read.of,
                source,
                design,
                id,
                free,
                blob,
                head_sent: false,
                next: 0,
                started_at: now,
            });
        }

        // The head and the chunks, round robin from the seat after last tick's last served.
        let mut order: Vec<usize> = self.plan_bodies.seats.iter().filter(|(_, s)| s.send.is_some()).map(|(&i, _)| i).collect();
        let split = order.iter().position(|&i| i >= self.plan_bodies.rotate_from).unwrap_or(0);
        order.rotate_left(split);
        let mut host_chunks = 0;
        for i in order {
            if host_chunks == HOST_CHUNKS_PER_TICK {
                break;
            }
            let mut seat_chunks = 0;
            while seat_chunks < SEAT_CHUNKS_PER_TICK && host_chunks < HOST_CHUNKS_PER_TICK {
                let Some(seat) = self.plan_bodies.seats.get(&i) else { break };
                let owed = seat.owed_bytes();
                let Some(s) = seat.send.as_ref() else { break };
                let chunks = crate::plan_body_wire::chunk_count(s.blob.len());
                let mut sent = 0;
                let reply = if s.head_sent {
                    let start = usize::from(s.next) * crate::plan_body_wire::CHUNK;
                    let end = (start + crate::plan_body_wire::CHUNK).min(s.blob.len());
                    // The credit window: this chunk goes only while the seat's owed chunks (of any read of this
                    // connection) stay within it.
                    sent = end - start;
                    if owed + sent > PLAN_WINDOW_BYTES {
                        break;
                    }
                    PlanBodyReply::Chunk { seq: s.seq, index: s.next, bytes: s.blob[start..end].to_vec() }
                } else {
                    let (seq, cell, marker, free, len, chunks) = (s.seq, s.of.cell, s.id.marker, s.free, s.blob.len() as u32, chunks as u16);
                    if s.id.mark.is_some() {
                        PlanBodyReply::MarkedHead { seq, cell, marker, free, len, chunks }
                    } else {
                        PlanBodyReply::Head { seq, cell, marker, free, len, chunks }
                    }
                };
                let pkt = protocol::serialize_packet(PacketType::PlanBody, &reply);
                if !self.plan_frame_fits(i, pkt.len()) {
                    break;
                }
                self.send_to_joined_slot(i, &pkt);
                let Some(seat) = self.plan_bodies.seats.get_mut(&i) else { break };
                let Some(s) = seat.send.as_mut() else { break };
                if !s.head_sent {
                    s.head_sent = true;
                    continue;
                }
                let index = s.next;
                s.next += 1;
                let seq = s.seq;
                seat.owed.push_back((seq, index, sent));
                let Some(s) = seat.send.as_mut() else { break };
                seat_chunks += 1;
                host_chunks += 1;
                if usize::from(s.next) == chunks {
                    // The last chunk is queued: the send becomes the seat's one-use offer, its bytes freed.
                    let s = seat.send.take().expect("the send just served");
                    seat.offer = Some(Offer {
                        who: s.who,
                        read_seq: s.seq,
                        of: s.of,
                        source: s.source,
                        design: s.design,
                        id: s.id,
                        free: s.free,
                        issued_at: now,
                    });
                    break;
                }
            }
            self.plan_bodies.rotate_from = i + 1;
        }
    }

    /// Slot `i` was released: its reads, send and offer go.
    pub(super) fn release_plan_body(&mut self, i: usize) {
        let bodies = &mut self.plan_bodies;
        bodies.seats.remove(&i);
        bodies.fifo.retain(|r| r.slot != i);
        if bodies.staged.as_ref().is_some_and(|p| p.read.slot == i) {
            bodies.staged = None;
        }
    }

    /// §4.5 — the handover freeze: every read, send and offer is dropped, each told `NotNow` once (if its queue
    /// has room; the client's own timeout covers one that has not). Nothing of this follows the world. Each
    /// connection's last read number and read bucket stay (independent review of B1 to B3, fix 2): a handover that is
    /// aborted resumes the same connections, which may not reuse a read number or start with a full bucket.
    pub(super) fn freeze_plan_bodies(&mut self) {
        let bodies = &mut self.plan_bodies;
        let mut told: Vec<(usize, u32)> = bodies.fifo.drain(..).map(|r| (r.slot, r.seq)).collect();
        told.extend(bodies.staged.take().map(|p| (p.read.slot, p.read.seq)));
        for (&i, seat) in bodies.seats.iter_mut() {
            told.extend(seat.send.take().map(|s| (i, s.seq)));
            told.extend(seat.offer.take().map(|o| (i, o.read_seq)));
            seat.held = None;
        }
        for (i, seq) in told {
            let pkt = protocol::serialize_packet(PacketType::PlanBody, &PlanBodyReply::None { seq, why: NoBody::NotNow.to_wire() });
            if self.plan_frame_fits(i, pkt.len()) {
                self.send_to_joined_slot(i, &pkt);
            }
        }
    }

    /// Take slot `i`'s offer out (a take spends it, whatever the outcome).
    fn take_plan_offer(&mut self, i: usize) -> Option<Offer> {
        self.plan_bodies.seats.get_mut(&i).and_then(|s| s.offer.take())
    }
}

/// Test-only views of the host's reads.
#[cfg(test)]
impl HostedServer {
    pub(crate) fn plan_live_bytes(&self) -> usize {
        self.plan_bodies.live_bytes()
    }
    pub(crate) fn plan_offer(&self, i: usize) -> Option<Offer> {
        self.plan_bodies.seats.get(&i).and_then(|s| s.offer)
    }
    pub(crate) fn plan_sending(&self, i: usize) -> bool {
        self.plan_bodies.seats.get(&i).is_some_and(|s| s.send.is_some())
    }
    pub(crate) fn plan_queued(&self) -> usize {
        self.plan_bodies.fifo.len() + usize::from(self.plan_bodies.staged.is_some())
    }
    pub(crate) fn plan_dropped_seqs(&self, i: usize) -> u32 {
        self.plan_bodies.seats.get(&i).map_or(0, |s| s.dropped_seqs)
    }
    pub(crate) fn plan_idle(&self) -> bool {
        !self.plan_bodies.busy()
    }
    /// The handover freeze, from outside the server (B7's lent rows).
    pub(crate) fn freeze_plan_bodies_for_test(&mut self) {
        self.freeze_plan_bodies();
    }
    /// Release slot `i` as a disconnect does (B7's lent rejoin).
    pub(crate) fn release_slot_for_test(&mut self, i: usize) {
        let _ = self.release_slot(i, None);
    }
}

#[path = "plan_take.rs"]
mod take; // B4 — the take (`ItemAction::PlanCopy`) against the one-use offer.

#[cfg(test)]
#[path = "plan_body_tests.rs"]
mod tests;
