//! The Trials album: every kept postcard, full screen, grouped by shelf in the
//! gallery's order (Make, Tend, Tech, Brave, Against the clock), newest first.
//! Click one to see it large; Back or Escape steps out. Like the gallery it
//! shows no counts, totals or "x of y": it fills like a scrapbook.
//! Design: `docs/vision/trials-two-acts.md` §C.1 principle 2 and §C.2 "Album".

use crate::brand;
use crate::trials_gallery_ui::{cover_uv, GalleryState};

/// The album's own state, held on `GalleryState` while it is open.
#[derive(Default)]
pub struct AlbumView {
    /// The postcard shown large (an index into the gallery's postcards).
    pub(crate) enlarged: Option<usize>,
}

/// The album's widest content; wider screens centre it.
const MAX_CONTENT: f32 = 1120.0;
/// Space between postcards in a row.
const GAP: f32 = 18.0;
/// A portrait phone shows two postcards a row when each gets at least this.
const PHONE_TWO_UP: f32 = 148.0;
/// On larger screens a postcard aims for about this width (three to five a row).
const DESKTOP_THUMB: f32 = 230.0;
const EMPTY_LINE: &str = "Finish a trial and its postcard lands here.";

fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

/// How many postcards a row of `width` points holds, and each one's width. Two on a
/// portrait phone when each gets at least 148 points, else one centred and full width;
/// three to five on a larger screen.
pub(crate) fn grid(width: f32) -> (usize, f32) {
    let width = width.clamp(1.0, MAX_CONTENT);
    let cols = if width < 600.0 {
        if (width - GAP) / 2.0 >= PHONE_TWO_UP { 2 } else { 1 }
    } else {
        (((width + GAP) / (DESKTOP_THUMB + GAP)).floor() as usize).clamp(3, 5)
    };
    let thumb = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
    (cols, thumb)
}

/// A day as "19 Dec 2026", from unix milliseconds (UTC; a caption, not a record).
pub(crate) fn day_of(ms: u64) -> String {
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = (ms / 86_400_000) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{day} {} {year}", MONTHS[(month - 1) as usize])
}

/// A postcard in its cream frame, a two-point rule round the photograph, and a soft
/// shadow. `lift` 0..1 grows it.
fn paint_postcard(painter: &egui::Painter, rect: egui::Rect, tex: Option<egui::TextureId>, lift: f32) {
    let r = egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 + 0.04 * lift));
    let border = (r.width() * 0.03).clamp(6.0, 14.0);
    let cr = egui::CornerRadius::same(4);
    painter.add(
        egui::Shadow {
            offset: [0, (3.0 + 5.0 * lift) as i8],
            blur: (8.0 + 10.0 * lift) as u8,
            spread: 0,
            color: egui::Color32::from_black_alpha((80.0 + 60.0 * lift) as u8),
        }
        .as_shape(r, cr),
    );
    painter.rect_filled(r, cr, egui::Color32::from_rgb(245, 240, 228));
    let inner = r.shrink(border);
    painter.rect_stroke(
        inner.expand(2.0),
        egui::CornerRadius::same(3),
        egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(214, 200, 170)),
        egui::StrokeKind::Inside,
    );
    match tex {
        Some(t) => {
            painter.add(egui::Shape::Rect(
                egui::epaint::RectShape::filled(inner, egui::CornerRadius::same(2), egui::Color32::WHITE)
                    .with_texture(t, cover_uv(inner)),
            ));
        }
        None => {
            painter.rect_filled(inner, egui::CornerRadius::same(2), egui::Color32::from_rgb(58, 66, 74));
        }
    }
}

