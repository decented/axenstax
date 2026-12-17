//! Tier 3 S8g-2 step 6 (plan `s8g2-plan-final.md` §13 step 6) — the grappling hook in joined
//! play through the REAL client (frame, step, send, poll, reconcile) against a real dedicated
//! server, and on lending and `--no-lend` hosts. Ignored: needs a GPU adapter. Run by name,
//! at most 10 a batch: `cargo test --lib -- --ignored --exact --test-threads=1 <names>`.
use super::*;
use crate::action_identity::InventoryMode;
use crate::block;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::ItemStack;
use crate::transport::ClientTransport as _;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

fn hook() -> ItemStack {
    ItemStack::new_tool(Tool::new(ToolType::GrapplingHook, ToolMaterial::Wood))
}

/// A joined Survival client and its dedicated server, in a room on both copies: a stone pad, air
/// 12 high, a stone ceiling cell 9 above the feet and a wall at x + 3; stone in the main hand and
/// the hook in the off-hand of both the client's window and the server's copy.
struct Joined {
    hg: HeadlessGame,
    server: crate::hosted_server::HostedServer,
    slot: usize,
    feet: [i32; 3],
}

fn joined(tag: &str, mode: InventoryMode) -> Joined {
    isolate_saves();
    let (mut hg, mut server, slot) = joined_window_client_mode(tag, mode);
    let feet = clear_pad(&mut hg, Some(&mut server));
    for w in [&mut hg.state.world, &mut server.server.world] {
        for y in feet[1]..feet[1] + 12 {
            for x in feet[0] - 4..=feet[0] + 4 {
                for z in feet[2] - 4..=feet[2] + 4 {
                    w.set_block(x, y, z, block::AIR);
                }
            }
            w.set_block(feet[0] + 3, y, feet[2], block::STONE);
        }
        w.set_block(feet[0], feet[1] + 9, feet[2], block::STONE);
    }
    let p = &mut hg.state.players[0];
    p.hotbar_slot = 0;
    p.inventory.set_slot(0, Some(ItemStack::new_block(block::STONE, 16)));
    p.offhand = Some(hook());
    let sp = &mut server.server.players[slot];
    sp.hotbar_slot = 0;
    sp.inventory.set_slot(0, Some(ItemStack::new_block(block::STONE, 16)));
    sp.offhand = Some(hook());
    hg.state.input.cursor_captured = true;
    // The fixture's frames ran fixed steps of their own beside its ticks, so the client sent
    // faster than the server stepped and the server's input queue stands full
    // (`MAX_QUEUED_INTENTS`): a fire queued there would be dropped at the overflow (plan §7, by
    // design). Drain it, then step one to one, as a real client and server do.
    for _ in 0..crate::server::MAX_QUEUED_INTENTS + 4 {
        server.tick();
    }
    let mut j = Joined { hg, server, slot, feet };
    j.steps(4);
    let backlog = j.server.server.players[slot].intent_queue.len();
    assert!(backlog < crate::server::MAX_QUEUED_INTENTS / 2, "the server keeps pace: {backlog} queued");
    j
}

/// One frame that runs no fixed step: the input and latch paths only.
fn frame0(hg: &mut HeadlessGame) {
    hg.state.tick_accumulator = std::time::Duration::ZERO;
    hg.state.last_tick = web_time::Instant::now();
    hg.frames(1);
}

impl Joined {
    /// `n` logical ticks, as the main loop runs them: the server's step, then one client frame
    /// with exactly one fixed step due (the step, its input send, then the frame's input and
    /// mining paths). The client never sends faster than the server steps.
    fn steps(&mut self, n: u32) {
        for _ in 0..n {
            self.server.tick();
            self.hg.state.tick_accumulator = crate::TICK_DURATION;
            self.hg.state.last_tick = web_time::Instant::now();
            self.hg.frames(1);
        }
    }

    /// `n` client fixed steps, each with its send (exactly one input each: no frame's real-time
    /// accumulator can add a step), and NO server tick: a host whose game thread has stalled
    /// while its joiner's inputs keep arriving.
    fn client_steps(&mut self, n: u32) {
        for _ in 0..n {
            self.hg.ticks(1);
            self.hg.state.network_send_input();
        }
    }

    /// The fire edges of the inputs the server holds for this joiner, held then queued.
    fn server_queued_fires(&self) -> usize {
        let sp = &self.server.server.players[self.slot];
        sp.pending_intent.iter().chain(sp.intent_queue.iter()).filter(|q| q.intent.grapple_fire).count()
    }

