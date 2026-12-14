//! Tier 3 S9-8 — the Work Plaque, thanks, Ribbons and garlands, at local seats (plan §S9-8; Spec W §4.2, §4.3).
//!
//! - **The body** ([`view_body`]): the one pure function both routes use (the local window here, S9-9's joined
//!   `WorkBody`). The Work's name, its finished day, a size line and the deed lines, every person through
//!   [`super::names::label`] at display, at most [`NAMES_A_LINE`] names a line and then "and others". A bundled
//!   design reads "A work of the old builders"; a lesser Work "<chooser> and the hands of the village"; a washed Work
//!   (no deed left) "Raised by the people of this place." The thanks page only for the viewer's own participant, and
//!   an [`Offer`] (the persons it may thank and the parts, with the row's `rev`).
//! - **Thanks** ([`thank`]): one per giver participant per Work, to another person on the deed list, for one part
//!   (a stage of the Work); final. Committed inside the seat's sign-in check (`persona_bound::commit_at`, seat 0's key
//!   from the binding it is handed), against the row and `rev` the window was opened on, and only if it `fits`.
//!   Field 69 keeps keys, a part and a day: no name.
//! - **Ribbons** ([`place_ribbon`]): "Hang a ribbon" arms the seat ([`RibbonArm`]); the next place-use writes block
//!   392 and its row `(cell, giver)` in one function. One per thanks; broken by any path, the `World::set_block`
//!   funnel ([`ribbon_gone`]) drops the row, so it can be hung again. Its window reads the giver's label when it opens.
//! - **Garlands** ([`Garlands`], owner call 3): a runtime set of participants per Work, given once each per session by
//!   someone not on the deed list; never saved, checkpointed, sent or digested; at most [`GARLANDS_DRAWN`] drawn.
//! - **The light** ([`lights`]): a local seat within [`LIGHT_REACH`] blocks of a plaque with a thanks to it waiting
//!   (no Ribbon hung for it yet).
//! - **Reconcile** ([`reconcile`]): a Ribbon row whose cell (its chunk loaded) holds no Ribbon is dropped.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;

use super::holder::{Holder, WorkRef};
use super::names::{label, Route};
use super::state::{SavedWork, Thanks, WorkKey};
use crate::block;
use crate::persona_bound::{self, Stamp};
use crate::places::state::Cell;
use crate::world::World;

/// How near a seat's feet must be to a plaque to see its light (Spec W §4.3, F11: 8.0 lights, 8.01 does not).
pub const LIGHT_REACH: f32 = 8.0;
/// Names on one deed line, at most; then "and others".
pub const NAMES_A_LINE: usize = 16;
pub const AND_OTHERS: &str = "and others";
/// The first line of a bundled design's plaque.
pub const OLD_BUILDERS: &str = "A work of the old builders";
/// A washed Work's plaque (fork, export, import): nobody is named.
pub const RAISED_BY_THE_PEOPLE: &str = "Raised by the people of this place.";
/// A Ribbon with no record (a fork or an archive import keeps the block, not the row).
pub const A_RIBBON: &str = "A ribbon.";
/// Garlands drawn on a plaque, at most.
pub const GARLANDS_DRAWN: usize = 8;
/// Garland givers kept per Work for the session, at most (Spec W §4.3: a count capped at 255).
pub const GARLANDS_HELD: usize = 255;

/// One thanks on the receiver's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThanksLine {
    /// The giver's key: a Ribbon is armed with it.
    pub from: WorkKey,
    /// "Thanks from <label>, for the <part>, on day <day>."
    pub text: String,
    /// Its Ribbon is hanging.
    pub hung: bool,
}

/// What the viewer may thank: the people on the deed list, a home player among them (never itself, never `Someone`)
/// and the Work's parts, against the row's `rev`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub rev: u32,
    pub to: Vec<(WorkKey, String)>,
    pub parts: Vec<(u8, String)>,
}

