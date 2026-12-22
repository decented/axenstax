//! What a Places step reads of a real `World` (Tier 3 spec §3.4, §3.5, §4.5, §4.7, §5.1, §5.6):
//! the implementation of the pure core's [`ScanSource`] and [`StepReads`] over the authority's
//! own world, ECS and bodies.
//!
//! A scan reads a loaded column against a natural top the Places memo holds or generates at once
//! (the memo is `World::places_memo`: session only, bounded like the presentation cache, and
//! sharing nothing with the presentation `BloomField`), then records the two bytes Life reads
//! (`eco` and `aim`, `round(x * 250)`), the crop counts and the kitchen and Feast marks. Nothing
//! after those bytes is floating point. The tables a target reads are the authority's own:
//! authors (`b`), lived in (`u`), the Shelf (`s`), a Commons (`k`) and the Feast Marker floor of
//! `f`; co-presence and the Feast surge are runtime only and left out.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use glam::Vec3;

use crate::biome::BiomeGenerator;
use crate::bloom::eco::EcoTally;
use crate::bloom::level::target_scaled;
use crate::bloom::natural::{cache_cap, NaturalCache};
use crate::bloom::people::{marker_floor, CommonsArea, PeopleState};
use crate::bloom::scan::{scan_columns, RegionChunks};
use crate::block::{self, BlockId, BlockRegistry};
use crate::blight;
use crate::chunk::CHUNK_SIZE;
use crate::mob::MobType;
use crate::places::capacity::CountReads;
use crate::places::land::{biome_group, LandCounts};
use crate::places::scan::ScanSource;
use crate::places::state::{Column, PlaceKey, ECO_MAX, FOOTPRINT_COLUMNS, MARK_FEAST, MARK_KITCHEN};
use crate::places::step::{DayReads, StepReads};
use crate::world::{World, MAX_CHUNK_Y};

/// A kitchen's chest holds food within this many blocks of the heat source, on each axis (§5.1).
const KITCHEN_REACH: i32 = 8;
/// A Commons Shelf's fill above this counts as filled (§4.7, ask 3).
const SHELF_FILLED_ABOVE: u8 = 63;

/// The animals Food counts, in the order the census keeps them.
const ANIMALS: [MobType; 4] = [MobType::Cow, MobType::Sheep, MobType::Pig, MobType::Chicken];

/// What one region (a chunk column) holds of the living creatures the rules count.
#[derive(Clone, Copy, Debug, Default)]
struct RegionCensus {
    /// Bit-or of the passive species standing there (the bloom census's kinds).
    kinds: u64,
    /// Living cows, sheep, pigs and chickens.
    animals: [u16; 4],
}

/// One ECS pass: the passive wildlife and the four farm animals, per chunk column. A `BTreeMap`
/// so nothing depends on a hash order (the counts are sums and ORs in any case).
#[derive(Debug, Default)]
pub struct Census {
    regions: BTreeMap<(i32, i32), RegionCensus>,
}

impl Census {
    pub fn take(ecs: &hecs::World) -> Self {
        let mut regions: BTreeMap<(i32, i32), RegionCensus> = BTreeMap::new();
        for (_, (pos, kind, health)) in ecs
            .query::<(&crate::entity::Position, &crate::entity::MobKind, Option<&crate::combat::Health>)>()
            .iter()
        {
            if health.is_some_and(|h| h.current <= 0.0) {
                continue;
            }
            let wildlife = crate::bloom::kinds::counts_as_wildlife(kind.0);
            let animal = ANIMALS.iter().position(|a| *a == kind.0);
            if !wildlife && animal.is_none() {
                continue;
            }
            let key = (
                (pos.0.x / CHUNK_SIZE as f32).floor() as i32,
                (pos.0.z / CHUNK_SIZE as f32).floor() as i32,
            );
            let r = regions.entry(key).or_default();
            if wildlife {
                r.kinds |= 1u64 << (kind.0 as u32);
            }
            if let Some(i) = animal {
                r.animals[i] = r.animals[i].saturating_add(1);
            }
        }
        Self { regions }
    }

    /// Distinct passive species standing in the chunk column.
    fn wildlife_kinds(&self, key: (i32, i32)) -> u32 {
        self.regions.get(&key).map_or(0, |r| r.kinds.count_ones())
    }
}

