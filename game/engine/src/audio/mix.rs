//! Per-device sound selection. The game thread never waits for a recording.
use super::{AudioEngine, Sound};
use std::cell::Cell;
use web_time::Instant;

thread_local! {
    static MENU: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(crate) fn ui_cue(confirm: bool) {
    MENU.set(Some(confirm));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Mix {
    pub(super) quality: u8,
    pub(super) master: f32,
    pub(super) music: f32,
    pub(super) effects: f32,
    pub(super) ambience: f32,
}
impl Default for Mix {
    fn default() -> Self {
        Self {
            quality: 0,
            master: 1.,
            music: 1.,
            effects: 1.,
            ambience: 1.,
        }
    }
}

const TRACKS: [&str; 11] = [
    "lobby",
    "woodland",
    "trials",
    "cave_music",
    "forest",
    "stream",
    "cave",
    "wind",
    "surf",
    "submerged",
    "embers",
];
const STEPS: [[&str; 3]; 6] = [
    ["grass1", "grass2", "grass3"],
    ["wood1", "wood2", "wood3"],
    ["snow1", "snow2", "snow3"],
    ["water1", "water2", "water3"],
    ["gravel1", "gravel2", "gravel3"],
    ["stone1", "stone2", "stone3"],
];

/// Only a missing species recording warrants a fresh observation. Muted,
/// disabled and deliberately voice-limited sounds are already dealt with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CueStatus {
    Complete,
    Cold,
}

#[derive(Default)]
pub(super) struct Scene {
    pub(super) mix: Mix,
    variant: Cell<[usize; 6]>,
    count: Cell<u32>,
    levels: [f32; 11],
    last: Option<Instant>,
    theme: Option<usize>,
    age: f32,
    pub(super) paused: bool,
    menu: Option<Instant>,
    environment: [f32; 7],
    probe: Option<Instant>,
    limit: Cell<Option<(Instant, u8)>>,
}

impl AudioEngine {
    pub(crate) fn configure(&mut self, g: &crate::graphics_settings::GraphicsSettings) {
        let mix = Mix {
            master: super::effective_gain(g.master_volume, g.audio_muted),
            music: g.music_volume.clamp(0., 1.),
            effects: g.effects_volume.clamp(0., 1.),
            ambience: g.ambience_volume.clamp(0., 1.),
            quality: g.audio_quality.min(2),
        };
        if self.scene.mix == mix && self.gain == mix.master {
            return;
        }
        if mix.quality != self.scene.mix.quality || mix.master == 0. {
            self.scene.levels = [0.; 11];
            self.scene.age = 0.;
        }
        self.scene.mix = mix;
        #[cfg(not(target_arch = "wasm32"))]
        if self.stream_handle.is_some() {
            self.pack.get_mut().configure(mix);
        }
        #[cfg(target_arch = "wasm32")]
        if self.ctx.is_some() {
            super::web_pack::configure(
                mix.quality,
                mix.master,
                mix.music,
                mix.effects,
                mix.ambience,
            );
        }
        self.set_master(g.master_volume, g.audio_muted);
    }

    pub(crate) fn suspend_pack(&mut self, paused: bool) {
        if self.scene.paused == paused {
            return;
        }
        self.scene.paused = paused;
        #[cfg(target_arch = "wasm32")]
        if let Some(master) = &self.master {
            master.gain().set_value(if paused { 0. } else { self.gain });
        }
        if paused {
            self.scene.levels = [0.; 11];
            self.scene.last = None;
            #[cfg(not(target_arch = "wasm32"))]
            self.pack.get_mut().silence();
        }
        #[cfg(target_arch = "wasm32")]
        if self.ctx.is_some() {
            super::web_pack::suspend(paused);
        }
    }

    pub(crate) fn cue(
        &self,
        name: &'static str,
        fallback: Sound,
        gain: f32,
        pan: f32,
        rate: f32,
    ) -> CueStatus {
        if self.scene.paused || self.gain <= 0. || gain <= 0. || !gain.is_finite() {
            return CueStatus::Complete;
        }
        let now = Instant::now();
        let (start, count) = self
            .scene
            .limit
            .get()
            .filter(|(t, _)| now.duration_since(*t).as_millis() < 100)
            .unwrap_or((now, 0));
        if count >= 8 && !matches!(name, "win" | "fail" | "hurt" | "find") {
            return CueStatus::Complete;
        }
        self.scene.limit.set(Some((start, count.saturating_add(1))));
        let mix = self.scene.mix;
        let level = if is_animal(name) {
            mix.ambience
        } else {
            mix.effects
        };
        if level <= 0. {
            return CueStatus::Complete;
        }
        let pan = pan.clamp(-1., 1.);
        let rate = rate.clamp(0.6, 1.6);
        let gain = gain.min(1.);
        #[cfg(not(target_arch = "wasm32"))]
        let active = mix.quality > 0 && self.pack.borrow().available();
        #[cfg(target_arch = "wasm32")]
        let active = mix.quality > 0 && self.ctx.is_some();
        if active {
            #[cfg(not(target_arch = "wasm32"))]
            let played = self.pack.borrow_mut().play(
                self.stream_handle.as_ref(),
                mix,
                name,
                gain,
                pan,
                rate,
            );
            #[cfg(target_arch = "wasm32")]
            let played = super::web_pack::play(name, gain, pan, rate);
            if played {
                return CueStatus::Complete;
            }
        }
        // A missing animal recording must never announce the wrong species.
        if !is_animal(name) || matches!(name, "bird1" | "bird2") {
            self.play_scaled(fallback, gain);
        } else if active {
            return CueStatus::Cold;
        }
        CueStatus::Complete
    }

    pub(crate) fn step(&self, surface: &'static str, gain: f32, pan: f32, running: bool) {
        let i = match surface {
            "grass" => 0,
            "wood" => 1,
            "snow" => 2,
            "water" => 3,
            "gravel" => 4,
            _ => 5,
        };
        let n = self.scene.count.get().wrapping_add(1);
        self.scene.count.set(n);
        let mut previous = self.scene.variant.get();
        previous[i] = (previous[i] + 1 + usize::from(n % 5 == 1)) % 3;
        self.scene.variant.set(previous);
        let weight = [0.55, 0.45, 0.51, 0.85, 0.49, 0.50][i];
        let pitch = if running { 1.055 } else { 0.98 } + (n.wrapping_mul(7) % 11) as f32 * 0.005;
        self.cue(
            STEPS[i][previous[i]],
            Sound::Footstep,
            gain * weight,
            pan,
            pitch,
        );
    }

    pub(super) fn bed(&mut self, name: &'static str, level: f32) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            self.ctx.is_some() && super::web_pack::bed(name, level)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mix = self.scene.mix;
            let group = if TRACKS[..4].contains(&name) {
                mix.music
            } else {
                mix.ambience
            };
            self.stream_handle.as_ref().is_some_and(|handle| {
                self.pack
                    .get_mut()
                    .bed(handle, name, level * self.gain * group)
            })
        }
    }

    fn arrange(&mut self, theme: Option<usize>, danger: bool, now: Instant) {
        let s = &mut self.scene;
        let dt = s
            .last
            .replace(now)
            .map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.25));
        if s.theme != theme {
            s.theme = theme;
            s.age = 0.;
        }
        s.age += dt;
        let mut targets = [0.; 11];
        if let Some(i) = theme {
            // One phrase, followed by room for the world. Re-arm after a quiet interval.
            let period = [90., 113., 83., 129.][i];
            if s.age >= period {
                s.age = 0.;
            }
            if s.age < [60., 35., 31., 37.][i] {
                targets[i] = [0.41, 0.28, 0.31, 0.24][i] * if danger { 0.32 } else { 1. };
            }
            if i != 0 {
                targets[4..].copy_from_slice(&s.environment);
            }
        }
        for (i, name) in TRACKS.iter().enumerate() {
            let prev = self.scene.levels[i];
            let target = targets[i];
            let mut next =
                prev + (target - prev) * (1. - (-dt / if i < 4 { 0.42 } else { 0.24 }).exp());
            if (next - target).abs() < 0.001 {
                next = target;
            }
            self.scene.levels[i] = next;
            if next > 0. || prev > 0. {
                self.bed(name, next);
            }
        }
    }
}

