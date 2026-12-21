//! Rain as experienced by a local player. The weather window remains the
//! authority's. A roof changes the view and the sound, never the simulation.

use crate::block::{self, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::world::{MAX_CHUNK_Y, World};
use glam::Vec3;

/// Highest obstruction directly above a point, where rain first lands.
/// A nearby cave ceiling can still be far below the rain on the hill.
/// Light leaks round an eave
/// and passes through glass, so sky light cannot answer this question.
/// Skip whole absent sections and read the column in place. This bounds
/// the search even in a tall cave and avoids a hash lookup per air cell.
fn overhead(world: &World, registry: &BlockRegistry, p: Vec3) -> Option<f32> {
    let (x, y, z) = (
        p.x.floor() as i32,
        (p.y.floor() as i32).max(0),
        p.z.floor() as i32,
    );
    let side = CHUNK_SIZE as i32;
    let (cx, cz) = (x.div_euclid(side), z.div_euclid(side));
    let (lx, lz) = (x.rem_euclid(side) as usize, z.rem_euclid(side) as usize);
    for cy in (y / side..=MAX_CHUNK_Y).rev() {
        let Some(chunk) = world.chunk_for_block_read(cx, cy, cz) else {
            continue;
        };
        if chunk.is_empty() {
            continue;
        }
        let base = cy * side;
        for ly in ((y - base).max(0) as usize..CHUNK_SIZE).rev() {
            let id = chunk.get(lx, ly, lz);
            if id == block::AIR {
                continue;
            }
            let by = base + ly as i32;
            if crate::block_shape::is_shaped(id) {
                // Use the same live boxes as walking. A closed trapdoor
                // shelters you, an open one only catches rain at its edge.
                for b in world.collision_boxes_at(x, by, z, registry) {
                    if b.min[0] <= p.x
                        && p.x < b.max[0]
                        && b.min[2] <= p.z
                        && p.z < b.max[2]
                        && p.y < b.max[1]
                    {
                        return Some(b.min[1]);
                    }
                }
            } else if registry.is_solid(id) || block::is_fluid(id) {
                return Some(by as f32);
            }
        }
    }
    None
}

/// Ask again as a streak falls. This catches a roof placed *after*
/// emission, and one higher than the point where a drop was spawned.
pub(crate) fn exposed(world: &World, registry: &BlockRegistry, point: Vec3) -> bool {
    overhead(world, registry, point).is_none()
}

/// An exposed seat always gets a weather cue, including with particles
/// and sound both off. The roof, weather clock and sound mix are separate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    Drops,
    Streaks,
    Still,
}

impl Effect {
    /// Only the stationary badge and desktop streaks name the rain.
    /// Touch leaves the top of the screen clear for the active task.
    pub(crate) fn names_rain(self, touch: bool) -> bool {
        self == Self::Still || (self == Self::Streaks && !touch)
    }