/// The world-backed reads of one Places step.
pub struct WorldReads<'a> {
    world: &'a World,
    memo: &'a mut NaturalCache,
    biome_gen: &'a BiomeGenerator,
    registry: &'a BlockRegistry,
    ecs: &'a hecs::World,
    /// The chunk column of each living body (§3.5).
    body_columns: Vec<(i32, i32)>,
    tick: u64,
    census: OnceCell<Census>,
    feasts: OnceCell<Vec<(i32, i32, u8)>>,
    commons: OnceCell<Vec<CommonsArea>>,
    pub(crate) irrigation: crate::works::irrigation::Snapshot,
}

impl<'a> WorldReads<'a> {
    /// `bodies` are the living bodies the use record counts as present (a seat or a joiner that
    /// is in the world and not dead).
    pub fn new(
        world: &'a World,
        memo: &'a mut NaturalCache,
        biome_gen: &'a BiomeGenerator,
        registry: &'a BlockRegistry,
        ecs: &'a hecs::World,
        bodies: &[Vec3],
        tick: u64,
    ) -> Self {
        let body_columns = bodies
            .iter()
            .map(|p| ((p.x / CHUNK_SIZE as f32).floor() as i32, (p.z / CHUNK_SIZE as f32).floor() as i32))
            .collect();
        Self {
            world,
            memo,
            biome_gen,
            registry,
            ecs,
            body_columns,
            tick,
            census: OnceCell::new(),
            feasts: OnceCell::new(),
            commons: OnceCell::new(),
            irrigation: Default::default(),
        }
    }

    fn census(&self) -> &Census {
        self.census.get_or_init(|| Census::take(self.ecs))
    }

    fn feasts(&self) -> &[(i32, i32, u8)] {
        self.feasts.get_or_init(|| self.world.feast_markers())
    }

    fn commons(&self) -> &[CommonsArea] {
        self.commons.get_or_init(|| self.world.commons_areas_held())
    }

    /// The `P` of a column from the authority's own tables only (§3.4): `b`, `u`, `s`, `k` and the
    /// Feast Marker floor of `f`.
    fn people_term(&self, cx: i32, cz: i32, shelf_s: f32) -> f32 {
        let (x0, z0) = (cx * CHUNK_SIZE as i32, cz * CHUNK_SIZE as i32);
        let (x1, z1) = (x0 + CHUNK_SIZE as i32 - 1, z0 + CHUNK_SIZE as i32 - 1);
        let floor = marker_floor(
            self.feasts().iter().filter(|m| m.0 >= x0 && m.0 <= x1 && m.1 >= z0 && m.1 <= z1).map(|m| m.2),
        );
        let in_commons = self.commons().iter().any(|c| c.overlaps(x0, x1, z0, z1));
        let b = crate::authorship::built_together(self.world.authors_in_region(cx, cz));
        let u = self.world.lived_in_term(cx, cz);
        // Co-presence and the Feast surge are zero: runtime only (§3.4).
        PeopleState::default().value_all(floor, in_commons, b, u, shelf_s)
    }

    /// The crop counts and the kitchen and Feast marks of a loaded column (§5.1): every cell of
    /// every section, at any height. Each crop kind's count is saturated at 16.
    fn crops_and_marks(&self, cx: i32, cz: i32) -> ([u8; 10], u8) {
        // The saved Places census covers the original ten crops only.
        let mut crops = [0u32; 10];
        let mut heat: Vec<(i32, i32, i32)> = Vec::new();
        let mut marks = 0u8;
        let (ox, oz) = (cx * CHUNK_SIZE as i32, cz * CHUNK_SIZE as i32);
        for cy in 0..=MAX_CHUNK_Y {
            let Some(chunk) = self.world.get_chunk(cx, cy, cz).filter(|c| !c.is_empty()) else { continue };
            if chunk.has_feast_markers() {
                marks |= MARK_FEAST;
            }
            let oy = cy * CHUNK_SIZE as i32;
            for ly in 0..CHUNK_SIZE {
                for lz in 0..CHUNK_SIZE {
                    for lx in 0..CHUNK_SIZE {
                        let b = chunk.get(lx, ly, lz);
                        if b == block::AIR {
                            continue;
                        }
                        let (x, y, z) = (ox + lx as i32, oy + ly as i32, oz + lz as i32);
                        if let Some(k) = blight::crop_kind(self.world, x, y, z, b) {
                            if let Some(c) = crops.get_mut(usize::from(k.index())) {
                                *c = c.saturating_add(1);
                            }
                        } else if is_heat_source(b) {
                            heat.push((x, y, z));
                        }
                    }
                }
            }
        }
        if !heat.is_empty() && self.kitchen_near(&heat) {
            marks |= MARK_KITCHEN;
        }
        (crops.map(crate::places::capacity::saved_crop_count), marks)
    }

