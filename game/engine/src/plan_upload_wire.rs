//! Packet 86, `PlanUpload` (Tier 3 S6b-2, protocol v114): a joined Mirror seat sends the host a Plan
//! body, for an auto-build ([`UploadPurpose::Build`]), for the credit of a capture it just made
//! ([`UploadPurpose::Capture`]), or to leave a drawing in a Library ([`UploadPurpose::Leave`]). Native only: the web build has no joined play.
//!
//! * Up, a [`PlanUploadUp`]: a [`PlanUploadUp::Head`] (the purpose, the body's marker, its deflated
//!   length and chunk count), the body in [`PlanUploadUp::Chunk`]s of exactly [`CHUNK`] bytes but the
//!   last (sent only under the host's acks: [`UPLOAD_WINDOW_CHUNKS`]), or a [`PlanUploadUp::Cancel`].
//! * Down, a [`PlanUploadDown`]: an [`PlanUploadDown::Ack`] per accepted chunk, a build quote
//!   ([`PlanUploadDown::Ready`]), [`PlanUploadDown::Taken`] for a capture (whether or not a row was
//!   written: no per-person signal), or [`PlanUploadDown::None`] saying why not ([`UploadRefusal`]).
//!
//! Leaving a drawing (v121, Spec W §3.7a) takes one more turn each way: the host judges the body and asks for proof
//! ([`PlanUploadDown::Challenge`]), the maker's game signs that with the secret it keeps for the Plan's mark and sends
//! the signature alone ([`PlanUploadUp::Prove`]), and [`PlanUploadDown::Taken`] comes only once the world is saved.
//!
//! The body is `plan_keep::deflate(bincode(plan_file::Incoming))` in file form, so no typed text
//! leaves the joiner's machine; the host refuses a body that is not its own file form. The head
//! carries no marker of the held Plan (that would be title-derived; plan final §8). Every bound is
//! checked by the host before it allocates, with packet 81's own constants.
//!
//! No new title-derived field is in this protocol. One existing value moves (plan final §R.5a, Spec 08
//! §9.0.4): a joined capture newly marked here is re-reported through `PlanMinted`, and since
//! `plan::marker` hashes the body and the mark key is part of it, the C3c-3a window marker for that Plan
//! takes a new value on the same channel. It is saved nowhere new.
#![allow(dead_code, unused_imports)] // BRIDGE: Tier 3 S6b-2 — `COULD_NOT_READ`, `is_strike` and `MAX_CHUNKS` are read by the panel (Agent 3) and the judge (Agent 2); remove when they land.


use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};

pub use crate::plan_body_wire::{chunk_count, chunk_len, head_in_bounds, CHUNK, MAX_BODY, MAX_CHUNKS};

/// The most rows a build quote carries (one per block id; far above today's block count).
pub const MAX_QUOTE_ROWS: usize = 512;
/// The client's credit: chunks sent and not yet acked.
pub const UPLOAD_WINDOW_CHUNKS: usize = 2;

/// Client to server. Wire-stable, APPEND ONLY: Head = 0, Chunk = 1, Cancel = 2, Prove = 3 (v121).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanUploadUp {
    Head(UploadHead),
    Chunk { seq: u32, index: u16, bytes: Vec<u8> },
    Cancel { seq: u32 },
    /// The answer to the [`PlanUploadDown::Challenge`] of upload `seq`.
    Prove {
        seq: u32,
        #[serde(with = "crate::plan_mark::sig64")]
        sig: [u8; 64],
    },
}

/// The head of an upload. `seq` rises strictly per connection; `form_marker` is `plan::marker` of the
/// body's `Incoming.plan` (file form); `len` the deflated length; `chunks` `ceil(len / CHUNK)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadHead {
    pub seq: u32,
    pub purpose: UploadPurpose,
    pub form_marker: [u8; 32],
    pub len: u32,
    pub chunks: u16,
}

/// What an upload is for. Wire-stable, APPEND ONLY: Build = 0, Capture = 1, Leave = 2 (v121).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UploadPurpose {
    /// Quote an auto-build at `anchor` turned `rot` (0..=3) from the Plan in `hotbar_slot`.
    Build { anchor: [i32; 3], rot: u8, hotbar_slot: u8 },
    /// The body of the capture the host parked under `mint_seq`.
    Capture { mint_seq: u32 },
    /// Leave the drawing on the shelf of the Library whose Work Plaque is at `plaque`.
    Leave { plaque: [i32; 3] },
}

/// Server to client. Wire-stable, APPEND ONLY: Ack = 0, Ready = 1, None = 2, Taken = 3, Challenge = 4 (v121).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanUploadDown {
    Ack { seq: u32, index: u16 },
    /// The admitted body's marker and the host's quote (sorted by block id; empty in Creative).
    Ready { seq: u32, marker: [u8; 32], rows: QuoteRows },
    /// `why` is an [`UploadRefusal`] code; `detail` a `PlacementCheck` code for `Placement`, a `ShelfRefusal`
    /// code for `Shelf`, else 0.
    None { seq: u32, why: u8, detail: u8 },
    /// A capture's body was read, or a drawing is on the shelf and in the world's save.
    Taken { seq: u32 },
    /// The drawing of upload `seq` may be left once its maker's game has signed `proof`.
    Challenge { seq: u32, proof: crate::plan_mark::ShelfProof },
}

/// A build quote: `(block id, count)` rows. Decoded through one bounded visitor: at most
/// [`MAX_QUOTE_ROWS`] rows (refused before any is read when the length says more), block ids strictly
/// rising, every count at least 1.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct QuoteRows(pub Vec<(u16, u32)>);

