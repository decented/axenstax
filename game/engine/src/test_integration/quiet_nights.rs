//! Quiet nights through the authority's mob phases and the place rules.
use glam::Vec3;

use super::places::{FOUNDER, host, place_hearth};
use crate::entity;
use crate::mob::MobType;
use crate::mob_ai::{AiState, MobAi};
use crate::places::state::{PlaceKey, RungState, FULL};
use crate::world::World;

pub(crate) fn hamlet(world: &mut World, at: [i32; 3]) {
    world.pace = 2;
    let [x, y, z] = at;
    place_hearth(world, (x, y, z), &FOUNDER).unwrap();
    let key = PlaceKey::new(x.div_euclid(16), z.div_euclid(16));
    let place = world.places.places.get_mut(&key).unwrap();
    place.life_known = true;
    place.life = 1000;
    for rung in &mut place.rungs[..3] {
        *rung = RungState { progress: FULL, plentiful: true };
    }
    assert_eq!(crate::places::boons::safe_at(&world.places, x, z), Some(key));
}

#[test]
fn no_hostile_spawns_or_chases_in_a_hamlet() {
    let mut h = host(2);
    hamlet(&mut h.server.world, [0, 5, 0]);
    // The Place ends at x=79. Each hyena's offset is checked on its own side.
    let origin = Vec3::new(79.5, 5.0, 0.5);
    let positions: Vec<_> = crate::spawning::night_hyena_positions(&h.server.world.places, h.server.world.pace, origin, 4).collect();
    assert_eq!(positions, [Vec3::new(80.5, 5.0, 0.5)]);

    for x in -64..=64 {
        for z in -64..=64 {
            h.set_block(x, 4, z, crate::block::STONE);
        }
    }
    let mut night_spawns = hecs::World::new();
    let anchors = [Vec3::new(0.5, 5.0, 0.5)];
    crate::spawning::tick_mob_spawning(&mut night_spawns, &h.server.world, 0, &anchors);
    assert_eq!(night_spawns.len(), 0);
    h.server.world.pace = 0;
    crate::spawning::tick_mob_spawning(&mut night_spawns, &h.server.world, 0, &anchors);
    assert!(night_spawns.len() > 0);
    h.server.world.pace = 2;

    h.set_block(4, 4, 1, crate::block::STONE);
    h.set_block(6, 4, 1, crate::block::STONE);
    h.teleport_player(0, Vec3::new(4.5, 5.0, 1.5));
    let mob = entity::spawn_mob(&mut h.server.ecs, MobType::Brigand, Vec3::new(6.5, 5.0, 1.5));
    h.server.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Idle { timer: 0 };
    h.tick(1);
    assert!(!matches!(h.ecs().get::<&MobAi>(mob).unwrap().state, AiState::Chase));
}

#[test]
fn a_hostile_already_chasing_loses_its_target_at_the_edge() {
    let mut h = host(2);
    hamlet(&mut h.server.world, [0, 5, 0]);
    h.server.loaded_columns.extend([(4, 0), (5, 0)]);
    for x in 77..=83 {
        h.set_block(x, 4, 1, crate::block::STONE);
    }
    let mob = entity::spawn_mob(&mut h.server.ecs, MobType::Brigand, Vec3::new(82.5, 5.0, 1.5));
    h.teleport_player(0, Vec3::new(81.5, 5.0, 1.5));
    h.server.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Idle { timer: 0 };
    h.tick(1);
    assert!(matches!(h.ecs().get::<&MobAi>(mob).unwrap().state, AiState::Chase));
    h.teleport_player(0, Vec3::new(79.5, 5.0, 1.5));
    h.tick(1);
    assert!(!matches!(h.ecs().get::<&MobAi>(mob).unwrap().state, AiState::Chase));
}

