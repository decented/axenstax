//! The Place table and what one Place holds (Tier 3 spec §3, §4.1, §4.6, §11.2).
//!
//! Integers only, `BTreeMap`s only: nothing here is a float or a hash map, so a
//! saved and restored table steps exactly as an uninterrupted one does. Every
//! field the step reads has a saved home in [`super::saved`]. Pure: no `World`.

use std::collections::{BTreeMap, BTreeSet};

use crate::authorship::AuthorKey;

use super::land::Land;
use super::standing::Seen;

/// A block cell, `(x, y, z)`.
pub type Cell = (i32, i32, i32);

/// The most Places a world holds, removed ones included (T §3.1).
pub const MAX_PLACES: usize = 1024;
/// A footprint is 9 x 9 chunk columns.
pub const FOOTPRINT: usize = 9;
/// Columns in a footprint.
pub const FOOTPRINT_COLUMNS: usize = 81;
/// Columns either side of the centre.
const HALF: i64 = 4;
/// Life at or above this (permille) is alive (T §3.4).
pub const ALIVE_PERMILLE: u16 = 450;
/// A removed Place is kept this many lived days (T §3.1).
pub const REMOVED_KEPT_DAYS: u32 = 3;
/// `SavedColumn.marks`: a kitchen stands in the column.
pub const MARK_KITCHEN: u8 = 1;
/// `SavedColumn.marks`: a Feast Marker stands in the column.
pub const MARK_FEAST: u8 = 2;
/// The `eco` byte of a column no scan has read.
pub const ECO_UNSCANNED: u8 = 255;
/// Highest `eco` and `aim` byte (`round(x * 250)`).
pub const ECO_MAX: u8 = 250;
/// A progress value of 1.0, in billionths.
pub const FULL: u32 = 1_000_000_000;
/// Below this a Plentiful rung is no longer Plentiful, and from this a rung is Turning.
pub const HALF_FULL: u32 = 500_000_000;

/// A Place's key: the chunk column of its Hearth. Ordered by `cx`, then `cz`. Saved by a Work row (field 69)
/// as its two `i32`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct PlaceKey {
    pub cx: i32,
    pub cz: i32,
}

impl PlaceKey {
    pub const fn new(cx: i32, cz: i32) -> Self {
        Self { cx, cz }
    }
    pub const fn from_tuple(t: (i32, i32)) -> Self {
        Self { cx: t.0, cz: t.1 }
    }
    pub const fn to_tuple(self) -> (i32, i32) {
        (self.cx, self.cz)
    }

    /// The chunk column a block coordinate lies in.
    pub const fn column_of(block: i32) -> i32 {
        block.div_euclid(16)
    }

    /// The chunk column `index` (0 to 80) of this footprint: x, then z, from
    /// the low corner. `None` for a column that would leave the `i32` range.
    pub fn column_at(self, index: usize) -> Option<(i32, i32)> {
        if index >= FOOTPRINT_COLUMNS {
            return None;
        }
        let dx = (index / FOOTPRINT) as i64 - HALF;
        let dz = (index % FOOTPRINT) as i64 - HALF;
        Some((i32::try_from(i64::from(self.cx) + dx).ok()?, i32::try_from(i64::from(self.cz) + dz).ok()?))
    }

    /// The index of a chunk column within this footprint, if it is one of the 81.
    pub fn index_of(self, cx: i32, cz: i32) -> Option<usize> {
        let dx = i64::from(cx) - i64::from(self.cx) + HALF;
        let dz = i64::from(cz) - i64::from(self.cz) + HALF;
        let n = FOOTPRINT as i64;
        ((0..n).contains(&dx) && (0..n).contains(&dz)).then(|| (dx * n + dz) as usize)
    }

    pub fn contains_column(self, cx: i32, cz: i32) -> bool {
        self.index_of(cx, cz).is_some()
    }

    /// Two 9 x 9 footprints overlap when the keys are within 8 on both axes.
    pub fn overlaps(self, other: PlaceKey) -> bool {
        let reach = (FOOTPRINT - 1) as i64;
        (i64::from(self.cx) - i64::from(other.cx)).abs() <= reach
            && (i64::from(self.cz) - i64::from(other.cz)).abs() <= reach
    }
}

/// The three kinds of Place, saved as `0, 1, 2`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// Founded by a player.
    Hearth,
    /// A worldgen village.
    Village,
    /// Its Hearth was broken; kept for 3 lived days.
    Removed,
}

