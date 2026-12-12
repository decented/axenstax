//! Pure tests of the Place table, the integer step and the boons (T §14).

use std::collections::BTreeSet;

use super::boons::{boons_at, class_free_at, safe_at, Material};
use super::capacity::CountReads;
use super::land::{land4, Land, LandCounts};
use super::scan::ScanSource;
use super::state::*;
use super::step::*;
use crate::authorship::AuthorKey;

/// A scripted world for the step: every column loaded unless listed, every
/// Place active unless listed.
pub(super) struct Fake {
    pub inactive: BTreeSet<PlaceKey>,
    pub unloaded: BTreeSet<(i32, i32)>,
    pub bias: u8,
    pub crop: u8,
    pub kitchen: bool,
    pub feast: bool,
    pub looted: bool,
    pub animals: u8,
    pub days: u32,
    pub reads: Vec<(i32, i32)>,
    pub facts: std::collections::BTreeMap<Cell, super::standing::CellFacts>,
}

impl Fake {
    pub fn new() -> Self {
        Self {
            inactive: BTreeSet::new(),
            unloaded: BTreeSet::new(),
            bias: 0,
            crop: 0,
            kitchen: false,
            feast: false,
            looted: false,
            animals: 0,
            days: 0,
            reads: Vec::new(),
            facts: std::collections::BTreeMap::new(),
        }
    }
    pub fn column(&self, cx: i32, cz: i32) -> Column {
        let h = (cx.wrapping_mul(7).wrapping_add(cz.wrapping_mul(13))).rem_euclid(100) as u8;
        let eco = (100 + h).saturating_add(self.bias).min(ECO_MAX);
        let mut crops = [0u8; 10];
        crops[..4].fill(self.crop);
        let marks = u8::from(self.kitchen) * MARK_KITCHEN | u8::from(self.feast) * MARK_FEAST;
        Column { eco, aim: eco, crops, marks }
    }
}

impl ScanSource for Fake {
    fn is_active(&self, key: PlaceKey) -> bool {
        !self.inactive.contains(&key)
    }
    fn read_column(&mut self, cx: i32, cz: i32) -> Option<Column> {
        self.reads.push((cx, cz));
        (!self.unloaded.contains(&(cx, cz))).then(|| self.column(cx, cz))
    }
    fn land_counts(&self, _key: PlaceKey) -> LandCounts {
        LandCounts::default()
    }
}

impl StepReads for Fake {
    fn day_reads(&self, _key: PlaceKey) -> DayReads {
        DayReads { shelf_looted: self.looted, lived_days_max: self.days }
    }
    fn count_reads(&self, _key: PlaceKey) -> CountReads {
        CountReads { animal_kinds: self.animals, ..CountReads::default() }
    }
    fn cell_facts(&self, cell: Cell) -> Option<super::standing::CellFacts> {
        self.facts.get(&cell).cloned()
    }
}

pub(super) fn key(cx: i32, cz: i32) -> PlaceKey {
    PlaceKey::new(cx, cz)
}

/// A table with one founded Hearth Place per key.
pub(super) fn table(keys: &[(i32, i32)]) -> Places {
    let mut p = Places::default();
    for &(cx, cz) in keys {
        p.found_hearth(key(cx, cz), Some(AuthorKey::Local(0)), (cx * 16 + 8, 64, cz * 16 + 8), 0).unwrap();
    }
    p
}

pub(super) fn ctx(pace: u8, tick: u64, present: bool) -> StepCtx {
    StepCtx { turn: pace, tick_counter: tick, lived_day: 0, anyone_present: present, standing_deeds: super::standing::DEFAULT_STANDING_DEEDS }
}

/// An alive Place of one Hearth with its first `n` rungs Plentiful.
fn alive_place(n: usize) -> Places {
    let mut t = table(&[(0, 0)]);
    let p = t.places.get_mut(&key(0, 0)).unwrap();
    p.life_known = true;
    p.life = 600;
    for r in p.rungs.iter_mut().take(n) {
        *r = RungState { progress: FULL, plentiful: true };
    }
    t
}

