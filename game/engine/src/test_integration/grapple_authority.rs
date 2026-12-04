//! Tier 3 S8g-2 step 2 — the server's authority over a joiner's rope (plan `s8g2-plan-final.md`
//! §3 to §5, §7, §8.4): the body epoch fence at every life and seat transition, the hook check at
//! every commit of the effective off-hand, the fire authorised from the server's copy only, the
//! hook never believed, a dropped input's edges, and the final rope check. Every test drives a
//! real dedicated `HostedServer` over the in-process transport, or the server's own rule.

use glam::Vec3;

use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::item::{Item, ItemStack};
use crate::protocol::{self, OwnBody};
use crate::server::{QueuedInput, ServerPlayer};
use crate::transport::{ChannelClientTransport, ClientTransport};

use super::joiner_authority::{join_guest, report_window_events};

fn hook() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::GrapplingHook, ToolMaterial::Wood))
}

/// The wall the tests hook: z = 45, in front of a body at (40.5, 80, 40.5) looking along +z.
const WALL_Z: i32 = 45;

struct Rig {
    hs: HostedServer,
    client: ChannelClientTransport,
    slot: usize,
    tick: u64,
    op_seq: u32,
    bodies: Vec<OwnBody>,
}

impl Rig {
    fn new(tag: &str) -> Self {
        let mut hs = HostedServer::start(
            0,
            format!("grapple-authority-{tag}-{}", std::process::id()),
            42,
            0,
            RemoteTransport::WebSocket { port: 0 },
        )
        .expect("dedicated server starts");
        hs.server.ecs.clear();
        let (client, slot) = join_guest(&mut hs, "Climber");
        let mut world = std::mem::replace(&mut hs.server.world, crate::world::World::new());
        super::joiners_act::floor_and_stand(&mut world, &mut hs, slot);
        for x in 32..=48 {
            for y in 79..=88 {
                world.set_block(x, y, WALL_Z, block::STONE);
            }
        }
        hs.server.world = world;
        hs.server.column_streamer = None;
        hs.server.column_refill_per_tick = 0;
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        let mut rig = Rig { hs, client, slot, tick: 0, op_seq: 0, bodies: Vec::new() };
        // The join's window is applied on both copies before the tests touch the off-hand.
        report_window_events(&rig.client);
        rig.step(1);
        rig
    }

    fn sp(&mut self) -> &mut ServerPlayer {
        &mut self.hs.server.players[self.slot]
    }

    fn drain(&mut self) {
        while let Some(pkt) = self.client.try_recv_from_server() {
            let Some((protocol::PacketType::StateUpdate, payload)) = protocol::deserialize_header(&pkt) else { continue };
            let s: protocol::StateUpdatePacket = protocol::safe_deserialize(payload).unwrap();
            if let Some(b) = s.own_body {
                self.bodies.push(b);
            }
        }
    }

    fn step(&mut self, n: u32) {
        for _ in 0..n {
            self.hs.tick();
            self.drain();
        }
    }

    /// The body epoch its client last heard (what a real client echoes, `InputPacket.body_epoch`).
    fn heard_epoch(&self) -> u32 {
        self.bodies.last().map_or(0, |b| b.epoch)
    }

    /// Send one input, looking along +z, with the rope edges given, authored for the body last
    /// heard.
    fn send(&mut self, fire: bool, release: bool) {
        let epoch = self.heard_epoch();
        self.send_for(fire, release, epoch);
    }

    /// As [`Self::send`], authored for body epoch `body_epoch`.
    fn send_for(&mut self, fire: bool, release: bool, body_epoch: u32) {
        self.tick += 1;
        let at = self.hs.server.players[self.slot].player.pos;
        let input = protocol::InputPacket {
            tick: self.tick,
            x: at.x,
            y: at.y,
            z: at.z,
            yaw: std::f32::consts::PI,
            pitch: 0.0,
            health: 20.0,
            grapple_fire: fire,
            grapple_release: release,
            body_epoch,
            ..Default::default()
        };
        self.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
    }

    /// A fire claim that names a hook in the off-hand (the input's held fields), whatever the
    /// server's copy holds.
    fn send_claimed_fire(&mut self) {
        self.tick += 1;
        let at = self.hs.server.players[self.slot].player.pos;
        let (off_kind, off_id) = crate::inventory::item_to_ref(&hook().item).to_wire();
        let input = protocol::InputPacket {
            tick: self.tick,
            x: at.x,
            y: at.y,
            z: at.z,
            yaw: std::f32::consts::PI,
            health: 20.0,
            off_kind,
            off_id,
            grapple_fire: true,
            body_epoch: self.heard_epoch(),
            ..Default::default()
        };
        self.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
    }

