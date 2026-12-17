//! Tier 3 S8g-2 step 3 — the joined seat's rope in prediction (plan `s8g2-plan-final.md` §3.1,
//! §3.2 client half, §6, §7 client half): the release fence, the body epoch fence, whole-body
//! agreement with the `own_body` echo, the synthetic base, the gap rule, missing terrain, the
//! unsent fire, and the fire wait after a local transition.

use super::*;
use crate::block;
use crate::grapple::Rope;
use crate::protocol::OwnBody;
use glam::IVec3;

/// A stone floor at y = 63 over `-8..=8` (feet at y = 64) and a stone ceiling at y = 72.
fn hall() -> World {
    let mut world = World::new();
    for x in -8..=8 {
        for z in -8..=8 {
            world.set_block(x, 63, z, block::STONE);
            world.set_block(x, 72, z, block::STONE);
        }
    }
    world
}

/// Looking straight up (the ceiling).
const UP: f32 = 1.5;

fn input(seq: u64, fire: bool, release: bool) -> InputPacket {
    InputPacket { tick: seq, pitch: UP, health: 20.0, grapple_fire: fire, grapple_release: release, ..Default::default() }
}

fn walk_input(seq: u64) -> InputPacket {
    InputPacket { tick: seq, move_forward: 1.0, health: 20.0, ..Default::default() }
}

/// The live step a joined seat takes, then the record (`network_send_input`).
fn step_and_record(pred: &mut OwnPrediction, body: &mut Player, world: &World, pkt: &InputPacket) {
    let mut intent = PlayerIntent::from_input_packet(pkt);
    intent.grapple_fire = false;
    let intent = live_step_intent(&intent, pkt.grapple_fire, true);
    let mut cam = crate::camera::Camera::new(body.pos, 1.0);
    cam.yaw = pkt.yaw;
    cam.pitch = pkt.pitch;
    body.tick(&intent, &cam, world, &BlockRegistry::new(), PlayMode::Survival);
    pred.record(pkt.tick, pkt, body);
}

/// A copy of `p`'s body state (`Player` is not `Clone`).
fn copy(p: &Player) -> Player {
    let mut q = Player::new(p.pos);
    BodyState::of(p).apply_to(&mut q);
    q
}

fn standing() -> Player {
    let mut p = Player::new(Vec3::new(0.5, 64.0, 0.5));
    p.on_ground = true;
    p
}

/// The echo of `body` (what a server whose body is exactly this sends).
fn echo_of(body: &Player, epoch: u32, epoch_from: u64) -> OwnBody {
    OwnBody {
        epoch,
        epoch_from,
        velocity: body.velocity.to_array(),
        on_ground: body.on_ground,
        flying: body.flying,
        in_water: body.in_water,
        rope: body.rope.as_ref().map(crate::rope_wire::to_wire),
    }
}

fn reconcile(pred: &mut OwnPrediction, acked: u64, pos: Vec3, echo: &OwnBody, body: &mut Player, world: &World) -> Reconciled {
    pred.reconcile_with(acked, pos, Some(echo), body, world, &BlockRegistry::new(), PlayMode::Survival)
}

/// A hooked seat: input 1 fires at the ceiling, inputs 2..=n idle. Returns the body and the
/// server's copy of the body after input 1.
fn hooked(pred: &mut OwnPrediction, world: &World, n: u64) -> (Player, Player) {
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    step_and_record(pred, &mut body, world, &input(1, true, false));
    assert!(body.rope.is_some(), "the ceiling is hooked");
    let after_one = copy(&body);
    for seq in 2..=n {
        step_and_record(pred, &mut body, world, &input(seq, false, false));
    }
    (body, after_one)
}

// ── §3.1 the release fence ────────────────────────────────────────────────────────────

