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
    latch_fire(&mut hg);
    hg.ticks(3);
    assert!(hg.state.players[0].player.rope.is_some(), "edge_consumed_once_in_catchup_frame");
    assert!(!latched(&hg));
    // A screen drops a latched edge: E opens the inventory.
    latch_fire(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyE);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyE);
    hg.frames(1);
    assert!(hg.state.players[0].crafting_ui.open);
    assert!(!latched(&hg), "a screen drops the edge");
    assert!(hg.state.players[0].player.rope.is_some(), "a screen keeps the rope");
    hg.state.input.key_pressed(KeyCode::KeyE);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyE);
    hg.state.capture_cursor();
    hg.frames(1);
    // Death drops the edge and the rope.
    latch_fire(&mut hg);
    hg.state.players[0].combat.take_damage(1000.0);
    hg.ticks(2);
    assert!(hg.state.players[0].combat.dead);
    assert!(!latched(&hg), "edge_discarded_on_death");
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
    assert!(!latched(&hg));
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
        latch_fire(hg);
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

// ── Codex S8g-1 diff review (2026-12-03): pending presses and committed cuts ───────────────

/// Latch a fire on seat 0, as a press in play does (`frame_grapple`).
fn latch_fire(hg: &mut HeadlessGame) {
    hg.state.players[0].grapple_edge = Some(crate::grapple::Edge::Fire);
}

/// Is a press latched on seat 0?
fn latched(hg: &HeadlessGame) -> bool {
    hg.state.players[0].grapple_edge.is_some()
}

/// One real frame that runs no fixed step (the accumulator just emptied).
fn zero_step_frame(hg: &mut HeadlessGame) {
    hg.state.tick_accumulator = std::time::Duration::ZERO;
    hg.state.last_tick = web_time::Instant::now();
    hg.frames(1);
}

/// One real frame with exactly one fixed step due: its step runs BEFORE the frame's input.
fn due_step_frame(hg: &mut HeadlessGame) {
    hg.state.tick_accumulator = crate::TICK_DURATION;
    hg.state.last_tick = web_time::Instant::now();
    hg.frames(1);
}

/// Hook the ceiling cell above the feet (a latched fire and one step).
fn hooked(hg: &mut HeadlessGame) {
    aim_up(hg);
    latch_fire(hg);
    hg.ticks(1);
    assert!(hg.state.players[0].player.rope.is_some(), "hooked");
}

/// The order a press meets the steps in, pinned with zero-step and due-step frames: a press
/// is latched by the frame path AFTER that frame's steps, kept over a zero-step frame, and
/// taken by the first step of the next frame that has one.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_press_order_over_zero_and_due_step_frames() {
    let (mut hg, _) = rigged("harness-grapple-order", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyG);
    due_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    assert!(hg.state.players[0].player.rope.is_none(), "the frame's own step ran before the press");
    assert!(latched(&hg), "the press is latched after the step");
    zero_step_frame(&mut hg);
    assert!(hg.state.players[0].player.rope.is_none() && latched(&hg), "kept over a zero-step frame");
    due_step_frame(&mut hg);
    assert!(hg.state.players[0].player.rope.is_some(), "the next step fires");
    assert!(!latched(&hg), "taken once");
}

/// Review major 3: a press latched on a zero-step frame, then the pause, then Resume. The
/// press must not survive the pause and fire after it.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_pending_press_does_not_survive_the_pause() {
    let (mut hg, _) = rigged("harness-grapple-pause", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyG);
    zero_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    assert!(latched(&hg), "the press is latched");
    hg.state.mode = crate::GameMode::Paused { confirm_quit: false, confirm_creative: false };
    hg.frames(2);
    hg.state.mode = crate::GameMode::Playing;
    hg.state.capture_cursor();
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "a press from before the pause fired after it");
    assert!(!latched(&hg));
}

/// Review major 3: G and E in the same zero-step frame. The press is latched before the
/// inventory opens; the next frame's step must not fire behind the open inventory.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_press_with_the_inventory_opening_never_fires() {
    let (mut hg, _) = rigged("harness-grapple-inventory", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.key_pressed(KeyCode::KeyE);
    zero_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.state.input.key_released(KeyCode::KeyE);
    assert!(hg.state.players[0].crafting_ui.open, "the inventory opened");
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "the hook fired behind the inventory");
    assert!(!latched(&hg));
}

