//! Shared loading-screen content + pure helpers.
//!
//! The card list is the SAME file the web bundle-loader fetches
//! (`game/engine/assets/loading_tips.json`), baked in here via `include_str!`
//! so the engine needs no network at world-load time. The web loader
//! (`tools/sites/game/static/loading-screen.js`) reads a trunk-copied copy of
//! the same file — one source of truth, no drift.
//!
//! Design: `docs/superpowers/specs/2026-06-17-loading-screen-overhaul-design.md`.

use crate::brand;
use serde::Deserialize;
use web_time::Instant;

/// Canonical loading-card content, baked at compile time.
pub const CARDS_JSON: &str = include_str!("../assets/loading_tips.json");

/// Per-card display before rotating to the next.
pub const CARD_HOLD_SECS: f32 = 6.0;
/// Floor on total loading-screen time so even a fast load is readable.
pub const MIN_DISPLAY_SECS: f32 = 5.0;
/// Columns generated + meshed per frame in the incremental loader.
pub const LOAD_BUDGET_PER_FRAME: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardKind {
    /// How-to-play guidance.
    Tip,
    /// "What's new — needs testing" note.
    New,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoadingCard {
    pub kind: CardKind,
    pub title: String,
    pub body: String,
    /// The browser's download card uses the same override on a touchscreen.
    pub touch: Option<String>,
}

impl LoadingCard {
    fn for_device(mut self, touch: bool) -> Self {
        if touch && let Some(text) = self.touch.take() {
            self.body = text;
        }
        self
    }
}

/// Parse the bundled card JSON.
pub fn parse_cards(json: &str) -> Result<Vec<LoadingCard>, String> {
    serde_json::from_str(json).map_err(|e| e.to_string())
}

/// Deterministic Fisher–Yates permutation of `0..len` using a tiny SplitMix64,
/// re-rolled while the first element equals `prev_last` so no card repeats
/// across a reshuffle boundary. `len <= 1` short-circuits.
pub fn shuffle_no_repeat(len: usize, seed: u64, prev_last: Option<usize>) -> Vec<usize> {
    if len <= 1 {
        return (0..len).collect();
    }
    let mut s = seed;
    let mut next = || {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for attempt in 0..8 {
        let mut v: Vec<usize> = (0..len).collect();
        for i in (1..len).rev() {
            let j = (next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
        if prev_last != Some(v[0]) || attempt == 7 {
            return v;
        }
    }
    (0..len).collect()
}

/// Shown under the bar while a signed join waits for the player's signer.
pub const SIGNER_WAIT_STATUS: &str = "Waiting for your signer to approve\u{2026}";

/// The status line under the progress bar, if any: while a signed join waits
/// on the signer the bar sits at 0 and would otherwise say nothing at all.
pub fn load_status(awaiting_signer: bool) -> Option<&'static str> {
    awaiting_signer.then_some(SIGNER_WAIT_STATUS)
}

/// Fraction of the load done, in `[0, 1]`. `total == 0` → `1.0` (nothing to do).
pub fn load_progress(total: usize, remaining: usize) -> f32 {
    if total == 0 {
        return 1.0;
    }
    let done = total.saturating_sub(remaining) as f32;
    (done / total as f32).clamp(0.0, 1.0)
}

/// Transition to Playing only once the work queue is empty AND the minimum
/// readable time has elapsed.
pub fn should_finish(queue_empty: bool, elapsed_secs: f32) -> bool {
    queue_empty && elapsed_secs >= MIN_DISPLAY_SECS
}

/// Animated loading-screen state for the in-engine world-entry screen.
///
/// Holds a shuffled card order + the timing needed to rotate cards and gate the
/// minimum display time. `setup_done` / `total` are filled by the game loop once
/// the one-shot `begin_load` has built the column queue.
pub struct LoadingState {
    pub started_at: Instant,
    /// False until the screen has been painted at least once. Lets the game loop
    /// show the screen for one frame BEFORE running the (briefly blocking)
    /// one-shot `begin_load`, so the player sees it instantly.
    pub painted: bool,
    /// False until the one-shot `begin_load` has run.
    pub setup_done: bool,
    /// Columns to process (set after `begin_load`); drives the progress bar.
    pub total: usize,
    cards: Vec<LoadingCard>,
    order: Vec<usize>,
    pos: usize,
    last_swap: Instant,
}

impl LoadingState {
    pub fn new(world_name: String) -> Self {
        Self::for_device(world_name, crate::touch_input::is_touch_device())
    }

    fn for_device(world_name: String, touch: bool) -> Self {
        let cards: Vec<_> = parse_cards(CARDS_JSON).unwrap_or_default()
            .into_iter().map(|card| card.for_device(touch)).collect();
        // Seed the first shuffle off the world name so different worlds open on
        // different tips, but a given world is stable within a session.
        let seed = world_name
            .bytes()
            .fold(0xABCD_1234_u64, |a, b| a.wrapping_mul(31).wrapping_add(b as u64));
        let order = shuffle_no_repeat(cards.len(), seed, None);
        let now = Instant::now();
        Self {
            started_at: now,
            painted: false,
            setup_done: false,
            total: 0,
            cards,
            order,
            pos: 0,
            last_swap: now,
        }
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.started_at.elapsed().as_secs_f32()
    }

    /// Rotate to the next card once `CARD_HOLD_SECS` has passed; reshuffle (with
    /// no immediate repeat) when the order is exhausted.
    pub fn maybe_rotate(&mut self) {
        if self.cards.len() <= 1 {
            return;
        }
        if self.last_swap.elapsed().as_secs_f32() >= CARD_HOLD_SECS {
            let last = self.order.get(self.pos).copied();
            self.pos += 1;
            if self.pos >= self.order.len() {
                let seed = self.started_at.elapsed().as_nanos() as u64 ^ 0x5151;
                self.order = shuffle_no_repeat(self.cards.len(), seed, last);
                self.pos = 0;
            }
            self.last_swap = Instant::now();
        }
    }

    pub fn current_card(&self) -> Option<&LoadingCard> {
        self.order.get(self.pos).and_then(|&i| self.cards.get(i))
    }
}

// ---------------------------------------------------------------------------
// Measure the text first. A shorter header gives space back to a long tip
// or a signer prompt without making the type smaller.
fn paint_loading(ui: &mut egui::Ui, card: Option<&LoadingCard>, progress: f32, status: Option<&str>) {
    use egui::{Color32, FontId, Rect, pos2, vec2};

    let safe = crate::ui_safe_area::rect(ui.ctx()).intersect(ui.available_rect_before_wrap());
    if !safe.is_positive() {
        return;
    }
    let scale = crate::ui_safe_area::scale_for(safe.width());
    let width = safe.width().min(540.0 * scale);
    let pad = (width * 0.05).min(20.0 * scale);
    let inner = (width - 2.0 * pad).max(1.0);
    let painter = ui.painter().clone();
    let line = |text: &str, size: f32, colour| {
        painter.layout(text.to_owned(), FontId::proportional(size * scale), colour, inner)
    };
    let status = status.map(|s| line(s, 15.0, brand::STONE));
    let lines = card.map(|card| {
        let kind = match card.kind {
            CardKind::Tip => "TIP",
            CardKind::New => "NEW",
        };
        [
            line(kind, 12.0, brand::LANTERN),
            line(&card.title, 20.0, Color32::WHITE),
            line(&card.body, 16.0, Color32::from_rgb(208, 220, 216)),
        ]
    });
    let gap = 16.0 * scale;
    let card_height = lines.as_ref().map_or(0.0, |lines| {
        lines.iter().map(|l| l.size().y).sum::<f32>() + 2.0 * gap + 10.0 * scale
    });
    let bar_height = 7.0 * scale;
    let status_height = status.as_ref().map_or(0.0, |s| s.size().y + 8.0 * scale);
    let below = bar_height + status_height + if card.is_some() { gap + card_height } else { 0.0 };
    let room = (safe.height() - below - gap).max(0.0);
    let compact = room < 200.0 * scale || safe.height() < 420.0 * scale;
    let header_height = room.min(if compact { 54.0 } else { 200.0 } * scale);
    let top = safe.top() + ((room - header_height) * 0.5).max(0.0);
    let cx = safe.center().x;
    if header_height >= 24.0 {
        let area = Rect::from_center_size(pos2(cx, top + header_height * 0.5), vec2(width, header_height));
        paint_brand(ui, area, compact);
    }

    // Real column progress. No part of the five-second reading floor fills it.
    let bar_width = (width * 0.8).min(320.0 * scale);
    let bar = Rect::from_min_size(
        pos2(cx - bar_width * 0.5, top + header_height + gap),
        vec2(bar_width, bar_height),
    );
    painter.rect_filled(bar, 4.0, brand::BORDER);
    let filled = bar_width * progress.clamp(0.0, 1.0);
    if filled > 0.0 {
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(filled, bar_height)), 4.0, brand::COPPER);
    }
    if let Some(text) = status {
        let at = pos2(cx - text.size().x * 0.5, bar.bottom() + 8.0 * scale);
        painter.galley(at, text, Color32::WHITE);
    }

    if let Some(lines) = lines {
        let left = cx - width * 0.5;
        let top = bar.bottom() + status_height + gap;
        let rect = Rect::from_min_size(pos2(left, top), vec2(width, card_height));
        painter.rect_filled(rect, 12.0, brand::SURFACE);
        painter.rect_stroke(rect, 12.0, egui::Stroke::new(1.0_f32, brand::BORDER), egui::StrokeKind::Inside);
        let mut at = pos2(left + pad, top + gap);
        for (line, after) in lines.into_iter().zip([4.0, 6.0, 0.0]) {
            let advance = line.size().y + after * scale;
            painter.galley(at, line, Color32::WHITE);
            at.y += advance;
        }
    }
}

/// Use the lobby artwork. On short screens it sits in a single row.
fn paint_brand(ui: &mut egui::Ui, area: egui::Rect, compact: bool) {
    use egui::{Align, Layout, Rect, UiBuilder, pos2, vec2};
    let scale = area.height() / if compact { 54.0 } else { 200.0 };
    let bob = if crate::egui_integration::reduce_motion(ui.ctx()) {
        0.0
    } else {
        (ui.input(|i| i.time) as f32 * 1.8).sin() * 3.0 * scale
    };
    let mark = (if compact { 62.0 } else { 132.0 } * scale).min(area.width() * if compact { 0.28 } else { 0.45 });
    let word = (if compact { 198.0 } else { 250.0 } * scale).min(area.width() * if compact { 0.66 } else { 0.9 });
    let spacing = (12.0 * scale).min(area.width() * 0.04);
    let centre = area.center();
    let (mark_pos, word_pos) = if compact {
        let left = centre.x - (mark + spacing + word) * 0.5;
        (pos2(left, centre.y - mark * 123.0 / 336.0), pos2(left + mark + spacing, centre.y - word * 58.0 / 726.0))
    } else {
        (pos2(centre.x - mark * 0.5, area.top() + 4.0 * scale), pos2(centre.x - word * 0.5, area.top() + 113.0 * scale))
    };
    let mut slot = |pos| ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(pos, area.max))
        .layout(Layout::top_down(Align::Min)));
    brand::show_mark(&mut slot(mark_pos), mark, 255, bob);
    brand::show_wordmark(&mut slot(word_pos), word);
    if !compact {
        ui.painter().text(centre + vec2(0.0, 77.0 * scale), egui::Align2::CENTER_CENTER,
            "PROOF OF PLAY", egui::FontId::proportional(13.0 * scale), brand::COPPER);
    }
}

