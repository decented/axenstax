//! Why a Library's shelf did not do what it was asked, as the wire carries it and as the player is told (Spec W §3.7a).

/// Why a shelf did not do what it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfRefusal {
    /// A joined client's world, or a two-world `--no-lend` host's.
    NotKeptHere,
    /// No raised Library stands in the Place.
    NoLibrary,
    /// The Place is quiet: nothing is added, and everything already here stays.
    Quiet,
    /// The Plan offered is a copy, not its maker's own.
    Copy,
    /// The Plan carries no mark.
    NoMark,
    /// Not a body this world can keep: damaged, or too long a history.
    NotKeepable,
    /// This design is already on this shelf.
    AlreadyHere,
    /// The shelf holds as many drawings as its Library can.
    ShelfFull,
    /// The world's share for kept Plans is spent.
    WorldFull,
    /// No secret for this mark is kept for this persona on this computer.
    NotYours,
    /// The challenge is not open: never opened, already used, or forgotten.
    Stale,
    /// The proof does not check out, or is for something else.
    Failed,
    /// No fresh challenge could be made.
    NoNonce,
    /// No such drawing here.
    NotOnShelf,
    /// Only its maker or the world's owner takes a drawing down.
    NotAllowed,
    /// The save after [`super::proof::leave`] failed, so the drawing was withdrawn.
    NotSaved,
    /// One maker's drawings may fill half of a shelf, so there is always room for others.
    MakersShare,
    /// What the world's shelves hold between them is as much as they may (`limits`).
    ShelvesFull,
    /// More than one block at one spot.
    SharedSpot,
    /// The room this world keeps for makers' marks that arrive with a drawing is spent.
    MarksFull,
}

/// What the maker is told when the save after a drawing came down failed, so it was put back.
pub const STILL_HERE: &str = "This world couldn't be saved, so the drawing is still on the shelf.";
/// Shown before the press that leaves a drawing (rule 1).
pub const LEAVE_MEANS: &str = "Anyone who comes here can copy this, build it and change it.";
/// Shown before the press that takes one down (rule 5).
pub const TAKE_DOWN_MEANS: &str =
    "Nobody can take a new copy after this. Copies people already have, and what they built or drew from them, stay with them.";

impl ShelfRefusal {
    /// The wire's codes (`UploadRefusal::Shelf`'s detail), each refusal's place here. APPEND ONLY.
    const CODES: [ShelfRefusal; 20] = {
        use ShelfRefusal::*;
        [
            NotKeptHere, NoLibrary, Quiet, Copy, NoMark, NotKeepable, AlreadyHere, ShelfFull, WorldFull, NotYours, Stale, Failed, NoNonce,
            NotOnShelf, NotAllowed, NotSaved, MakersShare, ShelvesFull, SharedSpot, MarksFull,
        ]
    };

    /// `self` as the wire carries it.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the web build joins no world"))]
    pub fn to_wire(self) -> u8 {
        Self::CODES.iter().position(|r| *r == self).and_then(|i| u8::try_from(i).ok()).unwrap_or(u8::MAX)
    }

    /// An unknown code (a newer server) reads as [`ShelfRefusal::Failed`].
    #[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the web build joins no world"))]
    pub fn from_wire(code: u8) -> Self {
        Self::CODES.get(usize::from(code)).copied().unwrap_or(ShelfRefusal::Failed)
    }

    /// What the player is told.
    pub fn words(self) -> &'static str {
        match self {
            ShelfRefusal::NotKeptHere => "This world doesn't keep a shelf here.",
            ShelfRefusal::NoLibrary => "There's no Library standing here.",
            ShelfRefusal::Quiet => "This place is quiet. Nothing can be added until it wakes.",
            ShelfRefusal::Copy => "This is a copy. Only the person who drew it can leave it here.",
            ShelfRefusal::NoMark => "This drawing has no maker's mark, so it can't be left here.",
            ShelfRefusal::NotKeepable => "This drawing can't be kept here.",
            ShelfRefusal::AlreadyHere => "This drawing is already on the shelf.",
            ShelfRefusal::ShelfFull => "The shelf is full.",
            ShelfRefusal::WorldFull => crate::plan_keep::KeepRefusal::KeepFull.words(),
            ShelfRefusal::NotYours => "This drawing wasn't made by you on this computer.",
            ShelfRefusal::Stale => "That check has run out. Try again.",
            ShelfRefusal::Failed => "That didn't check out.",
            ShelfRefusal::NoNonce => "That couldn't be checked just now. Try again.",
            ShelfRefusal::NotOnShelf => "That drawing isn't on the shelf.",
            ShelfRefusal::NotAllowed => "Only the person who left this, or this world's owner, can take it down.",
            ShelfRefusal::NotSaved => "This world couldn't be saved, so your drawing wasn't left.",
            ShelfRefusal::MakersShare => "The rest of this shelf is kept for other people's drawings. Take one of yours down to leave another.",
            ShelfRefusal::ShelvesFull => "The shelves in this world are as full as they can be. Room comes back when a drawing is taken down.",
            ShelfRefusal::SharedSpot => "This drawing has two blocks in one spot, so it can't be left here. Build it, capture it again and leave the new one.",
            ShelfRefusal::MarksFull => "This world has no room for a new drawing from somewhere else. One captured in this world can still be left.",
        }
    }
}
