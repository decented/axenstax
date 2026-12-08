//! Minecraft-style movement physics.
//!
//! All values from Spec 05 Section 1. Server runs at 20 TPS.
//! Physics uses momentum-based model: velocity_next = (velocity + accel) * drag

use glam::Vec3;
use crate::block::BlockRegistry;
use crate::camera::Camera;
use crate::player_intent::PlayerIntent;
use crate::world::World;

// Spec 05 Section 1.1 — speeds in blocks/second, converted to blocks/tick at 20 TPS
pub(crate) const WALK_SPEED: f32 = 4.317;
pub(crate) const SPRINT_SPEED: f32 = 5.612;
const SNEAK_SPEED: f32 = 1.295;
const FLY_SPEED: f32 = 10.89;
const FLY_SPRINT_SPEED: f32 = 21.78;

// Spec 05 Section 1.2
const JUMP_VELOCITY: f32 = 0.42; // blocks/tick (upward impulse)

// Spec 05 Section 1.3
const GROUND_DRAG: f32 = 0.91;
const GROUND_ACCEL: f32 = 0.1;
const AIR_DRAG: f32 = 0.91;
const AIR_ACCEL: f32 = 0.02;
// 2026-06-16 playtest (the tester said "slide to much when you stop"): when grounded
// with NO movement input, decay horizontal velocity with a much stronger drag so
// the player stops promptly instead of skating. Kept SEPARATE from GROUND_DRAG so
// top speed is unchanged — lowering GROUND_DRAG itself would also cut the
// steady-state speed (v_max = a·drag/(1−drag)). Velocities below STOP_EPS snap to
// zero to kill residual creep. Feel-tunable.
const STOP_DRAG: f32 = 0.6;
const STOP_EPS: f32 = 0.005; // blocks/tick — below this (grounded, no input) → 0

// Spec 05 Section 1.1
const GRAVITY: f32 = 0.08; // blocks/tick² (applied each tick as downward accel)
// Terminal fall speed (blocks/tick). This USED to be load-bearing for collision
// safety: integration was un-swept, so a fall of ≥1 block/tick tunnelled through
// a 1-block floor and this cap was the only thing preventing it. Since 2026-09-06
// integration is SUB-STEPPED ([`substep_count`] / [`Player::integrate_substepped`]),
// which stops a fall of any speed, this is now purely a FEEL constant —
// Minecraft-like terminal velocity. Fall damage (Spec 05 §1.5,
// `survival::fall_damage`) is computed from fall DISTANCE, not speed, so
// re-tuning this cap does not change fall damage. Re-tune it freely; do not
// rely on it for collision safety.
const MAX_FALL_SPEED: f32 = 0.78;

// 2026-09-06 — sub-stepped collision. Per-sub-step displacement ceiling
// (blocks). `resolve_collisions` only inspects the single cell column the
// leading edge lands in, so any sub-move that crosses a whole cell can skip
// the block inside it. This MUST stay well under min(PLAYER_WIDTH, 1.0); 0.4
// leaves comfortable margin at every speed the game produces (creative sprint
// flight, the fastest, is 1.089 b/tick → 3 sub-steps).
const MAX_STEP: f32 = 0.4;
// Hard ceiling on sub-steps so a pathological velocity can never stall a tick.
// 64 × MAX_STEP = 25.6 b/tick, far above anything the game or the server-side
// speed cap (`server.rs` MAX_HORIZONTAL_PER_TICK) permits.
const MAX_SUBSTEPS: usize = 64;

// 2026-09-06 — swept-landing tolerance (blocks). The Y pass only accepts a box
// as ground/ceiling if the foot (resp. head) was already clear of it BEFORE the
// sub-move; this slack absorbs float error in the "rest exactly on the box top"
// case, where `prev_foot_y` should equal `b.max[1]` to the bit. Must stay far
// below any real block face gap (the vault bug it fixes had a 0.74-block gap).
pub(crate) const LAND_EPS: f32 = 1e-3;
// Horizontal inset (blocks) applied to the Y pass's footprint, so ground/ceiling
// contact needs a real millimetre of overlap rather than an exact hit on a block
// face. Mirrors the 0.01 vertical inset the X/Z passes already use.
pub(crate) const FOOT_INSET: f32 = 1e-3;
// The deepest step down a sneaking body may take onto a lower box (blocks): a half block (a
// slab's end onto the floor) is allowed, a whole block is not (Spec 05 §1, "Edge sneaking").
const SNEAK_STEP_DOWN: f32 = 0.6;
// How far above or below the feet a rail ramp's tilted surface may be and still be ridden
// (`apply_ramp_ride`), and so still count as sneak support (Codex S8g-1 recheck, N2).
const RAMP_REACH: f32 = 1.1;

/// Tier 3 S8g step 8 (Spec 05 §1.10) — the one tuning knob: how steeply a rope must hang to
/// hold you, in degrees from the vertical. Fall damage counts the distance since the last
/// support (§1.5), as ladders, vines and water reset it; a rope that hangs this steeply above
/// you is such a support (owner call 3: a taut catch means no fall damage). A shallower rope
/// mostly drags you sideways and does nothing to the fall (Codex S8g-1 recheck 4).
pub(crate) const ROPE_SUPPORT_MAX_ANGLE: f32 = 60.0;

/// The margin (blocks) by which a supporting rope's anchor must lie outside the player's hitbox
/// (Codex S8g-1 recheck 5: an anchor inside the body is no support).
const ROPE_ANCHOR_CLEARANCE: f32 = 0.1;

/// Does a rope to `anchor` hang steeply enough over a body centred at `centre` to hold it: the
/// anchor above the centre, and the line between them within [`ROPE_SUPPORT_MAX_ANGLE`] of the
/// vertical? The geometry only; [`rope_supports`] adds the rest.
pub(crate) fn rope_hangs_steep(centre: Vec3, anchor: Vec3) -> bool {
    let d = anchor - centre;
    let len = d.length();
    let above = d.y > 0.0;
    let steep = len > 1e-6 && d.y.abs() >= len * ROPE_SUPPORT_MAX_ANGLE.to_radians().cos();
    above && steep
}

/// Tier 3 S8g step 8 — does `rope` support a body standing at `foot` this step (the caller has
/// already found it taut and pulling the body up)? It hangs steeply ([`rope_hangs_steep`]), its
/// anchor lies outside the hitbox by [`ROPE_ANCHOR_CLEARANCE`], and the segment from the hand
/// (the rope's attachment, not the eye: the firing ray can clear a block the rope passes
/// through) to the anchor crosses no solid block, by the firing ray's own voxel walk, ignoring
/// the anchor's block and the cell the body stands in (Codex S8g-1 recheck 5). The walk runs
/// last, only when the rest holds: at most the rope's length in cells.
pub(crate) fn rope_supports(foot: Vec3, rope: &crate::grapple::Rope, world: &World, registry: &BlockRegistry) -> bool {
    let anchor = rope.anchor();
    if !rope_hangs_steep(foot + Vec3::Y * (PLAYER_HEIGHT / 2.0), anchor) {
        return false;
    }
    let half = PLAYER_WIDTH / 2.0 + ROPE_ANCHOR_CLEARANCE;
    let inside = (anchor.x - foot.x).abs() < half
        && (anchor.z - foot.z).abs() < half
        && anchor.y > foot.y - ROPE_ANCHOR_CLEARANCE
        && anchor.y < foot.y + PLAYER_HEIGHT + ROPE_ANCHOR_CLEARANCE;
    if inside {
        return false;
    }
    let hand = foot + crate::grapple::HAND;
    let to = anchor - hand;
    let len = to.length();
    let (anchor_cell, body_cell) = (rope.cell.to_array(), foot.floor().as_ivec3().to_array());
    let dir = to / len.max(1e-6);
    // Shape-aware (Codex S8g-1 recheck 6): a cell blocks only where the segment crosses one of
    // its collision boxes (`World::collision_boxes_at`, the boxes the body collides with), so a
    // rope through the empty side of a wall, fence, pane or slab cell is clear. The cell below
    // is asked too, for a box taller than its cell (a wall or fence post). Unloaded cells block.
    let crosses = |c: [i32; 3]| {
        [c, [c[0], c[1] - 1, c[2]]].iter().any(|&k| {
            k != anchor_cell
                && k != body_cell
                && world
                    .collision_boxes_at(k[0], k[1], k[2], registry)
                    .iter()
                    .any(|b| segment_crosses_box(hand, dir, len, b))
        })
    };
    let blocked = crate::raycast::cast_ray_with(hand, to, len, world, registry, |c, _, _| {
        c != anchor_cell && c != body_cell && (!crate::grapple::column_loaded(world, c[0], c[2]) || crosses(c))
    });
    blocked.is_none_or(|hit| hit.distance >= len)
}

/// Does the segment from `origin` along unit `dir` for `len` cross the box `b` (slab test)?
fn segment_crosses_box(origin: Vec3, dir: Vec3, len: f32, b: &crate::block_shape::Aabb) -> bool {
    let (mut t0, mut t1) = (0.0_f32, len);
    for i in 0..3 {
        let (o, d) = (origin[i], dir[i]);
        if d.abs() < 1e-9 {
            if o < b.min[i] || o > b.max[i] {
                return false;
            }
            continue;
        }
        let (a, c) = ((b.min[i] - o) / d, (b.max[i] - o) / d);
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
        if t0 > t1 {
            return false;
        }
    }
    true
}


/// The ramp ride's direction gate, shared with the sneak guard's ramp support (Codex S8g-1
/// recheck 2: the guard counted a ramp the ride refuses). A body moving at `(vx, vz)` takes a
/// ramp ascending `dir` only heading up or down its axis: `off_axis` (|sin| of the angle) at
/// most [`RAMP_SIDE_TOLERANCE`]. A body standing still takes it.
fn ramp_heading_ok(dir: (i32, i32), vx: f32, vz: f32) -> bool {
    let speed = (vx * vx + vz * vz).sqrt();
    if speed <= 1e-4 {
        return true;
    }
    let along = (vx * dir.0 as f32 + vz * dir.1 as f32) / speed; // -1..=1
    let off_axis = (1.0 - along * along).max(0.0).sqrt(); // |sin θ|
    off_axis <= RAMP_SIDE_TOLERANCE
}

/// Number of collision sub-steps needed for a per-tick displacement of `speed`
/// blocks: `ceil(speed / MAX_STEP)`, at least 1. Pure, so the rule is
/// unit-testable without a world.
fn substep_count(speed: f32) -> usize {
    if speed.is_nan() || speed <= MAX_STEP {
        return 1;
    }
    ((speed / MAX_STEP).ceil() as usize).min(MAX_SUBSTEPS)
}

// Spec 05 §1.6 — ladder climb speed (blocks/second → /tick). Gentle, controllable.
const LADDER_CLIMB_SPEED: f32 = 2.5;

/// #30 — the per-tick vertical velocity while on a ladder. Jump climbs up, sneak
/// descends, neither clings in place (gravity is suppressed on a ladder). Pure,
/// so the climb rule is unit-tested independent of the world/collision.
pub fn ladder_climb_vy(jump_held: bool, sneak: bool) -> f32 {
    let step = LADDER_CLIMB_SPEED / 20.0;
    if jump_held {
        step
    } else if sneak {
        -step
    } else {
        0.0
    }
}

// COSMETIC INVARIANT (F2 — docs/foundations/2026-06-02-standard-avatar-and-byo-skins.md):
// These collision/eye-height constants are the player's ONLY hitbox. They are
// deliberately independent of the visual avatar model (entity_model.rs) and of
// CosmeticDescriptor. No skin, overlay, future 3D model, cape, or hat may change
// them — cosmetics are visual-only, so cosmetic geometry can never affect server
// fairness. Re-tune here ONLY as a deliberate, gameplay-reviewed change.
// Spec 05 Section 1.4
pub(crate) const PLAYER_WIDTH: f32 = 0.6;
pub(crate) const PLAYER_HEIGHT: f32 = 1.8;
const PLAYER_EYE_HEIGHT: f32 = 1.62; // Standard Minecraft eye height
// No consumer references this named constant — auto-step-up onto a half-
// block obstacle isn't implemented in the collision/movement code below
// (unlike PLAYER_WIDTH/HEIGHT/EYE_HEIGHT above, all live).
#[allow(dead_code)]
const STEP_HEIGHT: f32 = 0.5;

/// Rail-ramp direction gate: the off-axis fraction (0 = straight up/down the
/// slope, 1 = straight across it) above which a rail ramp behaves like a plain
/// block wall instead of a walkable slope. Below it you snap up onto the ramp;
/// at/along the axis you ride it 1:1. Tunable feel knob (see `apply_ramp_ride`).
const RAMP_SIDE_TOLERANCE: f32 = 0.20;

/// W2 — a landing event: produced by [`Player::tick`] on the tick the body
/// comes down after a fall (onto a block, or splashing into water), consumed
/// by `survival::tick_player_survival`, which turns it into fall damage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// Total downward distance (blocks) since the fall began.
    pub fall_distance: f32,
    /// The block landed on (`WATER` for a splash-down — negates the damage).
    pub landing_block: crate::block::BlockId,
}

pub struct Player {
    /// Foot position (bottom-centre of hitbox).
    pub pos: Vec3,
    pub velocity: Vec3,
    pub on_ground: bool,
    pub flying: bool,
    pub in_water: bool,
    /// Task 15 — grounded sprint-speed multiplier from equipped Boots
    /// (`armour::sprint_multiplier`). 1.0 = no boots bonus (default).
    /// The caller (`PlayerSlot`, which owns `armour_slots`) refreshes this
    /// from the equipped Boots material each tick, before calling `tick()` —
    /// `Player` itself has no armour concept, only this scalar knob, so
    /// physics stays decoupled from the armour data layer. Grounded sprint
    /// only (Spec 05 §1.1); flying/noclip speed is untouched by boots.
    pub sprint_boots_mult: f32,
    /// W2 — downward distance (blocks) accumulated since the body last stood,
    /// swam, climbed or flew (Spec 05 §1.5). Only motion INSIDE `tick` counts,
    /// so a teleport (`/tp`, respawn) is never a fall. Transient, never saved.
    pub fall_distance: f32,
    /// W2 — the landing produced this tick, if any; taken by
    /// `survival::tick_player_survival`.
    pub pending_landing: Option<Landing>,
    /// Tier 3 S8g — the grappling hook's rope, when one is out (`grapple.rs`). Body state:
    /// never saved (a load starts with none), let go by [`Self::cut_rope`] at every transition
    /// that ends the hang (death, respawn, a seat, a teleport, Spectator, the hook leaving the
    /// off-hand, a world change). S8g-1: only a local seat's body ever holds one.
    pub rope: Option<crate::grapple::Rope>,
}

impl Player {
    pub fn new(spawn: Vec3) -> Self {
        Self {
            pos: spawn,
            velocity: Vec3::ZERO,
            on_ground: false,
            flying: false,
            in_water: false,
            sprint_boots_mult: 1.0,
            fall_distance: 0.0,
            pending_landing: None,
            rope: None,
        }
    }

    /// Tier 3 S8g — let go of the rope, if any (plan §4: called at each transition's commit).
    /// The fall is left alone: it counts on from the last taut step.
    pub fn cut_rope(&mut self) {
        self.rope = None;
    }

    /// W2 — forget any fall in progress (respawn, mounting a cart, a
    /// teleport that should not end in a landing).
    pub fn reset_fall(&mut self) {
        self.fall_distance = 0.0;
        self.pending_landing = None;
    }

