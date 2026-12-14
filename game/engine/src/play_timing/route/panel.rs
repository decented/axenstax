//! A private Pause page. Keep the exits on screen and build only the
//! visible rows of the stall list, even on a very slow device.

use super::{Report, Route, Stop, Summary};
use crate::{brand, menu};
use egui::{Color32, RichText, Ui};

fn ms(ns: Option<u64>) -> String {
    ns.map_or_else(|| "—".to_owned(), |ns| format!("{:.3} ms", ns as f64 / 1e6))
}

fn line(ui: &mut Ui, text: impl Into<String>, colour: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(15.0).color(colour)).wrap());
}

fn button(ui: &mut Ui, text: &str, width: f32) -> bool {
    let response = ui.add(
        egui::Button::new(RichText::new(text).color(brand::STONE).size(16.0))
            .min_size(egui::vec2(width, 44.0))
            .fill(brand::SURFACE_SELECTED),
    );
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response.clicked()
}

fn timings(ui: &mut Ui, name: &str, samples: &Summary) {
    line(ui, name, brand::LANTERN);
    line(
        ui,
        format!(
            "P95 {}    P99 {}    Worst {}",
            ms(samples.p95),
            ms(samples.p99),
            ms(samples.worst)
        ),
        brand::STONE,
    );
}

fn summary(ui: &mut Ui, report: &Report) -> bool {
    let outcome = match report.stop {
        Stop::Complete => "Complete",
        Stop::Interrupted => "Partial run",
        Stop::Limit => "Partial run (sample limit)",
    };
    let seconds = report.elapsed_ns as f64 / 1e9;
    line(ui, format!("{outcome} · {seconds:.3} s"), brand::LANTERN);
    if let Some(display) = report.display {
        let ((w, h), (rw, rh)) = (display.screen, display.world);
        let scale = rw as f64 / w.max(1) as f64 * 100.0;
        line(
            ui,
            format!("Screen {w} × {h} px    World {rw} × {rh} px ({scale:.1}%)"),
            brand::STONE,
        );
        if report.changes > 0 {
            let changes = if report.changes == 1 {
                "change"
            } else {
                "changes"
            };
            line(
                ui,
                format!("Last size shown · {} size {changes}", report.changes),
                brand::LANTERN,
            );
        }
    }
    let frames = if report.frames.count == 1 {
        "frame"
    } else {
        "frames"
    };
    timings(
        ui,
        &format!("{} {frames}", report.frames.count),
        &report.frames,
    );
    let unit = if report.ticks.count == 1 {
        "tick"
    } else {
        "ticks"
    };
    let mut ticks = format!(
        "{} {unit} · {} with local server",
        report.ticks.count, report.hosted_ticks
    );
    if report.stop == Stop::Complete {
        ticks += &format!(" · {:.2} ticks/s", report.ticks.count as f64 / seconds);
    }
    timings(ui, &ticks, &report.ticks);
    if report.stalls.is_empty() {
        line(ui, "No frames over 100 ms", brand::STONE);
        false
    } else {
        let count = report.stalls.len();
        let name = if count == 1 { "frame" } else { "frames" };
        button(ui, &format!("View {count} {name} over 100 ms"), 232.0)
    }
}

fn scroll_keys(ui: &mut Ui) {
    // The controller's D-pad arrives as arrow keys. A long list has no
    // individual focus targets, so allow it to scroll directly.
    let direction = ui.input(|i| {
        i32::from(i.key_pressed(egui::Key::ArrowUp))
            - i32::from(i.key_pressed(egui::Key::ArrowDown))
    });
    if direction != 0 {
        ui.scroll_with_delta_animation(
            egui::vec2(0.0, 54.0 * direction as f32),
            egui::style::ScrollAnimation::none(),
        );
    }
}

impl Route {
    pub(crate) fn back(&mut self) {
        if self.stalls_open {
            self.stalls_open = false;
        } else {
            self.open = false;
        }
    }

    /// None leaves the ordinary Pause menu in charge. -1 is its no-action
    /// value. Back and Escape never start a measurement or resume play.
    pub(crate) fn panel(&mut self, ctx: &egui::Context) -> Option<i32> {
        if !self.open {
            return None;
        }
        let mut back = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut start = false;
        // egui 0.34's top-level entry point, as in draw_pause_menu.
        #[allow(deprecated)]
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(brand::DEEP_FRONTIER).inner_margin(8))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let title = if self.stalls_open { "Frames over 100 ms" } else { "Performance" };
                    ui.label(RichText::new(title).strong().size(21.0).color(brand::COPPER));
                    let width = ui.available_width().min(340.0);
                    if self.stalls_open {
                        back |= button(ui, "Back", width);
                    } else {
                        ui.allocate_ui_with_layout(egui::vec2(width, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let half = (width - ui.spacing().item_spacing.x) * 0.5;
                            back |= button(ui, "Back", half);
                            let label = if self.report.is_some() { "New 10 min run" } else { "Start 10 min run" };
                            start = button(ui, label, half);
                        });
                    }
                    ui.add_space(4.0);
                    if let Some(report) = self.report.as_ref().filter(|_| self.stalls_open) {
                        egui::ScrollArea::vertical().id_salt("performance-stalls")
                            .auto_shrink([false, false])
                            .show_rows(ui, 22.0, report.stalls.len(), |ui, rows| {
                                scroll_keys(ui);
                                for stall in &report.stalls[rows] {
                                    let duration = stall.duration_ns as f64 / 1e6;
                                    let seconds = stall.start_ns as f64 / 1e9;
                                    let row = format!("#{}    {seconds:.3} s    {duration:.6} ms", stall.frame);
                                    ui.add_sized([ui.available_width(), 22.0], egui::Label::new(RichText::new(row).size(15.0).color(brand::STONE)));
                                }
                            });
                    } else {
                        egui::ScrollArea::vertical().id_salt("performance-report")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                scroll_keys(ui);
                                ui.vertical_centered(|ui| {
                                    if let Some(report) = &self.report {
                                        self.stalls_open = summary(ui, report);
                                        ui.add_space(4.0);
                                        line(ui, "Starting another run replaces this result.", brand::MUTED_TEXT);
                                    } else {
                                        line(ui, "Start to resume play and measure frames and ticks.", brand::STONE);
                                        line(ui, "After ten minutes, open Pause → Performance to see the result.", brand::STONE);
                                        line(ui, "Pausing earlier or leaving the app ends the run early.", brand::MUTED_TEXT);
                                    }
                                    line(ui, "Only on this device. Cleared when you leave the world.", brand::MUTED_TEXT);
                                });
                            });
                    }
                });
            });
        if back {
            self.back();
        } else if start {
            return Some(menu::PAUSE_START_RUN);
        }
        Some(-1)
    }
}
