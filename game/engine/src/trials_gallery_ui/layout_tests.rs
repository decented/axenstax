//! The real gallery and modal, with disposable progress and winit-style
//! finger events. No game instance, on-disk profile, textures or GPU.
use super::*;
use crate::{egui_integration::touch_events, trials_gallery::fixture_bests, ui_safe_area};
use egui::{Event, Key, Pos2, Rect, Shape, Vec2, pos2, vec2};

#[derive(Clone, Copy)]
struct Screen {
    pixels: Vec2,
    scale: f32,
    insets: [f32; 4],
}

const PHONE: Screen = Screen {
    pixels: vec2(2400.0, 1080.0),
    scale: 3.0,
    insets: [103.0, 0.0, 0.0, 72.0],
};
const TABLET: Screen = Screen {
    pixels: vec2(1536.0, 1152.0),
    scale: 2.0,
    insets: [0.0, 0.0, 0.0, 48.0],
};
const SHORT: Screen = Screen {
    pixels: vec2(1200.0, 720.0),
    scale: 2.0,
    insets: [0.0, 24.0, 40.0, 56.0],
};
const PORTRAIT: Screen = Screen {
    pixels: vec2(960.0, 2080.0),
    scale: 3.0,
    insets: [0.0, 85.0, 0.0, 75.0],
};

impl Screen {
    fn input(self, events: Vec<Event>) -> egui::RawInput {
        let [l, t, r, b] = self.insets;
        let safe = Rect::from_min_max(pos2(l, t), self.pixels.to_pos2() - vec2(r, b));
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.pixels / self.scale)),
            safe_area_insets: Some(ui_safe_area::egui_insets(self.pixels, safe, self.scale)),
            events,
            ..Default::default()
        };
        // Match winit from the first frame. Changing the zoom instead would
        // briefly lay out the full desktop card before switching to compact.
        input
            .viewports
            .get_mut(&input.viewport_id)
            .unwrap()
            .native_pixels_per_point = Some(self.scale);
        input
    }
}

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    }
}

struct Rig {
    screen: Screen,
    ctx: egui::Context,
    gallery: GalleryState,
    info: Option<String>,
    out: egui::FullOutput,
    actions: Vec<MenuAction>,
}

fn visible(out: &egui::FullOutput, text: &str) -> Option<Rect> {
    fn find(shape: &Shape, clip: Rect, text: &str) -> Option<Rect> {
        match shape {
            Shape::Text(t) if t.galley.text() == text => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                clip.expand(1.0).contains_rect(rect).then_some(rect)
            }
            Shape::Vec(shapes) => shapes.iter().rev().find_map(|s| find(s, clip, text)),
            _ => None,
        }
    }
    // On the modal the topmost Play is the one the player sees.
    out.shapes
        .iter()
        .rev()
        .find_map(|s| find(&s.shape, s.clip_rect, text))
}

impl Rig {
    fn new(screen: Screen, touch: bool) -> Self {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, touch);
        let mut gallery = GalleryState::default();
        gallery.open_with(fixture_bests("started"), Vec::new());
        Self {
            screen,
            ctx,
            gallery,
            info: None,
            out: Default::default(),
            actions: Vec::new(),
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.ctx.begin_pass(self.screen.input(events));
        let output = draw(&self.ctx, &mut self.gallery, &[], self.info.is_some());
        if let Some(key) = output.how_it_works {
            self.info = Some(key);
        }
        for action in [
            output.action,
            crate::menu::draw_trial_info_modal(&self.ctx, &mut self.info, self.gallery.bests()),
        ] {
            if !matches!(action, MenuAction::None) {
                self.actions.push(action);
            }
        }
        self.out = self.ctx.end_pass();
    }

    fn settle(&mut self) {
        for _ in 0..8 {
            self.frame(vec![]);
        }
    }

    fn finger(&mut self, frames: Vec<Vec<Event>>) {
        for events in frames {
            self.frame(events);
        }
        self.settle();
    }

