//! Tier 3 S8g-2 step 5 (plan `s8g2-plan-final.md` §9, owner call 4) — the grappling hook in the
//! Keep checkpoint. Guarantee: a checkpoint captured and restored in the harness continues bit for
//! bit, the rope and the queued grapple edges included. No promise for a returning player: a
//! restored body is still simulated until a session attaches, and an attach builds a fresh body
//! with no rope. Never in a save, a sidecar, an export or a replay.

use glam::Vec3;

use super::authority_checkpoint::{persist_and_checkpoint, restore, sign_in};
use super::twin_run::add_joiner;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::ItemStack;
use crate::player_intent::PlayerIntent;
use crate::save::WorldsRootGuard;
use crate::server::QueuedInput;
use crate::test_harness::{TestConfig, TestHost};

const SEED: u32 = 4242;
/// The stone floor's height (above every v2 column, as the twin fixture's platform).
const FLOOR_Y: i32 = 100;
/// The wall the climber hooks, in front of it along +z.
const WALL_Z: i32 = 12;

fn hook() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::GrapplingHook, ToolMaterial::Wood))
}

/// One signed-in joiner on a stone floor, a hook in its off-hand, looking along +z at a wall.
fn climber(name: &str) -> (TestHost, usize) {
    let mut h = TestHost::start_seeded(
        TestConfig { seed: SEED, world_name: name.to_string(), do_initial_load: true, ..TestConfig::default() },
        2,
    );
    h.server.difficulty = crate::survival::Difficulty::Peaceful;
    for x in -4..12 {
        for z in -4..WALL_Z {
            h.set_block(x, FLOOR_Y, z, block::STONE);
            for y in FLOOR_Y + 1..FLOOR_Y + 16 {
                h.set_block(x, y, z, block::AIR);
            }
        }
        for y in FLOOR_Y + 1..FLOOR_Y + 16 {
            h.set_block(x, y, WALL_Z, block::STONE);
        }
    }
    let slot = add_joiner(&mut h, Vec3::new(4.5, (FLOOR_Y + 1) as f32, 4.5));
    sign_in(&mut h);
    let sp = &mut h.server.players[slot];
    sp.offhand = Some(hook());
    sp.yaw = std::f32::consts::PI;
    sp.pitch = 0.0;
    h.server.ecs.clear();
    (h, slot)
}

fn queue(h: &mut TestHost, slot: usize, intent: PlayerIntent) {
    let sp = &mut h.server.players[slot];
    sp.queue_input(QueuedInput { seq: 0, yaw: std::f32::consts::PI, pitch: 0.0, intent, health_delta: 0.0 });
}

fn fire() -> PlayerIntent {
    PlayerIntent { grapple_fire: true, ..Default::default() }
}

fn release() -> PlayerIntent {
    PlayerIntent { grapple_release: true, ..Default::default() }
}

fn reel_in() -> PlayerIntent {
    PlayerIntent { jump_held: true, ..Default::default() }
}

fn reel_out() -> PlayerIntent {
    PlayerIntent { sneak: true, ..Default::default() }
}

/// The scripted input for tick `t`: fire, reel in, reel out, hang, let go, wait; again.
fn script(t: u64) -> PlayerIntent {
    match t % 40 {
        0 => fire(),
        1..=14 => reel_in(),
        15..=24 => reel_out(),
        30 => release(),
        _ => PlayerIntent::default(),
    }
}

fn players_digest(h: &TestHost) -> [u8; 32] {
    h.server.sim_digest_sections()["players"]
}

/// The edges of every input the body holds, held then queued.
fn queued_edges(h: &TestHost, slot: usize) -> Vec<(bool, bool)> {
    let sp = &h.server.players[slot];
    sp.pending_intent.iter().chain(sp.intent_queue.iter()).map(|q| (q.intent.grapple_fire, q.intent.grapple_release)).collect()
}

