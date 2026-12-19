//! HUD rendering via egui — hotbar, hearts, block name, debug overlay.
//!
//! All HUD elements use egui's modern, anti-aliased rendering.
//! Block textures in hotbar slots are displayed as egui managed textures.

pub(crate) mod aim;

use std::collections::HashMap;

use crate::block::BlockRegistry;
use crate::keybindings::{Action, Bindings};
use crate::egui_integration::EguiIntegration;
use crate::inventory::Inventory;
use crate::item::Item;
use crate::remote_client::RemoteIdentity;
use crate::reserve::{ReserveState, RichnessTier};
use crate::screen::ViewportRect;

pub(crate) mod guide;
pub(crate) mod steps;
pub(crate) mod touch_trial;

/// Theme colours for the HUD.
const SLOT_BG: egui::Color32 = egui::Color32::from_rgba_unmultiplied_const(13, 27, 30, 220);
const SLOT_BORDER: egui::Color32 = crate::brand::BORDER;
const HEART_FULL: egui::Color32 = egui::Color32::from_rgb(220, 30, 30);
const HEART_HALF: egui::Color32 = egui::Color32::from_rgb(160, 20, 20);
const HEART_EMPTY: egui::Color32 = egui::Color32::from_rgba_premultiplied(50, 40, 40, 200);
const DRUMSTICK_FULL: egui::Color32 = egui::Color32::from_rgb(180, 130, 60);
const DRUMSTICK_HALF: egui::Color32 = egui::Color32::from_rgb(140, 100, 45);
const DRUMSTICK_EMPTY: egui::Color32 = egui::Color32::from_rgba_premultiplied(45, 35, 25, 200);
const GOLD_TEXT: egui::Color32 = egui::Color32::from_rgb(212, 160, 68);

/// Inspect view (Phase 4) — a collapsible top-right panel listing present remote
/// players with their full, **copyable** npub, so a specific person can be
/// verified beyond the grindable collision suffix. Call only when `roster` is
/// non-empty (multiplayer). Default-collapsed (just a title bar) so it stays
/// unobtrusive until the user expands it. A guest / unverified joiner shows no
/// npub. Fixed window id so the count in the title doesn't reset its state.
///
/// Tier 3 S10 decision 12: a handle that looks like a name `known` holds under another key says "A
/// different person from the <name> you know" and the short key, under the handle.
pub fn draw_player_inspect(
    ctx: &egui::Context,
    roster: &HashMap<u32, RemoteIdentity>,
    copied: &std::collections::HashSet<u32>,
    known: &crate::look_alike::Known,
    cursor_captured: bool,
) {
    if roster.is_empty() {
        return;
    }
    let mut entries: Vec<(&u32, &RemoteIdentity)> = roster.iter().collect();
    entries.sort_by_key(|(slot, _)| **slot);
    egui::Window::new(format!("Players ({})", entries.len()))
        .id(egui::Id::new("player_inspect"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
        .collapsible(true)
        .default_open(false)
        .resizable(false)
        // Task 16 — while the cursor is captured (mouse-look/mining) the
        // invisible pointer may rest over this window; if it hit-tested then,
        // `wants_pointer_input()` would freeze gameplay input. The Copy /
        // expand affordances are only usable with a free cursor anyway.
        .interactable(!cursor_captured)
        .show(ctx, |ui| {
            for (slot, id) in entries {
                ui.label(egui::RichText::new(&id.handle).strong().color(GOLD_TEXT));
                // Guardian copy GC-2 — the name mark, as a line under the name.
                if copied.contains(slot) {
                    ui.label(egui::RichText::new(crate::chat_ui::COPY_MARK).small().color(egui::Color32::from_rgb(170, 200, 230)));
                }
                if let Some(note) = crate::look_alike::note_for_npub(known, &id.handle, &id.npub) {
                    ui.label(egui::RichText::new(note).small().color(egui::Color32::from_rgb(230, 190, 120)));
                }
                if id.npub.is_empty() {
                    ui.label(egui::RichText::new("guest — no verified npub").small().weak());
                } else {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&id.npub).small().monospace());
                        if ui.small_button("Copy").clicked() {
                            ctx.copy_text(id.npub.clone());
                        }
                    });
                }
                ui.separator();
            }
        });
}

/// Paint read-on-look text inside the viewing seat's safe area. A
/// painter has no hit target, so reading a board cannot take focus.
pub(crate) fn draw_sign_text(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    seat: usize,
    text: &str,
    large: bool,
) {
    let safe = crate::craft_ui::viewport_points(ctx, viewport).shrink(8.0);
    if text.trim().is_empty() || !safe.is_positive() {
        return;
    }

    let pad = egui::vec2(10.0, 6.0);
    let width = (safe.width().min(if large { 364.0 } else { 280.0 }) - 2.0 * pad.x).max(1.0);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new(("sign-readout", seat)),
    )).with_clip_rect(safe);
    let font = egui::FontId::proportional(if large { 20.0 } else { 15.0 });
    let galley = painter.layout(text.to_owned(), font, GOLD_TEXT, width);
    let size = galley.size() + 2.0 * pad;
    let top = (safe.top() + 0.18 * safe.height()).min(safe.bottom() - size.y).max(safe.top());
    let origin = egui::pos2(safe.center().x - size.x / 2.0, top);
    let card = egui::Rect::from_min_size(origin, size);
    painter.rect_filled(card, 5.0, egui::Color32::from_rgba_unmultiplied(36, 30, 24, 236));
    painter.galley(card.min + pad, galley, GOLD_TEXT);
}

#[cfg(test)]
#[test]
fn sign_readout_stays_in_each_seat_and_does_not_capture_the_pointer() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(536.0, 302.0));
    let content = egui::Rect::from_min_max(egui::pos2(32.0, 12.0), egui::pos2(526.0, 296.0));
    let raw = egui::RawInput {
        screen_rect: Some(screen),
        safe_area_insets: Some(crate::ui_safe_area::egui_insets(screen.size(), content, 1.0)),
        events: vec![egui::Event::PointerMoved(egui::pos2(148.0, 80.0))],
        ..Default::default()
    };
    let first = ViewportRect::full(268, 302);
    let second = ViewportRect { x: 268, ..first };
    let out = ctx.run(raw, |ctx| {
        draw_sign_text(ctx, &first, 0, "To the bothy. Follow the old road past the turning wheel.", false);
        draw_sign_text(ctx, &second, 1, "To the quarry. Watch for the break in the rail before the pool.", true);
        // Check while this pass still owns its available rectangle.
        // Outside a pass egui has already reset that rectangle.
        assert!(!ctx.egui_wants_pointer_input());
    });
    let labels: Vec<_> = out.shapes.iter().filter_map(|shape| {
        if let egui::Shape::Text(text) = &shape.shape {
            Some((text.galley.job.text.as_str(), shape.clip_rect, text.galley.size().y))
        } else {
            None
        }
    }).collect();
    let (_, left, left_height) = *labels.iter().find(|(s, _, _)| s.starts_with("To the bothy")).unwrap();
    let (_, right, right_height) = *labels.iter().find(|(s, _, _)| s.starts_with("To the quarry")).unwrap();
    assert!(content.contains_rect(left) && content.contains_rect(right));
    assert!(left.right() < right.left());
    assert!(right_height > left_height);
}

/// TB-10 ("i dont get it") — pick the held-Plan guidance line. Pure so the
/// wall-vs-floor overload is unit-tested: right-click on a WALL face hangs
/// the plan as a picture (and consumes it!), on the ground it opens the
/// build dialog. The hint warns which one the current aim will do.
pub fn plan_hint_text(aiming_at_wall: bool) -> &'static str {
    if aiming_at_wall {
        "📜 Careful — right-click on a WALL hangs this plan as a picture. Aim at the GROUND to build it."
    } else {
        "📜 Right-click the ground to open this plan and build it"
    }
}

fn touch_hint(ctx: &egui::Context, vp: ViewportPts) -> (egui::Pos2, f32) {
    let (anchor, width) = crate::touch_input::TouchLayout::for_hud(ctx).hint(vp.width, vp.height);
    (anchor + egui::vec2(vp.x, vp.y), (width - 34.0).max(64.0))
}

fn hint_position(ctx: &egui::Context, vp: ViewportPts) -> (egui::Pos2, egui::Align2, f32) {
    if crate::touch_input::is_touch_device() {
        let (anchor, width) = touch_hint(ctx, vp);
        (anchor, egui::Align2::CENTER_TOP, width)
    } else {
        let (anchor, width) = hotbar_hint_place(vp);
        (anchor, egui::Align2::CENTER_BOTTOM, width)
    }
}

fn held_plan_hint(aiming_at_wall: bool, touch: bool, guiding: bool) -> &'static str {
    if !touch {
        plan_hint_text(aiming_at_wall)
    } else if aiming_at_wall {
        "Place on a wall hangs the Plan as a picture. Aim at the ground to build."
    } else if guiding {
        "Select a block to build. Tap Steps for materials."
    } else {
        "Aim at the ground and tap Place to open the Plan."
    }
}

/// TB-10 — persistent hint while a Plan is the held item.
/// (The old guidance was a single 4-second toast at gift time — gone by the
/// time a kid experimented; this stays up while the plan is in hand.)
pub fn draw_plan_hint(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, aiming_at_wall: bool, guiding: bool) {
    let vp = ViewportPts::usable(ctx, viewport);
    let (anchor, pivot, wrap_w) = hint_position(ctx, vp);
    egui::Area::new(egui::Id::new(("plan_hint", player_index)))
        .fixed_pos(anchor)
        .pivot(pivot)
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(12, 12, 16, 210))
                .show(ui, |ui| {
                    ui.set_max_width(wrap_w);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(held_plan_hint(aiming_at_wall, crate::touch_input::is_touch_device(), guiding))
                                .size(14.0)
                                .color(egui::Color32::from_rgb(255, 220, 140)),
                        )
                        .wrap(),
                    );
                });
        });
}

/// The gap between a hint box over the hotbar and the hotbar's top edge.
const HOTBAR_HINT_GAP: f32 = 6.0;

/// Where a hint box over the hotbar goes (the held-Plan hint, the ghost placer's keys), in points: the
/// bottom-centre anchor for an `Align2::CENTER_BOTTOM` pivot and the width its text wraps at. Pinned by its
/// bottom edge just over the hotbar, so a hint that wraps grows upward, never down over the hotbar.
/// Device check 2026-12-11: the wall warning wrapped to two lines from a fixed top and its second line
/// covered the hotbar's top edge.
fn hotbar_hint_place(vp: ViewportPts) -> (egui::Pos2, f32) {
    let top = hud_stack(vp, hud_scale(vp.width)).name_y;
    let anchor = egui::pos2(vp.x + vp.width / 2.0, top - HOTBAR_HINT_GAP);
    let wrap_w = (vp.width - 32.0).clamp(160.0, 520.0);
    (anchor, wrap_w)
}

/// The ghost placer's one line, its keys as bound.
pub fn ghost_controls_text(keys: &Bindings) -> String {
    format!(
        "{}: build here  ·  {}/{}: rotate  ·  {}: cancel",
        sentence_case(&keys.hint(Action::Attack)),
        keys.hint(Action::PlanRotateCcw),
        keys.hint(Action::PlanRotateCw),
        sentence_case(&keys.hint(Action::Use)),
    )
}

/// [`ghost_controls_text`] for a seat playing with a controller.
pub const GHOST_CONTROLS_PAD: &str = "RT: build here  ·  LB/RB: rotate  ·  LT: cancel";

/// "Left click" reads "Left-click" at the start of a hint line, as it always
/// has; any other label is left as it is.
fn sentence_case(label: &str) -> String {
    match label {
        "Left click" => "Left-click".to_string(),
        "Right click" => "Right-click".to_string(),
        "Middle click" => "Middle-click".to_string(),
        other => other.to_string(),
    }
}

/// TB-10 — persistent ghost-placement controls (replaces the 4-second toast).
///
/// [D] (S3, review of C3c, 2026-11-19) — `quote_line` is the seat's current quote (`plan_ui::ghost_price_line`),
/// shown for the ghost's whole life under the keys, for every seat: it is refreshed with the tint each frame,
/// so it never goes stale and never expires. `None` in Creative (nothing is locked).
pub fn draw_ghost_controls(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    controls_line: String,
    quote_line: Option<&str>,
    notice: Option<&str>,
) {
    let vp = ViewportPts::usable(ctx, viewport);
    let (anchor, pivot, wrap_w) = hint_position(ctx, vp);
    egui::Area::new(egui::Id::new(("ghost_controls", player_index)))
        .fixed_pos(anchor)
        .pivot(pivot)
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(12, 12, 16, 210))
                .show(ui, |ui| {
                    ui.set_max_width(wrap_w);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(if crate::touch_input::is_touch_device() {
                                "Turn the Plan, then tap Build or Cancel.".to_owned()
                            } else {
                                controls_line
                            })
                                .size(14.0)
                                .color(egui::Color32::LIGHT_GRAY),
                        )
                        .wrap(),
                    );
                    if let Some(message) = notice {
                        ui.add(
                            egui::Label::new(egui::RichText::new(message)
                                .size(14.0)
                                .color(egui::Color32::from_rgb(255, 202, 162)))
                                .wrap(),
                        );
                    }
                    if let Some(line) = quote_line {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(line)
                                    .size(14.0)
                                    .color(egui::Color32::from_rgb(230, 220, 150)),
                            )
                            .wrap(),
                        );
                    }
                });
        });
}

/// Overcast tint and weather cue behind the controls. Only the low
/// detail fallback draws moving drops in screen space.
pub fn draw_rain_overlay(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    tick: u64,
    rain: crate::rain::View,
    effect: crate::rain::Effect,
) {
    rain_overlay(ctx, viewport, tick, rain, effect, crate::touch_input::is_touch_device());
}

fn rain_overlay(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    tick: u64,
    rain: crate::rain::View,
    effect: crate::rain::Effect,
    touch: bool,
) {
    let ppp = ctx.pixels_per_point();
    let vp = ViewportPts::from_physical(viewport, ppp);
    let bounds = egui::Rect::from_min_size(egui::pos2(vp.x, vp.y), egui::vec2(vp.width, vp.height));
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new("rain_overlay"),
    )).with_clip_rect(bounds);
    // The storm remains visible outside the shelter. Let the local fire
    // keep more of its warmth when the player steps under cover.
    let tint = if rain.covered { 10 } else { 26 };
    painter.rect_filled(bounds, 0.0, egui::Color32::from_rgba_unmultiplied(40, 55, 80, tint));
    if rain.covered {
        // The same short cue at every detail level, including with no
        // audio device. Keep it inside this seat and clear of the reticle.
        if rain.show_cue() {
            let safe = bounds.intersect(ctx.content_rect());
            let text = painter.layout_no_wrap(
                "Under cover".to_string(), egui::FontId::proportional(14.0), egui::Color32::WHITE,
            );
            let centre = egui::pos2(safe.center().x, safe.top() + safe.height() * 0.26);
            let rect = egui::Rect::from_center_size(centre, text.size() + egui::vec2(18.0, 8.0));
            painter.rect_filled(rect, 6.0, egui::Color32::from_black_alpha(196));
            painter.galley(centre - text.size() * 0.5, text, egui::Color32::WHITE);
        }
        return;
    }
    if effect == crate::rain::Effect::Drops {
        return; // Streaks already fall in world space.
    }
    if effect == crate::rain::Effect::Still {
        let safe = bounds.intersect(ctx.content_rect());
        let cue = crate::touch_input::TouchLayout::for_hud(ctx)
            .rain_cue(safe.width(), safe.height()).translate(safe.min.to_vec2());
        painter.rect_filled(cue, 6.0, egui::Color32::from_black_alpha(176));
        painter.text(cue.center_top() + egui::vec2(0.0, 2.0), egui::Align2::CENTER_TOP,
            "Rain", egui::FontId::proportional(14.0), egui::Color32::WHITE);
        for dx in [-9.0, 0.0, 9.0] {
            let p = cue.center_bottom() + egui::vec2(dx, -7.0);
            painter.line_segment([p - egui::vec2(1.0, -2.5), p + egui::vec2(1.0, -2.5)],
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(190, 221, 249)));
        }
        return;
    }
    // Falling streaks — deterministic per-streak x + speed, animated by `tick`.
    let stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(180, 200, 230, 110));
    let span = vp.height + 24.0;
    let w = vp.width.max(1.0) as u32;
    for i in 0u32..70 {
        let hsh = i.wrapping_mul(2_654_435_761);
        let x = vp.x + (hsh % w) as f32;
        let speed = 6.0 + ((hsh >> 5) % 40) as f32 * 0.15;
        let seed = ((hsh >> 11) % 1000) as f32;
        // Wrapped first: a saved world's tick grows past what an f32 counts in ones.
        let y = vp.y + (((tick % (1 << 20)) as f32 * speed + seed) % span) - 12.0;
        painter.line_segment([egui::pos2(x, y), egui::pos2(x - 2.5, y + 13.0)], stroke);
    }
    // The touch objective and the campfire reading share this spot. The
    // moving drops already show that it is raining.
    if !effect.names_rain(touch) {
        return;
    }
    // Indicator (plain text — the egui font may lack weather glyphs).
    painter.text(
        egui::pos2(vp.x + vp.width * 0.5, vp.y + 8.0),
        egui::Align2::CENTER_TOP,
        "Rain",
        egui::FontId::proportional(13.0),
        egui::Color32::from_rgba_unmultiplied(200, 215, 235, 170),
    );
}

