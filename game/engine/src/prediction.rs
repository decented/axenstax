//! Client-side prediction and server reconciliation for a joiner's own body
//! (Spec 04 §5.3).
//!
//! A joiner has ONE position: the one the server simulates from its inputs.
//! Its client still moves at once — it runs the same `Player::tick` over the
//! same input locally (prediction) — and every `StateUpdate` tells it where
//! the server's body is after the last input the server applied
//! (`last_acked_input`). [`OwnPrediction`] keeps the inputs sent since, with
//! the body each produced, and on each update:
//!
//! 1. drops the inputs the server has applied;
//! 2. if the server's body is where this client's was after that input, the
//!    two agree — nothing changes;
//! 3. otherwise it rebases onto the server's position and replays the inputs
//!    still in flight, giving where the body really is now. More than
//!    [`SNAP_DISTANCE`] from the prediction: snap. Less: the body takes the
//!    corrected state at once and the difference becomes a visual offset that
//!    decays over a few ticks ([`OwnPrediction::visual_offset`]), so a small
//!    correction glides instead of jumping.
//!
//! The physics body always holds a state `Player::tick` produced (never a
//! position part-way between two), so a correction can't leave it embedded in
//! a wall; only the camera is smoothed.
//!
//! Without an `own_body` echo the server's word is position only, and the replay takes
//! velocity, ground contact, flight and swimming from this client's own record of that input's
//! step. Tier 3 S8g-2 (plan §3, §6) adds the echo: the whole body (velocity, flags, rope) is
//! compared and rebased on, the body epoch fences replay at every life and seat transition, a
//! local let-go is never undone by a rebase (the release fence), a missing base is replaced by
//! the echo once (a synthetic record), and a gap after the acknowledgement adopts without replay.

use std::collections::VecDeque;

use glam::Vec3;

use crate::block::BlockRegistry;
use crate::physics::Player;
use crate::play_mode::PlayMode;
use crate::player_intent::PlayerIntent;
use crate::protocol::InputPacket;
use crate::remote_client::RemoteClient;
use crate::world::World;

/// Most inputs kept awaiting acknowledgement: 6.4 s at 20 TPS. Older ones are
/// dropped; an acknowledgement for one is then ignored (nothing to rebase on)
/// and the next one in range corrects as usual.
pub const HISTORY_CAP: usize = 128;

/// A corrected position further than this (blocks) from the predicted one is
/// snapped to; a nearer one is smoothed.
pub const SNAP_DISTANCE: f32 = 1.0;

/// Server and prediction within this (blocks) agree: no correction at all.
pub const AGREE_EPSILON: f32 = 1e-3;

/// Share of the visual offset kept each tick (0.6 → under 1% after 10 ticks).
pub const SMOOTH_DECAY: f32 = 0.6;

/// Offsets shorter than this (blocks) are dropped to zero.
const OFFSET_EPSILON: f32 = 1e-3;

/// Velocities within this (blocks per step, each axis) agree (S8g-2 plan §6.1).
pub const VELOCITY_EPSILON: f32 = 1e-4;
/// Rope lengths within this (blocks) agree.
pub const LENGTH_EPSILON: f32 = 1e-4;

/// The parts of the body one physics step produces and the next one reads.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BodyState {
    pos: Vec3,
    velocity: Vec3,
    on_ground: bool,
    flying: bool,
    in_water: bool,
    /// Tier 3 S8g-2 (plan §6.1) — the rope is body state: the next step reads it.
    rope: Option<crate::grapple::Rope>,
}

impl BodyState {
    fn of(p: &Player) -> Self {
        Self {
            pos: p.pos,
            velocity: p.velocity,
            on_ground: p.on_ground,
            flying: p.flying,
            in_water: p.in_water,
            rope: p.rope,
        }
    }

    /// The server's body: its position from the roster, the rest from its `own_body`.
    fn echoed(pos: Vec3, echo: &crate::protocol::OwnBody) -> Self {
        Self {
            pos,
            velocity: Vec3::from_array(echo.velocity),
            on_ground: echo.on_ground,
            flying: echo.flying,
            in_water: echo.in_water,
            rope: echo.rope.as_ref().map(crate::rope_wire::from_wire),
        }
    }

