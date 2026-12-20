//! Local sound descriptions. A listener has no access to cells, machines,
//! identities or the weather forecast. It samples the same live sources
//! that contribute to this device's mix, before volume and mute.

use crate::audio::wheel::WheelSound;
use crate::rain::{Effect, Rain, Sound};
use crate::screen::ViewportRect;
use crate::touch_input::{self, TouchLayout};
use egui::{Color32, Rect, pos2, vec2};
use glam::Vec3;
use web_time::{Duration, Instant};

const ONSET: Duration = Duration::from_millis(2600);
const RUMBLE: Duration = Duration::from_secs(2);

/// Keep the state after the words expire. A continuous loop announces its
/// onset once, then stays quiet. Losing the source cancels the words at once.
#[derive(Clone, Copy, Default)]
struct Seat {
    rain: Option<(Sound, Instant)>,
    wheel: Option<Instant>,
    event: Option<(&'static str, bool, Instant)>,
}

impl Seat {
    fn listen(&mut self, rain: Option<Sound>, wheel: bool, now: Instant) {
        if self.rain.map(|(sound, _)| sound) != rain {
            self.rain = rain.map(|sound| (sound, now + ONSET));
        }
        if self.wheel.is_some() != wheel {
            self.wheel = wheel.then(|| now + ONSET);
        }
    }

    fn line(self, now: Instant, effect: Effect, touch: bool) -> Option<&'static str> {
        let rain = self
            .rain
            .filter(|&(sound, until)| now < until && (sound == Sound::Patter || !effect.names_rain(touch)))
            .map(|(sound, _)| sound);
        let wheel = self.wheel.is_some_and(|until| now < until);
        match (rain, wheel) {
            (None, false) => None,
            (None, true) => Some("Wheel clacks"),
            (Some(Sound::Wash), false) => Some("Rain falls"),
            (Some(Sound::Patter), false) => Some("Rain taps above"),
            (Some(Sound::Wash), true) => Some("Wheel and rain"),
            (Some(Sound::Patter), true) => Some("Wheel · soft rain"),
        }
    }
}

#[derive(Default)]
pub(crate) struct Captions {
    seats: Vec<Seat>,
    thunder_until: Option<Instant>,
}

impl Captions {
    pub(crate) fn clear(&mut self) {
        self.seats.clear();
        self.thunder_until = None;
    }

    /// A single slot, never a backlog. Damage and Trial cues outlast ordinary
    /// actions. A repeated impact does not keep extending the same line.
    pub(crate) fn event(&mut self, seat: usize, words: &'static str, important: bool, now: Instant) {
        if self.seats.len() <= seat {
            self.seats.resize(seat + 1, Seat::default());
        }
        let event = &mut self.seats[seat].event;
        if event.is_some_and(|(old, priority, until)| now < until && (old == words || (priority && !important))) {
            return;
        }
        *event = Some((words, important, now + Duration::from_millis(if important { 1900 } else { 1150 })));
    }

    /// The same delayed mono rumble reaches every local player. No
    /// distance or bearing is inferred for a second player.
    pub(crate) fn thunder(&mut self, now: Instant) {
        self.thunder_until = Some(now + RUMBLE);
    }

    pub(crate) fn listen(
        &mut self,
        eyes: impl ExactSizeIterator<Item = Vec3>,
        rain: &Rain,
        wheel: &WheelSound,
        now: Instant,
    ) {
        self.seats.resize(eyes.len(), Seat::default());
        for (i, (seat, eye)) in self.seats.iter_mut().zip(eyes).enumerate() {
            seat.listen(rain.sound(i), wheel.heard_by(eye), now);
        }
    }

    pub(crate) fn line(&self, seat: usize, now: Instant, effect: Effect) -> Option<&'static str> {
        let listener = self.seats.get(seat)?;
        if self.thunder_until.is_some_and(|until| now < until) {
            return Some("Thunder rolls");
        }
        let event = listener.event.filter(|&(_, _, until)| now < until);
        if let Some((words, true, _)) = event {
            return Some(words);
        }
        listener.line(now, effect, touch_input::is_touch_device()).or_else(|| event.map(|(words, _, _)| words))
    }
}

impl crate::GameState {
    /// Called only when this seat's ordinary play hints are allowed and
    /// no Plan, placement hint or mill reading has taken their place.
    pub(crate) fn draw_sound_caption(&self, viewport: &ViewportRect, seat: usize) {
        let Some(line) = self.sound_captions.line(seat, Instant::now(), self.rain_effect()) else {
            return;
        };
        let player = &self.players[seat];
        if self.show_debug
            || self.map_screen.open
            || self.chat.open
            || player.nostrich_vow.is_some()
            || player.sighting
            || (seat == 0 && (self.build_guide.is_some() || self.world.world_type == "testlab"))
        {
            return;
        }
        let ctx = &self.renderer.egui.ctx;
        let trial = self.active_trial.is_some() || self.scenario.is_some();
        let touch = touch_input::is_touch_device().then(|| TouchLayout::for_hud(ctx));
        let _ = paint(ctx, viewport, touch, trial, line);
    }
}

/// A single quiet line, painted without an interactive Area. Fit the
/// actual galley or give way. Never chase the cursor or the reticle.
fn paint(
    ctx: &egui::Context,
    viewport: &ViewportRect,
    touch: Option<TouchLayout>,
    trial: bool,
    line: &'static str,
) -> Option<Rect> {
    let safe = crate::craft_ui::viewport_points(ctx, viewport);
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("sound_caption"),
        ))
        .with_clip_rect(safe);
    let words = painter.layout_no_wrap(line.into(), egui::FontId::proportional(15.0), Color32::WHITE);
    let size = words.size() + vec2(18.0, 10.0);
    let (w, h) = (safe.width(), safe.height());
    let rect = if let Some(layout) = touch {
        // Alongside Steps, beneath both lines of the Trial strip. On
        // narrow screens also clear the centred 'Under cover' cue.
        let egui::Pos2 { x, mut y } = touch_input::caption_start(w, h);
        if x + size.x > w * 0.5 - 64.0 {
            y = y.max(h * 0.26 + 20.0);
        }
        let rect = layout.place_rect(w, Rect::from_min_size(pos2(x, y), size));
        let map = layout.place_rect(w, touch_input::minimap_rect(w, h));
        if rect.intersects(map) || rect.bottom() > h * 0.5 - 24.0 {
            return None;
        }
        rect
    } else {
        // The corner map starts at the right. Reserve the middle for
        // weather, and for the race clock or challenge if present.
        let right =
            (w - crate::minimap::MINIMAP_DISPLAY_PTS - 12.0).min(w * 0.5 - if trial { 116.0 } else { 20.0 });
        // A short split viewport also has shelter text at 26% height.
        let top = if h < 210.0 { 2.0 } else { 8.0 };
        let rect = Rect::from_min_size(pos2(8.0, top), size);
        if rect.right() > right || rect.bottom() > h * 0.5 - 20.0 {
            return None;
        }
        rect
    }
    .translate(safe.min.to_vec2());
    if !safe.contains_rect(rect) {
        return None;
    }
    painter.rect_filled(rect, 6.0, Color32::from_black_alpha(222));
    painter.galley(
        rect.center() - words.rect.center().to_vec2(),
        words,
        Color32::WHITE,
    );
    Some(rect)
}

#[cfg(test)]
#[path = "sound_captions_tests.rs"]
mod tests;
