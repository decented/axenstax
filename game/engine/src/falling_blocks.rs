//! Falling-block physics (sand / gravel).
//!
//! Pure free function over world state — no renderer, no ECS. The caller is
//! responsible for broadcasting `BlockChange` records to connected clients
//! and/or rebuilding dirty chunk meshes. Both `GameServer::tick_falling_blocks`
//! (authoritative path) and the single-player client path in `game_loop.rs`
//! call this the same way on their respective worlds.
//!
//! Eventual crate home: `genesis_server` (server-authoritative sim).

pub(crate) mod view;

use glam::Vec3;

use crate::block;
use crate::block::BlockRegistry;
use crate::chunk::CHUNK_SIZE;
use crate::protocol::BlockChange;
use crate::water::WaterSystem;
use crate::world::World;

/// Scan radius around each player position (blocks).
const SCAN_RADIUS: i32 = 16;

/// Can a gravity block at `(x, y, z)` fall into the cell below it: air, or water (which it displaces) unless a
/// place spares it (Tier 3 S2, review of B3)? A falling block is a process with no actor, so it
/// does not displace a water source a player built inside a place in Survival (`places::protect::
/// spares`, T §7.5, the table's Falling row): it lands on top of it, as on any cell it cannot enter.
///
/// Tier 3 S9-5 — nor into a Great Work's socket (in its Keystones step) or its lamp or plaque cell (while it is
/// under way): `works::sockets::socket_refuses`. Both the scan and the move ask here, and a refused fall `continue`s
/// before either write, so the block stays where it is and no item is made. S9-5 carry-in: nor out of one: a
/// gravity block sitting in a guarded cell (sand in an Occupied socket) stays there, as a piston's sticky pull does
/// not take it, so a fall never empties a socket it could not fill.
fn can_fall(world: &World, x: i32, y: i32, z: i32) -> bool {
    if crate::works::sockets::socket_refuses(world, (x, y, z)) || crate::works::sockets::socket_refuses(world, (x, y - 1, z)) {
        return false;
    }
    match world.get_block(x, y - 1, z) {
        block::AIR => true,
        block::WATER => !crate::places::protect::spares(world, (x, y - 1, z), None),
        _ => false,
    }
}

type Cell = (i32, i32, i32);

/// The cells of chunk `key` that hold a gravity block with nothing under it, from y = 1 up to
/// `max_y`. Reads the chunk's own array; the world is asked (`can_fall`) only for a block whose cell
/// below is air or water, or lies in the chunk below.
fn loose_cells(world: &World, registry: &BlockRegistry, key: Cell, max_y: i32) -> Vec<Cell> {
    let Some(chunk) = world.chunk_for_block_read(key.0, key.1, key.2).filter(|c| c.has_falling()) else {
        return Vec::new();
    };
    #[cfg(test)]
    crate::tick_laps::count("falling-block chunks read", 1);
    let cs = CHUNK_SIZE as i32;
    let mut out = Vec::new();
    for (idx, b) in chunk.non_air_cells() {
        if !registry.has_gravity(b) {
            continue;
        }
        let (lx, ly, lz) = (i32::from(idx & 15), i32::from(idx >> 8), i32::from((idx >> 4) & 15));
        if ly > 0 && !matches!(chunk.get(lx as usize, ly as usize - 1, lz as usize), block::AIR | block::WATER) {
            continue;
        }
        let (x, y, z) = (key.0 * cs + lx, key.1 * cs + ly, key.2 * cs + lz);
        if (1..max_y).contains(&y) && can_fall(world, x, y, z) {
            out.push((x, y, z));
        }
    }
    out
}

