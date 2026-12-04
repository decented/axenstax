//! Tier 3 S8g-1 — the grappling hook's rules, pure and through the real step
//! (`Player::tick`). Names follow plan `s8g-plan-draft2.md` §14.

use super::*;
use crate::block::{self, BlockRegistry};
use crate::camera::Camera;
use crate::physics::Player;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;
use crate::world::World;
use glam::{IVec3, Vec3};

/// A stone floor at y=63 over x -40..=56, z -8..=8 (columns -3..=3 by -1..=0 all loaded).
fn floored() -> (World, BlockRegistry) {
    let mut world = World::new();
    for x in -40..=56 {
        for z in -8..=8 {
            world.set_block(x, 63, z, block::STONE);
        }
    }
    (world, BlockRegistry::new())
}

fn cam(yaw: f32, pitch: f32) -> Camera {
    let mut c = Camera::new(Vec3::ZERO, 1.0);
    c.yaw = yaw;
    c.pitch = pitch;
    c
}

/// A camera looking along `dir` (`camera::forward_from` inverted).
fn cam_along(dir: Vec3) -> Camera {
    let d = dir.normalize();
    cam((-d.x).atan2(-d.z), d.y.asin())
}

fn step(p: &mut Player, i: &PlayerIntent, c: &Camera, w: &World, r: &BlockRegistry) {
    p.tick(i, c, w, r, PlayMode::Survival);
}

fn idle() -> PlayerIntent {
    PlayerIntent::default()
}

fn fire_in() -> PlayerIntent {
    PlayerIntent { grapple_fire: true, ..Default::default() }
}

/// A rope to the bottom face of `cell`, its length the current hand distance (`slack` added).
fn rope_down(p: &Player, cell: IVec3, slack: f32) -> Rope {
    let mut r = Rope { cell, face: 3, length: 0.0, taut: false };
    r.length = (p.pos + HAND - r.anchor()).length() + slack;
    r
}

/// A body hanging still, taut, 8 blocks under the bottom face of (0, 90, 0).
fn hanging() -> (World, BlockRegistry, Player) {
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    let mut p = Player::new(Vec3::new(0.5, 90.0 - 8.0 - HAND.y, 0.5));
    p.rope = Some(rope_down(&p, IVec3::new(0, 90, 0), 0.0));
    for _ in 0..3 {
        step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    }
    (w, r, p)
}

// ── Firing (plan §2) ────────────────────────────────────────────────────────

#[test]
fn fire_hooks_exact_cell_face_length() {
    let (mut w, r) = floored();
    let east = Vec3::X;
    // A hit at exactly 24.0 from the eye holds: eye x = 0.0, cell x = 24's west face.
    w.set_block(24, 70, 0, block::STONE);
    let eye = Vec3::new(0.0, 70.5, 0.5);
    let foot = eye - Vec3::new(0.0, 1.62, 0.0);
    let rope = fire(eye, east, foot, &w, &r).expect("24.0 holds");
    assert_eq!((rope.cell, rope.face, rope.taut), (IVec3::new(24, 70, 0), 1, false));
    assert_eq!(rope.anchor(), Vec3::new(24.0, 70.5, 0.5));
    assert_eq!(rope.length, (rope.anchor() - (foot + HAND)).length());
    // 24.01 misses.
    let eye_far = Vec3::new(-0.01, 70.5, 0.5);
    assert_eq!(fire(eye_far, east, eye_far - Vec3::Y * 1.62, &w, &r), None, "24.01 misses");
    // The nearer of two solids takes the hook; the farther alone too.
    w.set_block(10, 70, 0, block::OAK_LOG);
    assert_eq!(fire(eye, east, foot, &w, &r).map(|r| r.cell), Some(IVec3::new(10, 70, 0)));
    w.set_block(10, 70, 0, block::AIR);
    w.set_block(24, 70, 0, block::AIR);
    w.set_block(20, 70, 0, block::STONE);
    assert_eq!(fire(eye, east, foot, &w, &r).map(|r| r.cell), Some(IVec3::new(20, 70, 0)));
    // Looking down at the floor: the top face.
    let down = fire(Vec3::new(0.5, 66.0, 0.5), -Vec3::Y, Vec3::new(0.5, 64.38, 0.5), &w, &r).unwrap();
    assert_eq!((down.cell, down.face), (IVec3::new(0, 63, 0), 2));
    assert_eq!(down.anchor(), Vec3::new(0.5, 64.0, 0.5));
}

#[test]
fn fire_passes_each_nonsolid_separately() {
    for b in [block::WATER, block::TORCH, block::CORNFLOWER, block::WHEAT_STAGE_3, crate::rail::TRACK, block::CAMPFIRE_SMOKE, block::TALL_GRASS] {
        let (mut w, r) = floored();
        assert!(!r.is_solid(b), "{b} is not solid");
        w.set_block(5, 70, 0, b);
        w.set_block(10, 70, 0, block::STONE);
        let eye = Vec3::new(0.5, 70.5, 0.5);
        let rope = fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r);
        assert_eq!(rope.map(|r| r.cell), Some(IVec3::new(10, 70, 0)), "the hook passes block {b} to the stone");
    }
    // A solid that is see-through still takes it (glass, leaves), and a door open or shut.
    for b in [block::GLASS, block::OAK_LEAVES, block::OAK_DOOR] {
        let (mut w, r) = floored();
        w.set_block(5, 70, 0, b);
        w.set_block(10, 70, 0, block::STONE);
        let eye = Vec3::new(0.5, 70.5, 0.5);
        assert_eq!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r).map(|r| r.cell), Some(IVec3::new(5, 70, 0)), "block {b}");
    }
}

#[test]
fn fire_ignores_live_entity_in_front() {
    // The ray reads blocks only: `fire` takes no entity world, so a mob standing between
    // the eye and the stone cannot take the hook. A mob in an ECS beside the world changes
    // nothing.
    let (mut w, r) = floored();
    w.set_block(10, 70, 0, block::STONE);
    let mut ecs = hecs::World::new();
    ecs.spawn((crate::entity::Position(Vec3::new(5.5, 70.0, 0.5)),));
    let eye = Vec3::new(0.5, 70.5, 0.5);
    assert_eq!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r).map(|r| r.cell), Some(IVec3::new(10, 70, 0)));
}

#[test]
fn fire_misses_from_inside_solid() {
    let (mut w, r) = floored();
    w.set_block(0, 70, 0, block::STONE);
    w.set_block(5, 70, 0, block::STONE);
    let eye = Vec3::new(0.5, 70.5, 0.5);
    assert_eq!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r), None, "no face: a miss");
}

#[test]
fn fire_misses_at_unloaded_column() {
    // Column x 16..31 holds nothing (unloaded); stone stands beyond it, within range.
    let mut w = World::new();
    let r = BlockRegistry::new();
    for z in -2..=2 {
        for x in 0..=15 {
            w.set_block(x, 63, z, block::STONE);
        }
        for x in 32..=40 {
            w.set_block(x, 63, z, block::STONE);
        }
    }
    w.set_block(35, 70, 0, block::STONE);
    assert!(!column_loaded(&w, 20, 0) && column_loaded(&w, 35, 0));
    let eye = Vec3::new(15.5, 70.5, 0.5);
    assert_eq!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r), None, "an unloaded column stops the ray as a miss");
    // Control: once the column is there, the same shot hooks the stone.
    w.set_block(20, 63, 0, block::STONE);
    assert_eq!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r).map(|r| r.cell), Some(IVec3::new(35, 70, 0)));
}

#[test]
fn initial_length_bounds_1_and_26_including_straight_up_24() {
    let (mut w, r) = floored();
    // Straight up, the bottom face exactly 24 above the eye.
    w.set_block(0, 94, 0, block::STONE);
    let eye = Vec3::new(0.5, 70.0, 0.5);
    let foot = eye - Vec3::Y * 1.62;
    let up = fire(eye, Vec3::Y, foot, &w, &r).expect("straight up 24 holds");
    assert_eq!((up.cell, up.face), (IVec3::new(0, 94, 0), 3));
    assert!((up.length - 24.42).abs() < 1e-4, "{}", up.length);
    assert!(up.length <= MAX_LEN);
    // A hit right beside the hand clamps up to MIN_LEN and starts slack.
    w.set_block(1, 70, 0, block::STONE);
    let near = fire(Vec3::new(0.5, 70.5, 0.5), Vec3::X, Vec3::new(0.5, 68.88, 0.5), &w, &r).unwrap();
    assert!((near.anchor() - Vec3::new(0.5, 68.88, 0.5) - HAND).length() < MIN_LEN);
    assert_eq!(near.length, MIN_LEN);
    // The bound: every legal hit gives a legal length.
    assert!(RANGE + 0.5_f32.sqrt() + (1.62 - HAND.y) < MAX_LEN);
}

// ── Gates (plan §6, local) ─────────────────────────────────────────────────

#[test]
fn edge_not_latched_in_modal_chat_workshop() {
    // A press while a screen, chat, the pause, the Workshop or the Director owns the seat is
    // not a gameplay press, with a hook or a rope or not.
    for (joined, rope, off, main) in [(false, false, true, false), (false, true, true, false), (true, false, true, false), (false, false, false, true)] {
        assert_eq!(press_answer(false, joined, rope, off, main), PressAnswer::Ignore);
    }
    assert_eq!(press_answer(true, false, false, true, false), PressAnswer::Latch(Edge::Fire), "control: in play it latches a fire");
    assert_eq!(press_answer(true, false, true, true, false), PressAnswer::Latch(Edge::Release), "with a rope out it latches a let-go");
}

#[test]
fn joined_client_refuses_fire_with_message() {
    for (rope, off, main) in [(false, true, false), (true, true, false), (false, true, true), (false, false, true)] {
        assert_eq!(press_answer(true, true, rope, off, main), PressAnswer::RefuseJoined);
    }
    assert!(JOINED_TOAST.contains("own worlds"));
    // And a joined seat may hold no rope: the step lets go of one and fires none.
    let gate = SeatGate { off_hook: true, joined: true, ..Default::default() };
    assert_eq!(resolve_edge(Some(Edge::Fire), false, gate), (false, false));
    assert_eq!(resolve_edge(None, true, gate), (false, true));
}

#[test]
fn main_hand_hook_never_fires_and_hits_as_bare_hand() {
    // Only in the main hand: the press says where it goes and nothing is latched.
    assert_eq!(press_answer(true, false, false, false, true), PressAnswer::OffHandHint);
    assert!(OFF_HAND_HINT.contains("off-hand"));
    // Even a latched edge never fires without the hook in the off-hand.
    assert_eq!(resolve_edge(Some(Edge::Fire), false, SeatGate::default()), (false, false));
    // No hook at all: nothing.
    assert_eq!(press_answer(true, false, false, false, false), PressAnswer::Ignore);
    // (Its bare-hand digging and hitting: `crafting::tests::never_wears_from_melee_mining_firing`.)
}

