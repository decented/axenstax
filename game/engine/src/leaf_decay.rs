//! Leaf decay system — unsupported leaves decay after their log is removed.
//!
//! When a log is broken, nearby leaves are queued for support checks.
//! A leaf is supported if it can reach a log within 4 blocks via other leaves.
//! Unsupported leaves decay with a random delay for natural appearance.

use std::collections::VecDeque;
use ahash::{AHashMap, AHashSet};
use crate::block;
use crate::world::World;

/// Max BFS distance from leaf to log for support.
const MAX_SUPPORT_DIST: u8 = 4;
/// Max leaves to support-check per tick.
const CHECK_BUDGET: usize = 16;
/// Max leaves to decay per tick.
const DECAY_BUDGET: usize = 8;
/// Hard ceiling on each queue. A burst of log destruction (clear-cut, TNT)
/// queues leaves far faster than the per-tick drain; without a cap the queues
/// grow unbounded (engine audit 2026-06-04, E). De-dup keeps it near the count
/// of distinct affected leaves; this backstops the pathological case.
const MAX_QUEUE: usize = 8192;

/// Spawn the sapling drops a [`LeafDecaySystem::tick`] rolled (drained with
/// [`LeafDecaySystem::take_sapling_drops`]) as item entities. Shared by the
/// client loop and `GameServer::tick` (T1-3, 2026-10-05) so a decayed leaf on a
/// hosted or dedicated world drops the same sapling a single-player one does.
pub fn spawn_sapling_drops(
    ecs: &mut hecs::World,
    drops: Vec<(i32, i32, i32, crate::item::MaterialId)>,
) {
    for (x, y, z, mat) in drops {
        crate::entity::spawn_item(
            ecs,
            glam::Vec3::new(x as f32 + 0.5, y as f32 + 0.2, z as f32 + 0.5),
            crate::item::ItemStack::new_material(mat, 1),
            (x ^ z) as u32,
        );
    }
}

pub struct LeafDecaySystem {
    /// Leaves pending a support check.
    check_queue: Vec<(i32, i32, i32)>,
    /// Membership set for `check_queue` — de-dups overlapping `on_log_broken`
    /// radii so the same leaf isn't queued (and re-BFS'd) many times.
    check_set: AHashSet<(i32, i32, i32)>,
    /// Unsupported leaves waiting to decay: (x, y, z, tick_to_decay).
    decay_queue: Vec<(i32, i32, i32, u64)>,
    /// Membership set for `decay_queue` — a leaf is only scheduled once.
    decay_set: AHashSet<(i32, i32, i32)>,
    /// Monotonic tick counter (incremented each call to tick).
    tick: u64,
    /// Sapling drops rolled this tick (2026-07-04): (x, y, z, sapling
    /// material). Drained by the caller via [`take_sapling_drops`] — this
    /// module has no ECS access, so the item entity spawn happens there.
    pending_sapling_drops: Vec<(i32, i32, i32, crate::item::MaterialId)>,
    /// Tier 3 S3 (T §5.2) — leaves a Sawmill's felling set off, each with the mill that did: such a leaf is
    /// held to the mill's felling rules (`places::grove::may_decay_leaf`) when it is queued and again when
    /// it is removed. A leaf with no entry is an ordinary one. Session only: never digested, checkpointed
    /// or saved (a restored queue holds its leaves as ordinary ones, a limit named in §15).
    /// [D] (S3, review of C2, 2026-11-18) The scope lives on the scheduled job: once a leaf is on the decay
    /// queue no later support check clears it, and a mill's felling never queues, tags or re-tags a leaf
    /// that is already queued or already scheduled. Only a player's break (`on_log_broken`) takes it off.
    mill_scope: AHashMap<(i32, i32, i32), (i32, i32, i32)>,
}

/// Check queue, decay queue, tick, for `GameServer::sim_digest` and the
/// authority checkpoint.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) type LeafDigestView = (Vec<(i32, i32, i32)>, Vec<(i32, i32, i32, u64)>, u64);

