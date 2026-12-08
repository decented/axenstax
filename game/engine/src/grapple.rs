//! Tier 3 S8g — the Grappling Hook's rules (plan `s8g-plan-draft2.md` §2, §3, §6; Spec 05 §1.10).
//!
//! The hook is held in the OFF-hand. G fires it along the look: the first solid block within
//! [`RANGE`] takes the hook, and a rope runs from the hand to the middle of the struck face. The
//! rope is a length constraint (a rope, not a rod) inside the one movement step every copy runs
//! ([`crate::physics::Player::tick`]): Space reels in, Shift reels out, G lets go. A taut catch
//! saves you from the fall (owner call 3); a slack rope does not.
//!
//! Everything here is pure: the step calls these functions in the order of plan §3 and the
//! caller authorises the edges (§6). Each number is one constant, tuned after play.
//!
//! S8g-1 was local only. S8g-2 takes it online: a joined seat fires and lets go by its movement
//! input's two edges, the server authorises them from its own copy and echoes the body
//! (`rope_wire`, `prediction`), and every seat's rope is drawn for the others.

use glam::{IVec3, Vec3};

use crate::block::BlockRegistry;
use crate::world::World;

/// The hook's reach, eye to hit (blocks). A hit at exactly this distance holds; beyond it misses.
pub const RANGE: f32 = 24.0;
/// The shortest rope (blocks). A closer hit clamps up to it and starts slack.
pub const MIN_LEN: f32 = 1.0;
/// The longest rope (blocks): 24 (the ray) + 0.71 (hit point to face centre) + 0.42 (eye to hand)
/// < 26, so every legal hit gives a legal length. Reel-out stops here.
pub const MAX_LEN: f32 = 26.0;
/// Where the rope leaves the body, above the feet (blocks).
pub const HAND: Vec3 = Vec3::new(0.0, 1.2, 0.0);
/// Reel-in per step while Space is held alone in the air (0.15 b/step = 3 b/s).
pub const REEL_IN: f32 = 0.15;
/// Reel-out per step while Shift is held alone in the air (0.2 b/step = 4 b/s).
pub const REEL_OUT: f32 = 0.2;
/// The most a stretched rope pulls the body back in one step (blocks per step).
pub const PULL_MAX: f32 = 0.25;
/// The fastest an attached, airborne body moves (blocks per step; 18 b/s).
pub const ROPE_CAP: f32 = 0.9;
/// How far past its length the hand may be pushed before the rope breaks (blocks). Exactly this holds.
pub const CUT_SLACK: f32 = 2.0;
/// Ticks the drawn hook takes to fly out (presentation only: the rope exists on the firing step).
pub const FLIGHT_TICKS: u32 = 4;

