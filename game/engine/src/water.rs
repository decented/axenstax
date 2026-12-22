//! Water flow system — simple spread model.
//!
//! Source blocks spread to adjacent air (4 cardinal + down), up to 7 blocks
//! horizontally per drop. Removing a source weakens or retracts
//! dependent water.

use std::collections::VecDeque;
use crate::block;
use crate::world::World;

/// Budget: max blocks processed per tick to avoid frame spikes.
const SPREAD_BUDGET: usize = 64;
const RETRACT_BUDGET: usize = 64;
const MAX_SPREAD_DIST: u8 = 7;

pub struct WaterSystem {
    /// All water source positions (world-gen + player-placed).
    sources: crate::fluids::SourceSet,
    /// Pending spread: (x, y, z, distance_from_source).
    spread_queue: VecDeque<(i32, i32, i32, u8)>,
    /// Pending retraction checks after a source is removed.
    retract_queue: VecDeque<(i32, i32, i32)>,
}

impl WaterSystem {
    pub fn new() -> Self {
        Self {
            sources: crate::fluids::SourceSet::default(),
            spread_queue: VecDeque::new(),
            retract_queue: VecDeque::new(),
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

    /// Keep slice 2b — what a checkpoint carries: the sources against a rescan
    /// of `loaded`, and the pending fronts in queue order.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn checkpoint_view(&self, world: &World, loaded: &ahash::AHashSet<(i32, i32)>) -> crate::fluids::FluidCheckpoint {
        let (extra, missing) = self.sources.delta_from_rescan(world, loaded, block::WATER);
        crate::fluids::FluidCheckpoint {
            extra,
            missing,
            spread: self.spread_queue.iter().copied().collect(),
            retract: self.retract_queue.iter().copied().collect(),
        }
    }

    /// Keep slice 2b — put back what [`Self::checkpoint_view`] took.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn restore_checkpoint(&mut self, world: &World, loaded: &ahash::AHashSet<(i32, i32)>, saved: &crate::fluids::FluidCheckpoint) {
        self.sources.rebuild_from_rescan(world, loaded, block::WATER, &saved.extra, &saved.missing);
        self.spread_queue = saved.spread.iter().copied().collect();
        self.retract_queue = saved.retract.iter().copied().collect();
    }

    /// Register a water source (world-gen or player-placed).
    pub fn add_source(&mut self, x: i32, y: i32, z: i32) {
        if self.sources.insert((x, y, z)) {
            self.spread_queue.push_back((x, y, z, 0));
        }
    }

    /// Remove a water source and queue retraction.
    pub fn remove_source(&mut self, x: i32, y: i32, z: i32) {
        if self.sources.remove((x, y, z)) {
            self.retract_queue.push_back((x, y, z));
        }
    }

    /// Returns true if the position is a registered source.
    pub fn is_source(&self, x: i32, y: i32, z: i32) -> bool {
        self.sources.contains((x, y, z))
    }

    pub(crate) fn mirror_cell(&mut self, bc: &crate::protocol::BlockChange) {
        self.sources.mirror_cell(bc, block::WATER);
    }

    /// Called when a non-water block is broken adjacent to water.
    /// Queues spread from neighbouring water into the newly-open position.
    pub fn notify_block_removed(&mut self, x: i32, y: i32, z: i32, world: &World) {
        for &(dx, dy, dz) in &[(1,0,0),(-1,0,0),(0,1,0),(0,-1,0),(0,0,1),(0,0,-1)] {
            let nx = x + dx;
            let ny = y + dy;
            let nz = z + dz;
            if world.get_block(nx, ny, nz) == block::WATER {
                let dist = level_at(world, nx, ny, nz);
                self.spread_queue.push_back((nx, ny, nz, dist));
            }
        }
    }