impl LeafDecaySystem {
    /// Keep slice 1 — the queues in order (which is state) and the tick, for
    /// `GameServer::sim_digest`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn digest_view(&self) -> LeafDigestView {
        (self.check_queue.clone(), self.decay_queue.clone(), self.tick)
    }

    /// Keep slice 2b — put back what [`Self::digest_view`] took; the membership
    /// sets follow from the queues.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn restore_view(&mut self, (check, decay, tick): LeafDigestView) {
        self.check_set = check.iter().copied().collect();
        self.decay_set = decay.iter().map(|&(x, y, z, _)| (x, y, z)).collect();
        self.check_queue = check;
        self.decay_queue = decay;
        self.tick = tick;
        self.mill_scope.clear();
    }

    /// Drain the sapling drops rolled since the last call (2026-07-04).
    pub fn take_sapling_drops(&mut self) -> Vec<(i32, i32, i32, crate::item::MaterialId)> {
        std::mem::take(&mut self.pending_sapling_drops)
    }

    pub fn new() -> Self {
        Self {
            check_queue: Vec::new(),
            check_set: AHashSet::new(),
            decay_queue: Vec::new(),
            decay_set: AHashSet::new(),
            tick: 0,
            pending_sapling_drops: Vec::new(),
            mill_scope: AHashMap::new(),
        }
    }

    /// Called when any log is broken. Scans nearby leaves (of every species)
    /// and queues them for support checks. Was OAK-only — breaking a Birch /
    /// Spruce / Jungle / etc. log left its leaves floating forever (#14).
    pub fn on_log_broken(&mut self, x: i32, y: i32, z: i32, world: &World) {
        let radius = 5;
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let bx = x + dx;
                    let by = y + dy;
                    let bz = z + dz;
                    if block::is_any_leaves(world.get_block(bx, by, bz)) {
                        // A player's break owns the decay of the leaves it uncovers: they are no
                        // longer a mill's.
                        if !self.mill_scope.is_empty() {
                            self.mill_scope.remove(&(bx, by, bz));
                        }
                        if self.check_queue.len() < MAX_QUEUE && self.check_set.insert((bx, by, bz)) {
                            self.check_queue.push((bx, by, bz));
                        }
                    }
                }
            }
        }
    }

    /// Tier 3 S3 (T §5.2) — a log at `(x, y, z)` was felled by the Sawmill at `mill`: like
    /// [`Self::on_log_broken`], except that only a leaf the mill's felling rules allow is queued (a natural
    /// leaf, in the mill's Place, outside any Plot the mill may not fell in), and each is held to the same
    /// rules again when it is removed (`tick`). A leaf already queued stays as it was queued.
    pub fn on_mill_log_felled(&mut self, x: i32, y: i32, z: i32, mill: (i32, i32, i32), world: &World) {
        let radius = 5;
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let cell = (x + dx, y + dy, z + dz);
                    if block::is_any_leaves(world.get_block(cell.0, cell.1, cell.2))
                        && self.check_queue.len() < MAX_QUEUE
                        && !self.check_set.contains(&cell)
                        // Already scheduled to decay (by a player's break, or by another felling): that
                        // job keeps its own scope, or none; a mill's check never takes it over.
                        && !self.decay_set.contains(&cell)
                        && crate::places::grove::may_decay_leaf(world, mill, cell)
                    {
                        self.check_set.insert(cell);
                        self.check_queue.push(cell);
                        self.mill_scope.insert(cell, mill);
                    }
                }
            }
        }
    }

    /// Run one tick: check leaf support, then decay expired leaves.
    /// Returns dirty block positions.
    pub fn tick(&mut self, world: &mut World) -> Vec<(i32, i32, i32)> {
        self.tick += 1;
        let mut dirty: Vec<(i32, i32, i32)> = Vec::new();

        // Phase 1: Support checks
        let mut checked = 0;
        while checked < CHECK_BUDGET && !self.check_queue.is_empty() {
            let (lx, ly, lz) = self.check_queue.swap_remove(0);
            self.check_set.remove(&(lx, ly, lz));
            checked += 1;

            // Skip if already decayed or replaced
            if !block::is_any_leaves(world.get_block(lx, ly, lz)) {
                self.release_check_scope((lx, ly, lz));
                continue;
            }

            if self.is_supported(lx, ly, lz, world) {
                self.release_check_scope((lx, ly, lz));
            } else {
                // Random delay: 27-108 ticks at 5 Hz = 5.4-21.6 seconds.
                // Schedule each leaf for decay at most once.
                let delay = 27 + simple_hash(lx, ly, lz) % 82;
                if self.decay_set.insert((lx, ly, lz)) {
                    self.decay_queue.push((lx, ly, lz, self.tick + delay as u64));
                }
            }
        }

        // Phase 2: Decay expired leaves
        let mut decayed = 0;
        let mut i = 0;
        while i < self.decay_queue.len() && decayed < DECAY_BUDGET {
            if self.decay_queue[i].3 <= self.tick {
                let (dx, dy, dz, _) = self.decay_queue.swap_remove(i);
                self.decay_set.remove(&(dx, dy, dz));
                // Only decay if still a leaf (might have been broken by player)
                let leaf_id = world.get_block(dx, dy, dz);
                // A leaf a mill's felling set off is held to the mill's rules again here: one that no
                // longer passes (placed since, across a Place's edge, in a Plot) is left alone.
                if let Some(mill) = self.mill_scope.remove(&(dx, dy, dz))
                    && !crate::places::grove::may_decay_leaf(world, mill, (dx, dy, dz))
                {
                    continue;
                }
                if block::is_any_leaves(leaf_id) {
                    world.set_block(dx, dy, dz, block::AIR);
                    // Owner-inbox #1/2/3 — a decayed leaf drops any wallpaper
                    // overlays on its cell, so no orphan resurfaces later.
                    world.remove_face_attachments_at((dx, dy, dz));
                    // Saplings (2026-07-04): ~1 in 20 decayed leaves drops the
                    // species' sapling — the renewable tree loop. Deterministic
                    // per position+tick; the caller spawns the item entity.
                    if let Some(species) = block::species_for_leaves(leaf_id) {
                        let h = (dx as u64 & 0xFFFF)
                            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            .wrapping_add((dz as u64 & 0xFFFF) << 24)
                            .wrapping_add(dy as u64)
                            ^ self.tick.wrapping_mul(31);
                        if h.is_multiple_of(20) {
                            self.pending_sapling_drops.push((
                                dx,
                                dy,
                                dz,
                                crate::block::sapling_material_for(species),
                            ));
                        }
                    }
                    dirty.push((dx, dy, dz));
                    decayed += 1;
                }
                // Don't increment i — swap_remove moved last element here
            } else {
                i += 1;
            }
        }

        dirty
    }

    /// A check that ends with no decay to schedule gives up its own scope. A leaf already scheduled to
    /// decay keeps the scope it was scheduled with: a later check never clears it.
    fn release_check_scope(&mut self, cell: (i32, i32, i32)) {
        if !self.decay_set.contains(&cell) {
            self.mill_scope.remove(&cell);
        }
    }

    /// BFS from a leaf block through other leaves. Returns true if a log is
    /// reachable within MAX_SUPPORT_DIST steps.
    fn is_supported(&self, x: i32, y: i32, z: i32, world: &World) -> bool {
        let mut visited: AHashSet<(i32, i32, i32)> = AHashSet::new();
        let mut frontier: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
        visited.insert((x, y, z));
        frontier.push_back((x, y, z, 0));

        while let Some((cx, cy, cz, dist)) = frontier.pop_front() {
            for &(dx, dy, dz) in &[(1,0,0),(-1,0,0),(0,1,0),(0,-1,0),(0,0,1),(0,0,-1)] {
                let nx = cx + dx;
                let ny = cy + dy;
                let nz = cz + dz;

                if !visited.insert((nx, ny, nz)) {
                    continue;
                }

                let blk = world.get_block(nx, ny, nz);
                if block::is_any_log_block(blk) {
                    return true; // Found a supporting log (any species)
                }
                if block::is_any_leaves(blk) && dist + 1 < MAX_SUPPORT_DIST {
                    frontier.push_back((nx, ny, nz, dist + 1));
                }
            }
        }
        false
    }
}

