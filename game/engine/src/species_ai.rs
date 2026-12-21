//! Per-species AI dispatch — wires the dormant pure-function species AIs
//! (rabbit hop, goat charge/ram, …) into the live ECS movement loop.
//!
//! Each species already ships a fully-tested pure tick (`rabbit_ai::tick_rabbit`,
//! `goat_ai::tick_goat`, …) plus an `XData` ECS component, but nothing ever
//! called them, so these animals fell through to the generic `tick_mob_ai`
//! wander and read as indistinct. This module is the missing dispatch layer.
//!
//! ## Composition with the generic AI (the important bit)
//!
//! The dispatch runs AFTER `mob_ai::tick_mob_ai` (which re-sets each mob's
//! horizontal velocity every tick from its `MobAi` state). The rule:
//!
//! - If the mob's generic state is **reactive** (`Flee` from being struck —
//!   `combat::spook_if_prey`; `Chase`; `InvestigateCampfire` — Spec 18;
//!   `GolemGuard`) the species dispatch **yields**: the generic state keeps
//!   ownership of locomotion this tick. This preserves the shipped
//!   struck-prey bolt and campfire attraction unchanged.
//! - Otherwise (Idle / Wander) the species dispatch **owns** locomotion: it
//!   applies the species action (hop / charge / …). A `NoOp` action leaves the
//!   velocity the generic state set, so a resting animal still does the subtle
//!   generic idle/wander between its signature moves.
//!
//! The dispatch is a free function over a bare `hecs::World` so it is unit
//! testable without a `GameState`. Effects that reach outside the ECS (a goat
//! goring a *player* — players are not ECS entities) are returned as data for
//! the thin `GameState` wrapper in `game_loop` to apply against `self.players`.
//!
//! Eventual crate home: `genesis_sim`.

use glam::Vec3;

use crate::entity::{Flying, MobKind, OnGround, Position, Velocity};
use crate::mob::{self, MobType};
use crate::mob_ai::{AiState, MobAi};

// --- Tunables (feel; playtest refines) -------------------------

/// Rabbit hop: horizontal leap speed as a multiple of base walk speed.
pub const RABBIT_HOP_SPEED_MULT: f32 = 2.5;
/// Rabbit hop: upward impulse (blocks/tick). GRAVITY is 0.08, so this clears
/// roughly half a block — a visible little bounce, not a launch.
pub const RABBIT_HOP_JUMP: f32 = 0.30;
/// Rabbit panic speed when fleeing a too-close player (matches
/// `mob::flee_speed_mult(Rabbit)`).
pub const RABBIT_FLEE_SPEED_MULT: f32 = 1.8;

/// Goat charge: forward speed as a multiple of base walk speed — fast enough
/// to feel like a ram, slow enough to dodge if you spot the lowered head.
pub const GOAT_CHARGE_SPEED_MULT: f32 = 2.2;
/// How close the goat must still be to the player at the impact tick for the
/// gore to land (the player may have side-stepped during the wind-up).
pub const GOAT_IMPACT_REACH: f32 = 2.2;
/// Horizontal knockback impulse applied to a gored player (blocks/tick).
pub const GOAT_KNOCKBACK: f32 = 0.48;
/// Upward component of the gore knockback (a little pop).
pub const GOAT_KNOCKBACK_UP: f32 = 0.30;

/// True when the generic AI state should keep ownership of locomotion this
/// tick (species dispatch yields). These are reactive states whose movement
/// the species flavour must not stomp.
fn generic_owns(state: &AiState) -> bool {
    matches!(
        state,
        AiState::Flee { .. }
            | AiState::Chase
            | AiState::InvestigateCampfire { .. }
            | AiState::GolemGuard { .. }
    )
}

/// MP-D2b — the stand-in position for a player slot with no body in the
/// world (a lending host lists its joiners at their server slots; a dead or
/// departed joiner's slot holds this): far outside the world on every axis
/// (several of these AIs measure horizontal distance only), so none ever
/// picks it as its nearest target, and a Lead fastened to it snaps.
pub const ABSENT_PLAYER: Vec3 = Vec3::new(1.0e7, -1.0e6, 1.0e7);

/// Nearest player position to `pos` (xz distance), if any players exist.
fn nearest_player(pos: Vec3, players: &[Vec3]) -> Option<(f32, f32, f32)> {
    players
        .iter()
        .filter(|p| **p != ABSENT_PLAYER)
        .min_by(|a, b| {
            let da = (a.x - pos.x).powi(2) + (a.z - pos.z).powi(2);
            let db = (b.x - pos.x).powi(2) + (b.z - pos.z).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|p| (p.x, p.y, p.z))
}

/// Aggro chase target for a hit-and-provoked mob (Task 13, bug-hardening,
/// 2026-07-07): prefer the specific player slot that landed the hit
/// (`attacker_pidx`, stamped by `bear_ai`/`hyena_ai::on_hit_by_player`) so a
/// bear or hyena charges the player who provoked it rather than whichever
/// player happens to be nearest. Falls back to `nearest_player` if that
/// slot is gone (player disconnected / slot out of range) so an aggro'd
/// mob with a stale attacker still has somewhere to go instead of freezing.
fn attacker_or_nearest_player(
    pos: Vec3,
    player_positions: &[Vec3],
    attacker_pidx: usize,
) -> Option<(f32, f32, f32)> {
    player_positions
        .get(attacker_pidx)
        .filter(|p| **p != ABSENT_PLAYER)
        .map(|p| (p.x, p.y, p.z))
        .or_else(|| nearest_player(pos, player_positions))
}

/// Nearest player as an indexed charge target `(slot, x, y, z)` — the slot
/// index is the stable "target id" handed to `goat_ai::tick_goat`.
fn nearest_player_indexed(pos: Vec3, players: &[Vec3]) -> Option<(u64, f32, f32, f32)> {
    players
        .iter()
        .enumerate()
        .filter(|(_, p)| **p != ABSENT_PLAYER)
        .min_by(|(_, a), (_, b)| {
            let da = (a.x - pos.x).powi(2) + (a.z - pos.z).powi(2);
            let db = (b.x - pos.x).powi(2) + (b.z - pos.z).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, p)| (i as u64, p.x, p.y, p.z))
}

/// Horizontal velocity for a mob of `kind` at `pos` closing on a player at
/// `target` at `speed`: straight at it, stopping at the player's box
/// (`mob_ai::melee_approach_step`), so it never shoves the player
/// (playtest 2026-11-24). Returns (velocity, unit direction for facing).
fn close_on(ecs: &hecs::World, id: hecs::Entity, kind: MobType, pos: Vec3, target: Vec3, speed: f32) -> (Vec3, Vec3) {
    let dir = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z).normalize_or_zero();
    let step = crate::mob_ai::melee_approach_step(pos, mob_half_width(ecs, id, kind), target, speed);
    (dir * step, dir)
}

/// The mob's half-width: its `Hitbox` (a baby's is smaller), else its kind's.
fn mob_half_width(ecs: &hecs::World, id: hecs::Entity, kind: MobType) -> f32 {
    ecs.get::<&crate::entity::Hitbox>(id).map_or(mob::mob_def(kind).width, |h| h.width) / 2.0
}

fn set_facing(ecs: &mut hecs::World, id: hecs::Entity, dir: Vec3) {
    if dir.length_squared() > 1e-6
        && let Ok(mut ai) = ecs.get::<&mut MobAi>(id) {
            ai.facing = dir.z.atan2(dir.x);
        }
}

// --- Rabbit -------------------------------------------------------------

/// Dispatch hop/flee movement for every Rabbit carrying a `RabbitData`.
pub fn dispatch_rabbits(ecs: &mut hecs::World, player_positions: &[Vec3], tick: u64) {
    use crate::rabbit_ai::{self, RabbitAction, RabbitData};

    let mut rabbits: Vec<(hecs::Entity, Vec3, RabbitData, bool)> = Vec::new();
    for (id, (pos, kind, data, ai, on_ground)) in ecs
        .query::<(&Position, &MobKind, &RabbitData, &MobAi, &OnGround)>()
        .iter()
    {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        if kind.0 == MobType::Rabbit && !generic_owns(&ai.state) {
            rabbits.push((id, pos.0, *data, on_ground.0));
        }
    }
    if rabbits.is_empty() {
        return;
    }
    let speed = mob::mob_def(MobType::Rabbit).speed / 20.0;
    for (id, pos, data, on_ground) in rabbits {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        let nearest = nearest_player(pos, player_positions);
        let (next, action) = rabbit_ai::tick_rabbit(&data, (pos.x, pos.y, pos.z), nearest, tick);
        if let Ok(mut d) = ecs.get::<&mut RabbitData>(id) {
            *d = next;
        }
        match action {
            RabbitAction::HopToward { dx, dz } => {
                let dir = Vec3::new(dx, 0.0, dz).normalize_or_zero();
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) {
                    vel.0.x = dir.x * speed * RABBIT_HOP_SPEED_MULT;
                    vel.0.z = dir.z * speed * RABBIT_HOP_SPEED_MULT;
                    if on_ground {
                        vel.0.y = RABBIT_HOP_JUMP;
                    }
                }
                set_facing(ecs, id, dir);
            }
            RabbitAction::FleeFrom { x, z } => {
                let away = Vec3::new(pos.x - x, 0.0, pos.z - z).normalize_or_zero();
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) {
                    vel.0.x = away.x * speed * RABBIT_FLEE_SPEED_MULT;
                    vel.0.z = away.z * speed * RABBIT_FLEE_SPEED_MULT;
                    // FleeFrom is emitted every tick while the player is
                    // close. Only take off from the ground, allowing gravity
                    // to finish the current arc before the next hop.
                    if on_ground {
                        vel.0.y = RABBIT_HOP_JUMP;
                    }
                }
                set_facing(ecs, id, away);
            }
            // Between hops: let the generic idle/wander velocity stand.
            RabbitAction::NoOp => {}
        }
    }
}

// --- Goat ---------------------------------------------------------------

/// A goat's charge connected this tick — the `GameState` wrapper resolves the
/// gore (damage + knockback) against `self.players[target_slot]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoatImpact {
    pub target_slot: usize,
    pub goat_pos: Vec3,
}

