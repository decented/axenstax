//! Tier 3 S1 — the Hearth window (spec §11.4).
//!
//! Using a Hearth that a standing Place names opens a window about that place: its stage, the
//! five materials each as Short, Turning (one of four steps in words, never a bar or a number)
//! or Plentiful, "This place has gone quiet." only when the body says so (§4.6), what the place
//! is short of (§4.7) and the roll of its people (§7.4). Welcome for a member, with the present
//! guests, is S2's: its place in the window is the guests section.
//!
//! Pure render: it changes nothing. The body is `places::standing::view_body`'s, built by the
//! authority and sent for a joiner (packet 82) and built in place for a local seat, so the
//! window cannot tell which it was given. Opening runs through the existing `Action::Use`, and
//! the one gesture hint reads `Bindings::hint(Action::Use)`: no key or button is named here.

use crate::hearth_wire::{HearthViewBody, STATE_PLENTIFUL, STATE_TURNING};
use crate::keybindings::{Action, Bindings};
use crate::places::hearth::{TOAST_BELONGS, TOAST_GUEST, TOAST_NOT_YET};

/// What the player did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HearthUiOutcome {
    InProgress,
    Closed,
}

/// The window's title for a place at `stage` (0 Wild to 4 Town).
pub fn title(stage: u8) -> String {
    format!("Hearth: {}", stage_name(stage))
}

/// A stage in words.
pub const fn stage_name(stage: u8) -> &'static str {
    match stage {
        0 => "Wild",
        1 => "Camp",
        2 => "Hamlet",
        3 => "Village",
        _ => "Town",
    }
}

/// The five materials, in the body's order.
pub const MATERIAL_NAMES: [&str; 5] = ["Food", "Wood", "Stone", "Iron", "Air"];

/// A Turning material's step in words (T §11.4); never a bar or a number.
pub const fn step_words(step: u8) -> &'static str {
    match step {
        0 => "just begun",
        1 => "under way",
        2 => "well on",
        _ => "nearly there",
    }
}

/// A material's state as the window says it.
pub fn material_words(state: u8, step: u8) -> &'static str {
    match state {
        STATE_PLENTIFUL => "Plentiful",
        STATE_TURNING => step_words(step),
        _ => "Short",
    }
}

/// What a numbered ask is shown as (T §4.7); an id with no row shows nothing.
pub const fn ask_words(id: u8) -> Option<&'static str> {
    Some(match id {
        1 => "Somewhere green",
        2 => "Open ground",
        3 => "Fill the shelf",
        4 => "More kinds of crop",
        5 => "A kitchen",
        6 => "Animals",
        7 => "A feast",
        8 => "A working sawmill",
        9 => "A grove for the mill",
        10 => "A working stone mill",
        11 => "A working bloomery",
        12 => "Working gas works",
        _ => return None,
    })
}

pub const QUIET_LINE: &str = "This place has gone quiet.";
pub const SHORT_OF_HEADING: &str = "This place is short of";
pub const ROLL_HEADING: &str = "People of this place";
pub const OTHERS_LINE: &str = "and others";
pub const GUESTS_HEADING: &str = "Guests here";

/// Does this Use press open the Hearth window? Only a press that reached play (the cursor is
/// captured, so no chat line, text field or panel holds the keyboard or pointer) and no modal
/// being up, on a Hearth that a standing Place names. Which key or button the press was is the
/// binding table's business (`keybindings::Bindings`, `InputState`): Use is Use whatever it is
/// bound to, and this asks nothing of the binding itself.
pub const fn use_opens_hearth(use_pressed: bool, cursor_captured: bool, modal_open: bool, a_standing_place_names_it: bool) -> bool {
    use_pressed && cursor_captured && !modal_open && a_standing_place_names_it
}

/// The one hint that names the gesture: it reads the Use binding, whatever it is bound to.
pub fn use_hint(bindings: &Bindings) -> String {
    format!("Open this again with {} on the Hearth.", bindings.hint(Action::Use))
}

/// The line a refused Hearth break shows a joined client (T §3.1): the client picks it from what
/// it knows of the place, its stage and `you_are_member`, from the open view or the last one it
/// was shown for that place. A place of Hamlet or above says it belongs to the place now; a
/// member of a young place is told to wait; anyone else, and a client that knows nothing, is
/// told only people of the place can change that.
pub fn break_refused_line(known: Option<crate::hearth_wire::Known>) -> &'static str {
    match known {
        Some(k) if k.stage >= 2 => TOAST_BELONGS,
        Some(k) if k.you_are_member => TOAST_NOT_YET,
        _ => TOAST_GUEST,
    }
}

