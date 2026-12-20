//! The Settings panel and the pause menu on a phone, drawn headless (egui is pure CPU): on a
//! compact screen every button that leaves them (Back, Resume, Save, Save and Quit, Quit
//! Without Saving, the confirm prompts, a Trial's buttons) is on the screen without
//! scrolling, and the rest of each panel is reachable by scrolling. A tall window keeps the
//! old layout.
use super::keeps_dialog_tests::{placed, texts};
use super::*;
use crate::egui_integration::touch_events;

const PIXEL_PORTRAIT: egui::Vec2 = egui::vec2(412.0, 915.0);
const SMALL_PORTRAIT: egui::Vec2 = egui::vec2(360.0, 640.0);
const PIXEL_LANDSCAPE: egui::Vec2 = egui::vec2(914.0, 411.0);
const SMALL_LANDSCAPE: egui::Vec2 = egui::vec2(640.0, 360.0);
const PHONES: [egui::Vec2; 4] = [PIXEL_PORTRAIT, SMALL_PORTRAIT, PIXEL_LANDSCAPE, SMALL_LANDSCAPE];
const DESKTOP: egui::Vec2 = egui::vec2(1280.0, 900.0);
/// A OnePlus 8T (2400 x 1080 physical) as the 0.2.37 device test saw it: 3.0 points per pixel.
const ONEPLUS_LANDSCAPE: egui::Vec2 = egui::vec2(800.0, 360.0);
/// Every phone size, with the one the device test failed on.
const TOUCH_PHONES: [egui::Vec2; 5] = [PIXEL_PORTRAIT, SMALL_PORTRAIT, PIXEL_LANDSCAPE, SMALL_LANDSCAPE, ONEPLUS_LANDSCAPE];
/// What the pause menu scrolls (everything but the buttons that leave it).
const REST_LABELS: [&str; 7] = ["Peaceful", "Hard", "Controls", "Settings", "Your look", "Performance", "Switch to Creative"];

/// The compact layout, forced on: on Android it is always on, whatever the height (a Pixel in
/// portrait is 412 x 915 points), but a Linux test only gets it under 620 points tall.
fn force_compact(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("test-force-compact-dialog"), on));
}

fn screen_of(size: egui::Vec2) -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, size)
}

/// Drawn whole, inside the visible area of whatever clips it, inside the screen.
fn on_screen(output: &egui::FullOutput, size: egui::Vec2, label: &str) -> bool {
    match placed(output, label) {
        Some((text, clip)) => clip.contains_rect(text) && screen_of(size).contains_rect(text) && screen_of(size).contains_rect(clip),
        None => false,
    }
}

fn wheel(at: egui::Pos2, dy: f32) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(at),
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, modifiers: Default::default() },
    ]
}

fn tap_events(at: egui::Pos2) -> [Vec<egui::Event>; 3] {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]]
}

// ---- Settings ------------------------------------------------------------------------------

struct SettingsRig {
    ctx: egui::Context,
    size: egui::Vec2,
    touch_controls: bool,
    trial: bool,
    state: SettingsPanelState,
    gfx: crate::graphics_settings::GraphicsSettings,
    action: SettingsPanelAction,
    /// Whether any frame reported a changed dial (what the game persists to disk).
    changed_seen: bool,
    output: egui::FullOutput,
}

/// A context styled exactly as the phone's is: thumb-sized rows and spacing (the stock
/// `Context::default()` the first tests used is mouse-sized, and fits where the phone does not).
fn phone_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    crate::egui_integration::configure_style_for(&ctx, true);
    ctx
}

impl SettingsRig {
    fn new(size: egui::Vec2, compact: Option<bool>) -> SettingsRig {
        SettingsRig::build(egui::Context::default(), size, compact, false, false)
    }

    /// The Settings panel as a phone draws it: the touch style, compact layout.
    fn phone(size: egui::Vec2) -> SettingsRig {
        SettingsRig::build(phone_ctx(), size, Some(true), true, false)
    }

    fn build(ctx: egui::Context, size: egui::Vec2, compact: Option<bool>, touch_controls: bool, trial: bool) -> SettingsRig {
        if let Some(on) = compact {
            force_compact(&ctx, on);
        }
        let mut rig = SettingsRig {
            ctx, size, touch_controls, trial, state: SettingsPanelState { open: true, ..Default::default() },
            gfx: Default::default(), action: SettingsPanelAction::None, changed_seen: false, output: Default::default(),
        };
        for _ in 0..6 {
            rig.frame(vec![]);
        }
        rig
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput { screen_rect: Some(screen_of(self.size)), events, ..Default::default() };
        let (state, gfx, action) = (&mut self.state, &mut self.gfx, &mut self.action);
        self.output = self.ctx.run(input, |ctx| {
            *action = draw_settings_panel(ctx, state, gfx, self.touch_controls, self.trial);
        });
        if self.action == SettingsPanelAction::Changed {
            self.changed_seen = true;
        }
    }

    /// Play a finger gesture (one entry per frame), then let the panel settle.
    fn play(&mut self, frames: Vec<Vec<egui::Event>>) {
        for events in frames {
            self.frame(events);
        }
        for _ in 0..40 {
            self.frame(vec![]);
        }
    }

    /// Where a text sits (its top), to tell whether the panel scrolled.
    fn top(&self, label: &str) -> f32 {
        placed(&self.output, label).unwrap_or_else(|| panic!("no {label:?} on screen: {:?}", texts(&self.output))).0.top()
    }

    fn on_screen(&self, label: &str) -> bool {
        on_screen(&self.output, self.size, label)
    }

    /// The Window's own rectangle.
    fn window(&self) -> egui::Rect {
        self.ctx.memory(|m| m.area_rect(egui::Id::new("Settings"))).expect("the Settings window was not drawn")
    }

    fn scroll_to_end(&mut self) {
        let at = self.size.to_pos2() * 0.5;
        for _ in 0..40 {
            self.frame(wheel(at, -400.0));
        }
        self.frame(vec![]);
    }

    fn tap(&mut self, label: &str) {
        let at = placed(&self.output, label).unwrap_or_else(|| panic!("no {label:?} on screen: {:?}", texts(&self.output))).0.center();
        for events in tap_events(at) {
            self.frame(events);
        }
        self.frame(vec![]);
    }
}

#[test]
fn left_handed_controls_are_touch_only_and_reachable_without_scrolling() {
    let label = "Left-handed controls";
    for size in [SMALL_PORTRAIT, egui::vec2(580.0, 320.0), ONEPLUS_LANDSCAPE, egui::vec2(768.0, 576.0)] {
        assert!(!SettingsRig::new(size, Some(true)).on_screen(label));
        let mut rig = SettingsRig::phone(size);
        let original = rig.gfx.clone();
        for enabled in [true, false] {
            assert!(rig.on_screen(label) && rig.on_screen("Back"), "{size:?}");
            rig.changed_seen = false;
            let point = placed(&rig.output, label).unwrap().0.center();
            rig.play(touch_events::tap(point));
            assert!(rig.changed_seen, "no persistence action at {size:?}");
            assert_eq!(rig.gfx.left_handed_touch, enabled);
        }
        assert_eq!(rig.gfx, original);
    }
}

#[path = "menu_motion_tests.rs"]
mod motion_tests;

#[test]
fn settings_back_is_on_screen_with_no_scrolling_on_every_phone_size() {
    for size in PHONES {
        let rig = SettingsRig::new(size, Some(true));
        assert!(rig.on_screen("Back"), "Back is not on the {size:?} screen: {:?}", texts(&rig.output));
        assert!(rig.on_screen("Settings"), "the title is not on the {size:?} screen");
        assert!(rig.on_screen(&format!("Preset: {}", rig.gfx.preset().label())), "the first line is not on screen at {size:?}");
        let window = rig.window();
        assert!(screen_of(size).contains_rect(window), "the Settings window {window:?} is not inside the {size:?} screen");
    }
}

#[test]
fn the_last_setting_scrolls_into_view_on_every_phone_size() {
    let last = crate::menu::version_line();
    for size in PHONES {
        let mut rig = SettingsRig::new(size, Some(true));
        assert!(!rig.on_screen(&last), "the last line is on the {size:?} screen before any scrolling: nothing would scroll");
        rig.scroll_to_end();
        assert!(rig.on_screen(&last), "the last line did not scroll into view at {size:?}: {:?}", texts(&rig.output));
        assert!(rig.on_screen("Back"), "Back left the screen when scrolled at {size:?}");
        assert!(screen_of(size).contains_rect(rig.window()), "the window left the {size:?} screen when scrolled");
    }
}

#[test]
fn the_pinned_back_closes_the_panel_on_a_phone() {
    let mut rig = SettingsRig::new(SMALL_PORTRAIT, Some(true));
    rig.scroll_to_end();
    rig.action = SettingsPanelAction::None;
    let at = placed(&rig.output, "Back").unwrap().0.center();
    let mut seen = SettingsPanelAction::None;
    for events in tap_events(at) {
        rig.frame(events);
        if rig.action == SettingsPanelAction::Back {
            seen = SettingsPanelAction::Back;
        }
    }
    assert_eq!(seen, SettingsPanelAction::Back);
}

