//! Tier 3 S8g-2 step 3 — a joined seat's rope, client and server together (plan
//! `s8g2-plan-final.md` §3, §6, §7 and the steps-1-2 recheck's major). A real dedicated
//! `HostedServer` over the in-process channel, and a joined client in miniature wired the way
//! `game_loop.rs` wires it: the G press latched until a step takes it (waiting for the new body
//! epoch after a local transition, `OwnPrediction::hold_fire`), the live step, the input with its
//! edges and the body epoch, the unsent-fire undo, and each update folded in with its
//! `own_body` (`OwnPrediction::reconcile_with`). The miniature is not the game loop: every
//! ordering claim here is also a GPU test in step 6.

use glam::Vec3;

use crate::block::{self, BlockRegistry};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::item::ItemStack;
use crate::physics::Player;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;
use crate::prediction::{OwnPrediction, Reconciled};
use crate::protocol::{self, InputPacket};
use crate::remote_client::{build_join_request_guest, ConnectionState, OwnLifeEvent, RemoteClient};
use crate::world::World;

fn hook() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::GrapplingHook, ToolMaterial::Wood))
}

/// Facing +z (`camera::forward_from`).
const SOUTH: f32 = std::f32::consts::PI;
/// The wall the shots hook.
const WALL_Z: i32 = 45;

/// The same arena in both worlds: a floor at y = 79 over x, z 28..=52, air to y = 100, the
/// wall at z = 45 (x 32..=48, y 80..=88) and a beam at y = 92 over x 36..=44, z 34..=40 to
/// swing on (for the arena at (40, 80, 40)).
fn build_arena(world: &mut World, at: glam::IVec3) {
    for x in -12..=12 {
        for z in -12..=12 {
            world.set_block(at.x + x, at.y - 1, at.z + z, block::STONE);
            for y in 0..=20 {
                world.set_block(at.x + x, at.y + y, at.z + z, block::AIR);
            }
        }
    }
    for x in -8..=8 {
        for y in 0..=8 {
            world.set_block(at.x + x, at.y + y, WALL_Z - 40 + at.z, block::STONE);
        }
    }
    for x in -4..=4 {
        for z in -6..=0 {
            world.set_block(at.x + x, at.y + 12, at.z + z, block::STONE);
        }
    }
}

struct Joiner {
    rc: RemoteClient,
    slot: usize,
    world: World,
    registry: BlockRegistry,
    body: Player,
    pred: OwnPrediction,
    /// A latched G press, waiting for a step to take it.
    pressed: bool,
    yaw: f32,
    pitch: f32,
    /// Updates held back (the network's lag), each delivered `lag` server ticks later.
    lag: usize,
    in_flight: Vec<(usize, protocol::StateUpdatePacket, crate::rope_wire::OwnBodyIntake)>,
    ticks: usize,
    /// The body this client predicted after each input sent.
    predicted: std::collections::HashMap<u64, Vec3>,
    max_error: f32,
    compared: usize,
    outcomes: Vec<Reconciled>,
    /// Inputs that carried a fire, and their body epoch.
    fires_sent: Vec<(u64, u32)>,
    /// Tier 3 S8b P3 — the mob mirror, folded in with each update; its blimps give this world's
    /// `sky_hulls` as `game_loop` builds them.
    mobs: crate::remote_mobs::RemoteMobs,
}

impl Joiner {
    fn join(hs: &mut HostedServer, at: glam::IVec3, lag: usize) -> Self {
        let transport = hs.attach_test_remote();
        let mut rc = RemoteClient::from_transport(Box::new(transport), build_join_request_guest("Climber", 0), None);
        hs.tick();
        rc.poll();
        let ConnectionState::Connected { player_index, .. } = rc.state else { panic!("joined") };
        crate::hosted_server::tests::install_client_initial_personal(&mut rc, hs, player_index as usize, HostedServer::tick);
        rc.latest_state = None;
        let slot = player_index as usize;
        build_arena(&mut hs.server.world, at);
        let mut world = World::new();
        build_arena(&mut world, at);
        let start = at.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        let sp = &mut hs.server.players[slot];
        sp.player = Player::new(start);
        sp.player.on_ground = true;
        sp.offhand = Some(hook());
        let mut body = Player::new(start);
        body.on_ground = true;
        hs.server.column_streamer = None;
        hs.server.column_refill_per_tick = 0;
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        for x in -1..=1 {
            for z in -1..=1 {
                hs.server.loaded_columns.insert(((at.x >> 4) + x, (at.z >> 4) + z));
            }
        }
        let mut j = Self {
            rc,
            slot,
            world,
            registry: BlockRegistry::new(),
            body,
            pred: OwnPrediction::new(),
            pressed: false,
            yaw: SOUTH,
            pitch: 0.0,
            lag,
            in_flight: Vec::new(),
            ticks: 0,
            predicted: Default::default(),
            max_error: 0.0,
            compared: 0,
            outcomes: Vec::new(),
            fires_sent: Vec::new(),
            mobs: Default::default(),
        };
        // Settle: the server's first echo is heard.
        for _ in 0..3 {
            j.step(hs, PlayerIntent::default());
        }
        j
    }