    fn window(&mut self, op: protocol::WireWindowOp) {
        self.op_seq += 1;
        let seq = self.op_seq;
        self.client.send_to_server(&protocol::serialize_packet(
            protocol::PacketType::WindowOp,
            &protocol::WindowOpPacket {
                op_seq: seq,
                events_applied: u32::MAX,
                op,
                digest: 0,
                touched: Vec::new(),
                claims: Vec::new(),
                client_ok: true,
            },
        ));
    }

    fn rope(&mut self) -> Option<crate::grapple::Rope> {
        self.sp().player.rope
    }

    /// A hook in the off-hand of the server's copy, then a fire: the rope is out.
    fn hooked(tag: &str) -> Self {
        let mut rig = Rig::new(tag);
        rig.sp().offhand = Some(hook());
        rig.send(true, false);
        rig.step(1);
        let rope = rig.rope().expect("a backed fire hooks the wall");
        assert_eq!(rope.cell.z, WALL_Z);
        rig
    }
}

fn swap(slot: usize) -> protocol::WireWindowOp {
    protocol::WireWindowOp::Click(crate::window::WindowClick::SwapHands { slot })
}

// ─── §4.3 the fire, authorised from the server's copy ────────────────────────────────

/// B2 — a fire with no hook in the copy's off-hand is refused, even when the input's held fields
/// claim one; with one there, the same fire hooks the wall.
#[test]
fn a_fake_held_field_alone_never_fires() {
    let mut rig = Rig::new("unbacked");
    rig.send(true, false);
    rig.step(1);
    assert!(rig.rope().is_none(), "no hook: no rope");
    rig.send_claimed_fire();
    rig.step(1);
    assert!(rig.rope().is_none(), "the input's claim is never read for it");
    assert!(rig.sp().grapple_flag_logged, "logged once");
    rig.sp().inventory.set_slot(0, Some(hook()));
    rig.send(true, false);
    rig.step(1);
    assert!(rig.rope().is_none(), "a hook in the main hand only does not fire");
    rig.sp().offhand = Some(hook());
    rig.send(true, false);
    rig.step(1);
    assert_eq!(rig.rope().map(|r| r.cell.z), Some(WALL_Z), "the copy holds one: it hooks");
}

/// A look that is not a number never fires (the intake drops such an input; the step refuses it
/// as well, for a queue filled by another path).
#[test]
fn non_finite_look_never_fires() {
    let mut rig = Rig::new("nan-look");
    rig.sp().offhand = Some(hook());
    let mut intent = crate::player_intent::PlayerIntent::default();
    intent.grapple_fire = true;
    for (yaw, pitch) in [(f32::NAN, 0.0), (std::f32::consts::PI, f32::INFINITY)] {
        rig.sp().queue_input(QueuedInput { seq: 0, yaw, pitch, intent: intent.clone(), health_delta: 0.0 });
        rig.step(1);
        assert!(rig.rope().is_none(), "{yaw} {pitch}");
    }
}

/// A rope out with no hook in the copy's off-hand lets go at the next step (a raw change no
/// commit watched).
#[test]
fn a_rope_out_with_no_hook_lets_go() {
    let mut rig = Rig::hooked("no-hook");
    rig.sp().offhand = None;
    rig.send(false, false);
    rig.step(1);
    assert!(rig.rope().is_none());
}

// ─── §4.1 the hand check at each commit ──────────────────────────────────────────────

/// B2 — a window op that moves the hook out of the off-hand lets go AT that commit, before any
/// step runs.
#[test]
fn moving_the_hook_out_of_the_off_hand_lets_go_at_the_commit() {
    let mut rig = Rig::hooked("swap-out");
    rig.window(swap(0));
    rig.hs.tick();
    assert_eq!(rig.sp().inventory.slot(0), Some(&hook()), "the hook is in the main hand now");
    assert!(rig.rope().is_none(), "and the rope went with it");
}