    /// Does the server's body agree with this record (plan §6.1)?
    fn agrees(&self, server: &Self) -> bool {
        (self.pos - server.pos).length() <= AGREE_EPSILON
            && (self.velocity - server.velocity).abs().max_element() <= VELOCITY_EPSILON
            && (self.on_ground, self.flying, self.in_water) == (server.on_ground, server.flying, server.in_water)
            && ropes_agree(self.rope.as_ref(), server.rope.as_ref())
    }

    fn apply_to(&self, p: &mut Player) {
        p.pos = self.pos;
        p.velocity = self.velocity;
        p.on_ground = self.on_ground;
        p.flying = self.flying;
        p.in_water = self.in_water;
        p.rope = self.rope;
    }
}

/// Two ropes agree: both none, or the same cell, face and pull, lengths within
/// [`LENGTH_EPSILON`].
fn ropes_agree(a: Option<&crate::grapple::Rope>, b: Option<&crate::grapple::Rope>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.cell == b.cell && a.face == b.face && a.taut == b.taut && (a.length - b.length).abs() <= LENGTH_EPSILON
        }
        _ => false,
    }
}

/// Tier 3 S8g-2 (plan §3.1) — the release fence: a let-go this client made with a rope out,
/// until the server has it. While it stands, a rebase that brings the server's (older) rope back
/// is cut after its replay, so a local let-go never re-hangs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReleaseFence {
    /// No let-go waiting.
    #[default]
    Clear,
    /// Let go here; not yet sent. The next input that goes out carries `grapple_release`.
    Unsent,
    /// Sent with input `seq`; clears when an echo acknowledges it.
    Sent(u64),
}

/// Most steps a fire press waits for the new body after a local transition (plan, recheck
/// major): half a second. Past it the press goes out anyway, for the epoch heard by then.
pub const FIRE_HOLD_STEPS: u32 = 10;

/// Tier 3 S8g-2 (plan §6.2, s3-4 review M1) — the intent a seat's live step runs: `intent`
/// with the fire its step made, and, for a joined client's predicted seat (`joined_seat`), an
/// anchor in a column this client does not hold kept (`terrain_unknown_holds`), exactly as the
/// replay of the same input keeps it ([`OwnPrediction::record`]). Without it a rope the server
/// caught on an unstreamed anchor survives the replay and is then dropped by the next live step.
pub fn live_step_intent(intent: &PlayerIntent, fire: bool, joined_seat: bool) -> std::borrow::Cow<'_, PlayerIntent> {
    if !fire && !joined_seat {
        return std::borrow::Cow::Borrowed(intent);
    }
    let mut stepped = intent.clone();
    stepped.grapple_fire |= fire;
    stepped.terrain_unknown_holds |= joined_seat;
    std::borrow::Cow::Owned(stepped)
}

/// Tier 3 S8g-2 (plan §12 F1/F3) — what a new connection starts with: no body epoch, base,
/// release fence or fire wait (`prediction`), no drawn peer rope (`peers`), and no let-go owed
/// from seat 0's last session (`let_go`). The body of `GameState::fresh_connection_rope_state`,
/// which every connection replacement calls before it installs its client.
pub fn fresh_connection(prediction: &mut OwnPrediction, peers: &mut crate::rope_wire::PeerRopeView, let_go: Option<&mut bool>) {
    prediction.reset();
    *peers = Default::default();
    if let Some(let_go) = let_go {
        *let_go = false;
    }
}

/// One input sent to the server, and the body this client predicted from it.
struct Sent {
    seq: u64,
    /// Exactly what the server will simulate (`PlayerIntent::from_input_packet`
    /// — clamped moves, no edge-triggered jump), not the live intent.
    intent: PlayerIntent,
    yaw: f32,
    pitch: f32,
    /// The body right after this input's step.
    after: BodyState,
    /// Tier 3 S8g-2 (s3-4 review M3) — the body epoch the input was authored for
    /// (`InputPacket.body_epoch`): its fire counts only on that body, as at the server's intake.
    epoch: u32,
}

/// What [`OwnPrediction::reconcile`] did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reconciled {
    /// Nothing to compare: no input acknowledged yet, or the acknowledged one
    /// is no longer held.
    Skipped,
    /// The server's body is where this client predicted it.
    Agreed,
    /// Corrected by `error` blocks (corrected − predicted); the camera glides.
    Smoothed { error: Vec3 },
    /// Corrected by `error` blocks, beyond [`SNAP_DISTANCE`]; no glide.
    Snapped { error: Vec3 },
}

