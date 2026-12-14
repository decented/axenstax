//! Each window driven by a seat's pad alone, as it is drawn: the D-pad goes to a button, the gold frame is on it and in
//! sight, and A does what the button says. The Cornerstone, the Work Plaque, the Library shelf, the Hearth and the Gate
//! Arch, in a whole screen and in player two's half.

use super::*;
use crate::action_wire::BoundedList;
use crate::screen::ViewportRect;
use crate::works::plaque::{Offer as ThanksOffer, ThanksLine, WorkBody};
use crate::works::state::WorkKey;
use crate::works_ui::{BuildOffer, Choice, StoneOutcome, StoneView};
use crate::works_wire::{text, Shelf, ShelfRow};

const DOWN: PadInput = PadInput { step: 1, turn: 0, press: false, scroll: 0.0, tab: 0, pan: [0.0; 2], long_list: false };
const A: PadInput = PadInput { step: 0, press: true, ..DOWN };
const IDLE: PadInput = PadInput { step: 0, ..DOWN };

/// Player one's whole screen and player two's right half.
const SEATS: [(usize, ViewportRect); 2] =
    [(0, ViewportRect { x: 0, y: 0, width: 1280, height: 720 }), (1, ViewportRect { x: 640, y: 0, width: 640, height: 720 })];

struct Rig {
    ctx: Context,
    seat: usize,
    view: ViewportRect,
}

fn walk(shape: &egui::Shape, visit: &mut dyn FnMut(&egui::Shape)) {
    match shape {
        egui::Shape::Vec(all) => all.iter().for_each(|s| walk(s, visit)),
        one => visit(one),
    }
}

impl Rig {
    fn new((seat, view): (usize, ViewportRect)) -> Self {
        let ctx = Context::default();
        crate::egui_integration::configure_style_for(&ctx, false);
        // A window opens by fading in: drawn at once here, so the frame is its own gold from the start.
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        // The game lays a frame out once.
        ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
        Rig { ctx, seat, view }
    }

    /// One frame with `input` from this seat's pad: what the window did, and the words in the gold frame.
    fn frame<T>(&self, input: PadInput, draw: &mut dyn FnMut(&Context, &ViewportRect, usize) -> T) -> (T, Option<String>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))),
            ..Default::default()
        };
        let mut did = None;
        let out = self.ctx.run_ui(raw, |ui| {
            offer(ui.ctx(), self.seat, Id::new("a window"), input);
            did = Some(draw(ui.ctx(), &self.view, self.seat));
        });
        let gold = egui::Color32::from_rgb(235, 194, 111);
        let (mut frame, mut texts) = (None, Vec::new());
        for s in &out.shapes {
            walk(&s.shape, &mut |shape| match shape {
                egui::Shape::Rect(r) if r.stroke.color == gold => frame = Some((r.rect, s.clip_rect)),
                egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), t.visual_bounding_rect())),
                _ => {}
            });
        }
        let words = frame.map(|(rect, clip)| {
            assert!(rect.min.x >= self.view.x as f32, "in this seat's part of the screen: {rect:?}");
            if clip.expand(1.0).contains_rect(rect) {
                texts.iter().find(|(_, at)| rect.contains(at.center())).map_or_else(String::new, |(t, _)| t.clone())
            } else {
                "(out of sight)".to_string()
            }
        });
        (did.expect("drawn"), words)
    }

    /// One D-pad step: the words in the gold frame once the window has moved to show it. The step asks for the move, the
    /// next frame takes it and the one after is drawn there.
    fn step<T>(&self, input: PadInput, draw: &mut dyn FnMut(&Context, &ViewportRect, usize) -> T) -> Option<String> {
        self.frame(input, draw);
        self.frame(IDLE, draw);
        self.frame(IDLE, draw).1
    }

    /// Go down with the D-pad alone until the frame is on `words`, and let it come into sight.
    fn go<T>(&self, words: &str, draw: &mut dyn FnMut(&Context, &ViewportRect, usize) -> T) {
        let mut seen = Vec::new();
        for _ in 0..3 {
            self.frame(IDLE, draw);
        }
        for _ in 0..40 {
            let at = self.step(DOWN, draw).expect("a step frames a button");
            assert_ne!(at, "(out of sight)", "seat {}: after {seen:?}", self.seat);
            if at == words {
                return;
            }
            seen.push(at);
        }
        panic!("seat {}: never reached {words:?}: {seen:?}", self.seat);
    }

    /// [`Rig::go`] there and press A.
    fn press<T>(&self, words: &str, draw: &mut dyn FnMut(&Context, &ViewportRect, usize) -> T) -> T {
        self.go(words, draw);
        self.frame(A, draw).0
    }
}

