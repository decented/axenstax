//! The Place / Use path through the real frame loop, from a hungry player's
//! hotbar to the fire and back. No direct edits to cooking progress or fuel.
use super::*;
use crate::block;
use crate::item::{ItemStack, MaterialId};
use crate::scenario::ChallengeEvent;

/// Allow the frame-counted placement delay to elapse between distinct presses.
/// Only explicit simulation ticks advance the fire, even on a slow adapter.
fn use_slot(game: &mut HeadlessGame, slot: usize) {
    game.state.players[0].hotbar_slot = slot;
    game.state.input.cursor_captured = true;
    game.tickless_frames(game.state.players[0].place_cooldown + 1);
    game.state.input.right_held = true;
    game.tickless_frames(1);
    game.state.input.right_held = false;
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_campfire_meal_completes_first_light_only_on_collection() {
    isolate_saves();
    let _worlds = crate::save::WorldsRootGuard::new("first-light-meal");
    let mut game = HeadlessGame::boot_into_world("harness-first-light-meal");
    game.state
        .set_play_mode(crate::play_mode::PlayMode::Survival);
    game.state.ecs.clear();
    game.state.players[0].inventory.clear();
    let def = crate::scenario::named_builtin_def("onboarding").unwrap();
    let arena = def.arena.clone().unwrap();
    game.state.start_scenario(def);

    // A level patch under the authored arena's campfire and the player's feet.
    let spawn = game.state.players[0].player.pos;
    let near = spawn.floor() + glam::vec3(6.5, 0.0, 3.5);
    game.state.players[0].player.pos = near;
    let [x, y, z] = clear_pad(&mut game, None);
    game.state.players[0].player.pos = spawn;
    game.state.apply_arena_setup(&arena);
    game.state.players[0].player.pos = near;
    let pos = (x, y - 1, z - 2);
    // This fire is set into the floor. A ray towards its lower half
    // strikes the stone just in front of it. Aim at its exposed top.
    let target = glam::vec3(x as f32 + 0.5, y as f32, z as f32 - 1.5);
    assert_eq!(
        game.state.world.get_block(pos.0, pos.1, pos.2),
        block::CAMPFIRE_UNLIT
    );
    aim_at(&mut game, target);
    game.tickless_frames(1);
    assert_eq!(game.state.players[0].target_block, Some([pos.0, pos.1, pos.2]));

    // Supply only the preceding steps' events. The final event must come from
    // the empty hand taking a real cooked porkchop.
    let run = game.state.scenario.as_mut().unwrap();
    for _ in 0..4 {
        run.on_event(ChallengeEvent::BreakBlock {
            block: Some(block::DIRT),
        });
    }
    run.on_event(ChallengeEvent::CraftItem { item: None });
    for _ in 0..6 {
        run.on_event(ChallengeEvent::PlaceBlock {
            block: Some(block::DIRT),
        });
    }
    assert_eq!(run.objective_progress(), Some((3, 4)));

    // Kit order is planks, sticks, two raw porkchops, flint and steel.
    let p = &mut game.state.players[0];
    p.combat.hunger = 9;
    p.combat.health = p.combat.max_health - 1.0;
    let health = p.combat.health;
    p.offhand = p.inventory.take_slot(1);
    assert_eq!(p.inventory.count_material(MaterialId::RawPorkchop), 2);
    use_slot(&mut game, 0);
    assert_eq!(game.state.world.campfire_at(pos).unwrap().fuel_ticks, 240);
    use_slot(&mut game, 2);
    game.ticks(4);
    let cold = game.state.world.campfire_at(pos).unwrap();
    assert_eq!(cold.slots[0].item, Some(MaterialId::RawPorkchop));
    assert_eq!((cold.slots[0].progress_ticks, cold.fuel_ticks), (0, 240));
    assert_eq!(
        game.state.players[0]
            .inventory
            .count_material(MaterialId::RawPorkchop),
        1
    );
    use_slot(&mut game, 3);
    assert_eq!(
        game.state.world.get_block(pos.0, pos.1, pos.2),
        block::CAMPFIRE
    );
    use_slot(&mut game, 2);
    let p = &game.state.players[0];
    assert_eq!((p.combat.hunger, p.combat.health), (9, health));
    assert_eq!(p.inventory.count_material(MaterialId::RawPorkchop), 0);
    assert_eq!(
        game.state.world.campfire_at(pos).unwrap().slots[1].item,
        Some(MaterialId::RawPorkchop)
    );

    // The four-tick machine phase advances both slots at 5 Hz. An early
    // empty-hand press takes nothing. Cooking alone cannot end the trial.
    game.ticks(4 * 199);
    aim_at(&mut game, target);
    use_slot(&mut game, 2);
    assert_eq!(
        game.state.players[0]
            .inventory
            .count_material(MaterialId::CookedPorkchop),
        0
    );
    game.ticks(4);
    let fire = game.state.world.campfire_at(pos).unwrap();
    assert_eq!(fire.fuel_ticks, 40);
    assert_eq!(
        fire.first_cooked_slot(),
        Some((0, MaterialId::CookedPorkchop))
    );
    assert!(!game.state.scenario.as_ref().unwrap().is_ended());
    use_slot(&mut game, 2);
    let p = &game.state.players[0];
    assert_eq!(p.inventory.count_material(MaterialId::CookedPorkchop), 1);
    assert_eq!(
        p.offhand,
        Some(ItemStack::new_material(MaterialId::Stick, 8))
    );
    assert_eq!(
        game.state
            .world
            .campfire_at(pos)
            .unwrap()
            .first_cooked_slot(),
        Some((1, MaterialId::CookedPorkchop))
    );
    assert!(game.state.scenario.as_ref().unwrap().is_ended());
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_campfire_meal_on_a_joiner_waits_for_the_authority() {
    isolate_saves();
    let _worlds = crate::save::WorldsRootGuard::new("joined-campfire-meal");
    let (mut game, mut server, slot) = joined_window_client("joined-campfire-meal");
    let [x, y, z] = clear_pad(&mut game, Some(&mut server));
    let pos = (x, y + 1, z - 2);
    for world in [&mut game.state.world, &mut server.server.world] {
        world.set_block(pos.0, pos.1, pos.2, block::CAMPFIRE_UNLIT);
    }
    server.server.players[slot].combat.hunger = 9;
    let raw = ItemStack::new_material(MaterialId::RawPorkchop, 2);
    game.state.players[0]
        .inventory
        .set_slot(0, Some(raw.clone()));
    server.server.players[slot].inventory.set_slot(0, Some(raw));
    for _ in 0..3 {
        harness_step(&mut server, &mut game);
    }
    assert_eq!(game.state.players[0].combat.hunger, 9);
    aim_at(
        &mut game,
        glam::vec3(x as f32 + 0.5, y as f32 + 1.3, z as f32 - 1.5),
    );
    use_slot(&mut game, 0);
    assert!(!game.state.joiner_actions.eat_in_flight());
    assert_eq!(game.state.joiner_actions.len(), 1);
    assert_eq!(
        game.state.players[0]
            .inventory
            .count_material(MaterialId::RawPorkchop),
        2
    );
    settle(&mut server, &mut game);
    assert_eq!(
        server.server.world.campfire_at(pos).unwrap().slots[0].item,
        Some(MaterialId::RawPorkchop)
    );

    // The server refuses the next request. A refused use spends no pork
    // and cannot fall back to a bite on either copy.
    foreign_plot_on_server(&mut server, [pos.0, pos.1, pos.2]);
    use_slot(&mut game, 0);
    assert_eq!(game.state.joiner_actions.len(), 1);
    settle(&mut server, &mut game);
    assert!(
        server.server.world.campfire_at(pos).unwrap().slots[1]
            .item
            .is_none()
    );
    assert_eq!(
        server.server.players[slot]
            .inventory
            .count_material(MaterialId::RawPorkchop),
        1
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .count_material(MaterialId::RawPorkchop),
        1
    );
    assert_eq!(server.server.players[slot].combat.hunger, 9);
    assert_eq!(game.state.players[0].combat.hunger, 9);
}
