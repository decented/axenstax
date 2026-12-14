//! Native input handlers and the actual egui screens without a window or GPU.

use super::*;
use crate::menu::{self, MenuAction};
use egui::{Event, Pos2, RawInput, Rect, vec2};
use gilrs::Button;

fn raw(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))),
        events,
        ..Default::default()
    }
}

fn poll(pads: &mut GamepadSystem, btn: Option<Button>) {
    if let Some(btn) = btn {
        pads.button_for_test(0, btn, true);
        pads.button_for_test(0, btn, false);
    }
    pads.update();
    pads.consume_all_menu_actions();
}

fn lobby(
    ctx: &egui::Context,
    menu: &mut MenuState,
    pads: &mut GamepadSystem,
    button: Option<Button>,
    events: Vec<Event>,
) -> MenuAction {
    poll(pads, button);
    let mut input = raw(events);
    let activate = lobby_nav(ctx, &mut input, pads, menu);
    let entering = activate && matches!(menu.dialog, MenuDialog::None);
    ctx.begin_pass(input);
    let action = menu::draw_main_menu(ctx, menu);
    if entering && matches!(menu.dialog, MenuDialog::Create { .. }) {
        menu::focus_pad_create(ctx);
    }
    let _ = ctx.end_pass();
    action
}

#[test]
fn controller_lobby_from_empty_home_through_create_and_back_to_play() {
    let _root = crate::save::WorldsRootGuard::new("controller-lobby");
    let mut pads = GamepadSystem::offline_for_test();
    for empty in [true, false] {
        let mut menu = MenuState::new();
        assert_eq!(menu.worlds.is_empty(), empty);
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, false);
        let mut frame = |btn| lobby(&ctx, &mut menu, &mut pads, btn, vec![]);
        for btn in [None, None, None, Some(Button::DPadDown), None] {
            assert!(matches!(frame(btn), MenuAction::None));
        }
        if empty {
            assert!(matches!(frame(Some(Button::South)), MenuAction::None));
            for _ in 0..5 {
                assert!(matches!(frame(None), MenuAction::None));
            }
        }
        let MenuAction::LoadWorld(folder, _) = frame(Some(Button::South)) else {
            panic!("the focused local action must play (empty = {empty})");
        };
        let meta = crate::save::load_world_meta(&folder);
        assert_eq!(meta.display_name, "New World 1");
        if empty {
            // Creation reserves metadata. The local world appears on Home
            // after its first world save has committed.
            assert!(crate::save::list_world_entries().is_empty());
            let world = crate::world::World::new();
            let seat = crate::player_slot::PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
            crate::save::save_world(&folder, &world, &[seat], meta.seed, &[], &[], None, None).unwrap();
        }
        let entries = crate::save::list_world_entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].folder_name, folder);
        let tick = pads.take_tick_intent(0, 0.05).unwrap();
        assert!(!tick.jump_pressed && !tick.toggle_flight);
    }
}

