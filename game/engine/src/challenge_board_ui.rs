//! The Trials board (feature-coverage Phase 6, Solo Buildout Wave 6).
//!
//! The in-game **menu** for the trial system (`scenario.rs`): the J-key board
//! lists the trials the gallery lists, shelf by shelf with short titles (and
//! every one when the gallery's "Show every trial" switch is on), and starts
//! one on click. Pure render: it returns which challenge to start (by its
//! `scenario` name) + a close request; the game loop owns the provisioning
//! (`GameState::start_scenario`) so the board and the `/scenario` command can't
//! drift.

use crate::window_pad;
use egui::RichText;

/// What the board is asking the game loop to do this frame.
#[derive(Default)]
pub struct ChallengeBoardResult {
    /// The challenge `name` (the `/scenario <name>` key) the player chose to
    /// start, if any.
    pub start: Option<String>,
    pub close_requested: bool,
}

/// One row of the board, as the caller supplies it.
pub struct ChallengeRow {
    /// The `/scenario <name>` key (stable id used to start it).
    pub name: &'static str,
    /// The human display name.
    pub display: String,
}

/// The window's title, and the line under it.
pub const BOARD_TITLE: &str = "Trials";
pub const BOARD_PICK: &str = "Pick a trial";

/// The board's rows for these bests: what the gallery lists (see
/// `trials_gallery::board_rows`), in gallery order.
pub fn board_rows(bests: &crate::trials::TrialBests) -> Vec<ChallengeRow> {
    crate::trials_gallery::board_rows(bests, crate::graphics_settings::show_every_trial())
        .into_iter()
        .map(|(name, display, _)| ChallengeRow { name, display })
        .collect()
}

/// The shelf a row sits on, for its header.
fn shelf_of(name: &str) -> &'static str {
    crate::trials::TRIAL_ORDER
        .iter()
        .find(|(_, r)| matches!(r, crate::trials::TrialRef::Challenge(t) if *t == name))
        .map_or("", |(t, r)| crate::trials_gallery::row_kind_of(*t, *r).title())
}

/// Render the Trials board.
///
/// `rows` come from [`board_rows`].
/// `active` describes the running challenge, if one is live:
/// `(display_name, (done, total) leaves, elapsed_seconds)`.
pub fn show_challenge_board(
    ctx: &egui::Context,
    rows: &[ChallengeRow],
    active: Option<(&str, (u32, u32), u32)>,
    keys: &crate::keybindings::Bindings,
) -> ChallengeBoardResult {
    let mut result = ChallengeBoardResult::default();
    let mut window_open = true;
    let pad = window_pad::begin(ctx, 0);
    let list_h = (ctx.content_rect().height() - 170.0).max(80.0);

    egui::Window::new(BOARD_TITLE)
        .id(egui::Id::new("challenge_board"))
        .open(&mut window_open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(RichText::new(BOARD_PICK).size(16.0).strong());
            ui.add_space(2.0);
            ui.label(
                RichText::new(if pad.is_empty() {
                    format!(
                        "Press {} to close. Progress shows for the one you are playing.",
                        keys.hint(crate::keybindings::Action::Challenges)
                    )
                } else {
                    pad.to_string()
                })
                .weak()
                .size(11.0),
            );
            ui.add_space(8.0);

            // Active challenge banner (if any).
            if let Some((name, (done, total), secs)) = active {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(format!("▶ Playing: {name}")).strong().color(GOLD));
                    if total > 0 {
                        ui.label(format!("Progress: {done} / {total}"));
                    }
                    ui.label(RichText::new(format!("{secs}s elapsed")).weak().size(11.0));
                });
                ui.add_space(8.0);
            }

            // The scenario's name is "Title \u{2014} premise"; rows carry the title.
            let active_display = active.map(|(n, _, _)| n.split_once(" \u{2014} ").map_or(n, |(h, _)| h));
            let mut last_shelf = "";
            // The list is longer than a small window: it scrolls, and the banner above stays.
            egui::ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                window_pad::scroll(ui);
                for row in rows {
                    let shelf = shelf_of(row.name);
                    if shelf != last_shelf {
                        last_shelf = shelf;
                        ui.add_space(4.0);
                        ui.label(RichText::new(shelf).weak().size(12.0));
                    }
                    ui.horizontal(|ui| {
                        let is_active = active_display == Some(row.display.as_str());
                        ui.label(RichText::new(&row.display).strong());
                        // Push the control to the right.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_active {
                                ui.label(RichText::new("● running").color(GOLD).size(12.0));
                            } else if window_pad::button(ui, row.name, (), true, egui::Button::new("Start")) {
                                result.start = Some(row.name.to_string());
                            }
                        });
                    });
                    ui.separator();
                }
            });
        });
    window_pad::end(ctx, 0);

    if !window_open {
        result.close_requested = true;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        result.close_requested = true;
    }
    result
}

const GOLD: egui::Color32 = egui::Color32::from_rgb(255, 210, 120);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trials::TrialBests;

    #[test]
    fn the_board_lists_what_the_gallery_lists() {
        let fresh = TrialBests::default();
        for (bests, show_all) in [
            (fresh.clone(), false),
            (fresh.clone(), true),
            (crate::trials_gallery::fixture_bests("several"), false),
        ] {
            let gallery: Vec<&str> = crate::trials_gallery::build_rows_with(&bests, show_all)
                .iter()
                .flat_map(|r| r.cards.iter())
                .filter(|c| c.race_id.is_none())
                .map(|c| c.token)
                .collect();
            let board: Vec<&str> = crate::trials_gallery::board_rows(&bests, show_all)
                .iter()
                .map(|(t, _, _)| *t)
                .collect();
            assert_eq!(board, gallery, "show_all = {show_all}");
        }
    }

    #[test]
    fn every_board_row_resolves_and_has_a_short_title() {
        for (token, title, shelf) in crate::trials_gallery::board_rows(&TrialBests::default(), true) {
            assert!(crate::scenario::named_builtin_def(token).is_some(), "{token}");
            assert!(!title.contains('\u{2014}') && !title.is_empty(), "{token}: {title}");
            assert!(!shelf.is_empty());
            assert_eq!(shelf_of(token), shelf);
        }
    }

    #[test]
    fn no_player_text_here_says_challenge() {
        for text in [BOARD_TITLE, BOARD_PICK] {
            assert!(!text.to_lowercase().contains("challenge"), "{text}");
        }
        // The window's own literals, read from this file's source.
        let src = include_str!("challenge_board_ui.rs");
        let body = &src[..src.find("#[cfg(test)]").unwrap()];
        for line in body.lines().filter(|l| !l.trim_start().starts_with("//")) {
            if let Some(start) = line.find('"') {
                assert!(
                    !line[start..].to_lowercase().contains("challenge") || line.contains("Action::Challenges") || line.contains("Id::new("),
                    "player text mentions a challenge: {line}"
                );
            }
        }
    }
}