/// B2 — a remove and a re-insert are two commits: the first lets go, though the hand holds the
/// hook again by the step.
#[test]
fn a_remove_and_reinsert_in_one_tick_still_lets_go() {
    let mut rig = Rig::hooked("swap-twice");
    rig.window(swap(0));
    rig.window(swap(0));
    rig.step(1);
    assert!(rig.sp().offhand.as_ref().is_some_and(|s| crate::grapple::is_hook(Some(&s.item))), "back in the off-hand");
    assert!(rig.rope().is_none(), "but the rope went at the first commit");
}

/// B2 — a fire queued before the hook left and came back does not run: its possession boundary
/// has passed.
#[test]
fn queued_fire_dies_with_a_remove_and_reinsert_between_enqueue_and_step() {
    let mut rig = Rig::new("queued-fire");
    rig.sp().offhand = Some(hook());
    rig.send(true, false);
    rig.window(swap(0));
    rig.window(swap(0));
    rig.step(1);
    assert!(rig.sp().offhand.is_some(), "the hook is back");
    assert!(rig.rope().is_none(), "the fire queued before the swap never ran");
}

/// B2 — a window event queued by the server (an owed take of the off-hand's hook) is a commit too.
#[test]
fn forced_overdue_apply_that_removes_the_hook_cuts() {
    let mut rig = Rig::hooked("event-take");
    let now = rig.hs.server.tick_counter;
    let mut window = crate::window_events::effective_window(rig.sp());
    window.offhand = None;
    let event = crate::window_events::WindowEvent::Replace {
        window: Box::new(window),
        debt: Default::default(),
        station: crate::window::Station::Player,
    };
    crate::window_events::queue(rig.sp(), event, now);
    assert!(rig.rope().is_none(), "the queued event changed the effective off-hand: let go at once");
    // The forced, overdue apply of it (the safety valve) is a commit too; nothing flips back.
    crate::window_events::apply_overdue(rig.sp(), now + 100_000);
    assert_eq!(rig.sp().window_events.waiting(), 0, "applied");
    assert!(rig.sp().offhand.is_none() && rig.rope().is_none());
}

/// B2 — an event queued past the queue's room forces the oldest to apply first; the new one is a
/// commit all the same.
#[test]
fn queue_overflow_force_counts_as_a_commit() {
    let mut rig = Rig::hooked("event-overflow");
    let now = rig.hs.server.tick_counter;
    while rig.sp().window_events.waiting() < crate::window_events::MAX_PENDING_EVENTS {
        let grant = crate::window_events::WindowEvent::Grant(ItemStack::new_block(block::STONE, 1));
        crate::window_events::queue(rig.sp(), grant, now);
    }
    assert!(rig.rope().is_some(), "grants never touch the off-hand");
    let mut window = crate::window_events::effective_window(rig.sp());
    window.offhand = None;
    let event = crate::window_events::WindowEvent::Replace {
        window: Box::new(window),
        debt: Default::default(),
        station: crate::window::Station::Player,
    };
    crate::window_events::queue(rig.sp(), event, now);
    assert!(rig.sp().window_events.tally.forced > 0, "the queue was full: one applied by force");
    assert!(rig.rope().is_none(), "and the hook's removal let go");
}

/// The shield's owed wear is a commit (settle_shield): a body with a hook and no rope and no
/// queued fire folds nothing (no watch).
#[test]
fn a_commit_with_nothing_to_watch_folds_nothing() {
    let mut rig = Rig::new("nothing-to-watch");
    rig.sp().offhand = Some(hook());
    assert_eq!(rig.sp().hook_watch(), None, "no rope, no queued fire");
    rig.sp().player.rope = Some(crate::grapple::Rope { cell: glam::IVec3::new(40, 82, WALL_Z), face: 2, length: 5.0, taut: false });
    assert_eq!(rig.sp().hook_watch(), Some(true));
}

// ─── §3.2 the body epoch fence ───────────────────────────────────────────────────────

