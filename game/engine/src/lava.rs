//! Lava flow system — Campaign B.
//!
//! Mirrors [`crate::water::WaterSystem`] but lava is **shorter-range** (spreads
//! 3 blocks, not 7) and **slower** (it only advances every third tick), and it
//! **solidifies on contact with water**: a flowing front that would move next
//! to water becomes obsidian instead, which is the classic "pour water on the
//! lava" obsidian farm. The reverse direction (water flowing *onto* lava) is
//! handled in `water.rs`, so the interaction works whichever fluid moves last.
//!
//! Eventual crate home: `genesis_sim`.

use std::collections::VecDeque;

use ahash::AHashSet;

use crate::block::{AIR, LAVA, OBSIDIAN, WATER};
use crate::fluids::PositionedQueue;
use crate::world::World;

/// Max cells solidified/spread per active tick — lava is rarer than water so a
/// modest budget keeps it smooth.
const SPREAD_BUDGET: usize = 32;
const RETRACT_BUDGET: usize = 32;
/// Lava only reaches 3 blocks from a source (overworld parity).
const MAX_SPREAD_DIST: u8 = 3;
/// Lava advances every Nth `tick_spread` call — it crawls compared to water.
pub(crate) const SLOW_FACTOR: u8 = 3;

pub struct LavaSystem {
    sources: crate::fluids::SourceSet,
    spread_queue: PositionedQueue<(i32, i32, i32, u8)>,
    retract_queue: PositionedQueue<(i32, i32, i32)>,
    slow: u8,
}

impl LavaSystem {
    pub fn new() -> Self {
        Self {
            sources: crate::fluids::SourceSet::default(),
            spread_queue: PositionedQueue::default(),
            retract_queue: PositionedQueue::default(),
            slow: 0,
        }
    }

    /// Keep slice 1 — sources (sorted) and the pending fronts (in queue order,
    /// which is state), for `GameServer::sim_digest`.
    #[cfg(test)]
    pub(crate) fn digest_view(&self) -> crate::fluids::FluidDigestView {
        (
            self.sources.sorted(),
            self.spread_queue.iter().copied().collect(),
            self.retract_queue.iter().copied().collect(),
        )
    }

    /// Keep slice 1 — the phase counter that gates spread, for
    /// `GameServer::sim_digest` (`FluidDigestView` is shared with water, which
    /// has no such phase).
    #[cfg(test)]
    pub(crate) fn digest_slow(&self) -> u8 {
        self.slow
    }

