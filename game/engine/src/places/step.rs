//! The integer step (T §4.2 to §4.5, §11.1). Pure: every world read comes in
//! through [`StepReads`] and [`StepCtx`]; the table is `BTreeMap`s and integers.
//!
//! Widths and checked arithmetic are as T §4.2, §4.3 and §11.2 state them:
//! `need_eff` in `u64`, `rise` in `u64`, `fall` in `u128`, every elapsed-time
//! test with `checked_sub`, lived days with `saturating_sub`.

use super::capacity::{count, CountReads};
use super::land::{asks, land4};
use super::scan::{ease_life, spend_slots, ScanSource, SCAN_SLOTS};
use super::standing::{day_mark_deeds, CellFacts};
use super::state::{Cell, Place, PlaceKey, PlaceKind, Places, Rung, RungState, FULL};

/// A Places step runs every 20 ticks (`dt`).
pub const STEP_TICKS: u64 = 20;
/// A capacity count is due this many ticks after the last (T §4.2).
pub const RECOUNT_TICKS: u64 = 1_200;
/// What the day mark's `ballast15` adds at most (T §4.5).
pub const BALLAST_LIVED_DAYS_CAP: u32 = 60;

/// `unit` in ticks for a pace (T §2.1): Sprint 12 min, Steady 60 min, Saga 5 hours.
/// `None` for pace 0 (no turn) and for a value that is no pace.
pub const fn unit_ticks(turn: u8) -> Option<u64> {
    match turn {
        1 => Some(14_400),
        2 => Some(72_000),
        3 => Some(360_000),
        _ => None,
    }
}

/// The pace's need weight in halves: Sprint 1, Steady 2, Saga 4.
pub const fn pace2(turn: u8) -> Option<u64> {
    match turn {
        1 => Some(1),
        2 => Some(2),
        3 => Some(4),
        _ => None,
    }
}

/// `D`, the tide's span: three times the whole unhurried ladder (T §4.4).
pub const fn tide_span(unit: u64) -> u64 {
    24 * unit
}

