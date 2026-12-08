//! The four freedoms' one question (T §3.3, §6): `boons_at` and `safe_at`, over
//! the Place table. Pure: block coordinates in, answers out.

use super::state::{PlaceKey, Place, Places, Rung, Stage};

/// The material classes a free placement can waive (T §6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Wood,
    Stone,
    Iron,
}

impl Material {
    const fn rung(self) -> Rung {
        match self {
            Self::Wood => Rung::Wood,
            Self::Stone => Rung::Stone,
            Self::Iron => Rung::Iron,
        }
    }
    const fn bit(self) -> u8 {
        match self {
            Self::Wood => 1,
            Self::Stone => 2,
            Self::Iron => 4,
        }
    }
}

/// A set of free material classes: bits Wood 1, Stone 2, Iron 4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaterialSet(pub u8);

impl MaterialSet {
    pub const fn contains(self, m: Material) -> bool {
        self.0 & m.bit() != 0
    }
    pub fn insert(&mut self, m: Material) {
        self.0 |= m.bit();
    }
}

/// What a column of the world is granted (T §6). `safe` is never stored: it is
/// always `safe_at(..).is_some()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boons {
    pub fed: bool,
    pub free: MaterialSet,
    pub safe: bool,
    pub crews: bool,
    pub air: bool,
}

/// A Place is safe when it stands, is alive and its stage is Hamlet or above (T §6.3).
pub fn is_safe(place: &Place) -> bool {
    !place.removed() && place.alive() && place.stage() >= Stage::Hamlet
}

/// The Place whose safety covers a column (T §3.3): the Place whose footprint
/// holds it, when that Place is safe; otherwise, among the safe Places whose halo
/// covers it (this incarnation of the source), the one with the lowest key. A safe
/// footprint wins over any halo. Tier 3 S9-7: the halos are read from the one
/// bucket of the column (`Places::halo_buckets`), never the whole list.
pub fn safe_at(places: &Places, x: i32, z: i32) -> Option<PlaceKey> {
    let (cx, cz) = (PlaceKey::column_of(x), PlaceKey::column_of(z));
    if let Some(key) = footprint_safe_at(places, x, z) {
        return Some(key);
    }
    let bucket = places.halo_buckets.get(&crate::places::state::halo_bucket(cx, cz))?;
    #[cfg(test)]
    HALOS_READ.with(|n| n.set(n.get() + bucket.len()));
    bucket
        .iter()
        .filter_map(|&i| places.halos.get(i))
        .filter(|h| h.min.0 <= cx && cx <= h.max.0 && h.min.1 <= cz && cz <= h.max.1)
        .filter(|h| places.places.get(&h.source).is_some_and(|p| p.incarnation == h.incarnation && is_safe(p)))
        .map(|h| h.source)
        .min()
}

/// Tier 3 S9-9 — the sources of the halos covering chunk column `(cx, cz)` (this incarnation of each, standing),
/// for a joiner's Place interest (`places_wire::PlaceSent::plan`): read from the column's one bucket.
pub fn halo_sources_at_column(places: &Places, cx: i32, cz: i32) -> impl Iterator<Item = PlaceKey> + '_ {
    #[cfg(test)]
    HALO_BUCKETS_READ.with(|n| n.set(n.get() + 1));
    places
        .halo_buckets
        .get(&crate::places::state::halo_bucket(cx, cz))
        .into_iter()
        .flatten()
        .filter_map(|&i| places.halos.get(i))
        .filter(move |h| h.min.0 <= cx && cx <= h.max.0 && h.min.1 <= cz && cz <= h.max.1)
        .filter(|h| places.places.get(&h.source).is_some_and(|p| !p.removed() && p.incarnation == h.incarnation))
        .map(|h| h.source)
}

/// The footprint half of [`safe_at`]: the Place whose footprint holds the column, when it is safe. No halo.
pub fn footprint_safe_at(places: &Places, x: i32, z: i32) -> Option<PlaceKey> {
    let (cx, cz) = (PlaceKey::column_of(x), PlaceKey::column_of(z));
    places.place_at_column(cx, cz).filter(|p| is_safe(p)).map(|p| p.key)
}

