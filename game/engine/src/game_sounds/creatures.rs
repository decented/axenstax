//! Species-aware presentation of the actual local or mirrored mob bodies.
//! Sampling real displacement makes a blocked animal, a stationary mount,
//! and a paused world quiet. No sound decisions enter simulation or saves.

use super::{Cue, GameState, Sound, Surface, surface};
use crate::audio::CueStatus;
use crate::entity::{MobKind, OnGround, Position};
use crate::mob::MobType;
use glam::Vec3;
use std::collections::HashMap;
use web_time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Gait {
    Hoof,
    Paw,
    Foot,
    Hop,
    Wing,
    Buzz,
    Swim,
    Scuttle,
    Balloon,
}

struct Voice {
    call: Cue,
    gait: Gait,
    /// Minimum time before another idle call from this individual.
    quiet: u64,
}

impl Voice {
    fn new(name: &'static str, words: &'static str, gait: Gait, quiet: u64) -> Self {
        Self {
            call: Cue::new(name, Sound::Insects, words),
            gait,
            quiet,
        }
    }

    fn for_species(kind: MobType) -> Self {
        use Gait::*;
        use MobType::*;
        // Exhaustive by design. New species must choose a real sound and
        // gait, even when their idle behaviour is deliberately quiet.
        match kind {
            Cow => Self::new("cow", "Cow lows", Hoof, 14),
            Chicken => Self::new("chicken", "Chicken clucks", Foot, 12),
            Pig => Self::new("pig", "Pig grunts", Hoof, 13),
            Sheep => Self::new("sheep", "Sheep bleats", Hoof, 14),
            Villager => Self::new("creature_villager", "Villager rustles clothing", Foot, 18),
            Peddler => Self::new("creature_peddler", "Peddler's wares jingle", Foot, 18),
            Wolf => Self::new("wolf", "Wolf howls", Paw, 25),
            Horse => Self::new("creature_horse", "Horse neighs", Hoof, 18),
            Rabbit => Self::new("creature_rabbit", "Rabbit thumps", Hop, 0),
            Goat => Self::new("creature_goat", "Goat bleats", Hoof, 14),
            Bee => Self::new("creature_bee", "Bee buzzes", Buzz, 5),
            Squid => Self::new("creature_squid", "Squid glides through water", Swim, 0),
            Nostrich => Self::new("creature_nostrich", "Nostrich booms", Foot, 18),
            Bear => Self::new("creature_bear", "Bear huffs", Paw, 22),
            Hyena => Self::new("creature_hyena", "Hyena cackles", Paw, 22),
            Brigand => Self::new(
                "creature_brigand",
                "Brigand's leather gear creaks",
                Foot,
                17,
            ),
            Marauder => Self::new("creature_marauder", "Marauder's gear clinks", Foot, 17),
            Berserker => Self::new("creature_berserker", "Berserker breathes heavily", Foot, 14),
            Knight => Self::new("creature_knight", "Knight's armour rattles", Foot, 18),
            Fish => Self::new("creature_fish", "Fish flicks its tail", Swim, 0),
            Shark => Self::new("creature_shark", "Shark displaces water", Swim, 0),
            GlowSquid => Self::new(
                "creature_glow_squid",
                "Glow squid pulses through water",
                Swim,
                0,
            ),
            Fox => Self::new("creature_fox", "Fox barks", Paw, 22),
            PolarBear => Self::new("creature_polar_bear", "Polar bear huffs", Paw, 22),
            Reindeer => Self::new("creature_reindeer", "Reindeer grunts", Hoof, 18),
            Cat => Self::new("cat", "Cat mews", Paw, 16),
            Parrot => Self::new("creature_parrot", "Parrot chirps", Wing, 12),
            Donkey => Self::new("creature_donkey", "Donkey brays", Hoof, 18),
            Mule => Self::new("creature_mule", "Mule snorts", Hoof, 18),
            Crab => Self::new("creature_crab", "Crab scuttles", Scuttle, 0),
            Blimp => Self::new("creature_blimp", "Blimp rigging creaks", Balloon, 0),
        }
    }