/// Daytime canopy, exposed wind and whether nearby sea-level water breaks on shore.
fn landscape(biome: crate::biome::Biome) -> (f32, f32, bool) {
    use crate::biome::Biome::*;
    match biome {
        Ocean | DeepOcean | Beach => (0., 0.16, true),
        River => (0.21, 0.04, false),
        Desert => (0., 0.23, false),
        Mountains | SnowyTundra => (0., 0.28, false),
        Forest | BirchForest => (0.34, 0.045, false),
        Taiga => (0.19, 0.12, false),
        Jungle => (0.39, 0.025, false),
        Plains | Savanna => (0.16, 0.1, false),
    }
}

// Only inspect a small cube at the soundscape cadence. A workshop full of
// furnaces produces a single layer with the nearest source setting its level.
fn hearth_level(world: &crate::world::World, p: glam::IVec3) -> f32 {
    use crate::block::{CAMPFIRE, CAMPFIRE_SMOKE, FIRE, FURNACE_LIT, LAVA};
    let mut heat: f32 = 0.;
    for x in -3..=3 {
        for z in -3..=3 {
            for y in -2..=2 {
                let d = x * x + y * y + z * z;
                if d >= 16 {
                    continue;
                }
                let source = match world.get_block(p.x + x, p.y + y, p.z + z) {
                    CAMPFIRE | CAMPFIRE_SMOKE | FIRE => 0.4,
                    LAVA | FURNACE_LIT => 0.23,
                    _ => continue,
                };
                heat = heat.max(source * (1. - (d as f32).sqrt() * 0.25));
            }
        }
    }
    heat
}

