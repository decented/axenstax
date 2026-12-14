//! Tier 3 S9-5 — a Great Work's Keystone sockets and its Keystones step (Spec W §3.4, §3.5; plan §S9-5).
//!
//! **The record is the truth, not the block.** A socket (a cell a Keystones step marks) is, from the row and the cell:
//! - Closed: before the Keystones step. A block there is ordinary.
//! - Open: the Keystones step; the cell holds AIR or water (what a placement may go into) and no setter.
//! - Occupied: the Keystones step; any other block and no setter (pushed in, stamped or written by `/we` before or
//!   during the step, a Keystone set before the step). It counts for nothing; the window says "Clear this socket.".
//! - Set: a setter recorded by ONE accepted, judged local hand placement ([`commit_setter`]): `Person(participant)` or
//!   a villager's `Hand`.
//! - Removed: during the step, a Set cell's Keystone left by any path (`/we`, a Creative break, a `--no-lend` break the
//!   awake restore finds): the setter goes ([`keystone_left`], the `World::set_block` funnel, or [`reconcile`]), a
//!   villager hand it spent is given back to the step's cap (fix round: `hands_used_keystones` one fewer, so a solo
//!   Work can always be finished), and the socket is Open or Occupied again.
//! - Frozen: after the Keystones step. The setters are history: the funnel never clears one. A Survival break of a
//!   Keystone in a Set or Frozen socket is refused ("The keystones hold the work now."); `/we` and a Creative break
//!   may still remove the block, and the Work stays as recorded.
//!
//! **Judge, then commit (B4).** A local seat's placement arm asks
//! [`judge_local`] before the item is taken: inside the seat's sign-in commit it binds an unbound home credit for a
//! proven persona (`keys::acting`), then judges ([`judge`]) by the participant rule and the seat rule. Then, last
//! thing before the debit, the arm asks [`placement_refusal`], which re-checks the seat's sign-in against the judged
//! stamp (fix round, review blocker): a sign-in published since the judge refuses the WHOLE placement, nothing taken,
//! nothing written, nothing recorded. A refusal is a toast. After the write the arm hands the verdict to
//! [`commit_setter`], which records EXACTLY the judged setter under the judged binding (it reads no sign-in again, so
//! the debit, the voxel and the setter are one outcome) and judges nothing again; it only checks, as a tripwire, that
//! the row's `rev` is the judged one and the socket is still unset with a Keystone in it (else it records nothing and
//! logs: the socket stays Occupied).
//!
//! **A joined seat** sets one too, on every host that raises Works: a dedicated server, `--keep-world` and a lending
//! host. The server judges the edit ([`judge_joined`]) before Mirror settles it or Strict stages it, as the verified
//! persona and nothing else: no home credit, no local seat. The same judge runs again in the same step just before the
//! write, and the same [`commit_setter`] records it, so both modes share one writer. A keyless joiner sets none.
//!
//! **One Person setter per seat (fix round).** Besides the participant rule, a local seat that has set a Person
//! Keystone in this step sets no second one as a Person, whoever it is signed in as (a proven persona, another
//! persona, or the home credit): it may use a ready villager hand. The seat is kept beside the socket
//! (`SavedWork::socket_seats`, never shown or sent, dropped at every boundary and at the step's end) and goes with
//! the setter. Different local seats are different people, signed in or not (`keys::local`).
//!
//! **Villager hands** ([`beat`], in the works phase): each day mark the place takes while alive (the first works beat
//! after the mark reads the Life the Places phase just measured; a day whose mark finds the place quiet gives no hand,
//! however it does later that day), one hand, up to
//! `count - 1 - hands_used_keystones` in the Keystones step and `hands - 1` in the Raise step. A hand is spent only by
//! a participant (or at a seat) that already set a Person Keystone, so the first Keystone of a Work is always a Person's, and one
//! participant fills the sockets as one Person and `count - 1` hands, whether the hands are spent as they come or
//! saved. When every socket is Set the beat completes the step: "Set a keystone" (deed 2) for each Person setter.
//!
//! **Every other writer** ([`socket_refuses`]): a piston (extend, and retract: neither into nor, since the fix round,
//! out of a guarded cell), the Plan stamp loop, the Architect's
//! Plaque search and a falling block's landing leave an Open, Occupied or Set socket of a Work in its Keystones
//! step, and a live Work's lamp and plaque cells while it is under way, as they are. `/we` is never refused by a Work
//! (it can only empty or occupy a socket). `test_integration::socket_lint` pins all of it.

