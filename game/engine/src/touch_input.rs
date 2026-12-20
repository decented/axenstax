//! Touch input for Android and WASM — converts touch events to `PlayerIntent` and draws the
//! on-screen control overlay.
//!
//! ## Default layout (Minecraft Bedrock / Education parity)
//!
//! The scheme mirrors what a player coming from Minecraft on a touchscreen
//! Chromebook/tablet already knows (the "Joystick + Split-Controls" scheme —
//! crosshair in the centre, dedicated action buttons):
//!
//! ```text
//!  [Pause][Chat]                                         [View]
//!                                                              [Zoom]
//!
//!                            (drag anywhere = look)
//!
//!                                                   [Place][Break]
//!     (  joystick  )                               [Sneak][Jump ]
//!                          [ hotbar 1..9 ] [Inv]
//! ```
//!
//! - **Bottom-left** — floating virtual joystick (move; push to the edge to
//!   sprint). A faint "home" ring shows where to plant the thumb before it's
//!   grabbed.
//! - **Bottom-right** — the 2×2 action cluster: Jump + Sneak on the lower row,
//!   Break (mine) + Place above. Aim with the centre crosshair, press to act.
//! - **Bottom-centre** — the 9-slot hotbar (drawn by `hud_ui`) with an
//!   Inventory button at its right end.
//! - **Top corners** — Pause/Chat (left), View/Zoom (right).
//! - Everything else is the look surface — drag to rotate the camera. The
//!   joystick and the look-drag use separate touch ids, so a left thumb moves
//!   while a right thumb (or any second finger) looks, simultaneously.
//! - Left-handed controls exchange the two sides inside the usable area.
//!   Only placements change. Keep drag directions, icons and slot order.
//!
//! ## Single source of truth for button rects
//!
//! [`TouchLayout::buttons`] returns each button's rectangle as a pure function of the
//! screen size. BOTH hit-testing ([`TouchInput::classify_zone`], in physical
//! px) and drawing ([`draw_touch_overlay`], in egui points) read it, so the
//! drawn button and its tappable zone can never drift apart — the failure mode
//! of the previous tiny-circle overlay, where the visible button and the hit
//! zone were computed independently.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::player_intent::PlayerIntent;
use web_time::{Duration, Instant};

/// Platforms whose primary input is a touchscreen: the web build (phones,
/// tablets, touchscreen Chromebooks) and Android.
///
/// ONE const rather than a dozen copies of
/// `#[cfg(any(target_arch = "wasm32", target_os = "android"))]` scattered across
/// `lib.rs` and `game_loop.rs`. Touch needs every site to agree — event intake,
/// resize, the tick and frame intent merges, zoom, look, pause/chat buttons,
/// overlay draw, and per-frame edge clearing — and if one drifts you get a game
/// that draws controls it never reads, reads touches it never draws, or replays
/// every tap because the edges are never cleared.
///
/// A `bool` rather than a `cfg` because every touch code path COMPILES on every
/// platform (`touch_input` is target-agnostic; the OS text prompt lives in
/// `text_prompt.rs`, with a desktop backend that answers "cancelled"). `cfg!`
/// const-folds, so desktop pays nothing for the dead branch.
pub const TOUCH_PLATFORM: bool = cfg!(any(target_arch = "wasm32", target_os = "android"));

/// True where `text_prompt::request_text_prompt` can actually summon a soft
/// keyboard: the web (`window.prompt()`) and Android (the activity's text
/// dialog). On a touch device there, a menu text field is a tap-to-type button;
/// on desktop it stays an egui `TextEdit`.
pub const OS_KEYBOARD_PROMPT: bool = cfg!(any(target_arch = "wasm32", target_os = "android"));

/// Global "this is a touch device" flag, set once at WASM startup from
/// `navigator.maxTouchPoints` (and unconditionally by `android_main`). Read from places that can't reach a `TouchInput`
/// instance — the menu's text fields, which swap egui text entry (no soft
/// keyboard under winit+egui) for an OS-keyboard prompt on touch. Never changes
/// after startup, so `Relaxed` is fine.
static TOUCH_DEVICE: AtomicBool = AtomicBool::new(false);

/// Record whether this is a touch device. Called once at startup.
pub fn set_touch_device(v: bool) {
    TOUCH_DEVICE.store(v, Ordering::Relaxed);
}

/// True on a phone / tablet / touchscreen Chromebook (`maxTouchPoints > 0`).
pub fn is_touch_device() -> bool {
    TOUCH_DEVICE.load(Ordering::Relaxed)
}

/// Travel from rest to full speed in egui points. Hit-testing multiplies this
/// by the display scale exactly once, just as the painter does for the ring.
pub(crate) fn joy_radius(h: f32) -> f32 {
    (h * 0.12).clamp(44.0, 72.0)
}

/// Keep the idle stick clear of the swap box. On a squarer screen the box can
/// sit almost against the left edge, so plant the stick further up instead.
pub(crate) fn joystick_home(w: f32, h: f32) -> egui::Pos2 {
    let hotbar = crate::hud_ui::hotbar_geom(0.0, 0.0, w, h);
    let (left, top, _) = hotbar.offhand_box();
    let r = joy_radius(h);
    let inset = (h * 0.032).clamp(8.0, 18.0);
    let x = (w * 0.13).max(r + inset).min(150.0);
    let y = (h * 0.76).max(h - 2.0 * r - inset);
    let last_x = left - r - 7.0;
    if last_x >= r + inset {
        egui::pos2(x.min(last_x), y)
    } else {
        egui::pos2(x, y.min(top - r - 9.0))
    }
}

/// Leave Pause and the stick (including the knob at full travel) clear of
/// the Trials island briefing. On a narrow phone it fits between them.
pub(crate) fn doorway_area(screen: egui::Rect) -> egui::Rect {
    let mut area = crate::ui_safe_area::safe_rect(screen);
    let (w, h) = (screen.width(), screen.height());
    let home = joystick_home(w, h) + screen.min.to_vec2();
    let reach = 1.5 * joy_radius(h) + 6.0;
    if area.right() - (home.x + reach) >= 256.0 {
        area.min.x = area.min.x.max(home.x + reach);
    } else {
        let layout = ControlLayout::new(w, h);
        let below_pause = screen.top() + layout.inset + layout.corner + 8.0;
        area.min.y = below_pause.clamp(area.top(), area.bottom());
        area.max.y = (home.y - reach).clamp(area.top(), area.bottom());
    }
    area
}

/// A button rectangle, in whatever coordinate space the caller passes —
/// physical px for hit-testing, egui points for drawing. Self-consistent
/// because [`layout_buttons`] is the single source for both.
#[derive(Clone, Copy, Debug)]
pub struct BtnRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl BtnRect {
    fn from_center(cx: f32, cy: f32, half: f32) -> Self {
        BtnRect {
            x0: cx - half,
            y0: cy - half,
            x1: cx + half,
            y1: cy + half,
        }
    }
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    fn overlaps(&self, o: &BtnRect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
}

/// Workshop gestures use the existing Place and Break targets.
/// A press belongs to one context only, just like a Plan preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkshopControls {
    Off,
    Bellows,
    Paint,
}

/// The on-screen buttons, in priority order (checked first-to-last in
/// `classify_zone`, so earlier entries win any seam overlap).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    Jump,
    Sneak,
    Break,
    Place,
    Inventory,
    Pause,
    Chat,
    Perspective,
    Objective,
    Zoom,
    /// Tier 3 S8g — fire the grappling hook, or let go. Shown and hit-tested only while a hook
    /// is in the off-hand ([`TouchInput::grapple_shown`]).
    Grapple,
}

/// Geometry in usable display points. Reserve the right side of the hotbar
/// before sizing the two action columns. On narrow displays move them above
/// the hotbar and its status labels so all nine slots stay selectable.
struct ControlLayout {
    inset: f32,
    action: f32,
    bottom: f32,
    corner: f32,
}

impl ControlLayout {
    fn new(w: f32, h: f32) -> Self {
        let bar = crate::hud_ui::hotbar_geom(0.0, 0.0, w, h);
        let inset = (h * 0.032).clamp(8.0, 18.0);
        let available = w - inset - (bar.x + bar.total_w) - 7.0;
        let preferred = (h * 0.137).clamp(48.0, 82.0);
        // Two buttons and a gap of 14% of a button. Only shrink them to 44pt.
        let (action, bottom) = if available >= 2.14 * 44.0 {
            (preferred.min(available / 2.14), h - inset)
        } else {
            let lift = if w < 490.0 { 104.0 } else { 52.0 };
            (preferred.min((w * 0.16).max(44.0)), bar.y - lift)
        };
        // The three corner tools must fit above the main cluster even when
        // both optional tools are present. The primary controls take priority.
        let corner = (h * 0.092).clamp(44.0, 56.0)
            .min(((bottom - action * 2.14 - inset - 18.0) / 3.0).max(24.0));
        Self { inset, action, bottom, corner }
    }
}

/// The minimap sits to the left of View, leaving its own column for the
/// spyglass and grapple. A phone has less sky to spare than a tablet.
pub(crate) fn minimap_rect(w: f32, h: f32) -> egui::Rect {
    let l = ControlLayout::new(w, h);
    let right = w - l.inset - l.corner - 7.0;
    let after_inventory = l.inset + 3.0 * (l.corner + 6.0);
    let side = crate::minimap::MINIMAP_DISPLAY_PTS
        .min(h * 0.268).min(w * 0.21).min((right - after_inventory).max(0.0));
    egui::Rect::from_min_size(egui::pos2(right - side, l.inset), egui::Vec2::splat(side))
}

/// Objective text can be scrolled without turning the camera. The toggle
/// stays outside the card, even when the card has several pages of steps.
pub(crate) fn objective_rect(w: f32, h: f32) -> egui::Rect {
    let l = ControlLayout::new(w, h);
    let gutter = l.inset + l.corner + 8.0;
    let map = minimap_rect(w, h);
    let stick = joystick_home(w, h);
    let radius = joy_radius(h);
    let actions = l.inset + 2.14 * l.action;
    // In landscape fit between the controls where possible. Both layouts
    // mirror the controls, so use the same clearance on the left and right.
    let side = (w - map.left()).max(stick.x + radius).max(actions) + 8.0;
    // A compact landscape phone may have only 170 points between
    // controls. Keep that column instead of squeezing the reader between
    // the bottom of the map and the top of the action buttons.
    let (width, top, below) = if w > h && w - 2.0 * side >= 150.0 {
        let bar = crate::hud_ui::hotbar_geom(0.0, 0.0, w, h);
        ((w - 2.0 * side).min(470.0), gutter, bar.y - 52.0)
    } else {
        let width = (w - 2.0 * gutter).clamp(1.0, 470.0);
        let top = if map.left() < (w + width) * 0.5 {
            gutter.max(map.bottom() + 8.0)
        } else {
            gutter
        };
        (width, top, (stick.y - radius).min(l.bottom - 2.14 * l.action))
    };
    let height = (below - top - 8.0).max(1.0);
    egui::Rect::from_min_size(egui::pos2((w - width) * 0.5, top), egui::vec2(width, height))
}

/// Start captions beside Steps and below both the first button row and
/// two lines of Trial text. A tall tablet has 56-point corner buttons.
pub(crate) fn caption_start(w: f32, h: f32) -> egui::Pos2 {
    let l = ControlLayout::new(w, h);
    egui::pos2(
        l.inset + l.corner.max(42.0) + 8.0,
        (message_space(w, h).0.y + 56.0).max(l.inset + l.corner + 6.0),
    )
}

/// A transient line between the corner controls. In portrait there is no
/// useful gap, so start beneath the minimap. The width includes padding.
pub(crate) fn message_space(w: f32, h: f32) -> (egui::Pos2, f32) {
    let l = ControlLayout::new(w, h);
    let left = l.inset + 3.0 * (l.corner + 6.0);
    let map = minimap_rect(w, h);
    let right = map.left() - 6.0;
    if right - left >= 194.0 {
        (egui::pos2((right + left) / 2.0, l.inset), (right - left).min(550.0))
    } else {
        let edge = l.inset + l.corner + 8.0;
        // On a narrow portrait phone the map can shrink below the height
        // of Inventory. Clear both before starting a Plan message.
        (egui::pos2(w * 0.5, (map.bottom() + 8.0).max(edge)), (w - 2.0 * edge).max(104.0))
    }
}

