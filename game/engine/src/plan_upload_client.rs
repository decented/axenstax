//! Tier 3 S6b-2 (Agent 1b) — a joined seat's sender for packet 86 (`PlanUpload`): one live upload per
//! connection, exact chunks under the host's acks (credit [`UPLOAD_WINDOW_CHUNKS`], at most
//! [`UPLOAD_CHUNKS_PER_TICK`] a tick), and the answer (`Ready`, `Taken` or `None`) kept for the panel. Plan final
//! §3, draft §5.1. Native only.
//!
//! The upload is cancelled (a `Cancel` sent while the link is live) on: the panel closing, the seat's own death
//! and a handover drain (the caller: [`PlanUploadClient::cancel`]), a sign-in generation change, the link not
//! being live, and the deadline. It writes nothing durable: the body is already in the seat's own store.

use crate::plan_upload_wire::{
    chunk_count, chunk_len, head_in_bounds, PlanUploadDown, PlanUploadUp, UploadHead, UploadPurpose, UploadRefusal, CHUNK,
    UPLOAD_WINDOW_CHUNKS,
};

/// The most chunks the client sends in one tick (the host strikes a fifth).
pub(crate) const UPLOAD_CHUNKS_PER_TICK: usize = 4;
/// An upload with no answer this many ticks after its head is given up (past the host's own deadline).
pub(crate) const UPLOAD_CLIENT_DEADLINE_TICKS: u64 = 900;

/// What the host answered an upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UploadAnswer {
    /// A Build's quote: the admitted body's marker and the rows (the bounded decoder already checked them).
    Ready { seq: u32, marker: [u8; 32], rows: Vec<(u16, u32)> },
    /// A Capture's body was read (says nothing of whether a row was written).
    Taken { seq: u32 },
    Refused { seq: u32, why: UploadRefusal, detail: u8 },
}

impl UploadAnswer {
    pub fn seq(&self) -> u32 {
        match self {
            UploadAnswer::Ready { seq, .. } | UploadAnswer::Taken { seq } | UploadAnswer::Refused { seq, .. } => *seq,
        }
    }
}

#[derive(Debug)]
struct Sending {
    head: UploadHead,
    blob: Vec<u8>,
    /// The next chunk to send.
    next: u16,
    /// The next chunk the host has not acked (acks are cumulative: an ack for index k acks every chunk to k).
    acked: u16,
    started: u64,
    generation: u64,
    tick: u64,
    sent_this_tick: usize,
}

/// This connection's uploads (a new connection starts with none, from seq 1).
#[derive(Debug, Default)]
pub struct PlanUploadClient {
    last_seq: u32,
    live: Option<Sending>,
    answers: Vec<UploadAnswer>,
    /// What the host asked the live upload's maker to sign (a drawing being left).
    challenge: Option<(u32, crate::plan_mark::ShelfProof)>,
    cancels: Vec<u32>,
    /// A capture's upload waiting for its `PlanMinted` to go out (S6b-2 fix F1).
    queued_capture: Option<QueuedCapture>,
}

/// A joined capture's file-form upload, held until the ordered `PlanMinted` it names (`mint_seq`) has left the
/// client and no other upload is live (it never cancels a Build's).
#[derive(Debug)]
struct QueuedCapture {
    mint_seq: u32,
    blob: Vec<u8>,
    form_marker: [u8; 32],
    queued: u64,
    generation: u64,
}

impl PlanUploadClient {
    /// Start an upload of `blob` (the deflated `Incoming` in file form) for `purpose`; any live upload is
    /// cancelled first. `None`, and nothing started, when `blob` is outside the wire's bounds.
    pub fn start(&mut self, purpose: UploadPurpose, blob: Vec<u8>, form_marker: [u8; 32], tick: u64, generation: u64) -> Option<UploadHead> {
        let len = u32::try_from(blob.len()).ok()?;
        let chunks = u16::try_from(chunk_count(blob.len())).ok()?;
        if !head_in_bounds(len, chunks) {
            return None;
        }
        self.cancel();
        self.last_seq += 1;
        let head = UploadHead { seq: self.last_seq, purpose, form_marker, len, chunks };
        self.challenge = None;
        self.live = Some(Sending { head, blob, next: 0, acked: 0, started: tick, generation, tick, sent_this_tick: 0 });
        Some(head)
    }

