use super::*;
use crate::mob::MobType;

fn items(ecs: &hecs::World, m: crate::item::MaterialId) -> u32 {
    ecs.query::<&crate::entity::ItemEntity>()
        .iter()
        .filter(|(_, it)| it.stack.item == crate::item::Item::Material(m))
        .map(|(_, it)| u32::from(it.stack.count))
        .sum()
}

/// The product phase lays one chicken egg per cadence (the first at once),
/// however often it runs within one.
#[test]
fn products_lay_one_chicken_egg_per_cadence() {
    let mut ecs = hecs::World::new();
    crate::entity::spawn_mob(&mut ecs, MobType::Chicken, Vec3::new(0.5, 80.0, 0.5));
    let interval = crate::animal_products::EGG_LAY_INTERVAL_TICKS;
    for tick in 0..=2 * interval {
        products(&mut ecs, tick);
    }
    assert_eq!(items(&ecs, crate::item::MaterialId::Egg), 3, "ticks 0, one cadence and two");
}

/// A Lead past its slack pulls the mob toward its holder, over whatever
/// velocity the AI gave it.
#[test]
fn a_lead_pull_overrides_the_mobs_own_velocity() {
    let mut ecs = hecs::World::new();
    let cow = crate::entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(6.5, 80.0, 0.5));
    ecs.insert_one(cow, crate::tether::Tethered { target: crate::tether::TetherTarget::Player(0) }).unwrap();
    ecs.get::<&mut crate::entity::Velocity>(cow).unwrap().0 = Vec3::new(0.2, 0.0, 0.0);
    let bodies = MobBodies { positions: vec![Vec3::new(0.5, 80.0, 0.5)], yaws: vec![0.0], ..Default::default() };
    tethers(&mut ecs, &bodies);
    let v = ecs.get::<&crate::entity::Velocity>(cow).unwrap().0;
    assert!(v.x < 0.0, "pulled toward the holder: {v}");
    assert!(ecs.get::<&crate::tether::Tethered>(cow).is_ok());
}

/// A sneak on a horse gets the rider off before physics moves the mount:
/// the mount is unmounted in place and the seat comes back saying so.
#[test]
fn a_sneak_dismount_unmounts_before_physics_and_says_so() {
    let mut ecs = hecs::World::new();
    let world = World::new();
    let horse = crate::entity::spawn_mob(&mut ecs, MobType::Horse, Vec3::new(0.5, 80.0, 0.5));
    let mut ride = crate::riding::RideState::default();
    crate::riding::mount(&mut ecs, horse, &mut ride);
    let seat = LocalSeat {
        slot: 0,
        mount: horse,
        input: crate::riding::SeatInput { sneak: true, ..Default::default() },
        ride,
        off: None,
    };
    let mut out = SimEvents::default();
    steer_local_seats(&mut ecs, &world, vec![seat], &mut out);
    assert!(ecs.get::<&crate::entity::Ridden>(horse).is_err(), "unmounted");
    match out.take().as_slice() {
        [SimEvent::Seat(s)] => {
            assert_eq!(s.off, Some(crate::riding::Dismount::Sneak));
            assert_eq!(s.ride, crate::riding::RideState::default());
        }
        other => panic!("one seat back, got {other:?}"),
    }
}

/// A forward input steers the mount (its velocity points along the look),
/// and the seat comes back still seated.
#[test]
fn a_forward_input_steers_the_mount() {
    let mut ecs = hecs::World::new();
    let world = World::new();
    let horse = crate::entity::spawn_mob(&mut ecs, MobType::Horse, Vec3::new(0.5, 80.0, 0.5));
    let mut ride = crate::riding::RideState::default();
    crate::riding::mount(&mut ecs, horse, &mut ride);
    let seat = LocalSeat {
        slot: 0,
        mount: horse,
        input: crate::riding::SeatInput { forward: 1.0, yaw: 0.0, ..Default::default() },
        ride,
        off: None,
    };
    let mut out = SimEvents::default();
    steer_local_seats(&mut ecs, &world, vec![seat], &mut out);
    let v = ecs.get::<&crate::entity::Velocity>(horse).unwrap().0;
    assert!(v.z < 0.0, "forward at yaw 0 is -z: {v}");
    assert!(matches!(out.take().as_slice(), [SimEvent::Seat(LocalSeat { off: None, .. })]));
}