/// Hit-testing passes physical pixels and painting passes points. Compute in
/// points in both cases before converting the finished rectangles as a unit.
pub fn layout_buttons(w: f32, h: f32, ppp: f32) -> [(ButtonKind, BtnRect); 11] {
    let ppp = ppp.max(0.5);
    let (w, h) = (w / ppp, h / ppp);
    let ControlLayout { inset, action, bottom, corner } = ControlLayout::new(w, h);
    let button = |kind, x: f32, y: f32, side: f32| {
        (kind, BtnRect::from_center((x + side / 2.0) * ppp, (y + side / 2.0) * ppp, side / 2.0 * ppp))
    };
    let right = w - inset - action;
    let left = right - 1.14 * action;
    let lower = bottom - action;
    let upper = lower - 1.14 * action;
    let step = corner + 6.0;
    let edge = w - inset - corner;

    // Keep Inventory next to the hotbar when the full button fits. A tablet
    // with less room on the right gets it next to Chat, never over slot nine.
    let bar = crate::hud_ui::hotbar_geom(0.0, 0.0, w, h);
    let next_slot = bar.x + bar.total_w + 7.0;
    let (inv_x, inv_y) = if next_slot + corner + 7.0 <= left {
        (next_slot, bar.y + (bar.slot - corner) / 2.0)
    } else {
        (inset + 2.0 * step, inset)
    };
    [
        button(ButtonKind::Jump, right, lower, action),
        button(ButtonKind::Break, right, upper, action),
        button(ButtonKind::Sneak, left, lower, action),
        button(ButtonKind::Place, left, upper, action),
        button(ButtonKind::Inventory, inv_x, inv_y, corner),
        button(ButtonKind::Pause, inset, inset, corner),
        button(ButtonKind::Chat, inset + step, inset, corner),
        button(ButtonKind::Perspective, edge, inset, corner),
        button(ButtonKind::Objective, inset, inset + step, corner),
        button(ButtonKind::Zoom, edge, inset + 2.0 * step, corner),
        button(ButtonKind::Grapple, edge, inset + step, corner),
    ]
}

/// Position controls inside the usable area, before adding any cut-out
/// offsets. Keep the original coordinate system for movement and looking.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TouchLayout {
    #[default]
    Standard,
    LeftHanded,
}

impl TouchLayout {
    fn hud_key() -> egui::Id {
        egui::Id::new("touch_layout")
    }

    /// Passive HUD elements (map, hints, chat and off-hand) share the input
    /// layout for this pass, scoped to this egui context.
    pub(crate) fn for_hud(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(Self::hud_key()).unwrap_or_default())
    }

    fn x(self, width: f32, x: f32) -> f32 {
        match self {
            Self::Standard => x,
            Self::LeftHanded => width - x,
        }
    }

    pub(crate) fn place_rect(self, width: f32, rect: egui::Rect) -> egui::Rect {
        match self {
            Self::Standard => rect,
            Self::LeftHanded => rect.translate(egui::vec2(width - rect.right() - rect.left(), 0.0)),
        }
    }

    fn buttons(self, w: f32, h: f32, ppp: f32) -> [(ButtonKind, BtnRect); 11] {
        let mut buttons = layout_buttons(w, h, ppp);
        if self == Self::LeftHanded {
            for (_, b) in &mut buttons {
                (b.x0, b.x1) = (w - b.x1, w - b.x0);
            }
        }
        buttons
    }

    fn stick(self, w: f32, h: f32) -> egui::Pos2 {
        let home = joystick_home(w, h);
        egui::pos2(self.x(w, home.x), home.y)
    }

    pub(crate) fn hint(self, w: f32, h: f32) -> (egui::Pos2, f32) {
        let (anchor, width) = message_space(w, h);
        (egui::pos2(self.x(w, anchor.x), anchor.y), width)
    }

    /// A steady weather cue fits below the Steps button, outside the
    /// objective, minimap, hint and reticle, on either side of the screen.
    pub(crate) fn rain_cue(self, w: f32, h: f32) -> egui::Rect {
        let l = ControlLayout::new(w, h);
        let rect = egui::Rect::from_min_size(
            egui::pos2(l.inset, l.inset + 2.0 * (l.corner + 6.0)), egui::vec2(42.0, 32.0),
        );
        self.place_rect(w, rect)
    }

    /// The nine slots stay centred and numbered from left to right. Only
    /// the swap box changes ends, including its narrow-screen fallback.
    pub(crate) fn offhand(self, bar: &crate::hud_ui::HotbarGeom) -> (f32, f32, f32) {
        let (x, y, side) = bar.offhand_box();
        match self {
            Self::Standard => (x, y, side),
            Self::LeftHanded => (bar.x + bar.total_w + (bar.x - x) - side, y, side),
        }
    }
}

/// Touch zone a press landed in.
enum TouchZone {
    Reading,
    Joystick,
    Look,
    Hotbar(usize),
    /// The off-hand box beside the hotbar.
    Offhand,
    Button(ButtonKind),
}

pub struct TouchInput {
    layout: TouchLayout,
    // Virtual joystick (own touch id).
    joystick_id: Option<u64>,
    joystick_origin: (f32, f32),
    joystick_current: (f32, f32),

    // Look drag (own touch id).
    look_id: Option<u64>,
    look_prev: (f32, f32),
    look_dx: f64,
    look_dy: f64,

    // Hold buttons track their OWN touch id so lifting another finger (e.g. the
    // joystick) doesn't release them — the bug in the previous overlay.
    break_id: Option<u64>,
    /// Off-hand release (slice 5) — the finger holding the Place button, so
    /// `place_held` (a raised shield) releases when ITS finger lifts.
    place_id: Option<u64>,
    sneak_id: Option<u64>,
    zoom_id: Option<u64>,
    /// The finger holding the Jump button, so `jump_down` lasts as long as it does.
    jump_id: Option<u64>,
    // Physics samples at 20 Hz. A tap can start and finish between two ticks,
    // even with a render frame (and its end_frame) in between.
    jump_pending: bool,
    flight_pending: bool,
    last_jump_press: Option<Instant>,

    // Per-frame edge presses (consumed at end_frame) + holds.
    pub jump_pressed: bool,
    /// The Jump button is held down (a level, where `jump_pressed` is the
    /// one-frame edge). It is what `PlayerIntent::jump_held` carries, so holding
    /// the button swims up in water and keeps jumping on land, as Space does.
    pub jump_down: bool,
    pub break_held: bool,
    pub place_pressed: bool,
    /// The Place button is held down (a hold, where `place_pressed` is the
    /// one-frame edge): raises a shield (`PlayerIntent::use_held`).
    pub place_held: bool,
    pub sneak_held: bool,
    pub zoom_held: bool,
    pub pause_pressed: bool,
    pub chat_pressed: bool,
    pub inventory_pressed: bool,
    pub camera_cycle: bool,
    /// A tap on the off-hand box this frame (swap hands). Edge, cleared by `end_frame`.
    pub swap_hands: bool,
    /// Tier 3 S8g — a tap on the Grapple button this frame. Edge, cleared by `end_frame`.
    pub grapple_pressed: bool,
    /// Tier 3 S8g — a grappling hook is in the off-hand, so the Grapple button is drawn and
    /// takes taps. Set by the game loop every frame.
    pub grapple_shown: bool,
    /// The world allows the Chat button. Hidden buttons leave their area free to look.
    pub chat_enabled: bool,
    /// A spyglass is available, or zoom is a painting aid in the skin editor.
    zoom_enabled: bool,
    /// A Trial has a steps button. Some(true) means the sheet is on screen.
    pub objective: Option<bool>,
    /// The last painted card can be shorter than the available space.
    pub(crate) objective_height: Option<f32>,
    objective_pressed: bool,
    workshop: WorkshopControls,
    paint_pressed: bool,
    dab_pressed: bool,
    /// During a Plan preview three buttons take the preview's own actions.
    positioning_plan: bool,
    rotate_pressed: bool,
    confirm_pressed: bool,
    pub hotbar_select: Option<usize>,

    // Screen size in PHYSICAL px (winit reports touch + size in physical px).
    screen_origin: egui::Pos2,
    screen_w: f32,
    screen_h: f32,
    // devicePixelRatio (egui points → physical px). Used to place the hotbar
    // hit-band at the SAME geometry `hud_ui` draws it, so a tapped slot is the
    // slot you see — the buttons already share `layout_buttons`; this gives the
    // hotbar the same single-source guarantee.
    pixels_per_point: f32,

    /// True while the player is dead, in a menu or in any panel: the buttons are
    /// hidden and a new touch is ignored (the menu owns it). See
    /// [`Self::set_suspended`].
    suspended: bool,
    pause_only: bool,
    doorway_card: bool,

    /// Tripped on the first touch event. Latches the overlay on for the rest of
    /// the session.
    pub any_touch_seen: bool,
    /// Set once a real mouse motion is seen. Lets a desktop dev with a
    /// touchscreen dismiss the overlay until they actually tap — see
    /// [`Self::controls_visible`].
    mouse_seen: bool,
}

impl Default for TouchInput {
    fn default() -> Self {
        Self::new()
    }
}

impl TouchInput {
    pub fn new() -> Self {
        Self {
            layout: TouchLayout::Standard,
            joystick_id: None,
            joystick_origin: (0.0, 0.0),
            joystick_current: (0.0, 0.0),
            look_id: None,
            look_prev: (0.0, 0.0),
            look_dx: 0.0,
            look_dy: 0.0,
            break_id: None,
            place_id: None,
            sneak_id: None,
            zoom_id: None,
            jump_id: None,
            jump_pending: false,
            flight_pending: false,
            last_jump_press: None,
            jump_pressed: false,
            jump_down: false,
            break_held: false,
            place_pressed: false,
            place_held: false,
            sneak_held: false,
            zoom_held: false,
            pause_pressed: false,
            chat_pressed: false,
            inventory_pressed: false,
            camera_cycle: false,
            swap_hands: false,
            grapple_pressed: false,
            grapple_shown: false,
            chat_enabled: true,
            zoom_enabled: true,
            objective: None,
            objective_height: None,
            objective_pressed: false,
            workshop: WorkshopControls::Off,
            paint_pressed: false,
            dab_pressed: false,
            positioning_plan: false,
            rotate_pressed: false,
            confirm_pressed: false,
            hotbar_select: None,
            screen_origin: egui::Pos2::ZERO,
            screen_w: 1280.0,
            screen_h: 720.0,
            pixels_per_point: 1.0,
            suspended: false,
            pause_only: false,
            doorway_card: false,
            any_touch_seen: false,
            mouse_seen: false,
        }
    }

    pub fn set_screen_size(&mut self, w: f32, h: f32) {
        self.screen_origin = egui::Pos2::ZERO;
        self.screen_w = w;
        self.screen_h = h;
    }

    /// Record the current devicePixelRatio (egui points → physical px) so the
    /// hotbar hit-band matches where `hud_ui` draws the slots.
    pub fn set_pixels_per_point(&mut self, ppp: f32) {
        self.pixels_per_point = ppp.max(0.5);
    }

    /// Screen size in physical px and the scale that draws the HUD, together.
    /// The caller reads the scale from the window (`scale_factor` times egui's
    /// zoom), NOT from egui's `pixels_per_point()`, which stays 1.0 until egui
    /// has run its first frame.
    pub fn set_display(&mut self, w: f32, h: f32, ppp: f32) {
        self.set_screen_size(w, h);
        self.set_pixels_per_point(ppp);
    }

    /// An existing finger cannot take over a different control on a swap.
    pub(crate) fn set_left_handed(&mut self, enabled: bool) {
        let layout = if enabled { TouchLayout::LeftHanded } else { TouchLayout::Standard };
        if self.layout != layout {
            self.release_all();
            self.layout = layout;
        }
    }

    pub(crate) fn begin_hud(&self, ctx: &egui::Context) {
        let key = TouchLayout::hud_key();
        ctx.data_mut(|d| {
            if d.get_temp::<TouchLayout>(key).unwrap_or_default() != self.layout {
                d.insert_temp(key, self.layout);
            }
        });
    }

    /// Current usable area in physical window coordinates, including an
    /// asymmetric cut-out. Moving it invalidates any gestures in progress.
    pub(crate) fn set_safe_rect(&mut self, rect: egui::Rect, ppp: f32) {
        if self.screen_origin != rect.min || self.screen_w != rect.width()
            || self.screen_h != rect.height() || self.pixels_per_point != ppp
        {
            self.release_all();
        }
        self.set_display(rect.width(), rect.height(), ppp);
        self.screen_origin = rect.min;
    }

