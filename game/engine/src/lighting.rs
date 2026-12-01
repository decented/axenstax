//! Spec 30 — voxel lighting via BFS flood-fill.
//!
//! Two channels: **block-light** (torches / campfires / lava / future
//! glowstone) and **sky-light** (open sky tracking down through air).
//! Each is a 4-bit per-voxel value packed into `Chunk.light`. The
//! renderer reads these per-vertex; mob-spawn + crop growth gate on
//! `World::effective_light_at`.
//!
//! ## Algorithm
//!
//! Standard Minecraft-style BFS. The propagate path enqueues
//! `(pos, level)` from sources, then for each cardinal neighbour
//! computes `new = level - 1 - absorption` and, if greater than the
//! neighbour's current light, writes + enqueues. Opaque blocks have
//! absorption 15 so they never propagate light.
//!
//! Removal is a two-step **darken-then-refill**: BFS from the removed
//! source darkening everything that was lit *by* it (lower-or-equal
//! to its old contribution), collecting boundary positions of
//! remaining lit cells along the way; then re-propagate from those
//! boundary positions to fill in any cells that had alternative paths.
//! A surviving emitter the darkening passed over (dimmer than the removed
//! source) is reseeded at its own emission first, so it never stays dark.

use crate::block::{BlockId, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::world::World;
use std::collections::VecDeque;

/// Maximum light level (4-bit storage). No consumer references this named
/// constant — the `0x0F` mask is used directly wherever light is packed/read.
#[allow(dead_code)]
pub const MAX_LIGHT: u8 = 15;

/// Run the full initial light pass (sky-light then block-light) for
/// the chunk-column at `(cx, cz)`. Convenience wrapper around the two
/// initial passes — used by `chunk_stream` and `server` after
/// `world.generate_column` so chunks arrive at the renderer with the
/// right light values from the very first frame.
pub fn run_initial_pass_for_column(
    world: &mut World,
    cx: i32,
    cz: i32,
    registry: &BlockRegistry,
) {
    // Up to the column's highest section, never below the old 96-block roof
    // (`World::light_top`): a v2 column is lit exactly as before the ceiling
    // was raised, and the absent sections above read as open sky without
    // being conjured.
    let y_range = (0, world.light_top(cx, cz));
    initial_sky_light_for_column(world, cx, cz, y_range, registry);
    initial_block_light_for_column(world, cx, cz, y_range, registry);
}

const NEIGHBOURS: [(i32, i32, i32); 6] = [
    (1, 0, 0), (-1, 0, 0),
    (0, 1, 0), (0, -1, 0),
    (0, 0, 1), (0, 0, -1),
];

/// Spec 30 — propagate block-light from a set of source positions.
/// Each source is read for its `light_emission` from the registry; if
/// > current value at that cell, the cell's block-light is set and
/// > the BFS enqueues. Idempotent — running twice with no changes is
/// > a no-op.
pub fn propagate_block_light_from(
    world: &mut World,
    sources: impl IntoIterator<Item = (i32, i32, i32)>,
    registry: &BlockRegistry,
) {
    let mut queue: VecDeque<((i32, i32, i32), u8)> = VecDeque::new();
    for pos in sources {
        let block = world.get_block(pos.0, pos.1, pos.2);
        let emission = registry.light_emission(block);
        if emission == 0 {
            continue;
        }
        if world.block_light_at(pos.0, pos.1, pos.2) < emission {
            world.set_block_light_at(pos.0, pos.1, pos.2, emission);
            queue.push_back((pos, emission));
        }
    }
    bfs_propagate(world, &mut queue, registry, /* block_light */ true);
}

/// Spec 30 — remove block-light at a position whose source has gone
/// dark (torch broken). `prev_emission` is what the block was
/// emitting before the break. Walks the affected neighbourhood,
/// darkens cells that were lit by this source (and not by anything
/// stronger nearby), then re-propagates from any remaining lit
/// boundary cells to fill in.
pub fn remove_block_light_at(
    world: &mut World,
    pos: (i32, i32, i32),
    prev_emission: u8,
    registry: &BlockRegistry,
) {
    if prev_emission == 0 {
        return;
    }
    // Darken phase: queue (pos, level_we_had). For each neighbour with
    // light <= level - 1, also darken it; if a neighbour is brighter,
    // it's a refill candidate.
    let mut darken: VecDeque<((i32, i32, i32), u8)> = VecDeque::new();
    let mut refill: Vec<(i32, i32, i32)> = Vec::new();
    // Review 3 item 8 — a surviving emitter the darkening passes over (a torch
    // at 14 beside the lantern at 15 that went) was darkened with the rest: it
    // is reseeded at its own emission before the refill, or it stays dark.
    let mut emitters: Vec<(i32, i32, i32)> = Vec::new();
    world.set_block_light_at(pos.0, pos.1, pos.2, 0);
    darken.push_back((pos, prev_emission));
    while let Some(((x, y, z), level)) = darken.pop_front() {
        for &(dx, dy, dz) in &NEIGHBOURS {
            let np = (x + dx, y + dy, z + dz);
            let nl = world.block_light_at(np.0, np.1, np.2);
            if nl == 0 {
                continue;
            }
            // If the neighbour's light is consistent with being lit by
            // us (i.e. lower than our level), darken it; else it has
            // an independent light path — mark for refill.
            if nl != 0 && nl < level {
                world.set_block_light_at(np.0, np.1, np.2, 0);
                darken.push_back((np, nl));
                if registry.light_emission(world.get_block(np.0, np.1, np.2)) > 0 {
                    emitters.push(np);
                }
            } else {
                refill.push(np);
            }
        }
    }
    // Refill phase: the surviving emitters at their own emission, then the
    // boundary positions still lit.
    let mut queue: VecDeque<((i32, i32, i32), u8)> = VecDeque::new();
    for e in emitters {
        let emission = registry.light_emission(world.get_block(e.0, e.1, e.2));
        if world.block_light_at(e.0, e.1, e.2) < emission {
            world.set_block_light_at(e.0, e.1, e.2, emission);
            queue.push_back((e, emission));
        }
    }
    for r in refill {
        let level = world.block_light_at(r.0, r.1, r.2);
        if level > 0 {
            queue.push_back((r, level));
        }
    }
    bfs_propagate(world, &mut queue, registry, /* block_light */ true);
}

/// Compute the initial sky-light for a column. Top-down per (x, z):
/// air blocks above the highest opaque block get `sky_light = 15`.
/// Below opaque, sky_light = 0 (caves stay dark).
///
/// `y_range` is the inclusive (min_y, max_y) span to process. Outside
/// this span the function leaves cells untouched.
pub fn initial_sky_light_for_column(
    world: &mut World,
    cx: i32,
    cz: i32,
    y_range: (i32, i32),
    registry: &BlockRegistry,
) {
    let (min_y, max_y) = y_range;
    let cs = CHUNK_SIZE as i32;
    let world_x_min = cx * cs;
    let world_z_min = cz * cs;
    // Per-column top-down pass — quick "open sky" seed.
    let mut seeds: Vec<(i32, i32, i32)> = Vec::new();
    for lz in 0..cs {
        for lx in 0..cs {
            let wx = world_x_min + lx;
            let wz = world_z_min + lz;
            let mut sky_blocked = false;
            for y in (min_y..=max_y).rev() {
                let b = world.get_block(wx, y, wz);
                if sky_blocked {
                    // Above the old 96-block roof a section may have been
                    // conjured as open sky (`World::conjured_chunk`): what lies
                    // under the column's first opaque block there is dark
                    // until the spread below reaches it. Below the old roof
                    // nothing is conjured lit, so a v2 column pays nothing.
                    if y > crate::world::V2_WORLD_TOP && world.sky_light_at(wx, y, wz) != 0 {
                        world.set_sky_light_at(wx, y, wz, 0);
                    }
                    continue;
                }
                // Above (or in) the highest opaque block.
                if registry.light_absorption(b) >= 15 {
                    sky_blocked = true;
                    // The opaque block itself absorbs sky; below
                    // stays dark until BFS spreads sideways from
                    // a still-open column.
                    continue;
                }
                world.set_sky_light_at(wx, y, wz, 15);
                seeds.push((wx, y, wz));
            }
        }
    }
    seed_across_borders_above_old_roof(world, cx, cz, y_range, registry, &mut seeds);
    // BFS spread sideways so open sky reaches under overhangs.
    let mut queue: VecDeque<((i32, i32, i32), u8)> = VecDeque::new();
    for s in seeds {
        queue.push_back((s, 15));
    }
    bfs_propagate(world, &mut queue, registry, /* block_light */ false);
}

/// Terrain v3 (2026-10-24): open sky reaching sideways across a column border
/// above the old 96-block roof. A section that is absent reads as open sky
/// (`sky_light_at` = 15) but is never a BFS source, so without this an
/// overhang or cliff ledge above y 95 that opens onto a lower neighbour (whose
/// sections stop below it) stayed dark, as did one facing a neighbour's open
/// sky that was lit before it. For every border cell pair above
/// [`crate::world::V2_WORLD_TOP`], up to the higher of the two columns' light
/// tops, this seeds at 15:
/// - the neighbour's cell when its section is absent or it holds full sky, and
/// - our own cell when our section is absent and the neighbour's is present
///   (so the order the two columns are lit in does not matter).
///
/// Only a *generated* neighbour (it holds its bedrock section) counts: an
/// ungenerated one may turn out solid there. Nothing at or below y 95 is
/// touched, so a v2 column is lit exactly as before.
fn seed_across_borders_above_old_roof(
    world: &World,
    cx: i32,
    cz: i32,
    (min_y, max_y): (i32, i32),
    registry: &BlockRegistry,
    seeds: &mut Vec<(i32, i32, i32)>,
) {
    let cs = CHUNK_SIZE as i32;
    let lo = (crate::world::V2_WORLD_TOP + 1).max(min_y);
    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let (ncx, ncz) = (cx + dx, cz + dz);
        if !world.has_chunk(ncx, 0, ncz) || world.is_evicted_at(ncx * cs, ncz * cs) {
            continue;
        }
        let hi = max_y.max(world.light_top(ncx, ncz));
        if hi < lo {
            continue;
        }
        for k in 0..cs {
            // Our border cell and the neighbour's cell across the border.
            let (ox, oz, nx, nz) = match (dx, dz) {
                (-1, _) => (cx * cs, cz * cs + k, cx * cs - 1, cz * cs + k),
                (1, _) => (cx * cs + cs - 1, cz * cs + k, cx * cs + cs, cz * cs + k),
                (_, -1) => (cx * cs + k, cz * cs, cx * cs + k, cz * cs - 1),
                _ => (cx * cs + k, cz * cs + cs - 1, cx * cs + k, cz * cs + cs),
            };
            for y in lo..=hi {
                let cy = y.div_euclid(cs);
                let ours = world.has_chunk(cx, cy, cz);
                let theirs = world.has_chunk(ncx, cy, ncz);
                if !theirs {
                    if ours {
                        seeds.push((nx, y, nz));
                    }
                } else if !ours {
                    seeds.push((ox, y, oz));
                } else if y <= max_y
                    && world.sky_light_at(nx, y, nz) == 15
                    && registry.light_absorption(world.get_block(nx, y, nz)) < 15
                {
                    seeds.push((nx, y, nz));
                }
            }
        }
    }
}

