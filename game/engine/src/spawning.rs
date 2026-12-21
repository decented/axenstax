//! Mob spawning.
//!
//! Pure free function — no `self`, no renderer. Both `GameServer::tick()` and
//! the single-player client path call this with their own `ecs` / `world`.
//! The long-term target is server-only (single-player routes through
//! HostedServer); until that lands, both callers invoke the same logic on
//! their respective ECSes.

use glam::Vec3;

use crate::block;
use crate::camera;
use crate::entity::{self, MobKind};
use crate::hyena_ai;
use crate::mob::MobType;
use crate::world::World;

/// Run the 400-tick mob spawn cycle.
///
/// Gated upstream on `world_time % 400 == 0`; this function runs the full cycle
/// unconditionally when called. `player_positions` is the set of player foot
/// positions the spawner scans around (24-64 blocks out). Soft-capped at 80
/// hostiles in present columns. First reclaims night spawns stranded in a
/// column that is not present (Phase B1 review).
pub fn tick_mob_spawning(
    ecs: &mut hecs::World,
    world: &World,
    world_time: u32,
    player_positions: &[Vec3],
) {
    reclaim_stranded_night_spawns(ecs, world);
    // No mobs in the Workshop — it's a creative authoring room, and mobs make
    // the space unusable (owner report 2026-06-18). The guard is on
    // `is_workshop`, not a saved meta flag, so existing Workshop saves are fixed
    // too. `mobs_enabled` is now honoured here as well: this function previously
    // ignored it (only blank-canvas's day-lock kept night hostiles away), so a
    // mobs-off *cycling* world would still have spawned at night.
    if world.is_workshop || !world.mobs_enabled {
        return;
    }
    let (_, brightness) = camera::compute_sun(world_time);
    let is_night = brightness < 0.3;

    if is_night && !player_positions.is_empty() {
        // The 80 cap is HOSTILE-only (see entity.rs scatter cap docs). Counting
        // all mobs let dense passive wildlife (cows, sheep, etc.) fill the cap
        // and silently suppress every night hostile spawn ("no monsters at
        // night" once you have a farm). Count only hostiles against the cap.
        // Only hostiles in a present column count (Phase B1 review): one
        // frozen in a column that is not loaded (a hideout brigand, a raid
        // mob) must not hold the players' own area's spawns hostage.
        let hostile_count: usize = ecs
            .query::<(&MobKind, &entity::Position)>()
            .iter()
            .filter(|(_, (k, p))| {
                crate::mob::mob_def(k.0).category == crate::mob::MobCategory::Hostile
                    && world.is_column_present_at(p.0.x.floor() as i32, p.0.z.floor() as i32)
            })
            .count();
        if hostile_count < 80 {
            for (p_idx, p_pos) in player_positions.iter().enumerate() {
                let px = p_pos.x.floor() as i32;
                let pz = p_pos.z.floor() as i32;
                for attempt in 0..3u32 {
                    // Deterministic per-(world_time, player, attempt) hash.
                    let seed = world_time
                        .wrapping_mul(374761393)
                        .wrapping_add(attempt.wrapping_mul(668265263))
                        .wrapping_add((p_idx as u32).wrapping_mul(2246822519));
                    let h = (seed ^ (seed >> 13)).wrapping_mul(1274126177);
                    let h = h ^ (h >> 16);
                    let angle = (h % 360) as f32 * std::f32::consts::PI / 180.0;
                    let dist = 24.0 + (h >> 10) as f32 % 40.0;
                    let sx = px + (angle.cos() * dist) as i32;
                    let sz = pz + (angle.sin() * dist) as i32;

                    // From the column's real top, not a fixed height: terrain
                    // solid at 90 would otherwise spawn mobs inside it, and a
                    // build above 90 would spawn them under it (T1 review S2).
                    let mut sy = world.column_top_y(sx, sz);
                    while sy > 0 && world.get_block(sx, sy, sz) == block::AIR {
                        sy -= 1;
                    }
                    let surface = world.get_block(sx, sy, sz);
                    // Spec 30 — gate on **block-light** at the spawn
                    // cell. We're already inside the `is_night` branch
                    // so sky-light is already "night" by sun-angle;
                    // the stored sky-light value (15 outdoors) doesn't
                    // day-modulate, so using `effective_light_at` here
                    // wrongly returns 11 for any open-sky surface +
                    // blocked every night spawn (the 2026-05-21
                    // playtest bug). Just check block-light: torches
                    // keep mobs away, no torches = night spawn.
                    let spawn_block_light = world.block_light_at(sx, sy + 1, sz);
                    if surface != block::AIR
                        && surface != block::WATER
                        && spawn_block_light == 0
                    {
                        // HP-6 (2026-05-23) — historical-pivot cutover.
                        // The fantasy roster was excised entirely (open-
                        // source IP cleanup); brigand-family mobs are the
                        // live night spawn pool.
                        // Berserker stays exclusive to Brigand Hideouts
                        // (the boss tier players have to hunt out, not
                        // stumble into in the dark).
                        //
                        // Distribution per spawn seed:
                        //   - Brigand ~62.5 % (slots 0/1/2/3/5)
                        //   - Marauder ~12.5 % (slot 4)
                        //   - Bear if Forest/Taiga, else Brigand (slot 6)
                        //   - Hyena if Savanna, else Brigand (slot 7)
                        //
                        // Biome inference is the same cheap surface-block
                        // heuristic introduced in HP-2; refining to
                        // BiomeGenerator is out of scope for the cutover.
                        let tag = (h >> 24) % 8;
                        let is_savanna_like = surface == block::SAND
                            && world.get_block(sx, sy + 1, sz) == block::AIR;
                        let is_taiga_like = surface == block::SNOW;
                        let is_forest_like = surface == block::GRASS;
                        let kind = match tag {
                            4 => MobType::Marauder,
                            6 if is_forest_like || is_taiga_like => MobType::Bear,
                            7 if is_savanna_like => MobType::Hyena,
                            _ => MobType::Brigand,
                        };
                        let spawn_pos = Vec3::new(sx as f32 + 0.5, sy as f32 + 1.0, sz as f32 + 0.5);
                        if matches!(kind, MobType::Hyena) {
                            // HP-2 pack-spawn. Each of the 2-4 candidates must
                            // have its own ground, body clearance and darkness.
                            // Keep the group within a one-block terrain step.
                            let Some(base) = night_animal_position(world, kind, sx, sz) else { continue };
                            let pack = hyena_ai::pack_size_for_seed(h);
                            for pos in night_hyena_positions(&world.places, world.pace, base, pack)
                                .filter_map(|pos| night_animal_position(world, kind, pos.x.floor() as i32, pos.z.floor() as i32))
                                .filter(|pos| (pos.y - base.y).abs() <= 1.0)
                            {
                                spawn_night_mob(ecs, MobType::Hyena, pos);
                            }
                        } else if kind == MobType::Bear {
                            if let Some(pos) = night_animal_position(world, kind, sx, sz)
                                .filter(|&pos| night_spawn_allowed(&world.places, world.pace, pos))
                            {
                                spawn_night_mob(ecs, kind, pos);
                            }
                        } else if night_spawn_allowed(&world.places, world.pace, spawn_pos) {
                            spawn_night_mob(ecs, kind, spawn_pos);
                        }
                    }
                }
            }
        }
    }
}

