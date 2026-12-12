//! Spec 19 phase 5 — villager dialogue overlay.
//!
//! When a player right-clicks a Villager (or Peddler) within
//! `INTERACT_RANGE`, the engine opens a modal egui dialogue showing the
//! villager's profession and the current quest on offer. Three actions:
//! **Accept** (Phase 6 binds the quest to the player), **Decline** (puts the
//! quest on a 5-minute cooldown), **Close** (dismisses without committing).
//!
//! This module owns just the UI; the quest data model lives in `quest.rs`
//! (Phase 6). The dialogue itself only needs a description string + a
//! per-action callback flag.

use crate::brand;
use crate::villager::{Profession, VillagerComponent};
use egui::{Color32, RichText};

/// Maximum distance (blocks) at which a right-click can open the dialogue.
pub const INTERACT_RANGE: f32 = 4.0;

/// 5-minute decline cooldown @ 20 TPS.
pub const DECLINE_COOLDOWN_TICKS: u64 = 6000;

/// Action returned by the dialogue render call. Phase 6 wires `Accept` /
/// `Decline`; Phase 7 wires `TurnIn`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogueAction {
    None,
    Accept,
    Decline,
    TurnIn,
    Close,
}

/// Which control set the dialogue is in. The game loop computes this before
/// rendering based on the (player, villager) quest state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogueMode {
    /// No quest taken — show Accept / Decline.
    Offer,
    /// Active quest in progress — show Close only.
    InProgress,
    /// Active quest completed — show Turn-in.
    ReadyToTurnIn,
}

/// Every dialogue has a scrolling story and a fixed row or column of
/// choices. The final choice always leaves without making a commitment.
#[derive(Clone, Copy, Hash)]
enum Panel {
    Villager,
    Welcome,
    Mission,
}

/// A missing action keeps the choice visible but disabled.
type Choice<A> = (&'static str, Option<A>, Color32);

fn dialogue<A: Copy>(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player: usize,
    kind: Panel,
    page: impl std::hash::Hash,
    buttons: &[Choice<A>],
    story: impl FnOnce(&mut egui::Ui),
) -> Option<A> {
    let area = crate::craft_ui::viewport_points(ctx, viewport);
    if area.width() <= 32.0 || area.height() <= 32.0 {
        return None;
    }
    let (cap, button_width) = match kind {
        Panel::Villager => (egui::vec2(480.0, 260.0), 100.0_f32),
        Panel::Welcome => (egui::vec2(480.0, 300.0), 260.0),
        Panel::Mission => (egui::vec2(520.0, 320.0), 300.0),
    };
    let panel = egui::Rect::from_center_size(area.center(), area.shrink(8.0).size().min(cap));
    let inner = panel.shrink(8.0);
    let id = egui::Id::new(("dialogue", kind, player));
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        id.with("shade"),
    ))
    .rect_filled(area, 0.0, Color32::from_black_alpha(180));

    // Keep Satoshi's longer choices stacked unless a short, wide seat
    // needs that second row for his words. Stack the villager choices
    // on a narrow split screen where even "Decline" would wrap.
    let stacked = match kind {
        Panel::Villager => inner.width() < 240.0 && inner.height() >= 188.0,
        _ => inner.width() < 368.0 || inner.height() >= 264.0,
    };
    let count = buttons.len() as f32;
    let (cols, rows) = if stacked { (1.0, count) } else { (count, 1.0) };
    let gap = 8.0;
    let width = button_width
        .min((inner.width() - gap * (cols - 1.0)) / cols)
        .max(1.0);
    let height = ((inner.height() - gap * (rows - 1.0)) / rows).clamp(1.0, 44.0);
    let left = inner.center().x - (cols * width + gap * (cols - 1.0)) / 2.0;
    let top = inner.bottom() - (rows * height + gap * (rows - 1.0));
    let mut body = inner;
    body.max.y = top - gap;

    let mut picked = None;
    egui::Area::new(id)
        .fixed_pos(panel.min)
        .default_size(panel.size())
        .constrain(false)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_min_size(panel.size());
            ui.set_max_size(panel.size());
            ui.set_clip_rect(panel);
            ui.painter().rect_filled(panel, 8.0, brand::SURFACE);
            ui.painter().rect_stroke(
                panel,
                8.0,
                egui::Stroke::new(1.5_f32, brand::SKY),
                egui::StrokeKind::Inside,
            );
            if body.is_positive() {
                let mut content = ui.new_child(egui::UiBuilder::new().max_rect(body));
                content.set_clip_rect(body);
                content.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                // Each new offer or mission starts at its heading.
                crate::craft_ui::panel::scroll(&content, false)
                    .id_salt(page)
                    .show(&mut content, |ui| {
                        ui.vertical_centered(story);
                    });
            }
            for (n, &(label, action, colour)) in buttons.iter().enumerate() {
                let step = if stacked {
                    egui::vec2(0.0, height + gap)
                } else {
                    egui::vec2(width + gap, 0.0)
                };
                let origin = egui::pos2(left, top) + step * n as f32;
                let rect = egui::Rect::from_min_size(origin, egui::vec2(width, height));
                let mut slot = ui.new_child(egui::UiBuilder::new().id_salt(label).max_rect(rect));
                slot.spacing_mut().button_padding.x = 6.0;
                let choice =
                    egui::Button::new(RichText::new(label).size(15.0).color(Color32::WHITE))
                        .min_size(rect.size())
                        .fill(colour);
                if slot.add_enabled(action.is_some(), choice).clicked() {
                    picked = action;
                }
            }
        });
    picked
}

