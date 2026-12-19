//! Laying an arena's pad (`ArenaSetup::pad`, data in `scenario::ArenaPad`):
//! level ground inside real scenery, whatever the terrain under the spawn.
//!
//! The floor sits at the cell under the spawn's feet (`origin.y - 1`). Inside
//! the footprint every column gets the floor block there, its gap below filled
//! down to the first solid natural cell (at most `MAX_PAD_FILL_DEPTH`), and
//! open air above for `clear` cells (and higher where the ground itself stood
//! higher, so nothing is left hanging over the pad). A column whose own ground was already at
//! the floor keeps the grass tufts and flowers on it. Round the footprint a
//! ring `blend` cells wide is graded: a column `d` cells out is cut down to
//! `floor + d` or built up to `floor - d`, so the pad meets the land in a 1:1
//! slope, not a wall or a ledge. A ring column whose top is water is left
//! alone (a pad on a shore keeps its shore).

use crate::block::{self, BlockId, BlockRegistry};
use crate::lighting::CellChange;
use crate::scenario::{ArenaPad, MAX_PAD_FILL_DEPTH};
use crate::water::WaterSystem;
use crate::world::World;

/// The highest cell a blend cut reaches above the floor.
const BLEND_CUT_REACH: i32 = 48;

/// Write `id` at `pos` when it differs, recording the change.
fn put(world: &mut World, water: &mut WaterSystem, changes: &mut Vec<CellChange>, pos: (i32, i32, i32), id: BlockId) {
    let old = world.get_block(pos.0, pos.1, pos.2);
    if old == id {
        return;
    }
    if block::is_fluid(old) {
        water.remove_source(pos.0, pos.1, pos.2);
    }
    world.set_block(pos.0, pos.1, pos.2, id);
    world.set_placed(pos.0, pos.1, pos.2, false);
    changes.push((pos, old, id));
}

/// Ground a pad can stand on: solid, and not a tree's log or leaves.
fn is_ground(registry: &BlockRegistry, id: BlockId) -> bool {
    id != block::AIR
        && !block::is_fluid(id)
        && registry.is_solid(id)
        && !block::is_any_leaves(id)
        && !block::is_any_log_block(id)
}

/// The top ground cell of a column at or below `from_y` (`None` when there is
/// none within `reach`).
fn ground_top(world: &World, registry: &BlockRegistry, x: i32, z: i32, from_y: i32, reach: i32) -> Option<i32> {
    (from_y - reach..=from_y).rev().find(|&y| is_ground(registry, world.get_block(x, y, z)))
}

/// A small plant a levelled column may keep standing on its floor.
fn is_keepable_plant(registry: &BlockRegistry, id: BlockId) -> bool {
    id != block::AIR
        && !block::is_fluid(id)
        && !registry.is_solid(id)
        && !block::is_any_leaves(id)
        && !block::is_any_log_block(id)
}

/// Whether every chunk column over `lo..=hi` (block x, z, inclusive) holds its
/// generated ground.
fn columns_present(world: &World, lo: (i32, i32), hi: (i32, i32)) -> bool {
    let cs = crate::chunk::CHUNK_SIZE as i32;
    (lo.0.div_euclid(cs)..=hi.0.div_euclid(cs))
        .all(|cx| (lo.1.div_euclid(cs)..=hi.1.div_euclid(cs)).all(|cz| world.column_holds_blocks(cx, cz)))
}