#[test]
fn release_fence_cuts_after_replay() {
    let world = hall();
    // Control: no let-go. A rebase on the server's rope (nudged, so it rebases) keeps it.
    let mut pred = OwnPrediction::new();
    let (mut body, server) = hooked(&mut pred, &world, 3);
    let nudge = Vec3::new(0.01, 0.0, 0.0);
    let r = reconcile(&mut pred, 1, server.pos + nudge, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(matches!(r, Reconciled::Smoothed { .. }), "{r:?}");
    assert!(body.rope.is_some(), "control: the rebased, replayed body keeps the rope");

    // Let go here; the server's echo, built before it hears the release, brings the rope back
    // in the rebase, and the fence cuts it after the replay.
    let mut pred = OwnPrediction::new();
    let (mut body, server) = hooked(&mut pred, &world, 3);
    body.cut_rope();
    pred.let_go();
    assert!(pred.release_unsent());
    let r = reconcile(&mut pred, 1, server.pos + nudge, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(matches!(r, Reconciled::Smoothed { .. }), "{r:?}");
    assert!(body.rope.is_none(), "unsent let-go: cut after the replay");
    // The next input carries it: Sent(4). Still cut while unacknowledged.
    assert!(!pred.sent_edges(Some(4), false, true));
    assert_eq!(pred.release(), ReleaseFence::Sent(4));
    let r = reconcile(&mut pred, 2, server.pos + nudge * 2.0, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(!matches!(r, Reconciled::Agreed), "{r:?}");
    assert!(body.rope.is_none(), "sent, not yet acknowledged: still cut");
    // Acknowledged: the fence ends.
    let mut free = copy(&server);
    free.rope = None;
    reconcile(&mut pred, 4, free.pos, &echo_of(&free, 0, 0), &mut body, &world);
    assert_eq!(pred.release(), ReleaseFence::Clear);
}

/// Review M4 (steps 3-4) — release, then G again while the release's acknowledgement is in
/// flight. An older echo that needs a correction replays the release (input 3) and then the new
/// fire (input 5) in order: the fence `Sent(3)` cuts only what came before input 3, never the
/// rope input 5 hooked, which the server keeps.
#[test]
fn an_older_release_fence_never_cuts_a_newer_catch_after_replay() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let (mut body, server) = hooked(&mut pred, &world, 2);
    // G lets go: input 3 carries the release.
    body.cut_rope();
    pred.let_go();
    step_and_record(&mut pred, &mut body, &world, &input(3, false, true));
    assert!(!pred.sent_edges(Some(3), false, true));
    assert_eq!(pred.release(), ReleaseFence::Sent(3));
    step_and_record(&mut pred, &mut body, &world, &input(4, false, false));
    // G again: input 5 fires.
    step_and_record(&mut pred, &mut body, &world, &input(5, true, false));
    let caught = body.rope.expect("hooked again");
    step_and_record(&mut pred, &mut body, &world, &input(6, false, false));
    // An echo of input 1 (built before the release), nudged so it corrects.
    let r = reconcile(&mut pred, 1, server.pos + Vec3::new(0.01, 0.0, 0.0), &echo_of(&server, 0, 0), &mut body, &world);
    assert!(!matches!(r, Reconciled::Agreed), "{r:?}");
    assert_eq!(pred.release(), ReleaseFence::Sent(3), "not yet acknowledged");
    assert_eq!(body.rope.map(|r| r.cell), Some(caught.cell), "the newer catch survives the replay");
    // Control: with no fire after the release, the same echo leaves no rope.
    let mut pred = OwnPrediction::new();
    let (mut body, server) = hooked(&mut pred, &world, 2);
    body.cut_rope();
    pred.let_go();
    step_and_record(&mut pred, &mut body, &world, &input(3, false, true));
    pred.sent_edges(Some(3), false, true);
    step_and_record(&mut pred, &mut body, &world, &input(4, false, false));
    reconcile(&mut pred, 1, server.pos + Vec3::new(0.01, 0.0, 0.0), &echo_of(&server, 0, 0), &mut body, &world);
    assert!(body.rope.is_none(), "control: the release holds through the replay");
}

// ── §3.2 the body epoch fence ─────────────────────────────────────────────────────────

/// Plan §3.2 — a new body epoch snaps to the echo and drops what the inputs authored before it
/// meant for the old body: their fire never replays (the server cleared it at the fence), their movement does (the
/// server still steps them), so the prediction keeps agreeing with the server.
#[test]
fn epoch_change_drops_pre_fence_inputs_and_snaps() {
    let world = hall();
    let reg = BlockRegistry::new();
    for acked in [3u64, 2] {
        let mut pred = OwnPrediction::new();
        let mut body = standing();
        pred.hear_epoch(&echo_of(&body, 0, 0));
        for seq in 1..=5 {
            // Input 3 also fires (at the ceiling): authored for the old body.
            let mut pkt = walk_input(seq);
            if seq == 3 {
                pkt.grapple_fire = true;
                pkt.pitch = UP;
            }
            step_and_record(&mut pred, &mut body, &world, &pkt);
        }
        pred.let_go();
        // The server respawned the body elsewhere after receiving input 3: epoch 1 from input 4.
        let mut respawned = Player::new(Vec3::new(-5.5, 64.0, -5.5));
        respawned.on_ground = true;
        let r = reconcile(&mut pred, acked, respawned.pos, &echo_of(&respawned, 1, 4), &mut body, &world);
        assert!(matches!(r, Reconciled::Snapped { .. }), "ack {acked}: a new epoch snaps: {r:?}");
        assert_eq!(pred.epoch(), 1);
        assert_eq!(pred.release(), ReleaseFence::Clear, "the server's transition took the rope");
        assert!(pred.sent.iter().filter(|s| s.seq < 4).all(|s| !s.intent.grapple_fire), "no old fire held");
        // The server steps every input after the acknowledgement on the new body, the old
        // fire cleared: so does the replay.
        let mut expected = copy(&respawned);
        for seq in acked + 1..=5 {
            let mut pkt = walk_input(seq);
            if seq == 3 {
                pkt.pitch = UP;
            }
            let mut cam = crate::camera::Camera::new(expected.pos, 1.0);
            cam.pitch = pkt.pitch;
            let mut intent = PlayerIntent::from_input_packet(&pkt);
            intent.terrain_unknown_holds = true;
            expected.tick(&intent, &cam, &world, &reg, PlayMode::Survival);
        }
        assert!((body.pos - expected.pos).length() < 1e-5, "ack {acked}: {} vs {}", body.pos, expected.pos);
        assert!(body.rope.is_none(), "ack {acked}: the old fire never hooks the new body");
    }
}

/// Review M3 (steps 3-4) — a late input: the server fenced the body when input 3 was the last
/// it had received (`epoch_from` 4), and input 4, authored for the old body with a fire, arrived
/// after. The server's intake strips that fire (`grapple::shot_for_body`) and still steps the
/// input's movement. The replay does the same: no hook from the new body, the walk kept.
#[test]
fn a_late_input_above_epoch_from_authored_for_the_old_body_never_fires_in_replay() {
    let world = hall();
    let reg = BlockRegistry::new();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    for seq in 1..=6 {
        let mut pkt = walk_input(seq);
        pkt.body_epoch = 0;
        if seq == 4 {
            pkt.grapple_fire = true;
            pkt.pitch = UP;
        }
        step_and_record(&mut pred, &mut body, &world, &pkt);
    }
    // Inputs sent after the new epoch is heard are authored for it: a control fire at 7.
    let mut respawned = Player::new(Vec3::new(-5.5, 64.0, -5.5));
    respawned.on_ground = true;
    let echo = echo_of(&respawned, 1, 4);
    let r = reconcile(&mut pred, 3, respawned.pos, &echo, &mut body, &world);
    assert!(matches!(r, Reconciled::Snapped { .. }), "{r:?}");
    assert!(body.rope.is_none(), "the stripped late fire never hooks the new body");
    let fires: Vec<_> = pred.sent.iter().filter(|s| s.seq > 3).map(|s| (s.seq, s.intent.grapple_fire)).collect();
    assert_eq!(fires, vec![(4, false), (5, false), (6, false)], "input 4's fire is stripped, as the host's intake does");
    // Its movement replays as the server steps it.
    let mut expected = copy(&respawned);
    for seq in 4..=6 {
        let mut pkt = walk_input(seq);
        if seq == 4 {
            pkt.pitch = UP;
        }
        let mut cam = crate::camera::Camera::new(expected.pos, 1.0);
        cam.pitch = pkt.pitch;
        let mut intent = PlayerIntent::from_input_packet(&pkt);
        intent.grapple_fire = false;
        intent.terrain_unknown_holds = true;
        expected.tick(&intent, &cam, &world, &reg, PlayMode::Survival);
    }
    assert!((body.pos - expected.pos).length() < 1e-5, "{} vs {}", body.pos, expected.pos);
    // Control: a fire authored for the new epoch (input 7) is kept.
    let mut pkt = input(7, true, false);
    pkt.body_epoch = pred.epoch();
    step_and_record(&mut pred, &mut body, &world, &pkt);
    assert!(pred.sent.back().is_some_and(|s| s.seq == 7 && s.intent.grapple_fire));
    pred.hear_epoch(&echo);
    assert!(pred.sent.back().is_some_and(|s| s.intent.grapple_fire), "the same epoch heard again keeps it");
}

/// A transition seen while seated is heard without a reconcile (`hear_epoch`).
#[test]
fn an_epoch_heard_seated_fences_the_old_inputs() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 3, 0));
    for seq in 1..=4 {
        let mut pkt = input(seq, true, false);
        pkt.body_epoch = 3;
        step_and_record(&mut pred, &mut body, &world, &pkt);
    }
    assert!(pred.hear_epoch(&echo_of(&body, 4, 3)));
    // Inputs 1 and 2 were received before the fence; 3 and 4 after it, still authored for epoch 3,
    // so the server's intake stripped theirs (review M3): no fire is held.
    let fires: Vec<_> = pred.sent.iter().map(|s| (s.seq, s.intent.grapple_fire)).collect();
    assert_eq!(fires, vec![(1, false), (2, false), (3, false), (4, false)]);
    // One authored for the new body keeps its fire.
    let mut pkt = input(5, true, false);
    pkt.body_epoch = 4;
    step_and_record(&mut pred, &mut body, &world, &pkt);
    assert!(!pred.hear_epoch(&echo_of(&body, 4, 3)), "the same epoch again is no change");
    assert!(pred.sent.back().is_some_and(|s| s.seq == 5 && s.intent.grapple_fire));
}

