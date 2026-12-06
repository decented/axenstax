//! Tier 3 S9-7 — the Raise step, the two sizes, raising day and the gift (Spec W §3.4 Raise, §3.5, §3.6, §3.7;
//! plan §S9-7).
//!
//! **The hold.** During a Raise step a local seat holding Use on the Foundation Stone (sneak + Use still opens the
//! window) refreshes a hold every tick it holds ([`hold_local`], from the client's tick before the works phase, under
//! the seat's sign-in commit: `persona_bound::commit_at` with one `Stamp::at` read, `keys::acting` for the
//! participant). A seat that stops holding releases its holds ([`release_local`]). Holds are runtime only
//! (`World::works_holds`): never saved, never sent, never shown as a number about a person.
//!
//! A hold counts at a works beat ([`beat`]) when its last refresh is within [`HOLD_LEASE`] ticks of the beat (200
//! counts, 201 does not), it is not released, its seat's body is alive at the works phase with its feet within
//! [`HOLD_REACH`] blocks of the stone's centre (squared, at most 144), its seat's stamp is the one it was taken under,
//! and it belongs to the step current now (stage, step and the tick the step began: every step change ends every
//! hold). At most [`MAX_HOLDS`] holds a Work, one per participant (the participant rule, recomputed at the beat, so
//! the home credit and its bound persona hold once).
//!
//! The step completes on the beat when distinct counted participants plus `hands_ready` reach `hands`, with at least
//! one real holder; `hands_used_raise` records the villager hands used (`sockets::beat` accrues them first, in the
//! same works phase).
//!
//! **Two sizes** ([`size_of`]): full when distinct participants among the Keystone `Person` setters and the counted
//! holders are at least 2, `hands_used_keystones * 2 <= count` and `hands_used_raise * 2 <= hands`; else lesser.
//!
//! **Raising day** ([`raise`]): one commit. The lamp cell and the plaque cell must be clear (AIR or a snow layer),
//! else nothing happens and the holds stay (the window shows the line). Then the lamp and the Work Plaque through
//! `World::set_block` (the caller pushes them as block changes on the authority, or remeshes them standalone),
//! `finished_day`, `size`, `raisings`, "At the raising" (deed 5) for each counted participant whose seat is of the
//! place, the Life surge on the authority ([`RAISE_SURGE`], `Place::lift_life`), the Feast effect
//! (`World::note_feast`), the halo index rebuilt (`build::reindex`), `rev` bumped.
//!
//! **The gift** ([`rebuild_halos`], from `build::reindex`, so at every pick, step, removal, completion, restore and
//! wash): each raised Work of a standing Place (this incarnation) gives that Place a halo of its footprint plus
//! `extra_chunks` (full 6, lesser 3), answered by `places::boons::safe_at` through its bucket index. A joiner's death
//! on the authority reads footprints only until S9-9 (`hearth_return::death_place_footprint`).

use glam::Vec3;

use crate::block;
use crate::persona_bound::{self, Stamp};
use crate::places::state::{Cell, Halo, PlaceKey};
use crate::world::World;

use super::def::{StepDef, WorkDef};
use super::holder::WorkRef;
use super::keys;
use super::state::{SavedWork, Setter, WorkKey, MAX_DEEDS, MAX_RAISINGS, SIZE_FULL};

/// A hold counts at a beat when its last refresh is at most this many ticks before it.
pub const HOLD_LEASE: u64 = 200;
/// How far a holder's feet may be from the stone's centre, in blocks.
pub const HOLD_REACH: f32 = 12.0;
/// Holds a Work keeps, at most (one per participant).
pub const MAX_HOLDS: usize = 8;
/// Deed kind 5: "At the raising" (plan §5).
pub const DEED_AT_RAISING: u8 = 5;
/// The people surge a raising adds to its Place's Life, of `places::scan::LIFE_MAX` (owner-note candidate).
pub const RAISE_SURGE: u16 = 150;
/// The size of a lesser Work.
pub const SIZE_LESSER: u8 = 1;
/// The block the lamp is (the hand Lantern, block 380).
pub const LAMP_BLOCK: block::BlockId = block::LANTERN;