/// Dispatch wander/charge movement for every Goat carrying a `GoatData`.
/// Returns the gore impacts to apply against the player slots.
pub fn dispatch_goats(
    ecs: &mut hecs::World,
    player_positions: &[Vec3],
    tick: u64,
) -> Vec<GoatImpact> {
    use crate::goat_ai::{self, GoatAction, GoatData};

    let mut goats: Vec<(hecs::Entity, Vec3, GoatData)> = Vec::new();
    for (id, (pos, kind, data, ai)) in
        ecs.query::<(&Position, &MobKind, &GoatData, &MobAi)>().iter()
    {
        if kind.0 == MobType::Goat && !generic_owns(&ai.state) {
            goats.push((id, pos.0, data.clone()));
        }
    }
    let mut impacts = Vec::new();
    if goats.is_empty() {
        return impacts;
    }
    let speed = mob::mob_def(MobType::Goat).speed / 20.0;
    for (id, pos, mut data) in goats {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        let target = if ecs.get::<&crate::tether::Tethered>(id).is_ok() {
            if matches!(data.state, goat_ai::GoatAiState::Charge { .. }) {
                data.state = goat_ai::GoatAiState::Idle;
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) { vel.0.x = 0.0; vel.0.z = 0.0; }
            }
            None
        } else {
            nearest_player_indexed(pos, player_positions)
        };
        let (next, action) = goat_ai::tick_goat(&data, (pos.x, pos.y, pos.z), target, tick);
        if let Ok(mut d) = ecs.get::<&mut GoatData>(id) {
            *d = next;
        }
        match action {
            GoatAction::MoveToward { x, z, .. } => {
                let dir = Vec3::new(x - pos.x, 0.0, z - pos.z).normalize_or_zero();
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) {
                    vel.0.x = dir.x * speed;
                    vel.0.z = dir.z * speed;
                }
                set_facing(ecs, id, dir);
            }
            GoatAction::Charge { target_x, target_z, .. } => {
                let dir = Vec3::new(target_x - pos.x, 0.0, target_z - pos.z).normalize_or_zero();
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) {
                    vel.0.x = dir.x * speed * GOAT_CHARGE_SPEED_MULT;
                    vel.0.z = dir.z * speed * GOAT_CHARGE_SPEED_MULT;
                }
                set_facing(ecs, id, dir);
            }
            GoatAction::Impact { target_id } => {
                let slot = target_id as usize;
                // Only gore if the player is genuinely still in reach — they
                // may have dodged during the 1.5 s wind-up.
                if let Some(p) = player_positions.get(slot)
                    && (p.x - pos.x).hypot(p.z - pos.z) <= GOAT_IMPACT_REACH {
                        impacts.push(GoatImpact { target_slot: slot, goat_pos: pos });
                    }
            }
            GoatAction::NoOp => {}
        }
    }
    impacts
}

// --- Bee ----------------------------------------------------------------

/// Bee flight speed as a multiple of base walk speed — a lazy drift, not a
/// dart.
pub const BEE_FLY_SPEED_MULT: f32 = 1.4;

/// Dispatch flight (drift / hover-bob / hive-return) for every Bee carrying a
/// `BeeData`. Bees are `Flying` (gravity-exempt), so this owns the full
/// velocity vector including the vertical component. A bee that a player has
/// struck (carries a `LastAttacker`) turns angry: it chases that player and,
/// at the end of its sting window, stings — returned as a [`BeeSting`] for the
/// caller to resolve (Minecraft parity: the bee dies after stinging).
pub fn dispatch_bees(
    ecs: &mut hecs::World,
    player_positions: &[Vec3],
    tick: u64,
) -> Vec<BeeSting> {
    use crate::bee_ai::{self, BeeAction, BeeData};
    use crate::combat::LastAttacker;

    let mut bees: Vec<(hecs::Entity, Vec3, BeeData, Option<usize>)> = Vec::new();
    for (id, (pos, kind, data, ai, attacker)) in ecs
        .query::<(&Position, &MobKind, &BeeData, &MobAi, Option<&LastAttacker>)>()
        .iter()
    {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        if kind.0 == MobType::Bee && !generic_owns(&ai.state) {
            bees.push((id, pos.0, data.clone(), attacker.and_then(|a| a.0.slot())));
        }
    }
    let mut stings = Vec::new();
    if bees.is_empty() {
        return stings;
    }
    let speed = mob::mob_def(MobType::Bee).speed / 20.0 * BEE_FLY_SPEED_MULT;
    for (id, pos, data, attacker_pidx) in bees {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        // Surface the recent attacker (if any) so the bee can decide to sting.
        let recent_attacker = attacker_pidx
            .and_then(|pidx| player_positions.get(pidx).map(|p| (pidx as u64, p.x, p.y, p.z)));
        let (next, action) = bee_ai::tick_bee(&data, (pos.x, pos.y, pos.z), recent_attacker, tick);
        if let Ok(mut d) = ecs.get::<&mut BeeData>(id) {
            *d = next;
        }
        match action {
            BeeAction::FlyToward { x, y, z } => {
                let dir = Vec3::new(x - pos.x, y - pos.y, z - pos.z).normalize_or_zero();
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) {
                    vel.0 = dir * speed;
                }
                set_facing(ecs, id, Vec3::new(dir.x, 0.0, dir.z));
            }
            BeeAction::StingChase { target_x, target_y, target_z, .. } => {
                // Angry bee darts at its attacker (a bit faster than its drift).
                let dir =
                    Vec3::new(target_x - pos.x, target_y - pos.y, target_z - pos.z).normalize_or_zero();
                if let Ok(mut vel) = ecs.get::<&mut Velocity>(id) {
                    vel.0 = dir * speed * 1.5;
                }
                set_facing(ecs, id, Vec3::new(dir.x, 0.0, dir.z));
            }
            BeeAction::StingImpact { target_id } => {
                stings.push(BeeSting { target_slot: target_id as usize, bee: id, bee_pos: pos });
            }
            BeeAction::NoOp => {}
        }
    }
    stings
}

/// A bee landed its sting this tick — the `GameState` wrapper damages the
/// player and despawns the bee (it dies after stinging, MC parity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeeSting {
    pub target_slot: usize,
    pub bee: hecs::Entity,
    /// Where the bee was when it stung (the direction a shield judges).
    pub bee_pos: Vec3,
}

/// Damage a bee sting deals (half a heart — an irritant, not a threat).
pub const BEE_STING_DAMAGE: f32 = 1.0;

// --- Horse (Animals Wave 2) ----------------------------------------------

/// Dispatch the (previously dormant) horse herd wander. Skips ridden horses
/// (the rider steers) and yields to the generic struck-flee (horses are in
/// `flees_when_attacked`), so this only adds the wide herd-wander during the
/// idle/wander states.
pub fn dispatch_horses(ecs: &mut hecs::World, tick: u64) {
    use crate::entity::Ridden;
    use crate::horse_ai::{self, HorseAction, HorseData};

    let mut horses: Vec<(hecs::Entity, Vec3, HorseData, MobType)> = Vec::new();
    for (id, (pos, kind, data, ai, ridden)) in ecs
        .query::<(&Position, &MobKind, &HorseData, &MobAi, Option<&Ridden>)>()
        .iter()
    {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        // The whole horse family (Horse + Donkey + Mule) herd-wanders.
        if crate::mob::is_horse_family(kind.0) && ridden.is_none() && !generic_owns(&ai.state) {
            horses.push((id, pos.0, data.clone(), kind.0));
        }
    }
    if horses.is_empty() {
        return;
    }
    for (id, pos, data, kind) in horses {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        let speed = mob::mob_def(kind).speed / 20.0; // per-species (donkeys/mules amble slower)
        // No species-flee: the generic struck-flee already bolts horses.
        let (next, action) = horse_ai::tick_horse(&data, (pos.x, pos.y, pos.z), None, tick);
        if let Ok(mut d) = ecs.get::<&mut HorseData>(id) {
            *d = next;
        }
        match action {
            HorseAction::MoveToward { x, z, .. } => {
                let dir = Vec3::new(x - pos.x, 0.0, z - pos.z).normalize_or_zero();
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0.x = dir.x * speed;
                    v.0.z = dir.z * speed;
                }
                set_facing(ecs, id, dir);
            }
            HorseAction::FleeFrom { .. } | HorseAction::NoOp => {}
        }
    }
}

// --- Food lures and water avoidance ------------------------------------

/// Livestock notice their food in a living player's selected hand within
/// six blocks. They walk to a comfortable stopping distance and look at
/// the player until the food is put away. Showing food does not consume it.
const FOOD_LURE_RANGE: f32 = 6.0;
const FOOD_LURE_STOP: f32 = 1.5;
const FOOD_LURE_SPEED: f32 = 2.5 / 20.0;

