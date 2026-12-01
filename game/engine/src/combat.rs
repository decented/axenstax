//! Combat system — health, melee damage, knockback, death.
//!
//! Spec 05 Section 6: Health, damage types, melee combat, death/respawn.
//! This implementation covers fist combat, mob contact damage, and basic death.

use glam::Vec3;
use crate::entity::{Hitbox, MobKind, Position, Velocity};
use crate::mob::{self, MobCategory};

/// Attack reach in blocks (Spec 05 Section 6.4).
pub const ATTACK_REACH: f32 = 3.0;
/// Attack cooldown in ticks (0.5 seconds at 20 TPS).
pub const ATTACK_COOLDOWN: u32 = 10;
/// Spec 19 — per-player rolling window during which a swing on a villager
/// actually damages instead of just warning. 30 s @ 20 TPS = 600 ticks.
pub const VILLAGER_GRACE_TICKS: u64 = 600;
/// Fist base damage. `crafting.rs`'s per-tool damage table hardcodes the same
/// `1.0` literal directly (its `_ => 1.0` fallback) rather than referencing
/// this constant, so it has no consumer.
#[allow(dead_code)]
const FIST_DAMAGE: f32 = 1.0;
/// Base knockback impulse in blocks.
const KNOCKBACK_BASE: f32 = 0.4;
/// Extra knockback when sprinting.
const KNOCKBACK_SPRINT: f32 = 0.4;
/// Critical hit multiplier (when falling).
const CRIT_MULTIPLIER: f32 = 1.5;
/// #23 — sweep-attack: a melee swing also hits other mobs in the swing arc for
/// this fraction of the primary damage (Minecraft-style sweep). PvP balance is
/// multiplayer-gated; this is the vs-mob feel.
const SWEEP_DAMAGE_FRACTION: f32 = 0.4;
/// #23 — swing-arc cone: a target counts if `to_target·look_dir >= this`
/// (≈ within 60° of where you're looking), the same cone as the primary pick.
const SWING_MIN_DOT: f32 = 0.5;
/// Baseline hostile-mob contact damage per hit.
pub(crate) const HOSTILE_MELEE_DAMAGE: f32 = 3.0;
/// Playtest 12-01 (owner, "lower early damage") — a Brigand's or Marauder's
/// contact hit, the night raiders a new player meets first.
pub(crate) const RAIDER_MELEE_DAMAGE: f32 = 2.0;

/// A hostile's contact damage per hit before difficulty and armour: 2 for a
/// Brigand or Marauder, the baseline 3 for every other hostile.
pub(crate) fn hostile_melee_damage(kind: crate::mob::MobType) -> f32 {
    match kind {
        crate::mob::MobType::Brigand | crate::mob::MobType::Marauder => RAIDER_MELEE_DAMAGE,
        _ => HOSTILE_MELEE_DAMAGE,
    }
}
/// Baseline hostile-mob attack cooldown (1 second).
#[allow(dead_code)]
const HOSTILE_MELEE_COOLDOWN: u32 = 20;
/// Baseline hostile-mob attack range (blocks).
pub(crate) const HOSTILE_MELEE_RANGE: f32 = 1.5;
/// Damage flash duration in ticks.
pub const DAMAGE_FLASH_TICKS: u32 = 6;
/// W2 — the PLAYER's hurt flash (drives the red screen-edge vignette): 8 ticks
/// = 0.4 s at 20 TPS. Separate from [`DAMAGE_FLASH_TICKS`], which the mob
/// model tint reads.
pub const PLAYER_HURT_FLASH_TICKS: u32 = 8;
/// Invincibility frames after being hit (ticks).
pub(crate) const INVINCIBILITY_TICKS: u32 = 10;

// --- Health component for mobs ---

/// Who landed a hit on a mob — the kill-attribution key (MP-D2b).
///
/// The slot inside either player variant is also the index the species AI's
/// player list uses for that player (a Bear's or Hyena's revenge target): a
/// client sim lists its own players by slot, and a host lends its server the
/// same numbering — local slot `i` IS server player `i`, joiners come after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attacker {
    /// A player of the client sim that owns this ECS (single-player, or a
    /// host's own seat): its player slot.
    Local(usize),
    /// A joiner, by its server player slot (`GameServer::players` index) and
    /// the generation of the connection that held the slot
    /// (`ServerPlayer::attach_gen`, bumped on every attach). Credited to that
    /// joiner through a `KillEvent`, never to a local player — and never to
    /// a later joiner given the same slot: a generation that no longer
    /// matches the slot's occupant credits nobody
    /// (`GameServer::queue_kill_event`, review D2b MEDIUM-1).
    Remote { slot: usize, generation: u32 },
    /// A joiner who has since left: its slot was released, so the stamp no
    /// longer names any slot (`GameServer::forget_released_joiners`). Credits
    /// nobody — the departed joiner's hit is still the last a player landed,
    /// so the death is not handed to whoever stands nearest — and no AI
    /// chases it.
    Departed,
}

impl Attacker {
    /// The player's slot: local slot or server slot (see the type doc).
    /// `None` for a departed joiner.
    pub fn slot(self) -> Option<usize> {
        match self {
            Attacker::Local(i) | Attacker::Remote { slot: i, .. } => Some(i),
            Attacker::Departed => None,
        }
    }

    /// The local slot, for the slot-keyed ownership shape (a kept steed's
    /// `HorseData.kept_by`); `None` for a joiner, who keeps no steed (D2c).
    pub fn local_slot(self) -> Option<usize> {
        match self {
            Attacker::Local(i) => Some(i),
            Attacker::Remote { .. } | Attacker::Departed => None,
        }
    }

    /// A joiner's hit (present or departed): no local player is credited
    /// for it, and a raid it ends credits no defender.
    pub fn is_joiner(self) -> bool {
        matches!(self, Attacker::Remote { .. } | Attacker::Departed)
    }
}

/// ECS component stamped on a mob the last time a player damaged it.
/// Read by `despawn_dead` so kill-attribution can credit the actual
/// last-attacker rather than the nearest-player proximity fallback.
/// Absent on mobs no player has hit (e.g. a Cow killed by a Hyena);
/// the caller falls back to nearest-player in that case.
#[derive(Clone, Copy, Debug)]
pub struct LastAttacker(pub Attacker);

/// A joiner's server body, as a death sweep's nearest-player fallback sees
/// it ([`attribute_kill`], review D2b LOW-5): present, alive, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoinerBody {
    pub slot: usize,
    pub generation: u32,
    pub pos: Vec3,
}

/// Who a death is credited to ([`attribute_kill`], MP-D2b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillCredit {
    /// This client sim's player slot `i`: its kill counter, challenges, the
    /// Vow, reputation.
    Local(usize),
    /// A joiner's server slot and connection generation: the sweep queues a
    /// `KillEvent` to that joiner (`GameServer::queue_kill_event`) and
    /// credits nobody here. `nearest` = no player's hit: the joiner was the
    /// nearest living player (the `KillEvent`'s `reason`).
    Remote { slot: usize, generation: u32, nearest: bool },
    /// Nobody (no attacker and no living player; or a departed joiner's hit).
    Nobody,
}

/// The one attribution rule, used by the shared `sim_death` pass. Early
/// host/standalone phases supply trusted locals and joiners; an owned server
/// supplies joiners (the legacy --no-lend client credits its separate locals).
///
/// - A joiner's hit (`Attacker::Remote`) credits that joiner, always: never
///   the nearest local player, even when the joiner has since died or left.
///   A departed joiner's hit (`Attacker::Departed`) credits nobody.
/// - A local player's hit credits that player if alive and present here.
/// - Otherwise (no player hit it, or the hitter is dead) the nearest living
///   player, as single-player always has (projectile and environment
///   kills): a local one (`locals`: `(position, dead)` per local slot) or —
///   review D2b LOW-5 — a joiner (`joiners`: the living joiners' server
///   bodies), whichever stands nearer. A tie goes to the local player.
pub fn attribute_kill(
    attacker: Option<Attacker>,
    pos: Vec3,
    locals: &[(Vec3, bool)],
    joiners: &[JoinerBody],
) -> KillCredit {
    match attacker {
        Some(Attacker::Remote { slot, generation }) => {
            return KillCredit::Remote { slot, generation, nearest: false };
        }
        Some(Attacker::Departed) => return KillCredit::Nobody,
        Some(Attacker::Local(i)) if locals.get(i).is_some_and(|&(_, dead)| !dead) => {
            return KillCredit::Local(i);
        }
        _ => {}
    }
    let mut nearest: Option<(KillCredit, f32)> = None;
    for (i, &(p, dead)) in locals.iter().enumerate() {
        if dead {
            continue;
        }
        let d = (p - pos).length();
        if nearest.is_none_or(|(_, bd)| d < bd) {
            nearest = Some((KillCredit::Local(i), d));
        }
    }
    for j in joiners {
        let d = (j.pos - pos).length();
        if nearest.is_none_or(|(_, bd)| d < bd) {
            nearest = Some((KillCredit::Remote { slot: j.slot, generation: j.generation, nearest: true }, d));
        }
    }
    nearest.map_or(KillCredit::Nobody, |(credit, _)| credit)
}

/// Health component for entities.
pub struct Health {
    pub current: f32,
    pub max: f32,
    /// Ticks remaining on damage flash (red tint).
    pub flash_timer: u32,
    /// Ticks remaining on invincibility after being hit.
    pub invincible_timer: u32,
    /// First death-boundary decision, retained while delivery is blocked.
    /// Runtime only; snapshots wait for unresolved deaths.
    pub rescue_eligible: Option<bool>,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self {
            current: max,
            max,
            flash_timer: 0,
            invincible_timer: 0,
            rescue_eligible: None,
        }
    }

    pub fn is_dead(&self) -> bool {
        self.current <= 0.0
    }

    pub fn take_damage(&mut self, amount: f32) -> bool {
        if self.is_dead() || self.invincible_timer > 0 {
            return false;
        }
        self.current = (self.current - amount).max(0.0);
        self.flash_timer = DAMAGE_FLASH_TICKS;
        self.invincible_timer = INVINCIBILITY_TICKS;
        true
    }

    pub fn tick(&mut self) {
        if self.flash_timer > 0 {
            self.flash_timer -= 1;
        }
        if self.invincible_timer > 0 {
            self.invincible_timer -= 1;
        }
    }

    pub fn is_flashing(&self) -> bool {
        self.flash_timer > 0
    }
}

// --- Player combat state ---

pub struct PlayerCombat {
    pub health: f32,
    pub max_health: f32,
    pub attack_cooldown: u32,
    pub flash_timer: u32,
    pub invincible_timer: u32,
    /// Off-hand release (slice 5) — ticks left on the window a wearing shield
    /// block opened: a front hit inside it is blocked without wear or sound
    /// (`shield::BLOCK_WINDOW_TICKS`; hostile melee has no cooldown of its own,
    /// so without this one mob in front would wear the shield every tick).
    pub shield_window: u32,
    /// Damage of the hit that started the current invulnerability window
    /// (post-armour). Minecraft rule: a hit arriving inside the window only
    /// applies the amount by which it exceeds this. Meaningful only while
    /// `invincible_timer > 0`.
    pub last_hit_damage: f32,
    /// Dead until respawned. Nothing respawns a player on a timer: the client
    /// waits for `respawn_requested` (W2 owner decision 2026-10-06 — the death
    /// screen stays up until the player chooses Respawn), and a server holds a
    /// joiner's copy dead until that joiner sends `PacketType::Respawn`
    /// (MP-A3, `GameServer::respawn_player`).
    pub dead: bool,
    /// Set by the death screen (Respawn button / Enter / pad A) via
    /// [`PlayerCombat::request_respawn`]; the client's death loop respawns the
    /// player on the next tick and `respawn()` clears it.
    pub respawn_requested: bool,
    /// One-shot flag: set on the tick the player transitions to dead, cleared
    /// after the death-side handler (e.g. inventory drop) consumes it.
    pub just_died: bool,
    /// Active poison timer (Wave 15). Drains health every
    /// POISON_DAMAGE_INTERVAL_TICKS while non-zero. Floors health at 0.5
    /// (poison can't kill — Minecraft parity).
    pub poison_ticks: u32,
    /// Hunger level (Wave 24). 0-20, like MC. Drains over time + every
    /// passive heart regen costs hunger. Eating restores it.
    pub hunger: u8,
    pub max_hunger: u8,
    /// Tick counter for the hunger drain step. When it hits
    /// HUNGER_DRAIN_INTERVAL_TICKS, decrement `hunger` by 1.
    pub hunger_drain_ticks: u32,
    /// Tick counter for passive health regeneration. When `hunger >=
    /// HUNGER_THRESHOLD_FOR_REGEN` and below max health, this counter
    /// climbs; at HEALTH_REGEN_INTERVAL_TICKS, restore 1 HP + cost 1
    /// hunger (MC charges hunger per regen tick).
    pub regen_ticks: u32,
    /// Tick counter for starvation damage. When `hunger == 0`, this
    /// counter climbs; at STARVATION_INTERVAL_TICKS, drain 1 HP (floored
    /// at `starvation_floor`).
    pub starvation_ticks: u32,
    /// W2 — starvation never takes health below this. Set from the difficulty
    /// table (`survival::Difficulty::rules().starvation_floor`) by the caller
    /// before each `tick`; defaults to Normal (1 HP). `0.0` = starvation kills.
    pub starvation_floor: f32,
    /// W2 — what last hurt this player (death-screen cause line).
    pub last_damage: crate::survival::DamageCause,
    /// W2 — air supply / drowning state. Transient; reset on respawn.
    pub breath: crate::survival::Breath,
    /// The creative exemption is on (Spec 05 §8.2, §6.7): no hit lands on this body
    /// and nothing kills it ([`Self::take_damage_from`] and a reported loss land
    /// nothing). Set by [`Self::keep_creative_whole`], cleared by
    /// [`Self::leave_creative`]. A death recorded before it stays.
    pub in_creative: bool,
}

