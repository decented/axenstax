//! Tier 3 S12a (J3b-2) — the two windows of the Gate, drawn with egui; the rules are `gate_travel`'s and
//! `gates`', the state `gate_travel_game`'s.
//!
//! **The Travelling screen** (D9, R-J3b1-4): in the lobby while a crossing stands. Under way it says where the
//! line goes and offers Cancel; closed (refused, unanswered, cancelled) it says "The line closed. Your world is
//! saved.", then why when something said why (the far host's "There's no line from them to you.", a host who
//! did not answer, ...), and offers Go back (the world left, reopened locally, D8) and Close (the Transit goes).
//!
//! **The arch window** (D13): Use on a Gate Arch in the player's own world, from the host's seat. It shows the
//! line's lamp (green, or the dark or red line that says why) and the line's far end by the host's own pet
//! name, lists the host's Kin and Kith contacts under "Set a line", and offers "Clear the line". Pet names are
//! drawn only here, on the host's own machine, from its own book (D5). A visitor's Use opens nothing (the
//! arch is a plain block to them). Tier 3 S13: it also lists the world's letters (Tear up) and offers a
//! letter to each player here who is not the host's contact (with the household's `TravelBeyondContacts`).
#![cfg(not(target_arch = "wasm32"))]

use crate::window_pad;

/// The Travelling screen's title while a crossing is under way.
pub const TRAVELLING: &str = "Travelling…";
/// Under way: where the line goes (`{}` is the far host's pet name here).
pub const RIDING_TO: &str = "Riding the line to {}.";
pub const CANCEL: &str = "Cancel";
/// D9 — reopen the world left, locally.
pub const GO_BACK: &str = "Go back";
/// Close the closed screen and stay in the world list (the Transit goes).
pub const CLOSE: &str = "Close";

/// The arch window's title.
pub const ARCH_TITLE: &str = "Gate Arch";
/// D13 — the host's Kin and Kith contacts, one button each.
pub const SET_A_LINE: &str = "Set a line";
pub const CLEAR_THE_LINE: &str = "Clear the line";
/// The arch has no line.
pub const NO_LINE_SET: &str = "No line runs from this arch yet.";
/// The line's far end (`{}` is the pet name).
pub const LINE_TO: &str = "The line runs to {}.";
/// A green lamp (D10: eligible to attempt, never a promise the far host answers).
pub const LAMP_GREEN: &str = "The lamp is lit. Ride a cart through to travel.";
/// Nobody in the book the line could run to.
pub const NO_CONTACTS: &str = "Add a Kin or Kith contact first.";

/// A press on the Travelling screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TravelPress {
    Cancel,
    GoBack,
    Close,
}

/// Draw the Travelling screen for `crossing` (centred, over the lobby). Returns what was pressed.
///
/// S12d — `go_back`: the crossing left a world of this player's own (a host riding out). A joiner's crossing
/// did not, so its closed screen says [`crate::gate_travel::LINE_CLOSED_JOINED`] and offers Close only.
pub fn draw_travelling(ctx: &egui::Context, crossing: &crate::gate_travel::Crossing, go_back: bool) -> Option<TravelPress> {
    use crate::gate_travel::{Crossing, LINE_CLOSED, LINE_CLOSED_JOINED};
    let mut press = None;
    egui::Window::new(TRAVELLING)
        .id(egui::Id::new("gate_travelling"))
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_min_width(280.0);
            match crossing {
                Crossing::Underway { to, .. } => {
                    ui.heading(TRAVELLING);
                    ui.label(RIDING_TO.replace("{}", to));
                    ui.add_space(8.0);
                    if ui.button(CANCEL).clicked() {
                        press = Some(TravelPress::Cancel);
                    }
                }
                Crossing::Closed { why } => {
                    ui.heading(if go_back { LINE_CLOSED } else { LINE_CLOSED_JOINED });
                    if let Some(why) = why {
                        ui.label(why.as_str());
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if go_back && ui.button(GO_BACK).clicked() {
                            press = Some(TravelPress::GoBack);
                        }
                        if ui.button(CLOSE).clicked() {
                            press = Some(TravelPress::Close);
                        }
                    });
                }
            }
        });
    press
}

/// A press on the "Ride on to <name>?" prompt (fix round 2, R1-M3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarRidePress {
    RideOn,
    Stay,
}

/// The line under the prompt's buttons when seat 0 has a controller.
pub const FAR_RIDE_PAD_HINT: &str = "A to ride on · B to stay";

/// The final security review, L5: the prompt's answer from seat 0's controller, `(A pressed, B pressed)` this
/// frame (`None`: no controller): A rides on, B stays (B wins when both are pressed), and only once `armed`.
pub fn far_ride_pad_press(pad: Option<(bool, bool)>, armed: bool) -> Option<FarRidePress> {
    match pad? {
        _ if !armed => None,
        (_, true) => Some(FarRidePress::Stay),
        (true, false) => Some(FarRidePress::RideOn),
        (false, false) => None,
    }
}

/// Draw the "Ride on to <name>?" prompt (`line`, [`crate::gate_travel::ride_on_line`]) a joined client shows when
/// the far host says it rode an arch whose line runs to one of its own contacts. The buttons take a press only
/// when `interactable` (the cursor is free) and `armed` (the prompt has been up a moment). With `pad` (seat 0 has
/// a controller) the line under them says which buttons answer ([`far_ride_pad_press`]).
pub fn draw_far_ride(ctx: &egui::Context, line: &str, interactable: bool, armed: bool, pad: bool) -> Option<FarRidePress> {
    use crate::gate_travel::{FAR_RIDE_TITLE, RIDE_ON, STAY};
    let mut press = None;
    egui::Window::new(FAR_RIDE_TITLE)
        .id(egui::Id::new("gate_far_ride"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .interactable(interactable)
        .show(ctx, |ui| {
            ui.set_min_width(260.0);
            ui.label(line);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(armed, egui::Button::new(RIDE_ON)).clicked() {
                    press = Some(FarRidePress::RideOn);
                }
                if ui.add_enabled(armed, egui::Button::new(STAY)).clicked() {
                    press = Some(FarRidePress::Stay);
                }
            });
            if pad {
                ui.add_space(4.0);
                ui.weak(FAR_RIDE_PAD_HINT);
            }
        });
    press
}