pub fn dispatch_food_lures(
    ecs: &mut hecs::World,
    world: &crate::world::World,
    registry: &crate::block::BlockRegistry,
    players: &[Vec3],
    held: &[crate::protocol::ItemRef],
) {
    use crate::entity::Hitbox;
    use crate::item::MaterialId;
    use crate::protocol::ItemRef;

    if !held.iter().any(|&item| item == ItemRef::Material(MaterialId::Wheat as u16)
        || item == ItemRef::Material(MaterialId::Potato as u16)) {
        return;
    }

    for (_, (kind, pos, hitbox, velocity, ai, health)) in ecs.query_mut::<(
        &MobKind, &Position, &Hitbox, &mut Velocity, &mut MobAi, Option<&crate::combat::Health>,
    )>() {
        if health.is_some_and(|h| h.is_dead()) || matches!(ai.state, AiState::Flee { .. }) {
            continue;
        }
        let food = match kind.0 {
            MobType::Sheep | MobType::Cow => MaterialId::Wheat,
            MobType::Pig => MaterialId::Potato,
            _ => continue,
        };
        let nearest = players.iter().zip(held).filter_map(|(&player, &item)| {
            let distance_sq = (player - pos.0).length_squared();
            (item == ItemRef::Material(food as u16) && distance_sq <= FOOD_LURE_RANGE.powi(2))
                .then_some((player, distance_sq))
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((player, _)) = nearest else { continue };
        let delta = Vec3::new(player.x - pos.0.x, 0.0, player.z - pos.0.z);
        let distance = delta.length();
        let dir = delta.normalize_or_zero();
        if distance > 0.0 {
            ai.facing = dir.z.atan2(dir.x);
        }
        let step = dir * (distance - FOOD_LURE_STOP).clamp(0.0, FOOD_LURE_SPEED);
        let step = if crate::mob_ai::can_walk_to(pos.0 + step, hitbox, world, registry, true) {
            step
        } else {
            Vec3::ZERO
        };
        velocity.0.x = step.x;
        velocity.0.z = step.z;
    }
}

/// Area of an animal's footprint where the first landing surface is water.
/// Looking down through air catches a pond below a bank while a rabbit is
/// still airborne. A dry solid surface (including a bridge over water) ends
/// the search. Measuring area also guards an animal already at the edge: it
/// may move away or along the bank, but not lean farther out over the pond.
fn wet_footprint(world: &crate::world::World, registry: &crate::block::BlockRegistry, pos: Vec3, width: f32) -> f32 {
    let half = width * 0.5;
    let min_x = pos.x - half;
    let max_x = pos.x + half;
    let min_z = pos.z - half;
    let max_z = pos.z + half;
    let mut wet = 0.0;
    for x in min_x.floor() as i32..max_x.ceil() as i32 {
        for z in min_z.floor() as i32..max_z.ceil() as i32 {
            for y in (0..=pos.y.floor() as i32).rev() {
                if world.is_water(x, y, z) {
                    let x = x as f32;
                    let z = z as f32;
                    wet += (max_x.min(x + 1.0) - min_x.max(x)) * (max_z.min(z + 1.0) - min_z.max(z));
                    break;
                }
                if world.mob_solid(x, y, z, registry) {
                    break;
                }
            }
        }
    }
    wet
}

/// Final autonomous ground movement check. Species movement, including a
/// horse's own herd wander and a pet following its owner, must avoid water.
/// If already knocked or dragged in, buoyancy and the shore drive still
/// help it out. Leads and ridden movement are applied after this phase.
pub fn avoid_land_water(
    ecs: &mut hecs::World,
    world: &crate::world::World,
    registry: &crate::block::BlockRegistry,
) {
    use crate::entity::Hitbox;
    for (_, (kind, pos, hitbox, velocity, ai, flying, ridden, health)) in ecs.query_mut::<(
        &MobKind, &Position, &Hitbox, &mut Velocity, &mut MobAi, Option<&Flying>,
        Option<&crate::entity::Ridden>, Option<&crate::combat::Health>,
    )>() {
        if crate::mob_ai::is_aquatic(kind.0) || flying.is_some() || ridden.is_some()
            || health.is_some_and(|h| h.is_dead()) {
            continue;
        }
        let water_at = |p: Vec3| world.is_water(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if water_at(pos.0) {
            let shore = crate::mob_ai::swim_dir_to_land(pos.0, world, registry);
            let speed = mob::mob_def(kind.0).speed / 20.0;
            let dir = shore.map_or(Vec3::ZERO, |facing| {
                ai.facing = facing;
                Vec3::new(facing.cos(), 0.0, facing.sin())
            });
            velocity.0.x = dir.x * speed;
            velocity.0.z = dir.z * speed;
            continue;
        }
        let movement = Vec3::new(velocity.0.x, 0.0, velocity.0.z);
        if movement == Vec3::ZERO {
            continue;
        }
        let next = pos.0 + movement;
        if water_at(next) || wet_footprint(world, registry, next, hitbox.width)
                > wet_footprint(world, registry, pos.0, hitbox.width) + 1e-6 {
            velocity.0.x = 0.0;
            velocity.0.z = 0.0;
        }
    }
}

// --- Squid (Animals Wave 2) ----------------------------------------------

/// Dispatch squid aquatic drift + suffocation. Squid live in water (the
/// generic AI already exempts them from the swim-to-shore march); this drives
/// their 3-D drift and shark idle swimming. Fish and squid suffocate on land.
pub fn dispatch_squids(ecs: &mut hecs::World, world: &crate::world::World, tick: u64) {
    use crate::squid_ai::{self, SquidAction, SquidData};

    // Every aquatic species uses the same drift component. Struck squid and
    // fish keep their flee drive while their suffocation timers still run.
    let mut squids = Vec::new();
    for (id, (pos, kind, data, ai)) in
        ecs.query::<(&Position, &MobKind, &SquidData, &MobAi)>().iter()
    {
        if crate::mob_ai::is_aquatic(kind.0) {
            squids.push((id, pos.0, kind.0, data.clone(), matches!(ai.state, AiState::Flee { .. })));
        }
    }
    if squids.is_empty() {
        return;
    }
    for (id, pos, kind, data, fleeing) in squids {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        let speed = mob::mob_def(kind).speed / 20.0;
        let (next, action) = squid_ai::tick_squid(
            &data,
            (pos.x, pos.y, pos.z),
            |x, y, z| world.is_water(x, y, z),
            tick,
        );
        if let Ok(mut d) = ecs.get::<&mut SquidData>(id) {
            *d = next;
        }
        match action {
            SquidAction::DriftToward { x, y, z } if !fleeing => {
                let delta = Vec3::new(x - pos.x, y - pos.y, z - pos.z);
                let dir = delta.normalize_or_zero();
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0 = dir * speed.min(delta.length());
                }
                set_facing(ecs, id, Vec3::new(dir.x, 0.0, dir.z));
            }
            SquidAction::SuffocateTick if kind != MobType::Shark => {
                if let Ok(mut h) = ecs.get::<&mut crate::combat::Health>(id) {
                    h.take_damage(1.0);
                }
            }
            SquidAction::NoOp | SquidAction::SuffocateTick if !fleeing => {
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0.x = 0.0;
                    v.0.z = 0.0;
                    if world.is_water(pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32) {
                        v.0.y = 0.0;
                    }
                }
            }
            _ => {}
        }
    }
}

// --- Shark (Aquatic wave — apex predator) --------------------------------

pub const SHARK_BITE_DAMAGE: f32 = 6.0;
pub const SHARK_BITE_REACH: f32 = 2.2;
pub const SHARK_HUNT_RANGE: f32 = 22.0;

/// A shark bit a player this tick — the GameState wrapper applies the damage +
/// knockback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SharkBite {
    pub target_slot: usize,
    pub shark_pos: Vec3,
}

/// Dispatch the Shark apex predator: it swims at the nearest player who is IN
/// the water within hunt range (stand on shore / in a boat and you're safe —
/// telegraphed, avoidable, kid-appropriate). On reaching the player it bites
/// (returned as a `SharkBite`), and while actively hunting it periodically
/// drips a Shark Tooth nearby — the non-lethal, husbandry-over-slaughter drop.
pub fn dispatch_sharks(
    ecs: &mut hecs::World,
    world: &crate::world::World,
    player_positions: &[Vec3],
    tick: u64,
) -> Vec<SharkBite> {
    let mut sharks: Vec<(hecs::Entity, Vec3)> = Vec::new();
    for (id, (pos, kind)) in ecs.query::<(&Position, &MobKind)>().iter() {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        if kind.0 == MobType::Shark {
            sharks.push((id, pos.0));
        }
    }
    let mut bites = Vec::new();
    if sharks.is_empty() {
        return bites;
    }
    let speed = mob::mob_def(MobType::Shark).speed / 20.0;
    for (id, pos) in sharks {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        // Only hunt a player who is themselves in water + within range.
        let target = player_positions
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                world.is_water(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
            })
            .map(|(i, p)| (i, *p, p.distance(pos)))
            .filter(|(_, _, d)| *d <= SHARK_HUNT_RANGE)
            .min_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
        let Some((slot, ppos, dist)) = target else {
            continue; // no prey in reach → aquatic drift
        };
        // Swim straight at the prey (3-D), its horizontal advance stopping at
        // the swimmer's box (`mob_ai::melee_approach_step`, playtest
        // 2026-11-24): it bites from there and never shoves the swimmer.
        let dir = Vec3::new(ppos.x - pos.x, ppos.y - pos.y, ppos.z - pos.z).normalize_or_zero();
        let step = crate::mob_ai::approach_step_to_box(pos, mob_half_width(ecs, id, MobType::Shark), ppos, speed);
        let k = if speed > 0.0 { step / speed } else { 0.0 };
        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
            v.0 = Vec3::new(dir.x * speed * k, dir.y * speed, dir.z * speed * k);
        }
        set_facing(ecs, id, Vec3::new(dir.x, 0.0, dir.z));
        // Drip a tooth while hunting (behaviour-gated, not on-kill).
        if tick.is_multiple_of(60) {
            let seed = (pos.x as i32 as u32).wrapping_mul(2_654_435_761) ^ (tick as u32);
            crate::entity::spawn_item(
                ecs,
                pos,
                crate::item::ItemStack::new_material(crate::item::MaterialId::SharkTooth, 1),
                seed,
            );
        }
        if dist <= SHARK_BITE_REACH {
            bites.push(SharkBite { target_slot: slot, shark_pos: pos });
        }
    }
    bites
}

// --- Companions (Cat / Parrot / Fox follow) ------------------------------

/// Dispatch the generic companion follow: a tamed Cat/Parrot/Fox walks toward
/// its owner when mid-range. Mirrors `tick_wolf_companions` but generic over
/// `CompanionData`, so one pass covers every non-wolf pet.
///
/// 1C command states (Task 2, 2026-07-06) gate the drive: `Stay` zeroes
/// horizontal velocity and holds; `Wander` leaves the generic ambient AI
/// drive untouched (no companion override at all); `Perch` pins the pet's
/// *position* every tick to the owner's shoulder, yaw-rotated (Task 9,
/// 2026-07-07 — see `companion::shoulder_offset`) so it stays over the same
/// shoulder in body space instead of a fixed world offset, and zeroes
/// velocity (Parrot-only in practice, gated by `can_perch` at the UI/cycle
/// layer — nothing here stops another species reaching `Perch` if a save
/// somehow set it, so the position pin is unconditional on state alone);
/// `Follow` is the pre-1C behaviour, now with an added vertical (Y) drive
/// for `Flying` companions (Parrot) so a following flyer climbs/descends to
/// hover near its owner instead of walking through a wall of air at ground
/// height. `player_yaws` is indexed the same as `player_positions` (missing
/// entries default to yaw 0); the positions are `owners.positions`.
pub fn dispatch_companions(
    ecs: &mut hecs::World,
    owners: &crate::tameable::OwnerBodies<'_>,
    player_yaws: &[f32],
    _tick: u64,
) {
    // MP-D2b — a joiner's pet (owner key = its npub) follows that joiner's
    // body, which a lending host lists at its server slot.
    use crate::companion::{self, CompanionData, CompanionState};

    let mut pets: Vec<(hecs::Entity, Vec3, MobType, String, CompanionState)> = Vec::new();
    for (id, (pos, kind, data, ai)) in
        ecs.query::<(&Position, &MobKind, &CompanionData, &MobAi)>().iter()
    {
        if data.is_tamed() && !generic_owns(&ai.state) {
            pets.push((id, pos.0, kind.0, data.owner_pubkey().to_string(), data.state));
        }
    }
    if pets.is_empty() {
        return;
    }
    for (id, pos, kind, owner, state) in pets {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        let owner_slot = owners.slot_of(&owner);
        let owner_pos = owners.position_of(&owner);
        match state {
            CompanionState::Stay => {
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0.x = 0.0;
                    v.0.z = 0.0;
                }
            }
            CompanionState::Wander => {
                // Leave the generic ambient AI drive untouched — no override.
            }
            CompanionState::Perch => {
                if let (Some(slot), Some(op)) = (owner_slot, owner_pos) {
                    // Task 9 — rotate the shoulder anchor by the owner's yaw so
                    // it stays over the same shoulder in body space instead of
                    // drifting in front of the camera when the owner turns.
                    let yaw = player_yaws.get(slot).copied().unwrap_or(0.0);
                    if let Ok(mut p) = ecs.get::<&mut Position>(id) {
                        p.0 = op + companion::shoulder_offset(slot, yaw);
                    }
                    if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                        v.0 = Vec3::ZERO;
                    }
                }
            }
            CompanionState::Follow => {
                let flying = ecs.get::<&Flying>(id).is_ok();
                let speed = mob::mob_def(kind).speed / 20.0;
                let owner_xz = owner_pos.map(|v| (v.x, v.y, v.z));
                match companion::follow_target(owner_xz, (pos.x, pos.y, pos.z)) {
                    Some((tx, tz)) => {
                        let dir = Vec3::new(tx - pos.x, 0.0, tz - pos.z).normalize_or_zero();
                        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                            v.0.x = dir.x * speed;
                            v.0.z = dir.z * speed;
                            if flying
                                && let Some(op) = owner_pos
                            {
                                v.0.y = ((op.y + 1.0) - pos.y).clamp(-1.0, 1.0) * speed;
                            }
                        }
                        set_facing(ecs, id, dir);
                    }
                    None => {
                        // Close enough / owner unknown — hold (don't drift on wander).
                        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                            v.0.x = 0.0;
                            v.0.z = 0.0;
                        }
                    }
                }
            }
        }
    }
}