/// Draw the album full-screen for one frame (the gallery hands over to it
/// while it is open). `modal_open` mutes the keyboard as the gallery does.
pub fn draw(ctx: &egui::Context, st: &mut GalleryState, modal_open: bool) {
    let Some(view) = st.album.as_ref() else { return };
    let still = crate::egui_integration::reduce_motion(ctx);
    let enlarged = view.enlarged.filter(|&i| i < st.postcards.len());

    if !modal_open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        step_back(st, enlarged.is_some());
        return;
    }

    // Textures and captions for what this frame shows.
    let groups = crate::postcard::album_groups(&st.postcards);
    let shown: Vec<usize> = match enlarged {
        Some(i) => vec![i],
        None => groups.iter().flat_map(|(_, idx)| idx.iter().copied()).collect(),
    };
    let mut tex = std::collections::HashMap::new();
    for i in shown {
        tex.insert(i, st.postcard_texture(ctx, i));
    }
    let caption = |st: &GalleryState, i: usize| -> String {
        st.postcards.get(i).and_then(|p| st.title_of(&p.token)).unwrap_or_default()
    };

    let mut back = false;
    let mut opened: Option<usize> = None;
    #[allow(deprecated)]
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(brand::DEEP_FRONTIER))
        .show(ctx, |ui| crate::ui_safe_area::inside(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("\u{2039}  Back").size(15.0).color(brand::STONE))
                            .min_size(egui::vec2(0.0, crate::ui_safe_area::HIT))
                            .corner_radius(egui::CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    back = true;
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Album").size(26.0).strong().color(brand::COPPER));
            });

            if let Some(i) = enlarged {
                // One postcard, as large as fits.
                ui.add_space(12.0);
                let avail = ui.available_size();
                let w = avail.x.min((avail.y - 60.0).max(120.0) * 16.0 / 9.0).min(960.0);
                let h = w * 9.0 / 16.0;
                ui.vertical_centered(|ui| {
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
                    paint_postcard(ui.painter(), rect, tex.get(&i).copied().flatten(), 0.0);
                    if resp.clicked() {
                        back = true;
                    }
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new(caption(st, i)).size(20.0).color(brand::STONE));
                });
                return;
            }

            if groups.is_empty() {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(EMPTY_LINE).size(18.0).color(brand::MUTED_TEXT));
                });
                return;
            }

            // A trial with more than one postcard gets each one's day under its title.
            let mut seen = std::collections::HashMap::<&str, usize>::new();
            for p in &st.postcards {
                *seen.entry(p.token.as_str()).or_default() += 1;
            }
            let dated: Vec<bool> = st.postcards.iter().map(|p| seen.get(p.token.as_str()).is_some_and(|n| *n > 1)).collect();
            egui::ScrollArea::vertical().id_salt("trials_album").auto_shrink([false, false]).show(ui, |ui| {
                let full = ui.available_width();
                let content = full.min(MAX_CONTENT);
                let (cols, thumb) = grid(content);
                let thumb_h = thumb * 9.0 / 16.0;
                // Centre the album in a wide window; a lone photo centres on a phone.
                let inset = ((full - content) * 0.5).max(0.0);
                for (kind, idx) in &groups {
                    let colour = rgb(kind.color_rgb());
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.add_space(inset);
                        crate::trials_gallery_ui::emblem::show(ui, *kind, 22.0);
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(kind.title())
                                .size(20.0)
                                .strong()
                                .color(colour),
                        );
                    });
                    ui.add_space(8.0);
                    for line in idx.chunks(cols) {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = GAP;
                            let used = line.len() as f32 * thumb + (line.len() as f32 - 1.0) * GAP;
                            let lead = if cols == 1 { (full - used) * 0.5 } else { inset };
                            if lead > GAP {
                                ui.add_space(lead - GAP);
                            }
                            for &i in line {
                                ui.vertical(|ui| {
                                    ui.set_width(thumb);
                                    let (rect, resp) =
                                        ui.allocate_exact_size(egui::vec2(thumb, thumb_h), egui::Sense::click());
                                    let focused = resp.hovered() || resp.has_focus();
                                    let lift = if still { 0.0 } else {
                                        ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12)
                                    };
                                    paint_postcard(ui.painter(), rect, tex.get(&i).copied().flatten(), lift);
                                    if still && focused {
                                        crate::trials_gallery_ui::steady_focus(ui.painter(), rect, 4);
                                    }
                                    if resp.clicked() {
                                        opened = Some(i);
                                    }
                                    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(caption(st, i)).size(15.0).color(brand::STONE))
                                            .truncate(),
                                    );
                                    if dated.get(i).copied().unwrap_or(false)
                                        && let Some(p) = st.postcards.get(i)
                                    {
                                        ui.label(egui::RichText::new(day_of(p.ms)).size(12.0).color(brand::MUTED_TEXT));
                                    }
                                });
                            }
                        });
                        ui.add_space(12.0);
                    }
                }
                ui.add_space(20.0);
            });
        }));

    if back {
        step_back(st, enlarged.is_some());
    } else if let (Some(i), Some(view)) = (opened, st.album.as_mut()) {
        view.enlarged = Some(i);
    }
}

/// Back: from a large postcard to the album, from the album to the gallery.
fn step_back(st: &mut GalleryState, enlarged: bool) {
    if enlarged {
        if let Some(view) = st.album.as_mut() {
            view.enlarged = None;
        }
    } else {
        st.album = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_album_line_is_friendly_and_shows_no_count() {
        assert!(EMPTY_LINE.contains("postcard"));
        assert!(!EMPTY_LINE.chars().any(|c| c.is_ascii_digit()));
    }

    #[test]
    fn the_grid_fills_the_row_on_phones_tablets_and_desktops() {
        // A portrait phone (390 less its margins): two to a row.
        let (cols, w) = grid(358.0);
        assert_eq!(cols, 2);
        assert!(w >= PHONE_TWO_UP);
        // Too narrow for two: one, the full width.
        assert_eq!(grid(290.0), (1, 290.0));
        // Tablet and desktop: three to five, and the row is used to its end.
        for width in [700.0, 834.0, 1024.0, 1216.0, 1600.0] {
            let (cols, w) = grid(width);
            assert!((3..=5).contains(&cols), "{width}: {cols}");
            let used = cols as f32 * w + (cols as f32 - 1.0) * GAP;
            assert!((used - width.min(MAX_CONTENT)).abs() < 0.01, "{width}: {used}");
        }
    }

    #[test]
    fn a_postcard_day_reads_as_a_plain_date() {
        assert_eq!(day_of(0), "1 Jan 1970");
        assert_eq!(day_of(1_766_102_400_000), "19 Dec 2025");
        assert_eq!(day_of(1_709_164_800_000), "29 Feb 2024");
    }

    #[test]
    fn back_steps_out_of_a_large_postcard_then_the_album() {
        let mut st = GalleryState::default();
        st.open_with(crate::trials::TrialBests::default(), crate::postcard::fixtures());
        st.open_album();
        st.album.as_mut().unwrap().enlarged = Some(0);
        step_back(&mut st, true);
        assert!(st.album.as_ref().is_some_and(|a| a.enlarged.is_none()));
        step_back(&mut st, false);
        assert!(st.album.is_none());
        assert!(st.is_open(), "the gallery stays open beneath");
    }
}