    /// The death screen's Respawn button on a joined seat, as `game_loop` wires it: the request,
    /// and the fire wait it arms (`OwnPrediction::respawn_sent`).
    fn respawn(&mut self) {
        self.rc.send_respawn();
        self.pred.respawn_sent();
    }

    fn server_rope(&self, hs: &HostedServer) -> Option<crate::grapple::Rope> {
        hs.server.players[self.slot].player.rope
    }

    /// Press G (latched until a step takes it).
    fn press(&mut self) {
        self.pressed = true;
    }

    /// One client tick (the step, then `network_send_input`), then one server tick and the
    /// receive half.
    fn step(&mut self, hs: &mut HostedServer, moves: PlayerIntent) {
        self.client_step(moves);
        self.server_tick(hs);
    }

    /// The client half alone: the step and its send, with no server tick (a host that has
    /// stalled while its joiner's inputs keep arriving).
    fn client_step(&mut self, moves: PlayerIntent) {
        // The step: a latched fire waits for the new body after a local transition.
        let hold = self.pressed && self.body.rope.is_none() && self.pred.hold_fire();
        self.pred.tick_fire_hold();
        let (fire, release) = if self.pressed && !hold {
            self.pressed = false;
            if self.body.rope.is_some() { (false, true) } else { (true, false) }
        } else {
            (false, false)
        };
        if release {
            self.body.cut_rope();
            self.pred.let_go();
        }
        // The live step's intent, as `game_loop` builds it (seat 0 of a joined client).
        let intent = crate::prediction::live_step_intent(&moves, fire, true).into_owned();
        let mut cam = crate::camera::Camera::new(self.body.pos, 1.0);
        cam.yaw = self.yaw;
        cam.pitch = self.pitch;
        self.body.tick(&intent, &cam, &self.world, &self.registry, PlayMode::Survival);
        // The send.
        let input = InputPacket {
            tick: 0,
            x: self.body.pos.x,
            y: self.body.pos.y,
            z: self.body.pos.z,
            yaw: self.yaw,
            pitch: self.pitch,
            health: 20.0,
            move_forward: intent.move_forward,
            move_right: intent.move_right,
            jump: intent.jump_held,
            sneak: intent.sneak,
            grapple_fire: fire,
            grapple_release: self.pred.release_unsent(),
            body_epoch: self.pred.epoch(),
            ..Default::default()
        };
        let seq = self.pred.send(&mut self.rc, &input, &self.body);
        if let Some(seq) = seq {
            self.predicted.insert(seq, self.body.pos);
            if fire {
                self.fires_sent.push((seq, input.body_epoch));
            }
        }
        if self.pred.sent_edges(seq, fire, input.grapple_release) {
            self.body.cut_rope();
        }
    }

    fn server_tick(&mut self, hs: &mut HostedServer) {
        hs.tick();
        self.ticks += 1;
        self.rc.poll();
        // The mob mirror, as `game_loop` folds it in (and the hulls it gives, S8b P3).
        let batches = std::mem::take(&mut self.rc.pending_entity_batches);
        for b in &batches {
            self.mobs.apply(&b.spawns, &b.updates, &b.despawns);
        }
        if !batches.is_empty() {
            self.world.sky_hulls = self.mobs.blimp_hulls();
        }
        // Life events arrive at once; updates after `lag` ticks.
        let epoch_before = self.pred.epoch();
        for ev in std::mem::take(&mut self.rc.pending_life_events) {
            match ev {
                OwnLifeEvent::Died(..) => self.pred.await_new_body(epoch_before),
                OwnLifeEvent::Respawned { at, .. } => {
                    self.pred.await_new_body(epoch_before);
                    self.body = Player::new(at);
                }
                _ => {}
            }
        }
        if let Some(state) = self.rc.latest_state.take() {
            let own = std::mem::take(&mut self.rc.latest_own_body);
            self.in_flight.push((self.ticks, state, own));
        }
        while self.in_flight.first().is_some_and(|(at, _, _)| at + self.lag <= self.ticks) {
            let (_, state, own) = self.in_flight.remove(0);
            self.deliver(&state, &own);
        }
    }