    fn until(&mut self, what: &str, max: u32, done: impl Fn(&Self) -> bool) {
        for _ in 0..max {
            if done(self) {
                return;
            }
            self.steps(1);
        }
        let sp = &self.server.server.players[self.slot];
        assert!(
            done(self),
            "never reached in {max} steps: {what} (client rope {:?}, server rope {:?}, queued {}, server epoch {}, client epoch {})",
            self.client_rope(),
            sp.player.rope,
            sp.intent_queue.len(),
            sp.body_epoch,
            self.hg.state.own_prediction.epoch()
        );
    }

    fn client_rope(&self) -> Option<crate::grapple::Rope> {
        self.hg.state.players[0].player.rope
    }

    fn server_rope(&self) -> Option<crate::grapple::Rope> {
        self.server.server.players[self.slot].player.rope
    }

    fn ceiling(&self) -> [i32; 3] {
        [self.feet[0], self.feet[1] + 9, self.feet[2]]
    }

    /// One press of `key` through the real frame path, sent with the next step.
    fn press(&mut self, key: KeyCode) {
        self.hg.state.input.key_pressed(key);
        self.steps(1);
        self.hg.state.input.key_released(key);
    }

    fn aim_up(&mut self) {
        self.hg.state.players[0].camera.pitch = 1.55;
    }

    /// G at the ceiling, until both copies hang from it.
    fn hook_ceiling(&mut self) {
        self.aim_up();
        self.press(KeyCode::KeyG);
        let ceiling = self.ceiling();
        self.until("both copies hang from the ceiling", 20, |j| {
            j.server_rope().is_some_and(|r| r.cell.to_array() == ceiling) && j.client_rope().is_some_and(|r| r.cell.to_array() == ceiling)
        });
    }

    /// Space held until the server's body is `above` blocks over the floor, then let go of Space.
    fn reel_up(&mut self, above: f32) {
        let floor = self.feet[1] as f32;
        self.hg.state.input.key_pressed(KeyCode::Space);
        self.until("reeled up", 300, |j| j.server.server.players[j.slot].player.pos.y > floor + above);
        self.hg.state.input.key_released(KeyCode::Space);
        self.steps(10);
    }

    fn server_health(&self) -> f32 {
        self.server.server.players[self.slot].combat.health
    }

    fn click(&mut self, button: MouseButton) {
        self.hg.state.players[0].place_cooldown = 0;
        self.hg.state.input.mouse_button_pressed(button);
        self.steps(1);
        self.hg.state.input.mouse_button_released(button);
    }

    fn server_block(&self, c: [i32; 3]) -> crate::block::BlockId {
        self.server.server.world.get_block(c[0], c[1], c[2])
    }
}

fn aim_cell(hg: &mut HeadlessGame, c: [i32; 3]) {
    aim_at(hg, glam::Vec3::new(c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5));
}