/// A baby comes out as one birth event with its credit; one pair, one baby.
#[test]
fn one_fed_pair_makes_one_birth_event() {
    let mut ecs = hecs::World::new();
    for x in [0.5, 1.5] {
        let cow = crate::entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(x, 80.0, 0.5));
        ecs.insert_one(cow, crate::breeding::InLove { until_tick: 1000, fed_by: Some(crate::combat::Attacker::Local(0)) })
            .unwrap();
    }
    let mut out = SimEvents::default();
    breed(&mut ecs, 10, &mut out);
    breed(&mut ecs, 11, &mut out);
    let births: Vec<SimEvent> = out.take();
    assert_eq!(births.len(), 1, "{births:?}");
    let SimEvent::BabyBorn(b) = &births[0] else { panic!("{births:?}") };
    assert!(b.credit_here && b.joiners == [None, None]);
    assert_eq!(b.kind, MobType::Cow);
}

fn run_species_tick(ecs: &mut hecs::World, world: &mut World, registry: &BlockRegistry, bodies: &MobBodies, tick: u64) {
    mob_ai(ecs, world, registry, &bodies.positions, &bodies.positions);
    species(ecs, world, registry, bodies, tick, 12_000, crate::survival::Difficulty::Normal,
        crate::wind::WindSample::CALM, &mut SimEvents::default());
    tethers(ecs, bodies);
    physics(ecs, world, registry);
}

#[test]
fn aquatic_species_dive_and_swim_at_depth_instead_of_floating() {
    use crate::entity::{Position, Hitbox};
    let registry = BlockRegistry::new();
    let mut world = World::new();
    for x in -6..=6 {
        for z in -6..=6 {
            world.set_block(x, 60, z, crate::block::STONE);
            for y in 61..=66 {
                world.set_block(x, y, z, crate::block::WATER);
            }
        }
    }
    for kind in [MobType::Fish, MobType::Squid, MobType::GlowSquid, MobType::Shark] {
        let mut ecs = hecs::World::new();
        let start = Vec3::new(0.5, 66.85, 0.5);
        let id = crate::entity::spawn_mob(&mut ecs, kind, start);
        let height = ecs.get::<&Hitbox>(id).unwrap().height;
        let mut deepest = start.y;
        let mut farthest: f32 = 0.0;
        for tick in 0..180 {
            run_species_tick(&mut ecs, &mut world, &registry, &MobBodies::default(), tick);
            let pos = ecs.get::<&Position>(id).unwrap().0;
            assert!(world.is_water(pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32), "{kind:?}: {pos}");
            if tick > 30 {
                assert!(pos.y + height < 67.001, "{kind:?} is projecting above the surface: {pos}");
            }
            deepest = deepest.min(pos.y);
            farthest = farthest.max((Vec3::new(pos.x, start.y, pos.z) - start).length());
        }
        assert!(deepest < 66.2, "{kind:?} should descend below the top water cell: {deepest}");
        assert!(farthest > 0.3, "{kind:?} should also travel horizontally: {farthest}");
    }
}