#[test]
fn a_place_is_the_nine_by_nine_columns_round_its_hearth() {
    let k = key(10, -3);
    assert_eq!(k.column_at(0), Some((6, -7)), "low corner first");
    assert_eq!(k.column_at(1), Some((6, -6)), "x outer, z inner");
    assert_eq!(k.column_at(9), Some((7, -7)));
    assert_eq!(k.column_at(40), Some((10, -3)), "the Hearth's own column is the centre");
    assert_eq!(k.column_at(80), Some((14, 1)));
    assert_eq!(k.column_at(81), None);
    let mut seen = BTreeSet::new();
    for i in 0..FOOTPRINT_COLUMNS {
        let (cx, cz) = k.column_at(i).unwrap();
        assert_eq!(k.index_of(cx, cz), Some(i));
        seen.insert((cx, cz));
    }
    assert_eq!(seen.len(), 81);
    assert_eq!(k.index_of(5, -3), None);
    assert_eq!(k.index_of(15, -3), None);
    assert_eq!(k.index_of(10, 2), None);
    // A block coordinate lies in its chunk column, negatives included.
    assert_eq!(PlaceKey::column_of(-1), -1);
    assert_eq!(PlaceKey::column_of(-16), -1);
    assert_eq!(PlaceKey::column_of(-17), -2);
    let t = table(&[(0, 0)]);
    assert!(t.place_at_column(-4, 4).is_some());
    assert!(t.place_at_column(4, -4).is_some());
    assert!(t.place_at_column(5, 0).is_none());
    assert!(t.place_at_column(0, -5).is_none());
    // Footprints at the edge of the integer range never wrap or panic.
    assert_eq!(key(i32::MAX, 0).column_at(80), None);
    assert!(!key(i32::MIN, i32::MAX).overlaps(key(i32::MAX, i32::MIN)));
}

#[test]
fn two_hearths_cannot_claim_the_same_column() {
    let mut t = table(&[(0, 0)]);
    let a = AuthorKey::Local(1);
    assert_eq!(t.found_hearth(key(0, 0), Some(a.clone()), (8, 64, 8), 0), Err(FoundRefusal::Claimed));
    assert_eq!(t.found_hearth(key(8, 8), Some(a.clone()), (136, 64, 136), 0), Err(FoundRefusal::Claimed));
    assert_eq!(t.found_hearth(key(-8, 0), Some(a.clone()), (-120, 64, 8), 0), Err(FoundRefusal::Claimed));
    assert_eq!(t.found_hearth(key(9, 0), Some(a.clone()), (152, 64, 8), 0), Ok(2), "9 apart does not overlap");
    // A removed Place still holds its land and still counts.
    assert!(t.remove_place(key(0, 0), 4));
    assert_eq!(t.found_hearth(key(4, 4), Some(a.clone()), (72, 64, 72), 4), Err(FoundRefusal::Claimed));
    assert!(t.overlaps_any(key(-8, -8)));
    // Incarnations are never reused.
    assert_eq!(t.expire_removed(6), 0);
    assert_eq!(t.expire_removed(7), 1, "kept for 3 lived days, forgotten at the third");
    assert_eq!(t.found_hearth(key(0, 0), Some(a), (8, 64, 8), 7), Ok(3));
}

#[test]
fn a_world_holds_at_most_1024_places_removed_ones_included() {
    let mut t = Places::default();
    for i in 0..32 {
        for j in 0..32 {
            t.found_hearth(key(i * 9, j * 9), None, (0, 64, 0), 0).unwrap();
        }
    }
    assert_eq!(t.places.len(), MAX_PLACES);
    assert_eq!(t.found_hearth(key(-100, -100), None, (0, 64, 0), 0), Err(FoundRefusal::Full));
    assert!(t.remove_place(key(0, 0), 1));
    assert_eq!(t.found_hearth(key(-100, -100), None, (0, 64, 0), 1), Err(FoundRefusal::Full));
    let mut spent = Places { next_incarnation: u32::MAX, ..Places::default() };
    assert_eq!(spent.found_hearth(key(0, 0), None, (0, 64, 0), 0), Err(FoundRefusal::Full));
}

