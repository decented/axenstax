//! The opened Trials card in the gallery and an island doorway.
use super::{
    Card, DONE_GREEN, HeroResult, MUTED, MenuAction, RIVAL_ORANGE, TEXT, brand, emblem, paint_art,
    paint_done_mark, rgb, with_alpha,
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
        || ui.available_width() < DESK_MIN_W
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
            // A desktop: Play sits in a fixed footer and only the reading area
            // above it scrolls, so the picture, title, premise and Play are all
            // in sight when the card opens.
            let sy = ui.spacing().item_spacing.y;
            let full = ui.available_width();
            let content = full.min(DESK_MAX_W);
            let pad = ((full - content) / 2.0).max(0.0).floor();
            let body = (ui.available_height() - FOOTER_H - sy).max(1.0);
            scroll.max_height(body).show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                ui.horizontal_top(|ui| {
                    let sx = ui.spacing().item_spacing.x;
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(pad);
                    if full > TWO_COLUMNS {
                        let info = (content - ART_COL - 32.0).clamp(420.0, 460.0);
                        let h = (ART_COL * 0.72).round();
                        ui.vertical(|ui| {
                            ui.set_width(ART_COL);
                            picture(ui, card, icons, postcard, vec2(ART_COL, h));
                        });
                        ui.add_space((content - ART_COL - info).max(0.0));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.x = sx;
                            ui.set_width(info);
                            reading(ui, card);
                        });
                    } else {
                        let w = content.min(640.0);
                        ui.add_space(((content - w) / 2.0).max(0.0));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.x = sx;
                            ui.set_width(w);
                            let h = (w * 0.5).clamp(160.0, 320.0);
                            picture(ui, card, icons, postcard, vec2(w, h));
                            ui.add_space(12.0);
                            reading(ui, card);
                        });
                    }
                });
            });
            footer(ui, card, fresh, lobby, pad, content, &mut out);
        }
    });
    out
}

const PLAY_HEIGHT: f32 = 48.0;
/// The narrowest card that gets the desktop's one-row footer: Play, How it
/// works and a race's two ghost links take about 620 points. A narrower window
/// (a desktop browser) gets the compact card, whose ghost links wrap above its
/// Play (review 2, N9).
const DESK_MIN_W: f32 = 640.0;
/// The desktop card's widest content, centred on a wide screen.
const DESK_MAX_W: f32 = 920.0;
/// Above this width the picture and the words sit side by side.
const TWO_COLUMNS: f32 = 900.0;
/// The picture's column when they do.
const ART_COL: f32 = 420.0;
/// The desktop footer: Play and How it works, with room above and below.
const FOOTER_H: f32 = 76.0;
const FOOTER_BUTTON_H: f32 = 52.0;

/// Everything a player reads on the desktop card, top to bottom.
fn reading(ui: &mut Ui, card: &Card) {
    heading(ui, card, 28.0);
    shelf_name(ui, card);
    premise(ui, card);
    race_details(ui, card);
    satoshi(ui, card);
    objectives(ui, card);
    ui.add_space(16.0);
}

/// The desktop's fixed footer: a hairline, then Play, How it works and (on a
/// race) the ghost links, all on one row.
fn footer(ui: &mut Ui, card: &Card, fresh: bool, lobby: bool, pad: f32, content: f32, out: &mut HeroResult) {
    let top = ui.cursor().min.y;
    let x0 = ui.max_rect().min.x + pad;
    ui.painter().hline(x0..=x0 + content, top, egui::Stroke::new(1.0_f32, brand::BORDER));
    ui.add_space((FOOTER_H - FOOTER_BUTTON_H) / 2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.add_space(pad);
        play(ui, card, fresh, vec2(220.0, FOOTER_BUTTON_H), out);
        if lobby {
            out.how_it_works = ui
                .add_sized(
                    vec2(168.0, FOOTER_BUTTON_H),
                    egui::Button::new(RichText::new("How it works").size(16.0).color(TEXT))
                        .fill(brand::SURFACE)
                        .stroke(egui::Stroke::new(1.0_f32, brand::BORDER))
                        .corner_radius(10.0),
                )
                .clicked();
            ghost_links(ui, card, out);
        }
    });
}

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
    let aspect = 0.83;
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
        card.row,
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
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        emblem::show(ui, card.row, 16.0);
        ui.label(
            RichText::new(card.row.title())
                .size(15.0)
                .color(rgb(card.row.color_rgb())),
        );
    });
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
            // His own face, framed, as on the briefing and the Steps tip.
            let (face, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
            crate::hud_ui::satoshi_face::paint_portrait(ui.ctx(), ui.painter(), face);
            ui.add_space(10.0);
            let fill = egui::Color32::from_rgb(36, 50, 56);
            let bubble = egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0_f32, brand::BORDER))
                .corner_radius(egui::CornerRadius::same(14))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width((w - 36.0 - 10.0 - 30.0).max(120.0));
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
            // The bubble's squared tail, pointing back at Satoshi.
            let b = bubble.response.rect;
            crate::hud_ui::satoshi_face::paint_tail(
                ui.painter(),
                b.min.x,
                face.center().y,
                fill,
                egui::Stroke::new(1.0_f32, brand::BORDER),
            );
        });
    }
}