    fn movement(&self, kind: MobType, floor: Surface) -> (Cue, f32) {
        use Gait::*;
        let (mut cue, spacing) = match self.gait {
            Swim => (self.call.scaled(0.29, 1.0), 2.4),
            Balloon => (self.call.scaled(0.48, 1.0), 3.2),
            Scuttle => (self.call.scaled(0.29, 1.0), 1.2),
            Hop => (self.call.scaled(0.36, 1.0), 1.0),
            Wing => (
                Cue::new("creature_wing", Sound::Footstep, "Wings flutter").scaled(0.31, 1.0),
                2.5,
            ),
            Buzz => (self.call.scaled(0.36, 1.0), 4.0),
            Hoof => {
                let weight = match kind {
                    MobType::Horse | MobType::Donkey | MobType::Mule => (0.7, 1.75),
                    MobType::Cow | MobType::Reindeer => (0.4, 1.55),
                    _ => (0.31, 1.3),
                };
                (
                    Cue::new("creature_hoof", Sound::Footstep, "Hooves clop").scaled(weight.0, 1.0),
                    weight.1,
                )
            }
            Paw => (
                Cue::new("creature_paw", Sound::Footstep, "Paws patter").scaled(
                    if matches!(kind, MobType::Bear | MobType::PolarBear) {
                        0.55
                    } else {
                        0.24
                    },
                    1.0,
                ),
                1.3,
            ),
            Foot => (
                Cue::new("creature_foot", Sound::Footstep, "Footsteps nearby").scaled(
                    if kind == MobType::Nostrich {
                        0.58
                    } else if kind == MobType::Chicken {
                        0.18
                    } else {
                        0.46
                    },
                    1.0,
                ),
                1.45,
            ),
        };
        if matches!(self.gait, Hoof | Paw | Foot | Hop | Scuttle) {
            match floor {
                Surface::Water => {
                    cue = Cue::new("creature_swim", Sound::Footstep, "Water swishes")
                        .scaled(0.3, 0.9);
                }
                Surface::Snow => {
                    cue.gain *= 0.65;
                    cue.rate *= 0.91;
                }
                Surface::Grass => {
                    cue.gain *= 0.78;
                    cue.rate *= 0.96;
                }
                Surface::Stone | Surface::Wood => {
                    cue.rate *= 1.13;
                }
                Surface::Gravel => {}
            }
        }
        (cue, spacing)
    }
}

struct Actor {
    pos: Vec3,
    next_call: Instant,
    stride: f32,
    seed: u64,
    generation: u64,
    airborne: bool,
}

impl Actor {
    fn first(pos: Vec3, seed: u64, now: Instant, generation: u64) -> Self {
        Self {
            pos,
            next_call: now + Duration::from_millis(1300 + seed % 4400),
            stride: 0.0,
            seed,
            generation,
            airborne: false,
        }
    }

    fn vary(&mut self) -> f32 {
        // Individual, repeatable pitch and inter-call jitter. No gameplay RNG.
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        0.93 + ((self.seed >> 32) % 15) as f32 * 0.01
    }

    fn travelled(&mut self, pos: Vec3, grounded: bool, three_d: bool, spacing: f32) -> bool {
        let delta = pos - self.pos;
        self.pos = pos;
        let distance = if three_d {
            delta.length()
        } else {
            delta.x.hypot(delta.z)
        };
        // Never replay catch-up steps after a teleport or tab suspension.
        if !grounded || !delta.is_finite() || delta.length() > 4.0 {
            self.stride = 0.0;
            return false;
        }
        if distance < 0.015 {
            return false;
        }
        self.stride += distance;
        if self.stride < spacing {
            return false;
        }
        self.stride %= spacing;
        true
    }
}

#[derive(Clone, Copy)]
struct Audible {
    pos: Vec3,
    cue: Cue,
    distance: f32,
}

fn prefer(candidate: Audible, best: &mut Option<Audible>) -> bool {
    if best.is_none_or(|other| other.distance > candidate.distance) {
        *best = Some(candidate);
        true
    } else {
        false
    }
}

/// A single opportunity to observe the same caller again. Never keep a
/// position or queue a sound to play when a download or decode finishes.
#[derive(Clone, Copy)]
struct ColdCall {
    id: hecs::Entity,
    name: &'static str,
    next: Instant,
    until: Instant,
}

impl ColdCall {
    fn after_miss(id: hecs::Entity, name: &'static str, now: Instant, prior: Option<Self>) -> Self {
        Self {
            id,
            name,
            next: now + Duration::from_millis(200),
            // Shorter than the herd's three-second gap, even on repeated misses.
            until: prior.map_or(now + Duration::from_secs(2), |cold| cold.until),
        }
    }
}

