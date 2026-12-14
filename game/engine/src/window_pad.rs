//! A seat's controller in its Great Work, Gate Arch and Hearth windows: the D-pad moves a gold frame between the
//! window's buttons, A presses the one framed and the right stick scrolls.
//!
//! The game offers each seat's pad to the windows once a frame ([`offer`]); a window reads its own seat's between
//! [`begin`] and [`end`], and draws its buttons with [`button`] (or [`add`], [`picker`]). With no pad offered these are
//! plain buttons. A button is known by what it does (its `key`: a Work, a drawing, a person), never by its place in the
//! list, and by what the press would cost or name (its `terms`).
//!
//! **What a press may do.** A acts on one button only: the one framed, seen whole, able to act and on the same terms,
//! in the frame before the press and in the frame of it. So:
//!
//! * nothing is framed until the D-pad is used, and the press that opened the window presses nothing in it;
//! * a button that went from the list takes the frame with it. Its place is remembered for the next D-pad press, but A
//!   does nothing until then, so a press never lands on what slid into that place;
//! * a price, a name or a choice that changed under the press voids that press;
//! * A on a framed button that is out of sight only brings it into sight.

use egui::{Context, Id, Rect, Response, Ui};
use std::hash::Hash;

/// The line above Done while a seat's pad drives the window.
pub(crate) const HINT: &str = "D-pad to choose · A to press · Right stick to scroll · B to close";

/// What a seat's pad did this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PadInput {
    /// D-pad up (-1) or down (1).
    pub step: i8,
    /// D-pad left (-1) or right (1): a picker's value, and up or down anywhere else.
    pub turn: i8,
    /// A, unless B is pressed with it.
    pub press: bool,
    /// How far the right stick moves the text down (points).
    pub scroll: f32,
    /// RB (1) or LB (-1): the next or last tab, or zoom.
    pub tab: i8,
    /// The left stick, right and up, times the seconds in this frame.
    pub pan: [f32; 2],
    /// A long list: scrolling lets go of the framed row, so the D-pad goes on from what is in sight.
    pub long_list: bool,
}

impl PadInput {
    pub(crate) fn from_gamepad(pad: &crate::gamepad::GamepadState, dt: f32) -> Self {
        Self {
            step: i8::from(pad.dpad_down) - i8::from(pad.dpad_up),
            turn: i8::from(pad.dpad_right) - i8::from(pad.dpad_left),
            press: pad.a_pressed && !pad.b_pressed,
            scroll: crate::gamepad::apply_deadzone(pad.right_y) * dt * 320.0,
            tab: i8::from(pad.rb_pressed) - i8::from(pad.lb_pressed),
            pan: [pad.left_x, pad.left_y].map(|v| crate::gamepad::apply_deadzone(v) * dt),
            long_list: false,
        }
    }

    /// For a list of hundreds of rows: left and right go ten rows, and the stick is three times as fast.
    pub(crate) fn for_long_list(self) -> Self {
        let step = if self.step == 0 { self.turn * 10 } else { self.step };
        Self { step, turn: 0, scroll: self.scroll * 3.0, long_list: true, ..self }
    }
}

/// A button as one frame drew it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    /// What it does, as its window names it.
    base: Id,
    /// The same, told apart from an earlier row with the same name.
    key: Id,
    terms: Id,
    enabled: bool,
    /// Wholly on screen.
    seen: bool,
    /// Left and right change its value.
    picker: bool,
}

impl Row {
    fn live(&self) -> bool {
        self.enabled && self.seen
    }
}

/// A window's buttons as last drawn, and the one framed.
#[derive(Clone, Debug, Default)]
struct Focus {
    rows: Vec<Row>,
    at: Option<Id>,
    /// Where the framed button is, or was when it went from the list.
    place: Option<usize>,
    /// Bring the framed button into sight in the next frame.
    reveal: bool,
}

/// A window's frame under way.
#[derive(Clone, Debug, Default)]
struct Frame {
    shown: Vec<Row>,
    rows: Vec<Row>,
    at: Option<Id>,
    place: Option<usize>,
    reveal: bool,
    /// The button A was pressed on, as it was shown.
    press: Option<Row>,
    turn: i8,
    scroll: f32,
    tab: i8,
    pan: [f32; 2],
}

/// What a button learns as it is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Drawn {
    framed: bool,
    pressed: bool,
    turn: i8,
    reveal: bool,
}