// ── §6 base, gaps, missing terrain ────────────────────────────────────────────────────

#[test]
fn repeated_ack_zero_snapshot_adopts_once() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    let mut server = standing();
    server.pos = Vec3::new(2.5, 64.0, 0.5);
    let echo = echo_of(&server, 0, 0);
    assert!(matches!(reconcile(&mut pred, 0, server.pos, &echo, &mut body, &world), Reconciled::Snapped { .. }));
    assert_eq!(body.pos, server.pos, "adopted");
    assert_eq!(reconcile(&mut pred, 0, server.pos, &echo, &mut body, &world), Reconciled::Agreed, "once");
    // Position only (no echo), ack 0 still skips as before.
    assert_eq!(
        pred.reconcile(0, server.pos, &mut body, &world, &BlockRegistry::new(), PlayMode::Survival),
        Reconciled::Skipped
    );
}

#[test]
fn aged_out_record_adopts_once() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    for seq in 1..=(HISTORY_CAP as u64 + 10) {
        step_and_record(&mut pred, &mut body, &world, &input(seq, false, false));
    }
    let server = standing();
    let echo = echo_of(&server, 0, 0);
    let r = reconcile(&mut pred, 5, server.pos, &echo, &mut body, &world);
    assert!(matches!(r, Reconciled::Snapped { .. }), "aged out: adopted: {r:?}");
    assert_eq!(body.pos, server.pos, "without replay (the held run does not start at 6)");
    assert_eq!(reconcile(&mut pred, 5, server.pos, &echo, &mut body, &world), Reconciled::Agreed, "once");
}