/// A death fences the body once: the rope goes, the epoch moves on one, it starts one past the
/// last input received, and no queued fire survives. A respawn fences again.
#[test]
fn death_and_respawn_fence_the_body() {
    let mut rig = Rig::hooked("death");
    let epoch = rig.sp().body_epoch;
    rig.send(false, false);
    rig.sp().combat.die(crate::survival::DamageCause::Generic);
    rig.step(1);
    let sp = rig.sp();
    assert!(sp.player.rope.is_none(), "a death lets go");
    assert_eq!(sp.body_epoch, epoch + 1, "one epoch");
    assert_eq!(sp.epoch_from, sp.last_input_tick + 1, "one past the last input received");
    rig.send(true, false);
    rig.step(5);
    assert_eq!(rig.sp().body_epoch, epoch + 1, "fenced once, however long it lies dead");
    rig.step(crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN);
    rig.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Respawn, &()));
    rig.step(1);
    assert!(!rig.sp().combat.dead);
    assert_eq!(rig.sp().body_epoch, epoch + 2, "the respawn (or a hearth return, the same path) fences again");
    assert!(rig.rope().is_none(), "no fire sent while dead runs after it");
    let from = rig.sp().epoch_from;
    assert_eq!(rig.bodies.last().map(|b| (b.epoch, b.epoch_from)), Some((epoch + 2, from)), "its client hears it");
}

/// A hit that does not kill keeps the rope on the server.
#[test]
fn a_non_lethal_hit_keeps_the_rope_on_the_server() {
    let mut rig = Rig::hooked("hit");
    let epoch = rig.sp().body_epoch;
    rig.sp().combat.health -= 5.0;
    rig.send(false, false);
    rig.step(1);
    assert!(rig.rope().is_some(), "still hooked");
    assert_eq!(rig.sp().body_epoch, epoch, "no transition");
}

/// Taking a seat fences the body (the rope goes); leaving it fences again.
#[test]
fn seat_cuts() {
    let mut rig = Rig::hooked("seat");
    let epoch = rig.sp().body_epoch;
    let at = rig.sp().player.pos;
    let horse = crate::entity::spawn_mob(&mut rig.hs.server.ecs, crate::mob::MobType::Horse, at + Vec3::X);
    rig.hs.server.seat(rig.slot, horse);
    assert!(rig.rope().is_none(), "a seat lets go");
    assert_eq!(rig.sp().body_epoch, epoch + 1);
    let server = &mut rig.hs.server;
    server.players[rig.slot].dismount(&mut server.ecs, &server.world, &server.registry);
    assert_eq!(rig.sp().body_epoch, epoch + 2, "leaving the seat is a transition too");
}

/// An accepted night in bed fences the body.
#[test]
fn accepted_sleep_cuts_and_clears_queued_fire_refused_sleep_does_not() {
    let mut rig = Rig::hooked("sleep");
    let epoch = rig.sp().body_epoch;
    let at = rig.sp().player.pos;
    let bed = [at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32];
    rig.hs.server.world.set_block(bed[0], bed[1], bed[2], block::BED);
    let server = &mut rig.hs.server;
    assert!(
        crate::item_actions::serve_sleep(&mut server.players[rig.slot], &mut server.world, 12000, 1, bed).is_err(),
        "by day: refused"
    );
    assert!(rig.rope().is_some(), "a refused sleep keeps the rope");
    assert_eq!(rig.sp().body_epoch, epoch, "and is no transition");
    let server = &mut rig.hs.server;
    crate::item_actions::serve_sleep(&mut server.players[rig.slot], &mut server.world, 0, 1, bed).expect("a night, a bed in reach");
    assert!(rig.rope().is_none());
    assert_eq!(rig.sp().body_epoch, epoch + 1);
}

/// The client hears its own body in every packet, rope and all.
#[test]
fn own_body_carries_the_epoch_and_the_rope() {
    let mut rig = Rig::hooked("own-body");
    rig.bodies.clear();
    rig.step(1);
    let body = rig.bodies.last().cloned().expect("an own body");
    let rope = rig.rope().unwrap();
    assert_eq!(body.rope, Some(crate::rope_wire::to_wire(&rope)));
    assert_eq!(body.epoch, rig.sp().body_epoch);
}

// ─── §7 a dropped input ──────────────────────────────────────────────────────────────

