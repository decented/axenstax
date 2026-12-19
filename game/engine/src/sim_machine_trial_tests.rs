//! The Trials' machine outcomes (Trials audit P1-8): `PlanBuilt` when an auto-build completes and
//! `WorksOutput` when a Works machine's beat commits its item, counted once each in the local batch
//! apart from its facts (so a full batch loses none) and never in a dedicated server's (it delivers
//! nothing locally).
use super::*;
use crate::block::WoodSpecies;
use crate::item::{ItemStack, MaterialId};
use crate::meta::Facing;
use crate::places::works::{self, BLOOMERY_KIND, SAWMILL_KIND, STONE_MILL_KIND};
use crate::power::{PowerDeviceData, PowerDeviceKind};

fn step_with(world: &mut World, batch: &mut MachineBatch) {
    let (mut ecs, mut water, mut lava, mut fire) = (
        hecs::World::new(),
        crate::water::WaterSystem::new(),
        crate::lava::LavaSystem::new(),
        crate::fire::FireSystem::new(),
    );
    let registry = crate::block::BlockRegistry::new();
    let mut ctx = MachineCtx {
        world,
        ecs: &mut ecs,
        water: &mut water,
        lava: &mut lava,
        fire: &mut fire,
        registry: &registry,
        tick: 4,
    };
    let rules = MachineRules { raining: false, seed: 42, can_detonate: false, mode: crate::play_mode::PlayMode::Creative };
    step(&mut ctx, rules, &LocalMachineState::default(), batch, &mut Vec::new(), |_, _| {});
}

/// One local machine step: the trial outcomes it counted.
fn local_step(world: &mut World) -> TrialOutcomes {
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_with(world, &mut batch);
    batch.trial_outcomes()
}

/// Only this Works kind made something, once.
fn only_works(kind: u8) -> TrialOutcomes {
    let mut out = TrialOutcomes::default();
    out.works[TrialOutcomes::works_slot(kind).unwrap()] = 1;
    out
}

/// A power block as a player's placement leaves it: the block, its device, and a Works block's record.
fn put(world: &mut World, cell: Cell, id: block::BlockId) {
    world.set_block(cell.0, cell.1, cell.2, id);
    if let Some(kind) = crate::power::device_kind_for_block(id) {
        world.insert_power_device(cell, PowerDeviceData::new(kind, Facing::North));
    }
    works::follow_block(world, cell, block::AIR, id);
}

/// A latched Lever beside `cell`, on the +x side.
fn lever_on(world: &mut World, cell: Cell) {
    let at = (cell.0 + 1, cell.1, cell.2);
    world.set_block(at.0, at.1, at.2, block::LEVER);
    let mut d = PowerDeviceData::new(PowerDeviceKind::Lever, Facing::North);
    d.on = true;
    world.insert_power_device(at, d);
}

/// Put the record one step short of its beat.
fn due(world: &mut World, cell: Cell) {
    let m = world.places.machines.get_mut(&cell).expect("a Works record");
    m.timer = works::period_of(m.kind).unwrap() - crate::sim_clock::MACHINE_BEAT as u32;
}

#[test]
fn a_finished_auto_build_fires_plan_built_once() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    for dx in 0..3 {
        for dz in 0..3 {
            world.set_block(dx, 63, dz, block::STONE);
        }
    }
    world.construction_anchors.insert(
        pos,
        crate::plan::ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor: pos,
            placed_index: 0,
            locked_materials: Vec::new(),
            is_creative_build: true,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    let mut built = 0;
    let mut steps = 0;
    while world.construction_anchors.contains_key(&pos) {
        built += local_step(&mut world).plans_built;
        steps += 1;
        assert!(steps < 100, "the build never finished");
    }
    assert!(steps > 1, "a nine-cell build takes more than one beat");
    assert_eq!(built, 1, "one finished build, one fact");
    for _ in 0..4 {
        assert_eq!(local_step(&mut world).plans_built, 0, "nothing after the build is done");
    }
}

/// A powered Sawmill at `mill` with a chest below it, a grove of four oak saplings and one grown oak.
fn sawmill_rig(world: &mut World, mill: Cell) {
    put(world, mill, block::SAWMILL);
    lever_on(world, mill);
    world.set_block(mill.0, mill.1 - 1, mill.2, block::CHEST);
    for i in 0..4 {
        world.set_block(mill.0 - 3 + i, mill.1, mill.2 - 4, block::sapling_block_for(WoodSpecies::Oak));
    }
    let (tx, tz) = (mill.0 + 2, mill.2);
    world.set_block(tx, mill.1 - 1, tz, block::DIRT);
    for y in 0..3 {
        world.set_block(tx, mill.1 + y, tz, block::log_block_for(WoodSpecies::Oak));
    }
}