#[test]
fn pointer_release_and_pad_confirm_do_not_both_activate_the_lobby() {
    let _root = crate::save::WorldsRootGuard::new("controller-pointer");
    let mut pads = GamepadSystem::offline_for_test();
    poll(&mut pads, Some(Button::South));
    let mut input = raw(vec![Event::PointerButton {
        pos: Pos2::ZERO,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(!lobby_nav(&egui::Context::default(), &mut input, &pads, &MenuState::new()));
    assert_eq!(input.events.len(), 1);
}

#[test]
fn controller_create_focus_also_works_in_run_ui() {
    let _root = crate::save::WorldsRootGuard::new("controller-create-focus");
    let mut menu = MenuState::new();
    menu.dialog = menu::new_create_dialog();
    let ctx = egui::Context::default();
    let _ = ctx.run_ui(raw(vec![]), |ui| menu::focus_pad_create(ui.ctx()));
    let mut output = egui::FullOutput::default();
    for _ in 0..6 {
        output = ctx.run_ui(raw(vec![]), |ui| {
            assert!(matches!(menu::draw_main_menu(ui.ctx(), &mut menu), MenuAction::None));
        });
    }
    let focused = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).unwrap();
    assert!(output.shapes.iter().any(|s| {
        let egui::Shape::Text(t) = &s.shape else {
            return false;
        };
        t.galley.text() == "Create & Play" && focused.interact_rect.contains(t.pos)
    }));
    assert!(crate::save::list_world_entries().is_empty());
}

#[test]
fn controller_connected_does_not_take_keyboard_focus_from_world_name() {
    let _root = crate::save::WorldsRootGuard::new("controller-text");
    let mut pads = GamepadSystem::offline_for_test();
    pads.pad_for_test(0);
    let mut menu = MenuState::new();
    menu.dialog = menu::new_create_dialog();
    let ctx = egui::Context::default();
    // An abandoned pad request must expire even if another screen
    // replaced Create for just one frame before the user typed.
    ctx.begin_pass(raw(vec![]));
    menu::focus_pad_create(&ctx);
    let _ = ctx.end_pass();
    ctx.begin_pass(raw(vec![]));
    let _ = ctx.end_pass();
    for _ in 0..6 {
        lobby(&ctx, &mut menu, &mut pads, None, vec![]);
    }
    lobby(
        &ctx,
        &mut menu,
        &mut pads,
        None,
        vec![Event::Text("Mill".into())],
    );
    assert!(matches!(menu.dialog, MenuDialog::Create { ref name, .. } if name == "Mill"));
    assert!(crate::save::list_world_entries().is_empty());
}

#[test]
fn controller_pause_seeds_resume_and_protects_both_confirmations() {
    for (mut quit, mut creative) in [(false, false), (true, false), (false, true)] {
        let confirming = quit || creative;
        let mut pads = GamepadSystem::offline_for_test();
        let ctx = egui::Context::default();
        let mut difficulty = String::from("normal");
        let mut frame = |btn| {
            poll(&mut pads, btn);
            let mut input = raw(vec![]);
            pause_nav(&ctx, &mut input, &pads, false);
            ctx.begin_pass(input);
            let click = menu::draw_pause_menu(
                &ctx,
                "Valley",
                &mut quit,
                &mut creative,
                &mut difficulty,
                false,
                false,
                1,
                false,
                None,
                None,
                None,
            );
            let _ = ctx.end_pass();
            click
        };
        for btn in [None, None, Some(Button::Start), None, None] {
            assert_eq!(frame(btn), -1);
        }
        let click = frame(Some(Button::South));
        assert_eq!(click, if confirming { -1 } else { menu::PAUSE_RESUME });
        assert!(!quit && !creative);
        assert_eq!(difficulty, "normal");
    }
}

#[test]
fn controller_can_enable_large_guide_text_in_trial_settings() {
    let ctx = egui::Context::default();
    let mut pads = GamepadSystem::offline_for_test();
    let mut settings = menu::SettingsPanelState { open: true, ..Default::default() };
    let mut gfx = crate::graphics_settings::GraphicsSettings::default();
    let mut expected = gfx.clone();
    expected.large_guide_text = true;
    let mut frame = |button| {
        poll(&mut pads, button);
        let mut input = raw(vec![]);
        pause_nav(&ctx, &mut input, &pads, true);
        ctx.begin_pass(input);
        let action = menu::draw_settings_panel(&ctx, &mut settings, &mut gfx, false, true);
        let _ = ctx.end_pass();
        action
    };
    for _ in 0..5 {
        let _ = frame(None);
    }
    for direction in [Button::DPadDown, Button::DPadRight, Button::DPadRight] {
        let _ = frame(Some(direction));
        let _ = frame(None);
    }
    assert!(matches!(frame(Some(Button::South)), menu::SettingsPanelAction::Changed));
    assert_eq!(gfx, expected);
}

#[test]
fn controller_controls_card_scrolls_and_both_face_buttons_can_dismiss() {
    for large in [false, true] {
        exercise_controls_card(large);
    }
}

fn exercise_controls_card(large: bool) {
    use crate::controls::{ControlsLayout, show_controls_card};
    let ctx = egui::Context::default();
    let mut pads = GamepadSystem::offline_for_test();
    let mut frame = |btn| {
        poll(&mut pads, btn);
        let mut input = raw(vec![]);
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 500.0)));
        ctx.begin_pass(input);
        let closed = show_controls_card(
            &ctx,
            ControlsLayout::Pad,
            &crate::keybindings::Bindings::defaults(),
            pads.gamepads().first(),
            large,
        );
        let output = ctx.end_pass();
        let visible = |prefix: &str| output.shapes.iter().any(|shape| {
            let egui::Shape::Text(t) = &shape.shape else {
                return false;
            };
            t.galley.text().starts_with(prefix) && shape.clip_rect.expand(1.0).contains_rect(t.galley.rect.translate(t.pos.to_vec2()))
        });
        (closed, visible("A / B"), visible("With plenty of all five"), visible("Moving and building"))
    };
    for _ in 0..4 {
        assert!(!frame(None).0);
    }
    assert!(frame(None).3, "the first section must start visible (large text: {large})");
    let (mut read, mut guide) = (false, false);
    for _ in 0..24 {
        assert!(!frame(Some(Button::DPadDown)).0);
        let (closed, visible, last, _) = frame(None);
        assert!(!closed);
        read |= visible;
        guide |= last;
    }
    assert!(read, "last mapping must be reachable on a short screen");
    assert!(guide, "the pad must reach the last field guide line");
    let mut returned = false;
    for _ in 0..24 {
        assert!(!frame(Some(Button::DPadUp)).0);
        let (closed, _, _, first) = frame(None);
        assert!(!closed);
        returned |= first;
    }
    assert!(returned, "the first section must be reachable again (large text: {large})");
    assert!(frame(Some(Button::East)).0);
    assert!(frame(Some(Button::South)).0);
}

