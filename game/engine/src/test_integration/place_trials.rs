//! The Place trials (Trials audit P2-3, P2-4), played to the end without a
//! window, the way `grey_quarry.rs` plays the Grey Quarry: each bundled trial's
//! arena is built into a flat world exactly as the fresh-world launch builds it
//! (`arena_build::build_arena`), its grey start applied and its `Place` probe
//! registered, and the player's work is carried out and ticked at the trial's
//! own tempo until the scenario ends.
//!
//! - **After the Raid**: the village stays grey alone; replanting brings it back
//!   through life, and a Feast with the five villagers the arena gives it
//!   carries it through people.
//! - **The Blight**: left as it is, blight starts in the one-crop field and the
//!   farm never comes alive; a mixed field with hedges and trees comes through,
//!   and a harvest ends the run.
//! - **Seed the Island**: one kind of life barely moves it; many kinds bring it
//!   to life.
//! - **First Hearth**: the trial world's pace, the founding, and the Places
//!   tempo carrying a fed place to a Camp in a few minutes (at the world's own
//!   tempo it has hardly started).

use glam::Vec3;

use crate::biome::{BiomeGenerator, Generator};
use crate::block::{self, BlockId, BlockRegistry};
use crate::bloom::{BloomField, Stage, TickInput};
use crate::mob::MobType;
use crate::place_trial;
use crate::scenario::{self, ChallengeEvent, Objective, ScenarioDef, ScenarioState};
use crate::water::WaterSystem;
use crate::world::World;

/// Where the player's feet are on a flat arena world.
const ORIGIN: (i32, i32, i32) = (0, 80, 0);
/// The ground's top block on a flat arena world (offset -1).
const GROUND: i32 = 79;
const MINUTE: u64 = 20 * 60;

fn def(token: &str) -> ScenarioDef {
    scenario::named_builtin_def(token).unwrap_or_else(|| panic!("{token} is bundled"))
}

/// The goal of the trial's first `Place` leaf.
fn goal(def: &ScenarioDef) -> f32 {
    crate::objective_progress::place_leaves(&def.objective).first().expect("a Place leaf").at_least
}

/// A flat world, generated wide enough for a Place's 9 x 9 chunk columns.
fn flat_world(radius: i32) -> (World, BiomeGenerator) {
    let mut world = World::new();
    world.world_type = "flat".to_string();
    let bg = BiomeGenerator::new(1, Generator::V3);
    for cx in -radius..=radius {
        for cz in -radius..=radius {
            world.generate_column(cx, cz, &bg);
        }
    }
    (world, bg)
}

// ── The bloom Place trials ───────────────────────────────────────────

struct Rig {
    def: ScenarioDef,
    world: World,
    bg: BiomeGenerator,
    ecs: hecs::World,
    registry: BlockRegistry,
    water: WaterSystem,
    bloom: BloomField,
    scn: ScenarioState,
    ticks: u64,
    halfway_lines: u32,
}

impl Rig {
    fn new(token: &str) -> Self {
        let def = def(token);
        assert_eq!(def.world_type.as_deref(), Some("flat"), "{token}");
        let arena = def.arena.clone().expect("it has an arena");
        let (mut world, bg) = flat_world(2);
        let mut ecs = hecs::World::new();
        let mut water = WaterSystem::new();
        let mut lava = crate::lava::LavaSystem::new();
        crate::arena_build::build_arena(&mut world, &mut water, &mut lava, &mut ecs, &crate::block::BlockRegistry::new(), ORIGIN, &arena);
        let mut bloom = BloomField::new();
        bloom.set_time_scale(place_trial::effective_bloom_time_scale(Some(def.tuning.bloom_time_scale), true));
        let mut scn = ScenarioState::new(def.clone());
        place_trial::register_probes(&mut scn, &mut bloom, ORIGIN);
        place_trial::apply_drained(&mut bloom, &arena, ORIGIN);
        let mut rig = Self {
            def,
            world,
            bg,
            ecs,
            registry: BlockRegistry::new(),
            water,
            bloom,
            scn,
            ticks: 0,
            halfway_lines: 0,
        };
        // A headless world has no light pass; growth wants light 9. Light every
        // crop the arena laid, as daylight would.
        for (x, y, z) in rig.cells_where(|b| crate::growth::is_crop(b)) {
            rig.world.set_block_light_at(x, y, z, 15);
        }
        rig
    }

