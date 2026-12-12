//! Spec 27 Phase 9 — Village Bell dialog with "Houses"
//! tab. Lists each house in the village with its plan name, the
//! architect credit (first link in the derivation chain), a per-
//! architect tip button, and a "Tip all" pool button that fans out
//! one sat per architect through `economy::apply_sats_payout`.
//!
//! Pure render — the caller drives state mutation (tipping, dialog
//! dismissal) from the outcome enum.

use crate::craft_ui::panel;
use crate::plan::ArchitectPlaqueData;

/// One row in the "Houses" tab — a house found within the village's
/// reach radius around the bell.
#[derive(Clone, Debug)]
pub struct HouseEntry {
    /// World position of the Plaque block this row represents. The
    /// caller uses this to scope the per-architect tip + to render
    /// debug info if requested.
    pub plaque_pos: (i32, i32, i32),
    /// The plan name from the most recent link in the derivation
    /// chain (the "current" plan); empty chain falls back to
    /// "(unknown plan)".
    pub plan_name: String,
    /// First link's author npub — the original architect. Empty
    /// string when the plan is unsigned (every engine-bundled v1
    /// plan, since Spec 1 Phase 4 auth isn't live).
    pub architect_npub: String,
}

/// Returned by `show_bell_dialog`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BellDialogOutcome {
    InProgress,
    Closed,
    /// Player clicked the per-house Tip button. The usize is the
    /// index into the `houses` slice passed to `show_bell_dialog`.
    TipHouse(usize),
    /// Player clicked the "Tip all" pool button. Caller fans out
    /// one sat per non-empty architect across every house.
    TipAll,
}

/// Render the Village Bell info dialog. Returns the player's action
/// this frame (default `InProgress`).
///
/// `tip_eligible` mirrors the plaque dialog's check — Charter sats
/// enabled AND server-policy Bitcoin enabled. `tips_visible`
/// ([`crate::economy::sats_ui_visible`]) hides every tip button when sats
/// are off (review W4 S4).
pub fn show_bell_dialog(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    houses: &[HouseEntry],
    tip_eligible: bool,
    tips_visible: bool,
) -> BellDialogOutcome {
    let mut outcome = BellDialogOutcome::InProgress;
    let close = panel::show(
        ctx,
        viewport,
        egui::Id::new(("bell_dialog", player_index)),
        "Village Bell",
        "Close",
        egui::vec2(520.0, (204.0 + houses.len() as f32 * 100.0).min(560.0)),
        |ui| {
            panel::scroll(ui, false).id_salt("bell_houses").show(ui, |ui| {
                ui.strong("Houses");
                if houses.is_empty() {
                    ui.label("No attributable houses near this bell yet.");
                }
                for (i, house) in houses.iter().enumerate() {
                    // Keep a press with its house if another row disappears mid-gesture.
                    ui.push_id((house.plaque_pos, &house.architect_npub), |ui| {
                        ui.separator();
                        ui.label(egui::RichText::new(crate::display_text::plan_name(&house.plan_name)).strong());
                        let signed = !house.architect_npub.is_empty();
                        let credit = if signed {
                            format!("by {}…", crate::display_text::short_author(&house.architect_npub, 12))
                        } else {
                            "(unsigned)".to_string()
                        };
                        // A portrait seat can put the action below a long credit.
                        ui.horizontal_wrapped(|ui| {
                            ui.label(egui::RichText::new(credit).italics());
                            if tips_visible {
                                let enabled = tip_eligible && signed;
                                let button = egui::Button::new("Tip 1 sat").min_size(egui::vec2(98.0, 44.0));
                                let response = ui.add_enabled(enabled, button);
                                if !enabled {
                                    response.on_disabled_hover_text(if signed {
                                        "Tipping is unavailable here."
                                    } else {
                                        "Architect is unsigned."
                                    });
                                } else if response.clicked() {
                                    outcome = BellDialogOutcome::TipHouse(i);
                                }
                            }
                        });
                    });
                }
                if tips_visible {
                    ui.separator();
                    let signed = houses.iter().any(|house| !house.architect_npub.is_empty());
                    let enabled = tip_eligible && signed;
                    let button = egui::Button::new("Tip all architects").min_size(egui::vec2(160.0, 44.0));
                    let response = ui.add_enabled(enabled, button);
                    if !enabled {
                        response.on_disabled_hover_text(if signed {
                            "Tipping is unavailable here."
                        } else {
                            "No signed architects to tip."
                        });
                    } else if response.clicked() {
                        outcome = BellDialogOutcome::TipAll;
                    }
                }
            });
        },
    );
    if close { BellDialogOutcome::Closed } else { outcome }
}