/// M2 — when the queue overflows, a dropped fire is cancelled and a dropped let-go rides the next.
/// The dropped input looks away from the wall and every input after it looks at the wall, so a
/// carried fire would hook it with the next input's aim; the body steps through the whole queue.
#[test]
fn overflow_with_two_looks_never_fires_the_dropped_aim_and_carries_a_dropped_release() {
    let mut rig = Rig::hooked("overflow");
    let input = |yaw: f32, fire, release| {
        let mut intent = crate::player_intent::PlayerIntent::default();
        intent.grapple_fire = fire;
        intent.grapple_release = release;
        QueuedInput { seq: 0, yaw, pitch: 0.0, intent, health_delta: 0.0 }
    };
    let (away, at_wall) = (0.0, std::f32::consts::PI);
    rig.sp().queue_input(input(at_wall, false, false)); // pending
    rig.sp().queue_input(input(away, true, true)); // the first queued: it is the one dropped
    for _ in 1..crate::server::MAX_QUEUED_INTENTS {
        rig.sp().queue_input(input(at_wall, false, false));
    }
    rig.sp().queue_input(input(at_wall, false, false)); // overflow
    let next = rig.sp().intent_queue.front().unwrap();
    assert!(!next.intent.grapple_fire, "a dropped fire is not carried");
    assert!(next.intent.grapple_release, "a dropped let-go is");
    assert_eq!(next.yaw, at_wall, "the next input keeps its own look");
    for n in 0..crate::server::MAX_QUEUED_INTENTS + 3 {
        rig.step(1);
        assert!(rig.rope().is_none(), "step {n}: let go, and never hooked again with the next aim");
    }
    assert!(rig.sp().intent_queue.is_empty(), "the body stepped through every queued input");
}

// ─── §5 never believed ───────────────────────────────────────────────────────────────

/// B3 — a pay of a hook the copy lacks is refused whatever the bound; another item is believed.
#[test]
fn believe_pay_never_pays_a_hook() {
    let mut sp = ServerPlayer::new(Vec3::ZERO);
    sp.server_simulated = true;
    assert_eq!(crate::window_ops::believe_pay(&mut sp, &hook().item, 1, 0), Err(1));
    let bread = Item::Material(crate::item::MaterialId::Bread);
    assert_eq!(crate::window_ops::believe_pay(&mut sp, &bread, 1, 0), Ok(1), "the bound is there for other items");
    sp.offhand = Some(hook());
    assert_eq!(crate::window_ops::believe_pay(&mut sp, &hook().item, 1, 0), Ok(0), "held: nothing to believe");
}

/// B3 — a Q-drop of a hook the copy lacks spawns nothing, with the believed bound full.
#[test]
fn a_believed_hook_q_drop_spawns_nothing_so_nothing_to_pick_up() {
    let mut rig = Rig::new("q-drop");
    let item = hook().item;
    let (held_kind, held_id) = crate::inventory::item_to_ref(&item).to_wire();
    rig.client.send_to_server(&protocol::serialize_packet(
        protocol::PacketType::ItemAction,
        &protocol::ItemActionPacket {
            seq: 1,
            events_applied: u32::MAX,
            action: protocol::ItemAction::Drop { hotbar_slot: 0, held_kind, held_id, held_full: crate::inventory::item_to_wire_full(&item) },
            hand: crate::hands::Hand::Main,
        },
    ));
    rig.step(1);
    assert_eq!(rig.sp().possession.drops, 0, "nothing spawned");
    assert_eq!(rig.sp().possession.drop_refused, 1);
    assert_eq!(rig.hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().count(), 0, "nothing to pick up");
    // And an F-swap and a fire after it never hook: the copy holds no hook.
    rig.window(swap(0));
    rig.send(true, false);
    rig.step(1);
    assert!(rig.rope().is_none());
}

// ─── §8.4 the final rope check and the coordinate domain ─────────────────────────────

/// M4 — after the tick's last body write, a rope stretched past its slack is let go; at exactly
/// the slack it holds.
#[test]
fn the_final_rope_check_cuts_past_the_slack() {
    let mut rig = Rig::hooked("final-check");
    let rope = rig.rope().unwrap();
    let hand_at = |stretch: f32| {
        let anchor = rope.anchor();
        let dir = (Vec3::new(40.5, 81.2, 30.0) - anchor).normalize();
        anchor + dir * (rope.length + stretch) - crate::grapple::HAND
    };
    rig.sp().player.pos = hand_at(crate::grapple::CUT_SLACK - 1e-3);
    rig.hs.server.hold_bodies_in_range();
    assert!(rig.rope().is_some(), "within the slack it holds");
    rig.sp().player.pos = hand_at(crate::grapple::CUT_SLACK + 0.05);
    rig.hs.server.hold_bodies_in_range();
    assert!(rig.rope().is_none(), "past it, it goes");
}

