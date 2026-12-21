//! Exercise the real per-frame soundscape with live ECS bodies. The wall-clock
//! cadence is armed by the presentation-only test seam, keeping the test quick.
use super::*;
use crate::entity::{OnGround, Position};
use crate::mob::MobType;
use glam::Vec3;

fn silent_caption_listener(hg: &mut HeadlessGame) {
    let state = &mut hg.state;
    state.audio = crate::audio::AudioEngine::new_silent();
    state.graphics.audio_muted = true;
    state.graphics.audio_quality = 0;
    state.graphics.sound_captions = true;
    state.audio.configure(&state.graphics);
    state.weather_rain_until = 0;
    state.weather_storm_until = 0;
    state.weather_clear_until = state.tick_counter + 600;
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_creature_audio_every_live_species_and_quiet_mount() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-creature-coverage");
    silent_caption_listener(&mut hg);
    let start = hg.state.players[0].player.pos + Vec3::X;
    let stop = start + Vec3::X * 3.4;
    for &(names, kind) in MobType::NAMES {
        hg.state.ecs.clear();
        hg.state.creature_sounds = Default::default();
        hg.state.sound_captions.clear();

        let body = crate::entity::spawn_mob(&mut hg.state.ecs, kind, start);
        if let Ok(mut g) = hg.state.ecs.get::<&mut OnGround>(body) {
            g.0 = true;
        }
        // Aquatic species can make their movement sound only in water.
        if matches!(
            kind,
            MobType::Fish | MobType::Shark | MobType::Squid | MobType::GlowSquid
        ) {
            for at in [start, stop] {
                let p = at.floor().as_ivec3();
                hg.state.world.set_block(p.x, p.y, p.z, crate::block::WATER);
            }
        } else {
            for at in [start, stop] {
                let p = at.floor().as_ivec3();
                hg.state.world.set_block(p.x, p.y, p.z, crate::block::AIR);
            }
        }
        // Entering audible range does not itself emit a call or footsteps.
        hg.state.update_soundscape();
        assert!(
            hg.state.creature_sounds.heard.is_empty(),
            "{kind:?} appeared noisily"
        );
        hg.state.ecs.get::<&mut Position>(body).unwrap().0 = stop;
        hg.state.creature_sounds.test_arm(true);
        hg.state.update_soundscape();

        let expected = if matches!(
            kind,
            MobType::Cow
                | MobType::Chicken
                | MobType::Pig
                | MobType::Sheep
                | MobType::Cat
                | MobType::Wolf
        ) {
            names[0].to_owned()
        } else {
            format!("creature_{}", names[0])
        };
        assert_eq!(
            hg.state.creature_sounds.heard,
            [expected.as_str()],
            "{kind:?}"
        );
        let line =
            hg.state
                .sound_captions
                .line(0, web_time::Instant::now(), hg.state.rain_effect());
        assert!(line.is_some(), "muted {kind:?} has no caption");

        // Another observation at the same position does not create a
        // repeating call or hoofbeat.
        hg.state.creature_sounds.test_arm(false);
        hg.state.update_soundscape();
        assert_eq!(
            hg.state.creature_sounds.heard.len(),
            1,
            "stationary {kind:?} repeated"
        );
    }

    // A real ridden horse's moving body owns the hoof beat. No hoof beat is
    // emitted from a stationary body simply because its player is seated.
    hg.state.ecs.clear();
    hg.state.creature_sounds = Default::default();
    let horse = crate::entity::spawn_mob(&mut hg.state.ecs, MobType::Horse, start);
    hg.state.ecs.get::<&mut OnGround>(horse).unwrap().0 = true;
    crate::riding::mount(&mut hg.state.ecs, horse, &mut hg.state.players[0].ride);
    hg.state.players[0].riding = Some(horse);
    hg.state.update_soundscape();
    hg.state.creature_sounds.test_arm(false);
    hg.state.update_soundscape();
    assert!(hg.state.creature_sounds.heard.is_empty());
    hg.state.ecs.get::<&mut Position>(horse).unwrap().0 = stop;
    hg.state.creature_sounds.test_arm(false);
    hg.state.update_soundscape();
    assert_eq!(hg.state.creature_sounds.heard, ["creature_hoof"]);

    // Re-entering from a pause clears old position and cadence.
    hg.state.mode = GameMode::Paused {
        confirm_quit: false,
        confirm_creative: false,
    };
    hg.state.update_soundscape();
    assert!(hg.state.creature_sounds.heard.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_joined_creature_audio_reads_only_authoritative_mirror() {
    use crate::protocol::{EntityKind, EntitySpawn, WireItem};
    isolate_saves();
    let (mut hg, _server, _slot) = joined_window_client("creature-joined");
    silent_caption_listener(&mut hg);
    assert!(hg.state.joined());
    let start = hg.state.players[0].player.pos + Vec3::X;
    hg.state.remote_mobs.clear();
    hg.state.ecs.clear();
    hg.state.creature_sounds = Default::default();

    // An intentionally stale private creature is not audible on the joiner.
    crate::entity::spawn_mob(&mut hg.state.ecs, MobType::Cow, start);
    hg.state.remote_mobs.apply(
        &[EntitySpawn {
            id: 170,
            kind: EntityKind::Goat,
            x: start.x,
            y: start.y,
            z: start.z,
            yaw: 0.0,
            health: 10,
            item_kind: 0,
            item_id: 0,
            item_count: 0,
            full_item: WireItem::None,
        }],
        &[],
        &[],
    );
    hg.state.update_soundscape();
    hg.state.creature_sounds.test_arm(true);
    hg.state.update_soundscape();
    assert_eq!(hg.state.creature_sounds.heard, ["creature_goat"]);

    hg.state.remote_mobs.apply(&[], &[], &[170]);
    hg.state.creature_sounds.test_arm(true);
    hg.state.update_soundscape();
    assert_eq!(hg.state.creature_sounds.heard, ["creature_goat"]);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_creature_audio_cold_call_uses_live_body() {
    use web_time::{Duration, Instant};

    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-creature-cold");
    silent_caption_listener(&mut hg);
    let state = &mut hg.state;
    state.graphics.audio_muted = false;
    state.graphics.audio_quality = 1;
    state.graphics.master_volume = 1.;
    state.graphics.ambience_volume = 1.;
    let eye = state.players[0].player.eye_pos();
    let right = state.players[0].camera.right();
    let start = eye - right * 0.6;

    // Vary the world between a cold request and the controlled decoder's
    // completion. Only a still-eligible caller may produce any PCM.
    for change in ["cross", "leave", "despawn", "die", "stop", "expire"] {
        state.ecs.clear();
        state.creature_sounds = Default::default();
        state.sound_captions.clear();
        state.audio = crate::audio::AudioEngine::new_silent();
        state.audio.configure(&state.graphics);
        state.audio.test_cold_output();
        let (kind, name, words) = if change == "stop" {
            (MobType::Bee, "creature_bee", "Bee buzzes")
        } else {
            (MobType::Cow, "cow", "Cow lows")
        };
        let body = crate::entity::spawn_mob(&mut state.ecs, kind, start);
        state.present_creature_sounds(Instant::now());
        if change == "stop" {
            state.ecs.get::<&mut Position>(body).unwrap().0 += Vec3::Y * 0.1;
        }
        state.creature_sounds.test_arm(true);
        let now = Instant::now();
        state.present_creature_sounds(now);
        assert_eq!(
            state.sound_captions.line(0, now, state.rain_effect()),
            Some(words)
        );
        assert!(state.audio.test_take_shots().is_empty());
        state.sound_captions.clear();
        match change {
            "cross" => state.ecs.get::<&mut Position>(body).unwrap().0 = eye + right * 0.6,
            "leave" => state.ecs.get::<&mut Position>(body).unwrap().0 += right * 20.,
            "despawn" => state.ecs.despawn(body).unwrap(),
            "die" => {
                state
                    .ecs
                    .get::<&mut crate::combat::Health>(body)
                    .unwrap()
                    .current = 0.
            }
            "stop" => {}
            "expire" => {
                for ms in [700, 1400] {
                    state.present_creature_sounds(now + Duration::from_millis(ms));
                }
            }
            _ => unreachable!(),
        }
        state.audio.test_decode_next(name);
        let offset = if change == "expire" { 2000 } else { 0 };
        state.present_creature_sounds(now + Duration::from_millis(offset + 100));
        assert!(state.audio.test_take_shots().is_empty(), "{change}");
        state.present_creature_sounds(now + Duration::from_millis(offset + 220));
        let shots = state.audio.test_take_shots();
        assert_eq!(shots.len(), usize::from(change == "cross"), "{change}");
        if let Some(samples) = shots.first() {
            let energy = |channel| {
                samples
                    .iter()
                    .skip(channel)
                    .step_by(2)
                    .map(|s| s * s)
                    .sum::<f32>()
            };
            assert!(
                energy(1) > energy(0) && energy(0) > 0.,
                "must pan to the new position"
            );
        }
        state.present_creature_sounds(now + Duration::from_millis(offset + 450));
        assert!(state.audio.test_take_shots().is_empty(), "{change}");
        assert_eq!(state.creature_sounds.heard, [name], "{change}");
        assert!(
            state
                .sound_captions
                .line(0, Instant::now(), state.rain_effect())
                .is_none(),
            "{change}"
        );
    }
}
