//! Remote movement is presentation derived from accepted avatar poses.
//! Do not turn a roster update, position correction or held flag into a beat.
use super::{Cue, GameState, Sound, Vec3, movement::step_name, surface};
use crate::protocol::player_flags as flags;
use std::collections::{HashMap, HashSet};

pub(crate) type PeerSounds = HashMap<u32, Stride>;

#[derive(Default)]
pub(crate) struct Stride {
    last: Option<Vec3>,
    distance: f32,
    swinging: bool,
}

impl Stride {
    fn observe(&mut self, at: Vec3, walk: bool, flags: u8) -> (bool, bool) {
        let swinging = flags & flags::SWINGING != 0;
        let swing = swinging && !self.swinging;
        self.swinging = swinging;
        let Some(prev) = self.last.replace(at) else {
            return (false, false);
        };
        let d = at - prev;
        if !walk
            || flags & (flags::ON_GROUND | flags::SEATED) != flags::ON_GROUND
            || d.length_squared() > 4.
            || !d.is_finite()
        {
            self.distance = 0.;
            return (false, swing);
        }
        self.distance += d.x.hypot(d.z);
        let spacing = if flags & flags::CROUCHING != 0 {
            0.9
        } else {
            1.7
        };
        let foot = self.distance >= spacing;
        self.distance %= spacing;
        (foot, swing)
    }
}

impl GameState {
    pub(crate) fn present_peer_sounds(&mut self, present: &HashSet<u32>) {
        self.peer_sounds.retain(|id, _| present.contains(id));
        // One nearest action per snapshot keeps a crowd from drowning out the player.
        let mut nearest = None;
        let mut range = 12.0_f32.powi(2);
        for p in &self.remote_players {
            let at = Vec3::new(p.x, p.y, p.z);
            let (step, swing) = self.peer_sounds.entry(p.player_index).or_default().observe(
                at,
                p.anim_state == 1,
                p.flags,
            );
            // A bare hand carries no audible air swing. Real hits have their own cues.
            let swing = swing && p.held_kind != crate::protocol::item_kind::EMPTY;
            if !step && !swing {
                continue;
            }
            for seat in &self.players {
                let d = seat.player.eye_pos().distance_squared(at);
                if d < range {
                    nearest = Some((at, swing, p.flags & flags::CROUCHING != 0));
                    range = d;
                }
            }
        }
        let Some((pos, swing, quiet)) = nearest else {
            return;
        };
        if swing {
            self.nearby_cue(
                pos,
                Cue::new("swing", Sound::Footstep, "Nearby swing").scaled(0.31, 0.95),
            );
        } else {
            let b = (pos - Vec3::Y * 0.015).floor().as_ivec3();
            let id = self.world.get_block(b.x, b.y, b.z);
            if id == crate::block::AIR {
                return;
            }
            let (name, _) = step_name(surface(id));
            self.nearby_step(pos, name, if quiet { 0.18 } else { 0.48 });
        }
    }

    fn nearby_step(&mut self, pos: Vec3, name: &'static str, level: f32) {
        let mut closest = (0., 0.);
        for i in 0..self.players.len() {
            let s = &self.players[i];
            if let Some((gain, pan)) =
                super::spatial(pos - s.player.eye_pos(), s.camera.right(), 12.)
                && gain > 0.03
            {
                if gain > closest.0 {
                    closest = (gain, pan);
                }
                if self.graphics.sound_captions {
                    self.sound_captions.event(
                        i,
                        "Nearby footsteps",
                        false,
                        web_time::Instant::now(),
                    );
                }
            }
        }
        if closest.0 > 0. {
            self.audio.step(name, level * closest.0, closest.1, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_poses_mounts_and_corrections_make_no_steps() {
        let mut s = Stride::default();
        let g = flags::ON_GROUND;
        assert_eq!(s.observe(Vec3::ZERO, true, g), (false, false));
        assert_eq!(s.observe(Vec3::X, true, g | flags::SWINGING), (false, true));
        assert_eq!(
            s.observe(Vec3::X, true, g | flags::SWINGING),
            (false, false)
        );
        assert_eq!(s.observe(Vec3::X * 2., true, g), (true, false));
        for x in 3..9 {
            assert!(!s.observe(Vec3::X * x as f32, true, g | flags::SEATED).0);
        }
        assert!(!s.observe(Vec3::X * 20., true, g).0);
    }
}