/// Draw the last baked map in the top-right corner of this player's viewport.
#[allow(clippy::too_many_arguments)]
pub fn draw_minimap(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    pidx: usize,
    texture: Option<&egui::TextureHandle>,
    yaw: f32,
    player_pos: glam::Vec3,
    blocks_per_pixel: f32,
    waypoints: &[crate::waypoint::Waypoint],
) {
    let Some(tex) = texture else {
        return;
    };
    let vp = ViewportPts::usable(ctx, viewport);
    let (x, y, size) = if crate::touch_input::is_touch_device() {
        let rect = crate::touch_input::minimap_rect(vp.width, vp.height);
        let rect = crate::touch_input::TouchLayout::for_hud(ctx).place_rect(vp.width, rect);
        (vp.x + rect.left(), vp.y + rect.top(), rect.width())
    } else {
        let side = crate::minimap::MINIMAP_DISPLAY_PTS;
        (vp.x + vp.width - side - 8.0, vp.y + 8.0, side)
    };
    egui::Area::new(egui::Id::new(("minimap", pidx)))
        .order(egui::Order::Foreground)
        // Task 16 — display-only: keep out of egui hit-testing so hovering it
        // can't trip the `wants_pointer_input()` gameplay gate.
        .interactable(false)
        .fixed_pos(egui::pos2(x, y))
        .show(ctx, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
            let painter = ui.painter();
            // Backdrop covers transparent (unexplored) map pixels, then the map.
            painter.rect_filled(
                rect,
                4.0,
                egui::Color32::from_rgba_unmultiplied(20, 22, 28, 200),
            );
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            painter.rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(2.0_f32, egui::Color32::from_gray(30)),
                egui::StrokeKind::Inside,
            );
            // Waypoint dots. Project each onto the map (north-up) relative to the
            // player; only those inside the frame draw (off-map pins show on the
            // full-screen map). One texture-pixel = `pts_per_px` on screen.
            let centre = rect.center();
            let pts_per_px = size / crate::minimap::MINIMAP_TEX_PX as f32;
            for w in waypoints {
                let (dpx, dpz) = crate::minimap::project_to_map(
                    w.pos[0] as f32,
                    w.pos[2] as f32,
                    player_pos.x,
                    player_pos.z,
                    blocks_per_pixel,
                );
                let p = centre + egui::vec2(dpx * pts_per_px, dpz * pts_per_px);
                if !rect.contains(p) {
                    continue;
                }
                let col = egui::Color32::from_rgb(w.colour[0], w.colour[1], w.colour[2]);
                painter.circle_filled(p, 3.5, col);
                painter.circle_stroke(p, 3.5, egui::Stroke::new(1.0_f32, egui::Color32::BLACK));
            }
            // Heading arrow at the centre. Forward on a north-up map is
            // (−sin yaw, −cos yaw); its right-perpendicular is (cos yaw, −sin yaw).
            let c = rect.center();
            let (s, co) = yaw.sin_cos();
            let fwd = egui::vec2(-s, -co);
            let right = egui::vec2(co, -s);
            let tip = c + fwd * 8.0;
            let bl = c - fwd * 5.0 + right * 5.0;
            let br = c - fwd * 5.0 - right * 5.0;
            painter.add(egui::Shape::convex_polygon(
                vec![tip, bl, br],
                egui::Color32::WHITE,
                egui::Stroke::new(1.0_f32, egui::Color32::BLACK),
            ));
        });
}

/// Guided build-along — the "how do you want this built?" choice shown after
/// confirming a plan's placement with the materials in hand (or in Creative).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildChoice {
    None,
    /// Build it automatically (the animated builder).
    Auto,
    /// Build it myself, guided one block at a time.
    GuideBlocks,
    /// Build it myself, guided one layer at a time (the Lego-instructions read).
    GuideLayers,
    /// Back out — keep the plan, place nothing.
    Cancel,
}

/// Render the build-choice panel. Returns the player's pick this frame. Pure UI.
pub fn draw_build_choice(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    plan_name: &str,
    quote_line: Option<&str>,
    crew_line: Option<&str>,
) -> BuildChoice {
    let id = egui::Id::new(("build_choice", player_index));
    let mut choice = BuildChoice::None;
    let pad = crate::window_pad::begin(ctx, player_index);
    let cancelled = crate::craft_ui::panel::show(
        ctx, viewport, id, "Build a Plan", "Cancel", egui::vec2(460.0, 384.0),
        |ui| {
            if !pad.is_empty() {
                ui.weak(pad);
            }
            // Keep every material before the commitment. A changed quote
            // starts at the top again, even after scrolling the previous one.
            egui::ScrollArea::vertical()
                .id_salt((id, plan_name, quote_line))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    crate::window_pad::scroll(ui);
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Label::new(
                            egui::RichText::new(crate::display_text::plan_name(plan_name))
                                .size(18.0).strong().color(egui::Color32::from_rgb(230, 220, 150)),
                        ).wrap());
                        if let Some(line) = quote_line {
                            ui.add_space(6.0);
                            ui.add(egui::Label::new(
                                egui::RichText::new(line).size(14.0).color(egui::Color32::from_rgb(230, 220, 150)),
                            ).wrap());
                        }
                        if let Some(line) = crew_line {
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(
                                egui::RichText::new(line).size(14.0).color(egui::Color32::from_rgb(190, 220, 170)),
                            ).wrap());
                        }
                        ui.add_space(8.0);
                        for (label, colour, action) in [
                            ("Build it automatically", [45, 111, 58], BuildChoice::Auto),
                            ("Guide me — block by block", [52, 94, 137], BuildChoice::GuideBlocks),
                            ("Guide me — layer by layer", [52, 84, 137], BuildChoice::GuideLayers),
                        ] {
                            let width = ui.available_width().min(320.0);
                            let [r, g, b] = colour;
                            let button = egui::Button::new(
                                egui::RichText::new(label).size(15.0).color(egui::Color32::WHITE),
                            ).fill(egui::Color32::from_rgb(r, g, b)).min_size(egui::vec2(width, 44.0));
                            if crate::window_pad::button(ui, label, quote_line, true, button) {
                                choice = action;
                            }
                        }
                    });
                });
        },
    );
    crate::window_pad::end(ctx, player_index);
    if cancelled {
        return BuildChoice::Cancel;
    }
    choice
}

/// Trials (Race) — the live race clock: current time big, your best below.
/// Top-centre so it reads like a race timer.
#[allow(clippy::too_many_arguments)]
pub fn draw_trial_clock(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    name: &str,
    elapsed_ticks: u32,
    best_ticks: Option<u32>,
    blocks_done: u32,
    blocks_total: u32,
) {
    if crate::touch_input::is_touch_device() {
        let time = crate::trials::format_time(elapsed_ticks);
        let label = if blocks_total > 0 {
            format!("{time}   ·   {blocks_done}/{blocks_total} blocks")
        } else {
            time
        };
        touch_trial::draw(ctx, viewport, label);
        return;
    }
    let ppp = ctx.pixels_per_point();
    let vp = ViewportPts::from_physical(viewport, ppp);
    egui::Area::new(egui::Id::new("trial_clock"))
        .order(egui::Order::Foreground)
        // Task 16 — display-only: don't hit-test (see sign_readout).
        .interactable(false)
        .fixed_pos(egui::pos2(vp.x + vp.width / 2.0 - 90.0, vp.y + 10.0))
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(15, 25, 40, 210))
                .show(ui, |ui| {
                    ui.set_width(170.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(format!("⚡ {name}"))
                                .size(12.0)
                                .color(egui::Color32::from_rgb(150, 205, 255)),
                        );
                        ui.label(
                            egui::RichText::new(crate::trials::format_time(elapsed_ticks))
                                .size(26.0)
                                .strong()
                                .color(egui::Color32::WHITE),
                        );
                        // Distance progress — "how far have I run?" the clock alone
                        // never answered. A bar + "X / N blocks" readout.
                        if blocks_total > 0 {
                            let frac = (blocks_done as f32 / blocks_total as f32).clamp(0.0, 1.0);
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(150.0)
                                    .fill(egui::Color32::from_rgb(120, 200, 255))
                                    .text(
                                        egui::RichText::new(format!(
                                            "{blocks_done} / {blocks_total} blocks"
                                        ))
                                        .size(11.0)
                                        .strong(),
                                    ),
                            );
                        }
                        let best = match best_ticks {
                            Some(t) => format!("best {}", crate::trials::format_time(t)),
                            None => "first run!".to_string(),
                        };
                        ui.label(
                            egui::RichText::new(best)
                                .size(12.0)
                                .color(egui::Color32::from_rgb(255, 220, 130)),
                        );
                    });
                });
        });
}

#[path = "hud_ui_results.rs"]
mod results;
pub use results::{draw_scenario_end_screen, draw_trial_complete};

/// Test Lab — a small top-centre banner keeping the active mission's "what to
/// test" visible after the player closes Satoshi's dialogue. `title` is the
/// current mission, or `None` once they're all done / before the first talk.
pub fn draw_mission_banner(ctx: &egui::Context, viewport: &ViewportRect, title: Option<&str>) {
    let ppp = ctx.pixels_per_point();
    let vp = ViewportPts::from_physical(viewport, ppp);
    let text = match title {
        Some(t) => format!("🧪 Test Lab — try: {t}   (talk to Satoshi to report)"),
        None => "🧪 Test Lab — find Satoshi for a mission".to_string(),
    };
    egui::Area::new(egui::Id::new("mission_banner"))
        .order(egui::Order::Foreground)
        // Task 16 — display-only: don't hit-test (see sign_readout).
        .interactable(false)
        .fixed_pos(egui::pos2(vp.x + vp.width / 2.0 - 230.0, vp.y + 8.0))
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(15, 30, 45, 220))
                .show(ui, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(
                        egui::RichText::new(text)
                            .size(13.0)
                            .color(egui::Color32::from_rgb(150, 205, 255)),
                    );
                });
        });
}

/// The build-guide panel. `inventory` is `Some` in Survival only — it drives
/// the "you're still short of…" call-out; in Creative materials are free, so
/// the caller passes `None` and the shortfall block never renders.
pub fn draw_build_guide_panel(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    guide: &crate::build_guide::BuildGuide,
    world: &crate::world::World,
    registry: &crate::block::BlockRegistry,
    inventory: Option<&crate::inventory::Inventory>,
) {
    let name = crate::display_text::plan_name(&guide.name);
    let guide::Report { correct, missing, wrong, total, step_needs, layer, short, remaining } =
        guide::report(guide, world, inventory);
    let vp = ViewportPts::usable(ctx, viewport);
    egui::Area::new(egui::Id::new("build_guide_panel"))
        .order(egui::Order::Foreground)
        // Task 16 — display-only: don't hit-test (see sign_readout).
        .interactable(false)
        .fixed_pos(egui::pos2(vp.x + 8.0, vp.y + 84.0))
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style()).show(ui, |ui| {
                ui.set_max_width(220.0);
                ui.label(egui::RichText::new(format!("📐 {name}")).strong());
                ui.label(format!(
                    "Done {correct}/{total}   missing {missing}   wrong {wrong}"
                ));
                // Build-along step indicator. In a stepped mode it counts real
                // steps ("Step 3 of 12"); in the whole-plan mode it falls back
                // to the derived lowest-unfinished-layer walk.
                if guide.mode.is_stepped() {
                    let total_steps = guide.steps.len();
                    if guide.current_step < total_steps {
                        let n = guide.current_step + 1;
                        let what = match guide.mode {
                            crate::build_steps::StepMode::Layers => {
                                "place the glowing layer"
                            }
                            _ => "place the glowing block",
                        };
                        ui.label(
                            egui::RichText::new(format!("Step {n} of {total_steps} — {what}"))
                                .color(egui::Color32::from_rgb(170, 200, 255))
                                .strong(),
                        );
                    }
                    if !step_needs.is_empty() {
                        let line = step_needs
                            .iter()
                            .take(4)
                            .map(|(b, n)| format!("{n}× {}", crate::item::Item::Block(*b).name(registry)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.label(
                            egui::RichText::new(format!("This step: {line}"))
                                .color(egui::Color32::from_rgb(200, 215, 240)),
                        );
                    }
                } else if let Some((idx, total_layers)) = layer {
                    ui.label(
                        egui::RichText::new(format!(
                            "Layer {idx} of {total_layers} — place the glowing blocks"
                        ))
                        .color(egui::Color32::from_rgb(170, 200, 255)),
                    );
                }
                // Survival: what you haven't got yet — the "go and gather this"
                // list. Emphasised above the full material list because it's the
                // bit that sends you back out to mine.
                if !short.is_empty() {
                    ui.separator();
                    ui.label(
                        egui::RichText::new("Go and gather:")
                            .color(egui::Color32::from_rgb(255, 190, 110))
                            .strong(),
                    );
                    for (b, n) in short.iter().take(6) {
                        ui.label(
                            egui::RichText::new(format!("  {n}× {}", crate::item::Item::Block(*b).name(registry)))
                                .color(egui::Color32::from_rgb(255, 210, 150)),
                        );
                    }
                    if short.len() > 6 {
                        ui.label(
                            egui::RichText::new(format!("  … +{} more", short.len() - 6)).weak(),
                        );
                    }
                }
                if remaining.is_empty() {
                    ui.label(egui::RichText::new("Complete! ✓").color(egui::Color32::LIGHT_GREEN));
                } else {
                    ui.separator();
                    ui.label(egui::RichText::new("Still need:").weak());
                    for (b, n) in remaining.iter().take(10) {
                        ui.label(format!("  {n}× {}", crate::item::Item::Block(*b).name(registry)));
                    }
                    if remaining.len() > 10 {
                        ui.label(egui::RichText::new(format!("  … +{} more", remaining.len() - 10)).weak());
                    }
                }
                ui.label(
                    egui::RichText::new(format!(
                        "Guiding {} · /buildguide mode block|layer|whole · /buildguide off to clear",
                        guide.mode.label()
                    ))
                    .small()
                    .weak(),
                );
            });
        });
}

/// Width threshold below which HUD elements (hotbar, hearts, hunger) shrink
/// to keep an ergonomic margin inside the viewport. 720 is the picked floor
/// per spec 14 phase 5: 1080p TV quad (960×540) stays at full size; sub-
/// 1080p windows (e.g. 1280×720 → 640×360 quads) get the scaled HUD.
const HUD_SHRINK_THRESHOLD: u32 = 720;

/// A viewport expressed in egui *points* (physical px ÷ pixels_per_point).
/// `ViewportRect` is in physical pixels because it doubles as the wgpu
/// `set_viewport`/scissor rect, but egui `Area` positions and painter coords
/// are in points. Converting once per HUD element keeps the HUD on-screen at
/// `devicePixelRatio` > 1 (mobile) and on HiDPI native displays; on a standard
/// display (ppp == 1) it is a no-op. See `docs/spec/03-rendering.md` §1.6.
#[derive(Clone, Copy)]
struct ViewportPts {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl ViewportPts {
    /// A panel uses the intersection with the platform safe area. Full-screen
    /// lens and weather effects still use the entire rendered viewport.
    fn usable(ctx: &egui::Context, viewport: &ViewportRect) -> Self {
        let rect = crate::craft_ui::viewport_points(ctx, viewport);
        Self { x: rect.left(), y: rect.top(), width: rect.width(), height: rect.height() }
    }

    fn from_physical(v: &ViewportRect, pixels_per_point: f32) -> Self {
        let ppp = pixels_per_point.max(1.0);
        Self {
            x: v.x as f32 / ppp,
            y: v.y as f32 / ppp,
            width: v.width as f32 / ppp,
            height: v.height as f32 / ppp,
        }
    }
}

/// HUD-element scale factor for a given viewport width *in points*. 1.0 above
/// the shrink threshold, 0.75 below. Width is points (not physical px) so the
/// HUD shrinks on the perceived size, consistently across DPI.
pub(crate) fn hud_scale(viewport_width_pts: f32) -> f32 {
    if viewport_width_pts < HUD_SHRINK_THRESHOLD as f32 { 0.75 } else { 1.0 }
}

/// Hotbar slot geometry in egui *points*, for a viewport of `vp_w`×`vp_h` points
/// anchored at (`vp_x`,`vp_y`). The single source of truth shared by
/// [`draw_hotbar`] (drawing) and `touch_input::classify_zone` (hit-testing), so
/// a tapped slot is always the slot you see — the same guarantee
/// `touch_input::layout_buttons` gives the action buttons.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HotbarGeom {
    /// Left edge of the viewport this was laid out in.
    pub vp_x: f32,
    /// Left edge of slot 0.
    pub x: f32,
    /// Top edge of the slot row.
    pub y: f32,
    /// Slot side length.
    pub slot: f32,
    /// Gap between slots.
    pub gap: f32,
    /// Total width across all 9 slots + 8 gaps.
    pub total_w: f32,
}

impl HotbarGeom {
    /// Default off-hand box (`x`, `y`, side), one slot left of the hotbar
    /// with a double gap. Both painting and tapping place it via TouchLayout.
    ///
    /// On a viewport too narrow to leave room beside the hotbar it sits above
    /// the first slot instead, so the box is always on screen.
    pub fn offhand_box(&self) -> (f32, f32, f32) {
        let left = self.x - self.gap * 2.0 - self.slot;
        if left >= self.vp_x {
            (left, self.y, self.slot)
        } else {
            (self.x, self.y - self.gap * 2.0 - self.slot, self.slot)
        }
    }
}

pub(crate) fn hotbar_geom(vp_x: f32, vp_y: f32, vp_w: f32, vp_h: f32) -> HotbarGeom {
    // Even a narrow portrait viewport needs all nine slots and the off-hand
    // on one line. Keep the middle slot centred on the view.
    let scale = hud_scale(vp_w).min(((vp_w - 12.0) / 576.0).max(0.01));
    let slot = 48.0 * scale;
    let gap = 4.0 * scale;
    let total_w = 9.0 * slot + 8.0 * gap;
    HotbarGeom {
        vp_x,
        x: vp_x + vp_w / 2.0 - total_w / 2.0,
        y: vp_y + vp_h - 16.0 - slot,
        slot,
        gap,
        total_w,
    }
}

/// Icon size for the hearts + hunger rows. Bumped 14 → 20 (#12) so the
/// status bars read clearly; scaled by `hud_scale` on narrow viewports.
const HUD_ICON: f32 = 20.0;

/// Vertical anchors for the bottom-centre HUD stack. Before #12 the hearts,
/// hunger, block-name, and armour rows used independent magic offsets from the
/// viewport bottom and overlapped each other AND the hotbar. They now stack
/// strictly upward from the hotbar's top edge with explicit gaps, so adding
/// rows (dynamic 4-12 health/hunger capacity) can't push anything into the
/// hotbar. Mirrors `draw_hotbar`'s `height - 16 - 48*scale` top edge.
struct HudStack {
    hearts_y: f32,
    hunger_y: f32,
    /// W2 — breath bubbles, one row above hunger (drawn only underwater /
    /// refilling, but the row is always reserved so nothing jumps).
    bubbles_y: f32,
    name_y: f32,
}

fn hud_stack(vp: ViewportPts, scale: f32) -> HudStack {
    let hotbar_top = hotbar_geom(vp.x, vp.y, vp.width, vp.height).y;
    let icon = HUD_ICON * scale;
    let gap = 6.0 * scale;
    let hearts_y = hotbar_top - icon - gap;
    let hunger_y = hearts_y - icon - gap;
    let bubbles_y = hunger_y - BUBBLE_ICON * scale - gap;
    let name_y = bubbles_y - 18.0 * scale - gap;
    HudStack { hearts_y, hunger_y, bubbles_y, name_y }
}

/// The gap between the toast and the held item's name row under it.
const TOAST_GAP: f32 = 8.0;

