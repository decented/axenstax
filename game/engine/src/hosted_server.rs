//! Hosted server — wraps `GameServer` with per-client transports and drives
//! the authoritative simulation from the main loop.
//!
//! Historically this spawned a dedicated thread that ran `GameServer` at
//! 20 TPS and talked to clients via mpsc channels. That model doesn't port
//! to wasm32-unknown-unknown (no `std::thread::spawn`), and is incompatible
//! with the Chromium-only PWA alpha target without nightly Rust +
//! SharedArrayBuffer + COOP/COEP headers.
//!
//! The current model is main-loop-driven: `HostedServer::tick()` runs one
//! authoritative tick of the simulation, poll all transports, broadcast
//! state, and return. The game loop calls it at the same 20 TPS cadence
//! it already uses for the client sim. QUIC/LAN discovery for remote
//! players remain native-only and run on their own thread; WASM builds
//! always host with `max_remote_players = 0`.
//!
//! Call shape:
//!   let mut hs = HostedServer::start(num_local, name, seed, max_remote)?;
//!   // 20 TPS accumulator in the main loop:
//!   hs.tick();
//!
//! Dropping the HostedServer shuts down the QUIC accept thread if it was
//! spawned (native-only).

mod death;
#[cfg(not(target_arch = "wasm32"))]
mod personal;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use personal::PreparedCarryPersonal;
#[cfg(not(target_arch = "wasm32"))]
mod handover;
mod sidecar;
mod actions;
mod packs;
mod pack_attempt;
#[cfg(not(target_arch = "wasm32"))]
mod quest_attempt;
#[cfg(not(target_arch = "wasm32"))]
mod quests;
#[cfg(test)]
mod pack_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod solo_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_preparation_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_live_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_live_fixture;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_carrier_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) mod quest_lifecycle_actor;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_lifecycle_actions;
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) mod quest_lifecycle_fixture;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_lifecycle_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_daily_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_credit_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_carry_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod quest_carry_failures;
mod strict_container;
#[cfg(not(target_arch = "wasm32"))]
mod plan_stop;
mod strict_edit;
mod strict_attack;
mod strict_interact;
mod strict_door;
mod blimp; // Tier 3 S8b P1 — a joiner places and recovers a blimp.
mod feast; // Living world S3 — the authority's half of the Feast.
mod strike; // Tier 3 S2 B1 — the authority's half of a joiner's hand strike (a keg's fuse, a flame).
mod hearth_view; // Tier 3 S1 — the authority's half of the private Hearth window (packet 82).
pub(crate) mod works_edit; // A joiner's Foundation Stone and Keystone: the rules, the refund and the notice.
mod works_shelf; // A Library's shelf (packet 85): what a joined seat sees there, and a drawing taken down.
mod works_stone; // The joined Foundation Stone window: choosing a Work and starting a stage.
mod works_view; // Tier 3 S9-9 — the authority's half of the joined Great Works window (packet 85) and `ItemAction::Work`.
#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use plan_body::OFFER_LIFE_TICKS;
#[cfg(not(target_arch = "wasm32"))]
mod plan_upload; // Tier 3 S6b-2 — packet 86: a joined seat's uploads, the frame gate, per-seat state and the host's half.
#[cfg(not(target_arch = "wasm32"))]
mod plan_body; // Tier 3 S6b-1 — packet 81: a joined seat's read of a plaque's Plan, the host's budgets and the one-use offer. Native only.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod gate_join; // Tier 3 S12a (D6, D7) — the authority's half of a Gate join.
mod site_board; // Living world Tier 2 S7 — the authority's half of the Site Board.
mod strict_item;
mod strict_drop;
#[cfg(test)]
mod c3d_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod departure_tests;
#[cfg(test)]
mod c3d_strict_tests;
#[cfg(test)]
mod c3d_container_tests;
#[cfg(test)]
mod c3d_superseded_tests;
#[cfg(test)]
mod c3d_edit_tests;
#[cfg(test)]
mod c3d_correction_tests;
#[cfg(test)]
mod c3d_grid_tests;
#[cfg(test)]
mod c3d_death_client_tests;
#[cfg(test)]
mod c3d_client_edit_tests;
#[cfg(test)]
mod c3d_refusal_correction_tests;
#[cfg(test)]
mod c3d_places_tests;
#[cfg(test)]
mod hearth_death_tests;
#[cfg(test)]
mod c3d_shelf_tests; // Tier 3 S2 B4b: the Shelf hook for a Strict joiner.
#[cfg(test)]
mod c3d_owed_protection_tests; // Tier 3 S2 (T §7.5): a Strict seat while a protection correction is owed.
#[cfg(test)]
mod c3d_welcome_tests; // Tier 3 S2 B5a (T §7.3, §11.3): the Welcome, Mirror and Strict, on real clients.
#[cfg(test)]
mod c5_claim_tests; // Tier 3 S3 C5a (T §11.3): the free claim on the wire, Mirror, on a real client.
#[cfg(test)]
mod c3d_bloomery_client_tests; // Tier 3 S5 (review M4): a Strict seat's own bag and chest view at the Bloomery's fuel chest, dedicated and lent.
#[cfg(test)]
mod strike_tests; // Tier 3 S2 B1 — a Strict seat sends no strike; a Mirror joiner's fence gate opens, nothing burns.
#[cfg(test)]
mod c3d_fed_tests;
#[cfg(test)]
mod c3d_client_shot_tests;
#[cfg(test)]
mod c3d_client_attack_tests;
#[cfg(test)]
mod c3d_interact_tests;
#[cfg(test)]
mod c3d_item_tests;
#[cfg(test)]
mod c3d_drop_sleep_tests;
#[cfg(test)]
mod c3d_wear_target_tests;
#[cfg(test)]
mod c3d_door_tests;
#[cfg(test)]
mod bed_tests; // Playtest 12-01 (P3): a joiner's two-cell bed, both modes.
#[cfg(test)]
mod works_join_tests; // Tier 3 S9-1: no keyless seat sets a Foundation Stone or Keystone; none places a Work Plaque or Ribbon.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod library_shelf_tests; // Spec W §3.7a: a joined seat looks, copies, leaves and takes down at a Library, end to end.
#[cfg(test)]
mod works_founders_away_tests; // A signed-in newcomer begins and raises a Work with the founder away, in both modes.
#[cfg(test)]
mod works_wire_tests; // Tier 3 S9-9 piece 1: packet 85 and `ItemAction::Work` in both modes.
#[cfg(test)]
mod works_thanks_tests; // Tier 3 S9-9 piece 2b: joined thanks, Ribbons and keyless garlands.
#[cfg(test)]
mod c3d_mirror_toggle_tests;
#[cfg(test)]
mod c3d_door_review_tests;

use std::collections::VecDeque;

use crate::protocol;
#[cfg(not(target_arch = "wasm32"))]
use crate::signet;
use crate::transport::{self, ChannelClientTransport, ServerTransport};

/// MP-D2b — how far past `combat::ATTACK_REACH` a joiner's swing or
/// right-click may land, measured from the eye of the body the SERVER holds
/// to the target's centre. Covers the round trip between where the client
/// drew the mob and where the server has it now (a mob walks ~0.2 blocks a
/// tick), plus the body's own prediction error (a snap only past 1 block).
pub const ATTACK_REACH_TOLERANCE: f32 = 1.5;

/// MP-D2b — how early a joiner's swing may arrive on the server's schedule
/// (`ServerPlayer::next_swing_tick`, review D2b LOW-2): two swings the client
/// spaced a full `combat::ATTACK_COOLDOWN` apart are never refused for
/// arriving a tick or two closer together, but each accepted swing moves the
/// schedule a full cooldown on, so the long-run rate is the client's. A
/// second swing in the same tick is always refused.
pub const ATTACK_COOLDOWN_JITTER_TICKS: u32 = 3;

/// MP-D2b — the server's cooldown between a joiner's one-shot interactions
/// (`EntityInteract`): the client's 8-tick right-click cooldown less jitter.
/// Bounds a modified client's tame rolls (the food it claims is its word).
pub const INTERACT_COOLDOWN_TICKS: u32 = 6;

/// MP-D2b — `EntityAttack` + `EntityInteract` requests read per client per
/// tick (their own budget, not the block-change one's). FU3 — the rest WAIT,
/// with everything the client sent after them (arrival order is kept): a
/// catch-up reads up to [`CATCH_UP_PACKETS_PER_TICK`] packets a tick, which
/// span about 64 client ticks — six swings (10-tick `combat::ATTACK_COOLDOWN`)
/// and eight right-clicks (8-tick place cooldown) — so an honest stall dump
/// does reach it, and skipping the excess (FU1's rule, safe only at ten
/// packets a tick) would leave honest requests unanswered.
const MAX_ENTITY_REQUESTS_PER_TICK: usize = 4;

/// C2a — `ItemAction` requests (eat, sleep; C2b drop) read per client
/// per tick: their own budget, not [`MAX_ENTITY_REQUESTS_PER_TICK`]'s. One
/// past it WAITS for the next tick in the client's inbound queue (FU1), with
/// everything sent after it: never dropped, never refused (FU3: as an entity
/// request or a device interaction past its own budget now does). No honest
/// client reaches it (an eat every 16 ticks, `item_actions::EAT_COOLDOWN_TICKS`;
/// a sleep once a night; a drop every `item_actions::DROP_INTERVAL_TICKS`).
/// C2b — a drop also waits while the joiner's drop bucket
/// is empty (`item_actions::DropBucket`).
const MAX_ITEM_ACTIONS_PER_TICK: usize = 4;

/// C2a — is `packet` an `ItemAction` (budgeted by deferral, not dropping)?
/// Tier 3 S6b-2 — a tag-86 chunk (bounded prefix); `false` on wasm, where there is no packet 86.
fn plan_upload_chunk(packet: &[u8]) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return plan_upload::is_upload_chunk(packet);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = packet;
        false
    }
}

fn is_item_action(packet: &[u8]) -> bool {
    matches!(protocol::deserialize_header(packet), Some((protocol::PacketType::ItemAction, _)))
}

/// C3a-2a — `WindowOp`s read per client per tick. One past it WAITS for the
/// next tick in the client's inbound queue (FU1), with everything sent after
/// it: never dropped, never refused. An honest client makes a click or two
/// a tick; a drag paints one slot a frame.
pub const MAX_WINDOW_OPS_PER_TICK: usize = 8;

/// C3a-2a — is `packet` a `WindowOp` (budgeted by deferral)?
fn is_window_op(packet: &[u8]) -> bool {
    matches!(protocol::deserialize_header(packet), Some((protocol::PacketType::WindowOp, _)))
}

/// C3d run 20 (run-19 review MEDIUM-1) — is `packet` a typed `Action`?
fn is_typed_action(packet: &[u8]) -> bool {
    matches!(protocol::deserialize_header(packet), Some((protocol::PacketType::Action, _)))
}

/// Max device interactions per tick per client. A right-click is gated
/// client-side by an 8-tick place cooldown, so legitimate play is well under
/// one a tick; this is the `DeviceInteract` sibling of the block-change budget,
/// which it does NOT share. FU3 — past it the interaction waits for the next
/// tick, in order, like an entity request past [`MAX_ENTITY_REQUESTS_PER_TICK`]
/// (a catch-up's 64 packets can hold eight right-clicks).
const MAX_DEVICE_INTERACTS_PER_TICK: usize = 2;

/// Review D2b LOW-2 — how far ahead of a joiner's server body a target must
/// be for its swing or right-click: `dot(look, to-target) >= 0`, the half
/// space ahead. Lenient on purpose (single-player's pick wants 0.5, 60°): the
/// server holds the look of the joiner's last input, which may lag a quick
/// turn by a round trip.
pub const JOINER_MIN_FACING_DOT: f32 = 0.0;

/// C3d (run 4) — why Strict inventory admission can't be selected here.
#[cfg_attr(not(test), expect(dead_code, reason = "Strict operator flag — exposed at C3d acceptance"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrictSelectError {
    /// A `--no-lend` host: its server mirrors the host's copy of the world.
    NoLendHost,
}

/// D1 — where a hosted server's world lives (`crate::sim_lend`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostWorld {
    /// The server loads and simulates its own `World` + ECS. The dedicated
    /// server (no host client), and a host started with `--no-lend`.
    Owned,
    /// A host client (LAN Host Game, online host) lends its own world to the
    /// server for each tick (`sim_lend::LentSim`): one world, one simulation,
    /// and joiners are diffed from the host's real world and entities.
    Lent,
}

/// Does a server started so run its world without its owner, saving it itself? A dedicated server and a Keep do: they
/// own the world and have no local seat. A lending host, `--solo-hosted` and a `--no-lend` host end with the player's
/// own game, and a browser runs no such server.
const fn stays_on_without_its_owner(host_world: HostWorld, num_local_players: usize) -> bool {
    cfg!(not(target_arch = "wasm32")) && matches!(host_world, HostWorld::Owned) && num_local_players == 0
}

/// `--no-lend`: the one-release escape hatch back to a host whose embedded
/// server owns a second copy of the world (the pre-D1 behaviour, its
/// host→server block-entity mirror included —
/// [`HostedServer::mirror_host_world_state`]). Set once at startup.
#[cfg(not(test))]
static NO_LEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    /// The flag's storage in a test build: the calling thread's own, so a test can run the real
    /// setter and reader (`set_no_lend`, `is_no_lend`, `host_world_mode`) without switching the
    /// process-wide flag on under every test running beside it.
    static NO_LEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(not(test))]
fn read_no_lend_flag() -> bool {
    NO_LEND.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
fn read_no_lend_flag() -> bool {
    NO_LEND.with(std::cell::Cell::get)
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
fn write_no_lend_flag(no_lend: bool) {
    NO_LEND.store(no_lend, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
fn write_no_lend_flag(no_lend: bool) {
    NO_LEND.with(|c| c.set(no_lend));
}

/// Tier 3 S3 (T §6.2, review of C3) — is this process a `--no-lend` one? One process-wide runtime
/// flag, set from the command line before any world is entered (`set_no_lend`), never saved and never
/// on the wire. `places::free_here` and the free classes a Place announces
/// (`places::boons::announced_free`) read it, and so does `host_world_mode` (Owned vs Lent): this is
/// the one reader that decides both. Nothing in a `--no-lend` process is ever placed free,
/// because its host's world and its owning server's copy are two worlds that cannot share a free bit.
/// BRIDGE: delete with `--no-lend`. Always false on the web build, which has no flag.
pub fn is_no_lend() -> bool {
    read_no_lend_flag()
}

/// A test's `--no-lend`, on for the calling thread until the guard drops. In a test build the
/// flag's storage is per thread (see `NO_LEND`), so this never touches another test's process.
#[cfg(test)]
pub(crate) struct NoLendForTest;

#[cfg(test)]
impl NoLendForTest {
    pub(crate) fn on() -> Self {
        write_no_lend_flag(true);
        NoLendForTest
    }
}

#[cfg(test)]
impl Drop for NoLendForTest {
    fn drop(&mut self) {
        write_no_lend_flag(false);
    }
}

/// Record the `--no-lend` command-line flag (`lib.rs::run`).
#[cfg(not(target_arch = "wasm32"))]
pub fn set_no_lend(no_lend: bool) {
    write_no_lend_flag(no_lend);
}

/// How a host client's embedded server holds its world: lent, unless the
/// player started with `--no-lend`. Single-player runs no server at all, and
/// the dedicated server always owns its world (`HostedServer::start`).
#[cfg(not(target_arch = "wasm32"))]
pub fn host_world_mode() -> HostWorld {
    if is_no_lend() {
        HostWorld::Owned
    } else {
        HostWorld::Lent
    }
}

/// One column-loading story per mode, never two generators on one world
/// (Spec 01 §4.1.2-4.1.3):
/// - the dedicated server (0 local players, no host client streaming for it)
///   loads / unloads columns round every connected player + the spawn itself
///   (Phase B1, `server_stream.rs`);
/// - a LAN / online host that keeps its own copy (`--no-lend`) generates
///   terrain ahead of its joiners' bodies (Spec 04 §5.3.1); its host client
///   streams its own;
/// - a host that LENDS its world (D1) does neither: its host client's streamer
///   anchors on every joiner's server body too
///   ([`HostedServer::lent_joiner_columns`] → `chunk_stream::client_stream_anchors`),
///   so it loads and keeps their columns, and a second generator here would
///   write the host's own world behind that streamer's back.
///
/// The streamer is its own flag, not an alias of `simulates_block_machines`: a
/// host lending its world (D4) will tick machines but not stream.
// Reached only from native hosting / the dedicated server.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn assign_column_loading(
    server: &mut crate::server::GameServer,
    num_local_players: usize,
    host_world: HostWorld,
) {
    server.column_streamer =
        (num_local_players == 0).then(crate::server_stream::ColumnStreamer::default);
    server.column_refill_per_tick = if num_local_players > 0 && host_world == HostWorld::Owned {
        crate::server::HOST_COLUMN_REFILL_PER_TICK
    } else {
        0
    };
}

/// Which network transport accepts remote players.
///
/// Native "Host Game" runs on Fray; online play by contact still uses plain
/// QUIC on its pre-bound socket. The dedicated Docker server uses WebSocket —
/// the only transport a browser can speak — so both the web app and native can
/// join one server. Local / WASM hosts spawn no accept thread at all
/// (`max_remote_players == 0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteTransport {
    /// QUIC datagrams on `protocol::SERVER_PORT`, or on the online path's
    /// pre-bound socket.
    Quic,
    /// Fray (peer-to-peer QUIC, LAN beacon and room code): native "Host Game"
    /// ([`HostedServer::start_fray_host`]). No accept thread: the room's pump
    /// hands joiners over on the same channel the QUIC accept thread uses.
    Fray,
    /// Plain WebSocket on `port` (dedicated server; web + native join).
    WebSocket { port: u16 },
    /// `--keep-world`: no socket at all. The home Keep owns the room, and its
    /// pipe (`keep_pipe`) hands joiners over on the accept channel
    /// ([`HostedServer::start_keep_world`]).
    #[cfg(not(target_arch = "wasm32"))]
    KeepPipe,
    /// D3 `--solo-hosted`: no network at all. No socket, no pre-bind, no LAN
    /// broadcaster, no accept thread or runtime, no room, and no identity,
    /// contacts or comms setup; no remote slot can ever exist. The server is
    /// a local authority for this machine's own seats only
    /// ([`HostedServer::start_solo`]). Built on every target (the web keeps
    /// its standalone path, but this must compile there).
    None,
}

#[cfg(not(target_arch = "wasm32"))]
use std::net::SocketAddr;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

/// How long (20 TPS ticks) a remote slot may sit without completing its join
/// before it is freed. Tied to the join challenge's TTL
/// (`signet::challenge::DEFAULT_TTL_SECS`, 60 s since 2026-12-11, was 30): past
/// it the nonce is dead, so the slot could never authenticate anyway. Deliberately
/// NOT 10 s — a Signet join waits on a human approving on their phone (the
/// bunker's own round-trip timeout is 60 s), so a shorter window would refuse
/// real joins.
const PRE_AUTH_TIMEOUT_TICKS: u64 = 60 * 20;

/// The refusal text for a slot that did not complete its join in time when the host cannot
/// say why (no join challenge went out). One that was waiting for a signed join request is
/// refused with `remote_client::SIGNER_DID_NOT_APPROVE` instead. A client that is awaiting its
/// own signer shows an older host's "Join timed out" as that sentence (`remote_client`).
pub const JOIN_TIMED_OUT: &str = "Join timed out";

/// What a joiner is told when every player seat was taken while it was joining (A3).
#[cfg(not(target_arch = "wasm32"))]
const SERVER_FULL: &str = "This world is full. Try again later.";

/// What a kicked player is told before their connection closes.
const KICK_REASON: &str = "You were removed from this world by its operator.";

/// Fix round 3 (R3-M1): what a joiner is told when its connection could not keep up (held with no progress
/// for 30 s, or its queue past its bound) and was closed.
pub const FELL_BEHIND_REASON: &str = "Your connection couldn't keep up with this world, so you've been disconnected. Try joining again.";

/// Told to the operator when they join over a transport with no channel
/// binding (WebSocket — TLS ends at the proxy). Such a join could be a relayed
/// replay of the operator's signature, so it never carries operator privileges
/// (Spec 08 §9.0.1, T-JOIN-RELAY). Normal play is unaffected.
const OPERATOR_NEEDS_DIRECT_NOTICE: &str = crate::chat_ui::OPERATOR_NEEDS_DIRECT_LINE;

/// Fix round 2 (R1-L6) — the designs this world keeps behind its plaques, as last read
/// (`plan_build::design_kept_here`), and what they were read from.
#[cfg(not(target_arch = "wasm32"))]
struct KeptDesigns {
    revision: u64,
    markers: std::collections::BTreeSet<[u8; 32]>,
    designs: std::collections::BTreeSet<[u8; 32]>,
}

/// 2026-12 security review (D11): the line a signed-in joiner is sent when this server keeps a session log
/// (`privacy` `sessions:<days>`); `None` when nothing about the visit is kept (no tracking, or a guest).
#[cfg(not(target_arch = "wasm32"))]
fn session_log_notice(level: &crate::privacy::PrivacyLevel, pubkey: Option<[u8; 32]>) -> Option<String> {
    match level {
        // One shared template: the client matches this shape and shows its own copy (`chat_rules::game_line`).
        crate::privacy::PrivacyLevel::Sessions { retention_days } if pubkey.is_some() => {
            Some(crate::chat_ui::session_record_line(*retention_days))
        }
        _ => None,
    }
}

/// FU1 — the packets the server processes per client per tick (its CPU
/// budget for one client's traffic). Packets past it are NOT dropped: they
/// wait in the slot's `transport::InboundQueue` for the next tick, in arrival
/// order, so an honest client never loses one — a client catching up after a
/// frame hitch sends up to ten inputs a frame (`game_loop` runs at most 10
/// ticks a frame) plus the actions it made, and the swing behind them used to
/// be dropped. Ten covers one such frame. Control packets (`Respawn`,
/// `Disconnect`) cost nothing against it, up to
/// [`FREE_CONTROL_PACKETS_PER_TICK`] a tick. A client with more than
/// [`CATCH_UP_QUEUE_LEN`] waiting gets [`CATCH_UP_PACKETS_PER_TICK`] instead
/// (unless its edit queue is full, FU4a).
/// Memory is bounded by the queue's hard bound (`transport::MAX_INBOUND_BYTES`):
/// only a client past it is disconnected ([`INBOUND_OVERFLOW_REASON`]).
/// Spec 04 §11.2a.
pub const MAX_PACKETS_PER_TICK: usize = 10;

/// FU3 (FU1 verify N1) — a client with more packets than this waiting (about
/// two seconds of an honest client's traffic: it sends about 20 a second) is
/// catching up on a stall — usually the host's own (the host's game thread
/// stopped while each joiner's bridge thread kept queueing), or its own
/// replayed freeze — and gets [`CATCH_UP_PACKETS_PER_TICK`] read that tick.
pub const CATCH_UP_QUEUE_LEN: usize = 40;

/// FU3 — the read budget of a client catching up ([`CATCH_UP_QUEUE_LEN`]): a
/// 55-second host stall (about 1,100 inputs) drains in under a second instead
/// of about 6 s at ten a tick. Its stale movement is not simulated in bulk:
/// S1 keeps the newest `server::MAX_QUEUED_INTENTS` inputs and steps at most
/// `server::MAX_INTENTS_PER_TICK` a tick on banked credit. The inputs S1
/// drops were acknowledged long after the client sent them, past its
/// 128-input prediction history, so they reconcile as skipped: the joiner is
/// corrected on the last tick or two of the catch-up, not input by input. The
/// per-kind budgets (edits, entity requests, device interacts) do not grow:
/// what is past them waits, in order. FU4a (FU3 verify M2) — a client whose
/// edit queue is full (`edit_queue::EditQueue::is_full`) is read
/// [`MAX_PACKETS_PER_TICK`] however much waits: no honest client is there, and
/// the catch-up multiplied what its flood cost the host.
pub const CATCH_UP_PACKETS_PER_TICK: usize = 64;

/// FU4a (FU3 verify L6) — control packets (`Respawn`, `Disconnect`) a client
/// may have read free of the read budget each tick. Past it each costs one
/// like any packet, so a burst of tiny control packets in one fill (about
/// 129,000 fit the inbound bound) is read over many ticks, not in one. An
/// honest client sends one `Respawn` every ~20 ticks while dead and one
/// `Disconnect`.
pub const FREE_CONTROL_PACKETS_PER_TICK: usize = 8;

/// FU4a (FU3 verify M2) — the refused edits sent back per client per tick:
/// by reach or plot, a dead joiner's (arriving or waiting), an earlier life's.
/// Each costs a world lookup and a broadcast to every joiner; past it the
/// refused edit is dropped with nothing sent back. An honest client has at
/// most the four edits processed a tick refused, plus those of the input it
/// sent as it died; only a joiner that dies with more than 64 edits waiting
/// (a long stall's backlog) passes it, and the edits past it stay on its
/// screen until their cells next change.
pub const MAX_SEND_BACKS_PER_CLIENT_PER_TICK: usize = 64;

/// FU1 — told to a client disconnected for crossing its inbound queue's hard
/// bound (`transport::MAX_INBOUND_BYTES`).
pub const INBOUND_OVERFLOW_REASON: &str =
    "Disconnected: your game sent more than the server could keep up with.";

/// A control packet (MP-A3): costs nothing against [`MAX_PACKETS_PER_TICK`]
/// (up to [`FREE_CONTROL_PACKETS_PER_TICK`] a tick, FU4a).
fn is_control_packet(packet: &[u8]) -> bool {
    if matches!(protocol::deserialize_header(packet), Some((protocol::PacketType::ItemAction, payload)) if is_grant_unfit(payload)) { return true; }
    matches!(
        protocol::deserialize_header(packet),
        Some((protocol::PacketType::Respawn | protocol::PacketType::Disconnect | protocol::PacketType::AppliedActionAck | protocol::PacketType::PersonalSync | protocol::PacketType::Handover, _))
    )
}

fn is_grant_unfit(payload: &[u8]) -> bool {
    protocol::safe_deserialize::<protocol::ItemActionPacket>(payload).is_ok_and(|request| matches!(request.action, protocol::ItemAction::GrantUnfit { .. }))
}

/// A pack hold preserves control and movement-only intake. Its old edit
/// prefix and later authorising packets still keep their existing order.
fn is_pack_safe_packet(packet: &[u8]) -> bool {
    if is_control_packet(packet) { return true; }
    matches!(protocol::deserialize_header(packet), Some((protocol::PacketType::ClientInput, payload))
        if protocol::safe_deserialize::<protocol::InputPacket>(payload).is_ok_and(|input| input.block_changes.is_empty() && input.mined.is_empty() && input.use_tags.is_empty() && input.edit_hands.is_empty() && input.edit_free.is_empty()))
}

/// FU3 — does `packet` (at the front of a client's queue) wait for the next
/// tick because its kind's budget is spent this tick: an entity request past
/// [`MAX_ENTITY_REQUESTS_PER_TICK`], a device interaction past
/// [`MAX_DEVICE_INTERACTS_PER_TICK`], or (C2b) an `ItemAction::Drop` while
/// the joiner's drop bucket is empty (`drop_ready` false:
/// `item_actions::DropBucket`). Waiting, not skipping: an honest catch-up
/// can hold more of either than one tick reads.
///
/// FU4a (FU3 verify L1) — and any request ([`is_request`]) while the client
/// has edits waiting (`edits_waiting`): it was sent after them, so it must
/// find them made (a lever placed then flipped, a post placed then a Lead
/// tied to it, a bed placed then slept in).
fn waits_for_kind_budget(
    packet: &[u8],
    entity_requests: usize,
    device_interacts: usize,
    drop_ready: bool,
    edits_waiting: bool,
) -> bool {
    use protocol::PacketType as P;
    if edits_waiting && is_request(packet) {
        return true;
    }
    match protocol::deserialize_header(packet) {
        Some((P::EntityAttack | P::EntityInteract, _)) => entity_requests >= MAX_ENTITY_REQUESTS_PER_TICK,
        Some((P::DeviceInteract, _)) => device_interacts >= MAX_DEVICE_INTERACTS_PER_TICK,
        Some((P::ItemAction, payload))
            if protocol::peek_item_action_variant(payload) == Some(protocol::item_action_variant::DROP) =>
        {
            !drop_ready
        }
        _ => false,
    }
}

/// FU4a (FU3 verify L1) — a request about the world as the client's own
/// edits left it, so it waits behind those still waiting: `EntityAttack`,
/// `EntityInteract`, `DeviceInteract`, `ItemAction`, and (C3a-2a) a
/// `WindowOp`, whose window an edit's placement or auto-refill changed
/// first. (`Respawn` and `Disconnect` don't: a dead joiner's waiting edits
/// are sent back.)
fn is_request(packet: &[u8]) -> bool {
    use protocol::PacketType as P;
    if is_control_packet(packet) { return false; }
    matches!(
        protocol::deserialize_header(packet),
        Some((P::EntityAttack | P::EntityInteract | P::DeviceInteract | P::ItemAction | P::WindowOp, _))
    ) || matches!(protocol::deserialize_header(packet), Some((P::Action, payload))
        if crate::action_wire::ActionPacket::decode(payload).is_ok_and(|action| matches!(action.intent, crate::action_wire::ActionIntent::Pack(_) | crate::action_wire::ActionIntent::Quest(_))))
}

/// C3c-1 — a joiner's use as the server judged it before its edit landed
/// (`HostedServer::judge_joiner_use`), to be mirrored once it has.
struct JoinerUse {
    tag: protocol::UseTag,
    /// `None` for a kind byte this build doesn't know.
    kind: Option<crate::use_edits::UseKind>,
    /// What the tag says the use consumed, decoded.
    used: Option<crate::item::Item>,
    /// C3c-1-fix (L-1) — `Unexplained` for an unknown kind.
    judged: crate::use_edits::Judged,
}

impl JoinerUse {
    /// Does the tag explain its edit as a use at all (L-1)? If not, the
    /// edit is classified as an ordinary one.
    fn explained(&self) -> bool {
        self.judged.verdict != crate::use_edits::Verdict::Unexplained
    }

    /// Tier 3 S2 (T §6.2) — does this use change its cell without removing the block: a kind that
    /// `transforms_in_place`, with a verdict (`Legal`, `Drift`) that agrees the use explains the
    /// change from this cell (`old` is its block now, `new` what the edit leaves: the cell must hold
    /// the kind's input and the new block be its output)? Such an edit keeps the cell's placed bit
    /// and author.
    fn keeps_author(&self, old: crate::block::BlockId, new: crate::block::BlockId) -> bool {
        self.kind.is_some_and(|k| crate::use_edits::keeps_author(k, self.judged.verdict, old, new))
    }
}

/// FU4a — one client's edit counters for one tick
/// (`HostedServer::process_inbound_packets`).
#[derive(Default)]
struct EditTickBudget {
    /// Edits processed, refused or not ([`MAX_BLOCK_CHANGES_PER_TICK`]).
    edits: usize,
    /// Refused edits sent back ([`MAX_SEND_BACKS_PER_CLIENT_PER_TICK`]).
    send_backs: usize,
}

/// Most block edits the server processes per client per tick, across ALL of
/// its packets that tick — legitimate play is 1–2. Every processed edit
/// counts, refused or not. FU3 — edits past it wait in the slot's
/// `edit_queue::EditQueue` and go first next tick, in arrival order; only
/// past that queue's hard cap (`edit_queue::MAX_DEFERRED_EDITS`) is an edit
/// dropped for volume (FU4a: with nothing sent back).
const MAX_BLOCK_CHANGES_PER_TICK: usize = 4;

/// How a starting Fray room is getting on ([`HostedServer::poll_fray_start`]).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrayStart {
    /// Still opening its socket and asking the network about itself.
    Pending,
    /// Listening: the beacon is out and the code can be shown.
    Ready,
    /// Could not start; the reason is readable.
    Failed(String),
}

/// Handle to a running hosted server. Owns the `GameServer`, all client
/// transports, and (on native with remote players enabled) the QUIC
/// accept thread. Drop to shut down the accept thread cleanly.
pub struct HostedServer {
    /// Channel transports for local players (host + split-screen partner).
    /// Held separately from the boxed `transports` so callers can read
    /// state-update packets back without going through a `dyn` call. A seat
    /// added after start (`sync_local_slots`) has no loopback, so this may be
    /// shorter than `num_local_players`.
    pub local_transports: Vec<ChannelClientTransport>,
    /// D3 — started on [`RemoteTransport::None`]: a local authority with no
    /// network exposure ([`Self::local_only`]).
    local_only: bool,
    /// Server simulation. Owned here so `tick()` can advance it inline
    /// from the main loop.
    pub server: crate::server::GameServer,
    /// All client transports, indexed the same as `server.players`. Local
    /// players come first (indices `0..num_local_players`); remote QUIC
    /// clients are appended as they connect.
    transports: Vec<Box<dyn ServerTransport>>,
    /// Whether each transport has completed the JoinRequest/JoinAccept
    /// handshake. Local slots skip this — they're trusted from the start.
    handshake_done: Vec<bool>,
    /// Whether each slot is free. Slot indexes stay stable while a player is
    /// connected (they are the wire `player_index`); a freed remote slot is
    /// handed to the next connection (`attach_remote_transport`), so the
    /// parallel vectors are bounded by peak concurrency, not by every
    /// connection ever made (audit 2026-09-27, "Unbounded growth").
    disconnected: Vec<bool>,
    /// Server tick at which each slot was attached — the pre-auth timeout
    /// clock (`PRE_AUTH_TIMEOUT_TICKS`). Local slots: 0 (no handshake).
    attached_tick: Vec<u64>,
    /// FU1 — per slot, indexed like `transports`: the packets its client sent
    /// that the server has not processed yet (past the per-tick budget,
    /// [`MAX_PACKETS_PER_TICK`]), in arrival order. Emptied whenever a slot is
    /// attached or released.
    inbound: Vec<transport::InboundQueue>,
    /// FU3 — per slot, indexed like `transports`: the block edits its client
    /// sent past the per-tick edit budget ([`MAX_BLOCK_CHANGES_PER_TICK`]),
    /// waiting, in arrival order, to go first next tick. Emptied whenever a
    /// slot is attached or released.
    edit_queues: Vec<crate::edit_queue::EditQueue>,
    /// Block changes the server produced (falling blocks, remote edits)
    /// that haven't been broadcast yet. Drained into the per-client
    /// `outboxes` on the next broadcast.
    pending_block_changes: Vec<protocol::BlockChange>,
    /// D1 — whether this server owns its world or borrows the host client's
    /// (`sim_lend`). Fixed at start.
    host_world: HostWorld,
    /// One preparation attempt per local host instance. Refusal gates new
    /// authority while the existing host's control and simulation keep running.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) local_gameplay_preparation: Option<Result<(), String>>,
    /// Only unresolved deaths allow automatic preparation retry; ordinary
    /// disk/policy refusals remain latched for this host instance.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) local_gameplay_waiting_deaths: bool,
    /// D1, lent only — the changes the server's own systems made to the
    /// host's world this tick (fluids, falling blocks, leaf decay, power, …),
    /// captured from `server.pending_block_changes` before the broadcast
    /// drains them. The host client remeshes them and replays their
    /// presentation (`take_lent_changes`).
    lent_sim_changes: Vec<protocol::BlockChange>,
    /// D1, lent only — cells a joiner's accepted edit or device flip changed
    /// in the host's world this tick (the host's own edits are already
    /// meshed by its client).
    lent_edit_cells: Vec<(i32, i32, i32)>,
    /// D1, lent only — set once the host's ECS has been cleared of
    /// `ProtocolId`s from any earlier server (ids are per `HostedServer`, so
    /// a stale one would collide with this server's fresh numbering).
    lent_ids_reset: bool,
    #[cfg(not(target_arch = "wasm32"))]
    deferred_kicks: Vec<[u8; 32]>,
    /// The access policy changed at a moment no slot could be released (see
    /// [`Self::enforce_access_policy`]); the next full tick applies it.
    #[cfg(not(target_arch = "wasm32"))]
    access_recheck_pending: bool,
    /// Review LOW-2: guests that overflowed during a handover freeze whose
    /// release came outside the lend; kicked inside the next lent tick so
    /// their leave settles on the authoritative world.
    #[cfg(not(target_arch = "wasm32"))]
    deferred_overflow: Vec<usize>,
    /// World handover: the control link to ONE selected joiner, and while
    /// frozen, the source freeze (`hosted_server/handover.rs`).
    #[cfg(not(target_arch = "wasm32"))]
    handover: Option<handover::HandoverLink>,
    /// C3c-3b — has this server taken its world's attachment log in yet?
    /// The first take only drops what is there: a lending host's world keeps
    /// its log on after a server stops (nothing turns it off), so it can hold
    /// changes made in solo play long before this server started, which are
    /// already in every push ([`Self::drain_attachment_changes`]).
    attachments_started: bool,
    /// Per-slot outbound StateUpdate queue (gap-audit T1-5), indexed like
    /// `transports`: splits a tick under the packet cap, holds a remote
    /// client to its per-tick byte budget, coalesces a backlog, and turns an
    /// overflow into chunk-resync requests (`take_chunk_resync_requests`).
    /// Reset whenever a slot is attached or released.
    outboxes: Vec<crate::state_outbox::ClientOutbox>,
    /// Per-slot chunk push (Phase B2a, `chunk_push`), indexed like
    /// `outboxes` and reset with them: the chunks each remote client has been
    /// sent, its credit window and its pending resyncs. Local slots carry an
    /// idle one (they share the host's world; nothing is pushed or filtered).
    chunk_pushes: Vec<crate::chunk_push::ClientChunkPush>,
    /// Per-slot people terms (living world Tier 2 S10, `region_people`), indexed
    /// like `chunk_pushes` and reset with them: what each joiner was last told
    /// of builders and use per region, and when it may be told again.
    people_sent: Vec<crate::region_people::PeopleSent>,
    /// Per-slot Places state (Tier 3 S1, `places_wire`, packet 80): the delivery `seq`, whether
    /// the connection's one full snapshot went, and what each key was last told as. Reset with
    /// the slot's chunk push, so every connection starts with a full snapshot.
    place_sent: Vec<crate::places_wire::PlaceSent>,
    /// Per-slot lines state (Tier 3 S12a, `gates_wire`, packet 83, decision D5): the delivery `seq`,
    /// whether the connection's one full snapshot went, and what each arch was last told as. Reset
    /// wherever `place_sent` is, so a reused slot starts again with a full snapshot computed for the
    /// persona it now holds.
    // The web taster hosts nobody: the per-joiner lines are never sent there.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    gate_sent: Vec<crate::gates_wire::GateSent>,
    /// Tier 3 S12a (D5, D6): the host's current Kin/Kith contacts that count (the book's rule, minus
    /// every block), as the game loop last pushed them (`set_line_contacts`). Only these may see a
    /// line's lamp `LitForYou`. Empty (the default, and a dedicated server's) means nobody: an
    /// invite guest is never on it.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    line_contacts: crate::gates::LineContacts,
    /// S11b (S12a-04): reads the host's current Kin/Kith list afresh from this machine's files (its book
    /// from `book_source`, the Signet blocks and the household's approvals), as a book push makes it
    /// (`gates_host::read_line_contacts`). D6 seats a Gate join only when this read and the last push
    /// both name the rider, so an approval revoked or a row dropped since the last push refuses it at
    /// once. A test sets it ([`Self::set_line_reader_for_test`]) so no other test's files count.
    #[cfg(not(target_arch = "wasm32"))]
    line_reader: LineReader,
    /// Per-slot Hearth window (Tier 3 S1, `hearth_wire`, packet 82): the one open view and the
    /// highest `Open` incarnation taken. Reset wherever `place_sent` is, so a new connection
    /// starts again from incarnation 1, and dropped with the slot (T §11.2, "Lifetime").
    hearth_slots: Vec<crate::hearth_wire::HearthSlot>,
    /// Tier 3 S6b-1 — joined seats' reads of plaques' Plans (packet 81): the host FIFO, sends, offers and budgets.
    /// In memory only; per slot by connection generation, dropped at release and at a handover freeze.
    #[cfg(not(target_arch = "wasm32"))]
    plan_bodies: plan_body::PlanBodies,
    /// Tier 3 S6b-2 — joined seats' uploads (packet 86): per-seat gate state, the admission FIFO, offers and
    /// pending captures. In memory only; dropped at release and retired at a handover freeze.
    #[cfg(not(target_arch = "wasm32"))]
    plan_uploads: plan_upload::PlanUploads,
    /// Fix round 2 (R1-L6) — the design hashes of the Plans this world keeps behind its plaques, with the
    /// keep's revision they were read at (`plan_build::design_kept_here`): read again only after the keep
    /// changes (or its bound markers do), not for every refused upload.
    #[cfg(not(target_arch = "wasm32"))]
    kept_designs: Option<KeptDesigns>,
    /// Per-slot Great Works window (Tier 3 S9-9, `works_wire`, packet 85): the one open view, the highest
    /// `opening` taken and the offer behind it. Reset wherever `hearth_slots` is.
    work_slots: Vec<crate::works_wire::WorkSlot>,
    /// `--chunk-sync`: which chunks a joiner is pushed (`touched` by default,
    /// Phase B2b; `all` pushes everything, B2a).
    chunk_sync: crate::chunk_push::ChunkSync,
    /// Phase B2b — the shared verdict cache (`chunk_verdict`): which columns
    /// still match generation. Read by every joiner's push plan; an edit makes
    /// a column touched for good. Lives as long as this server (never saved).
    verdicts: crate::chunk_verdict::Verdicts,
    /// Phase B2b — verdicts computed per tick (`chunk_verdict::VerdictBudget::
    /// for_server`: small on a lending host's frame, large on a server that
    /// does not lend; a test may change it).
    verdict_budget: crate::chunk_verdict::VerdictBudget,
    /// Phase B2b — verdicts computed in the last tick. Test-only.
    #[cfg(test)]
    verdicts_last_tick: usize,
    /// Phase B2b — column-mismatch warnings logged (`column_mismatch`).
    /// Test-only.
    #[cfg(test)]
    column_mismatch_warnings: usize,
    /// Test-only: the pre-B2a delivery (no pushes, every block change to
    /// every client), for the tests that pin the outbox on its own.
    #[cfg(test)]
    chunk_push_off: bool,
    /// Monotonic server tick counter sent with every StateUpdate.
    server_tick: u64,
    /// MP-D2a — the server-wide half of the entity broadcast: `ProtocolId`
    /// assignment and the changed-only baseline (`entity_broadcast`).
    entity_broadcast: crate::entity_broadcast::EntityBroadcast,
    /// MP-D2a — per slot, indexed like `outboxes`: the entities that client
    /// has been told about. A joiner hears only about entities near its body
    /// (interest radius); a fresh set is empty, so a late joiner gets every
    /// entity in range on its first broadcast — no separate backfill. Reset
    /// whenever a slot is attached or released.
    entity_interest: Vec<crate::entity_broadcast::ClientInterest>,
    /// How many of the front slots are local players. Remote slot count =
    /// `server.players.len() - num_local_players`.
    num_local_players: usize,
    max_remote_players: usize,
    /// The port the accept thread is listening on. For an online host this is
    /// the pre-bound socket's port, which is also what the peer was told to
    /// dial — so it is the value the Online panel must show.
    // Read today only by the pre-bound-socket integration test; the Online
    // panel becomes its live reader in Phase 4.
    #[cfg_attr(not(test), allow(dead_code))]
    pub port: u16,
    pub server_name: String,
    /// Chosen before admission (only through [`Self::select_inventory_mode`]);
    /// each accepted connection stores its own mode.
    inventory_mode: crate::action_identity::InventoryMode,
    difficulty: String,

    /// Per-client challenge nonces. The server issues one (with its origin) to
    /// each new transport on connect, and `resolve_join_identity` consumes it
    /// (single-use) when a JoinRequest carrying an `auth_event` arrives. Indexed
    /// by transport slot stringified — a stable key for the lifetime of the
    /// connection. Phase 4 (v48) made this live. WASM builds skip the Signet path
    /// entirely (no remote QUIC clients exist there).
    #[cfg(not(target_arch = "wasm32"))]
    challenges: signet::ChallengeTable,

    /// Phase 4: whether a join must carry a verified `auth_event`. `true` for the
    /// QUIC LAN host (the verified-identity deliverable — absent auth is
    /// rejected). A WebSocket host starts `false` here only until
    /// [`HostedServer::set_access_policy`] runs; the dedicated server always
    /// calls it at boot (`server_main::load_access_policy`), and since
    /// 2026-10-06 that requires sign-in unless the operator opens the server
    /// (`--allow-guests` / `AXENSTAX_ALLOW_GUESTS=1`, or a `require_signin`
    /// file saying `false`). A *present* auth_event is always verified
    /// regardless of this flag.
    #[cfg(not(target_arch = "wasm32"))]
    require_signin: bool,

    /// Track 3: the server's Heartwood-backed identity, if provisioned. When
    /// present, every `JoinAccept` carries a proof (attestation + a signature
    /// over the client's nonce) so a client that pinned an operator npub can
    /// verify the server. `None` ⇒ anonymous server (no proof sent). Set by the
    /// dedicated server (`server_main`) after `start`; `None` for LAN hosts.
    #[cfg(not(target_arch = "wasm32"))]
    identity: Option<crate::server_identity::ServerIdentity>,

    /// `--keep-world` ([`Self::start_keep_world`]): every verified join waits
    /// for the home Keep's gate before it is seated.
    #[cfg(not(target_arch = "wasm32"))]
    keep_world: bool,
    /// `--keep-world`: the joins held for the Keep's gate, by slot. While a
    /// hold is unanswered the slot is sent nothing and nothing it sends is
    /// read; on a yes its `JoinRequest` is read again, with the identity
    /// already verified from it (the challenge was spent verifying it).
    #[cfg(not(target_arch = "wasm32"))]
    keep_holds: std::collections::BTreeMap<usize, KeepHold>,
    /// Remote slots the join challenge was sent to and no `JoinRequest` has come from yet: the
    /// slot is waiting for a signed join request. If the pre-auth wait runs out the refusal says
    /// the signer did not approve (`reap_slots`). Cleared when the request arrives, on release,
    /// and when the slot is attached again.
    awaiting_join_request: std::collections::BTreeSet<usize>,

    /// v66 — the public addresses this server answers to (`--public-host`,
    /// `AXENSTAX_PUBLIC_HOST`, `AXENSTAX_DOMAIN`). A WebSocket join whose
    /// declared dialled host isn't one of them is refused, so a relayed
    /// signature (made for the relay's address) can't get in (Spec 08 §9.0.1
    /// T-JOIN-RELAY). Empty ⇒ no WebSocket join is accepted. Set by the dedicated
    /// server via [`HostedServer::set_ws_public_hosts`]; it won't boot with none.
    #[cfg(not(target_arch = "wasm32"))]
    ws_public_hosts: crate::signet::ws_host::PublicHosts,

    /// Track 4 — the allowlist of verified pubkeys (x-only, 32 bytes), if this
    /// server runs one (which implies sign-in). Set by the dedicated server from
    /// config and by the online host from its contacts.
    #[cfg(not(target_arch = "wasm32"))]
    allow: crate::access_policy::Allow,
    /// Operator blocklist (`blocklist.txt`); a blocked npub is refused regardless
    /// of the allowlist (block wins, Spec B §5). Runtime-mutable by admin commands.
    #[cfg(not(target_arch = "wasm32"))]
    blocklist: Vec<[u8; 32]>,
    /// Tier 3 S10 decision 4: whose contacts book this world reads. A server
    /// with no local seat (the dedicated server, a Keep's world) reads the
    /// install files; a host client's reads the persona signed in on it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) book_source: crate::persona_store::BookSource,
    /// Tier 3 S10a (decision 16): "Host Game"'s doors. Set on the Fray path only: each verified
    /// join is seated only through a door that admits it (the code and invite doors: the host's
    /// book; the LAN door: `LanPlay`), read from the household at that join.
    #[cfg(not(target_arch = "wasm32"))]
    doors: Option<crate::join_rules::HostDoors>,

    /// World chat (Phase 3) — the operator's chat-tightening policy for this
    /// world. Charter sets the ceiling; the operator may only tighten
    /// (`crate::comms::effective_level`, §2.5). Defaults to `Anyone`: an unset
    /// policy means the operator declined to tighten, not that they granted
    /// anything (§2.6). Set by the dedicated server via `set_chat_level`;
    /// native-only — there is no chat on web at all (spec §0/§6).
    #[cfg(not(target_arch = "wasm32"))]
    operator_comms: crate::comms::CommsLevel,
    /// Tier 3 S10a (G3b-1): closed to joiners for the rest of this run (`close_to_joiners`).
    #[cfg(not(target_arch = "wasm32"))]
    closed_to_joiners: bool,

    /// Operator-private session telemetry (Spec B §6 / Spec C). Records verified
    /// player connect/disconnect **only when the operator opts into a tracking
    /// privacy level** — the default `None` records nothing. Never leaves the box.
    #[cfg(not(target_arch = "wasm32"))]
    session_log: crate::console_telemetry::SessionLog,
    /// Where the session log is persisted (the identity dir); `None` until the
    /// operator wires it via [`HostedServer::set_telemetry`].
    #[cfg(not(target_arch = "wasm32"))]
    telemetry_dir: Option<std::path::PathBuf>,
    /// Active privacy level governing whether/how long sessions are kept (Spec C).
    #[cfg(not(target_arch = "wasm32"))]
    privacy_level: crate::privacy::PrivacyLevel,
    /// Cached operator console settings (server name / capacity / announce /
    /// privacy), refreshed alongside telemetry. Feeds the operator snapshot (B-7a).
    #[cfg(not(target_arch = "wasm32"))]
    console_settings: crate::console_settings::ConsoleSettings,

    /// LAN-discovery broadcaster. Native-only because it binds a UDP socket.
    #[cfg(not(target_arch = "wasm32"))]
    broadcaster: Option<crate::discovery::ServerBroadcaster>,
    /// QUIC accept thread feeds new transports through this channel.
    #[cfg(not(target_arch = "wasm32"))]
    remote_rx: Option<mpsc::Receiver<Box<dyn ServerTransport>>>,
    /// Current remote-player count (shared with the accept thread so it
    /// stops accepting once we're full and starts again on disconnect).
    #[cfg(not(target_arch = "wasm32"))]
    current_remote: Arc<AtomicUsize>,
    /// Shutdown signal for the QUIC accept thread.
    #[cfg(not(target_arch = "wasm32"))]
    shutdown: Arc<AtomicBool>,
    /// Handle to the QUIC accept thread (if spawned).
    #[cfg(not(target_arch = "wasm32"))]
    quic_thread: Option<thread::JoinHandle<()>>,
    /// The Fray room and its pump, on the [`RemoteTransport::Fray`] path.
    #[cfg(not(target_arch = "wasm32"))]
    fray_host: Option<crate::fray_transport::FrayHost>,

    /// World chat §4 — the attached room, if any (`/room join`). The room is
    /// a member of the world's conversation, not a bypass of it — mirroring
    /// runs the same tier rule as in-world delivery (`crate::world_room`).
    /// Native only: there is no subprocess and no chat on web at all
    /// (spec §0/§6).
    #[cfg(not(target_arch = "wasm32"))]
    world_room: Option<Box<dyn crate::world_room::WorldRoom + Send>>,
    /// The room's own roster, refreshed every tick from `world_room.members()`
    /// (§4.2) so outbound mirroring has the speaker's classification of each
    /// member without needing a second live call into the trait object mid-tick.
    #[cfg(not(target_arch = "wasm32"))]
    room_members: Vec<crate::world_room::RosterMember>,
    /// The link we attached with, for `/room` status + `/room invite`. Kept
    /// here rather than asked of the trait — `WorldRoom` has no `invite()`;
    /// printing the link we already hold is enough, and `/room rotate` is
    /// deliberately out of scope (rotation is a keeper operation; we join as
    /// a member, not the keeper).
    #[cfg(not(target_arch = "wasm32"))]
    room_link: Option<String>,
    /// The relays we attached with (post-lint), for `/room` status.
    #[cfg(not(target_arch = "wasm32"))]
    room_relays: Vec<String>,
}

/// `/room` status snapshot (spec §4.5). A plain data struct so
/// `hosted_server.rs` stays free of chat-line formatting — the caller (the
/// game loop, which owns `self.chat`) turns this into a line.
#[cfg(not(target_arch = "wasm32"))]
pub struct RoomStatus {
    pub attached: bool,
    pub link: Option<String>,
    pub member_count: usize,
    pub relays: Vec<String>,
}

/// Review fix (Task 13) — the authoritative server-side reach gate for a
/// block change, distance-squared-based to match the call site. Before this
/// fix the gate was a flat `(5.0 + 0.5) * (5.0 + 0.5)` constant with no
/// knowledge of held items at all, so a Reach Claw's `+REACH_CLAW_BONUS`
/// (client-side `GameState::effective_reach`) never applied in any real
/// multiplayer/hosted session — every block change beyond ~5.5 blocks was
/// silently dropped, Reach Claw or not (single-player is unaffected since it
/// bypasses `HostedServer` entirely).
///
/// `held_kind`/`held_id` are the same wire-form fields already live on
/// `ServerPlayer` (populated from the client's `InputPacket` every tick, just
/// above the call site) — no new persisted state. Decodes them through
/// `protocol::ItemRef::from_wire` and reuses
/// `game_loop::reach_bonus_for_item_ref` so the server applies exactly the
/// bonus rule the client already computes, rather than duplicating the match
/// arm on `MaterialId::ReachClaw`.
///
/// BRIDGE: Anti-cheat regression fix. `held_kind`/`held_id` for a
/// server-simulated (remote) player are relayed straight from that client's
/// `InputPacket` with no possession check — the server keeps no
/// authoritative inventory for remote players (see
/// `server_player_item_ref`'s doc comment: their server-side `inventory` is
/// only the server's drifting shadow of theirs, C1). A modified remote client could claim
/// `MaterialId::ReachClaw` every tick and get the full `REACH_CLAW_BONUS` on
/// every block edit with nothing backing the claim. `server_simulated` gates
/// the bonus: `false` (local/position-trusted, same process as the host) is
/// the only case where the claimed held item is honoured, matching the
/// existing position-trust model for that path (`sp.player.pos` is likewise
/// taken verbatim from the local InputPacket). `true` (remote) forces the
/// flat base cap regardless of the claimed item. Replace this gate with the
/// full tool-aware bonus for remote players once remote inventories become
/// server-authoritative (tracked in the CLAUDE.md known-debt list alongside
/// the rest of the server-side inventory/crafting bridge).
///
/// C3d run 10 (run-9b review MEDIUM-2) — a joiner's block edit no longer
/// passes a claim: `validate_block_edit` reads the held item from the
/// server's own copy of the edit's slot and passes `held_is_claim = false`,
/// so a Reach Claw the copy holds counts in both modes. `held_is_claim`
/// (the old `server_simulated`) still forces the base cap where the item is
/// only an input's word.
/// Tier 3 S6b-2 (§4.3 step 2) — a joined build's anchor is in reach of `eye`, by the edit rule for what hotbar
/// slot `hotbar_slot` of `inv` holds, and inside the world's bounds (checked before any arithmetic). One rule for
/// the host's judge and the client's own check before it uploads anything.
pub(crate) fn build_anchor_within_reach(eye: glam::Vec3, anchor: [i32; 3], inv: &crate::inventory::Inventory, hotbar_slot: u8) -> bool {
    let [x, y, z] = anchor;
    let bound = BUILD_ANCHOR_BOUND as u32;
    if x.unsigned_abs() > bound || z.unsigned_abs() > bound || !(0..crate::world::WORLD_HEIGHT).contains(&y) {
        return false;
    }
    let (kind, id) = inv.slot(usize::from(hotbar_slot)).map_or(protocol::ItemRef::Empty.to_wire(), |s| crate::inventory::item_to_ref(&s.item).to_wire());
    let centre = glam::Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
    block_change_within_reach((centre - eye).length_squared(), kind, id, false)
}

/// The furthest a joined build's anchor may be from the origin on x and z.
pub(crate) const BUILD_ANCHOR_BOUND: i32 = 30_000_000;

pub(crate) fn block_change_within_reach(
    dist_sq: f32,
    held_kind: u8,
    held_id: u16,
    held_is_claim: bool,
) -> bool {
    // Measured eye → block centre while the client ray-casts eye → block
    // FACE: up to sqrt(3)/2 further, plus ~0.5 of movement / queue lag
    // (review S4).
    const REACH_MARGIN: f32 = 0.87 + 0.5;
    let bonus = if held_is_claim {
        0.0
    } else {
        crate::game_loop::reach_bonus_for_item_ref(protocol::ItemRef::from_wire(
            held_kind, held_id,
        ))
    };
    let limit = super::REACH_DISTANCE + REACH_MARGIN + bonus;
    dist_sq <= limit * limit
}

fn sp_inventory_is_strict(players: &[crate::server::ServerPlayer], i: usize) -> bool {
    players.get(i).is_some_and(|sp| sp.server_simulated && sp.inventory_mode == crate::action_identity::InventoryMode::Strict)
}

impl HostedServer {
    /// Start a hosted server. The shared body behind [`HostedServer::start`]
    /// (LAN / dedicated — the accept thread binds its own socket) and
    /// [`HostedServer::start_online`] (online play by contact — the accept
    /// thread adopts a socket the caller already bound and punched from).
    ///
    /// `num_local_players`: how many local players (1 for solo, 2 for split-screen host)
    /// `server_name`: world folder / LAN discovery name
    /// `seed`: world seed — threaded into `GameServer` so hosted terrain matches
    ///         the client (#8). Callers pass `load_world_meta(folder).seed`.
    /// `max_remote_players`: upper bound on inbound remote clients (0 = local only).
    ///                       On WASM this value is clamped to 0 because no network runtime exists.
    /// `remote_transport`: QUIC (native LAN "Host Game") or WebSocket (dedicated server).
    /// `prebound`: `Some(socket)` on the online path — quinn adopts it and the
    ///             listening port is that socket's port, because that is the
    ///             port already inside the candidates the peer was sent.
    /// `host_world`: [`HostWorld::Lent`] when a host client will lend its
    ///             world every tick (the server then loads no world of its
    ///             own), [`HostWorld::Owned`] otherwise.
    fn start_inner(
        num_local_players: usize,
        server_name: String,
        seed: u32,
        max_remote_players: usize,
        remote_transport: RemoteTransport,
        #[cfg(not(target_arch = "wasm32"))] prebound: Option<std::net::UdpSocket>,
        host_world: HostWorld,
    ) -> Result<Self, String> {
        // A lent world is a host CLIENT's: there must be one to lend it.
        if host_world == HostWorld::Lent && num_local_players == 0 {
            return Err("a lent-world server needs a host client (at least one local player)".to_string());
        }
        // D3 — a local-only authority takes no remote seat and no socket.
        if remote_transport == RemoteTransport::None {
            if max_remote_players > 0 {
                return Err("a local-only server takes no remote players".to_string());
            }
            #[cfg(not(target_arch = "wasm32"))]
            if prebound.is_some() {
                return Err("a local-only server takes no socket".to_string());
            }
            if num_local_players == 0 {
                return Err("a local-only server needs at least one local seat".to_string());
            }
        }
        let local_only = remote_transport == RemoteTransport::None;
        // Effective listening port. An online host bound its own socket before
        // gathering candidates, so the port is whatever the OS gave it — and it
        // MUST be that one, because that is the port already inside the
        // candidates the peer was sent. Otherwise: QUIC uses the fixed
        // SERVER_PORT; the dedicated WebSocket server uses its configured port.
        #[cfg(not(target_arch = "wasm32"))]
        let port = match (&prebound, remote_transport) {
            (Some(s), _) => s
                .local_addr()
                .map_err(|e| format!("pre-bound socket has no address: {e}"))?
                .port(),
            (None, RemoteTransport::Quic) => protocol::SERVER_PORT,
            (None, RemoteTransport::WebSocket { port }) => port,
            // Fray binds an ephemeral port; `poll_fray_start` records it once the room listens.
            (None, RemoteTransport::Fray) => 0,
            // A Keep world listens on nothing.
            (None, RemoteTransport::KeepPipe) => 0,
            // A local-only authority (D3) listens on nothing.
            (None, RemoteTransport::None) => 0,
        };
        #[cfg(target_arch = "wasm32")]
        let port = match remote_transport {
            RemoteTransport::Quic => protocol::SERVER_PORT,
            RemoteTransport::WebSocket { port } => port,
            RemoteTransport::Fray | RemoteTransport::None => 0,
        };
        // LAN "Host Game" (T2-10): bind the UDP port NOW, on this thread, and hand
        // the socket to the accept thread. Binding inside that thread meant a
        // taken port was only a log line while the caller carried on as if hosting
        // had worked; this way it is an `Err` with a reason the player can read.
        // `create_server_endpoint` binds the same way, so behaviour is otherwise
        // unchanged. Skipped when the caller pre-bound (online) or no accept
        // thread will run (no remote slots).
        #[cfg(not(target_arch = "wasm32"))]
        let prebound = match (prebound, remote_transport) {
            (None, RemoteTransport::Quic) if max_remote_players > 0 => {
                Some(crate::lan_host::bind_lan_socket(port)?)
            }
            (other, _) => other,
        };
        let name_clone = server_name.clone();

        // Clamp max_remote_players to 0 on WASM — no network stack.
        #[cfg(target_arch = "wasm32")]
        let max_remote_players = {
            let _ = max_remote_players;
            0usize
        };

        // Local transports: one channel pair per local player.
        let mut local_transports = Vec::with_capacity(num_local_players);
        let mut transports: Vec<Box<dyn ServerTransport>> = Vec::with_capacity(num_local_players);
        for _ in 0..num_local_players {
            let (server_side, client_side) = transport::channel_pair();
            transports.push(Box::new(server_side));
            local_transports.push(client_side);
        }

        // Seed GameServer with local players only. Remote players are
        // appended on connect (see `tick`). #8 — thread the world's real seed
        // through so hosted terrain matches the client's biome_gen (was pinned
        // to 42, so every LAN-hosted world regenerated identically regardless
        // of the chosen/persisted seed). The caller passes the same value the
        // client uses (load_world_meta(folder).seed).
        let mut server = crate::server::GameServer::new(num_local_players, name_clone.clone(), seed);
        // T1-3 — the server ticks the block machines (pistons, furnaces,
        // crops, hoppers, …; `block_machines.rs`) and server projectiles only
        // when no local host client does. Invariant: 0 local players ⇔ no
        // host client — every client host path (LAN Host Game, online host)
        // starts with ≥ 1, and the dedicated server (`server_main`, the
        // WebSocket dedicated path) starts with 0. A lent world's machines
        // are the host client's, so this is never set on a lending server.
        server.simulates_block_machines = num_local_players == 0;
        // Only a world open to joiners counts toward a Plot owner's 60 days.
        server.open_to_joiners = !local_only;
        // D4 slice 2 — an owned world's lightning is its server's only with no
        // host client (dedicated); an owning `--no-lend` host's client rolls
        // its own and sends the fires as edits. A lent world's strikes are the
        // server's whatever this says (`GameServer::run_clock_phase`).
        server.rolls_lightning = num_local_players == 0;
        // Review D2b MEDIUM-2 — is the animal life a joiner's interactions
        // rely on (breeding, Leads, pets following) simulated on this
        // server's world? D4 slice 3: yes, on every kind — the server's tick
        // runs the shared mob simulation (`sim_mobs`) on the world it owns
        // or is lent.
        server.animal_life_simulated = true;
        assign_column_loading(&mut server, num_local_players, host_world);
        // Tier 3 S6a (decision 2) — an owning server with local seats (a `--no-lend` host) is one of a
        // two-world host's two worlds: its keep sleeps. Set before the load generates any column.
        if host_world == HostWorld::Owned && num_local_players > 0 {
            server.world.plan_keep.set_role(crate::plan_keep::KeepRole::Asleep);
        }
        // W15 — a Library is begun only in a world that stays on without its owner, and only the server knows it does.
        if stays_on_without_its_owner(host_world, num_local_players) {
            server.world.works.set_always_on();
        }
        match host_world {
            // A world on disk that fails to load is refused here — before the
            // accept thread starts or anything is saved — never replaced by a
            // fresh world (Spec 02 §8.4). The error names the file and why.
            HostWorld::Owned => server.initial_load()?,
            // D1 — the host client loads the one world (and refuses a damaged
            // one itself, leaving the world, which drops this server). Only
            // the meta rules and the saved players are read here.
            HostWorld::Lent => server.initial_load_lent(),
        }
        // The dedicated streamer's spawn anchor follows the computed world
        // spawn (`world_spawn` records its column) from boot, not only from
        // the first join.
        if server.column_streamer.is_some() {
            server.world_spawn();
        }

        // Pull difficulty from the world meta for JoinAccept and UI wiring.
        // play_mode is sourced from GameServer.play_mode (set by initial_load).
        let meta = crate::save::load_world_meta(&name_clone);
        let difficulty = meta.difficulty.clone();

        // The local player's identity comes from their own sign-in on this
        // machine, not from a JoinRequest — local slots skip the handshake
        // entirely (`handshake_done` is pre-seeded `true` just below). Without
        // this, the person hosting the world has no `verified_pubkey` and so,
        // by the no-chat-without-a-verified-key rule (world-chat spec §3.5),
        // cannot use the chat they are hosting. That is not the rule doing its
        // job — it is the rule being asked about a path it was not written for.
        //
        // This is not a client assertion: it is read from this machine's own
        // cached sign-in, and the Charter ceiling still binds to that identity,
        // so a child hosting a world is no less governed than one joining it.
        //
        // Slot 0 only. Split-screen players 2..n share a single sign-in and
        // have no identity of their own, so they get no chat — they are on the
        // same sofa and can speak out loud.
        // World chat (Phase 3) — the operator's tightening policy, resolved once
        // here and threaded through both to this local-join computation and to
        // the struct field below. Defaults to `Anyone`; the dedicated server
        // overrides it post-construction via `set_chat_level`. Native-only: no
        // Charter bridge and no chat on web at all (§0/§6).
        #[cfg(not(target_arch = "wasm32"))]
        let operator_comms = crate::comms::CommsLevel::Anyone;

        // D3 — a local-only authority reads no identity, Charter or contacts
        // book: nobody can join it, and solo chat stays a local echo.
        if !local_only
            && let (Some(pk), Some(sp)) = (
                crate::server::local_identity_pubkey(crate::save::current_owner_pubkey().as_deref()),
                server.players.get_mut(0),
            )
        {
            sp.verified_pubkey = Some(pk);
            // World chat (Phase 3) — resolved at join, never cached (§2.5,
            // §3.3): the Charter ceiling for this verified pubkey, tightened
            // by the operator's policy. Native-only — the Charter bridge reads
            // a local file via native-only crypto, and there is no sign-in (so
            // no verified key, so no chat regardless of `comms`) on the web
            // taster in the first place.
            // Tier 3 S10a (G3b-1): this machine's household has its say through
            // `capability::can` (`chat_rules::own_seat_level`, the policy file
            // folded in behind it), and the seat's tier map is the book with
            // the household's approvals applied. Re-resolved whenever the
            // household changes (`resolve_host_seat_chat`).
            #[cfg(not(target_arch = "wasm32"))]
            {
                // World chat (Phase 4) — this machine's local contacts book,
                // if a guardian has dropped a Kenspeckle export in the config
                // dir (`contacts::load_local_book`, §3.2). Best-effort: an
                // absent or unreadable book leaves `contacts` empty, which is
                // safe by construction (`ServerPlayer::tier_of` falls back to
                // `Stranger`), so the tier rule has real data to read when it
                // exists and simply talks to nobody when it doesn't.
                let book = crate::contacts::load_book(
                    &crate::persona_store::BookSource::for_local_seats(num_local_players).stores(),
                );
                let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
                host_seat_chat(
                    sp,
                    store.household(),
                    &book,
                    crate::charter::file_entry(&pk),
                    operator_comms,
                    crate::keeps::unix_now(),
                );
            }
        }

        let handshake_done = vec![true; num_local_players];
        let disconnected = vec![false; num_local_players];

        #[cfg(not(target_arch = "wasm32"))]
        let (broadcaster, remote_rx, current_remote, shutdown, quic_thread) = {
            // LAN UDP discovery only makes sense for the QUIC peer-host path; the
            // dedicated WebSocket server is reached by URL, not broadcast.
            // Fray sends its own LAN beacon.
            let broadcaster = match remote_transport {
                RemoteTransport::Quic => Some(crate::discovery::ServerBroadcaster::new(port)),
                RemoteTransport::WebSocket { .. }
                | RemoteTransport::Fray
                | RemoteTransport::KeepPipe
                | RemoteTransport::None => None,
            };
            let current_remote = Arc::new(AtomicUsize::new(0));
            let shutdown = Arc::new(AtomicBool::new(false));

            // A Fray room's pump feeds the channel instead: `start_fray_host`
            // attaches both. So does a Keep's pipe (`start_keep_world`).
            if max_remote_players > 0
                && !matches!(
                    remote_transport,
                    RemoteTransport::Fray | RemoteTransport::KeepPipe | RemoteTransport::None
                )
            {
                let (tx, rx) = mpsc::channel::<Box<dyn ServerTransport>>();
                // `quic_thread` holds whichever accept thread we spawned (the
                // field name is historical — it may be the QUIC or the WS one).
                let handle = match remote_transport {
                    RemoteTransport::Quic => spawn_quic_accept_thread(
                        port,
                        max_remote_players,
                        current_remote.clone(),
                        shutdown.clone(),
                        tx,
                        prebound,
                    )?,
                    RemoteTransport::WebSocket { port: ws_port } => {
                        crate::ws_transport::spawn_ws_accept_thread(
                            ws_port,
                            max_remote_players,
                            current_remote.clone(),
                            shutdown.clone(),
                            tx,
                        )?
                    }
                    RemoteTransport::Fray | RemoteTransport::KeepPipe | RemoteTransport::None => {
                        unreachable!("a Fray room, a Keep's pipe or a local-only server has no accept thread")
                    }
                };
                (broadcaster, Some(rx), current_remote, shutdown, Some(handle))
            } else {
                (broadcaster, None, current_remote, shutdown, None)
            }
        };

        log::info!(
            "Hosted server started: '{}' with {} local player(s), max remote = {}",
            server_name,
            num_local_players,
            max_remote_players
        );

        Ok(HostedServer {
            local_only,
            inventory_mode: crate::action_identity::InventoryMode::Mirror,
            local_transports,
            server,
            transports,
            handshake_done,
            disconnected,
            attached_tick: vec![0; num_local_players],
            inbound: (0..num_local_players).map(|_| transport::InboundQueue::default()).collect(),
            edit_queues: (0..num_local_players).map(|_| Default::default()).collect(),
            pending_block_changes: Vec::new(),
            host_world,
            #[cfg(not(target_arch = "wasm32"))]
            local_gameplay_preparation: None,
            #[cfg(not(target_arch = "wasm32"))]
            local_gameplay_waiting_deaths: false,
            lent_sim_changes: Vec::new(),
            lent_edit_cells: Vec::new(),
            lent_ids_reset: false,
            #[cfg(not(target_arch = "wasm32"))]
            deferred_kicks: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            access_recheck_pending: false,
            #[cfg(not(target_arch = "wasm32"))]
            deferred_overflow: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            handover: None,
            attachments_started: false,
            // Local slots ride an in-process channel: unbudgeted outboxes.
            outboxes: (0..num_local_players)
                .map(|_| crate::state_outbox::ClientOutbox::new(false))
                .collect(),
            chunk_pushes: (0..num_local_players)
                .map(|_| crate::chunk_push::ClientChunkPush::default())
                .collect(),
            people_sent: (0..num_local_players).map(|_| Default::default()).collect(),
            place_sent: (0..num_local_players).map(|_| Default::default()).collect(),
            gate_sent: (0..num_local_players).map(|_| Default::default()).collect(),
            line_contacts: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            line_reader: Box::new(crate::gates_host::read_line_contacts),
            hearth_slots: (0..num_local_players).map(|_| Default::default()).collect(),
            #[cfg(not(target_arch = "wasm32"))]
            plan_bodies: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            plan_uploads: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            kept_designs: None,
            work_slots: (0..num_local_players).map(|_| Default::default()).collect(),
            chunk_sync: crate::chunk_push::chunk_sync(),
            verdicts: crate::chunk_verdict::Verdicts::default(),
            // Tests count verdicts, never time them: the time cap would make
            // how many a tick decides depend on the machine's load.
            verdict_budget: {
                let budget = crate::chunk_verdict::VerdictBudget::for_server(host_world == HostWorld::Lent);
                if cfg!(test) {
                    crate::chunk_verdict::VerdictBudget { time: std::time::Duration::MAX, ..budget }
                } else {
                    budget
                }
            },
            #[cfg(test)]
            verdicts_last_tick: 0,
            #[cfg(test)]
            column_mismatch_warnings: 0,
            #[cfg(test)]
            chunk_push_off: false,
            server_tick: 0,
            entity_broadcast: crate::entity_broadcast::EntityBroadcast::new(),
            entity_interest: (0..num_local_players).map(|_| Default::default()).collect(),
            num_local_players,
            max_remote_players,
            port,
            server_name,
            difficulty,
            #[cfg(not(target_arch = "wasm32"))]
            challenges: signet::ChallengeTable::default(),
            // QUIC and Fray hosts require sign-in (verified identity
            // deliverable): a Fray join, by LAN room or room code, gets the
            // same Signet challenge a LAN QUIC join always has.
            // A WebSocket host starts open only until `set_access_policy` runs;
            // the dedicated server applies its (sign-in-by-default) policy at
            // boot, before the main loop processes its first join. A Keep
            // world requires it too: its gate needs a verified persona.
            #[cfg(not(target_arch = "wasm32"))]
            require_signin: matches!(
                remote_transport,
                RemoteTransport::Quic | RemoteTransport::Fray | RemoteTransport::KeepPipe
            ),
            #[cfg(not(target_arch = "wasm32"))]
            keep_world: remote_transport == RemoteTransport::KeepPipe,
            #[cfg(not(target_arch = "wasm32"))]
            keep_holds: std::collections::BTreeMap::new(),
            awaiting_join_request: std::collections::BTreeSet::new(),
            // Set by the dedicated server after `start` via `set_identity`.
            #[cfg(not(target_arch = "wasm32"))]
            identity: None,
            // Set by the dedicated server after `start` via `set_ws_public_hosts`.
            #[cfg(not(target_arch = "wasm32"))]
            ws_public_hosts: Default::default(),
            // Set by the dedicated server after `start` via `set_access_policy`.
            #[cfg(not(target_arch = "wasm32"))]
            allow: crate::access_policy::Allow::Open,
            #[cfg(not(target_arch = "wasm32"))]
            blocklist: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            book_source: crate::persona_store::BookSource::for_local_seats(num_local_players),
            #[cfg(not(target_arch = "wasm32"))]
            doors: None,
            #[cfg(not(target_arch = "wasm32"))]
            operator_comms,
            #[cfg(not(target_arch = "wasm32"))]
            closed_to_joiners: false,
            #[cfg(not(target_arch = "wasm32"))]
            session_log: crate::console_telemetry::SessionLog::default(),
            #[cfg(not(target_arch = "wasm32"))]
            telemetry_dir: None,
            #[cfg(not(target_arch = "wasm32"))]
            privacy_level: crate::privacy::PrivacyLevel::None,
            #[cfg(not(target_arch = "wasm32"))]
            console_settings: crate::console_settings::ConsoleSettings::default(),
            #[cfg(not(target_arch = "wasm32"))]
            broadcaster,
            #[cfg(not(target_arch = "wasm32"))]
            remote_rx,
            #[cfg(not(target_arch = "wasm32"))]
            current_remote,
            #[cfg(not(target_arch = "wasm32"))]
            shutdown,
            #[cfg(not(target_arch = "wasm32"))]
            quic_thread,
            #[cfg(not(target_arch = "wasm32"))]
            fray_host: None,
            // No room attached at start. `/room join` attaches one.
            #[cfg(not(target_arch = "wasm32"))]
            world_room: None,
            #[cfg(not(target_arch = "wasm32"))]
            room_members: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            room_link: None,
            #[cfg(not(target_arch = "wasm32"))]
            room_relays: Vec::new(),
        })
    }

    /// Start a hosted server (LAN / dedicated). On the QUIC LAN path (with at
    /// least one remote slot) the UDP game port is bound **here, synchronously**
    /// and the socket handed to the accept thread, so a taken port is an `Err`
    /// with a readable reason (T2-10); the WebSocket dedicated server binds in
    /// its own accept thread as before.
    ///
    /// The server owns (loads and simulates) its world: the dedicated server,
    /// and the test rigs. A host client starts through [`Self::start_host`].
    pub fn start(
        num_local_players: usize,
        server_name: String,
        seed: u32,
        max_remote_players: usize,
        remote_transport: RemoteTransport,
    ) -> Result<Self, String> {
        Self::start_inner(
            num_local_players,
            server_name,
            seed,
            max_remote_players,
            remote_transport,
            #[cfg(not(target_arch = "wasm32"))]
            None,
            HostWorld::Owned,
        )
    }

    /// Start the server a host client (LAN Host Game) embeds. `host_world` is
    /// [`host_world_mode`] in the game: [`HostWorld::Lent`] unless the player
    /// passed `--no-lend`. "Host Game" itself now hosts through
    /// [`Self::start_fray_host`]; tests still start plain hosts here.
    #[cfg_attr(not(test), expect(dead_code, reason = "Host Game uses start_fray_host since B-2; test rigs use this"))]
    pub fn start_host(
        num_local_players: usize,
        server_name: String,
        seed: u32,
        max_remote_players: usize,
        remote_transport: RemoteTransport,
        host_world: HostWorld,
    ) -> Result<Self, String> {
        Self::start_inner(
            num_local_players,
            server_name,
            seed,
            max_remote_players,
            remote_transport,
            #[cfg(not(target_arch = "wasm32"))]
            None,
            host_world,
        )
    }

    /// D3 `--solo-hosted` — the local authority single-player runs through:
    /// [`RemoteTransport::None`] on [`HostWorld::Lent`], so the client lends
    /// its one world every tick exactly as a LAN host does, with no network
    /// effect at all. One loopback seat (seat 0, the input/loopback a host
    /// client already drives); split-screen seats 2-4 are added behind a
    /// [`transport::NullServerTransport`] by the first
    /// [`Self::sync_local_slots`], so no seat has an unread channel.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web never routes through one
    pub fn start_solo(server_name: String, seed: u32) -> Result<Self, String> {
        Self::start_inner(
            1,
            server_name,
            seed,
            0,
            RemoteTransport::None,
            #[cfg(not(target_arch = "wasm32"))]
            None,
            HostWorld::Lent,
        )
    }

    /// D3 — a local-only authority ([`RemoteTransport::None`]): no remote
    /// slot can exist, nothing listens, and nothing is announced. Predicates
    /// that mean "is this session networked" read this; ones that mean "is
    /// there an authority" read the server's presence.
    pub fn local_only(&self) -> bool {
        self.local_only
    }

    /// Test-only: how many ticks this server has run.
    #[cfg(test)]
    pub(crate) fn server_tick_for_test(&self) -> u64 {
        self.server_tick
    }

    /// D3 — a local-only authority takes its host client's live rules (play
    /// mode, difficulty, explosives, fire spread) rather than the meta's: the
    /// pause menu and scenarios change them in the client first.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the web never routes through one
    pub fn align_local_rules(
        &mut self,
        play_mode: crate::play_mode::PlayMode,
        difficulty: &str,
        explosives_enabled: bool,
        fire_spread_enabled: bool,
    ) {
        if self.server.play_mode != play_mode {
            self.server.set_play_mode(play_mode);
        }
        if self.difficulty != difficulty {
            self.difficulty = difficulty.to_string();
            self.server.difficulty = crate::survival::Difficulty::from_meta_str(difficulty);
        }
        self.server.explosives_enabled = explosives_enabled;
        self.server.fire_spread_enabled = fire_spread_enabled;
    }

    /// Start the server a host client embeds for "Host Game", hosting through
    /// Fray: a LAN beacon on this network, and a room code published on the
    /// player's own `relays` ("Your relays") and nowhere else (no fallback to
    /// Fray's defaults: red line 2). Joiners go through the same Signet
    /// challenge as every QUIC join, and `blocked` (the player's Signet
    /// blocklist) is refused whatever they sign, as the online host does.
    ///
    /// Returns at once: the room reports listening, or failing, a moment later
    /// (with relays set it first asks the router and a STUN server, which takes
    /// seconds), so the caller reads [`Self::poll_fray_start`] each frame
    /// instead of freezing the game here. A code that cannot be published is not
    /// a failure: the room is then on this network only, and the host panel
    /// says so.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start_fray_host(
        num_local_players: usize,
        server_name: String,
        seed: u32,
        max_remote_players: usize,
        host_world: HostWorld,
        relays: &[String],
        blocked: Vec<[u8; 32]>,
    ) -> Result<Self, String> {
        let cfg = crate::fray_play::play_config(relays);
        let id = crate::fray_play::session_identity();
        Self::start_fray_host_with(
            num_local_players,
            server_name,
            seed,
            max_remote_players,
            host_world,
            blocked,
            crate::join_rules::HostDoors::for_this_machine(),
            |room| decented_net::host(&cfg, &id, room),
        )
    }

    /// [`Self::start_fray_host`] with the room started by `open_room` (tests
    /// start it on a private beacon port, or over an in-process relay).
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)] // the room's inputs, and its doors (Tier 3 S10a)
    pub(crate) fn start_fray_host_with(
        num_local_players: usize,
        server_name: String,
        seed: u32,
        max_remote_players: usize,
        host_world: HostWorld,
        blocked: Vec<[u8; 32]>,
        doors: crate::join_rules::HostDoors,
        open_room: impl FnOnce(decented_net::RoomInfo) -> decented_net::HostHandle,
    ) -> Result<Self, String> {
        if max_remote_players == 0 {
            return Err("a hosted room needs at least one remote slot".to_string());
        }
        let mut server = Self::start_inner(
            num_local_players,
            server_name,
            seed,
            max_remote_players,
            RemoteTransport::Fray,
            None,
            host_world,
        )?;
        // Sign-in stays required (decision 3) and the player's Signet blocks are
        // refused, as the online host refuses them. There is no allowlist: the
        // doors decide who else is seated (Tier 3 S10a decision 16: the code and
        // invite doors seat only the host's book, the LAN door only where
        // `LanPlay` is allowed). Both are set before the room exists, so no join
        // can be seated without them.
        server.set_access_policy(true, crate::access_policy::Allow::Open, blocked);
        server.doors = Some(doors);
        // Fray counts the host's own seat in the room's size, and refuses a
        // joiner past it, as the QUIC accept thread did.
        // Not the world's folder name: Fray hands the room's name to anyone
        // who reaches it, code holders included, before the Signet challenge.
        let room = decented_net::RoomInfo {
            name: crate::fray_play::ROOM_NAME.to_string(),
            max_players: u8::try_from(num_local_players + max_remote_players).unwrap_or(u8::MAX),
        };
        let (tx, rx) = mpsc::channel();
        server.remote_rx = Some(rx);
        server.fray_host = Some(crate::fray_transport::FrayHost::start(open_room(room), tx));
        Ok(server)
    }

    /// `--keep-world` (`keep_world`): the world of a home Keep. The server owns
    /// its world and has no local player, as the dedicated server, but opens
    /// no socket: the Keep's pipe hands each joiner over on `joiners` (a
    /// `keep_pipe::PipeServerTransport` whose channel binding is the one the
    /// Keep passed). Every join goes through the same Signet challenge and
    /// verification as a Fray join, over that binding, and then waits for the
    /// Keep's gate (`ServerTransport::ask_gate`). Sign-in is required, and the
    /// server has no allowlist or blocks of its own: the Keep decides who plays.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start_keep_world(
        world: String,
        seed: u32,
        max_players: usize,
        joiners: mpsc::Receiver<Box<dyn ServerTransport>>,
    ) -> Result<Self, String> {
        let mut server = Self::start_inner(
            0,
            world,
            seed,
            max_players.max(1),
            RemoteTransport::KeepPipe,
            None,
            HostWorld::Owned,
        )?;
        server.set_access_policy(true, crate::access_policy::Allow::Open, Vec::new());
        server.remote_rx = Some(joiners);
        Ok(server)
    }

    /// `--keep-world`: take the Keep's answers to the joins held for its gate.
    /// A yes puts the held `JoinRequest` back at the front of the slot's queue
    /// (read this tick, with the identity verified from it); a no frees the
    /// slot with the gate's reason, which the joiner is told as any refused
    /// join is.
    #[cfg(not(target_arch = "wasm32"))]
    fn take_keep_gate_answers(&mut self) {
        let waiting: Vec<usize> =
            self.keep_holds.iter().filter(|(_, hold)| !hold.admitted).map(|(&slot, _)| slot).collect();
        for i in waiting {
            if self.disconnected.get(i).copied().unwrap_or(true) {
                self.keep_holds.remove(&i);
                continue;
            }
            match self.transports[i].gate_verdict() {
                None => {}
                Some(Ok(())) => {
                    log::info!("Slot {i}: the Keep's gate let the join in");
                    if let Some(hold) = self.keep_holds.get_mut(&i) {
                        hold.admitted = true;
                        let packet = hold.packet.clone();
                        self.inbound[i].push_front(packet);
                    }
                }
                Some(Err(reason)) => {
                    log::info!("Slot {i}: the Keep's gate refused the join: {reason}");
                    self.keep_holds.remove(&i);
                    let _ = self.release_slot(i, Some(&reason));
                }
            }
        }
    }

    /// `--keep-world`: the identity verified for slot `i`'s held join, if the
    /// Keep's gate has let it in (taken: the hold ends here).
    #[cfg(not(target_arch = "wasm32"))]
    fn take_keep_admission(&mut self, i: usize) -> Option<JoinIdentity> {
        if !self.keep_holds.get(&i).is_some_and(|hold| hold.admitted) {
            return None;
        }
        self.keep_holds.remove(&i).map(|hold| hold.identity)
    }

    /// `--keep-world`: whether slot `i`'s join is held, waiting for the gate.
    #[cfg(not(target_arch = "wasm32"))]
    fn keep_hold_waiting(&self, i: usize) -> bool {
        self.keep_holds.get(&i).is_some_and(|hold| !hold.admitted)
    }

    /// Where a just-started Fray room stands. Never blocks: read it once a
    /// frame until it leaves [`FrayStart::Pending`]. On `Failed` the room is
    /// closed and gone (the server stays, with nobody able to join); on `Ready`
    /// `port` is the room's listening port.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_fray_start(&mut self) -> FrayStart {
        let Some(fray) = self.fray_host.as_ref() else {
            return FrayStart::Failed("the room is closed".to_string());
        };
        if let Some(why) = fray.failure() {
            if let Some(fray) = self.fray_host.take() {
                fray.shutdown();
            }
            return FrayStart::Failed(why);
        }
        if !fray.is_ready() {
            return FrayStart::Pending;
        }
        if let Some(addr) = fray.handle().local_addr() {
            self.port = addr.port();
        }
        FrayStart::Ready
    }

    /// The Fray room this server hosts ("Host Game"), if it hosts one.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn fray_room(&self) -> Option<&crate::fray_transport::FrayHost> {
        self.fray_host.as_ref()
    }

    /// C3d (run 4, run-3 review L3) — the internal inventory-mode selector
    /// (no operator flag yet). Strict is refused on a `--no-lend` host: its
    /// owning server's block entities are overwritten from the host's copy
    /// every tick (`mirror_host_world_state`), so a committed Strict
    /// withdrawal would be put back into the "real" chest — a duplicate. A
    /// dedicated server (no local players) and a lending host may select it.
    #[cfg_attr(not(test), expect(dead_code, reason = "Strict operator flag — exposed at C3d acceptance"))]
    pub fn select_inventory_mode(&mut self, mode: crate::action_identity::InventoryMode) -> Result<(), StrictSelectError> {
        if mode == crate::action_identity::InventoryMode::Strict && self.strict_unsupported_here() {
            return Err(StrictSelectError::NoLendHost);
        }
        self.inventory_mode = mode;
        Ok(())
    }

    /// C3d (run-3 review L3, run-4 review LOW-4) — an owning server with
    /// local players (a `--no-lend` host) mirrors the host's copy of the
    /// world over every commit: Strict can't run on it. Checked at selection
    /// AND at every Strict admission (a local slot can be added later).
    fn strict_unsupported_here(&self) -> bool {
        self.host_world == HostWorld::Owned && self.num_local_players > 0
    }

    /// The inventory mode new connections are admitted with.
    #[cfg_attr(not(test), expect(dead_code, reason = "Strict operator flag — exposed at C3d acceptance"))]
    pub fn inventory_mode(&self) -> crate::action_identity::InventoryMode { self.inventory_mode }

    /// D1 — does this server simulate the host client's lent world (rather
    /// than a copy of its own)?
    pub fn lends_host_world(&self) -> bool {
        self.host_world == HostWorld::Lent
    }

    /// D6, D13 (M1, R-F1-2) — does this server honour a line at all? Only a lending home host does: the
    /// machine that owns the world lends it to this server. A dedicated server (no host seat) and an owning
    /// `--no-lend` host (a BRIDGE) never do, whatever lines their world holds and whatever book reaches them:
    /// a Gate join there is refused with [`crate::gates::NO_LINE`], nobody riding their arches is told of it,
    /// and every viewer is told each saved line's lamp dark and no line (`gates_wire::views_for`).
    pub(crate) fn honours_lines(&self) -> bool {
        self.lends_host_world()
    }

    /// BRIDGE (`--no-lend`, deleted with it): is this a host whose own client
    /// world overwrites this server's Plots every tick
    /// ([`Self::mirror_host_world_state`])? An owning server with a host client.
    pub(crate) fn mirrors_host_plots(&self) -> bool {
        self.host_world == HostWorld::Owned && self.num_local_players > 0
    }

    /// D1 review fix 1 — the column of every connected joiner's server body,
    /// on a world this host lends (empty otherwise; sorted, deduplicated). The
    /// host client's streamer keeps them loaded at the server's sim distance
    /// (`chunk_stream::client_stream_anchors`): the lent world is the only one
    /// the server simulates a joiner on, so a column only the host's players
    /// kept would unload under the joiner when the host walked away. Read
    /// outside the lend window — `players` is never lent.
    pub fn lent_joiner_columns(&self) -> Vec<(i32, i32)> {
        if !self.lends_host_world() {
            return Vec::new();
        }
        let mut cols: Vec<(i32, i32)> = self
            .server
            .players
            .iter()
            .filter(|sp| sp.server_simulated && sp.connected && sp.player.pos.is_finite())
            .map(|sp| crate::chunk_stream::column_of(sp.player.pos))
            .collect();
        cols.sort_unstable();
        cols.dedup();
        cols
    }

    /// Bed and pending Hearth columns for dead joiners. The host's streamer
    /// keeps a 3×3 ring at each, including a dry spot across the Place edge.
    pub(crate) fn lent_respawn_columns(&self, world: &crate::world::World) -> Vec<(i32, i32)> {
        if !self.lends_host_world() {
            return Vec::new();
        }
        let mut cols = Vec::new();
        for sp in &self.server.players {
            if !sp.server_simulated || !sp.connected || !sp.combat.dead {
                continue;
            }
            if sp.spawn_pos.is_finite() {
                cols.push(crate::chunk_stream::column_of(sp.spawn_pos));
            }
            if let Some((x, _, z)) = sp.hearth_return.and_then(|choice| choice.cell(world)) {
                cols.push(crate::chunk_stream::column_of_block(x, z));
            }
        }
        cols.sort_unstable();
        cols.dedup();
        cols
    }

    /// D1 review fix 3 — the host client's local players as it simulated them
    /// this tick, `(position, yaw, pitch, health)` per seat in order. Only
    /// seat 0 sends input over the loopback (its edits and intent ride it),
    /// and hosting starts with ONE local slot, while a split-screen save
    /// loaded for hosting gives the host client more seats. On a lent world
    /// the server runs power (pressure plates), falling blocks and mob
    /// spawning (its anchors) on the host's world from its slots, and joiners
    /// see the local players through them — so every seat needs a slot that
    /// follows it:
    /// - missing slots are added (position-trusted, no input, no sign-in of
    ///   their own — split-screen seats share seat 0's), but only while no
    ///   joiner holds a slot: slot indices are the wire's `player_index` and
    ///   remote slots come after the local ones. The first hosted tick runs
    ///   before any accept, so that is when a multi-seat world grows them;
    /// - a slot whose seat has left (the pause menu's leave) is out of the
    ///   world (`connected` off, not broadcast) until a seat fills it again;
    /// - slot 0 (its input carries it), a joiner's slot and a non-finite
    ///   position are never written.
    pub fn sync_local_slots(&mut self, slots: &[(glam::Vec3, f32, f32, f32)]) {
        if slots.len() > self.num_local_players {
            if self.transports.len() == self.num_local_players {
                while self.num_local_players < slots.len() {
                    let pos = slots[self.num_local_players].0;
                    self.add_local_slot(if pos.is_finite() { pos } else { glam::Vec3::ZERO });
                }
            } else {
                static WARNED: std::sync::atomic::AtomicBool =
                    std::sync::atomic::AtomicBool::new(false);
                if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    log::warn!(
                        "hosting: {} local seats but {} local slots and joiners already \
                         seated; the extra seats are not on the server",
                        slots.len(),
                        self.num_local_players
                    );
                }
            }
        }
        for i in 1..self.num_local_players {
            let seat = slots.get(i);
            self.disconnected[i] = seat.is_none();
            let sp = &mut self.server.players[i];
            sp.connected = seat.is_some();
            let Some(&(pos, yaw, pitch, health)) = seat else {
                continue;
            };
            if sp.server_simulated || !pos.is_finite() {
                continue;
            }
            sp.player.pos = pos;
            sp.yaw = yaw;
            sp.pitch = pitch;
            sp.combat.health = health.clamp(0.0, 20.0);
        }
    }

    /// Tier 3 S8g-2 (plan §8.6) — each of the host's own seats' rope, slot 0 first, as its client
    /// holds it: `(pos, alive, rope)` sampled together in the same loop as `sync_local_slots`'s
    /// positions, on a lending and an owning host alike. Stored as the seat's `trusted_rope` for
    /// the peer list, and dropped if the peer gate (`rope_wire::peer_within_gate`) fails against
    /// that sample's position, or the seat is dead, gone or has no rope. A server-simulated
    /// slot's rope is its body's own.
    pub fn sync_local_ropes(&mut self, seats: &[(glam::Vec3, bool, Option<crate::grapple::Rope>)]) {
        for i in 0..self.num_local_players.min(self.server.players.len()) {
            let sp = &mut self.server.players[i];
            if sp.server_simulated {
                sp.trusted_rope = None;
                continue;
            }
            sp.trusted_rope = seats.get(i).and_then(|&(pos, alive, rope)| {
                let rope = rope.filter(|_| alive && pos.is_finite())?;
                let peer = protocol::PeerRope { index: i as u32, cell: rope.cell.to_array(), face: rope.face };
                (crate::rope_wire::rope_valid(&crate::rope_wire::to_wire(&rope))
                    && crate::rope_wire::peer_within_gate(&peer, pos))
                .then_some(rope)
            });
        }
    }

    /// Tier 3 S8g-2 (plan §8.3, §8.4, §10) — every player's rope as a peer draws it, built once a
    /// tick, roster-wide (the positions it sits beside go to every client already): each present,
    /// living player with a rope (a joiner's server body's, a host seat's `trusted_rope`), as an
    /// index, a cell and a face. An entry is kept only if the receiver's gate keeps it, against
    /// the very position this tick's roster broadcasts, so a valid sender never sends a list a
    /// receiver rejects. Empty when nobody holds a rope ("none").
    pub(crate) fn peer_rope_list(&self) -> Vec<protocol::PeerRope> {
        self.server
            .players
            .iter()
            .enumerate()
            .filter(|(idx, _)| !self.disconnected.get(*idx).copied().unwrap_or(true))
            .filter_map(|(idx, sp)| {
                if sp.combat.dead {
                    return None;
                }
                let rope = if sp.server_simulated { sp.player.rope } else { sp.trusted_rope }?;
                let peer = protocol::PeerRope { index: idx as u32, cell: rope.cell.to_array(), face: rope.face };
                let feet = sp.player.pos;
                (peer.face < 6
                    && crate::rope_wire::cell_in_domain(peer.cell)
                    && feet.is_finite()
                    && crate::rope_wire::peer_within_gate(&peer, feet))
                .then_some(peer)
            })
            .take(protocol::MAX_ROPE_ENTRIES)
            .collect()
    }

    /// MP-D2c-1 — which of the host's own seats ride (its client's
    /// `PlayerSlot::seated`, slot 0 first): broadcast as
    /// `player_flags::SEATED`. Slots past the list are on foot.
    pub fn sync_local_seats(&mut self, seated: &[bool]) {
        for i in 0..self.num_local_players.min(self.server.players.len()) {
            let sp = &mut self.server.players[i];
            if !sp.server_simulated {
                sp.local_seated = seated.get(i).copied().unwrap_or(false);
            }
        }
    }

    /// One more local slot, set up as `start_inner` sets up its local slots
    /// (handshake done, unbudgeted outbox), behind a [`transport::NullServerTransport`]:
    /// the host client feeds it through [`Self::sync_local_slots`] and never
    /// reads it, so `local_transports` (seats with a loopback) may be shorter
    /// than `num_local_players`. Only while no remote slot exists.
    fn add_local_slot(&mut self, pos: glam::Vec3) {
        debug_assert_eq!(self.transports.len(), self.num_local_players, "a joiner holds a slot");
        debug_assert_eq!(self.server.players.len(), self.transports.len());
        self.server.players.push(crate::server::ServerPlayer::new(pos));
        self.transports.push(Box::new(transport::NullServerTransport));
        self.handshake_done.push(true);
        self.disconnected.push(false);
        self.attached_tick.push(self.server_tick);
        self.inbound.push(transport::InboundQueue::default());
        self.edit_queues.push(Default::default());
        self.outboxes.push(crate::state_outbox::ClientOutbox::new(false));
        self.entity_interest.push(Default::default());
        self.chunk_pushes.push(crate::chunk_push::ClientChunkPush::default());
        self.people_sent.push(Default::default());
        self.place_sent.push(Default::default());
        self.gate_sent.push(Default::default());
        self.hearth_slots.push(Default::default());
        self.work_slots.push(Default::default());
        self.num_local_players += 1;
    }

    /// Test-only: switch how this server holds its world after it started
    /// (`sim_lend::OwnedSimParts::take_from` takes an owning server's loaded
    /// world out of it and makes it lend from then on).
    #[cfg(test)]
    pub(crate) fn set_host_world_for_test(&mut self, host_world: HostWorld) {
        self.host_world = host_world;
        assign_column_loading(&mut self.server, self.num_local_players, host_world);
    }

    /// D1 — called by `sim_lend::LentSim::lend` once the host's world is in.
    /// The first time, clears every `ProtocolId` from the host's ECS: ids are
    /// numbered per `HostedServer`, so an id left by an earlier server (the
    /// host hosted, stopped, and hosted again on the same ECS) would collide
    /// with this one's numbering and reach joiners as a duplicate spawn. A
    /// safety net — every host path today loads the world after the server
    /// starts, so the ECS is fresh.
    pub(crate) fn on_lend(&mut self) {
        if self.lent_ids_reset {
            return;
        }
        self.lent_ids_reset = true;
        let tagged: Vec<hecs::Entity> = self
            .server
            .ecs
            .query::<&crate::entity::ProtocolId>()
            .iter()
            .map(|(e, _)| e)
            .collect();
        for e in tagged {
            let _ = self.server.ecs.remove_one::<crate::entity::ProtocolId>(e);
        }
    }

    /// D1, lent only — what this tick changed in the host's world that the
    /// host client did not do itself: `(the server's own sim changes, cells a
    /// joiner's edit or device flip changed)`. The host remeshes both and
    /// replays the sim changes' presentation (power challenges). Cleared by
    /// the call; always empty on an owning server.
    pub fn take_lent_changes(&mut self) -> (Vec<protocol::BlockChange>, Vec<(i32, i32, i32)>) {
        (
            std::mem::take(&mut self.lent_sim_changes),
            std::mem::take(&mut self.lent_edit_cells),
        )
    }

    /// D1, lent only — the cells a runtime stamp (Satoshi's house) wrote in the
    /// host's world this tick, for the host client to queue the sections round
    /// them for a later remesh (the light the stamp adds reaches them). Cleared
    /// by the call; empty on an owning server.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn take_lent_stamp_cells(&mut self) -> Vec<(i32, i32, i32)> {
        std::mem::take(&mut self.server.lent_stamp_cells)
    }

    /// Queue block changes the host client made itself (a `/we` region batch)
    /// for the next broadcast, without the host remeshing them again.
    pub fn queue_host_broadcast(&mut self, changes: impl IntoIterator<Item = protocol::BlockChange>) {
        self.pending_block_changes.extend(changes);
    }

    /// How many block changes are already queued for the next broadcast
    /// (bounds a `/we` region batch).
    pub fn queued_broadcasts(&self) -> usize {
        self.pending_block_changes.len() + self.server.pending_block_changes.len()
    }

    /// Start a hosted server on an **already-bound** UDP socket (online play by
    /// contact, spec §4.2).
    ///
    /// The caller bound the socket, gathered candidates on it (so its STUN
    /// mapping is the one QUIC will use), punched with a clone of it, and now
    /// hands the original over. `require_signin` stays `true` — this is the
    /// QUIC path — and the caller feeds the contacts-plus-bearer allowlist in
    /// through `set_access_policy`.
    ///
    /// `max_remote_players` must be at least 1. A hosted server with no remote
    /// slots never spawns an accept thread, so the socket would be dropped —
    /// closed — the moment this returned, while `self.port` went on reporting
    /// the port the peer was told to dial. That is a silent failure, so it is
    /// an error instead.
    ///
    /// **The retained `try_clone()` is non-blocking.** quinn puts the socket
    /// into non-blocking mode, and a `try_clone()` shares one file description
    /// with the original — so the clone the caller kept for punching is
    /// non-blocking too, whatever mode it was in when it was cloned. Phase 4
    /// must never `recv`/`recv_from` on it expecting to block; it will return
    /// `WouldBlock`.
    #[cfg(not(target_arch = "wasm32"))]
    #[cfg_attr(not(test), allow(dead_code))] // Driven by the online host loop (Phase 4).
    pub fn start_online(
        num_local_players: usize,
        server_name: String,
        seed: u32,
        max_remote_players: usize,
        socket: std::net::UdpSocket,
        host_world: HostWorld,
    ) -> Result<Self, String> {
        if max_remote_players == 0 {
            return Err(
                "an online host needs at least one remote slot — with none, no accept thread is \
                 started and the pre-bound socket would be closed rather than listened on"
                    .to_string(),
            );
        }
        Self::start_inner(
            num_local_players,
            server_name,
            seed,
            max_remote_players,
            RemoteTransport::Quic,
            Some(socket),
            host_world,
        )
    }

    /// Attach a Heartwood-backed identity so every `JoinAccept` carries a
    /// server-identity proof (Track 3). Set by the dedicated server after
    /// `start`. Native-only — WASM hosts have no remote joins.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_identity(&mut self, identity: Option<crate::server_identity::ServerIdentity>) {
        self.identity = identity;
    }

    /// Set the access policy (Track 4): whether sign-in is required, whether
    /// this server runs an allowlist of verified pubkeys, and who is blocked.
    /// An allowlist refuses guests regardless of `require_signin`.
    ///
    /// The ONE way the policy changes, so every change reaches players already
    /// in the world: whoever it now refuses is removed
    /// ([`Self::enforce_access_policy`]). The same policy again does nothing,
    /// which keeps the dedicated server's 5-second reload cheap. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_access_policy(
        &mut self,
        require_signin: bool,
        allow: crate::access_policy::Allow,
        mut blocklist: Vec<[u8; 32]>,
    ) {
        blocklist.sort_unstable();
        blocklist.dedup();
        // Tier 3 S10a (G3b-1): a world closed to joiners stays closed, whatever a later book push
        // asks for.
        #[cfg(not(target_arch = "wasm32"))]
        let (require_signin, allow) = if self.closed_to_joiners {
            (true, crate::access_policy::Allow::Only(Default::default()))
        } else {
            (require_signin, allow)
        };
        if self.require_signin == require_signin && self.allow == allow && self.blocklist == blocklist {
            return;
        }
        self.require_signin = require_signin;
        self.allow = allow;
        self.blocklist = blocklist;
        self.enforce_access_policy();
    }

    /// Tier 3 S12a (D5, D6) — replace the host's current Kin/Kith contacts (`gates_host::line_contacts`:
    /// the book's rule minus every block), pushed with every book push. Only a persona on it may see a
    /// line's lamp `LitForYou`; the next beat tells each joiner its lamp under the new list.
    /// Tier 3 S13 — who holds an open letter for this world now (`<world dir>/letters.json`, read again;
    /// unreadable or absent: nobody). A world that is not in this machine's saves has none.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn letter_holders(&self) -> Vec<[u8; 32]> {
        crate::letters::holders_at(&crate::letters::path_for_world(&self.server.world_name), crate::letters::now_secs())
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn set_line_contacts(&mut self, contacts: crate::gates::LineContacts) {
        self.line_contacts = contacts;
    }

    /// S11b (S12a-04), G3a — the host's Kin/Kith list a line is judged on NOW: the list the game loop last
    /// pushed, narrowed to who the host's files still count (`line_reader`: the book, the Signet blocks and
    /// the household's approvals). D6 seats a Gate join on it, and the lamp a joiner is told (packet 83) and
    /// a rider's ride notice (packet 84) are judged on it, so a revoke not yet pushed takes effect at once.
    /// Reads the files: callers ask only when a line is to be judged.
    fn current_line_contacts(&self) -> crate::gates::LineContacts {
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Tier 3 S13: the reader applies this world's open letters through the same fresh read of the
            // book, the blocks and the household (`gates_host::read_line_contacts_with`).
            self.line_contacts.both(&(self.line_reader)(&self.book_source, &self.letter_holders()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.line_contacts.clone()
        }
    }

    /// Replace who is blocked, leaving the rest of the policy as it is. For a
    /// host with no contacts gate ("Host Game"), whose blocks are all that a
    /// contacts sync can change. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_blocklist(&mut self, blocklist: Vec<[u8; 32]>) {
        self.set_access_policy(self.require_signin, self.allow.clone(), blocklist);
    }

    /// Who is blocked right now.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn blocklist(&self) -> &[[u8; 32]] {
        &self.blocklist
    }

    /// Tier 3 S10a (review fix D-R6): ask every seated joiner again, now, the
    /// question its join was asked: the access policy and, on a Fray host, the
    /// door it came in by, for its verified key, read from the household as it
    /// stands. The household watch calls this on every household change (an
    /// approval withdrawn, `LanPlay` turned off), which changes neither the
    /// allowlist nor the blocklist, so `set_access_policy` would not.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn recheck_seated(&mut self) {
        self.enforce_access_policy();
    }

    /// Re-run the join decision over every seated joiner and release those it
    /// now refuses, telling them why. Local slots are not subject to it, and a
    /// slot still in its handshake has not been decided yet: its join will be,
    /// against this same policy.
    ///
    /// A slot can't be released outside the lend window (its leave settles on
    /// the authoritative world) or during a handover freeze, so then this waits
    /// for the next full tick, which decides against the policy as it stands by
    /// then.
    #[cfg(not(target_arch = "wasm32"))]
    fn enforce_access_policy(&mut self) {
        if (self.lends_host_world() && !self.server.lent) || self.handover_frozen() {
            self.access_recheck_pending = true;
            return;
        }
        self.access_recheck_pending = false;
        for slot in self.num_local_players..self.transports.len() {
            if self.disconnected[slot] || !self.handshake_done[slot] {
                continue;
            }
            let pubkey = self.server.players[slot].verified_pubkey;
            let verdict =
                crate::access_policy::decide_access(pubkey, &self.blocklist, &self.allow, self.require_signin);
            // Tier 3 S10a (D-R6): a Fray host's door is asked again too, after the policy (so a
            // block or a closed world keeps its own line), for the door this joiner came in by.
            let door_shut = verdict.is_ok()
                && self.doors.as_ref().is_some_and(|doors| {
                    doors.admits(self.transports[slot].door(), pubkey.as_ref(), crate::keeps::unix_now()).is_err()
                });
            if door_shut {
                log::info!("Doors: removing slot {slot} (its door no longer admits it)");
                if let Some(left) = self.release_slot(slot, Some(crate::join_rules::DOOR_SHUT)) {
                    self.send_to_joined_except(slot, &left);
                }
                continue;
            }
            if let Err(why) = verdict {
                log::info!("Access policy: removing slot {slot} ({why:?})");
                // Tier 3 S10a (G4a): a world closed by the host's household says so, not the
                // allowlist's line (a block still says it is a block).
                let reason = if self.closed_to_joiners && why != crate::access_policy::AccessReject::Blocked {
                    crate::join_rules::WORLD_CLOSED.to_string()
                } else {
                    crate::access_policy::reject_reason(why)
                };
                if let Some(left) = self.release_slot(slot, Some(&reason)) {
                    self.send_to_joined_except(slot, &left);
                }
            }
        }
    }

    /// Set the public addresses WebSocket joins must be addressed to (v66).
    /// With none, every WebSocket join is refused.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_ws_public_hosts(&mut self, hosts: crate::signet::ws_host::PublicHosts) {
        self.ws_public_hosts = hosts;
    }

    /// Tier 3 S12a (D10) — how many remote players are connected now (the slots past the local screen seats
    /// that are not disconnected): what keeps a departing host from riding a line out from under them.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn remote_connections(&self) -> usize {
        self.disconnected.iter().skip(self.num_local_players).filter(|d| !**d).count()
    }

    /// Tier 3 S13 — the remote players connected now who verified as a persona: (persona, roster name). The
    /// arch window offers a letter to those who are not the host's contacts.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn remote_personas(&self) -> Vec<([u8; 32], String)> {
        self.server
            .players
            .iter()
            .enumerate()
            .skip(self.num_local_players)
            .filter(|(i, _)| self.disconnected.get(*i).is_some_and(|d| !*d))
            .filter_map(|(_, sp)| sp.verified_pubkey.map(|pk| (pk, sp.display_name.clone())))
            .collect()
    }

    /// `(players present, total slots)` — what the online host needs in order to
    /// answer an offer with `full` instead of silence. Same arithmetic as the
    /// LAN heartbeat, kept in one place so the two can't disagree.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn occupancy(&self) -> (usize, usize) {
        let active = self.disconnected.iter().filter(|d| !**d).count();
        (active, self.num_local_players + self.max_remote_players)
    }

    /// True while at least one remote client is connected. The frame loop's
    /// tick catch-up (`tick_catchup`) drops nothing in that case, so the
    /// joiners' queued inputs are all consumed. Allocation-free; always false
    /// on WASM (no LAN host there).
    pub fn has_remote_clients(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.server.players.iter().any(|p| p.connected && p.server_simulated)
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    /// The remote players in the world right now, as
    /// `(display handle, verified persona)`, for the Online panel's connected
    /// list. Local players are excluded (they are the person reading it), and
    /// the persona is the **verified** key, never the client-asserted name.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connected_players(&self) -> Vec<(String, Option<[u8; 32]>)> {
        self.server
            .players
            .iter()
            .filter(|p| p.connected && p.server_simulated)
            .map(|p| (p.display_name.clone(), p.verified_pubkey))
            .collect()
    }

    /// Set the operator's chat-tightening policy (world chat Phase 3, §2.5).
    /// Native-only. Takes effect on the NEXT join for every player — it does
    /// not retroactively recompute `comms` for players already connected,
    /// matching `effective_level`'s "recomputed server-side on every join,
    /// never cached across sessions" rule (a join is exactly the recompute
    /// point; there isn't a second one mid-session).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_chat_level(&mut self, level: crate::comms::CommsLevel) {
        self.operator_comms = level;
    }

    /// The operator controls in force on this world, for the hosting panel (Spec B §7.7): sign-in,
    /// the allow list, how many are blocked, the chat level and whether the world is closed to
    /// joiners. A read of the live policy, so the page cannot disagree with what admission does.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn hosting_view(&self) -> crate::hosting_panel::HostingView {
        crate::hosting_panel::HostingView::new(
            self.require_signin,
            &self.allow,
            self.blocklist.len(),
            self.operator_comms,
            self.closed_to_joiners,
        )
    }

    /// The hosting panel's chat choice: the operator may only tighten, so a level looser than the
    /// one in force changes nothing. Takes effect for players who join after it; the host's own seat
    /// is re-resolved by [`Self::resolve_host_seat_chat_now`]. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn tighten_chat_level(&mut self, asked: crate::comms::CommsLevel) {
        self.operator_comms = crate::hosting_panel::tightened(self.operator_comms, asked);
    }

    /// Tier 3 S10a (G3b-1, decision 7): re-resolve the host seat's chat level and tier map from
    /// `household` as it stands, at once (a revoke, a limit or an approval). Seat 0 only, and only
    /// where it was given chat at the start (a verified persona on a world others can join).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_host_seat_chat(
        &mut self,
        household: &crate::admin::Household,
        book: &[crate::contacts::Contact],
        file: Option<crate::comms::CommsLevel>,
        now: u64,
    ) {
        if self.local_only() || self.num_local_players == 0 {
            return;
        }
        let operator = self.operator_comms;
        if let Some(sp) = self.server.players.get_mut(0) {
            host_seat_chat(sp, household, book, file, operator, now);
        }
    }

    /// [`Self::resolve_host_seat_chat`] from this machine's household, book and policy file now.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn resolve_host_seat_chat_now(&mut self) {
        let Some(pk) = self.server.players.first().and_then(|p| p.verified_pubkey) else {
            return;
        };
        let book = crate::contacts::load_book(
            &crate::persona_store::BookSource::for_local_seats(self.num_local_players).stores(),
        );
        let mut store = crate::admin::HouseholdStore::open(crate::admin::AdminPaths::for_this_machine());
        self.resolve_host_seat_chat(store.household(), &book, crate::charter::file_entry(&pk), crate::keeps::unix_now());
    }

    /// Whether this world takes joiners from other machines (not a local-only authority).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn accepts_joiners(&self) -> bool {
        !self.local_only() && self.max_remote_players > 0
    }

    /// Tier 3 S10a (G3b-1, D-G2b-5): close this world to joiners for the rest of its run. Every
    /// seated joiner is released (through the access policy's own teardown, so a slot outside the
    /// lend window or during a handover freeze goes at the next full tick), a joiner still in its
    /// handshake is decided against the closed policy, and every later join is refused. Lifting
    /// the limit does not reopen it: the host starts hosting again.
    /// Whether [`Self::close_to_joiners`] has closed this world.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn is_closed_to_joiners(&self) -> bool {
        self.closed_to_joiners
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn close_to_joiners(&mut self) {
        self.closed_to_joiners = true;
        let blocklist = self.blocklist.clone();
        self.set_access_policy(true, crate::access_policy::Allow::Only(Default::default()), blocklist);
    }

    /// `/room join <link>` (spec §4.5). Attaches a [`crate::kithmoot_keeper::KithMootKeeper`]
    /// as the world's room. Relays come from `AXENSTAX_ROOM_RELAYS`
    /// (comma-separated) and nowhere else — there is deliberately no default,
    /// because kithmoot's own default list begins with `relay.trotters.cc`
    /// (§4.4). An unset/empty env var means an empty relay list, which
    /// `lint_relays` refuses on its own with a message naming the problem —
    /// that refusal IS the "no relays configured" error, not a special case
    /// here.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn room_join(
        &mut self,
        link: &str,
        name: &str,
    ) -> Result<(), crate::world_room::RoomError> {
        self.room_join_with(Box::new(crate::kithmoot_keeper::KithMootKeeper::new()), link, name)
    }

    /// The testable half of `room_join`: takes the [`crate::world_room::WorldRoom`]
    /// implementation as a parameter so a test can pass a `FakeRoom` and drive
    /// the refusal paths (empty relay env, a link without `owned-by-members`)
    /// with no Node and no network. Both gates run here, explicitly and in
    /// order, BEFORE `room.start()` — not left to whatever the implementation
    /// behind the trait happens to check, because the double-check is what
    /// makes the refusal messages testable against any `WorldRoom` impl,
    /// including one (like the test double) that does neither on its own.
    #[cfg(not(target_arch = "wasm32"))]
    fn room_join_with(
        &mut self,
        mut room: Box<dyn crate::world_room::WorldRoom + Send>,
        link: &str,
        name: &str,
    ) -> Result<(), crate::world_room::RoomError> {
        use crate::world_room::{check_room_link, lint_relays, RoomConfig, RoomError};

        let raw_relays: Vec<String> = std::env::var("AXENSTAX_ROOM_RELAYS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let linted = lint_relays(&raw_relays).map_err(RoomError::Relays)?;
        check_room_link(link).map_err(RoomError::Link)?;

        let cfg = RoomConfig {
            link: link.to_string(),
            name: name.to_string(),
            relays: linted.kept.clone(),
        };
        room.start(&cfg)?;

        self.room_link = Some(link.to_string());
        self.room_relays = linted.kept;
        self.room_members = room.members();
        let was_shared = self.room_shared();
        self.world_room = Some(room);
        // §4.6 — players are always told when chat may leave the game.
        if !was_shared {
            self.send_chat_system_all(crate::chat_ui::ROOM_ATTACHED_LINE);
        }
        Ok(())
    }

    /// `/room leave` (spec §4.5). A no-op, not an error, if nothing is
    /// attached — leaving a room you're not in is a successful no-op, not a
    /// failure to report.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn room_leave(&mut self) -> Result<(), crate::world_room::RoomError> {
        let was_shared = self.room_shared();
        if let Some(mut room) = self.world_room.take() {
            room.stop()?;
        }
        self.room_link = None;
        self.room_relays.clear();
        self.room_members.clear();
        // §4.6 — and told when it stops (the flag on this line is already false).
        if was_shared {
            self.send_chat_system_all(crate::chat_ui::ROOM_DETACHED_LINE);
        }
        Ok(())
    }

    /// `/room` status (spec §4.5): attached or not, the link, member count,
    /// relays.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn room_status(&self) -> RoomStatus {
        RoomStatus {
            attached: self.world_room.is_some(),
            link: self.room_link.clone(),
            member_count: self.room_members.len(),
            relays: self.room_relays.clone(),
        }
    }

    /// This player's classification of each current room member, from the
    /// SPEAKER's own address book (§4.2: "how the speaker classifies each
    /// room member"). A member whose `participant` hex does not decode to a
    /// pubkey is a `Stranger` — the same strictness `server::local_identity_pubkey`
    /// applies to a local sign-in, and an undecodable identity must never read
    /// as anything more trusted than a stranger.
    #[cfg(not(target_arch = "wasm32"))]
    fn room_member_tiers_for(
        speaker: &crate::server::ServerPlayer,
        members: &[crate::world_room::RosterMember],
    ) -> Vec<crate::comms::Tier> {
        members
            .iter()
            .map(|m| {
                crate::server::local_identity_pubkey(Some(&m.participant))
                    .map(|pk| speaker.tier_of(&pk))
                    .unwrap_or(crate::comms::Tier::Stranger)
            })
            .collect()
    }

    /// World chat §4.2 — mirror an already-delivered in-world line out to the
    /// attached room, if the speaker would be permitted to speak to at least
    /// one of its members. No-op if no room is attached. Errors are logged,
    /// not propagated — a room hiccup must never break in-world chat.
    #[cfg(not(target_arch = "wasm32"))]
    fn mirror_outbound_to_room(&mut self, sender: usize, text: &str) {
        if self.world_room.is_none() {
            return;
        }
        let Some(sp) = self.server.players.get(sender) else {
            return;
        };
        let tiers = Self::room_member_tiers_for(sp, &self.room_members);
        let speaker_comms = sp.comms;
        if !crate::world_room::should_mirror_out(speaker_comms, &tiers) {
            return;
        }
        if let Some(room) = self.world_room.as_mut()
            && let Err(e) = room.post(&crate::world_room::OutboundLine { text: text.to_string() })
        {
            log::warn!("room: failed to mirror outbound line: {e:?}");
        }
    }

    /// A truncated pubkey to show when the room gave no display name for a
    /// speaker. Never trust the room's own `name` for identity — this is a
    /// display fallback only, exactly like `ChatDeliverPacket.from_name`
    /// elsewhere.
    #[cfg(not(target_arch = "wasm32"))]
    fn truncate_room_participant(hex: &str) -> String {
        // chars, not a byte slice: a non-ASCII `from` must not panic the host.
        if hex.chars().count() > 8 {
            format!("{}…", hex.chars().take(8).collect::<String>())
        } else {
            hex.to_string()
        }
    }

    /// World chat §4.2 — poll the attached room for lines that arrived since
    /// the last tick, refresh the membership roster, and deliver each line to
    /// every connected player for whom the hearing rule passes. No-op if no
    /// room is attached.
    #[cfg(not(target_arch = "wasm32"))]
    fn poll_room(&mut self) {
        let Some(room) = self.world_room.as_mut() else {
            return;
        };
        let lines = room.poll();
        self.room_members = room.members();
        for line in lines {
            // Room lines come from outside the world: same bounds as ChatSay.
            let Ok(text) = crate::comms::sanitize_chat_text(&line.text) else {
                continue;
            };
            let from_pubkey = crate::server::local_identity_pubkey(Some(&line.from));
            let from_name = line
                .name
                .as_deref()
                .map(sanitise_handle)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| Self::truncate_room_participant(&line.from));
            let pkt = protocol::serialize_packet(
                protocol::PacketType::ChatDeliver,
                &protocol::ChatDeliverPacket {
                    from_pubkey,
                    from_name,
                    text,
                    kind: protocol::ChatWireKind::Room,
                    room_shared: true,
                    from_copied: false,
                },
            );
            for j in 0..self.server.players.len() {
                let Some(player) = self.server.players.get(j) else {
                    continue;
                };
                // §3.5 — no verified key, no chat, whatever `comms` says: an
                // unsigned seat can't escape a guardian's ceiling by not
                // signing in. Mirrors `handle_chat_say`.
                if player.verified_pubkey.is_none() {
                    continue;
                }
                let tier = from_pubkey
                    .map(|pk| player.tier_of(&pk))
                    .unwrap_or(crate::comms::Tier::Stranger);
                if crate::world_room::should_mirror_in(player.comms, tier) {
                    self.send_raw_to_slot(j, &pkt);
                }
            }
        }
    }

    /// Wire operator-private telemetry (Spec B §6 / Spec C). On the first call the
    /// on-disk session log is loaded; later calls only refresh the privacy `level`
    /// (so a `privacy` admin command takes effect without dropping in-memory
    /// sessions). The default `None` level records nothing. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_telemetry(&mut self, dir: std::path::PathBuf, level: crate::privacy::PrivacyLevel) {
        if self.telemetry_dir.is_none() {
            self.session_log = crate::console_telemetry::SessionLog::load(&dir);
        }
        // Settings are config — always refresh (picks up `privacy`/`name`/announce
        // admin-command edits) so the operator snapshot reflects the live posture.
        self.console_settings = crate::console_settings::ConsoleSettings::load(&dir);
        // 2026-12 security review (D5): a level that keeps no history keeps none at all,
        // so the log already written goes too (at start-up as when the level changes).
        if !crate::privacy::should_persist(&level) && !self.session_log.is_empty() {
            self.session_log.clear();
            if let Err(e) = self.session_log.save(&dir) {
                log::warn!("telemetry: could not empty the session log: {e}");
            }
        }
        self.telemetry_dir = Some(dir);
        self.privacy_level = level;
    }

    /// 2026-12 security review (D4): apply the erasure requests queued in `<dir>/forget` (one npub a line, or
    /// `*` for everything) by the Operator Console and the `forget` / `purge` admin commands. The running
    /// server owns `sessions.jsonl` and rewrites it every pass, so an erasure only holds once it is applied
    /// here. The queue is moved to `forget.applying` under the policy lock; it is deleted only after the
    /// emptied log is saved, and a save that fails keeps it, to be applied again first next pass (a token
    /// applied twice changes nothing). Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn process_pending_forgets(&mut self, dir: &std::path::Path) {
        let Some(tokens) = take_forget_queue(dir) else { return };
        for token in &tokens {
            if token == "*" {
                self.session_log.clear();
            } else {
                self.session_log.forget_player(token);
            }
        }
        match self.session_log.save(dir) {
            Ok(()) => {
                if let Err(e) = std::fs::remove_file(dir.join(FORGET_APPLYING)) {
                    log::warn!("forget: can't remove the applied queue: {e}");
                }
            }
            Err(e) => log::warn!("forget: the session log could not be saved; will try again: {e}"),
        }
    }

    /// Apply retention + persist the session log (Spec C). Called from the
    /// dedicated server's periodic reload. No-op until telemetry is wired.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn flush_telemetry(&mut self) {
        if let Some(dir) = self.telemetry_dir.clone() {
            let now = current_unix_ts() as u64;
            self.session_log.apply_retention(&self.privacy_level, now);
            let _ = self.session_log.save(&dir);
        }
    }

    /// Build + send the live Operator Console snapshot (Spec B task 7 / B-7a) to
    /// any connected player who IS the verified operator. Called periodically from
    /// `tick`. Early-returns when there's no verified operator identity or no
    /// operator is in-game, so the common path costs nothing. Defensive: assembles
    /// from pure helpers + a fallible JSON encode — never panics the server tick.
    #[cfg(not(target_arch = "wasm32"))]
    fn broadcast_operator_snapshot(&mut self) {
        // Operator pubkey from the attestation; no identity ⇒ nobody to send to.
        let Some(op) = self.operator_pubkey() else {
            return;
        };
        // Only build when an operator is actually connected.
        let any_operator = (0..self.transports.len()).any(|i| self.has_operator_privileges(i, op));
        if !any_operator {
            return;
        }

        let verified: Vec<Option<[u8; 32]>> =
            self.server.players.iter().map(|p| p.verified_pubkey).collect();
        let handles: Vec<String> =
            self.server.players.iter().map(|p| p.display_name.clone()).collect();
        let roster = crate::console_snapshot::roster_rows(
            &verified,
            &handles,
            &self.handshake_done,
            &self.disconnected,
        );

        let now = current_unix_ts() as u64;
        let agg = self.session_log.aggregates(now, now - (now % 86_400));
        let policy = (self.require_signin, &self.allow, self.blocklist.len() as u32);
        let ident = self.identity.as_ref().map_or_else(
            || (String::new(), String::new(), 0u64),
            |id| {
                use nostr::ToBech32;
                (
                    id.operator_npub().unwrap_or_default(),
                    id.runtime_pubkey().to_bech32().unwrap_or_default(),
                    id.attestation().map(|a| a.valid_until.as_secs()).unwrap_or(0),
                )
            },
        );
        let snap =
            crate::console_snapshot::build_snapshot(&self.console_settings, &roster, &agg, policy, ident, {
                // Living world S5 — a dedicated server reports its bloom and Tally.
                let dedicated = self.server.measures_bloom();
                (
                    dedicated.then(|| {
                        let terms = crate::bloom::world_terms(&self.server.bloom, &self.server.world.plan_builds);
                        crate::console_snapshot::BloomFigures::from_summary(&self.server.bloom.world_summary()).with_terms(&terms)
                    }),
                    dedicated.then(|| crate::console_snapshot::TallyFigures::from(&self.server.tally)),
                )
            });
        let json = serde_json::to_string(&snap).unwrap_or_default();
        let pkt = protocol::serialize_packet(
            protocol::PacketType::OperatorSnapshot,
            &protocol::OperatorSnapshotPacket { snapshot_json: json },
        );
        for i in 0..self.transports.len() {
            if self.has_operator_privileges(i, op) {
                self.transports[i].send_to_client(&pkt);
            }
        }
    }

    /// Whether slot `i` holds operator privileges: a live, handshaken seat
    /// whose verified npub is the operator's AND whose join was channel-bound.
    /// An unbound (WebSocket) join can be a relayed replay of the operator's
    /// signature (Spec 08 §9.0.1, T-JOIN-RELAY), so it plays as an ordinary
    /// verified player and never gets the OperatorSnapshot.
    #[cfg(not(target_arch = "wasm32"))]
    fn has_operator_privileges(&self, i: usize, op: [u8; 32]) -> bool {
        self.handshake_done[i]
            && !self.disconnected[i]
            && self.transports[i].channel_binding().is_some()
            && crate::console_snapshot::is_operator(
                self.server.players.get(i).and_then(|p| p.verified_pubkey),
                Some(op),
            )
    }

    /// The operator's pubkey from this server's attestation, if paired.
    #[cfg(not(target_arch = "wasm32"))]
    fn operator_pubkey(&self) -> Option<[u8; 32]> {
        self.identity
            .as_ref()
            .and_then(|id| id.attestation())
            .map(|att| att.operator.to_bytes())
    }

    /// Consume the kick queue (`<dir>/kick`, written by an admin command) and
    /// disconnect any matching connected players (Spec B §5). Called from the
    /// dedicated server's periodic reload. The slot match is the pure
    /// `kick::slot_for_pubkey`; the live disconnect (a player on another machine
    /// actually dropping) is the owner boundary. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn process_pending_kicks(&mut self, dir: &std::path::Path) {
        let targets = take_kick_queue(dir);
        self.kick_pubkeys(&targets);
    }

    /// Disconnect every live remote player whose verified persona is in
    /// `targets` (the same teardown as a policy removal). A pubkey with no live
    /// slot is a no-op. Native-only.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn kick_pubkeys(&mut self, targets: &[[u8; 32]]) {
        if self.lends_host_world() && !self.server.lent {
            for target in targets { if !self.deferred_kicks.contains(target) { self.deferred_kicks.push(*target); } }
            return;
        }
        for t in targets {
            // Resolved by the stable identity (the verified npub) at the
            // moment of the kick, against LIVE remote slots only — a stale
            // slot from an earlier session never soaks up the kick while the
            // player carries on in their new one.
            let live: Vec<(Option<[u8; 32]>, bool)> = self
                .server
                .players
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let live = i >= self.num_local_players
                        && !self.disconnected.get(i).copied().unwrap_or(true);
                    (p.verified_pubkey, live)
                })
                .collect();
            for slot in crate::kick::live_slots_for_pubkey(&live, t) {
                if let Some(left) = self.release_slot(slot, Some(KICK_REASON)) {
                    self.send_to_joined_except(slot, &left);
                }
                log::info!("kick: released slot {slot}");
            }
        }
    }

    /// Free slot `i`. The ONE teardown shared by a client's `Disconnect`, a
    /// dropped connection, a rejected join, the pre-auth timeout, a kick and a
    /// same-npub replacement (audit 2026-09-27: each used to leak differently —
    /// a kick or a reject never released the seat, a dropped QUIC link was
    /// never noticed at all).
    ///
    /// For a remote slot: `tell_client` (if any) goes out as a `JoinReject`
    /// first, the seat returns to the accept thread's counter, the challenge is
    /// dropped, and the real transport is replaced by a `ClosedTransport` —
    /// dropping it is what closes the socket, after flushing that last packet.
    /// The `ServerPlayer` stays (marked `connected = false`) until the slot is
    /// reused. After settling a pending death, keep its effective window and
    /// vitals for the same verified player or the next complete world save.
    ///
    /// Returns the `Left` event to fan out if the slot had completed its join.
    fn release_slot(&mut self, i: usize, tell_client: Option<&str>) -> Option<Vec<u8>> {
        if self.disconnected.get(i).copied().unwrap_or(true) {
            return None;
        }
        // `--keep-world`: a join held for the Keep's gate goes with its slot.
        #[cfg(not(target_arch = "wasm32"))]
        self.keep_holds.remove(&i);
        self.awaiting_join_request.remove(&i);
        // Tier 3 S1 (T §11.2, "Lifetime"): the slot's open Hearth view goes with it (the reset
        // below, where the transport is replaced; a new connection starts again from 1).
        // The wear this seat's blocks owe is queued before ANY snapshot of its window
        // (the death settlement below, the departure record): it may leave in the inbound
        // pass after the tick it blocked in, before the end-of-tick queue ran.
        if self.handshake_done[i] { self.queue_joiner_shield_wear_for(i); }
        if self.handshake_done[i] && (!self.lends_host_world() || self.server.lent) { self.settle_leaving_life(i); }
        if self.handshake_done[i] { self.note_strict_departure(i); }
        #[cfg(not(target_arch = "wasm32"))]
        if self.handshake_done[i] && let Err(e) = self.server.retain_departure(i) {
            log::error!("Could not capture a departing player. {e}");
        }
        let was_joined = self.handshake_done[i];
        self.disconnected[i] = true;
        // FU1 — whatever it sent and the server had not yet read goes with the
        // connection (FU3: and the edits still waiting past the budget).
        self.inbound[i].clear();
        self.edit_queues[i].clear();
        if let Some(sp) = self.server.players.get_mut(i) {
            sp.connected = false;
            sp.hearth_return = None;
            sp.hearth_death_kept = None;
            sp.last_hearth_return_tick = None;
            sp.pending_intent = None;
            sp.intent_queue.clear();
            // C1 — one line on what the log-only possession check saw.
            if sp.server_simulated
                && let Some(line) = sp.possession.summary(&sp.display_name)
            {
                log::info!("{line}");
            }
            // C3a-fix-1 — and on its ordered window events.
            if sp.server_simulated
                && let Some(line) = sp.window_events.summary()
            {
                log::info!("{} — {line}", sp.display_name);
            }
            // C3d run 12 (S1, Q15) — and on its Strict refusals by kind.
            if sp.server_simulated
                && let Some(line) = sp.strict_refusals.summary()
            {
                log::info!("{} — {line}", sp.display_name);
            }
            // Review D2b MEDIUM-1 — what this connection stamped on the
            // world's mobs (its hits, its feeds, a Bear's grudge) is forgotten
            // at the top of the next server tick, before the slot's next
            // occupant can act.
            if sp.server_simulated {
                self.server.released_joiners.push((i, sp.attach_gen));
            }
            // MP-D2c-1 — and its mount is free again at the top of the next
            // tick (in the world's ECS, which may not be here now).
            if let Some(mount) = sp.riding.take() {
                self.server.released_mounts.push(mount);
            }
        }
        // S9 merge review (major 1) — its Raise holds go now when the world is the authority's (a dedicated
        // server, or inside the lend window), and at the top of the next tick either way (`released_joiners`).
        if let Some(generation) = self.server.players.get(i).map(|sp| sp.attach_gen)
            && (!self.lends_host_world() || self.server.lent)
        {
            crate::works::raise::release_departed(&mut self.server.world, &[(i, generation)]);
        }
        if i >= self.num_local_players {
            if let Some(reason) = tell_client {
                let reject = protocol::JoinRejectPacket {
                    reason: reason.to_string(),
                };
                let pkt = protocol::serialize_packet(protocol::PacketType::JoinReject, &reject);
                self.transports[i].send_to_client(&pkt);
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                crate::admission::release_seat(&self.current_remote);
                let _ = self.challenges.consume(&challenge_key_for_slot(i));
                if was_joined {
                    // Close the telemetry session (no-op for a guest / when
                    // not tracking).
                    crate::console_telemetry::capture_disconnect(
                        &mut self.session_log,
                        self.server.players[i].verified_pubkey,
                        current_unix_ts() as u64,
                    );
                }
            }
            self.transports[i] = Box::new(transport::ClosedTransport);
            // Nothing queued for the old connection reaches the next one, and
            // nothing it was sent counts as sent to the next (B2a).
            self.outboxes[i] = crate::state_outbox::ClientOutbox::new(true);
            self.entity_interest[i] = Default::default();
            self.chunk_pushes[i] = crate::chunk_push::ClientChunkPush::default();
            self.people_sent[i] = Default::default();
            self.place_sent[i] = Default::default();
            self.gate_sent[i] = Default::default();
            self.hearth_slots[i] = Default::default();
            #[cfg(not(target_arch = "wasm32"))]
            self.release_plan_body(i);
            #[cfg(not(target_arch = "wasm32"))]
            self.release_plan_upload(i);
            self.work_slots[i] = Default::default();
        }
        log::info!("Slot {i} released");
        was_joined.then(|| {
            protocol::serialize_packet(
                protocol::PacketType::PlayerEvent,
                &protocol::PlayerEventPacket {
                    player_index: i as u32,
                    event: protocol::PlayerEventType::Left,
                    window_event: 0,
                },
            )
        })
    }

    /// Send `pkt` to every joined, live slot except `source`.
    fn send_to_joined_except(&self, source: usize, pkt: &[u8]) {
        for j in 0..self.transports.len() {
            if j != source && self.handshake_done[j] && !self.disconnected[j] {
                self.transports[j].send_to_client(pkt);
            }
        }
    }

    /// Send `pkt` to slot `i` alone — if it is a joined, live slot.
    fn send_to_joined_slot(&self, i: usize, pkt: &[u8]) {
        if self.handshake_done.get(i).copied().unwrap_or(false)
            && !self.disconnected.get(i).copied().unwrap_or(true)
        {
            self.transports[i].send_to_client(pkt);
        }
    }

    /// Tell only the placing joiner about their first accepted free edit.
    pub(super) fn send_free_placement_note(&mut self, i: usize, block: crate::block::BlockId) {
        if std::mem::replace(&mut self.edit_queues[i].free_placement_note_sent, true) {
            return;
        }
        let event = protocol::PlayerEventPacket {
            player_index: i as u32,
            event: protocol::PlayerEventType::FreePlacement { block },
            window_event: 0,
        };
        self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::PlayerEvent, &event));
    }

    /// OC test hook — queue `correction` for joiner `i` as its next
    /// numbered window event and send its `WindowSlotSet`, as a served
    /// container op does. Returns the event's number.
    #[cfg(test)]
    pub(crate) fn send_test_correction(&mut self, i: usize, correction: crate::window_ops::Correction) -> u32 {
        let set = correction.packet(0, 0);
        let window_event = crate::window_events::queue(
            &mut self.server.players[i],
            crate::window_events::WindowEvent::Correction(Box::new(correction)),
            self.server.tick_counter,
        );
        let pkt = protocol::WindowSlotSetPacket { window_event, ..set };
        self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::WindowSlotSet, &pkt));
        window_event
    }

    /// Is slot `i` a server-simulated joiner the server holds dead (MP-A3)?
    fn joiner_is_dead(&self, i: usize) -> bool {
        self.server.players.get(i).is_some_and(|sp| sp.server_simulated && sp.combat.dead)
    }

    /// Off-hand release (slice 5) — the blocks a raised shield made this tick wear
    /// it: per block, a numbered `WearShield` window event for the server's copy
    /// (applied once the client says it wore its own, the armour's rule) and a
    /// `ShieldWorn` to that joiner alone, which wears its shield and clacks. Each
    /// names the shield that blocked by hand and durability, so it wears that shield
    /// on both copies wherever an F swap has put it.
    ///
    /// Runs BEFORE the deaths settle (`handle_joiner_deaths`): a joiner who dies in
    /// the blocking tick has the wear in the window its grave and its death sync
    /// are made from, so a shield owed broken is not carried into the grave intact.
    fn queue_joiner_shield_wear(&mut self) {
        for i in 0..self.server.players.len() {
            self.queue_joiner_shield_wear_for(i);
        }
    }

    /// [`Self::queue_joiner_shield_wear`] for one seat: also run by
    /// `settle_leaving_life` (every death snapshot) and by `release_slot` (a leave
    /// save), since a seat may leave in the inbound pass that follows the tick its
    /// shield was worn in, before the end-of-tick queue has run.
    pub(super) fn queue_joiner_shield_wear_for(&mut self, i: usize) {
        let now = self.server.tick_counter;
        if self.server.players[i].shield_owed.is_empty() {
            return;
        }
        let owed = std::mem::take(&mut self.server.players[i].shield_owed);
        if !self.server.players[i].server_simulated {
            return;
        }
        for o in owed {
            let sp = &mut self.server.players[i];
            let slot = sp.hotbar_slot;
            let window_event = crate::window_events::queue(
                sp,
                crate::window_events::WindowEvent::WearShield { slot, hand: o.hand, durability: o.durability, amount: o.amount },
                now,
            );
            let pkt = protocol::serialize_packet(
                protocol::PacketType::PlayerEvent,
                &protocol::PlayerEventPacket {
                    player_index: i as u32,
                    event: protocol::PlayerEventType::ShieldWorn {
                        slot: slot as u8,
                        hand: o.hand,
                        durability: o.durability,
                        amount: o.amount,
                    },
                    window_event,
                },
            );
            self.send_to_joined_slot(i, &pkt);
        }
    }

    /// MP-D2b — this tick's server-landed hits wear each joiner's armour
    /// (`PlayerEventType::ArmourWorn`, to that joiner alone), and the kills
    /// credited to joiners go out as `KillEvent`s, each to its killer alone.
    fn announce_joiner_hits_and_kills(&mut self) {
        let now = self.server.tick_counter;
        for i in 0..self.server.players.len() {
            let sp = &mut self.server.players[i];
            let hits = std::mem::take(&mut sp.armour_wear_hits);
            if hits == 0 || !sp.server_simulated {
                continue;
            }
            // C3a-2a — the same hits wear the server's copy of its armour, by
            // the rule its client wears its own with (`window::wear_armour`).
            // C3a-fix-1 — as a window event, applied once the client says it
            // wore its own (`window_events`).
            let window_event = crate::window_events::queue(sp, crate::window_events::WindowEvent::WearArmour { hits }, now);
            let pkt = protocol::serialize_packet(
                protocol::PacketType::PlayerEvent,
                &protocol::PlayerEventPacket {
                    player_index: i as u32,
                    event: protocol::PlayerEventType::ArmourWorn { hits },
                    window_event,
                },
            );
            self.send_to_joined_slot(i, &pkt);
        }
        for (slot, kill, generation) in std::mem::take(&mut self.server.pending_kill_events) {
            if !self.server.is_joiner_of_gen(slot, generation) { continue; }
            let pkt = protocol::serialize_packet(protocol::PacketType::KillEvent, &kill);
            self.send_to_joined_slot(slot, &pkt);
        }
        // Review D2b B2 — babies born to animals a joiner fed.
        for (slot, offspring) in std::mem::take(&mut self.server.pending_bred_events) {
            let pkt = protocol::serialize_packet(
                protocol::PacketType::PlayerEvent,
                &protocol::PlayerEventPacket {
                    player_index: slot as u32,
                    event: protocol::PlayerEventType::Bred { offspring },
                    window_event: 0,
                },
            );
            self.send_to_joined_slot(slot, &pkt);
        }
    }

    /// MP-D2b — the server's own entity `id` (its `ProtocolId`) as joiner
    /// `i` may act on it: a living mob whose centre is within
    /// `combat::ATTACK_REACH` + [`ATTACK_REACH_TOLERANCE`] of the eye of the
    /// body the server holds for `i`, which must itself be a present, living
    /// joiner. The entity is looked up now (it may have died since the
    /// client saw it). Review D2b LOW-2 — and in front of the body (the
    /// server's last look direction for it, leniently: anywhere in the half
    /// space ahead, for the look that changed in flight); single-player's
    /// pick wants it within 60°. Review D2b LOW-3 — never a perched parrot,
    /// which single-player's pick skips for every gesture.
    fn joiner_target(&self, i: usize, id: u32) -> Option<(hecs::Entity, crate::mob::MobType)> {
        let sp = self.server.players.get(i)?;
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return None;
        }
        let ecs = &self.server.ecs;
        let e = ecs
            .query::<&crate::entity::ProtocolId>()
            .iter()
            .find(|(_, p)| p.0 == id)
            .map(|(e, _)| e)?;
        let kind = ecs.get::<&crate::entity::MobKind>(e).ok()?.0;
        // Tier 3 S8b — a blimp has no Health (nothing damages it) and is still a swing's target: the
        // punch that gives it back (`land_joiner_swing`).
        if kind != crate::mob::MobType::Blimp && ecs.get::<&crate::combat::Health>(e).ok()?.is_dead() {
            return None;
        }
        if crate::companion::is_perched(ecs, e) {
            return None;
        }
        let pos = ecs.get::<&crate::entity::Position>(e).ok()?.0;
        let height = ecs.get::<&crate::entity::Hitbox>(e).map_or(0.0, |h| h.height);
        let centre = pos + glam::Vec3::new(0.0, height * 0.5, 0.0);
        let reach = crate::combat::ATTACK_REACH + ATTACK_REACH_TOLERANCE;
        let to_target = centre - sp.player.eye_pos();
        let ahead = to_target.normalize_or_zero().dot(crate::camera::forward_from(sp.yaw, sp.pitch))
            >= JOINER_MIN_FACING_DOT;
        (to_target.length() <= reach && ahead).then_some((e, kind))
    }

    /// The mob joiner `i`'s click of `req.kind` acts on: [`Self::joiner_target`], or for a pet
    /// command given sneaking, its own pet on its own shoulder ([`Self::joiner_perched`]).
    fn joiner_click_target(&self, i: usize, req: &protocol::EntityInteractPacket) -> Option<(hecs::Entity, crate::mob::MobType)> {
        let down = req.kind == protocol::InteractKind::SitToggle && req.sneak;
        self.joiner_target(i, req.entity).or_else(|| down.then(|| self.joiner_perched(i, req.entity))?)
    }

    /// Playtest 2026-12-14 — the server's own entity `id` when it is joiner `i`'s own pet,
    /// perched: the one target the gesture that brings it down may name. It needs no reach
    /// and no look, as it is pinned to this body.
    fn joiner_perched(&self, i: usize, id: u32) -> Option<(hecs::Entity, crate::mob::MobType)> {
        let sp = self.server.players.get(i)?;
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return None;
        }
        let key = sp.pet_owner_key()?;
        let ecs = &self.server.ecs;
        let e = ecs.query::<&crate::entity::ProtocolId>().iter().find(|(_, p)| p.0 == id).map(|(e, _)| e)?;
        if crate::combat::entity_is_dead(ecs, e) || !crate::companion::is_perched(ecs, e) || crate::tameable::pet_owner_of(ecs, e)? != key {
            return None;
        }
        let kind = ecs.get::<&crate::entity::MobKind>(e).ok()?.0;
        Some((e, kind))
    }

    /// MP-D2b — joiner `i` swings at `req.entity`. Validated (a living mob in
    /// reach of the server's body, off the server's cooldown), then landed
    /// by `combat::strike` + `combat::after_swing`, the single-player rule:
    /// damage from the claimed held item, a critical hit if the server's
    /// body is airborne, knockback, the sweep, `LastAttacker` naming this
    /// joiner (its kill is credited to it). Answered with an
    /// `InteractOutcome`: accepted = the swing was valid and spent, which is
    /// when the joiner's weapon wears.
    fn handle_entity_attack(&mut self, i: usize, req: &protocol::EntityAttackPacket) {
        let accepted = self.land_joiner_swing(i, req);
        let window_event = if accepted { self.wear_joiner_weapon(i, req) } else { 0 };
        self.send_outcome(i, req.seq, req.entity, None, accepted, 0, 0, window_event);
    }

    /// C3a-2b — an accepted swing wears the weapon in the server's shadow as
    /// it wears on the client (`joiner_actions::apply_outcome`: a swing that
    /// found its target wears the tool, damage or not). C3a-2a — and, as on
    /// the client, the weapon is worn where it now is: the swing's slot if it
    /// still holds it, else the first of the 36 that does
    /// (`joiner_actions::where_now`, the client's own lookup), so a weapon
    /// moved by a window op while the swing flew wears the same piece on both
    /// sides. None anywhere is a `wear_mismatch`. A non-tool in hand wears
    /// nothing. Log-only: the claimed weapon still sets the damage (C3d).
    ///
    /// C3a-fix-1 — C-L2: the search starts at the slot the swing itself was
    /// made from (`EntityAttackPacket.hotbar_slot`; the latest input's if it
    /// is out of range), as the client's does; and the wear is a window
    /// event (`window_events`): queued, applied once the client says it wore
    /// its own. Returns the event's number (0 when nothing wears).
    fn wear_joiner_weapon(&mut self, i: usize, req: &protocol::EntityAttackPacket) -> u32 {
        let held = held_item_from_wire(req.held_kind, req.held_id, &req.held_full, &self.server.registry);
        let Some(crate::item::Item::Tool(tool)) = held else { return 0 };
        let now = self.server.tick_counter;
        let sp = &mut self.server.players[i];
        let slot = if req.hotbar_slot < 9 { usize::from(req.hotbar_slot) } else { sp.hotbar_slot };
        crate::window_events::queue(sp, crate::window_events::WindowEvent::WearWeapon { hand: crate::hands::Hand::Main, slot, tool }, now)
    }

    fn land_joiner_swing(&mut self, i: usize, req: &protocol::EntityAttackPacket) -> bool {
        let Some(target) = self.check_joiner_swing(i, req) else {
            return false;
        };
        // Tier 3 S8b — a punch at a blimp gives it back as an Envelope if it may (`blimp::recover`);
        // nothing else of a swing happens to it.
        if self.server.ecs.get::<&crate::blimp::BlimpData>(target).is_ok() {
            return crate::blimp::recover(&mut self.server.ecs, &self.server.world, target);
        }
        // BRIDGE: possession check — replace when phase C makes joiner
        // inventories server-authoritative. The held item is the client's
        // word (as a block placement's is, `validate_block_edit`): it sets
        // the damage, so a modified client can claim a better sword than it
        // holds. Nothing else of the swing is its word. (A Strict seat's
        // swing takes the server copy's item: `strict_attack.rs`.)
        let held = held_item_from_wire(req.held_kind, req.held_id, &req.held_full, &self.server.registry);
        let base_damage = held.as_ref().map_or(1.0, crate::item::Item::attack_damage);
        self.strike_joiner_swing(i, target, req.sprint, req.sneak, base_damage);
        true
    }

    /// MP-D2b, split in C3d run 15 — the swing's rules, with no effect: a
    /// living mob in reach of (and ahead of) the server's body for joiner
    /// `i` ([`Self::joiner_target`]), never the joiner's own pet unless the
    /// swing is a deliberate (sneaking) hit (1C no-friendly-fire), and off
    /// the server's swing schedule (up to the jitter early). The one rule
    /// both the Mirror swing and a Strict seat's typed attack check.
    pub(super) fn check_joiner_swing(&self, i: usize, req: &protocol::EntityAttackPacket) -> Option<hecs::Entity> {
        let (target, _kind) = self.joiner_target(i, req.entity)?;
        let tick = self.server.tick_counter;
        // A guest's key is empty: no pet is ever its own.
        let key = self.server.players[i].pet_owner_key().unwrap_or_default();
        // 1C no-friendly-fire: the joiner's own pet takes a swing only as a
        // deliberate (sneaking) hit, as single-player's target pick has it.
        if !req.sneak && crate::tameable::is_own_pet(&self.server.ecs, target, &key, None) {
            return None;
        }
        // Review D2b LOW-2 — on the server's schedule: up to the jitter
        // early (each landed swing moves it a full cooldown on, never
        // banking swings an idle client didn't make).
        if tick + u64::from(ATTACK_COOLDOWN_JITTER_TICKS) < self.server.players[i].next_swing_tick {
            return None;
        }
        Some(target)
    }

    /// MP-D2b, split in C3d run 15 — land a swing [`Self::check_joiner_swing`]
    /// passed: the schedule moves a full cooldown on, then `combat::strike`
    /// and `combat::after_swing`, the single-player rule: `base_damage`, a
    /// critical hit if the server's body is airborne, knockback, the sweep,
    /// `LastAttacker` naming this joiner, a Nostrich's kick-back.
    pub(super) fn strike_joiner_swing(&mut self, i: usize, target: hecs::Entity, sprint: bool, sneak: bool, base_damage: f32) {
        let tick = self.server.tick_counter;
        let key = self.server.players[i].pet_owner_key().unwrap_or_default();
        let sp = &mut self.server.players[i];
        crate::spawn_protection::disarm(sp);
        sp.next_swing_tick = sp.next_swing_tick.max(tick) + u64::from(crate::combat::ATTACK_COOLDOWN);
        let eye = sp.player.eye_pos();
        let look_dir = crate::camera::forward_from(sp.yaw, sp.pitch);
        let crit = !sp.player.on_ground;
        crate::combat::strike(
            &mut self.server.ecs,
            target,
            &crate::combat::Swing {
                attacker: crate::combat::Attacker::Remote { slot: i, generation: sp.attach_gen },
                owner_key: &key,
                eye,
                look_dir,
                crit,
                sprinting: sprint,
                sneaking: sneak,
                base_damage,
            },
        );
        for attacker in crate::combat::take_hostile_strikes(&mut self.server.ecs) {
            self.server.record_joiner_hostile_strike(attacker);
        }
        let kick =
            crate::combat::after_swing(&mut self.server.ecs, target, &key, None, sneak, eye, tick);
        if let Some(kick) = kick {
            // Spec 28d.nostrich v2 — the kick-back lands on the joiner's body
            // (no armour, as in single-player).
            let sp = &mut self.server.players[i];
            sp.combat.take_damage_from(
                kick,
                crate::survival::DamageCause::Mob(crate::mob::MobType::Nostrich),
            );
        }
    }

    /// MP-D2b — joiner `i` right-clicks `req.entity` for `req.kind`.
    /// Validated like a swing (a living mob in reach of the server's body)
    /// plus the server's interaction cooldown, then run through
    /// `mob_interact::run` — the functions single-player's right-click runs —
    /// as this joiner: its pet-owner key is its verified npub (a guest can't
    /// tame) and a Lead it fastens anchors to its body. Answered with an
    /// `InteractOutcome` (accepted, what to take from the hand, a note);
    /// products ride `InventoryGrant`.
    fn handle_entity_interact(&mut self, i: usize, req: &protocol::EntityInteractPacket) {
        let result = self.run_joiner_interaction(i, req);
        let (accepted, consume, note) = match &result {
            Some(r) => (r.done, if r.done { r.consume } else { 0 }, r.note.to_wire()),
            None => (false, 0, 0),
        };
        // C1 — the server's shadow of the joiner's inventory follows the
        // outcome as its client does: what it used, owed from wherever the
        // item is now (`joiner_actions::take_owed`, the client's own rule),
        // then the products (`InventoryGrant`), in the order the client
        // applies them. C3a-fix-1 — each a window event: the take rides the
        // outcome, each product its grant.
        let mut window_event = 0;
        if accepted
            && consume > 0
            && let Some(held) = held_item_from_wire(req.held_kind, req.held_id, &req.held_full, &self.server.registry)
        {
            window_event =
                self.shadow_take_owed(i, usize::from(req.hotbar_slot), req.hand, &held, consume, "in an interaction");
        }
        self.send_outcome(i, req.seq, req.entity, Some(req.kind), accepted, consume, note, window_event);
        if let Some(r) = result
            && r.done
        {
            self.grant_to_joiner(i, r.give);
        }
    }

    /// C2a — slot `i`'s `ItemAction`, judged and applied by `item_actions`:
    /// an eat feeds and heals the body and takes the food from the server's
    /// shadow of the joiner's inventory (a shortfall is log-only); a sleep
    /// sets the spawn point at the bed and heals the body. Always answered
    /// with an `ItemActionOutcome` (the client's claim on the food waits for
    /// it, `joiner_actions`).
    fn handle_item_action(&mut self, i: usize, req: &protocol::ItemActionPacket) {
        use crate::item_actions::{self, ItemNote};
        if self.joiner_requests_blocked(i) {
            if !matches!(req.action, protocol::ItemAction::Drop { .. } | protocol::ItemAction::GrantUnfit { .. } | protocol::ItemAction::PlanMinted { .. } | protocol::ItemAction::Craft { .. }) {
                self.refuse_item_action(i, req.seq, ItemNote::NotNow);
            }
            return;
        }
        let mut window_event = 0;
        let served: Result<u8, ItemNote> = match &req.action {
            protocol::ItemAction::Eat { hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                // T §6.1 — the authority decides `fed` from its own Place table at the body.
                let fed = self.server.body_fed(i);
                let eaten = self
                    .server
                    .players
                    .get_mut(i)
                    .map_or(Err(ItemNote::NotNow), |sp| item_actions::serve_eat(sp, held.as_ref(), fed));
                if eaten.is_ok()
                    && let Some(held) = &held
                {
                    window_event = self.shadow_take_owed(i, usize::from(*hotbar_slot), req.hand, held, 1, "by eating");
                }
                eaten.map(|()| 1)
            }
            protocol::ItemAction::Sleep { bed } => {
                let server = &mut self.server;
                // C2a verify L1 — the clock can be ahead of the calendar here
                // (a lending host sets it before the tick; a `/time` jump
                // lands before inbound processing), and `GameServer::tick`
                // only shows it the clock after this. Show it now: `observe`
                // is idempotent for the same reading, so the tick's own call
                // changes nothing, and `tonight()` is this tick's night.
                server.night_calendar.observe(server.world_time);
                let (world, world_time, tonight) =
                    (&mut server.world, server.world_time, server.night_calendar.tonight());
                server
                    .players
                    .get_mut(i)
                    .map_or(Err(ItemNote::NotNow), |sp| {
                        item_actions::serve_sleep(sp, world, world_time, tonight, *bed)
                    })
                    .map(|()| 0)
            }
            // C3a-2a (v75) — unused: the craft is the window's result click,
            // mirrored as a window op. Ignored and tallied, never answered.
            protocol::ItemAction::Craft { .. } => {
                if let Some(sp) = self.server.players.get_mut(i) {
                    sp.possession.crafts_ignored = sp.possession.crafts_ignored.saturating_add(1);
                }
                return;
            }
            protocol::ItemAction::Drop { hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                return self.spawn_joiner_drop(i, usize::from(*hotbar_slot), held);
            }
            // C3a-fix-1 (D-M2) — the part of a grant the client couldn't
            // hold comes back to the world as a real item. Never answered.
            protocol::ItemAction::GrantUnfit { event, count } => {
                if self.defer_pack_unfit(i, *event, *count) { return; }
                return self.return_joiner_unfit(i, *event, *count);
            }
            // C3b-2 (v79) — a right-click on a composter, drying rack,
            // campfire, item frame or hive, on the server's real one.
            protocol::ItemAction::UseBlock { cell, hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                // C3c-3-fix (M2) — a use that claims a Plan is refused whole:
                // read as an empty hand it would take a frame's item out.
                let plan_claimed = matches!(held_full, protocol::WireItem::Plan { .. });
                return self.serve_block_use(i, req.seq, *cell, *hotbar_slot, req.hand, held, plan_claimed);
            }
            // C3c-2 (v81) — a joiner's bow or slingshot shot, cart placement,
            // cast and reel, run on the server.
            protocol::ItemAction::Shoot { weapon, hotbar_slot, held_kind, held_id, held_full, yaw, pitch, charge } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                let aim = Aim { yaw: *yaw, pitch: *pitch, charge: *charge };
                return self.serve_shoot(i, req.seq, *weapon, *hotbar_slot, req.hand, held, aim);
            }
            protocol::ItemAction::PlaceCart { cell, hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                return self.serve_place_cart(i, req.seq, *cell, *hotbar_slot, req.hand, held);
            }
            protocol::ItemAction::PlaceBlimp { cell, hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                return self.serve_place_blimp(i, req.seq, *cell, *hotbar_slot, req.hand, held);
            }
            protocol::ItemAction::Cast { held_kind, held_id, held_full, .. } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                return self.serve_cast(i, req.seq, held);
            }
            protocol::ItemAction::Reel { hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                return self.serve_reel(i, req.seq, *hotbar_slot, req.hand, held);
            }
            // C3c-3a (v83) — a Plan the client minted in its own window,
            // mirrored on the server's copy by marker. Never answered.
            protocol::ItemAction::PlanMinted { source, x, y, z, hotbar_slot, spent, plan, .. } => {
                return self.mirror_joiner_mint(i, *source, [*x, *y, *z], (*hotbar_slot, req.hand), spent.as_ref(), plan, req.seq);
            }
            // C3c-3b (v84) — wallpaper painted, blank paper laid, either
            // peeled: on the server's world, by the shared rule.
            protocol::ItemAction::Attach { x, y, z, face, hotbar_slot, held_kind, held_id, held_full } => {
                let held = held_item_from_wire(*held_kind, *held_id, held_full, &self.server.registry);
                return self.serve_attach(i, req.seq, [*x, *y, *z], *face, *hotbar_slot, req.hand, held);
            }
            protocol::ItemAction::CreativeGive { item } => {
                return self.serve_creative_give(i, req.seq, item);
            }
            protocol::ItemAction::OpenGrave { x, y, z } => {
                return self.serve_open_grave(i, req.seq, (*x, *y, *z));
            }
            protocol::ItemAction::Detach { x, y, z, face } => {
                return self.serve_detach(i, req.seq, [*x, *y, *z], *face);
            }
            // Living world Tier 2 S7 (v100) — an op on a Site Board's list.
            protocol::ItemAction::SiteBoard { pos, op } => {
                return self.serve_site_board(i, req.seq, *pos, *op);
            }
            // Tier 3 S2 (v103) — a member's Welcome of a present guest (`hearth_view.rs`).
            protocol::ItemAction::Hearth { cell, op } => {
                return self.serve_hearth_item(i, req.seq, *cell, *op);
            }
            // Tier 3 S6b-1 (v111) — a joined seat's take of a Plan copy, against its read's one-use offer
            // (`hosted_server/plan_take.rs`). Native only: the web build has no joined play.
            #[cfg(not(target_arch = "wasm32"))]
            protocol::ItemAction::PlanCopy { read_seq, cell, marker, free, hotbar_slot } => {
                return self.serve_plan_copy(i, req.seq, *read_seq, *cell, *marker, *free, *hotbar_slot);
            }
            #[cfg(target_arch = "wasm32")]
            protocol::ItemAction::PlanCopy { .. } => {
                return self.refuse_item_action(i, req.seq, ItemNote::NotNow);
            }
            // Tier 3 S9-9 (v113) — a Great Works op from the joined Work window (`works_view.rs`).
            protocol::ItemAction::Work { stone, opening, op } => {
                return self.serve_work_item(i, req.seq, *stone, *opening, *op);
            }
            #[cfg(not(target_arch = "wasm32"))]
            protocol::ItemAction::PlanStop { ticket } => self.serve_plan_stop(i, *ticket).map(|()| 0),
            #[cfg(target_arch = "wasm32")]
            protocol::ItemAction::PlanStop { .. } => Err(ItemNote::NotNow),
            // Tier 3 S6b-2 (v114) — a joined seat's auto-build, against its upload's one-use offer
            // (`hosted_server/plan_build.rs`, plan final §4.4). Native only: the web build has no joined play.
            #[cfg(not(target_arch = "wasm32"))]
            protocol::ItemAction::PlanBuild { upload_seq, anchor, rot, marker, hotbar_slot, quote } => {
                return self.serve_plan_build(i, req.seq, *upload_seq, *anchor, *rot, *marker, *hotbar_slot, *quote);
            }
            #[cfg(target_arch = "wasm32")]
            protocol::ItemAction::PlanBuild { .. } => {
                return self.refuse_item_action(i, req.seq, ItemNote::NotNow);
            }
        };
        let (accepted, consume_held, note) = match served {
            Ok(n) => (true, n, ItemNote::None.to_wire()),
            Err(note) => (false, 0, note.to_wire()),
        };
        self.send_item_outcome(
            i,
            &protocol::ItemActionOutcomePacket { seq: req.seq, accepted, consume_held, note, window_event, wear_held: false, bite_after: 0 },
        );
    }

    /// Send joiner `i` the outcome `out` of one of its item actions.
    fn send_item_outcome(&mut self, i: usize, out: &protocol::ItemActionOutcomePacket) {
        let pkt = protocol::serialize_packet(protocol::PacketType::ItemActionOutcome, out);
        self.send_to_joined_slot(i, &pkt);
    }

    /// Refuse joiner `i`'s item action `seq` with `note`: nothing changes.
    fn refuse_item_action(&mut self, i: usize, seq: u32, note: crate::item_actions::ItemNote) {
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: false,
            consume_held: 0,
            note: note.to_wire(),
            window_event: 0,
            wear_held: false,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
    }

    /// C3c-3a (v83) — joiner `i` minted a Plan in its own window
    /// (`ItemAction::PlanMinted`: a capture's commit, or an art capture that
    /// spent the Blueprint Paper `spent` with `hand`, from hotbar slot
    /// `hotbar_slot` — the off-hand's own paper for `Hand::Off`).
    /// Mirrored on the server's copy by the client's steps in the client's
    /// order (`plan_mint::mirror_mint`): the marker placeholder lands by
    /// `add_item`, then `spent` is taken by the owed search. Log-only
    /// (`PossessionTally::plan_minted` / `plan_mismatch`, the first shortfall
    /// logged): a mint is believed until C3d. Never answered; it reached the
    /// server in the client's order with its edits, ops and requests (sent as
    /// a Q-drop is). A placeholder that doesn't fit is dropped, never spilled.
    /// C3c-3b — a capture commit's paper tiles leave the server's world
    /// ([`Self::capture_and_take`]).
    fn mirror_joiner_mint(
        &mut self,
        i: usize,
        source: u8,
        cell: [i32; 3],
        (hotbar_slot, hand): (u8, crate::hands::Hand),
        spent: Option<&protocol::WireStack>,
        plan: &protocol::WireItem,
        mint_seq: u32,
    ) {
        let slot = self.action_slot(i, hotbar_slot);
        let decoded = spent.and_then(|w| {
            crate::inventory::stack_from_wire(w, &self.server.registry, crate::inventory::PlanDecode::Marker)
        });
        let spent_unread = spent.is_some() && decoded.is_none();
        let spent = decoded.map(|s| s.item);
        let source = crate::plan_mint::MintSource::from_wire(source);
        // C3c-3b — a capture's commit spends its paper tiles in the server's
        // world too, whatever its copy of the window makes of the mint.
        // Tier 3 S6b-2 (plan final §7.1) — and, scanned before the paper goes, may park its one capture credit,
        // keyed by the report's outer `ItemActionPacket.seq` (§R.4e).
        if source == Some(crate::plan_mint::MintSource::CaptureCommit) {
            self.capture_and_take(i, cell, mint_seq);
        }
        // C3c-3-fix (L3a) — a report whose spend isn't its source's (an art
        // capture with no paper, or another item) is tallied, not clean.
        let spent_ok = crate::plan_mint::spent_is_expected(source, spent.as_ref());
        let Some(sp) = self.server.players.get_mut(i) else { return };
        if !crate::item_actions::can_mirror(sp) {
            return;
        }
        let placeholder = crate::inventory::plan_from_wire(plan);
        let mirrored = crate::plan_mint::mirror_mint(&mut sp.inventory, &mut sp.offhand, slot, hand, placeholder, spent.as_ref());
        let clean = mirrored.clean() && source.is_some() && !spent_unread && spent_ok;
        if sp.possession.note_plan_mint(clean) {
            log::info!(
                "plan mirror (log-only): {}'s {} at ({}, {}, {}) from hotbar slot {slot} didn't match the server's copy \
                 (placed: {}, paid: {}) — mirrored as reported (further mismatches are counted, not logged)",
                sp.display_name,
                source.map_or("Plan mint of an unknown source", crate::plan_mint::MintSource::label),
                cell[0],
                cell[1],
                cell[2],
                mirrored.placed,
                mirrored.paid && !spent_unread,
            );
        }
    }

    /// C3c-3b (v84) — joiner `i` paints the wallpaper, or lays the blank
    /// Blueprint Paper, it claims from hotbar slot `hotbar_slot` (`held`) on
    /// face `face` of the block at `cell` (`ItemAction::Attach`). Judged as a
    /// block use is (in the world and alive, within the server body's reach,
    /// the play mode and plots allow it), then by the shared rule
    /// (`blueprint_attach::attach_rule`: a solid block, a bare face, blank
    /// paper on a Top face only) on the SERVER's world. Accepted: the
    /// attachment is set there (logged, so every joiner and a lending host's
    /// client see it through the stream, the painter included) and the block
    /// is paid as a cart is — an owed take, or believed within the bound
    /// (past it refused, `NothingToTake`); a creative joiner pays nothing, as
    /// single-player's creative paint takes nothing. Refused: nothing changes;
    /// the note says why.
    #[allow(clippy::too_many_arguments)]
    fn serve_attach(
        &mut self,
        i: usize,
        seq: u32,
        cell: [i32; 3],
        face: u8,
        hotbar_slot: u8,
        hand: crate::hands::Hand,
        held: Option<crate::item::Item>,
    ) {
        use crate::item_actions::ItemNote;
        let now = self.server.tick_counter;
        let creative = self.server.play_mode.is_creative();
        let pos = (cell[0], cell[1], cell[2]);
        let judged = (|| {
            let sp = self.server.players.get(i).ok_or(ItemNote::NotNow)?;
            if !sp.server_simulated || !sp.is_present_and_alive() {
                return Err(ItemNote::NotNow);
            }
            let Some(crate::item::Item::Block(block)) = held.as_ref() else { return Err(ItemNote::NothingToTake) };
            if !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
                return Err(ItemNote::OutOfReach);
            }
            if self.remote_may_touch(sp, cell[0], cell[2]).is_err() {
                return Err(ItemNote::NotHere);
            }
            let current = self.server.world.get_block(cell[0], cell[1], cell[2]);
            let npub = verified_npub(sp.verified_pubkey);
            if !economy_owner_allows(&self.server.world, pos, current, npub.as_deref()) {
                return Err(ItemNote::NotHere);
            }
            crate::blueprint_attach::attach_rule(&self.server.world, &self.server.registry, pos, usize::from(face), *block)
                .map_err(crate::blueprint_attach::AttachRefusal::note)
        })();
        let att = match judged {
            Ok(att) => att,
            Err(note) => return self.refuse_item_action(i, seq, note),
        };
        let Some(item) = held else { return };
        let Some(sp) = self.server.players.get_mut(i) else { return };
        let believed = if creative {
            0
        } else {
            match crate::window_ops::believe_pay(sp, &item, 1, now) {
                Ok(n) => n,
                Err(over) => {
                    self.note_believed_use(i, 0, over, now);
                    return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
                }
            }
        };
        self.server.world.set_face_attachment(pos, usize::from(face), att);
        let window_event = if creative {
            0
        } else if believed > 0 {
            self.note_believed_use(i, believed, 0, now);
            0
        } else {
            let slot = self.action_slot(i, hotbar_slot);
            self.shadow_take_owed(i, slot, hand, &item, 1, "on a wall or floor")
        };
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: u8::from(!creative),
            note: 0,
            window_event,
            wear_held: false,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
    }

    /// C3c-3b (v84) — joiner `i` peels the wallpaper or blank paper off face
    /// `face` of the block at `cell` (`ItemAction::Detach`). Judged as an
    /// attach is (in the world and alive, reach, play mode and plots: a
    /// single-player peel sits inside the same anti-grief guard), and the
    /// face must hold wallpaper or blank paper on the SERVER's world (bare —
    /// another player peeled it first — or a laid Blueprint, which a joiner
    /// can't lift (C3c-3r): `NothingToTake`, silent). Accepted: it is removed
    /// there (logged and streamed) and what it recovers to
    /// (`blueprint_attach::recovered_item_for`) is granted
    /// (`grant_to_joiner`: what the client can't hold comes back as a ground
    /// item). It costs nothing.
    fn serve_detach(&mut self, i: usize, seq: u32, cell: [i32; 3], face: u8) {
        use crate::item_actions::ItemNote;
        use crate::world::FaceAttachment;
        let pos = (cell[0], cell[1], cell[2]);
        let judged = (|| {
            let sp = self.server.players.get(i).ok_or(ItemNote::NotNow)?;
            if !sp.server_simulated || !sp.is_present_and_alive() {
                return Err(ItemNote::NotNow);
            }
            if !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
                return Err(ItemNote::OutOfReach);
            }
            if self.remote_may_touch(sp, cell[0], cell[2]).is_err() {
                return Err(ItemNote::NotHere);
            }
            let current = self.server.world.get_block(cell[0], cell[1], cell[2]);
            let npub = verified_npub(sp.verified_pubkey);
            if !economy_owner_allows(&self.server.world, pos, current, npub.as_deref()) {
                return Err(ItemNote::NotHere);
            }
            if !self.server.registry.is_solid(current) {
                return Err(ItemNote::NotHere);
            }
            match self.server.world.face_attachment_at(pos, usize::from(face)) {
                Some(FaceAttachment::Wallpaper(_) | FaceAttachment::BlueprintBlank) => Ok(()),
                Some(FaceAttachment::Blueprint(_)) | None => Err(ItemNote::NothingToTake),
            }
        })();
        if let Err(note) = judged {
            return self.refuse_item_action(i, seq, note);
        }
        let Some(att) = self.server.world.remove_face_attachment(pos, usize::from(face)) else { return };
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: 0,
            note: 0,
            window_event: 0,
            wear_held: false,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
        let item = crate::blueprint_attach::recovered_item_for(&att);
        self.grant_to_joiner(i, [crate::item::ItemStack { item, count: 1 }]);
    }

    /// C3c-3b — joiner `i` committed a capture whose stamped tile is `cell`
    /// (`PlanMinted { source: CaptureCommit }`): the blank paper of that
    /// capture leaves the SERVER's world (`plan::checked_capture_tiles`: the
    /// bounded whole-component preflight from `cell`, then each tile's
    /// paper removed — logged for every copy). Reach and every tile's
    /// permissions pass before mutation. Mint itself remains log-only.
    ///
    /// Tier 3 S6b-2 (plan final §7.1, §R.4f) — the one authorised capture operation. Between the preflight and the
    /// take, a Mirror, signed-in seat with a scan token, on a host with a scan left this tick, has the volume above
    /// **the same tiles** captured (`plan::capture_from_tiles`); both budgets are charged first, whatever the scan
    /// returns. The paper goes either way; only then, and only for a scan that made a Plan, a one-use
    /// `PendingCapture { mint_seq, design_hash }` is parked (at most [`plan_upload::PENDING_CAPTURES`] a seat,
    /// the oldest replaced, each living [`plan_upload::PENDING_CAPTURE_TICKS`]). Its upload (`Capture { mint_seq
    /// }`) may then credit the maker (`plan_upload_serve`).
    fn capture_and_take(&mut self, i: usize, cell: [i32; 3], mint_seq: u32) {
        let Some(sp) = self.server.players.get(i) else { return };
        if !sp.server_simulated || !sp.is_present_and_alive()
            || !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
            return;
        }
        let npub = verified_npub(sp.verified_pubkey);
        let Ok(tiles) = crate::plan::checked_capture_tiles(&self.server.world, (cell[0], cell[1], cell[2]), |pos| {
            self.remote_may_touch(sp, pos.0, pos.2).is_ok()
                && economy_owner_allows(&self.server.world, pos, self.server.world.get_block(pos.0, pos.1, pos.2), npub.as_deref())
        }) else { return };
        // The scan, its budgets and the pending capture are native only: the web build has no joiners and no
        // `plan_uploads` (it only removes the paper).
        #[cfg(not(target_arch = "wasm32"))]
        let design_hash = {
            let mirror = sp.verified_pubkey.is_some() && !self.strict_slot(i);
            let now = self.server_tick;
            let mut design_hash = None;
            if mirror
                && self.plan_uploads.host_scan_left(now)
                && self.upload_seat(i).is_some_and(|seat| seat.scans.try_take(1, now))
                && self.plan_uploads.take_host_scan(now)
            {
                #[cfg(test)]
                {
                    self.plan_uploads.scans_run += 1;
                }
                design_hash = crate::plan::capture_from_tiles(&self.server.world, &tiles, "survival")
                    .ok()
                    .map(|c| crate::plan_wash::design_hash(&c.data));
            }
            design_hash
        };
        crate::plan::remove_capture_paper(&mut self.server.world, &tiles);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(design_hash) = design_hash {
            let now = self.server_tick;
            if let Some(seat) = self.upload_seat(i) {
                let (attach_gen, life) = (seat.attach_gen, seat.life);
                seat.pending
                    .retain(|p| now.saturating_sub(p.at) <= plan_upload::PENDING_CAPTURE_TICKS && p.mint_seq != mint_seq);
                if seat.pending.len() >= plan_upload::PENDING_CAPTURES {
                    seat.pending.remove(0);
                }
                seat.pending.push(plan_upload::PendingCapture { attach_gen, life, mint_seq, design_hash, at: now });
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = mint_seq;
    }

    /// C3c-2 — the hotbar slot an item action of joiner `i` names, or its
    /// current one when the slot it names is out of the hotbar.
    fn action_slot(&self, i: usize, hotbar_slot: u8) -> usize {
        self.server.players.get(i).map_or(0, |sp| if hotbar_slot < 9 { usize::from(hotbar_slot) } else { sp.hotbar_slot })
    }

    /// C3c-2 — may joiner `i` act with its hands now: a server-simulated
    /// body in the world and alive.
    fn joiner_may_act(&self, i: usize) -> bool {
        self.server.players.get(i).is_some_and(|sp| sp.server_simulated && sp.is_present_and_alive())
    }

    /// C3c-2 (v81) — joiner `i` shoots its bow or slingshot (`ItemAction::
    /// Shoot`), claimed from hotbar slot `hotbar_slot` as `held`. The shared
    /// rules (`shot`), run by the SERVER for this player:
    /// - the claim must be the weapon it names, and the shot due on the
    ///   server's schedule ([`crate::shot::SHOT_COOLDOWN_TICKS`] less
    ///   [`crate::shot::SHOT_JITTER_TICKS`]; sooner: `TooSoon`);
    /// - the ammo (`shot::ammo_for`) is judged as a block use's pay is: what
    ///   the server's copy of the window can't hold is believed — C3c-2-fix
    ///   (M2) within the joiner's own small believed-AMMO bound
    ///   (`window_ops::BelievedAmmo`: 16, then one every 4 s; tallied
    ///   `ammo_believed`) — and past it the shot is refused (`NoAmmo`,
    ///   silent). The weapon, when the copy holds none of its kind, is
    ///   believed 1 against the believed bound (`tool_believed`; past it
    ///   `NothingToTake`). A creative joiner is unbounded;
    /// - the projectile is spawned in the server's world, from the server's
    ///   own position for this player at eye height (never a client-sent
    ///   origin), along the request's yaw and pitch, at its charge clamped to
    ///   the weapon's maximum (`shot::launch`), owned by the joiner
    ///   (`Attacker::Remote`), so it follows a host's arrow's rules;
    /// - accepted, the outcome is TWO window events in a row: the owed take of
    ///   one ammo (none for a believed unit), then the weapon's wear; it
    ///   carries the second's number, so the client applies both with it and
    ///   the server's copy applies both once the client says so.
    fn serve_shoot(
        &mut self,
        i: usize,
        seq: u32,
        weapon: protocol::ShotWeapon,
        hotbar_slot: u8,
        hand: crate::hands::Hand,
        held: Option<crate::item::Item>,
        aim: Aim,
    ) {
        use crate::item_actions::ItemNote;
        let now = self.server.tick_counter;
        let creative = self.server.play_mode.is_creative();
        if !self.joiner_may_act(i) {
            return self.refuse_item_action(i, seq, ItemNote::NotNow);
        }
        let tool = match &held {
            Some(crate::item::Item::Tool(t)) if crate::shot::weapon_of(held.as_ref()) == Some(weapon) => *t,
            _ => return self.refuse_item_action(i, seq, ItemNote::NothingToTake),
        };
        if !aim.yaw.is_finite() || !aim.pitch.is_finite() {
            return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
        }
        let slot = self.action_slot(i, hotbar_slot);
        let Some(sp) = self.server.players.get_mut(i) else { return };
        // v101 — the round the client's rule spends: the off-hand's when it
        // holds ammo this weapon shoots, else the weapon's own from the bag
        // (`shot::round_for`), taken off-hand first on both copies
        // (`joiner_actions::owed_hand`).
        let ammo = crate::shot::round_for(weapon, sp.offhand.as_ref());
        if now + crate::shot::SHOT_JITTER_TICKS < sp.next_shot_tick {
            sp.possession.shot_too_soon = sp.possession.shot_too_soon.saturating_add(1);
            return self.refuse_item_action(i, seq, ItemNote::TooSoon);
        }
        // C3c-2-fix (M2) — what the copy can't cover: the ammo from the
        // believed-AMMO bound (`NoAmmo` past it), the weapon from the believed
        // bound (`NothingToTake` past it). Both looked at before either is
        // charged, so a refusal charges nothing.
        let (ammo_short, weapon_short) = if creative {
            (0, 0)
        } else {
            (crate::window_ops::pay_short(sp, &ammo, 1), crate::window_ops::wear_short(sp, &tool))
        };
        if ammo_short > 0 && !sp.container_sent.believed_ammo.can_take(ammo_short, now) {
            self.note_believed_request(i, 0, 0, true, now);
            return self.refuse_item_action(i, seq, ItemNote::NoAmmo);
        }
        if weapon_short > 0 && !sp.container_sent.believed.can_take(weapon_short, now) {
            self.note_believed_request(i, 0, 0, true, now);
            return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
        }
        let Some(sp) = self.server.players.get_mut(i) else { return };
        let views = &mut sp.container_sent;
        let believed = if ammo_short > 0 && views.believed_ammo.try_take(ammo_short, now) { ammo_short } else { 0 };
        let tool_believed = if weapon_short > 0 && views.believed.try_take(weapon_short, now) { weapon_short } else { 0 };
        sp.next_shot_tick = sp.next_shot_tick.max(now) + crate::shot::SHOT_COOLDOWN_TICKS;
        crate::spawn_protection::disarm(sp);
        let shooter = crate::entity::Shooter {
            who: crate::combat::Attacker::Remote { slot: i, generation: sp.attach_gen },
            owner_key: sp.pet_owner_key().unwrap_or_default(),
        };
        let eye = sp.player.eye_pos();
        let dir = crate::camera::forward_from(aim.yaw, aim.pitch);
        crate::shot::spawn(&mut self.server.ecs, &crate::shot::launch(weapon, eye, dir, aim.charge), Some(shooter));
        if believed > 0 || tool_believed > 0 {
            self.note_believed_request(i, believed, tool_believed, false, now);
        }
        if believed == 0 {
            self.shadow_take_owed(i, slot, crate::hands::Hand::Off, &ammo, 1, "on a shot");
        }
        let window_event = match self.server.players.get_mut(i) {
            Some(sp) => crate::window_events::queue(sp, crate::window_events::WindowEvent::WearWeapon { hand, slot, tool }, now),
            None => 0,
        };
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: 1,
            note: 0,
            window_event,
            wear_held: window_event != 0,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
    }

    /// C3c-2 (v81) — joiner `i` places the cart item claimed from hotbar slot
    /// `hotbar_slot` (`held`) on the rail at `cell` (`ItemAction::PlaceCart`).
    /// Judged as a block use is (in the world and alive, the cell a TRACK on
    /// the server, within the server body's reach, the play mode and plots
    /// allow it) and by the shared guard on the SERVER's entities
    /// (`cart::cart_here`: one cart a cell, `CartHere`). The cart of the
    /// item's hull (`cart::cart_hull_for_item`) is spawned in the server's
    /// world, which every joiner sees through the entity mirror. The item is
    /// paid as a block use's is: an owed take, or believed within the bound
    /// (past it refused, `NothingToTake`).
    fn serve_place_cart(
        &mut self,
        i: usize,
        seq: u32,
        cell: [i32; 3],
        hotbar_slot: u8,
        hand: crate::hands::Hand,
        held: Option<crate::item::Item>,
    ) {
        use crate::item_actions::ItemNote;
        let now = self.server.tick_counter;
        let creative = self.server.play_mode.is_creative();
        let pos = (cell[0], cell[1], cell[2]);
        let judged = (|| {
            let sp = self.server.players.get(i).ok_or(ItemNote::NotNow)?;
            if !sp.server_simulated || !sp.is_present_and_alive() {
                return Err(ItemNote::NotNow);
            }
            if self.server.world.get_block(pos.0, pos.1, pos.2) != crate::rail::TRACK {
                return Err(ItemNote::NotThatBlock);
            }
            if !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
                return Err(ItemNote::OutOfReach);
            }
            if self.remote_may_touch(sp, cell[0], cell[2]).is_err() {
                return Err(ItemNote::NotHere);
            }
            let hull = match &held {
                Some(crate::item::Item::Material(m)) => crate::cart::cart_hull_for_item(*m),
                _ => None,
            };
            let hull = hull.ok_or(ItemNote::NothingToTake)?;
            if crate::cart::cart_here(&self.server.ecs, pos) {
                return Err(ItemNote::CartHere);
            }
            Ok(hull)
        })();
        let hull = match judged {
            Ok(hull) => hull,
            Err(note) => return self.refuse_item_action(i, seq, note),
        };
        let Some(item) = held else { return };
        let Some(sp) = self.server.players.get_mut(i) else { return };
        let believed = if creative {
            0
        } else {
            match crate::window_ops::believe_pay(sp, &item, 1, now) {
                Ok(n) => n,
                Err(over) => {
                    self.note_believed_use(i, 0, over, now);
                    return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
                }
            }
        };
        crate::cart::spawn_cart_with_hull(&mut self.server.ecs, pos, hull);
        let window_event = if believed > 0 {
            self.note_believed_use(i, believed, 0, now);
            0
        } else {
            let slot = self.action_slot(i, hotbar_slot);
            self.shadow_take_owed(i, slot, hand, &item, 1, "placing a cart")
        };
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: 1,
            note: 0,
            window_event,
            wear_held: false,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
    }

    /// C3c-2 (v81) — joiner `i` casts the fishing rod it claims (`held`,
    /// `ItemAction::Cast`). The server looks for water along the cast from
    /// ITS position and look for this player (`fishing::finds_water`;
    /// `NoWater`), records the cast (`ServerPlayer::fishing`: the tick its
    /// fish bites, drawn by `fishing::wait_ticks` on the server's seed) and
    /// answers with the wait (`bite_after`). A cast replaces a line already
    /// out. It costs nothing. C3c-2-fix (M2) — a rod the server's copy holds
    /// none of is believed 1 against the joiner's believed bound
    /// (`tool_believed`), and past it the cast is refused (`NothingToTake`);
    /// a reel's rod likewise.
    fn serve_cast(&mut self, i: usize, seq: u32, held: Option<crate::item::Item>) {
        use crate::item_actions::ItemNote;
        if !self.joiner_may_act(i) {
            return self.refuse_item_action(i, seq, ItemNote::NotNow);
        }
        let Some(crate::item::Item::Tool(rod)) = held.filter(|h| is_rod(Some(h))) else {
            return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
        };
        if !self.believe_request_tool(i, &rod) {
            return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
        }
        let seed = self.server.use_seed(i, SEED_BITE);
        let now = self.server.tick_counter;
        let Some((eye, dir)) =
            self.server.players.get(i).map(|sp| (sp.player.eye_pos(), crate::camera::forward_from(sp.yaw, sp.pitch)))
        else {
            return;
        };
        let world = &self.server.world;
        if !crate::fishing::finds_water(eye, dir, |x, y, z| world.is_water(x, y, z)) {
            return self.refuse_item_action(i, seq, ItemNote::NoWater);
        }
        let wait = crate::fishing::wait_ticks(seed);
        if let Some(sp) = self.server.players.get_mut(i) {
            sp.fishing = Some(now + wait);
        }
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: 0,
            note: 0,
            window_event: 0,
            wear_held: false,
            bite_after: u16::try_from(wait).unwrap_or(u16::MAX),
        };
        self.send_item_outcome(i, &out);
    }

    /// C3c-2 (v81) — joiner `i` reels its line in with the rod it claims
    /// from hotbar slot `hotbar_slot` (`held`, `ItemAction::Reel`). With no
    /// cast recorded it is refused (`NoLine`, silent). The line comes in
    /// either way. Before the server's bite (less `fishing::REEL_SLACK_TICKS`)
    /// nothing is caught or spent (`NothingBit`); after it the server rolls
    /// the catch on its own seed (`fishing::roll_catch`) and grants it
    /// (`grant_to_joiner`: what the client can't hold comes back as a ground
    /// item, never lost), and the rod wears once (`wear_held`, a window
    /// event).
    fn serve_reel(&mut self, i: usize, seq: u32, hotbar_slot: u8, hand: crate::hands::Hand, held: Option<crate::item::Item>) {
        use crate::item_actions::ItemNote;
        if !self.joiner_may_act(i) {
            return self.refuse_item_action(i, seq, ItemNote::NotNow);
        }
        let Some(crate::item::Item::Tool(rod)) = held.filter(|h| is_rod(Some(h))) else {
            return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
        };
        if !self.believe_request_tool(i, &rod) {
            return self.refuse_item_action(i, seq, ItemNote::NothingToTake);
        }
        let now = self.server.tick_counter;
        let seed = self.server.use_seed(i, SEED_CATCH);
        let slot = self.action_slot(i, hotbar_slot);
        let Some(sp) = self.server.players.get_mut(i) else { return };
        let Some(bite) = sp.fishing.take() else {
            return self.refuse_item_action(i, seq, ItemNote::NoLine);
        };
        if !crate::fishing::hooked(now, bite) {
            return self.refuse_item_action(i, seq, ItemNote::NothingBit);
        }
        let window_event = crate::window_events::queue(sp, crate::window_events::WindowEvent::WearWeapon { hand, slot, tool: rod }, now);
        let out = protocol::ItemActionOutcomePacket {
            seq,
            accepted: true,
            consume_held: 0,
            note: 0,
            window_event,
            wear_held: true,
            bite_after: 0,
        };
        self.send_item_outcome(i, &out);
        self.grant_to_joiner(i, vec![crate::fishing::roll_catch(seed)]);
    }

    /// A refused block use: the outcome that takes and wears nothing, with `note` (the joiner
    /// undoes nothing, it predicted nothing).
    fn refuse_block_use(&mut self, i: usize, seq: u32, note: crate::item_actions::ItemNote) {
        let pkt = protocol::serialize_packet(
            protocol::PacketType::ItemActionOutcome,
            &protocol::ItemActionOutcomePacket {
                seq,
                accepted: false,
                consume_held: 0,
                note: note.to_wire(),
                window_event: 0,
                wear_held: false,
                bite_after: 0,
            },
        );
        self.send_to_joined_slot(i, &pkt);
    }

    /// C3b-2 — joiner `i` right-clicked the composter, drying rack,
    /// campfire, item frame or hive at `cell` with `held`, from hotbar slot
    /// `hotbar_slot` (`ItemAction::UseBlock`). Judged as a container open is
    /// ([`Self::judge_block_use`]), then the shared rule (`block_use`) runs on
    /// the server's REAL block entity, created if missing. Accepted: what the
    /// hand pays is the outcome's window event — the owed take of one
    /// (`shadow_take_owed`), or shears' wear (`WindowEvent::WearWeapon`, as an
    /// accepted swing's) — and what it gains rides `InventoryGrant`s after it
    /// (`grant_to_joiner`: the whole stack, whatever the window holds; what
    /// the client can't hold comes back as a ground item). A smouldering fire
    /// it fuelled relights ([`Self::relight_campfire`]). Refused: nothing
    /// changes; the note says why. Every joiner sees the block's new state
    /// through its view (`block_views`, sent from [`Self::broadcast_state`]).
    ///
    /// C3b-2-fix (M2) — the take is judged before the rule's change is kept
    /// (`block_use::use_block_admitted`): what the server's copy of the
    /// joiner's window can't cover is believed within the joiner's bound
    /// (`window_ops::believe_pay`, the believed-deposit bucket), and past it
    /// the use is refused (`NothingToTake`: the server takes nothing it can't
    /// believe; silent, as the client's own "takes nothing" is). A creative
    /// joiner is unbounded, as its container deposits are. (M3) An accepted
    /// use on a lent world is remeshed by the host's client
    /// (`lent_edit_cells`: a frame's item is drawn).
    fn serve_block_use(
        &mut self,
        i: usize,
        seq: u32,
        cell: [i32; 3],
        hotbar_slot: u8,
        hand: crate::hands::Hand,
        held: Option<crate::item::Item>,
        plan_claimed: bool,
    ) {
        use crate::item_actions::ItemNote;
        if plan_claimed {
            // C3c-3-fix (M2) — no block takes a Plan: refused before anything
            // is judged, nothing taken, nothing placed.
            return self.refuse_block_use(i, seq, ItemNote::NothingToTake);
        }
        // Tier 3 S2 B1 (T §7.5) — a strike: flint and steel or the Firestarter claimed, a keg or a
        // flammable block at the cell. Its own judging (`serve_strike`): `judge_block_use` names
        // no keg and would refuse one with `NotThatBlock` before its reach checks.
        if self.serve_strike(i, seq, cell, hotbar_slot, hand, held.as_ref()) {
            return;
        }
        // Living world S3 — a Feast Table pays the whole stack and needs its
        // guests: its own rule (`feast`), judged the same way as any block use.
        if self.judge_block_use(i, cell) == Ok(crate::block_use::UseKind::Feast) {
            return self.serve_feast(i, seq, cell, hotbar_slot, held);
        }
        let pos = (cell[0], cell[1], cell[2]);
        // Tier 3 S2 (T §7.5, review of B3) — the guest rule covers harvesting: a bucket or shears on
        // a hive another player placed, in a place the joiner is not of, takes nothing and wears
        // nothing. Asked before the hive is read. (A machine or container's use is no harvest.)
        if self.judge_block_use(i, cell) == Ok(crate::block_use::UseKind::Hive)
            && crate::block_use::hive_harvests(held.as_ref())
            && crate::places::protect::guest_may_not_break(
                &self.server.world,
                pos,
                self.joiner_standing_key(i).as_ref(),
                self.hearth_creative(),
            )
        {
            return self.refuse_block_use(i, seq, ItemNote::NotHere);
        }
        let stack = held.clone().map(|item| crate::item::ItemStack { item, count: 1 });
        let creative = self.server.play_mode.is_creative();
        let now = self.server.tick_counter;
        // C3c-2 — a stick's friction strikes on the server's roll.
        let struck = crate::campfire::friction_strikes(self.server.use_seed(i, SEED_FRICTION));
        let (mut believed, mut over_bound, mut tool_believed) = (0u32, 0u32, 0u32);
        let used = self.judge_block_use(i, cell).and_then(|kind| {
            let server = &mut self.server;
            let Some(sp) = server.players.get_mut(i) else { return Err(ItemNote::NotNow) };
            let mut admit = |u: &crate::block_use::Used| -> Result<(), ItemNote> {
                // C3c-2-fix (M2) — a Firestarter lighting (it neither pays nor
                // wears) with no Firestarter in the copy: believed 1 within
                // the same bound (`tool_believed`), refused past it.
                if u.effect == crate::block_use::Effect::Lit
                    && u.pay == 0
                    && !u.wear
                    && !creative
                    && let Some(item @ crate::item::Item::Material(crate::item::MaterialId::MagnesiumFirestarter)) = held.as_ref()
                {
                    return match crate::window_ops::believe_pay(sp, item, 1, now) {
                        Ok(n) => {
                            tool_believed = n;
                            Ok(())
                        }
                        Err(n) => {
                            over_bound = n;
                            Err(ItemNote::NothingToTake)
                        }
                    };
                }
                // C3c-1-fix (L-3) — a use that only wears its tool (shears on
                // a hive) with a tool the copy doesn't hold is believed within
                // the same bound, and refused past it.
                if u.pay == 0
                    && u.wear
                    && !creative
                    && let Some(crate::item::Item::Tool(tool)) = held.as_ref()
                {
                    return match crate::window_ops::believe_wear(sp, tool, now) {
                        Ok(n) => {
                            believed = n;
                            Ok(())
                        }
                        Err(n) => {
                            over_bound = n;
                            Err(ItemNote::NothingToTake)
                        }
                    };
                }
                // Tier 3 S8g-2 (fix round, B3) — Creative's admission is unbounded (no shortfall
                // judged or charged; the accepted use still settles its owed take), but a
                // never-believed item (a Grappling Hook) is checked against the copy: no claimed
                // hook goes into a frame (and out again as a real pickup) without one in hand.
                let Some(item) = held.as_ref().filter(|it| u.pay > 0 && (!creative || crate::window_ops::never_believed(it))) else {
                    return Ok(());
                };
                let checked = if creative { crate::window_ops::pay_short(sp, item, u32::from(u.pay)) } else { 0 };
                if checked > 0 {
                    over_bound = checked;
                    return Err(ItemNote::NothingToTake);
                }
                if creative {
                    return Ok(());
                }
                match crate::window_ops::believe_pay(sp, item, u32::from(u.pay), now) {
                    Ok(n) => {
                        believed = n;
                        Ok(())
                    }
                    Err(n) => {
                        over_bound = n;
                        Err(ItemNote::NothingToTake)
                    }
                }
            };
            // C3c-2 — an unlit campfire and a lighter in hand: the lighting
            // rule, before the campfire's (a stick there is friction, never
            // fuel).
            if kind == crate::block_use::UseKind::Campfire
                && let Some(lit) = crate::block_use::light_block_admitted(&server.world, pos, stack.as_ref(), struck, &mut admit)
            {
                return lit;
            }
            // BRIDGE: the joiner's room is not checked — replace when C3d makes
            // the server window the truth (then a gain that doesn't fit the
            // server's window is refused, as single-player leaves it in place).
            crate::block_use::use_block_admitted(&mut server.world, pos, kind, stack.as_ref(), &|_| true, &mut admit)
        });
        if believed > 0 || over_bound > 0 {
            self.note_believed_use(i, believed, over_bound, now);
        }
        if tool_believed > 0 {
            self.note_believed_request(i, 0, tool_believed, false, now);
        }
        // C3c-2 — an accepted use can carry a note too: a missed friction or
        // an unfuelled flint strike still spent or wore.
        let (used, note) = match used {
            Ok(used) => {
                let note = used.effect.note();
                (Some(used), note)
            }
            Err(note) => (None, note),
        };
        if used.is_some() && self.lends_host_world() {
            self.lent_edit_cells.push(pos);
        }
        if used.as_ref().is_some_and(|u| u.relit) {
            self.relight_campfire(pos);
        }
        let mut window_event = 0;
        let (pay, wear) = used.as_ref().map_or((0, false), |u| (u.pay, u.wear));
        if let Some(held) = &held {
            let slot = self
                .server
                .players
                .get(i)
                .map_or(0, |sp| if hotbar_slot < 9 { usize::from(hotbar_slot) } else { sp.hotbar_slot });
            // M2 — a believed unit is tallied, not owed: the server's copy
            // never held it (as a believed container deposit's).
            let owed = pay.saturating_sub(u8::try_from(believed).unwrap_or(u8::MAX));
            if owed > 0 {
                window_event = self.shadow_take_owed(i, slot, hand, held, owed, "on a block");
            } else if wear
                && let crate::item::Item::Tool(tool) = held
                && let Some(sp) = self.server.players.get_mut(i)
            {
                let now = self.server.tick_counter;
                let event = crate::window_events::WindowEvent::WearWeapon { hand, slot, tool: *tool };
                window_event = crate::window_events::queue(sp, event, now);
            }
        }
        let pkt = protocol::serialize_packet(
            protocol::PacketType::ItemActionOutcome,
            &protocol::ItemActionOutcomePacket {
                seq,
                accepted: used.is_some(),
                consume_held: pay,
                note: note.to_wire(),
                window_event,
                wear_held: window_event != 0 && wear,
                bite_after: 0,
            },
        );
        self.send_to_joined_slot(i, &pkt);
        if let Some(used) = used {
            self.grant_to_joiner(i, used.gain);
        }
    }

    /// C3c-2-fix (M2) — joiner `i`'s use request needs `tool` (a cast's or a
    /// reel's rod): when the server's copy holds no tool of its kind, 1 is
    /// believed against the joiner's believed bound (`window_ops::
    /// believe_wear`; tallied `tool_believed`). `false` when the bound can't
    /// pay: the caller refuses the request. A creative joiner is unbounded.
    fn believe_request_tool(&mut self, i: usize, tool: &crate::crafting::Tool) -> bool {
        let now = self.server.tick_counter;
        if self.server.play_mode.is_creative() {
            return true;
        }
        let Some(sp) = self.server.players.get_mut(i) else { return false };
        match crate::window_ops::believe_wear(sp, tool, now) {
            Ok(n) => {
                if n > 0 {
                    self.note_believed_request(i, 0, n, false, now);
                }
                true
            }
            Err(_) => {
                self.note_believed_request(i, 0, 0, true, now);
                false
            }
        }
    }

    /// C3c-2-fix (M2) — joiner `i`'s use request spent `ammo` units and
    /// wore or needed `tool` units its server copy didn't hold (within their
    /// bounds; tallied `ammo_believed`, `tool_believed`), or was `refused`
    /// past a bound (`use_refused`); logged, rate-limited, as a believed
    /// block-use pay is. BRIDGE: C3d refuses what the server's window can't
    /// cover — replace when the flip lands.
    fn note_believed_request(&mut self, i: usize, ammo: u32, tool: u32, refused: bool, now: u64) {
        let Some(sp) = self.server.players.get_mut(i) else { return };
        sp.possession.ammo_believed = sp.possession.ammo_believed.saturating_add(ammo);
        sp.possession.tool_believed = sp.possession.tool_believed.saturating_add(tool);
        if refused {
            sp.possession.use_refused = sp.possession.use_refused.saturating_add(1);
        }
        let due = sp.possession.note_mismatch(now);
        let verdict = if refused {
            "past the believed bound — refused".to_string()
        } else {
            format!("{ammo} ammo and {tool} tool unit(s) believed")
        };
        log::log!(
            crate::joiner_inventory::mismatch_log_level(due),
            "possession check (log-only): {} made a request with item(s) the server's copy of their inventory \
             didn't hold — {verdict}{}",
            sp.display_name,
            held_back_note(due),
        );
    }

    /// C3b-2-fix (M2) — joiner `i`'s block use took `believed` units its
    /// server copy didn't hold (within the bound), or was refused for
    /// `over_bound` units past it: tallied (`use_believed`, `use_refused`)
    /// and logged, rate-limited, as a believed container deposit is.
    fn note_believed_use(&mut self, i: usize, believed: u32, over_bound: u32, now: u64) {
        let Some(sp) = self.server.players.get_mut(i) else { return };
        sp.possession.use_believed = sp.possession.use_believed.saturating_add(believed);
        if over_bound > 0 {
            sp.possession.use_refused = sp.possession.use_refused.saturating_add(1);
        }
        let due = sp.possession.note_mismatch(now);
        let verdict = if over_bound > 0 { "past the believed bound — refused" } else { "believed" };
        log::log!(
            crate::joiner_inventory::mismatch_log_level(due),
            "possession check (log-only): {} used a block with {} item(s) the server's copy of their inventory \
             didn't hold — {verdict}{}",
            sp.display_name,
            believed.max(over_bound),
            held_back_note(due),
        );
    }

    /// C3b-2 — may joiner `i` use the block at `cell`, and what is it? In the
    /// world and alive; the cell holds a composter, drying rack, campfire,
    /// item frame or hive on the server; within the server body's reach (the
    /// block-edit envelope with C3a-fix-2's server slack,
    /// `container_window::container_in_server_reach`); and the play mode and
    /// plot rules let it touch the cell ([`Self::remote_may_touch`]).
    fn judge_block_use(&self, i: usize, cell: [i32; 3]) -> Result<crate::block_use::UseKind, crate::item_actions::ItemNote> {
        use crate::item_actions::ItemNote;
        let sp = self.server.players.get(i).ok_or(ItemNote::NotNow)?;
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return Err(ItemNote::NotNow);
        }
        let block_at = self.server.world.get_block(cell[0], cell[1], cell[2]);
        let kind = crate::block_use::UseKind::of_block(block_at).ok_or(ItemNote::NotThatBlock)?;
        if !crate::container_window::container_in_server_reach(sp.player.eye_pos(), cell) {
            return Err(ItemNote::OutOfReach);
        }
        if self.remote_may_touch(sp, cell[0], cell[2]).is_err() {
            return Err(ItemNote::NotHere);
        }
        Ok(kind)
    }

    /// C3b-2 — fuel brought the smouldering campfire at `cell` back to life:
    /// its block goes `CAMPFIRE_UNLIT → CAMPFIRE` the way a joiner's own
    /// lighting edit lands — broadcast to everyone, remeshed by a lending
    /// host's client, and its smoke pillar raised from the server's campfire
    /// ([`Self::derive_campfire_edit`]).
    fn relight_campfire(&mut self, cell: (i32, i32, i32)) {
        let (x, y, z) = cell;
        let old = self.server.world.get_block(x, y, z);
        if old != crate::block::CAMPFIRE_UNLIT {
            return;
        }
        self.server.world.set_block(x, y, z, crate::block::CAMPFIRE);
        let meta = self.server.world.meta_at(x, y, z);
        self.pending_block_changes.push(protocol::BlockChange { x, y, z, new_block: crate::block::CAMPFIRE, meta });
        if self.lends_host_world() {
            self.lent_edit_cells.push(cell);
        }
        self.derive_campfire_edit(cell, old, crate::block::CAMPFIRE);
    }

    /// C3a-fix-1 (D-M2) — joiner `i`'s client says `count` of the stack its
    /// window event `event` granted didn't fit (`ItemAction::GrantUnfit`).
    /// Clamped to that grant (`window_events::return_unfit`, which also takes
    /// it back out of the server's copy of the window as far as that copy
    /// holds it), then spawned as a real ground item at the server body's
    /// feet, thrown as the joiner's own (`window_events::spawn_unfit`):
    /// everyone sees it and anyone else can take it; the joiner can't for the
    /// drop delay, and its own pickups follow its window for a while
    /// (`window_events::UNFIT_HOLD_TICKS`), so it isn't vacuumed straight
    /// back. Only what came back is spawned (C3b-fix-b, B-M2). A body not in
    /// the world gets nothing spawned.
    fn return_joiner_unfit(&mut self, i: usize, event: u32, count: u8) {
        let now = self.server.tick_counter;
        let Some(sp) = self.server.players.get_mut(i) else { return };
        if !sp.server_simulated || !sp.is_in_world() {
            return;
        }
        let Some(stack) = crate::window_events::return_unfit(sp, event, count, now) else { return };
        self.route_joiner_unfit(i, event, stack);
    }

    /// Return a grant to its surviving grave, otherwise to the ground.
    fn route_joiner_unfit(&mut self, i: usize, event: u32, stack: crate::item::ItemStack) {
        let cell = self.server.players[i].window_events.grave_grants.iter().find(|(n, _)| *n == event).map(|(_,cell)| *cell);
        let origin = crate::window_events::reward_origin(&self.server.players[i], event);
        self.route_joiner_unfit_at(i, stack, cell, origin);
    }

    fn route_joiner_unfit_at(&mut self, i: usize, mut stack: crate::item::ItemStack, cell: Option<(i32,i32,i32)>, origin: Option<crate::window_events::RewardOrigin>) {
        let sp = &self.server.players[i];
        // A refused private creative Plan never becomes a transferable floor item.
        if matches!(stack.item, crate::item::Item::Plan(_)) { return; }
        // C3b-fix-b (B-M2) — thrown from the joiner (it can't take it back
        // for the Q-drop delay), and only what came back.
        let feet = sp.player.pos;
        if let Some(origin) = origin {
            crate::window_events::spawn_unfit(&mut self.server.ecs, origin.position, stack, i);
            return;
        }
        if let Some(cell) = cell
            && let Some(mut grave) = self.server.world.grave_at(cell).cloned() {
            for stored in grave.slots.iter_mut().flatten() {
                if stored.item.can_stack_with(&stack.item) {
                    let n = stored.item.max_stack().saturating_sub(stored.count).min(stack.count);
                    stored.count += n;
                    stack.count -= n;
                }
            }
            if stack.count > 0 && let Some(slot) = grave.slots.iter_mut().find(|s| s.is_none()) {
                *slot = Some(stack.clone());
                stack.count = 0;
            }
            self.server.world.insert_grave(cell, grave);
            if stack.count == 0 { return; }
        }
        crate::window_events::spawn_unfit(&mut self.server.ecs, feet, stack, i);
    }

    /// C1 — joiner `i`'s accepted request (an interaction, C2a an eat) used
    /// `n` of `held`, claimed from hotbar slot `slot`: take them from the
    /// server's copy of its window by the client's own owed search
    /// (C3a-2a, `joiner_actions::take_owed_window`: the 36 slots, then the
    /// crafting grid, then the cursor). What it can't pay is a possession
    /// mismatch — counted and logged (rate-limited), never refused. `how`
    /// ends the log line's "used … ".
    ///
    /// C3a-fix-1 — as a window event (`window_events::WindowEvent::Take`),
    /// applied once the client says it paid its own: returns the event's
    /// number for the outcome to carry (0 for a seat that isn't a joiner).
    /// The shortfall is logged when it is applied.
    fn shadow_take_owed(
        &mut self,
        i: usize,
        slot: usize,
        hand: crate::hands::Hand,
        held: &crate::item::Item,
        n: u8,
        how: &'static str,
    ) -> u32 {
        let now = self.server.tick_counter;
        let Some(sp) = self.server.players.get_mut(i) else { return 0 };
        let event = crate::window_events::WindowEvent::Take { slot, hand, item: held.clone(), n, how };
        crate::window_events::queue(sp, event, now)
    }

    /// C3a-2a — slot `i`'s window op: applied to the server's copy of its
    /// window by the client's own rule (`window_ops::serve_op`, in the world,
    /// dead or alive), then the digests compared and tallied
    /// (`window_ops::note_served`; a creative joiner is mirrored, not
    /// tallied). Never refused, never answered.
    ///
    /// C3a-fix-1 — the server's own window events the client had applied
    /// before this op go first (`window_events::apply_through`); a gap in
    /// `op_seq` is tallied (B-L6).
    ///
    /// C3b-1 — except for containers, which are shared:
    /// - `OpenContainer` is answered with `ContainerOpened`: the real
    ///   container, or a refusal ([`Self::open_joiner_container`]).
    /// - A container op acts on the real container, re-run over the client's
    ///   claimed slots (`window_ops::serve_op`). One refused before the rule
    ///   (none open, gone, out of reach, another view, a claim above its
    ///   stack, a believed deposit past the bound) is tallied
    ///   `container_refused`; one that earns a correction (C3b-fix-a: a
    ///   refused one's revert too) is answered with a `WindowSlotSet {
    ///   Correction }` (a creative joiner too: the container is everyone's),
    ///   sent now, ahead of this tick's grants. It is a numbered window event
    ///   (`window_events::WindowEvent::Correction`): the client resolves its
    ///   item delta in its order, and the server's copy applies its own
    ///   delta (none for a refusal) when the client reports it applied it;
    ///   its container slots are already the real ones. Container
    ///   convergence is tallied apart from lockstep (C-L4):
    ///   `container_corrected`, `container_believed`, `container_refused`
    ///   (C3b-fix-e: and `durability_swap`).
    fn handle_window_op(&mut self, i: usize, pkt: &protocol::WindowOpPacket) {
        let creative = self.server.play_mode.is_creative();
        let now = self.server.tick_counter;
        let server = &mut self.server;
        let Some(sp) = server.players.get_mut(i) else { return };
        if !sp.server_simulated {
            return;
        }
        crate::window_events::apply_through(sp, pkt.events_applied, now);
        sp.window_events.note_op_seq(pkt.op_seq);
        // Carrier narrow fix (note 20b) — while the death sync waits, every
        // holding op is still discarded, but the two configuration ops (a lock
        // toggle, the refill setting) are served: a Mirror copy keeps its own
        // locks and refill across the `Replace` on both sides, so a dropped
        // one left the digests apart and every later pack or quest press
        // answered `Updated`.
        let config_op = matches!(pkt.op, protocol::WireWindowOp::Click(crate::window::WindowClick::ToggleLock { .. }) | protocol::WireWindowOp::SetAutoRefill { .. });
        if sp.window_events.death_replace.is_some() && !config_op {
            sp.possession.window_refused = sp.possession.window_refused.saturating_add(1);
            return;
        }
        // Tier 3 S8g-2 (plan §4.1) — a window op is a commit of the off-hand.
        let watch = sp.hook_watch();
        let served = crate::window_ops::serve_op(sp, &mut server.world, &server.registry, creative, pkt, now, &mut server.tables_gone);
        sp.hands_committed(watch);
        let Some(served) = served else {
            return;
        };
        crate::window_ops::note_served(sp, pkt, &served, creative);
        if served.container_refused {
            sp.possession.container_refused = sp.possession.container_refused.saturating_add(1);
        }
        if served.swapped > 0 {
            // C3b-fix-e (C-M1) — a drifted tool or armour piece deposited as
            // a swap: honest until C3c mirrors the wearing uses, so a debug
            // line, tallied apart from `container_believed` (C3d gate 2).
            sp.possession.durability_swap = sp.possession.durability_swap.saturating_add(served.swapped);
            log::debug!(
                "possession check (log-only): {} put {} tool(s) or armour piece(s) in a shared container at a \
                 durability the server's copy didn't hold — swapped for the copy's own",
                sp.display_name,
                served.swapped,
            );
        }
        if served.believed > 0 {
            sp.possession.container_believed = sp.possession.container_believed.saturating_add(served.believed);
            let due = sp.possession.note_mismatch(now);
            log::log!(
                crate::joiner_inventory::mismatch_log_level(due),
                "possession check (log-only): {} put {} item(s) in a shared container that the server's copy of \
                 their inventory didn't hold — believed{}",
                sp.display_name,
                served.believed,
                held_back_note(due),
            );
        }
        if served.over_bound > 0 {
            let due = sp.possession.note_mismatch(now);
            log::log!(
                crate::joiner_inventory::mismatch_log_level(due),
                "possession check: {} tried to put {} item(s) in a shared container that the server's copy of \
                 their inventory didn't hold, past the believed bound — refused{}",
                sp.display_name,
                served.over_bound,
                held_back_note(due),
            );
        }
        if let Some(correction) = served.correction {
            sp.possession.container_corrected = sp.possession.container_corrected.saturating_add(1);
            let revert = correction.own.is_none();
            let set = correction.packet(pkt.op_seq, 0);
            let window_event =
                crate::window_events::queue(sp, crate::window_events::WindowEvent::Correction(Box::new(correction)), now);
            if revert {
                sp.container_sent.revert_event = window_event;
            }
            let pkt = protocol::WindowSlotSetPacket { window_event, ..set };
            self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::WindowSlotSet, &pkt));
        }
        if let protocol::WireWindowOp::OpenContainer { cell } = pkt.op {
            self.open_joiner_container(i, cell);
        }
    }

    /// Whether joiner `i` may open the container at `cell` (shared by the
    /// Mirror open and the Strict typed open): in the world and alive, a
    /// container block, within the server body's reach with its slack, and
    /// a cell the play mode and plot rules let it touch.
    pub(super) fn container_open_verdict(&self, i: usize, cell: [i32; 3]) -> Result<crate::container_window::ContainerKind, protocol::OpenRefusal> {
        use crate::container_window::{self as cw, ContainerKind};
        let Some(sp) = self.server.players.get(i) else { return Err(protocol::OpenRefusal::NotInWorld) };
        let block_at = self.server.world.get_block(cell[0], cell[1], cell[2]);
        if !sp.server_simulated || !sp.is_present_and_alive() {
            Err(protocol::OpenRefusal::NotInWorld)
        } else if let Some(kind) = ContainerKind::of_block(block_at) {
            if !cw::container_in_server_reach(sp.player.eye_pos(), cell) {
                Err(protocol::OpenRefusal::OutOfReach)
            } else if self.remote_may_touch(sp, cell[0], cell[2]).is_err() {
                Err(protocol::OpenRefusal::Protected)
            } else {
                Ok(kind)
            }
        } else {
            Err(protocol::OpenRefusal::NotAContainer)
        }
    }

    /// C3b-1 — joiner `i` asks to open the container at `cell`. It opens
    /// when the joiner is in the world and alive, the cell holds a chest of
    /// any tier, a dispenser or dropper, or a furnace lit or not
    /// (`container_window::ContainerKind::of_block`), within the block reach
    /// of the server body, with the server's slack
    /// (`container_window::container_in_server_reach`), and the
    /// play mode and plot rules let it touch the cell
    /// ([`Self::remote_may_touch`]). The block entity is created if missing,
    /// as a client's open always has. The joiner is answered with
    /// `ContainerOpened`: the container's slots (a Plan as the placeholder
    /// kind) and a furnace's progress, recorded as sent; or why not
    /// (`OpenRefusal`), and nothing opens.
    fn open_joiner_container(&mut self, i: usize, cell: [i32; 3]) {
        use crate::container_window::{self as cw, ContainerKind};
        let Some(sp) = self.server.players.get(i) else { return };
        let block_at = self.server.world.get_block(cell[0], cell[1], cell[2]);
        let verdict = self.container_open_verdict(i, cell);
        let pkt = match verdict {
            Ok(kind) => {
                cw::ensure_container(&mut self.server.world, cell, kind);
                let Some(view) = cw::container_at(&self.server.world, cell, kind) else { return };
                let (slots, furnace, contents) = (view.wire_slots(), view.furnace_view(), cw::ContainerData::of(view));
                let now = self.server.tick_counter;
                let sp = &mut self.server.players[i];
                sp.open_container = Some(cell);
                sp.container_sent.open_kind = Some(kind);
                // C3b-fix-a (C-M1) — the opened view is a numbered window
                // event: the model of the client's mirror takes it when the
                // client reports it applied it.
                let opened = crate::window_ops::ViewEvent::Opened(crate::window_ops::MirrorView { cell, kind, contents });
                let window_event =
                    crate::window_events::queue(sp, crate::window_events::WindowEvent::ContainerView(opened), now);
                #[cfg(not(target_arch = "wasm32"))]
                let plan_stops = self.offer_stops(i, cell);
                #[cfg(target_arch = "wasm32")]
                let plan_stops = [None; 2];
                protocol::ContainerOpenedPacket { cell, kind, slots, furnace, refused: None, window_event, plan_stops }
            }
            Err(why) => {
                log::debug!("{}'s container at {cell:?} didn't open: {why:?}", sp.display_name);
                protocol::ContainerOpenedPacket {
                    cell,
                    kind: ContainerKind::of_block(block_at).unwrap_or(ContainerKind::Dispenser),
                    slots: Vec::new(),
                    furnace: None,
                    refused: Some(why),
                    window_event: 0,
                    plan_stops: [None; 2],
                }
            }
        };
        self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::ContainerOpened, &pkt));
    }

    /// C3b-1 — once a tick, after the world's machines ran: every joiner
    /// with a container open is sent what changed in it since it was last
    /// sent (`window_ops::container_push`): another player's clicks, a
    /// hopper, the furnace's cooking and progress, a host's own clicks on
    /// its lent world. The joiner's own ops never come back this way.
    fn push_open_containers(&mut self) {
        let now = self.server.tick_counter;
        for i in 0..self.server.players.len() {
            let server = &mut self.server;
            let sp = &mut server.players[i];
            if !sp.server_simulated {
                continue;
            }
            if sp.inventory_mode == crate::action_identity::InventoryMode::Strict {
                // C3d — a Strict joiner's push reserves its numbered view
                // (count and owned bytes) before it is sent.
                self.push_strict_container(i);
                continue;
            }
            let Some(pkt) = crate::window_ops::container_push(sp, &server.world, now) else { continue };
            self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::WindowSlotSet, &pkt));
            self.flush_retired_overflow(i);
        }
    }

    /// C3a-fix-1 — before a packet from joiner `i` that the server judges
    /// against its window is processed, the window events its client says
    /// it had applied (`events_applied`) are applied to the server's copy.
    fn apply_window_events(&mut self, i: usize, events_applied: u32) {
        let now = self.server.tick_counter;
        if let Some(sp) = self.server.players.get_mut(i)
            && sp.server_simulated
        {
            crate::window_events::apply_through(sp, events_applied, now);
        }
    }

    /// C1 — joiner `i` used `n` of `held` `how`, and the shadow paid `taken`:
    /// a shortfall is a possession mismatch, counted and logged
    /// (rate-limited), never refused.
    fn note_shortfall(&mut self, i: usize, held: &crate::item::Item, n: u8, taken: u8, how: &str) {
        if taken >= n {
            return;
        }
        let tick = self.server.tick_counter;
        let Some(sp) = self.server.players.get_mut(i) else { return };
        let due = sp.possession.note_mismatch(tick);
        log::log!(
            crate::joiner_inventory::mismatch_log_level(due),
            "possession check (log-only): {} used {n} × {held:?} {how}; the server's copy \
             of their inventory held {taken}{} — accepted",
            sp.display_name,
            held_back_note(due),
        );
    }

    /// C2b — joiner `i` Q-dropped one of `held` from hotbar slot `slot`: the
    /// CLAIMED item (full fidelity — the client's wear is nearer the truth
    /// than the shadow's) is thrown from the server body as a real ground
    /// item everyone sees and can pick up (`entity::q_drop_launch` +
    /// `spawn_thrown_item`, the client's own drop; the dropper waits out
    /// `ITEM_DROP_PICKUP_DELAY_TICKS`), and taken from the shadow by the
    /// owed rule. A shortfall spawns only within the believed-units bound
    /// and is tallied. Never answered. The drop already spent a token of the
    /// joiner's drop bucket (it waited in the inbound queue for one).
    ///
    /// A shortfall uses the effective-window believed bound; past the bound
    /// nothing spawns. C3d removes this bounded belief.
    fn spawn_joiner_drop(&mut self, i: usize, slot: usize, held: Option<crate::item::Item>) {
        let tick = self.server.tick_counter;
        let Some(sp) = self.server.players.get_mut(i) else { return };
        sp.drop_bucket.take(tick);
        let Some(item) = held.as_ref() else { return };
        if matches!(item, crate::item::Item::Plan(_)) { return; }
        // BRIDGE: raw inventory mirroring plus bounded belief — replace when
        // C3d makes every Q-drop pay from the effective window.
        // Drop mirrors an already-predicted inventory take without a numbered
        // carrier. A cursor, grid or unacknowledged grant cannot pay that raw
        // take: charge its shortfall too, once, before mutating or spawning.
        let mut preview = sp.inventory.clone();
        let raw_short = 1u32.saturating_sub(u32::from(crate::joiner_actions::take_owed(&mut preview, slot, item, 1)));
        let short = crate::window_ops::pay_short(sp, item, 1).max(raw_short);
        // Tier 3 S8g-2 (B3) — a hook the copy lacks is never believed into the world.
        if short > 0 && (crate::window_ops::never_believed(item) || !sp.container_sent.believed.try_take(short, tick)) {
            sp.possession.drop_refused = sp.possession.drop_refused.saturating_add(1);
            return;
        }
        sp.possession.drop_believed = sp.possession.drop_believed.saturating_add(short);
        // Tier 3 S8g-2 (fix round, B2) — a Q-drop is a commit of the raw window: it can change
        // which hook a waiting payment takes, and so the effective off-hand.
        let watch = sp.hook_watch();
        let served = crate::item_actions::serve_drop(sp, slot, held);
        sp.hands_committed(watch);
        let Some(drop) = served else { return };
        sp.possession.drops = sp.possession.drops.saturating_add(1);
        let (pos, velocity) = crate::entity::q_drop_launch(drop.eye, drop.forward);
        crate::entity::spawn_thrown_item(&mut self.server.ecs, pos, velocity, drop.stack.clone(), i as u8);
        if !drop.paid {
            self.note_shortfall(i, &drop.stack.item, 1, 0, "in a Q-drop");
        }
    }

    /// C3d run 23 (run-22 review LOW-1) — does slot `i` have a typed action
    /// waiting in its server action queue (deferred past a per-tick budget)?
    fn typed_action_waits(&self, i: usize) -> bool {
        self.server.players.get(i).is_some_and(|sp| sp.action_queue.as_ref().is_some_and(|q| !q.is_empty()))
    }

    fn run_joiner_interaction(
        &mut self,
        i: usize,
        req: &protocol::EntityInteractPacket,
    ) -> Option<crate::mob_interact::Interaction> {
        // BRIDGE: possession check — replace when phase C makes joiner
        // inventories server-authoritative (C3d: a Strict seat runs
        // `run_joiner_interaction_with` on its server copy's item,
        // `strict_interact.rs`). The food, bucket, shears or Lead in hand
        // is the client's word; the client gives up what an accepted
        // outcome says it used.
        let held = held_item_from_wire(req.held_kind, req.held_id, &req.held_full, &self.server.registry);
        self.run_joiner_interaction_with(i, req, held)
    }

    /// [`Self::run_joiner_interaction`] with the item in hand named by the
    /// caller: Mirror's is the claim; a Strict seat's (C3d run 23) the
    /// server copy's item in the named hotbar slot. Mirror's rules either
    /// way (target, `NotOnThisServer`, cooldown, then the shared run).
    pub(super) fn run_joiner_interaction_with(
        &mut self,
        i: usize,
        req: &protocol::EntityInteractPacket,
        held: Option<crate::item::Item>,
    ) -> Option<crate::mob_interact::Interaction> {
        // Review D2b B3 — a Lead on a fence post names a block, not a mob.
        if let protocol::InteractKind::LeadToPost { post } = req.kind {
            return self.run_joiner_lead_to_post(i, post, held);
        }
        // MP-D2c-1 — a mount may be a cart, which is no mob.
        if req.kind == protocol::InteractKind::Mount {
            return self.run_joiner_mount(i, req, held);
        }
        let (target, kind) = self.joiner_click_target(i, req)?;
        // Review D2b MEDIUM-2 — what this world doesn't simulate (breeding,
        // Leads, pets following) is refused, not taken for nothing.
        if !self.server.animal_life_simulated && crate::mob_interact::needs_animal_life(req.kind) {
            return Some(crate::mob_interact::Interaction::refused(
                crate::mob_interact::InteractNote::NotOnThisServer,
            ));
        }
        let tick = self.server.tick_counter;
        let sp = &mut self.server.players[i];
        if sp.interact_cooldown > 0 {
            return None;
        }
        sp.interact_cooldown = INTERACT_COOLDOWN_TICKS;
        let key = sp.pet_owner_key();
        let actor = crate::mob_interact::Actor {
            owner_key: key.as_deref(),
            tether: crate::tether::TetherTarget::Player(i),
            who: crate::combat::Attacker::Remote { slot: i, generation: sp.attach_gen },
        };
        crate::mob_interact::run(
            &mut self.server.ecs,
            target,
            kind,
            req.kind,
            held.as_ref(),
            req.sneak,
            &actor,
            tick,
        )
    }

    /// MP-D2c-1 — joiner `i` asks to ride `req.entity`: a rideable mob
    /// (`joiner_target`: alive, in reach, ahead of the server's body) or a
    /// parked cart within block reach ([`Self::joiner_cart`]). Refused,
    /// nothing changed, when the joiner already rides, the interaction
    /// cooldown runs, or the mount is someone else's seat (`MountTaken`). A
    /// cart is dispatched as single-player's click dispatches it
    /// (`cart::dispatch_cart`: seeded from the look, the depot's freight
    /// aboard) — it takes nothing from the hand — and the joiner is seated
    /// only when its hand is empty. Riding needs no owner and no species AI:
    /// a guest rides, on a dedicated server too; a mount's
    /// A signed first mount keeps a wild steed by its verified persona;
    /// guests may ride without creating persistent keeping.
    fn run_joiner_mount(
        &mut self,
        i: usize,
        req: &protocol::EntityInteractPacket,
        held: Option<crate::item::Item>,
    ) -> Option<crate::mob_interact::Interaction> {
        let sp = self.server.players.get(i)?;
        if !sp.server_simulated || !sp.is_present_and_alive() || sp.riding.is_some() {
            return None;
        }
        let (mount, cart) = match self.joiner_target(i, req.entity) {
            Some((e, kind)) if crate::mob::is_rideable(kind) => (e, None),
            Some(_) => return None,
            None => {
                let (e, cell) = self.joiner_cart(i, req.entity)?;
                (e, Some(cell))
            }
        };
        match crate::riding::may_mount(&self.server.ecs, mount) {
            Ok(()) => {}
            Err(crate::riding::MountRefusal::Taken) => {
                return Some(crate::mob_interact::Interaction::refused(
                    crate::mob_interact::InteractNote::MountTaken,
                ));
            }
            Err(crate::riding::MountRefusal::NotRideable) => return None,
        }
        let sp = &mut self.server.players[i];
        if sp.interact_cooldown > 0 {
            return None;
        }
        sp.interact_cooldown = INTERACT_COOLDOWN_TICKS;
        if let Some(cell) = cart {
            let look = crate::camera::forward_from(sp.yaw, sp.pitch);
            crate::cart::dispatch_cart(&mut self.server.ecs, &mut self.server.world, cell, look)?;
            // BRIDGE: possession check — on Mirror the empty hand is the
            // client's word, as every held claim is (a hand it says holds
            // something only dispatches the freight); a Strict seat's is its
            // server copy's.
            if held.is_some() {
                return Some(crate::mob_interact::Interaction::accepted());
            }
        }
        let keeper = self.server.players[i].pet_owner_key().map(crate::horse_ai::SteedKeeper::Npub);
        self.server.seat(i, mount);
        crate::horse_ai::keep_first_mount(&mut self.server.ecs, mount, keeper);
        Some(crate::mob_interact::Interaction::accepted())
    }

    /// MP-D2c-1 — the server cart `id` (its `ProtocolId`) as joiner `i` may
    /// ride it: parked, on a track cell within block reach of the eye of the
    /// body the server holds for `i` (single-player's click is on the track
    /// block). Returns the cart and its cell.
    fn joiner_cart(&self, i: usize, id: u32) -> Option<(hecs::Entity, crate::rail::Cell)> {
        let sp = self.server.players.get(i)?;
        let ecs = &self.server.ecs;
        let (e, cart) = ecs
            .query::<(&crate::entity::ProtocolId, &crate::cart::CartData)>()
            .iter()
            .find(|(_, (p, _))| p.0 == id)
            .map(|(e, (_, c))| (e, c.clone()))?;
        if cart.speed > 0.0 {
            return None;
        }
        let (x, y, z) = cart.cell;
        let centre = glam::Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
        block_change_within_reach((centre - sp.player.eye_pos()).length_squared(), 0, 0, true)
            .then_some((e, cart.cell))
    }

    /// Review D2b B3 — joiner `i` puts a Lead on the fence post at `post`:
    /// `mob_interact::lead_to_post`, the single-player rule, with the
    /// joiner's own leashed mobs (`TetherTarget::Player(i)`). The post must
    /// be within block reach of the server body's eye (the reach a joiner's
    /// block edit gets) and the server must run the Leads (MEDIUM-2); the
    /// interaction cooldown applies.
    fn run_joiner_lead_to_post(
        &mut self,
        i: usize,
        post: [i32; 3],
        held: Option<crate::item::Item>,
    ) -> Option<crate::mob_interact::Interaction> {
        let sp = self.server.players.get(i)?;
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return None;
        }
        let centre = glam::Vec3::new(post[0] as f32 + 0.5, post[1] as f32 + 0.5, post[2] as f32 + 0.5);
        // A joiner's block-edit reach: the held item is its word, so no
        // reach bonus.
        if !block_change_within_reach((centre - sp.player.eye_pos()).length_squared(), 0, 0, true) {
            return None;
        }
        if !self.server.animal_life_simulated {
            return Some(crate::mob_interact::Interaction::refused(
                crate::mob_interact::InteractNote::NotOnThisServer,
            ));
        }
        let sp = &mut self.server.players[i];
        if sp.interact_cooldown > 0 {
            return None;
        }
        sp.interact_cooldown = INTERACT_COOLDOWN_TICKS;
        // BRIDGE (Mirror): the selected hand is the client's word (see
        // `run_joiner_interaction`).
        let actor = crate::mob_interact::Actor {
            owner_key: None,
            tether: crate::tether::TetherTarget::Player(i),
            who: crate::combat::Attacker::Remote { slot: i, generation: sp.attach_gen },
        };
        crate::mob_interact::lead_to_post(&mut self.server.ecs, &self.server.world, post, held.as_ref(), &actor)
    }

    #[allow(clippy::too_many_arguments)]
    fn send_outcome(
        &self,
        i: usize,
        seq: u32,
        entity: u32,
        kind: Option<protocol::InteractKind>,
        accepted: bool,
        consume_held: u8,
        note: u8,
        window_event: u32,
    ) {
        let pkt = protocol::serialize_packet(
            protocol::PacketType::InteractOutcome,
            &protocol::InteractOutcomePacket { seq, entity, kind, accepted, consume_held, note, window_event },
        );
        self.send_to_joined_slot(i, &pkt);
    }

    /// MP-A3 — slot `i`'s `Respawn` request. Honoured only for a joined,
    /// server-simulated player whose server copy has been dead long enough
    /// (`GameServer::respawn_player`); anything else is ignored (a living
    /// player's Respawn would be a free teleport). Answers `Respawned` to that
    /// player alone.
    ///
    /// Final review fix 1 — also ignored until the column of their spawn point
    /// is loaded: the respawn stands the body on that column's ground
    /// (`spawn_safety::safe_respawn_point`), which reads only air from an unloaded
    /// one (a lent world after a long trip: the host's streamer has dropped
    /// it), and the body would be put in the air above ground that arrives a
    /// frame later. The host's streamer anchors the spawn column of every dead
    /// joiner (`lent_respawn_columns`), and the joiner's client re-sends
    /// `Respawn` every ~20 ticks until `Respawned` arrives, so the wait is a
    /// few frames. Where the server owns its world it loads the column itself
    /// once the respawn is due (C2a: a joiner's bed spawn can be far from the
    /// join spawn's 3x3 and the dedicated streamer's anchors).
    fn handle_respawn(&mut self, i: usize) {
        if !self.handshake_done[i] || self.disconnected[i] {
            return;
        }
        let Some(sp) = self.server.players.get(i).filter(|sp| sp.server_simulated) else {
            return;
        };
        if !sp.combat.dead || sp.dead_ticks < crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN { return; }
        // Reserve the next physical generation before body or terrain
        // mutation. A reused life could accept stale personal/pack data.
        let Some(next_respawns) = sp.respawns.checked_add(1) else {
            if let Some(left) = self.release_slot(i, Some("This player's life counter is exhausted. Rejoin to continue.")) { self.send_to_joined_except(i, &left); }
            return;
        };
        if let Some(at) = self.server.respawn_player(i, !self.lends_host_world()) {
            // FU4a (FU3 verify L1) — a new life: edits still waiting from the
            // last one are sent back, not applied (`process_edit_group`).
            self.server.players[i].respawns = next_respawns;
            let pkt = protocol::serialize_packet(
                protocol::PacketType::PlayerEvent,
                &protocol::PlayerEventPacket {
                    player_index: i as u32,
                    event: protocol::PlayerEventType::Respawned { x: at.x, y: at.y, z: at.z, respawns: self.server.players[i].respawns },
                    window_event: 0,
                },
            );
            self.send_to_joined_slot(i, &pkt);
            #[cfg(not(target_arch = "wasm32"))]
            if self.server.players[i].personal.is_some() {
                let event = self.server.players[i].window_events.last_number();
                if let Err(error) = self.start_personal(i, event, true) { log::warn!("Respawn personal delivery refused: {error}"); }
            }

        }
    }

    /// Free every remote slot whose connection has gone (peer closed, network
    /// error, idle timeout) or that has sat past `PRE_AUTH_TIMEOUT_TICKS`
    /// without completing its join. Runs every tick after inbound packets, so a
    /// transport's last packets (a `Disconnect`) are read first.
    ///
    /// FU3 (FU1 verify N6) — only a slot whose transport was ALREADY closed
    /// before this tick's fill (`closed_before_fill`, from
    /// [`Self::process_inbound_packets`]) and whose queue is empty now is
    /// freed: a connection's bridge hands over every frame before it marks
    /// the connection closed, so that fill took everything it sent. A slot
    /// that closed after the fill (its last frame may have landed after it
    /// too) waits a tick, and one with packets still waiting past the
    /// per-tick budget (FU1) waits until they have been read.
    fn reap_slots(&mut self, closed_before_fill: &[bool]) {
        for i in self.num_local_players..self.transports.len() {
            if self.disconnected[i] {
                continue;
            }
            if closed_before_fill.get(i).copied().unwrap_or(false) && self.inbound[i].is_empty() {
                log::info!("Player {i}: connection closed");
                if let Some(left) = self.release_slot(i, None) {
                    self.send_to_joined_except(i, &left);
                }
            } else if !self.handshake_done[i]
                && self.server_tick.saturating_sub(self.attached_tick[i]) >= PRE_AUTH_TIMEOUT_TICKS
            {
                log::info!("Slot {i}: no completed join in time — freeing it");
                // Waiting for a signed join request (the challenge went out and no request
                // came) is the player's signer not answering; say so.
                let reason = if self.awaiting_join_request.contains(&i) {
                    crate::remote_client::SIGNER_DID_NOT_APPROVE
                } else {
                    JOIN_TIMED_OUT
                };
                let _ = self.release_slot(i, Some(reason));
            }
        }
    }

    /// Remote slots whose join has completed and that are still connected.
    #[cfg(not(target_arch = "wasm32"))]
    fn joined_remote_count(&self) -> usize {
        (self.num_local_players..self.transports.len())
            .filter(|&j| self.handshake_done[j] && !self.disconnected[j])
            .count()
    }

    /// Keep slice 2a: `server_tick` carries on from a clock this server just
    /// took (a save's, or its host client's at the first phase). It never runs
    /// backwards, and a slot attached before the jump keeps its join time. Audit
    /// of every use (Spec 04 §4.2i): stamps on the wire are `u64`, ages are
    /// `saturating_sub`, the rest are a modulo and a rate limiter's elapsed.
    fn continue_wire_tick(&mut self) {
        let Some(from) = self.server.wire_tick_seed.take() else { return };
        let jump = from.saturating_sub(self.server_tick);
        self.server_tick += jump;
        for attached in &mut self.attached_tick {
            *attached = attached.saturating_add(jump);
        }
    }

    /// Test-only: jump the server clock `ticks` forward, so the pre-auth
    /// timeout can be driven without simulating that many ticks.
    #[cfg(test)]
    pub(crate) fn advance_clock_for_test(&mut self, ticks: u64) {
        self.server_tick += ticks;
    }

    /// Test-only: forget that slot `slot` was sent a join challenge (as if the table had been
    /// full when it attached), so the pre-auth timeout cannot blame its signer.
    #[cfg(test)]
    pub(crate) fn forget_join_challenge_for_test(&mut self, slot: usize) {
        self.awaiting_join_request.remove(&slot);
    }

    /// Test-only: how many of slot `slot`'s packets wait in its inbound queue.
    #[cfg(test)]
    pub(crate) fn inbound_len_for_test(&self, slot: usize) -> usize {
        self.inbound.get(slot).map_or(0, transport::InboundQueue::len)
    }

    /// Test-only: how many of slot `slot`'s block edits wait past the budget.
    #[cfg(test)]
    pub(crate) fn edit_queue_len_for_test(&self, slot: usize) -> usize {
        self.edit_queues.get(slot).map_or(0, crate::edit_queue::EditQueue::len)
    }

    /// Test-only: whether slot `slot` is currently free.
    #[cfg(test)]
    pub(crate) fn slot_is_free(&self, slot: usize) -> bool {
        self.disconnected.get(slot).copied().unwrap_or(true)
    }

    /// Run one authoritative server tick at 20 TPS. Callers drive this
    /// from the main loop's tick accumulator.
    ///
    /// Order of operations (preserves the previous threaded behaviour):
    /// 1. Drain newly-connected remote transports onto the server
    /// 2. Process inbound packets from every connected transport
    /// 3. Tick the simulation
    /// 4. Broadcast a StateUpdate to every completed-handshake client
    /// 5. Heartbeat LAN discovery (native + remote players enabled only)
    ///
    /// A lending server (D1) is ticked ONLY inside the lend window —
    /// `sim_lend::LentSim::lend(hs, parts, clock).tick()` — so every step
    /// above reads and writes the host client's own world.
    pub fn tick(&mut self) {
        // A frozen handover source runs no tick: no admission, no inbound
        // gameplay, no simulation, no broadcast, no discovery heartbeat. Only
        // `handover_take_frames` reads the selected joiner's control frames.
        // A link whose session is gone is released first.
        #[cfg(not(target_arch = "wasm32"))]
        self.handover_reap();
        #[cfg(not(target_arch = "wasm32"))]
        if self.handover_frozen() {
            return;
        }
        self.continue_wire_tick();
        debug_assert_eq!(
            self.lends_host_world(),
            self.server.lent,
            "a lending HostedServer ticks only inside a LentSim window (and an owning one never does)"
        );
        #[cfg(not(target_arch = "wasm32"))]
        { let kicks = std::mem::take(&mut self.deferred_kicks); self.kick_pubkeys(&kicks); }
        #[cfg(not(target_arch = "wasm32"))]
        if self.access_recheck_pending {
            self.enforce_access_policy();
        }
        #[cfg(not(target_arch = "wasm32"))]
        for j in std::mem::take(&mut self.deferred_overflow) {
            self.handover_overflow_kick(j);
        }
        self.accept_new_remote_connections();
        // `--keep-world` only (no holds otherwise): the Keep's gate answers.
        #[cfg(not(target_arch = "wasm32"))]
        if !self.keep_holds.is_empty() {
            self.take_keep_gate_answers();
        }
        // Tier 3 T §11.1 — the Places flag is current before any inbound edit is judged.
        self.server.sync_places_creative();
        let closed_before_fill = self.process_inbound_packets();
        self.reap_slots(&closed_before_fill);
        #[cfg(test)]
        crate::tick_laps::lap("inbound");
        self.server.tick();
        #[cfg(test)]
        crate::tick_laps::lap("simulation");
        // Death-drops phase 2b — deliver this tick's server-side pickup
        // grants to the players who earned them. Per-connection (never
        // broadcast: the stack belongs to one inventory); the item's
        // disappearance for everyone rides the entity-despawn diff below.
        // C3a-fix-1 — each a window event, like every other grant.
        let grants = std::mem::take(&mut self.server.pending_item_grants);
        for (idx, stack) in grants {
            self.grant_to_joiner(idx, [stack]);
        }
        // The shield wear this tick's blocks owe is queued first, so a death in
        // the same tick settles against the window that has it.
        self.queue_joiner_shield_wear();
        self.handle_joiner_deaths();
        #[cfg(not(target_arch = "wasm32"))]
        self.flush_personal_updates();
        self.announce_joiner_hits_and_kills();
        // World chat §4.2 — inbound room lines, delivered under the same
        // hearing rule as an in-world speaker. No-op unless a room is attached.
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_room();
        // C3a-fix-1 — the safety valve: a window event the client has not
        // reported within `EVENT_ACK_TIMEOUT_TICKS` is applied anyway.
        let now = self.server.tick_counter;
        for i in 0..self.server.players.len() {
            if self.server.players[i].server_simulated {
                crate::window_events::apply_overdue(&mut self.server.players[i], now);
                // C3d (run 4) — a Strict short Take from any application
                // point this tick is torn down here at the latest.
                if !self.strict_events_hold(i) { continue; }
                self.flush_retired_overflow(i);
            }
        }
        // C3b-1 — what others changed in the containers joiners have open.
        self.push_open_containers();
        self.push_open_packs();
        #[cfg(not(target_arch = "wasm32"))]
        self.push_open_quests();
        #[cfg(test)]
        crate::tick_laps::lap("joiner events");
        self.server_tick += 1;
        self.broadcast_state();
        // Tier 3 S6b-1 — joined seats' Plan reads: rechecks, preparation, heads and chunks under the host's
        // budgets and each seat's queue headroom (`plan_body.rs`). One emptiness check when idle.
        #[cfg(not(target_arch = "wasm32"))]
        self.tick_plan_bodies();
        // Tier 3 S6b-2 — joined seats' uploads: deadlines, offer lives and one admission a tick (packet 86).
        #[cfg(not(target_arch = "wasm32"))]
        self.tick_plan_uploads();
        // Operator Console snapshot (Spec B task 7 / B-7a): stream to the
        // verified-operator player ~every 2s. No-op unless an operator is in-game.
        #[cfg(not(target_arch = "wasm32"))]
        if self.server_tick.is_multiple_of(40) {
            self.broadcast_operator_snapshot();
        }
        self.heartbeat_discovery();
    }

    /// Pull any new transports the QUIC accept thread has pushed and
    /// attach them as server-simulated players. No-op on WASM.
    fn accept_new_remote_connections(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rx) = &self.remote_rx {
            // Drain the channel first — `attach_remote_transport` needs
            // `&mut self`, which the `rx` borrow would otherwise block.
            let mut incoming: Vec<Box<dyn ServerTransport>> = Vec::new();
            while let Ok(transport) = rx.try_recv() {
                incoming.push(transport);
            }
            for transport in incoming {
                self.attach_remote_transport(transport);
            }
        }
    }

    /// Where a joiner is placed, and so where it respawns
    /// (`ServerPlayer::spawn_pos`): the one place that decides, and the spawn
    /// `JoinAccept` names — so the server's body for the joiner and the
    /// joiner's own client start from one position (Spec 04 §5.3.1).
    ///
    /// A server with a host client (LAN / online host: `num_local_players > 0`)
    /// puts the joiner beside the host's own body, as it always has — with the
    /// columns round that spot loaded, since the host may have walked far from
    /// where hosting began and a body can't step in an unloaded column (an
    /// owning `--no-lend` server generates them; a lending host's streamer
    /// holds them already, as they are beside the host).
    /// Otherwise it is the world's spawn point (`GameServer::world_spawn`, the
    /// computed surface spawn) — never another joiner's position: slot 0 is a
    /// stranger on a dedicated server, and a respawn point taken from wherever
    /// they happened to stand (a trap) would be everyone's.
    fn join_spawn(&mut self) -> glam::Vec3 {
        let host = self.server.players.first().map(|host| host.player.pos);
        match host {
            Some(p) if self.num_local_players > 0 => {
                let spawn = glam::Vec3::new(p.x + 3.0, p.y, p.z);
                // A lent world's columns are the host client's streamer's to
                // load (it anchors on every joiner, D1): beside the host they
                // are loaded already, and generating here — outside the lend
                // window, into the server's empty between-window world, or
                // inside it, behind the streamer's back — would be a second
                // generator.
                if !self.lends_host_world() {
                    let (cx, cz) = crate::chunk_stream::column_of(spawn);
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            self.server.ensure_column_loaded(cx + dx, cz + dz);
                        }
                    }
                }
                spawn
            }
            _ => self.server.world_spawn(),
        }
    }

    /// Attach one remote transport as a new server-simulated player slot and
    /// issue its Phase 4 join challenge. Shared by the accept-thread drain
    /// above and the in-process test harness.
    #[cfg(not(target_arch = "wasm32"))]
    fn attach_remote_transport(&mut self, transport: Box<dyn ServerTransport>) {
        let mut remote = crate::server::ServerPlayer::new(self.join_spawn());
        // Remote players run server-simulated physics (Task 1d).
        remote.server_simulated = true;
        // Review D2b MEDIUM-1 — a fresh generation per connection, so nothing
        // credited to an earlier occupant of a reused slot reaches this one.
        self.server.next_attach_gen = self.server.next_attach_gen.wrapping_add(1).max(1);
        remote.attach_gen = self.server.next_attach_gen;
        // Not in the world until the join handshake completes: no survival
        // damage, no pickups, no mob targeting (`ServerPlayer::awaiting_join`).
        remote.awaiting_join = true;
        // Reuse the lowest freed remote slot before growing the vectors, so
        // they stay bounded by peak concurrency however many connections come
        // and go (audit 2026-09-27).
        let reuse = (self.num_local_players..self.transports.len())
            .find(|&j| self.disconnected[j] && !self.server.departures.holds_slot(j));
        // A held seat cannot force an index beyond the one-byte player
        // identifiers used by the simulation (including thrown items).
        if reuse.is_none() && self.transports.len() > usize::from(u8::MAX) && self.server.departures.holds_any_slot() {
            let reject = protocol::JoinRejectPacket {
                reason: "Player seats are waiting for a successful save. Ask the host to save and try again.".into(),
            };
            transport.send_to_client(&protocol::serialize_packet(protocol::PacketType::JoinReject, &reject));
            crate::admission::release_seat(&self.current_remote);
            return;
        }
        let slot = match reuse {
            Some(j) => {
                self.server.players[j] = remote;
                self.transports[j] = transport;
                self.handshake_done[j] = false;
                self.disconnected[j] = false;
                self.attached_tick[j] = self.server_tick;
                self.inbound[j].clear();
                self.edit_queues[j].clear();
                self.outboxes[j] = crate::state_outbox::ClientOutbox::new(true);
                self.entity_interest[j] = Default::default();
                self.chunk_pushes[j] = crate::chunk_push::ClientChunkPush::default();
                self.people_sent[j] = Default::default();
                self.place_sent[j] = Default::default();
                self.gate_sent[j] = Default::default();
                self.hearth_slots[j] = Default::default();
                self.work_slots[j] = Default::default();
                j
            }
            None => {
                self.server.players.push(remote);
                self.transports.push(transport);
                self.handshake_done.push(false);
                self.disconnected.push(false);
                self.attached_tick.push(self.server_tick);
                self.inbound.push(transport::InboundQueue::default());
                self.edit_queues.push(Default::default());
                self.outboxes.push(crate::state_outbox::ClientOutbox::new(true));
                self.entity_interest.push(Default::default());
                self.chunk_pushes.push(crate::chunk_push::ClientChunkPush::default());
                self.people_sent.push(Default::default());
                self.place_sent.push(Default::default());
                self.gate_sent.push(Default::default());
                self.hearth_slots.push(Default::default());
                self.work_slots.push(Default::default());
                self.transports.len() - 1
            }
        };
        // `--keep-world`: no hold outlives its connection.
        self.keep_holds.remove(&slot);
        self.awaiting_join_request.remove(&slot);

        // Phase 4: issue a fresh per-connection challenge and push it
        // immediately. No origin rides with it (v63): the client builds the
        // origin from its own transport's channel binding. An authenticated client waits for this,
        // signs the nonce into its kind-21236 auth event, and sends the
        // result in its JoinRequest. Bounded-table refusal (None) logs
        // and falls through — a client that then sends an auth_event
        // hits the "no live challenge" reject; a guest is accepted only
        // on an open (non-require_signin) server.
        let key = challenge_key_for_slot(slot);
        if let Some(nonce) = self.challenges.issue(key) {
            let pkt = protocol::ChallengePacket {
                nonce_hex: hex::encode(nonce),
            };
            let bytes = protocol::serialize_packet(protocol::PacketType::Challenge, &pkt);
            self.transports[slot].send_to_client(&bytes);
            self.awaiting_join_request.insert(slot);
        } else {
            log::warn!(
                "Challenge table full ({} entries) — refusing nonce for new slot {slot}",
                self.challenges.len()
            );
        }

        log::info!(
            "Remote player added (total players: {})",
            self.server.players.len()
        );
    }

    /// Test-only: attach an in-process channel transport as a remote player
    /// and return the client half, so integration tests can drive a real
    /// join handshake through `tick()` without sockets or accept threads.
    #[cfg(test)]
    pub(crate) fn attach_test_remote(&mut self) -> transport::ChannelClientTransport {
        let (server_side, client_side) = transport::channel_pair();
        // Mirror the accept thread, which reserves the seat before handing
        // the transport over.
        self.current_remote.fetch_add(1, Ordering::Relaxed);
        self.attach_remote_transport(Box::new(server_side));
        client_side
    }

    /// Test-only: replace the accept thread's hand-over channel, so a test
    /// can deliver a connection exactly as the accept thread does (it then
    /// waits for `accept_new_remote_connections` inside a tick).
    #[cfg(test)]
    pub(crate) fn test_accept_channel(&mut self) -> mpsc::Sender<Box<dyn ServerTransport>> {
        let (tx, rx) = mpsc::channel();
        self.remote_rx = Some(rx);
        tx
    }

    /// Test-only: attach `transport` as a remote, as the accept thread hands one over (fix round 2, R1-M4:
    /// a slow-draining link).
    #[cfg(test)]
    pub(crate) fn attach_test_remote_transport(&mut self, transport: Box<dyn ServerTransport>) {
        self.current_remote.fetch_add(1, Ordering::Relaxed);
        self.attach_remote_transport(transport);
    }

    /// Test-only: like [`Self::attach_test_remote`], but the server side of the
    /// transport reports `binding` as its channel binding (stands in for the
    /// QUIC TLS exporter).
    #[cfg(test)]
    pub(crate) fn attach_test_remote_with_binding(
        &mut self,
        binding: Option<[u8; 32]>,
    ) -> transport::ChannelClientTransport {
        let (server_side, client_side) = transport::channel_pair();
        self.current_remote.fetch_add(1, Ordering::Relaxed);
        self.attach_remote_transport(Box::new(transport::BoundServerTransport {
            inner: server_side,
            binding,
            websocket: false,
        }));
        client_side
    }

    /// Test-only (FU3, FU1 verify N6): attach a remote whose last frame lands
    /// just after a fill has emptied its channel, with the close right behind
    /// it (`transport::LateFrameServerTransport`). Put the frame in the
    /// returned slot to arm it.
    #[cfg(test)]
    pub(crate) fn attach_test_remote_late_frame(
        &mut self,
    ) -> (transport::ChannelClientTransport, std::sync::Arc<std::sync::Mutex<Option<transport::Packet>>>) {
        let (server_side, client_side) = transport::channel_pair();
        let late = std::sync::Arc::new(std::sync::Mutex::new(None));
        self.current_remote.fetch_add(1, Ordering::Relaxed);
        self.attach_remote_transport(Box::new(transport::LateFrameServerTransport::new(server_side, late.clone())));
        (client_side, late)
    }

    /// Test-only: attach a remote whose server side reports `is_websocket()`
    /// (no channel binding) — stands in for a WebSocket connection.
    #[cfg(test)]
    pub(crate) fn attach_test_remote_ws(&mut self) -> transport::ChannelClientTransport {
        let (server_side, client_side) = transport::channel_pair();
        self.current_remote.fetch_add(1, Ordering::Relaxed);
        self.attach_remote_transport(Box::new(transport::BoundServerTransport {
            inner: server_side,
            binding: None,
            websocket: true,
        }));
        client_side
    }

    /// Read and process every client's packets for this tick. Returns, per
    /// slot, whether its transport was already closed before this tick's
    /// fill (FU3, FU1 verify N6): `reap_slots` frees only such a slot, so a
    /// frame that lands between the fill and the close is still read next
    /// tick (the bridge sends every frame before it marks the connection
    /// closed, so a fill after the close has taken them all).
    fn process_inbound_packets(&mut self) -> Vec<bool> {
        // Queue of StateUpdate-shaped events to fan out after we've
        // finished reading. We can't send directly inside the read loop
        // because we mutate `self.transports`/`handshake_done`/etc. above.
        let mut broadcasts: VecDeque<(usize, Vec<u8>)> = VecDeque::new();
        // FU3 (N6) — read before any fill this tick.
        let closed_before_fill: Vec<bool> = self
            .transports
            .iter()
            .zip(&self.disconnected)
            .map(|(t, &gone)| !gone && t.is_closed())
            .collect();

        for i in 0..self.transports.len() {
            if self.disconnected[i] {
                continue;
            }
            // FU1 — everything the client sent goes to the back of its queue
            // first; the queue's hard bound is the one thing that ends a
            // connection for what it sends (no honest client gets there).
            let arrived = match self.inbound[i].fill_from(&*self.transports[i]) {
                Ok(arrived) => arrived,
                Err(over) => {
                    log::warn!(
                        "Player {i} has {} packets ({} bytes charged) waiting, past the inbound \
                         bound ({} bytes) — disconnecting it",
                        over.packets,
                        over.bytes,
                        transport::MAX_INBOUND_BYTES,
                    );
                    if let Some(left) = self.release_slot(i, Some(INBOUND_OVERFLOW_REASON)) {
                        broadcasts.push_back((i, left));
                    }
                    continue;
                }
            };
            // `--keep-world` — a join held for the Keep's gate: nothing it sent
            // after its JoinRequest is read until the gate answers (it waits in
            // the queue, bounded as ever). A joiner gone meanwhile is let go.
            #[cfg(not(target_arch = "wasm32"))]
            if self.keep_hold_waiting(i) {
                if closed_before_fill[i] || self.transports[i].is_closed() {
                    log::info!("Slot {i}: left while its join waited for the Keep's gate");
                    let _ = self.release_slot(i, None);
                }
                continue;
            }
            // FU3 — a client catching up on a stall gets a bigger read budget
            // this tick (chosen once, from what waits after the fill). FU4a
            // (M2) — not one whose edit queue is full: no honest client is.
            let read_budget = if self.inbound[i].len() > CATCH_UP_QUEUE_LEN && !self.edit_queues[i].is_full() {
                CATCH_UP_PACKETS_PER_TICK
            } else {
                MAX_PACKETS_PER_TICK
            };
            let mut packets_this_tick = 0usize;
            let mut controls_this_tick = 0usize;
            let mut interacts_this_tick = 0usize;
            let mut entity_requests_this_tick = 0usize;
            let mut item_actions_this_tick = 0usize;
            let mut window_ops_this_tick = 0usize;
            // Per client per TICK, not per packet (audit 2026-09-27: the
            // budget reset for every packet, so 10 packets × 4 edits got in).
            let mut budget = EditTickBudget::default();
            // FU3 — the edits that waited past last tick's budget go first.
            self.process_waiting_edits(i, &mut budget);
            self.flush_owed_protection_correction(i);
            self.process_typed_actions(i, &mut window_ops_this_tick, &mut item_actions_this_tick, &mut interacts_this_tick, &mut budget);
            if self.disconnected[i] { continue; }
            // C2b verify M4 — whether this client is replaying a backlog
            // (more than one ordinary tick's reading waiting after the fill):
            // each `ClientInput` it reads then credits the joiner's drop
            // bucket in client time. An honest client in step never has that
            // many waiting. (Not tied to the catch-up read budget: the tail of
            // a drain is below that budget's threshold and would otherwise
            // fall back to server-time pacing.)
            let catching_up = self.inbound[i].len() > MAX_PACKETS_PER_TICK;
            // D-M1 — a tick with anything waiting is not silence, whether or
            // not this tick's budget (or its own Drop at the head of the
            // queue) lets any of it be read.
            if !self.inbound[i].is_empty()
                && let Some(sp) = self.server.players.get_mut(i)
            {
                sp.drop_bucket.note_inbound(self.server.tick_counter);
                // C3b-fix-b (A-M1) — a tick that is not a catch-up forfeits
                // what is left of the credit.
                if !catching_up {
                    sp.drop_bucket.note_not_catching_up();
                }
            }
            // C2b verify M4 — a transport that is closed now (read after the
            // fill, which has taken every frame it handed over before it closed).
            let closed_now = closed_before_fill.get(i).copied().unwrap_or(false) || self.transports[i].is_closed();
            loop {
                // Drain retired genuine overflow before the next packet can
                // disconnect or evict this life, including early continues.
                self.flush_retired_overflow(i);
                // C2b verify M4 — a connection that has closed gets none of
                // its queued requests answered: they are discarded (at no
                // read budget) so the queue empties and `reap_slots` can free
                // the slot, rather than the leaver's backlog dribbling out
                // one drop per bucket token, or eight window ops a tick, for
                // hours. C3a-fix-2 B-L5: every request kind, not only Drops
                // (none is answered, and nothing of a leaving joiner's window
                // persists before the per-npub sidecar).
                if closed_now && self.inbound[i].front().is_some_and(|p| is_request(p))
                {
                    let _ = self.inbound[i].pop();
                    continue;
                }
                // FU1 — defer, don't drop: once the budget is spent, the rest
                // waits for the next tick, in arrival order. Control packets
                // (MP-A3: `Respawn`, `Disconnect`) cost no budget, so one at
                // the front is still read — but never ahead of what the client
                // sent before it (a Respawn read ahead of the health-0 inputs
                // queued before it would be undone by them). FU4a (L6) — only
                // the first FREE_CONTROL_PACKETS_PER_TICK of them a tick.
                if packets_this_tick >= read_budget
                    && !(controls_this_tick < FREE_CONTROL_PACKETS_PER_TICK
                        && self.inbound[i].front().is_some_and(|p| is_control_packet(p)))
                {
                    if !self.inbound[i].is_empty() {
                        log::debug!(
                            "Player {i}: {} packets wait for the next tick (budget {read_budget})",
                            self.inbound[i].len()
                        );
                    }
                    break;
                }
                // C2a — an item action past its budget waits too, and so does
                // everything behind it (one ordered stream). FU3 — so do an
                // entity request and a device interaction past theirs; C2b —
                // and a Q-drop the joiner's drop bucket can't pay for yet.
                // FU4a (L1) — and any request while this client's edits wait.
                let now = self.server.tick_counter;
                let drop_ready = self.server.players.get(i).is_none_or(|sp| sp.drop_bucket.ready(now));
                let edits_waiting = !self.edit_queues[i].is_empty();
                // Tier 3 S6b-2 (§3.3) — a tag-86 chunk past the host's chunks this tick waits in its queue.
                #[cfg(not(target_arch = "wasm32"))]
                let upload_chunks_full = self.plan_uploads.host_chunks_full(self.server_tick);
                #[cfg(target_arch = "wasm32")]
                let upload_chunks_full = false;
                if (upload_chunks_full && self.inbound[i].front().is_some_and(|p| plan_upload_chunk(p)))
                    || (item_actions_this_tick >= MAX_ITEM_ACTIONS_PER_TICK
                    && self.inbound[i].front().is_some_and(|p| is_item_action(p)))
                    || (window_ops_this_tick >= MAX_WINDOW_OPS_PER_TICK
                        && self.inbound[i].front().is_some_and(|p| is_window_op(p)))
                    || self.inbound[i].front().is_some_and(|p| {
                        waits_for_kind_budget(
                            p,
                            entity_requests_this_tick,
                            interacts_this_tick,
                            drop_ready,
                            edits_waiting,
                        )
                    })
                    // C3d run 20 (run-19 review MEDIUM-1) — a Mirror seat's
                    // typed action (its door toggle) waits behind this
                    // client's waiting edits, as a request does (FU4a): it
                    // was made after them (a door placed, then opened).
                    || (edits_waiting && self.mirror_slot(i) && self.inbound[i].front().is_some_and(|p| is_typed_action(p)))
                    // C3d run 23 (run-22 review LOW-1) — and everything a
                    // Mirror seat sent after a typed action still waiting in
                    // its action queue (a fifth toggle past the item budget)
                    // waits behind it: one ordered stream, so a later input
                    // (an edit that breaks the door) never overtakes the
                    // click. Next tick's `process_typed_actions` (the top of
                    // `tick`) serves it first.
                    || (self.mirror_slot(i) && self.typed_action_waits(i) && self.server.players[i].pack_flight.is_none()
                        && !self.inbound[i].front().is_some_and(|packet| is_control_packet(packet) || (self.pack_queue_waits(i) && is_pack_safe_packet(packet))))
                {
                    break;
                }
                let Some(packet) = self.inbound[i].pop() else {
                    break;
                };
                if is_control_packet(&packet) && controls_this_tick < FREE_CONTROL_PACKETS_PER_TICK {
                    controls_this_tick += 1;
                } else {
                    packets_this_tick += 1;
                }
                let Some((ptype, payload)) = protocol::deserialize_header(&packet) else {
                    continue;
                };
                if self.server.players.get(i).is_some_and(|sp| sp.pack_flight.is_some())
                    && matches!(ptype, protocol::PacketType::WindowOp | protocol::PacketType::EntityAttack | protocol::PacketType::EntityInteract | protocol::PacketType::ItemAction | protocol::PacketType::DeviceInteract)
                    && !(ptype == protocol::PacketType::ItemAction && is_grant_unfit(payload))
                {
                    // The supported client makes no prediction while held.
                    // A contrary legacy authorisation is a protocol failure,
                    // and cannot wait ahead of its own AppliedActionAck.
                    let _ = self.release_slot(i, Some("This game sent an inventory change while its pack action was still waiting."));
                    continue;
                }
                match ptype {
                    #[cfg(not(target_arch = "wasm32"))]
                    protocol::PacketType::Handover => self.route_handover_frame(i, payload, packet.capacity()),
                    protocol::PacketType::Action => {
                        if !self.handshake_done[i] || self.disconnected[i] { continue; }
                        self.receive_typed_action(i, payload);
                        self.process_typed_actions(i, &mut window_ops_this_tick, &mut item_actions_this_tick, &mut interacts_this_tick, &mut budget);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    protocol::PacketType::PersonalSync => { self.personal_applied(i, payload); }
                    protocol::PacketType::AppliedActionAck => {
                        if self.handshake_done[i] && !self.disconnected[i] { self.receive_applied_action_ack(i, payload); }
                    }
                    protocol::PacketType::JoinRequest => {
                        if self.handshake_done[i] {
                            // Re-sends after handshake are dropped silently.
                            continue;
                        }
                        // The request is here: from now a wait is not on the signer.
                        self.awaiting_join_request.remove(&i);
                        let Ok(req) = protocol::safe_deserialize::<protocol::JoinRequestPacket>(payload)
                        else {
                            // Another version's JoinRequest shape doesn't
                            // decode; its leading `protocol_version` still
                            // reads, so the joiner learns why (not silence).
                            if let Some(v) = protocol::peek_protocol_version(payload)
                                && v != protocol::PROTOCOL_VERSION
                            {
                                log::warn!(
                                    "Rejecting undecodable JoinRequest on slot {i}: protocol v{v} (server v{})",
                                    protocol::PROTOCOL_VERSION
                                );
                                let _ = self.release_slot(i, Some(&protocol::protocol_mismatch_reason(v)));
                                break;
                            }
                            continue;
                        };
                        if !protocol::player_name_is_valid(&req.player_name) {
                            log::warn!(
                                "Rejecting JoinRequest on slot {i}: invalid name ({} bytes)",
                                req.player_name.len()
                            );
                            let _ = self.release_slot(i, Some(&protocol::player_name_reject_reason()));
                            break;
                        }
                        if req.protocol_version != protocol::PROTOCOL_VERSION {
                            log::warn!(
                                "Rejecting '{}': protocol v{} (server v{})",
                                req.player_name, req.protocol_version, protocol::PROTOCOL_VERSION
                            );
                            let reason = protocol::protocol_mismatch_reason(req.protocol_version);
                            let _ = self.release_slot(i, Some(&reason));
                            break;
                        }

                        // The origin this join must have signed — and the
                        // one our identity proof is signed over — built from
                        // OUR side, never from anything a relay supplied:
                        // audit fix B (v63) for QUIC (this connection's TLS
                        // exporter); v66 for WebSocket (the host the joiner
                        // declares it dialled, re-normalised and checked
                        // against our public hosts — guests included, since
                        // the proof is signed over it).
                        #[cfg(not(target_arch = "wasm32"))]
                        let expected_origin = if self.transports[i].is_websocket() {
                            match crate::signet::ws_host::expected_ws_join_origin(
                                &req.ws_host,
                                &self.ws_public_hosts,
                            ) {
                                Ok(origin) => origin,
                                Err(refusal) => {
                                    // The joiner gets the generic reason; the
                                    // configured hosts stay in our own log.
                                    log::warn!(
                                        "Rejecting JoinRequest on slot {i}: {}",
                                        refusal.detail
                                    );
                                    let _ = self.release_slot(i, Some(&refusal.reason));
                                    break;
                                }
                            }
                        } else {
                            signet::join_origin(self.transports[i].channel_binding())
                        };

                        // Phase 4 — verified identity. Verify any present
                        // auth_event (tamper/invalid → reject); reject an absent
                        // one only on a sign-in-required server. The verified
                        // handle is disambiguated against present players and
                        // stored, with the pubkey, on the ServerPlayer (the npub
                        // economy specs are waiting on). `join_name` is what we
                        // broadcast in the Joined event. On WASM there are no
                        // remote joins, so we keep the asserted name.
                        // Tier 3 S12a (D6) — the working arch a seated Gate join arrives at (D7).
                        #[cfg(not(target_arch = "wasm32"))]
                        let mut gate_arch: Option<crate::gates::Cell> = None;
                        #[cfg(not(target_arch = "wasm32"))]
                        let (join_name, join_npub): (String, String) = {
                            let present: Vec<String> = self
                                .server
                                .players
                                .iter()
                                .enumerate()
                                .filter(|(idx, _)| *idx != i)
                                .map(|(_, p)| p.display_name.clone())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let present_refs: Vec<&str> = present.iter().map(String::as_str).collect();
                            // `--keep-world` — a join the Keep's gate has let in
                            // was verified when it first came (its challenge is
                            // spent): it goes on with that identity.
                            let admitted = self.take_keep_admission(i);
                            let gate_said_yes = admitted.is_some();
                            let verdict = match admitted {
                                Some(identity) => Ok(identity),
                                None => resolve_join_identity(
                                    i,
                                    &req,
                                    self.require_signin,
                                    &mut self.challenges,
                                    &expected_origin,
                                    &present_refs,
                                    &self.allow,
                                    &self.blocklist,
                                ),
                            };
                            // Tier 3 S10a (decision 16): a Fray host seats a
                            // verified join only through a door that admits it
                            // (after block and sign-in, which refused first).
                            let verdict = verdict.and_then(|id| match self.doors.as_ref() {
                                Some(doors) => doors
                                    .admits(self.transports[i].door(), id.pubkey.as_ref(), crate::keeps::unix_now())
                                    .map(|()| id)
                                    .map_err(str::to_string),
                                None => Ok(id),
                            });
                            match verdict {
                                Ok(id) => {
                                    // `--keep-world` — the Keep decides who
                                    // plays. The join verified; now its persona
                                    // goes to the Keep's gate, and the slot is
                                    // held (sent nothing: no JoinAccept, no world)
                                    // until the gate answers. Nothing about the
                                    // slot changes before then, so a refusal
                                    // leaves no trace (and evicts no twin). A
                                    // join with no verified persona is refused
                                    // before any question.
                                    if self.keep_world && !gate_said_yes {
                                        let Some(persona) = id.pubkey else {
                                            log::warn!("Refusing slot {i}: a Keep world seats signed-in players only");
                                            let _ = self.release_slot(i, Some("A signed-in player is needed."));
                                            break;
                                        };
                                        if !self.transports[i].ask_gate(&persona) {
                                            log::warn!("Refusing slot {i}: its connection cannot ask the Keep's gate");
                                            let _ = self.release_slot(i, Some("This world could not check your place."));
                                            break;
                                        }
                                        log::info!("Slot {i}: join verified; waiting for the Keep's gate");
                                        self.keep_holds.insert(i, KeepHold { packet: packet.clone(), identity: id, admitted: false });
                                        break;
                                    }
                                    // Tier 3 S12a (D6) — a Gate join is seated only when the
                                    // verified rider is a current Kin/Kith contact of this host
                                    // and the working arch names them (the lamp's predicate). A
                                    // guest, anyone else, or a world with the Gate off gets the
                                    // one sentence, from this one call, before anything about
                                    // the slot, a live twin or the rider's saved state changes.
                                    // A server that is not a lending home host (a dedicated
                                    // server, a `--no-lend` host) honours no line at all.
                                    if req.via_gate {
                                        gate_arch = if self.honours_lines() {
                                            self.gate_line_for(id.pubkey.as_ref(), req.arriving_from.as_ref())
                                        } else {
                                            None
                                        };
                                        if gate_arch.is_none() {
                                            log::warn!("Refusing slot {i}: a Gate join with no line here");
                                            let _ = self.release_slot(i, Some(crate::gates::NO_LINE));
                                            break;
                                        }
                                    }
                                    // One seat per verified identity. Without
                                    // a channel binding (WS) a relayed
                                    // signature can't be told from a real
                                    // reconnect, so the newcomer is refused
                                    // while the old slot is live rather than
                                    // evicting it (review S6). QUIC replaces
                                    // after auth, below.
                                    let twin = id.pubkey.and_then(|pk| {
                                        (self.num_local_players..self.transports.len()).find(|&j| {
                                            j != i
                                                && !self.disconnected[j]
                                                && self.server.players[j].verified_pubkey
                                                    == Some(pk)
                                        })
                                    });
                                    if twin.is_some()
                                        && self.transports[i].channel_binding().is_none()
                                    {
                                        log::warn!(
                                            "Refusing slot {i}: that identity is already live on slot {twin:?} (unbound transport)"
                                        );
                                        let _ = self.release_slot(
                                            i,
                                            Some("You're already in this world from another connection."),
                                        );
                                        break;
                                    }
                                    if let Some(key) = id.pubkey
                                        && let Err(reason) = self.server.reserve_departure(key)
                                    {
                                        let _ = self.release_slot(i, Some(reason));
                                        break;
                                    }
                                    if let Some(sp) = self.server.players.get_mut(i) {
                                        sp.verified_pubkey = id.pubkey;
                                        sp.progression_tracked = id.pubkey.is_some();
                                        sp.progression_credits = 0;
                                        sp.display_name = id.display_name.clone();
                                        // World chat (Phase 3) — resolved at
                                        // join, never cached (§2.5, §3.3). A
                                        // guest (no verified key) gets no
                                        // chat regardless of `comms` — the
                                        // §3.5 gate in `handle_chat_say`
                                        // catches that — so there's nothing
                                        // to compute for them here.
                                        if let Some(pk) = id.pubkey {
                                            sp.comms = resolve_join_comms(
                                                crate::charter::comms_level(&pk),
                                                self.operator_comms,
                                            );
                                        }
                                    }
                                    // One seat per verified identity: a
                                    // reconnect (laptop woke up, client
                                    // restarted) replaces the old slot
                                    // rather than stacking a second player.
                                    if let Some(pk) = id.pubkey {
                                        let stale: Vec<usize> = (self.num_local_players
                                            ..self.transports.len())
                                            .filter(|&j| {
                                                j != i
                                                    && !self.disconnected[j]
                                                    && self.server.players[j].verified_pubkey
                                                        == Some(pk)
                                            })
                                            .collect();
                                        for j in stale {
                                            log::info!("Slot {j} replaced by a reconnect on slot {i}");
                                            if let Some(left) = self.release_slot(
                                                j,
                                                Some("You joined this world again from another connection."),
                                            ) {
                                                broadcasts.push_back((j, left));
                                            }
                                        }
                                    }
                                    log::info!(
                                        "Join accepted on slot {i}: {} (verified: {})",
                                        id.display_name,
                                        id.pubkey.is_some()
                                    );
                                    let npub = id.pubkey.map(|pk| pubkey_to_npub(&pk)).unwrap_or_default();
                                    (id.display_name, npub)
                                }
                                Err(reason) => {
                                    log::warn!("Rejecting JoinRequest on slot {i}: {reason}");
                                    let _ = self.release_slot(i, Some(&reason));
                                    break;
                                }
                            }
                        };
                        #[cfg(target_arch = "wasm32")]
                        let (join_name, join_npub): (String, String) =
                            (req.player_name.clone(), String::new());

                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(Err(reason)) = &self.local_gameplay_preparation {
                            let reason = format!("This host cannot admit new players yet: {reason}");
                            let _ = self.release_slot(i, Some(&reason));
                            break;
                        }

                        // B2a — the chunk push starts afresh for this join,
                        // out to the render distance it announced.
                        self.chunk_pushes[i] =
                            crate::chunk_push::ClientChunkPush::new(req.render_distance);
                        self.people_sent[i] = Default::default();
                        self.place_sent[i] = Default::default();
                        self.gate_sent[i] = Default::default();
                        self.hearth_slots[i] = Default::default();
                        self.work_slots[i] = Default::default();

                        // Record the joining client's announced skin reference
                        // on its (already-created, at transport-accept time)
                        // ServerPlayer. `collect_player_state` rebroadcasts it on
                        // every PlayerState. `0` = default skin. The skin bytes
                        // themselves are delivered out-of-band (gated).
                        if let Some(sp) = self.server.players.get_mut(i) {
                            sp.skin_key = req.skin_key;
                            // T2-9 — whose terrain generator differs from ours
                            // (v95: compared for this world's generator).
                            let generator = self.server.biome_gen.generator();
                            let theirs = joiner_worldgen_fingerprint(&req, generator);
                            let ours = crate::world::worldgen_fingerprint_for(generator);
                            sp.worldgen_mismatch = theirs != ours;
                            if sp.worldgen_mismatch() {
                                log::warn!(
                                    "Slot {i} generates {generator:?} terrain with worldgen {theirs:#010x} (host {ours:#010x}): its terrain may differ",
                                );
                            }
                        }

                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(key) = self.server.players[i].verified_pubkey {
                            let directory = crate::save::world_dir(&self.server.world_name);
                            let prepared = crate::handover::live::personal_adapter::proof(&directory).and_then(|proof| {
                                let Some(proof) = proof else { return self.server.claim_remote_world_local(key, self.num_local_players); };
                                if self.num_local_players > 0 && key == proof.local_owner() {
                                    return Err("This player is already playing locally here.".to_string());
                                }
                                if self.num_local_players == 0 { self.server.claim_remote_personal(key, &proof)?; }
                                Ok(())
                            });
                            if let Err(error) = prepared { let _ = self.release_slot(i, Some(&error)); break; }
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.server.players[i].verified_pubkey.is_some()
                        {
                            let native_prepared = matches!(&self.local_gameplay_preparation, Some(Ok(())));
                            if let Err(error) = self.server.prepare_signed_scope_with_native(native_prepared) {
                                let _ = self.release_slot(i, Some(&error));
                                break;
                            }
                        }
                        let saved_joiner = self.server.load_joiner(i);
                        if self.server.players[i].personal_read_failed {
                            let _ = self.release_slot(i, Some("This world's saved player state couldn't be restored. It is preserved without reset."));
                            break;
                        }
                        self.server.players[i].personal = saved_joiner.as_ref().and_then(|s| s.personal.clone());
                        self.server.players[i].gameplay_clock.restore(self.server.tick_counter);
                        // C3d (Decision 10, OC) — a Strict world admits only a
                        // record that proves no carried obligation. Refused
                        // before JoinAccept: the handshake isn't done, so
                        // `release_slot` neither settles nor saves, and the
                        // record's bytes stay as they are.
                        if self.inventory_mode == crate::action_identity::InventoryMode::Strict
                            && let Err(refusal) = if self.strict_unsupported_here() {
                                Err(crate::strict_admission::StrictJoinRefusal::NoLendHost)
                            } else {
                                crate::strict_admission::check(saved_joiner.as_ref(), self.server.players[i].obligations.get())
                            }
                        {
                            log::warn!("Refusing Strict join on slot {i}: {refusal:?}");
                            let _ = self.release_slot(i, Some(&refusal.reason()));
                            break;
                        }
                        // Even a read that failed before the version byte
                        // must not admit a replacement kit. That seat could
                        // never safely save its departure in this session.
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.server.players[i].verified_pubkey.is_some_and(|pk| self.server.failed_joiner_reads.contains(&pk)) {
                            let _ = self.release_slot(i, Some("This player's record couldn't be read. Ask the host to check the file and reopen the world."));
                            break;
                        }
                        let mut restored_at = None;
                        if let Some(saved) = &saved_joiner {
                            // Stand the body on clear ground, as the world
                            // spawn is (`spawn_safety`), but keep the saved
                            // spawn point as it was: a bed under a low
                            // ceiling must not move onto the roof for good.
                            let owns = !self.lends_host_world();
                            let saved_spawn = glam::Vec3::from_array(saved.spawn);
                            // Keep slice 2a: back where it left, if a body can
                            // stand exactly there; else as a record without a
                            // position (on a lent world, a column the host has
                            // not loaded can't be checked, so that too).
                            let left_at = saved.pose().filter(|pose| {
                                self.server.can_stand_exactly_loading(glam::Vec3::from_array(pose.pos), owns)
                            });
                            let body_at = match left_at {
                                Some(pose) => glam::Vec3::from_array(pose.pos),
                                None => self.server.safe_spawn_loading(saved_spawn, owns),
                            };
                            let sp = &mut self.server.players[i];
                            if let Some(pose) = left_at {
                                sp.yaw = pose.yaw;
                                sp.pitch = pose.pitch;
                            }
                            sp.spawn_pos = saved_spawn;
                            sp.player.pos = body_at;
                            sp.player.velocity = glam::Vec3::ZERO;
                            sp.player.reset_fall();
                            restored_at = Some(body_at);
                        }
                        // Tier 3 S12a (D7) — a seated Gate join stands under the arch
                        // that named it, when a body can stand there: the body only
                        // (its spawn point stays its own). A dead life is restored
                        // dead where it would be, as for any join. S12c's cart, which
                        // goes into the world, is placed only once nothing can refuse
                        // the join (below, just before the JoinAccept).
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(keystone) = gate_arch
                            && !saved_joiner.as_ref().is_some_and(|saved| saved.is_dead())
                            && let Some(at) = self.gate_arrival(keystone)
                        {
                            let sp = &mut self.server.players[i];
                            sp.player.pos = at;
                            sp.player.velocity = glam::Vec3::ZERO;
                            sp.player.reset_fall();
                            restored_at = Some(at);
                        }
                        // Track 3 — server-identity proof bound to the client's
                        // nonce, if this server is provisioned. Native-only
                        // (crypto); WASM hosts never reach here with remotes.
                        #[cfg(not(target_arch = "wasm32"))]
                        let server_identity = self.identity.as_ref().and_then(|id| {
                            hex::decode(&req.client_nonce_hex)
                                .ok()
                                .filter(|n| !n.is_empty())
                                .and_then(|nonce| {
                                    // Sign over the fixed domain-separation origin
                                    // (C1) joined to THIS join's origin (v63
                                    // channel binding; v66 checked WS host), so
                                    // a relaying host can't forward our proof to
                                    // a pinned client.
                                    crate::server_identity::identity_proof(
                                        id,
                                        &nonce,
                                        &crate::server_identity::proof::server_identity_origin(
                                            &expected_origin,
                                        ),
                                    )
                                })
                        });
                        #[cfg(target_arch = "wasm32")]
                        let server_identity: Option<protocol::ServerIdentityProof> = None;
                        let mut action_session = [0; 16];
                        if getrandom::fill(&mut action_session).is_err() {
                            if let Some(left) = self.release_slot(i, Some("Action session randomness unavailable")) {
                                broadcasts.push_back((i, left));
                            }
                            continue;
                        }
                        let action_life = self.server.players[i].respawns;
                        self.server.players[i].inventory_mode = self.inventory_mode;
                        self.server.players[i].action_frontier = Some(crate::action_identity::ActionFrontier::new(action_session, action_life));
                        self.server.players[i].action_queue = Some(Default::default());
                        self.server.players[i].action_results = Some(crate::action_results::ActionResults::new(self.server.players[i].action_frontier.as_ref().expect("issued frontier").header(0, 0)));
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Err(error) = self.server.attach_gameplay(i, action_session, self.server.players[i].attach_gen, saved_joiner.is_some()) {
                            let _ = self.release_slot(i, Some(&error)); break;
                        }
                        let has_personal_state = self.server.players[i].personal.is_some();
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(personal) = &self.server.players[i].personal && crate::personal_sync::snapshot(personal, action_session, action_life, 1, 1).is_err() {
                            let _ = self.release_slot(i, Some("This player's complete progress is too large to deliver. Nothing was reset.")); break;
                        }
                        // 2026-12 security review (A3): a connection still joining holds no seat, so
                        // the seat cap is checked here, as the join completes.
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.transports[i].holds_pre_auth() && self.joined_remote_count() >= self.max_remote_players {
                            let _ = self.release_slot(i, Some(SERVER_FULL));
                            break;
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        if gate_join::refused_before_accept() {
                            let _ = self.release_slot(i, Some("refused before the accept (test)"));
                            break;
                        }
                        // Tier 3 S12c (spec B §5.4; fix round 1) — nothing refuses the join
                        // past this point: a seated Gate join (not dead) rides out in a fresh
                        // cart, else stays where the arrival above stood it.
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(keystone) = gate_arch
                            && !saved_joiner.as_ref().is_some_and(|saved| saved.is_dead())
                            && let Some(at) = self.gate_arrival_in_cart(i, keystone)
                        {
                            restored_at = Some(at);
                        }
                        // Where this slot starts: a restored body's spot, else
                        // the spawn point it was created at (`join_spawn`) —
                        // which is also where it respawns.
                        let spawn = if let Some(at) = restored_at {
                            at
                        } else if let Some(sp) = self.server.players.get(i) {
                            sp.spawn_pos
                        } else {
                            self.server.world_spawn()
                        };
                        let accept = protocol::JoinAcceptPacket {
                            inventory_mode: self.inventory_mode,
                            action_session,
                            action_life,
                            has_personal_state,
                            player_index: i as u32,
                            // G3 — send the world's REAL seed so the joiner
                            // generates matching terrain (was hardcoded 42,
                            // desyncing every joiner's world from the host's).
                            seed: self.server.seed,
                            spawn_x: spawn.x,
                            spawn_y: spawn.y,
                            spawn_z: spawn.z,
                            world_time: self.server.world_time,
                            is_creative: self.server.play_mode.is_creative(),
                            play_mode: self.server.play_mode,
                            difficulty: self.difficulty.clone(),
                            server_identity,
                            // Creator Gallery (Spec 2026-06-19 §9): the world's
                            // authored exhibits, so the joiner renders them (they
                            // can't be regenerated client-side like the gallery).
                            exhibits: self.server.world.exhibits.clone(),
                            // T2-9 — the flags + generator version a joiner
                            // needs to build the same world before any terrain.
                            world_rules: self.server.world_rules(),
                            worldgen_version: crate::world::worldgen_fingerprint_for(
                                self.server.biome_gen.generator(),
                            ),
                            // B2b — how far round its body this joiner hears
                            // a push or a "local" note for every column.
                            chunk_note_radius: if self.sends_notes(i) {
                                u8::try_from(self.chunk_push_limit()).unwrap_or(u8::MAX)
                            } else {
                                0
                            },
                            // v95 — the world's terrain generator: the joiner
                            // builds its terrain with it.
                            generator: self.server.biome_gen.generator().version(),
                        };
                        let pkt = protocol::serialize_packet(protocol::PacketType::JoinAccept, &accept);
                        self.transports[i].send_to_client(&pkt);
                        self.handshake_done[i] = true;
                        #[cfg(not(target_arch = "wasm32"))]
                        self.transports[i].end_pre_auth();
                        // Every refusal before JoinAccept must leave the player's
                        // previous window available to a later verified attempt.
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(key) = self.server.players[i].verified_pubkey {
                            self.server.departures.admitted(key);
                        }
                        // The body enters the world now, at full health,
                        // hunger and breath, whatever happened to the copy
                        // while the handshake dragged on.
                        if let Some(sp) = self.server.players.get_mut(i) {
                            sp.enter_world();
                        }
                        if let Some(saved) = &saved_joiner {
                            let (calendar, tonight) = (self.server.calendar_id, self.server.night_calendar.tonight());
                            let sp = &mut self.server.players[i];
                            saved.restore_vitals(sp, calendar);
                            // An older build could save a joiner ahead of
                            // the world on departure. A night the
                            // calendar has not reached yet is not one it can
                            // hold against this body when it gets there.
                            sp.slept_night = sp.slept_night.filter(|night| *night <= tonight);
                        }
                        // A restored dead life needs the fresh client's death screen,
                        // but its already-settled grave must not run the death hook again.
                        if self.server.players[i].combat.dead {
                            // Tier 3 S9-9 — the restored life's own word on its death, when it holds one.
                            let kept_at_hearth = self.server.players[i].hearth_death_kept.unwrap_or(false);
                            self.send_to_joined_slot(i, &protocol::serialize_packet(protocol::PacketType::PlayerEvent,
                                &protocol::PlayerEventPacket { player_index: i as u32,
                                    event: protocol::PlayerEventType::DiedOf { cause: protocol::WireDamageCause::Generic,
                                        kept_at_hearth }, window_event: 0 }));
                        }
                        // OC — the join's replacement carries the restored
                        // record's correction debt (a fresh joiner's own
                        // effective debt, empty), to both copies.
                        let (mut kit, debt) = match saved_joiner.as_ref() {
                            Some(s) => (s.window().expect("validated joiner window"), s.debt().expect("validated joiner debt")),
                            None => {
                                let fold = crate::window_events::effective_window_and_debt(&self.server.players[i]);
                                (fold.window, fold.debt)
                            }
                        };
                        if saved_joiner.is_none() { crate::starter_kit::grant_fresh_kit(&mut kit.inv, &self.server.world.world_type,
                            self.server.play_mode.is_creative(), self.server.world.is_workshop); }
                        for at in 0..36 {
                            if let Some(stack) = kit.inv.slot(at).cloned()
                                && let crate::item::Item::Plan(body) = stack.item {
                                kit.inv.set_slot(at, Some(crate::item::ItemStack { item: crate::item::Item::Plan(
                                    Box::new(crate::plan::PlanData::marker_placeholder(crate::plan::marker(&body), matches!(body.develop_state, crate::plan::DevelopState::Developed)))), count: stack.count }));
                            }
                        }
                        if has_personal_state || saved_joiner.is_some() || (0..36).any(|at| kit.inv.slot(at).is_some()) {
                            let event = self.send_inventory_sync(i, kit, debt);
                            #[cfg(not(target_arch = "wasm32"))]
                            if has_personal_state && let Err(error) = self.start_personal(i, event, true) {
                                log::warn!("Initial personal delivery failed: {error}");
                                let _ = self.release_slot(i, Some("Personal state couldn't be delivered.")); break;
                            }
                        }

                        // The operator joining without a channel binding plays
                        // normally but gets no operator tools — say so, so the
                        // missing console isn't a mystery (Spec 08 §9.0.1).
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.transports[i].channel_binding().is_none()
                            && let Some(op) = self.operator_pubkey()
                            && crate::console_snapshot::is_operator(
                                self.server.players.get(i).and_then(|p| p.verified_pubkey),
                                Some(op),
                            )
                        {
                            self.send_chat_system(i, OPERATOR_NEEDS_DIRECT_NOTICE);
                        }

                        // World chat §4.6 — a joiner arriving while the world's chat is shared with a
                        // room outside the game is told so at once (the line carries the flag too).
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.world_room.is_some() {
                            self.send_chat_system(i, crate::chat_ui::ROOM_SHARED_ON_JOIN_LINE);
                        }

                        // Late joiner: no entity backfill needed — its
                        // interest set (`entity_interest[i]`) is empty, so
                        // every entity near it enters, with its spawn, on
                        // this tick's broadcast (MP-D2a).

                        // Operator telemetry (Spec B §6 / Spec C): record the
                        // connect for a verified REMOTE player — gated by the
                        // privacy level (default no-tracking = no-op; guest = no-op).
                        #[cfg(not(target_arch = "wasm32"))]
                        if i >= self.num_local_players {
                            crate::console_telemetry::capture_connect(
                                &mut self.session_log,
                                &self.privacy_level,
                                self.server.players[i].verified_pubkey,
                                current_unix_ts() as u64,
                            );
                            // 2026-12 security review (D11): a player whose visits are written down is told so,
                            // with how long they are kept (what the server declares; a guest is not recorded).
                            if let Some(line) =
                                session_log_notice(&self.privacy_level, self.server.players[i].verified_pubkey)
                            {
                                self.send_chat_system(i, &line);
                            }
                        }

                        // Server-suggested resource pack (Spec 03 §11.6): if the
                        // operator configured one (AXENSTAX_PACK_URL), send it now
                        // the handshake is complete. Native only — a WASM host has
                        // no remote clients to suggest to.
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(suggest) = crate::resource_pack::configured_suggestion() {
                            let s = protocol::serialize_packet(
                                protocol::PacketType::ResourcePackSuggest,
                                &suggest,
                            );
                            self.transports[i].send_to_client(&s);
                        }

                        // `--keep-world` — the player is in: the Keep lists
                        // them under the persona its gate let in.
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.keep_world
                            && let Some(persona) = self.server.players[i].verified_pubkey
                        {
                            self.transports[i].seated(&persona, &join_name);
                        }

                        // Queue a join-event broadcast for every other
                        // handshake-complete client.
                        let event = protocol::PlayerEventPacket {
                            player_index: i as u32,
                            event: protocol::PlayerEventType::Joined {
                                name: join_name,
                                npub: join_npub,
                            },
                            window_event: 0,
                        };
                        let event_pkt = protocol::serialize_packet(
                            protocol::PacketType::PlayerEvent,
                            &event,
                        );
                        broadcasts.push_back((i, event_pkt));
                        // Guardian copy GC-2 (v117) — the newcomer hears of every present
                        // player whose chat is copied (a change later reaches it as it happens).
                        for j in 0..self.transports.len() {
                            if j != i
                                && self.handshake_done[j]
                                && !self.disconnected[j]
                                && self.server.players.get(j).is_some_and(|p| p.chat_copied)
                            {
                                self.transports[i].send_to_client(&chat_copied_event(j, true));
                            }
                        }
                    }
                    protocol::PacketType::ClientInput => {
                        if !self.handshake_done[i] {
                            continue;
                        }
                        let Ok(mut input) = protocol::safe_deserialize::<protocol::InputPacket>(payload)
                        else {
                            continue;
                        };
                        // C2b verify M4 — in a catch-up, one new input is one
                        // client tick of drop-bucket credit. D-M1 — only an
                        // input whose tick advances past the last credited one
                        // earns, and never more than the ticks the client was
                        // silent (`note_inbound`, above).
                        if catching_up && let Some(sp) = self.server.players.get_mut(i) {
                            sp.drop_bucket.credit_client_input(now, input.tick);
                        }
                        // B2a — the chunk push's credit window, the columns the
                        // client let go of and its render distance. Cumulative /
                        // as-of / idempotent, so a stale or repeated packet can't
                        // undo a newer one; taken from EVERY input — one refused
                        // below (non-finite, stale, from a dead joiner) included.
                        self.take_chunk_feedback(i, &input);
                        if !input.x.is_finite()
                            || !input.y.is_finite()
                            || !input.z.is_finite()
                            || !input.yaw.is_finite()
                            || !input.pitch.is_finite()
                            || !input.health.is_finite()
                            || !input.move_forward.is_finite()
                            || !input.move_right.is_finite()
                        {
                            continue;
                        }
                        let Some(sp) = self.server.players.get_mut(i) else {
                            continue;
                        };
                        if !input_tick_is_fresh(input.tick, sp.last_input_tick) {
                            continue;
                        }
                        sp.last_input_tick = input.tick;
                        let pack_flight = sp.pack_flight.is_some() && !input.block_changes.is_empty();
                        let malformed_claims = input.edit_free.len() != input.block_changes.len();
                        // While a pack is in flight, return predicted edits rather than
                        // treating them as a Strict protocol error.
                        if !pack_flight && sp.server_simulated && sp.inventory_mode == crate::action_identity::InventoryMode::Strict
                            && (!input.block_changes.is_empty() || !input.mined.is_empty() || !input.use_tags.is_empty() || !input.edit_hands.is_empty() || !input.edit_free.is_empty())
                        {
                            self.reject_legacy_inventory(i);
                            break;
                        }
                        // Refuse each paired use once. Freshness was checked above, so a
                        // replay cannot undo a more recent prediction of the same use.
                        if pack_flight || malformed_claims {
                            let edits = std::mem::take(&mut input.block_changes);
                            let use_limit = protocol::MAX_MINED_PER_INPUT.saturating_sub(input.mined.len());
                            let mut uses = crate::edit_queue::pair_use_tags(
                                &edits,
                                &input.use_tags[..input.use_tags.len().min(use_limit)],
                            );
                            uses.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
                            for (index, change) in edits.iter().enumerate() {
                                self.send_back_refused_edit(change, &mut budget);
                                if uses.last().is_some_and(|(at, _)| *at as usize == index) {
                                    let (_, tag) = uses.pop().expect("paired use");
                                    self.refuse_use(i, change, tag.kind, crate::item_actions::ItemNote::None);
                                }
                            }
                            input.mined.clear();
                            input.use_tags.clear();
                            input.edit_hands.clear();
                            input.edit_free.clear();
                        }
                        let sp = &mut self.server.players[i];
                        // C3a-fix-1 — an input with no edits brings the
                        // server's copy of the window up to the events its
                        // client had applied (one with edits does so when its
                        // edits are processed, `process_edit_group`: they may
                        // wait behind earlier ones). Not while edits wait: the
                        // client made them before these events.
                        if sp.server_simulated && input.block_changes.is_empty() && self.edit_queues[i].is_empty()
                            && (sp.inventory_mode != crate::action_identity::InventoryMode::Strict || ((sp.action_queue.as_ref().is_none_or(|q| q.is_empty()) || sp.action_queue.as_ref().and_then(|queue| queue.front()).and_then(|head| crate::action_wire::ActionPacket::decode(&head.payload).ok()).is_some_and(|packet| matches!(packet.intent, crate::action_wire::ActionIntent::Pack(_) | crate::action_wire::ActionIntent::Quest(_)))) && sp.window_events.accepts_boundary(input.events_applied))) {
                            crate::window_events::apply_through(sp, input.events_applied, now);
                        }
                        // MP-A3 — death is server-held for a joiner. While
                        // dead its input is ignored: no moves, no look, no
                        // edits — each edit is sent back so the ghost block
                        // un-places (FU4a: within the per-tick send-back
                        // cap). Zero health in its input is its own sim
                        // reporting a death; that is taken at the END of this
                        // packet, because the edits riding with it were made
                        // while the player was still alive.
                        let simulated = sp.server_simulated;
                        if simulated && sp.combat.dead {
                            for bc in &input.block_changes {
                                self.send_back_refused_edit(bc, &mut budget);
                            }
                            continue;
                        }
                        let reports_death = simulated && input.health <= 0.0;
                        sp.yaw = input.yaw;
                        sp.pitch = input.pitch;
                        sp.held_item = input.held_item;
                        // Tool-capable held ref, client-authoritative. The
                        // only live source of the broadcast held item for
                        // server-simulated players (their server-side
                        // inventory is only the server's shadow, C1).
                        sp.held_kind = input.held_kind;
                        sp.held_id = input.held_id;
                        // v101 — the tool type and the off-hand, relayed for
                        // drawing only (the shadow's off-hand is `sp.offhand`).
                        sp.held_tool = input.held_tool;
                        sp.off_held = crate::protocol::HeldWire { kind: input.off_kind, id: input.off_id, tool: input.off_tool };
                        // MP-D2a — what its client says it wears; soaks the
                        // mob and lava/fire hits the server lands on a
                        // joiner (`GameServer::tick_player_hazards`).
                        sp.armour_points = input.armour_points;
                        // Keep hotbar_slot live so server_player_item_ref is
                        // correct for the local (position-trusted) path.
                        if let Some(slot) = input.hotbar_slot
                            && (slot as usize) < 9 {
                                sp.hotbar_slot = slot as usize;
                            }
                        // Phase 2 — latch sneak + "acting" (break/place this
                        // tick) for the avatar broadcast. pending_intent is
                        // consumed by tick_player_physics before broadcast,
                        // so the broadcast can't read it; stash it here.
                        sp.last_sneak = input.sneak;
                        // Off-hand release (slice 5) — the raise is a held pose, not a swing.
                        sp.shield_latch = input.shield_raised;
                        // pt1124 (0.2.43) — so is a spyglass's look.
                        sp.sighting_latch = input.spyglass_raised;
                        // Guardian copy GC-2 (v117) — the seat says its chat is copied to a
                        // grown-up (or no longer is): everyone else hears of the change.
                        if sp.chat_copied != input.chat_copied {
                            sp.chat_copied = input.chat_copied;
                            broadcasts.push_back((i, chat_copied_event(i, input.chat_copied)));
                        }
                        sp.last_acting = input.break_block
                            || (input.place_block && !input.shield_raised && !input.spyglass_raised);
                        sp.last_move_mag =
                            (input.move_forward.powi(2) + input.move_right.powi(2)).sqrt();

                        if sp.server_simulated {
                            // Queued, not overwritten: two inputs bunched into
                            // one tick by jitter are both simulated (one per
                            // tick), instead of one step silently vanishing.
                            let mut queued = crate::server::QueuedInput::from_packet(&input);
                            // Tier 3 S8g-2 (fix round, B1) — a shot fires only on the body it was
                            // authored for (`grapple::shot_for_body`).
                            queued.intent.grapple_fire &= crate::grapple::shot_for_body(input.body_epoch, sp.body_epoch);
                            sp.queue_input(queued);
                        } else {
                            // Local / position-trusted path — by design, not
                            // debt: a local slot is the host's own player on
                            // the host's own machine, and the host is the
                            // authority's own machine (Spec 04 §5.3; D1, Q1
                            // trap 9) — on a lent world the host client that
                            // moves it also owns the world. Its position is
                            // applied as sent, so the input is applied now.
                            sp.player.pos = glam::Vec3::new(input.x, input.y, input.z);
                            sp.combat.health = input.health.clamp(0.0, 20.0);
                            sp.last_applied_input = input.tick;
                        }
                        // D1 — on a lent world a local slot's edits are
                        // already in the world (the host client made them,
                        // with its own fluid, power, leaf and container
                        // bookkeeping) and already meshed. No budget, reach,
                        // validation or apply: only the broadcast to joiners,
                        // and never a send-back (re-sending a cell the host
                        // itself changed would only race its next edit).
                        if !simulated && self.lends_host_world() {
                            self.pending_block_changes.extend(input.block_changes.iter().cloned());
                            continue;
                        }
                        // C1/FU1 — this input's `mined` tags (the first
                        // MAX_MINED_PER_INPUT, its DoS guard), each paired
                        // with its own edit as the input is read (FU4a, L2:
                        // `edit_queue::EditGroup::new`): the break it was sent
                        // with. A tag goes where its edit goes (FU3: through
                        // the wait past the budget too): a refused edit's tag
                        // yields nothing and is gone with it.
                        // Every edit — from every packet this tick — goes
                        // through the one validator; the budget is per tick,
                        // and what is past it waits (FU3).
                        // A Strict movement packet never carries mutation
                        // authority: one with edits failed closed above (L2).
                        debug_assert!(!sp_inventory_is_strict(&self.server.players, i) || input.block_changes.is_empty());
                        let edits = std::mem::take(&mut input.block_changes);
                        // C3c-1 — and its use tags, each paired with the last
                        // edit of its cell, within the same per-input limit.
                        let hand = crate::edit_queue::InputHand {
                            held: (input.held_kind, input.held_id),
                            hotbar_slot: input.hotbar_slot,
                            edit_hands: std::mem::take(&mut input.edit_hands),
                            edit_free: std::mem::take(&mut input.edit_free),
                            events_applied: input.events_applied,
                            use_tags: std::mem::take(&mut input.use_tags),
                        };
                        self.process_or_queue_edits(i, edits, &input.mined, hand, &mut budget);
                        // MP-A3 — a reported death (only ever believed
                        // downward: health coming back is never taken — only
                        // a `Respawn` revives). Drops this packet's move too.
                        if reports_death {
                            self.server.report_player_death(i);
                        }
                    }
                    protocol::PacketType::DeviceInteract => {
                        if self.strict_slot(i) {
                            self.reject_legacy_inventory(i);
                            break;
                        }
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        // Never past the budget: one at it waits at the
                        // front (`waits_for_kind_budget`).
                        interacts_this_tick += 1;
                        let Ok(req) =
                            protocol::safe_deserialize::<protocol::DeviceInteractPacket>(payload)
                        else {
                            continue;
                        };
                        if self.joiner_is_dead(i) {
                            // MP-A3 — a dead joiner flips nothing.
                            continue;
                        }
                        self.handle_device_interact(i, req.pos);
                    }
                    protocol::PacketType::Respawn => {
                        // MP-A3 — the joiner chose Respawn on its death screen.
                        self.handle_respawn(i);
                    }
                    protocol::PacketType::EntityAttack | protocol::PacketType::EntityInteract => {
                        if self.strict_slot(i) {
                            self.reject_legacy_inventory(i);
                            break;
                        }
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        // Never past the budget (`waits_for_kind_budget`).
                        entity_requests_this_tick += 1;
                        if ptype == protocol::PacketType::EntityAttack {
                            if let Ok(req) =
                                protocol::safe_deserialize::<protocol::EntityAttackPacket>(payload)
                            {
                                self.apply_window_events(i, req.events_applied);
                                if !self.joiner_requests_blocked(i) { self.handle_entity_attack(i, &req); }
                            }
                        } else if let Ok(req) =
                            protocol::safe_deserialize::<protocol::EntityInteractPacket>(payload)
                        {
                            self.apply_window_events(i, req.events_applied);
                            if !self.joiner_requests_blocked(i) { self.handle_entity_interact(i, &req); }
                        }
                    }
                    protocol::PacketType::ItemAction => {
                        if self.strict_slot(i) && !is_grant_unfit(payload) {
                            self.reject_legacy_inventory(i);
                            break;
                        }
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        item_actions_this_tick += 1;
                        if let Ok(req) =
                            protocol::safe_deserialize::<protocol::ItemActionPacket>(payload)
                        {
                            self.apply_window_events(i, req.events_applied);
                            self.handle_item_action(i, &req);
                        }
                    }
                    protocol::PacketType::WindowOp => {
                        if self.strict_slot(i) {
                            self.reject_legacy_inventory(i);
                            break;
                        }
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        // Never past the budget: one at it waits at the front.
                        window_ops_this_tick += 1;
                        if let Ok(op) = protocol::safe_deserialize::<protocol::WindowOpPacket>(payload) {
                            self.handle_window_op(i, &op);
                        }
                    }
                    // Native-only — the web build carries no chat surface at
                    // all (docs/foundations/2026-09-05-world-chat.md §6); on
                    // wasm this falls through to the wildcard arm below.
                    #[cfg(not(target_arch = "wasm32"))]
                    protocol::PacketType::ChatSay => {
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        let Ok(say) =
                            protocol::safe_deserialize::<protocol::ChatSayPacket>(payload)
                        else {
                            continue;
                        };
                        self.handle_chat_say_packet(i, &say.text);
                    }
                    // Tier 3 S1 (§11.3) — a joiner's Hearth window request: outside the typed
                    // action order, served on arrival in both inventory modes (like a chat line).
                    protocol::PacketType::HearthView => {
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        if let Ok(req) = protocol::safe_deserialize::<crate::hearth_wire::HearthRequest>(payload) {
                            self.handle_hearth_request(i, &req);
                        }
                    }
                    // Tier 3 S6b-1 — a joiner's read of a plaque's Plan: outside the typed order, served on
                    // arrival in both inventory modes (`plan_body.rs`). Native only; on wasm the wildcard.
                    #[cfg(not(target_arch = "wasm32"))]
                    protocol::PacketType::PlanBody => {
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        // A read (17 or 49 bytes), a chunk's ack (6) or a cancel (4): told apart by length (trailing bytes refused).
                        if let Ok(req) = protocol::safe_deserialize::<crate::plan_body_wire::PlanBodyRequest>(payload) {
                            self.handle_plan_body_request(i, &req);
                        } else if let Ok(ack) = protocol::safe_deserialize::<crate::plan_body_wire::PlanBodyAck>(payload) {
                            self.handle_plan_body_ack(i, &ack);
                        } else if let Ok(cancel) = protocol::safe_deserialize::<crate::plan_body_wire::PlanBodyCancel>(payload) {
                            self.handle_plan_body_cancel(i, cancel.seq);
                        }
                    }
                    // Tier 3 S6b-2 — a joiner's upload (packet 86): the frame gate, then the one variant it
                    // lets through (`plan_upload_serve.rs`). Native only; on wasm the wildcard.
                    #[cfg(not(target_arch = "wasm32"))]
                    protocol::PacketType::PlanUpload => {
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        self.handle_plan_upload(i, payload);
                    }
                    // Tier 3 S9-9 — a joiner's Great Works window request: like the Hearth's, outside the
                    // typed order, served on arrival in both inventory modes.
                    protocol::PacketType::WorkView => {
                        if !self.handshake_done[i] || self.disconnected[i] {
                            continue;
                        }
                        if let Ok(req) = protocol::safe_deserialize::<crate::works_wire::WorkRequest>(payload) {
                            self.handle_work_request(i, &req);
                        }
                    }
                    protocol::PacketType::Disconnect => {
                        // `release_slot` is idempotent, so a duplicate
                        // Disconnect can't double-release the seat (engine
                        // audit 2026-06-04, D).
                        log::info!("Player {i} disconnected");
                        if let Some(left) = self.release_slot(i, None) {
                            broadcasts.push_back((i, left));
                        }
                        if i >= self.num_local_players {
                            break;
                        }
                    }
                    protocol::PacketType::Ping => {
                        let pong = protocol::serialize_packet(protocol::PacketType::Pong, &());
                        self.transports[i].send_to_client(&pong);
                    }
                    _ => {}
                }
            }
            // B2a review HIGH-2 / FU1 — an input that arrived this tick but
            // waits past the budget still has its chunk acknowledgement and
            // drop reports taken now, so a backlog never holds the push's
            // window shut (the joiner needs chunks most right after a hitch).
            // Both are cumulative and `as_of`-stamped: taken again in order
            // when the input is processed, they change nothing. Its render
            // distance waits for its turn (a newer one read early would be
            // undone by the older inputs still queued), and so does all of an
            // input carrying a column-mismatch switch the server has not acted
            // on yet — and every input after it, which carries it too: in
            // order the switch comes before the drops (`take_chunk_feedback`),
            // and a drop taken first would hold the mismatched column off.
            let waiting_new = arrived.min(self.inbound[i].len());
            if waiting_new > 0 && self.handshake_done[i] && i >= self.num_local_players {
                let push = &mut self.chunk_pushes[i];
                for packet in self.inbound[i].newest(waiting_new) {
                    if let Some((protocol::PacketType::ClientInput, payload)) = protocol::deserialize_header(packet)
                        && let Ok(input) = protocol::safe_deserialize::<protocol::InputPacket>(payload)
                    {
                        if input.column_mismatch.is_some() && !push.pushes_everything() {
                            break;
                        }
                        push.ack(input.chunk_ack);
                        push.drop_columns(&input.chunk_drops);
                    }
                }
            }
        }

        for (source_idx, pkt) in broadcasts {
            for j in 0..self.transports.len() {
                if j == source_idx {
                    continue;
                }
                if self.handshake_done[j] && !self.disconnected[j] {
                    self.transports[j].send_to_client(&pkt);
                }
            }
        }
        closed_before_fill
    }

    /// FU3 — process the edits slot `i` has waiting past earlier ticks'
    /// budgets, oldest first, while this tick's edit budget lasts. They go
    /// before anything the client sent this tick.
    fn process_waiting_edits(&mut self, i: usize, budget: &mut EditTickBudget) {
        while budget.edits < MAX_BLOCK_CHANGES_PER_TICK {
            let Some(mut group) = self.edit_queues[i].pop_front() else {
                break;
            };
            self.process_edit_group(i, &mut group, budget);
            if !group.is_empty() {
                self.edit_queues[i].push_front(group);
                break;
            }
        }
    }

    /// FU3 — one input's edits (`edits`, its `tags` and the hand it
    /// reported): processed now, in order, while the tick's edit budget
    /// lasts, if nothing of this client's waits ahead of them; the rest (all
    /// of them, if something waits) queued behind, to go first next tick.
    /// Nothing is sent back for the budget. FU4a (FU3 verify M1, M2) — past
    /// the queue's hard cap ([`crate::edit_queue::MAX_DEFERRED_EDITS`], which
    /// no honest client reaches) an edit is dropped before it is even paired
    /// with its tag, with nothing sent back (a volume refusal is no honest
    /// edit to undo, and sending each back multiplied a flood's cost on the
    /// host), and one warning is logged until the queue next empties.
    fn process_or_queue_edits(
        &mut self,
        i: usize,
        edits: Vec<protocol::BlockChange>,
        tags: &[protocol::MinedBlock],
        hand: crate::edit_queue::InputHand,
        budget: &mut EditTickBudget,
    ) {
        let waiting = !self.edit_queues[i].is_empty();
        let keep = if waiting { self.edit_queues[i].room() } else { usize::MAX };
        let life = self.server.players.get(i).map_or(0, |sp| sp.respawns);
        let world = &self.server.world;
        let (mut group, mut dropped) =
            crate::edit_queue::EditGroup::new(edits, keep, tags, hand, life, |x, y, z| world.get_block(x, y, z));
        if !waiting {
            self.process_edit_group(i, &mut group, budget);
        }
        dropped += self.edit_queues[i].push_back(group);
        if dropped > 0 && self.edit_queues[i].take_cap_warning() {
            log::warn!(
                "Player {i} has {} block edits waiting, at the cap ({}) — dropping what it sends \
                 past it (no honest client gets here)",
                self.edit_queues[i].len(),
                crate::edit_queue::MAX_DEFERRED_EDITS,
            );
        }
    }

    /// FU3 — process `group`'s edits in order while this tick's edit budget
    /// lasts; what the budget doesn't reach stays in `group`. A joiner the
    /// server holds dead edits nothing (MP-A3): its waiting edits are sent
    /// back, all at once — they were made while it was alive, but the body
    /// and inventory they would act on are gone. FU4a (FU3 verify L1) — so
    /// is a group made in an earlier life (`EditGroup::life`): a respawn was
    /// answered since. A current-life group also waits for the death Replace
    /// acknowledgement; its use tags receive the prediction undo. Within the per-tick send-back cap
    /// ([`MAX_SEND_BACKS_PER_CLIENT_PER_TICK`], M2); past it they are dropped.
    fn process_edit_group(
        &mut self,
        i: usize,
        group: &mut crate::edit_queue::EditGroup,
        budget: &mut EditTickBudget,
    ) {
        // C3a-fix-1 — the window events its client had applied when it made
        // these edits go first (idempotent for a group already started).
        self.apply_window_events(i, group.events_applied);
        let earlier_life = self.server.players.get(i).is_some_and(|sp| sp.respawns != group.life);
        if self.joiner_requests_blocked(i) || earlier_life {
            self.edit_queues[i].refused_free_door = None;
            while let Some((bc, tag, _, _)) = group.pop_front() {
                self.send_back_refused_edit(&bc, budget);
                if let Some(use_tag) = tag.as_ref().and_then(|t| t.use_tag()) {
                    self.refuse_use(i, &bc, use_tag.kind, crate::item_actions::ItemNote::NotNow);
                }
            }
            return;
        }
        while budget.edits < MAX_BLOCK_CHANGES_PER_TICK {
            let Some((bc, tag, hand, claim)) = group.pop_front() else {
                break;
            };
            budget.edits += 1;
            // C3a-2b — the hotbar slot of the input that carried the edit, the
            // latest input's only if it sent none (it is always below 9).
            // C3a-fix-1 (C-M1) — and the slot and hand the edit itself was
            // made with, when its input said (`InputPacket.edit_hands`).
            let slot = hand.slot().map_or_else(|| self.server.players[i].hotbar_slot, usize::from);
            self.process_one_edit(i, &bc, tag, hand, slot, claim, budget);
        }
    }

    /// Validate and apply one of slot `i`'s edits, with its own `mined` tag
    /// (FU4a, L2) or (C3c-1) use tag, and the hand its input reported. A
    /// refused edit is sent back (within the per-tick cap), so the sender's
    /// optimistic local edit is undone; its tag yields nothing.
    #[allow(clippy::too_many_arguments)]
    fn process_one_edit(
        &mut self,
        i: usize,
        bc: &protocol::BlockChange,
        tag: Option<protocol::EditTag>,
        edit_hand: crate::edit_queue::Hand,
        slot: usize,
        claim: bool,
        budget: &mut EditTickBudget,
    ) {
        let hand = edit_hand.held();
        let remote = self.server.players[i].server_simulated;
        let use_tag = tag.as_ref().and_then(|t| t.use_tag()).filter(|_| remote);
        let life = self.server.players[i].respawns;
        if let Some((bottom_life, bottom)) = self.edit_queues[i].refused_free_door.take()
            && life == bottom_life
            && let Some(use_tag) = use_tag
            && use_tag.kind == crate::use_edits::UseKind::DoorUpper.to_wire()
            && (bc.x, bc.z, bc.new_block) == (bottom.x, bottom.z, bottom.new_block)
            && bottom.y.checked_add(1) == Some(bc.y)
            && bc.meta == crate::use_edits::door_top_meta(bottom.meta)
        {
            self.send_back_refused_edit(bc, budget);
            self.refuse_use(i, bc, use_tag.kind, crate::item_actions::ItemNote::None);
            return;
        }
        // Tier 3 S2 (T §6.2) — a use whose kind transforms its cell in place and whose verdict is
        // `Legal` or `Drift` is no break: the guest rule lets it through, `apply_edit_world`
        // keeps the cell's author. Judged on the world as it stands, before the edit.
        let transform = use_tag.is_some_and(|t| {
            let before = self.server.world.get_block(bc.x, bc.y, bc.z);
            self.judge_joiner_use(bc, before, t).keeps_author(before, bc.new_block)
        });
        // Tier 3 S3 (C5, T §11.3) — the free claim, judged BEFORE `validate_block_edit_as`: a placement
        // claimed free where the server finds the cell not free (a block outside every class included) is
        // refused as `NotFree`, never converted to paid, and costs the shadow nothing. `placement_free` is
        // the decision for the rest of the edit: true only for a claimed placement the server finds free.
        let placement_free = self.judge_free_claim(bc, claim, remote, tag.as_ref(), hand);
        let verdict = placement_free.and_then(|_| self.validate_block_edit_as(i, bc, hand, slot, transform));
        if let Err(why) = verdict {
            if remote && claim && tag.is_none()
                && crate::block_shape::is_door(bc.new_block)
                && !crate::block_shape::door_is_top(bc.meta)
            {
                self.edit_queues[i].refused_free_door = Some((life, bc.clone()));
            }
            log::debug!("Refused slot {i}'s edit at ({}, {}, {}): {why:?}", bc.x, bc.y, bc.z);
            // Un-ghost the refused edit on the sender: re-send what is
            // really there.
            if remote { self.send_back_refused_edit(bc, budget); }
            else { self.send_back_authoritative_block(bc, budget); }
            // S11b G3a (items 2 and 4) — a Mirror bed placement refused for its room (no room for the head,
            // or another bed already there): the client paid for it when it predicted it, so it gets it back.
            if remote && why == EditRefusal::NoRoom && !claim {
                self.refund_refused_bed(i, bc, tag.as_ref(), edit_hand, slot);
            }
            // A joiner's Foundation Stone or Keystone, whatever refused it: back to it, and told why.
            if remote && !claim {
                self.refund_refused_work_block(i, bc, tag.as_ref(), edit_hand, slot);
            }
            if remote && tag.is_none() {
                self.tell_refused_work_block(i, bc, why);
            }
            // C3c-1-fix (M-4) — and a use's: tell the joiner, which undoes it
            // (its cost back, its product taken back) from its own record.
            if let Some(use_tag) = use_tag {
                self.refuse_use(i, bc, use_tag.kind, why.note());
            }
            return;
        }
        let old_block =
            self.server.world.get_block(bc.x, bc.y, bc.z);
        // C3c-2-fix (F-L1) — which half a door's broken cell was, read before
        // the edit's meta lands.
        let old_meta = self.server.world.meta_at(bc.x, bc.y, bc.z);
        // A container broken out from under the host
        // spills its contents instead of stranding them
        // as an orphan block entity (audit 2026-09-27).
        // C3c-1 — a joiner's use (its edit carried a use tag): judged by the
        // use's own rule on the world as it is BEFORE the edit (the soil
        // under a seed, a fill's source, a door's bottom half, a tap's
        // cooldown), and mirrored on its copy once the edit is in. Never
        // classified as a placement — unless (C3c-1-fix, L-1) its kind can't
        // explain the edit at all: then it is an ordinary edit.
        let joiner_use = use_tag.map(|use_tag| self.judge_joiner_use(bc, old_block, use_tag));
        // A guest cannot mine a fluid, even with an untagged emptying edit.
        // Keep Mirror's existing allowance for a source that flowed while a
        // genuine bucket fill was in flight. Creative can still clear lava.
        if remote
            && bc.new_block == crate::block::AIR
            && crate::fluids::mining_blocked(old_block, self.server.play_mode.is_creative())
            && !joiner_use.as_ref().is_some_and(|u| {
                use crate::use_edits::{UseKind, Verdict};
                u.kind == Some(UseKind::BucketFill) && matches!(u.judged.verdict, Verdict::Legal | Verdict::Drift)
            })
        {
            self.send_back_refused_edit(bc, budget);
            if let Some(u) = joiner_use {
                self.refuse_use(i, bc, u.tag.kind, crate::item_actions::ItemNote::None);
            }
            return;
        }
        if let Some(u) = &joiner_use {
            // C3c-1-fix (M-3) — a door's top half with no door below it (its
            // bottom half was refused, or never sent) costs nothing, so it is
            // refused now: sent back, and the joiner told.
            // C3c-2-fix (F-L2) — nor over a door's TOP half: a top half stands
            // on a bottom half only (no free door tops up a column).
            if u.kind == Some(crate::use_edits::UseKind::DoorUpper)
                && u.explained()
                && !crate::use_edits::below_holds_a_door_bottom(&self.server.world, bc)
            {
                self.send_back_refused_edit(bc, budget);
                self.refuse_use(i, bc, u.tag.kind, crate::item_actions::ItemNote::None);
                return;
            }
            // Tier 3 S3 (T §6.2) — a free log yields no Rubber to anyone: a tap on a free cell is refused
            // before the world half and the settlement, so the copy's product is never made and the
            // believed path for an unfit product never runs. The joiner predicted the tap (its world
            // holds no free bits) and undoes it from its own record when the refusal arrives.
            if u.kind == Some(crate::use_edits::UseKind::TapRubber)
                && u.explained()
                && self.server.world.is_free_cell(bc.x, bc.y, bc.z)
            {
                self.send_back_refused_edit(bc, budget);
                self.refuse_use(i, bc, u.tag.kind, crate::item_actions::ItemNote::None);
                return;
            }
        }
        if let Some(u) = joiner_use.as_ref().filter(|u| u.judged.keeps_server_cell) {
            // C3c-1-fix (L-1) — a crop accelerator (or bone meal on grass)
            // the server's crop already stands at or past: the server's cell
            // is left as it is (applying it would set the crop back) and the
            // joiner gets it through the block diff it is already sent. Not a
            // refusal (no notice, no send-back, no undo): the cost settles on
            // the copy as it did on the client, tallied as drift.
            log::debug!(
                "Slot {i}'s {} at ({}, {}, {}) is behind the server's crop: its cell is kept",
                u.kind.map_or("use", |k| k.label()),
                bc.x,
                bc.y,
                bc.z,
            );
            if let Some(u) = joiner_use {
                self.settle_joiner_use(i, bc, u);
            }
            return;
        }
        // C1 — what a server-simulated player's edit is to
        // its inventory (`joiner_inventory`): a break it
        // mined, a plain placement, or neither. A break's
        // yield is read now, before the block leaves the
        // world (`break_drops`).
        let mined = tag.as_ref().and_then(|t| t.mined());
        let as_use = joiner_use.as_ref().is_some_and(JoinerUse::explained);
        let joiner_edit = (remote && !as_use).then(|| {
            if edit_hand.is_placement()
                && tag.is_none()
                && old_block != bc.new_block
                && !self.server.play_mode.is_creative()
                && crate::joiner_inventory::Hand::from_wire(hand.0, hand.1, &self.server.registry)
                    == crate::joiner_inventory::Hand::Places(bc.new_block)
            {
                crate::joiner_inventory::JoinerEdit::Place
            } else {
                self.classify_joiner_edit(bc, old_block, mined, hand)
            }
        });
        let break_yield = match joiner_edit {
            Some(crate::joiner_inventory::JoinerEdit::Break { tool }) => {
                self.joiner_break_yield(bc, old_block, tool)
            }
            _ => None,
        };
        let judged_use = joiner_use.as_ref().and_then(|u| u.kind.map(|k| (k, u.judged.verdict)));
        // Tier 3 S2 (T §7.2, review of B4a) — the settlement's own decision, made before the world half
        // so it can say whether the edit earns a deed: a paid placement (the placement check took an
        // item from the copy's hand) or a planting the copy paid for (a sowing, a papyrus reed, a hung
        // print, a door's top half). Nothing else makes a row or fills a seen set: an untagged write,
        // bone meal, a bucket's emptying, a block the copy did not hold. Neither settlement reads the
        // world, so the order against the world half changes nothing else.
        //
        // Tier 3 S3 (T §6.2) — the placement's free decision is made once, here, before the settlement's
        // check and the world half read it. C5: it is the claim the edit carried, found free by the server
        // (`judge_free_claim` above, which refused a stale one); a free placement takes nothing from the
        // copy (`check_placement(_hand)` with it true), sets the free bit and earns no deed.
        //
        // The one other source is a door's top half (review of C3, T §6.2): a Mirror `DoorUpper` that
        // reached here passed `below_holds_a_door_bottom`, and takes the free bit of the bottom
        // half's cell, so the two halves never differ (breaking the top then drops nothing, as the
        // bottom does). It is read from the validated bottom cell, before the top is written.
        let free = placement_free.expect("a refused claim returned above")
            || (joiner_use.as_ref().is_some_and(|u| u.kind == Some(crate::use_edits::UseKind::DoorUpper) && u.explained())
                && self.server.world.is_free_cell(bc.x, bc.y - 1, bc.z));
        let mut deed = false;
        if let Some(crate::joiner_inventory::JoinerEdit::Place) = joiner_edit {
            deed |= self.settle_joiner_placement(i, bc, slot, edit_hand.hand(), free);
        }
        if let Some(judged) = joiner_use {
            deed |= self.settle_joiner_use(i, bc, judged);
        }
        self.apply_edit_world(i, bc, old_block, remote, break_yield.is_some(), judged_use, deed, free);
        if let Some(edit) = joiner_edit {
            self.settle_joiner_edit(i, bc, slot, edit, break_yield);
        }
        self.finish_edit_world(i, bc, old_block, old_meta, remote, as_use);
        if placement_free == Ok(true) && old_block != bc.new_block {
            self.send_free_placement_note(i, bc.new_block);
        }
    }

    /// S11b G3a (items 2 and 4) — the bed of joiner `i`'s refused Mirror placement `bc` back to its client
    /// ([`Self::refund_placement`]).
    fn refund_refused_bed(&mut self, i: usize, bc: &protocol::BlockChange, tag: Option<&protocol::EditTag>, edit_hand: crate::edit_queue::Hand, slot: usize) {
        if crate::bed::is_bed(bc.new_block) {
            self.refund_placement(i, bc, tag, edit_hand, slot);
        }
    }

    /// The block of joiner `i`'s refused Mirror placement `bc` back to its client: a
    /// plain paid placement (its placement hand, no tag, not Creative, that block in that hand) is charged to the
    /// server's copy as the placement would have been (`settle_joiner_placement`) and handed back by an
    /// `InventoryGrant`, so the copy ends where it was and the client's predicted take is undone. A copy that
    /// does not hold the block (a modified client, drift) gets nothing back.
    fn refund_placement(&mut self, i: usize, bc: &protocol::BlockChange, tag: Option<&protocol::EditTag>, edit_hand: crate::edit_queue::Hand, slot: usize) {
        let hand = edit_hand.held();
        let paid = edit_hand.is_placement()
            && tag.is_none()
            && !self.server.play_mode.is_creative()
            && crate::joiner_inventory::Hand::from_wire(hand.0, hand.1, &self.server.registry) == crate::joiner_inventory::Hand::Places(bc.new_block);
        if paid && self.settle_joiner_placement(i, bc, slot, edit_hand.hand(), false) {
            self.grant_to_joiner(i, [crate::item::ItemStack { item: crate::item::Item::Block(bc.new_block), count: 1 }]);
        }
    }

    /// Tier 3 S3 (C5, T §11.3) — the free claim of one Mirror edit, judged before anything else about
    /// it: `Ok(true)` when the edit is a placement claimed free and the server finds the cell free
    /// (`places::free_here` on the server's own world, the one decision every seat makes), `Ok(false)`
    /// when it is paid (claimed paid, even where the cell is free: accepted as a paid placement), and
    /// `Err(EditRefusal::NotFree)` when it was claimed free and the server finds it is not (a slipped
    /// Place, a block outside every class, a modified client): never converted to paid.
    ///
    /// The claim is read only for a PLACEMENT, by the edit's shape: from a server-simulated joiner, with
    /// no use tag the server explains, no mined break and a block that is not air. A `true` on a break
    /// or a use is ignored (decision 2): it earns nothing and is never refused.
    pub(crate) fn judge_free_claim(
        &self,
        bc: &protocol::BlockChange,
        claim: bool,
        remote: bool,
        tag: Option<&protocol::EditTag>,
        hand: (u8, u16),
    ) -> Result<bool, EditRefusal> {
        if !claim || !remote || bc.new_block == crate::block::AIR {
            return Ok(false);
        }
        let old = self.server.world.get_block(bc.x, bc.y, bc.z);
        // A use the server explains is a transformation, a planting or a door top: its own rules decide
        // (the door top takes its bottom half's bit when it lands). One it does not explain is an ordinary
        // edit and is judged like one.
        if tag.and_then(|t| t.use_tag()).is_some_and(|t| self.judge_joiner_use(bc, old, t).explained()) {
            return Ok(false);
        }
        // A mined break is no placement.
        if matches!(self.classify_joiner_edit(bc, old, tag.and_then(|t| t.mined()), hand), crate::joiner_inventory::JoinerEdit::Break { .. }) {
            return Ok(false);
        }
        if crate::places::free_here(&self.server.world, (bc.x, bc.y, bc.z), bc.new_block) {
            Ok(true)
        } else {
            Err(EditRefusal::NotFree)
        }
    }

    /// C3d run 6 — the world half of an accepted edit that precedes its
    /// inventory settlement: a broken container spills, an orphaned economy
    /// entity and a released plot go, the block lands and (for a joiner) its
    /// placed flag is set — every fill player-placed, a yielded break natural
    /// again. Shared by the Mirror path (`process_one_edit`) and Strict
    /// (`strict_edit`), never a second copy.
    ///
    /// Tier 3 S2 (T §7.2, review of B4a) — `deed` is the accepted settlement's decision that this edit
    /// placed a paid block or planted (a Mirror placement the copy's hand paid for, a use the copy paid
    /// for, any Strict placement): only then does a joiner's placement reach `note_author`. The block
    /// is authored whatever it says (today's authorship), but an edit that paid for nothing makes no
    /// row and adds nothing to a seen set.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply_edit_world(&mut self, i: usize, bc: &protocol::BlockChange, old_block: crate::block::BlockId, remote: bool, yielded: bool, judged_use: Option<(crate::use_edits::UseKind, crate::use_edits::Verdict)>, deed: bool, free: bool) {
        self.spill_container_on_change(
            (bc.x, bc.y, bc.z),
            old_block,
            bc.new_block,
            remote,
        );
        // …and an economy block (vendor, tip jar, auction)
        // broken out from under its entity leaves no
        // orphan either — what a receiving client's
        // `World::apply_remote_block_change` does. On a
        // lent world this IS the host's entity.
        self.server.world.drop_orphaned_family_entity(
            (bc.x, bc.y, bc.z),
            old_block,
            bc.new_block,
        );
        // The validator only lets a plot marker's owner
        // break it — breaking it releases the claim.
        if old_block == crate::block::PLOT_MARKER
            && bc.new_block != crate::block::PLOT_MARKER
        {
            self.server.world.release_plot((bc.x, bc.y, bc.z));
        }
        // Tier 3 S2 (T §7.2, §6.2) — a transformation the server's own judge agrees with
        // (`use_edits::keeps_author`) is no clearing and no placement: it calls neither
        // `note_cleared` nor `note_author`, whoever makes it. Any other edit that changes the cell is
        // a real replacement, and an identified player's (a standing key) is noted just before it:
        // another player's seen set marks the cell kept, the guest's own takes it out.
        let transformed = (yielded && crate::growth::keeps_root(old_block, bc.new_block))
            || judged_use.is_some_and(|(kind, verdict)| crate::use_edits::keeps_author(kind, verdict, old_block, bc.new_block));
        if remote && old_block != bc.new_block && !transformed
            && let Some(key) = self.joiner_standing_key(i)
        {
            crate::places::standing::note_cleared(&mut self.server.world, (bc.x, bc.y, bc.z), &key);
        }
        // Playtest 12-01 (P3) — read before the foot lands: is this a joiner's bed foot whose
        // head the server derives?
        // S11b G3a (item 5) — and a `--no-lend` host's own seat's: its bed is one edit here too.
        let bed_head = if remote || self.mirrors_host_plots() { self.derived_bed_head(bc, old_block) } else { None };
        // A joiner's Keystone into a Great Work's socket, judged on the world as it stands (the same judge let the edit
        // through `validate_block_edit_as` a moment ago); its setter is recorded right after the block lands.
        let keystone = if remote { self.joined_keystone(i, bc).and_then(Result::ok) } else { None };
        // Tier 3 S9-6 — a joiner's bone meal or fertiliser on a crop is growth: through the garden's hook (a crop ripened
        // in a Great Work's ring counts). Every other edit is a plain write.
        if transformed && judged_use.is_some_and(|(kind, _)| kind == crate::use_edits::UseKind::GrowCrop) {
            crate::works::garden::grow_crop(&mut self.server.world, (bc.x, bc.y, bc.z), bc.new_block, self.server.tick_counter);
        } else {
            self.server.world.set_block(bc.x, bc.y, bc.z, bc.new_block);
        }
        if let Some(judged) = &keystone {
            crate::works::sockets::commit_setter(&mut self.server.world, judged);
        }
        // pt1124 review 12 — a lent world is the host's drawn world: a joiner's
        // torch (placed or broken) relights it, and the host redraws the
        // sections round it (`take_lent_stamp_cells`), not only the cell's own.
        if remote
            && self.server.lent
            && crate::lighting::relight_received_change(&mut self.server.world, (bc.x, bc.y, bc.z), old_block, bc.new_block, &self.server.registry)
        {
            self.server.lent_stamp_cells.push((bc.x, bc.y, bc.z));
        }
        // FU1 (C1 verify N1) — only when the block really
        // changed: an edit that leaves it as it was (a
        // meta-only toggle, or a modified client
        // "replacing" natural deepslate with itself) puts
        // nothing into the cell, so a natural cell stays
        // natural (its Satori roll stands).
        if remote && old_block != bc.new_block {
            // C1 (review MEDIUM-1) — every block a joiner
            // puts into a cell is player-placed, whatever
            // the edit was classified as (a plain
            // placement, a tool claimed in hand, a fill
            // carrying a `mined` tag, creative), as the
            // client's own placements always are: re-mining
            // it yields no Satori (Spec 06 §2.2). A break
            // the server yielded leaves the cell natural
            // again (AIR, or a harvested crop's tilled
            // soil), as single-player's break arm does.
            //
            // Tier 3 S2 (T §6.2) — except a transformation the server's own judge agrees with
            // (`UseKind::transforms_in_place`, verdict `Legal` or `Drift`): it changes the block
            // in its cell without removing it, so it is no placement. The cell keeps its placed
            // bit and its author, and the tapper or the one with the bone meal does not become
            // them; `set_block` above touches neither. Any other verdict (a modified client's
            // `Impossible` tag on air turning into a tapped log) is placed and authored below.
            // S3 adds the free bit to what it keeps. `note_cleared` (above) and `note_author` (below)
            // are skipped for a transformation at the same place (`transformed`, read before `set_block`).
            if !transformed {
                let placed = bc.new_block != crate::block::AIR && !yielded;
                self.server.world.set_placed(bc.x, bc.y, bc.z, placed);
                // Living world S2 — and who placed it: the joiner's verified npub (a
                // guest is anonymous). A clear above already dropped the author.
                if placed {
                    let author = self.joiner_author_key(i);
                    self.server.world.record_author(bc.x, bc.y, bc.z, author.as_ref());
                    // Tier 3 S3 (T §6.2) — the free bit, set right after the placed bit and the author
                    // (the joiner site of the free-placement writer); a paid placement clears any stale one.
                    if free {
                        self.server.world.set_free_cell(bc.x, bc.y, bc.z);
                    } else {
                        self.server.world.clear_free_cell(bc.x, bc.y, bc.z);
                    }
                    // Tier 3 S2 (T §7.2) — the guest's pending row and seen set, with the roster name
                    // now (a joiner with no verified key has no standing and makes no row). A free
                    // placement makes none (S3).
                    if deed && let Some(key) = author.as_ref() {
                        let name = self.server.players[i].display_name.clone();
                        crate::places::standing::note_author(&mut self.server.world, (bc.x, bc.y, bc.z), key, &name, free);
                    }
                    // Tier 3 S9-4 — a joiner's hand-laid Build cell of a Great Work's stage counts for its verified
                    // persona (`laid`); a joiner never binds the home credit, and a keyless one counts for nobody.
                    if !self.server.world.works_cells.is_empty()
                        && let Some(key) = crate::works::keys::joiner(self.server.players.get(i).and_then(|sp| sp.verified_pubkey))
                    {
                        crate::works::build::note_laid(&mut self.server.world, (bc.x, bc.y, bc.z), bc.new_block, &key, false, None);
                    }
                    // Tier 3 S9-6 — a joiner's planting in a Great Work's garden ring records its verified persona as the
                    // planter (a keyless joiner's records nobody; growth later takes the entry, never a seat).
                    if !self.server.world.works_cells.garden.is_empty()
                        && let Some(key) = crate::works::keys::joiner(self.server.players.get(i).and_then(|sp| sp.verified_pubkey))
                    {
                        crate::works::garden::note_planted(&mut self.server.world, (bc.x, bc.y, bc.z), bc.new_block, &key, false, None, self.server.tick_counter);
                    }
                }
            }
            // Tier 3 S1 — a Hearth a joiner placed founds, restores or becomes a village's
            // hearth, as `validate_block_edit` judged it a moment ago on this same table
            // (the same function, `places_edit::judge`); the founder is its standing key.
            // A Hearth it broke already took its Place with it (`World::set_block`).
            // (A `--no-lend` host's joiner never gets here with a Hearth: refused above.)
            if bc.new_block == crate::block::HEARTH && !self.mirrors_host_plots() {
                let key = self.joiner_standing_key(i);
                let cell = (bc.x, bc.y, bc.z);
                let creative = self.hearth_creative();
                if let Ok(edit) = crate::places_edit::judge(&self.server.world, cell, old_block, bc.new_block, key.as_ref(), creative) {
                    crate::places_edit::apply(&mut self.server.world, edit, cell, key.as_ref(), creative);
                }
            }
            // Living world Tier 2 S5 — a verified joiner's Plot Marker claims a
            // Plot in its npub's name (the validator has already refused one
            // that overlaps another's); a guest's stays a plain block. Breaking
            // the marker releases the claim (above).
            //
            // BRIDGE: a `--no-lend` host's server copy has its Plots overwritten
            // by the host's every tick (`mirror_host_world_state`), which would
            // wipe this claim a tick later while the joiner believed it held
            // it, so there a joiner's marker claims nothing, like a guest's —
            // delete with `--no-lend`.
            if bc.new_block == crate::block::PLOT_MARKER
                && !self.mirrors_host_plots()
                && let Some(npub) = verified_npub(self.server.players[i].verified_pubkey)
            {
                crate::plot::register_claim(
                    &mut self.server.world.plots,
                    crate::plot::PlotOwner::Npub(npub),
                    bc.x,
                    bc.y,
                    bc.z,
                );
            }
        }
        // Playtest 12-01 (P3) — a joiner's bed foot landed: the server writes its head (judged with
        // the foot in `validate_block_edit_as`) as the same joiner's placement, with the foot's
        // free bit and deed, as a door's top half takes its bottom's, and finishes it (its meta,
        // neighbours, broadcast) at once. A head never derives another (its meta is no foot's).
        if let Some(head) = bed_head.filter(|h| self.server.world.get_block(h[0], h[1], h[2]) == crate::block::AIR) {
            let head_bc = Self::bed_head_change(bc, head);
            self.apply_edit_world(i, &head_bc, crate::block::AIR, remote, false, None, deed, free);
            self.finish_edit_world(i, &head_bc, crate::block::AIR, 0, remote, false);
        }
    }

    /// Playtest 12-01 (P3) — the head a joiner's bed edit `bc` over `current` makes the server
    /// derive: a BED placed (over anything but a bed) with a two-cell FOOT meta (`bed::placed_head`).
    /// `None` for every other edit, a single (part-less) bed, and a head half sent on its own.
    pub(super) fn derived_bed_head(&self, bc: &protocol::BlockChange, current: crate::block::BlockId) -> Option<[i32; 3]> {
        (crate::bed::is_bed(bc.new_block) && !crate::bed::is_bed(current))
            .then(|| crate::bed::placed_head([bc.x, bc.y, bc.z], bc.meta))
            .flatten()
    }

    /// The head half's change for the bed foot `foot`.
    fn bed_head_change(foot: &protocol::BlockChange, head: [i32; 3]) -> protocol::BlockChange {
        let f = crate::meta::facing(foot.meta);
        protocol::BlockChange { x: head[0], y: head[1], z: head[2], new_block: foot.new_block, meta: crate::bed::head_meta(f) }
    }

    /// C3d run 6 — the rest of an accepted edit's world half, after its
    /// inventory settled: leaf decay, fluids, meta, power, neighbours, the
    /// broadcast, a door's pair, a campfire, a used block's spill and
    /// attachments. Shared by Mirror and Strict.
    pub(super) fn finish_edit_world(&mut self, i: usize, bc: &protocol::BlockChange, old_block: crate::block::BlockId, old_meta: u8, remote: bool, as_use: bool) {
        // Living world S5 — a dedicated server's Tally: an edit that landed
        // (counted here, after every refusal, so a refused one never counts).
        if remote && self.server.measures_bloom() {
            self.server.tally.note_edit(old_block, bc.new_block);
        }
        // T1-3 — a log broken by a REMOTE player queues its
        // leaves for the server's leaf-decay pass (the
        // client break arms' `on_log_broken`, server side),
        // on EVERY host kind: a joiner's client runs no
        // decay of its own (that rolled a second set of
        // saplings), so the server is the only one who can.
        // Gated on `remote`, NOT `simulates_block_machines`:
        // a LAN host's own (local) breaks stay with the host
        // client's decay, so feeding them here too would
        // roll every sapling twice.
        if remote
            && crate::block::is_any_log_block(old_block)
            && !crate::block::is_any_log_block(bc.new_block)
        {
            self.server.leaf_decay.on_log_broken(
                bc.x,
                bc.y,
                bc.z,
                &self.server.world,
            );
        }
        // Keep both fluid systems' source bookkeeping in step
        // with the edit (placed water/lava becomes a source,
        // dug fluid drops its source, an opened gap wakes a
        // neighbour) — same as the client's inline handling.
        crate::fluids::notify_block_edit(
            &mut self.server.water,
            &mut self.server.lava,
            &self.server.world,
            bc.x,
            bc.y,
            bc.z,
            old_block,
            bc.new_block,
        );
        // The wire carries a metadata byte for exactly this
        // reason — facing, lever latch, gate op, rail state.
        // Dropping it left every directional block a joiner
        // placed facing north on the host, so a Logic Gate
        // drove the wrong cell and a Mirror bounced the wrong
        // way in the world the SERVER simulates.
        let cell = (bc.x, bc.y, bc.z);
        self.server.world.set_meta(cell, bc.meta);
        // Spec 48 (Electricity) — register (or drop) the
        // PowerDevice behind a joiner's placement, mirroring
        // the client's own place/break arms via the shared
        // kind table. Without it the host's authoritative
        // power sim saw a lever with nothing behind it —
        // nothing sourced, nothing lit, and a broken source
        // lived on as a ghost that powered the run forever.
        // Keyed on the KIND changing, so a lit↔unlit twin
        // swap (generator, lamp, wheel, mill) leaves the
        // device — and its fuel and charge — alone.
        let old_kind = crate::power::device_kind_for_block(old_block);
        let new_kind = crate::power::device_kind_for_block(bc.new_block);
        if old_kind != new_kind {
            self.server.world.block_entities.remove(&cell);
            if let Some(kind) = new_kind {
                self.server.world.insert_power_device(
                    cell,
                    crate::power::PowerDeviceData::new(
                        kind,
                        crate::meta::facing(bc.meta),
                    ),
                );
            }
        }
        // Tier 3 S3 (T §5.6) — a Works block's machine record follows its device, keyed on a change
        // of Works kind: a same-kind re-place keeps both. The record is authority state, so only the
        // authority's own world (this one) keeps it.
        crate::places::works::follow_block(&mut self.server.world, cell, old_block, bc.new_block);
        // …and because that rebuild is keyed on the KIND,
        // a same-kind meta-only change — which is exactly
        // what a lever flip looks like on the wire, LEVER
        // to LEVER with the state bit moved — left the
        // SERVER's device latched the old way. The
        // authoritative sim then disagreed with the host
        // about every switch the host threw. Same fold as
        // the client apply path does.
        crate::power::sync_device_from_meta(
            &mut self.server.world,
            cell,
            bc.meta,
        );
        // Spec 48 §2.3 — EVERY edit nudges the six
        // neighbours: a plain block can still change a
        // network (block a Beam Sensor's beam, support a
        // Pressure Plate). Power cells seed themselves too.
        if crate::block::is_power_block(bc.new_block)
            || crate::block::is_power_block(old_block)
        {
            self.server.world.mark_dirty(cell);
        }
        self.server.world.notify_neighbours(cell);
        self.pending_block_changes.push(bc.clone());
        // D1 — a joiner's edit landed in the host's own
        // world: its client must remesh the cell.
        if self.lends_host_world() {
            self.lent_edit_cells.push(cell);
        }
        // Joined break packets name the selected half only. Derive the
        // matching half once; another mined tag then finds AIR and yields nothing.
        // Playtest 12-01 (P3) — a bed's two halves too (`two_cell`).
        // S11b G3a (item 5) — a `--no-lend` host's own bed break too (its client sends both cells; the
        // second then finds AIR), so this server never keeps one half of a bed the host broke. Its doors
        // keep their two edits (BRIDGE: `--no-lend`).
        let host_bed_break = !remote && self.mirrors_host_plots() && crate::bed::is_bed(old_block);
        if (remote || host_bed_break) && crate::two_cell::replaces_pair(old_block, bc.new_block) {
            self.clear_pair(i, cell, old_block, old_meta);
        }
        // FU3 (FU1 verify N3) — a joiner's campfire edit: the server runs the
        // campfire rule itself, so the joiner sends the one edit, not the
        // pillar behind it. Gated on `remote` like the container spill: a
        // host's own edits carry their smoke already.
        if remote {
            self.derive_campfire_edit(cell, old_block, bc.new_block);
            self.spill_used_block(cell, old_block, bc.new_block);
            self.settle_edit_attachments(cell, old_block, bc.new_block, as_use);
        }
    }

    /// C3c-3b — what a joiner's accepted edit `old → new` at `cell` does to
    /// the face attachments there, in the SERVER's world (the joined client
    /// leaves its copy alone and is streamed the result), as the client's
    /// own arms do to theirs:
    /// - a break (`new` is AIR, not a use): every attachment is recovered
    ///   once by the shared rule (`blueprint_attach::take_recoverable_attachments`)
    ///   and spilled as real ground items at the cell, where everyone sees
    ///   them — a laid Blueprint as a ground Plan with the server's real body
    ///   (a joiner can't pick a Plan up; a host can);
    /// - a use that clears the cell (the Eraser on a paper tile): removed,
    ///   nothing recovered;
    /// - a block put where none stood (AIR, water): any orphan removed,
    ///   nothing recovered (single-player's defensive clear on placement).
    ///
    /// Anything else (a block changed in place) leaves them, as the client's
    /// own arms do.
    fn settle_edit_attachments(&mut self, cell: (i32, i32, i32), old: crate::block::BlockId, new: crate::block::BlockId, as_use: bool) {
        if old == new {
            return;
        }
        if new == crate::block::AIR && !as_use {
            let at = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5, cell.2 as f32 + 0.5);
            let items = crate::blueprint_attach::take_recoverable_attachments(&mut self.server.world, cell);
            for (k, item) in items.into_iter().enumerate() {
                crate::entity::spawn_item(&mut self.server.ecs, at, crate::item::ItemStack { item, count: 1 }, 104_729 + k as u32 * 7919);
            }
        } else if new == crate::block::AIR || !self.server.registry.is_solid(old) {
            let _ = self.server.world.remove_face_attachments_at(cell);
        }
    }

    /// Restore a refused primary and its live authoritative door pair,
    /// spending the existing send-back credits for each cell separately.
    /// Playtest 12-01 (P3) — and a bed's: the live pair of a refused break, and the head cell a
    /// refused bed FOOT would have derived (the joiner predicted it from its own world).
    fn send_back_refused_edit(&mut self, bc: &protocol::BlockChange, budget: &mut EditTickBudget) {
        self.send_back_authoritative_block(bc, budget);
        let current = self.server.world.get_block(bc.x, bc.y, bc.z);
        let mut others = Vec::with_capacity(2);
        // S11b G3a (item 2) — over a bed half the edit's own predicted head (the client drew it from its
        // stale world) and the standing bed's other half both come back.
        if crate::two_cell::replaces_pair(current, bc.new_block) || (crate::bed::is_bed(current) && crate::bed::is_bed(bc.new_block)) {
            others.extend(self.live_pair([bc.x, bc.y, bc.z]));
        }
        if crate::bed::is_bed(bc.new_block) {
            others.extend(crate::bed::placed_head([bc.x, bc.y, bc.z], bc.meta).filter(|h| !others.contains(h)));
        }
        for c in others {
            let pair = protocol::BlockChange { x: c[0], y: c[1], z: c[2], new_block: crate::block::AIR, meta: 0 };
            self.send_back_authoritative_block(&pair, budget);
        }
    }

    /// Remove the live matching half of the two-cell block (a door, a bed) that stood at the cell
    /// as `old_block` / `old_meta`, and recover its attachments once (`two_cell::companion_of`).
    fn clear_pair(&mut self, i: usize, (x, y, z): (i32, i32, i32), old_block: crate::block::BlockId, old_meta: u8) {
        let Some(p) = crate::two_cell::companion_of(&self.server.world, [x, y, z], old_block, old_meta) else { return };
        let pair = (p[0], p[1], p[2]);
        let pair_block = self.server.world.get_block(pair.0, pair.1, pair.2);
        // Tier 3 S2 (T §7.2) — the derived removal of the other half is the accepted actor's clearing
        // too: noted before the half goes, so a member tearing down a guest's door keeps both halves
        // counting (Mirror, Strict). The primary's was noted in `apply_edit_world`.
        // A `--no-lend` host's own seat (S11b G3a, item 5) keeps its own bookkeeping on its client, as for
        // every edit it makes; a joiner's is the server's.
        let joiner = self.server.players.get(i).is_some_and(|sp| sp.server_simulated);
        if joiner && let Some(key) = self.joiner_standing_key(i) {
            crate::places::standing::note_cleared(&mut self.server.world, pair, &key);
        }
        // The paired half has the same attachment recovery as the primary.
        if joiner {
            self.settle_edit_attachments(pair, pair_block, crate::block::AIR, false);
        }
        let world = &mut self.server.world;
        world.set_block(pair.0, pair.1, pair.2, crate::block::AIR);
        world.set_meta(pair, 0);
        world.set_placed(pair.0, pair.1, pair.2, false);
        world.notify_neighbours(pair);
        crate::fluids::notify_block_edit(
            &mut self.server.water,
            &mut self.server.lava,
            &self.server.world,
            pair.0,
            pair.1,
            pair.2,
            pair_block,
            crate::block::AIR,
        );
        self.pending_block_changes.push(protocol::BlockChange { x: pair.0, y: pair.1, z: pair.2, new_block: crate::block::AIR, meta: 0 });
        if self.lends_host_world() {
            self.lent_edit_cells.push(pair);
        }
    }

    /// C3b-2 — a joiner's accepted edit broke (or replaced) a composter,
    /// drying rack, item frame or hive at `cell`: what it held — the framed
    /// item (the frame's "take"), the rack's logs, the composter's input and
    /// output — spills into the world from the SERVER's state
    /// (`block_use::take_on_break`), where everyone sees it; the joined
    /// client spills nothing of its own view of it. Before C3b-2 nothing
    /// spilled here and the server's state stayed behind the broken block.
    /// C3b-2-fix (L6) — the rule every seat runs: a creative world discards a
    /// rack's logs, as single-player's creative break always has.
    fn spill_used_block(&mut self, cell: (i32, i32, i32), old: crate::block::BlockId, new: crate::block::BlockId) {
        let kind = crate::block_use::UseKind::of_block(old);
        if kind.is_none() || kind == crate::block_use::UseKind::of_block(new) {
            return;
        }
        let at = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5, cell.2 as f32 + 0.5);
        let creative = self.server.play_mode.is_creative();
        for (k, stack) in crate::block_use::take_on_break(&mut self.server.world, cell, old, creative).into_iter().enumerate() {
            crate::entity::spawn_item(&mut self.server.ecs, at, stack, k as u32 * 7349);
        }
    }

    /// FU3 (FU1 verify N3) — what a joiner's accepted edit `old → new` at
    /// `cell` does to a campfire there (`campfire::on_block_edit`, the rule a
    /// client's own break and light arms run): a broken fire's smoke cleared
    /// and what was cooking spilled into the world, a smoky fire's pillar
    /// raised when it is lit, a pillar cleared when it goes out — from the
    /// SERVER's campfire state, and broadcast to everyone (the joiner itself
    /// included: it no longer sends or predicts the pillar).
    fn derive_campfire_edit(&mut self, cell: (i32, i32, i32), old: crate::block::BlockId, new: crate::block::BlockId) {
        let edit = crate::campfire::on_block_edit(&mut self.server.world, cell, old, new);
        let at = glam::Vec3::new(cell.0 as f32 + 0.5, cell.1 as f32 + 0.5, cell.2 as f32 + 0.5);
        for (k, stack) in edit.spill.into_iter().enumerate() {
            crate::entity::spawn_item(&mut self.server.ecs, at, stack, k as u32 * 6529);
        }
        for ((x, y, z), new_block) in edit.smoke {
            self.pending_block_changes.push(protocol::BlockChange { x, y, z, new_block, meta: 0 });
            if self.lends_host_world() {
                self.lent_edit_cells.push((x, y, z));
            }
        }
    }

    /// C3c-1 — judge a joiner's use, read before its edit `bc` lands (`old` is
    /// the cell's block then): the use's kind and what it used, decoded from
    /// its tag, and the server's verdict on the outcome (`use_edits::judge`).
    fn judge_joiner_use(&self, bc: &protocol::BlockChange, old: crate::block::BlockId, tag: &protocol::UseTag) -> JoinerUse {
        let kind = crate::use_edits::UseKind::from_wire(tag.kind);
        let used = tag
            .used
            .as_ref()
            .and_then(|w| crate::inventory::stack_from_wire(w, &self.server.registry, crate::inventory::PlanDecode::Marker))
            .map(|s| s.item);
        let source = match old {
            crate::block::WATER => self.server.water.is_source(bc.x, bc.y, bc.z),
            crate::block::LAVA => self.server.lava.is_source(bc.x, bc.y, bc.z),
            _ => false,
        };
        let before = crate::use_edits::Before { old, source };
        let judged = kind.map_or_else(crate::use_edits::Judged::unknown_kind, |k| {
            crate::use_edits::judge(k, used.as_ref(), bc, before, &self.server.world)
        });
        JoinerUse { tag: tag.clone(), kind, used, judged }
    }

    /// C3c-1 — joiner `i`'s use `bc` is in the world: mirror it on the
    /// server's copy of its inventory by the use's rule
    /// (`use_edits::settle`: take what it used from the tag's slot first,
    /// wear its tool there, add its product with the client's `add_item`),
    /// and tally the verdict (`PossessionTally::use_mirrored` /
    /// `use_mismatch`, a mismatch logged once per kind per connection;
    /// log-only, the edit stands). A rubber tap stamps the SERVER's cooldown
    /// with the server's tick, so the log regrows on the server's world (a
    /// log still on cooldown keeps its stamp).
    ///
    /// C3c-1-fix (M-2) — the overflow is what the client said didn't fit its
    /// bag (`UseTag::unfit`): exactly that is spawned as a real ground item at
    /// the joiner's feet, thrown as its own (`window_events::spawn_unfit`);
    /// the copy added the rest, and what of that didn't fit the copy is only
    /// tallied (`use_copy_overflow`). An unfit spawn the copy can't
    /// corroborate (it couldn't pay the use's cost — empty at attach, or a
    /// modified client — or it had room for the product) is believed: charged
    /// 1 a unit to the joiner's believed bound (`window_ops::BelievedBucket`)
    /// and tallied (`use_unfit_believed`); past the bound nothing is spawned
    /// (`use_unfit_refused`). A creative joiner is unbounded, as its believed
    /// deposits are. BRIDGE: until InventorySync gives the copy what a joiner
    /// arrived with, an honest full-bag joiner just after attach pays a few
    /// units of the bound here — replace when the copy is the truth (C3d).
    /// (L-1) A tag that can't explain its edit was classified as an ordinary
    /// edit: tallied here only.
    ///
    /// Tier 3 S2 (T §7.2, review of B4a) — returns whether the use is a deed's: a planting the copy
    /// paid for (a sowing, a papyrus reed, a hung print, a door's top half, whose cost its bottom half
    /// paid), with a verdict the server's own judge agrees with (`Legal` or `Drift`). Bone meal, a
    /// bucket's emptying, salt, a tilling and the rest place no paid block and plant nothing.
    fn settle_joiner_use(&mut self, i: usize, bc: &protocol::BlockChange, joiner_use: JoinerUse) -> bool {
        use crate::use_edits::{Settled, UseKind, UseMiss, Verdict};
        let JoinerUse { tag, kind, used, judged } = joiner_use;
        let tick = self.server.tick_counter;
        let creative = self.server.play_mode.is_creative();
        let Some(sp) = self.server.players.get_mut(i) else { return false };
        let Some(kind) = kind else {
            // An unknown kind: a modified peer's (the version gate keeps a
            // newer one out). Counted, classified as an ordinary edit.
            sp.possession.use_mismatch = sp.possession.use_mismatch.saturating_add(1);
            log::debug!("{} sent a use of unknown kind {} — an ordinary edit, not mirrored", sp.display_name, tag.kind);
            return false;
        };
        let settled = if judged.verdict == Verdict::Unexplained {
            Settled { miss: Some(UseMiss::Unexplained), copy_overflow: 0, unfit: None, paid: false }
        } else {
            crate::use_edits::settle(&mut sp.inventory, &mut sp.offhand, kind, &tag, used.as_ref(), &judged)
        };
        let deed = settled.paid
            && matches!(judged.verdict, Verdict::Legal | Verdict::Drift)
            && matches!(kind, UseKind::Sow | UseKind::PlantPapyrus | UseKind::HangPrint | UseKind::DoorUpper);
        if sp.possession.note_use(kind, settled.miss) {
            let miss = settled.miss.map_or("", |m| m.label());
            log::info!(
                "use mirror (log-only): {}'s {} at ({}, {}, {}) from hotbar slot {} claimed {miss} — applied \
                 (further mismatches of this kind are counted, not logged)",
                sp.display_name,
                kind.label(),
                bc.x,
                bc.y,
                bc.z,
                tag.slot,
            );
        }
        if settled.copy_overflow > 0 {
            sp.possession.use_copy_overflow = sp.possession.use_copy_overflow.saturating_add(u32::from(settled.copy_overflow));
            log::debug!(
                "{}'s {}: {} of its product didn't fit the server's copy (the client holds it) — counted, not spawned",
                sp.display_name,
                kind.label(),
                settled.copy_overflow,
            );
        }
        if let Some(unfit) = settled.unfit
            && sp.is_in_world()
        {
            let n = u32::from(unfit.stack.count);
            let spawn = if unfit.corroborated {
                true
            } else if creative || sp.container_sent.believed.try_take(n, tick) {
                sp.possession.use_unfit_believed = sp.possession.use_unfit_believed.saturating_add(n);
                true
            } else {
                sp.possession.use_unfit_refused = sp.possession.use_unfit_refused.saturating_add(1);
                log::debug!(
                    "{}'s {}: an unfit product its server copy can't back, past the believed bound — not spawned",
                    sp.display_name,
                    kind.label(),
                );
                false
            };
            if spawn {
                let feet = sp.player.pos;
                crate::window_events::spawn_unfit(&mut self.server.ecs, feet, unfit.stack, i);
            }
        }
        if kind == crate::use_edits::UseKind::TapRubber && bc.new_block == crate::block::RUBBER_LOG_TAPPED {
            self.server.world.tapped_rubber_logs.entry((bc.x, bc.y, bc.z)).or_insert(tick);
        }
        // A door's top half costs nothing itself: it earns only when its bottom half was paid, and the
        // server knows that by one record, the bottom's own entry in this guest's seen set (it exists
        // only because a paid placement was seen there, since `note_author` runs only for those). A
        // top half on an unpaid bottom, or on another player's lone bottom, earns no deed.
        if deed && kind == crate::use_edits::UseKind::DoorUpper {
            let below = (bc.x, bc.y - 1, bc.z);
            return self
                .joiner_author_key(i)
                .is_some_and(|key| crate::places::standing::seen_unkept_by(&self.server.world, below, &key));
        }
        deed
    }

    /// C3c-1-fix (M-4) — joiner `i`'s use-tagged edit `bc` (a use of wire
    /// kind `kind`) was refused for `note`'s reason: queue the notice
    /// (`StateUpdatePacket::refused_uses`, sent in line after the tick's
    /// block changes, so after the edit's send-back) and count it
    /// (`use_edit_refused`). The server's copy is untouched and nothing is
    /// spawned for the use's `unfit`: it never happened here. The joiner
    /// undoes it from its own record (`use_edits::SentUses`).
    fn refuse_use(&mut self, i: usize, bc: &protocol::BlockChange, kind: u8, note: crate::item_actions::ItemNote) {
        let Some(sp) = self.server.players.get_mut(i) else { return };
        sp.possession.use_edit_refused = sp.possession.use_edit_refused.saturating_add(1);
        sp.refused_uses.push(protocol::RefusedUse { x: bc.x, y: bc.y, z: bc.z, kind, note: note.to_wire() });
    }

    /// C1 — what slot `i`'s accepted edit `old → bc.new_block` is to its
    /// inventory (`joiner_inventory::classify`): a break if it is one with its
    /// own `mined` tag (`tag`), else a plain placement by what its input says
    /// is in hand, else unchecked.
    ///
    /// FU1 — a tag is used up by its own edit (C1 verify N4): the break it
    /// yields, or an emptying of the cell that yields nothing (dug lava or
    /// fire). One tag, one edit, so it can never yield for another edit of the
    /// same cell (a later Eraser or bucket there, a re-mine), and the client
    /// sends one per mined edit, beside that edit (`RemoteClient::send_input`).
    /// FU4a (FU3 verify L2) — the pairing is made once, as the input is read
    /// (`edit_queue::EditGroup::new`), so the edit a tag was paired with
    /// spends it whatever happens to it (classified here, refused, dropped at
    /// the cap); it is never "the cell's oldest tag" at processing time. A
    /// fill is never paired, so a place-then-break of one cell in one input
    /// consumes the placement and yields the break; an edit whose tag doesn't
    /// make it a break (the server's copy of the cell disagreed) is classified
    /// as untagged.
    fn classify_joiner_edit(
        &self,
        bc: &protocol::BlockChange,
        old: crate::block::BlockId,
        tag: Option<&protocol::MinedBlock>,
        (held_kind, held_id): (u8, u16),
    ) -> crate::joiner_inventory::JoinerEdit {
        use crate::joiner_inventory::{classify, JoinerEdit};
        // BRIDGE: possession check — the hand (and a break's tool) is the
        // client's word until the shadow can be enforced (see
        // `validate_block_edit`). FU3 — the hand of the edit's own input
        // (`edit_queue::EditGroup`), not of a later one read since.
        let hand = crate::joiner_inventory::Hand::from_wire(held_kind, held_id, &self.server.registry);
        let creative = self.server.play_mode.is_creative();
        if let Some(tag) = tag {
            let edit = classify(old, bc.new_block, Some(tag), hand, creative);
            if matches!(edit, JoinerEdit::Break { .. }) {
                return edit;
            }
        }
        classify(old, bc.new_block, None, hand, creative)
    }

    /// C1 — the yield of a joiner's break of `old` at `bc` with `tool`: the
    /// rules single-player's break arm runs (`break_drops::break_yield`), on
    /// this server's world, clock and Proof-of-Play secret — so a rare drop is
    /// the WORLD's roll, never the joiner's. `None` when the edit doesn't
    /// leave what that break would (the joiner's copy of the cell disagreed
    /// with the server's: no yield, counted unchecked).
    fn joiner_break_yield(
        &self,
        bc: &protocol::BlockChange,
        old: crate::block::BlockId,
        tool: Option<crate::crafting::Tool>,
    ) -> Option<crate::break_drops::BreakYield> {
        let y = crate::break_drops::break_yield(
            &self.server.world,
            &self.server.registry,
            old,
            (bc.x, bc.y, bc.z),
            tool.as_ref(),
            self.server.tick_counter,
            &self.server.pop_keys(),
            // Tier 3 S3 (T §6.2) — a free block yields nothing, Mirror and Strict alike; read before
            // `apply_edit_world` writes the cell (its air write clears the bit).
            self.server.world.is_free_cell(bc.x, bc.y, bc.z),
        );
        (bc.new_block == crate::block::AIR || bc.new_block == y.replacement).then_some(y)
    }

    /// C1 — slot `i`'s accepted edit is in the world (its placed flag set:
    /// every fill player-placed, a yielded break natural again); settle it
    /// with the server's shadow of its inventory (`joiner_inventory`). A
    /// break exposes its deepslate neighbours (what the client's break arm
    /// does), and the yield goes to the shadow and to the client by
    /// `InventoryGrant`. A plain placement: the log-only possession
    /// check, consuming one from the shadow's held slot on a match. Anything
    /// else is counted unchecked.
    ///
    /// C3a-2b — `slot` is the hotbar slot of the input that carried the edit
    /// (`EditGroup::hotbar_slot`): a placement is charged to it and a break
    /// wears the tool in it, not whatever slot a later input scrolled to. A
    /// break the client mined with a tool wears that tool in the shadow
    /// (`joiner_inventory::wear_tool`, the client's `use_tool_at`) — a tool
    /// that wears out is gone from the shadow, as on the client; a slot that
    /// doesn't hold it is a `wear_mismatch`, log-only. The claimed tool still
    /// sets the drop tier (C3d flips that).
    ///
    /// Tier 3 S2 — a plain placement is settled before the world half, by
    /// [`Self::settle_joiner_placement`], which says whether it paid.
    fn settle_joiner_edit(
        &mut self,
        i: usize,
        bc: &protocol::BlockChange,
        slot: usize,
        edit: crate::joiner_inventory::JoinerEdit,
        break_yield: Option<crate::break_drops::BreakYield>,
    ) {
        use crate::joiner_inventory::JoinerEdit;
        let tick = self.server.tick_counter;
        // The client's break arm wears the tool it mined with whether or not
        // the server's copy of the cell agreed with the yield.
        if let JoinerEdit::Break { tool: Some(tool) } = &edit {
            let sp = &mut self.server.players[i];
            let check = crate::joiner_inventory::wear_tool(&mut sp.inventory, slot, tool);
            sp.possession.note_wear(check);
        }
        match (edit, break_yield) {
            (JoinerEdit::Break { .. }, Some(y)) => {
                let world = &mut self.server.world;
                crate::break_drops::mark_exposed_neighbours(world, bc.x, bc.y, bc.z, tick);
                self.server.players[i].possession.breaks += 1;
                self.grant_to_joiner(i, y.drops.into_iter().chain(y.gem));
            }
            // Settled before the world half (`settle_joiner_placement`).
            (JoinerEdit::Place, _) => {}
            _ => self.server.players[i].possession.unchecked += 1,
        }
    }

    /// C1 — a joiner's plain placement `bc` of slot `i`: the log-only possession check against the
    /// shadow's held slot (or off-hand, v101), consuming one from it on a match. Returns whether the
    /// check took an item, that is whether the placement was paid for (Tier 3 S2, T §7.2: only a paid
    /// placement can earn a deed). A mismatch is logged and accepted as ever, and pays nothing.
    fn settle_joiner_placement(&mut self, i: usize, bc: &protocol::BlockChange, slot: usize, use_hand: crate::hands::Hand, free: bool) -> bool {
        use crate::joiner_inventory::PlaceCheck;
        let tick = self.server.tick_counter;
        let sp = &mut self.server.players[i];
        // v101 — an off-hand placement is checked against, and
        // paid from, the copy's off-hand (log-only, as the main hand).
        match crate::joiner_inventory::check_placement_hand(&mut sp.inventory, &mut sp.offhand, use_hand, slot, bc.new_block, free) {
            PlaceCheck::Matched => {
                sp.possession.matched += 1;
                !free
            }
            PlaceCheck::Mismatched { held } => {
                let due = sp.possession.note_mismatch(tick);
                let registry = &self.server.registry;
                let held = held.map_or("nothing placeable", |b| registry.get(b).name);
                log::log!(
                    crate::joiner_inventory::mismatch_log_level(due),
                    "possession check (log-only): {} placed {} from {}; \
                     the server's copy of that slot holds {held}{} — accepted",
                    sp.display_name,
                    registry.get(bc.new_block).name,
                    match use_hand {
                        crate::hands::Hand::Main => format!("hotbar slot {slot}"),
                        crate::hands::Hand::Off => "the off-hand".to_string(),
                    },
                    held_back_note(due),
                );
                false
            }
        }
    }

    /// C1 — what the server gives joiner `i` (a break's yield, an
    /// interaction's products, C3a-fix-1 a pickup): into its shadow of the
    /// joiner's inventory, and to the joiner by `InventoryGrant`. C2b-fix
    /// (verify M1) — the client is always sent the WHOLE stack, whatever fits
    /// the shadow: the shadow fills by drift in ordinary play (container
    /// deposits, worn-out tools, armour put on, consumes), so a "full" shadow
    /// must not cost the joiner an item. What the shadow can't hold is
    /// tallied as `grant_overflow`. Plans have no wire form and are never
    /// granted.
    ///
    /// C3a-fix-1 — each stack is a window event (`window_events`), numbered
    /// on its packet and added to the shadow only once the client says it
    /// added it too, so both sides add it to the same layout. D-M2 — what
    /// the CLIENT can't hold it reports (`ItemAction::GrantUnfit`), and the
    /// server spawns that as a real ground item ([`Self::return_joiner_unfit`]):
    /// the client spills nothing of its own, so nothing a full joiner walks
    /// over vanishes into a private copy.
    // BRIDGE: the whole stack is granted whatever the shadow holds — replace
    // when C3d makes the server inventory the truth (then only what fits the
    // server's window is taken).
    pub(crate) fn grant_to_joiner(&mut self, i: usize, stacks: impl IntoIterator<Item = crate::item::ItemStack>) {
        if !self.handshake_done.get(i).copied().unwrap_or(false) || self.disconnected.get(i).copied().unwrap_or(true) {
            return;
        }
        let now = self.server.tick_counter;
        for stack in stacks {
            if stack.count == 0 || matches!(stack.item, crate::item::Item::Plan(_)) {
                continue;
            }
            let Some(sp) = self.server.players.get_mut(i) else { return };
            if !sp.server_simulated {
                continue;
            }
            let seq = crate::window_events::queue(sp, crate::window_events::WindowEvent::Grant(stack.clone()), now);
            if let Some(pkt) = grant_packet(&stack, seq) {
                self.send_to_joined_slot(i, &pkt);
            }
            self.flush_retired_overflow(i);
        }
    }

    /// The host's authority over a block edit from slot `i` (audit 2026-09-27,
    /// "Host applies joiner-supplied block edits … with no mode, inventory,
    /// ownership or play-mode check"). Every client edit passes here before it
    /// touches the world:
    ///
    /// - well-formed: a registry-known block, never bedrock, inside the world's
    ///   height, in a loaded column, not replacing bedrock;
    /// - within reach of the position the SERVER holds for the player
    ///   ([`block_change_within_reach`]);
    ///
    /// and, for a remote (server-simulated) player — local seats are gated by
    /// the host's own client, which runs these same rules —
    ///
    /// - the world's play mode allows editing (Adventure / Spectator don't; the
    ///   server keeps one mode per world, which is the joiner's mode);
    /// - an economy block (vendor, tip jar, auction, plot marker, market bell)
    ///   may only be touched by the npub that owns it ([`economy_owner_allows`]);
    /// - the cell is not inside a plot the joiner doesn't own (Spec 36's rule —
    ///   creative bypasses — with a remote joiner owning a plot only through a
    ///   matching `PlotOwner::Npub`).
    ///
    /// BRIDGE: possession check — a place of an item the joiner doesn't hold
    /// is NOT refused. Since C1 the server keeps a SHADOW of a remote
    /// player's inventory (`ServerPlayer.inventory`, `joiner_inventory`) and
    /// checks each plain block placement against its held slot, but LOG-ONLY
    /// (`PossessionTally`): the shadow doesn't yet see chests, slot moves or
    /// what the joiner arrived with (C2b mirrors crafting), so refusing would refuse
    /// legitimate placements. Make it refuse (and send the block back) when
    /// the remaining gains reach the server (inventory authority merges 2-3,
    /// the `ServerPlayer` vs `PlayerSlot` debt in CLAUDE.md).
    pub(crate) fn validate_block_edit(
        &self,
        i: usize,
        bc: &protocol::BlockChange,
        held: (u8, u16),
        slot: usize,
    ) -> Result<(), EditRefusal> {
        self.validate_block_edit_as(i, bc, held, slot, false)
    }

    /// [`Self::validate_block_edit`] for an edit that may be a transformation of its cell
    /// (`transform`: the server's judge explains it as one, `kept_by_a_transformation`; the guest
    /// rule does not refuse it, T §7.5). Only Mirror's use-tagged edits pass `true`.
    pub(crate) fn validate_block_edit_as(
        &self,
        i: usize,
        bc: &protocol::BlockChange,
        (held_kind, held_id): (u8, u16),
        slot: usize,
        transform: bool,
    ) -> Result<(), EditRefusal> {
        let Some(sp) = self.server.players.get(i) else {
            return Err(EditRefusal::Malformed);
        };
        if !self.server.registry.is_known(bc.new_block) || bc.new_block == crate::block::BEDROCK {
            return Err(EditRefusal::Malformed);
        }
        let cs = crate::chunk::CHUNK_SIZE as i32;
        if bc.y < 0 || bc.y >= crate::world::WORLD_HEIGHT {
            return Err(EditRefusal::OutOfWorld);
        }
        if !self
            .server
            .loaded_columns
            .contains(&(bc.x.div_euclid(cs), bc.z.div_euclid(cs)))
        {
            return Err(EditRefusal::Unloaded);
        }
        let current = self.server.world.get_block(bc.x, bc.y, bc.z);
        // pt1124 — generated bedrock holds; placed bedrock breaks in Creative.
        if crate::block::unbreakable(current, self.server.is_creative, self.server.world.is_placed(bc.x, bc.y, bc.z)) {
            return Err(EditRefusal::Protected);
        }
        let eye = sp.player.eye_pos();
        let dx = bc.x as f32 + 0.5 - eye.x;
        let dy = bc.y as f32 + 0.5 - eye.y;
        let dz = bc.z as f32 + 0.5 - eye.z;
        // C3d run 10 (run-9b review MEDIUM-2) — a joiner's Reach Claw counts
        // when the server's own copy of the edit's hotbar `slot` holds it, in
        // both modes, never on its input's word; a local slot's hand stays
        // trusted (position-trust, the same process as the host).
        let (reach_kind, reach_id) = if sp.server_simulated {
            sp.inventory.slot(slot).map_or(protocol::ItemRef::Empty.to_wire(), |s| crate::inventory::item_to_ref(&s.item).to_wire())
        } else {
            (held_kind, held_id)
        };
        // `false`: the item is the server's own copy's or a trusted local hand.
        if !block_change_within_reach(dx * dx + dy * dy + dz * dz, reach_kind, reach_id, false) {
            return Err(EditRefusal::Reach);
        }
        // Living world S3 (review M2) — a Feast Marker is a record of a feast
        // that was held: only `feast::convert` (the authority's own rule)
        // creates one, and its meta byte is the guest count. A joiner's plain
        // edit may neither place one nor rewrite an existing one's meta (the
        // same block, a different count), in any play mode.
        if sp.server_simulated && bc.new_block == crate::block::FEAST_MARKER {
            return Err(EditRefusal::Protected);
        }
        // A joiner's Foundation Stone or Keystone follows `works_edit`'s rules, in any play mode: judged here, before
        // Mirror's `settle_joiner_placement` and Strict's staging, so a refusal takes nothing from the server's
        // copy. And a Work Plaque or a Ribbon is written only by the authority
        // (`works::never_an_item`): its id is known to the registry, so the `is_known` check above would let a
        // modified client's placement through without this authority-only guard.
        if sp.server_simulated {
            if let Some(why) = self.work_placement_refusal(i, bc, (held_kind, held_id)) {
                return Err(why);
            }
            if crate::works::never_an_item(bc.new_block) {
                return Err(EditRefusal::Protected);
            }
            // Tier 3 S9-3 (W §3.3) — a Foundation Stone whose Work is past its first stage holds against a joiner's
            // edit as against a local seat's break ("The work is too far along to abandon.").
            if current == crate::block::WORK_STONE
                && bc.new_block != crate::block::WORK_STONE
                && crate::works::pick::break_refusal(&self.server.world, (bc.x, bc.y, bc.z)).is_some()
            {
                return Err(EditRefusal::Protected);
            }
            // Tier 3 S9-5 — a Keystone in a Set or Frozen socket holds against a joiner's Survival edit as against a
            // local seat's Survival break ("The keystones hold the work now.").
            if current == crate::block::WORK_KEYSTONE
                && bc.new_block != crate::block::WORK_KEYSTONE
                && !self.server.play_mode.is_creative()
                && crate::works::sockets::break_refusal(&self.server.world, (bc.x, bc.y, bc.z)).is_some()
            {
                return Err(EditRefusal::Protected);
            }
        }
        // Living world S6 (review SF2) — a Commons Shelf's meta byte (fill and
        // looted) is the authority's: `shelf::tick` is its only writer. A joiner's
        // edit that carries any other byte than the server's own for that cell
        // (0 for a fresh shelf, the cell's byte for a shelf over a shelf) is
        // refused and the ghost put back, in any play mode.
        if sp.server_simulated && bc.new_block == crate::block::COMMONS_SHELF {
            let own = if current == crate::block::COMMONS_SHELF { self.server.world.meta_at(bc.x, bc.y, bc.z) } else { 0 };
            if bc.meta != own {
                return Err(EditRefusal::Protected);
            }
        }
        // Living world S3 — a Plot and a Commons may not overlap, either way
        // round (`commons`): judged for every seat and play mode, as the local
        // placement arm does (creative bypasses build protection, not a claim).
        if current != bc.new_block {
            let world = &self.server.world;
            if (bc.new_block == crate::block::COMMONS_STONE
                && crate::commons::stone_overlaps_a_plot(&world.plots, bc.x, bc.z))
                || (bc.new_block == crate::block::PLOT_MARKER
                    && crate::commons::plot_overlaps_a_commons(&world.commons_areas(), bc.x, bc.z))
            {
                return Err(EditRefusal::Claimed);
            }
            // Tier 3 S3 (§5.3) — a Stone Mill stands on natural stone, for every seat and play mode,
            // as the local arm judges it (the server holds the placed bits the client preflights from).
            if crate::places::works::placement_refusal(world, bc.new_block, (bc.x, bc.y, bc.z)).is_some() {
                return Err(EditRefusal::NeedsNaturalStone);
            }
            // Living world Tier 2 S5 — a verified joiner's Plot Marker is a
            // claim (`apply_edit_world` registers it): refused here, and the
            // ghost put back, when its footprint would overlap another owner's
            // Plot, by the same rule a seat's claim is judged (`plot::claim_refusal`;
            // a Commons overlap was refused just above). A guest's marker claims
            // nothing and stays a plain block.
            if sp.server_simulated
                && bc.new_block == crate::block::PLOT_MARKER
                && let Some(npub) = verified_npub(sp.verified_pubkey)
                && crate::plot::claim_would_conflict(&world.plots, &crate::plot::PlotOwner::Npub(npub), bc.x, bc.z)
            {
                return Err(EditRefusal::ForeignPlot);
            }
        }
        if sp.server_simulated {
            self.remote_may_touch(sp, bc.x, bc.z)?;
            // Tier 3 S2 (T §7.5) — a strike is a request now, so an honest client never sends a
            // block change whose new block is `FIRE`; one that does is refused when the cell it
            // replaces spares `None` (a player-built block in a place), for members and guests
            // alike, before the Commons rule is asked.
            if bc.new_block == crate::block::FIRE
                && current != crate::block::FIRE
                && crate::places::protect::spares(&self.server.world, (bc.x, bc.y, bc.z), None)
            {
                return Err(EditRefusal::Protected);
            }
            if current != bc.new_block {
                self.remote_authored_allows(i, bc.x, bc.y, bc.z, transform)?;
                // Tier 3 S2 (review of B3) — breaking a door half clears the other
                // (`clear_pair`), so the companion is asked the same questions before either
                // half goes: a refused companion refuses the whole break (Mirror and Strict both
                // pass here).
                // Playtest 12-01 (P3) — a bed's two halves too (`two_cell`).
                // S11b G3a (item 3) — every permission of the companion's cell, as Strict asks
                // (`cell_permitted`: the plot, the economy block, Commons and the guest rule): a bed
                // whose other half stands in a Plot the joiner may not build in is not its to break.
                if crate::two_cell::replaces_pair(current, bc.new_block)
                    && let Some(pair) = self.live_pair([bc.x, bc.y, bc.z])
                {
                    self.cell_permitted(i, pair)?;
                }
            }
            self.judge_bed_edit(i, bc, current)?;
            let npub = verified_npub(sp.verified_pubkey);
            let cell = (bc.x, bc.y, bc.z);
            if !economy_owner_allows(&self.server.world, cell, current, npub.as_deref()) {
                return Err(EditRefusal::EconomyOwner);
            }
            self.judge_hearth_edit(i, bc, current)?;
        } else if self.mirrors_host_plots() {
            // S11b G3a (item 5) — a `--no-lend` host's own seat: its bed is one edit here too.
            self.judge_bed_edit(i, bc, current)?;
        }
        Ok(())
    }

    /// Playtest 12-01 (P3), S11b G3a (items 2 and 5) — the bed rules of an edit `bc` over `current`, for a
    /// joiner and for a `--no-lend` host's own seat (whose edits this server applies to its own copy):
    /// - a bed over a bed half is refused (`NoRoom`): a second placement onto a cell another bed already
    ///   holds, or any change of a bed cell's meta, would re-face one half and split a paid bed into two
    ///   lone halves that each break for a bed. The one exception is a `--no-lend` host's own head edit
    ///   that matches the cell exactly: the head its foot edit just derived here (no change at all);
    /// - a bed HEAD placed on its own is refused: a head is only ever derived from its foot;
    /// - a bed FOOT is judged with the head the server derives for it (`apply_edit_world`), before either
    ///   lands: room for it (AIR, both cells on solid ground) and every permission of its cell
    ///   (`cell_permitted`: in the world, loaded, and for a joiner the plot, Commons, guest rule and
    ///   economy block). Either refused refuses the whole bed.
    fn judge_bed_edit(&self, i: usize, bc: &protocol::BlockChange, current: crate::block::BlockId) -> Result<(), EditRefusal> {
        if !crate::bed::is_bed(bc.new_block) {
            return Ok(());
        }
        let simulated = self.server.players.get(i).is_some_and(|sp| sp.server_simulated);
        if crate::bed::is_bed(current) {
            let unchanged = self.server.world.meta_at(bc.x, bc.y, bc.z) == bc.meta;
            return if !simulated && unchanged { Ok(()) } else { Err(EditRefusal::NoRoom) };
        }
        if matches!(crate::bed::part(bc.meta), crate::bed::BedPart::Head(_)) {
            return Err(EditRefusal::NoRoom);
        }
        if let Some(head) = self.derived_bed_head(bc, current) {
            let f = crate::meta::facing(bc.meta);
            if crate::bed::placement_refusal(&self.server.world, &self.server.registry, [bc.x, bc.y, bc.z], f).is_some() {
                return Err(EditRefusal::NoRoom);
            }
            self.cell_permitted(i, head)?;
        }
        Ok(())
    }

    /// Tier 3 S1 (§3.1, §7.5) — a joiner's Hearth edit, judged by `places_edit::judge`, the one
    /// authority function a seat's arms ask too, with the joiner's standing key. Fire, a break and
    /// a placement:
    /// * a `FIRE` edit over a Hearth is refused for everyone (`Protected`): it holds against every
    ///   fire (Creative bypasses nothing a joiner could ask for here, as with bedrock);
    /// * placing a Hearth is restore / village hearth / founding, or refused (`Claimed` for the
    ///   land and capacity refusals, `NotOfThisPlace` for a joiner with no verified key);
    /// * breaking the Hearth a standing Place names follows the break rule (`NotOfThisPlace`),
    ///   Creative bypassing.
    ///
    /// BRIDGE: a `--no-lend` host's server keeps a second copy of the world whose Place table the
    /// host's rules never see (nothing mirrors it, like its Plots), so there a joiner can neither
    /// place nor break a Hearth: both are refused `NotOfThisPlace` — delete with `--no-lend`.
    fn judge_hearth_edit(&self, i: usize, bc: &protocol::BlockChange, current: crate::block::BlockId) -> Result<(), EditRefusal> {
        if bc.new_block == current {
            return Ok(());
        }
        if bc.new_block == crate::block::FIRE && crate::places::protect::is_cell_keyed(current) {
            return Err(EditRefusal::Protected);
        }
        if self.mirrors_host_plots() {
            // BRIDGE: delete with `--no-lend`.
            return if (bc.new_block == crate::block::HEARTH) != (current == crate::block::HEARTH) {
                Err(EditRefusal::NotOfThisPlace)
            } else {
                Ok(())
            };
        }
        let key = self.joiner_standing_key(i);
        crate::places_edit::judge(&self.server.world, (bc.x, bc.y, bc.z), current, bc.new_block, key.as_ref(), self.hearth_creative())
            .map(|_| ())
            .map_err(|why| if why.is_claim() { EditRefusal::Claimed } else { EditRefusal::NotOfThisPlace })
    }

    /// Tier 3 S1 (T §2.3) — the play mode a joiner's Hearth edit is judged in, current for the
    /// path it runs on rather than read from a flag the tick writes: a lent world's mode is its
    /// host client's, which sets `places.creative` at its tick start (this server's own
    /// `play_mode` is only aligned for a local-only host); an owning server's is its own.
    fn hearth_creative(&self) -> bool {
        if self.lends_host_world() { self.server.world.places.creative } else { self.server.play_mode.is_creative() }
    }

    /// Tier 3 S1 (§7.1) — the standing key of server player `i`'s body: its verified npub, or
    /// `None` for a joiner with no verified key.
    pub(super) fn joiner_standing_key(&self, i: usize) -> Option<crate::authorship::AuthorKey> {
        let npub = self.server.players.get(i).and_then(|sp| verified_npub(sp.verified_pubkey));
        crate::places::standing::standing_key(crate::places::standing::Body::Joiner { npub: npub.as_deref() })
    }

    /// Living world S2 — the author key of server player `i`: its verified npub,
    /// or `None` for a guest (and on web, which has no remote joiners).
    pub(super) fn joiner_author_key(&self, i: usize) -> Option<crate::authorship::AuthorKey> {
        let pk = self.server.players.get(i)?.verified_pubkey;
        verified_npub(pk).map(crate::authorship::AuthorKey::Npub)
    }

    /// Living world S2 (Tier 2 §2.1) — Commons protection on a REMOTE player's
    /// edit: in a Commons footprint a block someone else built is not the
    /// joiner's to break or build over. Creative bypasses, as for plots. A block
    /// with no recorded author (natural, older than the record, a guest's) is
    /// free. Called with the cell a change would alter; the caller has already
    /// seen that the edit changes the block (a same-block meta toggle breaks
    /// nothing).
    ///
    /// Tier 3 S2 (T §7.5, the guest rule) — and inside a place, in Survival, a block another player
    /// placed is not a guest's to break or build over either (`places::protect::guest_may_not_break`,
    /// the same `SomeoneElsesBuild`); people of the place may. `transform` is true for an edit the
    /// server's own judge explains as a transformation of the cell (`UseKind::transforms_in_place`,
    /// verdict `Legal` or `Drift`: a tap, a tilling, a salting, bone meal): that is no break, so the
    /// guest rule lets it through (the Commons rule above does not).
    pub(super) fn remote_authored_allows(&self, i: usize, x: i32, y: i32, z: i32, transform: bool) -> Result<(), EditRefusal> {
        if self.server.world.authors.is_empty() {
            return Ok(());
        }
        if !self.server.play_mode.is_creative()
            && self.server.world.commons_protects(x, y, z, self.joiner_author_key(i).as_ref())
        {
            return Err(EditRefusal::SomeoneElsesBuild);
        }
        if !transform && self.joiner_guest_rule_refuses(self.joiner_standing_key(i).as_ref(), (x, y, z)) {
            return Err(EditRefusal::SomeoneElsesBuild);
        }
        Ok(())
    }

    /// The guest rule for a joiner's edit at `cell`, as the path it runs on can honour it [D] (S3, review of
    /// C2, 2026-11-18): the Works exemption of `guest_may_not_break` holds only where the Works judge is asked
    /// next, which a `--no-lend` host's joiner edit never is (`judge_hearth_edit` returns before it). There
    /// the generic rule answers for a mill. BRIDGE: delete with `--no-lend`.
    pub(super) fn joiner_guest_rule_refuses(&self, key: Option<&crate::authorship::AuthorKey>, cell: (i32, i32, i32)) -> bool {
        let ask = if self.mirrors_host_plots() {
            crate::places::protect::guest_may_not_break_unjudged
        } else {
            crate::places::protect::guest_may_not_break
        };
        ask(&self.server.world, cell, key, self.hearth_creative())
    }

    /// The play-mode and plot gates a REMOTE player's world touch passes —
    /// shared by block edits and `DeviceInteract` (review S3).
    fn remote_may_touch(
        &self,
        sp: &crate::server::ServerPlayer,
        x: i32,
        z: i32,
    ) -> Result<(), EditRefusal> {
        if !self.server.play_mode.can_edit_world() {
            return Err(EditRefusal::PlayMode);
        }
        self.remote_plot_allows(sp, x, z)
    }

    /// The plot half of [`Self::remote_may_touch`] (C3d run 20): a remote
    /// player may not touch a cell in someone else's plot, outside
    /// Creative. A door toggle (a use, not an edit) checks this without the
    /// edit's play-mode gate (`strict_door.rs`).
    pub(super) fn remote_plot_allows(
        &self,
        sp: &crate::server::ServerPlayer,
        x: i32,
        z: i32,
    ) -> Result<(), EditRefusal> {
        let npub = verified_npub(sp.verified_pubkey);
        if !self.server.play_mode.is_creative()
            && crate::plot::is_in_foreign_plot_for_npub(&self.server.world.plots, x, z, npub.as_deref())
        {
            return Err(EditRefusal::ForeignPlot);
        }
        Ok(())
    }

    /// Mirror the host client's live block-entity state into the server world
    /// (review B1/S1) — on an OWNING host (`--no-lend`) only. The host's client
    /// is where chests are filled, furnaces fed, vendors stocked and plots
    /// claimed; an owning server's copy would otherwise be frozen at world
    /// load, so a joiner's break would spill stale contents (duplication) while
    /// the host's `World::apply_remote_block_change` dropped the live chest
    /// unspilled (loss), and the plot / economy gates would miss anything
    /// claimed or placed since. Called once a tick, just before
    /// [`Self::tick`], from the one place the host feeds its hosted server
    /// (`GameState::tick_hosted_server`). A lending host (D1) has one world
    /// and nothing to mirror.
    ///
    /// An entity is copied only where the server's block agrees on its family,
    /// so a container a joiner just broke (block already gone here, entity not
    /// yet cleared on the host) is never resurrected; entities the host no
    /// longer has are dropped. Plots and market hubs are copied whole.
    ///
    /// BRIDGE: host-client → server mirroring for the `--no-lend` escape hatch
    /// — delete with `--no-lend` (one release after D1), when every host lends.
    pub fn mirror_host_world_state(&mut self, host: &crate::world::World) {
        // A lent world IS the host's: mirroring it into itself is a no-op at
        // best, and outside the window it would write into the server's empty
        // placeholder world.
        debug_assert!(!self.lends_host_world(), "mirror_host_world_state on a lending host");
        // T1-3 — the mirror exists because a host CLIENT owns the machines;
        // a server that ticks them itself (the dedicated server) has no host
        // client to mirror, and mirroring would overwrite its own sim.
        debug_assert!(
            !self.server.simulates_block_machines,
            "mirror_host_world_state on a server that ticks its own block machines"
        );
        use crate::world::BlockEntityData as E;
        let server = &mut self.server.world;
        for (&pos, data) in &host.block_entities {
            let Some(family) = data.mirrored_family() else {
                continue;
            };
            if crate::world::mirrored_family(server.get_block(pos.0, pos.1, pos.2)) != Some(family) {
                continue;
            }
            match (server.block_entities.get_mut(&pos), data) {
                // Cheap equality where the types have it (a chest is the
                // common, big one); everything else is small, so copy.
                (Some(E::Chest(a)), E::Chest(b)) if a == b => {}
                (Some(E::TipJar(a)), E::TipJar(b)) if a == b => {}
                (Some(existing), _) => existing.clone_from(data),
                (None, _) => {
                    server.block_entities.insert(pos, data.clone());
                }
            }
        }
        server.block_entities.retain(|pos, d| {
            d.mirrored_family().is_none()
                || host.block_entities.get(pos).and_then(E::mirrored_family) == d.mirrored_family()
        });
        if server.plots != host.plots {
            server.plots.clone_from(&host.plots);
        }
        if server.market_hubs != host.market_hubs {
            server.market_hubs.clone_from(&host.market_hubs);
        }
    }

    /// Queue the block that is REALLY at a refused edit's cell onto the next
    /// StateUpdate, so the sender's optimistic local edit is overwritten. Rides
    /// the ordinary block-change broadcast (idempotent for everyone else).
    /// Skipped for cells outside the world or in an unloaded column, where the
    /// server has nothing authoritative to say. FU4a (FU3 verify M2) — and
    /// past the client's [`MAX_SEND_BACKS_PER_CLIENT_PER_TICK`] this tick
    /// (`budget`): dropped silently.
    fn send_back_authoritative_block(&mut self, bc: &protocol::BlockChange, budget: &mut EditTickBudget) {
        let cs = crate::chunk::CHUNK_SIZE as i32;
        if budget.send_backs >= MAX_SEND_BACKS_PER_CLIENT_PER_TICK
            || bc.y < 0
            || bc.y >= crate::world::WORLD_HEIGHT
            || !self
                .server
                .loaded_columns
                .contains(&(bc.x.div_euclid(cs), bc.z.div_euclid(cs)))
        {
            return;
        }
        budget.send_backs += 1;
        self.pending_block_changes.push(protocol::BlockChange {
            x: bc.x,
            y: bc.y,
            z: bc.z,
            new_block: self.server.world.get_block(bc.x, bc.y, bc.z),
            meta: self.server.world.meta_at(bc.x, bc.y, bc.z),
        });
    }

    /// When an accepted edit replaces a container (chest of any tier, furnace,
    /// dispenser/dropper, grave) with anything that isn't the same container,
    /// empty the server's copy — the same `cleanup_*` hooks the client's own
    /// break arm runs. A lit↔unlit furnace swap or a chest-tier change keeps
    /// its contents.
    ///
    /// Exactly one spill per container break (review B1): only a REMOTE
    /// joiner's break (`spill = true`) drops the contents here. On a lent
    /// world (D1) that is the host's own, live container, spilled into the
    /// host's own ECS; the host's own breaks never reach this (its client
    /// already spilled them). On an owning server (`--no-lend`, dedicated)
    /// the host's breaks discard the server's copy, and a host client clears
    /// its entity for a joiner's break without spilling
    /// (`World::apply_remote_block_change`); an owning LAN host's copy is
    /// kept live by [`Self::mirror_host_world_state`], so a joiner's break
    /// there spills what the host's chest holds now, not what it held at load.
    fn spill_container_on_change(
        &mut self,
        cell: (i32, i32, i32),
        old_block: crate::block::BlockId,
        new_block: crate::block::BlockId,
        spill: bool,
    ) {
        let Some(family) = crate::world::mirrored_family(old_block).filter(|f| f.is_container())
        else {
            return;
        };
        if crate::world::mirrored_family(new_block) == Some(family) {
            return;
        }
        let (x, y, z) = cell;
        let world = &mut self.server.world;
        use crate::world::MirroredFamily as F;
        let contents = match family {
            F::Chest => crate::chest::cleanup_chest(world, x, y, z),
            F::Furnace => crate::furnace::cleanup_furnace(world, x, y, z),
            F::Dispenser => crate::dispenser::cleanup_dispenser(world, x, y, z),
            F::Grave => crate::grave::cleanup_grave(world, x, y, z),
            _ => Vec::new(),
        };
        if !spill {
            return;
        }
        let at = glam::Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
        for (k, stack) in contents.into_iter().enumerate() {
            crate::entity::spawn_item(&mut self.server.ecs, at, stack, k as u32 * 7919);
        }
    }

    /// `DeviceInteract` dispatch — a joined player right-clicked a power device
    /// (Wind/Copper/Electricity Task 2b).
    ///
    /// The host is the authority. It re-derives everything: the packet names a
    /// cell, and nothing else, so a client can ask for a lever to be touched but
    /// never for an outcome. Three gates, all with the same silent-drop posture
    /// as a block change (a rejected packet gets no reply — a "no" is
    /// information a prober would rather have):
    ///
    /// 1. the sender is a joined player with a slot;
    /// 2. the cell is inside the SAME reach envelope block changes use
    ///    ([`block_change_within_reach`], measured from the position the SERVER
    ///    holds for them, which for a server-simulated joiner is not a position
    ///    they can lie about);
    /// 3. a toggle-class `PowerDevice` actually stands there
    ///    ([`crate::power::is_toggle_class`]).
    ///
    /// The interaction itself is `power::interact_device` — literally the same
    /// function the single-player client calls, so the two cannot drift. Its
    /// changes join `pending_block_changes`, which is what puts the flipped
    /// lever, and next tick's lit cable and lamp, on every client including the
    /// one that asked.
    fn handle_device_interact(&mut self, sender: usize, pos: (i32, i32, i32)) {
        let Some(sp) = self.server.players.get(sender) else {
            return;
        };
        let player_pos = sp.player.eye_pos();
        if sp.server_simulated && self.remote_may_touch(sp, pos.0, pos.2).is_err() {
            return;
        }
        let (held_kind, held_id, server_simulated) =
            (sp.held_kind, sp.held_id, sp.server_simulated);
        let dx = pos.0 as f32 + 0.5 - player_pos.x;
        let dy = pos.1 as f32 + 0.5 - player_pos.y;
        let dz = pos.2 as f32 + 0.5 - player_pos.z;
        if !block_change_within_reach(
            dx * dx + dy * dy + dz * dz,
            held_kind,
            held_id,
            server_simulated,
        ) {
            return;
        }
        let now = self.server.tick_counter;
        if let Some(outcome) = crate::power::interact_device(&mut self.server.world, pos, now) {
            // D1 — on a lent world the flip happened in the host's own world.
            if self.lends_host_world() {
                self.lent_edit_cells
                    .extend(outcome.changes.iter().map(|bc| (bc.x, bc.y, bc.z)));
            }
            self.pending_block_changes.extend(outcome.changes);
        }
    }

    fn broadcast_state(&mut self) {
        // D1 — on a lent world these are changes the server's systems made
        // to the HOST's world: keep a copy for the host client to remesh
        // (`take_lent_changes`) before the broadcast drains them. Under
        // lending there is no loopback re-apply that could notice them.
        if self.lends_host_world() {
            self.lent_sim_changes
                .extend_from_slice(&self.server.pending_block_changes);
        }
        // Drain server-produced block changes (falling blocks, etc.) into
        // the outbound queue; they ride the same StateUpdate as block
        // changes we accepted from clients above.
        let server_changes = self.server.pending_block_changes.drain(..);
        self.pending_block_changes.extend(server_changes);

        let player_states: Vec<protocol::PlayerState> = self
            .server
            .players
            .iter()
            .enumerate()
            .filter(|(idx, _)| !self.disconnected.get(*idx).copied().unwrap_or(true))
            .map(|(idx, sp)| crate::server::collect_player_state(sp, idx as u32))
            .collect();

        let entity_tick = self.entity_broadcast.diff(&mut self.server.ecs, self.server.tick_counter);
        #[cfg(test)]
        crate::tick_laps::lap("entity diff");

        // Deepslate Reserve snapshot (Spec 16). Synthetic value in alpha
        // pending Sentinel D-003 reversal — see `reserve::ReserveState::synthetic_default`.
        let reserve = crate::reserve::ReserveState::synthetic_default();

        // P9 weather sync (v59) — the server's OWN weather window (advanced
        // once per tick in `GameServer::tick`), as ticks-remaining so the
        // sync is correct regardless of any tick_counter offset between the
        // server and this client. A host client hands its own window in
        // (`sim_lend::HostClock` when lent; `game_loop::tick_hosted_server`
        // translates it on an owning host) before `HostedServer::tick()`
        // runs, so a hosting player's own rain window IS this broadcast.
        let (rain_ticks_left, storm_ticks_left) =
            self.server.weather.ticks_left(self.server.tick_counter);

        // The tick's snapshot fields, repeated on every StateUpdate a client
        // gets this tick. The deltas (block changes, entity events) go through
        // each client's outbox instead (gap-audit T1-5): one tick's worth no
        // longer has to fit in one packet.
        let mut template = protocol::StateUpdatePacket {
            tick: self.server_tick,
            players: player_states,
            block_changes: Vec::new(),
            world_time: self.server.world_time,
            // Per client — set in the loop below.
            last_acked_input: 0,
            entity_spawns: Vec::new(),
            entity_updates: Vec::new(),
            entity_despawns: Vec::new(),
            reserve_richness: reserve.richness,
            reserve_target_sats: reserve.target_sats,
            reserve_current_sats: reserve.current_sats,
            rain_ticks_left,
            storm_ticks_left,
            // Per client — stamped in the loop below (C2a).
            own_hunger: 0,
            block_views: Vec::new(),
            refused_uses: Vec::new(),
            attachment_changes: Vec::new(),
            // Per client — stamped in the loop below (D2c-1).
            own_riding: None,
            own_body: None,
            // Tier 3 S8g-2 (plan §8.3) — built once, roster-wide; the outbox puts it in the
            // first packet of the tick only (`ClientOutbox::drain_packets`).
            player_ropes: Some(
                crate::action_wire::BoundedList::new(self.peer_rope_list())
                    .expect("one rope per slot, at most MAX_ROPE_ENTRIES"),
            ),
        };
        let block_changes = std::mem::take(&mut self.pending_block_changes);
        // C3c-3b — the face attachments that changed this tick, whoever
        // changed them, each as it now stands.
        let attachment_changes = self.drain_attachment_changes();

        // B2a — the chunk push reads the world here, inside `tick` (on a
        // lending host: inside the lend window, the host client's own world).
        debug_assert_eq!(
            self.lends_host_world(),
            self.server.lent,
            "the chunk push reads a lent world only inside the lend window"
        );
        let push_limit = self.chunk_push_limit();
        // B2b — the world's edits since last tick touch their columns for
        // good (the changes broadcast now included: their columns were marked
        // as the writes landed); then this tick's verdicts, nearest first.
        self.server.world.track_edited_columns();
        for col in self.server.world.take_edited_columns() {
            self.verdicts.touch(col);
        }
        for b in &block_changes {
            let (cx, _, cz) = crate::state_outbox::chunk_of(b);
            self.verdicts.touch((cx, cz));
        }
        self.decide_verdicts(push_limit);
        #[cfg(test)]
        crate::tick_laps::lap("verdicts");
        // C3b-2 — the views of every composter, drying rack, campfire, item
        // frame and hive as they stand after this tick (whoever changed them),
        // taken once; each joiner is sent the ones it hasn't been shown.
        let any_joiner = (self.num_local_players..self.transports.len())
            .any(|i| self.handshake_done[i] && !self.disconnected[i]);
        let views = if any_joiner { crate::block_views::views_in(&self.server.world) } else { Vec::new() };
        #[cfg(test)]
        crate::tick_laps::lap("block views");
        // Tier 3 S12a (D11) — this tick's rides into the working arch by joiners, each told below to its
        // rider alone, or to nobody.
        #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
        let gate_rides = std::mem::take(&mut self.server.gate_rides);
        // S11b G3a (S12a-04) — the host's list now (`current_line_contacts`, a read of its files), read at
        // most once a tick and only when a lamp or a ride is to be judged.
        let mut lines_now: Option<crate::gates::LineContacts> = None;
        for i in 0..self.transports.len() {
            if !self.handshake_done[i] || self.disconnected[i] {
                continue;
            }
            let filters = self.filters_changes(i);
            // MP-D2a — this client's share of the entity events: a joiner
            // hears about entities near its body, changed-only (a late
            // joiner's empty interest set doubles as its backfill).
            let anchor = self.entity_interest_anchor(i);
            let owner_key = self.server.players.get(i).and_then(|sp| sp.pet_owner_key());
            let entities = self.entity_interest[i].events_for(&entity_tick, &self.server.ecs, anchor, owner_key.as_deref());
            // B2a — a remote client hears of changes only to chunks it has
            // been sent (queued counts): the rest arrive inside their push.
            let filtered: Vec<protocol::BlockChange>;
            let changes: &[protocol::BlockChange] = if filters {
                let push = &self.chunk_pushes[i];
                filtered = block_changes
                    .iter()
                    .filter(|b| push.has_sent(crate::state_outbox::chunk_of(b)))
                    .cloned()
                    .collect();
                &filtered
            } else {
                &block_changes
            };
            // C3c-3b — and of attachment changes by the same rule (a chunk
            // pushed later carries its attachments). A host's own seat shares
            // the world and is sent none.
            let attachments: Vec<protocol::AttachmentChange> = if i < self.num_local_players {
                Vec::new()
            } else if filters {
                let push = &self.chunk_pushes[i];
                attachment_changes
                    .iter()
                    .filter(|a| push.has_sent(crate::state_outbox::chunk_of_cell((a.x, a.y, a.z))))
                    .copied()
                    .collect()
            } else {
                attachment_changes.clone()
            };
            let push_centre = self.push_centre(i);
            let verdicts = self.sends_notes(i).then_some(&self.verdicts);
            let outbox = &mut self.outboxes[i];
            outbox.push_tick(
                self.server_tick,
                &entities.spawns,
                &entities.despawns,
                changes,
                &entities.updates,
            );
            outbox.push_attachments(&attachments);
            #[cfg(test)]
            crate::tick_laps::lap("client deltas");
            // B2a — then this tick's chunk pushes, AFTER its deltas: a change
            // to a chunk queued now was filtered above and is already in the
            // snapshot, and the tick's deltas never wait behind new chunks.
            if let Some(centre) = push_centre {
                crate::chunk_push::queue_pushes(
                    &mut self.chunk_pushes[i],
                    outbox,
                    &self.server.world,
                    &self.server.loaded_columns,
                    centre,
                    push_limit,
                    verdicts,
                );
            }
            #[cfg(test)]
            crate::tick_laps::lap("chunk push");
            // C3b-2 — then the block views this joiner hasn't been shown as
            // they stand, in the chunks it holds (pushed or noted local): after
            // this tick's pushes, so a view lands after the snapshot it
            // updates, and once more after each new push of its chunk. A
            // host's own seat shares the world and is sent none.
            // C3b-2-fix (M4) — a cell whose block change goes out to this
            // joiner now (a break, a re-placement, a refused edit's send-back)
            // has its view, as it stands, sent again right after the change:
            // the change may have cleared the joiner's copy of that state.
            if i >= self.num_local_players
                && let Some(sp) = self.server.players.get_mut(i)
            {
                sp.block_views.forget(changes.iter().map(|b| (b.x, b.y, b.z)));
                let push = &self.chunk_pushes[i];
                let changed = sp.block_views.take_changed(&views, |c| if filters { push.push_number(c) } else { Some(0) });
                outbox.push_views(&changed);
                // C3c-1-fix (M-4) — its refused uses, after this tick's block
                // changes (each one's send-back among them), once each.
                outbox.push_refused(&std::mem::take(&mut sp.refused_uses));
                // Exact terminal receipts follow the complete preceding world
                // prefix. Each is a coalescing barrier on this same outbox.
                if let Some(results) = &mut sp.action_results {
                    for crate::action_results::ResultBatch { receipt, carrier, followups } in results.take_unsent_batches() {
                        if followups.is_empty() {
                            if let Some(carrier) = carrier { outbox.push_pack_result(receipt.action, carrier); }
                        } else {
                            if let Some(carrier) = carrier { outbox.push_quest_carrier(receipt.action, carrier); }
                            for packet in followups { outbox.push_quest_carrier(receipt.action, packet); }
                        }
                        outbox.push_action_receipt(receipt);
                    }
                }
            }
            // The last input of THIS client's that its server state includes
            // — its prediction drops those and replays the rest (§5.3).
            template.last_acked_input = self
                .server
                .players
                .get(i)
                .map_or(0, |sp| sp.last_applied_input);
            // C2a — and its own hunger, which the server runs for a joiner
            // (a local slot's is its own client's: 0, never read).
            template.own_hunger = self
                .server
                .players
                .get(i)
                .filter(|sp| sp.server_simulated)
                .map_or(0, |sp| sp.combat.hunger);
            // MP-D2c-1 — and the mount it rides, which the server seats and
            // unseats (a host's own seat is its client's: `None`).
            template.own_riding = self
                .server
                .players
                .get(i)
                .and_then(|sp| sp.riding)
                .and_then(|m| self.server.ecs.get::<&crate::entity::ProtocolId>(m).ok().map(|p| p.0));
            // Tier 3 S8g-2 (plan §3.2, §8.1) — and its own server body, in every packet: epoch,
            // velocity, flags and rope (a host's own seat is its client's: `None`).
            template.own_body = self.server.players.get(i).filter(|sp| sp.server_simulated).map(crate::rope_wire::own_body_of);
            // A lost authoritative prefix cannot be repaired behind a terminal
            // receipt. Settle paid events/death before the sidecar save and close
            // the real transport; the client's old session keeps its journal.
            let lost_boundary = outbox.take_failed_receipt().is_some() | outbox.take_failed_recovery().is_some();
            if lost_boundary {
                self.strict_bridge_teardown(i, crate::strict_admission::StrictTeardown::FellBehind, "authoritative action history could not be delivered");
                continue;
            }
            // Fix round 2 (R1-M4) — back-pressure: while the transport holds more than
            // `TRANSPORT_HOLD_BYTES` unwritten, only the tick's snapshot goes; the queued deltas and
            // chunk pushes wait for the link, so a slow honest link is paced, never disconnected.
            // Fix round 3 (R3-M1) — but a held link that makes no progress for 30 s (it takes only the
            // snapshots, or nothing: a dead socket), or an outbox past its bound, is closed.
            let link = outbox.note_transport(self.server_tick, self.transports[i].queued_bytes());
            if link == crate::state_outbox::Link::Stalled || outbox.fell_behind() {
                let why = if outbox.fell_behind() { "its queue passed its bound" } else { "its held link made no progress" };
                log::warn!("Player {i}: connection fell behind ({why}); disconnecting it");
                if let Some(left) = self.release_slot(i, Some(FELL_BEHIND_REASON)) {
                    self.send_to_joined_except(i, &left);
                }
                continue;
            }
            let held = link == crate::state_outbox::Link::Held;
            let packets = if held { outbox.drain_held(&template) } else { outbox.drain_packets(&template) };
            for pkt in packets {
                self.transports[i].send_to_client(&pkt);
            }
            #[cfg(test)]
            crate::tick_laps::lap("client drain");
            // Living world Tier 2 S10 — then this joiner's people terms (how
            // many built where, how lived-in), counts only, every 10 s at most
            // and only for the regions it has been pushed. A host's own seat
            // reads the world's tables itself and is sent none.
            if filters {
                let push = &self.chunk_pushes[i];
                if let Some(packet) = self.people_sent[i].plan(self.server_tick, &self.server.world, push.sent_columns()) {
                    let pkt = protocol::serialize_packet(protocol::PacketType::RegionPeople, &packet);
                    self.transports[i].send_to_client(&pkt);
                }
                // Tier 3 S1 (§11.3) — and the Places in its interest: the Places with a column it
                // has been pushed, the first packet of its connection a full snapshot, then
                // changed-only and `gone` (`places_wire::PlaceSent::plan`; seq per connection).
                // Local seats read the table themselves and are sent none.
                let standing = self.joiner_standing_key(i);
                // Tier 3 S9-9 — each Place's Works as this joiner's verified key sees them (`works_wire::place_works`).
                let viewer = crate::works::keys::joiner(self.server.players[i].verified_pubkey);
                // S9-10a — a keyless joiner's garland is known by its visit (slot and attach generation).
                let visit = crate::works::plaque::Giver::Joined { slot: i, generation: self.server.players[i].attach_gen };
                let world = &self.server.world;
                let planned = self.place_sent[i].plan(
                    self.server_tick,
                    &world.places,
                    self.chunk_pushes[i].sent_columns().map(|(cx, cz, _)| (cx, cz)),
                    standing.as_ref(),
                    |p| crate::works_wire::place_works(world, p.key, p.incarnation, viewer.as_ref(), Some(&visit)),
                );
                for packet in planned {
                    let pkt = protocol::serialize_packet(protocol::PacketType::PlaceState, &packet);
                    self.transports[i].send_to_client(&pkt);
                }
                // Tier 3 S12a (D5) — and the lines in its pushed columns: per arch the lamp as this
                // joiner's verified persona sees it, and a `has_line` bit; never the persona a line
                // names, a runtime key or a pet name (`gates_wire::GateSent::plan`; seq per connection).
                // A server that honours no line (R-F1-2) tells every lamp dark and no line.
                // Local seats read the world's lines themselves and are sent none.
                let viewer = self.server.players[i].verified_pubkey;
                let honours = self.honours_lines();
                let judged = honours && !self.server.world.gates.is_empty() && self.gate_sent[i].due(self.server_tick);
                let contacts = if judged {
                    lines_now.get_or_insert_with(|| self.current_line_contacts()).clone()
                } else {
                    crate::gates::LineContacts::default()
                };
                let planned = self.gate_sent[i].plan(
                    self.server_tick,
                    &self.server.world,
                    self.chunk_pushes[i].sent_columns().map(|(cx, cz, _)| (cx, cz)),
                    viewer.as_ref(),
                    &contacts,
                    honours,
                );
                for packet in planned {
                    let pkt = protocol::serialize_packet(protocol::PacketType::GateState, &packet);
                    self.transports[i].send_to_client(&pkt);
                }
                // Tier 3 S1 (§11.3) — and its open Hearth view, if any: closed (`None`) when it can
                // no longer look, else a fresh body when anything in it changed, once per 20 ticks.
                self.tick_hearth_view(i);
                // Tier 3 S9-9 — and its open Great Works view, on the same rules (`works_view.rs`).
                self.tick_work_view(i);
            }
            #[cfg(test)]
            crate::tick_laps::lap("client places and lines");
            // Tier 3 S12a (D3, D5, D11) — and its own rides into the working arch's buffer after a full
            // run-up (packet 84), only while the line there names it (`gate_join`). Native only (J4).
            #[cfg(not(target_arch = "wasm32"))]
            self.send_gate_rides(i, &gate_rides);
        }
    }

    /// C3c-3b — the face attachments that changed in the world this server
    /// runs on since the last tick (`World::take_attachment_changes`: every
    /// setter logs, so this is the one source whoever made the change — a
    /// host's own click on a lent world, a server sim, a joiner's request),
    /// each face once, as it now stands. The first call turns the log on and
    /// drops what it held. On a lent world the host's client remeshes every
    /// cell (`lent_edit_cells`): a joiner's attach or peel, a develop flip, a
    /// break's spill are not its own.
    fn drain_attachment_changes(&mut self) -> Vec<protocol::AttachmentChange> {
        let world = &mut self.server.world;
        world.track_attachment_changes();
        let logged = world.take_attachment_changes();
        if !std::mem::replace(&mut self.attachments_started, true) {
            return Vec::new();
        }
        let mut seen = ahash::AHashSet::new();
        let mut out = Vec::new();
        for (pos, face) in logged {
            if !seen.insert((pos, face)) {
                continue;
            }
            let att = world.face_attachment_at(pos, usize::from(face)).map(crate::chunk_push::pushed_attachment);
            out.push(protocol::AttachmentChange { x: pos.0, y: pos.1, z: pos.2, face, att });
        }
        if self.lends_host_world() {
            self.lent_edit_cells.extend(out.iter().map(|a| (a.x, a.y, a.z)));
        }
        out
    }

    /// B2a — what a remote client's input tells its chunk push: its
    /// cumulative acknowledgement, the columns it let go of, and its current
    /// render distance (`0` = unchanged). A local slot has no push.
    fn take_chunk_feedback(&mut self, i: usize, input: &protocol::InputPacket) {
        if i < self.num_local_players {
            return;
        }
        // B2b — a column the joiner was told is local did not generate as
        // ours did. Before the drops: the column it let go of rides in this
        // same input, and taken out here first it is pushed again at once,
        // never held off.
        if let Some(m) = input.column_mismatch {
            self.column_mismatch(i, m);
        }
        let Some(push) = self.chunk_pushes.get_mut(i) else { return };
        push.set_render_distance(input.render_distance);
        push.ack(input.chunk_ack);
        push.drop_columns(&input.chunk_drops);
    }

    /// B2b — slot `i` reports that its generation of a column it was told is
    /// local does not hash as our note said (`InputPacket::column_mismatch`,
    /// repeated in every input; only the first does anything). A determinism
    /// bug with matching worldgen fingerprints — a platform floating-point
    /// difference in generating the column on its own. (Not an order
    /// dependence: the joiner confirms a mismatch on a scratch generation of
    /// the column alone, as the server's note was made, so a generation that
    /// depends on its neighbours reads there as the joiner's own drift and is
    /// kept, never reported — FU1, B2b fix2-verify N1.) Logged loudly, and that joiner is
    /// pushed everything for the rest of its session — every column it was
    /// noted is pushed again, since all of them are suspect, and it is noted
    /// no more (`sends_notes`). Ignored, silently, from a joiner never sent a
    /// note this session (B2b fix LOW-4: an honest client sets it only from a
    /// note, so it is a hostile one, and its report would be a misleading
    /// warning).
    fn column_mismatch(&mut self, i: usize, m: protocol::ColumnMismatch) {
        let Some(push) = self.chunk_pushes.get_mut(i) else { return };
        if push.pushes_everything() || !push.noted_ever() {
            return;
        }
        let repushed = push.push_everything_from_now();
        let who = self.server.players.get(i).map_or_else(
            || format!("slot {i}"),
            |sp| {
                // Remote players exist only on native builds.
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(pk) = &sp.verified_pubkey {
                    return format!("slot {i} ({}, {})", sp.display_name, pubkey_to_npub(pk));
                }
                format!("slot {i} ({})", sp.display_name)
            },
        );
        #[cfg(test)]
        {
            self.column_mismatch_warnings += 1;
        }
        log::warn!(
            "Terrain generation differs on joiner {who}: column ({}, {}) hashes {:#010x} there, {:#010x} here, \
             with the same worldgen fingerprint {:#010x} — a determinism bug, please report it. \
             Pushing that joiner every column from now on ({repushed} it generated itself will be pushed again).",
            m.cx,
            m.cz,
            m.client_hash,
            m.server_hash,
            crate::world::worldgen_fingerprint_for(self.server.biome_gen.generator()),
        );
    }

    /// Does slot `i`'s block-change stream go through its sent-set? For every
    /// remote slot: it hears of changes only to chunks it has been pushed or
    /// told are local (B2b: a note puts the whole column in the sent-set).
    /// A local slot shares the host's world.
    fn filters_changes(&self, i: usize) -> bool {
        #[cfg(test)]
        if self.chunk_push_off {
            return false;
        }
        i >= self.num_local_players
    }

    /// B2b — does slot `i` get verdicts (a push for a touched column, a
    /// "local" note for the rest) rather than every chunk? A remote joiner
    /// whose terrain generator matches ours, under `--chunk-sync touched`, on
    /// a server that keeps every column round a joiner loaded out to its push
    /// limit: the dedicated server (it streams round each player) or a
    /// lending host (its client's streamer anchors on each joiner). An owning
    /// (`--no-lend`) host loads only round where hosting began and each
    /// joiner's 3×3, so a column in range might never get a verdict and its
    /// joiner, waiting for one, would show a hole: it pushes everything, as
    /// in B2a. Nor a joiner whose generation of a noted column did not match
    /// ours (`column_mismatch`): pushed everything for the rest of its session.
    fn sends_notes(&self, i: usize) -> bool {
        i >= self.num_local_players
            && (self.lends_host_world() || self.server.column_streamer.is_some())
            && !self.chunk_pushes.get(i).is_some_and(crate::chunk_push::ClientChunkPush::pushes_everything)
            && self
                .server
                .players
                .get(i)
                .is_some_and(|sp| !self.chunk_sync.pushes_everything(sp.worldgen_mismatch()))
    }

    /// B2b — this tick's verdicts (`chunk_verdict`): the undecided columns
    /// within every noted joiner's push radius, nearest first across all of
    /// them, up to the budget. Ties go to the joiners in turn (the start
    /// rotates with the tick), so none waits behind another's ring.
    fn decide_verdicts(&mut self, push_limit: i32) {
        let budget = self.verdict_budget;
        let joiners: Vec<usize> = (0..self.transports.len())
            .filter(|&i| self.handshake_done[i] && !self.disconnected[i] && self.sends_notes(i))
            .collect();
        let mut candidates: Vec<(i64, usize, (i32, i32))> = Vec::new();
        let n = joiners.len().max(1);
        for (k, &i) in joiners.iter().enumerate() {
            let Some(centre) = self.push_centre(i) else { continue };
            let turn = (k + self.server_tick as usize) % n;
            candidates.extend(
                self.chunk_pushes[i]
                    .verdict_candidates(
                        &self.server.loaded_columns,
                        centre,
                        push_limit,
                        &self.verdicts,
                        budget.count,
                    )
                    .into_iter()
                    .map(|(d, col)| (d, turn, col)),
            );
        }
        candidates.sort_unstable();
        let cols: Vec<(i32, i32)> = candidates.into_iter().map(|(_, _, col)| col).collect();
        let decided =
            self.verdicts.decide(&self.server.world, &self.server.biome_gen, &cols, budget);
        #[cfg(test)]
        {
            self.verdicts_last_tick = decided;
        }
        #[cfg(not(test))]
        let _ = decided;
    }

    /// How far round a joiner this server can push (`chunk_push`): as far as
    /// it keeps columns loaded round one — the dedicated server's sim
    /// distance, a host's joiner anchor (`LENT_JOINER_SIM_DISTANCE`). Only
    /// loaded columns are ever pushed, so an owning host (which loads less)
    /// simply pushes what it has.
    fn chunk_push_limit(&self) -> i32 {
        self.server.column_streamer.as_ref().map_or(
            crate::chunk_stream::LENT_JOINER_SIM_DISTANCE,
            crate::server_stream::ColumnStreamer::sim_distance,
        )
    }

    /// B2a — the column round which slot `i` is pushed chunks (its server
    /// body's), or `None` when it is pushed nothing: a local slot, a slot not
    /// (or no longer) joined, or a body with no finite position. Every mode
    /// pushes (B2b: `touched` pushes only touched columns and notes the rest).
    fn push_centre(&self, i: usize) -> Option<(i32, i32)> {
        #[cfg(test)]
        if self.chunk_push_off {
            return None;
        }
        if i < self.num_local_players || !self.handshake_done[i] || self.disconnected[i] {
            return None;
        }
        let pos = self.server.players.get(i)?.player.pos;
        pos.is_finite().then(|| crate::chunk_stream::column_of(pos))
    }

    /// `--chunk-sync` for this server (the dedicated server's flag).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_chunk_sync(&mut self, mode: crate::chunk_push::ChunkSync) {
        self.chunk_sync = mode;
    }

    /// Test-only: the pre-B2a delivery — no chunk pushes, every block change
    /// to every client, outbox overflows left for
    /// [`Self::take_chunk_resync_requests`] — for the tests that pin the
    /// outbox on its own.
    #[cfg(test)]
    pub(crate) fn without_chunk_push_for_test(&mut self) {
        self.chunk_push_off = true;
    }

    /// Test-only: slot `slot`'s joiner already holds every chunk of column
    /// `col` (see `ClientChunkPush::hold_for_test`) — for a test that moves
    /// a joiner's body somewhere it never walked.
    #[cfg(test)]
    pub(crate) fn hold_column_for_test(&mut self, slot: usize, col: (i32, i32)) {
        for cy in 0..=crate::world::MAX_CHUNK_Y {
            self.chunk_pushes[slot].hold_for_test((col.0, cy, col.1));
        }
    }

    /// Test-only: what slot `slot` has been told of people terms (S10).
    #[cfg(test)]
    pub(crate) fn people_sent_for_test(&self, slot: usize) -> &crate::region_people::PeopleSent {
        &self.people_sent[slot]
    }

    /// Test-only: slot `slot` as the lines' setter sees it (Tier 3 S12a, D13): its index and how many of
    /// this server's slots are local screen seats.
    #[cfg(test)]
    pub(crate) fn line_seat(&self, slot: usize) -> crate::gates::Seat {
        crate::gates::Seat { slot, local_seats: self.num_local_players }
    }

    /// Test-only: the host's current Kin/Kith list as last pushed (Tier 3 S12a).
    #[cfg(test)]
    pub(crate) fn line_contacts_for_test(&self) -> &crate::gates::LineContacts {
        &self.line_contacts
    }

    /// Test-only (S11b, S12a-04): what the host's files say its current Kin/Kith list is, for D6's read.
    #[cfg(test)]
    pub(crate) fn set_line_reader_for_test(&mut self, reader: LineReader) {
        self.line_reader = reader;
    }

    /// Test-only: what slot `slot` has been told of Places (Tier 3 S1).
    #[cfg(test)]
    pub(crate) fn place_sent_for_test(&self, slot: usize) -> &crate::places_wire::PlaceSent {
        &self.place_sent[slot]
    }

    /// Test-only: slot `slot`'s chunk-push state.
    #[cfg(test)]
    pub(crate) fn chunk_push_for_test(&self, slot: usize) -> &crate::chunk_push::ClientChunkPush {
        &self.chunk_pushes[slot]
    }

    /// Test-only (B2b): how many column-mismatch warnings were logged.
    #[cfg(test)]
    pub(crate) fn column_mismatch_warnings_for_test(&self) -> usize {
        self.column_mismatch_warnings
    }

    /// Test-only (B2b): slot `slot`'s notes carry a wrong column hash (a
    /// forged mismatch).
    #[cfg(test)]
    pub(crate) fn forge_note_hashes_for_test(&mut self, slot: usize) {
        self.chunk_pushes[slot].forge_note_hashes = true;
    }

    /// Test-only (B2b): push chunk `c` to slot `slot` again, as an outbox
    /// overflow would (`ClientChunkPush::request_resync`).
    #[cfg(test)]
    pub(crate) fn resync_for_test(&mut self, slot: usize, c: crate::state_outbox::ChunkCoord) {
        self.chunk_pushes[slot].request_resync([c]);
    }

    /// Test-only (B2b): the shared verdict cache.
    #[cfg(test)]
    pub(crate) fn verdicts_for_test(&self) -> &crate::chunk_verdict::Verdicts {
        &self.verdicts
    }

    /// Test-only (B2b): how many verdicts the last tick computed.
    #[cfg(test)]
    pub(crate) fn verdicts_last_tick_for_test(&self) -> usize {
        self.verdicts_last_tick
    }

    /// Test-only (B2b): the per-tick verdict budget in force.
    #[cfg(test)]
    pub(crate) fn verdict_budget_for_test(&self) -> crate::chunk_verdict::VerdictBudget {
        self.verdict_budget
    }

    /// Test-only (B2b): the per-tick verdict budget.
    #[cfg(test)]
    pub(crate) fn set_verdict_budget_for_test(&mut self, budget: crate::chunk_verdict::VerdictBudget) {
        self.verdict_budget = budget;
    }

    /// Test-only: chunks whose block changes slot `slot` will never receive
    /// as deltas — its outbound queue passed
    /// `state_outbox::CLIENT_QUEUE_MAX_BYTES` and the queued changes were
    /// dropped. Sorted `(cx, cy, cz)`; cleared by the call. Empty for an
    /// unknown or local slot. Live, the chunk push consumes these every tick
    /// and sends each chunk whole again; read here only with the push off
    /// ([`Self::without_chunk_push_for_test`]).
    #[cfg(test)]
    pub fn take_chunk_resync_requests(&mut self, slot: usize) -> Vec<(i32, i32, i32)> {
        self.outboxes
            .get_mut(slot)
            .map(crate::state_outbox::ClientOutbox::take_chunk_resync_requests)
            .unwrap_or_default()
    }

    /// Test-only: serialized bytes still queued for slot `slot`.
    #[cfg(test)]
    pub(crate) fn queued_state_bytes(&self, slot: usize) -> usize {
        self.outboxes.get(slot).map_or(0, crate::state_outbox::ClientOutbox::queued_bytes)
    }

    /// World chat (Phase 2) — `ChatSay` dispatch. Runs the whole pipeline via
    /// `server::handle_chat_say` (verified-key gate, rate limit, sanitiser,
    /// tier rule) and turns the outcome into wire sends: a `System` line back
    /// to the sender alone on any refusal, or a `Player` `ChatDeliver` to
    /// every permitted recipient plus an echo back to the sender (a speaker
    /// always hears their own line — the tier rule is never run against
    /// yourself). A dedicated per-recipient loop, deliberately NOT the
    /// `broadcasts` queue: that queue's whole shape is "same bytes to
    /// everyone", which is exactly what chat must not be. See
    /// `docs/foundations/2026-09-05-world-chat.md` §7.6.
    ///
    /// Native-only — the web build carries no chat surface at all (§6); its
    /// only caller (the `ChatSay` dispatch arm above) is native-only too.
    #[cfg(not(target_arch = "wasm32"))]
    fn handle_chat_say_packet(&mut self, sender: usize, raw_text: &str) {
        let from_name = self
            .server
            .players
            .get(sender)
            .map(|p| p.display_name.clone())
            .unwrap_or_default();
        match crate::server::handle_chat_say(
            &mut self.server.players,
            sender,
            raw_text,
            self.server_tick,
        ) {
            crate::server::ChatSayOutcome::NoVerifiedKey => {
                self.send_chat_system(sender, crate::chat_ui::CHAT_NEEDS_SIGN_IN_LINE);
            }
            crate::server::ChatSayOutcome::RateLimited { warn } => {
                // Telling somebody they're rate-limited on every dropped line
                // would itself be a flood — only the first refusal warns.
                if warn {
                    self.send_chat_system(sender, crate::chat_ui::CHAT_TOO_FAST_LINE);
                }
            }
            crate::server::ChatSayOutcome::Rejected(reject) => {
                self.send_chat_system(sender, reject.message());
            }
            crate::server::ChatSayOutcome::Delivered { text, recipients } => {
                // World chat §4.2 — the room is a member of the world's
                // conversation, not a bypass of it: mirror out only if the
                // speaker would be permitted to speak to at least one member.
                self.mirror_outbound_to_room(sender, &text);
                let from_pubkey =
                    self.server.players.get(sender).and_then(|p| p.verified_pubkey);
                // Guardian copy GC-2 (v117) — the speaker's name mark, as its seat holds it now.
                let from_copied = self.server.players.get(sender).is_some_and(|p| p.chat_copied);
                let pkt = protocol::serialize_packet(
                    protocol::PacketType::ChatDeliver,
                    &protocol::ChatDeliverPacket {
                        from_pubkey,
                        from_name,
                        text,
                        kind: protocol::ChatWireKind::Player,
                        room_shared: self.room_shared(),
                        from_copied,
                    },
                );
                self.send_raw_to_slot(sender, &pkt);
                for j in recipients {
                    self.send_raw_to_slot(j, &pkt);
                }
            }
        }
    }

    /// Send an already-serialized packet to slot `j` iff it's a live,
    /// handshake-complete client. Shared by the chat delivery loop and
    /// `send_chat_system` — the one place that knows a slot might have
    /// disconnected mid-tick. Every caller today is native-only chat code
    /// (`poll_room`, `handle_chat_say_packet`), so this is unused on wasm —
    /// `cfg_attr` rather than a bare `#[cfg]` so a future cross-platform
    /// caller doesn't have to un-gate it.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn send_raw_to_slot(&self, j: usize, pkt: &[u8]) {
        if self.handshake_done.get(j).copied().unwrap_or(false)
            && !self.disconnected.get(j).copied().unwrap_or(true)
        {
            self.transports[j].send_to_client(pkt);
        }
    }

    /// A `System`-kind `ChatDeliver` to one client only — refusals and
    /// rate-limit warnings never reach anyone but the player they're about.
    /// Native-only — `handle_chat_say_packet` and the unbound-operator join
    /// notice are its callers.
    #[cfg(not(target_arch = "wasm32"))]
    fn send_chat_system(&self, to: usize, text: &str) {
        let pkt = protocol::serialize_packet(
            protocol::PacketType::ChatDeliver,
            &protocol::ChatDeliverPacket {
                from_pubkey: None,
                from_name: "System".to_string(),
                text: text.to_string(),
                kind: protocol::ChatWireKind::System,
                room_shared: self.room_shared(),
                from_copied: false,
            },
        );
        self.send_raw_to_slot(to, &pkt);
    }

    /// World chat §4.6 — a `System` line to every seat in the world (the host's local seats and
    /// every joiner). Used to tell everyone when chat starts or stops being shared with a room.
    #[cfg(not(target_arch = "wasm32"))]
    fn send_chat_system_all(&self, text: &str) {
        for j in 0..self.transports.len() {
            self.send_chat_system(j, text);
        }
    }

    /// World chat §4.6 — whether this world's chat is shared with a room outside the game now.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn room_shared(&self) -> bool {
        self.world_room.is_some()
    }

    /// MP-D2a — where slot `i`'s entity interest is centred: a joiner's
    /// (server-simulated) body. `None` for a local slot — the host's own
    /// loopback hears about every entity.
    fn entity_interest_anchor(&self, i: usize) -> Option<glam::Vec3> {
        self.server.players.get(i).filter(|sp| sp.server_simulated).map(|sp| sp.player.pos)
    }

    fn heartbeat_discovery(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(broadcaster) = self.broadcaster.as_mut() {
            let active_players = self.disconnected.iter().filter(|d| !**d).count();
            let capacity = self.num_local_players + self.max_remote_players;
            broadcaster.tick(
                &self.server_name,
                active_players as u8,
                capacity as u8,
                self.server.play_mode,
            );
        }
    }

    /// Returns true unless `shutdown()` has been called or the QUIC accept
    /// thread requested termination. The hosted server itself is always
    /// driven by the caller — it has no independent "is running" state.
    /// No caller yet — the main loop currently drives `tick()` unconditionally.
    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            !self.shutdown.load(Ordering::Relaxed)
        }
        #[cfg(target_arch = "wasm32")]
        {
            true
        }
    }

    /// Flag the QUIC accept thread (if any) to stop. The caller should
    /// stop calling `tick` after this.
    pub fn shutdown(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

impl Drop for HostedServer {
    fn drop(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.shutdown.store(true, Ordering::Relaxed);
            if let Some(handle) = self.quic_thread.take() {
                let _ = handle.join();
            }
            // Close the room so the close reaches the joiners (at most ~1 s).
            if let Some(fray) = self.fray_host.take() {
                fray.shutdown();
            }
        }
    }
}

/// Why the host refused a client's block edit (logged at debug; the client
/// only ever sees the authoritative block come back).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditRefusal {
    /// Unknown block id, or an attempt to place bedrock.
    Malformed,
    /// Outside the world's height.
    OutOfWorld,
    /// In a column the server hasn't loaded.
    Unloaded,
    /// Replacing bedrock.
    Protected,
    /// Beyond reach of the server-held position.
    Reach,
    /// The world's play mode doesn't allow editing (Adventure / Spectator).
    PlayMode,
    /// An economy block owned by someone else.
    EconomyOwner,
    /// Inside a plot the joiner doesn't own.
    ForeignPlot,
    /// Living world S3 — a Commons Stone over a Plot, or a Plot Marker over a
    /// Commons (`commons`): the land is claimed.
    Claimed,
    /// Living world S2 — inside a Commons, a block someone else built
    /// (`authorship`, Tier 2 §2.1). Host-internal like the rest: the joiner
    /// only sees the authoritative block come back.
    SomeoneElsesBuild,
    /// Tier 3 S1 (§3.1, §7.5) — a Hearth edit that a place refuses a joiner: breaking the Hearth
    /// of a place it is not of (or not yet, or past the Camp stage), or founding or restoring a
    /// place with no verified key. Host-internal like the rest: the joiner only sees the
    /// authoritative block come back (a seat's own refusal carries the right line).
    NotOfThisPlace,
    /// Tier 3 S3 (§5.3) — a Stone Mill placed over anything but natural stone (stone or deepslate
    /// that is not placed). Host-internal like the rest: the joiner only sees the authoritative
    /// block come back; the client preflights it from the placed bits it holds.
    NeedsNaturalStone,
    /// Tier 3 S3 (C5, T §11.3) — a placement the client claimed free where the server finds the cell
    /// is not free (the Place slipped, or the block is in no class, or a modified client): refused,
    /// never converted to paid. Host-internal like the rest: the joiner only sees the authoritative
    /// block come back, and predicts again from its newer `PlaceState`.
    NotFree,
    /// Playtest 12-01 (P3) — a bed's foot whose head has no room on the server: the head cell
    /// (one step the way the bed points) is not AIR, or either cell has no solid block below
    /// (`bed::placement_refusal`). Host-internal like the rest: both cells come back to the
    /// joiner, which predicted them from its own world.
    NoRoom,
    /// A joiner's Foundation Stone or Keystone on a `--no-lend` host, where Great Works are asleep.
    WorksAsleep,
    /// A keyless joiner's Foundation Stone or Keystone (the client preflights it,
    /// `works::joined_placement_refusal`).
    SignIn,
    /// A joiner's Keystone into a Great Work's socket that is not its to set (`works::sockets`). The client holds no
    /// socket record, so it cannot know before it asks.
    Socket(crate::works::sockets::Refusal),
}

impl EditRefusal {
    /// Tier 3 S2 (review of B3) — a refusal for a protected block or place (T §7.5: the guest rule
    /// and Commons, `SomeoneElsesBuild`; a Hearth or Works block, `NotOfThisPlace`; `Protected`).
    /// An honest Strict guest can keep asking for one, so its correction is coalesced and uncounted
    /// ([`HostedServer::refuse_typed_action_protected`]).
    pub(crate) const fn is_protection(self) -> bool {
        matches!(self, EditRefusal::SomeoneElsesBuild | EditRefusal::NotOfThisPlace | EditRefusal::Protected | EditRefusal::Socket(_))
    }

    /// C3c-1-fix (M-4) — the note a refused use's notice carries
    /// (`RefusedUse::note`), an existing `ItemNote` code: out of reach for
    /// reach; "you can't use that here" for the play mode, a plot, an
    /// economy block or bedrock (as a refused block use says); silent for an
    /// edit no honest client sends (malformed, outside the world, an
    /// unloaded column).
    pub(crate) fn note(self) -> crate::item_actions::ItemNote {
        use crate::item_actions::ItemNote;
        match self {
            EditRefusal::Reach => ItemNote::OutOfReach,
            EditRefusal::PlayMode
            | EditRefusal::ForeignPlot
            | EditRefusal::EconomyOwner
            | EditRefusal::Protected
            | EditRefusal::Claimed
            | EditRefusal::NotOfThisPlace
            | EditRefusal::NeedsNaturalStone
            | EditRefusal::SomeoneElsesBuild => {
                ItemNote::NotHere
            }
            EditRefusal::WorksAsleep => ItemNote::NotYet,
            EditRefusal::SignIn => ItemNote::SignInToHelp,
            EditRefusal::Socket(why) => match why {
                crate::works::sockets::Refusal::Asleep => ItemNote::NotYet,
                crate::works::sockets::Refusal::SomeoneElse => ItemNote::SomeoneElseSets,
                crate::works::sockets::Refusal::Nobody => ItemNote::SignInToHelp,
                crate::works::sockets::Refusal::Blocked => ItemNote::ClearSocket,
                // Cannot be asked by an honest client: the socket holds its Keystone, and a joiner has no local sign-in.
                crate::works::sockets::Refusal::Set | crate::works::sockets::Refusal::SignedIn => ItemNote::None,
            },
            EditRefusal::Malformed | EditRefusal::OutOfWorld | EditRefusal::Unloaded | EditRefusal::NotFree | EditRefusal::NoRoom => ItemNote::None,
        }
    }
}

/// MP-D2b — the item a joiner's request claims to hold: the full-fidelity
/// form when present (a tool's type, material and durability), else the
/// `ItemRef` pair; `None` for an empty hand or anything this build can't
/// decode.
/// C3c-2 — the salts of the server's rolls for a joiner's uses
/// (`GameServer::use_seed`): a friction strike, a fish's bite, a catch.
const SEED_FRICTION: u64 = 0xF1C7;
const SEED_BITE: u64 = 0xB17E;
const SEED_CATCH: u64 = 0xCA7C;

/// C3c-2 — a `Shoot`'s aim: the client camera's yaw and pitch, and the
/// draw in ticks.
#[derive(Clone, Copy, Debug)]
struct Aim {
    yaw: f32,
    pitch: f32,
    charge: u16,
}

/// C3c-2 — is `held` a fishing rod?
fn is_rod(held: Option<&crate::item::Item>) -> bool {
    matches!(held, Some(crate::item::Item::Tool(t)) if t.tool_type == crate::crafting::ToolType::FishingRod)
}

/// A request's held claim (`held_kind`/`held_id` pair plus `held_full`): the
/// full-fidelity payload, else the pair. C3c-3-fix (M2) — a Plan claim
/// (`WireItem::Plan`) decodes to NOTHING, an empty hand: no request
/// legitimately claims a Plan, and a marker placeholder (which has no body)
/// must never be usable from a request, or a modified client could mount one
/// in a shared container (an item frame). Spec 04 §4.2f: a placeholder never
/// leaves the joiner's own window.
fn held_item_from_wire(
    kind: u8,
    id: u16,
    full: &protocol::WireItem,
    registry: &crate::block::BlockRegistry,
) -> Option<crate::item::Item> {
    if matches!(full, protocol::WireItem::Plan { .. }) {
        return None;
    }
    crate::inventory::item_from_wire_full(full).or_else(|| crate::inventory::item_from_ref(kind, id, registry))
}

/// MP-D2b — a body's recorded death cause on the wire (`DiedOf`).
pub(crate) fn damage_cause_to_wire(cause: crate::survival::DamageCause) -> protocol::WireDamageCause {
    use crate::survival::DamageCause as D;
    use protocol::WireDamageCause as W;
    match cause {
        D::Generic => W::Generic,
        D::Fall => W::Fall,
        D::Drowning => W::Drowning,
        D::Starvation => W::Starvation,
        D::Lava => W::Lava,
        D::Fire => W::Fire,
        D::Explosion => W::Explosion,
        D::Mob(kind) => W::Mob(crate::entity_broadcast::wire_kind_for(kind)),
    }
}


/// The joiner's announced worldgen fingerprint for `generator` (v95): v2's is
/// `JoinRequestPacket::worldgen_version`, every later one is listed in
/// `generator_fingerprints`. `0` (never a real fingerprint) when the joiner
/// did not announce that generator — it reads as a mismatch.
pub(crate) fn joiner_worldgen_fingerprint(
    req: &protocol::JoinRequestPacket,
    generator: crate::biome::Generator,
) -> u32 {
    if generator == crate::biome::Generator::V2 {
        return req.worldgen_version;
    }
    req.generator_fingerprints
        .iter()
        .find(|f| f.generator == generator.version())
        .map_or(0, |f| f.fingerprint)
}

/// The verified npub of a player, bech32 — the form economy owners are stored
/// in. `None` for a guest (and always on web, which has no remote joiners).
pub(crate) fn verified_npub(pk: Option<[u8; 32]>) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        pk.map(|pk| pubkey_to_npub(&pk))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = pk;
        None
    }
}

/// May the holder of `npub` (a remote joiner; `None` = guest) edit the economy
/// block at `cell`? Only if its recorded owner is that same npub. A
/// `LocalPlayer(_)` owner is a seat on the HOST's machine, never a remote
/// joiner. A cell with no owner data has nothing to protect and is allowed.
/// Non-economy blocks are always allowed here.
fn economy_owner_allows(
    world: &crate::world::World,
    cell: (i32, i32, i32),
    current: crate::block::BlockId,
    npub: Option<&str>,
) -> bool {
    let is_me = |n: &str| npub == Some(n);
    match current {
        crate::block::VENDOR_BLOCK => match world.vendor_at(cell).and_then(|v| v.owner.as_ref()) {
            Some(crate::vendor::VendorOwner::Npub(n)) => is_me(n),
            Some(crate::vendor::VendorOwner::LocalPlayer(_)) => false,
            None => true,
        },
        crate::block::TIP_JAR => match world.tip_jar_at(cell).and_then(|t| t.owner.as_ref()) {
            Some(crate::tip_jar::TipJarOwner::Npub(n)) => is_me(n),
            Some(crate::tip_jar::TipJarOwner::LocalPlayer(_)) => false,
            None => true,
        },
        crate::block::AUCTION_BLOCK => match world.auction_at(cell).map(|a| &a.owner) {
            Some(crate::auction::AuctionOwner::Npub(n)) => is_me(n),
            Some(crate::auction::AuctionOwner::LocalPlayer(_)) => false,
            None => true,
        },
        crate::block::PLOT_MARKER => world
            .plots
            .iter()
            .find(|p| p.marker == cell)
            .is_none_or(|p| crate::plot::owner_is_npub(&p.owner, npub)),
        crate::block::MARKET_BELL => match world.market_hubs.iter().find(|h| h.bell == cell) {
            Some(h) => matches!(&h.owner, crate::market_hub::HubOwner::Npub(n) if is_me(n)),
            None => true,
        },
        _ => true,
    }
}

/// Per-connection key for the challenge table. Slots are reused after a
/// release, which is safe: `release_slot` consumes the slot's challenge and
/// attaching a new connection issues a fresh one.
#[cfg(not(target_arch = "wasm32"))]
fn challenge_key_for_slot(slot: usize) -> String {
    format!("slot:{slot}")
}

/// Server-side cryptographic verification of a Signet-bearing `JoinRequest`.
/// Returns `(handle, pubkey)` on success — the handle from the signed kind-31000
/// credential's `display-name` tag (`None` when no credential was presented, or
/// it carried no usable name) and the verified x-only pubkey — or a reject
/// reason on any failure.
///
/// This is the crypto layer; it does NOT invent a label. `resolve_join_identity`
/// wraps it with the Phase 4 policy (verify-when-present, reject-when-absent) and
/// the naming ladder (`verified_display_label`: this handle →
/// typed name → short npub, a claimed name tagged). It runs entirely on owned data so it
/// can be tested in isolation against a handcrafted `JoinRequestPacket`.
#[cfg(not(target_arch = "wasm32"))]
fn verify_join_signet_auth(
    slot: usize,
    req: &protocol::JoinRequestPacket,
    challenges: &mut signet::ChallengeTable,
    expected_origin: &str,
) -> Result<(Option<String>, [u8; 32]), &'static str> {
    let auth_wire = req
        .auth_event
        .as_ref()
        .ok_or("missing auth_event")?;
    let auth_event: signet::SignetAuthEvent = auth_wire
        .clone()
        .try_into()
        .map_err(|_| "auth_event signature length invalid")?;

    // Consume the issued nonce — also handles expired/missing.
    let nonce = challenges
        .consume(&challenge_key_for_slot(slot))
        .ok_or("no live challenge for this connection")?;
    let nonce_hex = hex::encode(nonce);

    // verify_auth_event runs all the binding + crypto checks.
    let now_ts = current_unix_ts();
    match signet::verify_auth_event(&auth_event, &nonce_hex, expected_origin, now_ts) {
        signet::VerifyResult::Ok => {}
        signet::VerifyResult::WrongChallenge => return Err("auth event challenge mismatch"),
        signet::VerifyResult::WrongOrigin => return Err("auth event origin mismatch"),
        signet::VerifyResult::WrongKind => return Err("auth event kind/content invalid"),
        signet::VerifyResult::CreatedAtOutsideSkew => {
            return Err("auth event created_at outside ±300s skew")
        }
        signet::VerifyResult::BadEventId => return Err("auth event id mismatch"),
        signet::VerifyResult::BadSignature => return Err("auth event signature invalid"),
        signet::VerifyResult::NpFallbackRejected => {
            return Err("natural-person key not accepted on this server")
        }
        signet::VerifyResult::LocalSignInAudience => {
            return Err("a local sign-in proof is not a join")
        }
        signet::VerifyResult::ExpiredCredential
        | signet::VerifyResult::CredentialPubkeyMismatch => {
            // Not produced by verify_auth_event — guarded for completeness.
            return Err("auth event verify produced an unexpected variant");
        }
    }

    // Optional credential. Verify same-pubkey + signature; extract handle.
    let mut handle: Option<String> = None;
    if let Some(cred_wire) = req.handle_credential.as_ref() {
        let cred: signet::SignetCredential = cred_wire
            .clone()
            .try_into()
            .map_err(|_| "handle_credential signature length invalid")?;
        match signet::verify_credential(&cred, &auth_event.pubkey, now_ts) {
            signet::VerifyResult::Ok => {
                // Audit 2026-09-28 A#18: the handle is credential-signed but
                // still attacker-chosen text — bound + strip it like a name.
                handle = signet::extract_display_name(&cred)
                    .map(sanitise_handle)
                    .filter(|s| !s.is_empty());
            }
            signet::VerifyResult::CredentialPubkeyMismatch => {
                return Err("handle_credential pubkey != auth_event pubkey")
            }
            signet::VerifyResult::ExpiredCredential => return Err("handle_credential expired"),
            signet::VerifyResult::WrongKind => return Err("handle_credential wrong kind"),
            signet::VerifyResult::BadEventId => return Err("handle_credential id mismatch"),
            signet::VerifyResult::BadSignature => return Err("handle_credential signature invalid"),
            // Auth-event-specific variants don't apply here.
            signet::VerifyResult::WrongChallenge
            | signet::VerifyResult::WrongOrigin
            | signet::VerifyResult::CreatedAtOutsideSkew
            | signet::VerifyResult::NpFallbackRejected
            | signet::VerifyResult::LocalSignInAudience => {
                return Err("handle_credential verify produced an unexpected variant")
            }
        }
    }

    Ok((handle, auth_event.pubkey))
}

/// 4 chars of the bech32 npub (the `npub1` prefix stripped) — a readable label,
/// **not** a security boundary (it is grindable for high-value handles; the real
/// anti-impersonation is the parked operator-verifier/trust-badge layer). Falls
/// back to hex if bech32 encoding fails.
#[cfg(not(target_arch = "wasm32"))]
fn npub_suffix(pubkey: &[u8; 32], n: usize) -> String {
    use nostr::ToBech32;
    let s = nostr::PublicKey::from_slice(pubkey)
        .ok()
        .and_then(|pk| pk.to_bech32().ok())
        .map(|npub| npub.strip_prefix("npub1").unwrap_or(&npub).to_string())
        .unwrap_or_else(|| hex::encode(pubkey));
    s.chars().take(n).collect()
}

/// Full NIP-19 npub (bech32) for a verified pubkey — sent to clients for the
/// inspect view so a specific person can be verified beyond the grindable
/// collision suffix. Falls back to hex if encoding fails.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pubkey_to_npub(pubkey: &[u8; 32]) -> String {
    use nostr::ToBech32;
    nostr::PublicKey::from_slice(pubkey)
        .ok()
        .and_then(|pk| pk.to_bech32().ok())
        .unwrap_or_else(|| hex::encode(pubkey))
}

/// Longest display handle (in chars) the server will broadcast.
#[cfg(not(target_arch = "wasm32"))]
const MAX_HANDLE_CHARS: usize = 32;

/// Bound a display handle for broadcast: drop control characters, bidi
/// overrides/isolates/marks and zero-width format characters (which can
/// reorder or hide text to spoof another name), trim, and cap at
/// [`MAX_HANDLE_CHARS`]. Applied to verified handles and guest names alike.
#[cfg(not(target_arch = "wasm32"))]
fn sanitise_handle(raw: &str) -> String {
    // 32 characters and 32 bytes: the wire's cap on a name.
    crate::display_text::sanitise(raw, MAX_HANDLE_CHARS, MAX_HANDLE_CHARS)
}

/// A guest's (unverified) name. It is **always** marked ` (guest)` — not only on
/// a collision — so no guest can ever read as a verified player or a contact
/// (whose names are bare); a name that is empty, generic, or shaped like an npub
/// or a pubkey becomes plain `Player (guest)`. Two guests with the same name are
/// told apart with a number. Sanitised like every other handle (audit
/// 2026-09-28 A#18).
#[cfg(not(target_arch = "wasm32"))]
fn guest_display_name(asserted: &str, taken: &[&str]) -> String {
    let name = usable_name(asserted).unwrap_or_else(|| "Player".to_string());
    let base = format!("{name} (guest)");
    let in_use = |candidate: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(candidate));
    if !in_use(&base) {
        return base;
    }
    (2u32..)
        .map(|n| format!("{base} {n}"))
        .find(|candidate| !in_use(candidate))
        .expect("an unused guest number exists")
}

/// A compact, human-readable form of a verified key for when nothing better is
/// known: `npub1` + the first four and last four characters of the bech32 body,
/// joined by an ellipsis (`npub1abcd…wxyz`). Never hex — the project rule is
/// npub-only display. A verified key always encodes; the non-key fallback only
/// exists so this function is total.
#[cfg(not(target_arch = "wasm32"))]
fn short_npub(pubkey: &[u8; 32]) -> String {
    use nostr::ToBech32;
    let Some(npub) = nostr::PublicKey::from_slice(pubkey).ok().and_then(|pk| pk.to_bech32().ok())
    else {
        return "Unknown player".to_string();
    };
    let body = npub.strip_prefix("npub1").unwrap_or(&npub);
    let n = body.chars().count();
    if n <= 8 {
        return format!("npub1{body}");
    }
    let head: String = body.chars().take(4).collect();
    let tail: String = body.chars().skip(n - 4).collect();
    format!("npub1{head}\u{2026}{tail}")
}

/// Whether `name` contains a run of 16 or more hex digits — the shape of a raw
/// pubkey (or a slice of one), which must never be shown to a person.
#[cfg(not(target_arch = "wasm32"))]
fn has_pubkey_shaped_run(name: &str) -> bool {
    let mut run = 0usize;
    for c in name.chars() {
        if c.is_ascii_hexdigit() {
            run += 1;
            if run >= 16 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Clean a candidate display name for the naming ladder (verified joiners'
/// contact, credential and typed names, and guests' typed names alike): sanitise
/// it like every other handle, then refuse an empty result, anything containing
/// a pubkey-shaped run (16+ hex digits) and anything that starts like an npub
/// (`npub1…`, which also covers our own `npub1abcd…wxyz` short form) — a client
/// can type whatever it likes, and a key must never be shown dressed as a name.
#[cfg(not(target_arch = "wasm32"))]
fn usable_name(raw: &str) -> Option<String> {
    let name = sanitise_handle(raw);
    let npub_shaped = name.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("npub1"));
    (!name.is_empty() && !npub_shaped && !has_pubkey_shaped_run(&name)).then_some(name)
}

/// The label a **verified** joiner is known by in the world (gap-audit T2-8). Pure.
///
/// Every other player is told this label (the `Joined` event, chat, the roster,
/// Place standing), so it is never the host's own name for the joiner.
/// S11b (S12a-01, owner ruling R5): a name from the host's contacts book stays
/// on the host's machine (its own panels label a joiner from that book by
/// persona, `friends_ui::connected_label`); it never comes here.
///
/// Resolution order, first usable wins:
///   (a) `credential` — the `display-name` of the joiner's signed kind-31000
///       handle credential, if one was presented at join.
///   (b) `typed` — the `player_name` in the JoinRequest. A display fallback
///       only, never trusted; the generic `Player` the native client sends by
///       default counts as "no name" so it falls through to (c).
///   (c) a short npub (`npub1abcd…wxyz`) — never hex. It is the identity itself,
///       not a claimed name, so it carries no tag.
///
/// **Anti-impersonation rule.** A self-asserted name — (a) or (b) — ALWAYS
/// carries the `-<npub suffix>` tag, collision or not, so two players never
/// render identically, whatever case, zero-width or lookalike trick they use.
/// (The tag is a readable label, not a security boundary — it is only four
/// bech32 characters and grindable; the full npub is in the inspect view.) A
/// guest always carries ` (guest)` (`guest_display_name`). Every name is
/// sanitised (`usable_name`) first.
#[cfg(not(target_arch = "wasm32"))]
fn verified_display_label(pubkey: &[u8; 32], credential: Option<&str>, typed: &str) -> String {
    let typed = usable_name(typed).filter(|n| !n.eq_ignore_ascii_case("player"));
    match credential.and_then(usable_name).or(typed) {
        Some(name) => format!("{name}-{}", npub_suffix(pubkey, 4)),
        None => short_npub(pubkey),
    }
}

/// World chat (Phase 3) — resolve a verified player's effective comms `Party`
/// at join: the operator's policy tightens whatever the Charter ceiling says
/// (`crate::comms::effective_level`, §2.5). A free function (not inlined at
/// each call site) so both join paths — the local slot and a verified remote
/// join — compute this the same way, and so the composition has one place to
/// test without a real guardian-policy file on disk (`charter::comms_level`'s
/// own tests cover the file-reading half; this covers the `min` at join).
#[cfg(not(target_arch = "wasm32"))]
fn resolve_join_comms(
    charter: crate::comms::CommsLevel,
    operator: crate::comms::CommsLevel,
) -> crate::comms::Party {
    crate::comms::Party::at(crate::comms::effective_level(charter, operator))
}

/// Tier 3 S10a (G3b-1): this machine's own seat `sp` (a verified persona) takes its chat level from
/// the household (`chat_rules::own_seat_level`, with the policy file's `file` entry folded in
/// behind it), tightened by the operator, and its tier map from `book` with the household's
/// approvals applied. A remote seat never comes here: it stays at `charter::comms_level`, at most
/// `Approved` (decision 8).
#[cfg(not(target_arch = "wasm32"))]
fn host_seat_chat(
    sp: &mut crate::server::ServerPlayer,
    household: &crate::admin::Household,
    book: &[crate::contacts::Contact],
    file: Option<crate::comms::CommsLevel>,
    operator: crate::comms::CommsLevel,
    now: u64,
) {
    let Some(pk) = sp.verified_pubkey.and_then(|b| nostr::PublicKey::from_slice(&b).ok()) else {
        return;
    };
    let level = crate::chat_rules::own_seat_level(household, &pk, file, now);
    sp.comms = resolve_join_comms(level, operator);
    let approvals = crate::persona_gate::approvals_for(household, Some(&pk));
    sp.contacts = crate::chat_rules::chat_tiers(book, &approvals);
}

/// S11b (S12a-04): how a server reads its host's current Kin/Kith list from this machine's files
/// (`HostedServer::line_reader`).
#[cfg(not(target_arch = "wasm32"))]
/// The book source and this world's open letter holders, read now (Tier 3 S13).
pub(crate) type LineReader = Box<dyn Fn(&crate::persona_store::BookSource, &[[u8; 32]]) -> crate::gates::LineContacts + Send + Sync>;

/// The identity decision for a joining client.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct JoinIdentity {
    /// Display handle to broadcast (verified + disambiguated, or guest fallback).
    display_name: String,
    /// Verified Signet pubkey, or `None` for a guest join on an open server.
    pubkey: Option<[u8; 32]>,
}

/// `--keep-world`: a join held for the home Keep's gate
/// (`HostedServer::keep_holds`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct KeepHold {
    /// The `JoinRequest` packet, read again once the gate lets it in.
    packet: transport::Packet,
    /// What verifying it found (its challenge is spent).
    identity: JoinIdentity,
    /// The gate has said yes; the packet waits at the front of the queue.
    admitted: bool,
}

/// Phase 4 join-identity policy (the layer above the crypto in
/// `verify_join_signet_auth`):
///   - `auth_event` present  → verify it (tamper/invalid → `Err(reason)`); on
///     success name the joiner via `verified_display_label` (credential handle
///     → typed name → short npub; every self-asserted name carries the
///     `-<npub suffix>` tag; never the host's contacts-book name, S12a-01)
///     and surface the pubkey. A present-but-invalid event is ALWAYS rejected —
///     it never silently downgrades to a guest join.
///   - `auth_event` absent + `require_signin` → `Err` ("sign-in required").
///   - `auth_event` absent + open server      → guest: the sanitised asserted
///     name (or "Player") marked ` (guest)`, no verified pubkey.
///
/// Free function (not a method) so it borrows only the fields it needs, leaving
/// the rest of `HostedServer` free in the caller. Returns owned `String` errors
/// (the reject reason is sent verbatim to the client).
/// Read the queued kick npubs from `<dir>/kick` and delete the file. Returns the
/// x-only pubkey bytes; blank/unparseable lines are skipped.
///
/// The file is renamed to `kick.taking` first and read from there, so a kick an
/// admin command writes while this runs lands in a fresh `kick` and is taken next
/// time, not deleted unread. A `kick.taking` left by an earlier run that stopped
/// part-way is read before anything else.
#[cfg(not(target_arch = "wasm32"))]
fn take_kick_queue(dir: &std::path::Path) -> Vec<[u8; 32]> {
    take_kick_queue_with(dir, || {})
}

/// [`take_kick_queue`], calling `after_move` once the queue has been moved aside
/// and before it is read: the moment a writer could add a kick.
#[cfg(not(target_arch = "wasm32"))]
fn take_kick_queue_with(dir: &std::path::Path, after_move: impl FnOnce()) -> Vec<[u8; 32]> {
    let path = dir.join("kick");
    let taking = dir.join("kick.taking");
    if !taking.exists() {
        match std::fs::rename(&path, &taking) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(e) => {
                log::warn!("kick: can't take the queue {}: {e}", path.display());
                return Vec::new();
            }
        }
    }
    after_move();
    let contents = match std::fs::read_to_string(&taking) {
        Ok(contents) => contents,
        Err(e) => {
            log::warn!("kick: can't read {}, will try again: {e}", taking.display());
            return Vec::new();
        }
    };
    if let Err(e) = std::fs::remove_file(&taking) {
        log::warn!("kick: can't remove {}: {e}", taking.display());
    }
    contents
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() {
                return None;
            }
            nostr::PublicKey::parse(l).ok().map(|pk| pk.to_bytes())
        })
        .collect()
}

/// D4 — the erasure queue's file names in the identity directory.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const FORGET_QUEUE: &str = "forget";
#[cfg(not(target_arch = "wasm32"))]
const FORGET_APPLYING: &str = "forget.applying";

/// D4 — a queued erasure token: `*`, or an npub (`[a-z0-9]`, at most 128 characters).
#[cfg(not(target_arch = "wasm32"))]
fn forget_token(line: &str) -> Option<String> {
    let t = line.trim();
    let npub = !t.is_empty() && t.len() <= 128 && t.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    (t == "*" || npub).then(|| t.to_string())
}

/// D4 — move `<dir>/forget` to `forget.applying` under the policy lock (merged into one an earlier pass could
/// not finish), and read the tokens to apply. `None` when there is nothing to apply.
#[cfg(not(target_arch = "wasm32"))]
fn take_forget_queue(dir: &std::path::Path) -> Option<Vec<String>> {
    let queue = dir.join(FORGET_QUEUE);
    let applying = dir.join(FORGET_APPLYING);
    if !queue.exists() && !applying.exists() {
        return None;
    }
    let lock = match crate::server_policy::lock(dir) {
        Ok(lock) => lock,
        Err(e) => {
            log::warn!("forget: can't take the policy lock: {e}");
            return None;
        }
    };
    if queue.exists() {
        let moved = if applying.exists() {
            let merged = std::fs::read_to_string(&applying).and_then(|mut held| {
                let new = std::fs::read_to_string(&queue)?;
                if !held.is_empty() && !held.ends_with('\n') {
                    held.push('\n');
                }
                held.push_str(&new);
                Ok(held)
            });
            match merged {
                Ok(merged) => crate::save::write_atomic_unique_tmp(&applying, merged.as_bytes())
                    .and_then(|()| std::fs::remove_file(&queue).map_err(|e| e.to_string())),
                Err(e) => Err(e.to_string()),
            }
        } else {
            std::fs::rename(&queue, &applying).map_err(|e| e.to_string())
        };
        if let Err(e) = moved {
            log::warn!("forget: can't take the queue, will try again: {e}");
        }
    }
    drop(lock);
    match std::fs::read_to_string(&applying) {
        Ok(contents) => Some(contents.lines().filter_map(forget_token).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            log::warn!("forget: can't read the queue, will try again: {e}");
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)] // each arg is a distinct join input/policy
fn resolve_join_identity(
    slot: usize,
    req: &protocol::JoinRequestPacket,
    require_signin: bool,
    challenges: &mut signet::ChallengeTable,
    expected_origin: &str,
    present_handles: &[&str],
    allow: &crate::access_policy::Allow,
    blocklist: &[[u8; 32]],
) -> Result<JoinIdentity, String> {
    if req.auth_event.is_some() {
        let (credential_handle, pubkey) =
            verify_join_signet_auth(slot, req, challenges, expected_origin).map_err(str::to_string)?;
        // Access precedence (Spec B §5): block > allowlist > sign-in.
        crate::access_policy::decide_access(Some(pubkey), blocklist, allow, require_signin)
            .map_err(crate::access_policy::reject_reason)?;
        // T2-8, S11b (S12a-01, R5): name them by their signed credential, then
        // the typed name, then a short npub. Never by the host's contacts book:
        // that name is the host's alone, and this label reaches every player.
        let display_name = verified_display_label(&pubkey, credential_handle.as_deref(), &req.player_name);
        Ok(JoinIdentity { display_name, pubkey: Some(pubkey) })
    } else {
        // No auth event: a guest. The same precedence applies (a guest is refused
        // by `require_signin` or by any allowlist).
        crate::access_policy::decide_access(None, blocklist, allow, require_signin)
            .map_err(crate::access_policy::reject_reason)?;
        // Open server: a guest join keeps its asserted name as a display label
        // only — never a trusted identity. Sanitised and ALWAYS marked
        // ` (guest)` (audit 2026-09-28 A#18; T2-8 review).
        let name = guest_display_name(&req.player_name, present_handles);
        Ok(JoinIdentity { display_name: name, pubkey: None })
    }
}

/// Whether an input packet's `tick` is fresh — strictly newer than the last
/// accepted tick for that player. Tick 0 is reserved as the "never received"
/// sentinel (`last_input_tick` starts at 0), so it is always rejected: the old
/// `tick != 0 && tick <= last` filter accepted tick 0 unconditionally, letting a
/// client pin every packet to 0 to defeat ordering/replay (engine audit
/// 2026-06-04, D). Real input ticks are monotonically increasing and ≥ 1.
/// Guardian copy GC-2 (v117) — the `ChatCopied` event for slot `slot`, serialized.
fn chat_copied_event(slot: usize, on: bool) -> Vec<u8> {
    protocol::serialize_packet(
        protocol::PacketType::PlayerEvent,
        &protocol::PlayerEventPacket {
            player_index: slot as u32,
            event: protocol::PlayerEventType::ChatCopied { on },
            window_event: 0,
        },
    )
}

fn input_tick_is_fresh(tick: u64, last: u64) -> bool {
    tick > last
}

#[cfg(not(target_arch = "wasm32"))]
fn current_unix_ts() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

/// C1 — the tail of a possession-mismatch WARNING: how many mismatches went
/// to the debug log only since the previous one (`PossessionTally::note_mismatch`).
pub(crate) fn held_back_note(due: Option<u32>) -> String {
    match due {
        Some(n) if n > 0 => format!(" (+{n} more since the last warning, logged at debug)"),
        _ => String::new(),
    }
}

/// One grant (death-drops phase 2b; C3a-fix-1: window event `window_event`)
/// as an `InventoryGrantPacket`. A stack that doesn't survive the `ItemRef`
/// wire encoding (a Plan) gives none — [`HostedServer::grant_to_joiner`] and
/// the pickup pass in `GameServer::tick` already refuse them, so hitting that
/// branch means a logic regression upstream, not player-visible loss.
fn grant_packet(stack: &crate::item::ItemStack, window_event: u32) -> Option<Vec<u8>> {
    // Death-drops phase 3 — everything except a Plan is grantable.
    // Blocks/materials ride the lossless `(kind, id)` pair; tools and
    // armour ride `full_item`, which the client prefers on decode.
    if matches!(stack.item, crate::item::Item::Plan(_)) {
        return None;
    }
    let (item_kind, item_id) = crate::inventory::item_to_ref(&stack.item).to_wire();
    let full_item = crate::inventory::item_to_wire_full(&stack.item);
    let pkt = protocol::InventoryGrantPacket { item_kind, item_id, count: stack.count, full_item, window_event };
    Some(protocol::serialize_packet(protocol::PacketType::InventoryGrant, &pkt))
}

/// How long one incoming QUIC connection gets to complete its handshake.
#[cfg(not(target_arch = "wasm32"))]
const QUIC_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// Spawn the QUIC accept thread. Native-only — QUIC/tokio isn't available on WASM.
#[cfg(not(target_arch = "wasm32"))]
fn spawn_quic_accept_thread(
    port: u16,
    max_remote_players: usize,
    current_remote: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
    remote_tx: mpsc::Sender<Box<dyn ServerTransport>>,
    prebound: Option<std::net::UdpSocket>,
) -> Result<thread::JoinHandle<()>, String> {
    thread::Builder::new()
        .name("quic-accept".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime for accept loop");

            rt.block_on(async move {
                let endpoint = match prebound {
                    // Online play: quinn adopts the socket we already bound,
                    // gathered candidates on, and punched from.
                    Some(sock) => match crate::network::create_server_endpoint_on_socket(sock) {
                        Ok(ep) => ep,
                        Err(e) => {
                            log::error!("Failed to adopt the pre-bound QUIC socket: {e}");
                            return;
                        }
                    },
                    None => {
                        let bind_addr: SocketAddr = format!("0.0.0.0:{port}")
                            .parse()
                            .expect("valid bind address");
                        match crate::network::create_server_endpoint(bind_addr) {
                            Ok(ep) => {
                                log::info!("QUIC server listening on port {port}");
                                ep
                            }
                            Err(e) => {
                                log::error!("Failed to create QUIC endpoint: {e}");
                                return;
                            }
                        }
                    }
                };

                let pre_auth = crate::admission::pre_auth::PreAuthPool::new();
                while !shutdown.load(Ordering::Relaxed) {
                    let accept_future = endpoint.accept();
                    match tokio::time::timeout(Duration::from_secs(1), accept_future).await {
                        Ok(Some(incoming)) => {
                            // 2026-12 security review (A3): validate the address first (a Retry
                            // round trip), so a forged source holds nothing; a spoofed Initial
                            // never answers it.
                            if !incoming.remote_address_validated() && incoming.may_retry() {
                                if let Err(e) = incoming.retry() {
                                    e.into_incoming().ignore();
                                }
                                continue;
                            }
                            // The seats are for players who finished their join; a connection
                            // still joining counts in the pending pool (its own caps).
                            let joined = current_remote.load(Ordering::Relaxed).saturating_sub(pre_auth.pending());
                            if joined >= max_remote_players {
                                log::info!("Rejecting connection — server full");
                                incoming.refuse();
                                continue;
                            }
                            let ticket = match pre_auth.admit(incoming.remote_address().ip()) {
                                Ok(ticket) => ticket,
                                Err(refusal) => {
                                    log::info!("Rejecting connection — {refusal}");
                                    incoming.refuse();
                                    continue;
                                }
                            };
                            // Reserve the connection now (so concurrent handshakes
                            // can't overshoot the cap) and finish the handshake
                            // in its own task, so one stalled peer never holds
                            // up the accept loop (audit 2026-09-27).
                            current_remote.fetch_add(1, Ordering::Relaxed);
                            let remote_tx = remote_tx.clone();
                            let current_remote = current_remote.clone();
                            tokio::spawn(async move {
                                let handed_over =
                                    match tokio::time::timeout(QUIC_HANDSHAKE_TIMEOUT, incoming).await {
                                        Ok(Ok(connection)) => {
                                            log::info!("A remote player connected");
                                            let transport =
                                                crate::network::bridge_server_connection(connection).with_pre_auth(ticket);
                                            remote_tx.send(Box::new(transport)).is_ok()
                                        }
                                        Ok(Err(e)) => {
                                            log::warn!("Connection failed: {e}");
                                            false
                                        }
                                        Err(_) => {
                                            log::warn!("QUIC handshake timed out");
                                            false
                                        }
                                    };
                                if !handed_over {
                                    crate::admission::release_seat(&current_remote);
                                }
                            });
                        }
                        Ok(None) => break, // endpoint closed
                        Err(_) => {} // timeout → re-check shutdown flag
                    }
                }
                log::info!("QUIC accept loop stopped");
            });
        })
        .map_err(|e| format!("Failed to spawn QUIC accept thread: {e}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // ── C3c-3-fix (M2): a held claim never decodes to a Plan ──

    #[test]
    fn a_held_claim_never_decodes_to_a_plan() {
        let registry = crate::block::BlockRegistry::new();
        let plan = protocol::WireItem::Plan { marker: [7; 32], developed: true };
        // Even with a valid pair beside it, a Plan claim is an empty hand.
        let (k, id) = crate::inventory::item_to_ref(&crate::item::Item::Block(crate::block::STONE)).to_wire();
        assert!(held_item_from_wire(k, id, &plan, &registry).is_none());
        assert!(held_item_from_wire(0, 0, &plan, &registry).is_none());
        // The ordinary claim still decodes.
        assert_eq!(
            held_item_from_wire(k, id, &protocol::WireItem::None, &registry),
            Some(crate::item::Item::Block(crate::block::STONE))
        );
    }

    // ── Death-drops phase 2b: pickup grants ride the wire per connection ──

    fn decode_grant(bytes: &[u8]) -> protocol::InventoryGrantPacket {
        let (ptype, payload) = protocol::deserialize_header(bytes).unwrap();
        assert_eq!(ptype, protocol::PacketType::InventoryGrant);
        protocol::safe_deserialize(payload).unwrap()
    }

    #[test]
    fn grant_packets_encode_stack_per_player_and_skip_plans() {
        // C3a-fix-1 — one packet per grant, numbered as a window event; the
        // caller (`grant_to_joiner`) addresses it to the joiner it numbered
        // it for.
        let bone = crate::item::ItemStack::new_material(crate::item::MaterialId::Bone, 2);
        // Plans stay floor-bound by design — `PlanData` has no wire form,
        // so a plan grant must be dropped, not garbled.
        let plan = crate::item::ItemStack {
            item: crate::item::Item::Plan(Box::new(crate::plan::PlanData::debug_3x3_stone())),
            count: 1,
        };
        assert!(grant_packet(&plan, 1).is_none(), "only the wire-encodable grant survives");
        let pkt = decode_grant(&grant_packet(&bone, 7).expect("a material is grantable"));
        assert_eq!(pkt.item_kind, protocol::item_kind::MATERIAL);
        assert_eq!(pkt.item_id, crate::item::MaterialId::Bone as u16);
        assert_eq!(pkt.count, 2);
        assert_eq!(
            pkt.full_item,
            protocol::WireItem::None,
            "a material needs no full-fidelity payload"
        );
        assert_eq!(pkt.window_event, 7, "the grant's window event");
    }

    // ── Death-drops phase 3 (v61): full-fidelity item wire ──

    #[test]
    fn grant_packets_carry_tool_and_armour_fidelity() {
        use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot};
        use crate::crafting::{Tool, ToolMaterial, ToolType};
        let mut pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Iron);
        pick.durability = 37;
        let mut boots = ArmourItem::new(ArmourSlot::Boots, ArmourMaterial::Diamond);
        boots.durability = 11;
        let tool = grant_packet(&crate::item::ItemStack::new_tool(pick), 1);
        let armour =
            grant_packet(&crate::item::ItemStack { item: crate::item::Item::Armour(boots), count: 1 }, 2);
        let packets: Vec<Vec<u8>> = tool.into_iter().chain(armour).collect();
        assert_eq!(packets.len(), 2, "tools and armour are grantable from v61");

        let tool_pkt = decode_grant(&packets[0]);
        assert_eq!(
            crate::inventory::item_from_wire_full(&tool_pkt.full_item),
            Some(crate::item::Item::Tool(pick)),
            "half-worn iron pickaxe survives the wire exactly"
        );

        let armour_pkt = decode_grant(&packets[1]);
        assert_eq!(
            crate::inventory::item_from_wire_full(&armour_pkt.full_item),
            Some(crate::item::Item::Armour(boots)),
            "armour slot + material + durability survive the wire"
        );
    }

    #[test]
    fn input_tick_zero_is_never_fresh_so_replay_pinning_is_blocked() {
        // Tick 0 is the "never received" sentinel — always reject it (the old
        // `tick != 0 && tick <= last` accepted tick 0 unconditionally, defeating
        // replay/ordering protection; engine audit D).
        assert!(!input_tick_is_fresh(0, 0), "tick 0 rejected at session start");
        assert!(!input_tick_is_fresh(0, 5), "tick 0 rejected mid-session (replay pin)");
        assert!(input_tick_is_fresh(1, 0), "first real tick accepted");
        assert!(input_tick_is_fresh(6, 5), "a strictly newer tick is fresh");
        assert!(!input_tick_is_fresh(5, 5), "an equal tick (replay) is rejected");
        assert!(!input_tick_is_fresh(4, 5), "an older tick (out of order) is rejected");
    }

    // ── Review fix: server-side reach gate must honour a held Reach Claw ──
    // (Task 13 follow-up). Before the fix, `block_change_within_reach` didn't
    // exist — the gate was a flat constant blind to held items, so a Reach
    // Claw never worked in any hosted/multiplayer session. 6.5 blocks is
    // beyond the base (5.0 + 1.37 margin = 6.37) limit but within the
    // Reach-Claw-boosted (6.37 + REACH_CLAW_BONUS(2.0) = 8.37) limit.

    // `server_simulated = false` below means "local / position-trusted
    // player" — the same trust boundary `sp.player.pos` already relies on
    // (see the BRIDGE comment on `block_change_within_reach`).

    #[test]
    fn block_change_beyond_base_reach_is_rejected_without_reach_claw() {
        let dist_sq = 6.5f32 * 6.5;
        assert!(
            !block_change_within_reach(dist_sq, protocol::item_kind::EMPTY, 0, false),
            "empty-handed player must not reach 6.5 blocks"
        );
    }

    #[test]
    fn block_change_beyond_base_reach_is_accepted_with_reach_claw() {
        let dist_sq = 6.5f32 * 6.5;
        let reach_claw_id = crate::item::MaterialId::ReachClaw as u16;
        assert!(
            block_change_within_reach(dist_sq, protocol::item_kind::MATERIAL, reach_claw_id, false),
            "a local player holding a Reach Claw must reach 6.5 blocks"
        );
    }

    #[test]
    fn block_change_beyond_reach_claw_limit_is_still_rejected() {
        // 9 blocks is beyond even the Reach-Claw-boosted 8.37 limit.
        let dist_sq = 9.0f32 * 9.0;
        let reach_claw_id = crate::item::MaterialId::ReachClaw as u16;
        assert!(
            !block_change_within_reach(dist_sq, protocol::item_kind::MATERIAL, reach_claw_id, false),
            "the Reach Claw bonus is finite — 9 blocks is still out of reach"
        );
    }

    #[test]
    fn block_change_at_base_reach_is_accepted_regardless_of_held_item() {
        let dist_sq = 5.4f32 * 5.4; // within the base 5.5 limit either way
        assert!(block_change_within_reach(dist_sq, protocol::item_kind::EMPTY, 0, false));
        let stick_id = crate::item::MaterialId::Stick as u16;
        assert!(block_change_within_reach(
            dist_sq,
            protocol::item_kind::MATERIAL,
            stick_id,
            false
        ));
    }

    #[test]
    fn block_change_reach_unaffected_by_non_reach_claw_materials() {
        // A Crab Claw (the Reach Claw's own crafting ingredient) must not
        // itself grant the bonus — only the crafted ReachClaw tool does.
        let dist_sq = 6.5f32 * 6.5;
        let crab_claw_id = crate::item::MaterialId::CrabClaw as u16;
        assert!(
            !block_change_within_reach(dist_sq, protocol::item_kind::MATERIAL, crab_claw_id, false),
            "holding a raw Crab Claw must not grant extra reach"
        );
    }

    // ── Anti-cheat regression fix: a remote player's claimed held item must
    // not widen their reach — the server has no possession check on remote
    // inventories (see the BRIDGE comment on `block_change_within_reach`).

    #[test]
    fn remote_player_claiming_reach_claw_is_still_capped_at_base_reach() {
        // 6.5 blocks is beyond the flat 5.5 base cap but within the
        // Reach-Claw-boosted 7.5 cap a local player would get.
        let dist_sq = 6.5f32 * 6.5;
        let reach_claw_id = crate::item::MaterialId::ReachClaw as u16;
        assert!(
            !block_change_within_reach(dist_sq, protocol::item_kind::MATERIAL, reach_claw_id, true),
            "a remote (server_simulated) player's claimed Reach Claw must not widen reach"
        );
    }

    #[test]
    fn remote_player_within_base_reach_is_accepted_regardless_of_held_item() {
        let dist_sq = 5.4f32 * 5.4; // within the flat 5.5 base cap
        let reach_claw_id = crate::item::MaterialId::ReachClaw as u16;
        assert!(block_change_within_reach(
            dist_sq,
            protocol::item_kind::MATERIAL,
            reach_claw_id,
            true
        ));
        assert!(block_change_within_reach(dist_sq, protocol::item_kind::EMPTY, 0, true));
    }

    #[test]
    fn local_player_with_reach_claw_reaches_7_blocks() {
        // 7 blocks is beyond the flat 5.5 base cap but within the local
        // player's Reach-Claw-boosted 7.5 cap.
        let dist_sq = 7.0f32 * 7.0;
        let reach_claw_id = crate::item::MaterialId::ReachClaw as u16;
        assert!(block_change_within_reach(
            dist_sq,
            protocol::item_kind::MATERIAL,
            reach_claw_id,
            false
        ));
    }

    // The entity-broadcast diff tests (spawn/update/despawn, items, carts,
    // projectiles, interest) live with the code in `entity_broadcast.rs`.

    // ── Phase 3: verify_join_signet_auth ─────────────────────────────────────
    //
    // Drive the verify path against a real Schnorr-signed kind-21236 event
    // built from a fixed-seed keypair. Mirrors the unit tests in
    // `signet::verify` but exercises the JoinRequest-shaped envelope
    // (incl. wire-DTO conversion + challenge consume).

    use crate::signet::{
        canonical_id, ChallengeTable, SignetAuthEvent, SignetAuthEventWire,
        SignetCredential, SignetCredentialWire, AUTH_EVENT_KIND, CREDENTIAL_KIND,
    };
    use secp256k1::{Keypair, Secp256k1};

    pub(crate) fn signed_auth_event(
        seckey_bytes: [u8; 32],
        challenge_hex: &str,
        origin: &str,
        created_at: u32,
    ) -> SignetAuthEvent {
        let secp = Secp256k1::new();
        let keypair = Keypair::from_seckey_slice(&secp, &seckey_bytes).unwrap();
        let (xonly, _parity) = keypair.x_only_public_key();
        let mut pubkey = [0u8; 32];
        pubkey.copy_from_slice(&xonly.serialize());

        let tags = vec![
            vec!["challenge".to_string(), challenge_hex.to_string()],
            vec!["origin".to_string(), origin.to_string()],
        ];
        let id = canonical_id(&pubkey, created_at, AUTH_EVENT_KIND, &tags, "");
        let msg = secp256k1::Message::from_digest_slice(&id).unwrap();
        let sig = secp.sign_schnorr_no_aux_rand(&msg, &keypair);
        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(sig.as_ref());

        SignetAuthEvent {
            pubkey,
            created_at,
            kind: AUTH_EVENT_KIND,
            tags,
            content: String::new(),
            id,
            sig: sig_bytes,
            from_np: false,
        }
    }

    fn signed_credential(
        seckey_bytes: [u8; 32],
        display_name: &str,
        expires: Option<u32>,
        created_at: u32,
    ) -> SignetCredential {
        let secp = Secp256k1::new();
        let keypair = Keypair::from_seckey_slice(&secp, &seckey_bytes).unwrap();
        let (xonly, _parity) = keypair.x_only_public_key();
        let mut pubkey = [0u8; 32];
        pubkey.copy_from_slice(&xonly.serialize());

        let mut tags = vec![vec![
            "display-name".to_string(),
            display_name.to_string(),
        ]];
        if let Some(e) = expires {
            tags.push(vec!["expires".to_string(), e.to_string()]);
        }
        let id = canonical_id(&pubkey, created_at, CREDENTIAL_KIND, &tags, "");
        let msg = secp256k1::Message::from_digest_slice(&id).unwrap();
        let sig = secp.sign_schnorr_no_aux_rand(&msg, &keypair);
        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(sig.as_ref());

        SignetCredential {
            pubkey,
            created_at,
            kind: CREDENTIAL_KIND,
            tags,
            content: String::new(),
            id,
            sig: sig_bytes,
        }
    }

    /// Build a `JoinRequestPacket` carrying the given event + credential.
    pub(crate) fn join_with_auth(
        event: SignetAuthEvent,
        cred: Option<SignetCredential>,
    ) -> protocol::JoinRequestPacket {
        protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "client-asserted-name".to_string(),
            auth_event: Some(SignetAuthEventWire::from(&event)),
            handle_credential: cred.as_ref().map(SignetCredentialWire::from),
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        }
    }

    /// Pre-issue a nonce for the slot, returning the hex form.
    fn issue_nonce(challenges: &mut ChallengeTable, slot: usize) -> String {
        let nonce = challenges.issue(challenge_key_for_slot(slot)).expect("issue");
        hex::encode(nonce)
    }

    const TEST_ORIGIN: &str = "https://localhost:7700";

    #[test]
    fn signet_join_accepted_with_valid_event_and_credential() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let cred = signed_credential([0x42; 32], "Builder", None, now);
        let req = join_with_auth(ev, Some(cred));

        let (handle, pubkey) = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN)
            .expect("valid auth + credential must accept");
        assert_eq!(handle.as_deref(), Some("Builder"));
        // Phase 4 — verify now also surfaces the pubkey (economy ownership).
        assert_ne!(pubkey, [0u8; 32]);
    }

    #[test]
    fn signet_join_without_credential_yields_no_handle() {
        // T2-8: the crypto layer no longer invents a `Player <hex>` label. A
        // missing credential is simply "no handle"; the naming ladder
        // (`verified_display_label`) decides what the world is told.
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        let ev = signed_auth_event([0x55; 32], &nonce_hex, TEST_ORIGIN, now);
        let req = join_with_auth(ev, None);

        let (handle, _pubkey) = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN)
            .expect("missing credential is allowed");
        assert_eq!(handle, None, "no credential means no credential handle");
    }

    #[test]
    fn signet_join_rejected_when_auth_event_missing() {
        let mut chals = ChallengeTable::default();
        let _ = issue_nonce(&mut chals, 0);
        let req = protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "x".into(),
            auth_event: None,
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert!(err.contains("missing auth_event"));
    }

    #[test]
    fn signet_join_rejected_when_no_challenge_issued() {
        // ChallengeTable is empty — `consume` returns None.
        let mut chals = ChallengeTable::default();
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &"00".repeat(32), TEST_ORIGIN, now);
        let req = join_with_auth(ev, None);

        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "no live challenge for this connection");
    }

    #[test]
    fn signet_join_rejected_when_origin_does_not_match() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        // Sign for one origin, server expects a different one.
        let ev = signed_auth_event([0x42; 32], &nonce_hex, "https://other.example", now);
        let req = join_with_auth(ev, None);

        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "auth event origin mismatch");
    }

    #[test]
    fn signet_join_rejected_on_tampered_signature() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        let mut ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        ev.sig[0] ^= 0xff;
        let req = join_with_auth(ev, None);

        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "auth event signature invalid");
    }

    #[test]
    fn signet_join_rejected_when_from_np() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        let mut ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        ev.from_np = true;
        let req = join_with_auth(ev, None);

        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "natural-person key not accepted on this server");
    }

    #[test]
    fn signet_join_rejected_when_credential_has_wrong_pubkey() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        // Credential signed by a *different* keypair → pubkey mismatch.
        let bad_cred = signed_credential([0x99; 32], "Pretender", None, now);
        let req = join_with_auth(ev, Some(bad_cred));

        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "handle_credential pubkey != auth_event pubkey");
    }

    #[test]
    fn signet_join_rejected_when_credential_expired() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();

        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let cred = signed_credential([0x42; 32], "Builder", Some(now - 1), now);
        let req = join_with_auth(ev, Some(cred));

        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "handle_credential expired");
    }

    #[test]
    fn signet_join_rejected_on_short_signature_blob() {
        // Wire DTO with a deliberately-short sig is rejected at the
        // length-validation step before any crypto runs.
        let mut chals = ChallengeTable::default();
        let _ = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &"00".repeat(32), TEST_ORIGIN, now);
        let mut wire: SignetAuthEventWire = (&ev).into();
        wire.sig.truncate(32);
        let req = protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "x".into(),
            auth_event: Some(wire),
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert!(err.contains("signature length invalid"));
    }

    #[test]
    fn challenge_consume_is_single_use_across_join_attempts() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let req = join_with_auth(ev, None);

        // First call consumes the nonce.
        verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap();
        // Second call (replay attempt) finds nothing in the table.
        let err = verify_join_signet_auth(0, &req, &mut chals, TEST_ORIGIN).unwrap_err();
        assert_eq!(err, "no live challenge for this connection");
    }

    // ── Phase 4: handle disambiguation + join-identity policy ─────────────────

    #[test]
    fn sanitise_handle_strips_bidi_and_control_and_caps_length() {
        assert_eq!(sanitise_handle("Buil\u{202E}der"), "Builder");
        assert_eq!(sanitise_handle("a\nb\u{200B}c\u{2066}d"), "abcd");
        assert_eq!(sanitise_handle("  Builder  "), "Builder");
        let long = "x".repeat(100);
        assert_eq!(sanitise_handle(&long).chars().count(), MAX_HANDLE_CHARS);
        assert_eq!(sanitise_handle("\u{202E}\u{200F}"), "");
    }

    #[test]
    fn guest_cannot_take_a_present_players_handle() {
        // A guest is always marked, so it can never equal a present player's
        // bare handle; the marker alone is the defence (no table needed).
        assert_eq!(guest_display_name("Operator", &["Operator"]), "Operator (guest)");
        assert_eq!(guest_display_name("operator", &["Operator"]), "operator (guest)");
        assert_eq!(guest_display_name("Oper\u{202E}ator", &["Operator"]), "Operator (guest)");
        assert_eq!(guest_display_name("Steve", &["Operator"]), "Steve (guest)");
        assert_eq!(guest_display_name("", &[]), "Player (guest)");
    }

    #[test]
    fn pubkey_to_npub_full_is_bech32() {
        let pk = [0x11u8; 32];
        let npub = pubkey_to_npub(&pk);
        assert!(npub.starts_with("npub1"), "got {npub}");
        assert!(npub.len() > "npub1".len() + 50, "full npub, got {npub}");
    }

    #[test]
    fn npub_suffix_is_deterministic_and_bounded() {
        let pk = [0x11u8; 32];
        let a = npub_suffix(&pk, 4);
        let b = npub_suffix(&pk, 4);
        assert_eq!(a, b, "suffix is a pure function of the key");
        assert_eq!(a.chars().count(), 4);
    }

    #[test]
    fn resolve_join_accepts_signed_and_returns_pubkey() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let cred = signed_credential([0x42; 32], "Builder", None, now);
        let req = join_with_auth(ev, Some(cred));

        let id = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[])
            .expect("valid signed join must be accepted");
        // A credential name is self-asserted: always tagged with the npub suffix.
        let pk = id.pubkey.expect("verified join must surface the pubkey");
        assert_eq!(id.display_name, format!("Builder-{}", npub_suffix(&pk, 4)));
    }

    #[test]
    fn resolve_join_disambiguates_against_present_players() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let cred = signed_credential([0x42; 32], "Builder", None, now);
        let req = join_with_auth(ev, Some(cred));

        let id = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &["Builder"], &crate::access_policy::Allow::Open, &[])
            .expect("accepted");
        assert!(id.display_name.starts_with("Builder-"), "got {}", id.display_name);
    }

    #[test]
    fn resolve_join_rejects_absent_auth_when_signin_required() {
        let mut chals = ChallengeTable::default();
        let req = protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "Guest".into(),
            auth_event: None,
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        let err = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[]).unwrap_err();
        assert!(err.to_lowercase().contains("sign"), "got {err}");
    }

    #[test]
    fn resolve_join_allows_guest_when_signin_not_required() {
        let mut chals = ChallengeTable::default();
        let req = protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "Wanderer".into(),
            auth_event: None,
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        let id = resolve_join_identity(0, &req, false, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[])
            .expect("open server allows guests");
        assert_eq!(id.display_name, "Wanderer (guest)");
        assert!(id.pubkey.is_none(), "guest has no verified pubkey");
    }

    // ── Track 4: operator allowlist ───────────────────────────────────────────

    fn xonly_of(secret: [u8; 32]) -> [u8; 32] {
        let secp = secp256k1::Secp256k1::new();
        let kp = secp256k1::Keypair::from_seckey_slice(&secp, &secret).unwrap();
        kp.x_only_public_key().0.serialize()
    }

    #[test]
    fn resolve_join_whitelisted_pubkey_accepted() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let cred = signed_credential([0x42; 32], "Builder", None, now);
        let req = join_with_auth(ev, Some(cred));
        let allow = crate::access_policy::Allow::only([xonly_of([0x42; 32])]);
        let id = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &[], &allow, &[])
            .expect("whitelisted npub must be accepted");
        assert!(id.pubkey.is_some());
    }

    #[test]
    fn resolve_join_unlisted_pubkey_rejected() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        let cred = signed_credential([0x42; 32], "Builder", None, now);
        let req = join_with_auth(ev, Some(cred));
        let allow = crate::access_policy::Allow::only([xonly_of([0x99; 32])]); // a different operator-approved key
        let err = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &[], &allow, &[])
            .unwrap_err();
        assert!(err.to_lowercase().contains("allowlist"), "got {err}");
    }

    #[test]
    fn resolve_join_whitelist_implies_signin() {
        let mut chals = ChallengeTable::default();
        let req = protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "Guest".into(),
            auth_event: None,
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        // require_signin=false, but an allowlist forces sign-in.
        let allow = crate::access_policy::Allow::only([xonly_of([0x42; 32])]);
        let err = resolve_join_identity(0, &req, false, &mut chals, TEST_ORIGIN, &[], &allow, &[])
            .unwrap_err();
        assert!(err.to_lowercase().contains("sign"), "got {err}");
    }

    #[test]
    fn resolve_join_rejects_tampered_auth_even_on_open_server() {
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let now = current_unix_ts();
        let mut ev = signed_auth_event([0x42; 32], &nonce_hex, TEST_ORIGIN, now);
        ev.sig[0] ^= 0xff;
        let req = join_with_auth(ev, None);
        // Even on an open server, a PRESENT-but-invalid auth event is rejected —
        // tamper never silently downgrades to a guest join.
        let err = resolve_join_identity(0, &req, false, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[]).unwrap_err();
        assert!(err.contains("signature invalid"), "got {err}");
    }

    // ── T2-8: real joiner names (gap-audit) ───────────────────────────────────
    //
    // Ladder for a verified npub: (a) the signed kind-31000 display-name, (b) the
    // typed `player_name` (display fallback), (c) a short npub. Never hex, and
    // never the host's contacts-book name (S11b, S12a-01, R5: that name stays on
    // the host's machine). Every self-asserted name, (a) and (b), always carries
    // the `-<npub suffix>` tag, and a guest always carries ` (guest)`.

    /// `Player 1a2b3c` — the old hex fallback this work removes.
    fn looks_like_old_hex_label(s: &str) -> bool {
        s.strip_prefix("Player ").is_some_and(|rest| {
            rest.len() >= 6 && rest.chars().all(|c| c.is_ascii_hexdigit())
        })
    }

    /// The tag a self-asserted name carries.
    fn tag(pk: &[u8; 32]) -> String {
        format!("-{}", npub_suffix(pk, 4))
    }

    #[test]
    fn label_prefers_credential_over_typed() {
        let pk = [0x11u8; 32];
        let l = verified_display_label(&pk, Some("Sam"), "Typed");
        assert_eq!(l, format!("Sam{}", tag(&pk)), "(a) the signed credential beats the typed name");
        let l = verified_display_label(&pk, None, "Typed");
        assert_eq!(l, format!("Typed{}", tag(&pk)), "(b) the typed name is the fallback");
    }

    #[test]
    fn a_claimed_name_always_carries_the_tag() {
        // The impersonation defence: a self-asserted name ALWAYS carries the
        // npub tag, collision or not, so it never renders bare — whatever case,
        // zero-width or lookalike trick it uses.
        let pk = [0x11u8; 32];
        for claimed in ["Mum", "mum", "MUM", "Mum\u{200B}", "M\u{200D}um", " Mum ", "Mum\u{202E}"] {
            for l in [
                verified_display_label(&pk, Some(claimed), ""),
                verified_display_label(&pk, None, claimed),
            ] {
                assert_ne!(l, "Mum", "claimed {claimed:?} rendered bare");
                assert!(l.ends_with(&tag(&pk)), "claimed {claimed:?} -> {l} must carry the tag");
            }
        }
        // …and no collision with another player is needed for the tag.
        let l = verified_display_label(&pk, Some("Zed"), "");
        assert_eq!(l, format!("Zed{}", tag(&pk)));
    }

    #[test]
    fn label_falls_back_to_a_short_npub_never_hex() {
        let pk = [0x11u8; 32];
        let l = verified_display_label(&pk, None, "");
        assert!(l.starts_with("npub1"), "got {l}");
        assert!(l.contains('\u{2026}'), "short form is elided: {l}");
        // npub1 + 4 + ellipsis + 4
        assert_eq!(l.chars().count(), 5 + 4 + 1 + 4, "got {l}");
        assert!(!looks_like_old_hex_label(&l));
        // The elided ends are the real npub's ends.
        let full = pubkey_to_npub(&pk);
        let head: String = full.chars().take(9).collect();
        let tail: String = full.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
        assert_eq!(l, format!("{head}\u{2026}{tail}"));
    }

    #[test]
    fn label_treats_blank_and_generic_names_as_absent() {
        let pk = [0x22u8; 32];
        // The native client hard-codes "Player" as its typed name.
        for typed in ["", "   ", "Player", "player", " PLAYER "] {
            let l = verified_display_label(&pk, None, typed);
            assert!(l.starts_with("npub1"), "typed {typed:?} must fall through, got {l}");
        }
        // A blank credential falls to the next rung.
        let l = verified_display_label(&pk, Some("  "), "x");
        assert_eq!(l, format!("x{}", tag(&pk)));
        let l = verified_display_label(&pk, Some("\u{200B}"), "Typed");
        assert_eq!(l, format!("Typed{}", tag(&pk)), "a name that sanitises to nothing is absent");
    }

    #[test]
    fn label_refuses_hex_and_npub_shaped_names_from_any_source() {
        let pk = [0x33u8; 32];
        let hexname = hex::encode(pk);
        let npubname = pubkey_to_npub(&[0x44u8; 32]);
        let elided = "npub1abcd\u{2026}wxyz".to_string();
        for bad in [
            hexname.as_str(),
            "deadbeefdeadbeefdeadbeef",
            "Bob 0123456789abcdef01",
            npubname.as_str(),
            "NPUB1qqqq",
            elided.as_str(),
        ] {
            for l in [
                verified_display_label(&pk, None, bad),
                verified_display_label(&pk, Some(bad), ""),
            ] {
                assert!(l.starts_with("npub1") && l.contains('\u{2026}'), "{bad:?} must not be shown, got {l}");
            }
            let g = guest_display_name(bad, &[]);
            assert_eq!(g, "Player (guest)", "a guest cannot wear {bad:?}");
        }
        // Ordinary names that merely contain a few hex-able letters are fine.
        assert_eq!(guest_display_name("Facade", &[]), "Facade (guest)");
    }

    #[test]
    fn label_is_sanitised_like_every_other_handle() {
        let pk = [0x44u8; 32];
        let l = verified_display_label(&pk, Some("A\u{202E}xel"), "");
        assert_eq!(l, format!("Axel{}", tag(&pk)), "bidi override stripped from a credential name");
        let long = "n".repeat(100);
        let l = verified_display_label(&pk, None, &long);
        assert_eq!(l, format!("{}{}", "n".repeat(MAX_HANDLE_CHARS), tag(&pk)));
    }

    #[test]
    fn a_guest_always_carries_the_guest_marker() {
        assert_eq!(guest_display_name("Wanderer", &[]), "Wanderer (guest)");
        assert_eq!(guest_display_name("", &[]), "Player (guest)");
        assert_eq!(guest_display_name("Player", &[]), "Player (guest)");
        assert_eq!(guest_display_name("Oper\u{202E}ator", &[]), "Operator (guest)");
        // A guest can never read as a contact called "Mum" (that is bare).
        assert_ne!(guest_display_name("Mum", &[]), "Mum");
    }

    #[test]
    fn two_guests_with_one_name_stay_distinguishable() {
        assert_eq!(guest_display_name("Sam", &["Sam (guest)"]), "Sam (guest) 2");
        assert_eq!(
            guest_display_name("sam", &["Sam (guest)", "Sam (guest) 2"]),
            "sam (guest) 3"
        );
        assert_eq!(guest_display_name("Steve", &["Operator"]), "Steve (guest)");
    }

    #[test]
    fn resolve_join_without_credential_uses_the_typed_name_then_npub_never_hex() {
        // Typed name present -> that, tagged.
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let ev = signed_auth_event([0x55; 32], &nonce_hex, TEST_ORIGIN, current_unix_ts());
        let req = join_with_auth(ev, None); // typed: "client-asserted-name"
        let id = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[])
            .expect("accepted");
        let pk = id.pubkey.expect("verified");
        assert_eq!(id.display_name, format!("client-asserted-name{}", tag(&pk)));

        // The real client types "Player" -> short npub, not `Player 1a2b3c`.
        let mut chals = ChallengeTable::default();
        let nonce_hex = issue_nonce(&mut chals, 0);
        let ev = signed_auth_event([0x55; 32], &nonce_hex, TEST_ORIGIN, current_unix_ts());
        let mut req = join_with_auth(ev, None);
        req.player_name = "Player".into();
        let id = resolve_join_identity(0, &req, true, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[])
            .expect("accepted");
        assert!(id.display_name.starts_with("npub1"), "got {}", id.display_name);
        assert!(!looks_like_old_hex_label(&id.display_name));
        assert!(id.pubkey.is_some());
    }

    #[test]
    fn resolve_join_guest_is_marked_and_has_no_hex() {
        let mut chals = ChallengeTable::default();
        let req = protocol::JoinRequestPacket {
            protocol_version: protocol::PROTOCOL_VERSION,
            player_name: "".into(),
            auth_event: None,
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: String::new(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        let id = resolve_join_identity(0, &req, false, &mut chals, TEST_ORIGIN, &[], &crate::access_policy::Allow::Open, &[])
            .expect("open server allows guests");
        assert_eq!(id.display_name, "Player (guest)");
        assert!(!looks_like_old_hex_label(&id.display_name));
        assert!(id.pubkey.is_none());
    }

    // ── T2-10: a taken LAN port is an error, not a log line ───────────────────

    #[test]
    fn lan_host_start_fails_with_a_readable_reason_when_the_port_is_taken() {
        // Hold the LAN port ourselves. If something else already owns it the
        // premise (a taken port) still holds, so the assertion stands either way.
        let _holder = std::net::UdpSocket::bind(("0.0.0.0", protocol::SERVER_PORT));
        match HostedServer::start(
            1,
            "lan-port-taken-test".to_string(),
            42,
            4,
            RemoteTransport::Quic,
        ) {
            Err(e) => {
                assert!(e.contains("already in use"), "got {e}");
                assert!(e.contains(&protocol::SERVER_PORT.to_string()), "got {e}");
            }
            Ok(_) => panic!("start must fail while the LAN port is held"),
        }
    }

    // ── World chat Phase 3: the join-time composition ──
    //
    // `comms.rs`'s `effective_level_full_table` already covers the pure 3×3
    // `min`. What these cover instead is the exact call both join sites make
    // (`resolve_join_comms`), so a future refactor of either call site can't
    // silently swap the argument order or drop the operator half.

    #[test]
    fn join_charter_approved_on_a_permissive_operator_stays_approved() {
        let party = resolve_join_comms(crate::comms::CommsLevel::Approved, crate::comms::CommsLevel::Anyone);
        assert_eq!(party, crate::comms::Party::at(crate::comms::CommsLevel::Approved));
    }

    #[test]
    fn join_operator_blocked_beats_a_charter_anyone() {
        let party = resolve_join_comms(crate::comms::CommsLevel::Anyone, crate::comms::CommsLevel::Blocked);
        assert_eq!(party, crate::comms::Party::at(crate::comms::CommsLevel::Blocked));
    }

    // ── Tier 3 S10a (G3b-1): the host seat's chat from this machine's household ──

    /// A machine with an admin, a child the admin has said may play here, and a hosted world
    /// whose seat 0 is that child (as `HostedServer::start` makes it for a signed-in host).
    fn child_hosting(tag: &str) -> (crate::admin::test_rig::Rig, nostr::Keys, nostr::PublicKey, HostedServer) {
        let mut rig = crate::admin::test_rig::Rig::new(tag);
        let admin = nostr::Keys::generate();
        rig.claim(&admin).unwrap();
        let child = nostr::Keys::generate().public_key();
        rig.add(&admin, crate::admin::Body::Approve { subject: child, contact: None }).unwrap();
        let mut hs = start_room_test_server(tag, 1);
        hs.server.players[0].verified_pubkey = Some(child.to_bytes());
        (rig, admin, child, hs)
    }

    #[test]
    fn a_revoked_grant_stops_at_once() {
        use crate::comms::CommsLevel;
        let (mut rig, admin, child, mut hs) = child_hosting("g3b-revoked");
        let now = crate::admin::test_rig::now();
        let kin = nostr::Keys::generate().public_key();
        let book = vec![crate::join_rules::tests::friend(kin.to_bytes(), crate::comms::Tier::Kin)];
        rig.grant(&admin, Some(child), crate::capability::Capability::ChatAnyone, crate::capability::GrantScope::Standing)
            .unwrap();
        rig.add(&admin, crate::admin::Body::Approve { subject: child, contact: Some(kin) }).unwrap();
        hs.resolve_host_seat_chat(rig.store.household(), &book, None, now);
        assert_eq!(hs.server.players[0].comms.level, CommsLevel::Anyone);
        assert_eq!(hs.server.players[0].tier_of(&kin.to_bytes()), crate::comms::Tier::Kin);

        // Each revoke re-resolves the seat at once, with no rejoin: the grant, then the approval.
        let ids: Vec<_> = crate::capability::grants(rig.store.household()).iter().map(|g| g.id()).collect();
        rig.add(&admin, crate::admin::Body::Revoke { record: ids[0] }).unwrap();
        hs.resolve_host_seat_chat(rig.store.household(), &book, None, now);
        assert_eq!(hs.server.players[0].comms.level, CommsLevel::Approved, "the grant is gone");
        let approval = rig
            .store
            .household()
            .records()
            .iter()
            .find(|r| matches!(r.body(), crate::admin::Body::Approve { contact: Some(c), .. } if *c == kin))
            .map(|r| r.id())
            .unwrap();
        rig.add(&admin, crate::admin::Body::Revoke { record: approval }).unwrap();
        hs.resolve_host_seat_chat(rig.store.household(), &book, None, now);
        assert_eq!(hs.server.players[0].tier_of(&kin.to_bytes()), crate::comms::Tier::Stranger, "no longer approved");

        // A limit is a change too.
        let off = [crate::capability::Limit::TypedChat].into_iter().collect();
        rig.add(&admin, crate::admin::Body::Limits { subject: Some(child), off, guests: None }).unwrap();
        hs.resolve_host_seat_chat(rig.store.household(), &book, None, now);
        assert_eq!(hs.server.players[0].comms.level, CommsLevel::Blocked);
    }

    /// Spec B §7.7 (decision 14): the hosting panel carries every operator control that is built
    /// (sign-in, the allow list, the block list, the chat level and `standing_deeds`), reads each from
    /// the live world, and its chat choice only tightens. A control left off the page, a page that
    /// reads somewhere else than the world, or a chat button that loosens fails here.
    #[test]
    fn the_hosting_panel_reaches_every_built_operator_control() {
        use crate::comms::CommsLevel;
        use crate::hosting_panel::{self as panel, Control};
        // The built set is §7.7's: sign-in, the allow and block lists, chat level, standing_deeds, and (Tier 3
        // S11 H4) plans_from_outside and the refused marks.
        assert_eq!(
            panel::CONTROLS.map(Control::label),
            ["Sign-in", "Allow list", "Block list", "Chat level", "Deeds to become of a place", "Plans from outside", "Refused marks"]
        );

        let mut hs = start_room_test_server("hosting-panel", 1);
        let (a, b, c) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        hs.set_access_policy(true, crate::access_policy::Allow::only([a, b]), vec![c]);
        let view = hs.hosting_view();
        assert!(view.signin_required);
        assert_eq!(view.allow_text(), "on, 2 listed", "the allow list is the world's own");
        assert_eq!(view.block_text(), "1 blocked", "and so is the block list");
        assert_eq!(view.chat, CommsLevel::Anyone, "an operator who has not tightened");

        let mut deeds = 3u8;
        let text = crate::hosting_panel::tests::drawn(Some(&view), &mut deeds);
        for control in panel::CONTROLS {
            assert!(text.iter().any(|t| t == control.label()), "{control:?} has a row: {text:?}");
        }
        for value in ["required", "on, 2 listed", "1 blocked", "everyone in the world", "3"] {
            assert!(text.iter().any(|t| t == value), "the row value {value:?} is shown: {text:?}");
        }

        // The chat choice reaches the world, tighten only.
        hs.tighten_chat_level(CommsLevel::Approved);
        assert_eq!(hs.hosting_view().chat, CommsLevel::Approved);
        hs.tighten_chat_level(CommsLevel::Anyone);
        assert_eq!(hs.hosting_view().chat, CommsLevel::Approved, "a looser ask changes nothing");
        hs.tighten_chat_level(CommsLevel::Blocked);
        assert_eq!(hs.hosting_view().chat, CommsLevel::Blocked);

        // A world closed by its host's household says so; the page reads that from the world too.
        assert!(!view.closed);
        hs.close_to_joiners();
        let closed = hs.hosting_view();
        assert!(closed.closed);
        assert_eq!(closed.allow_text(), "on, nobody listed (nobody can join)");
        let text = crate::hosting_panel::tests::drawn(Some(&closed), &mut deeds);
        assert!(text.iter().any(|t| t == panel::CLOSED), "the closed line is shown: {text:?}");
    }

    #[test]
    fn an_operator_can_still_tighten_chat() {
        use crate::comms::CommsLevel;
        let (mut rig, admin, child, mut hs) = child_hosting("g3b-operator");
        let now = crate::admin::test_rig::now();
        rig.grant(&admin, Some(child), crate::capability::Capability::ChatAnyone, crate::capability::GrantScope::Standing)
            .unwrap();
        hs.set_chat_level(CommsLevel::Approved);
        hs.resolve_host_seat_chat(rig.store.household(), &[], None, now);
        assert_eq!(hs.server.players[0].comms.level, CommsLevel::Approved, "the operator caps the grant");
        hs.set_chat_level(CommsLevel::Blocked);
        hs.resolve_host_seat_chat(rig.store.household(), &[], None, now);
        assert_eq!(hs.server.players[0].comms.level, CommsLevel::Blocked);
        // An operator who declines to tighten grants nothing.
        let (mut rig, _admin, _child, mut hs) = child_hosting("g3b-operator-open");
        hs.set_chat_level(CommsLevel::Anyone);
        hs.resolve_host_seat_chat(rig.store.household(), &[], None, now);
        assert_eq!(hs.server.players[0].comms.level, CommsLevel::Approved);
    }

    // ── World chat §4: the room plug, wired to `HostedServer` ──
    //
    // `world_room.rs` already covers `should_mirror_out`/`should_mirror_in` as
    // pure functions. What these cover instead is the WIRING: that
    // `handle_chat_say_packet`/`poll_room` actually call them with the right
    // arguments and turn the result into real sends — with a `FakeRoom` test
    // double so none of it touches Node, a relay or a network.

    use crate::transport::ClientTransport;
    use crate::world_room::{InboundLine, LinkError, RoomConfig, RoomError, RosterMember, WorldRoom};

    /// A test double for the seam, mirroring `world_room::tests::FakeRoom` but
    /// with `post()` reporting through a channel so a test can observe what was
    /// posted without needing to downcast the trait object back out of
    /// `HostedServer.world_room`.
    struct FakeRoom {
        posted: mpsc::Sender<String>,
        inbox: Vec<InboundLine>,
        members: Vec<RosterMember>,
    }

    impl WorldRoom for FakeRoom {
        fn start(&mut self, cfg: &RoomConfig) -> Result<(), RoomError> {
            // Deliberately does NOT check the link policy — same as
            // `world_room::tests::FakeRoom` — so a test can tell whether the
            // REFUSAL came from `HostedServer`'s own gate rather than from
            // whatever the implementation behind the trait happens to check.
            crate::world_room::lint_relays(&cfg.relays).map_err(RoomError::Relays)?;
            Ok(())
        }
        fn post(&mut self, line: &crate::world_room::OutboundLine) -> Result<(), RoomError> {
            let _ = self.posted.send(line.text.clone());
            Ok(())
        }
        fn poll(&mut self) -> Vec<InboundLine> {
            std::mem::take(&mut self.inbox)
        }
        fn members(&self) -> Vec<RosterMember> {
            self.members.clone()
        }
        fn stop(&mut self) -> Result<(), RoomError> {
            Ok(())
        }
    }

    fn fake_room(inbox: Vec<InboundLine>) -> (Box<dyn WorldRoom + Send>, mpsc::Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        (
            Box::new(FakeRoom { posted: tx, inbox, members: Vec::new() }),
            rx,
        )
    }

    /// A world name unique enough that parallel test threads never collide on
    /// disk, matching `test_integration/late_join.rs`'s "must not exist on
    /// disk" requirement. `WebSocket { port: 0 }` + 0 remote players spawns no
    /// accept thread and no socket at all.
    pub(super) fn start_room_test_server(tag: &str, num_local: usize) -> HostedServer {
        let world = format!("test-room-wiring-{}-{tag}", std::process::id());
        let mut hs = HostedServer::start(num_local, world, 42, 0, RemoteTransport::WebSocket { port: 0 })
            .expect("hosted server starts");
        // These fixtures exercise room, session and inventory contracts.
        // Worldgen wildlife and its eggs are unrelated conservation inputs.
        hs.server.ecs.clear();
        hs
    }

    /// A room whose members are the speaker's own kin: the line IS posted.
    #[test]
    fn outbound_line_from_kin_room_member_is_posted() {
        let mut hs = start_room_test_server("kin", 1);
        let member_pk = [7u8; 32];
        hs.server.players[0].comms = crate::comms::Party::at(crate::comms::CommsLevel::Approved);
        hs.server.players[0].contacts.insert(member_pk, crate::comms::Tier::Kin);
        hs.room_members = vec![RosterMember {
            participant: hex::encode(member_pk),
            name: Some("Mum".to_string()),
            agent: false,
        }];
        let (room, rx) = fake_room(Vec::new());
        hs.world_room = Some(room);

        hs.mirror_outbound_to_room(0, "hello family");

        assert_eq!(rx.try_recv().as_deref(), Ok("hello family"));
    }

    /// An `Approved` speaker's room is full of strangers: the line is NOT
    /// posted — the room is a member of the conversation, not a bypass of it.
    #[test]
    fn outbound_line_from_approved_speaker_to_a_stranger_room_is_not_posted() {
        let mut hs = start_room_test_server("strangers", 1);
        let member_pk = [8u8; 32];
        hs.server.players[0].comms = crate::comms::Party::at(crate::comms::CommsLevel::Approved);
        // No contacts entry for member_pk: falls back to Stranger.
        hs.room_members = vec![RosterMember {
            participant: hex::encode(member_pk),
            name: None,
            agent: false,
        }];
        let (room, rx) = fake_room(Vec::new());
        hs.world_room = Some(room);

        hs.mirror_outbound_to_room(0, "crew chat");

        assert!(rx.try_recv().is_err(), "a stranger room must not receive the line");
    }

    /// An inbound room line reaches an `Anyone` listener and does not reach an
    /// `Approved` listener who has not ken'd the speaker — the room cannot
    /// bypass a ceiling by virtue of being a room.
    #[test]
    fn inbound_room_line_reaches_anyone_but_not_an_unkenned_approved_listener() {
        let mut hs = start_room_test_server("inbound", 2);
        hs.server.players[0].verified_pubkey = Some([1u8; 32]);
        hs.server.players[1].verified_pubkey = Some([2u8; 32]);
        hs.server.players[0].comms = crate::comms::Party::at(crate::comms::CommsLevel::Anyone);
        hs.server.players[1].comms = crate::comms::Party::at(crate::comms::CommsLevel::Approved);
        let speaker_hex = hex::encode([9u8; 32]);
        let (room, _rx) = fake_room(vec![InboundLine {
            from: speaker_hex,
            name: Some("Guest".to_string()),
            text: "hi from the room".to_string(),
        }]);
        hs.world_room = Some(room);

        hs.poll_room();

        let got_room_line = |t: &ChannelClientTransport| -> bool {
            while let Some(pkt) = t.try_recv_from_server() {
                if let Some((ptype, payload)) = protocol::deserialize_header(&pkt)
                    && ptype == protocol::PacketType::ChatDeliver
                    && let Ok(cd) = protocol::safe_deserialize::<protocol::ChatDeliverPacket>(payload)
                    && cd.kind == protocol::ChatWireKind::Room
                {
                    return true;
                }
            }
            false
        };
        assert!(got_room_line(&hs.local_transports[0]), "an Anyone listener must hear the room");
        assert!(
            !got_room_line(&hs.local_transports[1]),
            "an Approved listener who hasn't ken'd the speaker must not hear the room"
        );
    }

    /// Audit 2026-09-27: a guest, a split-screen seat and an unsigned slot 0
    /// all defaulted to `Anyone`, and `poll_room` never checked for a verified
    /// key — so room lines from strangers reached exactly the players §3.5
    /// excludes. By default nobody unverified hears the room; even an
    /// unverified seat forced to `Anyone` doesn't.
    #[test]
    fn inbound_room_lines_never_reach_an_unverified_seat() {
        let mut hs = start_room_test_server("guest-default", 2);
        // Slot 1: split-screen seat at its default level.
        assert_eq!(hs.server.players[1].comms.level, crate::comms::CommsLevel::Blocked);
        // Slot 0: unsigned, but somehow at Anyone — still no key, no chat.
        hs.server.players[0].verified_pubkey = None;
        hs.server.players[0].comms = crate::comms::Party::at(crate::comms::CommsLevel::Anyone);
        let (room, _rx) = fake_room(vec![InboundLine {
            from: hex::encode([9u8; 32]),
            name: Some("Stranger".to_string()),
            text: "hello".to_string(),
        }]);
        hs.world_room = Some(room);
        hs.poll_room();
        for t in &hs.local_transports {
            while let Some(pkt) = t.try_recv_from_server() {
                let (ptype, _) = protocol::deserialize_header(&pkt).unwrap();
                assert_ne!(ptype, protocol::PacketType::ChatDeliver, "no room line to an unverified seat");
            }
        }
    }

    /// Serialises the two `/room join` refusal tests below, which are the
    /// only tests in the crate touching `AXENSTAX_ROOM_RELAYS` — a shared
    /// process-global, so they must not run concurrently with each other.
    static ROOM_RELAYS_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// `/room join` with no relays configured refuses — never falling back to
    /// kithmoot's own default list, which begins with our relay (§4.4).
    /// `lint_relays` produces the refusal message; this test pins that
    /// `HostedServer::room_join_with` actually reaches it.
    #[test]
    fn room_join_with_no_relay_env_refuses_naming_the_problem() {
        let _guard = ROOM_RELAYS_ENV_LOCK.lock().unwrap();
        // SAFETY: serialised by ROOM_RELAYS_ENV_LOCK; no other test touches
        // this var concurrently.
        unsafe { std::env::remove_var("AXENSTAX_ROOM_RELAYS") };
        let mut hs = start_room_test_server("join-no-relays", 1);
        let (room, _rx) = fake_room(Vec::new());

        let err = hs
            .room_join_with(room, "https://example.org/j/#owned-by-members", "Host")
            .unwrap_err();

        match &err {
            RoomError::Relays(relay_err) => {
                assert!(relay_err.message().contains("Supply your own"));
            }
            other => panic!("expected a relay refusal, got {other:?}"),
        }
    }

    /// `/room join` with a link that doesn't carry `agents: "owned-by-members"`
    /// refuses, even when relays are fine — an unowned agent in a room with a
    /// child is an anonymous stranger with a language model attached (§4.3).
    #[test]
    fn room_join_with_a_link_missing_owned_by_members_refuses() {
        let _guard = ROOM_RELAYS_ENV_LOCK.lock().unwrap();
        // SAFETY: serialised by ROOM_RELAYS_ENV_LOCK; restored before unlock.
        unsafe { std::env::set_var("AXENSTAX_ROOM_RELAYS", "wss://nos.lol") };
        let mut hs = start_room_test_server("join-bad-link", 1);
        let (room, _rx) = fake_room(Vec::new());

        let err = hs.room_join_with(room, "https://example.org/j/#nope", "Host").unwrap_err();

        unsafe { std::env::remove_var("AXENSTAX_ROOM_RELAYS") };
        assert_eq!(err, RoomError::Link(LinkError::AgentsNotOwned));
    }

    // ── World chat §4.6: players are told (owner decision 2026-12-08) ────────

    /// Every `ChatDeliver` waiting on a host seat's loopback.
    fn delivered(t: &ChannelClientTransport) -> Vec<protocol::ChatDeliverPacket> {
        let mut out = Vec::new();
        while let Some(pkt) = t.try_recv_from_server() {
            if let Some((ptype, payload)) = protocol::deserialize_header(&pkt)
                && ptype == protocol::PacketType::ChatDeliver
                && let Ok(cd) = protocol::safe_deserialize::<protocol::ChatDeliverPacket>(payload)
            {
                out.push(cd);
            }
        }
        out
    }

    /// A guest joiner, joined through `tick()` over the channel transport.
    fn notice_joiner(hs: &mut HostedServer) -> crate::remote_client::RemoteClient {
        let client = hs.attach_test_remote();
        let mut rc = crate::remote_client::RemoteClient::from_transport(
            Box::new(client),
            crate::remote_client::build_join_request_guest("Joiner", 0),
            None,
        );
        hs.tick();
        rc.poll();
        hs.tick();
        rc.poll();
        assert!(rc.pending_joined_world.take().is_some(), "the joiner is in");
        rc
    }

    /// What a player's chat panel shows after the lines it was delivered.
    fn notice_after(lines: &[protocol::ChatDeliverPacket]) -> Option<&'static str> {
        let mut chat = crate::chat_ui::ChatState::new();
        chat.note_room_flags(lines.iter().map(|l| l.room_shared));
        chat.room_notice()
    }

    fn has_line(lines: &[protocol::ChatDeliverPacket], text: &str, shared: bool) -> bool {
        lines.iter().any(|l| l.kind == protocol::ChatWireKind::System && l.text == text && l.room_shared == shared)
    }

    /// A room attached: the host's seat and a joiner already in are told by a system line that
    /// carries the flag, and both panels show the notice; a joiner arriving later is told on join;
    /// removing the room tells everyone and clears the notice.
    #[test]
    fn room_notice_reaches_every_seat_and_a_late_joiner_and_clears_on_leave() {
        let _guard = ROOM_RELAYS_ENV_LOCK.lock().unwrap();
        // SAFETY: serialised by ROOM_RELAYS_ENV_LOCK; restored before unlock.
        unsafe { std::env::set_var("AXENSTAX_ROOM_RELAYS", "wss://nos.lol") };
        let mut hs = start_room_test_server("notice", 1);
        let mut early = notice_joiner(&mut hs);
        let _ = delivered(&hs.local_transports[0]);
        early.pending_chat.clear();
        assert!(!hs.room_shared());

        let (room, _rx) = fake_room(Vec::new());
        let joined = hs.room_join_with(room, "https://example.org/j/#owned-by-members", "Host");
        unsafe { std::env::remove_var("AXENSTAX_ROOM_RELAYS") };
        joined.expect("the room attaches");
        assert!(hs.room_shared());

        let host = delivered(&hs.local_transports[0]);
        assert!(has_line(&host, crate::chat_ui::ROOM_ATTACHED_LINE, true), "the host's seat is told: {host:?}");
        assert_eq!(notice_after(&host), Some(crate::chat_ui::ROOM_NOTICE));
        hs.tick();
        early.poll();
        let early_lines = std::mem::take(&mut early.pending_chat);
        assert!(has_line(&early_lines, crate::chat_ui::ROOM_ATTACHED_LINE, true), "a joiner is told: {early_lines:?}");
        assert_eq!(notice_after(&early_lines), Some(crate::chat_ui::ROOM_NOTICE));

        let mut late = notice_joiner(&mut hs);
        let late_lines = std::mem::take(&mut late.pending_chat);
        assert!(has_line(&late_lines, crate::chat_ui::ROOM_SHARED_ON_JOIN_LINE, true), "a late joiner is told on join: {late_lines:?}");
        assert_eq!(notice_after(&late_lines), Some(crate::chat_ui::ROOM_NOTICE));

        hs.room_leave().expect("the room is removed");
        assert!(!hs.room_shared());
        let host = delivered(&hs.local_transports[0]);
        assert!(has_line(&host, crate::chat_ui::ROOM_DETACHED_LINE, false), "the host's seat is told it stopped: {host:?}");
        hs.tick();
        for rc in [&mut early, &mut late] {
            rc.poll();
            let lines = std::mem::take(&mut rc.pending_chat);
            assert!(has_line(&lines, crate::chat_ui::ROOM_DETACHED_LINE, false), "each joiner is told it stopped: {lines:?}");
            let mut chat = crate::chat_ui::ChatState::new();
            chat.note_room_flags([true]);
            chat.note_room_flags(lines.iter().map(|l| l.room_shared));
            assert_eq!(chat.room_notice(), None, "the notice clears");
        }
        // Leaving twice says nothing more.
        hs.room_leave().unwrap();
        assert!(delivered(&hs.local_transports[0]).is_empty());
    }

    /// A world with no room: nobody is told anything about a room and no panel shows the notice.
    #[test]
    fn a_world_with_no_room_shows_no_notice() {
        let mut hs = start_room_test_server("no-notice", 1);
        let mut rc = notice_joiner(&mut hs);
        hs.tick();
        rc.poll();
        let host = delivered(&hs.local_transports[0]);
        let lines = std::mem::take(&mut rc.pending_chat);
        for l in host.iter().chain(lines.iter()) {
            assert!(!l.room_shared && !l.text.contains("outside the game"), "no room line: {l:?}");
        }
        assert_eq!(notice_after(&host), None);
        assert_eq!(notice_after(&lines), None);
        assert_eq!(crate::chat_ui::ChatState::new().room_notice(), None);
    }

    // ── Guardian copy GC-2: the name mark (protocol 117) ─────────────────────

    /// Every `ChatCopied` event waiting on a host seat's loopback, as (slot, on).
    fn copied_events(t: &ChannelClientTransport) -> Vec<(u32, bool)> {
        let mut out = Vec::new();
        while let Some(pkt) = t.try_recv_from_server() {
            if let Some((ptype, payload)) = protocol::deserialize_header(&pkt)
                && ptype == protocol::PacketType::PlayerEvent
                && let Ok(ev) = protocol::safe_deserialize::<protocol::PlayerEventPacket>(payload)
                && let protocol::PlayerEventType::ChatCopied { on } = ev.event
            {
                out.push((ev.player_index, on));
            }
        }
        out
    }

    /// A joiner says whether its chat is copied, as its client's input does (sent raw, with an
    /// explicit sequence number, so the test needs no personal window).
    fn joiner_says_copied(rc: &crate::remote_client::RemoteClient, tick: u64, on: bool) {
        let input = protocol::InputPacket { tick, health: 20.0, chat_copied: on, ..Default::default() };
        rc.send_raw(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
    }

    /// The host's own seat says, over its loopback, whether its chat is copied.
    fn host_says_copied(hs: &mut HostedServer, tick: u64, on: bool) {
        let input = protocol::InputPacket { tick, health: 20.0, chat_copied: on, ..Default::default() };
        hs.local_transports[0].send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput, &input));
        hs.tick();
    }

    /// A copied joiner's mark reaches the host's seat and every other joiner, a joiner arriving
    /// later hears of it on join, the host's own seat's mark reaches the joiners, a player who is not
    /// copied has none, and copy turning off clears it everywhere.
    #[test]
    fn the_name_mark_reaches_the_host_seat_and_joiners_and_clears_when_copy_turns_off() {
        let mut hs = start_room_test_server("gc2-mark", 1);
        let mut a = notice_joiner(&mut hs);
        let mut b = notice_joiner(&mut hs);
        let (ia, ib) = (a.player_index().unwrap(), b.player_index().unwrap());
        let _ = copied_events(&hs.local_transports[0]);
        hs.tick();
        b.poll();
        assert!(b.copied().is_empty(), "nobody is copied yet");

        joiner_says_copied(&a, 1001, true);
        hs.tick();
        assert!(hs.server.players[ia as usize].chat_copied);
        assert!(!hs.server.players[ib as usize].chat_copied, "a player who is not copied has no mark");
        assert_eq!(copied_events(&hs.local_transports[0]), vec![(ia, true)], "the host's seat hears of it");
        b.poll();
        assert!(b.copied().contains(&ia) && !b.copied().contains(&ib), "another joiner hears of it: {:?}", b.copied());

        // The host's own seat, over its loopback.
        host_says_copied(&mut hs, 1, true);
        assert!(hs.server.players[0].chat_copied);
        a.poll();
        b.poll();
        assert!(a.copied().contains(&0) && b.copied().contains(&0), "the host's seat's mark reaches the joiners");

        // A joiner arriving now hears of both.
        let late = notice_joiner(&mut hs);
        assert!(late.copied().contains(&ia) && late.copied().contains(&0), "a late joiner is told: {:?}", late.copied());
        assert!(!late.copied().contains(&ib));

        // Copy turns off: the mark clears.
        joiner_says_copied(&a, 1002, false);
        hs.tick();
        assert!(!hs.server.players[ia as usize].chat_copied);
        assert_eq!(copied_events(&hs.local_transports[0]), vec![(ia, false)]);
        b.poll();
        assert!(!b.copied().contains(&ia), "the mark clears for the other joiner");
        host_says_copied(&mut hs, 2, false);
        b.poll();
        assert!(b.copied().is_empty(), "the host's mark clears too");
        // An unchanged flag says nothing more.
        host_says_copied(&mut hs, 3, false);
        assert!(copied_events(&hs.local_transports[0]).is_empty());
    }

    /// A copied speaker's chat lines carry the mark (to a joiner and the host's seat alike), and the
    /// chat panel's line keeps it; a speaker who is not copied has none; System lines never do.
    /// A delivered player line as a screen that hears its speaker shows it (`chat_rules::Hearing::heard`).
    fn shown(d: &protocol::ChatDeliverPacket) -> crate::chat_rules::Heard {
        crate::chat_rules::Heard::Said {
            room: d.kind == protocol::ChatWireKind::Room,
            from: d.from_pubkey,
            name: d.from_name.clone(),
            text: d.text.clone(),
            copied: d.from_copied,
        }
    }

    #[test]
    fn a_copied_speakers_chat_line_carries_the_mark() {
        let mut hs = start_room_test_server("gc2-line", 1);
        let mut a = notice_joiner(&mut hs);
        let ia = a.player_index().unwrap() as usize;
        hs.server.players[ia].verified_pubkey = Some([5u8; 32]);
        hs.server.players[0].verified_pubkey = Some([6u8; 32]);
        hs.tick();
        a.poll();
        a.pending_chat.clear();
        let _ = delivered(&hs.local_transports[0]);

        // Not copied: no mark.
        hs.handle_chat_say_packet(ia, "hello");
        a.poll();
        let lines = std::mem::take(&mut a.pending_chat);
        let said = lines.iter().find(|l| l.kind == protocol::ChatWireKind::Player).expect("the echo");
        assert!(!said.from_copied, "a speaker who is not copied has no mark");
        assert!(!crate::GameState::chat_line_for_delivery(&shown(said), 0, None).copied);

        // Copied: the joiner's own line, and the host's seat's line on its loopback.
        joiner_says_copied(&a, 1003, true);
        hs.tick();
        hs.server.players[ia].chat_rate = crate::comms::RateLimiter::new();
        hs.handle_chat_say_packet(ia, "hello again");
        a.poll();
        let lines = std::mem::take(&mut a.pending_chat);
        let said = lines.iter().find(|l| l.kind == protocol::ChatWireKind::Player).expect("the echo");
        assert!(said.from_copied, "the copied speaker's line carries the mark");
        assert!(crate::GameState::chat_line_for_delivery(&shown(said), 0, None).copied, "the panel line keeps it");

        host_says_copied(&mut hs, 1, true);
        let _ = delivered(&hs.local_transports[0]);
        hs.handle_chat_say_packet(0, "from the host");
        let host = delivered(&hs.local_transports[0]);
        let said = host.iter().find(|l| l.kind == protocol::ChatWireKind::Player).expect("the host's echo");
        assert!(said.from_copied, "the host's seat's line carries the mark");

        // System lines never carry it.
        hs.send_chat_system(0, "a notice");
        let host = delivered(&hs.local_transports[0]);
        assert!(host.iter().all(|l| !l.from_copied));
    }

    // ── Join channel binding (audit fix B, protocol v63) ─────────────────────
    //
    // The origin the joiner signs is built by the CLIENT from its own
    // transport's channel binding, and the server recomputes it from ITS
    // transport. A relaying host holds two TLS sessions with different
    // exporters, so the victim's signature never matches the real host's.

    /// Drive one signed join through `tick()` on a server whose remote
    /// transport reports `server_binding`, with the joiner signing `origin`.
    /// `Ok(())` on JoinAccept, `Err(reason)` on JoinReject.
    fn signed_join_over_binding(
        tag: &str,
        server_binding: Option<[u8; 32]>,
        origin: &str,
    ) -> Result<(), String> {
        use crate::transport::ClientTransport as _;
        let mut hs = start_room_test_server(&format!("bind-{tag}"), 1);
        let client = hs.attach_test_remote_with_binding(server_binding);
        let chal = loop {
            let pkt = client.try_recv_from_server().expect("challenge issued on attach");
            let (ptype, payload) = protocol::deserialize_header(&pkt).unwrap();
            if ptype == protocol::PacketType::Challenge {
                break protocol::safe_deserialize::<protocol::ChallengePacket>(payload).unwrap();
            }
        };
        let ev = signed_auth_event([0x42; 32], &chal.nonce_hex, origin, current_unix_ts());
        let req = join_with_auth(ev, None);
        client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
        hs.tick();
        while let Some(pkt) = client.try_recv_from_server() {
            let Some((ptype, payload)) = protocol::deserialize_header(&pkt) else { continue };
            match ptype {
                protocol::PacketType::JoinAccept => return Ok(()),
                protocol::PacketType::JoinReject => {
                    let r: protocol::JoinRejectPacket = protocol::safe_deserialize(payload).unwrap();
                    return Err(r.reason);
                }
                _ => {}
            }
        }
        panic!("neither JoinAccept nor JoinReject after tick");
    }

    /// Sign and send a join for `seckey` over a transport with `binding`.
    pub(crate) fn send_signed_join(client: &ChannelClientTransport, seckey: [u8; 32], binding: Option<[u8; 32]>) {
        send_signed_join_via(client, seckey, binding, false);
    }

    /// [`send_signed_join`], saying whether the join is a ride through a Gate Arch (Tier 3 S12a, D6).
    pub(crate) fn send_signed_join_via(client: &ChannelClientTransport, seckey: [u8; 32], binding: Option<[u8; 32]>, via_gate: bool) {
        send_signed_join_from(client, seckey, binding, via_gate, None);
    }

    /// [`send_signed_join_via`], saying which host's world the rider came from (Tier 3 S12d).
    pub(crate) fn send_signed_join_from(
        client: &ChannelClientTransport,
        seckey: [u8; 32],
        binding: Option<[u8; 32]>,
        via_gate: bool,
        arriving_from: Option<[u8; 32]>,
    ) {
        use crate::transport::ClientTransport as _;
        let chal = loop {
            let pkt = client.try_recv_from_server().expect("challenge issued on attach");
            let (ptype, payload) = protocol::deserialize_header(&pkt).unwrap();
            if ptype == protocol::PacketType::Challenge {
                break protocol::safe_deserialize::<protocol::ChallengePacket>(payload).unwrap();
            }
        };
        let origin = crate::signet::join_origin(binding);
        let ev = signed_auth_event(seckey, &chal.nonce_hex, &origin, current_unix_ts());
        let req = protocol::JoinRequestPacket { via_gate, arriving_from, ..join_with_auth(ev, None) };
        client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
    }

    /// What a join sends before play can start: the `JoinAccept`, the whole
    /// window `Sync1` and the first personal snapshot `Personal2`.
    pub(crate) struct InitialPackets {
        pub(crate) accept: protocol::JoinAcceptPacket,
        pub(crate) sync: protocol::InventorySyncPacket,
        pub(crate) personal: protocol::PersonalSnapshot,
    }

    /// Drain everything `client` has been sent (after the join's tick) and
    /// keep the join's initial packets. A rejected join panics with its reason.
    pub(crate) fn initial_packets(client: &dyn crate::transport::ClientTransport) -> InitialPackets {
        let (mut accept, mut sync, mut personal) = (None, None, None);
        while let Some(bytes) = client.try_recv_from_server() {
            match protocol::deserialize_header(&bytes) {
                Some((protocol::PacketType::JoinAccept, body)) => {
                    assert!(accept.is_none(), "one JoinAccept");
                    accept = Some(protocol::safe_deserialize::<protocol::JoinAcceptPacket>(body).unwrap());
                }
                Some((protocol::PacketType::InventorySync, body)) if sync.is_none() => {
                    assert!(accept.is_some(), "Sync1 follows the JoinAccept");
                    sync = Some(protocol::safe_deserialize::<protocol::InventorySyncPacket>(body).unwrap());
                }
                Some((protocol::PacketType::PersonalSync, body)) => {
                    if let protocol::PersonalSyncPacket::Snapshot(snapshot) = protocol::safe_deserialize(body).unwrap()
                        && personal.is_none()
                    {
                        personal = Some(snapshot);
                    }
                }
                Some((protocol::PacketType::JoinReject, body)) => panic!(
                    "join rejected: {}",
                    protocol::safe_deserialize::<protocol::JoinRejectPacket>(body).unwrap().reason
                ),
                _ => {}
            }
        }
        InitialPackets {
            accept: accept.expect("join accepted"),
            sync: sync.expect("the join's initial Sync1"),
            personal: personal.expect("the join's initial Personal2"),
        }
    }

    /// Install a joiner's initial personal state as a real client does
    /// (Spec 04: Sync1 applies before Personal2 installs, then `Applied`),
    /// run `tick` once and check the server's personal delivery is
    /// initialised, so the joiner's requests are no longer held. Return the
    /// actual installed slot for tests that continue with this client.
    pub(crate) fn install_initial_personal(
        hs: &mut HostedServer,
        client: &dyn crate::transport::ClientTransport,
        initial: &InitialPackets,
        tick: impl FnOnce(&mut HostedServer),
    ) -> crate::player_slot::PlayerSlot {
        let InitialPackets { accept, sync, personal } = initial;
        let slot = accept.player_index as usize;
        assert!(sync.window_event < personal.window_event, "Sync1 precedes Personal2");
        assert!(!hs.server.players[slot].personal_delivery.initialised);
        let mut actor = crate::player_slot::PlayerSlot::new(slot, glam::Vec3::ZERO, 1.0);
        crate::inventory_sync::apply(
            &mut crate::window::WindowMut {
                inv: &mut actor.inventory,
                armour: &mut actor.armour_slots, offhand: &mut actor.offhand,
                cursor: &mut actor.crafting_ui.cursor_item,
                grid: &mut actor.crafting_ui.grid,
                container: None,
            },
            sync,
            &hs.server.registry,
            &mut Default::default(),
            &mut Default::default(),
            accept.inventory_mode,
        )
        .unwrap();
        let mut inbox = crate::personal_sync::Inbox::new(accept.action_session, accept.action_life);
        inbox.push(personal.clone()).unwrap();
        let acknowledgements = inbox.apply(personal.window_event, &mut actor).unwrap();
        assert_eq!(acknowledgements.len(), 1, "Personal2 is acknowledged once");
        client.send_to_server(&protocol::serialize_packet(
            protocol::PacketType::PersonalSync,
            &protocol::PersonalSyncPacket::Applied(acknowledgements[0]),
        ));
        tick(hs);
        let sp = &hs.server.players[slot];
        assert!(sp.personal_delivery.initialised, "the server took the joiner's Applied");
        assert!(sp.personal_delivery.quiescent(sp.personal.as_ref().expect("a personal holder"), sp.respawns));
        actor
    }

    /// The game loop's `apply_personal_inbox` for a test `RemoteClient`
    /// (no `GameState`): once its window has applied the initial Sync1,
    /// install what its personal inbox holds through the applied window
    /// frontier (into a throwaway slot) and send each `Applied`.
    pub(crate) fn client_apply_personal(rc: &mut crate::remote_client::RemoteClient) {
        let mut actor = crate::player_slot::PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        client_apply_personal_to(rc, &mut actor);
    }

    /// Install only the snapshots whose numbered events this client has applied.
    pub(crate) fn client_apply_personal_to(
        rc: &mut crate::remote_client::RemoteClient,
        actor: &mut crate::player_slot::PlayerSlot,
    ) -> usize {
        if rc.initial_personal_window_waits() {
            return 0;
        }
        let events = rc.applied_window_event();
        let Some(inbox) = rc.personal_inbox.as_mut() else { return 0 };
        if inbox.pending_count() == 0 {
            return 0;
        }
        let batch = inbox
            .prepare_apply(events, actor, (0, 0))
            .expect("the personal inbox applies")
            .commit();
        for wire in batch.wires() {
            rc.send_raw(wire);
        }
        batch.count()
    }

    /// A test `RemoteClient`'s initial personal installation, as the game
    /// loop does it, for a client that has polled its join but applied no
    /// window event: Sync1 applies (and is noted), Personal2's numbered
    /// event is noted, the personal inbox installs and `Applied` goes out.
    /// One `tick` later the server's personal delivery is initialised.
    pub(crate) fn install_client_initial_personal(
        rc: &mut crate::remote_client::RemoteClient,
        hs: &mut HostedServer,
        slot: usize,
        tick: impl FnOnce(&mut HostedServer),
    ) -> crate::player_slot::PlayerSlot {
        use crate::remote_client::RequestOutcome;
        let sync = rc
            .pending_outcomes
            .iter()
            .find_map(|o| match o {
                RequestOutcome::Sync(sync) => Some(sync.clone()),
                _ => None,
            })
            .expect("the join's initial Sync1");
        let personal = rc
            .pending_outcomes
            .iter()
            .find_map(|o| match o {
                RequestOutcome::PersonalSync { window_event, .. } => Some(*window_event),
                _ => None,
            })
            .expect("the join's initial Personal2");
        assert!(sync.window_event < personal, "Sync1 precedes Personal2");
        rc.pending_outcomes
            .retain(|o| !matches!(o, RequestOutcome::Sync(_) | RequestOutcome::PersonalSync { .. }));
        let mut actor = crate::player_slot::PlayerSlot::new(0, glam::Vec3::ZERO, 1.0);
        crate::inventory_sync::apply(
            &mut crate::window::WindowMut {
                inv: &mut actor.inventory,
                armour: &mut actor.armour_slots, offhand: &mut actor.offhand,
                cursor: &mut actor.crafting_ui.cursor_item,
                grid: &mut actor.crafting_ui.grid,
                container: None,
            },
            &sync,
            &hs.server.registry,
            &mut Default::default(),
            &mut Default::default(),
            rc.inventory_mode,
        )
        .expect("Sync1 applies");
        rc.note_initial_personal_window_applied(sync.window_event, sync.locks);
        rc.note_window_event(sync.window_event);
        rc.note_window_event(personal);
        client_apply_personal_to(rc, &mut actor);
        assert!(rc.personal_ready(), "the client installed its personal state");
        tick(hs);
        assert!(hs.server.players[slot].personal_delivery.initialised, "the server took Applied");
        actor
    }

    /// After the join's tick: collect the initial packets, install them
    /// (one more `tick`) and return the `JoinAccept`.
    pub(crate) fn join_installed(
        hs: &mut HostedServer,
        client: &dyn crate::transport::ClientTransport,
        tick: impl FnOnce(&mut HostedServer),
    ) -> protocol::JoinAcceptPacket {
        let initial = initial_packets(client);
        install_initial_personal(hs, client, &initial, tick);
        initial.accept
    }

    #[test]
    fn sidecar_signed_reconnect_restores_window_vitals_and_spawn_in_join_accept() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-reconnect");
        let mut hs = start_room_test_server("sidecar", 0);
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        let first = hs.attach_test_remote_with_binding(Some([17;32]));
        send_signed_join(&first, [66;32], Some([17;32])); hs.tick();
        let i = hs.server.players.len()-1;
        hs.server.players[i].inventory.set_slot(7, Some(crate::item::ItemStack::new_block(crate::block::STONE, 5)));
        hs.server.players[i].cursor = Some(crate::item::ItemStack::new_block(crate::block::DIRT, 2));
        hs.server.players[i].craft_grid[1][2] = Some(crate::item::ItemStack::new_material(crate::item::MaterialId::Diamond, 3));
        hs.server.players[i].combat.health = 8.0; hs.server.players[i].combat.hunger = 9;
        // A spot a body can stand on: the restore keeps it as it is (`spawn_safety`).
        let spawn = hs.server.safe_spawn_loading(glam::Vec3::new(10.5, 80.0, 20.5), true); hs.server.players[i].spawn_pos = spawn;
        let expected = crate::inventory_sync::packet(&crate::window_events::effective_window(&hs.server.players[i]),&Default::default(),1);
        // Left where no body can stand, so this is the path to the saved spawn.
        // Where a body goes when it can is `test_integration::clock_save`.
        hs.server.players[i].player.pos = glam::Vec3::new(10.5, 3.0, 20.5);
        let second = hs.attach_test_remote_with_binding(Some([34;32]));
        send_signed_join(&second, [66;32], Some([34;32])); hs.tick();
        let i = hs.server.players.len()-1;
        assert_eq!(hs.server.players[i].spawn_pos, spawn);
        assert_eq!(hs.server.players[i].player.pos, spawn);
        assert_eq!(hs.server.players[i].combat.hunger, 9);
        let mut accept = None; let mut sync = None;
        while let Some(pkt) = second.try_recv_from_server() {
            let Some((kind, bytes)) = protocol::deserialize_header(&pkt) else { continue; };
            match kind {
                protocol::PacketType::JoinAccept => accept = Some(protocol::safe_deserialize::<protocol::JoinAcceptPacket>(bytes).unwrap()),
                protocol::PacketType::InventorySync => sync = Some(protocol::safe_deserialize::<protocol::InventorySyncPacket>(bytes).unwrap()),
                _ => {}
            }
        }
        let accept = accept.unwrap(); assert_eq!([accept.spawn_x, accept.spawn_y, accept.spawn_z], spawn.to_array());
        assert_eq!(sync.unwrap(), expected);
        assert_eq!(crate::inventory_sync::packet(&crate::window_events::effective_window(&hs.server.players[i]),&Default::default(),1), expected);
        assert!((hs.server.players[i].combat.health - 8.0).abs() < 0.01);
    }

    /// v101 (off-hand plan, slice 2) — a returning joiner's off-hand comes
    /// back with the rest of its window: the sidecar (v6) holds it and the
    /// join sync names it (`WireWindowSlot::Offhand`).
    #[test]
    fn the_off_hand_survives_leave_and_a_signed_reconnect_and_is_named_in_the_join_sync() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-offhand-reconnect");
        let mut hs = start_room_test_server("sidecar-offhand", 0);
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        let first = hs.attach_test_remote_with_binding(Some([17;32]));
        send_signed_join(&first, [66;32], Some([17;32])); hs.tick(); join_installed(&mut hs, &first, HostedServer::tick);
        let i = hs.server.players.len()-1;
        let torch = crate::item::ItemStack::new_block(crate::block::TORCH, 5);
        hs.server.players[i].offhand = Some(torch.clone());
        hs.server.players[i].inventory.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::STONE, 3)));
        let expected = crate::inventory_sync::packet(&crate::window_events::effective_window(&hs.server.players[i]),&Default::default(),1);
        assert!(expected.slots.iter().any(|(slot, stack)| *slot == protocol::WireWindowSlot::Offhand && stack.is_some()), "the sync names the off-hand");
        // The pending departure holds the off-hand until admission or save.
        hs.release_slot(i, None);
        assert_eq!(hs.server.load_joiner(i).unwrap().window().unwrap().offhand, Some(torch.clone()));
        let second = hs.attach_test_remote_with_binding(Some([34;32]));
        send_signed_join(&second, [66;32], Some([34;32])); hs.tick();
        let i = hs.server.players.len()-1;
        let mut sync = None;
        while let Some(pkt) = second.try_recv_from_server() {
            let Some((kind, bytes)) = protocol::deserialize_header(&pkt) else { continue; };
            if kind == protocol::PacketType::InventorySync { sync = Some(protocol::safe_deserialize::<protocol::InventorySyncPacket>(bytes).unwrap()); }
        }
        assert_eq!(sync.unwrap(), expected, "the same window, off-hand included");
        assert_eq!(crate::window_events::effective_window(&hs.server.players[i]).offhand, Some(torch), "and the server's copy holds it again, once the sync is acknowledged");
    }

    /// A returning joiner whose saved spawn point needs a fix-up (a bed under
    /// a low ceiling, say) is stood on clear ground, but the saved spawn point
    /// itself is kept: it is not moved for good (`spawn_safety`).
    #[test]
    fn a_restore_that_fixes_up_the_body_keeps_the_saved_spawn_point() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-restore-keeps-spawn");
        let mut hs = start_room_test_server("sidecar-keeps-spawn", 0);
        hs.server.difficulty = crate::survival::Difficulty::Peaceful;
        let first = hs.attach_test_remote_with_binding(Some([18;32]));
        send_signed_join(&first, [67;32], Some([18;32])); hs.tick();
        let i = hs.server.players.len()-1;
        // Deep in the ground: no body can stand there.
        let saved = glam::Vec3::new(10.5, 3.0, 20.5);
        assert_ne!(hs.server.safe_spawn_loading(saved, true), saved, "the spot needs a fix-up");
        hs.server.players[i].spawn_pos = saved;
        // The body too, so the record's position fails its check and this is
        // the path to the spawn.
        hs.server.players[i].player.pos = saved;
        let second = hs.attach_test_remote_with_binding(Some([35;32]));
        send_signed_join(&second, [67;32], Some([35;32])); hs.tick();
        let i = hs.server.players.len()-1;
        let body = hs.server.players[i].player.pos;
        assert_ne!(body, saved, "the body was stood on clear ground");
        assert_eq!(hs.server.players[i].spawn_pos, saved, "the saved spawn point is unchanged");
        let mut accept = None;
        while let Some(pkt) = second.try_recv_from_server() {
            if let Some((protocol::PacketType::JoinAccept, bytes)) = protocol::deserialize_header(&pkt) {
                accept = Some(protocol::safe_deserialize::<protocol::JoinAcceptPacket>(bytes).unwrap());
            }
        }
        let accept = accept.unwrap();
        assert_eq!([accept.spawn_x, accept.spawn_y, accept.spawn_z], body.to_array(), "the client starts where the body stands");
    }

    /// The packets of `kind` waiting for `client`, decoded.
    fn oc_received<T: serde::de::DeserializeOwned>(client: &ChannelClientTransport, kind: protocol::PacketType) -> Vec<T> {
        use crate::transport::ClientTransport as _;
        let mut out = Vec::new();
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((k, bytes)) = protocol::deserialize_header(&pkt) && k == kind {
                out.push(protocol::safe_deserialize::<T>(bytes).unwrap());
            }
        }
        out
    }

    fn oc_stone_correction(take: bool) -> crate::window_ops::Correction {
        let stone = crate::item::ItemStack::new_block(crate::block::STONE, 1);
        let delta = if take {
            crate::container_window::ItemDelta { take: vec![(0, stone)], give: vec![] }
        } else {
            crate::container_window::ItemDelta { take: vec![], give: vec![stone] }
        };
        crate::window_ops::Correction {
            client: delta.clone(),
            own: Some(delta),
            view: crate::window_ops::ViewEvent::Sets { sets: Vec::new(), furnace: None },
        }
    }

    /// OC — the C3d counterexample, inverted on the real paths: a numbered
    /// correction take of an absent Stone leaves debt 1; the reconnect saves
    /// it (capture → bincode → file), loads it and sends the real join sync,
    /// which gives debt 1 to the server's copy AND carries it in the
    /// `InventorySync`; the next identical correction give pays it on both
    /// copies (the client's through its own Sync apply and slot-set apply), so
    /// it never lands as a free Stone.
    #[test]
    fn oc_unpaid_correction_debt_survives_reconnect_on_both_copies() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("oc-reconnect");
        let mut hs = start_room_test_server("oc-reconnect", 0);
        let first = hs.attach_test_remote_with_binding(Some([17; 32]));
        send_signed_join(&first, [66; 32], Some([17; 32]));
        hs.tick();
        let i = hs.server.players.len() - 1;
        let stone = crate::item::Item::Block(crate::block::STONE);
        let n = hs.send_test_correction(i, oc_stone_correction(true));
        crate::window_events::apply_through(&mut hs.server.players[i], n, hs.server.tick_counter);
        assert_eq!(hs.server.players[i].window_events.debt.owed(&stone), 1);
        while first.try_recv_from_server().is_some() {}
        // Reconnect: the old slot is released (saved), the new one loads it.
        let second = hs.attach_test_remote_with_binding(Some([34; 32]));
        send_signed_join(&second, [66; 32], Some([34; 32]));
        hs.tick();
        let j = hs.server.players.len() - 1;
        let syncs: Vec<protocol::InventorySyncPacket> = oc_received(&second, protocol::PacketType::InventorySync);
        assert_eq!(syncs.len(), 1, "the join sync");
        let sync = &syncs[0];
        let registry = crate::block::BlockRegistry::new();
        assert_eq!(
            crate::container_window::CorrectionDebt::from_wire(&sync.owed, &registry).unwrap().owed(&stone),
            1,
            "the InventorySync carries the debt"
        );
        crate::window_events::apply_through(&mut hs.server.players[j], sync.window_event, hs.server.tick_counter);
        assert_eq!(hs.server.players[j].window_events.debt.owed(&stone), 1, "the join's Replace gives the server copy the debt");
        // The client's copy, by its own apply of that Sync.
        let mut inv = crate::inventory::Inventory::new_client();
        let (mut armour, mut cursor, mut grid) = ([None; 4], None, Default::default());
        let mut client_debt = crate::container_window::CorrectionDebt::default();
        crate::inventory_sync::apply(
            &mut crate::window::WindowMut { inv: &mut inv, armour: &mut armour, cursor: &mut cursor, grid: &mut grid, container: None, offhand: &mut None },
            sync,
            &registry,
            &mut crate::use_edits::SentUses::default(),
            &mut client_debt,
            crate::action_identity::InventoryMode::Mirror,
        )
        .unwrap();
        assert_eq!(client_debt.owed(&stone), 1, "the client's Sync apply installs it");
        // The later identical correction give pays it on both copies.
        let n = hs.send_test_correction(j, oc_stone_correction(false));
        let sets: Vec<protocol::WindowSlotSetPacket> = oc_received(&second, protocol::PacketType::WindowSlotSet);
        assert_eq!(sets.len(), 1);
        crate::container_window::apply_slot_set(
            &mut crate::window::WindowMut { inv: &mut inv, armour: &mut armour, cursor: &mut cursor, grid: &mut grid, container: None, offhand: &mut None },
            &sets[0],
            &registry,
            &mut client_debt,
        );
        crate::window_events::apply_through(&mut hs.server.players[j], n, hs.server.tick_counter);
        let has_stone = |inv: &crate::inventory::Inventory| inv.slots_iter().flatten().any(|s| s.item == stone);
        assert!(!has_stone(&hs.server.players[j].inventory), "the give pays the carried debt on the server copy");
        assert!(!has_stone(&inv), "and on the client copy");
        assert!(hs.server.players[j].window_events.debt.is_empty() && client_debt.is_empty());
    }

    /// OC — death clears the correction debt on both copies (accepted Mirror
    /// behaviour, kept and pinned): its `Replace` and its `InventorySync`
    /// carry none.
    #[test]
    fn oc_death_replace_clears_both_copies_debt() {
        let _g = crate::save::WorldsRootGuard::new("oc-death");
        let mut hs = start_room_test_server("oc-death", 0);
        let client = hs.attach_test_remote_with_binding(Some([17; 32]));
        send_signed_join(&client, [66; 32], Some([17; 32]));
        hs.tick();
        let i = hs.server.players.len() - 1;
        let stone = crate::item::Item::Block(crate::block::STONE);
        let n = hs.send_test_correction(i, oc_stone_correction(true));
        crate::window_events::apply_through(&mut hs.server.players[i], n, hs.server.tick_counter);
        assert_eq!(hs.server.players[i].window_events.debt.owed(&stone), 1);
        let _: Vec<protocol::WindowSlotSetPacket> = oc_received(&client, protocol::PacketType::WindowSlotSet);
        hs.server.players[i].combat.die(crate::survival::DamageCause::Generic);
        hs.handle_joiner_deaths();
        let syncs: Vec<protocol::InventorySyncPacket> = oc_received(&client, protocol::PacketType::InventorySync);
        assert_eq!(syncs.len(), 1, "the death sync");
        assert!(syncs[0].owed.is_empty(), "the death InventorySync carries no debt");
        crate::window_events::apply_through(&mut hs.server.players[i], syncs[0].window_event, hs.server.tick_counter);
        assert!(hs.server.players[i].window_events.debt.is_empty(), "the death Replace clears the server copy's debt");
        let mut inv = crate::inventory::Inventory::new_client();
        let (mut armour, mut cursor, mut grid) = ([None; 4], None, Default::default());
        let mut client_debt = crate::container_window::CorrectionDebt::from_entries(vec![(stone, 1)]).unwrap();
        crate::inventory_sync::apply(
            &mut crate::window::WindowMut { inv: &mut inv, armour: &mut armour, cursor: &mut cursor, grid: &mut grid, container: None, offhand: &mut None },
            &syncs[0],
            &crate::block::BlockRegistry::new(),
            &mut crate::use_edits::SentUses::default(),
            &mut client_debt,
            crate::action_identity::InventoryMode::Mirror,
        )
        .unwrap();
        assert!(client_debt.is_empty(), "and the client's");
    }

    /// OC review M1 — a record can owe an item the wire can't carry (a tool
    /// at durability 0; the save format holds it exactly, no window clamps
    /// it on restore). The real join leaves it out of BOTH copies (the
    /// server's `Replace` and the `InventorySync`) while keeping the entry the
    /// wire does carry, and marks the session `Incomplete(Overflow)`
    /// (`send_inventory_sync`), which every later save then records.
    #[test]
    fn oc_wire_unsafe_owed_item_is_left_out_of_both_copies_and_marks_overflow() {
        let _g = crate::save::WorldsRootGuard::new("oc-wire-unsafe");
        let mut hs = start_room_test_server("oc-wire-unsafe", 0);
        let first = hs.attach_test_remote_with_binding(Some([17; 32]));
        send_signed_join(&first, [66; 32], Some([17; 32]));
        hs.tick();
        join_installed(&mut hs, &first, HostedServer::tick);
        let i = hs.server.players.len() - 1;
        let stone = crate::item::Item::Block(crate::block::STONE);
        let mut broken = crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Iron);
        broken.durability = 0;
        let broken = crate::item::Item::Tool(broken);
        // The first session owes both (the debt as a capture would write it).
        hs.server.players[i].window_events.debt =
            crate::container_window::CorrectionDebt::from_entries(vec![(broken.clone(), 3), (stone.clone(), 2)]).unwrap();
        assert_eq!(hs.server.players[i].obligations.get(), crate::joiner_save::ObligationHistory::Complete);
        while first.try_recv_from_server().is_some() {}
        // Reconnect: the record holds both; the join's sync can send one.
        let second = hs.attach_test_remote_with_binding(Some([34; 32]));
        send_signed_join(&second, [66; 32], Some([34; 32]));
        hs.tick();
        let j = hs.server.players.len() - 1;
        let syncs: Vec<protocol::InventorySyncPacket> = oc_received(&second, protocol::PacketType::InventorySync);
        assert_eq!(syncs.len(), 1, "the join sync");
        let registry = crate::block::BlockRegistry::new();
        let sent = crate::container_window::CorrectionDebt::from_wire(&syncs[0].owed, &registry).unwrap();
        assert_eq!(sent.entries(), &[(stone.clone(), 2)][..], "the packet carries only the entry the wire can");
        crate::window_events::apply_through(&mut hs.server.players[j], syncs[0].window_event, hs.server.tick_counter);
        assert_eq!(
            hs.server.players[j].window_events.debt.entries(),
            &[(stone, 2)][..],
            "the server copy dropped the same entry (both copies agree)"
        );
        assert_eq!(hs.server.players[j].window_events.debt.owed(&broken), 0);
        assert_eq!(
            hs.server.players[j].obligations.get(),
            crate::joiner_save::ObligationHistory::Incomplete(crate::joiner_save::IncompleteCause::Overflow),
            "an owed item that cannot be carried was dropped: the session can no longer prove its debt"
        );
        assert!(!hs.server.players[j].obligations_proven_zero());
        // And the record the session writes next says so.
        let saved = crate::joiner_save::JoinerSave::capture(&hs.server.players[j], hs.server.run_id);
        assert_eq!(
            saved.history(),
            crate::joiner_save::ObligationHistory::Incomplete(crate::joiner_save::IncompleteCause::Overflow)
        );
    }

    #[test]
    fn sidecar_saved_empty_testlab_window_syncs_without_a_second_kit() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-empty-kit");
        let mut hs = start_room_test_server("sidecar-kit", 0);
        hs.server.world.world_type = "testlab".into();
        let first = hs.attach_test_remote_with_binding(Some([17;32]));
        send_signed_join(&first, [66;32], Some([17;32])); hs.tick();
        let i = hs.server.players.len()-1;
        assert!(crate::window_events::effective_window(&hs.server.players[i]).inv.slots_iter().any(|s| s.is_some()));
        // Acknowledge the first kit, then spend everything in the authoritative copy.
        crate::window_events::apply_through(&mut hs.server.players[i], 1, hs.server.tick_counter);
        for at in 0..36 { hs.server.players[i].inventory.set_slot(at, None); }
        let second = hs.attach_test_remote_with_binding(Some([34;32]));
        send_signed_join(&second, [66;32], Some([34;32])); hs.tick();
        let mut sync = None;
        while let Some(pkt) = second.try_recv_from_server() {
            if let Some((protocol::PacketType::InventorySync, bytes)) = protocol::deserialize_header(&pkt) {
                sync = Some(protocol::safe_deserialize::<protocol::InventorySyncPacket>(bytes).unwrap());
            }
        }
        let sync = sync.expect("a returning empty window still syncs");
        assert_eq!(sync.window_event, 1); assert!(sync.slots.iter().all(|(_, s)| s.is_none()));
    }

    #[test]
    fn handover_physical_life_exhaustion_preserves_dead_record_without_respawn() {
        let _guard = crate::save::WorldsRootGuard::new("personal-life-exhaustion");
        let mut hs = start_room_test_server("personal-life-max", 0);
        let client = hs.attach_test_remote_with_binding(Some([17; 32]));
        send_signed_join(&client, [66; 32], Some([17; 32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
        let i = hs.server.players.len() - 1;
        let key = hs.server.players[i].verified_pubkey.unwrap();
        let sp = &mut hs.server.players[i];
        sp.inventory.set_slot(5, Some(crate::item::ItemStack::new_block(crate::block::DIRT, 3)));
        sp.combat.health = 0.0; sp.combat.dead = true; sp.death_handled = true;
        sp.dead_ticks = crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN;
        sp.respawns = u32::MAX;
        while client.try_recv_from_server().is_some() {}
        hs.handle_respawn(i);
        assert!(hs.disconnected[i], "an exhausted physical life still admitted gameplay");
        assert_eq!(hs.server.players[i].respawns, u32::MAX, "physical life wrapped and reused an old generation");
        assert!(hs.server.players[i].combat.dead, "the body respawned before the counter reservation");
        hs.server.try_save().expect("publish the departed life with the world");
        let bytes = std::fs::read(crate::handover::live::personal_adapter::path(&crate::save::world_dir(&hs.server.world_name), key)).unwrap();
        let saved = crate::joiner_save::JoinerSave::decode(&bytes).unwrap();
        assert_eq!(saved.health, 0.0);
        assert_eq!(saved.window().unwrap().inv.slot(5).unwrap().count, 3, "exhaustion lost the retained player record");
        let events: Vec<protocol::PlayerEventPacket> = oc_received(&client, protocol::PacketType::PlayerEvent);
        assert!(!events.iter().any(|e| matches!(e.event, protocol::PlayerEventType::Respawned { .. })), "an exhausted life emitted Respawned");
    }

    #[test]
    fn sidecar_dead_reconnect_preserves_grave_and_can_respawn_after_the_guard() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-dead-reconnect");
        let mut hs = start_room_test_server("sidecar-dead", 0);
        let first = hs.attach_test_remote_with_binding(Some([17;32]));
        send_signed_join(&first, [66;32], Some([17;32])); hs.tick(); join_installed(&mut hs, &first, HostedServer::tick);
        let i = hs.server.players.len()-1;
        let cell = (1,80,1);
        hs.server.world.set_block(cell.0,cell.1,cell.2,crate::block::GRAVE);
        hs.server.world.insert_grave(cell, crate::grave::GraveData::from_snapshot(vec![Some(crate::item::ItemStack::new_block(crate::block::STONE, 3))],0));
        hs.server.players[i].combat.health = 0.0; hs.server.players[i].combat.dead = true; hs.server.players[i].death_handled = true;
        hs.server.players[i].cursor = Some(crate::item::ItemStack::new_block(crate::block::DIRT, 2));
        let second = hs.attach_test_remote_with_binding(Some([34;32]));
        send_signed_join(&second, [66;32], Some([34;32])); hs.tick();
        let i = hs.server.players.len()-1;
        assert!(hs.server.players[i].combat.dead); assert!(hs.server.players[i].death_handled);
        assert!(hs.server.respawn_player(i, true).is_none(), "dead rejoin cannot bypass the respawn guard");
        let mut events = Vec::new(); let mut syncs = 0;
        while let Some(pkt) = second.try_recv_from_server() {
            match protocol::deserialize_header(&pkt) {
                Some((protocol::PacketType::InventorySync, bytes)) => { let sync: protocol::InventorySyncPacket = protocol::safe_deserialize(bytes).unwrap(); assert_eq!(sync.window_event,1); syncs += 1; },
                Some((protocol::PacketType::PlayerEvent, bytes)) => events.push(protocol::safe_deserialize::<protocol::PlayerEventPacket>(bytes).unwrap().event),
                _ => {}
            }
        }
        assert_eq!(syncs,1); assert_eq!(events.iter().filter(|e| matches!(e,protocol::PlayerEventType::DiedOf { cause: protocol::WireDamageCause::Generic, .. })).count(),1); assert!(!events.iter().any(|e| matches!(e,protocol::PlayerEventType::GraveAt { .. })));
        for _ in 0..crate::server::MIN_DEAD_TICKS_BEFORE_RESPAWN { hs.tick(); }
        assert_eq!(hs.server.world.iter_graves().count(),1);
        assert_eq!(hs.server.world.grave_at(cell).unwrap().slots[0].as_ref().unwrap().count,3);
        assert_eq!(crate::window_events::effective_window(&hs.server.players[i]).cursor.as_ref().unwrap().count,2);
        assert!(hs.server.respawn_player(i, true).is_some()); assert!(!hs.server.players[i].combat.dead);
    }

    #[test]
    fn sidecar_unhandled_fatal_reconnect_finishes_old_life_once() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-fatal-eviction");
        let mut hs = start_room_test_server("sidecar-fatal", 0);
        let first = hs.attach_test_remote_with_binding(Some([17;32]));
        send_signed_join(&first, [66;32], Some([17;32])); hs.tick(); join_installed(&mut hs, &first, HostedServer::tick);
        let i = hs.server.players.len()-1;
        while first.try_recv_from_server().is_some() {}
        hs.server.players[i].inventory.set_slot(0, Some(crate::item::ItemStack::new_block(crate::block::STONE, 3)));
        hs.server.pending_item_grants.push((i, crate::item::ItemStack::new_block(crate::block::DIRT, 2)));
        hs.server.players[i].combat.die(crate::survival::DamageCause::Generic);
        let second = hs.attach_test_remote_with_binding(Some([34;32]));
        send_signed_join(&second, [66;32], Some([34;32])); hs.tick();
        let i = hs.server.players.len()-1;
        assert!(hs.server.players[i].combat.dead);
        assert!(crate::window_events::effective_window(&hs.server.players[i]).inv.slots_iter().all(|s| s.is_none()));
        assert_eq!(hs.server.world.iter_graves().count(),1);
        let grave = hs.server.world.iter_graves().next().unwrap().1;
        assert_eq!(grave.slots.iter().flatten().map(|s| s.count as u32).sum::<u32>(),5);
        let mut died = 0; let mut at = 0;
        while let Some(pkt) = first.try_recv_from_server() { if let Some((protocol::PacketType::PlayerEvent, bytes)) = protocol::deserialize_header(&pkt) {
            match protocol::safe_deserialize::<protocol::PlayerEventPacket>(bytes).unwrap().event { protocol::PlayerEventType::DiedOf { .. } => died += 1, protocol::PlayerEventType::GraveAt { .. } => at += 1, _ => {} }
        }}
        assert_eq!((died,at),(1,1)); hs.tick(); assert_eq!(hs.server.world.iter_graves().count(),1);
    }

    #[test]
    fn sidecar_release_spills_pending_full_and_partial_grants_exactly_once() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-release-overflow");
        for space in [0, 2] {
            let mut hs = start_room_test_server(&format!("sidecar-unfit-{space}"),0);
            let client = hs.attach_test_remote_with_binding(Some([17;32]));
            send_signed_join(&client,[66;32],Some([17;32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
            let i = hs.server.players.len()-1;
            for at in 0..36 { hs.server.players[i].inventory.set_slot(at,Some(crate::item::ItemStack::new_block(crate::block::STONE,64))); }
            hs.server.players[i].inventory.set_slot(0,Some(crate::item::ItemStack::new_block(crate::block::STONE,64-space)));
            hs.grant_to_joiner(i,[crate::item::ItemStack::new_block(crate::block::STONE,5)]);
            let expected = crate::inventory_sync::packet(&crate::window_events::effective_window(&hs.server.players[i]),&Default::default(),1);
            hs.release_slot(i,None); hs.release_slot(i,None);
            let count = hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_,drop)| drop.stack.count as u32).sum::<u32>();
            assert_eq!(count,u32::from(5-space));
            let saved = hs.server.load_joiner(i).unwrap();
            assert_eq!(crate::inventory_sync::packet(&saved.window().unwrap(),&Default::default(),1),expected);
        }
    }

    #[test]
    fn sidecar_review_many_pending_grants_keep_every_overflow_and_origin() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-many-grants");
        for space in [0,2] {
            let mut hs=start_room_test_server(&format!("sidecar-many-{space}"),0);
            let client=hs.attach_test_remote_with_binding(Some([17;32])); send_signed_join(&client,[66;32],Some([17;32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
            let i=hs.server.players.len()-1; let cell=(1,80,1);
            hs.server.world.set_block(cell.0,cell.1,cell.2,crate::block::GRAVE);
            hs.server.world.insert_grave(cell,crate::grave::GraveData::from_snapshot(vec![Some(crate::item::ItemStack::new_block(crate::block::STONE,1))],0));
            for at in 0..36 {hs.server.players[i].inventory.set_slot(at,Some(crate::item::ItemStack::new_block(crate::block::STONE,64)));}
            hs.server.players[i].inventory.set_slot(0,Some(crate::item::ItemStack::new_block(crate::block::STONE,64-space)));
            for grant in 0..65 {
                hs.grant_to_joiner(i,[crate::item::ItemStack::new_block(crate::block::STONE,5)]);
                if grant==0 { { let event = hs.server.players[i].window_events.last_number(); hs.server.players[i].window_events.grave_grants.push_back((event,cell)); } }
            }
            hs.release_slot(i,None); hs.release_slot(i,None);
            let returned=hs.server.world.grave_at(cell).unwrap().slots.iter().flatten().map(|s|s.count as u32).sum::<u32>();
            assert_eq!(returned,u32::from(6-space),"the first grant survives the64-record ring and returns to its grave");
            let ground=hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_,drop)|drop.stack.count as u32).sum::<u32>();
            assert_eq!(ground,64*5);
            let bag=hs.server.load_joiner(i).unwrap().window().unwrap().inv.slots_iter().flatten().map(|s|s.count as u32).sum::<u32>();
            assert_eq!(bag,36*64);
            assert_eq!(bag+ground+returned,36*64-u32::from(space)+65*5+1);
        }
    }

    #[test]
    fn sidecar_review_acknowledged_grants_then_same_poll_disconnect_keep_overflow() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-acked-grants");
        for space in [0,2] {
            let mut hs=start_room_test_server(&format!("sidecar-acked-{space}"),0);
            let client=hs.attach_test_remote_with_binding(Some([17;32])); send_signed_join(&client,[66;32],Some([17;32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
            let i=hs.server.players.len()-1; let cell=(1,80,1);
            hs.server.world.set_block(cell.0,cell.1,cell.2,crate::block::GRAVE);
            hs.server.world.insert_grave(cell,crate::grave::GraveData::from_snapshot(vec![Some(crate::item::ItemStack::new_block(crate::block::STONE,1))],0));
            for at in 0..36 {hs.server.players[i].inventory.set_slot(at,Some(crate::item::ItemStack::new_block(crate::block::STONE,64)));}
            hs.server.players[i].inventory.set_slot(0,Some(crate::item::ItemStack::new_block(crate::block::STONE,64-space)));
            for grant in 0..65 {
                hs.grant_to_joiner(i,[crate::item::ItemStack::new_block(crate::block::STONE,5)]);
                if grant==0 { { let event = hs.server.players[i].window_events.last_number(); hs.server.players[i].window_events.grave_grants.push_back((event,cell)); } }
            }
            // Every grant acknowledged (they follow the join's Sync1 and Personal2).
            let input=protocol::InputPacket { tick:1, health:20.0, events_applied:hs.server.players[i].window_events.last_number(), ..Default::default() };
            client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ClientInput,&input));
            client.send_to_server(&protocol::serialize_packet(protocol::PacketType::Disconnect,&()));
            hs.tick(); hs.release_slot(i,None);
            let returned=hs.server.world.grave_at(cell).unwrap().slots.iter().flatten().map(|s|s.count as u32).sum::<u32>();
            assert_eq!(returned,u32::from(6-space),"the first grant survives the64-record ring and returns to its grave");
            let ground=hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_,drop)|drop.stack.count as u32).sum::<u32>();
            assert_eq!(ground,64*5);
            let bag=hs.server.load_joiner(i).unwrap().window().unwrap().inv.slots_iter().flatten().map(|s|s.count as u32).sum::<u32>();
            assert_eq!(bag,36*64);
            assert_eq!(bag+ground+returned,36*64-u32::from(space)+65*5+1);
        }
    }

    #[test]
    fn sidecar_review_private_plan_count_two_is_refused_without_window_mutation() {
        use crate::transport::ClientTransport as _;
        let _g=crate::save::WorldsRootGuard::new("sidecar-plan-count");
        let mut hs=start_room_test_server("sidecar-plan-count",0); hs.server.play_mode=crate::play_mode::PlayMode::Creative;
        let client=hs.attach_test_remote_with_binding(Some([17;32])); send_signed_join(&client,[66;32],Some([17;32])); hs.tick();
        let i=hs.server.players.len()-1;
        let mut wire=crate::inventory::stack_to_wire(&crate::item::ItemStack {item:crate::item::Item::Plan(Box::new(crate::plan::PlanData::debug_3x3_stone())),count:1}); wire.count=2;
        let before=crate::inventory_sync::packet(&crate::window_events::effective_window(&hs.server.players[i]),&Default::default(),1);
        client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ItemAction,&protocol::ItemActionPacket {seq:1,action:protocol::ItemAction::CreativeGive {item:wire},events_applied:0, hand: crate::hands::Hand::Main })); hs.tick();
        let mut outcome=None; let mut grants=0;
        while let Some(pkt)=client.try_recv_from_server() {match protocol::deserialize_header(&pkt) {
            Some((protocol::PacketType::ItemActionOutcome,bytes)) => outcome=Some(protocol::safe_deserialize::<protocol::ItemActionOutcomePacket>(bytes).unwrap()),
            Some((protocol::PacketType::InventoryGrant,_))=>grants+=1,
            _=>{}
        }}
        assert!(!outcome.unwrap().accepted,"a count-two Plan cannot become two server items and one client item");
        assert_eq!(grants,0); assert_eq!(crate::inventory_sync::packet(&crate::window_events::effective_window(&hs.server.players[i]),&Default::default(),1),before);
        hs.release_slot(i,None); assert_eq!(crate::inventory_sync::packet(&hs.server.load_joiner(i).unwrap().window().unwrap(),&Default::default(),1),before);
    }

    #[test]
    fn sidecar_terminal_unfit_returns_to_the_surviving_grave() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-grave-return");
        for space in [0,2] {
            let mut hs = start_room_test_server(&format!("sidecar-grave-{space}"),0);
            let client = hs.attach_test_remote_with_binding(Some([17;32])); send_signed_join(&client,[66;32],Some([17;32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
            let i=hs.server.players.len()-1; let cell=(1,80,1);
            hs.server.world.set_block(cell.0,cell.1,cell.2,crate::block::GRAVE);
            hs.server.world.insert_grave(cell,crate::grave::GraveData::from_snapshot(vec![Some(crate::item::ItemStack::new_block(crate::block::STONE,1))],0));
            for at in 0..36 {hs.server.players[i].inventory.set_slot(at,Some(crate::item::ItemStack::new_block(crate::block::STONE,64)));}
            hs.server.players[i].inventory.set_slot(0,Some(crate::item::ItemStack::new_block(crate::block::STONE,64-space)));
            hs.grant_to_joiner(i,[crate::item::ItemStack::new_block(crate::block::STONE,5)]);
            { let event = hs.server.players[i].window_events.last_number(); hs.server.players[i].window_events.grave_grants.push_back((event,cell)); }
            hs.release_slot(i,None); hs.release_slot(i,None);
            let grave=hs.server.world.grave_at(cell).unwrap();
            assert_eq!(grave.slots.iter().flatten().map(|s|s.count as u32).sum::<u32>(),u32::from(6-space));
            assert_eq!(hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),0);
        }
    }

    #[test]
    fn sidecar_normal_death_spills_only_unfitted_grants_once() {
        let _g = crate::save::WorldsRootGuard::new("sidecar-death-overflow");
        for space in [0,2] {
            let mut hs = start_room_test_server(&format!("sidecar-death-unfit-{space}"),0);
            let client = hs.attach_test_remote_with_binding(Some([17;32])); send_signed_join(&client,[66;32],Some([17;32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
            let i = hs.server.players.len()-1;
            for at in 0..36 { hs.server.players[i].inventory.set_slot(at,Some(crate::item::ItemStack::new_block(crate::block::STONE,64))); }
            hs.server.players[i].inventory.set_slot(0,Some(crate::item::ItemStack::new_block(crate::block::STONE,64-space)));
            hs.grant_to_joiner(i,[crate::item::ItemStack::new_block(crate::block::STONE,5)]);
            hs.server.players[i].combat.die(crate::survival::DamageCause::Generic);
            hs.handle_joiner_deaths(); hs.handle_joiner_deaths();
            assert_eq!(hs.server.world.iter_graves().count(),1);
            let grave = hs.server.world.iter_graves().next().unwrap().1;
            assert_eq!(grave.slots.iter().flatten().map(|s| s.count as u32).sum::<u32>(),36*64);
            assert!(crate::window_events::effective_window(&hs.server.players[i]).inv.slots_iter().all(|s| s.is_none()));
            hs.return_joiner_unfit(i,1,5); hs.release_slot(i,None);
            let count=hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().map(|(_,drop)|drop.stack.count as u32).sum::<u32>();
            assert_eq!(count,u32::from(5-space));
        }
    }

    #[test]
    fn sidecar_creative_plan_grant_resolves_local_body_and_never_spills_a_full_bag() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-plan-give");
        let mut hs = start_room_test_server("sidecar-plan-give",0); hs.server.play_mode = crate::play_mode::PlayMode::Creative;
        let client = hs.attach_test_remote_with_binding(Some([17;32])); send_signed_join(&client,[66;32],Some([17;32])); hs.tick();
        let i = hs.server.players.len()-1;
        let mut body = crate::plan::PlanData::debug_3x3_stone(); body.name = "Creative local Plan".into();
        crate::plan_store::remember(&body);
        let wire = crate::inventory::stack_to_wire(&crate::item::ItemStack { item: crate::item::Item::Plan(Box::new(body.clone())), count:1 });
        hs.serve_creative_give(i,1,&wire);
        let mut grant = None;
        while let Some(pkt) = client.try_recv_from_server() { if let Some((protocol::PacketType::InventoryGrant,bytes)) = protocol::deserialize_header(&pkt) { grant = Some(protocol::safe_deserialize::<protocol::InventoryGrantPacket>(bytes).unwrap()); } }
        let mut local = crate::inventory::Inventory::new_client();
        assert_eq!(crate::remote_entities::apply_inventory_grant(&mut local,&grant.unwrap(),&hs.server.registry),Some(0));
        let crate::item::Item::Plan(plan) = &local.slot(0).unwrap().item else {panic!("Plan lost")}; assert_eq!(plan.cells,body.cells); assert!(plan.marker.is_none());
        hs.release_slot(i,None);
        let saved = hs.server.load_joiner(i).unwrap(); let w = saved.window().unwrap();
        let crate::item::Item::Plan(plan) = &w.inv.slot(0).unwrap().item else {panic!("Plan lost")}; assert_eq!(crate::plan::marker(plan),crate::plan::marker(&body));
        // Full authoritative bag: refuse, keep the cached body, create no ground Plan.
        let client2 = hs.attach_test_remote_with_binding(Some([34;32])); send_signed_join(&client2,[66;32],Some([34;32])); hs.tick();
        let i = hs.server.players.len()-1; crate::window_events::apply_through(&mut hs.server.players[i],1,hs.server.tick_counter);
        for at in 0..36 {hs.server.players[i].inventory.set_slot(at,Some(crate::item::ItemStack::new_block(crate::block::STONE,64)));}
        hs.serve_creative_give(i,2,&wire);
        let mut outcome = None;
        while let Some(pkt) = client2.try_recv_from_server() {if let Some((protocol::PacketType::ItemActionOutcome,bytes)) = protocol::deserialize_header(&pkt) {outcome=Some(protocol::safe_deserialize::<protocol::ItemActionOutcomePacket>(bytes).unwrap());}}
        let outcome=outcome.unwrap(); assert!(!outcome.accepted); assert_eq!(outcome.note,crate::item_actions::ItemNote::InventoryFull.to_wire());
        assert_eq!(hs.server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),0); assert!(crate::plan_store::resolve(crate::plan::marker(&body)).is_some());
    }

    #[test]
    fn sidecar_creative_give_is_a_server_grant_and_survival_refuses() {
        use crate::transport::ClientTransport as _;
        let _g = crate::save::WorldsRootGuard::new("sidecar-give");
        let mut hs = start_room_test_server("sidecar-give", 0);
        let client = hs.attach_test_remote_with_binding(Some([17;32]));
        send_signed_join(&client, [66;32], Some([17;32])); hs.tick(); join_installed(&mut hs, &client, HostedServer::tick);
        let i = hs.server.players.len()-1;
        let item = crate::inventory::stack_to_wire(&crate::item::ItemStack::new_block(crate::block::STONE, 12));
        for (seq, mode, accepted) in [(1, crate::play_mode::PlayMode::Survival, false), (2, crate::play_mode::PlayMode::Creative, true)] {
            hs.server.play_mode = mode;
            client.send_to_server(&protocol::serialize_packet(protocol::PacketType::ItemAction, &protocol::ItemActionPacket { seq, action: protocol::ItemAction::CreativeGive { item: item.clone() }, events_applied: 0, hand: crate::hands::Hand::Main })); hs.tick();
            let mut outcome = None;
            while let Some(pkt) = client.try_recv_from_server() {
                if let Some((protocol::PacketType::ItemActionOutcome, bytes)) = protocol::deserialize_header(&pkt) { outcome = Some(protocol::safe_deserialize::<protocol::ItemActionOutcomePacket>(bytes).unwrap()); }
            }
            assert_eq!(outcome.unwrap().accepted, accepted);
            assert_eq!(crate::window_events::effective_window(&hs.server.players[i]).inv.slots_iter().flatten().map(|s| s.count as u32).sum::<u32>(), if accepted {12} else {0});
        }
        hs.server.save_joiner(i).unwrap(); assert_eq!(hs.server.load_joiner(i).unwrap().window().unwrap().inv.slot(0).unwrap().count,12);
    }

    /// Audit 2026-09-27: join never refused a duplicate verified pubkey, so a
    /// reconnect stacked a second live slot for the same person. On a
    /// channel-bound transport (QUIC) the new connection replaces the old one.
    #[test]
    fn a_reconnect_by_the_same_npub_replaces_the_old_slot() {
        use crate::transport::ClientTransport as _;
        let mut hs = start_room_test_server("same-npub", 1);
        let (b1, b2) = (Some([0x11; 32]), Some([0x22; 32]));
        let first = hs.attach_test_remote_with_binding(b1);
        send_signed_join(&first, [0x42; 32], b1);
        hs.tick();
        let first_slot = hs.server.players.len() - 1;
        assert!(!hs.slot_is_free(first_slot));

        let second = hs.attach_test_remote_with_binding(b2);
        send_signed_join(&second, [0x42; 32], b2);
        hs.tick();
        let second_slot = hs.server.players.len() - 1;
        assert_ne!(first_slot, second_slot);
        assert!(hs.slot_is_free(first_slot), "the stale connection's slot is released");
        assert!(!hs.slot_is_free(second_slot), "the reconnect holds the one seat");
        let mut told = false;
        while let Some(pkt) = first.try_recv_from_server() {
            if let Some((protocol::PacketType::JoinReject, _)) = protocol::deserialize_header(&pkt) {
                told = true;
            }
        }
        assert!(told, "the old connection is told why it was closed");
    }

    /// Review S6: without a channel binding (WS) a relayed signature can't be
    /// told from a reconnect, so the newcomer is refused and the live slot
    /// kept.
    #[test]
    fn an_unbound_same_npub_join_is_refused_while_the_old_slot_is_live() {
        use crate::transport::ClientTransport as _;
        let mut hs = start_room_test_server("same-npub-unbound", 1);
        let first = hs.attach_test_remote_with_binding(None);
        send_signed_join(&first, [0x43; 32], None);
        hs.tick();
        let first_slot = hs.server.players.len() - 1;
        assert!(!hs.slot_is_free(first_slot));

        let second = hs.attach_test_remote_with_binding(None);
        send_signed_join(&second, [0x43; 32], None);
        hs.tick();
        let second_slot = hs.server.players.len() - 1;
        assert!(!hs.slot_is_free(first_slot), "the live slot is kept");
        assert!(hs.slot_is_free(second_slot), "the newcomer is refused");
        let mut refused = false;
        while let Some(pkt) = second.try_recv_from_server() {
            if let Some((protocol::PacketType::JoinReject, _)) = protocol::deserialize_header(&pkt) {
                refused = true;
            }
        }
        assert!(refused, "the newcomer is told why");
    }

    #[test]
    fn pre_auth_timeout_matches_the_join_challenge_ttl() {
        assert_eq!(PRE_AUTH_TIMEOUT_TICKS, crate::signet::challenge::DEFAULT_TTL_SECS * 20);
    }

    #[test]
    fn join_accepted_when_origin_matches_the_server_transport_binding() {
        let b = [0xb0; 32];
        signed_join_over_binding("match", Some(b), &crate::signet::join_origin(Some(b)))
            .expect("origin built from the same channel binding must be accepted");
    }

    #[test]
    fn join_accepted_on_an_unbound_transport_with_the_unbound_origin() {
        signed_join_over_binding("unbound", None, &crate::signet::join_origin(None))
            .expect("unbound transport + unbound origin must be accepted");
    }

    #[test]
    fn relayed_join_signed_over_another_channel_is_rejected() {
        // V signed over its V↔M channel (binding A); M relays it to H, whose
        // H↔M channel has binding B.
        let a = [0xaa; 32];
        let b = [0xbb; 32];
        let err = signed_join_over_binding("relay", Some(b), &crate::signet::join_origin(Some(a)))
            .unwrap_err();
        assert!(err.contains("auth event origin mismatch"), "{err}");
    }

    #[test]
    fn bound_origin_is_rejected_on_an_unbound_transport() {
        let err = signed_join_over_binding(
            "bound-on-unbound",
            None,
            &crate::signet::join_origin(Some([0xaa; 32])),
        )
        .unwrap_err();
        assert!(err.contains("auth event origin mismatch"), "{err}");
    }

    #[test]
    fn legacy_https_localhost_origin_is_rejected() {
        for (tag, binding) in [("legacy-unbound", None), ("legacy-bound", Some([0xbb; 32]))] {
            let err = signed_join_over_binding(tag, binding, "https://localhost:0").unwrap_err();
            assert!(err.contains("auth event origin mismatch"), "{tag}: {err}");
        }
    }

    // ── Operator privileges need a channel-bound join (WS relay residual) ────
    //
    // A WS join has no end-to-end binding, so a relaying server can replay the
    // operator's signature. Such a join plays normally but never receives the
    // OperatorSnapshot; it is told why instead.

    const OPERATOR_SECKEY: [u8; 32] = [0x42; 32];

    /// A server identity paired to the operator whose secret is `OPERATOR_SECKEY`.
    fn operator_paired_identity(tag: &str) -> crate::server_identity::ServerIdentity {
        let dir = std::env::temp_dir()
            .join(format!("axe_opbind_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut id = crate::server_identity::generate_runtime(&dir).unwrap();
        let op = nostr::Keys::new(nostr::SecretKey::from_slice(&OPERATOR_SECKEY).unwrap());
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let ev = rt
            .block_on(crate::server_identity::attestation::mint_attestation(
                &op,
                &id.runtime_pubkey(),
                nostr::Timestamp::from(0),
                nostr::Timestamp::from(u64::MAX >> 1),
                &[27420],
                "W",
                None,
            ))
            .unwrap();
        id.store_attestation(&dir, ev).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        id
    }

    /// Join as the operator over `binding`, push one snapshot round, and
    /// report (got an OperatorSnapshot, got the direct-connection notice).
    fn operator_join_over(tag: &str, binding: Option<[u8; 32]>) -> (bool, bool) {
        use crate::transport::ClientTransport as _;
        let mut hs = start_room_test_server(tag, 1);
        hs.set_identity(Some(operator_paired_identity(tag)));
        let client = hs.attach_test_remote_with_binding(binding);
        send_signed_join(&client, OPERATOR_SECKEY, binding);
        hs.tick();
        let slot = hs.server.players.len() - 1;
        assert!(!hs.slot_is_free(slot), "the operator's join is accepted either way");
        hs.broadcast_operator_snapshot();
        let (mut snapshot, mut notice) = (false, false);
        while let Some(pkt) = client.try_recv_from_server() {
            let Some((ptype, payload)) = protocol::deserialize_header(&pkt) else { continue };
            match ptype {
                protocol::PacketType::OperatorSnapshot => snapshot = true,
                protocol::PacketType::ChatDeliver => {
                    let cd: protocol::ChatDeliverPacket = protocol::safe_deserialize(payload).unwrap();
                    if cd.kind == protocol::ChatWireKind::System
                        && cd.text == OPERATOR_NEEDS_DIRECT_NOTICE
                    {
                        notice = true;
                    }
                }
                _ => {}
            }
        }
        (snapshot, notice)
    }

    #[test]
    fn an_unbound_operator_join_gets_no_snapshot_and_is_told_why() {
        let (snapshot, notice) = operator_join_over("op-unbound", None);
        assert!(!snapshot, "an unbound join must never receive the OperatorSnapshot");
        assert!(notice, "the operator is told operator tools need a direct connection");
        assert_eq!(OPERATOR_NEEDS_DIRECT_NOTICE, "Operator tools need a direct connection.");
    }

    /// 2026-12 security review (D11): a signed-in joiner of a server that keeps a session log is told so, with
    /// the retention it declares; a server that keeps none says nothing.
    #[test]
    fn a_joiner_is_told_when_the_server_keeps_a_session_log() {
        use crate::transport::ClientTransport as _;
        let told = |tag: &str, level: crate::privacy::PrivacyLevel| -> Vec<protocol::ChatDeliverPacket> {
            let mut hs = start_room_test_server(tag, 1);
            let dir = std::env::temp_dir().join(format!("axe_d11_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            hs.set_telemetry(dir.clone(), level);
            let client = hs.attach_test_remote_with_binding(Some([0x5b; 32]));
            send_signed_join(&client, [0x33; 32], Some([0x5b; 32]));
            hs.tick();
            let mut lines = Vec::new();
            while let Some(pkt) = client.try_recv_from_server() {
                let Some((protocol::PacketType::ChatDeliver, payload)) = protocol::deserialize_header(&pkt) else { continue };
                let cd: protocol::ChatDeliverPacket = protocol::safe_deserialize(payload).unwrap();
                if cd.kind == protocol::ChatWireKind::System {
                    lines.push(cd);
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
            lines
        };
        // What this build's client shows for those packets: its gate (`Hearing::heard`) and its chat line,
        // on a screen whose typed chat is off (the notice is the game's, heard at every level).
        let shown = |tag: &str, packets: &[protocol::ChatDeliverPacket]| -> Vec<String> {
            use crate::admin::Body;
            let mut rig = crate::admin::test_rig::Rig::new(tag);
            let admin = nostr::Keys::generate();
            rig.claim(&admin).unwrap();
            let child = nostr::Keys::generate().public_key();
            rig.add(&admin, Body::Approve { subject: child, contact: None }).unwrap();
            let off = [crate::capability::Limit::TypedChat].into_iter().collect();
            rig.add(&admin, Body::Limits { subject: Some(child), off, guests: None }).unwrap();
            let screen = crate::chat_rules::Screen { owner: Some(child), seats: 1 };
            let hearing =
                crate::chat_rules::Hearing::of(rig.store.household(), &screen, vec![], None, crate::admin::test_rig::now());
            assert_eq!(hearing.level(), crate::comms::CommsLevel::Blocked);
            packets
                .iter()
                .filter_map(|d| hearing.heard(d))
                .map(|heard| crate::GameState::chat_line_for_delivery(&heard, 0, None).text)
                .collect()
        };
        let kept = told("d11-kept", crate::privacy::PrivacyLevel::Sessions { retention_days: 30 });
        let line = "This server keeps a record of when you join and leave, for 30 days.";
        assert!(kept.iter().any(|d| d.text == line), "{kept:?}");
        let on_screen = shown("d11-kept-client", &kept);
        assert!(on_screen.iter().any(|l| l == line), "the client shows the notice: {on_screen:?}");
        let none = told("d11-none", crate::privacy::PrivacyLevel::None);
        assert!(!none.iter().any(|d| d.text.contains("keeps a record")), "{none:?}");
        assert_eq!(session_log_notice(&crate::privacy::PrivacyLevel::Sessions { retention_days: 7 }, None), None);
    }

    #[test]
    fn a_bound_operator_join_still_gets_the_snapshot() {
        let (snapshot, notice) = operator_join_over("op-bound", Some([0x5a; 32]));
        assert!(snapshot, "a channel-bound operator join receives the OperatorSnapshot");
        assert!(!notice, "no notice on a direct connection");
    }

    // ── WebSocket join origin (v66, T-JOIN-RELAY WebSocket residual) ─────────
    //
    // A WS joiner signs `axenstax-join:ws-host:<the host it dialled>` and
    // declares that host in its JoinRequest. A server that knows its public
    // address refuses a signature made for any other — so a relaying server
    // M can't replay victim V's signature (made for M) to the real server H.

    use crate::signet::ws_host::{ws_host_origin, PublicHosts};

    const WS_NONCE: [u8; 32] = [0x77; 32];

    /// One WebSocket join against `hs`: the joiner declares `declared` as the
    /// host it dialled and, when `signed` is `Some((seckey, origin))`, carries
    /// an auth event signed over `origin` (else it is a guest). Returns the
    /// client and `Ok(JoinAccept)` / `Err(reject reason)`.
    fn ws_join(
        hs: &mut HostedServer,
        declared: &str,
        signed: Option<([u8; 32], String)>,
    ) -> (ChannelClientTransport, Result<protocol::JoinAcceptPacket, String>) {
        use crate::transport::ClientTransport as _;
        let client = hs.attach_test_remote_ws();
        let chal = loop {
            let pkt = client.try_recv_from_server().expect("challenge issued on attach");
            let (ptype, payload) = protocol::deserialize_header(&pkt).unwrap();
            if ptype == protocol::PacketType::Challenge {
                break protocol::safe_deserialize::<protocol::ChallengePacket>(payload).unwrap();
            }
        };
        let mut req = match signed {
            Some((seckey, origin)) => join_with_auth(
                signed_auth_event(seckey, &chal.nonce_hex, &origin, current_unix_ts()),
                None,
            ),
            None => crate::remote_client::build_join_request_guest("Guest", 0),
        };
        req.ws_host = declared.to_string();
        req.client_nonce_hex = hex::encode(WS_NONCE);
        client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
        hs.tick();
        let mut out = None;
        while let Some(pkt) = client.try_recv_from_server() {
            let Some((ptype, payload)) = protocol::deserialize_header(&pkt) else { continue };
            match ptype {
                protocol::PacketType::JoinAccept if out.is_none() => {
                    out = Some(Ok(protocol::safe_deserialize(payload).unwrap()));
                }
                protocol::PacketType::JoinReject if out.is_none() => {
                    let r: protocol::JoinRejectPacket = protocol::safe_deserialize(payload).unwrap();
                    out = Some(Err(r.reason));
                }
                _ => {}
            }
        }
        (client, out.expect("neither JoinAccept nor JoinReject after tick"))
    }

    fn h_hosts() -> PublicHosts {
        PublicHosts::parse(&["h.example.org"], 6767).unwrap()
    }

    /// The relay scenario: V dialled M and signed for M's address; M forwards
    /// it to H, which knows its own address.
    #[test]
    fn a_relayed_ws_signature_is_refused_by_a_server_that_knows_its_address() {
        let mut h = start_room_test_server("ws-relay-h", 1);
        h.set_ws_public_hosts(h_hosts());
        let v = [0x44; 32];
        let for_m = ws_host_origin("m.example.net:6767");
        // M forwards V's JoinRequest verbatim (declaring M's host)…
        let (_c, res) = ws_join(&mut h, "m.example.net:6767", Some((v, for_m.clone())));
        let err = res.unwrap_err();
        assert!(err.starts_with("auth event origin mismatch"), "{err}");
        // …or rewrites the declared host to H's: V's signature still names M.
        let (_c, res) = ws_join(&mut h, "h.example.org:6767", Some((v, for_m)));
        assert!(res.unwrap_err().contains("auth event origin mismatch"));
        // A player who really dialled H gets in.
        let (_c, res) = ws_join(&mut h, "h.example.org:6767", Some((v, ws_host_origin("h.example.org:6767"))));
        res.expect("an honest WS join to H's own address is accepted");
    }

    /// A server with no public address admits no WebSocket join at all: there
    /// is nothing to check a join's address against.
    #[test]
    fn a_server_with_no_public_address_refuses_a_websocket_join() {
        let mut h = start_room_test_server("ws-no-address", 1);
        let (_c, res) =
            ws_join(&mut h, "h.example.org:6767", Some(([0x45; 32], ws_host_origin("h.example.org:6767"))));
        assert!(res.unwrap_err().starts_with("auth event origin mismatch"));
        h.set_ws_public_hosts(h_hosts());
        let (_c, res) =
            ws_join(&mut h, "h.example.org:6767", Some(([0x45; 32], ws_host_origin("h.example.org:6767"))));
        res.expect("the same join, once the server knows its address");
    }

    /// IP-vs-domain: a player who dialled the server's IP while it answers as
    /// its domain is refused with a generic reason. The rejection goes to an
    /// unauthenticated peer, so it must not list the configured hosts (LAN
    /// addresses included); they are logged server-side instead.
    #[test]
    fn a_ws_join_by_ip_to_a_domain_server_is_refused_without_naming_its_hosts() {
        let mut h = start_room_test_server("ws-ip-domain", 1);
        h.set_ws_public_hosts(
            PublicHosts::parse(&["h.example.org", "192.168.1.20"], 6767).unwrap(),
        );
        let (_c, res) =
            ws_join(&mut h, "203.0.113.7:6767", Some(([0x46; 32], ws_host_origin("203.0.113.7:6767"))));
        let err = res.unwrap_err();
        assert!(err.starts_with("auth event origin mismatch"), "{err}");
        assert!(err.contains("expects to be reached at its public address"), "{err}");
        for configured in ["h.example.org", "192.168.1.20"] {
            assert!(!err.contains(configured), "the JoinReject leaked '{configured}': {err}");
        }
    }

    /// A LAN address in the public hosts still admits LAN joins (the server is
    /// WS-only), but the boot log marks it as not relay-protected.
    #[test]
    fn a_lan_public_host_still_admits_lan_joins_but_is_flagged_at_boot() {
        let mut h = start_room_test_server("ws-lan", 1);
        let hosts = PublicHosts::parse(&["h.example.org", "192.168.1.20"], 6767).unwrap();
        assert_eq!(hosts.non_unique(), vec!["192.168.1.20".to_string()]);
        h.set_ws_public_hosts(hosts);
        let (_c, res) = ws_join(&mut h, "192.168.1.20:6767", None);
        res.expect("a LAN join to a listed LAN address is admitted");
    }

    /// A relay listening on another port of the server's own name is refused:
    /// a port-less entry no longer means "any port".
    #[test]
    fn a_ws_join_on_an_unlisted_port_of_the_servers_name_is_refused() {
        let mut h = start_room_test_server("ws-port", 1);
        h.set_ws_public_hosts(h_hosts());
        let (_c, res) =
            ws_join(&mut h, "h.example.org:9000", Some(([0x48; 32], ws_host_origin("h.example.org:9000"))));
        assert!(res.unwrap_err().starts_with("auth event origin mismatch"));
        let (_c, res) = ws_join(&mut h, "h.example.org:8443", None);
        res.expect("8443 (Caddy) is admitted by a port-less entry");
    }

    /// Guests are checked too: the identity proof is signed over their host.
    #[test]
    fn a_guest_ws_join_to_another_address_is_refused_when_configured() {
        let mut h = start_room_test_server("ws-guest", 1);
        h.set_ws_public_hosts(h_hosts());
        let (_c, res) = ws_join(&mut h, "m.example.net:6767", None);
        assert!(res.unwrap_err().starts_with("auth event origin mismatch"));
        let (_c, res) = ws_join(&mut h, "h.example.org", None);
        res.expect("a guest that dialled H is admitted on a guest-open server");
    }

    /// A v65-style WS join (signed `unbound`, no declared host) no longer passes.
    #[test]
    fn an_unbound_or_undeclared_ws_join_is_refused() {
        let mut h = start_room_test_server("ws-unbound", 1);
        let (_c, res) =
            ws_join(&mut h, "h.example.org", Some(([0x47; 32], crate::signet::join_origin(None))));
        assert!(res.unwrap_err().contains("auth event origin mismatch"));
        let (_c, res) = ws_join(&mut h, "", None);
        assert!(res.unwrap_err().contains("didn't say which address"));
    }

    /// The JoinAccept identity proof is bound to the WS host: it verifies for
    /// a client that dialled that host and fails for one that dialled a relay.
    #[test]
    fn the_ws_identity_proof_is_bound_to_the_dialled_host() {
        use nostr::ToBech32;
        let mut h = start_room_test_server("ws-proof", 1);
        h.set_identity(Some(operator_paired_identity("ws-proof")));
        h.set_ws_public_hosts(h_hosts());
        let (_c, res) = ws_join(&mut h, "h.example.org:6767", None);
        let accept = res.expect("guest join to H's address");
        let proof = accept.server_identity.expect("a provisioned server sends a proof");
        let npub = nostr::Keys::new(nostr::SecretKey::from_slice(&OPERATOR_SECKEY).unwrap())
            .public_key()
            .to_bech32()
            .unwrap();
        use crate::server_identity::proof::{evaluate_server_identity, ServerAuthOutcome};
        let now = nostr::Timestamp::now();
        let at_h = ws_host_origin("h.example.org:6767");
        assert_eq!(
            evaluate_server_identity(Some(&npub), Some(&proof), &WS_NONCE, &at_h, now),
            ServerAuthOutcome::Verified(npub.clone())
        );
        let at_m = ws_host_origin("m.example.net:6767");
        assert!(matches!(
            evaluate_server_identity(Some(&npub), Some(&proof), &WS_NONCE, &at_m, now),
            ServerAuthOutcome::Refused(_)
        ));
    }

    /// Operator privileges still need a channel-bound (QUIC) join, even when
    /// the WS join is relay-protected by a configured public host.
    #[test]
    fn a_relay_protected_ws_operator_join_still_gets_no_snapshot() {
        use crate::transport::ClientTransport as _;
        let mut h = start_room_test_server("ws-op", 1);
        h.set_identity(Some(operator_paired_identity("ws-op")));
        h.set_ws_public_hosts(h_hosts());
        let (client, res) =
            ws_join(&mut h, "h.example.org", Some((OPERATOR_SECKEY, ws_host_origin("h.example.org"))));
        res.expect("the operator plays normally over WS");
        h.broadcast_operator_snapshot();
        while let Some(pkt) = client.try_recv_from_server() {
            if let Some((ptype, _)) = protocol::deserialize_header(&pkt) {
                assert_ne!(ptype, protocol::PacketType::OperatorSnapshot, "no snapshot over WS");
            }
        }
    }
}

/// T1-3 — which side ticks the block machines is decided at construction, by
/// whether a host client exists. These pin the wiring of
/// `GameServer::simulates_block_machines` in `start_inner`.
#[cfg(test)]
mod block_machine_flag_tests {
    use super::*;

    /// Unique per process so parallel test threads never share a world folder.
    /// `WebSocket { port: 0 }` + 0 remote players spawns no accept thread and
    /// binds no socket (the `start_room_test_server` pattern).
    fn start(tag: &str, num_local: usize) -> HostedServer {
        let world = format!("test-block-machines-{}-{tag}", std::process::id());
        HostedServer::start(num_local, world, 42, 0, RemoteTransport::WebSocket { port: 0 })
            .expect("hosted server starts")
    }

    #[test]
    fn a_dedicated_server_ticks_its_own_block_machines() {
        // 0 local players = the dedicated server (`server_main`): nobody else
        // will smelt, push or grow anything, so the server must.
        let hs = start("dedicated", 0);
        assert!(hs.server.simulates_block_machines);
    }

    /// W15 — a Library is begun only in a world that stays on without its owner. A dedicated server says so, before and
    /// after a world reset; a lending host, `--solo-hosted` and a `--no-lend` host never do, nor does a world with no
    /// server at all. (A Keep: `keep_world::tests::a_keeps_server_says_its_world_stays_on`.)
    #[test]
    fn only_a_server_that_runs_without_its_owner_says_its_world_stays_on() {
        let _worlds = crate::save::WorldsRootGuard::new("always-on");
        let mut dedicated = start("always-on-dedicated", 0);
        assert!(dedicated.server.world.works.always_on() && dedicated.saves_its_own_world());
        dedicated.server.world.clear();
        assert!(dedicated.server.world.works.always_on());
        let host = |tag: &str, world: HostWorld| {
            HostedServer::start_host(1, format!("always-on-{tag}"), 42, 0, RemoteTransport::WebSocket { port: 0 }, world).expect("starts")
        };
        let solo = HostedServer::start_solo("always-on-solo".to_string(), 42).expect("starts");
        for (what, hs) in [("a lending host", host("lent", HostWorld::Lent)), ("--no-lend", host("own", HostWorld::Owned)), ("--solo-hosted", solo)] {
            assert!(!hs.server.world.works.always_on() && !hs.saves_its_own_world(), "{what}");
        }
        assert!(!crate::world::World::new().works.always_on());
    }

    #[test]
    fn a_lan_host_server_leaves_block_machines_to_its_host_client() {
        // ≥ 1 local player = a host client exists and already ticks every
        // machine (and mirrors its block-entities in). A second tick here would
        // double every piston push.
        let hs = start("lan-host", 1);
        assert!(!hs.server.simulates_block_machines);
    }

    // ── the kick queue is taken by renaming it aside ──

    fn kick_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("axe_kick_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn npub_line(pk: &[u8; 32]) -> String {
        use nostr::ToBech32;
        format!("{}\n", nostr::PublicKey::from_slice(pk).unwrap().to_bech32().unwrap())
    }

    #[test]
    fn a_kick_written_while_the_queue_is_read_is_not_lost() {
        let dir = kick_dir("race");
        let (a, b) = ([1u8; 32], [2u8; 32]);
        std::fs::write(dir.join("kick"), npub_line(&a)).unwrap();
        // An admin command lands between the queue being taken and it being read.
        let taken = take_kick_queue_with(&dir, || {
            std::fs::write(dir.join("kick"), npub_line(&b)).unwrap();
        });
        assert_eq!(taken, vec![a], "this look takes only what was queued before it");
        assert_eq!(take_kick_queue(&dir), vec![b], "the late kick is still there for the next one");
        assert!(take_kick_queue(&dir).is_empty());
        assert!(!dir.join("kick").exists() && !dir.join("kick.taking").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_queue_left_half_taken_is_read_before_a_newer_one() {
        let dir = kick_dir("half");
        let (a, b) = ([3u8; 32], [4u8; 32]);
        std::fs::write(dir.join("kick.taking"), npub_line(&a)).unwrap();
        std::fs::write(dir.join("kick"), npub_line(&b)).unwrap();
        assert_eq!(take_kick_queue(&dir), vec![a]);
        assert_eq!(take_kick_queue(&dir), vec![b]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 2026-12 security review (A3): what a connection that never finishes its join may hold.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod pre_auth_tests {
    use super::*;

    /// A QUIC Initial from a source that never answers (a forged address) used to reserve a seat for the
    /// whole handshake timeout. The accept loop now validates the address first (a Retry), so it holds
    /// nothing; a real client, which answers the Retry, still connects.
    #[test]
    fn a_quic_initial_that_never_completes_holds_no_seat() {
        let _guard = crate::save::WorldsRootGuard::new("quic-forged");
        let sock = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let server_addr = sock.local_addr().unwrap();
        let mut hs = HostedServer::start_online(1, "quic-forged".into(), 7, 2, sock, HostWorld::Owned)
            .expect("start an online host");
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        // The client's real Initial, caught by a socket that stands in for a forged source.
        let catcher = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        catcher.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let client = rt.block_on(async { crate::network::create_client_endpoint() }).unwrap();
        let connecting = {
            let _in_rt = rt.enter();
            client.connect(catcher.local_addr().unwrap(), "axenstax-server").unwrap()
        };
        let mut buf = [0u8; 4096];
        let (n, _) = catcher.recv_from(&mut buf).expect("the client's Initial");
        let forger = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        forger.send_to(&buf[..n], server_addr).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(hs.current_remote.load(Ordering::Relaxed), 0, "a source that never answers holds no seat");

        // A real client still gets in.
        let real = crate::network::connect_to_server_with(server_addr, crate::network::Liveness::DEFAULT).unwrap();
        let mut reserved = false;
        for _ in 0..200 {
            hs.tick();
            if hs.current_remote.load(Ordering::Relaxed) == 1 {
                reserved = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(reserved, "a client that answers the Retry connects");
        drop(real);
        hs.shutdown();
        rt.block_on(async move {
            drop(connecting);
            drop(client);
        });
    }
}

/// 2026-12 security review (D4, D5): the session log's erasures are applied by the running server.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod forget_tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("axe_forget_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn server(dir: &std::path::Path, level: crate::privacy::PrivacyLevel) -> HostedServer {
        let world = format!("test-forget-{}-{}", std::process::id(), dir.file_name().unwrap().to_string_lossy());
        let mut hs = HostedServer::start(0, world, 7, 0, RemoteTransport::WebSocket { port: 0 }).expect("a server");
        hs.set_telemetry(dir.to_path_buf(), level);
        hs
    }

    const SESSIONS: crate::privacy::PrivacyLevel = crate::privacy::PrivacyLevel::Sessions { retention_days: 30 };

    fn on_disk(dir: &std::path::Path) -> Vec<String> {
        let log = crate::console_telemetry::SessionLog::load(dir);
        log.sessions.iter().map(|s| s.npub.clone()).collect()
    }

    #[test]
    fn a_queued_forget_is_applied_and_survives_the_next_flush() {
        let _guard = crate::save::WorldsRootGuard::new("forget-one");
        let dir = dir("one");
        let mut hs = server(&dir, SESSIONS);
        let now = current_unix_ts() as u64;
        hs.session_log.record_connect("npub1aaa", now);
        hs.session_log.record_connect("npub1bbb", now);
        hs.flush_telemetry();
        std::fs::write(dir.join("forget"), "npub1aaa\n").unwrap();
        hs.process_pending_forgets(&dir);
        hs.flush_telemetry();
        assert_eq!(on_disk(&dir), vec!["npub1bbb".to_string()], "A is gone, B stays");
        assert!(!dir.join("forget").exists() && !dir.join("forget.applying").exists(), "the queue is used up");
        std::fs::write(dir.join("forget"), "*\n").unwrap();
        hs.process_pending_forgets(&dir);
        hs.flush_telemetry();
        assert!(on_disk(&dir).is_empty(), "a purge empties the log");
        assert_eq!(std::fs::read_to_string(dir.join("sessions.jsonl")).unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_forget_whose_save_failed_is_applied_again_with_the_next() {
        let _guard = crate::save::WorldsRootGuard::new("forget-retry");
        let dir = dir("retry");
        let mut hs = server(&dir, SESSIONS);
        let now = current_unix_ts() as u64;
        for npub in ["npub1aaa", "npub1bbb", "npub1ccc"] {
            hs.session_log.record_connect(npub, now);
        }
        // The log cannot be written: a directory where its file goes.
        std::fs::create_dir_all(dir.join("sessions.jsonl")).unwrap();
        std::fs::write(dir.join("forget"), "npub1aaa\n").unwrap();
        hs.process_pending_forgets(&dir);
        assert!(dir.join("forget.applying").exists(), "kept for the next pass");
        // A new request comes in, and the log can be written again.
        std::fs::write(dir.join("forget"), "npub1bbb\n").unwrap();
        std::fs::remove_dir_all(dir.join("sessions.jsonl")).unwrap();
        hs.process_pending_forgets(&dir);
        assert_eq!(on_disk(&dir), vec!["npub1ccc".to_string()], "both requests applied");
        assert!(!dir.join("forget").exists() && !dir.join("forget.applying").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_line_that_is_not_an_npub_or_a_star_is_skipped() {
        assert_eq!(forget_token(" npub1abc "), Some("npub1abc".into()));
        assert_eq!(forget_token("*"), Some("*".into()));
        assert_eq!(forget_token("NPUB1ABC"), None);
        assert_eq!(forget_token("../etc"), None);
        assert_eq!(forget_token(""), None);
        assert_eq!(forget_token(&"a".repeat(129)), None);
    }

    #[test]
    fn privacy_none_empties_the_log() {
        let _guard = crate::save::WorldsRootGuard::new("forget-none");
        let dir = dir("none");
        let mut hs = server(&dir, SESSIONS);
        hs.session_log.record_connect("npub1aaa", current_unix_ts() as u64);
        hs.flush_telemetry();
        assert_eq!(on_disk(&dir).len(), 1);
        hs.set_telemetry(dir.clone(), crate::privacy::PrivacyLevel::None);
        hs.flush_telemetry();
        assert_eq!(std::fs::read_to_string(dir.join("sessions.jsonl")).unwrap(), "", "turning tracking off erases the history");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_server_started_at_privacy_none_empties_a_log_left_on_disk() {
        let _guard = crate::save::WorldsRootGuard::new("forget-start");
        let dir = dir("start");
        let mut old = crate::console_telemetry::SessionLog::default();
        old.record_connect("npub1aaa", current_unix_ts() as u64);
        old.save(&dir).unwrap();
        let mut hs = server(&dir, crate::privacy::PrivacyLevel::None);
        hs.flush_telemetry();
        assert_eq!(std::fs::read_to_string(dir.join("sessions.jsonl")).unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