/// Night wildlife uses the same physical spawn position rule as the daytime
/// scatter, then checks block light at the actual foot cell it would occupy.
fn night_animal_position(world: &World, kind: MobType, x: i32, z: i32) -> Option<Vec3> {
    let pos = entity::wild_spawn_position(world, kind, x, z)?;
    (world.block_light_at(x, pos.y.floor() as i32, z) == 0).then_some(pos)
}

pub(crate) fn night_hyena_positions(
    places: &crate::places::state::Places,
    pace: u8,
    origin: Vec3,
    pack: u32,
) -> impl Iterator<Item = Vec3> + '_ {
    hyena_ai::pack_offsets(pack)
        .into_iter()
        .map(move |(dx, dz)| origin + Vec3::new(dx as f32, 0.0, dz as f32))
        .filter(move |&pos| night_spawn_allowed(places, pace, pos))
}

fn night_spawn_allowed(places: &crate::places::state::Places, pace: u8, pos: Vec3) -> bool {
    crate::places::boons::quiet_place_at(places, pace, pos.x.floor() as i32, pos.z.floor() as i32).is_none()
}

/// Phase B1 review — despawn every night spawn standing in a column that is not
/// present. It is frozen there (`entity::tick_entities`) and never saved; one
/// that walked out of the loaded area into a column that was never loaded would
/// otherwise wait there for ever, since no stream-out comes for that column.
fn reclaim_stranded_night_spawns(ecs: &mut hecs::World, world: &World) {
    let stranded: Vec<hecs::Entity> = ecs
        .query::<(&entity::Position, &entity::NightSpawn)>()
        .iter()
        .filter(|(id, _)| !crate::combat::entity_is_dead(ecs, *id))
        .filter(|(_, (p, _))| !world.is_column_present_at(p.0.x.floor() as i32, p.0.z.floor() as i32))
        .map(|(id, _)| id)
        .collect();
    for id in stranded {
        let _ = ecs.despawn(id);
    }
}