/// The heading over an `AnyOf` trial's ways. The choice is made by playing,
/// so nothing here looks like a button to pick.
pub(crate) const WAYS_HEADING: &str = "Ways to finish";

fn objectives(ui: &mut Ui, card: &Card) {
    let shelf = rgb(card.row.color_rgb());
    // The ways (an `AnyOf` trial), each with its own steps; a way
    // already done wears a tick. Never a count.
    if !card.routes.is_empty() {
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(WAYS_HEADING)
                .size(16.0)
                .strong()
                .color(TEXT),
        );
        for (n, route) in card.routes.iter().enumerate() {
            ui.add_space(if n == 0 { 6.0 } else { 12.0 });
            ui.horizontal(|ui| {
                let (mark, resp) =
                    ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::hover());
                if route.done {
                    paint_tick(ui.painter(), mark.center());
                    resp.on_hover_text("You have done it this way.");
                } else {
                    paint_way(ui.painter(), mark, shelf);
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
        // The steps: numbered when the order matters, else the shelf's emblem.
        ui.add_space(7.0);
        for (i, line) in card.steps.iter().enumerate() {
            ui.horizontal_top(|ui| {
                if card.ordered {
                    ui.add_sized(
                        [24.0, 20.0],
                        egui::Label::new(egui::RichText::new(format!("{}", i + 1)).size(15.0).strong().color(shelf)),
                    );
                } else {
                    let (mark, _) = ui.allocate_exact_size(egui::vec2(24.0, 20.0), egui::Sense::hover());
                    let r = egui::Rect::from_center_size(mark.center(), egui::Vec2::splat(16.0));
                    emblem::paint(ui.painter(), r, emblem::for_row(card.row), 1.0);
                }
                ui.add(egui::Label::new(egui::RichText::new(line).size(15.0).color(TEXT)).wrap());
            });
        }
    }
}

/// A way done: a white tick on a green disc.
fn paint_tick(painter: &egui::Painter, centre: egui::Pos2) {
    painter.circle_filled(centre, 9.0, DONE_GREEN);
    painter.add(egui::Shape::line(
        vec![
            centre + egui::vec2(-4.0, 0.2),
            centre + egui::vec2(-1.2, 3.2),
            centre + egui::vec2(4.2, -3.0),
        ],
        egui::Stroke::new(2.2_f32, egui::Color32::WHITE),
    ));
}

/// A way not done yet: a little path that forks, in the shelf's colour.
fn paint_way(painter: &egui::Painter, rect: egui::Rect, shelf: egui::Color32) {
    let c = rect.center();
    let stroke = egui::Stroke::new(2.0_f32, with_alpha(shelf, 220));
    let fork = c + egui::vec2(0.0, 1.0);
    let base = c + egui::vec2(0.0, 8.0);
    let left = c + egui::vec2(-6.0, -6.0);
    let right = c + egui::vec2(6.0, -6.0);
    painter.line_segment([base, fork], stroke);
    painter.line_segment([fork, left], stroke);
    painter.line_segment([fork, right], stroke);
    for end in [left, right] {
        painter.circle_filled(end, 2.4, shelf);
    }
    painter.circle_filled(base, 1.6, with_alpha(shelf, 200));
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