#[test]
fn a_struck_prey_animal_in_a_hamlet_flees_away_from_the_player() {
    let mut h = host(2);
    hamlet(&mut h.server.world, [0, 5, 0]);
    for x in 3..=7 {
        h.set_block(x, 4, 1, crate::block::STONE);
    }
    h.teleport_player(0, Vec3::new(4.5, 5.0, 1.5));
    let mut arrival = crate::server::ServerPlayer::new(Vec3::new(7.5, 5.0, 1.5));
    arrival.server_simulated = true;
    crate::spawn_protection::arm(&mut arrival);
    h.server.players.push(arrival);
    let mob = entity::spawn_mob(&mut h.server.ecs, MobType::Sheep, Vec3::new(6.5, 5.0, 1.5));
    h.server.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Flee { timer: 20 };
    h.tick(1);
    assert!(h.ecs().get::<&entity::Velocity>(mob).unwrap().0.x > 0.0);
}

#[test]
fn a_pace_zero_world_keeps_its_places_without_quiet_nights() {
    use crate::save::{self, WorldsRootGuard};
    use crate::server::GameServer;

    let _root = WorldsRootGuard::new("quiet-nights-missing-meta");
    let name = "hamlet";
    let mut original = GameServer::new(0, name.into(), 42);
    hamlet(&mut original.world, [0, 64, 0]);
    let mut meta = save::WorldMeta::new(name);
    meta.seed = 42;
    meta.pace = 2;
    save::save_world_meta(name, &meta).unwrap();
    original.try_save().unwrap();
    std::fs::remove_file(save::world_dir(name).join("world_meta.json")).unwrap();

    let mut missing_meta = GameServer::new(0, name.into(), 42);
    missing_meta.initial_load().unwrap();
    assert_eq!(missing_meta.world.pace, 0);
    assert!(crate::places::boons::safe_at(&missing_meta.world.places, 0, 0).is_some());
    missing_meta.try_save().unwrap();

    let mut reopened = GameServer::new(0, name.into(), 42);
    reopened.initial_load().unwrap();
    let world = &reopened.world;
    let at = Vec3::new(0.5, 65.0, 0.5);
    assert_eq!(world.pace, 0);
    assert_eq!(crate::places::boons::safe_at(&world.places, 0, 0), Some(PlaceKey::new(0, 0)));
    assert_eq!(crate::places::boons::targetable_pos(&world.places, world.pace, at), at);
    assert!(!crate::places::boons::protects_body(&world.places, world.pace, at, 0, None));
    assert_eq!(crate::spawning::night_hyena_positions(&world.places, world.pace, at, 4).count(), 4);
}

#[test]
fn a_body_that_strikes_a_hostile_in_a_hamlet_is_open_for_200_ticks() {
    let mut world = World::new();
    hamlet(&mut world, [0, 5, 0]);
    let at = Vec3::new(0.5, 5.0, 0.5);
    let protected = |now| crate::places::boons::protects_body(&world.places, world.pace, at, now, Some(1000));
    assert!(!protected(1000));
    assert!(!protected(1199));
    assert!(protected(1200));
}

#[test]
fn day_wildlife_still_spawns_in_a_hamlet_and_only_hostiles_leave_bodies_alone() {
    let biome = crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2);
    let mut world = World::new();
    for cx in -4..=4 {
        for cz in -4..=4 {
            world.generate_column(cx, cz, &biome);
        }
    }
    let scatter = |world: &World| {
        let mut ecs = hecs::World::new();
        for cx in -4..=4 {
            for cz in -4..=4 {
                entity::scatter_mobs_in_column(&mut ecs, cx, cz, world, &biome);
            }
        }
        ecs.query::<(&entity::MobKind, &entity::Position)>()
            .iter()
            .map(|(_, (kind, pos))| (kind.0, pos.0))
            .collect::<Vec<_>>()
    };
    let outside = scatter(&world);
    assert!(!outside.is_empty());
    hamlet(&mut world, [0, 120, 0]);
    let inside = scatter(&world);
    assert_eq!(inside, outside);
    assert!(inside.iter().all(|(_, pos)| crate::places::boons::quiet_place_at(
        &world.places, world.pace, pos.x.floor() as i32, pos.z.floor() as i32,
    ).is_some()));

    for protected in [false, true] {
        let mut h = host(2);
        if protected {
            hamlet(&mut h.server.world, [0, 5, 0]);
        }
        for x in 3..=6 {
            h.set_block(x, 4, 1, crate::block::STONE);
        }
        h.teleport_player(0, Vec3::new(4.5, 5.0, 1.5));
        h.server.players[0].server_simulated = true;
        crate::spawn_protection::disarm(&mut h.server.players[0]);
        let goat = entity::spawn_mob(&mut h.server.ecs, MobType::Goat, Vec3::new(5.5, 5.0, 1.5));
        h.server.ecs.get::<&mut crate::goat_ai::GoatData>(goat).unwrap().state =
            crate::goat_ai::GoatAiState::Charge { target_id: 0, until_tick: h.server.tick_counter + 1 };
        let health = h.server.players[0].combat.health;
        h.tick(1);
        assert!(h.server.players[0].combat.health < health, "goat charge with quiet nights {protected}");
    }
}

