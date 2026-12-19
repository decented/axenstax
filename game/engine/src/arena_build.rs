//! Building a Challenge's tailored arena into a world (`ScenarioDef::arena`):
//! the box fills, the single blocks and the mobs, with no renderer, so the
//! same code runs in the game (`GameState::apply_arena_setup`, which then
//! re-meshes what changed) and in tests.
//!
//! Order: the `pad` first (level ground on a natural world, `pad.rs`), then
//! `fills`, then `blocks` (so single blocks sit on top of a fill), then `mobs`,
//! each turned to face the spawn. Offsets are from `origin`, the spawn cell.
//! Every cell the arena wrote is relit (a cut hill's floor would otherwise stay
//! dark, and a lantern on a flat night lab unlit).

use crate::scenario::ArenaSetup;
use crate::water::WaterSystem;
use crate::world::World;

mod pad;

/// The biggest box one fill may cover. A bundled fill is a few thousand cells;
/// this stops a hostile community def from stalling the first tick.
pub const MAX_FILL_CELLS: u64 = 100_000;

/// Resolve a `/give`-style block name to a placeable block.
fn arena_block(name: &str) -> Option<crate::block::BlockId> {
    let Ok(stack) = crate::commands::builtins::give::resolve_item(name, 1) else {
        log::warn!("arena: unknown block '{name}'");
        return None;
    };
    let id = stack.item.as_block();
    if id.is_none() {
        log::warn!("arena: '{name}' is not a placeable block");
    }
    id
}

/// Write one arena cell, with the side tables some blocks need.
fn put_cell(
    world: &mut World,
    water: &mut WaterSystem,
    lava: &mut crate::lava::LavaSystem,
    (x, y, z): (i32, i32, i32),
    block_id: crate::block::BlockId,
) {
    // A placed liquid must be a SOURCE so it can fill a bucket / host a
    // fishing spot, after a reload too: the bucket-empty path's
    // `fluids::place_source` (the block, a cleared meta byte, registration).
    if crate::block::is_fluid(block_id) {
        crate::fluids::place_source(world, water, lava, (x, y, z), block_id);
        return;
    }
    let old = world.get_block(x, y, z);
    world.set_block(x, y, z, block_id);
    // A power block (a lamp at the end of a run, a mill) needs its device to work,
    // and a Works block its machine record, as a `/we` write gives them.
    if let Some(kind) = crate::power::device_kind_for_block(block_id) {
        world.insert_power_device((x, y, z), crate::power::PowerDeviceData::new(kind, crate::meta::facing(0)));
    }
    crate::places::works::follow_block(world, (x, y, z), old, block_id);
    if crate::block::is_power_block(old) || crate::block::is_power_block(block_id) {
        world.mark_dirty((x, y, z));
        world.notify_neighbours((x, y, z));
    }
    if block_id == crate::block::VENDOR_BLOCK {
        // An arena vendor belongs to a friendly NPC trader (a FOREIGN owner), so
        // the solo player is a BUYER — the owner view has no buy button, so a
        // player-owned vendor could never fire the sale. Pre-stock a simple
        // BARTER (bring 1 stone → get 1 bread); barter sidesteps the sats/Charter
        // gate, so the "Sell at a Vendor" Trial completes solo when the player
        // trades.
        world.insert_vendor(
            (x, y, z),
            crate::vendor::VendorData {
                owner: Some(crate::vendor::VendorOwner::Npub("arena-trader".to_string())),
                mode: Some(crate::vendor::VendorMode::Barter),
                slot: Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Bread, 1)),
                barter_request: Some(crate::item::ItemStack::new_block(crate::block::STONE, 1)),
                price_sats: 0,
                stock: 9,
                escrow_sats: 0,
                last_txn_tick: 0,
                lot_size: 1,
            },
        );
    }
}

/// Lay only `arena`'s box fills round `origin` (the terrain: terraces, soil
/// rows), not its single blocks or mobs. Returns one cell per chunk touched.
/// This is what a Place trial's "Try again" re-lays (`place_trial::rewind_arena`):
/// the blocks hold chests and a spring, the mobs would duplicate the animals.
pub(crate) fn build_fills(
    world: &mut World,
    water: &mut WaterSystem,
    lava: &mut crate::lava::LavaSystem,
    origin: (i32, i32, i32),
    arena: &ArenaSetup,
) -> Vec<(i32, i32, i32)> {
    let mut touched = std::collections::HashMap::new();
    lay_fills(world, water, lava, origin, arena, &mut touched, &mut Vec::new());
    touched.into_values().collect()
}