    pub fn eye_pos(&self) -> Vec3 {
        self.pos + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0)
    }

    /// Run one physics tick (called at 20 TPS).
    ///
    /// `mode` gates flight + collision: Survival/Adventure are grounded and
    /// collide; Creative toggles flight (and collides); Spectator always flies
    /// AND passes through blocks (noclip). Flight is force-cleared in grounded
    /// modes so a Creative→Survival flip drops the player (Spec 05 §1.2 / §8).
    pub fn tick(
        &mut self,
        input: &PlayerIntent,
        camera: &Camera,
        world: &World,
        registry: &BlockRegistry,
        mode: crate::play_mode::PlayMode,
    ) {
        if !mode.flies() {
            // Grounded modes (Survival, Adventure): clear active flight + ignore toggle.
            self.flying = false;
        } else if mode.is_spectator() {
            // Spectator always flies (noclip cruise).
            self.flying = true;
        } else if input.toggle_flight {
            // Creative: toggle flight on double-tap space.
            self.flying = !self.flying;
            if self.flying {
                self.velocity.y = 0.0;
            }
        }

        // Tier 3 S8g (plan §3) — the grappling hook. Step 1, the edges (authorised by the
        // caller): let go first, then a fire drops any rope and hooks fresh. Spectator
        // passes through blocks and holds no rope.
        if input.grapple_release || mode.noclip() {
            self.rope = None;
        }
        if input.grapple_fire && !mode.noclip() {
            self.rope = None;
            self.rope = crate::grapple::fire(self.eye_pos(), camera.forward(), self.pos, world, registry);
        }
        // Step 2, the anchor: an unloaded or no longer solid anchor lets go.
        // S8g-2 (plan §6.2) — on a joined client an anchor whose column it does not hold is held:
        // the server judges it.
        if self.rope.is_some_and(|r| !crate::grapple::anchor_kept(&r, world, registry, input.terrain_unknown_holds)) {
            self.rope = None;
        }
        // Step 3, the reel: only on the air path (not standing, swimming, climbing or flying).
        if let Some(rope) = self.rope.as_mut() {
            let (fx, fy, fz) = (self.pos.x.floor() as i32, self.pos.y.floor() as i32, self.pos.z.floor() as i32);
            let air_path = !self.on_ground
                && !self.flying
                && !world.is_water(fx, fy, fz)
                && !world.is_climbable(fx, fy, fz);
            if air_path {
                rope.length = crate::grapple::reel(rope.length, input.jump_held, input.sneak);
            }
        }

        // W2 — foot height before this tick's move, for fall tracking.
        let pre_y = self.pos.y;

        // The movement paths below compute `self.velocity` ONLY — they never
        // write `self.pos`. Integration is done once, below, in collision-safe
        // sub-steps (see `integrate_substepped`).
        // S8g step 4: the movement path runs unchanged, with every existing cap.
        if self.flying {
            self.tick_flying(input, camera);
        } else {
            self.tick_survival(input, camera, world, registry);
        }

        // S8g step 5, the constraint: a rope, not a rod. On the ground the sneak ledge guard
        // runs again after it, so the rope never undoes it.
        let mut supported = false;
        if let Some(rope) = self.rope.as_mut() {
            let c = crate::grapple::constrain_step(self.pos, self.velocity, rope, self.on_ground);
            self.velocity = c.velocity;
            rope.taut = c.taut;
            supported = c.taut && c.held_up && rope_supports(self.pos, rope, world, registry);
            if input.sneak && self.on_ground && !self.flying && !self.in_water {
                self.ledge_guard(world, registry);
            }
        }

        // Spectator noclip: skip collision so the player passes through blocks
        // (and with nothing to collide against, one whole-displacement move is
        // exactly equivalent to sub-stepping).
        if mode.noclip() {
            self.pos += self.velocity;
        } else {
            self.integrate_substepped(world, registry);
        }

        // S8g step 7: pushed more than CUT_SLACK past its length (a shove, a teleport), the
        // rope breaks. Movement and gravity alone never stretch it.
        if self.rope.is_some_and(|r| crate::grapple::breaks(crate::grapple::stretch(self.pos, &r))) {
            self.rope = None;
        }

        // S8g step 8: a rope still out that was taut, pulled the body UP and hung steeply above
        // it ([`rope_supports`]) supported it this step, like a ladder: the fall resets (owner
        // call 3). Any other step it does nothing to the fall (Codex S8g-1 recheck 4).
        let supported = supported && self.rope.is_some();
        self.track_fall(pre_y, world, mode, supported);
    }

    /// W2 — fall-distance bookkeeping (Spec 05 §1.5). Flight, noclip,
    /// swimming and ladders reset the fall; downward motion while airborne
    /// accumulates; touching ground (or splashing into water) emits a
    /// [`Landing`] and resets. The damage itself is `survival::fall_damage`.
    ///
    /// Tier 3 S8g — `supported`: a steep, taut rope held the body up this step. Like a ladder it
    /// resets the fall (the step's own drop included), landing step too; any other step the rope
    /// changes nothing here.
    fn track_fall(&mut self, pre_y: f32, world: &World, mode: crate::play_mode::PlayMode, supported: bool) {
        if self.flying || mode.noclip() || self.in_water {
            self.fall_distance = 0.0;
            return;
        }
        let fx = self.pos.x.floor() as i32;
        let fy = self.pos.y.floor() as i32;
        let fz = self.pos.z.floor() as i32;
        // Unloaded column: the body is falling through terrain that doesn't
        // exist yet (void column, far /tp or Race-trial start, a server copy
        // outside the generated area). Count nothing, or the column generating
        // mid-fall would land the body with tens of blocks of fall distance.
        // Per column (not per chunk): sky chunks may legitimately be absent.
        let (cx, cz) = (fx.div_euclid(16), fz.div_euclid(16));
        if !(0..=crate::world::MAX_CHUNK_Y).any(|cy| world.has_chunk(cx, cy, cz)) {
            self.fall_distance = 0.0;
            return;
        }
        if world.is_climbable(fx, fy, fz) {
            self.fall_distance = 0.0;
            return;
        }
        let dy = pre_y - self.pos.y;
        if dy > 0.0 {
            self.fall_distance += dy;
        }
        if supported {
            self.fall_distance = 0.0;
        }
        if world.is_water(fx, fy, fz) {
            self.emit_landing(crate::block::WATER);
            return;
        }
        if self.on_ground {
            // The block under the feet (a hair below the foot so a full block
            // reads as the cell beneath, a bottom slab as itself).
            let below = world.get_block(fx, (self.pos.y - 0.05).floor() as i32, fz);
            self.emit_landing(below);
        }
    }

    /// Record a landing (keeping the larger one if an unconsumed landing is
    /// already pending) and reset the fall.
    fn emit_landing(&mut self, landing_block: crate::block::BlockId) {
        if self.fall_distance > 0.0 {
            let keep_old = self
                .pending_landing
                .is_some_and(|old| old.fall_distance >= self.fall_distance);
            if !keep_old {
                self.pending_landing = Some(Landing {
                    fall_distance: self.fall_distance,
                    landing_block,
                });
            }
        }
        self.fall_distance = 0.0;
    }

    /// Apply this tick's `velocity` to `pos` in collision-safe sub-steps.
    ///
    /// 2026-09-06 fix — player report "you still go through blocks". Previously
    /// `tick` applied the whole per-tick displacement in one shot and called
    /// [`Player::resolve_collisions`] once, un-swept. Each axis pass only
    /// inspects the single cell column the leading edge occupies *after* the
    /// move, so a displacement approaching (or exceeding) one block could land
    /// the edge in the cell BEYOND a 1-block wall or floor — which was
    /// therefore never examined. Creative sprint flight is 21.78 b/s =
    /// **1.089 blocks/tick**, comfortably past that budget.
    ///
    /// The fix: split the displacement into `n = ceil(|v| / MAX_STEP)` equal
    /// sub-moves and resolve after each, so no sub-move can ever cross a cell
    /// unexamined. `n == 1` for ordinary walking/sprinting, so normal-speed
    /// behaviour (and every existing test) is bit-identical.
    ///
    /// Two details preserve the old semantics:
    /// * `resolve_collisions` zeroes the velocity component of any axis it
    ///   stopped. The remaining sub-steps drop that component from the delta
    ///   too, so a blocked axis stays blocked for the rest of the tick instead
    ///   of grinding into the wall.
    /// * `on_ground` is OR-ed across the sub-steps. Landing on sub-step 1 zeroes
    ///   `velocity.y`, which makes sub-step 2's Y pass a no-op that would
    ///   otherwise leave the freshly-cleared `on_ground` reading "airborne".
    fn integrate_substepped(&mut self, world: &World, registry: &BlockRegistry) {
        // Playtest 2026-12-01 — a body leaning into a wall (a mob's shove, a
        // closing door, a save or correction that put it there) steps out
        // sideways first, so the passes below never start inside one (they
        // would hold it there: they never resolve behind the sub-move's start).
        if let Some(step) = wall_exit(self.pos, world, registry) {
            self.pos += step;
        }
        let n = substep_count(self.velocity.length());
        let mut delta = self.velocity / n as f32;
        let mut grounded = false;
        for _ in 0..n {
            let prev_pos = self.pos;
            self.pos += delta;
            self.resolve_collisions(prev_pos, world, registry);
            grounded |= self.on_ground;
            if self.velocity.x == 0.0 {
                delta.x = 0.0;
            }
            if self.velocity.y == 0.0 {
                delta.y = 0.0;
            }
            if self.velocity.z == 0.0 {
                delta.z = 0.0;
            }
        }
        self.on_ground = grounded;
    }

    fn tick_survival(&mut self, input: &PlayerIntent, camera: &Camera, world: &World, registry: &BlockRegistry) {
        // Water detection
        let feet_block_x = self.pos.x.floor() as i32;
        let feet_block_z = self.pos.z.floor() as i32;
        let feet_y = self.pos.y.floor() as i32;
        self.in_water = world.is_water(feet_block_x, feet_y, feet_block_z);

        // #30 — ladder climbing (Spec 05 §1.6). Out of water, while the feet
        // overlap a climbable block, gravity is cancelled and jump/sneak drive
        // a steady climb up/down (else cling in place). Horizontal walking is
        // unchanged so you can step off; collision still runs afterwards.
        if !self.in_water
            && world.is_climbable(feet_block_x, feet_y, feet_block_z)
        {
            // pt1124 review 4 item 6 — a spyglass look or a raised shield steps off at
            // sneak speed; the climb below is the ladder's own.
            let speed = if input.guarding || input.sighting { SNEAK_SPEED } else { WALK_SPEED };
            let mut move_dir = Vec3::ZERO;
            move_dir += camera.horizontal_forward() * input.move_forward;
            move_dir += camera.right() * input.move_right;
            if move_dir.length_squared() > 0.0 {
                move_dir = move_dir.normalize();
            }
            let speed_per_tick = speed / 20.0;
            self.velocity.x = move_dir.x * speed_per_tick;
            self.velocity.z = move_dir.z * speed_per_tick;
            self.velocity.y = ladder_climb_vy(input.jump_held, input.sneak);
            self.on_ground = false;
            // `tick` integrates (sub-stepped) — never write `pos` here.
            return;
        }

        if self.in_water {
            // Swimming: free-form movement like flying but slower, with water drag
            // swim sprint! (never while looking through a spyglass or guarding with a
            // shield: review 4 item 6)
            let speed = if input.sprint && !input.guarding && !input.sighting { 4.0 } else { 2.5 };
            let mut move_dir = Vec3::ZERO;
            let fwd = camera.horizontal_forward();
            let right = camera.right();

            move_dir += fwd * input.move_forward;
            move_dir += right * input.move_right;
            // Space = swim up, Shift = dive down
            if input.jump_held { move_dir.y += 1.0; }
            if input.sneak { move_dir.y -= 1.0; }

            if move_dir.length_squared() > 0.0 {
                move_dir = move_dir.normalize();
            }

            let speed_per_tick = speed / 20.0;

            // Direct velocity control (like flying but with water drag)
            self.velocity.x = move_dir.x * speed_per_tick * 0.8 + self.velocity.x * 0.3;
            self.velocity.z = move_dir.z * speed_per_tick * 0.8 + self.velocity.z * 0.3;

            if input.jump_held || input.sneak {
                // Active swimming: direct Y control
                self.velocity.y = move_dir.y * speed_per_tick * 0.8 + self.velocity.y * 0.3;
            } else {
                // Passive: slow sink with drag
                self.velocity.y = (self.velocity.y - 0.01) * 0.8;
            }

            // The current: flowing water nudges the swimmer downstream. You
            // can always swim against it (push is well under swim speed).
            if let Some(f) =
                crate::water::flow_vector(world, feet_block_x, feet_y, feet_block_z)
            {
                self.velocity.x += f[0] * crate::water::FLOW_PUSH;
                self.velocity.z += f[2] * crate::water::FLOW_PUSH;
            }

            // `tick` integrates (sub-stepped) — never write `pos` here.
            return;
        }

        // Determine target speed. Task 15 — Rubber Boots scale sprint only
        // (`sprint_boots_mult`, refreshed by the caller each tick from the
        // equipped Boots material); walking/sneaking are unaffected.
        // Off-hand release (slice 5) — a raised shield: sneak speed, no sprint.
        // pt1124 (0.2.43) — so does a spyglass look.
        let speed = if input.guarding || input.sighting {
            SNEAK_SPEED
        } else if input.sprint {
            SPRINT_SPEED * self.sprint_boots_mult
        } else if input.sneak {
            SNEAK_SPEED
        } else {
            WALK_SPEED
        };

        // Build horizontal movement direction from input
        let mut move_dir = Vec3::ZERO;
        let fwd = camera.horizontal_forward();
        let right = camera.right();

        move_dir += fwd * input.move_forward;
        move_dir += right * input.move_right;

        let has_move_input = move_dir.length_squared() > 0.0;
        if has_move_input {
            move_dir = move_dir.normalize();
        }

        // Drag and acceleration factors depend on ground contact. When grounded
        // with no movement input, use STOP_DRAG so the player halts quickly
        // instead of skating (the tester said "slide to much when you stop"); top speed
        // is unaffected because that's set by GROUND_DRAG while moving.
        let (drag, accel_factor) = if self.on_ground {
            if has_move_input {
                (GROUND_DRAG, GROUND_ACCEL)
            } else {
                (STOP_DRAG, GROUND_ACCEL)
            }
        } else {
            (AIR_DRAG, AIR_ACCEL)
        };

        // Apply acceleration: velocity = (velocity + accel) * drag
        // The target acceleration is scaled to match expected top speed:
        // At steady state: v = (v + a*dir) * drag → v = a*drag/(1-drag)
        // We want v_max = speed/20 (convert b/s to b/tick)
        let speed_per_tick = speed / 20.0;
        let accel_magnitude = speed_per_tick * accel_factor;

        self.velocity.x = (self.velocity.x + move_dir.x * accel_magnitude) * drag;
        self.velocity.z = (self.velocity.z + move_dir.z * accel_magnitude) * drag;
        // Snap residual creep to a dead stop (grounded, no input).
        if self.on_ground && !has_move_input {
            if self.velocity.x.abs() < STOP_EPS { self.velocity.x = 0.0; }
            if self.velocity.z.abs() < STOP_EPS { self.velocity.z = 0.0; }
        }

        // Gravity, capped at terminal fall speed. The cap is a feel constant,
        // not a tunnelling guard — sub-stepped integration handles any speed
        // (see MAX_FALL_SPEED / `integrate_substepped`).
        self.velocity.y -= GRAVITY;
        if self.velocity.y < -MAX_FALL_SPEED {
            self.velocity.y = -MAX_FALL_SPEED;
        }

        // Jump (only when on ground, Spec 05 Section 1.2)
        if input.jump_held && self.on_ground {
            self.velocity.y = JUMP_VELOCITY;
            self.on_ground = false;

            // Sprint-jump: boost forward velocity for ~4 block jump distance
            if input.sprint && !input.guarding && !input.sighting && move_dir.length_squared() > 0.0 {
                let boost_dir = move_dir.normalize();
                self.velocity.x += boost_dir.x * 0.2;
                self.velocity.z += boost_dir.z * 0.2;
            }
        }

        // #2 — sneak edge-protection (Minecraft "shift won't walk off ledges";
        // 2026-06-16 playtest: the tester wanted a crouch that stops you falling
        // off while building out over a drop). While sneaking AND grounded, zero
        // any horizontal velocity component that would carry the whole hitbox off
        // every supporting block. Checked per-axis so you can still slide ALONG
        // an edge. `on_ground` was cleared above if this tick jumped, so a
        // sneak-jump off a ledge is still allowed. support_y is the block directly
        // below the feet — reliable because Y-collision snaps pos.y to the block
        // top each tick.
        // Tier 3 S8g-1 (Codex recheck N2): and through the short descent of an allowed step
        // down, so the walk cannot carry the feet past a narrow lower foothold before they land.
        if input.sneak && (self.on_ground || self.in_sneak_descent(world, registry)) {
            self.ledge_guard(world, registry);
        }

        // No `pos` write: `tick` integrates the velocity in collision-safe
        // sub-steps (`integrate_substepped`).
    }

    /// #2 — the sneak ledge guard: zero each horizontal velocity component that would carry the
    /// whole hitbox off every supporting box (per axis, so you can still slide along an edge),
    /// then check the two together (an inner corner can keep a support under each axis alone and
    /// none under both: Codex S8g-1 diff review, major 2; the smaller part goes).
    ///
    /// Support is a collision box under the footprint whose top lies within
    /// [`SNEAK_STEP_DOWN`] below the feet: the box the feet stand on, so a bottom slab or a
    /// stair's lower tread counts (the old `floor(y) - 1` cell missed it, and froze a body on a
    /// slab bridge), and a half-block step down is still allowed while a whole block is not.
    fn ledge_guard(&mut self, world: &World, registry: &BlockRegistry) {
        let foot = self.pos.y;
        let heading = (self.velocity.x, self.velocity.z);
        let has_support = |x: f32, z: f32| Self::sneak_support(foot, x, z, heading, world, registry);
        let new_x = self.pos.x + self.velocity.x;
        let new_z = self.pos.z + self.velocity.z;
        if !has_support(new_x, self.pos.z) {
            self.velocity.x = 0.0;
        }
        if !has_support(self.pos.x, new_z) {
            self.velocity.z = 0.0;
        }
        if self.velocity.x != 0.0
            && self.velocity.z != 0.0
            && !has_support(self.pos.x + self.velocity.x, self.pos.z + self.velocity.z)
        {
            if self.velocity.x.abs() < self.velocity.z.abs() {
                self.velocity.x = 0.0;
            } else {
                self.velocity.z = 0.0;
            }
        }
    }

    /// The sneak guard's support test for a footprint centred at `(x, z)`, the feet at `foot`:
    /// a collision box under the footprint whose top lies within
    /// [`SNEAK_STEP_DOWN`] below the feet, or a rail ramp under it whose tilted surface is within
    /// the ramp ride's reach ([`ramp_under`]; the track has no collision box, and the ride holds
    /// the feet up to a block above the step: Codex S8g-1 recheck, N2), and only one the ride
    /// would take at `heading`, the horizontal velocity (recheck 2: a side-on ramp is a wall).
    fn sneak_support(foot: f32, x: f32, z: f32, heading: (f32, f32), world: &World, registry: &BlockRegistry) -> bool {
        // The same footprint the ground test uses (`FOOT_INSET`): with the full half-width the
        // guard let the body stand on less than the millimetre of overlap a landing needs, so
        // a player sneaking into an edge crept 0.0005 over it and dropped off (Tier 3 S8g-1).
        let half_w = PLAYER_WIDTH / 2.0 - FOOT_INSET;
        let low = foot - SNEAK_STEP_DOWN;
        let (x0, x1, z0, z1) = (x - half_w, x + half_w, z - half_w, z + half_w);
        let on_box = (low.floor() as i32..=(foot - 1e-4).floor() as i32).any(|by| {
            (x0.floor() as i32..=x1.floor() as i32).any(|bx| {
                (z0.floor() as i32..=z1.floor() as i32).any(|bz| {
                    world.collision_boxes_at(bx, by, bz, registry).iter().any(|b| {
                        overlap_xz(x0, x1, z0, z1, b) && b.max[1] >= low && b.max[1] <= foot + LAND_EPS
                    })
                })
            })
        });
        on_box || ramp_under(world, [x0, x1, z0, z1], foot - RAMP_REACH, foot + RAMP_REACH, heading)
    }

    /// Codex S8g-1 recheck N2 — is this sneaking body in the short descent of an allowed step
    /// down? Airborne, not rising, no taut rope (a slack rope attached is like none: recheck 2),
    /// not in water, fallen no more than
    /// [`SNEAK_STEP_DOWN`] since it last stood, and support already under the feet within that
    /// step. Then the guard keeps checking until it lands. A jump never qualifies: its descent
    /// is more than a step from any support until it has fallen more than a step.
    fn in_sneak_descent(&self, world: &World, registry: &BlockRegistry) -> bool {
        self.rope.is_none_or(|r| !r.taut)
            && !self.in_water
            && self.velocity.y <= 0.0
            && self.fall_distance <= SNEAK_STEP_DOWN
            && Self::sneak_support(self.pos.y, self.pos.x, self.pos.z, (self.velocity.x, self.velocity.z), world, registry)
    }

    fn tick_flying(&mut self, input: &PlayerIntent, camera: &Camera) {
        if input.guarding || input.sighting {
            // pt1124 review 4 item 6 — a spyglass look or a raised shield in flight:
            // across at sneak speed with no sprint; rising and sinking keep flight speed.
            let mut across = camera.horizontal_forward() * input.move_forward + camera.right() * input.move_right;
            across.y = 0.0;
            if across.length_squared() > 0.0 {
                across = across.normalize();
            }
            let up = f32::from(u8::from(input.jump_held)) - f32::from(u8::from(input.sneak));
            self.velocity = Vec3::new(across.x * SNEAK_SPEED, up * FLY_SPEED, across.z * SNEAK_SPEED) / 20.0;
            return;
        }
        let speed = if input.sprint {
            FLY_SPRINT_SPEED
        } else {
            FLY_SPEED
        };

        let mut move_dir = Vec3::ZERO;
        let fwd = camera.horizontal_forward();
        let right = camera.right();

        move_dir += fwd * input.move_forward;
        move_dir += right * input.move_right;
        if input.jump_held {
            move_dir += Vec3::Y;
        }
        if input.sneak {
            move_dir -= Vec3::Y;
        }

        if move_dir.length_squared() > 0.0 {
            move_dir = move_dir.normalize();
        }

        let speed_per_tick = speed / 20.0;
        self.velocity = move_dir * speed_per_tick;
        // No `pos` write — see `integrate_substepped`. Sprint flight is
        // 1.089 b/tick, the case that made the un-swept move unsafe.
    }

    /// AABB collision against voxel grid.
    /// Spec 05 Section 1.4: resolve Y first, then X, then Z.
    fn resolve_collisions(&mut self, prev_pos: Vec3, world: &World, registry: &BlockRegistry) {
        let half_w = PLAYER_WIDTH / 2.0;
        // Y-axis resolution first (gravity/jumping). F1 — resolve against
        // per-block collision boxes (full cube for ordinary solids, sub-boxes
        // for slabs/stairs) instead of a boolean. Scanning floor(pos.y) for the
        // foot still works: gravity nudges the foot into the supporting box's
        // cell each tick, so the box's true top is found.
        self.on_ground = false;
        // Rail ramps ride as a tilted slope (1:1) before the axis-collision
        // passes, so the leading edge is already lifted onto the ramp surface
        // and the step blocks never wall an on-axis climber. Side-on approaches
        // are rejected inside and fall through to normal wall collision below.
        self.apply_ramp_ride(world);
        // Playtest 2026-12-01 — the stuck rule below lifts (or bonks) only a
        // BURIED body: one the walls leave no shallow sideways way out of
        // (`wall_exit`). One that leans into a wall is stepped out sideways at
        // the start of the tick instead (`integrate_substepped`).
        let buried = wall_exit(prev_pos, world, registry).is_none();
        {
            // The Y pass takes its horizontal footprint from the position
            // BEFORE this sub-move (`prev_pos`), not after — i.e. it behaves as
            // if Y were integrated first and X/Z afterwards, which is what
            // "resolve Y first" (Spec 05 §1.4) means. The sub-move applies all
            // three axes at once, so using the post-move footprint let the Y
            // pass see a horizontal penetration of a few millimetres that the
            // X/Z passes below were about to undo, and read the wall it was
            // penetrating as ground. The foot HEIGHT is still the post-move
            // `self.pos.y` — that is the swept vertical motion being resolved.
            // `FOOT_INSET` shrinks the footprint by a hair so a landing needs
            // real overlap, never a floating-point tie on a block face (the
            // X/Z passes shrink their vertical extent by 0.01 for the same
            // reason).
            let min_x = (prev_pos.x - half_w + FOOT_INSET).floor() as i32;
            let max_x = (prev_pos.x + half_w - FOOT_INSET).floor() as i32;
            let min_z = (prev_pos.z - half_w + FOOT_INSET).floor() as i32;
            let max_z = (prev_pos.z + half_w - FOOT_INSET).floor() as i32;
            let px0 = prev_pos.x - half_w + FOOT_INSET;
            let px1 = prev_pos.x + half_w - FOOT_INSET;
            let pz0 = prev_pos.z - half_w + FOOT_INSET;
            let pz1 = prev_pos.z + half_w - FOOT_INSET;

            if self.velocity.y < 0.0 {
                // Falling — land on the highest box top beneath the feet. Codex S8g-1 diff
                // review (blocker 2): the cells the foot CROSSED this sub-move are swept too
                // (only the swept rule there), so a thin box at the bottom of a cell the foot
                // passed (a trapdoor, a snow layer) is not skipped at speed.
                let foot_y = self.pos.y.floor() as i32;
                let mut best_top = f32::NEG_INFINITY;
                for bx in min_x..=max_x {
                    for bz in min_z..=max_z {
                        for by in (foot_y + 1)..=(prev_pos.y.floor() as i32) {
                            for b in world.collision_boxes_at(bx, by, bz, registry) {
                                if overlap_xz(px0, px1, pz0, pz1, &b)
                                    && self.pos.y < b.max[1]
                                    && prev_pos.y >= b.max[1] - LAND_EPS
                                    && b.max[1] > best_top
                                {
                                    best_top = b.max[1];
                                }
                            }
                        }
                        for b in world.collision_boxes_at(bx, foot_y, bz, registry) {
                            // SWEPT LANDING (2026-09-06): a falling player may
                            // only land on a box whose top the foot was at or
                            // above BEFORE this sub-move. Without this, a
                            // horizontal penetration of a few millimetres —
                            // which the later X/Z passes are about to undo —
                            // let the Y pass treat a wall metres above the foot
                            // as ground and teleport the player onto its top
                            // (sprint-jumping vaulted any wall ≥2 tall).
                            // EXCEPTION: if the hitbox was ALREADY intersecting
                            // this box at the start of the sub-move the player
                            // is genuinely stuck inside terrain (spawned in it,
                            // a block placed on them, a teleport), so keep the
                            // old unconditional push-out to the box top.
                            if overlap_xz(px0, px1, pz0, pz1, &b)
                                && self.pos.y < b.max[1]
                                && (prev_pos.y >= b.max[1] - LAND_EPS
                                    || (buried && hitbox_intersects(prev_pos, &b)))
                                && b.max[1] > best_top
                            {
                                best_top = b.max[1];
                            }
                        }
                    }
                }
                if best_top.is_finite() {
                    self.pos.y = best_top;
                    self.velocity.y = 0.0;
                    self.on_ground = true;
                }
            } else if self.velocity.y > 0.0 {
                // Rising — bonk on the lowest box bottom above the head
                // (head bonking, Spec 05 Section 1.4).
                let head_y = (self.pos.y + PLAYER_HEIGHT).floor() as i32;
                let mut best_bottom = f32::INFINITY;
                for bx in min_x..=max_x {
                    for bz in min_z..=max_z {
                        // The cells the head crossed this sub-move (swept rule only; blocker 2).
                        for by in ((prev_pos.y + PLAYER_HEIGHT).floor() as i32)..head_y {
                            for b in world.collision_boxes_at(bx, by, bz, registry) {
                                if overlap_xz(px0, px1, pz0, pz1, &b)
                                    && self.pos.y + PLAYER_HEIGHT > b.min[1]
                                    && prev_pos.y + PLAYER_HEIGHT <= b.min[1] + LAND_EPS
                                    && b.min[1] < best_bottom
                                {
                                    best_bottom = b.min[1];
                                }
                            }
                        }
                        for b in world.collision_boxes_at(bx, head_y, bz, registry) {
                            // Symmetric swept rule: a rising player only bonks
                            // a box whose underside the head was at or below
                            // before this sub-move — same stuck-case exception.
                            if overlap_xz(px0, px1, pz0, pz1, &b)
                                && self.pos.y + PLAYER_HEIGHT > b.min[1]
                                && (prev_pos.y + PLAYER_HEIGHT <= b.min[1] + LAND_EPS
                                    || (buried && hitbox_intersects(prev_pos, &b)))
                                && b.min[1] < best_bottom
                            {
                                best_bottom = b.min[1];
                            }
                        }
                    }
                }
                if best_bottom.is_finite() {
                    self.pos.y = best_bottom - PLAYER_HEIGHT;
                    self.velocity.y = 0.0;
                }
            }
        }

        let prev = prev_pos;

        // X-axis resolution (F1 — per-block boxes). Playtest 2026-12-01: the
        // z extent is the PRE-move one (`prev.z`), as if X were moved and
        // resolved before Z (Spec 05 §1.4: one axis at a time, Y, X, Z). The
        // post-move z of a body leaning into a side wall is a few millimetres
        // inside that wall, which the Z pass is about to undo; read here, the
        // side wall's next block looked like a wall ahead and the body was
        // snapped back by up to 0.9 of a block (pinned in a 1-wide shaft, or
        // put inside the step behind on a 1-wide staircase). Inset by
        // `FOOT_INSET` so a body flush on a face (`face + 0.3 - 0.3` can land a
        // float ulp inside it) never overlaps it either.
        {
            let min_y = self.pos.y.floor() as i32;
            let max_y = (self.pos.y + PLAYER_HEIGHT - 0.01).floor() as i32;
            let pz0 = prev.z - half_w + FOOT_INSET;
            let pz1 = prev.z + half_w - FOOT_INSET;
            let min_z = pz0.floor() as i32;
            let max_z = pz1.floor() as i32;
            let py0 = self.pos.y;
            let py1 = self.pos.y + PLAYER_HEIGHT - 0.01;

            if self.velocity.x > 0.0 {
                let edge_x = (self.pos.x + half_w).floor() as i32;
                let prev_edge = prev.x + half_w;
                let mut best_left = f32::INFINITY;
                for by in min_y..=max_y {
                    for bz in min_z..=max_z {
                        // Codex S8g-1 diff review (blocker 2): the cells the leading face
                        // CROSSED this sub-move too, for a box face it started short of (a door
                        // panel at the far side of a cell was skipped at rope speed).
                        for cx in (prev_edge.floor() as i32)..edge_x {
                            for b in world.collision_boxes_at(cx, by, bz, registry) {
                                if overlap_yz(py0, py1, pz0, pz1, &b)
                                    && self.pos.x + half_w > b.min[0]
                                    && b.min[0] >= prev_edge - LAND_EPS
                                    && b.min[0] < best_left
                                {
                                    best_left = b.min[0];
                                }
                            }
                        }
                        for b in world.collision_boxes_at(edge_x, by, bz, registry) {
                            if overlap_yz(py0, py1, pz0, pz1, &b)
                                && self.pos.x + half_w > b.min[0]
                                && b.min[0] < best_left
                            {
                                best_left = b.min[0];
                            }
                        }
                    }
                }
                if best_left.is_finite() {
                    // Never behind where the sub-move started: a box the body
                    // already overlapped holds it there, it does not throw it
                    // back (into whatever is behind).
                    self.pos.x = (best_left - half_w).max(prev.x);
                    self.velocity.x = 0.0;
                }
            } else if self.velocity.x < 0.0 {
                let edge_x = (self.pos.x - half_w).floor() as i32;
                let prev_edge = prev.x - half_w;
                let mut best_right = f32::NEG_INFINITY;
                for by in min_y..=max_y {
                    for bz in min_z..=max_z {
                        // The crossed cells (blocker 2).
                        for cx in (edge_x + 1)..=(prev_edge.floor() as i32) {
                            for b in world.collision_boxes_at(cx, by, bz, registry) {
                                if overlap_yz(py0, py1, pz0, pz1, &b)
                                    && self.pos.x - half_w < b.max[0]
                                    && b.max[0] <= prev_edge + LAND_EPS
                                    && b.max[0] > best_right
                                {
                                    best_right = b.max[0];
                                }
                            }
                        }
                        for b in world.collision_boxes_at(edge_x, by, bz, registry) {
                            if overlap_yz(py0, py1, pz0, pz1, &b)
                                && self.pos.x - half_w < b.max[0]
                                && b.max[0] > best_right
                            {
                                best_right = b.max[0];
                            }
                        }
                    }
                }
                if best_right.is_finite() {
                    self.pos.x = (best_right + half_w).min(prev.x);
                    self.velocity.x = 0.0;
                }
            }
        }

        // Z-axis resolution (F1 — per-block boxes). The x extent is the
        // resolved one (X is done), inset by `FOOT_INSET` like the X pass's z.
        {
            let min_y = self.pos.y.floor() as i32;
            let max_y = (self.pos.y + PLAYER_HEIGHT - 0.01).floor() as i32;
            let px0 = self.pos.x - half_w + FOOT_INSET;
            let px1 = self.pos.x + half_w - FOOT_INSET;
            let min_x = px0.floor() as i32;
            let max_x = px1.floor() as i32;
            let py0 = self.pos.y;
            let py1 = self.pos.y + PLAYER_HEIGHT - 0.01;

            if self.velocity.z > 0.0 {
                let edge_z = (self.pos.z + half_w).floor() as i32;
                let prev_edge = prev.z + half_w;
                let mut best_front = f32::INFINITY;
                for by in min_y..=max_y {
                    for bx in min_x..=max_x {
                        // The crossed cells (blocker 2).
                        for cz in (prev_edge.floor() as i32)..edge_z {
                            for b in world.collision_boxes_at(bx, by, cz, registry) {
                                if overlap_xy(px0, px1, py0, py1, &b)
                                    && self.pos.z + half_w > b.min[2]
                                    && b.min[2] >= prev_edge - LAND_EPS
                                    && b.min[2] < best_front
                                {
                                    best_front = b.min[2];
                                }
                            }
                        }
                        for b in world.collision_boxes_at(bx, by, edge_z, registry) {
                            if overlap_xy(px0, px1, py0, py1, &b)
                                && self.pos.z + half_w > b.min[2]
                                && b.min[2] < best_front
                            {
                                best_front = b.min[2];
                            }
                        }
                    }
                }
                if best_front.is_finite() {
                    self.pos.z = (best_front - half_w).max(prev.z);
                    self.velocity.z = 0.0;
                }
            } else if self.velocity.z < 0.0 {
                let edge_z = (self.pos.z - half_w).floor() as i32;
                let prev_edge = prev.z - half_w;
                let mut best_back = f32::NEG_INFINITY;
                for by in min_y..=max_y {
                    for bx in min_x..=max_x {
                        // The crossed cells (blocker 2).
                        for cz in (edge_z + 1)..=(prev_edge.floor() as i32) {
                            for b in world.collision_boxes_at(bx, by, cz, registry) {
                                if overlap_xy(px0, px1, py0, py1, &b)
                                    && self.pos.z - half_w < b.max[2]
                                    && b.max[2] <= prev_edge + LAND_EPS
                                    && b.max[2] > best_back
                                {
                                    best_back = b.max[2];
                                }
                            }
                        }
                        for b in world.collision_boxes_at(bx, by, edge_z, registry) {
                            if overlap_xy(px0, px1, py0, py1, &b)
                                && self.pos.z - half_w < b.max[2]
                                && b.max[2] > best_back
                            {
                                best_back = b.max[2];
                            }
                        }
                    }
                }
                if best_back.is_finite() {
                    self.pos.z = (best_back + half_w).min(prev.z);
                    self.velocity.z = 0.0;
                }
            }
        }

        // Prevent falling through the void
        if self.pos.y < -64.0 {
            self.pos.y = 65.0;
            self.velocity = Vec3::ZERO;
            // W2 — the void rescue is not a fall: without this the 100+ blocks
            // fallen into the void would "land" lethally at y = 65.
            self.fall_distance = 0.0;
        }
    }

    /// Ramp-aware vertical assist — makes a 45° rail ramp walk like a slope.
    ///
    /// A rail ramp is a diagonal staircase of solid blocks, each carrying a
    /// TRACK that links one-block-up-and-over into a continuous tilted surface
    /// (`rail::rail_ascend_dir` + `mesh::emit_ramp_rail`). Without help the
    /// player hits each step block as a 1-block wall and has to jump. This
    /// method, run at the top of collision resolution, instead sets the feet
    /// onto the tilted rail surface every tick so you rise **1:1** with your
    /// forward travel — smoothly, not in one-block snaps.
    ///
    /// Direction gate: the assist only engages when you are heading up/down the
    /// slope axis. `off_axis` (0 = straight along the slope, 1 = straight across
    /// it) beyond [`RAMP_SIDE_TOLERANCE`] is treated as approaching the ramp
    /// side-on, where each step stays a solid wall (normal collision blocks
    /// you). Within tolerance you snap up onto the surface.
    fn apply_ramp_ride(&mut self, world: &World) {
        // A real upward launch (a jump) opts out — let normal physics carry the
        // arc; falling (vy < 0) still rides so descents stay glued to the slope.
        if self.velocity.y > 0.12 {
            return;
        }
        let half_w = PLAYER_WIDTH / 2.0;
        let (vx, vz) = (self.velocity.x, self.velocity.z);
        let speed = (vx * vx + vz * vz).sqrt();
        let fy = self.pos.y.floor() as i32;
        let is_track =
            |c: crate::rail::Cell| world.get_block(c.0, c.1, c.2) == crate::rail::TRACK;

        // Unit movement direction (zero when standing still).
        let (ux, uz) = if speed > 1e-4 {
            (vx / speed, vz / speed)
        } else {
            (0.0, 0.0)
        };
        // Ramp cells to consider, best first: the step directly underfoot, then
        // the cell the leading edge is moving into (mounting a ramp, or crossing
        // from a flat top onto the next slope cell).
        let candidates = [
            (self.pos.x.floor() as i32, self.pos.z.floor() as i32),
            (
                (self.pos.x + ux * half_w).floor() as i32,
                (self.pos.z + uz * half_w).floor() as i32,
            ),
        ];

        for (cx, cz) in candidates {
            // The ramp rail sits at the same level as the feet (you stand on the
            // step whose top == the rail cell's floor); ±1 covers a foot that has
            // dipped/risen a hair between the step and the rail.
            for ry in [fy, fy + 1, fy - 1] {
                if world.get_block(cx, ry, cz) != crate::rail::TRACK {
                    continue;
                }
                let dir = match crate::rail::rail_ascend_dir(is_track, (cx, ry, cz)) {
                    Some(d) => d,
                    None => continue, // a flat rail is not a ramp
                };
                let (dxf, dzf) = (dir.0 as f32, dir.1 as f32);
                // Direction gate: reject side-on approaches (they stay walls).
                if !ramp_heading_ok(dir, vx, vz) {
                    continue;
                }
                // Sample the surface at the uphill (+dir) edge of the hitbox —
                // the highest support under the feet. This is velocity-independent
                // so the resting height equals the climbing height (stopping
                // mid-ramp holds, doesn't sink), and it keeps the front of the
                // hitbox above the next step while climbing. Anchored to THIS cell.
                let sx = self.pos.x + dxf * half_w;
                let sz = self.pos.z + dzf * half_w;
                // Tilted surface height: `frac` climbs 0→1 from the low (−dir)
                // edge to the high (+dir) edge, so the rail top is `ry + frac`
                // (matching `emit_ramp_rail`'s `h_at`).
                let frac = match dir {
                    (1, 0) => sx - cx as f32,
                    (-1, 0) => (cx as f32 + 1.0) - sx,
                    (0, 1) => sz - cz as f32,
                    _ => (cz as f32 + 1.0) - sz,
                };
                let surface = ry as f32 + frac.clamp(0.0, 1.0);
                // Only ride a ramp whose surface is within a step of the feet —
                // never one we merely pass under or over.
                if (self.pos.y - surface).abs() > RAMP_REACH {
                    continue;
                }
                // A body standing still has no heading for the gate, so it only holds on a
                // ramp it is already on (gravity has dipped it under the surface): it is never
                // pulled DOWN onto one, through the edge of the block it stands on. Codex S8g-1
                // recheck 2: a sneaker the guard stopped beside a side-on ramp a block below
                // was dropped onto it the step it stood still.
                if speed <= 1e-4 && surface < self.pos.y - LAND_EPS {
                    continue;
                }
                self.pos.y = surface;
                self.velocity.y = 0.0;
                self.on_ground = true;
                return;
            }
        }
    }
}

