//! Spec 24 — egui dialogs for the Build Schematics feature.
//!
//! Phase 5 (this file's starting scope): the **Capture dialog** — name
//! input, Save-As-derivative checkbox (when a parent match is detected),
//! material summary, Confirm / Cancel. Tier 3 S6a (decision 11): no window
//! shows or chooses a `PlanLicense` any more (the picker, the first-time
//! licence screen and the licence labels are gone); a capture carries the
//! default licence.
//!
//! Phases 7 + 10 + 12 (Inspect / Resume / Plaque dialogs) will land in
//! this same module as they're built — they share most of the layout
//! patterns and the pure helpers (`material_summary`, etc.).
//!
//! Pure helpers (`material_summary`, `display_block_name`) live here
//! rather than in `plan.rs` because they're rendered-list-shaped and
//! used by multiple dialogs. They have no egui dependency and are
//! exhaustively unit-tested.

use crate::block::{BlockId, BlockRegistry};
use crate::plan::PendingCapture;

// ─── Pure helpers ─────────────────────────────────────────────────────

/// Aggregate a plan's captured cells into a `(block_id, count)` list
/// suitable for the Inspect dialog's material summary OR the Capture
/// dialog's "what you'll be locking in" line. Stable order (sorted by
/// block_id descending count) so the same plan always renders the same
/// list.
pub fn material_summary(data: &crate::plan::PlanData) -> Vec<(BlockId, u32)> {
    let mut counts: ahash::AHashMap<BlockId, u32> = ahash::AHashMap::new();
    for c in &data.cells {
        *counts.entry(c.block_id).or_insert(0) += 1;
    }
    let mut vec: Vec<(BlockId, u32)> = counts.into_iter().collect();
    // Sort by count descending, then by block_id ascending for ties.
    vec.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    vec
}

/// Turn a registry block name like `"genesis:oak_planks"` into a
/// human-readable label `"Oak Planks"`. Delegates to `Item::name` so
/// HP-0 historical-naming overrides (e.g. BLUEPRINT_PAPER → "Blueprint Paper")
/// apply to every UI surface consistently.
pub fn display_block_name(registry: &BlockRegistry, id: BlockId) -> String {
    crate::item::Item::Block(id).name(registry)
}

/// Render an ASCII top-down preview of a plan's footprint. Each XZ
/// column is `#` if any cell in that column is non-air, `.` otherwise.
/// `width` rows × `depth` columns, separated by newlines. Useful for
/// the Inspect dialog's at-a-glance shape preview.
pub fn ascii_footprint(data: &crate::plan::PlanData) -> String {
    let w = data.width as usize;
    let d = data.depth as usize;
    if w == 0 || d == 0 {
        return String::new();
    }
    let mut grid = vec![vec![false; d]; w];
    for c in &data.cells {
        let rx = c.rx as usize;
        let rz = c.rz as usize;
        if rx < w && rz < d {
            grid[rx][rz] = true;
        }
    }
    grid.iter()
        .map(|row| {
            row.iter()
                .map(|&filled| if filled { '#' } else { '.' })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Spec 24 Phase 7 — one row in the Inspect dialog's material list.
/// In survival, `sufficient` controls whether the "Place in world"
/// button can be clicked (all rows must be sufficient). In creative
/// the field is ignored.
/// Whether Inspect's "Place in world" is offered [D] (S3, review of C3b, 2026-11-18): whenever the player holds
/// the Plan, whatever their bag holds. What a Plan asks for depends on where it goes (a cell in a Place that
/// gives its material asks for nothing), so the ghost quotes and the confirmation enforces the destination's
/// own list (`plan::ghost_price`); Inspect only lists what the Plan holds and never gates on all of it.
pub fn inspect_place_enabled(_plan: &crate::plan::PlanData, _inventory: &crate::inventory::Inventory, _is_creative: bool) -> bool {
    true
}

/// The ghost's one-line quote [D] (S3, review of C3b, 2026-11-18; the label review of C3c, 2026-11-19): what
/// placing the Plan here locks from the bag AT THE START, from the destination's own list (`plan::ghost_frame`'s
/// quote, block-id order). Short and concrete. It is the initial lock: a Place that slips, or a cell that is
/// skipped at stamp time, can change what is finally used.
pub fn ghost_price_line(quote: &[(BlockId, u32)], registry: &BlockRegistry) -> String {
    let rows: Vec<&(BlockId, u32)> = quote.iter().filter(|&&(_, n)| n > 0).collect();
    if rows.is_empty() {
        return "Locks nothing from your bag at the start.".to_string();
    }
    let list: Vec<String> = rows.iter().map(|&&(b, n)| format!("{n}\u{00D7} {}", display_block_name(registry, b))).collect();
    format!("Locks at the start: {}.", list.join(", "))
}

// ─── Capture dialog (Phase 5) ─────────────────────────────────────────

/// Returned by `show_capture_dialog` to indicate what the player did
/// this frame. The caller commits / clears `pending_capture` based on
/// the outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureDialogOutcome {
    /// Modal still open — dialog handles state, caller does nothing.
    InProgress,
    /// Player clicked Confirm — caller commits the plan into the
    /// player's inventory + clears tile blocks.
    Confirmed,
    /// Player clicked Cancel — caller drops the candidate; tiles and
    /// built structure remain untouched in the world.
    Cancelled,
}

/// Render the Capture dialog. Mutates `pending` in-place
/// (name / mark_as_derivative). Returns the player's
/// action this frame.
pub fn show_capture_dialog(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    pending: &mut PendingCapture,
    parent_name: Option<&str>,
    registry: &BlockRegistry,
) -> CaptureDialogOutcome {
    let overlay_rect = egui::Rect::from_min_size(
        egui::pos2(viewport.x as f32, viewport.y as f32),
        egui::vec2(viewport.width as f32, viewport.height as f32),
    );
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new(("plan_capture_overlay", player_index)),
    ))
    .rect_filled(
        overlay_rect,
        0.0,
        egui::Color32::from_rgba_premultiplied(0, 0, 0, 180),
    );

    let panel_w = 540.0;
    let panel_h = 460.0;
    let origin = egui::pos2(
        viewport.x as f32 + viewport.width as f32 / 2.0 - panel_w / 2.0,
        viewport.y as f32 + viewport.height as f32 / 2.0 - panel_h / 2.0,
    );

    let mut outcome = CaptureDialogOutcome::InProgress;
    let summary = material_summary(&pending.candidate.data);
    let footprint = (
        pending.candidate.data.width,
        pending.candidate.data.depth,
        pending.candidate.data.height,
    );

    egui::Area::new(egui::Id::new(("plan_capture", player_index)))
        .fixed_pos(origin)
        .interactable(true)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_min_width(panel_w);
            ui.set_max_width(panel_w);
            let bg = egui::Rect::from_min_size(origin, egui::vec2(panel_w, panel_h));
            ui.painter().rect_filled(
                bg,
                6.0,
                egui::Color32::from_rgb(28, 30, 40),
            );
            ui.painter().rect_stroke(
                bg,
                6.0,
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(180, 150, 80)),
                egui::StrokeKind::Inside,
            );
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("\u{1F4DC} Plan captured")
                        .size(22.0)
                        .strong()
                        .color(egui::Color32::from_rgb(230, 200, 120)),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Footprint: {}\u{00D7}{}\u{00D7}{} \u{2022} {} blocks",
                        footprint.0,
                        footprint.1,
                        footprint.2,
                        pending.candidate.data.cells.len()
                    ))
                    .size(13.0)
                    .italics()
                    .color(egui::Color32::from_rgb(170, 170, 200)),
                );
                ui.add_space(14.0);
            });

            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(egui::RichText::new("Name:").size(15.0).strong());
                ui.add_sized(
                    [380.0, 26.0],
                    egui::TextEdit::singleline(&mut pending.candidate.data.name)
                        .char_limit(64),
                );
            });
            ui.add_space(10.0);

            // Save-As checkbox — only renders when a parent was detected.
            if pending.parent_match.is_some() {
                let parent_label = parent_name
                    .map(crate::display_text::plan_name)
                    .unwrap_or_else(|| "an existing plan".to_string());
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    if ui
                        .checkbox(
                            &mut pending.mark_as_derivative,
                            format!("Mark as derivative of «{parent_label}»"),
                        )
                        .changed()
                    {
                        // No-op — `pending.mark_as_derivative` mutates
                        // in-place via the checkbox.
                    }
                });
                ui.add_space(8.0);
            }

            // Material summary — informational only at capture time
            // (the player already gathered these blocks since this is
            // a captured building they built). Keeps the player
            // oriented about what kind of plan they're saving.
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("Plan uses:")
                        .size(13.0)
                        .color(egui::Color32::from_rgb(200, 200, 200)),
                );
            });
            let preview: Vec<String> = summary
                .iter()
                .take(4)
                .map(|(id, n)| format!("{n}\u{00D7} {}", display_block_name(registry, *id)))
                .collect();
            let suffix = if summary.len() > 4 {
                format!(" + {} more", summary.len() - 4)
            } else {
                String::new()
            };
            ui.horizontal(|ui| {
                ui.add_space(34.0);
                ui.label(
                    egui::RichText::new(format!("{}{suffix}", preview.join(", ")))
                        .size(12.0)
                        .italics()
                        .color(egui::Color32::from_rgb(180, 180, 180)),
                );
            });
            ui.add_space(18.0);

            ui.horizontal(|ui| {
                let button_w = 130.0;
                let gap = 16.0;
                let centre_offset = (panel_w - (button_w * 2.0 + gap)) / 2.0;
                ui.add_space(centre_offset);
                if ui
                    .add_sized(
                        [button_w, 34.0],
                        egui::Button::new(
                            egui::RichText::new("Cancel").size(15.0),
                        ),
                    )
                    .clicked()
                {
                    outcome = CaptureDialogOutcome::Cancelled;
                }
                ui.add_space(gap);
                if ui
                    .add_sized(
                        [button_w, 34.0],
                        egui::Button::new(
                            egui::RichText::new("Confirm").size(15.0).strong(),
                        )
                        .fill(egui::Color32::from_rgb(80, 130, 80)),
                    )
                    .clicked()
                {
                    outcome = CaptureDialogOutcome::Confirmed;
                }
            });
        });

    outcome
}

// ─── Inspect dialog (Phase 7) ─────────────────────────────────────────

