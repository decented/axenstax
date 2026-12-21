//! Crop growth — per-tick advancement of planted crop blocks.
//!
//! Pure free functions matching the `falling_blocks::tick_falling_blocks`
//! and `spawning::tick_mob_spawning` patterns so server + single-player
//! paths share one implementation and the multiplayer broadcast layer
//! re-uses the returned [`BlockChange`] vec.
//!
//! Each plant has a private clock. Only visible changes are broadcast.
//! All eleven crops have three steps from planting to harvest. Light below
//! nine pauses the clock and irrigation does not shorten it.

use crate::block::{
    self, BlockId, BERRY_BUSH_0, BERRY_BUSH_1, BERRY_BUSH_2, BERRY_BUSH_3,
    WHEAT_STAGE_0, WHEAT_STAGE_1, WHEAT_STAGE_2, WHEAT_STAGE_3,
    CARROT_STAGE_0, CARROT_STAGE_1, CARROT_STAGE_2, CARROT_STAGE_3,
    POTATO_STAGE_0, POTATO_STAGE_1, POTATO_STAGE_2, POTATO_STAGE_3,
    CORN_STAGE_0, CORN_STAGE_1, CORN_STAGE_2, CORN_STAGE_3,
    PAPYRUS_STAGE_0, PAPYRUS_STAGE_1, PAPYRUS_STAGE_2, PAPYRUS_STAGE_3,
    COTTON_STAGE_0, COTTON_STAGE_1, COTTON_STAGE_2, COTTON_STAGE_3,
    HEMP_STAGE_0, HEMP_STAGE_1, HEMP_STAGE_2, HEMP_STAGE_3,
    CORNFLOWER, FIELD_POPPY, BUTTERCUP,
    CORNFLOWER_STAGE_0, CORNFLOWER_STAGE_1, CORNFLOWER_STAGE_2,
    FIELD_POPPY_STAGE_0, FIELD_POPPY_STAGE_1, FIELD_POPPY_STAGE_2,
    BUTTERCUP_STAGE_0, BUTTERCUP_STAGE_1, BUTTERCUP_STAGE_2,
};
use crate::protocol::BlockChange;
use crate::world::World;

/// The machine checks the farm every five seconds and samples each plant
/// on one of four phases. Saplings keep their own ten-second cadence.
pub const FARM_SCAN_TICKS: u64 = 100;
pub const SAPLING_SCAN_TICKS: u64 = 200;
const PLANT_CHECK_TICKS: u64 = FARM_SCAN_TICKS * 4;
type Cell = (i32, i32, i32);

/// The first check may come immediately or up to 20 seconds after sowing.
/// 46 checks take at least 45 full intervals (15 minutes), 75 take at most
/// 75 full intervals (25 minutes). The bands are symmetric around 20 minutes.
const CHECKS_TO_HARVEST: [u8; 8] = [46, 50, 54, 58, 63, 67, 71, 75];

/// The three high bits select a duration once. The five low bits count
/// completed checks in this stage plus one, so zero always means absent.
/// A plant's stage is already in the block id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlantClock(u8);

impl PlantClock {
    fn planted(cell: Cell, tick: u64) -> Self {
        let band = position_roll(cell, tick) as u8 & 7;
        Self((band << 5) | 1)
    }

    pub(crate) fn byte(self) -> u8 { self.0 }

    pub(crate) fn restore(byte: u8, id: BlockId) -> Option<Self> {
        let next = next_stage(id)?;
        let clock = Self(byte);
        (1..=clock.quota(next)).contains(&(byte & 31)).then_some(clock)
    }

    fn quota(self, next: BlockId) -> u8 {
        let total = CHECKS_TO_HARVEST[(self.0 >> 5) as usize];
        // The final stage takes the remainder as well.
        if next_stage(next).is_none() { total - 2 * (total / 3) } else { total / 3 }
    }

    fn step(&mut self, next: BlockId) -> bool {
        if self.0 & 31 >= self.quota(next) {
            return true;
        }
        self.0 += 1;
        false
    }
}

/// The upper leaves are part of the rooted plant, never a second block.
pub(crate) const RIPE_CORN_HEIGHT: f32 = 1.8;

/// Radius (in blocks) of the horizontal water search around a crop.
pub const WATER_SEARCH_RADIUS: i32 = 4;

/// If this block id is a crop, return the next stage's id (or `None` if
/// already mature). Covers all eleven crop ladders.
pub fn next_stage(block: BlockId) -> Option<BlockId> {
    match block {
        WHEAT_STAGE_0 => Some(WHEAT_STAGE_1),
        WHEAT_STAGE_1 => Some(WHEAT_STAGE_2),
        WHEAT_STAGE_2 => Some(WHEAT_STAGE_3),
        CARROT_STAGE_0 => Some(CARROT_STAGE_1),
        CARROT_STAGE_1 => Some(CARROT_STAGE_2),
        CARROT_STAGE_2 => Some(CARROT_STAGE_3),
        POTATO_STAGE_0 => Some(POTATO_STAGE_1),
        POTATO_STAGE_1 => Some(POTATO_STAGE_2),
        POTATO_STAGE_2 => Some(POTATO_STAGE_3),
        CORN_STAGE_0 => Some(CORN_STAGE_1),
        CORN_STAGE_1 => Some(CORN_STAGE_2),
        CORN_STAGE_2 => Some(CORN_STAGE_3),
        BERRY_BUSH_0 => Some(BERRY_BUSH_1),
        BERRY_BUSH_1 => Some(BERRY_BUSH_2),
        BERRY_BUSH_2 => Some(BERRY_BUSH_3),
        // Papyrus still needs water at planting.
        PAPYRUS_STAGE_0 => Some(PAPYRUS_STAGE_1),
        PAPYRUS_STAGE_1 => Some(PAPYRUS_STAGE_2),
        PAPYRUS_STAGE_2 => Some(PAPYRUS_STAGE_3),
        // Spec 36 Phase 2 — farmable fibre crops.
        COTTON_STAGE_0 => Some(COTTON_STAGE_1),
        COTTON_STAGE_1 => Some(COTTON_STAGE_2),
        COTTON_STAGE_2 => Some(COTTON_STAGE_3),
        HEMP_STAGE_0 => Some(HEMP_STAGE_1),
        HEMP_STAGE_1 => Some(HEMP_STAGE_2),
        HEMP_STAGE_2 => Some(HEMP_STAGE_3),
        // Spec 35 farmable-flower follow-on — the existing wild-flower
        // block (CORNFLOWER / FIELD_POPPY / BUTTERCUP at ids 131-133)
        // is the mature stage. Stages 0..2 are new; stage 3 is the
        // wild-form id so worldgen + crafting recipes that already
        // reference the mature block keep working.
        CORNFLOWER_STAGE_0 => Some(CORNFLOWER_STAGE_1),
        CORNFLOWER_STAGE_1 => Some(CORNFLOWER_STAGE_2),
        CORNFLOWER_STAGE_2 => Some(CORNFLOWER),
        FIELD_POPPY_STAGE_0 => Some(FIELD_POPPY_STAGE_1),
        FIELD_POPPY_STAGE_1 => Some(FIELD_POPPY_STAGE_2),
        FIELD_POPPY_STAGE_2 => Some(FIELD_POPPY),
        BUTTERCUP_STAGE_0 => Some(BUTTERCUP_STAGE_1),
        BUTTERCUP_STAGE_1 => Some(BUTTERCUP_STAGE_2),
        BUTTERCUP_STAGE_2 => Some(BUTTERCUP),
        _ => None,
    }
}