    /// Does a chest holding food stand within [`KITCHEN_REACH`] of any of the heat sources?
    fn kitchen_near(&self, heat: &[(i32, i32, i32)]) -> bool {
        self.world.iter_chests().any(|(pos, chest)| {
            chest.slots.iter().flatten().any(|s| s.count > 0 && s.item.is_food())
                && heat.iter().any(|h| {
                    (h.0 - pos.0).abs() <= KITCHEN_REACH
                        && (h.1 - pos.1).abs() <= KITCHEN_REACH
                        && (h.2 - pos.2).abs() <= KITCHEN_REACH
                })
        })
    }

    /// Visit the meta byte of every Commons Shelf in the footprint, in an evicted column too (a
    /// Shelf anywhere in the Place counts, §4.5, §4.7).
    fn for_each_shelf(&self, key: PlaceKey, mut f: impl FnMut(u8)) {
        for (cx, cz) in footprint(key) {
            for cy in 0..=MAX_CHUNK_Y {
                let Some(chunk) = self.world.chunk_for_block_read(cx, cy, cz).filter(|c| c.has_shelves()) else { continue };
                let (ox, oy, oz) = (cx * CHUNK_SIZE as i32, cy * CHUNK_SIZE as i32, cz * CHUNK_SIZE as i32);
                chunk.for_each_cell_of(block::COMMONS_SHELF, |x, y, z| {
                    f(self.world.meta_at(ox + x as i32, oy + y as i32, oz + z as i32));
                });
            }
        }
    }
}

/// The chunk columns of a footprint, in index order (x, then z).
fn footprint(key: PlaceKey) -> impl Iterator<Item = (i32, i32)> {
    (0..FOOTPRINT_COLUMNS).filter_map(move |i| key.column_at(i))
}

/// A Campfire, Oven or Furnace, lit or not (§5.1).
fn is_heat_source(b: BlockId) -> bool {
    matches!(b, block::CAMPFIRE | block::CAMPFIRE_UNLIT | block::OVEN | block::FURNACE | block::FURNACE_LIT)
}

/// `round(x * 250)`, 0 to 250.
fn to_byte(x: f32) -> u8 {
    ((x.clamp(0.0, 1.0) * f32::from(ECO_MAX)).round() as u8).min(ECO_MAX)
}

impl ScanSource for WorldReads<'_> {
    fn is_active(&self, key: PlaceKey) -> bool {
        self.body_columns.iter().any(|&(cx, cz)| key.contains_column(cx, cz))
    }

    fn read_column(&mut self, cx: i32, cz: i32) -> Option<Column> {
        if !self.world.column_holds_blocks(cx, cz) {
            return None;
        }
        let key = (cx, cz);
        // The memo only saves repeating worldgen: a missing top is generated at once.
        self.memo.ensure(self.world, self.biome_gen, key, self.tick);
        self.memo.trim(cache_cap(self.body_columns.len() * FOOTPRINT_COLUMNS));
        let mut tally = EcoTally::default();
        {
            let chunks = RegionChunks::of(self.world, key);
            scan_columns(&chunks, self.memo.get(key), self.registry, 0..=CHUNK_SIZE - 1, 0..=CHUNK_SIZE - 1, &mut tally);
        }
        let eco = tally.eco(self.census().wildlife_kinds(key));
        let shelf = crate::shelf::region_terms(self.world, key);
        let p = self.people_term(cx, cz, shelf.s());
        let aim = target_scaled(eco, p, false, shelf.target_scale());
        let (crops, marks) = self.crops_and_marks(cx, cz);
        Some(Column { eco: to_byte(eco), aim: to_byte(aim), crops, marks })
    }

    fn land_counts(&self, key: PlaceKey) -> LandCounts {
        let mut counts = LandCounts::default();
        for (cx, cz) in footprint(key) {
            let centre = (cx.saturating_mul(CHUNK_SIZE as i32) + 8, cz.saturating_mul(CHUNK_SIZE as i32) + 8);
            counts.add(biome_group(self.biome_gen.biome_at(centre.0, centre.1)));
        }
        counts
    }
}