/// Returned by `show_inspect_dialog` to indicate what the player did
/// this frame. The caller transitions to ghost-preview mode (Phase 8,
/// deferred) OR clears the inspect target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InspectDialogOutcome {
    InProgress,
    /// Tier 3 S11 H2 (decision 7) — "Show this is mine" was pressed for the mark this Plan carries.
    ShowMine,
    /// Tier 3 S11 H2 (decision 10) — "Name your copy" was pressed with this name.
    Rename(String),
    /// Tier 3 S11 H3b-2 (decision 10; B §3.3) — "Save to file" was pressed (native, not Android).
    SaveToFile,
    /// Tier 3 S14 — "Save to file with my name" was pressed (the maker; native, not Android).
    SaveWithName,
    /// Place button pressed — caller transitions to Phase 8 Ghost mode
    /// (when Ghost ships) or to a direct Phase 10+11 build at the
    /// player's facing position (pre-Phase-8 fallback).
    PlaceClicked,
    /// Close button pressed or dialog dismissed.
    Closed,
}

/// Tier 3 S11b (S11-05) — the "Name your copy" field's unsent text. The seat keeps it
/// (`PlayerSlot::name_draft`) for one opening of its inspect window, by one persona, on one bag slot: the game
/// drops it every frame the window is shut, and [`NameDraft::for_window`] starts afresh for another persona or
/// slot. Never in egui's memory, which outlives worlds and sign-ins. S11b G3b (F1) — and for another sign-in of
/// the same persona (A, signed out, A again): the owner is a `persona_bound::Stamp`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameDraft {
    for_whom: (crate::persona_bound::Stamp, usize),
    seeded: Option<String>,
    buffer: String,
}

impl NameDraft {
    /// The draft of `whom` (the seat's persona and sign-in) inspecting bag slot `slot`, kept in `held`: the one
    /// held when it is theirs for that slot, else a fresh one.
    pub fn for_window(held: &mut Option<NameDraft>, whom: crate::persona_bound::Stamp, slot: usize) -> &mut NameDraft {
        let for_whom = (whom, slot);
        if !matches!(held, Some(d) if d.for_whom == for_whom) {
            *held = Some(NameDraft { for_whom, seeded: None, buffer: String::new() });
        }
        held.as_mut().expect("just kept")
    }
}

/// Tier 3 S11 H3b-2 — the inspect window's file button (native, not Android: `plan_file_game`).
pub const SAVE_TO_FILE: &str = "Save to file";

/// Tier 3 S11 H2 — what the inspect window shows of who made a Plan, and what it offers the seat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InspectMaker {
    /// `plan_claim::maker_lines` for the Plan and the mark it carries.
    pub lines: Vec<String>,
    /// "Show this is mine" is offered (a signed-in seat that keeps this mark's secret and does not hold it).
    pub claim: bool,
    /// "Name your copy" is offered (the holder, at the keyboard, in a world it owns).
    pub naming: bool,
    /// Tier 3 S11 H3b-2 — "Save to file" is offered (seat 0, not joined, a build with file actions).
    pub save_to_file: bool,
    /// Tier 3 S14 — "Save to file with my name" is offered (and the seat is this marked Plan's maker).
    pub save_with_name: bool,
}

/// Render the Inspect dialog for a Plan in the player's inventory.
/// Read-only — no state mutation; the caller decides what to do with
/// PlaceClicked, ShowMine and Rename.
///
/// `is_creative` controls whether the material list renders the
/// inventory delta colours (survival) or informational-only (creative).
#[allow(clippy::too_many_arguments)]
pub fn show_inspect_dialog(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    plan: &crate::plan::PlanData,
    inventory: &crate::inventory::Inventory,
    is_creative: bool,
    registry: &BlockRegistry,
    maker: &InspectMaker,
    draft: &mut NameDraft,
) -> InspectDialogOutcome {
    // Points, not pixels (a phone draws at 2 to 3 pixels a point). The panel is centred on the seat's view and
    // never taller than it: what does not fit (the footprint and the contents list) scrolls, so Close and
    // Place in world stay inside the frame and on screen (device check 2026-12-11: the Railway Station's list
    // ran out of a 1,028-pixel window and took both buttons with it).
    let ppp = ctx.pixels_per_point().max(1.0);
    let view = egui::Rect::from_min_size(
        egui::pos2(viewport.x as f32 / ppp, viewport.y as f32 / ppp),
        egui::vec2(viewport.width as f32 / ppp, viewport.height as f32 / ppp),
    );
    let panel_w = INSPECT_PANEL_W.min(view.width() - 2.0 * INSPECT_MARGIN);
    let panel_max_h = (view.height() - 2.0 * INSPECT_MARGIN).max(INSPECT_FOOTER_H + 80.0);
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new(("plan_inspect_overlay", player_index)),
    ))
    .rect_filled(view, 0.0, egui::Color32::from_rgba_premultiplied(0, 0, 0, 180));

    // The Plan's contents, never its price: the price is the destination's (`inspect_place_enabled`).
    let rows = material_summary(plan);
    let can_place = inspect_place_enabled(plan, inventory, is_creative);
    let footprint_ascii = ascii_footprint(plan);
    let mut outcome = InspectDialogOutcome::InProgress;

    egui::Area::new(egui::Id::new(("plan_inspect", player_index)))
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(view.center())
        .constrain_to(view)
        .interactable(true)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_min_width(panel_w);
            ui.set_max_width(panel_w);
            let top = ui.max_rect().top();
            // The frame is painted under the contents once their height is known.
            let fill = ui.painter().add(egui::Shape::Noop);
            let frame = ui.painter().add(egui::Shape::Noop);
            // Everything above the footer scrolls in what the panel has left over the footer, whose height is
            // the one measured last frame (`INSPECT_FOOTER_H` before the first).
            let footer_key = egui::Id::new(("plan_inspect_footer", player_index));
            let footer_h = ui.ctx().data(|d| d.get_temp::<f32>(footer_key)).unwrap_or(INSPECT_FOOTER_H);
            let body_h = (panel_max_h - footer_h).max(48.0);
            egui::ScrollArea::vertical()
                .id_salt(("plan_inspect_body", player_index))
                .max_height(body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(format!("\u{1F4DC} {}", crate::display_text::plan_name(&plan.name)))
                        .size(22.0)
                        .strong()
                        .color(egui::Color32::from_rgb(230, 200, 120)),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Footprint {}\u{00D7}{}\u{00D7}{} \u{2022} {} blocks",
                        plan.width,
                        plan.depth,
                        plan.height,
                        plan.cells.len(),
                    ))
                    .size(13.0)
                    .italics()
                    .color(egui::Color32::from_rgb(170, 170, 200)),
                );
                ui.add_space(2.0);
                // Mode badge — explicit "Authored in Creative" /
                // "Authored in Survival". Spec 24 §"Creative vs
                // Survival" amendment.
                let mode_label = match plan.authored_in.as_str() {
                    "creative" => "Authored in Creative",
                    _ => "Authored in Survival",
                };
                ui.label(
                    egui::RichText::new(mode_label)
                        .size(11.0)
                        .italics()
                        .color(egui::Color32::from_rgb(140, 140, 180)),
                );
                // Tier 3 S11 H2 (decision 2) — the mark as two words, who drew it here, who holds this mark.
                for line in &maker.lines {
                    ui.label(egui::RichText::new(line.as_str()).size(12.0).color(egui::Color32::from_rgb(200, 200, 220)));
                }
                if maker.claim
                    && ui
                        .add(egui::Button::new(egui::RichText::new(crate::plan_claim::SHOW_THIS_IS_MINE).size(13.0)))
                        .clicked()
                {
                    outcome = InspectDialogOutcome::ShowMine;
                }
                ui.add_space(12.0);
            });
            if maker.naming {
                // Decision 10 — the holder names their copy; the text is the seat's `draft` until it is
                // pressed (seeded again whenever the Plan's own name changes). S11b (S11-05).
                let id = egui::Id::new(("plan_name_copy", player_index));
                if draft.seeded.as_deref() != Some(plan.name.as_str()) {
                    draft.seeded = Some(plan.name.clone());
                    draft.buffer = plan.name.clone();
                    // The field keeps its own undo history in egui's memory, apart from the draft: a fresh
                    // draft starts with none, so undo cannot bring back text typed before it.
                    egui::text_edit::TextEditState::default().store(ui.ctx(), id);
                }
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.buffer)
                            .id(id)
                            .char_limit(crate::plan_claim::PLAN_NAME_CHARS)
                            .desired_width(300.0),
                    );
                    if ui.button(egui::RichText::new(crate::plan_claim::NAME_YOUR_COPY).size(13.0)).clicked() {
                        outcome = InspectDialogOutcome::Rename(draft.buffer.clone());
                    }
                });
                ui.add_space(8.0);
            }
            // Tier 3 S11 H3b-2 (B §3.3) — "Save to file": the file carries no name, no key and no world.
            if maker.save_to_file {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    if ui.button(egui::RichText::new(SAVE_TO_FILE).size(13.0)).clicked() {
                        outcome = InspectDialogOutcome::SaveToFile;
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if maker.save_with_name && ui.button(egui::RichText::new(crate::plan_name::SAVE_WITH_MY_NAME).size(13.0)).clicked() {
                        outcome = InspectDialogOutcome::SaveWithName;
                    }
                });
                ui.add_space(8.0);
            }

            // ASCII top-down preview — monospace label.
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("Footprint:")
                        .size(13.0)
                        .strong()
                        .color(egui::Color32::from_rgb(200, 200, 220)),
                );
            });
            ui.horizontal(|ui| {
                ui.add_space(40.0);
                ui.label(
                    egui::RichText::new(&footprint_ascii)
                        .monospace()
                        .size(14.0)
                        .color(egui::Color32::from_rgb(200, 200, 200)),
                );
            });
            ui.add_space(12.0);

            // What the Plan holds. Not what it costs: that depends on where it goes, and the ghost says.
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("Plan contents:")
                        .size(13.0)
                        .strong()
                        .color(egui::Color32::from_rgb(200, 200, 220)),
                );
            });
            for &(block_id, count) in &rows {
                let name = display_block_name(registry, block_id);
                ui.horizontal(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(format!("{count}\u{00D7} {name}"))
                            .size(13.0)
                            .color(egui::Color32::from_rgb(180, 180, 180)),
                    );
                });
            }
                });
            let footer_top = ui.cursor().top();
            if !is_creative {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.label(
                        egui::RichText::new("Where you place it decides how much of this you bring.")
                            .size(12.0)
                            .italics()
                            .color(egui::Color32::from_rgb(140, 140, 180)),
                    );
                });
            }
            ui.add_space(20.0);

            ui.horizontal(|ui| {
                let button_w = 130.0;
                let gap = 16.0;
                let centre_offset = (panel_w - (button_w * 2.0 + gap)) / 2.0;
                ui.add_space(centre_offset);
                if ui
                    .add_sized(
                        [button_w, 34.0],
                        egui::Button::new(egui::RichText::new("Close").size(15.0)),
                    )
                    .clicked()
                {
                    outcome = InspectDialogOutcome::Closed;
                }
                ui.add_space(gap);
                let place_button = egui::Button::new(
                    egui::RichText::new("Place in world")
                        .size(15.0)
                        .strong()
                        .color(if can_place {
                            egui::Color32::WHITE
                        } else {
                            egui::Color32::from_rgb(140, 140, 140)
                        }),
                )
                .fill(if can_place {
                    egui::Color32::from_rgb(80, 130, 80)
                } else {
                    egui::Color32::from_rgb(60, 60, 70)
                });
                let resp = ui.add_enabled_ui(can_place, |ui| {
                    ui.add_sized([button_w, 34.0], place_button)
                });
                if resp.inner.clicked() {
                    outcome = InspectDialogOutcome::PlaceClicked;
                }
            });
            ui.add_space(14.0);
            let footer = ui.min_rect().bottom() - footer_top;
            ui.ctx().data_mut(|d| d.insert_temp(footer_key, footer));
            let bg = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), top), egui::pos2(ui.max_rect().left() + panel_w, ui.min_rect().bottom()));
            ui.painter().set(fill, egui::Shape::rect_filled(bg, 6.0, egui::Color32::from_rgb(28, 30, 40)));
            ui.painter().set(
                frame,
                egui::Shape::rect_stroke(bg, 6.0, egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(180, 150, 80)), egui::StrokeKind::Inside),
            );
        });

    outcome
}