#[test]
fn a_rung_cannot_start_until_the_one_below_is_plentiful() {
    let unit = unit_ticks(1).unwrap();
    let need = [4u32; 5];
    let s = [8u32; 5];
    let mut rungs = [RungState::default(); 5];
    step_rungs(&mut rungs, &s, &need, true, 2, 15, unit);
    assert!(rungs[0].progress > 0, "Food has nothing below it");
    for r in &rungs[1..] {
        assert_eq!(r.progress, 0, "nothing above Food can start while Food is short");
    }
    // The rung below is read as it stood at the start of the step: Wood does not
    // start on the step Food turns Plentiful.
    rungs[0] = RungState { progress: FULL - 1, plentiful: false };
    step_rungs(&mut rungs, &s, &need, true, 2, 15, unit);
    assert!(rungs[0].plentiful);
    assert_eq!(rungs[1].progress, 0);
    step_rungs(&mut rungs, &s, &need, true, 2, 15, unit);
    assert!(rungs[1].progress > 0);
    // A rung already part-way falls when the one below is not Plentiful.
    let mut rungs = [RungState::default(); 5];
    rungs[1] = RungState { progress: 600_000_000, plentiful: false };
    step_rungs(&mut rungs, &s, &need, true, 2, 15, unit);
    assert!(rungs[1].progress < 600_000_000);
}

#[test]
fn at_supply_zero_strain_one_and_ballast_one_slip_runs_at_a_quarter_of_the_rise() {
    for pace in 1..=3 {
        let unit = unit_ticks(pace).unwrap();
        for r in Rung::ALL {
            for ne in 1..=30 {
                let up = rise(ne, ne, r.w10(), unit);
                let down = fall(ne, 0, 2, 15, r.w10(), unit);
                assert!(up >= 4 * down && up - 4 * down <= 3, "pace {pace} {r:?} need {ne}: {up} vs {down}");
            }
        }
    }
}

#[test]
fn slip_at_its_fastest_is_slower_than_the_slowest_rise() {
    for pace in 1..=3 {
        let unit = unit_ticks(pace).unwrap();
        for r in Rung::ALL {
            for ne in 1..=30 {
                let up = rise(ne, ne, r.w10(), unit);
                let down = fall(ne, 0, 6, 15, r.w10(), unit);
                assert!(down < up, "pace {pace} {r:?} need {ne}: fall {down} must stay under rise {up}");
                assert!(4 * down <= 3 * up + 3, "three quarters at most: {down} vs {up}");
            }
        }
    }
}

#[test]
fn a_long_lived_place_slips_more_slowly() {
    assert_eq!(ballast15_of(0), 15);
    assert_eq!(ballast15_of(1), 16);
    assert_eq!(ballast15_of(60), 75);
    assert_eq!(ballast15_of(5_000), 75, "capped at five times");
    let unit = unit_ticks(2).unwrap();
    let young = fall(12, 0, 4, ballast15_of(0), 10, unit);
    let old = fall(12, 0, 4, ballast15_of(60), 10, unit);
    assert!(old * 5 <= young && old * 5 + 5 > young, "{old} is a fifth of {young}");
}

#[test]
fn a_strain_input_changes_nothing_until_the_next_day_mark() {
    let mut t = alive_place(0);
    let mut w = Fake::new();
    let day1 = 24_000u64;
    // The first step on day 1 takes the mark.
    step_places(&mut t, &ctx(1, day1, true), &mut w);
    let p = &t.places[&key(0, 0)];
    assert_eq!(p.day_marked, 1);
    assert_eq!(p.strain2, 2, "alive, nothing looted, nothing stripped");
    // A looting mid-day changes nothing.
    w.looted = true;
    for i in 1..50 {
        step_places(&mut t, &ctx(1, day1 + 20 * i, true), &mut w);
    }
    assert_eq!(t.places[&key(0, 0)].strain2, 2);
    // The next day's mark reads it.
    step_places(&mut t, &ctx(1, 2 * day1, true), &mut w);
    assert_eq!(t.places[&key(0, 0)].strain2, 3);
    assert_eq!(t.places[&key(0, 0)].day_marked, 2);
    // "Other than", not "later than": a clock clamped back still marks.
    step_places(&mut t, &ctx(1, day1, true), &mut w);
    assert_eq!(t.places[&key(0, 0)].day_marked, 1);
}