/// How far above the screen's bottom edge the toast's bottom sits, in points, on a screen of
/// `screen_w` x `screen_h` points: over the held item's name row (`HudStack::name_y`), never on it.
/// Device check 2026-12-11: the toast sat 134 points up, across the name row, so a Plan's refusal read
/// "Foundation isn't! Railway Station : fill underneath" with the held Plan's name drawn through it.
pub(crate) fn toast_lift(screen_w: f32, screen_h: f32) -> f32 {
    let vp = ViewportPts { x: 0.0, y: 0.0, width: screen_w, height: screen_h };
    screen_h - hud_stack(vp, hud_scale(screen_w)).name_y + TOAST_GAP
}

/// The toast (one message, bottom centre, over the HUD's name row: [`toast_lift`]). Wraps: the host and
/// join toasts carry a full sentence (an address, or why hosting failed), which a fixed single line clipped.
pub fn draw_toast_box(ctx: &egui::Context, msg: &str) {
    let screen = ctx.content_rect();
    let vp = ViewportPts { x: screen.left(), y: screen.top(), width: screen.width(), height: screen.height() };
    let (anchor, pivot, wrap_w) = if crate::touch_input::is_touch_device() {
        hint_position(ctx, vp)
    } else {
        let lift = toast_lift(screen.width(), screen.height());
        (screen.center_bottom() - egui::vec2(0.0, lift), egui::Align2::CENTER_BOTTOM, (screen.width() - 64.0).clamp(240.0, 560.0))
    };
    egui::Area::new(egui::Id::new("toast"))
        .fixed_pos(anchor)
        .pivot(pivot)
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(20, 37, 40, 240))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(180, 135, 85)))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.set_max_width(wrap_w);
                    ui.add(
                        egui::Label::new(egui::RichText::new(msg).size(16.0).color(egui::Color32::from_rgb(246, 233, 206)))
                            .wrap(),
                    );
                });
        });
}

/// W2 — breath bubble size (a touch smaller than hearts/hunger).
const BUBBLE_ICON: f32 = 16.0;
const BUBBLE_FULL: egui::Color32 = egui::Color32::from_rgb(110, 190, 255);
const BUBBLE_EMPTY: egui::Color32 = egui::Color32::from_rgba_premultiplied(25, 40, 60, 120);

/// W2 — the 10-bubble breath bar (Spec 05 §1.5.1), one row above hunger.
/// The caller draws it only while underwater or refilling
/// (`survival::show_breath_bar`); `bubbles` is `survival::breath_bubbles`.
pub fn draw_breath(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, bubbles: u8) {
    let n = crate::survival::BREATH_BUBBLES as usize;
    let vp = ViewportPts::usable(ctx, viewport);
    let scale = hud_scale(vp.width);
    let size = BUBBLE_ICON * scale;
    let gap = 3.0 * scale;
    let total_w = n as f32 * (size + gap) - gap;
    let x = vp.x + vp.width / 2.0 - total_w / 2.0;
    let y = hud_stack(vp, scale).bubbles_y;

    egui::Area::new(egui::Id::new(("breath", player_index)))
        .fixed_pos(egui::pos2(x, y))
        .interactable(false)
        .show(ctx, |ui| {
            // A decorative row has no minimum button height on touch.
            ui.spacing_mut().interact_size.y = size;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
                for i in 0..n {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
                    let fill = if i < bubbles as usize { BUBBLE_FULL } else { BUBBLE_EMPTY };
                    ui.painter().rect_filled(rect, size / 2.0, fill);
                }
            });
        });
}

/// W2 — the hurt flash: a subtle red vignette at the viewport EDGES (never a
/// full-screen flash). `alpha` is `PlayerCombat::hurt_vignette_alpha` (≤ 0.35,
/// fading over ~0.4 s); zero draws nothing. A band of `EDGE` × the shorter
/// side runs from `alpha` at the edge to transparent at its inner rim.
pub fn draw_hurt_vignette(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, alpha: f32) {
    const EDGE: f32 = 0.18;
    let alpha = alpha.clamp(0.0, crate::survival::HURT_VIGNETTE_MAX_ALPHA);
    if alpha <= 0.0 {
        return;
    }
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let band = vp.width.min(vp.height) * EDGE;
    if band <= 0.0 {
        return;
    }
    let edge = egui::Color32::from_rgba_unmultiplied(200, 20, 20, (alpha * 255.0).round() as u8);
    let clear = egui::Color32::TRANSPARENT;
    let (x0, y0) = (vp.x, vp.y);
    let (x1, y1) = (vp.x + vp.width, vp.y + vp.height);
    let outer = [
        egui::pos2(x0, y0),
        egui::pos2(x1, y0),
        egui::pos2(x1, y1),
        egui::pos2(x0, y1),
    ];
    let inner = [
        egui::pos2(x0 + band, y0 + band),
        egui::pos2(x1 - band, y0 + band),
        egui::pos2(x1 - band, y1 - band),
        egui::pos2(x0 + band, y1 - band),
    ];
    let mut mesh = egui::epaint::Mesh::default();
    for p in outer {
        mesh.colored_vertex(p, edge);
    }
    for p in inner {
        mesh.colored_vertex(p, clear);
    }
    // Four trapezoids (two triangles each) between the outer and inner rims.
    for k in 0..4u32 {
        let n = (k + 1) % 4;
        mesh.add_triangle(k, n, 4 + k);
        mesh.add_triangle(n, 4 + n, 4 + k);
    }
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new(("hurt_vignette", player_index)),
    ));
    painter.add(egui::Shape::mesh(mesh));
}

/// Rolling-window performance samples surfaced in the F3 debug overlay.
/// Native and web measure playing frames and complete logical ticks.
#[derive(Default, Clone, Copy)]
pub struct PerfSamples {
    /// Mean frame time (ms) over the rolling window. `None` = no samples
    /// or platform doesn't expose them.
    pub frame_ms_mean: Option<f32>,
    /// Mean tick time (ms) over the rolling window.
    pub tick_ms_mean: Option<f32>,
    /// Slowest complete logical tick, including the host's simulation.
    pub tick_ms_worst: Option<f32>,
    /// Worst-case frame time (ms) in the window — useful for spike
    /// hunting under chunk streaming.
    pub frame_ms_worst: Option<f32>,
    /// Chunk/water/plant draw calls submitted last frame (Spec 39 A1). `None`
    /// when culling stats aren't available. Drops sharply when facing a wall.
    pub draw_calls: Option<u32>,
    /// Meshes skipped by frustum culling last frame (Spec 39 A1).
    pub culled: Option<u32>,
}

/// Extra read-outs the #44 debug overlay surfaces, bundled so `draw_hud`'s
/// signature gains one parameter rather than four. All cheap to compute at the
/// call site (yaw is a camera field; biome + light are single lookups).
#[derive(Clone, Copy)]
pub struct DebugReadout {
    /// Camera yaw in radians (for the compass facing line).
    pub yaw: f32,
    /// Biome label at the player's column (`Biome::name()`).
    pub biome: &'static str,
    /// Effective light level (0–15) at the targeted block, if any.
    pub light: Option<u8>,
    /// Wind, Copper & Electricity wave §2.3 — the breeze at the player's own
    /// height (word + speed + compass point). What tells a builder whether the
    /// spot they are standing on is worth a Windmill.
    pub wind: crate::wind::WindSample,
}

/// What the HUD shows in the off-hand box beside the hotbar.
#[derive(Clone, Copy)]
pub enum OffhandBox<'a> {
    /// No box: a draw with no off-hand to show (previews and tests).
    Hidden,
    /// The box, with nothing in it.
    Empty,
    /// The box, holding a stack.
    Holding(&'a crate::item::ItemStack),
}

/// Draw the full in-game HUD.
#[allow(clippy::too_many_arguments)]
pub fn draw_hud(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    inventory: &Inventory,
    selected_slot: usize,
    offhand: OffhandBox,
    registry: &BlockRegistry,
    egui_integration: &EguiIntegration,
    current_hp: f32,
    max_hp: f32,
    hunger: u8,
    max_hunger: u8,
    armour_points: u8,
    is_creative: bool,
    show_debug: bool,
    player_pos: glam::Vec3,
    world_time: u32,
    flying: bool,
    target_block: Option<[i32; 3]>,
    perf: PerfSamples,
    debug: DebugReadout,
) {
    draw_hotbar(ctx, viewport, player_index, inventory, selected_slot, offhand, registry, egui_integration);
    // Survival-only vitals. Creative takes no damage and never gets hungry,
    // so the hearts + hunger bars were just clutter there (2026-05-30
    // playtest: "in creative there is still hearts and hunger").
    if !is_creative {
        draw_hearts(ctx, viewport, player_index, current_hp, max_hp);
        draw_hunger(ctx, viewport, player_index, hunger, max_hunger);
        // #44 P2 — free-slot + arrow counts. Survival-only so Creative stays
        // uncluttered (mirrors the hearts/hunger suppression above). Saturation
        // outline is deferred — the food model tracks no saturation value yet.
        draw_vital_counts(
            ctx,
            viewport,
            player_index,
            inventory.free_slot_count(),
            inventory.arrow_count(),
        );
    }
    draw_armour_readout(ctx, viewport, player_index, armour_points);
    draw_block_name(ctx, viewport, player_index, inventory, selected_slot, registry);

    if show_debug {
        draw_debug_overlay(ctx, viewport, player_index, player_pos, world_time, flying, target_block, perf, debug);
    }
}

/// Spec 28e — small numeric badge near the hearts showing total
/// equipped armour points. Suppressed entirely when the player wears
/// nothing, so the HUD stays clean for unarmoured play.
fn draw_armour_readout(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    points: u8,
) {
    if points == 0 {
        return;
    }
    let vp = ViewportPts::usable(ctx, viewport);
    let scale = hud_scale(vp.width);
    // Keep armour opposite the free slot count even with twelve hearts.
    // Move the whole group, preserving the order of its icon and number.
    let y = hud_stack(vp, scale).hearts_y;
    let centre = vp.x + vp.width / 2.0;
    let (x, pivot) = match crate::touch_input::TouchLayout::for_hud(ctx) {
        crate::touch_input::TouchLayout::Standard => (centre - 206.0 * scale, egui::Align2::LEFT_TOP),
        crate::touch_input::TouchLayout::LeftHanded => (centre + 206.0 * scale, egui::Align2::RIGHT_TOP),
    };
    egui::Area::new(egui::Id::new(("armour_readout", player_index)))
        .pivot(pivot)
        .fixed_pos(egui::pos2(x, y))
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            // A decorative row has no minimum button height on touch.
            ui.spacing_mut().interact_size.y = 16.0 * scale;
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(16.0 * scale), egui::Sense::hover());
                crate::inventory_art::paint(ui.painter(), rect, crate::inventory_art::HUD + 7);
                ui.label(egui::RichText::new(points.to_string()).size(14.0 * scale).strong());
            });
        });
}

/// Spec 28d.nostrich v2 — small purple-feather badge in the top-
/// left corner showing the player's active Nostrich's Vow countdown.
/// Only renders when `vow.is_some()`; pure read, no side effects.
pub fn draw_nostrich_vow_badge(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    vow: Option<&crate::nostrich_vow::NostrichVow>,
) {
    let vp = ViewportPts::usable(ctx, viewport);
    let Some(v) = vow else { return };
    let origin = egui::pos2(
        vp.x + 16.0,
        vp.y + 16.0,
    );
    let mins = v.minutes_remaining();
    let secs_total = v.ticks_remaining / 20;
    let secs = secs_total % 60;
    let label = if mins > 0 {
        format!("🪶  Vow: {mins}m {secs}s")
    } else {
        format!("🪶  Vow: {secs}s")
    };
    egui::Area::new(egui::Id::new(("nostrich_vow_badge", player_index)))
        .fixed_pos(origin)
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(50, 25, 70, 220))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(label)
                            .size(14.0)
                            .color(egui::Color32::from_rgb(220, 170, 255))
                            .strong(),
                    );
                });
        });
}

/// Draw the 9-slot hotbar at the bottom centre of the viewport.
fn draw_hotbar(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    inventory: &Inventory,
    selected: usize,
    offhand: OffhandBox,
    registry: &BlockRegistry,
    egui_integration: &EguiIntegration,
) {
    let vp = ViewportPts::usable(ctx, viewport);
    // Shared with `touch_input::classify_zone` so the tappable slot rects line
    // up exactly with what's drawn here.
    let g = hotbar_geom(vp.x, vp.y, vp.width, vp.height);
    let slot_size = g.slot;
    let gap = g.gap;
    let hotbar_x = g.x;
    let hotbar_y = g.y;

    egui::Area::new(egui::Id::new(("hotbar", player_index)))
        .fixed_pos(egui::pos2(hotbar_x, hotbar_y))
        .interactable(false)
        .show(ctx, |ui| {
            // A decorative row has no minimum button height on touch.
            ui.spacing_mut().interact_size.y = slot_size;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
                for i in 0..9 {
                    let is_selected = i == selected;
                    let (rect, _response) = ui.allocate_exact_size(
                        egui::vec2(slot_size, slot_size),
                        egui::Sense::hover(),
                    );

                    crate::inventory_art::frame(ui.painter(), rect, is_selected, false);

                    // Item icon
                    if let Some(stack) = inventory.hotbar_slot(i) {
                        draw_stack_in_slot(ui, rect, stack, registry, egui_integration, vp.width);
                    }
                }
            });
        });

    // The off-hand box beside the hotbar. A tap on it swaps hands
    // (`touch_input::TouchZone::Offhand`); the F key does the same.
    if !matches!(offhand, OffhandBox::Hidden) {
        let (ox, oy, side) = crate::touch_input::TouchLayout::for_hud(ctx).offhand(&g);
        egui::Area::new(egui::Id::new(("offhand_box", player_index)))
            .fixed_pos(egui::pos2(ox, oy))
            .interactable(false)
            .show(ctx, |ui| {
                let (rect, _response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                crate::inventory_art::frame(ui.painter(), rect, false, true);
                match offhand {
                    OffhandBox::Holding(stack) => {
                        draw_stack_in_slot(ui, rect, stack, registry, egui_integration, vp.width);
                    }
                    // Show the swap gesture on glass and the binding on a keyboard.
                    OffhandBox::Empty if crate::touch_input::is_touch_device() => {
                        let stroke = egui::Stroke::new(1.8_f32, crate::brand::LANTERN);
                        let c = rect.center();
                        let d = side * 0.21;
                        for sign in [1.0, -1.0] {
                            let tip = c + egui::vec2(sign * d, -sign * d * 0.4);
                            ui.painter().line_segment([tip, tip - egui::vec2(sign * d * 2.0, 0.0)], stroke);
                            for dy in [-0.4, 0.4] {
                                ui.painter().line_segment([tip, tip - egui::vec2(sign * d * 0.4, d * dy)], stroke);
                            }
                        }
                    }
                    _ => {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "F",
                            egui::FontId::proportional((14.0 * hud_scale(vp.width)).max(11.0)),
                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
                        );
                    }
                }
            });
    }
}

/// Off-hand release (slice 5) — the shield's inventory icon: a board of the oak
/// planks tile with an iron rim and a boss, painted from the existing planks layer
/// (no new texture). Shared by the hotbar, the off-hand box and the inventory screen.
/// pt1124 (0.2.43) — the lens a spyglass is looked through: the view outside a
/// centred circle is dark, a thin brass rim rings the circle and a soft shadow
/// falls just inside it. The circle's diameter is [`SPYGLASS_LENS_SHARE`] of the
/// rect's shorter side. Paints only into `rect` (one viewport, in points).
pub(crate) const SPYGLASS_LENS_SHARE: f32 = 0.84;

pub(crate) fn paint_spyglass_lens(painter: &egui::Painter, rect: egui::Rect) {
    let painter = painter.with_clip_rect(rect);
    for (r_in, r_out, colour) in spyglass_lens_rings(rect) {
        painter.add(egui::Shape::mesh(ring_mesh(rect.center(), r_in, r_out, colour)));
    }
}

/// The lens's rings, painted in order, as `(inner radius, outer radius, colour)`
/// about the rect's centre: the soft shadow inside the rim (darkest at the rim),
/// the dark from the circle out past the far corner, then the brass rim and its
/// darker outer line. Explicit rings, not circle strokes (egui strokes a circle on
/// the outside of its radius, which put the dark and the shadow outside the rim).
pub(crate) fn spyglass_lens_rings(rect: egui::Rect) -> Vec<(f32, f32, egui::Color32)> {
    let r = rect.width().min(rect.height()) * SPYGLASS_LENS_SHARE * 0.5;
    let far = (rect.width() * 0.5).hypot(rect.height() * 0.5) + 4.0;
    let w = r * 0.018;
    let mut rings: Vec<(f32, f32, egui::Color32)> = [70u8, 45, 25, 12]
        .into_iter()
        .enumerate()
        .map(|(i, a)| (r - w * (i as f32 + 1.0), r - w * i as f32, egui::Color32::from_black_alpha(a)))
        .collect();
    rings.push((r, far, egui::Color32::from_rgb(8, 7, 6)));
    rings.push((r, r + 4.0, egui::Color32::from_rgb(150, 98, 46)));
    rings.push((r + 4.0, r + 5.5, egui::Color32::from_rgb(60, 38, 20)));
    rings
}

/// A flat ring between `r_in` and `r_out` about `c`, as triangles.
fn ring_mesh(c: egui::Pos2, r_in: f32, r_out: f32, colour: egui::Color32) -> egui::Mesh {
    const SEGMENTS: u32 = 160;
    let mut mesh = egui::Mesh::default();
    for k in 0..=SEGMENTS {
        let a = std::f32::consts::TAU * k as f32 / SEGMENTS as f32;
        let d = egui::vec2(a.cos(), a.sin());
        mesh.colored_vertex(c + d * r_in, colour);
        mesh.colored_vertex(c + d * r_out, colour);
    }
    for k in 0..SEGMENTS {
        let (i0, o0, i1, o1) = (2 * k, 2 * k + 1, 2 * k + 2, 2 * k + 3);
        mesh.add_triangle(i0, o0, o1);
        mesh.add_triangle(i0, o1, i1);
    }
    mesh
}

/// [`paint_spyglass_lens`] over one player's viewport, beneath the rest of the HUD
/// (its hotbar and hearts stay readable on top of the dark).
pub fn draw_spyglass_lens(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize) {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let rect = egui::Rect::from_min_size(egui::pos2(vp.x, vp.y), egui::vec2(vp.width, vp.height));
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new(("spyglass_lens", player_index))));
    paint_spyglass_lens(&painter, rect);
}

pub(crate) fn paint_shield_icon(painter: &egui::Painter, icon_rect: egui::Rect, egui_integration: &EguiIntegration) {
    paint_shield_board(painter, icon_rect, egui_integration.block_texture(crate::block::TEX_OAK_PLANKS));
}