impl PlaceKind {
    pub const fn code(self) -> u8 {
        match self {
            Self::Hearth => 0,
            Self::Village => 1,
            Self::Removed => 2,
        }
    }
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Hearth),
            1 => Some(Self::Village),
            2 => Some(Self::Removed),
            _ => None,
        }
    }
}

/// The ladder (T §4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rung {
    Food,
    Wood,
    Stone,
    Iron,
    Air,
}

impl Rung {
    pub const ALL: [Rung; 5] = [Rung::Food, Rung::Wood, Rung::Stone, Rung::Iron, Rung::Air];

    pub const fn index(self) -> usize {
        self as usize
    }
    /// The base need (T §5.1 to §5.5).
    pub const fn base_need(self) -> u32 {
        match self {
            Self::Food => 12,
            Self::Wood => 8,
            Self::Stone => 8,
            Self::Iron => 9,
            Self::Air => 6,
        }
    }
    /// The rise weight in tenths (T §4.3).
    pub const fn w10(self) -> u64 {
        match self {
            Self::Food | Self::Wood => 10,
            Self::Stone => 15,
            Self::Iron => 20,
            Self::Air => 25,
        }
    }
    /// The rung that must be Plentiful before this one can rise.
    pub const fn below(self) -> Option<Rung> {
        match self {
            Self::Food => None,
            Self::Wood => Some(Self::Food),
            Self::Stone => Some(Self::Wood),
            Self::Iron => Some(Self::Stone),
            Self::Air => Some(Self::Iron),
        }
    }
}

/// The three states of a material in a place (T §4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RungPhase {
    Scarce,
    Turning,
    Plentiful,
}

/// One rung of one Place: progress in billionths and the Plentiful latch. The
/// phase is derived from these two and stored nowhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RungState {
    pub progress: u32,
    pub plentiful: bool,
}

impl RungState {
    pub const fn phase(&self) -> RungPhase {
        if self.plentiful {
            RungPhase::Plentiful
        } else if self.progress >= HALF_FULL {
            RungPhase::Turning
        } else {
            RungPhase::Scarce
        }
    }
    pub const fn is_plentiful(&self) -> bool {
        self.plentiful
    }

    /// Apply the latch after `progress` moved (T §4.3): Plentiful from 10^9, and
    /// only below 500,000,000 does it let go.
    pub fn relatch(&mut self) {
        if self.progress >= FULL {
            self.plentiful = true;
        } else if self.progress < HALF_FULL {
            self.plentiful = false;
        }
    }
}

/// The one coarse step of a Turning rung (T §11.3): 0 unless Turning, then
/// `min(3, (progress - 500,000,000) / 125,000,000)`. Clients only map it to words.
pub fn step_of(rung: &RungState) -> u8 {
    match rung.phase() {
        RungPhase::Turning => ((rung.progress - HALF_FULL) / 125_000_000).min(3) as u8,
        _ => 0,
    }
}

/// A place's name for its highest unbroken run of Plentiful rungs (T §4.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Wild,
    Camp,
    Hamlet,
    Village,
    Town,
}

/// The stage of a set of rungs: the run from Food upward, Wood alone still Camp.
pub fn stage_of(rungs: &[RungState; 5]) -> Stage {
    let run = rungs.iter().take_while(|r| r.is_plentiful()).count();
    match run {
        0 => Stage::Wild,
        1 | 2 => Stage::Camp,
        3 => Stage::Hamlet,
        4 => Stage::Village,
        _ => Stage::Town,
    }
}

/// What a scan keeps of one column (T §3.4, `SavedColumn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    /// The built life term as `round(eco * 250)`; 255 = never scanned.
    pub eco: u8,
    /// The column's target, stored the same way.
    pub aim: u8,
    /// Crop cells per `blight::CropKind`, each saturated at 16.
    pub crops: [u8; 10],
    /// Kitchen 1, Feast 2.
    pub marks: u8,
}

impl Column {
    pub const UNSCANNED: Column = Column { eco: ECO_UNSCANNED, aim: 0, crops: [0; 10], marks: 0 };

    pub const fn scanned(&self) -> bool {
        self.eco != ECO_UNSCANNED
    }
}

/// A member row (T §7.1, `SavedMember`). S2 fills the rules; S1 only holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub joined_seq: u32,
    pub joined_lived_day: u32,
    pub last_name: String,
}