    /// The sources against a rescan of `loaded`, as a checkpoint carries them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn sources_from_rescan(&self, world: &World, loaded: &ahash::AHashSet<(i32, i32)>) -> (Vec<(i32, i32, i32)>, Vec<(i32, i32, i32)>) {
        self.sources.delta_from_rescan(world, loaded, LAVA)
    }

    /// The pending spread fronts, in queue order.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn spread_queue(&self) -> &PositionedQueue<(i32, i32, i32, u8)> {
        &self.spread_queue
    }

    /// The pending retractions, in queue order.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn retract_queue(&self) -> &PositionedQueue<(i32, i32, i32)> {
        &self.retract_queue
    }

    /// Keep slice 3 — the spread phase, which the checkpoint holds apart from the
    /// fronts (those can be large, and are a stored record).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn slow_phase(&self) -> u8 {
        self.slow
    }

    /// Keep slice 3 — put back what the methods above took.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn restore_checkpoint(&mut self, world: &World, loaded: &ahash::AHashSet<(i32, i32)>, saved: &crate::fluids::LavaCheckpoint, slow: u8) {
        self.sources.rebuild_from_rescan(world, loaded, LAVA, &saved.extra, &saved.missing);
        self.spread_queue = saved.spread.clone();
        self.retract_queue = saved.retract.clone();
        self.slow = slow;
    }

    /// For tests: `spread` and `retract` as a queue that has given up nothing yet.
    #[cfg(test)]
    pub(crate) fn queue_for_test(&mut self, spread: &[(i32, i32, i32, u8)], retract: &[(i32, i32, i32)]) {
        self.spread_queue = PositionedQueue::restored(0, Vec::new(), spread.to_vec());
        self.retract_queue = PositionedQueue::restored(0, Vec::new(), retract.to_vec());
    }

    /// For tests: the spread phase alone, a value no run reaches included.
    #[cfg(test)]
    pub(crate) fn set_slow_for_test(&mut self, slow: u8) {
        self.slow = slow;
    }

    /// For tests: the spread queue placed at `head`, as if it had already drained that
    /// many, the cells behind the head being `behind`.
    #[cfg(test)]
    pub(crate) fn queue_at_head_for_test(&mut self, head: u64, behind: (i32, i32, i32, u8), spread: &[(i32, i32, i32, u8)]) {
        let drained = vec![behind; (head % crate::fluids::QUEUE_PIECE_ENTRIES) as usize];
        self.spread_queue = PositionedQueue::restored(head, drained, spread.to_vec());
    }

    pub fn add_source(&mut self, x: i32, y: i32, z: i32) {
        if self.sources.insert((x, y, z)) {
            self.spread_queue.push_back((x, y, z, 0));
        }
    }

    pub fn remove_source(&mut self, x: i32, y: i32, z: i32) {
        if self.sources.remove((x, y, z)) {
            self.retract_queue.push_back((x, y, z));
        }
    }

    pub fn is_source(&self, x: i32, y: i32, z: i32) -> bool {
        self.sources.contains((x, y, z))
    }

    pub(crate) fn mirror_cell(&mut self, bc: &crate::protocol::BlockChange) {
        self.sources.mirror_cell(bc, LAVA);
    }

    /// A non-lava block was broken next to lava — re-wake the neighbouring lava
    /// so it can flow into the newly-opened space.
    pub fn notify_block_removed(&mut self, x: i32, y: i32, z: i32, world: &World) {
        for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            if world.get_block(nx, ny, nz) == LAVA {
                let dist = if self.is_source(nx, ny, nz) { 0 } else { MAX_SPREAD_DIST - 1 };
                self.spread_queue.push_back((nx, ny, nz, dist));
            }
        }
    }

    /// True if any of the 6 neighbours of `(x,y,z)` is water — used to decide
    /// whether a flowing lava cell should freeze to obsidian.
    fn touches_water(world: &World, x: i32, y: i32, z: i32) -> bool {
        for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            if world.get_block(x + dx, y + dy, z + dz) == WATER {
                return true;
            }
        }
        false
    }

    /// Place lava at a flow target — but if the target would sit next to water,
    /// freeze it to obsidian and report it as terminal (no further flow).
    /// Returns `true` if lava was placed (caller should enqueue it). `meta` is
    /// the flow's byte (`fluids::flow_meta` sideways, `fluids::falling_meta`
    /// down): it is saved with the world, so a load knows the cell is flow and
    /// never registers or wakes it as a source (review 2026-11-09).
    fn place_flow(world: &mut World, x: i32, y: i32, z: i32, meta: u8, dirty: &mut Vec<(i32, i32, i32)>) -> bool {
        if Self::touches_water(world, x, y, z) {
            world.set_block(x, y, z, OBSIDIAN);
            world.set_meta((x, y, z), 0);
            dirty.push((x, y, z));
            false
        } else {
            world.set_block(x, y, z, LAVA);
            world.set_meta((x, y, z), meta);
            dirty.push((x, y, z));
            true
        }
    }

    /// One tick of lava spreading. Crawls (only acts every `SLOW_FACTOR` calls).
    pub fn tick_spread(&mut self, world: &mut World) -> Vec<(i32, i32, i32)> {
        let mut dirty: Vec<(i32, i32, i32)> = Vec::new();
        self.slow = (self.slow + 1) % SLOW_FACTOR;
        if self.slow != 0 {
            return dirty; // resting tick — lava is slow
        }

        let mut processed = 0;
        while processed < SPREAD_BUDGET {
            let Some((x, y, z, dist)) = self.spread_queue.pop_front() else {
                break;
            };
            processed += 1;

            // Spec 02 §7.5 — a column that is not present (evicted, dropped or
            // never loaded) is a barrier; drop the entry (its stream-in
            // re-registers the column's sources).
            if !world.is_column_present_at(x, z) || world.get_block(x, y, z) != LAVA {
                continue; // it solidified, was removed, or its column unloaded
            }

            // A source/flow next to water freezes in place (obsidian). If the
            // frozen cell was a *source*, drop it from `sources` — otherwise the
            // set keeps a phantom source on a now-solid obsidian cell, which
            // makes `is_source` lie, props up orphaned downstream flow that
            // should drain, and lets a re-placed lava cell there resurrect a
            // ghost source. `remove_source` is a no-op for non-source cells and
            // enqueues the now-orphaned flow for retraction.
            // Tier 3 S2 (review of B3, T §7.5) — not a lava cell a player built inside a place, in
            // Survival (`places::protect::spares`): it is left as it is and flows on as lava does.
            if Self::touches_water(world, x, y, z) && !crate::places::protect::spares(world, (x, y, z), None) {
                world.set_block(x, y, z, OBSIDIAN);
                world.set_meta((x, y, z), 0); // its flow level goes with it
                self.remove_source(x, y, z);
                dirty.push((x, y, z));
                continue;
            }

            // Flow down first.
            if world.get_block(x, y - 1, z) == AIR {
                if Self::place_flow(world, x, y - 1, z, crate::fluids::falling_meta(), &mut dirty) {
                    self.spread_queue.push_back((x, y - 1, z, 0));
                }
                continue;
            }

            // Then spread sideways, up to the (short) range.
            if dist < MAX_SPREAD_DIST {
                for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, nz) = (x + dx, z + dz);
                    // Never into a column that is not present: `set_block`
                    // would conjure a chunk its generation then skips (Phase
                    // B1 review — cave lava at a loaded edge left the next
                    // column without bedrock).
                    if world.is_column_present_at(nx, nz)
                        && world.get_block(nx, y, nz) == AIR
                        && Self::place_flow(world, nx, y, nz, crate::fluids::flow_meta(dist + 1), &mut dirty) {
                            self.spread_queue.push_back((nx, y, nz, dist + 1));
                        }
                }
            }
        }
        dirty
    }

    /// One tick of retraction after a lava source is removed — orphaned flow
    /// (no path back to a source) drains to air. Same algorithm as water.
    pub fn tick_retract(&mut self, world: &mut World) -> Vec<(i32, i32, i32)> {
        let mut dirty: Vec<(i32, i32, i32)> = Vec::new();

        let mut to_check: Vec<(i32, i32, i32)> = Vec::new();
        while to_check.len() < RETRACT_BUDGET {
            let Some(pos) = self.retract_queue.pop_front() else {
                break;
            };
            to_check.push(pos);
        }

        for (sx, sy, sz) in to_check {
            let mut visited: AHashSet<(i32, i32, i32)> = AHashSet::new();
            let mut frontier: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
            let mut orphans: Vec<(i32, i32, i32)> = Vec::new();

            for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let (nx, ny, nz) = (sx + dx, sy + dy, sz + dz);
                if world.get_block(nx, ny, nz) == LAVA && !self.is_source(nx, ny, nz) && world.is_column_present_at(nx, nz) && visited.insert((nx, ny, nz)) {
                    frontier.push_back((nx, ny, nz, 0));
                }
            }

            while let Some((x, y, z, dist)) = frontier.pop_front() {
                if self.can_reach_source(x, y, z, world) {
                    continue;
                }
                orphans.push((x, y, z));
                if dist < MAX_SPREAD_DIST {
                    for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                        if world.get_block(nx, ny, nz) == LAVA && !self.is_source(nx, ny, nz) && world.is_column_present_at(nx, nz) && visited.insert((nx, ny, nz)) {
                            frontier.push_back((nx, ny, nz, dist + 1));
                        }
                    }
                }
            }

            for (ox, oy, oz) in orphans {
                // Tier 3 S2 (review of B3) — a cell a place spares is left as it is.
                if crate::places::protect::spares(world, (ox, oy, oz), None) {
                    continue;
                }
                world.set_block(ox, oy, oz, AIR);
                world.set_meta((ox, oy, oz), 0); // clear the flow level
                dirty.push((ox, oy, oz));
            }
        }
        dirty
    }

    fn can_reach_source(&self, x: i32, y: i32, z: i32, world: &World) -> bool {
        let mut visited: AHashSet<(i32, i32, i32)> = AHashSet::new();
        let mut frontier: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
        visited.insert((x, y, z));
        frontier.push_back((x, y, z, 0));
        while let Some((cx, cy, cz, dist)) = frontier.pop_front() {
            // Lava read through a column that is not present may be fed by a
            // source forgotten when it streamed out: assume it is (water does
            // the same).
            if self.is_source(cx, cy, cz) || !world.is_column_present_at(cx, cz) {
                return true;
            }
            if dist >= MAX_SPREAD_DIST {
                continue;
            }
            for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let (nx, ny, nz) = (cx + dx, cy + dy, cz + dz);
                if world.get_block(nx, ny, nz) == LAVA && visited.insert((nx, ny, nz)) {
                    frontier.push_back((nx, ny, nz, dist + 1));
                }
            }
        }
        false
    }

    /// Would a wake do anything for this cell (`tick_spread`): freeze it, drop it
    /// or spread it? Air above doesn't count, so neither a pool's middle nor its
    /// flat top qualifies, and a column that isn't there reads as air, so a seam
    /// cell does. A wake that can't act only delays the ones that can: a rim at
    /// the back of a large load used to wait up to an hour behind them.
    ///
    /// A source over falling lava has already run: it fell (the sim flows down
    /// first and spreads sideways only when it can't), so air beside it does
    /// not count either. Else every load would spread it sideways once more.
    fn can_act_when_woken(world: &World, x: i32, y: i32, z: i32) -> bool {
        let below = world.get_block(x, y - 1, z);
        let fell = below == LAVA && crate::fluids::is_falling_at(world, x, y - 1, z);
        Self::touches_water(world, x, y, z)
            || below == AIR
            || (!fell && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| world.get_block(x + dx, y, z + dz) == AIR))
    }

    /// Register a column's lava sources as it loads (world open, stream-in, a
    /// pushed or repaired column): every LAVA cell whose meta reads as a source
    /// (`fluids::is_source_meta`), waking those a wake can act for, so natural
    /// pools flow into any air they border. Worldgen lava carries no meta, so a
    /// natural pool's rim flows on the first load; its flow cells carry a level
    /// (or the falling mark), so later loads neither register nor wake them and
    /// the rim keeps its extent (review 2026-11-09: every lava cell used to
    /// register and wake, so a rim crept 3 blocks further every load).
    pub fn register_column_sources(&mut self, cx: i32, cz: i32, world: &World) {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let base_x = cx * cs;
        let base_z = cz * cs;
        // Only the sections that hold blocks, never the world's whole height.
        let max_y = world.column_top_y(base_x, base_z) + 1;
        for lx in 0..cs {
            for lz in 0..cs {
                let (wx, wz) = (base_x + lx, base_z + lz);
                for y in 0..max_y {
                    if world.get_block(wx, y, wz) == LAVA
                        && crate::fluids::is_source_meta(world.meta_at(wx, y, wz))
                        && self.sources.insert((wx, y, wz))
                        && Self::can_act_when_woken(world, wx, y, wz) {
                            // Wake it once so a pool bordering open air flows.
                            self.spread_queue.push_back((wx, y, wz, 0));
                        }
                }
            }
        }
    }

    /// Forget the sources in chunk column `(cx, cz)` as it streams out (Phase
    /// B1 review — see `WaterSystem::forget_column`). No retraction;
    /// `register_column_sources` re-adds (and re-wakes) them on stream-in.
    pub fn forget_column(&mut self, cx: i32, cz: i32) {
        self.sources.forget_column(cx, cz);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_floor(world: &mut World, y: i32, r: i32) {
        for x in -r..=r {
            for z in -r..=r {
                world.set_block(x, y, z, crate::block::STONE);
            }
        }
    }

    #[test]
    fn lava_flows_downhill_into_air() {
        let mut world = World::new();
        solid_floor(&mut world, 60, 4);
        // A lava source floating one block above the floor.
        world.set_block(0, 64, 0, LAVA);
        let mut lava = LavaSystem::new();
        lava.add_source(0, 64, 0);
        // Lava is slow — give it several ticks.
        for _ in 0..12 {
            lava.tick_spread(&mut world);
        }
        // It should have dropped down toward the floor.
        assert_eq!(world.get_block(0, 63, 0), LAVA, "lava should pour down");
    }

    #[test]
    fn lava_spread_is_bounded_to_short_range() {
        let mut world = World::new();
        solid_floor(&mut world, 59, 12);
        // Source sitting on the floor so it can only spread sideways.
        world.set_block(0, 60, 0, LAVA);
        let mut lava = LavaSystem::new();
        lava.add_source(0, 60, 0);
        for _ in 0..40 {
            lava.tick_spread(&mut world);
        }
        // Within range it reaches; beyond MAX_SPREAD_DIST it must not.
        assert_eq!(world.get_block(3, 60, 0), LAVA, "lava reaches 3 blocks");
        assert_eq!(world.get_block(6, 60, 0), AIR, "lava must not reach 6 blocks");
    }

    #[test]
    fn lava_flowing_next_to_water_freezes_to_obsidian() {
        let mut world = World::new();
        solid_floor(&mut world, 59, 6);
        // Water sitting at (2,60,0); lava source at (0,60,0). As lava spreads
        // toward the water it should hit the cell next to it and freeze.
        world.set_block(2, 60, 0, WATER);
        world.set_block(0, 60, 0, LAVA);
        let mut lava = LavaSystem::new();
        lava.add_source(0, 60, 0);
        for _ in 0..30 {
            lava.tick_spread(&mut world);
        }
        // The cell at (1,60,0) borders the water → obsidian, not lava.
        assert_eq!(world.get_block(1, 60, 0), OBSIDIAN, "lava beside water makes obsidian");
    }

    #[test]
    fn freezing_a_source_in_place_removes_it_from_the_source_set() {
        let mut world = World::new();
        solid_floor(&mut world, 59, 6);
        // A lava SOURCE sitting directly beside water freezes in place. The set
        // must drop it — otherwise `is_source` keeps lying about a now-solid
        // obsidian cell (props up orphaned flow, resurrects a ghost source).
        world.set_block(1, 60, 0, WATER);
        world.set_block(0, 60, 0, LAVA);
        let mut lava = LavaSystem::new();
        lava.add_source(0, 60, 0);
        assert!(lava.is_source(0, 60, 0));
        for _ in 0..20 {
            lava.tick_spread(&mut world);
        }
        assert_eq!(world.get_block(0, 60, 0), OBSIDIAN, "the source froze to obsidian");
        assert!(!lava.is_source(0, 60, 0), "frozen source must leave the source set");
    }

    #[test]
    fn removing_a_source_drains_orphaned_flow() {
        let mut world = World::new();
        solid_floor(&mut world, 59, 8);
        world.set_block(0, 60, 0, LAVA);
        let mut lava = LavaSystem::new();
        lava.add_source(0, 60, 0);
        for _ in 0..40 {
            lava.tick_spread(&mut world);
        }
        assert_eq!(world.get_block(2, 60, 0), LAVA, "flow established before removal");
        lava.remove_source(0, 60, 0);
        world.set_block(0, 60, 0, AIR);
        for _ in 0..40 {
            lava.tick_retract(&mut world);
        }
        assert_eq!(world.get_block(2, 60, 0), AIR, "orphaned flow drains away");
    }

    /// Column (0, 0) as solid stone with a 3x3x3 lava pool in its middle, cells
    /// `(6..=8, 60..=62, 6..=8)`, walled in, with an open shaft above it.
    fn pool_in_stone() -> (World, Vec<(i32, i32, i32)>) {
        let mut world = World::new();
        for x in 0..16 {
            for z in 0..16 {
                for y in 50..=70 {
                    world.set_block(x, y, z, crate::block::STONE);
                }
            }
        }
        let mut cells = Vec::new();
        for x in 6..=8 {
            for z in 6..=8 {
                for y in 60..=62 {
                    world.set_block(x, y, z, LAVA);
                    cells.push((x, y, z));
                }
                for y in 63..=70 {
                    world.set_block(x, y, z, AIR);
                }
            }
        }
        (world, cells)
    }

    fn registered(world: &World) -> LavaSystem {
        let mut lava = LavaSystem::new();
        lava.register_column_sources(0, 0, world);
        lava
    }

    fn queued(lava: &LavaSystem) -> Vec<(i32, i32, i32)> {
        lava.digest_view().1.iter().map(|&(x, y, z, _)| (x, y, z)).collect()
    }

    /// A wake only does something next to water, over air or beside air. Air
    /// above doesn't count, so neither the middle nor the flat top wakes.
    #[test]
    fn a_walled_pool_registers_every_source_and_queues_nothing() {
        let (world, cells) = pool_in_stone();
        let lava = registered(&world);
        assert_eq!(queued(&lava), Vec::new(), "nothing in this pool can do anything when woken");
        for (x, y, z) in cells {
            assert!(lava.is_source(x, y, z), "({x}, {y}, {z}) is still a source");
        }
    }

    #[test]
    fn a_cell_that_can_act_is_queued() {
        // A rim: air beside the top course.
        let (mut world, cells) = pool_in_stone();
        world.set_block(5, 62, 7, AIR);
        assert_eq!(queued(&registered(&world)), vec![(6, 62, 7)], "beside air");
        assert_eq!(registered(&world).digest_view().0.len(), cells.len());
        // Over air.
        let (mut world, _) = pool_in_stone();
        world.set_block(7, 59, 7, AIR);
        assert_eq!(queued(&registered(&world)), vec![(7, 60, 7)], "over air");
        // Beside water.
        let (mut world, _) = pool_in_stone();
        world.set_block(9, 61, 7, WATER);
        assert_eq!(queued(&registered(&world)), vec![(8, 61, 7)], "beside water");
    }

    /// A neighbouring column that isn't there reads as air: a seam cell wakes as
    /// it always has, and the column's barrier stops it flowing across.
    #[test]
    fn a_seam_cell_stays_queued() {
        let (mut world, _) = pool_in_stone();
        for x in 6..=8 {
            for z in 6..=8 {
                for y in 60..=62 {
                    world.set_block(x, y, z, crate::block::STONE);
                }
            }
        }
        world.set_block(15, 60, 7, LAVA);
        world.set_block(14, 60, 7, LAVA);
        assert_eq!(queued(&registered(&world)), vec![(15, 60, 7)]);
    }

    /// The same end shape as waking every cell, as registering used to.
    #[test]
    fn a_pool_bordering_air_flows_to_the_same_shape_as_waking_it_all() {
        let (mut world, cells) = pool_in_stone();
        // A run to flow along off the top course, a drop under the bottom one,
        // and water for a third side to freeze against.
        for x in 1..=5 {
            world.set_block(x, 62, 7, AIR);
        }
        for y in 55..=59 {
            world.set_block(7, y, 7, AIR);
        }
        world.set_block(9, 61, 7, WATER);
        let run = |mut world: World, mut lava: LavaSystem| {
            for _ in 0..3_000 {
                lava.tick_spread(&mut world);
            }
            assert_eq!(queued(&lava), Vec::new(), "the queue drained");
            let mut blocks = Vec::new();
            for x in 0..16 {
                for z in 0..16 {
                    for y in 50..=70 {
                        blocks.push(world.get_block(x, y, z));
                    }
                }
            }
            blocks
        };
        let mut twin = World::new();
        for x in 0..16 {
            for z in 0..16 {
                for y in 50..=70 {
                    twin.set_block(x, y, z, world.get_block(x, y, z));
                }
            }
        }
        let mut wake_all = LavaSystem::new();
        for (x, y, z) in cells {
            wake_all.add_source(x, y, z);
        }
        let filtered = registered(&world);
        assert!(queued(&filtered).len() < queued(&wake_all).len(), "the filter left some out");
        assert!(run(world, filtered) == run(twin, wake_all), "the end shapes differ");
    }
}