/// Hang, then place a stone on the wall and break it while suspended, with the rope kept on both
/// copies throughout (Mirror and Strict).
fn hang_place_break(tag: &str, mode: InventoryMode) {
    let mut j = joined(tag, mode);
    j.hook_ceiling();
    j.reel_up(2.5);
    assert!(j.server_rope().is_some() && j.client_rope().is_some(), "hanging on both");
    let y = j.server.server.players[j.slot].player.pos.y;
    let cell = [j.feet[0] + 2, y.floor() as i32 + 1, j.feet[2]];
    aim_at(&mut j.hg, glam::Vec3::new(j.feet[0] as f32 + 3.0, cell[1] as f32 + 0.5, j.feet[2] as f32 + 0.5));
    j.click(MouseButton::Right);
    j.until("placed on the authority", 40, |j| j.server_block(cell) == block::STONE);
    assert!(j.server_rope().is_some() && j.client_rope().is_some(), "placing keeps the rope");
    aim_cell(&mut j.hg, cell);
    j.hg.state.input.mouse_button_pressed(MouseButton::Left);
    j.until("broken on the authority", 600, |j| j.server_block(cell) == block::AIR);
    j.hg.state.input.mouse_button_released(MouseButton::Left);
    j.steps(4);
    assert_eq!(j.hg.state.world.get_block(cell[0], cell[1], cell[2]), block::AIR, "and on the client");
    assert!(j.server_rope().is_some() && j.client_rope().is_some(), "breaking keeps the rope");
    assert!(j.hg.state.remote_client.as_ref().is_some_and(|rc| rc.is_connected()), "no disconnect");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_hang_place_break_mirror() {
    hang_place_break("grapple-j-hpb-mirror", InventoryMode::Mirror);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_hang_place_break_strict() {
    hang_place_break("grapple-j-hpb-strict", InventoryMode::Strict);
}

/// G on a joined seat latches like any seat's, is taken by the step (the client predicts the
/// rope at once) and reaches the wire: the server's body hangs from the same cell a step later.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_g_latches_and_reaches_the_wire() {
    let mut j = joined("grapple-j-wire", InventoryMode::Mirror);
    j.aim_up();
    j.press(KeyCode::KeyG);
    assert!(j.hg.state.players[0].grapple_edge.is_some(), "the frame latched the press after its step");
    j.steps(1);
    assert!(j.hg.state.players[0].grapple_edge.is_none(), "the next step took the press");
    let predicted = j.client_rope().expect("the client predicts the rope in the step that took the press");
    assert_eq!(predicted.cell.to_array(), j.ceiling());
    assert_eq!(j.server_rope(), None, "the server has not stepped that input yet");
    j.until("the fire reached the server's body", 3, |j| j.server_rope().is_some());
    assert_eq!(j.server_rope().map(|r| r.cell), Some(predicted.cell), "the same cell");
    j.steps(10);
    assert_eq!(j.server_rope().map(|r| (r.cell, r.face)), j.client_rope().map(|r| (r.cell, r.face)), "the copies agree");
}

/// A taut catch takes no fall damage on the server (which lands a joiner's falls); a slack fall
/// from the same height does.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_catch_takes_no_damage_and_a_slack_fall_does() {
    let mut j = joined("grapple-j-catch", InventoryMode::Mirror);
    j.hook_ceiling();
    j.reel_up(5.0);
    // Let go, fall a few steps, catch on the ceiling again, then reel down to the floor.
    j.press(KeyCode::KeyG);
    j.until("let go on both", 10, |j| j.server_rope().is_none() && j.client_rope().is_none());
    j.steps(4);
    j.aim_up();
    j.press(KeyCode::KeyG);
    j.until("caught on the server", 20, |j| j.server_rope().is_some());
    j.hg.state.input.key_pressed(KeyCode::ShiftLeft);
    j.until("reeled down to the floor", 600, |j| j.server.server.players[j.slot].player.on_ground);
    j.hg.state.input.key_released(KeyCode::ShiftLeft);
    j.steps(10);
    assert_eq!(j.server_health(), 20.0, "a taut catch takes no fall damage");
    // A slack fall from the same height hurts.
    j.reel_up(5.0);
    j.press(KeyCode::KeyG);
    j.until("landed", 100, |j| j.server_rope().is_none() && j.server.server.players[j.slot].player.on_ground);
    j.steps(10);
    assert!(j.server_health() < 20.0, "a slack fall lands damage: {}", j.server_health());
    j.steps(10);
    assert_eq!(j.hg.state.players[0].combat.health, j.server_health(), "the client shows the server's health");
}

/// Damage keeps you on the rope (owner rule): a non-lethal hit the server lands leaves both
/// copies hanging.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_non_lethal_hit_keeps_the_rope() {
    let mut j = joined("grapple-j-hit", InventoryMode::Mirror);
    j.hook_ceiling();
    j.reel_up(2.5);
    j.server.server.players[j.slot].combat.take_damage(4.0);
    j.steps(20);
    assert!(j.server_health() < 20.0 && j.server_health() > 0.0, "hit, alive");
    assert!(j.server_rope().is_some() && j.client_rope().is_some(), "still hanging on both");
}

/// F twice (the hook to the main hand and back) lets go on both copies at the first swap's
/// commit; the hook is back in the off-hand of both, and a fresh G hooks again.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_offhand_swap_out_and_back_lets_go_on_both_copies() {
    let mut j = joined("grapple-j-swap", InventoryMode::Mirror);
    j.hook_ceiling();
    j.press(KeyCode::KeyF);
    j.press(KeyCode::KeyF);
    j.until("let go on both", 20, |j| j.server_rope().is_none() && j.client_rope().is_none());
    j.steps(10);
    assert_eq!(j.server_rope(), None, "the server never re-hangs");
    assert_eq!(j.client_rope(), None, "the client never re-hangs");
    let is_hook = |s: Option<&ItemStack>| crate::grapple::is_hook(s.map(|s| &s.item));
    assert!(is_hook(j.hg.state.players[0].offhand.as_ref()), "the hook is back in the client's off-hand");
    assert!(is_hook(j.server.server.players[j.slot].offhand.as_ref()), "and in the server's copy");
    j.hook_ceiling();
}