#[test]
fn a_quiet_place_cannot_rise_whatever_its_mills() {
    let unit = unit_ticks(1).unwrap();
    let mut rungs = [RungState::default(); 5];
    step_rungs(&mut rungs, &[2; 5], &[1; 5], false, 2, 15, unit);
    assert!(rungs.iter().all(|r| r.progress == 0), "supply twice the need, and still nothing");
    // Held, not falling: quiet is not scarcity.
    let mut rungs = [RungState { progress: 700_000_000, plentiful: true }; 5];
    step_rungs(&mut rungs, &[2; 5], &[1; 5], false, 2, 15, unit);
    assert!(rungs.iter().all(|r| r.progress == 700_000_000));
    // Through the whole step: Life unknown means quiet.
    let mut t = table(&[(0, 0)]);
    let mut w = Fake::new();
    w.crop = 16;
    w.kitchen = true;
    w.feast = true;
    w.animals = 3;
    w.unloaded = (0..9).flat_map(|x| (0..9).map(move |z| (x - 4, z - 4))).collect();
    let full = Column { eco: 100, aim: 100, crops: [16; 10], marks: MARK_KITCHEN | MARK_FEAST };
    t.places.get_mut(&key(0, 0)).unwrap().columns = [full; FOOTPRINT_COLUMNS];
    for i in 0..200 {
        step_places(&mut t, &ctx(1, 20 * (i + 1), true), &mut w);
    }
    let p = &t.places[&key(0, 0)];
    assert!(p.life_known && !p.alive(), "aim 100 is a Life of 400: quiet");
    assert_eq!(p.capacity[0], 15, "the capacity is counted");
    assert_eq!(p.rungs[0].progress, 0, "and goes nowhere");
}

#[test]
fn at_full_tide_one_working_mill_is_enough() {
    for pace in 1..=3 {
        let unit = unit_ticks(pace).unwrap();
        for lived in [tide_span(unit), tide_span(unit) + 1, u64::MAX] {
            for land in [None, Some(Land::Farmland), Some(Land::Woodland), Some(Land::Upland), Some(Land::Stripped)] {
                assert_eq!(need_effs(land, pace, lived), [1; 5], "pace {pace} land {land:?}");
            }
        }
    }
    let unit = unit_ticks(3).unwrap();
    let mut rungs = [RungState { progress: FULL, plentiful: true }, RungState::default(), RungState::default(), RungState::default(), RungState::default()];
    let ne = need_effs(None, 3, tide_span(unit));
    let s = supplies(&[15, 2, 3, 3, 3], &ne);
    step_rungs(&mut rungs, &s, &ne, true, 2, 15, unit);
    assert!(rungs[1].progress > 0, "one Sawmill (+2) starts Wood at full tide");
}

#[test]
fn an_idle_world_does_not_drift() {
    let mut t = alive_place(0);
    let mut w = Fake::new();
    for i in 0..100 {
        step_places(&mut t, &ctx(2, 20 * (i + 1), false), &mut w);
    }
    assert_eq!(t.lived_ticks, 0, "nobody present: the tide does not advance");
    step_places(&mut t, &ctx(2, 2_020, true), &mut w);
    assert_eq!(t.lived_ticks, 20);
    // Creative pauses everything, frozen not reset.
    let frozen = t.clone();
    t.creative = true;
    let mut frozen_creative = frozen;
    frozen_creative.creative = true;
    for i in 0..50 {
        step_places(&mut t, &ctx(2, 3_000 + 20 * i, true), &mut w);
    }
    assert_eq!(t, frozen_creative);
    // Pace 0 is no turn at all.
    t.creative = false;
    let before = t.clone();
    step_places(&mut t, &ctx(0, 9_000, true), &mut w);
    assert_eq!(t, before);
    // A Place nobody stands in holds steady while the tide still runs.
    w.inactive.insert(key(0, 0));
    let held = t.places[&key(0, 0)].clone();
    for i in 0..30 {
        step_places(&mut t, &ctx(2, 10_000 + 20 * i, true), &mut w);
    }
    assert_eq!(t.places[&key(0, 0)], held);
    assert_eq!(t.lived_ticks, 20 + 30 * 20);
}

#[test]
fn plentiful_holds_until_progress_falls_below_half() {
    let mut r = RungState { progress: FULL, plentiful: false };
    r.relatch();
    assert_eq!(r.phase(), RungPhase::Plentiful);
    for p in [999_999_999, 750_000_000, 500_000_000] {
        r.progress = p;
        r.relatch();
        assert_eq!(r.phase(), RungPhase::Plentiful, "at {p}");
    }
    r.progress = 499_999_999;
    r.relatch();
    assert_eq!(r.phase(), RungPhase::Scarce);
    // On the way up it is Turning from half and Plentiful only at 10^9.
    r.progress = 500_000_000;
    r.relatch();
    assert_eq!(r.phase(), RungPhase::Turning);
    r.progress = 999_999_999;
    r.relatch();
    assert_eq!(r.phase(), RungPhase::Turning);
    r.progress = FULL;
    r.relatch();
    assert_eq!(r.phase(), RungPhase::Plentiful);
}