    /// Hide the buttons and ignore new touches while the player is dead or a
    /// menu or panel is open, so a tap never reaches the world from behind it and
    /// nothing is drawn over the death screen. On either edge (open or close)
    /// every held finger, button and drag is dropped: a stick or button held
    /// across the change must not stay stuck, and a drag that started in a menu
    /// must not turn into a look when it closes (its finger has no id here, so
    /// its moves are ignored).
    pub fn set_suspended(&mut self, suspended: bool) {
        if self.suspended != suspended {
            self.release_all();
            self.suspended = suspended;
        }
    }

    /// A host pause or handover stops gameplay. Keep the menu reachable so
    /// a joining player can still leave. Edges cannot queue through a freeze.
    pub(crate) fn set_pause_only(&mut self, held: bool) {
        if self.pause_only != held {
            self.release_all();
            self.pause_only = held;
        }
    }

    /// Stop on entering a Trials doorway, dropping held actions and pending
    /// look. A fresh stick drag steps away and continues when the card closes.
    pub(crate) fn set_doorway_card(&mut self, open: bool) {
        if open && !self.doorway_card {
            self.release_all();
        }
        self.doorway_card = open;
    }

    /// A finger already holding Break must never confirm a newly opened Plan.
    /// Cancel and Turn likewise belong to the preview that showed them.
    pub(crate) fn set_positioning_plan(&mut self, active: bool) {
        if self.positioning_plan != active {
            self.release_all();
            self.positioning_plan = active;
        }
    }

    pub(crate) fn set_workshop_controls(&mut self, controls: WorkshopControls) {
        if self.workshop != controls {
            self.release_all();
            self.workshop = controls;
        }
    }

    pub(crate) fn take_paint_pressed(&mut self) -> bool {
        std::mem::take(&mut self.paint_pressed) && self.workshop == WorkshopControls::Paint
    }

    /// Only the local Workshop reads these. A hold drives the Bellows across
    /// consecutive frames, while a single tap on Dab can paint one pixel even
    /// when the finger lifts before the next frame.
    pub(crate) fn pumping(&self) -> bool {
        self.workshop == WorkshopControls::Bellows && self.place_held
    }

    pub(crate) fn painting(&self) -> bool {
        self.workshop == WorkshopControls::Paint && (self.break_held || self.dab_pressed)
    }

    /// Two quick taps can land on consecutive frames with no idle frame
    /// between them. Each still starts its own undoable stroke.
    pub(crate) fn dab_started(&self) -> bool {
        self.dab_pressed
    }

    /// Drop every finger, hold, edge and drag. Keeps the screen size, the scale
    /// and the "a touch was seen" latch.
    pub fn release_all(&mut self) {
        self.end_frame();
        self.joystick_id = None;
        self.joystick_current = self.joystick_origin;
        self.look_id = None;
        self.break_id = None;
        self.place_id = None;
        self.sneak_id = None;
        self.zoom_id = None;
        self.jump_id = None;
        self.jump_pending = false;
        self.flight_pending = false;
        self.last_jump_press = None;
        self.jump_down = false;
        self.break_held = false;
        self.place_held = false;
        self.sneak_held = false;
        self.zoom_held = false;
    }

    /// Note a real mouse motion (so a desktop+touchscreen dev isn't shown the
    /// overlay until they tap).
    pub fn note_mouse(&mut self) {
        self.mouse_seen = true;
    }

    /// Whether to draw the touch overlay. Shows immediately on a touch device
    /// (so the controls are visible before the first tap — a Minecraft player
    /// expects to SEE them on load), unless a mouse has been used and no touch
    /// has happened yet. Any touch latches it on for good.
    pub fn controls_visible(&self) -> bool {
        !self.suspended && (self.any_touch_seen || (is_touch_device() && !self.mouse_seen))
    }

    /// Putting the spyglass away ends the gesture. Re-equipping it needs a fresh press.
    pub fn set_zoom_enabled(&mut self, enabled: bool) {
        self.zoom_enabled = enabled;
        if !enabled {
            self.zoom_id = None;
            self.zoom_held = false;
        }
    }

    /// Painting and hit-testing use the same availability rules.
    fn button_visible(&self, kind: ButtonKind) -> bool {
        if self.pause_only || self.doorway_card {
            return kind == ButtonKind::Pause;
        }
        match kind {
            ButtonKind::Grapple => self.grapple_shown,
            ButtonKind::Zoom => self.zoom_enabled,
            ButtonKind::Chat => self.chat_enabled,
            ButtonKind::Objective => self.objective.is_some(),
            _ => true,
        }
    }

    fn classify_zone(&self, x: f32, y: f32) -> TouchZone {
        let (x, y) = (x - self.screen_origin.x, y - self.screen_origin.y);
        let w = self.screen_w.max(1.0);
        let h = self.screen_h.max(1.0);

        let ppp = self.pixels_per_point.max(0.5);

        // 1. Explicit button rects win (checked first, in priority order).
        for (kind, rect) in self.layout.buttons(w, h, ppp) {
            if !self.button_visible(kind) {
                continue;
            }
            if rect.contains(x, y) {
                return TouchZone::Button(kind);
            }
        }

        if self.pause_only {
            return TouchZone::Reading;
        }
        // In a doorway only the visible stick and Pause belong to the game.
        // A drag on the card never gets a gameplay id, even if it later
        // crosses the stick or another finger walks out of the doorway.
        if self.doorway_card {
            let home = joystick_home(w / ppp, h / ppp);
            if home.distance(egui::pos2(x / ppp, y / ppp)) <= joy_radius(h / ppp) {
                return TouchZone::Joystick;
            }
            return TouchZone::Reading;
        }
        // 2. Hotbar band (bottom-centre) — exact slot rects shared with the
        //    drawn hotbar via `hud_ui::hotbar_geom`, so the tapped slot is the
        //    one you see (the old hardcoded 0.31..0.69 fractions drifted off the
        //    fixed-width hotbar on wide screens). Web is single-player, so the
        //    viewport is the whole screen; points → physical px via ppp.
        let g = crate::hud_ui::hotbar_geom(0.0, 0.0, w / ppp, h / ppp);
        let x0 = g.x * ppp;
        let y0 = g.y * ppp;
        let slot_px = (g.slot + g.gap) * ppp;
        let total_px = g.total_w * ppp;
        // The off-hand box shares the hotbar's geometry (`offhand_box`), so the
        // box you tap is the one drawn; it beats the joystick quadrant it sits in.
        let (ox, oy, side) = self.layout.offhand(&g);
        let (ox, oy, side) = (ox * ppp, oy * ppp, side * ppp);
        if x >= ox && x <= ox + side && y >= oy && y <= oy + side {
            return TouchZone::Offhand;
        }
        // Tappable anywhere on the hotbar row down to the screen bottom.
        if y >= y0 && x >= x0 && x <= x0 + total_px {
            let slot = ((x - x0) / slot_px) as usize;
            return TouchZone::Hotbar(slot.min(8));
        }

        if self.objective == Some(true) {
            let mut card = objective_rect(w / ppp, h / ppp);
            if let Some(height) = self.objective_height {
                card.max.y = card.bottom().min(card.top() + height);
            }
            if card.contains(egui::pos2(x / ppp, y / ppp)) {
                return TouchZone::Reading;
            }
        }

        let rel_x = self.layout.x(w, x) / w;
        let rel_y = y / h;

        // 3. Joystick — lower corner on the movement side.
        let home = self.layout.stick(w / ppp, h / ppp);
        if (rel_x < 0.30 && rel_y > 0.45)
            || home.distance(egui::pos2(x / ppp, y / ppp)) <= joy_radius(h / ppp)
        {
            return TouchZone::Joystick;
        }

        // 4. Everything else looks.
        TouchZone::Look
    }

    pub fn on_touch_start(&mut self, id: u64, x: f32, y: f32) {
        self.any_touch_seen = true;
        let local = egui::pos2(x, y) - self.screen_origin;
        if local.x < 0.0 || local.y < 0.0 || local.x >= self.screen_w || local.y >= self.screen_h {
            return;
        }
        if self.suspended {
            // A menu, panel or the death screen owns this finger.
            return;
        }
        // A finger owns one gesture until it lifts. Repeated starts and a
        // second finger landing on an occupied control cannot steal a hold.
        let owners = [
            self.joystick_id, self.look_id, self.jump_id, self.place_id,
            self.break_id, self.sneak_id, self.zoom_id,
        ];
        if owners.contains(&Some(id)) {
            return;
        }
        match self.classify_zone(x, y) {
            TouchZone::Joystick if self.joystick_id.is_none() => {
                self.joystick_id = Some(id);
                self.joystick_origin = (x, y);
                self.joystick_current = (x, y);
            }
            TouchZone::Look if self.look_id.is_none() => {
                self.look_id = Some(id);
                self.look_prev = (x, y);
            }
            TouchZone::Hotbar(slot) => {
                self.hotbar_select = Some(slot);
            }
            TouchZone::Offhand => self.swap_hands = true,
            TouchZone::Button(kind) => match kind {
                ButtonKind::Jump if self.jump_id.is_none() => self.press_jump(id, Instant::now()),
                ButtonKind::Objective => self.objective_pressed = true,
                ButtonKind::Inventory if self.positioning_plan => self.rotate_pressed = true,
                ButtonKind::Break if self.positioning_plan => self.confirm_pressed = true,
                ButtonKind::Place if self.positioning_plan => self.place_pressed = true,
                ButtonKind::Place if self.workshop == WorkshopControls::Paint => self.paint_pressed = true,
                ButtonKind::Place if self.place_id.is_none() => {
                    self.place_pressed = true;
                    self.place_held = true;
                    self.place_id = Some(id);
                }
                ButtonKind::Inventory => self.inventory_pressed = true,
                ButtonKind::Pause => self.pause_pressed = true,
                ButtonKind::Chat => self.chat_pressed = true,
                ButtonKind::Perspective => self.camera_cycle = true,
                ButtonKind::Break if self.break_id.is_none() => {
                    self.dab_pressed = self.workshop == WorkshopControls::Paint;
                    self.break_held = true;
                    self.break_id = Some(id);
                }
                ButtonKind::Sneak if self.sneak_id.is_none() => {
                    self.sneak_held = true;
                    self.sneak_id = Some(id);
                }
                ButtonKind::Zoom if self.zoom_id.is_none() => {
                    self.zoom_held = true;
                    self.zoom_id = Some(id);
                }
                ButtonKind::Grapple => self.grapple_pressed = true,
                ButtonKind::Jump | ButtonKind::Place | ButtonKind::Break
                | ButtonKind::Sneak | ButtonKind::Zoom => {}
            },
            TouchZone::Reading | TouchZone::Joystick | TouchZone::Look => {}
        }
    }

    fn press_jump(&mut self, id: u64, now: Instant) {
        self.jump_id = Some(id);
        self.jump_down = true;
        self.jump_pressed = true;
        self.jump_pending = true;
        // Match keyboard Jump's 450 ms window. Each pair toggles once.
        // Player::tick applies the game mode's flight rules to every input source.
        if self.last_jump_press.is_some_and(|last| {
            now.saturating_duration_since(last) < Duration::from_millis(450)
        }) {
            self.flight_pending = true;
            self.last_jump_press = None;
        } else {
            self.last_jump_press = Some(now);
        }
    }

    pub fn on_touch_move(&mut self, id: u64, x: f32, y: f32) {
        if self.joystick_id == Some(id) {
            self.joystick_current = (x, y);
        }
        if self.look_id == Some(id) {
            // Accumulate the RAW physical-px drag delta. Sensitivity + DPR
            // scaling are applied where it's consumed (`game_loop` rotates the
            // camera by `look_dx / pixels_per_point * sensitivity`), so a given
            // finger travel turns the view by the same amount at any
            // `devicePixelRatio` — the previous fixed `* 0.003` on physical px
            // made a high-DPR tablet 2–3× more sensitive than a 1× screen.
            self.look_dx += (x - self.look_prev.0) as f64;
            self.look_dy += (y - self.look_prev.1) as f64;
            self.look_prev = (x, y);
        }
    }

    pub fn on_touch_end(&mut self, id: u64) {
        if self.joystick_id == Some(id) {
            self.joystick_id = None;
            self.joystick_current = self.joystick_origin;
        }
        if self.look_id == Some(id) {
            self.look_id = None;
        }
        // Holds release only when THEIR finger lifts (not any finger).
        if self.break_id == Some(id) {
            self.break_held = false;
            self.break_id = None;
        }
        if self.place_id == Some(id) {
            self.place_held = false;
            self.place_id = None;
        }
        if self.sneak_id == Some(id) {
            self.sneak_held = false;
            self.sneak_id = None;
        }
        if self.zoom_id == Some(id) {
            self.zoom_held = false;
            self.zoom_id = None;
        }
        if self.jump_id == Some(id) {
            self.jump_down = false;
            self.jump_id = None;
        }
    }

