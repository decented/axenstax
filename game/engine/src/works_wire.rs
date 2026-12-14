//! Tier 3 S9-9 — Great Works on the wire (plan §S9-9; Spec W §4.2, §7; Spec T §11.3; Spec 04 v113, built as v111).
//!
//! - **`PlaceView.works`** ([`WorkView`], [`place_works`]): per Place, a slot per Work id (id − 1), each the stone, a
//!   state code ([`STATE_UNDER_WAY`] to [`STATE_RAISED_FULL`]) and per-viewer flags. No name, key, count or progress.
//! - **Packet 85 `WorkView`** ([`WorkRequest`], [`WorkReply`]): the private window of a stone, a plaque, a Ribbon or a
//!   Library's shelf,
//!   on the Hearth pattern (`hearth_wire`): only to the asker, under the client's `opening`, refreshed at most once per
//!   [`REFRESH_TICKS`] per seat, one open view per seat, a body of at most [`MAX_BODY_BYTES`]. Labels only: a joiner is
//!   never sent a key, and picks by slot (`to_slot`, `thanks_slot`) against the server's kept `offer` ([`WorkSlot`]).
//! - **`ItemAction::Work`** ([`WorkItemOp`]): the joiner's Work ops, append-only. An op that names an `offer` is served
//!   only when its `opening` and `offer` both match the seat's open view; else `ItemNote::LookAgain`.

use serde::{Deserialize, Serialize};

use crate::action_wire::BoundedList;
use crate::places::state::PlaceKey;
use crate::quest_wire::Text;
use crate::works::state::{SavedWork, WorkKey};
use crate::world::World;

/// Work slots on a `PlaceView`: one per Work id 1 to 4 (the Library, id 3, is slot 2).
pub const WORKS_PER_PLACE: usize = 4;
/// Being built (any step before its Raise).
pub const STATE_UNDER_WAY: u8 = 0;
/// In its Raise step.
pub const STATE_RAISING: u8 = 1;
/// Raised, lesser.
pub const STATE_RAISED_LESSER: u8 = 2;
/// Raised, full.
pub const STATE_RAISED_FULL: u8 = 3;
/// `WorkView.flags`: a thanks to the viewer waits (no Ribbon hung for it yet).
pub const FLAG_THANKS_FOR_YOU: u8 = 1;
/// Someone left a garland this session.
pub const FLAG_GARLANDS: u8 = 2;
/// The viewer left a garland this session.
pub const FLAG_YOU_GARLANDED: u8 = 4;
/// A villager hand is ready for the Raise.
pub const FLAG_HAND_READY: u8 = 8;

/// A body is at most this many bincode bytes; the server trims to it and the client refuses a longer one.
pub const MAX_BODY_BYTES: u64 = 8 * 1024;
/// A refresh (and a pushed change) is answered at most once per this many ticks per seat.
pub const REFRESH_TICKS: u64 = 20;
/// The client asks again after this long without a word.
pub const CLIENT_REFRESH_TICKS: u64 = 200;
/// A window line, in bytes.
pub const LINE_LEN: usize = 160;
/// A label in a picker, in bytes.
pub const NAME_LEN: usize = 48;
/// Lines in one body.
pub const MAX_LINES: usize = 64;
/// Thanks lines on one receiver's page (the field's own cap).
pub const MAX_THANKS_SHOWN: usize = crate::works::state::MAX_THANKS;
/// People in one offer (the rest wait for a later opening; the wire never carries more).
pub const MAX_OFFER: usize = 64;
/// Parts in one offer.
pub const MAX_PARTS: usize = 8;
/// Block kinds in one stage's quote (`every_stage_quote_fits_its_offer` pins the bundled Works under it).
pub const MAX_QUOTE: usize = 32;
/// Drawings in one shelf body: a full Library's shelf, whole (`a_full_shelf_fits_one_body`).
pub const MAX_SHELF_ROWS: usize = crate::works::library_shelf::FULL_DRAWINGS;

pub type Line = Text<LINE_LEN>;
pub type Name = Text<NAME_LEN>;

/// One Work as a Place's view carries it (15 bincode bytes as `Some`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkView {
    pub stone: [i32; 3],
    pub state: u8,
    pub flags: u8,
}

/// `w`'s state code.
pub fn state_of(w: &SavedWork) -> u8 {
    if !w.under_way() {
        if w.size == crate::works::raise::SIZE_LESSER { STATE_RAISED_LESSER } else { STATE_RAISED_FULL }
    } else if crate::works::def::work(w.id).and_then(|d| crate::works::raise::in_raise(d, w)).is_some() {
        STATE_RAISING
    } else {
        STATE_UNDER_WAY
    }
}

/// The Works of Place `place` (its incarnation `incarnation`) as `viewer` (a participant key, or none) sees them.
/// `visit` is a keyless joiner's visit token (S9-10a carry-in, Codex S9-9 minor 2): with no key, its own garland of
/// this visit sets [`FLAG_YOU_GARLANDED`], as its plaque body already hides the button by it.
pub fn place_works(world: &World, place: PlaceKey, incarnation: u32, viewer: Option<&WorkKey>, visit: Option<&crate::works::plaque::Giver>) -> [Option<WorkView>; WORKS_PER_PLACE] {
    let mut out = [None; WORKS_PER_PLACE];
    if world.works.is_empty() {
        return out;
    }
    for w in world.works.iter().filter(|w| w.place == place && w.incarnation == incarnation) {
        let Some(slot) = usize::from(w.id).checked_sub(1).filter(|s| *s < WORKS_PER_PLACE) else { continue };
        let work = crate::works::holder::WorkRef { place: w.place, incarnation: w.incarnation, id: w.id };
        let mut flags = 0;
        if let Some(me) = viewer {
            if w.thanks.iter().any(|t| t.to == *me && !w.ribbons.iter().any(|(_, g)| *g == t.from)) {
                flags |= FLAG_THANKS_FOR_YOU;
            }
            if world.works_garlands.gave(work, me) {
                flags |= FLAG_YOU_GARLANDED;
            }
        } else if let Some(giver) = visit
            && world.works_garlands.gave_as(work, giver)
        {
            flags |= FLAG_YOU_GARLANDED;
        }
        if world.works_garlands.drawn(work) > 0 {
            flags |= FLAG_GARLANDS;
        }
        if w.hands_ready > 0 {
            flags |= FLAG_HAND_READY;
        }
        out[slot] = Some(WorkView { stone: [w.stone.0, w.stone.1, w.stone.2], state: state_of(w), flags });
    }
    out
}

// ── Packet 85 ────────────────────────────────────────────────────────

/// What a window is opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkTarget {
    Stone([i32; 3]),
    Plaque([i32; 3]),
    Ribbon([i32; 3]),
    /// A raised Library's shelf, named by its plaque's cell (Spec W §3.7a). It opens from the plaque's window and
    /// stands as the plaque's view does.
    Shelf([i32; 3]),
}

impl WorkTarget {
    pub const fn cell(self) -> [i32; 3] {
        match self {
            Self::Stone(c) | Self::Plaque(c) | Self::Ribbon(c) | Self::Shelf(c) => c,
        }
    }
}

/// What a request asks of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkViewOp {
    Open,
    Refresh,
    Close,
}

/// Client to server: open, refresh or close the view of `target`, under the client's `opening` (a fresh number at
/// every Open). `incarnation`: the Place incarnation the client's map holds for the target's column (0 unknown).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkRequest {
    pub target: WorkTarget,
    pub op: WorkViewOp,
    pub incarnation: u32,
    pub opening: u32,
}