#[test]
fn chosen_food_lures_livestock_but_wrong_food_distance_and_panic_do_not() {
    use crate::entity::{Position, Velocity};
    use crate::item::MaterialId;
    use crate::mob_ai::{AiState, MobAi};
    use crate::protocol::ItemRef;
    let registry = BlockRegistry::new();
    let mut world = World::new();
    for x in -2..=10 {
        for z in -2..=2 {
            world.set_block(x, 63, z, crate::block::GRASS);
        }
    }
    let start = Vec3::new(0.5, 64.0, 0.5);
    let target = Vec3::new(5.5, 64.0, 0.5);
    let wheat = ItemRef::Material(MaterialId::Wheat as u16);
    let potato = ItemRef::Material(MaterialId::Potato as u16);
    for (kind, correct, wrong) in [(MobType::Sheep, wheat, potato), (MobType::Cow, wheat, potato), (MobType::Pig, potato, wheat)] {
        let mut ecs = hecs::World::new();
        let id = crate::entity::spawn_mob(&mut ecs, kind, start);
        ecs.get::<&mut MobAi>(id).unwrap().state = AiState::Idle { timer: 1000 };
        let mut bodies = MobBodies { positions: vec![target], lure_items: vec![wrong], ..Default::default() };
        run_species_tick(&mut ecs, &mut world, &registry, &bodies, 0);
        assert_eq!(ecs.get::<&Velocity>(id).unwrap().0.x, 0.0, "{kind:?} follows only its food");
        bodies.positions[0] = start + Vec3::X * 7.0;
        bodies.lure_items[0] = correct;
        run_species_tick(&mut ecs, &mut world, &registry, &bodies, 1);
        assert_eq!(ecs.get::<&Velocity>(id).unwrap().0.x, 0.0, "{kind:?} is beyond range");
        bodies.positions[0] = target;
        // Ignore a nearer player holding the wrong item, and choose the
        // nearest of the two relevant players within six blocks.
        bodies.positions.extend([start - Vec3::X * 2.0, start - Vec3::X * 5.8]);
        bodies.lure_items.extend([wrong, correct]);
        for tick in 2..90 {
            run_species_tick(&mut ecs, &mut world, &registry, &bodies, tick);
        }
        let pos = ecs.get::<&Position>(id).unwrap().0;
        assert!((pos.x - (target.x - 1.5)).abs() < 0.05, "{kind:?} walks to a comfortable distance: {pos}");
        bodies.positions[0] = start + Vec3::X * 6.0;
        bodies.lure_items.fill(ItemRef::Empty);
        run_species_tick(&mut ecs, &mut world, &registry, &bodies, 90);
        assert_eq!(ecs.get::<&Velocity>(id).unwrap().0.x, 0.0, "{kind:?} stops following when the food is put away");
        bodies.lure_items[0] = correct;
        ecs.get::<&mut MobAi>(id).unwrap().state = AiState::Flee { timer: 20 };
        run_species_tick(&mut ecs, &mut world, &registry, &bodies, 91);
        assert!(ecs.get::<&Velocity>(id).unwrap().0.x < 0.0, "{kind:?} still panics when struck");
    }
}

#[test]
fn species_drive_cannot_walk_or_hop_into_a_pond_but_a_stranded_horse_swims_out() {
    use crate::entity::{Position, Velocity};
    let registry = BlockRegistry::new();
    let mut world = World::new();
    for x in 0..=8 {
        for z in 0..=5 {
            world.set_block(x, 62, z, crate::block::STONE);
            world.set_block(x, 63, z, if x < 4 { crate::block::GRASS } else { crate::block::WATER });
        }
    }
    for kind in [MobType::Horse, MobType::Rabbit, MobType::Sheep, MobType::Goat, MobType::Cat] {
        let mut ecs = hecs::World::new();
        let width = crate::mob::mob_def(kind).width;
        let start = Vec3::new(3.99 - width * 0.5, 64.0, 2.5);
        let id = crate::entity::spawn_mob(&mut ecs, kind, start);
        // A species override can request a step that generic can_walk_to
        // would not have chosen. The post-species guard must stop it.
        for _ in 0..20 {
            ecs.get::<&mut Velocity>(id).unwrap().0.x = 0.16;
            crate::species_ai::avoid_land_water(&mut ecs, &world, &registry);
            physics(&mut ecs, &world, &registry);
        }
        let pos = ecs.get::<&Position>(id).unwrap().0;
        assert!(pos.x + width * 0.5 < 4.0, "{kind:?} voluntarily walked into the pond: {pos}");
    }
    let mut ecs = hecs::World::new();
    let horse = crate::entity::spawn_mob(&mut ecs, MobType::Horse, Vec3::new(5.5, 63.15, 2.5));
    for tick in 0..180 {
        run_species_tick(&mut ecs, &mut world, &registry, &MobBodies::default(), tick);
    }
    let pos = ecs.get::<&Position>(horse).unwrap().0;
    assert!(pos.x < 4.0 && pos.y >= 64.0, "stranded horse did not escape to dry ground: {pos}");
}