/// Every gravity block within `SCAN_RADIUS` of a player (the full height) that can fall now, each
/// once, in the pass's order: by player, then x, z and y upwards.
///
/// A chunk is read once however many players stand near it, and only when its counter says it holds
/// a gravity block (`Chunk::has_falling`), so the pass costs what can fall, not players x volume.
fn falling_candidates(world: &World, registry: &BlockRegistry, player_positions: &[Vec3], max_chunk_y: i32) -> Vec<Cell> {
    let cs = CHUNK_SIZE as i32;
    let max_y = (max_chunk_y + 1) * cs;
    let mut loose: ahash::AHashMap<Cell, Vec<Cell>> = ahash::AHashMap::new();
    let mut seen: ahash::AHashSet<Cell> = ahash::AHashSet::new();
    let mut to_fall: Vec<Cell> = Vec::new();
    for p_pos in player_positions {
        let xs = p_pos.x.floor() as i32 - SCAN_RADIUS..=p_pos.x.floor() as i32 + SCAN_RADIUS;
        let zs = p_pos.z.floor() as i32 - SCAN_RADIUS..=p_pos.z.floor() as i32 + SCAN_RADIUS;
        let first = to_fall.len();
        for cx in xs.start().div_euclid(cs)..=xs.end().div_euclid(cs) {
            for cz in zs.start().div_euclid(cs)..=zs.end().div_euclid(cs) {
                for cy in 0..=max_chunk_y {
                    let key = (cx, cy, cz);
                    let cells = loose.entry(key).or_insert_with(|| loose_cells(world, registry, key, max_y));
                    to_fall.extend(cells.iter().copied().filter(|c| xs.contains(&c.0) && zs.contains(&c.2) && seen.insert(*c)));
                }
            }
        }
        to_fall[first..].sort_unstable_by_key(|&(x, y, z)| (x, z, y));
    }
    to_fall
}