#[test]
fn fire_refused_seated_dead_spectator() {
    let ok = SeatGate { off_hook: true, ..Default::default() };
    assert_eq!(resolve_edge(Some(Edge::Fire), false, ok), (true, false), "positive control fires");
    assert_eq!(resolve_edge(Some(Edge::Release), true, ok), (false, true), "with a rope out the edge lets go");
    assert_eq!(resolve_edge(None, true, ok), (false, false), "no edge, rope kept");
    for (name, gate) in [
        ("seated", SeatGate { seated: true, ..ok }),
        ("dead", SeatGate { dead: true, ..ok }),
        ("spectator", SeatGate { spectator: true, ..ok }),
        ("no hook in the off-hand", SeatGate { off_hook: false, ..ok }),
    ] {
        assert_eq!(resolve_edge(Some(Edge::Fire), false, gate), (false, false), "{name}: no fire");
        assert_eq!(resolve_edge(None, true, gate), (false, true), "{name}: a rope out is let go");
    }
    // Spectator in the step itself: noclip holds no rope, and fires none.
    let (w, r, mut p) = hanging();
    p.tick(&fire_in(), &cam(0.0, 1.5), &w, &r, PlayMode::Spectator);
    assert_eq!(p.rope, None);
}

// ── The constraint (plan §3 step 5) ────────────────────────────────────────

#[test]
fn slack_rope_moves_as_untethered_control() {
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    // Walking on the ground under a long slack rope, then falling under one: bit for bit
    // the untethered body.
    for (start, input) in [
        (Vec3::new(0.5, 64.0, 0.5), PlayerIntent { move_forward: 1.0, ..Default::default() }),
        (Vec3::new(0.5, 80.0, 0.5), idle()),
    ] {
        let mut tied = Player::new(start);
        let mut free = Player::new(start);
        tied.rope = Some(Rope { cell: IVec3::new(0, 90, 0), face: 3, length: MAX_LEN, taut: false });
        let c = cam(-std::f32::consts::FRAC_PI_2, 0.0);
        for i in 0..12 {
            step(&mut tied, &input, &c, &w, &r);
            step(&mut free, &input, &c, &w, &r);
            assert_eq!(tied.pos, free.pos, "step {i}");
            assert_eq!(tied.velocity, free.velocity, "step {i}");
            assert_eq!(tied.fall_distance, free.fall_distance, "step {i}");
            assert!(!tied.rope.unwrap().taut);
        }
    }
}

/// The air rule (Codex S8g-1 diff review, major 1, replacing "remove the outward part at the
/// start"): the step's endpoint is held on the rope's sphere, moved back along its own radius
/// (nothing sideways); inward motion is untouched; a tangent step never lengthens the rope.
#[test]
fn taut_holds_the_endpoint_on_the_rope_along_its_radius() {
    // 8.001, a hair over the 8-block hand distance, so no pull adds to what is checked.
    let rope = Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 8.001, taut: false };
    let anchor = rope.anchor();
    let foot = anchor - Vec3::new(0.0, 8.0, 0.0) - HAND;
    let h = foot + HAND;
    for v0 in [Vec3::new(0.3, -0.1, 0.2), Vec3::new(0.4, 0.0, 0.0), Vec3::new(-0.2, -0.3, 0.1)] {
        let (v, taut) = constrain(foot, v0, &rope, false);
        let e0 = h + v0 - anchor;
        let e = h + v - anchor;
        assert!(taut, "{v0}: past the length, so taut");
        assert!((e.length() - rope.length).abs() < 1e-5, "{v0}: the hand ends on the rope ({} vs {})", e.length(), rope.length);
        assert!(e.normalize().cross(e0.normalize()).length() < 1e-5, "{v0}: moved back along its own radius only");
    }
    // Inward motion is untouched.
    let (v, taut) = constrain(foot, Vec3::new(0.3, 0.1, 0.2), &rope, false);
    assert_eq!(v, Vec3::new(0.3, 0.1, 0.2));
    assert!(!taut);
    // Oblique start, inward step: untouched.
    let oblique = anchor + Vec3::new(3.0, -4.0, 0.0) * (8.0 / 5.0) - HAND;
    let (v, taut) = constrain(oblique, Vec3::new(-0.2, 0.3, 0.1), &rope, false);
    assert_eq!(v, Vec3::new(-0.2, 0.3, 0.1));
    assert!(!taut);
}

#[test]
fn neutral_swing_swings_and_decays() {
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    let anchor = Vec3::new(0.5, 90.0, 0.5);
    let len = 8.0;
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let mut p = Player::new(anchor + Vec3::new(s * len, -s * len, 0.0) - HAND);
    p.rope = Some(Rope { cell: IVec3::new(0, 90, 0), face: 3, length: len, taut: false });
    let c = cam(0.0, 0.0);
    let mut crossed = false;
    let mut first_amp = 0.0_f32;
    let mut late_amp = 0.0_f32;
    for i in 0..400 {
        step(&mut p, &idle(), &c, &w, &r);
        let dx = p.pos.x - anchor.x;
        if dx < -0.5 {
            crossed = true;
        }
        if i < 60 {
            first_amp = first_amp.max(dx.abs());
        }
        if i >= 340 {
            late_amp = late_amp.max(dx.abs());
        }
        assert!(p.rope.is_some(), "it hangs on, step {i}");
        assert!((p.pos + HAND - anchor).length() <= len + PULL_MAX + 1e-3);
    }
    assert!(crossed, "it swings through to the other side");
    assert!(late_amp < first_amp * 0.5, "the swing decays: {first_amp} then {late_amp}");
    assert_eq!(p.fall_distance, 0.0, "a taut swing banks no fall");
}

#[test]
fn rope_cap_0_9_with_under_cap_control() {
    let rope = Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 8.0, taut: false };
    let foot = rope.anchor() - Vec3::new(0.0, 5.0, 0.0) - HAND;
    let (v, _) = constrain(foot, Vec3::new(2.0, 0.0, 0.0), &rope, false);
    assert!((v.length() - ROPE_CAP).abs() < 1e-6 && v.y == 0.0 && v.z == 0.0, "{v}");
    let (v, _) = constrain(foot, Vec3::new(1.5, 0.0, 0.0), &rope, false);
    assert!((v.length() - ROPE_CAP).abs() < 1e-6, "1.5 is capped to 0.9 too: {v}");
    let (v, _) = constrain(foot, Vec3::new(0.5, 0.0, 0.0), &rope, false);
    assert_eq!(v, Vec3::new(0.5, 0.0, 0.0), "under the cap: unchanged");
    let (v, _) = constrain(foot, Vec3::new(2.0, 0.0, 0.0), &rope, true);
    assert_eq!(v, Vec3::new(2.0, 0.0, 0.0), "on the ground the cap is not the rope's");
    // Through the real step: a hard shove on a hanging body moves it at most the cap.
    let (w, r, mut p) = hanging();
    let before = p.pos;
    p.velocity = Vec3::new(3.0, 0.0, 0.0);
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!((p.pos - before).length() <= ROPE_CAP + 1e-5, "{}", (p.pos - before).length());
    // Control: untethered, the same shove carries far further.
    let (w, r, mut free) = hanging();
    free.rope = None;
    let before = free.pos;
    free.velocity = Vec3::new(3.0, 0.0, 0.0);
    step(&mut free, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!((free.pos - before).length() > 2.0);
}

#[test]
fn wall_blocked_pull_holds_stretch_constant() {
    // A ceiling between the body and its anchor: the pull is up, the ceiling stops it.
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    for x in -2..=2 {
        for z in -2..=2 {
            w.set_block(x, 83, z, block::STONE);
        }
    }
    let mut p = Player::new(Vec3::new(0.5, 83.0 - 1.8, 0.5));
    p.rope = Some(rope_down(&p, IVec3::new(0, 90, 0), -1.6));
    let s0 = stretch(p.pos, &p.rope.unwrap());
    assert!((s0 - 1.6).abs() < 1e-4);
    for i in 0..20 {
        step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
        let rope = p.rope.expect("held");
        assert!((stretch(p.pos, &rope) - s0).abs() < 1e-5, "step {i}");
        assert!(rope.taut);
    }
    assert_eq!(p.fall_distance, 0.0);
}

#[test]
fn grounded_leash_no_pull_and_ledge_guard_kept() {
    // On the east edge of the floor (x -40..=56: edge at x = 57), sneaking east toward the
    // drop with a stretched rope (one block short). Compared with an untethered control
    // body making the same steps (the sneak guard's own behaviour is the reference).
    let (mut w, r) = floored();
    let sneak_east = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
    let c = cam(-std::f32::consts::FRAC_PI_2, 0.0);
    // Anchors out over the drop (up and down: walking east is inward) and behind, up the
    // slope (walking east is outward, so the radial removal works on the ground).
    for (anchor_cell, face) in [(IVec3::new(64, 75, 0), 3), (IVec3::new(64, 50, 0), 2), (IVec3::new(40, 75, 0), 3)] {
        w.set_block(anchor_cell.x, anchor_cell.y, anchor_cell.z, block::STONE);
        let start = Vec3::new(56.65, 64.0, 0.5);
        let mut p = Player::new(start);
        let mut free = Player::new(start);
        p.on_ground = true;
        free.on_ground = true;
        let mut rope = Rope { cell: anchor_cell, face, length: 0.0, taut: false };
        rope.length = (p.pos + HAND - rope.anchor()).length() - 1.0;
        p.rope = Some(rope);
        let outward = anchor_cell.x < 56;
        let mut removed = false;
        let mut grounded_steps = 0;
        for i in 0..60 {
            step(&mut p, &sneak_east, &c, &w, &r);
            step(&mut free, &sneak_east, &c, &w, &r);
            if !free.on_ground {
                break;
            }
            grounded_steps += 1;
            removed |= p.rope.is_some_and(|r| r.taut);
            if outward {
                // The rope only takes motion away: never further east, never off the
                // ground while the control is on it, never lifted.
                assert!(p.pos.x <= free.pos.x + 1e-6, "{anchor_cell} step {i}: {} vs {}", p.pos.x, free.pos.x);
                assert!(!free.on_ground || p.on_ground, "{anchor_cell} step {i}: left the floor");
                assert!(p.pos.y <= 64.0, "{anchor_cell} step {i}: no pull up on the ground");
            } else {
                assert_eq!((p.pos, p.on_ground), (free.pos, free.on_ground), "{anchor_cell} step {i}: the guard is the control's");
            }
            assert!(p.rope.is_some());
        }
        assert_eq!(grounded_steps, 60, "{anchor_cell}: the control stays on the floor (the guard holds)");
        assert_eq!(removed, outward, "{anchor_cell}: the radial removal works only walking outward");
        // No pull on the ground: standing still, the stretched rope never moves the body.
        let mut p = Player::new(Vec3::new(52.5, 64.0, 0.5));
        step(&mut p, &idle(), &c, &w, &r);
        let mut rope = Rope { cell: anchor_cell, face, length: 0.0, taut: false };
        rope.length = (p.pos + HAND - rope.anchor()).length() - 1.0;
        p.rope = Some(rope);
        let at = p.pos;
        for _ in 0..10 {
            step(&mut p, &idle(), &c, &w, &r);
        }
        assert_eq!(p.pos, at, "{anchor_cell}: the leash does not drag");
        w.set_block(anchor_cell.x, anchor_cell.y, anchor_cell.z, block::AIR);
    }
}