/// The Plan window's widest (points); a narrower view takes it less [`INSPECT_MARGIN`] each side.
const INSPECT_PANEL_W: f32 = 560.0;
/// What the Plan window keeps clear round it, top, bottom and sides (points).
const INSPECT_MARGIN: f32 = 12.0;
/// Room under the scrolling body for the survival line, the gap, the buttons and the bottom edge (points),
/// until the footer has been measured.
const INSPECT_FOOTER_H: f32 = 96.0;

// ─── Plaque dialog (Phase 12) ────────────────────────────────────────

/// Returned by `show_plaque_dialog`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaqueDialogOutcome {
    InProgress,
    Closed,
    /// Spec 25 Phase 7 — player clicked the Tip button on a specific
    /// derivation-chain link. The usize is the link's index into
    /// `plaque.chain`; the caller resolves the architect's
    /// `author_npub` and routes a sats trickle through
    /// `economy::apply_sats_payout` with `PayoutKind::PlaqueTip`.
    TipLink(usize),
    /// Tier 3 S6a (decision 10) — "Take a copy" was pressed, under what the window showed when the press
    /// began (pointer-down, or the frame of the A press). The caller takes it through `plan_copy::take_local`.
    TakeCopy(crate::plan_copy::Shown),
    /// Tier 3 S11 H2 (decision 7) — "Show this is mine" was pressed for the mark this plaque carries.
    ShowMine,
    /// Tier 3 S11 H4 (decision 12) — the host pressed "Refuse this mark" for the mark this plaque carries.
    RefuseMark,
}

/// The copy button's words (decision 10).
pub const TAKE_A_COPY: &str = "Take a copy";
/// Drawn under the copy button in a window the mouse does not reach (any seat but 0): its own controller's A.
pub const PRESS_A: &str = "Press A";
/// The joined seat's small plaque window (decision 10), its two lines. Native only (fix round, B4-B9 review: the
/// web joins nobody, so none of the joined window is in its bundle).
#[cfg(not(target_arch = "wasm32"))]
pub const JOINED_KEPT_ON_HOST: &str = "This plaque's history is kept on its host.";
#[cfg(not(target_arch = "wasm32"))]
pub const JOINED_COPIES_ON_HOST: &str = "Copies are taken on the host's own screen for now.";
/// Tier 3 S6b-1 (B8) — a joined Mirror seat's button while its read or take is open.
#[cfg(not(target_arch = "wasm32"))]
pub const TAKING_A_COPY: &str = "Taking a copy...";

/// Tier 3 S6b-1 (B8) — what a joined seat's plaque window offers: the host-only lines (a Strict seat, a seat
/// other than seat 0), or seat 0's button with its price line (the host's quote once a head has arrived, the
/// seat's own guess before), why it cannot be pressed now, and the last read's or take's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(not(target_arch = "wasm32"))]
pub enum JoinedCopy {
    HostOnly,
    Button { free: bool, blocked: Option<&'static str>, said: Option<&'static str> },
    /// Nothing until the personal window is ready and no pack action is held.
    Waiting,
}
/// The plaque window's title.
pub const PLAQUE_TITLE: &str = "Architect's Plaque";

/// What the plaque window offers below the lineage (decision 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyOffer {
    /// "Take a copy" and its price line; disabled, with its words, when the quote is blocked.
    Button(crate::plan_copy::Quote),
    /// A line in place of the button: not kept here, the keep asleep, or the browser's first player only.
    Line(&'static str),
    /// Nothing: a Spectator or a dead seat sees the lineage and no button.
    Nothing,
}

/// Where the window laid its controls out this frame (points), for the layout and click tests.
#[derive(Clone, Debug, Default)]
pub struct PlaqueRects {
    pub window: Option<egui::Rect>,
    pub copy: Option<egui::Rect>,
    pub price: Option<egui::Rect>,
    pub close: Option<egui::Rect>,
    pub tips: Vec<egui::Rect>,
    /// Tier 3 S11 H2 — the "Show this is mine" button, when offered.
    pub claim: Option<egui::Rect>,
    /// Tier 3 S11 H4 — the host's "Refuse this mark" button, when offered.
    pub refuse: Option<egui::Rect>,
    /// Whether this frame actually painted the window's offer: not egui's invisible sizing pass (a window's
    /// first-ever frame) and not a pass egui will discard (review 3 of S6a, finding 4), with the button and
    /// its price line laid out whole inside the window's clip (review of F6, finding 2: a viewport too short
    /// for the window clips them). Only then may the caller record the offer as drawn ([`painted`]), and only
    /// then does a pointer press count.
    pub painted: bool,
}

/// The plaque's text, as lines, for [`show_plaque_dialog`]. Pure so the
/// wording is tested without a screen. Never names who built anything.
///
/// * The lineage line: "From a Plan by npub1…" (the Plan's own author, short
///   form) or "A local Plan" when that author is empty, then ", after A, B"
///   for the earlier Plans in its chain.
/// * The counts line, only when `counts` is `Some` (the machine that owns the
///   world; a joined client has no table): "Built 3 times in this world." and,
///   when others descend from it, "2 more were built from it."
pub fn plaque_lines(chain: &[crate::plan::DerivationLink], counts: Option<crate::plan_builds::PlanCounts>) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some((own, earlier)) = chain.split_last() {
        let head = if own.author_npub.is_empty() {
            "A local Plan".to_string()
        } else {
            let shown = crate::display_text::short_author(&own.author_npub, 12);
            // An ellipsis only where something was cut off.
            let cut = if shown.chars().count() < crate::display_text::sanitise_line(&own.author_npub).chars().count() {
                "\u{2026}"
            } else {
                ""
            };
            format!("From a Plan by {shown}{cut}")
        };
        let after = if earlier.is_empty() {
            String::new()
        } else {
            let names: Vec<String> = earlier.iter().map(|l| crate::display_text::plan_name(&l.plan_name)).collect();
            format!(", after {}", names.join(", "))
        };
        lines.push(format!("{head}{after}"));
    }
    if let Some(c) = counts {
        if c.built > 0 {
            lines.push(if c.built == 1 {
                "Built 1 time in this world.".to_string()
            } else {
                format!("Built {} times in this world.", c.built)
            });
        }
        if c.built_from > 0 {
            let more = if c.built > 0 { " more" } else { "" };
            lines.push(if c.built_from == 1 {
                format!("1{more} was built from it.")
            } else {
                format!("{}{more} were built from it.", c.built_from)
            });
        }
    }
    lines
}

/// Is the plaque's "Tip" button drawn for `link`? Only when tips are visible AND
/// the link names an author: an unsigned link has no recipient, so the button is
/// not drawn at all (Spec "Between Worlds" §1 item 5). The drawing code calls
/// this one predicate, so a test of it is a test of what the player can reach.
pub fn tip_button_drawn(tips_visible: bool, link: &crate::plan::DerivationLink) -> bool {
    tips_visible && !link.author_npub.is_empty()
}

/// Everything the plaque window draws for one seat: the plaque's row (`None` for a plaque block with no
/// row, such as a hand-placed Mason's Mark), the tip state, and what is offered below the lineage.
pub struct PlaqueView<'a> {
    pub plaque: Option<&'a crate::plan::ArchitectPlaqueData>,
    /// The player has Charter sats enabled AND the server allows Bitcoin (and no Nostrich's Vow): the tip
    /// buttons are live, dimmed otherwise.
    pub tip_eligible: bool,
    /// [`crate::economy::sats_ui_visible`]: hides the tip buttons entirely when sats are off (review W4 S4).
    pub tips_visible: bool,
    pub procgen_source: bool,
    pub counts: Option<crate::plan_builds::PlanCounts>,
    pub offer: CopyOffer,
    /// Tier 3 S11 H2 (decision 2) — `plan_claim::maker_lines` for this plaque's design and mark.
    pub maker_lines: Vec<String>,
    /// Decision 7 — "Show this is mine" is offered to this seat.
    pub claim: bool,
    /// Tier 3 S11 H4 (decision 12) — the host's "Refuse this mark" button's words, when this seat is the host
    /// and the plaque carries a mark not already refused (native only; the web reads no marks: always `None`).
    pub refuse: Option<&'static str>,
}

/// The smallest the scrolling lineage may be (points).
const PLAQUE_MIN_SCROLL_H: f32 = 16.0;
/// The widest the plaque window's content is (points), when the seat is wide enough.
const PLAQUE_CONTENT_W: f32 = 480.0;
/// The window frame's width round its content (points).
const PLAQUE_MARGIN_W: f32 = 24.0;
/// How far inside its seat the plaque window is kept (points).
const PLAQUE_EDGE: f32 = 4.0;