/// The window's line when the lamp's cell is not clear.
pub const CLEAR_LAMP: &str = "Clear the lamp's place.";
/// The window's line when the plaque's cell is not clear.
pub const CLEAR_PLAQUE: &str = "Clear the plaque's place by the stone.";
/// The window's line when the lamp would have nothing to stand on (S9-9 carry-in: its plinth is gone).
pub const LAMP_SUPPORT: &str = "The lamp needs its plinth to stand on.";
/// What a plain Use on the Cornerstone in its Raise step says (S9-7 carry-in: it is a hold, never silent).
pub const RAISE_USE_TOAST: &str = "Hold Use together to raise it. Sneak and Use opens the window.";

/// A local seat's body as the works phase sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatBody {
    pub seat: usize,
    pub feet: Vec3,
    pub alive: bool,
}

/// The step a hold belongs to: (stage, step, the tick it began).
type StepId = (u8, u8, u64);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Hold {
    work: WorkRef,
    step: StepId,
    /// The raw key it was taken with (`keys::local`); its participant is recomputed at the beat.
    raw: WorkKey,
    seat: usize,
    stamp: Stamp,
    refreshed: u64,
    released: bool,
}

/// Why a raising waits (nothing happened; the holds stay).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaiseWait {
    LampBlocked,
    /// The lamp's cell is clear, but a Lantern there would not be supported (the plinth under it is gone).
    LampUnsupported,
    PlaqueBlocked,
}

impl RaiseWait {
    pub fn line(self) -> &'static str {
        match self {
            RaiseWait::LampBlocked => CLEAR_LAMP,
            RaiseWait::LampUnsupported => LAMP_SUPPORT,
            RaiseWait::PlaqueBlocked => CLEAR_PLAQUE,
        }
    }
}

/// What a raising did: the two cells it wrote and the size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaiseOutcome {
    pub lamp: Cell,
    pub plaque: Cell,
    pub size: u8,
}

/// The runtime holds of every Work, and the last wait each raising met (`World::works_holds`). Never saved.
#[derive(Clone, Debug, Default)]
pub struct Holds {
    holds: Vec<Hold>,
    waits: Vec<(WorkRef, RaiseWait)>,
    /// S9-8 — the stones of the Works raised since the client last looked (`take_raised`), so the plaque window
    /// opens for each local seat present, thanks page first. Runtime only, at most `MAX_RAISED_QUEUE`.
    raised: Vec<Cell>,
}

/// Raisings queued for the client's plaque windows, at most (more in one beat than any local client reads).
const MAX_RAISED_QUEUE: usize = 16;

impl Holds {
    pub fn is_empty(&self) -> bool {
        self.holds.is_empty()
    }

    /// Empty (a world change, a restore).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// S9-8 — the stones raised since the last call (the client opens the plaque window for its seats present).
    pub fn take_raised(&mut self) -> Vec<Cell> {
        std::mem::take(&mut self.raised)
    }

    /// Holds kept for `work` (any state), for tests and the window.
    pub fn held_for(&self, work: WorkRef) -> usize {
        self.holds.iter().filter(|h| h.work == work).count()
    }

    /// The last wait the raising of `work` met.
    pub fn wait(&self, work: WorkRef) -> Option<RaiseWait> {
        self.waits.iter().find(|(w, _)| *w == work).map(|(_, r)| *r)
    }
}

fn work_ref(w: &SavedWork) -> WorkRef {
    WorkRef { place: w.place, incarnation: w.incarnation, id: w.id }
}

fn step_id(w: &SavedWork) -> StepId {
    (w.stage, w.step, w.step_started_tick)
}

fn at_stone(stone: Cell, c: &super::def::WorkCell) -> Cell {
    (stone.0 + i32::from(c[0]), stone.1 + i32::from(c[1]), stone.2 + i32::from(c[2]))
}

/// The Raise step under way in `w`: its `hands`.
pub fn in_raise(def: &WorkDef, w: &SavedWork) -> Option<u8> {
    if !w.under_way() {
        return None;
    }
    match def.stages.get(usize::from(w.stage))?.steps.get(usize::from(w.step))? {
        StepDef::Raise { hands } => Some(*hands),
        _ => None,
    }
}