pub(crate) fn paint_shield_board(painter: &egui::Painter, icon_rect: egui::Rect, plank: Option<egui::TextureId>) {
    // A shield is taller than wide: a board in the middle of the slot.
    let h = icon_rect.height();
    let board = egui::Rect::from_center_size(icon_rect.center(), egui::vec2(h * 0.78, h));
    let iron = egui::Color32::from_rgb(170, 172, 178);
    match plank {
        Some(tex_id) => {
            painter.image(
                tex_id,
                board,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        None => {
            painter.rect_filled(board, 2.0, egui::Color32::from_rgb(175, 140, 92));
        }
    }
    painter.rect_stroke(board, 2.0, egui::Stroke::new((h * 0.09).max(1.5), iron), egui::StrokeKind::Inside);
    painter.circle_filled(board.center(), h * 0.15, iron);
    painter.circle_stroke(board.center(), h * 0.15, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(90, 92, 98)));
}

/// One stack drawn inside a slot rect: its icon, count badge and durability
/// bar. Shared by the hotbar slots and the off-hand box.
pub(crate) fn draw_stack_in_slot(
    ui: &egui::Ui,
    rect: egui::Rect,
    stack: &crate::item::ItemStack,
    registry: &BlockRegistry,
    egui_integration: &EguiIntegration,
    vp_width: f32,
) {
    let icon_rect = rect.shrink(4.0);

    crate::item_icon::paint_item_icon(ui.painter(), icon_rect, &stack.item, registry, egui_integration);

    // Stack count
    if stack.count > 1 {
        let text = format!("{}", stack.count);
        let font = egui::FontId::proportional((14.0 * hud_scale(vp_width)).max(12.0));
        let galley = ui.painter().layout_no_wrap(text, font, egui::Color32::WHITE);
        let origin = rect.right_bottom() - galley.size() - egui::vec2(4.0, 4.0);
        let badge = egui::Rect::from_min_size(origin, galley.size()).expand(2.0);
        ui.painter().rect_filled(badge, 2.0, egui::Color32::from_rgba_unmultiplied(13, 27, 30, 235));
        ui.painter().galley(origin, galley, egui::Color32::WHITE);
    }

    // Durability bar for tools
    if let Item::Tool(tool) = &stack.item {
        let max_dur = crate::crafting::Tool::new(tool.tool_type, tool.material).durability;
        if tool.durability < max_dur {
            let pct = tool.durability as f32 / max_dur as f32;
            let bar_h = 3.0;
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 2.0, rect.bottom() - bar_h - 2.0),
                egui::vec2(rect.width() - 4.0, bar_h),
            );
            ui.painter().rect_filled(bar_rect, 1.0, egui::Color32::from_rgb(200, 50, 50));
            let fill_rect = egui::Rect::from_min_size(
                bar_rect.left_top(),
                egui::vec2(bar_rect.width() * pct, bar_h),
            );
            ui.painter().rect_filled(fill_rect, 1.0, egui::Color32::from_rgb(50, 200, 50));
        }
    }
}

/// Draw health hearts above the hotbar.
fn draw_hearts(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, current_hp: f32, max_hp: f32) {
    let num_hearts = (max_hp / 2.0).ceil() as usize;
    let vp = ViewportPts::usable(ctx, viewport);
    let scale = hud_scale(vp.width);
    let heart_size = HUD_ICON * scale;
    let gap = 3.0 * scale;
    let total_w = num_hearts as f32 * (heart_size + gap) - gap;

    let hearts_x = vp.x + vp.width / 2.0 - total_w / 2.0;
    let hearts_y = hud_stack(vp, scale).hearts_y;

    egui::Area::new(egui::Id::new(("hearts", player_index)))
        .fixed_pos(egui::pos2(hearts_x, hearts_y))
        .interactable(false)
        .show(ctx, |ui| {
            // A decorative row has no minimum button height on touch.
            ui.spacing_mut().interact_size.y = heart_size;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
                for i in 0..num_hearts {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(heart_size, heart_size),
                        egui::Sense::hover(),
                    );

                    let hp_for_heart = (current_hp - i as f32 * 2.0).clamp(0.0, 2.0);

                    let fill = if hp_for_heart >= 2.0 { Some(HEART_FULL) }
                        else if hp_for_heart >= 1.0 { Some(HEART_HALF) } else { None };
                    crate::hud_icons::heart(ui.painter(), rect, HEART_EMPTY, fill, hp_for_heart < 2.0);
                }
            });
        });
}

/// Draw hunger drumsticks just above the hearts (Wave 24).
fn draw_hunger(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    hunger: u8,
    max_hunger: u8,
) {
    let num_icons = (max_hunger as f32 / 2.0).ceil() as usize;
    let vp = ViewportPts::usable(ctx, viewport);
    let scale = hud_scale(vp.width);
    let icon_size = HUD_ICON * scale;
    let gap = 3.0 * scale;
    let total_w = num_icons as f32 * (icon_size + gap) - gap;

    let icons_x = vp.x + vp.width / 2.0 - total_w / 2.0;
    // One row above the hearts (shared stack so it never overlaps, #12).
    let icons_y = hud_stack(vp, scale).hunger_y;

    egui::Area::new(egui::Id::new(("hunger", player_index)))
        .fixed_pos(egui::pos2(icons_x, icons_y))
        .interactable(false)
        .show(ctx, |ui| {
            // A decorative row has no minimum button height on touch.
            ui.spacing_mut().interact_size.y = icon_size;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
                for i in 0..num_icons {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(icon_size, icon_size),
                        egui::Sense::hover(),
                    );

                    let h_for_icon = (hunger as i32 - i as i32 * 2).clamp(0, 2);

                    let fill = match h_for_icon {
                        2 => Some(DRUMSTICK_FULL), 1 => Some(DRUMSTICK_HALF), _ => None,
                    };
                    crate::hud_icons::drumstick(ui.painter(), rect, DRUMSTICK_EMPTY, fill, h_for_icon < 2);
                }
            });
        });
}

/// The first free placement note for one viewport (T §11.4).
pub fn draw_free_placement_note(ctx: &egui::Context, viewport: &ViewportRect, seat: usize, note: &str) {
    let vp = ViewportPts::usable(ctx, viewport);
    let (anchor, pivot, wrap_w) = hint_position(ctx, vp);
    egui::Area::new(egui::Id::new(("free_placement_note", seat)))
        .pivot(pivot)
        .fixed_pos(anchor)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(20, 24, 32, 220))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.set_max_width(wrap_w);
                    ui.add(egui::Label::new(note).wrap());
                });
        });
}

/// Tier 3 S1 (T §11.4) — a small leaf at the right end of the hunger bar while the body is fed
/// (it stands in a place whose Food is Plentiful). No number and no words: the child sees a leaf.
/// Survival only, as the bar itself; the caller passes `fed`.
pub fn draw_fed_leaf(ctx: &egui::Context, viewport: &ViewportRect, player_index: usize, max_hunger: u8) {
    let vp = ViewportPts::usable(ctx, viewport);
    let scale = hud_scale(vp.width);
    let icon = HUD_ICON * scale;
    let gap = 3.0 * scale;
    let num_icons = (max_hunger as f32 / 2.0).ceil() as usize;
    let total_w = num_icons as f32 * (icon + gap) - gap;
    let x = vp.x + vp.width / 2.0 + total_w / 2.0 + 6.0 * scale;
    let y = hud_stack(vp, scale).hunger_y;
    egui::Area::new(egui::Id::new(("fed_leaf", player_index)))
        .fixed_pos(egui::pos2(x, y))
        .interactable(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(icon, icon), egui::Sense::hover());
            crate::hud_icons::leaf(ui.painter(), rect);
        });
}

/// #44 P2 — compact free-slot + arrow counts, anchored just above
/// the hotbar line. Free slots are always shown (handy while mining); the arrow
/// line only appears when the player actually carries arrows, so it stays out of
/// the way otherwise.
/// Top-left of the "NN free" / arrows label, in points, for a viewport of
/// `vp_w`×`vp_h` points anchored at (`vp_x`,`vp_y`) and a label `width`×`height`.
/// On desktop its right edge is the viewport's, 12 points in. On touch the
/// label sits at the action end of the hotbar, clear of the floating stick.
pub(crate) fn vital_counts_origin(
    vp_x: f32,
    vp_y: f32,
    vp_w: f32,
    vp_h: f32,
    width: f32,
    height: f32,
    touch: Option<crate::touch_input::TouchLayout>,
) -> egui::Pos2 {
    let g = hotbar_geom(vp_x, vp_y, vp_w, vp_h);
    let x = match touch {
        None => vp_x + vp_w - 12.0 - width,
        Some(crate::touch_input::TouchLayout::Standard) => g.x + g.total_w - width,
        Some(crate::touch_input::TouchLayout::LeftHanded) => g.x,
    };
    egui::pos2(x, g.y - 6.0 - height)
}

fn draw_vital_counts(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    free_slots: usize,
    arrows: u32,
) {
    let vp = ViewportPts::usable(ctx, viewport);
    let scale = hud_scale(vp.width);
    let font = egui::FontId::proportional(13.0 * scale);
    // Measure both labels before positioning the Area. right_to_left layout
    // inside a shrink-to-fit Area can paint past its measured right edge.
    let free_colour = if free_slots == 0 {
        egui::Color32::from_rgb(220, 70, 70)
    } else if free_slots <= 4 {
        egui::Color32::from_rgb(230, 180, 70)
    } else {
        egui::Color32::from_rgb(200, 200, 205)
    };
    let rows = ctx.fonts_mut(|fonts| {
        let mut rows = Vec::new();
        if arrows > 0 {
            let colour = egui::Color32::from_rgb(230, 230, 235);
            rows.push((fonts.layout_no_wrap(format!("\u{27A4} {arrows}"), font.clone(), colour), colour));
        }
        rows.push((fonts.layout_no_wrap(format!("{free_slots} free"), font, free_colour), free_colour));
        rows
    });
    let gap = 2.0 * scale;
    let width = rows.iter().map(|(row, _)| row.size().x).fold(0.0_f32, f32::max);
    let height = rows.iter().map(|(row, _)| row.size().y).sum::<f32>() + gap * (rows.len() - 1) as f32;
    let size = egui::vec2(width, height);
    let origin = vital_counts_origin(
        vp.x,
        vp.y,
        vp.width,
        vp.height,
        width,
        height,
        crate::touch_input::is_touch_device().then(|| crate::touch_input::TouchLayout::for_hud(ctx)),
    );
    egui::Area::new(egui::Id::new(("vital_counts", player_index)))
        .fixed_pos(origin)
        .interactable(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            ui.painter().rect_filled(rect.expand2(egui::vec2(4.0, 2.0)), 3.0, SLOT_BG);
            let mut y = rect.top();
            for (row, colour) in rows {
                let row_height = row.size().y;
                ui.painter().galley(egui::pos2(rect.right() - row.size().x, y), row, colour);
                y += row_height + gap;
            }
        });
}

/// Draw the name of the held item above the hotbar.
fn draw_block_name(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    inventory: &Inventory,
    selected_slot: usize,
    registry: &BlockRegistry,
) {
    // An empty slot is already visible. Leave the crosshair unobstructed.
    if inventory.hotbar_slot(selected_slot).is_none() {
        return;
    }
    let name = inventory.hotbar_item_name(selected_slot, registry);
    if name.is_empty() {
        return;
    }

    let vp = ViewportPts::usable(ctx, viewport);
    let view = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let aim = egui::pos2(view.x + view.width * 0.5, view.y + view.height * 0.5);
    let (bounds, galley) = held_name_layout(ctx, vp, aim, name, crate::touch_input::is_touch_device());

    egui::Area::new(egui::Id::new(("block_name", player_index)))
        .fixed_pos(bounds.min)
        .interactable(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(bounds.size(), egui::Sense::hover());
            ui.painter().rect_filled(rect, 3.0, SLOT_BG);
            ui.painter().galley(rect.min + egui::vec2(5.0, 2.0), galley, crate::brand::STONE);
        });
}

/// A short landscape phone can put the held name across the very block
/// being aimed at. Keep the breath row and slide the name towards the
/// stick. The reticle stays at the aim point even with unequal insets.
fn held_name_layout(
    ctx: &egui::Context,
    vp: ViewportPts,
    aim: egui::Pos2,
    name: String,
    touch: bool,
) -> (egui::Rect, std::sync::Arc<egui::Galley>) {
    let scale = hud_scale(vp.width);
    let stack = hud_stack(vp, scale);
    let side = touch && stack.name_y < aim.y + 28.0 && stack.bubbles_y > aim.y - 28.0;
    let mut job = egui::text::LayoutJob::simple_singleline(
        name, egui::FontId::proportional(14.0 * scale), crate::brand::STONE,
    );
    let mirror = side && crate::touch_input::TouchLayout::for_hud(ctx) == crate::touch_input::TouchLayout::LeftHanded;
    let edge = if mirror { aim.x + 28.0 } else { aim.x - 28.0 };
    if side {
        let stick = crate::touch_input::joystick_home(vp.width, vp.height);
        let margin = stick.x + crate::touch_input::joy_radius(vp.height) + 6.0;
        let space = if mirror { vp.x + vp.width - edge } else { edge - vp.x };
        job.wrap = egui::text::TextWrapping::truncate_at_width((space - margin - 10.0).max(10.0));
    }
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let size = galley.size() + egui::vec2(10.0, 4.0);
    let x = if !side {
        vp.x + (vp.width - size.x) * 0.5
    } else if mirror {
        edge
    } else {
        edge - size.x
    };
    (egui::Rect::from_min_size(egui::pos2(x, stack.name_y), size), galley)
}

/// Workshop edit controls hint — shown centred above the block-name row while at
/// least one locked ×4 balloon exists in the room. Discoverability for an
/// young player: one persistent line listing the three most-used edit keys.
pub fn draw_workshop_edit_hint(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    mode: crate::workshop::EditMode,
    keys: &Bindings,
) {
    // §6 (2026-06-18) — lead with the current mode so the kid always knows
    // whether a click paints or carves, and how to switch.
    let hint = format!(
        "{} mode   ·   {} switch   ·   {} Pin   ·   {} Mirror   ·   {} Pick colour",
        mode.label(),
        keys.hint(Action::WorkshopMode),
        keys.hint(Action::WorkshopPin),
        keys.hint(Action::WorkshopMirror),
        keys.hint(Action::WorkshopPickColour),
    );
    let approx_text_w = hint.len() as f32 * 7.5;
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let name_y = hud_stack(vp, hud_scale(vp.width)).name_y;
    // Place the hint ~22pts above the block-name row so it doesn't overlap.
    let hint_y = name_y - 22.0;
    let hint_x = vp.x + vp.width / 2.0 - approx_text_w / 2.0;

    egui::Area::new(egui::Id::new(("workshop_edit_hint", player_index)))
        .fixed_pos(egui::pos2(hint_x, hint_y))
        .interactable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&hint)
                        .color(egui::Color32::from_rgba_premultiplied(200, 200, 210, 180))
                        .size(13.0),
                );
            });
        });
}

/// Skin-paint edit hint — shown instead of the block hint while the locked
/// Workshop target is the player's avatar (a `skin_paint` session is open). The
/// avatar painter uses a different verb set than the block painter (no Sculpt;
/// dye paints, empty hand erases, V swaps Base/Outer, Z undoes), so the kid needs
/// the right reminder. Same placement / styling as `draw_workshop_edit_hint`.
pub fn draw_workshop_avatar_edit_hint(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    keys: &Bindings,
) {
    // One short line, not nine keys: everything else lives in the Tab panel,
    // where each control sits beside its own letter shortcut.
    let hint = format!(
        "{} paints   ·   {} tool   ·   {} fill   ·   {} = colours & options   ·   {} pin",
        sentence_case(&keys.hint(Action::Attack)),
        keys.hint(Action::PaintTool),
        keys.hint(Action::PaintFill),
        keys.hint(Action::PaintPanel),
        keys.hint(Action::WorkshopPin),
    );
    let approx_text_w = hint.len() as f32 * 7.5;
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let name_y = hud_stack(vp, hud_scale(vp.width)).name_y;
    let hint_y = name_y - 22.0;
    let hint_x = vp.x + vp.width / 2.0 - approx_text_w / 2.0;

    egui::Area::new(egui::Id::new(("workshop_avatar_edit_hint", player_index)))
        .fixed_pos(egui::pos2(hint_x, hint_y))
        .interactable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&hint)
                        .color(egui::Color32::from_rgba_premultiplied(200, 200, 210, 180))
                        .size(13.0),
                );
            });
        });
}

#[path = "hud_ui_touch_paint.rs"]
mod touch_paint;

/// What the paint panel wants the caller to do this frame.
#[derive(Default, Clone, Copy)]
pub struct SkinPanelResult {
    pub close: bool,
    pub pin: bool,
    pub undo: bool,
    pub redo: bool,
}

