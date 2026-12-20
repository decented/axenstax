//! A scrolling reader for touch and a display-only reader for the keyboard or a pad. The pointer stays in
//! play and the wheel keeps its hotbar binding. Turn at wrapped line breaks
//! so a tall instruction can continue onto the next page.

use crate::brand;
use crate::controls::guide_size;
use crate::keybindings::{Action, Binding, Bindings};
use egui::{Context, FontId, Id, Key, Rangef, Rect, vec2};
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Default)]
pub(crate) struct Controls {
    pub large: bool,
    pub tool: Option<&'static str>,
    pub pad: bool,
    pub next: bool,
}

// Keep one ephemeral cursor for the whole display. Neither shared text
// nor the live progress goes into the egui store.
#[derive(Clone, Copy)]
struct Cursor {
    card: Id,
    pass: u64,
    page: usize,
}

fn current_page(ctx: &Context, card: Id, count: usize, forward: bool, back: bool) -> usize {
    let pass = ctx.cumulative_pass_nr();
    let turn = ctx.current_pass_index() == 0 && forward != back;
    ctx.data_mut(|data| {
        let id = Id::new("steps_cursor");
        let mut page = 0;
        if let Some(last) = data.get_temp::<Cursor>(id)
            && last.card == card
            && pass.saturating_sub(last.pass) <= 1
        {
            page = last.page.min(count - 1);
            if turn && last.pass != pass {
                page = if forward {
                    (page + 1) % count
                } else {
                    (page + count - 1) % count
                };
            }
        }
        data.insert_temp(id, Cursor { card, pass, page });
        page
    })
}

/// The progress line can change while the player reads. Reflow against
/// its actual size on every draw, keeping the current page where possible.
/// `rows` are the card's text rows (content y, top to bottom).
fn pages(rows: &[Rangef], total: f32, height: f32) -> Vec<Rangef> {
    let mut out = Vec::new();
    let mut start = 0.0;
    for row in rows {
        if row.max - start > height && row.min > start {
            out.push(Rangef::new(start, row.min));
            start = row.min;
        }
    }
    out.push(Rangef::new(start, total));
    out
}

/// End the initial window on a text boundary. Keep the footer outside
/// the moving text so the last row can scroll completely into view.
fn touch_height(body: &doc::Doc, available: f32) -> f32 {
    if body.height <= available {
        return available;
    }
    let limit = (available - 24.0).max(1.0);
    body.rows().into_iter().take_while(|row| row.max <= limit)
        .last().map_or(limit, |row| row.max)
}

pub(super) fn scroll(ui: &mut egui::Ui, reading: Rect, title: &str, large: bool, body: &doc::Doc) {
    let height = touch_height(body, reading.height());
    let window = Rect::from_min_size(reading.min, vec2(reading.width(), height));
    // The whole panel accepts a swipe, including the footer. Pad the end
    // by the footer height so the final line can move above it.
    let footer = reading.height() - height;
    let response = ui.scope_builder(egui::UiBuilder::new().max_rect(reading), |ui| {
        ui.set_clip_rect(reading);
        ui.style_mut().interaction.selectable_labels = false;
        egui::ScrollArea::vertical()
            .id_salt(("objective_text", title, large))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .min_scrolled_height(1.0)
            .auto_shrink([false, false])
            .max_height(reading.height())
            .show(ui, |ui| {
                let (at, _) = ui.allocate_exact_size(vec2(window.width(), body.height + footer), egui::Sense::hover());
                body.paint(ui.ctx(), ui.painter(), at.min, Rangef::new(0.0, body.height), window);
            })
    }).inner;
    if body.height <= height {
        return;
    }
    // A persistent thumb, even while the player is not dragging.
    let painter = ui.painter().with_clip_rect(reading);
    let track = Rect::from_min_size(window.right_top() - vec2(4.0, 0.0), vec2(4.0, height));
    let thumb = (height * height / body.height).max(12.0).min(height);
    let fraction = (response.state.offset.y / (body.height - height)).clamp(0.0, 1.0);
    painter.rect_filled(track, 2.0, brand::BORDER);
    let start = track.min + vec2(0.0, fraction * (height - thumb));
    painter.rect_filled(Rect::from_min_size(start, vec2(4.0, thumb)), 2.0, brand::LANTERN);
    if response.state.offset.y + height + 0.5 < body.height {
        let centre = egui::pos2(reading.center().x, (window.bottom() + reading.bottom()) * 0.5);
        painter.text(centre - vec2(8.0, 0.0), egui::Align2::CENTER_CENTER, "More steps",
            FontId::proportional(14.0), brand::LANTERN);
        let tip = centre + vec2(40.0, 3.0);
        for dx in [-5.0, 5.0] {
            painter.line_segment([tip + vec2(dx, -5.0), tip], egui::Stroke::new(2.0_f32, brand::LANTERN));
        }
    }
}