/// A joiner's prediction of its own body. Empty (and inert) when not joined.
#[derive(Default)]
pub struct OwnPrediction {
    sent: VecDeque<Sent>,
    /// Added to the camera: where the player was last shown minus where the
    /// body now is. Decays to zero.
    visual_offset: Vec3,
    /// MP-D2c-1 — the server said we ride ([`Self::seated`]); cleared by the
    /// first [`Self::reconcile`] after.
    seated: bool,
    /// Tier 3 S8g-2 (plan §3.2) — the last body epoch an echo named, and the first input of it.
    epoch: Option<u32>,
    /// Tier 3 S8g-2 (plan §3.1) — a local let-go the server has not acknowledged.
    release: ReleaseFence,
    /// Tier 3 S8g-2 (recheck major) — a fire press waits until the body epoch heard reaches the
    /// one a local transition will bring: `(that epoch, steps left)`.
    fire_hold: Option<(u32, u32)>,
}

impl OwnPrediction {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forget everything — a new session.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Forget every held input and any glide.
    fn clear_history(&mut self) {
        self.sent.clear();
        self.visual_offset = Vec3::ZERO;
    }

    /// Tier 3 S8g-2 — the body epoch this client's inputs are authored for
    /// (`InputPacket.body_epoch`): the last one an echo named, 0 before any.
    pub fn epoch(&self) -> u32 {
        self.epoch.unwrap_or(0)
    }

    /// Tier 3 S8g-2 (plan §3.2) — the body epoch an echo names. A new one (a death, respawn,
    /// seat, dismount or night in bed on the server) fences every held input before its first:
    /// its fire was authored for the old body and is never replayed. The input itself stays held
    /// and replays without it, exactly as the server still steps it with its queued fires
    /// cleared (`ServerPlayer::fence_body`): dropping it would mispredict the movement the server
    /// makes. It ends the release fence too (the server's transition let go of its rope).
    /// Returns whether the epoch changed; the caller then adopts the echo. Seated, the caller
    /// hears it without a reconcile.
    pub fn hear_epoch(&mut self, echo: &crate::protocol::OwnBody) -> bool {
        let changed = self.epoch.is_some_and(|old| old != echo.epoch);
        // S8g-2 (s3-4 review M3) — and a held input authored for another body than the echo's,
        // whatever its seq (a late input the server received after the fence): the server's
        // intake stripped its fire (`grapple::shot_for_body`) and steps its movement.
        for s in self.sent.iter_mut() {
            if (changed && s.seq < echo.epoch_from) || !crate::grapple::shot_for_body(s.epoch, echo.epoch) {
                s.intent.grapple_fire = false;
            }
        }
        if changed {
            self.release = ReleaseFence::Clear;
        }
        self.epoch = Some(echo.epoch);
        changed
    }

    /// Tier 3 S8g-2 (plan §3.1) — this client let go of a rope out (any cause). The next input
    /// carries the release; until the server has it, no rebase brings the rope back.
    pub fn let_go(&mut self) {
        self.release = ReleaseFence::Unsent;
    }