/// How long between hunger ticks (Wave 24). 600 ticks = 30 seconds at
/// 20 TPS — gentler than MC's idle drain so the kid doesn't constantly
/// chase food.
pub const HUNGER_DRAIN_INTERVAL_TICKS: u32 = 600;
/// Tier 3 S1 (T §6.1) — the same step while the body is fed (stands in a place whose Food is
/// Plentiful): hunger comes half as often.
pub const HUNGER_DRAIN_INTERVAL_FED_TICKS: u32 = 1200;
/// Hunger level above which passive health regen kicks in (Wave 24).
/// MC equivalent threshold.
pub const HUNGER_THRESHOLD_FOR_REGEN: u8 = 18;
/// Ticks between passive regen events (4 seconds at 20 TPS).
pub const HEALTH_REGEN_INTERVAL_TICKS: u32 = 80;
/// Tier 3 S1 (T §6.1) — the regen step while fed: healing comes twice as often, still at a cost
/// of one hunger point.
pub const HEALTH_REGEN_INTERVAL_FED_TICKS: u32 = 40;

/// The drain interval in force this tick (T §6.1): the timers are never reset at a place's edge,
/// each tick reads the interval of where the body stands now.
pub const fn hunger_drain_interval(fed: bool) -> u32 {
    if fed { HUNGER_DRAIN_INTERVAL_FED_TICKS } else { HUNGER_DRAIN_INTERVAL_TICKS }
}

/// The regen interval in force this tick (T §6.1).
pub const fn health_regen_interval(fed: bool) -> u32 {
    if fed { HEALTH_REGEN_INTERVAL_FED_TICKS } else { HEALTH_REGEN_INTERVAL_TICKS }
}
/// HP one passive regen event restores.
pub const HEALTH_REGEN_AMOUNT: f32 = 1.0;
/// Ticks between starvation -1 HP events when hunger is empty.
pub const STARVATION_INTERVAL_TICKS: u32 = 80;

/// Default poison duration (ticks) used to exercise the apply_poison mechanic.
#[cfg_attr(not(test), allow(dead_code))]
pub const POISON_DURATION_TICKS: u32 = 60; // 3s @ 20 TPS
/// Damage tick interval while poisoned.
pub const POISON_DAMAGE_INTERVAL_TICKS: u32 = 20; // 1s
/// HP lost per poison damage tick.
pub const POISON_DAMAGE_PER_TICK: f32 = 1.0;
/// Health floor under poison-only damage. Other sources can still kill.
pub const POISON_HEALTH_FLOOR: f32 = 0.5;

impl PlayerCombat {
    pub fn new() -> Self {
        Self {
            health: 20.0,
            max_health: 20.0,
            attack_cooldown: 0,
            flash_timer: 0,
            invincible_timer: 0,
            shield_window: 0,
            last_hit_damage: 0.0,
            dead: false,
            respawn_requested: false,
            just_died: false,
            poison_ticks: 0,
            hunger: 20,
            max_hunger: 20,
            hunger_drain_ticks: 0,
            regen_ticks: 0,
            starvation_ticks: 0,
            starvation_floor: crate::survival::Difficulty::Normal.rules().starvation_floor,
            last_damage: crate::survival::DamageCause::Generic,
            breath: crate::survival::Breath::FULL,
            in_creative: false,
        }
    }

    /// Refill hunger by `amount`, clamped at `max_hunger`. Returns the
    /// amount actually added.
    pub fn feed(&mut self, amount: u8) -> u8 {
        if self.dead {
            return 0;
        }
        let before = self.hunger;
        self.hunger = (self.hunger.saturating_add(amount)).min(self.max_hunger);
        self.hunger - before
    }

    pub fn is_well_fed(&self) -> bool {
        self.hunger >= HUNGER_THRESHOLD_FOR_REGEN
    }

    /// One tick of everything: the hit/attack timers, then the metabolism. `fed`: the body stands
    /// in a place that is fed (`places::boons_at`), see [`Self::tick_metabolism`].
    pub fn tick(&mut self, fed: bool) {
        self.tick_timers();
        self.tick_metabolism(fed);
    }

    /// One tick of the hit and attack timers only — what a joined client
    /// runs for its own body (C2a: its metabolism is the server's, which
    /// sends it the hunger) and what a server runs for a host's local slot
    /// (its client runs that body's metabolism).
    pub fn tick_timers(&mut self) {
        if self.attack_cooldown > 0 {
            self.attack_cooldown -= 1;
        }
        if self.flash_timer > 0 {
            self.flash_timer -= 1;
        }
        if self.invincible_timer > 0 {
            self.invincible_timer -= 1;
        }
        if self.shield_window > 0 {
            self.shield_window -= 1;
        }
    }

    /// Off-hand release (slice 5) — does a raised shield stop this hit? `guard`
    /// is the body's raised shield (none: nothing is stopped), `attacker` where
    /// the hit comes from, `raw` its damage before armour. A blocked hit does no
    /// damage and starts no i-frame window; the first block of a window wears the
    /// shield (`1 + floor(raw)` into `tally`, one clack) and opens the window,
    /// the rest of it blocks free, until the shield's effective durability
    /// ([`crate::shield::Guard::durability`]) is spent. Returns whether the hit
    /// was blocked.
    pub fn shield_blocks(
        &mut self,
        shield: &mut crate::shield::ShieldCtx,
        attacker: Vec3,
        raw: f32,
    ) -> bool {
        let Some(guard) = shield.guard else { return false };
        if !guard.blocks(attacker) {
            return false;
        }
        // A shield owed broken protects no more: what its blocks already owe
        // (an earlier hit of this very pass) takes its effective durability to
        // nothing, whether or not the wear has landed on a window yet.
        if shield.tally.wear >= guard.durability {
            return false;
        }
        if self.shield_window == 0 {
            self.shield_window = crate::shield::BLOCK_WINDOW_TICKS;
            shield.tally.wear = shield.tally.wear.saturating_add(crate::shield::wear_for(raw));
            shield.tally.clacks = shield.tally.clacks.saturating_add(1);
        }
        true
    }

    /// One tick of poison, hunger drain, natural regen and starvation. `fed` (Tier 3 T §6.1, from
    /// `places::boons_at` where the body stands, never true in Creative or a world with no turn)
    /// slows the drain to [`HUNGER_DRAIN_INTERVAL_FED_TICKS`] and quickens the regen to
    /// [`HEALTH_REGEN_INTERVAL_FED_TICKS`]; starvation, poison and the bars' capacity are unchanged.
    pub fn tick_metabolism(&mut self, fed: bool) {
        if self.poison_ticks > 0 {
            self.poison_ticks -= 1;
            // Damage on every interval boundary. Drop health but never below
            // POISON_HEALTH_FLOOR — poison alone can't kill.
            if !self.dead && self.poison_ticks.is_multiple_of(POISON_DAMAGE_INTERVAL_TICKS) {
                self.health = (self.health - POISON_DAMAGE_PER_TICK).max(POISON_HEALTH_FLOOR);
            }
        }

        // --- Hunger drain (Wave 24) ---
        if !self.dead {
            self.hunger_drain_ticks = self.hunger_drain_ticks.saturating_add(1);
            if self.hunger_drain_ticks >= hunger_drain_interval(fed) {
                self.hunger_drain_ticks = 0;
                if self.hunger > 0 {
                    self.hunger -= 1;
                }
            }
        }

        // --- Passive health regen (Wave 24) ---
        if !self.dead && !self.is_poisoned()
            && self.is_well_fed()
            && self.health < self.max_health
        {
            self.regen_ticks = self.regen_ticks.saturating_add(1);
            if self.regen_ticks >= health_regen_interval(fed) {
                self.regen_ticks = 0;
                self.health = (self.health + HEALTH_REGEN_AMOUNT).min(self.max_health);
                // Each regen pulse costs hunger — matches MC's saturation
                // model loosely (no separate saturation buffer here).
                if self.hunger > 0 { self.hunger -= 1; }
            }
        } else {
            self.regen_ticks = 0;
        }

        // --- Starvation damage (Wave 24; W2 difficulty floor) ---
        // The floor comes from the difficulty table: Easy 10 HP, Normal 1 HP,
        // Hard 0 (starvation kills), Peaceful the old half heart.
        if !self.dead && self.hunger == 0 && self.health > self.starvation_floor {
            self.starvation_ticks = self.starvation_ticks.saturating_add(1);
            if self.starvation_ticks >= STARVATION_INTERVAL_TICKS {
                self.starvation_ticks = 0;
                let amount = (self.health - self.starvation_floor).min(1.0);
                if amount > 0.0 {
                    self.take_damage_from(amount, crate::survival::DamageCause::Starvation);
                }
            }
        } else {
            self.starvation_ticks = 0;
        }
    }

    pub fn can_attack(&self) -> bool {
        self.attack_cooldown == 0 && !self.dead
    }

    pub fn take_damage(&mut self, amount: f32) -> bool {
        self.take_damage_from(amount, crate::survival::DamageCause::Generic)
    }

    /// [`take_damage`](Self::take_damage), recording `cause` as the last
    /// damage (the death-screen line) when the hit lands. No armour here —
    /// armour-reduced sources go through
    /// `PlayerSlot::take_damage_with_armour_from`.
    pub fn take_damage_from(&mut self, amount: f32, cause: crate::survival::DamageCause) -> bool {
        if self.dead || self.in_creative {
            return false;
        }
        let applied = if self.invincible_timer > 0 {
            // Minecraft rule: inside the hit-invulnerability window only the
            // amount exceeding the hit that started it applies (if larger);
            // otherwise the hit is ignored. The window is NOT restarted.
            if amount <= self.last_hit_damage {
                return false;
            }
            let extra = amount - self.last_hit_damage;
            self.last_hit_damage = amount;
            extra
        } else {
            self.last_hit_damage = amount;
            self.invincible_timer = INVINCIBILITY_TICKS;
            amount
        };
        self.last_damage = cause;
        self.health = (self.health - applied).max(0.0);
        self.flash_timer = PLAYER_HURT_FLASH_TICKS;
        if self.health <= 0.0 {
            self.mark_dead();
        }
        true
    }

    /// MP-D2a — apply a joiner's reported change to its own health
    /// (`InputPacket.health_delta`; C2a: a loss only — the server's
    /// sanitiser zeroes a reported heal). A heal is clamped to max health. A loss
    /// takes no hit-invulnerability window and records no cause (it is not a
    /// hit). Nothing for the dead: only a Respawn revives, and a report never
    /// kills twice. Returns whether this report killed the player.
    ///
    /// A loss that kills goes through the ordinary death transition, and its
    /// `just_died` one-shot STAYS SET, so `HostedServer` tells the joiner with
    /// `PlayerEventType::Died`. Its client does not know: a client that
    /// computes its own death reports it as `InputPacket.health <= 0`, never
    /// as a delta (its `pending` change is zero while dead), so a delta only
    /// kills a body the server holds lower than its client knew — a hit the
    /// server landed is still on its way to it (review D2a HIGH-1).
    pub fn apply_reported_change(&mut self, delta: f32) -> bool {
        if self.dead || !delta.is_finite() || delta == 0.0 || (self.in_creative && delta < 0.0) {
            return false;
        }
        self.health = (self.health + delta).clamp(0.0, self.max_health);
        if self.health <= 0.0 {
            self.health = 0.0;
            self.mark_dead();
            return true;
        }
        false
    }

    /// Die now, whatever the health: the death a joiner's client takes when
    /// the server tells it its body died (`PlayerEventType::Died`), and the
    /// death a server records when a joiner's input reports zero health.
    /// Records `cause` for the death-screen line. No-op when already dead, so
    /// the `just_died` one-shot fires once per death.
    pub fn die(&mut self, cause: crate::survival::DamageCause) {
        if self.dead {
            return;
        }
        self.last_damage = cause;
        self.health = 0.0;
        self.mark_dead();
    }

    /// The server's word that this body died of `cause` (a joiner's
    /// `PlayerEvent::DiedOf`, MP-D2b): [`Self::die`] if alive. If this
    /// client's own sim already put it on the death screen without naming a
    /// cause — its health reached 0 here, from the server's numbers, a moment
    /// before the server's event arrived — the server's cause replaces that
    /// generic line (review D2b LOW-7). A cause already named stays.
    pub fn died_of(&mut self, cause: crate::survival::DamageCause) {
        if self.dead {
            if self.last_damage == crate::survival::DamageCause::Generic {
                self.last_damage = cause;
            }
            return;
        }
        self.die(cause);
    }

    /// The death transition, shared by a lethal hit and [`Self::die`].
    fn mark_dead(&mut self) {
        self.dead = true;
        self.respawn_requested = false;
        self.just_died = true;
    }

    pub fn respawn(&mut self) {
        self.health = self.max_health;
        self.dead = false;
        self.flash_timer = 0;
        self.invincible_timer = 0;
        self.last_hit_damage = 0.0;
        self.respawn_requested = false;
        // Respawn restores hunger too (MC parity).
        self.hunger = self.max_hunger;
        self.hunger_drain_ticks = 0;
        self.regen_ticks = 0;
        self.starvation_ticks = 0;
        self.breath = crate::survival::Breath::FULL;
        // just_died stays false — only the death transition sets it.
    }

    /// The creative exemption (Spec 05 §8.2): a LIVING creative body is kept
    /// whole, full health, and while the exemption is on ([`Self::in_creative`])
    /// no hit lands on it, so nothing kills it in Creative. It never clears a death
    /// already recorded: a body that died before Creative stays dead, its death
    /// screen up, until Respawn (Creative never cancels a death that has happened;
    /// it used to stand the body up where it fell, its items left in the grave). The
    /// one rule: the client's death loop applies it to its players every tick, a
    /// server (C2a) to every joiner's body in a creative world, and a switch to
    /// Creative at once.
    pub fn keep_creative_whole(&mut self) {
        self.in_creative = true;
        if !self.dead {
            self.health = self.max_health;
        }
    }

    /// Out of Creative: the exemption is off and hits land again.
    pub fn leave_creative(&mut self) {
        self.in_creative = false;
    }

    /// The player chose Respawn on the death screen. No-op unless dead (a stale
    /// press can't queue a respawn for a later death). Returns whether the
    /// request was taken.
    pub fn request_respawn(&mut self) -> bool {
        if !self.dead {
            return false;
        }
        self.respawn_requested = true;
        true
    }

    /// Whether the client death loop should respawn this player now.
    pub fn should_respawn(&self) -> bool {
        self.dead && self.respawn_requested
    }