/// Plan §9 / §13 step 5 — a joiner hanging from a real hook (fired from its copy's off-hand, not
/// set by hand) with a fire, a let-go and a reel queued behind it: the checkpoint restores the
/// rope and every queued edge, the very next step is equal (the queued let-go lets go on both),
/// and 120 scripted ticks of fire, reel and let-go after it stay equal tick by tick.
#[test]
fn checkpoint_capture_restore_next_step_equal_with_rope_and_queued_edges() {
    let _root = WorldsRootGuard::new("s8g2-ckpt-rope-continue");
    let (mut a, slot) = climber("s8g2-ckpt-rope-continue");
    queue(&mut a, slot, fire());
    a.tick(1);
    for _ in 0..6 {
        queue(&mut a, slot, reel_in());
        a.tick(1);
    }
    let hung = a.server.players[slot].player.rope.expect("the hook caught the wall");
    assert_eq!(hung.cell.z, WALL_Z, "on the wall");
    // Queued behind the live rope: a reel, a let-go, then a fire.
    queue(&mut a, slot, reel_in());
    queue(&mut a, slot, release());
    queue(&mut a, slot, fire());
    let edges = queued_edges(&a, slot);
    assert!(edges.contains(&(false, true)) && edges.contains(&(true, false)), "the edges are queued: {edges:?}");

    let bytes = persist_and_checkpoint(&mut a);
    let mut b = TestHost::adopt(restore(&a, &bytes).expect("restores"));
    b.server.ecs.clear();
    a.server.ecs.clear();
    let (sa, sb) = (&a.server.players[slot], &b.server.players[slot]);
    assert_eq!(sb.player.rope, Some(hung), "the rope comes back");
    assert_eq!(queued_edges(&b, slot), edges, "every queued edge comes back");
    assert_eq!((sb.body_epoch, sb.epoch_from, sb.death_fenced), (sa.body_epoch, sa.epoch_from, sa.death_fenced), "the epoch");
    assert_eq!(players_digest(&a), players_digest(&b), "straight after the restore");

    a.tick(1);
    b.tick(1);
    assert_eq!(a.server.players[slot].player.rope, b.server.players[slot].player.rope, "the next step");
    assert_eq!(players_digest(&a), players_digest(&b), "the next step");

    let (mut let_go, mut rehooked, mut lengths) = (false, false, Vec::new());
    for t in 1..=120u64 {
        queue(&mut a, slot, script(t));
        queue(&mut b, slot, script(t));
        a.tick(1);
        b.tick(1);
        let rope = a.server.players[slot].player.rope;
        assert_eq!(rope, b.server.players[slot].player.rope, "tick {t}: the rope");
        assert_eq!(a.server.players[slot].player.pos, b.server.players[slot].player.pos, "tick {t}: the body");
        assert_eq!(players_digest(&a), players_digest(&b), "tick {t}: the players section");
        match rope {
            None => let_go = true,
            Some(r) => {
                rehooked |= let_go;
                lengths.push(r.length);
            }
        }
    }
    // The comparison isn't idle: the rope let go, hooked again and changed length.
    assert!(let_go && rehooked, "let go {let_go}, hooked again {rehooked}");
    assert!(lengths.iter().any(|l| (l - lengths[0]).abs() > 0.5), "the rope reeled: {lengths:?}");
}

/// Plan §9 — the same guarantee named for the hook itself: a hook really in the copy's off-hand
/// and a live, taut rope pulling the body, captured mid-reel, continue equal (here with nothing
/// queued, so the rope alone carries the next steps).
#[test]
fn checkpoint_with_a_real_offhand_hook_and_live_rope_continues_equal() {
    let _root = WorldsRootGuard::new("s8g2-ckpt-rope-live");
    let (mut a, slot) = climber("s8g2-ckpt-rope-live");
    queue(&mut a, slot, fire());
    a.tick(1);
    let mut taut = false;
    for _ in 0..12 {
        queue(&mut a, slot, reel_in());
        a.tick(1);
        taut |= a.server.players[slot].player.rope.is_some_and(|r| r.taut);
    }
    let live = a.server.players[slot].player.rope.expect("a live rope");
    assert!(taut, "the rope pulled");
    assert!(a.server.players[slot].pending_intent.is_none() && a.server.players[slot].intent_queue.is_empty(), "nothing queued");
    let bytes = persist_and_checkpoint(&mut a);
    let mut b = TestHost::adopt(restore(&a, &bytes).expect("restores"));
    a.server.ecs.clear();
    b.server.ecs.clear();
    assert_eq!(b.server.players[slot].player.rope, Some(live));
    assert_eq!(players_digest(&a), players_digest(&b));
    for t in 0..30 {
        queue(&mut a, slot, reel_in());
        queue(&mut b, slot, reel_in());
        a.tick(1);
        b.tick(1);
        assert!(a.server.players[slot].player.rope.is_some(), "tick {t}: still hanging");
        assert_eq!(a.server.players[slot].player.rope, b.server.players[slot].player.rope, "tick {t}");
        assert_eq!(players_digest(&a), players_digest(&b), "tick {t}");
    }
}