/// Spec 27 Phase 9 — pure helper that builds the "Houses" tab rows
/// from the world's plaque map for every plaque within `radius` of
/// the bell at `bell_pos`. Procgen + player-built plaques both
/// surface here; the dialog labels them identically because both
/// are attributable.
pub fn collect_houses_near_bell(
    bell_pos: (i32, i32, i32),
    plaques: &ahash::AHashMap<(i32, i32, i32), ArchitectPlaqueData>,
    radius: i32,
) -> Vec<HouseEntry> {
    let (bx, _, bz) = bell_pos;
    let mut rows: Vec<HouseEntry> = plaques
        .iter()
        .filter(|((x, _, z), _)| {
            let dx = x - bx;
            let dz = z - bz;
            dx * dx + dz * dz <= radius * radius
        })
        .map(|(pos, data)| {
            let (plan_name, architect_npub) = match data.chain.first() {
                Some(link) => (link.plan_name.clone(), link.author_npub.clone()),
                None => ("(unknown plan)".to_string(), String::new()),
            };
            HouseEntry {
                plaque_pos: *pos,
                plan_name,
                architect_npub,
            }
        })
        .collect();
    // Deterministic order so the dialog rows don't shuffle between
    // frames or test runs.
    rows.sort_by_key(|r| (r.plaque_pos.0, r.plaque_pos.1, r.plaque_pos.2));
    rows
}