/// The six faces a hook can take, as unit normals; a rope stores the index.
pub const FACE_NORMALS: [IVec3; 6] = [
    IVec3::new(1, 0, 0),
    IVec3::new(-1, 0, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(0, -1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(0, 0, -1),
];

/// The index of the downward face in [`FACE_NORMALS`] (a blimp's keel takes the hook there).
pub const FACE_DOWN: u8 = 3;

/// The face index of a unit normal, `None` for the zero normal (a ray that starts inside a block).
pub fn face_of(normal: [i32; 3]) -> Option<u8> {
    FACE_NORMALS.iter().position(|n| n.to_array() == normal).map(|i| i as u8)
}

/// A rope out: the struck cell, its face, the rope's length and whether it pulled this step. The
/// anchor is never stored: [`Rope::anchor`] derives it from the integers, so every copy gets the
/// same point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rope {
    pub cell: IVec3,
    pub face: u8,
    pub length: f32,
    pub taut: bool,
}

impl Rope {
    /// The middle of the struck face: `cell + 0.5 + 0.5 * normal`.
    pub fn anchor(&self) -> Vec3 {
        let n = FACE_NORMALS[usize::from(self.face % 6)].as_vec3();
        self.cell.as_vec3() + Vec3::splat(0.5) + n * 0.5
    }
}

/// Does the world hold the chunk column of `(x, z)` LIVE? An unloaded cell reads as air, which is
/// no evidence, so it stops the ray as a miss and lets an anchor go. A column streamed out into
/// the evicted store is not live either, though its blocks still read through for the sims
/// (Codex S8g-1 diff review, major 5: an anchor in it was held on an invisible block).
pub fn column_loaded(world: &World, x: i32, z: i32) -> bool {
    let (cx, cz) = (x.div_euclid(crate::chunk::CHUNK_SIZE as i32), z.div_euclid(crate::chunk::CHUNK_SIZE as i32));
    world.column_holds_blocks(cx, cz) && !world.is_column_evicted(cx, cz)
}

/// The wire cell domain (S8g-2 plan §8.4): each horizontal coordinate within `MAX_COORD + 1` of
/// the origin (a body is held within `MAX_COORD`, `GameServer::hold_bodies_in_range`, and a cell
/// it touches is at most one past that), and `y` in the world's chunk range. Every rope a server
/// holds, and so every rope on the wire, has its cell here.
pub fn cell_in_domain(cell: IVec3) -> bool {
    let limit = crate::commands::builtins::tp::MAX_COORD as i32 + 1;
    let top = (crate::world::MAX_CHUNK_Y + 1) * crate::chunk::CHUNK_SIZE as i32;
    (-limit..=limit).contains(&cell.x) && (-limit..=limit).contains(&cell.z) && (0..top).contains(&cell.y)
}

/// Fire the hook from the eye along `look` (plan §2). The ray passes air, water, smoke, torches,
/// flowers, crops, rails and every other non-solid block, and stops at the first cell whose block
/// id is solid (metadata ignored: a door hooks open or shut). Entities are never tested. A cell in
/// an unloaded column stops it as a miss, and so does a ray that starts inside a solid block (no
/// face). The rope's length is the hand-to-anchor distance, clamped to [`MIN_LEN`]..=[`MAX_LEN`].
///
/// Tier 3 S8b P3 — the ray also meets every blimp hull in [`World::sky_hulls`], and the nearer of
/// block stop and hull wins. A hull takes the hook on its keel's underside:
/// `Rope { cell: keel, face: DOWN, .. }`.
pub fn fire(eye: Vec3, look: Vec3, foot: Vec3, world: &World, registry: &BlockRegistry) -> Option<Rope> {
    let hit = crate::raycast::cast_ray_with(eye, look, RANGE, world, registry, |c, b, r| {
        !column_loaded(world, c[0], c[2]) || r.is_solid(b)
    });
    let stop = hit.as_ref().map_or(RANGE, |h| h.distance.min(RANGE));
    let dir = look.normalize_or_zero();
    let hull = world
        .sky_hulls
        .iter()
        .filter_map(|h| h.ray_entry(eye, dir).map(|t| (t, h.keel)))
        .filter(|(t, _)| *t <= stop && false) // RED stub: hulls not cast yet
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, keel)) = hull {
        if !cell_in_domain(keel) {
            return None;
        }
        let mut rope = Rope { cell: keel, face: FACE_DOWN, length: MIN_LEN, taut: false };
        rope.length = (rope.anchor() - (foot + HAND)).length().clamp(MIN_LEN, MAX_LEN);
        return Some(rope);
    }
    let hit = hit?;
    if hit.distance > RANGE || !registry.is_solid(hit.block) || !column_loaded(world, hit.block_pos[0], hit.block_pos[2]) {
        return None;
    }
    let face = face_of(hit.face_normal)?;
    // S8g-2 (plan §8.4) — never a cell outside the wire domain.
    if !cell_in_domain(IVec3::from_array(hit.block_pos)) {
        return None;
    }
    let mut rope = Rope { cell: IVec3::from_array(hit.block_pos), face, length: MIN_LEN, taut: false };
    rope.length = (rope.anchor() - (foot + HAND)).length().clamp(MIN_LEN, MAX_LEN);
    Some(rope)
}

/// Step 2: does the anchor still hold? Its column must be loaded and its cell solid. This samples
/// the world each step (it is not an episode), so a break and a re-place in one tick keeps the rope.
// Read by the tests only since S8g-2 (the step reads `anchor_kept`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn anchor_holds(rope: &Rope, world: &World, registry: &BlockRegistry) -> bool {
    anchor_state(rope, world, registry) == AnchorState::Holds
}

/// S8g-2 (plan §6.2) — what this copy can say about an anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorState {
    /// Its column is live here and its cell solid.
    Holds,
    /// Its column is live here and its cell is not solid.
    Broken,
    /// Its column is not live here: no evidence either way. An authority lets such a rope go;
    /// a joined client holds it (`PlayerIntent::terrain_unknown_holds`) and the server judges.
    Unknown,
}

