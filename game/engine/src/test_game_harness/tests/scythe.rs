//! Count actual arm swings from the held input, separately from harvest ticks.
use super::*;
use crate::{
    block,
    crafting::{Tool, ToolMaterial, ToolType},
    item::ItemStack,
};
use std::time::Duration;

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_scythe_harvest_swings() {
    isolate_saves();
    let _worlds = crate::save::WorldsRootGuard::new("scythe-harvest");
    let mut game = HeadlessGame::boot_into_world("harness-scythe");
    game.state
        .set_play_mode(crate::play_mode::PlayMode::Survival);
    game.state.ecs.clear();
    let [x, y, z] = clear_pad(&mut game, None);
    let z = z - 2;
    game.state.world.set_block(x, y - 1, z, block::TILLED_SOIL);
    game.state.input.cursor_captured = true;
    game.state.reset_tick_timing();
    game.state.play_timing.test_now = Some(game.state.last_tick);
    let step = |g: &mut HeadlessGame| {
        g.state.play_timing.test_now = Some(g.state.last_tick + Duration::from_millis(50));
        g.ui_frames(1);
    };
    for (material, duration, strikes) in [
        (None, 20, 3),
        (Some(ToolMaterial::Wood), 12, 2),
        (Some(ToolMaterial::Iron), 6, 1),
    ] {
        let seat = &mut game.state.players[0];
        seat.inventory.clear();
        seat.hotbar_slot = 0;
        seat.inventory.set_slot(
            0,
            material.map(|m| ItemStack::new_tool(Tool::new(ToolType::Scythe, m))),
        );
        game.state.world.set_block(x, y, z, block::WHEAT_STAGE_3);
        aim_at(
            &mut game,
            glam::vec3(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5),
        );
        for _ in 0..8 {
            step(&mut game);
        }
        assert_eq!(game.state.players[0].target_block, Some([x, y, z]));
        game.state.input.left_held = true;
        let start = game.state.tick_counter;
        let mut count = 0;
        for _ in 0..25 {
            step(&mut game);
            if game.state.local_swing.get(&0) == Some(&crate::entity_model::SWING_TICKS) {
                count += 1;
            }
            if game.state.world.get_block(x, y, z) != block::WHEAT_STAGE_3 {
                break;
            }
        }
        game.state.input.left_held = false;
        let elapsed = game.state.tick_counter - start;
        eprintln!("Harvest {material:?} took {elapsed} ticks and {count} swings");
        assert_eq!((elapsed, count), (duration, strikes));
        assert_eq!(game.state.world.get_block(x, y, z), block::AIR);
    }
}