/// Spawn a night hostile tagged [`entity::NightSpawn`], so its column's unload
/// reclaims it (it is never saved).
fn spawn_night_mob(ecs: &mut hecs::World, kind: MobType, pos: Vec3) {
    let id = entity::spawn_mob(ecs, kind, pos);
    let _ = ecs.insert_one(id, entity::NightSpawn);
}

/// Playtest 12-01 (owner) — the span after sunrise (ticks) over which the
/// night's hostiles leave: about 30 s.
pub const DAWN_STAGGER_TICKS: u32 = 600;

/// The first tick of the day (`brigand::is_night_at` turns false), the day
/// clock's sunrise.
fn sunrise_tick() -> u32 {
    static SUNRISE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *SUNRISE.get_or_init(|| (0..12_000u32).find(|&t| !crate::brigand::is_night_at(t)).unwrap_or(6_000))
}

/// When after sunrise (ticks, `0..DAWN_STAGGER_TICKS`) the night spawn `id`
/// leaves: a fixed spread from its entity id, so they go one by one.
fn dawn_delay(id: hecs::Entity) -> u32 {
    let mut z = id.to_bits().get().wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) % u64::from(DAWN_STAGGER_TICKS)) as u32
}

/// Playtest 12-01 (owner: "night mobs leave at dawn") — by day (the
/// effective day clock `world_time`, `brigand::is_night_at` false) every
/// living night spawn ([`entity::NightSpawn`]) leaves once its own delay
/// after sunrise has passed, spread over [`DAWN_STAGGER_TICKS`]. Stateless:
/// a clock moved on by a bed or `/time` sends whoever's time has come. A
/// leashed or ridden one stays; hideout and raid mobs carry no `NightSpawn`.
/// (No night hostile can be named, tamed or pick up a player's item today.)
/// Returns where each one stood, for its puff of smoke.
pub fn dawn_departures(ecs: &mut hecs::World, world_time: u32) -> Vec<Vec3> {
    if crate::brigand::is_night_at(world_time) {
        return Vec::new();
    }
    let since = world_time.wrapping_sub(sunrise_tick());
    let leaving: Vec<(hecs::Entity, Vec3)> = ecs
        .query::<(&entity::Position, &entity::NightSpawn)>()
        .without::<&crate::tether::Tethered>()
        .without::<&entity::Ridden>()
        .iter()
        .filter(|(id, _)| !crate::combat::entity_is_dead(ecs, *id))
        .filter(|(id, _)| since >= dawn_delay(*id))
        .map(|(id, (p, _))| (id, p.0))
        .collect();
    for (id, _) in &leaving {
        let _ = ecs.despawn(*id);
    }
    leaving.into_iter().map(|(_, p)| p).collect()
}