    pub(crate) fn for_view(
        particles: crate::graphics_settings::ParticleLevel,
        reduce_motion: bool,
    ) -> Self {
        if reduce_motion {
            Self::Still
        } else if particles == crate::graphics_settings::ParticleLevel::Off {
            Self::Streaks
        } else {
            Self::Drops
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sound {
    Wash,
    Patter,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct View {
    pub(crate) covered: bool,
    cue_left: f32,
    audible: bool,
}

impl View {
    pub(crate) fn show_cue(self) -> bool {
        self.cue_left > 0.0
    }
}

/// One pair of volume controls for the shared speakers. Each viewport
/// still gets its own dry threshold and its own brief visual cue.
#[derive(Default)]
pub(crate) struct Rain {
    views: Vec<View>,
    levels: [f32; 2],
    overcast: Option<f32>,
}

impl Rain {
    /// Shared weather, independent of roof, particle budget, sound and focus.
    pub(crate) fn sky_clarity(&self) -> f32 {
        1.0 - self.overcast.unwrap_or_default()
    }

    pub(crate) fn view(&self, index: usize) -> Option<View> {
        self.views.get(index).copied()
    }

    /// Pre-mute target for just this eye. A cave can have the same
    /// visual shelter as a porch but contribute nothing to the mix.
    pub(crate) fn sound(&self, index: usize) -> Option<Sound> {
        let view = self.view(index)?;
        view.audible.then_some(if view.covered { Sound::Patter } else { Sound::Wash })
    }

    fn advance(
        &mut self,
        world: &World,
        registry: &BlockRegistry,
        eyes: impl ExactSizeIterator<Item = Vec3>,
        raining: bool,
        dt: f32,
    ) -> [f32; 2] {
        // Ease the sky over two seconds. Do this before any audio early
        // return, including a muted player walking out after the rain.
        // On entry show the actual sky immediately, including a saved storm.
        let cover = self.overcast.get_or_insert(if raining { 1.0 } else { 0.0 });
        let change = if raining { dt } else { -dt };
        *cover = (*cover + 0.5 * change).clamp(0.0, 1.0);
        let mut target = [0.0; 2];
        let seats = eyes.len();
        if raining && seats != 0 {
            self.views.resize(seats, View::default());
            let share = 1.0 / seats as f32;
            for (view, eye) in self.views.iter_mut().zip(eyes) {
                let roof = overhead(world, registry, eye);
                let covered = roof.is_some();
                let submerged = block::is_fluid(world.get_block(
                    eye.x.floor() as i32,
                    eye.y.floor() as i32,
                    eye.z.floor() as i32,
                ));
                view.cue_left = if !covered || submerged {
                    0.0
                } else if !view.covered {
                    1.6
                } else {
                    (view.cue_left - dt).max(0.0)
                };
                view.covered = covered;
                // A porch has a soft patter. Far underground, leave
                // silence, even when another local player is outside.
                let gain = if submerged {
                    0.0
                } else if let Some(y) = roof {
                    ((24.0 - (y - eye.y)) / 16.0).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                view.audible = gain > 0.0;
                target[usize::from(covered)] += share * gain;
            }
        } else {
            self.views.clear();
            if self.levels == [0.0; 2] {
                return self.levels;
            }
        }
        // Ease over the threshold at the same speed at 30 and 120 fps.
        // Snap the last inaudible tail to zero so the loops can stop.
        let blend = 1.0 - (-dt / 0.16).exp();
        for (level, goal) in self.levels.iter_mut().zip(target) {
            *level += (goal - *level) * blend;
            if (*level - goal).abs() < 0.001 {
                *level = goal;
            }
        }
        self.levels
    }
}

impl crate::GameState {
    pub(crate) fn rain_effect(&self) -> Effect {
        Effect::for_view(self.effective_quality().particles, self.graphics.reduce_motion)
    }

    /// Even when no further frame is due (focus loss, Android suspend),
    /// do not leave an infinite source running in the background.
    pub(crate) fn silence_ambience(&mut self) {
        self.rain.levels = [0.0; 2];
        self.wheel_sound = Default::default();
        self.creature_sounds = Default::default();
        self.sound_captions.clear();
        self.audio.set_ambience([0.0; 3]);
    }

    /// Weather and wheel state can come from a host. Each local eye
    /// contributes to the shared sound, even with particles disabled.
    pub(crate) fn present_ambience(&mut self, dt: f32) -> bool {
        let raining = crate::weather::world_has_weather(self.world.is_workshop)
            && self.tick_counter < self.weather_rain_until;
        let levels = self.rain.advance(
            &self.world,
            &self.registry,
            self.players.iter().map(|p| p.player.eye_pos()),
            raining,
            dt,
        );
        // The Wind Turbine's blades turn whatever the sound does (`renderer::turbine`).
        let blades = !self.graphics.reduce_motion && matches!(self.mode, crate::GameMode::Playing);
        self.renderer.show_blades(blades.then_some(self.tick_counter));
        self.renderer.show_flames(blades.then_some(self.tick_counter));
        let output = self.audio.ambience_enabled();
        let captions = self.graphics.sound_captions;
        let paddles = !self.graphics.reduce_motion && self.renderer.has_stock_wheel();
        if !paddles {
            self.renderer.show_paddles(None);
        }
        if !(output || captions || paddles)
            || !matches!(self.mode, crate::GameMode::Playing)
            || !self.window.has_focus()
            || self.handover_holds_play()
        {
            self.silence_ambience();
        } else {
            let wheel = self.wheel_sound.advance(
                &self.world,
                &self.loaded_columns,
                self.players.iter().map(|p| p.player.eye_pos()),
                dt,
            );
            if paddles {
                self.renderer.show_paddles(self.wheel_sound.nearby().then_some(self.tick_counter));
            }
            if captions {
                self.sound_captions.listen(
                    self.players.iter().map(|p| p.player.eye_pos()),
                    &self.rain,
                    &self.wheel_sound,
                    web_time::Instant::now(),
                );
            } else {
                self.sound_captions.clear();
            }
            // Visual cues work with the audio off.
            let rain = self.graphics.rain_volume;
            let mix = if output { [levels[0] * rain, levels[1] * rain, wheel] } else { [0.0; 3] };
            self.audio.set_ambience(mix);
        }
        raining
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_clarity_follows_the_weather_even_without_audio() {
        let world = World::new();
        let registry = BlockRegistry::new();
        let mut rain = Rain::default();
        let mut step = |wet| {
            rain.advance(&world, &registry, std::iter::empty(), wet, 0.25);
            rain.sky_clarity()
        };
        assert_eq!(step(true), 0.0, "start in a saved storm");
        for i in 1..=8 {
            assert_eq!(step(false), i as f32 / 8.0);
        }
        for i in 1..=8 {
            assert_eq!(step(true), 1.0 - i as f32 / 8.0);
        }
    }

    #[test]
    fn a_glass_porch_and_a_moving_trapdoor_use_the_actual_column() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        let eye = Vec3::new(-0.5, 70.6, -16.5);
        let pos = (-1, 72, -17);
        world.set_block(-1, 69, -17, block::STONE);
        world.set_block(-1, 71, -17, block::TORCH);
        assert!(exposed(&world, &registry, eye));
        world.set_block(-1, 72, -17, block::GLASS);
        world.set_sky_light_at(-1, 70, -17, 15);
        assert!(!exposed(&world, &registry, eye));
        assert!(exposed(&world, &registry, eye + Vec3::X));
        assert!(exposed(&world, &registry, eye + Vec3::Y * 3.0));
        world.set_block(-1, 72, -17, block::OAK_TRAPDOOR);
        assert!(!exposed(&world, &registry, eye));
        world.set_meta(pos, crate::block_shape::toggled_open(0));
        assert!(exposed(&world, &registry, eye));
        world.set_block(-1, 255, -17, block::STONE);
        assert!(
            !exposed(&world, &registry, eye),
            "even a roof above the drop emitter counts"
        );
    }

    #[test]
    fn the_mixed_weather_does_not_double_with_another_seat() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        let covered = Vec3::new(0.5, 65.0, 0.5);
        let open = covered + Vec3::X;
        world.set_block(0, 68, 0, block::STONE);
        let mut rain = Rain::default();
        for _ in 0..120 {
            rain.advance(
                &world,
                &registry,
                [covered, open].into_iter(),
                true,
                1.0 / 60.0,
            );
        }
        assert_eq!(rain.levels, [0.5, 0.5]);
        assert!(rain.view(0).unwrap().covered);
        assert!(
            !rain.view(0).unwrap().show_cue(),
            "the cue fades, the roof remains"
        );
        assert!(!rain.view(1).unwrap().covered);
        for _ in 0..60 {
            rain.advance(&world, &registry, [open; 4].into_iter(), true, 1.0 / 30.0);
        }
        assert_eq!(rain.levels, [1.0, 0.0]);
        let crossing = rain.advance(&world, &registry, [covered].into_iter(), true, 0.05);
        assert!(rain.view(0).unwrap().show_cue());
        assert!(rain.view(1).is_none());
        assert!(
            crossing[0] > 0.0 && crossing[1] > 0.0,
            "crossfade instead of a hard cut"
        );
        for _ in 0..60 {
            rain.advance(&world, &registry, [covered].into_iter(), false, 1.0 / 30.0);
        }
        assert_eq!(rain.levels, [0.0, 0.0]);
        assert!(rain.view(0).is_none());
    }

    #[test]
    fn deep_rock_and_submerged_eyes_stay_quiet() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        world.set_block(0, 68, 0, block::STONE);
        world.set_block(0, 96, 0, block::STONE);
        world.set_block(1, 65, 0, block::WATER);
        let eyes = [Vec3::new(0.5, 65.4, 0.5), Vec3::new(1.5, 65.4, 0.5)];
        let mut rain = Rain::default();
        assert_eq!(
            rain.advance(&world, &registry, eyes.into_iter(), true, 0.05),
            [0.0, 0.0]
        );
        assert!(rain.view(1).unwrap().covered);
        assert!(!rain.view(1).unwrap().show_cue());
    }

    #[test]
    fn sound_captions_follow_each_eyes_rain_target_not_the_shared_mix_or_fading_tail() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        let eyes = [0, 1, 2, 3].map(|x| Vec3::new(x as f32 + 0.5, 65.0, 0.5));
        world.set_block(1, 70, 0, block::GLASS);
        world.set_block(2, 70, 0, block::STONE);
        world.set_block(2, 89, 0, block::STONE);
        world.set_block(3, 65, 0, block::WATER);
        let mut rain = Rain::default();
        let mut captions = crate::sound_captions::Captions::default();
        let wheel = crate::audio::wheel::WheelSound::default();
        let now = web_time::Instant::now();
        let mut frame = |world: &World, raining| {
            let levels = rain.advance(world, &registry, eyes.into_iter(), raining, 0.05);
            captions.listen(eyes.into_iter(), &rain, &wheel, now);
            (levels, [0, 1, 2, 3].map(|i| captions.line(i, now, Effect::Drops)))
        };
        let outside = Some("Rain falls");
        let under = Some("Rain taps above");
        let (mix, words) = frame(&world, true);
        assert!(mix.iter().all(|gain| *gain > 0.0));
        assert_eq!(words, [outside, under, None, None]);
        world.set_block(1, 70, 0, block::AIR);
        world.set_block(2, 89, 0, block::AIR);
        assert_eq!(frame(&world, true).1, [outside, outside, under, None]);
        let (tail, words) = frame(&world, false);
        assert!(tail.iter().all(|gain| *gain > 0.0));
        assert_eq!(words, [None; 4]);
    }

    #[test]
    fn shelter_fades_at_the_same_rate_on_a_phone_and_a_fast_desktop() {
        let world = World::new();
        let registry = BlockRegistry::new();
        let after_half_a_second = |fps| {
            let mut rain = Rain::default();
            for _ in 0..fps / 2 {
                rain.advance(
                    &world,
                    &registry,
                    [Vec3::ZERO].into_iter(),
                    true,
                    1.0 / fps as f32,
                );
            }
            rain.levels[0]
        };
        assert!((after_half_a_second(30) - after_half_a_second(120)).abs() < 0.0001);
    }

    #[test]
    fn only_the_exposed_low_detail_seat_draws_streaks() {
        use crate::screen::ViewportRect;
        use egui::epaint::Shape;
        let ctx = egui::Context::default();
        for (width, height) in [(766, 336), (640, 480)] {
            use crate::graphics_settings::ParticleLevel::{Full, Off, Reduced};
            for (level, reduce_motion) in [
                (Off, false),
                (Full, false),
                (Reduced, false),
                (Off, true),
                (Full, true),
                (Reduced, true),
            ] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2((2 * width) as f32, height as f32),
                    )),
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| {
                    for covered in [false, true] {
                        let viewport = ViewportRect {
                            x: if covered { width } else { 0 },
                            y: 0,
                            width,
                            height,
                        };
                        let view = View {
                            covered,
                            cue_left: if covered { 1.6 } else { 0.0 },
                            audible: true,
                        };
                        let effect = Effect::for_view(level, reduce_motion);
                        crate::hud_ui::draw_rain_overlay(ui.ctx(), &viewport, 42, view, effect);
                    }
                });
                let mut streaks = 0;
                let mut still_marks = 0;
                let mut cue = false;
                let mut rain_label = false;
                for shape in output.shapes {
                    match shape.shape {
                        Shape::LineSegment { points, .. } => {
                            assert!(shape.clip_rect.right() <= width as f32);
                            if reduce_motion {
                                let badge = crate::touch_input::TouchLayout::Standard
                                    .rain_cue(width as f32, height as f32);
                                assert!(points.iter().all(|p| badge.contains(*p)));
                                still_marks += 1;
                            } else {
                                streaks += 1;
                            }
                        }
                        Shape::Text(text) if text.galley.text() == "Rain" => {
                            assert!(shape.clip_rect.right() <= width as f32);
                            assert!(
                                shape
                                    .clip_rect
                                    .contains_rect(text.galley.rect.translate(text.pos.to_vec2()))
                            );
                            rain_label = true;
                        }
                        Shape::Text(text) if text.galley.text() == "Under cover" => {
                            assert!(shape.clip_rect.left() >= width as f32);
                            assert!(
                                shape
                                    .clip_rect
                                    .contains_rect(text.galley.rect.translate(text.pos.to_vec2()))
                            );
                            cue = true;
                        }
                        _ => {}
                    }
                }
                assert_eq!(
                    streaks,
                    if level == Off && !reduce_motion {
                        70
                    } else {
                        0
                    }
                );
                assert_eq!(rain_label, level == Off || reduce_motion);
                assert_eq!(still_marks, if reduce_motion { 3 } else { 0 });
                assert!(
                    cue,
                    "silent shelter cue in this seat at both quality levels"
                );
            }
        }
    }
}
