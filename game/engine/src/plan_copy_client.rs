//! Tier 3 S6b-1 (B5) — a joined seat's read of the Plan behind an Architect Plaque (packet 81), on the client
//! (plan §5.2). Native only: the web build has no joined play.
//!
//! One read at a time. A press opens it (a rising read number, the plaque's cell, and ONE snapshot of the
//! sign-in generation); the head must name that read and cell and pass `plan_body_wire::head_in_bounds` before
//! anything is allocated; each chunk must be the next one at exactly `plan_body_wire::chunk_len`; every chunk
//! received is acked on receipt (`PlanBodyAck`, the host's credit window), taken or not; after the last chunk the body is inflated and decoded
//! under `MAX_BODY` and must be the canonical unmarked copy the head named (`plan::marker` equal and
//! `plan_copy::is_canonical_copy`). Nothing is written: the body stays in memory until the take (B6).
//!
//! The read is dropped (nothing stored, nothing sent) when its window closes or moves to another plaque (every
//! close path ends in `PlayerSlot::close_plaque`; [`PlanReadClient::frame`] sees it), at the seat's own death,
//! when a handover drain begins, when the connection ends, and when the sign-in generation changes. It stops,
//! saying why, at a refusal, a bad head or chunk, a body that is not the canonical copy, or a timeout: no head or
//! next chunk within [`CHUNK_GAP_TICKS`], or the whole read past [`READ_TIMEOUT_TICKS`]. A reply that names no
//! open read is dropped unread.

use crate::plan::PlanData;
use crate::plan_body_wire::{chunk_len, head_in_bounds, NoBody, PlanBodyAck, PlanBodyReply, PlanBodyRequest, MAX_BODY};
use crate::plan_copy::CopyRefusal;

/// A read with no head, or no next chunk, this many ticks after the last word from the host stops (10 s).
pub const CHUNK_GAP_TICKS: u64 = 200;
/// A whole read not verified this many ticks after its press stops (30 s).
pub const READ_TIMEOUT_TICKS: u64 = 600;

/// Why a read stopped: what the plaque window says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStop {
    /// The host said no (`None { why }`).
    Refused(NoBody),
    /// A head or chunk that is not what this read expects, or the sign-in changed.
    LookAgain,
    /// The host went quiet past a timeout.
    TryAgain,
    /// The body is not the canonical copy its head named.
    NotKept,
    /// Fix round (B4-B9 review): the host's head says paid, and the window holds no Blueprint Paper.
    NeedPaper,
    /// Fix round (B4-B9 review): no free bag slot for the Plan.
    NoRoom,
}

impl ReadStop {
    pub fn words(self) -> &'static str {
        match self {
            ReadStop::Refused(why) => why.words(),
            ReadStop::LookAgain => CopyRefusal::LookAgain.words(),
            ReadStop::TryAgain => crate::plan_body_wire::TRY_AGAIN,
            ReadStop::NotKept => CopyRefusal::NotKept.words(),
            ReadStop::NeedPaper => CopyRefusal::NoPaper.words(),
            ReadStop::NoRoom => CopyRefusal::NoRoom.words(),
        }
    }
}

/// The host's quote for one plaque: the canonical copy's marker and whether it is free there now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quote {
    pub marker: [u8; 32],
    pub free: bool,
}

/// A read whose body has been checked: what a take sends, and the body it will store.
#[derive(Clone, Debug, PartialEq)]
pub struct Verified {
    pub seq: u32,
    pub cell: [i32; 3],
    /// The drawing asked for, when it was a Library's shelf that was asked.
    pub shelf: Option<[u8; 32]>,
    pub quote: Quote,
    pub body: PlanData,
    /// A marked body's verified mark row (its key, signature and checked ancestors), kept through the take so a
    /// later upload of the copy is still marked (S6b-2 fix F1); `None` for an unmarked copy.
    pub row: Option<(crate::plan_mark::MarkKey, crate::plan_tables::MarkRow)>,
    /// The sign-in generation at the press (`native_signer::generation`).
    pub generation: u64,
    /// When the last chunk arrived (the take waits at most the host's offer life from here).
    pub at: u64,
    /// The plaque window's opening the press was made in (`PlayerSlot::plaque_opening`): the take is made only
    /// in that same opening (fix round, B4-B9 review).
    pub opening: u64,
}