/// Review major 3: at night, G (to let go) and a right-click on a bed in the same frame. The
/// night in bed lets go; the surviving release press must not come back as a fire.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_release_press_and_a_night_in_bed_never_refire() {
    let (mut hg, feet) = rigged("harness-grapple-bed", PlayMode::Survival);
    hooked(&mut hg);
    hg.ticks(5);
    let bed = [feet[0] + 1, feet[1], feet[2]];
    hg.state.world.set_block(bed[0], bed[1], bed[2], block::BED);
    let step = hg.state.world_time_step;
    hg.state.write_clock(0, step);
    assert!(crate::item_actions::is_night(&hg.state.world, hg.state.world_time), "night");
    aim_at(&mut hg, glam::Vec3::new(bed[0] as f32 + 0.5, bed[1] as f32 + 0.3, bed[2] as f32 + 0.5));
    hg.state.players[0].place_cooldown = 0;
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.mouse_button_pressed(MouseButton::Right);
    zero_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.state.input.mouse_button_released(MouseButton::Right);
    let toast = hg.state.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("Good morning"), "slept (the case is live): {toast:?}");
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "the release press came back as a fire");
    assert!(!latched(&hg));
    // With no rope out: G (a fire) and the bed in the same frame. The night in bed drops the
    // press; it never fires after waking.
    hg.state.write_clock(0, step);
    hg.state.players[0].place_cooldown = 0;
    hg.state.toast = None;
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.mouse_button_pressed(MouseButton::Right);
    zero_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.state.input.mouse_button_released(MouseButton::Right);
    let toast = hg.state.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("Good morning"), "slept again (the case is live): {toast:?}");
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "a fire pressed with the bed fired after waking");
    assert!(!latched(&hg));
}

/// Review major 4: the hook swapped out of the off-hand and back through the window path,
/// with no frame or step between: the rope is let go at the swap itself.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_offhand_swap_out_and_back_lets_go_at_the_swap() {
    let (mut hg, _) = rigged("harness-grapple-swap", PlayMode::Survival);
    hooked(&mut hg);
    let swap = crate::window::WindowClick::SwapHands { slot: 0 };
    assert_eq!(hg.state.apply_window_click(0, &swap), crate::window::ClickResult::Done);
    assert_eq!(hg.state.apply_window_click(0, &swap), crate::window::ClickResult::Done);
    assert!(crate::grapple::is_hook(hg.state.players[0].hands_items().1), "the hook is back in the off-hand");
    assert_eq!(hg.state.players[0].player.rope, None, "a hook that left the off-hand let go");
}

/// Review major 4: mounting a horse lets go at the acceptance, in the frame it happens (not
/// at the next step's check, after a frame drawn with a rope from a seated body).
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_mounting_lets_go_at_the_acceptance() {
    let (mut hg, feet) = rigged("harness-grapple-mount", PlayMode::Survival);
    hooked(&mut hg);
    hg.state.players[0].inventory.set_slot(0, None);
    let at = glam::Vec3::new(feet[0] as f32 + 1.8, feet[1] as f32, feet[2] as f32 + 0.5);
    crate::entity::spawn_mob(&mut hg.state.ecs, crate::mob::MobType::Horse, at);
    aim_at(&mut hg, at + glam::Vec3::Y * 0.9);
    hg.state.players[0].place_cooldown = 0;
    hg.state.input.mouse_button_pressed(MouseButton::Right);
    zero_step_frame(&mut hg);
    hg.state.input.mouse_button_released(MouseButton::Right);
    assert!(hg.state.players[0].riding.is_some(), "mounted (the case is live)");
    assert_eq!(hg.state.players[0].player.rope, None, "the mount let go");
}

/// Review major 4: a death after the step's physics (a lethal landing on a slack rope) lets
/// go in the tick that kills, before any frame draws the body.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_a_death_after_physics_lets_go_in_that_tick() {
    let (mut hg, feet) = rigged("harness-grapple-death", PlayMode::Survival);
    let (x, z) = (feet[0] + 1, feet[2]);
    for y in feet[1]..feet[1] + 44 {
        hg.state.world.set_block(x, y, z, block::AIR);
    }
    let p = &mut hg.state.players[0];
    p.player.pos = glam::Vec3::new(x as f32 + 0.5, feet[1] as f32 + 40.0, z as f32 + 0.5);
    p.player.velocity = glam::Vec3::ZERO;
    // An anchor halfway down, 2.5 to the side: the hand stays within 22 of it from the top
    // (feet + 41.2) to the floor (feet + 1.2), so the 26 rope never pulls.
    let anchor = glam::IVec3::new(feet[0] + 3, feet[1] + 21, feet[2]);
    hg.state.world.set_block(anchor.x, anchor.y, anchor.z, block::STONE);
    let p = &mut hg.state.players[0];
    p.player.rope = Some(crate::grapple::Rope {
        cell: anchor,
        face: 1,
        length: crate::grapple::MAX_LEN,
        taut: false,
    });
    for _ in 0..80 {
        hg.ticks(1);
        if hg.state.players[0].combat.dead {
            break;
        }
        assert!(hg.state.players[0].player.rope.is_some_and(|r| !r.taut), "slack all the way down");
    }
    assert!(hg.state.players[0].combat.dead, "the landing kills");
    assert_eq!(hg.state.players[0].player.rope, None, "the dying tick let go");
}