/// Room the window's title bar, frame, copy button, its lines and Close take round the scrolling lineage
/// (points), from the style `ctx` draws with: each control is as tall as its text and padding or
/// `interact_size.y`, whichever is more (44 points on a phone), with an item gap between each.
fn plaque_chrome_height(ctx: &egui::Context) -> f32 {
    let style = ctx.global_style();
    let spacing = &style.spacing;
    let line = |size: f32| ctx.fonts_mut(|f| f.row_height(&egui::FontId::proportional(size)));
    let frame = egui::Frame::window(&style);
    let heading = line(style.text_styles.get(&egui::TextStyle::Heading).map_or(20.0, |f| f.size));
    let title_bar = heading.max(spacing.interact_size.y) + frame.inner_margin.sum().y + frame.stroke.width;
    let control = (line(15.0) + 2.0 * spacing.button_padding.y).max(spacing.interact_size.y);
    // The copy button and Close; the price line and "Press A" under it; the spaces the code adds.
    let lines = 2.0 * line(12.0);
    let gaps = 6.0 * spacing.item_spacing.y + 6.0 + 10.0;
    frame.total_margin().sum().y + title_bar + 2.0 * control + lines + gaps + 6.0
}

/// What a frame drawn with `offer` paints for the seat to buy: the live button's quote, or nothing (a line,
/// nothing at all, or a disabled button). The caller keeps it for the next frame's `painted`.
pub fn painted(offer: &CopyOffer) -> Option<crate::plan_copy::Shown> {
    match offer {
        CopyOffer::Button(quote) if quote.blocked.is_none() => Some(quote.shown()),
        _ => None,
    }
}

/// Render the Architect's Plaque window (Phase 12; Spec 25 Phase 7's tips; Tier 3 S6a decision 10's copy).
///
/// Laid out as the Hearth window is (`hearth_ui::window_placement`): the seat's viewport, in physical
/// pixels, is converted to points with `ctx.pixels_per_point()`, and the window is kept inside it. The
/// lineage scrolls; the copy button, its line and Close sit below it, so a long lineage or a short seat
/// never pushes them out.
///
/// **The mouse is seat 0's** (Spec 05): every other seat's window ignores the pointer, Close, the tip
/// controls and the copy button alike; its button is drawn with "Press A" and its own controller acts
/// (the caller's). `press` is the seat's pointer-down record ([`crate::player_slot::PlayerSlot::plaque_press`]
/// for this plaque): the offer the seat was shown when the press began on the button, used when egui
/// reports the click on release. `painted` is the live button this window painted in its previous frame
/// ([`painted`], the caller's [`crate::player_slot::PlayerSlot::plaque_drawn`]): what the seat saw when it
/// pressed. A press is recorded only on its down edge, as `painted`; a click whose down and up come in one
/// frame takes `painted`; with nothing painted, neither buys (review 2 of S6a: never this frame's fresh
/// quote, and never a button that came back under a held pointer).
///
/// Returns the outcome and where its controls were laid out ([`PlaqueRects`], with whether the frame painted
/// the offer).
pub fn show_plaque_dialog(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    view: &PlaqueView<'_>,
    press: &mut Option<crate::plan_copy::Shown>,
    painted: Option<crate::plan_copy::Shown>,
) -> (PlaqueDialogOutcome, PlaqueRects) {
    let pointer = player_index == 0;
    let (centre, seat) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new(("plaque_overlay", player_index)),
    ))
    .rect_filled(seat, 0.0, egui::Color32::from_rgba_premultiplied(0, 0, 0, 180));
    // A little inside the seat: the window's frame stroke is drawn just outside its laid-out size.
    let bounds = seat.shrink(PLAQUE_EDGE);

    let content_w = (bounds.width() - PLAQUE_MARGIN_W).clamp(1.0, PLAQUE_CONTENT_W);
    let scroll_h = (bounds.height() - plaque_chrome_height(ctx)).max(PLAQUE_MIN_SCROLL_H);
    let lines = view.plaque.map(|p| plaque_lines(&p.chain, view.counts)).unwrap_or_default();
    // A control the pointer may not reach senses hover only: no press on it can ever act.
    let sense = if pointer { egui::Sense::click() } else { egui::Sense::hover() };
    let mut outcome = PlaqueDialogOutcome::InProgress;
    let mut rects = PlaqueRects::default();

    let shown = egui::Window::new(
        egui::RichText::new(format!("\u{1F3DB} {PLAQUE_TITLE}")).color(egui::Color32::from_rgb(230, 200, 120)),
    )
    .id(egui::Id::new(("plaque_dialog", player_index)))
    // The first painted frame is the offer at full strength, never a fade from nothing (review 3 of S6a).
    .fade_in(false)
    .resizable(false)
    .collapsible(false)
    .interactable(pointer)
    .pivot(egui::Align2::CENTER_CENTER)
    .fixed_pos(centre)
    .constrain_to(bounds)
    .max_width(content_w + PLAQUE_MARGIN_W)
    .max_height(bounds.height())
    .show(ctx, |ui| {
        ui.set_min_width(content_w.min(300.0));
        ui.set_max_width(content_w);
        egui::ScrollArea::vertical()
            .id_salt(("plaque_lineage", player_index))
            .max_height(scroll_h)
            .min_scrolled_height(PLAQUE_MIN_SCROLL_H.min(scroll_h))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if let Some(plaque) = view.plaque {
                    draw_lineage(ui, plaque, view, &lines, sense, &mut outcome, &mut rects);
                }
            });
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            // Painted this frame, not sized: egui lays a window's first-ever frame out in an invisible sizing pass.
            let shown_now = !ui.is_sizing_pass() && ui.is_visible();
            // And whole: a rect the window's clip cuts (a viewport too short for the window) was not seen in
            // full, so the offer is not painted (review of F6, finding 2). Checked once the rects are laid out.
            let whole = |ui: &egui::Ui, r: &[egui::Rect]| shown_now && r.iter().all(|r| ui.clip_rect().contains_rect(*r));
            match view.offer {
                CopyOffer::Button(quote) => {
                    let enabled = quote.blocked.is_none();
                    let button = egui::Button::new(egui::RichText::new(TAKE_A_COPY).size(15.0)).sense(sense);
                    let resp = ui.add_enabled(enabled, button);
                    let line = match quote.blocked {
                        Some(refusal) => refusal.words(),
                        None => quote.price_line(),
                    };
                    let price = ui.label(egui::RichText::new(line).size(12.0).color(egui::Color32::from_rgb(200, 200, 220))).rect;
                    (rects.copy, rects.price) = (Some(resp.rect), Some(price));
                    // Only now, with the button and its price laid out: both painted, and both whole.
                    rects.painted = whole(ui, &[resp.rect, price]);
                    if pointer && enabled && rects.painted {
                        // What the seat saw when it pressed: the live button painted in the previous frame,
                        // never this frame's quote (review 2 of S6a). A click whose down and up came in one
                        // frame has no recorded press and takes that (review of S6a, finding 8). A press is
                        // recorded only on its down edge: one whose record was dropped on a frame with no
                        // live button stays dropped when the button comes back under the held pointer, and
                        // its release buys nothing.
                        let down_now = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
                        if resp.clicked() {
                            if let Some(at_down) = press.take().or(if down_now { painted } else { None }) {
                                outcome = PlaqueDialogOutcome::TakeCopy(at_down);
                            }
                        } else if resp.is_pointer_button_down_on() {
                            if down_now {
                                *press = painted;
                            }
                        } else {
                            *press = None;
                        }
                    } else {
                        *press = None;
                    }
                    if !pointer {
                        ui.label(egui::RichText::new(PRESS_A).size(12.0).italics().weak());
                    }
                }
                CopyOffer::Line(words) => {
                    *press = None;
                    let price = ui.label(egui::RichText::new(words).size(12.0).italics().color(egui::Color32::from_rgb(200, 200, 220))).rect;
                    rects.price = Some(price);
                    rects.painted = whole(ui, &[price]);
                }
                CopyOffer::Nothing => {
                    *press = None;
                    rects.painted = shown_now;
                }
            }
            ui.add_space(10.0);
            let close = ui.add_sized([120.0, 32.0], egui::Button::new(egui::RichText::new("Close").size(15.0)).sense(sense));
            rects.close = Some(close.rect);
            if pointer && close.clicked() {
                outcome = PlaqueDialogOutcome::Closed;
            }
        });
    });
    rects.window = shown.map(|r| r.response.rect);
    (outcome, rects)
}