    fn tap(&mut self, label: &str) {
        let point = self.rect(label).center();
        self.finger(touch_events::tap(point));
    }

    fn press(&mut self, k: Key) {
        self.frame(vec![key(k, true)]);
        self.frame(vec![key(k, false)]);
        self.settle();
    }

    fn rect(&self, label: &str) -> Rect {
        let safe = ui_safe_area::rect(&self.ctx);
        let rect = visible(&self.out, label)
            .unwrap_or_else(|| panic!("missing or clipped {label:?} in {safe:?}"));
        assert!(
            safe.expand(1.0).contains_rect(rect),
            "{label:?} at {rect:?} outside {safe:?}"
        );
        rect
    }

    fn show(&mut self, token: &str) {
        self.gallery.focus_hero(token);
        assert!(self.gallery.hero.is_some(), "{token}");
        self.settle();
    }

    fn assert_played(&self, token: &str) {
        let expected = crate::scenario::named_builtin_def(token).unwrap();
        assert!(
            matches!(&self.actions[..], [MenuAction::PlayScenario { def }] if def.display_name == expected.display_name)
        );
    }
}

#[test]
fn first_light_opens_with_its_objective_and_both_actions_inside_the_safe_area() {
    for screen in [
        PHONE,
        TABLET,
        SHORT,
        PORTRAIT,
        Screen {
            insets: [0.0, 0.0, 103.0, 72.0],
            ..PHONE
        },
    ] {
        let mut rig = Rig::new(screen, true);
        rig.show("onboarding");
        for label in [
            "‹  Back",
            "Walk the island",
            "Album",
            "First Light",
            "Dig up 4 blocks",
        ] {
            rig.rect(label);
        }
        let play = rig.rect("Play");
        let help = rig.rect("How it works");
        assert!(play.right() < help.left());
        let id = rig
            .ctx
            .memory(|m| m.focused())
            .unwrap_or_else(|| panic!("Play lost keyboard focus at {:?}", screen.pixels));
        let button = rig.ctx.read_response(id).unwrap().interact_rect;
        assert!(button.contains(play.center()) && button.height() >= ui_safe_area::HIT);
        assert!(ui_safe_area::rect(&rig.ctx).contains_rect(button));
        // Releasing a swipe over Play must never start a trial.
        let end = play.center();
        rig.finger(touch_events::drag(end - vec2(0.0, 105.0), end, 9));
        assert!(rig.actions.is_empty());
        rig.tap("Play");
        rig.assert_played("onboarding");
    }
}

#[test]
fn shelf_tap_opens_only_the_card_and_the_brief_scrolls_without_moving_play() {
    let mut rig = Rig::new(TABLET, true);
    rig.settle();
    rig.tap("First Light");
    assert!(rig.actions.is_empty());
    rig.rect("Cook a meal on the campfire");
    rig.tap("‹  Back");
    assert!(rig.gallery.hero.is_none() && rig.gallery.is_open());
    rig.show("cook-three");
    let play = rig.rect("Play").center();
    let help = rig.rect("How it works").center();
    rig.rect(hero::WAYS_HEADING);
    let start = pos2(rig.ctx.content_rect().center().x, play.y - 60.0);
    for _ in 0..4 {
        if visible(&rig.out, "Satoshi").is_some() {
            break;
        }
        rig.finger(touch_events::drag(start, start - vec2(0.0, 155.0), 12));
    }
    rig.rect("Satoshi");
    assert!(play.distance(rig.rect("Play").center()) < 1.0);
    assert!(help.distance(rig.rect("How it works").center()) < 1.0);
    assert!(rig.actions.is_empty());
}