/// Render the villager dialogue overlay for the given player. Returns the
/// action the player picked this frame (if any). The caller is responsible
/// for translating `Accept` / `Decline` into state changes; the UI is pure.
///
/// `quest_summary` is the human-readable one-liner of the current quest
/// offer (e.g. "Bring 5 Wheat — pays 1 Bread + 12 sats"). Phase 6 generates
/// these from `QuestFlavour`; Phase 5 passes a placeholder string.
///
/// `defender_leaderboard` is the Spec 22 Phase 18 hook — caller passes a
/// pre-formatted single line listing top defenders ("Heroes here:
/// Player 0 (14 kills), Player 1 (9 kills)") when this villager's village
/// has non-zero raid-kill totals. None when the village has never been
/// defended.
pub fn draw_villager_dialogue(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    villager_label: &str,
    profession: Profession,
    quest_summary: Option<&str>,
    gossip_line: Option<&str>,
    mode: DialogueMode,
    raid_banner: Option<&str>,
    defender_leaderboard: Option<&str>,
) -> DialogueAction {
    let close = ("Close", Some(DialogueAction::Close), brand::DEEP_ROCK);
    let choices: &[_] = match mode {
        DialogueMode::Offer => &[
            (
                "Accept",
                quest_summary.map(|_| DialogueAction::Accept),
                brand::FOREST,
            ),
            (
                "Decline",
                quest_summary.map(|_| DialogueAction::Decline),
                Color32::from_rgb(140, 80, 60),
            ),
            close,
        ],
        DialogueMode::InProgress => &[close],
        DialogueMode::ReadyToTurnIn => &[
            ("Turn in", Some(DialogueAction::TurnIn), brand::FOREST),
            close,
        ],
    };
    dialogue(
        ctx,
        viewport,
        player_index,
        Panel::Villager,
        (villager_label, mode as u8, quest_summary),
        choices,
        |ui| {
            ui.label(
                RichText::new(villager_label)
                    .size(22.0)
                    .strong()
                    .color(brand::LANTERN),
            );
            ui.label(
                RichText::new(profession.name())
                    .size(15.0)
                    .italics()
                    .color(brand::MUTED_TEXT),
            );
            // The raid bounty takes precedence over the routine offer.
            if let Some(banner) = raid_banner {
                ui.label(
                    RichText::new(banner)
                        .size(15.0)
                        .strong()
                        .color(Color32::from_rgb(245, 145, 100)),
                );
            }
            ui.add_space(6.0);
            let preview = quest_summary.unwrap_or(
                "No quest right now. Come back when you've helped others in the village.",
            );
            ui.label(RichText::new(preview).size(15.0).color(brand::STONE));
            if let Some(line) = gossip_line {
                ui.label(
                    RichText::new(format!("“{line}”"))
                        .size(15.0)
                        .italics()
                        .color(brand::MUTED_TEXT),
                );
            }
            if let Some(roll) = defender_leaderboard {
                ui.label(RichText::new(roll).size(15.0).color(brand::LANTERN));
            }
        },
    )
    .unwrap_or(DialogueAction::None)
}