#[test]
fn a_dial_still_changes_in_the_scrolling_panel() {
    let mut rig = SettingsRig::new(PIXEL_PORTRAIT, Some(true));
    let before = rig.gfx.fog;
    rig.tap("Fog");
    assert_ne!(rig.gfx.fog, before, "tapping Fog in the scrolling panel changed nothing");
}

#[test]
fn a_tall_window_keeps_the_settings_panel_unscrolled() {
    // Forced off at a phone size, and a tall desktop window: no scroll area, the version
    // line is drawn at once (the panel is as tall as its content).
    let last = crate::menu::version_line();
    // Allow the extra mix sliders, audio quality row and help text.
    let rig = SettingsRig::new(egui::vec2(1280.0, 1680.0), None);
    assert!(rig.on_screen(&last) && rig.on_screen("Back"), "{:?}", texts(&rig.output));
    let content = SettingsRig::new(egui::vec2(1280.0, 1680.0), Some(false)).window();
    assert_eq!(rig.window(), content);
    let forced = SettingsRig::new(PIXEL_PORTRAIT, Some(false));
    // Its content is taller than a phone, but the dials scroll now: the panel stays inside the screen.
    assert!(screen_of(PIXEL_PORTRAIT).contains_rect(forced.window()), "the uncompact panel runs off the phone: {:?}", forced.window());
    assert!(forced.on_screen("Back"), "{:?}", texts(&forced.output));
}

#[test]
fn trial_audio_quality_can_be_changed_by_touch() {
    for size in [SMALL_PORTRAIT, SMALL_LANDSCAPE] {
        let mut rig = SettingsRig::build(phone_ctx(), size, Some(true), true, true);
        rig.scroll_to_end();
        for (label, quality) in [("Lightweight", 0), ("Ultra", 2), ("Standard", 1)] {
            assert!(rig.on_screen(label), "{label} clipped at {size:?}");
            let point = placed(&rig.output, label).unwrap().0.center();
            let mut expected = rig.gfx.clone();
            expected.audio_quality = quality;
            rig.changed_seen = false;
            rig.play(touch_events::tap(point));
            assert!(rig.changed_seen, "missing persistence action at {size:?}");
            assert_eq!(rig.gfx, expected, "{size:?}");
        }
        assert!(rig.on_screen("Back"));
    }
}

#[test]
fn trial_music_slider_responds_to_touch_without_changing_the_rest_of_the_mix() {
    for size in [SMALL_PORTRAIT, SMALL_LANDSCAPE] {
        let mut rig = SettingsRig::build(phone_ctx(), size, Some(true), true, true);
        settings_reach(&mut rig, "Music");
        let y = row_y(&rig, "Music");
        let original = rig.gfx.clone();
        rig.play(touch_events::tap(egui::pos2(rail_x(&rig, 30.0), y)));
        assert!(rig.changed_seen && rig.gfx.music_volume < original.music_volume, "{size:?}");
        let mut expected = original;
        expected.music_volume = rig.gfx.music_volume;
        assert_eq!(rig.gfx, expected);
        assert!(rig.on_screen("Back"));
    }
}

#[test]
fn trial_audio_slider_supports_keyboard_and_controller_direction_keys() {
    let mut rig = SettingsRig::build(egui::Context::default(), DESKTOP, Some(false), false, true);
    // Use the same directional key events as gamepad navigation.
    let press = |key| {
        [true, false].into_iter().map(|pressed| egui::Event::Key {
            key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
        }).collect()
    };
    let mut found_music = false;
    for _ in 0..24 {
        rig.frame(press(egui::Key::Tab));
        if rig.output.platform_output.events.iter().any(|event| matches!(
            event, egui::output::OutputEvent::FocusGained(info)
                if info.typ == egui::WidgetType::Slider && info.label.as_deref() == Some("Music")
        )) {
            found_music = true;
            break;
        }
    }
    assert!(found_music, "music slider did not take keyboard focus");
    rig.changed_seen = false;
    let original = rig.gfx.clone();
    rig.frame(vec![]);
    rig.frame(press(egui::Key::ArrowLeft));
    assert!(rig.changed_seen);
    assert!(rig.gfx.music_volume < original.music_volume);
    let mut expected = original;
    expected.music_volume = rig.gfx.music_volume;
    assert_eq!(rig.gfx, expected);
}

/// Desktop window sizes, from just over the compact threshold up to a big monitor.
const DESKTOP_SIZES: [egui::Vec2; 5] = [
    egui::vec2(1280.0, 640.0),
    egui::vec2(1280.0, 720.0),
    egui::vec2(1366.0, 768.0),
    egui::vec2(1600.0, 900.0),
    egui::vec2(1920.0, 1080.0),
];

#[test]
fn the_settings_scroll_height_leaves_room_for_the_rest_of_the_panel_at_every_size() {
    for compact in [true, false] {
        let mut last = 0.0_f32;
        for h in [100.0_f32, 300.0, 640.0, 768.0, 1080.0, 1440.0] {
            let cap = settings_scroll_height(h, compact);
            assert!(cap >= 120.0, "never under 120: {cap} at {h}");
            if h >= 400.0 {
                assert!(cap < h, "the scroll area {cap} must be shorter than the window {h}");
            }
            assert!(cap >= last, "a taller window never gets a shorter scroll area");
            last = cap;
        }
    }
    // The pause menu and relays rule: a margin under the body, and a floor.
    assert_eq!(dialog_scroll_cap(500.0, 60.0), 492.0);
    assert_eq!(dialog_scroll_cap(20.0, 60.0), 60.0);
}

#[test]
fn settings_scrolls_and_keeps_back_reachable_on_a_desktop_window_of_every_size() {
    let last = crate::menu::version_line();
    for size in DESKTOP_SIZES {
        let mut rig = SettingsRig::new(size, None);
        assert!(screen_of(size).contains_rect(rig.window()), "the Settings window {:?} runs off the {size:?} screen", rig.window());
        assert!(rig.on_screen("Large guide text"), "comfort options must be visible at {size:?}");
        assert!(rig.on_screen("Back"), "Back is not on the {size:?} screen: {:?}", texts(&rig.output));
        rig.scroll_to_end();
        assert!(rig.on_screen(&last), "the last line did not scroll into view at {size:?}: {:?}", texts(&rig.output));
        assert!(rig.on_screen("Back"), "Back left the screen when scrolled at {size:?}");
        assert!(screen_of(size).contains_rect(rig.window()), "the window left the {size:?} screen when scrolled");
    }
}

#[test]
fn settings_with_the_controls_page_open_still_fits_a_desktop_window() {
    let size = egui::vec2(1366.0, 768.0);
    let mut rig = SettingsRig::new(size, None);
    // The Controls header is partway down the dials: scroll until it is in view.
    for _ in 0..60 {
        if rig.on_screen("Controls") {
            break;
        }
        rig.frame(wheel(rig.size.to_pos2() * 0.5, -60.0));
    }
    rig.frame(vec![]);
    rig.tap("Controls");
    assert!(screen_of(size).contains_rect(rig.window()), "{:?}", rig.window());
    rig.scroll_to_end();
    assert!(rig.on_screen("Back"));
    assert!(screen_of(size).contains_rect(rig.window()), "{:?}", rig.window());
}

// ---- Pause menu ----------------------------------------------------------------------------

struct PauseRig {
    ctx: egui::Context,
    size: egui::Vec2,
    confirm_quit: bool,
    confirm_creative: bool,
    difficulty: String,
    is_trial: bool,
    size_notice: Option<String>,
    clicked: i32,
    output: egui::FullOutput,
}

impl PauseRig {
    fn new(size: egui::Vec2, is_trial: bool) -> PauseRig {
        PauseRig::with(size, is_trial, true)
    }

    /// The pause menu as a phone draws it: the touch style, compact layout.
    fn phone(size: egui::Vec2, is_trial: bool) -> PauseRig {
        PauseRig::build(phone_ctx(), size, is_trial, true)
    }

    fn with(size: egui::Vec2, is_trial: bool, compact: bool) -> PauseRig {
        PauseRig::build(egui::Context::default(), size, is_trial, compact)
    }

    fn build(ctx: egui::Context, size: egui::Vec2, is_trial: bool, compact: bool) -> PauseRig {
        force_compact(&ctx, compact);
        let mut rig = PauseRig { ctx, size, confirm_quit: false, confirm_creative: false, difficulty: "normal".into(), is_trial, size_notice: None, clicked: -1, output: Default::default() };
        for _ in 0..4 {
            rig.frame(vec![]);
        }
        rig
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput { screen_rect: Some(screen_of(self.size)), events, ..Default::default() };
        let mut clicked = -1;
        let (cq, cc, diff, trial) = (&mut self.confirm_quit, &mut self.confirm_creative, &mut self.difficulty, self.is_trial);
        self.output = self.ctx.run(input, |ctx| {
            clicked = draw_pause_menu(ctx, "The Workshop", cq, cc, diff, false, false, 1, trial, None, self.size_notice.as_deref(), None);
        });
        if clicked != -1 {
            self.clicked = clicked;
        }
    }