    /// Every cell of the arena's ground and the layer on it holding a block `pick` accepts.
    fn cells_where(&self, pick: impl Fn(BlockId) -> bool) -> Vec<(i32, i32, i32)> {
        let mut out = Vec::new();
        for x in -10..=40 {
            for z in -20..=20 {
                for y in GROUND - 3..=GROUND + 3 {
                    if pick(self.world.get_block(x, y, z)) {
                        out.push((x, y, z));
                    }
                }
            }
        }
        out
    }

    fn tick(&mut self) {
        self.ticks += 1;
        crate::growth::tick_growth(&mut self.world, self.ticks, false, 7, self.def.tuning.blight);
        self.water.tick_spread(&mut self.world);
        let me = [Vec3::new(0.5, 80.0, 0.5)];
        self.bloom.tick(&TickInput {
            world: &self.world,
            ecs: &self.ecs,
            biome_gen: &self.bg,
            registry: &self.registry,
            local_players: &me,
            remote_players: &[],
            creative: false,
            dt: 0.05,
            allow_grey_event: false,
            told_people: None,
            natural_known: true,
        });
        if place_trial::step(&mut self.scn, &self.bloom, true) {
            self.halfway_lines += 1;
        }
    }

    fn run(&mut self, n: u64) {
        for _ in 0..n {
            self.tick();
        }
    }

    /// Tick until `done`, at most `limit` ticks; returns whether it happened.
    fn run_until(&mut self, limit: u64, done: impl Fn(&Self) -> bool) -> bool {
        for _ in 0..limit {
            if done(self) {
                return true;
            }
            self.tick();
        }
        done(self)
    }

    fn settle(&mut self) {
        assert!(
            self.run_until(600, |r| r.bloom.probe(place_trial::probe_id(0)).is_some_and(|p| p.scanned)),
            "the probe was never scanned"
        );
    }

    fn probe(&self) -> crate::bloom::ProbeState {
        self.bloom.probe(place_trial::probe_id(0)).expect("the probe is registered")
    }

    /// Plant `id` at `(x, y, z)` the way a player does (placed, lit).
    fn plant(&mut self, x: i32, y: i32, z: i32, id: BlockId) {
        self.world.place_player_block(x, y, z, id);
        self.world.set_block_light_at(x, y, z, 15);
    }

    /// Hoe the ground at `(x, z)` and sow `seed` on it.
    fn sow(&mut self, x: i32, z: i32, seed: BlockId) {
        self.world.place_player_block(x, GROUND, z, block::TILLED_SOIL);
        self.plant(x, GROUND + 1, z, seed);
    }

    /// Lead an animal into the area (as the kit's leads do).
    fn animal(&mut self, kind: MobType, x: i32, z: i32) {
        let e = crate::entity::spawn_mob(&mut self.ecs, kind, Vec3::new(x as f32 + 0.5, 80.0, z as f32 + 0.5));
        let _ = self.ecs.insert_one(e, crate::entity::Authored);
    }

    fn count(&self, id: BlockId) -> usize {
        self.cells_where(|b| b == id).len()
    }
}

/// The ticks until the run ends, at most `limit`; panics with the probe if it never does.
fn until_ended(r: &mut Rig, limit: u64) -> u64 {
    let start = r.ticks;
    if r.run_until(limit, |r| r.scn.is_ended()) {
        return r.ticks - start;
    }
    let p = r.probe();
    panic!("{} never ended: level {} target {} eco {} people {}", r.def.display_name, p.level, p.target, p.eco, p.people);
}

fn assert_starts_grey_and_stays_grey(token: &str) {
    let mut r = Rig::new(token);
    r.settle();
    let p = r.probe();
    assert!((p.level - 0.05).abs() < 0.011, "{token}: the drained start: {}", p.level);
    assert_eq!(p.stage, Stage::GreyAndStill, "{token}");
    r.run(10 * MINUTE);
    let p = r.probe();
    assert!(p.level < goal(&r.def) - 0.15, "{token}: it stays grey on its own: level {} target {} eco {} people {}", p.level, p.target, p.eco, p.people);
    assert!(!r.scn.is_ended(), "{token}");
}

// ── After the Raid ───────────────────────────────────────────────────

/// The old field at x 8..14, z 4..9 (tilled soil): three crops in rows.
fn sow_the_old_field(r: &mut Rig) {
    for x in 8..=14 {
        for (z, seed) in [(4, block::WHEAT_STAGE_0), (6, block::CARROT_STAGE_0), (8, block::POTATO_STAGE_0)] {
            r.plant(x, GROUND + 1, z, seed);
        }
    }
}