/// Is the Work at `stone` in its Raise step (so a plain Use on the stone is a hold, not the window)?
pub fn raising_at(world: &World, stone: Cell) -> bool {
    if world.works.is_empty() {
        return false;
    }
    world.works.at_stone(stone).and_then(|at| world.works.get(at)).is_some_and(|w| super::def::work(w.id).is_some_and(|d| in_raise(d, w).is_some()))
}

// ── Holding ──────────────────────────────────────────────────────────

const HOLD_WHAT: &str = "works::hold";

/// Local seat `seat` holds Use on the stone at `stone` this tick: inside the seat's sign-in commit under one
/// `Stamp::at` read, its participant (`keys::acting`, which binds an unbound home credit for a proven persona;
/// `owner` is read only then) takes or refreshes its hold. Nothing when the Work there is not in its Raise step,
/// Works sleep, or the Work already keeps [`MAX_HOLDS`] holds of others. True when a hold was taken or refreshed.
pub fn hold_local(world: &mut World, seat: usize, stone: Cell, tick: u64, owner: impl FnOnce() -> Option<String>) -> bool {
    if super::pick::asleep() || !raising_at(world, stone) {
        return false;
    }
    let Some(at) = world.works.at_stone(stone) else { return false };
    let (stamp, _) = Stamp::at(seat);
    persona_bound::commit_at(seat, stamp, HOLD_WHAT, |persona| {
        let raw = keys::local(seat, persona);
        let unbound = world.works.get(at).is_some_and(|w| w.home_as.is_none());
        let owner = if unbound && matches!(raw, WorkKey::Npub(_)) { owner() } else { None };
        let Some(who) = keys::acting(&mut world.works, at, &raw, true, owner.as_deref()) else { return false };
        take(world, at, seat, stamp, raw, &who, tick)
    })
    .unwrap_or(false)
}

/// Take or refresh the hold of participant `who` (raw key `raw`, at `seat` under `stamp`) on row `at`.
pub(crate) fn take(world: &mut World, at: usize, seat: usize, stamp: Stamp, raw: WorkKey, who: &WorkKey, tick: u64) -> bool {
    let Some(w) = world.works.get(at) else { return false };
    let (work, step) = (work_ref(w), step_id(w));
    let row = w.clone();
    let holds = &mut world.works_holds.holds;
    // S9-7 carry-in — before the cap, this Work's holds that can never count again go: released, past the lease, of
    // another step, or taken at this seat under another stamp (another persona or sign-in). The cap counts only holds
    // that still might.
    holds.retain(|h| {
        h.work != work
            || !(h.released || h.step != step || tick.saturating_sub(h.refreshed) > HOLD_LEASE || h.refreshed > tick || (h.seat == seat && h.stamp != stamp))
    });
    if let Some(h) = holds
        .iter_mut()
        .find(|h| h.work == work && h.step == step && keys::participant(&row, &h.raw).as_ref() == Some(who))
    {
        *h = Hold { work, step, raw, seat, stamp, refreshed: tick, released: false };
        return true;
    }
    if holds.iter().filter(|h| h.work == work && h.step == step).count() >= MAX_HOLDS {
        return false;
    }
    holds.push(Hold { work, step, raw, seat, stamp, refreshed: tick, released: false });
    true
}

/// Local seat `seat` is not holding Use on a raising stone this tick: the holds it last refreshed are released.
pub fn release_local(world: &mut World, seat: usize) {
    if world.works_holds.holds.is_empty() {
        return;
    }
    for h in world.works_holds.holds.iter_mut().filter(|h| h.seat == seat) {
        h.released = true;
    }
}

/// Does hold `h` count at a beat at `tick` on row `w`?
fn counts(h: &Hold, w: &SavedWork, tick: u64, bodies: &[SeatBody]) -> bool {
    if h.released || h.step != step_id(w) || tick.saturating_sub(h.refreshed) > HOLD_LEASE || h.refreshed > tick {
        return false;
    }
    let centre = Vec3::new(w.stone.0 as f32 + 0.5, w.stone.1 as f32 + 0.5, w.stone.2 as f32 + 0.5);
    let near = bodies.iter().any(|b| b.seat == h.seat && b.alive && (b.feet - centre).length_squared() <= HOLD_REACH * HOLD_REACH);
    near && Stamp::at(h.seat).0 == h.stamp
}

