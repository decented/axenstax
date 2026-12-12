//! Browse recipes and pin one as a placement guide. Choosing a card
//! never spends an item. Fill from bag is a separate action on the guide.
//!
//! Three input modes, one surface: mouse/touch click the rows; a controller
//! drives `CraftingUi::book_focus` (set in `game_loop`'s per-frame pad pass)
//! and the gold ring shows the focused row.

use crate::block::BlockRegistry;
use crate::craft_ui::{CraftingUi, panel};
use crate::crafting_catalogue::{self, RecipeCategory};
use crate::inventory::Inventory;
use crate::screen::ViewportRect;

const TAB_ACTIVE: egui::Color32 = egui::Color32::from_rgb(70, 62, 38);
const TAB_IDLE: egui::Color32 = egui::Color32::from_rgb(30, 32, 40);
const AFFORD: egui::Color32 = egui::Color32::from_rgb(184, 232, 184);
const UNAFFORD: egui::Color32 = egui::Color32::from_rgb(172, 175, 186);
const PAD_FOCUS_BORDER: egui::Color32 = egui::Color32::from_rgb(255, 210, 80);
const USAGE_COLOR: egui::Color32 = egui::Color32::from_rgb(150, 190, 210);
/// What the book wants the game loop to do this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeBookAction {
    None,
    /// Close the book, back to the grid.
    Close,
    /// Switch the active category tab (index into `RecipeCategory::ALL`).
    SetCategory(usize),
    /// Show the placement guide for the card at this global index.
    Fill(usize),
}

/// Global catalogue indices of the cards visible right now, in display order.
///
/// Precedence: a `uses_filter` ("what can I make with X", #46) constrains the
/// set first; within it (or, without it, across the whole catalogue) a non-empty
/// `search` filters by name or material, else the active category tab applies. `game_loop`'s
/// pad handler calls this with the same args so `book_focus` lines up with what's
/// drawn.
pub fn visible_indices(category_idx: usize, search: &str, uses_filter: Option<&[usize]>) -> Vec<usize> {
    let q = search.trim().to_lowercase();
    let cards = crafting_catalogue::all_cards();
    let matches = |&i: &usize| {
        let card = &cards[i];
        crafting_catalogue::matches_search(&card.name, &card.output.item, &q)
    };

    // Search only narrows a "show uses" list. Otherwise it spans tabs.
    if let Some(uses) = uses_filter {
        return uses.iter().copied().filter(matches).collect();
    }
    if !q.is_empty() {
        return (0..cards.len()).filter(matches).collect();
    }
    let cat = RecipeCategory::ALL[category_idx.min(RecipeCategory::ALL.len() - 1)];
    crafting_catalogue::all_cards()
        .iter()
        .enumerate()
        .filter(|(_, c)| c.category == cat)
        .map(|(i, _)| i)
        .collect()
}

/// Draw the recipe book for one viewport. Returns the first action this
/// frame (mouse clicks win; pad actions come via `game_loop`).
pub fn draw_recipe_book(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    pidx: usize,
    ui_state: &mut CraftingUi,
    inventory: &Inventory,
    registry: &BlockRegistry,
) -> RecipeBookAction {
    let mut action = RecipeBookAction::None;
    let id = egui::Id::new(("recipe_book", pidx));
    let cat_idx = ui_state.book_category.min(RecipeCategory::ALL.len() - 1);
    let back = panel::show(
        ctx,
        viewport,
        id,
        "Recipe Book",
        "Back",
        egui::vec2(576.0, 780.0),
        |ui| {
            let reset = panel::search(
                ui,
                &mut ui_state.book_search,
                "Search recipes",
                &mut ui_state.focus_book_search,
            );
            let query = ui_state.book_search.trim().to_lowercase();
            let searching = !query.is_empty();
            let visible = visible_indices(cat_idx, &query, ui_state.book_uses_filter.as_deref());
            // Follow a controller moving to another row without pulling a
            // finger back to row zero every frame during a scroll.
            let moved = ui.data_mut(|data| {
                let key = id.with("pad-row");
                let last = data.get_temp::<usize>(key);
                data.insert_temp(key, ui_state.book_focus);
                last.is_some_and(|i| i != ui_state.book_focus)
            });
            panel::scroll(ui, reset).show(ui, |ui| {
            // The tabs scroll with the cards so all eight still fit on a
            // narrow phone or a short seat. Searching spans categories.
            ui.horizontal_wrapped(|ui| {
                for (i, cat) in RecipeCategory::ALL.iter().enumerate() {
                    let active = !searching && ui_state.book_uses_filter.is_none() && i == cat_idx;
                    let btn = egui::Button::new(egui::RichText::new(cat.label()).size(14.0))
                        .fill(if active { TAB_ACTIVE } else { TAB_IDLE });
                    if ui.add(btn).clicked() {
                        ui_state.book_search.clear();
                        action = RecipeBookAction::SetCategory(i);
                    }
                }
            });
            if panel::touch(ctx) {
                ui.label("Tap a recipe for its guide.");
            } else {
                ui.label("Choose a recipe for its guide. D-pad to move, A to choose, LB/RB to change tabs.");
            }
            if ["seed", "wheat", "corn", "carrot", "potato", "crop", "farm"].iter().any(|word| query.contains(word)) {
                ui.label("Forage in tall grass for wheat seeds, corn seeds, carrots and potatoes. Sow them on tilled soil. Harvest ripe plants and sow again in the same soil.");
            }
            if visible.is_empty() {
                ui.label(if searching { "No recipes match your search." } else { "No recipes in this category yet." });
            }
            for (row, &gidx) in visible.iter().enumerate() {
                let card = &crafting_catalogue::all_cards()[gidx];
                let afford = crafting_catalogue::can_craft(inventory, card);
                let focused = row == ui_state.book_focus;
                let response = recipe_row(ui, card, registry, afford, focused);
                if focused && moved && !reset {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    action = RecipeBookAction::Fill(gidx);
                }
            }
        });
        },
    );
    if back { RecipeBookAction::Close } else { action }
}