#[test]
fn saga_progress_never_stalls_at_the_smallest_step() {
    let unit = unit_ticks(3).unwrap();
    assert_eq!(rise(1, 1, Rung::Air.w10(), unit), 22_222, "2*10^11 / (25 * 360,000), rounded down");
    let (mut progress, mut steps) = (0u64, 0u32);
    while progress < u64::from(FULL) {
        progress += 22_222;
        steps += 1;
    }
    assert_eq!(steps, 45_001, "22,222 x 45,000 is 999,990,000, just short");
    assert_eq!(u64::from(steps) * STEP_TICKS, 900_020, "12.5 hours (900,000 ticks) and one second");
    // The smallest non-zero fall: Iron at Saga, need 17, supply 8, strain2 2, ballast15 75.
    assert_eq!(fall(17, 8, 2, 75, Rung::Iron.w10(), unit), 81);
    let (mut min_fall, mut min_rise) = (u64::MAX, u64::MAX);
    for r in Rung::ALL {
        let land_max = [None, Some(Land::Farmland), Some(Land::Woodland), Some(Land::Upland)]
            .into_iter()
            .map(|l| need_eff(r.base_need(), land4(l, r), 4, 0, unit))
            .max()
            .unwrap();
        for ne in 1..=land_max {
            min_rise = min_rise.min(rise(ne, ne, r.w10(), unit));
            for s in 0..ne {
                if 2 * s < ne {
                    for strain in 2..=6 {
                        min_fall = min_fall.min(fall(ne, s, strain, 75, r.w10(), unit));
                    }
                }
            }
        }
    }
    assert_eq!(min_fall, 81, "every other rung's smallest fall is larger");
    assert_eq!(min_rise, 22_222, "no rise at Saga is smaller than the Air floor");
    // The largest step is Sprint, Food, supply 2.
    assert_eq!(rise(12, 24, Rung::Food.w10(), unit_ticks(1).unwrap()), 2_777_777);
}

#[test]
fn the_fall_is_never_worked_where_half_the_need_is_met() {
    let unit = unit_ticks(2).unwrap();
    for ne in 1..=30 {
        for s in 0..=2 * ne {
            if 2 * s >= ne {
                assert_eq!(fall(ne, s, 6, 15, 10, unit), 0, "need {ne} supply {s}: no wrap, no fall");
            }
        }
    }
    // The step holds there, quiet or not, and never works `fall` out: a hold
    // branch that called it would pass the progress check, because `fall` is 0
    // there, so the call count is what proves the spec's "never worked".
    let fall_calls = || super::step::FALL_CALLS.with(|n| n.get());
    for alive in [true, false] {
        for supply in [2u32, 3] {
            let mut rungs = [RungState { progress: 600_000_000, plentiful: true }; 5];
            let before = fall_calls();
            step_rungs(&mut rungs, &[supply; 5], &[4; 5], alive, 6, 15, unit);
            assert!(rungs.iter().all(|r| r.progress == 600_000_000), "supply {supply} of 4, alive {alive}");
            assert_eq!(fall_calls(), before, "supply {supply} of 4, alive {alive}: fall was worked out");
        }
    }
    // The counter does see a fall: below half the need it is worked out, once a rung.
    let mut rungs = [RungState { progress: 600_000_000, plentiful: true }; 5];
    let before = fall_calls();
    step_rungs(&mut rungs, &[1; 5], &[4; 5], true, 6, 15, unit);
    assert_eq!(fall_calls(), before + 5, "the counter is live");
    assert!(rungs.iter().all(|r| r.progress < 600_000_000));
    let mut rungs = [RungState { progress: 600_000_000, plentiful: true }; 5];
    step_rungs(&mut rungs, &[4; 5], &[4; 5], false, 6, 15, unit);
    assert!(rungs.iter().all(|r| r.progress == 600_000_000), "a quiet place holds even at full supply");
}

