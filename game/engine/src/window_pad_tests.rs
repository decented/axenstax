//! The focus rules, with no window drawn: which button the D-pad frames and what a press of A may do.

use super::*;

const DOWN: PadInput = PadInput { step: 1, turn: 0, press: false, scroll: 0.0, tab: 0, pan: [0.0; 2], long_list: false };
const UP: PadInput = PadInput { step: -1, ..DOWN };
const RIGHT: PadInput = PadInput { step: 0, turn: 1, ..DOWN };
const A: PadInput = PadInput { step: 0, press: true, ..DOWN };
const IDLE: PadInput = PadInput { step: 0, ..DOWN };

/// A button to draw: what it does, its terms, and whether it can act and is in sight.
#[derive(Clone, Copy)]
struct B(&'static str, &'static str, bool, bool);

fn can(name: &'static str) -> B {
    B(name, "", true, true)
}

#[derive(Default)]
struct Win(Focus);

impl Win {
    /// One frame of `buttons`: what was pressed, what is framed, and whether it was brought into sight.
    fn frame(&mut self, input: PadInput, buttons: &[B]) -> (Option<&'static str>, Option<&'static str>, bool) {
        let mut frame = std::mem::take(&mut self.0).begin(input);
        let (mut pressed, mut framed, mut reveal) = (None, None, false);
        for &B(name, terms, enabled, seen) in buttons {
            let drawn = frame.row(Id::new(name), Id::new(terms), enabled, seen, name.starts_with("pick"));
            if drawn.pressed {
                assert_eq!(pressed, None, "one press, one button");
                pressed = Some(name);
            }
            if drawn.framed {
                framed = Some(name);
            }
            reveal |= drawn.reveal;
        }
        self.0 = frame.end();
        (pressed, framed, reveal)
    }

    fn pressed(&mut self, buttons: &[B]) -> Option<&'static str> {
        self.frame(A, buttons).0
    }

    fn framed(&mut self, input: PadInput, buttons: &[B]) -> Option<&'static str> {
        self.frame(input, buttons).1
    }
}

#[test]
fn a_press_does_nothing_until_the_dpad_frames_a_button() {
    let mut w = Win::default();
    let list = [can("one"), can("two"), can("done")];
    for _ in 0..3 {
        assert_eq!(w.frame(A, &list), (None, None, false), "the press that opened the window, and the ones after it");
    }
    assert_eq!(w.framed(DOWN, &list), Some("one"));
    assert_eq!(w.pressed(&list), Some("one"));
    // A fresh window reads nothing in its first frame, whatever is pressed.
    assert_eq!(Win::default().frame(DOWN, &list), (None, None, false));
}

#[test]
fn the_dpad_goes_along_the_buttons_and_stops_at_the_ends() {
    let mut w = Win::default();
    let list = [can("one"), B("shut", "", false, true), can("done")];
    w.frame(IDLE, &list);
    assert_eq!(w.framed(UP, &list), Some("done"), "up goes straight to Done");
    assert_eq!(w.framed(DOWN, &list), Some("done"));
    assert_eq!(w.framed(UP, &list), Some("shut"), "a button that cannot act can still be read");
    assert_eq!(w.pressed(&list), None, "and A does nothing on it");
    assert_eq!(w.framed(UP, &list), Some("one"));
    assert_eq!(w.framed(UP, &list), Some("one"));
    assert_eq!(w.framed(RIGHT, &list), Some("shut"), "left and right go along a line of buttons");
}

#[test]
fn the_first_step_starts_from_what_is_in_sight() {
    let list = [B("one", "", true, false), can("two"), can("done")];
    let mut w = Win::default();
    w.frame(IDLE, &list);
    assert_eq!(w.framed(DOWN, &list), Some("two"));
    // Only Done in sight: it always is, so the list starts at its top.
    let list = [B("one", "", true, false), B("two", "", true, false), can("done")];
    let mut w = Win::default();
    w.frame(IDLE, &list);
    assert_eq!(w.frame(DOWN, &list), (None, Some("one"), true));
}