/// The skin paint panel (Tab). Carries the full colour wheel, a `#rrggbb` box,
/// all 16 dyes, the recently-used colours, the six tools and every option — so
/// nothing has to be memorised and no dye needs to be in hand (the Workshop
/// only gives you a Bellows). Every control shows its key. Mutates the session
/// directly; returns the actions the caller owns.
pub fn draw_skin_paint_panel(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    session: &mut crate::SkinPaintSession,
    registry: &crate::block::BlockRegistry,
    keys: &Bindings,
) -> SkinPanelResult {
    if crate::touch_input::TOUCH_PLATFORM && crate::craft_ui::panel::touch(ctx) {
        return touch_paint::draw(ctx, viewport, session, registry);
    }
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let mut out = SkinPanelResult::default();
    let dim = egui::Color32::from_gray(150);
    egui::Area::new(egui::Id::new("skin_paint_panel"))
        .fixed_pos(egui::pos2(vp.x + vp.width - 282.0, vp.y + vp.height * 0.12))
        .order(egui::Order::Middle)
        .interactable(true)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(252.0);
                ui.label(egui::RichText::new("Paint").size(16.0).strong());
                ui.add_space(4.0);

                // ── Colour wheel + hex box ──────────────────────────────────
                ui.horizontal(|ui| {
                    let mut c = session
                        .picked_color
                        .map(|c| egui::Color32::from_rgb(c[0], c[1], c[2]))
                        .unwrap_or(egui::Color32::WHITE);
                    if egui::color_picker::color_edit_button_srgba(
                        ui,
                        &mut c,
                        egui::color_picker::Alpha::Opaque,
                    )
                    .changed()
                    {
                        session.set_color([c.r(), c.g(), c.b(), 255]);
                    }
                    // Type a colour straight in — the notation every skin
                    // tutorial on the internet uses. Committed only when it
                    // parses, so a half-typed "#ff88" is left to be finished
                    // rather than argued with.
                    let hex = ui.add(
                        egui::TextEdit::singleline(&mut session.hex_input)
                            .hint_text("#rrggbb")
                            .desired_width(78.0)
                            .char_limit(7),
                    );
                    if hex.changed()
                        && let Some(rgb) = crate::skin_paint::parse_hex_rgb(&session.hex_input)
                    {
                        session.set_color_keep_hex([rgb[0], rgb[1], rgb[2], 255]);
                    }
                });
                ui.add_space(4.0);

                // ── The 16 dye swatches, straight from the dye registry ─────
                let sw = egui::vec2(24.0, 24.0);
                for row in 0..2 {
                    ui.horizontal(|ui| {
                        for col in 0..8 {
                            let dye = crate::item::DYES[row * 8 + col];
                            let Some(c) = crate::item::dye_skin_color(dye, registry) else {
                                continue;
                            };
                            let col32 = egui::Color32::from_rgb(c[0], c[1], c[2]);
                            let (rect, resp) = ui.allocate_exact_size(sw, egui::Sense::click());
                            ui.painter().rect_filled(rect, 3.0, col32);
                            let selected = session.tool
                                != crate::skin_paint::PaintTool::Eraser
                                && session.picked_color == Some(c);
                            ui.painter().rect_stroke(
                                rect,
                                3.0,
                                egui::Stroke::new(
                                    if selected { 2.5_f32 } else { 1.0_f32 },
                                    if selected {
                                        egui::Color32::WHITE
                                    } else {
                                        egui::Color32::from_gray(70)
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            if resp.clicked() {
                                session.set_color(c);
                            }
                        }
                    });
                }
                ui.add_space(4.0);

                // ── Recent colours ──────────────────────────────────────────
                // Everything just used, wheel/hex/dye/eyedropper alike, so a
                // shade mixed on the wheel can be got back without re-mixing it.
                if !session.recent.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Recent").size(12.0));
                        let mut pick: Option<[u8; 4]> = None;
                        for c in session.recent.clone() {
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                            ui.painter().rect_filled(
                                rect,
                                3.0,
                                egui::Color32::from_rgb(c[0], c[1], c[2]),
                            );
                            ui.painter().rect_stroke(
                                rect,
                                3.0,
                                egui::Stroke::new(1.0_f32, egui::Color32::from_gray(70)),
                                egui::StrokeKind::Inside,
                            );
                            if resp.clicked() {
                                pick = Some(c);
                            }
                        }
                        if let Some(c) = pick {
                            session.set_color(c);
                        }
                    });
                    ui.add_space(4.0);
                }

                // ── Tools ───────────────────────────────────────────────────
                // One row of "what the click does", so no two can be on at
                // once and the eraser stops being a mode hiding beside a brush.
                {
                    use crate::skin_paint::PaintTool;
                    let brush_label = format!("Brush  {}", keys.hint(Action::PaintTool));
                    let fill_label = format!("Fill  {}", keys.hint(Action::PaintFill));
                    let mut tool_button = |ui: &mut egui::Ui, t: PaintTool, label: &str| {
                        if ui.selectable_label(session.tool == t, label).clicked() {
                            session.tool = t;
                        }
                    };
                    ui.horizontal(|ui| {
                        ui.label("Tool");
                        tool_button(ui, PaintTool::Brush, &brush_label);
                        tool_button(ui, PaintTool::Fill, &fill_label);
                        tool_button(ui, PaintTool::Eraser, "Eraser");
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(30.0);
                        tool_button(ui, PaintTool::Lighten, "Lighten");
                        tool_button(ui, PaintTool::Darken, "Darken");
                        tool_button(ui, PaintTool::Noise, "Noise");
                    });
                }
                ui.label(
                    egui::RichText::new(match session.tool {
                        crate::skin_paint::PaintTool::Fill => {
                            "Floods the whole side you aim at.".to_string()
                        }
                        crate::skin_paint::PaintTool::Eraser => "Rubs it out.".to_string(),
                        crate::skin_paint::PaintTool::Lighten => "Makes it paler, a step a click.".to_string(),
                        crate::skin_paint::PaintTool::Darken => "Deepens the shade, a step a click.".to_string(),
                        crate::skin_paint::PaintTool::Noise => "Speckles the shade for texture.".to_string(),
                        crate::skin_paint::PaintTool::Brush => {
                            format!("{} cycles the shading brushes.", keys.hint(Action::PaintTool))
                        }
                    })
                    .size(11.0)
                    .color(dim),
                );
                if session.tool.is_shading() {
                    // The once-per-texel-per-stroke rule, said out loud: without
                    // it a kid holding the button on one spot expects it to keep
                    // going and reads "stopped working" instead of "one step".
                    ui.label(
                        egui::RichText::new("One step per click — sweeping won't pile it up.")
                            .size(11.0)
                            .color(dim),
                    );
                }
                ui.separator();

                // ── Options, each showing its shortcut ──────────────────────
                ui.horizontal(|ui| {
                    ui.label("Clothes");
                    if ui.selectable_label(session.clothes_on, "on").clicked() {
                        session.clothes_on = true;
                    }
                    if ui.selectable_label(!session.clothes_on, "off").clicked() {
                        session.clothes_on = false;
                    }
                    ui.label(egui::RichText::new(keys.hint(Action::WorkshopMode)).weak());
                });
                ui.label(
                    egui::RichText::new(if session.clothes_on {
                        "The second layer, like Minecraft's overlay."
                    } else {
                        "Painting the body."
                    })
                    .size(11.0)
                    .color(dim),
                );
                ui.horizontal(|ui| {
                    ui.label("Mirror");
                    if ui.selectable_label(!session.mirror, "off").clicked() {
                        session.mirror = false;
                    }
                    if ui.selectable_label(session.mirror, "on").clicked() {
                        session.mirror = true;
                    }
                    ui.label(egui::RichText::new(keys.hint(Action::WorkshopMirror)).weak());
                });
                ui.horizontal(|ui| {
                    ui.label("Size");
                    for size in 1u32..=3 {
                        if ui
                            .selectable_label(session.brush == size, format!("{size}"))
                            .clicked()
                        {
                            session.brush = size;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Limbs");
                    if ui.selectable_label(!session.limbs_apart, "together").clicked() {
                        session.limbs_apart = false;
                    }
                    if ui.selectable_label(session.limbs_apart, "apart").clicked() {
                        session.limbs_apart = true;
                    }
                    ui.label(egui::RichText::new(keys.hint(Action::PaintLimbs)).weak());
                });
                if !session.limbs_apart {
                    ui.label(
                        egui::RichText::new("Move them apart to paint the insides.")
                            .size(11.0)
                            .color(dim),
                    );
                }
                // Arms — Minecraft's two player models. Changing it reshapes
                // the mannequin (and therefore the hit-test, the grid and the
                // hover box) on the spot; Pin writes it to the wardrobe entry.
                ui.horizontal(|ui| {
                    ui.label("Arms");
                    let classic = crate::skin_uv::ArmModel::Classic;
                    let slim = crate::skin_uv::ArmModel::Slim;
                    if ui.selectable_label(session.arm_model == classic, "classic").clicked()
                        && session.arm_model != classic
                    {
                        session.arm_model = classic;
                        // The grid memo is keyed on the arm model, but drop it
                        // anyway so the very next frame is already correct.
                        session.grid.invalidate();
                    }
                    if ui.selectable_label(session.arm_model == slim, "slim").clicked()
                        && session.arm_model != slim
                    {
                        session.arm_model = slim;
                        session.grid.invalidate();
                    }
                });
                ui.label(
                    egui::RichText::new(if session.arm_model.is_slim() {
                        "Slim arm style: 3-pixel arms."
                    } else {
                        "Classic arm style: 4-pixel arms."
                    })
                    .size(11.0)
                    .color(dim),
                );
                // Precision aids (2026-09-06) — the texel grid + the yellow
                // "where your click lands" box travel together on one toggle.
                ui.horizontal(|ui| {
                    ui.label("Grid");
                    if ui.selectable_label(session.grid.on, "on").clicked() {
                        session.grid.on = true;
                    }
                    if ui.selectable_label(!session.grid.on, "off").clicked() {
                        session.grid.on = false;
                        session.grid.invalidate();
                    }
                    ui.label(egui::RichText::new(keys.hint(Action::PaintGrid)).weak());
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(format!(
                        "{}+click = straight line   ·   {} = zoom",
                        keys.hint(Action::PaintLine),
                        keys.hint(Action::Zoom),
                    ))
                        .size(11.0)
                        .color(dim),
                );
                ui.horizontal(|ui| {
                    if ui.button(format!("Undo  {}", keys.hint(Action::PaintUndo))).clicked() {
                        out.undo = true;
                    }
                    if ui.button(format!("Redo  {}", keys.hint(Action::PaintRedo))).clicked() {
                        out.redo = true;
                    }
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(egui::RichText::new(format!("Pin — wear it   {}", keys.hint(Action::WorkshopPin))).strong())
                        .clicked()
                    {
                        out.pin = true;
                    }
                    if ui.button(format!("Close  {}", keys.hint(Action::PaintPanel))).clicked() {
                        out.close = true;
                    }
                });
            });
        });
    out
}

/// Draw a small reputation panel when the player is standing within range of
/// a village anchor. Shows the village id + tier name + score. Bottom-left
/// of the viewport, above the hotbar.
///
/// Per `docs/vision/sat-flow-and-economy-loops.md` §3.2: reputation is
/// load-bearing across quest + vendor + raid. Making it visible at all
/// times when the kid is in a village removes the "wait, what was my
/// rep here?" friction.
pub fn draw_village_reputation(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    player_pos: glam::Vec3,
    village_anchors: &ahash::AHashMap<(i32, i32), [i32; 3]>,
    reputation: &crate::reputation::Reputation,
) {
    /// Show the panel when within this many blocks of a village anchor.
    const RANGE: f32 = 40.0;
    // Find the nearest anchor within RANGE.
    let mut best: Option<((i32, i32), f32)> = None;
    for (&vid, &anchor) in village_anchors {
        let av = glam::Vec3::new(anchor[0] as f32, anchor[1] as f32, anchor[2] as f32);
        let d = (av - player_pos).length();
        if d <= RANGE && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((vid, d));
        }
    }
    let Some((vid, _)) = best else { return; };
    let score = reputation.score(vid);
    let tier = reputation.tier(vid);
    let (label, tier_color) = match tier {
        crate::reputation::Tier::Hostile => ("Hostile", egui::Color32::from_rgb(200, 80, 80)),
        crate::reputation::Tier::Wary => ("Wary", egui::Color32::from_rgb(200, 160, 80)),
        crate::reputation::Tier::Neutral => ("Neutral", egui::Color32::from_rgb(180, 180, 200)),
        crate::reputation::Tier::Friendly => ("Friendly", egui::Color32::from_rgb(150, 200, 120)),
        crate::reputation::Tier::Beloved => ("Beloved", egui::Color32::from_rgb(220, 200, 120)),
    };
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let scale = hud_scale(vp.width);
    let panel_x = vp.x + 12.0 * scale;
    let panel_y = vp.y + vp.height - 132.0 * scale;
    let panel_w = 180.0 * scale;
    let panel_h = 42.0 * scale;
    egui::Area::new(egui::Id::new(("village_rep", player_index)))
        .fixed_pos(egui::pos2(panel_x, panel_y))
        .interactable(false)
        .show(ctx, |ui| {
            let rect = egui::Rect::from_min_size(
                egui::pos2(panel_x, panel_y),
                egui::vec2(panel_w, panel_h),
            );
            ui.painter().rect_filled(
                rect,
                4.0,
                egui::Color32::from_rgba_premultiplied(20, 20, 28, 180),
            );
            ui.painter().rect_stroke(
                rect,
                4.0,
                egui::Stroke::new(1.0_f32, SLOT_BORDER),
                egui::StrokeKind::Inside,
            );
            // Two-line layout: "Village (gx, gz)" + "Tier name (score)"
            ui.painter().text(
                rect.left_top() + egui::vec2(8.0, 4.0),
                egui::Align2::LEFT_TOP,
                format!("Village ({}, {})", vid.0, vid.1),
                egui::FontId::proportional(11.0 * scale),
                egui::Color32::from_rgb(170, 170, 200),
            );
            let sign = if score > 0 { "+" } else { "" };
            ui.painter().text(
                rect.left_top() + egui::vec2(8.0, 20.0),
                egui::Align2::LEFT_TOP,
                format!("{label}  ({sign}{score})"),
                egui::FontId::proportional(14.0 * scale),
                tier_color,
            );
        });
}

/// Map a camera yaw (radians) to an 8-point compass label.
///
/// Convention (matches `camera.rs::forward()`): yaw `0` looks along `-Z` and
/// increasing yaw rotates counter-clockwise (yaw `π/2` → `-X`). Using the
/// Minecraft axis labelling `-Z = N`, `-X = W`, `+Z = S`, `+X = E`, the eight
/// 45°-wide sectors centred on each direction are, in increasing-yaw order:
/// N, NW, W, SW, S, SE, E, NE.
pub fn yaw_to_compass(yaw: f32) -> &'static str {
    const DIRS: [&str; 8] = ["N", "NW", "W", "SW", "S", "SE", "E", "NE"];
    let sector = (yaw / std::f32::consts::FRAC_PI_4).round() as i32;
    DIRS[sector.rem_euclid(8) as usize]
}

/// Standard compass bearing in degrees (N=0, E=90, S=180, W=270) from a camera
/// yaw. The camera's yaw increases counter-clockwise (N→W→S→E), so the bearing
/// is the clockwise complement of the yaw measured from North.
pub fn yaw_to_bearing(yaw: f32) -> u32 {
    let deg = yaw.to_degrees();
    ((360.0 - deg).rem_euclid(360.0)).round() as u32 % 360
}

/// Frames per second derived from a mean frame time in milliseconds. Returns
/// `0` for a non-positive frame time (no samples yet) so the readout never
/// divides by zero or shows nonsense.
pub fn fps_from_frame_ms(frame_ms: f32) -> u32 {
    if frame_ms <= 0.0 {
        return 0;
    }
    (1000.0 / frame_ms).round() as u32
}

/// Draw F3 debug overlay.
#[allow(clippy::too_many_arguments)]
fn draw_debug_overlay(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    player_pos: glam::Vec3,
    world_time: u32,
    flying: bool,
    target_block: Option<[i32; 3]>,
    perf: PerfSamples,
    debug: DebugReadout,
) {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let mode = if flying { "FLY" } else { "SURV" };
    let hours = (world_time % 24000) * 24 / 24000;
    let mins = ((world_time % 24000) * 24 * 60 / 24000) % 60;

    egui::Area::new(egui::Id::new(("debug", player_index)))
        .fixed_pos(egui::pos2(vp.x + 8.0, vp.y + 8.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(0, 0, 0, 160))
                .inner_margin(egui::Margin::same(6))
                .corner_radius(egui::CornerRadius::same(3))
                .show(ui, |ui| {
                    let font = egui::FontId::monospace(12.0);
                    let color = egui::Color32::from_rgb(200, 200, 200);

                    ui.label(egui::RichText::new(format!("Mode: {mode}")).font(font.clone()).color(color));
                    ui.label(egui::RichText::new(format!(
                        "XYZ: {:.1} / {:.1} / {:.1}",
                        player_pos.x, player_pos.y, player_pos.z
                    )).font(font.clone()).color(color));
                    ui.label(egui::RichText::new(format!("Time: {hours:02}:{mins:02}")).font(font.clone()).color(color));

                    // #44 P1 — facing (compass + standard bearing) and biome.
                    ui.label(egui::RichText::new(format!(
                        "Facing: {} ({}\u{00b0})",
                        yaw_to_compass(debug.yaw),
                        yaw_to_bearing(debug.yaw),
                    )).font(font.clone()).color(color));
                    ui.label(egui::RichText::new(format!("Biome: {}", debug.biome)).font(font.clone()).color(color));
                    // Wind wave §2.3 — the Windmill's read-out: how hard it is
                    // blowing where you stand, and which way.
                    ui.label(egui::RichText::new(format!(
                        "Wind: {} {:.2} {}",
                        crate::wind::word(debug.wind.speed),
                        debug.wind.speed,
                        crate::wind::compass(debug.wind.direction),
                    )).font(font.clone()).color(color));

                    if let Some(t) = target_block {
                        ui.label(egui::RichText::new(format!(
                            "Target: {}, {}, {}", t[0], t[1], t[2]
                        )).font(font.clone()).color(color));
                        // #44 P1 — light level at the targeted block (0–15).
                        if let Some(l) = debug.light {
                            ui.label(egui::RichText::new(format!("Light: {l}")).font(font.clone()).color(color));
                        }
                    }

                    // #44 P1 — FPS derived from the mean frame time (now sampled
                    // on native + WASM). Shown whenever frame timing exists.
                    if let Some(frame_ms) = perf.frame_ms_mean {
                        ui.label(egui::RichText::new(format!(
                            "FPS: {}", fps_from_frame_ms(frame_ms)
                        )).font(font.clone()).color(color));
                    }

                    // One line per window keeps spikes legible in split-screen.
                    for (name, mean, worst) in [
                        ("Frame", perf.frame_ms_mean, perf.frame_ms_worst),
                        ("Tick", perf.tick_ms_mean, perf.tick_ms_worst),
                    ] {
                        if let (Some(m), Some(w)) = (mean, worst) {
                            ui.label(egui::RichText::new(format!("{name}: {m:.1} ms (worst {w:.1})"))
                                .font(font.clone()).color(color));
                        }
                    }

                    // Draw-call line (Spec 39 A1) — shows the frustum-culling
                    // win directly: "Draws" drops sharply when facing a wall.
                    if let Some(draws) = perf.draw_calls {
                        let culled = perf.culled.unwrap_or(0);
                        let total = draws + culled;
                        ui.label(
                            egui::RichText::new(format!(
                                "Draws: {draws} (culled {culled} / {total})"
                            ))
                            .font(font.clone())
                            .color(color),
                        );
                    }
                });
        });
}

/// How big the Close chip is, in points.
const TOUCH_CLOSE_CHIP_SIZE: egui::Vec2 = egui::vec2(88.0, 40.0);
/// How far in from the top-right corner it sits, in points.
const TOUCH_CLOSE_CHIP_INSET: egui::Vec2 = egui::vec2(12.0, 8.0);

/// Where the Close chip sits on a screen of `screen` points. The one place that says, for the
/// drawing and for the tests that keep it off the inventory window.
pub fn touch_close_chip_rect(screen: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(screen.right() - TOUCH_CLOSE_CHIP_INSET.x - TOUCH_CLOSE_CHIP_SIZE.x, screen.top() + TOUCH_CLOSE_CHIP_INSET.y),
        TOUCH_CLOSE_CHIP_SIZE,
    )
}

