//! The in-memory destination chosen when a body dies in a Hamlet or above.

use crate::places::state::{Cell, PlaceKey, PlaceKind};
use crate::world::World;

const RETURN_INTERVAL: u64 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HearthReturn {
    pub place: PlaceKey,
    pub incarnation: u32,
}

pub(crate) fn death_place(world: &World, pos: glam::Vec3) -> Option<PlaceKey> {
    crate::places::boons::quiet_place_at(
        &world.places, world.pace, pos.x.floor() as i32, pos.z.floor() as i32,
    )
}

/// Tier 3 S9-7 — the death place by footprints only (no Great Work halo): the authority's rule for a joiner
/// until S9-9 brings the halo to joined play.
pub(crate) fn death_place_footprint(world: &World, pos: glam::Vec3) -> Option<PlaceKey> {
    if world.pace == 0 {
        return None;
    }
    // RED: the halo still answers.
    crate::places::boons::safe_at(&world.places, pos.x.floor() as i32, pos.z.floor() as i32)
}

impl HearthReturn {
    pub(crate) fn at_death(world: &World, place: Option<PlaceKey>, last: Option<u64>, now: u64) -> Option<Self> {
        if last.is_some_and(|tick| now.saturating_sub(tick) < RETURN_INTERVAL) {
            return None;
        }
        let place = place?;
        let incarnation = world.places.places.get(&place)?.incarnation;
        Some(Self { place, incarnation })
    }

    pub(crate) fn cell(self, world: &World) -> Option<Cell> {
        let place = world.places.places.get(&self.place)?;
        if place.removed() || place.incarnation != self.incarnation {
            return None;
        }
        if let Some(cell) = place.hearth {
            return Some(cell);
        }
        if place.kind == PlaceKind::Village {
            let grid = crate::village_gen::VILLAGE_GRID;
            let [x, y, z] = *world.village_anchors.get(&(
                self.place.cx.div_euclid(grid), self.place.cz.div_euclid(grid),
            ))?;
            return Some((x, y, z));
        }
        None
    }
}