/// Codex S8g-1 recheck N2 — is there a rail ramp (a TRACK with an ascend direction,
/// `rail::rail_ascend_dir`) in a cell under the footprint `[x0, x1, z0, z1]` whose tilted
/// surface over the footprint (`ry + frac`, as `apply_ramp_ride` and `emit_ramp_rail` take it)
/// comes within `lo..=hi`, and that the ride would take at `heading` ([`ramp_heading_ok`])? A flat
/// rail is not a ramp and gives nothing.
fn ramp_under(world: &World, foot: [f32; 4], lo: f32, hi: f32, heading: (f32, f32)) -> bool {
    let [x0, x1, z0, z1] = foot;
    let is_track = |c: crate::rail::Cell| world.get_block(c.0, c.1, c.2) == crate::rail::TRACK;
    (lo.floor() as i32..=hi.floor() as i32).any(|ry| {
        (x0.floor() as i32..=x1.floor() as i32).any(|cx| {
            (z0.floor() as i32..=z1.floor() as i32).any(|cz| {
                if !is_track((cx, ry, cz)) {
                    return false;
                }
                let Some(dir) = crate::rail::rail_ascend_dir(is_track, (cx, ry, cz)) else {
                    return false;
                };
                if !ramp_heading_ok(dir, heading.0, heading.1) {
                    return false;
                }
                // The footprint's span over this cell, measured up the slope (0 at the low edge).
                let (cxf, czf) = (cx as f32, cz as f32);
                let (a, b) = match dir {
                    (1, 0) => (x0 - cxf, x1 - cxf),
                    (-1, 0) => (cxf + 1.0 - x1, cxf + 1.0 - x0),
                    (0, 1) => (z0 - czf, z1 - czf),
                    _ => (czf + 1.0 - z1, czf + 1.0 - z0),
                };
                let (s0, s1) = (ry as f32 + a.clamp(0.0, 1.0), ry as f32 + b.clamp(0.0, 1.0));
                s1 >= lo && s0 <= hi
            })
        })
    })
}