#[test]
fn a_fish_cannot_climb_a_bank_or_leave_water_when_its_leading_edge_crosses_a_cell() {
    use crate::entity::{OnGround, Position, Velocity};
    use crate::block::{AIR, STONE, WATER};
    let registry = BlockRegistry::new();
    for bank in [STONE, AIR] {
        for step in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
            let mut world = World::new();
            for y in 62..=63 {
                world.set_block(0, y, 0, WATER);
            }
            world.set_block(step.x as i32, 63, step.z as i32, bank);
            let mut ecs = hecs::World::new();
            let start = Vec3::new(0.5, 63.25, 0.5) + step * 0.29;
            let fish = crate::entity::spawn_mob(&mut ecs, MobType::Fish, start);
            ecs.get::<&mut Velocity>(fish).unwrap().0 = step * 0.08;
            physics(&mut ecs, &world, &registry);
            let pos = ecs.get::<&Position>(fish).unwrap().0;
            assert_eq!(pos, start, "the fish's leading edge must not enter bank {bank} in direction {step}");
            assert!(!ecs.get::<&OnGround>(fish).unwrap().0, "fish must not step or snap up onto the bank");
        }
    }
}

#[test]
fn a_swimmer_cannot_move_through_the_waterline_or_lakebed_but_can_move_at_depth() {
    use crate::entity::{Position, Velocity};
    use crate::block::{STONE, WATER};
    let registry = BlockRegistry::new();
    let mut world = World::new();
    for x in 0..=2 {
        for z in 0..=2 {
            world.set_block(x, 61, z, STONE);
            for y in 62..=63 {
                world.set_block(x, y, z, WATER);
            }
        }
    }
    let mut ecs = hecs::World::new();
    let fish = crate::entity::spawn_mob(&mut ecs, MobType::Fish, Vec3::new(1.5, 63.6, 1.5));
    for (start_y, impulse_y) in [(63.6, 0.2), (62.1, -0.2)] {
        let start = Vec3::new(1.5, start_y, 1.5);
        ecs.get::<&mut Position>(fish).unwrap().0 = start;
        ecs.get::<&mut Velocity>(fish).unwrap().0 = Vec3::Y * impulse_y;
        physics(&mut ecs, &world, &registry);
        assert_eq!(ecs.get::<&Position>(fish).unwrap().0, start);
    }
    let start = Vec3::new(1.5, 63.1, 1.5);
    ecs.get::<&mut Position>(fish).unwrap().0 = start;
    ecs.get::<&mut Velocity>(fish).unwrap().0 = Vec3::new(0.08, -0.08, 0.08);
    physics(&mut ecs, &world, &registry);
    let pos = ecs.get::<&Position>(fish).unwrap().0;
    assert!(pos.x > start.x && pos.y < start.y && pos.z > start.z, "valid 3-D movement must still work: {pos}");
}