/// A pending-standing row (T §7.2, `SavedPending`). `earned` holds the deed kinds as the
/// `standing::DEED_*` bits; `seen` is the runtime seen set of T §7.2, which is never saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    pub earned: u8,
    pub welcomed: bool,
    pub gave_day: u32,
    pub gave_net: i32,
    pub last_deed_lived_day: u32,
    pub last_name: String,
    pub seen: Seen,
}

/// A Works machine's record, keyed by its cell (T §5.6). S3 fills it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub kind: u8,
    pub last_output_tick: Option<u64>,
    pub timer: u32,
    pub grove: u8,
}

/// One Commons Shelf's day baseline (`shelf::DayMark`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShelfDay {
    pub day: u32,
    pub start_fill: u8,
}

/// A coverage a later gift adds outside a footprint (the Lighthouse, W §3.7):
/// the columns `min..=max` are covered on behalf of `source`. Never saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halo {
    pub source: PlaceKey,
    /// The source Place's incarnation (S9-7): a later Place at the same key gets nothing from it.
    pub incarnation: u32,
    pub min: (i32, i32),
    pub max: (i32, i32),
}

/// One Place (T §11.2, `SavedPlace`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub key: PlaceKey,
    pub kind: PlaceKind,
    pub incarnation: u32,
    pub founder: Option<AuthorKey>,
    pub hearth: Option<Cell>,
    pub removed_lived_day: u32,
    /// `None` until the first wrap decides it (saved 255).
    pub land: Option<Land>,
    pub life: u16,
    pub life_rem: i16,
    pub life_known: bool,
    pub was_alive: bool,
    pub cursor: u8,
    pub wrapped: bool,
    pub columns: [Column; FOOTPRINT_COLUMNS],
    pub rungs: [RungState; 5],
    pub capacity: [u16; 5],
    /// `None`: a recount is due.
    pub counted_tick: Option<u64>,
    pub asks: [u8; 3],
    /// S5 decision 8: bit N is set when ask N was shown at the previous recount and its own condition
    /// (`land::ask_holds`) is false at the latest one. It lasts until the next recount, is never saved,
    /// and is 0 for a new Place, after a reopen and when a Removed Place is revived. Falling out of the
    /// top three is not closing.
    pub closed_asks: u16,
    /// Presentation only. An otherwise ready machine counted on stored output
    /// at the last recount. Refreshed on a recount, never saved.
    pub stocked: bool,
    /// The next rung is at capacity but the tide has yet to ease. Derived every
    /// active step. Neither this cue nor the stock cue enters the saved table.
    pub waiting_for_time: bool,
    pub day_marked: u32,
    pub eco_mark: u16,
    pub eco_mark_prev: u16,
    pub strain2: u8,
    pub ballast15: u8,
    pub members: BTreeMap<AuthorKey, Member>,
    pub next_seq: u32,
    pub pending: BTreeMap<AuthorKey, Pending>,
}

impl Place {
    /// Tier 3 S9-7 — the raising's people surge on the authority: `life` raised by `surge`, clamped to
    /// `LIFE_MAX`, the easing remainder cleared. The place's ordinary easing carries it from there.
    pub fn lift_life(&mut self, surge: u16) {
        self.life = (u32::from(self.life) + u32::from(surge)).min(super::scan::LIFE_MAX as u32) as u16;
        self.life_rem = 0;
    }

    pub fn new(key: PlaceKey, kind: PlaceKind, incarnation: u32) -> Self {
        Self {
            key,
            kind,
            incarnation,
            founder: None,
            hearth: None,
            removed_lived_day: 0,
            land: None,
            life: 0,
            life_rem: 0,
            life_known: false,
            was_alive: false,
            cursor: 0,
            wrapped: false,
            columns: [Column::UNSCANNED; FOOTPRINT_COLUMNS],
            rungs: [RungState::default(); 5],
            capacity: [0; 5],
            counted_tick: None,
            asks: [0; 3],
            closed_asks: 0,
            stocked: false,
            waiting_for_time: false,
            day_marked: 0,
            eco_mark: 0,
            eco_mark_prev: 0,
            strain2: 2,
            ballast15: 15,
            members: BTreeMap::new(),
            next_seq: 0,
            pending: BTreeMap::new(),
        }
    }