    /// Apply (or refresh) a poison effect for `ticks` duration. No-op when
    /// dead. If the player is already poisoned, takes the longer of the two.
    pub fn apply_poison(&mut self, ticks: u32) {
        if self.dead {
            return;
        }
        self.poison_ticks = self.poison_ticks.max(ticks);
    }

    /// Whether the player is currently under poison effect.
    pub fn is_poisoned(&self) -> bool {
        self.poison_ticks > 0
    }

    /// Restore health up to max_health. Returns the actual amount restored.
    /// No-op when dead — eat in time, not after.
    pub fn heal(&mut self, amount: f32) -> f32 {
        if self.dead || amount <= 0.0 {
            return 0.0;
        }
        let before = self.health;
        self.health = (self.health + amount).min(self.max_health);
        self.health - before
    }

    /// W2 — drives the red hurt vignette (`hud_ui::draw_hurt_vignette`).
    pub fn is_flashing(&self) -> bool {
        self.flash_timer > 0
    }

    /// W2 — the hurt vignette's alpha this frame (0 when not flashing).
    pub fn hurt_vignette_alpha(&self) -> f32 {
        if !self.is_flashing() {
            return 0.0;
        }
        crate::survival::hurt_vignette_alpha(self.flash_timer, PLAYER_HURT_FLASH_TICKS)
    }
}

// --- Player attacks entity ---

/// #23 — is a target within the swing's reach **and** inside the forward cone?
/// `to_target` is the vector from the player to the target's centre; `look_dir`
/// is the (normalised) look direction. Pure geometry, shared by the primary
/// target pick and the sweep.
pub fn in_swing_arc(to_target: Vec3, look_dir: Vec3, reach: f32, min_dot: f32) -> bool {
    let dist = to_target.length();
    dist > 0.0 && dist <= reach && to_target.normalize_or_zero().dot(look_dir) >= min_dot
}

/// Peek at which entity a player would attack from `player_pos` looking in
/// `look_dir`. Used by callers that need to gate the attack (Spec 19 villager
/// anti-grief warning, future quest objectives) before damage is applied, and
/// by the many right-click interaction pickers (mount/feed/lead/pack/tame/...)
/// that deliberately WANT to be able to pick the player's own tamed pet/steed
/// (that's the whole point of those interactions). No exclusion — see
/// [`find_attack_target_for_swing`] for the melee-swing variant that skips
/// the attacker's own pets.
/// Returns the entity id and its optional `MobType` (None for non-mob entities).
pub fn find_attack_target(
    ecs: &hecs::World,
    player_pos: Vec3,
    look_dir: Vec3,
) -> Option<(hecs::Entity, Option<crate::mob::MobType>)> {
    find_attack_target_impl(ecs, player_pos, look_dir, None)
}

/// Task 8 (bug-hardening, 2026-07-07) — same cone/reach pick as
/// [`find_attack_target`], but when `sneaking` is false it skips any entity
/// that is `player_pubkey`/`player_slot`'s own tamed pet or steed, falling
/// through to the next-nearest candidate in the cone instead. This is the
/// melee swing's target peek: previously the own-pet check ran AFTER
/// selection (`own_pet_shielded` in `game_loop.rs`'s melee arm) and, if the
/// nearest cone entity was the attacker's own pet, cancelled the whole swing
/// — with wolf-assist actively driving the wolf onto the real target, this
/// meant clicks silently fell through to block-breaking behind the enemy
/// while the player took damage. Moving the exclusion into selection means a
/// hostile standing behind your own body-blocking pet is now the target, not
/// a mined block. Sneaking is the deliberate-hit signal (mirrors the sweep
/// gate and `tameable::mark_if_deliberate_pet_cull`), so it keeps pets
/// targetable exactly as before.
pub fn find_attack_target_for_swing(
    ecs: &hecs::World,
    player_pos: Vec3,
    look_dir: Vec3,
    player_pubkey: &str,
    player_slot: usize,
    sneaking: bool,
) -> Option<(hecs::Entity, Option<crate::mob::MobType>)> {
    find_attack_target_impl(
        ecs,
        player_pos,
        look_dir,
        (!sneaking).then_some((player_pubkey, player_slot)),
    )
}

fn find_attack_target_impl(
    ecs: &hecs::World,
    player_pos: Vec3,
    look_dir: Vec3,
    exclude_own_pet: Option<(&str, usize)>,
) -> Option<(hecs::Entity, Option<crate::mob::MobType>)> {
    let mut best: Option<(hecs::Entity, f32)> = None;
    for (id, (pos, hitbox)) in ecs.query::<(&Position, &Hitbox)>().iter() {
        if entity_is_dead(ecs, id) { continue; }
        let to_entity = pos.0 + Vec3::new(0.0, hitbox.height * 0.5, 0.0) - player_pos;
        let dist = to_entity.length();
        if dist > ATTACK_REACH {
            continue;
        }
        let dot = to_entity.normalize_or_zero().dot(look_dir);
        if dot < 0.5 {
            continue;
        }
        // Task 9 (bug-hardening, 2026-07-07) — a perched parrot is cosmetic,
        // pinned to the owner's shoulder right at the camera; it must never
        // be a target for either selector, sneaking or not. Unlike the
        // `exclude_own_pet` gate below (swing-only, sneak-bypassable), this
        // applies unconditionally to both `find_attack_target` (the
        // unfiltered picker the mount/feed/lead/pack/tame interactions use)
        // and `find_attack_target_for_swing`.
        if let Ok(data) = ecs.get::<&crate::companion::CompanionData>(id)
            && data.state == crate::companion::CompanionState::Perch
        {
            continue;
        }
        if let Some((pubkey, slot)) = exclude_own_pet
            && crate::tameable::is_players_own_pet(ecs, id, pubkey, slot)
        {
            continue;
        }
        if best.is_none() || dist < best.unwrap().1 {
            best = Some((id, dist));
        }
    }
    best.map(|(id, _)| {
        let kind = ecs.get::<&MobKind>(id).map(|k| k.0).ok();
        (id, kind)
    })
}

/// Try to attack the entity closest to the player's crosshair.
/// Returns true if an entity was hit.
///
/// `attacker_pidx` is the player slot index of the attacker, stamped
/// on the target as a `LastAttacker` component so kill-attribution
/// can credit the actual last-attacker on death (rather than the
/// nearest-player proximity fallback).
///
/// `sneaking` is the attacker's live sneak state — 1C no-friendly-fire:
/// the #23 sweep skips the attacker's own tamed pets/steeds in the arc
/// unless sneaking (a deliberate hit). Task 8 (bug-hardening, 2026-07-07)
/// moved the PRIMARY target's own-pet gate INTO selection
/// ([`find_attack_target_for_swing`]) so a body-blocking own pet is skipped
/// in favour of the next-nearest cone candidate rather than cancelling the
/// whole swing (`game_loop`'s melee arm peeks with the same function so its
/// villager-grace / wolf-assist / pet-cull logic sees the same target).
///
/// The hit itself is [`strike`], which a server also runs for a joiner's
/// `EntityAttack` (MP-D2b).
pub fn player_attack(
    ecs: &mut hecs::World,
    player_pos: Vec3,
    look_dir: Vec3,
    on_ground: bool,
    sprinting: bool,
    sneaking: bool,
    combat: &mut PlayerCombat,
    base_damage: f32,
    attacker_pidx: usize,
) -> bool {
    if !combat.can_attack() {
        return false;
    }

    let attacker_key = crate::tameable::local_owner_key(attacker_pidx);
    let Some((target_id, _kind)) = find_attack_target_for_swing(
        ecs,
        player_pos,
        look_dir,
        &attacker_key,
        attacker_pidx,
        sneaking,
    ) else {
        return false;
    };

    // Cooldown scaling (always full for now since we check can_attack)
    combat.attack_cooldown = ATTACK_COOLDOWN;
    strike(
        ecs,
        target_id,
        &Swing {
            attacker: Attacker::Local(attacker_pidx),
            owner_key: &attacker_key,
            eye: player_pos,
            look_dir,
            crit: !on_ground,
            sprinting,
            sneaking,
            base_damage,
        },
    );
    true
}

/// One melee swing, as [`strike`] lands it (MP-D2b): who swings, from where,
/// how hard.
pub struct Swing<'a> {
    /// Stamped as the targets' `LastAttacker`.
    pub attacker: Attacker,
    /// The swinger's pet-owner key (`tameable::local_owner_key` or a joiner's
    /// npub) — the sweep spares its own pets unless `sneaking`.
    pub owner_key: &'a str,
    /// Eye position (knockback direction; the sweep's arc origin).
    pub eye: Vec3,
    /// Look direction (the sweep's arc).
    pub look_dir: Vec3,
    /// A critical hit (the swinger airborne): ×[`CRIT_MULTIPLIER`].
    pub crit: bool,
    /// Sprinting: extra knockback.
    pub sprinting: bool,
    /// Sneaking: a deliberate hit on one's own pet.
    pub sneaking: bool,
    /// The held item's damage (`Item::attack_damage`).
    pub base_damage: f32,
}

#[derive(Clone, Copy)]
struct HostileStrike(Attacker);

/// Stamp actual damage to a hostile for the Place protection window.
pub(crate) fn note_hostile_strike(ecs: &mut hecs::World, target: hecs::Entity, attacker: Attacker) {
    let hostile = ecs.get::<&crate::entity::MobKind>(target).is_ok_and(|kind| {
        crate::mob::mob_def(kind.0).category == crate::mob::MobCategory::Hostile
    });
    if hostile {
        let _ = ecs.insert_one(target, HostileStrike(attacker));
    }
}

pub(crate) fn take_hostile_strikes(ecs: &mut hecs::World) -> Vec<Attacker> {
    let strikes: Vec<_> = ecs.query::<&HostileStrike>().iter().map(|(id, mark)| (id, mark.0)).collect();
    strikes.into_iter().map(|(id, attacker)| {
        let _ = ecs.remove_one::<HostileStrike>(id);
        attacker
    }).collect()
}

/// Land a swing on `target_id`: damage (×crit), knockback, `LastAttacker`,
/// the prey/Bear/Hyena reactions, and the #23 sweep over everything else in
/// the arc. The one melee rule, run by single-player's [`player_attack`] and
/// by a server for a joiner's validated `EntityAttack` (MP-D2b). Returns
/// whether the primary target took damage (invulnerability frames can
/// refuse it; the swing still counts as made).
pub fn strike(ecs: &mut hecs::World, target_id: hecs::Entity, swing: &Swing) -> bool {
    let player_pos = swing.eye;
    let look_dir = swing.look_dir;
    let attacker = swing.attacker;
    // Calculate damage
    let mut damage = swing.base_damage;
    if swing.crit {
        damage *= CRIT_MULTIPLIER;
    }

    // Apply damage and knockback
    let mut damage_landed = false;
    if let Ok((pos, vel, health)) = ecs.query_one_mut::<(&Position, &mut Velocity, &mut Health)>(target_id)
        && health.take_damage(damage) {
            damage_landed = true;
            // Knockback direction: from player toward entity
            let kb_dir = (pos.0 - player_pos).normalize_or_zero();
            let kb_dir = Vec3::new(kb_dir.x, 0.0, kb_dir.z).normalize_or_zero();
            let mut kb = KNOCKBACK_BASE;
            if swing.sprinting {
                kb += KNOCKBACK_SPRINT;
            }
            vel.0.x += kb_dir.x * kb;
            vel.0.y += 0.3; // Small upward pop
            vel.0.z += kb_dir.z * kb;
        }
    // Stamp/refresh LastAttacker so despawn_dead can credit the kill
    // to this player on the next tick. Only stamp on actual damage
    // (i_frames + dead targets skip). Insert is idempotent — replaces
    // any prior LastAttacker so the most recent damaging hit wins.
    if damage_landed {
        let _ = ecs.insert_one(target_id, LastAttacker(attacker));
        note_hostile_strike(ecs, target_id, attacker);
        spook_if_prey(ecs, target_id);
        if let Some(slot) = attacker.slot() {
            notify_hit_bear_or_hyena(ecs, target_id, slot);
        }
    }

    // #23 — sweep attack: every OTHER entity in the swing arc takes reduced
    // damage + a light knockback (the Minecraft-style sweep). Collect the ids
    // under an immutable query, then apply mutably (borrow-checker dance).
    if damage_landed {
        let sweep_dmg = damage * SWEEP_DAMAGE_FRACTION;
        let others: Vec<hecs::Entity> = ecs
            .query::<(&Position, &Hitbox)>()
            .iter()
            .filter(|(id, (pos, hb))| {
                *id != target_id
                    && in_swing_arc(
                        pos.0 + Vec3::new(0.0, hb.height * 0.5, 0.0) - player_pos,
                        look_dir,
                        ATTACK_REACH,
                        SWING_MIN_DOT,
                    )
            })
            .map(|(id, _)| id)
            .collect();
        for oid in others {
            // 1C no-friendly-fire — the sweep passes over the attacker's
            // own tamed pet/steed (no damage, no LastAttacker) unless
            // they're sneaking. Mirrors the primary-target selection gate
            // above (`find_attack_target_for_swing`).
            if !swing.sneaking
                && crate::tameable::is_own_pet(ecs, oid, swing.owner_key, attacker.local_slot())
            {
                continue;
            }
            let mut landed = false;
            if let Ok((pos, vel, health)) =
                ecs.query_one_mut::<(&Position, &mut Velocity, &mut Health)>(oid)
                && health.take_damage(sweep_dmg) {
                    landed = true;
                    let kb_dir = (pos.0 - player_pos).normalize_or_zero();
                    vel.0.x += kb_dir.x * KNOCKBACK_BASE * 0.5;
                    vel.0.z += kb_dir.z * KNOCKBACK_BASE * 0.5;
                }
            if landed {
                let _ = ecs.insert_one(oid, LastAttacker(attacker));
                note_hostile_strike(ecs, oid, attacker);
                spook_if_prey(ecs, oid);
                if let Some(slot) = attacker.slot() {
                    notify_hit_bear_or_hyena(ecs, oid, slot);
                }
            }
        }
    }

    damage_landed
}