#[test]
fn shark_bite_uses_depth_and_keeps_the_horizontal_no_push_stop() {
    use crate::entity::{Position, Velocity};
    use crate::species_ai::{dispatch_sharks, SHARK_BITE_REACH};
    let mut world = World::new();
    for y in 58..=68 {
        for x in -2..=2 {
            for z in -2..=2 {
                world.set_block(x, y, z, crate::block::WATER);
            }
        }
    }
    let mut ecs = hecs::World::new();
    let start = Vec3::new(0.5, 59.0, 0.5);
    let shark = crate::entity::spawn_mob(&mut ecs, MobType::Shark, start);
    let above = start + Vec3::Y * 6.0;
    assert!(dispatch_sharks(&mut ecs, &world, &[above], 1).is_empty(), "a deep shark cannot bite a swimmer at the surface");
    let velocity = ecs.get::<&Velocity>(shark).unwrap().0;
    assert!(velocity.y > 0.0, "it should swim up towards the prey");
    assert_eq!((velocity.x, velocity.z), (0.0, 0.0));
    let nearby = start + Vec3::new(0.6, SHARK_BITE_REACH / 2.0, 0.0);
    let bites = dispatch_sharks(&mut ecs, &world, &[nearby], 2);
    assert_eq!(bites.len(), 1, "nearby swimmers remain in bite range");
    assert_eq!(bites[0].target_slot, 0);
    assert_eq!(ecs.get::<&Velocity>(shark).unwrap().0.x, 0.0, "the shark still stops at the swimmer's box");
    assert_eq!(ecs.get::<&Position>(shark).unwrap().0, start, "dispatch only steers and reports bites");
}

#[test]
fn a_rabbit_does_not_hop_off_a_bank_into_lower_water_and_can_cross_a_dry_bridge() {
    use crate::entity::{OnGround, Position};
    use crate::block::{AIR, GRASS, STONE, WATER};
    let registry = BlockRegistry::new();
    let mut world = World::new();
    for x in 0..=9 {
        for z in 0..=5 {
            world.set_block(x, 61, z, STONE);
            world.set_block(x, 62, z, if x < 4 { STONE } else { WATER });
            world.set_block(x, 63, z, if x < 4 { GRASS } else { AIR });
        }
    }
    let start = Vec3::new(3.75, 64.0, 2.5);
    let bodies = MobBodies { positions: vec![Vec3::new(2.5, 64.0, 2.5)], ..Default::default() };
    let mut ecs = hecs::World::new();
    let rabbit = crate::entity::spawn_mob(&mut ecs, MobType::Rabbit, start);
    ecs.get::<&mut OnGround>(rabbit).unwrap().0 = true;
    let mut peak = start.y;
    for tick in 0..20 {
        run_species_tick(&mut ecs, &mut world, &registry, &bodies, tick);
        let pos = ecs.get::<&Position>(rabbit).unwrap().0;
        peak = peak.max(pos.y);
        assert!(pos.x + 0.2 <= 4.0 && pos.y >= 64.0, "rabbit must stay on the bank even while hopping: {pos}");
    }
    assert!(peak > 64.2, "rabbit actually hopped in the fixture");

    // A rabbit whose feet already overhang the bank can retreat, but must
    // not increase the portion of its footprint above the water.
    let edge = Vec3::new(3.9, 64.0, 2.5);
    ecs.get::<&mut Position>(rabbit).unwrap().0 = edge;
    ecs.get::<&mut crate::entity::Velocity>(rabbit).unwrap().0 = Vec3::X * 0.08;
    crate::species_ai::avoid_land_water(&mut ecs, &world, &registry);
    assert_eq!(ecs.get::<&crate::entity::Velocity>(rabbit).unwrap().0.x, 0.0);
    ecs.get::<&mut crate::entity::Velocity>(rabbit).unwrap().0 = -Vec3::X * 0.08;
    crate::species_ai::avoid_land_water(&mut ecs, &world, &registry);
    assert!(ecs.get::<&crate::entity::Velocity>(rabbit).unwrap().0.x < 0.0, "retreat from the edge must work");

    // A bridge is dry footing even with water immediately underneath.
    for x in 4..=9 {
        for z in 0..=5 {
            world.set_block(x, 63, z, STONE);
        }
    }
    for tick in 20..40 {
        run_species_tick(&mut ecs, &mut world, &registry, &bodies, tick);
    }
    assert!(ecs.get::<&Position>(rabbit).unwrap().0.x > 4.5, "rabbit can cross the dry surface over the pond");
}