#[test]
fn how_it_works_keeps_cancel_and_play_visible_and_owns_escape() {
    for screen in [SHORT, PORTRAIT, TABLET] {
        let mut rig = Rig::new(screen, true);
        rig.show("cook-three");
        rig.tap("How it works");
        assert_eq!(rig.info.as_deref(), Some("ch:cook-three"));
        let cancel = rig.rect("Cancel");
        let play = rig.rect("Play");
        assert!(cancel.right() < play.left() && (cancel.center().y - play.center().y).abs() < 4.0);
        rig.press(Key::Escape);
        assert!(rig.info.is_none() && rig.gallery.hero.is_some());
        rig.tap("How it works");
        rig.tap("Cancel");
        assert!(rig.info.is_none() && rig.actions.is_empty());
        rig.tap("How it works");
        let start = pos2(
            rig.ctx.content_rect().center().x,
            rig.rect("Cancel").top() - 34.0,
        );
        rig.finger(touch_events::drag(start, start - vec2(0.0, 104.0), 10));
        rig.rect("Cancel");
        assert!(rig.actions.is_empty() && rig.info.is_some());
        rig.tap("Play");
        rig.assert_played("cook-three");
        assert!(rig.info.is_none());
    }
}

#[test]
fn frosted_hint_alone_cannot_open_a_card_or_play() {
    let mut rig = Rig::new(TABLET, true);
    let rows = rig.gallery.built.as_mut().unwrap();
    rows.retain(|row| !row.hints.is_empty());
    rows.truncate(1);
    let row = &mut rows[0];
    row.cards.clear();
    let token = row.hints[0].token;
    rig.gallery.focus_hero(token);
    rig.settle();
    let hint = rig
        .ctx
        .read_response(egui::Id::new(("trial_hint", token)))
        .expect("frosted hint");
    rig.finger(touch_events::tap(hint.interact_rect.center()));
    rig.press(Key::Enter);
    assert!(rig.gallery.hero.is_none() && rig.actions.is_empty());
    assert!(visible(&rig.out, "Play").is_none() && visible(&rig.out, "How it works").is_none());
}

#[test]
fn reduce_motion_moves_the_focus_ring_without_resizing_cards() {
    let mut rig = Rig::new(TABLET, true);
    crate::egui_integration::set_reduce_motion(&rig.ctx, true);
    let ring = |rig: &Rig| {
        rig.out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Rect(r) if r.stroke.color == brand::STONE && r.stroke.width == 3.0 => {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("a visible keyboard focus ring")
    };
    rig.settle();
    let first = ring(&rig);
    assert_eq!(first.size(), vec2(CARD_W, CARD_H));
    let title = rig.rect("First Light");
    assert!(first.contains_rect(title));
    rig.press(Key::ArrowRight);
    let next = ring(&rig);
    assert_eq!(next.size(), first.size());
    assert!(next.left() > first.right());
    assert_eq!(rig.rect("First Light"), title);
    rig.press(Key::Enter);
    assert!(rig.gallery.hero.is_some() && rig.actions.is_empty());
}

fn mouse_click(at: Pos2) -> Vec<Vec<Event>> {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    vec![vec![Event::PointerMoved(at), button(true)], vec![button(false)]]
}

#[test]
fn a_double_click_on_a_card_plays_it() {
    let desktop = Screen { pixels: vec2(1920.0, 1080.0), scale: 1.0, insets: [0.0; 4] };
    let mut rig = Rig::new(desktop, false);
    rig.settle();
    let at = rig.rect("First Light").center();
    // One click only opens the hero.
    for frames in mouse_click(at) {
        rig.frame(frames);
    }
    for _ in 0..3 {
        rig.frame(vec![]);
    }
    assert!(rig.gallery.hero.is_some());
    assert!(rig.actions.is_empty(), "a single click does not play");
    // A second click right after plays it, hero skipped.
    for frames in mouse_click(at) {
        rig.frame(frames);
    }
    rig.assert_played("onboarding");
}

#[test]
fn a_slow_second_click_does_not_play() {
    let desktop = Screen { pixels: vec2(1920.0, 1080.0), scale: 1.0, insets: [0.0; 4] };
    let mut rig = Rig::new(desktop, false);
    rig.settle();
    let at = rig.rect("First Light").center();
    for frames in mouse_click(at) {
        rig.frame(frames);
    }
    for _ in 0..90 {
        rig.frame(vec![]);
    }
    for frames in mouse_click(at) {
        rig.frame(frames);
    }
    assert!(rig.actions.is_empty());
}

#[test]
fn the_show_every_trial_switch_adds_cards_and_turns_back_off_cleanly() {
    let desktop = Screen { pixels: vec2(1920.0, 1080.0), scale: 1.0, insets: [0.0; 4] };
    let mut rig = Rig::new(desktop, false);
    rig.settle();
    let view = |rig: &Rig| -> Vec<Vec<&'static str>> {
        rig.gallery.built.as_ref().unwrap().iter().map(|r| r.cards.iter().map(|c| c.token).collect()).collect()
    };
    let before = view(&rig);
    let count = |rig: &Rig| rig.gallery.built.as_ref().unwrap().iter().map(|r| r.cards.len()).sum::<usize>();
    let hidden = count(&rig);
    let at = rig.rect("Show every trial").center();
    for frames in mouse_click(at) {
        rig.frame(frames);
    }
    rig.settle();
    assert!(count(&rig) > hidden, "every trial is listed");
    assert!(rig.gallery.built.as_ref().unwrap().iter().all(|r| r.hints.is_empty()));
    let at = rig.rect("Show every trial").center();
    for frames in mouse_click(at) {
        rig.frame(frames);
    }
    rig.settle();
    assert_eq!(view(&rig), before, "off restores the child's view exactly");
    assert_eq!(rig.gallery.bests, fixture_bests("started"), "bests untouched");
}

