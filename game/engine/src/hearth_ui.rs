//! Tier 3 S1 — the Hearth window (spec §11.4).
//!
//! Using a Hearth that a standing Place names opens a window about that place: its stage, the
//! five materials each as Short, Turning (one of four steps in words, never a bar or a number)
//! or Plentiful, "This place has gone quiet." only when the body says so (§4.6), what the place
//! is short of (§4.7) and the roll of its people (§7.4). Below the roll, the present guests (§7.3),
//! each with a Welcome button for a member (S2): a button, never a key or a bindable action. A
//! press is reported as [`HearthUiOutcome::Welcome`] and the caller sends it (a joined seat's
//! request) or runs it (a local seat's call); a pressed button shows as waiting until the answer,
//! and a refusal shows its one note under the list ([`WelcomeView`]).
//!
//! Pure render: it changes nothing. The body is `places::standing::view_body`'s, built by the
//! authority and sent for a joiner (packet 82) and built in place for a local seat, so the
//! window cannot tell which it was given. Opening runs through the existing `Action::Use`, and
//! the gesture hint uses the current Use binding or the touch Place button.

use crate::hearth_wire::{GuestToken, HearthViewBody, MAX_GUESTS, STATE_PLENTIFUL, STATE_TURNING};
use crate::keybindings::{Action, Bindings};
use crate::places::hearth::{TOAST_BELONGS, TOAST_GUEST, TOAST_NOT_YET, TOAST_NO_SUCH_GUEST};

/// What the player did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HearthUiOutcome {
    InProgress,
    Closed,
    /// A member pressed Welcome beside the guest this token names (T §7.3).
    Welcome(GuestToken),
}

/// What the window shows beside the body. Of a Welcome: the guests whose button was pressed and have
/// no answer yet (each reads as waiting and cannot be pressed again; the others still can), and whether
/// the authority refused one (the one note, [`NO_SUCH_GUEST_NOTE`]). And the one thing the body does not
/// carry: whether a Great Work could be begun here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WelcomeView {
    pub waiting: Vec<GuestToken>,
    pub refused: bool,
    /// Guests whose Welcome the authority accepted: not listed (name and button) until the next
    /// body, which no longer lists them, arrives. A guest stays in the last body for up to 20 ticks;
    /// without this a second press in that gap would be refused with a note.
    pub hidden: Vec<GuestToken>,
    /// This Town could begin a Great Work now (`hearth_game::could_begin_a_work`): [`GREAT_WORK_LINE`] is drawn.
    pub great_work: bool,
}

impl WelcomeView {
    /// Is this guest's button waiting for its answer?
    pub fn is_waiting(&self, token: GuestToken) -> bool {
        self.waiting.contains(&token)
    }

    /// Is this guest hidden until the next body?
    pub fn is_hidden(&self, token: GuestToken) -> bool {
        self.hidden.contains(&token)
    }
}

/// Per seat: the Welcome state the window is drawn with, kept by the game (`GameState`). Each guest
/// has its own wait and its own hiding, so a second press while the first is in flight changes
/// nothing about the first (at most [`MAX_GUESTS`] of each, the guest cap). A press that is not
/// answered within [`WELCOME_WAIT`] stops waiting, so a lost answer never leaves a button dead.
#[derive(Clone, Debug, Default)]
pub struct WelcomeState {
    pub waiting: Vec<(GuestToken, web_time::Instant)>,
    pub refused_at: Option<web_time::Instant>,
    /// The guests an accepted Welcome has just made of the place, each hidden from the list until
    /// the next body stops listing it (or [`WELCOME_WAIT`] passes, so a lost body never hides a
    /// guest for good).
    pub hidden: Vec<(GuestToken, web_time::Instant)>,
}

/// How long a pressed Welcome shows as waiting before the button works again.
pub const WELCOME_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
/// How long the refusal note stays under the list.
pub const WELCOME_NOTE_FOR: std::time::Duration = std::time::Duration::from_secs(4);

/// Put `token` last in a per-guest list, replacing its earlier entry, and keep the list within the
/// guest cap (the oldest entry goes first).
fn put(list: &mut Vec<(GuestToken, web_time::Instant)>, token: GuestToken, now: web_time::Instant) {
    list.retain(|(t, _)| *t != token);
    list.push((token, now));
    if list.len() > MAX_GUESTS {
        list.remove(0);
    }
}

impl WelcomeState {
    /// Is a press for `token` still waiting for its answer?
    pub fn is_waiting(&self, token: GuestToken) -> bool {
        self.waiting.iter().any(|(t, _)| *t == token)
    }

    /// The Welcome for `token` was sent: its button waits (and no other guest's does).
    pub fn begin_wait(&mut self, token: GuestToken, now: web_time::Instant) {
        put(&mut self.waiting, token, now);
    }

    /// The authority answered the Welcome for `token`. Only that guest's button stops waiting. An
    /// accepted one hides only that guest until the next body; a refused one leaves the guest listed
    /// and shows the one note.
    pub fn on_outcome(&mut self, token: GuestToken, accepted: bool, now: web_time::Instant) {
        self.waiting.retain(|(t, _)| *t != token);
        if accepted {
            put(&mut self.hidden, token, now);
        } else {
            self.refused_at = Some(now);
        }
    }

    /// The view for this frame at `now`; spent waits and notes are dropped. `body` is what is shown:
    /// a wait or a hiding ends too when its guest is no longer listed (the next body arrived).
    pub fn view(&mut self, body: &HearthViewBody, now: web_time::Instant) -> WelcomeView {
        let rows = body.guest_rows();
        let live = |(token, at): &(GuestToken, web_time::Instant)| {
            now.saturating_duration_since(*at) < WELCOME_WAIT && rows.iter().any(|(t, _)| t == token)
        };
        self.waiting.retain(live);
        self.hidden.retain(live);
        if self.refused_at.is_some_and(|at| now.saturating_duration_since(at) >= WELCOME_NOTE_FOR) {
            self.refused_at = None;
        }
        WelcomeView {
            waiting: self.waiting.iter().map(|(t, _)| *t).collect(),
            refused: self.refused_at.is_some(),
            hidden: self.hidden.iter().map(|(t, _)| *t).collect(),
            great_work: false,
        }
    }
}