// --- Nostrich (wave-hardening backlog, 2026-07-11) -------------------------

/// Dispatch the tamed-Nostrich Follow/Sit state machine. `nostrich.rs` shipped
/// a fully-tested `advance_state` with Spec 28d.nostrich v2, but no dispatcher
/// ever ticked it — tamed Nostriches never followed their owner at all. Same
/// yield rule as every dispatcher above: a reactive generic state
/// (`generic_owns`) keeps locomotion; otherwise Follow steers toward the owner
/// with the wolf-style `FOLLOW_MIN_DISTANCE` halt guard, and Sit parks.
pub fn dispatch_nostriches(
    ecs: &mut hecs::World,
    owners: &crate::tameable::OwnerBodies<'_>,
    tick: u64,
) {
    // MP-D2b — see `dispatch_companions`.
    use crate::nostrich::{self, NostrichAiState, NostrichData};

    // Collect first to release the query borrow (same shape as the
    // companion dispatch above). Untamed Nostriches are pure generic-AI
    // wildlife — only tamed birds enter the Follow/Sit machine.
    let mut birds: Vec<(hecs::Entity, Vec3, String, bool)> = Vec::new();
    for (id, (pos, kind, data, ai)) in
        ecs.query::<(&Position, &MobKind, &NostrichData, &MobAi)>().iter()
    {
        if kind.0 != MobType::Nostrich || !data.is_tamed() {
            continue;
        }
        birds.push((id, pos.0, data.owner_pubkey().to_string(), generic_owns(&ai.state)));
    }
    for (id, pos, owner, generic_reactive) in birds {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        let owner_pos = owners.position_of(&owner);
        let owner_distance = owner_pos.map(|op| (op - pos).length());

        // Advance + write back the pure state machine every tick, so Flee
        // expiry / Idle→Follow promotion track even while yielding below.
        let next = {
            let Ok(mut d) = ecs.get::<&mut NostrichData>(id) else {
                continue;
            };
            let next = nostrich::advance_state(&d, tick, owner_distance);
            d.state = next;
            next
        };

        // A reactive generic state (struck-prey bolt, …) keeps locomotion.
        if generic_reactive {
            continue;
        }
        match next {
            NostrichAiState::Sit => {
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0.x = 0.0;
                    v.0.z = 0.0;
                }
            }
            NostrichAiState::Follow => {
                match (owner_pos, owner_distance) {
                    (Some(op), Some(dist)) if dist > nostrich::FOLLOW_MIN_DISTANCE => {
                        let speed = mob::mob_def(MobType::Nostrich).speed / 20.0;
                        let dir = Vec3::new(op.x - pos.x, 0.0, op.z - pos.z).normalize_or_zero();
                        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                            v.0.x = dir.x * speed;
                            v.0.z = dir.z * speed;
                        }
                        set_facing(ecs, id, dir);
                    }
                    _ => {
                        // Within the halt guard / owner unknown — hold
                        // (don't orbit, don't drift on generic wander).
                        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                            v.0.x = 0.0;
                            v.0.z = 0.0;
                        }
                    }
                }
            }
            // Idle / Flee / Kick / Charge — the generic drive (wander,
            // spook bolt) stands; kick damage lands via `on_damaged`.
            _ => {}
        }
    }
}

// --- Hyena (Animals Wave 2) ----------------------------------------------

/// Dispatch the hyena day/night temperament. `hyena_ai::tick` flips Lazy (day)
/// ↔ Hunt (night), with a timed Aggro after a hit. During Hunt/Aggro the pack
/// drives hard toward the nearest player; during Lazy it damps the generic
/// hostile chase so daytime hyenas lounge instead of relentlessly pursuing.
pub fn dispatch_hyenas(
    ecs: &mut hecs::World,
    player_positions: &[Vec3],
    world_time: u32,
) {
    use crate::hyena_ai::{self, HyenaAiState, HyenaData};

    let mut hyenas: Vec<(hecs::Entity, Vec3, HyenaData)> = Vec::new();
    for (id, (pos, kind, data)) in ecs.query::<(&Position, &MobKind, &HyenaData)>().iter() {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        if kind.0 == MobType::Hyena {
            hyenas.push((id, pos.0, *data));
        }
    }
    if hyenas.is_empty() {
        return;
    }
    let speed = mob::mob_def(MobType::Hyena).speed / 20.0;
    for (id, pos, mut data) in hyenas {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        hyena_ai::tick(&mut data, world_time);
        if let Ok(mut d) = ecs.get::<&mut HyenaData>(id) {
            *d = data;
        }
        match data.state {
            HyenaAiState::Hunt => {
                if let Some(p) = nearest_player(pos, player_positions) {
                    let (vel, dir) = close_on(ecs, id, MobType::Hyena, pos, Vec3::new(p.0, p.1, p.2), speed);
                    if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                        v.0.x = vel.x;
                        v.0.z = vel.z;
                    }
                    set_facing(ecs, id, dir);
                }
            }
            // Task 13 — hit by a player: chase the attacker specifically
            // (falling back to nearest if they're gone), regardless of
            // time of day.
            HyenaAiState::Aggro { attacker_pidx, .. } => {
                if let Some(p) = attacker_or_nearest_player(pos, player_positions, attacker_pidx) {
                    let (vel, dir) = close_on(ecs, id, MobType::Hyena, pos, Vec3::new(p.0, p.1, p.2), speed);
                    if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                        v.0.x = vel.x;
                        v.0.z = vel.z;
                    }
                    set_facing(ecs, id, dir);
                }
            }
            HyenaAiState::Lazy => {
                // Daytime: damp the generic chase so they don't relentlessly
                // pursue (lounging pack).
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0.x *= 0.3;
                    v.0.z *= 0.3;
                }
            }
        }
    }
}

// --- Bear (Animals Wave 2) -----------------------------------------------

/// A bear's food raid resolved this tick — the `GameState` wrapper applies it
/// against the voxel world (crop → tilled soil; one food item taken from the
/// chest).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BearWorldEffect {
    ConsumeCrop { x: i32, y: i32, z: i32 },
    RaidChest { x: i32, y: i32, z: i32 },
}

/// Playtest 12-01 (owner) — how near (blocks) a player may come to a bear cub
/// before a grown bear near the cub fights it.
pub const CUB_GUARD_RADIUS: f32 = 6.0;
/// How near (blocks) a cub must be for a grown bear to guard it.
const CUB_WATCH_RADIUS: f32 = 16.0;

/// The player slot a grown bear at `bear` fights for its cub: the nearest
/// player within [`CUB_GUARD_RADIUS`] of a cub of its own `kind` within
/// [`CUB_WATCH_RADIUS`].
fn cub_threat(bear: Vec3, kind: MobType, cubs: &[(Vec3, MobType)], players: &[Vec3]) -> Option<usize> {
    cubs.iter()
        .filter(|(c, k)| *k == kind && c.distance(bear) <= CUB_WATCH_RADIUS)
        .map(|(c, _)| c)
        .flat_map(|c| {
            players
                .iter()
                .enumerate()
                .filter(|(_, p)| **p != ABSENT_PLAYER)
                .map(move |(slot, p)| (slot, p.distance(*c)))
        })
        .filter(|(_, d)| *d <= CUB_GUARD_RADIUS)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(slot, _)| slot)
}