#[test]
fn gap_after_ack_adopts_without_replay() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    for seq in [1u64, 2, 4, 5] {
        step_and_record(&mut pred, &mut body, &world, &walk_input(seq));
    }
    let mut server = standing();
    server.pos.x += 0.3;
    let r = reconcile(&mut pred, 2, server.pos, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(matches!(r, Reconciled::Snapped { .. }), "{r:?}");
    assert_eq!(body.pos, server.pos, "no replay across the gap");
}

#[test]
fn server_cut_without_new_ack_rebases_once() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let (mut body, server) = hooked(&mut pred, &world, 3);
    let mut cut = copy(&server);
    cut.rope = None;
    let echo = echo_of(&cut, 0, 0);
    let r = reconcile(&mut pred, 1, cut.pos, &echo, &mut body, &world);
    assert!(!matches!(r, Reconciled::Agreed), "the rope differs: a rebase");
    assert!(body.rope.is_none(), "the server's cut holds through the replay");
    assert_eq!(reconcile(&mut pred, 1, cut.pos, &echo, &mut body, &world), Reconciled::Agreed, "once");
}

/// The server refused the fire (no hook in its copy): its echo has no rope and the uncaught
/// velocity; the client's predicted rope and the velocity the rope gave never come back.
#[test]
fn refused_fire_old_rope_and_velocity_never_reappear() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    // In the air, so the rope pulls: the predicted velocity differs from the free fall.
    body.pos.y = 68.0;
    body.on_ground = false;
    let mut server = copy(&body);
    step_and_record(&mut pred, &mut body, &world, &input(1, true, false));
    assert!(body.rope.is_some());
    let cam = crate::camera::Camera::new(server.pos, 1.0);
    server.tick(&PlayerIntent::from_input_packet(&input(1, false, false)), &cam, &world, &BlockRegistry::new(), PlayMode::Survival);
    for seq in 2..=4 {
        step_and_record(&mut pred, &mut body, &world, &input(seq, false, false));
    }
    let r = reconcile(&mut pred, 1, server.pos, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(!matches!(r, Reconciled::Agreed));
    assert!(body.rope.is_none(), "no rope");
    let mut free = copy(&server);
    for seq in 2..=4 {
        let cam = crate::camera::Camera::new(free.pos, 1.0);
        free.tick(&PlayerIntent::from_input_packet(&input(seq, false, false)), &cam, &world, &BlockRegistry::new(), PlayMode::Survival);
    }
    assert!((body.velocity - free.velocity).length() < 1e-6, "the free fall's velocity");
}

