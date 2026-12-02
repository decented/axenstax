//! Display (window mode) rules, pure so they test without a window.
//!
//! The native game remembers how its window is shown (`GraphicsSettings::window_mode`)
//! and the last windowed size and place. This module holds the decisions:
//! what to create at launch ([`window_attributes_for`]), which mode F11
//! switches to ([`f11_target`]), what mode a live window is in
//! ([`current_mode`]), and the debounce for saving the size and place
//! ([`GeomSaver`]). The winit calls themselves live in `lib.rs` and
//! `GameState::apply_window_mode`. Native desktop only in effect: the web
//! build and Android never call these (they compile there, unused).

#![cfg_attr(any(target_arch = "wasm32", target_os = "android"), allow(dead_code))]

use crate::graphics_settings::{
    GraphicsSettings, WindowMode, WINDOW_MAX_DIM, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH,
};
use std::time::{Duration, Instant};

/// The windowed size a first launch gets (and F11 returns to before one is saved).
pub const DEFAULT_WINDOW_SIZE: (u32, u32) = (1280, 720);

/// How much of a restored window must stay on a monitor: this many pixels
/// across, and its top edge (the title bar) within this many of the monitor's
/// bottom, so it can always be grabbed.
const VISIBLE_X: i64 = 96;
const VISIBLE_Y: i64 = 48;

/// How long the size and place must hold still before they are written.
pub const GEOM_SAVE_DELAY: Duration = Duration::from_millis(1500);

/// One monitor's rectangle in physical pixels, as the event loop reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// What to build the window with at launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPlan {
    /// Start borderless fullscreen on the current monitor.
    pub fullscreen: bool,
    /// Title bar and border. Off only for [`WindowMode::Frameless`]; kept on
    /// under fullscreen so F11 back to a window has a frame.
    pub decorations: bool,
    /// Inner size in physical pixels (the windowed size; fullscreen overrides it).
    pub size: (u32, u32),
    /// Outer position to restore, or `None` (fullscreen, a platform that cannot
    /// place windows, nothing saved, or no monitor list).
    pub position: Option<(i32, i32)>,
}

/// The launch plan for the saved settings. `can_position` is false where the
/// platform will not place a window (Wayland): the position is then skipped,
/// silently, and only the size is restored. An empty `monitors` list means the
/// platform reported none; the size is then only floored, and no position is
/// restored.
pub fn window_attributes_for(
    settings: &GraphicsSettings,
    monitors: &[MonitorRect],
    can_position: bool,
) -> WindowPlan {
    let mode = settings.window_mode;
    let (mut w, mut h) = match settings.window_size {
        Some((w, h)) => (
            w.clamp(WINDOW_MIN_WIDTH, WINDOW_MAX_DIM) as u32,
            h.clamp(WINDOW_MIN_HEIGHT, WINDOW_MAX_DIM) as u32,
        ),
        None => DEFAULT_WINDOW_SIZE,
    };
    // A window bigger than every monitor (the screen was swapped for a smaller
    // one) is cut down to the biggest, but never below the floor.
    if let (Some(max_w), Some(max_h)) = (
        monitors.iter().map(|m| m.w).max(),
        monitors.iter().map(|m| m.h).max(),
    ) {
        w = w.min(max_w.max(WINDOW_MIN_WIDTH as u32));
        h = h.min(max_h.max(WINDOW_MIN_HEIGHT as u32));
    }
    let position = match (mode, settings.window_pos, can_position) {
        (WindowMode::Fullscreen, _, _) | (_, None, _) | (_, _, false) => None,
        (_, Some(pos), true) => clamp_position(pos, (w, h), monitors),
    };
    WindowPlan {
        fullscreen: mode == WindowMode::Fullscreen,
        decorations: mode != WindowMode::Frameless,
        size: (w, h),
        position,
    }
}