type Touched = std::collections::HashMap<(i32, i32, i32), (i32, i32, i32)>;

fn lay_fills(
    world: &mut World,
    water: &mut WaterSystem,
    lava: &mut crate::lava::LavaSystem,
    (ox, oy, oz): (i32, i32, i32),
    arena: &ArenaSetup,
    touched: &mut Touched,
    changes: &mut Vec<crate::lighting::CellChange>,
) {
    let mut note = |cell: (i32, i32, i32)| {
        touched.entry(World::block_to_chunk(cell.0, cell.1, cell.2)).or_insert(cell);
    };
    for f in &arena.fills {
        let Some(block_id) = arena_block(&f.block) else { continue };
        let lo = [f.from[0].min(f.to[0]), f.from[1].min(f.to[1]), f.from[2].min(f.to[2])];
        let hi = [f.from[0].max(f.to[0]), f.from[1].max(f.to[1]), f.from[2].max(f.to[2])];
        let cells: u64 = (0..3).map(|i| (hi[i] - lo[i]) as u64 + 1).product();
        if cells > MAX_FILL_CELLS {
            log::warn!("arena: fill of {cells} cells is over the {MAX_FILL_CELLS} cap; skipped");
            continue;
        }
        for dy in lo[1]..=hi[1] {
            for dz in lo[2]..=hi[2] {
                for dx in lo[0]..=hi[0] {
                    let cell = (ox + dx, oy + dy, oz + dz);
                    changes.push((cell, world.get_block(cell.0, cell.1, cell.2), block_id));
                    put_cell(world, water, lava, cell, block_id);
                    // The terrain is the arena's, not the player's: a cell the
                    // player once placed into reads as natural again, with no
                    // builder (so a second run scans as the first did).
                    world.set_placed(cell.0, cell.1, cell.2, false);
                    note(cell);
                }
            }
        }
    }
}

/// Build `arena` round `origin`. Returns one cell per chunk whose blocks or
/// light changed, for the caller to re-mesh.
pub(crate) fn build_arena(
    world: &mut World,
    water: &mut WaterSystem,
    lava: &mut crate::lava::LavaSystem,
    ecs: &mut hecs::World,
    registry: &crate::block::BlockRegistry,
    origin: (i32, i32, i32),
    arena: &ArenaSetup,
) -> Vec<(i32, i32, i32)> {
    let (ox, oy, oz) = origin;
    let mut touched = Touched::new();
    let mut changes = match &arena.pad {
        Some(p) => pad::lay(world, water, registry, origin, p),
        None => Vec::new(),
    };
    lay_fills(world, water, lava, origin, arena, &mut touched, &mut changes);
    for b in &arena.blocks {
        let Some(block_id) = arena_block(&b.block) else { continue };
        let cell = (ox + b.at[0], oy + b.at[1], oz + b.at[2]);
        changes.push((cell, world.get_block(cell.0, cell.1, cell.2), block_id));
        put_cell(world, water, lava, cell, block_id);
    }
    if arena.pad.is_some() {
        clear_stranded_plants(world, registry, &mut changes);
    }
    for m in &arena.mobs {
        let Some(kind) = crate::mob::MobType::from_name(&m.mob) else {
            log::warn!("arena: unknown mob '{}'", m.mob);
            continue;
        };
        for i in 0..m.count.max(1) {
            // Fan copies out along +X so they don't stack in one cell.
            let pos = glam::Vec3::new(
                (ox + m.at[0]) as f32 + 0.5 + i as f32 * 0.8,
                (oy + m.at[1]) as f32 + 0.5,
                (oz + m.at[2]) as f32 + 0.5,
            );
            // On a pad, a tuft or flower the pad kept where a mob stands goes.
            if arena.pad.is_some() {
                for dy in 0..2 {
                    let cell = (pos.x.floor() as i32, oy + m.at[1] + dy, oz + m.at[2]);
                    let here = world.get_block(cell.0, cell.1, cell.2);
                    if here != crate::block::AIR && !registry.is_solid(here) && !crate::block::is_fluid(here) {
                        world.set_block(cell.0, cell.1, cell.2, crate::block::AIR);
                        changes.push((cell, here, crate::block::AIR));
                    }
                }
            }
            let e = crate::entity::spawn_mob(ecs, kind, pos);
            // A blimp may start with gas (`"gas": "full"`), so a trial can fly at once.
            if let Some(gas) = m.starting_gas()
                && let Ok(mut data) = ecs.get::<&mut crate::blimp::BlimpData>(e)
            {
                data.gas = gas;
            }
            // Authored = a deliberately-placed wild mob; it persists across
            // chunk unload (unlike scattered wildlife) so the arena survives.
            let _ = ecs.insert_one(e, crate::entity::Authored);
            opening_pose(ecs, e, kind, pos, origin);
        }
    }
    for &(cell, _, _) in &changes {
        touched.entry(World::block_to_chunk(cell.0, cell.1, cell.2)).or_insert(cell);
    }
    if !changes.is_empty() {
        // Every arena is relit, flat or padded: a lantern laid on a flat
        // night lab must glow, and a cut hill's floor must not stay dark.
        // Relighting spreads past the written sections, and a cut at a
        // section's edge bares a face its neighbour draws: re-mesh every
        // loaded section next to a written one as well.
        crate::lighting::relight_stamped(world, registry, &changes);
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let written: Vec<_> = touched.keys().copied().collect();
        for (cx, cy, cz) in written {
            for (dx, dy, dz) in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z)))) {
                let n = (cx + dx, cy + dy, cz + dz);
                if (0..=crate::world::MAX_CHUNK_Y).contains(&n.1) && world.has_chunk(n.0, n.1, n.2) {
                    touched.entry(n).or_insert((n.0 * cs, n.1 * cs, n.2 * cs));
                }
            }
        }
    }
    touched.into_values().collect()
}

