//! The opened Trials card in the gallery and an island doorway.
use super::{
    Card, DONE_GREEN, HeroResult, MUTED, MenuAction, RIVAL_ORANGE, TEXT, brand, paint_art,
    paint_done_mark, paint_pip, rgb,
};
use egui::{Color32, RichText, TextureId, Ui, vec2};

/// Use the actual space under the header, after the platform and TV insets.
/// A doorway has its own narrower card. Only the gallery offers help and ghosts.
pub(crate) fn draw_hero(
    ui: &mut Ui,
    card: &Card,
    icons: &[TextureId],
    fresh: bool,
    postcard: Option<TextureId>,
    lobby: bool,
) -> HeroResult {
    let compact = ui.available_height() < 540.0
        || ui.available_width() < 480.0
        || crate::touch_input::is_touch_device();
    let mut out = HeroResult::default();
    // The last card's scroll offset and a held finger cannot belong to a new card.
    ui.push_id(("trial", card.token, lobby, compact), |ui| {
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("trial_reading")
            .min_scrolled_height(1.0)
            .auto_shrink([false, false]);
        if fresh {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        if compact {
            let gap = 10.0;
            ui.spacing_mut().item_spacing.y = gap;
            let height = (ui.available_height() - PLAY_HEIGHT - gap - 5.0).max(1.0);
            scroll.max_height(height).show(ui, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.spacing_mut().item_spacing.y = 4.0;
                compact_brief(ui, card, icons, postcard, height);
                race_details(ui, card);
                if lobby && card.race_id.is_some() {
                    ui.horizontal_wrapped(|ui| ghost_links(ui, card, &mut out));
                }
                satoshi(ui, card);
                ui.add_space(8.0);
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let room = (ui.available_width() - 10.0).max(1.0);
                let help = if lobby {
                    (room * 0.42).clamp(120.0, 180.0) + gap
                } else {
                    0.0
                };
                let width = (room - help).clamp(1.0, 280.0);
                ui.add_space(5.0 + ((room - width - help) / 2.0).max(0.0));
                play(ui, card, fresh, vec2(width, PLAY_HEIGHT), &mut out);
                if lobby {
                    out.how_it_works = ui
                        .add_sized(
                            vec2(help - gap, PLAY_HEIGHT),
                            egui::Button::new(RichText::new("How it works").size(15.0).color(TEXT)),
                        )
                        .clicked();
                }
            });
        } else {
            scroll.show(ui, |ui| {
                let w = ui.available_width().min(640.0);
                let pad = ((ui.available_width() - w) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        let h = if postcard.is_some() {
                            w * 9.0 / 16.0
                        } else {
                            (w * 0.5).clamp(160.0, 320.0)
                        };
                        picture(ui, card, icons, postcard, vec2(w, h));
                        ui.add_space(12.0);
                        heading(ui, card, 28.0);
                        shelf_name(ui, card);
                        premise(ui, card);
                        satoshi(ui, card);
                        objectives(ui, card);
                        race_details(ui, card);
                        ui.add_space(18.0);
                        play(ui, card, fresh, vec2(w.min(280.0), 58.0), &mut out);
                        ui.add_space(8.0);
                        if lobby {
                            ui.horizontal_wrapped(|ui| {
                                out.how_it_works = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("How it works")
                                                .size(15.0)
                                                .underline()
                                                .color(MUTED),
                                        )
                                        .frame(false),
                                    )
                                    .clicked();
                                ghost_links(ui, card, &mut out);
                            });
                        }
                        ui.add_space(20.0);
                    });
                });
            });
        }
    });
    out
}

const PLAY_HEIGHT: f32 = 48.0;