/// Owner call 2 — a fire the server's copy cannot back (no hook in its off-hand) is refused
/// silently: the client converges to no rope and to the server's own (uncaught) motion.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_server_without_hook_in_copy_converges_to_no_rope_and_uncaught_velocity() {
    let mut j = joined("grapple-j-nohook", InventoryMode::Mirror);
    j.server.server.players[j.slot].offhand = None;
    j.aim_up();
    j.press(KeyCode::KeyG);
    for _ in 0..30 {
        j.steps(1);
        assert_eq!(j.server_rope(), None, "the server never hangs the body");
    }
    assert_eq!(j.client_rope(), None, "the client converged to no rope");
    let (c, s) = (&j.hg.state.players[0].player, &j.server.server.players[j.slot].player);
    assert!((c.pos - s.pos).length() < 0.05, "the client's body is the server's: {} vs {}", c.pos, s.pos);
    assert!((c.velocity - s.velocity).length() < 0.05, "and moves as it does: {} vs {}", c.velocity, s.velocity);
}

/// Owner call 1 — swing reach is deferred, but stationary building at the edge of reach while
/// hanging is accepted by the authority (Mirror and Strict).
fn stationary_edge_edit(tag: &str, mode: InventoryMode) {
    let mut j = joined(tag, mode);
    j.hook_ceiling();
    j.reel_up(2.5);
    j.steps(20);
    let eye = j.hg.state.players[0].player.eye_pos();
    // A cell on the wall's west face (x + 2) as far along z as the reach allows.
    let reach = crate::REACH_DISTANCE - 0.3;
    let dx = (j.feet[0] as f32 + 3.0) - eye.x;
    let dz = (reach * reach - dx * dx).max(0.0).sqrt();
    let z = (eye.z + dz).floor() as i32;
    let cell = [j.feet[0] + 2, eye.y.floor() as i32, z.min(j.feet[2] + 4)];
    for w in [&mut j.hg.state.world, &mut j.server.server.world] {
        for zz in j.feet[2]..=j.feet[2] + 4 {
            w.set_block(j.feet[0] + 3, cell[1], zz, block::STONE);
        }
    }
    aim_at(&mut j.hg, glam::Vec3::new(j.feet[0] as f32 + 3.0, cell[1] as f32 + 0.5, cell[2] as f32 + 0.5));
    j.click(MouseButton::Right);
    j.until("placed at the edge on the authority", 40, |j| j.server_block(cell) == block::STONE);
    aim_cell(&mut j.hg, cell);
    j.hg.state.input.mouse_button_pressed(MouseButton::Left);
    j.until("broken at the edge on the authority", 600, |j| j.server_block(cell) == block::AIR);
    j.hg.state.input.mouse_button_released(MouseButton::Left);
    assert!(j.server_rope().is_some() && j.client_rope().is_some(), "still hanging");
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_stationary_edit_at_reach_edge_place_and_break_mirror() {
    stationary_edge_edit("grapple-j-edge-mirror", InventoryMode::Mirror);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_stationary_edit_at_reach_edge_place_and_break_strict() {
    stationary_edge_edit("grapple-j-edge-strict", InventoryMode::Strict);
}

/// Owner call 1 (the deferred half) — a placement the client predicted where the server's body
/// is out of reach is refused, and the client rolls it back where it can see it (the cell reads
/// air again on the client). The server's body is moved away from the client's prediction for
/// one step, as a fast swing the server sees later does.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_moving_edit_refused_rolls_back_visibly() {
    let mut j = joined("grapple-j-moving", InventoryMode::Mirror);
    j.hook_ceiling();
    j.reel_up(2.5);
    let y = j.hg.state.players[0].player.pos.y;
    let cell = [j.feet[0] + 2, y.floor() as i32 + 1, j.feet[2]];
    aim_at(&mut j.hg, glam::Vec3::new(j.feet[0] as f32 + 3.0, cell[1] as f32 + 0.5, j.feet[2] as f32 + 0.5));
    // The server's body is far from the edit when the input arrives.
    let far = j.server.server.players[j.slot].player.pos - glam::Vec3::new(9.0, 0.0, 0.0);
    j.hg.state.players[0].place_cooldown = 0;
    j.hg.state.input.mouse_button_pressed(MouseButton::Right);
    j.until("the client predicted the placement", 3, |j| j.hg.state.world.get_block(cell[0], cell[1], cell[2]) == block::STONE);
    j.hg.state.input.mouse_button_released(MouseButton::Right);
    // The edit is sent with the next step and judged at the server's step after it: the
    // server's body is out of reach for both.
    for _ in 0..3 {
        j.server.server.players[j.slot].player.pos = far;
        j.server.server.players[j.slot].player.cut_rope();
        j.steps(1);
    }
    j.until("rolled back on the client", 40, |j| j.hg.state.world.get_block(cell[0], cell[1], cell[2]) == block::AIR);
    assert_eq!(j.server_block(cell), block::AIR, "the authority refused it");
}

// ── Batch B ────────────────────────────────────────────────────────────────────────────────

/// B1 — an echo that still carries the rope, arriving after a local cut and before the cut is
/// sent, never re-hangs the client: the cut is applied after replay while it is unsent.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_echo_between_cut_and_send_never_rehangs() {
    let mut j = joined("grapple-j-echo-cut", InventoryMode::Mirror);
    j.hook_ceiling();
    j.reel_up(2.5);
    // The server ticks (its echo carries the rope), then the client's frame cuts (F), before the
    // step that sends: the echo is polled between the cut and its send.
    j.server.tick();
    j.hg.state.input.key_pressed(KeyCode::KeyF);
    frame0(&mut j.hg);
    j.hg.state.input.key_released(KeyCode::KeyF);
    assert_eq!(j.client_rope(), None, "the local cut");
    frame0(&mut j.hg);
    assert_eq!(j.client_rope(), None, "an echo with the rope does not re-hang an unsent cut");
    j.hg.ticks(1);
    j.hg.state.network_send_input();
    for t in 0..30 {
        j.steps(1);
        assert_eq!(j.client_rope(), None, "step {t}: never re-hangs");
    }
    assert_eq!(j.server_rope(), None, "the server let go too");
}