/// Ticks an authored animal holds its opening pose (facing the spawn) before
/// its ordinary idle-and-wander resumes: long enough for the first view.
pub(crate) const OPENING_POSE_TICKS: u32 = 120;

/// Turn a freshly laid arena mob to face the spawn, so the first view shows
/// faces, not backs. A hostile keeps its usual short idle (it turns to chase
/// anyway); any other mob holds the pose for [`OPENING_POSE_TICKS`], then its
/// AI runs as normal.
fn opening_pose(ecs: &mut hecs::World, e: hecs::Entity, kind: crate::mob::MobType, pos: glam::Vec3, origin: (i32, i32, i32)) {
    let Ok(mut ai) = ecs.get::<&mut crate::mob_ai::MobAi>(e) else { return };
    let to = glam::Vec2::new(origin.0 as f32 + 0.5 - pos.x, origin.2 as f32 + 0.5 - pos.z);
    if to.length_squared() < 1e-4 {
        return;
    }
    ai.facing = to.y.atan2(to.x);
    if crate::mob::mob_def(kind).category != crate::mob::MobCategory::Hostile {
        ai.state = crate::mob_ai::AiState::Idle { timer: OPENING_POSE_TICKS };
    }
}

/// On a pad, a tuft or flower the pad kept goes where the arena rewrote the
/// cell under it with anything but grass: no grass growing through a pond, a
/// tilled row or a stone floor. A plant the arena laid itself stays.
fn clear_stranded_plants(world: &mut World, registry: &crate::block::BlockRegistry, changes: &mut Vec<crate::lighting::CellChange>) {
    let written: std::collections::HashSet<(i32, i32, i32)> = changes.iter().map(|c| c.0).collect();
    let mut cleared = Vec::new();
    for &((x, y, z), _, new) in changes.iter() {
        if new == crate::block::GRASS || new == crate::block::AIR || written.contains(&(x, y + 1, z)) {
            continue;
        }
        let above = world.get_block(x, y + 1, z);
        if above != crate::block::AIR && !registry.is_solid(above) && !crate::block::is_fluid(above) {
            world.set_block(x, y + 1, z, crate::block::AIR);
            cleared.push(((x, y + 1, z), above, crate::block::AIR));
        }
    }
    changes.extend(cleared);
}

/// The start view (`ArenaSetup::look`): turn `seat` to face that offset from
/// its spawn cell. Run once, on the fresh launch, after the arena is built.
pub(crate) fn face_look(arena: &ArenaSetup, seat: &mut crate::player_slot::PlayerSlot) {
    let Some(at) = arena.look else { return };
    let target = seat.player.pos.floor() + glam::IVec3::from_array(at).as_vec3() + glam::Vec3::splat(0.5);
    let d = target - seat.player.eye_pos();
    if d.x.hypot(d.z) < 0.01 {
        return;
    }
    seat.camera.yaw = (-d.x).atan2(-d.z);
    seat.camera.pitch = d.y.atan2(d.x.hypot(d.z));
}