/// The distinct participants counted on row `w` now, in order, with the seats they hold at.
fn counted(holds: &[Hold], w: &SavedWork, tick: u64, bodies: &[SeatBody]) -> Vec<(WorkKey, usize)> {
    let work = work_ref(w);
    let mut out: Vec<(WorkKey, usize)> = Vec::new();
    for h in holds.iter().filter(|h| h.work == work) {
        if !counts(h, w, tick, bodies) {
            continue;
        }
        if let Some(p) = keys::participant(w, &h.raw)
            && !out.iter().any(|(k, _)| *k == p)
        {
            out.push((p, h.seat));
        }
    }
    out
}

// ── The beat ─────────────────────────────────────────────────────────

/// One works beat for the Raise (after `sockets::beat`, so a hand accrued this beat counts): holds of a Work no
/// longer raising, or of an earlier step, go; each Work in its Raise step whose counted participants plus ready
/// hands reach `hands`, with at least one real holder, is raised ([`raise`]). Returns the cells the raisings wrote.
pub fn beat(world: &mut World, tick: u64, bodies: &[SeatBody]) -> Vec<Cell> {
    if world.works_holds.holds.is_empty() {
        return Vec::new();
    }
    let holds = std::mem::take(&mut world.works_holds.holds);
    let mut kept = Vec::with_capacity(holds.len());
    let mut due: Vec<(usize, Vec<(WorkKey, usize)>, u8)> = Vec::new();
    for at in 0..world.works.len() {
        let Some(w) = world.works.get(at) else { continue };
        let Some(def) = super::def::work(w.id) else { continue };
        let Some(hands) = in_raise(def, w) else { continue };
        let work = work_ref(w);
        let step = step_id(w);
        kept.extend(holds.iter().filter(|h| h.work == work && h.step == step).cloned());
        let present = counted(&holds, w, tick, bodies);
        if !present.is_empty() && present.len() + usize::from(w.hands_ready) >= usize::from(hands) {
            due.push((at, present, hands));
        }
    }
    world.works_holds.holds = kept;
    let mut written = Vec::new();
    for (at, present, hands) in due {
        let Some(w) = world.works.get(at) else { continue };
        let work = work_ref(w);
        let used = (hands as usize).saturating_sub(present.len()).min(usize::from(w.hands_ready)) as u8;
        match raise(world, at, &present, used, tick) {
            Ok(out) => {
                world.works_holds.holds.retain(|h| h.work != work);
                world.works_holds.waits.retain(|(w, _)| *w != work);
                written.extend([out.lamp, out.plaque]);
            }
            Err(wait) => {
                world.works_holds.waits.retain(|(w, _)| *w != work);
                world.works_holds.waits.push((work, wait));
            }
        }
    }
    written
}

/// The size a Work raised now would be (plan §S9-7): full when distinct participants among the Keystone `Person`
/// setters and `holders` are at least 2, no more than half the Keystones were villager hands, and no more than half
/// the Raise (`used_raise` of `hands`); else lesser. A `Washed` setter fills its socket and is no one.
pub fn size_of(def: &WorkDef, w: &SavedWork, holders: &[WorkKey], used_raise: u8, hands: u8) -> u8 {
    let mut persons: Vec<WorkKey> = Vec::new();
    let setters = w.sockets.iter().filter_map(|(_, s)| match s {
        Setter::Person(k) => keys::participant(w, k),
        Setter::Hand | Setter::Washed => None,
    });
    for p in setters.chain(holders.iter().filter_map(|k| keys::participant(w, k))) {
        if !persons.contains(&p) {
            persons.push(p);
        }
    }
    let count = super::sockets::keystones_def(def).map_or(0, |(_, _, c, _)| c);
    let full = persons.len() >= 2 && u16::from(w.hands_used_keystones) * 2 <= u16::from(count) && u16::from(used_raise) * 2 <= u16::from(hands);
    if full { SIZE_FULL } else { SIZE_LESSER }
}