/// The window's content, labels only (no key, no count of a person's deeds).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkBody {
    /// The Foundation Stone. With no Work chosen there, `choices` is each Work and why the asker may not choose it here
    /// (none: it may). In a Build step, `build` is the stage the asker may start and what it would lock. `note` is why
    /// its last choice or start was refused.
    Stone {
        name: Line,
        lines: BoundedList<Line, MAX_LINES>,
        choices: BoundedList<WorkChoice, WORKS_PER_PLACE>,
        build: Option<StageOffer>,
        note: Option<Line>,
    },
    /// The Work Plaque as the asker sees it. `thanks` are the asker's received thanks (text, its Ribbon hung), in
    /// the order a `HangRibbon`'s `thanks_slot` names; `to` are the labels a `Thank`'s `to_slot` names.
    Plaque {
        name: Line,
        finished_day: Option<u32>,
        size_line: Line,
        lines: BoundedList<Line, MAX_LINES>,
        thanks: BoundedList<(Line, bool), MAX_THANKS_SHOWN>,
        to: BoundedList<Name, MAX_OFFER>,
        parts: BoundedList<(u8, Name), MAX_PARTS>,
        /// Garlands drawn, at most `plaque::GARLANDS_DRAWN` (never shown as a number).
        garlands: u8,
        may_garland: bool,
    },
    /// A Ribbon's one line.
    Ribbon { text: Line },
    /// A Library's shelf as the asker sees it (`works::library_shelf::view`): the drawings by name, what a copy costs
    /// now, and what the asker may leave here. No person, key, count of copies or order of arrival.
    Shelf(Shelf),
}

/// What a shelf's window shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    pub rows: BoundedList<ShelfRow, MAX_SHELF_ROWS>,
    /// A copy is free here now; otherwise it takes 1 Blueprint Paper.
    pub free: bool,
    /// Said while the place is quiet.
    pub quiet: Option<Line>,
    /// How many drawings the shelf has room for in all.
    pub room: Line,
    /// The asker may leave a drawing here now.
    pub may_leave: bool,
    /// Why the asker may not, when that is worth saying.
    pub note: Option<Line>,
}

/// One drawing on a shelf.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShelfRow {
    /// What a copy of it is asked for by.
    pub design: [u8; 32],
    /// The two words of its design.
    pub name: Name,
    /// The two words of the design it came after, when the world knows it.
    pub after: Option<Name>,
    /// The asker may take it down.
    pub yours: bool,
}

/// One Work at a stone where none is chosen yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkChoice {
    pub id: u8,
    /// Why the asker may not choose it here (`None`: it may).
    pub refusal: Option<Line>,
}

/// A stage build the asker may start: the button's words, and the blocks it locks from the asker's bag at the start, by
/// block id and count. `WorkItemOp::BuildStage` names the body's offer, so a price that moved is never charged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageOffer {
    pub label: Name,
    pub rows: BoundedList<(u16, u32), MAX_QUOTE>,
}

/// `s` as a wire line, cut at a character boundary to fit `N` bytes.
pub fn text<const N: usize>(s: &str) -> Text<N> {
    let mut end = s.len().min(N);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    Text::new(&s[..end]).unwrap_or_else(|_| Text::new("").expect("the empty text fits"))
}

impl WorkBody {
    /// Its bincode size.
    pub fn encoded_len(&self) -> u64 {
        bincode::serialized_size(self).unwrap_or(u64::MAX)
    }

    /// Is every field one this build can show, within [`MAX_BODY_BYTES`]? A body that is not is dropped by the client.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.encoded_len() > MAX_BODY_BYTES {
            return Err("a body past 8 KiB");
        }
        let ok = match self {
            Self::Stone { name, lines, choices, build, note } => {
                static BLOCKS: std::sync::LazyLock<crate::block::BlockRegistry> = std::sync::LazyLock::new(crate::block::BlockRegistry::new);
                name.as_str().is_ok()
                    && lines.as_slice().iter().all(|l| l.as_str().is_ok())
                    && choices.as_slice().iter().all(|c| crate::works::def::work(c.id).is_some() && c.refusal.as_ref().is_none_or(|l| l.as_str().is_ok()))
                    && build.as_ref().is_none_or(|b| b.label.as_str().is_ok() && b.rows.as_slice().iter().all(|&(id, n)| n > 0 && BLOCKS.is_known(id)))
                    && note.as_ref().is_none_or(|l| l.as_str().is_ok())
            }
            Self::Plaque { name, size_line, lines, thanks, to, parts, garlands, .. } => {
                usize::from(*garlands) <= crate::works::plaque::GARLANDS_DRAWN
                    && name.as_str().is_ok()
                    && size_line.as_str().is_ok()
                    && lines.as_slice().iter().all(|l| l.as_str().is_ok())
                    && thanks.as_slice().iter().all(|(l, _)| l.as_str().is_ok())
                    && to.as_slice().iter().all(|l| l.as_str().is_ok())
                    && parts.as_slice().iter().all(|(_, l)| l.as_str().is_ok())
            }
            Self::Ribbon { text } => text.as_str().is_ok(),
            Self::Shelf(Shelf { rows, quiet, room, note, .. }) => {
                rows.as_slice().iter().all(|r| r.name.as_str().is_ok() && r.after.as_ref().is_none_or(|l| l.as_str().is_ok()))
                    && room.as_str().is_ok()
                    && quiet.iter().chain(note).all(|l| l.as_str().is_ok())
            }
        };
        if ok { Ok(()) } else { Err("a field that is not text or out of range") }
    }

    /// Drop lines from the end of the deed list until the body fits [`MAX_BODY_BYTES`] (the server's half).
    pub fn trimmed(mut self) -> Self {
        while self.encoded_len() > MAX_BODY_BYTES {
            let lines = match &mut self {
                Self::Stone { lines, .. } | Self::Plaque { lines, .. } => lines,
                Self::Ribbon { .. } => return Self::Ribbon { text: text(crate::works::plaque::A_RIBBON) },
                // A full shelf fits whole (`a_full_shelf_fits_one_body`).
                Self::Shelf(_) => break,
            };
            let mut v = std::mem::replace(lines, BoundedList::new(Vec::new()).expect("empty")).into_vec();
            if v.pop().is_none() {
                break;
            }
            *lines = BoundedList::new(v).expect("shorter than before");
        }
        self
    }

    /// S9-10a carry-in (Codex S9-9 major 3) — the server's whole fit: [`Self::trimmed`], then, while the body is
    /// still past [`MAX_BODY_BYTES`], the last entry of the longer of the plaque's actionable lists (its received
    /// thanks, its people to thank) goes, and `keys` lose the slots behind it, so every slot sent still names the
    /// key it did. A legal full plaque (64 thanks, 64 people, every label at its cap) always fits once this returns.
    ///
    /// S9 merge review (Codex minor 4) — when a list had to be cut, the opening `page` turns it: each list is rotated
    /// (labels and keys together) by `page` pages of what fitted, so reopening the plaque shows the entries left out
    /// before. The same opening always shows the same page, so a refresh never moves a slot under the viewer.
    pub fn fitted(self, keys: &mut OfferKeys, page: u32) -> Self {
        let base = self.trimmed();
        let mut probe_keys = keys.clone();
        let probe = base.clone().fit_lists(&mut probe_keys);
        let (Self::Plaque { thanks: bt, to: bto, .. }, Self::Plaque { thanks: pt, to: pto, .. }) = (&base, &probe) else {
            *keys = probe_keys;
            return probe;
        };
        let (nt, nto, kt, kto) = (bt.as_slice().len(), bto.as_slice().len(), pt.as_slice().len(), pto.as_slice().len());
        let turn = |n: usize, kept: usize, slots: usize| {
            if kept == 0 || kept >= n || slots != n { 0 } else { (page as usize % n.div_ceil(kept)) * kept }
        };
        let (ot, oto) = (turn(nt, kt, keys.thanks_from.len()), turn(nto, kto, keys.to.len()));
        if ot == 0 && oto == 0 {
            *keys = probe_keys;
            return probe;
        }
        let mut b = base;
        if let Self::Plaque { thanks, to, .. } = &mut b {
            let mut v = std::mem::replace(thanks, BoundedList::new(Vec::new()).expect("empty")).into_vec();
            v.rotate_left(ot);
            *thanks = BoundedList::new(v).expect("the same length");
            keys.thanks_from.rotate_left(ot);
            let mut v = std::mem::replace(to, BoundedList::new(Vec::new()).expect("empty")).into_vec();
            v.rotate_left(oto);
            *to = BoundedList::new(v).expect("the same length");
            keys.to.rotate_left(oto);
        }
        b.fit_lists(keys)
    }

    /// The list cut behind [`Self::fitted`]: from the tail of the longer actionable list until the body fits, the
    /// keys truncated to match.
    fn fit_lists(mut self, keys: &mut OfferKeys) -> Self {
        while self.encoded_len() > MAX_BODY_BYTES {
            let Self::Plaque { thanks, to, .. } = &mut self else { break };
            let (nt, nto) = (thanks.as_slice().len(), to.as_slice().len());
            if nt == 0 && nto == 0 {
                break;
            }
            if nt >= nto {
                let mut v = std::mem::replace(thanks, BoundedList::new(Vec::new()).expect("empty")).into_vec();
                v.pop();
                *thanks = BoundedList::new(v).expect("shorter than before");
            } else {
                let mut v = std::mem::replace(to, BoundedList::new(Vec::new()).expect("empty")).into_vec();
                v.pop();
                *to = BoundedList::new(v).expect("shorter than before");
            }
        }
        if let Self::Plaque { thanks, to, .. } = &self {
            keys.thanks_from.truncate(thanks.as_slice().len());
            keys.to.truncate(to.as_slice().len());
        }
        self
    }

    /// The lines a window draws, in order (title first).
    pub fn texts(&self) -> Vec<String> {
        let s = |t: &dyn TextLike| t.str_or_blank();
        match self {
            Self::Stone { name, lines, .. } => std::iter::once(s(name)).chain(lines.as_slice().iter().map(|l| s(l))).collect(),
            Self::Plaque { name, size_line, lines, thanks, .. } => std::iter::once(s(name))
                .chain(std::iter::once(s(size_line)))
                .chain(lines.as_slice().iter().map(|l| s(l)))
                .chain(thanks.as_slice().iter().map(|(l, _)| s(l)))
                .collect(),
            Self::Ribbon { text } => vec![s(text)],
            Self::Shelf(Shelf { rows, room, quiet, note, .. }) => std::iter::once(s(room))
                .chain(quiet.iter().map(|l| s(l)))
                .chain(rows.as_slice().iter().flat_map(|r| std::iter::once(s(&r.name)).chain(r.after.iter().map(|l| s(l)))))
                .chain(note.iter().map(|l| s(l)))
                .collect(),
        }
    }
}