impl StepReads for WorldReads<'_> {
    fn irrigated(&self, key: PlaceKey) -> bool {
        self.irrigation.reaches(self.world, key)
    }

    fn day_reads(&self, key: PlaceKey) -> DayReads {
        let mut shelf_looted = false;
        self.for_each_shelf(key, |meta| shelf_looted |= crate::shelf::is_looted(meta));
        let lived_days_max = footprint(key)
            .filter_map(|c| self.world.use_record.get(c))
            .map(|r| u32::from(r.days))
            .max()
            .unwrap_or(0);
        DayReads { shelf_looted, lived_days_max }
    }

    fn cell_facts(&self, cell: crate::places::state::Cell) -> Option<crate::places::standing::CellFacts> {
        crate::places::hooks::cell_facts(self.world, cell)
    }

    fn count_reads(&self, key: PlaceKey) -> CountReads {
        let mut animals = [0u32; 4];
        for c in footprint(key) {
            if let Some(r) = self.census().regions.get(&c) {
                for (n, a) in animals.iter_mut().zip(r.animals) {
                    *n += u32::from(a);
                }
            }
        }
        let mut shelf_filled = false;
        self.for_each_shelf(key, |meta| shelf_filled |= crate::shelf::fill_of_meta(meta) > SHELF_FILLED_ABOVE);
        // A Commons Stone's marker stands at the centre of its area.
        let h = crate::plot::PLOT_HALF_EXTENT;
        let commons_stone = self.commons().iter().any(|a| {
            key.contains_column((a.min_x + h).div_euclid(CHUNK_SIZE as i32), (a.min_z + h).div_euclid(CHUNK_SIZE as i32))
        });
        // Tier 3 S3 (T §5.6) — the machine records of the Works blocks inside the footprint: a record
        // counts once, either from recent output or an otherwise ready machine
        // with sufficient matching stock. The Sawmills' groves are ORed together.
        let mut stock = crate::places::mill::stock::StockCheck::default();
        let mut stocked = false;
        let (mut sawmills, mut grove_mask, mut stone_mills, mut bloomeries, mut gas_works) = (0u8, 0u8, 0u8, 0u8, 0u8);
        for (&cell, m) in &self.world.places.machines {
            if !key.contains_column(PlaceKey::column_of(cell.0), PlaceKey::column_of(cell.2))
                || !crate::places::works::holds_its_kind(self.world, cell, m)
            {
                continue;
            }
            let grove = if crate::places::works::is_working(m, self.tick) {
                m.grove
            } else if let Some(mask) = stock.grove_if_stocked(self.world, key, cell, m, self.tick) {
                stocked = true;
                mask
            } else {
                continue;
            };
            match m.kind {
                crate::places::works::SAWMILL_KIND => {
                    sawmills = sawmills.saturating_add(1);
                    grove_mask |= grove;
                }
                crate::places::works::STONE_MILL_KIND => stone_mills = stone_mills.saturating_add(1),
                crate::places::works::BLOOMERY_KIND => bloomeries = bloomeries.saturating_add(1),
                // Tier 3 S8a (T §5.5): the uncapped count; `capacity::air` caps what it gives at two.
                crate::places::works::GAS_WORKS_KIND => gas_works = gas_works.saturating_add(1),
                _ => {}
            }
        }
        CountReads {
            animal_kinds: animals.iter().filter(|&&n| n >= 2).count() as u8,
            sawmills,
            grove_mask,
            stone_mills,
            bloomeries,
            gas_works,
            stocked,
            commons_stone,
            shelf_filled,
        }
    }
}
