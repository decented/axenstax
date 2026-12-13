//! A Library's shelf: the drawings their makers chose to leave for anyone who comes (Spec W §3.7a, W16).
//!
//! This is the authority's side only: what a shelf holds, who may leave a drawing or take one down, and what a copy
//! from it is. The building, the window ([`view`], `works_shelf_game`) and the wire (`hosted_server::works_shelf`) call
//! it. They tell it about the Library through [`Library`], so nothing here reads a Work.
//!
//! - **One store of bodies.** A shelf holds rows ([`Drawing`]); the washed body each names lives in the Plan keep
//!   (`plan_keep::PlanKeep`, its 12 MiB share), so a drawing already behind a plaque costs nothing more, it outlives
//!   its last plaque, and its body goes when neither a plaque nor a shelf names it. The shelves themselves are part
//!   of the keep for that reason.
//! - **The proof** ([`proof`], native only): the maker's game signs the authority's fresh challenge with the Plan's
//!   own secret.
//! - **After the save.** A drawing left is held back until the caller's save commits: [`proof::leave`], then the
//!   save, then [`settle`] or [`withdraw`], all in one tick. Nothing lists or copies a drawing held back.
//! - **In a save** ([`save`]): `WorldSave` field 71.
//!
//! No rule here counts a copy, names a maker or ranks a drawing, and there is nothing to ask that would.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::places::state::PlaceKey;
use crate::plan::{PlanData, PlanLicense};
use crate::plan_mark::MarkKey;
use crate::plan_tables::DesignHash;
use crate::world::World;

#[cfg(not(target_arch = "wasm32"))]
pub mod proof;
pub mod save;
pub(crate) mod take;
pub(crate) mod view;

/// The drawings a lesser Library holds.
pub const LESSER_DRAWINGS: usize = 16;
/// The drawings a full Library holds.
pub const FULL_DRAWINGS: usize = 64;

/// One Place's shelf: its key, and its incarnation (a later Place at the same key is another Place).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ShelfAt {
    pub place: PlaceKey,
    pub incarnation: u32,
}

/// What the building says about a Place's Library now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Library {
    pub at: ShelfAt,
    /// A raised Library stands in the Place.
    pub standing: bool,
    /// The Place is alive (not quiet).
    pub alive: bool,
    /// [`LESSER_DRAWINGS`] or [`FULL_DRAWINGS`].
    pub capacity: usize,
}

/// One drawing on a shelf, as a save holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawing {
    /// The keep's marker of its washed body.
    pub body: [u8; 32],
    pub design: DesignHash,
    /// The maker's mark. `None` once the world has been exported, imported or forked.
    pub mark: Option<MarkKey>,
    /// The x-only key of the persona who left it, as the authority verified it. Never shown and never sent: it
    /// answers only whether the person asking is that person. `None` as `mark` is.
    pub maker: Option<[u8; 32]>,
    /// The designs it came after, oldest first, as far as their marks told this world.
    pub parents: Vec<DesignHash>,
}

/// Every shelf of a world, part of its Plan keep.
#[derive(Clone, Debug, Default)]
pub struct Shelves {
    /// By design hash, so a design is on a shelf once and no order of arrival is kept.
    rows: BTreeMap<ShelfAt, BTreeMap<DesignHash, Drawing>>,
    /// Runtime: drawings left whose save has not committed yet.
    held_back: BTreeSet<(ShelfAt, DesignHash)>,
    /// What a sleeping world loaded, saved back as it came (`save`).
    carried: Option<Option<crate::plan_tables::SavedTable>>,
    /// Runtime: the open challenges.
    #[cfg(not(target_arch = "wasm32"))]
    desk: proof::ShelfDesk,
}

impl Shelves {
    /// Does any shelf name the body under `marker`?
    pub(crate) fn names_body(&self, marker: &[u8; 32]) -> bool {
        self.rows.values().flat_map(BTreeMap::values).any(|d| d.body == *marker)
    }

    /// Only through `PlanKeep::shelve`, which stores the body.
    pub(crate) fn put(&mut self, at: ShelfAt, drawing: Drawing) {
        self.rows.entry(at).or_default().insert(drawing.design, drawing);
    }

    /// Only through `PlanKeep::unshelve`, which drops a body nothing names.
    pub(crate) fn remove(&mut self, at: ShelfAt, design: &DesignHash) -> Option<Drawing> {
        let shelf = self.rows.get_mut(&at)?;
        let drawing = shelf.remove(design)?;
        if shelf.is_empty() {
            self.rows.remove(&at);
        }
        self.held_back.remove(&(at, *design));
        Some(drawing)
    }