    fn on_screen(&self, label: &str) -> bool {
        on_screen(&self.output, self.size, label)
    }

    /// Where a thumb can rest on the scrolling controls: the lowest of them on screen (they
    /// sit under the buttons that leave on a narrow phone, and beside them on a wide one).
    fn rest_point(&self) -> egui::Pos2 {
        REST_LABELS
            .iter()
            .filter(|l| self.on_screen(l))
            .map(|l| placed(&self.output, l).unwrap().0.center())
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or(egui::pos2(self.size.x * 0.5, self.size.y - 20.0))
    }

    fn scroll_to_end(&mut self) {
        for _ in 0..40 {
            let at = self.rest_point();
            self.frame(wheel(at, -400.0));
        }
        self.frame(vec![]);
    }

    /// Swipe up a little at a time until `label` is on screen (a small scroll area shows one
    /// row or two at once).
    fn reveal(&mut self, label: &str) {
        for _ in 0..80 {
            let at = self.rest_point();
            // Let the scroll settle (egui eases it) before looking.
            for _ in 0..12 {
                self.frame(vec![]);
            }
            if self.on_screen(label) {
                return;
            }
            self.frame(wheel(at, -30.0));
        }
        panic!("{label:?} never scrolled into view at {:?}: {:?}", self.size, texts(&self.output));
    }

    /// Play a finger gesture (one entry per frame), then let the menu settle (egui flings).
    fn play(&mut self, frames: Vec<Vec<egui::Event>>) {
        for events in frames {
            self.frame(events);
        }
        for _ in 0..40 {
            self.frame(vec![]);
        }
    }

    /// Reach `label` the way a thumb does: drag over whatever button or label is on screen,
    /// up when the label is further down the menu than anything showing, down when it is
    /// further up, until it shows.
    fn reveal_by_touch(&mut self, label: &str) {
        let order = |l: &str| REST_LABELS.iter().position(|r| *r == l).unwrap_or_else(|| panic!("{l:?} is not a scrolling control"));
        let target = order(label);
        for _ in 0..40 {
            if self.on_screen(label) {
                return;
            }
            let shown: Vec<usize> = REST_LABELS.iter().filter(|l| self.on_screen(l)).map(|l| order(l)).collect();
            let down = shown.iter().min().is_some_and(|first| *first > target);
            let from = if down {
                // Over the highest control showing, dragging down.
                REST_LABELS.iter().filter(|l| self.on_screen(l)).map(|l| placed(&self.output, l).unwrap().0.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap()
            } else {
                self.rest_point()
            };
            let to = if down { egui::pos2(from.x, (from.y + 60.0).min(self.size.y - 4.0)) } else { egui::pos2(from.x, (from.y - 60.0).max(4.0)) };
            self.play(touch_events::drag(from, to, 8));
        }
        panic!("{label:?} never scrolled into view by touch at {:?}: {:?}", self.size, texts(&self.output));
    }

    /// A finger tap on the middle of `label`.
    fn touch_tap(&mut self, label: &str) {
        let at = placed(&self.output, label).unwrap_or_else(|| panic!("no {label:?} on screen: {:?}", texts(&self.output))).0.center();
        self.clicked = -1;
        self.play(touch_events::tap(at));
    }

    fn tap(&mut self, label: &str) {
        let at = placed(&self.output, label).unwrap_or_else(|| panic!("no {label:?} on screen: {:?}", texts(&self.output))).0.center();
        self.clicked = -1;
        for events in tap_events(at) {
            self.frame(events);
        }
        self.frame(vec![]);
    }
}

fn leave_labels() -> [String; 4] {
    ["Resume".to_string(), "Save".to_string(), "Save and Quit".to_string(), crate::world_exit::quit_no_save_label(None)]
}

#[test]
fn save_limit_guidance_wraps_without_displacing_retry_on_phones_and_tablets() {
    for size in [SMALL_LANDSCAPE, SMALL_PORTRAIT, egui::vec2(1024.0, 768.0)] {
        let mut rig = PauseRig::phone(size, false);
        let warning = crate::save_headroom::Notice::refused(&[]).message();
        rig.size_notice = Some(warning.clone());
        for _ in 0..4 {
            rig.frame(vec![]);
        }
        assert!(rig.on_screen(&warning), "warning clipped at {size:?}");
        for label in leave_labels() {
            assert!(rig.on_screen(&label), "{label:?} displaced at {size:?}");
        }
        rig.touch_tap("Save");
        assert_eq!(rig.clicked, PAUSE_SAVE);
    }
}

#[test]
fn pause_keeps_the_sky_behind_a_full_backdrop_and_marks_the_selected_difficulty() {
    for size in [ONEPLUS_LANDSCAPE, PIXEL_LANDSCAPE, egui::vec2(768.0, 552.0), DESKTOP] {
        let mut rig = PauseRig::new(size, false);
        for _ in 0..4 {
            rig.frame(Vec::new());
            assert!(rig.output.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Rect(r) if r.fill == PAUSE_SHADE
                    && r.rect.intersect(s.clip_rect).contains_rect(screen_of(size).shrink(1.0)))
            }), "the background shrank at {size:?}");
        }
        rig.reveal("Normal");
        let normal = placed(&rig.output, "Normal").unwrap().0;
        assert!(rig.output.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Rect(r) if r.rect.contains_rect(normal)
                && r.stroke == egui::Stroke::new(2.0_f32, brand::LANTERN))
        }), "no selection outline at {size:?}");
    }
}

#[test]
fn every_leave_button_of_the_pause_menu_is_on_screen_with_no_scrolling_on_every_phone_size() {
    for size in PHONES {
        let rig = PauseRig::new(size, false);
        for label in leave_labels() {
            assert!(rig.on_screen(&label), "{label:?} is not on the {size:?} screen: {:?}", texts(&rig.output));
        }
        assert!(rig.on_screen("Paused"), "the title is not on the {size:?} screen");
    }
}

#[test]
fn the_rest_of_the_pause_menu_scrolls_into_view_on_every_phone_size() {
    for size in PHONES {
        let mut rig = PauseRig::new(size, false);
        rig.scroll_to_end();
        for label in leave_labels() {
            assert!(rig.on_screen(&label), "{label:?} left the {size:?} screen when the rest scrolled");
        }
        // The last control of a survival world's menu is at the end of the scroll.
        assert!(rig.on_screen("Switch to Creative"), "the last control did not scroll into view at {size:?}: {:?}", texts(&rig.output));
        // ...and every other control comes into view on the way down.
        for label in ["Controls", "Settings", "Your look"] {
            let mut rig = PauseRig::new(size, false);
            rig.reveal(label);
        }
    }
}

#[test]
fn the_difficulty_row_is_on_screen_on_every_phone_size() {
    for size in PHONES {
        let rig = PauseRig::new(size, false);
        for label in ["Peaceful", "Easy", "Normal", "Hard"] {
            assert!(rig.on_screen(label), "{label:?} is not on the {size:?} screen: {:?}", texts(&rig.output));
        }
        // ...and the row is centred under its own label, not pushed against the screen's left
        // edge. (Under the label, not under the middle of the screen: a wide, short phone puts
        // these controls in a column of their own beside the buttons that leave.)
        let x = |label: &str| placed(&rig.output, label).unwrap().0.center().x;
        let middle = (x("Peaceful") + x("Hard")) / 2.0;
        assert!((middle - x("Difficulty")).abs() < 20.0, "the difficulty row is not centred at {size:?}: its middle is at {middle}, its label at {}", x("Difficulty"));
    }
}

#[test]
fn a_phone_taps_save_and_quit_and_resume() {
    for size in PHONES {
        let mut rig = PauseRig::new(size, false);
        rig.tap("Save and Quit");
        assert_eq!(rig.clicked, PAUSE_SAVE_QUIT, "Save and Quit at {size:?}");
        rig.tap("Resume");
        assert_eq!(rig.clicked, PAUSE_RESUME, "Resume at {size:?}");
        rig.reveal("Settings");
        rig.tap("Settings");
        assert_eq!(rig.clicked, PAUSE_OPEN_SETTINGS, "Settings at {size:?}");
    }
}