    /// `network_receive`'s own-body apply.
    fn deliver(&mut self, state: &protocol::StateUpdatePacket, own: &crate::rope_wire::OwnBodyIntake) {
        let Some(me) = state.players.iter().find(|p| p.player_index as usize == self.slot) else { return };
        if !own.reconciles() {
            return;
        }
        let server = Vec3::new(me.x, me.y, me.z);
        let acked = state.last_acked_input;
        if let Some(predicted) = self.predicted.get(&acked) {
            self.max_error = self.max_error.max((server - *predicted).length());
            self.compared += 1;
        }
        if state.own_riding.is_some() {
            // Seated, as `game_loop` wires it: the server pins the body; hear the epoch and hold.
            if let Some(body) = own.body() {
                self.pred.hear_epoch(body);
            }
            self.pred.seated(acked);
            return;
        }
        let r = self.pred.reconcile_with(acked, server, own.body(), &mut self.body, &self.world, &self.registry, PlayMode::Survival);
        self.outcomes.push(r);
    }

    fn corrections(&self) -> usize {
        self.outcomes.iter().filter(|r| matches!(r, Reconciled::Smoothed { .. } | Reconciled::Snapped { .. })).count()
    }
}

fn start(tag: &str) -> HostedServer {
    HostedServer::start(0, format!("grapple-joined-{tag}-{}", std::process::id()), 42, 0, RemoteTransport::WebSocket { port: 0 })
        .expect("dedicated server starts")
}

const ARENA: glam::IVec3 = glam::IVec3::new(40, 80, 40);

/// Review M1 (steps 3-4) — the server catches the joiner on an anchor in a column this client
/// has not streamed in (its own ray stops there as a miss). The echo brings the rope, the replay
/// holds it, and so does every live step after: the live step builds its intent the way the
/// replay does (`prediction::live_step_intent`), so the body never drops the server's rope and
/// the echoes agree from then on.
#[test]
fn the_live_step_after_a_server_catch_on_an_unstreamed_anchor_keeps_the_rope() {
    let mut hs = start("unstreamed");
    let mut j = Joiner::join(&mut hs, ARENA, 1);
    // The server's world: the arena's wall gone, another at z = 50 (chunk column (2, 3)).
    for x in 32..=48 {
        for y in 80..=88 {
            hs.server.world.set_block(x, y, WALL_Z, block::AIR);
        }
    }
    for x in 36..=44 {
        for y in 80..=88 {
            hs.server.world.set_block(x, y, 50, block::STONE);
        }
    }
    // This client holds column (2, 2) only: its floor, no wall.
    let mut world = World::new();
    for x in 32..=47 {
        for z in 32..=47 {
            world.set_block(x, 79, z, block::STONE);
        }
    }
    assert!(!crate::grapple::column_loaded(&world, 40, 50), "the anchor's column is not here");
    j.world = world;
    j.press();
    j.step(&mut hs, PlayerIntent::default());
    assert!(j.body.rope.is_none(), "this client's own ray stops at the unstreamed column: a miss");
    let caught = j.server_rope(&hs).expect("the server's ray hooks the wall at z = 50");
    assert_eq!(caught.cell.z, 50);
    for n in 0..12 {
        j.step(&mut hs, PlayerIntent::default());
        if n >= 2 {
            assert_eq!(j.body.rope, Some(caught), "step {n}: the live step keeps the server's catch");
        }
    }
    assert!(j.corrections() <= 2, "the catch corrects once, then the echoes agree: {:?}", j.outcomes);
}