/// On a short display use the space beside the diorama for the first steps.
/// In portrait the steps have the full width, below the picture and title.
fn compact_brief(
    ui: &mut Ui,
    card: &Card,
    icons: &[TextureId],
    postcard: Option<TextureId>,
    height: f32,
) {
    let w = ui.available_width();
    let wide = w >= 460.0;
    let aspect = if postcard.is_some() { 9.0 / 16.0 } else { 0.83 };
    let art = if wide {
        // Keep the whole picture and the shelf name above the fixed actions.
        (w * 0.30)
            .min(256.0)
            .min((height - 28.0).max(72.0) / aspect)
    } else {
        (w * 0.32).min(126.0)
    };
    let h = art * aspect;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.vertical(|ui| {
            ui.set_width(art);
            picture(ui, card, icons, postcard, vec2(art, h));
            if wide {
                shelf_name(ui, card);
            }
        });
        let text_width = ui.available_width();
        ui.vertical(|ui| {
            ui.set_width(text_width);
            heading(ui, card, if wide { 24.0 } else { 21.0 });
            if wide {
                premise(ui, card);
                objectives(ui, card);
            } else {
                shelf_name(ui, card);
            }
        });
    });
    if !wide {
        premise(ui, card);
        objectives(ui, card);
    }
}

fn picture(
    ui: &mut Ui,
    card: &Card,
    icons: &[TextureId],
    postcard: Option<TextureId>,
    size: egui::Vec2,
) {
    let shelf = rgb(card.row.color_rgb());
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    paint_art(
        p,
        rect,
        [16.0; 4],
        &card.art,
        shelf,
        card.row.glyph(),
        icons,
        postcard,
    );
    p.rect_stroke(
        rect,
        16.0,
        egui::Stroke::new(3.0_f32, shelf),
        egui::StrokeKind::Inside,
    );
    if card.done || postcard.is_some() {
        paint_done_mark(p, egui::pos2(rect.right() - 22.0, rect.top() + 22.0));
    }
}

fn heading(ui: &mut Ui, card: &Card, size: f32) {
    ui.label(
        RichText::new(&card.title)
            .size(size)
            .strong()
            .color(brand::COPPER),
    );
}

fn shelf_name(ui: &mut Ui, card: &Card) {
    ui.label(
        RichText::new(format!("{} {}", card.row.glyph(), card.row.title()))
            .size(15.0)
            .color(rgb(card.row.color_rgb())),
    );
}

fn premise(ui: &mut Ui, card: &Card) {
    if !card.premise.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(&card.premise).size(16.0).color(TEXT));
    }
}

fn play(ui: &mut Ui, card: &Card, fresh: bool, size: egui::Vec2, out: &mut HeroResult) {
    let response = ui.add_sized(
        size,
        egui::Button::new(RichText::new("Play").size(22.0).color(Color32::WHITE))
            .fill(Color32::from_rgb(45, 107, 45))
            .corner_radius(10.0),
    );
    if fresh {
        response.request_focus();
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            10.0,
            egui::Stroke::new(2.0_f32, brand::LANTERN),
            egui::StrokeKind::Outside,
        );
    }
    // Opening the card and playing it are distinct presses.
    if !fresh && response.clicked() {
        out.action = Some(MenuAction::PlayScenario {
            def: Box::new(card.def.clone()),
        });
    }
}

fn satoshi(ui: &mut Ui, card: &Card) {
    let w = ui.available_width();
    let line = if crate::touch_input::is_touch_device() {
        crate::scenario::trial_satoshi_touch(card.token).0
    } else {
        card.satoshi.as_str()
    };
    // Satoshi's line, in a speech bubble.
    if !line.is_empty() {
        ui.add_space(14.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (face, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(face.center(), 19.0, brand::LANTERN);
            ui.painter().text(
                face.center(),
                egui::Align2::CENTER_CENTER,
                "S",
                egui::FontId::proportional(20.0),
                brand::DEEP_FRONTIER,
            );
            ui.add_space(10.0);
            let fill = egui::Color32::from_rgb(36, 50, 56);
            let bubble = egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0_f32, brand::BORDER))
                .corner_radius(egui::CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width((w - 38.0 - 10.0 - 30.0).max(120.0));
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Satoshi")
                                .size(15.0)
                                .strong()
                                .color(brand::LANTERN),
                        );
                        ui.add(
                            egui::Label::new(egui::RichText::new(line).size(15.0).color(TEXT))
                                .wrap(),
                        );
                    });
                });
            // The bubble's tail, pointing back at Satoshi.
            let b = bubble.response.rect;
            let y = b.min.y + 19.0;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(b.min.x + 1.0, y - 8.0),
                    egui::pos2(b.min.x + 1.0, y + 8.0),
                    egui::pos2(b.min.x - 10.0, y),
                ],
                fill,
                egui::Stroke::NONE,
            ));
        });
    }
}