use crate::block::{self, BlockId};
use crate::persona_bound::{self, Stamp};
use crate::places::state::Cell;
use crate::world::World;

use super::def::{StepDef, WorkCell, WorkDef};
use super::holder::WorkRef;
use super::keys;
use super::pick::ASLEEP_LINE;
use super::state::{SavedWork, Setter, WorkKey, MAX_DEEDS};

/// Deed kind 2: "Set a keystone" (plan §5).
pub const DEED_SET_KEYSTONE: u8 = 2;
/// A participant who already set a Person Keystone, with no villager hand ready.
pub const SOMEONE_ELSE: &str = "Someone else must set this one, or a villager's hand. A new day in a lively place can bring one.";
/// A Survival break of a Keystone in a Set or Frozen socket.
pub const KEYSTONES_HOLD: &str = "The keystones hold the work now.";
/// The window's line for an Occupied socket.
pub const CLEAR_SOCKET: &str = "Clear this socket.";
/// A socket that already has its setter (no placement reaches it; kept for completeness).
pub const ALREADY_SET: &str = "This socket is already set.";
/// A keyless joiner's Cornerstone or Keystone.
pub const SIGN_IN: &str = "Sign in to help raise it.";
/// A seat-0 judge whose sign-in changed between its read and its commit.
const SIGNED_IN: &str = super::pick::SIGNED_IN_AGAIN;

// ── Where the sockets are ────────────────────────────────────────────

fn at_stone(stone: Cell, c: &WorkCell) -> Cell {
    (stone.0 + i32::from(c[0]), stone.1 + i32::from(c[1]), stone.2 + i32::from(c[2]))
}

/// The Work's Keystones step (one per Work, `works_lint`): `(stage, step, count, sockets)`.
pub fn keystones_def(def: &WorkDef) -> Option<(u8, u8, u8, &[WorkCell])> {
    def.stages.iter().enumerate().find_map(|(si, s)| {
        s.steps.iter().enumerate().find_map(|(ti, t)| match t {
            StepDef::Keystones { count, sockets } => Some((si as u8, ti as u8, *count, sockets.as_slice())),
            _ => None,
        })
    })
}

/// Is `w`'s step under way its Keystones step? Its count when it is.
pub fn in_keystones(def: &WorkDef, w: &SavedWork) -> Option<u8> {
    if !w.under_way() {
        return None;
    }
    match def.stages.get(usize::from(w.stage))?.steps.get(usize::from(w.step))? {
        StepDef::Keystones { count, .. } => Some(*count),
        _ => None,
    }
}

/// Is `w` past its Keystones step (the sockets Frozen)?
pub fn past_keystones(def: &WorkDef, w: &SavedWork) -> bool {
    let Some((stage, step, _, _)) = keystones_def(def) else { return false };
    !w.under_way() || (w.stage, w.step) > (stage, step)
}

/// The socket cells of `def` for a Work whose stone is at `stone`, in socket order.
pub fn socket_cells(def: &WorkDef, stone: Cell) -> Vec<Cell> {
    keystones_def(def).map_or_else(Vec::new, |(_, _, _, s)| s.iter().map(|c| at_stone(stone, c)).collect())
}

/// The cell of socket `index` of `def` for a Work whose stone is at `stone` (no allocation).
pub fn socket_cell(def: &WorkDef, stone: Cell, index: u8) -> Option<Cell> {
    keystones_def(def)?.3.get(usize::from(index)).map(|c| at_stone(stone, c))
}

/// The index of the socket of `def` at `cell` for a Work whose stone is at `stone` (no allocation: the definition's
/// offsets are walked in place).
fn socket_index(def: &WorkDef, stone: Cell, cell: Cell) -> Option<u8> {
    keystones_def(def)?.3.iter().position(|c| at_stone(stone, c) == cell).map(|i| i as u8)
}