trait TextLike {
    fn str_or_blank(&self) -> String;
}

impl<const N: usize> TextLike for Text<N> {
    fn str_or_blank(&self) -> String {
        self.as_str().map(str::to_string).unwrap_or_default()
    }
}

/// Server to client: the answer to a request, under the `opening` it answers. `body: None` means the view is closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkReply {
    pub target: WorkTarget,
    pub incarnation: u32,
    pub opening: u32,
    /// The offer this body carries; an op that names an offer must name this one.
    pub offer: u32,
    pub body: Option<WorkBody>,
}

/// `ItemAction::Work`'s op. Wire-stable, APPEND ONLY.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkItemOp {
    /// Choose Work `id` at the stone the seat's open view is on.
    Pick(u8),
    /// Start the stage build of offer `offer` (v121 gave it the offer; before, it was always refused).
    BuildStage { offer: u32 },
    /// Take or refresh this participant's hold on the Raise (on press and every 100 ticks while held).
    RaiseHold,
    /// Let go of the Raise.
    RaiseLetGo,
    /// Thank the person at `to_slot` of offer `offer` for `part`.
    Thank { offer: u32, to_slot: u8, part: u8 },
    /// A keyless (or unlisted) visitor's garland.
    ThankWork,
    /// Hang the Ribbon of the thanks at `thanks_slot` of offer `offer` on `face` of `cell`.
    HangRibbon { offer: u32, thanks_slot: u8, cell: [i32; 3], face: u8 },
    /// Raise a raised Work again: refused `NotNow` (call 7).
    RaiseAgain,
    /// Take down the drawing at `slot` of offer `offer`'s shelf (v121).
    TakeDown { offer: u32, slot: u8 },
}

/// `HangRibbon`'s `face`: the cell the Ribbon goes in is `cell` plus this offset (+X, -X, +Y, -Y, +Z, -Z).
pub const FACES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// Is a joined view's `target` in reach (S9-9 piece 3): a Work Plaque within the Raise's 12 blocks of the plaque's
/// centre (from `eye`), or with the body's `feet` within the Raise's 12 blocks of its Work's `stone` (S9 merge review,
/// Codex major 2: so a raising-day window, which opens for anyone within 12 blocks of the stone, stands on any side
/// of it, as a local seat's `PlaqueWindow.raising_day` reach does); anything else the container reach a chest uses.
/// `server` reads the server's verdict (its slack).
pub fn view_in_reach(target: WorkTarget, eye: glam::Vec3, feet: glam::Vec3, stone: Option<[i32; 3]>, server: bool) -> bool {
    let c = target.cell();
    let centre = |c: [i32; 3]| glam::Vec3::new(c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5);
    match target {
        WorkTarget::Plaque(_) | WorkTarget::Shelf(_) => {
            let reach = crate::works::raise::HOLD_REACH + if server { 1.0 } else { 0.0 };
            eye.distance(centre(c)) <= reach || stone.is_some_and(|s| feet.distance(centre(s)) <= reach)
        }
        _ if server => crate::container_window::container_in_server_reach(eye, c),
        _ => crate::container_window::container_in_reach(eye, c),
    }
}

/// The cell beside `cell` on `face` (none for a face this build does not know).
pub fn beside(cell: [i32; 3], face: u8) -> Option<[i32; 3]> {
    let d = FACES.get(usize::from(face))?;
    Some([cell[0].checked_add(d[0])?, cell[1].checked_add(d[1])?, cell[2].checked_add(d[2])?])
}

/// The face whose offset is `d` (the client's aimed face).
pub fn face_of(d: [i32; 3]) -> Option<u8> {
    FACES.iter().position(|f| *f == d).and_then(|i| u8::try_from(i).ok())
}

/// What stands behind an offer's slots (never sent): the keys behind `to` and `thanks`, and the Work row's runtime
/// revision the body was read at (S9-9 piece 2b: a wash, a restore or any change of the row makes a new offer, and
/// an op naming the old one answers `LookAgain`). A stone's offer is its stage `quote` alone: its row changes with
/// every cell laid, its price only when the price does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferKeys {
    pub to: Vec<WorkKey>,
    pub thanks_from: Vec<WorkKey>,
    pub rev: Option<u32>,
    pub quote: Option<StageQuote>,
    /// The designs behind a shelf's rows, in the order shown.
    pub designs: Vec<[u8; 32]>,
}

/// The stage a stone's offer starts, and its price.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageQuote {
    pub stage: u8,
    pub rows: Vec<(crate::block::BlockId, u32)>,
}

/// What each Work's site said to a seat that opened a stone with none chosen. Reading a site walks the whole footprint
/// and the ground round it, so it is read at most once per [`REFRESH_TICKS`] a seat, and shown until the next opening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteVerdicts {
    pub stone: [i32; 3],
    pub tick: u64,
    pub rows: Vec<(u8, Option<&'static str>)>,
}