fn every_work() -> StoneView {
    let choices = crate::works::def::bundled().iter().map(|d| Choice { id: d.id, name: d.name.clone(), refusal: None }).collect();
    StoneView::Choose { choices, note: None }
}

#[test]
fn any_great_work_can_be_chosen_from_either_seat_with_a_pad_alone() {
    for seat in SEATS {
        for def in crate::works::def::bundled() {
            let rig = Rig::new(seat);
            let view = every_work();
            let mut draw = |ctx: &Context, at: &ViewportRect, i: usize| crate::works_ui::draw_stone_ui(ctx, at, i, &view, None);
            for _ in 0..4 {
                assert_eq!(rig.frame(A, &mut draw).0, StoneOutcome::InProgress, "A before the D-pad chooses nothing");
            }
            assert_eq!(rig.press(&format!("Choose {}", def.name), &mut draw), StoneOutcome::Pick(def.id), "seat {}", seat.0);
        }
    }
}

#[test]
fn a_stage_is_started_and_stopped_and_the_cornerstone_left_with_a_pad() {
    let def = crate::works::def::work(crate::works::def::LIGHTHOUSE).unwrap();
    let chosen = |build, price: &str| {
        let build = match build {
            true => BuildOffer::Start { label: crate::works_ui::build_label(def, 0), quote: Vec::new(), price: price.into() },
            false => BuildOffer::UnderWay { may_stop: true, crew: true },
        };
        StoneView::Chosen {
            id: def.id,
            name: def.name.clone(),
            chosen_day: 3,
            stage: 0,
            raised: false,
            build: Some(build),
            keystones: None,
            garden: None,
            raise: None,
            note: None,
        }
    };
    for seat in SEATS {
        let rig = Rig::new(seat);
        let mut view = chosen(true, "Free here");
        let label = crate::works_ui::build_label(def, 0);
        macro_rules! draw {
            () => {
                &mut |ctx: &Context, at: &ViewportRect, i: usize| crate::works_ui::draw_stone_ui(ctx, at, i, &view, None)
            };
        }
        rig.go(&label, draw!());
        view = chosen(true, "Takes 2 Glass");
        assert_eq!(rig.frame(A, draw!()).0, StoneOutcome::InProgress, "the price changed under the press");
        assert_eq!(rig.frame(A, draw!()).0, StoneOutcome::Build);
        // The build started: the button in its place is Stop, and A again must not press it.
        view = chosen(false, "");
        for _ in 0..3 {
            assert_eq!(rig.frame(A, draw!()).0, StoneOutcome::InProgress);
        }
        assert_eq!(rig.press(crate::works_ui::STOP_LABEL, draw!()), StoneOutcome::Stop);
        assert_eq!(rig.press("Done", draw!()), StoneOutcome::Closed);
    }
}

#[test]
fn a_site_that_stops_passing_under_the_press_chooses_nothing() {
    let rig = Rig::new(SEATS[1]);
    let mut view = every_work();
    let station = crate::works::def::work(crate::works::def::STATION).unwrap();
    let words = format!("Choose {}", station.name);
    rig.go(&words, &mut |ctx: &Context, at: &ViewportRect, i: usize| crate::works_ui::draw_stone_ui(ctx, at, i, &view, None));
    if let StoneView::Choose { choices, .. } = &mut view {
        choices.iter_mut().find(|c| c.id == station.id).unwrap().refusal = Some("It needs clear ground round it.".into());
    }
    let mut draw = |ctx: &Context, at: &ViewportRect, i: usize| crate::works_ui::draw_stone_ui(ctx, at, i, &view, None);
    assert_eq!(rig.frame(A, &mut draw).0, StoneOutcome::InProgress);
    let (did, framed) = rig.frame(A, &mut draw);
    assert_eq!((did, framed), (StoneOutcome::InProgress, Some(words)), "still there to read");
}