/// The caller applies the picked action. Satoshi always offers a single-input dismissal.
pub fn draw_satoshi_dialogue(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    view: crate::satoshi::SatoshiView,
    is_creative: bool,
    ambient: Option<&str>,
) -> crate::satoshi::SatoshiAction {
    use crate::satoshi::{self, SatoshiAction, SatoshiView};

    let dismiss = (
        satoshi::SATOSHI_DISMISS_LABEL,
        Some(SatoshiAction::Dismiss),
        brand::DEEP_ROCK,
    );
    let choices: &[_] = match view {
        SatoshiView::Greeting => &[
            (
                satoshi::SATOSHI_GIFT_LABEL,
                Some(SatoshiAction::TakeGift),
                brand::FOREST,
            ),
            dismiss,
        ],
        SatoshiView::SchematicOffer => &[
            (
                satoshi::SATOSHI_SCHEMATIC_LABEL,
                Some(SatoshiAction::TakeSchematic),
                brand::SURFACE_SELECTED,
            ),
            dismiss,
        ],
        SatoshiView::Idle => &[dismiss],
    };
    let (body, secondary) = match view {
        SatoshiView::Greeting => (satoshi::SATOSHI_GREETING, Some(satoshi::SATOSHI_GIFT_LINE)),
        SatoshiView::SchematicOffer if is_creative => (
            satoshi::SATOSHI_CREATIVE_GREETING,
            Some(satoshi::SATOSHI_SCHEMATIC_LINE),
        ),
        SatoshiView::SchematicOffer => (satoshi::SATOSHI_SCHEMATIC_LINE, None),
        SatoshiView::Idle => (satoshi::SATOSHI_RETURN_LINE, None),
    };
    dialogue(
        ctx,
        viewport,
        player_index,
        Panel::Welcome,
        (view as u8, is_creative),
        choices,
        |ui| {
            satoshi_heading(ui);
            ui.label(RichText::new(body).size(15.0).color(brand::STONE));
            if let Some(line) = secondary {
                ui.label(
                    RichText::new(line)
                        .size(15.0)
                        .italics()
                        .color(Color32::from_rgb(180, 200, 170)),
                );
            }
            if let Some(line) = ambient {
                ui.label(
                    RichText::new(line)
                        .size(15.0)
                        .italics()
                        .color(Color32::from_rgb(190, 215, 175)),
                );
            }
        },
    )
    .unwrap_or(SatoshiAction::None)
}

fn satoshi_heading(ui: &mut egui::Ui) {
    ui.label(
        RichText::new(crate::satoshi::SATOSHI_NAME)
            .size(22.0)
            .strong()
            .color(brand::LANTERN),
    );
}

/// Satoshi offers one playtest mission at a time. The player can skip it
/// or leave. An exhausted board has only a dismissal.
pub fn draw_satoshi_mission(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    item: Option<&crate::test_board::TestItem>,
    idx: usize,
    total: usize,
) -> crate::satoshi::MissionAction {
    use crate::satoshi::{self, MissionAction};

    let choices: &[_] = if item.is_some() {
        &[
            (
                "Next one",
                Some(MissionAction::Skip),
                brand::SURFACE_SELECTED,
            ),
            (
                "I'll come back",
                Some(MissionAction::Close),
                brand::DEEP_ROCK,
            ),
        ]
    } else {
        &[("Thanks, Satoshi", Some(MissionAction::Close), brand::FOREST)]
    };
    dialogue(
        ctx,
        viewport,
        player_index,
        Panel::Mission,
        (idx, item.map(|it| &it.ref_id)),
        choices,
        |ui| {
            satoshi_heading(ui);
            if let Some(it) = item {
                ui.label(
                    RichText::new(format!(
                        "Could you try this for me?  ({} of {total})",
                        idx + 1
                    ))
                    .size(15.0)
                    .color(Color32::from_rgb(150, 200, 255)),
                );
                ui.label(
                    RichText::new(&it.title)
                        .size(17.0)
                        .strong()
                        .color(brand::STONE),
                );
                if !it.summary.is_empty() {
                    ui.label(RichText::new(&it.summary).size(15.0).color(brand::STONE));
                }
            } else {
                ui.label(
                    RichText::new(satoshi::SATOSHI_MISSIONS_DONE)
                        .size(15.0)
                        .color(brand::STONE),
                );
            }
        },
    )
    .unwrap_or(MissionAction::None)
}