#[test]
fn phone_and_four_by_three_performance_controls_are_reachable_without_a_keyboard() {
    use crate::play_timing::PlayTiming;
    use web_time::{Duration, Instant};
    for size in [egui::vec2(766.0, 336.0), SMALL_PORTRAIT, egui::vec2(640.0, 480.0), egui::vec2(480.0, 640.0)] {
        let mut rig = PauseRig::phone(size, false);
        rig.reveal_by_touch("Performance");
        rig.touch_tap("Performance");
        assert_eq!(rig.clicked, PAUSE_OPEN_PERFORMANCE);

        let ctx = phone_ctx();
        let frame = |timing: &mut PlayTiming, events| {
            let input = egui::RawInput { screen_rect: Some(screen_of(size)), events, ..Default::default() };
            let mut clicked = -1;
            let output = ctx.run(input, |ctx| {
                if let Some(action) = timing.route.panel(ctx).filter(|&action| action != -1) {
                    clicked = action;
                }
            });
            (output, clicked)
        };
        let tap = |timing: &mut PlayTiming, label: &str| {
            let (out, _) = frame(timing, vec![]);
            assert!(on_screen(&out, size, label), "{label} at {size:?} in {:?}", texts(&out));
            let at = placed(&out, label).unwrap().0.center();
            let mut clicked = -1;
            for events in touch_events::tap(at) {
                let (_, action) = frame(timing, events);
                if action != -1 {
                    clicked = action;
                }
            }
            clicked
        };
        let mut timing = PlayTiming::default();
        timing.route.inspect();
        let (intro, _) = frame(&mut timing, vec![]);
        assert!(on_screen(&intro, size, "Back"));
        assert_eq!(tap(&mut timing, "Start 10 min run"), PAUSE_START_RUN);
        timing.reset();
        timing.route.start();
        timing.route.display((2400, 1080), (1600, 720));
        let now = Instant::now();
        timing.frame(now);
        timing.tick(Duration::from_millis(43), true);
        timing.frame(now + Duration::from_millis(125));
        timing.route.interrupt();
        timing.route.inspect();
        let (report, _) = frame(&mut timing, vec![]);
        assert!(on_screen(&report, size, "New 10 min run"));
        assert!(on_screen(&report, size, "Partial run · 0.125 s"));
        assert_eq!(tap(&mut timing, "View 1 frame over 100 ms"), -1);
        let (details, _) = frame(&mut timing, vec![]);
        assert!(on_screen(&details, size, "Frames over 100 ms"));
        assert!(on_screen(&details, size, "#1    0.000 s    125.000000 ms"));
        // The controller's B button and Android Back also arrive here.
        let escape = egui::Event::Key {
            key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default(),
        };
        frame(&mut timing, vec![escape]);
        assert!(timing.route.open);
        assert_eq!(tap(&mut timing, "Back"), -1);
        assert!(!timing.route.open && !timing.route.running());
    }
}

#[test]
fn quit_without_saving_asks_first_and_the_prompt_is_on_screen_on_every_phone_size() {
    for size in PHONES {
        let mut rig = PauseRig::new(size, false);
        rig.tap(&crate::world_exit::quit_no_save_label(None));
        assert!(rig.confirm_quit, "tapping Quit Without Saving did not ask at {size:?}");
        for label in ["Yes, Quit", "Go Back"] {
            assert!(rig.on_screen(label), "{label:?} is not on the {size:?} screen: {:?}", texts(&rig.output));
        }
        rig.tap("Go Back");
        assert!(!rig.confirm_quit);
    }
}

#[test]
fn the_switch_to_creative_prompt_is_on_screen_on_every_phone_size() {
    for size in PHONES {
        let mut rig = PauseRig::new(size, false);
        rig.reveal("Switch to Creative");
        rig.tap("Switch to Creative");
        assert!(rig.confirm_creative, "tapping Switch to Creative did not ask at {size:?}");
        for label in ["Yes, Switch to Creative", "Go Back"] {
            assert!(rig.on_screen(label), "{label:?} is not on the {size:?} screen: {:?}", texts(&rig.output));
        }
    }
}

#[test]
fn a_trials_pause_menu_is_on_screen_on_every_phone_size() {
    for size in PHONES {
        let rig = PauseRig::new(size, true);
        for label in ["Resume", "Try Again", "Leave", "Controls"] {
            assert!(rig.on_screen(label), "{label:?} is not on the {size:?} screen: {:?}", texts(&rig.output));
        }
        for (label, outcome) in [("Try Again", PAUSE_TRY_AGAIN), ("Leave", PAUSE_LEAVE_TRIAL)] {
            let mut touch = PauseRig::phone(size, true);
            touch.touch_tap(label);
            assert_eq!(touch.clicked, outcome, "tap {label} at {size:?}");
        }
    }
}

#[test]
fn a_desktop_window_just_over_the_compact_height_scrolls_the_pause_menu() {
    for size in [egui::vec2(1280.0, 640.0), egui::vec2(1280.0, 700.0), egui::vec2(1366.0, 768.0)] {
        let mut rig = PauseRig::with(size, false, false);
        for label in ["Paused", "Resume"] {
            assert!(rig.on_screen(label), "{label} is not on the {size:?} screen: {:?}", texts(&rig.output));
        }
        // Whatever the menu does not show at once scrolls into view.
        let at = rig.size.to_pos2() * 0.5;
        for _ in 0..40 {
            rig.frame(wheel(at, -400.0));
        }
        rig.frame(vec![]);
        assert!(rig.on_screen("Switch to Creative"), "the last button never scrolled into view at {size:?}: {:?}", texts(&rig.output));
    }
}

#[test]
fn a_tall_window_keeps_the_pause_menu_as_it_was() {
    let rig = PauseRig::with(DESKTOP, false, false);
    let y = |label: &str| placed(&rig.output, label).unwrap_or_else(|| panic!("no {label:?}")).0.center().y;
    // The title sits 100 points down, then Difficulty, the leave buttons, Controls...
    assert!(y("Paused") > 100.0);
    let order = ["Paused", "Difficulty", "Resume", "Save", "Save and Quit", "Controls", "Settings", "Your look", "Switch to Creative"];
    for pair in order.windows(2) {
        assert!(y(pair[0]) < y(pair[1]), "{} is not above {}", pair[0], pair[1]);
    }
}

// ---- Touch: the phone's own input path ---------------------------------------------------------
//
// The tests above scroll with mouse-WHEEL events, in a stock `Context::default()` style, at
// 640 x 360 and 914 x 411. The 0.2.37 device (an 800 x 360 point screen, thumb-sized style) failed
// both menus anyway: a phone never sends a wheel, its rows are taller than the stock ones (so the
// controls the tests found on screen were off it), and a drag on the glass lands on whatever
// button or slider is under the thumb. These drive the phone's real events (see
// `touch_events`) through the phone's real style (`phone_ctx`).

#[test]
fn every_control_of_the_pause_menu_is_reached_by_a_touch_drag_on_every_phone_size() {
    for size in TOUCH_PHONES {
        for label in ["Peaceful", "Controls", "Settings", "Your look", "Performance", "Switch to Creative"] {
            let mut rig = PauseRig::phone(size, false);
            for leave in leave_labels() {
                assert!(rig.on_screen(&leave), "{leave:?} is not on the {size:?} screen before any scrolling: {:?}", texts(&rig.output));
            }
            rig.reveal_by_touch(label);
            assert_eq!(rig.clicked, -1, "dragging to {label:?} at {size:?} also pressed a button");
            assert!(!rig.confirm_creative, "dragging to {label:?} at {size:?} opened the creative prompt");
            for leave in leave_labels() {
                assert!(rig.on_screen(&leave), "{leave:?} left the {size:?} screen when the rest scrolled");
            }
        }
    }
}

#[test]
fn a_finger_tap_still_presses_the_pause_buttons() {
    for size in TOUCH_PHONES {
        let mut rig = PauseRig::phone(size, false);
        rig.touch_tap("Save and Quit");
        assert_eq!(rig.clicked, PAUSE_SAVE_QUIT, "Save and Quit at {size:?}");
        rig.touch_tap("Resume");
        assert_eq!(rig.clicked, PAUSE_RESUME, "Resume at {size:?}");
        rig.reveal_by_touch("Settings");
        rig.touch_tap("Settings");
        assert_eq!(rig.clicked, PAUSE_OPEN_SETTINGS, "Settings at {size:?}");
        rig.reveal_by_touch("Switch to Creative");
        rig.touch_tap("Switch to Creative");
        assert!(rig.confirm_creative, "tapping Switch to Creative did not ask at {size:?}");
    }
}

#[test]
fn a_drag_that_starts_on_a_pause_button_scrolls_and_does_not_press_it() {
    for size in TOUCH_PHONES {
        let mut rig = PauseRig::phone(size, false);
        let from = placed(&rig.output, "Hard").unwrap_or_else(|| panic!("no Hard button at {size:?}: {:?}", texts(&rig.output))).0.center();
        let before = placed(&rig.output, "Hard").unwrap().0.top();
        rig.play(touch_events::drag(from, from - egui::vec2(0.0, 60.0), 8));
        assert_eq!(rig.difficulty, "normal", "the drag pressed Hard at {size:?}");
        assert_eq!(rig.clicked, -1, "the drag pressed a button at {size:?}");
        // A short phone has more controls than room, so the drag must have moved them. (Since the pause menu
        // lost its Stash row, S11b G2, a landscape Pixel has only a few points to scroll: any movement counts.)
        if size.y < 520.0 {
            let after = placed(&rig.output, "Hard").map(|(r, _)| r.top());
            assert!(after.is_none_or(|top| top < before - 4.0), "the drag did not scroll the controls at {size:?}: Hard was at {before}, now {after:?}");
        }
    }
}