fn objectives(ui: &mut Ui, card: &Card) {
    let shelf = rgb(card.row.color_rgb());
    // The ways (an `AnyOf` trial), each with its own steps; a way
    // already done wears a tick. Never a count.
    if !card.routes.is_empty() {
        ui.add_space(7.0);
        ui.label(
            egui::RichText::new("Pick a way:")
                .size(16.0)
                .strong()
                .color(TEXT),
        );
        for route in &card.routes {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let (pip, resp) =
                    ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::hover());
                paint_pip(ui.painter(), pip.center(), route.done);
                if route.done {
                    resp.on_hover_text("You have done it this way.");
                }
                ui.label(
                    egui::RichText::new(&route.name)
                        .size(16.0)
                        .strong()
                        .color(if route.done { DONE_GREEN } else { shelf }),
                );
            });
            for (i, line) in route.steps.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    ui.add_space(24.0);
                    let mark = if route.ordered {
                        format!("{}", i + 1)
                    } else {
                        "\u{2022}".to_string()
                    };
                    ui.add_sized(
                        [20.0, 18.0],
                        egui::Label::new(egui::RichText::new(mark).size(15.0).color(MUTED)),
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(line).size(15.0).color(TEXT)).wrap(),
                    );
                });
            }
        }
    } else if !card.steps.is_empty() {
        // The steps.
        ui.add_space(7.0);
        for (i, line) in card.steps.iter().enumerate() {
            ui.horizontal_top(|ui| {
                let mark = if card.ordered {
                    format!("{}", i + 1)
                } else {
                    card.row.glyph().to_string()
                };
                ui.add_sized(
                    [24.0, 20.0],
                    egui::Label::new(egui::RichText::new(mark).size(15.0).strong().color(shelf)),
                );
                ui.add(egui::Label::new(egui::RichText::new(line).size(15.0).color(TEXT)).wrap());
            });
        }
    }
}

fn race_details(ui: &mut Ui, card: &Card) {
    // A race's personal best, and an imported rival.
    if card.race_id.is_some() {
        ui.add_space(8.0);
        if let Some(t) = card.best_ticks {
            ui.label(
                egui::RichText::new(format!("Your best: {}", crate::trials::format_time(t)))
                    .size(15.0)
                    .color(DONE_GREEN),
            );
        }
        if let Some((label, t)) = &card.rival {
            ui.label(
                egui::RichText::new(format!(
                    "Rival: {label} \u{2014} {}",
                    crate::trials::format_time(*t)
                ))
                .size(15.0)
                .color(RIVAL_ORANGE),
            );
        }
    }
}

fn ghost_links(ui: &mut Ui, card: &Card, out: &mut HeroResult) {
    if let Some(id) = card.race_id {
        if card.best_ticks.is_some()
            && ui
                .add(
                    egui::Button::new(egui::RichText::new("Export ghost").size(15.0).color(MUTED))
                        .frame(false),
                )
                .on_hover_text("Save your best run as a file a friend can race against.")
                .clicked()
        {
            out.action = Some(MenuAction::ExportGhost {
                trial_id: id.to_string(),
            });
        }

        if ui
            .add(
                egui::Button::new(egui::RichText::new("Import ghost").size(15.0).color(MUTED))
                    .frame(false),
            )
            .on_hover_text("Open a friend's ghost file: it becomes the rival you race here.")
            .clicked()
        {
            out.action = Some(MenuAction::ImportGhost);
        }
    }
}
