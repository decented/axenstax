//! Tier 3 S8g-1 — the grappling hook through the real input, frame and tick paths of a
//! standalone world (ignored: needs a GPU adapter). Run by name:
//! `cargo test --lib -- --ignored --test-threads=1 game_harness_grapple`.
use super::*;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::ItemStack;
use crate::play_mode::PlayMode;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

fn hook() -> Option<ItemStack> {
    Some(ItemStack::new_tool(Tool::new(ToolType::GrapplingHook, ToolMaterial::Wood)))
}

fn frames_until(hg: &mut HeadlessGame, what: &str, done: impl Fn(&HeadlessGame) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !done(hg) {
        hg.frames(1);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(std::time::Instant::now() < deadline, "never reached: {what}");
    }
}

/// A Survival (or `mode`) world on a stone pad with a stone ceiling cell 9 above the feet
/// and a wall at x + 3; the hook in the off-hand, stone in the main hand.
fn rigged(tag: &str, mode: PlayMode) -> (HeadlessGame, [i32; 3]) {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world(tag);
    hg.state.set_play_mode(mode);
    let feet = clear_pad(&mut hg, None);
    for y in feet[1]..feet[1] + 12 {
        for x in feet[0] - 4..=feet[0] + 4 {
            for z in feet[2] - 4..=feet[2] + 4 {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
        hg.state.world.set_block(feet[0] + 3, y, feet[2], block::STONE);
    }
    hg.state.world.set_block(feet[0], feet[1] + 9, feet[2], block::STONE);
    let p = &mut hg.state.players[0];
    p.player.flying = false;
    p.inventory = crate::inventory::Inventory::new();
    p.inventory.set_slot(0, Some(ItemStack::new_block(block::STONE, 16)));
    p.hotbar_slot = 0;
    p.offhand = hook();
    hg.state.input.cursor_captured = true;
    hg.ticks(2);
    (hg, feet)
}

fn press_g(hg: &mut HeadlessGame) {
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyG);
}

fn aim_up(hg: &mut HeadlessGame) {
    let cam = &mut hg.state.players[0].camera;
    cam.pitch = 1.55;
}

/// Hook the ceiling, hang, then place a block on the wall and break it while suspended.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_standalone_hang_place_and_break_while_suspended() {
    let (mut hg, feet) = rigged("harness-grapple-hang", PlayMode::Creative);
    aim_up(&mut hg);
    press_g(&mut hg);
    frames_until(&mut hg, "the hook takes the ceiling", |hg| hg.state.players[0].player.rope.is_some());
    let rope = hg.state.players[0].player.rope.unwrap();
    assert_eq!(rope.cell.to_array(), [feet[0], feet[1] + 9, feet[2]]);
    // Reel in with Space until well off the floor, then hang.
    hg.state.input.key_pressed(KeyCode::Space);
    frames_until(&mut hg, "reeled up", |hg| hg.state.players[0].player.pos.y > feet[1] as f32 + 3.0);
    hg.state.input.key_released(KeyCode::Space);
    hg.ticks(10);
    let y = hg.state.players[0].player.pos.y;
    assert!(y > feet[1] as f32 + 2.5, "hanging at {y}");
    assert!(hg.state.players[0].player.rope.is_some());
    // Place a stone on the wall's west face at head height, then break it, still hanging.
    let cell = [feet[0] + 2, y.floor() as i32 + 1, feet[2]];
    aim_at(&mut hg, glam::Vec3::new(feet[0] as f32 + 3.0, cell[1] as f32 + 0.5, feet[2] as f32 + 0.5));
    hg.state.input.mouse_button_pressed(MouseButton::Right);
    hg.frames(1);
    hg.state.input.mouse_button_released(MouseButton::Right);
    hg.frames(2);
    assert_eq!(hg.state.world.get_block(cell[0], cell[1], cell[2]), block::STONE, "placed while hanging");
    assert!(hg.state.players[0].player.rope.is_some(), "placing keeps the rope");
    aim_at(&mut hg, glam::Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 0.5, cell[2] as f32 + 0.5));
    hg.state.input.mouse_button_pressed(MouseButton::Left);
    frames_until(&mut hg, "broken while hanging", |hg| hg.state.world.get_block(cell[0], cell[1], cell[2]) == block::AIR);
    hg.state.input.mouse_button_released(MouseButton::Left);
    hg.frames(2);
    assert!(hg.state.players[0].player.rope.is_some(), "breaking keeps the rope");
    // G again lets go, and the body falls.
    press_g(&mut hg);
    frames_until(&mut hg, "let go", |hg| hg.state.players[0].player.rope.is_none());
    frames_until(&mut hg, "landed", |hg| hg.state.players[0].player.on_ground);
}