/// Pull an outer position so the window stays at least partly on a monitor:
/// the monitor it overlaps most (the first, when it overlaps none), with at
/// least [`VISIBLE_X`] pixels across and its top edge on screen. `None` when
/// there are no monitors.
pub fn clamp_position(
    pos: (i32, i32),
    size: (u32, u32),
    monitors: &[MonitorRect],
) -> Option<(i32, i32)> {
    let first = monitors.first()?;
    let (px, py) = (pos.0 as i64, pos.1 as i64);
    let (w, h) = (size.0 as i64, size.1 as i64);
    let overlap = |m: &MonitorRect| -> i64 {
        let ox = (px + w).min(m.x as i64 + m.w as i64) - px.max(m.x as i64);
        let oy = (py + h).min(m.y as i64 + m.h as i64) - py.max(m.y as i64);
        if ox > 0 && oy > 0 { ox * oy } else { 0 }
    };
    let mut best = first;
    let mut best_area = overlap(first);
    for m in &monitors[1..] {
        let a = overlap(m);
        if a > best_area {
            best = m;
            best_area = a;
        }
    }
    let (mx, my, mw, mh) = (best.x as i64, best.y as i64, best.w as i64, best.h as i64);
    let lo_x = mx + VISIBLE_X - w;
    let hi_x = (mx + mw - VISIBLE_X).max(lo_x);
    let hi_y = (my + mh - VISIBLE_Y).max(my);
    Some((px.clamp(lo_x, hi_x) as i32, py.clamp(my, hi_y) as i32))
}

/// The mode a live window is in, from what winit reports.
pub fn current_mode(fullscreen: bool, decorated: bool) -> WindowMode {
    if fullscreen {
        WindowMode::Fullscreen
    } else if decorated {
        WindowMode::Window
    } else {
        WindowMode::Frameless
    }
}

/// What F11 switches to: out of fullscreen into the player's windowed choice
/// (`Window` unless they last chose `Frameless`), or into fullscreen from a
/// window.
pub fn f11_target(settings: &GraphicsSettings, is_fullscreen: bool) -> WindowMode {
    if is_fullscreen {
        if settings.last_windowed_mode.is_windowed() {
            settings.last_windowed_mode
        } else {
            WindowMode::Window
        }
    } else {
        WindowMode::Fullscreen
    }
}

/// Debounce for the remembered window size and place: resize and move events
/// arrive many times a second while a window is dragged, so they are noted
/// here and written once they have held still for [`GEOM_SAVE_DELAY`], or at
/// exit.
#[derive(Debug, Default)]
pub struct GeomSaver {
    size: Option<(u32, u32)>,
    pos: Option<(i32, i32)>,
    last_change: Option<Instant>,
}

impl GeomSaver {
    /// A windowed resize. The caller notes only while the window is neither
    /// fullscreen nor maximised.
    pub fn note_size(&mut self, size: (u32, u32), now: Instant) {
        if size.0 == 0 || size.1 == 0 {
            return; // a minimised window reports 0 x 0
        }
        self.size = Some(size);
        self.last_change = Some(now);
    }

    pub fn note_pos(&mut self, pos: (i32, i32), now: Instant) {
        self.pos = Some(pos);
        self.last_change = Some(now);
    }

    /// True while something noted has not been taken.
    #[cfg(test)]
    pub fn pending(&self) -> bool {
        self.last_change.is_some()
    }

    /// The noted size and place once they have held still long enough.
    pub fn take_due(&mut self, now: Instant) -> Option<(Option<(u32, u32)>, Option<(i32, i32)>)> {
        let at = self.last_change?;
        if now.saturating_duration_since(at) < GEOM_SAVE_DELAY {
            return None;
        }
        self.take_now()
    }

    /// The noted size and place regardless of the delay (exit).
    pub fn take_now(&mut self) -> Option<(Option<(u32, u32)>, Option<(i32, i32)>)> {
        self.last_change.take()?;
        Some((self.size.take(), self.pos.take()))
    }
}

/// Write a taken size and place into the settings. True when anything changed
/// (so the caller saves). The values are clamped the same way a load clamps
/// them.
pub fn record_geometry(
    settings: &mut GraphicsSettings,
    taken: (Option<(u32, u32)>, Option<(i32, i32)>),
) -> bool {
    let before = (settings.window_size, settings.window_pos);
    if let Some((w, h)) = taken.0 {
        settings.window_size = Some((w.min(i32::MAX as u32) as i32, h.min(i32::MAX as u32) as i32));
    }
    if let Some(p) = taken.1 {
        settings.window_pos = Some(p);
    }
    settings.clamp();
    (settings.window_size, settings.window_pos) != before
}

