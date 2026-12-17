//! Remote client — connects to a hosted game server for LAN co-op.
//!
//! Handles the join handshake, input sending, and state receiving.
//! The actual game rendering and input collection happen in the game loop;
//! this module manages the network session.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::protocol::{self, PacketType};
use crate::transport::ClientTransport;

#[path = "remote_client_actions.rs"]
mod actions;
#[path = "remote_client_pack.rs"]
mod pack;
#[path = "remote_client_quest.rs"]
mod quest;
#[path = "remote_client_personal_control.rs"]
pub(crate) mod personal_control;
#[cfg(not(target_arch = "wasm32"))]
#[path = "remote_client_plan.rs"]
mod plan_read;
#[cfg(not(target_arch = "wasm32"))]
#[path = "remote_client_park.rs"]
mod park_control;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use personal_control::{ParkedPersonalLink, PersonalControlProgress};
pub use actions::flush_strict_window_ops;
// Read by the copy lint and the stray-op test only.
#[cfg(test)]
pub use actions::STRICT_STRAY_CHANGE_REASON;

/// Guardian copy GC-2 — at most this many slots are held as copied (a server has far fewer seats).
const MAX_COPIED_SLOTS: usize = 256;

/// A present remote player's verified identity, for the inspect view. Built from
/// the server's `Joined` events. `npub` is the full NIP-19 npub (copyable, lets a
/// specific person be verified beyond the grindable collision suffix) or `""` for
/// a guest / unverified join.
#[derive(Clone, Debug)]
pub struct RemoteIdentity {
    pub handle: String,
    pub npub: String,
}

/// Connection state for a remote client.
pub enum ConnectionState {
    /// Not connected.
    Disconnected,
    /// Connection established, waiting for join accept.
    Connecting,
    /// Joined and playing.
    Connected {
        player_index: u32,
        /// Carried for completeness; game_loop.rs applies the world seed
        /// straight from the `JoinAccept` packet (`apply_world_seed`) rather
        /// than reading it back out of this state, so nothing reads it here.
        #[allow(dead_code)]
        seed: u32,
    },
    /// Connection failed or was rejected.
    Failed(String),
}

/// Shown when the link to the host closes after joining (host quit, crashed,
/// dropped us, timed out).
pub const HOST_CONNECTION_LOST: &str = "Disconnected from host";
/// Shown when the link closes before the join completed.
pub const HOST_UNREACHABLE: &str = "Couldn't reach the host";
/// Shown when the link closes while the join waits on the player's signer and the host
/// said nothing (a Keep cuts off a joiner it was never asked about after its wait), and when
/// the host's own refusal for that wait is "Join timed out" (an older host's words for it).
/// A current host says this sentence itself: it refuses a slot that sat past its pre-auth
/// wait after the join challenge went out with the same constant
/// (`hosted_server::reap_slots`).
pub const SIGNER_DID_NOT_APPROVE: &str = "Your signer didn't approve in time; try again.";

/// The words a host's refusal or close text is shown in. A client that was awaiting its
/// signer and is told exactly "Join timed out" (an older host, which did not know why the
/// slot was idle) says the signer sentence instead; any other text is shown as it came.
fn host_refusal_text(text: String, awaiting_signer: bool) -> String {
    if awaiting_signer && text == crate::hosted_server::JOIN_TIMED_OUT {
        SIGNER_DID_NOT_APPROVE.to_string()
    } else {
        text
    }
}

/// Shown when the host never lets us in (no `JoinAccept`, no refusal) within
/// [`JOIN_ACCEPT_TIMEOUT_SECS`] — e.g. a host on another protocol version
/// that can't read our request.
pub const HOST_NO_ANSWER: &str = "The host didn't let us in. Try joining again.";

/// How long the loading screen waits for the host's `JoinAccept` before it
/// gives up. This is the *client's* patience, and it is longer than the host's:
/// a host frees a slot that has not completed its join after 60 s (30 s before 0.5.3)
/// (`hosted_server::PRE_AUTH_TIMEOUT_TICKS`, the join challenge's lifetime) and
/// refuses it, with "Your signer didn't approve in time; try again." when it had sent
/// the join challenge and was waiting for the signed request (an older host says "Join
/// timed out", which the client maps to the same sentence while it awaits its signer).
/// So a signed-in join that waits on a slow signer (possibly a phone) is cut off by the
/// host at about 60 s, before this clock; 90 s is only the backstop for a host that
/// neither accepts nor refuses — e.g. one on another protocol version that can't read
/// our request.
pub const JOIN_ACCEPT_TIMEOUT_SECS: f32 = 90.0;

/// Furthest a host may place a joiner horizontally (blocks, either side of the
/// origin, on both x and z). Horizontal terrain is unbounded by design
/// (`World::set_block`), so this is a sanity cap, not a world border: past it
/// the chunk coordinates derived from the spawn stop being safe to compute.
pub const MAX_JOIN_SPAWN_HORIZONTAL: f32 = 30_000_000.0;

/// Lowest y a host may place a joiner at: the void-rescue line
/// (`physics::Player::tick` lifts anyone below it back to the surface).
pub const MIN_JOIN_SPAWN_Y: f32 = -64.0;

/// Highest y a host may place a joiner at: the world's top
/// (`(world::MAX_CHUNK_Y + 1) * CHUNK_SIZE`, Y 0..=255) plus headroom.
pub const MAX_JOIN_SPAWN_Y: f32 = ((crate::world::MAX_CHUNK_Y + 1) * crate::chunk::CHUNK_SIZE as i32) as f32 + 64.0;

/// Shown when the host sends world data this game cannot read where it
/// cannot be skipped (a `ColumnLocal` note that does not decode, B2b review
/// LOW-1). An honest host of the same version never does.
pub const HOST_BAD_WORLD_DATA: &str =
    "The host sent world data this game can't read, so we left. Try joining again.";

/// Shown when the host's `JoinAccept` places us outside any sane world.
pub const HOST_BAD_SPAWN: &str =
    "The host sent a starting position outside the world, so we didn't join. Try another game.";

/// Is a *finite* host-chosen spawn inside the range the joiner will accept?
/// (Non-finite spawns are not refused — they are dropped, see
/// [`JoinedWorld::from_accept`].)
fn join_spawn_in_range(spawn: glam::Vec3) -> bool {
    spawn.x.abs() <= MAX_JOIN_SPAWN_HORIZONTAL
        && spawn.z.abs() <= MAX_JOIN_SPAWN_HORIZONTAL
        && (MIN_JOIN_SPAWN_Y..=MAX_JOIN_SPAWN_Y).contains(&spawn.y)
}

/// Why a `JoinAccept` must be refused over its spawn, if it must: a finite
/// position outside the accepted range. A hostile host could otherwise send a
/// huge-but-finite spawn that overflows the chunk coordinates derived from it
/// (debug panic, wrong terrain in release).
pub fn join_spawn_refusal(accept: &protocol::JoinAcceptPacket) -> Option<&'static str> {
    let spawn = glam::Vec3::new(accept.spawn_x, accept.spawn_y, accept.spawn_z);
    (spawn.is_finite() && !join_spawn_in_range(spawn)).then_some(HOST_BAD_SPAWN)
}

/// Why a `JoinAccept` must be refused over its terrain generator (v95), if it
/// must: one this build does not have. Never a silent fall-back to another
/// generator — that would show the joiner different terrain from the host's.
pub fn join_generator_refusal(accept: &protocol::JoinAcceptPacket) -> Option<String> {
    crate::biome::Generator::from_version(accept.generator)
        .err()
        .map(|_| format!("{HOST_NEWER_GENERATOR} (terrain generator v{})", accept.generator))
}

/// Why a `JoinAccept` must be refused over its pace (T §2.2), if it must: a
/// value above 3 is malformed, never played as some other pace.
pub fn join_pace_refusal(rules: &protocol::WorldRules) -> Option<String> {
    (rules.pace > crate::save::PACE_MAX).then(|| HOST_BAD_PACE.to_string())
}

/// Shown when the host's `JoinAccept` carries a pace no build has.
pub const HOST_BAD_PACE: &str = "The host sent a malformed world description, so we didn't join. Try another game.";

/// Shown when the host's world uses a terrain generator this build lacks.
pub const HOST_NEWER_GENERATOR: &str =
    "This world was made by a newer version of the game. Update to join it";

/// Toast for a joiner whose terrain generator differs from the host's.
pub const WORLDGEN_MISMATCH_NOTICE: &str = "This world was made with a different version of the game. Some terrain may look different until you update.";

/// Folder name of a joined session's world. Never read from or written to
/// disk: a joined world is the host's (`GameState::persists_locally`).
pub const JOINED_WORLD_FOLDER: &str = "remote_game";

/// What the host's `JoinAccept` says the joined world IS (gap-audit T2-9): the
/// joiner builds its world meta from this and generates terrain only after it
/// has arrived, so its world matches the host's seed and rules.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinedWorld {
    pub seed: u32,
    pub rules: protocol::WorldRules,
    /// The host's `worldgen_fingerprint_for` the world's generator.
    pub worldgen_version: u32,
    /// The world's terrain generator (v95, `JoinAccept.generator`). A
    /// generator this build lacks is refused before this is built
    /// ([`join_generator_refusal`]).
    pub generator: crate::biome::Generator,
    /// Where the host placed us. `None` when the host sent a non-finite
    /// position (NaN/inf would poison every f32→i32 cast downstream).
    pub spawn: Option<glam::Vec3>,
    /// Phase B2b — `JoinAccept.chunk_note_radius`: how far round our server
    /// body the host tells us about every column (`0` = it pushes everything).
    pub chunk_note_radius: u8,
}

impl JoinedWorld {
    pub fn from_accept(accept: &protocol::JoinAcceptPacket) -> Self {
        let spawn = glam::Vec3::new(accept.spawn_x, accept.spawn_y, accept.spawn_z);
        Self {
            seed: accept.seed,
            rules: accept.world_rules.clone(),
            worldgen_version: accept.worldgen_version,
            // Refused at the accept when unknown (`join_generator_refusal`);
            // v2 only for a packet that skipped that gate (tests).
            generator: crate::biome::Generator::from_version(accept.generator)
                .unwrap_or(crate::biome::Generator::V2),
            spawn: spawn.is_finite().then_some(spawn),
            chunk_note_radius: accept.chunk_note_radius,
        }
    }

    /// The joiner's world meta: a blank meta (fresh Proof-of-Play secret, no
    /// owner) carrying the host's seed and rules.
    pub fn to_meta(&self) -> crate::save::WorldMeta {
        let mut meta = crate::save::WorldMeta::new(JOINED_WORLD_FOLDER);
        meta.seed = self.seed;
        meta.worldgen_version = self.generator.version();
        self.rules.apply_to_meta(&mut meta);
        meta
    }

    /// The toast to show when the host's generator differs from ours.
    pub fn worldgen_mismatch_notice(&self) -> Option<&'static str> {
        (self.worldgen_version != crate::world::worldgen_fingerprint_for(self.generator))
            .then_some(WORLDGEN_MISMATCH_NOTICE)
    }
}

/// Where a joined session's world load stands.
#[derive(Debug, PartialEq)]
pub enum JoinGate {
    /// The host's world is known — build it, then load.
    Ready(JoinedWorld),
    /// Still waiting for the host's `JoinAccept`.
    Waiting,
    /// The join is over (refused, link lost, or no answer): leave with this.
    Ended(String),
}

/// Pure decision for the loading screen of a joined session: a session that
/// has ended wins, then an arrived `JoinAccept`, then the timeout.
pub fn join_gate(
    state: &ConnectionState,
    accepted: Option<JoinedWorld>,
    waited_secs: f32,
) -> JoinGate {
    match state {
        ConnectionState::Failed(reason) => return JoinGate::Ended(reason.clone()),
        ConnectionState::Disconnected => return JoinGate::Ended(HOST_CONNECTION_LOST.to_string()),
        ConnectionState::Connecting | ConnectionState::Connected { .. } => {}
    }
    match accepted {
        Some(world) => JoinGate::Ready(world),
        None if waited_secs >= JOIN_ACCEPT_TIMEOUT_SECS => JoinGate::Ended(HOST_NO_ANSWER.to_string()),
        None => JoinGate::Waiting,
    }
}

/// What a closed transport means for a session in `state`: `None` when the
/// session already ended (its own reason stands). The host's own words
/// (`text`, from `ClientTransport::close_text`) replace the generic ones; with none,
/// a join that was waiting on the player's signer (`awaiting_signer`) and was ended by the
/// host (`host_closed`, from `ClientTransport::host_closed_link`: what an older Keep does to
/// a peer it never heard an answer for) says the signer did not approve, instead of "couldn't
/// reach the host". A network error or a timeout keeps the generic words.
fn transport_closed_reason(
    state: &ConnectionState,
    awaiting_signer: bool,
    host_closed: bool,
    text: Option<String>,
) -> Option<String> {
    match state {
        ConnectionState::Connecting => Some(match text {
            Some(text) => host_refusal_text(text, awaiting_signer),
            None if awaiting_signer && host_closed => SIGNER_DID_NOT_APPROVE.to_string(),
            None => HOST_UNREACHABLE.to_string(),
        }),
        ConnectionState::Connected { .. } => Some(text.unwrap_or_else(|| HOST_CONNECTION_LOST.to_string())),
        ConnectionState::Failed(_) | ConnectionState::Disconnected => None,
    }
}

/// Signed join material produced off the main loop (native bunker on a worker
/// thread, web JS signer via a Promise) in response to the server's challenge.
/// Cross-platform — carries only wire DTOs so `RemoteClient` stays
/// target-agnostic.
pub struct SignedJoin {
    pub auth_event: crate::signet::SignetAuthEventWire,
    pub credential: Option<crate::signet::SignetCredentialWire>,
    /// Runs the transport send, on the main loop (review fix native_signer.rs:411, D-R18): it
    /// calls the send it is handed only while the signer that made it is still the persona signed
    /// in here, holding the sign-in publication so none lands in between. An `Err` fails the join
    /// with its words and sends nothing. `None`: nothing to ask (a test driver).
    pub send_check: Option<SendCheck>,
}

/// [`SignedJoin::send_check`]: given the send, does it (and says `Ok`) or refuses. `Send` on native
/// (it is made on the signing worker).
#[cfg(not(target_arch = "wasm32"))]
pub type SendCheck = Box<dyn FnOnce(&mut dyn FnMut()) -> Result<(), String> + Send>;
#[cfg(target_arch = "wasm32")]
pub type SendCheck = Box<dyn FnOnce(&mut dyn FnMut()) -> Result<(), String>>;

/// One-shot signing driver: given the server's `(challenge_hex, origin)`, kick
/// off signing off the main loop and return a receiver that yields exactly one
/// result. `Send` on native (the closure runs on a worker thread); no bound on
/// wasm (single-threaded, the result arrives from a JS Promise). The driver
/// owns its own timeout, so a hung/offline signer resolves to `Err` rather than
/// hanging the handshake.
#[cfg(not(target_arch = "wasm32"))]
pub type SignDriverFn =
    Box<dyn FnOnce(String, String) -> Receiver<Result<SignedJoin, String>> + Send>;
#[cfg(target_arch = "wasm32")]
pub type SignDriverFn = Box<dyn FnOnce(String, String) -> Receiver<Result<SignedJoin, String>>>;

/// A join challenge nonce as the host issues it: exactly 64 lowercase hex chars.
fn is_challenge_nonce_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Client-side join handshake state. Guest joins send the request immediately
/// (`Sent`); authenticated joins wait for the server's `Challenge`, sign it, and
/// only then send (`AwaitingChallenge` → `Signing` → `Sent`).
enum JoinFlow {
    /// JoinRequest already sent — awaiting JoinAccept/JoinReject.
    Sent,
    /// Authenticated: challenge not yet received. Hold the base request + the
    /// one-shot driver to invoke when the `ChallengePacket` lands.
    AwaitingChallenge {
        base: protocol::JoinRequestPacket,
        driver: Option<SignDriverFn>,
    },
    /// Authenticated: signing in progress off the main loop. Poll `rx`.
    Signing {
        base: protocol::JoinRequestPacket,
        rx: Receiver<Result<SignedJoin, String>>,
    },
}

/// MP-A3 — ticks between re-sends of an unanswered `Respawn` request. The
/// server only honours a `Respawn` once its copy has been dead 20 ticks
/// (`server::MIN_DEAD_TICKS_BEFORE_RESPAWN`), so a request sent the instant
/// after a death is refused and this resend is what lands — keep the two equal.
pub const RESPAWN_RESEND_TICKS: u64 = 20;

/// MP-A3 — a server decision about the local player's own body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OwnLifeEvent {
    GraveAt([i32; 3]),
    /// The server holds us dead: enter the death screen if not already on it.
    /// MP-D2b — with the cause the server recorded (the death-screen line).
    /// Tier 3 S9-9 — and the authority's word on whether the death was kept at a Hearth (`DiedOf.kept_at_hearth`;
    /// `None` for a bare `Died`, which names nothing).
    Died(crate::survival::DamageCause, Option<bool>),
    /// The server respawned us here (after our `Respawn` request).
    Respawned { at: glam::Vec3, respawns: u32 },
    /// MP-D2b — this many hits the server landed on our body wear our armour
    /// (`PlayerSlot::wear_armour` once per hit). C3a-fix-1 — with its window
    /// event (`PlayerEventPacket.window_event`).
    ArmourWorn(u8, u32),
    /// Off-hand release (slice 5) — the server's blocks wore our raised shield by
    /// `amount` (the main hand names hotbar slot `slot`), with its window event.
    ShieldWorn { slot: u8, hand: crate::hands::Hand, durability: u16, amount: u16, event: u32 },
    /// Review D2b B2 — a baby of this species was born to an animal we fed
    /// (the `BreedAnimals` challenge).
    Bred(crate::mob::MobType),
    FreePlacement(crate::block::BlockId),
}

/// The server's answer to one of our requests, in arrival order (MP-D2b,
/// C2a): an `InteractOutcome` (a swing or a mob interaction) or an
/// `ItemActionOutcome` (eating, sleeping). One queue for both: the requests
/// share one sequence (`joiner_actions`), and an answer applied out of order
/// would forget the earlier request still waiting (`JoinerActions::take`).
///
/// C3b-1 — the server's container answers ride the same queue, in arrival
/// order with the outcomes, into the window inbox
/// (`window_events::WindowInbox`): a `WindowSlotSet` that changes player
/// slots is a numbered window event and is applied at its number's turn
/// with the grants and the armour wear; `ContainerOpened` and a set of
/// container slots only (`window_event` 0) keep their place among the
/// outcomes.
#[derive(Clone, Debug, PartialEq)]
pub enum RequestOutcome {
    Interact(protocol::InteractOutcomePacket),
    Item(protocol::ItemActionOutcomePacket),
    /// C3b-1 — the answer to our `OpenContainer`.
    ContainerOpened(protocol::ContainerOpenedPacket),
    /// C3b-1 — the server's values for some slots of our window.
    SlotSet(protocol::WindowSlotSetPacket),
    Sync(protocol::InventorySyncPacket),
    Pack(Box<crate::pack_wire::PackResult>),
    PackView(Box<crate::pack_wire::PackViewPush>),
    Quest(Box<crate::quest_wire::QuestResult>),
    QuestView(Box<crate::quest_wire::QuestViewPush>),
    PersonalSync { window_event: u32, actor_respawns: u32 },
}

/// C3b-fix-b (B-M1) — a request this client sends mid-frame, in the one
/// order everything it sends keeps: it waits behind unsent edits
/// ([`RemoteClient::queue_request`]) and goes right after the input that
/// carries them.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Attack(protocol::EntityAttackPacket),
    Interact(protocol::EntityInteractPacket),
    Item(protocol::ItemActionPacket),
    Device((i32, i32, i32)),
    /// C3d run 22 — a retained typed action (today a Mirror seat's
    /// `ToggleBlock`), reserved at the click and predicted there; sent with
    /// [`RemoteClient::send_reserved_action`] in this one order. It claims
    /// nothing in `JoinerActions` (its identity is the action journal's).
    Action(crate::action_identity::ActionHeader),
}

impl Request {
    /// C3b-fix-d (A-L1) — the request number it goes under
    /// (`JoinerActions`' shared sequence), which names its claim; `None`
    /// for a device right-click, which has none.
    pub fn seq(&self) -> Option<u32> {
        match self {
            Request::Attack(pkt) => Some(pkt.seq),
            Request::Interact(pkt) => Some(pkt.seq),
            Request::Item(pkt) => Some(pkt.seq),
            Request::Device(_) | Request::Action(_) => None,
        }
    }
}

/// Most unnumbered carriers of one kind a poll keeps; a numbered window
/// event (`window_event != 0`) is never dropped (C3b-fix-b, B-L1): the
/// server applies its side when the client reports the number, so a carrier
/// skipped here would leave the client's window behind the server's.
const MAX_UNNUMBERED_PER_POLL: usize = 256;
/// Most own-life events (deaths, births, respawns) a poll keeps.
const MAX_LIFE_EVENTS_PER_POLL: usize = 16;

/// Room for one more carrier in a queue holding `held`: numbered ones always
/// fit, the rest up to `cap`.
fn has_room(held: usize, cap: usize, window_event: u32) -> bool {
    window_event != 0 || held < cap
}

/// MP-D2b — the death cause a `DiedOf` names, as the death screen reads it.
/// A species this build doesn't know reads as a generic death.
pub fn damage_cause_from_wire(cause: protocol::WireDamageCause) -> crate::survival::DamageCause {
    use crate::survival::DamageCause;
    use protocol::WireDamageCause as W;
    match cause {
        W::Generic => DamageCause::Generic,
        W::Fall => DamageCause::Fall,
        W::Drowning => DamageCause::Drowning,
        W::Starvation => DamageCause::Starvation,
        W::Lava => DamageCause::Lava,
        W::Fire => DamageCause::Fire,
        W::Explosion => DamageCause::Explosion,
        W::Mob(kind) => {
            crate::remote_mobs::mob_type_for(kind).map_or(DamageCause::Generic, DamageCause::Mob)
        }
    }
}