    /// The live upload's seq, if any.
    pub fn live_seq(&self) -> Option<u32> {
        self.live.as_ref().map(|s| s.head.seq)
    }

    /// End the live upload (the panel closed, the seat died, a handover drain, a new start): a `Cancel` is owed.
    pub fn cancel(&mut self) {
        self.end(UploadRefusal::NotNow);
    }

    /// S6b-2 fix F2a (review major 5) — every end the host did not answer is still an answer: a `Cancel` is owed
    /// and `Refused { why }` is kept, so a panel waiting on this seq hears a terminal result and takes a fresh
    /// press (a panel that cancelled its own upload has already let go of the seq and ignores it).
    fn end(&mut self, why: UploadRefusal) {
        if let Some(s) = self.live.take() {
            self.cancels.push(s.head.seq);
            self.answers.push(UploadAnswer::Refused { seq: s.head.seq, why, detail: 0 });
        }
    }

    /// A reply from the host. An ack gives credit back; an answer ends the live upload of its seq. A reply for any
    /// other seq is ignored.
    pub fn receive(&mut self, down: PlanUploadDown) {
        let Some(s) = self.live.as_mut() else { return };
        let answer = match down {
            PlanUploadDown::Ack { seq, index } => {
                if seq == s.head.seq && index >= s.acked && index < s.next {
                    s.acked = index + 1;
                }
                return;
            }
            PlanUploadDown::Ready { seq, marker, rows } => UploadAnswer::Ready { seq, marker, rows: rows.0 },
            PlanUploadDown::Challenge { seq, proof } => {
                if seq == s.head.seq && matches!(s.head.purpose, UploadPurpose::Leave { .. }) {
                    self.challenge = Some((seq, proof));
                }
                return;
            }
            PlanUploadDown::Taken { seq } => UploadAnswer::Taken { seq },
            PlanUploadDown::None { seq, why, detail } => UploadAnswer::Refused { seq, why: UploadRefusal::from_wire(why), detail },
        };
        if answer.seq() == s.head.seq {
            self.live = None;
            self.answers.push(answer);
        }
    }

    /// Each tick: the chunks the credit allows (at most [`UPLOAD_WINDOW_CHUNKS`] unacked, at most
    /// [`UPLOAD_CHUNKS_PER_TICK`] this tick), or a cancel when the generation changed, the link is not live or
    /// the deadline passed.
    pub fn frame(&mut self, tick: u64, generation: u64, live: bool) -> Vec<PlanUploadUp> {
        let Some(s) = self.live.as_mut() else { return Vec::new() };
        if tick.saturating_sub(s.started) > UPLOAD_CLIENT_DEADLINE_TICKS {
            self.end(UploadRefusal::TimedOut);
            return Vec::new();
        }
        if !live || s.generation != generation {
            self.end(UploadRefusal::NotNow);
            return Vec::new();
        }
        if s.tick != tick {
            (s.tick, s.sent_this_tick) = (tick, 0);
        }
        let mut out = Vec::new();
        while s.next < s.head.chunks
            && usize::from(s.next - s.acked) < UPLOAD_WINDOW_CHUNKS
            && s.sent_this_tick < UPLOAD_CHUNKS_PER_TICK
        {
            let Some(n) = chunk_len(s.head.len, s.next) else { break };
            let start = usize::from(s.next) * CHUNK;
            out.push(PlanUploadUp::Chunk { seq: s.head.seq, index: s.next, bytes: s.blob[start..start + n].to_vec() });
            s.next += 1;
            s.sent_this_tick += 1;
        }
        out
    }

