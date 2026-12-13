//! Tier 3 S6b-2 (Agent 1b) — the authority's half of packet 86 on `HostedServer`: the dispatch behind the frame
//! gate, the head's checks (plan final §3.2 steps 3 to 6), chunk intake and the host chunk cap (§3.3), the
//! admission FIFO, replies under the queue headroom, retained bytes (§3.4, §R.A2) and the freeze (§10, §R.A2).
//! Native only. Judging and serving a Build (§4.3, §4.4) is `plan_build.rs` (Agent 2a); a Capture's row is Agent 4's: admission answers `Taken` and spends the pending capture.

use super::super::HostedServer;
use super::{
    Complete, Gate, LiveUpload, UploadSeat, ADMIT_PER_TICK, BUILD_OFFER_TICKS, CHUNKS_PER_SEAT_TICK, HOST_UPLOAD_BYTES,
    QUOTE_ROW_CHARGE, UPLOAD_DEADLINE_TICKS,
};
use crate::hosted_server::plan_body::Who;
use crate::plan_upload_wire::{chunk_len, head_in_bounds, PlanUploadDown, PlanUploadUp, QuoteRows, UploadHead, UploadPurpose, UploadRefusal, MAX_BODY};
use crate::protocol::{self, PacketType};


#[path = "shelf_leave.rs"]
mod shelf_leave;

/// The outcome of the head checks that stop.
type Stop = (u32, UploadRefusal, bool /*strike*/);

impl HostedServer {
    /// Slot `i`'s upload state for the connection and life that hold it now: a new connection starts afresh; a new
    /// life ends the live upload, the offer and the pending captures (retired, no reply).
    pub(in crate::hosted_server) fn upload_seat(&mut self, i: usize) -> Option<&mut UploadSeat> {
        if i < self.num_local_players {
            return None;
        }
        let sp = self.server.players.get(i)?;
        let (attach_gen, life) = (sp.attach_gen, sp.respawns);
        let seat = self.plan_uploads.seats.entry(i).or_insert_with(|| UploadSeat::new(attach_gen, life));
        if seat.attach_gen != attach_gen {
            *seat = UploadSeat::new(attach_gen, life);
        } else if seat.life != life {
            seat.life = life;
            if let Some(seq) = seat.live_seq() {
                seat.retire(seq);
            }
            seat.offer = None;
            seat.leaving = None;
            seat.pending.clear();
        }
        Some(seat)
    }

    /// The upload's NotNow (§3.2 step 3, without the capture check): not server-simulated, or a seat that may not
    /// read a Plan now (not alive, Spectator, Strict, blocked, frozen for a handover).
    pub(in crate::hosted_server) fn upload_not_now(&self, i: usize) -> bool {
        !self.server.players.get(i).is_some_and(|sp| sp.server_simulated) || self.plan_read_not_now(i)
    }

    /// Send `down` to slot `i` if its queue keeps within the headroom (§3.3). `false`: not sent, and the caller
    /// drops what the reply was for, with no reply.
    fn upload_reply(&mut self, i: usize, down: &PlanUploadDown) -> bool {
        let pkt = protocol::serialize_packet(PacketType::PlanUpload, down);
        let fits = self.plan_frame_fits(i, pkt.len());
        if fits {
            self.send_to_joined_slot(i, &pkt);
        }
        fits
    }

    fn upload_none(&mut self, i: usize, seq: u32, why: UploadRefusal, detail: u8) {
        self.upload_reply(i, &PlanUploadDown::None { seq, why: why.to_wire(), detail });
    }

    /// A refusal that is a strike: answered, the live upload (if any) ends, and `seq` is retired.
    fn upload_strike(&mut self, i: usize, seq: u32, why: UploadRefusal) {
        self.upload_none(i, seq, why, 0);
        if let Some(seat) = self.plan_uploads.seats.get_mut(&i) {
            seat.strike();
            seat.retired_floor = seat.retired_floor.max(seq);
        }
    }

    fn decode_up(&mut self, payload: &[u8]) -> Option<PlanUploadUp> {
        #[cfg(test)]
        {
            self.plan_uploads.decodes += 1;
        }
        protocol::safe_deserialize::<PlanUploadUp>(payload).ok()
    }