/// F1 collision overlap helpers — whether the player AABB overlaps a block box
/// on the two axes *perpendicular* to the one being resolved. Strict `>`/`<`
/// (touching faces don't count) matches the old full-cube behaviour.
fn overlap_xz(px0: f32, px1: f32, pz0: f32, pz1: f32, b: &crate::block_shape::Aabb) -> bool {
    px1 > b.min[0] && px0 < b.max[0] && pz1 > b.min[2] && pz0 < b.max[2]
}
fn overlap_yz(py0: f32, py1: f32, pz0: f32, pz1: f32, b: &crate::block_shape::Aabb) -> bool {
    py1 > b.min[1] && py0 < b.max[1] && pz1 > b.min[2] && pz0 < b.max[2]
}
fn overlap_xy(px0: f32, px1: f32, py0: f32, py1: f32, b: &crate::block_shape::Aabb) -> bool {
    px1 > b.min[0] && px0 < b.max[0] && py1 > b.min[1] && py0 < b.max[1]
}

/// Full 3-axis test: does the player hitbox with its foot at `foot` already
/// intersect `b`? Used by the swept Y pass for the STUCK case — a player whose
/// hitbox was inside a solid before the sub-move is pushed out unconditionally,
/// exactly as the pre-2026-09-06 code did for every case.
fn hitbox_intersects(foot: Vec3, b: &crate::block_shape::Aabb) -> bool {
    let half_w = PLAYER_WIDTH / 2.0;
    foot.x + half_w > b.min[0]
        && foot.x - half_w < b.max[0]
        && foot.y + PLAYER_HEIGHT > b.min[1]
        && foot.y < b.max[1]
        && foot.z + half_w > b.min[2]
        && foot.z - half_w < b.max[2]
}

/// Playtest 2026-12-01 — the way out of the walls a hitbox (foot at `foot`) leans
/// into: per wall box it overlaps, the shortest sideways step (x or z) that
/// clears it, combined per axis (a corner takes both), when every such step is
/// shorter than half the body's width (0.3) and than the lift onto that box's
/// top, and the stepped-out hitbox overlaps nothing. `None` when the hitbox
/// overlaps nothing (a box it stands on, top within `LAND_EPS` of the foot, is
/// not overlapped) or when it is BURIED: spawned in a block, a block placed on
/// it, a teleport, its foot just under a floor's top, or squeezed between two
/// boxes. Only a buried body is lifted onto a box's top by the Y pass's stuck
/// rule; lifting one that leaned into a wall column climbed the wall one block
/// per jump. `integrate_substepped` steps a leaning body out once per tick.
fn wall_exit(foot: Vec3, world: &World, registry: &BlockRegistry) -> Option<Vec3> {
    let half_w = PLAYER_WIDTH / 2.0;
    let mut exit = Vec3::ZERO;
    let mut overlapped = false;
    for bx in (foot.x - half_w).floor() as i32..=(foot.x + half_w).floor() as i32 {
        for by in foot.y.floor() as i32..=(foot.y + PLAYER_HEIGHT).floor() as i32 {
            for bz in (foot.z - half_w).floor() as i32..=(foot.z + half_w).floor() as i32 {
                for b in world.collision_boxes_at(bx, by, bz, registry) {
                    let lift = b.max[1] - foot.y;
                    if lift <= LAND_EPS || !hitbox_intersects(foot, &b) {
                        continue;
                    }
                    overlapped = true;
                    let step = [
                        Vec3::new(b.min[0] - (foot.x + half_w), 0.0, 0.0),
                        Vec3::new(b.max[0] - (foot.x - half_w), 0.0, 0.0),
                        Vec3::new(0.0, 0.0, b.min[2] - (foot.z + half_w)),
                        Vec3::new(0.0, 0.0, b.max[2] - (foot.z - half_w)),
                    ]
                    .into_iter()
                    .min_by(|a, b| a.length().total_cmp(&b.length()))?;
                    if step.length() >= half_w || step.length() >= lift {
                        return None;
                    }
                    // Two boxes pushing opposite ways on one axis: squeezed.
                    if step.x * exit.x < 0.0 || step.z * exit.z < 0.0 {
                        return None;
                    }
                    let pick = |p: f32, q: f32| if q.abs() > p.abs() { q } else { p };
                    exit = Vec3::new(pick(exit.x, step.x), 0.0, pick(exit.z, step.z));
                }
            }
        }
    }
    (overlapped && hitbox_clear(foot + exit, world, registry)).then_some(exit)
}