#[test]
fn controller_create_millrace_with_visible_focus_even_across_wrapped_choices() {
    use Button::{DPadDown, DPadLeft, DPadRight, DPadUp, South};
    for (w, h) in [(1280.0, 720.0), (768.0, 576.0), (600.0, 340.0), (384.0, 552.0)] {
        let _root = crate::save::WorldsRootGuard::new("controller-create-millrace");
        let ctx = egui::Context::default();
        let mut pads = GamepadSystem::offline_for_test();
        let mut menu = MenuState::new();
        crate::egui_integration::configure_style_for(&ctx, false);
        let mut frame = |buttons: &[Button]| {
            for &key in buttons {
                pads.button_for_test(0, key, true);
                pads.button_for_test(0, key, false);
            }
            poll(&mut pads, None);
            let mut input = raw(vec![]);
            input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h)));
            let activate = lobby_nav(&ctx, &mut input, &pads, &menu);
            let entering = activate && matches!(menu.dialog, MenuDialog::None);
            ctx.begin_pass(input);
            let action = menu::draw_main_menu(&ctx, &mut menu);
            if entering && matches!(menu.dialog, MenuDialog::Create { .. }) {
                menu::focus_pad_create(&ctx);
            }
            // Measure the response from the same pass as its painted label.
            let focus = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id));
            (action, ctx.end_pass(), focus)
        };
        for buttons in [&[][..], &[], &[], &[DPadDown], &[], &[South], &[], &[], &[]] {
            assert!(matches!(frame(buttons).0, MenuAction::None));
        }
        for (buttons, label) in [
            (&[][..], "Create & Play"),
            (&[DPadDown], "Survival"),
            (&[DPadDown], "Normal"),
            (&[DPadRight], "Blank Canvas"),
            (&[DPadLeft], "Normal"),
            (&[DPadLeft], crate::millrace::NAME),
            (&[South], crate::millrace::NAME),
            (&[DPadUp], "Survival"),
            (&[DPadDown], crate::millrace::NAME),
            (&[DPadUp], "Survival"),
            // The choice and the movement into the header cannot also
            // create the world even if the two edges arrived together.
            (&[DPadUp, South], "Create & Play"),
        ] {
            assert!(matches!(frame(buttons).0, MenuAction::None), "{w} {label}");
            let _ = frame(&[]);
            let (_, output, focus) = frame(&[]);
            let focus = focus.unwrap_or_else(|| panic!("lost focus at {w}×{h} on {label}"));
            assert!(focus.interact_rect.height() >= focus.rect.height() - 1.0, "{w}×{h} clipped {label}: {focus:?}");
            assert!(output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label
                    && focus.interact_rect.contains(t.pos) && s.clip_rect.contains(t.pos))
            }), "{w}×{h} expected {label}: {focus:?}");
            assert!(crate::save::list_world_entries().is_empty());
        }
        let (MenuAction::LoadWorld(folder, crate::spawn_pref::SpawnPref::Millrace), _, _) = frame(&[South]) else {
            panic!("separate A must start Millrace at {w}×{h}");
        };
        let meta = crate::save::load_world_meta(&folder);
        assert_eq!(meta.game_mode, "survival");
        assert_eq!(meta.display_name, "New World 1");
    }
}