/// Plan §9 — a capture after a let-go, and a capture after a death on the rope, restore no rope,
/// and the body epoch the death fenced (with its first input and the fence itself) comes back, so
/// an input authored for the body before the death is judged the same after the restore.
#[test]
fn checkpoint_of_a_cut_or_dead_capture_restores_no_rope() {
    let _root = WorldsRootGuard::new("s8g2-ckpt-rope-cut");
    // A let-go.
    let (mut a, slot) = climber("s8g2-ckpt-rope-cut");
    queue(&mut a, slot, fire());
    a.tick(1);
    assert!(a.server.players[slot].player.rope.is_some(), "hooked");
    queue(&mut a, slot, release());
    a.tick(1);
    assert!(a.server.players[slot].player.rope.is_none(), "let go");
    let bytes = persist_and_checkpoint(&mut a);
    let b = TestHost::adopt(restore(&a, &bytes).expect("restores"));
    assert_eq!(b.server.players[slot].player.rope, None, "a cut capture restores no rope");
    assert_eq!(players_digest(&a), players_digest(&b));

    // A death on the rope.
    let (mut a, slot) = climber("s8g2-ckpt-rope-dead");
    queue(&mut a, slot, fire());
    a.tick(1);
    assert!(a.server.players[slot].player.rope.is_some(), "hooked");
    let epoch = a.server.players[slot].body_epoch;
    a.server.players[slot].combat.take_damage(1000.0);
    a.tick(1);
    let sa = &a.server.players[slot];
    assert!(sa.combat.dead && sa.death_fenced, "dead and fenced");
    assert_eq!(sa.body_epoch, epoch.wrapping_add(1), "the death moved the epoch");
    assert!(sa.player.rope.is_none(), "the death let go");
    let bytes = persist_and_checkpoint(&mut a);
    let mut b = TestHost::adopt(restore(&a, &bytes).expect("restores"));
    let (sa, sb) = (&a.server.players[slot], &b.server.players[slot]);
    assert_eq!(sb.player.rope, None, "a dead capture restores no rope");
    assert_eq!((sb.body_epoch, sb.epoch_from, sb.death_fenced), (sa.body_epoch, sa.epoch_from, true), "the fenced epoch");
    assert_eq!(players_digest(&a), players_digest(&b));
    // The fence holds after the restore: one more tick fences nothing again on either.
    a.server.ecs.clear();
    b.server.ecs.clear();
    a.tick(1);
    b.tick(1);
    assert_eq!(b.server.players[slot].body_epoch, epoch.wrapping_add(1), "fenced once, not again");
    assert_eq!(players_digest(&a), players_digest(&b));
}