/// May the raising write `id` over this cell?
fn clear(id: block::BlockId) -> bool {
    id == block::AIR || id == block::SNOW_LAYER
}

/// Is `cell` one a write lands in: inside the world's height and in a column this world holds (`World::set_block`
/// drops a write past the height, and conjures an empty chunk for an absent column)?
fn writable(world: &World, cell: Cell) -> bool {
    (0..crate::world::WORLD_HEIGHT).contains(&cell.1) && world.is_column_present_at(cell.0, cell.2)
}

/// Why a raising writing `lamp` and `plaque` would wait now (S9-7 carry-in: the raising and the window read the same
/// rule, against the cells as they are): each cell must be writable and clear, and the lamp supported.
fn blocked(world: &World, lamp: Cell, plaque: Cell) -> Option<RaiseWait> {
    if !writable(world, lamp) || !clear(world.get_block(lamp.0, lamp.1, lamp.2)) {
        return Some(RaiseWait::LampBlocked);
    }
    // S9-9 carry-in — the standing lamp the raising writes must stand (the support pass would drop it as an item).
    if !crate::support::is_supported(world, crate::plan_wash::blocks(), lamp, LAMP_BLOCK, 0) {
        return Some(RaiseWait::LampUnsupported);
    }
    if !writable(world, plaque) || !clear(world.get_block(plaque.0, plaque.1, plaque.2)) {
        return Some(RaiseWait::PlaqueBlocked);
    }
    None
}

/// Raising day, one commit (plan §S9-7): the lamp and plaque cells checked first (a blocked one: nothing happens),
/// then the lamp and the Work Plaque written, the row finished with its size and raising, "At the raising" for each
/// of `present` whose seat is of the place, the Place's Life lifted, the Feast effect noted, and the indexes (the
/// halos among them) rebuilt.
pub fn raise(world: &mut World, at: usize, present: &[(WorkKey, usize)], used_raise: u8, tick: u64) -> Result<RaiseOutcome, RaiseWait> {
    let Some(w) = world.works.get(at).cloned() else { return Err(RaiseWait::LampBlocked) };
    let Some(def) = super::def::work(w.id) else { return Err(RaiseWait::LampBlocked) };
    let hands = in_raise(def, &w).unwrap_or(0);
    let lamp = at_stone(w.stone, &def.lamp);
    let plaque = at_stone(w.stone, &def.plaque);
    if let Some(wait) = blocked(world, lamp, plaque) {
        return Err(wait);
    }
    let holders: Vec<WorkKey> = present.iter().map(|(k, _)| k.clone()).collect();
    let size = size_of(def, &w, &holders, used_raise, hands);
    let members: Vec<WorkKey> = {
        let place = world.places.places.get(&w.place).filter(|p| p.incarnation == w.incarnation);
        present
            .iter()
            .filter(|(_, seat)| {
                let key = u8::try_from(*seat).ok().map(crate::authorship::AuthorKey::Local);
                place.is_some_and(|p| crate::places::standing::is_member(p, key.as_ref()))
            })
            .map(|(k, _)| k.clone())
            .collect()
    };
    let day = super::build::place_day(world, &w);
    let stage = w.stage;
    // S9-7 carry-in — the row first: a row the table would refuse writes no block (all or nothing).
    let finished = world.works.grow(at, |row| {
        row.finished_day = Some(day);
        row.size = size;
        row.hands_used_raise = used_raise;
        row.hands_ready = 0;
        row.step_started_tick = tick;
        if row.raisings.len() < MAX_RAISINGS {
            row.raisings.push((day, size));
        }
        for k in members {
            if row.deeds.len() < MAX_DEEDS && !row.deeds.contains(&(DEED_AT_RAISING, stage, k.clone())) {
                row.deeds.push((DEED_AT_RAISING, stage, k));
            }
        }
    });
    if !finished {
        log::warn!("works: a raising was not recorded (the row was refused); nothing was written");
        return Err(RaiseWait::LampBlocked);
    }
    // Both cells were checked in the world and writable above, so both writes land. A standing lamp (meta 0).
    world.set_block(lamp.0, lamp.1, lamp.2, LAMP_BLOCK);
    world.set_meta(lamp, 0);
    world.set_block(plaque.0, plaque.1, plaque.2, block::WORK_PLAQUE);
    world.set_meta(plaque, 0);
    if let Some(p) = world.places.places.get_mut(&w.place).filter(|p| p.incarnation == w.incarnation) {
        p.lift_life(RAISE_SURGE);
    }
    world.note_feast(w.stone, crate::site_board::SURGE_GUESTS);
    super::build::reindex(world);
    if world.works_holds.raised.len() < MAX_RAISED_QUEUE {
        world.works_holds.raised.push(w.stone);
    }
    Ok(RaiseOutcome { lamp, plaque, size })
}