#[test]
fn need_eff_at_saga_on_upland_does_not_overflow() {
    let unit = unit_ticks(3).unwrap();
    let d = tide_span(unit);
    let land = land4(Some(Land::Upland), Rung::Food);
    assert_eq!(2 * 12 * land * 4 * d + 8 * d, 4_216_320_000, "the numerator the spec states");
    assert!(4_216_320_000u64 < u64::from(u32::MAX));
    assert_eq!(need_eff(12, land, 4, 0, unit), 30);
    let mut largest = 0;
    for pace in 1..=3 {
        let unit = unit_ticks(pace).unwrap();
        for land in [None, Some(Land::Farmland), Some(Land::Woodland), Some(Land::Upland), Some(Land::Stripped), Some(Land::Mixed), Some(Land::Village)] {
            for lived in [0, 1, unit, 5 * unit, tide_span(unit) - 1, tide_span(unit), u64::MAX] {
                for v in need_effs(land, pace, lived) {
                    assert!(v >= 1);
                    largest = largest.max(v);
                }
            }
        }
    }
    assert_eq!(largest, 30);
}

#[test]
fn a_rungs_step_is_zero_unless_turning_and_rises_at_each_eighth() {
    let at = |progress: u32, plentiful: bool| step_of(&RungState { progress, plentiful });
    assert_eq!(at(499_999_999, false), 0, "Scarce");
    assert_eq!(at(500_000_000, false), 0);
    assert_eq!(at(624_999_999, false), 0);
    assert_eq!(at(625_000_000, false), 1);
    assert_eq!(at(749_999_999, false), 1);
    assert_eq!(at(750_000_000, false), 2);
    assert_eq!(at(874_999_999, false), 2);
    assert_eq!(at(875_000_000, false), 3);
    assert_eq!(at(999_999_999, false), 3);
    assert_eq!(at(FULL, true), 0, "Plentiful");
    assert_eq!(at(700_000_000, true), 0, "a Plentiful rung fallen to 700,000,000");
}

#[test]
fn the_stage_is_the_highest_unbroken_run_of_plentiful_rungs() {
    let stage = |flags: [bool; 5]| stage_of(&flags.map(|plentiful| RungState { progress: if plentiful { FULL } else { 0 }, plentiful }));
    assert_eq!(stage([false; 5]), Stage::Wild);
    assert_eq!(stage([true, false, false, false, false]), Stage::Camp);
    assert_eq!(stage([true, true, false, false, false]), Stage::Camp, "Wood alone is still Camp");
    assert_eq!(stage([false, true, true, true, true]), Stage::Wild, "a run from Food only");
    assert_eq!(stage([true, true, true, false, false]), Stage::Hamlet);
    assert_eq!(stage([true, true, true, true, false]), Stage::Village);
    assert_eq!(stage([true; 5]), Stage::Town);
}

#[test]
fn boons_follow_the_rung_and_the_stage_and_need_the_place_alive() {
    let mut t = alive_place(2);
    let (x, z) = (8, 8);
    let b = boons_at(&t, 1, x, z);
    assert!(b.fed && b.free.contains(Material::Wood) && !b.free.contains(Material::Stone));
    assert!(!b.safe && !b.crews && !b.air, "Food and Wood is still Camp");
    assert!(class_free_at(&t, 1, x, z, Material::Wood));
    assert!(!class_free_at(&t, 1, x, z, Material::Stone));
    assert!(boons_at(&t, 1, 200, 8) == super::boons::Boons::default(), "outside every Place");
    // Hamlet: safe, and its footprint answers with its key.
    t = alive_place(3);
    assert_eq!(safe_at(&t, x, z), Some(key(0, 0)));
    assert!(boons_at(&t, 1, x, z).safe && !boons_at(&t, 1, x, z).crews);
    assert!(boons_at(&alive_place(4), 1, x, z).crews);
    assert!(boons_at(&alive_place(5), 1, x, z).air);
    // Quiet: every freedom suspended, safe too (it needs the place alive).
    t.places.get_mut(&key(0, 0)).unwrap().life = 449;
    assert_eq!(boons_at(&t, 1, x, z), Default::default());
    t.places.get_mut(&key(0, 0)).unwrap().life_known = false;
    t.places.get_mut(&key(0, 0)).unwrap().life = 900;
    assert_eq!(safe_at(&t, x, z), None, "an unmeasured Place is not alive");
    // Creative and pace 0: every field false except `safe`.
    let mut t = alive_place(3);
    t.creative = true;
    let b = boons_at(&t, 1, x, z);
    assert!(!b.fed && b.free.0 == 0 && b.safe);
    t.creative = false;
    let b = boons_at(&t, 0, x, z);
    assert!(!b.fed && b.safe);
    // Removed: nothing.
    t.remove_place(key(0, 0), 1);
    assert_eq!(boons_at(&t, 1, x, z), Default::default());
}