#[test]
fn the_pause_menu_does_not_call_a_phone_a_computer() {
    for size in TOUCH_PHONES {
        let rig = PauseRig::phone(size, false);
        let seen = texts(&rig.output);
        assert!(seen.iter().all(|(t, _)| !t.contains("computer")), "a pause line says computer at {size:?}: {seen:?}");
    }
}

/// Words that would claim a world is kept anywhere but this device (red line 4: no claim ahead of the code).
fn claims_online_saving(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("stash") || t.contains("online") || t.contains("any device") || t.contains("cloud") || t.contains("upload")
}

/// S11b G2 (red line 4) — nothing on native uploads a world, so the pause menu claims no online saving: no Stash
/// toggle, and the Save buttons read "Save" and "Save and Quit" even for a world whose saved Stash flag is on.
#[test]
fn the_pause_menu_claims_no_online_saving() {
    {
        for size in [DESKTOP, PIXEL_PORTRAIT] {
            let mut rig = PauseRig::with(size, false, size != DESKTOP);
            for _ in 0..4 {
                rig.frame(vec![]);
            }
            let seen = texts(&rig.output);
            assert!(seen.iter().all(|(t, _)| !claims_online_saving(t)), "the pause menu claims online saving ({size:?}): {seen:?}");
            for label in ["Save", "Save and Quit"] {
                assert!(placed(&rig.output, label).is_some(), "no {label:?} ({size:?}): {seen:?}");
            }
        }
    }
}

/// S11b G2 (red line 4) — the create dialog offers no "Save to your Stash" choice on native.
#[test]
fn the_create_dialog_claims_no_online_saving() {
    {
        let ctx = egui::Context::default();
        let (mut creative, mut commands) = (false, true);
        let (mut world_type, mut ground, mut time_lock) = ("normal".to_string(), "grass".to_string(), "none".to_string());
        let (mut water, mut mobs, mut pace) = (0u8, true, 0u8);
        let mut output = Default::default();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen_of(egui::vec2(1280.0, 2400.0))), ..Default::default() };
            output = ctx.run(input, |ctx| {
                let _ = draw_create_dialog(ctx, "", "", &mut creative, &mut commands, &mut world_type, &mut ground, &mut water, &mut time_lock, &mut mobs, &mut pace, false);
            });
        }
        let seen = texts(&output);
        assert!(seen.iter().any(|(t, _)| t.starts_with("Create & Play")), "the dialog was drawn: {seen:?}");
        assert!(seen.iter().all(|(t, _)| !claims_online_saving(t)), "the create dialog claims online saving: {seen:?}");
    }
}

fn preset_line(rig: &SettingsRig) -> String {
    format!("Preset: {}", rig.gfx.preset().label())
}

/// Bring `label` on screen the quick way (a wheel), so a test can then act on it by touch.
fn settings_reach(rig: &mut SettingsRig, label: &str) {
    let at = rig.size.to_pos2() * 0.5;
    for _ in 0..80 {
        if rig.on_screen(label) {
            return;
        }
        // The extra touch setting can put the first slider just below
        // the fold. Let the wheel finish scrolling before measuring what
        // the next, independent finger gesture moves.
        rig.play(vec![wheel(at, -30.0)]);
    }
    panic!("{label:?} never came on screen at {:?}: {:?}", rig.size, texts(&rig.output));
}

/// Where a thumb lands on a slider's rail: inside the window, near its left edge.
fn rail_x(rig: &SettingsRig, along: f32) -> f32 {
    rig.window().left() + 7.0 + along
}

fn row_y(rig: &SettingsRig, label: &str) -> f32 {
    placed(&rig.output, label).unwrap_or_else(|| panic!("no {label:?} on screen: {:?}", texts(&rig.output))).0.center().y
}

#[test]
fn a_touch_drag_scrolls_settings_even_when_it_starts_on_a_button_or_a_label() {
    for size in TOUCH_PHONES {
        for from_label in ["Medium", "Texture pack"] {
            let mut rig = SettingsRig::phone(size);
            let before = rig.gfx.clone();
            let line = preset_line(&rig);
            let y0 = rig.top(&line);
            let from = placed(&rig.output, from_label).unwrap_or_else(|| panic!("no {from_label:?} at {size:?}: {:?}", texts(&rig.output))).0.center();
            rig.play(touch_events::drag(from, from - egui::vec2(0.0, 70.0), 8));
            let moved = placed(&rig.output, &line).is_none_or(|(r, _)| r.top() < y0 - 20.0);
            assert!(moved, "a drag from {from_label:?} did not scroll Settings at {size:?}");
            assert_eq!(rig.gfx, before, "a drag from {from_label:?} changed a setting at {size:?}");
            assert!(!rig.changed_seen, "a drag from {from_label:?} reported a change at {size:?}");
        }
    }
}

#[test]
fn a_vertical_drag_that_starts_on_a_slider_scrolls_and_does_not_move_it() {
    for size in TOUCH_PHONES {
        let mut rig = SettingsRig::phone(size);
        settings_reach(&mut rig, "Render distance");
        let before = rig.gfx.clone();
        let (x, y) = (rail_x(&rig, 30.0), row_y(&rig, "Render distance"));
        let y0 = rig.top("Render distance");
        rig.play(touch_events::drag(egui::pos2(x, y), egui::pos2(x, (y - 70.0).max(4.0)), 8));
        assert_eq!(rig.gfx.render_distance, before.render_distance, "a vertical drag moved the Render distance slider at {size:?}");
        assert_eq!(rig.gfx, before, "a vertical drag on a slider changed a setting at {size:?}");
        assert!(!rig.changed_seen, "a vertical drag on a slider reported a change (the game would save it) at {size:?}");
        let moved = placed(&rig.output, "Render distance").is_none_or(|(r, _)| r.top() < y0 - 20.0);
        assert!(moved, "a vertical drag on a slider did not scroll Settings at {size:?}");
    }
}

#[test]
fn a_horizontal_drag_on_a_slider_moves_it_and_does_not_scroll() {
    for size in TOUCH_PHONES {
        let mut rig = SettingsRig::phone(size);
        settings_reach(&mut rig, "Render distance");
        let before = rig.gfx.render_distance;
        let (x, y) = (rail_x(&rig, 10.0), row_y(&rig, "Render distance"));
        let y0 = rig.top("Render distance");
        rig.play(touch_events::drag(egui::pos2(x, y), egui::pos2(x + 140.0, y), 8));
        assert!(rig.gfx.render_distance > before, "a horizontal drag did not raise Render distance at {size:?}: {before} -> {}", rig.gfx.render_distance);
        assert!(rig.changed_seen, "a horizontal drag on a slider was not reported as a change at {size:?}");
        assert!((rig.top("Render distance") - y0).abs() < 1.0, "a horizontal drag on a slider scrolled Settings at {size:?}");
    }
}

#[test]
fn a_tap_on_a_slider_still_sets_it_and_does_not_scroll() {
    for size in TOUCH_PHONES {
        let mut rig = SettingsRig::phone(size);
        settings_reach(&mut rig, "Render distance");
        let y = row_y(&rig, "Render distance");
        let y0 = rig.top("Render distance");
        rig.play(touch_events::tap(egui::pos2(rail_x(&rig, 8.0), y)));
        let low = rig.gfx.render_distance;
        rig.changed_seen = false;
        rig.play(touch_events::tap(egui::pos2(rail_x(&rig, 90.0), y)));
        assert!(rig.gfx.render_distance > low, "tapping the end of the rail did not raise Render distance at {size:?}: {low} -> {}", rig.gfx.render_distance);
        assert!(rig.changed_seen, "a tap on a slider was not reported as a change at {size:?}");
        assert!((rig.top("Render distance") - y0).abs() < 1.0, "a tap on a slider scrolled Settings at {size:?}");
    }
}

#[test]
fn settings_uses_most_of_a_phone_screen_with_larger_text() {
    let desktop_text = {
        let rig = SettingsRig::new(egui::vec2(1280.0, 1400.0), None);
        let line = preset_line(&rig);
        let (r, _) = placed(&rig.output, &line).unwrap();
        r.height()
    };
    for size in [PIXEL_LANDSCAPE, SMALL_LANDSCAPE, ONEPLUS_LANDSCAPE] {
        let rig = SettingsRig::phone(size);
        let window = rig.window();
        assert!(window.width() >= 0.75 * size.x, "the Settings window is only {} wide on a {} wide screen", window.width(), size.x);
        assert!(window.height() >= 0.88 * size.y, "the Settings window is only {} tall on a {} tall screen", window.height(), size.y);
        assert!(screen_of(size).contains_rect(window), "the Settings window {window:?} is not inside the {size:?} screen");
        let line = preset_line(&rig);
        let (text, clip) = placed(&rig.output, &line).unwrap();
        assert!(clip.height() >= 0.6 * size.y, "the scrolling part of Settings is only {} tall on a {} tall screen", clip.height(), size.y);
        assert!(text.height() >= 1.15 * desktop_text, "Settings text is not larger on a phone: {} against {desktop_text} on a desktop", text.height());
        assert!(rig.on_screen("Back"), "Back is not on the {size:?} screen");
    }
}

