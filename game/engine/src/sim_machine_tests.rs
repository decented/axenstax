use super::*;
use crate::item::{ItemStack, MaterialId};

fn step_world(world: &mut World, batch: &mut MachineBatch) {
    step_collecting(world, batch, &mut Vec::new());
}

fn step_collecting(world: &mut World, batch: &mut MachineBatch, changes: &mut Vec<BlockChange>) {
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
    step(
        &mut ctx,
        MachineRules {
            raining: false,
            seed: 42,
            can_detonate: false,
            mode: crate::play_mode::PlayMode::Survival,
        },
        &LocalMachineState::default(),
        batch,
        changes,
        |_, _| {},
    );
}

fn ready_furnace() -> crate::furnace::FurnaceData {
    crate::furnace::FurnaceData {
        input: Some(ItemStack::new_material(MaterialId::Copper, 1)),
        smelt_progress: 199,
        smelt_total: 200,
        fuel_ticks_remaining: 10,
        ..Default::default()
    }
}

/// Tick determinism (Spec 01 §4.1.4): more furnaces finish than a batch has
/// room for, and the ones that get in are the lowest positions, not whichever
/// the hash map offered first. A deferred furnace is untouched, so its
/// completion, and everything after it, moves to a later pass.
#[test]
fn a_full_batch_takes_the_lowest_furnaces_in_position_order() {
    let mut world = World::new();
    let total = MAX_MACHINE_FACTS as i32 + 12;
    for x in 0..total {
        world.set_block(x, 64, 0, block::FURNACE);
        world.insert_furnace((x, 64, 0), ready_furnace());
    }
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    let finished: Vec<MachineFact> = (0..MAX_MACHINE_FACTS as i32)
        .map(|x| MachineFact::FurnaceCompleted((x, 64, 0)))
        .collect();
    assert_eq!(batch.facts(), &finished[..]);
    for x in MAX_MACHINE_FACTS as i32..total {
        let furnace = world.furnace_at((x, 64, 0)).unwrap();
        assert_eq!(furnace.smelt_progress, 199, "furnace at x {x} was deferred");
    }
}

/// Tick determinism (Spec 01 §4.1.4): campfires stacked in one column, each
/// burning out this pass with smoke above it. The block changes come out in
/// position order. The block state alone can't tell the order: the lower
/// fire's clear stops at the upper fire, the upper one's flip touches only its
/// own cell, so they end the same either way (asserted first, and a mutation
/// that removes the sort still gets past it).
#[test]
fn stacked_campfires_emit_their_changes_in_position_order() {
    const STACKS: i32 = 8;
    let (lower, upper) = (64, 67);
    let mut world = World::new();
    for x in 0..STACKS {
        for y in [lower, upper] {
            world.set_block(x, y, 0, block::CAMPFIRE);
            world.insert_campfire(
                (x, y, 0),
                crate::campfire::CampfireData {
                    fuel_ticks: 0,
                    smoke_ticks: 1,
                    ..Default::default()
                },
            );
        }
        // One pillar running through the upper fire, as it stands once a fire
        // is placed in a lower fire's smoke.
        for y in lower + 1..upper {
            world.set_block(x, y, 0, block::CAMPFIRE_SMOKE);
        }
        for y in upper + 1..=upper + crate::campfire::SMOKE_PILLAR_HEIGHT {
            world.set_block(x, y, 0, block::CAMPFIRE_SMOKE);
        }
    }
    let mut changes = Vec::new();
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_collecting(&mut world, &mut batch, &mut changes);

    let mut expected = Vec::new();
    for x in 0..STACKS {
        assert_eq!(world.get_block(x, lower, 0), block::CAMPFIRE_UNLIT);
        assert_eq!(world.get_block(x, upper, 0), block::CAMPFIRE_UNLIT);
        for y in (lower + 1..upper).chain(upper + 1..=upper + crate::campfire::SMOKE_PILLAR_HEIGHT) {
            assert_eq!(world.get_block(x, y, 0), block::AIR, "smoke at ({x}, {y}) cleared");
        }
        expected.push((x, lower, block::CAMPFIRE_UNLIT));
        expected.extend((lower + 1..upper).map(|y| (x, y, block::AIR)));
        expected.push((x, upper, block::CAMPFIRE_UNLIT));
        expected.extend((upper + 1..=upper + crate::campfire::SMOKE_PILLAR_HEIGHT).map(|y| (x, y, block::AIR)));
    }
    let emitted: Vec<_> = changes.iter().map(|c| (c.x, c.y, c.new_block)).collect();
    assert_eq!(emitted, expected);
}