    /// The body under `marker` is gone: so are the drawings that named it.
    pub(crate) fn forget_body(&mut self, marker: &[u8; 32]) {
        for shelf in self.rows.values_mut() {
            shelf.retain(|_, d| d.body != *marker);
        }
        self.rows.retain(|_, shelf| !shelf.is_empty());
    }

    #[cfg(test)]
    pub(crate) fn open_challenges(&self) -> usize {
        self.desk.open_count()
    }

    fn count(&self, at: ShelfAt) -> usize {
        self.rows.get(&at).map_or(0, BTreeMap::len)
    }

    /// The drawing of `design`, whether or not its save has committed.
    fn any(&self, at: ShelfAt, design: &DesignHash) -> Option<&Drawing> {
        self.rows.get(&at)?.get(design)
    }

    /// The drawing of `design` on the shelf: its save has committed.
    fn shelved(&self, at: ShelfAt, design: &DesignHash) -> Option<&Drawing> {
        self.any(at, design).filter(|_| !self.held_back.contains(&(at, *design)))
    }
}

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
    /// The world's share for kept Plans, or the field's cap, is spent.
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
    /// The save after [`proof::leave`] failed, so the drawing was withdrawn.
    NotSaved,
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
    const CODES: [ShelfRefusal; 16] = {
        use ShelfRefusal::*;
        [
            NotKeptHere, NoLibrary, Quiet, Copy, NoMark, NotKeepable, AlreadyHere, ShelfFull, WorldFull, NotYours, Stale, Failed, NoNonce,
            NotOnShelf, NotAllowed, NotSaved,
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
            ShelfRefusal::WorldFull => "This world is keeping as many drawings as it can.",
            ShelfRefusal::NotYours => "This drawing wasn't made by you on this computer.",
            ShelfRefusal::Stale => "That check has run out. Try again.",
            ShelfRefusal::Failed => "That didn't check out.",
            ShelfRefusal::NoNonce => "That couldn't be checked just now. Try again.",
            ShelfRefusal::NotOnShelf => "That drawing isn't on the shelf.",
            ShelfRefusal::NotAllowed => "Only the person who left this, or this world's owner, can take it down.",
            ShelfRefusal::NotSaved => "This world couldn't be saved, so your drawing wasn't left.",
        }
    }
}

/// The shelf is this world's to read and change, and a Library stands over it.
fn open(world: &World, library: &Library) -> Result<(), ShelfRefusal> {
    if !world.plan_keep.keeps() {
        return Err(ShelfRefusal::NotKeptHere);
    }
    if !library.standing {
        return Err(ShelfRefusal::NoLibrary);
    }
    Ok(())
}

// ── Leaving ──────────────────────────────────────────────────────────

/// A Plan judged fit to leave: its row and its body's bytes.
struct Fit {
    drawing: Drawing,
    bytes: Box<[u8]>,
}

/// Rules 1, 7 and 8 — may `plan` be left at `library` by `persona`, all but the proof? Asked when the challenge is
/// opened and again when it is answered.
///
/// `plan` is the Plan its maker holds, as a Master. A body that arrived from a joined seat has no Master bit (it
/// travels in file form), so the wire sets it from what the seat says it holds. That is safe: the bit only gives a
/// copy's holder the right words early, and the signature is what decides.
fn judge(
    world: &World,
    ecs: &hecs::World,
    library: &Library,
    plan: &PlanData,
    persona: [u8; 32],
) -> Result<Fit, ShelfRefusal> {
    open(world, library)?;
    if !library.alive {
        return Err(ShelfRefusal::Quiet);
    }
    if !plan.is_master {
        return Err(ShelfRefusal::Copy);
    }
    let mark = plan.mark.ok_or(ShelfRefusal::NoMark)?;
    let award = crate::plan_wash::washed(plan);
    if plan.marker.is_some() || !crate::plan_wash::is_keepable(&award, crate::plan_wash::blocks()) {
        return Err(ShelfRefusal::NotKeepable);
    }
    let design = crate::plan_wash::design_hash(&award);
    let row = world.plan_tables.marks.get(&mark);
    if row.is_some_and(|row| row.design_hash != design) {
        return Err(ShelfRefusal::Failed);
    }
    let shelves = world.plan_keep.shelves();
    if shelves.any(library.at, &design).is_some() {
        return Err(ShelfRefusal::AlreadyHere);
    }
    if !has_room(world, library) {
        return Err(ShelfRefusal::ShelfFull);
    }
    crate::plan_keep::would_fit(world, ecs, plan).map_err(|r| match r {
        crate::plan_keep::KeepRefusal::KeepFull => ShelfRefusal::WorldFull,
        crate::plan_keep::KeepRefusal::DesignTooLong => ShelfRefusal::NotKeepable,
    })?;
    let parents = row.map_or_else(Vec::new, |row| row.ancestors.iter().flatten().map(|(hash, _)| *hash).collect());
    let body = crate::plan::marker(&award);
    let drawing = Drawing { body, design, mark: Some(mark), maker: Some(persona), parents };
    if !save::fits(shelves, library.at, &drawing) {
        return Err(ShelfRefusal::WorldFull);
    }
    Ok(Fit { drawing, bytes: crate::plan_keep::bytes_for(&award, &body) })
}