/// Whether a hitbox with its foot at `foot` overlaps no collision box, with a
/// `FOOT_INSET` of slack on every face so touching a face does not count.
pub(crate) fn hitbox_clear(foot: Vec3, world: &World, registry: &BlockRegistry) -> bool {
    let half_w = PLAYER_WIDTH / 2.0;
    let e = FOOT_INSET;
    let (x0, x1) = (foot.x - half_w + e, foot.x + half_w - e);
    let (y0, y1) = (foot.y + e, foot.y + PLAYER_HEIGHT - e);
    let (z0, z1) = (foot.z - half_w + e, foot.z + half_w - e);
    for bx in x0.floor() as i32..=x1.floor() as i32 {
        for by in y0.floor() as i32..=y1.floor() as i32 {
            for bz in z0.floor() as i32..=z1.floor() as i32 {
                for b in world.collision_boxes_at(bx, by, bz, registry) {
                    if x1 > b.min[0] && x0 < b.max[0] && y1 > b.min[1] && y0 < b.max[1] && z1 > b.min[2] && z0 < b.max[2] {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// Playtest 2026-12-01 — how far of a horizontal push of `amount` along `axis`
/// (0 = x, 2 = z) a player hitbox with its foot at `foot` can take before it
/// meets a collision box: `amount` itself, or less (never past zero, never the
/// other way). A box the hitbox already touches or overlaps on that side allows
/// none. The perpendicular and vertical extents carry the X/Z passes' insets.
pub(crate) fn clear_push(foot: Vec3, axis: usize, amount: f32, world: &World, registry: &BlockRegistry) -> f32 {
    if amount == 0.0 || !amount.is_finite() {
        return 0.0;
    }
    let half_w = PLAYER_WIDTH / 2.0;
    let other = 2 - axis;
    let (c0, c1) = (foot[other] - half_w + FOOT_INSET, foot[other] + half_w - FOOT_INSET);
    let (y0, y1) = (foot.y, foot.y + PLAYER_HEIGHT - 0.01);
    let sign = amount.signum();
    let edge = foot[axis] + sign * half_w;
    let target = edge + amount;
    let (lo, hi) = if sign > 0.0 { (edge, target) } else { (target, edge) };
    let mut allowed = amount.abs();
    for a in lo.floor() as i32 - 1..=hi.floor() as i32 + 1 {
        for by in y0.floor() as i32..=y1.floor() as i32 {
            for c in c0.floor() as i32..=c1.floor() as i32 {
                let (bx, bz) = if axis == 0 { (a, c) } else { (c, a) };
                for b in world.collision_boxes_at(bx, by, bz, registry) {
                    if !(y1 > b.min[1] && y0 < b.max[1] && c1 > b.min[other] && c0 < b.max[other]) {
                        continue;
                    }
                    // The box's span along the push axis, measured from the
                    // leading edge forward (a box wholly behind is skipped).
                    let (near, far) =
                        if sign > 0.0 { (b.min[axis] - edge, b.max[axis] - edge) } else { (edge - b.max[axis], edge - b.min[axis]) };
                    if far <= 0.0 {
                        continue;
                    }
                    allowed = allowed.min(near.max(0.0));
                }
            }
        }
    }
    sign * allowed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{self, BlockRegistry};
    use crate::play_mode::PlayMode;
    use crate::world::World;

    fn empty_setup() -> (World, BlockRegistry, Camera) {
        let world = World::new();
        let registry = BlockRegistry::new();
        let cam = Camera::new(Vec3::new(0.0, 100.0, 0.0), 1.0);
        (world, registry, cam)
    }

    fn solid_floor_setup() -> (World, BlockRegistry, Camera) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        let cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        (world, registry, cam)
    }

    /// F1 — an 11×11 platform of slabs at y=63 with the given facing.
    fn slab_floor_setup(facing: crate::meta::Facing) -> (World, BlockRegistry, Camera) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(x, 63, z, block::STONE_SLAB);
                world.set_meta((x, 63, z), crate::meta::with_facing(0, facing));
            }
        }
        let cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        (world, registry, cam)
    }

    #[test]
    fn full_cube_collision_boxes_match_legacy_is_solid() {
        // Regression guard: a full-cube solid returns exactly the unit box the
        // old boolean path assumed; air returns nothing.
        let (world, registry, _) = solid_floor_setup();
        let boxes = world.collision_boxes_at(0, 63, 0, &registry);
        assert_eq!(boxes.len(), 1);
        assert_eq!(
            boxes[0],
            crate::block_shape::Aabb::new([0.0, 63.0, 0.0], [1.0, 64.0, 1.0])
        );
        assert!(world.collision_boxes_at(0, 80, 0, &registry).is_empty());
    }

    #[test]
    fn player_lands_on_bottom_slab_at_half_height() {
        use crate::meta::Facing;
        let (world, registry, cam) = slab_floor_setup(Facing::Down);
        let mut p = Player::new(Vec3::new(0.0, 65.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..80 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "should rest on the slab");
        // Slab cell y=63, bottom slab top = 63.5.
        assert!(
            (p.pos.y - 63.5).abs() < 0.01,
            "foot should rest at 63.5, got {}",
            p.pos.y
        );
    }

    #[test]
    fn player_lands_on_top_slab_at_full_height() {
        use crate::meta::Facing;
        let (world, registry, cam) = slab_floor_setup(Facing::Up);
        let mut p = Player::new(Vec3::new(0.0, 65.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..80 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground);
        // Top slab in cell 63 occupies [63.5, 64.0]; foot rests at 64.0.
        assert!(
            (p.pos.y - 64.0).abs() < 0.01,
            "foot should rest at 64.0, got {}",
            p.pos.y
        );
    }

    #[test]
    fn tick_is_deterministic_same_inputs_same_outputs() {
        // Run the same intent sequence twice and assert byte-identical state.
        // Critical precondition for Task 1d's client prediction + server
        // reconciliation: if Player::tick isn't deterministic, clients and
        // server never agree.
        let (world, registry, cam) = solid_floor_setup();

        let intent = PlayerIntent {
            move_forward: 1.0,
            move_right: 0.0,
            sprint: false, sneak: false,
            jump_held: false, jump_pressed: false,
            ..Default::default()
        };

        let mut p1 = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let mut p2 = Player::new(Vec3::new(0.0, 64.0, 0.0));

        for _ in 0..100 {
            p1.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            p2.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
        }

        assert_eq!(p1.pos.to_array(), p2.pos.to_array(), "position drift");
        assert_eq!(p1.velocity.to_array(), p2.velocity.to_array(), "velocity drift");
        assert_eq!(p1.on_ground, p2.on_ground);
        assert_eq!(p1.flying, p2.flying);
    }

    #[test]
    fn gravity_pulls_player_down_when_airborne() {
        let (world, registry, cam) = empty_setup();
        let mut p = Player::new(Vec3::new(0.0, 100.0, 0.0));
        let idle = PlayerIntent::default();

        let start_y = p.pos.y;
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            p.pos.y < start_y,
            "gravity should have pulled player down: start={start_y}, end={}",
            p.pos.y,
        );
        assert!(p.velocity.y < 0.0, "y velocity should be negative (falling)");
    }

    /// W2 review — falling through an unloaded column must not bank fall
    /// distance: when the column then generates around the body, the landing
    /// deals nothing.
    #[test]
    fn fall_through_unloaded_column_then_chunks_appear_deals_no_damage() {
        let (mut world, registry, cam) = empty_setup();
        let mut p = Player::new(Vec3::new(0.5, 100.0, 0.5));
        let idle = PlayerIntent::default();
        let mut ticks = 0;
        while p.pos.y > 58.0 && ticks < 400 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
            ticks += 1;
        }
        assert!(p.pos.y <= 58.0, "the player should have fallen ~40 blocks");
        assert_eq!(p.fall_distance, 0.0, "no fall distance banked in a void column");
        assert!(p.pending_landing.is_none());
        // The column generates under the body mid-fall.
        let floor_y = p.pos.y.floor() as i32 - 1;
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(x, floor_y, z, block::STONE);
            }
        }
        for _ in 0..30 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "the player should have landed on the new floor");
        let dmg = p.pending_landing.take().map_or(0, |l| {
            crate::survival::fall_damage(
                l.fall_distance,
                l.landing_block,
                crate::survival::FallFlags::default(),
            )
        });
        assert_eq!(dmg, 0, "landing after the column appeared must deal 0");
    }

    #[test]
    fn player_lands_on_solid_floor() {
        // Dropping from slightly above the floor converges to rest.
        let (world, registry, cam) = solid_floor_setup();
        let mut p = Player::new(Vec3::new(0.0, 65.0, 0.0));
        let idle = PlayerIntent::default();

        for _ in 0..60 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        // Top of the floor is y=64, player foot should be on it.
        assert!(p.on_ground, "player should be on ground after landing");
        assert!(
            (p.pos.y - 64.0).abs() < 0.01,
            "player foot should rest at y=64, got {}",
            p.pos.y
        );
    }

    #[test]
    fn stop_drag_decays_horizontal_speed_quickly_when_input_stops() {
        // 2026-06-16 playtest ("slide too much when you stop") — pin the tuned
        // feel value so a future edit can't silently drift it, and pin the
        // decay behaviour it produces: grounded + no input must shed speed
        // fast rather than let the player skate.
        assert_eq!(STOP_DRAG, 0.6, "tuned feel value — must not drift silently");

        let (world, registry, cam) = solid_floor_setup();
        let mut p = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let moving = PlayerIntent { move_forward: 1.0, ..Default::default() };
        let idle = PlayerIntent::default();

        // Build up horizontal speed while grounded and moving. Kept short
        // enough that the player stays on the 11×11 platform (top speed
        // converges well before this many ticks).
        for _ in 0..15 {
            p.tick(&moving, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "should be grounded before the stop test");
        let moving_speed = (p.velocity.x * p.velocity.x + p.velocity.z * p.velocity.z).sqrt();
        assert!(moving_speed > 0.01, "should have built up horizontal speed");

        // Drop input; speed must decay below 0.01 within a small bounded
        // number of ticks (each tick multiplies horizontal velocity by
        // STOP_DRAG while grounded with no input).
        let mut speed = moving_speed;
        let mut ticks_taken = 0;
        for i in 1..=10 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
            speed = (p.velocity.x * p.velocity.x + p.velocity.z * p.velocity.z).sqrt();
            ticks_taken = i;
            if speed < 0.01 {
                break;
            }
        }
        assert!(
            speed < 0.01,
            "horizontal speed should decay below 0.01 within 10 ticks of no \
             input, got {speed} after {ticks_taken} ticks"
        );
    }

    #[test]
    fn cannot_walk_through_wall() {
        // Build a floor plus a wall at x=2.
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        for y in 64..=66 {
            for z in -5..=5 {
                world.set_block(2, y, z, block::STONE);
            }
        }
        let cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        let mut p = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let forward_x = PlayerIntent {
            move_forward: 0.0,
            move_right: 1.0, // move right (cam forward is -Z, right is +X)
            sprint: false,
            ..Default::default()
        };
        // Use a camera yaw that makes +X the forward/right direction.
        let mut cam = cam;
        cam.yaw = 0.0;

        for _ in 0..200 {
            p.tick(&forward_x, &cam, &world, &registry, PlayMode::Survival);
        }

        // Wall face is at x=2.0 from the -x side. Player width 0.6 → half 0.3.
        // So foot centre should be <= 2.0 - 0.3 = 1.7.
        assert!(
            p.pos.x <= 1.75,
            "player walked through wall: x={}",
            p.pos.x
        );
    }

    #[test]
    fn jump_does_not_exceed_bounded_height() {
        let (world, registry, cam) = solid_floor_setup();
        let mut p = Player::new(Vec3::new(0.0, 64.0, 0.0));
        // Give player one tick on the ground to establish on_ground=true,
        // then apply jump.
        let idle = PlayerIntent::default();
        let jump = PlayerIntent {
            jump_pressed: true,
            jump_held: true,
            ..Default::default()
        };
        for _ in 0..5 { p.tick(&idle, &cam, &world, &registry, PlayMode::Survival); } // settle
        assert!(p.on_ground, "player should be on ground before jump");

        // One jump tick, then idle to allow arc to complete.
        p.tick(&jump, &cam, &world, &registry, PlayMode::Survival);
        let mut max_height = p.pos.y;
        for _ in 0..100 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
            if p.pos.y > max_height { max_height = p.pos.y; }
        }
        // Spec 05: jump height ~1.25 blocks above origin. Allow 1.5 ceiling.
        assert!(
            max_height <= 64.0 + 1.5,
            "jump height {} exceeds 1.5 blocks above floor y=64",
            max_height
        );
        assert!(
            max_height >= 64.0 + 1.0,
            "jump height {} below 1 block — jump didn't fire",
            max_height
        );
    }

    /// A full-width 45° rail ramp ascending +X: base ground at feet-65 to the
    /// west, four diagonal steps (each a solid block + a linking TRACK) climbing
    /// to feet-68, then a flat top platform. Spans z∈[-3,3] so the 0.6-wide
    /// player stays on it.
    pub(super) fn ramp_world_east() -> (World, BlockRegistry, Camera) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        // Base ground the player walks in from (top = 65).
        for x in -10..=-1 {
            for z in -3..=3 {
                world.set_block(x, 64, z, block::STONE);
            }
        }
        // Diagonal staircase: step i at x=i has solid top (65+i) and a rail above
        // it; each rail links one-up-and-over into the next, forming the slope.
        for i in 0..=3 {
            for z in -3..=3 {
                world.set_block(i, 64 + i, z, block::STONE); // solid step, top 65+i
                world.set_block(i, 65 + i, z, crate::rail::TRACK); // linking rail
            }
        }
        // Flat top platform at feet 68 beyond the ramp.
        for x in 4..=10 {
            for z in -3..=3 {
                world.set_block(x, 67, z, block::STONE);
            }
        }
        let mut cam = Camera::new(Vec3::new(0.0, 66.0, 0.0), 1.0);
        cam.yaw = 0.0; // +X is forward/right
        (world, registry, cam)
    }

    #[test]
    fn walks_up_a_rail_ramp_smoothly() {
        // Walking straight up the ramp climbs 1:1 with forward travel and never
        // snaps a whole block at once.
        let (world, registry, cam) = ramp_world_east();
        let mut p = Player::new(Vec3::new(-2.0, 65.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let walk = PlayerIntent { move_right: 1.0, ..Default::default() };
        let mut prev_y = p.pos.y;
        let mut max_step = 0.0f32;
        let mut mid: Option<(f32, f32)> = None;
        for _ in 0..70 {
            p.tick(&walk, &cam, &world, &registry, PlayMode::Survival);
            max_step = max_step.max((p.pos.y - prev_y).abs());
            prev_y = p.pos.y;
            if mid.is_none() && (1.3..=1.7).contains(&p.pos.x) {
                mid = Some((p.pos.x, p.pos.y));
            }
        }
        assert!(p.pos.x > 3.5, "should have climbed the ramp, x={}", p.pos.x);
        assert!(
            (p.pos.y - 68.0).abs() < 0.25,
            "should stand on the 68 top, y={}",
            p.pos.y
        );
        // Smooth: never a full-block snap (a 1:1 slope at walking speed rises a
        // fraction of a block per tick).
        assert!(
            max_step < 0.45,
            "climb must be smooth, biggest single-tick rise was {}",
            max_step
        );
        // 1:1: the slope is anchored at (x=0, feet=65), so mid-ramp feet ≈ 65+x.
        let (mx, my) = mid.expect("player should pass through mid-ramp");
        assert!(
            (my - (65.0 + mx)).abs() < 0.5,
            "mid-ramp feet {my} should track the 1:1 slope (65+x={})",
            65.0 + mx
        );
    }

    #[test]
    fn stopping_mid_ramp_holds_height() {
        // Regression: stopping half-way up must not drop the player — the feet
        // stay on the slope at the height they climbed to.
        let (world, registry, cam) = ramp_world_east();
        let mut p = Player::new(Vec3::new(-2.0, 65.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let walk = PlayerIntent { move_right: 1.0, ..Default::default() };
        // Climb until part-way up the ramp.
        for _ in 0..28 {
            p.tick(&walk, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            p.pos.x > 0.8 && p.pos.y > 65.8,
            "precondition: should be part-way up the ramp (x={}, y={})",
            p.pos.x,
            p.pos.y
        );
        // Let residual momentum settle (releasing the key coasts a fraction),
        // then capture the resting height.
        for _ in 0..10 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let held = p.pos.y;
        assert!(held > 65.8, "precondition: still part-way up (y={held})");
        // Standing still from here must hold that height exactly (no sinking).
        for _ in 0..20 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            (p.pos.y - held).abs() < 0.02,
            "standing still on the ramp must hold height: {held} -> {}",
            p.pos.y
        );
    }

    #[test]
    fn walks_down_a_rail_ramp_smoothly() {
        // Walking down the ramp descends smoothly, gluing the feet to the slope.
        let (world, registry, cam) = ramp_world_east();
        let mut p = Player::new(Vec3::new(5.0, 68.0, 0.0)); // on the top platform
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let walk = PlayerIntent { move_right: -1.0, ..Default::default() }; // west, down
        let mut prev_y = p.pos.y;
        let mut max_step = 0.0f32;
        for _ in 0..55 {
            p.tick(&walk, &cam, &world, &registry, PlayMode::Survival);
            max_step = max_step.max((p.pos.y - prev_y).abs());
            prev_y = p.pos.y;
        }
        assert!(p.pos.x < 0.5, "should have descended past the base, x={}", p.pos.x);
        assert!(
            (p.pos.y - 65.0).abs() < 0.3,
            "should end on the base at 65, y={}",
            p.pos.y
        );
        assert!(
            max_step < 0.5,
            "descent must be smooth, biggest single-tick drop was {}",
            max_step
        );
    }

    #[test]
    fn ramp_side_on_approach_does_not_climb() {
        // Direction gate: heading up the slope axis climbs, but moving across it
        // (off-axis beyond tolerance) does not ride up — it stays a wall.
        let (world, registry, cam) = ramp_world_east();
        let idle = PlayerIntent::default();

        // Control — walking +X (on-axis) climbs.
        let mut pc = Player::new(Vec3::new(-1.0, 65.0, 0.0));
        for _ in 0..5 {
            pc.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let fwd = PlayerIntent { move_right: 1.0, ..Default::default() };
        for _ in 0..40 {
            pc.tick(&fwd, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(pc.pos.y > 66.5, "on-axis walk should climb, y={}", pc.pos.y);

        // Gate — from the base, walking across the slope (−Z) must not climb.
        let mut pz = Player::new(Vec3::new(0.0, 65.0, 0.0));
        for _ in 0..5 {
            pz.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let across = PlayerIntent { move_forward: 1.0, ..Default::default() }; // yaw 0 → −Z
        for _ in 0..15 {
            pz.tick(&across, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(pz.pos.z.abs() > 0.5, "should have moved across, z={}", pz.pos.z);
        assert!(
            pz.pos.y < 65.6,
            "moving across the slope must not climb it, y={}",
            pz.pos.y
        );
    }

    #[test]
    fn bare_step_without_rail_still_blocks() {
        // A 1-block step WITHOUT a rail must still block — the auto step-up is
        // gated to rail-topped blocks, never a general 1-block wall-climb.
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        for z in -5..=5 {
            world.set_block(2, 64, z, block::STONE); // bare step, nothing on top
        }
        let mut cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        cam.yaw = 0.0;
        let mut p = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let walk = PlayerIntent { move_right: 1.0, ..Default::default() };
        for _ in 0..200 {
            p.tick(&walk, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            p.pos.x <= 1.75,
            "player should be blocked by the bare step, x={}",
            p.pos.x
        );
        assert!(
            p.pos.y < 64.5,
            "player should not have climbed the bare step, y={}",
            p.pos.y
        );
    }

    /// A long, narrow runway (x=-100..=100, z=-2..=2) at y=63 — long enough
    /// that a full-tilt sprint never runs off the edge within the ~60-tick
    /// window the sprint-boots tests below settle over.
    fn runway_setup() -> (World, BlockRegistry, Camera) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -100..=100 {
            for z in -2..=2 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        let cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        (world, registry, cam)
    }

    /// Task 15 — Rubber Boots sprint bonus. `Player::sprint_boots_mult`
    /// (set by the caller from `armour::sprint_multiplier`) must scale the
    /// grounded sprint top speed by exactly that factor.
    #[test]
    fn rubber_boots_sprint_multiplier_scales_top_speed() {
        let (world, registry, cam) = runway_setup();
        let sprint = PlayerIntent { move_right: 1.0, sprint: true, ..Default::default() };

        let mut bare = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let mut booted = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let mult = crate::armour::sprint_multiplier(Some(crate::armour::ArmourMaterial::Rubber));
        booted.sprint_boots_mult = mult;

        // Run to steady-state top speed (drag/accel converge within ~40 ticks).
        for _ in 0..60 {
            bare.tick(&sprint, &cam, &world, &registry, PlayMode::Survival);
            booted.tick(&sprint, &cam, &world, &registry, PlayMode::Survival);
        }

        // Both stay grounded on the runway — pure-horizontal velocity, so
        // `.length()` is the sprint speed with no vertical contamination.
        assert!(bare.on_ground && booted.on_ground, "both should still be on the runway");
        let bare_speed = bare.velocity.length();
        let booted_speed = booted.velocity.length();
        assert!(bare_speed > 0.0, "bare sprint should be moving");
        let ratio = booted_speed / bare_speed;
        assert!(
            (ratio - mult).abs() < 0.01,
            "booted speed should be exactly the multiplier ({mult}) times bare speed, got ratio {ratio}"
        );
        // Belt-and-braces per the task brief: the multiplier stays capped at
        // 1.4. The live server gate (server.rs MAX_HORIZONTAL_PER_TICK =
        // 1.089 × 1.5 ≈ 1.6335 b/tick, FLY_SPRINT_SPEED-derived) has ample
        // room, but 1.4 keeps booted sprint-jump (≈0.597 b/tick peak) well
        // clear; full rationale on `armour::sprint_multiplier`.
        assert!(mult <= 1.4, "boots multiplier must stay capped at 1.4, got {mult}");
    }

    /// Off-hand release (slice 5) — a raised shield walks at sneak speed and does not
    /// sprint, with none of sneak's edge protection.
    #[test]
    fn a_raised_shield_walks_at_sneak_speed_and_does_not_sprint() {
        let (world, registry, cam) = runway_setup();
        let run = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.0, 64.0, 0.0));
            for _ in 0..60 {
                p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            }
            assert!(p.on_ground);
            p.velocity.length()
        };
        let walk = run(PlayerIntent { move_right: 1.0, ..Default::default() });
        let sneak = run(PlayerIntent { move_right: 1.0, sneak: true, ..Default::default() });
        let sprint = run(PlayerIntent { move_right: 1.0, sprint: true, ..Default::default() });
        let guard = run(PlayerIntent { move_right: 1.0, guarding: true, ..Default::default() });
        let guard_sprint = run(PlayerIntent { move_right: 1.0, guarding: true, sprint: true, ..Default::default() });
        assert!(sneak < walk && walk < sprint, "the speeds are ordered ({sneak} < {walk} < {sprint})");
        assert!((guard - sneak).abs() < 1e-4, "guarding walks at sneak speed ({guard} vs {sneak})");
        assert!((guard_sprint - sneak).abs() < 1e-4, "and a sprint held with it does not sprint ({guard_sprint})");
    }

    /// pt1124 (0.2.43) — looking through a spyglass walks at sneak speed and does not
    /// sprint, as a raised shield does.
    #[test]
    fn looking_through_a_spyglass_walks_at_sneak_speed_and_does_not_sprint() {
        let (world, registry, cam) = runway_setup();
        let run = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.0, 64.0, 0.0));
            for _ in 0..60 {
                p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            }
            p.velocity.length()
        };
        let sneak = run(PlayerIntent { move_right: 1.0, sneak: true, ..Default::default() });
        let look = run(PlayerIntent { move_right: 1.0, sighting: true, ..Default::default() });
        let look_sprint = run(PlayerIntent { move_right: 1.0, sighting: true, sprint: true, ..Default::default() });
        assert!((look - sneak).abs() < 1e-4, "looking walks at sneak speed ({look} vs {sneak})");
        assert!((look_sprint - sneak).abs() < 1e-4, "and a sprint held with it does not sprint ({look_sprint})");
        // The server builds the same intent from the joiner's input.
        let pkt = crate::protocol::InputPacket { spyglass_raised: true, ..Default::default() };
        assert!(PlayerIntent::from_input_packet(&pkt).sighting);
    }

    fn horizontal(v: Vec3) -> f32 {
        Vec3::new(v.x, 0.0, v.z).length()
    }

    /// pt1124 review 4 item 6 — on a ladder a look walks off at sneak speed, and the
    /// climb (jump up, sneak down) is unchanged.
    #[test]
    fn looking_through_a_spyglass_on_a_ladder_walks_at_sneak_speed_and_still_climbs() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        for y in 64..=70 {
            world.set_block(0, y, 0, block::LADDER);
        }
        let cam = Camera::new(Vec3::new(0.5, 66.0, 0.5), 1.0);
        let one = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.5, 66.0, 0.5));
            p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            p.velocity
        };
        let walk = one(PlayerIntent { move_right: 1.0, jump_held: true, ..Default::default() });
        let look = one(PlayerIntent { move_right: 1.0, jump_held: true, sighting: true, sprint: true, ..Default::default() });
        assert!((horizontal(walk) - WALK_SPEED / 20.0).abs() < 1e-4, "the ladder walks at walk speed ({walk})");
        assert!((horizontal(look) - SNEAK_SPEED / 20.0).abs() < 1e-4, "a look on it at sneak speed ({look})");
        assert_eq!(look.y, ladder_climb_vy(true, false), "and the climb is the ladder's own");
        let down = one(PlayerIntent { sneak: true, sighting: true, ..Default::default() });
        assert_eq!(down.y, ladder_climb_vy(false, true), "sneak still climbs down");
    }

    /// pt1124 review 4 item 6 — in water a look never swim-sprints, and swimming up
    /// and down is unchanged (the plain swim's own vector).
    #[test]
    fn looking_through_a_spyglass_in_water_does_not_swim_sprint() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -12..=12 {
            for z in -12..=12 {
                world.set_block(x, 59, z, block::STONE);
                for y in 60..=70 {
                    world.set_block(x, y, z, block::WATER);
                }
            }
        }
        let cam = Camera::new(Vec3::new(0.5, 65.0, 0.5), 1.0);
        let run = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.5, 65.0, 0.5));
            for _ in 0..20 {
                p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            }
            assert!(p.in_water);
            p.velocity
        };
        let swim = run(PlayerIntent { move_right: 1.0, jump_held: true, ..Default::default() });
        let sprint = run(PlayerIntent { move_right: 1.0, jump_held: true, sprint: true, ..Default::default() });
        let look = run(PlayerIntent { move_right: 1.0, jump_held: true, sprint: true, sighting: true, ..Default::default() });
        assert!(horizontal(sprint) > horizontal(swim) * 1.2, "a swim sprint is faster ({sprint} vs {swim})");
        assert!((look - swim).length() < 1e-5, "a look swims as a plain swim, up included ({look} vs {swim})");
    }

    /// pt1124 review 4 item 6 — in Creative flight a look moves across at sneak speed
    /// with no sprint, and rises and sinks at flight speed.
    #[test]
    fn looking_through_a_spyglass_in_flight_moves_across_at_sneak_speed_and_keeps_up_and_down() {
        let world = World::new();
        let registry = BlockRegistry::new();
        let cam = Camera::new(Vec3::new(0.5, 90.0, 0.5), 1.0);
        let one = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.5, 90.0, 0.5));
            p.flying = true;
            p.tick(&intent, &cam, &world, &registry, PlayMode::Creative);
            p.velocity
        };
        let fly = one(PlayerIntent { move_forward: 1.0, sprint: true, ..Default::default() });
        assert!((horizontal(fly) - FLY_SPRINT_SPEED / 20.0).abs() < 1e-3, "sprint flight ({fly})");
        let look = one(PlayerIntent { move_forward: 1.0, sprint: true, sighting: true, ..Default::default() });
        assert!((horizontal(look) - SNEAK_SPEED / 20.0).abs() < 1e-4, "a look flies across at sneak speed ({look})");
        let up = one(PlayerIntent { move_forward: 1.0, jump_held: true, sprint: true, sighting: true, ..Default::default() });
        assert!((horizontal(up) - SNEAK_SPEED / 20.0).abs() < 1e-4, "still sneak speed across while rising ({up})");
        assert!((up.y - FLY_SPEED / 20.0).abs() < 1e-4, "and rises at flight speed ({up})");
        let down = one(PlayerIntent { sneak: true, sighting: true, ..Default::default() });
        assert!((down.y + FLY_SPEED / 20.0).abs() < 1e-4, "and sinks at flight speed ({down})");
    }

    /// pt1124 review 4 item 6 — on a ladder a raised shield walks off at sneak speed,
    /// and the climb (jump up, sneak down) is unchanged.
    #[test]
    fn a_raised_shield_on_a_ladder_walks_at_sneak_speed_and_still_climbs() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        for y in 64..=70 {
            world.set_block(0, y, 0, block::LADDER);
        }
        let cam = Camera::new(Vec3::new(0.5, 66.0, 0.5), 1.0);
        let one = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.5, 66.0, 0.5));
            p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            p.velocity
        };
        let walk = one(PlayerIntent { move_right: 1.0, jump_held: true, ..Default::default() });
        let guard = one(PlayerIntent { move_right: 1.0, jump_held: true, guarding: true, sprint: true, ..Default::default() });
        assert!((horizontal(walk) - WALK_SPEED / 20.0).abs() < 1e-4, "the ladder walks at walk speed ({walk})");
        assert!((horizontal(guard) - SNEAK_SPEED / 20.0).abs() < 1e-4, "a guard on it at sneak speed ({guard})");
        assert_eq!(guard.y, ladder_climb_vy(true, false), "and the climb is the ladder's own");
        let down = one(PlayerIntent { sneak: true, guarding: true, ..Default::default() });
        assert_eq!(down.y, ladder_climb_vy(false, true), "sneak still climbs down");
    }

    /// pt1124 review 4 item 6 — in water a raised shield never swim-sprints, and
    /// swimming up and down is unchanged (the plain swim's own vector).
    #[test]
    fn a_raised_shield_in_water_does_not_swim_sprint() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -12..=12 {
            for z in -12..=12 {
                world.set_block(x, 59, z, block::STONE);
                for y in 60..=70 {
                    world.set_block(x, y, z, block::WATER);
                }
            }
        }
        let cam = Camera::new(Vec3::new(0.5, 65.0, 0.5), 1.0);
        let run = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.5, 65.0, 0.5));
            for _ in 0..20 {
                p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            }
            assert!(p.in_water);
            p.velocity
        };
        let swim = run(PlayerIntent { move_right: 1.0, jump_held: true, ..Default::default() });
        let sprint = run(PlayerIntent { move_right: 1.0, jump_held: true, sprint: true, ..Default::default() });
        let guard = run(PlayerIntent { move_right: 1.0, jump_held: true, sprint: true, guarding: true, ..Default::default() });
        assert!(horizontal(sprint) > horizontal(swim) * 1.2, "a swim sprint is faster ({sprint} vs {swim})");
        assert!((guard - swim).length() < 1e-5, "a guard swims as a plain swim, up included ({guard} vs {swim})");
    }

    /// pt1124 review 4 item 6 — in Creative flight a raised shield moves across at
    /// sneak speed with no sprint, and rises and sinks at flight speed.
    #[test]
    fn a_raised_shield_in_flight_moves_across_at_sneak_speed_and_keeps_up_and_down() {
        let world = World::new();
        let registry = BlockRegistry::new();
        let cam = Camera::new(Vec3::new(0.5, 90.0, 0.5), 1.0);
        let one = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(0.5, 90.0, 0.5));
            p.flying = true;
            p.tick(&intent, &cam, &world, &registry, PlayMode::Creative);
            p.velocity
        };
        let fly = one(PlayerIntent { move_forward: 1.0, sprint: true, ..Default::default() });
        assert!((horizontal(fly) - FLY_SPRINT_SPEED / 20.0).abs() < 1e-3, "sprint flight ({fly})");
        let guard = one(PlayerIntent { move_forward: 1.0, sprint: true, guarding: true, ..Default::default() });
        assert!((horizontal(guard) - SNEAK_SPEED / 20.0).abs() < 1e-4, "a guard flies across at sneak speed ({guard})");
        let up = one(PlayerIntent { move_forward: 1.0, jump_held: true, sprint: true, guarding: true, ..Default::default() });
        assert!((horizontal(up) - SNEAK_SPEED / 20.0).abs() < 1e-4, "still sneak speed across while rising ({up})");
        assert!((up.y - FLY_SPEED / 20.0).abs() < 1e-4, "and rises at flight speed ({up})");
        let down = one(PlayerIntent { sneak: true, guarding: true, ..Default::default() });
        assert!((down.y + FLY_SPEED / 20.0).abs() < 1e-4, "and sinks at flight speed ({down})");
    }

    /// A guard is not a crouch: no ledge protection, so a body walks off an edge.
    #[test]
    fn a_raised_shield_has_no_sneak_edge_protection() {
        let registry = BlockRegistry::new();
        let mut world = World::new();
        for x in -3..=0 {
            for z in -2..=2 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        let cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        let walk_off = |intent: PlayerIntent| {
            let mut p = Player::new(Vec3::new(-0.5, 64.0, 0.0));
            for _ in 0..60 {
                p.tick(&intent, &cam, &world, &registry, PlayMode::Survival);
            }
            p.pos.x
        };
        let sneaking = walk_off(PlayerIntent { move_right: 1.0, sneak: true, ..Default::default() });
        let guarding = walk_off(PlayerIntent { move_right: 1.0, guarding: true, ..Default::default() });
        // The platform's edge is x = 1.0; a sneaking body's ledge guard lets it
        // stop with its centre a little past the edge, not walk on.
        assert!(sneaking < 1.5, "a sneaking body stops at the edge ({sneaking})");
        assert!(guarding > sneaking + 0.5, "a guarding body walks off it ({guarding} vs {sneaking})");
    }

    #[test]
    fn no_rubber_boots_leaves_sprint_speed_unchanged() {
        let (world, registry, cam) = runway_setup();
        let sprint = PlayerIntent { move_right: 1.0, sprint: true, ..Default::default() };

        let mut default_mult = Player::new(Vec3::new(0.0, 64.0, 0.0));
        let mut explicit_no_boots = Player::new(Vec3::new(0.0, 64.0, 0.0));
        explicit_no_boots.sprint_boots_mult = crate::armour::sprint_multiplier(None);

        for _ in 0..60 {
            default_mult.tick(&sprint, &cam, &world, &registry, PlayMode::Survival);
            explicit_no_boots.tick(&sprint, &cam, &world, &registry, PlayMode::Survival);
        }

        assert!(
            (default_mult.velocity.length() - explicit_no_boots.velocity.length()).abs() < 1e-4,
            "no boots (default) should match explicit sprint_multiplier(None) == 1.0"
        );
    }
}