/// The plaque's window, as one viewer sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkBody {
    pub name: String,
    pub finished_day: Option<u32>,
    pub size_line: String,
    pub lines: Vec<String>,
    /// The viewer's own thanks received (empty for no viewer).
    pub thanks: Vec<ThanksLine>,
    pub offer: Option<Offer>,
    /// Garlands drawn (at most [`GARLANDS_DRAWN`]; never shown as a number).
    pub garlands: usize,
    /// The viewer is not on the deed list and has given no garland this session.
    pub may_garland: bool,
}

/// Why a thanks was not left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThanksRefusal {
    /// The Work changed since the window opened.
    LookAgain,
    /// The seat signed in as someone else.
    SignedIn,
    /// The giver is not on the deed list.
    NotYours,
    /// The giver has left its thanks.
    Given,
    /// Not someone (or a part) this giver may thank.
    NotThankable,
    /// The field has no room.
    NoRoom,
    /// A joiner with no verified key (S9-9 piece 2b): it counts for nothing.
    Keyless,
}

impl ThanksRefusal {
    pub fn line(self) -> &'static str {
        match self {
            Self::LookAgain => "The plaque changed. Open it again.",
            Self::SignedIn => "You signed in as someone else. Open it again.",
            Self::NotYours => "Only the people on the plaque leave thanks here.",
            Self::Given => "You have left your thanks for this Work.",
            Self::NotThankable => "Pick someone else on the plaque.",
            Self::NoRoom => super::table::NO_ROOM_AT_THE_PLAQUE,
            Self::Keyless => KEYLESS,
        }
    }
}

/// A keyless joiner's thanks or Ribbon.
pub const KEYLESS: &str = "Sign in to leave thanks.";

/// Why a Ribbon was not hung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RibbonRefusal {
    LookAgain,
    SignedIn,
    /// No thanks from that giver to this seat's person.
    NotYours,
    /// Its Ribbon is hanging already.
    Hung,
    /// The cell is not empty or not in the world.
    NotHere,
    ForeignPlot,
    Commons,
    NoRoom,
    /// The world takes no edits from this seat (Adventure, a read-only world): `PlayMode::can_edit_world`.
    NoEdit,
    /// Aimed at a track or a cable: they are not a surface to hang from (the ordinary placement rule).
    OnRail,
    /// A joiner with no verified key.
    Keyless,
}

/// The ordinary edit gate a Ribbon goes through (S9-9 carry-in): Creative (no Plot rule), whether the world takes
/// edits from the seat at all, and the block the Use aimed at (the Ribbon hangs beside it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RibbonEdit {
    pub creative: bool,
    pub edit: bool,
    pub on: Cell,
}

impl RibbonRefusal {
    pub fn line(self) -> &'static str {
        match self {
            Self::LookAgain => "The plaque changed. Open it again.",
            Self::SignedIn => "You signed in as someone else. Open it again.",
            Self::NotYours => "That thanks is not yours to hang.",
            Self::Hung => "That ribbon is hanging already.",
            Self::NotHere => "A ribbon hangs in an empty space.",
            Self::ForeignPlot => "This land belongs to another player.",
            Self::Commons => "Ribbons are not hung on the Commons.",
            Self::NoRoom => super::table::NO_ROOM_AT_THE_PLAQUE,
            Self::NoEdit => "You can't change this world.",
            Self::OnRail => "You can't build on a track or a cable.",
            Self::Keyless => KEYLESS,
        }
    }
}

/// Why a garland was not left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GarlandRefusal {
    LookAgain,
    SignedIn,
    /// On the deed list: they leave a thanks instead.
    OnTheList,
    /// One a session.
    Given,
}

impl GarlandRefusal {
    pub fn line(self) -> &'static str {
        match self {
            Self::LookAgain => "The plaque changed. Open it again.",
            Self::SignedIn => "You signed in as someone else. Open it again.",
            Self::OnTheList => "The people on the plaque leave thanks instead.",
            Self::Given => "You have left a garland here.",
        }
    }
}

/// A seat armed to hang the Ribbon of `from`'s thanks: the plaque window's holder and the giver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonArm {
    pub holder: Holder,
    pub from: WorkKey,
}