/// Measure every line at the actual list width. Fixed left- and right-
/// aligned labels overlap on narrow seats and with long ingredient lists.
fn recipe_row(
    ui: &mut egui::Ui,
    card: &crafting_catalogue::RecipeCard,
    registry: &BlockRegistry,
    afford: bool,
    focused: bool,
) -> egui::Response {
    let width = ui.available_width();
    let line = |text: String, size, colour| {
        ui.painter()
            .layout(text, egui::FontId::proportional(size), colour, (width - 20.0).max(1.0))
    };
    let title = line(card.name.clone(), 15.0, if afford { AFFORD } else { UNAFFORD });
    let hint = line(ingredient_hint(card, registry), 13.0, egui::Color32::LIGHT_GRAY);
    let usage = card.usage.map(|s| line(s.to_owned(), 13.0, USAGE_COLOR));
    // Stock is independent of grid size and space for the result.
    let stock = afford.then(|| line("Ingredients in bag".to_owned(), 13.0, AFFORD));
    let lines = [Some(title), Some(hint), stock, usage];
    let height = 12.0 + lines.iter().flatten().map(|g| g.size().y + 2.0).sum::<f32>();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height.max(44.0)), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if response.hovered() || focused {
            egui::Color32::from_rgb(44, 48, 60)
        } else {
            egui::Color32::from_rgb(26, 28, 36)
        };
        ui.painter().rect_filled(rect, 4.0, bg);
        if focused {
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(2.0_f32, PAD_FOCUS_BORDER),
                egui::StrokeKind::Inside,
            );
        }
        let mut pos = rect.min + egui::vec2(10.0, 6.0);
        for galley in lines.into_iter().flatten() {
            let dy = galley.size().y + 2.0;
            ui.painter().galley(pos, galley, egui::Color32::WHITE);
            pos.y += dy;
        }
    }
    response
}

/// A compact "3× Iron Ingot · 2× Stick" style hint for the card's bill.
fn ingredient_hint(card: &crafting_catalogue::RecipeCard, registry: &BlockRegistry) -> String {
    card.ingredients
        .iter()
        .map(|ing| {
            let label = match &ing.fuzzy {
                Some(crafting_catalogue::FuzzyKind::Log) if crate::crafting::species_dependent_output(&card.output.item) => {
                    format!("{}, Green Log, Seasoned Log or Kiln-Dried Log", ing.item.name(registry))
                }
                Some(crafting_catalogue::FuzzyKind::Log) => "Any Log".to_string(),
                Some(crafting_catalogue::FuzzyKind::Plank) => "Any Plank".to_string(),
                Some(crafting_catalogue::FuzzyKind::Paper) => "Any Paper".to_string(),
                Some(crafting_catalogue::FuzzyKind::Sapling) => "Any Sapling".to_string(),
                Some(crafting_catalogue::FuzzyKind::Dye) => "Any Dye".to_string(),
                Some(crafting_catalogue::FuzzyKind::KeystoneCore) => "A Gem or Copper Ingot".to_string(),
                None => ing.item.name(registry),
            };
            format!("{}× {}", ing.count, label)
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wood_search_spans_tabs_and_only_narrows_show_uses() {
        let cards = crafting_catalogue::all_cards();
        let index = |name: &str| cards.iter().position(|c| c.name == name).unwrap();
        let oak = index("Oak Planks");
        let birch = index("Birch Planks");
        let sticks = index("Sticks");
        let hits = visible_indices(0, " Wood ", None);
        assert!(hits.contains(&oak) && hits.contains(&birch) && hits.contains(&index("Oak Door")));
        assert!(!hits.contains(&sticks), "recipes consuming wood belong in Show uses");
        assert_eq!(hits.iter().map(|&i| &cards[i].name).collect::<Vec<_>>(),
            crafting_catalogue::search("wood").iter().map(|c| &c.name).collect::<Vec<_>>());
        let uses = [birch, sticks];
        assert_eq!(visible_indices(0, "wood", Some(&uses)), [birch]);
        assert_eq!(visible_indices(0, "", Some(&uses)), uses);
        assert!(!visible_indices(0, "", None).contains(&oak));
    }
}
