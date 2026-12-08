//! Tier 3 S9-8 — the Work Plaque window (egui): the Work's name and finished day, the thanks page first when the
//! viewer has thanks waiting (each with "Hang a ribbon"), the deed lines, the viewer's thanks offer (one person, one
//! part: no free text), a garland for a visitor, and the garlands drawn (never a number).

use crate::works::plaque::WorkBody;
use crate::works::state::WorkKey;

const TITLE: &str = "Work Plaque";

/// What the seat did in the window this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaqueOutcome {
    InProgress,
    Closed,
    Thank { to: WorkKey, part: u8 },
    Hang(WorkKey),
    Garland,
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
) -> PlaqueOutcome {
    let mut outcome = PlaqueOutcome::InProgress;
    let (centre, bounds) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let mut open = true;
    egui::Window::new(TITLE)
        .id(egui::Id::new(("work_plaque_window", player_index)))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .constrain_to(bounds)
        .max_width(bounds.width())
        .max_height(bounds.height())
        .show(ctx, |ui| {
            ui.set_max_width((bounds.width() - 24.0).max(1.0));
            egui::ScrollArea::vertical()
                .id_salt(("work_plaque_body", player_index))
                .max_height((bounds.height() - 96.0).max(16.0))
                .show(ui, |ui| draw_body(ui, player_index, body, note, &mut outcome));
            ui.add_space(6.0);
            if ui.button("Done").clicked() {
                outcome = PlaqueOutcome::Closed;
            }
        });
    if !open {
        outcome = PlaqueOutcome::Closed;
    }
    outcome
}

fn draw_body(ui: &mut egui::Ui, player_index: usize, body: &WorkBody, note: Option<&'static str>, outcome: &mut PlaqueOutcome) {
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
        for (i, t) in body.thanks.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(&t.text);
                if t.hung {
                    ui.weak("Its ribbon is hung.");
                } else if ui.button("Hang a ribbon").on_hover_text("Your next Use hangs it in an empty space.").clicked() {
                    *outcome = PlaqueOutcome::Hang(body.thanks[i].from.clone());
                }
            });
        }
    }
    ui.separator();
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
        egui::ComboBox::from_id_salt(("work_plaque_to", player_index))
            .selected_text(offer.to[to].1.as_str())
            .show_ui(ui, |ui| {
                for (i, (_, label)) in offer.to.iter().enumerate() {
                    ui.selectable_value(&mut to, i, label.as_str());
                }
            });
        egui::ComboBox::from_id_salt(("work_plaque_part", player_index))
            .selected_text(format!("for the {}", offer.parts[part].1))
            .show_ui(ui, |ui| {
                for (i, (_, name)) in offer.parts.iter().enumerate() {
                    ui.selectable_value(&mut part, i, format!("for the {name}"));
                }
            });
        ui.data_mut(|d| {
            d.insert_temp(to_id, to);
            d.insert_temp(part_id, part);
        });
        if ui.button("Give thanks").clicked() {
            *outcome = picked(offer, to, part);
        }
    }
    if body.may_garland {
        ui.separator();
        if ui.button("Leave a garland").clicked() {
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