impl RibbonArm {
    /// Is the seat still armed this frame: the holder still holds (same stamp, visit, stone and Work, alive), the
    /// Work's row is still at the revision the window was opened on (S9-9 carry-in: a thanks or any change since
    /// drops it), and the thanks is still there. A new window at the same seat drops the arm where it opens
    /// (`GameState::open_work_plaque`, `open_work_stone`); another seat's window never does.
    pub fn holds(&self, world: &World, seat: usize, visit: u64, dead: bool) -> bool {
        self.holder.holds(world, seat, visit, dead)
            && row_of(world, &self.holder).is_some_and(|at| world.works.rev(at) == self.holder.rev)
            && row_of(world, &self.holder).and_then(|at| world.works.get(at)).is_some_and(|w| w.thanks.iter().any(|t| t.from == self.from))
    }
}

/// Who gave a garland: a participant (once per session), or a keyless joiner by its connection's visit (S9-9 piece
/// 2b: once per visit; the slot and the attach generation of the connection, never a person).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Giver {
    Key(WorkKey),
    Joined { slot: usize, generation: u32 },
}

/// The garlands of this session: per Work, who gave one (at most [`GARLANDS_HELD`]).
#[derive(Clone, Debug, Default)]
pub struct Garlands(BTreeMap<WorkRef, BTreeSet<Giver>>);

impl Garlands {
    /// Empty (world close).
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// `key` gives `work` a garland: `false` when it has given one this session (or the set is full).
    pub fn give(&mut self, work: WorkRef, key: WorkKey) -> bool {
        self.give_as(work, Giver::Key(key))
    }

    /// `giver` gives `work` a garland: `false` when it has given one (this session, or this visit) or the set is full.
    pub fn give_as(&mut self, work: WorkRef, giver: Giver) -> bool {
        let set = self.0.entry(work).or_default();
        set.len() < GARLANDS_HELD && set.insert(giver)
    }

    /// Has `key` given `work` one this session?
    pub fn gave(&self, work: WorkRef, key: &WorkKey) -> bool {
        self.gave_as(work, &Giver::Key(key.clone()))
    }

    /// Has `giver` given `work` one?
    pub fn gave_as(&self, work: WorkRef, giver: &Giver) -> bool {
        self.0.get(&work).is_some_and(|s| s.contains(giver))
    }

    /// Garlands drawn on `work`'s plaque.
    pub fn drawn(&self, work: WorkRef) -> usize {
        self.0.get(&work).map_or(0, BTreeSet::len).min(GARLANDS_DRAWN)
    }
}

fn work_ref(w: &SavedWork) -> WorkRef {
    WorkRef { place: w.place, incarnation: w.incarnation, id: w.id }
}

fn row_of(world: &World, holder: &Holder) -> Option<usize> {
    let w = holder.work?;
    world.works.find(w.place, w.incarnation, w.id)
}

/// The plaque cell of a raised Work.
pub fn plaque_cell(w: &SavedWork) -> Option<Cell> {
    if w.under_way() {
        return None;
    }
    plaque_cell_of(w.id, w.stone)
}

/// Where Work `id`'s plaque stands for a stone at `stone` (its def's offset), raised or not (S9-9: the joined client
/// reads it from `PlaceView.works`).
pub fn plaque_cell_of(id: u8, stone: Cell) -> Option<Cell> {
    let p = super::def::work(id)?.plaque;
    Some((stone.0 + i32::from(p[0]), stone.1 + i32::from(p[1]), stone.2 + i32::from(p[2])))
}

/// The raised Work whose plaque stands at `cell`.
pub fn at_plaque(world: &World, cell: Cell) -> Option<usize> {
    if world.get_block(cell.0, cell.1, cell.2) != block::WORK_PLAQUE {
        return None;
    }
    (0..world.works.len()).find(|&at| world.works.get(at).and_then(plaque_cell) == Some(cell))
}

/// "the <stage>" for part `part` of `w`'s Work.
fn part_name(w: &SavedWork, part: u8) -> Option<String> {
    super::def::work(w.id)?.stages.get(usize::from(part)).map(|s| s.name.to_lowercase())
}