// ---- Escape (Android Back) with Settings open -----------------------------------------------

use crate::{escape_closes_settings, GameMode};

#[test]
fn escape_in_the_lobbys_settings_closes_settings_and_returns_to_the_lobby_menu() {
    let mut menu = MenuState::new();
    menu.show_settings = true;
    let mut mode = GameMode::Menu(Box::new(menu));
    let mut panel = SettingsPanelState { open: true, ..Default::default() };
    // True means Escape was spent on closing Settings: the Escape chain after it (which would
    // quit the app from the bare lobby) does not run.
    assert!(escape_closes_settings(&mut mode, &mut panel));
    match &mode {
        GameMode::Menu(menu) => assert!(!menu.show_settings, "Settings is still open"),
        _ => panic!("Escape left the lobby menu"),
    }
    assert!(!panel.open);
}

#[test]
fn escape_in_the_lobby_with_nothing_open_is_left_to_the_usual_chain() {
    let mut mode = GameMode::Menu(Box::new(MenuState::new()));
    let mut panel = SettingsPanelState::default();
    assert!(!escape_closes_settings(&mut mode, &mut panel), "a bare lobby's Escape was swallowed");
}

#[test]
fn escape_in_a_games_settings_returns_to_the_pause_menu_and_does_not_resume() {
    let mut mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    let mut panel = SettingsPanelState { open: true, ..Default::default() };
    assert!(escape_closes_settings(&mut mode, &mut panel));
    assert!(matches!(mode, GameMode::Paused { .. }), "Escape from Settings left the pause menu");
    assert!(!panel.open, "the Settings flag is still set");
}

#[test]
fn the_next_pause_after_escaping_out_of_settings_shows_the_pause_menu_not_settings() {
    let mut panel = SettingsPanelState { open: true, ..Default::default() };
    let mut mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    assert!(escape_closes_settings(&mut mode, &mut panel));
    // A second Escape is the pause menu's own: resume (the usual chain runs).
    assert!(!escape_closes_settings(&mut mode, &mut panel), "a second Escape was swallowed");
    // Play, pause again: the game draws Settings only while the flag is set.
    mode = GameMode::Playing;
    assert!(!escape_closes_settings(&mut mode, &mut panel));
    mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    assert!(!panel.open, "the next pause would open Settings instead of the pause menu");
    assert!(!escape_closes_settings(&mut mode, &mut panel));
}

#[test]
fn escape_while_playing_or_paused_without_settings_is_left_to_the_usual_chain() {
    let mut panel = SettingsPanelState::default();
    for mut mode in [GameMode::Playing, GameMode::Paused { confirm_quit: false, confirm_creative: false }] {
        assert!(!escape_closes_settings(&mut mode, &mut panel));
    }
}

// ---- Escape (Android Back) on the lobby's pages (home page overhaul §2) ---------------------

use crate::menu::{lobby_escape, LobbyEscape, LobbyPage};

#[test]
fn escape_on_a_bare_home_page_quits_as_before() {
    let mut menu = MenuState::new();
    assert_eq!(lobby_escape(&mut menu), LobbyEscape::Quit);
}

#[test]
fn escape_on_any_inner_page_is_left_to_the_page_and_never_quits() {
    for page in [LobbyPage::Worlds, LobbyPage::PlayTogether, LobbyPage::Stash] {
        let mut menu = MenuState::new();
        menu.go(page);
        assert_eq!(lobby_escape(&mut menu), LobbyEscape::LeaveToPage, "{page:?}");
    }
    let mut menu = MenuState::new();
    menu.popup_open = true;
    assert_eq!(lobby_escape(&mut menu), LobbyEscape::LeaveToPage, "an open menu on Home quit the app");
}

#[test]
fn escape_closes_a_dialog_first_and_the_page_under_it_does_not_also_step_back() {
    let mut menu = MenuState::new();
    menu.go(LobbyPage::Worlds);
    menu.dialog = MenuDialog::ResetWorkshop;
    assert_eq!(lobby_escape(&mut menu), LobbyEscape::ClosedDialog);
    assert!(matches!(menu.dialog, MenuDialog::None));
    assert!(menu.escape_spent, "the same press would also step the page back");
    assert_eq!(menu.page, LobbyPage::Worlds);
}

#[test]
fn back_steps_from_a_worlds_page_to_the_grid_then_home() {
    let mut menu = MenuState::new();
    menu.go(LobbyPage::Worlds);
    menu.selected = Some(0);
    menu.step_back();
    assert_eq!((menu.page, menu.selected), (LobbyPage::Worlds, None));
    menu.step_back();
    assert_eq!(menu.page, LobbyPage::Home);
    menu.go(LobbyPage::Stash);
    menu.step_back();
    assert_eq!(menu.page, LobbyPage::Home);
}

#[test]
fn escape_out_of_the_lobbys_settings_is_spent_for_the_page_under_it() {
    let mut menu = MenuState::new();
    menu.show_settings = true;
    menu.go(LobbyPage::Worlds);
    let mut mode = GameMode::Menu(Box::new(menu));
    let mut panel = SettingsPanelState { open: true, ..Default::default() };
    assert!(escape_closes_settings(&mut mode, &mut panel));
    match &mode {
        GameMode::Menu(menu) => assert!(menu.escape_spent && menu.page == LobbyPage::Worlds),
        _ => panic!("Escape left the lobby menu"),
    }
}

/// Settings → Controls on a phone (Spec 05 §1.9): the section opens with a tap, its rows
/// and its Reset button are reached by touch drags alone, and a drag that starts on a
/// Change button scrolls the list without arming a capture.
#[test]
fn the_controls_list_opens_and_scrolls_by_touch_on_a_phone() {
    for size in [PIXEL_PORTRAIT, SMALL_LANDSCAPE] {
        let mut rig = SettingsRig::phone(size);
        settings_reach(&mut rig, "Controls");
        let header = placed(&rig.output, "Controls").unwrap().0.center();
        rig.play(touch_events::tap(header));
        settings_reach(&mut rig, "Walk forward");
        let before = rig.gfx.clone();
        let mid = rig.size.to_pos2() * 0.5;
        let mut drags = 0;
        while !rig.on_screen("Reset all to defaults") {
            drags += 1;
            assert!(drags < 80, "Reset all never came on screen by dragging at {size:?}: {:?}", texts(&rig.output));
            // Start on the Change button nearest mid-screen (clear of the fixed title row),
            // else mid-screen.
            let from = texts(&rig.output)
                .into_iter()
                .filter(|(t, p)| t == "Change" && (p.y - mid.y).abs() < size.y * 0.3)
                .map(|(_, p)| p)
                .min_by(|a, b| (a.y - mid.y).abs().total_cmp(&(b.y - mid.y).abs()))
                .unwrap_or(mid);
            rig.play(touch_events::drag(from, from - egui::vec2(0.0, 90.0), 8));
            assert_eq!(rig.state.controls.capturing, None, "a drag from a Change button armed a capture at {size:?}");
        }
        assert_eq!(rig.gfx, before, "scrolling the Controls list changed a setting at {size:?}");
        assert!(rig.on_screen("Back"), "Back left the screen at {size:?}");
    }
}

// ---- The hosting panel in the pause menu (device check 2026-12-11) -------------------------

/// A hosting pause menu, a frame at a time: the LAN host's panel drawn where the game draws it,
/// as the pause menu's `hosting`. Records where the panel's frame was drawn and what it was clipped to.
struct HostingRig {
    ctx: egui::Context,
    size: egui::Vec2,
    clicked: i32,
    output: egui::FullOutput,
    /// The panel's frame as drawn, cut to the scroll area it is in; `None` while it is scrolled out.
    panel: Option<egui::Rect>,
}

