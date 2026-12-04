//! Tier 3 S9-3 — the Foundation Stone window (Spec W §3.3, §3.5; plan §S9-3), a local seat's only. The player
//! calls the block the Cornerstone.
//!
//! Before a Work is chosen it lists the Works, each with "Choose" (enabled when the site passes) or the line that
//! says why the site does not, the two-sizes statement, and the stages. After, it shows the chosen Work: when it was
//! chosen, its stages with the one under way marked, and "Build the <stage>" (disabled until S9-4 builds stages). In
//! a `--no-lend` process it says only that Great Works can't be raised there.
//!
//! The window draws what it is handed ([`StoneView`]); the game decides (`works_game`). No text is typed here and
//! no person is named.

use crate::works::def::{StepDef, WorkDef};

/// The window's title: the block's name to the player.
pub const TITLE: &str = "Cornerstone";

/// The two-sizes statement (Spec W §3.5), shown before a Work is begun, in plain words and with no pressure to wait.
pub const TWO_SIZES: &str = "One person can raise a Great Work: on each day the place stays alive, the village lends a \
hand with the Keystones and the Raise, and it stands as the lesser Work. Raised by two people or more, with at most \
half of each of those steps in village hands, it stands as the full Work, and its gift reaches further.";

/// What one Work row of the list shows before one is chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: u8,
    pub name: String,
    /// `None`: the site passes. Else the line that says why it does not.
    pub refusal: Option<&'static str>,
}

/// What the window shows this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoneView {
    /// `--no-lend`: one line.
    Asleep,
    /// No Work chosen at this stone yet.
    Choose { choices: Vec<Choice>, note: Option<&'static str> },
    /// The Work chosen here.
    Chosen { id: u8, name: String, chosen_day: u32, stage: u8, raised: bool, note: Option<&'static str> },
}

/// What the window asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoneOutcome {
    InProgress,
    Closed,
    /// Choose the Work with this id.
    Pick(u8),
}

/// A step, in the stage list.
pub fn step_words(step: &StepDef) -> String {
    match step {
        StepDef::Build => "build it".to_string(),
        StepDef::Keystones { count, .. } => format!("set {count} Keystones, each by someone different"),
        StepDef::Grown { .. } => "grow a living garden round it".to_string(),
        StepDef::Raise { hands } => format!("raise it together, {hands} hands on the lamp"),
    }
}

/// The stage list: one line per stage, "<n>. <Stage>: <steps>".
pub fn stage_lines(def: &WorkDef) -> Vec<String> {
    def.stages
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {}: {}", i + 1, s.name, s.steps.iter().map(step_words).collect::<Vec<_>>().join(", then ")))
        .collect()
}

/// "Build the <stage>" for the stage under way.
pub fn build_label(def: &WorkDef, stage: u8) -> String {
    let name = def.stages.get(usize::from(stage)).map_or("next stage", |s| s.name.as_str());
    format!("Build the {}", name.to_lowercase())
}

/// Draw the window for seat `player_index` in its `viewport` (physical pixels).
pub fn draw_stone_ui(ctx: &egui::Context, viewport: &crate::screen::ViewportRect, player_index: usize, view: &StoneView) -> StoneOutcome {
    let mut outcome = StoneOutcome::InProgress;
    let (centre, bounds) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let mut open = true;
    egui::Window::new(TITLE)
        .id(egui::Id::new(("work_stone_window", player_index)))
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
                .id_salt(("work_stone_body", player_index))
                .max_height((bounds.height() - 96.0).max(16.0))
                .show(ui, |ui| draw_body(ui, view, &mut outcome));
            ui.add_space(6.0);
            if ui.button("Done").clicked() {
                outcome = StoneOutcome::Closed;
            }
        });
    if !open {
        outcome = StoneOutcome::Closed;
    }
    outcome
}

fn draw_body(ui: &mut egui::Ui, view: &StoneView, outcome: &mut StoneOutcome) {
    match view {
        StoneView::Asleep => {
            ui.label(crate::works::pick::ASLEEP_LINE);
        }
        StoneView::Choose { choices, note } => {
            ui.label("Choose a Great Work for this place.");
            for c in choices {
                ui.add_space(6.0);
                ui.heading(c.name.as_str());
                if let Some(def) = crate::works::def::work(c.id) {
                    for line in stage_lines(def) {
                        ui.label(egui::RichText::new(line).size(12.0));
                    }
                }
                match c.refusal {
                    None => {
                        if ui.button(format!("Choose {}", c.name)).clicked() {
                            *outcome = StoneOutcome::Pick(c.id);
                        }
                    }
                    Some(why) => {
                        ui.add_enabled(false, egui::Button::new(format!("Choose {}", c.name)));
                        ui.label(egui::RichText::new(why).weak());
                    }
                }
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new(TWO_SIZES).size(12.0).italics());
            if let Some(n) = note {
                ui.label(egui::RichText::new(*n).weak());
            }
        }
        StoneView::Chosen { id, name, chosen_day, stage, raised, note } => {
            ui.heading(name.as_str());
            ui.label(format!("Chosen on day {chosen_day}."));
            if let Some(def) = crate::works::def::work(*id) {
                for (i, line) in stage_lines(def).into_iter().enumerate() {
                    let mark = if *raised || i < usize::from(*stage) {
                        "done"
                    } else if i == usize::from(*stage) {
                        "now"
                    } else {
                        ""
                    };
                    ui.label(if mark.is_empty() { line } else { format!("{line} ({mark})") });
                }
                if !*raised {
                    ui.add_enabled(false, egui::Button::new(build_label(def, *stage)));
                }
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new(TWO_SIZES).size(12.0).italics());
            if let Some(n) = note {
                ui.label(egui::RichText::new(*n).weak());
            }
        }
    }
}