/// The row and socket index of a socket at `cell`, of any row in the table (whatever its step). Allocates nothing
/// (fix round, review minor: `World::set_block` asks it whenever a Keystone is written over).
pub fn socket_at(world: &World, cell: Cell) -> Option<(usize, u8)> {
    if world.works.is_empty() {
        return None;
    }
    (0..world.works.len()).find_map(|at| {
        let w = world.works.get(at)?;
        socket_index(super::def::work(w.id)?, w.stone, cell).map(|i| (at, i))
    })
}

/// The setter recorded at socket `index` of `w`.
pub fn setter(w: &SavedWork, index: u8) -> Option<&Setter> {
    w.sockets.iter().find(|(i, _)| *i == index).map(|(_, s)| s)
}

/// A socket's state (module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketState {
    Closed,
    Open,
    Occupied,
    Set(Setter),
    Frozen(Option<Setter>),
}

/// May a placement go into a cell holding `b` (the placement arm's rule: AIR or water)?
pub const fn placeable_into(b: BlockId) -> bool {
    b == block::AIR || b == block::WATER
}

/// The state of socket `index` of row `at`, its cell holding `b`.
pub fn state(world: &World, at: usize, index: u8) -> Option<SocketState> {
    let w = world.works.get(at)?;
    let def = super::def::work(w.id)?;
    let cell = socket_cell(def, w.stone, index)?;
    let set = setter(w, index).cloned();
    if past_keystones(def, w) {
        return Some(SocketState::Frozen(set));
    }
    if in_keystones(def, w).is_none() {
        return Some(SocketState::Closed);
    }
    Some(match set {
        Some(s) => SocketState::Set(s),
        None if placeable_into(world.get_block(cell.0, cell.1, cell.2)) => SocketState::Open,
        None => SocketState::Occupied,
    })
}

// ── The guard every other writer asks ────────────────────────────────

/// The cells no mover may write (a runtime index, rebuilt with the Build cell index, `works::build::reindex`): the
/// sockets of every Work in its Keystones step, and the lamp and plaque cells of every Work under way.
pub fn guarded_cells(world: &World) -> ahash::AHashSet<Cell> {
    let mut out = ahash::AHashSet::new();
    for w in world.works.iter() {
        let Some(def) = super::def::work(w.id) else { continue };
        if !w.under_way() {
            continue;
        }
        out.insert(at_stone(w.stone, &def.lamp));
        out.insert(at_stone(w.stone, &def.plaque));
        if in_keystones(def, w).is_some() {
            out.extend(socket_cells(def, w.stone));
        }
    }
    out
}

/// May no mover write `cell` (plan §S9-5, "Every other writer")? True for an Open, Occupied or Set socket of a Work
/// in its Keystones step, and for a Work's lamp and plaque cells while it is under way. A piston (extend and retract),
/// the Plan stamp loop, the Architect's Plaque search and a falling block's landing ask it before they write; `/we`
/// never does. One lookup; an empty table asks nothing more.
pub fn socket_refuses(world: &World, cell: Cell) -> bool {
    world.works_cells.guards(cell)
}

// ── Judge and commit ─────────────────────────────────────────────────

/// Why a Keystone was not set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A `--no-lend` process, into a socket of a carried Work.
    Asleep,
    /// The participant already set a Person Keystone in this Work and no villager hand is ready.
    SomeoneElse,
    /// The socket already has its setter.
    Set,
    /// The seat counts as nobody: a keyless joiner (cannot occur at a local seat).
    Nobody,
    /// The cell holds something other than AIR or water: the socket must be cleared first. Only an edit that skips the
    /// placement arm can ask for one.
    Blocked,
    /// Seat 0's sign-in changed between the read and the commit.
    SignedIn,
}

