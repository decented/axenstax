//! The shelf's window as a person meets it: every word and button inside the screen at its full length, the meaning of a
//! press above the press, and a drawing taken down only by a second one.

use super::*;
use crate::works::library_shelf::{view, FULL_DRAWINGS};
use crate::works_wire::{text, ShelfRow};

fn shelf(rows: usize) -> Shelf {
    let rows = (0..rows)
        .map(|i| ShelfRow {
            design: [i as u8 + 1; 32],
            name: text(&format!("Drawing {i}")),
            after: (i == 1).then(|| text("Amber Barn")),
            yours: i == 0,
        })
        .collect();
    Shelf {
        rows: crate::action_wire::BoundedList::new(rows).unwrap(),
        free: true,
        quiet: None,
        room: text("The shelf has room for 16 drawings."),
        may_leave: true,
        note: None,
    }
}

/// One seat's window, and what it paints.
struct Screen {
    ctx: egui::Context,
    size: (u32, u32),
    scale: f32,
}

fn find(shape: &egui::Shape, needle: &str) -> Option<egui::Rect> {
    match shape {
        egui::Shape::Text(t) if t.galley.text().contains(needle) => Some(t.visual_bounding_rect()),
        egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, needle)),
        _ => None,
    }
}

impl Screen {
    fn new(width: u32, height: u32, scale: f32, touch: bool) -> Self {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, touch);
        ctx.set_pixels_per_point(scale);
        Screen { ctx, size: (width, height), scale }
    }

    fn rect(&self) -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(self.size.0 as f32, self.size.1 as f32) / self.scale)
    }

    fn frame(&self, view: &View<'_>, events: Vec<egui::Event>) -> (egui::FullOutput, ShelfOutcome) {
        let seat = crate::screen::ViewportRect { x: 0, y: 0, width: self.size.0, height: self.size.1 };
        let raw = egui::RawInput { screen_rect: Some(self.rect()), events, ..Default::default() };
        let mut outcome = ShelfOutcome::InProgress;
        let out = self.ctx.run_ui(raw, |ui| outcome = draw(ui.ctx(), &seat, 0, view));
        (out, outcome)
    }

    fn at(&self, view: &View<'_>, needle: &str) -> Option<egui::Rect> {
        for _ in 0..4 {
            let _ = self.frame(view, vec![]);
        }
        self.frame(view, vec![]).0.shapes.iter().find_map(|s| find(&s.shape, needle).filter(|r| s.clip_rect.expand(1.0).contains_rect(*r)))
    }

    /// Press the button whose words contain `needle`; what came of it.
    fn press(&self, view: &View<'_>, needle: &str) -> ShelfOutcome {
        let pos = self.at(view, needle).unwrap_or_else(|| panic!("no {needle} at {:?}", self.size)).center();
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let _ = self.frame(view, vec![egui::Event::PointerMoved(pos)]);
        let _ = self.frame(view, vec![button(true)]);
        self.frame(view, vec![button(false)]).1
    }
}

fn offered() -> Copies {
    Copies::Offered { blocked: None }
}

#[test]
fn a_press_says_which_drawing_and_taking_down_asks_twice() {
    let s = Screen::new(1280, 900, 1.0, false);
    let shelf = shelf(2);
    let own = [Own { slot: 7, name: "My Mill".into(), mark: [7; 32] }];
    let view = View { shelf: &shelf, copies: offered(), said: None, own: &own, leaving: false };
    assert_eq!(s.press(&view, COPY), ShelfOutcome::Copy(0));
    assert!(s.at(&view, "drawn after Amber Barn").is_some());
    let (means, leave) = (s.at(&view, &LEAVE_MEANS[..12]).expect("what leaving means"), s.at(&view, LEAVE).unwrap());
    assert!(means.top() < leave.top(), "said before the press");
    assert_eq!(s.press(&view, LEAVE), ShelfOutcome::Leave(7));

    assert!(s.at(&view, &TAKE_DOWN_MEANS[..12]).is_none());
    assert_eq!(s.press(&view, TAKE_DOWN), ShelfOutcome::InProgress, "the first press only asks");
    assert!(s.at(&view, &TAKE_DOWN_MEANS[..12]).is_some());
    assert_eq!(s.press(&view, KEEP), ShelfOutcome::InProgress);
    assert!(s.at(&view, TAKE_DOWN_NOW).is_none());
    s.press(&view, TAKE_DOWN);
    assert_eq!(s.press(&view, TAKE_DOWN_NOW), ShelfOutcome::TakeDown(0));
    assert!(s.at(&view, TAKE_DOWN_NOW).is_none(), "asked again next time");
    assert_eq!(s.press(&view, "Done"), ShelfOutcome::Closed);
}

#[test]
fn a_seat_that_can_do_nothing_is_offered_nothing() {
    let s = Screen::new(1280, 900, 1.0, false);
    let mut shelf = shelf(1);
    (shelf.may_leave, shelf.note) = (false, Some(text(view::LOOK_ONLY)));
    let mut rows = shelf.rows.as_slice().to_vec();
    rows[0].yours = false;
    shelf.rows = crate::action_wire::BoundedList::new(rows).unwrap();
    let view = View { shelf: &shelf, copies: Copies::None, said: None, own: &[], leaving: false };
    assert!(s.at(&view, "Drawing 0").is_some() && s.at(&view, &view::LOOK_ONLY[..20]).is_some());
    for button in [COPY, LEAVE, TAKE_DOWN, NONE_TO_LEAVE] {
        assert!(s.at(&view, button).is_none(), "{button}");
    }
}

/// On a phone, a tablet and a small desktop window a full shelf scrolls inside the screen, with Done always in reach.
#[test]
fn a_full_shelf_fits_a_phone_a_tablet_and_a_small_window() {
    for (width, height, scale, touch) in [(1160, 640, 2.0, true), (1536, 1152, 2.0, true), (720, 1280, 2.0, true), (640, 360, 2.0, false)] {
        let s = Screen::new(width, height, scale, touch);
        let mut shelf = shelf(FULL_DRAWINGS);
        (shelf.quiet, shelf.free, shelf.may_leave) = (Some(text(view::QUIET)), false, false);
        let view = View { shelf: &shelf, copies: offered(), said: Some(LEAVE_MEANS), own: &[], leaving: false };
        let done = s.at(&view, "Done").expect("Done is drawn");
        let area = s.ctx.memory(|m| m.area_rect(egui::Id::new(("library_shelf_window", 0usize)))).unwrap();
        assert!(s.rect().contains_rect(area) && area.contains_rect(done), "{area:?} in {:?}", s.rect());
        assert_eq!(s.press(&view, "Done"), ShelfOutcome::Closed, "{width}x{height}");
    }
}