/// Compute initial block-light for a column. Walks every voxel in
/// the chunk-column span, enqueues emitters, BFS-propagates.
pub fn initial_block_light_for_column(
    world: &mut World,
    cx: i32,
    cz: i32,
    y_range: (i32, i32),
    registry: &BlockRegistry,
) {
    let (min_y, max_y) = y_range;
    let cs = CHUNK_SIZE as i32;
    let world_x_min = cx * cs;
    let world_z_min = cz * cs;
    let mut sources: Vec<(i32, i32, i32)> = Vec::new();
    // An absent section holds no emitter: only the present ones are read.
    let spans: Vec<(i32, i32)> = (min_y.div_euclid(cs)..=max_y.div_euclid(cs))
        .filter(|&cy| world.has_chunk(cx, cy, cz))
        .map(|cy| ((cy * cs).max(min_y), (cy * cs + cs - 1).min(max_y)))
        .collect();
    for lz in 0..cs {
        for lx in 0..cs {
            let wx = world_x_min + lx;
            let wz = world_z_min + lz;
            for y in spans.iter().flat_map(|&(lo, hi)| lo..=hi) {
                let b = world.get_block(wx, y, wz);
                if registry.light_emission(b) > 0 {
                    sources.push((wx, y, wz));
                }
            }
        }
    }
    propagate_block_light_from(world, sources, registry);
}