#[test]
fn a_button_keeps_the_frame_wherever_it_moves() {
    let mut w = Win::default();
    let list = [can("one"), can("two"), can("done")];
    w.frame(IDLE, &list);
    w.frame(DOWN, &list);
    w.frame(DOWN, &list);
    let moved = [can("new"), can("two"), can("one"), can("done")];
    assert_eq!(w.frame(A, &moved), (Some("two"), Some("two"), false), "the press is for the button shown framed, in its new place");
    assert_eq!(w.framed(DOWN, &moved), Some("one"));
}

#[test]
fn a_press_never_lands_on_what_took_a_buttons_place() {
    let mut w = Win::default();
    let list = [can("copy"), can("take it down"), can("done")];
    let asked = [can("copy"), can("yes, take it down"), can("keep"), can("done")];
    w.frame(IDLE, &list);
    w.frame(DOWN, &list);
    w.frame(DOWN, &list);
    assert_eq!(w.pressed(&list), Some("take it down"));
    // Gone in the very frame of a press, and gone before one.
    assert_eq!(w.frame(A, &asked), (None, None, false));
    assert_eq!(w.frame(A, &asked), (None, None, false), "however often A is pressed");
    assert_eq!(w.framed(DOWN, &asked), Some("yes, take it down"), "the D-pad goes on from the same place");
    assert_eq!(w.pressed(&asked), Some("yes, take it down"));
    // Up from a button that went is the one before it.
    let mut w = Win::default();
    w.frame(IDLE, &list);
    w.frame(DOWN, &list);
    w.frame(DOWN, &list);
    w.frame(IDLE, &asked);
    assert_eq!(w.framed(UP, &asked), Some("copy"));
    // A list that emptied under the frame leaves only Done.
    let mut w = Win::default();
    w.frame(IDLE, &list);
    w.frame(DOWN, &list);
    w.frame(DOWN, &list);
    w.frame(IDLE, &[can("done")]);
    assert_eq!(w.pressed(&[can("done")]), None);
    assert_eq!(w.framed(DOWN, &[can("done")]), Some("done"));
}

#[test]
fn a_press_is_for_the_terms_that_were_shown() {
    let mut w = Win::default();
    let free = [B("copy", "free", true, true), can("done")];
    let paid = [B("copy", "1 paper", true, true), can("done")];
    w.frame(IDLE, &free);
    w.frame(DOWN, &free);
    assert_eq!(w.frame(A, &paid), (None, Some("copy"), false), "the price changed under the press");
    assert_eq!(w.pressed(&paid), Some("copy"), "and the next one saw it");
    // A button that could not act when it was shown, or cannot now.
    let shut = [B("copy", "1 paper", false, true), can("done")];
    assert_eq!(w.pressed(&shut), None);
    assert_eq!(w.pressed(&paid), None);
    assert_eq!(w.pressed(&paid), Some("copy"));
}

#[test]
fn a_press_and_a_move_in_one_frame_is_only_the_move() {
    let mut w = Win::default();
    let list = [can("one"), can("two"), can("done")];
    w.frame(IDLE, &list);
    w.frame(DOWN, &list);
    assert_eq!(w.frame(PadInput { press: true, ..DOWN }, &list), (None, Some("two"), false));
}

#[test]
fn a_framed_button_out_of_sight_is_only_brought_into_sight() {
    let mut w = Win::default();
    let seen = [can("one"), can("two"), can("done")];
    let off = [B("one", "", true, false), can("two"), can("done")];
    w.frame(IDLE, &seen);
    w.frame(DOWN, &seen);
    // The right stick took it away: reading is not interrupted.
    let stick = PadInput { scroll: -9.0, ..IDLE };
    assert_eq!(w.frame(stick, &off), (None, Some("one"), false));
    assert_eq!(w.frame(IDLE, &off), (None, Some("one"), false));
    assert_eq!(w.frame(A, &off), (None, Some("one"), true), "A brings it back and does nothing else");
    assert_eq!(w.frame(A, &seen), (None, Some("one"), false), "it was not in sight when this was pressed");
    assert_eq!(w.pressed(&seen), Some("one"));
}

