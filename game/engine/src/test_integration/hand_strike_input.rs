//! Tier 3 S2 step B1 — the hand strike is reached by the existing `Action::Use` (T §7.5, §11.4),
//! whatever it is bound to, and never while the seat's input is held. The binding table and
//! `InputState` are driven without a window, as the Hearth's input tests are
//! (`hearth_input.rs`); the arms in `game_loop` ask `hand_strike::use_strikes` with the same
//! three facts (the press, the cursor, and `hearth_ui::seat_holds_focus`) and the HeadlessGame
//! test `game_harness_a_seat_lights_a_keg_and_a_plank_by_hand` runs them, rebound, in the real
//! game.

use std::sync::Arc;

use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::hand_strike::use_strikes;
use crate::hearth_ui::{seat_holds_focus, use_opens_hearth};
use crate::input::InputState;
use crate::keybindings::{Action, Binding, Bindings, Rebind};
use crate::player_slot::PlayerSlot;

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
    }
}

fn cases() -> [(&'static str, Binding, Option<Binding>); 3] {
    [
        ("the default", Binding::Mouse(MouseButton::Right), None),
        ("a keyboard key", Binding::Key(KeyCode::KeyU), Some(Binding::Key(KeyCode::KeyU))),
        ("a side mouse button", Binding::Mouse(MouseButton::Back), Some(Binding::Mouse(MouseButton::Back))),
    ]
}

/// The strike is a Use: with Use on its default, on a keyboard key and on a side mouse button, the
/// press of what Use is bound to strikes (and the old right click no longer does once rebound).
#[test]
fn the_hand_strike_follows_use_rebound_to_a_key_and_to_a_side_mouse_button() {
    for (label, binding, rebound) in cases() {
        let (mut input, bindings) = input_with_use(rebound);
        assert_eq!(bindings.binding_for(Action::Use), binding, "{label}");
        input.cursor_captured = true;
        press(&mut input, binding);
        let intent = input.to_intent();
        assert!(intent.place_block, "{label}: the press is a use");
        assert!(use_strikes(intent.place_block, intent.cursor_captured, false), "{label}: and a use is a strike");
        input.release_all_inputs();
        input.end_frame();

        // No press: no strike. A free cursor (a menu): no strike.
        assert!(!use_strikes(false, true, false), "{label}: no press");
        input.cursor_captured = false;
        press(&mut input, binding);
        let intent = input.to_intent();
        assert!(!use_strikes(intent.place_block, intent.cursor_captured, false), "{label}: the cursor is free");
        input.release_all_inputs();
        input.end_frame();

        // A rebound Use is not the old right click any more.
        if rebound.is_some() {
            input.cursor_captured = true;
            input.mouse_button_pressed(MouseButton::Right);
            assert!(!use_strikes(input.to_intent().place_block, true, false), "{label}: the old right click no longer strikes");
        }
    }
}

/// A binding conflict swaps within its context, as built: Use taken onto Jump's key swaps Jump onto
/// Use's old binding, and the press of that key is the strike (Jump no longer fires on it).
#[test]
fn a_use_binding_conflict_swaps_and_the_swapped_key_strikes() {
    let mut bindings = Bindings::defaults();
    let jump = bindings.binding_for(Action::Jump);
    let was = bindings.binding_for(Action::Use);
    assert_eq!(bindings.rebind(Action::Use, jump), Rebind::Swapped { other: Action::Jump, to: was });
    let mut input = InputState::new();
    input.set_bindings(Arc::new(bindings));
    input.cursor_captured = true;
    press(&mut input, jump);
    assert!(use_strikes(input.to_intent().place_block, true, false), "the key Jump had is the strike now");
}

/// Neither the Hearth nor the strike fires while a text field, chat or a modal has focus: the seat's
/// own modal, a full-screen panel or egui wanting the input (`global`), or any per-seat dialog (a
/// controller seat's cursor always reads as captured, so the cursor flag alone never stops it).
/// With Use on its default, a keyboard key and a side mouse button, both open and strike when
/// nothing holds the input, and neither does when anything does.
#[test]
fn the_hearth_and_the_strike_ignore_use_while_focus_or_a_modal_holds_the_input() {
    let cell = Some((1, 2, 3));
    let panels: [(&str, fn(&mut PlayerSlot, Option<(i32, i32, i32)>)); 5] = [
        ("bounty board", |s, c| s.open_bounty_board = c),
        ("tip jar", |s, c| s.open_tip_jar = c),
        ("repair bench", |s, c| s.open_repair_bench = c),
        ("market hub", |s, c| s.open_market_hub = c),
        ("dispenser", |s, c| s.open_dispenser = c),
    ];
    for (label, binding, rebound) in cases() {
        let (mut input, _) = input_with_use(rebound);
        input.cursor_captured = true;
        press(&mut input, binding);
        let intent = input.to_intent();
        // What each press asks, given what holds the seat's input.
        let both = |slot: &PlayerSlot, seat_modal: bool, global: bool| {
            let held = seat_holds_focus(slot, seat_modal, global);
            (
                use_opens_hearth(intent.place_block, intent.cursor_captured, held, true),
                use_strikes(intent.place_block, intent.cursor_captured, held),
            )
        };
        let slot = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        assert_eq!(both(&slot, false, false), (true, true), "{label}: nothing holds the input");
        assert_eq!(both(&slot, true, false), (false, false), "{label}: the seat's own modal");
        assert_eq!(both(&slot, false, true), (false, false), "{label}: chat, a text field or another window has the focus");
        for (name, set) in panels {
            let mut slot = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
            set(&mut slot, cell);
            assert_eq!(both(&slot, false, false), (false, false), "{label}: {name} is open");
            set(&mut slot, None);
            assert_eq!(both(&slot, false, false), (true, true), "{label}: {name} closed again");
        }
    }
}