/// Simple deterministic hash for random delay variation.
fn simple_hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ z.wrapping_mul(1274126177);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)).unsigned_abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::FaceAttachment;

    #[test]
    fn repeated_log_breaks_do_not_duplicate_queue_entries() {
        // Overlapping on_log_broken radii covered the same leaves repeatedly,
        // growing check_queue unbounded faster than the 16/tick drain (engine
        // audit 2026-06-04, E). De-dup keeps each leaf queued once.
        let mut world = World::new();
        let mut sys = LeafDecaySystem::new();
        world.set_block(0, 70, 0, block::OAK_LEAVES);
        world.set_block(1, 70, 0, block::OAK_LEAVES);
        for _ in 0..5 {
            sys.on_log_broken(0, 70, 0, &world); // same spot, overlapping radii
        }
        assert_eq!(sys.check_queue.len(), 2, "2 unique leaves, not 10 (5 breaks × 2)");
        assert_eq!(sys.check_set.len(), 2, "membership set tracks the unique leaves");
    }

    #[test]
    fn decayed_leaf_clears_its_face_attachments() {
        // Owner-inbox #1/2/3 — when an unsupported leaf decays to AIR it must
        // drop any wallpaper overlay on its cell, or the overlay orphans and
        // resurfaces as phantom wallpaper + a dupe-on-break when the cell is
        // re-occupied. (Sibling of falling_blocks::falling_block_clears_its_face_overlays.)
        let mut world = World::new();
        let mut sys = LeafDecaySystem::new();
        let leaf = (0, 70, 0);
        // A lone leaf with no log within range is unsupported -> decays.
        world.set_block(leaf.0, leaf.1, leaf.2, block::OAK_LEAVES);
        world.set_face_attachment(leaf, 0, FaceAttachment::Wallpaper(block::WALLPAPER_GREEN));

        sys.on_log_broken(leaf.0, leaf.1, leaf.2, &world);
        // Tick well past the 27-108-tick decay delay.
        for _ in 0..200 {
            sys.tick(&mut world);
        }

        assert_eq!(
            world.get_block(leaf.0, leaf.1, leaf.2),
            block::AIR,
            "unsupported leaf must have decayed"
        );
        assert!(
            world.face_attachment_at(leaf, 0).is_none(),
            "a decayed leaf must not leave an orphan wallpaper overlay"
        );
    }

    /// #14 — leaf decay must handle EVERY species, not just oak. A birch leaf
    /// supported only by a birch log must survive while that log stands (proving
    /// `is_supported`'s BFS recognises a birch log as support, and
    /// `on_log_broken`/`tick` recognise birch leaves) and decay once the log is
    /// gone. Before the fix these hard-checked OAK_LOG/OAK_LEAVES, so non-oak
    /// leaves floated forever.
    #[test]
    fn non_oak_leaves_decay_when_their_log_is_removed() {
        let mut world = World::new();
        let mut sys = LeafDecaySystem::new();
        let log = (0, 70, 0);
        let leaf = (1, 70, 0); // adjacent → supported while the log stands

        world.set_block(log.0, log.1, log.2, block::BIRCH_LOG);
        world.set_block(leaf.0, leaf.1, leaf.2, block::BIRCH_LEAVES);

        // Phase 1 — while the birch log stands, a support check leaves the birch
        // leaf in place (it reaches the log within MAX_SUPPORT_DIST).
        sys.on_log_broken(leaf.0, leaf.1, leaf.2, &world);
        for _ in 0..200 {
            sys.tick(&mut world);
        }
        assert_eq!(
            world.get_block(leaf.0, leaf.1, leaf.2),
            block::BIRCH_LEAVES,
            "a birch leaf supported by a standing birch log must NOT decay"
        );

        // Phase 2 — remove the birch log and notify: the now-unsupported birch
        // leaf must decay to AIR.
        world.set_block(log.0, log.1, log.2, block::AIR);
        sys.on_log_broken(log.0, log.1, log.2, &world);
        for _ in 0..200 {
            sys.tick(&mut world);
        }
        assert_eq!(
            world.get_block(leaf.0, leaf.1, leaf.2),
            block::AIR,
            "a birch leaf must decay once its only birch-log support is removed (#14)"
        );
    }

    // ── Tier 3 S3, review of C2 (C2g): a leaf decay keeps the scope it was scheduled with ──────────────

    const MILL_A: (i32, i32, i32) = (0, 64, 0);
    const MILL_B: (i32, i32, i32) = (1, 64, 0);
    const LEAF: (i32, i32, i32) = (3, 70, 3);

    /// A natural leaf a mill's felling queued (a log cell of the felled tree beside it), checked and
    /// scheduled for decay. Returns the system holding it.
    fn leaf_scheduled_by_a_mill(world: &mut World) -> LeafDecaySystem {
        let mut sys = LeafDecaySystem::new();
        world.set_block(LEAF.0, LEAF.1, LEAF.2, block::OAK_LEAVES);
        sys.on_mill_log_felled(3, 69, 3, MILL_A, world);
        sys.tick(world);
        assert!(sys.decay_set.contains(&LEAF), "scheduled (no log holds it)");
        assert_eq!(sys.mill_scope.get(&LEAF), Some(&MILL_A), "with the mill's scope");
        sys
    }

    /// Past the longest decay delay.
    fn run_out(sys: &mut LeafDecaySystem, world: &mut World) {
        for _ in 0..200 {
            sys.tick(world);
        }
    }

    /// [D] (S3, review of C2, 2026-11-18): the scope lives on the scheduled job. A second mill's felling that
    /// finds the leaf supported (a log was added since) does not clear it, so a decorative leaf put there
    /// meanwhile is still protected when the first decay comes due.
    #[test]
    fn a_second_mills_check_never_clears_the_scope_of_a_decay_already_scheduled() {
        let mut world = World::new();
        let mut sys = leaf_scheduled_by_a_mill(&mut world);
        // A supporting log arrives beside the leaf, and a second mill fells a different tree in scan range.
        world.set_block(LEAF.0, LEAF.1 + 1, LEAF.2, block::OAK_LOG);
        sys.on_mill_log_felled(4, 69, 4, MILL_B, &world);
        sys.tick(&mut world);
        assert!(sys.decay_set.contains(&LEAF), "the first decay is still scheduled");
        assert_eq!(sys.mill_scope.get(&LEAF), Some(&MILL_A), "and still the first mill's: nothing cleared or took it");
        // A player puts a decorative leaf where the leaf stood.
        world.set_placed(LEAF.0, LEAF.1, LEAF.2, true);
        run_out(&mut sys, &mut world);
        assert_eq!(world.get_block(LEAF.0, LEAF.1, LEAF.2), block::OAK_LEAVES, "the decorative leaf survives the decay");
    }

    /// [D] (S3, review of C2, 2026-11-18): a mill's check never takes over a decay a player's break already
    /// scheduled. That decay is an ordinary one (it takes a leaf a player has put there since, as ever); the
    /// mill's rules do not apply to it.
    #[test]
    fn a_mill_check_never_takes_over_a_decay_a_players_break_scheduled() {
        let mut world = World::new();
        let mut sys = LeafDecaySystem::new();
        world.set_block(LEAF.0, LEAF.1, LEAF.2, block::OAK_LEAVES);
        sys.on_log_broken(3, 69, 3, &world);
        sys.tick(&mut world);
        assert!(sys.decay_set.contains(&LEAF) && !sys.mill_scope.contains_key(&LEAF), "scheduled by a player: no scope");
        // A mill fells a tree nearby while the leaf is still a natural one the mill could bring down.
        sys.on_mill_log_felled(4, 69, 4, MILL_A, &world);
        sys.tick(&mut world);
        assert!(!sys.mill_scope.contains_key(&LEAF), "the mill did not take it over");
        world.set_placed(LEAF.0, LEAF.1, LEAF.2, true);
        run_out(&mut sys, &mut world);
        assert_eq!(world.get_block(LEAF.0, LEAF.1, LEAF.2), block::AIR, "the player's decay is ordinary: it ran");
    }

    /// The explicit override stays: a player's log break clears the scope of a leaf a mill had queued (but
    /// not yet checked), so that leaf decays as an ordinary one.
    #[test]
    fn a_players_break_still_takes_a_queued_leaf_off_the_mills_rules() {
        let mut world = World::new();
        let mut sys = LeafDecaySystem::new();
        world.set_block(LEAF.0, LEAF.1, LEAF.2, block::OAK_LEAVES);
        sys.on_mill_log_felled(3, 69, 3, MILL_A, &world);
        assert_eq!(sys.mill_scope.get(&LEAF), Some(&MILL_A), "queued by the mill");
        sys.on_log_broken(4, 69, 4, &world);
        assert!(!sys.mill_scope.contains_key(&LEAF), "a player's break owns the decay now");
        world.set_placed(LEAF.0, LEAF.1, LEAF.2, true);
        run_out(&mut sys, &mut world);
        assert_eq!(world.get_block(LEAF.0, LEAF.1, LEAF.2), block::AIR, "so it decays as an ordinary leaf, placed or not");
    }

    /// The leaf-specific Plot restriction: a natural leaf inside a Plot that is not the mill author's is
    /// never queued by the mill's felling and so never decays, while the same leaf outside it does.
    #[test]
    fn a_mills_felling_never_brings_down_a_leaf_in_a_plot_that_is_not_its_authors() {
        let author = crate::authorship::AuthorKey::Npub("npub1miller".into());
        for in_plot in [true, false] {
            let mut world = World::new();
            world.set_block(MILL_A.0, MILL_A.1, MILL_A.2, block::SAWMILL);
            world.record_author(MILL_A.0, MILL_A.1, MILL_A.2, Some(&author));
            if in_plot {
                world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub("npub1other".into()), LEAF.0, 64, LEAF.2));
            }
            let mut sys = LeafDecaySystem::new();
            world.set_block(LEAF.0, LEAF.1, LEAF.2, block::OAK_LEAVES);
            sys.on_mill_log_felled(3, 69, 3, MILL_A, &world);
            run_out(&mut sys, &mut world);
            let expect = if in_plot { block::OAK_LEAVES } else { block::AIR };
            assert_eq!(world.get_block(LEAF.0, LEAF.1, LEAF.2), expect, "in a foreign Plot: {in_plot}");
        }
    }

    /// [D] (S3, review of C2g, 2026-11-18) item 7, the enqueue half: a leaf in a Plot that is not the mill
    /// author's is never QUEUED by the felling (the queue, the set and the scope all stay empty), while the
    /// same leaf outside it is.
    #[test]
    fn a_foreign_plot_leaf_is_never_queued_by_a_mills_felling() {
        let author = crate::authorship::AuthorKey::Npub("npub1miller".into());
        for in_plot in [true, false] {
            let mut world = World::new();
            world.set_block(MILL_A.0, MILL_A.1, MILL_A.2, block::SAWMILL);
            world.record_author(MILL_A.0, MILL_A.1, MILL_A.2, Some(&author));
            if in_plot {
                world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub("npub1other".into()), LEAF.0, 64, LEAF.2));
            }
            world.set_block(LEAF.0, LEAF.1, LEAF.2, block::OAK_LEAVES);
            let mut sys = LeafDecaySystem::new();
            sys.on_mill_log_felled(3, 69, 3, MILL_A, &world);
            assert_eq!(sys.check_queue.contains(&LEAF), !in_plot, "queued only outside the Plot (in a Plot: {in_plot})");
            assert_eq!(sys.check_set.contains(&LEAF), !in_plot);
            assert_eq!(sys.mill_scope.contains_key(&LEAF), !in_plot);
        }
    }

    /// [D] (S3, review of C2g, 2026-11-18) item 7, the removal half: a leaf is queued by a felling and scheduled to
    /// decay, THEN a foreign Plot is made over it. Only the check at removal can save it. The control: the same
    /// sequence with no Plot made decays it.
    #[test]
    fn a_plot_made_after_a_leaf_was_scheduled_still_saves_it_at_removal() {
        let author = crate::authorship::AuthorKey::Npub("npub1miller".into());
        for plot_made in [true, false] {
            let mut world = World::new();
            world.set_block(MILL_A.0, MILL_A.1, MILL_A.2, block::SAWMILL);
            world.record_author(MILL_A.0, MILL_A.1, MILL_A.2, Some(&author));
            world.set_block(LEAF.0, LEAF.1, LEAF.2, block::OAK_LEAVES);
            let mut sys = LeafDecaySystem::new();
            sys.on_mill_log_felled(3, 69, 3, MILL_A, &world);
            assert!(sys.check_queue.contains(&LEAF), "queued legitimately (plot made later: {plot_made})");
            sys.tick(&mut world);
            assert!(sys.decay_set.contains(&LEAF), "and scheduled to decay");
            if plot_made {
                world.plots.push(crate::plot::PlotData::from_marker(crate::plot::PlotOwner::Npub("npub1other".into()), LEAF.0, 64, LEAF.2));
            }
            run_out(&mut sys, &mut world);
            let expect = if plot_made { block::OAK_LEAVES } else { block::AIR };
            assert_eq!(world.get_block(LEAF.0, LEAF.1, LEAF.2), expect, "a Plot made after scheduling: {plot_made}");
        }
    }
}