/// An anchor in a column this client does not hold is held through the replay (the server is
/// the judge), and the column arriving with no new acknowledgement changes nothing.
#[test]
fn chunk_arrival_without_fresh_ack_with_inputs_in_flight_keeps_the_server_catch() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    body.pos.y = 66.0;
    body.on_ground = false;
    pred.hear_epoch(&echo_of(&body, 0, 0));
    for seq in 1..=3 {
        step_and_record(&mut pred, &mut body, &world, &input(seq, false, false));
    }
    // The server caught us on an anchor in column (1, 0), which this client has not loaded.
    let mut server = Player::new(Vec3::new(0.5, 66.0, 0.5));
    let mut rope = Rope { cell: IVec3::new(20, 70, 0), face: 3, length: 1.0, taut: false };
    rope.length = (rope.anchor() - (server.pos + crate::grapple::HAND)).length() + 0.5;
    server.rope = Some(rope);
    let echo = echo_of(&server, 0, 0);
    let r = reconcile(&mut pred, 1, server.pos, &echo, &mut body, &world);
    assert!(!matches!(r, Reconciled::Agreed));
    assert!(body.rope.is_some(), "held through the replay: the column is unknown here");
    // An authority's step (no switch) lets such a rope go: the control.
    let mut authority = copy(&server);
    let cam = crate::camera::Camera::new(authority.pos, 1.0);
    authority.tick(&PlayerIntent::default(), &cam, &world, &BlockRegistry::new(), PlayMode::Survival);
    assert!(authority.rope.is_none());
    // The column arrives: the same acknowledgement again agrees, the rope never dropped.
    let mut world = world;
    world.set_block(20, 70, 0, block::STONE);
    assert_eq!(reconcile(&mut pred, 1, server.pos, &echo, &mut body, &world), Reconciled::Agreed);
    assert!(body.rope.is_some());
}

/// Review M1 (steps 3-4) — after the replay holds a server catch on an anchor this client does
/// not hold, the NEXT live step (`live_step_intent`, as `game_loop` builds it) holds it too. An
/// authority's step (not a joined seat) lets it go: the control.
#[test]
fn the_next_live_joined_step_keeps_a_server_catch_on_an_unstreamed_anchor() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    body.pos.y = 66.0;
    body.on_ground = false;
    pred.hear_epoch(&echo_of(&body, 0, 0));
    for seq in 1..=3 {
        step_and_record(&mut pred, &mut body, &world, &input(seq, false, false));
    }
    let mut server = Player::new(Vec3::new(0.5, 66.0, 0.5));
    let mut rope = Rope { cell: IVec3::new(20, 70, 0), face: 3, length: 1.0, taut: false };
    rope.length = (rope.anchor() - (server.pos + crate::grapple::HAND)).length() + 0.5;
    server.rope = Some(rope);
    reconcile(&mut pred, 1, server.pos, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(body.rope.is_some(), "held through the replay");
    let mut authority = copy(&body);
    let cam = crate::camera::Camera::new(body.pos, 1.0);
    let idle = PlayerIntent::default();
    body.tick(&live_step_intent(&idle, false, true), &cam, &world, &BlockRegistry::new(), PlayMode::Survival);
    assert_eq!(body.rope.map(|r| r.cell), Some(rope.cell), "the next live joined step keeps it");
    authority.tick(&live_step_intent(&idle, false, false), &cam, &world, &BlockRegistry::new(), PlayMode::Survival);
    assert!(authority.rope.is_none(), "control: a step that is not a joined seat's lets it go");
}