/// One cell a runtime writer changed: `((x, y, z), the block it held, the
/// block it holds now)`.
pub type CellChange = ((i32, i32, i32), BlockId, BlockId);

/// Light a stamp of many cells at once (a structure written with raw
/// `World::set_block`, which relights nothing). One pass over the stamp, not one
/// per cell: `update_for_block_change` re-runs the whole column's sky pass for
/// every cell whose opacity flips, and re-runs only the placed block's own
/// column, so light left in a neighbour column before a roof went on would
/// spread back in. Here the old emitters go out first, then every column the
/// stamp touches has its sky light cleared (all of them before any reseeds, so
/// none reseeds from another's stale cells) and is reseeded, then the new
/// emitters spread.
pub fn relight_stamped(world: &mut World, registry: &BlockRegistry, changes: &[CellChange]) {
    if changes.is_empty() {
        return;
    }
    for &(pos, prev, _) in changes {
        let emission = registry.light_emission(prev);
        if emission > 0 {
            remove_block_light_at(world, pos, emission, registry);
        }
    }
    let cs = CHUNK_SIZE as i32;
    let mut columns: Vec<(i32, i32)> = changes
        .iter()
        .map(|&((x, _, z), _, _)| (x.div_euclid(cs), z.div_euclid(cs)))
        .collect();
    columns.sort_unstable();
    columns.dedup();
    let tops: Vec<i32> = columns.iter().map(|&(cx, cz)| world.light_top(cx, cz)).collect();
    for (&(cx, cz), &top) in columns.iter().zip(&tops) {
        for lz in 0..cs {
            for lx in 0..cs {
                for y in 0..=top {
                    world.set_sky_light_at(cx * cs + lx, y, cz * cs + lz, 0);
                }
            }
        }
    }
    for (&(cx, cz), &top) in columns.iter().zip(&tops) {
        initial_sky_light_for_column(world, cx, cz, (0, top), registry);
    }
    let emitters: Vec<(i32, i32, i32)> = changes
        .iter()
        .filter(|&&(_, _, now)| registry.light_emission(now) > 0)
        .map(|&(pos, _, _)| pos)
        .collect();
    propagate_block_light_from(world, emitters, registry);
}

