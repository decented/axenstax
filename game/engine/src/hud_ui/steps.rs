//! A display-only reader for the keyboard or a pad. The pointer stays in
//! play and the wheel keeps its hotbar binding. Turn at wrapped line breaks
//! so a tall instruction can continue onto the next page.

use crate::brand;
use crate::controls::guide_size;
use crate::keybindings::{Action, Binding, Bindings};
use egui::{Context, FontId, Galley, Id, Key, Rangef, Rect, TextFormat, vec2};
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
fn pages(text: &Galley, height: f32) -> Vec<Rangef> {
    let mut out = Vec::new();
    let mut start = 0.0;
    for row in &text.rows {
        let rect = row.rect();
        if rect.bottom() - start > height && rect.top() > start {
            out.push(Rangef::new(start, rect.top()));
            start = rect.top();
        }
    }
    out.push(Rangef::new(start, text.size().y));
    out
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
    let bounds = safe.shrink(8.0);
    let pad = if bounds.height() < 220.0 { 8.0 } else { 14.0 };
    let width = bounds.width().min(if controls.large { 620.0 } else { 460.0 });
    let line = (width - 2.0 * pad).max(1.0);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = line;
    job.append(title, 0.0, TextFormat::simple(font(20.0), brand::LANTERN));
    if !progress.is_empty() {
        job.append(
            &format!("\n{progress}"),
            0.0,
            TextFormat::simple(font(15.0), egui::Color32::from_rgb(150, 220, 150)),
        );
    }
    job.append(&format!("\n{steps}"), 0.0, TextFormat::simple(font(15.0), brand::STONE));
    let body = ctx.fonts_mut(|f| f.layout_job(job));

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
    let available = (bounds.height().min(620.0) - 2.0 * pad - 10.0).max(1.0);
    let mut room = available - hint.size().y;
    if body.size().y > room {
        // Reserve a stable footer even on a narrow seat where the keys
        // wrap. There can be at most one page per row.
        let n = body.rows.len();
        let sample = footer(format!("{n}/{n}    {next} next    {close} close"));
        room = available - sample.size().y;
    }
    let slices = pages(&body, room.max(1.0));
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
        room = body.size().y;
    }

    let height = room + hint.size().y + 2.0 * pad + 10.0;
    let top = (safe.top() + 0.16 * safe.height())
        .min(bounds.bottom() - height)
        .max(bounds.top());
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
            painter.rect_filled(rect, 8.0, brand::SURFACE);
            let content = rect.shrink(pad);
            let window = Rect::from_min_size(content.min, vec2(line, page.span()));
            painter
                .with_clip_rect(window)
                .galley(content.min - vec2(0.0, page.min), body, brand::STONE);
            painter.galley(content.left_bottom() - vec2(0.0, hint.size().y), hint, brand::STONE);
        });
}

#[cfg(test)]
mod tests;