/// A pause in the tide, distinct from missing capacity and from a quiet place.
fn waiting_words(body: &HearthViewBody) -> Option<&'static str> {
    if !body.waiting_for_time || !body.alive || body.asks != [0; 3] {
        return None;
    }
    let first = body.materials.iter().position(|&(state, _)| state != STATE_PLENTIFUL)?;
    Some(match first {
        0 => "The fields are doing enough. Give this place time as you play.",
        1 => "The sawmills are doing enough. Give this place time as you play.",
        2 => "The stone mills are doing enough. Give this place time as you play.",
        3 => "The bloomeries are doing enough. Give this place time as you play.",
        _ => "The gas works are doing enough. Give this place time as you play.",
    })
}

/// The window's title for a place at `stage` (0 Wild to 4 Town).
pub fn title(stage: u8) -> String {
    format!("Hearth: {}", stage_name(stage))
}

/// A stage in words.
pub const fn stage_name(stage: u8) -> &'static str {
    match stage {
        0 => "Wild",
        1 => "Camp",
        2 => "Hamlet",
        3 => "Village",
        _ => "Town",
    }
}

/// The five materials, in the body's order.
pub const MATERIAL_NAMES: [&str; 5] = ["Food", "Wood", "Stone", "Iron", "Air"];

fn free_material_words(free: u8) -> Option<String> {
    use crate::places::boons::{Material, MaterialSet};
    let names: Vec<_> = [(Material::Wood, "Wood"), (Material::Stone, "Stone"), (Material::Iron, "Iron")]
        .into_iter()
        .filter_map(|(class, name)| MaterialSet(free).contains(class).then_some(name))
        .collect();
    (!names.is_empty()).then(|| format!("Free to place here: {}", names.join(", ")))
}

/// A Turning material's step in words (T §11.4); never a bar or a number.
pub const fn step_words(step: u8) -> &'static str {
    match step {
        0 => "just begun",
        1 => "under way",
        2 => "well on",
        _ => "nearly there",
    }
}

/// A material's state as the window says it.
pub fn material_words(state: u8, step: u8) -> &'static str {
    match state {
        STATE_PLENTIFUL => "Plentiful",
        STATE_TURNING => step_words(step),
        _ => "Short",
    }
}

/// What a numbered ask is shown as (T §4.7); an id with no row shows nothing.
pub const fn ask_words(id: u8) -> Option<&'static str> {
    Some(match id {
        1 => "Somewhere green",
        2 => "Open ground",
        3 => "Fill the shelf",
        4 => "More kinds of crop",
        5 => "A kitchen",
        6 => "Animals",
        7 => "A feast",
        8 => "A working sawmill",
        9 => "A grove for the mill",
        10 => "A working stone mill",
        11 => "A working bloomery",
        12 => "Working gas works",
        _ => return None,
    })
}

pub const QUIET_LINE: &str = "This place has gone quiet.";

/// One way to respond to the current ask. The Hearth knows the type of
/// need, but cannot identify a particular broken machine or private chest.
fn ask_help(id: u8) -> Option<&'static str> {
    Some(match id {
        1 => "Try a patch of crops or let saplings grow in open soil. Life returns gradually while someone is here.",
        2 => "A Commons Stone opens a patch where anyone can build. Choose the ground together.",
        3 => "Stock at least half the slots of a Commons Shelf with things a visitor can use.",
        4 => "Break tall grass for wheat seeds, corn seeds, carrots and potatoes. Plant at least 16 of each kind you grow.",
        5 => "Place a furnace, oven or campfire within eight blocks of a chest containing food.",
        6 => "Bring pairs of cows, sheep, pigs or chickens inside the place.",
        7 => "Take a stack of at least four of the same food to a Feast Table.",
        8 => "A powered Sawmill needs a grown tree within six blocks and room for the whole tree below.",
        9 => "Try another kind of tree. Grow four of that kind within six blocks of the Sawmill. Saplings count too.",
        10 => "A Stone Mill needs power, natural stone or deepslate beneath it and a chest above.",
        11 => "Power a Bloomery near a Stone Mill. Put fuel in a chest above and leave room for ingots below.",
        12 => "Power the Gas Works and keep fuel in a chest directly above.",
        _ => return None,
    })
}
pub const RAID_CALLED_OFF: &str = "The raiders turned back.";
pub const DEATH_KEPT: &str = "You kept everything you carried.";
pub const SHORT_OF_HEADING: &str = "This place is short of";
pub const ROLL_HEADING: &str = "People of this place";
pub const OTHERS_LINE: &str = "and others";
pub const GUESTS_HEADING: &str = "Guests here";
/// The Welcome button's text, and its text while an answer is awaited.
pub const WELCOME_BUTTON: &str = "Welcome";
pub const WELCOME_WAITING: &str = "Welcoming...";
/// What a Welcome does, once above the guests a member may welcome. It says nothing of how near anyone is.
pub const WELCOME_HELP: &str = "Welcome a guest to make it easier for them to become one of your people. They still help out here first.";
/// The line of a Town that could begin a Great Work (`WelcomeView::great_work`).
pub const GREAT_WORK_LINE: &str = "The people of this Town could raise a Great Work. It begins with a Cornerstone on open ground.";
/// The one note a refused Welcome shows in the window (T §7.3).
pub const NO_SUCH_GUEST_NOTE: &str = TOAST_NO_SUCH_GUEST;

/// Does this Use press open the Hearth window? Only a press that reached play (the cursor is
/// captured, so no chat line, text field or panel holds the keyboard or pointer) and no modal
/// being up, on a Hearth that a standing Place names. Which key or button the press was is the
/// binding table's business (`keybindings::Bindings`, `InputState`): Use is Use whatever it is
/// bound to, and this asks nothing of the binding itself.
pub const fn use_opens_hearth(use_pressed: bool, cursor_captured: bool, modal_open: bool, a_standing_place_names_it: bool) -> bool {
    use_pressed && cursor_captured && !modal_open && a_standing_place_names_it
}

/// Does anything hold seat's input, so a Use press must not open a Hearth? The seat's own modal
/// panels (`seat_modal_open`), EVERY per-seat dialog (`PlayerSlot::hud_dialog_open`: a bounty board,
/// a tip jar, a repair bench, a pack, a shared container, a market hub, ...), and `global_focus`:
/// for the keyboard seat, chat, the map, a text field or any other window that wants the input.
/// A controller seat's intent always reports its cursor as captured, so the cursor flag alone
/// never stops it: this does.
pub fn seat_holds_focus(slot: &crate::player_slot::PlayerSlot, seat_modal_open: bool, global_focus: bool) -> bool {
    seat_modal_open || slot.hud_dialog_open() || global_focus
}