fn person(i: u8) -> WorkKey {
    WorkKey::Npub(format!("person {i}"))
}

fn plaque() -> WorkBody {
    WorkBody {
        name: "The Lighthouse".into(),
        finished_day: Some(9),
        size_line: "It shines over this town.".into(),
        lines: (0..30).map(|i| format!("Someone laid the footing, {i}")).collect(),
        thanks: vec![
            ThanksLine { from: person(1), text: "Thanks from Ash, for the footing.".into(), hung: true },
            ThanksLine { from: person(2), text: "Thanks from Bea, for the tower.".into(), hung: false },
        ],
        offer: Some(ThanksOffer {
            rev: 0,
            to: vec![(person(1), "Ash".into()), (person(2), "Bea".into()), (person(3), "Cam".into())],
            parts: vec![(0, "footing".into()), (1, "tower".into())],
        }),
        garlands: 0,
        may_garland: true,
    }
}

#[test]
fn the_work_plaque_is_used_with_a_pad_alone() {
    use crate::works_plaque_ui::PlaqueOutcome;
    for seat in SEATS {
        let rig = Rig::new(seat);
        let body = plaque();
        let mut draw = |ctx: &Context, at: &ViewportRect, i: usize| crate::works_plaque_ui::draw_plaque_ui(ctx, at, i, &body, None, None);
        assert_eq!(rig.press("Hang a ribbon", &mut draw), PlaqueOutcome::Hang(person(2)));
        // Ash is listed first: two to the right is Cam, and left from the first part is the last.
        rig.go("Ash", &mut draw);
        let right = PadInput { turn: 1, ..IDLE };
        rig.frame(right, &mut draw);
        rig.frame(right, &mut draw);
        assert_eq!(rig.frame(IDLE, &mut draw).1.as_deref(), Some("Cam"), "the list never opened");
        rig.go("for the footing", &mut draw);
        rig.frame(PadInput { turn: -1, ..IDLE }, &mut draw);
        assert_eq!(rig.press("Give thanks", &mut draw), PlaqueOutcome::Thank { to: person(3), part: 1 });
        assert_eq!(rig.press("Leave a garland", &mut draw), PlaqueOutcome::Garland);
        assert_eq!(rig.press("Done", &mut draw), PlaqueOutcome::Closed);
    }
}

#[test]
fn giving_thanks_names_the_person_who_was_shown() {
    use crate::works_plaque_ui::PlaqueOutcome;
    let rig = Rig::new(SEATS[0]);
    let mut body = plaque();
    macro_rules! draw {
        () => {
            &mut |ctx: &Context, at: &ViewportRect, i: usize| crate::works_plaque_ui::draw_plaque_ui(ctx, at, i, &body, None, None)
        };
    }
    rig.go("Give thanks", draw!());
    // The first person went from the list: another now stands where they stood.
    body.offer.as_mut().unwrap().to.remove(0);
    assert_eq!(rig.frame(A, draw!()).0, PlaqueOutcome::InProgress);
    assert_eq!(rig.frame(A, draw!()).0, PlaqueOutcome::Thank { to: person(2), part: 0 });
}

fn shelf(designs: &[u8]) -> Shelf {
    let rows = designs.iter().map(|&d| ShelfRow { design: [d; 32], name: text(&format!("Drawing {d}")), after: None, yours: true }).collect();
    Shelf {
        rows: BoundedList::new(rows).unwrap(),
        free: true,
        quiet: None,
        room: text("The shelf has room for 16 drawings."),
        may_leave: true,
        note: None,
    }
}