/// Plan §9 — restore and attach are separate boundaries. The restored body is still simulated
/// (its rope holds and reels on the restored dedicated server), and a session that attaches to
/// the slot gets a fresh body: no rope, epoch 0, nothing queued, and its own body echo carries no
/// rope. Shipping Keep never calls the restore; this is the harness's guarantee only.
#[test]
fn restore_then_attach_are_separate_boundaries_attach_has_no_rope() {
    use super::joiner_authority::{join_guest, report_window_events};
    use crate::hosted_server::{HostedServer, RemoteTransport};
    use crate::protocol;
    use crate::transport::ClientTransport;

    let name = format!("s8g2-ckpt-rope-attach-{}", std::process::id());
    let _root = WorldsRootGuard::new(&name);
    let mut hs = HostedServer::start(0, name, 42, 0, RemoteTransport::WebSocket { port: 0 }).expect("dedicated server starts");
    hs.server.ecs.clear();
    let (client, slot) = join_guest(&mut hs, "Climber");
    let mut world = std::mem::replace(&mut hs.server.world, crate::world::World::new());
    super::joiners_act::floor_and_stand(&mut world, &mut hs, slot);
    for x in 32..=48 {
        for y in 79..=88 {
            world.set_block(x, y, 45, block::STONE);
        }
    }
    hs.server.world = world;
    let quiet = |hs: &mut HostedServer| {
        hs.server.column_streamer = None;
        hs.server.column_refill_per_tick = 0;
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
    };
    quiet(&mut hs);
    report_window_events(&client);
    hs.tick();
    let sp = &mut hs.server.players[slot];
    sp.offhand = Some(hook());
    sp.queue_input(QueuedInput { seq: 0, yaw: std::f32::consts::PI, pitch: 0.0, intent: fire(), health_delta: 0.0 });
    hs.tick();
    let hung = hs.server.players[slot].player.rope.expect("hooked on the server body");

    hs.server.persist_authority().expect("persists");
    let bytes = hs.server.checkpoint().expect("checkpoints");
    let restored = crate::server::GameServer::restore_from_checkpoint(
        &hs.server.authority_config(),
        &bytes,
        &crate::save::world_dir(&hs.server.world_name),
    )
    .expect("restores");
    assert_eq!(restored.players[slot].player.rope, Some(hung), "the restore carries the rope");
    hs.server = restored;
    quiet(&mut hs);
    hs.server.ecs.clear();

    // Before an attach the restored body is simulated: it still hangs, and reels.
    for _ in 0..5 {
        hs.server.players[slot].queue_input(QueuedInput {
            seq: 0,
            yaw: std::f32::consts::PI,
            pitch: 0.0,
            intent: reel_in(),
            health_delta: 0.0,
        });
        hs.tick();
    }
    let reeled = hs.server.players[slot].player.rope.expect("the restored body still hangs");
    assert!(reeled.length < hung.length, "and reels: {} then {}", hung.length, reeled.length);

    // The attach: the session leaves, and a returning one takes the slot with a fresh body.
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Disconnect, &()));
    hs.tick();
    hs.tick();
    let (again, back) = join_guest(&mut hs, "Climber");
    assert_eq!(back, slot, "the freed slot is reused");
    let sp = &hs.server.players[slot];
    assert_eq!(sp.player.rope, None, "an attach has no rope");
    assert_eq!((sp.body_epoch, sp.epoch_from), (0, 0), "and a fresh epoch");
    assert!(sp.pending_intent.is_none() && sp.intent_queue.is_empty(), "and nothing queued");
    hs.tick();
    let mut bodies = Vec::new();
    while let Some(pkt) = again.try_recv_from_server() {
        if let Some((protocol::PacketType::StateUpdate, payload)) = protocol::deserialize_header(&pkt)
            && let Ok(s) = protocol::safe_deserialize::<protocol::StateUpdatePacket>(payload)
            && let Some(body) = s.own_body
        {
            bodies.push(body);
        }
    }
    assert!(!bodies.is_empty() && bodies.iter().all(|b| b.rope.is_none()), "its echo carries no rope: {bodies:?}");
}