/// Is `key` on `w`'s deed list?
fn on_list(w: &SavedWork, key: &WorkKey) -> bool {
    w.deeds.iter().any(|d| d.2 == *key)
}

/// The deed lines: one per kind (Laid per stage), names in the order the deeds happened, a person once a line.
fn deed_lines(world: &World, w: &SavedWork, route: Route) -> Vec<String> {
    let mut groups: Vec<((u8, u8), Vec<&WorkKey>)> = Vec::new();
    for (kind, part, key) in &w.deeds {
        let g = (*kind, if *kind == super::build::DEED_LAID { *part } else { 0 });
        let at = match groups.iter().position(|(k, _)| *k == g) {
            Some(at) => at,
            None => {
                groups.push((g, Vec::new()));
                groups.len() - 1
            }
        };
        if !groups[at].1.contains(&key) {
            groups[at].1.push(key);
        }
    }
    groups.sort_by_key(|(g, _)| *g);
    groups
        .into_iter()
        .filter_map(|((kind, part), keys)| {
            let head = match kind {
                0 => "Chose it".to_string(),
                1 => format!("Laid the {}", part_name(w, part)?),
                2 => "Set a keystone".to_string(),
                3 => "Grew the garden".to_string(),
                4 => "Worked the winch".to_string(),
                5 => "At the raising".to_string(),
                _ => return None,
            };
            let mut names: Vec<String> = keys.iter().take(NAMES_A_LINE).map(|k| label(world, w.place, k, route)).collect();
            if keys.len() > NAMES_A_LINE {
                names.push(AND_OTHERS.to_string());
            }
            Some(format!("{head}: {}", names.join(", ")))
        })
        .collect()
}

/// What `giver` (a participant) may thank in row `at`, if anything: it is on the deed list of a raised Work and has
/// left no thanks there.
pub fn offer(world: &World, at: usize, giver: &WorkKey) -> Option<Offer> {
    let w = world.works.get(at)?;
    if w.under_way() || !on_list(w, giver) || w.thanks.iter().any(|t| t.from == *giver) {
        return None;
    }
    let mut to: Vec<(WorkKey, String)> = Vec::new();
    for (_, _, k) in &w.deeds {
        if *k != WorkKey::Someone && k != giver && !to.iter().any(|(t, _)| t == k) {
            to.push((k.clone(), label(world, w.place, k, Route::Local)));
        }
    }
    // Named people first; then the home players, whoever is at seat 0 before the sofa seats.
    to.sort_by_key(|(k, _)| match k {
        WorkKey::Npub(_) => 0,
        WorkKey::Seat(seat) => 2 + *seat,
        WorkKey::Home | WorkKey::Someone => 1,
    });
    // S9-9 carry-in — two people with one label stay told apart in the picker: "Bea (1)", "Bea (2)", in deed order.
    let labels: Vec<String> = to.iter().map(|(_, l)| l.clone()).collect();
    for (i, (_, l)) in to.iter_mut().enumerate() {
        if labels.iter().filter(|o| **o == labels[i]).count() > 1 {
            let n = labels[..=i].iter().filter(|o| **o == labels[i]).count();
            *l = format!("{} ({n})", labels[i]);
        }
    }
    let stages = super::def::work(w.id).map_or(0, |d| d.stages.len());
    let parts = (0..stages).filter_map(|p| u8::try_from(p).ok()).filter_map(|p| Some((p, part_name(w, p)?))).collect();
    Some(Offer { rev: world.works.rev(at)?, to, parts })
}

