//! Tier 3 S11 step H3b-2 (decision 9; rulings R-H3b1-1, R-H3b1-3) — the Drafting Table's window: its own
//! actions, "Open a Plan file", "Draw from your folio" and (spec B §5.8) the ready-made Plans
//! (`station_plan`), which never need a Builder, and, when a Builder
//! villager has claimed the table, the Builder's "Commission a build" as well. Read-only: the caller
//! (`plan_file_game`) acts on what was pressed.
//!
//! Native only (the web has no folio and no file); Android draws no file action (decision 13).
#![cfg(not(target_arch = "wasm32"))]

use crate::folio::Folio;

/// The window's title.
pub const DRAFTING_TABLE: &str = "Drafting Table";
/// The Builder's commission, offered as well when a Builder has claimed the table.
pub const COMMISSION_A_BUILD: &str = "Commission a build";
/// A folio entry's button.
pub const DRAW: &str = "Draw";
/// A signed-in persona with nothing in its folio yet.
pub const FOLIO_EMPTY: &str = "Your folio is empty. Every Plan you hold is kept in it.";
/// Spec B §5.8 — the heading over the Plans the game ships.
pub const READY_MADE: &str = "Ready-made Plans";

/// What one seat's open table window holds: the cell, the folio as loaded when it opened (signed out: empty),
/// whether the seat is signed in, whose folio it is, the Builder that has claimed the table, and the last
/// thing said.
pub struct TableWindow {
    pub cell: (i32, i32, i32),
    pub folio: Folio,
    pub signed_in: bool,
    /// S11b (S11-04) — the persona the seat played as when the window opened (whose folio is listed), and the
    /// sign-in generation then: a change of either closes the window (`GameState::sync_drafting_window`) and
    /// draws nothing (`GameState::draw_folio_entry`).
    pub owner: crate::persona_store::Owner,
    pub sign_in: u64,
    pub builder: Option<hecs::Entity>,
    pub line: Option<String>,
}

/// One of the table's actions, in the order the window shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAction {
    OpenFile,
    DrawFromFolio,
    /// Spec B §5.8 — draw one of the Plans the game ships (`station_plan::ready_made`).
    ReadyMade,
    Commission,
}

/// Ruling R-H3b1-3 — the table's actions: its own always ("Open a Plan file" where this build has file
/// actions, "Draw from your folio", and since spec B §5.8 the ready-made Plans), and the Builder's commission
/// as well when a Builder has claimed it.
pub fn table_actions(builder: bool, file_actions: bool) -> Vec<TableAction> {
    let mut out = Vec::with_capacity(4);
    if file_actions {
        out.push(TableAction::OpenFile);
    }
    out.push(TableAction::DrawFromFolio);
    out.push(TableAction::ReadyMade);
    if builder {
        out.push(TableAction::Commission);
    }
    out
}

/// Whether this build has Plan file actions (decision 13: none on Android, which has no picker).
pub const FILE_ACTIONS: bool = cfg!(not(target_os = "android"));

/// What the seat did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOutcome {
    InProgress,
    /// "Draw" pressed for the folio entry at this index.
    Draw(usize),
    /// "Draw" pressed for the ready-made Plan at this index (`station_plan::ready_made`).
    DrawReadyMade(usize),
    OpenFile,
    Commission,
    Closed,
}