/// What a swing that found its target does beyond the hit itself (MP-D2b
/// extraction of single-player's melee arm, so a joiner's swing on the server
/// runs the same rules): a deliberate sneak-hit on the swinger's own pet is
/// marked so the Pet Bed won't revive it
/// (`tameable::mark_if_deliberate_pet_cull`); the swinger's tamed wolves
/// rally onto the target, unless it is one of the swinger's own pets
/// (`block_interact::pivot_owner_wolves_to_assist`); and a Nostrich kicks
/// back at a swinger within 2.5 blocks (`nostrich::on_damaged`). Returns the
/// kick damage to apply to the swinger, if any.
pub fn after_swing(
    ecs: &mut hecs::World,
    target: hecs::Entity,
    owner_key: &str,
    local_slot: Option<usize>,
    sneaking: bool,
    eye: Vec3,
    tick: u64,
) -> Option<f32> {
    let target_is_own_pet = crate::tameable::is_own_pet(ecs, target, owner_key, local_slot);
    // Task 6 (bug-hardening review, 2026-07-07) — the deliberate
    // sneak-kill bypass on your own pet used to be un-doable within 32
    // blocks of a Pet Bed: the death sweep's rescue revived it regardless.
    crate::tameable::mark_if_deliberate_pet_cull(
        ecs, sneaking, true, target, owner_key, local_slot, tick,
    );
    // Task 8b — pets join the fight. The own-pet flag is passed honestly:
    // a deliberate sneak-hit on your own pet must not rally the pack
    // against it.
    crate::block_interact::pivot_owner_wolves_to_assist(
        ecs,
        owner_key,
        target,
        target_is_own_pet,
        tick,
    );
    // Spec 28d.nostrich v2 — retaliate-kick.
    let is_nostrich = ecs
        .get::<&MobKind>(target)
        .is_ok_and(|k| k.0 == crate::mob::MobType::Nostrich);
    if !is_nostrich {
        return None;
    }
    let dist = ecs
        .get::<&Position>(target)
        .ok()
        .map(|p| (p.0 - eye).length())
        .unwrap_or(99.0);
    let in_melee = dist < 2.5;
    let mut data = ecs.get::<&mut crate::nostrich::NostrichData>(target).ok()?;
    crate::nostrich::on_damaged(&mut data, target.id() as u64, in_melee, tick)
}

/// P2 — when a struck entity is a prey animal ([`mob::flees_when_attacked`]),
/// flip its AI into [`AiState::Flee`] so it bolts away from the player. Hostiles
/// (which retaliate), village defenders, the tamed Wolf companion, and NPCs are
/// left untouched. No-op for anything without a `MobKind` + `MobAi`.
fn spook_if_prey(ecs: &mut hecs::World, id: hecs::Entity) {
    let is_prey = ecs
        .get::<&crate::entity::MobKind>(id)
        .map(|k| crate::mob::flees_when_attacked(k.0))
        .unwrap_or(false);
    if is_prey
        && let Ok(mut ai) = ecs.get::<&mut crate::mob_ai::MobAi>(id) {
            ai.state = crate::mob_ai::AiState::Flee {
                timer: crate::mob_ai::FLEE_TICKS,
            };
        }
}

/// Task 13 (bug-hardening, 2026-07-07) — a player hit landing on a Bear or
/// Hyena provokes it: `bear_ai`/`hyena_ai::on_hit_by_player` flip the
/// species AI into its `Aggro` state, which was dead code before this fix
/// (the state existed and ticked, but nothing ever called the function that
/// reaches it). Mirrors `spook_if_prey` above — a per-hit species-reaction
/// lookup shared by the melee path here and the arrow-hit path in
/// `entity::tick_projectiles`. No-op for any other species.
pub(crate) fn notify_hit_bear_or_hyena(ecs: &mut hecs::World, id: hecs::Entity, attacker_pidx: usize) {
    if let Ok(mut bear) = ecs.get::<&mut crate::bear_ai::BearData>(id) {
        crate::bear_ai::on_hit_by_player(&mut bear, attacker_pidx);
        return;
    }
    if let Ok(mut hyena) = ecs.get::<&mut crate::hyena_ai::HyenaData>(id) {
        crate::hyena_ai::on_hit_by_player(&mut hyena, attacker_pidx);
    }
}

/// Missing Health is supported by lightweight species/test entities.
/// A real dead body stays inert while its bounded death delivery waits.
pub(crate) fn entity_is_dead(ecs: &hecs::World, entity: hecs::Entity) -> bool {
    ecs.get::<&Health>(entity).is_ok_and(|health| health.is_dead())
}

/// A death retains the exact entity which owned its cargo and attribution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MobDeath {
    pub entity: hecs::Entity,
    pub kind: crate::mob::MobType,
    pub pos: Vec3,
    pub attacker: Option<Attacker>,
}

/// Remove dead entities from the ECS world. Returns a record for every mob that
/// died this tick, so the caller can:
///   1. spawn drop entities via `mob::drops_for` + `entity::spawn_item`,
///   2. credit the kill to the last-attacker pidx (or fall back to
///      nearest-player proximity if no player ever damaged the mob).
///
/// Non-mob dead entities (anything with `Health` but no `MobKind`) are
/// still despawned but produce no tuples.
#[cfg(test)]
pub fn despawn_dead(ecs: &mut hecs::World) -> Vec<MobDeath> {
    let dead: Vec<_> = ecs.query::<&Health>().iter()
        .filter(|(_, h)| h.is_dead()).map(|(entity, _)| entity).collect();
    dead.into_iter().filter_map(|entity| despawn_one_dead(ecs, entity)).collect()
}

/// Remove one still-dead candidate. Rescued entities are left untouched;
/// non-mobs are removed without producing a kill record.
pub(crate) fn despawn_one_dead(ecs: &mut hecs::World, entity: hecs::Entity) -> Option<MobDeath> {
    if !ecs.get::<&Health>(entity).ok()?.is_dead() { return None; }
    let kind = ecs.get::<&MobKind>(entity).ok().map(|k| k.0);
    let pos = ecs.get::<&Position>(entity).ok().map(|p| p.0);
    let attacker = ecs.get::<&LastAttacker>(entity).ok().map(|a| a.0);
    let _ = ecs.despawn(entity);
    Some(MobDeath { entity, kind: kind?, pos: pos?, attacker })
}

/// Hostile mob contact damage on one player body — every
/// `MobCategory::Hostile` mob within melee reach of `player_pos` hits for the
/// baseline melee damage, scaled by the difficulty table (W2), reduced by
/// `armour_points` (Spec 28e), and knocks the body back.
///
/// The one rule for both sides (MP-D2a): the client runs it on its local
/// players through [`tick_mob_attacks`] (which also wears their armour), and
/// `GameServer::tick` runs it on every joiner's server-held body, with the
/// armour points the joiner's input reports. Returns the mobs whose hit
/// LANDED (not merely in reach — the i-frame window can refuse one).
#[allow(clippy::too_many_arguments)]
pub fn hostile_melee_tick(
    ecs: &hecs::World,
    slot: usize,
    player_pos: Vec3,
    player_vel: &mut Vec3,
    combat: &mut PlayerCombat,
    armour_points: u8,
    difficulty: crate::survival::Difficulty,
    shield: &mut crate::shield::ShieldCtx,
) -> Vec<hecs::Entity> {
    if combat.dead {
        return Vec::new();
    }
    let contacts = hostiles_in_reach(ecs, player_pos, slot);
    land_hostile_contacts(&contacts, player_vel, combat, armour_points, difficulty, shield)
}

/// D4 slice 3 — one hostile mob in melee reach of a player body: the mob,
/// its species (the cause of the hit) and the horizontal-ish offset from it
/// to the body (the knockback's direction).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeleeContact {
    pub mob: hecs::Entity,
    pub kind: crate::mob::MobType,
    pub to_player: Vec3,
}

/// Every `MobCategory::Hostile` mob within melee reach of the body at
/// `player_pos`, in ECS order — the half of [`hostile_melee_tick`] that reads
/// the mobs. On a lent world the server finds a local body's contacts after
/// its entity physics and the host client lands them on its `PlayerSlot`
/// (`sim_mobs::SimEvent::HostileContacts`).
///
/// `slot` is the body's player slot: a neutral hostile (a bear,
/// `mob_ai::is_neutral`) is in reach only of the player it is angry with
/// (playtest 12-01, "bears only fight back").
pub fn hostiles_in_reach(ecs: &hecs::World, player_pos: Vec3, slot: usize) -> Vec<MeleeContact> {
    let mut out = Vec::new();
    for (id, (pos, kind, _hitbox)) in ecs.query::<(&Position, &MobKind, &Hitbox)>().iter() {
        if entity_is_dead(ecs, id) { continue; }
        if mob::mob_def(kind.0).category != MobCategory::Hostile {
            continue;
        }
        if crate::mob_ai::is_neutral(kind.0) && !angry_with(ecs, id, slot) {
            continue;
        }
        let to_player = player_pos - pos.0;
        let horiz_dist = Vec3::new(to_player.x, 0.0, to_player.z).length();
        if horiz_dist < HOSTILE_MELEE_RANGE && in_melee_height(to_player.y) {
            out.push(MeleeContact { mob: id, kind: kind.0, to_player });
        }
    }
    out
}

/// Whether the neutral mob `id` is angry with the player in `slot` (a bear in
/// its `Aggro` state for that player).
fn angry_with(ecs: &hecs::World, id: hecs::Entity, slot: usize) -> bool {
    ecs.get::<&crate::bear_ai::BearData>(id).is_ok_and(|d| {
        matches!(d.state, crate::bear_ai::BearAiState::Aggro { attacker_pidx, .. } if attacker_pidx == slot)
    })
}

/// The height band hostile melee reaches, `rise` being the player's feet above
/// the mob's: level with them up to a body height (1.8) above. The one band
/// for landing a hit ([`hostiles_in_reach`]) and for where a chaser holds at
/// the player's box (`mob_ai::melee_approach_step`).
pub(crate) fn in_melee_height(rise: f32) -> bool {
    (0.0..1.8).contains(&rise)
}

/// The other half of [`hostile_melee_tick`]: each contact hits for the
/// baseline melee damage (difficulty-scaled, armour-soaked) while the
/// i-frame window lets it, and a hit that lands knocks the body back.
/// Off-hand release (slice 5) — a contact from the front half of a raised
/// shield is blocked first (`PlayerCombat::shield_blocks`): no damage, no
/// knockback, not in the returned list (the mob did not land a hit), the
/// shield's wear in `shield.tally`. Returns the mobs whose hit landed.
pub fn land_hostile_contacts(
    contacts: &[MeleeContact],
    player_vel: &mut Vec3,
    combat: &mut PlayerCombat,
    armour_points: u8,
    difficulty: crate::survival::Difficulty,
    shield: &mut crate::shield::ShieldCtx,
) -> Vec<hecs::Entity> {
    let mut landed: Vec<hecs::Entity> = Vec::new();
    if combat.dead {
        return landed;
    }
    for c in contacts {
        let raw = crate::survival::scale_mob_damage(hostile_melee_damage(c.kind), difficulty);
        let damage = crate::armour::damage_after_armour(raw, armour_points);
        // The attacker's position is the body's less the offset the contact
        // carries (`to_player = player_pos - mob_pos`).
        if let Some(guard) = shield.guard
            && combat.shield_blocks(shield, guard.victim - c.to_player, raw)
        {
            continue;
        }
        if combat.take_damage_from(damage, crate::survival::DamageCause::Mob(c.kind)) {
            // Knockback away from the attacker.
            let kb_dir = Vec3::new(c.to_player.x, 0.0, c.to_player.z).normalize_or_zero();
            player_vel.x += kb_dir.x * KNOCKBACK_BASE;
            player_vel.y += 0.3;
            player_vel.z += kb_dir.z * KNOCKBACK_BASE;
            landed.push(c.mob);
        }
    }
    landed
}

/// [`hostile_melee_tick`] on a local player: their equipped armour soaks the
/// hit and wears one durability per landed hit (Spec 28e).
///
/// Returns the mobs that actually LANDED damage this call so the caller can
/// feed downstream "the player was attacked by M" events — Task 8b uses
/// this to rally the player's tamed wolves into their revenge pivot.
pub fn tick_mob_attacks(
    ecs: &hecs::World,
    index: usize,
    slot: &mut crate::player_slot::PlayerSlot,
    difficulty: crate::survival::Difficulty,
) -> Vec<hecs::Entity> {
    if slot.combat.dead {
        return Vec::new();
    }
    let contacts = hostiles_in_reach(ecs, slot.player.pos, index);
    land_mob_attacks(&contacts, slot, difficulty)
}