impl HostingRig {
    fn new(ctx: egui::Context, size: egui::Vec2, compact: bool) -> HostingRig {
        force_compact(&ctx, compact);
        HostingRig { ctx, size, clicked: -1, output: Default::default(), panel: None }
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        use crate::fray_play::{CodeStatus, RoomView};
        use crate::hosting_panel::{AllowView, HostingView, PlanRows};
        use crate::lan_host::HostAccess;
        let view = HostingView { signin_required: true, allow: AllowView::Open, blocked: 3, chat: crate::comms::CommsLevel::Anyone, closed: false };
        let access = HostAccess { addresses: vec![std::net::Ipv4Addr::new(192, 0, 2, 23)] };
        let room = RoomView { code: "KMT RWX".into(), status: CodeStatus::Published { up: 2, total: 3 } };
        let input = egui::RawInput { screen_rect: Some(screen_of(self.size)), events, ..Default::default() };
        let (mut cq, mut cc, mut diff) = (false, false, "normal".to_string());
        let mut clicked = -1;
        let mut panel = None;
        self.output = self.ctx.run(input, |ctx| {
            let (mut deeds, mut plans) = (2u8, PlanRows::default());
            let mut draw = |ui: &mut egui::Ui| {
                let top = ui.cursor().top();
                let _ = crate::lan_ui::draw_host_panel(ui, &access, &room, (1, 5), &mut deeds, &mut plans, Some(&view));
                let drawn = egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), top), ui.min_rect().right_bottom());
                let seen = drawn.intersect(ui.clip_rect());
                panel = (seen.is_positive()).then_some(seen);
            };
            let c = draw_pause_menu(ctx, "The Workshop", &mut cq, &mut cc, &mut diff, false, false, 1, false, None, None, Some(&mut draw));
            if c != -1 {
                clicked = c;
            }
        });
        if clicked != -1 {
            self.clicked = clicked;
        }
        self.panel = panel;
    }

    fn settle(&mut self) {
        for _ in 0..30 {
            self.frame(vec![]);
        }
    }

    /// Every pause button seen on screen, as the rectangle the button takes (its text centred in a
    /// 260 x 42 button, the difficulty buttons in a 60 x 30 one), cut to what clips it.
    fn buttons(&self) -> Vec<(String, egui::Rect)> {
        let mut labels: Vec<String> = leave_labels().to_vec();
        labels.extend(["Peaceful", "Easy", "Normal", "Hard", "Controls", "Settings", "Your look", "Performance", "Switch to Creative"].map(String::from));
        labels
            .into_iter()
            .filter_map(|label| {
                let (text, clip) = placed(&self.output, &label)?;
                let size = if ["Peaceful", "Easy", "Normal", "Hard"].contains(&label.as_str()) { egui::vec2(text.width().max(60.0), 30.0) } else { egui::vec2(260.0, 42.0) };
                let button = egui::Rect::from_center_size(text.center(), size).intersect(clip);
                button.is_positive().then_some((label, button))
            })
            .collect()
    }

    fn assert_uncovered(&self, when: &str) {
        let Some(panel) = self.panel else { return };
        for (label, button) in self.buttons() {
            assert!(
                !panel.shrink(0.5).intersects(button),
                "{:?} {when}: the hosting panel {panel:?} covers {label:?} {button:?}",
                self.size
            );
        }
    }

    fn scroll_menu(&mut self, dy: f32) {
        let at = REST_LABELS.iter().filter_map(|l| placed(&self.output, l)).map(|(r, _)| r.center()).last().unwrap_or(egui::pos2(self.size.x / 2.0, self.size.y / 2.0));
        self.frame(wheel(at, dy));
        self.settle();
    }
}

/// Device check 2026-12-11: as an area over the pause menu the hosting panel covered "Your look" on a
/// desktop, and on a OnePlus held landscape the shut fold covered Quit Without Saving, Settings and Your
/// look and the open one Save and Quit. It is now the last thing in the menu's scrolling part: shut and
/// open, scrolled to the top and to the end, it covers no pause button, on desktops and phones.
#[test]
fn the_hosting_panel_covers_no_pause_button_open_or_shut() {
    let sizes: [(egui::Vec2, bool, bool); 6] = [
        (egui::vec2(1920.0, 1028.0), false, false),
        (DESKTOP, false, false),
        (ONEPLUS_LANDSCAPE, true, true),
        (PIXEL_LANDSCAPE, true, true),
        (PIXEL_PORTRAIT, true, true),
        (SMALL_LANDSCAPE, true, true),
    ];
    for (size, compact, phone) in sizes {
        let ctx = if phone { phone_ctx() } else { egui::Context::default() };
        let mut rig = HostingRig::new(ctx, size, compact);
        rig.settle();
        let mut seen_panel = false;
        for fold in ["as it starts", "toggled"] {
            if fold == "toggled" {
                // Bring the fold's heading into view, then press it.
                for _ in 0..40 {
                    if placed(&rig.output, crate::lan_ui::HOST_PANEL_FOLD).is_some_and(|(t, c)| c.contains_rect(t)) {
                        break;
                    }
                    rig.scroll_menu(-120.0);
                }
                let at = placed(&rig.output, crate::lan_ui::HOST_PANEL_FOLD).expect("the fold heading").0.center();
                for events in tap_events(at) {
                    rig.frame(events);
                }
                rig.settle();
            }
            for _ in 0..30 {
                seen_panel |= rig.panel.is_some();
                rig.assert_uncovered(fold);
                rig.scroll_menu(-120.0);
            }
            for _ in 0..30 {
                rig.assert_uncovered(fold);
                rig.scroll_menu(120.0);
            }
        }
        assert!(seen_panel, "{size:?}: the hosting panel was never on screen");
        for label in leave_labels() {
            assert!(on_screen(&rig.output, size, &label), "{size:?}: {label:?} is not on screen");
        }
    }
}

/// Device check 2026-12-11: right after the pause menu opened while hosting, the first tap (phone) or
/// click (desktop) on Save and Quit did nothing. Not reproduced here: a tap or click two or more frames
/// after the menu shows saves and quits at once, with the panel in the menu as it was over it. (A tap in the
/// very first frame after a brand-new egui context is lost on a phone-styled screen with or without the
/// hosting panel, which is the test rig's fresh context, not the game's.) This pins the menu answering the
/// first press while hosting.
#[test]
fn the_first_tap_on_save_and_quit_while_hosting_saves() {
    for (size, phone) in [(ONEPLUS_LANDSCAPE, true), (egui::vec2(1920.0, 1028.0), false)] {
        for frames_before in [2usize, 4] {
            let ctx = if phone { phone_ctx() } else { egui::Context::default() };
            let mut rig = HostingRig::new(ctx, size, phone);
            for _ in 0..frames_before {
                rig.frame(vec![]);
            }
            let at = placed(&rig.output, "Save and Quit").expect("drawn").0.center();
            let taps = if phone { touch_events::tap(at) } else { tap_events(at).to_vec() };
            for events in taps {
                rig.frame(events);
            }
            rig.frame(vec![]);
            assert_eq!(rig.clicked, PAUSE_SAVE_QUIT, "{size:?}: a tap {frames_before} frame(s) after the menu opened");
        }
    }
}

/// Device check 2026-12-11: on a desktop window the Peaceful / Easy / Normal / Hard buttons sat at the
/// window's left edge, away from the centred "Difficulty" label. The row is centred under it everywhere.
#[test]
fn the_difficulty_buttons_are_centred_under_their_label() {
    let cases: [(egui::Vec2, bool, bool); 4] =
        [(egui::vec2(1920.0, 1028.0), false, false), (DESKTOP, false, false), (ONEPLUS_LANDSCAPE, true, true), (PIXEL_PORTRAIT, true, true)];
    for (size, compact, phone) in cases {
        let ctx = if phone { phone_ctx() } else { egui::Context::default() };
        let mut rig = PauseRig::build(ctx, size, false, compact);
        if compact {
            rig.reveal("Peaceful");
            rig.reveal("Hard");
        }
        let label = placed(&rig.output, "Difficulty").expect("the label").0;
        let left = placed(&rig.output, "Peaceful").expect("Peaceful").0.left();
        let right = placed(&rig.output, "Hard").expect("Hard").0.right();
        let middle = (left + right) / 2.0;
        assert!((middle - label.center().x).abs() < 12.0, "{size:?}: the row's middle {middle} is not under the label's {}", label.center().x);
    }
}

// The inset OnePlus screenshot, a short landscape phone, portrait and both
// orientations of a 4:3 screen. All dimensions are in egui points.
const CARD_SIZES: [egui::Vec2; 6] = [
    egui::vec2(766.0, 360.0),
    egui::vec2(640.0, 320.0),
    SMALL_PORTRAIT,
    egui::vec2(360.0, 480.0),
    egui::vec2(768.0, 576.0),
    egui::vec2(768.0, 1024.0),
];

struct CardRig<F> {
    ctx: egui::Context,
    size: egui::Vec2,
    output: egui::FullOutput,
    draw: F,
}

impl<F: FnMut(&egui::Context)> CardRig<F> {
    fn new(size: egui::Vec2, draw: F) -> Self {
        let ctx = phone_ctx();
        force_compact(&ctx, true);
        let mut rig = Self { ctx, size, output: Default::default(), draw };
        rig.play(Vec::new());
        rig
    }

    fn play(&mut self, frames: Vec<Vec<egui::Event>>) {
        for events in frames.into_iter().chain(std::iter::repeat_n(Vec::new(), 16)) {
            let input = egui::RawInput { screen_rect: Some(screen_of(self.size)), events, ..Default::default() };
            self.output = self.ctx.run(input, &mut self.draw);
        }
    }

    fn visible(&self, text: &str) -> bool {
        let safe = crate::ui_safe_area::safe_rect(screen_of(self.size));
        placed(&self.output, text).is_some_and(|(label, clip)| safe.contains_rect(label) && clip.contains_rect(label))
    }

    fn centre(&self, text: &str) -> egui::Pos2 {
        assert!(self.visible(text), "{text:?} clipped at {:?}: {:?}", self.size, texts(&self.output));
        placed(&self.output, text).unwrap().0.center()
    }

    fn tap(&mut self, text: &str) {
        self.play(touch_events::tap(self.centre(text)));
    }