impl Refusal {
    /// The toast.
    pub const fn line(self) -> &'static str {
        match self {
            Refusal::Asleep => ASLEEP_LINE,
            Refusal::SomeoneElse => SOMEONE_ELSE,
            Refusal::Set => ALREADY_SET,
            Refusal::Nobody => SIGN_IN,
            Refusal::Blocked => CLEAR_SOCKET,
            Refusal::SignedIn => SIGNED_IN,
        }
    }
}

/// A judged Keystone, carried from the judge before the item is taken to the commit after the write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    pub work: WorkRef,
    /// The row's `rev` at the judge (after any `home_as` binding the judge made).
    pub rev: u32,
    pub socket: u8,
    pub cell: Cell,
    /// Exactly what the commit records.
    pub setter: Setter,
    /// The local seat and its sign-in at the judge: the commit runs under the same stamp. `None` for a joiner, whose
    /// verified persona belongs to its connection and cannot change under it.
    pub local: Option<(usize, Stamp)>,
}

/// Has participant `p`, or local seat `seat`, set a Person Keystone in `w` (the participant rule and the fix round's
/// seat rule: one Person setter per seat per step, under any identity)? A joiner has no local seat (`None`).
pub fn has_set_person(w: &SavedWork, p: &WorkKey, seat: Option<usize>) -> bool {
    w.sockets.iter().any(|(_, s)| matches!(s, Setter::Person(k) if k == p))
        || seat.is_some_and(|seat| w.socket_seats.iter().any(|&(_, s)| usize::from(s) == seat))
}

/// The judge rule (plan §S9-5, fix round): into an unset socket of a Work in its Keystones step, participant `p` (the
/// participant rule's answer for the acting key) at local seat `seat` sets `Person(p)` if neither `p` nor that seat
/// has set a Person Keystone in this Work ([`has_set_person`]), else a `Hand` if one is ready, else nothing.
pub fn judge(w: &SavedWork, index: u8, p: Option<&WorkKey>, seat: Option<usize>) -> Result<Setter, Refusal> {
    if setter(w, index).is_some() {
        return Err(Refusal::Set);
    }
    let Some(p) = p else { return Err(Refusal::Nobody) };
    if !has_set_person(w, p, seat) {
        Ok(Setter::Person(p.clone()))
    } else if w.hands_ready > 0 {
        Ok(Setter::Hand)
    } else {
        Err(Refusal::SomeoneElse)
    }
}

/// What a seat-0 judge's commit is named.
const JUDGE_WHAT: &str = "works::keystone_judge";
const RECHECK_WHAT: &str = "works::keystone_recheck";

/// The open socket of a Work in its Keystones step at `cell`: its row and index.
fn open_socket(world: &World, cell: Cell) -> Option<(usize, u8)> {
    let (at, index) = socket_at(world, cell)?;
    let w = world.works.get(at)?;
    in_keystones(super::def::work(w.id)?, w)?;
    Some((at, index))
}

/// The placement arm's judge for local seat `seat` placing a Keystone into `cell`, BEFORE the item is taken (plan
/// §S9-5, B4). `None` when `cell` is no socket of a Work in its Keystones step: the Keystone is an ordinary block.
/// Else, inside the seat's sign-in commit (`persona_bound::commit_at` under ONE `Stamp::at` read), the raw key from
/// the persona that commit hands, an unbound home credit bound first when that persona may hold it (`keys::acting`;
/// `owner`, the world's saved owner as an npub, is read only then), and [`judge`] on the row as it then stands.
pub fn judge_local(world: &mut World, seat: usize, cell: Cell, owner: impl FnOnce() -> Option<String>) -> Option<Result<Judged, Refusal>> {
    if world.works.is_empty() {
        return world.works.carried_sockets().contains(&cell).then_some(Err(Refusal::Asleep));
    }
    let (at, index) = open_socket(world, cell)?;
    let (stamp, _) = Stamp::at(seat);
    Some(persona_bound::commit_at(seat, stamp, JUDGE_WHAT, |persona| judged_as(world, seat, stamp, persona, at, index, cell, owner)).unwrap_or(Err(Refusal::SignedIn)))
}