#[test]
fn d4_machines_completion_capacity_defers_without_losing_input_or_facts() {
    let mut world = World::new();
    for x in 0..=MAX_MACHINE_FACTS as i32 {
        world.set_block(x, 64, 0, block::FURNACE);
        world.insert_furnace((x, 64, 0), ready_furnace());
    }
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(batch.facts().len(), MAX_MACHINE_FACTS);
    assert!(batch.owned_bytes() <= MAX_MACHINE_BYTES);
    assert_eq!(
        world
            .iter_furnaces()
            .filter(|(_, f)| f.output.is_some())
            .count(),
        MAX_MACHINE_FACTS
    );
    let pending: Vec<_> = world
        .iter_furnaces()
        .filter(|(_, f)| f.input.is_some())
        .collect();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].1.smelt_progress, 199);
    assert_eq!(
        pending[0].1.fuel_ticks_remaining, 10,
        "deferred furnace has not mutated"
    );
    let mut next = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut next);
    assert_eq!(next.facts().len(), 1);
    assert_eq!(
        world
            .iter_furnaces()
            .filter(|(_, f)| f.output.is_some())
            .count(),
        MAX_MACHINE_FACTS + 1
    );
    assert!(world.iter_furnaces().all(|(_, f)| f.input.is_none()));
}

#[test]
fn d4_machines_full_batch_leaves_expiring_fuse_armed_then_delivers_once() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    world.set_block(pos.0, pos.1, pos.2, block::BLASTING_KEG);
    let mut keg = crate::power::PowerDeviceData::new(
        crate::power::PowerDeviceKind::BlastingKeg,
        crate::meta::Facing::Up,
    );
    keg.charge = 1;
    world.insert_power_device(pos, keg);
    let mut full = MachineBatch::reserve(true).unwrap();
    full.facts
        .resize(MAX_MACHINE_FACTS, MachineFact::PistonUsed);
    step_world(&mut world, &mut full);
    assert_eq!(world.power_device_at(pos).unwrap().charge, 1);
    let mut next = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut next);
    assert_eq!(world.power_device_at(pos).unwrap().charge, 0);
    assert!(
        matches!(next.facts(), [MachineFact::Keg { pos: cell, detonated: false, .. }] if *cell == pos)
    );
    let mut last = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut last);
    assert!(last.facts().is_empty(), "spent fuse never delivers twice");
}

fn anchor(pos: Cell) -> crate::plan::ConstructionAnchorData {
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
    }
}

/// Tick determinism (Spec 01 §4.1.4; T §7.2): Plans that stamp on the same tick do so in anchor
/// (cell) order, not whichever the hash map offered first, so which of two Plans takes a seen set's
/// last slot never depends on hash order. Twelve anchors, 20 cells apart along x: the stamps come out
/// grouped by anchor, lowest first (an unsorted walk of twelve is in order one time in 479 million).
#[test]
fn plans_that_stamp_on_the_same_tick_do_so_in_anchor_order() {
    let mut world = World::new();
    let xs: Vec<i32> = (0..12).map(|i| 20 * i).collect();
    for &x in &xs {
        for dx in 0..3 {
            for dz in 0..3 {
                world.set_block(x + dx, 63, dz, block::STONE);
            }
        }
        world.construction_anchors.insert((x, 64, 0), anchor((x, 64, 0)));
    }
    let mut changes = Vec::new();
    step_collecting(&mut world, &mut MachineBatch::reserve(true).unwrap(), &mut changes);
    let order: Vec<i32> = changes.iter().map(|c| c.x.div_euclid(20)).collect();
    assert_eq!(order.len(), 2 * xs.len(), "each Plan stamped its two cells: {order:?}");
    assert!(order.windows(2).all(|w| w[0] <= w[1]), "stamps are in anchor order: {order:?}");
}

#[test]
fn d4_machines_generic_construction_leaves_commission_lifecycle_as_sole_owner() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    world.set_block(0, 63, 0, block::STONE);
    let mut data = anchor(pos);
    data.builder_credit = Some(crate::builder::BuilderCredit {
        villager_name: "Builder".into(),
        village_name: None,
        commissioner_npub: "local-player-0".into(),
    });
    world.construction_anchors.insert(pos, data);
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    let saved = &world.construction_anchors[&pos];
    assert_eq!((saved.placed_index, saved.pace_counter), (0, 0));
    assert!(world.architect_plaques.is_empty());
}