/// Spec 30 Phase F — apply lighting updates for a block place/break.
/// Call after the world's block state has been mutated (`World::set_block`
/// leaves the cell's light as it was). Handles, in this order:
///   * block-light removal if `prev_block` was an emitter,
///   * block-light through the cell when its absorption changed (playtest
///     2026-12-01): a cell that now lets more light through takes the light of
///     its six neighbours (a stone broken beside a torch); one that lets less
///     through is darkened and refilled, so light no longer leaks past a new
///     wall,
///   * block-light propagation if `new_block` is an emitter,
///   * sky-light re-pass for the column if the block's opacity flipped.
pub fn update_for_block_change(
    world: &mut World,
    pos: (i32, i32, i32),
    prev_block: BlockId,
    new_block: BlockId,
    registry: &BlockRegistry,
) {
    let old_level = world.block_light_at(pos.0, pos.1, pos.2);
    // Block-light: remove old emitter if any.
    let prev_emission = registry.light_emission(prev_block);
    if prev_emission > 0 {
        remove_block_light_at(world, pos, prev_emission, registry);
    }
    // Block-light through the cell itself.
    let prev_absorption = registry.light_absorption(prev_block);
    let new_absorption = registry.light_absorption(new_block);
    if new_absorption < prev_absorption {
        // Opened: the neighbours' light flows in and on, across chunk borders
        // (the BFS is in world cells).
        let mut queue: VecDeque<((i32, i32, i32), u8)> = VecDeque::new();
        for &(dx, dy, dz) in &NEIGHBOURS {
            let n = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            let level = world.block_light_at(n.0, n.1, n.2);
            if level > 1 {
                queue.push_back((n, level));
            }
        }
        bfs_propagate(world, &mut queue, registry, /* block_light */ true);
    } else if new_absorption > prev_absorption && prev_emission == 0 && old_level > 0 {
        // Closed: what reached the far side through this cell goes dark, and
        // any other path refills it.
        remove_block_light_at(world, pos, old_level, registry);
    }
    // Block-light: add new emitter if any.
    let new_emission = registry.light_emission(new_block);
    if new_emission > 0 {
        propagate_block_light_from(world, [pos], registry);
    }
    // Sky-light: if opacity flipped, re-run the column's sky pass.
    // Localised propagation would be faster but the column-wide
    // recompute is simple and correct; profile-driven optimisation
    // can land later.
    let prev_opaque = registry.light_absorption(prev_block) >= 15;
    let new_opaque = registry.light_absorption(new_block) >= 15;
    if prev_opaque != new_opaque {
        let cx = pos.0.div_euclid(CHUNK_SIZE as i32);
        let cz = pos.2.div_euclid(CHUNK_SIZE as i32);
        let max_y = world.light_top(cx, cz);
        // Clear sky-light in the column before re-running the seed pass
        // so the recompute doesn't see stale 15s above a newly-placed
        // opaque block.
        let cs = CHUNK_SIZE as i32;
        for lz in 0..cs {
            for lx in 0..cs {
                let wx = cx * cs + lx;
                let wz = cz * cs + lz;
                for y in 0..=max_y {
                    world.set_sky_light_at(wx, y, wz, 0);
                }
            }
        }
        initial_sky_light_for_column(world, cx, cz, (0, max_y), registry);
    }
}