    /// Sample the movement buttons once per simulation tick. A tap that has
    /// already ended supplies a single tick of Jump, including on the wire.
    pub fn take_tick_intent(&mut self) -> PlayerIntent {
        let mut intent = self.to_intent();
        // The frame handler consumes these as Plan actions. They must never
        // look like a break or a use to the simulation or a remote host.
        if self.positioning_plan {
            intent.break_block = false;
            intent.place_block = false;
            intent.use_held = false;
        }
        intent.jump_pressed = std::mem::take(&mut self.jump_pending);
        intent.jump_held |= intent.jump_pressed;
        intent.toggle_flight = std::mem::take(&mut self.flight_pending);
        intent
    }

    /// Ignore thumb jitter in the inner 12% of the ring. Scale the remaining
    /// travel radially so dragging past the rim preserves the bearing.
    fn stick(&self) -> (f32, f32, bool) {
        const DEAD_ZONE: f32 = 0.12;
        let ppp = self.pixels_per_point;
        let radius = joy_radius(self.screen_h / ppp) * ppp;
        let dx = self.joystick_current.0 - self.joystick_origin.0;
        let dy = self.joystick_current.1 - self.joystick_origin.1;
        let distance = dx.hypot(dy);
        let travel = distance / radius;
        if self.joystick_id.is_none() || travel <= DEAD_ZONE {
            return (0.0, 0.0, false);
        }
        let strength = (travel.min(1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE);
        (-dy / distance * strength, dx / distance * strength, travel > 0.92)
    }

    pub fn to_intent(&self) -> PlayerIntent {
        let (move_forward, move_right, sprint) = self.stick();
        PlayerIntent {
            move_forward,
            move_right,
            look_dx: self.look_dx,
            look_dy: self.look_dy,
            sprint,
            sneak: self.sneak_held,
            jump_held: self.jump_down,
            jump_pressed: self.jump_pressed,
            toggle_flight: false,
            break_block: if self.positioning_plan {
                self.confirm_pressed && !self.place_pressed
            } else {
                // Dab is a stroke even if the crosshair misses the body.
                // Never mine or attack behind the mannequin.
                self.workshop != WorkshopControls::Paint && self.break_held
            },
            place_block: self.place_pressed && (self.positioning_plan || self.workshop != WorkshopControls::Bellows),
            use_held: self.place_held && self.workshop != WorkshopControls::Bellows,
            guarding: false,
            sighting: false, // set per tick by the game loop (a spyglass look)
            toggle_inventory: self.inventory_pressed,
            drop_item: false, // BRIDGE: touch UI has no Q-equivalent yet
            pause: self.pause_pressed,
            hotbar_select: self.hotbar_select,
            scroll_delta: 0.0,
            toggle_debug: false,
            cursor_captured: true,
            rotate_ghost_ccw: false,
            rotate_ghost_cw: self.positioning_plan && self.rotate_pressed,
            toggle_explorer: false, // Explore is inside the inventory.
            workshop_eyedropper: false, // BRIDGE: touch UI has no Workshop editor keys yet
            workshop_cycle_symmetry: false,
            workshop_pin: false, // BRIDGE: touch UI has no Workshop pin key yet
            workshop_gallery: false, // BRIDGE: touch UI has no Workshop Wardrobe key yet
            workshop_toggle_mode: false, // BRIDGE: touch UI has no Workshop mode key yet
            workshop_undo: false, // BRIDGE: touch UI has no Workshop undo key yet
            workshop_redo: false, // BRIDGE: ditto (Campaign S)
            workshop_picker: false, // BRIDGE: ditto
            workshop_paint_panel: false, // BRIDGE: ditto
            workshop_limbs: false, // BRIDGE: ditto
            workshop_tool_cycle: false, // BRIDGE: ditto
            workshop_fill: false, // BRIDGE: ditto
            workshop_grid: false, // BRIDGE: ditto
            shift_down: false, // BRIDGE: touch has no modifier key
            camera_cycle: self.camera_cycle,
            swap_hands: self.swap_hands,
            pick_block: false, // BRIDGE: no touch binding — keyboard + mouse only
            grapple: self.grapple_pressed,
            grapple_fire: false,
            grapple_release: false,
            terrain_unknown_holds: false,
        }
    }

    /// Accumulated look-drag delta in RAW physical px since the last
    /// `end_frame`. The consumer divides by `pixels_per_point` and applies the
    /// look sensitivity (touch has no pointer-lock, so it can't ride the mouse
    /// `cursor_captured` path).
    pub fn look_delta(&self) -> (f64, f64) {
        (self.look_dx, self.look_dy)
    }

    /// Take the "chat button tapped this frame" edge (cleared on read) — the
    /// caller pops the OS keyboard and submits a command, so it must read this
    /// before `end_frame`.
    pub fn take_chat_pressed(&mut self) -> bool {
        std::mem::take(&mut self.chat_pressed) && self.chat_enabled
    }

    pub(crate) fn take_objective_pressed(&mut self) -> bool {
        std::mem::take(&mut self.objective_pressed) && self.objective.is_some()
    }

    /// Take the "pause button tapped this frame" edge (cleared on read).
    pub fn take_pause_pressed(&mut self) -> bool {
        std::mem::take(&mut self.pause_pressed)
    }

    /// Clear per-frame edges. Call at end of each frame. Holds (jump / break /
    /// sneak / zoom) persist until their finger lifts.
    pub fn end_frame(&mut self) {
        self.look_dx = 0.0;
        self.look_dy = 0.0;
        self.jump_pressed = false;
        self.place_pressed = false;
        self.pause_pressed = false;
        self.chat_pressed = false;
        self.hotbar_select = None;
        self.objective_pressed = false;
        self.paint_pressed = false;
        self.dab_pressed = false;
        self.rotate_pressed = false;
        self.confirm_pressed = false;
        self.inventory_pressed = false;
        self.camera_cycle = false;
        self.swap_hands = false;
        self.grapple_pressed = false;
    }
}

// ─────────────────────────── Overlay drawing ───────────────────────────────

/// Charcoal translucent fill + white icons = Minecraft Bedrock button style.
fn button_fill(active: bool) -> egui::Color32 {
    if active {
        egui::Color32::from_rgba_unmultiplied(70, 120, 165, 190)
    } else {
        egui::Color32::from_rgba_unmultiplied(18, 20, 28, 140)
    }
}

const ICON_COL: egui::Color32 = egui::Color32::from_rgba_premultiplied(238, 240, 248, 235);

fn draw_button(p: &egui::Painter, rect: egui::Rect, kind: ButtonKind, active: bool, touch: &TouchInput) {
    let radius = rect.height() * 0.22;
    p.rect_filled(rect, radius, button_fill(active));
    p.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.5_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 50)),
        egui::StrokeKind::Inside,
    );
    let plan = touch.positioning_plan;
    let label = match kind {
        ButtonKind::Inventory if plan => Some("Turn"),
        ButtonKind::Break if plan => Some("Build"),
        ButtonKind::Place if plan => Some("Cancel"),
        ButtonKind::Place if touch.workshop == WorkshopControls::Bellows => Some("Pump"),
        ButtonKind::Place if touch.workshop == WorkshopControls::Paint => Some("Paint"),
        ButtonKind::Break if touch.workshop == WorkshopControls::Paint => Some("Dab"),
        ButtonKind::Objective if active => Some("Hide"),
        ButtonKind::Objective => Some("Steps"),
        _ => None,
    };
    if let Some(label) = label {
        let font = egui::FontId::proportional((rect.width() * 0.28).min(16.0));
        p.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, crate::brand::STONE);
    } else {
        draw_icon(p, rect, kind);
    }
}

fn draw_icon(p: &egui::Painter, rect: egui::Rect, kind: ButtonKind) {
    let c = rect.center();
    let i = rect.height() * 0.27; // icon half-extent
    let col = ICON_COL;
    match kind {
        ButtonKind::Objective => {} // labelled in draw_button
        ButtonKind::Jump => {
            let pts = vec![
                egui::pos2(c.x, c.y - i),
                egui::pos2(c.x - i * 0.95, c.y + i * 0.7),
                egui::pos2(c.x + i * 0.95, c.y + i * 0.7),
            ];
            p.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
        }
        ButtonKind::Sneak => {
            let pts = vec![
                egui::pos2(c.x, c.y + i),
                egui::pos2(c.x - i * 0.95, c.y - i * 0.7),
                egui::pos2(c.x + i * 0.95, c.y - i * 0.7),
            ];
            p.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
        }
        ButtonKind::Break => {
            // Pickaxe: a diagonal handle + a head stroke across the top.
            let st = egui::Stroke::new((i * 0.34).max(2.5), col);
            p.line_segment(
                [
                    egui::pos2(c.x - i * 0.7, c.y + i * 0.9),
                    egui::pos2(c.x + i * 0.45, c.y - i * 0.45),
                ],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(c.x - i * 0.25, c.y - i * 0.95),
                    egui::pos2(c.x + i * 0.95, c.y - i * 0.05),
                ],
                st,
            );
        }
        ButtonKind::Place => {
            // A block: filled rounded square with a lighter top bevel.
            let q = i * 1.25;
            let fr = egui::Rect::from_center_size(c, egui::vec2(q, q));
            p.rect_filled(fr, q * 0.16, col);
            let top = egui::Rect::from_min_max(fr.left_top(), egui::pos2(fr.right(), fr.top() + q * 0.32));
            p.rect_filled(top, q * 0.16, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70));
        }
        ButtonKind::Inventory => {
            // 2×2 grid of cells.
            let cell = i * 0.62;
            let step = cell * 0.78;
            for (gx, gy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let cc = egui::pos2(c.x + gx * step, c.y + gy * step);
                let rr = egui::Rect::from_center_size(cc, egui::vec2(cell, cell));
                p.rect_filled(rr, cell * 0.18, col);
            }
        }
        ButtonKind::Pause => {
            let bw = i * 0.38;
            let bh = i * 1.5;
            p.rect_filled(
                egui::Rect::from_center_size(egui::pos2(c.x - bw, c.y), egui::vec2(bw, bh)),
                1.5,
                col,
            );
            p.rect_filled(
                egui::Rect::from_center_size(egui::pos2(c.x + bw, c.y), egui::vec2(bw, bh)),
                1.5,
                col,
            );
        }
        ButtonKind::Chat => {
            let br = egui::Rect::from_center_size(egui::pos2(c.x, c.y - i * 0.15), egui::vec2(i * 1.9, i * 1.35));
            p.rect_filled(br, i * 0.45, col);
            // Little tail bottom-left.
            let pts = vec![
                egui::pos2(c.x - i * 0.55, br.bottom() - 1.0),
                egui::pos2(c.x - i * 0.95, br.bottom() + i * 0.6),
                egui::pos2(c.x - i * 0.05, br.bottom() - 1.0),
            ];
            p.add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
        }
        ButtonKind::Perspective => {
            let st = egui::Stroke::new((i * 0.22).max(1.5), col);
            p.circle_stroke(c, i * 0.62, st);
            p.circle_filled(c, i * 0.26, col);
        }
        ButtonKind::Grapple => {
            // A hook: a shank with a curled point, and a rope trailing off.
            let st = egui::Stroke::new((i * 0.24).max(1.5), col);
            p.line_segment([egui::pos2(c.x + i * 0.2, c.y - i * 0.9), egui::pos2(c.x + i * 0.2, c.y + i * 0.35)], st);
            p.circle_stroke(egui::pos2(c.x - i * 0.15, c.y + i * 0.35), i * 0.35, st);
            p.line_segment([egui::pos2(c.x + i * 0.2, c.y - i * 0.9), egui::pos2(c.x - i * 0.8, c.y - i * 0.55)], st);
        }
        ButtonKind::Zoom => {
            let st = egui::Stroke::new((i * 0.24).max(1.5), col);
            let cc = egui::pos2(c.x - i * 0.2, c.y - i * 0.2);
            p.circle_stroke(cc, i * 0.6, st);
            p.line_segment(
                [egui::pos2(cc.x + i * 0.45, cc.y + i * 0.45), egui::pos2(c.x + i * 0.85, c.y + i * 0.85)],
                st,
            );
        }
    }
}