/// Where seat's Hearth window goes, in egui points: its centre (a little above the middle of the
/// seat's viewport) and the rectangle it is kept inside. `viewport` is in physical pixels, as the
/// game passes it; split-screen seats get their own halves, so two windows never share a place.
pub fn window_placement(viewport: &crate::screen::ViewportRect, pixels_per_point: f32) -> (egui::Pos2, egui::Rect) {
    // The real conversion: egui's zoom may take points below one per pixel, and a `max(1.0)` would
    // put a right-hand seat's window in the left seat. Only a zero or invalid value is replaced.
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 { pixels_per_point } else { 1.0 };
    let bounds = egui::Rect::from_min_size(
        egui::pos2(viewport.x as f32 / ppp, viewport.y as f32 / ppp),
        egui::vec2(viewport.width as f32 / ppp, viewport.height as f32 / ppp),
    );
    (bounds.center() + egui::vec2(0.0, -40.0), bounds)
}

/// Room the window's frame takes round its content, left and right together (points).
const WINDOW_MARGIN_W: f32 = 24.0;
/// A little to spare on the chrome's height (points), for rounding in egui's own layout.
const CHROME_SLACK: f32 = 4.0;
/// The gaps the window code adds itself between the body, the hint and Done (points).
const HINT_GAPS: f32 = 8.0 + 4.0;
/// The size the hint is drawn at (points).
const HINT_SIZE: f32 = 12.0;
/// The shortest the scrolling body may be (points): the body shrinks to the height left after
/// the chrome, down to this, so the hint and Done are always laid out inside the seat. egui's own
/// default floor of 64 points is what pushed them out of a short seat.
const MIN_SCROLL_H: f32 = 16.0;

/// Room the title bar, window frame, hint line, Done button and the gaps between them take above
/// and below the scrolling body (points), worked out from the style `ctx` draws with: the title
/// bar is as tall as the heading or a control (`interact_size.y`, 44 on a phone), Done as tall as
/// its text and padding or a control, and `item_spacing.y` falls between the five things in the
/// column. The hint is measured wrapped at `content_w`, as it is drawn: in a narrow seat it takes
/// more than one line. The Android style's thumb-sized controls make this far more than egui's
/// default.
fn chrome_height(ctx: &egui::Context, content_w: f32, hint_text: &str) -> f32 {
    let style = ctx.global_style();
    let (heading, hint, body) = ctx.fonts_mut(|f| {
        let hint = f
            .layout(hint_text.to_owned(), egui::FontId::proportional(HINT_SIZE), egui::Color32::WHITE, content_w)
            .size()
            .y;
        let mut height = |text: egui::RichText| text.font_height(f, &style);
        (
            height(egui::RichText::new("Hearth").text_style(egui::TextStyle::Heading)),
            hint,
            height(egui::RichText::new("Done").text_style(egui::TextStyle::Button)),
        )
    });
    let spacing = &style.spacing;
    let frame = egui::Frame::window(&style);
    let title_bar = heading.max(spacing.interact_size.y) + frame.inner_margin.sum().y + frame.stroke.width;
    let done = (body + 2.0 * spacing.button_padding.y).max(spacing.interact_size.y);
    // Two item gaps fall in the column (measured against egui's layout, in both styles), and the
    // two spaces the window code adds itself.
    let gaps = 2.0 * spacing.item_spacing.y + HINT_GAPS;
    frame.total_margin().sum().y + title_bar + gaps + hint + done + CHROME_SLACK
}

/// The widest the content may be and the tallest the scrolling body may be inside `bounds`, the
/// seat's viewport in points: what is left after the window's own frame, title, hint and button
/// (measured by [`chrome_height`] at that width).
pub(crate) fn content_limits(ctx: &egui::Context, bounds: &egui::Rect, hint_text: &str) -> (f32, f32) {
    // Keep the full scroll width within a comfortable reading measure on
    // larger displays. Measure the footer at the same width as the body.
    let content_w = (bounds.width() - WINDOW_MARGIN_W).clamp(1.0, 480.0);
    (content_w, (bounds.height() - chrome_height(ctx, content_w, hint_text)).max(MIN_SCROLL_H))
}

/// A touchscreen has a Place button. A keyboard or mouse can rebind Use.
pub fn use_hint(bindings: &Bindings) -> String {
    use_hint_for(bindings, crate::touch_input::is_touch_device())
}

fn use_hint_for(bindings: &Bindings, touch: bool) -> String {
    if touch {
        "Aim at the Hearth and tap Place to reopen it.".into()
    } else {
        format!("Open this again with {} on the Hearth.", bindings.hint(Action::Use))
    }
}

/// The line a refused Hearth break shows a joined client (T §3.1): the client picks it from what
/// it knows of the place, its stage and `you_are_member`, from the open view or the last one it
/// was shown for that place. A place of Hamlet or above says it belongs to the place now; a
/// member of a young place is told to wait; anyone else, and a client that knows nothing, is
/// told only people of the place can change that.
pub fn break_refused_line(known: Option<crate::hearth_wire::Known>) -> &'static str {
    match known {
        Some(k) if k.stage >= 2 => TOAST_BELONGS,
        Some(k) if k.you_are_member => TOAST_NOT_YET,
        _ => TOAST_GUEST,
    }
}

/// Draw the window for `body`. `Closed` on Done or the window's close button.
///
/// The smallest supported seat is 320 x 180 points (a four-seat split of 1280 x 720 pixels at two
/// pixels per point). Below egui's own minimum window width (about 96 points) the window cannot
/// shrink further, so a seat narrower than that is clamped to egui's minimum: that is accepted.
pub fn draw_hearth_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    body: &HearthViewBody,
    bindings: &Bindings,
    welcome: &WelcomeView,
) -> HearthUiOutcome {
    draw_hearth_ui_measured(ctx, viewport, player_index, body, bindings, welcome).0
}