/// Run one 5 Hz falling-block pass. Gate upstream on `tick % 4 == 0`.
///
/// For each gravity block (sand / gravel) within `SCAN_RADIUS` of a player,
/// the full height, with air or water below it, moves it down one
/// and emits two `BlockChange` records (src → AIR, dst → block). Water sources
/// displaced by landing sand are removed from `water`.
///
/// Returns all block changes from this pass, caller order.
pub fn tick_falling_blocks(
    world: &mut World,
    registry: &BlockRegistry,
    water: &mut WaterSystem,
    player_positions: &[Vec3],
    max_chunk_y: i32,
) -> Vec<BlockChange> {
    // Candidates first, so the world is not changed mid-scan.
    let to_fall = falling_candidates(world, registry, player_positions, max_chunk_y);

    let mut changes: Vec<BlockChange> = Vec::with_capacity(to_fall.len() * 2);

    for (x, y, z) in to_fall {
        // Re-read in case a previous iteration consumed this cell.
        let b = world.get_block(x, y, z);
        if !registry.has_gravity(b) {
            continue;
        }
        if !can_fall(world, x, y, z) {
            continue;
        }
        let below = world.get_block(x, y - 1, z);

        // Spec 06 §2.2 — the player-placed flag travels with the block. A
        // falling block keeps its origin: player-placed sand stays placed at
        // the landing cell (can't be laundered into "natural" by dropping it
        // and re-mining), and natural gravel stays natural.
        //
        // Tier 3 S2 (T §7.5) — and its author, revising Tier 2's "a block that moves lands
        // anonymous": read before the source cell is touched, written after `set_placed`, which
        // clears the landing cell's author. Both cells leave every seen set (T §7.2: no kept credit,
        // no new eligibility); this is the branch where the block really falls, never a refused target.
        crate::places::standing::forget_cells(world, &[(x, y, z), (x, y - 1, z)]);
        let was_placed = world.is_placed(x, y, z);
        // Tier 3 S3 (T §6.2) — and its free bit (no classed block falls, so this is unreachable in
        // play; it is cheap and mirrors the placed bit, pinned by a pure test on a forced bit).
        let was_free = world.is_free_cell(x, y, z);
        let author = world.author_at(x, y, z).cloned();
        world.set_block(x, y, z, block::AIR);
        world.set_block(x, y - 1, z, b);
        world.set_placed(x, y, z, false);
        world.set_placed(x, y - 1, z, was_placed);
        if was_free {
            world.set_free_cell(x, y - 1, z);
        }
        if author.is_some() {
            world.record_author(x, y - 1, z, author.as_ref());
        }
        // Owner-inbox #1/2/3 — the vacated source cell drops any wallpaper
        // overlays (a fallen block doesn't carry its paper down). The dest was
        // AIR/WATER (guarded above), so any overlay there is a stale orphan —
        // clear it too so it can't transfer onto the fallen block.
        world.remove_face_attachments_at((x, y, z));
        world.remove_face_attachments_at((x, y - 1, z));
        changes.push(BlockChange { x, y, z, new_block: block::AIR, meta: 0 });
        changes.push(BlockChange { x, y: y - 1, z, new_block: b, meta: 0 });

        if below == block::WATER {
            water.remove_source(x, y - 1, z);
        }
    }

    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockRegistry, AIR, GRAVEL, SAND, STONE};

    /// The pass as it was first written: read every cell round every player. The oracle for
    /// `falling_candidates`, order included.
    fn every_cell(world: &World, registry: &BlockRegistry, players: &[Vec3], max_chunk_y: i32) -> Vec<Cell> {
        let max_y = (max_chunk_y + 1) * CHUNK_SIZE as i32;
        let mut to_fall = Vec::new();
        let mut seen: ahash::AHashSet<Cell> = ahash::AHashSet::new();
        for p in players {
            let (px, pz) = (p.x.floor() as i32, p.z.floor() as i32);
            for x in (px - SCAN_RADIUS)..=(px + SCAN_RADIUS) {
                for z in (pz - SCAN_RADIUS)..=(pz + SCAN_RADIUS) {
                    for y in 1..max_y.min(world.column_top_y(x, z) + 1) {
                        if seen.insert((x, y, z)) && registry.has_gravity(world.get_block(x, y, z)) && can_fall(world, x, y, z) {
                            to_fall.push((x, y, z));
                        }
                    }
                }
            }
        }
        to_fall
    }

    fn chunks_read(world: &World, players: &[Vec3]) -> u64 {
        let reg = BlockRegistry::new();
        let (_, laps) = crate::tick_laps::timed(|| falling_candidates(world, &reg, players, 15));
        laps.counts.iter().find(|(n, _)| *n == "falling-block chunks read").map_or(0, |(_, n)| *n)
    }

    #[test]
    fn the_chunk_counter_knows_every_gravity_block() {
        let reg = BlockRegistry::new();
        for id in 0..reg.len() as crate::block::BlockId {
            assert_eq!(block::falls(id), reg.has_gravity(id), "block {id}");
        }
    }

    /// Crowds, strays and negative coordinates over sand, gravel, water and stone in random heaps:
    /// the same blocks fall, in the same order, as when every cell was read.
    #[test]
    fn the_same_blocks_fall_in_the_same_order_as_a_full_scan() {
        let reg = BlockRegistry::new();
        let mut rng = 0x5EED_FA11_0BAD_CAFEu64;
        let mut next = || {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            rng.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
        };
        let mut fell = 0;
        for round in 0..6 {
            let mut world = World::new();
            let mut water = WaterSystem::new();
            for _ in 0..4_000 {
                let (x, z) = ((next() % 90) as i32 - 45, (next() % 90) as i32 - 45);
                // Low heaps, the ends of the range, and cells either side of a chunk border.
                let y = [next() % 20, 0, 1, 15, 16, 17, 254, 255][(next() % 8) as usize] as i32;
                let b = [SAND, GRAVEL, STONE, block::WATER][(next() % 4) as usize];
                world.set_block(x, y, z, b);
            }
            let players: Vec<Vec3> = (0..5)
                .map(|_| Vec3::new((next() % 60) as f32 - 30.5, 8.0, (next() % 60) as f32 - 30.5))
                .chain([Vec3::new(-0.5, 8.0, -0.5), Vec3::new(-0.5, 8.0, -0.5)])
                .collect();
            for pass in 0..4 {
                let want = every_cell(&world, &reg, &players, 15);
                assert_eq!(falling_candidates(&world, &reg, &players, 15), want, "round {round} pass {pass}");
                fell += want.len();
                tick_falling_blocks(&mut world, &reg, &mut water, &players, 15);
            }
        }
        assert!(fell > 1_000, "the heaps really fall ({fell})");
    }

    /// The hosted tick's old burst: ten guests each had every cell round them read, five times a
    /// second, in a valley where next to nothing can fall. Work now follows the chunks that hold a
    /// gravity block, each read once, however many players stand there.
    #[test]
    fn ten_players_together_read_each_sandy_chunk_once_and_no_other() {
        let mut world = World::new();
        for x in -32..48 {
            for z in -32..48 {
                for y in 0..20 {
                    world.set_block(x, y, z, STONE);
                }
            }
        }
        let crowd: Vec<Vec3> = (0..10).map(|i| Vec3::new(4.0 + i as f32 * 0.5, 20.0, 6.0)).collect();
        assert_eq!(chunks_read(&world, &crowd), 0, "bare stone: nothing to read");
        world.set_block(2, 20, 2, SAND);
        world.set_block(-3, 20, 2, GRAVEL);
        world.set_block(-3, 3, 2, SAND);
        assert_eq!(chunks_read(&world, &crowd), 3);
        assert_eq!(chunks_read(&world, &crowd[..1]), 3, "the same for one player as for ten");
        world.set_block(-3, 3, 2, STONE);
        assert_eq!(chunks_read(&world, &crowd), 2, "the counter follows an edit");
    }

    /// Build a minimal support floor around (0,0,0) so dropped blocks have somewhere
    /// to land. The world is empty everywhere else.
    fn fixture_floor(world: &mut World, floor_y: i32) {
        for x in -2..=2 {
            for z in -2..=2 {
                world.set_block(x, floor_y, z, STONE);
            }
        }
    }

    #[test]
    fn no_players_yields_no_changes() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        world.set_block(0, 10, 0, SAND);
        let changes = tick_falling_blocks(&mut world, &reg, &mut water, &[], 5);
        assert!(changes.is_empty());
        assert_eq!(world.get_block(0, 10, 0), SAND, "sand must not move without players");
    }

    #[test]
    fn sand_drops_one_cell_per_tick() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 10, 0, SAND);

        let changes = tick_falling_blocks(
            &mut world,
            &reg,
            &mut water,
            &[Vec3::new(0.0, 10.0, 0.0)],
            5,
        );

        // Sand moved from y=10 to y=9 — two block changes.
        assert_eq!(world.get_block(0, 10, 0), AIR);
        assert_eq!(world.get_block(0, 9, 0), SAND);
        assert_eq!(changes.len(), 2);
    }

    #[test]
    fn gravel_falls_same_as_sand() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 10, 0, GRAVEL);

        tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);
        assert_eq!(world.get_block(0, 9, 0), GRAVEL);
    }

    #[test]
    fn stone_does_not_fall() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        world.set_block(0, 10, 0, STONE);
        let changes = tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);
        assert!(changes.is_empty());
        assert_eq!(world.get_block(0, 10, 0), STONE);
    }

    #[test]
    fn sand_rests_on_solid_floor() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 6, 0, SAND);
        // Multiple ticks must not push sand through the floor.
        for _ in 0..10 {
            tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 6.0, 0.0)], 5);
        }
        assert_eq!(world.get_block(0, 6, 0), SAND, "sand must rest directly on floor");
        assert_eq!(world.get_block(0, 5, 0), STONE, "floor must be untouched");
    }

    #[test]
    fn sand_landing_on_water_removes_source() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 6, 0, block::WATER);
        water.add_source(0, 6, 0);
        world.set_block(0, 10, 0, SAND);

        // Sand falls and lands on water block — repeated ticks.
        for _ in 0..10 {
            tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);
        }
        assert!(!water.is_source(0, 6, 0), "water source must be consumed when sand lands on it");
    }

    #[test]
    fn falling_block_clears_its_face_attachments() {
        // Owner-inbox #1/2/3 — a painted sand block that falls must NOT leave an
        // orphan wallpaper overlay at the vacated cell. An orphan is invisible
        // (the decal mesher skips overlays over non-solid cells) until a block
        // re-occupies the cell, when it resurfaces as phantom wallpaper + a
        // free-item dupe on break.
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 10, 0, SAND);
        world.set_face_attachment(
            (0, 10, 0),
            0,
            crate::world::FaceAttachment::Wallpaper(crate::block::WALLPAPER_RED),
        );
        // Seed a STALE orphan overlay at the destination cell (still AIR) — the
        // fallen block must not inherit it (the dest is cleared on landing).
        world.set_face_attachment(
            (0, 9, 0),
            2,
            crate::world::FaceAttachment::Wallpaper(crate::block::WALLPAPER_BLUE),
        );

        tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);

        assert!(
            world.face_attachment_at((0, 10, 0), 0).is_none(),
            "vacated source cell must not keep its wallpaper"
        );
        assert!(
            world.face_attachment_at((0, 9, 0), 0).is_none(),
            "a fallen block does not carry its paper down to the destination"
        );
        assert!(
            world.face_attachment_at((0, 9, 0), 2).is_none(),
            "a stale orphan at the destination must be cleared, not transferred onto the fallen block"
        );
    }

    #[test]
    fn player_placed_block_keeps_placed_flag_through_fall() {
        // Spec 06 §2.2 — a player places sand on a ledge; when it falls the
        // placed flag must travel with it so re-mining the landed block still
        // earns no work (no "launder a placed block into a natural one").
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.place_player_block(0, 10, 0, SAND);
        assert!(world.is_placed(0, 10, 0));

        tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);

        assert_eq!(world.get_block(0, 9, 0), SAND);
        assert!(world.is_placed(0, 9, 0), "placed flag must travel with the fallen block");
        assert!(!world.is_placed(0, 10, 0), "vacated source cell must be cleared");
    }

    #[test]
    fn a_forced_free_bit_travels_with_a_falling_block() {
        // Tier 3 S3 (T §6.2) — no classed block falls, so this is unreachable in play; the carry is
        // pinned on a forced bit. The source cell loses it, the landing cell gains it, and a natural
        // block lands with none.
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.place_player_block_as_deciding(0, 10, 0, SAND, None, true);
        world.place_player_block_as_deciding(2, 10, 0, SAND, None, false);
        assert!(world.is_free_cell(0, 10, 0));

        tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0), Vec3::new(2.0, 10.0, 0.0)], 5);

        assert_eq!(world.get_block(0, 9, 0), SAND);
        assert!(world.is_free_cell(0, 9, 0), "the free bit travels with the fallen block");
        assert!(!world.is_free_cell(0, 10, 0), "the vacated source cell is cleared");
        assert!(world.is_placed(0, 9, 0));
        assert!(!world.is_free_cell(2, 9, 0), "a paid block lands paid");
    }

    #[test]
    fn natural_gravel_stays_natural_through_fall() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 10, 0, GRAVEL); // natural

        tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);

        assert_eq!(world.get_block(0, 9, 0), GRAVEL);
        assert!(!world.is_placed(0, 9, 0), "natural gravel must stay natural after falling");
    }

    #[test]
    fn returned_changes_describe_actual_mutations() {
        let mut world = World::new();
        let reg = BlockRegistry::new();
        let mut water = WaterSystem::new();
        fixture_floor(&mut world, 5);
        world.set_block(0, 10, 0, SAND);

        let changes = tick_falling_blocks(&mut world, &reg, &mut water, &[Vec3::new(0.0, 10.0, 0.0)], 5);

        // Every change entry must be consistent with the current world state.
        for c in &changes {
            assert_eq!(world.get_block(c.x, c.y, c.z), c.new_block,
                "change {:?} must reflect post-tick world state", c);
        }
    }
}