/// Review minor (steps 3-4) — a dismount obeys the gap rule and keeps the echoed body. After a
/// long acknowledgement stall while riding, the first unseated update acknowledges an input
/// before the oldest one still held: the body adopts the echo (its velocity and footing, not a
/// pose settled here) without replaying across the gap, and the same update again agrees.
#[test]
fn a_dismount_across_a_gap_adopts_the_echo_without_replay() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    pred.seated(0);
    for seq in 10..=12 {
        step_and_record(&mut pred, &mut body, &world, &walk_input(seq));
    }
    // Set down in the air, falling (the server's own settle found no floor under the mount).
    let mut server = Player::new(Vec3::new(3.5, 67.0, 0.5));
    server.velocity = Vec3::new(0.05, -0.2, 0.0);
    let echo = echo_of(&server, 1, 6);
    let r = reconcile(&mut pred, 5, server.pos, &echo, &mut body, &world);
    assert!(matches!(r, Reconciled::Snapped { .. }), "{r:?}");
    assert_eq!(body.pos, server.pos, "no replay across the gap");
    assert_eq!(body.velocity, server.velocity, "the echoed velocity, not a settled pose");
    assert!(!body.on_ground);
    assert_eq!(reconcile(&mut pred, 5, server.pos, &echo, &mut body, &world), Reconciled::Agreed, "once");
}

/// The contiguous dismount: the replay starts from the echoed body (its velocity), as the server
/// steps the inputs after the acknowledgement from it.
#[test]
fn a_contiguous_dismount_replays_from_the_echoed_body() {
    let world = hall();
    let reg = BlockRegistry::new();
    let mut pred = OwnPrediction::new();
    let mut body = standing();
    pred.hear_epoch(&echo_of(&body, 0, 0));
    pred.seated(0);
    for seq in 1..=3 {
        step_and_record(&mut pred, &mut body, &world, &walk_input(seq));
    }
    let mut server = Player::new(Vec3::new(3.5, 67.0, 0.5));
    server.velocity = Vec3::new(0.05, -0.2, 0.0);
    let echo = echo_of(&server, 1, 2);
    reconcile(&mut pred, 1, server.pos, &echo, &mut body, &world);
    let mut expected = copy(&server);
    for seq in 2..=3 {
        let cam = crate::camera::Camera::new(expected.pos, 1.0);
        let mut intent = PlayerIntent::from_input_packet(&walk_input(seq));
        intent.terrain_unknown_holds = true;
        expected.tick(&intent, &cam, &world, &reg, PlayMode::Survival);
    }
    assert!((body.pos - expected.pos).length() < 1e-5, "{} vs {}", body.pos, expected.pos);
    assert!((body.velocity - expected.velocity).length() < 1e-5);
}

// ── §7 client half ────────────────────────────────────────────────────────────────────

#[test]
fn release_then_refused_fire_leaves_no_rope() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let (mut body, _) = hooked(&mut pred, &world, 2);
    // G lets go, the next G fires again: both edges ride input 3 (release first).
    body.cut_rope();
    pred.let_go();
    step_and_record(&mut pred, &mut body, &world, &input(3, true, true));
    assert!(body.rope.is_some(), "predicted: hooked again");
    assert!(!pred.sent_edges(Some(3), true, true));
    // The server let go and refused the fire.
    let mut server = standing();
    server.rope = None;
    reconcile(&mut pred, 3, server.pos, &echo_of(&server, 0, 0), &mut body, &world);
    assert!(body.rope.is_none());
    assert_eq!(pred.release(), ReleaseFence::Clear);
}

#[test]
fn release_then_unsent_fire_leaves_no_rope() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let (mut body, server) = hooked(&mut pred, &world, 2);
    body.cut_rope();
    pred.let_go();
    let mut intent = PlayerIntent::from_input_packet(&input(3, true, true));
    intent.terrain_unknown_holds = true;
    let mut cam = crate::camera::Camera::new(body.pos, 1.0);
    cam.pitch = UP;
    body.tick(&intent, &cam, &world, &BlockRegistry::new(), PlayMode::Survival);
    assert!(body.rope.is_some());
    // Not sent: the fire is undone; the release stays owed.
    assert!(pred.sent_edges(None, true, true), "undo the fire");
    body.cut_rope();
    assert!(pred.release_unsent());
    // The server still holds the rope from input 1: a rebase brings it back, the fence cuts it.
    let r = reconcile(&mut pred, 1, server.pos + Vec3::new(0.01, 0.0, 0.0), &echo_of(&server, 0, 0), &mut body, &world);
    assert!(!matches!(r, Reconciled::Agreed));
    assert!(body.rope.is_none());
}