/// B1 — a fire in flight when the body dies never fires after the respawn: the death fences the
/// epoch and the fire was authored for the old body.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_death_with_unacked_fire_never_refires_after_respawn() {
    let mut j = joined("grapple-j-death-fire", InventoryMode::Mirror);
    j.aim_up();
    j.hg.state.input.key_pressed(KeyCode::KeyG);
    frame0(&mut j.hg);
    j.hg.ticks(1);
    j.hg.state.network_send_input();
    j.hg.state.input.key_released(KeyCode::KeyG);
    // The body dies before the server steps the fire.
    j.server.server.players[j.slot].combat.take_damage(1000.0);
    j.steps(1);
    j.until("dead on both", 40, |j| j.server.server.players[j.slot].combat.dead && j.hg.state.players[0].combat.dead);
    assert_eq!(j.server_rope(), None, "the dead body holds no rope");
    j.steps(crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN);
    assert!(j.hg.state.players[0].combat.request_respawn());
    j.until("alive on both", 80, |j| !j.server.server.players[j.slot].combat.dead && !j.hg.state.players[0].combat.dead);
    for t in 0..40 {
        j.steps(1);
        assert_eq!(j.server_rope(), None, "step {t}: the old fire never fires on the new body");
        assert_eq!(j.client_rope(), None, "step {t}: nor in the client's replay");
    }
}

/// B3 — a hook the server's copy never held, routed through F-swap after the client alone holds
/// it, never fires (Mirror): the authority never hangs the body.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_believed_hook_routes_never_fire() {
    let mut j = joined("grapple-j-believed", InventoryMode::Mirror);
    // The client holds the hook in its MAIN hand only; the server's copy holds it nowhere.
    j.hg.state.players[0].offhand = None;
    j.hg.state.players[0].inventory.set_slot(0, Some(hook()));
    let sp = &mut j.server.server.players[j.slot];
    sp.offhand = None;
    sp.inventory.set_slot(0, Some(ItemStack::new_block(block::STONE, 16)));
    j.steps(2);
    j.press(KeyCode::KeyF);
    j.steps(4);
    j.aim_up();
    j.press(KeyCode::KeyG);
    for t in 0..30 {
        j.steps(1);
        assert_eq!(j.server_rope(), None, "step {t}: a believed hook never fires");
    }
    assert_eq!(j.client_rope(), None, "the client converged");
    let is_hook = |s: Option<&ItemStack>| crate::grapple::is_hook(s.map(|s| &s.item));
    assert!(!is_hook(j.server.server.players[j.slot].offhand.as_ref()), "the server's copy never gained a hook");
}