/// [`draw_hearth_ui`], and where the Done button and each Welcome button were laid out (points), for
/// the layout and click tests.
fn draw_hearth_ui_measured(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    body: &HearthViewBody,
    bindings: &Bindings,
    welcome: &WelcomeView,
) -> (HearthUiOutcome, Option<egui::Rect>, Vec<(GuestToken, egui::Rect)>) {
    let mut done_rect = None;
    let mut welcome_rects = Vec::new();
    let (centre, bounds) = window_placement(viewport, ctx.pixels_per_point());
    let pad = crate::window_pad::begin(ctx, player_index);
    let mut hint = use_hint(bindings);
    if !pad.is_empty() {
        hint = format!("{hint}\n{pad}");
    }
    let (content_w, scroll_h) = content_limits(ctx, &bounds, &hint);
    let mut outcome = HearthUiOutcome::InProgress;
    let mut window_open = true;

    egui::Window::new(title(body.stage))
        .id(egui::Id::new(("hearth_window", player_index)))
        .open(&mut window_open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(centre)
        .constrain_to(bounds)
        .max_width(content_w + WINDOW_MARGIN_W)
        .max_height(bounds.height())
        .show(ctx, |ui| {
            ui.set_min_width(300.0_f32.min(content_w));
            ui.set_max_width(content_w);
            // The body scrolls within the seat's height; the hint and Done stay below it, so a
            // long roll never pushes the way out of the seat's viewport.
            egui::ScrollArea::vertical()
                .max_height(scroll_h)
                // Its full height at once, as `works_ui::work_window`: a long roll must not slide under a press.
                .min_scrolled_height(scroll_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
            crate::window_pad::scroll(ui);
            if body.quiet_line {
                ui.label(egui::RichText::new(QUIET_LINE).italics());
                ui.label("The benefits of plenty pause until life returns.");
                ui.add_space(4.0);
            }
            egui::Grid::new(("hearth_materials", player_index)).num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
                for (name, &(state, step)) in MATERIAL_NAMES.iter().zip(body.materials.iter()) {
                    ui.label(*name);
                    ui.label(material_words(state, step));
                    ui.end_row();
                }
            });

            if let Some(words) = free_material_words(body.free) {
                ui.label(words);
            }

            if body.irrigated {
                ui.label("A neighbour’s Aqueduct waters this place. It needs less Food to thrive while someone is here.");
            }
            if body.stocked {
                ui.label("A machine has enough in store. It still counts while it rests.");
            }
            if let Some(words) = waiting_words(body) {
                ui.label(words);
            }

            let asks: Vec<_> = body.asks.iter().filter_map(|&id| Some((id, ask_words(id)?))).collect();
            if !asks.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(SHORT_OF_HEADING).strong());
                for (id, ask) in asks {
                    ui.label(ask);
                    if let Some(hint) = ask_help(id) {
                        ui.small(hint);
                    }
                }
            }

            if welcome.great_work {
                ui.add_space(8.0);
                ui.label(GREAT_WORK_LINE);
            }

            ui.add_space(8.0);
            ui.label(egui::RichText::new(ROLL_HEADING).strong());
            for name in body.member_names() {
                ui.label(name);
            }
            if body.more_members {
                ui.label(egui::RichText::new(OTHERS_LINE).weak());
            }

            // Each present guest, with a Welcome button for a member (`body.may_welcome`). The
            // press is the caller's to send; the button waits for its answer.
            let guests: Vec<_> = body.guest_rows().into_iter().filter(|(t, _)| !welcome.is_hidden(*t)).collect();
            if !guests.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(GUESTS_HEADING).strong());
                if body.may_welcome {
                    ui.small(WELCOME_HELP);
                }
                for (token, name) in guests {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(&name);
                        if body.may_welcome {
                            let waiting = welcome.is_waiting(token);
                            let label = if waiting { WELCOME_WAITING } else { WELCOME_BUTTON };
                            let (button, pressed) =
                                crate::window_pad::add(ui, ("welcome", token), &name, !waiting, egui::Button::new(label));
                            welcome_rects.push((token, button.rect));
                            if pressed {
                                outcome = HearthUiOutcome::Welcome(token);
                            }
                        }
                    });
                }
            }
            if welcome.refused {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(NO_SUCH_GUEST_NOTE).italics());
            }

            });

            ui.add_space(8.0);
            ui.label(egui::RichText::new(&hint).size(HINT_SIZE).italics().weak());
            ui.add_space(4.0);
            let (done, pressed) = crate::window_pad::add(ui, "done", (), true, egui::Button::new("Done"));
            done_rect = Some(done.rect);
            if pressed {
                outcome = HearthUiOutcome::Closed;
            }
        });
    crate::window_pad::end(ctx, player_index);

    if !window_open {
        return (HearthUiOutcome::Closed, done_rect, welcome_rects);
    }
    (outcome, done_rect, welcome_rects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_wire::BoundedList;
    use crate::hearth_wire::{Known, Name, STATE_SHORT};

    fn body(stage: u8) -> HearthViewBody {
        HearthViewBody {
            stage,
            alive: true,
            quiet_line: true,
            materials: [(STATE_PLENTIFUL, 0), (STATE_TURNING, 3), (STATE_SHORT, 0), (STATE_SHORT, 0), (STATE_SHORT, 0)],
            asks: [4, 5, 0],
            free: 0,
            members: BoundedList::new(vec![Name::new("Ada").unwrap()]).unwrap(),
            more_members: true,
            guests: BoundedList::new(vec![]).unwrap(),
            you_are_member: true,
            may_welcome: false,
            stocked: false,
            waiting_for_time: false,
            irrigated: false,
        }
    }

    #[test]
    fn every_recognised_need_has_a_practical_example() {
        for id in 0..=u8::MAX {
            assert_eq!(ask_help(id).is_some(), ask_words(id).is_some(), "{id}");
        }
        assert!(ask_help(1).unwrap().contains("saplings"));
        assert!(ask_help(2).unwrap().contains("anyone can build"));
        assert!(ask_help(3).unwrap().contains("half the slots"));
        assert!(ask_help(9).unwrap().contains("Saplings count"));
        let bindings = Bindings::defaults();
        assert!(use_hint_for(&bindings, true).contains("tap Place"));
        assert!(use_hint_for(&bindings, false).contains(&bindings.hint(Action::Use)));
    }

    #[test]
    fn a_touch_player_can_reach_the_last_recovery_idea_then_leave() {
        use crate::egui_integration::{configure_style_for, touch_events};
        let mut b = body(3);
        b.alive = false;
        b.asks = [1, 2, 3];
        let bindings = Bindings::defaults();
        for (width, height, scale) in [
            (2297, 1029, 3.0),
            (2268, 1017, 2.625),
            (1536, 1104, 2.0),
            (960, 1950, 3.0),
        ] {
            let seat = crate::screen::ViewportRect::full(width, height);
            let (_, bounds) = window_placement(&seat, scale);
            let ctx = egui::Context::default();
            configure_style_for(&ctx, true);
            ctx.set_pixels_per_point(scale);
            let frame = |events| {
                let raw = egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() };
                let mut outcome = HearthUiOutcome::InProgress;
                let mut done = None;
                let out = ctx.run_ui(raw, |ui| {
                    (outcome, done, _) = draw_hearth_ui_measured(
                        ui.ctx(), &seat, 0, &b, &bindings, &WelcomeView::default(),
                    );
                });
                let mut clip = None;
                let mut read = false;
                for s in &out.shapes {
                    if let egui::Shape::Text(t) = &s.shape {
                        if t.galley.text() == QUIET_LINE {
                            clip = Some(s.clip_rect);
                        }
                        if t.galley.text() == ask_help(3).unwrap() {
                            let line = t.galley.rect.translate(t.pos.to_vec2());
                            read |= !t.galley.elided && s.clip_rect.expand(1.0).contains_rect(line);
                        }
                    }
                }
                (outcome, done, clip, read)
            };
            for events in touch_events::tap(egui::pos2(1.0, 1.0)) {
                let _ = frame(events);
            }
            for _ in 0..6 {
                let _ = frame(vec![]);
            }
            let (_, done, clip, mut read) = frame(vec![]);
            let done = done.unwrap();
            let clip = clip.expect("the quiet notice is in view");
            assert!(bounds.contains_rect(done), "{bounds:?}, Done {done:?}");
            let dy = egui::vec2(0.0, clip.height() * 0.23);
            for _ in 0..12 {
                if read {
                    break;
                }
                for events in touch_events::drag(clip.center() + dy, clip.center() - dy, 14) {
                    let (action, _, _, shown) = frame(events);
                    assert_eq!(action, HearthUiOutcome::InProgress);
                    read |= shown;
                }
            }
            assert!(read, "the shelf suggestion is unreachable on {bounds:?}");
            assert_eq!(frame(vec![]).1, Some(done));
            let closed = touch_events::tap(done.center()).into_iter().any(|events| {
                frame(events).0 == HearthUiOutcome::Closed
            });
            assert!(closed, "{bounds:?}");
        }
    }

    #[test]
    fn a_wait_is_explained_in_words_only_for_the_next_material() {
        let mut view = body(0);
        view.materials = [(STATE_SHORT, 0); 5];
        view.asks = [0; 3];
        assert_eq!(waiting_words(&view), None);
        view.waiting_for_time = true;
        for (i, noun) in ["fields", "sawmills", "stone mills", "bloomeries", "gas works"].into_iter().enumerate() {
            let line = waiting_words(&view).unwrap();
            assert!(line.contains(noun) && !line.chars().any(|c| c.is_numeric()));
            view.materials[i] = (STATE_PLENTIFUL, 0);
        }
        assert_eq!(waiting_words(&view), None);
        view.materials[0] = (STATE_SHORT, 0);
        view.asks = [4, 0, 0];
        assert_eq!(waiting_words(&view), None);
        view.asks = [0; 3];
        view.alive = false;
        assert_eq!(waiting_words(&view), None);
    }

    #[test]
    fn an_untouched_window_draws_and_asks_for_nothing() {
        let ctx = egui::Context::default();
        let bindings = Bindings::defaults();
        let mut out = HearthUiOutcome::Closed;
        let full = crate::screen::ViewportRect::full(1280, 720);
        let _ = ctx.run(egui::RawInput::default(), |ctx| out = draw_hearth_ui(ctx, &full, 0, &body(1), &bindings, &WelcomeView::default()));
        assert_eq!(out, HearthUiOutcome::InProgress);
    }

    #[test]
    fn two_split_screen_seats_get_windows_inside_their_own_viewports() {
        use crate::screen::ViewportRect;
        let (left, right) = (ViewportRect { x: 0, y: 0, width: 800, height: 720 }, ViewportRect { x: 800, y: 0, width: 800, height: 720 });
        let ((lc, lb), (rc, rb)) = (window_placement(&left, 1.0), window_placement(&right, 1.0));
        assert!(lb.contains(lc) && rb.contains(rc), "each centre is inside its own viewport");
        assert!(lb.max.x <= rb.min.x, "the viewports do not overlap");
        assert!((rc.x - lc.x - 800.0).abs() < 0.01, "the windows are a viewport apart, not on the screen's middle");
        // At 2 points per pixel the rectangle is in points, as egui draws.
        let (c2, b2) = window_placement(&right, 2.0);
        assert_eq!((b2.min.x, b2.width()), (400.0, 400.0));
        assert!(b2.contains(c2));

        // Drawn for real, each seat's window sits inside its own half.
        let ctx = egui::Context::default();
        let bindings = Bindings::defaults();
        let raw = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1600.0, 720.0))),
            ..Default::default()
        };
        for _ in 0..2 {
            let _ = ctx.run(raw(), |ctx| {
                draw_hearth_ui(ctx, &left, 0, &body(1), &bindings, &WelcomeView::default());
                draw_hearth_ui(ctx, &right, 1, &body(2), &bindings, &WelcomeView::default());
            });
        }
        let area = |i: usize| ctx.memory(|m| m.area_rect(egui::Id::new(("hearth_window", i)))).expect("the window was shown");
        assert!(lb.contains_rect(area(0)), "seat 0's window {:?} is inside {:?}", area(0), lb);
        assert!(rb.contains_rect(area(1)), "seat 1's window {:?} is inside {:?}", area(1), rb);
    }

    /// A controller seat's intent always has its cursor captured, so a Use press reached the old
    /// guard with only `seat_modal_open` to stop it, which omits the bounty board, the tip jar, the
    /// repair bench, a market hub or a dispenser. The complete per-seat dialog predicate stops it.
    #[test]
    fn a_controller_seat_with_any_panel_open_cannot_open_a_hearth() {
        use crate::player_slot::PlayerSlot;
        let cursor_captured = true; // a controller's intent says so whatever is on screen
        let opens = |slot: &PlayerSlot, seat_modal: bool, global: bool| {
            use_opens_hearth(true, cursor_captured, seat_holds_focus(slot, seat_modal, global), true)
        };
        let slot = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        assert!(opens(&slot, false, false), "nothing open: the press opens it");
        assert!(!opens(&slot, true, false), "the seat's own modal");
        assert!(!opens(&slot, false, true), "chat, a text field or another window has the focus");
        let cell = Some((1, 2, 3));
        let panels: [(&str, fn(&mut PlayerSlot, Option<(i32, i32, i32)>)); 5] = [
            ("bounty board", |s, c| s.open_bounty_board = c),
            ("tip jar", |s, c| s.open_tip_jar = c),
            ("repair bench", |s, c| s.open_repair_bench = c),
            ("market hub", |s, c| s.open_market_hub = c),
            ("dispenser", |s, c| s.open_dispenser = c),
        ];
        for (name, set) in panels {
            let mut slot = PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
            set(&mut slot, cell);
            assert!(!opens(&slot, false, false), "{name} open: the Hearth stays shut");
            set(&mut slot, None);
            assert!(opens(&slot, false, false), "{name} closed again");
        }
    }

    /// A long roll on a small seat: the window stays inside the seat's viewport and so does Done
    /// (the hint and Done are laid out below the scrolling body, which takes the height left), and
    /// its width is capped to the seat. The smallest supported seat is 320 x 180 points: the
    /// bottom-right seat of a four-seat split of 1280 x 720 pixels at two pixels per point.
    #[test]
    fn a_long_roll_on_a_small_seat_scrolls_inside_the_seat() {
        let names: Vec<_> = (0..64).map(|i| crate::hearth_wire::Name::new(&format!("Traveller {i}")).unwrap()).collect();
        let mut b = body(2);
        b.members = BoundedList::new(names).unwrap();
        let bindings = Bindings::defaults();
        // (viewport x, y, width, height in pixels; pixels per point). A quarter-screen seat narrower
        // than the old 300-point minimum, the smallest supported seat (320 x 180 points) both at the
        // origin and as the bottom-right seat, and tall full seats.
        let cases = [
            ((0u32, 0u32, 260u32, 300u32), 1.0f32),
            ((0, 0, 320, 180), 1.0),
            ((640, 360, 640, 360), 2.0),
            ((0, 0, 640, 360), 1.0),
            ((0, 0, 1280, 720), 1.0),
            // A landscape phone, 920 x 415 points.
            ((0, 0, 920, 415), 1.0),
        ];
        // Egui's default style, and the one Android applies (44-point controls, 8-point spacing).
        for (touch, ((x, y, w, h), ppp)) in [false, true].into_iter().flat_map(|t| cases.into_iter().map(move |c| (t, c))) {
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style_for(&ctx, touch);
            ctx.set_pixels_per_point(ppp);
            let seat = crate::screen::ViewportRect { x, y, width: w, height: h };
            let (_, bounds) = window_placement(&seat, ppp);
            // The screen is the whole window in points: the seat's far corner.
            let screen = egui::vec2((x + w) as f32 / ppp, (y + h) as f32 / ppp);
            let raw = || egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
                ..Default::default()
            };
            let mut done = None;
            // The window's remembered rectangle lags the layout by a frame: let it settle.
            for _ in 0..6 {
                let _ = ctx.run(raw(), |ctx| {
                    done = draw_hearth_ui_measured(ctx, &seat, 0, &b, &bindings, &WelcomeView::default()).1;
                });
            }
            let area = ctx.memory(|m| m.area_rect(egui::Id::new(("hearth_window", 0)))).expect("shown");
            let case = format!("seat {w}x{h} px at {ppp} px/pt, bounds {bounds:?}, touch style {touch}");
            assert!(bounds.contains_rect(area), "{case}: window {area:?} leaves the seat");
            let done = done.expect("Done was laid out");
            assert!(bounds.contains_rect(done), "{case}: Done {done:?} leaves the seat");
            assert!(area.contains_rect(done), "{case}: Done {done:?} is outside its window {area:?}");
        }
    }

    /// Below one pixel per point the rectangle is in points, not clamped to one: the right-hand
    /// seat's window stays in the right-hand seat.
    #[test]
    fn at_half_a_pixel_per_point_the_right_hand_window_stays_in_the_right_hand_seat() {
        use crate::screen::ViewportRect;
        let right = ViewportRect { x: 800, y: 0, width: 800, height: 720 };
        let (c, b) = window_placement(&right, 0.5);
        assert_eq!((b.min.x, b.width()), (1600.0, 1600.0), "points = pixels / 0.5");
        assert!(b.contains(c));
        // Drawn for real: egui paints points * 0.5 pixels, so the window lands in physical x 800..1600.
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(0.5);
        let bindings = Bindings::defaults();
        let raw = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(3200.0, 1440.0))),
            ..Default::default()
        };
        for _ in 0..2 {
            let _ = ctx.run(raw(), |ctx| {
                draw_hearth_ui(ctx, &right, 1, &body(1), &bindings, &WelcomeView::default());
            });
        }
        let area = ctx.memory(|m| m.area_rect(egui::Id::new(("hearth_window", 1)))).expect("shown");
        let physical_min_x = area.min.x * 0.5;
        assert!(physical_min_x >= 800.0, "window starts at physical x {physical_min_x}, inside the right seat");
        assert_eq!(window_placement(&right, 0.0).1.min.x, 800.0, "a zero scale falls back to one");
    }

    #[test]
    fn the_words_are_steps_not_numbers_and_every_ask_has_a_row() {
        assert_eq!(material_words(STATE_SHORT, 0), "Short");
        assert_eq!(material_words(STATE_PLENTIFUL, 3), "Plentiful");
        assert_eq!(free_material_words(0), None);
        assert_eq!(free_material_words(3).as_deref(), Some("Free to place here: Wood, Stone"));
        assert_eq!(free_material_words(4).as_deref(), Some("Free to place here: Iron"));
        let steps: Vec<&str> = (0..4).map(|s| material_words(STATE_TURNING, s)).collect();
        assert_eq!(steps, ["just begun", "under way", "well on", "nearly there"]);
        for id in 1..=12 {
            assert!(ask_words(id).is_some_and(|w| !w.is_empty()), "ask {id}");
        }
        assert_eq!((ask_words(0), ask_words(13)), (None, None));
        for stage in 0..=4 {
            assert!(title(stage).starts_with("Hearth: "));
        }
    }

    #[test]
    fn a_refused_break_picks_its_line_from_what_the_client_knows() {
        let known = |stage, you_are_member| Some(Known { stage, you_are_member });
        assert_eq!(break_refused_line(None), "Only people of this place can change that.", "nothing known");
        assert_eq!(break_refused_line(known(1, false)), "Only people of this place can change that.", "a guest");
        assert_eq!(break_refused_line(known(1, true)), "Not yet. New people of a place wait three days.", "a member");
        assert_eq!(break_refused_line(known(2, true)), "This hearth belongs to the place now.", "a Hamlet");
        assert_eq!(break_refused_line(known(4, false)), "This hearth belongs to the place now.", "a Town, for anyone");
    }

    fn body_with_guests(may_welcome: bool) -> HearthViewBody {
        let mut b = body(1);
        b.guests = BoundedList::new(vec![
            (GuestToken::Seat { seat: 1 }, Name::new("Bea").unwrap()),
            (GuestToken::Joiner { slot: 4, generation: 9 }, Name::new("Cal").unwrap()),
        ])
        .unwrap();
        b.you_are_member = may_welcome;
        b.may_welcome = may_welcome;
        b
    }

    /// Lays the window out, then clicks at `at` (press and release) and returns what the frame did.
    fn click_at(ctx: &egui::Context, b: &HearthViewBody, welcome: &WelcomeView, at: egui::Pos2) -> HearthUiOutcome {
        let full = crate::screen::ViewportRect::full(1280, 720);
        let bindings = Bindings::defaults();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut out = HearthUiOutcome::InProgress;
        for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            let raw = egui::RawInput { events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                let o = draw_hearth_ui(ctx, &full, 0, b, &bindings, welcome);
                if o != HearthUiOutcome::InProgress {
                    out = o;
                }
            });
        }
        out
    }

    fn welcome_buttons(b: &HearthViewBody, welcome: &WelcomeView) -> (egui::Context, Vec<(GuestToken, egui::Rect)>) {
        let ctx = egui::Context::default();
        let full = crate::screen::ViewportRect::full(1280, 720);
        let bindings = Bindings::defaults();
        let mut rects = Vec::new();
        for _ in 0..4 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| rects = draw_hearth_ui_measured(ctx, &full, 0, b, &bindings, welcome).2);
        }
        (ctx, rects)
    }

    /// Every listed guest gets a Welcome button for a member, none for anyone else, and pressing one
    /// reports the token of its own guest.
    #[test]
    fn a_member_gets_a_welcome_button_beside_each_guest_and_a_press_names_its_guest() {
        let b = body_with_guests(true);
        let (ctx, rects) = welcome_buttons(&b, &WelcomeView::default());
        assert_eq!(rects.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [GuestToken::Seat { seat: 1 }, GuestToken::Joiner { slot: 4, generation: 9 }], "one per guest, in order");
        for (token, rect) in &rects {
            assert_eq!(click_at(&ctx, &b, &WelcomeView::default(), rect.center()), HearthUiOutcome::Welcome(*token), "{token:?}");
        }
        let guest_view = body_with_guests(false);
        assert!(welcome_buttons(&guest_view, &WelcomeView::default()).1.is_empty(), "a non-member sees the names and no button");
    }

    /// A pressed button waits and cannot be pressed again; another guest's still can; a refusal's note
    /// is drawn under the list.
    #[test]
    fn a_pressed_welcome_waits_and_a_refusal_shows_its_note() {
        let b = body_with_guests(true);
        let waiting = WelcomeView { waiting: vec![GuestToken::Seat { seat: 1 }], ..Default::default() };
        let (ctx, rects) = welcome_buttons(&b, &waiting);
        assert_eq!(click_at(&ctx, &b, &waiting, rects[0].1.center()), HearthUiOutcome::InProgress, "the waiting button does nothing");
        assert_eq!(click_at(&ctx, &b, &waiting, rects[1].1.center()), HearthUiOutcome::Welcome(rects[1].0), "the other guest's still works");
        assert_eq!(NO_SUCH_GUEST_NOTE, "That traveller isn't here now.");
        let refused = WelcomeView { refused: true, ..Default::default() };
        let ctx = egui::Context::default();
        let full = crate::screen::ViewportRect::full(1280, 720);
        let mut shown = false;
        for _ in 0..3 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                draw_hearth_ui(ctx, &full, 0, &b, &Bindings::defaults(), &refused);
            });
            shown |= out.shapes.iter().any(|s| matches!(&s.shape, egui::epaint::Shape::Text(t) if t.galley.text() == NO_SUCH_GUEST_NOTE));
        }
        assert!(shown, "the one note is drawn in the window");
    }

    /// Every text the window draws for `b` and `welcome`, once it has settled.
    fn drawn_texts(b: &HearthViewBody, welcome: &WelcomeView) -> Vec<String> {
        let ctx = egui::Context::default();
        let full = crate::screen::ViewportRect::full(1280, 720);
        let bindings = Bindings::defaults();
        let mut texts = Vec::new();
        for _ in 0..4 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                draw_hearth_ui(ctx, &full, 0, b, &bindings, welcome);
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        texts
    }

    /// The Welcome says what it does once, to a member with a guest to welcome and to nobody else. A Town that could
    /// begin a Great Work says so in one line, and any other Hearth says nothing of it.
    #[test]
    fn the_hearth_says_what_a_welcome_does_and_when_a_great_work_could_begin() {
        let count = |texts: &[String], line: &str| texts.iter().filter(|t| *t == line).count();
        let plain = WelcomeView::default();
        assert_eq!(count(&drawn_texts(&body_with_guests(true), &plain), WELCOME_HELP), 1);
        assert_eq!(count(&drawn_texts(&body_with_guests(false), &plain), WELCOME_HELP), 0, "a guest has no Welcome to give");
        let mut alone = body_with_guests(true);
        alone.guests = BoundedList::new(vec![]).unwrap();
        assert_eq!(count(&drawn_texts(&alone, &plain), WELCOME_HELP), 0, "nobody to welcome");
        let town = body(4);
        assert_eq!(count(&drawn_texts(&town, &plain), GREAT_WORK_LINE), 0);
        assert_eq!(count(&drawn_texts(&town, &WelcomeView { great_work: true, ..Default::default() }), GREAT_WORK_LINE), 1);
    }

    /// T §7.3 / B5a follow-up: an accepted Welcome hides its guest at once (the body in hand lists
    /// the guest for up to 20 more ticks, and a second press in that gap would only draw the refusal
    /// note); a refused one leaves the guest listed with the note. The hiding ends when the next body
    /// stops listing the guest, or after five seconds if it never comes.
    #[test]
    fn an_accepted_welcome_hides_its_guest_before_the_next_reply_and_a_refusal_keeps_it() {
        let b = body_with_guests(true);
        let bea = GuestToken::Seat { seat: 1 };
        let cal = GuestToken::Joiner { slot: 4, generation: 9 };
        let t0 = web_time::Instant::now();

        let mut s = WelcomeState::default();
        s.begin_wait(bea, t0);
        s.on_outcome(bea, true, t0);
        let v = s.view(&b, t0 + std::time::Duration::from_secs(1));
        assert_eq!((v.waiting.clone(), v.refused, v.hidden.clone()), (vec![], false, vec![bea]), "accepted: no longer waiting, hidden, no note");
        let (_, rects) = welcome_buttons(&b, &v);
        assert_eq!(rects.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [cal], "her button is gone, his stays, from the same body");
        let texts = drawn_texts(&b, &v);
        assert!(!texts.iter().any(|t| t == "Bea") && texts.iter().any(|t| t == "Cal"), "her name is gone too: {texts:?}");
        assert!(drawn_texts(&b, &WelcomeView::default()).iter().any(|t| t == "Bea"), "(and without the hiding she is listed)");

        // The next body does not list her: the hiding is spent, and it never comes back.
        let mut next = b.clone();
        next.guests = BoundedList::new(vec![(cal, Name::new("Cal").unwrap())]).unwrap();
        assert!(s.view(&next, t0 + std::time::Duration::from_secs(1)).hidden.is_empty());
        assert!(s.view(&b, t0 + std::time::Duration::from_secs(1)).hidden.is_empty(), "spent for good");

        // A body that never changes does not hide her for ever.
        let mut s = WelcomeState::default();
        s.on_outcome(bea, true, t0);
        assert_eq!(s.view(&b, t0 + WELCOME_WAIT - std::time::Duration::from_millis(1)).hidden, vec![bea]);
        assert!(s.view(&b, t0 + WELCOME_WAIT).hidden.is_empty(), "five seconds on");

        // Refused: the guest stays listed with its button, and the note shows.
        let mut s = WelcomeState::default();
        s.begin_wait(bea, t0);
        s.on_outcome(bea, false, t0);
        let v = s.view(&b, t0 + std::time::Duration::from_secs(1));
        assert_eq!((v.waiting.clone(), v.refused, v.hidden.clone()), (vec![], true, vec![]), "refused: note up, nobody hidden");
        let (_, rects) = welcome_buttons(&b, &v);
        assert_eq!(rects.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [bea, cal], "both guests still shown");
        let texts = drawn_texts(&b, &v);
        assert!(texts.iter().any(|t| t == "Bea") && texts.iter().any(|t| t == NO_SUCH_GUEST_NOTE), "{texts:?}");

        // Two guests pressed in a row (T §7.3, review S2 B5): each answer touches only its own guest.
        // Press Bea, press Cal; Bea's accept arrives, then Cal's.
        let mut s = WelcomeState::default();
        s.begin_wait(bea, t0);
        s.begin_wait(cal, t0);
        let at = t0 + std::time::Duration::from_secs(1);
        let v = s.view(&b, at);
        assert_eq!(v.waiting, vec![bea, cal], "both wait");
        let (ctx, rects) = welcome_buttons(&b, &v);
        assert_eq!(click_at(&ctx, &b, &v, rects[0].1.center()), HearthUiOutcome::InProgress, "Bea's button is not live while hers is in flight");
        assert_eq!(click_at(&ctx, &b, &v, rects[1].1.center()), HearthUiOutcome::InProgress, "nor is Cal's");

        s.on_outcome(bea, true, at);
        let v = s.view(&b, at);
        assert_eq!((v.waiting.clone(), v.hidden.clone()), (vec![cal], vec![bea]), "Bea's answer: she is hidden, Cal still waits");
        let (ctx, rects) = welcome_buttons(&b, &v);
        assert_eq!(rects.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [cal], "only Cal is drawn");
        assert_eq!(click_at(&ctx, &b, &v, rects[0].1.center()), HearthUiOutcome::InProgress, "Cal's button stays waiting after Bea's answer");
        let texts = drawn_texts(&b, &v);
        assert!(!texts.iter().any(|t| t == "Bea") && texts.iter().any(|t| t == WELCOME_WAITING), "{texts:?}");

        s.on_outcome(cal, true, at);
        let v = s.view(&b, at);
        assert_eq!((v.waiting.clone(), v.hidden.clone()), (vec![], vec![bea, cal]), "Cal's answer hides Cal and does not bring Bea back");
        assert!(welcome_buttons(&b, &v).1.is_empty(), "neither is drawn");
        let texts = drawn_texts(&b, &v);
        assert!(!texts.iter().any(|t| t == "Bea" || t == "Cal"), "{texts:?}");
        // The next body lists neither: both hidings are spent.
        let mut empty = b.clone();
        empty.guests = BoundedList::new(vec![]).unwrap();
        assert!(s.view(&empty, at).hidden.is_empty());
    }

    /// The state behind the button: it waits until the answer, five seconds, or the guest leaving the
    /// list; the note fades after four seconds.
    #[test]
    fn the_welcome_state_waits_until_the_answer_the_time_or_the_guest_is_gone() {
        let b = body_with_guests(true);
        let token = GuestToken::Seat { seat: 1 };
        let t0 = web_time::Instant::now();
        let mut s = WelcomeState { waiting: vec![(token, t0)], refused_at: Some(t0), hidden: vec![] };
        let v = s.view(&b, t0 + std::time::Duration::from_secs(1));
        assert_eq!((v.waiting.clone(), v.refused), (vec![token], true), "still waiting, note up");
        let v = s.view(&b, t0 + WELCOME_NOTE_FOR);
        assert_eq!((v.waiting.clone(), v.refused), (vec![token], false), "the note went, the wait stays");
        let v = s.view(&b, t0 + WELCOME_WAIT);
        assert!(v.waiting.is_empty(), "five seconds on, the button works again");
        let mut s = WelcomeState { waiting: vec![(token, t0)], refused_at: None, hidden: vec![] };
        let mut gone = b.clone();
        gone.guests = BoundedList::new(vec![(GuestToken::Joiner { slot: 4, generation: 9 }, Name::new("Cal").unwrap())]).unwrap();
        assert!(s.view(&gone, t0).waiting.is_empty(), "the guest is no longer listed: nothing to wait for");
    }
}