#[test]
fn desktop_keeps_full_art_and_enter_opens_before_it_plays() {
    let mut rig = Rig::new(
        Screen {
            pixels: vec2(1920.0, 1080.0),
            scale: 1.0,
            insets: [0.0; 4],
        },
        false,
    );
    rig.settle();
    rig.press(Key::ArrowRight);
    rig.press(Key::Enter);
    assert!(rig.actions.is_empty());
    // The full picture keeps its own column; the words sit beside it.
    assert!(rig.rect("Quarry Run").left() > ui_safe_area::rect(&rig.ctx).center().x - 20.0);
    rig.press(Key::Enter);
    rig.assert_played("mine");
}

#[test]
fn island_doorway_has_only_play_without_stealing_focus() {
    let card = crate::trials_gallery::card_for("onboarding", &TrialBests::default()).unwrap();
    for screen in [PHONE, TABLET, SHORT, PORTRAIT] {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, true);
        let mut touch = crate::touch_input::TouchInput::new();
        let [l, t, r, b] = screen.insets;
        let usable = Rect::from_min_max(pos2(l, t), screen.pixels.to_pos2() - vec2(r, b));
        touch.set_safe_rect(usable, screen.scale);
        touch.set_doorway_card(true);
        let mut frame = |events: Vec<Event>| {
            // As in winit, the very same finger reaches both egui in points
            // and the game controls in physical pixels.
            for event in &events {
                if let Event::Touch { phase, pos, .. } = event {
                    let at = pos.to_vec2() * screen.scale;
                    match phase {
                        egui::TouchPhase::Start => touch.on_touch_start(1, at.x, at.y),
                        egui::TouchPhase::Move => touch.on_touch_move(1, at.x, at.y),
                        egui::TouchPhase::End => touch.on_touch_end(1),
                        egui::TouchPhase::Cancel => touch.release_all(),
                    }
                }
            }
            let intent = touch.to_intent();
            assert_eq!(touch.look_delta(), (0.0, 0.0));
            assert_eq!((intent.move_forward, intent.move_right), (0.0, 0.0));
            assert!(!intent.break_block && !intent.place_block && !intent.use_held);
            assert!(!intent.sneak && !intent.jump_held && !intent.toggle_inventory);
            assert!(intent.hotbar_select.is_none() && !intent.swap_hands);
            ctx.begin_pass(screen.input(events));
            let played = crate::trials_island_ui::draw_card(&ctx, &card, None, true);
            crate::touch_input::draw_touch_overlay(&ctx, &touch);
            touch.end_frame();
            (played, ctx.end_pass())
        };
        for _ in 0..8 {
            assert!(!frame(vec![]).0);
        }
        let (played, out) = frame(vec![]);
        assert!(!played && ctx.memory(|m| m.focused()).is_none());
        assert!(visible(&out, "How it works").is_none() && visible(&out, "First Light").is_some());
        let play = visible(&out, "Play").unwrap();
        let area = crate::touch_input::doorway_area(ctx.content_rect());
        assert!(area.contains_rect(play));
        let close = visible(&out, "Use the stick to step back out and close this.").unwrap();
        assert!(area.contains_rect(close));
        let at = play.center() - vec2(0.0, 60.0);
        for events in touch_events::drag(at, at - vec2(0.0, 96.0), 10) {
            assert!(!frame(events).0);
        }
        let (_, after) = frame(vec![]);
        if screen.pixels == SHORT.pixels {
            assert!(visible(&after, "First Light").is_none(), "drag scrolls the brief");
        }
        assert!(visible(&after, "Play").unwrap().center().distance(play.center()) < 1.0);
        for events in touch_events::drag(at, play.center(), 8) {
            assert!(!frame(events).0, "releasing a drag over Play does not launch");
        }
        // The right half of the button sits over gameplay controls on a phone.
        let mut starts = 0;
        for events in touch_events::tap(play.center() + vec2(96.0, 0.0)) {
            starts += usize::from(frame(events).0);
        }
        assert_eq!(starts, 1);
        assert!(frame(vec![key(Key::Enter, true)]).0);
    }
}