/// pt1124 review 12 — relight a cell that a change from elsewhere rewrote (a
/// joined client's received `BlockChange`, a joiner's edit on a lent world)
/// when the old or the new block gives light: a torch another player broke, or
/// one the server dropped, takes its light with it there too. Playtest
/// 2026-12-01: also when the cell lets more or less light through than before
/// (a stone another player broke beside a torch). Returns whether it relit, so
/// the caller remeshes the sections the light reaches.
pub fn relight_received_change(
    world: &mut World,
    pos: (i32, i32, i32),
    old_block: BlockId,
    new_block: BlockId,
    registry: &BlockRegistry,
) -> bool {
    let emits = registry.light_emission(old_block) > 0 || registry.light_emission(new_block) > 0;
    let (old_abs, new_abs) = (registry.light_absorption(old_block), registry.light_absorption(new_block));
    // An opacity flip re-runs the sky pass, as a local edit does. A smaller
    // change (water coming or going: absorption 1 against air's 0) relights
    // only where block light is: flowing water in the dark is not redrawn.
    let opacity_flipped = (old_abs >= 15) != (new_abs >= 15);
    let lit_here = || {
        std::iter::once(&(0, 0, 0))
            .chain(NEIGHBOURS.iter())
            .any(|&(dx, dy, dz)| world.block_light_at(pos.0 + dx, pos.1 + dy, pos.2 + dz) > 0)
    };
    if old_block == new_block || !(emits || opacity_flipped || (old_abs != new_abs && lit_here())) {
        return false;
    }
    update_for_block_change(world, pos, old_block, new_block, registry);
    true
}