impl crate::GameState {
    pub(crate) fn update_soundscape(&mut self) {
        let now = Instant::now();
        let paused = !self.window.has_focus();
        self.audio.suspend_pack(paused);
        if paused {
            MENU.set(None);
            return;
        }
        if let Some(confirm) = MENU.take()
            && self
                .audio
                .scene
                .menu
                .is_none_or(|t| now.duration_since(t).as_millis() > 75)
        {
            self.audio.scene.menu = Some(now);
            self.audio.cue(
                if confirm { "confirm" } else { "ui" },
                Sound::Place,
                if confirm { 0.19 } else { 0.11 },
                0.,
                1.,
            );
        }
        if !matches!(self.mode, crate::GameMode::Playing) {
            self.audio.scene.probe = None;
            self.creature_sounds = Default::default();
        } else if !self.handover_holds_play()
            && (self.graphics.sound_captions
                || (self.audio.scene.mix.quality > 0
                    && self.audio.gain > 0.
                    && self.audio.scene.mix.ambience > 0.))
        {
            self.present_creature_sounds(now);
        }
        if self.audio.scene.mix.quality == 0 || self.audio.gain == 0. {
            return;
        }
        let theme = match self.mode {
            crate::GameMode::Menu(_) => Some(0),
            crate::GameMode::Playing if !self.handover_holds_play() => {
                if self
                    .audio
                    .scene
                    .probe
                    .is_none_or(|t| now.duration_since(t).as_millis() >= 350)
                {
                    self.audio.scene.probe = Some(now);
                    let mut env = [0.; 7];
                    let day = crate::camera::compute_sun(
                        self.world.effective_world_time(self.world_time),
                    )
                    .1 > 0.38;
                    let share = 1. / self.players.len().max(1) as f32;
                    for seat in &self.players {
                        let p = seat.player.pos.floor().as_ivec3();
                        let open = crate::bloom::present::under_open_sky(
                            &self.world,
                            seat.player.eye_pos(),
                        );
                        let mut water: f32 = if seat.player.in_water { 1. } else { 0. };
                        let mut foliage: f32 = 0.;
                        for (dx, dz) in [
                            (1, 0),
                            (-1, 0),
                            (0, 1),
                            (0, -1),
                            (1, 1),
                            (1, -1),
                            (-1, 1),
                            (-1, -1),
                        ] {
                            for r in [2, 4, 7] {
                                let (x, z) = (p.x + dx * r, p.z + dz * r);
                                for y in [p.y - 2, p.y - 1, p.y] {
                                    if self.world.get_block(x, y, z) == crate::block::WATER {
                                        water = water.max(1. - r as f32 / 9.);
                                    }
                                }
                                if crate::block::is_any_leaves(self.world.get_block(x, p.y + 4, z))
                                {
                                    foliage = 1.;
                                }
                            }
                        }
                        let eye = seat.player.eye_pos().floor().as_ivec3();
                        if self.world.get_block(eye.x, eye.y, eye.z) == crate::block::WATER {
                            env[5] += share * 0.42;
                            continue;
                        }
                        let biome = self.biome_gen.biome_at(p.x, p.z);
                        let weather = self.tick_counter < self.weather_rain_until;
                        let (canopy, wind, shore) = landscape(biome);
                        if open {
                            if day && !weather {
                                env[0] += share * canopy * (0.3 + 0.7 * foliage);
                            }
                            env[3] += share
                                * (wind
                                    + if self.tick_counter < self.weather_storm_until {
                                        0.14
                                    } else {
                                        0.
                                    });
                        } else if self.world.sky_light_at(p.x, p.y + 1, p.z) == 0 {
                            env[2] += share * 0.32;
                        }
                        // A coastal cave or a pond above the sea is still fresh water acoustically.
                        let coast = shore && open && (p.y - crate::biome::SEA_LEVEL).abs() <= 5;
                        env[if coast { 4 } else { 1 }] += share * water * 0.35;
                        env[6] += share * hearth_level(&self.world, p);
                    }
                    self.audio.scene.environment = env;
                }
                if self.active_trial.is_some()
                    || self.in_island_world()
                    || self.scenario.as_ref().is_some_and(|s| {
                        s.def().kind == crate::scenario::ScenarioKind::Challenge && !s.is_ended()
                    })
                {
                    Some(2)
                } else if self.audio.scene.environment[2] > 0.15 {
                    Some(3)
                } else {
                    Some(1)
                }
            }
            _ => None,
        };
        let danger = self
            .players
            .iter()
            .any(|p| p.combat.hurt_vignette_alpha() > 0.);
        self.audio.arrange(theme, danger, now);
    }
}