#[test]
fn grounded_leash_sideways_push_keeps_ledge_guard() {
    // Sneaking north along the floor's east edge with a stretched rope to a block south-east,
    // past the edge: removing the outward part across the floor pushes the body east, over
    // the edge. The ledge guard runs again after the rope, so the body stays on the floor.
    let (mut w, r) = floored();
    w.set_block(62, 63, 12, block::STONE);
    let mut p = Player::new(Vec3::new(56.69, 64.0, 0.5));
    p.on_ground = true;
    let mut rope = Rope { cell: IVec3::new(62, 63, 12), face: 2, length: 0.0, taut: false };
    rope.length = (p.pos + HAND - rope.anchor()).length() - 1.0;
    p.rope = Some(rope);
    let north = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
    let c = cam(0.0, 0.0);
    let mut pushed = false;
    for i in 0..60 {
        step(&mut p, &north, &c, &w, &r);
        pushed |= p.rope.is_some_and(|r| r.taut);
        assert!(p.on_ground && p.pos.y == 64.0, "step {i}: pushed off the edge at x {}", p.pos.x);
        assert!(p.pos.x < 57.3, "step {i}: x {}", p.pos.x);
    }
    assert!(pushed, "the rope worked on the body (the case is live)");
}

#[test]
fn movement_caps_unchanged_with_rope() {
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    for (name, input) in [
        ("guard", PlayerIntent { move_forward: 1.0, sprint: true, guarding: true, ..Default::default() }),
        ("sighting", PlayerIntent { move_forward: 1.0, sprint: true, sighting: true, ..Default::default() }),
        ("sprint", PlayerIntent { move_forward: 1.0, sprint: true, ..Default::default() }),
    ] {
        let mut tied = Player::new(Vec3::new(0.5, 64.0, 0.5));
        let mut free = Player::new(Vec3::new(0.5, 64.0, 0.5));
        tied.rope = Some(Rope { cell: IVec3::new(0, 90, 0), face: 3, length: MAX_LEN, taut: false });
        let c = cam(-std::f32::consts::FRAC_PI_2, 0.0);
        for _ in 0..20 {
            step(&mut tied, &input, &c, &w, &r);
            step(&mut free, &input, &c, &w, &r);
        }
        assert_eq!(tied.pos, free.pos, "{name}: the rope adds nothing to the walk");
    }
}

// ── Reel and cut (plan §3 steps 2, 3, 7) ───────────────────────────────────

#[test]
fn reel_rates_saturate_at_1_and_26() {
    assert_eq!(reel(5.0, true, false), 5.0 - REEL_IN);
    assert_eq!(reel(5.0, false, true), 5.0 + REEL_OUT);
    assert_eq!(reel(1.1, true, false), MIN_LEN);
    assert_eq!(reel(MIN_LEN, true, false), MIN_LEN);
    assert_eq!(reel(25.9, false, true), MAX_LEN);
    assert_eq!(reel(MAX_LEN, false, true), MAX_LEN);
    // Through the step: Space alone in the air reels in by exactly REEL_IN a step.
    let (w, r, mut p) = hanging();
    let l0 = p.rope.unwrap().length;
    let space = PlayerIntent { jump_held: true, ..Default::default() };
    for k in 1..=5 {
        step(&mut p, &space, &cam(0.0, 0.0), &w, &r);
        assert!((p.rope.unwrap().length - (l0 - REEL_IN * k as f32)).abs() < 1e-5);
    }
    let shift = PlayerIntent { sneak: true, ..Default::default() };
    let l1 = p.rope.unwrap().length;
    step(&mut p, &shift, &cam(0.0, 0.0), &w, &r);
    assert!((p.rope.unwrap().length - (l1 + REEL_OUT)).abs() < 1e-5);
}

#[test]
fn both_keys_no_reel() {
    assert_eq!(reel(5.0, true, true), 5.0);
    assert_eq!(reel(5.0, false, false), 5.0);
    let (w, r, mut p) = hanging();
    let l0 = p.rope.unwrap().length;
    step(&mut p, &PlayerIntent { jump_held: true, sneak: true, ..Default::default() }, &cam(0.0, 0.0), &w, &r);
    assert_eq!(p.rope.unwrap().length, l0);
}

#[test]
fn jump_step_from_ground_does_not_reel() {
    let (mut w, r) = floored();
    w.set_block(0, 75, 0, block::STONE);
    let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!(p.on_ground);
    p.rope = Some(Rope { cell: IVec3::new(0, 75, 0), face: 3, length: 12.0, taut: false });
    let space = PlayerIntent { jump_held: true, ..Default::default() };
    step(&mut p, &space, &cam(0.0, 0.0), &w, &r);
    assert!(!p.on_ground, "it jumped");
    assert_eq!(p.rope.unwrap().length, 12.0, "the jump step does not reel");
    step(&mut p, &space, &cam(0.0, 0.0), &w, &r);
    assert_eq!(p.rope.unwrap().length, 12.0 - REEL_IN, "the next airborne step does");
}

#[test]
fn no_reel_on_ladder_water_flight() {
    let space = PlayerIntent { jump_held: true, ..Default::default() };
    for (name, b) in [("ladder", block::LADDER), ("water", block::WATER)] {
        let (mut w, r) = floored();
        w.set_block(0, 90, 0, block::STONE);
        for y in 70..=72 {
            w.set_block(0, y, 0, b);
        }
        let mut p = Player::new(Vec3::new(0.5, 71.0, 0.5));
        p.rope = Some(Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 20.0, taut: false });
        for _ in 0..4 {
            step(&mut p, &space, &cam(0.0, 0.0), &w, &r);
            assert_eq!(p.rope.unwrap().length, 20.0, "{name}: Space keeps its meaning");
        }
    }
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    let mut p = Player::new(Vec3::new(0.5, 75.0, 0.5));
    p.flying = true;
    p.rope = Some(Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 20.0, taut: false });
    for _ in 0..4 {
        p.tick(&space, &cam(0.0, 0.0), &w, &r, PlayMode::Creative);
        assert_eq!(p.rope.unwrap().length, 20.0, "flight: Space rises");
    }
}

#[test]
fn anchor_broken_between_steps_cuts() {
    let (mut w, r, mut p) = hanging();
    w.set_block(0, 90, 0, block::AIR);
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert_eq!(p.rope, None);
    assert!(!anchor_holds(&Rope { cell: IVec3::new(20, 70, 0), face: 0, length: 5.0, taut: false }, &World::new(), &r), "unloaded");
}

#[test]
fn anchor_break_replace_same_tick_keeps_same_rope() {
    let (mut w, r, mut p) = hanging();
    let before = p.rope.unwrap();
    w.set_block(0, 90, 0, block::AIR);
    w.set_block(0, 90, 0, block::OAK_LOG);
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    let after = p.rope.expect("still hanging");
    assert_eq!((after.cell, after.face, after.length), (before.cell, before.face, before.length), "the same rope, not a refire");
}

#[test]
fn stretch_2_0_holds_2_01_cuts() {
    assert!(!breaks(CUT_SLACK));
    assert!(!breaks(1.99));
    assert!(breaks(2.01));
    // Through the step: a body put 2.01 past its length (a shove or a teleport) lets go
    // at the end of the step; 1.9 holds.
    for (extra, held) in [(1.9_f32, true), (2.3, false)] {
        let (mut w, r) = floored();
        w.set_block(0, 80, 0, block::STONE);
        let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
        step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
        p.rope = Some(rope_down(&p, IVec3::new(0, 80, 0), -extra));
        step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
        assert_eq!(p.rope.is_some(), held, "{extra} past the length");
    }
}

// ── Release and fall (plan §3 step 8) ──────────────────────────────────────

#[test]
fn release_matches_untethered_control_same_velocity() {
    let (mut w, r) = floored();
    w.set_block(0, 90, 0, block::STONE);
    let anchor = Vec3::new(0.5, 90.0, 0.5);
    let mut p = Player::new(anchor + Vec3::new(5.0, -5.0, 0.0) - HAND);
    p.rope = Some(Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 50.0_f32.sqrt(), taut: false });
    let c = cam(0.0, 0.0);
    for _ in 0..12 {
        step(&mut p, &idle(), &c, &w, &r);
    }
    let mut free = Player::new(p.pos);
    free.velocity = p.velocity;
    free.fall_distance = p.fall_distance;
    step(&mut p, &PlayerIntent { grapple_release: true, ..Default::default() }, &c, &w, &r);
    step(&mut free, &idle(), &c, &w, &r);
    assert_eq!(p.rope, None);
    for i in 0..20 {
        assert_eq!((p.pos, p.velocity, p.fall_distance), (free.pos, free.velocity, free.fall_distance), "step {i}");
        step(&mut p, &idle(), &c, &w, &r);
        step(&mut free, &idle(), &c, &w, &r);
    }
}

#[test]
fn release_then_fire_same_step_gives_new_length() {
    let (mut w, r, mut p) = hanging();
    for _ in 0..10 {
        step(&mut p, &PlayerIntent { jump_held: true, ..Default::default() }, &cam(0.0, 0.0), &w, &r);
    }
    let old = p.rope.unwrap();
    w.set_block(6, 92, 0, block::STONE);
    let eye = p.eye_pos();
    let c = cam_along(Vec3::new(6.5, 92.0, 0.5) - eye);
    step(&mut p, &PlayerIntent { grapple_release: true, grapple_fire: true, ..Default::default() }, &c, &w, &r);
    let new = p.rope.expect("hooked fresh");
    assert_eq!(new.cell, IVec3::new(6, 92, 0));
    assert_ne!(new.length, old.length);
    // A fire alone with a rope out is also "let go, then hook fresh".
    w.set_block(-6, 92, 0, block::STONE);
    let c = cam_along(Vec3::new(-5.5, 92.0, 0.5) - p.eye_pos());
    step(&mut p, &fire_in(), &c, &w, &r);
    assert_eq!(p.rope.map(|r| r.cell), Some(IVec3::new(-6, 92, 0)));
}

fn landing_damage(p: &mut Player) -> u32 {
    p.pending_landing
        .take()
        .map_or(0, |l| crate::survival::fall_damage(l.fall_distance, l.landing_block, crate::survival::FallFlags::default()))
}

#[test]
fn catch_arrests_without_damage() {
    // Falling from foot 110 past an anchor at (3, 85, 0); caught near it after ~25 blocks,
    // then reeled out to the floor: the landing deals nothing. Untethered, the same fall hurts.
    let (mut w, r) = floored();
    w.set_block(3, 85, 0, block::STONE);
    let mut p = Player::new(Vec3::new(0.5, 110.0, 0.5));
    let mut free = Player::new(Vec3::new(0.5, 110.0, 0.5));
    let c = cam(0.0, 0.0);
    while p.pos.y > 85.0 {
        step(&mut p, &idle(), &c, &w, &r);
        step(&mut free, &idle(), &c, &w, &r);
    }
    assert!(p.fall_distance > 20.0, "{}", p.fall_distance);
    p.rope = Some(rope_down(&p, IVec3::new(3, 85, 0), 0.0));
    let shift = PlayerIntent { sneak: true, ..Default::default() };
    let mut landed = None;
    for _ in 0..400 {
        step(&mut p, &shift, &c, &w, &r);
        if p.pending_landing.is_some() || p.on_ground {
            landed = Some(landing_damage(&mut p));
            break;
        }
    }
    assert_eq!(landed, Some(0), "lowered to the floor unhurt");
    while !free.on_ground {
        step(&mut free, &idle(), &c, &w, &r);
    }
    assert!(landing_damage(&mut free) > 10, "the control fall hurts");
}

