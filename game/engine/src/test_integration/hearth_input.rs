//! Tier 3 S1 step 5b — the Hearth opens through the existing `Action::Use` (T §11.4): with Use
//! on its default, on a keyboard key and on a side mouse button, never while chat, a text
//! field, another panel or a modal holds the focus, and the one gesture hint names whatever Use
//! is bound to. The binding table and `InputState` are driven without a window; the game loop's
//! own arm is a thin call of `hearth_ui::use_opens_hearth` and `GameState::open_hearth_window`
//! (a `HeadlessGame` run of the arm is owed, as for step 3's arms).

use std::sync::Arc;

use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::hearth_ui::{use_hint, use_opens_hearth};
use crate::input::InputState;
use crate::keybindings::{route_key, Action, Binding, Bindings, KeyRoute, Rebind};

/// A fresh input state whose Use is `to` (the default when `None`), and the bindings it holds.
fn input_with_use(to: Option<Binding>) -> (InputState, Bindings) {
    let mut bindings = Bindings::defaults();
    if let Some(binding) = to {
        assert!(matches!(bindings.rebind(Action::Use, binding), Rebind::Bound | Rebind::Swapped { .. }));
    }
    let mut input = InputState::new();
    input.set_bindings(Arc::new(bindings.clone()));
    (input, bindings)
}

fn press(input: &mut InputState, binding: Binding) {
    match binding {
        Binding::Key(key) => input.key_pressed(key),
        Binding::Mouse(button) => input.mouse_button_pressed(button),
        other => panic!("not a key or a button: {other:?}"),
    }
}

#[test]
fn the_hearth_opens_with_use_rebound_to_a_key_and_to_a_side_mouse_button() {
    let cases = [
        ("the default", Binding::Mouse(MouseButton::Right), None),
        ("a keyboard key", Binding::Key(KeyCode::KeyU), Some(Binding::Key(KeyCode::KeyU))),
        ("a side mouse button", Binding::Mouse(MouseButton::Back), Some(Binding::Mouse(MouseButton::Back))),
    ];
    for (label, binding, rebound) in cases {
        let (mut input, bindings) = input_with_use(rebound);
        assert_eq!(bindings.binding_for(Action::Use), binding, "{label}");

        // The press of what Use is bound to is a use; with the cursor in play and a standing
        // Place naming the Hearth, it opens the window.
        input.cursor_captured = true;
        press(&mut input, binding);
        let intent = input.to_intent();
        assert!(intent.place_block, "{label}: the press is a use");
        assert!(use_opens_hearth(intent.place_block, intent.cursor_captured, false, true), "{label}: it opens");
        input.release_all_inputs();
        input.end_frame();

        // Not while the cursor is free (chat open, a text field focused or another panel up)...
        input.cursor_captured = false;
        press(&mut input, binding);
        let intent = input.to_intent();
        assert!(!use_opens_hearth(intent.place_block, intent.cursor_captured, false, true), "{label}: no panel, chat or field");
        // ...nor under a modal, nor for a Hearth no standing Place names.
        assert!(!use_opens_hearth(true, true, true, true), "{label}: a modal is up");
        assert!(!use_opens_hearth(true, true, false, false), "{label}: an ordinary Hearth block");
        assert!(!use_opens_hearth(false, true, false, true), "{label}: no press");
        input.release_all_inputs();
        input.end_frame();

        // A rebound Use is not the old right click any more.
        if rebound.is_some() {
            input.cursor_captured = true;
            input.mouse_button_pressed(MouseButton::Right);
            assert!(!input.to_intent().place_block, "{label}: the old right click no longer uses");
        }

        // The hint names what Use is bound to now, and no literal key or button of its own.
        let hint = use_hint(&bindings);
        assert_eq!(hint, format!("Open this again with {} on the Hearth.", bindings.hint(Action::Use)), "{label}");
    }
}

#[test]
fn a_key_press_never_reaches_the_game_while_chat_or_a_text_field_holds_the_keyboard() {
    assert_eq!(route_key(false, false), KeyRoute::Play);
    assert_eq!(route_key(true, false), KeyRoute::ReleaseOnly, "chat is open");
    assert_eq!(route_key(false, true), KeyRoute::ReleaseOnly, "a text field has the keyboard");
    assert_eq!(route_key(true, true), KeyRoute::ReleaseOnly);
}

#[test]
fn the_hint_follows_a_rebinding_made_after_the_window_was_first_drawn() {
    let (_, default) = input_with_use(None);
    let (_, key) = input_with_use(Some(Binding::Key(KeyCode::KeyU)));
    assert_ne!(use_hint(&default), use_hint(&key));
    assert!(use_hint(&key).contains(" with U on "), "{}", use_hint(&key));
}
