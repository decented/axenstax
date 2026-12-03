//! Crews (Tier 3 spec §8, S7): in a Village-stage place a member's own Plan build is raised by the
//! place's crew, at [`CREW_CELLS_PER_BEAT`] cells a machine beat instead of
//! `plan::BLOCKS_PER_BUILD_TICK`.
//!
//! A crew is a rule on the ordinary construction anchor, not an entity, a person or a fee. Its one
//! record is the anchor's cell in `Places::crews` (`WorldSave` field 64, already saved, exported,
//! handed over and digested; no save, wire or layout change). This file is the world-facing half:
//! - [`grant_after_start`]: a local seat's Auto start that succeeded (`GameState::choose_auto_build`)
//!   records the row when the anchor's own column has `boons_at(..).crews` and the seat has a member
//!   row there. Fixed at the start: a later stage drop keeps it (slip).
//! - [`boosted`]: the pace read each beat (`plan::tick_build_reporting`). It also asks the build is
//!   the anchor's own Survival build (no commission, not started in Creative), the world is not in
//!   Creative and the pace is not 0, so a valid row pauses there and boosts again in Survival.
//! - [`scrub`]: every new build at an anchor (`plan::start_build`, the commission insert) and every
//!   removal (`plan::cancel_build`, `plan::complete_build`) clears the anchor's row.
//! - [`filter_restored`]: a restore keeps a row only where its anchor exists and is a Survival,
//!   non-commission build, deduplicated, before the table is built (`places_save::restore`), with one
//!   bounded warning.
//!
//! It never reads a player, seat or villager count (J7, J20), and names nobody: rows are coordinates.

use std::collections::BTreeSet;

use crate::authorship::AuthorKey;
use crate::plan::ConstructionAnchorData;
use crate::world::World;

use super::boons;
use super::standing;
use super::state::Cell;

/// Cells a crew's build stamps per machine beat (T §8, E12). Named apart from the world's `pace`.
pub const CREW_CELLS_PER_BEAT: usize = 4;

/// The most example cells a restore's crew warning names.
pub const MAX_WARNED_EXAMPLES: usize = 4;

/// The panel line for a member whose build would get the place's crew (T §8, §4 of the S7 plan).
pub const MEMBER_LINE: &str = "The place's crew will raise it.";
/// The panel line for a guest standing at an anchor in a place that has a crew.
pub const GUEST_LINE: &str = "People of this place get a crew here.";

/// Does this anchor's build hold its own materials (a Survival build started by a seat, not a
/// commission)? The one shape a crew row is valid for, at the grant, each beat and at a restore.
pub fn row_valid(data: &ConstructionAnchorData) -> bool {
    data.builder_credit.is_none() && !data.is_creative_build
}

/// Is the place at the anchor's own column at Village stage or above, alive, standing, with the world
/// out of Creative and the pace not 0 (`boons_at(..).crews`)? Whoever asks.
fn place_has_crew(world: &World, anchor: Cell) -> bool {
    world.pace != 0 && !world.places.creative && boons::boons_at(&world.places, world.pace, anchor.0, anchor.2).crews
}

/// Would a build at `anchor` by `key` get the place's crew now (T §8)? The anchor's own column is read,
/// whichever side of a footprint edge the player stands on; the key must have a member row there (the
/// founder has one; a guest has none; `None`, a body with no standing key, never does).
pub fn eligible(world: &World, anchor: Cell, key: Option<&AuthorKey>) -> bool {
    place_has_crew(world, anchor)
        && boons::live_place_at(&world.places, world.pace, anchor.0, anchor.2)
            .is_some_and(|p| standing::is_member(p, key))
}

/// The Plan Build panel's crew line for `key` at `anchor`, computed at draw time: the member line, the
/// guest line in a place that has a crew, or none. Advisory only: the grant is decided again at the
/// start ([`grant_after_start`]).
pub fn panel_line(world: &World, anchor: Cell, key: Option<&AuthorKey>) -> Option<&'static str> {
    if !place_has_crew(world, anchor) {
        None
    } else if eligible(world, anchor, key) {
        Some(MEMBER_LINE)
    } else {
        Some(GUEST_LINE)
    }
}

/// After a successful start at `anchor` (the same synchronous call and the same world): record the
/// crew row when the build is the anchor's own Survival build and `key` is eligible there. Returns
/// whether a row was granted. A refused start never calls this, so it writes and removes nothing.
pub fn grant_after_start(world: &mut World, anchor: Cell, key: Option<&AuthorKey>) -> bool {
    let valid = world.construction_anchors.get(&anchor).is_some_and(row_valid);
    if !valid || !eligible(world, anchor, key) {
        return false;
    }
    world.places.crews.insert(anchor);
    true
}

/// Does the build at `anchor` stamp at crew pace this beat? Its row, its own Survival build, the world
/// out of Creative and the pace not 0. The stage is not re-read (slip keeps the crew).
pub fn boosted(world: &World, anchor: Cell, data: &ConstructionAnchorData) -> bool {
    world.places.crews.contains(&anchor) && row_valid(data) && !world.places.creative && world.pace != 0
}