#[test]
fn slack_landing_takes_damage() {
    let (mut w, r) = floored();
    w.set_block(3, 85, 0, block::STONE);
    let mut p = Player::new(Vec3::new(0.5, 80.0, 0.5));
    let mut free = Player::new(Vec3::new(0.5, 80.0, 0.5));
    p.rope = Some(Rope { cell: IVec3::new(3, 85, 0), face: 3, length: MAX_LEN, taut: false });
    let c = cam(0.0, 0.0);
    while !free.on_ground {
        step(&mut p, &idle(), &c, &w, &r);
        step(&mut free, &idle(), &c, &w, &r);
    }
    assert!(p.rope.is_some_and(|r| !r.taut), "slack all the way down");
    let (a, b) = (landing_damage(&mut p), landing_damage(&mut free));
    assert!(a > 0 && a == b, "a slack rope saves nothing: {a} vs {b}");
}

#[test]
fn drop_30_after_release_damages() {
    let (mut w, r) = floored();
    w.set_block(0, 120, 0, block::STONE);
    let mut p = Player::new(Vec3::new(0.5, 120.0 - 6.0 - HAND.y, 0.5));
    p.rope = Some(rope_down(&p, IVec3::new(0, 120, 0), 0.0));
    let c = cam(0.0, 0.0);
    for _ in 0..5 {
        step(&mut p, &idle(), &c, &w, &r);
    }
    assert_eq!(p.fall_distance, 0.0, "taut: no fall banked");
    let release_y = p.pos.y;
    step(&mut p, &PlayerIntent { grapple_release: true, ..Default::default() }, &c, &w, &r);
    while !p.on_ground {
        step(&mut p, &idle(), &c, &w, &r);
    }
    let l = p.pending_landing.expect("a landing");
    assert!((l.fall_distance - (release_y - 64.0)).abs() < 0.5, "counted from the release point: {} vs {}", l.fall_distance, release_y - 64.0);
    assert!(landing_damage(&mut p) > 20);
}

#[test]
fn real_nonlethal_hit_lands_and_rope_stays() {
    // A hit's knockback on a hanging body: the rope holds it (owner call 5).
    let (w, r, mut p) = hanging();
    p.velocity += Vec3::new(0.4, 0.36, 0.0);
    for _ in 0..10 {
        step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
        assert!(p.rope.is_some(), "the rope stays on through the knock");
    }
}

// ── Survival bounds, measured (plan §8 evidence) ───────────────────────────

#[test]
fn route_flat_sky_no_gain() {
    // Flat ground, open sky: no anchor in reach, so no rope and no height gained.
    let (w, r) = floored();
    let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
    let mut top = p.pos.y;
    for i in 0..200 {
        let input = PlayerIntent { jump_held: true, grapple_fire: i % 3 == 0, ..Default::default() };
        step(&mut p, &input, &cam(0.0, 1.55), &w, &r);
        assert_eq!(p.rope, None);
        top = top.max(p.pos.y);
    }
    assert!(top < 64.0 + 1.5, "a plain jump is all: {top}");
}

/// The cliff route: a 30-block wall; hook its face high up and reel in.
#[test]
fn route_cliff_climb_le_3() {
    let (mut w, r) = floored();
    for y in 64..94 {
        for z in -3..=3 {
            w.set_block(3, y, z, block::STONE);
        }
    }
    let mut p = Player::new(Vec3::new(1.5, 64.0, 0.5));
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    let target = Vec3::new(3.0, 85.5, 0.5);
    let c = cam_along(target - p.eye_pos());
    step(&mut p, &fire_in(), &c, &w, &r);
    let rope = p.rope.expect("hooked the wall");
    assert_eq!(rope.cell.x, 3);
    let space = PlayerIntent { jump_held: true, ..Default::default() };
    let y0 = p.pos.y;
    let mut peak = 0.0_f32;
    let mut steps = 0;
    let mut prev = p.pos;
    while p.rope.is_some_and(|r| r.length > MIN_LEN) && steps < 400 {
        step(&mut p, &space, &c, &w, &r);
        peak = peak.max((p.pos - prev).length());
        prev = p.pos;
        steps += 1;
    }
    let climbed = p.pos.y - y0;
    let rate = climbed / steps as f32 * 20.0;
    assert!(climbed > 15.0, "it climbs: {climbed}");
    assert!(rate <= 3.0 + 0.05, "climb {rate} b/s");
    assert!(peak <= ROPE_CAP + 1e-4, "peak {peak}");
    assert!(p.pos.y + HAND.y <= rope.anchor().y + MIN_LEN + 1e-3);
    // Let go at the top: the apex stays under anchor + 1.2 + 5.1.
    step(&mut p, &PlayerIntent { grapple_release: true, jump_held: true, ..Default::default() }, &c, &w, &r);
    let mut apex = p.pos.y;
    for _ in 0..60 {
        step(&mut p, &idle(), &c, &w, &r);
        apex = apex.max(p.pos.y);
    }
    assert!(apex <= rope.anchor().y + 1.2 + 5.1, "apex {apex}");
}

/// The forest route: a line of trunks; swing from one, let go, hook the next. Peak speed
/// stays under the cap and no height is gained beyond the trunks' tops + 6.3.
#[test]
fn route_forest_chain_bounds() {
    let (mut w, r) = floored();
    let trunks = [8, 18, 28, 38, 48];
    for &x in &trunks {
        for y in 64..78 {
            w.set_block(x, y, 0, block::OAK_LOG);
        }
    }
    let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
    let mut peak_speed = 0.0_f32;
    let mut top = p.pos.y;
    let mut hooks = 0;
    for &x in &trunks {
        let target = Vec3::new(x as f32, 76.5, 0.5);
        let c = cam_along(target - p.eye_pos());
        step(&mut p, &fire_in(), &c, &w, &r);
        if p.rope.is_some() {
            hooks += 1;
        }
        let forward = PlayerIntent { move_forward: 1.0, jump_held: true, ..Default::default() };
        let east = cam(-std::f32::consts::FRAC_PI_2, 0.0);
        for _ in 0..40 {
            let before = p.pos;
            step(&mut p, &forward, &east, &w, &r);
            if p.rope.is_some() {
                peak_speed = peak_speed.max((p.pos - before).length());
            }
            top = top.max(p.pos.y);
        }
        step(&mut p, &PlayerIntent { grapple_release: true, ..Default::default() }, &east, &w, &r);
        for _ in 0..6 {
            step(&mut p, &idle(), &east, &w, &r);
            top = top.max(p.pos.y);
        }
    }
    assert!(hooks >= 3, "the chain hooks trunks: {hooks}");
    assert!(peak_speed <= ROPE_CAP + 1e-4, "peak {peak_speed}");
    assert!(top <= 78.0 + 6.3, "top {top}");
}

/// The frontier route: anchors in a column that leaves (unloaded) let go; nothing is hooked
/// beyond the loaded edge.
#[test]
fn route_frontier_backstop() {
    let mut w = World::new();
    let r = BlockRegistry::new();
    for x in 0..=15 {
        for z in -2..=2 {
            w.set_block(x, 63, z, block::STONE);
        }
    }
    let mut p = Player::new(Vec3::new(14.5, 64.0, 0.5));
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    // Nothing to hook across the edge.
    step(&mut p, &fire_in(), &cam(-std::f32::consts::FRAC_PI_2, 0.3), &w, &r);
    assert_eq!(p.rope, None);
    // A rope to a cell in an unloaded column (a column that left) lets go on the next step.
    p.rope = Some(Rope { cell: IVec3::new(20, 70, 0), face: 1, length: 8.0, taut: false });
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert_eq!(p.rope, None);
}

// ── Codex S8g-1 diff review (2026-12-03): each test is the review's own scenario ───────────

/// Review major 3 (the rule): a latched let-go whose rope something else took first (a night
/// in bed, a death, a seat) does nothing; it never comes back as a fire. A fire latched while
/// no rope was out never lets go of one that appeared.
#[test]
fn a_let_go_press_never_comes_back_as_a_fire() {
    let ok = SeatGate { off_hook: true, ..Default::default() };
    assert_eq!(resolve_edge(Some(Edge::Release), false, ok), (false, false), "the rope is gone: nothing");
    assert_eq!(resolve_edge(Some(Edge::Fire), false, ok), (true, false), "control: a fire fires");
    assert_eq!(resolve_edge(Some(Edge::Fire), true, ok), (false, false), "a fire never lets go");
    assert_eq!(resolve_edge(Some(Edge::Release), true, ok), (false, true), "control: a let-go lets go");
}

/// Review blocker 1 (the rule): a taut rope that pulls the body down is no catch; one that
/// holds it up is.
#[test]
fn only_a_rope_holding_the_body_up_is_a_catch() {
    // Anchor below the hand, stretched, the body moving sideways: pulled down and in.
    let below = Rope { cell: IVec3::new(0, 63, 0), face: 2, length: 1.0, taut: false };
    let foot = below.anchor() + Vec3::new(0.0, 3.0, 0.0) - HAND;
    let c = constrain_step(foot, Vec3::new(0.8, 0.0, 0.0), &below, false);
    assert!(c.taut && c.velocity.y < 0.0, "the rope pulls down: {c:?}");
    assert!(!c.held_up, "a downward pull is no catch");
    // Anchor above, the body falling past the length: held up.
    let above = Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 8.0, taut: false };
    let foot = above.anchor() - Vec3::new(0.0, 8.0, 0.0) - HAND;
    let c = constrain_step(foot, Vec3::new(0.0, -TERMINAL, 0.0), &above, false);
    assert!(c.taut && c.held_up, "a fall held by an overhead rope is a catch: {c:?}");
}

/// Terminal fall speed (`physics::MAX_FALL_SPEED`), blocks per step.
const TERMINAL: f32 = 0.78;

/// A body falling at terminal speed with `fallen` blocks banked, its feet `above` the floor
/// (stone top at y 64), at x, z = 0.5.
fn falling_onto_the_floor(above: f32, fallen: f32) -> Player {
    let mut p = Player::new(Vec3::new(0.5, 64.0 + above, 0.5));
    p.velocity = Vec3::new(0.0, -TERMINAL, 0.0);
    p.fall_distance = fallen;
    p
}