/// Draw the window for `body`. `Closed` on Done or the window's close button.
pub fn draw_hearth_ui(ctx: &egui::Context, player_index: usize, body: &HearthViewBody, bindings: &Bindings) -> HearthUiOutcome {
    let mut outcome = HearthUiOutcome::InProgress;
    let mut window_open = true;

    egui::Window::new(title(body.stage))
        .id(egui::Id::new(("hearth_window", player_index)))
        .open(&mut window_open)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, -40.0))
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            if body.quiet_line {
                ui.label(egui::RichText::new(QUIET_LINE).italics());
                ui.add_space(4.0);
            }
            egui::Grid::new(("hearth_materials", player_index)).num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
                for (name, &(state, step)) in MATERIAL_NAMES.iter().zip(body.materials.iter()) {
                    ui.label(*name);
                    ui.label(material_words(state, step));
                    ui.end_row();
                }
            });

            let asks: Vec<&str> = body.asks.iter().filter_map(|&id| ask_words(id)).collect();
            if !asks.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(SHORT_OF_HEADING).strong());
                for ask in asks {
                    ui.label(ask);
                }
            }

            ui.add_space(8.0);
            ui.label(egui::RichText::new(ROLL_HEADING).strong());
            for name in body.member_names() {
                ui.label(name);
            }
            if body.more_members {
                ui.label(egui::RichText::new(OTHERS_LINE).weak());
            }

            // S2: each guest gets a Welcome button here for a member (`body.may_welcome`). S1's
            // list is always empty, so nothing shows.
            let guests = body.guest_rows();
            if !guests.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(GUESTS_HEADING).strong());
                for (_token, name) in guests {
                    ui.label(name);
                }
            }

            ui.add_space(8.0);
            ui.label(egui::RichText::new(use_hint(bindings)).size(12.0).italics().weak());
            ui.add_space(4.0);
            if ui.button("Done").clicked() {
                outcome = HearthUiOutcome::Closed;
            }
        });

    if !window_open {
        return HearthUiOutcome::Closed;
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_wire::BoundedList;
    use crate::hearth_wire::{Known, Name, STATE_SHORT};

    fn body(stage: u8) -> HearthViewBody {
        HearthViewBody {
            stage,
            alive: true,
            quiet_line: true,
            materials: [(STATE_PLENTIFUL, 0), (STATE_TURNING, 3), (STATE_SHORT, 0), (STATE_SHORT, 0), (STATE_SHORT, 0)],
            asks: [4, 5, 0],
            free: 0,
            members: BoundedList::new(vec![Name::new("Ada").unwrap()]).unwrap(),
            more_members: true,
            guests: BoundedList::new(vec![]).unwrap(),
            you_are_member: true,
            may_welcome: false,
        }
    }

    #[test]
    fn an_untouched_window_draws_and_asks_for_nothing() {
        let ctx = egui::Context::default();
        let bindings = Bindings::defaults();
        let mut out = HearthUiOutcome::Closed;
        let _ = ctx.run(egui::RawInput::default(), |ctx| out = draw_hearth_ui(ctx, 0, &body(1), &bindings));
        assert_eq!(out, HearthUiOutcome::InProgress);
    }

    #[test]
    fn the_words_are_steps_not_numbers_and_every_ask_has_a_row() {
        assert_eq!(material_words(STATE_SHORT, 0), "Short");
        assert_eq!(material_words(STATE_PLENTIFUL, 3), "Plentiful");
        let steps: Vec<&str> = (0..4).map(|s| material_words(STATE_TURNING, s)).collect();
        assert_eq!(steps, ["just begun", "under way", "well on", "nearly there"]);
        for id in 1..=12 {
            assert!(ask_words(id).is_some_and(|w| !w.is_empty()), "ask {id}");
        }
        assert_eq!((ask_words(0), ask_words(13)), (None, None));
        for stage in 0..=4 {
            assert!(title(stage).starts_with("Hearth: "));
        }
    }

    #[test]
    fn a_refused_break_picks_its_line_from_what_the_client_knows() {
        let known = |stage, you_are_member| Some(Known { stage, you_are_member });
        assert_eq!(break_refused_line(None), "Only people of this place can change that.", "nothing known");
        assert_eq!(break_refused_line(known(1, false)), "Only people of this place can change that.", "a guest");
        assert_eq!(break_refused_line(known(1, true)), "Not yet. New people of a place wait three days.", "a member");
        assert_eq!(break_refused_line(known(2, true)), "This hearth belongs to the place now.", "a Hamlet");
        assert_eq!(break_refused_line(known(4, false)), "This hearth belongs to the place now.", "a Town, for anyone");
    }
}