/// A drawing [`proof::leave`] took that waits for its save. Hand it to [`settle`] or [`withdraw`] in the same tick.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "save the world, then settle or withdraw the drawing"]
pub struct Left {
    pub at: ShelfAt,
    pub design: DesignHash,
}

fn hold_back(world: &mut World, at: ShelfAt, fit: Fit) -> Left {
    let design = fit.drawing.design;
    world.plan_keep.shelve(at, fit.drawing, fit.bytes);
    world.plan_keep.shelves_mut().held_back.insert((at, design));
    Left { at, design }
}

/// Rule 9 — the save that holds the drawing committed: it is on the shelf.
pub fn settle(world: &mut World, left: Left) {
    world.plan_keep.shelves_mut().held_back.remove(&(left.at, left.design));
}

/// Rule 9 — that save failed: the drawing was never left. The maker is told [`ShelfRefusal::NotSaved`].
pub fn withdraw(world: &mut World, left: Left) {
    world.plan_keep.unshelve(left.at, &left.design);
}

// ── Taking down ──────────────────────────────────────────────────────

/// Who asks for a drawing to come down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remover {
    /// The world's owner, whose computer keeps it.
    Owner,
    /// A persona the authority verified.
    Persona([u8; 32]),
}

/// A drawing taken down, kept only so that a save that fails can put it back ([`put_back`]).
#[derive(Debug)]
pub struct TakenDown {
    at: ShelfAt,
    drawing: Drawing,
    bytes: Box<[u8]>,
}

/// Rule 5 — the owner, or the persona recorded with the drawing, takes it down. New copies stop at once. Copies
/// already taken, buildings and later drawings are items and blocks of their own and are not touched. Founding the
/// Place gives nobody this right. A maker whose persona is not the recorded one proves it instead
/// ([`proof::take_down`]). Allowed while the Place is quiet or its Library broken: the maker's no does not wait.
pub fn take_down(world: &mut World, at: ShelfAt, design: &DesignHash, who: Remover) -> Result<TakenDown, ShelfRefusal> {
    if !world.plan_keep.keeps() {
        return Err(ShelfRefusal::NotKeptHere);
    }
    let drawing = world.plan_keep.shelves().shelved(at, design).ok_or(ShelfRefusal::NotOnShelf)?;
    let allowed = match who {
        Remover::Owner => true,
        Remover::Persona(p) => drawing.maker == Some(p),
    };
    if !allowed {
        return Err(ShelfRefusal::NotAllowed);
    }
    remove(world, at, design)
}

fn remove(world: &mut World, at: ShelfAt, design: &DesignHash) -> Result<TakenDown, ShelfRefusal> {
    let (drawing, bytes) = world.plan_keep.unshelve(at, design).ok_or(ShelfRefusal::NotOnShelf)?;
    Ok(TakenDown { at, drawing, bytes })
}

/// The save after a drawing came down failed: it is on the shelf as it was.
pub fn put_back(world: &mut World, taken: TakenDown) {
    world.plan_keep.shelve(taken.at, taken.drawing, taken.bytes);
}

// ── Looking and copying ──────────────────────────────────────────────

/// One drawing as a visitor sees it (rule 4): no maker, no number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub design: DesignHash,
    /// The two words of its design.
    pub name: String,
    /// The two words of the design it came after, when this world knows it.
    pub after: Option<String>,
    /// The person looking left this one, so they may take it down.
    pub yours: bool,
}