/// A lending host's own seat 0 hangs through the real input, and a joiner's view (the peer list
/// in its StateUpdates) shows the rope at the seat's anchor.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_lending_host_seat_rope_reaches_the_joiners_view() {
    isolate_saves();
    let name = "harness-grapple-lend-view";
    let mut hg = HeadlessGame::boot_into_world(name);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    let seed = hg.state.biome_gen.seed;
    let hs = crate::hosted_server::HostedServer::start_host(
        1,
        name.to_string(),
        seed,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
        crate::hosted_server::HostWorld::Lent,
    )
    .expect("lending host starts");
    hg.state.hosted_server = Some(hs);
    let client = hg.state.hosted_server.as_mut().unwrap().attach_test_remote();
    let req = crate::remote_client::build_join_request_guest("Watcher", 0);
    client.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::JoinRequest, &req));
    hg.hosted_ticks(10);
    let feet = clear_pad(&mut hg, None);
    for y in feet[1]..feet[1] + 12 {
        for x in feet[0] - 4..=feet[0] + 4 {
            for z in feet[2] - 4..=feet[2] + 4 {
                hg.state.world.set_block(x, y, z, block::AIR);
            }
        }
    }
    hg.state.world.set_block(feet[0], feet[1] + 9, feet[2], block::STONE);
    hg.state.players[0].offhand = Some(hook());
    hg.state.input.cursor_captured = true;
    hg.state.players[0].camera.pitch = 1.55;
    hg.state.input.key_pressed(KeyCode::KeyG);
    hg.frames(1);
    hg.state.input.key_released(KeyCode::KeyG);
    hg.hosted_ticks(2);
    let rope = hg.state.players[0].player.rope.expect("seat 0 hangs");
    while client.try_recv_from_server().is_some() {}
    let mut seen = None;
    for _ in 0..10 {
        hg.hosted_ticks(1);
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((crate::protocol::PacketType::StateUpdate, payload)) = crate::protocol::deserialize_header(&pkt)
                && let Ok(s) = crate::protocol::safe_deserialize::<crate::protocol::StateUpdatePacket>(payload)
                && let Some(list) = s.player_ropes
            {
                seen = Some(list.into_vec());
            }
        }
    }
    let seen = seen.expect("the joiner was sent a peer list");
    assert!(
        seen.iter().any(|p| p.index == 0 && p.cell == rope.cell.to_array() && p.face == rope.face),
        "the joiner's view carries seat 0's rope: {seen:?}"
    );
}

/// A `--no-lend` host (an owning server with its own copy of the world): a Mirror joiner's fire is
/// judged on the server's copy (a hook there hangs it; none there refuses it), and the host draws
/// the joiner's rope from its loopback through the one intake.
fn no_lend_host(tag: &str) -> (HeadlessGame, crate::transport::ChannelClientTransport, usize, [i32; 3]) {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world(tag);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    let seed = hg.state.biome_gen.seed;
    let hs = crate::hosted_server::HostedServer::start_host(
        1,
        tag.to_string(),
        seed,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
        crate::hosted_server::HostWorld::Owned,
    )
    .expect("owning host starts");
    hg.state.hosted_server = Some(hs);
    let client = hg.state.hosted_server.as_mut().unwrap().attach_test_remote();
    let req = crate::remote_client::build_join_request_guest("Climber", 0);
    client.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::JoinRequest, &req));
    let mut hs = hg.state.hosted_server.take().unwrap();
    hs.tick();
    let slot = crate::hosted_server::tests::join_installed(&mut hs, &client, crate::hosted_server::HostedServer::tick).player_index as usize;
    hg.state.hosted_server = Some(hs);
    hg.hosted_ticks(10);
    while client.try_recv_from_server().is_some() {}
    let hs = hg.state.hosted_server.as_mut().unwrap();
    let at = hs.server.players[slot].player.pos;
    let feet = [at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32];
    for w in [&mut hs.server.world, &mut hg.state.world] {
        for x in feet[0] - 2..=feet[0] + 2 {
            for z in feet[2] - 2..=feet[2] + 2 {
                w.set_block(x, feet[1] - 1, z, block::STONE);
                for y in feet[1]..feet[1] + 9 {
                    w.set_block(x, y, z, block::AIR);
                }
            }
        }
        w.set_block(feet[0], feet[1] + 9, feet[2], block::STONE);
    }
    (hg, client, slot, feet)
}