impl Mix {
    pub(super) fn group(self, sound: Sound) -> f32 {
        match sound {
            Sound::Insects | Sound::Birdsong | Sound::BirdsongWhistle | Sound::BirdsongTrill => {
                self.ambience
            }
            _ => self.effects,
        }
    }
}

pub(super) fn is_animal(name: &str) -> bool {
    name.starts_with("creature_")
        || matches!(
            name,
            "bird1" | "bird2" | "cow" | "pig" | "chicken" | "sheep" | "cat" | "wolf"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use web_time::Duration;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn cold_creature_retries_after_full_decoder_queue_and_mixes_real_pcm() {
        let mut audio = AudioEngine::new_silent();
        audio.scene.mix.quality = 1;
        audio.test_cold_output();
        let call = |audio: &AudioEngine, name| audio.cue(name, Sound::Insects, 0.5, 1., 1.);
        assert_eq!(call(&audio, "cow"), CueStatus::Cold);
        // The controlled decoder has a single request slot. A full queue
        // must leave the second species able to ask again.
        assert_eq!(call(&audio, "wolf"), CueStatus::Cold);
        audio.test_decode_next("cow");
        assert_eq!(call(&audio, "wolf"), CueStatus::Cold);
        assert!(audio.test_take_shots().is_empty());
        audio.test_decode_next("wolf");
        assert_eq!(call(&audio, "wolf"), CueStatus::Complete);
        let shots = audio.test_take_shots();
        assert_eq!(shots.len(), 1);
        assert!(shots[0].iter().step_by(2).all(|&v| v == 0.));
        assert!(shots[0].iter().skip(1).step_by(2).any(|&v| v != 0.));
    }

    #[test]
    fn all_landscapes_leave_space_for_actions() {
        for biome in crate::biome::Biome::ALL {
            let (trees, wind, _) = landscape(biome);
            assert!((0.0..0.5).contains(&(trees + wind)));
        }
        assert!(landscape(crate::biome::Biome::Beach).2);
        assert!(!landscape(crate::biome::Biome::River).2);
    }

    #[test]
    fn themes_leave_silence_and_return_without_stacking() {
        let mut audio = AudioEngine::new_silent();
        let t = Instant::now();
        for i in 0..160 {
            audio.arrange(Some(1), false, t + Duration::from_millis(i * 250));
        }
        assert_eq!(&audio.scene.levels[..4], &[0.; 4]);
        for i in 160..180 {
            audio.arrange(Some(2), false, t + Duration::from_millis(i * 250));
        }
        assert!(audio.scene.levels[2] > 0.3);
        for i in 180..200 {
            audio.arrange(Some(0), false, t + Duration::from_millis(i * 250));
        }
        assert_eq!(&audio.scene.levels[1..4], &[0.; 3]);
        assert!(audio.scene.levels[0] > 0.4);
        audio.suspend_pack(true);
        assert_eq!(audio.scene.levels, [0.; 11]);
    }

    #[test]
    fn alternating_surfaces_never_repeat_the_previous_take() {
        let audio = AudioEngine::new_silent();
        for _ in 0..32 {
            let before = audio.scene.variant.get();
            for name in ["grass", "wood", "snow", "water", "gravel", "stone"] {
                audio.step(name, 0.5, 0., false);
            }
            for (i, last) in before.iter().enumerate() {
                assert_ne!(*last, audio.scene.variant.get()[i]);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn all_named_calls_and_footsteps_are_available_in_both_tiers() {
        for name in STEPS.into_iter().flatten().chain(TRACKS).chain([
            "cow", "pig", "chicken", "cat", "wolf", "sheep", "bird1", "bird2", "rail",
        ]) {
            for ultra in [true, false] {
                assert!(
                    super::super::catalogue::recording(name, ultra).is_some(),
                    "{name}"
                );
            }
        }
    }
}

#[cfg(test)]
impl AudioEngine {
    pub(crate) fn test_environment(&mut self) -> [f32; 7] {
        self.scene.probe = None;
        self.scene.environment
    }
    pub(crate) fn test_theme(&self) -> Option<&'static str> {
        self.scene.theme.map(|i| TRACKS[i])
    }
}