/// Review major 4: leaving the world lets go of the rope and drops a pending press in the
/// retained seat.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_world_exit_lets_go() {
    let (mut hg, _) = rigged("harness-grapple-exit", PlayMode::Survival);
    hooked(&mut hg);
    latch_fire(&mut hg);
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    assert_eq!(hg.state.players[0].player.rope, None, "the exit let go");
    assert!(!latched(&hg), "the exit dropped the press");
}

// ── Codex S8g-1 recheck (2026-12-03): presses across brief UI transitions ──────────────────

/// Recheck N3: G and E on a zero-step frame, then Esc closes the inventory before the next
/// frame (the real close, `esc_crafting`). The press was made as the inventory opened: it is
/// dropped, and no later step fires it.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_inventory_opened_and_closed_before_a_step_never_fires() {
    let (mut hg, _) = rigged("harness-grapple-inv-close", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.key_pressed(KeyCode::KeyE);
    zero_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.state.input.key_released(KeyCode::KeyE);
    assert!(hg.state.players[0].crafting_ui.open, "the inventory opened");
    hg.state.esc_crafting();
    assert!(!hg.state.players[0].crafting_ui.open, "Esc closed it before the next frame");
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "the hook fired after an inventory opened and closed");
    assert!(!latched(&hg));
    // Freeing the cursor (any screen that does, between two frames) drops the keyboard seat's
    // press at once.
    latch_fire(&mut hg);
    hg.state.release_cursor();
    assert!(!latched(&hg), "freeing the cursor dropped the press");
    hg.state.capture_cursor();
}

/// Recheck N3: a press latched on a zero-step frame, then Esc pauses and Esc resumes before
/// the next frame (the Pause and Resume arms of the key handler, no paused frame between).
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_pause_and_resume_within_a_frame_drop_the_press() {
    let (mut hg, _) = rigged("harness-grapple-pause-blink", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyG);
    zero_step_frame(&mut hg);
    hg.state.input.key_released(KeyCode::KeyG);
    assert!(latched(&hg), "the press is latched");
    // A second seat (a controller) with a press latched too: the pause is for every seat.
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + glam::Vec3::new(2.0, 0.0, 0.0)), 1);
    hg.state.players[1].offhand = hook();
    hg.state.players[1].grapple_edge = Some(crate::grapple::Edge::Fire);
    // Esc: the Pause arm (`pause_game`; red before the fix with its old body inline: release
    // the cursor, hide the look panel, pause).
    hg.state.pause_game();
    // Esc again: the Resume arm.
    hg.state.mode = crate::GameMode::Playing;
    hg.state.capture_cursor();
    assert!(!latched(&hg), "the pause dropped seat 0's press");
    assert_eq!(hg.state.players[1].grapple_edge, None, "the pause dropped seat 1's press");
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "a press from before the pause fired after it");
    assert!(!latched(&hg));
}

/// Recheck N3 (and review major 4's open half): a pending fire, with no rope out, and the
/// hook swapped out of the off-hand and back through the window path before the next step.
/// The hook left the off-hand, so the press goes with it.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_pending_fire_goes_when_the_hook_leaves_the_off_hand() {
    let (mut hg, _) = rigged("harness-grapple-swap-pending", PlayMode::Survival);
    aim_up(&mut hg);
    latch_fire(&mut hg);
    let swap = crate::window::WindowClick::SwapHands { slot: 0 };
    assert_eq!(hg.state.apply_window_click(0, &swap), crate::window::ClickResult::Done);
    assert_eq!(hg.state.apply_window_click(0, &swap), crate::window::ClickResult::Done);
    assert!(crate::grapple::is_hook(hg.state.players[0].hands_items().1), "the hook is back in the off-hand");
    assert!(!latched(&hg), "the swap dropped the press");
    hg.ticks(2);
    assert_eq!(hg.state.players[0].player.rope, None, "the press fired after the hook came back");
}