/// M4 — in the real tick the final rope check runs after the body clamp: a body whose position
/// is not a number is set back, on that axis, to its spawn (here far from the anchor) and the rope it would drag
/// is let go in the same tick, before that tick's broadcast. (A check run before the clamp sees
/// no stretch in a NaN and keeps the rope.)
#[test]
fn the_final_rope_check_runs_after_the_clamp_in_the_real_tick() {
    let mut rig = Rig::hooked("tick-order");
    let far = rig.sp().player.pos + Vec3::new(30.0, 0.0, 0.0);
    rig.sp().spawn_pos = far;
    rig.sp().player.pos.x = f32::NAN;
    rig.bodies.clear();
    rig.hs.tick();
    rig.drain();
    assert_eq!(rig.sp().player.pos.x, far.x, "clamped back to its spawn's x");
    assert!(rig.rope().is_none(), "and let go in the same tick");
    assert_eq!(rig.bodies.last().map(|b| b.rope.is_none()), Some(true), "the tick's broadcast carries no rope");
}

/// M4 — the hook never takes a cell outside the wire domain.
#[test]
fn fire_never_hooks_outside_the_coordinate_limit() {
    let limit = crate::commands::builtins::tp::MAX_COORD as i32;
    let registry = crate::block::BlockRegistry::new();
    for (wall_x, hooks) in [(limit + 1, true), (limit + 2, false)] {
        let mut world = crate::world::World::new();
        for y in 78..=84 {
            world.set_block(wall_x, y, 0, block::STONE);
        }
        world.set_block(wall_x - 4, 79, 0, block::STONE);
        let foot = Vec3::new(wall_x as f32 - 3.5, 80.0, 0.5);
        let rope = crate::grapple::fire(foot + Vec3::Y * 1.62, Vec3::X, foot, &world, &registry);
        assert_eq!(rope.is_some(), hooks, "a wall at x = {wall_x}");
    }
}

/// The hook never wears in joined use: firing and hanging cost it no durability.
#[test]
fn the_hook_never_wears_in_joined_use() {
    let mut rig = Rig::hooked("no-wear");
    for _ in 0..20 {
        rig.send(false, false);
        rig.step(1);
    }
    rig.send(true, false);
    rig.step(1);
    assert!(rig.rope().is_some());
    assert_eq!(rig.sp().offhand, Some(hook()), "the same hook, unworn");
}

/// B1 — a fire queued before a transition never runs after it: a seat left, a night in bed.
#[test]
fn mount_then_dismount_in_one_tick_never_fires_the_old_fire() {
    let fire = || {
        let mut intent = crate::player_intent::PlayerIntent::default();
        intent.grapple_fire = true;
        QueuedInput { seq: 0, yaw: std::f32::consts::PI, pitch: 0.0, intent, health_delta: 0.0 }
    };
    let mut rig = Rig::new("queued-dismount");
    rig.sp().offhand = Some(hook());
    let at = rig.sp().player.pos;
    let horse = crate::entity::spawn_mob(&mut rig.hs.server.ecs, crate::mob::MobType::Horse, at + Vec3::X);
    rig.hs.server.seat(rig.slot, horse);
    rig.sp().queue_input(fire());
    let server = &mut rig.hs.server;
    server.players[rig.slot].dismount(&mut server.ecs, &server.world, &server.registry);
    rig.sp().player.pos = at;
    rig.step(1);
    assert!(rig.rope().is_none(), "the fire queued in the saddle never runs on foot");

    let mut rig = Rig::new("queued-sleep");
    rig.sp().offhand = Some(hook());
    let at = rig.sp().player.pos;
    let bed = [at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32];
    rig.hs.server.world.set_block(bed[0], bed[1], bed[2], block::BED);
    rig.sp().queue_input(fire());
    let server = &mut rig.hs.server;
    crate::item_actions::serve_sleep(&mut server.players[rig.slot], &mut server.world, 0, 1, bed).expect("a night");
    rig.step(1);
    assert!(rig.rope().is_none(), "the fire queued before the night never runs after it");
}