    /// A tag-86 frame from slot `i` (the dispatch arm): the gate first (no decode past the tag and the bounded
    /// prefix), then the one variant the gate let through.
    pub(in crate::hosted_server) fn handle_plan_upload(&mut self, i: usize, payload: &[u8]) {
        let now = self.server_tick;
        let Some(seat) = self.upload_seat(i) else { return };
        let gate = seat.gate(payload, now);
        let Some((_, seq)) = super::peek(payload) else { return };
        match gate {
            Gate::Drop => {}
            Gate::Head => match self.decode_up(payload) {
                Some(PlanUploadUp::Head(head)) if head.seq == seq => {
                    if let Err((seq, why, strike)) = self.upload_head(i, head, now) {
                        if strike {
                            self.upload_strike(i, seq, why);
                        } else {
                            self.upload_none(i, seq, why, 0);
                        }
                    }
                }
                _ => self.upload_strike(i, seq, UploadRefusal::Malformed),
            },
            Gate::Chunk => match self.decode_up(payload) {
                Some(PlanUploadUp::Chunk { seq: s, index, bytes }) if s == seq => self.upload_chunk(i, seq, index, bytes, now),
                _ => self.upload_strike(i, seq, UploadRefusal::Malformed),
            },
            Gate::Cancel => match self.decode_up(payload) {
                Some(PlanUploadUp::Cancel { seq: s }) if s == seq => {
                    if let Some(seat) = self.plan_uploads.seats.get_mut(&i) {
                        seat.retire(seq);
                        seat.leaving = None;
                    }
                }
                _ => self.upload_strike(i, seq, UploadRefusal::Malformed),
            },
            Gate::Prove => match self.decode_up(payload) {
                Some(PlanUploadUp::Prove { seq: s, sig }) if s == seq => {
                    if let Some(l) = self.plan_uploads.seats.get_mut(&i).and_then(|s| s.leaving.as_mut()) {
                        l.sig = Some(sig);
                    }
                }
                _ => self.upload_strike(i, seq, UploadRefusal::Malformed),
            },
        }
    }