/// [`judge_local`] with seat 0 reading and committing on `publication` (the native body of `Stamp::at` and
/// `commit_at`).
#[cfg(not(target_arch = "wasm32"))]
pub fn judge_local_on(
    publication: &crate::signet::native_signer::Publication,
    world: &mut World,
    seat: usize,
    cell: Cell,
    owner: impl FnOnce() -> Option<String>,
) -> Option<Result<Judged, Refusal>> {
    if world.works.is_empty() {
        return world.works.carried_sockets().contains(&cell).then_some(Err(Refusal::Asleep));
    }
    let (at, index) = open_socket(world, cell)?;
    if seat != 0 {
        let (stamp, _) = Stamp::at(seat);
        return Some(judged_as(world, seat, stamp, None, at, index, cell, owner));
    }
    let (stamp, _) = Stamp::at_on(publication, seat);
    Some(persona_bound::commit_at_on(publication, stamp, JUDGE_WHAT, |persona| judged_as(world, seat, stamp, persona, at, index, cell, owner)).unwrap_or(Err(Refusal::SignedIn)))
}

#[allow(clippy::too_many_arguments)]
fn judged_as(
    world: &mut World,
    seat: usize,
    stamp: Stamp,
    persona: Option<[u8; 32]>,
    at: usize,
    index: u8,
    cell: Cell,
    owner: impl FnOnce() -> Option<String>,
) -> Result<Judged, Refusal> {
    let raw = keys::local(seat, persona);
    let owner = if matches!(raw, WorkKey::Npub(_)) { owner() } else { None };
    let p = keys::acting(&mut world.works, at, &raw, true, owner.as_deref());
    let w = world.works.get(at).ok_or(Refusal::Set)?;
    let setter = judge(w, index, p.as_ref(), Some(seat))?;
    verdict(world, at, index, cell, setter, Some((seat, stamp)))
}

/// The judged row's identity and revision beside the `setter` judged for it.
fn verdict(world: &World, at: usize, index: u8, cell: Cell, setter: Setter, local: Option<(usize, Stamp)>) -> Result<Judged, Refusal> {
    let w = world.works.get(at).ok_or(Refusal::Set)?;
    let work = WorkRef { place: w.place, incarnation: w.incarnation, id: w.id };
    let rev = world.works.rev(at).ok_or(Refusal::Set)?;
    Ok(Judged { work, rev, socket: index, cell, setter, local })
}

/// The authority's judge for a joiner's Keystone into `cell`, as the persona the server verified for it (`raw`,
/// `keys::joiner`; `None` for a keyless one). `None` when `cell` is no socket of a Work in its Keystones step. It reads
/// the world and changes nothing: a joiner never binds the home credit and has no local seat, so only its own npub is
/// asked about. The edit path asks it before anything is taken, and again right before the write.
pub fn judge_joined(world: &World, cell: Cell, raw: Option<&WorkKey>) -> Option<Result<Judged, Refusal>> {
    if world.works.is_empty() {
        return world.works.carried_sockets().contains(&cell).then_some(Err(Refusal::Asleep));
    }
    let (at, index) = open_socket(world, cell)?;
    Some(judged_joiner(world, at, index, cell, raw))
}

fn judged_joiner(world: &World, at: usize, index: u8, cell: Cell, raw: Option<&WorkKey>) -> Result<Judged, Refusal> {
    let w = world.works.get(at).ok_or(Refusal::Set)?;
    if setter(w, index).is_none() && !placeable_into(world.get_block(cell.0, cell.1, cell.2)) {
        return Err(Refusal::Blocked);
    }
    let p = raw.filter(|r| matches!(r, WorkKey::Npub(_))).and_then(|r| keys::participant(w, r));
    let setter = judge(w, index, p.as_ref(), None)?;
    verdict(world, at, index, cell, setter, None)
}