#[test]
fn a_committed_sawmill_beat_fires_works_output_once() {
    let mut world = World::new();
    let mill = (40, 64, 40);
    sawmill_rig(&mut world, mill);
    // Not yet due: nothing.
    assert_eq!(local_step(&mut world), TrialOutcomes::default());
    due(&mut world, mill);
    assert_eq!(local_step(&mut world), only_works(SAWMILL_KIND), "the beat felled the tree into the chest");
    assert_eq!(world.get_block(mill.0 + 2, mill.1 + 1, mill.2), block::AIR, "the tree is down");
    // The timer was reset by the beat: the next step records nothing.
    assert_eq!(local_step(&mut world), TrialOutcomes::default());
    // A due beat with nothing to fell commits nothing and records nothing.
    due(&mut world, mill);
    assert_eq!(local_step(&mut world), TrialOutcomes::default(), "no grown tree left, no output, no fact");
}

#[test]
fn a_dedicated_servers_batch_records_no_machine_fact() {
    let mut world = World::new();
    let mill = (40, 64, 40);
    sawmill_rig(&mut world, mill);
    due(&mut world, mill);
    let mut batch = MachineBatch::reserve(false).unwrap();
    step_with(&mut world, &mut batch);
    assert_eq!(world.get_block(mill.0 + 2, mill.1 + 1, mill.2), block::AIR, "the beat still ran");
    assert!(batch.facts().is_empty(), "a dedicated server delivers nothing locally");
    assert_eq!(batch.trial_outcomes(), TrialOutcomes::default(), "and counts nothing");
}

#[test]
fn a_stone_mill_and_a_bloomery_each_fire_their_own_kind() {
    let mut world = World::new();
    // A Stone Mill on natural stone with a chest above.
    let mill = (10, 64, 10);
    world.set_block(mill.0, mill.1 - 1, mill.2, block::STONE);
    put(&mut world, mill, block::STONE_MILL);
    lever_on(&mut world, mill);
    world.set_block(mill.0, mill.1 + 1, mill.2, block::CHEST);
    due(&mut world, mill);
    assert_eq!(local_step(&mut world), only_works(STONE_MILL_KIND));

    // A Bloomery fed by that mill: coal in the chest above, a chest below, power.
    let bloom = (14, 64, 10);
    put(&mut world, bloom, block::BLOOMERY);
    lever_on(&mut world, bloom);
    world.set_block(bloom.0, bloom.1 - 1, bloom.2, block::CHEST);
    world.set_block(bloom.0, bloom.1 + 1, bloom.2, block::CHEST);
    let mut fuel = crate::chest::ChestData::new();
    fuel.slots[0] = Some(ItemStack::new_material(MaterialId::Coal, 1));
    world.insert_chest((bloom.0, bloom.1 + 1, bloom.2), fuel);
    world.places.machines.get_mut(&bloom).unwrap().timer = works::BLOOMERY_PERIOD - crate::sim_clock::MACHINE_BEAT as u32;
    // Keep the Stone Mill off its beat so only the Bloomery commits.
    world.places.machines.get_mut(&mill).unwrap().timer = 0;
    let out = local_step(&mut world);
    assert_eq!(out.works_of(BLOOMERY_KIND), 1, "{out:?}");
    assert_eq!(out.works_of(STONE_MILL_KIND), 0, "{out:?}");
}

/// A batch already holding 128 facts (a busy four ticks) still delivers the
/// Plan that finished in it and the mill's output: they are counted apart.
#[test]
fn a_full_fact_batch_still_delivers_plan_built_and_works_output() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    for dx in 0..3 {
        for dz in 0..3 {
            world.set_block(dx, 63, dz, block::STONE);
        }
    }
    world.construction_anchors.insert(
        pos,
        crate::plan::ConstructionAnchorData {
            plan: crate::plan::PlanData::debug_3x3_stone(),
            rotations: 0,
            anchor: pos,
            placed_index: 0,
            locked_materials: Vec::new(),
            is_creative_build: true,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    let mill = (40, 64, 40);
    sawmill_rig(&mut world, mill);
    let mut total = TrialOutcomes::default();
    let mut steps = 0;
    while world.construction_anchors.contains_key(&pos) {
        if steps == 0 {
            due(&mut world, mill);
        }
        let mut batch = MachineBatch::reserve(true).unwrap();
        while batch.room() {
            batch.record(MachineFact::PistonUsed);
        }
        step_with(&mut world, &mut batch);
        assert_eq!(batch.facts().len(), MAX_MACHINE_FACTS);
        let got = batch.trial_outcomes();
        total.plans_built += got.plans_built;
        total.works[0] += got.works[0];
        steps += 1;
        assert!(steps < 100, "the build never finished");
    }
    assert_eq!(total.plans_built, 1, "the finished Plan is delivered");
    assert_eq!(total.works_of(SAWMILL_KIND), 1, "the mill's planks are delivered");
    let events: Vec<_> = total.events().collect();
    assert_eq!(
        events,
        vec![
            crate::scenario::ChallengeEvent::PlanBuilt,
            crate::scenario::ChallengeEvent::WorksOutput { kind: crate::scenario::WorksMachine::Sawmill }
        ]
    );
}