/// Review blocker 1: at terminal speed, look straight down, fire at the floor and hold Space
/// on the last airborne step. The reel shortens the rope below the hand distance, so the rope
/// could only pull the body DOWN; that is no catch, and the fall lands in full. Through the
/// real step, against an untethered control making the same steps.
#[test]
fn reeling_into_the_floor_never_erases_a_lethal_fall() {
    let (w, r) = floored();
    let down = cam(0.0, -std::f32::consts::FRAC_PI_2 + 1e-3);
    let fire_and_reel = PlayerIntent { grapple_fire: true, jump_held: true, ..Default::default() };
    let reel = PlayerIntent { jump_held: true, ..Default::default() };
    // (a) fire and reel on the last airborne step, feet 0.2 above the floor (the review's);
    // (b) fire one step earlier, then reel on the last step.
    for (name, first, plan) in [
        ("fire and reel on the last step", 0.2_f32, vec![fire_and_reel.clone()]),
        ("fire, then reel on the last step", 0.2 + TERMINAL, vec![PlayerIntent { grapple_fire: true, ..Default::default() }, reel.clone()]),
    ] {
        let mut p = falling_onto_the_floor(first, 40.0);
        let mut free = falling_onto_the_floor(first, 40.0);
        let mut steps = plan.into_iter();
        for i in 0..6 {
            let input = steps.next().unwrap_or_else(|| reel.clone());
            step(&mut p, &input, &down, &w, &r);
            step(&mut free, &idle(), &down, &w, &r);
            if i == 0 {
                assert!(p.rope.is_some(), "{name}: the hook takes the floor");
            }
            if free.on_ground {
                break;
            }
        }
        assert!(free.on_ground && p.on_ground, "{name}: both landed");
        let (a, b) = (landing_damage(&mut p), landing_damage(&mut free));
        assert!(b >= 20, "{name}: the control fall is lethal ({b})");
        assert_eq!(a, b, "{name}: a rope pulling the body down into the floor saves nothing");
    }
    // (c) A rope to the floor behind, already reeled short (stretched 0.31): the step pulls
    // the body down and back toward it, TAUT, on the last airborne step. Still no catch.
    let mut p = falling_onto_the_floor(0.2, 40.0);
    let mut free = falling_onto_the_floor(0.2, 40.0);
    for b in [&mut p, &mut free] {
        b.velocity.x = 0.6;
    }
    p.rope = Some(Rope { cell: IVec3::new(-3, 63, 0), face: 2, length: 3.0, taut: false });
    let pre = (p.pos + HAND - p.rope.unwrap().anchor()).length();
    assert!(pre > 3.3, "stretched before the step: {pre}");
    step(&mut p, &reel, &down, &w, &r);
    step(&mut free, &idle(), &down, &w, &r);
    assert!(p.rope.is_some_and(|r| r.taut), "the rope pulled on the last step (taut)");
    assert!(free.on_ground && p.on_ground, "both landed");
    let (a, b) = (landing_damage(&mut p), landing_damage(&mut free));
    assert!(b >= 20 && a == b, "a taut rope pulling the body down saves nothing: {a} vs {b}");
}

/// A closed door in cell (0, y, 0) for y = 70 and 71, facing east: its panel is x 0.8125..1.
fn east_door(w: &mut World) {
    for y in [70, 71] {
        w.set_block(0, y, 0, block::OAK_DOOR);
        let mut m = crate::meta::with_facing(0, crate::meta::Facing::East);
        if y == 71 {
            m = crate::meta::with_state(m, 0b10);
        }
        w.set_meta((0, y, 0), m);
    }
}

/// A slack rope to a stone at (0, 82, 12): about 16 from a hand near (0.5, 71.5, 0.5), so the
/// full length (26) never pulls in these tests and the cut (past 28) never comes.
fn slack_rope(w: &mut World) -> Rope {
    w.set_block(0, 82, 12, block::STONE);
    Rope { cell: IVec3::new(0, 82, 12), face: 3, length: MAX_LEN, taut: false }
}

/// Review blocker 2, the review's exact case: a slack-attached airborne body at x 0.51,
/// centred on an east-facing doorway, moving east at the rope cap (0.9). Its leading edge
/// starts at 0.81, just short of the panel (0.8125): it must stop at the panel, not cross it.
#[test]
fn rope_speed_never_tunnels_an_east_facing_door() {
    let mut w = World::new();
    let r = BlockRegistry::new();
    east_door(&mut w);
    let rope = slack_rope(&mut w);
    let mut p = Player::new(Vec3::new(0.51, 70.2, 0.5));
    p.rope = Some(rope);
    p.velocity = Vec3::new(ROPE_CAP, 0.0, 0.0);
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!(p.rope.is_some(), "the rope stays slack");
    assert!(p.pos.x + 0.3 <= 0.8125 + 1e-4, "the body crossed the door panel: leading edge at {}", p.pos.x + 0.3);
}

/// Review blocker 2, swept over every shaped block: every collision box of every shape and
/// meta, met at the rope cap from all six directions at many start offsets. The body's
/// leading face never ends past a box face it started short of (no tunnelling).
#[test]
fn rope_speed_never_tunnels_any_shaped_block() {
    use crate::block_shape::{self, BlockShape};
    let r = BlockRegistry::new();
    // One block id per shaped (non-cube) solid shape.
    let mut ids: Vec<(BlockShape, crate::block::BlockId)> = Vec::new();
    for id in 0..r.len() as crate::block::BlockId {
        let shape = block_shape::shape_of(id);
        if shape != BlockShape::FullCube && r.is_solid(id) && !ids.iter().any(|(s, _)| *s == shape) {
            ids.push((shape, id));
        }
    }
    assert!(ids.iter().any(|(s, _)| *s == BlockShape::Door) && ids.len() >= 8, "shapes found: {ids:?}");
    let mut cases = 0usize;
    for &(shape, id) in &ids {
        // Connecting shapes take their geometry from neighbours: a line of three across the
        // crossing gives the middle one its arms. Others take their meta.
        let metas: Vec<u8> = if block_shape::is_connecting(shape) { vec![0] } else { (0..=255).collect() };
        let mut seen: Vec<Vec<[f32; 6]>> = Vec::new();
        for m in metas {
            for axis in [0usize, 1, 2] {
                for sign in [1.0_f32, -1.0] {
                    let mut w = World::new();
                    let rope = slack_rope(&mut w);
                    let rows: &[i32] = if axis == 1 { &[70] } else { &[70, 71] };
                    for &y in rows {
                        w.set_block(0, y, 0, id);
                        if !block_shape::is_connecting(shape) {
                            w.set_meta((0, y, 0), m);
                        } else {
                            // The line runs across the motion (along z for x, along x for z).
                            let (dx, dz) = if axis == 0 { (0, 1) } else { (1, 0) };
                            w.set_block(-dx, y, -dz, id);
                            w.set_block(dx, y, dz, id);
                        }
                    }
                    let boxes: Vec<crate::block_shape::Aabb> =
                        rows.iter().flat_map(|&y| w.collision_boxes_at(0, y, 0, &r)).collect();
                    if boxes.is_empty() {
                        continue;
                    }
                    let key: Vec<[f32; 6]> = boxes
                        .iter()
                        .map(|b| [b.min[0], b.min[1], b.min[2], b.max[0], b.max[1], b.max[2]])
                        .collect();
                    if axis == 0 && sign > 0.0 {
                        if seen.contains(&key) {
                            continue;
                        }
                        seen.push(key);
                    }
                    cases += crossing_never_tunnels(&w, &r, rope, &boxes, axis, sign, shape, m);
                }
            }
        }
    }
    assert!(cases > 1000, "the sweep ran {cases} crossings");
}

/// Fire a slack-attached body at `boxes` along `axis` (`sign` +1 or -1) at the rope cap from
/// starts short of them; one step each. Returns the crossings tried.
#[allow(clippy::too_many_arguments)]
fn crossing_never_tunnels(
    w: &World,
    r: &BlockRegistry,
    rope: Rope,
    boxes: &[crate::block_shape::Aabb],
    axis: usize,
    sign: f32,
    shape: crate::block_shape::BlockShape,
    m: u8,
) -> usize {
    const HW: f32 = 0.3;
    const H: f32 = 1.8;
    // The body's extent on an axis, from its foot.
    let lo = |p: Vec3, a: usize| if a == 1 { p.y } else { p[a] - HW };
    let hi = |p: Vec3, a: usize| if a == 1 { p.y + H } else { p[a] + HW };
    let across = |p: Vec3, b: &crate::block_shape::Aabb| {
        (0..3).filter(|&a| a != axis).all(|a| hi(p, a) > b.min[a] + 1e-3 && lo(p, a) < b.max[a] - 1e-3)
    };
    let overlaps = |p: Vec3, b: &crate::block_shape::Aabb| {
        (0..3).all(|a| hi(p, a) > b.min[a] + 1e-4 && lo(p, a) < b.max[a] - 1e-4)
    };
    // The face the motion meets first, over every box.
    let near = if sign > 0.0 {
        boxes.iter().map(|b| b.min[axis]).fold(f32::INFINITY, f32::min)
    } else {
        boxes.iter().map(|b| b.max[axis]).fold(f32::NEG_INFINITY, f32::max)
    };
    let mut tried = 0;
    for k in 0..64 {
        let gap = 0.001 + k as f32 * 0.0145;
        // Centre the body on the cell across the motion; place its leading face `gap` short.
        let mut foot = Vec3::new(0.5, 70.15, 0.5);
        let lead = if axis == 1 { if sign > 0.0 { H } else { 0.0 } } else { sign * HW };
        foot[axis] = near - sign * gap - lead;
        if boxes.iter().any(|b| overlaps(foot, b)) {
            continue;
        }
        let mut p = Player::new(foot);
        p.rope = Some(rope);
        let mut v = Vec3::ZERO;
        v[axis] = sign * ROPE_CAP;
        p.velocity = v;
        p.tick(&PlayerIntent::default(), &cam(0.0, 0.0), w, r, PlayMode::Survival);
        assert!(p.rope.is_some_and(|r| !r.taut), "{shape:?} meta {m}: the rope stays slack");
        tried += 1;
        for b in boxes.iter().filter(|b| across(foot, b)) {
            // A face the body started short of must not be behind its leading face now.
            if sign > 0.0 && hi(foot, axis) <= b.min[axis] + 1e-4 {
                assert!(
                    hi(p.pos, axis) <= b.min[axis] + 1e-3,
                    "{shape:?} meta {m} axis {axis} +: from {foot} to {} crossed the face at {}",
                    p.pos, b.min[axis]
                );
            }
            if sign < 0.0 && lo(foot, axis) >= b.max[axis] - 1e-4 {
                assert!(
                    lo(p.pos, axis) >= b.max[axis] - 1e-3,
                    "{shape:?} meta {m} axis {axis} -: from {foot} to {} crossed the face at {}",
                    p.pos, b.max[axis]
                );
            }
        }
    }
    tried
}

/// `½|v|² + g·y`, per unit mass, with the step's gravity (0.08 blocks per step²).
fn energy(p: &Player) -> f32 {
    0.5 * p.velocity.length_squared() + 0.08 * p.pos.y
}

/// Review major 1: a fixed-length swing must never gain energy on a neutral step (no input,
/// no reel), and its hand never ends a step past the rope's length. The review's case
/// (hand offset (1, 0.5, 0), length √1.25, velocity (0.65, −0.62, 0)) and a spread of others,
/// through the real step in clear air, 300 steps each.
#[test]
fn a_neutral_swing_never_gains_energy() {
    let mut w = World::new();
    let r = BlockRegistry::new();
    w.set_block(0, 200, 0, block::STONE);
    let anchor_cell = IVec3::new(0, 200, 0);
    let anchor = Rope { cell: anchor_cell, face: 3, length: 1.0, taut: false }.anchor();
    let mut starts = vec![(Vec3::new(1.0, -0.5, 0.0), 1.25_f32.sqrt(), Vec3::new(0.65, -0.62, 0.0))];
    for i in 0..48 {
        let a = i as f32 * 0.37;
        let len = 1.5 + (i % 7) as f32 * 3.4;
        let dir = Vec3::new(a.cos() * 0.8, -0.6 + (i % 5) as f32 * 0.1, a.sin() * 0.8).normalize();
        let v = Vec3::new((a * 1.7).sin(), (a * 2.3).cos() - 0.3, (a * 0.9).sin()) * 0.6;
        starts.push((dir * len * (0.92 + (i % 3) as f32 * 0.04), len, v));
    }
    for (n, (offset, len, v)) in starts.into_iter().enumerate() {
        let mut p = Player::new(anchor + offset - HAND);
        p.rope = Some(Rope { cell: anchor_cell, face: 3, length: len, taut: false });
        p.velocity = v;
        let mut e0 = energy(&p);
        for i in 0..300 {
            step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
            let rope = p.rope.unwrap_or_else(|| panic!("start {n}: the rope let go at step {i}"));
            let e1 = energy(&p);
            assert!(e1 <= e0 + 1e-5, "start {n}, step {i}: the swing gained {} (from {e0} to {e1})", e1 - e0);
            let stretch = stretch(p.pos, &rope);
            assert!(stretch <= 1e-3, "start {n}, step {i}: the hand ended {stretch} past the rope");
            e0 = e1;
        }
    }
}