#[derive(Default)]
pub(crate) struct CreatureSounds {
    cold: Option<ColdCall>,
    actors: HashMap<hecs::Entity, Actor>,
    generation: u64,
    last_probe: Option<Instant>,
    next_call: Option<Instant>,
    mirrored: bool,
    #[cfg(test)]
    pub(crate) heard: Vec<&'static str>,
}

impl CreatureSounds {
    #[cfg(test)]
    pub(crate) fn test_arm(&mut self, calls: bool) {
        let now = Instant::now();
        self.last_probe = Some(now - Duration::from_millis(90));
        if calls {
            self.next_call = None;
            for actor in self.actors.values_mut() {
                actor.next_call = now;
            }
        }
    }

    fn due(&mut self, now: Instant, mirrored: bool) -> bool {
        if self.mirrored != mirrored
            || self
                .last_probe
                .is_some_and(|t| now.duration_since(t) > Duration::from_secs(1))
        {
            self.actors.clear();
            self.next_call = None;
            self.cold = None;
        }
        self.mirrored = mirrored;
        if self
            .last_probe
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(85))
        {
            return false;
        }
        self.last_probe = Some(now);
        self.generation = self.generation.wrapping_add(1);
        true
    }
}

impl GameState {
    pub(crate) fn present_creature_sounds(&mut self, now: Instant) {
        let mirrored = self.joined();
        let sounds = &mut self.creature_sounds;
        if !sounds.due(now, mirrored) {
            return;
        }
        let call_open = sounds.next_call.is_none_or(|t| now >= t);
        // Only a matching live body can retain this slot on each observation.
        let cold = sounds.cold.take().filter(|c| now < c.until);
        let mut call = None;
        let mut call_source = None;
        let mut movement = None;
        let ecs = if mirrored {
            self.remote_mobs.ecs()
        } else {
            &self.ecs
        };

        for (id, (pos, kind, health, ground, baby)) in ecs
            .query::<(
                &Position,
                &MobKind,
                Option<&crate::combat::Health>,
                Option<&OnGround>,
                Option<&crate::breeding::Baby>,
            )>()
            .iter()
        {
            if health.is_some_and(|hp| hp.is_dead()) || !pos.0.is_finite() {
                continue;
            }
            let distance = self
                .players
                .iter()
                .map(|seat| pos.0.distance(seat.player.eye_pos()))
                .fold(f32::INFINITY, f32::min);
            let profile = Voice::for_species(kind.0);
            let max_range = if matches!(
                profile.gait,
                Gait::Swim | Gait::Scuttle | Gait::Hop | Gait::Buzz
            ) {
                10.0
            } else {
                16.0
            };
            if distance >= max_range {
                continue;
            }
            let block_pos = (pos.0 - Vec3::Y * 0.015).floor().as_ivec3();
            let foot = pos.0.floor().as_ivec3();
            let wet = self.world.is_water(foot.x, foot.y, foot.z);
            let floor = if wet {
                Surface::Water
            } else {
                surface(self.world.get_block(block_pos.x, block_pos.y, block_pos.z))
            };
            let perched =
                profile.gait == Gait::Wing && !mirrored && crate::companion::is_perched(ecs, id);
            // Mirrored mobs do not carry OnGround. The mirror's visual position
            // against the loaded cell below supplies the contact evidence.
            let grounded = ground.map_or_else(
                || {
                    self.world
                        .is_solid(block_pos.x, block_pos.y, block_pos.z, &self.registry)
                },
                |contact| contact.0,
            );
            let three_d = matches!(
                profile.gait,
                Gait::Wing | Gait::Buzz | Gait::Swim | Gait::Balloon
            ) || wet;
            let allowed = match profile.gait {
                Gait::Swim => wet,
                Gait::Wing => !perched,
                Gait::Hop => grounded,
                _ => three_d || grounded,
            };

            let (move_cue, spacing) = profile.movement(kind.0, floor);
            let actor = sounds.actors.entry(id).or_insert_with(|| {
                Actor::first(
                    pos.0,
                    id.to_bits().get().wrapping_mul(2179),
                    now,
                    sounds.generation,
                )
            });
            actor.generation = sounds.generation;
            let displacement = pos.0.distance(actor.pos);
            let moving = (0.025..=4.0).contains(&displacement);
            let pitch = if baby.is_some() { 1.17 } else { 1.0 };
            // Aquatic, rabbit, crab and blimp sounds follow actual motion;
            // there is no fabricated idle vocalisation.
            let needs_motion = profile.gait == Gait::Buzz
                || matches!(
                    kind.0,
                    MobType::Villager
                        | MobType::Peddler
                        | MobType::Brigand
                        | MobType::Marauder
                        | MobType::Berserker
                        | MobType::Knight
                );
            let eligible = profile.quiet > 0 && (!needs_motion || moving);
            let retry = cold.filter(|c| {
                eligible && c.id == id && c.name == profile.call.name && displacement <= 4.0
            });
            if let Some(c) = retry
                && now < c.next
            {
                sounds.cold = Some(c);
            }
            if (eligible && call_open && now >= actor.next_call)
                || retry.is_some_and(|c| now >= c.next)
            {
                let variation = actor.vary();
                let mut cue = profile.call.scaled(
                    if profile.gait == Gait::Buzz {
                        0.38
                    } else {
                        0.52
                    },
                    variation * pitch,
                );
                // Keep little creatures close-field even at the nearest seat.
                if max_range < 16.0 {
                    cue.gain *= 0.65;
                }
                if prefer(
                    Audible {
                        pos: pos.0,
                        cue,
                        distance,
                    },
                    &mut call,
                ) {
                    call_source = Some((id, profile.quiet, retry));
                }
            }
            let landed =
                std::mem::replace(&mut actor.airborne, !grounded) && grounded && displacement < 4.0;
            let stride = actor.travelled(pos.0, allowed, three_d, spacing);
            if (stride || (profile.gait == Gait::Hop && landed))
                && distance < 9.0
                && profile.gait != Gait::Buzz
            {
                let mut cue = move_cue;
                cue.rate *= actor.vary() * pitch;
                // Horse-family and the Nostrich use driven body travel while
                // ridden too. A body and its rider never make two strides.
                prefer(
                    Audible {
                        pos: pos.0,
                        cue,
                        distance,
                    },
                    &mut movement,
                );
            }
        }
        sounds
            .actors
            .retain(|_, a| a.generation == sounds.generation);
        // One call or one movement per sample. Strides are never retried:
        // the next real stride will use the newly loaded recording.
        let Some(event) = call.or(movement) else {
            return;
        };
        let first = !matches!(call_source, Some((_, _, Some(_))));
        #[cfg(test)]
        if first {
            self.creature_sounds.heard.push(event.cue.name);
        }
        let status = self.present_nearby_cue(event.pos, event.cue, first);
        if let Some((id, quiet, retry)) = call_source {
            let sounds = &mut self.creature_sounds;
            if status == CueStatus::Cold {
                sounds.cold = Some(ColdCall::after_miss(id, event.cue.name, now, retry));
                if !first {
                    return;
                }
            }
            // Protect caption spacing on the initial miss and start the full
            // quiet interval afresh when the recording actually plays.
            if let Some(actor) = sounds.actors.get_mut(&id) {
                actor.next_call = now + Duration::from_secs(quiet + (actor.seed >> 32) % 9);
            }
            sounds.next_call = Some(now + Duration::from_secs(3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_species_has_a_unique_primary_and_both_pack_tiers() {
        let mut names = std::collections::HashSet::new();
        for &(_, kind) in MobType::NAMES {
            let profile = Voice::for_species(kind);
            assert!(names.insert(profile.call.name), "{kind:?}");
            #[cfg(not(target_arch = "wasm32"))]
            for ultra in [false, true] {
                assert!(crate::audio::test_has_recording(profile.call.name, ultra));
                assert!(crate::audio::test_has_recording(
                    profile.movement(kind, Surface::Grass).0.name,
                    ultra
                ));
            }
        }
    }

    #[test]
    fn stationary_blocked_teleported_and_airborne_ground_gaits_stay_quiet() {
        let start = Instant::now();
        let mut actor = Actor::first(Vec3::ZERO, 7, start, 1);
        assert!(!actor.travelled(Vec3::ZERO, true, false, 1.0));
        assert!(!actor.travelled(Vec3::X * 8.0, true, false, 1.0));
        assert!(!actor.travelled(Vec3::X * 9.0, false, false, 1.0));
        assert!(!actor.travelled(Vec3::X * 9.5, true, false, 1.0));
        assert!(actor.travelled(Vec3::X * 10.05, true, false, 1.0));
        assert!(!actor.travelled(Vec3::X * 10.05 + Vec3::Y, true, false, 1.0));
        assert!(actor.travelled(Vec3::X * 10.05 + Vec3::Y * 2.0, true, true, 1.0));
    }
}
