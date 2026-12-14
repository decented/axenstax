//! Tier 3 S9-8 — the Work Plaque window (egui): the Work's name and finished day, the thanks page first when the
//! viewer has thanks waiting (each with "Hang a ribbon"), the deed lines, the viewer's thanks offer (one person, one
//! part: no free text), a garland for a visitor, and the garlands drawn (never a number).

use crate::works::plaque::WorkBody;
use crate::works::state::WorkKey;
use crate::window_pad;

const TITLE: &str = "Work Plaque";
/// A raised Library's plaque opens its shelf.
pub(crate) const LOOK_AT_THE_SHELF: &str = "Look at the drawings";

/// What the seat did in the window this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaqueOutcome {
    InProgress,
    Closed,
    Thank { to: WorkKey, part: u8 },
    Hang(WorkKey),
    Garland,
    /// Look at the Library's shelf.
    Shelf,
}

fn pick_id(player_index: usize, what: &'static str) -> egui::Id {
    egui::Id::new(("work_plaque_pick", what, player_index))
}

/// Draw the window for seat `player_index` in its `viewport` (physical pixels).
pub fn draw_plaque_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    body: &WorkBody,
    note: Option<&'static str>,
    guide: Option<&crate::works_ui::guide::Guide>,
) -> PlaqueOutcome {
    let mut outcome = PlaqueOutcome::InProgress;
    if crate::works_ui::work_window(ctx, viewport, player_index, TITLE, ("work_plaque_window", "work_plaque_body"), |ui| {
        draw_body(ui, player_index, body, note, guide, &mut outcome);
    }) {
        outcome = PlaqueOutcome::Closed;
    }
    outcome
}

fn draw_body(
    ui: &mut egui::Ui,
    player_index: usize,
    body: &WorkBody,
    note: Option<&'static str>,
    guide: Option<&crate::works_ui::guide::Guide>,
    outcome: &mut PlaqueOutcome,
) {
    ui.heading(&body.name);
    if let Some(day) = body.finished_day {
        ui.label(format!("Raised on day {day}. {}", body.size_line));
    }
    if let Some(note) = note {
        ui.colored_label(egui::Color32::from_rgb(230, 200, 120), note);
    }
    // The thanks page first.
    if !body.thanks.is_empty() {
        ui.separator();
        ui.strong("Someone left you thanks");
        for t in &body.thanks {
            ui.horizontal_wrapped(|ui| {
                ui.label(&t.text);
                if t.hung {
                    ui.weak("Its ribbon is hung.");
                } else {
                    let (button, hang) = window_pad::add(ui, ("hang", &t.from, &t.text), (), true, egui::Button::new("Hang a ribbon"));
                    button.on_hover_text("Your next Use hangs it in an empty space.");
                    if hang {
                        *outcome = PlaqueOutcome::Hang(t.from.clone());
                    }
                }
            });
        }
    }
    if let Some(guide) = guide {
        guide.draw(ui);
        if matches!(guide, crate::works_ui::guide::Guide::Shelf { .. })
            && window_pad::button(ui, "shelf", (), true, egui::Button::new(LOOK_AT_THE_SHELF))
        {
            *outcome = PlaqueOutcome::Shelf;
        }
    } else {
        ui.separator();
    }
    for line in &body.lines {
        ui.label(line);
    }
    if body.garlands > 0 {
        ui.label(format!("Garlands: {}", "* ".repeat(body.garlands).trim_end()));
    }
    if let Some(offer) = &body.offer
        && !offer.to.is_empty()
        && !offer.parts.is_empty()
    {
        ui.separator();
        ui.strong("Leave your thanks (once, and it stays)");
        let to_id = pick_id(player_index, "to");
        let part_id = pick_id(player_index, "part");
        let mut to: usize = ui.data(|d| d.get_temp(to_id)).unwrap_or(0).min(offer.to.len() - 1);
        let mut part: usize = ui.data(|d| d.get_temp(part_id)).unwrap_or(0).min(offer.parts.len() - 1);
        let people = egui::ComboBox::from_id_salt(("work_plaque_to", player_index))
            .selected_text(offer.to[to].1.as_str())
            .show_ui(ui, |ui| {
                for (i, (_, label)) in offer.to.iter().enumerate() {
                    ui.selectable_value(&mut to, i, label.as_str());
                }
            });
        window_pad::picker(ui, "to", &people.response, &mut to, offer.to.len());
        let parts = egui::ComboBox::from_id_salt(("work_plaque_part", player_index))
            .selected_text(format!("for the {}", offer.parts[part].1))
            .show_ui(ui, |ui| {
                for (i, (_, name)) in offer.parts.iter().enumerate() {
                    ui.selectable_value(&mut part, i, format!("for the {name}"));
                }
            });
        window_pad::picker(ui, "part", &parts.response, &mut part, offer.parts.len());
        ui.data_mut(|d| {
            d.insert_temp(to_id, to);
            d.insert_temp(part_id, part);
        });
        if window_pad::button(ui, "thank", (&offer.to[to], &offer.parts[part]), true, egui::Button::new("Give thanks")) {
            *outcome = picked(offer, to, part);
        }
    }
    if body.may_garland {
        ui.separator();
        if window_pad::button(ui, "garland", (), true, egui::Button::new("Leave a garland")) {
            *outcome = PlaqueOutcome::Garland;
        }
    }
}

/// What the picker's "Give thanks" sends for entry `to` and part `part` as listed (S9-9 carry-in: each entry is one
/// person, two with one label told apart as "Bea (1)", "Bea (2)" by `works::plaque::offer`).
pub fn picked(offer: &crate::works::plaque::Offer, to: usize, part: usize) -> PlaqueOutcome {
    let to = &offer.to[to.min(offer.to.len().saturating_sub(1))];
    let part = &offer.parts[part.min(offer.parts.len().saturating_sub(1))];
    PlaqueOutcome::Thank { to: to.0.clone(), part: part.0 }
}
