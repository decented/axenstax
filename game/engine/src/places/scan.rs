//! Life and the scan slots (T §3.4). Pure: whether a column is loaded and what
//! it reads as come in through [`ScanSource`].

use super::land::{decide_land, LandCounts};
use super::state::{Column, PlaceKey, PlaceKind, Places, FOOTPRINT_COLUMNS};

/// Scan slots per Places step, shared round robin across the active Places.
pub const SCAN_SLOTS: u8 = 3;
/// Life's easing time constant going up, in steps (the built 360 s).
pub const TAU_UP: i32 = 360;
/// Life's easing time constant going down, in steps (the built 2,400 s).
pub const TAU_DOWN: i32 = 2_400;
/// Life is a permille.
pub const LIFE_MAX: i32 = 1_000;

/// What the authority supplies to a scan.
pub trait ScanSource {
    /// A living body stands in one of the Place's 81 columns (T §3.5).
    fn is_active(&self, key: PlaceKey) -> bool;
    /// The column read against its natural top, or `None` when it is not
    /// loaded (the slot is spent all the same, and the column keeps what it had).
    fn read_column(&mut self, cx: i32, cz: i32) -> Option<Column>;
    /// Biome groups of the 81 column centres, from the seed (T §4.7).
    fn land_counts(&self, key: PlaceKey) -> LandCounts;
}

/// One spent slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit {
    pub key: PlaceKey,
    /// The column index scanned, 0 to 80.
    pub index: u8,
    pub loaded: bool,
}

/// Ease Life towards `aim_mean` (T §3.4), in `i32`: `rem` is cleared first when
/// it and the gap have opposite signs, then `delta = (rem + gap) / tau` rounded
/// towards zero and `rem` keeps the rest. Returns `(life, rem)`.
pub fn ease_life(life: u16, rem: i16, aim_mean: u32) -> (u16, i16) {
    let gap = aim_mean.min(LIFE_MAX as u32) as i32 - i32::from(life);
    let tau = if gap > 0 { TAU_UP } else { TAU_DOWN };
    let mut r = i32::from(rem);
    if (r > 0 && gap < 0) || (r < 0 && gap > 0) {
        r = 0;
    }
    let acc = r + gap;
    let delta = acc / tau;
    let r = acc - delta * tau;
    let life = (i32::from(life) + delta).clamp(0, LIFE_MAX);
    (life as u16, r as i16)
}

/// The Place whose turn it is: the active, non-removed Place with the lowest key
/// above `scan_after` (past the highest key, or with none, the lowest).
fn next_active<S: ScanSource + ?Sized>(places: &Places, src: &S) -> Option<PlaceKey> {
    use std::ops::Bound::{Excluded, Unbounded};
    let live = |(k, p): (&PlaceKey, &super::state::Place)| (p.kind != PlaceKind::Removed && src.is_active(*k)).then_some(*k);
    let after = places.scan_after;
    if let Some(a) = after
        && let Some(k) = places.places.range((Excluded(a), Unbounded)).find_map(live)
    {
        return Some(k);
    }
    places.places.iter().find_map(live)
}

/// Spend `slots` scan slots in the saved order (T §3.4).
pub fn spend_slots<S: ScanSource + ?Sized>(places: &mut Places, slots: u8, src: &mut S) -> Vec<Visit> {
    let mut visits = Vec::new();
    for _ in 0..slots {
        let Some(key) = next_active(places, src) else { break };
        places.scan_after = Some(key);
        let Some(place) = places.places.get_mut(&key) else { break };
        let index = if usize::from(place.cursor) < FOOTPRINT_COLUMNS { usize::from(place.cursor) } else { 0 };
        let read = key.column_at(index).and_then(|(cx, cz)| src.read_column(cx, cz));
        let loaded = read.is_some();
        if let Some(c) = read {
            place.columns[index] = c;
        }
        visits.push(Visit { key, index: index as u8, loaded });
        if index + 1 < FOOTPRINT_COLUMNS {
            place.cursor = (index + 1) as u8;
            continue;
        }
        // Wrapped from 80 to 0.
        place.cursor = 0;
        if !place.wrapped {
            place.wrapped = true;
            let counts = src.land_counts(key);
            let land = decide_land(place.kind == PlaceKind::Village, place.eco_mean_permille(), counts);
            place.land = Some(land);
        }
        if !place.life_known
            && let Some(aim) = place.aim_mean()
        {
            place.life = aim.min(LIFE_MAX as u32) as u16;
            place.life_rem = 0;
            place.life_known = true;
        }
        place.note_alive();
    }
    visits
}