#[test]
fn d4_machines_construction_waits_for_all_targets_before_pace_or_material_writes() {
    let mut world = World::new();
    let pos = (15, 64, 0);
    world.set_block(15, 63, 0, block::STONE);
    world.construction_anchors.insert(pos, anchor(pos));
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(world.construction_anchors[&pos].pace_counter, 0);
    assert_eq!(world.construction_anchors[&pos].placed_index, 0);
    assert!(!world.is_column_present_at(16, 0));
    world.set_block(16, 63, 0, block::STONE);
    step_world(&mut world, &mut batch);
    assert!(
        world
            .construction_anchors
            .get(&pos)
            .is_none_or(|data| data.placed_index > 0)
    );
}

#[test]
fn d4_machines_malformed_restored_anchor_does_not_write_outside_declared_dimensions() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    world.set_block(0, 63, 0, block::STONE);
    let mut data = anchor(pos);
    data.plan.width = 0;
    world.construction_anchors.insert(pos, data);
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(world.construction_anchors[&pos].pace_counter, 0);
    assert!(world.architect_plaques.is_empty());
}

#[test]
fn d4_machines_cosmetic_build_name_and_owned_allocations_are_bounded() {
    let mut batch = MachineBatch::reserve(true).unwrap();
    batch.build_finished(&"🦎".repeat(1000));
    assert!(batch.building_completed);
    assert_eq!(batch.build_name.len(), BUILD_NAME_BYTES);
    assert!(batch.owned_bytes() <= MAX_MACHINE_BYTES);
    let large = Vec::with_capacity(MAX_MACHINE_BYTES / std::mem::size_of::<MachineFact>() + 1);
    batch.facts = large;
    assert!(
        batch.owned_bytes() > MAX_MACHINE_BYTES,
        "capacity is charged even with length zero"
    );
}

/// Living world S1 — through the shared machines phase (the one every path
/// runs): a survival Plan that skipped a Commons Stone over a Plot hands the
/// stone back as a ground item when the build completes.
#[test]
fn s1_a_plan_that_skips_a_claim_cell_spills_its_item_when_it_completes() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    for x in 0..3 {
        for z in 0..3 {
            world.set_block(x, 63, z, block::STONE);
        }
    }
    world.plots.push(crate::plot::PlotData::from_marker(
        crate::plot::PlotOwner::Npub("npub1someoneelse".into()),
        1,
        64,
        1,
    ));
    let mut data = anchor(pos);
    data.plan.cells[4].block_id = block::COMMONS_STONE;
    data.is_creative_build = false;
    data.locked_materials = vec![
        ItemStack::new_block(block::STONE, 8),
        ItemStack::new_block(block::COMMONS_STONE, 1),
    ];
    world.construction_anchors.insert(pos, data);
    let (mut ecs, mut water, mut lava, mut fire) = (
        hecs::World::new(),
        crate::water::WaterSystem::new(),
        crate::lava::LavaSystem::new(),
        crate::fire::FireSystem::new(),
    );
    let registry = crate::block::BlockRegistry::new();
    let mut batch = MachineBatch::reserve(true).unwrap();
    for tick in 0..12u64 {
        let mut ctx = MachineCtx {
            world: &mut world,
            ecs: &mut ecs,
            water: &mut water,
            lava: &mut lava,
            fire: &mut fire,
            registry: &registry,
            tick,
        };
        step(
            &mut ctx,
            MachineRules { raining: false, seed: 42, can_detonate: false, mode: crate::play_mode::PlayMode::Survival },
            &LocalMachineState::default(),
            &mut batch,
            &mut Vec::new(),
            |_, _| {},
        );
    }
    assert!(!world.construction_anchors.contains_key(&pos), "the build completed");
    assert!(batch.building_completed);
    let items: Vec<_> = ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .map(|(_, it)| it.stack.clone())
        .collect();
    assert_eq!(items, vec![ItemStack::new_block(block::COMMONS_STONE, 1)], "the skipped stone is on the ground");
}