/// The plaque of row `at` as `viewer` (a participant, or none) sees it, read on `route`.
pub fn view_body(world: &World, at: usize, viewer: Option<&WorkKey>, route: Route) -> Option<WorkBody> {
    let w = world.works.get(at)?;
    let def = super::def::work(w.id)?;
    let mut lines = vec![OLD_BUILDERS.to_string()];
    if w.deeds.is_empty() {
        lines.push(RAISED_BY_THE_PEOPLE.to_string());
    } else {
        if w.size == super::raise::SIZE_LESSER
            && let Some((_, _, chooser)) = w.deeds.iter().find(|d| d.0 == super::pick::DEED_CHOSE)
        {
            lines.push(format!("{} and the hands of the village", label(world, w.place, chooser, route)));
        }
        lines.extend(deed_lines(world, w, route));
    }
    let thanks = viewer
        .map(|v| {
            w.thanks
                .iter()
                .filter(|t| t.to == *v)
                .map(|t| ThanksLine {
                    from: t.from.clone(),
                    text: format!(
                        "Thanks from {}, for the {}, on day {}.",
                        label(world, w.place, &t.from, route),
                        part_name(w, t.part).unwrap_or_default(),
                        t.day
                    ),
                    hung: w.ribbons.iter().any(|(_, g)| *g == t.from),
                })
                .collect()
        })
        .unwrap_or_default();
    let work = work_ref(w);
    let size_line = match w.size {
        0 => "Still being raised.",
        super::raise::SIZE_LESSER => "A lesser raising.",
        _ => "A full raising.",
    };
    Some(WorkBody {
        name: def.name.clone(),
        finished_day: w.finished_day,
        size_line: size_line.to_string(),
        lines,
        thanks,
        offer: viewer.and_then(|v| offer(world, at, v)),
        garlands: world.works_garlands.drawn(work),
        may_garland: viewer.is_some_and(|v| !w.under_way() && !on_list(w, v) && !world.works_garlands.gave(work, v)),
    })
}

/// What a thanks commit is named.
const THANK_WHAT: &str = "works::plaque::thank";

/// Local seat `seat` leaves its thanks to `to` for `part`, on `day`, from the plaque window `holder` opened. Inside
/// the seat's sign-in check: the Work and its `rev` must be the window's, the giver (the key the commit is handed,
/// through the participant rule; an unbound home credit binds to a proven persona first, `keys::acting`, `owner`
/// the world's saved owner) must be on the deed list with no thanks left, `to` must be in its offer and `part` one
/// of the Work's parts, and the thanks must fit the field ([`thank_core`]).
pub fn thank(
    world: &mut World,
    seat: usize,
    holder: &Holder,
    to: &WorkKey,
    part: u8,
    day: u32,
    owner: impl FnOnce() -> Option<String>,
) -> Result<(), ThanksRefusal> {
    persona_bound::commit_at(seat, holder.stamp, THANK_WHAT, |persona| {
        if holder.work.is_none() || !holder.sees(world) {
            return Err(ThanksRefusal::LookAgain);
        }
        let at = row_of(world, holder).ok_or(ThanksRefusal::LookAgain)?;
        let raw = super::keys::local(seat, persona);
        let owner = if world.works.get(at).is_some_and(|w| w.home_as.is_none()) { owner() } else { None };
        thank_core(world, at, &raw, true, owner.as_deref(), to, part, day)
    })
    .unwrap_or(Err(ThanksRefusal::SignedIn))
}

/// A joiner leaves its thanks (S9-9 piece 2b): in row `at`, still at the revision `rev` its offer was made on (a
/// wash, a restore or any change since answers `LookAgain`), as `key`, the key the server verified for it
/// (`keys::joiner`; none: a keyless joiner counts for nothing). A joiner never binds the home credit
/// (`keys::acting` with no home bind). The rest is the local seat's rule ([`thank_core`]).
#[allow(clippy::too_many_arguments)]
pub fn thank_joined(world: &mut World, at: usize, rev: Option<u32>, key: Option<&WorkKey>, to: &WorkKey, part: u8, day: u32) -> Result<(), ThanksRefusal> {
    let key = key.ok_or(ThanksRefusal::Keyless)?;
    if rev.is_none() || world.works.rev(at) != rev {
        return Err(ThanksRefusal::LookAgain);
    }
    thank_core(world, at, key, false, None, to, part, day)
}

