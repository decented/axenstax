//! Tier 3 S7 (T §8) — what a local client shows for a crew's beat (session ruling: dust and hammer motes; no
//! villager is moved and no villager AI is touched). Each `CrewVisual` record from the machine outbox
//! (`sim_machines::MachineBatch::crew_visuals`) gets a burst of dust and chips at the cell its beat placed
//! last; then, once per distinct anchor, the four nearest villagers within 24 blocks of that anchor (not of
//! the cell) each get a hammer mote over their head. With no villagers there it is dust only (J20: nothing
//! depends on a villager existing). Presentation only: no world, item or authority state.

use glam::Vec3;

use crate::particles::ParticleSystem;
use crate::sim_machines::{Cell, CrewVisual};

/// How far from a crew's anchor a villager can be and still swing for it.
pub const HAMMER_RADIUS: f32 = 24.0;
/// The most villagers that swing at one site.
pub const HAMMERS_PER_SITE: usize = 4;

fn centre(c: Cell) -> Vec3 {
    Vec3::new(c.0 as f32 + 0.5, c.1 as f32 + 0.5, c.2 as f32 + 0.5)
}

/// Where the hammer motes go: for each distinct anchor in `visuals` (first appearance order), the positions
/// of the [`HAMMERS_PER_SITE`] villagers nearest that anchor within [`HAMMER_RADIUS`] (ties by list order).
/// One pass over `villagers` per anchor; `villagers` is the one list the caller read for the whole batch.
pub fn hammer_spots(visuals: &[CrewVisual], villagers: &[(hecs::Entity, Vec3)]) -> Vec<Vec3> {
    let mut anchors: Vec<Cell> = Vec::new();
    for v in visuals {
        if !anchors.contains(&v.anchor) {
            anchors.push(v.anchor);
        }
    }
    let mut spots = Vec::new();
    for a in anchors {
        let at = centre(a);
        let mut near: Vec<(f32, Vec3)> = villagers
            .iter()
            .map(|&(_, p)| (p.distance_squared(at), p))
            .filter(|&(d2, _)| d2 <= HAMMER_RADIUS * HAMMER_RADIUS)
            .collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0));
        spots.extend(near.into_iter().take(HAMMERS_PER_SITE).map(|(_, p)| p));
    }
    spots
}

/// Show `visuals`: dust at each record's cell, hammer motes over the villagers [`hammer_spots`] picks.
/// Returns how many hammer motes were asked for.
pub fn present(particles: &mut ParticleSystem, visuals: &[CrewVisual], villagers: &[(hecs::Entity, Vec3)], tick: u64) -> usize {
    for v in visuals {
        let seed = tick ^ ((v.cell.0 as u64) << 20) ^ ((v.cell.1 as u64) << 10) ^ v.cell.2 as u64;
        let at = centre(v.cell);
        particles.burst_chips(at, [0.62, 0.58, 0.52], 6, seed);
        particles.burst_smoke(at, 2, seed ^ 0xD057);
    }
    let spots = hammer_spots(visuals, villagers);
    for (i, p) in spots.iter().enumerate() {
        particles.hammer_mote(*p + Vec3::new(0.0, 2.1, 0.0), tick ^ (i as u64).wrapping_mul(0x9E37_79B9));
    }
    spots.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn villagers(at: &[Vec3]) -> Vec<(hecs::Entity, Vec3)> {
        let mut ecs = hecs::World::new();
        at.iter().map(|&p| (ecs.spawn(()), p)).collect()
    }

    #[test]
    fn the_four_nearest_villagers_within_reach_of_each_anchor_swing() {
        let a = (0, 64, 0);
        let b = (100, 64, 0);
        let near_a: Vec<Vec3> = (1..=6).map(|i| Vec3::new(0.5 + i as f32, 64.5, 0.5)).collect();
        // The ECS hands villagers in no particular order: listed farthest first here, so only the sort
        // puts the four nearest first.
        let mut all: Vec<Vec3> = near_a.iter().rev().copied().collect();
        all.insert(2, Vec3::new(30.5, 64.5, 0.5)); // out of reach of both
        all.insert(0, Vec3::new(102.5, 64.5, 0.5));
        let v = villagers(&all);
        let visuals = [
            CrewVisual { anchor: a, cell: (3, 65, 0) },
            CrewVisual { anchor: a, cell: (7, 65, 0) },
            CrewVisual { anchor: b, cell: (100, 65, 30) },
        ];
        let spots = hammer_spots(&visuals, &v);
        assert_eq!(spots, vec![near_a[0], near_a[1], near_a[2], near_a[3], Vec3::new(102.5, 64.5, 0.5)], "four at A (once, not per record), one at B; read from the anchor, not the cell");
        let mut p = ParticleSystem::new();
        assert_eq!(present(&mut p, &visuals, &v, 7), 5);
        assert!(p.live() > 5, "dust at each record and the motes");
    }

    #[test]
    fn with_no_villagers_a_crew_shows_dust_only() {
        let mut p = ParticleSystem::new();
        let visuals = [CrewVisual { anchor: (0, 64, 0), cell: (1, 65, 0) }];
        assert_eq!(present(&mut p, &visuals, &[], 1), 0, "no hammer motes");
        assert!(p.live() > 0, "dust");
        let mut q = ParticleSystem::new();
        assert_eq!(present(&mut q, &[], &villagers(&[Vec3::new(0.5, 64.5, 0.5)]), 1), 0);
        assert_eq!(q.live(), 0, "no record, nothing shown");
    }
}
