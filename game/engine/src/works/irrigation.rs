//! Irrigation (W §3.7). The Aqueduct's reach is measured from centre to centre in chunk
//! columns. It grants no safety halo and does not require a visitor at the giver's end.

use std::collections::BTreeMap;

use crate::places::state::{PlaceKey, halo_bucket};
use crate::world::World;

use super::def::{self, AQUEDUCT, GiftKind};
use super::raise;

#[derive(Clone, Debug)]
struct Source {
    row: usize,
    centre: PlaceKey,
    size: u8,
    radius: u8,
}

impl Source {
    fn live(&self, world: &World) -> bool {
        raise::live_gift_at(world, self.centre, AQUEDUCT, Some(self.row)) == Some(self.size)
    }

    fn covers(&self, key: PlaceKey) -> bool {
        let distance = key.cx.abs_diff(self.centre.cx).max(key.cz.abs_diff(self.centre.cz));
        distance != 0 && distance <= u32::from(self.radius)
    }
}

/// Runtime only, rebuilt alongside the other Works indices. One entry per raised Aqueduct,
/// in at most nine 16-column buckets. Life may change without any Works edits.
#[derive(Clone, Debug, Default)]
pub(super) struct Index {
    sources: Vec<Source>,
    buckets: BTreeMap<(i32, i32), Vec<usize>>,
}

impl Index {
    pub(super) fn new(world: &World) -> Self {
        let mut index = Self::default();
        for (row, w) in world.works.iter().enumerate() {
            if w.id != AQUEDUCT || w.under_way() {
                continue;
            }
            // A removed Hearth can return with the same incarnation. Ignore superseded Works
            // here and check actual removal and Life on each read.
            if world
                .places
                .places
                .get(&w.place)
                .is_none_or(|p| p.incarnation != w.incarnation)
            {
                continue;
            }
            let Some(gift) = def::work(w.id).and_then(|d| raise::gift_of(d, w.size)) else {
                continue;
            };
            if gift.kind != GiftKind::Irrigation || !(1..=16).contains(&gift.reach_chunks) {
                continue;
            }
            let centre = w.place;
            let radius = gift.reach_chunks;
            let r = i32::from(radius);
            let lo = halo_bucket(centre.cx.saturating_sub(r), centre.cz.saturating_sub(r));
            let hi = halo_bucket(centre.cx.saturating_add(r), centre.cz.saturating_add(r));
            let i = index.sources.len();
            index.sources.push(Source {
                row,
                centre,
                size: w.size,
                radius,
            });
            for bx in lo.0..=hi.0 {
                for bz in lo.1..=hi.1 {
                    index.buckets.entry((bx, bz)).or_default().push(i);
                }
            }
        }
        index
    }

    fn reaches(&self, key: PlaceKey, live: impl Fn(usize, &Source) -> bool) -> bool {
        let Some(bucket) = self.buckets.get(&halo_bucket(key.cx, key.cz)) else {
            return false;
        };
        bucket.iter().any(|&i| {
            let source = &self.sources[i];
            source.covers(key) && live(i, source)
        })
    }
}

fn enabled(world: &World) -> bool {
    crate::places::step::unit_ticks(world.pace).is_some()
        && !world.places.creative
        && super::save::role(world) == crate::plan_keep::KeepRole::Keeps
}

/// The authority's live answer for a Hearth. Read only nearby givers and stop at the first
/// live one. There is no irrigation in a world without a turn or for a removed Place.
pub fn reaches(world: &World, receiver: PlaceKey) -> bool {
    enabled(world)
        && world.places.places.get(&receiver).is_some_and(|p| !p.removed())
        && world.works_cells.irrigation.reaches(receiver, |_, source| source.live(world))
}

/// Freeze Life and stone checks once per source for the duration of a Places step. The
/// Works index stays immutable while the step holds the Places table outside the world.
#[derive(Default)]
pub(crate) struct Snapshot(Vec<bool>);

impl Snapshot {
    pub(crate) fn take(world: &World) -> Self {
        if world.works_cells.irrigation.sources.is_empty() || !enabled(world) {
            return Self::default();
        }
        Self(world.works_cells.irrigation.sources.iter().map(|s| s.live(world)).collect())
    }

    pub(crate) fn reaches(&self, world: &World, key: PlaceKey) -> bool {
        !self.0.is_empty()
            && world
                .works_cells
                .irrigation
                .reaches(key, |i, _| self.0.get(i).copied().unwrap_or(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::state::{Place, PlaceKind};
    use crate::works::state::{SIZE_FULL, SavedWork};

    #[test]
    fn a_rebuilt_index_keeps_far_works_out_of_the_local_lookup() {
        let mut world = World::new();
        for cx in (-32..32).map(|i| i * 64) {
            let key = PlaceKey::new(cx, 0);
            world.places.places.insert(key, Place::new(key, PlaceKind::Village, 1));
            let mut row = SavedWork::chosen(AQUEDUCT, key, 1, (cx * 16, 64, 0), 0, 0);
            row.finished_day = Some(0);
            row.size = SIZE_FULL;
            world.works.pick(row).unwrap();
        }
        let index = Index::new(&world);
        assert_eq!(index.sources.len(), 64);
        assert_eq!(index.buckets.values().map(Vec::len).sum::<usize>(), 64 * 9);
        let bucket = &index.buckets[&halo_bucket(-16, 16)];
        assert_eq!(bucket.len(), 1);
        assert_eq!(index.sources[bucket[0]].centre, PlaceKey::new(0, 0));
        assert!(!index.reaches(PlaceKey::new(i32::MAX, i32::MIN), |_, _| panic!("no local candidates")));
    }
}