/// [`AnchorState`] of `rope` in `world`.
///
/// Tier 3 S8b P3 — a rope whose cell is a blimp's keel (in [`World::sky_hulls`]) holds; a blimp that
/// moved or went back to an Envelope leaves its keel cell air, so the rope goes as `Broken`.
pub fn anchor_state(rope: &Rope, world: &World, registry: &BlockRegistry) -> AnchorState {
    let c = rope.cell;
    if false && world.sky_hulls.iter().any(|h| h.keel == c) { // RED stub
        AnchorState::Holds
    } else if !column_loaded(world, c.x, c.z) {
        AnchorState::Unknown
    } else if registry.is_solid(world.get_block(c.x, c.y, c.z)) {
        AnchorState::Holds
    } else {
        AnchorState::Broken
    }
}

/// Does a step keep `rope` at step 2? `unknown_holds` is the joined client's switch.
pub fn anchor_kept(rope: &Rope, world: &World, registry: &BlockRegistry, unknown_holds: bool) -> bool {
    match anchor_state(rope, world, registry) {
        AnchorState::Holds => true,
        AnchorState::Broken => false,
        AnchorState::Unknown => unknown_holds,
    }
}

/// Step 3: the reel, on the air path only (the caller checks that). Space alone reels in, Shift
/// alone reels out, both or neither leave the rope as it is.
pub fn reel(length: f32, jump_held: bool, sneak: bool) -> f32 {
    match (jump_held, sneak) {
        (true, false) => (length - REEL_IN).max(MIN_LEN),
        (false, true) => (length + REEL_OUT).min(MAX_LEN),
        _ => length,
    }
}

/// What the rope did to one step's velocity ([`constrain_step`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constrained {
    /// The velocity after the rope (and, in the air, the [`ROPE_CAP`]).
    pub velocity: Vec3,
    /// The rope changed the step: it held the hand at its length, or pulled it in.
    pub taut: bool,
    /// A genuine catch: the rope took downward speed away (it held the body UP). Only this
    /// arrests a fall (owner call 3). A rope pulling the body down (an anchor below the hand, a
    /// reel into the floor) is taut but no catch (Codex S8g-1 diff review, blocker 1).
    pub held_up: bool,
}

/// Step 5: the rope on this step's velocity, after the movement path (a rope, not a rod).
///
/// - In the air the step may end the hand no further from the anchor than the rope allows:
///   `max(length, r - PULL_MAX)`, where `r` is where the hand starts. An endpoint beyond that is
///   moved back onto that sphere along its own radius (the change is along the rope only,
///   nothing sideways). So a swing never ends a step past its length and never gains energy on
///   a neutral step (Codex review, major 1: removing only the outward part at the START let a
///   tangent step lengthen the radius, which the next step's pull then paid back as energy);
///   a stretched rope pulls the hand in at most [`PULL_MAX`] a step, and not at all when the
///   body is already moving in fast enough.
/// - On the ground it is a leash across the floor only, with no pull: the horizontal step is
///   held on the circle the rope allows at the hand's height (never closer to the anchor than
///   it stands), so it never drags a sneaking player over an edge. Gravity's downward step,
///   which the floor takes away, does not count (review major 2: an overhead slack rope braked
///   a ground walk).
/// - An attached body in the air moves at most [`ROPE_CAP`] a step (scaled uniformly). The cap
///   never raises the movement path's own caps.
pub fn constrain_step(foot: Vec3, velocity: Vec3, rope: &Rope, on_ground: bool) -> Constrained {
    let anchor = rope.anchor();
    let h = foot + HAND;
    let r = (h - anchor).length();
    let mut v = velocity;
    let mut taut = false;
    if on_ground {
        // The leash never pulls in and never lets the hand further out than it stands.
        let limit = rope.length.max(r);
        let e = h + Vec3::new(v.x, 0.0, v.z) - anchor;
        let flat = glam::Vec2::new(e.x, e.z);
        if e.length() > limit && flat.length() > 1e-6 {
            let room = (limit * limit - e.y * e.y).max(0.0).sqrt();
            let held = flat * (room / flat.length());
            v.x = anchor.x + held.x - h.x;
            v.z = anchor.z + held.y - h.z;
            taut = true;
        }
    } else {
        let limit = rope.length.max(r - PULL_MAX);
        let e = h + v - anchor;
        let le = e.length();
        if le > limit && le > 1e-6 {
            v = anchor + e * (limit / le) - h;
            taut = true;
        }
    }
    let held_up = taut && v.y > velocity.y;
    if !on_ground {
        let s = v.length();
        if s > ROPE_CAP {
            v *= ROPE_CAP / s;
        }
    }
    Constrained { velocity: v, taut, held_up }
}