#[test]
fn the_shelfs_copies_gifts_and_second_press_are_for_the_drawing_shown() {
    use crate::works_shelf_ui::{draw as draw_shelf, Copies, Own, ShelfOutcome, View};
    for seat in SEATS {
        let rig = Rig::new(seat);
        let mut held = shelf(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        let own = [Own { slot: 7, name: "My Mill".into(), mark: [7; 32] }];
        macro_rules! draw {
            () => {
                &mut |ctx: &Context, at: &ViewportRect, i: usize| {
                    let view = View { shelf: &held, copies: Copies::Offered { blocked: None }, said: None, own: &own, leaving: false };
                    draw_shelf(ctx, at, i, &view)
                }
            };
        }
        for _ in 0..4 {
            assert_eq!(rig.frame(A, draw!()).0, ShelfOutcome::InProgress, "A before the D-pad takes nothing");
        }
        rig.go("Take a copy", draw!());
        // A drawing left above it: the same drawing is copied, at its new place.
        held = shelf(&[40, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(rig.frame(A, draw!()).0, ShelfOutcome::Copy(1));
        // It went: the press is nobody's, and not the next drawing's.
        held = shelf(&[40, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        for _ in 0..3 {
            assert_eq!(rig.frame(A, draw!()).0, ShelfOutcome::InProgress);
        }
        // Its price changed under the press.
        rig.go("Take a copy", draw!());
        held.free = false;
        assert_eq!(rig.frame(A, draw!()).0, ShelfOutcome::InProgress);

        assert_eq!(rig.press("Take it down", draw!()), ShelfOutcome::InProgress, "the first press only asks");
        for _ in 0..3 {
            assert_eq!(rig.frame(A, draw!()).0, ShelfOutcome::InProgress, "pressing on takes nothing down");
        }
        assert_eq!(rig.step(DOWN, draw!()).as_deref(), Some("Yes, take it down"), "one step on");
        assert!(matches!(rig.frame(A, draw!()).0, ShelfOutcome::TakeDown(_)));

        assert_eq!(rig.press("Leave it here", draw!()), ShelfOutcome::Leave(7), "past twelve drawings, scrolled into sight");
        assert_eq!(rig.press("Done", draw!()), ShelfOutcome::Closed);
    }
}

#[test]
fn a_guest_is_welcomed_with_a_pad_alone() {
    use crate::hearth_ui::{draw_hearth_ui, HearthUiOutcome, WelcomeView};
    use crate::hearth_wire::{GuestToken, HearthViewBody, Name, STATE_PLENTIFUL};
    let guests: Vec<_> = (1..4u8).map(|seat| (GuestToken::Seat { seat }, Name::new(&format!("Guest {seat}")).unwrap())).collect();
    let members = (0..40).map(|i| Name::new(&format!("Traveller {i}")).unwrap()).collect();
    let mut body = HearthViewBody {
        stage: 3,
        alive: true,
        quiet_line: false,
        materials: [(STATE_PLENTIFUL, 0); 5],
        asks: [0; 3],
        free: 0,
        members: BoundedList::new(members).unwrap(),
        more_members: false,
        guests: BoundedList::new(guests.clone()).unwrap(),
        you_are_member: true,
        may_welcome: true,
        stocked: false,
        waiting_for_time: false,
        irrigated: false,
    };
    let bindings = crate::keybindings::Bindings::defaults();
    for seat in SEATS {
        let rig = Rig::new(seat);
        body.guests = BoundedList::new(guests.clone()).unwrap();
        macro_rules! draw {
            () => {
                &mut |ctx: &Context, at: &ViewportRect, i: usize| draw_hearth_ui(ctx, at, i, &body, &bindings, &WelcomeView::default())
            };
        }
        // Below forty names: the step brings it into sight.
        rig.go(crate::hearth_ui::WELCOME_BUTTON, draw!());
        assert_eq!(rig.frame(A, draw!()).0, HearthUiOutcome::Welcome(GuestToken::Seat { seat: 1 }));
        // The first guest left: A does not welcome the next one.
        body.guests = BoundedList::new(guests[1..].to_vec()).unwrap();
        assert_eq!(rig.frame(A, draw!()).0, HearthUiOutcome::InProgress);
        assert_eq!(rig.frame(A, draw!()).0, HearthUiOutcome::InProgress);
        assert_eq!(rig.press("Done", draw!()), HearthUiOutcome::Closed);
    }
}

#[test]
fn a_line_is_set_and_cleared_and_a_letter_torn_up_with_a_pad_alone() {
    use crate::gate_travel_ui::{draw_arch_window, ArchPress, ArchView, CLEAR_THE_LINE};
    let people = |from: u8, to: u8| (from..to).map(|i| ([i; 32], format!("Friend {i}"))).collect::<Vec<_>>();
    let mut view = ArchView {
        lamp_line: None,
        line_to: None,
        contacts: people(1, 30),
        letters: vec![([50; 32], "Bea: 12 days left".into())],
        write_to: vec![([60; 32], "Cam".into())],
        letters_off: false,
        checks: Vec::new(),
    };
    let rig = Rig::new(SEATS[0]);
    macro_rules! draw {
        () => {
            &mut |ctx: &Context, at: &ViewportRect, i: usize| draw_arch_window(ctx, at, i, &view)
        };
    }
    rig.go("Friend 20", draw!());
    // One contact went from above it: the line still goes to the one framed.
    view.contacts.remove(0);
    assert_eq!(rig.frame(A, draw!()).0, Some(ArchPress::Set([20; 32])));
    assert_eq!(rig.press(crate::letters::TEAR_UP, draw!()), Some(ArchPress::TearUp([50; 32])));
    view.letters[0].1 = "Bea: 11 days left".into();
    assert_eq!(rig.press(&crate::letters::WRITE_A_LETTER.replace("{}", "Cam"), draw!()), Some(ArchPress::WriteLetter([60; 32])));
    view.line_to = Some("Friend 20".into());
    assert_eq!(rig.press(CLEAR_THE_LINE, draw!()), Some(ArchPress::Clear));
    assert_eq!(rig.press("Done", draw!()), Some(ArchPress::Done));
}

/// Closed between the two presses, the shelf asks the first one again.
#[test]
fn a_shelf_opened_again_asks_before_taking_down() {
    use crate::works_shelf_ui::{draw as draw_shelf, Copies, ShelfOutcome, View};
    let rig = Rig::new(SEATS[0]);
    let held = shelf(&[1]);
    let mut draw = |ctx: &Context, at: &ViewportRect, i: usize| {
        draw_shelf(ctx, at, i, &View { shelf: &held, copies: Copies::None, said: None, own: &[], leaving: false })
    };
    rig.press("Take it down", &mut draw);
    rig.go("Yes, take it down", &mut draw);
    // A frame without the window.
    rig.frame(IDLE, &mut |_: &Context, _: &ViewportRect, _: usize| ());
    assert_eq!(rig.frame(A, &mut draw), (ShelfOutcome::InProgress, None), "nothing framed, nothing asked");
    rig.go("Take it down", &mut draw);
}

/// With no pad offered the window is as it was: no hint, no frame, and nothing kept for a pad to find.
#[test]
fn a_window_with_no_pad_shows_none_of_this() {
    let rig = Rig::new(SEATS[0]);
    let view = every_work();
    let draw = |ctx: &Context| crate::works_ui::draw_stone_ui(ctx, &rig.view, 0, &view, None);
    let texts = |with: bool| {
        let mut found = false;
        for _ in 0..4 {
            let out = rig.ctx.run_ui(
                egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 720.0))), ..Default::default() },
                |ui| {
                    if with {
                        offer(ui.ctx(), 0, Id::new("a window"), IDLE);
                    }
                    let _ = draw(ui.ctx());
                },
            );
            found = false;
            for s in &out.shapes {
                walk(&s.shape, &mut |shape| found |= matches!(shape, egui::Shape::Text(t) if t.galley.text() == HINT));
            }
        }
        found
    };
    assert!(!texts(false));
    assert!(texts(true), "and with one, the buttons are named");
}

/// The right stick moves the text, and the frame stays where it was.
#[test]
fn the_right_stick_scrolls_the_window() {
    let rig = Rig::new((1, ViewportRect { x: 640, y: 0, width: 640, height: 300 }));
    let view = every_work();
    let mut draw = |ctx: &Context, at: &ViewportRect, i: usize| crate::works_ui::draw_stone_ui(ctx, at, i, &view, None);
    let first = format!("Choose {}", crate::works::def::bundled()[0].name);
    rig.go(&first, &mut draw);
    let down = PadInput { scroll: -60.0, ..IDLE };
    for _ in 0..12 {
        rig.frame(down, &mut draw);
    }
    assert_ne!(rig.frame(IDLE, &mut draw).1, Some(first.clone()), "read past it");
    assert_eq!(rig.frame(A, &mut draw).0, StoneOutcome::InProgress, "A out of sight only comes back to it");
    rig.frame(IDLE, &mut draw);
    assert_eq!(rig.frame(IDLE, &mut draw).1, Some(first));
    assert_eq!(rig.frame(A, &mut draw).0, StoneOutcome::Pick(crate::works::def::bundled()[0].id));
}