/// The placement arm's refusal for a Keystone, asked last thing before the item is taken (fix round, review
/// blocker): the judge's own refusal, else [`Refusal::SignedIn`] when seat 0's sign-in is no longer the one the
/// judge ran under (a publication since the judge), else none. A refusal takes nothing and writes nothing; once
/// this says none, the debit, the write and [`commit_setter`] are one outcome under the judged binding.
pub fn placement_refusal(judged: &Option<Result<Judged, Refusal>>) -> Option<Refusal> {
    match judged {
        Some(Err(why)) => Some(*why),
        Some(Ok(j)) => {
            let (seat, stamp) = j.local?;
            persona_bound::commit_at(seat, stamp, RECHECK_WHAT, |_| ()).err().map(|_| Refusal::SignedIn)
        }
        None => None,
    }
}

/// [`placement_refusal`] with seat 0 committing on `publication` (the native body of `commit_at`).
#[cfg(not(target_arch = "wasm32"))]
pub fn placement_refusal_on(publication: &crate::signet::native_signer::Publication, judged: &Option<Result<Judged, Refusal>>) -> Option<Refusal> {
    match judged {
        Some(Err(why)) => Some(*why),
        Some(Ok(j)) => {
            let (_, stamp) = j.local.filter(|(seat, _)| *seat == 0)?;
            persona_bound::commit_at_on(publication, stamp, RECHECK_WHAT, |_| ()).err().map(|_| Refusal::SignedIn)
        }
        None => None,
    }
}

/// After the write (plan §S9-5, B4): record EXACTLY `judged.setter` at `judged.socket` (a `Person` with its seat,
/// `socket_seats`), and for a `Hand` move one from `hands_ready` to `hands_used_keystones`. Nothing is judged again
/// and no sign-in is read again: [`placement_refusal`] checked it last thing before the debit, so the item taken,
/// the Keystone written and this record are one outcome under the judged binding (fix round, review blocker). A
/// tripwire only: the row must be the judged Work at the judged `rev`, still in its Keystones step, the socket unset
/// and its cell holding a Keystone; else nothing is recorded (the socket stays Occupied) and it is logged. True when
/// recorded.
pub fn commit_setter(world: &mut World, judged: &Judged) -> bool {
    record(world, judged)
}

fn record(world: &mut World, judged: &Judged) -> bool {
    let j = judged;
    let Some(at) = world.works.find(j.work.place, j.work.incarnation, j.work.id) else {
        log::error!("works: a judged Keystone at {:?} found its Work gone; nothing recorded", j.cell);
        return false;
    };
    let ok = world.works.rev(at) == Some(j.rev)
        && world.works.get(at).is_some_and(|w| {
            super::def::work(w.id).is_some_and(|d| in_keystones(d, w).is_some() && socket_cell(d, w.stone, j.socket) == Some(j.cell))
                && setter(w, j.socket).is_none()
                && (j.setter != Setter::Hand || w.hands_ready > 0)
        })
        && world.get_block(j.cell.0, j.cell.1, j.cell.2) == block::WORK_KEYSTONE;
    if !ok {
        log::error!("works: a judged Keystone at {:?} no longer matches its Work; nothing recorded", j.cell);
        return false;
    }
    let (socket, setter) = (j.socket, j.setter.clone());
    let seat = j.local.and_then(|(seat, _)| u8::try_from(seat).ok()).filter(|s| *s < super::state::MAX_LOCAL_SEATS);
    world.works.grow(at, |w| {
        match setter {
            Setter::Hand => {
                w.hands_ready -= 1;
                w.hands_used_keystones = w.hands_used_keystones.saturating_add(1);
            }
            Setter::Person(_) => {
                if let Some(seat) = seat {
                    w.socket_seats.push((socket, seat));
                }
            }
            Setter::Washed => {}
        }
        w.sockets.push((socket, setter));
    })
}

// ── The funnel, breaks and the restore ───────────────────────────────

/// Clear socket `index`'s setter in `w` (Removed): its seat record goes with it, and a villager hand it spent is
/// given back to the step's cap (fix round, review major: `hands_used_keystones` one fewer, never below zero), so a
/// Work whose Hand Keystone was taken out can always finish. The one body of [`keystone_left`] and [`reconcile`].
fn clear_setter(w: &mut SavedWork, index: u8) {
    if w.sockets.iter().any(|(i, s)| *i == index && *s == Setter::Hand) {
        w.hands_used_keystones = w.hands_used_keystones.saturating_sub(1);
    }
    w.sockets.retain(|(i, _)| *i != index);
    w.socket_seats.retain(|(i, _)| *i != index);
}