/// Whether a block id is any (immature or mature) crop block.
pub fn is_crop(block: BlockId) -> bool {
    matches!(
        block,
        WHEAT_STAGE_0 | WHEAT_STAGE_1 | WHEAT_STAGE_2 | WHEAT_STAGE_3
            | CARROT_STAGE_0 | CARROT_STAGE_1 | CARROT_STAGE_2 | CARROT_STAGE_3
            | POTATO_STAGE_0 | POTATO_STAGE_1 | POTATO_STAGE_2 | POTATO_STAGE_3
            | CORN_STAGE_0 | CORN_STAGE_1 | CORN_STAGE_2 | CORN_STAGE_3
            | BERRY_BUSH_0..=BERRY_BUSH_3
            | PAPYRUS_STAGE_0 | PAPYRUS_STAGE_1 | PAPYRUS_STAGE_2 | PAPYRUS_STAGE_3
            | COTTON_STAGE_0 | COTTON_STAGE_1 | COTTON_STAGE_2 | COTTON_STAGE_3
            | HEMP_STAGE_0 | HEMP_STAGE_1 | HEMP_STAGE_2 | HEMP_STAGE_3
            // Spec 35 farmable-flower follow-on — stages 0..2 + the
            // wild-form mature block all count as crops so they tick
            // forward + drop via `crop_break`.
            | CORNFLOWER_STAGE_0 | CORNFLOWER_STAGE_1 | CORNFLOWER_STAGE_2 | CORNFLOWER
            | FIELD_POPPY_STAGE_0 | FIELD_POPPY_STAGE_1 | FIELD_POPPY_STAGE_2 | FIELD_POPPY
            | BUTTERCUP_STAGE_0 | BUTTERCUP_STAGE_1 | BUTTERCUP_STAGE_2 | BUTTERCUP
    )
}

/// Bonemeal advance (Minecraft parity). Bonemeal is the strong, recognisable
/// crop accelerator: a single application bumps the crop **1–2 stages** (seeded
/// jitter), versus the Spec-37 Fertiliser's flat +1. Returns the new block id,
/// or `None` if `block` isn't a crop or is already mature (so callers know not
/// to consume the bonemeal — no waste on a finished crop).
///
/// Pure + deterministic given `seed` (typically `tick ^ position-hash`) so the
/// outcome is testable and replay-stable.
pub fn bonemeal_advance(block: BlockId, seed: u64) -> Option<BlockId> {
    // First stage always applies (this is what makes a young crop jump).
    let mut next = next_stage(block)?;
    // ~40% of the time, a second stage lands too — the "bonemeal feels strong"
    // moment, while still leaving headroom so it isn't a guaranteed instant-grow.
    if seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) % 5 < 2
        && let Some(n) = next_stage(next) {
            next = n;
        }
    Some(next)
}

/// The hoe recognises an irrigation channel within four blocks.
fn water_within_radius(world: &World, x: i32, y: i32, z: i32) -> bool {
    for dz in -WATER_SEARCH_RADIUS..=WATER_SEARCH_RADIUS {
        for dx in -WATER_SEARCH_RADIUS..=WATER_SEARCH_RADIUS {
            if dx == 0 && dz == 0 {
                continue;
            }
            if world.get_block(x + dx, y, z + dz) == block::WATER {
                return true;
            }
            // Also check the row directly below — irrigation channels
            // often sit one block below the cropped tile.
            if world.get_block(x + dx, y - 1, z + dz) == block::WATER {
                return true;
            }
        }
    }
    false
}

/// The hoe reports water and rain separately from the light gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Conditions {
    TooDark,
    Ordinary,
    Watered,
}

pub(crate) fn conditions(world: &World, (x, y, z): (i32, i32, i32), raining: bool) -> Conditions {
    if world.effective_light_at(x, y, z) < 9 {
        Conditions::TooDark
    } else if raining || water_within_radius(world, x, y, z) {
        Conditions::Watered
    } else {
        Conditions::Ordinary
    }
}

/// Check the field only on a farm pass.
pub fn crops_should_advance(tick: u64) -> bool {
    tick != 0 && tick.is_multiple_of(FARM_SCAN_TICKS)
}

/// A later stage of the same crop keeps its duration, even when advanced
/// by fertiliser. A harvest, replacement or papyrus regrowth starts afresh.
pub(crate) fn cell_written(world: &mut World, cell: Cell, was: BlockId, now: BlockId) {
    if next_stage(now).is_some() {
        // A previous occupant (for example, a stair) can leave facing data.
        world.set_meta(cell, 0);
        if later_stage(was, now)
            && let Some(clock) = world.crop_clocks.get_mut(&cell)
        {
            clock.0 = (clock.0 & !31) | 1;
        } else {
            world.crop_clocks.insert(cell, PlantClock::planted(cell, world.total_ticks));
        }
    } else if next_stage(was).is_some() {
        world.crop_clocks.remove(&cell);
    }
}

/// Is `now` a later stage of the crop `was` (its growth, bone meal or fertiliser)?
pub(crate) fn later_stage(was: BlockId, now: BlockId) -> bool {
    let mut b = was;
    while let Some(n) = next_stage(b) {
        if n == now {
            return true;
        }
        b = n;
    }
    false
}

/// Set up the last check of a stage without running ten thousand game ticks
/// in tests of the machine cadence, broadcast and save paths.
#[cfg(test)]
pub(crate) fn prime_last_check(world: &mut World, cell: Cell) {
    let next = next_stage(world.get_block(cell.0, cell.1, cell.2)).unwrap();
    let clock = world.crop_clocks.entry(cell).or_insert_with(|| PlantClock::planted(cell, 0));
    clock.0 = (clock.0 & !31) | clock.quota(next);
}

/// Plain growth, no blight: the tests' entry point (the pass itself runs
/// [`advance_crops_blight`]).
#[cfg(test)]
pub fn advance_crops<I>(
    world: &mut World,
    tick: u64,
    crops: I,
) -> Vec<BlockChange>
where
    I: IntoIterator<Item = (i32, i32, i32)>,
{
    advance_crops_blight(world, tick, crops, None)
}

/// [`advance_crops`] with blight (living world Tier 2 S8): a crop that would
/// advance and stands in a monoculture of its own kind (`blight`, from
/// [`crate::blight::find_monocultures`]) rolls [`crate::blight::blight_roll`] and,
/// on a hit, becomes a Blighted Crop of its kind instead of advancing. `None`
/// (creative, a trial, a caller that does not want it) is plain growth.
pub fn advance_crops_blight<I>(
    world: &mut World,
    tick: u64,
    crops: I,
    blight: Option<&crate::blight::Monocultures>,
) -> Vec<BlockChange>
where
    I: IntoIterator<Item = (i32, i32, i32)>,
{
    let mut changes = Vec::new();
    if !crops_should_advance(tick) {
        return changes;
    }
    for cell @ (x, y, z) in crops {
        let blk = world.get_block(x, y, z);
        let Some(next) = next_stage(blk) else { continue };
        // Split a field across four passes. Neither the scan order nor the
        // number of plants in the world enters the duration or phase.
        let phase = position_roll(cell, 0) % 4;
        if tick % PLANT_CHECK_TICKS != phase * FARM_SCAN_TICKS || world.effective_light_at(x, y, z) < 9 {
            continue;
        }
        // Generated crops and pre-clock saves start at their existing stage.
        // Restore validates each clock against the saved block. Keep a
        // generated crop's column from its first check, before it changes stage.
        if !world.crop_clocks.contains_key(&cell) {
            let n = crate::chunk::CHUNK_SIZE as i32;
            if let Some(chunk) = world.get_chunk_mut(x.div_euclid(n), y.div_euclid(n), z.div_euclid(n)) {
                chunk.mark_persist();
            }
        }
        let clock = world.crop_clocks.entry(cell).or_insert_with(|| PlantClock::planted(cell, tick));
        if clock.step(next) {
            if let Some(m) = blight
                && let Some(kind) = crate::blight::crop_kind(world, x, y, z, blk)
                && m.dominant_at(x, z) == Some(kind)
                && crate::blight::blight_roll(x, y, z, tick)
            {
                changes.push(crate::blight::blight_cell(world, x, y, z, kind));
                continue;
            }
            // Tier 3 S9-6 — through the garden's hook: a crop that ripens in a Great Work's ring counts.
            crate::works::garden::grow_crop(world, (x, y, z), next, tick);
            changes.push(BlockChange { x, y, z, new_block: next, meta: 0 });
        }
    }
    changes
}

/// Picking ripe berries leaves the original rooted plant and its owner in place.
pub(crate) fn keeps_root(old: BlockId, new: BlockId) -> bool {
    old == BERRY_BUSH_3 && new == BERRY_BUSH_2
}

