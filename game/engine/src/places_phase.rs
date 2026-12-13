//! The Places system's run (Tier 3 spec §11.1, "Each run"): one function every path calls, with
//! the bodies and the authority's own ECS, once every [`STEP_TICKS`] ticks of the world's tick
//! counter (`SimSystem::Places`: standalone from `GameState::tick`, a lending host and
//! `--solo-hosted` inside the authority window, a dedicated server and a Keep's world inside
//! `GameServer::tick`). It reads the tick counter and nothing else of time, and draws no
//! randomness.
//!
//! The order, as the spec states it: the backstop sweeps (a standing Place whose Hearth cell
//! holds no Hearth, a keg-lighter row whose keg does not burn), village Places, then the pure
//! step (`lived_ticks`, expiry, the scan slots, and for each active Place in key order Life, the
//! day mark, the recount and the rungs). Pace 0 and Creative run none of it.

use glam::Vec3;

use crate::biome::BiomeGenerator;
use crate::block::{self, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::places::state::Cell;
use crate::places::step::{step_places, StepCtx, STEP_TICKS};
use crate::places_reads::WorldReads;
use crate::world::World;

/// Is this tick one of the Places system's? (Every 20th tick of the world's counter.)
pub const fn is_step_tick(tick_counter: u64) -> bool {
    tick_counter.is_multiple_of(STEP_TICKS)
}

/// Does the world hold the chunk column of `cell` (live, or in the evicted store, which reads
/// through)? A Hearth or keg in a column nobody has loaded cannot be judged gone: it reads as air.
pub(crate) fn column_loaded(world: &World, cell: Cell) -> bool {
    let (cx, cz) = (cell.0.div_euclid(CHUNK_SIZE as i32), cell.2.div_euclid(CHUNK_SIZE as i32));
    world.column_holds_blocks(cx, cz) || world.is_column_evicted(cx, cz)
}

/// Which cells a sweep may judge. The ordinary in-step sweep judges only cells in a loaded
/// column (an unloaded column reads as air, which is no evidence). The restore-time check
/// (`places_save::restore`, T §11.2 "Interrupted saves") runs after every saved chunk file has
/// been read, so a column that is not in memory has no chunk file: it regenerates from worldgen,
/// which never places a Hearth or a Blasting Keg, so its cells are missing, not unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SweepScope {
    /// The Places step: unloaded columns are skipped.
    LoadedColumns,
    /// The restore check: an absent column counts as air.
    AfterRestore,
}

impl SweepScope {
    fn judges(self, world: &World, cell: Cell) -> bool {
        self == Self::AfterRestore || column_loaded(world, cell)
    }
}

/// The backstop for a Hearth cleared by a path that did not tell the table: every standing Place
/// whose Hearth cell (in a column the scope judges) holds no Hearth loses it now, as
/// `World::set_block` would have made it. Returns how many Places changed.
pub(crate) fn sweep_hearths(world: &mut World, scope: SweepScope) -> usize {
    let lost: Vec<Cell> = world
        .places
        .places
        .values()
        .filter(|p| !p.removed())
        .filter_map(|p| p.hearth)
        .filter(|&c| scope.judges(world, c) && world.get_block(c.0, c.1, c.2) != block::HEARTH)
        .collect();
    let lived_day = world.use_record.lived_day();
    lost.into_iter().filter(|&c| world.places.hearth_cleared(c, lived_day).is_some()).count()
}

/// Does the Blasting Keg at `cell` have a fuse burning?
fn keg_burns(world: &World, cell: Cell) -> bool {
    world.get_block(cell.0, cell.1, cell.2) == block::BLASTING_KEG
        && world
            .power_device_at(cell)
            .is_some_and(|d| d.kind == crate::power::PowerDeviceKind::BlastingKeg && d.charge > 0)
}

/// Drop every keg-lighter row whose cell (in a column the scope judges) holds no burning
/// Blasting Keg (the fallback: a row is cleared with its keg in play). Returns how many rows went.
pub(crate) fn sweep_lighters(world: &mut World, scope: SweepScope) -> usize {
    let stale: Vec<Cell> = world
        .places
        .lighters
        .keys()
        .copied()
        .filter(|&c| scope.judges(world, c) && !keg_burns(world, c))
        .collect();
    for c in &stale {
        world.places.lighters.remove(c);
    }
    stale.len()
}

/// Different deed kinds a guest needs to become of a place (T §7.2): the operator's
/// `standing_deeds` policy as the authority wrote it into `world.places` at the start of the tick
/// (`GameServer::sync_places_policy`, `GameState`'s tick). A server policy and not world state:
/// never saved. Outside 1 to 4 (never written, but a guard) it is the default.
pub(crate) fn standing_deeds(world: &World) -> u8 {
    match world.places.standing_deeds {
        n @ 1..=4 => n,
        _ => crate::places::standing::DEFAULT_STANDING_DEEDS,
    }
}

/// One run of the Places system on `world`. `bodies` are the positions of the living bodies the
/// use record counts as present (a seat or a joiner in the world and not dead); the caller has
/// set `world.places.creative` from its own play mode at the start of the tick. `present` names
/// each body that has a standing key and the roster name it shows (a seat or a verified joiner). Call it on
/// [`is_step_tick`] ticks only, for a world with a pace and as the authority only.
pub fn run(
    world: &mut World,
    ecs: &hecs::World,
    biome_gen: &BiomeGenerator,
    registry: &BlockRegistry,
    bodies: &[Vec3],
    present: &[crate::places::hooks::PresentName],
    tick_counter: u64,
) {
    if world.pace == 0 || world.places.creative {
        return;
    }
    sweep_hearths(world, SweepScope::LoadedColumns);
    sweep_lighters(world, SweepScope::LoadedColumns);
    world.make_village_places();
    let ctx = StepCtx {
        turn: world.pace,
        tick_counter,
        lived_day: world.use_record.lived_day(),
        anyone_present: !bodies.is_empty(),
        standing_deeds: standing_deeds(world),
    };
    // Check the standing sources before any Place eases Life. Neither the key order nor where
    // a visitor is standing can change which neighbours give water during this step.
    let irrigation = if ctx.anyone_present { crate::works::irrigation::Snapshot::take(world) } else { Default::default() };
    let shelved = crate::works::library_shelf::shelved_places(world);
    // The table and the memo come out of the world so the reads can borrow it whole.
    let mut places = std::mem::take(&mut world.places);
    // The recount reads Works records through WorldReads while the step mutates
    // the Place rows. Keep the records on the world for the duration of the step.
    world.places.machines = std::mem::take(&mut places.machines);
    let mut memo = std::mem::take(&mut world.places_memo);
    {
        let mut reads = WorldReads::new(world, &mut memo, biome_gen, registry, ecs, bodies, tick_counter);
        reads.irrigation = irrigation;
        step_places(&mut places, &ctx, &mut reads);
    }
    places.machines = std::mem::take(&mut world.places.machines);
    world.places = places;
    world.places_memo = memo;
    // The step forgets a removed Place once its kept days run out; its Library's shelf goes with it.
    crate::works::library_shelf::drop_ended(world, &shelved);
    // T §7.2: the names of the bodies standing in a Place, into their rows, after the step.
    crate::places::hooks::refresh_names(world, present);
}