#[test]
fn rows_that_push_the_framed_button_away_bring_it_back() {
    let mut w = Win::default();
    w.frame(IDLE, &[can("one"), can("done")]);
    w.frame(DOWN, &[can("one"), can("done")]);
    let pushed = [can("new"), B("one", "", true, false), can("done")];
    assert_eq!(w.frame(IDLE, &pushed), (None, Some("one"), false));
    assert_eq!(w.frame(IDLE, &pushed), (None, Some("one"), true));
}

#[test]
fn left_and_right_change_a_picker_and_up_and_down_leave_it() {
    let mut frame = {
        let mut w = Win::default();
        let list = [can("pick a person"), can("give thanks"), can("done")];
        w.frame(IDLE, &list);
        w.frame(DOWN, &list);
        assert_eq!(w.framed(RIGHT, &list), Some("pick a person"), "right stays on it");
        assert_eq!(w.framed(DOWN, &list), Some("give thanks"));
        assert_eq!(w.framed(UP, &list), Some("pick a person"));
        std::mem::take(&mut w.0).begin(RIGHT)
    };
    let drawn = frame.row(Id::new("pick a person"), Id::new(""), true, true, true);
    assert_eq!((drawn.turn, drawn.pressed), (1, false));
    assert_eq!(frame.row(Id::new("give thanks"), Id::new(""), true, true, false).turn, 0);
}

#[test]
fn two_buttons_with_one_name_are_two_buttons() {
    let mut w = Win::default();
    let list = [can("hang"), can("hang"), can("done")];
    w.frame(IDLE, &list);
    w.frame(DOWN, &list);
    w.frame(DOWN, &list);
    w.frame(DOWN, &list);
    assert_eq!(w.framed(IDLE, &list), Some("done"), "three steps reach the third");
}

#[test]
fn a_pads_buttons_are_read_as_steps_and_presses() {
    let mut pad = crate::gamepad::GamepadState::new_connected();
    assert_eq!(PadInput::from_gamepad(&pad, 0.016), PadInput::default());
    (pad.dpad_down, pad.dpad_left, pad.a_pressed) = (true, true, true);
    assert_eq!(PadInput::from_gamepad(&pad, 0.016), PadInput { step: 1, turn: -1, press: true, ..IDLE });
    pad.b_pressed = true;
    assert!(!PadInput::from_gamepad(&pad, 0.016).press, "B closes the window: A with it does nothing");
    pad.right_y = 1.0;
    assert!(PadInput::from_gamepad(&pad, 0.5).scroll > 100.0, "stick up shows what is above");
}

/// A list of hundreds: left and right go ten rows, and after the stick the D-pad goes on from what is in sight.
#[test]
fn a_long_list_goes_ten_rows_at_a_time_and_on_from_where_it_was_scrolled_to() {
    const NAMES: [&str; 30] = [
        "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20",
        "21", "22", "23", "24", "25", "26", "27", "28", "29",
    ];
    let rows = |sight: std::ops::Range<usize>| -> Vec<B> {
        NAMES.iter().enumerate().map(|(i, name)| B(name, "", true, sight.contains(&i))).collect()
    };
    let mut win = Win::default();
    win.frame(IDLE, &rows(0..8));
    assert_eq!(win.frame(DOWN.for_long_list(), &rows(0..8)).1, Some("0"));
    assert_eq!(win.frame(RIGHT.for_long_list(), &rows(0..8)), (None, Some("10"), true));
    assert_eq!(win.frame(PadInput { turn: -1, ..RIGHT }.for_long_list(), &rows(3..11)).1, Some("0"));
    let stick = PadInput { scroll: -5.0, ..IDLE };
    assert_eq!(win.frame(stick.for_long_list(), &rows(12..20)).1, None, "the frame is let go of");
    assert_eq!(win.frame(A.for_long_list(), &rows(12..20)), (None, None, false), "so A does nothing");
    assert_eq!(win.frame(DOWN.for_long_list(), &rows(12..20)).1, Some("12"));
    // In a short window the stick reads on and the frame stays.
    assert_eq!(win.frame(stick, &rows(0..8)).1, Some("12"));
}