/// Shared BFS step. `is_block_light` selects between block-light and
/// sky-light accessors.
fn bfs_propagate(
    world: &mut World,
    queue: &mut VecDeque<((i32, i32, i32), u8)>,
    registry: &BlockRegistry,
    is_block_light: bool,
) {
    while let Some(((x, y, z), level)) = queue.pop_front() {
        if level <= 1 {
            continue;
        }
        for &(dx, dy, dz) in &NEIGHBOURS {
            let np = (x + dx, y + dy, z + dz);
            // Spec 02 §7.5 — an evicted column is a barrier: its light writes
            // are dropped and its light reads 0, so entering it would re-queue
            // the same cells forever. Restore runs the column's own light pass.
            if world.is_evicted_at(np.0, np.2) {
                continue;
            }
            let block = world.get_block(np.0, np.1, np.2);
            let absorption = registry.light_absorption(block);
            if absorption >= 15 {
                // Opaque block — light doesn't enter (its own face
                // brightness is read from this same value, which stays
                // 0 unless the block IS the emitter).
                continue;
            }
            let new_level = level.saturating_sub(1).saturating_sub(absorption);
            if new_level == 0 {
                continue;
            }
            let current = if is_block_light {
                world.block_light_at(np.0, np.1, np.2)
            } else {
                world.sky_light_at(np.0, np.1, np.2)
            };
            if new_level > current {
                if is_block_light {
                    world.set_block_light_at(np.0, np.1, np.2, new_level);
                } else {
                    world.set_sky_light_at(np.0, np.1, np.2, new_level);
                }
                queue.push_back((np, new_level));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{self, BlockRegistry};
    use crate::world::World;

    fn fresh() -> (World, BlockRegistry) {
        let mut w = World::new();
        // Allocate chunk (0,0,0) so set_block_light_at doesn't need to
        // create one indirectly.
        w.set_block(0, 0, 0, block::AIR);
        let r = BlockRegistry::new();
        (w, r)
    }

    /// Spec 02 §7.5 — light writes into an evicted column are dropped and its
    /// light reads as 0, so a BFS that entered it saw every cell as still dark
    /// and re-queued its neighbours without end (exponential: an 8 GiB
    /// allocation when the dedicated server restored a column beside a still-
    /// evicted one holding lava, Phase B1). An evicted column is a light
    /// barrier, as it is for the fluid and fire sims; restore relights it.
    #[test]
    fn block_light_stops_at_an_evicted_column() {
        let r = BlockRegistry::new();
        let mut w = World::new();
        // Column (1, 0) holds an edit, so it is kept (evicted), not dropped.
        w.set_block(20, 40, 8, block::STONE);
        assert!(w.evict_column(1, 0));
        // A lava source on column (0, 0)'s border with it.
        w.set_block(15, 40, 8, block::LAVA);
        propagate_block_light_from(&mut w, [(15, 40, 8)], &r);
        assert_eq!(w.block_light_at(15, 40, 8), 15);
        assert_eq!(w.block_light_at(14, 40, 8), 14, "spreads inside the live column");
        assert!(!w.has_chunk(1, 2, 0), "never enters the evicted column");
        assert!(w.restore_column(1, 0), "the evicted column is intact");
        assert_eq!(w.get_block(20, 40, 8), block::STONE);
    }

    #[test]
    fn light_emission_table_known_values() {
        let r = BlockRegistry::new();
        assert_eq!(r.light_emission(block::TORCH), 14);
        assert_eq!(r.light_emission(block::CAMPFIRE), 14);
        assert_eq!(r.light_emission(block::FURNACE_LIT), 13);
        // P10 — lava is the brightest natural emitter (Minecraft 15).
        assert_eq!(r.light_emission(block::LAVA), 15);
        assert_eq!(r.light_emission(block::STONE), 0);
        assert_eq!(r.light_emission(block::AIR), 0);
        // Spec 48 (Electricity) — a lit Electric Lamp is a primary light source;
        // a running Steam Generator gives a warm combustion glow. Unlit variants
        // emit nothing.
        assert_eq!(r.light_emission(block::ELECTRIC_LAMP_LIT), 14);
        assert_eq!(r.light_emission(block::ELECTRIC_LAMP), 0);
        assert_eq!(r.light_emission(block::STEAM_GENERATOR_LIT), 11);
        assert_eq!(r.light_emission(block::STEAM_GENERATOR), 0);
    }

    #[test]
    fn light_absorption_air_is_zero_opaque_is_max() {
        let r = BlockRegistry::new();
        assert_eq!(r.light_absorption(block::AIR), 0);
        assert_eq!(r.light_absorption(block::STONE), 15);
        // Glass is solid + transparent — should not block light.
        assert_eq!(r.light_absorption(block::GLASS), 0);
    }

    /// pt1124 review 12 — a received change that takes a torch away (another player's
    /// break, a server's support drop) takes its light on the receiving world too; a
    /// change between two blocks that give no light relights nothing.
    #[test]
    fn a_received_change_relights_only_when_an_emitter_comes_or_goes() {
        let (mut w, r) = fresh();
        w.set_block(5, 5, 5, block::TORCH);
        propagate_block_light_from(&mut w, [(5, 5, 5)], &r);
        assert_eq!(w.block_light_at(6, 5, 5), 13);
        let air = crate::protocol::BlockChange { x: 5, y: 5, z: 5, new_block: block::AIR, meta: 0 };
        assert!(w.apply_remote_block_change(&air));
        assert_eq!(w.block_light_at(6, 5, 5), 13, "the block alone leaves the light behind");
        assert!(relight_received_change(&mut w, (5, 5, 5), block::TORCH, block::AIR, &r));
        assert_eq!(w.block_light_at(6, 5, 5), 0, "relit: no light where the torch was");
        // Playtest 2026-12-01: a received change that opens or closes a cell
        // relights too (the light beside it flows in, or is cut off).
        assert!(!relight_received_change(&mut w, (9, 5, 5), block::STONE, block::COBBLESTONE, &r), "opaque for opaque: nothing to relight");
        w.set_block(9, 5, 5, block::STONE);
        assert!(relight_received_change(&mut w, (9, 5, 5), block::AIR, block::STONE, &r), "a cell closed relights");
        // Water flowing into a dark cell has nothing to relight (no redraw).
        w.set_block(30, 5, 5, block::WATER);
        assert!(!relight_received_change(&mut w, (30, 5, 5), block::AIR, block::WATER, &r), "dark water: no relight");
        // And a received torch lights.
        w.set_block(5, 5, 5, block::TORCH); // the change lands first, as the callers do
        assert!(relight_received_change(&mut w, (5, 5, 5), block::AIR, block::TORCH, &r));
        assert!(w.block_light_at(6, 5, 5) > 0);
    }

    #[test]
    fn propagate_torch_lights_neighbours_with_decay() {
        let (mut w, r) = fresh();
        w.set_block(5, 5, 5, block::TORCH);
        propagate_block_light_from(&mut w, [(5, 5, 5)], &r);
        // Torch itself: emission = 14.
        assert_eq!(w.block_light_at(5, 5, 5), 14);
        // Adjacent: 13. Two away: 12. Etc.
        assert_eq!(w.block_light_at(6, 5, 5), 13);
        assert_eq!(w.block_light_at(7, 5, 5), 12);
        // Diagonal — BFS only goes cardinal, but distance-2 via two
        // cardinal hops = 12 (one hop horizontal + one vertical).
        assert_eq!(w.block_light_at(6, 6, 5), 12);
        // 14 blocks away: light should have decayed to 0.
        assert_eq!(w.block_light_at(5 + 14, 5, 5), 0);
        // 13 blocks away: light should be 1 (14 - 13).
        assert_eq!(w.block_light_at(5 + 13, 5, 5), 1);
    }

    #[test]
    fn a_placed_lantern_lights_at_15_standing_or_hanging_and_a_torch_stays_14() {
        // Off-hand slice 4 — the placed lantern's light is level 15, and its meta (the
        // hanging bit) changes nothing about it: one more than a torch.
        for hanging in [false, true] {
            let (mut w, r) = fresh();
            w.set_block(5, 5, 5, block::LANTERN);
            w.set_meta((5, 5, 5), crate::lantern::placement_meta(if hanging { [0, -1, 0] } else { [0, 1, 0] }));
            propagate_block_light_from(&mut w, [(5, 5, 5)], &r);
            assert_eq!(w.block_light_at(5, 5, 5), 15, "hanging {hanging}");
            assert_eq!(w.block_light_at(6, 5, 5), 14);
            assert_eq!(w.block_light_at(5 + 14, 5, 5), 1);
            assert_eq!(w.block_light_at(5 + 15, 5, 5), 0);
        }
        let (mut w, r) = fresh();
        w.set_block(5, 5, 5, block::TORCH);
        propagate_block_light_from(&mut w, [(5, 5, 5)], &r);
        assert_eq!(w.block_light_at(5, 5, 5), 14, "a torch is still 14");
    }

    #[test]
    fn opaque_block_blocks_propagation_into_itself() {
        // A torch surrounded on all 6 cardinal faces by stone has the
        // torch cell lit (it's the emitter) but every neighbour stays
        // at 0 — opaque blocks have absorption 15 and BFS refuses to
        // enter them. This is the fundamental "light doesn't pass
        // through walls" invariant.
        let (mut w, r) = fresh();
        let (tx, ty, tz) = (5, 5, 5);
        for &(dx, dy, dz) in &NEIGHBOURS {
            w.set_block(tx + dx, ty + dy, tz + dz, block::STONE);
        }
        w.set_block(tx, ty, tz, block::TORCH);
        propagate_block_light_from(&mut w, [(tx, ty, tz)], &r);
        // Torch lit.
        assert_eq!(w.block_light_at(tx, ty, tz), 14);
        // Every surrounding opaque block is 0 — light didn't enter.
        for &(dx, dy, dz) in &NEIGHBOURS {
            let nl = w.block_light_at(tx + dx, ty + dy, tz + dz);
            assert_eq!(nl, 0, "opaque neighbour at +{dx},{dy},{dz} should be 0; got {nl}");
        }
    }

    #[test]
    fn remove_block_light_after_breaking_source_darkens_neighbourhood() {
        let (mut w, r) = fresh();
        w.set_block(5, 5, 5, block::TORCH);
        propagate_block_light_from(&mut w, [(5, 5, 5)], &r);
        assert_eq!(w.block_light_at(6, 5, 5), 13);
        // Break the torch.
        w.set_block(5, 5, 5, block::AIR);
        remove_block_light_at(&mut w, (5, 5, 5), 14, &r);
        assert_eq!(w.block_light_at(5, 5, 5), 0);
        assert_eq!(w.block_light_at(6, 5, 5), 0);
        assert_eq!(w.block_light_at(7, 5, 5), 0);
    }

    #[test]
    fn remove_block_light_with_alternative_source_partial_refill() {
        // Two torches close together — break one; some cells should
        // remain lit (covered by the surviving torch).
        let (mut w, r) = fresh();
        w.set_block(5, 5, 5, block::TORCH);
        w.set_block(5, 5, 10, block::TORCH);
        propagate_block_light_from(&mut w, [(5, 5, 5), (5, 5, 10)], &r);
        // Middle cell between the two torches, both contribute.
        let mid_before = w.block_light_at(5, 5, 7);
        assert!(mid_before > 0);
        // Break the first torch.
        w.set_block(5, 5, 5, block::AIR);
        remove_block_light_at(&mut w, (5, 5, 5), 14, &r);
        // Middle cell still lit by the second torch.
        let mid_after = w.block_light_at(5, 5, 7);
        assert!(mid_after > 0, "middle cell should retain light from torch 2");
        // Second torch itself still at 14.
        assert_eq!(w.block_light_at(5, 5, 10), 14);
    }

    /// Review 3 item 8 — a level-15 lantern beside a level-14 torch in the dark:
    /// remove the lantern and the torch is still 14, and every cell matches a
    /// fresh relight of the torch alone.
    #[test]
    fn removing_a_brighter_emitter_keeps_the_torch_beside_it_lit() {
        let (mut w, r) = fresh();
        w.set_block(7, 7, 7, block::LANTERN);
        w.set_block(8, 7, 7, block::TORCH);
        propagate_block_light_from(&mut w, [(7, 7, 7), (8, 7, 7)], &r);
        assert_eq!(w.block_light_at(7, 7, 7), 15);
        assert_eq!(w.block_light_at(8, 7, 7), 14);
        w.set_block(7, 7, 7, block::AIR);
        remove_block_light_at(&mut w, (7, 7, 7), 15, &r);
        assert_eq!(w.block_light_at(8, 7, 7), 14, "the surviving torch is lit");
        let (mut fresh_w, _) = fresh();
        fresh_w.set_block(8, 7, 7, block::TORCH);
        propagate_block_light_from(&mut fresh_w, [(8, 7, 7)], &r);
        for x in 0..16 {
            for y in 0..16 {
                for z in 0..16 {
                    assert_eq!(w.block_light_at(x, y, z), fresh_w.block_light_at(x, y, z), "({x}, {y}, {z})");
                }
            }
        }
    }

    #[test]
    fn initial_sky_light_for_column_lights_open_sky() {
        // Empty column — all sky-light should be 15 everywhere.
        let (mut w, r) = fresh();
        initial_sky_light_for_column(&mut w, 0, 0, (0, 15), &r);
        for y in 0..=15 {
            assert_eq!(w.sky_light_at(0, y, 0), 15, "y={y} should be open sky");
            assert_eq!(w.sky_light_at(8, y, 8), 15);
        }
    }

    #[test]
    fn initial_sky_light_for_column_blocks_under_opaque() {
        // Column with a stone slab at y=10. Above stays 15, at slab = 0.
        let (mut w, r) = fresh();
        w.set_block(5, 10, 5, block::STONE);
        initial_sky_light_for_column(&mut w, 0, 0, (0, 15), &r);
        assert_eq!(w.sky_light_at(5, 11, 5), 15, "above the slab is open sky");
        assert_eq!(w.sky_light_at(5, 10, 5), 0, "slab itself is opaque");
        // Below the slab: BFS may have spread from neighbours (within
        // chunk bounds). The cell directly below at (5,9,5) should be
        // <= 14 (BFS one step from the open neighbour above the slab).
        let below = w.sky_light_at(5, 9, 5);
        assert!(below <= 14, "below opaque, sky-light should be <15; got {below}");
    }

    #[test]
    fn effective_light_uses_block_or_sky_minus_4() {
        let (mut w, _r) = fresh();
        w.set_block_light_at(0, 5, 0, 10);
        w.set_sky_light_at(0, 5, 0, 15);
        // max(10, 15-4) = max(10, 11) = 11.
        assert_eq!(w.effective_light_at(0, 5, 0), 11);
        // Block-light wins if sky is low.
        w.set_sky_light_at(0, 5, 0, 4);
        assert_eq!(w.effective_light_at(0, 5, 0), 10);
        // Both low — total darkness.
        w.set_block_light_at(0, 5, 0, 0);
        w.set_sky_light_at(0, 5, 0, 4);
        assert_eq!(w.effective_light_at(0, 5, 0), 0);
    }

    /// Playtest 2026-12-01: breaking a plain block beside a torch left the cell
    /// it opened dark (block light was touched only when an emitter came or
    /// went). The second case breaks across a chunk border (x 15 | 16).
    #[test]
    fn breaking_a_block_beside_a_torch_lets_its_light_in() {
        for x in [5, 15] {
            let (mut w, r) = fresh();
            w.set_block(x, 5, 5, block::TORCH);
            w.set_block(x + 1, 5, 5, block::STONE);
            propagate_block_light_from(&mut w, [(x, 5, 5)], &r);
            assert_eq!(w.block_light_at(x + 1, 5, 5), 0, "precondition: the stone holds no light");
            w.set_block(x + 1, 5, 5, block::AIR);
            update_for_block_change(&mut w, (x + 1, 5, 5), block::STONE, block::AIR, &r);
            assert_eq!(w.block_light_at(x + 1, 5, 5), 13, "torch at x {x}: the opened cell is lit");
            assert_eq!(w.block_light_at(x + 2, 5, 5), 12, "torch at x {x}: and the light goes on through it");
        }
    }

    /// The mirror: a stone placed in a lit 1x1 tunnel cuts the light off behind
    /// it (it leaked through the new wall before). Also across a chunk border.
    #[test]
    fn placing_stone_in_a_lit_corridor_darkens_the_far_side() {
        for t in [3, 14] {
            let (mut w, r) = fresh();
            for x in t - 1..=t + 10 {
                for (dy, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    w.set_block(x, 5 + dy, 5 + dz, block::STONE);
                }
            }
            w.set_block(t - 1, 5, 5, block::STONE);
            w.set_block(t, 5, 5, block::TORCH);
            propagate_block_light_from(&mut w, [(t, 5, 5)], &r);
            assert_eq!(w.block_light_at(t + 3, 5, 5), 11, "precondition: the tunnel is lit");
            w.set_block(t + 1, 5, 5, block::STONE);
            update_for_block_change(&mut w, (t + 1, 5, 5), block::AIR, block::STONE, &r);
            assert_eq!(w.block_light_at(t + 1, 5, 5), 0, "torch at x {t}: the new stone holds no light");
            for x in t + 2..=t + 6 {
                assert_eq!(w.block_light_at(x, 5, 5), 0, "torch at x {t}: light leaked past the new wall to x {x}");
            }
            assert_eq!(w.block_light_at(t, 5, 5), 14, "the torch itself stays lit");
        }
    }
}