/// Draw the touch control overlay via egui.
///
/// egui paints in *points*; touch coords + `screen_w/h` are physical px (winit
/// reports both in physical px). The button layout is proportional, so we
/// compute it directly in points here (`ctx.content_rect()`), and the matching
/// hit zones compute it in physical px — they line up at any
/// `devicePixelRatio`. The joystick origin is a physical-px touch coord, so it
/// is divided by `pixels_per_point` to land in points.
pub fn draw_touch_overlay(ctx: &egui::Context, touch: &TouchInput) {
    let ppp = ctx.pixels_per_point().max(0.5);
    let to_pt = |p: (f32, f32)| egui::pos2(p.0 / ppp, p.1 / ppp);
    let screen = ctx.content_rect();
    let sw = screen.width();
    let sh = screen.height();

    egui::Area::new(egui::Id::new("touch_overlay"))
        .fixed_pos(screen.min)
        .interactable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let p = ui.painter();
            let jr = joy_radius(sh);

            // The movement joystick: an always-visible, semi-transparent
            // two-ring stick on the movement side. The outer ring is the home
            // base (so the thumb knows where to land); the inner knob tracks the
            // finger and is clamped to the outer ring. A faint dark disc behind
            // the ring keeps it legible over bright terrain/sky.
            if touch.joystick_id.is_some() {
                // Keep the stick in its reserved space beside the card.
                let finger = to_pt(touch.joystick_origin);
                let origin = if touch.doorway_card {
                    joystick_home(sw, sh) + screen.min.to_vec2()
                } else {
                    finger
                };
                p.circle_filled(origin, jr, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 70));
                p.circle_stroke(
                    origin,
                    jr,
                    egui::Stroke::new(3.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 180)),
                );
                let mut off = to_pt(touch.joystick_current) - finger;
                if off.length() > jr {
                    off = off.normalized() * jr;
                }
                p.circle_filled(origin + off, jr * 0.46, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 210));
            } else if !touch.pause_only {
                // Idle "home" base — clearly visible so the player can see there
                // IS a stick to drag (faint enough to stay see-through).
                let anchor = touch.layout.stick(sw, sh) + screen.min.to_vec2();
                p.circle_filled(anchor, jr, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 55));
                p.circle_stroke(
                    anchor,
                    jr,
                    egui::Stroke::new(3.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 130)),
                );
                p.circle_filled(anchor, jr * 0.42, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 110));
            }

            for (kind, rect) in touch.layout.buttons(sw, sh, 1.0) {
                if !touch.button_visible(kind) {
                    continue;
                }
                let r = egui::Rect::from_min_max(egui::pos2(rect.x0, rect.y0), egui::pos2(rect.x1, rect.y1))
                    .translate(screen.min.to_vec2());
                let active = match kind {
                    ButtonKind::Break => touch.break_held,
                    ButtonKind::Place => touch.place_held,
                    ButtonKind::Sneak => touch.sneak_held,
                    ButtonKind::Zoom => touch.zoom_held,
                    ButtonKind::Jump => touch.jump_down,
                    ButtonKind::Objective => touch.objective == Some(true),
                    _ => false,
                };
                draw_button(p, r, kind, active, touch);
            }
        });
}