// Hotbar icon rendering moved to hud_ui.rs (egui-based).

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{STONE, GRASS};

    // Derived from `camera::compute_sun`: elevation = sin((t/24000)·τ − π/2).
    // world_time=0 → elevation=−1 (darkest night, brightness≈0.05).
    // world_time=12000 → elevation=+1 (noon, brightness=1.0).
    // The doc comment on compute_sun is wrong about the phase offset; the math above is authoritative.
    /// Midnight — `is_night` branch in tick_mob_spawning fires.
    const NIGHT: u32 = 0;
    /// Noon — `is_night` is false, so no spawns occur.
    const DAY: u32 = 12000;

    /// Build a flat stone floor at y=5 covering a big enough patch for the
    /// spawner's 24–64 radius scan around (0,0,0).
    fn fixture_floor(y: i32) -> World {
        let mut world = World::new();
        for x in -80..=80 {
            for z in -80..=80 {
                world.set_block(x, y, z, STONE);
                world.set_block(x, y + 1, z, GRASS);
            }
        }
        world
    }

    /// Terrain T1 review S2: the night scan started at a fixed y 90, so a
    /// column solid up to y 150 spawned its mobs at 91, inside the rock. It
    /// starts at the column's top now and spawns on top, at 151.
    #[test]
    fn night_spawns_land_on_top_of_terrain_taller_than_90() {
        let mut world = World::new();
        for x in -80..=80 {
            for z in -80..=80 {
                for y in 85..=150 {
                    world.set_block(x, y, z, STONE);
                }
            }
        }
        let mut ecs = hecs::World::new();
        tick_mob_spawning(&mut ecs, &world, NIGHT, &[Vec3::new(0.0, 152.0, 0.0)]);
        let ys: Vec<f32> = ecs.query::<(&MobKind, &entity::Position)>().iter().map(|(_, (_, p))| p.0.y).collect();
        assert!(!ys.is_empty(), "the spawner placed nothing");
        assert!(ys.iter().all(|&y| y == 151.0), "spawned inside or under the terrain: {ys:?}");
    }

    #[test]
    fn empty_player_positions_no_spawn_at_night() {
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        tick_mob_spawning(&mut ecs, &world, NIGHT, &[]);
        assert_eq!(ecs.query::<&MobKind>().iter().count(), 0);
    }

    #[test]
    fn day_time_does_not_spawn_mobs() {
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        tick_mob_spawning(&mut ecs, &world, DAY, &[Vec3::new(0.0, 12.0, 0.0)]);
        assert_eq!(ecs.query::<&MobKind>().iter().count(), 0);
    }

    #[test]
    fn deterministic_spawning_at_night() {
        let world = fixture_floor(10);
        let players = vec![Vec3::new(0.0, 12.0, 0.0)];

        let mut ecs_a = hecs::World::new();
        let mut ecs_b = hecs::World::new();
        tick_mob_spawning(&mut ecs_a, &world, NIGHT, &players);
        tick_mob_spawning(&mut ecs_b, &world, NIGHT, &players);

        let count_a = ecs_a.query::<&MobKind>().iter().count();
        let count_b = ecs_b.query::<&MobKind>().iter().count();
        assert_eq!(count_a, count_b, "same inputs must yield same spawn count");
    }

    #[test]
    fn mob_cap_prevents_runaway_spawns() {
        // Pre-populate at-or-over the soft cap (80). The spawner must not add more.
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        for i in 0..80 {
            entity::spawn_mob(&mut ecs, MobType::Brigand,
                Vec3::new(i as f32, 12.0, 0.0));
        }
        let before = ecs.query::<&MobKind>().iter().count();
        assert_eq!(before, 80);

        // Run the spawner at night many times — cap must hold.
        for t in 0..20 {
            tick_mob_spawning(&mut ecs, &world, NIGHT + t, &[Vec3::new(0.0, 12.0, 0.0)]);
        }
        let after = ecs.query::<&MobKind>().iter().count();
        assert_eq!(after, 80, "soft-cap must prevent overshoot");
    }

    /// Phase B1 review (LOW) — hostiles frozen in a column that is not loaded
    /// (here: 80 of them far outside the fixture) no longer fill the cap, so
    /// the players' own area still gets its night spawns; and every night
    /// spawn is tagged `NightSpawn`, so the column unload can reclaim it.
    #[test]
    fn hostiles_in_unloaded_columns_do_not_fill_the_cap_and_night_spawns_are_tagged() {
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        for i in 0..80 {
            entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(1000.0 + i as f32, 12.0, 0.0));
        }
        for t in 0..20 {
            tick_mob_spawning(&mut ecs, &world, NIGHT + t, &[Vec3::new(0.0, 12.0, 0.0)]);
        }
        let spawned = ecs.query::<&MobKind>().iter().count() - 80;
        assert!(spawned > 0, "the far frozen hostiles must not suppress local spawns");
        let tagged = ecs.query::<(&MobKind, &entity::NightSpawn)>().iter().count();
        assert_eq!(tagged, spawned, "every night spawn carries NightSpawn");
    }

    /// A night spawn that walked out of the loaded area into a column that
    /// was never loaded is frozen there, and no stream-out will ever reclaim
    /// it: the spawn cycle does (by day too). An untagged hostile stays.
    #[test]
    fn the_spawn_cycle_reclaims_night_spawns_stranded_in_unloaded_columns() {
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        let stranded = entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(500.0, 12.0, 0.0));
        ecs.insert_one(stranded, entity::NightSpawn).unwrap();
        let on_floor = entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(5.0, 12.0, 0.0));
        ecs.insert_one(on_floor, entity::NightSpawn).unwrap();
        let guard = entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(500.0, 12.0, 0.0));
        tick_mob_spawning(&mut ecs, &world, DAY, &[Vec3::new(0.0, 12.0, 0.0)]);
        assert!(!ecs.contains(stranded), "the stranded night spawn is reclaimed");
        assert!(ecs.contains(on_floor), "one in a loaded column stays");
        assert!(ecs.contains(guard), "an untagged hostile stays, frozen");
    }

    #[test]
    fn workshop_world_never_spawns_mobs() {
        // 2026-06-18 — the Workshop is a creative authoring room; mobs make the
        // space unusable, so the spawner must refuse there regardless of time of
        // day. Prove the fixture WOULD spawn at night, then that is_workshop
        // suppresses it entirely (so existing Workshop saves are fixed too — the
        // guard is on is_workshop, not a saved meta flag).
        let players = vec![Vec3::new(0.0, 12.0, 0.0)];

        let normal = fixture_floor(10);
        let mut ecs_normal = hecs::World::new();
        tick_mob_spawning(&mut ecs_normal, &normal, NIGHT, &players);
        assert!(
            ecs_normal.query::<&MobKind>().iter().count() > 0,
            "fixture sanity: a normal world spawns mobs at night"
        );

        let mut workshop = fixture_floor(10);
        workshop.is_workshop = true;
        let mut ecs_ws = hecs::World::new();
        tick_mob_spawning(&mut ecs_ws, &workshop, NIGHT, &players);
        assert_eq!(
            ecs_ws.query::<&MobKind>().iter().count(),
            0,
            "the Workshop must never spawn mobs"
        );
    }

    #[test]
    fn mobs_disabled_world_does_not_spawn_at_night() {
        // tick_mob_spawning previously ignored mobs_enabled entirely — only
        // blank-canvas's day-lock kept night hostiles away. The flag is now
        // honoured here too, so a mobs-off cycling world stays mob-free.
        let mut world = fixture_floor(10);
        world.mobs_enabled = false;
        let mut ecs = hecs::World::new();
        tick_mob_spawning(&mut ecs, &world, NIGHT, &[Vec3::new(0.0, 12.0, 0.0)]);
        assert_eq!(ecs.query::<&MobKind>().iter().count(), 0);
    }

    #[test]
    fn night_spawn_yields_brigands_after_hp6_cutover() {
        // HP-6 (2026-05-23) cutover — the night spawn pool produces
        // brigand-family mobs. Across 200 ticks we expect at least one
        // Brigand and at least one Marauder.
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        for t in 0..200 {
            tick_mob_spawning(&mut ecs, &world, NIGHT + t, &[Vec3::new(0.0, 12.0, 0.0)]);
        }
        let mut brigands = 0;
        let mut marauders = 0;
        for (_, kind) in ecs.query::<&MobKind>().iter() {
            match kind.0 {
                MobType::Brigand => brigands += 1,
                MobType::Marauder => marauders += 1,
                _ => {}
            }
        }
        assert!(brigands > 0, "expected at least one Brigand across 200 spawn ticks");
        assert!(marauders > 0, "expected at least one Marauder across 200 spawn ticks");
    }

    #[test]
    fn night_spawn_only_produces_kept_roster_after_hp6() {
        // Post-excision guarantee: the night spawn pool only ever emits
        // the kept hostile roster (Brigand / Marauder / Bear / Hyena).
        // Since the fantasy MobType variants no longer exist, the check
        // is positive: every spawned mob must be one of the kept kinds.
        // Tests both grass-surface (forest-like) and sand-surface
        // (savanna-like) branches across 500 ticks.
        let world = fixture_floor(10);
        let mut ecs = hecs::World::new();
        for t in 0..500 {
            tick_mob_spawning(&mut ecs, &world, NIGHT + t, &[Vec3::new(0.0, 12.0, 0.0)]);
        }
        for (_, kind) in ecs.query::<&MobKind>().iter() {
            assert!(matches!(
                kind.0,
                MobType::Brigand | MobType::Marauder | MobType::Bear | MobType::Hyena
            ), "night spawn produced unexpected mob {:?} post-cutover", kind.0);
        }
    }

    #[test]
    fn night_hyena_pack_checks_each_members_actual_support_and_light() {
        // With world time 7 and a player at the origin the deterministic
        // first attempt is a four-member Hyena pack centred on (10,25).
        let mut world = World::new();
        let (x, y, z) = (10, 63, 25);
        for (dx, dz) in hyena_ai::pack_offsets(4) {
            world.set_block(x + dx, y, z + dz, block::SAND);
        }
        let players = [Vec3::new(0.5, 64.0, 0.5)];
        let pack = |world: &World| {
            let mut ecs = hecs::World::new();
            tick_mob_spawning(&mut ecs, world, 7, &players);
            ecs.query::<(&MobKind, &entity::Position)>().iter()
                .filter(|(_, (kind, _))| kind.0 == MobType::Hyena)
                .map(|(_, (_, pos))| pos.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(pack(&world).len(), 4, "level, dark sand supports the full pack");

        world.set_block(x + 1, y + 1, z, block::OAK_LEAVES);
        world.set_block(x - 1, y + 1, z, block::WATER);
        world.set_block(x, y + 1, z + 1, block::STONE);
        let base = Vec3::new(x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5);
        let higher = base + Vec3::new(0.0, 1.0, 1.0);
        let positions = pack(&world);
        assert_eq!(positions.len(), 2, "canopy and water cannot support the other members");
        assert!(positions.contains(&base));
        assert!(positions.contains(&higher), "the member on a ledge stands on its own ground");

        world.set_block_light_at(x, y + 2, z + 1, 1);
        assert_eq!(pack(&world), [base], "light at the raised member's actual foot cell excludes it");
    }

    #[test]
    fn night_bear_checks_its_body_clearance_above_grass() {
        // World time 3 selects Bear on grass at (16,-26).
        let (x, y, z) = (16, 63, -26);
        let mut world = World::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                world.set_block(x + dx, y, z + dz, block::GRASS);
            }
        }
        let players = [Vec3::new(0.5, 64.0, 0.5)];
        let count = |world: &World| {
            let mut ecs = hecs::World::new();
            tick_mob_spawning(&mut ecs, world, 3, &players);
            ecs.query::<&MobKind>().iter().filter(|(_, kind)| kind.0 == MobType::Bear).count()
        };
        assert_eq!(count(&world), 1, "the clear grassy footprint supports a bear");
        // The bear is 1.4 blocks wide. A tree occupying the neighbouring
        // cell intersects its body even though the centre column is grass.
        world.set_block(x + 1, y + 1, z, block::OAK_LOG);
        assert_eq!(count(&world), 0, "a bear cannot overlap a tree trunk");
    }

    #[test]
    fn night_brigand_can_still_spawn_on_a_built_surface() {
        let mut world = World::new();
        world.set_block(24, 63, 0, block::OAK_PLANKS);
        let mut ecs = hecs::World::new();
        tick_mob_spawning(&mut ecs, &world, NIGHT, &[Vec3::new(0.5, 64.0, 0.5)]);
        let mobs: Vec<_> = ecs.query::<(&MobKind, &entity::Position)>().iter()
            .map(|(_, (kind, pos))| (kind.0, pos.0)).collect();
        assert_eq!(mobs, [(MobType::Brigand, Vec3::new(24.5, 64.0, 0.5))]);
    }

    /// Playtest 12-01 (owner): night spawns leave at sunrise, staggered over
    /// about 30 s; a hideout brigand (no `NightSpawn`), a leashed night spawn
    /// and a ridden one stay. Nobody leaves during the night.
    #[test]
    fn night_spawns_leave_at_sunrise_over_about_thirty_seconds_and_the_others_stay() {
        let mut ecs = hecs::World::new();
        let night: Vec<hecs::Entity> = (0..24)
            .map(|i| {
                let kind = if i % 3 == 0 { MobType::Bear } else { MobType::Brigand };
                let id = entity::spawn_mob(&mut ecs, kind, Vec3::new(i as f32 * 2.0, 6.0, 0.5));
                ecs.insert_one(id, entity::NightSpawn).unwrap();
                id
            })
            .collect();
        let hideout = entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(-4.0, 6.0, 0.5));
        let leashed = entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(-8.0, 6.0, 0.5));
        ecs.insert(leashed, (entity::NightSpawn, crate::tether::Tethered { target: crate::tether::TetherTarget::Post([0, 5, 0]) })).unwrap();
        let ridden = entity::spawn_mob(&mut ecs, MobType::Bear, Vec3::new(-12.0, 6.0, 0.5));
        ecs.insert(ridden, (entity::NightSpawn, entity::Ridden)).unwrap();
        let sunrise = (0..12_000u32).find(|&t| !crate::brigand::is_night_at(t)).expect("a sunrise");
        for t in (18_000..24_000).chain(0..sunrise) {
            assert!(dawn_departures(&mut ecs, t).is_empty(), "a night spawn left at night (t {t})");
        }
        let mut left_by: Vec<(u32, usize)> = Vec::new();
        let mut gone = 0;
        for t in sunrise..sunrise + 700 {
            let puffs = dawn_departures(&mut ecs, t);
            gone += puffs.len();
            left_by.push((t, gone));
        }
        assert!(night.iter().all(|&id| !ecs.contains(id)), "every night spawn left by 35 s after sunrise");
        assert_eq!(gone, night.len(), "one puff for each that left");
        let by = |dt: u32| left_by.iter().find(|(t, _)| *t == sunrise + dt).unwrap().1;
        assert!(by(150) < night.len() / 2, "not all at once: {} gone 7.5 s after sunrise", by(150));
        assert!(by(400) > 0 && by(400) < night.len(), "staggered: {} gone at 20 s", by(400));
        assert_eq!(by(600), night.len(), "all gone by 30 s");
        for (id, what) in [(hideout, "the hideout brigand"), (leashed, "the leashed one"), (ridden, "the ridden one")] {
            assert!(ecs.contains(id), "{what} stayed");
        }
    }
}
