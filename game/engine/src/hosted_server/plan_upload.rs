//! Tier 3 S6b-2 (Agent 1) — the authority's half of packet 86, `PlanUpload`: per-seat state and the frame gate
//! that runs before any decode. Native only. Plan final §3.2 to §3.4, with the Codex recheck's two fixes:
//!
//! * **The sequence floor holds retired sequences only.** `retired_floor` is the highest seq retired (an upload
//!   that ended, was cancelled, struck or retired at a freeze); `last_head_seq` is the highest head accepted, kept
//!   apart. A head at or below either is dropped silently. A chunk or cancel of the **live** seq always reaches
//!   its own checks (so `Head(7)` then `Chunk(7, 0)` and `Cancel(7)` are served); one of any other seq is dropped.
//! * **The gate reads a bounded prefix only** ([`peek`]: the variant and the seq, the first 8 bytes of every
//!   variant), never the whole frame.
//!
//! Strikes, counts and tokens live here, in memory, per connection: never shown, sent or saved.
//!
//! The host's half (dispatch, head checks, chunk intake, admission, replies, retained bytes, the freeze) is in
//! `plan_upload_serve.rs` (Agent 1b).

use crate::plan_upload_wire::{UploadHead, UploadPurpose};

/// Frames of packet 86 a seat may send in one tick; past it every frame is dropped before decode.
pub(crate) const UPLOAD_FRAMES_PER_TICK: u8 = 6;
/// Heads a seat may send in one tick.
pub(crate) const HEADS_PER_TICK: u8 = 1;
/// Chunks a seat may have accepted in one tick (the client sends at most 4 a tick, 2 under credit).
pub(crate) const CHUNKS_PER_SEAT_TICK: u8 = 4;
/// Chunks the whole host accepts in one tick.
pub(crate) const HOST_CHUNKS_PER_TICK: u32 = 24;
/// Strikes before every frame of the connection is dropped at the tag.
pub(crate) const STRIKES_TO_CLOSE: u8 = 3;
/// Retained bytes across every seat's upload buffer, admitted body and offer (plan final §3.4).
pub(crate) const HOST_UPLOAD_BYTES: usize = 4 << 20;
/// Uploads a seat may start at once, one back every [`UPLOAD_REFILL_TICKS`] (spent per head that reaches §3.2 step 5).
pub(crate) const UPLOADS_DEEP: u32 = 6;
pub(crate) const UPLOAD_REFILL_TICKS: u32 = 200;
/// Volume scans a seat's captures may cost, one back every [`CAPTURE_REFILL_TICKS`] (plan final §7.1).
pub(crate) const CAPTURE_SCANS_DEEP: u32 = 4;
pub(crate) const CAPTURE_REFILL_TICKS: u32 = 200;
/// Volume scans the whole host runs in one tick.
pub(crate) const CAPTURE_SCANS_PER_TICK: u32 = 2;
/// Pending captures a seat holds (the oldest is replaced).
pub(crate) const PENDING_CAPTURES: usize = 2;
/// A pending capture lives this many ticks after its scan (plan final §7.1; 60 s, Agent 4's default, OWNER NOTE).
pub(crate) const PENDING_CAPTURE_TICKS: u64 = 1200;

/// Completed uploads inflated, decoded and admitted in one tick, host-wide.
pub(crate) const ADMIT_PER_TICK: usize = 1;
/// An upload not complete this many ticks after its head is `TimedOut` (no strike).
pub(crate) const UPLOAD_DEADLINE_TICKS: u64 = 600;
/// A build offer lives this many ticks after its `Ready`.
pub(crate) const BUILD_OFFER_TICKS: u64 = 600;
/// Charged bytes per quote row an offer holds (plan final §R.A2, Agent 1's default: `(u16, u32)` encoded).
pub(crate) const QUOTE_ROW_CHARGE: usize = 6;
/// Charged bytes per pending capture (its 32-byte design hash).
pub(crate) const PENDING_CHARGE: usize = 32;

pub(crate) type UploadBucket = crate::window_ops::Bucket<UPLOADS_DEEP, UPLOAD_REFILL_TICKS>;
pub(crate) type ScanBucket = crate::window_ops::Bucket<CAPTURE_SCANS_DEEP, CAPTURE_REFILL_TICKS>;