/// Every drawing on the shelf, by name and then by design, so the order says nothing about the drawings or the
/// people. `viewer` is the looking persona, if it is signed in.
pub fn list(world: &World, library: &Library, viewer: Option<&[u8; 32]>) -> Result<Vec<Listed>, ShelfRefusal> {
    open(world, library)?;
    let shelves = world.plan_keep.shelves();
    let mut out: Vec<Listed> = shelves
        .rows
        .get(&library.at)
        .into_iter()
        .flat_map(BTreeMap::values)
        .filter(|d| !shelves.held_back.contains(&(library.at, d.design)))
        .map(|d| Listed {
            design: d.design,
            name: crate::plan_wash::name_of(&d.design),
            after: d.parents.last().map(crate::plan_wash::name_of),
            yours: viewer.is_some() && d.maker.as_ref() == viewer,
        })
        .collect();
    out.sort_by(|a, b| (&a.name, a.design).cmp(&(&b.name, b.design)));
    Ok(out)
}

/// Has the shelf at `library` room for another drawing?
pub fn has_room(world: &World, library: &Library) -> bool {
    world.plan_keep.shelves().count(library.at) < library.capacity.min(FULL_DRAWINGS)
}

/// What a copy costs here (rule 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Price {
    Free,
    /// The usual 1 Blueprint Paper, while the place is quiet.
    OnePaper,
}

/// Rule 7 — the price of a copy at `library` now.
pub fn price(library: &Library) -> Price {
    if library.alive { Price::Free } else { Price::OnePaper }
}

/// What names the drawing of `design` on `library`'s shelf now: its kept body's marker and its maker's mark. The cheap
/// half of [`kept`], for a recheck.
pub fn named(world: &World, library: &Library, design: &DesignHash) -> Result<([u8; 32], Option<MarkKey>), ShelfRefusal> {
    open(world, library)?;
    let drawing = world.plan_keep.shelves().shelved(library.at, design).ok_or(ShelfRefusal::NotOnShelf)?;
    Ok((drawing.body, drawing.mark))
}

/// The kept body of the drawing of `design`, checked as at every use, and its maker's mark: what a copy is made from. A
/// joined seat's copy is made from it by the wire's own rules (`plan_copy::joined_copy`). A body that fails its check is
/// dropped with everything that names it.
pub fn kept(world: &mut World, library: &Library, design: &DesignHash) -> Result<(PlanData, Option<MarkKey>), ShelfRefusal> {
    let (marker, mark) = named(world, library, design)?;
    let body = world.plan_keep.stored(&marker).and_then(|blob| crate::plan_copy::checked(blob, marker));
    if body.is_none() {
        world.plan_keep.drop_body(&marker);
    }
    Ok((body.ok_or(ShelfRefusal::NotOnShelf)?, mark))
}

/// Rules 2 and 3 — the copy a visitor takes of the drawing of `design`: the kept body, checked as at every use, its
/// chain rebuilt from design hashes as a plaque copy's is, carrying the maker's mark when this world vouches for it.
/// It is no Master, so it is never sold as one and never left on a shelf, and it may be the parent of a new capture
/// (`PlanData::may_be_parent`). A building made from it, and that building's plaque, are ordinary ones.
///
/// The caller takes [`price`], and asks the host's refused marks first as a plaque copy does (`refused_marks`).
pub fn copy_source(world: &mut World, library: &Library, design: &DesignHash) -> Result<PlanData, ShelfRefusal> {
    let (body, mark) = kept(world, library, design)?;
    let mut copy = crate::plan_copy::with_mark(world, mark, body);
    copy.license = PlanLicense::LibraryCopy;
    Ok(copy)
}

// ── A Place that ended ───────────────────────────────────────────────

fn stands(world: &World, at: &ShelfAt) -> bool {
    world.places.places.get(&at.place).is_some_and(|p| p.incarnation == at.incarnation)
}

/// The Places that hold a shelf and are in the table now, for [`drop_ended`] after something that may expire one.
pub fn shelved_places(world: &World) -> Vec<ShelfAt> {
    world.plan_keep.shelves().rows.keys().filter(|at| stands(world, at)).copied().collect()
}

/// Drop the shelf of each of `before` whose Place has since been forgotten (a broken Hearth past its kept days,
/// `Places::expire_removed`). Without this, drawings in a Place that no longer exists would fill the world's share
/// for ever, with no Library that could show them. A shelf is dropped for no other reason: not a quiet place, not a
/// broken Library, and not a Places table that failed to load.
pub fn drop_ended(world: &mut World, before: &[ShelfAt]) {
    for &at in before {
        if stands(world, &at) || !world.plan_keep.keeps() {
            continue;
        }
        let designs: Vec<DesignHash> =
            world.plan_keep.shelves().rows.get(&at).into_iter().flat_map(BTreeMap::keys).copied().collect();
        for design in designs {
            world.plan_keep.unshelve(at, &design);
        }
    }
}