// ── the fire wait after a local transition (recheck major) ───────────────────────────

#[test]
fn a_fire_waits_for_the_new_body_then_goes() {
    let mut pred = OwnPrediction::new();
    let body = standing();
    pred.hear_epoch(&echo_of(&body, 2, 0));
    assert!(!pred.hold_fire(), "nothing to wait for");
    pred.await_new_body(2);
    for _ in 0..3 {
        assert!(pred.hold_fire(), "the old body: wait");
        pred.tick_fire_hold();
    }
    pred.hear_epoch(&echo_of(&body, 3, 9));
    assert!(!pred.hold_fire(), "the new body is heard: go");
    pred.tick_fire_hold();
    assert!(!pred.hold_fire());
}

/// Review M2 (steps 3-4) — the wait armed by the Respawn request: for the epoch after the one
/// heard; and when the death's own epoch is not heard yet (its wait still running), for the one
/// after that (death, then respawn).
#[test]
fn a_respawn_request_waits_for_the_respawned_epoch() {
    let mut pred = OwnPrediction::new();
    let body = standing();
    pred.hear_epoch(&echo_of(&body, 5, 0));
    pred.respawn_sent();
    assert!(pred.hold_fire(), "the death's epoch heard: wait for the respawn's");
    pred.hear_epoch(&echo_of(&body, 6, 9));
    assert!(!pred.hold_fire(), "the respawned body is heard: go");
    // The death's epoch not heard yet: the death's wait runs, then the request.
    let mut pred = OwnPrediction::new();
    pred.hear_epoch(&echo_of(&body, 5, 0));
    pred.await_new_body(5);
    pred.respawn_sent();
    pred.hear_epoch(&echo_of(&body, 6, 9));
    assert!(pred.hold_fire(), "the death's epoch is not the respawned body's");
    pred.hear_epoch(&echo_of(&body, 7, 12));
    assert!(!pred.hold_fire());
    // A later arm for an older epoch never shortens a running wait.
    let mut pred = OwnPrediction::new();
    pred.hear_epoch(&echo_of(&body, 5, 0));
    pred.respawn_sent();
    pred.await_new_body(4);
    assert!(pred.hold_fire());
}

#[test]
fn a_fire_wait_is_bounded() {
    let mut pred = OwnPrediction::new();
    pred.hear_epoch(&echo_of(&standing(), 2, 0));
    pred.await_new_body(2);
    let mut held = 0;
    while pred.hold_fire() {
        held += 1;
        pred.tick_fire_hold();
        assert!(held <= FIRE_HOLD_STEPS, "bounded");
    }
    assert_eq!(held, FIRE_HOLD_STEPS, "then the press goes out for the epoch heard by then");
}

/// F1/F3 — a new connection starts with nothing from the last
/// (`GameState::fresh_connection_rope_state` resets the prediction and the peer view): no
/// epoch, release fence, fire wait, base or peer rope. A rejoin never carries an old epoch.
#[test]
fn connection_replacement_clears_release_epoch_base_and_peer_list() {
    let world = hall();
    let mut pred = OwnPrediction::new();
    let (_, _) = hooked(&mut pred, &world, 2);
    pred.hear_epoch(&echo_of(&standing(), 2, 0));
    pred.let_go();
    pred.await_new_body(2);
    let mut peers = crate::rope_wire::PeerRopeView::default();
    peers.apply(crate::rope_wire::PeerIntake::List(vec![crate::protocol::PeerRope { index: 1, cell: [0, 72, 0], face: 3 }]));
    // The production helper (`GameState::fresh_connection_rope_state` is a call to it).
    let mut let_go = true;
    fresh_connection(&mut pred, &mut peers, Some(&mut let_go));
    assert!(!let_go, "no let-go owed from the last session");
    assert_eq!(pred.epoch(), 0, "a rejoin never carries an old epoch");
    assert_eq!(pred.release(), ReleaseFence::Clear);
    assert!(!pred.hold_fire());
    assert_eq!(pred.held(), 0);
    assert!(peers.entries().is_empty());
    // The new server's first echo is heard as the start, not as a change: no snap, no fence.
    assert!(!pred.hear_epoch(&echo_of(&standing(), 0, 0)));
}