/// The plaque's lineage, its tip controls (only reachable by the pointer seat) and its counts.
fn draw_lineage(
    ui: &mut egui::Ui,
    plaque: &crate::plan::ArchitectPlaqueData,
    view: &PlaqueView<'_>,
    lines: &[String],
    sense: egui::Sense,
    outcome: &mut PlaqueDialogOutcome,
    rects: &mut PlaqueRects,
) {
    ui.vertical_centered(|ui| {
        let mode_label = match plaque.authored_in.as_str() {
            "creative" => "Original plan authored in Creative",
            _ => "Original plan authored in Survival",
        };
        ui.label(egui::RichText::new(mode_label).size(12.0).italics().color(egui::Color32::from_rgb(170, 170, 200)));
        if view.procgen_source {
            // Spec 27 Phase 8 — surface the procgen origin so a villager-village build reads as
            // procedurally sampled rather than player-built.
            ui.label(egui::RichText::new("Sampled by village procgen").size(12.0).italics().color(egui::Color32::from_rgb(170, 200, 170)));
        }
        if let Some(credit) = plaque.builder_credit.as_ref() {
            // Spec 26 — Builder NPC credit. Reads as "Built by {villager} of {village} for {commissioner}".
            let village_clause = credit
                .village_name
                .as_deref()
                .map(|n| format!(" of {}", crate::display_text::sanitise_line(n)))
                .unwrap_or_default();
            let commissioner = if credit.commissioner_npub.is_empty() {
                "an unsigned commissioner".to_string()
            } else {
                // By characters, never by byte index: a hand-made save's commissioner line can hold a
                // multibyte character.
                format!("{}…", crate::display_text::short_author(&credit.commissioner_npub, 12))
            };
            ui.label(
                egui::RichText::new(format!(
                    "Built by {}{village_clause} for {commissioner}",
                    crate::display_text::sanitise_line(&credit.villager_name)
                ))
                .size(12.0)
                .italics()
                .color(egui::Color32::from_rgb(170, 200, 170)),
            );
        }
        // Living world Tier 2 S4 — the lineage and, on the machine that owns the world, how often it has
        // been built. Never who built.
        for line in lines {
            ui.label(egui::RichText::new(line.as_str()).size(12.0).color(egui::Color32::from_rgb(200, 200, 220)));
        }
        // Tier 3 S11 H2 (decision 2) — the mark as two words, who drew the design here, who holds this mark.
        for line in &view.maker_lines {
            ui.label(egui::RichText::new(line.as_str()).size(12.0).color(egui::Color32::from_rgb(200, 200, 220)));
        }
        if view.claim {
            // Decision 7 — only a signed-in seat is offered it, and only seat 0 signs in: the pointer's.
            let resp = ui.add(egui::Button::new(egui::RichText::new(crate::plan_claim::SHOW_THIS_IS_MINE).size(12.0)).sense(sense));
            rects.claim = Some(resp.rect);
            if sense.senses_click() && resp.clicked() {
                *outcome = PlaqueDialogOutcome::ShowMine;
            }
        }
        if let Some(words) = view.refuse {
            let resp = ui.add(egui::Button::new(egui::RichText::new(words).size(12.0)).sense(sense));
            rects.refuse = Some(resp.rect);
            if sense.senses_click() && resp.clicked() {
                *outcome = PlaqueDialogOutcome::RefuseMark;
            }
        }
        ui.add_space(8.0);
    });
    ui.label(egui::RichText::new("Derivation chain:").size(13.0).strong().color(egui::Color32::from_rgb(200, 200, 220)));
    for (i, link) in plaque.chain.iter().enumerate() {
        let arrow = if i == plaque.chain.len() - 1 {
            "\u{25CF}" // bullet for current
        } else {
            "\u{25CB}" // hollow circle for ancestor
        };
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.label(
                egui::RichText::new(format!("{arrow}  {}", crate::display_text::plan_name(&link.plan_name)))
                    .size(14.0)
                    .strong()
                    .color(egui::Color32::from_rgb(220, 220, 220)),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(36.0);
            let author = if link.author_npub.is_empty() {
                "(unsigned)".to_string()
            } else {
                format!("{}…", crate::display_text::short_author(&link.author_npub, 12))
            };
            ui.label(egui::RichText::new(author).size(12.0).italics().color(egui::Color32::from_rgb(160, 160, 180)));
            // Spec 25 Phase 7 — per-architect tip button. Not drawn at all for an unsigned link (no
            // recipient address, so no mark can ever reach it; B §1 item 5) or when tips are hidden;
            // dimmed when the player can't send sats (Charter / server-policy off).
            if !tip_button_drawn(view.tips_visible, link) {
                return;
            }
            let btn = egui::Button::new(egui::RichText::new("Tip 1 sat").size(11.0)).sense(sense);
            let resp = ui.add_enabled(view.tip_eligible, btn);
            rects.tips.push(resp.rect);
            if sense.senses_click() && resp.clicked() {
                *outcome = PlaqueDialogOutcome::TipLink(i);
            }
            if !view.tip_eligible {
                resp.on_hover_text("Bitcoin disabled for this account / server.");
            }
        });
    }
}