/// Review major 2, the review's corner: support blocks at (x, z) = (0, 1) and (1, 0), a
/// sneaking body near (1.28, 1.285) moving east with a stretched rope to the west and north
/// or south, which turns some of the eastward motion sideways. Each axis alone keeps one
/// support under the feet; together they can lose both. Over a grid of starts by the corner
/// and anchors around it, the body must stay on, as the untethered control does.
#[test]
fn the_rope_never_steers_a_sneaking_player_off_a_corner() {
    let r = BlockRegistry::new();
    let sneak_east = PlayerIntent { move_forward: 1.0, sneak: true, ..Default::default() };
    let c = cam(-std::f32::consts::FRAC_PI_2, 0.0);
    let mut both_sideways = 0;
    for anchor_cell in [IVec3::new(-9, 64, 10), IVec3::new(-3, 64, 5), IVec3::new(-2, 64, 9), IVec3::new(-9, 75, 10), IVec3::new(-6, 64, 3)] {
        let mut w = World::new();
        w.set_block(0, 63, 1, block::STONE);
        w.set_block(1, 63, 0, block::STONE);
        w.set_block(anchor_cell.x, anchor_cell.y, anchor_cell.z, block::STONE);
        for i in 0..10 {
            for k in 0..10 {
                let start = Vec3::new(1.262 + i as f32 * 0.004, 64.0, 1.262 + k as f32 * 0.004);
                let mut p = Player::new(start);
                p.on_ground = true;
                let mut rope = Rope { cell: anchor_cell, face: 0, length: 0.0, taut: false };
                rope.length = (p.pos + HAND - rope.anchor()).length() - 1.0;
                p.rope = Some(rope);
                let mut free = Player::new(start);
                free.on_ground = true;
                for n in 0..40 {
                    let before = p.pos;
                    step(&mut p, &sneak_east, &c, &w, &r);
                    step(&mut free, &sneak_east, &c, &w, &r);
                    if p.pos.x > before.x && p.pos.z > before.z {
                        both_sideways += 1;
                    }
                    assert!(free.on_ground && free.pos.y == 64.0, "{anchor_cell} from {start} step {n}: the untethered control stays on");
                    assert!(p.on_ground && p.pos.y == 64.0, "{anchor_cell} from {start} step {n}: steered off the corner at {}", p.pos);
                }
            }
        }
    }
    assert!(both_sideways > 0, "the rope turned eastward motion sideways (the case is live)");
}

/// Review major 2, second half: a slack overhead rope never brakes a walk on the ground.
/// The supported endpoint stays inside the rope's length (gravity's downward step, which the
/// floor takes away, does not count), so the body walks as the untethered control does.
#[test]
fn a_slack_overhead_rope_never_brakes_a_ground_walk() {
    let (mut w, r) = floored();
    w.set_block(0, 74, 0, block::STONE);
    let east = PlayerIntent { move_forward: 1.0, ..Default::default() };
    let c = cam(-std::f32::consts::FRAC_PI_2, 0.0);
    let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
    let mut free = Player::new(Vec3::new(0.5, 64.0, 0.5));
    step(&mut p, &idle(), &c, &w, &r);
    step(&mut free, &idle(), &c, &w, &r);
    let mut rope = Rope { cell: IVec3::new(0, 74, 0), face: 3, length: 0.0, taut: false };
    rope.length = (p.pos + HAND - rope.anchor()).length() + 0.03;
    p.rope = Some(rope);
    for i in 0..4 {
        step(&mut p, &east, &c, &w, &r);
        step(&mut free, &east, &c, &w, &r);
        assert!(stretch(p.pos, &rope) < 0.0, "step {i}: still slack (the case is inside the length)");
        assert_eq!((p.pos, p.velocity), (free.pos, free.velocity), "step {i}: the slack rope braked the walk");
    }
}

/// Review major 5: an edited column streamed out (the evicted store) holds no anchor and
/// takes no shot, though its blocks still read through for the sims.
#[test]
fn an_evicted_edited_column_holds_no_anchor_and_takes_no_shot() {
    let (mut w, r) = floored();
    // The anchor in column (1, 0); the body in column (0, 0).
    w.set_block(16, 90, 0, block::STONE);
    w.set_block(20, 70, 0, block::STONE);
    let mut p = Player::new(Vec3::new(15.5, 82.0, 0.5));
    p.rope = Some(rope_down(&p, IVec3::new(16, 90, 0), 0.0));
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!(p.rope.is_some(), "control: hanging while the column is live");
    let eye = Vec3::new(10.5, 70.5, 0.5);
    assert!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r).is_some(), "control: the live column takes a shot");
    assert!(w.evict_column(1, 0), "the edited column is kept in the evicted store");
    assert_eq!(w.get_block(16, 90, 0), block::STONE, "its blocks still read through");
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert_eq!(p.rope, None, "an anchor in a streamed-out column lets go");
    assert_eq!(fire(eye, Vec3::X, eye - Vec3::Y * 1.62, &w, &r), None, "a streamed-out column takes no shot");
}

// ── Fix round 2 (Codex S8g-1 recheck) ───────────────────────────────────────

/// Recheck N1, the review's exact case: at terminal speed, feet at (0.5, 64.2, 0.5) over the
/// stone top at Y 64, fire and reel at the west face of (3, 65, 0) (anchor (3, 65.5, 0.5)).
/// The mostly sideways pull trims the downward speed a little, and the floor still does the
/// stopping: the lethal fall lands in full. Also one step earlier (the trim in the air, the
/// floor on the next step).
#[test]
fn a_side_wall_pull_never_erases_a_lethal_fall() {
    let (mut w, r) = floored();
    w.set_block(3, 65, 0, block::STONE);
    let anchor = Vec3::new(3.0, 65.5, 0.5);
    let fire_and_reel = PlayerIntent { grapple_fire: true, jump_held: true, ..Default::default() };
    let reel = PlayerIntent { jump_held: true, ..Default::default() };
    for (name, above) in [("fire and reel on the landing step", 0.2_f32), ("fire and reel a step before", 0.2 + TERMINAL)] {
        let mut p = falling_onto_the_floor(above, 40.0);
        let mut free = falling_onto_the_floor(above, 40.0);
        let mut input = fire_and_reel.clone();
        for i in 0..6 {
            let c = cam_along(anchor - p.eye_pos());
            step(&mut p, &input, &c, &w, &r);
            step(&mut free, &idle(), &c, &w, &r);
            if i == 0 {
                let rope = p.rope.expect("the hook takes the wall");
                assert_eq!((rope.cell, rope.face), (IVec3::new(3, 65, 0), 1), "{name}: the west face");
            }
            input = reel.clone();
            if free.on_ground {
                break;
            }
        }
        assert!(free.on_ground && p.on_ground, "{name}: both landed");
        let (a, b) = (landing_damage(&mut p), landing_damage(&mut free));
        assert!(b >= 20, "{name}: the control fall is lethal ({b})");
        // Recheck 4: a near-level wall anchor never supports the body; the fall lands whole.
        assert_eq!(a, b, "{name}: a glancing pull saves nothing");
    }
}

/// Recheck N1, the other side: a genuine overhead arrest. Falling at terminal speed with 40
/// banked, the rope (12 long, to the bottom face of (0, 80, 0)) comes taut well above the
/// floor and holds the body; lowered to the floor by reeling out, it lands unhurt with the
/// rope still on. Untethered, the same fall is lethal.
#[test]
fn a_genuine_overhead_arrest_takes_no_damage_with_the_rope_on() {
    let (mut w, r) = floored();
    w.set_block(0, 80, 0, block::STONE);
    let c = cam(0.0, 0.0);
    let mut p = falling_onto_the_floor(6.0, 40.0);
    let mut free = falling_onto_the_floor(6.0, 40.0);
    p.rope = Some(Rope { cell: IVec3::new(0, 80, 0), face: 3, length: 12.0, taut: false });
    for _ in 0..40 {
        step(&mut p, &idle(), &c, &w, &r);
    }
    assert!(!p.on_ground && p.rope.is_some(), "held in the air: {}", p.pos);
    assert!(p.velocity.y.abs() < 0.05, "hanging still: {}", p.velocity);
    assert!(p.fall_distance < crate::survival::SAFE_FALL_BLOCKS, "the arrest cleared the fall: {}", p.fall_distance);
    let shift = PlayerIntent { sneak: true, ..Default::default() };
    let mut landed = None;
    for _ in 0..400 {
        step(&mut p, &shift, &c, &w, &r);
        if p.on_ground {
            landed = Some(landing_damage(&mut p));
            break;
        }
    }
    assert_eq!(landed, Some(0), "lowered to the floor unhurt");
    assert!(p.rope.is_some(), "the rope is still on at the landing");
    while !free.on_ground {
        step(&mut free, &idle(), &c, &w, &r);
    }
    assert!(landing_damage(&mut free) >= 20, "the control fall is lethal");
}

/// Recheck N1: a catch forgets the fall in progress, never a landing already queued (the
/// survival pass takes it later in the tick).
#[test]
fn a_catch_keeps_an_already_queued_landing() {
    let (w, r, mut p) = hanging();
    let queued = crate::physics::Landing { fall_distance: 20.0, landing_block: block::STONE };
    p.pending_landing = Some(queued);
    p.fall_distance = 10.0;
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!(p.rope.is_some_and(|r| r.taut), "held taut");
    assert!(p.fall_distance < 0.01, "the catch cleared the fall in progress: {}", p.fall_distance);
    assert_eq!(p.pending_landing, Some(queued), "the queued landing survives the catch");
}


// ── Fix round 3 (Codex S8g-1 recheck 2) ─────────────────────────────────────

/// A west-face rope from feet at `x`, `above` the stone top at Y 64, at terminal speed with 40
/// banked: fire and reel at the west face of (3, `wall_y`, 0), then `then` each step until it
/// lands (at most 8 steps). Returns the landing damage, and the untethered control's.
fn wall_shot(x: f32, above: f32, wall_y: i32, then: &PlayerIntent) -> (u32, u32) {
    let (mut w, r) = floored();
    w.set_block(3, wall_y, 0, block::STONE);
    let anchor = Vec3::new(3.0, wall_y as f32 + 0.5, 0.5);
    let mk = || {
        let mut p = Player::new(Vec3::new(x, 64.0 + above, 0.5));
        p.velocity = Vec3::new(0.0, -TERMINAL, 0.0);
        p.fall_distance = 40.0;
        p
    };
    let (mut p, mut free) = (mk(), mk());
    let mut input = PlayerIntent { grapple_fire: true, jump_held: true, ..Default::default() };
    for i in 0..8 {
        let c = cam_along(anchor - p.eye_pos());
        if !p.on_ground {
            step(&mut p, &input, &c, &w, &r);
        }
        if !free.on_ground {
            step(&mut free, &idle(), &c, &w, &r);
        }
        if i == 0 {
            let rope = p.rope.expect("the hook takes the wall");
            assert_eq!((rope.cell, rope.face), (IVec3::new(3, wall_y, 0), 1), "the west face");
        }
        input = then.clone();
        if p.on_ground && free.on_ground {
            break;
        }
    }
    assert!(p.on_ground && free.on_ground, "both landed: {} {}", p.pos, free.pos);
    (landing_damage(&mut p), landing_damage(&mut free))
}