    /// §3.2 steps 3 to 6, in order: the first stop answers once.
    fn upload_head(&mut self, i: usize, head: UploadHead, now: u64) -> Result<(), Stop> {
        let seq = head.seq;
        let not_now = (seq, UploadRefusal::NotNow, false);
        // A head drops the seat's offer (one in flight) and its bytes.
        if let Some(seat) = self.plan_uploads.seats.get_mut(&i) {
            seat.offer = None;
            seat.leaving = None;
        }
        // Step 3.
        if self.upload_not_now(i) {
            return Err(not_now);
        }
        if let UploadPurpose::Capture { mint_seq } = head.purpose
            && !self.plan_uploads.seats.get(&i).is_some_and(|s| s.pending_capture(mint_seq, self.server_tick).is_some())
        {
            return Err(not_now);
        }
        // Step 4.
        if matches!(head.purpose, UploadPurpose::Build { .. }) {
            let Some(pk) = self.server.players.get(i).and_then(|sp| sp.verified_pubkey) else {
                return Err((seq, UploadRefusal::SignIn, false));
            };
            let key = crate::authorship::AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(&pk));
            if !self.server.world.authors.can_record(&key) {
                return Err((seq, UploadRefusal::NoRoomForBuilder, false));
            }
        }
        if let UploadPurpose::Leave { plaque } = head.purpose {
            self.may_leave_here(i, plaque).map_err(|why| (seq, why, false))?;
        }
        // Step 5: from here a head spends a token.
        let in_fifo = self.plan_uploads.fifo.iter().any(|c| c.slot == i);
        let charged = self.plan_uploads.charged();
        let Some(seat) = self.plan_uploads.seats.get_mut(&i) else { return Err(not_now) };
        if !seat.bucket.try_take(1, now) || seat.live.is_some() || in_fifo || charged.saturating_add(head.len as usize) > HOST_UPLOAD_BYTES {
            return Err((seq, UploadRefusal::Busy, false));
        }
        // Step 6: the bounds, before any arithmetic.
        if u64::from(head.len) > MAX_BODY {
            return Err((seq, UploadRefusal::TooLarge, true));
        }
        if !head_in_bounds(head.len, head.chunks) {
            return Err((seq, UploadRefusal::Malformed, true));
        }
        if let UploadPurpose::Build { anchor, rot, hotbar_slot } = head.purpose {
            if rot > 3 || hotbar_slot > 8 {
                return Err((seq, UploadRefusal::Malformed, true));
            }
            if !self.anchor_in_reach(i, anchor, hotbar_slot) {
                return Err((seq, UploadRefusal::OutOfReach, false));
            }
        }
        let seat = self.plan_uploads.seats.get_mut(&i).expect("the seat above");
        seat.live = Some(LiveUpload { head, next: 0, buf: Vec::new(), started: now, last_chunk: now });
        Ok(())
    }

    /// §4.3 step 2's edit rule at the head: the anchor within bounds, then within the reach a block edit has with
    /// the server copy's item at `hotbar_slot`.
    pub(super) fn anchor_in_reach(&self, i: usize, anchor: [i32; 3], hotbar_slot: u8) -> bool {
        let Some(sp) = self.server.players.get(i) else { return false };
        crate::hosted_server::build_anchor_within_reach(sp.player.eye_pos(), anchor, &sp.inventory, hotbar_slot)
    }

    /// §3.3 — a chunk of the live upload: the next index, the exact length, at most the 4th of this seat this tick;
    /// anything else ends the upload with a strike. Accepted: acked (or, past the headroom, dropped with no
    /// reply); the last one queues the body for admission.
    fn upload_chunk(&mut self, i: usize, seq: u32, index: u16, bytes: Vec<u8>, now: u64) {
        let Some(seat) = self.plan_uploads.seats.get_mut(&i) else { return };
        let Some(live) = seat.live.as_ref() else { return };
        if index != live.next || chunk_len(live.head.len, index) != Some(bytes.len()) || seat.chunks >= CHUNKS_PER_SEAT_TICK {
            return self.upload_strike(i, seq, UploadRefusal::Malformed);
        }
        seat.chunks += 1;
        let live = seat.live.as_mut().expect("checked");
        live.buf.extend_from_slice(&bytes);
        live.next += 1;
        live.last_chunk = now;
        self.plan_uploads.count_host_chunk(now);
        if !self.upload_reply(i, &PlanUploadDown::Ack { seq, index }) {
            if let Some(seat) = self.plan_uploads.seats.get_mut(&i) {
                seat.retire(seq);
            }
            return;
        }
        let Some(seat) = self.plan_uploads.seats.get_mut(&i) else { return };
        if seat.live.as_ref().is_some_and(|l| l.next == l.head.chunks) {
            let live = seat.live.take().expect("checked");
            seat.retired_floor = seat.retired_floor.max(seq);
            let who = Who { attach_gen: seat.attach_gen, life: seat.life };
            self.plan_uploads.fifo.push_back(Complete { slot: i, who, head: live.head, buf: live.buf });
        }
    }

    /// The per-tick work after the broadcast: deadlines, offer lives, then [`ADMIT_PER_TICK`] admissions.
    pub(in crate::hosted_server) fn tick_plan_uploads(&mut self) {
        if !self.plan_uploads.busy() {
            return;
        }
        let now = self.server_tick;
        let mut timed_out = Vec::new();
        for (&i, seat) in self.plan_uploads.seats.iter_mut() {
            if let Some(l) = seat.live.as_ref().filter(|l| now.saturating_sub(l.started) > UPLOAD_DEADLINE_TICKS) {
                let seq = l.head.seq;
                seat.retire(seq);
                timed_out.push((i, seq));
            }
            if seat.offer.as_ref().is_some_and(|o| now.saturating_sub(o.at) > BUILD_OFFER_TICKS) {
                seat.offer = None;
            }
        }
        for (i, seq) in timed_out {
            self.upload_none(i, seq, UploadRefusal::TimedOut, 0);
        }
        self.tick_leaving(now);
        let mut admitted = 0;
        while admitted < ADMIT_PER_TICK {
            let Some(c) = self.plan_uploads.fifo.pop_front() else { break };
            let now_who = self.server.players.get(c.slot).map(|sp| Who { attach_gen: sp.attach_gen, life: sp.respawns });
            if now_who != Some(c.who) {
                continue; // its connection or life ended: dropped without a word
            }
            admitted += 1;
            self.admit_upload(c, now);
        }
    }

    /// §3.3 admission of one completed body: inflate and decode within [`MAX_BODY`], file form, form marker,
    /// `admit`; then by purpose.
    fn admit_upload(&mut self, c: Complete, now: u64) {
        let (i, seq) = (c.slot, c.head.seq);
        if self.upload_not_now(i) {
            return self.upload_none(i, seq, UploadRefusal::NotNow, 0);
        }
        #[cfg(test)]
        {
            self.plan_uploads.inflates += 1;
        }
        let Some(payload) = crate::plan_keep::inflate_bounded(&c.buf, MAX_BODY) else {
            return self.upload_strike(i, seq, UploadRefusal::Malformed);
        };
        drop(c.buf);
        let Ok(incoming) = crate::bounded::decode::<crate::plan_file::Incoming>(&payload, MAX_BODY, crate::bounded::Trailing::Reject) else {
            return self.upload_strike(i, seq, UploadRefusal::Malformed);
        };
        drop(payload);
        if incoming.plan != crate::plan_file::file_form(&incoming.plan, &incoming.ancestors) {
            return self.upload_strike(i, seq, UploadRefusal::NotFileForm);
        }
        if crate::plan::marker(&incoming.plan) != c.head.form_marker {
            return self.upload_strike(i, seq, UploadRefusal::WrongMarker);
        }
        let admitted = match crate::plan_file::admit(incoming) {
            Ok(a) => a,
            Err(crate::plan_file::FileRefusal::Unsound) => return self.upload_none(i, seq, UploadRefusal::Unsound, 0),
            Err(_) => return self.upload_strike(i, seq, UploadRefusal::Malformed),
        };
        match c.head.purpose {
            // Plan final §7.2 to §7.4 — the pending capture is taken out (consumed whatever follows); the credit
            // is written only for the design the authority scanned, a verified mark, a keeping world and no refused
            // ancestry: the mark row merged (never shrunk), then `drew` for the joiner who parked it, if none.
            // `Taken` either way.
            UploadPurpose::Capture { mint_seq } => {
                let pending = self.plan_uploads.seats.get_mut(&i).and_then(|seat| {
                    let p = seat.pending_capture(mint_seq, now).filter(|p| (p.attach_gen, p.life) == (c.who.attach_gen, c.who.life));
                    seat.pending.retain(|q| q.mint_seq != mint_seq);
                    p
                });
                let npub = self.server.players.get(i).and_then(|sp| crate::hosted_server::verified_npub(sp.verified_pubkey));
                if let (Some(p), Some(npub)) = (pending, npub) {
                    let path = crate::refused_marks::path(&crate::save::world_dir(&self.server.world_name));
                    let refused = self.plan_uploads.refused.now(&path).clone();
                    let world = &mut self.server.world;
                    if crate::plan_wash::design_hash(&admitted.plan) == p.design_hash
                        && admitted.mark.is_some()
                        && world.plan_keep.role() == crate::plan_keep::KeepRole::Keeps
                        && !crate::plan_file::ancestry_refused(world, &admitted, &refused)
                        && crate::plan_file::merge_mark_row(world, &admitted)
                    {
                        world.plan_tables.credit_maker(&p.design_hash, crate::plan_tables::Drew::Key(crate::authorship::AuthorKey::Npub(npub)));
                    }
                }
                self.upload_reply(i, &PlanUploadDown::Taken { seq });
            }
            UploadPurpose::Leave { plaque } => self.ask_for_proof(i, seq, c.who, plaque, admitted, now),
            UploadPurpose::Build { anchor, rot, hotbar_slot } => match self.judge_build(i, anchor, rot, hotbar_slot, &admitted) {
                Err((why, detail)) => self.upload_none(i, seq, why, detail),
                Ok((rows, creative)) => {
                    let reserved = crate::plan_wash::encoded_len(&admitted.plan) as usize + rows.len() * QUOTE_ROW_CHARGE;
                    if self.plan_uploads.charged().saturating_add(reserved) > HOST_UPLOAD_BYTES {
                        return self.upload_none(i, seq, UploadRefusal::Busy, 0);
                    }
                    let marker = crate::plan::marker(&admitted.plan);
                    let offer = super::BuildOffer {
                        upload_seq: seq,
                        purpose: c.head.purpose,
                        quote: crate::plan_upload_wire::quote_digest(&rows),
                        plan: admitted.plan,
                        marker,
                        rows: rows.clone(),
                        reserved,
                        at: now,
                        who: c.who,
                        creative,
                        mark: admitted.mark,
                        ancestors: admitted.ancestors,
                    };
                    if let Some(seat) = self.plan_uploads.seats.get_mut(&i) {
                        seat.offer = Some(offer);
                    }
                    if !self.upload_reply(i, &PlanUploadDown::Ready { seq, marker, rows: QuoteRows(rows) })
                        && let Some(seat) = self.plan_uploads.seats.get_mut(&i)
                    {
                        seat.offer = None;
                    }
                }
            },
        }
    }

    /// Slot `i`'s build offer, taken out (a press spends it, whatever the outcome): its bytes are released.
    pub(in crate::hosted_server) fn take_build_offer(&mut self, i: usize) -> Option<super::BuildOffer> {
        self.plan_uploads.seats.get_mut(&i).and_then(|s| s.offer.take())
    }

    /// Slot `i` is released: its uploads, offer and pending captures go with it, and their bytes.
    pub(in crate::hosted_server) fn release_plan_upload(&mut self, i: usize) {
        self.plan_uploads.seats.remove(&i);
        self.plan_uploads.fifo.retain(|c| c.slot != i);
    }

    /// §10 at the freeze: every live upload, queued body, offer and pending capture of every seat is retired, and
    /// one `None { NotNow }` a seat goes where it fits.
    pub(in crate::hosted_server) fn freeze_plan_uploads(&mut self) {
        let mut told: Vec<(usize, u32)> = self.plan_uploads.fifo.drain(..).map(|c| (c.slot, c.head.seq)).collect();
        for (&i, seat) in self.plan_uploads.seats.iter_mut() {
            if let Some(seq) = seat.live_seq() {
                seat.retire(seq);
                told.push((i, seq));
            }
            if let Some(o) = seat.offer.take() {
                told.push((i, o.upload_seq));
            }
            if let Some(l) = seat.leaving.take() {
                told.push((i, l.seq));
            }
            seat.pending.clear();
        }
        told.sort_unstable();
        told.dedup_by_key(|(i, _)| *i);
        for (i, seq) in told {
            self.upload_none(i, seq, UploadRefusal::NotNow, 0);
        }
    }

    /// §10, §R.A2 — every fill extracts every tag-86 frame from slot `i`'s inbound queue: every head is retired
    /// (`retired_floor` rises to the highest), never served; at most one `NotNow` goes for the seat per fill, only
    /// if it fits; chunks and cancels are dropped. Read by the bounded prefix only.
    pub(in crate::hosted_server) fn absorb_plan_uploads(&mut self, i: usize) {
        let Some(queue) = self.inbound.get_mut(i) else { return };
        let taken = queue.extract(|p| matches!(protocol::deserialize_header(p), Some((PacketType::PlanUpload, _))));
        if taken.is_empty() {
            return;
        }
        let mut answer = None;
        if let Some(seat) = self.upload_seat(i) {
            for p in &taken {
                let Some((v, seq)) = protocol::deserialize_header(p).and_then(|(_, payload)| super::peek(payload)) else { continue };
                if v != 0 {
                    continue;
                }
                let fresh = seq > seat.retired_floor && seat.last_head_seq.is_none_or(|h| seq > h);
                seat.retired_floor = seat.retired_floor.max(seq);
                if fresh {
                    answer = Some(seq);
                }
            }
        }
        if let Some(seq) = answer {
            self.upload_none(i, seq, UploadRefusal::NotNow, 0);
        }
    }
}

/// Test-only views.
#[cfg(test)]
impl HostedServer {
    pub(crate) fn upload_charged_for_test(&self) -> usize {
        self.plan_uploads.charged()
    }
    pub(crate) fn upload_decodes_for_test(&self) -> (u32, u32) {
        (self.plan_uploads.decodes, self.plan_uploads.inflates)
    }
    pub(crate) fn upload_seat_for_test(&self, i: usize) -> Option<&UploadSeat> {
        self.plan_uploads.seats.get(&i)
    }
    pub(crate) fn upload_seat_mut_for_test(&mut self, i: usize) -> Option<&mut UploadSeat> {
        self.upload_seat(i)
    }
    pub(crate) fn absorb_plan_uploads_for_test(&mut self, i: usize) {
        self.absorb_plan_uploads(i);
    }
    pub(crate) fn freeze_plan_uploads_for_test(&mut self) {
        self.freeze_plan_uploads();
    }
}