    fn reach_bottom(&mut self, target: &str, pinned: &str) {
        let header = self.centre(pinned);
        for _ in 0..18 {
            if self.visible(target) {
                return;
            }
            let start = egui::pos2(self.size.x * 0.5, self.size.y * 0.77);
            self.play(touch_events::drag(start, start - egui::vec2(0.0, self.size.y * 0.32), 10));
            assert!(header.distance(self.centre(pinned)) < 1.0, "{pinned:?} moved while scrolling");
        }
        panic!("could not reach {target:?} at {:?}: {:?}", self.size, texts(&self.output));
    }
}

#[test]
fn controls_field_guide_scrolls_with_the_table_and_got_it_stays_tappable() {
    let bindings = crate::keybindings::Bindings::defaults();
    for (size, large) in CARD_SIZES.into_iter().flat_map(|size| [(size, false), (size, true)]) {
        let mut dismissed = false;
        let mut rig = CardRig::new(size, |ctx| {
            dismissed |= crate::controls::show_controls_card(ctx, crate::controls::ControlsLayout::Touch, &bindings, None, large);
        });
        let button = rig.centre("Got it");
        assert!(button.y < size.y * 0.25);
        rig.centre("Thumb stick");
        rig.tap("Survival field guide");
        let first = "Gather wood, make a crafting table and tools, then find stone and food.";
        rig.centre(first);
        let font = rig.output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == first => Some(t.galley.job.sections[0].format.font_id.size),
            _ => None,
        });
        assert_eq!(font, Some(if large { 21.0 } else { 15.0 }));
        rig.reach_bottom("Chat button", "Got it");
        rig.tap("Got it");
        assert!(dismissed, "the pinned button did not dismiss Controls at {size:?}");
    }
}

#[test]
fn large_controls_card_pages_in_both_directions_with_the_keyboard() {
    let keys = crate::keybindings::Bindings::defaults();
    let ctx = egui::Context::default();
    crate::egui_integration::configure_style_for(&ctx, false);
    let size = egui::vec2(580.0, 320.0);
    let frame = |key: Option<egui::Key>| {
        let events = key.into_iter().flat_map(|key| [true, false].map(|pressed| egui::Event::Key {
            key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE,
        })).collect();
        ctx.begin_pass(egui::RawInput { events, screen_rect: Some(screen_of(size)), ..Default::default() });
        let dismissed = crate::controls::show_controls_card(&ctx, crate::controls::ControlsLayout::Keyboard, &keys, None, true);
        let out = ctx.end_pass();
        (dismissed, out)
    };
    for _ in 0..5 {
        assert!(!frame(None).0);
    }
    let first = "Survival field guide";
    assert!(on_screen(&frame(None).1, size, first));
    for _ in 0..6 {
        let (closed, out) = frame(Some(egui::Key::PageDown));
        assert!(!closed && on_screen(&out, size, "Got it"));
    }
    assert!(!on_screen(&frame(None).1, size, first));
    for _ in 0..8 {
        assert!(!frame(Some(egui::Key::PageUp)).0);
    }
    assert!(on_screen(&frame(None).1, size, first));
    assert!(frame(Some(egui::Key::Enter)).0);
}

#[test]
fn create_actions_are_reachable_above_the_normal_and_blank_canvas_forms() {
    for size in CARD_SIZES {
        for (world, button) in [("normal", "Create & Play"), ("flat", "Cancel")] {
            let mut kind = world.to_string();
            let (mut ground, mut time) = ("water".to_string(), "cycle".to_string());
            let (mut creative, mut commands, mut mobs, mut depth, mut pace) = (false, true, false, 3, 2);
            let mut action = PanelAction::None;
            let mut rig = CardRig::new(size, |ctx| {
                match draw_create_dialog(
                    ctx, "Orchard", "4321", &mut creative, &mut commands, &mut kind,
                    &mut ground, &mut depth, &mut time, &mut mobs, &mut pace, false,
                ) {
                    DialogResult::Confirm(name, seed) => {
                        assert_eq!((name.as_str(), seed.as_str()), ("Orchard", "4321"));
                        action = PanelAction::Confirm;
                    }
                    DialogResult::Cancel => action = PanelAction::Dismiss,
                    DialogResult::Update(_, _) => {}
                }
            });
            rig.centre("Create New World");
            rig.centre("World name (blank for auto-name)");
            rig.centre("Seed (blank for random)");
            rig.centre("Create & Play");
            rig.centre("Cancel");
            rig.reach_bottom("Commands", button);
            rig.tap(button);
            assert!(action == if world == "flat" { PanelAction::Dismiss } else { PanelAction::Confirm });
            assert_eq!(kind, world, "a drag selected a different world type");
            assert_eq!((creative, commands, mobs, depth, pace), (false, true, false, 3, 2));
        }
    }
}

#[test]
fn millrace_can_be_selected_with_a_finger_without_replacing_a_typed_seed() {
    for size in CARD_SIZES {
        let mut kind = String::from("normal");
        let (mut ground, mut time) = ("grass".to_owned(), "cycle".to_owned());
        let (mut creative, mut commands, mut mobs, mut depth, mut pace) = (false, false, true, 3, 2);
        for (choice, expected) in [
            (crate::millrace::NAME, crate::millrace::OPTION),
            ("Normal", "normal"),
            (crate::millrace::NAME, crate::millrace::OPTION),
            ("Creative", "normal"),
        ] {
            let mut confirmed = false;
            let fixed_seed = kind == crate::millrace::OPTION;
            let mut rig = CardRig::new(size, |ctx| {
                if let DialogResult::Confirm(name, seed) = draw_create_dialog(
                    ctx, "Valley", "4321", &mut creative, &mut commands, &mut kind,
                    &mut ground, &mut depth, &mut time, &mut mobs, &mut pace, false,
                ) {
                    assert_eq!((name.as_str(), seed.as_str()), ("Valley", "4321"));
                    confirmed = true;
                }
            });
            if fixed_seed {
                rig.centre("Fixed for Millrace Crossing");
                assert!(!rig.visible("4321"));
            } else {
                rig.centre("4321");
            }
            // These rows are half way down the form. A fling to the end
            // can skip them altogether on a short phone. Pause before lift.
            for _ in 0..15 {
                if rig.visible(choice) {
                    break;
                }
                let from = egui::pos2(size.x * 0.5, size.y * 0.7);
                let to = from - egui::vec2(0.0, 52.0);
                let mut drag = touch_events::drag(from, to, 10);
                let lift = drag.pop().unwrap();
                drag.extend(std::iter::repeat_n(Vec::new(), 10));
                drag.push(lift);
                rig.play(drag);
                rig.centre("Create & Play");
            }
            rig.tap(choice);
            rig.tap("Create & Play");
            assert!(confirmed);
            assert_eq!(kind, expected, "{size:?} {choice}");
            assert_eq!(creative, choice == "Creative");
            assert!(!commands);
            assert_eq!(pace, 2);
        }
    }
}

#[test]
fn wardrobe_actions_scroll_under_back_and_a_tap_returns_to_pause() {
    let cells: Vec<_> = (1..=8).map(|id| WardrobeCell {
        id,
        name: format!("Traveller {id}"),
        tex: egui::TextureId::Managed(0),
        equipped: id == 1,
        minecraft_handle: None,
        arm_model: Default::default(),
    }).collect();
    for size in CARD_SIZES {
        let mut state = SkinPanelState { open: true, selected: Some(1), ..Default::default() };
        let mut action = SkinPanelAction::None;
        let mut rig = CardRig::new(size, |ctx| {
            let next = draw_skin_panel(ctx, &mut state, &cells);
            if next != SkinPanelAction::None {
                action = next;
            }
        });
        rig.reach_bottom("Pink", "Back");
        rig.tap("Back");
        assert_eq!(action, SkinPanelAction::Back);
    }
}

#[test]
fn back_from_a_pending_import_cancels_it_before_leaving_your_look() {
    for importing in [true, false] {
        let mut state = SkinPanelState {
            open: true, mc_import_open: importing, mc_import_busy: importing, ..Default::default()
        };
        let mut action = SkinPanelAction::None;
        let mut rig = CardRig::new(SMALL_LANDSCAPE, |ctx| {
            let next = draw_skin_panel(ctx, &mut state, &[]);
            if next != SkinPanelAction::None {
                action = next;
            }
        });
        rig.centre(if importing { "Cancel" } else { "Back" });
        rig.play(vec![vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]]);
        assert_eq!(action, if importing { SkinPanelAction::CancelMcImport } else { SkinPanelAction::Back });
    }
}

#[test]
fn a_world_description_prompt_belongs_to_its_original_world() {
    let mut state = MenuState::new();
    let edit = |world_idx, description: &str| MenuDialog::Edit {
        world_idx, name: "Garden".to_owned(), description: description.to_owned(),
    };
    state.dialog = edit(0, "Home");
    let owner = prompt_screen(&state);
    state.dialog = edit(0, "Flowers");
    assert_eq!(prompt_screen(&state), owner);
    state.dialog = edit(1, "Flowers");
    assert_ne!(prompt_screen(&state), owner);
}