/// The edge: consumed once by the first step (a catch-up of three steps fires once and does
/// not let go), dropped at death and on a screen, and a press with the hook only in the
/// main hand latches nothing.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_edges() {
    let (mut hg, _) = rigged("harness-grapple-edges", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.players[0].grapple_edge = true;
    hg.ticks(3);
    assert!(hg.state.players[0].player.rope.is_some(), "edge_consumed_once_in_catchup_frame");
    assert!(!hg.state.players[0].grapple_edge);
    // A screen drops a latched edge: E opens the inventory.
    hg.state.players[0].grapple_edge = true;
    hg.state.input.key_pressed(KeyCode::KeyE);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyE);
    hg.frames(1);
    assert!(hg.state.players[0].crafting_ui.open);
    assert!(!hg.state.players[0].grapple_edge, "a screen drops the edge");
    assert!(hg.state.players[0].player.rope.is_some(), "a screen keeps the rope");
    hg.state.input.key_pressed(KeyCode::KeyE);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyE);
    hg.state.capture_cursor();
    hg.frames(1);
    // Death drops the edge and the rope.
    hg.state.players[0].grapple_edge = true;
    hg.state.players[0].combat.take_damage(1000.0);
    hg.ticks(2);
    assert!(hg.state.players[0].combat.dead);
    assert!(!hg.state.players[0].grapple_edge, "edge_discarded_on_death");
    assert_eq!(hg.state.players[0].player.rope, None, "death lets go");
    assert!(hg.state.players[0].combat.request_respawn());
    hg.ticks(2);
    // Main hand only: a press answers with the hint and latches nothing.
    let p = &mut hg.state.players[0];
    p.inventory.set_slot(0, hook());
    p.offhand = None;
    hg.state.capture_cursor();
    aim_up(&mut hg);
    press_g(&mut hg);
    assert!(!hg.state.players[0].grapple_edge);
    let toast = hg.state.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert_eq!(toast, crate::grapple::OFF_HAND_HINT);
}

/// Cuts: the hook leaving the off-hand (and coming back before the next step) stays cut; Q
/// (the main item) keeps it; Spectator, `/tp`-style moves (`start_at`) and respawn let go.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_cuts() {
    let (mut hg, feet) = rigged("harness-grapple-cuts", PlayMode::Survival);
    let fire = |hg: &mut HeadlessGame| {
        aim_up(hg);
        hg.state.players[0].grapple_edge = true;
        hg.ticks(1);
        assert!(hg.state.players[0].player.rope.is_some(), "hooked");
    };
    fire(&mut hg);
    // q_drop_main_item_keeps_rope
    hg.state.input.key_pressed(KeyCode::KeyQ);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyQ);
    hg.frames(1);
    hg.ticks(1);
    assert!(hg.state.players[0].player.rope.is_some(), "Q drops the main item and keeps the rope");
    // offhand_remove_reinsert_between_steps_stays_cut
    hg.state.players[0].offhand = None;
    hg.frames(1);
    hg.state.players[0].offhand = hook();
    hg.ticks(1);
    assert_eq!(hg.state.players[0].player.rope, None, "a hook that left the off-hand stays cut");
    // Spectator lets go.
    fire(&mut hg);
    hg.state.set_play_mode(PlayMode::Spectator);
    assert_eq!(hg.state.players[0].player.rope, None, "Spectator lets go");
    hg.state.set_play_mode(PlayMode::Survival);
    hg.state.players[0].player.flying = false;
    // A teleport (`start_at`) lets go.
    fire(&mut hg);
    let at = hg.state.players[0].player.pos;
    hg.state.players[0].start_at(at);
    assert_eq!(hg.state.players[0].player.rope, None, "a teleport lets go");
    let _ = feet;
}
