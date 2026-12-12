//! A complete Workshop edit using the local controls. Linux has no touch
//! overlay, so feed the same button positions to TouchInput, explicitly pass
//! its slot selection to P1 and advance the Workshop clock one tick at a time.
//! The panel itself has separate finger-driven egui tests.

use crate::GameState;
use crate::scenario::{PendingScenarioLaunch, named_builtin_def};
use crate::test_game_harness::HeadlessGame;
use crate::touch_input::{ButtonKind, WorkshopControls, layout_buttons};

const W: f32 = 765.0;
const H: f32 = 344.0;

fn sync(st: &mut GameState) {
    st.touch.set_suspended(st.touch_suspended());
    st.touch.set_workshop_controls(st.touch_workshop_controls());
}

fn press(st: &mut GameState, kind: ButtonKind) {
    sync(st);
    let (_, r) = layout_buttons(W, H, 1.0).into_iter().find(|(k, _)| *k == kind).unwrap();
    st.touch.on_touch_start(1, (r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5);
}

fn select(game: &mut HeadlessGame, index: usize) {
    let st = &mut game.state;
    sync(st);
    let g = crate::hud_ui::hotbar_geom(0.0, 0.0, W, H);
    let cx = g.x + index as f32 * (g.slot + g.gap) + g.slot * 0.5;
    st.touch.on_touch_start(2, cx, g.y + g.slot * 0.5);
    st.touch.on_touch_end(2);
    st.input.hotbar_select = st.touch.to_intent().hotbar_select;
    assert_eq!(st.input.hotbar_select, Some(index));
    st.touch.end_frame();
    game.tickless_frames(1);
    assert_eq!(game.state.players[0].hotbar_slot, index);
}

fn open(st: &mut GameState) {
    press(st, ButtonKind::Place);
    st.touch.on_touch_end(1);
    assert!(st.touch.take_paint_pressed());
    st.open_touch_paint_panel();
    assert!(st.skin_picker_open && st.touch_suspended() && !st.show_objective);
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_touch_fresh_coat_charges_dabs_and_wears_the_pinned_pixels() {
    let name = "touch-fresh-coat";
    let _root = crate::save::WorldsRootGuard::new(name);
    let def = named_builtin_def("fresh-coat").unwrap();
    let mut meta = crate::save::WorldMeta::new(name);
    meta.world_type = def.world_type.clone().unwrap();
    meta.mark_workshop();
    crate::save::save_world_meta(name, &meta).unwrap();
    let mut game = HeadlessGame::boot_into_world(name);
    game.state.pending_scenario_launch = Some(PendingScenarioLaunch::new(def));
    game.ticks(1);
    let st = &mut game.state;
    assert!(st.scenario_fresh_arena && st.world.is_workshop && st.is_creative);
    st.touch.set_display(W, H, 1.0);
    st.skin_wardrobe = crate::skin_wardrobe::SkinWardrobe::new();
    st.players[0].face_workshop_mannequin();
    st.show_objective = false;
    let before = st.skin_wardrobe.active_descriptor().skin_rgba();
    st.open_touch_paint_panel();
    assert!(!st.skin_picker_open, "a standing mannequin cannot be pinned");
    select(&mut game, 8);
    assert_eq!(game.state.touch_workshop_controls(), WorkshopControls::Bellows);
    // Release one tick early. No lock and no painter.
    press(&mut game.state, ButtonKind::Place);
    game.tickless_frames(1);
    game.state
        .world
        .workshop
        .tick_blow_ups(crate::workshop::BLOW_UP_CHARGE_TICKS - 1);
    assert!(game.state.world.workshop.has_avatar_project());
    assert!(game.state.world.workshop.locked_avatar_project().is_none());
    game.state.touch.on_touch_end(1);
    game.state.touch.end_frame();
    game.tickless_frames(1);
    game.state.world.workshop.tick_blow_ups(1);
    game.state
        .world
        .workshop
        .tick_blow_ups(crate::workshop::BLOW_UP_COLLAPSE_TICKS);
    assert!(!game.state.world.workshop.has_avatar_project());
    // A single sustained hold must survive every end-of-frame edge clear.
    press(&mut game.state, ButtonKind::Place);
    for _ in 0..crate::workshop::BLOW_UP_CHARGE_TICKS {
        game.tickless_frames(1);
        game.state.world.workshop.tick_blow_ups(1);
        game.state.touch.end_frame();
    }
    game.state.touch.on_touch_end(1);
    assert!(game.state.world.workshop.locked_avatar_project().is_some());
    game.state.open_touch_paint_panel();
    assert!(!game.state.skin_picker_open, "put the Bellows down first");
    select(&mut game, 1);
    let st = &mut game.state;
    assert!(st.touch_paint_ready());
    st.controls_card_open = true;
    st.open_touch_paint_panel();
    assert!(!st.skin_picker_open, "another modal still owns input");
    st.controls_card_open = false;
    st.show_objective = true;
    open(st);
    let ink = [7, 1, 229, 255];
    st.skin_paint.as_mut().unwrap().set_color(ink);
    press(st, ButtonKind::Break);
    assert!(!st.touch.painting(), "a tap inside the panel is never a stroke");
    st.skin_picker_open = false;
    // Aim at the middle of the inflated body from the actual spawn.
    let p = &mut st.players[0];
    let d = glam::Vec3::from_array(crate::workshop::WORKSHOP_MANNEQUIN_POS)
        + glam::Vec3::Y * crate::workshop::AVATAR_BLOW_UP_SCALE
        - p.player.eye_pos();
    p.camera.pitch = d.y.atan2(d.x.hypot(d.z));
    press(st, ButtonKind::Break);
    st.touch.on_touch_end(1);
    assert!(st.touch.painting() && !st.touch.to_intent().break_block);
    game.tickless_frames(1);
    game.state.touch.end_frame();
    let draft = game.state.skin_paint.as_ref().unwrap();
    assert_eq!(draft.undo.len(), 1);
    assert!(draft.buffer.chunks_exact(4).any(|pixel| pixel == ink));
    let painted = draft.buffer.clone();
    assert_ne!(painted, before);
    assert_eq!(game.state.skin_wardrobe.active_descriptor().skin_rgba(), before);
    assert!(!game.state.scenario.as_ref().unwrap().is_ended());
    open(&mut game.state);
    game.state.skin_picker_open = false;
    game.state.pending_skin_pin = true;
    game.tickless_frames(1);
    let st = &game.state;
    assert!(st.skin_paint.is_none() && !st.pending_skin_pin);
    assert!(st.scenario.as_ref().unwrap().shows_blocking_end_card());
    assert!(st.touch_suspended() && !st.touch_paint_ready());
    assert_eq!(st.local_cosmetic.skin_rgba(), painted);
    // Test builds use a per-process temporary profile.
    let saved = crate::skin_wardrobe_store::load_from_path(&crate::skin_wardrobe_store::profile_path())
        .unwrap()
        .unwrap();
    assert_eq!(saved.active_descriptor().skin_rgba(), painted);
}