/// Cells the build at `anchor` may stamp this beat.
pub fn cells_per_beat(world: &World, anchor: Cell, data: &ConstructionAnchorData) -> usize {
    if boosted(world, anchor, data) { CREW_CELLS_PER_BEAT } else { crate::plan::BLOCKS_PER_BUILD_TICK }
}

/// A build at `anchor` starts or ends: its crew row (if any) goes.
pub fn scrub(world: &mut World, anchor: Cell) {
    world.places.crews.remove(&anchor);
}

/// What a restore's crew filter dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    /// Rows dropped: an orphan (no anchor), a commission's or a Creative build's anchor, or a second
    /// row for one anchor.
    pub count: usize,
    /// The first [`MAX_WARNED_EXAMPLES`] dropped cells, in input order.
    pub examples: Vec<Cell>,
}

impl Dropped {
    /// The one warning line a restore logs, or none when nothing was dropped.
    pub fn warning(&self) -> Option<String> {
        (self.count > 0).then(|| format!("places: dropped {} crew rows (e.g. {:?})", self.count, self.examples))
    }
}

/// A restore's crew filter (T §11.2, the S7 restore rule): keep a row only when its anchor exists, has no
/// `builder_credit` and is not `is_creative_build`; keep each anchor once, in cell order. The kept list
/// is therefore no longer than the anchor table. Runs while field 64 is copied, before
/// `Places::from_saved` sees it, and reports what it dropped (bounded: one line, at most four cells).
pub fn filter_restored(
    crews: &mut Vec<Cell>,
    anchors: &ahash::AHashMap<Cell, ConstructionAnchorData>,
) -> Dropped {
    let mut kept = BTreeSet::new();
    let mut dropped = Dropped::default();
    for cell in crews.drain(..) {
        if anchors.get(&cell).is_some_and(row_valid) && kept.insert(cell) {
            continue;
        }
        dropped.count += 1;
        if dropped.examples.len() < MAX_WARNED_EXAMPLES {
            dropped.examples.push(cell);
        }
    }
    crews.extend(kept);
    dropped
}

#[cfg(test)]
thread_local! {
    /// Test seam: every crew warning a restore logged on this thread, in order.
    pub static WARNINGS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Log a restore's crew warning (once per restore, at most).
pub fn warn(dropped: &Dropped) {
    if let Some(line) = dropped.warning() {
        log::warn!("{line}");
        #[cfg(test)]
        WARNINGS.with(|w| w.borrow_mut().push(line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(creative: bool, commission: bool) -> ConstructionAnchorData {
        ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor: (0, 0, 0),
            placed_index: 0,
            locked_materials: Vec::new(),
            is_creative_build: creative,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: commission.then(|| crate::builder::BuilderCredit {
                villager_name: String::new(),
                village_name: None,
                commissioner_npub: String::new(),
            }),
        }
    }

    #[test]
    fn the_pace_read_wants_the_row_a_survival_build_survival_and_a_pace() {
        let mut w = World::new();
        w.pace = 2;
        let a = (1, 2, 3);
        let own = anchor(false, false);
        assert_eq!(cells_per_beat(&w, a, &own), crate::plan::BLOCKS_PER_BUILD_TICK, "no row");
        w.places.crews.insert(a);
        assert_eq!(cells_per_beat(&w, a, &own), CREW_CELLS_PER_BEAT);
        assert!(!boosted(&w, a, &anchor(true, false)), "a build started in Creative");
        assert!(!boosted(&w, a, &anchor(false, true)), "a commission");
        w.places.creative = true;
        assert!(!boosted(&w, a, &own), "the world in Creative");
        w.places.creative = false;
        w.pace = 0;
        assert!(!boosted(&w, a, &own), "pace 0");
    }

    #[test]
    fn the_restore_filter_keeps_each_valid_anchor_once_and_names_four() {
        let mut anchors = ahash::AHashMap::new();
        anchors.insert((1, 1, 1), anchor(false, false));
        anchors.insert((2, 2, 2), anchor(true, false));
        anchors.insert((3, 3, 3), anchor(false, true));
        let mut rows = vec![(9, 9, 9), (1, 1, 1), (2, 2, 2), (3, 3, 3), (1, 1, 1), (8, 8, 8)];
        let dropped = filter_restored(&mut rows, &anchors);
        assert_eq!(rows, vec![(1, 1, 1)]);
        assert_eq!(dropped.count, 5);
        assert_eq!(dropped.examples, vec![(9, 9, 9), (2, 2, 2), (3, 3, 3), (1, 1, 1)], "the first four, in order");
        assert_eq!(dropped.warning().as_deref(), Some("places: dropped 5 crew rows (e.g. [(9, 9, 9), (2, 2, 2), (3, 3, 3), (1, 1, 1)])"));
        let mut none: Vec<Cell> = vec![(1, 1, 1)];
        assert_eq!(filter_restored(&mut none, &anchors).warning(), None, "nothing dropped, nothing said");
    }
}