/// Recheck N3: a second seat's per-seat windows (its dispenser among them) take the grapple
/// out of play, though a controller seat's cursor always reads as captured. A latched press
/// meets the step with the window open and is dropped; with it shut, the same press fires.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_a_second_seats_windows_hold_its_press() {
    let (mut hg, feet) = rigged("harness-grapple-seat1-window", PlayMode::Survival);
    let p0 = hg.state.players[0].player.pos;
    assert_eq!(hg.state.add_local_seat(p0 + glam::Vec3::new(2.0, 0.0, 0.0)), 1);
    // Seat 1 is a controller (pad slot 0): its cursor always reads as captured.
    let _ = hg.state.gamepad.pad_for_test(0);
    let s1 = hg.state.players[1].player.pos;
    let (x, z) = (s1.x.floor() as i32, s1.z.floor() as i32);
    hg.state.world.set_block(x, feet[1] + 9, z, block::STONE);
    let seat = &mut hg.state.players[1];
    seat.player.flying = false;
    seat.offhand = hook();
    seat.camera.pitch = 1.55;
    let cell = (feet[0], feet[1] - 1, feet[2]);
    type Open = fn(&mut crate::player_slot::PlayerSlot, Option<(i32, i32, i32)>);
    let windows: [(&str, Open); 8] = [
        ("dispenser", |s, c| s.open_dispenser = c),
        ("tip jar", |s, c| s.open_tip_jar = c),
        ("bounty board", |s, c| s.open_bounty_board = c),
        ("repair bench", |s, c| s.open_repair_bench = c),
        ("market hub", |s, c| s.open_market_hub = c),
        ("auction", |s, c| s.open_auction = c),
        ("bazaar", |s, c| s.open_bazaar = c),
        ("village bell", |s, c| s.pending_bell = c),
    ];
    for (name, open) in windows {
        open(&mut hg.state.players[1], Some(cell));
        assert!(!hg.state.grapple_in_play(1, true), "{name}: the window takes seat 1 out of play");
        hg.state.players[1].grapple_edge = Some(crate::grapple::Edge::Fire);
        hg.ticks(1);
        assert_eq!(hg.state.players[1].player.rope, None, "{name}: fired behind the window");
        assert_eq!(hg.state.players[1].grapple_edge, None, "{name}: the press is dropped");
        open(&mut hg.state.players[1], None);
    }
    // Control: with no window, the same press fires.
    assert!(hg.state.grapple_in_play(1, true));
    hg.state.players[1].grapple_edge = Some(crate::grapple::Edge::Fire);
    hg.ticks(1);
    assert!(hg.state.players[1].player.rope.is_some(), "the control press fires");
}

// ── Codex S8g-1 recheck 2 (2026-12-03): a raw press before its first frame ─────────────────

/// Recheck 2: G pressed, then Esc pauses and Esc resumes, all before the next redraw. The press
/// never reached a frame, so it was never latched: the raw key flag goes at the pause too, and
/// no later step fires.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_a_raw_press_before_its_first_frame_does_not_survive_the_pause() {
    let (mut hg, _) = rigged("harness-grapple-raw-pause", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.key_released(KeyCode::KeyG);
    assert!(!latched(&hg), "not latched yet: no frame has run");
    hg.state.pause_game();
    hg.state.mode = crate::GameMode::Playing;
    hg.state.capture_cursor();
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "a G pressed before the pause fired after it");
    assert!(!latched(&hg));
    // Control: the same press with no pause fires.
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.key_released(KeyCode::KeyG);
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert!(hg.state.players[0].player.rope.is_some(), "the control press fires");
}

/// Codex S8g-1 recheck 3 (minor): G tapped WHILE paused, then a resume before the next redraw.
/// The tap came while the seat was out of play, so capturing the cursor again drops it.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_a_tap_while_paused_does_not_leak_through_the_resume() {
    let (mut hg, _) = rigged("harness-grapple-paused-tap", PlayMode::Survival);
    aim_up(&mut hg);
    hg.state.pause_game();
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.state.mode = crate::GameMode::Playing;
    hg.state.capture_cursor();
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert_eq!(hg.state.players[0].player.rope, None, "a G tapped while paused fired after the resume");
    assert!(!latched(&hg));
    // Control: a tap in play fires.
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.state.input.key_released(KeyCode::KeyG);
    due_step_frame(&mut hg);
    due_step_frame(&mut hg);
    assert!(hg.state.players[0].player.rope.is_some(), "the control tap fires");
}

/// Codex S8g-1 recheck 4 (minor): taking the cursor back on its own (the native focus
/// reconciliation) never drops a press made in play, keyboard or touch. A press made out of
/// play never gets that far: the key handler refuses it then.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_a_recapture_alone_keeps_a_press_made_in_play() {
    let (mut hg, _) = rigged("harness-grapple-recapture", PlayMode::Survival);
    hg.state.release_cursor();
    hg.state.touch.grapple_pressed = true;
    hg.state.input.grapple = true;
    hg.state.capture_cursor();
    assert!(hg.state.touch.grapple_pressed, "the recapture dropped a touch press made in play");
    assert!(hg.state.input.grapple, "the recapture dropped a key press made in play");
}