/// `World::set_block` wrote over a Keystone at `cell` with something else (any path: `/we`, a Creative break, a
/// received change): during its Work's Keystones step a Set socket there loses its setter (Removed), and a hand it
/// spent is given back ([`clear_setter`]). A Frozen setter stays (history). The only setter deletion outside
/// [`commit_setter`], the restore ([`reconcile`]) and the wash. Allocates nothing.
pub fn keystone_left(world: &mut World, cell: Cell) {
    let Some((at, index)) = socket_at(world, cell) else { return };
    let Some(w) = world.works.get(at) else { return };
    let Some(def) = super::def::work(w.id) else { return };
    if in_keystones(def, w).is_none() || setter(w, index).is_none() {
        return;
    }
    world.works.grow(at, |w| clear_setter(w, index));
}

/// Why a Survival break of the block at `cell` is refused, if it is: a Keystone in a Set or Frozen socket holds.
pub fn break_refusal(world: &World, cell: Cell) -> Option<&'static str> {
    if world.works.is_empty() || world.get_block(cell.0, cell.1, cell.2) != block::WORK_KEYSTONE {
        return None;
    }
    let (at, index) = socket_at(world, cell)?;
    let w = world.works.get(at)?;
    let def = super::def::work(w.id)?;
    let held = setter(w, index).is_some() && (in_keystones(def, w).is_some() || past_keystones(def, w));
    held.then_some(KEYSTONES_HOLD)
}

/// The restore's line for S9-5 (`works::save::reconcile`): in a Work's Keystones step, a Set socket whose cell is
/// resident and holds no Keystone loses its setter, and a hand it spent is given back ([`clear_setter`]; a
/// `--no-lend` session's break, say). A cell whose section is not resident is no evidence.
pub fn reconcile(world: &mut World) {
    let mut lost: Vec<(usize, u8)> = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        let Some(def) = super::def::work(w.id) else { continue };
        if in_keystones(def, w).is_none() {
            continue;
        }
        for (i, _) in &w.sockets {
            let Some(c) = socket_cell(def, w.stone, *i) else { continue };
            let (cx, cy, cz) = World::block_to_chunk(c.0, c.1, c.2);
            if world.chunk_for_block_read(cx, cy, cz).is_some() && world.get_block(c.0, c.1, c.2) != block::WORK_KEYSTONE {
                lost.push((at, *i));
            }
        }
    }
    for (at, index) in lost {
        world.works.grow(at, |w| clear_setter(w, index));
    }
}

// ── Villager hands and the step's end ────────────────────────────────

/// The most hands a step may have ready: `count - 1 - used` in the Keystones step, `hands - 1` in the Raise step
/// (plan §S9-5, review "New 1": the cap reserves the one required real participation).
pub fn hand_cap(def: &WorkDef, w: &SavedWork) -> Option<u8> {
    let step = def.stages.get(usize::from(w.stage))?.steps.get(usize::from(w.step))?;
    match step {
        StepDef::Keystones { count, .. } => Some(count.saturating_sub(1).saturating_sub(w.hands_used_keystones)),
        StepDef::Raise { hands } => Some(hands.saturating_sub(1)),
        _ => None,
    }
}

