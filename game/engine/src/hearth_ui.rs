//! Tier 3 S1 — the Hearth window (spec §11.4).
//!
//! Using a Hearth that a standing Place names opens a window about that place: its stage, the
//! five materials each as Short, Turning (one of four steps in words, never a bar or a number)
//! or Plentiful, "This place has gone quiet." only when the body says so (§4.6), what the place
//! is short of (§4.7) and the roll of its people (§7.4). Welcome for a member, with the present
//! guests, is S2's: its place in the window is the guests section.
//!
//! Pure render: it changes nothing. The body is `places::standing::view_body`'s, built by the
//! authority and sent for a joiner (packet 82) and built in place for a local seat, so the
//! window cannot tell which it was given. Opening runs through the existing `Action::Use`, and
//! the one gesture hint reads `Bindings::hint(Action::Use)`: no key or button is named here.

use crate::hearth_wire::{HearthViewBody, STATE_PLENTIFUL, STATE_TURNING};
use crate::keybindings::{Action, Bindings};
use crate::places::hearth::{TOAST_BELONGS, TOAST_GUEST, TOAST_NOT_YET};

/// What the player did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HearthUiOutcome {
    InProgress,
    Closed,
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
pub const SHORT_OF_HEADING: &str = "This place is short of";
pub const ROLL_HEADING: &str = "People of this place";
pub const OTHERS_LINE: &str = "and others";
pub const GUESTS_HEADING: &str = "Guests here";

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
fn content_limits(ctx: &egui::Context, bounds: &egui::Rect, hint_text: &str) -> (f32, f32) {
    let content_w = (bounds.width() - WINDOW_MARGIN_W).max(1.0);
    (content_w, (bounds.height() - chrome_height(ctx, content_w, hint_text)).max(MIN_SCROLL_H))
}

/// The one hint that names the gesture: it reads the Use binding, whatever it is bound to.
pub fn use_hint(bindings: &Bindings) -> String {
    format!("Open this again with {} on the Hearth.", bindings.hint(Action::Use))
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
) -> HearthUiOutcome {
    draw_hearth_ui_measured(ctx, viewport, player_index, body, bindings).0
}

/// [`draw_hearth_ui`], and where the Done button was laid out (points), for the layout test.
fn draw_hearth_ui_measured(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    body: &HearthViewBody,
    bindings: &Bindings,
) -> (HearthUiOutcome, Option<egui::Rect>) {
    let mut done_rect = None;
    let (centre, bounds) = window_placement(viewport, ctx.pixels_per_point());
    let hint = use_hint(bindings);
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
                .min_scrolled_height(MIN_SCROLL_H.min(scroll_h))
                .auto_shrink([true, true])
                .show(ui, |ui| {
            if body.quiet_line {
                ui.label(egui::RichText::new(QUIET_LINE).italics());
                ui.add_space(4.0);
            }
            egui::Grid::new(("hearth_materials", player_index)).num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
                for (name, &(state, step)) in MATERIAL_NAMES.iter().zip(body.materials.iter()) {
                    ui.label(*name);
                    ui.label(material_words(state, step));
                    ui.end_row();
                }
            });

            let asks: Vec<&str> = body.asks.iter().filter_map(|&id| ask_words(id)).collect();
            if !asks.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(SHORT_OF_HEADING).strong());
                for ask in asks {
                    ui.label(ask);
                }
            }

            ui.add_space(8.0);
            ui.label(egui::RichText::new(ROLL_HEADING).strong());
            for name in body.member_names() {
                ui.label(name);
            }
            if body.more_members {
                ui.label(egui::RichText::new(OTHERS_LINE).weak());
            }

            // S2: each guest gets a Welcome button here for a member (`body.may_welcome`). S1's
            // list is always empty, so nothing shows.
            let guests = body.guest_rows();
            if !guests.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(GUESTS_HEADING).strong());
                for (_token, name) in guests {
                    ui.label(name);
                }
            }

            });

            ui.add_space(8.0);
            ui.label(egui::RichText::new(&hint).size(HINT_SIZE).italics().weak());
            ui.add_space(4.0);
            let done = ui.button("Done");
            done_rect = Some(done.rect);
            if done.clicked() {
                outcome = HearthUiOutcome::Closed;
            }
        });

    if !window_open {
        return (HearthUiOutcome::Closed, done_rect);
    }
    (outcome, done_rect)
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
        }
    }

    #[test]
    fn an_untouched_window_draws_and_asks_for_nothing() {
        let ctx = egui::Context::default();
        let bindings = Bindings::defaults();
        let mut out = HearthUiOutcome::Closed;
        let full = crate::screen::ViewportRect::full(1280, 720);
        let _ = ctx.run(egui::RawInput::default(), |ctx| out = draw_hearth_ui(ctx, &full, 0, &body(1), &bindings));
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
                draw_hearth_ui(ctx, &left, 0, &body(1), &bindings);
                draw_hearth_ui(ctx, &right, 1, &body(2), &bindings);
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
                    done = draw_hearth_ui_measured(ctx, &seat, 0, &b, &bindings).1;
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
                draw_hearth_ui(ctx, &right, 1, &body(1), &bindings);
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
}