/// The village's own crops, trees and animals: the life route. Trees go in
/// the dirt yards (the rest of the ground is trodden gravel).
fn replant_the_village(r: &mut Rig) {
    sow_the_old_field(r);
    for (x, z, sap) in [
        (7, -4, block::SAPLING_OAK),
        (6, 5, block::SAPLING_BIRCH),
        (10, -12, block::SAPLING_SPRUCE),
        (15, -11, block::SAPLING_OAK),
        (20, -7, block::SAPLING_BIRCH),
        (24, -12, block::SAPLING_SPRUCE),
        (28, -11, block::SAPLING_OAK),
        (20, -5, block::SAPLING_BIRCH),
    ] {
        r.plant(x, GROUND + 1, z, sap);
    }
    for x in 20..=26 {
        r.sow(x, 2, block::WHEAT_STAGE_0);
        r.sow(x, 3, block::CARROT_STAGE_0);
    }
    r.animal(MobType::Sheep, 12, 1);
    r.animal(MobType::Sheep, 13, 2);
    r.animal(MobType::Cow, 15, 4);
}

#[test]
fn after_the_raid_starts_grey_and_stays_grey_on_its_own() {
    assert_starts_grey_and_stays_grey("after-the-raid");
}

#[test]
fn after_the_raid_the_old_field_alone_is_not_enough() {
    let mut r = Rig::new("after-the-raid");
    r.settle();
    sow_the_old_field(&mut r);
    r.run(15 * MINUTE);
    let p = r.probe();
    assert!(!r.scn.is_ended(), "the field alone: level {} target {} eco {}", p.level, p.target, p.eco);
}

#[test]
fn after_the_raid_comes_back_through_life() {
    let mut r = Rig::new("after-the-raid");
    r.settle();
    replant_the_village(&mut r);
    let took = until_ended(&mut r, 40 * MINUTE);
    eprintln!("after-the-raid, life: {:.1} min after the work", took as f64 / MINUTE as f64);
    assert!(took > MINUTE, "too quick: {took} ticks");
    assert_eq!(r.scn.place_stage_phrase(), Some("Alive"));
    assert_eq!(r.halfway_lines, 1, "Satoshi's halfway line came due once");
    let rec = r.scn.place_recovery().expect("a recovery");
    assert_eq!(rec.ways(), vec!["life"]);
}

#[test]
fn after_the_raid_comes_back_through_a_feast_with_the_villagers() {
    let mut r = Rig::new("after-the-raid");
    r.settle();
    // The kit's Feast Table in the square, the arena's five villagers as guests.
    let cell = (ORIGIN.0 + 19, ORIGIN.1 - 1, ORIGIN.2 + 4);
    let table = crate::feast::cell_centre(cell);
    let guests = crate::feast::gather(table, [], crate::feast::villagers_in(&r.ecs));
    assert!(guests.len() >= 5, "the village's own people are the guests: {}", guests.len());
    let bread = r.def.kit.iter().find(|k| k.name == "bread").expect("the kit has bread");
    let held = crate::commands::builtins::give::resolve_item(&bread.name, bread.count).expect("bread");
    let feast = crate::feast::hold(cell, Some(&held), &guests, false).expect("a feast with the villagers");
    r.bloom.note_feast(cell.0, cell.2, feast.guests);
    until_ended(&mut r, 15 * MINUTE);
    assert_eq!(r.scn.place_recovery().unwrap().ways(), vec!["people"]);
}

// ── The Blight ───────────────────────────────────────────────────────

/// The field: x 6..25, z -10..9 on tilled soil, a water row at z -1.
const FIELD_X: std::ops::RangeInclusive<i32> = 6..=25;
const FIELD_Z: std::ops::RangeInclusive<i32> = -10..=9;

#[test]
fn the_blight_lets_blight_run_and_no_other_trial_does() {
    for token in scenario::challenge_names() {
        let Some(d) = scenario::named_builtin_def(token) else { continue };
        assert_eq!(d.tuning.blight, token == "the-blight", "{token}");
    }
}

#[test]
fn the_blight_left_alone_blights_and_never_comes_alive() {
    let mut r = Rig::new("the-blight");
    let wheat = r.count(block::WHEAT_STAGE_0);
    assert!(wheat >= 300, "a big one-crop field: {wheat}");
    r.settle();
    r.run(20 * MINUTE);
    let blighted = r.count(block::BLIGHTED_CROP);
    assert!(blighted > 20, "blight started and spread in the one-crop field: {blighted}");
    let p = r.probe();
    assert!(p.level < goal(&r.def) - 0.1, "the farm never comes alive: level {} target {}", p.level, p.target);
    assert!(!r.scn.is_ended());
}

