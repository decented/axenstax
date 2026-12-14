//! One world's page (home page overhaul spec §4.2): a big picture, the name,
//! description and mode, the facts, a large Play, "Start at", the two ways to
//! host (native), and a More ⋯ menu with everything rare or destructive.
//!
//! Every button routes through `menu::handle_card_action`, which refuses
//! (with the reason) a world saved by a newer build or retired by a handover.
//!
//! Hidden where they don't work (rule 6): hosting and Make a copy on the web;
//! the two "Save a copy" entries on Android.

use crate::brand;
use crate::lobby_pages_ui::{button, menu_button, menu_entry, HostOnline, Keys, Kind};
use crate::menu::{CardAction, MenuAction, MenuState};
use crate::ui_safe_area::Metrics;
#[cfg(not(target_arch = "wasm32"))]
use crate::worlds_ui::words;

/// Draw world `idx`'s page into `ui` (the right-hand panel, or the whole page).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    ui: &mut egui::Ui,
    state: &mut MenuState,
    idx: usize,
    m: &Metrics,
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] host: HostOnline,
    keys: Keys,
    icons: &[egui::TextureId],
) -> MenuAction {
    let mut card_action = CardAction::None;
    let Some(entry) = state.worlds.get(idx) else { return MenuAction::None };
    let meta = entry.meta.clone();
    #[cfg(not(target_arch = "wasm32"))]
    let last_played = crate::save::format_relative_time(entry.last_played);
    let size = crate::save::format_size(entry.size_bytes);
    let cloud_only = entry.cloud_only;
    let only_autosave = entry.only_autosave();
    let folder = entry.folder_name.clone();

    let frame = egui::Frame::new()
        .fill(brand::SURFACE)
        .stroke(egui::Stroke::new(1.0_f32, brand::BORDER))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(14));
    ui.push_id(("world_detail", &folder), |ui| {
        frame.show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("world_detail_scroll").auto_shrink([false, false]).show(ui, |ui| {
                let w = ui.available_width() - m.px(14.0);
                ui.set_width(w);
                let pic_h = (w * 9.0 / 16.0).min(m.px(320.0)).min(ui.ctx().content_rect().height() * 0.3);
                let (pic, _) = ui.allocate_exact_size(egui::vec2(w, pic_h), egui::Sense::hover());
                crate::world_picture::paint(ui.painter(), pic, [12.0; 4], &meta, icons);
                ui.add_space(m.px(10.0));
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&meta.display_name).size(m.px(28.0)).strong().color(brand::STONE),
                    )
                    .wrap(),
                );
                ui.horizontal(|ui| {
                    let mode = crate::world_picture::mode_label(&meta.game_mode);
                    ui.label(
                        egui::RichText::new(mode).size(m.body()).strong().color(crate::world_picture::mode_colour(&meta.game_mode)),
                    );
                    if let Some((label, _, fg)) = crate::worlds_ui::publish_badge(meta.publish_badge()) {
                        ui.label(egui::RichText::new(label).size(m.px(13.0)).color(fg));
                    }
                });
                ui.add_space(m.px(4.0));
                let desc = if meta.description.is_empty() {
                    egui::RichText::new("No description").italics()
                } else {
                    egui::RichText::new(&meta.description)
                };
                ui.label(desc.size(m.body()).color(brand::MUTED_TEXT));
                ui.add_space(m.px(6.0));
                let mut facts = vec![format!("Size {size}")];
                #[cfg(not(target_arch = "wasm32"))]
                facts.push(format!("Last played {}", last_played.to_lowercase()));
                if meta.version > 0 {
                    facts.push(format!("Version {}", meta.version));
                }
                // Tier 3 T §2.2: the pace, shown and never changed here. No word for a world with no turn.
                if let Some(name) = crate::menu::pace_name(meta.pace) {
                    facts.push(format!("Pace {name}"));
                }
                ui.label(egui::RichText::new(facts.join("  \u{00B7}  ")).size(m.body()).color(brand::MUTED_TEXT));
                // S17 (B27): where the world is, and no promise of a backup anywhere else.
                if !cloud_only {
                    ui.label(egui::RichText::new(crate::worlds_ui::words::LIVES_HERE).size(m.body()).color(brand::MUTED_TEXT));
                }
                if only_autosave {
                    ui.label(egui::RichText::new(crate::worlds_ui::words::ONLY_AUTOSAVE).size(m.body()).color(brand::STONE));
                }
                ui.add_space(m.px(14.0));

                // ▶ Play: the one big thing.
                let play_label = if entry_cloud_only(state, idx) { "\u{25B6}  Play (from Stash)" } else { "\u{25B6}  Play" };
                let play = ui.add(
                    button(m, play_label, Kind::Primary).min_size(egui::vec2(w, m.px(56.0))),
                );
                if keys.seed_focus {
                    play.request_focus();
                }
                if play.clicked() {
                    card_action = CardAction::Play;
                }
                ui.add_space(m.px(10.0));

                // Start at: the one remembered spawn choice; it applies only to Play.
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Start at").size(m.body()).color(brand::STONE));
                    let cw = (ui.available_width() - m.px(8.0)).clamp(m.px(120.0), m.px(260.0));
                    ui.spacing_mut().interact_size.y = m.hit();
                    egui::ComboBox::from_id_salt("spawn_pref_combo")
                        .width(cw)
                        .height(m.px(400.0))
                        .wrap_mode(egui::TextWrapMode::Truncate)
                        .selected_text(egui::RichText::new(state.spawn_pref.label()).size(m.body()))
                        .show_ui(ui, |ui| {
                            for opt in crate::spawn_pref::SpawnPref::all() {
                                ui.selectable_value(
                                    &mut state.spawn_pref,
                                    *opt,
                                    egui::RichText::new(opt.label()).size(m.body()),
                                );
                            }
                        });
                });
                ui.add_space(m.px(12.0));

                // Hosting (native): you host a particular world, so it's here.
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let full = egui::vec2(w, m.hit());
                    if ui.add(button(m, words::HOST_LAN, Kind::Secondary).min_size(full)).clicked() {
                        card_action = CardAction::Host;
                    }
                    let resp = ui.add_enabled(host.enabled, button(m, words::HOST_ONLINE, Kind::Secondary).min_size(full));
                    if resp.clicked() {
                        card_action = CardAction::HostOnline;
                    }
                    if let Some(note) = host.note {
                        ui.label(egui::RichText::new(note).size(m.body()).color(brand::MUTED_TEXT));
                    }
                    ui.add_space(m.px(10.0));
                }

                let a = more_menu(ui, m, state.dialog_pending());
                if !matches!(a, CardAction::None) {
                    card_action = a;
                }
            });
        });
    });
    crate::menu::handle_card_action(state, idx, card_action)
}