/// Send the joiner's fire, looking straight up, authored for its current body.
fn joiner_fire(hg: &mut HeadlessGame, client: &crate::transport::ChannelClientTransport, slot: usize, tick: u64) {
    let sp = &hg.state.hosted_server.as_ref().unwrap().server.players[slot];
    let at = sp.player.pos;
    let input = crate::protocol::InputPacket {
        tick,
        x: at.x,
        y: at.y,
        z: at.z,
        pitch: 1.55,
        health: 20.0,
        grapple_fire: true,
        body_epoch: sp.body_epoch,
        ..Default::default()
    };
    client.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::ClientInput, &input));
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_no_lend_mirror_joiner_rope_judged_on_server_copy() {
    let _flag = crate::hosted_server::NoLendForTest::on();
    let (mut hg, client, slot, feet) = no_lend_host("harness-grapple-nolend-judged");
    // No hook in the server's copy: refused.
    joiner_fire(&mut hg, &client, slot, 1000);
    hg.hosted_ticks(3);
    assert_eq!(hg.state.hosted_server.as_ref().unwrap().server.players[slot].player.rope, None, "no hook in the copy: no rope");
    // A hook in the server's copy: it hangs from the ceiling.
    hg.state.hosted_server.as_mut().unwrap().server.players[slot].offhand = Some(hook());
    joiner_fire(&mut hg, &client, slot, 1001);
    hg.hosted_ticks(3);
    let rope = hg.state.hosted_server.as_ref().unwrap().server.players[slot].player.rope.expect("judged on the server's copy");
    assert_eq!(rope.cell.to_array(), [feet[0], feet[1] + 9, feet[2]]);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_no_lend_host_draws_its_joiners_rope() {
    let _flag = crate::hosted_server::NoLendForTest::on();
    let (mut hg, client, slot, feet) = no_lend_host("harness-grapple-nolend-draws");
    hg.state.hosted_server.as_mut().unwrap().server.players[slot].offhand = Some(hook());
    joiner_fire(&mut hg, &client, slot, 1000);
    hg.hosted_ticks(3);
    assert!(hg.state.hosted_server.as_ref().unwrap().server.players[slot].player.rope.is_some(), "the joiner hangs");
    hg.hosted_ticks(5);
    hg.frames(1);
    let entries = hg.state.peer_ropes.entries();
    assert!(
        entries.iter().any(|p| p.index == slot as u32 && p.cell == [feet[0], feet[1] + 9, feet[2]]),
        "the host draws its joiner's rope: {entries:?}"
    );
}

/// B4 — Strict is refused on a `--no-lend` host before any body exists: at selection, and at
/// admission (nothing in S8g-2 adds that case).
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_strict_refused_on_no_lend_before_a_body() {
    isolate_saves();
    let _flag = crate::hosted_server::NoLendForTest::on();
    let mut hs = crate::hosted_server::HostedServer::start_host(
        1,
        "harness-grapple-nolend-strict".to_string(),
        42,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
        crate::hosted_server::HostWorld::Owned,
    )
    .expect("owning host starts");
    let bodies = hs.server.players.len();
    assert!(hs.select_inventory_mode(InventoryMode::Strict).is_err(), "Strict is refused at selection");
    assert_eq!(hs.server.players.len(), bodies, "and no body was made");
}

/// S8g-2 fix round (independent diff review, major 2) — the overflow in production, through the real
/// client. The steady fixture above steps one to one; here the host stalls about a second while
/// the client keeps stepping and sending (20 inputs, G taken by the sixth). The host wakes,
/// admits them (`MAX_PACKETS_PER_TICK` a tick, more on a catch-up read) and its queue overflows:
/// the fire, received and then stepped past without ever running, was evicted and cancelled
/// (plan §7), never applied late. The client predicted the
/// hook and converges by the correction to no rope, the bodies agree, and the next G hangs both.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_host_stall_evicts_a_fire_and_the_client_converges() {
    let mut j = joined("grapple-j-stall", InventoryMode::Mirror);
    j.aim_up();
    j.client_steps(5);
    j.hg.state.input.key_pressed(KeyCode::KeyG);
    frame0(&mut j.hg); // the frame latches the press (no step)
    j.hg.state.input.key_released(KeyCode::KeyG);
    j.client_steps(15); // the next step takes it: the sixth input of the stall
    assert_eq!(j.client_rope().map(|r| r.cell.to_array()), Some(j.ceiling()), "the client predicted the hook");
    assert_eq!(j.server_rope(), None);
    let fire_seq = match j.hg.state.own_prediction.held_fires().as_slice() {
        &[seq] => seq,
        other => panic!("one fire went out: {other:?}"),
    };
    // What a tick evicted, at least: what the body held before it and received during it, less
    // what it holds after and the most one tick steps (`MAX_INTENTS_PER_TICK`). (An evicted input
    // is always older than the next one stepped, so `last_applied_input` never shows it.)
    let held = |j: &Joined| {
        let sp = &j.server.server.players[j.slot];
        (sp.pending_intent.iter().count() + sp.intent_queue.len()) as i64
    };
    let received = |j: &Joined| j.server.server.players[j.slot].last_input_tick as i64;
    let mut most_evicted = 0;
    for t in 0..60 {
        let (held_before, received_before) = (held(&j), received(&j));
        j.server.tick();
        let evicted = held_before + received(&j) - received_before - held(&j) - crate::server::MAX_INTENTS_PER_TICK as i64;
        most_evicted = most_evicted.max(evicted);
        assert_eq!(j.server_rope(), None, "tick {t}: the server never runs the evicted fire");
        // Then the client's frame, one to one from here.
        j.hg.state.tick_accumulator = crate::TICK_DURATION;
        j.hg.state.last_tick = web_time::Instant::now();
        j.hg.frames(1);
    }
    let sp = &j.server.server.players[j.slot];
    assert!(sp.last_applied_input > fire_seq, "the server stepped past the fire ({fire_seq}, at {})", sp.last_applied_input);
    assert!(most_evicted > 0, "the stall overflowed the queue");
    assert_eq!(j.server_queued_fires(), 0);
    assert!(sp.intent_queue.len() <= crate::server::MAX_QUEUED_INTENTS, "the backlog is bounded: {}", sp.intent_queue.len());
    assert_eq!(j.client_rope(), None, "the client converged to no rope");
    j.steps(4);
    let (client, server) = (j.hg.state.players[0].player.pos, j.server.server.players[j.slot].player.pos);
    assert!((client - server).length() < 0.05, "the bodies agree: {client} {server}");
    // Not stuck.
    j.hook_ceiling();
}