/// A remote game client connected to a server.
pub struct RemoteClient {
    /// The way into this world the household let the join in by (Tier 3 S10a review fix D-R3):
    /// the household watch asks it again on every change, and it goes when the world does.
    #[cfg(not(target_arch = "wasm32"))]
    visit: Option<crate::join_rules::Arm>,
    /// The sign-in generation `visit` was checked under (review fix D-R13).
    #[cfg(not(target_arch = "wasm32"))]
    visit_generation: u64,
    pub inventory_mode: crate::action_identity::InventoryMode,
    pub action_journal: Option<crate::action_journal::ActionJournal>,
    /// Set only after this attach's actual initial whole-window Sync succeeds.
    personal_initial_window_applied: bool,
    /// The lock mask that initial Sync carried (the server copy's locks), kept
    /// for a Mirror session until its personal state is ready
    /// ([`Self::take_initial_settings_reconcile`]).
    initial_window_locks: Option<u64>,
    pub recovery_prepare: Option<crate::action_identity::RecoveryCut>,
    pub recovery_assembly: Option<crate::rebase_assembly::RebaseAssembly>,
    /// Exact receipts wait for the actual ordered world boundary.
    pub action_receipts: std::collections::VecDeque<crate::action_wire::ActionReceipt>,
    /// C3d run 14 — a retired `Refused` receipt named this client's
    /// `SetAutoRefill`: its next window action sends the setting again
    /// (`CraftingUi::sync_auto_refill_joined`). Run 16 (run-14 review
    /// LOW-1) — set too when a Strict whole-window `InventorySync` (a
    /// correction `Replace`) arrives while a `SetAutoRefill` is still
    /// unretired: the `Replace` keeps each copy's refill setting, so the
    /// setting goes again BEFORE the next digest-covered action, not only
    /// when the receipt (held behind the chunk intake) retires. An
    /// unchanged setting resent is served harmlessly.
    pub refill_refused: bool,
    /// C3d run 17 (run-15 review LOW-2) — the request `seq`s of typed
    /// attacks and shots whose `Refused` or `Superseded` receipt retired:
    /// no outcome will ever answer them, so the game loop releases their
    /// `JoinerActions` records (`GameState::release_retired_requests`).
    /// Bounded by `joiner_actions::MAX_PENDING` (the oldest goes first).
    pub released_requests: Vec<u32>,
    /// Tier 3 S1 (§3.1) — the cells of a Strict seat's typed Hearth breaks whose `Refused` receipt
    /// retired (at most 4, the oldest goes first): the game loop drains them and says why
    /// (`GameState::release_retired_requests`). Mirror has no such receipt.
    pub refused_hearth_breaks: Vec<[i32; 3]>,
    /// Tier 3 S3 (§5.3) — the cells of a Strict seat's typed Stone Mill placements whose `Refused` receipt
    /// retired (at most 4, the oldest goes first): the game loop drains them and says "This needs natural
    /// stone under it." (`GameState::release_retired_requests`). Mirror has no such receipt.
    pub refused_stone_mills: Vec<[i32; 3]>,
    pack_flight: Option<pack::PackFlight>,
    pub(crate) quest_view: Option<crate::quest_wire::QuestView>,
    pub(crate) quest_note: Option<crate::quest_wire::QuestNote>,
    pack_buffer: pack::PackBuffer,
    last_recovery_id: u64,
    queued_action_receipts: usize,
    pending_action_ack: Option<crate::action_wire::AppliedActionAck>,
    queued_recovery_fence: Option<crate::action_identity::RecoveryCut>,
    transport: Box<dyn ClientTransport>,
    /// Return passes a Keep sent this connection, until the game saves them in My Keeps.
    #[cfg(not(target_arch = "wasm32"))]
    keep_passes: crate::keeps::PassInbox,
    /// Living world Tier 2 S10 — what the server has told this client of how many
    /// built where and how lived-in each region is (counts only). Bloom reads it.
    region_people: crate::region_people::RemotePeople,
    /// Tier 3 S1 (§11.3) — the Places this server has told this client of, by the pure map rule
    /// (`places_client`). It is part of the connection: a new connection starts it waiting.
    remote_places: crate::places_client::RemotePlaces<crate::places_wire::PlaceView>,
    /// Tier 3 S12a (D5, packet 83): the lamp and `has_line` the authority told this client per arch.
    remote_gates: crate::gates_wire::RemoteGates,
    /// Tier 3 S12a (D11, packet 84): the far host's server said this client's cart entered the buffer of
    /// a working arch (the keystone, and S12d fix round 1: the lamp and the line's tag judged at the ride), not
    /// yet taken by the game loop (`take_gate_entered`).
    /// The latest wins: a ride is acted on at the next frame boundary. Part of the connection. Native only:
    /// the web taster joins nobody (J4).
    /// The final security review, L5: with the host tick of the last state update read before it.
    #[cfg(not(target_arch = "wasm32"))]
    gate_entered: Option<(crate::gates_wire::GateEnteredPacket, u64)>,
    /// 2026-12 security review: what this client saw of its own cart rides, so a packet 84 is acted on
    /// only for a ride it made ([`crate::gate_travel::FarRideWatch`]). Per connection, as this client is.
    #[cfg(not(target_arch = "wasm32"))]
    far_ride_watch: crate::gate_travel::FarRideWatch,
    /// The host tick of the last state update read (`StateUpdatePacket::tick`): what a packet 84 is stamped
    /// with (the final security review, L5). Per connection.
    #[cfg(not(target_arch = "wasm32"))]
    last_state_tick: u64,
    /// Tier 3 S2 B5b (§7.4) — what this connection last saw of each Place for the player's own
    /// sign (`standing_show::SignMemory`). It is part of the connection: a reconnect starts it
    /// empty, so the first look at the first snapshot never toasts.
    standing_sign: crate::standing_show::SignMemory,
    /// Tier 3 S2 B5b (§7.4) — the handle this client's own signed join carried (the credential's
    /// display name, sanitised), for the villager's "Good to see you, <name>.". `None` for a
    /// guest or a join with no handle credential.
    own_handle: Option<String>,
    /// Tier 3 S1 (§3.1) — this join's `JoinRequest` carried no `auth_event`: the server has no
    /// verified key for this client, so it founds no Place and the client does not try.
    keyless: bool,
    /// Tier 3 S1 (§11.3) — the private Hearth window's state: the counter that allocates the
    /// incarnation of each view this connection asks for, the open view, and what the last
    /// views said of each place. Part of the connection, so a new one starts from 1.
    hearth: crate::hearth_wire::HearthClient,
    /// Tier 3 S9-9 — the joined Great Works window's state (`works_wire::WorkClient`): the opening counter, the open
    /// view and its offer. Part of the connection.
    work: crate::works_wire::WorkClient,
    /// Test-only: the `WorkReply` packets this client has taken in, whatever they said.
    #[cfg(test)]
    work_replies_seen: u32,
    /// Test-only: the `HearthReply` packets this client has taken in, whatever they said.
    #[cfg(test)]
    hearth_replies_seen: u32,
    /// Tier 3 S6b-1 (B5) — this connection's read of a plaque's Plan (`plan_copy_client`). Part of the
    /// connection: a new one starts with no read. Native only.
    #[cfg(not(target_arch = "wasm32"))]
    plan_read: crate::plan_copy_client::PlanReadClient,
    /// Tier 3 S6b-2 — this connection's upload (packet 86, `plan_upload_client`). Part of the connection: a new
    /// one starts with none. Native only.
    #[cfg(not(target_arch = "wasm32"))]
    plan_upload: crate::plan_upload_client::PlanUploadClient,
    /// Tier 3 S6b-1 fix round (B4-B9 review) — this connection's number in this process: a joined Plan copy's
    /// record belongs to the connection it was sent on (`plan_take_client`). Native only.
    #[cfg(not(target_arch = "wasm32"))]
    connection_serial: u64,
    pub state: ConnectionState,
    /// The sequence number (`InputPacket.tick`) the NEXT input goes out with:
    /// 1, 2, 3… per connection. The ONE input counter of a joined session —
    /// the server acknowledges these numbers (`last_acked_input`), so the
    /// client's prediction records under the number [`Self::send_input`]
    /// returns, never a counter of its own (Spec 04 §5.3.1). Never 0: the
    /// server reads 0 as "nothing received yet" and drops it.
    tick: u64,
    /// Latest state update from the server (consumed by game loop each frame).
    pub latest_state: Option<protocol::StateUpdatePacket>,
    /// World season last seen on this connection. Render-only, independent of local input numbering.
    pub(crate) canopy_clock: crate::canopy::VisitorClock,
    /// Tier 3 S8g-2 — what [`Self::latest_state`]'s own body said (`rope_wire::intake`, run
    /// before the update is kept, so the update itself no longer carries it); latest-wins with it.
    pub latest_own_body: crate::rope_wire::OwnBodyIntake,
    /// Tier 3 S8g-2 — the newest peer rope word of the updates since the game loop last took it
    /// (`rope_wire::PeerIntake::merge`): a later packet with no list leaves an earlier one.
    pub pending_peer_ropes: crate::rope_wire::PeerIntake,
    /// Each invalid rope kind is logged once per connection.
    rope_log: crate::rope_wire::IntakeLog,
    /// Chunk pushes received since the game loop last drained them (Phase
    /// B2a), each with the length `pending_block_changes` had when it
    /// arrived: the snapshot sits between those changes and the later ones,
    /// and is applied there (`chunk_intake::apply_in_order`) — a later
    /// change applied first would be overwritten by the older snapshot.
    /// Never trimmed: the server's credit window bounds it, and a server past
    /// [`MAX_QUEUED_CHUNK_PACKETS`] ends the session loudly instead.
    /// Phase B2b: the stream also carries `ColumnLocal` notes, queued here
    /// in arrival order with the pushes ([`crate::chunk_intake::StreamItem`]).
    pub chunk_queue: Vec<(usize, crate::chunk_intake::StreamItem)>,
    /// `ChunkData` packets received since the game loop last drained
    /// [`Self::chunk_queue`] that did not decode. Drained with it into
    /// `ChunkIntake::count_undecodable`: the server numbered them, so the
    /// cumulative ack and every drop's `as_of` must count them too (B2a
    /// review LOW-1).
    pub undecodable_chunks: u32,
    /// Spawn position from JoinAccept.
    pub spawn_pos: Option<(f32, f32, f32)>,
    /// Play mode received in the JoinAccept packet. Consumed once by the game
    /// loop via `set_play_mode` so the `is_creative` cache stays in lock-step.
    pub pending_play_mode: Option<crate::play_mode::PlayMode>,
    /// W2 — the host's difficulty string from `JoinAccept` (the field has
    /// always been on the wire). Consumed once by the game loop into
    /// `GameState.difficulty`, so a joiner's client-side mob/starvation sim
    /// runs at the host's difficulty, not its own default.
    pub pending_difficulty: Option<String>,
    /// The host's clock from `JoinAccept`, so the sky is right before the
    /// first StateUpdate (review W3 N5).
    pub pending_world_time: Option<u32>,
    /// Creator-gallery exhibits from JoinAccept (Spec 2026-06-19 §9). Consumed
    /// once by the game loop into `world.exhibits` so the joiner renders the
    /// world's authored 2D art. `None` until a JoinAccept arrives; empty for a
    /// normal world.
    pub pending_exhibits: Option<Vec<crate::exhibit::Exhibit>>,
    /// The host's world (seed, rules, spawn) from `JoinAccept`. Taken once by
    /// the loading screen, which builds the joined world from it BEFORE any
    /// terrain is generated (gap-audit T2-9).
    pub pending_joined_world: Option<JoinedWorld>,
    /// Join handshake state — drives whether/when the JoinRequest is sent.
    join: JoinFlow,
    /// Present remote players keyed by server slot, for the inspect view. Built
    /// from `Joined`/`Left` events.
    roster: HashMap<u32, RemoteIdentity>,
    /// Guardian copy GC-2 (v117): the server slots whose chat is copied to a grown-up, from
    /// `PlayerEventType::ChatCopied` (a slot leaves it when copy turns off or the player leaves).
    /// Bounded by [`MAX_COPIED_SLOTS`]. The Players window draws the name mark from it.
    copied: std::collections::HashSet<u32>,
    /// Operator npub pinned from the connect-string `#op=` fragment (C1). `None`
    /// = anonymous join; the server's identity proof (if any) is ignored.
    pinned_op_npub: Option<String>,
    /// The nonce bytes this client sent in its JoinRequest, kept to verify the
    /// server's identity proof when `JoinAccept` arrives.
    client_nonce: Vec<u8>,
    /// Verified operator npub, set once the server's proof checks out against the
    /// pinned operator. `None` = anonymous / unverified. Surfaced in the UI.
    pub verified_operator: Option<String>,
    /// A join by operator npub's My Servers row, written once this server's proof has checked
    /// and the join is accepted (2026-12 security review), never before.
    #[cfg(not(target_arch = "wasm32"))]
    pub my_server_on_verify: Option<crate::my_servers::PendingJoin>,
    /// A server-suggested resource pack (Spec 03 §11.6), set when a
    /// `ResourcePackSuggest` arrives. Consumed once by the game loop, which
    /// prompts the player + (on accept) fetches/loads it. `None` = none pending.
    pub pending_resource_pack: Option<protocol::ResourcePackSuggestPacket>,
    /// A pack suggestion has been taken on this connection: a server suggests its pack once, so a
    /// later one is ignored and cannot fill the chat (the 2026-12 security review).
    pack_suggested: bool,
    /// JSON of the latest Operator Console snapshot (Spec B task 7), set when an
    /// `OperatorSnapshot` arrives — the server only sends these to the verified
    /// operator. Stored as raw JSON so `RemoteClient` stays cross-platform (the
    /// native game loop parses it into a `ConsoleSnapshot` for the panel).
    pub pending_operator_snapshot_json: Option<String>,
    /// Stacks the server picked up on our behalf (death-drops phase 2b,
    /// `InventoryGrantPacket`). Drained each frame by `network_receive`,
    /// which decodes and adds them to the local player's inventory.
    pub pending_grants: Vec<protocol::InventoryGrantPacket>,
    /// MP-A3 — what the server decided about OUR body: it died (a fall or
    /// drowning the server saw, or our own reported death echoed back), or it
    /// respawned us after our `Respawn`, at the spawn point it holds. Other
    /// players' events are not queued. Drained each frame by `network_receive`.
    pub pending_life_events: Vec<OwnLifeEvent>,
    /// MP-D2b — the server's answers to our `EntityAttack` / `EntityInteract`
    /// requests (and, C2a, our `ItemAction`s, in the same arrival order), and
    /// the kills it credited to us. Drained each frame by `network_receive`;
    /// bounded like `pending_grants`.
    pub pending_outcomes: Vec<RequestOutcome>,
    pub pending_kills: Vec<protocol::KillEventPacket>,
    pub(crate) personal_inbox: Option<crate::personal_inbox::Inbox>,
    /// C3c-1-fix (M-4) — the server's refusals of our use-tagged edits
    /// (`StateUpdatePacket::refused_uses`), accumulated across every
    /// StateUpdate since the game loop last drained them (a delta, never read
    /// off `latest_state`). At most [`MAX_PENDING_REFUSED_USES`].
    pub pending_refused_uses: Vec<protocol::RefusedUse>,
    /// MP-A3 — the tick (`self.tick`) our last `Respawn` request went out, while
    /// the server has not yet answered with `Respawned`. `send_input` re-sends
    /// every [`RESPAWN_RESEND_TICKS`] until it does: the server drops a
    /// client's packets past its per-tick budget, and one lost `Respawn` would
    /// otherwise leave us walking about a respawned body the server holds dead.
    respawn_resend_from: Option<u64>,
    /// C3a-2a — the `op_seq` the last window op went out with: 1, 2, 3… per
    /// connection ([`Self::send_window_op`]).
    window_op_seq: u32,
    /// C3a-fix-1 — the highest server window event this client has applied
    /// (`window_events`), per connection. Stamped on every packet the server
    /// judges against the window as it goes out (`events_applied`): the game
    /// loop applies no event while it holds unsent edits or ops logged before
    /// it, so the count at sending is the count they were made at.
    events_applied: u32,
    /// Physical respawn generation, advanced by actual GameState application.
    pub(crate) actor_respawns: u32,
    received_actor_respawns: u32,
    /// Entity-event and block-change DELTAS accumulated across every
    /// StateUpdate since the game loop last drained them. `latest_state` is
    /// last-write-wins, which is right for snapshot fields (players,
    /// world_time, reserve) but silently dropped these deltas whenever a
    /// frame hitch batched two server ticks into one poll — lost spawns
    /// meant permanently invisible loot, lost despawns ghost items, lost
    /// block changes world desync. Drained via `std::mem::take` each frame.
    ///
    /// Entity deltas stay grouped per StateUpdate, in arrival order
    /// (`remote_entities::EntityDeltas`): an entity withdrawn in one packet
    /// and re-spawned in the next must not have the despawn applied last.
    pub pending_entity_batches: Vec<crate::remote_entities::EntityDeltas>,
    pub pending_block_changes: Vec<protocol::BlockChange>,
    /// Edits [`serialize_input_within_cap`] trimmed off an earlier input
    /// packet (or [`tag_cut`] / [`order_cut_at`] held back), oldest first,
    /// each with the `mined` tag of the break that made it, if it was one
    /// (C1; paired at the source, FU1), or (C3c-1) its use tag, and its own
    /// order stamp (C3b-fix-d, A-L3). [`Self::send_input`] puts them ahead of the next
    /// packet's own edits, so a burst too big for one packet is spread over
    /// several instead of the tail being lost (the host never saw it, so it
    /// could never refuse and un-ghost it on this client); a tag rides only
    /// with its own edit. At most [`INPUT_CARRY_OVER_MAX_CHANGES`].
    input_carry_over: Vec<PairedEdit>,
    /// C3b-fix-d (A-L3) — the order stamps (`window_ops::order_stamp`) of
    /// the NEXT input's edits, one each, noted by the game loop just before
    /// it ([`Self::note_edit_stamps`]). Never sent: each rides with its edit
    /// into `input_carry_over` if the edit has to wait, and the first one
    /// there is the cut the ops and requests made after it wait behind
    /// ([`Self::first_carried_stamp`]).
    next_edit_stamps: Vec<u64>,
    /// C3c-1 — the use tags of the NEXT input's edits, one each (`None` for
    /// an edit that is no use), noted by the game loop just before it
    /// ([`Self::note_edit_uses`]). Each rides with its edit from then on.
    next_edit_uses: Vec<Option<protocol::UseTag>>,
    /// C3c-1 — the order stamp of the first window op the game loop still
    /// holds unsent, noted just before the next input
    /// ([`Self::note_order_cut`]): an edit made after it waits for a later
    /// input, so the op (sent right after this input) reaches the server
    /// between the edits it was made between. A use's gain lands on the
    /// server's copy of the window when its edit is processed, so the order
    /// of an op and a use matters there.
    order_cut: Option<u64>,
    /// C3b-fix-b (B-M1) — requests made while edits were unsent, each with
    /// its order stamp, oldest first: they go right after the input that
    /// carries those edits ([`Self::queue_request`],
    /// [`Self::take_queued_requests`]).
    queued_requests: Vec<(u64, Request)>,
    /// World chat (Phase 2) — lines the server delivered to us this poll,
    /// drained by the game loop each frame into `ChatState`. Bounded like
    /// `pending_grants`: a hostile server can't grow this without limit
    /// between frames. Native-only — the web build carries no chat surface
    /// at all (`docs/foundations/2026-09-05-world-chat.md` §6).
    #[cfg(not(target_arch = "wasm32"))]
    pub pending_chat: Vec<protocol::ChatDeliverPacket>,
    /// World handover control frames from the host (payloads, oldest
    /// first), drained by the game loop each frame. Bounded like
    /// `pending_chat`; past the bound a frame is dropped and the handover it
    /// belonged to fails its own checks.
    #[cfg(not(target_arch = "wasm32"))]
    handover_inbox: std::collections::VecDeque<Vec<u8>>,
    #[cfg(not(target_arch = "wasm32"))]
    handover_inbox_bytes: usize,
    /// The connection is lent to a world-handover session: nothing is read
    /// or sent here, and the session isn't over (`state` is untouched).
    parked: bool,
    #[cfg(not(target_arch = "wasm32"))]
    personal_park: Option<personal_control::PersonalParkBinding>,
    #[cfg(not(target_arch = "wasm32"))]
    handover_drain: Option<park_control::Drain>,
    /// Gameplay that arrived while parked, handed back with the connection
    /// on a cancelled handover: read before the transport, in order.
    replay: std::collections::VecDeque<Vec<u8>>,
}

/// Most handover control frames / bytes the joined client holds between
/// frames (a proposal and the pause notices are all that arrive while it
/// still owns the connection).
#[cfg(not(target_arch = "wasm32"))]
pub const HANDOVER_INBOX_FRAMES: usize = 32;
#[cfg(not(target_arch = "wasm32"))]
pub const HANDOVER_INBOX_BYTES: usize = 256 * 1024;

/// C3c-1-fix (M-4) — most refusal notices [`RemoteClient::pending_refused_uses`]
/// holds before the game loop drains them (an honest server sends at most a
/// few a tick: its per-tick edit budget).
pub const MAX_PENDING_REFUSED_USES: usize = 256;

/// Most chunk packets [`RemoteClient::chunk_queue`] holds before the game
/// loop drains it. The server keeps at most `chunk_push::CHUNK_WINDOW_PACKETS`
/// unacknowledged, so an honest server never comes near this.
pub const MAX_QUEUED_CHUNK_PACKETS: usize = 4096;