    /// The release fence (tests and the send path).
    // Read by the tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn release(&self) -> ReleaseFence {
        self.release
    }

    /// Does the next input carry `grapple_release` for a let-go not yet sent?
    pub fn release_unsent(&self) -> bool {
        self.release == ReleaseFence::Unsent
    }

    /// Tier 3 S8g-2 (recheck major) — a local transition (a death, a respawn, a night in bed, a
    /// seat) that moves the server's body epoch on: a fire press made before the new epoch is
    /// heard waits for it (at most [`FIRE_HOLD_STEPS`]), since the server drops a fire authored
    /// for the old body. `heard` is the epoch heard BEFORE the transition's own word arrived.
    pub fn await_new_body(&mut self, heard: u32) {
        self.arm_fire_hold(heard.wrapping_add(1));
    }

    /// Has the epoch heard reached `target` (epochs only move on, wrapping)?
    fn epoch_reached(&self, target: u32) -> bool {
        self.epoch().wrapping_sub(target) as i32 >= 0
    }

    /// Wait (afresh, [`FIRE_HOLD_STEPS`]) for epoch `target`, or for a later one a wait still
    /// running already names.
    fn arm_fire_hold(&mut self, target: u32) {
        let target = match self.fire_hold {
            Some((running, left)) if left > 0 && (running.wrapping_sub(target) as i32) > 0 => running,
            _ => target,
        };
        self.fire_hold = Some((target, FIRE_HOLD_STEPS));
    }

    /// Tier 3 S8g-2 (s3-4 review M2) — this client has just asked the server to respawn its
    /// body (`RemoteClient::send_respawn`): the respawn moves the body epoch on, so a fire press
    /// made before that epoch is heard waits for it, however long the death screen stood.
    /// A death whose own epoch is not heard yet (its wait still running) is one more step away.
    pub fn respawn_sent(&mut self) {
        let target = match self.fire_hold {
            Some((death, left)) if left > 0 && !self.epoch_reached(death) => death.wrapping_add(1),
            _ => self.epoch().wrapping_add(1),
        };
        self.arm_fire_hold(target);
    }

    /// Must a fire press wait this step? While the epoch heard is still the one before the
    /// transition, and the wait has not run out.
    pub fn hold_fire(&self) -> bool {
        self.fire_hold.is_some_and(|(target, left)| left > 0 && !self.epoch_reached(target))
    }

    /// One step of the wait: counted down, and ended once a new epoch is heard or it runs out.
    pub fn tick_fire_hold(&mut self) {
        if let Some((target, left)) = self.fire_hold {
            self.fire_hold = (left > 1 && !self.epoch_reached(target)).then_some((target, left - 1));
        }
    }

    /// MP-D2c-1 — the server's word while we ride (`own_riding`): the server
    /// moves the mount and pins our body to its seat, so there is nothing to
    /// reconcile — the body follows the mirrored mount. The inputs it has
    /// applied are dropped as usual (the last kept as the base), so the
    /// first update after getting off ([`Self::reconcile`]) rebases on the
    /// body the server set down and replays the inputs still in flight: they
    /// walk on the server, and so here (a snap off the seat, then agreement).
    ///
    /// An input sent seated is held with the body the server sets a rider
    /// down as (`riding::settle`: on its feet, at rest), so the replay from
    /// the first one the server applies after the ride starts as the
    /// server's body does.
    pub fn seated(&mut self, acked: u64) {
        self.seated = true;
        while self.sent.len() > 1 && self.sent.front().is_some_and(|s| s.seq < acked) {
            self.sent.pop_front();
        }
        self.visual_offset = Vec3::ZERO;
    }

    /// Inputs sent and not yet acknowledged (plus the last acknowledged one,
    /// kept as the base the next replay starts from).
    #[cfg(test)]
    pub fn held(&self) -> usize {
        self.sent.len()
    }

    /// The sequence numbers of the held inputs that carry a fire (the tests' view).
    #[cfg(test)]
    pub fn held_fires(&self) -> Vec<u64> {
        self.sent.iter().filter(|s| s.intent.grapple_fire).map(|s| s.seq).collect()
    }

    /// Send this tick's input over `client` and hold what this client
    /// predicted from it under the sequence number it went out with — the
    /// number the server acknowledges ([`RemoteClient::send_input`] stamps
    /// its own; `input.tick` is ignored). Returns that number; `None` when
    /// nothing was sent.
    ///
    /// Seated (MP-D2c-1) the input goes out as it is — its movement axes,
    /// sneak and jump steer the server's mount — and is held like any other,
    /// with the seat body: the server walks it once it has set us down, and
    /// the replay after getting off needs it ([`Self::seated`]).
    pub fn send(&mut self, client: &mut RemoteClient, input: &InputPacket, body: &Player) -> Option<u64> {
        let seq = client.send_input(input);
        if let Some(seq) = seq {
            self.record(seq, input, body);
        }
        self.decay();
        seq
    }

    /// Tier 3 S8g-2 (plan §7, client half) — after a send: an input that went out with the
    /// pending release moves the fence to `Sent`. Returns whether `body` must undo a fire its
    /// step made (the input did not go out, so the server never sees that fire). A release
    /// that did not go out stays pending for the next send.
    pub fn sent_edges(&mut self, seq: Option<u64>, fired: bool, released: bool) -> bool {
        match seq {
            Some(seq) => {
                if released && self.release == ReleaseFence::Unsent {
                    self.release = ReleaseFence::Sent(seq);
                }
                false
            }
            None => fired,
        }
    }

    /// Record input `seq` just sent, with the body its step produced. A
    /// sequence number not after the newest held one starts a new history:
    /// it belongs to a new connection (each counts from 1), and the old
    /// records can't be acknowledged by it.
    pub fn record(&mut self, seq: u64, input: &InputPacket, body: &Player) {
        if self.sent.back().is_some_and(|last| last.seq >= seq) {
            self.clear_history();
        }
        if self.sent.len() >= HISTORY_CAP {
            self.sent.pop_front();
        }
        let mut after = BodyState::of(body);
        if self.seated {
            after.velocity = Vec3::ZERO;
            after.on_ground = true;
        }
        if self.seated {
            after.rope = None;
        }
        // S8g-2 (plan §6.2) — the replay of this input holds an anchor this client cannot see,
        // as its live step did.
        let mut intent = PlayerIntent::from_input_packet(input);
        intent.terrain_unknown_holds = true;
        self.sent.push_back(Sent { seq, intent, yaw: input.yaw, pitch: input.pitch, after, epoch: input.body_epoch });
    }

    /// Fold in the server's word: its body for us is at `server_pos` after
    /// our input `acked`. Corrects `body` when it disagrees (see the module
    /// doc). Fall bookkeeping (`fall_distance`, `pending_landing`) is left
    /// alone: health is still this client's, and a replayed landing must not
    /// hurt twice. Position only (no `own_body` echo): [`Self::reconcile_with`].
    // Read by the tests; the game loop reads `reconcile_with`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn reconcile(
        &mut self,
        acked: u64,
        server_pos: Vec3,
        body: &mut Player,
        world: &World,
        registry: &BlockRegistry,
        mode: PlayMode,
    ) -> Reconciled {
        self.reconcile_with(acked, server_pos, None, body, world, registry, mode)
    }

    /// [`Self::reconcile`] with the server's `own_body` echo (Tier 3 S8g-2 plan §3.2, §6):
    /// - a new body epoch strips the fire from every held input before its first
    ///   ([`Self::hear_epoch`]), adopts the echo (a snap) and ends the release fence (the
    ///   server's own transition cut the rope);
    /// - agreement compares the whole body (position, velocity, flags, rope); a rebase takes
    ///   the whole echo;
    /// - an acknowledgement with no held base (ack 0, or aged out) adopts the echo once and
    ///   holds it as a synthetic record, so the same acknowledgement again agrees;
    /// - replay runs only the contiguous run after the acknowledgement: a gap adopts the echo
    ///   without replay;
    /// - while the release fence stands, the rebased result's rope is cut after the replay.
    #[allow(clippy::too_many_arguments)]
    pub fn reconcile_with(
        &mut self,
        acked: u64,
        server_pos: Vec3,
        echo: Option<&crate::protocol::OwnBody>,
        body: &mut Player,
        world: &World,
        registry: &BlockRegistry,
        mode: PlayMode,
    ) -> Reconciled {
        if !server_pos.is_finite() {
            return Reconciled::Skipped;
        }
        let server = echo.map(|e| BodyState::echoed(server_pos, e));
        // The body epoch fence: inputs authored for an older body are never replayed.
        let mut adopt = echo.is_some_and(|e| self.hear_epoch(e));
        if let ReleaseFence::Sent(seq) = self.release
            && acked >= seq
        {
            self.release = ReleaseFence::Clear;
        }
        let dismounted = std::mem::replace(&mut self.seated, false);
        if acked == 0 && !dismounted && server.is_none() {
            return Reconciled::Skipped;
        }
        while self.sent.front().is_some_and(|s| s.seq < acked) {
            self.sent.pop_front();
        }
        let has_base = self.sent.front().is_some_and(|s| s.seq == acked);
        let mut sim = Player::new(server_pos);
        sim.sprint_boots_mult = body.sprint_boots_mult;
        // S8g-2 (s3-4 review minor) — with an echo a dismount is an epoch change like any other:
        // the server's set-down body (its velocity and footing) is the base, and the gap rule
        // holds. The local settle below is for the position-only word.
        if dismounted && server.is_none() {
            if has_base {
                let base = self.sent.front_mut().unwrap();
                base.after.pos = server_pos;
                base.after.apply_to(&mut sim);
            } else {
                sim.flying = body.flying;
            }
        } else if let Some(server) = server {
            if !has_base {
                // No base: adopt the echo once, and hold it as the base (plan §6.3).
                adopt = true;
                self.sent.push_front(Sent {
                    seq: acked,
                    intent: PlayerIntent::default(),
                    yaw: 0.0,
                    pitch: 0.0,
                    after: server,
                    epoch: self.epoch(),
                });
            } else {
                let base = self.sent.front_mut().unwrap();
                // A dismount always rebases: the body followed the mirrored seat, not the record.
                if !adopt && !dismounted && base.after.agrees(&server) {
                    return Reconciled::Agreed;
                }
                base.after = server;
            }
            server.apply_to(&mut sim);
        } else {
            if !has_base {
                return Reconciled::Skipped;
            }
            let base = self.sent.front_mut().unwrap();
            if (server_pos - base.after.pos).length() <= AGREE_EPSILON {
                return Reconciled::Agreed;
            }
            base.after.pos = server_pos;
            base.after.apply_to(&mut sim);
        }

        // The mirrored seat can have moved since the acknowledged record,
        // even when that record agrees. Dismount always starts from the
        // server's body at rest, including when its base is no longer held.
        // Infer footing through the shared rule without moving server_pos:
        // a true void (or a lower nearby floor) must leave this body to fall.
        if dismounted && server.is_none() {
            sim.velocity = Vec3::ZERO;
            sim.on_ground = false;
            sim.rope = None;
            let mut footing = Player::new(server_pos);
            crate::riding::settle(&mut footing, world, registry);
            sim.on_ground = footing.on_ground && footing.pos.distance(server_pos) <= AGREE_EPSILON;
            sim.reset_fall();
            if let Some(base) = self.sent.front_mut().filter(|s| s.seq == acked) {
                base.after = BodyState::of(&sim);
            }
        }
        // Replay only inputs the server has not applied, and only the contiguous run after the
        // acknowledgement (plan §6.4): a gap (an aged-out or fenced input) adopts without replay.
        // A position-only dismount replays what it holds, as before.
        let contiguous = (dismounted && server.is_none())
            || self.sent.iter().filter(|s| s.seq > acked).enumerate().all(|(i, s)| s.seq == acked + 1 + i as u64);
        // The release fence (plan §3.1, s3-4 review M4): a let-go not yet sent came after every
        // input replayed here, so its cut goes after the replay. One sent with input `s` goes
        // exactly before input `s` (that input carries the release itself): a fire authored after
        // it hooks again, as on the server, and is never cut.
        let fence_at = match self.release {
            ReleaseFence::Sent(s) => Some(s),
            _ => None,
        };
        let mut fence_cut = false;
        if contiguous {
            for sent in self.sent.iter_mut().filter(|sent| sent.seq > acked) {
                if fence_at.is_some_and(|s| sent.seq >= s) && !fence_cut {
                    sim.rope = None;
                    fence_cut = true;
                }
                let mut cam = crate::camera::Camera::new(sim.pos, 1.0);
                cam.yaw = sent.yaw;
                cam.pitch = sent.pitch;
                sim.tick(&sent.intent, &cam, world, registry, mode);
                sent.after = BodyState::of(&sim);
            }
        } else {
            adopt = true;
        }
        if self.release == ReleaseFence::Unsent || (fence_at.is_some() && !fence_cut) {
            sim.rope = None;
        }

        let error = sim.pos - body.pos;
        let shown = body.pos + self.visual_offset;
        BodyState::of(&sim).apply_to(body);
        if dismounted {
            body.reset_fall();
        }
        if dismounted || adopt || error.length() > SNAP_DISTANCE {
            self.visual_offset = Vec3::ZERO;
            Reconciled::Snapped { error }
        } else {
            self.visual_offset = (shown - body.pos).clamp_length_max(SNAP_DISTANCE);
            Reconciled::Smoothed { error }
        }
    }

    /// Where the camera is drawn relative to the body: zero unless a small
    /// correction is gliding out.
    pub fn visual_offset(&self) -> Vec3 {
        self.visual_offset
    }

    /// Advance the glide one tick.
    pub fn decay(&mut self) {
        self.visual_offset *= SMOOTH_DECAY;
        if self.visual_offset.length() < OFFSET_EPSILON {
            self.visual_offset = Vec3::ZERO;
        }
    }
}