/// Draw the world load. The optional signer status stays beneath the bar.
pub fn draw_loading_screen(
    ctx: &egui::Context,
    state: &LoadingState,
    progress: f32,
    status: Option<&str>,
) {
    ctx.request_repaint();
    // egui 0.34 still needs show for a top-level panel without a parent Ui.
    #[allow(deprecated)]
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(brand::DEEP_FRONTIER))
        .show(ctx, |ui| paint_loading(ui, state.current_card(), progress, status));
}

#[cfg(test)]
#[path = "loading_screen_tests.rs"]
mod layout_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_join_waiting_on_the_signer_says_so() {
        assert_eq!(load_status(true), Some("Waiting for your signer to approve\u{2026}"));
        assert_eq!(load_status(false), None, "an ordinary load shows no status line");
    }

    #[test]
    fn cards_parse_and_are_valid() {
        let cards = parse_cards(CARDS_JSON).expect("bundled cards parse");
        assert!(cards.len() >= 10, "expected a decent starter set");
        for c in &cards {
            assert!(!c.title.trim().is_empty());
            assert!(!c.body.trim().is_empty());
            assert!(matches!(c.kind, CardKind::Tip | CardKind::New));
        }
    }

    #[test]
    fn touch_loading_tips_describe_the_controls_on_screen() {
        let keys = LoadingState::for_device("Island".into(), false);
        let touch = LoadingState::for_device("Island".into(), true);
        assert_eq!(keys.order, touch.order);
        let see = keys.cards.iter().position(|c| c.title == "See yourself").unwrap();
        assert!(keys.cards[see].body.contains("F5"));
        assert!(touch.cards[see].body.contains("Tap View"));
        for card in touch.cards {
            let tip = card.body;
            assert!(!tip.trim().is_empty());
            for key in ["Press ", "F5", "click", "Ctrl", "Shift", "Esc ", "Space", "scroll wheel", "number keys"] {
                assert!(!tip.contains(key), "Touch tip {} mentions {key}", card.title);
            }
        }
    }

    #[test]
    fn diamond_age_lore_tips_present() {
        // Moonshot Phase A (theme capture) — the Diamond-Age lore cards seed
        // the founding-myth setting diegetically. Titles are the stable key;
        // body copy is owner-tunable.
        let cards = parse_cards(CARDS_JSON).expect("bundled cards parse");
        for title in ["The Age of Diamonds", "The first Satori", "A world to found"] {
            assert!(
                cards.iter().any(|c| c.title == title),
                "missing Diamond-Age lore tip '{title}'"
            );
        }
    }

    #[test]
    fn loading_cards_never_carry_money_or_bitcoin_words() {
        // Moonshot guardrail (north-star §1/§9): the play surface never says
        // "Bitcoin"/"crypto"/"sats"/"earn" — money in-world is just money.
        // Whole-word match against the shared `copy_lint::BANNED_MONEY_WORDS`
        // so e.g. "learn" doesn't trip "earn".
        let cards = parse_cards(CARDS_JSON).expect("bundled cards parse");
        let items: Vec<crate::copy_lint::Item> = cards
            .iter()
            .map(|c| crate::copy_lint::Item {
                at: format!("loading card '{}'", c.title),
                text: format!("{} {} {}", c.title, c.body, c.touch.as_deref().unwrap_or_default()),
            })
            .collect();
        assert!(items.len() > 10, "the card scan must cover the real deck");
        crate::copy_lint::scan("loading cards", &items, crate::copy_lint::BANNED_MONEY_WORDS)
            .unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn loading_cards_never_ask_for_feedback_or_claim_gamepad() {
        // The game has NO feedback channel — so a
        // loading card must never tell a player to send feedback (the old
        // "New — tell us how it feels" cards did). Gamepad support is parked:
        // no card claims it.
        let cards = parse_cards(CARDS_JSON).expect("bundled cards parse");
        for c in &cards {
            let text = format!("{} {} {}", c.title, c.body, c.touch.as_deref().unwrap_or_default()).to_lowercase();
            for banned in [
                "tell us", "let us know", "report", "feedback", "your notes",
                "/bug", "/idea", "needs testing", "gamepad", "controller",
            ] {
                assert!(
                    !text.contains(banned),
                    "loading card '{}' contains '{banned}'",
                    c.title
                );
            }
            assert!(
                c.kind == CardKind::Tip,
                "card '{}': the shared deck is for tips only",
                c.title
            );
        }
    }

    #[test]
    fn shuffle_no_immediate_repeat() {
        for seed in 0u64..50 {
            let order = shuffle_no_repeat(8, seed, Some(3));
            assert_eq!(order.len(), 8);
            assert_ne!(order[0], 3, "seed {seed} repeated the last card");
            let mut sorted = order.clone();
            sorted.sort();
            assert_eq!(sorted, (0..8).collect::<Vec<_>>(), "not a permutation");
        }
    }

    #[test]
    fn shuffle_handles_degenerate_lengths() {
        assert_eq!(shuffle_no_repeat(0, 1, None), Vec::<usize>::new());
        assert_eq!(shuffle_no_repeat(1, 1, Some(0)), vec![0]);
    }

    #[test]
    fn progress_is_clamped_and_correct() {
        assert_eq!(load_progress(0, 0), 1.0);
        assert_eq!(load_progress(10, 10), 0.0);
        assert_eq!(load_progress(10, 0), 1.0);
        assert!((load_progress(4, 1) - 0.75).abs() < 1e-6);
        // remaining > total can't happen, but stay clamped if it ever did.
        assert_eq!(load_progress(4, 9), 0.0);
    }

    #[test]
    fn finish_gates_on_both_queue_and_time() {
        assert!(!should_finish(true, 1.0));
        assert!(!should_finish(false, 9.0));
        assert!(should_finish(true, MIN_DISPLAY_SECS + 0.1));
    }
}