/// This machine's render distance (columns), announced in every JoinRequest
/// so the server pushes chunks that far (Phase B2a). Kept in step with the
/// graphics settings by the game loop (`sync_graphics_to_engine`); `0` until
/// then, which the server reads as "use your own limit". A joined session
/// then sends its current render distance in every `InputPacket`.
static JOIN_RENDER_DISTANCE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Record the render distance a JoinRequest announces (clamped to `u8`).
pub fn set_join_render_distance(columns: i32) {
    JOIN_RENDER_DISTANCE.store(
        columns.clamp(0, i32::from(u8::MAX)) as u8,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The render distance a JoinRequest announces.
fn join_render_distance() -> u8 {
    JOIN_RENDER_DISTANCE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Build a guest JoinRequest (no Signet auth) — cross-platform (native + wasm),
/// so the WebSocket join path (browser + native) shares it. Accepted only by an
/// open (non-sign-in) server; a sign-in-required host rejects a guest join.
pub fn build_join_request_guest(player_name: &str, skin_key: u64) -> protocol::JoinRequestPacket {
    protocol::JoinRequestPacket {
        protocol_version: protocol::PROTOCOL_VERSION,
        player_name: player_name.to_string(),
        auth_event: None,
        handle_credential: None,
        skin_key,
        client_nonce_hex: random_nonce_hex(),
        worldgen_version: crate::world::worldgen_fingerprint(),
        ws_host: String::new(),
        render_distance: join_render_distance(),
        generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
        via_gate: false,
        arriving_from: None,
    }
}

/// 32 random bytes as lowercase hex — the client's server-auth challenge nonce
/// (Track 3). The server signs `challenge_msg(nonce, origin)` over it. Same OS
/// RNG (`getrandom`) the server uses to mint its own challenge nonces.
fn random_nonce_hex() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("OS RNG unavailable");
    hex::encode(buf)
}

/// Build the JoinRequest packet from PRE-BUILT auth material — pure, so it is
/// unit-testable without a live transport. The live authenticated path no longer
/// uses this (it signs lazily after the challenge via the `SignDriverFn`); this
/// remains the wire packer + the unit-test entry point. When `auth` is present
/// its signed wire event + optional handle credential are attached.
///
/// `skin_key: 0` (default) — the local player's `CosmeticDescriptor` lives on
/// `GameState` (`local_cosmetic`), not reachable here; native joins legitimately
/// announce the default skin until a skin-bytes delivery path exists.
///
/// Native-only because `JoinAuth` is sourced from the native Signet signer.
/// The live native auth path (`native_join_sign_driver` /
/// `connect_websocket_authed`) defers signing until the server's challenge
/// arrives instead of building the request with auth already in hand, so this
/// direct one-shot builder is exercised only by tests now.
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_join_request(
    player_name: &str,
    skin_key: u64,
    auth: Option<crate::signet::native_signer::JoinAuth>,
) -> protocol::JoinRequestPacket {
    let (auth_event, handle_credential) = match auth {
        Some(a) => (Some(a.auth_event), a.credential),
        None => (None, None),
    };
    protocol::JoinRequestPacket {
        protocol_version: protocol::PROTOCOL_VERSION,
        player_name: player_name.to_string(),
        auth_event,
        handle_credential,
        skin_key,
        client_nonce_hex: random_nonce_hex(),
        worldgen_version: crate::world::worldgen_fingerprint(),
        ws_host: String::new(),
        render_distance: join_render_distance(),
        generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
        via_gate: false,
        arriving_from: None,
    }
}

/// Test only: a transport that is not connected to anything, held for the moment a test wraps a client's
/// transport ([`RemoteClient::wrap_transport_for_test`]).
#[cfg(test)]
struct NoTransport;

#[cfg(test)]
impl ClientTransport for NoTransport {
    fn send_to_server(&self, _data: &[u8]) {}
    fn try_recv_from_server(&self) -> Option<crate::transport::Packet> {
        None
    }
}

impl RemoteClient {
    /// Keep `arm`, the way in the household let this join in by (Tier 3 S10a, D-R3). Native
    /// only: the web build joins nobody.
    #[cfg(not(target_arch = "wasm32"))]
    /// `generation` is the sign-in generation the arm was checked under (review fix D-R13): a
    /// visit outlives no sign-out, re-pairing or restore.
    pub(crate) fn set_visit(&mut self, arm: crate::join_rules::Arm, generation: u64) {
        self.visit = Some(arm);
        self.visit_generation = generation;
    }

    /// The way in this world was let in by; `None` if no join recorded one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn visit(&self) -> Option<crate::join_rules::Arm> {
        self.visit
    }

    /// The sign-in generation the visit's arm was checked under.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn visit_generation(&self) -> u64 {
        self.visit_generation
    }

    /// Test only: put this client's transport inside `wrap` (a test counts what the client sends).
    #[cfg(test)]
    pub(crate) fn wrap_transport_for_test(&mut self, wrap: impl FnOnce(Box<dyn ClientTransport>) -> Box<dyn ClientTransport>) {
        let inner = std::mem::replace(&mut self.transport, Box::new(NoTransport));
        self.transport = wrap(inner);
    }

    /// The join origin THIS client signs and verifies the server's identity
    /// proof over, built from its own transport (`signet::client_join_origin`):
    /// the QUIC exporter, else the WebSocket host it dialled, else `unbound`.
    fn own_join_origin(&self) -> String {
        crate::signet::client_join_origin(
            self.transport.channel_binding(),
            self.transport.ws_host().as_deref(),
        )
    }

    /// Authenticated join over a transport the caller already built.
    ///
    /// The online path needs this because the connection is not made by dialling
    /// one address: it is the winner of a race across several candidates on a
    /// pre-bound socket (`network::connect_to_server_on_socket`). Everything
    /// after that — challenge, sign, JoinRequest — is the one authenticated
    /// handshake every join runs.
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(dead_code)] // Driven by the online join loop (later task).
    pub fn connect_authed_on_transport(
        transport: Box<dyn ClientTransport>,
        player_name: &str,
        driver: SignDriverFn,
        pinned_op_npub: Option<String>,
    ) -> Self {
        Self::connect_authed_on_transport_as(transport, player_name, driver, pinned_op_npub, false, None)
    }

    /// [`Self::connect_authed_on_transport`], saying whether the join is a Gate crossing (Tier 3 S12a D1, D6:
    /// `JoinRequestPacket::via_gate`, which the far host checks against its working arch), and, for a joiner
    /// riding on out of a world it was joined to (S12d), the persona of the host it came from
    /// (`JoinRequestPacket::arriving_from`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_authed_on_transport_as(
        transport: Box<dyn ClientTransport>,
        player_name: &str,
        driver: SignDriverFn,
        pinned_op_npub: Option<String>,
        via_gate: bool,
        arriving_from: Option<[u8; 32]>,
    ) -> Self {
        log::info!("Joining over an online transport (QUIC, authed)...");
        let mut request = build_join_request_guest(player_name, 0);
        request.via_gate = via_gate;
        request.arriving_from = arriving_from.filter(|_| via_gate);
        Self::from_transport_authed(transport, request, driver, pinned_op_npub)
    }

    /// Connect to a dedicated server over WebSocket as a **guest** — the path a signed-out
    /// native client uses. A sign-in-required server — every dedicated server by default —
    /// refuses it. `url` is `ws://host:port` or `wss://host/ws`. Native only: the web build has
    /// no network join (Tier 3 S10a, decision 11). The game's own guest join goes through
    /// [`Self::from_transport_with`] (review fix D-R18); this is the tests' way in.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn connect_websocket(
        url: &str,
        player_name: &str,
        pinned_op_npub: Option<String>,
    ) -> Result<Self, String> {
        let transport: Box<dyn ClientTransport> =
            Box::new(crate::ws_transport::connect_ws(url)?);
        log::info!("Connecting to server at {url} (WebSocket, guest)...");
        Ok(Self::from_transport(
            transport,
            build_join_request_guest(player_name, 0),
            pinned_op_npub,
        ))
    }

    /// Connect to a dedicated server over WebSocket with **verified identity**
    /// (native only). Like `connect_websocket` but defers the JoinRequest
    /// until the challenge arrives, then signs via `driver(nonce, origin)`. On any signer error
    /// the caller may fall back to a guest `connect_websocket`.
    /// Live callers: the native `ws://` / `axenstax://` joins in game_loop.rs
    /// (signed by the restored bunker via `native_join_sign_driver`). WebSocket has no channel binding, so the joiner signs
    /// `axenstax-join:ws-host:<the host it dialled>` (v66) and declares that
    /// host in the JoinRequest; a server with `--public-host` refuses any other
    /// host (Spec 04 §1.8.1). `url` must be the address actually dialled.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_websocket_authed(
        url: &str,
        player_name: &str,
        driver: SignDriverFn,
        pinned_op_npub: Option<String>,
    ) -> Result<Self, String> {
        let transport: Box<dyn ClientTransport> =
            Box::new(crate::ws_transport::connect_ws(url)?);
        log::info!("Connecting to server at {url} (WebSocket, authed)...");
        Ok(Self::from_transport_authed(
            transport,
            build_join_request_guest(player_name, 0),
            driver,
            pinned_op_npub,
        ))
    }

    /// Build a client around a transport, sending the JoinRequest immediately
    /// (guest path). Transport-agnostic (QUIC / WebSocket / channel). Tests only: the game's own
    /// guest join is [`Self::from_transport_with`] under its sign-in (review fix D-R18).
    #[cfg(test)]
    pub(crate) fn from_transport(
        transport: Box<dyn ClientTransport>,
        join_req: protocol::JoinRequestPacket,
        pinned_op_npub: Option<String>,
    ) -> Self {
        let sent = Self::from_transport_with(transport, join_req, pinned_op_npub, |send| {
            send();
            Ok::<(), std::convert::Infallible>(())
        });
        match sent {
            Ok(client) => client,
            Err(never) => match never {},
        }
    }

    /// [`Self::from_transport`], the JoinRequest's send handed to `commit`, which does it or
    /// refuses (review fix D-R18: a guest join goes out only under the sign-in it was checked
    /// under). A refusal builds no client, and the transport is dropped.
    pub(crate) fn from_transport_with<E>(
        transport: Box<dyn ClientTransport>,
        mut join_req: protocol::JoinRequestPacket,
        pinned_op_npub: Option<String>,
        commit: impl FnOnce(&mut dyn FnMut()) -> Result<(), E>,
    ) -> Result<Self, E> {
        // v66: a WebSocket joiner declares the host it dialled — the server
        // checks it and signs its identity proof over it, guests included.
        join_req.ws_host = transport.ws_host().unwrap_or_default();
        let client_nonce = hex::decode(&join_req.client_nonce_hex).unwrap_or_default();
        let req_keyless = join_req.auth_event.is_none();
        let packet = protocol::serialize_packet(PacketType::JoinRequest, &join_req);
        commit(&mut || transport.send_to_server(&packet))?;
        Ok(Self {
            #[cfg(not(target_arch = "wasm32"))]
            visit: None,
            #[cfg(not(target_arch = "wasm32"))]
            visit_generation: 0,
            transport,
            inventory_mode: crate::action_identity::InventoryMode::Mirror,
            action_journal: None,
            personal_initial_window_applied: false,
            initial_window_locks: None,
            recovery_prepare: None,
            recovery_assembly: None,
            action_receipts: std::collections::VecDeque::with_capacity(crate::action_journal::MAX_ACTIONS),
            refill_refused: false,
            released_requests: Vec::new(),
            refused_hearth_breaks: Vec::new(),
            refused_stone_mills: Vec::new(),
            pack_flight: None,
            quest_view: None,
            quest_note: None,
            pack_buffer: Default::default(),
            last_recovery_id: 0,
            queued_action_receipts: 0,
            pending_action_ack: None,
            queued_recovery_fence: None,
            state: ConnectionState::Connecting,
            tick: 1,
            latest_state: None,
            canopy_clock: Default::default(),
            latest_own_body: Default::default(),
            pending_peer_ropes: Default::default(),
            rope_log: Default::default(),
            chunk_queue: Vec::new(),
            undecodable_chunks: 0,
            spawn_pos: None,
            pending_play_mode: None,
            pending_difficulty: None,
            pending_world_time: None,
            pending_exhibits: None,
            #[cfg(not(target_arch = "wasm32"))]
            keep_passes: Default::default(),
            region_people: Default::default(),
            remote_places: Default::default(),
            remote_gates: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            gate_entered: None,
            #[cfg(not(target_arch = "wasm32"))]
            far_ride_watch: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            last_state_tick: 0,
            standing_sign: Default::default(),
            own_handle: None,
            keyless: req_keyless,
            hearth: Default::default(),
            work: Default::default(),
            #[cfg(test)]
            work_replies_seen: 0,
            #[cfg(test)]
            hearth_replies_seen: 0,
            #[cfg(not(target_arch = "wasm32"))]
            plan_read: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            plan_upload: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            connection_serial: plan_read::next_connection_serial(),
            pending_joined_world: None,
            join: JoinFlow::Sent,
            roster: HashMap::new(),
            copied: std::collections::HashSet::new(),
            pinned_op_npub,
            client_nonce,
            verified_operator: None,
            #[cfg(not(target_arch = "wasm32"))]
            my_server_on_verify: None,
            pending_resource_pack: None,
            pack_suggested: false,
            pending_grants: Vec::new(),
            pending_life_events: Vec::new(),
            pending_outcomes: Vec::new(),
            pending_kills: Vec::new(),
            personal_inbox: None,
            pending_refused_uses: Vec::new(),
            respawn_resend_from: None,
            window_op_seq: 0,
            events_applied: 0,
            actor_respawns: 0,
            received_actor_respawns: 0,
            pending_operator_snapshot_json: None,
            pending_entity_batches: Vec::new(),
            pending_block_changes: Vec::new(),
            input_carry_over: Vec::new(),
            next_edit_stamps: Vec::new(),
            next_edit_uses: Vec::new(),
            order_cut: None,
            queued_requests: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            pending_chat: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            handover_inbox: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            handover_inbox_bytes: 0,
            parked: false,
            #[cfg(not(target_arch = "wasm32"))]
            personal_park: None,
            #[cfg(not(target_arch = "wasm32"))]
            handover_drain: None,
            replay: Default::default(),
        })
    }

    /// Build a client around a transport WITHOUT sending the JoinRequest. The
    /// authenticated handshake waits for the server's `ChallengePacket`, signs
    /// it via `driver`, and only then sends (see `poll`).
    fn from_transport_authed(
        transport: Box<dyn ClientTransport>,
        mut base: protocol::JoinRequestPacket,
        driver: SignDriverFn,
        pinned_op_npub: Option<String>,
    ) -> Self {
        // v66: declare the dialled WS host; the signed origin names the same one.
        base.ws_host = transport.ws_host().unwrap_or_default();
        let client_nonce = hex::decode(&base.client_nonce_hex).unwrap_or_default();
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            visit: None,
            #[cfg(not(target_arch = "wasm32"))]
            visit_generation: 0,
            transport,
            inventory_mode: crate::action_identity::InventoryMode::Mirror,
            action_journal: None,
            personal_initial_window_applied: false,
            initial_window_locks: None,
            recovery_prepare: None,
            recovery_assembly: None,
            action_receipts: std::collections::VecDeque::with_capacity(crate::action_journal::MAX_ACTIONS),
            refill_refused: false,
            released_requests: Vec::new(),
            refused_hearth_breaks: Vec::new(),
            refused_stone_mills: Vec::new(),
            pack_flight: None,
            quest_view: None,
            quest_note: None,
            pack_buffer: Default::default(),
            last_recovery_id: 0,
            queued_action_receipts: 0,
            pending_action_ack: None,
            queued_recovery_fence: None,
            state: ConnectionState::Connecting,
            tick: 1,
            latest_state: None,
            canopy_clock: Default::default(),
            latest_own_body: Default::default(),
            pending_peer_ropes: Default::default(),
            rope_log: Default::default(),
            chunk_queue: Vec::new(),
            undecodable_chunks: 0,
            spawn_pos: None,
            pending_play_mode: None,
            pending_difficulty: None,
            pending_world_time: None,
            pending_exhibits: None,
            #[cfg(not(target_arch = "wasm32"))]
            keep_passes: Default::default(),
            region_people: Default::default(),
            remote_places: Default::default(),
            remote_gates: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            gate_entered: None,
            #[cfg(not(target_arch = "wasm32"))]
            far_ride_watch: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            last_state_tick: 0,
            standing_sign: Default::default(),
            own_handle: None,
            keyless: false,
            hearth: Default::default(),
            work: Default::default(),
            #[cfg(test)]
            work_replies_seen: 0,
            #[cfg(test)]
            hearth_replies_seen: 0,
            #[cfg(not(target_arch = "wasm32"))]
            plan_read: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            plan_upload: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            connection_serial: plan_read::next_connection_serial(),
            pending_joined_world: None,
            join: JoinFlow::AwaitingChallenge { base, driver: Some(driver) },
            roster: HashMap::new(),
            copied: std::collections::HashSet::new(),
            pinned_op_npub,
            client_nonce,
            verified_operator: None,
            #[cfg(not(target_arch = "wasm32"))]
            my_server_on_verify: None,
            pending_resource_pack: None,
            pack_suggested: false,
            pending_grants: Vec::new(),
            pending_life_events: Vec::new(),
            pending_outcomes: Vec::new(),
            pending_kills: Vec::new(),
            personal_inbox: None,
            pending_refused_uses: Vec::new(),
            respawn_resend_from: None,
            window_op_seq: 0,
            events_applied: 0,
            actor_respawns: 0,
            received_actor_respawns: 0,
            pending_operator_snapshot_json: None,
            pending_entity_batches: Vec::new(),
            pending_block_changes: Vec::new(),
            input_carry_over: Vec::new(),
            next_edit_stamps: Vec::new(),
            next_edit_uses: Vec::new(),
            order_cut: None,
            queued_requests: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            pending_chat: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            handover_inbox: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            handover_inbox_bytes: 0,
            parked: false,
            #[cfg(not(target_arch = "wasm32"))]
            personal_park: None,
            #[cfg(not(target_arch = "wasm32"))]
            handover_drain: None,
            replay: Default::default(),
        }
    }

    /// Poll for server messages. Call each frame.
    /// Returns true if state changed (e.g., join accepted, state update received).
    pub fn poll(&mut self) -> bool {
        if self.personal_inbox.as_ref().is_some_and(|inbox| inbox.timed_out()) {
            self.state = ConnectionState::Failed("Personal state wasn't received and applied in time.".into()); return true;
        }
        // A connection lent to a handover session is read by that session.
        if self.parked {
            return false;
        }
        let mut changed = false;
        // Read BEFORE draining: every packet the peer sent before the link
        // went (a kick's JoinReject included) is then already queued, and is
        // handled first — so its reason wins over the generic one below.
        let transport_closed = self.transport.is_closed();

        #[cfg(not(target_arch = "wasm32"))]
        let mut drain_reads = 0;
        loop {
            #[cfg(not(target_arch = "wasm32"))]
            if !self.park_poll_can_read(drain_reads) { break; }
            let Some(packet) = self.replay.pop_front().or_else(|| self.transport.try_recv_from_server()) else { break };
            #[cfg(not(target_arch = "wasm32"))]
            if self.handover_drain.is_some() {
                drain_reads += 1;
                self.handover_carrier_read();
                if packet.len() > protocol::MAX_WIRE_PACKET_LEN {
                    self.refuse_park_drain("The host sent an oversized packet during handover.", packet);
                    changed = true;
                    break;
                }
            }
            if let Some((ptype, payload)) = protocol::deserialize_header(&packet) {
                match ptype {
                    PacketType::JoinAccept => {
                        if !matches!(&self.state, ConnectionState::Connecting) {
                            self.state = ConnectionState::Failed("Unexpected JoinAccept outside initial admission".into());
                            changed = true;
                            continue;
                        }
                        if let Ok(accept) = protocol::safe_deserialize::<protocol::JoinAcceptPacket>(payload) {
                            // C1 — enforce the server's identity proof against the
                            // pinned operator before trusting the connection. Native
                            // only (verification needs the `nostr` crate); the browser
                            // client ignores the proof and joins as today.
                            #[cfg(not(target_arch = "wasm32"))]
                            let refusal: Option<String> = {
                                use crate::server_identity::proof::{
                                    evaluate_server_identity, ServerAuthOutcome,
                                };
                                match evaluate_server_identity(
                                    self.pinned_op_npub.as_deref(),
                                    accept.server_identity.as_ref(),
                                    &self.client_nonce,
                                    // v63/v66: verify over OUR join origin
                                    // (channel binding, or the WS host we
                                    // dialled), so a proof relayed from
                                    // another leg or address fails.
                                    &self.own_join_origin(),
                                    nostr::Timestamp::now(),
                                ) {
                                    ServerAuthOutcome::Verified(op) => {
                                        log::info!("Server identity verified: operator {op}");
                                        self.verified_operator = Some(op);
                                        None
                                    }
                                    ServerAuthOutcome::Anonymous => None,
                                    ServerAuthOutcome::Refused(reason) => Some(reason),
                                }
                            };
                            #[cfg(target_arch = "wasm32")]
                            let refusal: Option<String> = None;
                            // A spawn no sane world could hold is refused before
                            // anything is derived from it (chunk coordinates).
                            let refusal =
                                refusal.or_else(|| join_spawn_refusal(&accept).map(str::to_string));
                            // A world made with a terrain generator this build
                            // doesn't have would generate with the wrong one.
                            let refusal = refusal.or_else(|| join_generator_refusal(&accept));
                            let refusal = refusal.or_else(|| join_pace_refusal(&accept.world_rules));

                            if let Some(reason) = refusal {
                                log::warn!("Refusing server (identity): {reason}");
                                self.state = ConnectionState::Failed(reason);
                                changed = true;
                            } else {
                                log::info!(
                                    "Joined server as player {} (seed: {}, mode: {:?})",
                                    accept.player_index, accept.seed, accept.play_mode
                                );
                                {
                                    self.personal_inbox = accept.has_personal_state.then(|| crate::personal_inbox::Inbox::new(accept.action_session, accept.action_life));
                                    self.personal_initial_window_applied = false;
                                    self.initial_window_locks = None;
                                }
                                // The proof checked and the join is accepted: only now is a
                                // join by operator npub remembered in My Servers.
                                #[cfg(not(target_arch = "wasm32"))]
                                if self.verified_operator.is_some()
                                    && let Some(row) = self.my_server_on_verify.take()
                                {
                                    row.record();
                                }
                                self.actor_respawns = accept.action_life;
                                self.received_actor_respawns = accept.action_life;
                                self.inventory_mode = accept.inventory_mode;
                                self.action_journal = Some(crate::action_journal::ActionJournal::new(accept.action_session, accept.action_life));
                                self.pack_flight = None;
                                self.quest_view = None;
                                self.quest_note = None;
                                self.pack_buffer = Default::default();
                                self.spawn_pos =
                                    Some((accept.spawn_x, accept.spawn_y, accept.spawn_z));
                                // Queue play_mode for game loop to apply via set_play_mode.
                                self.pending_play_mode = Some(accept.play_mode);
                                self.pending_difficulty = Some(accept.difficulty.clone());
                                self.pending_world_time = Some(accept.world_time);
                                // The host's world (seed + rules + spawn) for the
                                // loading screen to build ours from (T2-9).
                                self.pending_joined_world = Some(JoinedWorld::from_accept(&accept));
                                // Queue authored exhibits for the game loop to apply
                                // into world.exhibits (Creator Gallery render path).
                                self.pending_exhibits = Some(accept.exhibits);
                                self.state = ConnectionState::Connected {
                                    player_index: accept.player_index,
                                    seed: accept.seed,
                                };
                                changed = true;
                            }
                        }
                    }
                    PacketType::JoinReject => {
                        if let Ok(reject) = protocol::safe_deserialize::<protocol::JoinRejectPacket>(payload) {
                            log::warn!("Join rejected: {}", reject.reason);
                            let reason = host_refusal_text(reject.reason, self.awaiting_signer());
                            self.state = ConnectionState::Failed(reason);
                            changed = true;
                        }
                    }
                    PacketType::StateUpdate => {
                        // Tier 3 S8g-2 (fix round, M3/M4) — an update that fails to decode clears
                        // the peer ropes, as an invalid list does.
                        let decoded = crate::rope_wire::decode_state(payload, &mut self.rope_log);
                        if let Err(clear) = &decoded {
                            self.pending_peer_ropes.merge(clear.clone());
                        }
                        if let Ok(mut state) = decoded {
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                self.last_state_tick = state.tick;
                            }
                            // Deltas accumulate — see the pending_* field docs.
                            // Snapshot fields stay latest-wins via latest_state.
                            let deltas = crate::remote_entities::EntityDeltas::take_from(&mut state);
                            if !deltas.is_empty() {
                                self.pending_entity_batches.push(deltas);
                            }
                            self.pending_block_changes.append(&mut state.block_changes);
                            // C3c-1-fix (M-4) — our refused uses, each once.
                            // A hostile server can't grow this without limit
                            // between frames.
                            let room = MAX_PENDING_REFUSED_USES.saturating_sub(self.pending_refused_uses.len());
                            let take = state.refused_uses.len().min(room);
                            self.pending_refused_uses.extend(state.refused_uses.drain(..take));
                            // C3b-2 — this packet's block views go in the world
                            // stream after its block changes (and after every
                            // chunk push that arrived before it). Not numbered
                            // stream packets: no bound, no acknowledgement.
                            for view in state.block_views.drain(..) {
                                self.chunk_queue.push((
                                    self.pending_block_changes.len(),
                                    crate::chunk_intake::StreamItem::View(Box::new(view)),
                                ));
                            }
                            // C3c-3b — and its attachment changes, the same way.
                            for change in state.attachment_changes.drain(..) {
                                self.chunk_queue.push((
                                    self.pending_block_changes.len(),
                                    crate::chunk_intake::StreamItem::Attachment(change),
                                ));
                            }
                            // Tier 3 S8g-2 — the rope fields, judged and taken out here, the
                            // one intake (plan §8.2): a bad rope costs nothing above.
                            let (own_body, peers) = crate::rope_wire::intake(&mut state, &mut self.rope_log);
                            self.latest_own_body = own_body;
                            self.pending_peer_ropes.merge(peers);
                            self.latest_state = Some(state);
                            changed = true;
                        }
                    }
                    PacketType::ChunkData => {
                        match protocol::safe_deserialize::<protocol::ChunkDataPacket>(payload) {
                            Ok(chunk) if self.chunk_queue.len() < MAX_QUEUED_CHUNK_PACKETS => {
                                self.chunk_queue.push((
                                    self.pending_block_changes.len(),
                                    crate::chunk_intake::StreamItem::Chunk(chunk),
                                ));
                                changed = true;
                            }
                            Ok(_) => {
                                // A server past its own credit window: never
                                // drop part of the world silently — end it.
                                log::error!(
                                    "Server sent over {MAX_QUEUED_CHUNK_PACKETS} undrained chunk packets; leaving"
                                );
                                self.state = ConnectionState::Failed(
                                    "The server sent more world data than this game can take in.".to_string(),
                                );
                                changed = true;
                            }
                            Err(e) => {
                                log::warn!("Undecodable chunk packet: {e}");
                                self.undecodable_chunks = self.undecodable_chunks.wrapping_add(1);
                            }
                        }
                    }
                    // Phase B2b — "this column is local": in line with the
                    // pushes, numbered with them (it counts towards the ack).
                    PacketType::ColumnLocal => {
                        match protocol::safe_deserialize::<protocol::ColumnLocalPacket>(payload) {
                            Ok(note) if self.chunk_queue.len() < MAX_QUEUED_CHUNK_PACKETS => {
                                self.chunk_queue.push((
                                    self.pending_block_changes.len(),
                                    crate::chunk_intake::StreamItem::Local((note.cx, note.cz), note.hash),
                                ));
                                changed = true;
                            }
                            Ok(_) => {
                                log::error!(
                                    "Server sent over {MAX_QUEUED_CHUNK_PACKETS} undrained chunk packets; leaving"
                                );
                                self.state = ConnectionState::Failed(
                                    "The server sent more world data than this game can take in.".to_string(),
                                );
                                changed = true;
                            }
                            Err(e) => {
                                // B2b review LOW-1 — its column is unknown, so
                                // it can be neither taken in nor let go of; an
                                // honest server of this version never sends
                                // one. End the session with a reason rather
                                // than wait on a column for good.
                                log::error!("Undecodable column note: {e}; leaving");
                                self.state = ConnectionState::Failed(HOST_BAD_WORLD_DATA.to_string());
                                changed = true;
                            }
                        }
                    }
                    PacketType::PlayerEvent => {
                        if let Ok(event) = protocol::safe_deserialize::<protocol::PlayerEventPacket>(payload) {
                            match &event.event {
                                protocol::PlayerEventType::Joined { name, npub } => {
                                    log::info!("Player {} joined: {}", event.player_index, name);
                                    self.roster.insert(
                                        event.player_index,
                                        RemoteIdentity { handle: name.clone(), npub: npub.clone() },
                                    );
                                    changed = true;
                                }
                                protocol::PlayerEventType::Left => {
                                    log::info!("Player {} left", event.player_index);
                                    self.roster.remove(&event.player_index);
                                    self.copied.remove(&event.player_index);
                                    changed = true;
                                }
                                // MP-A3 — death and respawn are server-held.
                                // Only our own body's are ours to act on;
                                // bounded like `pending_grants`.
                                // A `Died` while our own `Respawn` is
                                // unanswered is about the life we already
                                // left (review D2a-verify N1): the stream is
                                // ordered, and the server answers `Respawned`
                                // before it can kill the new body, so any
                                // death before that answer is the old one —
                                // an echo of a death this client took itself.
                                // Taken, it would kill the respawned client
                                // a second time.
                                protocol::PlayerEventType::Died
                                | protocol::PlayerEventType::DiedOf { .. } => {
                                    if self.player_index() == Some(event.player_index)
                                        && self.respawn_resend_from.is_none()
                                        && self.pending_life_events.len() < MAX_LIFE_EVENTS_PER_POLL
                                    {
                                        let (cause, kept) = match event.event {
                                            protocol::PlayerEventType::DiedOf { cause, kept_at_hearth } => {
                                                (damage_cause_from_wire(cause), Some(kept_at_hearth))
                                            }
                                            _ => (crate::survival::DamageCause::Generic, None),
                                        };
                                        self.pending_life_events.push(OwnLifeEvent::Died(cause, kept));
                                        // Tier 3 S6b-1 (B5): the seat's own death drops its Plan read.
                                        #[cfg(not(target_arch = "wasm32"))]
                                        self.plan_read.cancel();
                                        // Tier 3 S6b-2: and its upload (the cancel goes at the next frame).
                                        #[cfg(not(target_arch = "wasm32"))]
                                        self.plan_upload.cancel();
                                        changed = true;
                                    }
                                }
                                protocol::PlayerEventType::GraveAt { x, y, z } => {
                                    if self.player_index() == Some(event.player_index)
                                        && self.pending_life_events.len() < MAX_LIFE_EVENTS_PER_POLL {
                                        self.pending_life_events.push(OwnLifeEvent::GraveAt([*x, *y, *z]));
                                        changed = true;
                                    }
                                }
                                protocol::PlayerEventType::ArmourWorn { hits } => {
                                    if self.player_index() == Some(event.player_index)
                                        && has_room(self.pending_life_events.len(), MAX_LIFE_EVENTS_PER_POLL, event.window_event)
                                    {
                                        self.pending_life_events
                                            .push(OwnLifeEvent::ArmourWorn(*hits, event.window_event));
                                        changed = true;
                                    }
                                }
                                protocol::PlayerEventType::ShieldWorn { slot, hand, durability, amount } => {
                                    if self.player_index() == Some(event.player_index)
                                        && has_room(self.pending_life_events.len(), MAX_LIFE_EVENTS_PER_POLL, event.window_event)
                                    {
                                        self.pending_life_events.push(OwnLifeEvent::ShieldWorn {
                                            slot: *slot,
                                            hand: *hand,
                                            durability: *durability,
                                            amount: *amount,
                                            event: event.window_event,
                                        });
                                        changed = true;
                                    }
                                }
                                // Review D2b B2 — an unknown species (a newer
                                // server) is ignored.
                                protocol::PlayerEventType::FreePlacement { block } => {
                                    if self.player_index() == Some(event.player_index)
                                        && self.pending_life_events.len() < MAX_LIFE_EVENTS_PER_POLL
                                    {
                                        self.pending_life_events.push(OwnLifeEvent::FreePlacement(*block));
                                        changed = true;
                                    }
                                }
                                protocol::PlayerEventType::ChatCopied { on } => {
                                    if !*on {
                                        changed |= self.copied.remove(&event.player_index);
                                    } else if self.copied.len() < MAX_COPIED_SLOTS {
                                        changed |= self.copied.insert(event.player_index);
                                    }
                                }
                                protocol::PlayerEventType::Bred { offspring } => {
                                    if self.player_index() == Some(event.player_index)
                                        && self.pending_life_events.len() < MAX_LIFE_EVENTS_PER_POLL
                                        && let Some(kind) = crate::remote_mobs::mob_type_for(*offspring)
                                    {
                                        self.pending_life_events.push(OwnLifeEvent::Bred(kind));
                                        changed = true;
                                    }
                                }
                                protocol::PlayerEventType::Respawned { x, y, z, respawns } => {
                                    if self.player_index() == Some(event.player_index) {
                                        // The server has answered: stop asking,
                                        // whether or not the position is usable.
                                        if *respawns <= self.received_actor_respawns { continue; }
                                        if self.received_actor_respawns.checked_add(1) != Some(*respawns) {
                                            self.state = ConnectionState::Failed("Invalid physical respawn generation".into()); changed = true; continue;
                                        }
                                        // Held to the same range as a JoinAccept
                                        // spawn: a hostile host could otherwise
                                        // put us anywhere finite.
                                        let at = glam::Vec3::new(*x, *y, *z);
                                        if at.is_finite()
                                            && join_spawn_in_range(at)
                                            && self.pending_life_events.len() < MAX_LIFE_EVENTS_PER_POLL
                                        {
                                            if let Some(inbox) = &mut self.personal_inbox && let Err(error) = inbox.observe_respawn(*respawns) { self.state = ConnectionState::Failed(error); }
                                            self.received_actor_respawns = *respawns;
                                            self.respawn_resend_from = None;
                                            self.pending_life_events.push(OwnLifeEvent::Respawned { at, respawns: *respawns });
                                            changed = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    PacketType::Challenge => {
                        // Phase 4 — an authenticated join is waiting for this.
                        // Kick off signing of `{nonce, origin}` off the main loop;
                        // the JoinRequest is sent once the signature lands (below).
                        // Guest joins (already `Sent`) ignore the challenge.
                        if let Ok(chal) =
                            protocol::safe_deserialize::<protocol::ChallengePacket>(payload)
                            && matches!(self.join, JoinFlow::AwaitingChallenge { .. })
                                && let JoinFlow::AwaitingChallenge { base, driver } =
                                    std::mem::replace(&mut self.join, JoinFlow::Sent)
                                {
                                    match driver {
                                        // Defence in depth (review N3): only
                                        // ever hand the bunker the one shape a
                                        // real host sends — 32 bytes, lowercase
                                        // hex — never an arbitrary string.
                                        Some(_) if !is_challenge_nonce_hex(&chal.nonce_hex) => {
                                            self.state = ConnectionState::Failed(
                                                "server sent a malformed join challenge".to_string(),
                                            );
                                        }
                                        Some(d) => {
                                            // Audit fix B (v63): the origin is
                                            // built from OUR transport (channel
                                            // binding, or the WS host we dialled,
                                            // v66) — never taken from the server,
                                            // which could be a relay or be
                                            // fishing for a web login.
                                            let origin = self.own_join_origin();
                                            let rx = d(chal.nonce_hex, origin);
                                            self.join = JoinFlow::Signing { base, rx };
                                        }
                                        None => { /* no driver — leave as Sent */ }
                                    }
                                }
                    }
                    PacketType::Ping => {
                        // Respond with pong
                        let pong = protocol::serialize_packet(PacketType::Pong, &());
                        self.transport.send_to_server(&pong);
                    }
                    PacketType::OperatorSnapshot => {
                        // The server streams these only to the verified operator
                        // (Spec B task 7). Store the raw JSON for the game loop.
                        if let Ok(snap) = protocol::safe_deserialize::<
                            protocol::OperatorSnapshotPacket,
                        >(payload)
                        {
                            self.pending_operator_snapshot_json = Some(snap.snapshot_json);
                            changed = true;
                        }
                    }
                    PacketType::InteractOutcome => {
                        if let Ok(out) = protocol::safe_deserialize::<
                            protocol::InteractOutcomePacket,
                        >(payload)
                            && has_room(self.pending_outcomes.len(), MAX_UNNUMBERED_PER_POLL, out.window_event)
                        {
                            self.pending_outcomes.push(RequestOutcome::Interact(out));
                            changed = true;
                        }
                    }
                    PacketType::ItemActionOutcome => {
                        if let Ok(out) = protocol::safe_deserialize::<
                            protocol::ItemActionOutcomePacket,
                        >(payload)
                            && has_room(self.pending_outcomes.len(), MAX_UNNUMBERED_PER_POLL, out.window_event)
                        {
                            self.pending_outcomes.push(RequestOutcome::Item(out));
                            changed = true;
                        }
                    }
                    // C3b-1 — container answers, in order with the outcomes.
                    PacketType::ContainerOpened => {
                        if let Ok(opened) = protocol::safe_deserialize::<
                            protocol::ContainerOpenedPacket,
                        >(payload)
                            // C3b-fix-a (v78) — an opened container is a
                            // numbered view: never dropped by the cap.
                            && has_room(self.pending_outcomes.len(), MAX_UNNUMBERED_PER_POLL, opened.window_event)
                        {
                            self.pending_outcomes.push(RequestOutcome::ContainerOpened(opened));
                            changed = true;
                        }
                    }
                    PacketType::WindowSlotSet => {
                        if let Ok(set) = protocol::safe_deserialize::<
                            protocol::WindowSlotSetPacket,
                        >(payload)
                            && has_room(self.pending_outcomes.len(), MAX_UNNUMBERED_PER_POLL, set.window_event)
                        {
                            self.pending_outcomes.push(RequestOutcome::SlotSet(set));
                            changed = true;
                        }
                    }
                    PacketType::InventorySync => {
                        match protocol::safe_deserialize::<protocol::InventorySyncPacket>(payload) {
                            Ok(sync) if sync.window_event != 0 => {
                                self.pending_outcomes.push(RequestOutcome::Sync(sync));
                                if self.inventory_mode == crate::action_identity::InventoryMode::Strict
                                    && self.set_auto_refill_journaled_after(None)
                                {
                                    self.refill_refused = true;
                                }
                                changed = true;
                            }
                            Ok(_) => {}
                            // OC (v88, A6) — a whole-window replacement this
                            // client can't read (an owed list past the
                            // carried bounds, say) can be neither applied
                            // nor skipped: an honest server of this version
                            // never sends one. End the session with a reason.
                            Err(e) => {
                                log::error!("Undecodable inventory sync: {e}; leaving");
                                self.state = ConnectionState::Failed(HOST_BAD_WORLD_DATA.to_string());
                                changed = true;
                            }
                        }
                    }
                    PacketType::QuestResult => {
                        match self.receive_quest_result(payload) {
                            Ok(received) => changed |= received,
                            Err(reason) => { self.pack_carrier_failed(reason); changed = true; }
                        }
                    }
                    PacketType::QuestView => {
                        match protocol::safe_deserialize::<crate::quest_wire::QuestViewPush>(payload).map_err(|error| error.to_string()).and_then(|packet| self.receive_quest_view(packet)) {
                            Ok(()) => changed = true,
                            Err(reason) => { self.pack_carrier_failed(reason); changed = true; }
                        }
                    }
                    PacketType::PackResult => {
                        match self.receive_pack_result(payload) {
                            Ok(received) => changed |= received,
                            Err(reason) => { self.pack_carrier_failed(reason); changed = true; }
                        }
                    }
                    PacketType::PackView => {
                        if payload.len() > crate::action_journal::MAX_PAGE_BYTES {
                            self.pack_carrier_failed("Pack view exceeds its byte bound".into());
                        } else {
                            match protocol::safe_deserialize::<crate::pack_wire::PackViewPush>(payload) {
                                Ok(view) if view.window_event != 0 => {
                                    if let Err(reason) = self.receive_pack_view(view) { self.pack_carrier_failed(reason); }
                                },
                                _ => self.pack_carrier_failed("Pack view has no valid numbered carrier".into()),
                            }
                        }
                        changed = true;
                    }
                    PacketType::ActionReceipt => {
                        if self.queued_action_receipts == crate::action_journal::MAX_ACTIONS {
                            self.state = ConnectionState::Failed("Action receipts exceed their pending limit".into());
                        } else if let Ok(receipt) = protocol::safe_deserialize::<crate::action_wire::ActionReceipt>(payload) {
                            self.queued_action_receipts += 1;
                            self.chunk_queue.push((self.pending_block_changes.len(), crate::chunk_intake::StreamItem::ActionReceipt(receipt)));
                        } else {
                            self.state = ConnectionState::Failed("Invalid action receipt".into());
                        }
                        changed = true;
                    }
                    PacketType::Recovery => {
                        match protocol::safe_deserialize::<crate::action_wire::RecoveryPacket>(payload) {
                            Ok(packet) => {
                                if let Err(reason) = self.receive_recovery(packet) { self.state = ConnectionState::Failed(reason); }
                            }
                            Err(_) => self.state = ConnectionState::Failed("Invalid recovery carrier".into()),
                        }
                        changed = true;
                    }
                    PacketType::KillEvent => {
                        if let Ok(kill) =
                            protocol::safe_deserialize::<protocol::KillEventPacket>(payload)
                            && self.pending_kills.len() < 256
                        {
                            self.pending_kills.push(kill);
                            changed = true;
                        }
                    }
                    PacketType::InventoryGrant => {
                        // Death-drops phase 2b — the server picked up a stack
                        // for this player. Queue for the game loop to decode
                        // into the local inventory.
                        if let Ok(grant) = protocol::safe_deserialize::<
                            protocol::InventoryGrantPacket,
                        >(payload)
                        {
                            // Bounded: a hostile server can't grow this
                            // without limit between frames (a numbered
                            // grant is never dropped, B-L1: the transport's
                            // byte bound still holds for those).
                            if has_room(self.pending_grants.len(), MAX_UNNUMBERED_PER_POLL, grant.window_event) {
                                self.pending_grants.push(grant);
                                changed = true;
                            }
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::ChatDeliver => {
                        // World chat (Phase 2) — one line, already permitted
                        // for us by the server's tier-rule evaluation.
                        // Bounded like `pending_grants`. Native-only — the web
                        // build carries no chat surface at all (see
                        // `pending_chat`'s doc comment); on wasm this falls
                        // through to the wildcard arm below.
                        if let Ok(deliver) = protocol::safe_deserialize::<
                            protocol::ChatDeliverPacket,
                        >(payload)
                            && self.pending_chat.len() < 256
                        {
                            self.pending_chat.push(deliver);
                            changed = true;
                        }
                    }
                    PacketType::PersonalSync => {
                        match self.receive_personal_normal(payload, packet.capacity()) {
                            Ok((admitted, duplicate)) => {
                                changed |= admitted;
                                if let Some(batch) = duplicate {
                                    for bytes in batch.wires() { self.send_raw(bytes); }
                                }
                            }
                            Err(error) => { self.state = ConnectionState::Failed(error); changed = true; }
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::Handover => {
                        match self.receive_park_fence(payload, packet.capacity()) {
                            Ok(true) => { changed = true; break; }
                            Ok(false) => {}
                            Err(why) => {
                                self.refuse_park_drain(why, packet);
                                changed = true;
                                break;
                            }
                        }
                        if self.handover_inbox.len() < HANDOVER_INBOX_FRAMES
                            && self.handover_inbox_bytes + payload.len() <= HANDOVER_INBOX_BYTES
                        {
                            self.handover_inbox_bytes += payload.len();
                            self.handover_inbox.push_back(payload.to_vec());
                            changed = true;
                        } else {
                            log::warn!("Dropped a handover message: too many waiting");
                        }
                    }
                    PacketType::ResourcePackSuggest => {
                        // Server suggests a resource pack (Spec 03 §11.6). Store it
                        // for the game loop to prompt the player + (on accept) load.
                        if let Ok(suggest) = protocol::safe_deserialize::<
                            protocol::ResourcePackSuggestPacket,
                        >(payload)
                        {
                            log::info!(
                                "server suggests resource pack '{}' ({}, required={})",
                                suggest.name,
                                suggest.url,
                                suggest.required
                            );
                            if !self.pack_suggested {
                                self.pack_suggested = true;
                                self.pending_resource_pack = Some(suggest);
                                changed = true;
                            }
                        }
                    }
                    // A Keep's return pass: believed only from the host this link proved
                    // (`keeps::PassInbox::offer`). The web build never joins a Keep, so a
                    // pass there falls through to the unknown arm below.
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::KeepPass => {
                        let proven = self.transport.proven_host().map(|host| host.key);
                        self.keep_passes.offer(proven, payload);
                    }
                    // Living world Tier 2 S10: the people terms of the regions pushed
                    // to this client. A packet that does not decode, or is longer
                    // than an honest server sends, is dropped; bloom reads 0 for
                    // what it was not told, as before.
                    PacketType::RegionPeople => {
                        if let Ok(packet) = protocol::safe_deserialize::<crate::region_people::RegionPeoplePacket>(payload) {
                            self.region_people.apply(&packet);
                        }
                    }
                    // Tier 3 S1 (§11.3): the Places in this client's interest. A packet that
                    // does not decode is dropped; the map rule orders, holds and ignores.
                    PacketType::PlaceState => {
                        if let Ok(packet) = protocol::safe_deserialize::<crate::places_wire::PlaceStatePacket>(payload) {
                            self.remote_places.receive(crate::places_wire::to_delivery(packet));
                        }
                    }
                    // Tier 3 S12a (D5): the lines in this client's pushed columns, a lamp and a
                    // `has_line` bit per arch. A packet that does not decode is dropped.
                    PacketType::GateState => {
                        if let Ok(packet) = protocol::safe_deserialize::<crate::gates_wire::GateStatePacket>(payload) {
                            self.remote_gates.receive(packet);
                        }
                    }
                    // Tier 3 S12a (D11), S12d: a ride through a working arch after a full run-up. Held for the
                    // game loop's frame boundary.
                    // Native only (J4): a web build reads no gate message.
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::GateEntered => {
                        if let Ok(packet) = protocol::safe_deserialize::<crate::gates_wire::GateEnteredPacket>(payload) {
                            self.gate_entered = Some((packet, self.last_state_tick));
                        }
                    }
                    // Tier 3 S1 (§11.3): the answer to this client's Hearth window request. Only a
                    // reply to the open view's own incarnation counts; any other is ignored.
                    // Tier 3 S9-9: the answer to this client's Great Works window request. Only a reply under the
                    // open window's own `opening` counts (an old one after a close and reopen is dropped), and a body
                    // past 8 KiB or one it cannot show is refused.
                    // Native only (as packet 84): the web build joins nobody and reads no Work view.
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::WorkView => {
                        #[cfg(test)]
                        {
                            self.work_replies_seen += 1;
                        }
                        if let Ok(reply) = protocol::safe_deserialize::<crate::works_wire::WorkReply>(payload)
                            && self.work.receive(reply, self.tick) != crate::works_wire::Received::Ignored
                        {
                            changed = true;
                        }
                    }
                    PacketType::HearthView => {
                        #[cfg(test)]
                        {
                            self.hearth_replies_seen += 1;
                        }
                        if let Ok(reply) = protocol::safe_deserialize::<crate::hearth_wire::HearthReply>(payload)
                            && {
                                // The Place the map holds for the Hearth's column now: what the body
                                // says is cached under its incarnation (`hearth_known`).
                                let place = self
                                    .remote_places
                                    .live_at_column(reply.hearth[0].div_euclid(16), reply.hearth[2].div_euclid(16))
                                    .map(|(key, incarnation, _)| (key, incarnation, self.remote_places.seq_of(key).unwrap_or(0)));
                                self.hearth.receive(reply, self.tick, place) != crate::hearth_wire::Received::Ignored
                            }
                        {
                            changed = true;
                        }
                    }
                    // Tier 3 S6b-1 (B5): a reply to this connection's Plan read; each chunk taken whole and in
                    // order is acked at once (the host's credit window). Native only.
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::PlanBody => {
                        if let Ok(reply) = protocol::safe_deserialize::<crate::plan_body_wire::PlanBodyReply>(payload) {
                            if let Some(ack) = self.plan_read.receive(reply, self.tick) {
                                self.transport.send_to_server(&protocol::serialize_packet(PacketType::PlanBody, &ack));
                            }
                            changed = true;
                        }
                    }
                    // Tier 3 S6b-2: a reply to this connection's upload (an ack gives credit back; an answer is
                    // kept for the panel). `Ready`'s rows decode through the bounded visitor. Native only.
                    #[cfg(not(target_arch = "wasm32"))]
                    PacketType::PlanUpload => {
                        if let Ok(down) = protocol::safe_deserialize::<crate::plan_upload_wire::PlanUploadDown>(payload) {
                            self.plan_upload.receive(down);
                            changed = true;
                        }
                    }
                    _ => {
                        // Unknown or unexpected packet type
                    }
                }
                if let Err(reason) = self.check_pack_poll_buffer() {
                    self.pack_carrier_failed(reason);
                    changed = true;
                    break;
                }
            } else {
                #[cfg(not(target_arch = "wasm32"))]
                if self.handover_drain.is_some() {
                    self.refuse_park_drain("The host sent an invalid packet during handover.", packet);
                    changed = true;
                    break;
                }
            }
        }

        // Drive an in-flight signature (authenticated join). When it resolves,
        // attach the signed event to the base request and send it; on error or a
        // dropped signer, fail cleanly rather than hang.
        if matches!(self.join, JoinFlow::Signing { .. }) {
            match std::mem::replace(&mut self.join, JoinFlow::Sent) {
                JoinFlow::Signing { base, rx } => match rx.try_recv() {
                    Ok(Ok(signed)) => {
                        let mut req = base;
                        req.auth_event = Some(signed.auth_event);
                        req.handle_credential = signed.credential;
                        let pkt = protocol::serialize_packet(PacketType::JoinRequest, &req);
                        let transport = &self.transport;
                        let mut send = || transport.send_to_server(&pkt);
                        let sent = match signed.send_check {
                            Some(check) => check(&mut send),
                            None => {
                                send();
                                Ok(())
                            }
                        };
                        match sent {
                            Err(e) => {
                                log::warn!("Join not sent: {e}");
                                self.state = ConnectionState::Failed(e);
                            }
                            Ok(()) => {
                                // Native only: the wasm build has no sign-in (and no credential reader).
                                #[cfg(not(target_arch = "wasm32"))]
                                {
                                    self.own_handle = req
                                        .handle_credential
                                        .clone()
                                        .and_then(|c| crate::signet::SignetCredential::try_from(c).ok())
                                        .and_then(|c| crate::signet::extract_display_name(&c).map(str::to_string))
                                        .map(|n| crate::display_text::sanitise(&n, 32, 32))
                                        .filter(|n| !n.is_empty());
                                }
                            }
                        }
                        changed = true;
                    }
                    Ok(Err(e)) => {
                        log::warn!("Join signing failed: {e}");
                        self.state = ConnectionState::Failed(e);
                        changed = true;
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.state = ConnectionState::Failed(
                            "signer stopped before producing a signature".to_string(),
                        );
                        changed = true;
                    }
                    Err(TryRecvError::Empty) => {
                        // Still signing — put the state back and keep waiting.
                        self.join = JoinFlow::Signing { base, rx };
                    }
                },
                other => self.join = other,
            }
        }

        if transport_closed
            && let Some(reason) = transport_closed_reason(
                &self.state,
                self.awaiting_signer(),
                self.transport.host_closed_link(),
                self.transport.close_text(),
            )
        {
            log::warn!("Server link closed: {reason}");
            self.state = ConnectionState::Failed(reason);
            changed = true;
        }

        // Tier 3 S1 (§11.3): an open Hearth view not heard of for a while is asked for again.
        if let Some(req) = self.hearth.refresh_due(self.tick) {
            self.send_hearth_request(&req);
        }
        // Tier 3 S9-9: and an open Great Works view.
        if let Some(req) = self.work.refresh_due(self.tick) {
            self.send_work_request(&req);
        }

        changed
    }

    /// The sequence number the next [`Self::send_input`] stamps.
    pub fn next_input_seq(&self) -> u64 {
        self.tick
    }

    /// Send player input to the server. Call each tick (20 TPS).
    ///
    /// Returns the sequence number the input went out with (its `tick` is
    /// overwritten with this connection's own counter, whatever the caller
    /// put there) — the number the server will acknowledge it by. `None`
    /// when nothing was sent (not connected).
    pub fn send_input(&mut self, input: &protocol::InputPacket) -> Option<u64> {
        if !self.personal_ready() { return None; }
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return None;
        }

        let mut input = input.clone();
        let seq = self.tick;
        input.tick = seq;
        self.tick += 1;

        // MP-A3 — an unanswered Respawn is asked again (see the field).
        if let Some(sent) = self.respawn_resend_from
            && self.tick.saturating_sub(sent) >= RESPAWN_RESEND_TICKS
        {
            self.send_respawn();
        }

        // C3a-fix-1 — the window events applied when these edits were made.
        input.events_applied = self.events_applied;
        // C1/FU1 — this tick's edits, each paired with the `mined` tag of the
        // break that made it, behind the edits trimmed from earlier packets
        // (the host validates them in the order they were made). C3a-fix-1
        // (C-M1) — and with the hand it was made with, which travels with it
        // into a later packet if it is trimmed or held back.
        let fresh_edits = std::mem::take(&mut input.block_changes);
        let mut hands = std::mem::take(&mut input.edit_hands);
        hands.resize(fresh_edits.len(), (u8::MAX, input.held_kind, input.held_id, crate::hands::Hand::Main));
        // Tier 3 S3 (C5, T §11.3) — and with its free claim, captured when the game loop predicted the edit
        // (`PendingEdits::push_claimed`); an edit the loop noted none for was never predicted free.
        let mut frees = std::mem::take(&mut input.edit_free);
        frees.truncate(fresh_edits.len());
        frees.resize(fresh_edits.len(), false);
        // C3b-fix-d (A-L3) — and with its own order stamp (one taken now for
        // an edit the game loop noted none for).
        let mut stamps = std::mem::take(&mut self.next_edit_stamps);
        stamps.truncate(fresh_edits.len());
        stamps.resize_with(fresh_edits.len(), crate::window_ops::order_stamp);
        // C3c-1 — and with its use tag, paired at the source (the game loop
        // keeps it beside its edit from the moment the use is made).
        let mut uses = std::mem::take(&mut self.next_edit_uses);
        uses.truncate(fresh_edits.len());
        uses.resize(fresh_edits.len(), None);
        input.use_tags.clear();
        let fresh = pair_tags_with_edits(
            fresh_edits
                .into_iter()
                .zip(hands)
                .zip(stamps)
                .zip(uses)
                .zip(frees)
                .map(|((((bc, hand), stamp), use_tag), free)| (bc, hand, stamp, use_tag, free))
                .collect(),
            std::mem::take(&mut input.mined),
        );
        let mut edits = std::mem::take(&mut self.input_carry_over);
        edits.extend(fresh);
        // C1 (review LOW-3) / FU1 (C1 verify N4) — the edits from the first
        // that can't go with its tag in this packet wait for the next one.
        // C3c-1 — and so do those made after the first op or request still
        // waiting: they go after it.
        let order_cut = [self.order_cut.take(), self.queued_requests.first().map(|(stamp, _)| *stamp)]
            .into_iter()
            .flatten()
            .min();
        let cut = tag_cut(&edits).min(order_cut_at(&edits, order_cut));
        let mut held_back = edits.split_off(cut);
        let (packet, mut trimmed) = serialize_input_within_cap(&mut input, edits);
        trimmed.append(&mut held_back);
        if trimmed.len() > INPUT_CARRY_OVER_MAX_CHANGES {
            let drop = trimmed.len() - INPUT_CARRY_OVER_MAX_CHANGES;
            log::warn!(
                "input edits are backing up: dropping the {drop} oldest of {} waiting to be sent",
                trimmed.len()
            );
            trimmed.drain(..drop);
        }
        // C3b-fix-b (B-L2) / C3b-fix-d (A-L3) — what waits keeps each edit's
        // own stamp: the first of them is the cut.
        self.input_carry_over = trimmed;
        self.transport.send_to_server(&packet);
        Some(seq)
    }

    /// C3b-fix-d (A-L3) — the order stamps of the edits of the input about
    /// to be sent, one each, in order (`PendingEdits::take`), noted just
    /// before [`Self::send_input`]: an edit the packet can't carry keeps its
    /// own stamp while it waits.
    pub fn note_edit_stamps(&mut self, stamps: Vec<u64>) {
        self.next_edit_stamps = stamps;
    }

    /// C3c-1 — the use tags of the edits of the input about to be sent, one
    /// each, in order (`PendingEdits::take`), noted just before
    /// [`Self::send_input`].
    pub fn note_edit_uses(&mut self, uses: Vec<Option<protocol::UseTag>>) {
        self.next_edit_uses = uses;
    }

    /// C3c-1 — the order stamp of the first window op still waiting to be
    /// sent (`window_ops::OpLog::first_stamp`), noted just before
    /// [`Self::send_input`]: the edits made after it wait for a later input.
    pub fn note_order_cut(&mut self, stamp: Option<u64>) {
        self.order_cut = stamp;
    }

    /// C3b-fix-b (B-L2) — the order stamp of the first edit waiting in the
    /// carry-over, if any: an op or request logged after it goes after the
    /// input that carries it. C3b-fix-d (A-L3) — that edit's own stamp, so
    /// what was made before it (after an edit that already went) goes now.
    pub fn first_carried_stamp(&self) -> Option<u64> {
        self.input_carry_over.first().map(|(_, _, _, stamp, _)| *stamp)
    }

    /// C3b-fix-b (B-M1) — hold `request`, made at order stamp `stamp` while
    /// edits are unsent: it goes right after the input that carries them
    /// ([`Self::take_queued_requests`]), so the server reads it after them.
    /// Dropped before the join completes, as a send would be.
    pub fn queue_request(&mut self, stamp: u64, request: Request) {
        if !self.personal_ready() { return; }
        if matches!(self.state, ConnectionState::Connected { .. }) {
            self.queued_requests.push((stamp, request));
        }
    }

    /// C3b-fix-b (B-M1) — are requests waiting for an input?
    pub fn has_queued_requests(&self) -> bool {
        !self.queued_requests.is_empty()
    }

    /// C3b-fix-b (B-M1) — the queued requests with their stamps, oldest
    /// first, once the edits they waited behind are all sent. C3b-fix-d
    /// (A-L3) — those made before the first edit still waiting in the
    /// carry-over ([`Self::first_carried_stamp`]) are due now; the rest wait
    /// for the input that carries it.
    pub fn take_queued_requests(&mut self) -> Vec<(u64, Request)> {
        let due = match self.first_carried_stamp() {
            Some(cut) => self.queued_requests.iter().take_while(|(stamp, _)| *stamp < cut).count(),
            None => self.queued_requests.len(),
        };
        self.queued_requests.drain(..due).collect()
    }

    /// C3b-fix-d (A-L1) — every queued request, oldest first, whatever still
    /// waits in the carry-over: the link is gone and nothing will send them
    /// (the caller releases their claims).
    pub fn discard_queued_requests(&mut self) -> Vec<(u64, Request)> {
        std::mem::take(&mut self.queued_requests)
    }

    /// C3b-fix-b (B-M1) — send `request` now, stamped with the window events
    /// applied (as each `send_*` does).
    pub fn send_request(&mut self, request: Request) {
        if !self.personal_ready() { return; }
        match request {
            Request::Attack(pkt) => self.send_entity_attack(&pkt),
            Request::Interact(pkt) => self.send_entity_interact(&pkt),
            Request::Item(pkt) => self.send_item_action(&pkt),
            Request::Device(pos) => self.send_device_interact(pos),
            Request::Action(action) => {
                if let Err(error) = self.send_reserved_action(action) {
                    log::warn!("Reserved action {} could not be sent: {error}", action.seq);
                }
            }
        }
    }

    /// Ask the server to apply a right-click to the power device in `pos`
    /// (Wind/Copper/Electricity Task 2b). No-op before the join completes —
    /// mirrors `send_input`'s guard.
    ///
    /// A joined client asserts the CELL and nothing else: the host looks up the
    /// device there, decides what a right-click means for it, and broadcasts the
    /// result on the ordinary block-change path. Unlike a block change, nothing
    /// is applied locally first — the host's world is the one the power sim runs
    /// in, so its broadcast is the only truth about what the switch did.
    pub fn send_device_interact(&mut self, pos: (i32, i32, i32)) {
        if !self.personal_ready() { return; }
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        let packet = protocol::serialize_packet(
            PacketType::DeviceInteract,
            &protocol::DeviceInteractPacket { pos },
        );
        self.transport.send_to_server(&packet);
    }

    /// MP-D2b — ask the server to land a swing on one of its entities. No-op
    /// before the join completes — mirrors `send_input`'s guard.
    pub fn send_entity_attack(&mut self, pkt: &protocol::EntityAttackPacket) {
        if !self.personal_ready() { return; }
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        let pkt = protocol::EntityAttackPacket { events_applied: self.events_applied, ..pkt.clone() };
        self.transport
            .send_to_server(&protocol::serialize_packet(PacketType::EntityAttack, &pkt));
    }

    /// MP-D2b — ask the server for a one-shot interaction with one of its
    /// mobs. No-op before the join completes.
    pub fn send_entity_interact(&mut self, pkt: &protocol::EntityInteractPacket) {
        if !self.personal_ready() { return; }
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        let pkt = protocol::EntityInteractPacket { events_applied: self.events_applied, ..pkt.clone() };
        self.transport
            .send_to_server(&protocol::serialize_packet(PacketType::EntityInteract, &pkt));
    }

    /// C2a — ask the server for an item action (eat, sleep). No-op before
    /// the join completes. Not native-only: a web joiner eats and sleeps on
    /// the server too.
    pub fn send_item_action(&mut self, pkt: &protocol::ItemActionPacket) {
        if !self.personal_ready() { return; }
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        let pkt = protocol::ItemActionPacket { events_applied: self.events_applied, ..pkt.clone() };
        self.transport
            .send_to_server(&protocol::serialize_packet(PacketType::ItemAction, &pkt));
    }

    /// C3a-2a — send one window op (`WindowOp`): `op` as the client applied
    /// it, `digest` its window's digest after it, numbered 1, 2, 3… per
    /// connection. No-op before the join completes (and the number doesn't
    /// move). Never answered. Not native-only: a web joiner's window is
    /// mirrored too.
    ///
    /// Also dropped before [`Self::personal_ready`]: the join `Replace`
    /// overwrites the window's contents anyway. Its settings (locks,
    /// auto-refill) a Mirror client keeps across that `Replace`, so they are
    /// sent again once it is ready ([`Self::take_initial_settings_reconcile`]).
    ///
    /// C3b-1 — with a container op, the slots it changed on our side and
    /// our values before it of the player slots it acts on (both empty for
    /// any other op); C3b-fix-a — and our own verdict on it (`client_ok`).
    pub fn send_window_op(&mut self, logged: crate::window_ops::LoggedOp) {
        if !self.personal_ready() { return; }
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        self.window_op_seq = self.window_op_seq.wrapping_add(1);
        let pkt = logged.packet(self.window_op_seq, self.events_applied);
        self.transport.send_to_server(&protocol::serialize_packet(PacketType::WindowOp, &pkt));
    }

    /// C3a-fix-1 — this client applied the server's window event `event`
    /// (0 = none): the count every later packet reports goes up to it.
    pub(crate) fn applied_window_event(&self) -> u32 { self.events_applied }
    pub(crate) fn applied_actor_respawns(&self) -> u32 { self.actor_respawns }
    /// Only a greater authoritative counter changes the applied physical life.
    pub(crate) fn apply_actor_respawn(&mut self, respawns: u32) -> bool {
        if respawns <= self.actor_respawns { return false; }
        self.actor_respawns = respawns;
        self.quest_view = None; self.quest_note = None; true
    }
    pub(crate) fn personal_ready(&self) -> bool {
        self.personal_inbox.as_ref().is_none_or(|inbox| self.personal_initial_window_applied && inbox.initialised())
    }
    /// A high event number does not prove the imported initial window landed.
    /// Polling and owned-byte checks stay live while that exact Sync is absent.
    pub(crate) fn initial_personal_window_waits(&self) -> bool {
        self.personal_inbox.is_some() && !self.personal_initial_window_applied
    }
    /// Called only after inventory_sync::apply successfully installs Sync1;
    /// `locks` is the lock mask that Sync carried.
    pub(crate) fn note_initial_personal_window_applied(&mut self, event: u32, locks: u64) {
        if event == 1 && self.personal_inbox.is_some() {
            self.personal_initial_window_applied = true;
            self.initial_window_locks = Some(locks);
        }
    }
    /// A Mirror session whose personal state just became ready: the lock mask
    /// the server's copy holds (its initial Sync's), once. A Mirror client
    /// keeps its own locks and auto-refill across that `Replace`, and its
    /// window ops made before now were never sent, so the caller logs fresh
    /// ops that bring the server's copy to this window's settings, its locks
    /// and auto-refill (`CraftingUi::settle_initial_settings`). `None`
    /// otherwise (a Strict session installs the Sync's mask, and logs no op).
    pub(crate) fn take_initial_settings_reconcile(&mut self) -> Option<u64> {
        if self.inventory_mode != crate::action_identity::InventoryMode::Mirror || !self.personal_ready() {
            return None;
        }
        self.initial_window_locks.take()
    }
    pub(crate) fn has_personal_state(&self) -> bool {
        self.personal_inbox.is_some()
    }
    pub fn note_window_event(&mut self, event: u32) {
        self.events_applied = self.events_applied.max(event);
        self.retire_applied_receipts();
    }

    /// C3a-fix-1 — are edits waiting for a later input (trimmed off a full
    /// packet, or held back behind a tag)? The game loop applies no window
    /// event while they do: they were made at the count they will go out
    /// with.
    pub fn has_carry_over(&self) -> bool {
        !self.input_carry_over.is_empty()
    }

    /// Send a chat line to the server (world chat, Phase 2). No-op before
    /// the join completes — mirrors `send_input`'s guard. Native-only — the
    /// web build carries no chat surface at all (see `pending_chat`'s doc
    /// comment); `game_loop::send_chat_line`'s wasm arm never calls this.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn send_chat(&mut self, text: &str) {
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        let packet = protocol::serialize_packet(
            PacketType::ChatSay,
            &protocol::ChatSayPacket { text: text.to_string() },
        );
        self.transport.send_to_server(&packet);
    }

    /// MP-A3 — tell the server we chose Respawn on the death screen. It
    /// respawns us only if it holds us dead, and answers with
    /// `PlayerEventType::Respawned`. No-op before the join completes —
    /// mirrors `send_input`'s guard.
    pub fn send_respawn(&mut self) {
        if !matches!(self.state, ConnectionState::Connected { .. }) {
            return;
        }
        let packet = protocol::serialize_packet(PacketType::Respawn, &());
        self.transport.send_to_server(&packet);
        // Asked again every `RESPAWN_RESEND_TICKS` until the server answers
        // `Respawned` (or this client disconnects / is dropped on leaving the
        // world — the state lives and dies with the client).
        self.respawn_resend_from = Some(self.tick);
    }

    /// MP-A3 — stop re-sending `Respawn`: we died again before the server
    /// answered, so a late request would respawn the body out from under the
    /// new death screen. The next death screen's own Respawn starts it afresh.
    pub fn cancel_respawn_resend(&mut self) {
        self.respawn_resend_from = None;
    }

    /// World handover control frames the host sent since the last call.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_handover_frames(&mut self) -> Vec<Vec<u8>> {
        self.handover_inbox_bytes = 0;
        self.handover_inbox.drain(..).collect()
    }

    /// Send one packet as-is, including personal acknowledgement control.
    pub fn send_raw(&self, packet: &[u8]) {
        if !self.parked {
            self.transport.send_to_server(packet);
        }
    }

    /// Consent cannot park unsent edits/requests or unretired authority. Keep
    /// normal polling/flushing alive until this bounded frontier settles.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn handover_authority_settled(&self) -> bool {
        self.personal_ready() && !self.has_carry_over() && !self.has_queued_requests()
            && self.action_journal.as_ref().is_none_or(|journal| journal.actions().next().is_none())
            && self.queued_action_receipts == 0
    }

    /// World handover lends this client's connection to the control session.
    /// Leaving the joined world cannot close that link while it is parked.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn park_transport(&mut self) -> Box<dyn ClientTransport> {
        self.parked = true;
        std::mem::replace(&mut self.transport, Box::new(crate::transport::ClosedClientTransport))
    }

    /// A cancelled handover gives the connection back, with the gameplay
    /// that arrived meanwhile; play continues from it in order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn restore_transport(
        &mut self,
        transport: Box<dyn ClientTransport>,
        replay: std::collections::VecDeque<Vec<u8>>,
    ) {
        self.transport = transport;
        self.replay = replay;
        self.parked = false;
        self.personal_park = None;
    }

    /// Is the connection lent to a handover session?
    pub fn is_parked(&self) -> bool {
        self.parked
    }

    /// Send a graceful disconnect to the server.
    pub fn disconnect(&mut self) {
        let packet = protocol::serialize_packet(PacketType::Disconnect, &());
        self.transport.send_to_server(&packet);
        self.respawn_resend_from = None;
        self.state = ConnectionState::Disconnected;
        log::info!("Disconnected from server");
    }

    /// The people terms this server has told this client (living world Tier 2 S10).
    pub fn region_people(&self) -> &crate::region_people::RemotePeople {
        &self.region_people
    }

    /// Tier 3 S12a (D5): the lamp and `has_line` per arch, as the authority told this client (its Signal
    /// Lamps draw it, `gate_lamp::joined`).
    pub fn remote_gates(&self) -> &crate::gates_wire::RemoteGates {
        &self.remote_gates
    }

    /// Tier 3 S12a (D11): the far server's last word that this client rode into a working arch (packet 84,
    /// with the lamp and tag judged at the ride), taken once. `GameState::take_gate_trigger` reads it as `gates::GateTrigger::Far`.
    ///
    /// 2026-12 security review: only a ride this client saw is handed on: seat 0 on a cart near that arch's
    /// buffer just now, at an arch packet 83 told with the same tag ([`crate::gate_travel::FarRideWatch`]).
    /// Any other is dropped; a later real ride on the same connection is still handed on (fix round 2,
    /// R1-L3). A ride on leaves only on the player's press (`gate_travel::FarRideAsk`).
    #[cfg(not(target_arch = "wasm32"))]
    ///
    /// The final security review, L5: "just now" is counted in the host's ticks (the tick of the update that
    /// showed the seat on its cart against the tick of the last update read before packet 84), so a frame hitch
    /// or a slow link does not drop an honest ride.
    pub fn take_gate_entered(&mut self) -> Option<crate::gates_wire::GateEnteredPacket> {
        let (packet, tick) = self.gate_entered.take()?;
        let told = self.remote_gates.tag_at(packet.keystone());
        if self.far_ride_watch.believe(packet.keystone(), packet.dest_tag, told, tick) {
            Some(packet)
        } else {
            log::warn!("gate: the host told of a ride at {:?} this client did not make; ignored", packet.keystone());
            None
        }
    }

    /// Seat 0 rides a cart the authority put at `at` in the state update of host tick `tick` (the game loop
    /// reads it off the mirror each state update): what [`RemoteClient::take_gate_entered`] needs to believe a
    /// ride.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn saw_own_cart(&mut self, at: glam::Vec3, tick: u64) {
        self.far_ride_watch.saw_cart(at, tick);
    }

    /// Tests (S12f): packet 84 as received and not yet taken, so a harness can read what the ride told. Also the
    /// scripted rider's event log (feature `scripted-rider`, never in a player build).
    #[cfg(all(any(test, feature = "scripted-rider"), not(target_arch = "wasm32")))]
    pub(crate) fn gate_entered_for_test(&self) -> Option<&crate::gates_wire::GateEnteredPacket> {
        self.gate_entered.as_ref().map(|(packet, _)| packet)
    }

    /// The Places this server has told this client of (Tier 3 S1, §11.3).
    pub fn remote_places(&self) -> &crate::places_client::RemotePlaces<crate::places_wire::PlaceView> {
        &self.remote_places
    }

    /// The handle this client's own signed join carried, sanitised (Tier 3 S2 B5b, §7.4).
    pub fn own_handle(&self) -> Option<&str> {
        self.own_handle.as_deref()
    }

    /// Look at the Places this connection has been told of for the player's own sign (Tier 3 S2
    /// B5b, §7.4): the keys, with the Hearth's height, of Places this client already knew where it
    /// was no member and now is. Nothing before the first snapshot, and never on a first look.
    pub fn standing_sign_looks(&mut self) -> Vec<(crate::places::state::PlaceKey, i16)> {
        let rows = crate::standing_show::joined_rows(&self.remote_places);
        if self.remote_places.is_waiting() {
            return Vec::new();
        }
        let fired = self.standing_sign.observe(rows);
        fired.into_iter().map(|k| (k, self.remote_places.view(k).map_or(i16::MIN, |(_, v)| v.hearth_y))).collect()
    }

    /// Ask the server for the Hearth window of the Hearth at `cell` (Tier 3 S1, §11.3): a new
    /// view incarnation from this connection's counter, which replaces any view that was open.
    /// The window shows once the server answers with a body; a `None` answer closes it.
    pub fn open_hearth(&mut self, cell: [i32; 3]) {
        let req = self.hearth.open(cell, self.tick);
        self.send_hearth_request(&req);
    }

    /// Tier 3 S9-9 — ask for the Great Works view of `target` (a fresh opening; the old view, if any, is replaced).
    /// `incarnation`: the Place incarnation the map holds for the target's column (0 unknown).
    pub fn open_work(&mut self, target: crate::works_wire::WorkTarget) {
        let c = target.cell();
        let incarnation = self.remote_places.live_at_column(c[0].div_euclid(16), c[2].div_euclid(16)).map_or(0, |(_, inc, _)| inc);
        let req = self.work.open(target, incarnation, self.tick);
        self.send_work_request(&req);
    }

    /// Tier 3 S9-9 — the Great Works window closed: tell the server, once, if a view was open.
    pub fn close_work(&mut self) {
        if let Some(req) = self.work.close() {
            self.send_work_request(&req);
        }
    }

    fn send_work_request(&mut self, req: &crate::works_wire::WorkRequest) {
        if matches!(self.state, ConnectionState::Connected { .. }) {
            self.transport.send_to_server(&protocol::serialize_packet(PacketType::WorkView, req));
        }
    }

    /// Tier 3 S9-9 — what the Great Works window is open on (shown, or waiting for the first answer).
    pub fn work_target(&self) -> Option<crate::works_wire::WorkTarget> {
        self.work.target()
    }

    /// Tier 3 S9-9 — the body the Great Works window shows, once the server has sent it.
    pub fn work_body(&self) -> Option<&crate::works_wire::WorkBody> {
        self.work.body()
    }

    /// Tier 3 S9-9 — the open window's `(opening, offer)`, which an op that names an offer carries.
    pub fn work_opening_offer(&self) -> Option<(u32, u32)> {
        self.work.opening_offer()
    }

    /// Test-only: how many Work replies this client has taken in.
    #[cfg(test)]
    pub(crate) fn work_replies_seen(&self) -> u32 {
        self.work_replies_seen
    }

    /// Test-only: send a raw Work request, as a modified or lagging client could.
    #[cfg(test)]
    pub(crate) fn send_work_request_for_test(&mut self, req: &crate::works_wire::WorkRequest) {
        self.transport.send_to_server(&protocol::serialize_packet(PacketType::WorkView, req));
    }

    /// The window closed: tell the server, once, if a view was open.
    pub fn close_hearth(&mut self) {
        if let Some(req) = self.hearth.close() {
            self.send_hearth_request(&req);
        }
    }

    fn send_hearth_request(&mut self, req: &crate::hearth_wire::HearthRequest) {
        if matches!(self.state, ConnectionState::Connected { .. }) {
            self.transport.send_to_server(&protocol::serialize_packet(PacketType::HearthView, req));
        }
    }

    /// The Hearth the window is open at (shown, or waiting for the server's first answer).
    pub fn hearth_open_cell(&self) -> Option<[i32; 3]> {
        self.hearth.open_cell()
    }

    /// The body the Hearth window shows, once the server has sent it.
    pub fn hearth_body(&self) -> Option<&crate::hearth_wire::HearthViewBody> {
        self.hearth.body()
    }

    /// What this client knows of the place whose Hearth is at `cell` (the line a refused Hearth
    /// break shows is picked from it). The place is the live one the map holds for the cell's
    /// column, so a place that is gone answers nothing. What a Hearth view last said of it counts
    /// only under the same incarnation (a replaced place is another place) and only while no
    /// `PlaceState` newer than that view has arrived; otherwise the map's own view answers.
    pub fn hearth_known(&self, cell: [i32; 3]) -> Option<crate::hearth_wire::Known> {
        let (key, incarnation, v) = self.remote_places.live_at_column(cell[0].div_euclid(16), cell[2].div_euclid(16))?;
        let seq = self.remote_places.seq_of(key).unwrap_or(0);
        match self.hearth.cached(key) {
            Some(c) if c.incarnation == incarnation && c.seq >= seq => Some(c.known),
            _ => Some(crate::hearth_wire::Known { stage: v.stage, you_are_member: v.you_are_member }),
        }
    }

    /// Test-only: count this client as seated (what a `JoinAccept` does to its state, without
    /// the world the accept carries), so a frame test can watch what it sends.
    #[cfg(test)]
    pub(crate) fn seat_for_test(&mut self, player_index: u32) {
        self.state = ConnectionState::Connected { player_index, seed: 0 };
    }

    /// Test-only: send a raw Hearth request, as a modified or lagging client could.
    #[cfg(test)]
    pub(crate) fn send_hearth_request_for_test(&mut self, req: &crate::hearth_wire::HearthRequest) {
        self.transport.send_to_server(&protocol::serialize_packet(PacketType::HearthView, req));
    }

    /// Test-only: how many Hearth replies this client has taken in.
    #[cfg(test)]
    pub(crate) fn hearth_replies_seen(&self) -> u32 {
        self.hearth_replies_seen
    }

    /// Test-only: the open view's incarnation.
    #[cfg(test)]
    pub(crate) fn hearth_open_incarnation(&self) -> Option<u64> {
        self.hearth.open_incarnation()
    }

    /// Does this client's `JoinRequest` carry no `auth_event` (Tier 3 S1, §3.1)? Then the server
    /// has no verified key for it, and it may place a Hearth only inside a live Place it was told of.
    pub fn is_keyless(&self) -> bool {
        self.keyless
    }

    /// Test only: this client as a signed joiner (the harness joins as a guest, then signs the server's seat).
    #[cfg(test)]
    pub(crate) fn set_keyless_for_test(&mut self, keyless: bool) {
        self.keyless = keyless;
    }

    /// The same, to sweep regions the client no longer holds.
    pub fn region_people_mut(&mut self) -> &mut crate::region_people::RemotePeople {
        &mut self.region_people
    }

    /// The Keep's return passes received since the last call, for the game to save in
    /// My Keeps. Each names the host this link proved (anything else was dropped).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_keep_passes(&mut self) -> Vec<protocol::KeepPass> {
        self.keep_passes.take()
    }

    /// The host this client's link proved (its key and the name it gave), when the
    /// transport knows it: a join through Fray does, whether by code or by invite.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn proven_host(&self) -> Option<crate::transport::ProvenHost> {
        self.transport.proven_host()
    }

    /// Whether the client is connected and playing.
    pub fn is_connected(&self) -> bool {
        matches!(self.state, ConnectionState::Connected { .. })
    }

    /// Whether the client is still trying to connect. No caller yet — a
    /// "connecting…" spinner UI would use this.
    #[allow(dead_code)]
    pub fn is_connecting(&self) -> bool {
        matches!(self.state, ConnectionState::Connecting)
    }

    /// Is a signed join waiting on the player's signer (a phone approving the
    /// join) right now? The loading screen says so instead of sitting silent.
    pub fn awaiting_signer(&self) -> bool {
        matches!(self.join, JoinFlow::Signing { .. })
    }

    /// Get the assigned player index (if connected).
    pub fn player_index(&self) -> Option<u32> {
        match &self.state {
            ConnectionState::Connected { player_index, .. } => Some(*player_index),
            _ => None,
        }
    }

    /// Present remote players' verified identities (slot → handle + npub), for
    /// the inspect view. Empty in single-player / before anyone joins.
    pub fn roster(&self) -> &HashMap<u32, RemoteIdentity> {
        &self.roster
    }

    /// Guardian copy GC-2 — the server slots whose chat is copied to a grown-up now.
    pub fn copied(&self) -> &std::collections::HashSet<u32> {
        &self.copied
    }

    /// Get the error message (if failed). No caller yet — a "connection
    /// failed: {msg}" UI would use this.
    #[allow(dead_code)]
    pub fn error(&self) -> Option<&str> {
        match &self.state {
            ConnectionState::Failed(msg) => Some(msg),
            _ => None,
        }
    }
}