/// Round 7's partial-shape control on the SERVER body (plan §13 step 2): a joiner falling at
/// terminal speed with 40 blocks banked fires past a cobblestone wall's post, through the empty
/// side of its cell, at the bottom face of a stone block; the steep, clear rope supports it, so
/// its server body lands with nothing banked. The same fall with no hook in its copy's off-hand
/// lands with the whole fall banked.
#[test]
fn a_rope_past_a_wall_post_through_its_empty_side_supports_on_the_server() {
    let fall = |hooked: bool| {
        let mut rig = Rig::new(if hooked { "post-hooked" } else { "post-control" });
        let world = &mut rig.hs.server.world;
        for x in -4..=6 {
            for z in -4..=4 {
                world.set_block(x, 63, z, block::STONE);
                for y in 64..=80 {
                    world.set_block(x, y, z, block::AIR);
                }
            }
        }
        world.set_block(2, 71, 0, block::STONE);
        world.set_block(1, 66, 0, block::COBBLESTONE_WALL);
        let feet = Vec3::new(0.48, 64.06, 0.03);
        let sp = rig.sp();
        if hooked {
            sp.offhand = Some(hook());
        }
        sp.player.pos = feet;
        sp.player.velocity = Vec3::new(0.0, -0.78, 0.0);
        sp.player.on_ground = false;
        sp.player.fall_distance = 40.0;
        let anchor = crate::grapple::Rope { cell: glam::IVec3::new(2, 71, 0), face: 3, length: 1.0, taut: false }.anchor();
        let d = (anchor - sp.player.eye_pos()).normalize();
        let (yaw, pitch) = ((-d.x).atan2(-d.z), d.y.asin());
        for n in 0..9 {
            let mut intent = crate::player_intent::PlayerIntent::default();
            intent.grapple_fire = n == 0;
            rig.sp().queue_input(QueuedInput { seq: 0, yaw, pitch, intent, health_delta: 0.0 });
            rig.hs.tick();
            if n == 0 && hooked {
                let rope = rig.rope().expect("the hook takes the block");
                assert_eq!((rope.cell, rope.face), (glam::IVec3::new(2, 71, 0), 3), "the intended face");
            }
            if rig.sp().player.on_ground {
                break;
            }
        }
        assert!(rig.sp().player.on_ground, "landed");
        // The server lands a joiner's fall damage on its own body (`survival_hits`).
        rig.hs.tick();
        let landing = rig.sp().player.pending_landing.map_or(0.0, |l| l.fall_distance);
        (rig.sp().combat.health, landing)
    };
    let (control, _) = fall(false);
    assert!(control < 10.0, "the control fall is damaging: health {control}");
    assert_eq!(fall(true), (20.0, 0.0), "a clear, steep rope beside a wall post caught the fall on the server body");
}

// ─── fix round B1: a shot belongs to the body it was authored for ────────────────────

/// Transition `go` is accepted, THEN a shot authored before it arrives as the next input: it never
/// hooks. A shot authored for the new body (its epoch heard) hooks the same wall.
fn an_old_shot_after(tag: &str, go: impl FnOnce(&mut Rig)) {
    let mut rig = Rig::new(tag);
    rig.sp().offhand = Some(hook());
    rig.send(false, false);
    rig.step(1);
    let old = rig.heard_epoch();
    assert_eq!(old, rig.sp().body_epoch, "the client has heard its body");
    go(&mut rig);
    assert_ne!(rig.sp().body_epoch, old, "{tag}: the transition was accepted");
    rig.send_for(true, false, old);
    rig.step(1);
    assert!(rig.rope().is_none(), "{tag}: a shot authored for the old body never attaches");
    assert_eq!(rig.heard_epoch(), rig.sp().body_epoch, "{tag}: the new body is heard");
    rig.send(true, false);
    rig.step(1);
    assert_eq!(rig.rope().map(|r| r.cell.z), Some(WALL_Z), "{tag}: a shot for the new body hooks");
}

#[test]
fn an_old_shot_after_an_accepted_sleep_never_hooks() {
    an_old_shot_after("old-shot-sleep", |rig| {
        let at = rig.sp().player.pos;
        let bed = [at.x.floor() as i32 + 1, at.y as i32, at.z.floor() as i32];
        rig.hs.server.world.set_block(bed[0], bed[1], bed[2], block::BED);
        let server = &mut rig.hs.server;
        crate::item_actions::serve_sleep(&mut server.players[rig.slot], &mut server.world, 0, 1, bed).expect("accepted");
    });
}