/// The button a step of `by` goes to.
fn stepped(rows: &[Row], at: Option<usize>, place: Option<usize>, by: i8) -> Option<usize> {
    let last = rows.len().checked_sub(1)?;
    Some(match (at, place) {
        (Some(i), _) => i.saturating_add_signed(isize::from(by)).min(last),
        // The framed button went: what took its place going down, the one before it going up.
        (None, Some(i)) => if by > 0 { i.min(last) } else { i.saturating_sub(1).min(last) },
        (None, None) if by < 0 => last,
        // The first button in sight. Done, the last, always is: it alone in sight says nothing.
        (None, None) => rows.iter().position(|r| r.seen).filter(|&i| i < last).unwrap_or(0),
    })
}

impl Focus {
    /// Read `input` against the window as it was last shown.
    fn begin(mut self, input: PadInput) -> Frame {
        if input.long_list && input.scroll != 0.0 {
            (self.at, self.place) = (None, None);
        }
        let at = self.at.and_then(|key| self.rows.iter().position(|r| r.key == key));
        let on = at.map(|i| self.rows[i]);
        let picker = on.is_some_and(|r| r.picker);
        let by = if input.step != 0 || picker { input.step } else { input.turn };
        let mut frame = Frame { at: self.at, place: self.place, reveal: self.reveal, scroll: input.scroll, tab: input.tab, pan: input.pan, ..Frame::default() };
        if by != 0 {
            // A press in the frame of a move is for neither button.
            if let Some(to) = stepped(&self.rows, at, self.place, by) {
                (frame.at, frame.place, frame.reveal) = (Some(self.rows[to].key), Some(to), true);
            }
        } else if let Some(row) = on {
            frame.press = (input.press && row.live()).then_some(row);
            frame.turn = if row.live() { input.turn } else { 0 };
            frame.reveal |= input.press && !row.seen;
        }
        frame.shown = self.rows;
        frame
    }
}

impl Frame {
    fn row(&mut self, base: Id, terms: Id, enabled: bool, seen: bool, picker: bool) -> Drawn {
        let twins = self.rows.iter().filter(|r| r.base == base).count();
        let key = if twins == 0 { base } else { base.with(twins) };
        let row = Row { base, key, terms, enabled, seen, picker };
        self.rows.push(row);
        let framed = self.at == Some(key);
        Drawn {
            framed,
            pressed: row.live() && self.press.is_some_and(|p| p.key == key && p.terms == terms),
            turn: if framed && row.live() { self.turn } else { 0 },
            reveal: framed && self.reveal && !seen,
        }
    }

    fn end(self) -> Focus {
        let at = self.at.and_then(|key| self.rows.iter().position(|r| r.key == key));
        let moved = !self.shown.iter().map(|r| r.key).eq(self.rows.iter().map(|r| r.key));
        Focus {
            at: at.and(self.at),
            place: at.or(self.place),
            // Other rows pushed it out of sight. The stick may take it there: the person is reading.
            reveal: moved && self.scroll == 0.0 && at.is_some_and(|i| !self.rows[i].seen),
            rows: self.rows,
        }
    }
}

#[derive(Clone, Copy)]
struct Offer {
    pass: u64,
    subject: Id,
    input: PadInput,
}

/// A window's focus between frames.
#[derive(Clone)]
struct Kept {
    pass: u64,
    subject: Id,
    focus: Focus,
}

/// The window being drawn with a pad.
#[derive(Clone)]
struct Now {
    subject: Id,
    frame: Frame,
}

fn offer_id(seat: usize) -> Id {
    Id::new(("window-pad-offer", seat))
}

fn kept_id(seat: usize) -> Id {
    Id::new(("window-pad", seat))
}

fn now_id() -> Id {
    Id::new("window-pad-now")
}

/// Offer `seat`'s pad to its open window for this pass. `subject` names the window and this opening of it: another one
/// starts with nothing framed.
pub(crate) fn offer(ctx: &Context, seat: usize, subject: Id, input: PadInput) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(offer_id(seat), Offer { pass, subject, input }));
}

/// Start drawing `seat`'s window. Returns the hint to show above Done: empty when no pad was offered.
pub(crate) fn begin(ctx: &Context, seat: usize) -> &'static str {
    let pass = ctx.cumulative_pass_nr();
    let again = ctx.current_pass_index() != 0;
    ctx.data_mut(|d| {
        let offer = d.get_temp::<Offer>(offer_id(seat)).filter(|o| o.pass == pass);
        let now = offer.map(|o| {
            let kept = d.get_temp::<Kept>(kept_id(seat)).filter(|k| k.subject == o.subject && k.pass + 1 == pass);
            // A frame laid out twice is one press.
            let input = if again { PadInput::default() } else { o.input };
            Now { subject: o.subject, frame: kept.map(|k| k.focus).unwrap_or_default().begin(input) }
        });
        let hint = if now.is_some() { HINT } else { "" };
        d.insert_temp(now_id(), now);
        hint
    })
}