/// The joined seat's small plaque window (decision 10): never the lineage dialog, since a joiner's own
/// plaque rows are generated guesses the host does not correct. The title, two lines and Close; no
/// button, and nothing in it reaches a copy. Laid out as the plaque window is; the pointer is seat 0's.
#[cfg(not(target_arch = "wasm32"))]
pub fn show_joined_plaque_window(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    offer: JoinedCopy,
) -> (PlaqueDialogOutcome, PlaqueRects) {
    let pointer = player_index == 0;
    let (centre, seat) = crate::hearth_ui::window_placement(viewport, ctx.pixels_per_point());
    let bounds = seat.shrink(PLAQUE_EDGE);
    let content_w = (bounds.width() - PLAQUE_MARGIN_W).clamp(1.0, 360.0);
    let sense = if pointer { egui::Sense::click() } else { egui::Sense::hover() };
    let mut outcome = PlaqueDialogOutcome::InProgress;
    let mut rects = PlaqueRects::default();
    let shown = egui::Window::new(format!("\u{1F3DB} {PLAQUE_TITLE}"))
        .id(egui::Id::new(("plaque_joined", player_index)))
        .resizable(false)
        .collapsible(false)
        .interactable(pointer)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .constrain_to(bounds)
        .max_width(content_w + PLAQUE_MARGIN_W)
        .show(ctx, |ui| {
            ui.set_max_width(content_w);
            ui.vertical_centered(|ui| {
                ui.label(JOINED_KEPT_ON_HOST);
                match offer {
                    JoinedCopy::HostOnly => {
                        ui.label(JOINED_COPIES_ON_HOST);
                    }
                    JoinedCopy::Waiting => {}
                    JoinedCopy::Button { free, blocked, said } => {
                        ui.add_space(6.0);
                        let text = if blocked == Some(TAKING_A_COPY) { TAKING_A_COPY } else { TAKE_A_COPY };
                        let button = egui::Button::new(egui::RichText::new(text).size(15.0)).sense(sense);
                        let resp = ui.add_enabled(blocked.is_none(), button);
                        let price = if free { crate::plan_copy::FREE_HERE } else { crate::plan_copy::COSTS_ONE_PAPER };
                        let line = blocked.filter(|b| *b != TAKING_A_COPY).or(said).unwrap_or(price);
                        let price = ui.label(egui::RichText::new(line).size(12.0).color(egui::Color32::from_rgb(200, 200, 220))).rect;
                        (rects.copy, rects.price) = (Some(resp.rect), Some(price));
                        rects.painted = !ui.is_sizing_pass() && ui.is_visible();
                        // Fix round (B4-B9 review; plan §5.1): the read is asked on the pointer's DOWN edge, once (a
                        // press asks for the host's quote, it buys nothing); the release that follows asks nothing.
                        let down_now = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
                        if pointer && blocked.is_none() && rects.painted && down_now && (resp.is_pointer_button_down_on() || resp.clicked()) {
                            outcome = PlaqueDialogOutcome::TakeCopy(crate::plan_copy::Shown { marker: [0; 32], mark: None, free });
                        }
                        if !pointer {
                            ui.label(egui::RichText::new(PRESS_A).size(12.0).italics().weak());
                        }
                    }
                }
                ui.add_space(8.0);
                let close = ui.add(egui::Button::new("Close").sense(sense));
                rects.close = Some(close.rect);
                if pointer && close.clicked() {
                    outcome = PlaqueDialogOutcome::Closed;
                }
            });
        });
    rects.window = shown.map(|r| r.response.rect);
    (outcome, rects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;
    use crate::plan::{CapturedCell, PlanData};

    fn plan_with_cells(cells: Vec<CapturedCell>) -> PlanData {
        let mut p = PlanData::debug_3x3_stone();
        p.cells = cells;
        p
    }

    /// S11b G3b (F1) — the "Name your copy" draft belongs to one sign-in: the same persona signed out and in
    /// again (A, out, A, with no frame between seeing the sign-out) finds a fresh draft; the same sign-in and slot
    /// keeps it.
    #[test]
    fn a_name_draft_does_not_survive_a_sign_out_and_back_in() {
        use crate::persona_bound::Stamp;
        let a = Some([7u8; 32]);
        let mut held = None;
        NameDraft::for_window(&mut held, Stamp::of(0, a, 5), 3).buffer = "Secret den".into();
        assert_eq!(NameDraft::for_window(&mut held, Stamp::of(0, a, 5), 3).buffer, "Secret den", "the same sign-in keeps it");
        assert_eq!(NameDraft::for_window(&mut held, Stamp::of(0, a, 7), 3).buffer, "", "A, signed out, A again: a fresh draft");
    }

    /// Where `label` was drawn, and the clip it was drawn under.
    fn drawn(output: &egui::FullOutput, label: &str) -> Option<(egui::Rect, egui::Rect)> {
        fn walk(shape: &egui::epaint::Shape, clip: egui::Rect, label: &str, out: &mut Option<(egui::Rect, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == label && out.is_none() => {
                    *out = Some((t.galley.rect.translate(t.pos.to_vec2()), clip));
                }
                egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, label, out)),
                _ => {}
            }
        }
        let mut out = None;
        output.shapes.iter().for_each(|c| walk(&c.shape, c.clip_rect, label, &mut out));
        out
    }

    /// Device check 2026-12-11: the Railway Station's contents ran out of the Plan window on a 1,028-pixel-tall
    /// window, and Close and Place in world went with them. The list scrolls; the buttons stay in the frame
    /// and on the screen, on a desktop window and on phones.
    #[test]
    fn the_plan_windows_buttons_stay_inside_its_frame_and_the_screen() {
        let plan = crate::station_plan::railway_station_plan();
        let registry = BlockRegistry::new();
        let inventory = crate::inventory::Inventory::new();
        let maker = InspectMaker { lines: vec!["Drawn here.".into()], save_to_file: true, ..Default::default() };
        for (screen, ppp, phone) in [
            (egui::vec2(1920.0, 1028.0), 1.0, false),
            (egui::vec2(1280.0, 720.0), 1.0, false),
            (egui::vec2(800.0, 360.0), 3.0, true),
            (egui::vec2(412.0, 915.0), 2.625, true),
        ] {
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style_for(&ctx, phone);
            ctx.set_pixels_per_point(ppp);
            let viewport = crate::screen::ViewportRect::full((screen.x * ppp) as u32, (screen.y * ppp) as u32);
            let mut draft = NameDraft { for_whom: (crate::persona_bound::Stamp::of(0, None, 0), 0), seeded: None, buffer: String::new() };
            let mut output = egui::FullOutput::default();
            for _ in 0..10 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() };
                output = ctx.run(input, |ctx| {
                    let _ = show_inspect_dialog(ctx, &viewport, 0, &plan, &inventory, false, &registry, &maker, &mut draft);
                });
            }
            let panel = ctx.memory(|m| m.area_rect(egui::Id::new(("plan_inspect", 0usize)))).expect("drawn");
            let shown = egui::Rect::from_min_size(egui::Pos2::ZERO, screen);
            assert!(shown.contains_rect(panel), "{screen:?}: the window {panel:?} is off the screen");
            for label in ["Close", "Place in world"] {
                let (text, clip) = drawn(&output, label).unwrap_or_else(|| panic!("{screen:?}: no {label:?}"));
                assert!(panel.contains_rect(text) && clip.contains_rect(text), "{screen:?}: {label:?} {text:?} is outside the window {panel:?}");
                assert!(shown.contains_rect(text), "{screen:?}: {label:?} {text:?} is off the screen");
            }
            // On a short phone the heading is further down the scrolling body; a desktop window shows it.
            if screen.y >= 700.0 {
                assert!(drawn(&output, "Plan contents:").is_some(), "{screen:?}: the list's heading shows");
            }
        }
    }

    #[test]
    fn material_summary_aggregates_single_block() {
        let plan = PlanData::debug_3x3_stone();
        let s = material_summary(&plan);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0], (block::STONE, 9));
    }

    fn plaque_link(name: &str, author: &str) -> crate::plan::DerivationLink {
        crate::plan::DerivationLink {
            author_npub: author.to_string(),
            plan_name: name.to_string(),
            license: crate::plan::PlanLicense::default(),
            captured_at: 0,
            plan_hash: [0; 32],
        }
    }

    #[test]
    fn plaque_lines_name_the_lineage_and_never_a_builder() {
        let own = plaque_link("Tower", "");
        // An empty author reads as a local Plan.
        assert_eq!(plaque_lines(std::slice::from_ref(&own), None), vec!["A local Plan"]);
        // A named author is shown short, with the earlier Plans after it.
        let npub = "npub1abcdefghijklmnopqrstuvwxyz";
        let chain = [plaque_link("Hut", npub), plaque_link("Cabin", ""), plaque_link("Tower", npub)];
        assert_eq!(
            plaque_lines(&chain, None),
            vec!["From a Plan by npub1abcdefg\u{2026}, after Hut, Cabin"]
        );
        assert!(plaque_lines(&[], None).is_empty());
        // A short author is shown whole, with no ellipsis.
        assert_eq!(plaque_lines(&[plaque_link("Hut", "npub1abc")], None), vec!["From a Plan by npub1abc"]);
    }

    #[test]
    fn a_hidden_character_in_a_plan_name_or_author_never_reaches_the_plaque_lines() {
        // From a save or the wire: bidi override, newline, zero-width and isolate
        // characters, among the first 12 characters of the author and in the names.
        let author = "npub1\u{202E}ab\ncd\u{200B}ef\u{2066}ghijklmnop";
        let chain = [plaque_link("Ha\u{202E}ll\n", ""), plaque_link("To\u{200F}wer", author)];
        let lines = plaque_lines(&chain, None);
        assert_eq!(lines, vec!["From a Plan by npub1abcdefg\u{2026}, after Hall"]);
        for line in &lines {
            assert!(
                !line.chars().any(|c| c.is_control() || ('\u{200B}'..='\u{200F}').contains(&c) || ('\u{202A}'..='\u{202E}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c)),
                "no hidden character reaches the displayed line: {line:?}"
            );
        }
        // The drawing code's author helper (credit, chain and Bell lines) agrees.
        assert_eq!(crate::display_text::short_author(author, 12), "npub1abcdefg");
    }

    #[test]
    fn plaque_counts_use_singular_and_plural_forms_and_are_absent_for_a_joiner() {
        use crate::plan_builds::PlanCounts;
        let chain = [plaque_link("Tower", "")];
        // No table (a joined client): the lineage only.
        assert_eq!(plaque_lines(&chain, None).len(), 1);
        let one = plaque_lines(&chain, Some(PlanCounts { built: 1, built_from: 1 }));
        assert_eq!(one[1], "Built 1 time in this world.");
        assert_eq!(one[2], "1 more was built from it.");
        let many = plaque_lines(&chain, Some(PlanCounts { built: 3, built_from: 2 }));
        assert_eq!(many[1], "Built 3 times in this world.");
        assert_eq!(many[2], "2 more were built from it.");
        // A plaque from before the counts: no "Built 0 times".
        assert_eq!(plaque_lines(&chain, Some(PlanCounts::default())).len(), 1);
        let only_from = plaque_lines(&chain, Some(PlanCounts { built: 0, built_from: 2 }));
        assert_eq!(only_from[1], "2 were built from it.");
    }

    #[test]
    fn plaque_dialog_outcome_tip_link_variant_carries_index() {
        // Spec 25 Phase 7 — TipLink(usize) variant carries the chain
        // index. Compile-time + equality guards.
        let a = PlaqueDialogOutcome::TipLink(2);
        let b = PlaqueDialogOutcome::TipLink(2);
        assert_eq!(a, b);
        let c = PlaqueDialogOutcome::TipLink(5);
        assert_ne!(a, c);
        // Closed + InProgress are distinct from TipLink.
        assert_ne!(a, PlaqueDialogOutcome::Closed);
        assert_ne!(a, PlaqueDialogOutcome::InProgress);
    }

    #[test]
    fn material_summary_aggregates_multiple_blocks_sorted_by_count() {
        let cells = vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::DIRT, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: block::STONE, meta: 0 },
            CapturedCell { rx: 0, ry: 0, rz: 1, block_id: block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 1, block_id: block::STONE, meta: 0 },
        ];
        let plan = plan_with_cells(cells);
        let s = material_summary(&plan);
        assert_eq!(s, vec![(block::STONE, 3), (block::DIRT, 1)]);
    }

    #[test]
    fn material_summary_handles_empty_plan() {
        let plan = plan_with_cells(Vec::new());
        let s = material_summary(&plan);
        assert!(s.is_empty());
    }

    #[test]
    fn display_block_name_strips_namespace_and_title_cases() {
        let reg = BlockRegistry::new();
        assert_eq!(display_block_name(&reg, block::STONE), "Stone");
        assert_eq!(display_block_name(&reg, block::OAK_PLANKS), "Oak Planks");
    }

    #[test]
    fn display_block_name_handles_underscore_words() {
        let reg = BlockRegistry::new();
        // BLUEPRINT_PAPER → "Blueprint Paper" (HP-0 historical-naming override).
        assert_eq!(display_block_name(&reg, block::BLUEPRINT_PAPER), "Blueprint Paper");
    }

    // ─── Spec 24 Phase 7 — Inspect dialog pure helpers ──────────────

    #[test]
    fn ascii_footprint_renders_filled_3x3() {
        // debug_3x3_stone has stone at every (rx, 0, rz) for rx,rz ∈ 0..3.
        let plan = PlanData::debug_3x3_stone();
        let ascii = ascii_footprint(&plan);
        assert_eq!(ascii, "###\n###\n###");
    }

    #[test]
    fn ascii_footprint_renders_L_shape() {
        // Build an L-shape:
        //   #.
        //   #.
        //   ##
        let cells = vec![
            CapturedCell { rx: 0, ry: 0, rz: 0, block_id: block::STONE, meta: 0 },
            CapturedCell { rx: 1, ry: 0, rz: 0, block_id: block::STONE, meta: 0 },
            CapturedCell { rx: 2, ry: 0, rz: 0, block_id: block::STONE, meta: 0 },
            CapturedCell { rx: 2, ry: 0, rz: 1, block_id: block::STONE, meta: 0 },
        ];
        let mut plan = plan_with_cells(cells);
        plan.width = 3;
        plan.depth = 2;
        let ascii = ascii_footprint(&plan);
        assert_eq!(ascii, "#.\n#.\n##");
    }

    #[test]
    fn ascii_footprint_handles_zero_dimensions() {
        let mut plan = plan_with_cells(Vec::new());
        plan.width = 0;
        plan.depth = 0;
        assert_eq!(ascii_footprint(&plan), "");
    }

    fn inventory_with_blocks(pairs: &[(BlockId, u32)]) -> crate::inventory::Inventory {
        let mut inv = crate::inventory::Inventory::new();
        for &(bid, n) in pairs {
            // ItemStack count is u8; split into multiple stacks if >64.
            let mut remaining = n;
            while remaining > 0 {
                let take = remaining.min(64) as u8;
                let _ = inv.add_item(crate::item::ItemStack::new_block(bid, take));
                remaining -= take as u32;
            }
        }
        inv
    }

    /// [D] (S3, review of C3b, 2026-11-18): Inspect offers "Place in world" to whoever holds the Plan, whatever
    /// their bag holds. A nine-stone Plan with an empty bag (or three stones) is offered.
    #[test]
    fn inspect_offers_the_ghost_whatever_the_bag_holds() {
        let plan = PlanData::debug_3x3_stone();
        for stones in [0u32, 3, 9] {
            let inv = inventory_with_blocks(&[(block::STONE, stones)]);
            assert!(inspect_place_enabled(&plan, &inv, false), "{stones} stones in the bag");
        }
    }

    /// The quote is the destination's own list, in block-id order, in short UK English, labelled as the initial
    /// lock; an empty list says so. The whole rendered line is pinned (Stone, then Dirt).
    #[test]
    fn the_ghost_quote_names_the_destinations_list() {
        let reg = BlockRegistry::new();
        assert_eq!(ghost_price_line(&[], &reg), "Locks nothing from your bag at the start.");
        // Block-id order and a zero count is not asked for.
        let rows = [(block::STONE, 3u32), (block::DIRT, 1u32), (block::OAK_PLANKS, 0u32)];
        assert_eq!(ghost_price_line(&rows, &reg), "Locks at the start: 3\u{00D7} Stone, 1\u{00D7} Dirt.");
        assert!(block::STONE < block::DIRT, "the pinned order is block-id order");
    }

    // ─── Tier 3 S6a decision 10: the plaque window ──────────────────────

    use crate::plan_copy::{CopyRefusal, Quote, Shown};

    fn link(name: &str, npub: &str) -> crate::plan::DerivationLink {
        crate::plan::DerivationLink {
            author_npub: npub.to_string(),
            plan_name: name.to_string(),
            license: Default::default(),
            captured_at: 0,
            plan_hash: [7; 32],
        }
    }

    fn plaque_of(links: usize) -> crate::plan::ArchitectPlaqueData {
        crate::plan::ArchitectPlaqueData {
            mark: None,
            chain: (0..links).map(|i| link(&format!("Design {i}"), "npub1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq")).collect(),
            authored_in: "survival".into(),
            builder_credit: None,
        }
    }

    fn quote(marker: u8, free: bool) -> Quote {
        Quote { marker: [marker; 32], mark: None, free, blocked: None }
    }

    /// One plaque window frame in a bare egui context of a 1280 x 720 pixel screen at `ppp` points per
    /// pixel, with `events`; `press` is the seat's pointer-down record, carried between frames.
    struct Rig {
        ctx: egui::Context,
        ppp: f32,
        press: Option<Shown>,
        /// The live button the last frame painted ([`painted`]), as the game keeps it.
        painted: Option<Shown>,
    }

    impl Rig {
        fn new(ppp: f32) -> Self {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            Self { ctx, ppp, press: None, painted: None }
        }

        fn frame(&mut self, viewport: &crate::screen::ViewportRect, seat: usize, view: &PlaqueView<'_>, events: Vec<egui::Event>) -> (PlaqueDialogOutcome, PlaqueRects) {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0 / self.ppp, 720.0 / self.ppp));
            let mut out = (PlaqueDialogOutcome::InProgress, PlaqueRects::default());
            let (press, painted_before) = (&mut self.press, self.painted);
            let _ = self.ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
                out = show_plaque_dialog(ctx, viewport, seat, view, press, painted_before);
            });
            // As the driver records it (`plaque_game`): only an offer this frame painted.
            self.painted = painted(&view.offer).filter(|_| out.1.painted);
            out
        }

        /// Settle the window's sizing frames, then press and release the primary button at the point
        /// `at` picks from the drawn rects, with `between` changing the view between down and up.
        fn click(
            &mut self,
            viewport: &crate::screen::ViewportRect,
            seat: usize,
            down: &PlaqueView<'_>,
            up: &PlaqueView<'_>,
            at: impl Fn(&PlaqueRects) -> egui::Rect,
        ) -> PlaqueDialogOutcome {
            let mut rects = PlaqueRects::default();
            for _ in 0..4 {
                rects = self.frame(viewport, seat, down, vec![]).1;
            }
            let p = at(&rects).center();
            let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut outcomes = vec![self.frame(viewport, seat, down, vec![egui::Event::PointerMoved(p)]).0];
            outcomes.push(self.frame(viewport, seat, down, vec![egui::Event::PointerMoved(p), button(true)]).0);
            outcomes.push(self.frame(viewport, seat, up, vec![egui::Event::PointerMoved(p)]).0);
            outcomes.push(self.frame(viewport, seat, up, vec![egui::Event::PointerMoved(p), button(false)]).0);
            outcomes.into_iter().find(|o| *o != PlaqueDialogOutcome::InProgress).unwrap_or(PlaqueDialogOutcome::InProgress)
        }
    }

    fn view<'a>(plaque: Option<&'a crate::plan::ArchitectPlaqueData>, offer: CopyOffer) -> PlaqueView<'a> {
        PlaqueView { plaque, tip_eligible: true, tips_visible: true, procgen_source: false, counts: None, offer, maker_lines: Vec::new(), claim: false, refuse: None }
    }

    fn seats() -> Vec<crate::screen::ViewportRect> {
        crate::screen::compute_screen_layout(2, 1280, 720).into_iter().map(|s| s.viewport).collect()
    }

    /// Decision 10 — the mouse is seat 0's: a press on seat 1's copy button, its Close and its tip control
    /// changes nothing, and the same presses in seat 0's window act. The press is taken under the quote
    /// shown at pointer-down.
    #[test]
    fn a_pointer_press_acts_only_in_seat_zeros_plaque_window() {
        let plaque = plaque_of(2);
        let v = view(Some(&plaque), CopyOffer::Button(quote(1, false)));
        for (seat, viewport) in seats().iter().enumerate() {
            let copy = Rig::new(1.0).click(viewport, seat, &v, &v, |r| r.copy.unwrap());
            let close = Rig::new(1.0).click(viewport, seat, &v, &v, |r| r.close.unwrap());
            let tip = Rig::new(1.0).click(viewport, seat, &v, &v, |r| r.tips[0]);
            if seat == 0 {
                assert_eq!(copy, PlaqueDialogOutcome::TakeCopy(quote(1, false).shown()));
                assert_eq!(close, PlaqueDialogOutcome::Closed);
                assert_eq!(tip, PlaqueDialogOutcome::TipLink(0));
            } else {
                assert_eq!((copy, close, tip), (PlaqueDialogOutcome::InProgress, PlaqueDialogOutcome::InProgress, PlaqueDialogOutcome::InProgress),
                    "seat {seat}'s window ignores the pointer");
            }
        }
    }

    /// Decision 9 — a click begun on one quote and released on another is taken under the first: the rule
    /// then answers `LookAgain` (its own test). Both kinds of change: the price, and the design.
    #[test]
    fn a_click_is_taken_under_the_quote_shown_at_pointer_down() {
        let plaque = plaque_of(1);
        let full = crate::screen::ViewportRect::full(1280, 720);
        for (down, up) in [(quote(1, true), quote(1, false)), (quote(1, false), quote(2, false)), (quote(1, false), quote(1, true))] {
            let out = Rig::new(1.0).click(&full, 0, &view(Some(&plaque), CopyOffer::Button(down)), &view(Some(&plaque), CopyOffer::Button(up)), |r| r.copy.unwrap());
            assert_eq!(out, PlaqueDialogOutcome::TakeCopy(down.shown()), "{down:?} then {up:?}");
        }
    }

    /// Review of S6a, finding 8 — a quick click whose down and up reach egui in one frame (no frame recorded a
    /// press) is not lost: it buys under the quote drawn in that frame.
    #[test]
    fn a_click_whose_down_and_up_come_in_one_frame_takes_that_frames_quote() {
        let plaque = plaque_of(1);
        let full = crate::screen::ViewportRect::full(1280, 720);
        let q = quote(3, false);
        let v = view(Some(&plaque), CopyOffer::Button(q));
        let mut rig = Rig::new(1.0);
        let mut rects = PlaqueRects::default();
        for _ in 0..4 {
            rects = rig.frame(&full, 0, &v, vec![]).1;
        }
        let p = rects.copy.expect("the button").center();
        rig.frame(&full, 0, &v, vec![egui::Event::PointerMoved(p)]);
        let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let (out, _) = rig.frame(&full, 0, &v, vec![button(true), button(false)]);
        assert_eq!(out, PlaqueDialogOutcome::TakeCopy(q.shown()), "one frame's click buys under that frame's quote");
        assert_eq!(rig.press, None, "and leaves no press behind");

        // A press begun on quote 3, whose button then goes for a frame (a line, then a blocked button), and
        // comes back under quote 4 while the pointer is still held: no down edge, so no press is recorded,
        // neither on the frame it comes back nor on one more held frame, and the release buys nothing
        // (review 2 of S6a).
        let later = quote(4, false);
        let blocked = Quote { blocked: Some(CopyRefusal::NoPaper), ..later };
        for gone in [CopyOffer::Line(CopyRefusal::NotKept.words()), CopyOffer::Button(blocked)] {
            let mut rig = Rig::new(1.0);
            for _ in 0..4 {
                rig.frame(&full, 0, &v, vec![]);
            }
            rig.frame(&full, 0, &v, vec![egui::Event::PointerMoved(p)]);
            rig.frame(&full, 0, &v, vec![egui::Event::PointerMoved(p), button(true)]);
            assert_eq!(rig.press, Some(q.shown()), "{gone:?}: the press is recorded");
            rig.frame(&full, 0, &view(Some(&plaque), gone), vec![egui::Event::PointerMoved(p)]);
            let back = view(Some(&plaque), CopyOffer::Button(later));
            for held in 0..2 {
                let (out, _) = rig.frame(&full, 0, &back, vec![egui::Event::PointerMoved(p)]);
                assert_eq!(out, PlaqueDialogOutcome::InProgress, "{gone:?}: held frame {held}");
                assert_eq!(rig.press, None, "{gone:?}: held frame {held}: no press recorded without a down edge");
            }
            let (out, _) = rig.frame(&full, 0, &back, vec![egui::Event::PointerMoved(p), button(false)]);
            assert_eq!(out, PlaqueDialogOutcome::InProgress, "{gone:?}: a dropped press buys nothing on release");
        }
    }

    /// Review 2 of S6a — a click whose down and up reach egui in one frame buys what the window painted in
    /// its previous frame (what the seat saw), never this frame's fresh quote: last painted free, now paid,
    /// it is taken under free (the rule then answers `LookAgain`). With nothing painted it buys nothing.
    #[test]
    fn a_one_frame_click_takes_the_offer_painted_in_the_previous_frame() {
        let plaque = plaque_of(1);
        let full = crate::screen::ViewportRect::full(1280, 720);
        let (free, paid) = (quote(5, true), quote(5, false));
        for painted_before in [true, false] {
            let mut rig = Rig::new(1.0);
            let mut rects = PlaqueRects::default();
            for _ in 0..4 {
                rects = rig.frame(&full, 0, &view(Some(&plaque), CopyOffer::Button(free)), vec![]).1;
            }
            let p = rects.copy.expect("the button").center();
            rig.frame(&full, 0, &view(Some(&plaque), CopyOffer::Button(free)), vec![egui::Event::PointerMoved(p)]);
            assert_eq!(rig.painted, Some(free.shown()), "free was painted");
            if !painted_before {
                rig.painted = None;
            }
            let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let (out, _) = rig.frame(&full, 0, &view(Some(&plaque), CopyOffer::Button(paid)), vec![button(true), button(false)]);
            if painted_before {
                assert_eq!(out, PlaqueDialogOutcome::TakeCopy(free.shown()), "taken under what was painted, not the fresh quote");
            } else {
                assert_eq!(out, PlaqueDialogOutcome::InProgress, "nothing painted: nothing bought");
            }
            assert_eq!(rig.press, None, "and no press is left behind");
        }
    }

    /// Review 3 of S6a (finding 4) — a window's first-ever frame is egui's invisible sizing pass: it paints
    /// nothing, so nothing is recorded as drawn, and a one-frame click on the first painted frame (where the
    /// button stands in an identical window already open) buys nothing; once that frame has painted the
    /// offer, the next click buys it.
    #[test]
    fn a_new_windows_sizing_pass_records_no_offer_and_its_first_painted_frame_sells_nothing() {
        let plaque = plaque_of(1);
        let full = crate::screen::ViewportRect::full(1280, 720);
        let free = quote(5, true);
        let shown = || view(Some(&plaque), CopyOffer::Button(free));
        // Where an identical new window paints its button on its second frame (the layout is deterministic).
        let mut twin = Rig::new(1.0);
        twin.frame(&full, 0, &shown(), vec![]);
        let p = twin.frame(&full, 0, &shown(), vec![]).1.copy.expect("the button").center();
        let click = |p: egui::Pos2| {
            let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![egui::Event::PointerMoved(p), button(true), button(false)]
        };
        let mut rig = Rig::new(1.0);
        let (out, first) = rig.frame(&full, 0, &shown(), click(p));
        assert!(!first.painted, "the first frame is the sizing pass");
        assert_eq!((out, rig.painted), (PlaqueDialogOutcome::InProgress, None), "it buys nothing and records nothing");
        let (out, second) = rig.frame(&full, 0, &shown(), click(p));
        assert!(second.painted, "the second frame paints");
        assert_eq!(second.copy.map(|r| r.center()), Some(p), "the click lands on the painted button");
        assert_eq!(out, PlaqueDialogOutcome::InProgress, "a click on the first painted frame buys nothing");
        assert_eq!(rig.painted, Some(free.shown()), "that frame recorded the offer");
        let mut rects = PlaqueRects::default();
        for _ in 0..3 {
            rects = rig.frame(&full, 0, &shown(), vec![]).1;
        }
        let (out, _) = rig.frame(&full, 0, &shown(), click(rects.copy.expect("the button").center()));
        assert_eq!(out, PlaqueDialogOutcome::TakeCopy(free.shown()), "once painted, a click buys it");
    }

    /// Review of F6 (finding 2) — a viewport too short for the window cuts its controls: the window is centred
    /// in the seat, so as the seat shortens its top and bottom go first. Two seats: one where the price line is
    /// clipped, and one where the button's edge is clipped while its centre is still in the seat (a pointer
    /// can reach it). Neither frame paints the offer, so neither records it (and A on the next frame has
    /// nothing to buy, as `plaque_game` keeps it), and clicks on the reachable button buy nothing. The same
    /// window in a full viewport paints and records the offer.
    #[test]
    fn a_window_whose_price_is_clipped_records_no_offer_and_sells_nothing() {
        let plaque = plaque_of(1);
        let free = quote(6, true);
        let shown = || view(Some(&plaque), CopyOffer::Button(free));
        let settle = |viewport: &crate::screen::ViewportRect| {
            let mut rig = Rig::new(1.0);
            let mut rects = PlaqueRects::default();
            for _ in 0..4 {
                rects = rig.frame(viewport, 0, &shown(), vec![]).1;
            }
            (rig, rects)
        };
        let short = |cut: &dyn Fn(egui::Rect, egui::Rect, egui::Rect) -> bool| {
            (40..=400u32).rev().map(|h| crate::screen::ViewportRect { x: 0, y: 0, width: 1280, height: h }).find(|v| {
                let bounds = crate::hearth_ui::window_placement(v, 1.0).1.shrink(PLAQUE_EDGE);
                let (_, rects) = settle(v);
                cut(bounds, rects.copy.expect("the button"), rects.price.expect("the price"))
            })
        };
        let price_cut = short(&|bounds, _, price| !bounds.contains_rect(price)).expect("a seat short enough to clip the price");
        let (rig, rects) = settle(&price_cut);
        assert!(!rects.painted, "{price_cut:?}: an offer whose price is clipped is not painted");
        assert_eq!((rig.painted, rig.press), (None, None), "and is not recorded, so A next frame has nothing to buy");

        let button_cut = short(&|bounds, copy, _| bounds.contains(copy.center()) && !bounds.contains_rect(copy))
            .expect("a seat short enough to clip the button's edge under a reachable centre");
        let (mut rig, rects) = settle(&button_cut);
        assert!(!rects.painted, "{button_cut:?}: a clipped button is not painted");
        assert_eq!((rig.painted, rig.press), (None, None), "and is not recorded");
        let p = rects.copy.expect("the button").center();
        let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut outs = vec![rig.frame(&button_cut, 0, &shown(), vec![egui::Event::PointerMoved(p)]).0];
        outs.push(rig.frame(&button_cut, 0, &shown(), vec![egui::Event::PointerMoved(p), button(true)]).0);
        outs.push(rig.frame(&button_cut, 0, &shown(), vec![egui::Event::PointerMoved(p), button(false)]).0);
        outs.push(rig.frame(&button_cut, 0, &shown(), vec![egui::Event::PointerMoved(p), button(true), button(false)]).0);
        assert!(outs.iter().all(|o| *o == PlaqueDialogOutcome::InProgress), "no click on the clipped window buys: {outs:?}");
        assert_eq!(rig.painted, None, "and nothing was recorded on the way");

        let (rig, rects) = settle(&crate::screen::ViewportRect::full(1280, 720));
        assert!(rects.painted, "the full window paints");
        assert_eq!(rig.painted, Some(free.shown()), "and records the offer");
    }

    /// Decision 10 — a disabled button (no paper, no room) pressed by the pointer does nothing, and shows
    /// its reason in place of the price line; a line offer and nothing at all draw no button.
    #[test]
    fn a_disabled_or_absent_copy_button_takes_nothing() {
        let plaque = plaque_of(1);
        let full = crate::screen::ViewportRect::full(1280, 720);
        for blocked in [CopyRefusal::NoPaper, CopyRefusal::NoRoom] {
            let q = Quote { blocked: Some(blocked), ..quote(1, false) };
            let out = Rig::new(1.0).click(&full, 0, &view(Some(&plaque), CopyOffer::Button(q)), &view(Some(&plaque), CopyOffer::Button(q)), |r| r.copy.unwrap());
            assert_eq!(out, PlaqueDialogOutcome::InProgress, "{blocked:?}");
        }
        for offer in [CopyOffer::Line(CopyRefusal::NotKept.words()), CopyOffer::Nothing] {
            let mut rig = Rig::new(1.0);
            for _ in 0..3 {
                let (_, rects) = rig.frame(&full, 0, &view(Some(&plaque), offer), vec![]);
                assert!(rects.copy.is_none(), "{offer:?}: no button");
                assert!(rects.close.is_some());
            }
        }
        // A plaque block with no row at all: the one line and Close.
        let mut rig = Rig::new(1.0);
        let (_, rects) = rig.frame(&full, 0, &view(None, CopyOffer::Line(CopyRefusal::NotKept.words())), vec![]);
        assert!(rects.copy.is_none() && rects.price.is_some() && rects.close.is_some());
    }

    fn inside(bounds: egui::Rect, r: egui::Rect, what: &str) {
        assert!(bounds.expand(0.5).contains_rect(r), "{what} {r:?} lies inside the seat {bounds:?}");
    }

    /// Decision 10 — the window is laid out as the Hearth window is: at 0.5 and 2.0 points per pixel the
    /// button, its price line and Close lie inside the second seat's bounds (and so outside the first's),
    /// under a 32-link lineage too.
    #[test]
    fn the_plaque_window_lies_inside_an_offset_seat_at_half_and_double_scale() {
        for links in [1, 32] {
            let plaque = plaque_of(links);
            let v = view(Some(&plaque), CopyOffer::Button(quote(1, false)));
            for ppp in [0.5_f32, 1.0, 2.0] {
                let mut rig = Rig::new(ppp);
                let viewport = seats()[1];
                let (_, bounds) = crate::hearth_ui::window_placement(&viewport, ppp);
                let mut rects = PlaqueRects::default();
                for _ in 0..4 {
                    rects = rig.frame(&viewport, 1, &v, vec![]).1;
                }
                for (r, what) in [(rects.copy, "the button"), (rects.price, "the price line"), (rects.close, "Close"), (rects.window, "the window")] {
                    inside(bounds, r.unwrap_or_else(|| panic!("{what} drawn")), &format!("{links} links at {ppp}: {what}"));
                }
                // A long lineage grows the window over a few more frames, and while it grows the window's clip
                // (sized from the last frame's content) still cuts the controls, so no offer is painted until it
                // settles (review of F6, finding 2). It does settle, with its controls in the seat.
                let mut frames = 4;
                while !rects.painted && frames < 30 {
                    rects = rig.frame(&viewport, 1, &v, vec![]).1;
                    frames += 1;
                }
                assert!(rects.painted, "{links} links at {ppp}: the settled window paints its offer");
                for (r, what) in [(rects.copy, "the button"), (rects.price, "the price line"), (rects.close, "Close")] {
                    inside(bounds, r.unwrap_or_else(|| panic!("{what} drawn")), &format!("{links} links at {ppp}, painted after {frames} frames: {what}"));
                }
            }
        }
    }

    /// Fix round (B4-B9 review; plan §5.1) — the joined button acts on the pointer's DOWN edge (a read is asked
    /// the frame the press lands on the button), once: the release that follows asks nothing more.
    #[test]
    fn the_joined_button_reads_on_the_down_edge_once() {
        let ctx = egui::Context::default();
        let full = crate::screen::ViewportRect::full(1280, 720);
        let offer = JoinedCopy::Button { free: false, blocked: None, said: None };
        let mut rects = PlaqueRects::default();
        for _ in 0..4 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| rects = show_joined_plaque_window(ctx, &full, 0, offer).1);
        }
        let p = rects.copy.expect("the button").center();
        let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut outcomes = Vec::new();
        for ev in [vec![egui::Event::PointerMoved(p)], vec![egui::Event::PointerMoved(p), button(true)], vec![egui::Event::PointerMoved(p), button(false)], vec![]] {
            let _ = ctx.run(egui::RawInput { events: ev, ..Default::default() }, |ctx| outcomes.push(show_joined_plaque_window(ctx, &full, 0, offer).0));
        }
        let takes: Vec<usize> = outcomes.iter().enumerate().filter(|(_, o)| matches!(o, PlaqueDialogOutcome::TakeCopy(_))).map(|(i, _)| i).collect();
        assert_eq!(takes, vec![1], "one read, on the down frame: {outcomes:?}");
    }

    /// Decision 10 — the joined seat's small window: its two lines and Close, no copy button; a pointer
    /// press where the button would be acts on nothing, and Close closes it.
    #[test]
    fn a_joined_seats_plaque_window_has_no_button() {
        let ctx = egui::Context::default();
        let full = crate::screen::ViewportRect::full(1280, 720);
        let mut rects = PlaqueRects::default();
        let mut out = PlaqueDialogOutcome::InProgress;
        let mut texts = Vec::new();
        for _ in 0..3 {
            let o = ctx.run(egui::RawInput::default(), |ctx| (out, rects) = show_joined_plaque_window(ctx, &full, 0, JoinedCopy::HostOnly));
            texts = o.shapes.iter().filter_map(|s| match &s.shape { egui::Shape::Text(t) => Some(t.galley.text().to_string()), _ => None }).collect::<Vec<_>>();
        }
        assert_eq!(out, PlaqueDialogOutcome::InProgress);
        assert!(texts.iter().any(|t| t == JOINED_KEPT_ON_HOST) && texts.iter().any(|t| t == JOINED_COPIES_ON_HOST), "{texts:?}");
        assert!(!texts.iter().any(|t| t == TAKE_A_COPY || t == PRESS_A), "no copy button: {texts:?}");
        assert!(rects.copy.is_none());
        let c = rects.close.unwrap().center();
        let mut closed = false;
        for pressed in [true, false] {
            let ev = vec![egui::Event::PointerMoved(c), egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
            let _ = ctx.run(egui::RawInput { events: ev, ..Default::default() }, |ctx| closed |= show_joined_plaque_window(ctx, &full, 0, JoinedCopy::HostOnly).0 == PlaqueDialogOutcome::Closed);
        }
        assert!(closed, "Close closes it");
    }
}
