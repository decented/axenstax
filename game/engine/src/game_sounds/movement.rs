//! The live physics step supplies the stride, so prediction replays, teleports,
//! rendering rate and walking into a wall cannot generate extra footfalls.
use super::{Cue, GameState, Sound, Surface, seat_mix, surface};
use crate::{physics::Player, player_intent::PlayerIntent};
use glam::Vec3;

#[derive(Default)]
pub(crate) struct SeatSounds {
    stride: f32,
    climb: f32,
    reel: f32,
    seated: Option<bool>,
    page: Option<usize>,
    sighting: bool,
    pub(crate) armour_broke: bool,
    cart: Option<(u64, Vec3, f32)>,
    pending: Option<Contact>,
    last_health: Option<f32>,
    chest: bool,
    last_ground: Option<Surface>,
    swinging: bool,
}

pub(crate) struct Motion {
    pos: Vec3,
    vy: f32,
    ground: bool,
    wet: bool,
    flying: bool,
    rope: Option<crate::grapple::Rope>,
}

impl Motion {
    pub(crate) fn before(p: &Player) -> Self {
        Self {
            pos: p.pos,
            vy: p.velocity.y,
            ground: p.on_ground,
            wet: p.in_water,
            flying: p.flying,
            rope: p.rope,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Contact {
    Jump,
    Rung,
    Reel,
    Release,
    TakeOff,
    Splash(f32),
    Landing(f32),
    Stride { running: bool, quiet: bool },
}

impl SeatSounds {
    pub(crate) fn rail_joint(&mut self, ride: Option<(u64, Vec3)>) -> bool {
        let last = self.cart.take();
        let Some((id, pos)) = ride else { return false };
        let mut travel = 0.;
        if let Some((prev, at, remainder)) = last
            && id == prev
        {
            let d = pos.distance(at);
            if d < 4. {
                travel = d + remainder;
            }
        }
        self.cart = Some((id, pos, travel % 2.25));
        travel >= 2.25
    }
    pub(crate) fn swing_started(&mut self, held: bool) -> bool {
        !std::mem::replace(&mut self.swinging, held) && held
    }

    pub(crate) fn traverse(
        &mut self,
        from: Motion,
        p: &Player,
        input: &PlayerIntent,
        world: &crate::world::World,
    ) {
        let dy = (p.pos.y - from.pos.y).abs();
        let feet = p.pos.floor().as_ivec3();
        let rope = from.rope;
        let lift = p.flying && !from.flying;
        self.moved(from, p, input);
        if lift {
            self.pending = Some(Contact::TakeOff);
        }
        if !p.flying && dy > 0. && dy < 0.5 && world.is_climbable(feet.x, feet.y, feet.z) {
            self.climb += dy;
            if self.climb >= 0.85 {
                self.climb %= 0.85;
                self.pending = Some(Contact::Rung);
            }
        } else {
            self.climb = 0.;
        }
        if let (Some(a), Some(b)) = (rope, p.rope)
            && a.cell == b.cell
        {
            self.reel += (a.length - b.length).abs();
            if self.reel >= 1.5 && self.pending.is_none() {
                self.reel %= 1.5;
                self.pending = Some(Contact::Reel);
            }
        } else {
            self.reel = 0.;
            if rope.is_some() && p.rope.is_none() && self.pending.is_none() {
                self.pending = Some(Contact::Release);
            }
        }
    }

    pub(crate) fn moved(&mut self, from: Motion, p: &Player, input: &PlayerIntent) {
        let travel = p.pos - from.pos;
        let distance = if p.in_water {
            travel.length()
        } else {
            travel.x.hypot(travel.z)
        };
        if p.flying || from.flying || !travel.is_finite() || distance > 2.0 {
            self.stride = 0.0;
            self.pending = None;
            self.last_ground = None;
        } else if p.in_water && !from.wet {
            self.pending = Some(Contact::Splash((0.45 - from.vy).clamp(0.4, 1.0)));
            self.stride = 0.0;
            self.last_ground = None;
        } else if !p.in_water && !p.on_ground {
            if from.ground && input.jump_held && p.velocity.y > 0.3 {
                self.pending = Some(Contact::Jump);
            }
            self.stride = 0.0;
        } else if !p.in_water && !from.wet && !from.ground && from.vy < -0.14 {
            self.pending = Some(Contact::Landing((0.68 - from.vy * 0.45).min(1.0)));
            self.stride = 0.0;
        } else if (input.move_forward.abs() + input.move_right.abs() > 0.01
            || (p.in_water && (input.jump_held || input.sneak)))
            && distance > 0.005
        {
            let quiet = !p.in_water && (input.sneak || input.sighting || input.guarding);
            let running = !quiet && input.sprint;
            let spacing = if p.in_water {
                1.35
            } else if quiet {
                0.86
            } else {
                1.68
            };
            // Settle onto the first foot quickly, then alternate at full spacing.
            if self.stride == 0.0 && self.last_ground.is_none() {
                self.stride = spacing * 0.72;
            }
            self.stride += distance;
            if self.stride >= spacing {
                self.stride %= spacing;
                if self.pending.is_none() {
                    self.pending = Some(Contact::Stride { running, quiet });
                }
            }
        } else {
            self.stride = 0.0;
            self.last_ground = None;
        }
    }
}

fn ground(world: &crate::world::World, p: &Player) -> Surface {
    if p.in_water {
        return Surface::Water;
    }
    let pos = (p.pos - Vec3::Y * 0.015).floor().as_ivec3();
    match world.get_block(pos.x, p.pos.y.floor() as i32, pos.z) {
        crate::block::SNOW_LAYER => return Surface::Snow,
        crate::block::WATER => return Surface::Water,
        _ => {}
    }
    surface(world.get_block(pos.x, pos.y, pos.z))
}

pub(super) fn step_name(floor: Surface) -> (&'static str, &'static str) {
    match floor {
        Surface::Stone => ("stone", "Steps on stone"),
        Surface::Wood => ("wood", "Steps on wood"),
        Surface::Grass => ("grass", "Soft footsteps"),
        Surface::Gravel => ("gravel", "Crunching steps"),
        Surface::Water => ("water", "Water swishes"),
        Surface::Snow => ("snow", "Muffled steps"),
    }
}

impl GameState {
    /// Drain at most one contact per human per frame, even after a stall.
    pub(crate) fn present_seat_sounds(&mut self) {
        for i in 0..self.players.len() {
            let slot = &mut self.players[i];
            let chest = slot.open_chest.is_some()
                || slot.open_pack.is_some()
                || slot.open_furnace.is_some()
                || slot.open_dispenser.is_some();
            let changed = std::mem::replace(&mut slot.sounds.chest, chest) != chest;
            let page = slot.open_book.as_ref().map(|b| b.page);
            let turned = std::mem::replace(&mut slot.sounds.page, page)
                .zip(page)
                .is_some_and(|(a, b)| a != b);
            let sight = slot.sighting;
            let raised = !std::mem::replace(&mut slot.sounds.sighting, sight) && sight;
            let broke = std::mem::take(&mut slot.sounds.armour_broke);
            let hp = slot.combat.health;
            let hurt = slot
                .sounds
                .last_health
                .replace(hp)
                .is_some_and(|old| hp < old);
            let dead = slot.combat.dead;
            let seated = slot.seated();
            let boarded = slot
                .sounds
                .seated
                .replace(seated)
                .is_some_and(|old| old != seated);
            let step = slot
                .sounds
                .pending
                .take()
                .filter(|_| !slot.seated() && !dead);
            if turned {
                self.seat_cue(
                    i,
                    Cue::new("leaf", Sound::Footstep, "Page turns").scaled(0.29, 1.14),
                );
            }
            if raised {
                self.seat_cue(
                    i,
                    Cue::new("lever", Sound::Place, "Spyglass opens").scaled(0.23, 1.27),
                );
            }
            if boarded && !dead {
                self.seat_cue(
                    i,
                    if seated {
                        Cue::new("open", Sound::Place, "Climb aboard").scaled(0.35, 0.77)
                    } else {
                        Cue::new("close", Sound::Footstep, "Step down").scaled(0.32, 0.87)
                    },
                );
            }
            if changed && !dead {
                self.seat_cue(i, if chest { Cue::OPEN } else { Cue::CLOSE });
            }
            if broke && !dead {
                self.seat_cue(
                    i,
                    Cue::new("split", Sound::Break, "Armour breaks").scaled(0.85, 0.81),
                );
            } else if hurt && !dead {
                self.seat_cue(i, Cue::HURT);
            }
            match step {
                Some(Contact::Rung) => self.seat_cue(
                    i,
                    Cue::new("wood2", Sound::Footstep, "Ladder creaks").scaled(0.33, 0.85),
                ),
                Some(Contact::Reel) => self.seat_cue(
                    i,
                    Cue::new("rail", Sound::Place, "Rope reels").scaled(0.24, 1.37),
                ),
                Some(Contact::Release) => self.seat_cue(
                    i,
                    Cue::new("swing", Sound::Footstep, "Rope releases").scaled(0.25, 1.25),
                ),
                Some(Contact::TakeOff) => self.seat_cue(
                    i,
                    Cue::new("swing", Sound::Footstep, "Lift off").scaled(0.31, 0.67),
                ),
                Some(Contact::Jump) => self.seat_cue(
                    i,
                    Cue::new("jump", Sound::Footstep, "Jump").scaled(0.48, 1.0),
                ),
                Some(Contact::Splash(gain)) => self.seat_cue(i, Cue::SPLASH.scaled(gain, 1.0)),
                Some(Contact::Landing(gain)) => self.play_contact(i, gain, true, true),
                Some(Contact::Stride { running, quiet }) => {
                    let gain = if quiet {
                        0.26
                    } else if running {
                        0.8
                    } else {
                        0.65
                    };
                    self.play_contact(i, gain, running, false);
                }
                None => {}
            }
        }
    }

    fn play_contact(&mut self, seat: usize, gain: f32, running: bool, landing: bool) {
        let (level, pan) = seat_mix(seat, self.players.len());
        let slot = &mut self.players[seat];
        let floor = ground(&self.world, &slot.player);
        // Water is sampled before integration. On the crossing tick the
        // next step's splash owns the contact, even on a shallow bank.
        if floor == Surface::Water && !slot.player.in_water {
            return;
        }
        let changed = slot.sounds.last_ground.replace(floor) != Some(floor);
        let (name, words) = step_name(floor);
        self.audio.step(name, gain * level, pan, running);
        if self.graphics.sound_captions && (changed || landing) {
            self.sound_captions.event(
                seat,
                if landing { "Landing" } else { words },
                false,
                web_time::Instant::now(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ladder_distance_drives_rungs_and_holding_still_is_quiet() {
        let mut world = crate::world::World::new();
        world.set_block(0, 64, 0, crate::block::LADDER);
        let mut p = Player::new(Vec3::new(0.5, 64., 0.5));
        let mut sounds = SeatSounds::default();
        let input = PlayerIntent::default();
        for _ in 0..9 {
            let start = Motion::before(&p);
            p.pos.y += 0.1;
            sounds.traverse(start, &p, &input, &world);
        }
        assert_eq!(sounds.pending.take(), Some(Contact::Rung));
        sounds.traverse(Motion::before(&p), &p, &input, &world);
        assert!(sounds.pending.is_none());
    }

    #[test]
    fn distance_sets_the_beat_and_blocked_motion_stays_silent() {
        let count = |distance, sprint| {
            let mut state = SeatSounds::default();
            let mut player = Player::new(Vec3::ZERO);
            player.on_ground = true;
            let intent = PlayerIntent {
                move_forward: 1.0,
                sprint,
                ..Default::default()
            };
            let mut heard = 0;
            for _ in 0..80 {
                let from = Motion::before(&player);
                player.pos.z += distance;
                state.moved(from, &player, &intent);
                if state.pending.take().is_some() {
                    state.last_ground = Some(Surface::Wood);
                    heard += 1;
                }
            }
            heard
        };
        assert_eq!(count(0.0_f32, false), 0);
        assert_eq!(count(0.215, false), 10);
        assert_eq!(count(0.28, true), 14);
    }

    #[test]
    fn a_runner_and_a_walker_never_compete_for_the_same_stride() {
        use crate::player_slot::PlayerSlot;
        let mut seats = [
            PlayerSlot::new(0, Vec3::ZERO, 1.0),
            PlayerSlot::new(1, Vec3::ZERO, 1.0),
        ];
        let move_seat = |slot: &mut PlayerSlot, sprint, sighting| {
            let input = PlayerIntent {
                move_forward: 1.0,
                sprint,
                sighting,
                ..Default::default()
            };
            let before = Motion::before(&slot.player);
            slot.player.pos.x += if sprint { 0.28 } else { 0.215 };
            slot.sounds.moved(before, &slot.player, &input);
            slot.sounds.pending.take()
        };
        for slot in &mut seats {
            slot.player.on_ground = true;
        }
        assert_eq!(move_seat(&mut seats[0], false, false), None);
        assert_eq!(move_seat(&mut seats[0], false, false), None);
        assert_eq!(move_seat(&mut seats[1], true, false), None);
        assert_eq!(
            move_seat(&mut seats[0], false, false),
            Some(Contact::Stride {
                running: false,
                quiet: false
            })
        );
        assert_eq!(
            move_seat(&mut seats[1], true, false),
            Some(Contact::Stride {
                running: true,
                quiet: false
            })
        );
        seats[0].player.on_ground = false;
        for _ in 0..8 {
            assert_eq!(move_seat(&mut seats[0], false, false), None);
        }
        assert!((0..4).any(|_| move_seat(&mut seats[1], true, true)
            == Some(Contact::Stride {
                running: false,
                quiet: true
            })));
    }

    #[test]
    fn a_partial_block_snow_cover_and_a_shallow_bank_have_their_own_contact() {
        use crate::block;
        let mut world = crate::world::World::new();
        let mut player = Player::new(Vec3::new(-0.5, 64.5, 0.5));
        world.set_block(-1, 64, 0, block::STONE_SLAB);
        assert_eq!(ground(&world, &player), Surface::Stone);
        player.pos.y = 65.0;
        world.set_block(-1, 64, 0, block::SPRUCE_PLANKS);
        assert_eq!(ground(&world, &player), Surface::Wood);
        world.set_block(-1, 65, 0, block::SNOW_LAYER);
        assert_eq!(ground(&world, &player), Surface::Snow);
        world.set_block(-1, 65, 0, block::WATER);
        assert_eq!(ground(&world, &player), Surface::Water);
    }

    #[test]
    fn jumping_landing_and_entering_water_take_the_place_of_a_step() {
        let mut state = SeatSounds::default();
        let mut player = Player::new(Vec3::ZERO);
        player.on_ground = true;
        let input = PlayerIntent {
            jump_held: true,
            ..Default::default()
        };
        let before = Motion::before(&player);
        player.on_ground = false;
        player.velocity.y = 0.42;
        state.moved(before, &player, &input);
        assert_eq!(state.pending.take(), Some(Contact::Jump));
        player.velocity.y = -0.4;
        let before = Motion::before(&player);
        player.on_ground = true;
        state.moved(before, &player, &input);
        assert!(matches!(state.pending.take(), Some(Contact::Landing(_))));
        let before = Motion::before(&player);
        player.in_water = true;
        state.moved(before, &player, &input);
        assert!(matches!(state.pending.take(), Some(Contact::Splash(_))));
        state.moved(Motion::before(&player), &player, &input);
        assert!(state.pending.is_none());
        player.flying = true;
        let before = Motion::before(&player);
        player.pos.x += 1.0;
        state.moved(before, &player, &input);
        assert!(state.pending.is_none());
    }
}