/// A "Close" chip in the top-right corner, drawn on a touch device while the
/// inventory / crafting window is open. The touch buttons are hidden behind any
/// panel (so a tap never acts on the world from behind it), and the Inventory
/// button was the only touch way to close this window; the chip replaces it.
/// Its rectangle is [`touch_close_chip_rect`], kept clear of the inventory
/// window on the phone and tablet sizes by `craft_ui_phone_tests`.
/// Returns true on the frame it is tapped.
pub fn draw_touch_close_chip(ctx: &egui::Context) -> bool {
    let mut tapped = false;
    let rect = touch_close_chip_rect(ctx.content_rect());
    egui::Area::new(egui::Id::new("touch_close_chip"))
        .fixed_pos(rect.min)
        .order(egui::Order::Foreground)
        .interactable(true)
        .show(ctx, |ui| {
            let label = egui::RichText::new("Close").size(18.0).color(egui::Color32::WHITE);
            let button = egui::Button::new(label)
                .min_size(rect.size())
                .fill(egui::Color32::from_rgba_unmultiplied(40, 40, 46, 230));
            if ui.add(button).clicked() {
                tapped = true;
            }
        });
    tapped
}

/// Where the death panel's centre goes, in egui points: the middle of the
/// viewport (a physical-px rect) at the given pixels-per-point.
pub(crate) fn death_panel_centre(viewport: &ViewportRect, ppp: f32) -> egui::Pos2 {
    let vp = ViewportPts::from_physical(viewport, ppp);
    egui::pos2(vp.x + vp.width / 2.0, vp.y + vp.height / 2.0)
}

/// Draw death screen overlay. W2: `cause` is the line from
/// `survival::death_message` (what killed you); `grave` is
/// `survival::grave_message` when this death left a grave. There is no
/// auto-respawn (W2 2026-10-06): returns true when the player chose Respawn —
/// the button, or Enter when `accept_enter` (the keyboard seat only, so one
/// key press can't respawn every split-screen seat). `hint` names the seat's
/// own respawn input.
pub fn draw_death_screen(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    cause: &str,
    grave: Option<&str>,
    accept_enter: bool,
    hint: &str,
) -> bool {
    let mut respawn = accept_enter && ctx.input(|i| i.key_pressed(egui::Key::Enter));

    // Centre the panel on the viewport. `viewport` is physical px and egui
    // places in points, so convert first (the old code used px as points, which
    // pushed the panel off to the right on a phone, under the touch buttons).
    egui::Area::new(egui::Id::new(("death", player_index)))
        .fixed_pos(death_panel_centre(viewport, ctx.pixels_per_point()))
        .pivot(egui::Align2::CENTER_CENTER)
        .interactable(true)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(100, 0, 0, 180))
                .inner_margin(egui::Margin::same(30))
                .corner_radius(egui::CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("You Died!")
                                .size(36.0)
                                .color(egui::Color32::from_rgb(255, 80, 80))
                                .strong(),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(cause)
                                .size(18.0)
                                .color(egui::Color32::WHITE),
                        );
                        if let Some(grave) = grave {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(grave)
                                    .size(14.0)
                                    .color(egui::Color32::from_rgb(230, 210, 170)),
                            );
                        }
                        ui.add_space(16.0);
                        if ui.button(
                            egui::RichText::new("Respawn")
                                .size(18.0)
                                .color(egui::Color32::WHITE),
                        ).clicked() {
                            respawn = true;
                        }
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(hint)
                                .size(13.0)
                                .color(egui::Color32::from_rgb(220, 200, 200)),
                        );
                    });
                });
        });

    respawn
}

/// Trials — the in-game objective / help pop-up (H key). A centred, NON-blocking
/// card with the trial's title + how-to + live progress + a close hint. Drawn
/// for player 0 only; the game (and any race clock) keep running behind it, so
/// it's a glance-and-dismiss panel rather than a modal.
pub fn draw_objective_panel(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    title: &str,
    how_to: &str,
    progress: &str,
    keys: &Bindings,
    controls: steps::Controls,
) -> bool {
    let safe = crate::craft_ui::viewport_points(ctx, viewport);
    if crate::touch_input::is_touch_device() {
        let panel = crate::touch_input::objective_rect(safe.width(), safe.height()).translate(safe.min.to_vec2());
        return draw_touch_steps(ctx, panel, title, how_to, progress, controls.tool, controls.large);
    }
    steps::paint(ctx, safe, title, how_to, progress, keys, controls);
    false
}

/// Steps sit between the thumb controls. The dedicated Hide button and
/// Android Back dismiss them. Keep the optional editor shortcut outside
/// the scroll area so dragging the instructions cannot activate it.
pub(crate) fn draw_touch_steps(
    ctx: &egui::Context,
    rect: egui::Rect,
    title: &str,
    steps: &str,
    progress: &str,
    tool: Option<&str>,
    large: bool,
) -> bool {
    let size = |points| crate::controls::guide_size(large, points);
    let mut pressed = false;
    egui::Area::new(egui::Id::new("objective_panel"))
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .constrain(false)
        .movable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_clip_rect(rect);
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            ui.painter().rect_filled(rect, 8.0, crate::brand::SURFACE);
            let mut reading = rect.shrink(9.0);
            if let Some(label) = tool {
                let button = if reading.width() >= 290.0 || reading.height() < 112.0 {
                    let centre = egui::pos2(reading.right() - 56.0, reading.center().y);
                    let button = egui::Rect::from_center_size(centre, egui::vec2(112.0, 44.0));
                    reading.max.x = button.left() - 8.0;
                    button
                } else {
                    let button = egui::Rect::from_min_max(reading.left_bottom() - egui::vec2(0.0, 44.0), reading.max);
                    reading.max.y = button.top() - 8.0;
                    button
                };
                let text = egui::RichText::new(label).size(15.0).strong().color(crate::brand::DEEP_FRONTIER);
                pressed = ui.push_id(label, |ui| {
                    ui.put(button, egui::Button::new(text).fill(crate::brand::LANTERN)).clicked()
                }).inner;
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(reading), |ui| {
                ui.set_clip_rect(reading);
                ui.style_mut().interaction.selectable_labels = false;
                egui::ScrollArea::vertical()
                    .id_salt(("objective_text", title, large))
                    // Short material names occupy less than half the panel.
                    // A thumb can still scroll from the blank space beside them.
                    .min_scrolled_height(1.0)
                    .auto_shrink([false, false])
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.label(egui::RichText::new(touch_trial::short_name(title)).strong().size(size(17.0)).color(crate::brand::LANTERN));
                        if !progress.is_empty() {
                            ui.label(egui::RichText::new(progress).strong().size(size(14.0)).color(crate::brand::STONE));
                        }
                        ui.label(egui::RichText::new(steps).size(size(15.0)).color(crate::brand::STONE));
                    });
            });
        });
    pressed
}

/// Trials — Satoshi's spoken intro card, shown for a few seconds at the top of
/// the screen when a trial starts (his `intro` from `scenario::trial_satoshi`).
/// Non-blocking and self-dismissing: a warm "Satoshi:" speech bubble that lets
/// the kid hear the guide before they glance at the steps (H). Player 0 only.
pub fn draw_satoshi_brief(ctx: &egui::Context, viewport: &ViewportRect, title: &str, intro: &str, keys: &Bindings) {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let w = 520.0_f32;
    let origin = egui::pos2(
        vp.x + vp.width / 2.0 - w / 2.0,
        vp.y + vp.height * 0.05,
    );
    egui::Area::new(egui::Id::new("satoshi_brief"))
        .fixed_pos(origin)
        .order(egui::Order::Foreground)
        // Task 16 — display-only: don't hit-test (see sign_readout).
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(24, 20, 36, 244))
                .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 210, 130)))
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_max_width(w);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("🧙").size(22.0));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Satoshi — {title}"))
                                    .size(16.0)
                                    .strong()
                                    .color(egui::Color32::from_rgb(255, 210, 130)),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(intro)
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(235, 235, 245)),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!("Press {} any time for the steps", keys.hint(Action::Help)))
                                    .size(12.0)
                                    .italics()
                                    .color(egui::Color32::from_gray(165)),
                            );
                        });
                    });
                });
        });
}

/// Goal 1 — small scenario status badge (top-centre): the clock + running work
/// score while a scenario is active and not yet ended. Modelled on
/// `draw_nostrich_vow_badge`; pure read, non-interactable.
/// Nostrich ride speedometer (player 0, top-centre, just under the scenario
/// badge). A wind-up bar that fills as the bird builds speed, flashing
/// "💧 WATER-READY!" once you're fast enough to skim across water.
pub fn draw_nostrich_speed(ctx: &egui::Context, viewport: &ViewportRect, speed: f32) {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let frac = (speed / crate::nostrich_ride::MAX_SPEED).clamp(0.0, 1.0);
    let water_ready = speed >= crate::nostrich_ride::WATER_RUN_SPEED;
    let bars = (frac * 12.0).round() as usize;
    let meter: String = (0..12).map(|i| if i < bars { '▰' } else { '▱' }).collect();
    let label = if water_ready {
        format!("🪶 {meter}  💧 SKIM!")
    } else {
        format!("🪶 {meter}")
    };
    let approx_w = 240.0_f32;
    let origin = egui::pos2(
        vp.x + vp.width / 2.0 - approx_w / 2.0,
        vp.y + 46.0,
    );
    let (fill, fg) = if water_ready {
        (
            egui::Color32::from_rgba_premultiplied(20, 60, 90, 225),
            egui::Color32::from_rgb(140, 220, 255),
        )
    } else {
        (
            egui::Color32::from_rgba_premultiplied(40, 30, 20, 220),
            egui::Color32::from_rgb(255, 200, 120),
        )
    };
    egui::Area::new(egui::Id::new("nostrich_speed"))
        .fixed_pos(origin)
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style()).fill(fill).show(ui, |ui| {
                ui.label(egui::RichText::new(label).size(16.0).color(fg).strong());
            });
        });
}

/// Tier 3 S8b P2 — the blimp's gas bar (player 0, top-centre, where the Nostrich speedometer sits):
/// four segments by `band` (`blimp::gas_band`); band 0 reads "low".
pub fn draw_blimp_gas(ctx: &egui::Context, viewport: &ViewportRect, band: u8) {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let meter: String = (0..4).map(|i| if i < band { '▰' } else { '▱' }).collect();
    let label = if band == 0 { format!("Gas {meter}  low") } else { format!("Gas {meter}") };
    let approx_w = 160.0_f32;
    let origin = egui::pos2(vp.x + vp.width / 2.0 - approx_w / 2.0, vp.y + 46.0);
    let fg = if band == 0 { egui::Color32::from_rgb(255, 170, 120) } else { egui::Color32::from_rgb(200, 230, 255) };
    egui::Area::new(egui::Id::new("blimp_gas"))
        .fixed_pos(origin)
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(egui::Color32::from_rgba_premultiplied(20, 30, 45, 220))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(label).size(16.0).color(fg).strong());
                });
        });
}

pub fn draw_scenario_hud(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    scenario: &crate::scenario::ScenarioState,
    // "Keep playing" closed the end card: the finished run reads "Done".
    card_closed: bool,
) {
    let title = crate::trials_loop::trial_title(scenario.display_name());
    let kept_playing = card_closed && scenario.shows_blocking_end_card();
    if crate::touch_input::is_touch_device() {
        if kept_playing {
            touch_trial::draw(ctx, viewport, format!("{title} \u{b7} Done"));
        } else if let Some(label) = touch_trial::status(scenario) {
            touch_trial::draw(ctx, viewport, label);
        }
        return;
    }
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let Some(label) = scenario_badge_label(scenario, card_closed) else { return };
    draw_scenario_badge(ctx, &vp, player_index, label);
}

/// The desktop trial badge's words, or `None` when no badge shows (a blocking
/// end card is up, a free-roam run, nothing to count). `card_closed`: "Keep
/// playing" closed the end card.
pub fn scenario_badge_label(scenario: &crate::scenario::ScenarioState, card_closed: bool) -> Option<String> {
    // The badge content depends on objective + state. Timed runs count DOWN and
    // hand off to a blocking modal on end; the Satori speedrun counts UP and ends
    // with a NON-blocking "Genesis Block!" celebration (the player keeps playing).
    let title = crate::trials_loop::trial_title(scenario.display_name());
    // "Keep playing" closed the end card: the finished run reads "Done",
    // whatever its objective (a timed Scavenger too: review 2026-12-19, #18).
    if card_closed && scenario.shows_blocking_end_card() {
        return Some(format!("✅  {title}  ·  Done"));
    }
    let label = match scenario.def().objective {
        crate::scenario::Objective::Timed { .. } => {
            if scenario.is_ended() {
                return None; // the blocking end-card (drawn elsewhere) shows the result
            }
            let secs_total = scenario.remaining_ticks() / 20;
            let line = format!("⏱  {}:{:02}", secs_total / 60, secs_total % 60);
            match scenario.def().scoring {
                crate::scenario::Scoring::Work => format!("{line}   Score {}", scenario.score()),
                crate::scenario::Scoring::BlocksMined => format!("{line}   ⛏ {} mined", scenario.score()),
                crate::scenario::Scoring::InventoryVariety => {
                    format!("{line}   🎒 {} different", scenario.score())
                }
                crate::scenario::Scoring::None => line,
            }
        }
        crate::scenario::Objective::FirstSatori => {
            if scenario.is_ended() {
                let t = scenario.result_tick().unwrap_or_else(|| scenario.elapsed_ticks());
                let secs_total = t / 20;
                let day = t / 24_000 + 1;
                format!(
                    "🏆  Genesis Block!  {}:{:02}  ·  Day {}",
                    secs_total / 60,
                    secs_total % 60,
                    day
                )
            } else {
                let secs_total = scenario.elapsed_ticks() / 20;
                format!("⛏  {}:{:02}", secs_total / 60, secs_total % 60)
            }
        }
        // Free-roam exploration shows no objective HUD.
        crate::scenario::Objective::FreeRoam => return None,
        // Feature-coverage challenges: render "name — done / total" progress
        // (Action count, or completed steps/items), and a non-blocking
        // "complete!" celebration on the finishing frame.
        crate::scenario::Objective::Action { .. }
        | crate::scenario::Objective::Place { .. }
        | crate::scenario::Objective::Sequence { .. }
        | crate::scenario::Objective::Checklist { .. }
        | crate::scenario::Objective::AnyOf { .. } => {
            if scenario.is_ended() {
                if scenario.shows_blocking_end_card() {
                    return None; // the blocking completion card (drawn elsewhere) shows the result
                } else {
                    format!("✅  {title}  —  complete!")
                }
            } else if let crate::scenario::Objective::Place { .. } = &scenario.def().objective {
                // A place coming back to life reads in words, never a number
                // (just the name until its probe has been read, about a second).
                match scenario.place_stage_phrase() {
                    Some(phrase) => format!("\u{1F338}  {title}  \u{2014}  {phrase}"),
                    None => format!("\u{1F338}  {title}"),
                }
            } else if let Some((done, total)) = scenario.objective_progress() {
                // For a stepped trial, name the step you're on so the badge says
                // WHAT to do now, not just "1 / 4".
                let stepped = matches!(
                    scenario.def().objective,
                    crate::scenario::Objective::Sequence { .. }
                        | crate::scenario::Objective::Checklist { .. }
                        | crate::scenario::Objective::AnyOf { .. }
                );
                let step_label = if stepped {
                    scenario.current_step().and_then(|i| {
                        crate::scenario::trial_tasks_for_display(scenario.display_name())
                            .and_then(|t| t.lines.get(i).cloned())
                    })
                } else {
                    None
                };
                match step_label {
                    Some(lbl) => format!("🎯  {title}  ·  {done}/{total}  ·  {lbl}"),
                    None => format!("🎯  {title}  —  {done} / {total}"),
                }
            } else {
                return None;
            }
        }
    };
    Some(label)
}

/// The trial badge's fill.
const SCENARIO_BADGE_FILL: egui::Color32 = egui::Color32::from_rgba_premultiplied(20, 30, 60, 220);

/// The badge, top-centre of the seat's view, centred on its measured width
/// (egui's pivot) and wrapped to fit inside the view.
fn draw_scenario_badge(ctx: &egui::Context, vp: &ViewportPts, player_index: usize, label: String) {
    let max_text = (vp.width - 48.0).max(80.0);
    egui::Area::new(egui::Id::new(("scenario_hud", player_index)))
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(egui::pos2(vp.x + vp.width / 2.0, vp.y + 12.0))
        .interactable(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style())
                .fill(SCENARIO_BADGE_FILL)
                .show(ui, |ui| {
                    ui.set_max_width(max_text);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(label)
                                .size(18.0)
                                .color(egui::Color32::from_rgb(255, 210, 130))
                                .strong(),
                        )
                        .wrap(),
                    );
                });
        });
}

/// Dig Dash's result: how many blocks the player mined, said plainly.
pub(crate) fn blocks_mined_line(n: u64) -> String {
    let word = if n == 1 { "block" } else { "blocks" };
    format!("You mined {n} {word}!")
}

/// The headline + detail lines for a finished scenario, by objective. Generic
/// so the official mods (Dig Dash timed dig, Satori Rush speedrun)
/// reuse the same end card unchanged.
fn scenario_result_text(scenario: &crate::scenario::ScenarioState) -> (String, String) {
    match scenario.def().objective {
        crate::scenario::Objective::Timed { .. } => {
            let detail = match scenario.def().scoring {
                crate::scenario::Scoring::InventoryVariety => {
                    let n = scenario.score();
                    let word = if n == 1 { "different thing" } else { "different things" };
                    format!("{n} {word} collected!")
                }
                crate::scenario::Scoring::BlocksMined => blocks_mined_line(scenario.score()),
                // The built-in `test` scenario's hardness-weighted tally.
                _ => format!("Score: {}", scenario.score()),
            };
            ("Time's up!".to_string(), detail)
        }
        crate::scenario::Objective::FirstSatori => {
            let ticks = scenario.result_tick().unwrap_or_else(|| scenario.elapsed_ticks());
            let secs_total = ticks / 20;
            let mins = secs_total / 60;
            let secs = secs_total % 60;
            // Day N from the active world-clock (24000 ticks per in-game day).
            let day = ticks / 24_000 + 1;
            // Moonshot Phase A — consistent founding-event framing with the
            // in-world Genesis toast (game_loop.rs). Copy only.
            (
                "Genesis Block — the founding!".to_string(),
                format!("{mins}:{secs:02}   ·   Day {day}"),
            )
        }
        // Free-roam never ends, so this end card is never shown for it.
        crate::scenario::Objective::FreeRoam => (String::new(), String::new()),
        // A finished Trial (a coverage Challenge): its card names the trial
        // above this headline, so there is no detail line.
        crate::scenario::Objective::Action { .. }
        | crate::scenario::Objective::Place { .. }
        | crate::scenario::Objective::Sequence { .. }
        | crate::scenario::Objective::Checklist { .. }
        | crate::scenario::Objective::AnyOf { .. } => ("Trial complete!".to_string(), String::new()),
    }
}