/// Spec 27 Phase 9 — fan-out helper for "Tip all". Routes one sat per
/// signed architect through the unified payout pipeline so server-tax
/// + Charter + Reserve gates apply per leg. Returns the total
///   credited (sum across legs) + the number of legs that were
///   suppressed (Charter or Bitcoin disabled). Pure — no engine state
///   touched; caller handles toast + audit log.
pub fn tip_all_pool(
    houses: &[HouseEntry],
    policy: &crate::economy::ServerSatsPolicy,
    charter_allows_sats: bool,
) -> TipAllResult {
    let mut total_credited = 0u64;
    let mut legs_paid = 0u32;
    let mut legs_suppressed = 0u32;
    let mut legs_skipped_unsigned = 0u32;
    for h in houses {
        if h.architect_npub.is_empty() {
            legs_skipped_unsigned += 1;
            continue;
        }
        let r = crate::economy::apply_sats_payout(
            1,
            crate::economy::PayoutKind::PlaqueTip,
            policy,
            charter_allows_sats,
        );
        if r.suppressed {
            legs_suppressed += 1;
        } else {
            total_credited += r.credited;
            legs_paid += 1;
        }
    }
    TipAllResult {
        total_credited,
        legs_paid,
        legs_suppressed,
        legs_skipped_unsigned,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TipAllResult {
    pub total_credited: u64,
    pub legs_paid: u32,
    pub legs_suppressed: u32,
    pub legs_skipped_unsigned: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::ServerSatsPolicy;
    use crate::plan::{ArchitectPlaqueData, DerivationLink, PlanLicense};

    fn link(name: &str, npub: &str) -> DerivationLink {
        DerivationLink {
            author_npub: npub.to_string(),
            plan_name: name.to_string(),
            license: PlanLicense::Ccbysa,
            captured_at: 0,
            plan_hash: [0u8; 32],
        }
    }

    fn plaque(name: &str, npub: &str) -> ArchitectPlaqueData {
        ArchitectPlaqueData {
            mark: None,
            chain: vec![link(name, npub)],
            authored_in: "creative".to_string(),
            builder_credit: None,
        }
    }

    #[test]
    fn collect_houses_filters_by_radius_and_extracts_credit() {
        let mut map = ahash::AHashMap::new();
        map.insert((0, 70, 0), plaque("Near", "npub1aaaaaaaaaaa"));
        map.insert((100, 70, 100), plaque("Far", "npub1bbbbbbbbbbb"));
        let rows = collect_houses_near_bell((0, 70, 0), &map, 32);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].plan_name, "Near");
        assert_eq!(rows[0].architect_npub, "npub1aaaaaaaaaaa");
    }

    #[test]
    fn collect_houses_handles_empty_chain_safely() {
        let mut map = ahash::AHashMap::new();
        map.insert(
            (0, 70, 0),
            ArchitectPlaqueData { mark: None, chain: vec![], authored_in: "creative".to_string(), builder_credit: None },
        );
        let rows = collect_houses_near_bell((0, 70, 0), &map, 8);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].plan_name, "(unknown plan)");
        assert_eq!(rows[0].architect_npub, "");
    }

    #[test]
    fn tip_all_pool_credits_one_sat_per_signed_architect() {
        let houses = vec![
            HouseEntry { plaque_pos: (0, 70, 0), plan_name: "A".into(), architect_npub: "npub-a".into() },
            HouseEntry { plaque_pos: (5, 70, 0), plan_name: "B".into(), architect_npub: "npub-b".into() },
            HouseEntry { plaque_pos: (10, 70, 0), plan_name: "C".into(), architect_npub: String::new() },
        ];
        let policy = ServerSatsPolicy::bitcoin_enabled_policy();
        let r = tip_all_pool(&houses, &policy, true);
        assert_eq!(r.legs_paid, 2);
        assert_eq!(r.legs_skipped_unsigned, 1);
        assert_eq!(r.legs_suppressed, 0);
        assert_eq!(r.total_credited, 2);
    }

    #[test]
    fn tip_all_pool_records_suppressed_when_charter_disabled() {
        let houses = vec![
            HouseEntry { plaque_pos: (0, 70, 0), plan_name: "A".into(), architect_npub: "npub-a".into() },
            HouseEntry { plaque_pos: (5, 70, 0), plan_name: "B".into(), architect_npub: "npub-b".into() },
        ];
        let policy = ServerSatsPolicy::bitcoin_enabled_policy();
        let r = tip_all_pool(&houses, &policy, false);
        assert_eq!(r.legs_paid, 0);
        assert_eq!(r.legs_suppressed, 2);
        assert_eq!(r.total_credited, 0);
    }

    #[test]
    fn tip_all_pool_applies_per_leg_tax() {
        let houses = vec![
            HouseEntry { plaque_pos: (0, 70, 0), plan_name: "A".into(), architect_npub: "npub-a".into() },
            HouseEntry { plaque_pos: (5, 70, 0), plan_name: "B".into(), architect_npub: "npub-b".into() },
        ];
        // 100% tax means each leg credits 0 to the architect — still
        // not suppressed (the helper records taxed-to-zero as a
        // successful leg per Spec 19 follow-on `economy::apply_sats_payout`
        // contract).
        let policy = ServerSatsPolicy { server_tax_bps: 10_000, ..ServerSatsPolicy::bitcoin_enabled_policy() };
        let r = tip_all_pool(&houses, &policy, true);
        assert_eq!(r.legs_paid, 2);
        assert_eq!(r.total_credited, 0);
    }

    #[test]
    fn collect_houses_orders_deterministically_by_position() {
        let mut map = ahash::AHashMap::new();
        map.insert((10, 70, 0), plaque("B", "n1"));
        map.insert((0, 70, 0), plaque("A", "n2"));
        map.insert((5, 70, 5), plaque("C", "n3"));
        let rows = collect_houses_near_bell((0, 70, 0), &map, 64);
        let names: Vec<&str> = rows.iter().map(|r| r.plan_name.as_str()).collect();
        assert_eq!(names, vec!["A", "C", "B"]);
    }
}
