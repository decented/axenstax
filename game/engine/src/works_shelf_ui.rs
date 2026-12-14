//! The Library shelf's window (egui; Spec W §3.7a): the drawings by name, each with a copy to take; a person's own
//! drawings to leave, with what leaving means above the button; and, for a drawing this person may take down, what that
//! means and a second press. One window for a local seat and a joined one: it draws what it is given and says what was
//! pressed.

use crate::window_pad;
use crate::works::library_shelf::{LEAVE_MEANS, TAKE_DOWN_MEANS};
use crate::works_wire::{Line, Shelf};

pub(crate) const TITLE: &str = "Library";
pub(crate) const EMPTY: &str = "No drawings have been left here yet.";
/// Every other word the window draws, for the copy rules.
#[cfg(test)]
pub(crate) const WORDS: [&str; 10] =
    [TITLE, EMPTY, COPY, COPYING, LEAVE, LEAVING, TAKE_DOWN, TAKE_DOWN_NOW, KEEP, NONE_TO_LEAVE];
const COPY: &str = "Take a copy";
#[cfg(not(target_arch = "wasm32"))]
const COPYING: &str = "Taking a copy...";
const LEAVE: &str = "Leave it here";
const LEAVING: &str = "Leaving it...";
const TAKE_DOWN: &str = "Take it down";
const TAKE_DOWN_NOW: &str = "Yes, take it down";
const KEEP: &str = "Keep it here";
/// Shown where the person could leave a drawing and holds none of their own.
pub(crate) const NONE_TO_LEAVE: &str = "To leave a drawing, bring the Master of a building you captured on this computer.";

/// What this seat may do about copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Copies {
    /// No buttons; the window's note says why.
    None,
    /// A button each. `blocked`: why none of them can be pressed now.
    Offered { blocked: Option<&'static str> },
    /// A copy of this drawing is on its way (a joined seat; the browser joins nobody).
    #[cfg(not(target_arch = "wasm32"))]
    Taking([u8; 32]),
}

/// One of the seat's own drawings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Own {
    /// Its bag slot.
    pub slot: usize,
    /// The name on the Plan.
    pub name: String,
    /// Its mark: two drawings with one name are still two.
    pub mark: [u8; 32],
}

pub(crate) struct View<'a> {
    pub shelf: &'a Shelf,
    pub copies: Copies,
    /// The last press's answer.
    pub said: Option<&'a str>,
    /// What this seat could leave (shown only while the shelf takes drawings).
    pub own: &'a [Own],
    /// A drawing is on its way to the shelf.
    pub leaving: bool,
}

/// What the seat did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShelfOutcome {
    InProgress,
    Closed,
    /// Take a copy of the drawing at this row.
    Copy(usize),
    /// Leave the drawing in this bag slot.
    Leave(usize),
    /// Take down the drawing at this row.
    TakeDown(usize),
}

fn said(line: &Line) -> &str {
    line.as_str().unwrap_or_default()
}

/// Draw the window for seat `player_index` in its `viewport` (physical pixels).
pub(crate) fn draw(ctx: &egui::Context, viewport: &crate::screen::ViewportRect, player_index: usize, view: &View<'_>) -> ShelfOutcome {
    let mut outcome = ShelfOutcome::InProgress;
    if crate::works_ui::work_window(ctx, viewport, player_index, TITLE, ("library_shelf_window", "library_shelf_body"), |ui| {
        draw_head(ui, view);
        draw_rows(ui, player_index, view, &mut outcome);
        draw_own(ui, view, &mut outcome);
    }) {
        outcome = ShelfOutcome::Closed;
    }
    outcome
}

fn draw_head(ui: &mut egui::Ui, view: &View<'_>) {
    ui.heading("Drawings for anyone");
    if let Some(line) = view.said {
        ui.colored_label(egui::Color32::from_rgb(230, 200, 120), line);
    }
    if let Some(quiet) = &view.shelf.quiet {
        ui.label(said(quiet));
    }
    if let Copies::Offered { blocked: Some(why) } = view.copies {
        ui.label(why);
    } else if view.copies != Copies::None && view.shelf.quiet.is_none() {
        ui.label(if view.shelf.free { crate::plan_copy::FREE_HERE } else { crate::plan_copy::COSTS_ONE_PAPER });
    }
    ui.separator();
}