/// What the player picked on the scenario end-card (Trials reuse this card for
/// Challenge trials; Experiences keep the plain "Back to Menu").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioEndAction {
    None,
    /// Experience end-card: return to the lobby.
    BackToMenu,
    /// Challenge trial: return to the Trials column (marked ✓).
    BackToTrials,
    /// Challenge trial: a fresh run (a fresh arena; in place for an overlay).
    TryAgain,
    /// Challenge trial: close the card and stay in the finished run.
    KeepPlaying,
    /// Challenge trial: launch the next trial the card names.
    Next,
}

/// Draw the "press A to join" prompt in the bottom-right quadrant when only
/// 3 local players are seated. The 2x2 grid in `compute_screen_layout`
/// leaves that quadrant unrendered (no Screen entry), so its pixels would
/// otherwise carry whatever was last cleared into them — this function
/// paints a flat dark fill + a single line of join-prompt text so the empty
/// slot looks intentional and obviously invites P4.
pub fn draw_empty_quadrant_prompt(ctx: &egui::Context, viewport: &ViewportRect) {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let fill = egui::Color32::from_rgba_premultiplied(20, 20, 25, 255);
    let text_colour = egui::Color32::from_rgba_premultiplied(220, 220, 230, 220);

    egui::Area::new(egui::Id::new("empty_quadrant_prompt"))
        .fixed_pos(egui::pos2(vp.x, vp.y))
        .interactable(false)
        .show(ctx, |ui| {
            let rect = egui::Rect::from_min_size(
                egui::pos2(vp.x, vp.y),
                egui::vec2(vp.width, vp.height),
            );
            ui.painter().rect_filled(rect, 0.0, fill);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Waiting for Player 4 — press A on any controller to join",
                egui::FontId::proportional(16.0),
                text_colour,
            );
        });
}

/// Colour swatch for a richness tier's gauge fill. Cool greys for low
/// tiers, warming through to a bright golden glow at Fat.
pub fn tier_colour(tier: RichnessTier) -> egui::Color32 {
    match tier {
        RichnessTier::Empty => egui::Color32::from_rgb(80, 80, 90),
        RichnessTier::Thin => egui::Color32::from_rgb(90, 130, 170),
        RichnessTier::Healthy => egui::Color32::from_rgb(180, 130, 60),
        RichnessTier::Fat => egui::Color32::from_rgb(240, 200, 90),
    }
}

/// Mining-rate text shown below the gauge. The rate is a kid-readable
/// proxy for the underlying §7.2 reward-multiplier — at Fat it's full,
/// at Empty it's zero. Linear interpolation in between.
///
/// BRIDGE: the precise per-1000-digs payout comes from Spec 6 §3.3
/// pool-sustainability math when D-003 reverses. For alpha visuals we
/// show a rounded sats/1000-digs figure derived directly from richness.
fn mining_rate_text(richness: f32) -> String {
    let base_per_1000_digs = 20.0; // sats — placeholder for Spec 6 §3.3
    let rate = (base_per_1000_digs * richness.clamp(0.0, 1.0)).round() as u32;
    format!("Mining rate: ~{} sats / 1000 digs", rate)
}

/// Draw the Deepslate Reserve gauge in the top-right of the viewport.
/// Spec 16 Phase 4. Cross-platform via egui. Gated by `show_debug` in
/// alpha (F3) until the full Bitcoin menu lands (Spec 6 §6.5);
/// post-alpha this moves into that menu unchanged.
///
/// Returns `true` if the player clicked the "Fund the Reserve" button —
/// caller should open the [`draw_fund_dialog`] flow.
pub fn draw_reserve_gauge(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    reserve: &ReserveState,
    cursor_captured: bool,
) -> bool {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    let tier = reserve.tier();
    let colour = tier_colour(tier);

    let panel_w = 240.0_f32;
    let panel_x = vp.x + vp.width - panel_w - 12.0;
    let panel_y = vp.y + 12.0;

    let mut clicked = false;

    egui::Area::new(egui::Id::new(("reserve_gauge", player_index)))
        .fixed_pos(egui::pos2(panel_x, panel_y))
        // Task 16 — hit-test only while the cursor is free: the Fund button
        // needs a visible cursor to click, and a captured cursor resting here
        // must not trip the `wants_pointer_input()` gameplay gate.
        .interactable(!cursor_captured)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(0, 0, 0, 180))
                .inner_margin(egui::Margin::same(10))
                .corner_radius(egui::CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.set_min_width(panel_w - 20.0);

                    // Title row
                    ui.label(
                        egui::RichText::new("The Reserve")
                            .color(egui::Color32::from_rgb(220, 200, 120))
                            .strong()
                            .size(13.0),
                    );

                    // Gauge bar
                    let bar_h = 12.0;
                    let bar_w = panel_w - 20.0;
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(bar_w, bar_h),
                        egui::Sense::hover(),
                    );
                    let bg = egui::Color32::from_rgba_premultiplied(30, 30, 40, 255);
                    ui.painter().rect_filled(rect, 2.0, bg);

                    let fill_w = bar_w * reserve.richness.clamp(0.0, 1.0);
                    let fill_rect = egui::Rect::from_min_size(
                        rect.left_top(),
                        egui::vec2(fill_w, bar_h),
                    );
                    ui.painter().rect_filled(fill_rect, 2.0, colour);

                    // Label + percent
                    let pct = (reserve.richness.clamp(0.0, 1.0) * 100.0).round() as u32;
                    ui.label(
                        egui::RichText::new(format!("{} — {}%", tier.label(), pct))
                            .color(colour)
                            .size(12.0),
                    );

                    // Sats counter
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {} sats",
                            reserve.current_sats, reserve.target_sats
                        ))
                        .color(egui::Color32::from_rgb(180, 180, 180))
                        .size(11.0),
                    );

                    // Mining-rate text — the operational consequence
                    ui.label(
                        egui::RichText::new(mining_rate_text(reserve.richness))
                            .color(egui::Color32::from_rgb(180, 180, 180))
                            .size(11.0),
                    );

                    ui.add_space(4.0);
                    if ui.button(
                        egui::RichText::new("Fund the Reserve")
                            .size(12.0)
                            .color(egui::Color32::from_rgb(220, 200, 120)),
                    ).clicked() {
                        clicked = true;
                    }
                });
        });

    clicked
}

/// Fund-the-Reserve dialog state. Persists across frames until the
/// player Cancels or Confirms.
#[derive(Clone, Debug)]
pub struct FundDialogState {
    /// Selected funding amount in sats.
    pub amount_sats: u32,
    /// Whether the player has ticked "Show my contribution anonymously".
    pub anonymous: bool,
}

impl Default for FundDialogState {
    fn default() -> Self {
        Self {
            amount_sats: 1000,
            anonymous: false,
        }
    }
}

/// Outcome of a single Fund dialog render. Caller acts on each
/// frame's return value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FundDialogAction {
    /// Player closed the dialog without paying.
    Cancel,
    /// Player confirmed payment. Caller mocks Lightning invoice flow
    /// (no LNbits in alpha — BRIDGE).
    Confirm { amount_sats: u32, anonymous: bool },
    /// Dialog still open, no action this frame.
    KeepOpen,
}

/// Compute split breakdown in sats for a given total + percentages.
/// Returned as (pool, creator, platform, reserve). Reserve sweeps any
/// rounding remainder so percentages sum to total even with integer
/// truncation.
pub(crate) fn compute_split_breakdown(
    total_sats: u32,
    pool_pct: u32,
    creator_pct: u32,
    platform_pct: u32,
) -> (u32, u32, u32, u32) {
    let pool = (total_sats * pool_pct) / 100;
    let creator = (total_sats * creator_pct) / 100;
    let platform = (total_sats * platform_pct) / 100;
    let reserve = total_sats - pool - creator - platform;
    (pool, creator, platform, reserve)
}

/// Draw the Fund-the-Reserve dialog. Spec 16 Phase 5. Mutates `state`
/// in place as the player tweaks inputs; returns a [`FundDialogAction`]
/// telling the caller whether to close the dialog or keep it open.
///
/// In alpha the "Confirm" action is mocked — there's no LNbits in the
/// engine yet (Sentinel D-003 deferred). The dialog renders correctly
/// and the audit log records the intent; real Lightning payment lands
/// when Spec 6 §4 + §6.2 ship in code.
pub fn draw_fund_dialog(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    player_index: usize,
    state: &mut FundDialogState,
) -> FundDialogAction {
    let vp = ViewportPts::from_physical(viewport, ctx.pixels_per_point());
    // Default split percentages (Spec 6 §5.2 standard template).
    let pool_pct = 50;
    let creator_pct = 30;
    let platform_pct = 15;
    // reserve = remainder

    let mut action = FundDialogAction::KeepOpen;

    let panel_w = 460.0_f32;
    let panel_h = 380.0_f32;
    let panel_x = vp.x + vp.width / 2.0 - panel_w / 2.0;
    let panel_y = vp.y + vp.height / 2.0 - panel_h / 2.0;

    egui::Area::new(egui::Id::new(("fund_dialog", player_index)))
        .fixed_pos(egui::pos2(panel_x, panel_y))
        .interactable(true)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_premultiplied(10, 10, 16, 240))
                .inner_margin(egui::Margin::same(20))
                .corner_radius(egui::CornerRadius::same(6))
                .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(120, 100, 60)))
                .show(ui, |ui| {
                    ui.set_min_size(egui::vec2(panel_w - 40.0, panel_h - 40.0));

                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("Fund the Reserve")
                                .size(20.0)
                                .strong()
                                .color(egui::Color32::from_rgb(220, 200, 120)),
                        );
                    });
                    ui.add_space(8.0);

                    // Amount selection — preset chips
                    ui.label(
                        egui::RichText::new("How much to sponsor?").size(13.0),
                    );
                    ui.horizontal(|ui| {
                        for preset in [100u32, 500, 1000, 5000] {
                            let selected = state.amount_sats == preset;
                            let label = format!("{} sats", preset);
                            let mut btn = egui::Button::new(label);
                            if selected {
                                btn = btn.fill(egui::Color32::from_rgb(60, 80, 110));
                            }
                            if ui.add(btn).clicked() {
                                state.amount_sats = preset;
                            }
                        }
                    });
                    ui.add_space(8.0);

                    // Split breakdown
                    let (pool, creator, platform, reserve) = compute_split_breakdown(
                        state.amount_sats, pool_pct, creator_pct, platform_pct,
                    );
                    ui.label(
                        egui::RichText::new("Your sats will split:").size(12.0),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "  Pool (everyone mines): {} sats ({}%)",
                            pool, pool_pct
                        )).size(11.0)
                            .color(egui::Color32::from_rgb(240, 200, 90)),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "  Server operator: {} sats ({}%)",
                            creator, creator_pct
                        )).size(11.0)
                            .color(egui::Color32::from_rgb(180, 180, 180)),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "  Platform: {} sats ({}%)",
                            platform, platform_pct
                        )).size(11.0)
                            .color(egui::Color32::from_rgb(180, 180, 180)),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "  Reserve buffer: {} sats",
                            reserve
                        )).size(11.0)
                            .color(egui::Color32::from_rgb(180, 180, 180)),
                    );
                    ui.add_space(8.0);

                    // Confirmation copy — sponsorship messaging
                    ui.label(
                        egui::RichText::new(
                            "You're sponsoring this world. Your contribution tops up \
                             the shared pool for every player. It is a gift to the \
                             world and is never returned to you.",
                        )
                        .size(11.0)
                        .color(egui::Color32::from_rgb(200, 200, 200)),
                    );
                    ui.add_space(6.0);

                    // Anonymous toggle
                    ui.checkbox(&mut state.anonymous, "Show my contribution anonymously");
                    ui.add_space(8.0);

                    // Action buttons
                    ui.horizontal(|ui| {
                        if ui.button(
                            egui::RichText::new("Cancel").size(13.0),
                        ).clicked() {
                            action = FundDialogAction::Cancel;
                        }
                        ui.add_space(20.0);
                        if ui.button(
                            egui::RichText::new(format!("Confirm — pay {} sats", state.amount_sats))
                                .size(13.0)
                                .color(egui::Color32::from_rgb(120, 200, 120)),
                        ).clicked() {
                            action = FundDialogAction::Confirm {
                                amount_sats: state.amount_sats,
                                anonymous: state.anonymous,
                            };
                        }
                    });
                });
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 2026-12-19 #18: the Scavenger (a timed trial) kept its Done
    /// badge after "Keep playing" no more than any other trial.
    #[test]
    fn a_timed_trial_reads_done_after_keep_playing() {
        let def = crate::scenario::named_builtin_def("scavenger").unwrap();
        let mut s = crate::scenario::ScenarioState::new(def);
        assert!(scenario_badge_label(&s, false).is_some_and(|l| l.contains('⏱')), "the clock while it runs");
        while !s.tick() {}
        assert!(s.shows_blocking_end_card());
        assert_eq!(scenario_badge_label(&s, false), None, "the end card shows the result");
        let title = crate::trials_loop::trial_title(s.display_name()).to_string();
        assert_eq!(scenario_badge_label(&s, true), Some(format!("✅  {title}  ·  Done")));
        // And an untimed one, as before.
        let mut mine = crate::scenario::ScenarioState::new(crate::scenario::named_builtin_def("mine").unwrap());
        for _ in 0..20 {
            mine.on_event(crate::scenario::ChallengeEvent::BreakBlock { block: Some(crate::block::STONE) });
        }
        assert!(mine.is_ended());
        assert!(scenario_badge_label(&mine, true).is_some_and(|l| l.ends_with("Done")));
    }

    #[test]
    fn vital_count_text_fits_inside_each_viewport() {
        for (width, arrows) in [(390, 0), (390, 40), (1280, 0), (1280, 40)] {
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style(&ctx);
            ctx.global_style_mut(|style| style.animation_time = 0.0);
            let viewport = ViewportRect { x: 0, y: 0, width, height: 844 };
            let mut bounds = Vec::new();
            for _ in 0..3 {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, 844.0))),
                    ..Default::default()
                });
                draw_vital_counts(&ctx, &viewport, 0, 30, arrows);
                bounds = ctx.end_pass().shapes.into_iter().filter_map(|clipped| {
                    if let egui::Shape::Text(text) = clipped.shape {
                        Some(text.visual_bounding_rect())
                    } else { None }
                }).collect();
            }
            assert_eq!(bounds.len(), if arrows > 0 { 2 } else { 1 }, "every count label must be painted");
            for rect in bounds {
                assert!(rect.left() >= 0.0 && rect.right() <= width as f32,
                    "complete count text must fit within the {width}-point viewport: {rect:?}");
            }
        }
    }

    #[test]
    fn hud_full_size_above_threshold() {
        // 1080p TV quad quadrants (960×540), 4K quads (1920×1080), and
        // any single-player full-screen viewport must stay at 1.0 scale.
        // Widths are in egui points (DPI-independent).
        assert_eq!(hud_scale(960.0), 1.0);
        assert_eq!(hud_scale(1920.0), 1.0);
        assert_eq!(hud_scale(720.0), 1.0);
    }

    #[test]
    fn hud_shrinks_below_threshold() {
        // Sub-1080p TV → quad quadrants get the shrunk HUD so the
        // 9-slot hotbar stops crowding the viewport edges.
        assert_eq!(hud_scale(640.0), 0.75);
        assert_eq!(hud_scale(480.0), 0.75);
        assert_eq!(hud_scale(360.0), 0.75);
    }

    #[test]
    fn hotbar_fits_inside_smallest_target_quad() {
        // 480×270 (sub-1080p quad) is the smallest documented quad
        // quadrant. The scaled hotbar (9 * 48 + 8 * 4 = 464px at full
        // size → 348px at 0.75) must leave at least 16px of slack on
        // each side so the slots aren't pressed into the bezel.
        let scale = hud_scale(480.0);
        let total_w = 9.0 * 48.0 * scale + 8.0 * 4.0 * scale;
        assert!(total_w < 480.0 - 32.0, "scaled hotbar {} must leave slack", total_w);
    }

    /// The off-hand box is on screen and clear of the hotbar at every
    /// viewport the HUD lays out for, including quad quadrants and a phone.
    #[test]
    fn the_offhand_box_is_on_screen_and_never_overlaps_the_hotbar() {
        for (vp_x, w, h) in [(0.0, 1280.0, 720.0), (0.0, 800.0, 360.0), (0.0, 640.0, 360.0), (0.0, 480.0, 270.0), (640.0, 640.0, 360.0), (0.0, 360.0, 640.0)] {
            let g = hotbar_geom(vp_x, 0.0, w, h);
            let (ox, oy, side) = g.offhand_box();
            assert!(ox >= vp_x && ox + side <= vp_x + w && oy >= 0.0 && oy + side <= h, "{w}x{h}: the box ({ox},{oy}) is on screen");
            let hotbar = (g.x, g.y, g.x + g.total_w, g.y + g.slot);
            let disjoint = ox + side <= hotbar.0 || ox >= hotbar.2 || oy + side <= hotbar.1 || oy >= hotbar.3;
            assert!(disjoint, "{w}x{h}: the box does not cover a hotbar slot");
        }
        // Wide enough: it sits level with the hotbar, left of slot 0.
        let g = hotbar_geom(0.0, 0.0, 1280.0, 720.0);
        let (ox, oy, side) = g.offhand_box();
        assert_eq!((oy, side), (g.y, g.slot));
        assert!(ox + side < g.x);
    }

    // ── Reserve gauge helpers ────────────────────────────────────────

    #[test]
    fn tier_colour_warms_with_richness() {
        // Sanity: warmer colour at higher tier. Compare R channel.
        // Empty/Thin are cool greys/blues (low R); Healthy/Fat warm
        // through to gold (high R).
        let r_empty = tier_colour(RichnessTier::Empty).r();
        let r_thin = tier_colour(RichnessTier::Thin).r();
        let r_healthy = tier_colour(RichnessTier::Healthy).r();
        let r_fat = tier_colour(RichnessTier::Fat).r();
        assert!(r_healthy > r_thin, "Healthy should be warmer than Thin");
        assert!(r_fat > r_healthy, "Fat should be warmer than Healthy");
        // Empty is cool-grey; Thin shifts towards cool-blue but
        // similar low-R. Just check they're not warmer than Healthy.
        assert!(r_empty < r_healthy);
    }

    #[test]
    fn mining_rate_scales_with_richness() {
        // 1.0 -> base rate (~20 sats/1000 digs). 0.0 -> 0. 0.5 -> half.
        let full = mining_rate_text(1.0);
        assert!(full.contains("20"), "full rate expected ~20: {}", full);
        let empty = mining_rate_text(0.0);
        assert!(empty.contains("0"), "empty rate expected 0: {}", empty);
        let half = mining_rate_text(0.5);
        assert!(half.contains("10"), "half rate expected ~10: {}", half);
    }

    #[test]
    fn mining_rate_clamps_above_one() {
        // A misbehaving server claiming richness > 1.0 must not produce
        // absurd mining-rate text — clamp at the upper bound.
        let over = mining_rate_text(2.5);
        assert!(over.contains("20"), "clamped to 20 sats: {}", over);
    }

    #[test]
    fn mining_rate_handles_negative() {
        // Negative richness clamps to 0.
        let neg = mining_rate_text(-1.0);
        assert!(neg.contains("0"), "negative clamps to 0: {}", neg);
    }

    // ── Fund-the-Reserve dialog ──────────────────────────────────────

    #[test]
    fn split_breakdown_sums_to_total() {
        // The dialog displays four numbers; if they don't sum to the
        // total the player will spot the discrepancy. Test every preset.
        for total in [100u32, 500, 1000, 5000] {
            let (pool, creator, platform, reserve) =
                compute_split_breakdown(total, 50, 30, 15);
            assert_eq!(
                pool + creator + platform + reserve, total,
                "split for {} didn't sum: pool {} + creator {} + platform {} + reserve {}",
                total, pool, creator, platform, reserve,
            );
        }
    }

    #[test]
    fn split_breakdown_matches_spec_6_default_percentages() {
        // Spec 6 §5.2 standard template: pool 50%, creator 30%, platform
        // 15%, reserve 5%. A 1000-sat payment should split 500/300/150/50.
        let (pool, creator, platform, reserve) =
            compute_split_breakdown(1000, 50, 30, 15);
        assert_eq!(pool, 500);
        assert_eq!(creator, 300);
        assert_eq!(platform, 150);
        assert_eq!(reserve, 50);
    }

    #[test]
    fn split_breakdown_rounding_lands_in_reserve() {
        // Integer math: a 7-sat split at 50/30/15/5 truncates the named
        // shares and the remainder rolls into reserve.
        let (pool, creator, platform, reserve) =
            compute_split_breakdown(7, 50, 30, 15);
        // pool = 7*50/100 = 3 ; creator = 7*30/100 = 2 ; platform = 7*15/100 = 1
        // reserve = 7 - 3 - 2 - 1 = 1
        assert_eq!(pool, 3);
        assert_eq!(creator, 2);
        assert_eq!(platform, 1);
        assert_eq!(reserve, 1);
        assert_eq!(pool + creator + platform + reserve, 7);
    }

    #[test]
    fn fund_dialog_state_default_is_reasonable() {
        // The dialog defaults must be sensible — non-zero amount,
        // public sponsorship (anonymous = false by default per Spec
        // 16 §5 + Spec 6 §6.2 amended: sponsorship is public by
        // default, opt-out available).
        let state = FundDialogState::default();
        assert!(state.amount_sats >= 100, "default amount must be at least the minimum");
        assert!(!state.anonymous, "default sponsorship is public");
    }

    #[test]
    fn fund_action_equality_for_caller_branches() {
        // The caller pattern-matches FundDialogAction; quick sanity
        // that Confirm with the same fields is equal so tests can use
        // direct comparison.
        let a = FundDialogAction::Confirm { amount_sats: 500, anonymous: true };
        let b = FundDialogAction::Confirm { amount_sats: 500, anonymous: true };
        let c = FundDialogAction::Confirm { amount_sats: 500, anonymous: false };
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    // ── #44 Phase 1 — debug HUD helpers (facing + FPS) ───────────────

    #[test]
    fn yaw_to_compass_cardinals() {
        use std::f32::consts::PI;
        // Camera convention (camera.rs:483 forward()): yaw 0 → -Z, and
        // increasing yaw rotates CCW (yaw π/2 → -X). Minecraft axis
        // labelling: -Z=N, -X=W, +Z=S, +X=E.
        assert_eq!(yaw_to_compass(0.0), "N");
        assert_eq!(yaw_to_compass(PI / 2.0), "W");
        assert_eq!(yaw_to_compass(PI), "S");
        assert_eq!(yaw_to_compass(3.0 * PI / 2.0), "E");
        // Wrap-around: 2π is North again.
        assert_eq!(yaw_to_compass(2.0 * PI), "N");
        // Negative yaw normalises (-π/2 == 3π/2 → E).
        assert_eq!(yaw_to_compass(-PI / 2.0), "E");
    }

    #[test]
    fn yaw_to_compass_intercardinals() {
        use std::f32::consts::PI;
        // π/4 sits exactly between N (-Z) and W (-X) → NW.
        assert_eq!(yaw_to_compass(PI / 4.0), "NW");
        assert_eq!(yaw_to_compass(3.0 * PI / 4.0), "SW");
        assert_eq!(yaw_to_compass(5.0 * PI / 4.0), "SE");
        assert_eq!(yaw_to_compass(7.0 * PI / 4.0), "NE");
    }

    #[test]
    fn yaw_to_bearing_standard_compass() {
        use std::f32::consts::PI;
        // Standard compass bearing: N=0, E=90, S=180, W=270.
        assert_eq!(yaw_to_bearing(0.0), 0); // N
        assert_eq!(yaw_to_bearing(PI), 180); // S
        // yaw π/2 faces W → bearing 270; yaw 3π/2 faces E → bearing 90.
        assert_eq!(yaw_to_bearing(PI / 2.0), 270);
        assert_eq!(yaw_to_bearing(3.0 * PI / 2.0), 90);
        // Wrap stays in [0,360).
        assert!(yaw_to_bearing(2.0 * PI) < 360);
    }

    #[test]
    fn fps_from_frame_ms_typical() {
        // 16.667 ms ≈ 60 fps; 33.333 ms ≈ 30 fps.
        assert_eq!(fps_from_frame_ms(1000.0 / 60.0), 60);
        assert_eq!(fps_from_frame_ms(1000.0 / 30.0), 30);
        assert_eq!(fps_from_frame_ms(10.0), 100);
    }

    #[test]
    fn fps_from_frame_ms_guards_nonpositive() {
        // No samples yet (0 ms) or a bogus negative → 0, never a divide blow-up.
        assert_eq!(fps_from_frame_ms(0.0), 0);
        assert_eq!(fps_from_frame_ms(-5.0), 0);
    }
}


