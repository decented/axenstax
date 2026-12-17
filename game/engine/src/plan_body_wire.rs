//! Packet 81, `PlanBody` (Tier 3 S6b-1, protocol v111): a joined seat reads the Plan behind an
//! Architect Plaque before it takes a copy. Native only: the web build has no joined play.
//!
//! * Up, a [`PlanBodyRequest`]: the client's read number (strictly rising per connection), the plaque's cell, and
//!   the design asked for when it is a Library's shelf being read. 17 bytes, or 49 with a design.
//! * Up, a [`PlanBodyAck`] for each chunk the client has checked: the credit window (independent review of B1 to B3,
//!   fix 1). Six bytes, told apart from a request by its length.
//! * Down, a [`PlanBodyReply`]: a [`PlanBodyReply::Head`] (the canonical unmarked copy's marker, the
//!   host's price and the deflated length), then the body in [`PlanBodyReply::Chunk`]s of exactly
//!   [`CHUNK`] bytes but the last, or a [`PlanBodyReply::None`] saying why not ([`NoBody`]).
//!
//! A copy from a shelf is marked as one (`PlanLicense::LibraryCopy`) by the client that asked the shelf for it: the
//! body on the wire is in the same form as any other, and the head's marker is the marked copy's.
//!
//! The body on the wire is the deflated store encoding (`plan_keep::deflate(plan_keep::encode(..))`)
//! of `plan_copy::canonical_copy` of the kept body. Every bound here is checked by the client
//! before it allocates ([`head_in_bounds`], [`chunk_len`]); the inflate and the decode are bounded
//! by [`MAX_BODY`] as well (`plan_keep::inflate_bounded`, `bounded::decode`).

use serde::{Deserialize, Serialize};

/// The length of every chunk but the last (bytes).
pub const CHUNK: usize = 16_384;
/// The largest body: its deflated length, its inflated length and its bincode each (the keep's own bound).
pub const MAX_BODY: u64 = crate::plan_wash::MAX_KEEPABLE_BYTES;
/// The most chunks one body takes (`MAX_BODY / CHUNK`).
pub const MAX_CHUNKS: u16 = 64;

/// Client to server: read the Plan behind the Architect Plaque at `cell`, or, with `shelf`, the drawing of that design on
/// the shelf of the Library whose Work Plaque is at `cell` (Spec W §3.7a). `seq` rises strictly per connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBodyRequest {
    pub seq: u32,
    pub cell: [i32; 3],
    pub shelf: Option<[u8; 32]>,
}

/// Client to server: chunk `index` of the read numbered `seq` arrived whole and in order. The host sends a
/// seat's next chunk only while its chunks not yet acked stay within its credit window
/// (`hosted_server::plan_body::PLAN_WINDOW_BYTES`). Fixed size (6 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBodyAck {
    pub seq: u32,
    pub index: u16,
}

/// Client to server (fix round 2): the client stopped the read numbered `seq` itself (its window closed, a paid
/// head and no paper, a timeout): the host stops sending it. Fixed size (4 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBodyCancel {
    pub seq: u32,
}

/// Server to client: the answer to the read numbered `seq`. Wire-stable, APPEND ONLY: Head = 0,
/// Chunk = 1, None = 2, MarkedHead = 3 (v114).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanBodyReply {
    /// The copy the host will hand: its marker, whether it is free here now, the deflated length and
    /// the number of chunks that follow. Only the head carries the cell.
    Head { seq: u32, cell: [i32; 3], marker: [u8; 32], free: bool, len: u32, chunks: u16 },
    /// Chunk `index` of the read `seq`.
    Chunk { seq: u32, index: u16, bytes: Vec<u8> },
    /// No body (or no more of it): `why` is a [`NoBody`] code.
    None { seq: u32, why: u8 },
    /// Tier 3 S6b-2 (§9, §R.3): as `Head`, for a marked copy. The chunks carry the deflated bincode of a
    /// `plan_file::Incoming` whose body is in file form exactly; `marker` is the admitted body's.
    MarkedHead { seq: u32, cell: [i32; 3], marker: [u8; 32], free: bool, len: u32, chunks: u16 },
}

/// Why a read gets no body. Wire-stable, APPEND ONLY (`to_wire`); an unknown code reads as
/// [`NoBody::NotNow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoBody {
    NotNow = 0,
    OutOfReach = 1,
    NotThatBlock = 2,
    NotKept = 3,
    Asleep = 4,
    RefusedMark = 5,
    TooLarge = 6,
    Busy = 7,
    Changed = 8,
    TimedOut = 9,
}

impl NoBody {
    pub fn to_wire(self) -> u8 {
        self as u8
    }

    /// An unknown code (a newer server) reads as `NotNow`.
    pub fn from_wire(code: u8) -> Self {
        use NoBody::*;
        match code {
            1 => OutOfReach,
            2 => NotThatBlock,
            3 => NotKept,
            4 => Asleep,
            5 => RefusedMark,
            6 => TooLarge,
            7 => Busy,
            8 => Changed,
            9 => TimedOut,
            _ => NotNow,
        }
    }

    /// What the plaque window says (the S6a refusal words where one exists; `NotNow` is silent).
    pub fn words(self) -> &'static str {
        use crate::plan_copy::CopyRefusal;
        match self {
            NoBody::NotNow => CopyRefusal::NotNow.words(),
            NoBody::OutOfReach => CopyRefusal::OutOfReach.words(),
            NoBody::NotThatBlock => CopyRefusal::NotThatBlock.words(),
            NoBody::NotKept | NoBody::TooLarge => CopyRefusal::NotKept.words(),
            NoBody::Asleep => CopyRefusal::Asleep.words(),
            NoBody::RefusedMark => CopyRefusal::RefusedMark.words(),
            NoBody::Busy | NoBody::TimedOut => TRY_AGAIN,
            NoBody::Changed => CopyRefusal::LookAgain.words(),
        }
    }
}

/// What a busy host or a read past its time says.
pub const TRY_AGAIN: &str = "Try again in a moment.";

/// The number of chunks a body of deflated length `len` takes: `ceil(len / CHUNK)`.
pub fn chunk_count(len: usize) -> usize {
    len.div_ceil(CHUNK)
}

/// The client's check of a head, before any allocation: `1 <= len <= MAX_BODY`, `chunks ==
/// ceil(len / CHUNK)` and `chunks <= MAX_CHUNKS`.
pub fn head_in_bounds(len: u32, chunks: u16) -> bool {
    let len = len as u64;
    (1..=MAX_BODY).contains(&len) && chunks <= MAX_CHUNKS && chunk_count(len as usize) == usize::from(chunks)
}

/// The exact length chunk `index` of a body of deflated length `len` must have, or `None` past the
/// last chunk: `CHUNK` for every chunk but the last, and the rest (1 to `CHUNK`) for the last.
pub fn chunk_len(len: u32, index: u16) -> Option<usize> {
    let len = len as usize;
    let start = usize::from(index).checked_mul(CHUNK)?;
    (start < len).then(|| (len - start).min(CHUNK))
}

/// A deflated body split into its chunks, in order (the server cuts each chunk as it sends it; tests read them whole).
#[cfg(test)]
pub fn chunks_of(blob: &[u8]) -> impl Iterator<Item = &[u8]> {
    blob.chunks(CHUNK)
}

#[cfg(test)]
mod tests;