/// Format a villager's display label. For Phase 5 we use the entity's stable
/// numeric handle as the ID; Phase 13 may swap in nicer names.
pub fn villager_label(entity: hecs::Entity, vc: &VillagerComponent) -> String {
    // hecs Entity Debug = "Entity(id, gen)" — strip to just the id.
    let id_str = format!("{:?}", entity);
    let short = id_str
        .split(['(', ',', ' '])
        .nth(1)
        .unwrap_or(&id_str)
        .to_string();
    match vc.profession {
        Profession::None => format!("Villager #{short}"),
        prof => format!("Villager #{short}, {}", prof.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_integration::{configure_style_for, touch_events};
    use crate::satoshi::{self, MissionAction, SatoshiAction, SatoshiView};
    use crate::screen::ViewportRect;

    fn visible(out: &egui::FullOutput, seat: egui::Rect, label: &str) -> Option<egui::Pos2> {
        out.shapes.iter().find_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            let rect = text.galley.rect.translate(text.pos.to_vec2());
            (text.galley.text() == label
                && seat.contains_rect(rect)
                && shape.clip_rect.contains_rect(rect))
            .then_some(rect.center())
        })
    }

    /// Tap the painted labels, including the disabled choices. With a long
    /// story, first drag the heading out of sight and check the footer stays put.
    fn exercise<A: Copy + Eq + std::fmt::Debug>(
        draw: impl Fn(&egui::Context, &ViewportRect) -> A,
        idle: A,
        choices: &[(&str, A)],
        scroll_heading: Option<&str>,
    ) {
        for (w, h, ppp, split) in [
            (800, 360, 3, false),
            (360, 640, 3, false),
            (1024, 768, 2, false),
            (768, 1024, 2, false),
            (800, 300, 3, true),
            (1280, 900, 1, false),
        ] {
            let ctx = egui::Context::default();
            configure_style_for(&ctx, ppp > 1);
            ctx.set_pixels_per_point(ppp as f32);
            let mut vp = ViewportRect::full(w * ppp, h * ppp);
            if split {
                vp.width /= 2;
                vp.x = vp.width;
            }
            let size = egui::vec2(w as f32, h as f32);
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            if ppp > 1 {
                input.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
                    left: 34.0,
                    right: 0.0,
                    top: 0.0,
                    bottom: 24.0,
                }));
            }
            let frame = |events| {
                let mut action = idle;
                let out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..input.clone()
                    },
                    |ui| {
                        action = draw(ui.ctx(), &vp);
                    },
                );
                (action, out)
            };
            let (_, mut out) = frame(vec![]);
            for _ in 0..5 {
                (_, out) = frame(vec![]);
            }
            let seat = crate::craft_ui::viewport_points(&ctx, &vp);
            let positions: Vec<_> = choices
                .iter()
                .map(|&(label, _)| {
                    visible(&out, seat, label)
                        .unwrap_or_else(|| panic!("{label:?} clipped at {seat:?}"))
                })
                .collect();
            if let Some(heading) = scroll_heading.filter(|_| ppp > 1) {
                let at = visible(&out, seat, heading).expect("starts at the heading");
                for events in touch_events::drag(at + egui::vec2(0.0, 70.0), at, 8) {
                    let (action, after) = frame(events);
                    assert_eq!(action, idle);
                    out = after;
                }
                assert!(
                    visible(&out, seat, heading).is_none(),
                    "story did not scroll at {seat:?}"
                );
            }
            for (&(label, expected), at) in choices.iter().zip(positions) {
                assert_eq!(visible(&out, seat, label), Some(at), "{label} moved");
                let mut result = idle;
                for events in touch_events::tap(at) {
                    (result, out) = frame(events);
                }
                assert_eq!(result, expected, "{label} at {seat:?}");
            }
        }
    }

    #[test]
    fn villager_touch_choices_respect_offers_and_turn_in() {
        use DialogueAction::{Accept, Close, Decline, TurnIn};
        let idle = DialogueAction::None;
        let long = "The village needs your help. ".repeat(32);
        for (mode, summary, buttons) in [
            (
                DialogueMode::Offer,
                Some("Gather wheat"),
                vec![("Accept", Accept), ("Decline", Decline), ("Close", Close)],
            ),
            (
                DialogueMode::Offer,
                None,
                vec![("Accept", idle), ("Decline", idle), ("Close", Close)],
            ),
            (
                DialogueMode::InProgress,
                Some("Gather wheat"),
                vec![("Close", Close)],
            ),
            (
                DialogueMode::ReadyToTurnIn,
                Some("Done"),
                vec![("Turn in", TurnIn), ("Close", Close)],
            ),
        ] {
            exercise(
                |ctx, vp| {
                    draw_villager_dialogue(
                        ctx,
                        vp,
                        0,
                        "Ada",
                        Profession::Farmer,
                        summary,
                        Some(&long),
                        mode,
                        Some("Raid incoming"),
                        Some("Defenders"),
                    )
                },
                idle,
                &buttons,
                Some("Ada"),
            );
        }
    }

    #[test]
    fn satoshi_touch_dismissal_stays_available_in_every_view() {
        let dismiss = (satoshi::SATOSHI_DISMISS_LABEL, SatoshiAction::Dismiss);
        let long = "The garden is growing. ".repeat(32);
        for (view, creative, buttons) in [
            (
                SatoshiView::Greeting,
                false,
                vec![
                    (satoshi::SATOSHI_GIFT_LABEL, SatoshiAction::TakeGift),
                    dismiss,
                ],
            ),
            (
                SatoshiView::SchematicOffer,
                true,
                vec![
                    (
                        satoshi::SATOSHI_SCHEMATIC_LABEL,
                        SatoshiAction::TakeSchematic,
                    ),
                    dismiss,
                ],
            ),
            (SatoshiView::Idle, false, vec![dismiss]),
        ] {
            exercise(
                |ctx, vp| draw_satoshi_dialogue(ctx, vp, 0, view, creative, Some(&long)),
                SatoshiAction::None,
                &buttons,
                Some(satoshi::SATOSHI_NAME),
            );
        }
    }

    #[test]
    fn mission_touch_skip_and_close_stay_visible_through_scroll_and_exhaustion() {
        let item = crate::test_board::TestItem {
            ref_id: "test".into(),
            title: "A long mission".into(),
            summary: "Explore the village. ".repeat(40),
            sheet: String::new(),
            priority: 0,
            blocks: vec![],
        };
        exercise(
            |ctx, vp| draw_satoshi_mission(ctx, vp, 0, Some(&item), 0, 1),
            MissionAction::None,
            &[
                ("Next one", MissionAction::Skip),
                ("I'll come back", MissionAction::Close),
            ],
            Some(satoshi::SATOSHI_NAME),
        );
        exercise(
            |ctx, vp| draw_satoshi_mission(ctx, vp, 0, None, 1, 1),
            MissionAction::None,
            &[("Thanks, Satoshi", MissionAction::Close)],
            None,
        );
    }

    #[test]
    fn dialogue_action_default_is_none() {
        // Sanity — `None` is the variant used as "no click yet"; both other
        // variants must be distinct.
        assert_ne!(DialogueAction::None, DialogueAction::Accept);
        assert_ne!(DialogueAction::None, DialogueAction::Decline);
        assert_ne!(DialogueAction::None, DialogueAction::Close);
    }

    #[test]
    fn decline_cooldown_is_five_minutes() {
        // 5 min × 60 s × 20 TPS = 6000 ticks.
        assert_eq!(DECLINE_COOLDOWN_TICKS, 6000);
    }
}