/// Recheck 2 (high): the closer wall shot, feet at (1.0, 64.2, 0.5). The rope leaves 0.646
/// b/step down (under the old safe-landing threshold), and the floor stops the body on that
/// very step: a step that lands is never a catch, so the lethal fall lands in full. Also one
/// step earlier: a pull that leaves the body still falling fast is no arrest.
#[test]
fn a_closer_side_wall_pull_never_erases_a_lethal_fall() {
    let reel = PlayerIntent { jump_held: true, ..Default::default() };
    for above in [0.2_f32, 0.2 + TERMINAL] {
        let (a, b) = wall_shot(1.0, above, 65, &reel);
        assert!(b >= 20, "from {above}: the control fall is lethal ({b})");
        // Recheck 4: a near-level wall anchor never supports the body; the fall lands whole.
        assert_eq!(a, b, "from {above}: a glancing pull saves nothing");
    }
}

/// Recheck 2 (medium): Codex's case, feet at (0.5, 65.0, 0.5), the wall at (3, 66, 0). Under
/// recheck 3's smooth rule nothing but a real drop ever adds to the bank, so Shift after the
/// pull never adds damage: it keeps the share the pull left and pays out rope (the rope goes
/// slack, so it brakes no more), never worse than no rope at all. Holding no key keeps the rope
/// taut, and its second pull takes a second share, so it may land lighter than Shift: paying out
/// is braking less, as it should be (round 2's `with_shift <= no_key` held only under the cliff
/// rule's erased bank). Shift from a real arrest lands unhurt
/// (`a_genuine_overhead_arrest_takes_no_damage_with_the_rope_on`).
#[test]
fn shift_after_a_wall_pull_never_adds_damage() {
    let shift = PlayerIntent { sneak: true, ..Default::default() };
    let (with_shift, control) = wall_shot(0.5, 1.0, 66, &shift);
    let (no_key, _) = wall_shot(0.5, 1.0, 66, &idle());
    // Recheck 4: the wall anchor is near level, so neither key's rope ever supports the body:
    // all three land the same whole fall.
    assert_eq!((with_shift, no_key), (control, control), "a near-level rope saved something");
}

/// Recheck 2 to 4, the landing step: falling with 40 banked, 0.1 above the floor, under an
/// overhead rope that lets it down 0.15 more. The rope hangs straight up, taut and pulling: it
/// supports the body on that step, landing included (recheck 3's swing), so the fall resets.
/// Grabbing a steep rope just before the floor saves you, as a vine or water would.
#[test]
fn a_supported_landing_step_is_reset() {
    let (mut w, r) = floored();
    w.set_block(0, 80, 0, block::STONE);
    let mut p = falling_onto_the_floor(0.1, 40.0);
    let mut free = falling_onto_the_floor(0.1, 40.0);
    p.velocity.y = -0.25;
    free.velocity.y = -0.25;
    p.rope = Some(rope_down(&p, IVec3::new(0, 80, 0), 0.15));
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    step(&mut free, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!(p.rope.is_some_and(|r| r.taut), "the rope held the body up");
    assert!(p.on_ground && free.on_ground, "both landed on this step");
    let (a, b) = (landing_damage(&mut p), landing_damage(&mut free));
    assert!(b >= 20 && a == 0, "a steep, taut rope on the landing step: {a} vs {b}");
}

// ── Fix round 4 (Codex S8g-1 recheck 3): one smooth rule ───────────────────────────────────

/// Codex recheck 3's swing: from (23.4, 84, 0.5) on a ledge whose west edge is X 23, walk west
/// to the first airborne step, fire at the underside of (0, 86, 0) and hold no key. The swing
/// comes down to the floor (top `floor_top`) taut and slow. Returns the landing damage, the
/// most the rope was taut, and the untethered control's damage.
fn ledge_swing(floor_top: i32) -> (u32, bool, u32) {
    let mut w = World::new();
    for x in -4..=30 {
        for z in -4..=4 {
            w.set_block(x, floor_top - 1, z, block::STONE);
        }
    }
    for x in 23..=27 {
        for z in -2..=2 {
            w.set_block(x, 83, z, block::STONE);
        }
    }
    w.set_block(0, 86, 0, block::STONE);
    let r = BlockRegistry::new();
    let mut p = Player::new(Vec3::new(23.4, 84.0, 0.5));
    p.on_ground = true;
    let west = cam_along(Vec3::NEG_X);
    let walk = PlayerIntent { move_forward: 1.0, ..Default::default() };
    for _ in 0..80 {
        step(&mut p, &walk, &west, &w, &r);
        if !p.on_ground {
            break;
        }
    }
    assert!(!p.on_ground && p.pos.x < 23.3, "walked off the ledge: {}", p.pos);
    let mut free = Player::new(p.pos);
    free.velocity = p.velocity;
    let anchor = Vec3::new(0.5, 86.0, 0.5);
    let fire = PlayerIntent { grapple_fire: true, ..Default::default() };
    let aim = cam_along(anchor - p.eye_pos());
    step(&mut p, &fire, &aim, &w, &r);
    let rope = p.rope.expect("the hook takes the underside of (0, 86, 0)");
    assert_eq!((rope.cell, rope.face), (IVec3::new(0, 86, 0), 3), "the bottom face");
    let mut taut = false;
    for _ in 0..400 {
        if p.on_ground {
            break;
        }
        step(&mut p, &idle(), &west, &w, &r);
        taut |= p.rope.is_some_and(|r| r.taut);
    }
    for _ in 0..400 {
        if free.on_ground {
            break;
        }
        step(&mut free, &idle(), &west, &w, &r);
    }
    assert!(p.on_ground && free.on_ground, "both came down: {} {}", p.pos, free.pos);
    (landing_damage(&mut p), taut, landing_damage(&mut free))
}

/// Recheck 3 (high): a taut swing that touches down slowly takes nothing, whether the floor
/// meets it on a step the rope still pulls (Y 64) or after (one block lower).
#[test]
fn a_taut_swing_that_touches_down_slowly_takes_no_damage() {
    for floor_top in [64, 63] {
        let (hurt, taut, control) = ledge_swing(floor_top);
        assert!(taut, "floor {floor_top}: the rope swung taut");
        assert!(control >= 10, "floor {floor_top}: the control fall hurts ({control})");
        assert_eq!(hurt, 0, "floor {floor_top}: the slow touchdown hurt");
    }
}


// ── Fix round 5 (Codex S8g-1 recheck 4): a steep, taut rope supports the body ──────────────

/// The angle in degrees between the line from the body's centre to the anchor and the vertical,
/// and whether the anchor is above the centre. Worked out here, apart from the engine's rule.
fn rope_angle(p: &Player, rope: &Rope) -> (f32, bool) {
    let d = rope.anchor() - (p.pos + Vec3::Y * 0.9);
    ((d.y.abs() / d.length()).acos().to_degrees(), d.y > 0.0)
}

/// One step, and the fall it banked: was it a reset (the fall went down at all)? A step may only
/// ever add its own drop to the fall, or clear it on a step whose rope was taut, above the centre
/// and within 60 degrees of vertical at the step's start. Returns the fall after the step (the
/// landing's, on the step that lands) and whether it was cleared.
fn checked_step(p: &mut Player, input: &PlayerIntent, c: &Camera, w: &World, r: &BlockRegistry, what: &str) -> (f32, bool) {
    let (prev, pre_y) = (p.fall_distance, p.pos.y);
    let geometry = p.rope.map(|rope| rope_angle(p, &rope));
    step(p, input, c, w, r);
    let fell = if p.on_ground { p.pending_landing.as_ref().map_or(p.fall_distance, |l| l.fall_distance) } else { p.fall_distance };
    let drop = (pre_y - p.pos.y).max(0.0);
    if fell >= prev + drop - 1e-3 {
        return (fell, false);
    }
    let taut = p.rope.is_some_and(|r| r.taut);
    assert!(fell == 0.0, "{what}: the fall went down without a reset: {prev} + {drop} -> {fell}");
    let (angle, above) = geometry.unwrap_or_else(|| panic!("{what}: a reset with no rope"));
    assert!(taut && above && angle <= 60.0 + 0.5, "{what}: a reset on an unsupported step (taut {taut}, above {above}, {angle} deg)");
    (fell, true)
}

/// Codex recheck 4's traces: drop from rest at (0.5, 110, 0.5) towards the floor at Y 64; on the
/// first step below Y 71, fire at the west face of (18, 77, 0); then `keys(step, body)` each step
/// until the body lands. Every step is checked ([`checked_step`]). Returns the landing damage,
/// the untethered control's, and how many steps were supported.
fn recheck4_trace(keys: impl Fn(usize, &Player) -> PlayerIntent) -> (u32, u32, usize) {
    let (mut w, r) = floored();
    w.set_block(18, 77, 0, block::STONE);
    let anchor = Vec3::new(18.0, 77.5, 0.5);
    let mut p = Player::new(Vec3::new(0.5, 110.0, 0.5));
    let mut free = Player::new(Vec3::new(0.5, 110.0, 0.5));
    let c = cam(0.0, 0.0);
    while p.pos.y >= 71.0 {
        step(&mut p, &idle(), &c, &w, &r);
        step(&mut free, &idle(), &c, &w, &r);
    }
    while !free.on_ground {
        step(&mut free, &idle(), &c, &w, &r);
    }
    let mut supported = 0;
    let mut input = PlayerIntent { grapple_fire: true, ..keys(0, &p) };
    for i in 0..200 {
        let aim = cam_along(anchor - p.eye_pos());
        let (_, reset) = checked_step(&mut p, &input, &aim, &w, &r, &format!("step {i}"));
        supported += usize::from(reset);
        if i == 0 {
            let rope = p.rope.expect("the hook takes the wall");
            assert_eq!((rope.cell, rope.face), (IVec3::new(18, 77, 0), 1), "the west face");
        }
        if p.on_ground {
            break;
        }
        input = keys(i + 1, &p);
    }
    assert!(p.on_ground && free.on_ground, "both landed");
    (landing_damage(&mut p), landing_damage(&mut free), supported)
}

/// Recheck 4 (high): repeated shallow pulls from a far, low anchor never shrink the fall. With
/// no key, alternating Space and Shift, and holding Space then letting go just before the
/// floor: every step adds its drop or is a supported reset, and with no supported step the
/// landing is the untethered one.
#[test]
fn repeated_shallow_pulls_never_shrink_a_lethal_fall() {
    let space = PlayerIntent { jump_held: true, ..Default::default() };
    let shift = PlayerIntent { sneak: true, ..Default::default() };
    let cases: [(&str, Box<dyn Fn(usize, &Player) -> PlayerIntent>); 3] = [
        ("no key", Box::new(|_, _| idle())),
        ("Space and Shift in turn", Box::new(move |i, _| if i % 2 == 0 { space.clone() } else { shift.clone() })),
        (
            "Space, then G before the floor",
            Box::new(|_, p: &Player| {
                if p.pos.y < 66.5 && p.rope.is_some() {
                    PlayerIntent { grapple_release: true, ..Default::default() }
                } else {
                    PlayerIntent { jump_held: true, ..Default::default() }
                }
            }),
        ),
    ];
    for (name, keys) in cases {
        let (hurt, control, supported) = recheck4_trace(keys);
        eprintln!("recheck 4 trace, {name}: {hurt} HP (no rope {control}), {supported} supported steps");
        assert!(control >= 40, "{name}: the control fall is lethal ({control})");
        if supported == 0 {
            assert_eq!(hurt, control, "{name}: no step was supported, so the fall lands whole");
        }
        // Recheck 5: the rope to (18, 77, 0) runs clear, so these stay supported near the floor.
        assert!(supported > 0 && hurt == 0, "{name}: the clear, steep rope still supports ({supported} steps, {hurt} HP)");
    }
}

/// A body falling at 0.4 b/step with 40 banked, its centre 6 from the bottom face of (0, 80, 0)
/// at `deg` from the vertical, on a taut rope: one step. Returns the fall after it and the drop.
fn one_step_at(deg: f32) -> (f32, f32) {
    let (mut w, r) = floored();
    w.set_block(0, 80, 0, block::STONE);
    let anchor = Vec3::new(0.5, 80.0, 0.5);
    let t = deg.to_radians();
    let centre = anchor - 6.0 * Vec3::new(t.sin(), t.cos(), 0.0);
    let mut p = Player::new(centre - Vec3::Y * 0.9);
    p.velocity = Vec3::new(0.0, -0.4, 0.0);
    p.fall_distance = 40.0;
    p.rope = Some(rope_down(&p, IVec3::new(0, 80, 0), 0.0));
    let (angle, above) = rope_angle(&p, &p.rope.unwrap());
    assert!(above && (angle - deg).abs() < 0.01, "set up at {deg}: {angle}");
    let pre = p.pos.y;
    step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
    assert!(p.rope.is_some_and(|r| r.taut) && !p.on_ground, "{deg}: taut, in the air");
    (p.fall_distance, (pre - p.pos.y).max(0.0))
}

/// Recheck 4, the one knob: a taut rope 59 degrees from the vertical holds the body (the fall
/// is reset, like a ladder); at 61 it does nothing to the fall at all.
#[test]
fn a_rope_within_sixty_degrees_resets_the_fall_and_beyond_it_does_nothing() {
    let (held, _) = one_step_at(59.0);
    assert_eq!(held, 0.0, "59 degrees supports: the fall is reset");
    let (fell, drop) = one_step_at(61.0);
    assert!((fell - (40.0 + drop)).abs() < 1e-4, "61 degrees does nothing: {fell} vs 40 + {drop}");
    let (straight, _) = one_step_at(0.0);
    assert_eq!(straight, 0.0, "straight up supports");
}

/// Recheck 4: a rope to an anchor level with the body's centre, or below it, gives nothing.
#[test]
fn a_level_or_lower_anchor_gives_nothing() {
    let (mut w, r) = floored();
    // Level: the west face of (3, 71, 0), anchor (3, 71.5, 0.5), the centre at Y 71.5.
    w.set_block(3, 71, 0, block::STONE);
    // Below: the top face of (0, 66, 0), anchor (0.5, 67, 0.5), the body above it, rising.
    w.set_block(0, 66, 0, block::STONE);
    let mut level = Player::new(Vec3::new(0.5, 70.6, 0.5));
    level.velocity = Vec3::new(0.0, -0.4, 0.0);
    level.fall_distance = 40.0;
    let a = Rope { cell: IVec3::new(3, 71, 0), face: 1, length: 0.0, taut: false };
    level.rope = Some(Rope { length: (level.pos + HAND - a.anchor()).length() - 0.05, ..a });
    let mut below = Player::new(Vec3::new(2.5, 70.0, 0.5));
    below.velocity = Vec3::new(0.3, -0.3, 0.0);
    below.fall_distance = 40.0;
    let b = Rope { cell: IVec3::new(0, 66, 0), face: 2, length: 0.0, taut: false };
    below.rope = Some(Rope { length: (below.pos + HAND - b.anchor()).length() - 0.05, ..b });
    // The level case gets one step: falling on, it soon hangs BELOW its wall anchor, swinging
    // in under it, and from there a steep rope is a real support.
    for (name, mut p, steps) in [("level", level, 1), ("below", below, 4)] {
        for i in 0..steps {
            let (fell, reset) = checked_step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r, &format!("{name} {i}"));
            assert!(!reset && fell >= 40.0, "{name} {i}: the fall was reduced to {fell}");
        }
    }
}