#[test]
fn a_safe_footprint_wins_over_any_halo_and_the_lowest_key_wins_between_halos() {
    let mut t = alive_place(3);
    for k in [(30, 0), (40, 0)] {
        let mut p = Place::new(key(k.0, k.1), PlaceKind::Village, 9);
        p.life_known = true;
        p.life = 700;
        p.rungs = [RungState { progress: FULL, plentiful: true }; 5];
        t.places.insert(key(k.0, k.1), p);
    }
    // An unsafe Place with a halo never answers.
    t.places.insert(key(60, 0), Place::new(key(60, 0), PlaceKind::Village, 10));
    let cover = |source: (i32, i32)| Halo { source: key(source.0, source.1), incarnation: if source.0 == 60 { 10 } else { 9 }, min: (-10, -10), max: (50, 10) };
    t.set_halos(vec![cover((40, 0)), cover((30, 0)), cover((60, 0))]);
    // Column (0,0): the footprint of a safe Place wins over both halos.
    assert_eq!(safe_at(&t, 8, 8), Some(key(0, 0)));
    // Column (10,0) is in no footprint: of the safe halos, the lowest key.
    assert_eq!(safe_at(&t, 10 * 16, 8), Some(key(30, 0)));
    // The halo of an unsafe source does not count.
    t.set_halos(vec![cover((60, 0))]);
    assert_eq!(safe_at(&t, 10 * 16, 8), None);
    // A halo covers a column of an unsafe footprint's Place too.
    t.set_halos(vec![cover((30, 0))]);
    t.places.get_mut(&key(0, 0)).unwrap().life = 100;
    assert_eq!(safe_at(&t, 8, 8), Some(key(30, 0)));
}

#[test]
fn a_full_farm_waits_for_the_tide_only_while_the_next_rung_cannot_rise() {
    for pace in [1, 2, 3] {
        let mut places = alive_place(0);
        let mut world = Fake::new();
        world.crop = 16;
        world.kitchen = true;
        world.animals = 3;
        world.feast = true;
        step_places(&mut places, &ctx(pace, 20, true), &mut world);
        let p = &places.places[&key(0, 0)];
        assert_eq!(p.capacity[0], 15);
        assert_eq!(p.asks, [0; 3]);
        assert_eq!(p.waiting_for_time, pace == 3);
        if pace != 3 {
            continue;
        }
        places.lived_ticks = 3_060_000 - STEP_TICKS;
        step_places(&mut places, &ctx(3, 40, true), &mut world);
        assert!(places.places[&key(0, 0)].waiting_for_time, "rounding still requires 16");
        step_places(&mut places, &ctx(3, 60, true), &mut world);
        let place = &places.places[&key(0, 0)];
        assert!(!place.waiting_for_time, "the tide eased between recounts");
        assert!(place.rungs[0].progress > 0);
    }

    let mut places = alive_place(0);
    step_places(&mut places, &ctx(3, 20, true), &mut Fake::new());
    let p = &places.places[&key(0, 0)];
    assert!(!p.waiting_for_time && p.asks.contains(&4), "missing capacity calls for work");
}

#[test]
fn the_hearth_rechecks_the_wait_on_the_first_active_step_after_a_break() {
    let mut places = alive_place(0);
    let k = key(0, 0);
    let p = places.places.get_mut(&k).unwrap();
    p.capacity[0] = 15;
    p.counted_tick = Some(20);
    p.waiting_for_time = true;
    p.stocked = true;
    let (mut reopened, pace) = Places::from_saved(places.to_saved(3));
    let p = &reopened.places[&k];
    assert!(!p.stocked && !p.waiting_for_time, "cues are transient");
    let mut world = Fake::new();
    world.inactive.insert(k);
    step_places(&mut reopened, &ctx(pace, 40, false), &mut world);
    assert_eq!(reopened.lived_ticks, 0, "no progress while everyone is away");
    world.inactive.clear();
    step_places(&mut reopened, &ctx(pace, 60, true), &mut world);
    assert!(reopened.places[&k].waiting_for_time);
    assert_eq!(reopened.places[&k].counted_tick, Some(20), "computed before the next recount");
    reopened.lived_ticks = 3_060_000;
    let (mut eased, pace) = Places::from_saved(reopened.to_saved(3));
    step_places(&mut eased, &ctx(pace, 80, true), &mut world);
    assert!(!eased.places[&k].waiting_for_time);
}
