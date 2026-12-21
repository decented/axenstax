//! Local policy and presentation consumers for the shared machine facts.
use crate::{
    GameState,
    game_sounds::{Cue, actions},
    sim_lend::SimSystem,
    sim_machines::{BeatSound, LocalMachineState, MachineBatch, MachineFact, MachineRules},
};
use web_time::{Duration, Instant};

impl GameState {
    pub(crate) fn tick_machines(&mut self) {
        if self.joined() {
            return;
        }
        // Tier 2 S8: tell the authority (which borrows this world when it lends
        // it) whether a Trial is running, so blight stays out of it.
        // The Blight's fresh arena is the one trial that asks for it (`place_trial::turn`).
        self.world.trial_running = (self.scenario.is_some()
            || self.pending_scenario_launch.is_some()
            || self.active_trial.is_some())
            && !self.trial_lets_blight_run();
        let lent = self.sim_lent();
        if !lent {
            self.sim_runs(SimSystem::Machines);
        }
        let mut locals = LocalMachineState::default();
        for (slot, player) in self.players.iter().take(4).enumerate() {
            if !player.is_dead() {
                locals.positions[slot] = Some(player.player.pos);
            }
            locals.chests[slot] = player.open_chest;
        }
        let rules = MachineRules {
            raining: self.tick_counter < self.weather_rain_until,
            seed: self.biome_gen.seed,
            can_detonate: crate::explosion::detonation_permitted(
                self.explosives_enabled,
                self.play_mode.can_edit_world(),
            ),
            mode: self.play_mode,
        };
        let mut ctx = crate::block_machines::MachineCtx {
            world: &mut self.world,
            ecs: &mut self.ecs,
            water: &mut self.water,
            lava: &mut self.lava,
            fire: &mut self.fire,
            registry: &self.registry,
            tick: self.tick_counter,
        };
        let (changes, events) = if let Some(hs) = self.hosted_server.as_mut() {
            let changes = hs
                .server
                .run_host_machine_phase(&mut ctx, rules, &locals, lent);
            if lent {
                hs.queue_host_broadcast(changes.iter().cloned());
            }
            (changes, hs.server.sim_events.take())
        } else {
            let Some(mut batch) = MachineBatch::reserve(true) else {
                return;
            };
            let mut changes = Vec::new();
            crate::sim_machines::step(
                &mut ctx,
                rules,
                &locals,
                &mut batch,
                &mut changes,
                |_, _| {},
            );
            (changes, vec![crate::sim_mobs::SimEvent::Machines(batch)])
        };
        // Relighting reaches beyond a changed cell. Use the existing light
        // neighbourhood rebuild for settled machine changes, including smoke.
        let mut dirty = ahash::AHashSet::new();
        for change in &changes {
            // A shelf's byte (fill, looted) never shapes or lights its cell.
            if change.new_block == crate::block::COMMONS_SHELF {
                continue;
            }
            let (cx, cy, cz) = crate::world::World::block_to_chunk(change.x, change.y, change.z);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let chunk = (cx + dx, cy + dy, cz + dz);
                        if (0..=crate::world::MAX_CHUNK_Y).contains(&chunk.1) {
                            dirty.insert(chunk);
                        }
                    }
                }
            }
        }
        for chunk in dirty {
            self.mark_chunk_dirty(chunk);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !lent {
            self.pending_block_changes.extend(changes);
        }
        self.apply_sim_events(events);
    }

    pub(crate) fn tick_hopper_phase(&mut self) {
        if self.joined() {
            return;
        }
        if self.sim_lent() {
            if let Some(hs) = self.hosted_server.as_mut() {
                hs.server
                    .run_host_hopper_phase(&mut self.world, self.tick_counter);
            }
        } else if self.sim_runs(SimSystem::Hoppers) {
            crate::hopper::tick_hoppers(&mut self.world, self.tick_counter);
        }
    }

    pub(crate) fn record_hostile_strikes(&mut self) {
        for attacker in crate::combat::take_hostile_strikes(&mut self.ecs) {
            if let Some(slot) = attacker.local_slot() {
                if let Some(seat) = self.players.get_mut(slot) {
                    seat.struck_hostile_tick = Some(self.tick_counter);
                }
            } else if let Some(server) = self.hosted_server.as_mut() {
                server.server.record_joiner_hostile_strike(attacker);
            }
        }
    }

    pub(crate) fn tick_projectile_phase(&mut self) {
        let sneaking = self.shooter_sneaking();
        let lent = self.sim_lent();
        let local = !lent && self.sim_runs(SimSystem::Projectiles);
        let mut nearest = None;
        let mut range = 18.0_f32.powi(2);
        let contact = |at: glam::Vec3, block| {
            for seat in &self.players {
                let d = seat.player.eye_pos().distance_squared(at);
                if d < range {
                    range = d;
                    nearest = Some((at, block));
                }
            }
        };
        if lent {
            if let Some(hs) = self.hosted_server.as_mut() {
                hs.server.run_host_projectile_phase(
                    &mut self.world,
                    &mut self.ecs,
                    &self.registry,
                    &sneaking,
                    contact,
                );
            }
        } else if local {
            crate::entity::tick_projectiles_observed(&mut self.ecs, &self.world, &self.registry, &sneaking, contact);
        }
        self.record_hostile_strikes();
        if let Some((pos, block)) = nearest {
            self.nearby_cue(pos, crate::game_sounds::projectile_contact(block));
        }
    }

    pub(crate) fn apply_machine_batch(&mut self, batch: MachineBatch) {
        for &fact in batch.facts() {
            match fact {
                MachineFact::FurnaceCompleted(pos) => self.machine_furnace_completed(pos),
                MachineFact::PistonUsed => {
                    self.fire_challenge(crate::scenario::ChallengeEvent::UsePiston)
                }
                MachineFact::Keg {
                    pos,
                    hits,
                    close_chests,
                    detonated,
                } => {
                    if detonated {
                        for (slot, player) in self.players.iter_mut().take(4).enumerate() {
                            if close_chests & (1 << slot) != 0 {
                                player.open_chest = None;
                            }
                        }
                        let hits: Vec<_> = hits
                            .into_iter()
                            .enumerate()
                            .filter(|(_, damage)| *damage > 0.0)
                            .collect();
                        for slot in
                            crate::explosion::apply_player_blast_damage(&mut self.players, &hits, pos)
                        {
                            self.dismount_parrots_on_owner_damage(slot);
                        }
                        self.present_machine_blast(pos);
                    }
                    // Preserve the existing expired-fuse challenge even when
                    // world policy gates the physical detonation.
                    self.fire_challenge(crate::scenario::ChallengeEvent::Detonate);
                }
            }
        }
        // Committed trial outcomes come apart from the facts, so a full batch never loses one.
        for ev in batch.trial_outcomes().events() {
            self.fire_challenge(ev);
        }
        for ejection in batch.ejections {
            let sound = match ejection.effect {
                crate::dispenser::EjectEffect::Poured { .. } => Cue::SPLASH,
                crate::dispenser::EjectEffect::Shot => Cue::BOW,
                crate::dispenser::EjectEffect::Bonemealed { cell, seed } => {
                    self.particles.poof_green(
                        glam::Vec3::new(
                            cell.0 as f32 + 0.5,
                            cell.1 as f32 + 0.5,
                            cell.2 as f32 + 0.5,
                        ),
                        4,
                        seed,
                    );
                    Cue::LEAF
                }
                crate::dispenser::EjectEffect::Ignited { .. } => actions::IGNITE,
                crate::dispenser::EjectEffect::Tossed => Cue::new("place", crate::audio::Sound::Place, "Machine ejects item").scaled(0.50, 1.18),
                crate::dispenser::EjectEffect::Refused => Cue::new("lever", crate::audio::Sound::Place, "Machine clicks").scaled(0.34, 0.83),
            };
            self.nearby_cue(ejection.spawn, sound);
            self.particles.puff(
                ejection.spawn,
                ejection.dir,
                4,
                self.tick_counter ^ ((ejection.pos.0 as u64) << 16) ^ ejection.pos.2 as u64,
            );
        }
        for (pos, beat) in batch.beat_sounds {
            use crate::audio::Sound;
            use crate::places::works::{SAWMILL_KIND, STONE_MILL_KIND, BLOOMERY_KIND, GAS_WORKS_KIND};
            let cue = match beat {
                BeatSound::Piston => Cue::new("rail", Sound::Place, "Piston moves").scaled(0.63, 0.70),
                BeatSound::Rack => Cue::new("place", Sound::Place, "Drying rack clunks").scaled(0.32, 1.23),
                BeatSound::Cooked => Cue::new("craft", Sound::Place, "Campfire food ready").scaled(0.35, 1.25),
                BeatSound::Works(SAWMILL_KIND) => Cue::new("break", Sound::Break, "Sawmill cuts").scaled(0.78, 1.35),
                BeatSound::Works(STONE_MILL_KIND) => Cue::new("split", Sound::Break, "Stone mill grinds").scaled(0.72, 0.67),
                BeatSound::Works(BLOOMERY_KIND) => Cue::new("mine", Sound::Place, "Bloomery casts metal").scaled(0.68, 1.37),
                BeatSound::Works(GAS_WORKS_KIND) => Cue::new("swing", Sound::Footstep, "Gas works vents").scaled(0.68, 0.62),
                BeatSound::Works(_) => continue,
            };
            let source = glam::Vec3::new(pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
            self.nearby_cue(source, cue);
        }
        for (x, y, z) in batch.saplings {
            self.particles.poof_green(
                glam::Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5),
                2,
                self.tick_counter ^ ((x as u64) << 20) ^ y as u64,
            );
        }
        // Tier 3 S7 (T §8) — a crew's beats: nothing at all (no ECS query) when there are none.
        if !batch.crew_visuals.is_empty() {
            let villagers = crate::feast::villagers_in(&self.ecs);
            crate::crew_visuals::present(&mut self.particles, &batch.crew_visuals, &villagers, self.tick_counter);
            for beat in batch.crew_visuals {
                let (x, y, z) = beat.cell;
                self.nearby_cue(glam::Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5),
                    Cue::new("place", crate::audio::Sound::Place, "Builders hammer").scaled(0.55, 1.13));
            }
        }
        if batch.rack_ready {
            self.toast = Some((
                "A seasoned log is ready on your drying rack.".to_string(),
                Instant::now() + Duration::from_secs(4),
            ));
        }
        if batch.building_completed {
            self.toast = Some((
                format!("\u{1F4DC} «{}» built — plaque placed", crate::display_text::plan_name(&batch.build_name)),
                Instant::now() + Duration::from_secs(4),
            ));
        }
    }

    fn present_machine_blast(&mut self, pos: crate::sim_machines::Cell) {
        let centre = glam::Vec3::new(pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
        let seed = (pos.0 as u64) << 32 ^ (pos.1 as u64) << 16 ^ pos.2 as u64;
        self.particles
            .burst_chips(centre, [0.45, 0.42, 0.40], 24, seed);
        self.particles
            .burst_chips(centre, [0.95, 0.55, 0.15], 12, seed ^ 0xFEED);
        self.particles.burst_smoke(centre, 8, seed ^ 0x51);
        self.particles.burst_embers(centre, 10, seed ^ 0xE0);
        self.nearby_cue(centre, Cue::BLAST);
    }
    fn machine_furnace_completed(&mut self, pos: crate::sim_machines::Cell) {
        let centre = glam::Vec3::new(pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
        self.nearby_cue(centre, Cue::new("craft", crate::audio::Sound::Place, "Furnace ready"));

        // Spec 20 Phase 10 — Proof-of-Play sats trickle.
        // Find the closest player within
        // `POP_TRICKLE_RADIUS_BLOCKS` and credit them
        // `PROOF_OF_PLAY_TRICKLE_SATS` through the unified
        // helper. Charter + server-policy + tax/drain
        // gating happens inside `apply_sats_payout`; off-
        // Bitcoin servers and guardian-disabled players
        // see no sats line. No payout if no player is in
        // range (presence-gated by design — keeps the
        // mechanic from being a background farm).
        let fx = pos.0 as f32 + 0.5;
        let fy = pos.1 as f32 + 0.5;
        let fz = pos.2 as f32 + 0.5;
        // UX polish sweep Task 1 — smoke puffing out of the
        // furnace top so a smelt-complete beat actually reads.
        self.particles.burst_smoke(
            glam::Vec3::new(fx, fy + 1.0, fz),
            4,
            self.tick_counter ^ ((pos.0 as u64) << 16) ^ pos.2 as u64,
        );
        let radius_sq =
            crate::furnace::POP_TRICKLE_RADIUS_BLOCKS * crate::furnace::POP_TRICKLE_RADIUS_BLOCKS;
        let mut best: Option<(usize, f32)> = None;
        for (pidx, slot) in self.players.iter().enumerate() {
            // Post-merge review #7 — dead players don't
            // earn the PoP trickle. A corpse lying in the
            // heat radius shouldn't credit sats.
            if slot.is_dead() {
                continue;
            }
            let dx = slot.player.pos.x - fx;
            let dy = slot.player.pos.y - fy;
            let dz = slot.player.pos.z - fz;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= radius_sq && best.is_none_or(|(_, bd)| d2 < bd) {
                best = Some((pidx, d2));
            }
        }
        if let Some((pidx, _)) = best {
            // Spec 28d.nostrich — the Vow suppresses every
            // sats payout for the player. Hashes still emit
            // (Proof-of-Play stays educational); settlement
            // is paused until the vow lifts.
            let charter = self.players[pidx].charter_allows_sats
                && !crate::nostrich_vow::is_vow_active(self.players[pidx].nostrich_vow.as_ref());
            let payout = crate::economy::apply_sats_payout(
                crate::furnace::PROOF_OF_PLAY_TRICKLE_SATS,
                crate::economy::PayoutKind::ProofOfPlay,
                &self.sats_policy,
                charter,
            );
            if !payout.suppressed && payout.credited > 0 {
                // No toast — the trickle is a passive
                // background credit; spamming "+1 sat" on
                // every smelt would drown the HUD. The
                // Treasury panel (Spec 16 Phase 4) shows
                // cumulative PoP earnings.
                log::debug!(
                    "PoP smelt trickle: pidx={pidx} furnace=({},{},{}) credited={}",
                    pos.0,
                    pos.1,
                    pos.2,
                    payout.credited,
                );
            }
        }
    }
}