/// One works beat for the Keystones step (from the works phase, after the Build scan): each Work in a Keystones or
/// Raise step whose Place took a day mark since `last_hand_day` takes that day (`last_hand_day` moves to it), and
/// gains one villager hand, up to [`hand_cap`], only when the Place is alive at that first beat after the mark (the
/// works phase runs right after the Places phase that took the mark and measured Life: the mark came while it was
/// alive). A day whose mark found the place quiet gives no hand, however it does later that day (fix round, review
/// minor). Then each Work in its Keystones step whose sockets are all Set completes it ([`complete`]).
pub fn beat(world: &mut World, tick: u64) {
    let mut accrue: Vec<(usize, u32, u8)> = Vec::new();
    let mut done: Vec<usize> = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        if !w.under_way() {
            continue;
        }
        let Some(def) = super::def::work(w.id) else { continue };
        let Some(cap) = hand_cap(def, w) else { continue };
        if let Some(p) = world.places.places.get(&w.place).filter(|p| !p.removed() && p.incarnation == w.incarnation)
            && p.day_marked > w.last_hand_day
        {
            let ready = if p.alive() { w.hands_ready.saturating_add(1).min(cap) } else { w.hands_ready };
            accrue.push((at, p.day_marked, ready));
        }
        if let Some(count) = in_keystones(def, w)
            && w.sockets.iter().filter(|(i, _)| *i < count).count() >= usize::from(count)
        {
            done.push(at);
        }
    }
    for (at, day, ready) in accrue {
        world.works.grow(at, |w| {
            w.last_hand_day = day;
            w.hands_ready = ready;
        });
    }
    for at in done {
        complete(world, at, tick);
    }
}

/// The Keystones step of row `at` is done: "Set a keystone" (deed 2) for each Person setter's participant, once
/// each; the hands left unspent go; the step advances; a guest so named has lent the place a hand. The setters stay
/// (Frozen).
pub fn complete(world: &mut World, at: usize, tick: u64) {
    let Some(w) = world.works.get(at).cloned() else { return };
    let Some(def) = super::def::work(w.id) else { return };
    let mut who: Vec<WorkKey> = Vec::new();
    for (_, s) in &w.sockets {
        if let Setter::Person(k) = s
            && let Some(p) = keys::participant(&w, k)
            && !who.contains(&p)
        {
            who.push(p);
        }
    }
    let stage = w.stage;
    let day = super::build::place_day(world, &w);
    let written = who.clone();
    world.works.grow(at, |row| {
        for k in written {
            if row.deeds.len() < MAX_DEEDS && !row.deeds.contains(&(DEED_SET_KEYSTONE, stage, k.clone())) {
                row.deeds.push((DEED_SET_KEYSTONE, stage, k));
            }
        }
        row.hands_ready = 0;
        row.socket_seats.clear();
        super::build::advance(def, row);
        row.step_started_tick = tick;
        row.last_hand_day = day;
    });
    super::build::lent_a_hand(world, w.place, w.incarnation, &who);
    super::build::reindex(world);
}

/// What the Cornerstone window shows in a Keystones step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeystonesView {
    /// Sockets Set, of `count`.
    pub set: u8,
    pub count: u8,
    /// Sockets holding something else (each needs clearing).
    pub occupied: u8,
    /// A villager hand is ready AND the viewing seat may use it now: it has set a Person Keystone in this Work (as
    /// its participant or at its seat), so its next one would be the hand's (fix round, review minor).
    pub hand_ready: bool,
}

/// The Keystones step's view of the Work at row `at`, if it is in that step, for `viewer`: the raw key the window
/// was opened with (`Holder::key`) and its local seat. With no viewer, no hand is shown.
pub fn view(world: &World, at: usize, viewer: Option<(&WorkKey, usize)>) -> Option<KeystonesView> {
    view_as(world, at, viewer.map(|(raw, seat)| (raw, Some(seat))))
}

/// [`view`] for a joiner as the persona the server verified for it (`None`: keyless, no hand is shown).
pub fn view_joined(world: &World, at: usize, raw: Option<&WorkKey>) -> Option<KeystonesView> {
    view_as(world, at, raw.map(|raw| (raw, None)))
}

fn view_as(world: &World, at: usize, viewer: Option<(&WorkKey, Option<usize>)>) -> Option<KeystonesView> {
    let w = world.works.get(at)?;
    let def = super::def::work(w.id)?;
    let count = in_keystones(def, w)?;
    let occupied = (0..count).filter(|&i| state(world, at, i) == Some(SocketState::Occupied)).count() as u8;
    let hand_ready = w.hands_ready > 0
        && viewer.is_some_and(|(raw, seat)| keys::participant(w, raw).is_some_and(|p| has_set_person(w, &p, seat)));
    Some(KeystonesView { set: w.sockets.len() as u8, count, occupied, hand_ready })
}