/// TDD tests for PlayMode-specific physics behaviours.
///
/// Camera at yaw=0.0 → horizontal_forward = (0, 0, -1) (Minecraft convention,
/// looking along -Z). So `move_forward = 1.0` moves the player in the -Z
/// direction. Wall blocks are placed in the -Z direction from the player start.
#[cfg(test)]
mod mode_tests {
    use super::*;
    use crate::block::{self, BlockRegistry};
    use crate::play_mode::PlayMode;
    use crate::world::World;

    /// A wall of stone blocks at z=-2, spanning y=64..=65, in a floor at y=63.
    /// Player foot starts at (0.5, 64.0, 0.0) — in the -Z lane with the wall.
    /// Camera yaw=0 → forward is -Z, so `move_forward=1.0` drives the player
    /// into the wall.
    fn wall_setup() -> (World, BlockRegistry, Camera) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        // Floor at y=63 so player lands at foot y=64.
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        // Wall at z=-2 (player moves in -Z direction toward it).
        for y in 64..=65 {
            for x in -5..=5 {
                world.set_block(x, y, -2, block::STONE);
            }
        }
        // Camera yaw=0 → horizontal_forward = (0, 0, -1).
        let cam = Camera::new(Vec3::new(0.5, 64.0, 0.0), 1.0);
        (world, registry, cam)
    }

    fn forward_input() -> PlayerIntent {
        PlayerIntent {
            move_forward: 1.0,
            ..Default::default()
        }
    }

    // ── #30 — ladder climbing ────────────────────────────────────────

    #[test]
    fn ladder_climb_vy_directions() {
        let up = ladder_climb_vy(true, false);
        let down = ladder_climb_vy(false, true);
        assert!(up > 0.0, "jump climbs up");
        assert!(down < 0.0, "sneak climbs down");
        assert_eq!(ladder_climb_vy(false, false), 0.0, "no input clings in place");
        assert_eq!(up, -down, "symmetric up/down speed");
    }

    fn jump_input() -> PlayerIntent {
        PlayerIntent { jump_held: true, ..Default::default() }
    }

    #[test]
    fn standing_in_a_ladder_climbs_up_on_jump_not_falls() {
        // A ladder column at the player's cell; holding jump rises steadily,
        // and crucially does NOT fall under gravity while clinging.
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -2..=2 {
            for z in -2..=2 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        // Ladder column spanning y=64..=70 at the player's cell (0,_,0).
        for y in 64..=70 {
            world.set_block(0, y, 0, block::LADDER);
        }
        let cam = Camera::new(Vec3::new(0.5, 64.0, 0.5), 1.0);
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
        let start_y = p.pos.y;
        for _ in 0..10 {
            p.tick(&jump_input(), &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.pos.y > start_y + 0.5, "held jump climbs the ladder, y={}", p.pos.y);

        // Now cling (no input): should hold height, not plummet.
        let held_y = p.pos.y;
        p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
        assert!((p.pos.y - held_y).abs() < 0.05, "clings in place, y={}", p.pos.y);
    }

    // ── #2 — sneak edge-protection ──────────────────────────────────

    /// A 3×3 plateau at y=63 (blocks x∈0..=2, z∈0..=2 → world x,z ∈ [0,3]),
    /// surrounded by void. Camera yaw=0 → `move_right=1.0` drives +X toward the
    /// far edge at x=3.0.
    fn plateau_setup() -> (World, BlockRegistry, Camera) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in 0..=2 {
            for z in 0..=2 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        let mut cam = Camera::new(Vec3::new(0.5, 64.0, 0.5), 1.0);
        cam.yaw = 0.0;
        (world, registry, cam)
    }

    fn sneak_right_input() -> PlayerIntent {
        PlayerIntent { move_right: 1.0, sneak: true, ..Default::default() }
    }

    fn walk_right_input() -> PlayerIntent {
        PlayerIntent { move_right: 1.0, ..Default::default() }
    }

    #[test]
    fn sneaking_does_not_walk_off_ledge() {
        // Sneaking toward the +X void edge must keep the player on the plateau —
        // never falling off — even after sustained input.
        let (world, registry, cam) = plateau_setup();
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
        // Settle onto the plateau first.
        for _ in 0..5 {
            p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "player should be grounded before sneaking");

        for _ in 0..120 {
            p.tick(&sneak_right_input(), &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            p.on_ground && p.pos.y > 63.5,
            "sneaking must keep the player on the plateau, got pos.y={} on_ground={}",
            p.pos.y,
            p.on_ground,
        );
    }

    /// Tier 3 S8g-1 — sneaking into an edge from just short of it (the start the grapple's
    /// leash test found): the guard and the ground test agree on the footprint, so the body
    /// never creeps a hair over the edge and drops (it fell at step 23 before).
    #[test]
    fn sneaking_into_an_edge_never_creeps_off_it() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in 40..=56 {
            for z in -2..=2 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        let mut cam = Camera::new(Vec3::ZERO, 1.0);
        cam.yaw = -std::f32::consts::FRAC_PI_2;
        let east = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
        for start in [56.65_f32, 56.5, 55.9, 56.69] {
            let mut p = Player::new(Vec3::new(start, 64.0, 0.5));
            p.on_ground = true;
            for i in 0..200 {
                p.tick(&east, &cam, &world, &registry, PlayMode::Survival);
                assert!(p.on_ground && p.pos.y == 64.0, "from {start}, step {i}: slipped off at x {}", p.pos.x);
            }
        }
    }

    /// Codex S8g-1 diff review (minor): the sneak guard finds the box the feet stand on, so a
    /// bridge of bottom slabs (or the lower tread of stairs) over a drop can be walked while
    /// sneaking, and it still stops the body at the bridge's end and side. Before, the guard
    /// read the cell under the slab (`floor(y) - 1`), found air everywhere and froze the body.
    #[test]
    fn sneaking_on_slabs_and_stair_treads_walks_them_and_stops_at_their_edge() {
        use crate::block_shape::{self, BlockShape};
        use crate::meta::{self, Facing};
        let registry = BlockRegistry::new();
        let mut cam = Camera::new(Vec3::ZERO, 1.0);
        cam.yaw = -std::f32::consts::FRAC_PI_2; // forward = +X
        let east = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
        let stair_m = meta::with_facing(0, Facing::North);
        let step_box = block_shape::collision_aabbs(BlockShape::Stairs, stair_m)
            .into_iter()
            .find(|b| b.min[1] >= 0.5)
            .expect("a stair has a step");
        // On the tread, the body hangs over the side away from the step.
        let stair_z = if step_box.min[2] <= 0.0 { 1.0 } else { 0.0 };
        for (name, id, m, z) in [("slab", block::STONE_SLAB, meta::with_facing(0, Facing::Down), 0.5), ("stair tread", block::STONE_STAIRS, stair_m, stair_z)] {
            let mut world = World::new();
            for x in 0..=10 {
                world.set_block(x, 63, 0, id);
                world.set_meta((x, 63, 0), m);
            }
            let mut p = Player::new(Vec3::new(1.5, 63.6, z));
            for _ in 0..3 {
                p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
            }
            assert!(p.on_ground && p.pos.y == 63.5, "{name}: standing on the tread at {}", p.pos);
            for i in 0..200 {
                p.tick(&east, &cam, &world, &registry, PlayMode::Survival);
                assert!(p.on_ground && p.pos.y == 63.5, "{name} step {i}: fell off at {}", p.pos);
            }
            assert!(p.pos.x > 10.5, "{name}: sneaking walked the bridge (to x {})", p.pos.x);
            assert!(p.pos.x < 11.3, "{name}: and stopped at its end (x {})", p.pos.x);
        }
        // A half-block step down (a slab's end onto the floor) is still allowed while sneaking,
        // as before; a whole block down is not (the edge tests above).
        let mut world = World::new();
        for x in -2..=8 {
            for z in -2..=2 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        for x in -2..=2 {
            world.set_block(x, 64, 0, block::STONE_SLAB);
            world.set_meta((x, 64, 0), meta::with_facing(0, Facing::Down));
        }
        let mut p = Player::new(Vec3::new(0.5, 64.6, 0.5));
        for _ in 0..3 {
            p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
        }
        assert_eq!(p.pos.y, 64.5, "on the slab");
        for _ in 0..120 {
            p.tick(&east, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.pos.x > 4.0 && p.pos.y == 64.0, "stepped down half a block onto the floor: {}", p.pos);
    }

    /// Codex S8g-1 diff review, major 2: an inner corner (supports at (x, z) = (0, 1) and
    /// (1, 0)) walked diagonally while sneaking. Each axis alone keeps a support under the feet;
    /// the two together lose both, so the guard must check the combined endpoint too.
    #[test]
    fn sneaking_diagonally_into_an_inner_corner_never_drops_off() {
        let registry = BlockRegistry::new();
        let mut world = World::new();
        world.set_block(0, 63, 1, block::STONE);
        world.set_block(1, 63, 0, block::STONE);
        let mut cam = Camera::new(Vec3::ZERO, 1.0);
        // forward = (+X, +Z) diagonal: yaw so that forward is (1, 0, 1)/sqrt 2.
        let d = Vec3::new(1.0, 0.0, 1.0).normalize();
        cam.yaw = (-d.x).atan2(-d.z);
        let diag = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
        let mut p = Player::new(Vec3::new(1.28, 64.0, 1.285));
        p.on_ground = true;
        for i in 0..80 {
            p.tick(&diag, &cam, &world, &registry, PlayMode::Survival);
            assert!(p.on_ground && p.pos.y == 64.0, "step {i}: dropped off the corner at {}", p.pos);
        }
    }

    /// Codex S8g-1 recheck N2: sneaking up and down a rail ramp travels. The track has no
    /// collision box and the ramp holds the feet up to a block above the step, so support taken
    /// from collision boxes alone found none and the guard zeroed the walk.
    #[test]
    fn sneaking_up_and_down_a_rail_ramp_travels() {
        let (world, registry, cam) = super::tests::ramp_world_east();
        let idle = PlayerIntent::default();
        let up = PlayerIntent { move_right: 1.0, sneak: true, ..Default::default() };
        let mut p = Player::new(Vec3::new(-2.0, 65.0, 0.0));
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        for _ in 0..400 {
            p.tick(&up, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.pos.x > 4.5 && (p.pos.y - 68.0).abs() < 0.25, "sneaked up the ramp to the top: {}", p.pos);
        let down = PlayerIntent { move_right: -1.0, sneak: true, ..Default::default() };
        let mut p = Player::new(Vec3::new(5.0, 68.0, 0.0));
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        for _ in 0..400 {
            p.tick(&down, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.pos.x < -0.5 && (p.pos.y - 65.0).abs() < 0.3, "sneaked down the ramp to the base: {}", p.pos);
    }

    /// Codex S8g-1 recheck N2: sneaking diagonally off a bottom slab onto the corner of a lower
    /// trapdoor (a half-block step down, allowed). The guard passes the step that leaves the
    /// slab (the trapdoor's corner is under the feet), and it must keep checking through the
    /// short descent, or the walk carries the feet past the trapdoor before they reach it and
    /// the body falls to the floor nine blocks below.
    #[test]
    fn sneaking_off_a_slab_onto_a_narrow_lower_foothold_never_misses_it() {
        use crate::meta::{self, Facing};
        let registry = BlockRegistry::new();
        let mut world = World::new();
        for x in -4..=5 {
            for z in -5..=4 {
                world.set_block(x, 55, z, block::STONE);
            }
        }
        world.set_block(0, 64, 0, block::STONE_SLAB);
        world.set_meta((0, 64, 0), meta::with_facing(0, Facing::Down));
        // A closed bottom trapdoor (top 64.1875), diagonally off the slab's (+X, -Z) corner.
        world.set_block(1, 64, -1, block::OAK_TRAPDOOR);
        assert!(
            world.collision_boxes_at(1, 64, -1, &registry).iter().any(|b| (b.max[1] - 64.1875).abs() < 1e-4),
            "a closed bottom trapdoor"
        );
        let mut cam = Camera::new(Vec3::ZERO, 1.0);
        let d = Vec3::new(1.0, 0.0, 1.0).normalize();
        cam.yaw = (-d.x).atan2(-d.z);
        let diag = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
        let mut tried = 0;
        for i in 0..12 {
            for j in 0..12 {
                let start = Vec3::new(1.10 + 0.015 * i as f32, 64.5, 0.024 * j as f32);
                let mut p = Player::new(start);
                p.on_ground = true;
                for k in 0..120 {
                    p.tick(&diag, &cam, &world, &registry, PlayMode::Survival);
                    assert!(p.pos.y > 64.1, "from {start}, step {k}: missed the foothold, at {}", p.pos);
                }
                tried += 1;
            }
        }
        assert_eq!(tried, 144);
    }

    /// Codex S8g-1 recheck 2: a rail ramp approached side-on is no sneak support, as the ramp
    /// ride itself refuses it (one direction test for both). On stone at (0, 65, 0), sneaking
    /// towards +Z, with a ramp ascending +X at (0, 64, 1): before, the probe counted its tilted
    /// surface (about Y 64.95), the ride refused the perpendicular approach, and the body walked
    /// off and dropped to the rail bed at Y 64.
    #[test]
    fn a_side_on_rail_ramp_is_no_sneak_support() {
        let registry = BlockRegistry::new();
        let mut world = World::new();
        world.set_block(0, 65, 0, block::STONE);
        world.set_block(0, 63, 1, block::STONE);
        world.set_block(0, 64, 1, crate::rail::TRACK);
        world.set_block(1, 64, 1, block::STONE);
        world.set_block(1, 65, 1, crate::rail::TRACK);
        let is_track = |c: crate::rail::Cell| world.get_block(c.0, c.1, c.2) == crate::rail::TRACK;
        assert_eq!(crate::rail::rail_ascend_dir(is_track, (0, 64, 1)), Some((1, 0)), "a ramp ascending +X");
        let mut cam = Camera::new(Vec3::ZERO, 1.0);
        cam.yaw = std::f32::consts::PI; // forward = +Z
        let south = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
        let mut p = Player::new(Vec3::new(0.65, 66.0, 0.5));
        p.on_ground = true;
        for i in 0..120 {
            p.tick(&south, &cam, &world, &registry, PlayMode::Survival);
            assert!(p.pos.y > 65.9, "step {i}: walked off onto the side of the ramp, at {}", p.pos);
        }
        assert!(p.pos.z > 0.9, "and walked to the edge (z {})", p.pos.z);
    }

    /// Codex S8g-1 recheck 2 (N2 leftover): a slack rope attached is like no rope for the
    /// short step down. The slab and lower trapdoor of
    /// `sneaking_off_a_slab_onto_a_narrow_lower_foothold_never_misses_it`, with a slack hook
    /// to a block high overhead (about 16 away on a 26 rope).
    #[test]
    fn a_slack_rope_never_lets_a_sneak_miss_a_lower_foothold() {
        use crate::meta::{self, Facing};
        let registry = BlockRegistry::new();
        let mut world = World::new();
        for x in -4..=5 {
            for z in -5..=4 {
                world.set_block(x, 55, z, block::STONE);
            }
        }
        world.set_block(0, 64, 0, block::STONE_SLAB);
        world.set_meta((0, 64, 0), meta::with_facing(0, Facing::Down));
        world.set_block(1, 64, -1, block::OAK_TRAPDOOR);
        world.set_block(1, 80, 0, block::STONE);
        let mut cam = Camera::new(Vec3::ZERO, 1.0);
        let d = Vec3::new(1.0, 0.0, 1.0).normalize();
        cam.yaw = (-d.x).atan2(-d.z);
        let diag = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
        for i in 0..12 {
            for j in 0..12 {
                let start = Vec3::new(1.10 + 0.015 * i as f32, 64.5, 0.024 * j as f32);
                let mut p = Player::new(start);
                p.on_ground = true;
                p.rope = Some(crate::grapple::Rope { cell: glam::IVec3::new(1, 80, 0), face: 3, length: crate::grapple::MAX_LEN, taut: false });
                for k in 0..120 {
                    p.tick(&diag, &cam, &world, &registry, PlayMode::Survival);
                    assert!(p.rope.is_some_and(|r| !r.taut), "from {start}, step {k}: the rope stays slack");
                    assert!(p.pos.y > 64.1, "from {start}, step {k}: missed the foothold, at {}", p.pos);
                }
            }
        }
    }

    #[test]
    fn walking_off_ledge_falls_without_sneak() {
        // Contrast: the SAME approach without sneak must walk off and fall, so
        // the test above proves sneak — not some unrelated clamp — does the work.
        let (world, registry, cam) = plateau_setup();
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
        for _ in 0..5 {
            p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
        }
        for _ in 0..120 {
            p.tick(&walk_right_input(), &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            p.pos.y < 62.0,
            "walking without sneak should fall off the plateau, got pos.y={}",
            p.pos.y,
        );
    }

    #[test]
    fn spectator_passes_through_solid_block() {
        // Spectator noclip: player should fly through the wall at z=-2 and
        // end up on the far side (z < -2.3, i.e. past the back face + half-width).
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 65.0, 0.0));
        p.flying = true;
        for _ in 0..40 {
            p.tick(&forward_input(), &cam, &world, &registry, PlayMode::Spectator);
        }
        assert!(
            p.pos.z < -2.3,
            "spectator should pass through wall at z=-2, pos.z={}",
            p.pos.z
        );
    }

    #[test]
    fn creative_still_collides_with_solid_block() {
        // Creative collides: player flying toward wall at z=-2 must stop before
        // passing through. The near face of the block is at z=-2.0; with
        // player half-width=0.3 the foot centre stops at z >= -2.0 + 0.3 = -1.7.
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 65.0, 0.0));
        p.flying = true;
        for _ in 0..40 {
            p.tick(&forward_input(), &cam, &world, &registry, PlayMode::Creative);
        }
        assert!(
            p.pos.z >= -1.85,
            "creative should collide with wall at z=-2, pos.z={}",
            p.pos.z
        );
    }

    // ── 2026-09-06 — swept/sub-stepped collision ────────────────────────
    //
    // Player report: "you still go through blocks". `Player::tick` applied the
    // WHOLE per-tick displacement in one shot and resolved once, un-swept, and
    // each axis pass only inspects the single cell column the leading edge
    // lands in. Creative sprint flight is 1.089 b/tick, so the leading edge
    // could land in the cell BEYOND a 1-block wall — the wall was never
    // examined. These tests pin the fix (sub-stepped integration).

    /// Whether the player's hitbox currently overlaps any solid block cell.
    /// Shrunk by an epsilon so resting flush against a face doesn't count.
    fn hitbox_in_solid(p: &Player, world: &World, registry: &BlockRegistry) -> bool {
        const EPS: f32 = 1e-3;
        const HALF_W: f32 = 0.3;
        const HEIGHT: f32 = 1.8;
        let x0 = (p.pos.x - HALF_W + EPS).floor() as i32;
        let x1 = (p.pos.x + HALF_W - EPS).floor() as i32;
        let y0 = (p.pos.y + EPS).floor() as i32;
        let y1 = (p.pos.y + HEIGHT - EPS).floor() as i32;
        let z0 = (p.pos.z - HALF_W + EPS).floor() as i32;
        let z1 = (p.pos.z + HALF_W - EPS).floor() as i32;
        (x0..=x1).any(|bx| {
            (y0..=y1).any(|by| (z0..=z1).any(|bz| world.is_solid(bx, by, bz, registry)))
        })
    }

    /// A 1-block-thick stone floor at y=63 with nothing beneath it, so a
    /// tunnelling fall keeps going instead of being caught by a second layer.
    fn thin_floor_world() -> (World, BlockRegistry) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        (world, registry)
    }

    #[test]
    fn creative_sprint_flight_cannot_pass_a_one_block_wall() {
        // The headline regression. Sprint flight (1.089 b/tick) at the 1-thick
        // wall at z=-2, from several sub-cell start offsets along the travel
        // axis — whether the old code happened to sample the wall cell at all
        // depended on the fractional part of the position.
        //
        // The wall cell z=-2 spans world z ∈ [-2.0, -1.0]; approached from +Z
        // its near face is z=-1.0, so a collided player rests at z = -0.7.
        for start_z in [0.0f32, 0.25, 0.5, 0.75] {
            let (world, registry, cam) = wall_setup();
            let mut p = Player::new(Vec3::new(0.5, 65.0, start_z));
            p.flying = true;
            let sprint_forward = PlayerIntent {
                move_forward: 1.0,
                sprint: true,
                ..Default::default()
            };
            for tick in 0..40 {
                p.tick(&sprint_forward, &cam, &world, &registry, PlayMode::Creative);
                assert!(
                    !hitbox_in_solid(&p, &world, &registry),
                    "start_z={start_z} tick={tick}: hitbox inside a solid block at {:?}",
                    p.pos
                );
                assert!(
                    p.pos.z >= -0.85,
                    "start_z={start_z} tick={tick}: sprint flight passed the wall, pos.z={}",
                    p.pos.z
                );
            }
        }
    }

    #[test]
    fn sprint_jump_does_not_tunnel_through_a_wall() {
        // Survival sprint-jump peaks around 0.6 b/tick — inside the old
        // single-cell budget, but only just and with nothing guarding it.
        // Sub-stepping makes it structurally safe: the horizontal barrier is
        // never skipped, the player is stopped flush at z = -0.7 (the wall
        // cell z=-2 spans [-2,-1], so its near face is -1.0) and the Z
        // velocity is zeroed rather than carried through the block.
        //
        // NOTE: this deliberately stops at the point the SEPARATE Y-resolution
        // vault bug used to take over — see
        // `sprint_jump_cannot_vault_a_two_block_wall` below, which now carries
        // the full arc.
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let sprint_jump = PlayerIntent {
            move_forward: 1.0,
            sprint: true,
            jump_held: true,
            jump_pressed: true,
            ..Default::default()
        };
        // Ticks 0..=5 cover the approach, the impact and the flush rest — the
        // whole window in which tunnelling could occur.
        for tick in 0..=5 {
            p.tick(&sprint_jump, &cam, &world, &registry, PlayMode::Survival);
            assert!(
                !hitbox_in_solid(&p, &world, &registry),
                "tick={tick}: hitbox inside a solid block at {:?}",
                p.pos
            );
            assert!(
                p.pos.z >= -0.85,
                "tick={tick}: sprint-jump tunnelled past the wall face, pos.z={}",
                p.pos.z
            );
        }
        assert!(
            (p.pos.z - -0.7).abs() < 1e-3,
            "should come to rest flush against the wall face, pos.z={}",
            p.pos.z
        );
        assert_eq!(p.velocity.z, 0.0, "the wall must zero the Z velocity");
    }

    /// REGRESSION (fixed 2026-09-06, swept landing). The defect this pins:
    ///
    /// Survival, hold sprint+forward+jump into the 2-block wall at z=-2. The
    /// player rests flush at z=-0.7 with `velocity.z == 0`; the next tick
    /// `tick_survival` accelerates from zero to `velocity.z ≈ -0.0051`, so the
    /// hitbox overlaps the wall column by ~5 mm. Meanwhile the jump arc has the
    /// feet at y≈65.26 — inside the wall's UPPER cell (y=65) — and falling.
    /// `resolve_collisions` runs Y before X/Z (Spec 05 §1.4) and the falling
    /// branch used to accept ANY box in the foot's cell with `pos.y < b.max[1]`,
    /// however far above the foot that top was. The 5 mm horizontal overlap —
    /// which the X/Z passes were about to undo — therefore read as ground and
    /// the player was snapped from y=65.26 to y=66.0, onto the wall top, after
    /// which nothing blocked them (traced: z ran to -2.03 by tick 13).
    ///
    /// The fix is the swept landing rule: land only if the foot was at or above
    /// the box top BEFORE the sub-move (or was already inside it — see
    /// `a_player_already_inside_a_block_is_still_pushed_out`).
    #[test]
    fn sprint_jump_cannot_vault_a_two_block_wall() {
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.0));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let sprint_jump = PlayerIntent {
            move_forward: 1.0,
            sprint: true,
            jump_held: true,
            jump_pressed: true,
            ..Default::default()
        };
        // A jump from y=64 peaks at y=65.32 (0.42 impulse, 0.08 gravity), so
        // 65.4 is a hair above the apex and well below the wall top at y=66.
        const APEX_CEILING: f32 = 65.4;
        for tick in 0..120 {
            p.tick(&sprint_jump, &cam, &world, &registry, PlayMode::Survival);
            assert!(
                !hitbox_in_solid(&p, &world, &registry),
                "tick={tick}: hitbox inside a solid block at {:?}",
                p.pos
            );
            assert!(
                p.pos.z >= -0.85,
                "tick={tick}: sprint-jump clipped through the wall, pos.z={}",
                p.pos.z
            );
            assert!(
                p.pos.y <= APEX_CEILING,
                "tick={tick}: sprint-jump rose above the jump apex — vaulted onto \
                 the wall — pos.y={}",
                p.pos.y
            );
        }
        // ...and, once the input is released, is still on the near side,
        // resting on the FLOOR (jump_held bounces them continuously, so this
        // has to settle first or it samples a random point of the arc).
        for _ in 0..20 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "should end grounded, y={}", p.pos.y);
        assert!(
            (p.pos.y - 64.0).abs() < 1e-3,
            "should end on the floor top y=64, got {}",
            p.pos.y
        );
    }

    #[test]
    fn a_player_already_inside_a_block_is_still_pushed_out() {
        // The swept-landing rule's deliberate exception. A player whose hitbox
        // is ALREADY intersecting a solid at the start of a sub-move (spawned
        // inside terrain, a block placed on them, a teleport) keeps the old
        // unconditional push-out to the box top — the swept rule would
        // otherwise leave them stuck sinking through the world.
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(x, 63, z, block::STONE);
                world.set_block(x, 64, z, block::STONE); // a second layer to be buried in
            }
        }
        let cam = Camera::new(Vec3::new(0.5, 65.0, 0.5), 1.0);
        // Foot at 64.3 — a third of the way INTO the upper layer's cell.
        let mut p = Player::new(Vec3::new(0.5, 64.3, 0.5));
        assert!(
            hitbox_in_solid(&p, &world, &registry),
            "precondition: the player must start inside a solid"
        );
        p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
        assert!(
            (p.pos.y - 65.0).abs() < 1e-3,
            "a buried player must be pushed out onto the block top y=65, got {}",
            p.pos.y
        );
        assert!(p.on_ground, "and be grounded there");
        assert!(
            !hitbox_in_solid(&p, &world, &registry),
            "and no longer be inside a solid, pos={:?}",
            p.pos
        );
    }

    #[test]
    fn landing_on_a_step_from_above_still_works() {
        // Two halves, both of which the swept rule must leave alone.
        //
        // (a) Walk off a 1-block ledge: the drop to the floor below must land
        //     normally — a plain falling landing, foot above the box top before
        //     the sub-move.
        // (b) Sprint-JUMP up onto that same 1-block step from the low side: the
        //     player clears y=65 on the way up (the X pass stops scanning the
        //     step's cell once the foot is above it), drifts over it, and lands
        //     on top at 65.0 on the way down.
        //
        // NOTE there is no auto step-up in this engine — `STEP_HEIGHT` is dead
        // code and `bare_step_without_rail_still_blocks` pins that a 1-block
        // step WALKED into stays a wall. Only rail ramps assist (see
        // `walks_up_a_rail_ramp_smoothly`). So (b) has to be a real jump.
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -8..=60 {
            for z in -5..=5 {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        // A 1-block step starting at x=2 (its -X face is x=2.0, top y=65.0),
        // running well past anything the test walks/jumps to.
        for x in 2..=60 {
            for z in -5..=5 {
                world.set_block(x, 64, z, block::STONE);
            }
        }
        let mut cam = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        cam.yaw = 0.0; // move_right = +X

        // (a) start on TOP of the step and walk -X off its edge at x=2.0.
        let mut p = Player::new(Vec3::new(5.5, 65.0, 0.5));
        let walk_left = PlayerIntent { move_right: -1.0, ..Default::default() };
        for _ in 0..40 {
            p.tick(&walk_left, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(
            p.pos.x < 1.7,
            "should have walked off the ledge, x={}",
            p.pos.x
        );
        assert!(p.on_ground, "should have landed after the 1-block drop");
        assert!(
            (p.pos.y - 64.0).abs() < 1e-3,
            "should land on the lower floor top y=64, got {}",
            p.pos.y
        );

        // (b) sprint-jump back up onto the step from the low side.
        let mut p = Player::new(Vec3::new(0.0, 64.0, 0.5));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        let sprint_jump_right = PlayerIntent {
            move_right: 1.0,
            sprint: true,
            jump_held: true,
            jump_pressed: true,
            ..Default::default()
        };
        for tick in 0..60 {
            p.tick(&sprint_jump_right, &cam, &world, &registry, PlayMode::Survival);
            assert!(
                !hitbox_in_solid(&p, &world, &registry),
                "tick={tick}: hitbox inside a solid block at {:?}",
                p.pos
            );
        }
        // Let the arc settle so the final assertion isn't taken mid-jump.
        for _ in 0..20 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "should have settled, y={}", p.pos.y);
        assert!(
            p.pos.x > 2.0,
            "a 1-block step must still be jumpable, x={} y={}",
            p.pos.x,
            p.pos.y
        );
        assert!(
            (p.pos.y - 65.0).abs() < 1e-3,
            "should be standing on the step top y=65, got {}",
            p.pos.y
        );
    }

    #[test]
    fn jumping_beside_a_wall_lands_back_on_the_floor() {
        // Jump straight up while stood flush against the 2-block wall: the wall
        // is beside the hitbox for the whole arc, so a lenient Y pass could
        // grab it as ground. The player must come straight back down to the
        // floor, never onto the wall.
        let (world, registry, cam) = wall_setup();
        // Flush against the wall face at z=-1.0 (hitbox half-width 0.3).
        let mut p = Player::new(Vec3::new(0.5, 64.0, -0.7));
        let idle = PlayerIntent::default();
        for _ in 0..5 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
        }
        assert!(p.on_ground, "precondition: grounded beside the wall");
        // Keep LEANING on the wall for the whole arc — that re-acceleration
        // from a dead stop is what puts the ~5 mm of hitbox inside the wall
        // column each tick, which is the thing the Y pass must not read as
        // ground. ONE jump though: holding jump bounces forever and the arc
        // would never settle for the final assertion.
        let lean = PlayerIntent { move_forward: 1.0, ..Default::default() };
        let jump = PlayerIntent { jump_held: true, jump_pressed: true, ..lean.clone() };
        p.tick(&jump, &cam, &world, &registry, PlayMode::Survival);
        let mut highest = p.pos.y;
        for tick in 0..40 {
            p.tick(&lean, &cam, &world, &registry, PlayMode::Survival);
            highest = highest.max(p.pos.y);
            assert!(
                !hitbox_in_solid(&p, &world, &registry),
                "tick={tick}: hitbox inside a solid block at {:?}",
                p.pos
            );
            assert!(
                p.pos.z >= -0.85,
                "tick={tick}: pushed into the wall, pos.z={}",
                p.pos.z
            );
        }
        assert!(
            highest <= 65.4,
            "must never rise above the jump apex (wall top is 66), highest={highest}"
        );
        assert!(
            (p.pos.y - 64.0).abs() < 1e-3,
            "must land back on the floor top y=64, got {}",
            p.pos.y
        );
    }

    #[test]
    fn long_fall_lands_on_a_one_block_floor() {
        // ~200-block drop onto a 1-thick floor: must land ON it, never below.
        let (world, registry) = thin_floor_world();
        let cam = Camera::new(Vec3::new(0.5, 264.0, 0.5), 1.0);
        let mut p = Player::new(Vec3::new(0.5, 264.0, 0.5));
        let idle = PlayerIntent::default();
        let mut lowest = p.pos.y;
        for _ in 0..600 {
            p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
            lowest = lowest.min(p.pos.y);
        }
        assert!(p.on_ground, "should have landed, y={}", p.pos.y);
        assert!(
            (p.pos.y - 64.0).abs() < 1e-3,
            "should rest on the floor top y=64, got {}",
            p.pos.y
        );
        assert!(
            lowest >= 64.0 - 1e-3,
            "must never dip below the floor top, lowest={lowest}"
        );
    }

    #[test]
    fn a_fast_fall_is_stopped_by_substepping_not_the_speed_cap() {
        // Drive the integrator directly with a fall velocity far above
        // MAX_FALL_SPEED (which `tick_survival` would otherwise clamp), to
        // prove it is the SUB-STEPPING, not the cap, that keeps a fast fall
        // out of the floor. Un-substepped this is 65.5 − 3.0 = 62.5, whose
        // foot cell (62) is air — straight through the 1-block floor at y=63.
        let (world, registry) = thin_floor_world();
        let mut p = Player::new(Vec3::new(0.5, 65.5, 0.5));
        p.velocity = Vec3::new(0.0, -3.0, 0.0);
        assert!(
            p.velocity.y.abs() > MAX_FALL_SPEED,
            "precondition: the test velocity must exceed the feel cap"
        );

        p.integrate_substepped(&world, &registry);

        assert!(p.on_ground, "should have landed, y={}", p.pos.y);
        assert!(
            (p.pos.y - 64.0).abs() < 1e-3,
            "should rest on the floor top y=64, got {}",
            p.pos.y
        );
        assert_eq!(p.velocity.y, 0.0, "landing must zero the fall velocity");
    }

    #[test]
    fn substep_count_matches_speed() {
        assert_eq!(substep_count(0.0), 1, "standing still takes one pass");
        assert_eq!(substep_count(0.3), 1);
        assert_eq!(substep_count(0.4), 1, "exactly MAX_STEP still fits in one");
        assert_eq!(substep_count(0.41), 2);
        assert_eq!(substep_count(1.089), 3, "creative sprint flight");
        // Degenerate inputs must not produce 0 sub-steps (no move at all) or
        // an unbounded loop.
        assert_eq!(substep_count(f32::NAN), 1);
        assert_eq!(substep_count(f32::INFINITY), MAX_SUBSTEPS);
        assert_eq!(substep_count(1.0e9), MAX_SUBSTEPS);
    }

    #[test]
    fn survival_force_clears_flight() {
        // Survival must force-clear flying even if it was pre-set.
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 70.0, 0.0));
        p.flying = true;
        p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Survival);
        assert!(!p.flying, "survival must force-clear flight");
    }

    #[test]
    fn adventure_force_clears_flight() {
        // Adventure (grounded mode) must also force-clear flying.
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 70.0, 0.0));
        p.flying = true;
        p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Adventure);
        assert!(!p.flying, "adventure must force-clear flight");
    }

    #[test]
    fn spectator_always_flies() {
        // Spectator must have flying=true even if it started false.
        let (world, registry, cam) = wall_setup();
        let mut p = Player::new(Vec3::new(0.5, 70.0, 0.0));
        p.flying = false;
        p.tick(&PlayerIntent::default(), &cam, &world, &registry, PlayMode::Spectator);
        assert!(p.flying, "spectator must always fly");
    }

    // ── Playtest 2026-12-01: walls in narrow shafts ─────────────────────────

    /// A level camera: forward is -Z, right is +X.
    fn level_cam() -> Camera {
        let mut c = Camera::new(Vec3::new(0.0, 64.0, 0.0), 1.0);
        c.yaw = 0.0;
        c
    }

    /// Walk input whose world direction is `(dx, dz)` under [`level_cam`].
    fn walk_toward(dx: f32, dz: f32) -> PlayerIntent {
        PlayerIntent { move_right: dx, move_forward: -dz, ..Default::default() }
    }

    /// A 1-wide, 3-high shaft on a floor at y=63, running along X (`along_x`)
    /// or along Z through cross-axis cell 0, from -8 to 24.
    fn shaft_setup(along_x: bool) -> (World, BlockRegistry) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for a in -8..=24 {
            for c in -2..=2 {
                let (x, z) = if along_x { (a, c) } else { (c, a) };
                world.set_block(x, 63, z, block::STONE);
                if c != 0 {
                    for y in 64..=66 {
                        world.set_block(x, y, z, block::STONE);
                    }
                }
            }
        }
        (world, registry)
    }

    /// Playtest 12-01 (P2): a ladder placed on one wall of a 1 x 1 vertical
    /// shaft is climbed by holding jump while walking into that wall, and the
    /// body is never put inside a wall on the way (the P1 collision rules).
    /// A pin: climbing is by the cell, which the wall facing does not change.
    #[test]
    fn a_ladder_on_a_shaft_wall_climbs_with_the_body_never_in_a_wall() {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        let north = Vec3::new(0.0, 0.0, -1.0);
        let meta = crate::placement_meta::placement_meta(block::LADDER, [1, 0, 0], north).expect("stamps");
        for x in -2..=2 {
            for z in -2..=2 {
                world.set_block(x, 63, z, block::STONE);
                if (x, z) != (0, 0) {
                    for y in 64..=80 {
                        world.set_block(x, y, z, block::STONE);
                    }
                }
            }
        }
        for y in 64..=79 {
            world.set_block(0, y, 0, block::LADDER);
            world.set_meta((0, y, 0), meta);
        }
        let cam = level_cam();
        let input = PlayerIntent { jump_held: true, ..walk_toward(-1.0, 0.0) };
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
        for tick in 0..120 {
            p.tick(&input, &cam, &world, &registry, PlayMode::Survival);
            assert!(!hitbox_in_solid(&p, &world, &registry), "tick {tick}: inside a wall at {:?}", p.pos);
        }
        assert!(p.pos.y >= 72.0, "climbed only to {}", p.pos.y);
    }

    #[test]
    fn walking_along_a_shaft_wall_while_leaning_on_it_slides_and_never_snaps_back() {
        // Playtest 2026-12-01: in a 1-wide shaft, a walk a few degrees off the
        // shaft's axis leans on a side wall. The X pass read the side wall the
        // body had just leaned into (before the Z pass took it back out) as a
        // wall ahead, and snapped the body back by up to 0.9 of a block. Both
        // shaft directions, both ways along each, leaning on either wall.
        let cam = level_cam();
        for along_x in [true, false] {
            for sign in [1.0_f32, -1.0] {
                for lean in [1.0_f32, -1.0] {
                    let (world, registry) = shaft_setup(along_x);
                    let start = if along_x { Vec3::new(8.5, 64.0, 0.5) } else { Vec3::new(0.5, 64.0, 8.5) };
                    let input = if along_x { walk_toward(sign, 0.18 * lean) } else { walk_toward(0.18 * lean, sign) };
                    let along = |p: &Player| sign * if along_x { p.pos.x } else { p.pos.z };
                    let mut p = Player::new(start);
                    let first = along(&p);
                    let mut last = first;
                    for tick in 0..40 {
                        p.tick(&input, &cam, &world, &registry, PlayMode::Survival);
                        let now = along(&p);
                        let case = format!("along_x {along_x} sign {sign} lean {lean} tick {tick}");
                        assert!(now >= last - 1e-4, "{case}: snapped back from {last} to {now}, pos {:?}", p.pos);
                        assert!(!hitbox_in_solid(&p, &world, &registry), "{case}: inside a wall at {:?}", p.pos);
                        last = now;
                    }
                    assert!(last - first > 1.0, "along_x {along_x} sign {sign} lean {lean}: pinned, moved {}", last - first);
                }
            }
        }
    }

    /// A 1-wide staircase along X through z=0: the floor top is 64 up to x=0,
    /// then one higher per block to 72 at x=8, then flat; air is 3 high above
    /// each step, with walls either side and a ceiling over it.
    fn staircase_setup() -> (World, BlockRegistry) {
        let mut world = World::new();
        let registry = BlockRegistry::new();
        for x in -8..=18 {
            let f = 64 + x.clamp(0, 8);
            for z in -2..=2 {
                for y in 60..f {
                    world.set_block(x, y, z, block::STONE);
                }
                let air_top = if z == 0 { f + 3 } else { f };
                for y in air_top..f + 5 {
                    world.set_block(x, y, z, block::STONE);
                }
            }
        }
        (world, registry)
    }

    #[test]
    fn a_one_wide_staircase_never_puts_the_body_inside_a_step() {
        // Playtest 2026-12-01: up or down a 1-wide staircase, leaning on a side
        // wall and holding jump, the backward snap put the body inside the
        // step (or the ceiling) behind it.
        let cam = level_cam();
        for (start_x, sign) in [(-4.5_f32, 1.0_f32), (14.5, -1.0)] {
            for lean in [1.0_f32, -1.0] {
                let (world, registry) = staircase_setup();
                let f = 64.0 + (start_x.floor() as i32).clamp(0, 8) as f32;
                let mut p = Player::new(Vec3::new(start_x, f, 0.5));
                // Jump held going up (no step-up); not going down, where a jump
                // into the lower step's lower ceiling is a real bump.
                let input = PlayerIntent { jump_held: sign > 0.0, ..walk_toward(sign, 0.18 * lean) };
                let mut last_x = p.pos.x * sign;
                for tick in 0..120 {
                    p.tick(&input, &cam, &world, &registry, PlayMode::Survival);
                    let case = format!("sign {sign} lean {lean} tick {tick}");
                    assert!(!hitbox_in_solid(&p, &world, &registry), "{case}: inside a step at {:?}", p.pos);
                    assert!(p.pos.x * sign >= last_x - 1e-4, "{case}: snapped back from {last_x} to {:?}", p.pos);
                    last_x = p.pos.x * sign;
                }
                // And the stairs are really climbed (up, +x) and gone down (-x).
                let climbed = (p.pos.y - f) * sign;
                assert!(climbed >= 2.0, "sign {sign} lean {lean}: went {climbed} blocks along the stairs, at {:?}", p.pos);
            }
        }
    }

    #[test]
    fn a_diagonal_knockback_into_a_shaft_wall_never_snaps_the_body_back() {
        // Knockback is velocity (0.4 across, 0.3 up). Diagonal, into a side
        // wall of a 1-wide shaft, it is the walking fault on a larger scale.
        let cam = level_cam();
        for along_x in [true, false] {
            for sign in [1.0_f32, -1.0] {
                for lean in [1.0_f32, -1.0] {
                    let (world, registry) = shaft_setup(along_x);
                    let start = if along_x { Vec3::new(8.5, 64.0, 0.5) } else { Vec3::new(0.5, 64.0, 8.5) };
                    let mut p = Player::new(start);
                    let idle = PlayerIntent::default();
                    p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
                    let (a, c) = (0.4 * 0.8 * sign, 0.4 * 0.6 * lean);
                    p.velocity = if along_x { Vec3::new(a, 0.3, c) } else { Vec3::new(c, 0.3, a) };
                    let along = |p: &Player| sign * if along_x { p.pos.x } else { p.pos.z };
                    let first = along(&p);
                    let mut last = first;
                    for tick in 0..30 {
                        p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
                        let now = along(&p);
                        let case = format!("along_x {along_x} sign {sign} lean {lean} tick {tick}");
                        assert!(now >= last - 1e-4, "{case}: snapped back from {last} to {now}");
                        assert!(!hitbox_in_solid(&p, &world, &registry), "{case}: inside a wall at {:?}", p.pos);
                        last = now;
                    }
                    assert!(last - first > 0.5, "along_x {along_x} sign {sign} lean {lean}: the knockback carried {}", last - first);
                }
            }
        }
    }

    #[test]
    fn holding_jump_against_a_shaft_wall_never_climbs_it() {
        // Playtest 2026-12-01: a body that ended up a little inside a wall
        // column climbed it, one block per jump: the Y pass's "already stuck"
        // rescue read the wall beside it as ground. Only a buried body is
        // lifted; one with a shallow way out sideways is not.
        let cam = level_cam();
        for along_x in [true, false] {
            let (world, registry) = shaft_setup(along_x);
            // The side wall's face is at cross = 0.0; start 0.1 inside it.
            let start = if along_x { Vec3::new(8.5, 64.0, 0.2) } else { Vec3::new(0.2, 64.0, 8.5) };
            let mut p = Player::new(start);
            assert!(hitbox_in_solid(&p, &world, &registry), "precondition: 0.1 inside the wall");
            let jump = PlayerIntent { jump_held: true, jump_pressed: true, ..Default::default() };
            let mut highest = p.pos.y;
            for _ in 0..60 {
                p.tick(&jump, &cam, &world, &registry, PlayMode::Survival);
                highest = highest.max(p.pos.y);
            }
            assert!(highest <= 65.4, "along_x {along_x}: climbed the wall to {highest} (a jump tops out at 65.32), at {:?}", p.pos);
        }
    }
    #[test]
    fn a_body_standing_a_little_inside_a_shaft_wall_steps_out_and_walks_on() {
        // A body already a little inside a wall (a 0.3.2 save, a door closing
        // on it, a correction) must not be held there by the passes' "never
        // behind the sub-move's start" rule: it steps out sideways and walks
        // along the shaft, leaning on either wall or on none.
        let cam = level_cam();
        for along_x in [true, false] {
            for lean in [0.0_f32, 0.18, -0.18] {
                let (world, registry) = shaft_setup(along_x);
                let start = if along_x { Vec3::new(8.5, 64.0, 0.2) } else { Vec3::new(0.2, 64.0, 8.5) };
                let mut p = Player::new(start);
                assert!(hitbox_in_solid(&p, &world, &registry), "precondition: 0.1 inside the wall");
                let idle = PlayerIntent::default();
                for _ in 0..3 {
                    p.tick(&idle, &cam, &world, &registry, PlayMode::Survival);
                }
                let input = if along_x { walk_toward(1.0, lean) } else { walk_toward(lean, 1.0) };
                let along = |p: &Player| if along_x { p.pos.x } else { p.pos.z };
                let first = along(&p);
                for _ in 0..40 {
                    p.tick(&input, &cam, &world, &registry, PlayMode::Survival);
                }
                let case = format!("along_x {along_x} lean {lean}");
                assert!(along(&p) - first > 1.0, "{case}: pinned, moved {} to {:?}", along(&p) - first, p.pos);
                assert!(!hitbox_in_solid(&p, &world, &registry), "{case}: still inside the wall at {:?}", p.pos);
                assert!((p.pos.y - 64.0).abs() < 1e-3, "{case}: not on the floor, at {:?}", p.pos);
            }
        }
    }
}