// ---------------------------------------------------------------------------
// The art pass (review §3 M9, §7 S3 and S8, §8 S9)
// ---------------------------------------------------------------------------

fn desktop(w: f32, h: f32) -> Screen {
    Screen { pixels: vec2(w, h), scale: 1.0, insets: [0.0; 4] }
}

/// A rig whose shelves hold every trial (as with "Show every trial" on).
fn every(screen: Screen, touch: bool) -> Rig {
    let mut rig = Rig::new(screen, touch);
    rig.gallery.built = Some(crate::trials_gallery::build_rows_with(&fixture_bests("started"), true));
    rig
}

fn card_of<'a>(rig: &'a Rig, token: &str) -> &'a Card {
    rig.gallery.built.as_ref().unwrap().iter().flat_map(|r| &r.cards).find(|c| c.token == token).unwrap()
}

#[test]
fn a_desktop_card_shows_picture_title_premise_and_play_without_scrolling() {
    for screen in [desktop(1280.0, 800.0), desktop(1024.0, 768.0), desktop(1920.0, 1080.0), desktop(860.0, 700.0)] {
        for token in ["generator", "onboarding", "cook-three", "craft", "wind-turbine"] {
            let mut rig = every(screen, false);
            rig.show(token);
            let title = card_of(&rig, token).title.clone();
            let premise = card_of(&rig, token).premise.clone();
            let play = rig.rect("Play");
            let help = rig.rect("How it works");
            rig.rect(&title);
            if screen.pixels.x > 900.0 {
                rig.rect(&premise);
            }
            assert!((play.center().y - help.center().y).abs() < 2.0, "Play and How it works share the footer");
            let id = rig.ctx.memory(|m| m.focused()).expect("Play has keyboard focus");
            let button = rig.ctx.read_response(id).unwrap().interact_rect;
            assert!(button.contains(play.center()) && (button.height() - 52.0).abs() < 0.5, "{button:?}");
            assert!(ui_safe_area::rect(&rig.ctx).bottom() - button.bottom() <= 30.0, "Play sits at the foot");
            // Scrolling the words leaves Play where it is.
            let over = pos2(ui_safe_area::rect(&rig.ctx).center().x, play.top() - 120.0);
            rig.frame(vec![Event::PointerMoved(over), Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -400.0),
                phase: egui::TouchPhase::Move,
                modifiers: Default::default(),
            }]);
            rig.settle();
            assert!(play.center().distance(rig.rect("Play").center()) < 1.0, "Play stays put");
            assert!(rig.actions.is_empty(), "{token} at {:?}", screen.pixels);
        }
    }
}