#[test]
fn an_old_shot_after_a_seat_and_dismount_never_hooks() {
    an_old_shot_after("old-shot-seat", |rig| {
        let at = rig.sp().player.pos;
        let horse = crate::entity::spawn_mob(&mut rig.hs.server.ecs, crate::mob::MobType::Horse, at + Vec3::X);
        rig.hs.server.seat(rig.slot, horse);
        let server = &mut rig.hs.server;
        server.players[rig.slot].dismount(&mut server.ecs, &server.world, &server.registry);
        server.ecs.despawn(horse).unwrap();
        server.players[rig.slot].player.pos = at;
    });
}

#[test]
fn an_old_shot_after_a_death_and_respawn_never_hooks() {
    an_old_shot_after("old-shot-respawn", |rig| {
        let at = rig.sp().player.pos;
        rig.sp().spawn_pos = at;
        rig.sp().combat.die(crate::survival::DamageCause::Generic);
        rig.step(crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN + 1);
        rig.client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Respawn, &()));
        rig.hs.tick();
        assert!(!rig.sp().combat.dead, "respawned");
        rig.sp().player.pos = at;
        // The death dropped the old hook; its client acknowledges the emptied window, and is given
        // a new one.
        crate::window_events::apply_overdue(rig.sp(), u64::MAX / 2);
        rig.sp().offhand = Some(hook());
    });
}

/// B1 — the rule itself: the same epoch only.
#[test]
fn a_shot_runs_only_on_the_body_it_was_authored_for() {
    assert!(crate::grapple::shot_for_body(3, 3));
    assert!(!crate::grapple::shot_for_body(2, 3), "an older body");
    assert!(!crate::grapple::shot_for_body(4, 3), "a body the server has not made");
}

/// A17 (fix round) — a queued fire with a look that is not a number, starting WITH a rope: the
/// rope stays (the guard drops the fire before it could let go of the old rope), and the
/// checkpoint reader refuses such a look outright.
#[test]
fn non_finite_look_never_fires_and_keeps_an_existing_rope() {
    let mut rig = Rig::hooked("nan-look-rope");
    let rope = rig.rope().unwrap();
    let at = rig.sp().player.pos;
    rig.sp().spawn_pos = at; // a body the bad look throws is set back here, by the rope
    let mut intent = crate::player_intent::PlayerIntent::default();
    intent.grapple_fire = true;
    for (yaw, pitch) in [(f32::NAN, 0.0), (0.0, f32::INFINITY)] {
        rig.sp().queue_input(QueuedInput { seq: 0, yaw, pitch, intent: intent.clone(), health_delta: 0.0 });
        rig.step(1);
        assert_eq!(rig.rope().map(|r| r.cell), Some(rope.cell), "{yaw} {pitch}: the old rope holds");
    }
}

/// B2 (fix round) — a Mirror Q-drop is a commit of the window: with one hook in the hotbar and one
/// in the off-hand and a waiting payment that takes a hook, dropping the hotbar hook makes the
/// waiting payment take the off-hand's, and the rope is let go AT the drop, before any step.
#[test]
fn a_q_drop_that_moves_a_waiting_payment_onto_the_off_hand_hook_lets_go_at_the_drop() {
    let mut rig = Rig::hooked("q-drop-commit");
    rig.sp().inventory.set_slot(0, Some(hook()));
    let now = rig.hs.server.tick_counter;
    let take = crate::window_events::WindowEvent::Take {
        slot: 0,
        hand: crate::hands::Hand::Main,
        item: hook().item,
        n: 1,
        how: "test",
    };
    crate::window_events::queue(rig.sp(), take, now);
    assert!(rig.rope().is_some(), "the waiting payment takes the hotbar hook: the off-hand keeps its own");
    let item = hook().item;
    let (held_kind, held_id) = crate::inventory::item_to_ref(&item).to_wire();
    rig.client.send_to_server(&protocol::serialize_packet(
        protocol::PacketType::ItemAction,
        &protocol::ItemActionPacket {
            seq: 1,
            events_applied: 0,
            action: protocol::ItemAction::Drop { hotbar_slot: 0, held_kind, held_id, held_full: crate::inventory::item_to_wire_full(&item) },
            hand: crate::hands::Hand::Main,
        },
    ));
    rig.hs.tick();
    assert_eq!(rig.sp().possession.drops, 1, "the hotbar hook was dropped");
    assert!(rig.sp().inventory.slot(0).is_none());
    assert!(rig.rope().is_none(), "the waiting payment now takes the off-hand hook: let go at the drop");
}