/// S8g-2 fix round (independent diff review, minor 2; plan §14 `mount_and_dismount_in_one_poll_fence_replay`)
/// — through the real client: a fire is sent, and before the server steps it the body is seated
/// and set down again, two server ticks whose updates the client takes in ONE poll (the later,
/// unseated, two epochs on). The old shot never runs on the server, the client's replay drops
/// it, neither copy hangs afterwards, and the next G hangs both.
#[test]
#[ignore = "needs a GPU adapter"]
fn game_harness_grapple_joined_mount_and_dismount_in_one_poll_fence_replay() {
    let mut j = joined("grapple-j-seat-poll", InventoryMode::Mirror);
    let epoch = j.server.server.players[j.slot].body_epoch;
    j.aim_up();
    j.hg.state.input.key_pressed(KeyCode::KeyG);
    frame0(&mut j.hg);
    j.hg.ticks(1);
    j.hg.state.network_send_input();
    j.hg.state.input.key_released(KeyCode::KeyG);
    assert_eq!(j.client_rope().map(|r| r.cell.to_array()), Some(j.ceiling()), "the client predicted the hook");
    let at = j.server.server.players[j.slot].player.pos;
    let horse = crate::entity::spawn_mob(&mut j.server.server.ecs, crate::mob::MobType::Horse, at + glam::Vec3::X);
    j.server.server.seat(j.slot, horse);
    j.server.tick();
    assert!(j.server.server.players[j.slot].riding.is_some(), "seated");
    assert_eq!(j.server_rope(), None, "the old shot did not run in the saddle");
    let server = &mut j.server.server;
    server.players[j.slot].dismount(&mut server.ecs, &server.world, &server.registry);
    server.players[j.slot].player.pos = at;
    j.server.tick();
    assert_eq!(j.server.server.players[j.slot].body_epoch, epoch.wrapping_add(2), "seat and dismount each fenced");
    // One poll takes both updates.
    frame0(&mut j.hg);
    assert_eq!(j.hg.state.own_prediction.epoch(), epoch.wrapping_add(2), "the client heard the later epoch in one poll");
    assert_eq!(j.hg.state.players[0].mirror_mount, None, "and is on its feet");
    assert_eq!(j.client_rope(), None, "the replay dropped the old shot");
    for t in 0..20 {
        j.steps(1);
        assert_eq!(j.server_rope(), None, "step {t}: the server never runs the old shot");
        assert_eq!(j.client_rope(), None, "step {t}: nor the client");
    }
    j.hook_ceiling();
}