impl RemoteClient {
    /// Test-only: borrow the actual abort-replay FIFO without consuming it.
    #[cfg(test)]
    pub(crate) fn test_handover_replay(&self) -> impl ExactSizeIterator<Item = &Vec<u8>> + Clone {
        self.replay.iter()
    }

    /// Test-only: the `mined` tags still waiting with their edits.
    #[cfg(test)]
    fn carried_tags(&self) -> usize {
        self.input_carry_over.iter().filter(|(_, tag, _, _, _)| tag.is_some()).count()
    }

    #[cfg(test)]
    fn carried_use_tags(&self) -> usize {
        self.input_carry_over.iter().filter(|(_, tag, _, _, _)| tag.as_ref().is_some_and(|t| t.use_tag().is_some())).count()
    }
}

impl Drop for RemoteClient {
    fn drop(&mut self) {
        if self.is_connected() {
            self.disconnect();
        }
    }
}

/// Most trimmed input edits [`RemoteClient`] holds back for later packets.
/// Past it the oldest are dropped (and logged): a client this far behind has
/// more edits queued than the host's per-tick budget will clear in seconds, and
/// holding them without bound would grow memory for nothing. Each entry is a
/// [`PairedEdit`]: the block change (16 B), its optional tag (`Option<EditTag>`,
/// about 88-92 B since C3c-3a, when a `WireItem::Plan` marker made the two
/// `WireItem`s of a use tag 36 B each), the hand it was made with (4 B) and
/// its order stamp (8 B), about 120 B, so the full queue is about 2 MB
/// (estimated from the field layouts, C3c-3-fix; `tests::the_carry_over_bound_stays_near_two_megabytes`
/// pins it). It was about 1 MB after C3c-1 and an early "about 240 KB" counted
/// the block changes alone.
const INPUT_CARRY_OVER_MAX_CHANGES: usize = 16_384;

/// C1/FU1 — an edit waiting to be sent, with its tag: the `mined` tag of the
/// break that made it or (C3c-1) the use tag of the use that made it
/// (`None` for every other edit), (C3a-fix-1, C-M1) the hotbar slot and hand
/// it was made with, and (C3b-fix-d, A-L3) its order stamp, which never goes
/// on the wire.
///
/// Tier 3 S3 (C5, T §11.3) — and the fifth member is the edit's free claim (`InputPacket.edit_free`):
/// captured once when the client predicted the edit, so an edit trimmed from one packet or held back
/// for a later one keeps its own claim and is judged with it.
type PairedEdit = (protocol::BlockChange, Option<protocol::EditTag>, protocol::EditHand, u64, bool);