impl WorkItemOp {
    /// Is this a plaque op (a thanks, a garland, a Ribbon, a drawing taken down), judged on the seat's open plaque view?
    pub const fn at_plaque(self) -> bool {
        matches!(self, Self::Thank { .. } | Self::ThankWork | Self::HangRibbon { .. } | Self::TakeDown { .. })
    }

    /// The offer an op names, if it names one.
    pub const fn offer(self) -> Option<u32> {
        match self {
            Self::Thank { offer, .. } | Self::HangRibbon { offer, .. } | Self::BuildStage { offer } | Self::TakeDown { offer, .. } => Some(offer),
            _ => None,
        }
    }
}

// ── The authority's per-seat state ───────────────────────────────────

/// The open view a seat holds: what it was opened on, under which `opening`, the offer it was last sent and the
/// keys behind that offer's slots (never sent).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWork {
    pub target: Option<WorkTarget>,
    pub incarnation: u32,
    pub opening: u32,
    pub offer: u32,
    /// The keys behind `to`'s slots (at most [`MAX_OFFER`]).
    pub offered: Vec<WorkKey>,
    /// The givers behind `thanks`' slots (at most [`MAX_THANKS_SHOWN`]).
    pub thanks_from: Vec<WorkKey>,
    /// The row's revision the offer was read at.
    pub rev: Option<u32>,
    /// The stage and price behind a stone's `build`.
    pub quote: Option<StageQuote>,
    /// The designs behind a shelf's rows.
    pub designs: Vec<[u8; 32]>,
    /// Why the seat's last choice or start at this stone was refused, shown until the next one.
    pub note: Option<&'static str>,
    /// When the body was last read, sent or not.
    pub looked_tick: u64,
    pub sent: Option<WorkBody>,
    pub sent_tick: u64,
    pub refreshed_tick: Option<u64>,
    /// S9-10a carry-in (Codex S9-9 major 4) — the client closed the view while a typed op under it still waited in
    /// the seat's action queue: the offer stands for that op, nothing more is sent, and the view ends once no op
    /// under this opening waits.
    pub closing: bool,
}

impl OpenWork {
    fn same_keys(&self, keys: &OfferKeys) -> bool {
        self.offered == keys.to && self.thanks_from == keys.thanks_from && self.rev == keys.rev && self.quote == keys.quote && self.designs == keys.designs
    }
}

/// How many windows one seat has read for it in a tick. Nobody opens more by hand, even after a lost connection.
pub const OPENS_PER_TICK: u8 = 4;

/// What the authority keeps per joiner connection: its one open view, the highest `opening` taken and the offer
/// counter. Reset (`Default`) wherever the Hearth slot is, so a new connection starts again.
#[derive(Debug, Default)]
pub struct WorkSlot {
    open: Option<OpenWork>,
    highest: u32,
    /// The last tick an `Open` was taken in, and how many it took.
    opened: (u64, u8),
    offers: u32,
    sites: Option<SiteVerdicts>,
}

impl WorkSlot {
    /// What each Work's site said at `stone`, if this seat's last reading was there.
    pub fn sites_at(&self, stone: [i32; 3]) -> Option<&SiteVerdicts> {
        self.sites.as_ref().filter(|s| s.stone == stone)
    }

    /// May this seat's sites be read again at `tick`?
    pub fn sites_due(&self, tick: u64) -> bool {
        self.sites.as_ref().is_none_or(|s| tick.saturating_sub(s.tick) >= REFRESH_TICKS)
    }

    /// The sites were read.
    pub fn keep_sites(&mut self, sites: SiteVerdicts) {
        self.sites = Some(sites);
    }

    /// Work `id` was refused at `stone` after its site had passed: the button goes until the next reading.
    pub fn refuse_site(&mut self, stone: [i32; 3], id: u8, why: &'static str) {
        if let Some(s) = self.sites.as_mut().filter(|s| s.stone == stone) {
            for row in s.rows.iter_mut().filter(|r| r.0 == id) {
                row.1 = Some(why);
            }
        }
    }

    /// What the open stone view says under its buttons.
    pub fn set_note(&mut self, note: Option<&'static str>) {
        if let Some(o) = &mut self.open {
            o.note = note;
        }
    }

    /// The open view's offer is used: whatever its press came to, the next press needs the next offer.
    pub fn spend_offer(&mut self) {
        if let Some(o) = &mut self.open {
            self.offers = self.offers.wrapping_add(1);
            o.offer = self.offers;
        }
    }

    /// A Work was chosen at the stone this view was opened on with none: the view goes on, on that Work.
    pub fn adopt(&mut self, incarnation: u32) {
        if let Some(o) = self.open.as_mut().filter(|o| o.incarnation == 0 && matches!(o.target, Some(WorkTarget::Stone(_)))) {
            o.incarnation = incarnation;
        }
    }

    /// Is the open stone view due another look? A stage's price reads every cell of its Plan, so it is read at most
    /// once per [`REFRESH_TICKS`] whether or not it changed.
    pub fn look_due(&mut self, tick: u64) -> bool {
        let Some(o) = &mut self.open else { return false };
        if matches!(o.target, Some(WorkTarget::Stone(_))) && tick.saturating_sub(o.looked_tick) < REFRESH_TICKS {
            return false;
        }
        o.looked_tick = tick;
        true
    }

    /// An `Open` arrives: taken only above the highest opening taken, and then it ends the view that was open.
    pub fn take_open(&mut self, opening: u32) -> bool {
        if opening <= self.highest {
            return false;
        }
        self.highest = opening;
        self.open = None;
        true
    }

    /// May the `Open` just taken at `tick` be read ([`OPENS_PER_TICK`])? Past that it is answered with no body.
    pub fn open_due(&mut self, tick: u64) -> bool {
        if self.opened.0 != tick {
            self.opened = (tick, 0);
        }
        self.opened.1 = self.opened.1.saturating_add(1);
        self.opened.1 <= OPENS_PER_TICK
    }

    /// The `Open` taken is answered with a body; returns the offer number it carries.
    pub fn begin(&mut self, target: WorkTarget, incarnation: u32, opening: u32, body: WorkBody, keys: OfferKeys, tick: u64) -> u32 {
        self.offers = self.offers.wrapping_add(1);
        self.open = Some(OpenWork {
            target: Some(target),
            incarnation,
            opening,
            offer: self.offers,
            offered: keys.to,
            thanks_from: keys.thanks_from,
            rev: keys.rev,
            quote: keys.quote,
            designs: keys.designs,
            note: None,
            looked_tick: tick,
            sent: Some(body),
            sent_tick: tick,
            refreshed_tick: None,
            closing: false,
        });
        self.offers
    }

    pub fn open(&self) -> Option<&OpenWork> {
        self.open.as_ref()
    }

    /// Does a request for `(target, opening)` name the open view?
    pub fn names_open(&self, target: WorkTarget, opening: u32) -> bool {
        self.open.as_ref().is_some_and(|o| o.target == Some(target) && o.opening == opening)
    }

    /// Does an op under `opening` naming `offer` name the open view's current offer?
    pub fn offer_stands(&self, opening: u32, offer: u32) -> bool {
        self.open.as_ref().is_some_and(|o| o.opening == opening && o.offer == offer)
    }

    /// A `Refresh`: answered at most once per [`REFRESH_TICKS`].
    pub fn refresh_due(&mut self, tick: u64) -> bool {
        let Some(o) = &mut self.open else { return false };
        if o.refreshed_tick.is_some_and(|t| tick.saturating_sub(t) < REFRESH_TICKS) {
            return false;
        }
        o.refreshed_tick = Some(tick);
        true
    }