/// G hooks the wall on both copies, and the echo agrees with the prediction.
#[test]
fn a_joined_fire_hooks_on_both_copies_and_agrees() {
    let mut hs = start("fire");
    let mut j = Joiner::join(&mut hs, ARENA, 0);
    j.press();
    j.step(&mut hs, PlayerIntent::default());
    assert_eq!(j.body.rope.map(|r| r.cell.z), Some(WALL_Z), "predicted");
    assert_eq!(j.server_rope(&hs).map(|r| r.cell.z), Some(WALL_Z), "the server's");
    for _ in 0..10 {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert_eq!(j.body.rope, j.server_rope(&hs));
    assert_eq!(j.corrections(), 0, "{:?}", j.outcomes);
}

/// The recheck's major, as an acceptance test: a body dies in a Hamlet, returns at its Hearth
/// with its off-hand hook, and G is pressed at once, after the client has taken the `Respawned`
/// word but before the update with the new body epoch has arrived. The press waits for that
/// epoch and the shot hooks on the server. (Without the wait it goes out for the old body and the
/// server drops it.)
#[test]
fn a_g_pressed_at_once_after_a_hearth_respawn_hooks() {
    let mut hs = start("hearth");
    hs.server.set_play_mode(PlayMode::Survival);
    let mut j = Joiner::join(&mut hs, ARENA, 0);
    super::quiet_nights::hamlet(&mut hs.server.world, [36, 80, 38]);
    assert_eq!(hs.server.world.get_block(36, 80, 38), block::HEARTH);
    let epoch = hs.server.players[j.slot].body_epoch;
    hs.server.players[j.slot].combat.die(crate::survival::DamageCause::Generic);
    j.step(&mut hs, PlayerIntent::default());
    assert!(hs.server.players[j.slot].hearth_return.is_some(), "a quiet place: the body returns at its Hearth");
    for _ in 0..crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN + 1 {
        j.server_tick(&mut hs);
    }
    // The respawn request; the updates now lag one tick behind the life events.
    j.lag = 1;
    j.respawn();
    j.server_tick(&mut hs);
    let sp = &hs.server.players[j.slot];
    assert!(!sp.combat.dead, "respawned");
    assert!(sp.body_epoch > epoch + 1, "death and respawn each fenced");
    assert!(
        crate::window_events::effective_window(sp).offhand.as_ref().is_some_and(|s| crate::grapple::is_hook(Some(&s.item))),
        "the Hearth kept the off-hand hook"
    );
    assert!((sp.player.pos - Vec3::new(36.5, 80.0, 38.5)).length() < 4.0, "at the Hearth: {}", sp.player.pos);
    assert!(sp.player.pos.z < WALL_Z as f32 - 1.0, "in front of the wall");
    assert_ne!(j.pred.epoch(), sp.body_epoch, "the new epoch has not been heard yet");
    // G at once.
    j.press();
    for _ in 0..4 {
        j.step(&mut hs, PlayerIntent::default());
    }
    let sp = &hs.server.players[j.slot];
    assert_eq!(j.pred.epoch(), sp.body_epoch, "heard now");
    assert!(j.fires_sent.iter().all(|&(_, e)| e == sp.body_epoch), "the shot went out for the new body: {:?}", j.fires_sent);
    assert_eq!(j.fires_sent.len(), 1, "once");
    assert_eq!(j.server_rope(&hs).map(|r| r.cell.z), Some(WALL_Z), "and hooked on the server");
}

/// Review M2 (steps 3-4) — the player stays on the death screen long past the death's own fire
/// wait, presses Respawn, and presses G at once, before the server's `Respawned` reply. The press
/// waits for the respawned body's epoch (armed when the request goes out), so the shot goes out
/// for the new body and hooks on the server. Without it the shot goes out for the death's epoch
/// and the server, which has respawned the body first, drops it.
#[test]
fn a_g_pressed_before_the_respawned_reply_waits_for_the_new_body() {
    let mut hs = start("respawn-g");
    hs.server.set_play_mode(PlayMode::Survival);
    let mut j = Joiner::join(&mut hs, ARENA, 0);
    let spawn = hs.server.players[j.slot].player.pos;
    hs.server.players[j.slot].spawn_pos = spawn;
    // Keep inventory: the hook stays in the off-hand through the death (no Hearth here), so the
    // only thing that can lose the shot is its epoch.
    hs.server.world.keep_inventory = true;
    let epoch = hs.server.players[j.slot].body_epoch;
    hs.server.players[j.slot].combat.die(crate::survival::DamageCause::Generic);
    // A long death screen: every step ticks the death's fire wait out.
    for _ in 0..(crate::prediction::FIRE_HOLD_STEPS as u64 + 5).max(crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN as u64 + 2) {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert_eq!(j.pred.epoch(), epoch + 1, "the death's epoch is heard");
    assert!(!j.pred.hold_fire(), "the death's wait is over");
    j.respawn();
    j.press();
    // The press is taken by this step, before the server's reply has been heard.
    for _ in 0..6 {
        j.step(&mut hs, PlayerIntent::default());
    }
    let sp = &hs.server.players[j.slot];
    assert!(!sp.combat.dead, "respawned");
    assert_eq!(sp.body_epoch, epoch + 2, "death and respawn each fenced");
    assert_eq!(j.fires_sent.len(), 1, "once: {:?}", j.fires_sent);
    assert!(j.fires_sent.iter().all(|&(_, e)| e == sp.body_epoch), "the shot went out for the new body: {:?}", j.fires_sent);
    assert_eq!(
        j.server_rope(&hs).map(|r| r.cell.z),
        Some(WALL_Z),
        "and hooked on the server (at {}, yaw {}, off {:?}, eff {:?})",
        sp.player.pos,
        sp.yaw,
        sp.offhand.as_ref().map(|s| s.item.clone()),
        crate::window_events::effective_window(sp).offhand.map(|s| s.item)
    );
}

/// A local let-go with the server's echo (built before it heard the release) in flight never
/// re-hangs the rope on the client.
#[test]
fn a_local_let_go_never_rehangs_with_echoes_in_flight() {
    let mut hs = start("let-go");
    let mut j = Joiner::join(&mut hs, ARENA, 2);
    j.press();
    for _ in 0..6 {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert!(j.body.rope.is_some() && j.server_rope(&hs).is_some());
    // A nudge on the server, so the echoes in flight rebase.
    hs.server.players[j.slot].player.pos.x += 0.02;
    j.press();
    for n in 0..8 {
        j.step(&mut hs, PlayerIntent::default());
        assert!(j.body.rope.is_none(), "step {n}: let go and never re-hung");
    }
    assert!(j.server_rope(&hs).is_none(), "the server let go too");
}

/// Owner call 2 — a fire the server's copy cannot back (no hook there) is refused silently: the
/// client converges to no rope and the free body.
#[test]
fn a_server_without_a_hook_converges_to_no_rope_and_the_uncaught_velocity() {
    let mut hs = start("no-hook");
    let mut j = Joiner::join(&mut hs, ARENA, 1);
    hs.server.players[j.slot].offhand = None;
    j.press();
    for _ in 0..6 {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert!(j.server_rope(&hs).is_none());
    assert!(j.body.rope.is_none(), "converged");
    let sp = &hs.server.players[j.slot].player;
    assert!((j.body.pos - sp.pos).length() < 1e-4 && (j.body.velocity - sp.velocity).length() < 1e-4);
}

/// Hooked on the beam above, swinging under it with movement held: the prediction and the
/// server agree at every acknowledged input (oblique aim, near the origin and near the edge of
/// the coordinate range).
#[test]
fn joiner_and_server_swing_agree_matched_seqs() {
    let limit = crate::commands::builtins::tp::MAX_COORD as i32;
    for at in [ARENA, glam::IVec3::new(limit - 20, 80, -(limit - 20))] {
        let mut hs = start(&format!("swing-{}", at.x));
        let mut j = Joiner::join(&mut hs, at, 0);
        // Up and to one side, at the beam: an oblique aim.
        j.yaw = 0.0;
        j.pitch = 1.2;
        j.press();
        j.step(&mut hs, PlayerIntent::default());
        let rope = j.body.rope.expect("the beam is hooked");
        assert_eq!(rope.cell.y, at.y + 12, "{at}");
        assert_eq!(j.server_rope(&hs), Some(rope), "{at}: the same rope on the server");
        // Reel in off the floor, then swing.
        for _ in 0..30 {
            j.step(&mut hs, PlayerIntent { jump_held: true, ..Default::default() });
        }
        for n in 0..60 {
            let forward = if (n / 15) % 2 == 0 { 1.0 } else { -1.0 };
            j.step(&mut hs, PlayerIntent { move_forward: forward, ..Default::default() });
        }
        assert!(j.compared > 60, "{at}: compared {}", j.compared);
        assert!(j.max_error < 1e-4, "{at}: drifted {}", j.max_error);
        assert_eq!(j.corrections(), 0, "{at}: {:?}", j.outcomes);
        assert_eq!(j.body.rope, j.server_rope(&hs), "{at}");
    }
}

/// The fire edge of every input the server holds for `slot`, held then queued.
fn server_queued_fires(hs: &HostedServer, slot: usize) -> usize {
    let sp = &hs.server.players[slot];
    sp.pending_intent.iter().chain(sp.intent_queue.iter()).filter(|q| q.intent.grapple_fire).count()
}

/// S8g-2 fix round (independent diff review, major 2) — the overflow in production. The host stalls
/// about a second while its joiner keeps stepping and sending, one input a step: twenty inputs
/// wait in the slot's inbound queue, G pressed on the sixth. The host wakes and reads
/// `MAX_PACKETS_PER_TICK` (10) a tick: the first tick admits ten and steps at most
/// `MAX_INTENTS_PER_TICK` of them, so the fire still waits; the second admits ten more, the
/// queue passes `MAX_QUEUED_INTENTS` and its oldest are evicted, the fire among them. Plan §7:
/// an evicted fire is cancelled, never carried and never applied late; the server body never
/// hangs. The client predicted the hook; the echo corrects it (no rope on the client, the bodies
/// agree), and nothing is stuck: G again hooks on both copies.
#[test]
fn a_host_stall_that_evicts_a_queued_fire_cancels_it_and_the_client_converges() {
    const STALL: usize = 20;
    const FIRE_AT: usize = 6;
    let mut hs = start("stall");
    let mut j = Joiner::join(&mut hs, ARENA, 0);
    for n in 1..=STALL {
        if n == FIRE_AT {
            j.press();
        }
        j.client_step(PlayerIntent::default());
    }
    let &[(fire_seq, _)] = j.fires_sent.as_slice() else { panic!("one fire went out: {:?}", j.fires_sent) };
    assert_eq!(j.body.rope.map(|r| r.cell.z), Some(WALL_Z), "the client predicted the hook");
    let slot = j.slot;
    let applied_before = hs.server.players[slot].last_applied_input;
    assert!(applied_before < fire_seq, "the server has not stepped the fire yet");

    // The host wakes. The first tick admits ten inputs, the fire among them, and steps a few.
    j.server_tick(&mut hs);
    assert_eq!(server_queued_fires(&hs, slot), 1, "after the first tick the fire waits in the queue");
    assert!(hs.server.players[slot].last_applied_input < fire_seq, "and has not been stepped");
    assert!(j.server_rope(&hs).is_none());
    // The second admits ten more: the queue overflows and the fire is evicted.
    j.server_tick(&mut hs);
    assert_eq!(server_queued_fires(&hs, slot), 0, "the overflow evicted the fire");
    assert!(hs.server.players[slot].last_applied_input > fire_seq, "the server stepped past it");
    assert!(j.server_rope(&hs).is_none(), "the evicted fire never ran");
    assert!(j.body.rope.is_none(), "the echo past the fire corrected the client");

    // The client steps on one to one while the server works through its backlog.
    for n in 0..40 {
        j.step(&mut hs, PlayerIntent::default());
        assert!(j.server_rope(&hs).is_none(), "step {n}: never applied late");
        assert!(j.body.rope.is_none(), "step {n}: and the client never re-hangs");
    }
    let sp = &hs.server.players[slot];
    // The backlog stays bounded (one input arrives a step and one is stepped, so what the burst
    // left stands until the client pauses: the step credit's rule, not the hook's).
    assert!(sp.intent_queue.len() <= crate::server::MAX_QUEUED_INTENTS, "the backlog is bounded: {}", sp.intent_queue.len());
    // (The correction is the rope's: the echo past the fire carries none and the replay starts
    // after it. The hook was this step's only difference, so the positions already agree.)
    assert!((j.body.pos - sp.player.pos).length() < 1e-4, "the bodies agree");

    // Nothing is stuck: G again hooks on both copies.
    j.press();
    let backlog = sp.intent_queue.len() + 4;
    for _ in 0..backlog {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert_eq!(j.server_rope(&hs).map(|r| r.cell.z), Some(WALL_Z), "the next G hooks on the server");
    assert_eq!(j.body.rope, j.server_rope(&hs), "and on the client, the same rope");
}

/// S8g-2 fix round (independent diff review, minor 2; plan §14 `mount_and_dismount_in_one_poll_fence_replay`)
/// — a fire goes out, and before the server steps it the body is seated and set down again, two
/// ticks the client hears in ONE poll (only the later update, unseated, two epochs on). The fire
/// was authored for the old body: the server never runs it, the client's replay drops it, and
/// neither copy hangs afterwards. The next G hooks on both.
#[test]
fn mount_and_dismount_in_one_poll_never_fires_the_old_shot() {
    let mut hs = start("seat-poll");
    let mut j = Joiner::join(&mut hs, ARENA, 0);
    let slot = j.slot;
    let epoch = hs.server.players[slot].body_epoch;
    assert_eq!(j.pred.epoch(), epoch);
    j.press();
    j.client_step(PlayerIntent::default());
    assert_eq!(j.fires_sent.len(), 1);
    assert_eq!(j.body.rope.map(|r| r.cell.z), Some(WALL_Z), "the client predicted the hook");
    let at = hs.server.players[slot].player.pos;
    let horse = crate::entity::spawn_mob(&mut hs.server.ecs, crate::mob::MobType::Horse, at + Vec3::X);
    hs.server.seat(slot, horse);
    hs.tick();
    assert!(hs.server.players[slot].riding.is_some(), "seated");
    assert!(j.server_rope(&hs).is_none(), "the shot for the old body did not run in the saddle");
    let server = &mut hs.server;
    server.players[slot].dismount(&mut server.ecs, &server.world, &server.registry);
    server.players[slot].player.pos = at;
    // The second tick, then the client's one poll: both updates at once.
    j.server_tick(&mut hs);
    assert_eq!(hs.server.players[slot].body_epoch, epoch.wrapping_add(2), "seat and dismount each fenced");
    assert_eq!(j.pred.epoch(), epoch.wrapping_add(2), "the client heard the later epoch in one poll");
    assert!(j.body.rope.is_none(), "the replay dropped the old shot");
    for n in 0..20 {
        j.step(&mut hs, PlayerIntent::default());
        assert!(j.server_rope(&hs).is_none(), "step {n}: the server never runs the old shot");
        assert!(j.body.rope.is_none(), "step {n}: nor the client");
    }
    j.press();
    for _ in 0..3 {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert_eq!(j.server_rope(&hs).map(|r| r.cell.z), Some(WALL_Z), "the next G hooks on the server");
    assert_eq!(j.body.rope, j.server_rope(&hs), "and on the client");
}

/// Tier 3 S8b P3 — a joiner hooks the underside of a blimp over its head on both copies (its own
/// from the mirror's hulls, the server's from its blimp pass), reels up off the floor and hangs:
/// the blimp holds still and the echoes never correct the body.
#[test]
fn a_joiner_hooks_a_blimp_and_hangs_with_no_correction() {
    let mut hs = start("blimp");
    let mut j = Joiner::join(&mut hs, ARENA, 1);
    let foot = Vec3::new(40.5, 86.0, 40.5);
    let b = crate::blimp::spawn(&mut hs.server.ecs, foot, crate::blimp::GAS_FULL);
    for _ in 0..4 {
        j.step(&mut hs, PlayerIntent::default());
    }
    let keel = crate::blimp::SkyHull::at(foot).keel;
    assert_eq!(j.world.sky_hulls.iter().map(|h| h.keel).collect::<Vec<_>>(), vec![keel], "the mirror's hull is here");
    j.outcomes.clear();
    j.yaw = 0.0;
    j.pitch = 1.5;
    j.press();
    j.step(&mut hs, PlayerIntent::default());
    let rope = j.body.rope.expect("the keel is hooked");
    assert_eq!((rope.cell, rope.face), (keel, crate::grapple::FACE_DOWN));
    assert_eq!(j.server_rope(&hs), Some(rope), "the same rope on the server");
    for n in 0..100 {
        let jump_held = n < 40;
        j.step(&mut hs, PlayerIntent { jump_held, ..Default::default() });
    }
    assert!(j.body.pos.y > 80.5, "reeled up off the floor: {}", j.body.pos.y);
    assert_eq!(j.body.rope.map(|r| r.cell), Some(keel), "still hanging");
    assert_eq!(j.body.rope, j.server_rope(&hs));
    assert!(hs.server.ecs.get::<&crate::blimp::BlimpData>(b).unwrap().hooked, "the server's blimp is hooked");
    assert_eq!(hs.server.ecs.get::<&crate::entity::Position>(b).unwrap().0, foot, "and holds still");
    assert!(j.compared > 90, "compared {}", j.compared);
    assert_eq!(j.corrections(), 0, "{:?}", j.outcomes);
}

/// Tier 3 S8b P3b — a joiner riding a blimp presses G with the hook in its off-hand: its server
/// takes it off the seat and hangs it on a rope from the keel, and the server's blimp is hooked.
#[test]
fn a_joiner_riding_a_blimp_presses_g_and_hangs_from_its_keel() {
    let mut hs = start("blimp_seat");
    let mut j = Joiner::join(&mut hs, ARENA, 1);
    let foot = Vec3::new(40.5, 86.0, 40.5);
    let b = crate::blimp::spawn(&mut hs.server.ecs, foot, crate::blimp::GAS_FULL);
    let keel = crate::blimp::SkyHull::at(foot).keel;
    hs.server.seat(j.slot, b);
    for _ in 0..4 {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert!(hs.server.players[j.slot].riding == Some(b), "seated");
    // Level and away from the hull: the client's own ray hooks nothing; the seat does it.
    j.yaw = 0.0;
    j.pitch = 0.0;
    j.press();
    for _ in 0..3 {
        j.step(&mut hs, PlayerIntent::default());
    }
    let sp = &hs.server.players[j.slot];
    assert!(sp.riding.is_none(), "off the seat");
    let rope = j.server_rope(&hs).expect("on a rope");
    assert_eq!((rope.cell, rope.face), (keel, crate::grapple::FACE_DOWN));
    // A ridden blimp takes the wind while seated, so it may have drifted inside its keel cell; from here on
    // the rope holds it where it stands.
    let held = hs.server.ecs.get::<&crate::entity::Position>(b).unwrap().0;
    for _ in 0..40 {
        j.step(&mut hs, PlayerIntent::default());
    }
    let sp = &hs.server.players[j.slot];
    assert_eq!(sp.player.rope.map(|r| r.cell), Some(keel), "still hanging");
    assert!(sp.player.pos.y < foot.y && sp.player.pos.y > 80.5, "below the keel, off the floor: {}", sp.player.pos.y);
    assert!(hs.server.ecs.get::<&crate::blimp::BlimpData>(b).unwrap().hooked, "the server's blimp is hooked");
    assert_eq!(hs.server.ecs.get::<&crate::entity::Position>(b).unwrap().0, held, "and holds still");
    assert!(hs.server.ecs.get::<&crate::entity::Ridden>(b).is_err(), "nobody rides it");
}

/// Tier 3 S8b P3b — with no hook in its off-hand, a joiner riding a blimp who presses G stays seated:
/// the server does no rope-down, whatever the fire bit says.
#[test]
fn a_joiner_riding_a_blimp_without_a_hook_stays_seated() {
    let mut hs = start("blimp_seat_nohook");
    let mut j = Joiner::join(&mut hs, ARENA, 1);
    hs.server.players[j.slot].offhand = None;
    let foot = Vec3::new(40.5, 86.0, 40.5);
    let b = crate::blimp::spawn(&mut hs.server.ecs, foot, crate::blimp::GAS_FULL);
    hs.server.seat(j.slot, b);
    for _ in 0..4 {
        j.step(&mut hs, PlayerIntent::default());
    }
    assert!(hs.server.players[j.slot].riding == Some(b), "seated");
    j.yaw = 0.0;
    j.pitch = 0.0;
    j.press();
    for _ in 0..5 {
        j.step(&mut hs, PlayerIntent::default());
    }
    let sp = &hs.server.players[j.slot];
    assert_eq!(sp.riding, Some(b), "still seated");
    assert!(sp.player.rope.is_none(), "no rope");
    assert!(!hs.server.ecs.get::<&crate::blimp::BlimpData>(b).unwrap().hooked, "the blimp is not hooked");
}