/// Plan §9 — the rope is never in a save, a sidecar, an export or a replay. Behaviour: a joiner
/// saved while hanging reads back from its sidecar with no rope (and so does the host's own world
/// open). Tripwire: the four persisted forms' source names no rope at all, so a field added to
/// any of them fails here first.
#[test]
fn save_sidecar_export_never_carry_a_rope() {
    let _root = WorldsRootGuard::new("s8g2-ckpt-rope-save");
    let (mut a, slot) = climber("s8g2-ckpt-rope-save");
    queue(&mut a, slot, fire());
    a.tick(1);
    assert!(a.server.players[slot].player.rope.is_some(), "hooked");
    a.server.try_save().expect("the world saves while the joiner hangs");
    let pk = a.server.players[slot].verified_pubkey.expect("signed in");
    let record = crate::joiner_save::JoinerSave::decode(&std::fs::read(a.server.joiner_path(pk)).expect("a sidecar"));
    assert!(record.is_ok(), "the sidecar reads");
    // A fresh server on the same folder loads the joiner's record onto a new body: no rope.
    let mut fresh = TestHost::start_seeded(
        TestConfig { seed: SEED, world_name: "s8g2-ckpt-rope-save".to_string(), do_initial_load: true, ..TestConfig::default() },
        1,
    );
    let again = add_joiner(&mut fresh, Vec3::new(4.5, (FLOOR_Y + 1) as f32, 4.5));
    fresh.server.players[again].verified_pubkey = Some(pk);
    assert!(fresh.server.load_joiner(again).is_some(), "the joiner reads");
    assert_eq!(fresh.server.players[again].player.rope, None, "a sidecar carries no rope");

    for (file, src) in [
        ("save.rs", include_str!("../save.rs")),
        ("joiner_save.rs", include_str!("../joiner_save.rs")),
        ("world_archive.rs", include_str!("../world_archive.rs")),
        ("replay.rs", include_str!("../replay.rs")),
    ] {
        let named = src.match_indices("rope").any(|(at, _)| {
            let before = src[..at].chars().next_back();
            let after = src[at + 4..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric()) && !after.is_some_and(|c| c.is_alphanumeric())
        });
        assert!(!named, "{file} names a rope: a persisted form may now carry one (plan §9)");
    }
}

/// S8g-2 fix round (independent diff review, major 1) — the checkpoint with its players record changed
/// by `edit` on the climber's slot, bound and resealed (the digests and the seal all vouch for
/// it), restored. Every field still reads on its own; only the slot as a whole is impossible.
fn restore_edited(
    h: &TestHost,
    bytes: &[u8],
    slot: usize,
    edit: impl FnOnce(&mut crate::server::ServerPlayer),
) -> Result<crate::server::GameServer, crate::authority_checkpoint::RestoreError> {
    let players = crate::authority_checkpoint::players_record_with(&h.server, |p| edit(&mut p[slot]));
    restore(h, &crate::authority_checkpoint::rebind_state(&h.server, bytes, b'u', players))
}

fn assert_refused(h: &TestHost, bytes: &[u8], slot: usize, what: &str, needle: &str, edit: impl FnOnce(&mut crate::server::ServerPlayer)) {
    match restore_edited(h, bytes, slot, edit).err() {
        Some(crate::authority_checkpoint::RestoreError::InvalidCheckpoint(why)) => {
            assert!(why.contains(needle), "{what}: refused, but for this: {why}");
        }
        other => panic!("{what}: expected InvalidCheckpoint, got {other:?}"),
    }
}

fn assert_restores(h: &TestHost, bytes: &[u8], slot: usize, what: &str, edit: impl FnOnce(&mut crate::server::ServerPlayer)) {
    if let Err(e) = restore_edited(h, bytes, slot, edit) {
        panic!("{what}: a body a server could hold is refused: {e:?}");
    }
}