/// The plant cell clears above its soil, except for regrowing papyrus and berries.
pub struct CropBreakResult {
    pub replacement: BlockId,
    pub drops: Vec<crate::item::ItemStack>,
}

/// The player's tick and the cell position seed the harvest count.
pub fn crop_break(blk: BlockId, rng_seed: u64) -> Option<CropBreakResult> {
    use crate::item::{ItemStack, MaterialId};
    // Drop-count roll. Range is inclusive on both ends.
    fn roll(seed: u64, min: u8, max: u8) -> u8 {
        let span = (max - min + 1) as u64;
        min + ((seed.wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407)) % span) as u8
    }

    match blk {
        WHEAT_STAGE_3 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_material(MaterialId::Wheat, 1),
                ItemStack::new_material(MaterialId::WheatSeeds, roll(rng_seed, 1, 3)),
            ],
        }),
        CARROT_STAGE_3 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![ItemStack::new_material(MaterialId::Carrot, roll(rng_seed, 1, 4))],
        }),
        POTATO_STAGE_3 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![ItemStack::new_material(MaterialId::Potato, roll(rng_seed, 1, 4))],
        }),
        // Corn — mature drops 2–3 ears and 1–3 seeds (wheat-style
        // seed-on-harvest so the player can replant without grinding for
        // seeds the same way they would for wheat).
        CORN_STAGE_3 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_material(MaterialId::Corn, roll(rng_seed, 2, 3)),
                ItemStack::new_material(MaterialId::CornSeeds, roll(rng_seed, 1, 3)),
            ],
        }),
        // Spec 23 — Papyrus Reed. Sugarcane-style auto-regrow: the root
        // stays planted, the top resets to stage 0. Drops 1-2 reeds.
        // Distinct from the field crops (which clear to air and
        // require explicit replanting) — papyrus is "wild" so the
        // riverbank-harvest loop feels loose. See spec §"Why
        // sugarcane-style regrowth".
        PAPYRUS_STAGE_3 => Some(CropBreakResult {
            replacement: block::PAPYRUS_STAGE_0,
            drops: vec![ItemStack::new_material(MaterialId::PapyrusReed, roll(rng_seed, 1, 2))],
        }),
        // Spec 36 Phase 2 — mature fibre crops drop fibre + 1-2 seeds
        // (wheat-style self-sustaining), clear the plant cell.
        COTTON_STAGE_3 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_material(MaterialId::Cotton, 1),
                ItemStack::new_material(MaterialId::CottonSeeds, roll(rng_seed, 1, 2)),
            ],
        }),
        HEMP_STAGE_3 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_material(MaterialId::HempFibre, 1),
                ItemStack::new_material(MaterialId::HempSeeds, roll(rng_seed, 1, 2)),
            ],
        }),
        // Harvesting a flower leaves the ground below intact.
        CORNFLOWER => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_block(block::CORNFLOWER, 1),
                ItemStack::new_material(MaterialId::CornflowerSeeds, roll(rng_seed, 1, 2)),
            ],
        }),
        FIELD_POPPY => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_block(block::FIELD_POPPY, 1),
                ItemStack::new_material(MaterialId::FieldPoppySeeds, roll(rng_seed, 1, 2)),
            ],
        }),
        BUTTERCUP => Some(CropBreakResult {
            replacement: block::AIR,
            drops: vec![
                ItemStack::new_block(block::BUTTERCUP, 1),
                ItemStack::new_material(MaterialId::ButtercupSeeds, roll(rng_seed, 1, 2)),
            ],
        }),
        BERRY_BUSH_3 => Some(CropBreakResult {
            replacement: crate::crop_growth::berry_bush_after_harvest(),
            drops: vec![ItemStack::new_material(MaterialId::Berries, roll(rng_seed, 2, 3))],
        }),
        // Immature crops drop nothing — wasted growth.
        WHEAT_STAGE_0 | WHEAT_STAGE_1 | WHEAT_STAGE_2
        | CARROT_STAGE_0 | CARROT_STAGE_1 | CARROT_STAGE_2
        | POTATO_STAGE_0 | POTATO_STAGE_1 | POTATO_STAGE_2
        | CORN_STAGE_0 | CORN_STAGE_1 | CORN_STAGE_2
        | BERRY_BUSH_0 | BERRY_BUSH_1 | BERRY_BUSH_2
        | COTTON_STAGE_0 | COTTON_STAGE_1 | COTTON_STAGE_2
        | HEMP_STAGE_0 | HEMP_STAGE_1 | HEMP_STAGE_2
        // Spec 35 farmable-flower — half-grown flowers drop nothing.
        | CORNFLOWER_STAGE_0 | CORNFLOWER_STAGE_1 | CORNFLOWER_STAGE_2
        | FIELD_POPPY_STAGE_0 | FIELD_POPPY_STAGE_1 | FIELD_POPPY_STAGE_2
        | BUTTERCUP_STAGE_0 | BUTTERCUP_STAGE_1 | BUTTERCUP_STAGE_2
        // Immature papyrus also drops nothing; clear-cutting a
        // half-grown reed costs the root — no auto-regrow penalty.
        | PAPYRUS_STAGE_0 | PAPYRUS_STAGE_1 | PAPYRUS_STAGE_2 => Some(CropBreakResult {
            replacement: block::AIR,
            drops: Vec::new(),
        }),
        _ => None,
    }
}

#[cfg(test)]
thread_local! {
    /// Test-only: how many chunks the crop scan and the sapling scan walked cell
    /// by cell on this thread (a chunk the counters rule out is not walked).
    static CROP_CHUNKS_WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SAPLING_CHUNKS_WALKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Collect every crop position in the currently-loaded chunks. Helper for
/// the engine's per-tick growth pass.
#[cfg(test)]
pub fn collect_crop_positions(world: &World) -> Vec<(i32, i32, i32)> {
    scan_crops(world).0
}

/// One scan of the loaded chunks for the farming pass: every crop position, and
/// every Blighted Crop (Tier 2 S8). One walk, not two: the scan is O(loaded
/// volume).
fn scan_crops(world: &World) -> (Vec<(i32, i32, i32)>, Vec<(i32, i32, i32)>) {
    let mut crops = Vec::new();
    let mut blighted = Vec::new();
    // Only the chunks whose maintained counters say they hold a crop or a
    // blighted crop: the rest are not read cell by cell.
    for ((cx, cy, cz), chunk) in world.chunks_with_crops() {
        #[cfg(test)]
        CROP_CHUNKS_WALKED.with(|c| c.set(c.get() + 1));
        for ly in 0..crate::chunk::CHUNK_SIZE {
            for lz in 0..crate::chunk::CHUNK_SIZE {
                for lx in 0..crate::chunk::CHUNK_SIZE {
                    let blk = chunk.get(lx, ly, lz);
                    let is_blight = blk == block::BLIGHTED_CROP;
                    if is_blight || is_crop(blk) {
                        let wx = cx * crate::chunk::CHUNK_SIZE as i32 + lx as i32;
                        let wy = cy * crate::chunk::CHUNK_SIZE as i32 + ly as i32;
                        let wz = cz * crate::chunk::CHUNK_SIZE as i32 + lz as i32;
                        if is_blight {
                            blighted.push((wx, wy, wz));
                        } else {
                            crops.push((wx, wy, wz));
                        }
                    }
                }
            }
        }
    }
    (crops, blighted)
}

/// One-in-N chance per growth scan for a planted sapling to become a tree
/// (~10 s per scan on the base cadence → ~5 min average).
const SAPLING_GROW_ONE_IN: u64 = 30;

/// Saplings roll to grow every 200 ticks: [`advance_saplings`] is inert on any other tick,
/// so [`tick_growth`] does not even collect them then.
fn saplings_should_advance(tick: u64) -> bool {
    tick != 0 && tick.is_multiple_of(SAPLING_SCAN_TICKS)
}

/// Scan loaded chunks for planted sapling blocks (2026-07-04).
pub fn collect_sapling_positions(world: &World) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    for ((cx, cy, cz), chunk) in world.chunks_with_saplings() {
        #[cfg(test)]
        SAPLING_CHUNKS_WALKED.with(|c| c.set(c.get() + 1));
        for ly in 0..crate::chunk::CHUNK_SIZE {
            for lz in 0..crate::chunk::CHUNK_SIZE {
                for lx in 0..crate::chunk::CHUNK_SIZE {
                    if crate::block::is_sapling_block(chunk.get(lx, ly, lz)) {
                        out.push((
                            cx * crate::chunk::CHUNK_SIZE as i32 + lx as i32,
                            cy * crate::chunk::CHUNK_SIZE as i32 + ly as i32,
                            cz * crate::chunk::CHUNK_SIZE as i32 + lz as i32,
                        ));
                    }
                }
            }
        }
    }
    out
}