/// The one thanks rule, whoever acts: `raw` through `keys::acting` (a local seat may bind the home credit, a joiner
/// never), on the deed list with no thanks left, `to` and `part` in its offer, and the field must have room.
#[allow(clippy::too_many_arguments)]
fn thank_core(world: &mut World, at: usize, raw: &WorkKey, local_seat: bool, owner: Option<&str>, to: &WorkKey, part: u8, day: u32) -> Result<(), ThanksRefusal> {
    let giver = super::keys::acting(&mut world.works, at, raw, local_seat, owner).ok_or(ThanksRefusal::NotYours)?;
    let w = world.works.get(at).ok_or(ThanksRefusal::LookAgain)?;
    if !on_list(w, &giver) {
        return Err(ThanksRefusal::NotYours);
    }
    if w.thanks.iter().any(|t| t.from == giver) {
        return Err(ThanksRefusal::Given);
    }
    let offer = offer(world, at, &giver).ok_or(ThanksRefusal::NotThankable)?;
    if !offer.to.iter().any(|(k, _)| k == to) || !offer.parts.iter().any(|(p, _)| *p == part) {
        return Err(ThanksRefusal::NotThankable);
    }
    let thanks = Thanks { from: giver, to: to.clone(), part, day };
    world.works.append(at, |w| w.thanks.push(thanks)).map_err(|_| ThanksRefusal::NoRoom)
}

/// What a Ribbon commit is named.
const RIBBON_WHAT: &str = "works::plaque::place_ribbon";

/// Whose Plot rule a Ribbon's cell is judged by: a local seat's, or a joiner's verified npub (none: a guest).
#[derive(Clone, Copy, Debug)]
enum PlotRule<'a> {
    Seat(usize),
    Npub(Option<&'a str>),
}

/// The ordinary edit gate, before anything else: the world takes edits from this seat, and the aimed block is no
/// track or cable.
fn edit_gate(world: &World, gate: RibbonEdit) -> Result<(), RibbonRefusal> {
    if !gate.edit {
        return Err(RibbonRefusal::NoEdit);
    }
    if matches!(world.get_block(gate.on.0, gate.on.1, gate.on.2), crate::rail::TRACK | block::CABLE | block::CABLE_LIT) {
        return Err(RibbonRefusal::OnRail);
    }
    Ok(())
}

/// The one Ribbon writer: local seat `seat`, armed with `arm`, hangs it at `cell` (its next place-use). Inside the
/// seat's sign-in check: the Work must still be the arm's; the seat's person (the key the commit is handed, through
/// the participant rule) must be the receiver of a thanks from `arm.from` whose Ribbon is not hanging; the cell must
/// be empty, in the world and loaded, outside another's Plot (Survival) and outside a Commons, and the seat must pass
/// the ordinary edit gate (`gate`: the world takes its edits, the aimed block is no track or cable); then the row is
/// recorded if it fits, and only then the block is written ([`ribbon_core`]).
pub fn place_ribbon(world: &mut World, seat: usize, arm: &RibbonArm, cell: Cell, gate: RibbonEdit) -> Result<(), RibbonRefusal> {
    edit_gate(world, gate)?;
    persona_bound::commit_at(seat, arm.holder.stamp, RIBBON_WHAT, |persona| {
        let at = row_of(world, &arm.holder).ok_or(RibbonRefusal::LookAgain)?;
        ribbon_core(world, at, &super::keys::local(seat, persona), &arm.from, cell, gate.creative, PlotRule::Seat(seat))
    })
    .unwrap_or(Err(RibbonRefusal::SignedIn))
}

/// A joiner hangs the Ribbon of `from`'s thanks at `cell` (S9-9 piece 2b): in row `at`, still at the revision `rev`
/// its offer was made on, as `key` (the key the server verified; none counts for nothing), through the same edit
/// gate a local seat passes (the server's play mode, the aimed block) and the joiner's own Plot rule (its npub).
pub fn place_ribbon_joined(world: &mut World, at: usize, rev: Option<u32>, key: Option<&WorkKey>, from: &WorkKey, cell: Cell, gate: RibbonEdit) -> Result<(), RibbonRefusal> {
    edit_gate(world, gate)?;
    let key = key.ok_or(RibbonRefusal::Keyless)?;
    if rev.is_none() || world.works.rev(at) != rev {
        return Err(RibbonRefusal::LookAgain);
    }
    let npub = match key {
        WorkKey::Npub(n) => Some(n.as_str()),
        _ => None,
    };
    ribbon_core(world, at, key, from, cell, gate.creative, PlotRule::Npub(npub))
}