/// The Settings row's copy (read by `copy_lint`).
pub const DISPLAY_LABEL: &str = "Display";
pub const FRAMELESS_HINT: &str = "No title bar. Move it with Super + arrow keys.";

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(x: i32, y: i32, w: u32, h: u32) -> MonitorRect {
        MonitorRect { x, y, w, h }
    }

    fn with(mode: WindowMode, size: Option<(i32, i32)>, pos: Option<(i32, i32)>) -> GraphicsSettings {
        let mut s = GraphicsSettings::default();
        s.set_window_mode(mode);
        s.window_size = size;
        s.window_pos = pos;
        s
    }

    const UHD: MonitorRect = MonitorRect { x: 0, y: 0, w: 3840, h: 2160 };

    #[test]
    fn fullscreen_is_today_s_launch() {
        let p = window_attributes_for(&GraphicsSettings::default(), &[UHD], true);
        assert!(p.fullscreen && p.decorations);
        assert_eq!(p.size, DEFAULT_WINDOW_SIZE);
        assert_eq!(p.position, None);
    }

    #[test]
    fn window_is_decorated_and_frameless_is_not() {
        let w = window_attributes_for(&with(WindowMode::Window, None, None), &[UHD], true);
        assert!(!w.fullscreen && w.decorations);
        let f = window_attributes_for(&with(WindowMode::Frameless, None, None), &[UHD], true);
        assert!(!f.fullscreen && !f.decorations);
    }

    #[test]
    fn a_saved_size_and_place_come_back() {
        let s = with(WindowMode::Window, Some((1920, 1080)), Some((100, 50)));
        let p = window_attributes_for(&s, &[UHD], true);
        assert_eq!(p.size, (1920, 1080));
        assert_eq!(p.position, Some((100, 50)));
    }

    #[test]
    fn fullscreen_ignores_the_saved_place_but_keeps_the_size_for_f11() {
        let s = with(WindowMode::Fullscreen, Some((1600, 900)), Some((100, 50)));
        let p = window_attributes_for(&s, &[UHD], true);
        assert_eq!(p.position, None);
        assert_eq!(p.size, (1600, 900));
    }

    #[test]
    fn wayland_skips_the_position_but_keeps_the_size() {
        let s = with(WindowMode::Window, Some((1920, 1080)), Some((100, 50)));
        let p = window_attributes_for(&s, &[UHD], false);
        assert_eq!(p.position, None);
        assert_eq!(p.size, (1920, 1080));
    }

    #[test]
    fn no_monitor_list_restores_no_position() {
        let s = with(WindowMode::Window, Some((1920, 1080)), Some((100, 50)));
        let p = window_attributes_for(&s, &[], true);
        assert_eq!(p.position, None);
        assert_eq!(p.size, (1920, 1080));
    }

    #[test]
    fn a_window_from_a_removed_monitor_is_pulled_onto_a_current_one() {
        // Saved at x = 5000 on a second screen that is gone.
        let s = with(WindowMode::Window, Some((1280, 720)), Some((5000, 400)));
        let p = window_attributes_for(&s, &[UHD], true);
        let (x, y) = p.position.unwrap();
        assert!(x + 1280 > 0 && x < 3840, "still on the monitor: {x}");
        assert!(x <= 3840 - 96, "at least 96 px across: {x}");
        assert_eq!(y, 400);
        // And far above/left of every monitor.
        let s = with(WindowMode::Window, Some((1280, 720)), Some((-9000, -9000)));
        let (x, y) = window_attributes_for(&s, &[UHD], true).position.unwrap();
        assert!(x + 1280 >= 96, "x = {x}");
        assert_eq!(y, 0, "title bar never above the screen");
    }

    #[test]
    fn a_window_on_a_second_monitor_stays_there() {
        let right = mon(3840, 0, 1920, 1080);
        let s = with(WindowMode::Window, Some((1280, 720)), Some((4000, 100)));
        let p = window_attributes_for(&s, &[UHD, right], true);
        assert_eq!(p.position, Some((4000, 100)));
        // A left-hand monitor at negative x.
        let left = mon(-1920, 0, 1920, 1080);
        let s = with(WindowMode::Window, Some((1280, 720)), Some((-1800, 100)));
        assert_eq!(window_attributes_for(&s, &[left, UHD], true).position, Some((-1800, 100)));
    }

    #[test]
    fn a_size_larger_than_every_monitor_is_cut_down_but_never_below_the_floor() {
        let hd = mon(0, 0, 1920, 1080);
        let s = with(WindowMode::Window, Some((3840, 2160)), None);
        assert_eq!(window_attributes_for(&s, &[hd], true).size, (1920, 1080));
        let tiny = mon(0, 0, 320, 200);
        let p = window_attributes_for(&s, &[tiny], true);
        assert_eq!(p.size, (WINDOW_MIN_WIDTH as u32, WINDOW_MIN_HEIGHT as u32));
    }

    #[test]
    fn out_of_range_saved_values_cannot_make_a_degenerate_window() {
        let s = with(WindowMode::Window, Some((-5, 0)), Some((i32::MAX, i32::MIN)));
        let p = window_attributes_for(&s, &[UHD], true);
        assert_eq!(p.size, (WINDOW_MIN_WIDTH as u32, WINDOW_MIN_HEIGHT as u32));
        let (x, y) = p.position.unwrap();
        assert!((0..3840).contains(&x) && (0..2160).contains(&y));
    }

    #[test]
    fn f11_goes_to_the_windowed_choice_and_back() {
        let mut s = GraphicsSettings::default();
        assert_eq!(f11_target(&s, true), WindowMode::Window, "fresh install: Window, as now");
        assert_eq!(f11_target(&s, false), WindowMode::Fullscreen);
        s.set_window_mode(WindowMode::Frameless);
        assert_eq!(f11_target(&s, true), WindowMode::Frameless);
        s.set_window_mode(WindowMode::Fullscreen);
        assert_eq!(f11_target(&s, true), WindowMode::Frameless, "remembered through fullscreen");
        s.set_window_mode(WindowMode::Window);
        assert_eq!(f11_target(&s, true), WindowMode::Window);
    }

    #[test]
    fn current_mode_reads_the_live_window() {
        assert_eq!(current_mode(true, false), WindowMode::Fullscreen);
        assert_eq!(current_mode(false, true), WindowMode::Window);
        assert_eq!(current_mode(false, false), WindowMode::Frameless);
    }

    #[test]
    fn geometry_saves_only_after_it_holds_still() {
        let t0 = Instant::now();
        let mut g = GeomSaver::default();
        assert!(g.take_due(t0).is_none());
        g.note_size((1000, 700), t0);
        g.note_size((1100, 700), t0 + Duration::from_millis(500));
        g.note_pos((10, 20), t0 + Duration::from_millis(900));
        assert!(g.pending());
        // 1.5 s after the LAST change, not the first.
        assert!(g.take_due(t0 + Duration::from_millis(1600)).is_none());
        let due = g.take_due(t0 + Duration::from_millis(2500)).expect("due");
        assert_eq!(due, (Some((1100, 700)), Some((10, 20))));
        assert!(!g.pending());
        assert!(g.take_due(t0 + Duration::from_secs(60)).is_none(), "nothing written twice");
    }

    #[test]
    fn exit_flushes_what_is_pending_and_a_minimised_window_is_ignored() {
        let t0 = Instant::now();
        let mut g = GeomSaver::default();
        g.note_size((0, 0), t0);
        assert!(!g.pending());
        g.note_pos((5, 6), t0);
        assert_eq!(g.take_now(), Some((None, Some((5, 6)))));
        assert_eq!(g.take_now(), None);
    }

    #[test]
    fn recording_geometry_reports_whether_anything_changed() {
        let mut s = GraphicsSettings::default();
        assert!(record_geometry(&mut s, (Some((1500, 800)), Some((10, 10)))));
        assert_eq!(s.window_size, Some((1500, 800)));
        assert_eq!(s.window_pos, Some((10, 10)));
        assert!(!record_geometry(&mut s, (Some((1500, 800)), Some((10, 10)))), "same values: no write");
        assert!(record_geometry(&mut s, (Some((5, 5)), None)));
        assert_eq!(s.window_size, Some((WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT)));
        assert_eq!(s.window_pos, Some((10, 10)), "a size-only change keeps the place");
    }

    #[test]
    fn the_display_copy_has_no_money_words_and_is_short() {
        use crate::copy_lint::{banned_in, banned_phrases_in, BANNED_MONEY_WORDS};
        let mut lines = vec![DISPLAY_LABEL, FRAMELESS_HINT];
        lines.extend(WindowMode::ALL.iter().map(|m| m.label()));
        for line in lines {
            assert!(banned_in(line, BANNED_MONEY_WORDS).is_empty(), "{line}");
            assert!(banned_phrases_in(line).is_empty(), "{line}");
            assert!(line.len() <= 48, "{line}");
        }
        assert_eq!(FRAMELESS_HINT, "No title bar. Move it with Super + arrow keys.");
    }
}