#[cfg(test)]
#[path = "prediction_rope_tests.rs"]
mod rope_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;

    /// A stone floor at y = 63 over `-r..=r`, feet at y = 64.
    fn floor_world(r: i32) -> World {
        let mut world = World::new();
        for x in -r..=r {
            for z in -r..=r {
                world.set_block(x, 63, z, block::STONE);
            }
        }
        world
    }

    fn input(seq: u64, forward: f32) -> InputPacket {
        InputPacket { tick: seq, move_forward: forward, health: 20.0, ..Default::default() }
    }

    /// Predict `n` forward steps from `body`, recording each.
    fn walk(
        pred: &mut OwnPrediction,
        body: &mut Player,
        world: &World,
        reg: &BlockRegistry,
        from_seq: u64,
        n: u64,
    ) {
        for seq in from_seq..from_seq + n {
            let pkt = input(seq, 1.0);
            let cam = crate::camera::Camera::new(body.pos, 1.0);
            body.tick(&PlayerIntent::from_input_packet(&pkt), &cam, world, reg, PlayMode::Survival);
            pred.record(seq, &pkt, body);
        }
    }

    fn grounded(at: Vec3) -> Player {
        let mut p = Player::new(at);
        p.on_ground = true;
        p
    }

    #[test]
    fn dismount_rebases_even_when_the_acknowledged_seat_agrees() {
        let world = floor_world(8);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let server = Vec3::new(0.5, 64.0, 0.5);
        let mut body = grounded(server);
        pred.seated(0);
        pred.record(1, &input(1, 0.0), &body);
        pred.record(2, &input(2, 1.0), &body);
        // The mirrored mount has interpolated beyond the acknowledged seat.
        body.pos += Vec3::new(0.4, 0.2, 0.0);
        pred.visual_offset = Vec3::new(0.1, 0.0, 0.0);
        let mut expected = grounded(server);
        let cam = crate::camera::Camera::new(server, 1.0);
        expected.tick(&PlayerIntent::from_input_packet(&input(2, 1.0)), &cam, &world, &reg, PlayMode::Survival);
        let result = pred.reconcile(1, server, &mut body, &world, &reg, PlayMode::Survival);
        assert!(matches!(result, Reconciled::Snapped { .. }), "dismount snaps even below the smoothing threshold: {result:?}");
        assert!((body.pos - expected.pos).length() < 1e-4, "rebase then replay the pending walk");
        assert_eq!(pred.visual_offset(), Vec3::ZERO);
        assert_eq!(pred.reconcile(1, server, &mut body, &world, &reg, PlayMode::Survival), Reconciled::Agreed);
    }

    #[test]
    fn dismount_without_an_acknowledged_base_still_rebases_and_replays() {
        let world = floor_world(8);
        let reg = BlockRegistry::new();
        let server = Vec3::new(0.5, 64.0, 0.5);
        for ack in [0, 4] {
            let mut pred = OwnPrediction::new();
            let mut body = grounded(server + Vec3::new(0.4, 0.2, 0.0));
            pred.seated(ack);
            pred.record(ack + 1, &input(ack + 1, 1.0), &body);
            let mut expected = grounded(server);
            let cam = crate::camera::Camera::new(server, 1.0);
            expected.tick(&PlayerIntent::from_input_packet(&input(ack + 1, 1.0)), &cam, &world, &reg, PlayMode::Survival);
            let result = pred.reconcile(ack, server, &mut body, &world, &reg, PlayMode::Survival);
            assert!(matches!(result, Reconciled::Snapped { .. }), "ack {ack}: {result:?}");
            assert!((body.pos - expected.pos).length() < 1e-4, "ack {ack}: pending input replayed from server");
            assert_eq!(pred.visual_offset(), Vec3::ZERO);
        }
    }

    #[test]
    fn dismount_over_void_keeps_the_server_baseline_and_cannot_jump_from_a_seat() {
        let world = World::new();
        let reg = BlockRegistry::new();
        let server = Vec3::new(0.5, 64.0, 0.5);
        let mut pred = OwnPrediction::new();
        let mut body = grounded(server);
        pred.seated(0);
        pred.record(1, &input(1, 0.0), &body);
        let mut jump = input(2, 0.0);
        jump.jump = true;
        pred.record(2, &jump, &body);
        body.pos += Vec3::new(0.4, 0.2, 0.0);
        pred.reconcile(1, server, &mut body, &world, &reg, PlayMode::Survival);
        assert!(body.pos.y < server.y, "void dismount falls rather than jumping from synthetic seat grounding");
        assert!(!body.on_ground);
        assert_eq!(pred.visual_offset(), Vec3::ZERO);
    }

    #[test]
    fn nothing_acknowledged_is_skipped() {
        let world = floor_world(8);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let mut body = grounded(Vec3::new(0.5, 64.0, 0.5));
        walk(&mut pred, &mut body, &world, &reg, 1, 3);
        let r = pred.reconcile(0, Vec3::ZERO, &mut body, &world, &reg, PlayMode::Survival);
        assert_eq!(r, Reconciled::Skipped);
    }

    #[test]
    fn agreement_changes_nothing_and_drops_applied_inputs() {
        let world = floor_world(8);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let mut body = grounded(Vec3::new(0.5, 64.0, 0.5));
        walk(&mut pred, &mut body, &world, &reg, 1, 2);
        let at_two = body.pos;
        walk(&mut pred, &mut body, &world, &reg, 3, 3);
        let before = body.pos;
        let r = pred.reconcile(2, at_two, &mut body, &world, &reg, PlayMode::Survival);
        assert_eq!(r, Reconciled::Agreed);
        assert_eq!(body.pos, before);
        assert_eq!(pred.visual_offset(), Vec3::ZERO);
        assert_eq!(pred.held(), 4, "inputs 2..=5 held: 2 as the base, 3..=5 in flight");
    }

    #[test]
    fn a_small_disagreement_replays_and_glides() {
        let world = floor_world(8);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let mut body = grounded(Vec3::new(0.5, 64.0, 0.5));
        walk(&mut pred, &mut body, &world, &reg, 1, 2);
        let at_two = body.pos;
        walk(&mut pred, &mut body, &world, &reg, 3, 3);
        let predicted = body.pos;
        let nudge = Vec3::new(0.3, 0.0, 0.0);
        let r = pred.reconcile(2, at_two + nudge, &mut body, &world, &reg, PlayMode::Survival);
        let Reconciled::Smoothed { error } = r else { panic!("expected a glide, got {r:?}") };
        assert!((error - nudge).length() < 1e-4, "replay carries the offset forward: {error}");
        assert!((body.pos - (predicted + nudge)).length() < 1e-4);
        // The camera stays where it was and glides over.
        assert!((pred.visual_offset() + nudge).length() < 1e-4);
        for _ in 0..12 {
            pred.decay();
        }
        assert_eq!(pred.visual_offset(), Vec3::ZERO);
        // The same update again now agrees.
        let r = pred.reconcile(2, at_two + nudge, &mut body, &world, &reg, PlayMode::Survival);
        assert_eq!(r, Reconciled::Agreed);
    }

    #[test]
    fn a_large_disagreement_snaps() {
        let world = floor_world(16);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let mut body = grounded(Vec3::new(0.5, 64.0, 0.5));
        walk(&mut pred, &mut body, &world, &reg, 1, 4);
        let server = Vec3::new(5.5, 64.0, -3.5);
        let r = pred.reconcile(4, server, &mut body, &world, &reg, PlayMode::Survival);
        assert!(matches!(r, Reconciled::Snapped { .. }), "{r:?}");
        assert!((body.pos - server).length() < 1e-4, "nothing in flight: body = server");
        assert_eq!(pred.visual_offset(), Vec3::ZERO);
    }

    #[test]
    fn a_new_connection_counting_from_one_again_starts_a_new_history() {
        // A second join in the same process: its inputs count from 1 again.
        // The first session's records must not shadow them.
        let world = floor_world(8);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let mut body = grounded(Vec3::new(0.5, 64.0, 0.5));
        walk(&mut pred, &mut body, &world, &reg, 1, 40);
        let mut body = grounded(Vec3::new(-3.5, 64.0, 2.5));
        walk(&mut pred, &mut body, &world, &reg, 1, 2);
        let at_two = body.pos;
        walk(&mut pred, &mut body, &world, &reg, 3, 2);
        assert_eq!(pred.held(), 4, "only the new connection's inputs are held");
        let r = pred.reconcile(2, at_two, &mut body, &world, &reg, PlayMode::Survival);
        assert_eq!(r, Reconciled::Agreed);
    }

    #[test]
    fn the_history_is_bounded() {
        let world = floor_world(4);
        let reg = BlockRegistry::new();
        let mut pred = OwnPrediction::new();
        let body = grounded(Vec3::new(0.5, 64.0, 0.5));
        for seq in 1..=(HISTORY_CAP as u64 + 50) {
            pred.record(seq, &input(seq, 0.0), &body);
        }
        assert_eq!(pred.held(), HISTORY_CAP);
        let mut b = grounded(Vec3::new(0.5, 64.0, 0.5));
        let r = pred.reconcile(10, Vec3::new(3.0, 64.0, 0.5), &mut b, &world, &reg, PlayMode::Survival);
        assert_eq!(r, Reconciled::Skipped, "an input no longer held can't be rebased on");
    }
}