/// `need_eff` (T §4.2), in `u64`: `max(1, (2*need*land4*pace2*rest + 8*D) / (16*D))`
/// with `rest = D - min(lived_ticks, D)`.
pub fn need_eff(need: u32, land4: u64, pace2: u64, lived_ticks: u64, unit: u64) -> u32 {
    let d = tide_span(unit);
    let rest = d - lived_ticks.min(d);
    let num = 2 * u64::from(need) * land4 * pace2 * rest + 8 * d;
    let v = (num / (16 * d)).max(1);
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// The effective needs of a Place's five rungs without a neighbour's gift.
pub fn need_effs(land: Option<super::land::Land>, turn: u8, lived_ticks: u64) -> [u32; 5] {
    need_effs_for(land, turn, lived_ticks, false)
}

/// Irrigation reduces Food's base by a quarter, once. All rungs still take the same land, pace,
/// tide and single rounding step. The gift supplies no food of its own.
pub fn need_effs_for(land: Option<super::land::Land>, turn: u8, lived_ticks: u64, irrigated: bool) -> [u32; 5] {
    let (Some(unit), Some(p2)) = (unit_ticks(turn), pace2(turn)) else { return [1; 5] };
    Rung::ALL.map(|r| {
        let base = r.base_need();
        let need = if irrigated && r == Rung::Food { base - base / 4 } else { base };
        need_eff(need, land4(land, r), p2, lived_ticks, unit)
    })
}

/// Supply per rung: `s = min(capacity, 2 * need_eff)`.
pub fn supplies(capacity: &[u16; 5], need_eff: &[u32; 5]) -> [u32; 5] {
    let mut s = [0u32; 5];
    for i in 0..5 {
        s[i] = u32::from(capacity[i]).min(need_eff[i].saturating_mul(2));
    }
    s
}

/// `rise` in billionths, in `u64`, rounded down:
/// `10^9 * dt * s * 10 / (need_eff * w10 * unit)`.
pub fn rise(need_eff: u32, s: u32, w10: u64, unit: u64) -> u64 {
    let num = 1_000_000_000u64 * STEP_TICKS * u64::from(s) * 10;
    let den = u64::from(need_eff) * w10 * unit;
    num.checked_div(den).unwrap_or(0)
}

#[cfg(test)]
thread_local! {
    /// Test only: how many times `fall` has been worked on this thread, so a
    /// test can see that a branch the spec says never works it does not.
    pub(super) static FALL_CALLS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// `fall` in billionths, in `u128`, rounded down:
/// `10^9 * dt * (need_eff - 2s) * strain2 * 15 * 10 / (need_eff * 2 * ballast15 * 4 * w10 * unit)`.
/// Only meaningful where `2s < need_eff`; elsewhere it is 0 rather than a wrap.
pub fn fall(need_eff: u32, s: u32, strain2: u8, ballast15: u8, w10: u64, unit: u64) -> u64 {
    #[cfg(test)]
    FALL_CALLS.with(|n| n.set(n.get() + 1));
    let Some(gap) = need_eff.checked_sub(s.saturating_mul(2)).filter(|g| *g > 0) else { return 0 };
    let num = 1_000_000_000u128
        * u128::from(STEP_TICKS)
        * u128::from(gap)
        * u128::from(strain2)
        * 15
        * 10;
    let den = u128::from(need_eff) * 2 * u128::from(ballast15) * 4 * u128::from(w10) * u128::from(unit);
    u64::try_from(num.checked_div(den).unwrap_or(0)).unwrap_or(u64::MAX)
}

/// One step of the five rungs of a Place (T §4.3). The rung below is read as it
/// stood at the start of the step, so the order of the rungs does not matter.
pub fn step_rungs(
    rungs: &mut [RungState; 5],
    s: &[u32; 5],
    need_eff: &[u32; 5],
    alive: bool,
    strain2: u8,
    ballast15: u8,
    unit: u64,
) {
    let before = *rungs;
    for r in Rung::ALL {
        let i = r.index();
        let below_ok = r.below().is_none_or(|b| before[b.index()].is_plentiful());
        let (ne, sv, w10) = (need_eff[i], s[i], r.w10());
        let st = &mut rungs[i];
        if !below_ok {
            let f = fall(ne, 0, strain2, ballast15, w10, unit);
            st.progress = st.progress.saturating_sub(u32::try_from(f).unwrap_or(u32::MAX));
        } else if sv >= ne && alive {
            let up = rise(ne, sv, w10, unit);
            st.progress = (u64::from(st.progress) + up).min(u64::from(FULL)) as u32;
        } else if 2 * u64::from(sv) >= u64::from(ne) {
            // holds
        } else {
            let f = fall(ne, sv, strain2, ballast15, w10, unit);
            st.progress = st.progress.saturating_sub(u32::try_from(f).unwrap_or(u32::MAX));
        }
        st.relatch();
    }
}

/// What the day mark reads of the place that no saved column holds (T §4.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DayReads {
    /// Any Commons Shelf in the place is marked looted.
    pub shelf_looted: bool,
    /// The largest lived-day count among the place's columns (Tier 2 use record).
    pub lived_days_max: u32,
}

/// Take the day mark on the first step in a day other than `day_marked` (T §4.5):
/// move `eco_mark` to `eco_mark_prev`, set `eco_mark` to the scanned mean, and
/// re-read `strain2` and `ballast15`. Returns whether a mark was taken. The deed
/// checks of T §7.2 run at the same moment (`standing::day_mark_deeds`, called by the step).
pub fn take_day_mark(place: &mut Place, day: u32, reads: &DayReads) -> bool {
    if day == place.day_marked {
        return false;
    }
    place.day_marked = day;
    place.eco_mark_prev = place.eco_mark;
    place.eco_mark = place.eco_mean_permille().unwrap_or(0).min(1_000) as u16;
    place.strain2 = strain2_of(place.quiet(), reads.shelf_looted, place.eco_mark_prev, place.eco_mark);
    place.ballast15 = ballast15_of(reads.lived_days_max);
    true
}

/// `strain2` (T §4.5): 2, plus 2 while quiet, 1 for a looted Shelf, 1 when the
/// place has been stripped by 150 permille or more since the previous mark;
/// capped at 6. A place that grew greener gives a negative difference.
pub fn strain2_of(quiet: bool, shelf_looted: bool, eco_mark_prev: u16, eco_mark: u16) -> u8 {
    let stripped = i32::from(eco_mark_prev) - i32::from(eco_mark) >= 150;
    (2 + if quiet { 2 } else { 0 } + u8::from(shelf_looted) + u8::from(stripped)).min(6)
}

/// `ballast15 = 15 + min(60, lived_days)`.
pub fn ballast15_of(lived_days_max: u32) -> u8 {
    (15 + lived_days_max.min(BALLAST_LIVED_DAYS_CAP)) as u8
}

/// Is a capacity recount due (T §4.2)? A stamp ahead of the clock counts as due.
pub fn recount_due(counted_tick: Option<u64>, tick_counter: u64) -> bool {
    match counted_tick {
        None => true,
        Some(t) => tick_counter.checked_sub(t).is_none_or(|age| age >= RECOUNT_TICKS),
    }
}

/// What a Places step reads from outside the table, besides the scan.
pub trait StepReads: ScanSource {
    /// A neighbour's live Aqueduct reached the centre at the start of this step (W §3.7).
    fn irrigated(&self, _key: PlaceKey) -> bool {
        false
    }
    fn day_reads(&self, key: PlaceKey) -> DayReads;
    /// One cell as the deed checks of the day mark read it (T §7.2); `None` when the cell's
    /// column is not held (nothing can be said of it). Must not read the Place table, which the
    /// step has taken out of the world.
    fn cell_facts(&self, cell: Cell) -> Option<CellFacts>;
    fn count_reads(&self, key: PlaceKey) -> CountReads;
}

/// The clock and the world's pace, for one step.
#[derive(Clone, Copy, Debug)]
pub struct StepCtx {
    pub turn: u8,
    pub tick_counter: u64,
    /// `use_record`'s lived-day counter.
    pub lived_day: u32,
    /// A living player body is present anywhere in the world (T §4.4).
    pub anyone_present: bool,
    /// Different deed kinds a guest needs to become of a place (T §7.2, `standing_deeds`).
    pub standing_deeds: u8,
}

/// One Places step (T §11.1, "Each run"), in its order: add to `lived_ticks`,
/// expire removed Places, spend the 3 scan slots, then for each active Place in
/// key order ease Life, take the day mark, recount when due and step the rungs.
/// Pace 0 and Creative step nothing, and the expiry of removed Places is part
/// of that (T §2.3: state frozen). (The Hearth-cell check, village founding and
/// keg lighters need the world and are done by the caller before this; the
/// caller skips them while `Places::creative` is set, village founding too.)
pub fn step_places(places: &mut Places, ctx: &StepCtx, reads: &mut dyn StepReads) {
    let Some(unit) = unit_ticks(ctx.turn) else { return };
    if places.creative {
        return;
    }
    if ctx.anyone_present {
        places.lived_ticks = places.lived_ticks.saturating_add(STEP_TICKS);
    }
    places.expire_removed(ctx.lived_day);
    spend_slots(places, SCAN_SLOTS, reads);
    let lived_ticks = places.lived_ticks;
    let keys: Vec<PlaceKey> = places.places.keys().copied().collect();
    for key in keys {
        let Some(place) = places.places.get_mut(&key) else { continue };
        if place.kind == PlaceKind::Removed || !reads.is_active(key) {
            continue;
        }
        step_place(place, ctx, lived_ticks, unit, reads);
    }
}

fn step_place(place: &mut Place, ctx: &StepCtx, lived_ticks: u64, unit: u64, reads: &mut dyn StepReads) {
    if place.life_known
        && let Some(aim) = place.aim_mean()
    {
        let (life, rem) = ease_life(place.life, place.life_rem, aim);
        place.life = life;
        place.life_rem = rem;
    }
    place.note_alive();
    let day = crate::shelf::day_of_tick(ctx.tick_counter);
    if day != place.day_marked {
        let day_reads = reads.day_reads(place.key);
        take_day_mark(place, day, &day_reads);
        // T §7.2: the deed checks run at the same moment, after the day mark's own numbers.
        day_mark_deeds(place, day, ctx.lived_day, ctx.standing_deeds, &|cell| reads.cell_facts(cell));
    }
    let need = need_effs_for(place.land, ctx.turn, lived_ticks, reads.irrigated(place.key));
    if recount_due(place.counted_tick, ctx.tick_counter) {
        let supply = reads.count_reads(place.key);
        let (capacity, gaps) = count(&place.columns, &supply);
        place.stocked = supply.stocked;
        place.capacity = capacity;
        place.counted_tick = Some(ctx.tick_counter);
        let s = supplies(&place.capacity, &need);
        // S5 decision 8: each ask shown until now is closed when its own condition no longer holds,
        // read before the new asks overwrite it. An ask that only fell out of the top three still holds.
        place.closed_asks = place
            .asks
            .iter()
            .copied()
            .filter(|&id| id > 0 && !super::land::ask_holds(id, place.quiet(), &gaps))
            .fold(0, |mask, id| mask | (1u16 << id));
        place.asks = asks(place.quiet(), &gaps, &place.rungs, s, need);
    }
    let s = supplies(&place.capacity, &need);
    let alive = place.alive();
    step_rungs(&mut place.rungs, &s, &need, alive, place.strain2, place.ballast15, unit);
    // The tide can cross a threshold between recounts. Never infer this
    // from an empty list of requests, which could also mean normal progress.
    place.waiting_for_time = alive && place.asks == [0; 3]
        && Rung::ALL.into_iter().find(|r| !place.rungs[r.index()].is_plentiful()).is_some_and(|r| {
            let i = r.index();
            s[i] < need[i] && place.capacity[i] == super::capacity::ceiling(r)
        });
}