/// A race's card in a narrow desktop window (a browser 480 to 640 points
/// wide): Play, How it works and both ghost links are whole, never clipped off
/// the footer's row (review 2, N9).
#[test]
fn a_narrow_desktop_window_keeps_a_races_ghost_links_whole() {
    for w in [500.0, 560.0, 620.0, 700.0, 1280.0] {
        let mut rig = every(desktop(w, 800.0), false);
        // A best, so both ghost links show.
        for card in rig.gallery.built.as_mut().unwrap().iter_mut().flat_map(|r| &mut r.cards) {
            if card.race_id == Some("sprint") {
                card.best_ticks = Some(1200);
            }
        }
        rig.show("race:sprint");
        for label in ["Play", "How it works", "Export ghost", "Import ghost"] {
            rig.rect(label);
        }
    }
}

#[test]
fn the_wide_desktop_card_is_two_columns_no_wider_than_920() {
    let mut rig = every(desktop(1920.0, 1080.0), false);
    rig.show("generator");
    let title = rig.rect("Power Plant");
    let safe = ui_safe_area::rect(&rig.ctx);
    // 920 points, centred: a 420-point picture, a 40-point gap, then the words.
    assert!((title.left() - safe.center().x).abs() < 6.0, "{title:?} in {safe:?}");
    assert!(title.top() < safe.top() + 120.0, "the title is at the top of its column");
    let id = rig.ctx.memory(|m| m.focused()).expect("Play has keyboard focus");
    let play = rig.ctx.read_response(id).unwrap().interact_rect;
    assert!((play.left() - (safe.center().x - 460.0)).abs() < 6.0, "Play lines up with the picture: {play:?}");
}

#[test]
fn a_route_list_reads_ways_to_finish() {
    let mut rig = every(desktop(1280.0, 800.0), false);
    rig.show("generator");
    rig.rect(hero::WAYS_HEADING);
    assert!(visible(&rig.out, "Pick a way:").is_none());
}

/// Only the cards on screen are painted: with every trial on the shelves, no
/// card's title is drawn far outside the view it is clipped to (review 2, N10).
#[test]
fn only_the_cards_on_screen_are_painted() {
    for screen in [desktop(1280.0, 800.0), PHONE] {
        let mut rig = every(screen, screen.scale == 3.0);
        rig.settle();
        let titles: Vec<String> =
            rig.gallery.built.as_ref().unwrap().iter().flat_map(|r| &r.cards).map(|c| c.title.clone()).collect();
        fn walk(shape: &Shape, clip: Rect, titles: &[String], painted: &mut Vec<(Rect, Rect)>) {
            match shape {
                Shape::Text(t) if titles.iter().any(|x| *x == t.galley.text()) => {
                    painted.push((t.galley.rect.translate(t.pos.to_vec2()), clip));
                }
                Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, titles, painted)),
                _ => {}
            }
        }
        let mut painted = Vec::new();
        for s in &rig.out.shapes {
            walk(&s.shape, s.clip_rect, &titles, &mut painted);
        }
        assert!(!painted.is_empty(), "the cards in view are painted");
        assert!(painted.len() < titles.len(), "{} of {} cards painted", painted.len(), titles.len());
        for (rect, clip) in painted {
            assert!(clip.expand(400.0).intersects(rect), "a card painted far off screen at {rect:?}, view {clip:?}");
        }
    }
}