/// Mix the field: every other row becomes carrot, potato or corn; hedges of
/// leaves and a few trees break it up. What the kit carries, and no more.
fn mix_the_field(r: &mut Rig) {
    let rows: Vec<i32> = FIELD_Z.filter(|z| *z != -1).collect();
    let mixes = [block::CARROT_STAGE_0, block::POTATO_STAGE_0, block::CORN_STAGE_0];
    let mut used = [0usize; 3];
    let kit_count = |name: &str| r.def.kit.iter().find(|k| k.name == name).map_or(0, |k| k.count as usize);
    let caps = [kit_count("carrot"), kit_count("potato"), kit_count("corn_seeds")];
    let leaves_cap = kit_count("oak_leaves");
    let mut leaves = 0;
    for (i, z) in rows.iter().enumerate() {
        for x in FIELD_X {
            match i % 4 {
                // A hedge row: leaves on every other cell of the soil (a gap the blight cannot cross).
                3 if x % 2 == 0 && leaves < leaves_cap => {
                    r.world.set_block(x, GROUND + 1, *z, block::AIR);
                    r.plant(x, GROUND + 1, *z, block::OAK_LEAVES);
                    leaves += 1;
                }
                1 => {
                    let k = (x as usize) % 3;
                    if used[k] < caps[k] {
                        r.world.set_block(x, GROUND + 1, *z, block::AIR);
                        r.plant(x, GROUND + 1, *z, mixes[k]);
                        used[k] += 1;
                    }
                }
                _ => {}
            }
        }
    }
    // Trees on the margin.
    for (x, z, sap) in [
        (4, -11, block::SAPLING_OAK),
        (27, -11, block::SAPLING_BIRCH),
        (4, 10, block::SAPLING_BIRCH),
        (27, 10, block::SAPLING_OAK),
        (15, 11, block::SAPLING_OAK),
        (15, -12, block::SAPLING_BIRCH),
    ] {
        r.plant(x, GROUND + 1, z, sap);
    }
}

#[test]
fn the_blight_a_mixed_field_comes_through_and_a_harvest_ends_it() {
    let mut r = Rig::new("the-blight");
    r.settle();
    mix_the_field(&mut r);
    let took = {
        let start = r.ticks;
        assert!(
            r.run_until(40 * MINUTE, |r| r.scn.current_step() == Some(1)),
            "the mixed farm never came alive: level {} target {}",
            r.probe().level,
            r.probe().target
        );
        r.ticks - start
    };
    eprintln!("the-blight, mixed: {:.1} min to alive", took as f64 / MINUTE as f64);
    assert!(!r.scn.is_ended(), "the harvest is still to come");
    r.scn.on_event(ChallengeEvent::HarvestCrop);
    assert!(r.scn.is_ended());
    assert!(r.scn.place_recovery().is_some_and(|rec| rec.ways() == vec!["life"]));
}

// ── Seed the Island ──────────────────────────────────────────────────

#[test]
fn seed_the_island_starts_grey_and_stays_grey_on_its_own() {
    assert_starts_grey_and_stays_grey("seed-the-island");
}