/// The variant and seq of a packet-86 frame from its first 8 bytes, without decoding the rest. Every variant
/// of `PlanUploadUp` puts its `u32` seq first, after the `u32` variant.
pub(crate) fn peek(payload: &[u8]) -> Option<(u32, u32)> {
    let v = u32::from_le_bytes(payload.get(0..4)?.try_into().ok()?);
    let seq = u32::from_le_bytes(payload.get(4..8)?.try_into().ok()?);
    (v <= 3).then_some((v, seq))
}

/// What the gate lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    /// No reply and no work.
    Drop,
    Head,
    Chunk,
    Cancel,
    Prove,
}

/// An upload being received.
#[derive(Clone, Debug)]
pub(crate) struct LiveUpload {
    pub(crate) head: UploadHead,
    pub(crate) next: u16,
    pub(crate) buf: Vec<u8>,
    pub(crate) started: u64,
    pub(crate) last_chunk: u64,
}

/// A build quote this seat may press (one-use).
#[derive(Clone, Debug)]
pub(crate) struct BuildOffer {
    pub(crate) upload_seq: u32,
    pub(crate) purpose: UploadPurpose,
    pub(crate) plan: crate::plan::PlanData,
    pub(crate) marker: [u8; 32],
    pub(crate) rows: Vec<(u16, u32)>,
    pub(crate) quote: [u8; 32],
    pub(crate) reserved: usize,
    pub(crate) at: u64,
    /// The connection and life the offer belongs to.
    pub(crate) who: super::plan_body::Who,
    /// The play mode read once, at the quote (plan final §R.4b): the press must find it unchanged, and the
    /// commit's anchor is Creative exactly when this is.
    pub(crate) creative: bool,
    /// The admitted mark and carried ancestors (the rest of `plan_file::Admitted`), for the commit's mark row.
    pub(crate) mark: Option<crate::plan_mark::Mark>,
    pub(crate) ancestors: Vec<crate::plan_wash::Ancestor>,
}

/// A shelf's challenge not answered this many ticks after it was sent is forgotten.
pub(crate) const PROVE_TICKS: u64 = 200;

/// The fewest ticks between one save a Library's shelf asked for and the next, over the whole server: a save writes the
/// world, and a seat's own bucket says nothing about the other seats.
pub(crate) const SHELF_SAVE_TICKS: u64 = 20;

/// How long a shelf waits after a save that took `took`: twenty times as long, so shelves take at most about a
/// twentieth of a big world's time, and never less than [`SHELF_SAVE_TICKS`].
pub(crate) fn shelf_wait(took: std::time::Duration) -> u64 {
    let ticks = took.as_millis().saturating_mul(20) / 50;
    u64::try_from(ticks).unwrap_or(u64::MAX).max(SHELF_SAVE_TICKS)
}

/// A drawing judged fit for a Library's shelf, waiting for its maker's signature, then for its turn to be saved.
#[derive(Clone, Debug)]
pub(crate) struct Leaving {
    pub(crate) seq: u32,
    pub(crate) who: super::plan_body::Who,
    /// The Library's Work Plaque.
    pub(crate) plaque: [i32; 3],
    /// The body as admitted, held as its maker's own (`library_shelf` asks that of a drawing left).
    pub(crate) admitted: crate::plan_file::Admitted,
    pub(crate) proof: crate::plan_mark::ShelfProof,
    /// The signature, once it has come.
    pub(crate) sig: Option<[u8; 64]>,
    pub(crate) reserved: usize,
    pub(crate) at: u64,
}

/// A capture the authority scanned and paid for, waiting for its body (plan final §7.1). 32 bytes of hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PendingCapture {
    pub(crate) attach_gen: u32,
    pub(crate) life: u32,
    pub(crate) mint_seq: u32,
    pub(crate) design_hash: [u8; 32],
    pub(crate) at: u64,
}

/// One seat's uploads, for the connection `attach_gen` and the life `life`.
#[derive(Clone, Debug, Default)]
pub(crate) struct UploadSeat {
    pub(crate) attach_gen: u32,
    pub(crate) life: u32,
    pub(crate) live: Option<LiveUpload>,
    pub(crate) offer: Option<BuildOffer>,
    pub(crate) leaving: Option<Leaving>,
    pub(crate) pending: Vec<PendingCapture>,
    pub(crate) strikes: u8,
    pub(crate) bucket: UploadBucket,
    pub(crate) scans: ScanBucket,
    /// The highest seq retired (ended, cancelled, struck, retired at a freeze). Recheck fix: never the live seq.
    pub(crate) retired_floor: u32,
    /// The highest head accepted past the gate, kept apart from the floor.
    pub(crate) last_head_seq: Option<u32>,
    tick: u64,
    frames: u8,
    heads: u8,
    pub(crate) chunks: u8,
}