    /// A push of a change is allowed at most once per [`REFRESH_TICKS`] since the last body (never to a closing view).
    pub fn push_window_open(&self, tick: u64) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing && tick.saturating_sub(o.sent_tick) >= REFRESH_TICKS)
    }

    /// The client closed the view while an op under it waits: keep the offer for that op only.
    pub fn close_after_queue(&mut self) {
        if let Some(o) = &mut self.open {
            o.closing = true;
        }
    }

    /// Is the open view one the client already closed?
    pub fn closing(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.closing)
    }

    /// Is `body` (with its keys) different from what was last sent?
    pub fn changed(&self, body: &WorkBody, keys: &OfferKeys) -> bool {
        self.open.as_ref().is_some_and(|o| o.sent.as_ref() != Some(body) || !o.same_keys(keys))
    }

    /// A body went out; when its keys changed it carries a new offer. Returns the offer number.
    pub fn record_sent(&mut self, body: WorkBody, keys: OfferKeys, tick: u64) -> u32 {
        let Some(o) = &mut self.open else { return 0 };
        if !o.same_keys(&keys) {
            self.offers = self.offers.wrapping_add(1);
            o.offer = self.offers;
            o.offered = keys.to;
            o.thanks_from = keys.thanks_from;
            o.rev = keys.rev;
            o.quote = keys.quote;
            o.designs = keys.designs;
        }
        o.looked_tick = tick;
        o.sent = Some(body);
        o.sent_tick = tick;
        o.offer
    }

    /// The view ends; the highest opening taken stays.
    pub fn end(&mut self) {
        self.open = None;
    }
}

// ── The joined client's half ─────────────────────────────────────────

/// What a received reply did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    /// Not the open window's opening (an old one after a close and reopen), or a body that cannot be shown.
    Ignored,
    Updated,
    Closed,
}

#[derive(Debug)]
struct ClientOpen {
    target: WorkTarget,
    opening: u32,
    offer: u32,
    body: Option<WorkBody>,
    heard_tick: u64,
}

/// The joined client's Work window state. Part of the connection.
#[derive(Debug, Default)]
pub struct WorkClient {
    openings: u32,
    open: Option<ClientOpen>,
}

impl WorkClient {
    /// Open the view of `target`: a fresh `opening`, replacing any view that was open.
    pub fn open(&mut self, target: WorkTarget, incarnation: u32, tick: u64) -> WorkRequest {
        self.openings = self.openings.wrapping_add(1).max(1);
        self.open = Some(ClientOpen { target, opening: self.openings, offer: 0, body: None, heard_tick: tick });
        WorkRequest { target, op: WorkViewOp::Open, incarnation, opening: self.openings }
    }

    /// The window closes: the `Close` to send, if a view was open.
    pub fn close(&mut self) -> Option<WorkRequest> {
        let o = self.open.take()?;
        Some(WorkRequest { target: o.target, op: WorkViewOp::Close, incarnation: 0, opening: o.opening })
    }

    /// A `Refresh`, when the view has not been heard of for [`CLIENT_REFRESH_TICKS`].
    pub fn refresh_due(&mut self, tick: u64) -> Option<WorkRequest> {
        let o = self.open.as_mut()?;
        if o.body.is_none() || tick.saturating_sub(o.heard_tick) < CLIENT_REFRESH_TICKS {
            return None;
        }
        o.heard_tick = tick;
        Some(WorkRequest { target: o.target, op: WorkViewOp::Refresh, incarnation: 0, opening: o.opening })
    }

    /// Take a reply: only one for the open window's target and `opening` counts.
    pub fn receive(&mut self, reply: WorkReply, tick: u64) -> Received {
        let Some(o) = &mut self.open else { return Received::Ignored };
        if o.target != reply.target || o.opening != reply.opening {
            return Received::Ignored;
        }
        match reply.body {
            None => {
                self.open = None;
                Received::Closed
            }
            Some(body) if body.validate().is_ok() => {
                o.body = Some(body);
                o.offer = reply.offer;
                o.heard_tick = tick;
                Received::Updated
            }
            Some(_) => Received::Ignored,
        }
    }

    pub fn target(&self) -> Option<WorkTarget> {
        self.open.as_ref().map(|o| o.target)
    }

    /// The open window's `(opening, offer)`, which an op that names an offer carries.
    pub fn opening_offer(&self) -> Option<(u32, u32)> {
        self.open.as_ref().map(|o| (o.opening, o.offer))
    }