#[test]
fn seed_the_island_one_kind_barely_moves_it_and_many_kinds_bring_it_to_life() {
    // The island's soil patch is x 12..23, z -6..5; sand all round it to x 10..25, z -8..7.
    let soil: Vec<(i32, i32)> = (12..=23).flat_map(|x| (-6..=5).map(move |z| (x, z))).collect();
    // One kind only: the whole soil patch sown with wheat.
    let mut one = Rig::new("seed-the-island");
    one.settle();
    for &(x, z) in &soil {
        one.sow(x, z, block::WHEAT_STAGE_0);
    }
    one.run(15 * MINUTE);
    assert!(!one.scn.is_ended(), "one kind does not bring it back: level {}", one.probe().level);

    // Many kinds: what the kit carries, spread over the soil, and the near shore's animals.
    let mut r = Rig::new("seed-the-island");
    r.settle();
    let saplings = [block::SAPLING_OAK, block::SAPLING_BIRCH, block::SAPLING_SPRUCE, block::SAPLING_JUNGLE, block::SAPLING_ACACIA];
    let seeds = [
        block::WHEAT_STAGE_0,
        block::CARROT_STAGE_0,
        block::POTATO_STAGE_0,
        block::CORN_STAGE_0,
        block::FIELD_POPPY_STAGE_0,
        block::CORNFLOWER_STAGE_0,
        block::BUTTERCUP_STAGE_0,
    ];
    let mut cells = soil.iter().copied();
    for (i, sap) in saplings.iter().enumerate() {
        for _ in 0..3 {
            let (x, z) = cells.nth(1 + i % 2).expect("room on the soil");
            r.plant(x, GROUND + 1, z, *sap);
        }
    }
    for seed in seeds {
        for _ in 0..8 {
            let (x, z) = cells.next().expect("room on the soil");
            r.sow(x, z, seed);
        }
    }
    r.animal(MobType::Sheep, 14, 6);
    r.animal(MobType::Chicken, 20, -7);
    r.animal(MobType::Rabbit, 22, 6);
    let took = until_ended(&mut r, 40 * MINUTE);
    eprintln!("seed-the-island, many kinds: {:.1} min", took as f64 / MINUTE as f64);
    assert_eq!(r.scn.place_recovery().unwrap().ways(), vec!["life"]);
}

// ── First Hearth ─────────────────────────────────────────────────────

/// The First Hearth trial in a flat world made by the trial launch's own pace
/// path, its arena built, a seat at spawn.
struct HearthRig {
    def: ScenarioDef,
    world: World,
    bg: BiomeGenerator,
    ecs: hecs::World,
    registry: BlockRegistry,
    scn: ScenarioState,
    ticks: u64,
    steps: u32,
}

impl HearthRig {
    fn new(steps: Option<u32>) -> Self {
        let def = def("first-hearth");
        let (mut world, bg) = flat_world(5);
        // The launch's named path writes the meta's pace; the world mirrors it.
        let mut meta = crate::save::WorldMeta::new("first-hearth");
        meta.world_type = "flat".into();
        place_trial::turn::set_trial_world_pace(&mut meta, &def);
        assert_eq!(meta.pace, 1, "First Hearth's world is made at Sprint");
        world.apply_meta_rules(&meta);
        assert_eq!(world.pace, 1);
        let mut ecs = hecs::World::new();
        let mut water = WaterSystem::new();
        let mut lava = crate::lava::LavaSystem::new();
        crate::arena_build::build_arena(&mut world, &mut water, &mut lava, &mut ecs, &crate::block::BlockRegistry::new(), ORIGIN, def.arena.as_ref().unwrap());
        let steps = steps.unwrap_or_else(|| place_trial::turn::effective_place_steps(Some(def.tuning.place_steps), true));
        let scn = ScenarioState::new(def.clone());
        Self { def, world, bg, ecs, registry: BlockRegistry::new(), scn, ticks: 0, steps }
    }

    /// One game tick: on a Places tick, the trial's steps, then the PlaceCamp edge.
    fn tick(&mut self) {
        self.ticks += 1;
        if !crate::places_phase::is_step_tick(self.ticks) {
            return;
        }
        let bodies = [Vec3::new(0.5, 80.0, 0.5)];
        for _ in 0..self.steps {
            crate::places_phase::run(&mut self.world, &self.ecs, &self.bg, &self.registry, &bodies, &[], self.ticks);
        }
        if !self.scn.is_ended() && !self.scn.place_track().camp_told && place_trial::turn::any_camp(&self.world.places) {
            self.scn.place_track_mut().camp_told = true;
            self.scn.on_event(ChallengeEvent::PlaceCamp);
        }
    }

    /// Set a Hearth down at `cell` as the local placement arm does, firing
    /// `FoundPlace` when it founded one.
    fn place_hearth(&mut self, cell: (i32, i32, i32)) -> bool {
        let who = crate::authorship::AuthorKey::Local(0);
        let old = self.world.get_block(cell.0, cell.1, cell.2);
        let edit = crate::places_edit::judge(&self.world, cell, old, block::HEARTH, Some(&who), false).expect("a Hearth may go here");
        self.world.place_player_block(cell.0, cell.1, cell.2, block::HEARTH);
        crate::places_edit::apply(&mut self.world, edit, cell, Some(&who), false);
        let founded = place_trial::turn::founded(edit, &self.world.places, cell);
        if founded {
            self.scn.on_event(ChallengeEvent::FoundPlace);
        }
        founded
    }