/// Tier 3 S2 (T §7.5) — a full batch holds the last keg back with its lighter row: three kegs whose
/// fuses run out in one pass, room for two, and the one held back (the highest cell, since the sweep
/// goes in cell order) stays at fuse 1 keeping its row, which the next pass takes with it.
#[test]
fn a_full_batch_holds_the_last_keg_back_with_its_lighter_row() {
    let mut world = World::new();
    let furnaces = MAX_MACHINE_FACTS as i32 - 2;
    for x in 0..furnaces {
        world.set_block(x, 64, 0, block::FURNACE);
        world.insert_furnace((x, 64, 0), ready_furnace());
    }
    let kegs = [(200, 64, 0), (203, 64, 0), (206, 64, 0)];
    let keys = [
        crate::authorship::AuthorKey::Local(0),
        crate::authorship::AuthorKey::Local(1),
        crate::authorship::AuthorKey::Npub("npub1other".into()),
    ];
    // Inserted high cell first: the held-back keg is the highest cell, not the last one made.
    for (cell, key) in kegs.iter().zip(&keys).rev() {
        world.set_block(cell.0, cell.1, cell.2, block::BLASTING_KEG);
        let mut d = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::BlastingKeg, crate::meta::Facing::Up);
        d.charge = 1;
        world.insert_power_device(*cell, d);
        world.places.lighters.insert(*cell, key.clone());
    }
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    let went: Vec<Cell> = batch
        .facts()
        .iter()
        .filter_map(|f| match f {
            MachineFact::Keg { pos, .. } => Some(*pos),
            _ => None,
        })
        .collect();
    assert_eq!(went, vec![kegs[0], kegs[1]], "the two lowest cells took the room");
    assert_eq!(world.places.lighters.keys().copied().collect::<Vec<_>>(), vec![kegs[2]], "only the held-back keg keeps its row");
    assert_eq!(world.places.lighters[&kegs[2]], keys[2]);
    assert_eq!(world.power_device_at(kegs[2]).unwrap().charge, 1, "held at one");
    assert!(world.places.due_kegs.is_empty());

    let mut next = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut next);
    assert!(next.facts().iter().any(|f| matches!(f, MachineFact::Keg { pos, .. } if *pos == kegs[2])), "it goes next pass");
    assert!(world.places.lighters.is_empty(), "and its row is taken with it");
}

// ── Tier 3 S7 (T §8, test T10): a crew's beat in the outbox ──────────

/// A Survival build of the 3 x 3 stone Plan at `pos` with its nine stone locked, a crew row, at pace 2, and its
/// floor and columns in.
fn crew_site(world: &mut World, pos: Cell) {
    world.pace = 2;
    for dx in 0..3 {
        for dz in 0..3 {
            world.set_block(pos.0 + dx, pos.1, pos.2 + dz, block::STONE);
        }
    }
    let mut data = anchor(pos);
    data.is_creative_build = false;
    data.locked_materials = vec![crate::item::ItemStack::new_block(block::STONE, 9)];
    world.construction_anchors.insert(pos, data);
    world.places.crews.insert(pos);
}

#[test]
fn a_crews_stamp_is_one_record_naming_its_last_cell_and_the_final_beat_shows() {
    let mut world = World::new();
    let pos = (0, 64, 0);
    crew_site(&mut world, pos);
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(world.construction_anchors[&pos].placed_index, 4, "the crew's pace");
    assert_eq!(batch.crew_visuals, vec![CrewVisual { anchor: pos, cell: (1, 65, 0) }], "one record, the beat's last stamp");
    // The beat that finishes the build (cells 8 and 9 of 9) shows too, recorded before the completion.
    step_world(&mut world, &mut MachineBatch::reserve(true).unwrap());
    let mut last = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut last);
    assert!(!world.construction_anchors.contains_key(&pos), "completed");
    assert!(last.building_completed);
    assert_eq!(last.crew_visuals, vec![CrewVisual { anchor: pos, cell: (2, 65, 2) }], "the final beat's record");
}

#[test]
fn a_crews_beat_that_settles_or_skips_records_nothing() {
    // Settled: every cell of the first beat already stands as designed and the lock is empty (presettled), so
    // nothing new is stamped.
    let mut world = World::new();
    let pos = (0, 64, 0);
    crew_site(&mut world, pos);
    for (dx, dz) in [(0, 0), (0, 1), (0, 2), (1, 0)] {
        world.place_player_block(dx, 65, dz, block::STONE);
    }
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(world.construction_anchors[&pos].placed_index, 4, "four settled");
    assert!(batch.crew_visuals.is_empty(), "a settlement is no stamp");
    // Skipped: nothing locked and nothing free (no Place), so every cell is skipped.
    let mut world = World::new();
    crew_site(&mut world, pos);
    world.construction_anchors.get_mut(&pos).unwrap().locked_materials.clear();
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(world.construction_anchors[&pos].placed_index, 4, "four skipped");
    assert!(batch.crew_visuals.is_empty(), "a skip is no stamp");
    // And an ordinary build's stamps are no crew's.
    let mut world = World::new();
    crew_site(&mut world, pos);
    world.places.crews.clear();
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(world.construction_anchors[&pos].placed_index, 2);
    assert!(batch.crew_visuals.is_empty());
}