/// Plan §6.5 — support only writes the fall. A block on the server only, between the hand and
/// the anchor but off the body's path, makes the server's support walk fail: every step the two
/// bodies agree (position, velocity, flags, rope: no correction), and only the landing differs —
/// the server's lands damage (its health is the server's), the client's would not.
#[test]
fn support_only_disagreement_with_identical_collision_moves_nothing_server_lands_damage() {
    let shaft = || {
        let mut w = World::new();
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_block(x, 63, z, block::STONE);
            }
        }
        w.set_block(0, 90, 0, block::STONE);
        w
    };
    let client_world = shaft();
    let mut server_world = shaft();
    server_world.set_block(0, 80, 0, block::STONE); // on the rope's line, above the body
    let reg = BlockRegistry::new();
    let start = Player::new(Vec3::new(0.5, 70.0, 0.5));
    let mut rope = Rope { cell: IVec3::new(0, 90, 0), face: 3, length: 0.0, taut: false };
    rope.length = (start.pos + crate::grapple::HAND - rope.anchor()).length();
    let (mut client, mut server) = (copy(&start), copy(&start));
    client.rope = Some(rope);
    server.rope = Some(rope);
    let shift = PlayerIntent { sneak: true, terrain_unknown_holds: true, ..Default::default() };
    let cam = crate::camera::Camera::new(Vec3::ZERO, 1.0);
    let damage = |p: &mut Player| {
        p.pending_landing.take().map_or(0, |l| {
            crate::survival::fall_damage(l.fall_distance, l.landing_block, crate::survival::FallFlags::default())
        })
    };
    let (mut client_hurt, mut server_hurt) = (None, None);
    for n in 0..400 {
        client.tick(&shift, &cam, &client_world, &reg, PlayMode::Survival);
        server.tick(&PlayerIntent { terrain_unknown_holds: false, ..shift.clone() }, &cam, &server_world, &reg, PlayMode::Survival);
        assert!(BodyState::of(&client).agrees(&BodyState::of(&server)), "step {n}: the bodies agree");
        if client.pending_landing.is_some() || server.pending_landing.is_some() {
            client_hurt = Some(damage(&mut client));
            server_hurt = Some(damage(&mut server));
            break;
        }
    }
    assert_eq!(client_hurt, Some(0), "the client's rope supported it");
    assert!(server_hurt.is_some_and(|d| d > 0), "the server's did not: it lands the damage ({server_hurt:?})");
}

/// Review minor (steps 3-4) — the production wiring of the reset: every place `game_loop`
/// installs a new `RemoteClient` calls `fresh_connection_rope_state` just before it, and that
/// method is the call to [`fresh_connection`] the test above drives; the world-change reset
/// calls it as well.
#[test]
fn every_connection_replacement_goes_through_the_fresh_connection_helper() {
    let src = include_str!("game_loop.rs");
    // The join by npub lands its client from its own module (security review C7).
    for (file, text, least) in [("game_loop.rs", src, 3), ("game_loop/npub_join.rs", include_str!("game_loop/npub_join.rs"), 1)] {
        let lines: Vec<&str> = text.lines().collect();
        let installs: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.contains("self.remote_client = Some(")).map(|(i, _)| i).collect();
        assert!(installs.len() >= least, "{file}, the join paths: {installs:?}");
        for &i in &installs {
            assert!(
                lines[i.saturating_sub(3)..i].iter().any(|l| l.trim() == "self.fresh_connection_rope_state();"),
                "{file} line {}: a client installed without fresh_connection_rope_state",
                i + 1
            );
        }
    }
    let body = src.split("pub(crate) fn fresh_connection_rope_state(&mut self) {").nth(1).expect("the method");
    let body = &body[..body.find("\n    }").expect("its end")];
    assert!(body.contains("crate::prediction::fresh_connection(&mut self.own_prediction, &mut self.peer_ropes"), "{body}");
    // Mutation F11c — leaving a world (to the menu, a solo world or another join) resets the
    // rope state too: no peer rope, epoch or let-go from the world just left is carried over.
    let reset = src.split("pub(crate) fn reset_for_world_change(&mut self) {").nth(1).expect("the world-change reset");
    let reset = &reset[..reset.find("\n    }\n").expect("its end")];
    assert!(
        reset.lines().any(|l| l.trim() == "self.fresh_connection_rope_state();"),
        "reset_for_world_change must call fresh_connection_rope_state"
    );
}