    /// A kitchen: the kit's second campfire and bread in the arena's chest beside it.
    fn kitchen(&mut self) {
        self.world.set_block(ORIGIN.0 + 3, ORIGIN.1, ORIGIN.2 + 2, block::CAMPFIRE);
        let mut chest = crate::chest::ChestData::new();
        chest.slots[0] = Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Bread, 8));
        self.world.insert_chest((ORIGIN.0 + 2, ORIGIN.1, ORIGIN.2 + 2), chest);
    }

    /// A Feast held at the kit's table: it leaves a Feast Marker.
    fn feast(&mut self) {
        self.world.set_block(ORIGIN.0 - 3, ORIGIN.1, ORIGIN.2 + 3, block::FEAST_MARKER);
    }

    fn place(&self) -> &crate::places::state::Place {
        self.world.places.places.values().next().expect("a Place")
    }
}

#[test]
fn first_hearth_founds_a_place_and_feeds_it_to_a_camp_in_minutes() {
    let mut r = HearthRig::new(None);
    // Step 1: the Hearth is crafted (the kit holds its eight cobblestone and a campfire).
    let kit = |n: &str| r.def.kit.iter().find(|k| k.name == n).map_or(0, |k| k.count);
    assert!(kit("cobblestone") >= 8 && kit("campfire") >= 2, "a Hearth and a kitchen fire in the kit");
    r.scn.on_event(ChallengeEvent::CraftItem { item: crate::item_kind::ItemKind::from_name("hearth") });
    assert_eq!(r.scn.current_step(), Some(1));
    // Step 2: set it down on open ground near spawn: a founding.
    assert!(r.place_hearth((ORIGIN.0 - 2, ORIGIN.1, ORIGIN.2 - 2)), "the Hearth founds a Place");
    assert_eq!(r.scn.current_step(), Some(2));
    assert_eq!(r.world.places.places.len(), 1);
    // Fed by the pen's three kinds of animal, a kitchen and a Feast.
    r.kitchen();
    r.feast();
    let start = r.ticks;
    for _ in 0..(15 * MINUTE) {
        r.tick();
        if r.scn.is_ended() {
            break;
        }
    }
    let p = r.place();
    assert!(r.scn.is_ended(), "never a Camp: stage {:?} life {} capacity {:?} rungs {:?}", p.stage(), p.life, p.capacity, p.rungs);
    let took = r.ticks - start;
    eprintln!("first-hearth: a Camp {:.1} min after the place was fed", took as f64 / MINUTE as f64);
    assert!(took > MINUTE / 2, "not at once: {took}");
    assert!(took < 8 * MINUTE, "minutes, not an hour: {took}");
    assert_eq!(r.place().stage(), crate::places::state::Stage::Camp);
}

#[test]
fn first_hearth_the_animals_alone_do_not_make_a_camp_and_the_tempo_is_what_makes_it_minutes() {
    // Only the pen: food short, no Camp.
    let mut r = HearthRig::new(None);
    assert!(r.place_hearth((ORIGIN.0 - 2, ORIGIN.1, ORIGIN.2 - 2)));
    for _ in 0..(8 * MINUTE) {
        r.tick();
    }
    assert!(!place_trial::turn::any_camp(&r.world.places), "animals alone: {:?}", r.place().rungs);
    // Fed, at the world's own tempo: after the same time it is nowhere near.
    let mut slow = HearthRig::new(Some(1));
    assert!(slow.place_hearth((ORIGIN.0 - 2, ORIGIN.1, ORIGIN.2 - 2)));
    slow.kitchen();
    slow.feast();
    for _ in 0..(4 * MINUTE) {
        slow.tick();
    }
    assert!(!place_trial::turn::any_camp(&slow.world.places), "at 1 step a tick: {:?}", slow.place().rungs);
}

#[test]
fn first_hearth_objective_is_craft_found_and_camp() {
    let d = def("first-hearth");
    let Objective::Sequence { steps } = &d.objective else { panic!("a Sequence") };
    let events: Vec<_> = steps
        .iter()
        .map(|s| match s {
            Objective::Action { event, .. } => event.clone(),
            other => panic!("an Action, not {other:?}"),
        })
        .collect();
    assert!(matches!(events[0], ChallengeEvent::CraftItem { item: Some(_) }));
    assert_eq!(events[1..], [ChallengeEvent::FoundPlace, ChallengeEvent::PlaceCamp]);
    assert_eq!(place_trial::turn::trial_pace(&d), 1, "Sprint");
    assert!(d.tuning.place_steps > 1, "a tempo of its own");
}