impl<'de> Deserialize<'de> for QuoteRows {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = QuoteRows;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "at most {MAX_QUOTE_ROWS} rows, ids rising, counts >= 1")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<QuoteRows, A::Error> {
                if let Some(n) = seq.size_hint().filter(|&n| n > MAX_QUOTE_ROWS) {
                    return Err(serde::de::Error::invalid_length(n, &self));
                }
                let mut out: Vec<(u16, u32)> = Vec::new();
                while let Some((id, count)) = seq.next_element::<(u16, u32)>()? {
                    if out.len() == MAX_QUOTE_ROWS {
                        return Err(serde::de::Error::invalid_length(MAX_QUOTE_ROWS + 1, &self));
                    }
                    if count == 0 || out.last().is_some_and(|&(prev, _)| prev >= id) {
                        return Err(serde::de::Error::invalid_value(serde::de::Unexpected::Unsigned(u64::from(id)), &self));
                    }
                    out.push((id, count));
                }
                Ok(QuoteRows(out))
            }
        }
        d.deserialize_seq(V)
    }
}

/// The digest a `PlanBuild` carries for the quote it buys: SHA-256 over `"axenstax-quote-v1"` and the
/// bincode of the rows.
pub fn quote_digest(rows: &[(u16, u32)]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"axenstax-quote-v1");
    h.update(bincode::serialize(rows).expect("rows encode"));
    h.finalize().into()
}

/// Why an upload gets no quote. Wire-stable, APPEND ONLY (`to_wire`); an unknown code reads as
/// [`UploadRefusal::NotNow`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadRefusal {
    NotNow = 0,
    Busy = 1,
    TooLarge = 2,
    Malformed = 3,
    WrongMarker = 4,
    NotFileForm = 5,
    Unsound = 6,
    RefusedMark = 7,
    KeepFull = 8,
    DesignTooLong = 9,
    Placement = 10,
    OutOfReach = 11,
    TimedOut = 12,
    Changed = 13,
    NoUploads = 14,
    ForeignPlot = 15,
    SignIn = 16,
    NoRoomForBuilder = 17,
    /// A Library's shelf said no: `detail` is a `ShelfRefusal` code (v121).
    Shelf = 18,
}

/// What the joined panel says for a refusal the host could not read (one line, so a strike is never
/// announced as one).
pub const COULD_NOT_READ: &str = "The host couldn't read that Plan.";

/// [`UploadRefusal::RefusedMark`]'s `detail` when a dedicated server's "Plans from outside" setting said no (the
/// final security review, L8): such a server has no host seat, so under its default (`host`) no joiner may build
/// or shelve a Plan brought in. An older client reads the detail as nothing and keeps the plain refusal.
pub const OUTSIDE_CLOSED: u8 = 1;

/// What the joined panel says for [`OUTSIDE_CLOSED`].
pub const OUTSIDE_CLOSED_WORDS: &str = "The person who runs this server hasn't opened it to Plans from outside.";

impl UploadRefusal {
    pub fn to_wire(self) -> u8 {
        self as u8
    }

    /// An unknown code (a newer server) reads as `NotNow`.
    pub fn from_wire(code: u8) -> Self {
        use UploadRefusal::*;
        match code {
            1 => Busy,
            2 => TooLarge,
            3 => Malformed,
            4 => WrongMarker,
            5 => NotFileForm,
            6 => Unsound,
            7 => RefusedMark,
            8 => KeepFull,
            9 => DesignTooLong,
            10 => Placement,
            11 => OutOfReach,
            12 => TimedOut,
            13 => Changed,
            14 => NoUploads,
            15 => ForeignPlot,
            16 => SignIn,
            17 => NoRoomForBuilder,
            18 => Shelf,
            _ => NotNow,
        }
    }

    /// The joined Plan Build panel's line for this refusal (plan final §11, §R.5b): a strike is only ever
    /// [`COULD_NOT_READ`]; `SignIn` (16) and `NoRoomForBuilder` (17) are notes 44's and 45's own words.
    pub fn words(self) -> &'static str {
        use crate::item_actions::ItemNote;
        use UploadRefusal::*;
        match self {
            TooLarge | Malformed | WrongMarker | NotFileForm | Unsound => COULD_NOT_READ,
            NotNow => "The host can't take that now.",
            Busy => "The host is busy. Try again in a moment.",
            RefusedMark => "This world doesn't take that Plan.",
            KeepFull | DesignTooLong => "This world has no room for that Plan.",
            Placement => "It doesn't fit there.",
            OutOfReach => "Move closer to where it will stand.",
            TimedOut => "That took too long. Try again.",
            Changed => "Something here changed. Look again.",
            NoUploads | Shelf => "This world isn't taking Plans.",
            ForeignPlot => "This land belongs to another player.",
            SignIn => ItemNote::SignInToBuild.toast().unwrap_or(COULD_NOT_READ),
            NoRoomForBuilder => ItemNote::NoRoomForBuilder.toast().unwrap_or(COULD_NOT_READ),
        }
    }

    /// [`Self::words`], read with the refusal's `detail` where it says more: a dedicated server's closed "Plans from
    /// outside" ([`OUTSIDE_CLOSED`]).
    pub fn words_with(self, detail: u8) -> &'static str {
        match (self, detail) {
            (UploadRefusal::RefusedMark, OUTSIDE_CLOSED) => OUTSIDE_CLOSED_WORDS,
            _ => self.words(),
        }
    }

    /// Whether this refusal is a strike against the connection (the host's own judgement of a body it
    /// could not read; never sent or shown as such).
    pub fn is_strike(self) -> bool {
        matches!(self, UploadRefusal::TooLarge | UploadRefusal::Malformed | UploadRefusal::WrongMarker | UploadRefusal::NotFileForm)
    }
}

#[cfg(test)]
mod tests;