/// The one Ribbon rule, whoever hangs it: `raw` (through the participant rule) receives a thanks from `from` whose
/// Ribbon is not hanging; the cell is empty, in the world and loaded, outside another's Plot (outside Creative) and
/// outside a Commons; the row is recorded if it fits, and only then the block is written.
fn ribbon_core(world: &mut World, at: usize, raw: &WorkKey, from: &WorkKey, cell: Cell, creative: bool, plot: PlotRule<'_>) -> Result<(), RibbonRefusal> {
    let w = world.works.get(at).ok_or(RibbonRefusal::LookAgain)?;
    let me = super::keys::participant(w, raw).ok_or(RibbonRefusal::NotYours)?;
    if !w.thanks.iter().any(|t| t.from == *from && t.to == me) {
        return Err(RibbonRefusal::NotYours);
    }
    if w.ribbons.iter().any(|(_, g)| g == from) {
        return Err(RibbonRefusal::Hung);
    }
    let (cx, cy, cz) = World::block_to_chunk(cell.0, cell.1, cell.2);
    if !(0..crate::world::WORLD_HEIGHT).contains(&cell.1)
        || world.chunk_for_block_read(cx, cy, cz).is_none()
        || world.get_block(cell.0, cell.1, cell.2) != block::AIR
    {
        return Err(RibbonRefusal::NotHere);
    }
    let foreign = match plot {
        PlotRule::Seat(seat) => crate::plot::is_in_foreign_plot(&world.plots, cell.0, cell.2, seat),
        PlotRule::Npub(npub) => crate::plot::is_in_foreign_plot_for_npub(&world.plots, cell.0, cell.2, npub),
    };
    if !creative && foreign {
        return Err(RibbonRefusal::ForeignPlot);
    }
    if world.commons_areas().iter().any(|c| c.overlaps(cell.0, cell.0, cell.2, cell.2)) {
        return Err(RibbonRefusal::Commons);
    }
    let from = from.clone();
    world.works.append(at, |w| w.ribbons.push((cell, from))).map_err(|_| RibbonRefusal::NoRoom)?;
    world.set_block(cell.0, cell.1, cell.2, block::RIBBON);
    Ok(())
}

/// A Ribbon's window: "Thanks from <label(from)>, for the <part> of <work>.", the label resolved now; "A ribbon."
/// for one with no record.
pub fn ribbon_text(world: &World, cell: Cell, route: Route) -> String {
    for w in world.works.iter() {
        let Some((_, from)) = w.ribbons.iter().find(|(c, _)| *c == cell) else { continue };
        let Some(t) = w.thanks.iter().find(|t| t.from == *from) else { continue };
        let (Some(part), Some(def)) = (part_name(w, t.part), super::def::work(w.id)) else { continue };
        return format!("Thanks from {}, for the {} of {}.", label(world, w.place, from, route), part, def.name);
    }
    A_RIBBON.to_string()
}

/// The `World::set_block` funnel's Ribbon line: a Ribbon gone from `cell`, by any path, takes its row.
pub fn ribbon_gone(world: &mut World, cell: Cell) {
    let rows: Vec<usize> = (0..world.works.len()).filter(|&at| world.works.get(at).is_some_and(|w| w.ribbons.iter().any(|(c, _)| *c == cell))).collect();
    for at in rows {
        world.works.grow(at, |w| w.ribbons.retain(|(c, _)| *c != cell));
    }
}