/// Every whole, unclipped copy of `text`, top first.
fn all_visible(out: &egui::FullOutput, text: &str) -> Vec<Rect> {
    fn walk(shape: &Shape, clip: Rect, text: &str, found: &mut Vec<Rect>) {
        match shape {
            Shape::Text(t) if t.galley.text() == text => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                if clip.expand(1.0).contains_rect(rect) {
                    found.push(rect);
                }
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, text, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for s in &out.shapes {
        walk(&s.shape, s.clip_rect, text, &mut found);
    }
    found.sort_by(|a, b| a.top().total_cmp(&b.top()));
    found
}

/// Tap the first shelf's chevron.
fn tap_top(rig: &mut Rig, text: &str) {
    let at = all_visible(&rig.out, text).first().copied().unwrap_or_else(|| panic!("no {text:?}")).center();
    rig.finger(touch_events::tap(at));
}

fn row_titles(rig: &Rig, row: usize) -> Vec<String> {
    rig.gallery.built.as_ref().unwrap()[row].cards.iter().map(|c| c.title.clone()).collect()
}

#[test]
fn a_phone_shelf_shows_two_whole_cards_and_its_chevrons_page_along() {
    let mut rig = every(PORTRAIT, true);
    rig.settle();
    rig.settle();
    let titles = row_titles(&rig, 0);
    assert!(titles.len() > 4);
    let a = rig.rect(&titles[0]);
    let b = rig.rect(&titles[1]);
    assert!(visible(&rig.out, &titles[2]).is_none(), "the third card waits off the edge, not half shown");
    let size = shelves::CardSize::for_width(ui_safe_area::rect(&rig.ctx).width() - 16.0);
    assert!(size.w >= 120.0 && size.art_h >= 64.0, "{size:?}");
    assert!(b.left() > a.right());
    // The chevron pages on by two cards: the next two are whole, the first two gone.
    tap_top(&mut rig, "\u{203A}");
    rig.settle();
    rig.rect(&titles[2]);
    rig.rect(&titles[3]);
    assert!(visible(&rig.out, &titles[0]).is_none() && visible(&rig.out, &titles[1]).is_none());
    assert_eq!(rig.gallery.focus, (0, 2));
    tap_top(&mut rig, "\u{2039}");
    rig.settle();
    rig.rect(&titles[0]);
    rig.rect(&titles[1]);
    assert!(rig.actions.is_empty() && rig.gallery.hero.is_none());
}

#[test]
fn every_card_comes_fully_into_view_on_a_phone_and_a_tablet() {
    for screen in [PORTRAIT, PHONE, TABLET] {
        let mut rig = Rig::new(screen, true);
        rig.settle();
        let rows: Vec<Vec<String>> =
            (0..rig.gallery.row_lens().len()).map(|r| row_titles(&rig, r)).collect();
        for (r, titles) in rows.iter().enumerate() {
            if titles.is_empty() {
                continue;
            }
            for (c, title) in titles.iter().enumerate() {
                rig.gallery.focus_card(r, c);
                for _ in 0..40 {
                    rig.frame(vec![]);
                }
                assert!(visible(&rig.out, title).is_some(), "{title:?} (row {r}, card {c}) at {:?}", screen.pixels);
            }
        }
    }
}

#[test]
fn the_home_tile_has_six_equal_bands_and_crisp_emblems() {
    for (size, min_strip, min_emblem) in [(vec2(358.0, 180.0), 56.0, 24.0), (vec2(492.0, 300.0), 120.0, 32.0)] {
        let rect = Rect::from_min_size(Pos2::ZERO, size);
        let bands = tile::band_rects(rect, 1.0);
        assert_eq!(bands.len(), 6);
        let inner = rect.shrink(12.0);
        assert!((bands[5].right() - inner.right()).abs() < 0.01, "the last band ends at the inset");
        for pair in bands.windows(2) {
            assert!((pair[0].width() - pair[1].width()).abs() < 0.01);
            assert!((pair[1].left() - pair[0].right() - 6.0).abs() < 0.01);
        }
        assert!(bands[0].height() >= min_strip, "{size:?}: {}", bands[0].height());
        let side = tile::band_emblem_side(bands[0]);
        assert!(side >= min_emblem && side <= bands[0].width(), "{size:?}: {side}");
        assert!(side % 8.0 == 0.0, "{side} keeps whole pixels");
    }
}

#[test]
fn the_j_board_is_a_centred_panel_with_big_start_buttons() {
    let bests = crate::trials_gallery::fixture_bests("several");
    let rows: Vec<crate::challenge_board_ui::ChallengeRow> = crate::trials_gallery::board_rows(&bests, true)
        .into_iter()
        .map(|(name, display, _)| crate::challenge_board_ui::ChallengeRow { name, display })
        .collect();
    let keys = crate::keybindings::Bindings::default();
    for screen in [desktop(1280.0, 800.0), desktop(390.0, 844.0), PHONE] {
        let ctx = egui::Context::default();
        crate::egui_integration::configure_style_for(&ctx, false);
        let mut out = egui::FullOutput::default();
        // Past the window's fade-in, so its colours are its own.
        for _ in 0..16 {
            ctx.begin_pass(screen.input(vec![]));
            let _ = crate::challenge_board_ui::show_challenge_board(&ctx, &rows, None, &keys);
            out = ctx.end_pass();
        }
        let safe = ui_safe_area::rect(&ctx);
        let board = ctx.memory(|m| m.area_rect(egui::Id::new("challenge_board"))).expect("the board");
        assert!(board.width() <= 520.0 + 1.0, "{board:?}");
        assert!(safe.shrink(15.0).contains_rect(board), "{board:?} in {safe:?}");
        assert!((board.center().x - safe.center().x).abs() < 2.0, "centred");
        assert!(board.height() > safe.height() - 60.0, "a long list uses the height: {board:?} in {safe:?}");
        let first = visible(&out, &rows[0].display).expect("the first row's title");
        assert!(board.contains_rect(first));
        let start = visible(&out, "Start").expect("a Start button");
        assert!(board.contains_rect(start));
        let mut starts = 0;
        // Every drawn Start control is at least 76 x 40.
        // Every Start label sits in a button frame of at least 76 x 40.
        fn frames(shape: &Shape, found: &mut Vec<Rect>) {
            match shape {
                Shape::Rect(r) => found.push(r.rect),
                Shape::Vec(v) => v.iter().for_each(|s| frames(s, found)),
                _ => {}
            }
        }
        let mut rects = Vec::new();
        for shape in &out.shapes {
            frames(&shape.shape, &mut rects);
        }
        for label in all_visible(&out, "Start").into_iter().filter(|r| board.contains_rect(*r)) {
            let frame = rects
                .iter()
                .filter(|r| r.contains_rect(label) && r.width() < 200.0)
                .max_by(|a, b| a.area().total_cmp(&b.area()))
                .unwrap_or_else(|| panic!("no frame round Start at {label:?}"));
            assert!(frame.width() >= 76.0 - 0.5 && frame.height() >= 40.0 - 0.5, "{frame:?}");
            assert!((frame.center().x - label.center().x).abs() < 2.0, "Start is centred in its button");
            starts += 1;
        }
        assert!(starts >= 2, "Start buttons drawn: {starts}");
    }
}

#[test]
fn a_finished_card_keeps_its_cover_with_a_small_postcard_inset() {
    let art = Rect::from_min_size(pos2(10.0, 10.0), vec2(CARD_W, ART_H));
    let inset = postcard_inset_rect(art);
    assert_eq!(inset.size(), vec2(54.0, 32.0));
    assert!(art.shrink(4.0).contains_rect(inset));
    assert!(inset.center().x < art.center().x && inset.center().y > art.center().y, "bottom left, clear of the done mark");
}