    /// Alive: Life is known and at least 450 (T §3.4).
    pub const fn alive(&self) -> bool {
        self.life_known && self.life >= ALIVE_PERMILLE
    }
    /// Quiet: Life is below 450 or unknown.
    pub const fn quiet(&self) -> bool {
        !self.alive()
    }
    pub const fn removed(&self) -> bool {
        matches!(self.kind, PlaceKind::Removed)
    }
    pub fn stage(&self) -> Stage {
        stage_of(&self.rungs)
    }
    pub fn scanned_columns(&self) -> usize {
        self.columns.iter().filter(|c| c.scanned()).count()
    }
    /// The integer mean of `aim * 4` over the scanned columns (summed in `u32`).
    pub fn aim_mean(&self) -> Option<u32> {
        self.mean_of(|c| c.aim)
    }
    /// The mean `eco` of the scanned columns, in permille.
    pub fn eco_mean_permille(&self) -> Option<u32> {
        self.mean_of(|c| c.eco)
    }
    fn mean_of(&self, byte: impl Fn(&Column) -> u8) -> Option<u32> {
        let (sum, n) = self
            .columns
            .iter()
            .filter(|c| c.scanned())
            .fold((0u32, 0u32), |(s, n), c| (s + u32::from(byte(c)) * 4, n + 1));
        (n > 0).then(|| sum / n)
    }
    /// `was_alive` is set the first time Life is alive and never cleared.
    pub fn note_alive(&mut self) {
        if self.alive() {
            self.was_alive = true;
        }
    }
}

/// Why a Hearth cannot found a Place (T §3.1 step 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoundRefusal {
    /// "This land is claimed."
    Claimed,
    /// "This world can't hold another place."
    Full,
}

/// Runtime, never saved: the sanitised roster name of each present body that has a standing key
/// (T §7.2). Always equal to another, like the seen set, so a table that was saved and loaded still
/// equals the live one.
#[derive(Clone, Debug, Default)]
pub struct Roster(BTreeMap<AuthorKey, String>);

impl PartialEq for Roster {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Roster {}

impl Roster {
    /// The name `key` shows now, empty if it is not present or its seat has no roster name.
    pub fn name_of(&self, key: &AuthorKey) -> &str {
        self.0.get(key).map_or("", String::as_str)
    }
    /// Replace the roster with `names` (a body with no name is left out).
    pub fn set(&mut self, names: impl IntoIterator<Item = (AuthorKey, String)>) {
        self.0 = names.into_iter().filter(|(_, name)| !name.is_empty()).collect();
    }
}

/// The world's Place table (T §11.2, `SavedPlaces`, without the pace: the
/// world's pace is passed to the step and to `to_saved`, never held here).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    /// Runtime: the world is in Creative this tick. Not saved.
    pub creative: bool,
    /// Runtime, never saved: the operator's `standing_deeds` policy (T §7.2), 1 to 4, written
    /// into the world the Places system runs on by whoever is its authority at the start of each
    /// tick, as `creative` is. A value outside 1 to 4 (a default-built table) reads as the default.
    pub standing_deeds: u8,
    /// Runtime, never saved: the roster name of every present body with a standing key, as of the
    /// last Places step (T §7.2). A Plan's stamp names its starter's row from it, so a starter who
    /// is connected but standing outside the place is still named. Equality ignores it.
    pub roster: Roster,
    pub lived_ticks: u64,
    pub next_incarnation: u32,
    pub scan_after: Option<PlaceKey>,
    pub places: BTreeMap<PlaceKey, Place>,
    pub machines: BTreeMap<Cell, Machine>,
    pub crews: BTreeSet<Cell>,
    pub shelf_days: BTreeMap<Cell, ShelfDay>,
    pub lighters: BTreeMap<Cell, AuthorKey>,
    /// Runtime, never saved: the kegs whose fuse ran out this machine step and that have not yet
    /// gone off. `sim_machines::step` fills it and empties it around its detonations, so a blast
    /// leaves such a keg alone (it is not unlit, and is not primed again by the chain, T §7.5).
    pub due_kegs: BTreeSet<Cell>,
    /// Runtime: the halo list `safe_at` consults, sorted by source (Tier 3 S9-7: the raised Works' gifts,
    /// `works::raise::rebuild_halos`). Set only through [`Places::set_halos`], which keeps [`Places::halo_buckets`].
    pub halos: Vec<Halo>,
    /// Runtime: the halo index by 16 x 16-chunk-column bucket (S9-7): each bucket a halo touches holds its index in
    /// `halos`, in source order. A halo of 21 columns spans at most 3 buckets an axis, so at most nine.
    pub halo_buckets: std::collections::BTreeMap<(i32, i32), Vec<usize>>,
}