/// Dispatch the (previously dormant) bear food-raiding: bears smell nearby
/// crops/food-chests, walk to them, and eat/raid. Also drives the Aggro
/// revenge-charge (Task 13, bug-hardening, 2026-07-07) — a Bear hit by a
/// player now charges them instead of sitting idle (and, since
/// playtest 12-01, only them, or a player near its cub). Returns the world
/// mutations for the caller to apply (bears read `world` here but don't own
/// a `&mut` to it).
pub fn dispatch_bears(
    ecs: &mut hecs::World,
    world: &crate::world::World,
    player_positions: &[Vec3],
    tick: u64,
) -> Vec<BearWorldEffect> {
    use crate::bear_ai::{self, BearAiState, BearData, BearTickEffect};

    let mut bears: Vec<(hecs::Entity, Vec3, MobType)> = Vec::new();
    for (id, (pos, kind, _data)) in ecs.query::<(&Position, &MobKind, &BearData)>().iter() {
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        if matches!(kind.0, MobType::Bear | MobType::PolarBear) {
            bears.push((id, pos.0, kind.0));
        }
    }
    let mut effects = Vec::new();
    if bears.is_empty() {
        return effects;
    }
    // Playtest 12-01 (owner) — the cubs (a bear with `Baby`; none are born
    // yet) each grown bear of its own kind defends.
    let cubs: Vec<(Vec3, MobType)> = bears
        .iter()
        .filter(|(id, _, _)| ecs.get::<&crate::breeding::Baby>(*id).is_ok())
        .map(|(_, p, k)| (*p, *k))
        .collect();
    for (id, pos, bear_kind) in bears {
        let speed = mob::mob_def(bear_kind).speed / 20.0;
        if crate::combat::entity_is_dead(ecs, id) { continue; }
        // A grown bear turns on a player within `CUB_GUARD_RADIUS` of a cub
        // near it (its own: no parent link is kept), as if that player had
        // hit it; a cub picks no fight.
        if !cubs.is_empty() && ecs.get::<&crate::breeding::Baby>(id).is_err()
            && let Some(slot) = cub_threat(pos, bear_kind, &cubs, player_positions)
            && let Ok(mut d) = ecs.get::<&mut BearData>(id)
            && !matches!(d.state, BearAiState::Aggro { .. })
        {
            bear_ai::on_hit_by_player(&mut d, slot);
        }
        let ipos = (pos.x.floor() as i32, pos.y.floor() as i32, pos.z.floor() as i32);
        let effect = {
            let Ok(mut d) = ecs.get::<&mut BearData>(id) else { continue };
            // A polar bear keeps only its hit memory: no food scan (a polar
            // bear raids no crops or chests).
            if bear_kind == MobType::PolarBear && !matches!(d.state, BearAiState::Aggro { .. }) {
                continue;
            }
            bear_ai::tick(&mut d, world, ipos, tick)
        };
        let state = ecs.get::<&BearData>(id).ok().map(|d| d.state);
        match state {
            // Walk toward the smelled food while hunting it down.
            Some(BearAiState::SmellFood { target, .. }) => {
                let dir = Vec3::new(
                    target.0 as f32 + 0.5 - pos.x,
                    0.0,
                    target.2 as f32 + 0.5 - pos.z,
                )
                .normalize_or_zero();
                if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                    v.0.x = dir.x * speed;
                    v.0.z = dir.z * speed;
                }
                set_facing(ecs, id, dir);
            }
            // Task 13 — hit by a player: charge the attacker (falling back
            // to nearest if they're gone). Bear/Hyena `on_hit_by_player`
            // was dead code before this wave — nothing ever called it, so
            // hitting either species did nothing.
            // Playtest 12-01 (owner: bears only fight back) — only that player:
            // one who is not there (left, dead, spawn-protected) is not replaced
            // by the nearest; the bear holds still and still remembers them for
            // what is left of its 30 s.
            Some(BearAiState::Aggro { attacker_pidx, .. }) => {
                match player_positions.get(attacker_pidx).filter(|p| **p != ABSENT_PLAYER) {
                    Some(&t) => {
                        let (vel, dir) = close_on(ecs, id, bear_kind, pos, t, speed);
                        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                            v.0.x = vel.x;
                            v.0.z = vel.z;
                        }
                        set_facing(ecs, id, dir);
                    }
                    None => {
                        if let Ok(mut v) = ecs.get::<&mut Velocity>(id) {
                            v.0.x = 0.0;
                            v.0.z = 0.0;
                        }
                    }
                }
            }
            _ => {}
        }
        match effect {
            BearTickEffect::ConsumeCrop { pos } => {
                effects.push(BearWorldEffect::ConsumeCrop { x: pos.0, y: pos.1, z: pos.2 });
            }
            BearTickEffect::RaidChestOnce { pos } => {
                effects.push(BearWorldEffect::RaidChest { x: pos.0, y: pos.1, z: pos.2 });
            }
            BearTickEffect::None => {}
        }
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bee_ai::BeeData;
    use crate::entity::Flying;
    use crate::goat_ai::{GoatAiState, GoatData};
    use crate::mob_ai::MobAi;
    use crate::rabbit_ai::{RabbitAiState, RabbitData};

    fn spawn_rabbit(ecs: &mut hecs::World, pos: Vec3, data: RabbitData) -> hecs::Entity {
        ecs.spawn((
            Position(pos),
            Velocity(Vec3::ZERO),
            OnGround(true),
            MobKind(MobType::Rabbit),
            MobAi::new(),
            data,
        ))
    }

    fn spawn_goat(ecs: &mut hecs::World, pos: Vec3, data: GoatData) -> hecs::Entity {
        ecs.spawn((
            Position(pos),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Goat),
            MobAi::new(),
            data,
        ))
    }

    #[test]
    fn rabbit_hops_periodically_when_undisturbed() {
        let mut ecs = hecs::World::new();
        let id = spawn_rabbit(&mut ecs, Vec3::new(0.0, 64.0, 0.0), RabbitData::new());
        let players = vec![Vec3::new(500.0, 64.0, 500.0)]; // far away
        let mut hop_ticks = 0;
        for t in 0..200 {
            ecs.get::<&mut Velocity>(id).unwrap().0 = Vec3::ZERO;
            dispatch_rabbits(&mut ecs, &players, t);
            let v = ecs.get::<&Velocity>(id).unwrap().0;
            if v.y > 0.0 {
                hop_ticks += 1;
            }
        }
        assert_eq!(hop_ticks, 6, "rabbit should hop six times in 200 ticks");
    }

    #[test]
    fn rabbit_flees_directly_away_from_close_player() {
        let mut ecs = hecs::World::new();
        // Rabbit at origin, player 2 blocks east (inside FLEE_DISTANCE).
        let id = spawn_rabbit(&mut ecs, Vec3::new(0.0, 64.0, 0.0), RabbitData::new());
        let players = vec![Vec3::new(2.0, 64.0, 0.0)];
        dispatch_rabbits(&mut ecs, &players, 10);
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x < 0.0, "rabbit should flee west (−x) from a player to its east, got vx={}", v.x);
    }

    #[test]
    fn fleeing_rabbit_keeps_bouncing_along_the_ground_without_flying_upwards() {
        use crate::block::{self, BlockRegistry};
        use crate::entity::{self, OnGround};
        let registry = BlockRegistry::new();
        let mut world = crate::world::World::new();
        for x in -32..=32 {
            for z in -3..=3 {
                world.set_block(x, 63, z, block::STONE);
            }
        }

        // Check both a stationary threat and a player who keeps pace with a
        // rabbit trying to flee. The latter keeps its flee action active.
        for following in [false, true] {
            let mut ecs = hecs::World::new();
            let start = Vec3::new(0.5, 64.0, 0.5);
            let id = entity::spawn_mob(&mut ecs, MobType::Rabbit, start);
            entity::tick_entities(&mut ecs, &world, &registry);
            assert!(ecs.get::<&OnGround>(id).unwrap().0);
            let mut peak = start.y;
            let mut relaunched_in_air = false;
            let ticks = if following { 80 } else { 28 };
            for tick in 1..=ticks {
                let pos = ecs.get::<&Position>(id).unwrap().0;
                let player = Vec3::new(if following { pos.x + 2.0 } else { 2.5 }, start.y, start.z);
                let players = [player];
                crate::mob_ai::tick_mob_ai_with_targets(&mut ecs, &world, &registry, &players, &players);
                let grounded = ecs.get::<&OnGround>(id).unwrap().0;
                let vy = ecs.get::<&Velocity>(id).unwrap().0.y;
                dispatch_rabbits(&mut ecs, &players, tick);
                relaunched_in_air |= !grounded && ecs.get::<&Velocity>(id).unwrap().0.y != vy;
                entity::tick_entities(&mut ecs, &world, &registry);
                peak = peak.max(ecs.get::<&Position>(id).unwrap().0.y);
            }
            let end = ecs.get::<&Position>(id).unwrap().0;
            assert!(peak > start.y + 0.2 && peak < start.y + 0.65, "a fleeing rabbit should make small hops; height above floor: {} (following: {following})", peak - start.y);
            assert!(!relaunched_in_air, "a fleeing rabbit must never renew its vertical impulse in mid-air");
            let min_escape = if following { 15.0 } else { 5.9 };
            assert!(start.x - end.x > min_escape, "rabbit failed to escape horizontally, ended at {end:?}");
        }
    }

    #[test]
    fn periodic_idle_hop_never_relaunches_a_falling_rabbit() {
        let mut ecs = hecs::World::new();
        let id = crate::entity::spawn_mob(&mut ecs, MobType::Rabbit, Vec3::new(0.5, 70.0, 0.5));
        ecs.get::<&mut Velocity>(id).unwrap().0.y = -0.2;
        dispatch_rabbits(&mut ecs, &[], crate::rabbit_ai::HOP_PERIOD_TICKS);
        assert_eq!(ecs.get::<&Velocity>(id).unwrap().0.y, -0.2);
    }

    #[test]
    fn rabbit_in_generic_flee_is_not_overridden() {
        // A rabbit already bolting from a ranged hit (generic Flee) must keep
        // its generic velocity — dispatch yields.
        let mut ecs = hecs::World::new();
        let id = spawn_rabbit(&mut ecs, Vec3::new(0.0, 64.0, 0.0), RabbitData::new());
        // Force the generic reactive state + a sentinel velocity.
        {
            let mut ai = ecs.get::<&mut MobAi>(id).unwrap();
            ai.state = AiState::Flee { timer: 30 };
        }
        ecs.get::<&mut Velocity>(id).unwrap().0 = Vec3::new(0.42, 0.0, 0.0);
        let players = vec![Vec3::new(1.0, 64.0, 0.0)]; // close — would normally flee-override
        dispatch_rabbits(&mut ecs, &players, 0);
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert_eq!(v.x, 0.42, "generic Flee velocity must be left untouched");
    }

    #[test]
    fn goat_charge_state_drives_velocity_toward_target() {
        let mut ecs = hecs::World::new();
        let data = GoatData {
            state: GoatAiState::Charge { target_id: 0, until_tick: 1_000 },
            last_retarget_tick: 0,
            wander_target: None,
        };
        let id = spawn_goat(&mut ecs, Vec3::new(0.0, 64.0, 0.0), data);
        let players = vec![Vec3::new(5.0, 64.0, 0.0)]; // target due east
        let impacts = dispatch_goats(&mut ecs, &players, 10);
        assert!(impacts.is_empty(), "mid-charge produces no impact yet");
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x > 0.0, "charging goat should move toward the +x target, got vx={}", v.x);
    }

    #[test]
    fn goat_impact_tick_emits_gore_for_player_in_reach() {
        let mut ecs = hecs::World::new();
        // until_tick == current tick → impact resolves this tick.
        let data = GoatData {
            state: GoatAiState::Charge { target_id: 0, until_tick: 50 },
            last_retarget_tick: 0,
            wander_target: None,
        };
        let _id = spawn_goat(&mut ecs, Vec3::new(0.0, 64.0, 0.0), data);
        let players = vec![Vec3::new(1.0, 64.0, 0.0)]; // within GOAT_IMPACT_REACH
        let impacts = dispatch_goats(&mut ecs, &players, 50);
        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].target_slot, 0);
    }

    #[test]
    fn tether_stops_a_charge_before_impact() {
        let mut ecs = hecs::World::new();
        let data = GoatData { state: GoatAiState::Charge { target_id: 0, until_tick: 50 }, ..Default::default() };
        let goat = spawn_goat(&mut ecs, Vec3::ZERO, data);
        ecs.insert_one(goat, crate::tether::Tethered { target: crate::tether::TetherTarget::Player(0) }).unwrap();
        for tick in 50..400 {
            assert!(dispatch_goats(&mut ecs, &[Vec3::X], tick).is_empty());
            assert!(!matches!(ecs.get::<&GoatData>(goat).unwrap().state, GoatAiState::Charge { .. }));
        }
    }

    #[test]
    fn goat_impact_misses_a_dodged_player() {
        let mut ecs = hecs::World::new();
        let data = GoatData {
            state: GoatAiState::Charge { target_id: 0, until_tick: 50 },
            last_retarget_tick: 0,
            wander_target: None,
        };
        let _id = spawn_goat(&mut ecs, Vec3::new(0.0, 64.0, 0.0), data);
        let players = vec![Vec3::new(20.0, 64.0, 0.0)]; // dodged well out of reach
        let impacts = dispatch_goats(&mut ecs, &players, 50);
        assert!(impacts.is_empty(), "a player who side-stepped the charge takes no gore");
    }

    #[test]
    fn no_species_entities_is_a_cheap_noop() {
        let mut ecs = hecs::World::new();
        // A lone cow — neither dispatcher should touch it.
        let id = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::new(0.1, 0.0, 0.1)),
            MobKind(MobType::Cow),
            MobAi::new(),
        ));
        let players = vec![Vec3::new(1.0, 64.0, 0.0)];
        dispatch_rabbits(&mut ecs, &players, 5);
        let impacts = dispatch_goats(&mut ecs, &players, 5);
        assert!(impacts.is_empty());
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert_eq!(v, Vec3::new(0.1, 0.0, 0.1), "cow velocity untouched");
    }

    fn spawn_bee(ecs: &mut hecs::World, pos: Vec3, data: BeeData) -> hecs::Entity {
        ecs.spawn((
            Position(pos),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Bee),
            MobAi::new(),
            data,
            Flying,
        ))
    }

    #[test]
    fn bee_drifts_with_horizontal_and_vertical_motion() {
        let mut ecs = hecs::World::new();
        let id = spawn_bee(&mut ecs, Vec3::new(0.0, 64.0, 0.0), BeeData::new());
        let mut saw_vertical = false;
        let mut saw_horizontal = false;
        for t in 0..200 {
            let _ = dispatch_bees(&mut ecs, &[], t);
            let v = ecs.get::<&Velocity>(id).unwrap().0;
            if v.y.abs() > 1e-4 {
                saw_vertical = true;
            }
            if v.x.abs() > 1e-4 || v.z.abs() > 1e-4 {
                saw_horizontal = true;
            }
        }
        assert!(saw_vertical, "a flying bee should bob up and down");
        assert!(saw_horizontal, "a flying bee should drift horizontally");
    }

    #[test]
    fn bee_with_distant_hive_heads_home() {
        let mut ecs = hecs::World::new();
        // Bee 50 blocks from its hive → ReturnToHive → flies toward +x.
        let id = spawn_bee(
            &mut ecs,
            Vec3::new(0.0, 64.0, 0.0),
            BeeData::with_home_hive((50, 64, 0)),
        );
        let _ = dispatch_bees(&mut ecs, &[], 10);
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x > 0.0, "bee should fly toward its hive at +x, got vx={}", v.x);
    }

    #[test]
    fn struck_bee_stings_its_attacker_in_range() {
        use crate::combat::LastAttacker;
        let mut ecs = hecs::World::new();
        // Bee at origin carrying a LastAttacker(0); player 0 is 2 blocks away,
        // inside the sting trigger.
        let id = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Bee),
            MobAi::new(),
            BeeData::new(),
            Flying,
            LastAttacker(crate::combat::Attacker::Local(0)),
        ));
        let players = vec![Vec3::new(2.0, 64.0, 0.0)];
        let mut stung = false;
        for t in 0..150 {
            for s in dispatch_bees(&mut ecs, &players, t) {
                if s.target_slot == 0 && s.bee == id {
                    stung = true;
                }
            }
            if stung {
                break;
            }
        }
        assert!(stung, "a struck bee with its attacker in range should land a sting");
    }

    #[test]
    fn rabbit_data_round_trips_to_idle_between_hops() {
        // Sanity: dispatching writes the advanced RabbitData back so the next
        // tick sees the updated hop clock (not a frozen state).
        let mut ecs = hecs::World::new();
        let id = spawn_rabbit(&mut ecs, Vec3::new(0.0, 64.0, 0.0), RabbitData::new());
        let players = vec![Vec3::new(500.0, 64.0, 500.0)];
        // Tick 30 fires the first hop (HOP_PERIOD_TICKS); state becomes Hop.
        dispatch_rabbits(&mut ecs, &players, 30);
        let d = *ecs.get::<&RabbitData>(id).unwrap();
        assert_eq!(d.last_hop_tick, 30);
        assert!(matches!(d.state, RabbitAiState::Hop));
    }

    // --- Animals Wave 2 dispatchers ------------------------------------

    #[test]
    fn dispatch_horses_wanders_free_horse_but_skips_ridden() {
        let mut ecs = hecs::World::new();
        let free = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Horse),
            MobAi::new(),
            crate::horse_ai::HorseData::new(),
        ));
        let ridden = ecs.spawn((
            Position(Vec3::new(40.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Horse),
            MobAi::new(),
            crate::horse_ai::HorseData::new(),
            crate::entity::Ridden,
        ));
        let mut free_moved = false;
        for t in 0..500 {
            dispatch_horses(&mut ecs, t);
            if ecs.get::<&Velocity>(free).unwrap().0.length_squared() > 1e-6 {
                free_moved = true;
            }
            assert_eq!(
                ecs.get::<&Velocity>(ridden).unwrap().0,
                Vec3::ZERO,
                "a ridden horse must not be wandered by the dispatcher (the rider steers)"
            );
        }
        assert!(free_moved, "a free horse should herd-wander");
    }

    #[test]
    fn dispatch_horses_wanders_the_whole_family_donkey_and_mule() {
        // Donkey + Mule share the horse herd-wander (they get HorseData on spawn
        // via is_horse_family). A free one should amble; mounting is separate.
        let mut ecs = hecs::World::new();
        let donkey = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Donkey),
            MobAi::new(),
            crate::horse_ai::HorseData::new(),
        ));
        let mule = ecs.spawn((
            Position(Vec3::new(80.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Mule),
            MobAi::new(),
            crate::horse_ai::HorseData::new(),
        ));
        let (mut donkey_moved, mut mule_moved) = (false, false);
        for t in 0..500 {
            dispatch_horses(&mut ecs, t);
            if ecs.get::<&Velocity>(donkey).unwrap().0.length_squared() > 1e-6 {
                donkey_moved = true;
            }
            if ecs.get::<&Velocity>(mule).unwrap().0.length_squared() > 1e-6 {
                mule_moved = true;
            }
        }
        assert!(donkey_moved, "a free donkey should herd-wander like a horse");
        assert!(mule_moved, "a free mule should herd-wander like a horse");
    }

    #[test]
    fn horse_family_is_horse_donkey_mule_not_nostrich() {
        use crate::mob::is_horse_family;
        assert!(is_horse_family(MobType::Horse));
        assert!(is_horse_family(MobType::Donkey));
        assert!(is_horse_family(MobType::Mule));
        assert!(!is_horse_family(MobType::Nostrich), "Nostrich rides but isn't horse-family");
        assert!(!is_horse_family(MobType::Cow));
    }

    #[test]
    fn dispatch_squids_suffocate_on_dry_land() {
        let mut ecs = hecs::World::new();
        let world = crate::world::World::new(); // empty → is_water is false everywhere
        let id = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Squid),
            MobAi::new(),
            crate::squid_ai::SquidData::new(),
            crate::combat::Health::new(10.0),
        ));
        let start = (*ecs.get::<&crate::combat::Health>(id).unwrap()).current;
        for t in 0..220 {
            dispatch_squids(&mut ecs, &world, t);
        }
        let end = (*ecs.get::<&crate::combat::Health>(id).unwrap()).current;
        assert!(end < start, "a stranded squid should suffocate (start {start}, end {end})");
    }

    #[test]
    fn dispatch_hyenas_hunt_at_night_laze_by_day() {
        use crate::hyena_ai::{HyenaAiState, HyenaData};
        let mut ecs = hecs::World::new();
        let id = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Hyena),
            HyenaData::new(),
        ));
        let players = vec![Vec3::new(6.0, 64.0, 0.0)]; // player to the +x
        // Night (t=22000 is outside the [4500,19500] day band) → Hunt the player.
        dispatch_hyenas(&mut ecs, &players, 22000);
        assert!(matches!(ecs.get::<&HyenaData>(id).unwrap().state, HyenaAiState::Hunt));
        assert!(ecs.get::<&Velocity>(id).unwrap().0.x > 0.0, "night hyena hunts toward the player");
        // Day (t=12000) → Lazy.
        dispatch_hyenas(&mut ecs, &players, 12000);
        assert!(matches!(ecs.get::<&HyenaData>(id).unwrap().state, HyenaAiState::Lazy));
    }

    #[test]
    fn dispatch_hyenas_aggro_chases_the_attacker_not_the_nearer_player() {
        // Task 13 — a hyena hit by player 1 must charge player 1, even
        // though player 0 is closer. This is the behaviour that
        // distinguishes Aggro (revenge on a specific attacker) from the
        // generic Hunt state (which just goes for whoever is nearest).
        use crate::hyena_ai::{HyenaAiState, HyenaData};
        let mut ecs = hecs::World::new();
        let mut data = HyenaData::new();
        data.state = HyenaAiState::Aggro { ticks_remaining: 50, attacker_pidx: 1 };
        let id = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Hyena),
            data,
        ));
        // Player 0 is close on +x; player 1 (the attacker) is far on -x.
        let players = vec![Vec3::new(2.0, 64.0, 0.0), Vec3::new(-10.0, 64.0, 0.0)];
        dispatch_hyenas(&mut ecs, &players, 12000); // daytime — Aggro must still chase.
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x < 0.0, "aggro'd hyena should chase the attacker (-x), got vx={}", v.x);
        // Aggro persists (doesn't revert to Lazy mid-window even by day).
        assert!(matches!(ecs.get::<&HyenaData>(id).unwrap().state, HyenaAiState::Aggro { .. }));
    }

    #[test]
    fn dispatch_hyenas_aggro_falls_back_to_nearest_when_attacker_slot_gone() {
        // If the attacker's slot index is out of range (disconnected),
        // the hyena should still have somewhere to go rather than freezing.
        use crate::hyena_ai::{HyenaAiState, HyenaData};
        let mut ecs = hecs::World::new();
        let mut data = HyenaData::new();
        data.state = HyenaAiState::Aggro { ticks_remaining: 50, attacker_pidx: 5 };
        let id = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Hyena),
            data,
        ));
        let players = vec![Vec3::new(-4.0, 64.0, 0.0)]; // only slot 0 exists
        dispatch_hyenas(&mut ecs, &players, 12000);
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x < 0.0, "should fall back to the only available player");
    }

    /// Playtest 12-01 (owner): a bear only fights back. One angry with a
    /// player who is not there (left, died) does not turn on whoever is
    /// nearest: it holds still.
    #[test]
    fn an_angry_bear_whose_attacker_has_gone_does_not_turn_on_another_player() {
        use crate::bear_ai::{BearAiState, BearData};
        for kind in [MobType::Bear, MobType::PolarBear] {
            let mut ecs = hecs::World::new();
            let world = crate::world::World::new();
            let mut data = BearData::new();
            data.state = BearAiState::Aggro { ticks_remaining: 100, attacker_pidx: 1 };
            let id = ecs.spawn((Position(Vec3::new(0.0, 64.0, 0.0)), Velocity(Vec3::ZERO), MobKind(kind), data));
            let players = vec![Vec3::new(4.0, 64.0, 0.0), ABSENT_PLAYER];
            let _ = dispatch_bears(&mut ecs, &world, &players, 1);
            let v = ecs.get::<&Velocity>(id).unwrap().0;
            assert_eq!(v.x, 0.0, "the {kind:?} went for player 0, who never hit it");
        }
    }

    /// Playtest 12-01 (owner): a bear also fights a player within 6 blocks of
    /// its cub (a bear with `Baby`; none are born yet, so this waits on cubs).
    #[test]
    fn a_bear_defends_its_cub_from_a_player_within_six_blocks() {
        use crate::bear_ai::{BearAiState, BearData};
        for kind in [MobType::Bear, MobType::PolarBear] {
            for (dist, angry) in [(5.0_f32, true), (7.0, false)] {
                let mut ecs = hecs::World::new();
                let world = crate::world::World::new();
                let bear = ecs.spawn((Position(Vec3::new(0.0, 64.0, 0.0)), Velocity(Vec3::ZERO), MobKind(kind), BearData::new()));
                let cub_at = Vec3::new(4.0, 64.0, 0.0);
                let cub = ecs.spawn((
                    Position(cub_at),
                    Velocity(Vec3::ZERO),
                    MobKind(kind),
                    BearData::new(),
                    crate::breeding::Baby { adult_at_tick: u64::MAX },
                ));
                let players = vec![cub_at + Vec3::new(dist, 0.0, 0.0)];
                let _ = dispatch_bears(&mut ecs, &world, &players, 1);
                let state = ecs.get::<&BearData>(bear).unwrap().state;
                assert_eq!(
                    matches!(state, BearAiState::Aggro { attacker_pidx: 0, .. }),
                    angry,
                    "a player {dist} blocks from the {kind:?} cub: bear {state:?}",
                );
                assert!(
                    !matches!(ecs.get::<&BearData>(cub).unwrap().state, BearAiState::Aggro { .. }),
                    "the cub itself picks no fight",
                );
            }
        }
    }

    /// Playtest 12-01 (owner, after P2): a polar bear has no appetite for crops
    /// or chests (it keeps to its hit memory), so a ripe crop at its feet is left.
    #[test]
    fn a_polar_bear_does_not_raid_crops() {
        let mut ecs = hecs::World::new();
        let mut world = crate::world::World::new();
        world.set_block(0, 64, 0, crate::block::WHEAT_STAGE_3);
        let _polar = crate::entity::spawn_mob(&mut ecs, MobType::PolarBear, Vec3::new(0.5, 64.0, 0.5));
        for t in 0..300 {
            for eff in dispatch_bears(&mut ecs, &world, &[], t) {
                assert!(!matches!(eff, BearWorldEffect::ConsumeCrop { .. }), "a polar bear ate a crop");
            }
        }
    }

    #[test]
    fn dispatch_bears_aggro_charges_the_attacker() {
        // Task 13 — a bear hit by a player must charge them, not sit idle
        // (no food nearby to smell, so before this fix it did nothing). A
        // polar bear too (owner, after P2).
        use crate::bear_ai::{BearAiState, BearData};
        for kind in [MobType::Bear, MobType::PolarBear] {
            let mut ecs = hecs::World::new();
            let world = crate::world::World::new();
            let mut data = BearData::new();
            data.state = BearAiState::Aggro { ticks_remaining: 100, attacker_pidx: 0 };
            let id = ecs.spawn((
                Position(Vec3::new(0.0, 64.0, 0.0)),
                Velocity(Vec3::ZERO),
                MobKind(kind),
                data,
            ));
            let players = vec![Vec3::new(8.0, 64.0, 0.0)];
            let _ = dispatch_bears(&mut ecs, &world, &players, 1);
            let v = ecs.get::<&Velocity>(id).unwrap().0;
            assert!(v.x > 0.0, "aggro'd {kind:?} should charge toward the attacker, got vx={}", v.x);
        }
    }

    #[test]
    fn dispatch_bears_eat_a_ripe_crop_underfoot() {
        let mut ecs = hecs::World::new();
        let mut world = crate::world::World::new();
        world.set_block(0, 64, 0, crate::block::WHEAT_STAGE_3); // a ripe crop at the bear's feet
        let _bear = ecs.spawn((
            Position(Vec3::new(0.5, 64.0, 0.5)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Bear),
            crate::bear_ai::BearData::new(),
        ));
        let mut consumed = false;
        let no_players: Vec<Vec3> = Vec::new();
        for t in 0..300 {
            for eff in dispatch_bears(&mut ecs, &world, &no_players, t) {
                if matches!(eff, BearWorldEffect::ConsumeCrop { .. }) {
                    consumed = true;
                }
            }
            if consumed {
                break;
            }
        }
        assert!(consumed, "a bear standing on a ripe crop should eventually eat it");
    }

    // --- Aquatic wave: Shark ---------------------------------------------

    #[test]
    fn shark_bites_a_player_who_is_in_water_and_in_reach() {
        let mut ecs = hecs::World::new();
        let mut world = crate::world::World::new();
        world.set_block(0, 64, 0, crate::block::WATER);
        world.set_block(1, 64, 0, crate::block::WATER); // the player's cell is water
        let _shark = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Shark),
        ));
        let players = vec![Vec3::new(1.0, 64.0, 0.0)]; // ~1 block away, in water
        let bites = dispatch_sharks(&mut ecs, &world, &players, 10);
        assert_eq!(bites.len(), 1, "shark should bite a swimming player in reach");
        assert_eq!(bites[0].target_slot, 0);
    }

    #[test]
    fn shark_leaves_a_player_on_dry_land_alone() {
        let mut ecs = hecs::World::new();
        let world = crate::world::World::new(); // no water anywhere
        ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Shark),
        ));
        let players = vec![Vec3::new(1.0, 64.0, 0.0)]; // adjacent but NOT in water
        let bites = dispatch_sharks(&mut ecs, &world, &players, 10);
        assert!(bites.is_empty(), "stand on shore / in a boat and you're safe from sharks");
    }

    // --- Companions: follow dispatch --------------------------------------

    #[test]
    fn tamed_cat_follows_its_owner_untamed_stays_put() {
        use crate::companion::CompanionData;
        let mut ecs = hecs::World::new();
        // Tamed cat owned by player 0, 10 blocks east of the owner.
        let mut owned = CompanionData::untamed();
        owned.ownership.owner_pubkey = "local-player-0".to_string();
        let cat = ecs.spawn((
            Position(Vec3::new(10.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Cat),
            MobAi::new(),
            owned,
        ));
        // An untamed cat that must NOT be dragged anywhere.
        let wild = ecs.spawn((
            Position(Vec3::new(10.0, 64.0, 20.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Cat),
            MobAi::new(),
            CompanionData::untamed(),
        ));
        let players = vec![Vec3::new(0.0, 64.0, 0.0)]; // owner at origin
        dispatch_companions(&mut ecs, &crate::tameable::OwnerBodies { positions: &players, local_slots: &[0], remote_owners: &[] }, &[0.0], 5);
        let v = ecs.get::<&Velocity>(cat).unwrap().0;
        assert!(v.x < 0.0, "tamed cat should walk toward its owner at −x, got vx={}", v.x);
        let wv = ecs.get::<&Velocity>(wild).unwrap().0;
        assert_eq!(wv, Vec3::ZERO, "an untamed cat is not dispatched to follow");
    }

    /// MP-D2b — a joiner's pet (owner key = its npub) follows that joiner's
    /// body, which a lending host lists at the joiner's server slot.
    #[test]
    fn a_joiners_pet_follows_the_joiners_body() {
        use crate::companion::CompanionData;
        let mut ecs = hecs::World::new();
        let mut owned = CompanionData::untamed();
        owned.ownership.owner_pubkey = "npub1joiner".to_string();
        let cat = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Cat),
            MobAi::new(),
            owned,
        ));
        // Slot 0 (the host) to the -x; the joiner at slot 1 to the +x.
        let bodies = [Vec3::new(-10.0, 64.0, 0.0), Vec3::new(10.0, 64.0, 0.0)];
        dispatch_companions(&mut ecs, &crate::tameable::OwnerBodies { positions: &bodies, local_slots: &[0], remote_owners: &[("npub1joiner".to_string(), 1)] }, &[0.0, 0.0], 5);
        let v = ecs.get::<&Velocity>(cat).unwrap().0;
        assert!(v.x > 0.0, "the cat walks to its owner at slot 1 (+x), got vx={}", v.x);
    }

    /// MP-D2b — a slot with no body (`ABSENT_PLAYER`) is never anyone's
    /// nearest target, even for an AI that measures horizontal distance only
    /// and stands at the world's origin; a Bear or Hyena whose attacker has
    /// left falls back to the nearest body instead of charging off after it.
    #[test]
    fn an_absent_slot_is_never_the_nearest_target() {
        let at_origin = Vec3::new(0.0, 64.0, 0.0);
        let bodies = [ABSENT_PLAYER, Vec3::new(30.0, 64.0, 30.0)];
        assert_eq!(nearest_player_indexed(at_origin, &bodies).map(|t| t.0), Some(1));
        assert_eq!(nearest_player(at_origin, &bodies), Some((30.0, 64.0, 30.0)));
        assert_eq!(attacker_or_nearest_player(at_origin, &bodies, 0), Some((30.0, 64.0, 30.0)));
    }

    /// MP-D2b — a pet whose joiner owner has left (its slot holds
    /// `ABSENT_PLAYER`) has no owner to walk to: it is not dragged off.
    #[test]
    fn a_departed_joiners_pet_is_not_dragged_after_the_absent_slot() {
        use crate::companion::CompanionData;
        let mut ecs = hecs::World::new();
        let mut owned = CompanionData::untamed();
        owned.ownership.owner_pubkey = "npub1gone".to_string();
        let cat = ecs.spawn((
            Position(Vec3::new(0.0, 64.0, 0.0)),
            Velocity(Vec3::ZERO),
            MobKind(MobType::Cat),
            MobAi::new(),
            owned,
        ));
        let bodies = [Vec3::new(-10.0, 64.0, 0.0), ABSENT_PLAYER];
        let owners = crate::tameable::OwnerBodies {
            positions: &bodies,
            local_slots: &[0],
            remote_owners: &[("npub1gone".to_string(), 1)],
        };
        assert_eq!(owners.position_of("npub1gone"), None);
        dispatch_companions(&mut ecs, &crate::tameable::OwnerBodies { positions: &bodies, local_slots: &[0], remote_owners: &[("npub1gone".to_string(), 1)] }, &[0.0, 0.0], 5);
        let v = ecs.get::<&Velocity>(cat).unwrap().0;
        assert!(v.x <= 0.0 && v.x.abs() < 1.0, "no pull toward the absent slot, got vx={}", v.x);
        assert!(v.z.abs() < 1.0);
    }

    #[test]
    fn stay_state_holds_position_despite_distant_owner() {
        let mut ecs = hecs::World::new();
        let cat = crate::entity::spawn_mob(&mut ecs, MobType::Cat, Vec3::new(0.0, 64.0, 0.0));
        {
            let mut d = ecs.get::<&mut crate::companion::CompanionData>(cat).unwrap();
            d.ownership.owner_pubkey = "local-player-0".into();
            d.state = crate::companion::CompanionState::Stay;
        }
        dispatch_companions(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(10.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, &[0.0], 0);
        let v = ecs.get::<&crate::entity::Velocity>(cat).unwrap();
        assert_eq!((v.0.x, v.0.z), (0.0, 0.0), "Stay must not chase the owner");
    }

    #[test]
    fn perch_pins_parrot_to_owner_shoulder() {
        let mut ecs = hecs::World::new();
        let parrot = crate::entity::spawn_mob(&mut ecs, MobType::Parrot, Vec3::new(5.0, 64.0, 5.0));
        {
            let mut d = ecs.get::<&mut crate::companion::CompanionData>(parrot).unwrap();
            d.ownership.owner_pubkey = "local-player-0".into();
            d.state = crate::companion::CompanionState::Perch;
        }
        let owner = Vec3::new(20.0, 70.0, 20.0);
        let yaw = 1.2345_f32; // arbitrary non-zero yaw — exercises the rotation
        dispatch_companions(&mut ecs, &crate::tameable::OwnerBodies { positions: &[owner], local_slots: &[0], remote_owners: &[] }, &[yaw], 0);
        let p = ecs.get::<&crate::entity::Position>(parrot).unwrap();
        assert!((p.0 - (owner + crate::companion::shoulder_offset(0, yaw))).length() < 0.01);
    }

    /// Playtest 2026-12-14 — a parrot on the shoulder overlaps its owner every tick, so the
    /// push out of a mob's box slid the owner left for as long as it sat there. It moves
    /// nobody: not its owner at any heading, nor somebody standing in its box. Off the
    /// shoulder it is a mob like any other.
    #[test]
    fn a_parrot_on_the_shoulder_pushes_nobody_at_any_heading() {
        use crate::companion::{CompanionData, CompanionState};
        let (world, reg) = (crate::world::World::new(), crate::block::BlockRegistry::new());
        for n in 0..16 {
            let yaw = std::f32::consts::TAU * n as f32 / 16.0;
            let mut ecs = hecs::World::new();
            let parrot = crate::entity::spawn_mob(&mut ecs, MobType::Parrot, Vec3::ZERO);
            {
                let mut d = ecs.get::<&mut CompanionData>(parrot).unwrap();
                d.ownership.owner_pubkey = "local-player-0".into();
                d.state = CompanionState::Perch;
            }
            let start = Vec3::new(20.0, 70.0, 20.0);
            let (mut at, mut vel) = (start, Vec3::ZERO);
            for tick in 0..100 {
                let owners = crate::tameable::OwnerBodies { positions: &[at], local_slots: &[0], remote_owners: &[] };
                dispatch_companions(&mut ecs, &owners, &[yaw], tick);
                crate::entity::push_player_from_entities(&ecs, &world, &reg, &mut at, &mut vel);
            }
            assert_eq!(at, start, "heading {yaw}: the owner stays put");
            let perch = ecs.get::<&Position>(parrot).unwrap().0;
            let friend = Vec3::new(perch.x + 0.1, 70.0, perch.z);
            let (mut beside, mut v) = (friend, Vec3::ZERO);
            crate::entity::push_player_from_entities(&ecs, &world, &reg, &mut beside, &mut v);
            assert_eq!(beside, friend, "nor is anyone else pushed");
            ecs.get::<&mut CompanionData>(parrot).unwrap().state = CompanionState::Follow;
            crate::entity::push_player_from_entities(&ecs, &world, &reg, &mut at, &mut vel);
            assert_ne!(at, start, "a parrot that isn't perched still has a body");
        }
    }

    #[test]
    fn flying_follower_gets_vertical_drive() {
        let mut ecs = hecs::World::new();
        let parrot = crate::entity::spawn_mob(&mut ecs, MobType::Parrot, Vec3::new(0.0, 64.0, 0.0));
        {
            let mut d = ecs.get::<&mut crate::companion::CompanionData>(parrot).unwrap();
            d.ownership.owner_pubkey = "local-player-0".into();
        }
        dispatch_companions(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(10.0, 70.0, 0.0)], local_slots: &[0], remote_owners: &[] }, &[0.0], 0);
        let v = ecs.get::<&crate::entity::Velocity>(parrot).unwrap();
        assert!(v.0.y > 0.0, "flying follower should climb toward a higher owner");
    }

    // --- Nostrich dispatcher (wave-hardening backlog, 2026-07-11) --------

    fn spawn_tamed_nostrich(
        ecs: &mut hecs::World,
        pos: Vec3,
        state: crate::nostrich::NostrichAiState,
    ) -> hecs::Entity {
        let id = crate::entity::spawn_mob(&mut *ecs, MobType::Nostrich, pos);
        {
            let mut d = ecs.get::<&mut crate::nostrich::NostrichData>(id).unwrap();
            d.ownership.owner_pubkey = "local-player-0".into();
            d.state = state;
        }
        id
    }

    #[test]
    fn nostrich_follow_steers_toward_owner_and_halts_close() {
        use crate::nostrich::NostrichAiState;
        let mut ecs = hecs::World::new();
        let id = spawn_tamed_nostrich(
            &mut ecs, Vec3::new(0.0, 64.0, 0.0), NostrichAiState::Follow,
        );

        // Owner beyond the halt guard → steer toward them (+x).
        dispatch_nostriches(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(10.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, 10);
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x > 0.0, "Follow must steer toward the owner, got {v:?}");

        // Owner within FOLLOW_MIN_DISTANCE → halt (anti-oscillation guard).
        dispatch_nostriches(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(2.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, 11);
        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(
            v.x == 0.0 && v.z == 0.0,
            "close enough: halt, don't orbit the owner, got {v:?}"
        );
    }

    #[test]
    fn nostrich_sit_parks_regardless_of_owner_distance() {
        use crate::nostrich::NostrichAiState;
        let mut ecs = hecs::World::new();
        let id = spawn_tamed_nostrich(
            &mut ecs, Vec3::new(0.0, 64.0, 0.0), NostrichAiState::Sit,
        );
        ecs.get::<&mut Velocity>(id).unwrap().0 = Vec3::new(0.4, 0.0, 0.4);

        dispatch_nostriches(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(30.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, 10);

        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert!(v.x == 0.0 && v.z == 0.0, "Sit means stay put, got {v:?}");
        let d = ecs.get::<&crate::nostrich::NostrichData>(id).unwrap();
        assert_eq!(d.state, NostrichAiState::Sit, "Sit is sticky until toggled");
    }

    #[test]
    fn nostrich_tamed_idle_promotes_to_follow_and_writes_back() {
        use crate::nostrich::NostrichAiState;
        let mut ecs = hecs::World::new();
        let id = spawn_tamed_nostrich(
            &mut ecs, Vec3::new(0.0, 64.0, 0.0), NostrichAiState::Idle,
        );

        dispatch_nostriches(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(6.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, 10);

        let d = ecs.get::<&crate::nostrich::NostrichData>(id).unwrap();
        assert_eq!(
            d.state,
            NostrichAiState::Follow,
            "advance_state promotes a tamed Idle to Follow — the dispatcher must write it back"
        );
    }

    #[test]
    fn nostrich_untamed_locomotion_is_left_to_the_generic_ai() {
        let mut ecs = hecs::World::new();
        let id = crate::entity::spawn_mob(&mut ecs, MobType::Nostrich, Vec3::new(0.0, 64.0, 0.0));
        ecs.get::<&mut Velocity>(id).unwrap().0 = Vec3::new(0.3, 0.0, 0.0);

        dispatch_nostriches(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(10.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, 10);

        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert_eq!(v.x, 0.3, "an untamed Nostrich keeps the generic wander drive");
    }

    #[test]
    fn nostrich_yields_to_a_reactive_generic_state() {
        use crate::mob_ai::AiState;
        use crate::nostrich::NostrichAiState;
        let mut ecs = hecs::World::new();
        let id = spawn_tamed_nostrich(
            &mut ecs, Vec3::new(0.0, 64.0, 0.0), NostrichAiState::Follow,
        );
        // The struck-prey bolt (generic Flee) owns locomotion this tick.
        ecs.get::<&mut MobAi>(id).unwrap().state = AiState::Flee { timer: 40 };
        ecs.get::<&mut Velocity>(id).unwrap().0 = Vec3::new(-0.6, 0.0, 0.0);

        dispatch_nostriches(&mut ecs, &crate::tameable::OwnerBodies { positions: &[Vec3::new(10.0, 64.0, 0.0)], local_slots: &[0], remote_owners: &[] }, 10);

        let v = ecs.get::<&Velocity>(id).unwrap().0;
        assert_eq!(v.x, -0.6, "a reactive generic state keeps locomotion (yield rule)");
    }

    /// Playtest 2026-11-24 — the species that steer at a player themselves
    /// (a hunting or provoked hyena, a provoked bear, a hunting shark) stop at
    /// the player's box like the generic chase does: the player is never
    /// shoved, and the mob stays in its reach. Run in a tick's order (generic
    /// AI, species dispatch, entity physics, the shove), straight on and on
    /// the diagonal.
    fn chase_then_shove(
        kind: MobType,
        water: bool,
        dispatch: &dyn Fn(&mut hecs::World, &crate::world::World, &[Vec3], u64),
    ) {
        let reg = crate::block::BlockRegistry::new();
        for (label, offset) in [("straight", Vec3::new(0.0, 0.0, -6.0)), ("diagonal", Vec3::new(-4.5, 0.0, -4.5))] {
            let mut world = crate::world::World::new();
            for x in -20..=20 {
                for z in -20..=20 {
                    world.set_block(x, 4, z, crate::block::STONE);
                    if water {
                        for y in 5..=9 {
                            world.set_block(x, y, z, crate::block::WATER);
                        }
                    }
                }
            }
            let mut ecs = hecs::World::new();
            let start = Vec3::new(0.5, 5.0, 0.5);
            let mob = crate::entity::spawn_mob(&mut ecs, kind, start + offset);
            let mut ppos = start;
            let mut pvel = Vec3::ZERO;
            for t in 0..100u64 {
                crate::mob_ai::tick_mob_ai(&mut ecs, &world, &reg, &[ppos]);
                dispatch(&mut ecs, &world, &[ppos], t);
                crate::entity::tick_entities(&mut ecs, &world, &reg);
                crate::entity::push_player_from_entities(&ecs, &world, &reg, &mut ppos, &mut pvel);
            }
            let moved = Vec3::new(ppos.x - start.x, 0.0, ppos.z - start.z).length();
            assert!(moved <= 1e-4, "{kind:?} {label}: the player was shoved {moved} blocks");
            let at = ecs.get::<&Position>(mob).unwrap().0;
            let gap = Vec3::new(at.x - ppos.x, 0.0, at.z - ppos.z).length();
            assert!(gap < 2.0, "{kind:?} {label}: it came up to the player (stopped {gap} away)");
        }
    }

    #[test]
    fn a_hunting_hyena_stops_at_the_players_box() {
        chase_then_shove(MobType::Hyena, false, &|ecs, _world, players, _t| {
            dispatch_hyenas(ecs, players, 22_000); // night: Hunt
        });
    }

    #[test]
    fn a_provoked_hyena_stops_at_the_players_box() {
        use crate::hyena_ai::{HyenaAiState, HyenaData};
        chase_then_shove(MobType::Hyena, false, &|ecs, _world, players, _t| {
            for (_, d) in ecs.query_mut::<&mut HyenaData>() {
                d.state = HyenaAiState::Aggro { ticks_remaining: 1_000, attacker_pidx: 0 };
            }
            dispatch_hyenas(ecs, players, 12_000);
        });
    }

    #[test]
    fn a_provoked_bear_stops_at_the_players_box() {
        use crate::bear_ai::{BearAiState, BearData};
        for kind in [MobType::Bear, MobType::PolarBear] {
            chase_then_shove(kind, false, &|ecs, world, players, t| {
                for (_, d) in ecs.query_mut::<&mut BearData>() {
                    d.state = BearAiState::Aggro { ticks_remaining: 1_000, attacker_pidx: 0 };
                }
                let _ = dispatch_bears(ecs, world, players, t);
            });
        }
    }

    #[test]
    fn a_hunting_shark_stops_at_the_swimmers_box() {
        chase_then_shove(MobType::Shark, true, &|ecs, world, players, t| {
            let bites = dispatch_sharks(ecs, world, players, t);
            if t == 99 {
                assert!(bites.iter().any(|b| b.target_slot == 0), "the stopped shark must still bite");
            }
        });
    }
}