impl UploadSeat {
    pub(crate) fn new(attach_gen: u32, life: u32) -> Self {
        UploadSeat { attach_gen, life, ..Self::default() }
    }

    /// The seq of the upload being received (plan final §R.A1 `live_seq`), derived from `live` so the two never drift.
    /// The seat's pending capture for `mint_seq` still alive on tick `now` ([`PENDING_CAPTURE_TICKS`]).
    pub(crate) fn pending_capture(&self, mint_seq: u32, now: u64) -> Option<PendingCapture> {
        self.pending.iter().copied().find(|p| p.mint_seq == mint_seq && now.saturating_sub(p.at) <= PENDING_CAPTURE_TICKS)
    }

    pub(crate) fn live_seq(&self) -> Option<u32> {
        self.live.as_ref().map(|l| l.head.seq)
    }

    /// The frame gate (plan final §3.2 steps 1 and 2): counts the frame, then drops it unless it may be decoded.
    pub(crate) fn gate(&mut self, payload: &[u8], now: u64) -> Gate {
        if self.tick != now {
            (self.tick, self.frames, self.heads, self.chunks) = (now, 0, 0, 0);
        }
        if self.strikes >= STRIKES_TO_CLOSE || self.frames >= UPLOAD_FRAMES_PER_TICK {
            return Gate::Drop;
        }
        self.frames += 1;
        let Some((variant, seq)) = peek(payload) else { return Gate::Drop };
        match variant {
            0 => {
                if (self.retired_floor != 0 && seq <= self.retired_floor) || self.last_head_seq.is_some_and(|h| seq <= h) || self.heads >= HEADS_PER_TICK {
                    return Gate::Drop;
                }
                self.heads += 1;
                self.last_head_seq = Some(seq);
                Gate::Head
            }
            _ if self.live_seq() == Some(seq) => {
                match variant {
                    1 => Gate::Chunk,
                    2 => Gate::Cancel,
                    _ => Gate::Drop,
                }
            }
            // The challenge is out: its one answer, or a change of mind at any time before its save.
            2 if self.leaving.as_ref().is_some_and(|l| l.seq == seq) => Gate::Cancel,
            3 if self.leaving.as_ref().is_some_and(|l| l.seq == seq && l.sig.is_none()) => Gate::Prove,
            _ => Gate::Drop,
        }
    }

    /// Retire `seq`: the live upload of that seq ends and the floor rises to it. Returns the bytes released.
    pub(crate) fn retire(&mut self, seq: u32) -> usize {
        self.retired_floor = self.retired_floor.max(seq);
        match self.live.take() {
            Some(l) if l.head.seq == seq => l.head.len as usize,
            other => {
                self.live = other;
                0
            }
        }
    }

    /// A strike (a body or frame the host could not read): the live upload ends.
    pub(crate) fn strike(&mut self) -> usize {
        self.strikes = self.strikes.saturating_add(1);
        self.leaving = None;
        match self.live.as_ref().map(|l| l.head.seq) {
            Some(seq) => self.retire(seq),
            None => 0,
        }
    }
}

/// A completed upload waiting in the host FIFO for admission.
#[derive(Debug)]
pub(crate) struct Complete {
    pub(crate) slot: usize,
    pub(crate) who: super::plan_body::Who,
    pub(crate) head: UploadHead,
    pub(crate) buf: Vec<u8>,
}

/// The host's uploads: every seat's state, the admission FIFO and the host's per-tick chunk count.
#[derive(Debug, Default)]
pub(crate) struct PlanUploads {
    pub(crate) seats: std::collections::BTreeMap<usize, UploadSeat>,
    pub(crate) fifo: std::collections::VecDeque<Complete>,
    host_tick: u64,
    host_chunks: u32,
    scan_tick: u64,
    host_scans: u32,
    /// The world's refused-marks list, read again at every judge (`refused_marks::Kept::now`).
    pub(crate) refused: crate::refused_marks::Kept,
    /// When the last save a shelf asked for ended, committed or not.
    last_shelf_save: Option<u64>,
    /// How long that save took (a test says so itself: a busy machine's disk is not what it tests).
    pub(crate) shelf_save_took: std::time::Duration,
    /// Test only: the tick of each of them.
    #[cfg(test)]
    pub(crate) shelf_saves: Vec<u64>,
    /// Test only: capture volume scans run (plan final §R.4f).
    #[cfg(test)]
    pub(crate) scans_run: u32,
    /// Test only: frames decoded past the gate, and bodies inflated at admission.
    #[cfg(test)]
    pub(crate) decodes: u32,
    #[cfg(test)]
    pub(crate) inflates: u32,
}