/// Write `edits` into `input`: its block changes in order, and beside them the
/// tags of the tagged ones, in the same order (the mined ones in `mined`,
/// C3c-1 the use ones in `use_tags`), every edit's hand (`edit_hands`, in
/// step with the block changes) and (Tier 3 S3, C5) its free claim (`edit_free`).
fn set_input_edits(input: &mut protocol::InputPacket, edits: &[PairedEdit]) {
    input.block_changes = edits.iter().map(|(bc, _, _, _, _)| bc.clone()).collect();
    input.mined = edits.iter().filter_map(|(_, tag, _, _, _)| tag.as_ref().and_then(|t| t.mined()).copied()).collect();
    input.use_tags =
        edits.iter().filter_map(|(_, tag, _, _, _)| tag.as_ref().and_then(|t| t.use_tag()).cloned()).collect();
    input.edit_hands = edits.iter().map(|(_, _, hand, _, _)| *hand).collect();
    // Tier 3 S3 (C5) — and every edit's free claim, from the same list, so the two stay index-aligned.
    input.edit_free = edits.iter().map(|(_, _, _, _, free)| *free).collect();
}

/// Serialize a `ClientInput` carrying `edits`, trimming them (newest first)
/// until the packet fits [`protocol::MAX_WIRE_PACKET_LEN`] — the frame cap,
/// which a bigger packet would trip, closing the connection (gap-audit
/// T2-12). Before the cap was aligned such a packet still went out, and the
/// host dropped the whole of it (position included) at `safe_deserialize`.
/// A trimmed edit's tag goes with it.
///
/// Returns the packet and the trimmed tail, oldest first. The caller carries it
/// into the next packet (`RemoteClient::send_input`): the host applies at most
/// `MAX_BLOCK_CHANGES_PER_TICK` edits a tick (the rest wait, FU3) and sends back
/// the real block for each it refuses, but it can only do that for an edit it
/// has seen.
fn serialize_input_within_cap(
    input: &mut protocol::InputPacket,
    mut edits: Vec<PairedEdit>,
) -> (Vec<u8>, Vec<PairedEdit>) {
    set_input_edits(input, &edits);
    let packet = protocol::serialize_packet(PacketType::ClientInput, &*input);
    let Some((first, _, hand, _, _)) = edits.first() else {
        return (packet, Vec::new());
    };
    if packet.len() <= protocol::MAX_WIRE_PACKET_LEN {
        return (packet, Vec::new());
    }
    // Each edit dropped frees at least its block change, (C3a-fix-1) its
    // hand in `edit_hands` and (Tier 3 S3, C5) its claim's byte in `edit_free`
    // (a tagged one, its tag in `mined` or `use_tags` too), so dropping this
    // many always fits.
    let per_change = (bincode::serialized_size(first).expect("a block change sizes")
        + bincode::serialized_size(hand).expect("a hand sizes")
        + bincode::serialized_size(&false).expect("a claim sizes")) as usize;
    let excess = packet.len() - protocol::MAX_WIRE_PACKET_LEN;
    let keep = edits.len().saturating_sub(excess.div_ceil(per_change));
    log::warn!(
        "input packet over the {}-byte cap: sending {keep} of {} block changes, the rest in the next packet(s)",
        protocol::MAX_WIRE_PACKET_LEN,
        edits.len()
    );
    let trimmed = edits.split_off(keep);
    set_input_edits(input, &edits);
    (protocol::serialize_packet(PacketType::ClientInput, &*input), trimmed)
}

/// FU1 (C1 verify N4) — pair this tick's `tags` with this tick's `edits`
/// (each with its hand, order stamp and, C3c-1, the use tag it was made
/// with), at the source, so a tag only ever travels with the edit it was
/// made for. The
/// survival break arm pushes a mined cell's edit and then its tag, so each tag
/// goes to the last edit of its cell not yet paired that emptied it (the
/// break leaves AIR), or failing that the last of its cell not yet paired (a
/// crop harvest leaves its replacement). A tag with no edit of its cell this
/// tick has nothing to yield and is not sent. A use's edit already has its
/// tag and takes no mined one.
fn pair_tags_with_edits(
    edits: Vec<(protocol::BlockChange, protocol::EditHand, u64, Option<protocol::UseTag>, bool)>,
    tags: Vec<protocol::MinedBlock>,
) -> Vec<PairedEdit> {
    let mut paired: Vec<PairedEdit> = edits
        .into_iter()
        .map(|(bc, hand, stamp, use_tag, free)| (bc, use_tag.map(protocol::EditTag::Use), hand, stamp, free))
        .collect();
    for tag in tags {
        let cell = (tag.x, tag.y, tag.z);
        let free_here = |(bc, t, _, _, _): &PairedEdit| t.is_none() && (bc.x, bc.y, bc.z) == cell;
        let at = paired
            .iter()
            .rposition(|p| free_here(p) && p.0.new_block == crate::block::AIR)
            .or_else(|| paired.iter().rposition(free_here));
        match at {
            Some(k) => paired[k].1 = Some(protocol::EditTag::Mined(tag)),
            None => log::debug!("a mined tag for {cell:?} with no edit of its cell: not sent"),
        }
    }
    paired
}

/// C1 (review LOW-3) / FU1 (C1 verify N4) / C3c-1 — where to cut `edits` so
/// every tagged edit goes in this packet with its tag and the server pairs
/// each tag with its own edit: before the first edit that can't (the whole
/// list when every one can). What is cut off goes in the next packet, in
/// order, tags and all. Three reasons:
///
/// - the server reads at most `MAX_MINED_PER_INPUT` tags from one input,
///   mined and use tags together, so the 17th tagged edit waits;
/// - the server gives a cell's mined tags, in order, to the edits of that
///   cell that break it (`HostedServer::classify_joiner_edit`), so a mined
///   edit behind an untagged edit of its own cell (an Eraser, a bucket, the
///   client's own piston clearing it — or a placement there) waits: the
///   untagged one could otherwise take its tag;
/// - C3c-1 — the server gives a use tag to the LAST edit of its cell in the
///   input, so any edit of a cell behind a use-tagged edit of that cell
///   waits: a second use of the cell (a bucket emptied then filled again
///   within one send), the break of what the use just grew, a placement
///   over the water it just poured.
fn tag_cut(edits: &[PairedEdit]) -> usize {
    let mut tagged = 0;
    let mut untagged_cells = std::collections::HashSet::new();
    let mut used_cells = std::collections::HashSet::new();
    for (i, (bc, tag, _, _, _)) in edits.iter().enumerate() {
        let cell = (bc.x, bc.y, bc.z);
        if used_cells.contains(&cell) {
            return i;
        }
        let Some(tag) = tag else {
            untagged_cells.insert(cell);
            continue;
        };
        tagged += 1;
        if tagged > protocol::MAX_MINED_PER_INPUT {
            return i;
        }
        match tag {
            protocol::EditTag::Mined(_) if untagged_cells.contains(&cell) => return i,
            protocol::EditTag::Mined(_) => {}
            protocol::EditTag::Use(_) => {
                used_cells.insert(cell);
            }
        }
    }
    edits.len()
}

/// C3c-1 — where to cut `edits` for the order: before the first edit made
/// after `cut` (the order stamp of the first window op or request still
/// waiting), so that op or request goes ahead of it.
fn order_cut_at(edits: &[PairedEdit], cut: Option<u64>) -> usize {
    match cut {
        Some(cut) => edits.iter().position(|(_, _, _, stamp, _)| *stamp > cut).unwrap_or(edits.len()),
        None => edits.len(),
    }
}

#[cfg(test)]
mod tests {
    /// C3c-3-fix (L4) — the carry-over queue's doc says about 2 MB: pin that
    /// the real entry size keeps the full queue between 1 and 3 MiB, so the
    /// figure can't drift again unnoticed.
    #[test]
    fn the_carry_over_bound_stays_near_two_megabytes() {
        let entry = std::mem::size_of::<PairedEdit>();
        let total = entry * INPUT_CARRY_OVER_MAX_CHANGES;
        assert!((1 << 20..3 << 20).contains(&total), "PairedEdit is {entry} B: the queue is {total} B");
    }

    use super::*;
    use crate::signet::native_signer::JoinAuth;
    use crate::signet::SignetAuthEventWire;

    fn sample_wire() -> SignetAuthEventWire {
        SignetAuthEventWire {
            pubkey: [0xaa; 32],
            created_at: 1_700_000_000,
            kind: crate::signet::AUTH_EVENT_KIND,
            tags: vec![
                vec!["challenge".into(), "f".repeat(64)],
                vec!["origin".into(), "https://axenstax.app".into()],
            ],
            content: String::new(),
            id: [0xcc; 32],
            sig: vec![0xde; 64],
            from_np: false,
        }
    }

    #[test]
    fn guest_join_carries_no_auth() {
        let req = build_join_request("Player", 0, None);
        assert_eq!(req.protocol_version, protocol::PROTOCOL_VERSION);
        assert_eq!(req.player_name, "Player");
        assert!(req.auth_event.is_none());
        assert!(req.handle_credential.is_none());
    }

    #[test]
    fn authenticated_join_attaches_the_signed_event() {
        let auth = JoinAuth { auth_event: sample_wire(), credential: None };
        let req = build_join_request("Builder", 7, Some(auth));
        assert_eq!(req.skin_key, 7);
        let attached = req.auth_event.expect("auth event attached");
        assert_eq!(attached.kind, crate::signet::AUTH_EVENT_KIND);
        assert_eq!(attached.tags[0][0], "challenge");
    }

    // ── Phase 4: reordered handshake (challenge → sign → send) ────────────────

    use crate::transport::{channel_pair, ServerTransport};

    fn wire_signed_over(nonce_hex: &str, origin: &str) -> SignetAuthEventWire {
        SignetAuthEventWire {
            pubkey: [0xaa; 32],
            created_at: 1_700_000_000,
            kind: crate::signet::AUTH_EVENT_KIND,
            tags: vec![
                vec!["challenge".into(), nonce_hex.to_string()],
                vec!["origin".into(), origin.to_string()],
            ],
            content: String::new(),
            id: [0xcc; 32],
            sig: vec![0xde; 64],
            from_np: false,
        }
    }

    fn read_join_request(srv: &dyn ServerTransport) -> Option<protocol::JoinRequestPacket> {
        let pkt = srv.try_recv_from_client()?;
        let (ptype, payload) = protocol::deserialize_header(&pkt)?;
        assert_eq!(ptype, PacketType::JoinRequest);
        protocol::safe_deserialize::<protocol::JoinRequestPacket>(payload).ok()
    }