fn position_roll((x, y, z): Cell, tick: u64) -> u64 {
    // Full avalanche mix — a plain xor of position and tick keeps the
    // tick's parity (cadence ticks are always even) and can make the
    // modulo unreachable. Murmur-style finalizer avoids that trap.
    let mut h = (x as u64 & 0xFFFF)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((z as u64 & 0xFFFF) << 20)
        .wrapping_add(y as u64)
        ^ tick.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    h
}

/// Advance planted saplings (2026-07-04): on the growth cadence, each sapling
/// rolls a deterministic position+tick hash; a hit replaces it with its
/// species' REAL worldgen tree (`tree_shapes::place_tree` — same shapes, same
/// canopy rules). Light ≥ 9 gate matches crops. Tree blocks are only written
/// into AIR (and the sapling's own cell), so a house next to the sapling
/// never gets overwritten. Returns every mutated cell for re-mesh/broadcast.
pub fn advance_saplings(
    world: &mut World,
    tick: u64,
    seed: u32,
    saplings: Vec<(i32, i32, i32)>,
) -> Vec<(i32, i32, i32)> {
    let mut dirty = Vec::new();
    if !saplings_should_advance(tick) {
        return dirty;
    }
    for (x, y, z) in saplings {
        let blk = world.get_block(x, y, z);
        let Some(species) = crate::block::species_for_sapling(blk) else { continue };
        if world.effective_light_at(x, y, z) < 9 {
            continue;
        }
        let h = position_roll((x, y, z), tick);
        if !h.is_multiple_of(SAPLING_GROW_ONE_IN) {
            continue;
        }
        // Grow: the sapling sits at surface+1, so place_tree's blocks
        // (surface + 1 + dy) land exactly on the sapling column.
        // Tier 3 S9-6 — a Great Work's garden takes the sapling's planter BEFORE the cell is cleared.
        let planter = crate::works::garden::sapling_grows(world, (x, y, z), tick);
        let from = dirty.len();
        world.set_block(x, y, z, crate::block::AIR);
        // Tier 3 S3 (T §5.2, §6.2) — a grown tree is natural, whoever planted its sapling: the
        // cell loses its placed bit, its author and its free bit explicitly (writing air over the
        // sapling clears the author but not the bit), and so does every cell the tree is written
        // into, so a tree grown from a planted sapling is one a Sawmill may fell.
        make_natural(world, (x, y, z));
        dirty.push((x, y, z));
        for tb in crate::tree_shapes::place_tree(species, x, z, seed) {
            let (bx, by, bz) = (x + tb.dx, y + tb.dy, z + tb.dz);
            // Never into a column that is not present (Phase B1 review): a
            // canopy block there conjured a chunk its generation then skipped.
            if world.is_column_present_at(bx, bz) && world.get_block(bx, by, bz) == crate::block::AIR {
                world.set_block(bx, by, bz, tb.id);
                make_natural(world, (bx, by, bz));
                dirty.push((bx, by, bz));
            }
        }
        // Tier 3 S9-6 — each ring column this tree tops is grown (by the column, wherever the trunk stands), with the
        // planter each Work recorded for the sapling.
        crate::works::garden::tree_grew(world, &dirty[from..], planter, tick);
    }
    dirty
}

/// Tier 3 S3 (T §5.2, §6.2) — the cell a sapling's growth writes becomes natural: its placed bit, its
/// recorded author (`set_placed(false)` drops both) and its free bit all go.
fn make_natural(world: &mut World, (x, y, z): (i32, i32, i32)) {
    world.set_placed(x, y, z, false);
    world.clear_free_cell(x, y, z);
}

/// What one [`tick_growth`] pass changed.
#[derive(Debug, Default)]
pub struct GrowthTick {
    /// Crops that advanced a stage (already applied to the world).
    pub crop_changes: Vec<BlockChange>,
    /// Every cell a growing sapling touched (the sapling cell + its new tree).
    /// Raw cells, not `BlockChange`s: the caller reads the settled block (and
    /// its meta) off the world when it broadcasts.
    pub grown_cells: Vec<(i32, i32, i32)>,
}