impl Default for Places {
    fn default() -> Self {
        Self {
            creative: false,
            standing_deeds: super::standing::DEFAULT_STANDING_DEEDS,
            roster: Roster::default(),
            lived_ticks: 0,
            next_incarnation: 1,
            scan_after: None,
            places: BTreeMap::new(),
            machines: BTreeMap::new(),
            crews: BTreeSet::new(),
            shelf_days: BTreeMap::new(),
            lighters: BTreeMap::new(),
            due_kegs: BTreeSet::new(),
            halos: Vec::new(),
            halo_buckets: std::collections::BTreeMap::new(),
        }
    }
}

/// The side of a halo bucket, in chunk columns (S9-7).
pub const HALO_BUCKET: i32 = 16;

/// The halo bucket of a chunk column.
pub const fn halo_bucket(cx: i32, cz: i32) -> (i32, i32) {
    (cx.div_euclid(HALO_BUCKET), cz.div_euclid(HALO_BUCKET))
}

impl Places {
    /// Replace the halo list (sorted by source, then incarnation) and rebuild its bucket index (S9-7).
    pub fn set_halos(&mut self, mut halos: Vec<Halo>) {
        halos.sort_by_key(|h| (h.source, h.incarnation));
        self.halo_buckets.clear();
        for (i, h) in halos.iter().enumerate() {
            let (lo, hi) = (halo_bucket(h.min.0, h.min.1), halo_bucket(h.max.0, h.max.1));
            for bx in lo.0..=hi.0 {
                for bz in lo.1..=hi.1 {
                    self.halo_buckets.entry((bx, bz)).or_default().push(i);
                }
            }
        }
        self.halos = halos;
    }

    /// The Place (of any kind) whose footprint holds a chunk column.
    pub fn place_at_column(&self, cx: i32, cz: i32) -> Option<&Place> {
        let lo = PlaceKey::new(cx.saturating_sub(HALF as i32), i32::MIN);
        let hi = PlaceKey::new(cx.saturating_add(HALF as i32), i32::MAX);
        self.places.range(lo..=hi).map(|(_, p)| p).find(|p| p.key.contains_column(cx, cz))
    }

    /// Is any Place of any kind, a removed one included, overlapping this footprint?
    pub fn overlaps_any(&self, key: PlaceKey) -> bool {
        let reach = (FOOTPRINT - 1) as i32;
        let lo = PlaceKey::new(key.cx.saturating_sub(reach), i32::MIN);
        let hi = PlaceKey::new(key.cx.saturating_add(reach), i32::MAX);
        self.places.range(lo..=hi).any(|(k, _)| key.overlaps(*k))
    }

    /// Found a new Hearth Place (T §3.1 step 3): refused when its footprint
    /// overlaps any Place, when the world holds `MAX_PLACES`, or when
    /// `next_incarnation` is spent. The founder is a member from that moment.
    /// Returns the new incarnation.
    pub fn found_hearth(
        &mut self,
        key: PlaceKey,
        founder: Option<AuthorKey>,
        hearth: Cell,
        lived_day: u32,
    ) -> Result<u32, FoundRefusal> {
        if self.overlaps_any(key) {
            return Err(FoundRefusal::Claimed);
        }
        if self.places.len() >= MAX_PLACES || self.next_incarnation == u32::MAX {
            return Err(FoundRefusal::Full);
        }
        let incarnation = self.next_incarnation;
        self.next_incarnation = incarnation.saturating_add(1);
        let mut place = Place::new(key, PlaceKind::Hearth, incarnation);
        place.hearth = Some(hearth);
        if let Some(f) = &founder {
            let row = Member { joined_seq: place.next_seq, joined_lived_day: lived_day, last_name: String::new() };
            place.next_seq = place.next_seq.saturating_add(1);
            place.members.insert(f.clone(), row);
        }
        place.founder = founder;
        self.places.insert(key, place);
        Ok(incarnation)
    }

    /// A broken Hearth makes the Place Removed on the given lived day (T §3.1).
    pub fn remove_place(&mut self, key: PlaceKey, lived_day: u32) -> bool {
        match self.places.get_mut(&key) {
            Some(p) if !p.removed() => {
                p.kind = PlaceKind::Removed;
                p.removed_lived_day = lived_day;
                true
            }
            _ => false,
        }
    }

    /// Forget every removed Place kept `REMOVED_KEPT_DAYS` lived days or more.
    pub fn expire_removed(&mut self, lived_day: u32) -> usize {
        let before = self.places.len();
        self.places.retain(|_, p| {
            !(p.removed() && lived_day.saturating_sub(p.removed_lived_day) >= REMOVED_KEPT_DAYS)
        });
        before - self.places.len()
    }
}