fn entry_cloud_only(state: &MenuState, idx: usize) -> bool {
    state.worlds.get(idx).is_some_and(|e| e.cloud_only)
}

/// More ⋯: rename, copy, save a copy, then (after a divider) Delete. No backup entry: nothing uploads a world
/// (S17, B27).
fn more_menu(ui: &mut egui::Ui, m: &Metrics, dialog_pending: bool) -> CardAction {
    let mut out = CardAction::None;
    menu_button(ui, m, "More \u{2026}", |ui| {
        let mut pick = |ui: &mut egui::Ui, a: CardAction| {
            out = a;
            ui.close();
        };
        if ui.add(menu_entry(m, "Rename and describe…", brand::STONE)).clicked() {
            pick(ui, CardAction::Edit);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if ui.add(menu_entry(m, "Make a copy", brand::STONE)).clicked() {
            pick(ui, CardAction::Fork);
        }
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        {
            if ui.add_enabled(!dialog_pending, menu_entry(m, "Save a copy as a file…", brand::STONE)).clicked() {
                pick(ui, CardAction::Export);
            }
            if ui
                .add_enabled(!dialog_pending, menu_entry(m, "Save a copy to the transfer folder", brand::STONE))
                .clicked()
            {
                pick(ui, CardAction::ExportToFolder);
            }
        }
        #[cfg(target_arch = "wasm32")]
        if ui.add(menu_entry(m, "Download a backup", brand::STONE)).clicked() {
            pick(ui, CardAction::Backup);
        }
        ui.separator();
        if ui
            .add(menu_entry(m, "Delete this world…", egui::Color32::from_rgb(236, 104, 104)))
            .clicked()
        {
            pick(ui, CardAction::Delete);
        }
    });
    out
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
                egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        output.shapes.iter().for_each(|c| walk(&c.shape, &mut out));
        out
    }

    /// S11b G2 (red line 4) — nothing on native uploads a world, so a world's More menu, opened, offers no
    /// "Keep in your Stash" entry and claims no online saving, whatever the world's saved Stash flag says.
    #[test]
    fn the_world_page_claims_no_online_saving() {
        {
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0));
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
                ctx.run(input, |ctx| {
                    #[allow(deprecated)]
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let m = Metrics::of(ui.ctx());
                        let _ = more_menu(ui, &m, false);
                    });
                })
            };
            let first = frame(vec![]);
            let at = texts(&first).into_iter().find(|(t, _)| t.starts_with("More")).expect("the More button").1.center();
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![button(true)]);
            frame(vec![button(false)]);
            let mut seen = Vec::new();
            for _ in 0..3 {
                seen = texts(&frame(vec![]));
            }
            assert!(seen.iter().any(|(t, _)| t.contains("Make a copy")), "the menu opened: {seen:?}");
            for (t, _) in &seen {
                let l = t.to_lowercase();
                assert!(
                    !(l.contains("stash") || l.contains("any device") || l.contains("online") || l.contains("upload")),
                    "the More menu claims online saving {t:?}"
                );
            }
        }
    }
}