/// S8g-2 fix round (independent diff review, major 1) — a restore refuses a rope or a fence the
/// server's own rope code could never have left: a rope on a dead body or a fenced one, on a body
/// the server does not step, on a joiner with no hook in its copy's effective off-hand, or
/// stretched past the break (`grapple::breaks`, the final rope check every tick ends with); and a
/// body epoch that starts past the next input (`fence_body` starts it at `last_input_tick + 1`).
/// Each is refused cleanly as an invalid checkpoint, never a panic, and the control beside each
/// (the edge a server can reach) restores.
#[test]
fn restore_refuses_a_rope_or_fence_no_server_could_hold() {
    let _root = WorldsRootGuard::new("s8g2-ckpt-rope-impossible");
    let (mut a, slot) = climber("s8g2-ckpt-rope-impossible");
    queue(&mut a, slot, fire());
    a.tick(1);
    let rope = a.server.players[slot].player.rope.expect("hooked");
    let bytes = persist_and_checkpoint(&mut a);
    assert_restores(&a, &bytes, slot, "the capture as it is", |_| {});

    assert_refused(&a, &bytes, slot, "a rope on a dead body", "a rope on a dead or fenced body", |sp| sp.combat.dead = true);
    assert_refused(&a, &bytes, slot, "a rope on a fenced body", "a rope on a dead or fenced body", |sp| sp.death_fenced = true);
    assert_refused(&a, &bytes, slot, "a rope on a body the server doesn't step", "a rope on a body the server doesn't step", |sp| {
        sp.server_simulated = false
    });
    assert_refused(&a, &bytes, slot, "a joiner's rope with an empty off-hand", "a rope with no hook in the off-hand", |sp| sp.offhand = None);
    assert_refused(&a, &bytes, slot, "a joiner's rope with a pickaxe in the off-hand", "a rope with no hook in the off-hand", |sp| {
        sp.offhand = Some(ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Wood)))
    });
    assert_restores(&a, &bytes, slot, "a hook in the main hand too", |sp| sp.inventory.set_slot(sp.hotbar_slot, Some(hook())));

    // The hand `CUT_SLACK + 0.5` past the rope's length is past the break; `CUT_SLACK - 0.5` holds.
    let at = |past: f32| rope.anchor() - crate::grapple::HAND - Vec3::Z * (rope.length + past);
    assert_refused(&a, &bytes, slot, "a rope past its break", "a rope stretched past its break", |sp| {
        sp.player.pos = at(crate::grapple::CUT_SLACK + 0.5)
    });
    assert_restores(&a, &bytes, slot, "a rope stretched within its slack", |sp| sp.player.pos = at(crate::grapple::CUT_SLACK - 0.5));

    // The epoch: from the next input at most, a rope or none.
    assert_refused(&a, &bytes, slot, "an epoch from two inputs on", "a body epoch that starts past its next input", |sp| {
        sp.epoch_from = sp.last_input_tick + 2
    });
    assert_restores(&a, &bytes, slot, "an epoch from the next input", |sp| sp.epoch_from = sp.last_input_tick + 1);
    assert_refused(&a, &bytes, slot, "an epoch past the end", "a body epoch that starts past its next input", |sp| {
        sp.player.rope = None;
        sp.last_input_tick = 7;
        sp.epoch_from = u64::MAX;
    });
    assert_restores(&a, &bytes, slot, "an epoch at the end", |sp| {
        sp.last_input_tick = u64::MAX;
        sp.epoch_from = u64::MAX;
    });
    // A dead, fenced body with no rope is what a death leaves: it restores.
    assert_restores(&a, &bytes, slot, "dead and fenced with no rope", |sp| {
        sp.player.rope = None;
        sp.combat.dead = true;
        sp.death_fenced = true;
    });
}

/// S8g-2 fix round (independent diff review, major 3, pre-existing) — step credit past the bank
/// (`MAX_STEP_CREDIT`) is refused at restore, cleanly; the bank itself restores.
#[test]
fn restore_refuses_step_credit_past_the_bank() {
    let _root = WorldsRootGuard::new("s8g2-ckpt-step-credit");
    let (mut a, slot) = climber("s8g2-ckpt-step-credit");
    a.tick(1);
    let bytes = persist_and_checkpoint(&mut a);
    let bank = crate::server::MAX_STEP_CREDIT;
    assert_restores(&a, &bytes, slot, "a full bank", |sp| sp.step_credit = bank);
    for credit in [bank + 1, u32::MAX] {
        assert_refused(&a, &bytes, slot, &format!("credit {credit}"), "step credit past the bank", |sp| sp.step_credit = credit);
    }
}

/// S8g-2 fix round (independent diff review, major 3, defence in depth) — a body holding the most
/// credit a `u32` can hold steps without an overflow panic, and the bank is clamped.
#[test]
fn a_body_with_credit_at_u32_max_steps_without_overflow() {
    let _root = WorldsRootGuard::new("s8g2-step-credit-max");
    let (mut a, slot) = climber("s8g2-step-credit-max");
    a.server.players[slot].step_credit = u32::MAX;
    queue(&mut a, slot, PlayerIntent::default());
    a.tick(1);
    assert!(a.server.players[slot].step_credit <= crate::server::MAX_STEP_CREDIT, "the bank is clamped");
}