/// The restore's Ribbon line: a row whose cell (its chunk loaded) holds no Ribbon is dropped, and so is a row whose
/// giver left no thanks (S9-9 carry-in; `state::check_row` refuses one at decode).
pub fn reconcile(world: &mut World) {
    let mut gone: Vec<(usize, Cell)> = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        for (c, g) in &w.ribbons {
            let (cx, cy, cz) = World::block_to_chunk(c.0, c.1, c.2);
            let orphan = !w.thanks.iter().any(|t| t.from == *g);
            if orphan || (world.chunk_for_block_read(cx, cy, cz).is_some() && world.get_block(c.0, c.1, c.2) != block::RIBBON) {
                gone.push((at, *c));
            }
        }
    }
    for (at, cell) in gone {
        world.works.grow(at, |w| w.ribbons.retain(|(c, _)| *c != cell));
    }
}

/// Local seat `seat` leaves a garland at the plaque window `holder` opened: once per participant per session, and
/// not by someone on the deed list (they thank).
pub fn give_garland(world: &mut World, seat: usize, holder: &Holder) -> Result<(), GarlandRefusal> {
    persona_bound::commit_at(seat, holder.stamp, "works::plaque::give_garland", |persona| {
        let at = row_of(world, holder).ok_or(GarlandRefusal::LookAgain)?;
        let w = world.works.get(at).ok_or(GarlandRefusal::LookAgain)?;
        let key = super::keys::participant(w, &super::keys::local(seat, persona)).ok_or(GarlandRefusal::OnTheList)?;
        garland_core(world, at, Giver::Key(key))
    })
    .unwrap_or(Err(GarlandRefusal::SignedIn))
}

/// A joiner leaves a garland at the raised Work in row `at` (S9-9 piece 2b): a verified joiner (`key`) once per
/// session and not if it is on the deed list; a keyless one once per visit, by its connection's slot and attach
/// generation (a visit token in the runtime set, never a person; it counts for nothing else).
pub fn give_garland_joined(world: &mut World, at: usize, key: Option<&WorkKey>, slot: usize, generation: u32) -> Result<(), GarlandRefusal> {
    let giver = match key {
        Some(k) => Giver::Key(k.clone()),
        None => Giver::Joined { slot, generation },
    };
    garland_core(world, at, giver)
}

/// The one garland rule: a raised Work, a giver not on its deed list, once.
fn garland_core(world: &mut World, at: usize, giver: Giver) -> Result<(), GarlandRefusal> {
    let w = world.works.get(at).filter(|w| !w.under_way()).ok_or(GarlandRefusal::LookAgain)?;
    if let Giver::Key(key) = &giver
        && on_list(w, key)
    {
        return Err(GarlandRefusal::OnTheList);
    }
    let work = work_ref(w);
    if world.works_garlands.give_as(work, giver) { Ok(()) } else { Err(GarlandRefusal::Given) }
}

/// May the giver leave a garland on row `at` now (the body's `may_garland`, for a joiner: a keyless one by its visit)?
pub fn may_garland_as(world: &World, at: usize, giver: &Giver) -> bool {
    world.works.get(at).is_some_and(|w| {
        !w.under_way() && !matches!(giver, Giver::Key(k) if on_list(w, k)) && !world.works_garlands.gave_as(work_ref(w), giver)
    })
}

/// The plaques local seat `seat` (feet at `feet`) sees a light on: within [`LIGHT_REACH`] blocks, with a thanks to
/// the seat's person waiting (its Ribbon not hung). The seat's person from one sign-in read (`Stamp::at`), draw-time.
pub fn lights(world: &World, seat: usize, feet: Vec3) -> Vec<Cell> {
    if world.works.is_empty() {
        return Vec::new();
    }
    let raw = super::keys::local(seat, Stamp::at(seat).1);
    world
        .works
        .iter()
        .filter_map(|w| {
            let cell = plaque_cell(w)?;
            let centre = Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5);
            if centre.distance(feet) > LIGHT_REACH {
                return None;
            }
            let me = super::keys::participant(w, &raw)?;
            w.thanks.iter().any(|t| t.to == me && !w.ribbons.iter().any(|(_, g)| *g == t.from)).then_some(cell)
        })
        .collect()
}