    pub fn body(&self) -> Option<&WorkBody> {
        self.open.as_ref().and_then(|o| o.body.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every flag this build knows.
    const FLAGS_KNOWN: u8 = FLAG_THANKS_FOR_YOU | FLAG_GARLANDS | FLAG_YOU_GARLANDED | FLAG_HAND_READY;

    fn stone_body(lines: usize) -> WorkBody {
        stone(text("The Lighthouse"), (0..lines).map(|i| text(&format!("line {i}"))).collect())
    }

    /// A stone's body with nothing to choose or start.
    fn stone(name: Line, lines: Vec<Line>) -> WorkBody {
        WorkBody::Stone { name, lines: BoundedList::new(lines).unwrap(), choices: BoundedList::new(Vec::new()).unwrap(), build: None, note: None }
    }

    fn reply(target: WorkTarget, opening: u32, body: Option<WorkBody>) -> WorkReply {
        WorkReply { target, incarnation: 1, opening, offer: 7, body }
    }

    /// Bold plan test: a close and a reopen in one frame; the reply to the old opening arrives after and is dropped.
    #[test]
    fn a_reply_for_an_old_opening_is_dropped_after_same_frame_close_reopen() {
        let t = WorkTarget::Plaque([1, 2, 3]);
        let mut c = WorkClient::default();
        let first = c.open(t, 1, 0);
        assert!(c.close().is_some());
        let second = c.open(t, 1, 0);
        assert_ne!(first.opening, second.opening, "every Open draws a fresh opening");
        assert_eq!(c.receive(reply(t, first.opening, Some(stone_body(1))), 1), Received::Ignored, "the old opening's reply is dropped");
        assert!(c.body().is_none());
        assert_eq!(c.receive(reply(t, first.opening, None), 1), Received::Ignored, "and its close closes nothing");
        assert_eq!(c.target(), Some(t));
        assert_eq!(c.receive(reply(t, second.opening, Some(stone_body(1))), 2), Received::Updated);
        assert_eq!(c.opening_offer(), Some((second.opening, 7)));
        assert_eq!(c.receive(reply(WorkTarget::Stone([1, 2, 3]), second.opening, None), 3), Received::Ignored, "another target's reply");
    }

    #[test]
    fn an_over_long_work_reply_is_refused_by_the_client() {
        let t = WorkTarget::Stone([0, 0, 0]);
        let mut c = WorkClient::default();
        let req = c.open(t, 0, 0);
        let long = stone(text("x"), (0..MAX_LINES).map(|_| text(&"y".repeat(LINE_LEN))).collect());
        assert!(long.encoded_len() > MAX_BODY_BYTES, "64 full lines are past 8 KiB");
        assert_eq!(c.receive(reply(t, req.opening, Some(long.clone())), 1), Received::Ignored, "refused by the client");
        assert!(c.body().is_none());
        let trimmed = long.trimmed();
        assert!(trimmed.encoded_len() <= MAX_BODY_BYTES, "the server trims to the bound");
        assert_eq!(c.receive(reply(t, req.opening, Some(trimmed)), 1), Received::Updated);
        let bad = WorkBody::Plaque {
            name: text("n"),
            finished_day: None,
            size_line: text(""),
            lines: BoundedList::new(Vec::new()).unwrap(),
            thanks: BoundedList::new(Vec::new()).unwrap(),
            to: BoundedList::new(Vec::new()).unwrap(),
            parts: BoundedList::new(Vec::new()).unwrap(),
            garlands: 9,
            may_garland: false,
        };
        assert!(bad.validate().is_err(), "more garlands than are ever drawn");
        assert_eq!(text::<3>("héllo").as_str().unwrap(), "hé", "cut at a character boundary");
        assert_eq!(text::<2>("héllo").as_str().unwrap(), "h", "never inside é");
    }

    /// S9 merge review (Codex major 2): a raising day opens the plaque window for anyone within 12 blocks of the
    /// stone. The Lighthouse's plaque stands four blocks the other way, so a player 11.5 blocks out opposite it is
    /// 15.5 from the plaque: the window stands by the stone's reach, on the client and the server; past 12 (13 with
    /// the server's slack) from both it does not.
    #[test]
    fn a_raising_day_plaque_stands_for_a_player_opposite_it_within_the_raises_reach() {
        let stone = [40, 80, 40];
        let p = crate::works::plaque::plaque_cell_of(crate::works::def::LIGHTHOUSE, (stone[0], stone[1], stone[2])).expect("the Lighthouse has a plaque");
        let t = WorkTarget::Plaque([p.0, p.1, p.2]);
        let at = |dz: f32| glam::Vec3::new(40.5, 80.0, 40.5 - dz);
        let eye = |dz: f32| at(dz) + glam::Vec3::new(0.0, 1.62, 0.0);
        assert!(eye(11.5).distance(glam::Vec3::new(p.0 as f32 + 0.5, p.1 as f32 + 0.5, p.2 as f32 + 0.5)) > 13.0, "out of the plaque's own reach");
        for server in [false, true] {
            assert!(view_in_reach(t, eye(11.5), at(11.5), Some(stone), server), "server {server}: within 12 of the stone");
            assert!(!view_in_reach(t, eye(11.5), at(11.5), None, server), "server {server}: with no stone known, the plaque's reach alone");
        }
        assert!(view_in_reach(t, eye(11.9), at(11.9), Some(stone), false), "just inside 12 blocks of the stone's centre is in");
        assert!(!view_in_reach(t, eye(12.2), at(12.2), Some(stone), false), "past 12 the client closes it");
        assert!(view_in_reach(t, eye(12.9), at(12.9), Some(stone), true), "the server's slack");
        assert!(!view_in_reach(t, eye(13.2), at(13.2), Some(stone), true), "past 13 the server closes it");
        // Another target never reads the stone.
        assert!(!view_in_reach(WorkTarget::Ribbon([40, 80, 40]), eye(11.5), at(11.5), Some(stone), true));
    }

    /// S9-10a carry-in (Codex S9-9 major 3): the worst legal plaque, every list full and every label at its cap, is
    /// fitted under 8 KiB with its slots and their keys trimmed together, and the client takes it.
    #[test]
    fn a_full_plaque_with_every_label_at_its_cap_fits_with_its_slots() {
        let key = |n: usize| WorkKey::Npub(crate::works::state::npub_of(&[u8::try_from(n % 251).unwrap(); 32]));
        let full = WorkBody::Plaque {
            name: text(&"n".repeat(LINE_LEN)),
            finished_day: Some(999_999),
            size_line: text(&"s".repeat(LINE_LEN)),
            lines: BoundedList::new((0..MAX_LINES).map(|_| text(&"d".repeat(LINE_LEN))).collect()).unwrap(),
            thanks: BoundedList::new((0..MAX_THANKS_SHOWN).map(|i| (text(&format!("{i:03}{}", "t".repeat(LINE_LEN))), false)).collect()).unwrap(),
            to: BoundedList::new((0..MAX_OFFER).map(|i| text(&format!("{i:03}{}", "p".repeat(NAME_LEN)))).collect()).unwrap(),
            parts: BoundedList::new((0..MAX_PARTS).map(|i| (u8::try_from(i).unwrap(), text(&"q".repeat(NAME_LEN)))).collect()).unwrap(),
            garlands: 3,
            may_garland: true,
        };
        assert!(full.clone().trimmed().encoded_len() > MAX_BODY_BYTES, "dropping every deed line alone does not fit it");
        let mut keys = OfferKeys { to: (0..MAX_OFFER).map(key).collect(), thanks_from: (100..100 + MAX_THANKS_SHOWN).map(key).collect(), rev: Some(4), ..OfferKeys::default() };
        let fitted = full.clone().fitted(&mut keys, 0);
        assert!(fitted.encoded_len() <= MAX_BODY_BYTES, "the fitted body is within the bound");
        assert!(fitted.validate().is_ok());
        let WorkBody::Plaque { thanks, to, parts, .. } = &fitted else { panic!("a plaque") };
        assert!(!thanks.as_slice().is_empty() && !to.as_slice().is_empty(), "both lists keep entries");
        assert_eq!(parts.as_slice().len(), MAX_PARTS, "the parts stay");
        assert_eq!(keys.to.len(), to.as_slice().len(), "a key for every person slot");
        assert_eq!(keys.thanks_from.len(), thanks.as_slice().len(), "a key for every thanks slot");
        for (i, l) in to.as_slice().iter().enumerate() {
            assert!(l.as_str().unwrap().starts_with(&format!("{i:03}")), "slot {i} is still its own label");
            assert_eq!(keys.to[i], key(i), "and its own key");
        }
        for (i, (l, _)) in thanks.as_slice().iter().enumerate() {
            assert!(l.as_str().unwrap().starts_with(&format!("{i:03}")), "thanks slot {i}");
            assert_eq!(keys.thanks_from[i], key(100 + i));
        }
        let t = WorkTarget::Plaque([0, 0, 0]);
        let mut c = WorkClient::default();
        let req = c.open(t, 0, 0);
        assert_eq!(c.receive(reply(t, req.opening, Some(fitted)), 1), Received::Updated, "the client takes it");
        // A body that already fits is untouched, keys and all.
        let small = WorkBody::Ribbon { text: text("r") };
        let mut k = OfferKeys { to: vec![key(1)], ..OfferKeys::default() };
        assert_eq!(small.clone().fitted(&mut k, 3), small);
        assert_eq!(k.to.len(), 1);
    }

    /// S9 merge review (Codex minor 4): a plaque cut to 8 KiB shows, over successive openings, every received
    /// thanks and every person to thank; on each page every slot still names its own label and key, and the same
    /// opening always shows the same page.
    #[test]
    fn reopening_a_cut_plaque_turns_to_the_entries_left_out() {
        let key = |n: usize| WorkKey::Npub(crate::works::state::npub_of(&[u8::try_from(n % 251).unwrap(); 32]));
        let full = WorkBody::Plaque {
            name: text(&"n".repeat(LINE_LEN)),
            finished_day: Some(999_999),
            size_line: text(&"s".repeat(LINE_LEN)),
            lines: BoundedList::new((0..MAX_LINES).map(|_| text(&"d".repeat(LINE_LEN))).collect()).unwrap(),
            thanks: BoundedList::new((0..MAX_THANKS_SHOWN).map(|i| (text(&format!("{i:03}{}", "t".repeat(LINE_LEN))), false)).collect()).unwrap(),
            to: BoundedList::new((0..MAX_OFFER).map(|i| text(&format!("{i:03}{}", "p".repeat(NAME_LEN)))).collect()).unwrap(),
            parts: BoundedList::new((0..MAX_PARTS).map(|i| (u8::try_from(i).unwrap(), text(&"q".repeat(NAME_LEN)))).collect()).unwrap(),
            garlands: 3,
            may_garland: true,
        };
        let keys = || OfferKeys { to: (0..MAX_OFFER).map(key).collect(), thanks_from: (100..100 + MAX_THANKS_SHOWN).map(key).collect(), rev: Some(4), ..OfferKeys::default() };
        let (mut seen_thanks, mut seen_to) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        for page in 1..=8u32 {
            let mut k = keys();
            let b = full.clone().fitted(&mut k, page);
            assert!(b.encoded_len() <= MAX_BODY_BYTES && b.validate().is_ok(), "page {page} fits");
            let mut again = keys();
            assert_eq!(full.clone().fitted(&mut again, page), b, "page {page}: the same opening, the same page");
            assert_eq!(again, k);
            let WorkBody::Plaque { thanks, to, .. } = &b else { panic!("a plaque") };
            assert_eq!((k.thanks_from.len(), k.to.len()), (thanks.as_slice().len(), to.as_slice().len()), "a key per slot");
            for (slot, (l, _)) in thanks.as_slice().iter().enumerate() {
                let n: usize = l.as_str().unwrap()[..3].parse().unwrap();
                assert_eq!(k.thanks_from[slot], key(100 + n), "page {page}: thanks slot {slot} names its own giver");
                seen_thanks.insert(n);
            }
            for (slot, l) in to.as_slice().iter().enumerate() {
                let n: usize = l.as_str().unwrap()[..3].parse().unwrap();
                assert_eq!(k.to[slot], key(n), "page {page}: person slot {slot} names its own key");
                seen_to.insert(n);
            }
        }
        assert_eq!(seen_thanks.len(), MAX_THANKS_SHOWN, "every received thanks is reachable by reopening");
        assert_eq!(seen_to.len(), MAX_OFFER, "every person to thank is reachable by reopening");
    }

    #[test]
    fn work_view_refresh_is_bounded_per_seat() {
        let t = WorkTarget::Stone([0, 0, 0]);
        let mut s = WorkSlot::default();
        assert!(s.take_open(1));
        let offer = s.begin(t, 1, 1, stone_body(1), OfferKeys::default(), 100);
        assert!(s.refresh_due(100));
        assert!(!s.refresh_due(119), "a second refresh inside 20 ticks is not answered");
        assert!(s.refresh_due(120));
        assert!(!s.push_window_open(119) && s.push_window_open(120));
        assert!(!s.take_open(1), "an opening at or below the highest is ignored");
        let mut many = WorkSlot::default();
        assert_eq!((0..10).filter(|_| many.open_due(7)).count(), usize::from(OPENS_PER_TICK), "a tick reads a few windows");
        assert!(many.open_due(8), "and the next tick reads again");
        assert!(s.names_open(t, 1) && !s.names_open(t, 2) && !s.names_open(WorkTarget::Plaque([0, 0, 0]), 1));
        assert!(s.offer_stands(1, offer) && !s.offer_stands(1, offer + 1) && !s.offer_stands(2, offer));
        // New keys behind the slots make a new offer; the old one stops standing.
        let keys = OfferKeys { to: vec![WorkKey::Npub("npub1x".into())], ..OfferKeys::default() };
        assert!(s.changed(&stone_body(1), &keys));
        let next = s.record_sent(stone_body(1), keys.clone(), 140);
        assert_ne!(next, offer);
        assert!(!s.offer_stands(1, offer) && s.offer_stands(1, next));
        assert_eq!(s.record_sent(stone_body(2), keys.clone(), 160), next, "a new body with the same keys keeps the offer");
        // S9-9 piece 2b — a new revision of the row (a wash, a restore) is a new offer too.
        let moved = OfferKeys { rev: Some(9), ..keys };
        assert!(s.changed(&stone_body(2), &moved));
        assert_ne!(s.record_sent(stone_body(2), moved, 180), next);
        assert_eq!(beside([1, 2, 3], 2), Some([1, 3, 3]));
        assert_eq!(beside([1, 2, 3], 6), None, "an unknown face");
        assert_eq!(face_of([0, 0, -1]), Some(5));
        assert!(s.take_open(2));
        assert!(s.open().is_none(), "a new Open ends the old view (one open view per seat)");
    }

    #[test]
    fn the_client_refreshes_after_two_hundred_ticks_of_silence() {
        let t = WorkTarget::Ribbon([0, 0, 0]);
        let mut c = WorkClient::default();
        let r = c.open(t, 0, 0);
        assert!(c.refresh_due(500).is_none(), "nothing to refresh before the first body");
        c.receive(reply(t, r.opening, Some(WorkBody::Ribbon { text: text("A ribbon.") })), 10);
        assert!(c.refresh_due(209).is_none());
        assert_eq!(c.refresh_due(210).map(|q| q.op), Some(WorkViewOp::Refresh));
    }

    /// Plan test: a Place's view names nobody and is 33 bytes with no Work, 47 with one (measured both ways).
    #[test]
    fn place_view_names_nobody_and_pins_33_and_47_bytes() {
        use crate::works::testing;
        let key = PlaceKey::new(0, 0);
        let mut place = crate::places::state::Place::new(key, crate::places::state::PlaceKind::Hearth, 1);
        place.hearth = Some((0, 70, 0));
        let empty = crate::places_wire::view_of(&place, false);
        assert_eq!(bincode::serialize(&empty).unwrap().len(), 33, "no Work: four empty slots");
        let mut world = World::new();
        let row = testing::raised(key, (3, 70, 3));
        world.works.pick(row).expect("the row fits");
        let mut w = place_works(&world, key, 1, Some(&testing::person(9)), None);
        assert_eq!(w[0], Some(WorkView { stone: [3, 70, 3], state: STATE_RAISED_LESSER, flags: FLAG_HAND_READY }), "the Lighthouse is id 1, slot 0");
        assert!(w[1..].iter().all(Option::is_none));
        let home = place_works(&world, key, 1, Some(&WorkKey::Home), None);
        assert_eq!(home[0].map(|v| v.flags & FLAG_THANKS_FOR_YOU), Some(0), "the home thanks has its Ribbon hung");
        assert_eq!(place_works(&world, key, 2, None, None), [None; WORKS_PER_PLACE], "another incarnation's Work is not this Place's");
        // S9-10a — a keyless joiner's garland of this visit is its own "you left a garland", and only this visit's.
        let visit = crate::works::plaque::Giver::Joined { slot: 2, generation: 7 };
        let work = crate::works::holder::WorkRef { place: key, incarnation: 1, id: 1 };
        assert_eq!(place_works(&world, key, 1, None, Some(&visit))[0].map(|v| v.flags & FLAG_YOU_GARLANDED), Some(0), "none given yet");
        assert!(world.works_garlands.give_as(work, visit.clone()));
        let kl = place_works(&world, key, 1, None, Some(&visit))[0].expect("the Work").flags;
        assert_eq!(kl & (FLAG_YOU_GARLANDED | FLAG_GARLANDS), FLAG_YOU_GARLANDED | FLAG_GARLANDS, "its own garland, by its visit token");
        let next = crate::works::plaque::Giver::Joined { slot: 2, generation: 8 };
        assert_eq!(place_works(&world, key, 1, None, Some(&next))[0].map(|v| v.flags & FLAG_YOU_GARLANDED), Some(0), "the next visit gave none");
        assert_eq!(place_works(&world, key, 1, None, None)[0].map(|v| v.flags & FLAG_YOU_GARLANDED), Some(0), "no token, no bit");
        world.works_garlands.clear();
        let one = crate::places_wire::PlaceView { works: w, ..empty };
        let bytes = bincode::serialize(&one).unwrap();
        assert_eq!(bytes.len(), 47, "one Work: 33 + 14");
        assert_eq!(bincode::deserialize::<crate::places_wire::PlaceView>(&bytes).unwrap(), one, "and back");
        // Nothing in the bytes is a name or a key: no npub text appears.
        let n = testing::npub(1);
        assert!(!bytes.windows(4).any(|x| x == &n.as_bytes()[..4]), "no npub in the view");
        w[3] = Some(WorkView { stone: [0; 3], state: 0, flags: FLAGS_KNOWN });
        assert_eq!(bincode::serialize(&crate::places_wire::PlaceView { works: w, ..empty }).unwrap().len(), 61);
    }

    #[test]
    fn the_op_list_is_append_only_and_an_offer_op_names_its_offer() {
        let tag = |op: WorkItemOp| bincode::serialize(&op).unwrap()[..4].to_vec();
        assert_eq!(tag(WorkItemOp::Pick(1)), [0, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::BuildStage { offer: 0 }), [1, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::RaiseHold), [2, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::RaiseLetGo), [3, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::Thank { offer: 0, to_slot: 0, part: 0 }), [4, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::ThankWork), [5, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::HangRibbon { offer: 0, thanks_slot: 0, cell: [0; 3], face: 0 }), [6, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::RaiseAgain), [7, 0, 0, 0]);
        assert_eq!(tag(WorkItemOp::TakeDown { offer: 0, slot: 0 }), [8, 0, 0, 0]);
        assert_eq!(WorkItemOp::TakeDown { offer: 7, slot: 0 }.offer(), Some(7));
        assert_eq!(WorkItemOp::Thank { offer: 5, to_slot: 0, part: 0 }.offer(), Some(5));
        assert_eq!(WorkItemOp::BuildStage { offer: 6 }.offer(), Some(6));
        assert_eq!((WorkItemOp::RaiseHold.offer(), WorkItemOp::Pick(1).offer()), (None, None));
    }

    /// A full Library's shelf, every row drawn after another and every line the window can carry, goes whole: a drawing
    /// is never cut from the list to fit.
    #[test]
    fn a_full_shelf_fits_one_body() {
        use crate::works::library_shelf::{view, ShelfRefusal, FULL_DRAWINGS};
        let name = |i: usize| crate::plan_wash::name_of(&[u8::try_from(i * 3 % 256).unwrap(); 32]);
        let long = ShelfRefusal::MakersShare.words();
        let body = WorkBody::Shelf(Shelf {
            rows: BoundedList::new(
                (0..FULL_DRAWINGS).map(|i| ShelfRow { design: [i as u8; 32], name: text(&name(i)), after: Some(text(&name(i + 1))), yours: true }).collect(),
            )
            .unwrap(),
            free: false,
            quiet: Some(text(view::QUIET)),
            room: text(&format!("The shelf has room for {FULL_DRAWINGS} drawings.")),
            may_leave: false,
            note: Some(text(long)),
        });
        assert!(body.encoded_len() <= MAX_BODY_BYTES, "{} bytes", body.encoded_len());
        assert!(body.validate().is_ok());
        let designs: Vec<[u8; 32]> = (0..FULL_DRAWINGS).map(|i| [i as u8; 32]).collect();
        let mut keys = OfferKeys { designs: designs.clone(), ..OfferKeys::default() };
        assert_eq!(body.clone().fitted(&mut keys, 0), body);
        assert_eq!(keys.designs, designs);
        for line in [view::QUIET, view::SIGN_IN_TO_LEAVE, view::LEAVE_WHERE_ALWAYS_ON, view::LOOK_ONLY, ShelfRefusal::ShelfFull.words(), long] {
            let said: Line = text(line);
            assert_eq!(said.as_str(), Ok(line), "said whole");
        }
        let t = WorkTarget::Shelf([1, 2, 3]);
        let mut c = WorkClient::default();
        let req = c.open(t, 0, 0);
        assert_eq!(c.receive(reply(t, req.opening, Some(body)), 1), Received::Updated);
    }

    /// The whole price of every stage of every bundled Work, with nothing laid and nothing free, fits an offer: a row
    /// left out would be a price no press could ever match.
    #[test]
    fn every_stage_quote_fits_its_offer() {
        let mut stages = 0;
        for (name, _) in crate::works::def::STAGE_PLAN_SOURCES {
            let plan = crate::works::def::stage_plan(name).unwrap_or_else(|| panic!("{name} loads"));
            let kinds: std::collections::BTreeSet<u16> = plan.cells.iter().map(|c| c.block_id).filter(|b| *b != crate::block::AIR).collect();
            assert!(kinds.len() <= MAX_QUOTE, "{name}: {} kinds", kinds.len());
            let body = WorkBody::Stone {
                name: text("The Aqueduct"),
                lines: BoundedList::new(vec![text("a line")]).unwrap(),
                choices: BoundedList::new(Vec::new()).unwrap(),
                build: Some(StageOffer { label: text("Build the channel"), rows: BoundedList::new(kinds.into_iter().map(|b| (b, 1)).collect()).unwrap() }),
                note: None,
            };
            assert_eq!(body.validate(), Ok(()), "{name}");
            stages += 1;
        }
        assert!(stages > 0);
        let odd = |rows: Vec<(u16, u32)>| WorkBody::Stone {
            name: text("x"),
            lines: BoundedList::new(Vec::new()).unwrap(),
            choices: BoundedList::new(Vec::new()).unwrap(),
            build: Some(StageOffer { label: text("Build"), rows: BoundedList::new(rows).unwrap() }),
            note: None,
        };
        assert!(odd(vec![(1, 0)]).validate().is_err(), "a row of nothing");
        assert!(odd(vec![(u16::MAX, 1)]).validate().is_err(), "a block this build does not know");
        let unknown = WorkBody::Stone {
            name: text("x"),
            lines: BoundedList::new(Vec::new()).unwrap(),
            choices: BoundedList::new(vec![WorkChoice { id: 99, refusal: None }]).unwrap(),
            build: None,
            note: None,
        };
        assert!(unknown.validate().is_err(), "a Work this build does not know");
    }

    /// A seat's sites are read at most once per 20 ticks, whatever it opens; the price of a stone's stage likewise; and
    /// a view opened with no Work goes on when one is chosen, but never moves from one Work to another.
    #[test]
    fn a_stone_view_reads_its_sites_and_price_at_a_bounded_rate() {
        let (here, there) = ([0, 0, 0], [5, 0, 0]);
        let mut s = WorkSlot::default();
        assert!(s.sites_due(0));
        s.keep_sites(SiteVerdicts { stone: here, tick: 100, rows: vec![(1, None), (2, Some("It needs high ground."))] });
        assert!(!s.sites_due(119) && s.sites_due(120));
        assert!(s.sites_at(there).is_none(), "another stone's are not shown for it");
        s.refuse_site(there, 1, "x");
        s.refuse_site(here, 1, "It needs clear ground round it.");
        assert_eq!(s.sites_at(here).unwrap().rows[0], (1, Some("It needs clear ground round it.")));
        assert!(s.take_open(1));
        let offer = s.begin(WorkTarget::Stone(here), 0, 1, stone_body(1), OfferKeys::default(), 100);
        assert!(s.sites_at(here).is_some(), "an opening keeps the last reading");
        assert!(!s.look_due(119) && s.look_due(120) && !s.look_due(121), "one look per 20 ticks, changed or not");
        s.adopt(3);
        assert_eq!(s.open().unwrap().incarnation, 3);
        s.adopt(4);
        assert_eq!(s.open().unwrap().incarnation, 3, "never from one Work to another");
        let priced = OfferKeys { quote: Some(StageQuote { stage: 0, rows: vec![(1, 2)] }), ..OfferKeys::default() };
        let next = s.record_sent(stone_body(1), priced.clone(), 140);
        assert_ne!(next, offer, "a price is a new offer");
        assert_eq!(s.record_sent(stone_body(2), priced.clone(), 160), next, "the same price keeps it");
        s.spend_offer();
        assert!(!s.offer_stands(1, next), "a pressed offer is used, whatever came of it");
        let after = s.record_sent(stone_body(2), priced, 161);
        assert!(after != next && s.offer_stands(1, after), "and the next body carries the next one");
    }
}