#[cfg(test)]
#[path = "touch_layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_for(kind: ButtonKind, w: f32, h: f32) -> BtnRect {
        layout_buttons(w, h, 1.0)
            .into_iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, r)| r)
            .expect("button present")
    }

    /// Tap the visible centre of each button → it classifies as that button,
    /// across the screen sizes HappyOtter's Chromebook + common tablets/phones
    /// hit. This is the invariant the old overlay broke (draw ≠ hit zone).
    #[test]
    fn every_button_centre_hits_its_own_zone() {
        for (w, h) in [
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (1366.0, 768.0),
            (2400.0, 1080.0), // phone landscape
            (1024.0, 768.0),  // 4:3 tablet
        ] {
            let mut t = TouchInput::new();
            t.set_screen_size(w, h);
            // Tier 3 S8g — the Grapple button takes taps only while a hook is in the off-hand.
            t.objective = Some(false);
            t.grapple_shown = true;
            for (kind, rect) in layout_buttons(w, h, 1.0) {
                let cx = (rect.x0 + rect.x1) * 0.5;
                let cy = (rect.y0 + rect.y1) * 0.5;
                t.on_touch_start(1, cx, cy);
                let got = matches!(t.classify_zone(cx, cy), TouchZone::Button(k) if k == kind);
                assert!(got, "{kind:?} centre must classify as {kind:?} at {w}x{h}");
                t.on_touch_end(1);
            }
        }
    }

    /// Tier 3 S8g — the Grapple button: hidden (no hook in the off-hand) its spot is an
    /// ordinary look drag; shown, a tap is a one-frame edge that works while another finger
    /// drags the look and a third holds Jump (Jump reels in).
    #[test]
    fn touch_button_hit_test_with_look_and_jump() {
        let (w, h) = (1280.0, 720.0);
        let g = layout_buttons(w, h, 1.0).into_iter().find(|(k, _)| *k == ButtonKind::Grapple).unwrap().1;
        let (gx, gy) = ((g.x0 + g.x1) * 0.5, (g.y0 + g.y1) * 0.5);
        let jump = layout_buttons(w, h, 1.0).into_iter().find(|(k, _)| *k == ButtonKind::Jump).unwrap().1;
        let mut t = TouchInput::new();
        t.set_screen_size(w, h);
        t.on_touch_start(1, gx, gy);
        assert!(!t.grapple_pressed && t.look_id == Some(1), "hidden: the spot looks");
        t.on_touch_end(1);
        t.grapple_shown = true;
        t.on_touch_start(2, 640.0, 360.0);
        t.on_touch_start(3, (jump.x0 + jump.x1) * 0.5, (jump.y0 + jump.y1) * 0.5);
        t.on_touch_start(4, gx, gy);
        t.on_touch_move(2, 700.0, 360.0);
        let i = t.to_intent();
        assert!(i.grapple && i.jump_held && i.look_dx > 0.0, "grapple, jump and look together");
        assert_eq!(t.look_id, Some(2), "the grapple tap took no look");
        t.end_frame();
        assert!(!t.to_intent().grapple, "one frame only");
        assert!(t.to_intent().jump_held, "the jump finger still holds");
    }

    /// No two button rectangles overlap (so a tap is never ambiguous).
    #[test]
    fn no_two_buttons_overlap() {
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (2400.0, 1080.0)] {
            let buttons = layout_buttons(w, h, 1.0);
            for a in 0..buttons.len() {
                for b in (a + 1)..buttons.len() {
                    assert!(
                        !buttons[a].1.overlaps(&buttons[b].1),
                        "{:?} overlaps {:?} at {w}x{h}",
                        buttons[a].0,
                        buttons[b].0
                    );
                }
            }
        }
    }

    #[test]
    fn joystick_drives_movement_and_sprint() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        // Plant in the bottom-left joystick zone.
        t.on_touch_start(1, 1280.0 * 0.12, 720.0 * 0.75);
        assert!(t.joystick_id.is_some(), "bottom-left tap grabs the joystick");
        // Push forward (up) past the sprint threshold.
        let r = joy_radius(720.0);
        t.on_touch_move(1, 1280.0 * 0.12, 720.0 * 0.75 - r);
        let intent = t.to_intent();
        assert!(intent.move_forward > 0.9, "push up → forward");
        assert!(intent.sprint, "edge of the stick sprints");
    }

    #[test]
    fn centre_drag_looks() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        t.on_touch_start(1, 640.0, 360.0);
        assert!(t.look_id.is_some(), "centre tap is a look drag");
        t.on_touch_move(1, 700.0, 360.0);
        assert!(t.to_intent().look_dx > 0.0, "dragging right yaws right");
    }

    #[test]
    fn hotbar_band_selects_slots() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        t.set_pixels_per_point(1.0);
        // Tap the centre of each drawn slot (shared geometry) → that slot.
        let g = crate::hud_ui::hotbar_geom(0.0, 0.0, 1280.0, 720.0);
        let centre = |i: usize| {
            (g.x + i as f32 * (g.slot + g.gap) + g.slot * 0.5, g.y + g.slot * 0.5)
        };
        for slot in [0usize, 4, 8] {
            let (cx, cy) = centre(slot);
            t.on_touch_start((slot + 1) as u64, cx, cy);
            assert_eq!(t.hotbar_select, Some(slot), "tap slot {slot} centre");
            t.on_touch_end((slot + 1) as u64);
        }
    }

    /// A tap inside the off-hand box (shared geometry with the HUD) swaps the
    /// hands for one frame, and is not a joystick, look or hotbar touch.
    #[test]
    fn a_tap_on_the_offhand_box_swaps_hands() {
        for (w, h) in [(1280.0, 720.0), (800.0, 360.0), (2400.0, 1080.0)] {
            let mut t = TouchInput::new();
            t.set_screen_size(w, h);
            t.set_pixels_per_point(1.0);
            let g = crate::hud_ui::hotbar_geom(0.0, 0.0, w, h);
            let (ox, oy, side) = g.offhand_box();
            t.on_touch_start(1, ox + side * 0.5, oy + side * 0.5);
            assert!(t.swap_hands, "{w}x{h}: the tap sets swap_hands");
            assert!(t.hotbar_select.is_none() && t.joystick_id.is_none() && t.look_id.is_none());
            assert!(t.to_intent().swap_hands && t.to_intent().cursor_captured, "→ the swap intent");
            t.end_frame();
            assert!(!t.to_intent().swap_hands, "an edge: cleared at the end of the frame");
        }
    }

    #[test]
    fn inventory_button_toggles_inventory() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        let r = rect_for(ButtonKind::Inventory, 1280.0, 720.0);
        t.on_touch_start(1, (r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5);
        assert!(t.inventory_pressed, "inventory button sets the press");
        assert!(t.to_intent().toggle_inventory, "→ toggle_inventory intent");
    }

    /// Off-hand release (slice 5) — the Place button is a hold as well as an edge:
    /// holding it raises a shield (`use_held`), and the one-frame `place_block` is
    /// unchanged (a held touch finger still places once, not every frame).
    #[test]
    fn holding_the_place_button_is_a_use_hold_until_its_finger_lifts() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        let pr = rect_for(ButtonKind::Place, 1280.0, 720.0);
        t.on_touch_start(20, (pr.x0 + pr.x1) * 0.5, (pr.y0 + pr.y1) * 0.5);
        let first = t.to_intent();
        assert!(first.place_block && first.use_held, "the touch frame places once and holds");
        t.end_frame();
        let later = t.to_intent();
        assert!(!later.place_block, "the edge is one frame");
        assert!(later.use_held, "the hold stays while the finger is down");
        // Another finger lifting does not release it; its own finger does.
        t.on_touch_start(21, 1280.0 * 0.12, 720.0 * 0.75);
        t.on_touch_end(21);
        assert!(t.to_intent().use_held);
        t.on_touch_end(20);
        assert!(!t.to_intent().use_held, "released when its finger lifts");
    }

    #[test]
    fn break_hold_survives_a_second_finger_lifting() {
        // The previous overlay released break on ANY touch end. Now break holds
        // until ITS finger lifts, even if the joystick finger comes and goes.
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        let br = rect_for(ButtonKind::Break, 1280.0, 720.0);
        t.on_touch_start(10, (br.x0 + br.x1) * 0.5, (br.y0 + br.y1) * 0.5);
        assert!(t.break_held);
        // A joystick finger goes down then up.
        t.on_touch_start(11, 1280.0 * 0.12, 720.0 * 0.75);
        t.on_touch_end(11);
        assert!(t.break_held, "break survives the joystick finger lifting");
        t.on_touch_end(10);
        assert!(!t.break_held, "break releases when ITS finger lifts");
    }

    #[test]
    fn sneak_hold_tracks_its_own_finger() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        let sr = rect_for(ButtonKind::Sneak, 1280.0, 720.0);
        t.on_touch_start(3, (sr.x0 + sr.x1) * 0.5, (sr.y0 + sr.y1) * 0.5);
        assert!(t.sneak_held && t.to_intent().sneak);
        t.on_touch_end(99); // unrelated finger
        assert!(t.sneak_held, "sneak ignores other fingers");
        t.on_touch_end(3);
        assert!(!t.sneak_held);
    }

    #[test]
    fn controls_visible_on_touch_device_before_first_tap() {
        let mut t = TouchInput::new();
        set_touch_device(true);
        assert!(t.controls_visible(), "touch device shows controls on load");
        t.note_mouse();
        assert!(!t.controls_visible(), "a mouse user hides them until a tap");
        t.on_touch_start(1, 640.0, 360.0);
        assert!(t.controls_visible(), "any touch latches them back on");
        set_touch_device(false); // reset shared global for other tests
    }

    #[test]
    fn fresh_coat_labels_fit_the_same_targets_that_receive_the_taps() {
        for (w, h) in [(765.0, 344.0), (866.0, 387.0), (768.0, 576.0), (320.0, 480.0)] {
            let mut t = phone_touch(w, h, 1.0);
            let ctx = egui::Context::default();
            crate::egui_integration::configure_style_for(&ctx, true);
            t.objective = Some(false);
            for (controls, kind, label) in [
                (WorkshopControls::Bellows, ButtonKind::Place, "Pump"),
                (WorkshopControls::Paint, ButtonKind::Place, "Paint"),
                (WorkshopControls::Paint, ButtonKind::Break, "Dab"),
            ] {
                t.set_workshop_controls(controls);
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
                let mut out = egui::FullOutput::default();
                for _ in 0..4 {
                    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    out = ctx.run_ui(input, |root| draw_touch_overlay(root.ctx(), &t));
                }
                let text = out.shapes.iter().find_map(|s| {
                    let egui::Shape::Text(caption) = &s.shape else { return None };
                    let bounds = caption.galley.rect.translate(caption.pos.to_vec2());
                    (caption.galley.text() == label && s.clip_rect.contains_rect(bounds)).then_some(bounds)
                }).unwrap_or_else(|| panic!("missing {label} at {w}x{h}"));
                let button = rect_for(kind, w, h);
                assert!(button.contains(text.left(), text.top()) && button.contains(text.right(), text.bottom()));
                for (other, rect) in layout_buttons(w, h, 1.0) {
                    if other != kind && t.button_visible(other) {
                        assert!(!rect.overlaps(&button), "{label} overlaps {other:?} at {w}x{h}");
                    }
                }
            }
        }
    }

    #[test]
    fn fresh_coat_pump_and_dab_are_local_and_cannot_carry_through_an_open_panel() {
        for (w, h) in [(765.0, 344.0), (866.0, 387.0), (768.0, 576.0), (320.0, 480.0)] {
            let mut t = phone_touch(w, h, 1.0);
            let down = |t: &mut TouchInput, id, kind| {
                let (x, y) = centre_of(&rect_for(kind, w, h));
                t.on_touch_start(id, x, y);
            };
            t.set_workshop_controls(WorkshopControls::Bellows);
            down(&mut t, 1, ButtonKind::Place);
            for _ in 0..crate::workshop::BLOW_UP_CHARGE_TICKS {
                assert!(t.pumping() && !t.to_intent().place_block);
                let tick = t.take_tick_intent();
                assert!(!tick.place_block && !tick.use_held);
                t.end_frame();
            }
            t.on_touch_end(1);
            assert!(!t.pumping());
            down(&mut t, 2, ButtonKind::Break);
            assert!(t.to_intent().break_block);
            t.set_workshop_controls(WorkshopControls::Paint);
            assert!(!t.painting(), "a held Break cannot start a stroke");
            down(&mut t, 3, ButtonKind::Break);
            t.on_touch_end(3);
            assert!(t.painting() && t.dab_started(), "retain a tap shorter than one frame");
            assert!(!t.to_intent().break_block && !t.take_tick_intent().break_block);
            t.end_frame();
            assert!(!t.painting());
            down(&mut t, 4, ButtonKind::Break);
            t.end_frame();
            assert!(t.painting() && !t.dab_started());
            down(&mut t, 5, ButtonKind::Place);
            assert!(t.take_paint_pressed() && !t.take_paint_pressed());
            assert!(!t.to_intent().place_block);
            t.set_suspended(true);
            down(&mut t, 6, ButtonKind::Place);
            t.set_suspended(false);
            assert!(!t.painting() && !t.take_paint_pressed());
            down(&mut t, 7, ButtonKind::Inventory);
            assert!(t.to_intent().toggle_inventory, "the inventory is still available");
            t.set_workshop_controls(WorkshopControls::Off);
            down(&mut t, 8, ButtonKind::Place);
            assert!(t.to_intent().place_block && t.to_intent().use_held);
        }
    }

    #[test]
    fn chat_and_pause_edges_are_taken_once() {
        let mut t = TouchInput::new();
        t.set_screen_size(1280.0, 720.0);
        let cr = rect_for(ButtonKind::Chat, 1280.0, 720.0);
        t.on_touch_start(1, (cr.x0 + cr.x1) * 0.5, (cr.y0 + cr.y1) * 0.5);
        assert!(t.take_chat_pressed(), "chat edge present");
        assert!(!t.take_chat_pressed(), "…and consumed");
        let pr = rect_for(ButtonKind::Pause, 1280.0, 720.0);
        t.on_touch_start(2, (pr.x0 + pr.x1) * 0.5, (pr.y0 + pr.y1) * 0.5);
        assert!(t.take_pause_pressed());
        assert!(!t.take_pause_pressed());
    }


    // ── Phone HUD: the drawn hotbar, the touch buttons and the labels ────────
    //
    // Everything below is a pure function or a `TouchInput` instance: no test
    // sets the process-global touch flag.

    /// The two real phone configurations (OnePlus 8T class): 2400x1080 physical
    /// px at 2.625 and at 3.0 pixels-per-point (about 914x411 and 800x360 points).
    const PHONES: [(f32, f32, f32); 2] = [(2400.0, 1080.0, 2.625), (2400.0, 1080.0, 3.0)];
    /// Plus a desktop-class window, so the phone fixes can't break it.
    /// Also the window less the 103 px camera-hole inset (2297 wide: the Inventory
    /// button sits within a couple of points of the Sneak/Place column there, and at
    /// the narrower ratio it takes the top-row fallback).
    const SIZES: [(f32, f32, f32); 18] = [
        (960.0, 1920.0, 3.0),
        (2297.0, 1008.0, 3.0), // OnePlus after navigation insets
        (2268.0, 1017.0, 2.625),
        (1440.0, 1080.0, 2.0),
        (1536.0, 1152.0, 2.0),
        (1600.0, 1200.0, 2.0),
        (2048.0, 1536.0, 2.0),
        (1280.0, 960.0, 2.0),
        (960.0, 1280.0, 2.0),
        (1152.0, 1536.0, 2.0),
        (1200.0, 1600.0, 2.0),
        (2400.0, 1080.0, 2.625),
        (2400.0, 1080.0, 3.0),
        (2297.0, 1080.0, 2.625),
        (2297.0, 1080.0, 3.0),
        (2200.0, 1080.0, 3.0), // narrower still: forces the top-row fallback
        (1024.0, 768.0, 1.0),  // 4:3 tablet
        (1280.0, 720.0, 1.0),
    ];

    /// Every rect the player sees at the bottom of the screen, in egui POINTS, at
    /// a physical size and scale: the nine drawn hotbar slots, the off-hand box,
    /// the touch buttons and the "NN free" label (a conservative 100x34 pt).
    struct DrawnHud {
        slots: Vec<BtnRect>,
        offhand: BtnRect,
        buttons: Vec<(ButtonKind, BtnRect)>,
        label: BtnRect,
    }

    fn drawn_hud(w_px: f32, h_px: f32, ppp: f32) -> DrawnHud {
        let (w, h) = (w_px / ppp, h_px / ppp);
        let g = crate::hud_ui::hotbar_geom(0.0, 0.0, w, h);
        let slots = (0..9)
            .map(|i| {
                let x0 = g.x + i as f32 * (g.slot + g.gap);
                BtnRect { x0, y0: g.y, x1: x0 + g.slot, y1: g.y + g.slot }
            })
            .collect();
        let (ox, oy, side) = g.offhand_box();
        let o = crate::hud_ui::vital_counts_origin(0.0, 0.0, w, h, 100.0, 34.0, Some(TouchLayout::Standard));
        DrawnHud {
            slots,
            offhand: BtnRect { x0: ox, y0: oy, x1: ox + side, y1: oy + side },
            buttons: layout_buttons(w, h, 1.0).to_vec(),
            label: BtnRect { x0: o.x, y0: o.y, x1: o.x + 100.0, y1: o.y + 34.0 },
        }
    }

    fn centre_of(r: &BtnRect) -> (f32, f32) {
        ((r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5)
    }

    fn phone_touch(w_px: f32, h_px: f32, ppp: f32) -> TouchInput {
        let mut t = TouchInput::new();
        t.set_display(w_px, h_px, ppp);
        t
    }

    /// A tap at the centre of each DRAWN hotbar slot selects that slot, at both
    /// phone sizes and on desktop. The tap is in physical px (point x ppp).
    #[test]
    fn a_tap_on_each_drawn_hotbar_slot_selects_it() {
        for (w, h, ppp) in SIZES {
            let hud = drawn_hud(w, h, ppp);
            let mut t = phone_touch(w, h, ppp);
            for (i, slot) in hud.slots.iter().enumerate() {
                let (cx, cy) = centre_of(slot);
                t.on_touch_start(100 + i as u64, cx * ppp, cy * ppp);
                assert_eq!(t.hotbar_select, Some(i), "{w}x{h} @{ppp}: tap on drawn slot {i}");
                t.end_frame();
                t.on_touch_end(100 + i as u64);
            }
        }
    }

    /// Nothing drawn over the hotbar: no touch button covers a slot or the
    /// off-hand box, and nothing covers the "NN free" label.
    #[test]
    fn no_touch_button_covers_a_hotbar_slot_or_a_label() {
        for (w, h, ppp) in SIZES {
            let hud = drawn_hud(w, h, ppp);
            for (kind, b) in &hud.buttons {
                for (i, slot) in hud.slots.iter().enumerate() {
                    assert!(!b.overlaps(slot), "{w}x{h} @{ppp}: {kind:?} covers hotbar slot {i}");
                }
                assert!(!b.overlaps(&hud.offhand), "{w}x{h} @{ppp}: {kind:?} covers the off-hand box");
                assert!(!b.overlaps(&hud.label), "{w}x{h} @{ppp}: {kind:?} covers the 'NN free' label");
            }
        }
    }

    /// The buttons stay on screen and clear of each other at phone sizes (points).
    #[test]
    fn phone_buttons_are_on_screen_and_do_not_overlap() {
        for (w, h, ppp) in SIZES {
            let (wp, hp) = (w / ppp, h / ppp);
            let hud = drawn_hud(w, h, ppp);
            for (kind, b) in &hud.buttons {
                assert!(b.x0 >= 0.0 && b.y0 >= 0.0 && b.x1 <= wp && b.y1 <= hp, "{kind:?} off screen at {w}x{h} @{ppp}");
            }
            for a in 0..hud.buttons.len() {
                for b in (a + 1)..hud.buttons.len() {
                    assert!(!hud.buttons[a].1.overlaps(&hud.buttons[b].1), "{:?} overlaps {:?} at {w}x{h} @{ppp}", hud.buttons[a].0, hud.buttons[b].0);
                }
            }
        }
    }

    /// The tappable rect of a button is the drawn rect times the scale: draw and
    /// hit-test can't drift apart (the Inventory button depends on the scale).
    #[test]
    fn button_hit_rects_are_the_drawn_rects_scaled() {
        for (w, h, ppp) in SIZES {
            let drawn = layout_buttons(w / ppp, h / ppp, 1.0);
            let hit = layout_buttons(w, h, ppp);
            for ((k, d), (_, p)) in drawn.iter().zip(hit.iter()) {
                for (a, b) in [(d.x0, p.x0), (d.y0, p.y0), (d.x1, p.x1), (d.y1, p.y1)] {
                    assert!((a * ppp - b).abs() < 0.5, "{k:?} hit rect != drawn x scale at {w}x{h} @{ppp}");
                }
            }
        }
    }

    /// A tap on a drawn button's centre reaches that button at phone scale.
    #[test]
    fn every_button_centre_hits_its_own_zone_at_phone_scale() {
        for (w, h, ppp) in SIZES {
            let mut t = phone_touch(w, h, ppp);
            t.objective = Some(false);
            t.grapple_shown = true; // Tier 3 S8g — drawn only with a hook in the off-hand.
            for (kind, rect) in drawn_hud(w, h, ppp).buttons {
                let (cx, cy) = centre_of(&rect);
                let got = matches!(t.classify_zone(cx * ppp, cy * ppp), TouchZone::Button(k) if k == kind);
                assert!(got, "{kind:?} centre must classify as {kind:?} at {w}x{h} @{ppp}");
            }
        }
    }

    #[test]
    fn handover_releases_fingers_and_keeps_only_pause_available() {
        let (w, h) = (768.0, 576.0);
        let mut t = phone_touch(w, h, 1.0);
        let (x, y) = centre_of(&rect_for(ButtonKind::Jump, w, h));
        t.on_touch_start(1, x, y);
        t.set_pause_only(true);
        assert!(!t.jump_down);
        t.on_touch_start(2, x, y);
        t.on_touch_end(2);
        t.on_touch_start(3, 300.0, 200.0);
        t.on_touch_move(3, 480.0, 210.0);
        assert!(!t.jump_pending && t.look_id.is_none());
        let (x, y) = centre_of(&rect_for(ButtonKind::Pause, w, h));
        t.on_touch_start(4, x, y);
        assert!(t.take_pause_pressed());
        t.set_pause_only(false);
        assert!(!t.take_tick_intent().jump_held);
        assert_eq!(t.to_intent().look_dx, 0.0);
    }

    #[test]
    fn island_doorway_keeps_pause_and_the_stick_but_drops_world_gestures() {
        for (w, h) in [(766.0, 336.0), (580.0, 320.0), (768.0, 552.0), (320.0, 640.0)] {
            let mut t = phone_touch(w, h, 1.0);
            let home = joystick_home(w, h);
            let (px, py) = centre_of(&rect_for(ButtonKind::Place, w, h));
            t.on_touch_start(1, px, py);
            t.on_touch_start(2, home.x, home.y);
            t.on_touch_move(2, home.x, home.y - 70.0);
            assert!(t.place_held && t.to_intent().move_forward > 0.5);
            t.set_doorway_card(true);
            assert!(!t.place_held && !t.to_intent().place_block);
            assert_eq!(t.take_tick_intent().move_forward, 0.0);
            let area = doorway_area(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h)));
            let stick = egui::Rect::from_center_size(home, egui::Vec2::splat(3.0 * joy_radius(h)));
            assert!(!area.intersects(stick));
            for (kind, rect) in layout_buttons(w, h, 1.0) {
                assert_eq!(t.button_visible(kind), kind == ButtonKind::Pause);
                let (x, y) = centre_of(&rect);
                if kind == ButtonKind::Pause {
                    assert!(!area.contains(egui::pos2(x, y)));
                    t.on_touch_start(3, x, y);
                    assert!(t.take_pause_pressed());
                    t.on_touch_end(3);
                } else {
                    assert!(matches!(t.classify_zone(x, y), TouchZone::Reading));
                }
            }
            let drag = area.center();
            t.on_touch_start(4, drag.x, drag.y);
            t.on_touch_start(5, home.x, home.y);
            t.on_touch_move(5, home.x, home.y + 70.0);
            assert!(t.take_tick_intent().move_forward < -0.5);
            t.set_doorway_card(false);
            t.on_touch_move(4, px, py);
            assert_eq!(t.look_delta(), (0.0, 0.0));
            assert!(t.to_intent().move_forward < -0.5);
            t.on_touch_end(4);
            t.on_touch_end(5);
            t.on_touch_start(6, px, py);
            assert!(t.to_intent().place_block, "a fresh tap works outside");
        }
    }

    #[test]
    fn preview_buttons_and_steps_cannot_double_as_game_actions() {
        let (w, h) = (768.0, 576.0);
        let mut t = phone_touch(w, h, 1.0);
        let tap = |touch: &mut TouchInput, kind| {
            let (x, y) = centre_of(&rect_for(kind, w, h));
            touch.on_touch_start(1, x, y);
            touch.on_touch_end(1);
        };
        tap(&mut t, ButtonKind::Objective);
        assert!(!t.take_objective_pressed());
        t.objective = Some(false);
        tap(&mut t, ButtonKind::Objective);
        assert!(t.take_objective_pressed() && !t.take_objective_pressed());
        t.objective = Some(true);
        let p = objective_rect(w, h).center();
        t.on_touch_start(2, p.x, p.y);
        t.on_touch_move(2, p.x + 10.0, p.y - 70.0);
        assert!(t.look_id.is_none() && t.joystick_id.is_none());
        t.on_touch_end(2);
        t.objective = None;
        let (x, y) = centre_of(&rect_for(ButtonKind::Break, w, h));
        t.on_touch_start(3, x, y);
        assert!(t.to_intent().break_block);
        t.set_positioning_plan(true);
        assert!(!t.to_intent().break_block, "a held finger cannot accept a new preview");
        t.on_touch_end(3);
        tap(&mut t, ButtonKind::Inventory);
        assert!(t.to_intent().rotate_ghost_cw && !t.to_intent().toggle_inventory);
        t.end_frame();
        tap(&mut t, ButtonKind::Break);
        assert!(t.to_intent().break_block && !t.to_intent().rotate_ghost_cw);
        assert!(!t.take_tick_intent().break_block);
        tap(&mut t, ButtonKind::Place);
        assert!(!t.to_intent().break_block, "Cancel wins a simultaneous press");
        t.end_frame();
        tap(&mut t, ButtonKind::Place);
        assert!(t.to_intent().place_block && !t.place_held && !t.to_intent().break_block);
        assert!(!t.take_tick_intent().place_block);
        t.set_positioning_plan(false);
        assert!(!t.to_intent().place_block, "the preview owns the tap");
        tap(&mut t, ButtonKind::Inventory);
        assert!(t.to_intent().toggle_inventory && !t.to_intent().rotate_ghost_cw);
    }

    #[test]
    fn joystick_and_minimap_have_clear_space_on_phones_and_four_by_three_tablets() {
        for (px_w, px_h, ppp) in SIZES {
            let (w, h) = (px_w / ppp, px_h / ppp);
            let hud = drawn_hud(px_w, px_h, ppp);
            let map = minimap_rect(w, h);
            let home = joystick_home(w, h);
            let radius = joy_radius(h);
            let ring = egui::Rect::from_center_size(home, egui::Vec2::splat(radius * 2.0));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
            assert!(screen.contains_rect(map) && screen.contains_rect(ring), "{w}x{h}");
            let bounds = |r: &BtnRect| egui::Rect::from_min_max(egui::pos2(r.x0, r.y0), egui::pos2(r.x1, r.y1));
            for (kind, rect) in &hud.buttons {
                let button = bounds(rect);
                assert!(!map.intersects(button), "{kind:?} covers map on {w}x{h}");
                assert!(!ring.intersects(button), "{kind:?} covers stick on {w}x{h}");
                assert!(button.width() >= 43.99, "{kind:?} tap target too small on {w}x{h}");
            }
            for rect in hud.slots.iter().chain([&hud.offhand, &hud.label]) {
                assert!(!ring.intersects(bounds(rect)), "stick covers bar on {w}x{h}");
            }
            let t = phone_touch(px_w, px_h, ppp);
            for i in 0..24 {
                let p = home + egui::Vec2::angled(i as f32 * std::f32::consts::TAU / 24.0) * (radius - 0.01);
                assert!(matches!(t.classify_zone(p.x * ppp, p.y * ppp), TouchZone::Joystick), "{p:?} on {w}x{h}");
            }
        }
    }

    #[test]
    fn changing_the_safe_area_drops_holds_and_moves_every_hit_target_with_its_drawing() {
        let mut t = TouchInput::new();
        for (min, size, scale) in [
            (egui::pos2(103.0, 0.0), egui::vec2(2297.0, 1008.0), 3.0),
            (egui::pos2(0.0, 0.0), egui::vec2(2297.0, 1008.0), 3.0),
            (egui::pos2(0.0, 50.0), egui::vec2(1536.0, 1054.0), 2.0),
            (egui::pos2(80.0, 20.0), egui::vec2(1600.0, 1200.0), 2.0),
        ] {
            let rect = egui::Rect::from_min_size(min, size);
            t.set_safe_rect(rect, scale);
            assert!(!t.to_intent().break_block && !t.break_held);
            t.objective = Some(false);
            t.grapple_shown = true;
            let hud = drawn_hud(size.x, size.y, scale);
            let at = |b: &BtnRect| {
                let (x, y) = centre_of(b);
                min + egui::vec2(x * scale, y * scale)
            };
            for (i, slot) in hud.slots.iter().enumerate() {
                let p = at(slot);
                t.on_touch_start(4, p.x, p.y);
                assert_eq!(t.hotbar_select, Some(i));
                t.on_touch_end(4);
                t.end_frame();
            }
            let off = at(&hud.offhand);
            assert!(matches!(t.classify_zone(off.x, off.y), TouchZone::Offhand));
            for (kind, button) in &hud.buttons {
                let p = at(button);
                assert!(matches!(t.classify_zone(p.x, p.y), TouchZone::Button(k) if k == *kind));
                if *kind == ButtonKind::Break {
                    t.on_touch_start(1, p.x, p.y);
                }
            }
            t.set_safe_rect(rect, scale);
            assert!(t.break_held);
            t.on_touch_start(2, min.x - 1.0, min.y + size.y * 0.75);
            t.on_touch_start(3, rect.center().x, rect.bottom() + 1.0);
            assert!(t.joystick_id.is_none() && t.hotbar_select.is_none());
        }
    }

    /// The scale matters: with the stale 1.0 a phone's slot taps miss the drawn
    /// hotbar (the shipped failure). `lib.rs` now feeds the window's real scale.
    #[test]
    fn a_stale_scale_of_one_misses_the_drawn_hotbar() {
        let (w, h, ppp) = PHONES[0];
        let hud = drawn_hud(w, h, ppp);
        let mut t = phone_touch(w, h, 1.0);
        let (cx, cy) = centre_of(&hud.slots[4]);
        t.on_touch_start(1, cx * ppp, cy * ppp);
        assert_eq!(t.hotbar_select, None, "at scale 1.0 the tap falls through to look");
        t.set_display(w, h, ppp);
        t.end_frame();
        t.on_touch_end(1);
        t.on_touch_start(2, cx * ppp, cy * ppp);
        assert_eq!(t.hotbar_select, Some(4), "once the real scale is set the same tap selects slot 4");
    }

    /// A scale change after start moves the hit-band with the drawn hotbar.
    #[test]
    fn a_scale_change_after_start_moves_the_hit_band() {
        let mut t = phone_touch(2400.0, 1080.0, 2.625);
        t.set_display(2400.0, 1080.0, 3.0);
        let hud = drawn_hud(2400.0, 1080.0, 3.0);
        let (cx, cy) = centre_of(&hud.slots[8]);
        t.on_touch_start(1, cx * 3.0, cy * 3.0);
        assert_eq!(t.hotbar_select, Some(8));
    }

    /// Holding the Jump button holds `jump_held` for as long as the finger is
    /// down (swims up in water, keeps jumping on land, like Space), and the
    /// one-frame `jump_pressed` edge is still an edge.
    #[test]
    fn holding_touch_jump_holds_jump_until_its_finger_lifts() {
        let mut t = phone_touch(2400.0, 1080.0, 2.625);
        let jr = drawn_hud(2400.0, 1080.0, 2.625)
            .buttons
            .into_iter()
            .find(|(k, _)| *k == ButtonKind::Jump)
            .unwrap()
            .1;
        let (cx, cy) = centre_of(&jr);
        t.on_touch_start(7, cx * 2.625, cy * 2.625);
        assert!(t.to_intent().jump_held, "the frame it goes down");
        // 30 frames later (about half a second) the finger is still down.
        for _ in 0..30 {
            t.end_frame();
        }
        let held = t.to_intent();
        assert!(held.jump_held, "still held after many frames (a level, not an edge)");
        assert!(!held.jump_pressed, "the press itself stays a one-frame edge");
        // Another finger lifting does not release it.
        t.on_touch_start(8, 100.0, 900.0);
        t.on_touch_end(8);
        assert!(t.to_intent().jump_held);
        t.on_touch_end(7);
        assert!(!t.to_intent().jump_held, "released when ITS finger lifts");
    }

    fn press_everything(t: &mut TouchInput, w: f32, h: f32, ppp: f32) {
        // joystick, look, jump, break, place, sneak each on their own finger.
        t.on_touch_start(1, w * 0.10, h * 0.75);
        t.on_touch_move(1, w * 0.10, h * 0.55);
        t.on_touch_start(2, w * 0.50, h * 0.30);
        t.on_touch_move(2, w * 0.55, h * 0.30);
        for (id, kind) in [
            (3u64, ButtonKind::Jump),
            (4, ButtonKind::Break),
            (5, ButtonKind::Place),
            (6, ButtonKind::Sneak),
        ] {
            let r = drawn_hud(w, h, ppp).buttons.into_iter().find(|(k, _)| *k == kind).unwrap().1;
            let (cx, cy) = centre_of(&r);
            t.on_touch_start(id, cx * ppp, cy * ppp);
        }
    }

    #[test]
    fn changing_hands_cancels_actions_pending_ticks_and_old_drags() {
        let (w, h, ppp) = PHONES[0];
        let mut t = phone_touch(w, h, ppp);
        t.grapple_shown = true;
        t.objective = Some(false);
        press_everything(&mut t, w, h, ppp);
        for (kind, b) in layout_buttons(w, h, ppp) {
            let (x, y) = centre_of(&b);
            t.on_touch_start(10 + kind as u64, x, y);
        }
        t.set_left_handed(false); // synchronised every frame
        assert!(t.zoom_held && t.grapple_pressed && t.chat_pressed && t.pause_pressed);
        assert!(t.inventory_pressed && t.objective_pressed && t.camera_cycle);
        assert!(t.to_intent().move_forward > 0.5 && t.look_delta().0 > 0.0);
        assert!(t.jump_pending && t.last_jump_press.is_some());
        t.set_left_handed(true);
        t.on_touch_move(1, w * 0.9, h * 0.7);
        t.on_touch_move(2, w * 0.2, h * 0.3);
        let i = t.take_tick_intent();
        assert!(!i.jump_pressed && !i.jump_held && !i.toggle_flight && t.last_jump_press.is_none());
        assert!(!i.break_block && !i.place_block && !i.use_held && !i.sneak && !i.grapple);
        assert!(!i.camera_cycle && !i.toggle_inventory && !t.zoom_held);
        assert!(!t.take_pause_pressed() && !t.take_chat_pressed() && !t.take_objective_pressed());
        assert_eq!((i.move_forward, i.move_right, i.look_dx, i.look_dy), (0.0, 0.0, 0.0, 0.0));

        let now = Instant::now();
        t.press_jump(40, now);
        t.on_touch_end(40);
        t.press_jump(41, now + Duration::from_millis(80));
        assert!(t.flight_pending);
        t.set_left_handed(false);
        assert!(!t.take_tick_intent().toggle_flight);
        press_everything(&mut t, w, h, ppp);
        assert!(t.to_intent().jump_held && t.to_intent().move_forward > 0.5);
    }

    /// Opening a menu (or dying) drops every held finger: nothing stays stuck,
    /// and nothing leaks into the intent while the menu is up or once it closes.
    #[test]
    fn a_menu_opening_releases_every_held_touch() {
        let (w, h, ppp) = PHONES[0];
        let mut t = phone_touch(w, h, ppp);
        press_everything(&mut t, w, h, ppp);
        let before = t.to_intent();
        assert!(before.jump_held && before.break_block && before.use_held && before.sneak && before.move_forward > 0.5);

        t.set_suspended(true);
        let i = t.to_intent();
        assert!(!i.jump_held && !i.break_block && !i.use_held && !i.sneak, "buttons released");
        assert!(i.move_forward == 0.0 && i.move_right == 0.0, "stick released");
        assert!(i.look_dx == 0.0 && i.look_dy == 0.0, "look dropped");
        assert!(!t.controls_visible(), "buttons are hidden behind the menu");

        // Lifting those fingers while the menu is up changes nothing.
        for id in 1..=6 {
            t.on_touch_end(id);
        }
        t.set_suspended(false);
        let after = t.to_intent();
        assert!(!after.jump_held && !after.break_block && !after.use_held && !after.sneak);
        assert!(after.move_forward == 0.0 && after.look_dx == 0.0);
    }

    /// A drag that starts while a menu is open must not become a camera look
    /// when the menu closes under the still-moving finger, and a button pressed
    /// in the menu's place must not latch.
    #[test]
    fn a_drag_started_in_a_menu_never_becomes_a_look() {
        let (w, h, ppp) = PHONES[0];
        let mut t = phone_touch(w, h, ppp);
        t.set_suspended(true);
        t.on_touch_start(1, w * 0.5, h * 0.3); // would be a look drag
        t.on_touch_move(1, w * 0.6, h * 0.4);
        assert_eq!(t.look_delta(), (0.0, 0.0), "no look while the menu is up");
        t.set_suspended(false); // the menu closes; the finger is still down
        t.on_touch_move(1, w * 0.7, h * 0.5);
        t.on_touch_move(1, w * 0.8, h * 0.6);
        assert_eq!(t.look_delta(), (0.0, 0.0), "the old finger never turns the camera");
        t.on_touch_end(1);
        assert!(!t.to_intent().jump_held && !t.to_intent().break_block);
        // A fresh touch after the menu closed works as normal.
        t.on_touch_start(2, w * 0.5, h * 0.3);
        t.on_touch_move(2, w * 0.55, h * 0.3);
        assert!(t.look_delta().0 > 0.0, "new touches look normally");
    }

    /// A button pressed on the frame a menu opens does not fire in the menu.
    #[test]
    fn touches_are_ignored_while_suspended() {
        let (w, h, ppp) = PHONES[1];
        let mut t = phone_touch(w, h, ppp);
        t.set_suspended(true);
        press_everything(&mut t, w, h, ppp);
        let i = t.to_intent();
        assert!(!i.jump_held && !i.jump_pressed && !i.break_block && !i.place_block && !i.use_held && !i.sneak);
        assert!(t.hotbar_select.is_none() && !t.inventory_pressed && !t.pause_pressed);
        // …but the "a touch happened" latch still turns on (a first tap on a card).
        assert!(t.any_touch_seen);
    }

    /// The death panel is centred on the screen at phone scale (it was centred
    /// as if physical px were points, which pushed it to the right edge).
    #[test]
    fn the_death_panel_centres_on_the_screen_in_points() {
        for (w, h, ppp) in PHONES {
            let vp = crate::screen::ViewportRect::full(w as u32, h as u32);
            let c = crate::hud_ui::death_panel_centre(&vp, ppp);
            assert!((c.x - w / ppp / 2.0).abs() < 0.5 && (c.y - h / ppp / 2.0).abs() < 0.5, "{w}x{h} @{ppp}: centre {c:?}");
        }
    }

    /// Desktop keeps the label where it was: the viewport's right edge, 12 in.
    #[test]
    fn the_free_label_stays_put_on_desktop() {
        let o = crate::hud_ui::vital_counts_origin(0.0, 0.0, 1280.0, 720.0, 60.0, 16.0, None);
        assert!((o.x - (1280.0 - 12.0 - 60.0)).abs() < 0.01);
        assert!((o.y - (720.0 - 16.0 - 48.0 - 6.0 - 16.0)).abs() < 0.01);
    }

    #[test]
    fn a_short_jump_survives_render_frames_and_reaches_exactly_one_physics_tick() {
        let mut t = phone_touch(2400.0, 1080.0, 2.75);
        let (x, y) = centre_of(&rect_for(ButtonKind::Jump, 2400.0 / 2.75, 1080.0 / 2.75));
        t.on_touch_start(1, x * 2.75, y * 2.75);
        t.on_touch_end(1);
        assert!(t.to_intent().jump_pressed && !t.to_intent().jump_held);
        t.end_frame();
        t.end_frame();
        assert!(!t.to_intent().jump_pressed);
        let tick = t.take_tick_intent();
        assert!(tick.jump_pressed && tick.jump_held && !tick.toggle_flight);
        let next = t.take_tick_intent();
        assert!(!next.jump_pressed && !next.jump_held && !next.toggle_flight);
    }

    #[test]
    fn flight_uses_distinct_jump_presses_inside_the_keyboard_window() {
        let start = Instant::now();
        for (gap_ms, toggle) in [(449, true), (450, false)] {
            let mut t = TouchInput::new();
            t.press_jump(1, start);
            t.on_touch_end(1);
            assert!(!t.take_tick_intent().toggle_flight);
            t.press_jump(2, start + Duration::from_millis(gap_ms));
            t.end_frame();
            assert_eq!(t.take_tick_intent().toggle_flight, toggle);
            let held = t.take_tick_intent();
            assert!(held.jump_held && !held.jump_pressed && !held.toggle_flight);
            t.on_touch_end(2);
            assert!(!t.take_tick_intent().jump_held);
        }
    }

    #[test]
    fn cancelling_discards_grapple_jump_flight_and_the_first_tap_of_a_pair() {
        let mut t = TouchInput::new();
        let start = Instant::now();
        t.press_jump(1, start);
        t.on_touch_end(1);
        t.press_jump(2, start + Duration::from_millis(100));
        t.grapple_shown = true;
        let (x, y) = centre_of(&rect_for(ButtonKind::Grapple, 1280.0, 720.0));
        t.on_touch_start(3, x, y);
        assert!(t.flight_pending && t.to_intent().grapple);
        t.release_all();
        let cancelled = t.take_tick_intent();
        assert!(!cancelled.jump_pressed && !cancelled.jump_held && !cancelled.toggle_flight);
        assert!(!t.to_intent().grapple && !t.to_intent().jump_pressed);
        t.press_jump(4, start + Duration::from_millis(200));
        t.set_suspended(true);
        t.set_suspended(false);
        assert!(!t.take_tick_intent().jump_held);
        t.press_jump(5, start + Duration::from_millis(300));
        assert!(!t.take_tick_intent().toggle_flight);
    }

    #[test]
    fn extra_fingers_cannot_steal_a_stick_drag_or_held_button() {
        let mut t = TouchInput::new();
        press_everything(&mut t, 1280.0, 720.0, 1.0);
        let (x, y) = centre_of(&rect_for(ButtonKind::Zoom, 1280.0, 720.0));
        t.on_touch_start(1, x, y);
        assert!(!t.zoom_held, "the same id already owns the stick");
        t.on_touch_start(7, x, y);
        t.take_tick_intent();
        t.end_frame();
        t.on_touch_start(8, 140.0, 525.0);
        t.on_touch_start(9, 640.0, 300.0);
        for kind in [ButtonKind::Jump, ButtonKind::Place, ButtonKind::Sneak, ButtonKind::Break, ButtonKind::Zoom] {
            let (x, y) = centre_of(&rect_for(kind, 1280.0, 720.0));
            t.on_touch_start(10, x, y);
            t.on_touch_end(10);
        }
        t.on_touch_end(8);
        t.on_touch_end(9);
        t.on_touch_move(2, 750.0, 216.0);
        let held = t.take_tick_intent();
        assert!(held.look_dx > 0.0 && held.move_forward > 0.9);
        assert!(held.jump_held && held.use_held && held.sneak && held.break_block && t.zoom_held);
        assert!(!held.jump_pressed && !held.toggle_flight && !held.place_block);
    }

    #[test]
    fn stick_dead_zone_direction_and_sprint_match_the_painted_ring_at_each_density() {
        for (w, h, ppp) in [(2400.0, 1080.0, 2.75), (1536.0, 1152.0, 2.0), (1024.0, 768.0, 1.0)] {
            let mut t = phone_touch(w, h, ppp);
            let (x, y) = (w * 0.1, h * 0.7);
            let r = joy_radius(h / ppp) * ppp;
            t.on_touch_start(1, x, y);
            t.on_touch_move(1, x + 0.08 * r, y - 0.08 * r);
            assert_eq!(t.stick(), (0.0, 0.0, false));
            t.on_touch_move(1, x, y - 0.91 * r);
            let walk = t.to_intent();
            assert!(walk.move_forward > 0.8 && !walk.sprint);
            t.on_touch_move(1, x, y - 0.93 * r);
            assert!(t.to_intent().sprint);
            t.on_touch_move(1, x + 1.2 * r, y - 1.6 * r);
            let diagonal = t.to_intent();
            assert!((diagonal.move_right - 0.6).abs() < 0.001);
            assert!((diagonal.move_forward - 0.8).abs() < 0.001);
        }
    }

    #[test]
    fn hidden_chat_and_zoom_buttons_give_their_space_back_to_look() {
        let mut t = TouchInput::new();
        let (x, y) = centre_of(&rect_for(ButtonKind::Zoom, 1280.0, 720.0));
        t.on_touch_start(1, x, y);
        assert!(t.zoom_held);
        t.set_zoom_enabled(false);
        t.chat_enabled = false;
        for kind in [ButtonKind::Zoom, ButtonKind::Chat] {
            let (x, y) = centre_of(&rect_for(kind, 1280.0, 720.0));
            assert!(!t.button_visible(kind));
            assert!(matches!(t.classify_zone(x, y), TouchZone::Look));
        }
        t.set_zoom_enabled(true);
        assert!(!t.zoom_held && t.zoom_id.is_none());
    }
}