impl PlanUploads {
    /// May a shelf save the world at `now` ([`shelf_wait`])?
    pub(crate) fn shelf_may_save(&self, now: u64) -> bool {
        self.last_shelf_save.is_none_or(|last| now.saturating_sub(last) >= shelf_wait(self.shelf_save_took))
    }

    /// A save a shelf asked for has ended at `now`, after `took`.
    pub(crate) fn shelf_saved(&mut self, now: u64, took: std::time::Duration) {
        self.last_shelf_save = Some(now);
        if !cfg!(test) {
            self.shelf_save_took = took;
        }
        #[cfg(test)]
        self.shelf_saves.push(now);
    }

    /// Test only: no shelf may save until [`SHELF_SAVE_TICKS`] after `tick`.
    #[cfg(test)]
    pub(crate) fn hold_shelf_saves(&mut self, tick: u64) {
        self.last_shelf_save = Some(tick);
    }

    /// The host's retained bytes (plan final §3.4, §R.A2): **an estimate of held allocations, not an encoded
    /// length alone** — a live or queued upload's declared `len` (its compressed buffer), an offer's `reserved`
    /// (the admitted body's bincode length plus [`QUOTE_ROW_CHARGE`] a quote row), and [`PENDING_CHARGE`] a
    /// pending capture. Owner note candidate: "encoded bytes held".
    pub(crate) fn charged(&self) -> usize {
        let seats: usize = self
            .seats
            .values()
            .map(|s| {
                s.live.as_ref().map_or(0, |l| l.head.len as usize)
                    + s.offer.as_ref().map_or(0, |o| o.reserved)
                    + s.leaving.as_ref().map_or(0, |l| l.reserved)
                    + s.pending.len() * PENDING_CHARGE
            })
            .sum();
        seats + self.fifo.iter().map(|c| c.head.len as usize).sum::<usize>()
    }

    /// Has the host accepted [`HOST_CHUNKS_PER_TICK`] chunks this tick? (A chunk past it waits in its queue.)
    pub(crate) fn host_chunks_full(&self, now: u64) -> bool {
        self.host_tick == now && self.host_chunks >= HOST_CHUNKS_PER_TICK
    }

    pub(crate) fn count_host_chunk(&mut self, now: u64) {
        if self.host_tick != now {
            (self.host_tick, self.host_chunks) = (now, 0);
        }
        self.host_chunks += 1;
    }

    /// A capture volume scan of the host's [`CAPTURE_SCANS_PER_TICK`] this tick (plan final §7.1, §R.4f): `true`
    /// and charged, or `false` with none left.
    pub(crate) fn take_host_scan(&mut self, now: u64) -> bool {
        if !self.host_scan_left(now) {
            return false;
        }
        if self.scan_tick != now {
            (self.scan_tick, self.host_scans) = (now, 0);
        }
        self.host_scans += 1;
        true
    }

    /// Has the host a capture scan left this tick (charging nothing)?
    pub(crate) fn host_scan_left(&self, now: u64) -> bool {
        self.scan_tick != now || self.host_scans < CAPTURE_SCANS_PER_TICK
    }

    /// Anything to do this tick (an idle host checks this and nothing more).
    pub(crate) fn busy(&self) -> bool {
        !self.fifo.is_empty() || self.seats.values().any(|s| s.live.is_some() || s.offer.is_some() || s.leaving.is_some())
    }
}

/// Is `packet` a tag-86 chunk (read from its bounded prefix)? The inbound pass leaves one waiting while the host
/// is past [`HOST_CHUNKS_PER_TICK`].
pub(crate) fn is_upload_chunk(packet: &[u8]) -> bool {
    matches!(crate::protocol::deserialize_header(packet), Some((crate::protocol::PacketType::PlanUpload, p)) if peek(p).is_some_and(|(v, _)| v == 1))
}

#[path = "plan_upload_serve.rs"]
mod serve;

#[path = "plan_build.rs"]
mod build;