#[cfg(test)]
mod plan_hint_tests {
    use super::*;

    #[test]
    fn rain_keeps_the_touch_reading_clear_with_or_without_particles() {
        for touch in [true, false] {
            for streaks in [true, false] {
                let ctx = egui::Context::default();
                let viewport = ViewportRect::full(2297, 1080);
                let out = ctx.run_ui(Default::default(), |ui| {
                    use crate::rain::Effect;
                    let effect = if streaks { Effect::Streaks } else { Effect::Drops };
                    rain_overlay(ui.ctx(), &viewport, 512, Default::default(), effect, touch);
                });
                let mut tint = false;
                let mut label = false;
                let mut drops = 0;
                for shape in &out.shapes {
                    match &shape.shape {
                        egui::Shape::Rect(r) if r.fill.a() == 26 => tint = true,
                        egui::Shape::LineSegment { .. } => drops += 1,
                        egui::Shape::Text(t) if t.galley.text() == "Rain" => label = true,
                        _ => {}
                    }
                }
                assert!(tint);
                assert_eq!(label, streaks && !touch);
                assert_eq!(drops, if streaks { 70 } else { 0 });
            }
        }
    }

    #[test]
    fn held_name_clears_the_target_on_short_phones_and_stays_centred_on_a_tablet() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |_| {
            for (width, height, aim, side) in [
                (765.0, 344.0, egui::pos2(382.5, 180.0), true),
                (640.0, 304.0, egui::pos2(336.0, 160.0), true),
                (768.0, 576.0, egui::pos2(384.0, 288.0), false),
            ] {
                let vp = ViewportPts { x: 12.0, y: 0.0, width, height };
                let stack = hud_stack(vp, hud_scale(width));
                let mut input = crate::touch_input::TouchInput::new();
                for left_handed in [false, true, false] {
                    input.set_left_handed(left_handed);
                    input.begin_hud(&ctx);
                    for name in ["Oak Planks", "A very long name on a carefully drawn Railway Station Plan"] {
                        let (rect, _) = held_name_layout(&ctx, vp, aim, name.into(), true);
                        assert!(rect.bottom() <= stack.bubbles_y);
                        assert!(!rect.intersects(egui::Rect::from_center_size(aim, egui::Vec2::splat(50.0))));
                        let stick = crate::touch_input::joystick_home(width, height);
                        let reach = stick.x + crate::touch_input::joy_radius(height);
                        if !side {
                            assert!((rect.center().x - (vp.x + width * 0.5)).abs() < 0.01);
                        } else if left_handed {
                            assert!(rect.right() < vp.x + width - reach);
                            assert!(rect.left() >= aim.x + 27.0);
                        } else {
                            assert!(rect.left() > vp.x + reach);
                            assert!(rect.right() <= aim.x - 27.0);
                        }
                    }
                }
            }
        });
    }

    /// Device check 2026-12-11: the wall warning wrapped from a fixed top and covered the hotbar. The hint box
    /// is pinned by its bottom edge above the name and vitals (so a wrap grows upward),
    /// centred, and wraps inside its viewport, on a phone, a desktop and a split-screen half.
    #[test]
    fn hotbar_hint_sits_over_the_hotbar_and_grows_upward() {
        for (w, h) in [(800.0_f32, 360.0_f32), (1920.0, 1080.0), (960.0, 540.0), (400.0, 300.0)] {
            let vp = ViewportPts { x: 10.0, y: 20.0, width: w, height: h };
            let (anchor, wrap_w) = hotbar_hint_place(ViewportPts { ..vp });
            let hotbar_top = vp.y + vp.height - 16.0 - 48.0 * hud_scale(vp.width);
            let stack = hud_stack(ViewportPts { ..vp }, hud_scale(vp.width));
            assert!(anchor.y < hotbar_top, "{w}x{h}: the hint's bottom is over the hotbar");
            assert!(anchor.y < stack.name_y, "{w}x{h}: clear of the held item's name and vitals");
            assert!((anchor.x - (vp.x + vp.width / 2.0)).abs() < 0.01, "{w}x{h}: centred");
            assert!(wrap_w <= vp.width - 32.0 || wrap_w == 160.0, "{w}x{h}: it wraps inside the viewport");
        }
    }

    #[test]
    fn plan_hint_warns_about_the_wall_overload() {
        assert!(plan_hint_text(true).contains("WALL"), "wall aim warns about hanging");
        assert!(plan_hint_text(false).contains("Right-click the ground"));
        assert!(held_plan_hint(true, true, false).contains("wall"));
        assert!(held_plan_hint(false, true, false).contains("tap Place"));
        assert!(held_plan_hint(false, true, true).contains("Steps"));
        assert!(held_plan_hint(true, true, true).contains("wall"));
        assert_eq!(held_plan_hint(false, false, true), plan_hint_text(false));
    }
}

/// HUD panels on a phone: the viewport is in physical pixels (2400 x 1080 on a 3.0 points-per-pixel
/// phone), egui places in points (800 x 360), so a panel centred on `viewport.width / 2` lands at
/// 1200 "points" and egui drags it back to the screen's right edge.
#[cfg(test)]
mod phone_placement_tests {
    use super::*;

    const PPP: f32 = 3.0;
    const SCREEN: egui::Vec2 = egui::vec2(800.0, 360.0);

    /// Run `draw` for a few frames on the phone and say where the area `id` ended up.
    fn placed(viewport: ViewportRect, id: egui::Id, draw: impl FnMut(&egui::Context, &ViewportRect)) -> egui::Rect {
        placed_on(SCREEN, viewport, id, draw)
    }

    fn placed_on(screen: egui::Vec2, viewport: ViewportRect, id: egui::Id, mut draw: impl FnMut(&egui::Context, &ViewportRect)) -> egui::Rect {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, true);
        ctx.set_pixels_per_point(PPP);
        for _ in 0..6 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| draw(ui.ctx(), &viewport));
        }
        ctx.memory(|m| m.area_rect(id)).unwrap_or_else(|| panic!("{id:?} was never drawn"))
    }

    fn phone_viewport() -> ViewportRect {
        ViewportRect::full((SCREEN.x * PPP) as u32, (SCREEN.y * PPP) as u32)
    }

    /// The panel was placed to be `declared_w` wide and centred across `across` (its content may
    /// come out narrower), so its left edge is half that width left of the middle, and all of it
    /// is inside.
    fn assert_centred_across(rect: egui::Rect, across: egui::Rangef, declared_w: f32, what: &str) {
        let left = (across.min + across.max) / 2.0 - declared_w / 2.0;
        assert!((rect.left() - left).abs() < 1.0, "{what} starts at x = {} instead of {left}: {rect:?}", rect.left());
        assert!(rect.left() >= across.min - 0.5 && rect.right() <= across.max + 0.5, "{what} {rect:?} is not inside {across:?}");
    }

    #[test]
    fn the_ghost_line_names_the_keys_as_bound() {
        use crate::keybindings::Binding;
        use winit::keyboard::KeyCode;
        let mut keys = Bindings::defaults();
        assert_eq!(
            ghost_controls_text(&keys),
            "Left-click: build here  ·  Q/E: rotate  ·  Right-click: cancel",
            "the shipped line is unchanged"
        );
        keys.rebind(Action::PlanRotateCcw, Binding::Key(KeyCode::KeyZ));
        assert_eq!(ghost_controls_text(&keys), "Left-click: build here  ·  Z/E: rotate  ·  Right-click: cancel");
    }

    #[test]
    fn the_objective_panel_is_inside_a_phone_screen_and_centred() {
        let rect = placed(phone_viewport(), egui::Id::new("objective_panel"), |ctx, vp| {
            draw_objective_panel(ctx, vp, "Grey Quarry", "Break the stone", "0 / 3", &Bindings::defaults(), Default::default());
        });
        assert_centred_across(rect, egui::Rangef::new(0.0, SCREEN.x), 460.0, "the objective panel");
        assert!(rect.top() >= 0.0 && rect.bottom() <= SCREEN.y, "the objective panel {rect:?} is off the screen");
    }

    #[test]
    fn the_build_choice_panel_is_inside_a_phone_screen_and_centred() {
        let rect = placed(phone_viewport(), egui::Id::new(("build_choice", 0usize)), |ctx, vp| {
            draw_build_choice(ctx, vp, 0, "Cottage", Some("Locks at the start: 3\u{00D7} Stone."), Some(crate::places::crews::MEMBER_LINE));
        });
        assert_centred_across(rect, egui::Rangef::new(0.0, SCREEN.x), 460.0, "the build-choice panel");
        assert!(rect.top() >= 0.0, "the build-choice panel {rect:?} starts above the screen");
    }

    /// Device check 2026-12-11: a Plan's refusal toast was drawn across the held item's name, so it read
    /// "Foundation isn't! Railway Station : fill underneath". The toast now sits over the name row.
    #[test]
    fn the_toast_never_covers_the_held_items_name() {
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::STONE, 12)));
        let registry = BlockRegistry::new();
        for (screen, ppp) in [(egui::vec2(1920.0, 1028.0), 1.0), (egui::vec2(1280.0, 720.0), 1.0), (SCREEN, PPP), (egui::vec2(640.0, 360.0), 2.0)] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            let viewport = ViewportRect::full((screen.x * ppp) as u32, (screen.y * ppp) as u32);
            for _ in 0..4 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), ..Default::default() };
                let _ = ctx.run_ui(input, |ui| {
                    let ctx = ui.ctx();
                    draw_block_name(ctx, &viewport, 0, &inventory, 0, &registry);
                    draw_toast_box(ctx, crate::plan::placement_check_message(crate::plan::PlacementCheck::NotFlat));
                });
            }
            let name = ctx.memory(|m| m.area_rect(egui::Id::new(("block_name", 0usize)))).expect("the name was drawn");
            let toast = ctx.memory(|m| m.area_rect(egui::Id::new("toast"))).expect("the toast was drawn");
            assert!(!toast.intersects(name), "{screen:?}: the toast {toast:?} covers the name {name:?}");
            assert!(toast.top() >= 0.0, "{screen:?}: the toast {toast:?} is off the top");
        }
    }

    #[test]
    fn a_split_screen_viewport_centres_its_panel_on_its_own_half() {
        // A 1200 x 360 point window split in two: the right half is physical x 1800..3600, which is
        // points 600..1200.
        let right_half = ViewportRect { x: 1800, y: 0, width: 1800, height: 1080 };
        let rect = placed_on(egui::vec2(1200.0, 360.0), right_half, egui::Id::new("objective_panel"), |ctx, vp| {
            draw_objective_panel(ctx, vp, "Grey Quarry", "Break the stone", "0 / 3", &Bindings::defaults(), Default::default());
        });
        assert_centred_across(rect, egui::Rangef::new(600.0, 1200.0), 460.0, "the objective panel");
    }
}

#[cfg(test)]
mod spyglass_lens_tests {
    use super::*;

    /// pt1124 (0.2.43) — the lens is dark from the circle outward to the corners,
    /// the shadow lies inside the rim, and every ring's mesh stays within its radii.
    #[test]
    fn the_spyglass_lens_is_dark_outside_the_circle_and_shaded_just_inside_it() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
        let r = 720.0 * SPYGLASS_LENS_SHARE * 0.5;
        let rings = spyglass_lens_rings(rect);
        let dark = rings.iter().find(|(_, _, c)| *c == egui::Color32::from_rgb(8, 7, 6)).expect("the dark");
        assert!((dark.0 - r).abs() < 1e-3, "the dark starts at the circle ({})", dark.0);
        assert!(dark.1 > 640.0f32.hypot(360.0), "and covers the corners ({})", dark.1);
        let shadows: Vec<_> = rings.iter().filter(|(_, _, c)| c.r() == 0 && c.a() < 255).collect();
        assert_eq!(shadows.len(), 4);
        assert!(shadows.iter().all(|(a, b, _)| *b <= r + 1e-3 && *a < *b && *a > r * 0.9), "inside the rim");
        let rim = rings.iter().find(|(_, _, c)| *c == egui::Color32::from_rgb(150, 98, 46)).expect("the rim");
        assert!((rim.0 - r).abs() < 1e-3 && rim.1 - rim.0 <= 6.0, "a thin rim at the circle");
        for (r_in, r_out, colour) in rings {
            let m = ring_mesh(rect.center(), r_in, r_out, colour);
            assert!(!m.indices.is_empty());
            for v in &m.vertices {
                let d = (v.pos - rect.center()).length();
                assert!(d >= r_in - 1e-2 && d <= r_out + 1e-2, "{d} outside {r_in}..{r_out}");
            }
        }
    }
}