#[cfg(test)]
thread_local! {
    /// Test seam (S9-7): halo entries `safe_at` read on this thread.
    static HALOS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Test seam (S9-9): halo buckets `halo_sources_at_column` looked up on this thread.
    static HALO_BUCKETS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Halo buckets `halo_sources_at_column` looked up on this thread since the last call (test builds only).
#[cfg(test)]
pub(crate) fn take_halo_buckets_read() -> usize {
    HALO_BUCKETS_READ.with(|n| n.replace(0))
}

/// Halo entries `safe_at` read on this thread since the last call (test builds only).
#[cfg(test)]
pub(crate) fn take_halos_read() -> usize {
    HALOS_READ.with(|n| n.replace(0))
}

/// The number of ticks a damaging hit opens the body to hostiles.
pub const HOSTILE_STRIKE_TICKS: u64 = 200;

pub fn recently_struck_hostile(now: u64, struck: Option<u64>) -> bool {
    struck.is_some_and(|tick| now.saturating_sub(tick) < HOSTILE_STRIKE_TICKS)
}

/// The quiet-nights rule reads only worlds with a turn. The saved table may
/// still contain Places when missing metadata leaves a world at pace zero.
pub(crate) fn quiet_place_at(places: &Places, pace: u8, x: i32, z: i32) -> Option<PlaceKey> {
    if pace == 0 { return None; }
    safe_at(places, x, z)
}

fn in_safe_place(places: &Places, pace: u8, pos: glam::Vec3) -> bool {
    quiet_place_at(places, pace, pos.x.floor() as i32, pos.z.floor() as i32).is_some()
}

/// The position a hostile can target when the body has no recent strike.
pub fn targetable_pos(places: &Places, pace: u8, pos: glam::Vec3) -> glam::Vec3 {
    if in_safe_place(places, pace, pos) {
        crate::species_ai::ABSENT_PLAYER
    } else {
        pos
    }
}

/// Whether a hostile contact should leave this body alone.
pub fn protects_body(places: &Places, pace: u8, pos: glam::Vec3, now: u64, struck: Option<u64>) -> bool {
    !recently_struck_hostile(now, struck) && in_safe_place(places, pace, pos)
}

pub fn hostile_cause(cause: crate::survival::DamageCause) -> bool {
    matches!(cause, crate::survival::DamageCause::Mob(kind)
        if crate::mob::mob_def(kind).category == crate::mob::MobCategory::Hostile)
}

/// The live Place a column is in, when the turn is on for it: not Removed, and
/// the world is not in Creative. Quiet or not: what a seat sees at a Place's edge (T §11.4) is
/// the place, whatever its Life; the freedoms ask `alive` as well.
pub fn live_place_at(places: &Places, turn: u8, x: i32, z: i32) -> Option<&Place> {
    if turn == 0 || places.creative {
        return None;
    }
    places
        .place_at_column(PlaceKey::column_of(x), PlaceKey::column_of(z))
        .filter(|p| !p.removed())
}

/// Whether a class is free at a column: its rung is Plentiful and the Place is
/// alive (T §6). False outside every Place, in a quiet, removed or unmeasured
/// Place, and in a Creative or pace-0 world.
pub fn class_free_at(places: &Places, turn: u8, x: i32, z: i32, class: Material) -> bool {
    live_place_at(places, turn, x, z)
        .is_some_and(|p| p.alive() && p.rungs[class.rung().index()].is_plentiful())
}

/// Tier 3 S3 (T §6.2, review of C3) — the free classes a Place is TOLD as free: `free`'s bits, or none
/// in a `--no-lend` process, where nothing is ever placed free (`places::free_here`). It is what
/// `PlaceView.free` carries and what the Hearth window's body shows, so a joiner never claims free
/// there (C5) and the window names no free class. Plentiful and every other boon are untouched.
/// BRIDGE: the `--no-lend` half goes with the flag.
pub fn announced_free(free: MaterialSet) -> u8 {
    if crate::hosted_server::is_no_lend() { 0 } else { free.0 }
}

/// What a standing, alive Place grants, whatever the world's mode (T §6): the answer `boons_at`
/// gives inside it, and the one the authority tells a joiner (`PlaceView`). `safe` is the Place's
/// own (`is_safe`); a Place that is not alive grants nothing but that.
pub fn place_boons(p: &Place) -> Boons {
    let safe = is_safe(p);
    if !p.alive() {
        return Boons { safe, ..Boons::default() };
    }
    let mut free = MaterialSet::default();
    for m in [Material::Wood, Material::Stone, Material::Iron] {
        if p.rungs[m.rung().index()].is_plentiful() {
            free.insert(m);
        }
    }
    let stage = p.stage();
    Boons {
        fed: p.rungs[Rung::Food.index()].is_plentiful(),
        free,
        safe,
        crews: stage >= Stage::Village,
        air: stage >= Stage::Town,
    }
}

/// The single question every call site asks (T §6).
pub fn boons_at(places: &Places, turn: u8, x: i32, z: i32) -> Boons {
    let safe = safe_at(places, x, z).is_some();
    let Some(p) = live_place_at(places, turn, x, z).filter(|p| p.alive()) else {
        return Boons { safe, ..Boons::default() };
    };
    Boons { safe, ..place_boons(p) }
}