/// What the arch window shows, read when it opened and after each change (the lamp reads the household files
/// and the book: never every frame).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchView {
    /// The lamp: `None` green, else the dark or red line (D4, D10, D11, D1, D2, D9); no line set: `None` too.
    pub lamp_line: Option<&'static str>,
    /// The line's far end by pet name (or a short npub), `None` when no line runs.
    pub line_to: Option<String>,
    /// The host's Kin and Kith contacts a line may run to: (persona, pet name). Tier 3 S13: and this world's
    /// letter holders, by the name the letter was written to.
    pub contacts: Vec<([u8; 32], String)>,
    /// Tier 3 S13 — this world's open letters: (persona, "name: N days left").
    pub letters: Vec<([u8; 32], String)>,
    /// Tier 3 S13 — players here now who are not the host's contacts and hold no letter: (persona, name).
    pub write_to: Vec<([u8; 32], String)>,
    /// Tier 3 S13 — the host may not write letters (no `TravelBeyondContacts` grant). Tearing up stays open.
    pub letters_off: bool,
    /// Rail polish — when the arch is not laid out (so it carries no line): what its layout needs, each part
    /// ticked or crossed (`gate_checklist::layout_checks`), then whether a contact is chosen. Empty when the
    /// layout is right.
    pub checks: Vec<crate::gate_checklist::Check>,
}

/// A press in the arch window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchPress {
    Set([u8; 32]),
    Clear,
    Done,
    /// Tier 3 S13 — write (or renew) a letter to this persona.
    WriteLetter([u8; 32]),
    /// Tier 3 S13 — tear up this persona's letter.
    TearUp([u8; 32]),
}

/// Draw the arch window for `view` in the seat's `viewport`. Returns what was pressed. The lists scroll inside the seat,
/// so Done stays in reach however many contacts and letters there are.
pub fn draw_arch_window(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    view: &ArchView,
) -> Option<ArchPress> {
    // The body sets a press and so does the line under it.
    let press = std::cell::Cell::new(None);
    let foot = |ui: &mut egui::Ui| {
        if let Some(to) = &view.line_to
            && window_pad::button(ui, "clear", to, true, egui::Button::new(CLEAR_THE_LINE))
        {
            press.set(Some(ArchPress::Clear));
        }
    };
    let closed = crate::works_ui::work_window_with(ctx, viewport, player_index, ARCH_TITLE, ("gate_arch_window", "gate_arch_body"), foot, |ui| {
        ui.set_min_width(280.0_f32.min(ui.available_width()));
        match &view.line_to {
            Some(to) => {
                ui.label(LINE_TO.replace("{}", to));
                ui.label(view.lamp_line.unwrap_or(LAMP_GREEN));
            }
            None => {
                ui.label(NO_LINE_SET);
            }
        }
        draw_checks(ui, &view.checks);
        ui.separator();
        ui.label(SET_A_LINE);
        if view.contacts.is_empty() {
            ui.label(NO_CONTACTS);
        }
        for (persona, name) in &view.contacts {
            if window_pad::button(ui, ("set", persona), name, true, egui::Button::new(name.as_str())) {
                press.set(Some(ArchPress::Set(*persona)));
            }
        }
        ui.separator();
        // Tier 3 S13 — letters.
        ui.label(egui::RichText::new(crate::letters::LETTERS).strong());
        ui.label(egui::RichText::new(crate::letters::LETTERS_ABOUT).small());
        if view.letters.is_empty() {
            ui.label(crate::letters::NO_LETTERS);
        }
        for (persona, row) in &view.letters {
            ui.horizontal(|ui| {
                ui.label(row.as_str());
                if window_pad::button(ui, ("tear up", persona), (), true, egui::Button::new(crate::letters::TEAR_UP).small()) {
                    press.set(Some(ArchPress::TearUp(*persona)));
                }
            });
        }
        if view.letters_off {
            if !view.write_to.is_empty() {
                ui.label(egui::RichText::new(crate::letters::LETTERS_OFF).small());
            }
        } else {
            for (persona, name) in &view.write_to {
                let words = crate::letters::WRITE_A_LETTER.replace("{}", name);
                if window_pad::button(ui, ("write", persona), name, true, egui::Button::new(words)) {
                    press.set(Some(ArchPress::WriteLetter(*persona)));
                }
            }
        }
    });
    if closed { Some(ArchPress::Done) } else { press.get() }
}

/// Rail polish — the arch window's checklist: a heading, then one line a part, ticked or crossed.
fn draw_checks(ui: &mut egui::Ui, checks: &[crate::gate_checklist::Check]) {
    if checks.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(crate::gate_checklist::NEEDS).strong());
    for check in checks {
        let (mark, colour) = if check.ok {
            ("\u{2713}", egui::Color32::from_rgb(110, 200, 120))
        } else {
            ("\u{2717}", egui::Color32::from_rgb(230, 120, 110))
        };
        ui.horizontal(|ui| {
            ui.colored_label(colour, mark);
            ui.label(check.need.label());
        });
    }
}