    #[test]
    fn guest_join_sends_request_immediately() {
        let (srv, client) = channel_pair();
        let _rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Guest", 0),
            None,
        );
        let req = read_join_request(&srv).expect("guest JoinRequest sent on connect");
        assert!(req.auth_event.is_none(), "guest carries no auth");
    }

    /// The loading screen's "Waiting for your signer" line reads this: true
    /// exactly while the signer holds the join, not before the challenge and
    /// not once the signed request is on its way.
    #[test]
    fn awaiting_signer_while_the_signer_holds_the_join() {
        let (srv, client) = channel_pair();
        let (tx, rx) = std::sync::mpsc::channel();
        let driver: SignDriverFn = Box::new(move |_nonce, _origin| rx);
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(client),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );
        assert!(!rc.awaiting_signer(), "no challenge yet: not the signer's turn");

        let chal = protocol::ChallengePacket { nonce_hex: "b".repeat(64) };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        assert!(rc.awaiting_signer(), "challenge handed to the signer");
        rc.poll();
        assert!(rc.awaiting_signer(), "still waiting while the phone is unanswered");

        tx.send(Ok(SignedJoin { send_check: None,
            auth_event: wire_signed_over(&"b".repeat(64), &crate::signet::join_origin(None)),
            credential: None,
        }))
        .unwrap();
        rc.poll();
        assert!(!rc.awaiting_signer(), "signed: the request is sent");
        assert!(read_join_request(&srv).is_some());
    }

    /// Review fix (native_signer.rs:411): a signed join whose check refuses at the send (the
    /// persona signed in here changed after it was signed) never reaches the wire: the join fails
    /// with the check's words.
    #[test]
    fn a_signed_join_refused_at_the_send_never_goes_out() {
        let (srv, client) = channel_pair();
        let driver: SignDriverFn = Box::new(|nonce, origin| {
            let (tx, rx) = std::sync::mpsc::channel();
            let send_check: SendCheck = Box::new(|_send| Err("not the persona signed in here".to_string()));
            tx.send(Ok(SignedJoin { auth_event: wire_signed_over(&nonce, &origin), credential: None, send_check: Some(send_check) }))
                .unwrap();
            rx
        });
        let mut rc = RemoteClient::from_transport_authed(Box::new(client), build_join_request_guest("Builder", 0), driver, None);
        let chal = protocol::ChallengePacket { nonce_hex: "a".repeat(64) };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        rc.poll();
        assert!(read_join_request(&srv).is_none(), "nothing sent");
        assert!(matches!(&rc.state, ConnectionState::Failed(why) if why == "not the persona signed in here"));
    }

    /// Review fix (native_signer.rs:411), through the real join signer: the owner is the signer's
    /// when the worker checks, and another persona by the time the client would send. The join
    /// does not go out; with the owner unchanged, it does.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_join_signer_asks_again_at_the_send() {
        use crate::signet::native_signer::{Binding, Provenance, Seat};
        let keys = nostr::Keys::generate();
        let me = keys.public_key().to_bytes();
        let signed_in = |owner: [u8; 32]| Binding { owner: hex::encode(owner), session: None, provenance: Provenance::Challenged };
        // What happens to the seat between the worker's check and the send.
        #[derive(Clone, Copy)]
        enum Then {
            Unchanged,
            AnotherPersona,
            SameKeyPairedAgain,
            /// Review fix D-R18: the same key paired again after the client's last look and before
            /// the send, as the send's commit begins.
            PairedAgainAtTheCommit,
        }
        let run = |then: Then| {
            let (srv, client) = channel_pair();
            // The test's own publication: `me` signed in, generation 1.
            let publication = crate::signet::native_signer::publication_for_test();
            publication.publish(signed_in(me));
            let seat = Seat { owner: me, generation: 1 };
            type Relay = (Result<SignedJoin, String>, std::sync::mpsc::Sender<Result<SignedJoin, String>>);
            let (relay_tx, relay_rx) = std::sync::mpsc::channel::<Relay>();
            let inner = crate::signet::native_signer::join_sign_driver(keys.clone(), seat, publication, None);
            // Hold the worker's result until the owner has (or has not) changed.
            let driver: SignDriverFn = Box::new(move |nonce, origin| {
                let res = inner(nonce, origin).recv_timeout(std::time::Duration::from_secs(20)).unwrap();
                let (tx, rx) = std::sync::mpsc::channel();
                relay_tx.send((res, tx)).unwrap();
                rx
            });
            let mut rc =
                RemoteClient::from_transport_authed(Box::new(client), build_join_request_guest("Builder", 0), driver, None);
            let chal = protocol::ChallengePacket { nonce_hex: "a".repeat(64) };
            srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
            rc.poll();
            let (res, tx) = relay_rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the challenge was signed");
            assert!(res.is_ok(), "the worker's own check passes: {:?}", res.as_ref().err());
            match then {
                Then::Unchanged => {}
                Then::AnotherPersona => publication.publish(signed_in(nostr::Keys::generate().public_key().to_bytes())),
                // Signed out and the same persona paired again: the same key, a later generation.
                Then::SameKeyPairedAgain => {
                    publication.clear();
                    publication.publish(signed_in(me));
                }
                Then::PairedAgainAtTheCommit => {
                    publication.before_commit_for_test("signed join", move || publication.publish(signed_in(me)))
                }
            }
            tx.send(res).unwrap();
            rc.poll();
            (read_join_request(&srv), rc)
        };
        // Review fix D-R26: each refusal for a seat that moved says the sign-in line.
        let sign_in_changed = |rc: &RemoteClient| matches!(&rc.state, ConnectionState::Failed(e) if e == crate::join_rules::SIGN_IN_CHANGED);
        let (sent, rc) = run(Then::AnotherPersona);
        assert!(sent.is_none(), "another persona signed in by the send: nothing sent");
        assert!(sign_in_changed(&rc), "with the sign-in line");
        // Review fix D-R13: the same key paired again between the signature and the send is a new
        // seat; the old seat's signature does not go out.
        let (sent, rc) = run(Then::SameKeyPairedAgain);
        assert!(sent.is_none(), "the same key paired again by the send: nothing sent");
        assert!(sign_in_changed(&rc), "with the sign-in line");
        let (sent, rc) = run(Then::PairedAgainAtTheCommit);
        assert!(sent.is_none(), "the same key paired again as the send commits: nothing sent");
        assert!(sign_in_changed(&rc), "with the sign-in line");
        let (sent, _) = run(Then::Unchanged);
        assert_eq!(sent.and_then(|r| r.auth_event).map(|e| e.pubkey), Some(me), "control: sent, signed by the owner");
    }

    #[test]
    fn authed_join_waits_for_challenge_then_sends_signed_request() {
        let (srv, client) = channel_pair();
        let driver: SignDriverFn = Box::new(|nonce, origin| {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Ok(SignedJoin { send_check: None,
                auth_event: wire_signed_over(&nonce, &origin),
                credential: None,
            }))
            .unwrap();
            rx
        });
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(client),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );

        // Nothing sent before the challenge arrives.
        assert!(read_join_request(&srv).is_none(), "no JoinRequest before challenge");

        // Server issues a challenge. It carries no origin (v63): the client
        // builds the origin from its own transport.
        let chal = protocol::ChallengePacket {
            nonce_hex: "a".repeat(64),
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));

        // Client polls: reads challenge → signs (driver ready) → sends.
        rc.poll();
        rc.poll();

        let req = read_join_request(&srv).expect("signed JoinRequest sent after challenge");
        let ev = req.auth_event.expect("authed join carries the signed event");
        assert_eq!(ev.tags[0], vec!["challenge".to_string(), "a".repeat(64)]);
        // A channel transport has no channel binding → the unbound origin.
        assert_eq!(
            ev.tags[1],
            vec!["origin".to_string(), crate::signet::join_origin(None)]
        );
    }

    /// A client transport with an injected channel binding (stands in for the
    /// QUIC exporter).
    struct BoundClient {
        inner: crate::transport::ChannelClientTransport,
        binding: [u8; 32],
    }
    impl ClientTransport for BoundClient {
        fn send_to_server(&self, data: &[u8]) {
            self.inner.send_to_server(data)
        }
        fn try_recv_from_server(&self) -> Option<crate::transport::Packet> {
            self.inner.try_recv_from_server()
        }
        fn channel_binding(&self) -> Option<[u8; 32]> {
            Some(self.binding)
        }
    }

    #[test]
    fn authed_join_signs_the_origin_built_from_its_own_channel_binding() {
        let (srv, client) = channel_pair();
        let binding = [0x5a; 32];
        let seen = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let seen_d = seen.clone();
        let driver: SignDriverFn = Box::new(move |nonce, origin| {
            *seen_d.lock().unwrap() = Some(origin.clone());
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Ok(SignedJoin { send_check: None, auth_event: wire_signed_over(&nonce, &origin), credential: None }))
                .unwrap();
            rx
        });
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(BoundClient { inner: client, binding }),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );
        let chal = protocol::ChallengePacket { nonce_hex: "c".repeat(64) };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        rc.poll();

        let expected = crate::signet::join_origin(Some(binding));
        assert_eq!(seen.lock().unwrap().as_deref(), Some(expected.as_str()));
        let req = read_join_request(&srv).expect("signed JoinRequest sent");
        assert_eq!(req.auth_event.unwrap().tags[1], vec!["origin".to_string(), expected]);
    }

    /// A client transport that dialled a WebSocket host (stands in for
    /// `ws_transport::connect_ws`).
    struct WsClient {
        inner: crate::transport::ChannelClientTransport,
        host: &'static str,
    }
    impl ClientTransport for WsClient {
        fn send_to_server(&self, data: &[u8]) {
            self.inner.send_to_server(data)
        }
        fn try_recv_from_server(&self) -> Option<crate::transport::Packet> {
            self.inner.try_recv_from_server()
        }
        fn ws_host(&self) -> Option<String> {
            Some(self.host.to_string())
        }
    }

    /// v66: a WS joiner signs the host it dialled and declares the same host.
    #[test]
    fn authed_websocket_join_signs_and_declares_the_dialled_host() {
        let (srv, client) = channel_pair();
        let driver: SignDriverFn = Box::new(move |nonce, origin| {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Ok(SignedJoin { send_check: None, auth_event: wire_signed_over(&nonce, &origin), credential: None }))
                .unwrap();
            rx
        });
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(WsClient { inner: client, host: "play.example.org:6767" }),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );
        let chal = protocol::ChallengePacket { nonce_hex: "d".repeat(64) };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        rc.poll();
        let req = read_join_request(&srv).expect("signed JoinRequest sent");
        assert_eq!(req.ws_host, "play.example.org:6767");
        assert_eq!(
            req.auth_event.unwrap().tags[1],
            vec!["origin".to_string(), "axenstax-join:ws-host:play.example.org:6767".to_string()]
        );
    }

    /// A guest WS join declares its host too: the server's identity proof (a
    /// `#op=` pin) is signed over it.
    #[test]
    fn guest_websocket_join_declares_the_dialled_host() {
        let (srv, client) = channel_pair();
        let _rc = RemoteClient::from_transport(
            Box::new(WsClient { inner: client, host: "[2001:db8::1]:6767" }),
            build_join_request_guest("Builder", 0),
            None,
        );
        let req = read_join_request(&srv).expect("guest JoinRequest sent at once");
        assert_eq!(req.ws_host, "[2001:db8::1]:6767");
        assert!(req.auth_event.is_none());
    }

    #[test]
    fn inventory_grant_is_queued_for_the_game_loop() {
        // Death-drops phase 2b — the server picked up a stack for us; the
        // packet must land on pending_grants for network_receive to apply.
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        let grant = protocol::InventoryGrantPacket {
            item_kind: protocol::item_kind::MATERIAL,
            item_id: 4,
            count: 2,
            full_item: protocol::WireItem::None,
            window_event: 1,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::InventoryGrant, &grant));
        rc.poll();
        assert_eq!(rc.pending_grants.len(), 1);
        assert_eq!(rc.pending_grants[0].item_kind, protocol::item_kind::MATERIAL);
        assert_eq!(rc.pending_grants[0].item_id, 4);
        assert_eq!(rc.pending_grants[0].count, 2);
    }

    /// Tier 3 S8g-2 (plan §8.2, §8.7) — the joiner's path runs the one rope intake before the
    /// update is kept: an invalid own body and an invalid peer list are judged there, and the
    /// update's block change, view and entity spawn are kept beside them, untouched.
    #[test]
    fn invalid_rope_data_beside_a_valid_block_delta_keeps_the_delta() {
        use crate::rope_wire::{OwnBodyIntake, PeerIntake};
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
        let mut bad = crate::rope_wire::tests::update();
        bad.block_changes = vec![protocol::BlockChange::with_meta(4, 64, 0, 9, 0)];
        bad.entity_despawns = vec![11];
        bad.own_body = Some(crate::rope_wire::tests::body(Some(crate::rope_wire::tests::rope([0, 80, 0], 6, 10.0))));
        bad.player_ropes = Some(
            crate::action_wire::BoundedList::new(vec![
                protocol::PeerRope { index: 3, cell: [10, 80, 0], face: 3 },
                protocol::PeerRope { index: 3, cell: [10, 80, 0], face: 3 },
            ])
            .unwrap(),
        );
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &bad));
        rc.poll();
        assert_eq!(rc.latest_own_body, OwnBodyIntake::Invalid, "a face of 6: the body is judged invalid");
        assert_eq!(rc.pending_peer_ropes, PeerIntake::Invalid, "an index twice: the whole list goes");
        assert_eq!(rc.pending_block_changes.iter().map(|b| b.x).collect::<Vec<_>>(), vec![4], "the block change is kept");
        assert_eq!(rc.pending_entity_batches.len(), 1, "and the entity delta");
        let kept = rc.latest_state.take().expect("the update itself is kept");
        assert_eq!(kept.players.len(), 2, "and its roster");
        assert!(kept.own_body.is_none() && kept.player_ropes.is_none(), "the rope fields were taken out");
        // A later valid update replaces both; one with no list leaves the list as it was.
        let mut good = crate::rope_wire::tests::update();
        good.own_body = Some(crate::rope_wire::tests::body(None));
        good.player_ropes =
            Some(crate::action_wire::BoundedList::new(vec![protocol::PeerRope { index: 3, cell: [10, 80, 0], face: 3 }]).unwrap());
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &good));
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &crate::rope_wire::tests::update()));
        rc.poll();
        assert_eq!(rc.latest_own_body, OwnBodyIntake::Absent, "latest-wins with the update it came in");
        assert_eq!(rc.pending_peer_ropes, PeerIntake::List(vec![protocol::PeerRope { index: 3, cell: [10, 80, 0], face: 3 }]));
        // A list past the bound fails the update's decode: nothing of it is kept.
        let mut big = crate::rope_wire::tests::update();
        big.block_changes = vec![protocol::BlockChange::with_meta(5, 64, 0, 9, 0)];
        big.player_ropes = Some(
            crate::action_wire::BoundedList::new(
                (0..protocol::MAX_ROPE_ENTRIES as u32).map(|i| protocol::PeerRope { index: i, cell: [0, 80, 0], face: 3 }).collect(),
            )
            .unwrap(),
        );
        let mut bytes = protocol::serialize_packet(PacketType::StateUpdate, &big);
        let prefix_at = bytes.len() - 8 - protocol::MAX_ROPE_ENTRIES * 17;
        bytes[prefix_at..prefix_at + 8].copy_from_slice(&(protocol::MAX_ROPE_ENTRIES as u64 + 1).to_le_bytes());
        rc.latest_state = None;
        rc.pending_block_changes.clear();
        let shown = PeerIntake::List(vec![protocol::PeerRope { index: 3, cell: [10, 80, 0], face: 3 }]);
        assert_eq!(rc.pending_peer_ropes, shown, "before it, a peer's rope is shown");
        srv.send_to_client(&bytes);
        // A following update with no list must not bring the old rope back.
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &crate::rope_wire::tests::update()));
        rc.poll();
        assert_eq!(rc.pending_block_changes.iter().map(|b| b.x).collect::<Vec<_>>(), Vec::<i32>::new(), "an oversized list refuses the update");
        assert_eq!(rc.pending_peer_ropes, PeerIntake::Invalid, "and clears the peer ropes, as an invalid list does (M3/M4)");
        // A truncated update the same way, after a valid list shows the rope again.
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &good));
        rc.poll();
        assert_eq!(rc.pending_peer_ropes, shown);
        let whole = protocol::serialize_packet(PacketType::StateUpdate, &good);
        srv.send_to_client(&whole[..whole.len() - 3]);
        rc.poll();
        assert_eq!(rc.pending_peer_ropes, PeerIntake::Invalid, "a truncated update clears them too");
    }

    #[test]
    fn entity_events_and_block_changes_survive_batched_state_updates() {
        // Two StateUpdates can land between polls (frame hitch, join-time
        // chunk meshing). `latest_state` is last-write-wins — correct for
        // snapshot data (players/world_time/reserve) but it silently DROPPED
        // the earlier packet's entity diff + block changes, leaving ghost or
        // invisible items and desynced blocks. Deltas must accumulate.
        fn state_update(
            tick: u64,
            spawns: Vec<protocol::EntitySpawn>,
            despawns: Vec<u32>,
            block_changes: Vec<protocol::BlockChange>,
        ) -> Vec<u8> {
            let state = protocol::StateUpdatePacket {
                tick,
                players: Vec::new(),
                block_changes,
                world_time: 0,
                last_acked_input: 0,
                entity_spawns: spawns,
                entity_updates: Vec::new(),
                entity_despawns: despawns,
                reserve_richness: 0.0,
                reserve_target_sats: 0,
                reserve_current_sats: 0,
                rain_ticks_left: 0,
                storm_ticks_left: 0,
                own_hunger: 0,
                block_views: Vec::new(),
                refused_uses: Vec::new(),
                attachment_changes: Vec::new(),
                own_riding: None,
                own_body: None,
                player_ropes: None,
            };
            protocol::serialize_packet(PacketType::StateUpdate, &state)
        }
        let spawn7 = protocol::EntitySpawn {
            id: 7,
            kind: protocol::EntityKind::Item,
            x: 1.0,
            y: 65.0,
            z: 2.0,
            yaw: 0.0,
            health: 0,
            item_kind: protocol::item_kind::MATERIAL,
            item_id: 4,
            item_count: 1,
            full_item: protocol::WireItem::None,
        };

        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        srv.send_to_client(&state_update(
            1,
            vec![spawn7],
            vec![],
            vec![protocol::BlockChange::with_meta(1, 64, 0, 9, 0)],
        ));
        srv.send_to_client(&state_update(
            2,
            vec![],
            vec![7],
            vec![protocol::BlockChange::with_meta(2, 64, 0, 0, 0)],
        ));
        rc.poll();

        let batches = &rc.pending_entity_batches;
        assert_eq!(batches.len(), 2, "one batch per StateUpdate, in arrival order");
        let spawn_ids: Vec<u32> = batches[0].spawns.iter().map(|s| s.id).collect();
        assert_eq!(spawn_ids, vec![7], "tick 1's spawn survives tick 2's packet");
        assert_eq!(batches[1].despawns, vec![7], "tick 2's despawn kept too");
        let change_xs: Vec<i32> = rc.pending_block_changes.iter().map(|b| b.x).collect();
        assert_eq!(change_xs, vec![1, 2], "BOTH ticks' block changes, in order");
        // Snapshot data stays last-write-wins.
        assert_eq!(rc.latest_state.as_ref().map(|s| s.tick), Some(2));
    }

    /// Review D2a MEDIUM-2 (a). A mob leaves our interest (despawn, tick 1)
    /// and comes back (full spawn + its update, tick 2), and both packets
    /// land in one frame. Applied packet by packet the mob is there, moving;
    /// folded into one flat list (spawns, then updates, then despawns) the
    /// earlier despawn would delete the new copy — and the server, counting
    /// it as shown, would send only updates the mirror drops.
    #[test]
    fn a_withdrawal_and_reentry_in_one_frame_leave_the_mob_mirrored() {
        use crate::remote_entities::{apply_entity_batches, RemoteItems, RemoteProjectiles};
        use crate::remote_mobs::RemoteMobs;
        let cow = protocol::EntitySpawn {
            id: 5,
            kind: protocol::EntityKind::Cow,
            x: 3.0,
            y: 64.0,
            z: 3.0,
            yaw: 0.0,
            health: 10,
            item_kind: 0,
            item_id: 0,
            item_count: 0,
            full_item: protocol::WireItem::None,
        };
        let mut shown = RemoteMobs::default();
        shown.apply(std::slice::from_ref(&cow), &[], &[]);

        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        let packet = |tick, spawns: Vec<protocol::EntitySpawn>, updates, despawns| {
            protocol::serialize_packet(
                PacketType::StateUpdate,
                &protocol::StateUpdatePacket {
                    tick,
                    players: Vec::new(),
                    block_changes: Vec::new(),
                    world_time: 0,
                    last_acked_input: 0,
                    entity_spawns: spawns,
                    entity_updates: updates,
                    entity_despawns: despawns,
                    reserve_richness: 0.0,
                    reserve_target_sats: 0,
                    reserve_current_sats: 0,
                    rain_ticks_left: 0,
                    storm_ticks_left: 0,
                    own_hunger: 0,
                    block_views: Vec::new(),
                    refused_uses: Vec::new(),
                    attachment_changes: Vec::new(),
                    own_riding: None,
                    own_body: None,
                    player_ropes: None,
                },
            )
        };
        let moving = protocol::EntityUpdate {
            id: 5,
            x: 3.5,
            y: 64.0,
            z: 3.0,
            vx: 0.1,
            ..Default::default()
        };
        srv.send_to_client(&packet(1, vec![], vec![], vec![5]));
        srv.send_to_client(&packet(2, vec![cow.clone()], vec![moving], vec![]));
        rc.poll();

        let (mut items, mut projectiles) = (RemoteItems::default(), RemoteProjectiles::default());
        apply_entity_batches(&rc.pending_entity_batches, &mut items, &mut projectiles, Some(&mut shown));
        assert_eq!(shown.len(), 1, "the re-entered cow is mirrored");
        assert!(shown.drawn(5).is_some());

        // The flat fold this replaces loses it.
        let mut flat = RemoteMobs::default();
        flat.apply(std::slice::from_ref(&cow), &[], &[]);
        let all = &rc.pending_entity_batches;
        let spawns: Vec<_> = all.iter().flat_map(|b| b.spawns.clone()).collect();
        let updates: Vec<_> = all.iter().flat_map(|b| b.updates.clone()).collect();
        let despawns: Vec<_> = all.iter().flat_map(|b| b.despawns.clone()).collect();
        flat.apply(&spawns, &updates, &despawns);
        assert_eq!(flat.len(), 0, "(the hazard: a flat fold applies the despawn last)");
    }

    /// Gap-audit T2-12: with the frame cap aligned to the decode cap, an
    /// input packet carrying a client sim's burst would close the connection.
    /// It is trimmed to fit instead — oldest changes kept — and still decodes.
    #[test]
    fn an_oversized_input_packet_is_trimmed_to_the_frame_cap() {
        let mut small = protocol::InputPacket {
            block_changes: vec![protocol::BlockChange::with_meta(1, 2, 3, 4, 0)],
            ..Default::default()
        };
        let edits = small.block_changes.iter().map(|bc| (bc.clone(), None, (0, 0, 0, crate::hands::Hand::Main), 0, false)).collect();
        let (pkt, trimmed) = serialize_input_within_cap(&mut small, edits);
        assert!(trimmed.is_empty(), "nothing trimmed under the cap");
        assert_eq!(small.block_changes.len(), 1, "a packet under the cap is untouched");
        assert_eq!(pkt, protocol::serialize_packet(PacketType::ClientInput, &small));

        let mut big = protocol::InputPacket {
            block_changes: (0..10_000)
                .map(|i| protocol::BlockChange::with_meta(i, 64, 0, 1, 0))
                .collect(),
            ..Default::default()
        };
        let edits = big.block_changes.iter().map(|bc| (bc.clone(), None, (0, 0, 0, crate::hands::Hand::Main), 0, false)).collect();
        let (pkt, trimmed) = serialize_input_within_cap(&mut big, edits);
        assert!(pkt.len() <= protocol::MAX_WIRE_PACKET_LEN, "{} bytes", pkt.len());
        let (_, payload) = protocol::deserialize_header(&pkt).unwrap();
        let back: protocol::InputPacket = protocol::safe_deserialize(payload).unwrap();
        // C3a-fix-1 — each edit is 19 bytes on the wire: its 15-byte block
        // change and its 4-byte hand (`edit_hands`); v101: the hand it was
        // made with adds a 4-byte variant index (23 bytes).
        let per_edit = 15 + 4 + 4 + 1; // v104 (C5): and its claim's byte in `edit_free`
        assert!(
            back.block_changes.len() >= protocol::MAX_WIRE_PACKET_LEN / per_edit - 16,
            "only the overflow is trimmed: {} kept",
            back.block_changes.len()
        );
        assert_eq!(back.edit_hands.len(), back.block_changes.len(), "every edit keeps its hand");
        assert_eq!(back.block_changes[0].x, 0, "the oldest changes are the ones kept");
        // The trimmed tail is handed back, not lost: kept + trimmed is the lot, in order.
        assert_eq!(back.block_changes.len() + trimmed.len(), 10_000);
        let xs: Vec<i32> = back.block_changes.iter().chain(trimmed.iter().map(|(b, _, _, _, _)| b)).map(|b| b.x).collect();
        assert_eq!(xs, (0..10_000).collect::<Vec<_>>());
    }

    /// A connected client whose server end the test can read.
    fn connected_client() -> (Box<dyn ServerTransport>, RemoteClient) {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        rc.state = ConnectionState::Connected { player_index: 1, seed: 7 };
        // Discard the JoinRequest so only input packets are left to read.
        let _ = srv.try_recv_from_client();
        (Box::new(srv), rc)
    }

    /// 2026-12 security review (gate travel): a packet 84 is handed on only for a ride this client made. On
    /// foot, a host's word of a ride is dropped; fix round 2 (R1-L3): that miss spends nothing, so a real ride
    /// later on the same connection is handed on. Control: a fresh connection whose seat was just seen on a
    /// cart at the buffer of an arch told with that tag rides.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_gate_entered_without_a_ride_does_not_leave() {
        use crate::gates_wire::{ArchView, GateEnteredPacket, GateStatePacket};
        let keystone = (10, 67, -4);
        let (bx, by, bz) = crate::gates::buffer_of(keystone);
        let at_buffer = glam::Vec3::new(bx as f32 + 0.5, by as f32 + 0.2, bz as f32 + 0.5);
        let salt = [5; 32];
        let tag = crate::gates_wire::dest_tag(&salt, &[0x77; 32]);
        let tell = |srv: &dyn ServerTransport, rc: &mut RemoteClient, tag: [u8; 32]| {
            let (x, y, z) = keystone;
            let arch = ArchView { x, y, z, lamp: crate::gates::Lamp::Lit.to_wire(), has_line: true, dest_tag: tag };
            let state = GateStatePacket { seq: 1, full: true, arches: vec![arch], gone: Vec::new(), salt };
            srv.send_to_client(&protocol::serialize_packet(PacketType::GateState, &state));
            rc.poll();
        };
        let ride = |srv: &dyn ServerTransport, rc: &mut RemoteClient, tag: [u8; 32]| {
            let (x, y, z) = keystone;
            let packet = GateEnteredPacket { x, y, z, lamp: crate::gates::Lamp::Lit.to_wire(), dest_tag: tag };
            srv.send_to_client(&protocol::serialize_packet(PacketType::GateEntered, &packet));
            rc.poll();
        };
        // The final security review, L5: a state update of host tick `tick`, read before what follows.
        let update = |srv: &dyn ServerTransport, rc: &mut RemoteClient, tick: u64| {
            let state = protocol::StateUpdatePacket { tick, ..Default::default() };
            srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &state));
            rc.poll();
        };
        let now = 0;

        // On foot: told the arch, then told of a ride it never made.
        let (srv, mut rc) = connected_client();
        tell(&*srv, &mut rc, tag);
        ride(&*srv, &mut rc, tag);
        assert!(rc.take_gate_entered().is_none(), "a joiner on foot is not moved");
        // R1-L3: the miss spends nothing; a real ride later on this connection is handed on.
        rc.saw_own_cart(at_buffer, now);
        ride(&*srv, &mut rc, tag);
        assert_eq!(rc.take_gate_entered().map(|p| p.keystone()), Some(keystone), "a real ride after a miss");

        // A cart far from the arch, or a tag the arch was not told with: not believed.
        let (srv, mut rc) = connected_client();
        tell(&*srv, &mut rc, tag);
        rc.saw_own_cart(at_buffer + glam::Vec3::new(20.0, 0.0, 0.0), now);
        ride(&*srv, &mut rc, tag);
        assert!(rc.take_gate_entered().is_none(), "a cart elsewhere");
        let (srv, mut rc) = connected_client();
        tell(&*srv, &mut rc, tag);
        rc.saw_own_cart(at_buffer, now);
        ride(&*srv, &mut rc, crate::gates_wire::dest_tag(&salt, &[0x78; 32]));
        assert!(rc.take_gate_entered().is_none(), "a guessed tag the arch was not told with");

        // Control: just seen on a cart at the buffer, the arch told with the ride's tag.
        let (srv, mut rc) = connected_client();
        tell(&*srv, &mut rc, tag);
        rc.saw_own_cart(at_buffer, now);
        ride(&*srv, &mut rc, tag);
        assert_eq!(rc.take_gate_entered().map(|p| p.keystone()), Some(keystone));

        // L5: counted in the host's ticks: a ride told up to 5 s of them after the sighting is believed, however
        // late it is read; one told later is not.
        let (srv, mut rc) = connected_client();
        tell(&*srv, &mut rc, tag);
        update(&*srv, &mut rc, 500);
        rc.saw_own_cart(at_buffer, 500);
        update(&*srv, &mut rc, 500 + crate::gate_travel::FAR_RIDE_WINDOW_TICKS);
        ride(&*srv, &mut rc, tag);
        assert_eq!(rc.take_gate_entered().map(|p| p.keystone()), Some(keystone), "within the window");
        update(&*srv, &mut rc, 501 + crate::gate_travel::FAR_RIDE_WINDOW_TICKS);
        ride(&*srv, &mut rc, tag);
        assert!(rc.take_gate_entered().is_none(), "past the window");
    }

    /// The block-change x's of the next `ClientInput` the server end holds.
    fn next_input_xs(srv: &dyn ServerTransport) -> Vec<i32> {
        next_input(srv).block_changes.iter().map(|b| b.x).collect()
    }

    /// The next `ClientInput` the server end holds, decoded.
    fn next_input(srv: &dyn ServerTransport) -> protocol::InputPacket {
        let pkt = srv.try_recv_from_client().expect("an input packet was sent");
        assert!(pkt.len() <= protocol::MAX_WIRE_PACKET_LEN, "{} bytes", pkt.len());
        let (ptype, payload) = protocol::deserialize_header(&pkt).unwrap();
        assert_eq!(ptype, PacketType::ClientInput);
        protocol::safe_deserialize(payload).unwrap()
    }

    fn input_with(xs: impl IntoIterator<Item = i32>) -> protocol::InputPacket {
        protocol::InputPacket {
            block_changes: xs
                .into_iter()
                .map(|i| protocol::BlockChange::with_meta(i, 64, 0, 1, 0))
                .collect(),
            ..Default::default()
        }
    }

    /// Tier 3 S3 (C5, T §11.3) — the claim of an edit trimmed off one packet rides with it into the next,
    /// and what the first packet kept is index-aligned. Claims alternate by x, so a claim shifted onto its
    /// neighbour anywhere (the cut, the carry-over, a newer edit behind it) fails an assertion.
    #[test]
    fn a_trimmed_edit_keeps_its_free_claim_into_the_next_packets() {
        let claim = |x: i32| x % 2 == 0;
        let (srv, mut rc) = connected_client();
        let mut first = input_with(0..10_000);
        first.edit_free = (0..10_000).map(claim).collect();
        rc.send_input(&first);
        let take = |srv: &dyn ServerTransport| -> Vec<(i32, bool)> {
            let pkt = next_input(srv);
            assert_eq!(pkt.edit_free.len(), pkt.block_changes.len(), "claims are one to one with the edits in every packet");
            pkt.block_changes.iter().zip(&pkt.edit_free).map(|(b, f)| (b.x, *f)).collect()
        };
        let mut delivered = take(&*srv);
        assert!(delivered.len() < 10_000, "the first packet had to be trimmed");
        // A newer edit lands behind the carried-over ones, with its own claim; an edit with no claim noted is paid.
        let mut newer = input_with([50_000, 50_001]);
        newer.edit_free = vec![true];
        rc.send_input(&newer);
        for _ in 0..10 {
            delivered.extend(take(&*srv));
            rc.send_input(&protocol::InputPacket::default());
        }
        let mut expect: Vec<(i32, bool)> = (0..10_000).map(|x| (x, claim(x))).collect();
        expect.extend([(50_000, true), (50_001, false)]);
        assert_eq!(delivered, expect, "every edit went out once, in order, with the claim it was made with");
    }

    /// Tier 3 S3 (C5) — `serialize_input_within_cap` counts the claim's byte: an edit costs 24 bytes (15 for
    /// the change, 8 for its hand, 1 for its claim), so the cut keeps exactly what that sum leaves. A
    /// count that left the claim out (23) would trim more, and a count that did not trim fewer.
    #[test]
    fn serialize_input_within_cap_counts_the_claims_byte() {
        let n = 10_000usize;
        let mut input = input_with(0..n as i32);
        input.edit_free = vec![true; n];
        let edits: Vec<PairedEdit> =
            input.block_changes.iter().map(|bc| (bc.clone(), None, (0, 0, 0, crate::hands::Hand::Main), 0, true)).collect();
        let mut full = input.clone();
        set_input_edits(&mut full, &edits);
        let over = protocol::serialize_packet(PacketType::ClientInput, &full).len() - protocol::MAX_WIRE_PACKET_LEN;
        let (pkt, trimmed) = serialize_input_within_cap(&mut input, edits);
        let kept = n - trimmed.len();
        assert_eq!(kept, n - over.div_ceil(15 + 8 + 1), "the cut drops excess / 24 edits, rounded up");
        assert!(pkt.len() <= protocol::MAX_WIRE_PACKET_LEN, "{} bytes", pkt.len());
        assert_eq!(input.edit_free.len(), kept, "the kept edits carry their claims");
        assert!(trimmed.iter().all(|e| e.4), "and the trimmed ones keep theirs");
    }

    /// Review fix: the edits `serialize_input_within_cap` trims off one packet
    /// used to vanish — the host never saw them, so it never un-ghosted them on
    /// the sender. They ride the next packets instead, oldest first, ahead of
    /// anything newer.
    #[test]
    fn trimmed_input_edits_ride_the_next_packets_in_order() {
        let (srv, mut rc) = connected_client();
        rc.send_input(&input_with(0..10_000));
        let mut delivered = next_input_xs(&*srv);
        assert!(delivered.len() < 10_000, "the first packet had to be trimmed");
        // A newer edit lands behind the carried-over ones.
        rc.send_input(&input_with([50_000]));
        for _ in 0..10 {
            delivered.extend(next_input_xs(&*srv));
            rc.send_input(&protocol::InputPacket::default());
        }
        let mut expect: Vec<i32> = (0..10_000).collect();
        expect.push(50_000);
        assert_eq!(delivered, expect, "every edit arrives once, in the order it was made");
        // Nothing left over: the carry-over queue drained.
        assert!(rc.input_carry_over.is_empty());
        assert!(next_input_xs(&*srv).is_empty(), "an idle tick carries no edits");
    }

    /// C1 — the server yields a mined cell only when its `mined` tag rides
    /// with its edit: an edit trimmed onto a later packet takes its tag along.
    #[test]
    fn a_trimmed_edits_mined_tag_rides_with_it() {
        let (srv, mut rc) = connected_client();
        let tag = protocol::MinedBlock { x: 9_999, y: 64, z: 0, tool: protocol::WireItem::None };
        let mut input = input_with(0..10_000);
        input.mined = vec![tag];
        rc.send_input(&input);
        let mut tagged_with_edit = false;
        for _ in 0..12 {
            let Some(pkt) = srv.try_recv_from_client() else {
                rc.send_input(&protocol::InputPacket::default());
                continue;
            };
            let (_, payload) = protocol::deserialize_header(&pkt).unwrap();
            let sent: protocol::InputPacket = protocol::safe_deserialize(payload).unwrap();
            if sent.block_changes.iter().any(|b| b.x == 9_999) {
                tagged_with_edit = sent.mined.contains(&tag);
            }
            rc.send_input(&protocol::InputPacket::default());
        }
        assert!(tagged_with_edit, "the tag went out in the packet carrying its edit");
        assert_eq!(rc.carried_tags(), 0, "and stopped riding once the edit went");
    }

    /// Review LOW-3 — the server reads at most `MAX_MINED_PER_INPUT` tags
    /// from one input, and a tag counts only in the packet that carries its
    /// edit. 16 carried-over tags plus a new one used to go out together, so
    /// the new one was never read and its drop was lost. Now no packet carries
    /// more tagged cells than the server reads: the edits past the limit wait
    /// for the next packet with their tags, and every tag goes out exactly
    /// once, beside its edit.
    #[test]
    fn carried_over_and_new_mined_tags_each_go_out_once_beside_their_edit() {
        let (srv, mut rc) = connected_client();
        let tag = |x: i32| protocol::MinedBlock { x, y: 64, z: 0, tool: protocol::WireItem::None };
        let max = protocol::MAX_MINED_PER_INPUT as i32;
        // A burst too big for one packet, its last 16 edits mined.
        let n = 10_000;
        let mut input = input_with(0..n);
        input.mined = (n - max..n).map(tag).collect();
        let mut packets = vec![{
            rc.send_input(&input);
            next_input(&*srv)
        }];
        assert_eq!(rc.carried_tags(), max as usize, "16 tags carried over with their edits");
        // The next input mines one more cell.
        let mut next = input_with([50_000]);
        next.mined = vec![tag(50_000)];
        rc.send_input(&next);
        packets.push(next_input(&*srv));
        for _ in 0..6 {
            rc.send_input(&protocol::InputPacket::default());
            packets.push(next_input(&*srv));
        }
        let mut sent = Vec::new();
        for p in &packets {
            assert!(p.mined.len() <= protocol::MAX_MINED_PER_INPUT, "{} tags in one packet", p.mined.len());
            for m in &p.mined {
                assert!(p.block_changes.iter().any(|b| b.x == m.x), "tag {} rides beside its edit", m.x);
                sent.push(m.x);
            }
        }
        let mut expect: Vec<i32> = (n - max..n).collect();
        expect.push(50_000);
        assert_eq!(sent, expect, "every tag goes out exactly once, oldest first");
        let edits: Vec<i32> = packets.iter().flat_map(|p| p.block_changes.iter().map(|b| b.x)).collect();
        let mut all: Vec<i32> = (0..n).collect();
        all.push(50_000);
        assert_eq!(edits, all, "and every edit once, in order");
        assert!(rc.carried_tags() == 0 && rc.input_carry_over.is_empty());
    }

    /// FU1 (C1 verify N4) — a tag rides only with the edit it was made for.
    /// The mined edit goes out in the first packet; a later placement in the
    /// same cell, trimmed onto a later packet, used to take the tag along
    /// again (tags waited while ANY edit of their cell did), and the server
    /// would have read it beside that edit.
    #[test]
    fn a_tag_never_rides_again_beside_a_later_edit_of_its_cell() {
        let (srv, mut rc) = connected_client();
        let tag = protocol::MinedBlock { x: 5, y: 64, z: 0, tool: protocol::WireItem::None };
        let mut input = input_with(0..10_000);
        input.block_changes[5].new_block = crate::block::AIR; // the mine
        input.block_changes.push(protocol::BlockChange::with_meta(5, 64, 0, 1, 0)); // refilled after
        input.mined = vec![tag];
        rc.send_input(&input);
        let mut packets = vec![next_input(&*srv)];
        for _ in 0..6 {
            rc.send_input(&protocol::InputPacket::default());
            packets.push(next_input(&*srv));
        }
        let with_tag: Vec<usize> = (0..packets.len()).filter(|&k| !packets[k].mined.is_empty()).collect();
        assert_eq!(with_tag, vec![0], "the tag goes out once, in the first packet");
        assert_eq!(packets[0].mined, vec![tag]);
        assert!(packets[0].block_changes.iter().any(|b| b.x == 5 && b.new_block == crate::block::AIR));
        let refill = packets.iter().position(|p| p.block_changes.iter().any(|b| b.x == 5 && b.new_block == 1));
        assert!(refill.is_some_and(|k| k > 0), "the refill went later, untagged");
        let edits: usize = packets.iter().map(|p| p.block_changes.len()).sum();
        assert_eq!(edits, 10_001, "every edit once");
        assert_eq!(rc.carried_tags(), 0);
    }

    /// FU1 (C1 verify N4) — the server gives a cell's tags in order to the
    /// edits that break it, so a mined edit behind an untagged edit of its
    /// own cell (an Eraser, then a placement, then the mine) waits for the
    /// next packet: the untagged one can't take its tag.
    #[test]
    fn a_tagged_edit_behind_an_untagged_edit_of_its_cell_waits_for_the_next_packet() {
        let (srv, mut rc) = connected_client();
        let tag = protocol::MinedBlock { x: 7, y: 64, z: 0, tool: protocol::WireItem::None };
        let edit = |b| protocol::BlockChange::with_meta(7, 64, 0, b, 0);
        let input = protocol::InputPacket {
            block_changes: vec![edit(crate::block::AIR), edit(1), edit(crate::block::AIR)],
            mined: vec![tag],
            ..Default::default()
        };
        rc.send_input(&input);
        let first = next_input(&*srv);
        assert_eq!(first.block_changes, vec![edit(crate::block::AIR), edit(1)]);
        assert!(first.mined.is_empty(), "the Eraser and the placement go untagged");
        rc.send_input(&protocol::InputPacket::default());
        let second = next_input(&*srv);
        assert_eq!(second.block_changes, vec![edit(crate::block::AIR)]);
        assert_eq!(second.mined, vec![tag], "the mine goes next, with its tag");
    }

    /// FU1 — a tag pairs with the edit its break made: the last of its cell
    /// that emptied it this tick (a mine, then a placement there in the same
    /// tick, pairs with the mine), else the last of its cell (a harvest);
    /// one with no edit of its cell is not sent.
    #[test]
    fn tags_pair_with_the_edit_their_break_made() {
        let tag = |x| protocol::MinedBlock { x, y: 64, z: 0, tool: protocol::WireItem::None };
        let edit = |x, b| protocol::BlockChange::with_meta(x, 64, 0, b, 0);
        let paired = pair_tags_with_edits(
            vec![edit(1, crate::block::AIR), edit(1, 3), edit(2, crate::block::TILLED_SOIL)]
                .into_iter()
                .map(|e| (e, (0, 0, 0, crate::hands::Hand::Main), 0, None, false))
                .collect(),
            vec![tag(1), tag(2), tag(9)],
        );
        let tags: Vec<Option<i32>> =
            paired.iter().map(|(_, t, _, _, _)| t.as_ref().and_then(|t| t.mined()).map(|m| m.x)).collect();
        assert_eq!(tags, vec![Some(1), None, Some(2)]);
    }

    fn use_tag(x: i32) -> protocol::UseTag {
        protocol::UseTag { x, y: 64, z: 0, kind: 1, slot: 0, used: None, tool: protocol::WireItem::None, unfit: 0, hand: crate::hands::Hand::Main }
    }

    /// C3c-1 — send `edits` (each with its use tag, if any) in one input, as
    /// the game loop does: the tags noted beside their edits.
    fn send_uses(rc: &mut RemoteClient, edits: Vec<(protocol::BlockChange, Option<protocol::UseTag>)>) {
        let (changes, uses): (Vec<_>, Vec<_>) = edits.into_iter().unzip();
        rc.note_edit_uses(uses);
        rc.send_input(&protocol::InputPacket { block_changes: changes, ..Default::default() });
    }

    /// C3c-1 — a use tag rides beside the edit it was made with, and a
    /// mined tag never lands on a use's edit.
    #[test]
    fn a_use_tag_rides_beside_its_own_edit() {
        let (srv, mut rc) = connected_client();
        let edit = |x, b| protocol::BlockChange::with_meta(x, 64, 0, b, 0);
        send_uses(&mut rc, vec![(edit(1, 3), None), (edit(2, crate::block::AIR), Some(use_tag(2))), (edit(3, 4), None)]);
        let sent = next_input(&*srv);
        assert_eq!(sent.block_changes.len(), 3);
        assert_eq!(sent.use_tags, vec![use_tag(2)]);
        assert!(sent.mined.is_empty());
        let paired = pair_tags_with_edits(
            vec![(edit(2, crate::block::AIR), (0, 0, 0, crate::hands::Hand::Main), 0, Some(use_tag(2)), false)],
            vec![protocol::MinedBlock { x: 2, y: 64, z: 0, tool: protocol::WireItem::None }],
        );
        assert_eq!(paired[0].1, Some(protocol::EditTag::Use(use_tag(2))), "the use keeps its own tag");
    }

    /// C3c-1 — the server pairs a use tag with the LAST edit of its cell in
    /// the input, so two uses of one cell in one input (a bucket emptied,
    /// then filled again within one send) can't share an input: the second
    /// waits for the next, with its tag — and so does any edit of the cell
    /// behind a use of it.
    #[test]
    fn a_second_edit_of_a_used_cell_waits_for_the_next_input_with_its_tag() {
        let (srv, mut rc) = connected_client();
        let edit = |x, b| protocol::BlockChange::with_meta(x, 64, 0, b, 0);
        let empty = protocol::UseTag { kind: 1, ..use_tag(7) };
        let fill = protocol::UseTag { kind: 0, ..use_tag(7) };
        send_uses(
            &mut rc,
            vec![
                (edit(7, crate::block::WATER), Some(empty.clone())),
                (edit(8, 3), None),
                (edit(7, crate::block::AIR), Some(fill.clone())),
                (edit(7, 5), None),
            ],
        );
        let first = next_input(&*srv);
        assert_eq!(first.block_changes, vec![edit(7, crate::block::WATER), edit(8, 3)]);
        assert_eq!(first.use_tags, vec![empty]);
        assert_eq!(rc.carried_use_tags(), 1);
        rc.send_input(&protocol::InputPacket::default());
        let second = next_input(&*srv);
        assert_eq!(second.block_changes, vec![edit(7, crate::block::AIR)]);
        assert_eq!(second.use_tags, vec![fill], "the second use goes next, with its tag");
        rc.send_input(&protocol::InputPacket::default());
        let third = next_input(&*srv);
        assert_eq!(third.block_changes, vec![edit(7, 5)], "and the placement behind it after");
        assert!(third.use_tags.is_empty() && !rc.has_carry_over());
    }

    /// C3c-1 — use tags count with mined tags against the one per-input
    /// limit: the 17th tagged edit waits for the next input, its tag with
    /// it, never apart.
    #[test]
    fn a_use_tag_past_the_limit_travels_with_its_edit_in_the_next_input() {
        let (srv, mut rc) = connected_client();
        let edit = |x| protocol::BlockChange::with_meta(x, 64, 0, 3, 0);
        let max = protocol::MAX_MINED_PER_INPUT as i32;
        // 10 mined edits, then 10 uses: 20 tags.
        let mut input = protocol::InputPacket {
            block_changes: (0..2 * 10).map(|x| protocol::BlockChange::with_meta(x, 64, 0, crate::block::AIR, 0)).collect(),
            mined: (0..10).map(|x| protocol::MinedBlock { x, y: 64, z: 0, tool: protocol::WireItem::None }).collect(),
            ..Default::default()
        };
        for x in 10..20 {
            input.block_changes[x as usize] = edit(x);
        }
        rc.note_edit_uses((0..20).map(|x| (x >= 10).then(|| use_tag(x))).collect());
        rc.send_input(&input);
        let first = next_input(&*srv);
        assert_eq!(first.mined.len() + first.use_tags.len(), max as usize, "16 tags in all");
        assert_eq!(first.block_changes.len(), max as usize);
        for u in &first.use_tags {
            assert!(first.block_changes.iter().any(|b| b.x == u.x), "use tag {} beside its edit", u.x);
        }
        rc.send_input(&protocol::InputPacket::default());
        let second = next_input(&*srv);
        assert_eq!(second.use_tags.iter().map(|u| u.x).collect::<Vec<_>>(), (16..20).collect::<Vec<_>>());
        assert_eq!(second.block_changes.iter().map(|b| b.x).collect::<Vec<_>>(), (16..20).collect::<Vec<_>>());
    }

    /// C3c-1 — an edit made after a window op still waiting waits for the
    /// next input, so the op (sent after this one) reaches the server
    /// between the two uses it was made between.
    #[test]
    fn edits_made_after_a_waiting_op_wait_for_the_next_input() {
        let (srv, mut rc) = connected_client();
        let edit = |x| protocol::BlockChange::with_meta(x, 64, 0, 3, 0);
        rc.note_edit_stamps(vec![10, 30]);
        rc.note_order_cut(Some(20));
        send_uses(&mut rc, vec![(edit(1), Some(use_tag(1))), (edit(2), Some(use_tag(2)))]);
        let first = next_input(&*srv);
        assert_eq!(first.block_changes, vec![edit(1)]);
        assert_eq!(rc.first_carried_stamp(), Some(30), "the op (stamp 20) is due before the held edit");
        rc.send_input(&protocol::InputPacket::default());
        let second = next_input(&*srv);
        assert_eq!(second.block_changes, vec![edit(2)]);
        assert_eq!(second.use_tags, vec![use_tag(2)]);
    }

    #[test]
    fn the_input_carry_over_is_bounded_and_drops_the_oldest() {
        let (srv, mut rc) = connected_client();
        let n = 50_000;
        rc.send_input(&input_with(0..n));
        let first = next_input_xs(&*srv);
        assert_eq!(first[0], 0, "the oldest edits go out first");
        assert!(rc.input_carry_over.len() <= INPUT_CARRY_OVER_MAX_CHANGES);
        assert_eq!(rc.input_carry_over.len(), INPUT_CARRY_OVER_MAX_CHANGES, "full, not emptied");
        // What is left is the NEWEST edits, contiguous up to the last one made.
        let mut rest = Vec::new();
        for _ in 0..20 {
            rc.send_input(&protocol::InputPacket::default());
            rest.extend(next_input_xs(&*srv));
        }
        let kept = INPUT_CARRY_OVER_MAX_CHANGES as i32;
        assert_eq!(rest, (n - kept..n).collect::<Vec<_>>());
        assert!(rc.input_carry_over.is_empty());
    }

    #[test]
    fn roster_tracks_joined_and_left() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        // Server announces another player joined, carrying their npub.
        let ev = protocol::PlayerEventPacket {
            player_index: 5,
            event: protocol::PlayerEventType::Joined {
                name: "Builder".into(),
                npub: "npub1axoexample".into(),
            },
            window_event: 0,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::PlayerEvent, &ev));
        rc.poll();
        let entry = rc.roster().get(&5).expect("joined player in roster");
        assert_eq!(entry.handle, "Builder");
        assert_eq!(entry.npub, "npub1axoexample");

        // …and is removed when they leave.
        let left = protocol::PlayerEventPacket {
            player_index: 5,
            event: protocol::PlayerEventType::Left,
            window_event: 0,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::PlayerEvent, &left));
        rc.poll();
        assert!(rc.roster().get(&5).is_none(), "left player removed from roster");
    }

    /// A client transport whose link reports closed on demand.
    struct ClosingClient {
        inner: crate::transport::ChannelClientTransport,
        closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
        /// What the host said as it closed the link (a Keep's sentence), if anything.
        said: Option<String>,
        /// The host sent the disconnect itself (not a network error or a timeout).
        host_closed: bool,
    }
    impl ClientTransport for ClosingClient {
        fn send_to_server(&self, data: &[u8]) {
            self.inner.send_to_server(data)
        }
        fn try_recv_from_server(&self) -> Option<crate::transport::Packet> {
            self.inner.try_recv_from_server()
        }
        fn is_closed(&self) -> bool {
            self.closed.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn close_text(&self) -> Option<String> {
            self.said.clone()
        }
        fn host_closed_link(&self) -> bool {
            self.host_closed
        }
    }

    fn closing_client() -> (
        crate::transport::ChannelServerTransport,
        RemoteClient,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        closing_client_told(None)
    }

    /// As [`closing_client`], with the host saying `said` as it closes the link.
    fn closing_client_told(
        said: Option<&str>,
    ) -> (
        crate::transport::ChannelServerTransport,
        RemoteClient,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        let (srv, client) = channel_pair();
        let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rc = RemoteClient::from_transport(
            Box::new(ClosingClient {
                inner: client,
                closed: closed.clone(),
                said: said.map(String::from),
                host_closed: said.is_some(),
            }),
            build_join_request_guest("Me", 0),
            None,
        );
        (srv, rc, closed)
    }

    /// Why the session failed, if it did.
    fn failed_with(rc: &RemoteClient) -> Option<String> {
        match &rc.state {
            ConnectionState::Failed(why) => Some(why.clone()),
            _ => None,
        }
    }

    const KEEP_SAID: &str = "The world restarted; join again with the same code.";

    #[test]
    fn the_hosts_words_replace_the_generic_ones_in_the_world_and_while_the_join_is_pending() {
        // In the world.
        let (_srv, mut rc, closed) = closing_client_told(Some(KEEP_SAID));
        rc.state = ConnectionState::Connected { player_index: 1, seed: 7 };
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some(KEEP_SAID));

        // Connected, the join not yet accepted.
        let (_srv, mut rc, closed) = closing_client_told(Some(KEEP_SAID));
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some(KEEP_SAID));
        // The loading screen leaves with it.
        assert_eq!(join_gate(&rc.state, None, 0.0), JoinGate::Ended(KEEP_SAID.to_string()));
    }

    #[test]
    fn an_older_host_that_says_nothing_leaves_the_generic_words_as_before() {
        let (_srv, mut rc, closed) = closing_client_told(None);
        rc.state = ConnectionState::Connected { player_index: 1, seed: 7 };
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        rc.poll();
        assert!(matches!(&rc.state, ConnectionState::Failed(r) if r == HOST_CONNECTION_LOST));
    }

    /// A signed join whose challenge is with the signer, on a transport that closes on demand.
    fn closing_client_signing(
        said: Option<&str>,
        host_closed: bool,
    ) -> (
        crate::transport::ChannelServerTransport,
        RemoteClient,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::sync::mpsc::Sender<Result<SignedJoin, String>>,
    ) {
        let (srv, client) = channel_pair();
        let closed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let driver: SignDriverFn = Box::new(move |_nonce, _origin| rx);
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(ClosingClient { inner: client, closed: closed.clone(), said: said.map(String::from), host_closed }),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );
        let chal = protocol::ChallengePacket { nonce_hex: "b".repeat(64) };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        assert!(rc.awaiting_signer(), "the challenge is with the signer");
        (srv, rc, closed, tx)
    }

    #[test]
    fn a_link_the_host_closed_without_words_while_the_signer_is_awaited_says_the_signer_did_not_approve() {
        let (_srv, mut rc, closed, _tx) = closing_client_signing(None, true);
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some(SIGNER_DID_NOT_APPROVE), "not 'Couldn't reach the host'");
    }

    #[test]
    fn a_link_lost_to_the_network_or_a_timeout_while_the_signer_is_awaited_keeps_the_generic_words() {
        // The transport cannot say the host closed the link: the player's signer may be fine.
        let (_srv, mut rc, closed, _tx) = closing_client_signing(None, false);
        assert!(rc.awaiting_signer());
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some(HOST_UNREACHABLE));
    }

    fn refuse(srv: &crate::transport::ChannelServerTransport, reason: &str) {
        let reject = protocol::JoinRejectPacket { reason: reason.to_string() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinReject, &reject));
    }

    #[test]
    fn an_older_hosts_join_timed_out_while_the_signer_is_awaited_says_the_signer_did_not_approve() {
        let (srv, mut rc, _closed, _tx) = closing_client_signing(None, false);
        refuse(&srv, "Join timed out");
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some(SIGNER_DID_NOT_APPROVE));
    }

    #[test]
    fn a_join_timed_out_that_comes_as_the_close_text_while_the_signer_is_awaited_maps_the_same() {
        let (_srv, mut rc, closed, _tx) = closing_client_signing(Some("Join timed out"), true);
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some(SIGNER_DID_NOT_APPROVE));
    }

    #[test]
    fn join_timed_out_with_no_signer_awaited_and_any_other_refusal_are_shown_as_they_came() {
        // Not awaiting the signer (a guest join, or the request already sent): the host's words.
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
        assert!(!rc.awaiting_signer());
        refuse(&srv, "Join timed out");
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some("Join timed out"));

        // Awaiting the signer, but the host says something else: that is shown.
        let (srv, mut rc, _closed, _tx) = closing_client_signing(None, false);
        refuse(&srv, "This world is full.");
        assert!(rc.poll());
        assert_eq!(failed_with(&rc).as_deref(), Some("This world is full."));

        // Only the exact text maps.
        assert_eq!(host_refusal_text("Join timed out.".into(), true), "Join timed out.");
        assert_eq!(host_refusal_text("join timed out".into(), true), "join timed out");
        // And the current host's own sentence passes through unchanged.
        assert_eq!(host_refusal_text(SIGNER_DID_NOT_APPROVE.into(), true), SIGNER_DID_NOT_APPROVE);
    }

    #[test]
    fn the_hosts_words_win_over_the_signer_sentence() {
        let (_srv, mut rc, closed, _tx) = closing_client_signing(Some("The Keep is too busy to open this world right now; try again later."), true);
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        rc.poll();
        assert_eq!(
            failed_with(&rc).as_deref(),
            Some("The Keep is too busy to open this world right now; try again later.")
        );
    }

    #[test]
    fn a_link_that_closes_when_no_signer_is_awaited_still_says_unreachable() {
        // Not signing: a guest join, or the signed request already sent.
        let (_srv, mut rc, closed) = closing_client_told(None);
        assert!(!rc.awaiting_signer());
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        rc.poll();
        assert!(matches!(&rc.state, ConnectionState::Failed(r) if r == HOST_UNREACHABLE));
    }

    #[test]
    fn a_closed_link_after_joining_ends_the_session_as_host_lost() {
        // Review W3 S3: a host that quit or crashed left the joiner standing
        // in a frozen world forever.
        let (_srv, mut rc, closed) = closing_client();
        rc.state = ConnectionState::Connected { player_index: 1, seed: 7 };
        assert!(!rc.poll());
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(rc.poll());
        assert!(matches!(&rc.state, ConnectionState::Failed(r) if r == HOST_CONNECTION_LOST));
    }

    #[test]
    fn a_closed_link_while_connecting_says_the_host_was_unreachable() {
        let (_srv, mut rc, closed) = closing_client();
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        rc.poll();
        assert!(matches!(&rc.state, ConnectionState::Failed(r) if r == HOST_UNREACHABLE));
    }

    #[test]
    fn a_kick_reason_sent_before_the_close_wins() {
        let (srv, mut rc, closed) = closing_client();
        rc.state = ConnectionState::Connected { player_index: 1, seed: 7 };
        let reject = protocol::JoinRejectPacket {
            reason: "You were removed from this world by its operator.".to_string(),
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinReject, &reject));
        closed.store(true, std::sync::atomic::Ordering::Relaxed);
        rc.poll();
        assert!(
            matches!(&rc.state, ConnectionState::Failed(r) if r.starts_with("You were removed")),
            "the host's own reason is shown, not the generic one"
        );
    }

    #[test]
    fn receives_and_stores_a_server_pack_suggestion() {
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
        assert!(rc.pending_resource_pack.is_none(), "nothing pending before the packet");

        let suggest = protocol::ResourcePackSuggestPacket {
            name: "Server pack".into(),
            url: "https://server/pack.json".into(),
            sha256: "ab".into(),
            size_bytes: 12,
            required: true,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::ResourcePackSuggest, &suggest));
        rc.poll();

        let pending = rc.pending_resource_pack.as_ref().expect("suggestion stored");
        assert_eq!(pending.name, "Server pack");
        assert!(pending.required);
        assert_eq!(pending.url, "https://server/pack.json");
    }

    /// The 2026-12 security review (B2 path 1): the pack's name is the server's text, so the chat
    /// line names none of it, and a connection takes one suggestion only (no stream of lines).
    #[test]
    fn a_pack_suggestion_puts_no_host_text_in_chat() {
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Me", 0), None);
        let suggest = |name: &str, required: bool| protocol::ResourcePackSuggestPacket {
            name: name.into(),
            url: "https://server/pack.json".into(),
            sha256: "ab".into(),
            size_bytes: 12,
            required,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::ResourcePackSuggest, &suggest("hello <child> meet me", false)));
        rc.poll();
        let first = rc.pending_resource_pack.take().expect("the first suggestion is taken");
        for required in [false, true] {
            let line = crate::resource_pack::suggestion_line(required);
            for word in ["hello", "child", "meet"] {
                assert!(!line.contains(word), "{line:?} carries the server's {word:?}");
            }
        }
        assert!(!crate::resource_pack::suggestion_line(first.required).contains(&first.name));
        srv.send_to_client(&protocol::serialize_packet(PacketType::ResourcePackSuggest, &suggest("again", true)));
        rc.poll();
        assert!(rc.pending_resource_pack.is_none(), "a second suggestion on the connection is ignored");
    }

    #[test]
    fn receives_and_stores_an_operator_snapshot() {
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Op", 0), None);
        let json = r#"{"server_name":"X","players_cur":1}"#;
        let pkt = protocol::OperatorSnapshotPacket { snapshot_json: json.to_string() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::OperatorSnapshot, &pkt));
        rc.poll();
        assert_eq!(
            rc.pending_operator_snapshot_json.as_deref(),
            Some(json),
            "operator snapshot JSON stored for the game loop"
        );
    }

    /// Terrain T1 (v95) — a host world on a terrain generator this build
    /// lacks refuses the join; it never falls back to another generator.
    #[test]
    fn an_unknown_generator_refuses_the_join() {
        let mut accept = proofless_accept();
        assert_eq!(join_generator_refusal(&accept), None, "v2");
        accept.generator = 3;
        assert_eq!(join_generator_refusal(&accept), None, "v3");
        accept.generator = 99;
        let why = join_generator_refusal(&accept).expect("refused");
        assert!(why.contains("v99"), "{why}");
    }

    fn proofless_accept() -> protocol::JoinAcceptPacket {
        protocol::JoinAcceptPacket {
            player_index: 0,
            seed: 1,
            spawn_x: 0.0,
            spawn_y: 0.0,
            spawn_z: 0.0,
            world_time: 0,
            is_creative: false,
            play_mode: crate::play_mode::PlayMode::Survival,
            difficulty: "normal".into(),
            server_identity: None,
            exhibits: Vec::new(),
            world_rules: protocol::WorldRules::default(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            chunk_note_radius: 0,
            inventory_mode: crate::action_identity::InventoryMode::Mirror,
            action_session: [7; 16],
            action_life: 0,
            has_personal_state: false,
            generator: crate::biome::Generator::V2.version(),
        }
    }

    /// C3d shared containers — a Strict client's window configuration
    /// (auto-refill first), opens, container open, container click and
    /// container close each reserve ONE typed action, in the order made, and
    /// no legacy `WindowOp` is logged or sent.
    #[test]
    fn c3d_strict_window_entry_and_shared_container_send_only_reserved_actions() {
        use crate::protocol::WireWindowOp as Op;
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = protocol::JoinAcceptPacket { inventory_mode: crate::action_identity::InventoryMode::Strict, ..proofless_accept() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        while srv.try_recv_from_client().is_some() {}
        let registry = crate::block::BlockRegistry::new();
        let mut ui = crate::craft_ui::CraftingUi::new();
        let mut inv = crate::inventory::Inventory::new();
        inv.auto_refill = true;
        inv.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::STONE, 5)));
        let mut armour = [None; 4];
        ui.open_joined(&mut rc, None, &mut inv, &mut armour, &mut None, &registry).unwrap();
        assert!(ui.open);
        ui.close_joined(&mut rc, &mut inv, &mut armour, &mut None, &registry).unwrap();
        ui.open_container_joined(&mut rc, [1, 2, 3], &inv, &armour, &None).unwrap();
        let mut chest = crate::container_window::ContainerData::Chest(crate::chest::ChestData { slots: vec![None; 27], tier: Default::default() });
        let ctx = crate::window::ClickCtx::new(false, crate::window::Station::Player, glam::Vec3::ZERO, |_| crate::block::AIR).with_shared(true);
        let click = crate::container_window::ContainerClick::Deposit { slot: 0, all: true };
        let applied = ui.apply_container_click_joined(&mut rc, &mut inv, &mut armour, &mut None, chest.as_mut(), [1, 2, 3], &click, &ctx, &registry).unwrap();
        assert!(applied.result.ok() && inv.slot(0).is_none(), "the deposit was predicted");
        ui.close_container_joined(&mut rc, &mut inv, &mut armour, &mut None, &registry).unwrap();
        assert!(ui.ops.first_stamp().is_none(), "nothing logged for the legacy path");
        let mut seen = Vec::new();
        while let Some(pkt) = srv.try_recv_from_client() {
            match protocol::deserialize_header(&pkt) {
                Some((PacketType::Action, payload)) => {
                    let packet = crate::action_wire::ActionPacket::decode(payload).unwrap();
                    let crate::action_wire::ActionIntent::Window(op) = packet.intent else { panic!("a window action") };
                    seen.push((packet.action.seq, op.op));
                }
                Some((PacketType::WindowOp, _)) => panic!("a Strict client sent a legacy WindowOp"),
                _ => {}
            }
        }
        let ops: Vec<_> = seen.iter().map(|(_, op)| op.clone()).collect();
        assert_eq!(seen.iter().map(|(seq, _)| *seq).collect::<Vec<_>>(), (1..=6).collect::<Vec<u64>>(), "one order, no gaps");
        assert!(matches!(&ops[..], [
            Op::SetAutoRefill { on: true }, Op::OpenPlayer, Op::Click(crate::window::WindowClick::Close),
            Op::OpenContainer { cell: [1, 2, 3] }, Op::Container(crate::container_window::ContainerClick::Deposit { slot: 0, all: true }),
            Op::Click(crate::window::WindowClick::Close),
        ]), "{ops:?}");
    }

    /// C3d review M1 — the crafting close the Esc chain routes through
    /// (`GameState::close_crafting` → `close_joined`), on a Strict
    /// connection: after it, exactly one action is reserved in the journal,
    /// the grid has returned to the bag, the server receives exactly one
    /// typed `Action` (a Close click), and no legacy `WindowOp` is logged or
    /// sent. (It asserts the end state; that the reservation comes first is
    /// the code order in `CraftingUi::apply_joined_click` — run-2 review
    /// LOW-4.)
    #[test]
    fn c3d_strict_crafting_close_reserves_an_action_and_sends_no_legacy_window_op() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = protocol::JoinAcceptPacket { inventory_mode: crate::action_identity::InventoryMode::Strict, ..proofless_accept() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        while srv.try_recv_from_client().is_some() {}
        let mut ui = crate::craft_ui::CraftingUi::new();
        let mut inv = crate::inventory::Inventory::new();
        let mut armour = [None; 4];
        ui.open_player_crafting(&inv, &armour, &None);
        // Opening logs its own config op (typed window configuration is a
        // later C3d milestone); this test is about the close.
        let _ = ui.take_ops(&inv, &armour, &None);
        ui.grid[0][0] = Some(crate::item::ItemStack::new_block(crate::block::STONE, 3));
        let closed = ui.close_joined(&mut rc, &mut inv, &mut armour, &mut None, &crate::block::BlockRegistry::new()).unwrap();
        assert!(closed, "the close happened");
        assert_eq!(inv.slot(0).map(|s| s.count), Some(3), "the grid returned to the bag");
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1, "one action reserved for the close");
        assert!(ui.take_ops(&inv, &armour, &None).is_empty(), "no legacy window op is logged");
        let mut actions = 0;
        while let Some(pkt) = srv.try_recv_from_client() {
            match protocol::deserialize_header(&pkt) {
                Some((PacketType::Action, payload)) => {
                    let packet = crate::action_wire::ActionPacket::decode(payload).unwrap();
                    assert!(matches!(packet.intent, crate::action_wire::ActionIntent::Window(protocol::WindowOpPacket { op: protocol::WireWindowOp::Click(crate::window::WindowClick::Close), .. })));
                    assert_eq!(packet.action.seq, 1);
                    actions += 1;
                }
                Some((PacketType::WindowOp, _)) => panic!("a Strict close sent a legacy WindowOp"),
                _ => {}
            }
        }
        assert_eq!(actions, 1, "exactly one typed action reached the server");
    }

    /// Run 4 (run-3 review M1) — `JoinAccept` in one poll, the join's
    /// window sync in a later one: the flush sends no action (the
    /// session-start auto-refill setting waits) until the sync (event 1) is
    /// applied; then the setting goes, at that boundary.
    #[test]
    fn c3d_strict_session_start_auto_refill_waits_for_the_join_sync() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = protocol::JoinAcceptPacket { inventory_mode: crate::action_identity::InventoryMode::Strict, ..proofless_accept() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        while srv.try_recv_from_client().is_some() {}
        let mut ui = crate::craft_ui::CraftingUi::new();
        let inv = crate::inventory::Inventory::new();
        let armour = [None; 4];
        let actions = |srv: &crate::transport::ChannelServerTransport| {
            let mut out = Vec::new();
            while let Some(pkt) = srv.try_recv_from_client() {
                if let Some((PacketType::Action, payload)) = protocol::deserialize_header(&pkt) {
                    out.push(crate::action_wire::ActionPacket::decode(payload).unwrap());
                }
            }
            out
        };
        for _ in 0..3 { assert!(!flush_strict_window_ops(&mut rc, &mut ui, &inv, &armour, &None)); }
        assert!(actions(&srv).is_empty(), "nothing leaves before the join sync applies");
        rc.note_window_event(1);
        assert!(!flush_strict_window_ops(&mut rc, &mut ui, &inv, &armour, &None));
        let sent = actions(&srv);
        assert_eq!(sent.len(), 1, "the setting goes once the sync is applied");
        assert_eq!(sent[0].action.events_applied, 1, "at the sync's boundary");
        assert!(matches!(&sent[0].intent, crate::action_wire::ActionIntent::Window(op) if matches!(op.op, protocol::WireWindowOp::SetAutoRefill { .. })));
    }

    /// C3d run 4 — a Strict client that finds a legacy window op in its
    /// flush (here: the config op a non-joined open logs) never discards it
    /// silently: there is no whole-window resync request, so it leaves the
    /// world with a plain reason — a graceful `Disconnect`, the session
    /// ended with [`STRICT_STRAY_CHANGE_REASON`] — and sends no `WindowOp`.
    #[test]
    fn c3d_strict_client_leaves_with_a_reason_on_a_stray_legacy_window_op() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = protocol::JoinAcceptPacket { inventory_mode: crate::action_identity::InventoryMode::Strict, ..proofless_accept() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        while srv.try_recv_from_client().is_some() {}
        let mut ui = crate::craft_ui::CraftingUi::new();
        let inv = crate::inventory::Inventory::new();
        let armour = [None; 4];
        // Nothing stray: the flush stays.
        assert!(!flush_strict_window_ops(&mut rc, &mut ui, &inv, &armour, &None), "a clean flush stays");
        assert!(rc.is_connected());
        ui.open_player_crafting(&inv, &armour, &None);
        assert!(ui.ops.first_stamp().is_some(), "a legacy op is logged (the breach)");
        assert!(flush_strict_window_ops(&mut rc, &mut ui, &inv, &armour, &None), "the breach leaves");
        assert!(
            matches!(&rc.state, ConnectionState::Failed(reason) if reason == STRICT_STRAY_CHANGE_REASON),
            "the session ends with the plain reason"
        );
        assert_eq!(
            crate::world_exit::remote_session_end_reason(&rc).as_deref(),
            Some(STRICT_STRAY_CHANGE_REASON),
            "the world exit shows it"
        );
        let mut disconnects = 0;
        while let Some(pkt) = srv.try_recv_from_client() {
            match protocol::deserialize_header(&pkt) {
                Some((PacketType::Disconnect, _)) => disconnects += 1,
                Some((PacketType::WindowOp, _)) => panic!("a Strict client sent a legacy WindowOp"),
                _ => {}
            }
        }
        assert_eq!(disconnects, 1, "a graceful disconnect reached the server");
    }

    #[test]
    fn c3d_actual_receipt_poll_and_movement_ack_cannot_retire_before_world_and_events() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &proofless_accept()));
        rc.poll();
        let action = rc.reserve_action(crate::action_wire::ActionIntent::CancelledNoop, Box::new([]), Box::new([])).unwrap();
        rc.send_reserved_action(action).unwrap();
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1);
        let state = protocol::StateUpdatePacket {
            tick: 7, players: Vec::new(),
            block_changes: vec![protocol::BlockChange::with_meta(1, 1, 1, crate::block::STONE, 0)],
            world_time: 1000, last_acked_input: 999,
            entity_spawns: Vec::new(), entity_updates: Vec::new(), entity_despawns: Vec::new(),
            reserve_richness: 1.0, reserve_target_sats: 0, reserve_current_sats: 0,
            rain_ticks_left: 0, storm_ticks_left: 0, own_hunger: 0,
            block_views: Vec::new(), refused_uses: Vec::new(), attachment_changes: Vec::new(), own_riding: None, own_body: None, player_ropes: None,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &state));
        let receipt = crate::action_wire::ActionReceipt { action, fate: crate::action_identity::ActionFate::Refused, included_events: 4 };
        srv.send_to_client(&protocol::serialize_packet(PacketType::ActionReceipt, &receipt));
        rc.poll();
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1, "neither socket receipt nor movement ACK is application");
        let changes = std::mem::take(&mut rc.pending_block_changes);
        let chunks = std::mem::take(&mut rc.chunk_queue);
        let mut intake = crate::chunk_intake::ChunkIntake::default();
        let mut world = crate::world::World::new();
        let steps = intake.plan_deltas(chunks, &changes, 1);
        assert!(matches!(steps[0], crate::chunk_intake::Delta::Change(_)));
        for step in steps {
            match step {
                crate::chunk_intake::Delta::Change(change) => { world.apply_remote_block_change(&change); }
                crate::chunk_intake::Delta::ActionReceipt(receipt) => rc.apply_action_receipt(receipt),
                _ => panic!("unexpected world step"),
            }
        }
        assert_eq!(world.get_block(1, 1, 1), crate::block::STONE);
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1, "world applied but included window event4 has not");
        rc.note_window_event(3);
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1);
        rc.note_window_event(4);
        assert!(rc.action_journal.as_ref().unwrap().is_empty());
    }

    #[test]
    fn c3d_actual_recovery_poll_completes_pages_but_never_applies_the_fence() {
        use crate::action_wire::{BoundedList, RebasePage, RecoveryPacket};
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = protocol::JoinAcceptPacket { inventory_mode: crate::action_identity::InventoryMode::Strict, ..proofless_accept() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        let cut = crate::action_identity::RecoveryCut { session: accept.action_session, id: 1, epoch: 1, life: 0, through: 0 };
        let manifest = crate::rebase_assembly::RebaseManifest { cut, included_events: 0, parts: 1, encoded_bytes: 1 };
        for packet in [RecoveryPacket::Prepare(cut), RecoveryPacket::Begin(manifest), RecoveryPacket::Page(RebasePage { cut, index: 0, bytes: BoundedList::new(vec![1]).unwrap() }), RecoveryPacket::End(cut), RecoveryPacket::Fence(cut)] {
            srv.send_to_client(&protocol::serialize_packet(PacketType::Recovery, &packet));
        }
        rc.poll();
        assert!(rc.is_connected());
        assert!(!rc.recovery_assembly.as_ref().unwrap().ready(), "socket End/fence cannot activate");
        let mut intake = crate::chunk_intake::ChunkIntake::default();
        for step in intake.plan_deltas(std::mem::take(&mut rc.chunk_queue), &[], 1) {
            match step {
                crate::chunk_intake::Delta::RebaseFence(cut) => rc.apply_recovery_fence(cut),
                _ => panic!("unexpected world step"),
            }
        }
        assert!(rc.recovery_assembly.as_ref().unwrap().ready());
        // Still no Ack/retirement until canonical bundle installation succeeds.
        assert_eq!(rc.recovery_prepare, Some(cut));
    }

    /// C3d run 12 (survey §4.6) — a Mirror connection fails closed on any
    /// recovery carrier, even a cut its (Mirror) journal would accept.
    #[test]
    fn c3d_s1_mirror_client_fails_closed_on_recovery() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = proofless_accept();
        assert_eq!(accept.inventory_mode, crate::action_identity::InventoryMode::Mirror);
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        let cut = crate::action_identity::RecoveryCut { session: accept.action_session, id: 1, epoch: 1, life: 0, through: 0 };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Recovery, &crate::action_wire::RecoveryPacket::Prepare(cut)));
        rc.poll();
        assert!(matches!(rc.state, ConnectionState::Failed(_)), "Mirror fails closed on recovery");
        assert!(rc.recovery_prepare.is_none());
    }

    #[test]
    fn c3d_actual_dispatch_rejects_foreign_recovery_and_connection_mode_switch() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        let accept = proofless_accept();
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        rc.reserve_action(crate::action_wire::ActionIntent::CancelledNoop, Box::new([]), Box::new([])).unwrap();
        let foreign = crate::action_identity::RecoveryCut { session: [99; 16], id: 1, epoch: 1, life: 0, through: 0 };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Recovery, &crate::action_wire::RecoveryPacket::Prepare(foreign)));
        rc.poll();
        assert!(matches!(rc.state, ConnectionState::Failed(_)));
        assert!(rc.recovery_prepare.is_none());
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1);
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        rc.reserve_action(crate::action_wire::ActionIntent::CancelledNoop, Box::new([]), Box::new([])).unwrap();
        let changed = protocol::JoinAcceptPacket { inventory_mode: crate::action_identity::InventoryMode::Strict, ..accept };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &changed));
        rc.poll();
        assert!(matches!(rc.state, ConnectionState::Failed(_)));
        assert_eq!(rc.inventory_mode, crate::action_identity::InventoryMode::Mirror);
        assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1);
    }

    #[test]
    fn c3d_actual_dispatch_ignores_only_known_retired_duplicate_receipts() {
        use crate::action_identity::ActionFate;
        use crate::action_wire::{ActionIntent, ActionReceipt};
        for conflict in [false, true] {
            let (srv, client) = channel_pair();
            let mut rc = RemoteClient::from_transport(Box::new(client), build_join_request("Player", 0, None), None);
            srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &proofless_accept()));
            rc.poll();
            let mut allocated = Vec::new();
            for _ in 0..4 { allocated.push(rc.reserve_action(ActionIntent::CancelledNoop, Box::new([]), Box::new([])).unwrap()); }
            let current = ActionReceipt { action: allocated[2], fate: ActionFate::Accepted, included_events: 3 };
            srv.send_to_client(&protocol::serialize_packet(PacketType::ActionReceipt, &current));
            rc.poll();
            rc.note_window_event(3);
            let crate::chunk_intake::StreamItem::ActionReceipt(receipt) = std::mem::take(&mut rc.chunk_queue).pop().unwrap().1 else { panic!("receipt stream marker") };
            rc.apply_action_receipt(receipt);
            assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1);
            let duplicate = ActionReceipt { action: allocated[1], fate: ActionFate::Accepted, included_events: if conflict { 4 } else { 2 } };
            srv.send_to_client(&protocol::serialize_packet(PacketType::ActionReceipt, &duplicate));
            rc.poll();
            let crate::chunk_intake::StreamItem::ActionReceipt(receipt) = std::mem::take(&mut rc.chunk_queue).pop().unwrap().1 else { panic!("receipt stream marker") };
            rc.apply_action_receipt(receipt);
            assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1, "duplicate or conflict cannot free the surviving suffix");
            if conflict { assert!(matches!(rc.state, ConnectionState::Failed(_))); }
            else {
                assert!(rc.is_connected(), "a harmless retired receipt cannot end the session");
                let foreign = ActionReceipt { action: crate::action_identity::ActionHeader { session: [99; 16], ..duplicate.action }, ..duplicate };
                srv.send_to_client(&protocol::serialize_packet(PacketType::ActionReceipt, &foreign));
                rc.poll();
                let crate::chunk_intake::StreamItem::ActionReceipt(receipt) = std::mem::take(&mut rc.chunk_queue).pop().unwrap().1 else { panic!("receipt stream marker") };
                rc.apply_action_receipt(receipt);
                assert!(matches!(rc.state, ConnectionState::Failed(_)));
                assert_eq!(rc.action_journal.as_ref().unwrap().len(), 1);
            }
        }
    }

    fn flat_sand_rules() -> protocol::WorldRules {
        protocol::WorldRules {
            world_type: "flat".into(),
            ground: "sand".into(),
            mobs_enabled: false,
            keep_inventory: true,
            ..protocol::WorldRules::default()
        }
    }

    #[test]
    fn join_accept_queues_the_hosts_world_for_the_loader() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        let mut acc = proofless_accept();
        acc.seed = 4242;
        acc.spawn_x = 100.5;
        acc.spawn_y = 41.0;
        acc.spawn_z = -7.5;
        acc.world_rules = flat_sand_rules();
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &acc));
        rc.poll();
        assert_eq!(
            rc.pending_joined_world,
            Some(JoinedWorld {
                seed: 4242,
                rules: flat_sand_rules(),
                worldgen_version: crate::world::worldgen_fingerprint(),
                generator: crate::biome::Generator::V2,
                spawn: Some(glam::Vec3::new(100.5, 41.0, -7.5)),
                chunk_note_radius: 0,
            })
        );
    }

    #[test]
    fn joined_world_meta_is_built_from_the_accept() {
        let mut acc = proofless_accept();
        acc.seed = 99;
        acc.world_rules = flat_sand_rules();
        let meta = JoinedWorld::from_accept(&acc).to_meta();
        assert_eq!(meta.seed, 99, "the host's seed, not a random one");
        assert_eq!(meta.world_type, "flat");
        assert_eq!(meta.ground, "sand");
        assert!(!meta.mobs_enabled);
        assert!(meta.keep_inventory);
        assert!(meta.pop_secret.is_some(), "a blank meta never needs saving back");
    }

    #[test]
    fn a_non_finite_join_spawn_is_dropped() {
        let mut acc = proofless_accept();
        acc.spawn_y = f32::NAN;
        assert_eq!(JoinedWorld::from_accept(&acc).spawn, None);
        acc.spawn_y = f32::INFINITY;
        assert_eq!(JoinedWorld::from_accept(&acc).spawn, None);
    }

    fn accept_at(x: f32, y: f32, z: f32) -> protocol::JoinAcceptPacket {
        let mut acc = proofless_accept();
        acc.spawn_x = x;
        acc.spawn_y = y;
        acc.spawn_z = z;
        acc
    }

    #[test]
    fn a_spawn_inside_the_range_is_not_refused() {
        for (x, y, z) in [
            (0.0, 64.0, 0.0),
            (MAX_JOIN_SPAWN_HORIZONTAL, MIN_JOIN_SPAWN_Y, -MAX_JOIN_SPAWN_HORIZONTAL),
            (-MAX_JOIN_SPAWN_HORIZONTAL, MAX_JOIN_SPAWN_Y, MAX_JOIN_SPAWN_HORIZONTAL),
        ] {
            assert_eq!(join_spawn_refusal(&accept_at(x, y, z)), None, "({x}, {y}, {z})");
        }
    }

    #[test]
    fn a_huge_but_finite_spawn_is_refused() {
        for (x, y, z) in [
            (1.0e10, 64.0, 0.0),
            (0.0, 64.0, -1.0e10),
            (MAX_JOIN_SPAWN_HORIZONTAL + 100.0, 64.0, 0.0),
            (0.0, MAX_JOIN_SPAWN_Y + 1.0, 0.0),
            (0.0, MIN_JOIN_SPAWN_Y - 1.0, 0.0),
            (0.0, 1.0e9, 0.0),
            (f32::MAX, f32::MAX, f32::MAX),
        ] {
            assert_eq!(
                join_spawn_refusal(&accept_at(x, y, z)),
                Some(HOST_BAD_SPAWN),
                "({x}, {y}, {z})"
            );
        }
    }

    /// Non-finite spawns keep their old treatment (dropped, not refused): see
    /// `a_non_finite_join_spawn_is_dropped`.
    #[test]
    fn a_non_finite_spawn_is_not_a_range_refusal() {
        assert_eq!(join_spawn_refusal(&accept_at(f32::NAN, 64.0, 0.0)), None);
        assert_eq!(join_spawn_refusal(&accept_at(0.0, f32::INFINITY, 0.0)), None);
    }

    /// End to end through `poll`: a hostile host's out-of-range spawn refuses
    /// the join with a readable reason and queues nothing for the loader.
    #[test]
    fn join_accept_with_an_out_of_range_spawn_refuses_the_join() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        srv.send_to_client(&protocol::serialize_packet(
            PacketType::JoinAccept,
            &accept_at(2.0e9, 64.0, 0.0),
        ));
        assert!(rc.poll());
        assert!(
            matches!(&rc.state, ConnectionState::Failed(reason) if reason == HOST_BAD_SPAWN),
            "the join is refused with the readable reason"
        );
        assert_eq!(rc.pending_joined_world, None, "nothing reaches the world loader");
        assert_eq!(rc.spawn_pos, None);
        assert_eq!(
            join_gate(&rc.state, rc.pending_joined_world.take(), 0.0),
            JoinGate::Ended(HOST_BAD_SPAWN.to_string()),
            "the loading screen leaves with the readable reason"
        );
    }

    #[test]
    fn worldgen_mismatch_notice_only_for_another_version() {
        let mut acc = proofless_accept();
        assert_eq!(JoinedWorld::from_accept(&acc).worldgen_mismatch_notice(), None);
        acc.worldgen_version = crate::world::worldgen_fingerprint() ^ 1;
        assert_eq!(
            JoinedWorld::from_accept(&acc).worldgen_mismatch_notice(),
            Some(WORLDGEN_MISMATCH_NOTICE)
        );
    }

    #[test]
    fn join_gate_waits_then_builds_then_times_out() {
        let world = JoinedWorld::from_accept(&proofless_accept());
        assert_eq!(join_gate(&ConnectionState::Connecting, None, 1.0), JoinGate::Waiting);
        assert_eq!(
            join_gate(&ConnectionState::Connected { player_index: 1, seed: 1 }, Some(world.clone()), 1.0),
            JoinGate::Ready(world.clone())
        );
        assert_eq!(
            join_gate(&ConnectionState::Connecting, None, JOIN_ACCEPT_TIMEOUT_SECS),
            JoinGate::Ended(HOST_NO_ANSWER.to_string())
        );
        // A late JoinAccept still wins over the clock.
        assert_eq!(
            join_gate(&ConnectionState::Connecting, Some(world.clone()), 500.0),
            JoinGate::Ready(world)
        );
    }

    #[test]
    fn join_gate_ends_on_a_refusal_or_a_lost_link() {
        assert_eq!(
            join_gate(&ConnectionState::Failed("Sign-in required".into()), None, 0.0),
            JoinGate::Ended("Sign-in required".into())
        );
        assert_eq!(
            join_gate(&ConnectionState::Disconnected, None, 0.0),
            JoinGate::Ended(HOST_CONNECTION_LOST.to_string())
        );
    }

    /// C1 — a client that pinned an operator (`#op=`) must refuse a server that
    /// offers no identity proof. Native only (verification needs the nostr crate).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pinned_client_refuses_join_without_proof() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Pinned", 0),
            Some("npub1pinnedoperatorexample".to_string()),
        );
        srv.send_to_client(&protocol::serialize_packet(
            PacketType::JoinAccept,
            &proofless_accept(),
        ));
        rc.poll();
        assert!(
            matches!(rc.state, ConnectionState::Failed(_)),
            "pinned client must refuse an unproven server"
        );
    }

    /// An anonymous (no `#op=`) client still joins a proofless server exactly as
    /// before — the default zero-config path is unchanged.
    #[test]
    fn unpinned_client_accepts_proofless_join() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Anon", 0),
            None,
        );
        srv.send_to_client(&protocol::serialize_packet(
            PacketType::JoinAccept,
            &proofless_accept(),
        ));
        rc.poll();
        assert!(
            matches!(rc.state, ConnectionState::Connected { .. }),
            "anonymous join must be unaffected"
        );
    }

    #[test]
    fn authed_join_refuses_to_sign_a_non_nonce_challenge() {
        let (srv, client) = channel_pair();
        let called = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let called_d = called.clone();
        let driver: SignDriverFn = Box::new(move |_n, _o| {
            called_d.store(true, std::sync::atomic::Ordering::SeqCst);
            std::sync::mpsc::channel().1
        });
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(client),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );
        // e.g. a website CSRF token a malicious host wants signed.
        let chal = protocol::ChallengePacket { nonce_hex: "site-csrf-token".into() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst), "bunker must not be asked");
        assert!(matches!(rc.state, ConnectionState::Failed(_)));
        assert!(read_join_request(&srv).is_none());
    }

    #[test]
    fn authed_join_fails_cleanly_when_signer_errors() {
        let (srv, client) = channel_pair();
        let driver: SignDriverFn = Box::new(|_nonce, _origin| {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(Err("bunker offline".to_string())).unwrap();
            rx
        });
        let mut rc = RemoteClient::from_transport_authed(
            Box::new(client),
            build_join_request_guest("Builder", 0),
            driver,
            None,
        );
        let chal = protocol::ChallengePacket {
            nonce_hex: "b".repeat(64),
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::Challenge, &chal));
        rc.poll();
        rc.poll();

        assert!(matches!(rc.state, ConnectionState::Failed(_)), "signer error → Failed");
        assert!(read_join_request(&srv).is_none(), "no JoinRequest on signer failure");
    }

    // ── MP-A3: death + respawn are server-held ───────────────────────────────

    fn joined_as(index: u32) -> (crate::transport::ChannelServerTransport, RemoteClient) {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        let accept = protocol::JoinAcceptPacket { player_index: index, ..proofless_accept() };
        srv.send_to_client(&protocol::serialize_packet(PacketType::JoinAccept, &accept));
        rc.poll();
        assert!(rc.is_connected());
        while srv.try_recv_from_client().is_some() {}
        (srv, rc)
    }

    fn life_event(srv: &dyn ServerTransport, index: u32, event: protocol::PlayerEventType) {
        // C3a-fix-1 — an armour wear is window event 6.
        let window_event = if matches!(event, protocol::PlayerEventType::ArmourWorn { .. }) { 6 } else { 0 };
        let ev = protocol::PlayerEventPacket { player_index: index, event, window_event };
        srv.send_to_client(&protocol::serialize_packet(PacketType::PlayerEvent, &ev));
    }

    #[test]
    fn own_death_and_respawn_events_are_queued_for_the_game_loop() {
        let (srv, mut rc) = joined_as(3);
        life_event(&srv, 3, protocol::PlayerEventType::Died);
        // Someone else's death is theirs to show, not ours to act on.
        life_event(&srv, 4, protocol::PlayerEventType::Died);
        life_event(&srv, 3, protocol::PlayerEventType::Respawned { x: 1.5, y: 70.0, z: -2.5, respawns: 1 });
        rc.poll();
        assert_eq!(
            std::mem::take(&mut rc.pending_life_events),
            vec![
                OwnLifeEvent::Died(crate::survival::DamageCause::Generic, None),
                OwnLifeEvent::Respawned { at: glam::Vec3::new(1.5, 70.0, -2.5), respawns: 1 },
            ]
        );
    }

    /// MP-D2b — the server names the cause, and the hits it landed wear our
    /// armour; another player's events are not ours.
    #[test]
    fn a_died_of_names_the_cause_and_armour_wear_is_ours_alone() {
        let (srv, mut rc) = joined_as(3);
        life_event(&srv, 3, protocol::PlayerEventType::ArmourWorn { hits: 2 });
        life_event(&srv, 4, protocol::PlayerEventType::ArmourWorn { hits: 5 });
        life_event(
            &srv,
            3,
            protocol::PlayerEventType::DiedOf {
                cause: protocol::WireDamageCause::Mob(protocol::EntityKind::Brigand),
                kept_at_hearth: false,
            },
        );
        rc.poll();
        assert_eq!(
            std::mem::take(&mut rc.pending_life_events),
            vec![
                OwnLifeEvent::ArmourWorn(2, 6),
                OwnLifeEvent::Died(crate::survival::DamageCause::Mob(crate::mob::MobType::Brigand), Some(false)),
            ]
        );
    }

    /// Review D2a-verify N1 — a `Died` that arrives while our `Respawn` is
    /// unanswered is about the life we already left (the server sent it
    /// before it handled the Respawn, and the stream is ordered): ignored, or
    /// it would kill the respawned client a second time. A death after the
    /// server's `Respawned` is a new one, and is taken.
    #[test]
    fn a_stale_died_before_respawned_is_ignored_and_a_new_death_after_it_is_not() {
        let (srv, mut rc) = joined_as(1);
        life_event(&srv, 1, protocol::PlayerEventType::Died);
        rc.poll();
        assert_eq!(std::mem::take(&mut rc.pending_life_events).len(), 1, "the real death");
        // The death screen's Respawn goes out; the echo of the death we
        // already took arrives before the server's answer.
        rc.send_respawn();
        life_event(&srv, 1, protocol::PlayerEventType::DiedOf { cause: protocol::WireDamageCause::Fall, kept_at_hearth: false });
        rc.poll();
        assert!(rc.pending_life_events.is_empty(), "a stale Died is dropped");
        // The answer, then a genuine new death.
        life_event(&srv, 1, protocol::PlayerEventType::Respawned { x: 0.5, y: 70.0, z: 0.5, respawns: 1 });
        life_event(&srv, 1, protocol::PlayerEventType::DiedOf { cause: protocol::WireDamageCause::Lava, kept_at_hearth: true });
        rc.poll();
        assert_eq!(
            std::mem::take(&mut rc.pending_life_events),
            vec![
                OwnLifeEvent::Respawned { at: glam::Vec3::new(0.5, 70.0, 0.5), respawns: 1 },
                OwnLifeEvent::Died(crate::survival::DamageCause::Lava, Some(true)),
            ]
        );
    }

    /// MP-D2b — outcomes and kill events are queued for the game loop.
    #[test]
    fn outcomes_and_kills_are_queued_for_the_game_loop() {
        let (srv, mut rc) = joined_as(0);
        let out = protocol::InteractOutcomePacket {
            seq: 4,
            entity: 9,
            kind: Some(protocol::InteractKind::Milk),
            accepted: true,
            consume_held: 1,
            note: 2,
            window_event: 3,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::InteractOutcome, &out));
        let kill = protocol::KillEventPacket {
            victim: protocol::EntityKind::Cow,
            reason: protocol::kill_reason::LAST_HIT,
            x: 1.0,
            y: 64.0,
            z: 2.0,
            victim_flags: 0,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::KillEvent, &kill));
        // C2a — an item action's answer joins the same queue, in order.
        let item = protocol::ItemActionOutcomePacket { seq: 5, accepted: false, consume_held: 0, note: 3, window_event: 0, wear_held: false, bite_after: 0 };
        srv.send_to_client(&protocol::serialize_packet(PacketType::ItemActionOutcome, &item));
        rc.poll();
        assert_eq!(
            std::mem::take(&mut rc.pending_outcomes),
            vec![RequestOutcome::Interact(out), RequestOutcome::Item(item)]
        );
        assert_eq!(std::mem::take(&mut rc.pending_kills), vec![kill]);
    }

    #[test]
    fn a_respawned_event_with_a_non_finite_position_is_dropped() {
        let (srv, mut rc) = joined_as(0);
        life_event(&srv, 0, protocol::PlayerEventType::Respawned { x: f32::NAN, y: 0.0, z: 0.0, respawns: 1 });
        rc.poll();
        assert!(rc.pending_life_events.is_empty());
    }

    #[test]
    fn send_respawn_asks_the_server_once_joined() {
        let (srv, client) = channel_pair();
        let mut rc = RemoteClient::from_transport(
            Box::new(client),
            build_join_request_guest("Me", 0),
            None,
        );
        while srv.try_recv_from_client().is_some() {}
        rc.send_respawn();
        assert!(srv.try_recv_from_client().is_none(), "nothing before the join completes");

        let (srv, mut rc) = joined_as(2);
        rc.send_respawn();
        let pkt = srv.try_recv_from_client().expect("a Respawn request");
        let (ptype, _) = protocol::deserialize_header(&pkt).unwrap();
        assert_eq!(ptype, PacketType::Respawn);
    }

    /// Respawn requests the server has been sent since the last call.
    fn respawn_requests_seen(srv: &crate::transport::ChannelServerTransport) -> usize {
        let mut n = 0;
        while let Some(pkt) = srv.try_recv_from_client() {
            if protocol::deserialize_header(&pkt).is_some_and(|(t, _)| t == PacketType::Respawn) {
                n += 1;
            }
        }
        n
    }

    fn input_ticks(rc: &mut RemoteClient, n: u32) {
        for _ in 0..n {
            rc.send_input(&protocol::InputPacket::default());
        }
    }

    #[test]
    fn a_respawn_request_is_resent_every_20_ticks_until_the_server_answers() {
        // The server drops everything past a client's 10th packet in a tick,
        // and a lost Respawn would leave the joiner walking about its own
        // respawned body while the server holds it dead for good.
        let (srv, mut rc) = joined_as(2);
        rc.send_respawn();
        assert_eq!(respawn_requests_seen(&srv), 1, "sent at once");

        input_ticks(&mut rc, 19);
        assert_eq!(respawn_requests_seen(&srv), 0, "not before the 20th tick");
        input_ticks(&mut rc, 1);
        assert_eq!(respawn_requests_seen(&srv), 1, "re-sent on the 20th");
        input_ticks(&mut rc, 40);
        assert_eq!(respawn_requests_seen(&srv), 2, "and every 20 after");

        // Someone else's respawn is not the answer.
        life_event(&srv, 5, protocol::PlayerEventType::Respawned { x: 0.5, y: 70.0, z: 0.5, respawns: 1 });
        rc.poll();
        input_ticks(&mut rc, 20);
        assert_eq!(respawn_requests_seen(&srv), 1, "still asking");

        // Ours is.
        life_event(&srv, 2, protocol::PlayerEventType::Respawned { x: 0.5, y: 70.0, z: 0.5, respawns: 1 });
        rc.poll();
        input_ticks(&mut rc, 60);
        assert_eq!(respawn_requests_seen(&srv), 0, "answered — no more requests");
    }

    #[test]
    fn the_respawn_resend_stops_on_disconnect() {
        let (srv, mut rc) = joined_as(1);
        rc.send_respawn();
        assert_eq!(respawn_requests_seen(&srv), 1);
        rc.disconnect();
        input_ticks(&mut rc, 60);
        assert_eq!(respawn_requests_seen(&srv), 0, "a disconnected client asks nothing");
    }

    #[test]
    fn a_new_death_cancels_a_pending_respawn_resend() {
        // Respawned, then died again before the answer came: a late resend
        // would respawn the body out from under the new death screen.
        let (srv, mut rc) = joined_as(1);
        rc.send_respawn();
        assert_eq!(respawn_requests_seen(&srv), 1);
        rc.cancel_respawn_resend();
        input_ticks(&mut rc, 60);
        assert_eq!(respawn_requests_seen(&srv), 0);
    }

    #[test]
    fn a_respawned_event_outside_the_world_is_dropped_like_a_bad_join_spawn() {
        // The same range the JoinAccept spawn is held to: a hostile host could
        // otherwise teleport us anywhere finite and overflow the chunk maths.
        for (x, y, z) in [
            (1.0e9, 70.0, 0.5),
            (0.5, 70.0, -1.0e9),
            (0.5, -10_000.0, 0.5),
            (0.5, 1.0e6, 0.5),
        ] {
            let (srv, mut rc) = joined_as(0);
            life_event(&srv, 0, protocol::PlayerEventType::Respawned { x, y, z, respawns: 1 });
            rc.poll();
            assert!(
                rc.pending_life_events.is_empty(),
                "({x}, {y}, {z}) is outside the world and must not be queued"
            );
        }
        let (srv, mut rc) = joined_as(0);
        life_event(&srv, 0, protocol::PlayerEventType::Respawned { x: 25.5, y: 64.0, z: -40.5, respawns: 1 });
        rc.poll();
        assert_eq!(
            rc.pending_life_events,
            vec![OwnLifeEvent::Respawned { at: glam::Vec3::new(25.5, 64.0, -40.5), respawns: 1 }],
            "an ordinary respawn still goes through"
        );
    }

    // ── B2a: pushed chunks ──────────────────────────────────────────────

    fn chunk_pkt(cx: i32) -> Vec<u8> {
        let p = protocol::ChunkDataPacket {
            cx,
            cy: 0,
            cz: 0,
            compressed_blocks: vec![1],
            meta: Vec::new(),
            entities: Vec::new(),
            attachments: Vec::new(),
        };
        protocol::serialize_packet(PacketType::ChunkData, &p)
    }

    #[test]
    fn every_pushed_chunk_is_queued_in_line_with_the_block_changes() {
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Guest", 0), None);
        let state = |xs: &[i32]| protocol::StateUpdatePacket {
            tick: 1,
            players: Vec::new(),
            block_changes: xs.iter().map(|&x| protocol::BlockChange::with_meta(x, 0, 0, 1, 0)).collect(),
            world_time: 0,
            last_acked_input: 0,
            entity_spawns: Vec::new(),
            entity_updates: Vec::new(),
            entity_despawns: Vec::new(),
            reserve_richness: 1.0,
            reserve_target_sats: 0,
            reserve_current_sats: 0,
            rain_ticks_left: 0,
            storm_ticks_left: 0,
            own_hunger: 0,
            block_views: Vec::new(),
            refused_uses: Vec::new(),
            attachment_changes: Vec::new(),
            own_riding: None,
            own_body: None,
            player_ropes: None,
        };
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &state(&[1, 2])));
        // More than the old 256-packet cap, which dropped the rest silently.
        for cx in 0..300 {
            srv.send_to_client(&chunk_pkt(cx));
        }
        srv.send_to_client(&protocol::serialize_packet(PacketType::StateUpdate, &state(&[3])));
        rc.poll();
        assert_eq!(rc.chunk_queue.len(), 300, "nothing dropped");
        assert!(rc.chunk_queue.iter().all(|(before, _)| *before == 2), "each after the first two changes");
        assert_eq!(rc.pending_block_changes.len(), 3);
        assert!(!matches!(rc.state, ConnectionState::Failed(_)));
    }

    #[test]
    fn a_column_local_note_is_queued_in_line_with_the_pushes() {
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Guest", 0), None);
        srv.send_to_client(&chunk_pkt(1));
        srv.send_to_client(&crate::chunk_push::build_local_note((5, -6), 0xABCD));
        srv.send_to_client(&chunk_pkt(2));
        rc.poll();
        let shape: Vec<String> = rc
            .chunk_queue
            .iter()
            .map(|(_, item)| match item {
                crate::chunk_intake::StreamItem::Chunk(p) => format!("C{}", p.cx),
                crate::chunk_intake::StreamItem::Local((x, z), hash) => format!("L{x},{z}#{hash:x}"),
                crate::chunk_intake::StreamItem::View(v) => format!("V{}", v.cell[0]),
                crate::chunk_intake::StreamItem::Attachment(a) => format!("A{}", a.x),
                crate::chunk_intake::StreamItem::RebaseFence(_) => "F".into(),
                crate::chunk_intake::StreamItem::ActionReceipt(_) => "R".into(),
                crate::chunk_intake::StreamItem::PackResult(_) => "P".into(),
                crate::chunk_intake::StreamItem::QuestResult(_) => "Q".into(),
            })
            .collect();
        assert_eq!(shape, ["C1", "L5,-6#abcd", "C2"]);
    }

    #[test]
    fn a_column_local_note_that_does_not_decode_ends_the_session() {
        // B2b review LOW-1: its column is unknown, so it could only leave the
        // joiner waiting on a column for good.
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Guest", 0), None);
        srv.send_to_client(&chunk_pkt(1));
        srv.send_to_client(&[PacketType::ColumnLocal as u8, 1, 2, 3]);
        assert!(rc.poll());
        assert!(
            matches!(&rc.state, ConnectionState::Failed(why) if why == HOST_BAD_WORLD_DATA),
            "the session ends with a reason"
        );
    }

    /// OC (v88, A6) — an `InventorySync` whose owed list the bounded
    /// deserializer refuses ends the session (never applied, never silently
    /// skipped); a valid one is queued.
    #[test]
    fn an_inventory_sync_that_does_not_decode_ends_the_session() {
        let one = |d: u16| protocol::WireStack {
            item_kind: protocol::item_kind::TOOL,
            item_id: 2,
            count: 1,
            full_item: protocol::WireItem::Tool { tool_type: 0, material: 2, durability: d },
        };
        let sync = |owed: Vec<(protocol::WireStack, u32)>| {
            protocol::serialize_packet(
                PacketType::InventorySync,
                &protocol::InventorySyncPacket { window_event: 1, slots: Vec::new(), owed, station: None, locks: 0 },
            )
        };
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Guest", 0), None);
        srv.send_to_client(&sync(vec![(one(9), 3)]));
        assert!(rc.poll());
        assert!(matches!(rc.pending_outcomes.as_slice(), [RequestOutcome::Sync(_)]), "a valid sync is queued");
        assert!(!matches!(rc.state, ConnectionState::Failed(_)));
        for bad in [(1..=257).map(|d| (one(d), 1)).collect::<Vec<_>>(), vec![(one(1), 0)]] {
            let (srv, client) = channel_pair();
            let mut rc =
                RemoteClient::from_transport(Box::new(client), build_join_request_guest("Guest", 0), None);
            srv.send_to_client(&sync(bad));
            assert!(rc.poll());
            assert!(rc.pending_outcomes.is_empty(), "nothing to apply");
            assert!(
                matches!(&rc.state, ConnectionState::Failed(why) if why == HOST_BAD_WORLD_DATA),
                "the session ends with a reason"
            );
        }
    }

    #[test]
    fn a_server_past_any_credit_window_ends_the_session_loudly() {
        let (srv, client) = channel_pair();
        let mut rc =
            RemoteClient::from_transport(Box::new(client), build_join_request_guest("Guest", 0), None);
        for cx in 0..=MAX_QUEUED_CHUNK_PACKETS as i32 {
            srv.send_to_client(&chunk_pkt(cx));
        }
        rc.poll();
        assert_eq!(rc.chunk_queue.len(), MAX_QUEUED_CHUNK_PACKETS, "what was taken in is kept");
        assert!(
            matches!(&rc.state, ConnectionState::Failed(why) if why.contains("more world data")),
            "the session ends with a reason instead of losing part of the world"
        );
    }

    // ── C3b-fix-b: one send order, numbered carriers never dropped ─────────

    fn drop_request(seq: u32) -> Request {
        Request::Item(protocol::ItemActionPacket {
            seq,
            action: protocol::ItemAction::Drop {
                hotbar_slot: 0,
                held_kind: 0,
                held_id: 0,
                held_full: protocol::WireItem::None,
            },
            events_applied: 0, hand: crate::hands::Hand::Main })
    }

    /// The packet types the server end holds, in the order they were sent.
    fn packet_types(srv: &dyn ServerTransport) -> Vec<PacketType> {
        std::iter::from_fn(|| srv.try_recv_from_client())
            .map(|pkt| protocol::deserialize_header(&pkt).expect("a packet").0)
            .collect()
    }

    /// B-M1 — a request made while edits were unsent is held, and goes right
    /// after the input that carries them: the server reads the placement,
    /// then the Q-drop.
    #[test]
    fn a_request_behind_unsent_edits_goes_out_after_the_input_carrying_them() {
        let (srv, mut rc) = connected_client();
        rc.queue_request(10, drop_request(0));
        assert!(rc.has_queued_requests());
        assert!(packet_types(&*srv).is_empty(), "queued, not sent");
        rc.send_input(&input_with([1, 2]));
        // The edits all went, so the request follows at once.
        let due = rc.take_queued_requests();
        assert_eq!(due.iter().map(|(stamp, _)| *stamp).collect::<Vec<_>>(), vec![10]);
        for (_, request) in due {
            rc.send_request(request);
        }
        assert_eq!(packet_types(&*srv), vec![PacketType::ClientInput, PacketType::ItemAction]);
        assert!(!rc.has_queued_requests());
    }

    /// B-L2 / C3b-fix-d (A-L3) — edits waiting in the carry-over keep their
    /// own stamps, and the first of them is the cut: a request made after it
    /// waits for the input that carries it, and is released once every edit
    /// made before it has gone.
    #[test]
    fn the_carry_over_keeps_each_edits_stamp_and_holds_requests_made_after_the_first_waiting() {
        let (srv, mut rc) = connected_client();
        assert_eq!(rc.first_carried_stamp(), None);
        // A burst stamped 1..=10_000, too big for one packet.
        rc.note_edit_stamps((1..=10_000).collect());
        rc.send_input(&input_with(0..10_000));
        let sent = 10_000 - rc.input_carry_over.len() as u64;
        let cut = rc.first_carried_stamp().expect("the burst was trimmed");
        assert_eq!(cut, sent + 1, "the first WAITING edit's own stamp, not the burst's first");
        rc.queue_request(10_001, drop_request(0));
        // A later input's own edit goes behind the burst; the cut moves on
        // with the burst's edits as they go.
        rc.note_edit_stamps(vec![10_002]);
        rc.send_input(&input_with([50_000]));
        let next = rc.first_carried_stamp().expect("still trimmed");
        assert!(next > cut && next < 10_001, "the burst's next waiting edit: {next}");
        let mut guard = 0;
        while rc.first_carried_stamp().is_some_and(|stamp| stamp < 10_001) {
            assert!(rc.take_queued_requests().is_empty(), "made after edits that still wait");
            assert!(rc.has_queued_requests(), "kept for later");
            rc.send_input(&protocol::InputPacket::default());
            guard += 1;
            assert!(guard < 100, "the carry-over drains");
        }
        assert_eq!(rc.take_queued_requests().len(), 1, "released once the edits made before it went");
        let _ = srv;
    }

    /// The packets the server end holds, in order: each one's type, and for
    /// a `ClientInput` its block changes (x, new block) and tagged cells.
    fn sent_in_order(srv: &dyn ServerTransport) -> Vec<(PacketType, Vec<(i32, u16)>, usize)> {
        std::iter::from_fn(|| srv.try_recv_from_client())
            .map(|pkt| {
                let (ptype, payload) = protocol::deserialize_header(&pkt).expect("a packet");
                if ptype != PacketType::ClientInput {
                    return (ptype, Vec::new(), 0);
                }
                let input: protocol::InputPacket = protocol::safe_deserialize(payload).unwrap();
                let edits = input.block_changes.iter().map(|b| (b.x, b.new_block)).collect();
                (ptype, edits, input.mined.len())
            })
            .collect()
    }

    /// C3b-fix-d (A-L3) — each edit keeps its own order stamp, so the
    /// carry-over's cut is the first WAITING edit's: in one tick a placement
    /// at X (e1, stamp 1), a Q-drop (queued, stamp 2), then a tagged break of
    /// X (e2, stamp 3, held back behind the untagged placement of its cell)
    /// reach the server as e1, the drop, e2: the client's order. (The cut
    /// used to be e1's stamp, so the drop waited for e2.)
    #[test]
    fn a_request_made_between_a_sent_edit_and_a_held_one_goes_between_them() {
        let (srv, mut rc) = connected_client();
        let place = protocol::BlockChange { x: 3, y: 70, z: 0, new_block: crate::block::STONE, meta: 0 };
        let brk = protocol::BlockChange { x: 3, y: 70, z: 0, new_block: crate::block::AIR, meta: 0 };
        let input = protocol::InputPacket {
            block_changes: vec![place, brk],
            mined: vec![protocol::MinedBlock { x: 3, y: 70, z: 0, tool: protocol::WireItem::None }],
            ..Default::default()
        };
        rc.queue_request(2, drop_request(0));
        rc.note_edit_stamps(vec![1, 3]);
        rc.send_input(&input);
        assert!(rc.has_carry_over(), "the tagged break waits behind the placement of its cell");
        assert_eq!(rc.first_carried_stamp(), Some(3), "with its own stamp, not the placement's");
        for (_, request) in rc.take_queued_requests() {
            rc.send_request(request);
        }
        rc.send_input(&protocol::InputPacket::default());
        assert_eq!(
            sent_in_order(&*srv),
            vec![
                (PacketType::ClientInput, vec![(3, crate::block::STONE)], 0),
                (PacketType::ItemAction, Vec::new(), 0),
                (PacketType::ClientInput, vec![(3, crate::block::AIR)], 1),
            ],
            "e1, the drop, e2"
        );
    }

    /// C3b-fix-d (A-L1) — a closed link's queued requests are all handed
    /// back for discarding, even while edits still wait in the carry-over
    /// (`take_queued_requests` holds them then), so their claims can be
    /// released.
    #[test]
    fn a_discard_takes_every_queued_request_even_behind_a_carry_over() {
        let (srv, mut rc) = connected_client();
        rc.send_input(&input_with(0..10_000));
        assert!(rc.has_carry_over());
        rc.queue_request(u64::MAX - 1, drop_request(7));
        assert!(rc.take_queued_requests().is_empty(), "held behind the carry-over");
        let discarded = rc.discard_queued_requests();
        assert_eq!(discarded.iter().map(|(_, r)| r.seq()).collect::<Vec<_>>(), vec![Some(7)]);
        assert!(!rc.has_queued_requests());
        assert_eq!(Request::Device((1, 2, 3)).seq(), None, "a device right-click claims nothing");
        let _ = srv;
    }

    fn numbered_grant(window_event: u32) -> protocol::InventoryGrantPacket {
        protocol::InventoryGrantPacket {
            item_kind: protocol::item_kind::MATERIAL,
            item_id: 4,
            count: 1,
            full_item: protocol::WireItem::None,
            window_event,
        }
    }

    /// B-L1 — a numbered carrier is never dropped by the per-poll caps: a
    /// hitch that batches 300 grants into one poll applies all 300 (the
    /// server applies its side of each number the client reports). The caps
    /// still bound the unnumbered ones.
    #[test]
    fn three_hundred_numbered_grants_in_one_poll_are_all_kept() {
        let (srv, mut rc) = joined_as(3);
        for n in 1..=300 {
            srv.send_to_client(&protocol::serialize_packet(PacketType::InventoryGrant, &numbered_grant(n)));
        }
        rc.poll();
        assert_eq!(rc.pending_grants.len(), 300);
        assert_eq!(rc.pending_grants.last().map(|g| g.window_event), Some(300), "in order, none skipped");
        rc.pending_grants.clear();
        for _ in 0..300 {
            srv.send_to_client(&protocol::serialize_packet(PacketType::InventoryGrant, &numbered_grant(0)));
        }
        rc.poll();
        assert_eq!(rc.pending_grants.len(), MAX_UNNUMBERED_PER_POLL, "unnumbered ones keep the cap");
    }

    /// B-L1 — the same for the outcomes (a furnace screen pushes every tick)
    /// and for the own-life events: armour wear is numbered, a death is not.
    #[test]
    fn numbered_outcomes_and_armour_wear_survive_a_long_hitch() {
        let (srv, mut rc) = joined_as(3);
        for n in 1..=300 {
            let set = protocol::WindowSlotSetPacket {
                op_seq_applied: 0,
                reason: protocol::slot_set_reason::CORRECTION,
                sets: Vec::new(),
                furnace: None,
                window_event: n,
                take: Vec::new(),
                give: Vec::new(),
            };
            srv.send_to_client(&protocol::serialize_packet(PacketType::WindowSlotSet, &set));
        }
        for _ in 0..40 {
            life_event(&srv, 3, protocol::PlayerEventType::Died);
        }
        for n in 1..=40u32 {
            let ev = protocol::PlayerEventPacket {
                player_index: 3,
                event: protocol::PlayerEventType::ArmourWorn { hits: 1 },
                window_event: 1000 + n,
            };
            srv.send_to_client(&protocol::serialize_packet(PacketType::PlayerEvent, &ev));
        }
        rc.poll();
        assert_eq!(rc.pending_outcomes.len(), 300);
        let worn = rc.pending_life_events.iter().filter(|e| matches!(e, OwnLifeEvent::ArmourWorn(..))).count();
        let died = rc.pending_life_events.iter().filter(|e| matches!(e, OwnLifeEvent::Died(..))).count();
        assert_eq!(worn, 40, "every numbered wear");
        assert_eq!(died, MAX_LIFE_EVENTS_PER_POLL, "the unnumbered ones keep their cap");
    }
}