/// [`constrain_step`]'s velocity and taut flag (the tests' shorthand).
#[cfg(test)]
pub fn constrain(foot: Vec3, velocity: Vec3, rope: &Rope, on_ground: bool) -> (Vec3, bool) {
    let c = constrain_step(foot, velocity, rope, on_ground);
    (c.velocity, c.taut)
}

/// Step 7: how far the hand stands past the rope's length after the move (negative when slack).
pub fn stretch(foot: Vec3, rope: &Rope) -> f32 {
    (foot + HAND - rope.anchor()).length() - rope.length
}

/// Step 7: does the rope break? Only beyond [`CUT_SLACK`]; exactly that holds.
pub fn breaks(stretch: f32) -> bool {
    stretch > CUT_SLACK
}

/// S8g-2 (fix round, B1) — may a fire authored for body epoch `authored` run on a body now at
/// `current`? Only the same body: a shot authored before a death, respawn, seat, dismount or
/// night in bed (each moves the epoch on, `ServerPlayer::fence_body`) can arrive after it as a
/// fresh input; it never attaches. A client that names a later epoch than the server's has no
/// such body either. A lie gains nothing: the same client could simply fire again.
pub fn shot_for_body(authored: u32, current: u32) -> bool {
    authored == current
}

/// Is `item` a grappling hook?
pub fn is_hook(item: Option<&crate::item::Item>) -> bool {
    matches!(item, Some(crate::item::Item::Tool(t)) if t.tool_type == crate::crafting::ToolType::GrapplingHook)
}

/// A latched press, typed by what it meant when it was pressed: a fire (no rope out) or a
/// let-go (a rope out). A let-go whose rope something else took first (a night in bed, a
/// death, a seat) does nothing; it never comes back as a fire (Codex S8g-1 diff review, major 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Fire,
    Release,
}

/// What a grapple press (G, the touch button, D-pad up) does in the frame path (plan §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressAnswer {
    /// Kept for the next step, which fires or lets go.
    Latch(Edge),
    /// The hook is only in the main hand: it says where it goes.
    OffHandHint,
    /// Nothing to do (no hook, or not a gameplay press).
    Ignore,
}

/// The toast a press with the hook only in the main hand shows.
pub const OFF_HAND_HINT: &str = "Hold it in your off-hand (F)";

/// Decide a press. `gameplay` is false while a screen, chat, the pause, the Workshop or the
/// Director owns the seat: such a press is never latched. A release needs no hook check here:
/// the step lets go of a rope whatever the hands hold.
pub fn press_answer(gameplay: bool, rope_out: bool, off_hook: bool, main_hook: bool) -> PressAnswer {
    if !gameplay {
        PressAnswer::Ignore
    } else if rope_out {
        PressAnswer::Latch(Edge::Release)
    } else if off_hook {
        PressAnswer::Latch(Edge::Fire)
    } else if main_hook {
        PressAnswer::OffHandHint
    } else {
        PressAnswer::Ignore
    }
}

/// What a local seat's body may do at a step (plan §6, "Local authorisation, at the step").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeatGate {
    pub off_hook: bool,
    pub seated: bool,
    pub dead: bool,
    pub spectator: bool,
}

impl SeatGate {
    /// May this seat hold a rope at all? A rope out on a seat that may not is let go.
    pub fn may_hold(self) -> bool {
        self.off_hook && !self.seated && !self.dead && !self.spectator
    }
}

/// Resolve a seat's latched edge at the step it is consumed: `(fire, release)`. A let-go edge
/// lets go of a rope out, and does nothing when the rope is already gone; a fire edge fires
/// when no rope is out and the seat may. A rope out on a seat that may no longer hold one (the
/// hook left the off-hand, a seat, death, Spectator, a join) is let go whether or not an edge
/// waits. The caller drops the edge first when the seat is not in play at the step.
pub fn resolve_edge(latched: Option<Edge>, rope_out: bool, gate: SeatGate) -> (bool, bool) {
    if rope_out {
        (false, latched == Some(Edge::Release) || !gate.may_hold())
    } else {
        (latched == Some(Edge::Fire) && gate.may_hold(), false)
    }
}

#[cfg(test)]
#[path = "grapple_tests.rs"]
mod tests;