#[test]
fn a_bear_and_a_hyena_neither_chase_nor_bite_in_a_hamlet() {
    for kind in [MobType::Bear, MobType::Hyena] {
        for protected in [false, true] {
            let mut h = host(2);
            if protected {
                hamlet(&mut h.server.world, [0, 5, 0]);
            }
            for x in 3..=10 {
                h.set_block(x, 4, 1, crate::block::STONE);
            }
            h.teleport_player(0, Vec3::new(4.5, 5.0, 1.5));
            h.server.players[0].server_simulated = true;
            crate::spawn_protection::disarm(&mut h.server.players[0]);
            // The chase is read from a mob four blocks off: since 0.2.42 a provoked bear or hyena stops at
            // the player's box, so one already beside the player stands still whether or not it chases.
            let far = entity::spawn_mob(&mut h.server.ecs, kind, Vec3::new(8.5, 5.0, 1.5));
            let near = entity::spawn_mob(&mut h.server.ecs, kind, Vec3::new(5.5, 5.0, 1.5));
            for mob in [far, near] {
                h.server.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Idle { timer: 20 };
                crate::combat::notify_hit_bear_or_hyena(&mut h.server.ecs, mob, 0);
            }
            let health = h.server.players[0].combat.health;
            h.tick(1);
            let chased = h.ecs().get::<&entity::Velocity>(far).unwrap().0.x < 0.0;
            let bitten = h.server.players[0].combat.health < health;
            assert_eq!(chased, !protected, "{kind:?} chase");
            assert_eq!(bitten, !protected, "{kind:?} bite");
        }
    }
}

#[test]
fn an_owned_projectile_opens_the_strike_window_only_for_hostile_damage() {
    for (kind, hostile) in [(MobType::Cow, false), (MobType::Brigand, true)] {
        let mut h = host(2);
        hamlet(&mut h.server.world, [0, 5, 0]);
        for x in 3..=8 {
            h.set_block(x, 4, 1, crate::block::STONE);
        }
        h.teleport_player(0, Vec3::new(4.5, 5.0, 1.5));
        let sp = &mut h.server.players[0];
        sp.server_simulated = true;
        crate::spawn_protection::disarm(sp);
        let shooter = entity::Shooter {
            who: crate::combat::Attacker::Remote { slot: 0, generation: sp.attach_gen },
            owner_key: String::new(),
        };
        let mob = entity::spawn_mob(&mut h.server.ecs, kind, Vec3::new(7.5, 5.0, 1.5));
        h.server.ecs.get::<&mut MobAi>(mob).unwrap().state = AiState::Idle { timer: 20 };
        let health = h.server.ecs.get::<&crate::combat::Health>(mob).unwrap().current;
        entity::spawn_projectile(
            &mut h.server.ecs, Vec3::new(7.1, 5.5, 1.5), Vec3::new(0.4, 0.0, 0.0),
            2.0, false, Some(shooter),
        );
        h.tick(1);
        assert!(h.ecs().get::<&crate::combat::Health>(mob).unwrap().current < health);
        assert_eq!(
            h.server.players[0].struck_hostile_tick,
            hostile.then_some(h.server.tick_counter),
            "{kind:?}",
        );
    }
}