/// [`tick_mob_attacks`] from contacts found already ([`hostiles_in_reach`]):
/// a local player's armour soaks each landed hit and wears once per hit.
pub fn land_mob_attacks(
    contacts: &[MeleeContact],
    slot: &mut crate::player_slot::PlayerSlot,
    difficulty: crate::survival::Difficulty,
) -> Vec<hecs::Entity> {
    let points = slot.total_armour_points();
    let mut shield = slot.shield_ctx();
    let landed = land_hostile_contacts(contacts, &mut slot.player.velocity, &mut slot.combat, points, difficulty, &mut shield);
    for _ in &landed {
        slot.wear_armour();
    }
    slot.settle_shield(shield);
    landed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review D2b LOW-7 — a death this client computed itself (generic) is
    /// named by the server's `DiedOf` arriving after; a named cause stays,
    /// and an alive body simply dies of it.
    #[test]
    fn the_servers_death_cause_names_a_generic_death_screen() {
        use crate::survival::DamageCause;
        let mut c = PlayerCombat::new();
        c.die(DamageCause::Generic);
        c.died_of(DamageCause::Mob(crate::mob::MobType::Brigand));
        assert!(c.dead);
        assert_eq!(c.last_damage, DamageCause::Mob(crate::mob::MobType::Brigand));
        c.died_of(DamageCause::Lava);
        assert_eq!(c.last_damage, DamageCause::Mob(crate::mob::MobType::Brigand), "a named cause stays");
        let mut alive = PlayerCombat::new();
        alive.died_of(DamageCause::Fall);
        assert!(alive.dead);
        assert_eq!(alive.last_damage, DamageCause::Fall);
    }

    /// MP-D2b + review D2b MEDIUM-1 / LOW-5 — the one attribution rule.
    #[test]
    fn kill_attribution_credits_the_hitter_and_otherwise_the_nearest_living_player() {
        let at = Vec3::ZERO;
        let host = [(Vec3::new(3.0, 0.0, 0.0), false)];
        let joiner = [JoinerBody { slot: 2, generation: 7, pos: Vec3::new(1.0, 0.0, 0.0) }];
        // A joiner's hit is that joiner's, however near the host stands.
        assert_eq!(
            attribute_kill(Some(Attacker::Remote { slot: 2, generation: 7 }), at, &host, &[]),
            KillCredit::Remote { slot: 2, generation: 7, nearest: false }
        );
        // A departed joiner's hit credits nobody — not the host beside it,
        // not a joiner beside it.
        assert_eq!(attribute_kill(Some(Attacker::Departed), at, &host, &joiner), KillCredit::Nobody);
        // No player's hit: the nearest living player — here the joiner.
        assert_eq!(
            attribute_kill(None, at, &host, &joiner),
            KillCredit::Remote { slot: 2, generation: 7, nearest: true }
        );
        // …and the host's player when it stands nearer.
        let near_host = [(Vec3::new(0.5, 0.0, 0.0), false)];
        assert_eq!(attribute_kill(None, at, &near_host, &joiner), KillCredit::Local(0));
        // A dead local hitter falls back the same way.
        let dead_host = [(Vec3::new(0.5, 0.0, 0.0), true)];
        assert_eq!(
            attribute_kill(Some(Attacker::Local(0)), at, &dead_host, &joiner),
            KillCredit::Remote { slot: 2, generation: 7, nearest: true }
        );
        assert_eq!(attribute_kill(None, at, &dead_host, &[]), KillCredit::Nobody);
    }
    use crate::entity::{self, MobKind, Position};
    use crate::mob::MobType;

    // --- Health ---

    #[test]
    fn health_take_damage_reduces_and_flags_flash() {
        let mut h = Health::new(20.0);
        let hit = h.take_damage(5.0);
        assert!(hit);
        assert_eq!(h.current, 15.0);
        assert!(h.is_flashing());
        assert!(!h.is_dead());
    }

    #[test]
    fn health_invulnerability_blocks_second_hit() {
        let mut h = Health::new(20.0);
        assert!(h.take_damage(3.0));
        // While invulnerable, a follow-up hit must be ignored.
        assert!(!h.take_damage(5.0));
        assert_eq!(h.current, 17.0);
    }

    // --- Player i-frames: Minecraft rule (W2 review) ---

    #[test]
    fn iframe_larger_hit_applies_only_the_excess() {
        // 4 dmg mob hit, then a 10 dmg fall inside the window: only the 6
        // beyond the first hit applies (total 10 lost).
        let mut c = PlayerCombat::new();
        assert!(c.take_damage_from(4.0, crate::survival::DamageCause::Generic));
        assert!((c.health - 16.0).abs() < 1e-4);
        assert!(c.take_damage_from(10.0, crate::survival::DamageCause::Fall));
        assert!((c.health - 10.0).abs() < 1e-4, "6 extra applied, got {}", c.health);
        assert_eq!(c.last_damage, crate::survival::DamageCause::Fall);
        // The window was not restarted, and a third equal hit is ignored.
        assert!(!c.take_damage_from(10.0, crate::survival::DamageCause::Fall));
        assert!((c.health - 10.0).abs() < 1e-4);
    }

    #[test]
    fn iframe_smaller_or_equal_hit_is_ignored() {
        let mut c = PlayerCombat::new();
        assert!(c.take_damage_from(4.0, crate::survival::DamageCause::Generic));
        assert!(!c.take_damage_from(3.0, crate::survival::DamageCause::Drowning));
        assert!(!c.take_damage_from(4.0, crate::survival::DamageCause::Fall));
        assert!((c.health - 16.0).abs() < 1e-4, "nothing extra applied, got {}", c.health);
        assert_eq!(c.last_damage, crate::survival::DamageCause::Generic);
    }

    #[test]
    fn iframe_window_expiry_allows_a_fresh_full_hit() {
        let mut c = PlayerCombat::new();
        c.take_damage_from(4.0, crate::survival::DamageCause::Generic);
        for _ in 0..INVINCIBILITY_TICKS {
            c.tick(false);
        }
        assert!(c.take_damage_from(3.0, crate::survival::DamageCause::Fall));
        assert!((c.health - 13.0).abs() < 1e-4);
    }

    #[test]
    fn iframe_excess_hit_can_kill() {
        let mut c = PlayerCombat::new();
        c.take_damage_from(4.0, crate::survival::DamageCause::Generic);
        assert!(c.take_damage_from(30.0, crate::survival::DamageCause::Fall));
        assert!(c.dead && c.just_died);
    }

    #[test]
    fn health_invulnerability_expires_after_frames() {
        let mut h = Health::new(20.0);
        h.take_damage(3.0);
        for _ in 0..INVINCIBILITY_TICKS {
            h.tick();
        }
        // Next tick clears the timer; a fresh hit should land now.
        assert!(h.take_damage(2.0));
        assert_eq!(h.current, 15.0);
    }

    #[test]
    fn health_clamps_at_zero_and_flags_dead() {
        let mut h = Health::new(4.0);
        h.take_damage(10.0);
        assert_eq!(h.current, 0.0);
        assert!(h.is_dead());
    }

    // --- PlayerCombat ---

    #[test]
    fn player_combat_death_sets_the_just_died_one_shot() {
        let mut p = PlayerCombat::new();
        p.take_damage(25.0);
        assert!(p.dead);
        assert_eq!(p.health, 0.0);
        assert!(p.just_died, "death tick must set the just_died one-shot");
    }

    #[test]
    fn die_kills_outright_once_and_records_the_cause() {
        use crate::survival::DamageCause;
        let mut p = PlayerCombat::new();
        p.invincible_timer = 5; // mid-invulnerability makes no difference
        p.die(DamageCause::Fall);
        assert!(p.dead && p.just_died);
        assert_eq!(p.health, 0.0);
        assert_eq!(p.last_damage, DamageCause::Fall);
        p.just_died = false; // consumed
        p.die(DamageCause::Drowning);
        assert!(!p.just_died, "already dead: no second death transition");
        assert_eq!(p.last_damage, DamageCause::Fall, "nor a rewritten cause");
    }

    #[test]
    fn player_combat_just_died_clears_after_consumer_flips_it() {
        // The just_died flag is a one-shot: callers consume + clear.
        let mut p = PlayerCombat::new();
        p.take_damage(25.0);
        assert!(p.just_died);
        p.just_died = false; // consumed
        // Subsequent ticks of the dead state must not re-set it.
        for _ in 0..10 {
            p.tick(false);
        }
        assert!(!p.just_died);
        assert!(p.dead);
    }

    #[test]
    fn death_screen_waits_for_respawn_request() {
        // W2 owner decision 2026-10-06 — no auto-respawn: however long the
        // player sits on the death screen, they stay dead until they choose.
        let mut p = PlayerCombat::new();
        assert!(!p.request_respawn(), "alive: a press must not queue a respawn");
        assert!(!p.respawn_requested);
        p.take_damage(25.0);
        for _ in 0..2000 {
            p.tick(false);
        }
        assert!(p.dead);
        assert!(!p.should_respawn(), "time alone must never respawn the player");
        assert!(p.request_respawn());
        assert!(p.should_respawn());
        p.respawn();
        assert!(!p.dead);
        assert!(!p.respawn_requested, "respawn() consumes the request");
        assert!(!p.should_respawn());
    }

    /// Creative never cancels a death that has happened: a body that died before
    /// Creative (its death handled: the grave, the death screen) stays dead under
    /// `keep_creative_whole`, however many ticks run, until Respawn.
    #[test]
    fn keep_creative_whole_never_clears_a_recorded_death() {
        let mut p = PlayerCombat::new();
        p.die(crate::survival::DamageCause::Generic);
        p.just_died = false; // the death loop handled it
        for _ in 0..3 {
            p.keep_creative_whole();
        }
        assert!(p.dead, "Creative does not revive a dead body");
        assert_eq!(p.health, 0.0);
        assert!(p.request_respawn(), "Respawn is the way back");
        p.respawn();
        p.keep_creative_whole();
        assert!(!p.dead);
        assert_eq!(p.health, p.max_health);
    }

    /// A living Creative body is kept whole: a lethal hit between two ticks of the
    /// exemption does not leave it dead. It does not land at all, nor does a
    /// reported loss; out of Creative, hits land again.
    #[test]
    fn a_living_creative_body_is_never_killed() {
        let mut p = PlayerCombat::new();
        p.keep_creative_whole();
        p.take_damage(1000.0);
        p.keep_creative_whole();
        assert!(!p.dead);
        assert_eq!(p.health, p.max_health);
        assert!(!p.take_damage(1000.0), "no hit lands in Creative");
        assert!(!p.apply_reported_change(-50.0), "nor a reported loss");
        assert!(!p.dead && !p.just_died);
        p.leave_creative();
        assert!(p.take_damage(5.0), "out of Creative, hits land again");
    }

    #[test]
    fn player_combat_respawn_restores_full_health() {
        let mut p = PlayerCombat::new();
        p.take_damage(25.0);
        p.respawn();
        assert!(!p.dead);
        assert_eq!(p.health, p.max_health);
    }

    #[test]
    fn heal_clamps_to_max_health() {
        let mut p = PlayerCombat::new();
        p.take_damage(8.0);
        assert_eq!(p.health, 12.0);
        let restored = p.heal(20.0);
        assert_eq!(restored, 8.0);
        assert_eq!(p.health, p.max_health);
    }

    #[test]
    fn poison_drains_health_at_intervals_with_floor() {
        let mut p = PlayerCombat::new();
        p.apply_poison(POISON_DURATION_TICKS);
        assert!(p.is_poisoned());
        // Run the full poison duration. Health should drop but never below
        // POISON_HEALTH_FLOOR.
        for _ in 0..POISON_DURATION_TICKS {
            p.tick(false);
        }
        assert!(!p.is_poisoned());
        assert!(p.health >= POISON_HEALTH_FLOOR);
        assert!(p.health < p.max_health, "poison should have done some damage");
    }

    #[test]
    fn poison_cannot_kill() {
        let mut p = PlayerCombat::new();
        // Start with very low health.
        p.health = 1.0;
        p.apply_poison(POISON_DURATION_TICKS * 10);
        for _ in 0..(POISON_DURATION_TICKS * 10) {
            p.tick(false);
        }
        assert!(!p.dead, "poison alone must not kill");
        assert!(p.health >= POISON_HEALTH_FLOOR);
    }

    #[test]
    fn poison_apply_takes_longer_of_two_durations() {
        let mut p = PlayerCombat::new();
        p.apply_poison(60);
        p.apply_poison(20);
        assert_eq!(p.poison_ticks, 60, "shorter follow-up must not cut existing");
        p.apply_poison(120);
        assert_eq!(p.poison_ticks, 120, "longer follow-up extends");
    }

    #[test]
    fn poison_apply_no_op_when_dead() {
        let mut p = PlayerCombat::new();
        p.take_damage(25.0);
        assert!(p.dead);
        p.apply_poison(60);
        assert!(!p.is_poisoned());
    }

    #[test]
    fn heal_no_op_when_dead() {
        let mut p = PlayerCombat::new();
        p.take_damage(25.0);
        assert!(p.dead);
        let restored = p.heal(5.0);
        assert_eq!(restored, 0.0);
        assert_eq!(p.health, 0.0);
    }

    #[test]
    fn player_combat_attack_cooldown_expires() {
        let mut p = PlayerCombat::new();
        p.attack_cooldown = ATTACK_COOLDOWN;
        assert!(!p.can_attack());
        for _ in 0..ATTACK_COOLDOWN {
            p.tick(false);
        }
        assert!(p.can_attack());
    }

    // --- despawn_dead ---

    #[test]
    fn despawn_dead_removes_entities_with_zero_health() {
        let mut ecs = hecs::World::new();
        entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(0.0, 64.0, 0.0));
        entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(1.0, 64.0, 0.0));
        // Kill the first one directly.
        let first: hecs::Entity = ecs
            .query::<&Position>()
            .iter()
            .next()
            .map(|(id, _)| id)
            .unwrap();
        {
            let mut h = ecs.get::<&mut Health>(first).unwrap();
            h.current = 0.0;
        }
        let deaths = despawn_dead(&mut ecs);
        assert_eq!(deaths.len(), 1);
        assert_eq!(deaths[0].entity, first, "the death retains the exact entity identity");
        assert_eq!(deaths[0].kind, MobType::Brigand);
        assert_eq!(ecs.query::<&MobKind>().iter().count(), 1);
    }

    #[test]
    fn despawn_dead_returns_position_of_each_dead_mob() {
        let mut ecs = hecs::World::new();
        entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(7.0, 64.0, 3.0));
        entity::spawn_mob(&mut ecs, MobType::Pig, Vec3::new(-1.0, 64.0, 9.0));
        // Kill both.
        let ids: Vec<hecs::Entity> = ecs
            .query::<&Position>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            ecs.get::<&mut Health>(id).unwrap().current = 0.0;
        }
        let deaths = despawn_dead(&mut ecs);
        assert_eq!(deaths.len(), 2);
        let kinds: Vec<MobType> = deaths.iter().map(|death| death.kind).collect();
        assert!(kinds.contains(&MobType::Cow));
        assert!(kinds.contains(&MobType::Pig));
        // Positions preserved.
        let positions: Vec<Vec3> = deaths.iter().map(|death| death.pos).collect();
        assert!(positions.iter().any(|p| (p.x - 7.0).abs() < 1e-3));
        assert!(positions.iter().any(|p| (p.x + 1.0).abs() < 1e-3));
    }

    #[test]
    fn despawn_dead_includes_last_attacker_when_stamped() {
        // A Cow stamped with LastAttacker(3) should surface that pidx
        // in the despawn_dead tuple. Drives the bounty-board
        // attribution path.
        let mut ecs = hecs::World::new();
        let cow = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 0.0));
        let _ = ecs.insert_one(cow, LastAttacker(Attacker::Local(3)));
        ecs.get::<&mut Health>(cow).unwrap().current = 0.0;
        let deaths = despawn_dead(&mut ecs);
        assert_eq!(deaths.len(), 1);
        assert_eq!(deaths[0].attacker, Some(Attacker::Local(3)), "LastAttacker pidx should propagate");
    }

    #[test]
    fn despawn_dead_no_attacker_returns_none() {
        // No-player-damage death (mob-on-mob, suffocation, fall) →
        // None. Caller falls back to nearest-player proximity.
        let mut ecs = hecs::World::new();
        let pig = entity::spawn_mob(&mut ecs, MobType::Pig, Vec3::new(0.0, 64.0, 0.0));
        ecs.get::<&mut Health>(pig).unwrap().current = 0.0;
        let deaths = despawn_dead(&mut ecs);
        assert_eq!(deaths.len(), 1);
        assert_eq!(deaths[0].attacker, None);
    }

    #[test]
    fn player_attack_stamps_last_attacker_on_damage() {
        // Setting up a mob in front of a player; a successful melee
        // hit should land a LastAttacker(7) component.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let mob_pos = Vec3::new(0.0, 64.0, 2.0);
        let cow = entity::spawn_mob(&mut ecs, MobType::Cow, mob_pos);

        let mut combat = PlayerCombat::new();
        let hit = player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 7,
        );
        assert!(hit, "should have hit the cow in front");
        let attacker = ecs.get::<&LastAttacker>(cow).expect("LastAttacker should be stamped");
        assert_eq!(attacker.0, Attacker::Local(7));
    }

    #[test]
    fn player_attack_spooks_prey_into_fleeing() {
        // P2 — striking a cow flips it into Flee so it bolts away.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let cow = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 2.0));
        let mut combat = PlayerCombat::new();
        assert!(player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 1,
        ));
        let ai = ecs.get::<&crate::mob_ai::MobAi>(cow).expect("cow has MobAi");
        assert!(
            matches!(ai.state, crate::mob_ai::AiState::Flee { .. }),
            "a struck prey animal should flee"
        );
    }

    #[test]
    fn player_attack_provokes_bear_into_aggro() {
        // Task 13 — a melee hit on a Bear must enter Aggro targeting the
        // attacking player's slot. Before this fix, `on_hit_by_player` was
        // never called, so hitting a Bear did nothing.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let bear = entity::spawn_mob(&mut ecs, MobType::Bear, Vec3::new(0.0, 64.0, 2.0));
        let mut combat = PlayerCombat::new();
        assert!(player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 9,
        ));
        let data = ecs.get::<&crate::bear_ai::BearData>(bear).expect("bear has BearData");
        match data.state {
            crate::bear_ai::BearAiState::Aggro { ticks_remaining, attacker_pidx } => {
                assert_eq!(ticks_remaining, crate::bear_ai::AGGRO_DURATION_TICKS);
                assert_eq!(attacker_pidx, 9);
            }
            other => panic!("expected Aggro after being hit, got {other:?}"),
        }
    }

    #[test]
    fn player_attack_provokes_hyena_into_aggro() {
        // Same wiring, Hyena side.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let hyena = entity::spawn_mob(&mut ecs, MobType::Hyena, Vec3::new(0.0, 64.0, 2.0));
        let mut combat = PlayerCombat::new();
        assert!(player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 2,
        ));
        let data = ecs.get::<&crate::hyena_ai::HyenaData>(hyena).expect("hyena has HyenaData");
        match data.state {
            crate::hyena_ai::HyenaAiState::Aggro { ticks_remaining, attacker_pidx } => {
                assert_eq!(ticks_remaining, crate::hyena_ai::AGGRO_DURATION_TICKS);
                assert_eq!(attacker_pidx, 2);
            }
            other => panic!("expected Aggro after being hit, got {other:?}"),
        }
    }

    #[test]
    fn player_attack_does_not_spook_non_prey() {
        // A Bear is neutral-aggressive, not prey — it must NOT flee when hit.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let bear = entity::spawn_mob(&mut ecs, MobType::Bear, Vec3::new(0.0, 64.0, 2.0));
        let mut combat = PlayerCombat::new();
        assert!(player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 1,
        ));
        let ai = ecs.get::<&crate::mob_ai::MobAi>(bear).expect("bear has MobAi");
        assert!(
            !matches!(ai.state, crate::mob_ai::AiState::Flee { .. }),
            "a non-prey mob should not flee"
        );
    }

    #[test]
    fn in_swing_arc_respects_reach_and_cone() {
        let look = Vec3::new(0.0, 0.0, 1.0);
        assert!(in_swing_arc(Vec3::new(0.0, 0.0, 2.0), look, 3.0, 0.5), "in front, in reach");
        assert!(!in_swing_arc(Vec3::new(0.0, 0.0, 5.0), look, 3.0, 0.5), "too far");
        assert!(!in_swing_arc(Vec3::new(0.0, 0.0, -2.0), look, 3.0, 0.5), "behind");
        assert!(!in_swing_arc(Vec3::new(3.0, 0.0, 0.1), look, 3.0, 0.5), "off to the side");
    }

    #[test]
    fn sweep_attack_also_hits_other_mobs_in_the_arc() {
        // #23 — two cows in front within the swing arc; the closer is the
        // primary, the other should take sweep damage (both end up stamped).
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let near = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 1.5));
        let far = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.3, 64.0, 2.0));

        let mut combat = PlayerCombat::new();
        let hit = player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 7,
        );
        assert!(hit, "primary hit lands");
        assert!(ecs.get::<&LastAttacker>(near).is_ok(), "primary stamped");
        assert!(
            ecs.get::<&LastAttacker>(far).is_ok(),
            "the second mob in the arc took sweep damage too"
        );
    }

    #[test]
    fn sweep_spares_a_mob_behind_the_player() {
        // A mob behind the player must NOT be swept (cone gate).
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let front = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 1.5));
        let behind = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, -1.5));
        let mut combat = PlayerCombat::new();
        player_attack(&mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 7);
        assert!(ecs.get::<&LastAttacker>(front).is_ok(), "front cow hit");
        assert!(ecs.get::<&LastAttacker>(behind).is_err(), "cow behind is spared");
    }

    /// Spawn a Wolf owned by `owner` at `pos`. `spawn_mob` auto-attaches an
    /// untamed `WolfData`; overwrite it with a tamed one.
    fn spawn_owned_wolf(ecs: &mut hecs::World, pos: Vec3, owner: &str) -> hecs::Entity {
        let wolf = entity::spawn_mob(ecs, MobType::Wolf, pos);
        let mut wd = crate::wolf::WolfData::untamed();
        wd.ownership.owner_pubkey = owner.into();
        let _ = ecs.insert_one(wolf, wd);
        wolf
    }

    #[test]
    fn sweep_spares_the_attackers_own_pet_in_the_arc() {
        // 1C no-friendly-fire — an assisting pet standing beside a legitimate
        // primary target must NOT take sweep damage (nor be LastAttacker-
        // stamped) while its owner isn't sneaking. Geometry mirrors
        // `sweep_attack_also_hits_other_mobs_in_the_arc`: the cow at z=1.5 is
        // the closer primary, the pet at (0.3, 2.0) is inside the sweep arc.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let cow = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 1.5));
        let pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.3, 64.0, 2.0), "local-player-7");

        let pet_hp = ecs.get::<&Health>(pet).unwrap().current;
        let mut combat = PlayerCombat::new();
        let hit = player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 7,
        );
        assert!(hit, "primary hit on the cow still lands");
        assert!(ecs.get::<&LastAttacker>(cow).is_ok(), "primary stamped");
        assert_eq!(
            ecs.get::<&Health>(pet).unwrap().current,
            pet_hp,
            "own pet in the sweep arc must take no sweep damage while not sneaking"
        );
        assert!(
            ecs.get::<&LastAttacker>(pet).is_err(),
            "a shielded sweep must not stamp LastAttacker on the pet"
        );
    }

    #[test]
    fn sweep_hits_own_pet_when_sneaking() {
        // Sneaking is the deliberate-hit bypass — the sweep must land on the
        // attacker's own pet too.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let _cow = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 1.5));
        let pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.3, 64.0, 2.0), "local-player-7");

        let pet_hp = ecs.get::<&Health>(pet).unwrap().current;
        let mut combat = PlayerCombat::new();
        let hit = player_attack(
            &mut ecs, player_pos, look_dir, true, false, true, &mut combat, 5.0, 7,
        );
        assert!(hit, "primary hit lands");
        assert!(
            ecs.get::<&Health>(pet).unwrap().current < pet_hp,
            "sneaking bypasses the shield — sweep damage lands on the own pet"
        );
    }

    #[test]
    fn sweep_still_hits_another_players_pet_in_the_arc() {
        // Only the ATTACKER'S own pets are shielded — a pet owned by a
        // different player takes normal sweep damage.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let _cow = entity::spawn_mob(&mut ecs, MobType::Cow, Vec3::new(0.0, 64.0, 1.5));
        let pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.3, 64.0, 2.0), "local-player-9");

        let pet_hp = ecs.get::<&Health>(pet).unwrap().current;
        let mut combat = PlayerCombat::new();
        // Attacker is player 7, not sneaking; the wolf belongs to player 9.
        let hit = player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 7,
        );
        assert!(hit, "primary hit lands");
        assert!(
            ecs.get::<&Health>(pet).unwrap().current < pet_hp,
            "another player's pet in the arc still takes sweep damage"
        );
        assert!(
            ecs.get::<&LastAttacker>(pet).is_ok(),
            "the swept non-own pet is stamped normally"
        );
    }

    // --- Task 8 (bug-hardening, 2026-07-07) — own pets body-block attacks:
    // retarget instead of cancelling. `find_attack_target_for_swing` must
    // skip the attacker's own tamed pet/steed when it's the NEAREST cone
    // candidate, picking the next-nearest (the actual hostile) instead of
    // returning nothing (the old `own_pet_shielded` cancel-the-swing bug).

    #[test]
    fn swing_target_skips_own_pet_for_the_hostile_behind_it_when_not_sneaking() {
        // The wolf body-blocks at 1.8 blocks (nearer than the hostile just
        // inside reach at 2.9 — `ATTACK_REACH` is 3.0, and the pick's 3D
        // distance includes half the hostile's hitbox height, so 2.9 keeps it
        // just inside), both in the same forward cone. Not sneaking → the
        // hostile is picked.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let hostile = entity::spawn_mob(&mut ecs, MobType::Hyena, Vec3::new(0.0, 64.0, 2.9));
        let _pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.0, 64.0, 1.8), "local-player-7");

        let picked = find_attack_target_for_swing(
            &ecs, player_pos, look_dir, "local-player-7", 7, false,
        );
        assert_eq!(
            picked.map(|(id, _)| id),
            Some(hostile),
            "own pet body-blocking the hostile must be skipped, not cancel the swing"
        );
    }

    #[test]
    fn swing_target_picks_own_pet_when_sneaking() {
        // Sneaking is the deliberate-hit signal — the nearer own pet stays
        // targetable, same as before.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let _hostile = entity::spawn_mob(&mut ecs, MobType::Hyena, Vec3::new(0.0, 64.0, 2.9));
        let pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.0, 64.0, 1.8), "local-player-7");

        let picked = find_attack_target_for_swing(
            &ecs, player_pos, look_dir, "local-player-7", 7, true,
        );
        assert_eq!(
            picked.map(|(id, _)| id),
            Some(pet),
            "sneaking keeps the own pet targetable (preserves the deliberate-cull path)"
        );
    }

    #[test]
    fn swing_target_still_prefers_own_pet_when_it_is_the_only_candidate() {
        // No hostile in the cone at all — not sneaking still means no
        // target (never falls through to some entity outside reach/cone),
        // matching the old shield's net effect for this specific case.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let _pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.0, 64.0, 1.8), "local-player-7");

        let picked = find_attack_target_for_swing(
            &ecs, player_pos, look_dir, "local-player-7", 7, false,
        );
        assert!(picked.is_none(), "no other candidate in the cone — no target");
    }

    // --- Task 9 (bug-hardening, 2026-07-07) — a perched parrot is cosmetic
    // (pinned to the owner's shoulder) and must never be picked by either
    // selector, sneaking or not — unlike the Task 8 own-pet gate above, which
    // sneaking deliberately bypasses.

    fn spawn_perched_parrot(ecs: &mut hecs::World, pos: Vec3, owner: &str) -> hecs::Entity {
        let parrot = entity::spawn_mob(ecs, MobType::Parrot, pos);
        let mut data = crate::companion::CompanionData::untamed();
        data.ownership.owner_pubkey = owner.into();
        data.state = crate::companion::CompanionState::Perch;
        let _ = ecs.insert_one(parrot, data);
        parrot
    }

    #[test]
    fn swing_target_never_picks_a_perched_parrot_even_when_sneaking() {
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        // Right at the camera, well inside reach and the cone — exactly where
        // the unrotated shoulder offset used to put it.
        let _parrot = spawn_perched_parrot(&mut ecs, Vec3::new(0.0, 64.0, 0.5), "local-player-7");

        let not_sneaking = find_attack_target_for_swing(
            &ecs, player_pos, look_dir, "local-player-7", 7, false,
        );
        assert!(not_sneaking.is_none(), "perched parrot must not be swung at while not sneaking");

        let sneaking = find_attack_target_for_swing(
            &ecs, player_pos, look_dir, "local-player-7", 7, true,
        );
        assert!(
            sneaking.is_none(),
            "sneaking bypasses the Task 8 own-pet gate but must NOT surface a perched parrot"
        );
    }

    #[test]
    fn interaction_picker_never_picks_a_perched_parrot() {
        // `find_attack_target` is the unfiltered picker the right-click
        // interactions (mount/feed/lead/pack/tame) use — it deliberately DOES
        // want the owner's own pets, but a perched parrot is cosmetic and
        // must still be excluded.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let _parrot = spawn_perched_parrot(&mut ecs, Vec3::new(0.0, 64.0, 0.5), "local-player-7");

        let picked = find_attack_target(&ecs, player_pos, look_dir);
        assert!(picked.is_none(), "perched parrot must be invisible to the interaction picker too");
    }

    #[test]
    fn swing_target_falls_through_a_perched_parrot_to_the_hostile_behind_it() {
        // The perched parrot sits nearer than the hostile — same body-block
        // shape as the Task 8 own-pet case — but must be skipped unconditionally.
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let hostile = entity::spawn_mob(&mut ecs, MobType::Hyena, Vec3::new(0.0, 64.0, 2.9));
        let _parrot = spawn_perched_parrot(&mut ecs, Vec3::new(0.0, 64.0, 0.5), "local-player-7");

        let picked = find_attack_target_for_swing(
            &ecs, player_pos, look_dir, "local-player-7", 7, true,
        );
        assert_eq!(
            picked.map(|(id, _)| id),
            Some(hostile),
            "perched parrot must never body-block a swing, even sneaking"
        );
    }

    #[test]
    fn own_pet_body_block_no_longer_falls_through_to_block_break_via_player_attack() {
        // End-to-end via `player_attack` (what the melee arm actually calls):
        // damage lands on the hostile behind the body-blocking pet, and the
        // pet is untouched, instead of `player_attack` returning false (which
        // used to make the melee arm fall through to mining the block behind
        // the enemy).
        let mut ecs = hecs::World::new();
        let player_pos = Vec3::new(0.0, 64.0, 0.0);
        let look_dir = Vec3::new(0.0, 0.0, 1.0);
        let hostile = entity::spawn_mob(&mut ecs, MobType::Hyena, Vec3::new(0.0, 64.0, 2.9));
        let pet = spawn_owned_wolf(&mut ecs, Vec3::new(0.0, 64.0, 1.8), "local-player-7");
        let hostile_hp = ecs.get::<&Health>(hostile).unwrap().current;
        let pet_hp = ecs.get::<&Health>(pet).unwrap().current;

        let mut combat = PlayerCombat::new();
        let hit = player_attack(
            &mut ecs, player_pos, look_dir, true, false, false, &mut combat, 5.0, 7,
        );

        assert!(hit, "the swing lands on the hostile instead of being cancelled");
        assert!(
            ecs.get::<&Health>(hostile).unwrap().current < hostile_hp,
            "damage lands on the hostile behind the body-blocking pet"
        );
        assert_eq!(
            ecs.get::<&Health>(pet).unwrap().current,
            pet_hp,
            "the body-blocking pet itself takes no damage while not sneaking"
        );
    }

    // --- tick_mob_attacks ---

    // --- Hunger tests (Wave 24) ---

    #[test]
    fn hunger_drains_at_interval() {
        let mut combat = PlayerCombat::new();
        assert_eq!(combat.hunger, 20);
        // Tick exactly HUNGER_DRAIN_INTERVAL_TICKS times.
        for _ in 0..HUNGER_DRAIN_INTERVAL_TICKS {
            combat.tick(false);
        }
        assert_eq!(combat.hunger, 19, "hunger should drop by 1 after one full interval");
    }

    #[test]
    fn hunger_no_drain_when_dead() {
        let mut combat = PlayerCombat::new();
        combat.dead = true;
        for _ in 0..(HUNGER_DRAIN_INTERVAL_TICKS * 2) {
            combat.tick(false);
        }
        assert_eq!(combat.hunger, 20, "dead players don't get hungry");
    }

    #[test]
    fn passive_regen_costs_hunger() {
        let mut combat = PlayerCombat::new();
        combat.health = 10.0;
        // Hunger = 20 (well-fed), health below max → regen kicks in.
        for _ in 0..HEALTH_REGEN_INTERVAL_TICKS {
            combat.tick(false);
        }
        assert_eq!(combat.health, 11.0, "regen should restore 1 HP");
        assert_eq!(combat.hunger, 19, "regen should cost 1 hunger");
    }

    #[test]
    fn passive_regen_skipped_when_hungry() {
        let mut combat = PlayerCombat::new();
        combat.health = 10.0;
        combat.hunger = 10; // below threshold
        for _ in 0..(HEALTH_REGEN_INTERVAL_TICKS * 2) {
            combat.tick(false);
        }
        assert_eq!(combat.health, 10.0, "no regen when below hunger threshold");
    }

    #[test]
    fn passive_regen_skipped_when_poisoned() {
        let mut combat = PlayerCombat::new();
        combat.health = 10.0;
        combat.apply_poison(POISON_DAMAGE_INTERVAL_TICKS * 4);
        for _ in 0..HEALTH_REGEN_INTERVAL_TICKS {
            combat.tick(false);
        }
        // Poison drains; regen suppressed.
        assert!(combat.health <= 10.0, "regen must not run while poisoned");
    }

    #[test]
    fn starvation_damages_at_zero_hunger_with_floor() {
        let mut combat = PlayerCombat::new();
        combat.hunger = 0;
        // Tick long enough to dip below the floor without it.
        for _ in 0..(STARVATION_INTERVAL_TICKS * 50) {
            combat.tick(false);
        }
        // W2 — default floor is Normal's 1 HP (difficulty table); the
        // per-difficulty floors are covered in `survival::tests`.
        assert_eq!(combat.health, 1.0,
            "starvation must floor at Normal's 1 HP by default (cannot kill)");
        assert!(!combat.dead);
    }

    #[test]
    fn starvation_no_damage_when_fed() {
        let mut combat = PlayerCombat::new();
        combat.hunger = 5; // above zero, below regen threshold
        let start = combat.health;
        for _ in 0..(STARVATION_INTERVAL_TICKS * 5) {
            combat.tick(false);
        }
        assert_eq!(combat.health, start, "no starvation damage when hunger > 0");
    }

    #[test]
    fn feed_clamps_to_max_hunger() {
        let mut combat = PlayerCombat::new();
        combat.hunger = 18;
        let added = combat.feed(10);
        assert_eq!(added, 2, "should only add up to max_hunger");
        assert_eq!(combat.hunger, 20);
    }

    #[test]
    fn feed_no_op_when_dead() {
        let mut combat = PlayerCombat::new();
        combat.hunger = 5;
        combat.dead = true;
        let added = combat.feed(10);
        assert_eq!(added, 0);
        assert_eq!(combat.hunger, 5);
    }

    #[test]
    fn respawn_restores_hunger() {
        let mut combat = PlayerCombat::new();
        combat.hunger = 0;
        combat.hunger_drain_ticks = 100;
        combat.starvation_ticks = 30;
        combat.dead = true;
        combat.respawn();
        assert_eq!(combat.hunger, combat.max_hunger);
        assert_eq!(combat.hunger_drain_ticks, 0);
        assert_eq!(combat.starvation_ticks, 0);
    }

    #[test]
    fn is_well_fed_threshold() {
        let mut combat = PlayerCombat::new();
        combat.hunger = 17;
        assert!(!combat.is_well_fed());
        combat.hunger = 18;
        assert!(combat.is_well_fed());
        combat.hunger = 20;
        assert!(combat.is_well_fed());
    }

    #[test]
    fn tick_mob_attacks_skips_when_player_dead() {
        let mut ecs = hecs::World::new();
        entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(0.0, 64.0, 0.0));
        let mut slot = crate::player_slot::PlayerSlot::new(
            0, Vec3::new(0.0, 64.0, 0.0), 1.0,
        );
        slot.combat.dead = true;
        let start_health = slot.combat.health;
        let landed = tick_mob_attacks(&ecs, 0, &mut slot, crate::survival::Difficulty::Normal);
        assert_eq!(slot.combat.health, start_health, "dead players take no damage");
        assert_eq!(slot.player.velocity, Vec3::ZERO);
        assert!(landed.is_empty(), "no attackers reported against a dead player");
    }

    /// Task 8b — the revenge-pivot wiring needs to know WHICH mob landed
    /// contact damage; `tick_mob_attacks` reports exactly the hostiles that
    /// connected (in range + armour gate passed), not merely proximate ones.
    #[test]
    fn tick_mob_attacks_reports_attackers_that_landed() {
        let mut ecs = hecs::World::new();
        let near =
            entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(1.0, 64.0, 0.0));
        let _far =
            entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(10.0, 64.0, 0.0));
        let mut slot = crate::player_slot::PlayerSlot::new(
            0, Vec3::new(0.0, 64.0, 0.0), 1.0,
        );
        let start_health = slot.combat.health;
        let landed = tick_mob_attacks(&ecs, 0, &mut slot, crate::survival::Difficulty::Normal);
        assert!(slot.combat.health < start_health, "the near brigand's hit lands");
        assert_eq!(landed, vec![near], "only the mob that landed damage is reported");
        // Immediately again: i-frames block the hit → nothing reported.
        let landed_again = tick_mob_attacks(&ecs, 0, &mut slot, crate::survival::Difficulty::Normal);
        assert!(landed_again.is_empty(), "i-frame-blocked hits are not reported");
    }

    // --- Spec 28e — armour damage reduction ---

    #[test]
    fn full_iron_set_blunts_damage_to_40_percent() {
        // Full Iron set = 15 points → 60% reduction → 40% of raw damage
        // lands. An 8.0 raw hit should deal 3.2 through the armour.
        use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot};
        let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::ZERO, 1.0);
        slot.armour_slots = [
            Some(ArmourItem::new(ArmourSlot::Helmet, ArmourMaterial::Iron)),
            Some(ArmourItem::new(ArmourSlot::Chestplate, ArmourMaterial::Iron)),
            Some(ArmourItem::new(ArmourSlot::Leggings, ArmourMaterial::Iron)),
            Some(ArmourItem::new(ArmourSlot::Boots, ArmourMaterial::Iron)),
        ];
        let before = slot.combat.health;
        slot.take_damage_with_armour_from(8.0, crate::survival::DamageCause::Generic);
        let dealt = before - slot.combat.health;
        let expected = 8.0 * 0.40;
        assert!((dealt - expected).abs() < 1e-3,
            "iron set should land {expected:.2} hp, got {dealt:.2}");
    }

    #[test]
    fn armour_hit_wears_one_durability_per_piece() {
        // Each landed hit takes a single durability point off every
        // non-broken equipped piece (Minecraft per-piece behaviour).
        use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot, max_durability};
        let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::ZERO, 1.0);
        slot.armour_slots = [
            Some(ArmourItem::new(ArmourSlot::Helmet, ArmourMaterial::Iron)),
            Some(ArmourItem::new(ArmourSlot::Chestplate, ArmourMaterial::Iron)),
            Some(ArmourItem::new(ArmourSlot::Leggings, ArmourMaterial::Iron)),
            Some(ArmourItem::new(ArmourSlot::Boots, ArmourMaterial::Iron)),
        ];
        slot.take_damage_with_armour_from(8.0, crate::survival::DamageCause::Generic);
        for s in slot.armour_slots.iter() {
            let piece = s.as_ref().expect("piece still equipped after one hit");
            assert_eq!(
                piece.durability,
                max_durability(piece.slot, piece.material) - 1,
                "{:?} should have lost exactly 1 durability", piece.slot,
            );
        }
    }

    #[test]
    fn broken_piece_unequips_silently_after_final_hit() {
        // A piece at durability 1 wears to 0 on the next hit and is
        // dropped from the slot so it stops contributing.
        use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot};
        let mut helmet = ArmourItem::new(ArmourSlot::Helmet, ArmourMaterial::Leather);
        helmet.durability = 1;
        let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::ZERO, 1.0);
        slot.armour_slots[ArmourSlot::Helmet as usize] = Some(helmet);
        assert_eq!(slot.total_armour_points(), 1);
        let landed = slot.take_damage_with_armour_from(2.0, crate::survival::DamageCause::Generic);
        assert!(landed);
        assert!(slot.armour_slots[ArmourSlot::Helmet as usize].is_none(),
            "broken helmet must auto-unequip");
        assert_eq!(slot.total_armour_points(), 0);
    }
}