/// Draw seat `player_index`'s table window. Only seat 0's pointer presses it.
pub fn show_table_window(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    w: &TableWindow,
) -> TableOutcome {
    let pointer = player_index == 0;
    let (centre, seat) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let bounds = seat.shrink(8.0);
    let content_w = (bounds.width() - 32.0).clamp(1.0, 380.0);
    let sense = if pointer { egui::Sense::click() } else { egui::Sense::hover() };
    let mut outcome = TableOutcome::InProgress;
    egui::Window::new(DRAFTING_TABLE)
        .id(egui::Id::new(("drafting_table", player_index)))
        .resizable(false)
        .collapsible(false)
        .interactable(pointer)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .constrain_to(bounds)
        .max_width(content_w + 32.0)
        .show(ctx, |ui| {
            ui.set_max_width(content_w);
            for action in table_actions(w.builder.is_some(), FILE_ACTIONS) {
                match action {
                    TableAction::OpenFile => {
                        let open = crate::plan_file_action::OPEN_A_PLAN_FILE;
                        if ui.add(egui::Button::new(open).sense(sense)).clicked() && pointer {
                            outcome = TableOutcome::OpenFile;
                        }
                        ui.label(crate::drafting::DRAW_COSTS);
                        ui.separator();
                    }
                    TableAction::DrawFromFolio => {
                        ui.label(egui::RichText::new(crate::drafting::DRAW_FROM_YOUR_FOLIO).strong());
                        if !w.signed_in {
                            ui.label(crate::drafting::DrawRefusal::NoFolio.words());
                        } else if w.folio.entries().is_empty() {
                            ui.label(FOLIO_EMPTY);
                        } else {
                            ui.label(crate::drafting::DRAW_COSTS);
                            egui::ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                                // Newest first.
                                for (i, entry) in w.folio.entries().iter().enumerate().rev() {
                                    ui.horizontal(|ui| {
                                        if ui.add(egui::Button::new(DRAW).sense(sense)).clicked() && pointer {
                                            outcome = TableOutcome::Draw(i);
                                        }
                                        ui.label(&entry.name);
                                    });
                                    if let Some(m) = entry.mark {
                                        ui.label(egui::RichText::new(crate::plan_claim::mark_line(&m.key)).small());
                                    }
                                }
                            });
                        }
                        ui.separator();
                    }
                    TableAction::ReadyMade => {
                        ui.label(egui::RichText::new(READY_MADE).strong());
                        ui.label(crate::drafting::DRAW_COSTS);
                        for (i, (plan, line)) in crate::station_plan::ready_made().iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.add(egui::Button::new(DRAW).sense(sense)).clicked() && pointer {
                                    outcome = TableOutcome::DrawReadyMade(i);
                                }
                                ui.label(&plan.name);
                            });
                            ui.label(egui::RichText::new(*line).small());
                        }
                        ui.separator();
                    }
                    TableAction::Commission => {
                        if ui.add(egui::Button::new(COMMISSION_A_BUILD).sense(sense)).clicked() && pointer {
                            outcome = TableOutcome::Commission;
                        }
                        ui.separator();
                    }
                }
            }
            if let Some(line) = &w.line {
                ui.label(line);
            }
            if ui.add(egui::Button::new("Close").sense(sense)).clicked() && pointer {
                outcome = TableOutcome::Closed;
            }
        });
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ruling R-H3b1-3 — a table a Builder has claimed shows the table's own two actions as well as the
    /// commission; the own actions never need a Builder. Android has no file action (decision 13).
    #[test]
    fn a_claimed_table_offers_its_own_actions_and_the_commission() {
        use TableAction::*;
        assert_eq!(table_actions(false, true), vec![OpenFile, DrawFromFolio, ReadyMade], "no Builder: the table's own three");
        assert_eq!(table_actions(true, true), vec![OpenFile, DrawFromFolio, ReadyMade, Commission], "claimed: all, and the commission");
        assert_eq!(table_actions(true, false), vec![DrawFromFolio, ReadyMade, Commission], "no file action without a picker");
        assert_eq!(table_actions(false, false), vec![DrawFromFolio, ReadyMade]);
    }

    #[test]
    fn the_table_words_carry_no_money_word() {
        use crate::copy_lint::{banned_in, BANNED_MONEY_WORDS};
        use crate::plan_file_action as a;
        for words in [
            DRAFTING_TABLE, COMMISSION_A_BUILD, DRAW, FOLIO_EMPTY, READY_MADE, crate::drafting::DRAWN_READY_MADE,
            crate::station_plan::RAILWAY_STATION, crate::station_plan::RAILWAY_STATION_LINE, a::NO_PLANS_IN, a::LEFT_THAT_WORLD, a::SOMEONE_ELSE_NOW,
            a::NOT_CHECKED, crate::plan_ui::SAVE_TO_FILE, a::OPEN_A_PLAN_FILE, a::SAVED_TO_FILE, a::OPENED_FROM_FILE, a::NOT_AT_THE_TABLE,
        ] {
            assert!(banned_in(words, BANNED_MONEY_WORDS).is_empty(), "{words}");
        }
    }
}