/// The farming growth pass (Spec 16 crops + 2026-07-04 saplings), shared by the
/// client loop and the dedicated server (T1-3, 2026-10-05) so neither forks the
/// cadence or the scan. Hoists the [`crops_should_advance`] gate BEFORE the
/// scans: growth only fires on one tick in 100 (engine audit 2026-06-04, B). The
/// scans read cell by cell only the chunks whose maintained counters (`Chunk`:
/// crops, blighted crops, saplings) say they hold something, and the sapling
/// scan runs only on the 200-tick passes that advance saplings. Deterministic: crops advance on the tick cadence + light gate,
/// saplings on a position+tick hash — no RNG state to share.
///
/// `blight` (living world Tier 2 S8, `blight::allowed`: not creative, not in a
/// trial) turns on the monoculture roll and the spread. Blight is judged on the
/// pass's own scan, so a crop blighted this pass spreads from the next one.
pub fn tick_growth(world: &mut World, tick: u64, seed: u32, blight: bool) -> GrowthTick {
    if !crops_should_advance(tick) {
        return GrowthTick::default();
    }
    let (crop_positions, blighted) = scan_crops(world);
    let monocultures = blight.then(|| crate::blight::find_monocultures(world, &crop_positions));
    let mut crop_changes = advance_crops_blight(world, tick, crop_positions, monocultures.as_ref());
    if blight {
        crop_changes.extend(crate::blight::spread(world, tick, blighted));
    }
    // `advance_saplings` acts only on the base cadence (every 200 ticks), so the
    // intervening farm passes skip the sapling scan.
    let saplings = if saplings_should_advance(tick) { collect_sapling_positions(world) } else { Vec::new() };
    let grown_cells = advance_saplings(world, tick, seed, saplings);
    GrowthTick { crop_changes, grown_cells }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walked() -> (usize, usize) {
        (CROP_CHUNKS_WALKED.with(|c| c.get()), SAPLING_CHUNKS_WALKED.with(|c| c.get()))
    }

    fn reset_walked() {
        CROP_CHUNKS_WALKED.with(|c| c.set(0));
        SAPLING_CHUNKS_WALKED.with(|c| c.set(0));
    }

    /// Lots of ground, and the farming blocks in a few chunks only:
    /// crops in two, a blighted crop in one, saplings in two (one shared with a
    /// crop), over negative and positive coordinates.
    fn scattered_farm_world() -> World {
        let mut w = World::new();
        // 40 chunks of plain stone that hold nothing the scans look for.
        for cx in -5..5 {
            for cz in -2..2 {
                w.set_block(cx * 16 + 3, 64, cz * 16 + 3, block::STONE);
            }
        }
        let mut lit = |w: &mut World, x: i32, y: i32, z: i32, id: BlockId| {
            w.set_block(x, y, z, id);
            w.set_sky_light_at(x, y, z, 15);
        };
        // Crops: chunk (0,4,0) and chunk (-1,4,-1).
        for i in 0..9 {
            lit(&mut w, i, 64, 0, WHEAT_STAGE_0);
            lit(&mut w, i, 64, 2, CARROT_STAGE_1);
        }
        lit(&mut w, -3, 64, -4, POTATO_STAGE_2);
        lit(&mut w, -4, 65, -5, PAPYRUS_STAGE_0);
        // A blighted crop in its own chunk.
        lit(&mut w, 40, 64, 40, block::BLIGHTED_CROP);
        // Saplings: one in a chunk with a crop, two elsewhere.
        lit(&mut w, 5, 64, 5, block::SAPLING_OAK);
        lit(&mut w, -33, 70, 20, block::SAPLING_BIRCH);
        lit(&mut w, -34, 70, 21, block::SAPLING_SPRUCE);
        w
    }

    #[test]
    fn the_farming_scans_walk_only_chunks_that_hold_what_they_look_for() {
        let w = scattered_farm_world();
        assert!(w.iter_chunks().count() >= 40, "the world has many chunks to skip");
        reset_walked();
        let (crops, blighted) = scan_crops(&w);
        let (crop_chunks, _) = walked();
        assert_eq!(crops.len(), 9 + 9 + 2, "every crop is still found");
        assert_eq!(blighted, vec![(40, 64, 40)]);
        // (0,4,0) holds wheat and carrots; (-1,4,-1) the potato and the reed;
        // (2,4,2) the blighted crop.
        assert_eq!(crop_chunks, 3, "only chunks with a crop or a blighted crop are walked");
        reset_walked();
        let saplings = collect_sapling_positions(&w);
        let (_, sapling_chunks) = walked();
        assert_eq!(saplings.len(), 3);
        assert_eq!(sapling_chunks, 2, "only chunks with a sapling are walked");
    }

    #[test]
    fn tick_growth_collects_saplings_only_on_the_passes_that_advance_them() {
        let mut w = scattered_farm_world();
        reset_walked();
        // Tick 100 is a farm pass: crops advance, saplings do not.
        let _ = tick_growth(&mut w, FARM_SCAN_TICKS, 7, false);
        let (crop_chunks, sapling_chunks) = walked();
        assert!(crop_chunks > 0, "the crop scan ran");
        assert_eq!(sapling_chunks, 0, "no sapling scan on a pass that cannot grow one");
        reset_walked();
        let _ = tick_growth(&mut w, SAPLING_SCAN_TICKS, 7, false);
        assert_eq!(walked().1, 2, "the 200-tick pass scans the sapling chunks");
    }

    /// Same growth, using full walks of every chunk instead of chunk counters.
    fn full_walk_growth(world: &mut World, tick: u64, seed: u32, blight: bool) -> (Vec<BlockChange>, Vec<(i32, i32, i32)>) {
        if !crops_should_advance(tick) {
            return (Vec::new(), Vec::new());
        }
        let cs = crate::chunk::CHUNK_SIZE as i32;
        let (mut crops, mut blighted, mut saplings) = (Vec::new(), Vec::new(), Vec::new());
        let mut keys: Vec<_> = world.iter_chunks().map(|(k, _)| k).collect();
        keys.sort_unstable();
        for (cx, cy, cz) in keys {
            for ly in 0..cs {
                for lz in 0..cs {
                    for lx in 0..cs {
                        let (x, y, z) = (cx * cs + lx, cy * cs + ly, cz * cs + lz);
                        let b = world.get_block(x, y, z);
                        if b == block::BLIGHTED_CROP {
                            blighted.push((x, y, z));
                        } else if is_crop(b) {
                            crops.push((x, y, z));
                        }
                        if crate::block::is_sapling_block(b) {
                            saplings.push((x, y, z));
                        }
                    }
                }
            }
        }
        let monocultures = blight.then(|| crate::blight::find_monocultures(world, &crops));
        let mut changes = advance_crops_blight(world, tick, crops, monocultures.as_ref());
        if blight {
            changes.extend(crate::blight::spread(world, tick, blighted));
        }
        let grown = advance_saplings(world, tick, seed, saplings);
        (changes, grown)
    }

    fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
        v.sort();
        v
    }

    #[test]
    fn a_scattered_farm_grows_exactly_as_the_full_walk_grew_it() {
        let mut a = scattered_farm_world();
        let mut b = scattered_farm_world();
        // A 12 x 8 wheat field in one region, so the blight roll has a monoculture to find.
        for x in 100..112 {
            for z in 100..108 {
                for w in [&mut a, &mut b] {
                    w.set_block(x, 64, z, WHEAT_STAGE_0);
                    w.set_sky_light_at(x, 64, z, 15);
                }
            }
        }
        let mut grew = 0usize;
        for pass in 1..=80u64 {
            let tick = pass * 100;
            let new = tick_growth(&mut a, tick, 11, true);
            let (old_changes, old_grown) = full_walk_growth(&mut b, tick, 11, true);
            let key = |c: &BlockChange| (c.x, c.y, c.z, c.new_block, c.meta);
            assert_eq!(
                sorted(new.crop_changes.iter().map(key).collect()),
                sorted(old_changes.iter().map(key).collect()),
                "tick {tick}: crop changes differ"
            );
            assert_eq!(sorted(new.grown_cells), sorted(old_grown), "tick {tick}: grown cells differ");
            grew += new.crop_changes.len();
        }
        assert!(grew > 20, "the farm actually grew ({grew} changes)");
        for x in -40..120 {
            for z in -40..120 {
                for y in 62..100 {
                    assert_eq!(a.get_block(x, y, z), b.get_block(x, y, z), "world differs at ({x},{y},{z})");
                }
            }
        }
    }

    #[test]
    fn tick_growth_is_inert_off_cadence_and_only_broadcasts_stage_changes() {
        let mut world = World::new();
        let cell = (0, 70, 0);
        world.set_block(0, 70, 0, WHEAT_STAGE_0);
        world.set_sky_light_at(0, 70, 0, 15);
        let before = world.crop_clocks[&cell];
        let off = tick_growth(&mut world, FARM_SCAN_TICKS - 1, 7, false);
        assert!(off.crop_changes.is_empty() && off.grown_cells.is_empty());
        assert_eq!(world.crop_clocks[&cell], before);
        let mut changes = Vec::new();
        for pass in 1..=300 {
            changes.extend(tick_growth(&mut world, pass * FARM_SCAN_TICKS, 7, false).crop_changes);
            assert_eq!(world.meta_at(0, 70, 0), 0);
        }
        assert_eq!(changes.iter().map(|c| (c.new_block, c.meta)).collect::<Vec<_>>(),
            [(WHEAT_STAGE_1, 0), (WHEAT_STAGE_2, 0), (WHEAT_STAGE_3, 0)]);
        assert!(world.crop_clocks.is_empty());
    }

    #[test]
    fn sapling_grows_into_its_species_tree() {
        let mut w = World::new();
        for x in -8..=8 {
            for z in -8..=8 {
                w.set_block(x, 20, z, crate::block::GRASS);
            }
        }
        w.set_block(0, 21, 0, crate::block::SAPLING_BIRCH);
        // Daylight: no sky-light computed in a hand-built world, so torch it.
        // effective_light_at reads the light grid; hand-set block light high.
        w.set_block_light_at(0, 21, 0, 15);
        // Sweep ticks on the cadence until the deterministic roll lands.
        let saplings = vec![(0, 21, 0)];
        let mut grown = Vec::new();
        for k in 1..400u64 {
            let t = k * SAPLING_SCAN_TICKS;
            grown = advance_saplings(&mut w, t, 7, saplings.clone());
            if !grown.is_empty() {
                break;
            }
        }
        assert!(!grown.is_empty(), "the roll must land within 400 scans");
        assert_ne!(
            w.get_block(0, 21, 0),
            crate::block::SAPLING_BIRCH,
            "sapling consumed"
        );
        // A birch trunk grew on the sapling column.
        assert_eq!(w.get_block(0, 21, 0), crate::block::BIRCH_LOG, "birch trunk base");
    }

    /// Phase B1 review — a sapling on a loaded column's edge grows its tree
    /// only inside present columns: a canopy block written into a column that
    /// was never loaded conjured a non-empty chunk there, which that column's
    /// own generation then skipped (a slice of missing terrain).
    #[test]
    fn a_tree_never_grows_into_a_column_that_is_not_loaded() {
        let mut w = World::new();
        for x in 0..16 {
            for z in 0..16 {
                w.set_block(x, 20, z, crate::block::GRASS);
            }
        }
        let at = (15, 21, 8); // east edge of column (0, 0); (1, 0) never loaded
        w.set_block(at.0, at.1, at.2, crate::block::SAPLING_OAK);
        w.set_block_light_at(at.0, at.1, at.2, 15);
        let mut grown = Vec::new();
        for k in 1..400u64 {
            grown = advance_saplings(&mut w, k * SAPLING_SCAN_TICKS, 7, vec![at]);
            if !grown.is_empty() {
                break;
            }
        }
        assert!(!grown.is_empty(), "the roll must land within 400 scans");
        assert_eq!(w.get_block(at.0, at.1, at.2), crate::block::OAK_LOG, "the trunk grew");
        assert!(
            grown.iter().all(|&(x, _, _)| x < 16),
            "every grown cell is inside the present column: {grown:?}"
        );
        assert!(
            !(0..=crate::world::MAX_CHUNK_Y).any(|cy| w.has_chunk(1, cy, 0)),
            "nothing was written into the never-loaded column"
        );
    }

    #[test]
    fn dark_sapling_never_grows() {
        let mut w = World::new();
        w.set_block(0, 20, 0, crate::block::GRASS);
        w.set_block(0, 21, 0, crate::block::SAPLING_OAK);
        // No light set → effective light 0 (underground vibes).
        for k in 1..200u64 {
            let t = k * SAPLING_SCAN_TICKS;
            let grown = advance_saplings(&mut w, t, 7, vec![(0, 21, 0)]);
            assert!(grown.is_empty(), "no growth in the dark (light gate)");
        }
        assert_eq!(w.get_block(0, 21, 0), crate::block::SAPLING_OAK);
    }

    #[test]
    fn crops_should_advance_fires_only_on_the_growth_cadence() {
        // The hoisted scan-gate must fire exactly when advance_crops would do
        // work; an off-cadence skip would silently drop growth (engine audit B).
        assert!(!crops_should_advance(0), "tick 0 never grows");
        assert!(crops_should_advance(SAPLING_SCAN_TICKS), "saplings and crops share this pass");
        assert!(crops_should_advance(FARM_SCAN_TICKS), "farm cadence (100)");
        assert!(crops_should_advance(2 * SAPLING_SCAN_TICKS), "later multiple");
        assert!(!crops_should_advance(50), "off-cadence");
        assert!(!crops_should_advance(101), "off-cadence");
        assert!(!crops_should_advance(199), "off-cadence");
    }

    #[test]
    fn picking_berries_leaves_a_living_bush_with_one_stage_to_regrow() {
        let ripe = crop_break(BERRY_BUSH_3, 7).unwrap();
        assert_eq!(ripe.replacement, BERRY_BUSH_2);
        assert!(keeps_root(BERRY_BUSH_3, ripe.replacement));
        assert!(!keeps_root(BERRY_BUSH_2, block::AIR));
        assert_eq!(next_stage(ripe.replacement), Some(BERRY_BUSH_3));
        assert_eq!(ripe.drops[0].item, crate::item::Item::Material(crate::item::MaterialId::Berries));
        assert!((2..=3).contains(&ripe.drops[0].count));
        let cleared = crop_break(BERRY_BUSH_2, 7).unwrap();
        assert_eq!(cleared.replacement, block::AIR);
        assert!(cleared.drops.is_empty());
    }

    #[test]
    fn ripe_corn_yields_two_or_three_ears_and_replanting_seed() {
        use crate::item::{Item, MaterialId};
        let mut seen = [false; 2];
        for seed in 0..32 {
            let crop = crop_break(CORN_STAGE_3, seed).unwrap();
            assert_eq!(crop.drops[0].item, Item::Material(MaterialId::Corn));
            assert_eq!(crop.drops[1].item, Item::Material(MaterialId::CornSeeds));
            assert!((1..=3).contains(&crop.drops[1].count));
            assert!((2..=3).contains(&crop.drops[0].count));
            seen[(crop.drops[0].count - 2) as usize] = true;
        }
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn next_stage_progresses_wheat_carrot_potato() {
        // Spec 35 farmable-flower — stage 2 graduates to the wild-form
        // mature block (id 131-133), not a new "stage 3".
        assert_eq!(next_stage(CORNFLOWER_STAGE_0), Some(CORNFLOWER_STAGE_1));
        assert_eq!(next_stage(CORNFLOWER_STAGE_2), Some(CORNFLOWER));
        assert_eq!(next_stage(CORNFLOWER), None,
            "wild-form mature flower is the terminal stage");
        assert_eq!(next_stage(FIELD_POPPY_STAGE_2), Some(FIELD_POPPY));
        assert_eq!(next_stage(BUTTERCUP_STAGE_2), Some(BUTTERCUP));
        assert_eq!(next_stage(WHEAT_STAGE_0), Some(WHEAT_STAGE_1));
        assert_eq!(next_stage(WHEAT_STAGE_1), Some(WHEAT_STAGE_2));
        assert_eq!(next_stage(WHEAT_STAGE_2), Some(WHEAT_STAGE_3));
        assert_eq!(next_stage(WHEAT_STAGE_3), None);
        assert_eq!(next_stage(CARROT_STAGE_0), Some(CARROT_STAGE_1));
        assert_eq!(next_stage(CARROT_STAGE_3), None);
        assert_eq!(next_stage(POTATO_STAGE_2), Some(POTATO_STAGE_3));
        assert_eq!(next_stage(POTATO_STAGE_3), None);
    }

    #[test]
    fn next_stage_progresses_papyrus() {
        // Spec 23: papyrus rides the same 4-stage ladder.
        assert_eq!(next_stage(PAPYRUS_STAGE_0), Some(PAPYRUS_STAGE_1));
        assert_eq!(next_stage(PAPYRUS_STAGE_1), Some(PAPYRUS_STAGE_2));
        assert_eq!(next_stage(PAPYRUS_STAGE_2), Some(PAPYRUS_STAGE_3));
        assert_eq!(next_stage(PAPYRUS_STAGE_3), None);
    }

    #[test]
    fn is_crop_recognises_papyrus_stages() {
        for id in PAPYRUS_STAGE_0..=PAPYRUS_STAGE_3 {
            assert!(is_crop(id), "papyrus stage {id} should register as a crop");
        }
    }

    #[test]
    fn next_stage_returns_none_for_non_crop() {
        assert_eq!(next_stage(block::AIR), None);
        assert_eq!(next_stage(block::DIRT), None);
        assert_eq!(next_stage(block::TILLED_SOIL), None);
        assert_eq!(next_stage(block::STONE), None);
    }

    #[test]
    fn bonemeal_advances_young_crop_at_least_one_stage() {
        // Across many seeds, bonemeal on a stage-0 crop always lands on
        // stage 1 or 2 (never stays at 0, never overshoots past mature).
        let mut saw_one = false;
        let mut saw_two = false;
        for seed in 0..200u64 {
            let r = bonemeal_advance(WHEAT_STAGE_0, seed).expect("crop advances");
            assert!(r == WHEAT_STAGE_1 || r == WHEAT_STAGE_2, "seed {seed} -> {r}");
            saw_one |= r == WHEAT_STAGE_1;
            saw_two |= r == WHEAT_STAGE_2;
        }
        assert!(saw_one && saw_two, "bonemeal should sometimes +1 and sometimes +2");
    }

    #[test]
    fn bonemeal_never_overshoots_mature() {
        // One stage off mature: at most reaches mature, never past it.
        for seed in 0..50u64 {
            let r = bonemeal_advance(WHEAT_STAGE_2, seed).expect("advances");
            assert_eq!(r, WHEAT_STAGE_3, "from STAGE_2 the only next is mature");
        }
    }

    #[test]
    fn bonemeal_is_noop_on_mature_or_non_crop() {
        // Mature crop + non-crop both return None so the caller doesn't
        // waste a bonemeal on something it can't grow.
        assert_eq!(bonemeal_advance(WHEAT_STAGE_3, 7), None);
        assert_eq!(bonemeal_advance(block::STONE, 7), None);
        assert_eq!(bonemeal_advance(block::TILLED_SOIL, 7), None);
    }

    #[test]
    fn is_crop_recognises_all_12_stages_and_nothing_else() {
        for id in WHEAT_STAGE_0..=POTATO_STAGE_3 {
            assert!(is_crop(id), "id {id} should be a crop");
        }
        assert!(!is_crop(block::DIRT));
        assert!(!is_crop(block::TILLED_SOIL));
        assert!(!is_crop(block::WATER));
        // Spec 23: papyrus tiles are crops too (so the chunk-iteration
        // path that calls is_crop picks them up for the growth tick).
        assert!(!is_crop(block::AIR));
        assert!(!is_crop(block::SAND));
    }

    #[test]
    fn every_crop_ripens_in_fifteen_to_twenty_five_minutes_wet_or_dry() {
        let mut world = World::new();
        let starts = [BERRY_BUSH_0, WHEAT_STAGE_0, CARROT_STAGE_0, POTATO_STAGE_0, CORN_STAGE_0, PAPYRUS_STAGE_0,
            COTTON_STAGE_0, HEMP_STAGE_0, CORNFLOWER_STAGE_0, FIELD_POPPY_STAGE_0, BUTTERCUP_STAGE_0];
        let mut durations = std::collections::BTreeSet::new();
        for (i, start) in starts.into_iter().enumerate() {
            let x = i as i32;
            let cell = (x, 70, -1);
            for wet in [false, true] {
                world.set_block(x, 69, 0, if wet { block::WATER } else { block::AIR });
                // Exercise both edges of the planting window and all eight durations.
                let phase = (position_roll(cell, 0) % 4 + 4) * FARM_SCAN_TICKS;
                for sow in [phase - PLANT_CHECK_TICKS, phase - 1, phase] {
                    for band in 0..8u8 {
                        world.set_block(x, 70, -1, start);
                        world.set_sky_light_at(x, 70, -1, 15);
                        world.crop_clocks.insert(cell, PlantClock((band << 5) | 1));
                        let mut stages = Vec::new();
                        for tick in (sow + 1..=sow + 25 * 1200).filter(|t| crops_should_advance(*t)) {
                            if !advance_crops(&mut world, tick, [cell]).is_empty() {
                                stages.push(tick - sow);
                            }
                        }
                        assert_eq!(stages.len(), 3, "{start} {wet} {sow} {band}");
                        assert!((15 * 1200..=25 * 1200).contains(&stages[2]));
                        assert!(stages[0] < stages[1] && stages[1] < stages[2]);
                        durations.insert(stages[2]);
                        assert!(world.crop_clocks.is_empty());
                    }
                }
                world.set_block(x, 69, 0, block::AIR);
            }
        }
        assert!(durations.contains(&(15 * 1200 + 1)) && durations.contains(&(25 * 1200)));
    }

    #[test]
    fn generated_crop_keeps_its_column_before_the_first_stage_change() {
        let mut w = World::new();
        let cell = (5, 70, -1);
        w.with_worldgen(|w| w.set_block(5, 70, -1, WHEAT_STAGE_0));
        w.set_block_light_at(5, 70, -1, 9);
        assert_eq!(w.saved_chunks().count(), 0);
        for pass in 1..=4 {
            assert!(advance_crops(&mut w, FARM_SCAN_TICKS * pass, [cell]).is_empty());
        }
        assert!(w.crop_clocks.contains_key(&cell));
        assert!(w.saved_chunks().any(|(key, _)| key == (0, 4, -1)));
    }

    #[test]
    fn darkness_pauses_the_same_clock_and_replanting_rolls_again() {
        let mut w = World::new();
        let cell = (5, 70, -1);
        for (seed, ripe, replacement) in [
            (WHEAT_STAGE_0, WHEAT_STAGE_3, block::AIR),
            (PAPYRUS_STAGE_0, PAPYRUS_STAGE_3, PAPYRUS_STAGE_0),
        ] {
            let mut rolls = std::collections::BTreeSet::new();
            for tick in 1..=32 {
                w.total_ticks = tick;
                w.set_block(5, 70, -1, seed);
                let clock = w.crop_clocks[&cell];
                rolls.insert(clock.byte());
                w.set_sky_light_at(5, 70, -1, 0);
                w.set_block_light_at(5, 70, -1, 8);
                for pass in 1..=4 {
                    assert!(advance_crops(&mut w, FARM_SCAN_TICKS * pass, [cell]).is_empty());
                }
                assert_eq!(w.crop_clocks[&cell], clock);
                w.set_block_light_at(5, 70, -1, 9);
                for pass in 5..=8 {
                    assert!(advance_crops(&mut w, FARM_SCAN_TICKS * pass, [cell]).is_empty());
                }
                assert_eq!(w.crop_clocks[&cell].byte(), clock.byte() + 1);
                w.set_block(5, 70, -1, ripe);
                assert!(w.crop_clocks.is_empty());
                w.set_block(5, 70, -1, replacement);
            }
            assert!(rolls.len() >= 6, "replantings should vary: {rolls:?}");
        }
    }

    #[test]
    fn mature_crop_never_advances() {
        let mut world = World::new();
        world.set_block(0, 70, 0, WHEAT_STAGE_3); world.set_sky_light_at(0, 70, 0, 15);
        world.set_block(2, 70, 0, block::WATER);
        let changes = advance_crops(&mut world, 200, [(0, 70, 0)]);
        assert!(changes.is_empty());
        assert_eq!(world.get_block(0, 70, 0), WHEAT_STAGE_3);
    }

    #[test]
    fn tick_zero_does_not_fire() {
        // Guard against the modulo-zero false positive at startup.
        let mut world = World::new();
        world.set_block(0, 70, 0, WHEAT_STAGE_0); world.set_sky_light_at(0, 70, 0, 15);
        let changes = advance_crops(&mut world, 0, [(0, 70, 0)]);
        assert!(changes.is_empty());
    }

    #[test]
    fn mature_wheat_clears_the_plant_cell_with_wheat_and_seeds() {
        let result = crop_break(WHEAT_STAGE_3, 1234).expect("mature wheat must break");
        assert_eq!(result.replacement, block::AIR);
        assert_eq!(result.drops.len(), 2);
        match &result.drops[0].item {
            crate::item::Item::Material(m) => {
                assert!(matches!(m, crate::item::MaterialId::Wheat));
                assert_eq!(result.drops[0].count, 1);
            }
            _ => panic!("expected wheat material drop"),
        }
        match &result.drops[1].item {
            crate::item::Item::Material(m) => {
                assert!(matches!(m, crate::item::MaterialId::WheatSeeds));
                let n = result.drops[1].count;
                assert!((1..=3).contains(&n), "seed count {n} out of [1,3]");
            }
            _ => panic!("expected seed material drop"),
        }
    }

    #[test]
    fn mature_carrot_drops_carrots_only() {
        let result = crop_break(CARROT_STAGE_3, 42).expect("mature carrot must break");
        assert_eq!(result.replacement, block::AIR);
        assert_eq!(result.drops.len(), 1);
        match &result.drops[0].item {
            crate::item::Item::Material(m) => {
                assert!(matches!(m, crate::item::MaterialId::Carrot));
                let n = result.drops[0].count;
                assert!((1..=4).contains(&n), "carrot count {n} out of [1,4]");
            }
            _ => panic!("expected carrot drop"),
        }
    }

    #[test]
    fn mature_potato_drops_potatoes_only() {
        let result = crop_break(POTATO_STAGE_3, 7).expect("mature potato must break");
        assert_eq!(result.replacement, block::AIR);
        assert_eq!(result.drops.len(), 1);
        let n = result.drops[0].count;
        assert!((1..=4).contains(&n));
    }

    #[test]
    fn immature_crops_break_to_air_with_no_drops() {
        for stage in [
            WHEAT_STAGE_0, WHEAT_STAGE_1, WHEAT_STAGE_2,
            CARROT_STAGE_0, CARROT_STAGE_1, CARROT_STAGE_2,
            POTATO_STAGE_0, POTATO_STAGE_1, POTATO_STAGE_2,
        ] {
            let result = crop_break(stage, 0).expect("immature crop must break");
            assert_eq!(result.replacement, block::AIR);
            assert!(result.drops.is_empty(), "stage {stage} should drop nothing");
        }
    }

    #[test]
    fn mature_papyrus_drops_one_or_two_reeds_and_replants_in_place() {
        // Spec 23: sugarcane-style auto-regrow. The mature block
        // resets to PAPYRUS_STAGE_0 (root keeps growing) and drops
        // 1-2 reed materials.
        let result = crop_break(PAPYRUS_STAGE_3, 99).expect("mature papyrus must break");
        assert_eq!(result.replacement, PAPYRUS_STAGE_0);
        assert_eq!(result.drops.len(), 1);
        match &result.drops[0].item {
            crate::item::Item::Material(crate::item::MaterialId::PapyrusReed) => {}
            other => panic!("expected PapyrusReed drop, got {:?}", other),
        }
        let n = result.drops[0].count;
        assert!((1..=2).contains(&n), "reed count {n} out of [1, 2]");
    }

    #[test]
    fn papyrus_drop_count_is_deterministic_for_same_seed() {
        let a = crop_break(PAPYRUS_STAGE_3, 555).unwrap();
        let b = crop_break(PAPYRUS_STAGE_3, 555).unwrap();
        assert_eq!(a.drops[0].count, b.drops[0].count);
    }

    #[test]
    fn immature_papyrus_breaks_to_air_with_no_drops() {
        // Same penalty as the other field crops — clear-cutting an
        // immature reed costs the root.
        for stage in [PAPYRUS_STAGE_0, PAPYRUS_STAGE_1, PAPYRUS_STAGE_2] {
            let result = crop_break(stage, 0).expect("immature papyrus must break");
            assert_eq!(result.replacement, block::AIR);
            assert!(result.drops.is_empty(), "papyrus stage {stage} should drop nothing");
        }
    }

    #[test]
    fn crop_break_returns_none_for_non_crops() {
        for blk in [block::AIR, block::DIRT, block::TILLED_SOIL, block::STONE] {
            assert!(crop_break(blk, 0).is_none(), "non-crop {blk} should be None");
        }
    }

    #[test]
    fn crop_break_drop_count_is_deterministic_for_same_seed() {
        // Re-running with the same seed must produce the same drop count.
        let a = crop_break(CARROT_STAGE_3, 555).unwrap();
        let b = crop_break(CARROT_STAGE_3, 555).unwrap();
        assert_eq!(a.drops[0].count, b.drops[0].count);
    }

    #[test]
    fn a_field_staggers_without_changing_the_clock_of_a_plant_grown_alone() {
        let mut field = World::new();
        let mut lone = World::new();
        for x in 0..64 {
            field.set_block(x, 70, 0, WHEAT_STAGE_0);
            field.set_sky_light_at(x, 70, 0, 15);
        }
        lone.set_block(0, 70, 0, WHEAT_STAGE_0);
        lone.set_sky_light_at(0, 70, 0, 15);
        let mut harvests = std::collections::BTreeSet::new();
        for tick in (100..=30_000).step_by(100) {
            let changes = advance_crops(&mut field, tick, (0..64).map(|x| (x, 70, 0)));
            advance_crops(&mut lone, tick, [(0, 70, 0)]);
            assert_eq!(field.get_block(0, 70, 0), lone.get_block(0, 70, 0));
            if changes.iter().any(|c| c.new_block == WHEAT_STAGE_3) { harvests.insert(tick); }
        }
        assert!(harvests.len() >= 8, "{harvests:?}");
    }

    #[test]
    fn fibre_crops_grow_and_harvest_to_fibre_plus_seeds() {
        // Spec 36 Phase 2 — cotton/hemp chain + mature drop.
        assert_eq!(next_stage(COTTON_STAGE_0), Some(COTTON_STAGE_1));
        assert_eq!(next_stage(COTTON_STAGE_2), Some(COTTON_STAGE_3));
        assert_eq!(next_stage(COTTON_STAGE_3), None);
        assert!(is_crop(HEMP_STAGE_2));
        let r = crop_break(COTTON_STAGE_3, 7).expect("mature cotton breaks");
        assert_eq!(r.replacement, block::AIR);
        assert!(r.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::Cotton))));
        assert!(r.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::CottonSeeds))));
        let h = crop_break(HEMP_STAGE_3, 9).expect("mature hemp breaks");
        assert!(h.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::HempFibre))));
    }

    // ─── Spec 35 farmable-flower follow-on (2026-05-28) ──────────────

    #[test]
    fn flower_crops_grow_chain_through_to_mature_wild_block() {
        // Stage 2 graduates to the existing wild-form block (131/132/133),
        // not a new "stage 3" — keeps worldgen + crafting recipes that
        // reference the mature flower untouched.
        for (s0, s1, s2, mature) in [
            (CORNFLOWER_STAGE_0, CORNFLOWER_STAGE_1, CORNFLOWER_STAGE_2, CORNFLOWER),
            (FIELD_POPPY_STAGE_0, FIELD_POPPY_STAGE_1, FIELD_POPPY_STAGE_2, FIELD_POPPY),
            (BUTTERCUP_STAGE_0, BUTTERCUP_STAGE_1, BUTTERCUP_STAGE_2, BUTTERCUP),
        ] {
            assert_eq!(next_stage(s0), Some(s1));
            assert_eq!(next_stage(s1), Some(s2));
            assert_eq!(next_stage(s2), Some(mature));
            assert_eq!(next_stage(mature), None);
            assert!(is_crop(s0));
            assert!(is_crop(mature),
                "wild-form mature flower must register as a crop so it drops via crop_break");
        }
    }

    #[test]
    fn mature_flower_drops_block_and_seeds() {
        // Mature cornflower → 1 CORNFLOWER block + 1-2 CornflowerSeeds +
        // clears the plant cell, as wheat does.
        let r = crop_break(CORNFLOWER, 7).expect("mature cornflower breaks");
        assert_eq!(r.replacement, block::AIR);
        assert!(r.drops.iter().any(|s| matches!(&s.item,
            crate::item::Item::Block(b) if *b == CORNFLOWER)));
        assert!(r.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::CornflowerSeeds))));
        let p = crop_break(FIELD_POPPY, 11).expect("mature field poppy breaks");
        assert!(p.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::FieldPoppySeeds))));
        let b = crop_break(BUTTERCUP, 13).expect("mature buttercup breaks");
        assert!(b.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::ButtercupSeeds))));
    }

    #[test]
    fn flower_harvest_leaves_air_for_replanting() {
        for flower in [CORNFLOWER, FIELD_POPPY, BUTTERCUP] {
            assert_eq!(crop_break(flower, 7).unwrap().replacement, block::AIR);
        }
    }

    #[test]
    fn immature_flower_stages_drop_nothing() {
        // Clear-cutting a half-grown crop costs the player the
        // investment — every immature stage drops nothing + reverts
        // to AIR (NOT tilled soil, since the player didn't fully
        // grow it).
        for s in [
            CORNFLOWER_STAGE_0, CORNFLOWER_STAGE_1, CORNFLOWER_STAGE_2,
            FIELD_POPPY_STAGE_0, FIELD_POPPY_STAGE_1, FIELD_POPPY_STAGE_2,
            BUTTERCUP_STAGE_0, BUTTERCUP_STAGE_1, BUTTERCUP_STAGE_2,
        ] {
            let r = crop_break(s, 1).expect("immature flower breaks");
            assert!(r.drops.is_empty(), "stage {s} dropped {:?}", r.drops);
            assert_eq!(r.replacement, block::AIR);
        }
    }

    #[test]
    fn flower_seeds_are_in_a_distinct_band_per_flower() {
        // A spot-check that the three seed kinds are distinguishable
        // — Cornflower seeds must not equal Field Poppy seeds via the
        // MaterialId comparison, even though `crop_break` returns the
        // same shape for all three.
        let c = crop_break(CORNFLOWER, 1).unwrap();
        let p = crop_break(FIELD_POPPY, 1).unwrap();
        let any_cornflower_seed = c.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::CornflowerSeeds)));
        let any_poppy_seed = p.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::FieldPoppySeeds)));
        assert!(any_cornflower_seed && any_poppy_seed);
        // Neither contains the other's seed.
        assert!(!c.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::FieldPoppySeeds))));
        assert!(!p.drops.iter().any(|s| matches!(s.item,
            crate::item::Item::Material(crate::item::MaterialId::CornflowerSeeds))));
    }
}