/// Off-hand release (slice 5) — a raised shield on a local body: hostile melee,
/// species hits and blasts from the front half are stopped, from behind they land
/// as before, and the shield wears. The pure arc and delay rules are in `shield`.
#[cfg(test)]
mod shield_block_tests {
    use super::*;
    use crate::crafting::{Tool, ToolMaterial, ToolType};
    use crate::entity;
    use crate::item::ItemStack;
    use crate::mob::MobType;
    use crate::shield::RAISE_TICKS;

    const NORMAL: crate::survival::Difficulty = crate::survival::Difficulty::Normal;

    fn shield_item() -> ItemStack {
        ItemStack::new_tool(Tool::new(ToolType::Shield, ToolMaterial::Wood))
    }

    /// A body at (0, 64, 0) facing -Z (yaw 0), a shield in the main hand
    /// raised for `ticks` ticks.
    fn guarded(ticks: u32) -> crate::player_slot::PlayerSlot {
        let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 64.0, 0.0), 1.0);
        slot.inventory.set_slot(0, Some(shield_item()));
        slot.hotbar_slot = 0;
        slot.shield_ticks = ticks;
        slot
    }

    fn shield_durability(slot: &crate::player_slot::PlayerSlot) -> Option<u16> {
        match slot.inventory.slot(0).map(|s| &s.item) {
            Some(crate::item::Item::Tool(t)) => Some(t.durability),
            _ => None,
        }
    }

    /// A brigand 1 block in front of the body (-Z) or behind it (+Z).
    fn brigand(front: bool) -> (hecs::World, hecs::Entity) {
        let mut ecs = hecs::World::new();
        let z = if front { -1.0 } else { 1.0 };
        let e = entity::spawn_mob(&mut ecs, MobType::Brigand, Vec3::new(0.0, 64.0, z));
        (ecs, e)
    }

    /// Playtest 12-01 (owner) — brigands and marauders hit for 2 (was 3); every
    /// other hostile keeps the baseline 3.
    #[test]
    fn brigands_and_marauders_hit_for_two_and_the_other_hostiles_for_three() {
        for (kind, want) in [(MobType::Brigand, 2.0), (MobType::Marauder, 2.0), (MobType::Berserker, 3.0), (MobType::Hyena, 3.0)] {
            let mut ecs = hecs::World::new();
            entity::spawn_mob(&mut ecs, kind, Vec3::new(0.0, 64.0, 1.0));
            let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 64.0, 0.0), 1.0);
            let hp = slot.combat.health;
            tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
            assert_eq!(hp - slot.combat.health, want, "{kind:?} at Normal");
        }
    }

    /// Playtest 12-01 (owner) — a bear only fights back: beside a player it has
    /// no quarrel with it does no harm, and it hurts only the player it is angry
    /// with (the one who hit it).
    #[test]
    fn a_bear_hurts_only_the_player_it_is_angry_with() {
        for kind in [MobType::Bear, MobType::PolarBear] {
            let mut ecs = hecs::World::new();
            let bear = entity::spawn_mob(&mut ecs, kind, Vec3::new(0.0, 64.0, 1.2));
            let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 64.0, 0.0), 1.0);
            let hp = slot.combat.health;
            tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
            assert_eq!(slot.combat.health, hp, "an unprovoked {kind:?} beside the player does no harm");
            notify_hit_bear_or_hyena(&mut ecs, bear, 1);
            tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
            assert_eq!(slot.combat.health, hp, "a {kind:?} angry with player 1 leaves player 0 alone");
            notify_hit_bear_or_hyena(&mut ecs, bear, 0);
            tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
            assert!(slot.combat.health < hp, "a {kind:?} angry with this player hits it");
        }
    }

    #[test]
    fn a_hostile_in_front_is_blocked_with_no_damage_no_knockback_and_wear() {
        let (ecs, _) = brigand(true);
        let mut slot = guarded(RAISE_TICKS);
        let hp = slot.combat.health;
        let landed = tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
        assert!(landed.is_empty(), "the mob landed nothing");
        assert_eq!(slot.combat.health, hp, "no damage");
        assert_eq!(slot.player.velocity, Vec3::ZERO, "no knockback");
        assert_eq!(slot.combat.invincible_timer, 0, "a block starts no i-frame window");
        let raw = crate::survival::scale_mob_damage(hostile_melee_damage(MobType::Brigand), NORMAL);
        assert_eq!(
            shield_durability(&slot),
            Some(crate::crafting::SHIELD_DURABILITY - crate::shield::wear_for(raw)),
            "1 + floor(damage) durability",
        );
        assert_eq!(slot.take_shield_clacks(), 1, "one clack");
        assert_eq!(slot.take_shield_clacks(), 0, "drained");
    }

    #[test]
    fn an_attack_from_behind_does_damage_as_before() {
        let (ecs, mob) = brigand(false);
        let mut slot = guarded(RAISE_TICKS);
        let hp = slot.combat.health;
        let landed = tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
        assert_eq!(landed, vec![mob]);
        assert!(slot.combat.health < hp);
        assert!(slot.player.velocity.length() > 0.0, "knocked back");
        assert_eq!(shield_durability(&slot), Some(crate::crafting::SHIELD_DURABILITY), "the shield did not wear");
        assert_eq!(slot.take_shield_clacks(), 0);
    }

    #[test]
    fn a_shield_raised_four_ticks_is_not_yet_effective_five_is() {
        let (ecs, _) = brigand(true);
        let mut early = guarded(RAISE_TICKS - 1);
        let hp = early.combat.health;
        tick_mob_attacks(&ecs, 0, &mut early, NORMAL);
        assert!(early.combat.health < hp, "4 ticks: the hit lands");
        let mut ready = guarded(RAISE_TICKS);
        let hp = ready.combat.health;
        tick_mob_attacks(&ecs, 0, &mut ready, NORMAL);
        assert_eq!(ready.combat.health, hp, "5 ticks: blocked");
    }

    #[test]
    fn a_lowered_or_absent_shield_blocks_nothing() {
        let (ecs, _) = brigand(true);
        let mut lowered = guarded(0);
        let hp = lowered.combat.health;
        tick_mob_attacks(&ecs, 0, &mut lowered, NORMAL);
        assert!(lowered.combat.health < hp, "a shield not raised protects nothing");
        let mut none = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 64.0, 0.0), 1.0);
        none.shield_ticks = 20;
        let hp = none.combat.health;
        tick_mob_attacks(&ecs, 0, &mut none, NORMAL);
        assert!(none.combat.health < hp, "no shield in either hand protects nothing");
    }

    #[test]
    fn a_shield_in_the_off_hand_guards_too() {
        let (ecs, _) = brigand(true);
        let mut slot = crate::player_slot::PlayerSlot::new(0, Vec3::new(0.0, 64.0, 0.0), 1.0);
        slot.offhand = Some(shield_item());
        slot.shield_ticks = RAISE_TICKS;
        let hp = slot.combat.health;
        tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
        assert_eq!(slot.combat.health, hp);
        match slot.offhand.as_ref().map(|s| &s.item) {
            Some(crate::item::Item::Tool(t)) => assert!(t.durability < crate::crafting::SHIELD_DURABILITY, "the off-hand shield wore"),
            other => panic!("the off-hand shield is still there: {other:?}"),
        }
    }

    /// Hostile melee has no cooldown of its own, so a mob in front would hit every
    /// tick: the block window makes it cost one wear and one clack per window.
    #[test]
    fn a_mob_standing_in_front_costs_one_wear_per_window_not_one_per_tick() {
        let (ecs, _) = brigand(true);
        let mut slot = guarded(RAISE_TICKS);
        let hp = slot.combat.health;
        let raw = crate::survival::scale_mob_damage(hostile_melee_damage(MobType::Brigand), NORMAL);
        let mut clacks = 0;
        for _ in 0..40 {
            tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
            slot.combat.tick_timers();
            clacks += slot.take_shield_clacks();
        }
        assert_eq!(slot.combat.health, hp, "forty ticks of blows, none through");
        let windows = 40 / crate::shield::BLOCK_WINDOW_TICKS as u16;
        assert_eq!(clacks as u16, windows, "one clack a window");
        assert_eq!(
            shield_durability(&slot),
            Some(crate::crafting::SHIELD_DURABILITY - windows * crate::shield::wear_for(raw)),
            "one wear a window",
        );
    }

    #[test]
    fn a_shield_breaks_at_zero_like_any_tool() {
        let (ecs, _) = brigand(true);
        let mut slot = guarded(RAISE_TICKS);
        slot.inventory.set_slot(0, Some(ItemStack::new_tool(Tool { durability: 3, ..Tool::new(ToolType::Shield, ToolMaterial::Wood) })));
        tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
        assert!(slot.inventory.slot(0).is_none(), "worn to nothing and gone");
        // With the shield gone the next hit lands.
        slot.combat.tick_timers();
        let hp = slot.combat.health;
        for _ in 0..crate::shield::BLOCK_WINDOW_TICKS {
            slot.combat.tick_timers();
        }
        tick_mob_attacks(&ecs, 0, &mut slot, NORMAL);
        assert!(slot.combat.health < hp, "no shield, no protection");
    }

    #[test]
    fn a_species_hit_from_the_front_is_blocked_and_from_behind_lands_with_its_knock() {
        let knock = Vec3::new(0.0, 0.0, 0.5);
        let cause = crate::survival::DamageCause::Mob(MobType::Goat);
        let mut slot = guarded(RAISE_TICKS);
        let hp = slot.combat.health;
        assert!(!slot.take_hit_from(4.0, cause, Vec3::new(0.0, 64.0, -2.0), knock), "front: blocked");
        assert_eq!(slot.combat.health, hp);
        assert_eq!(slot.player.velocity, Vec3::ZERO, "no knockback");
        assert_eq!(shield_durability(&slot), Some(crate::crafting::SHIELD_DURABILITY - 5), "wear 1 + floor(4)");
        let mut behind = guarded(RAISE_TICKS);
        assert!(behind.take_hit_from(4.0, cause, Vec3::new(0.0, 64.0, 2.0), knock), "behind: lands");
        assert!(behind.combat.health < hp);
        assert_eq!(behind.player.velocity, knock);
    }

    #[test]
    fn a_blast_whose_centre_is_in_front_is_blocked_and_one_behind_lands() {
        // The keg's cell centre is at +0.5: a cell at z -3 is in front of a body at z 0.
        let mut front = vec![guarded(RAISE_TICKS)];
        let hp = front[0].combat.health;
        let landed = crate::explosion::apply_player_blast_damage(&mut front, &[(0, 10.0)], (0, 64, -3));
        assert!(landed.is_empty(), "blocked");
        assert_eq!(front[0].combat.health, hp);
        assert_eq!(shield_durability(&front[0]), Some(crate::crafting::SHIELD_DURABILITY - 11), "wear 1 + floor(10)");
        let mut behind = vec![guarded(RAISE_TICKS)];
        let landed = crate::explosion::apply_player_blast_damage(&mut behind, &[(0, 10.0)], (0, 64, 3));
        assert_eq!(landed, vec![0], "a blast from behind lands");
        assert!(behind[0].combat.health < hp);
    }

    #[test]
    fn lava_fall_and_starvation_are_never_blocked() {
        use crate::survival::DamageCause;
        for cause in [DamageCause::Lava, DamageCause::Fall, DamageCause::Generic] {
            let mut slot = guarded(RAISE_TICKS);
            let hp = slot.combat.health;
            assert!(slot.take_damage_with_armour_from(2.0, cause), "{cause:?} carries no attacker");
            assert!(slot.combat.health < hp);
            assert_eq!(shield_durability(&slot), Some(crate::crafting::SHIELD_DURABILITY), "and wears nothing");
        }
    }

    /// Review 2 finding 1 (local half): a shield whose effective durability is spent
    /// blocks nothing more, in the same pass (the tally already owes it broken) and
    /// when it has none to begin with.
    #[test]
    fn a_shield_owed_broken_blocks_no_second_hit() {
        use crate::shield::{Guard, ShieldCtx};
        let guard = |durability| Guard {
            victim: Vec3::new(0.0, 64.0, 0.0),
            look: crate::shield::look_from_yaw(0.0),
            raised_for: RAISE_TICKS,
            hand: crate::hands::Hand::Main,
            durability,
        };
        let front = Vec3::new(0.0, 64.0, -1.0);
        let mut combat = PlayerCombat::new();
        // 3 durability left, a block costing 5: the first is blocked and owes it broken.
        let mut ctx = ShieldCtx::with(Some(guard(3)));
        assert!(combat.shield_blocks(&mut ctx, front, 4.0), "the first hit is blocked");
        assert_eq!(ctx.tally.wear, 5);
        assert!(!combat.shield_blocks(&mut ctx, front, 4.0), "a second, inside the open window: the shield is spent");
        // Enough durability: the window keeps blocking free.
        let mut combat = PlayerCombat::new();
        let mut ctx = ShieldCtx::with(Some(guard(6)));
        assert!(combat.shield_blocks(&mut ctx, front, 4.0));
        assert!(combat.shield_blocks(&mut ctx, front, 4.0), "5 owed of 6: still up");
        // None effective at all.
        let mut combat = PlayerCombat::new();
        let mut ctx = ShieldCtx::with(Some(guard(0)));
        assert!(!combat.shield_blocks(&mut ctx, front, 4.0), "0 durability blocks nothing");
        assert_eq!(ctx.tally.wear, 0);
    }

    /// A local body wears at once: the block that breaks a 1-durability shield is
    /// the last it makes, and the next front hit lands.
    #[test]
    fn a_local_shield_broken_by_a_block_protects_the_next_hit_no_more() {
        let (ecs, _) = brigand(true);
        let mut slot = guarded(RAISE_TICKS);
        slot.inventory.set_slot(0, Some(ItemStack::new_tool(Tool { durability: 1, ..Tool::new(ToolType::Shield, ToolMaterial::Wood) })));
        let hp = slot.combat.health;
        assert!(tick_mob_attacks(&ecs, 0, &mut slot, NORMAL).is_empty(), "blocked");
        assert!(slot.inventory.slot(0).is_none(), "and broken");
        assert_eq!(slot.combat.health, hp);
        assert!(!tick_mob_attacks(&ecs, 0, &mut slot, NORMAL).is_empty(), "the next hit lands");
        assert!(slot.combat.health < hp);
    }

    /// Playtest 2026-11-24 — a local body holding a raised shield toward a
    /// chasing brigand holds its ground, in the order a standalone or lending
    /// tick runs: mob AI, entity physics, the shove out of a mob's box, the
    /// hostile melee pass. Straight on and on the diagonal (both in the front
    /// half). Before the fix the chase walked into the body every tick and the
    /// shove carried it backwards while every hit was blocked. Nothing else
    /// moves the body here, so the bound is a float epsilon; one tick of the
    /// brigand's walk is 0.225 blocks.
    #[test]
    fn a_chasing_brigand_never_shoves_a_raised_shield_and_every_hit_is_blocked() {
        use crate::block::{BlockRegistry, STONE};
        let reg = BlockRegistry::new();
        for (label, offset) in [("straight", Vec3::new(0.0, 0.0, -6.0)), ("diagonal", Vec3::new(-4.5, 0.0, -4.5))] {
            let mut world = crate::world::World::new();
            for x in -20..=20 {
                for z in -20..=20 {
                    world.set_block(x, 4, z, STONE);
                }
            }
            let start = Vec3::new(0.5, 5.0, 0.5);
            let mut slot = guarded(RAISE_TICKS);
            slot.player.pos = start;
            let mut ecs = hecs::World::new();
            let mob = entity::spawn_mob(&mut ecs, MobType::Brigand, start + offset);
            ecs.get::<&mut crate::mob_ai::MobAi>(mob).unwrap().state = crate::mob_ai::AiState::Chase;
            let hp = slot.combat.health;
            let mut clacks = 0u32;
            // 100 ticks (5 s): it arrives in under 30, then swings for the rest.
            for _ in 0..100 {
                crate::mob_ai::tick_mob_ai(&mut ecs, &world, &reg, &[slot.player.pos]);
                entity::tick_entities(&mut ecs, &world, &reg);
                entity::push_player_from_entities(&ecs, &world, &reg, &mut slot.player.pos, &mut slot.player.velocity);
                assert!(tick_mob_attacks(&ecs, 0, &mut slot, NORMAL).is_empty(), "{label}: a hit landed");
                clacks += u32::from(slot.take_shield_clacks());
                slot.combat.tick_timers();
            }
            let now = slot.player.pos;
            let moved = Vec3::new(now.x - start.x, 0.0, now.z - start.z).length();
            assert!(moved <= 1e-4, "{label}: the shielded body was pushed {moved} blocks");
            assert_eq!(slot.combat.health, hp, "{label}: no damage");
            assert_eq!(slot.player.velocity, Vec3::ZERO, "{label}: no knockback");
            assert!(clacks >= 3, "{label}: the brigand kept attacking and the shield kept blocking ({clacks} blocks)");
            let raw = crate::survival::scale_mob_damage(hostile_melee_damage(MobType::Brigand), NORMAL);
            assert_eq!(
                shield_durability(&slot),
                Some(crate::crafting::SHIELD_DURABILITY - clacks as u16 * crate::shield::wear_for(raw)),
                "{label}: each block wore 1 + floor(damage)",
            );
        }
    }
}
