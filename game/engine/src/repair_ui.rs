//! Spec 35 Repair Bench — repair dialog.
//!
//! v1 repairs the currently-held hotbar tool (no slot-deposit
//! interaction — keeps the UI to a single read-only quote + a
//! Repair button). The caller computes the quote from the held tool
//! + the player's material count and passes the display data in;
//!   this module renders + returns the click outcome.
//!
//! Pure render — no state mutation.

use crate::craft_ui::panel;
use crate::screen::ViewportRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairUiOutcome {
    InProgress,
    Closed,
    /// Player clicked Repair. Caller applies the quote (apply_repair +
    /// material decrement + sats payout).
    Repair,
}

/// Display payload for the dialog. The caller assembles this from the
/// held tool + inventory; the UI is pure presentation.
pub struct RepairView<'a> {
    /// Tool display name, or None if the player isn't holding a
    /// repairable tool.
    pub tool_name: Option<&'a str>,
    /// Current / max durability of the held tool.
    pub current: u16,
    pub max: u16,
    /// Repair material display name (e.g. "Iron Ingot").
    pub material_name: &'a str,
    /// How many units of the material the player has.
    pub material_have: u16,
    /// Quote: durability that would be restored.
    pub durability_restored: u16,
    /// Quote: material units consumed.
    pub material_consumed: u16,
    /// Quote: sats tax (0 on Bitcoin-disabled / Charter-off).
    pub sats_tax: u64,
    /// Whether sats are chargeable (Bitcoin enabled + Charter on +
    /// no Vow). When false, repair is free (material cost only).
    pub sats_chargeable: bool,
    /// Why the tool can't be repaired, if applicable (already full,
    /// no material, not a repairable tool). None = repairable.
    pub blocked_reason: Option<&'a str>,
}

/// The quote and its action scroll together. Close stays in the header.
pub fn draw_repair_ui(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    view: &RepairView,
) -> RepairUiOutcome {
    let mut outcome = RepairUiOutcome::InProgress;
    let close = panel::show(
        ctx,
        viewport,
        egui::Id::new(("repair_window", player_index)),
        "Repair Bench",
        "Close",
        egui::vec2(440.0, 272.0),
        |ui| {
            panel::scroll(ui, false)
                .id_salt(("repair_quote", view.tool_name))
                .show(ui, |ui| {
                    let Some(name) = view.tool_name else {
                        ui.label("Hold a damaged tool (iron, diamond, or satori) to repair it.");
                        return;
                    };
                    ui.label(
                        egui::RichText::new(format!("{name} · {} / {} durability", view.current, view.max)).strong(),
                    );
                    ui.label(format!("{} × {} available", view.material_have, view.material_name));
                    ui.separator();
                    if let Some(reason) = view.blocked_reason {
                        ui.label(egui::RichText::new(reason).italics());
                        return;
                    }
                    let mut quote = format!(
                        "Restore {} durability for {} × {}",
                        view.durability_restored, view.material_consumed, view.material_name,
                    );
                    if view.sats_chargeable {
                        quote.push_str(&format!(" and {} sats", view.sats_tax));
                    }
                    ui.label(egui::RichText::new(quote).color(crate::brand::LANTERN));
                    if ui
                        .add(egui::Button::new("Repair").min_size(egui::vec2(112.0, 44.0)))
                        .clicked()
                    {
                        outcome = RepairUiOutcome::Repair;
                    }
                });
        },
    );
    if close { RepairUiOutcome::Closed } else { outcome }
}