fn pressed(ctx: &Context, wanted: Key) -> bool {
    !ctx.text_edit_focused()
        && ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers, .. }
            if physical_key.unwrap_or(*key) == wanted && !modifiers.alt && !modifiers.command && !modifiers.ctrl)
            })
        })
}

/// The card's bounds, padding, outer width and text width on a seat.
pub(super) fn geometry(safe: Rect, large: bool) -> (Rect, f32, f32, f32) {
    let bounds = safe.shrink(8.0);
    let pad = if bounds.height() < 220.0 { 8.0 } else { 14.0 };
    let width = bounds.width().min(if large { 620.0 } else { 460.0 });
    let line = (width - 2.0 * pad - super::trial_top::STRIPE_W).max(1.0);
    (bounds, pad, width, line)
}

pub(super) fn paint(
    ctx: &Context,
    safe: Rect,
    title: &str,
    steps: &str,
    progress: &str,
    keys: &Bindings,
    controls: Controls,
) {
    let font = |points| FontId::proportional(guide_size(controls.large, points));
    let (bounds, pad, width, line) = geometry(safe, controls.large);
    let body = doc::layout(ctx, line, title, progress, steps, false, |p| guide_size(controls.large, p));
    let rows = body.rows();

    // Never borrow a key from an action, even in another context. F2 is
    // reserved against rebinding and unused by the game.
    let free = |code| keys.actions_for(Binding::Key(code)).next().is_none();
    let (key, label) = if free(KeyCode::PageDown) {
        (Key::PageDown, "PgDn")
    } else {
        (Key::F2, "F2")
    };
    let close = if controls.pad {
        "D-pad left".to_owned()
    } else {
        keys.hint(Action::Help)
    };
    let next = if controls.pad { "D-pad right" } else { label };
    let footer = |text| ctx.fonts_mut(|f| f.layout(text, font(13.0), brand::STONE, line));
    let mut hint = footer(format!("{close} close"));
    let available = (bounds.height().min(620.0) - 2.0 * pad - 14.0).max(1.0);
    let mut room = available - hint.size().y;
    if body.height > room {
        // Reserve a stable footer even on a narrow seat where the keys
        // wrap. There can be at most one page per row.
        let n = rows.len();
        let sample = footer(format!("{n}/{n}    {next} next    {close} close"));
        room = available - sample.size().y;
    }
    let slices = pages(&rows, body.height, room.max(1.0));
    let card = Id::new((
        title,
        controls.large,
        controls.pad,
        width as i32,
        bounds.height() as i32,
    ));
    let index = current_page(
        ctx,
        card,
        slices.len(),
        controls.next || pressed(ctx, key),
        free(KeyCode::PageUp) && pressed(ctx, Key::PageUp),
    );
    let page = slices[index];
    if slices.len() > 1 {
        hint = footer(format!(
            "{}/{}    {next} next    {close} close",
            index + 1,
            slices.len()
        ));
    } else {
        room = body.height;
    }

    let height = room + hint.size().y + 2.0 * pad + 14.0;
    // Clear of the minimap when the card would reach under it.
    let map = super::trial_top::desktop_map(safe);
    let mut top = safe.top() + 0.16 * safe.height();
    if map.left() < safe.center().x + width * 0.5 {
        top = top.max(map.bottom() + super::trial_top::GAP);
    }
    let top = top.min(bounds.bottom() - height).max(bounds.top());
    let pos = egui::pos2(safe.center().x - width * 0.5, top);
    let rect = Rect::from_min_size(pos, vec2(width, height)).intersect(bounds);
    egui::Area::new(Id::new("objective_panel"))
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .constrain(false)
        .movable(false)
        .interactable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_clip_rect(rect);
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            let painter = ui.painter();
            super::trial_top::paint_panel(painter, rect, brand::LANTERN);
            let content = rect.shrink(pad);
            let content = Rect::from_min_max(content.min + vec2(super::trial_top::STRIPE_W, 0.0), content.max);
            let window = Rect::from_min_size(content.min, vec2(line, page.span())).intersect(rect);
            body.paint(ctx, painter, content.min, page, window);
            // The footer: its own band under a thin rule.
            let foot = content.left_bottom() - vec2(0.0, hint.size().y);
            painter.line_segment(
                [egui::pos2(rect.left() + 10.0, foot.y - 6.0), egui::pos2(rect.right() - 10.0, foot.y - 6.0)],
                egui::Stroke::new(1.0_f32, brand::BORDER),
            );
            painter.galley(foot, hint, brand::MUTED_TEXT);
        });
}

pub(crate) mod doc;

#[cfg(test)]
mod tests;