fn draw_rows(ui: &mut egui::Ui, player_index: usize, view: &View<'_>, outcome: &mut ShelfOutcome) {
    let rows = view.shelf.rows.as_slice();
    if rows.is_empty() {
        ui.label(EMPTY);
    }
    // The drawing whose "Take it down" waits for its second press, while the window stays open: one left open last time
    // must not offer the second press first.
    let asked_id = egui::Id::new(("library_shelf_take_down", player_index));
    let pass = ui.ctx().cumulative_pass_nr();
    let asked: Option<([u8; 32], u64)> = ui.data(|d| d.get_temp(asked_id)).flatten();
    let asked = asked.filter(|&(_, seen)| seen + 1 >= pass).map(|(design, _)| design);
    ui.data_mut(|d| d.insert_temp(asked_id, asked.map(|design| (design, pass))));
    for (at, row) in rows.iter().enumerate() {
        ui.push_id(row.design, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(row.name.as_str().unwrap_or_default());
                if let Some(after) = row.after.as_ref().and_then(|a| a.as_str().ok()) {
                    ui.weak(format!("drawn after {after}"));
                }
            });
            ui.horizontal_wrapped(|ui| {
                match view.copies {
                    Copies::None => {}
                    #[cfg(not(target_arch = "wasm32"))]
                    Copies::Taking(design) => {
                        let words = if design == row.design { COPYING } else { COPY };
                        window_pad::button(ui, ("copy", row.design), view.shelf.free, false, egui::Button::new(words));
                    }
                    Copies::Offered { blocked } => {
                        if window_pad::button(ui, ("copy", row.design), view.shelf.free, blocked.is_none(), egui::Button::new(COPY)) {
                            *outcome = ShelfOutcome::Copy(at);
                        }
                    }
                }
                if row.yours
                    && asked != Some(row.design)
                    && window_pad::button(ui, ("take down", row.design), (), true, egui::Button::new(TAKE_DOWN))
                {
                    ui.data_mut(|d| d.insert_temp(asked_id, Some((row.design, pass))));
                }
            });
            if row.yours && asked == Some(row.design) {
                ui.label(TAKE_DOWN_MEANS);
                ui.horizontal_wrapped(|ui| {
                    let now = window_pad::button(ui, ("take down now", row.design), (), true, egui::Button::new(TAKE_DOWN_NOW));
                    if now {
                        *outcome = ShelfOutcome::TakeDown(at);
                    }
                    if window_pad::button(ui, ("keep", row.design), (), true, egui::Button::new(KEEP)) || now {
                        ui.data_mut(|d| d.insert_temp(asked_id, None::<([u8; 32], u64)>));
                    }
                });
            }
        });
        ui.add_space(4.0);
    }
}

fn draw_own(ui: &mut egui::Ui, view: &View<'_>, outcome: &mut ShelfOutcome) {
    ui.separator();
    ui.label(said(&view.shelf.room));
    if let Some(note) = &view.shelf.note {
        ui.label(said(note));
    }
    if !view.shelf.may_leave {
        return;
    }
    ui.strong("Leave a drawing");
    if view.own.is_empty() {
        ui.label(NONE_TO_LEAVE);
        return;
    }
    ui.label(LEAVE_MEANS);
    for own in view.own {
        ui.push_id(own.slot, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(&own.name);
                let words = if view.leaving { LEAVING } else { LEAVE };
                if window_pad::button(ui, ("leave", own.slot, own.mark), &own.name, !view.leaving, egui::Button::new(words)) {
                    *outcome = ShelfOutcome::Leave(own.slot);
                }
            });
        });
    }
}

#[cfg(test)]
#[path = "works_shelf_ui_tests.rs"]
mod tests;