    /// The cancels owed (each sent once, when the link is live; dropped otherwise).
    pub fn take_cancels(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.cancels)
    }

    /// S6b-2 fix F1 — hold a capture's upload (`blob` in file form, its form marker) for the mint `mint_seq` until
    /// [`Self::due_capture`] lets it go; a later capture replaces it (the host keeps only the newest pending ones).
    pub fn queue_capture(&mut self, mint_seq: u32, blob: Vec<u8>, form_marker: [u8; 32], tick: u64, generation: u64) {
        self.queued_capture = Some(QueuedCapture { mint_seq, blob, form_marker, queued: tick, generation });
    }

    /// The queued capture's (purpose, blob, form marker), taken out, once its mint is no longer waiting
    /// (`mint_waiting` false) and no upload is live. Dropped, and `None`, past the client deadline or when the
    /// sign-in generation changed.
    pub fn due_capture(&mut self, tick: u64, generation: u64, mint_waiting: impl FnOnce(u32) -> bool) -> Option<(UploadPurpose, Vec<u8>, [u8; 32])> {
        let q = self.queued_capture.as_ref()?;
        if q.generation != generation || tick.saturating_sub(q.queued) > UPLOAD_CLIENT_DEADLINE_TICKS {
            self.queued_capture = None;
            return None;
        }
        if self.live.is_some() || mint_waiting(q.mint_seq) {
            return None;
        }
        let q = self.queued_capture.take()?;
        Some((UploadPurpose::Capture { mint_seq: q.mint_seq }, q.blob, q.form_marker))
    }

    /// Is a capture's upload queued (tests)?
    #[cfg(test)]
    pub fn capture_queued(&self) -> bool {
        self.queued_capture.is_some()
    }

    /// The challenge upload `seq` was asked, once.
    pub fn take_challenge(&mut self, seq: u32) -> Option<crate::plan_mark::ShelfProof> {
        self.challenge.take_if(|(s, _)| *s == seq).map(|(_, proof)| proof)
    }

    /// The answer to upload `seq`, taken out; the rest stay for the panel they belong to.
    pub fn take_answer(&mut self, seq: u32) -> Option<UploadAnswer> {
        let at = self.answers.iter().position(|a| a.seq() == seq)?;
        Some(self.answers.remove(at))
    }

    /// The answers taken in since the last call (the panel reads them).
    pub fn take_answers(&mut self) -> Vec<UploadAnswer> {
        std::mem::take(&mut self.answers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan_upload_wire::QuoteRows;

    fn capture() -> UploadPurpose {
        UploadPurpose::Capture { mint_seq: 1 }
    }

    fn chunks(ups: &[PlanUploadUp]) -> Vec<u16> {
        ups.iter().filter_map(|u| if let PlanUploadUp::Chunk { index, .. } = u { Some(*index) } else { None }).collect()
    }

    #[test]
    fn chunks_go_under_the_credit_and_the_tick_cap() {
        let mut c = PlanUploadClient::default();
        let head = c.start(capture(), vec![3; 5 * CHUNK + 7], [0; 32], 0, 1).unwrap();
        assert_eq!((head.seq, head.chunks), (1, 6));
        assert_eq!(chunks(&c.frame(1, 1, true)), vec![0, 1], "two unacked at most");
        assert!(c.frame(1, 1, true).is_empty());
        c.receive(PlanUploadDown::Ack { seq: 1, index: 1 });
        assert_eq!(chunks(&c.frame(2, 1, true)), vec![2, 3], "a cumulative ack gives both back");
        c.receive(PlanUploadDown::Ack { seq: 9, index: 3 });
        assert!(c.frame(3, 1, true).is_empty(), "another seq's ack gives nothing");
        c.receive(PlanUploadDown::Ack { seq: 1, index: 3 });
        let last = c.frame(4, 1, true);
        assert_eq!(chunks(&last), vec![4, 5]);
        let PlanUploadUp::Chunk { bytes, .. } = &last[1] else { unreachable!() };
        assert_eq!(bytes.len(), 7, "the last chunk is exact");
    }

    #[test]
    fn an_answer_ends_the_upload_and_is_kept() {
        let mut c = PlanUploadClient::default();
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.receive(PlanUploadDown::Taken { seq: 2 });
        assert_eq!(c.live_seq(), Some(1), "another seq's answer is ignored");
        c.receive(PlanUploadDown::Ready { seq: 1, marker: [4; 32], rows: QuoteRows(vec![(1, 2)]) });
        assert_eq!(c.live_seq(), None);
        assert_eq!(c.take_answers(), vec![UploadAnswer::Ready { seq: 1, marker: [4; 32], rows: vec![(1, 2)] }]);
        assert!(c.take_cancels().is_empty());
    }

    #[test]
    fn it_cancels_on_generation_link_deadline_and_a_new_start() {
        let mut c = PlanUploadClient::default();
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.frame(1, 2, true);
        assert_eq!(c.take_cancels(), vec![1], "a generation change");
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.frame(1, 1, false);
        assert_eq!(c.take_cancels(), vec![2], "the link not live");
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.frame(UPLOAD_CLIENT_DEADLINE_TICKS + 1, 1, true);
        assert_eq!(c.take_cancels(), vec![3], "the deadline");
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        assert_eq!(c.take_cancels(), vec![4], "a new start ends the live one");
        assert!(c.start(capture(), Vec::new(), [0; 32], 0, 1).is_none(), "an empty body is out of bounds");
    }

    /// S6b-2 fix F2a (review major 5) — the host dropped `Ready` for lack of headroom: the deadline ends the
    /// upload with a terminal `TimedOut` answer for its seq (a link or sign-in end says `NotNow`), never silence.
    #[test]
    fn a_deadline_or_a_silent_cancel_is_a_terminal_answer() {
        let mut c = PlanUploadClient::default();
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        assert!(c.frame(UPLOAD_CLIENT_DEADLINE_TICKS, 1, true).len() == 1 && c.take_answers().is_empty(), "not yet");
        c.frame(UPLOAD_CLIENT_DEADLINE_TICKS + 1, 1, true);
        assert_eq!(c.take_answers(), vec![UploadAnswer::Refused { seq: 1, why: UploadRefusal::TimedOut, detail: 0 }]);
        assert_eq!((c.live_seq(), c.take_cancels()), (None, vec![1]));
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.frame(1, 1, false);
        assert_eq!(c.take_answers(), vec![UploadAnswer::Refused { seq: 2, why: UploadRefusal::NotNow, detail: 0 }]);
        c.start(capture(), vec![1; 10], [0; 32], 0, 1);
        c.cancel();
        assert_eq!(c.take_answers().len(), 1, "a handover drain's cancel answers too");
        c.cancel();
        assert!(c.take_answers().is_empty(), "nothing live, nothing answered");
    }

    /// S6b-2 fix F1 — a joined capture's upload waits for its mint to leave and for a live upload to end (it
    /// never cancels one), then goes as `Capture { mint_seq }`; past the deadline or a sign-in change it is dropped.
    #[test]
    fn a_queued_capture_waits_for_its_mint_and_the_live_upload() {
        let mut c = PlanUploadClient::default();
        c.queue_capture(7, vec![1; 10], [2; 32], 0, 1);
        assert!(c.due_capture(1, 1, |m| m == 7).is_none(), "its PlanMinted is still queued");
        c.start(UploadPurpose::Build { anchor: [0; 3], rot: 0, hotbar_slot: 0 }, vec![1; 10], [0; 32], 1, 1);
        assert!(c.due_capture(2, 1, |_| false).is_none(), "a live Build is not cancelled for it");
        assert!(c.take_cancels().is_empty());
        c.receive(PlanUploadDown::Taken { seq: 1 });
        assert_eq!(c.due_capture(3, 1, |_| false), Some((UploadPurpose::Capture { mint_seq: 7 }, vec![1; 10], [2; 32])));
        assert!(!c.capture_queued(), "taken once");
        c.queue_capture(8, vec![1; 10], [2; 32], 0, 1);
        assert!(c.due_capture(4, 2, |_| false).is_none() && !c.capture_queued(), "a sign-in change drops it");
        c.queue_capture(9, vec![1; 10], [2; 32], 0, 1);
        assert!(c.due_capture(UPLOAD_CLIENT_DEADLINE_TICKS + 1, 1, |_| true).is_none() && !c.capture_queued(), "the deadline drops it");
    }
}