    /// Campaign B — water quenches lava. When water arrives at `(x,y,z)`, any
    /// orthogonally-adjacent lava freezes to obsidian (the lava-side rule lives
    /// in `lava.rs`; together they cover whichever fluid moves last). Newly
    /// frozen cells are pushed to `dirty` for re-meshing.
    fn freeze_adjacent_lava(world: &mut World, x: i32, y: i32, z: i32, dirty: &mut Vec<(i32, i32, i32)>) {
        for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            // Tier 3 S2 (review of B3, T §7.5) — a lava source a player built inside a place, in
            // Survival, is not quenched (`places::protect::spares`: fluids replace nothing a place
            // spares); outside places and in Creative nothing changes.
            if world.get_block(nx, ny, nz) == block::LAVA
                && world.is_column_present_at(nx, nz)
                && !crate::places::protect::spares(world, (nx, ny, nz), None)
            {
                world.set_block(nx, ny, nz, block::OBSIDIAN);
                world.set_meta((nx, ny, nz), 0); // the lava's flow level goes with it
                dirty.push((nx, ny, nz));
            }
        }
    }

    /// Run one tick of water spreading. Returns dirty block positions.
    pub fn tick_spread(&mut self, world: &mut World) -> Vec<(i32, i32, i32)> {
        let mut dirty: Vec<(i32, i32, i32)> = Vec::new();
        let mut processed = 0;

        while processed < SPREAD_BUDGET {
            let Some((x, y, z, _)) = self.spread_queue.pop_front() else {
                break;
            };
            processed += 1;

            // Spec 02 §7.5 — a column that is not present (evicted, dropped or
            // never loaded) is a barrier: an evicted one's reads go through to
            // its real blocks, so without this the flow would continue inside
            // it. Drop the entry; its stream-in re-registers its sources.
            if !world.is_column_present_at(x, z) || world.get_block(x, y, z) != block::WATER {
                continue;
            }

            let dist = level_at(world, x, y, z);
            // A bucket wakes neighbours immediately, before the first
            // retract tick. An unsupported front must not pour back into
            // that hole or start a fresh waterfall while it is draining.
            if !self.retract_queue.is_empty()
                && Self::level_change(world, x, y, z).is_some_and(|next| next > level_at(world, x, y, z))
            {
                continue;
            }

            let below = world.get_block(x, y - 1, z);
            if y > 0 && below == block::AIR {
                world.set_block(x, y - 1, z, block::WATER);
                // Falling water is full-depth (level 0), marked falling so a
                // load never reads it as a source (`fluids::is_source_meta`).
                // This also overwrites any stale meta (set_block never touches
                // the sparse meta map).
                world.set_meta((x, y - 1, z), crate::fluids::falling_meta());
                dirty.push((x, y - 1, z));
                Self::freeze_adjacent_lava(world, x, y - 1, z, &mut dirty);
                self.spread_queue.push_back((x, y - 1, z, 0));
                continue;
            }

            if dist < MAX_SPREAD_DIST {
                for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let nx = x + dx;
                    let nz = z + dz;
                    // Never into a column that is not present: `set_block`
                    // would conjure a chunk its generation then skips.
                    if !world.is_column_present_at(nx, nz) {
                        continue;
                    }
                    let neighbour = world.get_block(nx, y, nz);
                    if neighbour == block::WATER && dist + 1 < level_at(world, nx, y, nz) {
                        // A later pour can reach a rim laid by an older one.
                        // Recompute from actual neighbours, never from an old
                        // queue distance. This only adjusts existing flow.
                        self.retract_queue.push_back((nx, y, nz));
                    } else if neighbour == block::AIR {
                        world.set_block(nx, y, nz, block::WATER);
                        dirty.push((nx, y, nz));
                        Self::freeze_adjacent_lava(world, nx, y, nz, &mut dirty);
                        // MC-parity infinite pool: a flow cell flanked by two
                        // (or more) horizontal sources becomes a source itself
                        // (level 0). Otherwise it carries a depth level that
                        // fades 1..=7 with distance (meta AUX field).
                        if self.horizontal_source_neighbours(nx, y, nz) >= 2 {
                            world.set_meta((nx, y, nz), 0);
                            self.add_source(nx, y, nz);
                        } else {
                            world.set_meta((nx, y, nz), crate::fluids::flow_meta((dist + 1).min(MAX_SPREAD_DIST)));
                            self.spread_queue.push_back((nx, y, nz, dist + 1));
                        }
                    }
                }
            }
        }

        dirty
    }

    /// A source never weakens. A flow is fed from above, or by a horizontal
    /// neighbour at a strictly deeper level (smaller AUX). Read the saved
    /// levels even across an evicted border: its water still feeds this side.
    /// Return the new level required, or 8 when the cell must drain.
    fn level_change(world: &World, x: i32, y: i32, z: i32) -> Option<u8> {
        let meta = world.meta_at(x, y, z);
        if crate::fluids::is_source_meta(meta) || world.get_block(x, y + 1, z) == block::WATER {
            return None;
        }
        let level = crate::meta::aux(meta);
        let mut next = MAX_SPREAD_DIST + 1;
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if world.get_block(x + dx, y, z + dz) == block::WATER {
                next = next.min(level_at(world, x + dx, y, z + dz) + 1);
            }
        }
        // An adjacent drain may reach a restored edge before its lake
        // column arrives. Apply the same guard on every queue path.
        if level == 1 && next > level
            && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                !world.is_column_present_at(x + dx, z + dz) && !world.is_evicted_at(x + dx, z + dz)
            })
        {
            return None;
        }
        (next != level).then_some(next)
    }

    /// Follow changes rather than counting steps from the bucket. Water can
    /// fall any distance and spread another seven blocks at each landing.
    /// A second feed can deepen an existing flow. This pass never creates
    /// water or a source, and each sideways step costs one level, so even
    /// an isolated ring eventually dries.
    /// Check the centre too: it may have refilled since the removal, or be
    /// the first unsupported cell found when restoring a saved column.
    pub fn tick_retract(&mut self, world: &mut World) -> Vec<(i32, i32, i32)> {
        let mut dirty = Vec::new();
        for _ in 0..RETRACT_BUDGET {
            let Some(centre @ (sx, sy, sz)) = self.retract_queue.pop_front() else { break };
            for (dx, dy, dz) in [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                let (x, y, z) = (sx + dx, sy + dy, sz + dz);
                if world.get_block(x, y, z) != block::WATER || !world.is_column_present_at(x, z) {
                    continue;
                }
                let Some(next) = Self::level_change(world, x, y, z) else { continue };
                if crate::places::protect::spares(world, (x, y, z), None) {
                    continue;
                }
                if dirty.len() == RETRACT_BUDGET {
                    // Finish this neighbourhood next tick, in the same order.
                    self.retract_queue.push_front(centre);
                    return dirty;
                }
                if next > MAX_SPREAD_DIST {
                    world.set_block(x, y, z, block::AIR);
                    world.set_meta((x, y, z), 0);
                } else {
                    world.set_meta((x, y, z), crate::fluids::flow_meta(next));
                    // A surviving stream can refill the bucket hole or reach
                    // beyond an old rim. Discard stale distances at dequeue.
                    self.spread_queue.push_back((x, y, z, next));
                }
                dirty.push((x, y, z));
                self.retract_queue.push_back((x, y, z));
            }
        }
        dirty
    }

    /// How many of the 4 horizontal neighbours of `(x, y, z)` are registered
    /// sources? Feeds the MC-parity infinite-pool rule (>= 2 promotes a flow
    /// cell into a source).
    fn horizontal_source_neighbours(&self, x: i32, y: i32, z: i32) -> u32 {
        [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter(|(dx, dz)| self.is_source(x + dx, y, z + dz))
            .count() as u32
    }

    /// Register a column's water sources as it loads (world open, stream-in,
    /// a pushed or repaired column): every WATER cell whose meta reads as a
    /// source (`fluids::is_source_meta`). Worldgen water carries no meta, so
    /// every ocean, lake and river cell registers, as it always has. A flow
    /// cell (level 1..=7) or falling cell (marked) does not: it stays flow,
    /// so it drains when its source goes, as it would without the load
    /// (review 2026-11-09: every water cell used to register, so a poured
    /// sheet never drained after a reload and its edges re-spread 7).
    pub fn register_column_sources(&mut self, cx: i32, cz: i32, world: &World) {
        self.scan_column(cx, cz, world, true);
        self.recheck_resident_edges(cx, cz, world);
    }

    /// A joiner's missing neighbour can still be in flight. Only restore
    /// the sources for bucket aim. The authority sends level changes.
    pub(crate) fn register_joined_column_sources(&mut self, cx: i32, cz: i32, world: &World) {
        self.scan_column(cx, cz, world, false);
    }

    fn scan_column(&mut self, cx: i32, cz: i32, world: &World, authority: bool) {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let base_x = cx * cs;
        let base_z = cz * cs;
        // Only the sections that hold blocks (a v2 column: at most the old
        // 96-block world), never the world's whole height.
        let max_y = world.column_top_y(base_x, base_z) + 1;

        for lx in 0..cs {
            for lz in 0..cs {
                let wx = base_x + lx;
                let wz = base_z + lz;
                for y in 0..max_y {
                    if world.get_block(wx, y, wz) != block::WATER {
                        continue;
                    }
                    if crate::fluids::is_source_meta(world.meta_at(wx, y, wz)) {
                        self.sources.insert((wx, y, wz));
                    } else if authority {
                        self.check_restored_flow(world, wx, y, wz);
                    }
                }
            }
        }
    }

    /// Ordinary saves keep the level but not the queue. A pristine lake
    /// may still be awaiting generation next door. Only a level-one flow
    /// could be its immediate downstream neighbour: any intervening flow
    /// would itself have edited the column and survived the save.
    fn check_restored_flow(&mut self, world: &World, x: i32, y: i32, z: i32) {
        if Self::level_change(world, x, y, z).is_none() {
            return;
        }
        self.retract_queue.push_back((x, y, z));
    }

    /// Revisit deferred cells once their neighbour arrives. Only inspect
    /// the facing wall of edited resident sections. This needs no polling
    /// and no extra state in authority checkpoints.
    fn recheck_resident_edges(&mut self, cx: i32, cz: i32, world: &World) {
        if world.block_meta.is_empty() {
            return;
        }
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let (bx, bz) = (cx * cs, cz * cs);
        for (sx, sz, dx, dz) in [
            (bx - 1, bz, 0, 1), (bx + cs, bz, 0, 1),
            (bx, bz - 1, 1, 0), (bx, bz + cs, 1, 0),
        ] {
            for cy in 0..=crate::world::MAX_CHUNK_Y {
                let Some(chunk) = world.get_chunk(sx.div_euclid(cs), cy, sz.div_euclid(cs)) else { continue };
                if !chunk.persist() {
                    continue;
                }
                for i in 0..cs {
                    let (x, z) = (sx + dx * i, sz + dz * i);
                    for ly in 0..cs {
                        if chunk.get(x.rem_euclid(cs) as usize, ly as usize, z.rem_euclid(cs) as usize) == block::WATER {
                            let y = cy * cs + ly;
                            if level_at(world, x, y, z) == 1 {
                                self.check_restored_flow(world, x, y, z);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Forget the sources in chunk column `(cx, cz)` as it streams out (Phase
    /// B1 review: the set otherwise grew with every column ever loaded). No
    /// retraction — the blocks stay; `register_column_sources` re-adds them
    /// on stream-in. Queued spread entries there are dropped when popped.
    pub fn forget_column(&mut self, cx: i32, cz: i32) {
        self.sources.forget_column(cx, cz);
    }
}

/// Depth level (0..=7) of the water cell at `(x, y, z)`. 0 = source or full
/// (falling) water; 1..=7 fades out from the source. Reads the meta AUX field
/// — worldgen ocean cells carry no meta entry and therefore read 0 (full).
/// This is the level the mesher, [`flow_vector`] consumers, and the future
/// water wheel (Electricity Phase 3–4) all share.
pub fn level_at(world: &World, x: i32, y: i32, z: i32) -> u8 {
    crate::meta::aux(world.meta_at(x, y, z))
}

/// Horizontal push (blocks/tick²) a flowing current applies to entities and
/// swimming players each tick. Feel knob — tune on playtest.
pub const FLOW_PUSH: f32 = 0.02;

/// Render height of a water cell's surface for a given depth level (MC-like:
/// level 0 → 8/9 ≈ 0.889, fading to level 7 → 1/9 ≈ 0.111). Shared by the
/// mesher today and by anything that later needs "where is the water surface"
/// (boats, splash particles).
pub fn water_surface_height(level: u8) -> f32 {
    (8.0 - level.min(7) as f32) / 9.0
}

/// Weight an edge-drop (flow about to fall over a lip) contributes to the
/// flow direction, relative to one depth-level of gradient.
const EDGE_DROP_WEIGHT: f32 = 2.0;

/// The current at a water cell: a unit-length direction the water is flowing,
/// or `None` for still water (uniform pool / lone source). Pure — THE query
/// the entity/player push uses today and the water wheel (Electricity Phase
/// 3–4), boats, and item streams consume later.
///
/// Direction is derived from the depth-level gradient (toward shallower
/// neighbouring flow, away from deeper), pulled toward edge-drops (an AIR
/// neighbour with water below it), with a downward component while falling.
pub fn flow_vector(world: &World, x: i32, y: i32, z: i32) -> Option<[f32; 3]> {
    if world.get_block(x, y, z) != block::WATER {
        return None;
    }
    let level = level_at(world, x, y, z) as f32;
    let mut vx = 0.0f32;
    let mut vz = 0.0f32;
    for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
        let (nx, nz) = (x + dx, z + dz);
        let nb = world.get_block(nx, y, nz);
        if nb == block::WATER {
            let d = level_at(world, nx, y, nz) as f32 - level;
            vx += dx as f32 * d;
            vz += dz as f32 * d;
        } else if nb == block::AIR && world.get_block(nx, y - 1, nz) == block::WATER {
            vx += dx as f32 * EDGE_DROP_WEIGHT;
            vz += dz as f32 * EDGE_DROP_WEIGHT;
        }
    }
    let vy = if world.get_block(x, y - 1, z) == block::AIR { -EDGE_DROP_WEIGHT } else { 0.0 };
    let mag = (vx * vx + vy * vy + vz * vz).sqrt();
    if mag < 1e-4 {
        return None;
    }
    Some([vx / mag, vy / mag, vz / mag])
}

#[cfg(test)]
mod retraction_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;
    use crate::world::World;

    /// Stone floor at y=9 over a comfortable area so spread stays horizontal.
    fn world_with_floor() -> World {
        let mut w = World::new();
        for x in -12..=12 {
            for z in -12..=12 {
                w.set_block(x, 9, z, block::STONE);
            }
        }
        w
    }

    fn settle(ws: &mut WaterSystem, w: &mut World) {
        for _ in 0..64 {
            ws.tick_spread(w);
        }
    }

    #[test]
    fn horizontal_spread_writes_depth_levels() {
        let mut w = world_with_floor();
        let mut ws = WaterSystem::new();
        w.set_block(0, 10, 0, block::WATER);
        ws.add_source(0, 10, 0);
        settle(&mut ws, &mut w);
        assert_eq!(w.get_block(3, 10, 0), block::WATER, "spread reached x=3");
        assert_eq!(level_at(&w, 0, 10, 0), 0, "source is level 0");
        assert_eq!(level_at(&w, 1, 10, 0), 1);
        assert_eq!(level_at(&w, 2, 10, 0), 2);
        assert_eq!(level_at(&w, 7, 10, 0), 7, "rim of the 7-block spread");
    }

    #[test]
    fn falling_water_is_full_depth() {
        let mut w = world_with_floor();
        // Open a shaft: remove floor under (1,10,0)'s neighbour so water falls.
        w.set_block(2, 9, 0, block::AIR);
        w.set_block(2, 8, 0, block::STONE); // land one below
        let mut ws = WaterSystem::new();
        w.set_block(0, 10, 0, block::WATER);
        ws.add_source(0, 10, 0);
        settle(&mut ws, &mut w);
        assert_eq!(w.get_block(2, 9, 0), block::WATER, "water fell into the shaft");
        assert_eq!(level_at(&w, 2, 9, 0), 0, "falling water lands full-depth");
        assert!(crate::fluids::is_falling_at(&w, 2, 9, 0), "and is marked falling");
        assert!(!crate::fluids::is_source_meta(w.meta_at(2, 9, 0)), "so it never reads as a source");
    }

    /// Review 2026-11-09 — only sources register: meta-free water (an ocean,
    /// a lake, a placed source) every cell of it, however deep; a flow level
    /// or the falling mark never.
    #[test]
    fn registration_takes_sources_and_skips_flow() {
        let mut w = World::new();
        for y in 20..=22 {
            w.set_block(4, y, 4, block::WATER); // a meta-free column, 3 deep
        }
        w.set_block(6, 20, 4, block::WATER);
        w.set_meta((6, 20, 4), crate::fluids::flow_meta(3));
        w.set_block(8, 20, 4, block::WATER);
        w.set_meta((8, 20, 4), crate::fluids::falling_meta());
        let mut ws = WaterSystem::new();
        ws.register_column_sources(0, 0, &w);
        for y in 20..=22 {
            assert!(ws.is_source(4, y, 4), "meta-free water at y {y} is a source");
        }
        assert!(!ws.is_source(6, 20, 4), "a level-3 flow is not");
        assert!(!ws.is_source(8, 20, 4), "falling water is not");
    }

    #[test]
    fn retraction_clears_depth_meta() {
        let mut w = world_with_floor();
        let mut ws = WaterSystem::new();
        w.set_block(0, 10, 0, block::WATER);
        ws.add_source(0, 10, 0);
        settle(&mut ws, &mut w);
        assert_ne!(level_at(&w, 2, 10, 0), 0, "flow cell has a level before retract");
        w.set_block(0, 10, 0, block::AIR);
        ws.remove_source(0, 10, 0);
        for _ in 0..64 {
            ws.tick_retract(&mut w);
        }
        assert_eq!(w.get_block(2, 10, 0), block::AIR, "orphan retracted");
        assert_eq!(w.meta_at(2, 10, 0), 0, "orphan's depth meta cleared");
    }

    #[test]
    fn two_adjacent_sources_make_infinite_pool() {
        // MC parity: a flow cell with >= 2 horizontal source neighbours
        // becomes a source itself — the classic 2x2 infinite pool.
        let mut w = world_with_floor();
        let mut ws = WaterSystem::new();
        w.set_block(0, 10, 0, block::WATER);
        w.set_block(2, 10, 0, block::WATER);
        ws.add_source(0, 10, 0);
        ws.add_source(2, 10, 0);
        settle(&mut ws, &mut w);
        assert_eq!(w.get_block(1, 10, 0), block::WATER, "gap filled");
        assert!(ws.is_source(1, 10, 0), "gap cell promoted to source");
        assert_eq!(level_at(&w, 1, 10, 0), 0, "promoted source is full depth");
    }

    #[test]
    fn flow_vector_points_downstream() {
        let mut w = world_with_floor();
        let mut ws = WaterSystem::new();
        w.set_block(0, 10, 0, block::WATER);
        ws.add_source(0, 10, 0);
        settle(&mut ws, &mut w);
        let f = flow_vector(&w, 2, 10, 0).expect("flow cell has a current");
        assert!(f[0] > 0.5, "current points away from the source (+x): {f:?}");
        assert!(f[2].abs() < 0.5, "no sideways bias on the +x axis: {f:?}");
        // Symmetric check on the -x arm.
        let g = flow_vector(&w, -2, 10, 0).expect("flow cell has a current");
        assert!(g[0] < -0.5, "-x arm flows -x: {g:?}");
    }

    #[test]
    fn flow_vector_none_for_still_pool_and_non_water() {
        let mut w = world_with_floor();
        // A lone source with sources all around (mini pool of sources).
        for x in 0..2 {
            for z in 0..2 {
                w.set_block(x, 10, z, block::WATER);
            }
        }
        // All level 0 (no meta), fully enclosed by more water on every side?
        // Interior cell (0,10,0) has water at (1,..) and (0,..,1) at equal
        // level and AIR at (-1,..)/(..,-1) with no water below → edge pull
        // exists there. Wall it in so it is genuinely still:
        for &(x, z) in &[(-1, 0), (2, 0), (0, -1), (0, 2), (-1, 1), (2, 1), (1, -1), (1, 2)] {
            w.set_block(x, 10, z, block::STONE);
        }
        assert_eq!(flow_vector(&w, 0, 10, 0), None, "walled uniform pool is still");
        assert_eq!(flow_vector(&w, 5, 12, 5), None, "non-water cell has no flow");
    }

    #[test]
    fn flow_vector_pulls_toward_edge_drop_and_down_while_falling() {
        let mut w = world_with_floor();
        // Manual construction: a flow cell (level 3) beside a lip — the +x
        // neighbour is AIR with water already below it (the far side of a
        // waterfall edge).
        w.set_block(0, 10, 0, block::WATER);
        w.set_meta((0, 10, 0), crate::meta::with_aux(0, 3));
        w.set_block(1, 9, 0, block::WATER); // below the AIR neighbour at (1,10,0)
        let f = flow_vector(&w, 0, 10, 0).expect("lip cell is flowing");
        assert!(f[0] > 0.5, "current pulls toward the drop (+x): {f:?}");
        // Mid-fall: a water cell with AIR directly below points down.
        let mut w2 = World::new();
        w2.set_block(5, 20, 5, block::WATER);
        let g = flow_vector(&w2, 5, 20, 5).expect("mid-air water is falling");
        assert!(g[1] < -0.5, "falling cell's current points down: {g:?}");
    }

    #[test]
    fn water_surface_height_fades_monotonically() {
        assert!((water_surface_height(0) - 8.0 / 9.0).abs() < 1e-6, "source ≈ 0.889");
        assert!((water_surface_height(7) - 1.0 / 9.0).abs() < 1e-6, "rim ≈ 0.111");
        for l in 0..7u8 {
            assert!(
                water_surface_height(l) > water_surface_height(l + 1),
                "strictly decreasing at level {l}"
            );
        }
        assert_eq!(
            water_surface_height(9),
            water_surface_height(7),
            "out-of-range clamps"
        );
    }

    #[test]
    fn worldgen_column_registration_leaves_meta_untouched() {
        let mut w = World::new();
        w.set_block(4, 20, 4, block::WATER);
        let mut ws = WaterSystem::new();
        ws.register_column_sources(0, 0, &w);
        assert!(ws.is_source(4, 20, 4));
        assert_eq!(w.meta_at(4, 20, 4), 0, "ocean cells stay meta-free (level 0)");
    }

    /// Spec 02 §7.5 — read-through makes an evicted column read its real
    /// blocks, so water must treat it as a barrier: no spread into it, and
    /// queued cells inside it are dropped (re-registered on restore).
    #[test]
    fn water_does_not_spread_into_an_evicted_column() {
        let mut w = world_with_floor();
        // Floor for column (1,0) (x 16..32), then evict it (edited → kept).
        for x in 13..32 {
            for z in -12..16 {
                w.set_block(x, 9, z, block::STONE);
            }
        }
        assert!(w.evict_column(1, 0));
        let mut ws = WaterSystem::new();
        w.set_block(12, 10, 0, block::WATER);
        ws.add_source(12, 10, 0);
        settle(&mut ws, &mut w);
        assert_eq!(w.get_block(15, 10, 0), block::WATER, "spreads inside resident columns");
        assert_eq!(w.get_block(16, 10, 0), block::AIR, "stops at the evicted column");
        assert!(!w.has_chunk(1, 0, 0), "no stray chunk");
    }
}