/// `seat`'s window is drawn.
pub(crate) fn end(ctx: &Context, seat: usize) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        if let Some(now) = d.get_temp_mut_or_default::<Option<Now>>(now_id()).take() {
            d.insert_temp(kept_id(seat), Kept { pass, subject: now.subject, focus: now.frame.end() });
        }
    });
}

/// Is this window being drawn for a seat with a pad?
pub(crate) fn driving(ui: &Ui) -> bool {
    ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Option<Now>>(now_id()).is_some())
}

/// Inside the window's scroll area: move it with the right stick.
pub(crate) fn scroll(ui: &Ui) {
    let by = ui.ctx().data_mut(|d| d.get_temp_mut_or_default::<Option<Now>>(now_id()).as_ref().map_or(0.0, |n| n.frame.scroll));
    if by != 0.0 {
        ui.scroll_with_delta_animation(egui::vec2(0.0, by), egui::style::ScrollAnimation::none());
    }
}

/// RB (1) or LB (-1) pressed in the window being drawn.
pub(crate) fn tab(ctx: &Context) -> i8 {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Option<Now>>(now_id()).as_ref().map_or(0, |n| n.frame.tab))
}

/// The left stick in the window being drawn: right and up, times the seconds in this frame.
pub(crate) fn pan(ctx: &Context) -> [f32; 2] {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Option<Now>>(now_id()).as_ref().map_or([0.0; 2], |n| n.frame.pan))
}

/// A row to read at `rect`, with nothing to press: the D-pad goes through these to move down the list.
pub(crate) fn row(ui: &Ui, key: impl Hash, rect: Rect) {
    mark(ui, rect, key, (), true, false);
}

/// Is `rect` on screen, or as much of it as its clip could ever show?
fn seen(ui: &Ui, rect: Rect) -> bool {
    let clip = ui.clip_rect();
    let shown = rect.intersect(clip);
    ui.is_visible()
        && !ui.is_sizing_pass()
        && shown.width() >= rect.width().min(clip.width()) - 1.0
        && shown.height() >= rect.height().min(clip.height()) - 1.0
}

fn mark(ui: &Ui, rect: Rect, key: impl Hash, terms: impl Hash, enabled: bool, picker: bool) -> Drawn {
    let (base, terms, seen) = (Id::new(key), Id::new(terms), seen(ui, rect));
    let drawn = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<Option<Now>>(now_id()).as_mut().map(|n| n.frame.row(base, terms, enabled, seen, picker))
    });
    let drawn = drawn.unwrap_or_default();
    if drawn.framed {
        let gold = egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(235, 194, 111));
        ui.painter().rect_stroke(rect, 4.0, gold, egui::StrokeKind::Inside);
    }
    if drawn.reveal {
        ui.scroll_to_rect_animation(rect, Some(egui::Align::Center), egui::style::ScrollAnimation::none());
    }
    drawn
}

/// Draw `widget` as the button that does `key` on `terms`: its response, and whether the pointer or the pad pressed it.
pub(crate) fn add(ui: &mut Ui, key: impl Hash, terms: impl Hash, enabled: bool, widget: egui::Button<'_>) -> (Response, bool) {
    let response = ui.add_enabled(enabled, widget);
    let pressed = mark(ui, response.rect, key, terms, response.enabled(), false).pressed;
    let pressed = pressed || response.clicked();
    (response, pressed)
}

/// [`add`], when only the press matters.
pub(crate) fn button(ui: &mut Ui, key: impl Hash, terms: impl Hash, enabled: bool, widget: egui::Button<'_>) -> bool {
    add(ui, key, terms, enabled, widget).1
}

/// The picker drawn as `response` chooses one of `count`: left and right go through them, and A to the next.
pub(crate) fn picker(ui: &Ui, key: impl Hash, response: &Response, index: &mut usize, count: usize) {
    let drawn = mark(ui, response.rect, key, *index, response.enabled(), true);
    let by = if drawn.pressed { 1 } else { isize::from(drawn.turn) };
    if by != 0 && count > 0 {
        *index = (*index + count).saturating_add_signed(by) % count;
    }
}

#[cfg(test)]
#[path = "window_pad_tests.rs"]
mod tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "window_pad_window_tests.rs"]
mod window_tests;