/// Recheck 4: a slack rope overhead gives nothing.
#[test]
fn a_slack_rope_gives_nothing() {
    let (mut w, r) = floored();
    w.set_block(0, 80, 0, block::STONE);
    let mut p = falling_onto_the_floor(10.0, 40.0);
    p.rope = Some(rope_down(&p, IVec3::new(0, 80, 0), 3.0));
    let (fell, reset) = checked_step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r, "slack");
    assert!(!reset && fell > 40.0 && p.rope.is_some_and(|r| !r.taut), "slack: {fell}");
}

/// Recheck 4, the rule's geometry: above the centre and within 60 degrees of the vertical line.
#[test]
fn rope_supports_is_above_and_within_sixty_degrees() {
    use crate::physics::rope_hangs_steep as rope_supports;
    let at = |deg: f32, up: f32| {
        let t = deg.to_radians();
        rope_supports(Vec3::ZERO, Vec3::new(t.sin(), up * t.cos(), 0.0) * 6.0)
    };
    assert!(at(0.0, 1.0) && at(59.0, 1.0), "straight up and 59 degrees hold");
    assert!(!at(61.0, 1.0) && !at(90.0, 1.0), "61 degrees and level do not");
    assert!(!at(0.0, -1.0) && !at(30.0, -1.0), "below the centre never holds, however steep");
    assert!(!rope_supports(Vec3::ZERO, Vec3::ZERO), "no rope length, no support");
}

// ── Fix round 6 (Codex S8g-1 recheck 5): a rope must run clear and hang outside the body ───

/// Codex recheck 5: feet at `feet` (just above the stone top at Y 64), terminal speed, 40
/// banked; fire at `face` of `cell` (after placing `blocks`), then fall on until both land.
/// Returns the landing damage and the untethered control's.
fn recheck5_shot(feet: Vec3, blocks: &[(IVec3, crate::block::BlockId)], cell: IVec3, face: u8) -> (u32, u32) {
    let (mut w, r) = floored();
    for &(c, b) in blocks {
        w.set_block(c.x, c.y, c.z, b);
    }
    let anchor = Rope { cell, face, length: 0.0, taut: false }.anchor();
    let mk = || {
        let mut p = Player::new(feet);
        p.velocity = Vec3::new(0.0, -TERMINAL, 0.0);
        p.fall_distance = 40.0;
        p
    };
    let (mut p, mut free) = (mk(), mk());
    let aim = cam_along(anchor - p.eye_pos());
    step(&mut p, &PlayerIntent { grapple_fire: true, ..Default::default() }, &aim, &w, &r);
    let rope = p.rope.expect("the hook takes the block");
    assert_eq!((rope.cell, rope.face), (cell, face), "the intended face");
    for _ in 0..8 {
        if p.on_ground {
            break;
        }
        step(&mut p, &idle(), &aim, &w, &r);
    }
    for _ in 0..8 {
        if free.on_ground {
            break;
        }
        step(&mut free, &idle(), &aim, &w, &r);
    }
    assert!(p.on_ground && free.on_ground, "both landed");
    (landing_damage(&mut p), landing_damage(&mut free))
}

/// Recheck 5 (high): a rope that passes through stone supports nothing. The eye ray to the
/// underside of (2, 71, 0) clears the stone at (1, 66, 0); the rope from the hand runs through it.
#[test]
fn a_rope_through_a_wall_never_supports() {
    let stone = [(IVec3::new(2, 71, 0), block::STONE), (IVec3::new(1, 66, 0), block::STONE)];
    let (hurt, control) = recheck5_shot(Vec3::new(0.48, 64.06, 0.5), &stone, IVec3::new(2, 71, 0), 3);
    assert!(control >= 20, "the control fall is lethal ({control})");
    assert_eq!(hurt, control, "a rope through stone saved the fall");
}

/// Recheck 5 (high): an anchor inside the player's own hitbox supports nothing. The west face
/// of a lone glass pane at (1, 65, 0), anchor (1, 65.5, 0.5), feet at (0.8, 64.05, 0.5).
#[test]
fn an_anchor_inside_the_body_never_supports() {
    let pane = [(IVec3::new(1, 65, 0), block::GLASS_PANE)];
    let (hurt, control) = recheck5_shot(Vec3::new(0.8, 64.05, 0.5), &pane, IVec3::new(1, 65, 0), 1);
    assert!(control >= 20, "the control fall is lethal ({control})");
    assert_eq!(hurt, control, "an anchor inside the body saved the fall");
}

// ── Fix round 7 (Codex S8g-1 recheck 6): the clearance walk sees shapes, not cells ──────────

/// Recheck 6 (high): a rope through the EMPTY side of a lone cobblestone wall's cell is clear.
/// Round 6's stone fixture with the wall at (1, 66, 0) in place of the stone, feet at
/// (0.48, 64.06, 0.03): the rope crosses the cell below Z 0.21, the post starts at Z 0.25.
#[test]
fn a_rope_past_a_wall_post_through_its_empty_side_supports() {
    let wall = [(IVec3::new(2, 71, 0), block::STONE), (IVec3::new(1, 66, 0), block::COBBLESTONE_WALL)];
    let (hurt, control) = recheck5_shot(Vec3::new(0.48, 64.06, 0.03), &wall, IVec3::new(2, 71, 0), 3);
    assert!(control >= 20, "the control fall is lethal ({control})");
    assert_eq!(hurt, 0, "a clear, steep rope beside a wall post saved nothing");
}

/// Recheck 6, the control: a rope straight up through the wall's post supports nothing, and
/// the same rope with no wall does. Feet at (1.5, 64.06, 0.5) under the bottom face of
/// (1, 71, 0), terminal speed, 40 banked, a rope with 0.1 of slack.
#[test]
fn a_rope_through_a_wall_post_never_supports() {
    let fall = |with_wall: bool| {
        let (mut w, r) = floored();
        w.set_block(1, 71, 0, block::STONE);
        if with_wall {
            w.set_block(1, 66, 0, block::COBBLESTONE_WALL);
        }
        let mut p = Player::new(Vec3::new(1.5, 64.06, 0.5));
        p.velocity = Vec3::new(0.0, -TERMINAL, 0.0);
        p.fall_distance = 40.0;
        // 0.1 of slack: it reaches the floor (0.06 below) on the step the rope pulls.
        p.rope = Some(rope_down(&p, IVec3::new(1, 71, 0), 0.1));
        for _ in 0..4 {
            if p.on_ground {
                break;
            }
            step(&mut p, &idle(), &cam(0.0, 0.0), &w, &r);
        }
        assert!(p.on_ground, "landed");
        landing_damage(&mut p)
    };
    assert_eq!(fall(false), 0, "the open rope supports");
    assert!(fall(true) >= 20, "a rope through the wall's post saved the fall");
}
