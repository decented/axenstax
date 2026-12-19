//! Test-only hooks for the Trials look inventory
//! (`test_game_harness/tests/trials_look_inventory.rs`): they reach the
//! gallery's private pieces so a picture can be taken of each on its own.

use super::*;

impl GalleryState {
    /// Focus a card and scroll its shelf (and the page) to show it.
    pub(crate) fn focus_card(&mut self, row: usize, col: usize) {
        self.focus = (row, col);
        self.scroll_to_focus = true;
    }

    /// How many cards each built shelf holds.
    pub(crate) fn row_lens(&self) -> Vec<usize> {
        self.built.as_ref().map(|rows| rows.iter().map(|r| r.cards.len()).collect()).unwrap_or_default()
    }

    /// Show the album's first postcard large.
    pub(crate) fn enlarge_first_postcard(&mut self) {
        if let Some(a) = self.album.as_mut() {
            a.enlarged = Some(0);
        }
    }
}

/// A card's picture, alone, at the size it has on the shelves.
pub(crate) fn paint_card_art_alone(ctx: &egui::Context, card: &Card, icons: &[egui::TextureId]) {
    egui::CentralPanel::default().frame(egui::Frame::new().fill(brand::DEEP_FRONTIER)).show(ctx, |ui| {
        let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(CARD_W, ART_H));
        paint_art(
            ui.painter(),
            rect,
            [12.0, 12.0, 0.0, 0.0],
            &card.art,
            rgb(card.row.color_rgb()),
            card.row,
            icons,
            None,
        );
    });
}

/// One shelf's header, as the shelves draw it, with its emblem at 48, 32 and 24 points beside it.
pub(crate) fn paint_shelf_header(ctx: &egui::Context, kind: crate::trials_gallery::RowKind) {
    egui::CentralPanel::default().frame(egui::Frame::new().fill(brand::DEEP_FRONTIER).inner_margin(12.0)).show(ctx, |ui| {
        let colour = rgb(kind.color_rgb());
        ui.horizontal(|ui| {
            for side in [48.0, 32.0, 24.0] {
                emblem::show(ui, kind, side);
                ui.add_space(6.0);
            }
            ui.add_space(14.0);
            emblem::show(ui, kind, 24.0);
            ui.label(egui::RichText::new(kind.title()).size(20.0).strong().color(colour));
        });
    });
}

/// The J board as it opens over a game, drawn on the page colour.
#[allow(deprecated)]
pub(crate) fn paint_board(ctx: &egui::Context, rows: &[crate::challenge_board_ui::ChallengeRow], active: Option<(&str, (u32, u32), u32)>) {
    let keys = crate::keybindings::Bindings::default();
    egui::CentralPanel::default().frame(egui::Frame::new().fill(egui::Color32::from_rgb(92, 128, 84))).show(ctx, |_| {});
    let _ = crate::challenge_board_ui::show_challenge_board(ctx, rows, active, &keys);
}