/// Lay `pad` round `origin`. Returns every cell it changed (old and new block),
/// for the caller to relight and re-mesh.
pub(crate) fn lay(
    world: &mut World,
    water: &mut WaterSystem,
    registry: &BlockRegistry,
    origin: (i32, i32, i32),
    pad: &ArenaPad,
) -> Vec<CellChange> {
    let mut changes = Vec::new();
    if !pad.within_limits() {
        log::warn!("arena: pad {:?}..{:?} is over its caps (columns or reach); skipped", pad.from, pad.to);
        return changes;
    }
    // Every column it would write, ring included, must be in the world and
    // generated: a write past the arena would conjure empty chunks there.
    let Some(((x0, z0), (x1, z1))) = pad.world_reach((origin.0, origin.2)) else {
        log::warn!("arena: pad round {origin:?} leaves the world; skipped");
        return changes;
    };
    if origin.1.checked_sub(1).is_none() || !columns_present(world, (x0, z0), (x1, z1)) {
        log::warn!("arena: pad round {origin:?} reaches ground not generated yet; skipped");
        return changes;
    }
    let resolve = |name: &str, fallback: BlockId| {
        crate::commands::builtins::give::resolve_item(name, 1)
            .ok()
            .and_then(|s| s.item.as_block())
            .unwrap_or_else(|| {
                log::warn!("arena: pad block '{name}' is not a block; using {fallback}");
                fallback
            })
    };
    let floor = resolve(&pad.floor, block::GRASS);
    let under = resolve(&pad.under, block::DIRT);
    let (ox, oy, oz) = origin;
    let floor_y = oy - 1;
    let clear = pad.clear_cells();
    let blend = pad.blend_cells();
    let (lo, hi) = pad.bounds();

    // The footprint: open air above, the floor, solid ground below.
    for dz in lo[1]..=hi[1] {
        for dx in lo[0]..=hi[0] {
            let (x, z) = (ox + dx, oz + dz);
            let reach = BLEND_CUT_REACH + MAX_PAD_FILL_DEPTH;
            let natural = ground_top(world, registry, x, z, floor_y + BLEND_CUT_REACH, reach);
            let level = natural == Some(floor_y);
            // Ground that stands higher than `clear` goes too, so nothing is
            // left hanging over the pad.
            let top = natural.map_or(oy + clear - 1, |t| t.max(oy + clear - 1));
            for y in oy..=top {
                let here = world.get_block(x, y, z);
                if y == oy && level && is_keepable_plant(registry, here) {
                    continue;
                }
                put(world, water, &mut changes, (x, y, z), block::AIR);
            }
            put(world, water, &mut changes, (x, floor_y, z), floor);
            for y in (floor_y - MAX_PAD_FILL_DEPTH..floor_y).rev() {
                if is_ground(registry, world.get_block(x, y, z)) {
                    break;
                }
                put(world, water, &mut changes, (x, y, z), under);
            }
        }
    }

    // The ring: grade each column towards the land round the pad.
    for d in 1..=blend {
        for dz in lo[1] - d..=hi[1] + d {
            for dx in lo[0] - d..=hi[0] + d {
                let on_ring = dx == lo[0] - d || dx == hi[0] + d || dz == lo[1] - d || dz == hi[1] + d;
                if !on_ring {
                    continue;
                }
                let (x, z) = (ox + dx, oz + dz);
                let reach = BLEND_CUT_REACH + MAX_PAD_FILL_DEPTH;
                let Some(top) = ground_top(world, registry, x, z, floor_y + BLEND_CUT_REACH, reach) else {
                    continue;
                };
                if block::is_fluid(world.get_block(x, top + 1, z)) {
                    continue; // a shore stays a shore
                }
                let (high, low) = (floor_y + d, floor_y - d);
                if top > high {
                    // Cut: everything above `high` goes, trees and all.
                    for y in high + 1..=floor_y + BLEND_CUT_REACH {
                        put(world, water, &mut changes, (x, y, z), block::AIR);
                    }
                    put(world, water, &mut changes, (x, high, z), floor);
                } else if top < low {
                    // Build up to `low`, topped with the floor block.
                    for y in top + 1..low {
                        put(world, water, &mut changes, (x, y, z), under);
                    }
                    put(world, water, &mut changes, (x, low, z), floor);
                }
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(from: [i32; 2], to: [i32; 2]) -> ArenaPad {
        ArenaPad { from, to, floor: "grass".into(), under: "dirt".into(), clear: 8, blend: 4 }
    }

    #[test]
    fn a_pad_is_laid_only_on_generated_ground_round_the_spawn() {
        let (mut world, mut water, registry) = (World::new(), WaterSystem::new(), BlockRegistry::new());
        let origin = (0, 61, 0);
        assert!(lay(&mut world, &mut water, &registry, origin, &pad([-2, -2], [2, 2])).is_empty(), "no ground yet");
        assert!(!world.column_holds_blocks(0, 0), "and nothing conjured");
        for x in -16..16 {
            for z in -16..16 {
                world.set_block(x, 60, z, block::STONE);
            }
        }
        // A small pad far off: under the column cap, but over its reach.
        assert!(lay(&mut world, &mut water, &registry, origin, &pad([9_000, 9_000], [9_002, 9_002])).is_empty());
        assert!(!world.column_holds_blocks(9_000 / 16, 9_000 / 16), "nothing written out there");
        // One whose ring reaches a column not generated yet.
        assert!(lay(&mut world, &mut water, &registry, origin, &pad([-2, -2], [14, 2])).is_empty());
        assert!(!world.column_holds_blocks(1, 0));
        // At the spawn, on generated ground: laid.
        assert!(!lay(&mut world, &mut water, &registry, origin, &pad([-2, -2], [2, 2])).is_empty());
    }
}