#[derive(Debug)]
enum Phase {
    AwaitHead,
    Chunks { len: u32, chunks: u16, blob: Vec<u8>, next: u16 },
}

#[derive(Debug)]
struct OpenRead {
    seq: u32,
    cell: [i32; 3],
    shelf: Option<[u8; 32]>,
    generation: u64,
    opening: u64,
    started: u64,
    heard: u64,
    quote: Option<Quote>,
    /// Tier 3 S6b-2 (§9): the head was a `MarkedHead` (the chunks carry a file-form `Incoming`).
    marked: bool,
    phase: Phase,
}

#[cfg(test)]
thread_local! {
    /// Test only: bytes reserved for chunk buffers on this thread.
    pub(crate) static RESERVED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One connection's read (a `RemoteClient` holds one).
#[derive(Debug, Default)]
pub struct PlanReadClient {
    next_seq: u32,
    open: Option<OpenRead>,
    verified: Option<Verified>,
    stopped: Option<([i32; 3], ReadStop)>,
    /// The host's last quote, by cell: it wins over the window's own guess until the window closes.
    quote: Option<([i32; 3], Quote)>,
    /// What the window held at the last frame, `(paper, room)` (fix round 2): a head is judged on arrival.
    window: Option<(bool, bool)>,
    /// Reads this client stopped itself, for the host to stop sending (fix round 2).
    cancels: Vec<u32>,
}

impl PlanReadClient {
    /// Open a read of the plaque at `cell` (any read or verified body before it goes). The request to send.
    /// Tests only: the game opens in the window's opening (`open_in`).
    #[cfg(test)]
    pub fn open(&mut self, cell: [i32; 3], now: u64, generation: u64) -> PlanBodyRequest {
        self.open_in(cell, None, now, generation, 0)
    }

    /// A read of the plaque at `cell`, or with `shelf` of that drawing in the Library whose Work Plaque is at `cell`, made in
    /// the window opening `opening` (`PlayerSlot::plaque_opening`).
    pub fn open_in(&mut self, cell: [i32; 3], shelf: Option<[u8; 32]>, now: u64, generation: u64, opening: u64) -> PlanBodyRequest {
        if let Some(old) = self.open.take() {
            self.cancels.push(old.seq);
        }
        self.abandon_verified();
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        let seq = self.next_seq;
        self.stopped = None;
        self.open = Some(OpenRead { seq, cell, shelf, generation, opening, started: now, heard: now, quote: None, marked: false, phase: Phase::AwaitHead });
        PlanBodyRequest { seq, cell, shelf }
    }

    /// Drop the open read and any verified body (nothing stored, nothing sent); the window's quote goes too.
    pub fn cancel(&mut self) {
        if let Some(open) = self.open.take() {
            self.cancels.push(open.seq);
        }
        self.abandon_verified();
        self.stopped = None;
        self.quote = None;
    }

    /// The open read stops with `why`; unless the host itself refused it, the host is told (a cancel).
    fn stop(&mut self, why: ReadStop) {
        if let Some(open) = self.open.take() {
            if !matches!(why, ReadStop::Refused(_)) {
                self.cancels.push(open.seq);
            }
            self.stopped = Some((open.cell, why));
        }
    }

    /// A tag-81 reply. `Some(ack)` for every chunk received (the caller sends it), taken or not.
    pub fn receive(&mut self, reply: PlanBodyReply, now: u64) -> Option<PlanBodyAck> {
        let marked = matches!(reply, PlanBodyReply::MarkedHead { .. });
        match reply {
            PlanBodyReply::None { seq, why } => {
                if self.open.as_ref().is_some_and(|o| o.seq == seq) {
                    self.stop(ReadStop::Refused(NoBody::from_wire(why)));
                } else if let Some(v) = self.verified.as_ref().filter(|v| v.seq == seq) {
                    // The host let the offer go while the take waited.
                    self.stopped = Some((v.cell, ReadStop::Refused(NoBody::from_wire(why))));
                    self.verified = None;
                }
                None
            }
            PlanBodyReply::Head { seq, cell, marker, free, len, chunks } | PlanBodyReply::MarkedHead { seq, cell, marker, free, len, chunks } => {
                let open = self.open.as_mut().filter(|o| o.seq == seq)?;
                open.marked = marked;
                if !matches!(open.phase, Phase::AwaitHead) || cell != open.cell || !head_in_bounds(len, chunks) {
                    self.stop(ReadStop::LookAgain);
                    return None;
                }
                // Bounded by the check above (`len <= MAX_BODY`), and only now.
                #[cfg(test)]
                RESERVED.with(|n| n.set(n.get() + len as usize));
                open.phase = Phase::Chunks { len, chunks, blob: Vec::with_capacity(len as usize), next: 0 };
                open.heard = now;
                let quote = Quote { marker, free };
                open.quote = Some(quote);
                self.quote = Some((cell, quote));
                // Fix round 2 (recheck): judged now, before any chunk of the same poll is taken.
                if let Some((paper, room)) = self.window {
                    self.check_head(paper, room);
                }
                None
            }
            PlanBodyReply::Chunk { seq, index, bytes } => {
                // Fix round (B4-B9 review): acked on RECEIPT, whatever becomes of it (the host's proof the chunk
                // has left its queue; it credits only a chunk it sent, in order).
                let ack = Some(PlanBodyAck { seq, index });
                let Some(open) = self.open.as_mut().filter(|o| o.seq == seq) else { return ack };
                let Phase::Chunks { len, chunks, blob, next } = &mut open.phase else {
                    self.stop(ReadStop::LookAgain);
                    return ack;
                };
                if index != *next || chunk_len(*len, index) != Some(bytes.len()) {
                    self.stop(ReadStop::LookAgain);
                    return ack;
                }
                blob.extend_from_slice(&bytes);
                *next += 1;
                open.heard = now;
                if *next == *chunks {
                    self.finish(now);
                }
                ack
            }
        }
    }

    /// The last chunk arrived: inflate, decode and check the body in memory.
    fn finish(&mut self, now: u64) {
        let Some(open) = self.open.take() else { return };
        let (Phase::Chunks { blob, .. }, Some(quote)) = (open.phase, open.quote) else { return };
        let bytes = crate::plan_keep::inflate_bounded(&blob, MAX_BODY);
        let body = if open.marked {
            // Tier 3 S6b-2 (§9, §R.3): file form exactly, admitted, marked, the head's marker; its row kept (F1).
            bytes
                .and_then(|bytes| crate::bounded::decode::<crate::plan_file::Incoming>(&bytes, MAX_BODY, crate::bounded::Trailing::Reject).ok())
                .and_then(|incoming| crate::plan_copy::receive_marked_rows(incoming, quote.marker, open.shelf.is_some()))
                .map(|(body, row)| (body, Some(row)))
        } else {
            bytes
                .and_then(|bytes| crate::bounded::decode::<PlanData>(&bytes, MAX_BODY, crate::bounded::Trailing::Reject).ok())
                .filter(crate::plan_copy::is_canonical_copy)
                .map(|body| crate::plan_copy::as_held(body, open.shelf.is_some()))
                .filter(|body| crate::plan::marker(body) == quote.marker)
                .map(|body| (body, None))
        };
        match body {
            Some((body, row)) => {
                self.verified = Some(Verified { seq: open.seq, cell: open.cell, shelf: open.shelf, quote, body, row, generation: open.generation, at: now, opening: open.opening })
            }
            None => {
                // Fix round 3: the host made an offer for it; tell it to go.
                self.cancels.push(open.seq);
                self.stopped = Some((open.cell, if open.marked { ReadStop::LookAgain } else { ReadStop::NotKept }));
            }
        }
    }

    /// Each frame: drop the read (and a verified body) if its window is not open at its plaque now, or the
    /// sign-in generation is not the press's; stop an open read past a timeout.
    pub fn frame(&mut self, now: u64, window: Option<[i32; 3]>, generation: u64) {
        let cell = self.open.as_ref().map(|o| (o.cell, o.generation)).or(self.verified.as_ref().map(|v| (v.cell, v.generation)));
        if let Some((cell, at)) = cell {
            if window != Some(cell) {
                return self.cancel();
            }
            if generation != at {
                if let Some(open) = self.open.take() {
                    self.cancels.push(open.seq);
                }
                self.abandon_verified();
                self.stopped = Some((cell, ReadStop::LookAgain));
                return;
            }
        } else if self.quote.is_some_and(|(c, _)| window != Some(c)) || self.stopped.is_some_and(|(c, _)| window != Some(c)) {
            // The window closed or moved: its quote and its line go with it.
            self.quote = None;
            self.stopped = None;
        }
        if let Some(open) = &self.open
            && (now.saturating_sub(open.heard) > CHUNK_GAP_TICKS || now.saturating_sub(open.started) > READ_TIMEOUT_TICKS)
        {
            self.stop(ReadStop::TryAgain);
        }
    }

    /// The window opening the open read or its verified body belongs to.
    pub fn opening(&self) -> Option<u64> {
        self.open.as_ref().map(|o| o.opening).or(self.verified.as_ref().map(|v| v.opening))
    }

    /// Each frame, with what the window holds now (plan §5.2 step 2): a read whose head has come stops at once,
    /// before the body, if the host says paid and `has_paper` is false, or if `has_room` is false.
    pub fn check_head(&mut self, has_paper: bool, has_room: bool) {
        let Some(quote) = self.open.as_ref().and_then(|o| o.quote) else { return };
        if !quote.free && !has_paper {
            self.stop(ReadStop::NeedPaper);
        } else if !has_room {
            self.stop(ReadStop::NoRoom);
        }
    }

    /// Each frame, before the poll (fix round 2): what the window holds, so a head is judged the moment it arrives.
    pub fn set_window(&mut self, has_paper: bool, has_room: bool) {
        self.window = Some((has_paper, has_room));
    }

    /// The reads this client stopped itself since the last call: the caller tells the host.
    pub fn take_cancels(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.cancels)
    }

    /// The plaque an open read is reading.
    pub fn reading(&self) -> Option<[i32; 3]> {
        self.open.as_ref().map(|o| o.cell)
    }

    /// The shelf's drawing being read, or read and waiting for its take.
    pub fn reading_drawing(&self) -> Option<[u8; 32]> {
        self.open.as_ref().and_then(|o| o.shelf).or(self.verified.as_ref().and_then(|v| v.shelf))
    }

    /// The checked body, waiting for its take.
    pub fn verified(&self) -> Option<&Verified> {
        self.verified.as_ref()
    }

    /// The checked body goes without its take (fix round 3): the host is told, so its offer goes too.
    pub fn abandon_verified(&mut self) {
        if let Some(v) = self.verified.take() {
            self.cancels.push(v.seq);
        }
    }

    /// Hand the checked body to the take (B6).
    pub fn take_verified(&mut self) -> Option<Verified> {
        self.verified.take()
    }

    /// Why the last read at `cell` stopped, if it did.
    pub fn stopped_at(&self, cell: [i32; 3]) -> Option<ReadStop> {
        self.stopped.filter(|(c, _)| *c == cell).map(|(_, why)| why)
    }

    /// The host's quote for `cell`, once a head for it has arrived in this window.
    pub fn quote_at(&self, cell: [i32; 3]) -> Option<Quote> {
        self.quote.filter(|(c, _)| *c == cell).map(|(_, q)| q)
    }
}

#[cfg(test)]
mod tests;