#[test]
fn the_dedicated_route_carries_no_crew_record_and_a_full_outbox_never_holds_a_stamp() {
    let pos = (0, 64, 0);
    let mut world = World::new();
    crew_site(&mut world, pos);
    let mut dedicated = MachineBatch::reserve(false).unwrap();
    step_world(&mut world, &mut dedicated);
    assert_eq!(world.construction_anchors[&pos].placed_index, 4, "real stamps at the crew's pace");
    assert!(dedicated.crew_visuals.is_empty() && dedicated.crew_visuals.capacity() == 0, "no local delivery, no record");
    // The production dedicated caller's own batch is pinned through its real tick in
    // `test_integration::crews::a_dedicated_server_runs_a_moved_crew_four_cells_a_beat` (`DEDICATED_CREW_RECORDS`).
    // More crews than the outbox holds: the first eight in cell order are shown (the cap is eight, T §8 as
    // built; pinned as a number, not read back from the constant), every build advances.
    let mut world = World::new();
    let sites: Vec<Cell> = (0..11).map(|i| (20 * i, 64, 0)).collect();
    for &s in &sites {
        crew_site(&mut world, s);
    }
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(batch.crew_visuals.len(), 8, "full at eight");
    assert_eq!(batch.crew_visuals.iter().map(|v| v.anchor).collect::<Vec<_>>(), sites[..8].to_vec());
    assert!(sites.iter().all(|s| world.construction_anchors[s].placed_index == 4), "the world still advances");
    assert!(batch.owned_bytes() <= MAX_MACHINE_BYTES);
}

#[test]
fn the_crew_records_capacity_is_charged_to_the_outbox() {
    let mut batch = MachineBatch::reserve(true).unwrap();
    assert!(batch.crew_visuals.capacity() >= MAX_VISUALS, "reserved up front");
    let before = batch.owned_bytes();
    batch.crew_visuals = Vec::with_capacity(MAX_MACHINE_BYTES / std::mem::size_of::<CrewVisual>() + 1);
    assert!(batch.owned_bytes() > MAX_MACHINE_BYTES, "capacity is charged even with length zero");
    assert!(batch.owned_bytes() > before);
}

#[test]
fn campfire_sound_records_only_the_finishing_beat_and_never_defers_cooking() {
    let sites: Vec<Cell> = (0..11).map(|i| (i, 64, 0)).collect();
    let mut world = World::new();
    for &pos in &sites {
        world.set_block(pos.0, pos.1, pos.2, block::CAMPFIRE);
        let mut data = crate::campfire::CampfireData { fuel_ticks: 10, ..Default::default() };
        data.slots[0] = crate::campfire::CookSlot {
            item: Some(MaterialId::RawFish),
            progress_ticks: crate::campfire::COOK_TICKS_PER_ITEM - 1,
        };
        world.insert_campfire(pos, data);
    }
    let mut batch = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut batch);
    assert_eq!(batch.beat_sounds, sites[..MAX_VISUALS].iter().copied()
        .map(|pos| (pos, BeatSound::Cooked)).collect::<Vec<_>>());
    assert!(sites.iter().all(|&pos| world.campfire_at(pos).unwrap().first_cooked_slot().is_some()));
    let mut next = MachineBatch::reserve(true).unwrap();
    step_world(&mut world, &mut next);
    assert!(next.beat_sounds.is_empty(), "finished slots do not repeat the cue");
    assert!(batch.owned_bytes() <= MAX_MACHINE_BYTES);
}

#[test]
fn a_dedicated_batch_never_reserves_or_retains_machine_sound_records() {
    let mut batch = MachineBatch::reserve(false).unwrap();
    batch.sound((0, 64, 0), BeatSound::Piston);
    assert_eq!(batch.beat_sounds.capacity(), 0);
    assert!(batch.beat_sounds.is_empty());
}