#[cfg(test)]
#[path = "plan_upload_tests.rs"]
mod host_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_upload_wire::PlanUploadUp;

    fn head(seq: u32) -> Vec<u8> {
        bincode::serialize(&PlanUploadUp::Head(UploadHead {
            seq,
            purpose: UploadPurpose::Capture { mint_seq: 1 },
            form_marker: [0; 32],
            len: 10,
            chunks: 1,
        }))
        .unwrap()
    }
    fn chunk(seq: u32) -> Vec<u8> {
        bincode::serialize(&PlanUploadUp::Chunk { seq, index: 0, bytes: vec![0; 10] }).unwrap()
    }
    fn cancel(seq: u32) -> Vec<u8> {
        bincode::serialize(&PlanUploadUp::Cancel { seq }).unwrap()
    }
    fn go_live(s: &mut UploadSeat, seq: u32) {
        s.live = Some(LiveUpload {
            head: UploadHead { seq, purpose: UploadPurpose::Capture { mint_seq: 1 }, form_marker: [0; 32], len: 10, chunks: 1 },
            next: 0,
            buf: Vec::new(),
            started: 0,
            last_chunk: 0,
        });
    }

    #[test]
    fn the_live_seqs_chunk_and_cancel_pass_the_floor() {
        // Codex recheck blocker: after Head(7) is accepted, Chunk(7, 0) and Cancel(7) must reach their checks.
        let mut s = UploadSeat::new(1, 0);
        assert_eq!(s.gate(&head(7), 1), Gate::Head);
        go_live(&mut s, 7);
        assert_eq!(s.gate(&chunk(7), 1), Gate::Chunk);
        assert_eq!(s.gate(&cancel(7), 1), Gate::Cancel);
        assert_eq!(s.retire(7), 10, "the live upload's bytes come back");
        assert_eq!(s.gate(&chunk(7), 2), Gate::Drop, "retired: below the floor now");
        assert_eq!(s.gate(&head(7), 2), Gate::Drop, "a retired seq never heads again");
        assert_eq!(s.gate(&head(8), 2), Gate::Head);
    }

    #[test]
    fn frames_past_the_tick_cap_are_not_decoded() {
        let mut s = UploadSeat::new(1, 0);
        go_live(&mut s, 3);
        let passed = (0..20).filter(|_| s.gate(&chunk(3), 5) != Gate::Drop).count();
        assert_eq!(passed, usize::from(UPLOAD_FRAMES_PER_TICK));
        assert_eq!(s.gate(&chunk(3), 6), Gate::Chunk, "a new tick");
    }

    #[test]
    fn one_head_a_tick_and_heads_must_rise() {
        let mut s = UploadSeat::new(1, 0);
        assert_eq!(s.gate(&head(4), 1), Gate::Head);
        assert_eq!(s.gate(&head(5), 1), Gate::Drop, "a second head this tick");
        assert_eq!(s.gate(&head(4), 2), Gate::Drop, "not rising");
        assert_eq!(s.gate(&head(5), 2), Gate::Head);
    }

    #[test]
    fn a_chunk_or_cancel_of_another_seq_is_dropped() {
        let mut s = UploadSeat::new(1, 0);
        go_live(&mut s, 9);
        assert_eq!(s.gate(&chunk(10), 1), Gate::Drop);
        assert_eq!(s.gate(&cancel(8), 1), Gate::Drop);
        assert_eq!(s.gate(&[2, 0, 0, 0, 9, 0, 0], 1), Gate::Drop, "a short prefix");
        assert_eq!(s.gate(&[4, 0, 0, 0, 9, 0, 0, 0], 1), Gate::Drop, "an unknown variant");
        assert_eq!(s.gate(&[3, 0, 0, 0, 9, 0, 0, 0], 1), Gate::Drop, "a proof nothing asked for");
    }

    #[test]
    fn three_strikes_silence_the_seat_at_the_tag() {
        let mut s = UploadSeat::new(1, 0);
        go_live(&mut s, 1);
        assert_eq!(s.strike(), 10);
        s.strike();
        s.strike();
        let passed = (0..100u32).filter(|&k| s.gate(&head(100 + k), u64::from(k)) != Gate::Drop).count();
        assert_eq!(passed, 0, "100 heads after 3 strikes: no decode");
    }

    #[test]
    fn the_buckets_are_concrete() {
        let mut b = UploadBucket::default();
        assert_eq!((0..10).filter(|_| b.try_take(1, 0)).count(), 6);
        assert!(b.try_take(1, 200), "one back every 200 ticks");
        let mut sc = ScanBucket::default();
        assert_eq!((0..10).filter(|_| sc.try_take(1, 0)).count(), 4);
    }
}