// ── The gift ─────────────────────────────────────────────────────────

/// How many chunks past the footprint a raised Work of `size` reaches, from its definition.
fn extra_chunks(def: &WorkDef, size: u8) -> Option<u8> {
    let gift = if size == SIZE_FULL { def.gift_full.as_ref() } else { def.gift_lesser.as_ref() };
    gift.map(|g| g.extra_chunks)
}

/// Rebuild the halo list and its bucket index (`Places::set_halos`) from the raised Works of standing Places (this
/// incarnation). From `build::reindex`, so every pick, step, removal, raising, restore and wash rebuilds it.
pub fn rebuild_halos(world: &mut World) {
    let half = (crate::places::state::FOOTPRINT / 2) as i32;
    let mut halos = Vec::new();
    for w in world.works.iter().filter(|w| !w.under_way()) {
        let Some(def) = super::def::work(w.id) else { continue };
        let Some(extra) = extra_chunks(def, w.size) else { continue };
        if !world.places.places.get(&w.place).is_some_and(|p| !p.removed() && p.incarnation == w.incarnation) {
            continue;
        }
        let r = half + i32::from(extra);
        let k = w.place;
        halos.push(Halo {
            source: k,
            incarnation: w.incarnation,
            min: (k.cx.saturating_sub(r), k.cz.saturating_sub(r)),
            max: (k.cx.saturating_add(r), k.cz.saturating_add(r)),
        });
    }
    if halos.is_empty() && world.places.halos.is_empty() {
        return;
    }
    world.places.set_halos(halos);
}

/// The gift a raised Work `id` of `place` gives now (for S12b): its size, while the Work stands (its row, its
/// stone) and the Place is this one and alive. `None` for a lost stone, a quiet Place, or a later Place at the key.
pub fn live_gift(world: &World, place: PlaceKey, id: u8) -> Option<u8> {
    let p = world.places.places.get(&place).filter(|p| !p.removed() && p.alive())?;
    let at = world.works.find(place, p.incarnation, id)?;
    let w = world.works.get(at).filter(|w| !w.under_way())?;
    (world.get_block(w.stone.0, w.stone.1, w.stone.2) == block::WORK_STONE).then_some(w.size)
}

// ── The window ───────────────────────────────────────────────────────

/// What the Cornerstone window shows in a Raise step: hands holding (distinct counted holders now) and villager
/// hands ready, of `hands`; the line a waiting raising met.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaiseView {
    pub holding: u8,
    pub ready: u8,
    pub hands: u8,
    pub wait: Option<&'static str>,
}

/// The Raise view of row `at`, if it is in its Raise step.
pub fn view(world: &World, at: usize, tick: u64, bodies: &[SeatBody]) -> Option<RaiseView> {
    let w = world.works.get(at)?;
    let def = super::def::work(w.id)?;
    let hands = in_raise(def, w)?;
    let holding = counted(&world.works_holds.holds, w, tick, bodies).len() as u8;
    // S9-7 carry-in — the wait line reads the cells now (re-checked every time the window draws), not the last attempt.
    let wait = blocked(world, at_stone(w.stone, &def.lamp), at_stone(w.stone, &def.plaque)).map(RaiseWait::line);
    Some(RaiseView { holding, ready: w.hands_ready, hands, wait })
}
