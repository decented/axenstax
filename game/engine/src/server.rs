//! Game server — authoritative world simulation.
//!
//! Owns all game state: block world, entities, combat, water, leaf decay,
//! mob spawning. Processes player inputs and produces world updates.
//! Runs at 20 TPS.

use glam::Vec3;

use crate::biome::BiomeGenerator;
use crate::block::{self, BlockRegistry};
use crate::chunk::CHUNK_SIZE;
use crate::combat::PlayerCombat;
use crate::entity;
use crate::inventory::Inventory;
use crate::leaf_decay::LeafDecaySystem;
use crate::physics::Player;
use crate::lava::LavaSystem;
use crate::water::WaterSystem;
use crate::world::{World, MAX_CHUNK_Y};
// BRIDGE: `REACH_DISTANCE` (server-authoritative reach check) is declared but
// not enforced here — the joiner reach check lives in `hosted_server.rs`
// (`block_change_within_reach`) and the local one in block_interact.rs. Wire
// it in when GameServer owns its own reach enforcement. (Server-side column
// streaming lives in `server_stream.rs`, Phase B1.)
/// Block reach distance.
#[allow(dead_code)]
const REACH_DISTANCE: f32 = 5.0;

/// Per-player server-side state.
pub struct ServerPlayer {
    /// Fixed at accepted join; trusted local slots retain their own policy.
    pub inventory_mode: crate::action_identity::InventoryMode,
    pub action_frontier: Option<crate::action_identity::ActionFrontier>,
    pub action_queue: Option<crate::action_queue::ActionQueue>,
    pub action_results: Option<crate::action_results::ActionResults>,
    pub pack_session: Option<crate::pack_state::PackSession>,
    pub(crate) quest_session: Option<crate::quest_state::QuestSession>,
    pub(crate) quest_next_incarnation: u64,
    pub(crate) gameplay_clock: crate::quest_state::GameplayClock,
    pub pack_flight: Option<crate::pack_state::PackFlight>,
    pub pack_next_incarnation: u64,
    /// Validated overflow feedback waits for a pending canonical fence.
    pub pack_unfit_feedback: Vec<(u32, u8)>,
    /// Once-per-death inventory hook, reset on entering or respawning.
    pub death_handled: bool,
    pub player: Player,
    /// A local slot: the host's own player's inventory as saved/restored.
    /// A server-simulated player (joiner or guest): the SHADOW the server
    /// keeps of its inventory (C1, `joiner_inventory`) — empty at attach, fed
    /// every gain the server decides (pickups, the drops of the joiner's
    /// breaks, interaction products) and every consume it accepts (plain
    /// block placements, interaction outcomes, C2a accepted eats, C2b
    /// Q-drops). C3a-2a: it is the 36 slots of the server's copy of the
    /// joiner's window (with [`Self::armour`], [`Self::cursor`],
    /// [`Self::craft_grid`] and [`Self::station`]), which every window op the
    /// client applies is applied to by the same rule (`window_ops`). It
    /// doesn't see what the client does alone (the inventory it joined with,
    /// chests, local uses, tool wear), so it drifts and checks nothing yet
    /// (log-only).
    pub inventory: Inventory,
    pub combat: PlayerCombat,
    pub hotbar_slot: usize,
    /// Camera yaw (radians) — relayed from client InputPacket for state broadcast.
    pub yaw: f32,
    /// Camera pitch (radians) — relayed from client InputPacket for state broadcast.
    pub pitch: f32,
    /// Currently held item (block ID) — relayed from client for rendering on other clients.
    pub held_item: u16,
    /// Tool-capable held-item wire ref relayed from the client's InputPacket
    /// (`item_kind::*` + id). Authoritative source of the broadcast held item
    /// for server-simulated (remote) players, whose `inventory` is only the
    /// server's shadow of theirs (C1) and may not hold what is in their hand.
    /// EMPTY/0 until the first input arrives.
    pub held_kind: u8,
    pub held_id: u16,
    /// v101 (off-hand plan, slice 2) — the held item's tool type and the
    /// off-hand item, relayed from the client's InputPacket for every player
    /// (`held_tool`, `off_kind`/`off_id`/`off_tool`): presentation only, the
    /// avatar broadcast's. Client-asserted, like `held_kind`; the possession
    /// shadow's off-hand is [`Self::offhand`].
    pub held_tool: u8,
    pub off_held: crate::protocol::HeldWire,
    /// The next input to simulate for this player (remote clients only; local
    /// players are position-authoritative). Consumed by
    /// `GameServer::tick_player_physics` when present.
    pub pending_intent: Option<QueuedInput>,
    /// Inputs that arrived while one was already pending (network jitter
    /// bunching two inputs into one tick, or a client frame hitch sending
    /// several at once). Consumed after `pending_intent`, one a tick plus any
    /// banked [`Self::step_credit`], so no movement step is dropped — and a
    /// client flooding inputs still only moves one step a tick. Bounded by
    /// [`MAX_QUEUED_INTENTS`] (oldest dropped). See [`ServerPlayer::queue_input`].
    pub intent_queue: std::collections::VecDeque<QueuedInput>,
    /// Steps this player may take this tick: one more each server tick, up to
    /// [`MAX_STEP_CREDIT`], spent one per input simulated. A tick with no
    /// input waiting (a hitch on the client's side or the network's) banks
    /// its step, so the late inputs catch up when they arrive (at most
    /// [`MAX_INTENTS_PER_TICK`] a tick) instead of standing in the queue.
    pub step_credit: u32,
    /// Sequence number (`InputPacket.tick`) of the last input whose effect is
    /// in this player's server state: simulated by `tick_player_physics`,
    /// applied directly (position-trusted local slots), or deliberately
    /// ignored (a dead joiner's input). Sent back to that client as
    /// `StateUpdatePacket.last_acked_input` so its prediction drops the
    /// inputs the server has already applied and replays the rest
    /// (Spec 04 §5.3). Monotonic; zero until the first input. Differs from
    /// `last_input_tick` (highest RECEIVED) while inputs wait in the queue.
    pub last_applied_input: u64,
    /// Whether this player is server-simulated (true for remote clients) vs
    /// client-position-trusted (true for local players). Set at connect time.
    pub server_simulated: bool,
    /// Whether the player's transport is still live. `hosted_server.rs` keeps
    /// slot indexes stable on disconnect (its parallel `transports` array), so
    /// the `ServerPlayer` lingers — this flag stops the ghost slot from acting
    /// on the world (e.g. hoovering item drops nobody can receive). Local
    /// players are always connected.
    pub connected: bool,
    /// Highest `InputPacket.tick` consumed from this player. Monotonic; older
    /// packets are dropped as replays. Zero means no input consumed yet.
    pub last_input_tick: u64,
    /// Phase 2 — sneak signal from the player's most recent input, retained
    /// for the per-tick avatar broadcast. `pending_intent` is consumed by
    /// `tick_player_physics` before `broadcast_state` runs, so the broadcast
    /// can't read it directly; we latch sneak/acting here at input time.
    pub last_sneak: bool,
    /// Phase 2 — "acting" (break_block || place_block) from the player's most
    /// recent input. Drives the SWINGING flag on the avatar. Latched at input
    /// time for the same reason as `last_sneak`.
    pub last_acting: bool,
    /// Phase 2 — magnitude of the player's most recent analog move input
    /// (`hypot(move_forward, move_right)`). Used as the walk signal for
    /// position-trusted local players, whose `player.velocity` is never
    /// server-simulated (only `pos` is overwritten from the InputPacket).
    /// Server-simulated players use real `player.velocity` instead.
    pub last_move_mag: f32,
    /// Skin reference for this player: a `u64` content hash
    /// (`CosmeticDescriptor::skin_key`). `0` = default skin (sentinel). Copied
    /// from the client's `JoinRequestPacket.skin_key` at join time and broadcast
    /// verbatim on every `PlayerState` (see `collect_player_state`). The skin
    /// BYTES are delivered out-of-band (gated). Defaults to `0`.
    pub skin_key: u64,
    /// Verified Signet pubkey (x-only, 32 bytes) for an authenticated remote
    /// player, set at join time from the verified `auth_event`. `None` for local
    /// players and for guest joins on an open server. This is the identity source
    /// for economy-block ownership (the `LocalPlayer(pidx)` → `Npub` convergence
    /// the economy specs are waiting on — Phase 4 of the Signet-auth spec).
    pub verified_pubkey: Option<[u8; 32]>,
    /// Final display handle: the verified credential name (disambiguated against
    /// other present players), or the sanitised asserted name for a guest. Empty
    /// for local players. Broadcast in the `Joined` player event.
    pub display_name: String,
    /// World chat (Phase 2) — this player's effective comms level, `min(charter
    /// ceiling, operator policy)`, resolved at join from Charter for a verified
    /// player; see `docs/foundations/2026-09-05-world-chat.md` §3.3. Defaults
    /// to `Blocked` — the most restrictive level — so a guest, a split-screen
    /// seat or an unsigned slot 0 hears nothing (room lines included) unless a
    /// verified player's own Charter/guardian policy raises it (audit
    /// 2026-09-27; §3.5).
    pub comms: crate::comms::Party,
    /// World chat (Phase 2) — this player's own address book: who they've
    /// classified, and as what tier. Phase 4 fills this in from Signet/
    /// Kenspeckle contacts. An empty book is safe by construction — `tier_of`
    /// falls back to `Stranger`, so an `Approved` player simply talks to
    /// nobody until contacts arrive; the gap can never widen who is heard.
    pub contacts: std::collections::HashMap<[u8; 32], crate::comms::Tier>,
    /// World chat (Phase 2) — this player's per-minute chat token bucket.
    /// See `crate::comms::RateLimiter`.
    pub chat_rate: crate::comms::RateLimiter,
    /// Does this player's client generate this world's terrain differently
    /// (gap-audit T2-9)? Set at join from the fingerprint its `JoinRequest`
    /// announced for the world's generator (v95,
    /// `hosted_server::joiner_worldgen_fingerprint`): a joiner regenerates
    /// terrain locally, so a different one means its terrain may differ from
    /// the host's. Local players run this build: `false`. Read through
    /// [`ServerPlayer::worldgen_mismatch`].
    pub worldgen_mismatch: bool,
    /// Where this player respawns (MP-A3): the position they were created at,
    /// which for a joiner is the spawn its `JoinAccept` named. The joiner's
    /// bed / `/spawnpoint` spawns are client-side only, so the server's
    /// respawn point is still the join spawn.
    pub spawn_pos: Vec3,
    /// How many consecutive server ticks this player's copy has been dead
    /// (MP-A3); `0` while alive. [`GameServer::respawn_player`] honours a
    /// `Respawn` only once this reaches [`MIN_DEAD_TICKS_BEFORE_RESPAWN`], so a
    /// client that reports zero health and immediately asks to respawn does not
    /// get a free teleport home with full health.
    pub dead_ticks: u32,
    /// FU4a (FU3 verify L1) — this player's life: the respawns the server has
    /// answered (`HostedServer::handle_respawn`). Edits waiting past the edit
    /// budget carry the life they were made in, and one from an earlier life
    /// is sent back, not applied.
    pub respawns: u32,
    /// MP-A3 — a remote slot whose join handshake has not completed. Such a
    /// body is not in the world yet: it takes no survival damage (a slow
    /// handshake underwater used to drown it inside the pre-auth window), picks
    /// nothing up (the grant would be dropped) and is no mob's target. Set when
    /// the transport attaches; cleared, with a full reset of its combat state,
    /// by [`ServerPlayer::enter_world`] when the handshake completes. `false`
    /// for every other player (local ones never handshake).
    pub awaiting_join: bool,
    /// Keep slice 2b — a joiner a restore brought back. Its sidecar is still the
    /// truth (its correction debt isn't live again until it re-attaches), so the
    /// slot isn't saved and doesn't read as owing nothing. Cleared by
    /// [`ServerPlayer::enter_world`]; a re-attach to a fresh slot starts clear.
    pub awaiting_reattach: bool,
    /// Spawn protection (`crate::spawn_protection`): server ticks left in
    /// which hostile melee does not hurt this body and (on an owning server)
    /// hostile mobs do not target it; blasts are not shielded, and a lending
    /// host's mob targeting is not gated (see that module's doc). Armed by
    /// [`ServerPlayer::enter_world`] and `GameServer::respawn_player`, ended
    /// early by a hit on a mob; 0 otherwise.
    pub spawn_protection: u32,
    /// The last tick this body damaged a hostile.
    pub(crate) struck_hostile_tick: Option<u64>,
    pub(crate) hearth_return: Option<crate::hearth_return::HearthReturn>,
    /// Whether this life had quiet nights when it ended. None until sampled.
    pub(crate) hearth_death_kept: Option<bool>,
    pub(crate) last_hearth_return_tick: Option<u64>,
    /// MP-D2a — the armour points this joiner's latest input says it wears
    /// (`InputPacket.armour_points`). Its armour lives in its client's
    /// inventory (known debt); the server only needs the total to soak the
    /// mob and lava/fire hits it lands on the body. 0 for a local slot.
    pub armour_points: u8,
    /// MP-D2b — hits the server landed on this joiner's body since the last
    /// `PlayerEventType::ArmourWorn` (each wears its client-held armour once,
    /// the single-player rule). Drained by `HostedServer` every tick.
    pub armour_wear_hits: u8,
    /// Off-hand release (slice 5) — the raised flag of this joiner's latest input
    /// (`InputPacket.shield_raised`), latched like `last_sneak`. Client-asserted:
    /// it protects only while the server's copy of the window holds a shield
    /// ([`Self::shield_guard`]) and only by the server's own tick count.
    pub shield_latch: bool,
    /// pt1124 (0.2.43) — the look of this joiner's latest input
    /// (`InputPacket.spyglass_raised`), latched like `shield_latch`. Relayed as
    /// `player_flags::SIGHTING`; the body's sneak-speed walk comes from the queued
    /// input itself (`PlayerIntent::sighting`). Never protects.
    pub sighting_latch: bool,
    /// Guardian copy GC-2 (v117): this seat's chat is copied to a grown-up, from its latest
    /// `InputPacket.chat_copied` (the host's own seat sends it over its loopback). Client asserted: it
    /// only ever adds the name mark. Stamped on its chat lines (`ChatDeliverPacket.from_copied`) and
    /// told to every client as `PlayerEventType::ChatCopied` when it changes. Not saved.
    pub chat_copied: bool,
    /// Consecutive server ticks the latch has been set with a shield held in
    /// the server's copy (`shield::next_raised_ticks`): the server counts the
    /// raise itself and never takes a client's count.
    pub shield_ticks: u32,
    /// Durability the server's blocks owe this joiner's shield since the last
    /// `PlayerEventType::ShieldWorn` (`1 + floor(damage)` per wearing block), each
    /// entry naming the shield it is owed against by hand and durability. Drained by
    /// `HostedServer` every tick (before the deaths settle), like
    /// `armour_wear_hits`; until then it counts against the shield's EFFECTIVE
    /// durability ([`Self::effective_shield`]).
    pub shield_owed: Vec<crate::shield::ShieldOwed>,
    /// The flag was raised with no shield in the server's copy, and it has been
    /// said so in the log (once per connection).
    pub shield_flag_logged: bool,
    /// MP-D2b — ticks until this joiner's next one-shot mob interaction is
    /// taken (`EntityInteract`): the server's copy of the client's 8-tick
    /// right-click cooldown, less a little network jitter.
    pub interact_cooldown: u32,
    /// Review D2b MEDIUM-1 — the generation of the connection holding this
    /// slot (`GameServer::next_attach_gen`, bumped by every remote attach;
    /// 0 for a local slot). A joiner's hit stamps it
    /// (`combat::Attacker::Remote`), so a kill or a breed credited to a slot
    /// a later joiner now holds credits nobody.
    pub attach_gen: u32,
    /// Review D2b LOW-2 — the server tick from which this joiner's next swing
    /// is due (`hosted_server::land_joiner_swing`): each accepted swing moves
    /// it a full `combat::ATTACK_COOLDOWN` on, and a swing is taken up to
    /// `ATTACK_COOLDOWN_JITTER_TICKS` early. Swings may bunch with network
    /// jitter, but never beat the client's own rate on average.
    pub next_swing_tick: u64,
    /// C3c-2 — the server tick from which this joiner's next `Shoot` is due:
    /// each accepted shot moves it a full `shot::SHOT_COOLDOWN_TICKS` on, and
    /// a shot is taken up to `shot::SHOT_JITTER_TICKS` early (the swing's
    /// shape, [`Self::next_swing_tick`]).
    pub next_shot_tick: u64,
    /// C3c-2 — this joiner's line in the water: the server tick its fish
    /// bites (`ItemAction::Cast`, drawn on the server's seed); `None` with no
    /// cast. A `Reel` ends it.
    pub fishing: Option<u64>,
    /// C2b — the pacing of this joiner's Q-drops
    /// (`item_actions::DropBucket`): a drop past it waits in the client's
    /// inbound queue.
    pub drop_bucket: crate::item_actions::DropBucket,
    /// C1 — this connection's log-only possession-check counters
    /// (`joiner_inventory::PossessionTally`), summarised in the log when it
    /// leaves.
    pub possession: crate::joiner_inventory::PossessionTally,
    /// Tier 3 S6b-2 (§R.2 b) — a joined build debited this seat's copy and no record captured since has been
    /// published. A save that cannot capture this seat's record stops before its commit. Memory only; a `Cell` so
    /// the save paths (which take `&self`) clear it once a record lands.
    pub lock_unsaved: std::cell::Cell<bool>,
    /// C3d run 12 (S1, Q15) — this seat's Strict refusals by kind.
    pub strict_refusals: crate::strict_admission::RefusalTally,
    /// C3d run 13 (run-12 review LOW-3) — this seat's recent live correction
    /// `Replace`s (`strict_admission::CorrectionRate`).
    pub strict_corrections: crate::strict_admission::CorrectionRate,
    /// C2a — ticks until this joiner's next `Eat` is taken: the server's
    /// copy of the client's cooldown after eating
    /// (`item_actions::EAT_COOLDOWN_TICKS`), counted down every tick.
    pub eat_cooldown: u32,
    /// C2a — the night (`item_actions::NightCalendar`) this joiner last slept
    /// in a bed; `None` until its first sleep. Once a night.
    pub slept_night: Option<u32>,
    /// World handover: this seat's progression has been tracked since a
    /// verified signed admission on THIS attach (set at JoinAccept), and how
    /// many kill credits the server has queued for it since. A tracked seat
    /// with no credits holds default progression for the whole session (the
    /// joined client starts from empty maps); anything else is not proven.
    pub progression_tracked: bool,
    /// Mutable identity-bound maps share the canonical joiner save.
    pub(crate) personal: Option<crate::joiner_save::BoundPersonal>,
    pub(crate) personal_read_failed: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) personal_delivery: crate::personal_sync::Delivery,
    pub progression_credits: u32,
    /// C3a-2a — the server's copy of a joiner's four armour slots
    /// (`ArmourSlot as usize`), moved by its window ops and worn by the hits
    /// the server lands (`window::wear_armour`). Damage still uses the
    /// client's word, [`Self::armour_points`], until C3d. Empty for a local
    /// slot.
    pub armour: [Option<crate::armour::ArmourItem>; 4],
    /// v101 (off-hand plan, slice 2) — the server's copy of a joiner's
    /// off-hand, a window place beside the armour: moved by its window ops
    /// (`WindowClick::Offhand`, `SwapHands`), paid from by its off-hand uses
    /// (`joiner_actions::take_owed_search`), saved in the sidecar (v6).
    /// Empty for a local slot.
    pub offhand: Option<crate::item::ItemStack>,
    /// C3a-2a — the server's copy of the stack on the joiner's cursor.
    pub cursor: Option<crate::item::ItemStack>,
    /// C3a-2a — the server's copy of the joiner's crafting grid.
    pub craft_grid: crate::window::CraftGrid,
    /// C3a-2a — the screen the joiner has open, by its last `OpenPlayer` /
    /// `OpenTable` (a close that returned everything resets it): the grid's
    /// size, and the table whose reach the result click checks.
    pub station: crate::window::Station,
    /// C3a-fix-2 B-L2 — how many ticks the server has watched the open
    /// table's cell stop being a crafting table (`window_ops::watch_table`);
    /// `None` while it stands, or until the first tick that sees it gone. The
    /// table verdict's grace ([`crate::window::SERVER_TABLE_GRACE_TICKS`]).
    pub table_gone_ticks: Option<u8>,
    /// C3a-fix-1 — the server's own changes to this joiner's window (grants,
    /// owed takes, armour and weapon wear), numbered and waiting until its
    /// client reports it applied them (`window_events`), with the mirror's
    /// op-sequence check, join baseline and counters. Fresh per attach.
    pub window_events: crate::window_events::WindowEvents,
    /// OC — whether this session's correction debt is fully known
    /// (`joiner_save::ObligationHistory`): set at join from the joiner's
    /// save (`Complete` with none, and for a guest), sticky once
    /// `Incomplete`: marked at join (a v1 save: `LegacyV1`; an unreadable
    /// save: `Unreadable`; a join sync that left an owed entry out:
    /// `Overflow`) and at the live server-copy apply sites (a debt past the
    /// carried bound: `Overflow`). A capture marks only its own record, never
    /// the session. Fresh per attach.
    pub obligations: crate::joiner_save::SessionObligations,
    /// C3b-1 — the cell of the real container (chest, dispenser, dropper,
    /// furnace) this joiner has open, set when the server opens it on
    /// `OpenContainer` and cleared by `Close`, `OpenPlayer`, `OpenTable`, or
    /// the container going. Container ops act on it; it is pushed every tick
    /// it changes (`window_ops::container_push`).
    pub open_container: Option<[i32; 3]>,
    /// C3b-1 / C3b-fix-a — this joiner's containers
    /// (`window_ops::ContainerViews`): the kind of the one `open_container`
    /// names, the model of its client's mirror (the view its next container
    /// op is predicted on, C-M1; pushes diff against it with the views still
    /// on their way), and its believed-units bound (C-L3).
    pub container_sent: crate::window_ops::ContainerViews,
    /// C3b-1 — the `op_seq` of the last window op applied from this joiner
    /// (`WindowSlotSetPacket::op_seq_applied`).
    pub last_window_op_seq: u32,
    /// C3b-2 — the composter, drying rack, campfire, item frame and hive
    /// views this joiner has been shown (`block_views::ViewsSent`). Fresh
    /// per attach.
    pub block_views: crate::block_views::ViewsSent,
    /// C3c-1-fix (M-4) — this joiner's use-tagged edits refused since the
    /// last broadcast (`HostedServer::refuse_use`), sent once each in its
    /// next `StateUpdate` (`refused_uses`). Fresh per attach.
    pub refused_uses: Vec<crate::protocol::RefusedUse>,
    /// MP-D2c-1 — the mount (a rideable mob or a cart, in this server's ECS)
    /// this server-simulated player rides, seated by its `Mount` request.
    /// While `Some` its inputs walk nothing: the latest steers the mount
    /// ([`Self::seat_input`]) right before entity physics, and after physics
    /// the body is pinned to the seat (`riding::follow`) — no `Player::tick`,
    /// speed cap or entity push. Sent to its client as
    /// `StateUpdatePacket.own_riding`. Always `None` for a local slot (a
    /// host's own seat is its client's).
    pub riding: Option<hecs::Entity>,
    /// MP-D2c-1 — the ride's own state (the Nostrich's wind-up).
    pub ride: crate::riding::RideState,
    /// MP-D2c-1 — what the latest input applied asks of the mount (its
    /// movement axes, yaw, sneak, held jump). Held between inputs, as keys
    /// are held.
    pub seat_input: crate::riding::SeatInput,
    /// MP-D2c-1 — a host's local slot is seated (its client says so each
    /// tick, `HostedServer::sync_local_seats`): broadcast as
    /// `player_flags::SEATED`.
    pub local_seated: bool,
    /// Selected item sampled from a lending seat. Local inventories live
    /// on the client. This projection never authorises a payment or feed.
    pub(crate) local_lure: Option<crate::protocol::ItemRef>,
    /// Tier 3 S8g-2 (plan §3.2) — the body's epoch: one more at every life and seat transition
    /// ([`Self::fence_body`]: a death, a respawn or hearth return, a seat taken or left). Sent to
    /// its client in `StateUpdatePacket.own_body`, which replays no input of an older epoch.
    pub body_epoch: u32,
    /// Tier 3 S8g-2 — the first input sequence of [`Self::body_epoch`]: one past the last input
    /// RECEIVED at the transition ([`Self::last_input_tick`], set at intake for every input,
    /// a dead body's ignored ones included), so no input sent before it is ever replayed.
    pub epoch_from: u64,
    /// Tier 3 S8g-2 — this death has fenced the body already (cleared at respawn), so the dead
    /// branch of the step and the end-of-tick pass fence it once, whichever sees it first.
    pub death_fenced: bool,
    /// Tier 3 S8g-2 (plan §8.6) — a host's own seat's rope as its client last sampled it
    /// (`HostedServer::sync_local_ropes`, with the seat's position, alive, rope inside the peer
    /// gate), for the peer list (`HostedServer::peer_rope_list`). A server-simulated body's rope
    /// is its own [`crate::physics::Player::rope`]; this is `None` for it.
    pub trusted_rope: Option<crate::grapple::Rope>,
    /// Tier 3 S8g-2 — a grapple fire this joiner's server copy could not back (no hook in its
    /// effective off-hand) was logged; once per attach.
    pub grapple_flag_logged: bool,
    /// Tier 3 S8b P3b — a grapple fire edge from a seated joiner's input, waiting for
    /// [`steer_seats`] (on a blimp with a hook in the off-hand it ropes down; otherwise dropped).
    pub seat_rope_down: bool,
}

/// Location resolved from the world that actually swept this death. Absence of a
/// village is authoritative, including outside a lending server's borrow window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathLocation {
    position: Vec3,
    village: Option<crate::reputation::VillageId>,
}

impl DeathLocation {
    pub fn from_world(world: &World, position: Vec3) -> Self {
        Self { position, village: crate::reputation::village_at_position(world, position) }
    }

    #[cfg(test)]
    pub(crate) fn village(self) -> Option<crate::reputation::VillageId> {
        self.village
    }
}

/// Legacy test adapter for the pre-D4 client death attribution seam:
/// `combat::attribute_kill` over this client's players (`locals`:
/// `(position, dead)` per slot). A joiner's kill is queued as a `KillEvent`
/// on the host's server (`server`; `None` in single-player, where no joiner
/// exists) and credits nobody here. Returns the local player to credit.
#[cfg(test)]
pub fn route_client_kill(
    server: Option<&mut GameServer>,
    attacker: Option<crate::combat::Attacker>,
    kind: crate::mob::MobType,
    location: DeathLocation,
    tamed: bool,
    locals: &[(Vec3, bool)],
) -> Option<usize> {
    // Review D2b LOW-5 — the nearest-player fallback sees the joiners too.
    let joiners = server.as_deref().map(GameServer::joiner_bodies).unwrap_or_default();
    match crate::combat::attribute_kill(attacker, location.position, locals, &joiners) {
        crate::combat::KillCredit::Local(idx) => Some(idx),
        crate::combat::KillCredit::Remote { slot, generation, nearest } => {
            if let Some(server) = server {
                server.queue_kill_event_at(slot, generation, kind, location, tamed, nearest);
            }
            None
        }
        crate::combat::KillCredit::Nobody => None,
    }
}

/// Where `initial_load` centres a world with no player to centre it on (a
/// dedicated server): the chunk round the origin. Only a place to START
/// loading — never a spawn point; that is [`GameServer::world_spawn`].
const INITIAL_LOAD_CENTRE: Vec3 = Vec3::new(0.5, 80.0, 0.5);

/// Ticks a server-simulated player's copy must have been dead before a
/// `Respawn` request is honoured (MP-A3). One second at 20 TPS — about the
/// least a person needs to see "You died" and click. A quicker request is
/// ignored, not queued: the client re-sends an unanswered `Respawn` every
/// [`crate::remote_client::RESPAWN_RESEND_TICKS`] (= this), so an honest quick
/// click lands on the resend.
pub const MIN_DEAD_TICKS_BEFORE_RESPAWN: u32 = 20;

/// Resolve the [`ItemRef`] a player is currently holding from the item in
/// their active hotbar slot. Empty / out-of-range slots resolve to `Empty`.
/// Correct only when the player's `inventory`/`hotbar_slot` are kept live
/// server-side — i.e. local (position-trusted) players. Remote players read
/// `held_kind`/`held_id` (client-authoritative) instead, since their
/// server-side inventory is the server's shadow of theirs (C1,
/// `joiner_inventory`), which drifts from the client's.
pub fn server_player_item_ref(sp: &ServerPlayer) -> crate::protocol::ItemRef {
    match sp.inventory.hotbar_slot(sp.hotbar_slot) {
        Some(stack) => crate::inventory::item_to_ref(&stack.item),
        None => crate::protocol::ItemRef::Empty,
    }
}

/// Resolve the wire `(held_kind, held_id)` pair to broadcast for a player,
/// picking the correct source for the player type:
///   - server-simulated (remote) players → the client-sent `held_kind`/
///     `held_id` relayed each tick (their server-side inventory is only the
///     server's shadow of theirs — C1 — so resolving from it could broadcast
///     a wrong item; the Phase 2 regression this fixes).
///   - local (position-trusted) players → resolve from the host's own live
///     inventory via `server_player_item_ref`.
pub fn broadcast_held_ref(sp: &ServerPlayer) -> (u8, u16) {
    if sp.server_simulated {
        (sp.held_kind, sp.held_id)
    } else {
        // Armour, Plans and books have no `ItemRef` (the possession claim never
        // names them): the avatar's kind for it comes from `HeldWire::of`.
        match sp.inventory.hotbar_slot(sp.hotbar_slot).map(|s| &s.item) {
            Some(item) if matches!(item, crate::item::Item::Armour(_) | crate::item::Item::Plan(_) | crate::item::Item::Book(_)) => {
                let wire = crate::protocol::HeldWire::of(Some(item));
                (wire.kind, wire.id)
            }
            _ => server_player_item_ref(sp).to_wire(),
        }
    }
}

/// v101 — the held item and the off-hand item to broadcast for a player, as
/// the avatar wire carries them ([`crate::protocol::HeldWire`]): relayed from
/// the client's input for a server-simulated player, resolved from the live
/// body for a local one (its off-hand, either way, is what its client's input
/// said: `off_held`).
pub fn broadcast_held_wires(sp: &ServerPlayer) -> (crate::protocol::HeldWire, crate::protocol::HeldWire) {
    use crate::protocol::HeldWire;
    let (kind, id) = broadcast_held_ref(sp);
    if sp.server_simulated {
        (HeldWire { kind, id, tool: sp.held_tool }, sp.off_held)
    } else {
        let tool = sp.inventory.hotbar_slot(sp.hotbar_slot).map_or(HeldWire::NO_TOOL, |s| HeldWire::of(Some(&s.item)).tool);
        // A host's own seat keeps no off-hand copy here (the shadow's
        // `offhand` is a joiner's): its client's input fills `off_held`.
        (HeldWire { kind, id, tool }, sp.off_held)
    }
}

/// Locomotion state + flag bits from sim/input. Crouch is a flag, not a
/// state, so it can combine with idle/walk.
///
/// `anim_state`: 0 idle, 1 walk, 2 jump (in-air). `flags`: SWINGING iff
/// acting (break or place this tick), CROUCHING iff sneak, ON_GROUND iff
/// on_ground.
pub fn player_anim_fields(speed: f32, on_ground: bool, sneak: bool, acting: bool) -> (u8, u8) {
    use crate::protocol::player_flags as pf;
    const WALK_EPS: f32 = 0.05;
    let anim_state: u8 = if !on_ground {
        2
    } else if speed > WALK_EPS {
        1
    } else {
        0
    };
    let mut flags = 0u8;
    if acting {
        flags |= pf::SWINGING;
    }
    if sneak {
        flags |= pf::CROUCHING;
    }
    if on_ground {
        flags |= pf::ON_GROUND;
    }
    (anim_state, flags)
}

/// MP-D2c-1 — steer every seated joiner's mount one tick from its latest
/// input (`riding::steer`, the rule every seat runs): right before entity
/// physics, wherever that runs — `GameServer::tick` on a world the server
/// owns, the host client's tick on a lent one (`HostedServer::steer_joiner_seats`).
/// A dismount gesture (sneak, a sinking Nostrich, a jump off a cart) gets the
/// rider off and onto its feet. A rider dead or gone is left to the follow
/// (`GameServer::follow_seats`).
/// Tier 3 S8g-2 (plan §4.3) — the rope edges of one input step as the server authorises them for
/// a joiner's body: a fire needs a finite look and a Grappling Hook in its copy's EFFECTIVE
/// off-hand ([`ServerPlayer::effective_off_hook`]); an unbacked fire is dropped (logged once per
/// attach). A rope out with no hook there lets go. The input's held fields are never read for it.
pub(crate) fn authorise_grapple(sp: &mut ServerPlayer, intent: &mut crate::player_intent::PlayerIntent, yaw: f32, pitch: f32) {
    if !intent.grapple_fire && sp.player.rope.is_none() {
        return;
    }
    let hook = sp.effective_off_hook();
    if intent.grapple_fire && !(hook && yaw.is_finite() && pitch.is_finite()) {
        intent.grapple_fire = false;
        if !sp.grapple_flag_logged {
            sp.grapple_flag_logged = true;
            log::warn!("{}: a grapple fire its server copy cannot back (no hook in the off-hand, or no finite look) was dropped", sp.display_name);
        }
    }
    if sp.player.rope.is_some() && !hook {
        intent.grapple_release = true;
    }
}

pub fn steer_seats(players: &mut [ServerPlayer], ecs: &mut hecs::World, world: &World, registry: &BlockRegistry) {
    for sp in players.iter_mut() {
        let Some(mount) = sp.riding else { continue };
        if !sp.is_present_and_alive() {
            continue;
        }
        // Tier 3 S8b P3b — G from a blimp's seat with a hook in the server copy's effective
        // off-hand: off the seat (a body transition, fenced first since a fence cuts the rope)
        // and onto a rope from the keel. Without one the edge is dropped and the rider stays.
        if std::mem::take(&mut sp.seat_rope_down) && crate::blimp::is_blimp(ecs, mount) && sp.effective_off_hook() {
            sp.riding = None;
            sp.fence_body();
            crate::blimp::rope_down(ecs, mount, &mut sp.ride, &mut sp.player, true);
            continue;
        }
        if crate::riding::steer(ecs, world, mount, &sp.seat_input, &mut sp.ride).is_some() {
            sp.dismount(ecs, world, registry);
        }
    }
}

/// Build the broadcast PlayerState for one player. Single source of truth for
/// the per-player state-collection logic used by HostedServer::broadcast_state
/// and exercised directly by integration tests.
///
/// `idx` is the player slot index — `ServerPlayer` carries no index of its own,
/// so the caller (which iterates the players Vec) supplies it.
pub fn collect_player_state(sp: &ServerPlayer, idx: u32) -> crate::protocol::PlayerState {
    // Phase 2 — real held item + locomotion/flags. Source per player type
    // (remote: client-sent ref; local: live inventory) is encapsulated in
    // broadcast_held_ref.
    let (held, off) = broadcast_held_wires(sp);
    // Server-simulated (remote) players have real physics: horizontal velocity
    // + on_ground come from the sim. Local position-trusted players don't run
    // server physics (only pos is overwritten from the InputPacket), so
    // velocity/on_ground are stale — fall back to the latched analog move
    // magnitude for the walk signal and assume grounded (the InputPacket
    // carries no on_ground signal). CONCERN: local players never report
    // jump/airborne; acceptable until single-player routes through server-sim
    // (Known debt).
    let (speed, on_ground) = if sp.server_simulated {
        let v = (sp.player.velocity.x.powi(2) + sp.player.velocity.z.powi(2)).sqrt();
        (v, sp.player.on_ground)
    } else {
        (sp.last_move_mag, true)
    };
    let (mut anim_state, mut flags) = player_anim_fields(speed, on_ground, sp.last_sneak, sp.last_acting);
    // MP-D2c-1 — a seated rider sits still on its mount (its sneak steers a
    // Nostrich's drift; it is not a crouch), at the seat its body is pinned
    // to. No sit pose is drawn yet: `SEATED` says which it is.
    if sp.seated() {
        use crate::protocol::player_flags as pf;
        anim_state = 0;
        flags = (flags & pf::SWINGING) | pf::SEATED;
    } else {
        // Off-hand release (slice 5) and pt1124 (0.2.43) — the raised pose, relayed
        // as a flags bit (presentation only): the ONE pose the server takes from the
        // player's claims and its copy of the hands (review 4 item 4), so a peer never
        // sees a spyglass in an empty hand, nor a look over a shield that guards.
        match sp.raised_pose() {
            Some(crate::hands::Raise::Spyglass) => flags |= crate::protocol::player_flags::SIGHTING,
            Some(crate::hands::Raise::Shield) => flags |= crate::protocol::player_flags::GUARDING,
            None => {}
        }
    }
    crate::protocol::PlayerState {
        player_index: idx,
        x: sp.player.pos.x,
        y: sp.player.pos.y,
        z: sp.player.pos.z,
        yaw: sp.yaw,
        pitch: sp.pitch,
        health: sp.combat.health,
        held_kind: held.kind,
        held_id: held.id,
        anim_state,
        flags,
        held_tool: held.tool,
        off_kind: off.kind,
        off_id: off.id,
        off_tool: off.tool,
        // The one place a non-zero key flows on the server side: the per-player
        // reference announced at join time, rebroadcast every tick.
        skin_key: sp.skin_key,
    }
}

impl ServerPlayer {
    pub fn new(spawn: Vec3) -> Self {
        Self {
            inventory_mode: crate::action_identity::InventoryMode::Mirror,
            action_frontier: None,
            action_queue: None,
            action_results: None,
            pack_session: None,
            quest_session: None,
            quest_next_incarnation: 0,
            gameplay_clock: Default::default(),
            pack_flight: None,
            pack_next_incarnation: 0,
            pack_unfit_feedback: Vec::new(),
            player: Player::new(spawn),
            inventory: Inventory::new(),
            combat: PlayerCombat::new(),
            hotbar_slot: 0,
            yaw: 0.0,
            pitch: 0.0,
            held_item: 0,
            held_kind: crate::protocol::item_kind::EMPTY,
            held_id: 0,
            held_tool: crate::protocol::HeldWire::NO_TOOL,
            off_held: crate::protocol::HeldWire::EMPTY,
            pending_intent: None,
            intent_queue: std::collections::VecDeque::new(),
            step_credit: 0,
            last_applied_input: 0,
            // Default: position-trusted. Caller flips to true for remote players.
            server_simulated: false,
            connected: true,
            last_input_tick: 0,
            last_sneak: false,
            last_acting: false,
            last_move_mag: 0.0,
            // Default skin until a JoinRequest announces a custom reference.
            skin_key: 0,
            // Identity set at join time (remote authenticated players only).
            verified_pubkey: None,
            display_name: String::new(),
            // Most restrictive until a verified identity's Charter/guardian
            // policy is resolved at join (§3.3, §3.5).
            comms: crate::comms::Party::at(crate::comms::CommsLevel::Blocked),
            // Phase 4 fills this in from Signet/Kenspeckle contacts.
            contacts: std::collections::HashMap::new(),
            chat_rate: crate::comms::RateLimiter::new(),
            worldgen_mismatch: false,
            spawn_pos: spawn,
            dead_ticks: 0,
            respawns: 0,
            awaiting_join: false,
            awaiting_reattach: false,
            spawn_protection: 0,
            struck_hostile_tick: None,
            hearth_return: None,
            hearth_death_kept: None,
            last_hearth_return_tick: None,
            armour_points: 0,
            armour_wear_hits: 0,
            shield_latch: false,
            sighting_latch: false,
            chat_copied: false,
            shield_ticks: 0,
            shield_owed: Vec::new(),
            shield_flag_logged: false,
            interact_cooldown: 0,
            attach_gen: 0,
            next_swing_tick: 0,
            next_shot_tick: 0,
            fishing: None,
            death_handled: false,
            drop_bucket: crate::item_actions::DropBucket::default(),
            possession: crate::joiner_inventory::PossessionTally::default(),
            lock_unsaved: std::cell::Cell::new(false),
            strict_refusals: Default::default(),
            strict_corrections: Default::default(),
            eat_cooldown: 0,
            slept_night: None,
            progression_tracked: false,
            personal: None,
            personal_read_failed: false,
            #[cfg(not(target_arch = "wasm32"))]
            personal_delivery: Default::default(),
            progression_credits: 0,
            armour: [None; 4],
            offhand: None,
            cursor: None,
            craft_grid: Default::default(),
            station: crate::window::Station::Player,
            table_gone_ticks: None,
            window_events: Default::default(),
            obligations: Default::default(),
            open_container: None,
            container_sent: Default::default(),
            last_window_op_seq: 0,
            block_views: Default::default(),
            refused_uses: Vec::new(),
            riding: None,
            ride: Default::default(),
            seat_input: Default::default(),
            local_seated: false,
            local_lure: None,
            body_epoch: 0,
            epoch_from: 0,
            death_fenced: false,
            trusted_rope: None,
            grapple_flag_logged: false,
            seat_rope_down: false,
        }
    }

    /// MP-D2c-1 — on a mount: one the server holds for this joiner, or a
    /// host's own seat (its client's).
    pub fn seated(&self) -> bool {
        self.riding.is_some() || self.local_seated
    }

    /// MP-D2c-1 — this joiner's ride is over: the seat empty, the mount free
    /// (`riding::unmount`) and the body on its feet (`riding::settle`).
    pub fn dismount(&mut self, ecs: &mut hecs::World, world: &World, registry: &BlockRegistry) {
        if let Some(mount) = self.riding.take() {
            crate::riding::unmount(ecs, mount, &mut self.ride);
            crate::riding::settle(&mut self.player, world, registry);
            // Tier 3 S8g-2 (plan §3.2) — leaving the seat is a body transition.
            self.fence_body();
        }
    }

    /// Tier 3 S8g-2 (plan §3.2, §4.2) — a life or seat transition: a new body epoch that starts
    /// one past the last input received, the rope let go, and no queued input fires afterwards.
    /// Its client hears the epoch in `own_body` and replays nothing older.
    pub(crate) fn fence_body(&mut self) {
        self.body_epoch = self.body_epoch.wrapping_add(1);
        self.epoch_from = self.last_input_tick.saturating_add(1);
        self.player.cut_rope();
        self.clear_queued_fires();
    }

    /// Tier 3 S8g-2 — a death fences the body once ([`Self::death_fenced`]), at whichever of the
    /// step's dead branch and the end-of-tick pass sees it first.
    pub(crate) fn fence_death(&mut self) {
        if self.combat.dead && !self.death_fenced {
            self.death_fenced = true;
            self.fence_body();
        }
    }

    /// Tier 3 S8g-2 — no input waiting fires the hook: every queued fire edge is dropped (a
    /// let-go edge stays; on a body with no rope it does nothing).
    pub(crate) fn clear_queued_fires(&mut self) {
        for q in self.pending_intent.iter_mut().chain(self.intent_queue.iter_mut()) {
            q.intent.grapple_fire = false;
        }
    }

    /// Tier 3 S8g-2 — does an input waiting for its step carry a fire edge? At most
    /// `MAX_QUEUED_INTENTS + 1` entries.
    fn queued_fire(&self) -> bool {
        self.pending_intent.iter().chain(self.intent_queue.iter()).any(|q| q.intent.grapple_fire)
    }

    /// Tier 3 S8g-2 — does the server's copy of this joiner's window EFFECTIVELY hold a Grappling
    /// Hook in its off-hand ([`Self::with_effective_hands`]: every waiting window event and every
    /// shield wear owed applied)? The one possession check a fire needs; the input's held fields
    /// are never read for it.
    pub(crate) fn effective_off_hook(&self) -> bool {
        self.with_effective_hands(|_, off| crate::grapple::is_hook(off.map(|s| &s.item)))
    }

    /// Tier 3 S8g-2 (plan §4.1) — before ONE commit that can change this joiner's effective
    /// off-hand: whether it holds a hook now, or `None` when there is nothing to watch (a local
    /// seat, or no rope out and no queued fire: then the commit costs no fold).
    pub(crate) fn hook_watch(&self) -> Option<bool> {
        (self.server_simulated && (self.player.rope.is_some() || self.queued_fire())).then(|| self.effective_off_hook())
    }

    /// Tier 3 S8g-2 (plan §4.1) — after that commit: if the effective off-hand's hook changed,
    /// no queued fire runs any more (its possession boundary has passed), and a hook that left
    /// lets go of the rope. Called after EACH commit, never once per batch: a remove and a
    /// re-insert are two commits, and the first lets go.
    pub(crate) fn hands_committed(&mut self, before: Option<bool>) {
        let Some(before) = before else { return };
        let after = self.effective_off_hook();
        if after != before {
            self.clear_queued_fires();
            if !after {
                self.player.cut_rope();
            }
        }
    }

    /// MP-D2b — this player's pet-owner key: the verified npub (bech32) for a
    /// signed-in joiner; `None` for a guest, who cannot tame. A local slot's
    /// key is `tameable::local_owner_key`, which a local seat's own client
    /// uses — never this.
    pub fn pet_owner_key(&self) -> Option<String> {
        crate::hosted_server::verified_npub(self.verified_pubkey)
    }

    pub(crate) fn capture_hearth_death(&mut self, world: &World, tick: u64) -> bool {
        if let Some(kept) = self.hearth_death_kept {
            return kept;
        }
        // Tier 3 S9-9 — one rule for every body: a safe footprint, or a raised Great Work's halo (S9-7 held a
        // joiner to footprints until its client could be told; `DiedOf.kept_at_hearth` now tells it).
        let place = crate::hearth_return::death_place(world, self.player.pos);
        self.hearth_return = crate::hearth_return::HearthReturn::at_death(
            world, place, self.last_hearth_return_tick, tick,
        );
        let kept = place.is_some();
        self.hearth_death_kept = Some(kept);
        kept
    }

    /// Does this player's client generate terrain differently from this
    /// server (another fingerprint for this world's generator)? Such a client needs real chunks
    /// pushed rather than regenerating them from the seed (Phase B).
    pub fn worldgen_mismatch(&self) -> bool {
        self.worldgen_mismatch
    }

    /// Can a mob target this player, or a pressure plate feel them? Not when
    /// they've left, and not while dead (MP-A3 — a dead joiner's body stays
    /// where it fell until they choose Respawn, and nothing should chase it).
    pub fn is_present_and_alive(&self) -> bool {
        self.is_in_world() && !self.combat.dead
    }

    /// Is this body in the world at all: its transport live and its join
    /// complete (see [`ServerPlayer::awaiting_join`])? Dead or alive.
    pub fn is_in_world(&self) -> bool {
        self.connected && !self.awaiting_join
    }

    /// The join handshake completed: the body enters the world at full health,
    /// hunger and breath, whatever was done to the copy while it waited, with
    /// no fall in progress and no death pending.
    pub fn enter_world(&mut self) {
        self.struck_hostile_tick = None;
        self.hearth_return = None;
        self.hearth_death_kept = None;
        self.last_hearth_return_tick = None;
        self.death_handled = false;
        self.awaiting_join = false;
        self.awaiting_reattach = false;
        self.combat.respawn();
        self.combat.just_died = false;
        self.dead_ticks = 0;
        self.armour_wear_hits = 0;
        self.shield_ticks = 0;
        self.shield_owed.clear();
        self.combat.shield_window = 0;
        self.player.reset_fall();
        crate::spawn_protection::arm(self);
    }
}

/// Most movement intents a server-simulated player may have waiting (a pending
/// one plus this many queued): room for one client frame's catch-up (the game
/// loop runs up to 10 ticks a frame after a hitch, each sending an input) with
/// some to spare. Overflow drops the oldest.
pub const MAX_QUEUED_INTENTS: usize = 12;

/// Most queued inputs one server tick simulates for a player: the catch-up
/// rate after a hitch, when banked [`ServerPlayer::step_credit`] allows it.
pub const MAX_INTENTS_PER_TICK: usize = 4;

/// Most steps a player can bank (see [`ServerPlayer::step_credit`]). Over any
/// run of `n` server ticks a body takes at most `n + MAX_STEP_CREDIT` steps,
/// each held to the per-step speed cap — so catching up never lets a client
/// out-run the cap: one flooding inputs still moves one step a tick.
pub const MAX_STEP_CREDIT: u32 = MAX_QUEUED_INTENTS as u32;

/// Columns a LAN / online host's server may generate a tick round its joiners'
/// bodies ([`GameServer::column_refill_per_tick`]). Each costs terrain
/// generation and a light pass on the host's own frame, hence the bound.
pub const HOST_COLUMN_REFILL_PER_TICK: usize = 2;

/// One client input waiting for the server's physics tick: the movement
/// intent plus what the server needs to simulate it exactly as the client's
/// prediction did (Spec 04 §5.3).
#[derive(Clone, Default)]
pub struct QueuedInput {
    /// The client's `InputPacket.tick` — acknowledged back to it once applied.
    pub seq: u64,
    /// The look direction this input was simulated with on the client. Each
    /// input carries its own: two inputs bunched into one tick must not both
    /// move along the later one's heading.
    pub yaw: f32,
    pub pitch: f32,
    pub intent: crate::player_intent::PlayerIntent,
    /// MP-D2a — the client-owned health change this input reports
    /// (`InputPacket.health_delta`), applied when the input is simulated so
    /// the `StateUpdate` acknowledging it carries it. A loss only (C2a).
    pub health_delta: f32,
}

impl QueuedInput {
    /// The server's form of a client's `InputPacket`. Its reported health
    /// change is sanitised here, per input, before any merging
    /// ([`sanitise_reported_health_change`]: losses only, C2a).
    pub fn from_packet(pkt: &crate::protocol::InputPacket) -> Self {
        Self {
            seq: pkt.tick,
            yaw: pkt.yaw,
            pitch: pkt.pitch,
            intent: crate::player_intent::PlayerIntent::from_input_packet(pkt),
            health_delta: sanitise_reported_health_change(pkt.health_delta),
        }
    }
}

/// A joiner's reported health change as the server takes it (C2a): a loss
/// as sent (only ever believed downward: the body takes it); zero for a heal
/// or a non-finite value. Every heal a joiner can make is the server's own
/// now — eating and sleeping are requests (`item_actions`), regen runs in the
/// server's metabolism, respawn is the server's — so a reported one is never
/// believed (it was capped per input before, review D2a LOW-1).
pub fn sanitise_reported_health_change(delta: f32) -> f32 {
    if !delta.is_finite() {
        return 0.0;
    }
    delta.min(0.0)
}

impl ServerPlayer {
    /// Off-hand release (slice 5) — which shield of the server's copy of this
    /// joiner's window guards, and how much durability it EFFECTIVELY has: the
    /// main hand's selected slot first, then the off-hand ([`crate::shield::guarding`]),
    /// read from the window with every wear already owed taken off, never from the
    /// raw one. The wear owed is the `WearShield` events still waiting for the
    /// joiner's client to say it wore its own, and the blocks of this very tick that
    /// are not queued yet ([`Self::shield_owed`]). A shield owed broken is gone here
    /// (as it will be on both copies), so it neither blocks nor counts a raise.
    /// `None` for a local slot (its client runs its own shield) and for a copy that
    /// holds none, though the client's flag is set.
    pub fn effective_shield(&self) -> Option<(crate::hands::Hand, u16)> {
        if !self.server_simulated {
            return None;
        }
        self.with_effective_hands(crate::shield::guarding)
    }

    /// The two hands of the server's copy of this joiner's window as they
    /// EFFECTIVELY are (the selected slot, then the off-hand): every waiting window
    /// event and every shield wear owed already applied ([`Self::effective_shield`]).
    fn with_effective_hands<R>(
        &self,
        f: impl FnOnce(Option<&crate::item::ItemStack>, Option<&crate::item::ItemStack>) -> R,
    ) -> R {
        let owed = !self.shield_owed.is_empty();
        // ANY waiting event can change what the seat holds (an item frame's `Take`
        // of its only shield, a move, a drop), not only a shield's own wear: the raw
        // shortcut is for an empty queue.
        let pending = self.window_events.waiting() > 0;
        if !owed && !pending {
            return f(self.inventory.hotbar_slot(self.hotbar_slot), self.offhand.as_ref());
        }
        let mut window = crate::window_events::effective_window(self);
        if owed {
            for o in &self.shield_owed {
                crate::shield::wear_blocking(&mut window.inv, self.hotbar_slot, &mut window.offhand, o.hand, o.durability, o.amount);
            }
        }
        f(window.inv.hotbar_slot(self.hotbar_slot), window.offhand.as_ref())
    }

    /// pt1124 review 4 item 4 — the ONE raised pose of this seat as the server takes
    /// it: a raised shield, a spyglass at the eye, or neither, never both. A joiner's
    /// two latches are claims, each checked against the server's copy of its hands
    /// (effectively, [`Self::with_effective_hands`]): a look needs a spyglass in the
    /// selected slot or the off-hand, a guard needs a shield there
    /// ([`crate::shield::guarding`]). When both claims hold, the client's own rule
    /// decides ([`crate::hands::raised_item`]: the main hand's first). Read where the
    /// pose matters (the protection, the raise count, the relayed pose), so a hand
    /// that changes after the input is taken changes the pose too. A local slot's
    /// client resolved its own pose (a look takes the place of a guard); its latches
    /// are taken as they are.
    pub fn raised_pose(&self) -> Option<crate::hands::Raise> {
        use crate::hands::Raise;
        if !self.server_simulated {
            return if self.sighting_latch { Some(Raise::Spyglass) } else { self.shield_latch.then_some(Raise::Shield) };
        }
        if !self.sighting_latch && !self.shield_latch {
            return None;
        }
        self.with_effective_hands(|main, off| {
            let (main_item, off_item) = (main.map(|s| &s.item), off.map(|s| &s.item));
            let sight = self.sighting_latch && crate::spyglass::spyglass_hand(main_item, off_item).is_some();
            let guard = self.shield_latch && crate::shield::guarding(main, off).is_some();
            match (sight, guard) {
                (true, true) => crate::hands::raised_item(main_item, off_item).map(|(_, r)| r),
                (true, false) => Some(Raise::Spyglass),
                (false, true) => Some(Raise::Shield),
                (false, false) => None,
            }
        })
    }

    /// The guard latch is not outranked by a look ([`Self::raised_pose`]). Cheap
    /// when no look is claimed (no window fold).
    fn guard_not_outranked(&self) -> bool {
        !self.sighting_latch || self.raised_pose() == Some(crate::hands::Raise::Shield)
    }

    /// This joiner's raised shield for the one block rule: its server body's
    /// position and yaw, the server's own raised count, and the shield in the
    /// server's copy with the durability it effectively has. No shield there means
    /// no protection, whatever the flag.
    pub fn shield_guard(&self) -> Option<crate::shield::Guard> {
        // The CURRENT latch too: a release already processed takes effect for every
        // damage phase that runs after it, though the tick's raise count was taken
        // earlier (a lent host drains its inputs after its early blasts).
        if !self.shield_latch || !self.guard_not_outranked() {
            return None;
        }
        let (hand, durability) = self.effective_shield()?;
        Some(crate::shield::Guard {
            victim: self.player.pos,
            look: crate::shield::look_from_yaw(self.yaw),
            raised_for: self.shield_ticks,
            hand,
            durability,
        })
    }

    /// The shield's side of landing hits on this joiner.
    pub fn shield_ctx(&self) -> crate::shield::ShieldCtx {
        crate::shield::ShieldCtx::with(self.shield_guard())
    }

    /// What a block owes: the wear is owed against the shield that blocked (its
    /// hand and effective durability), counts against it from now on
    /// ([`Self::effective_shield`]), and is queued for the joiner's client and the
    /// server's copy (`HostedServer::queue_joiner_shield_wear`).
    pub fn settle_shield(&mut self, shield: crate::shield::ShieldCtx) {
        if shield.tally.wear > 0 && let Some(guard) = shield.guard {
            // Tier 3 S8g-2 — the wear owed is folded into the effective off-hand: a commit.
            let watch = self.hook_watch();
            self.shield_owed.push(crate::shield::ShieldOwed {
                hand: guard.hand,
                durability: guard.durability,
                amount: shield.tally.wear,
            });
            self.hands_committed(watch);
        }
    }

    /// One server tick of this joiner's raise: the count continues while the
    /// flag is latched and the server's copy holds a shield (effectively: one owed
    /// broken is none), and drops to zero otherwise (release, no shield, death). A
    /// raised flag with no shield in the server's copy is logged once. Run ONCE
    /// per tick, before the first damage phase that can be blocked
    /// ([`GameServer::run_shield_phase`]), so every phase reads the same value.
    pub fn tick_shield(&mut self) {
        let holds = self.effective_shield().is_some();
        let raised = self.shield_latch && holds && self.guard_not_outranked() && self.is_present_and_alive();
        if self.shield_latch && !holds && self.server_simulated && !self.shield_flag_logged {
            self.shield_flag_logged = true;
            log::info!(
                "shield: a joiner raised a shield its server copy does not hold; it gets no protection (the inventory shadow may have drifted)"
            );
        }
        self.shield_ticks = crate::shield::next_raised_ticks(self.shield_ticks, raised);
    }

    /// Take one client input. The first waits in `pending_intent`; more
    /// arriving before the next tick queue behind it (bounded, oldest
    /// dropped). `GameServer::tick_player_physics` consumes one per tick, more
    /// only on banked credit (see [`Self::step_credit`]). A dropped input's
    /// flight toggle is carried into the next one, so
    /// the server's flight state can't silently part from the client's (it
    /// is not on the wire for the client to learn back).
    pub fn queue_input(&mut self, mut input: QueuedInput) {
        if self.pending_intent.is_none() && self.intent_queue.is_empty() {
            self.pending_intent = Some(input);
            return;
        }
        if self.intent_queue.len() >= MAX_QUEUED_INTENTS
            && let Some(dropped) = self.intent_queue.pop_front()
        {
            // A dropped input's one-shot effects ride the next one: its
            // flight toggle, and the health change its client reported
            // (MP-D2a — a lost heal would never come back).
            let next = match self.intent_queue.front_mut() {
                Some(next) => next,
                None => &mut input,
            };
            next.intent.toggle_flight ^= dropped.intent.toggle_flight;
            next.health_delta += dropped.health_delta;
            // Tier 3 S8g-2 (plan §7) — a dropped let-go rides the next input too (it has no
            // aim, and losing it would leave the body hanging); a dropped FIRE does not: its aim
            // and its body belong to that input, and fired from the next one's look it could
            // hook another wall. Its client's prediction is corrected by the echo.
            next.intent.grapple_release |= dropped.intent.grapple_release;
        }
        self.intent_queue.push_back(input);
    }

    /// Test convenience: queue a bare intent with this player's current look
    /// and no sequence number.
    #[cfg(test)]
    pub fn queue_intent(&mut self, intent: crate::player_intent::PlayerIntent) {
        let (yaw, pitch) = (self.yaw, self.pitch);
        self.queue_input(QueuedInput { seq: 0, yaw, pitch, intent, health_delta: 0.0 });
    }

    /// This player's own classification of `other`, from their own address
    /// book — directional and local (§2.1: "tier(A → B) is A's view of B").
    /// An empty book means everyone reads as `Stranger`, which is safe by
    /// construction: an `Approved` player simply talks to nobody until
    /// contacts arrive (Phase 4), never the other way round.
    pub fn tier_of(&self, other: &[u8; 32]) -> crate::comms::Tier {
        self.contacts
            .get(other)
            .copied()
            .unwrap_or(crate::comms::Tier::Stranger)
    }
}

/// Outcome of running one chat line through the world-chat pipeline
/// (`handle_chat_say`). `hosted_server.rs`'s `ChatSay` dispatch is the only
/// production caller; the pipeline is a free function over `&mut
/// [ServerPlayer]` rather than a method so `TestHost` (whose `server.players`
/// is already `pub`) can drive it directly in a test, with no real transport.
///
/// Native-only — the web build carries no chat surface at all
/// (`docs/foundations/2026-09-05-world-chat.md` §6); its only caller
/// (`hosted_server::handle_chat_say_packet`) is native-only too.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, PartialEq)]
pub enum ChatSayOutcome {
    /// No verified key: chat is unavailable to this sender (spec §3.5). An
    /// anonymous chat path would let a child escape their guardian's ceiling
    /// simply by not signing in — the Grokster line this project holds.
    NoVerifiedKey,
    /// Over the per-minute rate limit, checked before any permission
    /// evaluation. `warn` mirrors `RateLimiter::should_warn` — true only the
    /// first time in a run of refusals, so the caller warns once, not on
    /// every dropped line.
    RateLimited { warn: bool },
    /// Failed the sanitiser (empty, too long, or a control character).
    Rejected(crate::comms::ChatReject),
    /// Delivered. `text` is the sanitised line; `recipients` are the OTHER
    /// player indices that pass the tier rule (never the sender — a speaker
    /// always hears their own line, which the caller echoes separately
    /// rather than running the rule against yourself).
    Delivered { text: String, recipients: Vec<usize> },
}

/// Run one chat line from `players[sender]` through the full world-chat
/// pipeline, in the order the spec requires (§7.3-7.6): verified-key gate,
/// rate limit, sanitiser, then the tier rule against every OTHER connected,
/// verified player. Mutates `players[sender].chat_rate`; otherwise pure —
/// no I/O, so it never touches a transport.
/// Decode a signed-in persona pubkey (64 lowercase hex) into the wire form.
///
/// Split out as a pure function so the parsing has tests — the caller reads it
/// from a file on disk, which does not.
///
/// Anything that is not exactly 32 bytes of hex yields `None`, and `None` means
/// "not signed in", which means no chat. Being strict here is the point: a
/// half-parsed identity would be worse than no identity.
pub fn local_identity_pubkey(hex_key: Option<&str>) -> Option<[u8; 32]> {
    let hex_key = hex_key?;
    let bytes = hex::decode(hex_key).ok()?;
    <[u8; 32]>::try_from(bytes.as_slice()).ok()
}

/// Native-only — see `ChatSayOutcome` above.
#[cfg(not(target_arch = "wasm32"))]
pub fn handle_chat_say(
    players: &mut [ServerPlayer],
    sender: usize,
    raw_text: &str,
    now_tick: u64,
) -> ChatSayOutcome {
    let Some(sp) = players.get(sender) else {
        return ChatSayOutcome::NoVerifiedKey;
    };
    if sp.verified_pubkey.is_none() {
        return ChatSayOutcome::NoVerifiedKey;
    }
    // Rate limit before anything else costs a permission evaluation.
    if !players[sender].chat_rate.allow(now_tick) {
        let warn = players[sender].chat_rate.should_warn();
        return ChatSayOutcome::RateLimited { warn };
    }
    let text = match crate::comms::sanitize_chat_text(raw_text) {
        Ok(t) => t,
        Err(reject) => return ChatSayOutcome::Rejected(reject),
    };

    let speaker_pubkey = players[sender]
        .verified_pubkey
        .expect("checked at function entry");
    let speaker_level = players[sender].comms;
    let mut recipients = Vec::new();
    for idx in 0..players.len() {
        if idx == sender || !players[idx].connected {
            continue;
        }
        // No verified key: can't be in anyone's address book and can't
        // participate — same gate as the sender side (spec §3.5).
        let Some(listener_pubkey) = players[idx].verified_pubkey else {
            continue;
        };
        let listener_level = players[idx].comms;
        let speaker_sees_listener = players[sender].tier_of(&listener_pubkey);
        let listener_sees_speaker = players[idx].tier_of(&speaker_pubkey);
        if crate::comms::delivers(
            speaker_level,
            speaker_sees_listener,
            listener_level,
            listener_sees_speaker,
        ) {
            recipients.push(idx);
        }
    }
    ChatSayOutcome::Delivered { text, recipients }
}

// `ClientInput` (an early per-tick input struct) was removed here — zero
// references anywhere. `ServerPlayer.pending_intent: Option<PlayerIntent>`
// (player_intent.rs) is the actual, live input mechanism; this predates it
// and was never wired in.

/// Has this server generated (or loaded) the column under `pos`? The same
/// set `HostedServer::validate_block_edit` refuses edits outside. Not "has a
/// chunk": generating a column writes into its neighbours (tree crowns,
/// structures, light), leaving sparse chunks in columns with no ground.
fn column_loaded(loaded: &ahash::AHashSet<(i32, i32)>, pos: Vec3) -> bool {
    let cs = CHUNK_SIZE as i32;
    let cx = (pos.x.floor() as i32).div_euclid(cs);
    let cz = (pos.z.floor() as i32).div_euclid(cs);
    loaded.contains(&(cx, cz))
}

/// Feet height for a player placed on the terrain of block column `(x, z)`:
/// one above its topmost non-air block. The scan starts at the column's real
/// top ([`World::column_top_y`]), never a fixed height, so terrain above 80
/// can't swallow the player (terrain T1 review S2). An empty column puts the
/// player at y 1, as it always did.
fn terrain_stand_y(world: &World, x: i32, z: i32) -> f32 {
    let mut sy = world.column_top_y(x, z).max(0);
    while sy > 0 && world.get_block(x, sy, z) == block::AIR {
        sy -= 1;
    }
    sy as f32 + 1.0
}

/// The authoritative game server.
pub struct GameServer {
    pub(crate) run_id: [u8; 16],
    /// Keep slice 2a: which calendar [`Self::night_calendar`] counts in. Unlike
    /// `run_id` it survives a restart with the clock (a saved clock restores
    /// it), so a joiner record's night number stays good across one. Starts
    /// as this run's `run_id`.
    pub(crate) calendar_id: [u8; 16],
    /// Keep slice 2a: this server just took a clock (from a save or its host
    /// client), and `HostedServer.server_tick` has yet to carry on from it.
    pub(crate) wire_tick_seed: Option<u64>,
    pub(crate) failed_joiner_reads: std::collections::HashSet<[u8; 32]>,
    /// Verified remote players who left since the last complete save.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) departures: crate::joiner_save::Departures,
    pub world_name: String,
    /// The world's real generation seed (threaded from `new`). Source of truth
    /// for the seed in `JoinAccept` (so joiners generate matching terrain) and
    /// in the save path — was previously hardcoded to 42 in both places.
    pub seed: u32,
    pub world: World,
    pub registry: BlockRegistry,
    pub biome_gen: BiomeGenerator,
    pub players: Vec<ServerPlayer>,
    pub ecs: hecs::World,
    pub water: WaterSystem,
    /// Campaign B — lava flow. Ticked alongside `water` in `tick()`; without it
    /// the authoritative server never simulated lava (world-gen pools + placed
    /// buckets sat static forever on hosted/dedicated worlds).
    pub lava: LavaSystem,
    /// Fire spread (2026-07-04) — authoritative burn/spread sim (fire.rs).
    pub fire: crate::fire::FireSystem,
    /// Cache of `WorldMeta.fire_spread_enabled` (loaded with the other meta).
    pub fire_spread_enabled: bool,
    /// Cache of `WorldMeta.explosives_enabled` (loaded with the other meta) —
    /// gates a server-side keg detonation exactly as the client's
    /// `GameState::explosives_enabled` gates its own (Spec 49).
    pub explosives_enabled: bool,
    /// T1-3 (2026-10-05) — does THIS server tick the block machines (hives,
    /// crops + saplings, dispensers, pistons, furnaces, composters, keg fuses,
    /// hoppers — see `block_machines.rs`)? `true` only when no local host
    /// client simulates them: set by `HostedServer::start_inner` iff it has 0
    /// local players (the dedicated server). A LAN / online host's client
    /// already ticks every machine — on the one world it lends (D1), or, with
    /// `--no-lend`, mirroring its block-entities into the server's copy — so a
    /// second server-side tick would double every piston push (and, owning,
    /// fight the mirror). Default `false` (also for `TestHost`, whose
    /// `tick_furnaces` / `tick_pistons` stand-ins would otherwise double up).
    pub simulates_block_machines: bool,
    /// Most columns [`Self::refill_columns_round_simulated_players`] may
    /// generate in one tick. [`HOST_COLUMN_REFILL_PER_TICK`] on an owning
    /// (`--no-lend`) LAN / online host (set by `HostedServer::start_inner`);
    /// `0` — off — otherwise. The dedicated server streams instead
    /// ([`Self::column_streamer`], Phase B1), and a lending host's client
    /// streamer anchors on its joiners (D1): one column-loading story per mode.
    pub column_refill_per_tick: usize,
    /// D1 — is the host client's world lent in right now (`sim_lend::LentSim`
    /// sets it for the window and clears it on drop)? While set, `world`,
    /// `ecs`, the fluid/fire/leaf systems and `loaded_columns` ARE the host's;
    /// `tick` runs only the systems `SimSystem::lent_owner` gives the server.
    /// Its clock and weather are this server's own (the authority, D4 slice
    /// 2): the host client asks for this tick's clock phase before the window
    /// opens ([`Self::run_clock_phase`]) and `tick` does not step it again.
    /// Never set on a dedicated server.
    pub lent: bool,
    /// Tier 3 S2 (T §7.2) — the operator's `standing_deeds` policy (1 to 4, default 2): how many
    /// different deeds make a guest of a place. A server policy, not world state: never saved. A
    /// dedicated server's is `--standing-deeds`; a `--no-lend` host's is its host client's panel
    /// choice; a lent world's is written by the host client itself (see `sync_places_creative`).
    pub standing_deeds: u8,
    /// Tier 3 S11 H4 (decision 11) — the operator's `plans_from_outside`: who may bring a Plan in from outside
    /// (a file open or a folio draw). `anyone` here (a home host's default, which its game hands in each tick);
    /// a dedicated server sets `host` unless asked otherwise (`plans_from_outside::dedicated_choice`). A server
    /// policy, never world state.
    #[cfg(not(target_arch = "wasm32"))]
    pub plans_from_outside: crate::plans_from_outside::PlansFromOutside,
    /// Living world Tier 2 S5 — is this world open to joiners (a lending host, a
    /// dedicated server, a `--no-lend` host)? Only time it is open counts toward
    /// a Plot owner's 60 days (`succession`): a local-only authority
    /// (`--solo-hosted`) listens on nothing, so it does not run the succession
    /// phase. True by default; `HostedServer` clears it for a local-only one.
    pub open_to_joiners: bool,
    /// The wall clock the succession phase reads, in unix seconds, when set
    /// (tests drive it; `None` = the real clock).
    pub succession_clock: Option<u64>,
    /// Living world S5 (spec section 1.8, 5) — a dedicated server's own bloom
    /// field, ticked round its present players for the `ConsoleSnapshot`
    /// figures only. Never ticked on a lent or hosted-owning server: a host
    /// client has its own (`GameState::bloom`). Presentation and reporting:
    /// it writes nothing to the world.
    pub bloom: crate::bloom::BloomField,
    /// Living world S5 — the Tally as a dedicated server can count it: the
    /// block edits it accepted from joiners (`Tally::note_edit`).
    pub tally: crate::tally::Tally,
    pub leaf_decay: LeafDecaySystem,
    pub world_time: u32,
    /// D4 slice 2 — the day clock's step per tick (`/time speed`): `1` (the
    /// spec's 20-minute day) unless a lending host's client writes it. A
    /// dedicated server never changes it.
    pub world_time_step: u32,
    /// D4 slice 2 — the scenario `weather_lock` this server pinned last tick
    /// (`sim_clock::step_weather`): a lending host's trial lock, released
    /// the tick it goes. Always `None` on a dedicated server (no scenario).
    pub(crate) weather_lock_applied: Option<String>,
    /// D4 slice 2 — has this lending server taken its host client's clock
    /// yet? The first clock phase (or lend) after it was started — or after
    /// the host changed world (`forget_host_clock`) — adopts the host's
    /// clock, weather and step; after that the server's own state is the
    /// world's and nothing copies the client's over it.
    pub(crate) clock_adopted: bool,
    /// D4 slice 2 — the phase token: this logical tick's clock phase ran
    /// ([`Self::run_clock_phase`]) and the lent world phase has not closed it
    /// yet. A second phase while it is open is refused.
    pub(crate) clock_phase_open: bool,
    pub(crate) death_phase_open: bool,
    /// Off-hand release — this logical tick's shield phase ran
    /// ([`Self::run_shield_phase`]); the tick's end clears it. A second call in
    /// the same tick does nothing, so one raise state serves every damage phase.
    pub(crate) shield_phase_done: bool,
    pub(crate) machine_phase_open: bool,
    pub(crate) hopper_phase_open: bool,
    pub(crate) projectile_phase_open: bool,
    /// D4 slice 2 — the strike the clock phase rolled this tick, landed by
    /// the world phase ([`Self::land_strike`]), which needs the world.
    pub(crate) pending_strike: Option<u64>,
    /// D4 slice 2 — the strike landed on a lent world this tick, for the host
    /// client to present ([`Self::take_lent_strike`]).
    pub(crate) lent_strike: Option<crate::sim_clock::StrikeEvent>,
    /// D4 slice 2 — does this server's weather throw lightning when it owns
    /// its world? A server with no host client (dedicated) does; an owning
    /// (`--no-lend`) host's server does not: its host client rolls the
    /// strikes and sends the fires as host edits, so a second roll here would
    /// strike its copy twice. A lent world's strikes are always the server's.
    pub(crate) rolls_lightning: bool,
    pub(crate) reputation_day: crate::reputation_day::DayClock,
    pub(crate) lent_day_owner: Option<crate::reputation_day::OwnerId>,
    pub(crate) lent_day_offer: Option<crate::reputation_day::DayOffer>,
    pub(crate) lent_day_consumer: crate::reputation_day::DayConsumer,
    pub loaded_columns: ahash::AHashSet<(i32, i32)>,
    /// Phase B1 — the dedicated server's column streamer (`server_stream.rs`):
    /// loads / unloads columns around every connected player + the spawn each
    /// tick. `Some` only on the dedicated server (set by
    /// `HostedServer::start_inner` with 0 local players); `None` on hosts
    /// (an owning one refills round its joiners, `column_refill_per_tick`; a
    /// lending one's client streamer anchors on them) and in `TestHost`,
    /// which keeps the `initial_load` region.
    pub column_streamer: Option<crate::server_stream::ColumnStreamer>,
    /// The column of the world spawn ([`Self::world_spawn`] records it each
    /// time it computes the spawn; the dedicated server computes it at boot) —
    /// a permanent streaming anchor, so the spawn area stays loaded for the
    /// next joiner. `(0, 0)` (`INITIAL_LOAD_CENTRE`'s column) until computed.
    pub spawn_column: (i32, i32),
    pub falling_tick_counter: u32,
    /// Monotonically-incrementing tick counter used as the clock for
    /// systems that must measure absolute durations (e.g. Rubber tap
    /// cooldowns). `world_time` cycles at 24 000 so it can't be used
    /// directly for any subtract-based age check.
    pub tick_counter: u64,
    /// Server-authoritative weather window (P9 weather sync). Starts `CLEAR`
    /// on construction; a load restores it with the rest of the clock
    /// (`sim_clock::SavedClock`). Advanced
    /// every tick in `tick()` and put on the wire (as ticks-remaining, via
    /// `Weather::ticks_left`) on every `StateUpdatePacket` broadcast, so a
    /// hosted world's rain — and its fire-dousing — agree with what every
    /// client sees, instead of each side rolling its own private window.
    pub weather: crate::weather::Weather,
    /// Source of truth for how the player interacts with the world (Spec 05 §8).
    /// `is_creative` below is a single-writer cached projection of this — see
    /// `set_play_mode`. Never write `is_creative` directly; always go through
    /// `set_play_mode` so the cache can't drift.
    pub play_mode: crate::play_mode::PlayMode,
    /// Whether the current world runs in creative mode. Sourced from
    /// `WorldMeta.game_mode` on `initial_load`. Drives the flight gate in
    /// `tick_player_physics` — survival worlds ignore `toggle_flight` and
    /// force-clear any active flying state every tick.
    pub is_creative: bool,
    /// Block changes accumulated this tick from simulation (falling blocks,
    /// eventually player actions). Drained by the snapshot builder in
    /// hosted_server.rs into StateUpdatePacket.block_changes.
    pub pending_block_changes: Vec<crate::protocol::BlockChange>,
    /// Lent only: the cells a runtime stamp (Satoshi's house) wrote since the
    /// host client last drained them (`HostedServer::take_lent_stamp_cells`).
    /// The host remeshes the sections they touch and queues the ones round them.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) lent_stamp_cells: Vec<(i32, i32, i32)>,
    /// Stacks granted by THIS tick's server-side item pickup (death-drops
    /// phase 2b), keyed by player index. Per-tick data: cleared at the top of
    /// each pickup pass, drained by `hosted_server.rs` right after
    /// `server.tick()` into per-connection `InventoryGrantPacket`s. Remote
    /// inventories are client-authoritative until the dual-sim rework, so the
    /// packet is what actually lands the stack in front of the player.
    pub pending_item_grants: Vec<(usize, crate::item::ItemStack)>,
    /// MP-D2b — kills credited to joiners, by server player slot, waiting to
    /// go out as `KillEvent`s: queued by the shared death phase, or —
    /// on a lent world, whose sweep is its host client's until D4 — by that
    /// sweep through [`Self::queue_kill_event`]. Drained by `HostedServer`
    /// after each tick.
    pub pending_kill_events: Vec<(usize, crate::protocol::KillEventPacket, u32)>,
    /// C2a — the count of nights, for a joiner's once-a-night sleep: shown
    /// the raw clock every tick, after it advances (in the clock phase,
    /// `sim_clock::phase`, on every kind of world).
    pub night_calendar: crate::item_actions::NightCalendar,
    /// Review D2b B2 — babies born to animals a joiner fed, by server player
    /// slot (the offspring's wire species), waiting to go out as
    /// `PlayerEventType::Bred` to that joiner alone. Queued by a lent
    /// world's breeding step — its host client's — through
    /// [`Self::queue_bred_event`]. Drained by `HostedServer` after each tick.
    pub pending_bred_events: Vec<(usize, crate::protocol::EntityKind)>,
    /// Review D2b MEDIUM-1 — the generation the next remote attach gets
    /// (`ServerPlayer::attach_gen`; counts from 1, so a local slot's 0 never
    /// matches a joiner's).
    pub next_attach_gen: u32,
    /// Review D2b MEDIUM-1 — joiner slots released since the last tick, with
    /// the generation that held them: what they stamped on the world's mobs
    /// is forgotten at the top of the next tick
    /// ([`Self::forget_released_joiners`]), inside the lend window on a
    /// lending host (a release can happen outside it — an operator kick).
    pub released_joiners: Vec<(usize, u32)>,
    /// MP-D2c-1 — the mounts of joiners released since the last tick
    /// (`HostedServer::release_slot` takes the seat with the slot): freed —
    /// their `Ridden` taken off — at the top of the next tick, in this
    /// server's ECS (inside the lend window on a lending host; a release can
    /// happen outside it).
    pub released_mounts: Vec<hecs::Entity>,
    /// Review D2b MEDIUM-2 — is the animal life a joiner's interactions rely
    /// on simulated on this server's world: breeding (`breeding::tick_breeding`),
    /// Leads (`tether::tick_tethers`) and pets following, sitting and
    /// perching (the species dispatch)? Today only a LENDING host's: its
    /// client runs them on the one world it lends (`HostedServer::start_inner`
    /// sets this). `GameServer::tick` runs none of them yet (D4), so a
    /// dedicated or `--no-lend` server refuses feeding, taming, Leads and pet
    /// commands rather than take the item for nothing.
    pub animal_life_simulated: bool,
    /// D4 slice 3 — a lent world's host players' seats for this logical
    /// tick (mount, input from this tick's intent, ride state), handed over
    /// by the host client before the window (`GameState::tick`) and steered
    /// by this tick's entity-physics step (`sim_mobs::steer_local_seats`).
    /// Empty outside the window.
    pub(crate) lent_local_seats: Vec<crate::sim_mobs::LocalSeat>,
    /// D4 slice 3 — the outbox: what this tick's mob simulation did to a lent
    /// world's local players (`sim_mobs::SimEvent`), drained by the host
    /// client straight after the window (`GameState::tick_hosted_server`).
    /// Only a lent world queues here; a joiner's effects land on its server
    /// body at once.
    pub(crate) sim_events: crate::sim_mobs::SimEvents,
    /// Tier 3 S12a (D11) — this tick's rides through the working arch by joiners (`cart::tick_carts`'s
    /// entries whose cart a joiner rides), drained by `HostedServer::broadcast_state` in the same tick:
    /// each goes to its rider as packet 84 only while the line there names it (`LitForYou`, D3, D5); the
    /// rest are dropped. A lent world's host seat goes through `sim_events` instead. Output only.
    // The web taster hosts nobody: no server tick runs there.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) gate_rides: Vec<crate::gates::GateRide>,
    /// Server-side view radius in chunks (Spec 39 — was the `RENDER_DISTANCE`
    /// const). Defaults to the High preset; in hosted single-player the client
    /// keeps it in sync with the player's render-distance dial.
    pub render_distance: i32,
    /// W2 — world difficulty (`WorldMeta.difficulty`), read on `initial_load`.
    /// Server-side it sets the starvation floor of server-simulated players
    /// (bridged non-lethal, see `tick_player_physics`).
    pub difficulty: crate::survival::Difficulty,
    /// C1 — the world's Proof-of-Play secret (`WorldMeta.pop_secret`, Spec 06
    /// §1.3), which rolls a joiner's Satori drops (`break_drops`). Read from
    /// the meta on load; a dedicated server persists the one generated here
    /// for a world saved without one (`server_main`). A host's server is
    /// handed its host client's every tick (`GameState::tick_hosted_server`),
    /// so a lent world rolls on the one secret. Never leaves the server.
    pub pop_secret: [u8; 32],
    /// The Proof-of-Play epoch (always 0 in alpha; Spec 06 §2.6).
    pub pop_epoch: u32,
    /// C3b-fix-d (A-L5) — the cells that stopped being a crafting table
    /// within the table grace, taken in from this server's world every tick
    /// (and at each `OpenTable`): an open at one gets the grace that is left
    /// (`window_ops::serve_op`).
    pub tables_gone: crate::window_ops::TablesGone,
    /// The personal snapshot selected with this server's loaded world.
    pub(crate) selected_local_personal: Option<crate::personal_value::LocalPersonalSave>,
    /// Non-admitted first-scope retry provenance; never a gameplay record.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) gameplay_preparation: Option<crate::gameplay_preparation::ScopePreparation>,
    /// Keep slice 2b — what the authority checkpoint names of the world's
    /// stored records that this server holds no copy of, so a checkpoint reads
    /// no file (`authority_checkpoint::manifest`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) stored_records: crate::authority_checkpoint::StoredRecords,
    /// When [`Self::save`] last logged the save guard's "too big to save" refusal,
    /// so a world past the bound says so once every [`TOO_BIG_LOG_EVERY`], not at
    /// every autosave (Spec 02 §8.4, the save guard).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) too_big_logged: std::cell::Cell<Option<std::time::Instant>>,
    /// Warn once on entering the last tenth of the world.dat allowance.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) near_limit_logged: std::cell::Cell<bool>,
    /// A periodic save still being written ([`Self::save_in_background`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) background_save: std::cell::RefCell<Option<crate::background_save::Running>>,
}

/// A server's save made ready: checked, and nothing but a pending joiner stage
/// or a staged first save has changed on the disk.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct ReadySave {
    pub(crate) dir: std::path::PathBuf,
    pub(crate) encoded: Vec<u8>,
    pub(crate) first_save: bool,
    pub(crate) joiner_rows: Vec<crate::joiner_stage::Row>,
}

/// How often the dedicated server repeats the save guard's refusal in its log
/// while the world stays too big to save (each autosave still tries, and the
/// first one to fit lands).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const TOO_BIG_LOG_EVERY: std::time::Duration = std::time::Duration::from_secs(600);

impl GameServer {
    pub fn new(num_players: usize, world_name: String, seed: u32) -> Self {
        let registry = BlockRegistry::new();
        let mut world = World::new();
        // Spec 27 Phase 5 — make engine-bundled curated plans
        // available to village procgen on the server side. Idempotent
        // + cheap (parses ~20 JSON blobs once).
        world.load_bundled_plans();
        // #8 — seed from the caller (the world's real seed), not a hardcoded 42.
        // v2 until the world's meta is read (`load_meta_rules`, run by both
        // initial loads), which installs the world's own generator.
        let biome_gen = BiomeGenerator::new(seed, crate::biome::Generator::V2);

        let mut players = Vec::new();
        for i in 0..num_players {
            let offset = i as f32 * 2.0;
            players.push(ServerPlayer::new(Vec3::new(0.5 + offset, 80.0, 0.5)));
        }

        let run_id = { let mut id = [0; 16]; getrandom::fill(&mut id).expect("server run randomness unavailable"); id };
        Self {
            run_id,
            calendar_id: run_id,
            wire_tick_seed: None,
            failed_joiner_reads: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            departures: Default::default(),
            world_name,
            seed,
            world,
            registry,
            biome_gen,
            players,
            ecs: hecs::World::new(),
            water: WaterSystem::new(),
            lava: LavaSystem::new(),
            fire: crate::fire::FireSystem::new(),
            fire_spread_enabled: true,
            explosives_enabled: true,
            simulates_block_machines: false,
            column_refill_per_tick: 0,
            lent: false,
            standing_deeds: crate::places::standing::DEFAULT_STANDING_DEEDS,
            #[cfg(not(target_arch = "wasm32"))]
            plans_from_outside: crate::plans_from_outside::PlansFromOutside::HOME,
            open_to_joiners: true,
            succession_clock: None,
            bloom: crate::bloom::BloomField::new(),
            tally: crate::tally::Tally::default(),
            leaf_decay: LeafDecaySystem::new(),
            world_time: 6000,
            world_time_step: 1,
            weather_lock_applied: None,
            clock_adopted: false,
            clock_phase_open: false,
            death_phase_open: false,
            machine_phase_open: false,
            shield_phase_done: false,
            hopper_phase_open: false,
            projectile_phase_open: false,
            pending_strike: None,
            lent_strike: None,
            rolls_lightning: true,
            reputation_day: crate::reputation_day::DayClock::new(),
            lent_day_owner: None,
            lent_day_offer: None,
            lent_day_consumer: crate::reputation_day::DayConsumer::default(),
            loaded_columns: ahash::AHashSet::new(),
            column_streamer: None,
            spawn_column: (0, 0),
            falling_tick_counter: 0,
            tick_counter: 0,
            weather: crate::weather::Weather::CLEAR,
            play_mode: crate::play_mode::PlayMode::Survival,
            is_creative: false,
            pending_block_changes: Vec::new(),
            lent_stamp_cells: Vec::new(),
            pending_item_grants: Vec::new(),
            pending_kill_events: Vec::new(),
            night_calendar: crate::item_actions::NightCalendar::default(),
            pending_bred_events: Vec::new(),
            tables_gone: Default::default(),
            selected_local_personal: None,
            #[cfg(not(target_arch = "wasm32"))]
            gameplay_preparation: None,
            #[cfg(not(target_arch = "wasm32"))]
            stored_records: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            too_big_logged: std::cell::Cell::new(None),
            #[cfg(not(target_arch = "wasm32"))]
            near_limit_logged: std::cell::Cell::new(false),
            #[cfg(not(target_arch = "wasm32"))]
            background_save: std::cell::RefCell::default(),
            next_attach_gen: 0,
            released_joiners: Vec::new(),
            released_mounts: Vec::new(),
            animal_life_simulated: false,
            lent_local_seats: Vec::new(),
            sim_events: crate::sim_mobs::SimEvents::default(),
            gate_rides: Vec::new(),
            render_distance: crate::graphics_settings::DEFAULT_RENDER_DISTANCE,
            difficulty: crate::survival::Difficulty::Normal,
            // Random until the meta's is read: never a guessable default.
            pop_secret: crate::proof_of_play::gen_world_secret(),
            pop_epoch: 0,
        }
    }

    /// C3c-2 — a seed for a roll the server makes for player slot `slot` on
    /// this tick (a joiner's friction strike, its fish's bite and catch):
    /// keyed by this world's Proof-of-Play secret, over the server's tick, the
    /// slot and `salt` (one per kind of roll). The secret never leaves the
    /// server, so no client can foresee a roll. C3c-2-fix (L1) — HMAC-SHA256
    /// under a key derived from the secret ([`use_seed_key`],
    /// [`use_seed_from`]), never the secret in splitmix64 (not a PRF). The
    /// key is derived on each call: `pop_secret` is a public field its owners
    /// set directly (a loaded world's, a lending host's), and a roll is rare
    /// (one per use request), so two HMACs cost nothing and never go stale.
    pub fn use_seed(&self, slot: usize, salt: u64) -> u64 {
        use_seed_from(&use_seed_key(&self.pop_secret), salt, self.tick_counter, slot as u64)
    }

    /// C1 — the keys a joiner's break is rolled with (`break_drops`): this
    /// world's secret and seed.
    pub fn pop_keys(&self) -> crate::break_drops::PopKeys<'_> {
        crate::break_drops::PopKeys {
            secret: &self.pop_secret,
            world_seed: self.biome_gen.seed as u64,
            epoch: self.pop_epoch,
        }
    }

    /// The ONLY sanctioned way to change the world's play mode. Keeps the
    /// `is_creative` projection in lock-step so the ~130 read sites stay valid.
    pub fn set_play_mode(&mut self, mode: crate::play_mode::PlayMode) {
        self.play_mode = mode;
        self.is_creative = mode.is_creative();
        // The creative exemption follows at once, on the bodies the tick keeps
        // whole: a host's switch (`HostedServer::align_local_rules`) never
        // revives a dead joiner (`keep_creative_whole`), only its Respawn does.
        for sp in &mut self.players {
            if mode.is_creative() && sp.server_simulated && sp.is_in_world() {
                sp.combat.keep_creative_whole();
            } else {
                sp.combat.leave_creative();
            }
        }
    }

    /// Tier 3 T §6.1 — is body `i` fed: does it stand in a place of this server's world whose Food
    /// is Plentiful and alive? The one question the server's eat and metabolism ask, from
    /// `places::boons_at` (false outside every Place, in a quiet one, in Creative and at pace 0).
    /// It asks nothing of who the body is: a guest is fed like anyone (T §6.5).
    pub(crate) fn body_fed(&self, i: usize) -> bool {
        self.players.get(i).is_some_and(|sp| {
            let p = sp.player.pos;
            crate::places::boons::boons_at(&self.world.places, self.world.pace, p.x.floor() as i32, p.z.floor() as i32).fed
        })
    }

    /// Tier 3 T §11.1 — an owning server's world sees this server's play mode in `places.creative`.
    /// Called at the start of `GameServer::tick`, and by `HostedServer::tick` before it takes in a
    /// joiner's packets, so a Hearth edit on the tick a mode switch lands is judged in the new mode.
    /// A lent world's flag is its host client's (it sets it at the start of its own tick) and is
    /// left alone.
    ///
    /// Tier 3 S2 (T §7.2): the same hand-over for the operator's `standing_deeds` policy, which is
    /// no part of the world: an owning server writes its own into the table it runs the Places
    /// system on, and a lent world's is its host client's.
    pub(crate) fn sync_places_creative(&mut self) {
        if !self.lent {
            self.world.places.creative = self.is_creative;
            self.world.places.standing_deeds = self.standing_deeds;
        }
    }

    /// Get the number of connected players.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// This world's rule + generation flags as a joiner needs them, read from
    /// the live state `initial_load` loaded from the meta (v65 `JoinAccept`,
    /// gap-audit T2-9).
    pub fn world_rules(&self) -> crate::protocol::WorldRules {
        crate::protocol::WorldRules {
            world_type: self.world.world_type.clone(),
            ground: self.world.ground.clone(),
            water_depth: self.world.water_depth,
            is_workshop: self.world.is_workshop,
            time_lock: self.world.time_lock.clone(),
            mobs_enabled: self.world.mobs_enabled,
            explosives_enabled: self.explosives_enabled,
            fire_spread_enabled: self.fire_spread_enabled,
            keep_inventory: self.world.keep_inventory,
            pace: self.world.pace,
        }
    }

    /// The world's spawn point: where a joiner to a server with no host client
    /// (a dedicated server) is placed, and so where they respawn
    /// (`ServerPlayer::spawn_pos`). The one place that decides it.
    ///
    /// Computed on this server's world by the rule a fresh single-player world
    /// places its player by (`chunk_stream::world_spawn_point`: the fixed floor
    /// on flat/Workshop worlds; on a v2 world the nearest clear ground to the
    /// origin; on a v3 world the nearest clear ground to the dry column
    /// `spawn_search` finds — never a buried, wet or in-air cell), after
    /// generating the 3x3 columns it searches if they are not loaded yet
    /// (hence `&mut self`). Records the
    /// spawn's column as the dedicated streamer's spawn anchor
    /// ([`Self::spawn_column`]), so the anchor follows the spawn.
    pub fn world_spawn(&mut self) -> Vec3 {
        for (cx, cz) in crate::chunk_stream::spawn_pregen_columns(&self.world, &self.biome_gen) {
            self.ensure_column_loaded(cx, cz);
        }
        let spawn = crate::chunk_stream::world_spawn_point(&self.world, &self.biome_gen);
        let spawn = crate::spawn_safety::fix_up(&self.world, &self.registry, spawn);
        self.spawn_column = crate::chunk_stream::column_of(spawn);
        spawn
    }

    /// Run initial world load around the first player's position.
    ///
    /// A world that is on disk but fails to load is `Err` — never replaced by a
    /// freshly generated world, which the tick-0 / periodic saves would then
    /// write over it (Spec 02 §8.4, `world_open`). The `Err` names the file and
    /// why; nothing in the folder was changed. A folder with nothing saved in it
    /// generates a fresh world as before.
    pub fn initial_load(&mut self) -> Result<(), String> {
        self.initial_load_generating(true)
    }

    /// The load of a Keep restore: its bound records and nothing else, generating
    /// nothing and writing nothing (`world_open::open_bound_world`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn initial_load_restoring(&mut self) -> Result<(), String> {
        self.initial_load_opening(false, true)
    }

    /// [`Self::initial_load`], with `generate_missing` false to leave a saved
    /// world's missing centre columns ungenerated (a restore: its layout says
    /// what the world holds, and generating adds to tables it binds).
    pub(crate) fn initial_load_generating(&mut self, generate_missing: bool) -> Result<(), String> {
        self.initial_load_opening(generate_missing, false)
    }

    fn initial_load_opening(&mut self, generate_missing: bool, restoring: bool) -> Result<(), String> {
        // Dedicated server runs with 0 local players — fall back to the world
        // spawn so initial_load doesn't index an empty player list (gap G4).
        let spawn = self
            .players
            .first()
            .map(|p| p.player.pos)
            .unwrap_or(INITIAL_LOAD_CENTRE);
        let cs = CHUNK_SIZE as i32;
        let pcx = (spawn.x.floor() as i32).div_euclid(cs);
        let pcz = (spawn.z.floor() as i32).div_euclid(cs);
        // Live server render distance (Spec 39 — was the `RENDER_DISTANCE` const).
        let rd = self.render_distance;

        // The selected rules and the personal-record check below must see
        // the same generation as the open. A bound restore remains read-only.
        #[cfg(not(target_arch = "wasm32"))]
        if !restoring {
            crate::save_transaction::recover(&crate::save::world_dir(&self.world_name))?;
        }
        self.load_meta_rules();

        // Ordinary servers retain the primary-only policy. An imported local
        // persona must select its matching recovery snapshot before the durable
        // remote role cut supersedes that autosave.
        let wname = self.world_name.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let personal_proof = crate::handover::live::personal_adapter::proof(&crate::save::world_dir(&wname))?;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(proof) = &personal_proof { proof.confirm_authority_durable(&crate::save::world_dir(&wname))?; }
        let autosave_policy = crate::world_open::AutosavePolicy::Ignore;
        // A refusal names its cause the way `open_world` would, from the same
        // read-only checks in its order (never by probing with `open_world`,
        // which repairs and quarantines on success).
        #[cfg(not(target_arch = "wasm32"))]
        let local_present = || crate::gameplay_attachment::selected_world_local_present(&crate::save::world_dir(&wname))
            .map_err(|why| {
                let why = crate::save::world_open_refusal(&wname)
                    .or_else(|| crate::save::peek_world_meta(&wname).err())
                    .unwrap_or(why);
                crate::world_open::server_refusal_message(&wname, &why)
            });
        #[cfg(not(target_arch = "wasm32"))]
        let autosave_policy = if !restoring && (personal_proof.is_some() || local_present()?) {
            crate::world_open::AutosavePolicy::Prefer
        } else { autosave_policy };
        #[cfg(not(target_arch = "wasm32"))]
        let opening = if restoring {
            crate::world_open::open_bound_world(&wname, &mut self.world)
        } else {
            crate::world_open::open_world(&wname, &mut self.world, autosave_policy)
        };
        #[cfg(target_arch = "wasm32")]
        let opening = { let _ = restoring; crate::world_open::open_world(&wname, &mut self.world, autosave_policy) };
        let opened = opening.map_err(|why| crate::world_open::server_refusal_message(&wname, &why))?;
        if let crate::world_open::OpenedWorld::Loaded { save: save_data, chunks: chunk_count, .. } = opened {
            log::info!("Loaded saved world '{wname}'.");
            self.selected_local_personal = save_data.local_personal.clone();
            // Before anything below stamps a time on what it loads (fires).
            self.restore_saved_clock(save_data.clock());
            #[cfg(not(target_arch = "wasm32"))]
            if personal_proof.is_none() && (self.selected_local_personal.as_ref().is_some_and(|snapshot|
                crate::joiner_save::JoinerSave::decode(&snapshot.0).map_or(true, |saved| saved.personal.as_ref().is_none_or(|bound|
                    !matches!(bound.binding, crate::progression::GameplayBinding::WorldLocal { scope, .. } if Some(scope) == self.world.quest_scope))))
                || crate::handover::live::personal_adapter::has_bound_records(&crate::save::world_dir(&wname))?) {
                return Err("This world's personal authority is missing. Nothing was reset.".into());
            }
            self.restore_saved_players(&save_data);
            let p0_pos = self
                .players
                .first()
                .map(|p| p.player.pos)
                .unwrap_or(Vec3::new(0.5, 80.0, 0.5));

            // Mark loaded columns
            for (cx, _cy, cz) in self.world.chunk_positions() {
                self.loaded_columns.insert((cx, cz));
            }

            // Rail freight Phase 1 (Task 1.6) — re-spawn persisted carts
            // into THIS server's ECS (the one `cart::tick_carts` advances
            // each tick) so a saved in-flight cart resumes rolling on
            // reload. Carts are ECS entities, not block-entities, so they
            // bypass `apply_world_save_state`; the ECS handle is in scope
            // here. Old saves have an empty `carts` Vec via
            // `#[serde(default)]` → a no-op for pre-rail worlds.
            for s in &save_data.carts {
                crate::cart::spawn_cart_from(&mut self.ecs, s.data.clone());
            }
            // Restore once for ordinary and imported worlds, before a role
            // cut can persist the selected world without its saved creatures.
            crate::steed_save::restore_pets(&mut self.ecs, &save_data.saved_mobs, false)?;
            if let Some(saved) = &save_data.quest_world { crate::quest_npcs::restore(&mut self.ecs, saved)?; }
            // Ordinary villagers are not saved but the village marks are: drop the
            // marks of villages nobody restored into, so the village sweep
            // repopulates them (Spec 05 §3.13).
            crate::village_gen::forget_unattended_villages(&mut self.world, &self.ecs);

            // Tick determinism (Spec 01 §4.1.4): the saved columns in
            // position order, not hash order — light crosses column seams,
            // and the scatter below allocates entity ids in this order.
            let mut saved_columns: Vec<(i32, i32)> = self.loaded_columns.iter().copied().collect();
            saved_columns.sort_unstable();

            // Spec 30 — light data isn't persisted; recompute
            // from block state for every loaded column.
            for &(cx, cz) in &saved_columns {
                crate::lighting::run_initial_pass_for_column(
                    &mut self.world, cx, cz, &self.registry,
                );
            }

            // Register water + lava sources
            for &(cx, cz) in &saved_columns {
                self.water.register_column_sources(cx, cz, &self.world);
                self.lava.register_column_sources(cx, cz, &self.world);
                self.fire.register_column_fires(cx, cz, &self.world, self.tick_counter);
            }

            // Generate missing columns (around p0_pos, computed above —
            // the world spawn when there are no local players).
            let pcx = (p0_pos.x.floor() as i32).div_euclid(cs);
            let pcz = (p0_pos.z.floor() as i32).div_euclid(cs);
            for dx in -rd..=rd {
                for dz in -rd..=rd {
                    let cx = pcx + dx;
                    let cz = pcz + dz;
                    if generate_missing && !self.loaded_columns.contains(&(cx, cz)) {
                        self.world.generate_column(cx, cz, &self.biome_gen);
                        crate::lighting::run_initial_pass_for_column(&mut self.world, cx, cz, &self.registry);
                        self.loaded_columns.insert((cx, cz));
                        self.water.register_column_sources(cx, cz, &self.world);
                        self.lava.register_column_sources(cx, cz, &self.world);
                        self.fire.register_column_fires(cx, cz, &self.world, self.tick_counter);
                    }
                }
            }

            // Scatter mobs — every loaded column, now including the ones
            // generated just above, in position order.
            let mut scatter_columns: Vec<(i32, i32)> = self.loaded_columns.iter().copied().collect();
            scatter_columns.sort_unstable();
            for &(cx, cz) in &scatter_columns {
                entity::scatter_mobs_in_column(&mut self.ecs, cx, cz, &self.world, &self.biome_gen);
            }

            log::info!("Loaded {chunk_count} saved chunks. {} entities.", self.ecs.len());
            #[cfg(not(target_arch = "wasm32"))]
            if self.players.is_empty() && let Some(proof) = personal_proof {
                // Complete the cut before simulation or any periodic/exit save
                // can clear the selected local field ahead of remote admission.
                self.claim_remote_personal(proof.local_owner(), &proof)?;
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.stored_records.scan_joiners(&crate::save::world_dir(&self.world_name));
                // After `open_world`, whose recovery may have rewritten it.
                self.stored_records.note_meta(&self.world_name);
                self.stored_records.note_world_dat(&self.world_name);
                self.stored_records.note_handover(&self.world_name);
            }
            return Ok(());
        }

        // Fresh world generation — nothing is saved in this folder yet.
        log::info!("Generating new world (render distance = {rd})...");
        for dx in -rd..=rd {
            for dz in -rd..=rd {
                let cx = pcx + dx;
                let cz = pcz + dz;
                self.world.generate_column(cx, cz, &self.biome_gen);
                                crate::lighting::run_initial_pass_for_column(&mut self.world, cx, cz, &self.registry);
                self.loaded_columns.insert((cx, cz));
            }
        }

        for dx in -rd..=rd {
            for dz in -rd..=rd {
                self.water.register_column_sources(pcx + dx, pcz + dz, &self.world);
                self.lava.register_column_sources(pcx + dx, pcz + dz, &self.world);
                self.fire.register_column_fires(pcx + dx, pcz + dz, &self.world, self.tick_counter);
            }
        }

        for dx in -rd..=rd {
            for dz in -rd..=rd {
                entity::scatter_mobs_in_column(&mut self.ecs, pcx + dx, pcz + dz, &self.world, &self.biome_gen);
            }
        }
        log::info!("Spawned {} entities.", self.ecs.len());

        // Place players on terrain
        for p in &mut self.players {
            let px = p.player.pos.x.floor() as i32;
            let pz = p.player.pos.z.floor() as i32;
            p.player.pos.y = terrain_stand_y(&self.world, px, pz);
            p.player.velocity = Vec3::ZERO;
            p.player.reset_fall();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.stored_records.scan_joiners(&crate::save::world_dir(&self.world_name));
            self.stored_records.note_meta(&self.world_name);
            self.stored_records.note_world_dat(&self.world_name);
            self.stored_records.note_handover(&self.world_name);
        }
        Ok(())
    }

    /// D1 — the load for a server the host client will LEND its world to
    /// (`sim_lend`): the world's meta rules and its saved players, nothing
    /// else. No chunk, entity or fluid is read, generated or scattered — the
    /// host client loads the one world, and refuses it if it can't be opened
    /// (Spec 02 §8.4), so a damaged `world.dat` here only costs the players'
    /// saved state (logged), never a fresh world.
    pub fn initial_load_lent(&mut self) {
        self.load_meta_rules();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dat = crate::save::world_dir(&self.world_name).join("world.dat");
            match std::fs::read(&dat) {
                Ok(bytes) => match crate::save::read_world_save_reporting(&bytes) {
                    Ok((save, _)) => self.restore_saved_players(&save),
                    Err(e) => log::warn!(
                        "world '{}': saved players not restored ({e}); the host's own load decides the world",
                        self.world_name
                    ),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => log::warn!(
                    "world '{}': world.dat unreadable ({e}); saved players not restored",
                    self.world_name
                ),
            }
        }
    }

    /// Pull mode + flat-world config from world meta so the server's sim
    /// matches the saved world: physics-flight gate (mode), terrain type
    /// (world_type/ground/water_depth), day/night lock, and mob gating.
    /// Falls back to defaults for a brand-new world with no meta yet.
    fn load_meta_rules(&mut self) {
        let meta = crate::save::load_world_meta(&self.world_name);
        #[cfg(not(target_arch = "wasm32"))]
        self.stored_records.note_meta(&self.world_name);
        self.set_play_mode(crate::play_mode::PlayMode::from_meta_str(&meta.game_mode));
        self.difficulty = crate::survival::Difficulty::from_meta_str(&meta.difficulty);
        self.world.apply_meta_rules(&meta);
        // The world's own terrain generator (v2 for a world with no meta yet
        // or one saved before the field; a dedicated server's fresh world is
        // bootstrapped with the newest). The seed stays the caller's.
        self.biome_gen = BiomeGenerator::new(self.biome_gen.seed, self.world.generator);
        self.fire_spread_enabled = meta.fire_spread_enabled;
        self.explosives_enabled = meta.explosives_enabled;
        // C1 — the world's own secret rolls its joiners' Satori drops. A meta
        // without one (saved before per-world secrets) keeps this run's random
        // one. This read is before the world opens: a dedicated server settles
        // the secret against the disk once it has (`server_main::settle_pop_secret`
        // writes this one back, or adopts the one a torn-meta repair wrote).
        if let Some(secret) = meta.pop_secret {
            self.pop_secret = secret;
        }
    }

    /// Restore every slot from a save: new saves carry a `players` Vec; old
    /// ones an empty Vec, so fall back to the legacy single-player fields.
    /// Slots beyond the save stand beside player 0.
    fn restore_saved_players(&mut self, save_data: &crate::save::WorldSave) {
        let player_saves: Vec<crate::save::PlayerSaveData> = if save_data.players.is_empty() {
            vec![crate::save::PlayerSaveData {
                x: save_data.player_x,
                y: save_data.player_y,
                z: save_data.player_z,
                yaw: 0.0,
                pitch: 0.0,
                health: save_data.player_health,
                hotbar_slot: save_data.hotbar_slot,
                inventory: save_data.inventory.clone(),
                spawn_pos: None, // legacy single-player save
                hunger: 20,
                reputation: vec![],
                tamed_pets: vec![],
                armour_slots: [None, None, None, None],
                kill_counter: vec![],
                bounties_claimed: vec![],
            }]
        } else {
            save_data.players.clone()
        };

        for (i, p_save) in player_saves.iter().enumerate() {
            if let Some(slot) = self.players.get_mut(i) {
                slot.player.pos = Vec3::new(p_save.x, p_save.y, p_save.z);
                slot.player.velocity = Vec3::ZERO;
                slot.player.reset_fall();
                // Note: ServerPlayer has no camera — yaw/pitch are only
                // restored in PlayerSlot (game_loop.rs) for the local client.
                slot.combat.health = p_save.health;
                slot.combat.hunger = p_save.hunger;
                slot.hotbar_slot = p_save.hotbar_slot;
                crate::save::restore_inventory(&mut slot.inventory, &p_save.inventory);
            }
        }

        let p0_pos = self
            .players
            .first()
            .map(|p| p.player.pos)
            .unwrap_or(Vec3::new(0.5, 80.0, 0.5));
        for i in player_saves.len()..self.players.len() {
            self.players[i].player.pos = p0_pos + Vec3::new(i as f32 * 2.0, 0.0, 0.0);
            self.players[i].player.velocity = Vec3::ZERO;
            self.players[i].player.reset_fall();
        }
    }

    /// D1 — does this tick run `system` here? Always on a server that owns its
    /// world; on a lent one only the systems `SimSystem::lent_owner` gives the
    /// server. A run is tallied on the world it runs on (`sim_lend::SimTally`).
    fn runs(&mut self, system: crate::sim_lend::SimSystem) -> bool {
        let run = system.runs_on(crate::sim_lend::SimSide::Server, self.lent);
        if run {
            self.world.sim_tally.bump(system);
        }
        run
    }

    /// D4 slice 2 — the clock phase of a world this server owns (dedicated,
    /// `--no-lend`): run inline at the head of [`Self::tick`]. Returns the
    /// day-clock step it applied.
    fn clock_phase_owned(&mut self) -> u32 {
        use crate::sim_lend::SimSystem;
        let clock = self.runs(SimSystem::Clock);
        let weather = self.runs(SimSystem::Weather);
        debug_assert!(clock && weather, "an owned world's clock and weather are its server's");
        let has_weather = crate::weather::world_has_weather(self.world.is_workshop);
        self.clock_phase_core(has_weather, None)
    }

    /// The one phase, on this server's own clock state (`sim_clock::phase`),
    /// with the strike queued for the world phase when this server throws
    /// lightning.
    fn clock_phase_core(&mut self, has_weather: bool, lock: Option<&str>) -> u32 {
        let outcome = crate::sim_clock::phase(
            crate::sim_clock::ClockView {
                world_time: &mut self.world_time,
                world_time_step: self.world_time_step,
                tick_counter: &mut self.tick_counter,
                weather: &mut self.weather,
                weather_lock_applied: &mut self.weather_lock_applied,
                night_calendar: &mut self.night_calendar,
            },
            crate::sim_clock::WeatherRules { has_weather, roll: true, lock, seed: self.biome_gen.seed },
        );
        self.pending_strike = outcome.strike.filter(|_| self.rolls_lightning || self.clock_phase_open);
        outcome.stepped
    }

    /// D4 slice 2 — take the host client's clock if this lending server has
    /// not got one yet (its first phase or lend, or the first after the host
    /// changed world). Never overwrites a clock it already owns.
    pub(crate) fn adopt_host_clock(&mut self, seed: &crate::sim_clock::ClockSeed) {
        if self.clock_adopted {
            return;
        }
        self.clock_adopted = true;
        self.world_time = seed.world_time;
        self.world_time_step = seed.world_time_step;
        self.tick_counter = seed.tick_counter;
        // The machine beat keeps the clock's phase (`beat_counter_for`, as every clock restore): a lend begun off the
        // beat would otherwise never land a works beat (every 20) on a falling-blocks and machine beat (S9-3 fix round).
        self.falling_tick_counter = crate::sim_clock::beat_counter_for(seed.tick_counter);
        self.weather = seed.weather;
        self.weather_lock_applied = seed.weather_lock_applied.clone();
        self.night_calendar = seed.night_calendar;
        self.calendar_id = seed.calendar_id;
        self.wire_tick_seed = Some(seed.tick_counter);
        self.clock_phase_open = false;
        self.pending_strike = None;
    }

    /// Keep slice 2a: this server's clock as its world's save carries it. A
    /// lent world's save is written by its host client
    /// (`GameState::clock_to_save`), whose day clock is the running one.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn saved_clock(&self) -> crate::sim_clock::SavedClock {
        let (nights, was_night) = self.night_calendar.saved();
        let (day_remainder, day_last_tick) = self.reputation_day.saved();
        crate::sim_clock::SavedClock {
            tick_counter: self.tick_counter,
            world_time: self.world_time,
            rain_until: self.weather.rain_until,
            storm_until: self.weather.storm_until,
            clear_until: self.weather.clear_until,
            weather_lock_applied: self.weather_lock_applied.clone(),
            nights,
            was_night,
            calendar_id: self.calendar_id,
            day_remainder,
            day_last_tick,
        }
    }

    /// Keep slice 2a: carry on from a save's clock. `None` (a save from before
    /// the field, or a clock that fails `is_valid`) leaves the new server's
    /// clock exactly as a load always has.
    pub(crate) fn restore_saved_clock(&mut self, saved: Option<&crate::sim_clock::SavedClock>) {
        let Some(saved) = saved else { return };
        self.tick_counter = saved.tick_counter;
        // The machine beat keeps the clock's phase (`beat_counter_for`).
        self.falling_tick_counter = crate::sim_clock::beat_counter_for(saved.tick_counter);
        self.world_time = saved.world_time;
        self.weather = crate::weather::Weather {
            rain_until: saved.rain_until,
            storm_until: saved.storm_until,
            clear_until: saved.clear_until,
        };
        self.weather_lock_applied.clone_from(&saved.weather_lock_applied);
        self.night_calendar = crate::item_actions::NightCalendar::from_saved(saved.nights, saved.was_night);
        self.calendar_id = saved.calendar_id;
        self.reputation_day.resume(saved.day_remainder, saved.day_last_tick);
        self.wire_tick_seed = Some(saved.tick_counter);
    }

    /// `/weather` — set this server's weather window. The ONE write path for the
    /// authority's weather outside its own phase (`GameState::write_weather`,
    /// as `write_clock` is for the day clock): the next clock phase steps from
    /// it (`sim_clock::step_weather`), and a host that is lent reads it back.
    /// A server that has not taken its host client's clock yet adopts the
    /// client's copy at its first phase, which the caller wrote the same.
    pub(crate) fn write_weather(&mut self, weather: crate::weather::Weather) {
        self.weather = weather;
    }

    /// D4 slice 2 — the host client changed world under this lending server
    /// (a staged LAN / online server outlives the load's reset): the next
    /// phase adopts the new world's clock (morning, tick 0, clear sky), not
    /// the last world's.
    pub(crate) fn forget_host_clock(&mut self) {
        self.clock_adopted = false;
        self.clock_phase_open = false;
        self.death_phase_open = false;
        self.shield_phase_done = false;
        self.machine_phase_open = false;
        self.hopper_phase_open = false;
        self.projectile_phase_open = false;
        self.pending_strike = None;
        self.lent_strike = None;
    }

    /// D4 slice 2 — a lent world's clock phase, asked for by its host client
    /// at the point of its fixed tick where it used to step its own counter
    /// (`GameState::tick`), outside the lend window: the counter, day clock,
    /// night calendar and weather window advance here, once, and the client
    /// reads them back ([`ClockReadback`](crate::sim_clock::ClockReadback)).
    /// `seed`: the client's clock, adopted only if this server has none yet.
    /// `has_weather` and `lock` are the host world's (the server's own
    /// between-window world is empty). The run is tallied on the host's
    /// world (`tally`), which is where the lent tick's tripwire reads it.
    ///
    /// Phase-token guarded: a second phase before the lent world phase
    /// closes the token is refused (`None`), nothing stepped or tallied.
    pub(crate) fn run_clock_phase(
        &mut self,
        seed: &crate::sim_clock::ClockSeed,
        has_weather: bool,
        lock: Option<&str>,
        tally: &mut crate::sim_lend::SimTally,
    ) -> Option<crate::sim_clock::ClockReadback> {
        debug_assert!(!self.lent, "the clock phase runs before the lend window opens");
        if self.clock_phase_open {
            log::error!("D4: a second clock phase in one logical tick was refused");
            return None;
        }
        self.adopt_host_clock(seed);
        tally.bump(crate::sim_lend::SimSystem::Clock);
        tally.bump(crate::sim_lend::SimSystem::Weather);
        self.clock_phase_open = true;
        let stepped = self.clock_phase_core(has_weather, lock);
        // The raise state is settled before anything this logical tick can block:
        // a lent world's early machine blasts run before `tick`.
        self.run_shield_phase();
        Some(crate::sim_clock::ClockReadback {
            world_time: self.world_time,
            world_time_step: self.world_time_step,
            tick_counter: self.tick_counter,
            weather: self.weather,
            weather_lock_applied: self.weather_lock_applied.clone(),
            night_calendar: self.night_calendar,
            stepped,
        })
    }

    /// D4 slice 2 — land this tick's strike (rolled by the clock phase): its
    /// ground round the strike anchor (`sim_clock::strike_anchor`: the
    /// lowest-index body in the world — a hosting server's slot 0 is its
    /// host; nobody in the world, no bolt), and the fire it starts, relit and
    /// queued for every joiner. Only in a loaded column (a server must not
    /// conjure chunks, `World::set_block`). On a lent world the host client
    /// presents it ([`Self::take_lent_strike`]).
    fn land_strike(&mut self) {
        let Some(hash) = self.pending_strike.take() else { return };
        let Some(anchor) = crate::sim_clock::strike_anchor(
            self.players.iter().map(|sp| (sp.is_in_world(), sp.player.eye_pos())),
        ) else {
            return;
        };
        let (cell, ground) = crate::sim_clock::strike_ground(&self.world, anchor, hash);
        let column = crate::chunk_stream::column_of(glam::Vec3::new(cell.0 as f32, 0.0, cell.2 as f32));
        let ignited = self.loaded_columns.contains(&column)
            && crate::sim_clock::ignite_strike(&mut self.world, &mut self.fire, &self.registry, cell, self.tick_counter);
        if ignited {
            self.pending_block_changes
                .push(crate::game_loop::broadcast_change(&self.world, cell.0, cell.1, cell.2, crate::block::FIRE));
        }
        if self.lent {
            self.lent_strike = Some(crate::sim_clock::StrikeEvent { hash, ground, cell, ignited });
        }
    }

    /// D4 slice 2 — the strike this lent world's server landed this tick, for
    /// its host client's flash, bolt and thunder. Taken once.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn take_lent_strike(&mut self) -> Option<crate::sim_clock::StrikeEvent> {
        self.lent_strike.take()
    }

    /// Run one server simulation tick (20 TPS).
    ///
    /// Covers: world time, mob spawn/sun-burn (400-tick cycle), falling
    /// blocks, water/lava/fire, leaf decay (applied + broadcast), mob AI,
    /// entity physics, power, carts, combat timers, entity health, dead entity
    /// cleanup — and, when [`Self::simulates_block_machines`] is set (dedicated
    /// server only), the block machines in `block_machines.rs`.
    ///
    /// A host's own local slots are position-trusted by design (the host is
    /// the authority's own machine); every joiner is simulated here from its
    /// inputs (Spec 04 §5.3).
    ///
    /// A lent world's clock, machines, hoppers, death and projectiles have
    /// explicit early authority phases at the host's established boundaries.
    /// This later window runs the other shared owners once; it never repeats
    /// those early phases. Standalone/web call the same rules locally.
    pub fn tick(&mut self) {
        use crate::sim_lend::SimSystem;
        // One column-loading story per mode (`hosted_server::assign_column_loading`):
        // a lent world's columns are its host client's streamer's alone.
        debug_assert!(
            !self.lent || (self.column_refill_per_tick == 0 && self.column_streamer.is_none()),
            "a lent world must not be streamed or refilled by its server"
        );
        // Tier 3 T §11.1 — the Places system sees this tick's play mode from its first
        // moment, not only on a Places step. A lent world's is its host client's, which
        // sets it at the start of its own tick (its play mode is the world's; this
        // server's copy is only as fresh as the last `align_local_rules`).
        self.sync_places_creative();
        // First, so nothing below streams round a body past the limit.
        self.hold_bodies_in_range();
        // Review D2b MEDIUM-1 — before anything else this tick: a joiner who
        // left leaves no slot-keyed credit or grudge for its slot's next
        // occupant (on a lending host this is the host's real ECS).
        self.forget_released_joiners();
        // Living world S5 — a dedicated server measures bloom for its console.
        self.tick_bloom();
        // MP-D2c-1 — and a departed rider's mount is free again.
        for mount in std::mem::take(&mut self.released_mounts) {
            let _ = self.ecs.remove_one::<crate::entity::Ridden>(mount);
        }
        // Per-world active-tick clock (Goal 1) — mirrors GameState::tick so
        // hosted / headless (TestHost) worlds accrue the same world-clock stat
        // (total_ticks). Source of truth on disk is WorldMeta.
        if self.runs(SimSystem::ActiveTicks) {
            self.world.tick_world_clock();
        }
        // Spec 29 — drain legacy meat ejected from v1 furnaces during
        // load (mirror of GameState::tick). Empty after the first
        // post-load tick.
        if !self.world.pending_legacy_meat_drops.is_empty() {
            let drops = std::mem::take(&mut self.world.pending_legacy_meat_drops);
            for (pos, stack) in drops {
                let drop_pos = Vec3::new(
                    pos.0 as f32 + 0.5,
                    pos.1 as f32 + 1.0,
                    pos.2 as f32 + 0.5,
                );
                let seed = pos.0.unsigned_abs() ^ pos.1.unsigned_abs() ^ pos.2.unsigned_abs();
                crate::entity::spawn_item(&mut self.ecs, drop_pos, stack, seed);
            }
        }
        // D4 slice 2 — the clock phase: tick counter, day clock (24000 ticks
        // per day = 20 min @ 20 TPS at the default step of 1), night calendar
        // and weather window, one shared implementation (`sim_clock`). A
        // lent world's phase already ran this logical tick, asked for by its
        // host client at the point of its tick where it used to step its own
        // clock (`run_clock_phase`); the world phase closes the token and
        // never steps the clock a second time. An owned world (dedicated,
        // `--no-lend`) runs its phase here.
        let stepped = if self.lent {
            self.clock_phase_open = false;
            None
        } else {
            Some(self.clock_phase_owned())
        };
        // Off-hand release — every joiner's raise state for this tick, once,
        // before the first phase that can land a blockable hit (machine blasts,
        // species hits, hostile melee). A lent world's early phases got here first
        // (`run_clock_phase`).
        self.run_shield_phase();
        let reputation_days = if let Some(owner) = self.lent_day_owner {
            self.lent_day_consumer.consume(owner, self.tick_counter, self.run_id, self.lent_day_offer.take())
        } else if let Some(step) = stepped {
            self.reputation_day.advance(self.tick_counter, step).map_or(0, |pulse| pulse.days)
        } else { 0 };
        #[cfg(not(target_arch = "wasm32"))]
        { self.advance_personal_timers(); self.decay_personal(reputation_days); }
        #[cfg(target_arch = "wasm32")]
        let _ = reputation_days;

        // Phase B1 — the dedicated server streams columns around every
        // connected player before anything below reads the world, so a column
        // a player just entered is loaded and lit before spawning, physics or
        // an edit touches it. No-op unless this server streams.
        #[cfg(test)]
        crate::tick_laps::lap("clock and timers");
        self.stream_columns();
        #[cfg(test)]
        crate::tick_laps::lap("column stream");

        // D4 slice 2 — the strike this tick's phase rolled lands now, on the
        // world (a lent world's is in the window by now).
        self.land_strike();

        // Mob spawn + sun-burn cycle (every 400 ticks = 20 s). Shared free
        // function — the single-player client path calls the same function on
        // its own ECS. Anchored on present, living players only (D1): a slot
        // a joiner has left keeps its last position, and on a lent world
        // spawning there would put mobs where nobody is, in the host's world.
        let spawn_anchors: Vec<Vec3> = self
            .players
            .iter()
            .filter(|sp| sp.is_present_and_alive())
            .map(|sp| sp.player.pos)
            .collect();
        // Blank-canvas time-lock: use the effective time so locked-day worlds
        // never trigger night-mob spawns and locked-night worlds always do.
        let eff_world_time = self.world.effective_world_time(self.world_time);
        // One ask per tick: `runs` counts each ask in the lent tick's tally (S11b: asked twice here, every
        // 400th tick tripped the D1 tally on a lending host).
        let spawning = self.runs(SimSystem::MobSpawning);
        if self.world_time.is_multiple_of(400) && spawning {
            crate::spawning::tick_mob_spawning(
                &mut self.ecs,
                &self.world,
                eff_world_time,
                &spawn_anchors,
            );
        }
        // Playtest 12-01 — the night's hostiles leave at sunrise (`sim_mobs::dawn`).
        if spawning {
            let mut dawn = crate::sim_mobs::SimEvents::default();
            crate::sim_mobs::dawn(&mut self.ecs, eff_world_time, &mut dawn);
            self.route_mob_events(dawn);
        }
        let player_positions: Vec<Vec3> = self.players.iter().map(|sp| sp.player.pos).collect();

        #[cfg(test)]
        crate::tick_laps::lap("spawning");
        // Falling blocks + water/leaf decay (every 4th tick = 5 Hz).
        self.falling_tick_counter = self.falling_tick_counter.wrapping_add(1);
        if self.falling_tick_counter.is_multiple_of(4) {
            // Falling blocks — shared pure function, same logic as client path.
            // Returned BlockChange records go into pending_block_changes so
            // hosted_server.rs's snapshot builder drains them to clients.
            if self.runs(SimSystem::FallingBlocks) {
                let falling_changes = crate::falling_blocks::tick_falling_blocks(
                    &mut self.world,
                    &self.registry,
                    &mut self.water,
                    &player_positions,
                    MAX_CHUNK_Y,
                );
                if self.lent {
                    crate::falling_blocks::view::record_batch(&mut self.world, &falling_changes, self.tick_counter);
                }
                self.pending_block_changes.extend(falling_changes);
                #[cfg(test)]
                crate::tick_laps::lap("falling blocks");
                // pt1124 — torches and lanterns whose support went (by any
                // cause, this tick's falls included) drop as items; the AIR
                // change reaches every client.
                let dropped = crate::support::tick_support(&mut self.world, &self.registry);
                crate::support::spawn_drops(&mut self.ecs, &dropped);
                self.pending_block_changes.extend(dropped.iter().map(crate::support::Dropped::air_change));
                // pt1124 review 12 — on a lent world the host redraws the
                // sections a dropped torch's light reached, not only its own.
                if self.lent {
                    self.lent_stamp_cells.extend(
                        dropped.iter().filter(|d| self.registry.light_emission(d.block) > 0).map(|d| d.cell),
                    );
                }
            }

            #[cfg(test)]
            crate::tick_laps::lap("block support");
            if self.runs(SimSystem::Fluids) {
                let water_dirty = self.water.tick_spread(&mut self.world);
                // A water spread that froze a lava source to obsidian must drop that
                // source from the lava system, or a re-placed lava cell there is
                // silently inert (phantom source). Mirror of the client tick.
                crate::fluids::reconcile_frozen_lava_sources(
                    &mut self.lava,
                    &self.world,
                    &water_dirty,
                );
                let water_retract = self.water.tick_retract(&mut self.world);
                // Campaign B — lava flow (slower + shorter range than water; freezes
                // to obsidian on water contact). Runs on the same 4-tick cadence as
                // water; its own SLOW_FACTOR gate crawls it slower still.
                let lava_spread = self.lava.tick_spread(&mut self.world);
                let lava_retract = self.lava.tick_retract(&mut self.world);

                // Fire (2026-07-04) — server-authoritative burn, gated on the
                // server's OWN weather window (`self.weather`, advanced once per
                // tick above) — not a private re-roll, so a hosted world's
                // fire-dousing rain agrees with the rain every client is shown.
                let raining_now = self.tick_counter < self.weather.rain_until;
                let fire_lit =
                    self.fire
                        .ignite_from_lava(&mut self.world, &lava_spread, self.tick_counter);
                let fire_dirty = self.fire.tick(
                    &mut self.world,
                    self.tick_counter,
                    raining_now,
                    self.fire_spread_enabled,
                );

                // Broadcast the fluid deltas. Each system reports the cells it
                // touched; read the settled block there (WATER/LAVA/OBSIDIAN/AIR)
                // and queue a BlockChange so remote clients SEE the fluid move —
                // same pattern as falling blocks + power above. Without this the
                // server advanced fluids invisibly until a full chunk resync. The
                // per-tick budgets in water/lava cap this at a few hundred cells.
                for &(x, y, z) in water_dirty
                    .iter()
                    .chain(water_retract.iter())
                    .chain(lava_spread.iter())
                    .chain(lava_retract.iter())
                    .chain(fire_lit.iter())
                    .chain(fire_dirty.iter())
                {
                    let nb = self.world.get_block(x, y, z);
                    // Carry the meta byte: water depth levels (AUX field) ride the
                    // same delta so remote clients render the sloped surface and
                    // compute the same flow vector as the host.
                    self.pending_block_changes.push(crate::protocol::BlockChange::with_meta(
                        x,
                        y,
                        z,
                        nb,
                        self.world.meta_at(x, y, z),
                    ));
                }
            }

            #[cfg(test)]
            crate::tick_laps::lap("fluids and fire");
            // Leaf decay — APPLY the result (T1-3): it used to be computed and
            // discarded, so a server-side decay cleared the leaf in the
            // server's world while every joiner kept a floating one until a
            // full chunk resync, and its sapling drops vanished. The queue is
            // fed by `on_log_broken` from the block-edit apply in
            // `hosted_server.rs` for REMOTE players' log breaks only, on every
            // host kind (a joiner's client runs no decay; a LAN host's client
            // keeps owning decay of its own breaks). Not flag-gated. On a lent
            // world the queue is the host's own, fed by both kinds of break.
            if self.runs(SimSystem::LeafDecay) {
                // Tier 3 S3 (T §5.2) — the logs a Sawmill felled since the last pass.
                for ((x, y, z), mill) in self.world.take_log_falls() {
                    self.leaf_decay.on_mill_log_felled(x, y, z, mill, &self.world);
                }
                let leaf_dirty = self.leaf_decay.tick(&mut self.world);
                for &(x, y, z) in &leaf_dirty {
                    let nb = self.world.get_block(x, y, z);
                    self.pending_block_changes
                        .push(crate::game_loop::broadcast_change(&self.world, x, y, z, nb));
                }
                crate::leaf_decay::spawn_sapling_drops(
                    &mut self.ecs,
                    self.leaf_decay.take_sapling_drops(),
                );
            }

            #[cfg(test)]
            crate::tick_laps::lap("leaf decay");
            // Dedicated machines; lent authorities already ran their early phase.
            if !self.lent && self.simulates_block_machines && self.runs(SimSystem::Machines) {
                self.tick_block_machines();
            }
        }

        // Hoppers — own 8-tick cadence on the monotonic counter, outside the
        // 4-tick block, mirroring the client loop. Same flag rule.
        if !self.lent && self.simulates_block_machines && self.runs(SimSystem::Hoppers) {
            self.tick_hoppers();
        }

        #[cfg(test)]
        crate::tick_laps::lap("machines");
        // Server-driven player physics for remote (server_simulated) players
        // — Task 1d. Local players skip this branch and continue to have
        // their position set directly from InputPacket by hosted_server.rs.
        self.tick_player_physics();
        #[cfg(test)]
        crate::sim_lend::order::mark(crate::sim_lend::order::Mark::Physics);

        #[cfg(test)]
        crate::tick_laps::lap("player physics");
        // Living world Tier 2 S3 — the use record and path wear, on every
        // present, living body (a lending host's own seats are among them,
        // position-trusted). Every body passes its real `on_ground`: a
        // server-simulated body's is the sim's, a lending host's seat's is
        // its client's, refreshed into the shadow each tick
        // (`refresh_lent_local_shadows`). Only an owning `--no-lend` host's
        // local shadow may not carry it, so that one passes `true`; either
        // way `path_wear` also wants the sampled ground cell to be solid, so
        // a hop's apex over air is no footfall. A lent world's is the
        // server's alone (`SimSystem::UseRecord`); a worn cell rides
        // `pending_block_changes` to joiners and to a lending host's screen.
        if self.runs(SimSystem::UseRecord) {
            let lent = self.lent;
            let feet: Vec<crate::path_wear::Foot> = self
                .players
                .iter()
                .enumerate()
                .filter(|(_, sp)| sp.is_present_and_alive())
                .map(|(i, sp)| crate::path_wear::Foot {
                    key: i as u32,
                    pos: sp.player.pos,
                    on_ground: if lent || sp.server_simulated { sp.player.on_ground } else { true },
                })
                .collect();
            let worn = crate::use_record::phase(
                &mut self.world,
                self.tick_counter,
                self.night_calendar.tonight(),
                self.is_creative,
                &feet,
            );
            self.pending_block_changes.extend(worn);
            // Living world Tier 2 S5 — last seen and succession: the owners of
            // Plots who are in the world are stamped about once a minute, and on
            // a new world day (and once after a load) a Plot whose owner has been
            // away for 60 real days passes on. Its stone rides the same broadcast.
            let players = &self.players;
            let clock = if self.open_to_joiners { self.succession_clock.or_else(crate::succession::now_unix_secs) } else { None };
            let passed = crate::succession::phase(
                &mut self.world,
                self.tick_counter,
                self.night_calendar.tonight(),
                clock,
                || {
                    players
                        .iter()
                        .filter(|sp| sp.is_in_world())
                        .filter_map(|sp| crate::hosted_server::verified_npub(sp.verified_pubkey))
                        .collect()
                },
            );
            self.pending_block_changes.extend(passed);
        }

        // Retain the answer for bodies that died before this beat can quiet
        // their Place. Later deaths are sampled during their settlement.
        for sp in &mut self.players {
            if sp.server_simulated && sp.is_in_world() && sp.combat.dead && !sp.death_handled {
                sp.capture_hearth_death(&self.world, self.tick_counter);
            }
        }

        #[cfg(test)]
        crate::tick_laps::lap("use record");
        // Living world Tier 3 S1 — the Places system, every 20 ticks, in a world with a pace:
        // on a dedicated server (a Keep's world included: it counts ticks and nothing else)
        // and inside a lending host's window, over every present, living body.
        if self.world.pace != 0
            && crate::places_phase::is_step_tick(self.tick_counter)
            && self.runs(SimSystem::Places)
        {
            let bodies: Vec<Vec3> = self
                .players
                .iter()
                .filter(|sp| sp.is_present_and_alive())
                .map(|sp| sp.player.pos)
                .collect();
            // Tier 3 S2 (T §7.2) — whose name each present body shows: a verified joiner by its
            // npub, a local seat by its slot (a joiner with no verified key has no standing key).
            let local_seats = self.players.iter().filter(|sp| !sp.server_simulated && sp.is_in_world()).count();
            let present: Vec<crate::places::hooks::PresentName> = self
                .players
                .iter()
                .enumerate()
                .filter(|(_, sp)| sp.is_present_and_alive())
                .filter_map(|(slot, sp)| {
                    let (key, name) = if sp.server_simulated {
                        (crate::hosted_server::verified_npub(sp.verified_pubkey).map(crate::authorship::AuthorKey::Npub)?, sp.display_name.clone())
                    } else {
                        let seat = u8::try_from(slot).ok()?;
                        (crate::authorship::AuthorKey::Local(seat), crate::places::standing::local_seat_name(Some(sp.display_name.clone()), seat, local_seats))
                    };
                    Some(crate::places::hooks::PresentName { pos: sp.player.pos, key, name })
                })
                .collect();
            crate::places_phase::run(
                &mut self.world,
                &self.ecs,
                &self.biome_gen,
                &self.registry,
                &bodies,
                &present,
                self.tick_counter,
            );
        }

        #[cfg(test)]
        crate::tick_laps::lap("places");
        // Tier 3 S9-3 — the works phase, every 20 ticks in a world with a pace, right after the Places phase
        // and before the mobs (plan §S9-3): on a dedicated server, a Keep's world, and inside a lending host's
        // window. Asleep in a `--no-lend` process.
        if crate::works::phase::is_step_tick(self.tick_counter)
            && crate::works::phase::runs_here(&self.world)
            && self.runs(SimSystem::Works)
        {
            // S9-7 — the Raise reads the bodies in the world: a lending host's own seats, and (S9-9) every joiner,
            // by its slot and the attach generation of the connection holding it (a joined hold is bound to that
            // visit). The cells a raising wrote go to joiners and to a lending host's screen.
            let bodies = self.works_bodies();
            let written = crate::works::phase::run_with(&mut self.world, self.tick_counter, &bodies);
            for (x, y, z) in written {
                let new_block = self.world.get_block(x, y, z);
                self.pending_block_changes.push(crate::protocol::BlockChange { x, y, z, new_block, meta: 0 });
            }
        }

        #[cfg(test)]
        crate::tick_laps::lap("works");
        // D4 slice 3 — the mob simulation (`sim_mobs`), phases 1-7 here and
        // 8-9 at the entity-physics step below: the ONE implementation a
        // standalone game runs in its client tick. On a lent world the host
        // client runs none of it, so it runs once, here; a dedicated (or
        // `--no-lend`) server runs it on the world it owns. Rebuilt after
        // `tick_player_physics`, which may have moved server-simulated bodies.
        // What lands on a local slot's player (a lent world's host players)
        // is queued in `sim_events` for its client; a joiner's lands now.
        let bodies = self.mob_bodies();
        let (player_positions, targets) = self.mob_targets();
        if self.runs(SimSystem::Products) {
            crate::sim_mobs::products(&mut self.ecs, self.tick_counter);
        }
        // Village population follows a host client's world only: a
        // dedicated server's villages stay as worldgen left them (villager
        // quests are not served to joiners yet, D2c-3).
        if self.lent
            && crate::sim_mobs::population_due(self.tick_counter)
            && self.runs(SimSystem::Population)
        {
            // Satoshi's house is raw block writes: they come back as block
            // changes, which reach the joiners and (`take_lent_changes`) the
            // host's remesh, as a mob's cell change does (`SimEvent::CellChanged`).
            let changes = crate::sim_mobs::population(
                &mut self.world,
                &self.biome_gen,
                &self.registry,
                &mut self.ecs,
                self.tick_counter,
                &bodies
                    .positions
                    .iter()
                    .copied()
                    .filter(|p| *p != crate::species_ai::ABSENT_PLAYER)
                    .collect::<Vec<_>>(),
            );
            // The host's own remesh of the sections round the house (the light
            // reaches them), which `take_lent_changes` does not cover.
            self.lent_stamp_cells.extend(changes.iter().map(|bc| (bc.x, bc.y, bc.z)));
            self.pending_block_changes.extend(changes);
        }
        // HP-3 — the brigand pre-pass, then the defenders, then the generic
        // AI, all chasing `targets` (living bodies; a spawn-protected joiner
        // is no target, `spawn_protection::targetable_pos`).
        if self.runs(SimSystem::MobAi) {
            crate::sim_mobs::pre_pass(&mut self.ecs, &targets, eff_world_time);
            crate::sim_mobs::golems(&mut self.ecs);
            crate::sim_mobs::mob_ai(&mut self.ecs, &self.world, &self.registry, &player_positions, &targets);
        }
        let mut mob_events = crate::sim_mobs::SimEvents::default();
        if self.runs(SimSystem::Breeding) {
            crate::sim_mobs::breed(&mut self.ecs, self.tick_counter, &mut mob_events);
        }
        if self.runs(SimSystem::Species) {
            crate::sim_mobs::species(
                &mut self.ecs,
                &mut self.world,
                &self.registry,
                &bodies,
                self.tick_counter,
                self.world_time,
                self.difficulty,
                crate::wind::sample(self.tick_counter, self.weather, self.seed, crate::biome::SEA_LEVEL),
                &mut mob_events,
            );
        }
        if self.runs(SimSystem::Tethers) {
            crate::sim_mobs::tethers(&mut self.ecs, &bodies);
        }
        self.route_mob_events(mob_events);
        #[cfg(test)]
        crate::tick_laps::lap("mobs");
        // HP-3 — Brigand Hideout replenisher. Throttled internally on
        // the per-hideout 24 000-tick cooldown; safe to call every tick
        // (the heavy lift only runs when a hideout needs topping up).
        // MUST use `tick_counter` (monotonic), not `world_time` (cyclic
        // 0-23999): `REPLENISH_COOLDOWN_TICKS = 24 000` = day length,
        // so the subtract math wraps wrong every day and the cooldown
        // resets silently.
        if self.runs(SimSystem::Hideouts) {
            crate::brigand_hideout_gen::tick_hideout_spawning(
                &mut self.world,
                &mut self.ecs,
                self.tick_counter,
            );
        }
        // Salt feature — snowfall painter. Internally throttled on
        // SNOWFALL_PERIOD_TICKS (6 000 ticks); cheap to call every
        // tick because the body is a no-op on intermediate ticks.
        // MUST use `tick_counter` — pass_id = tick / 6 000 collapses
        // to {0,1,2,3} with a cyclic 24 000 clock, so the same four
        // cells get snow every day instead of drifting.
        if self.runs(SimSystem::Snowfall) {
            crate::snowfall::tick_snowfall(
                &mut self.world,
                &self.biome_gen,
                self.biome_gen.seed,
                self.tick_counter,
            );
        }
        // Rubber feature — restore tapped rubber logs whose cooldown
        // expired. O(N) scan of the tapped-logs index every tick; index
        // is bounded by player-tapped trees so stays tiny. MUST use
        // `tick_counter` (monotonic), not `world_time` (cyclic 0-23999):
        // a subtract-based age check on a 24 000-tick cooldown never
        // fires with a clock that wraps at 24 000.
        // C3c-1-fix (L-2) — the ONE rubber clock (a joined client runs none):
        // each restore is queued as a block change, so every joiner — and a
        // lending host's screen (`lent_sim_changes`) — sees the log regrow.
        if self.runs(SimSystem::Rubber) {
            for (x, y, z) in crate::rubber::restore_expired_taps(&mut self.world, self.tick_counter) {
                let meta = self.world.meta_at(x, y, z);
                self.pending_block_changes.push(crate::protocol::BlockChange::with_meta(
                    x,
                    y,
                    z,
                    crate::block::RUBBER_LOG,
                    meta,
                ));
            }
        }
        // Salt feature — Salt Lick aura HP regen for livestock. Self-
        // throttled internally on SALT_LICK_REGEN_INTERVAL_TICKS; safe
        // to call every tick.
        if self.runs(SimSystem::SaltLick) {
            crate::salt_lick::tick_salt_lick_regen(&mut self.ecs, &self.world, self.tick_counter);
        }
        // Spec 33 Mob Bounty Board — daily rotation refresh. Self-
        // throttled internally on BOUNTY_REFRESH_TICKS.
        if self.runs(SimSystem::Bounties) {
            let _ = crate::bounty::tick_bounty_refresh(
                &mut self.world, self.tick_counter, self.biome_gen.seed,
            );
        }

        #[cfg(test)]
        crate::tick_laps::lap("slow world systems");
        // Entity physics (the server's on every world since D4 slice 3).
        // MP-D2c-1 — the joiners' seats steer their mounts first, from their
        // latest input: right before physics integrates the velocity, after
        // every system above that writes one (`steer_seats`).
        // D4 slice 3 — and a lent world's local seats (its host players'
        // rides), handed over by the host client with this tick's intent
        // (`lent_local_seats`), steered here by the same rule; their ride
        // state and any dismount go back through the outbox.
        let mut local_seats = Vec::new();
        if self.runs(SimSystem::EntityPhysics) {
            steer_seats(&mut self.players, &mut self.ecs, &self.world, &self.registry);
            let seats = std::mem::take(&mut self.lent_local_seats);
            let mut seat_events = crate::sim_mobs::SimEvents::default();
            local_seats = crate::sim_mobs::steer_local_seats(&mut self.ecs, &self.world, seats, &mut seat_events);
            self.route_mob_events(seat_events);
            crate::sim_mobs::physics(&mut self.ecs, &self.world, &self.registry);
            let anchor = self.summon_anchor();
            crate::sim_mobs::summon(&self.world, &mut self.ecs, anchor);
        }

        #[cfg(test)]
        crate::tick_laps::lap("entity physics");
        // Item-entity housekeeping (death-drops phase 2b) — mirror of the
        // client-sim pass in game_loop.rs: lifetime decay (5-min despawn +
        // pickup_delay countdown; without it server drops are permanently
        // unpickable and accumulate forever), then magnet/pickup for
        // server-simulated players. Local (position-trusted) players are
        // skipped — they pick up from their own client sim, and granting here
        // too would double-count on a lent (D1) world. Only
        // stacks that survive the `ItemRef` wire encoding are granted (a tool
        // collapses to a bare tier on the wire — fabricating a wrong-kind,
        // full-durability tool client-side is worse than leaving the drop).
        // Grants are per-tick data, drained by hosted_server.rs into
        // per-connection InventoryGrantPacket sends right after this tick.
        //
        // Explicit projectile ownership (D4 slice5). Owned worlds keep this
        // post-physics boundary; lent projectiles already ran at the early
        // post-death host boundary, independently of machine configuration.
        if !self.lent && self.runs(SimSystem::Projectiles) {
            let sneaking: std::collections::HashMap<usize, bool> =
                self.players.iter().enumerate().map(|(i, sp)| (i, sp.last_sneak)).collect();
            crate::entity::tick_projectiles(&mut self.ecs, &self.world, &self.registry, &sneaking);
            for attacker in crate::combat::take_hostile_strikes(&mut self.ecs) {
                self.record_joiner_hostile_strike(attacker);
            }
        }
        if self.runs(SimSystem::ItemLifetimes) {
            crate::entity::tick_item_lifetimes(&mut self.ecs);
        }
        self.pending_item_grants.clear();
        {
            // C3a-fix-1 — a pickup is a window event like every grant: the
            // server's copy of the joiner's window takes it only once the
            // client says it took it (`HostedServer::grant_to_joiner`, which
            // numbers and sends `pending_item_grants`), so the pass decides on
            // a SCRATCH copy of each window with its waiting events applied
            // (`window_events::effective_inventory`) and changes no window.
            let now = self.tick_counter;
            let mut scratch = Vec::new();
            let mut whole: Vec<usize> = Vec::new();
            for (idx, sp) in self.players.iter().enumerate() {
                if !sp.server_simulated || !sp.is_in_world() || sp.combat.dead {
                    continue;
                }
                scratch.push((idx, sp.player.pos, crate::window_events::effective_window(sp)));
                if sp.window_events.grants_whole(now) {
                    whole.push(idx);
                }
            }
            let (mut eligible_players, mut hands): (Vec<_>, Vec<_>) = scratch.iter_mut()
                .map(|(idx, pos, window)| ((*idx, *pos, &mut window.inv), window.offhand.as_mut()))
                .unzip();
            // Death-drops phase 3 (v61) — everything the wire can express is
            // eligible. Blocks/materials ride the lossless `(kind, id)` pair;
            // tools and armour ride `WireItem` on the grant packet. Only
            // `Item::Plan` stays floor-bound: a grant carries no Plan body,
            // so granting one would mint an empty plan client-side (C3c-3-fix:
            // a ground Plan rides no marker either).
            // M1 (C2b verify): a joiner's shadow fills by drift, so a stack
            // it can't hold is still granted whole (the overflow is tallied
            // when the grant is applied). D-M2 (C3a-fix-1): not while a
            // `GrantUnfit` hold lasts — its client is full, and what it just
            // gave back would be vacuumed straight up again; then only what
            // fits its window is taken.
            let (grants, _overflow) = crate::entity::tick_pickups_with_hands(
                &mut self.ecs,
                &mut eligible_players,
                &mut hands,
                // Tier 3 books: a book stays on the floor for a joiner too (its pages never cross the wire).
                |item| !matches!(item, crate::item::Item::Plan(_) | crate::item::Item::Book(_)),
                |idx| whole.contains(&idx),
            );
            self.pending_item_grants.extend(grants);
        }

        #[cfg(test)]
        crate::tick_laps::lap("items and projectiles");
        // Spec 48 (Electricity) — power & logic sim. Runs AFTER entity physics
        // (so pressure plates see settled positions) and BEFORE carts (so a
        // powered rail's speed-up is already computed when the cart steps).
        // Server-authoritative; visual flips ride pending_block_changes.
        if self.runs(SimSystem::Power) {
            let mut power_positions: Vec<(f32, f32, f32)> = self
                .players
                .iter()
                .filter(|p| p.is_present_and_alive())
                .map(|p| (p.player.pos.x, p.player.pos.y, p.player.pos.z))
                .collect();
            for (_id, pos) in self.ecs.query::<&crate::entity::Position>().iter() {
                power_positions.push((pos.0.x, pos.0.y, pos.0.z));
            }
            // Wind, Copper & Electricity wave §2.3 — ONE sea-level wind sample
            // per tick serves every Windmill in the world; each mill lifts it
            // to its own height with `wind::with_altitude`. Derived from the
            // server's authoritative weather window + the world seed, so a
            // joined client's mills read exactly as the host simulates them
            // without a byte of protocol.
            let wind = crate::wind::sample(
                self.tick_counter,
                self.weather,
                self.seed,
                crate::biome::SEA_LEVEL,
            );
            let power_changes = crate::power::power_tick(
                &mut self.world,
                self.tick_counter,
                &power_positions,
                wind,
                &self.registry,
            );
            // Spec 48 — drive the lighting BFS for any lamp/generator that
            // flipped lit↔unlit (power_tick uses bare set_block, which doesn't
            // relight). Keeps streamed chunk light + the host's own render correct.
            for bc in &power_changes {
                crate::power::relight_after_power_change(&mut self.world, bc, &self.registry);
            }
            self.pending_block_changes.extend(power_changes);
        }

        // Rail freight (Phase 1) — roll carts along the track + unload cargo
        // into the destination depot chest on arrival. Server-authoritative
        // (mirrors the GameState::tick call so hosted / headless worlds advance
        // carts identically). Carts omit OnGround so the physics tick above
        // skips them; this drives their timed cell-to-cell travel instead.
        if self.runs(SimSystem::Carts) {
            let entries = crate::cart::tick_carts(&mut self.ecs, &mut self.world);
            self.route_gate_entries(entries, &local_seats);
        }

        // MP-D2c-1 — every joiner's seat, now its mount has moved (entity
        // physics, here or on the host client; the cart roll above): the
        // body pinned to the seat, and the rides that are over ended.
        self.follow_seats();
        self.follow_local_seats(local_seats);

        // C3c-3b — laid Blueprints develop in the sun on the server's world
        // (on a lent one, here rather than on the host client: one owner,
        // `SimSystem::Develop`). Each flip is logged on the world, so it
        // streams to every joiner (`HostedServer::drain_attachment_changes`).
        if self.runs(SimSystem::Develop) {
            let time = self.world.effective_world_time(self.world_time);
            let _ = crate::latent_print::tick_develop(&mut self.world, time);
            let _ = crate::latent_print::tick_develop_attachments(&mut self.world, time);
        }

        // C3b-fix-d (A-L5) — the tables this tick's world lost, for the
        // table grace (before `watch_table` below, as each open reads it).
        self.tables_gone.note(&mut self.world, self.tick_counter);

        #[cfg(test)]
        crate::tick_laps::lap("power and carts");
        // Per-player entity collision + combat timers
        for i in 0..self.players.len() {
            // A dead body runs no physics (MP-A3): nothing shoves it. Nor a
            // seated one: its mount holds it (D2c-1).
            if self.players[i].server_simulated && !self.players[i].combat.dead && !self.players[i].seated() {
                let player = &mut self.players[i].player;
                crate::entity::push_player_from_entities(
                    &self.ecs,
                    &self.world,
                    &self.registry,
                    &mut player.pos,
                    &mut player.velocity,
                );
            }
            // C2a — a joiner's metabolism (hunger drain, regen, starvation,
            // poison) is the server's: the same pure `tick_metabolism` the
            // client runs, with the starvation floor from this server's
            // difficulty (the client's table), on every server-simulated
            // body that is in the world and alive. Its joined client runs
            // none of its own and is sent its hunger (`own_hunger`). A
            // starvation death on Hard is the server's, announced like its
            // other hazard deaths (`DiedOf`). Creative bodies get the
            // client's exemption (`keep_creative_whole`: a living body is never
            // hurt and never killed; a death already recorded waits for its
            // Respawn). A host's local slot stays health-trusted and runs only
            // the hit timers: its client runs its metabolism and writes its
            // health every input, and its hunger is never sent, so a drain
            // here would starve the copy and, on Hard, kill it for good
            // (review D2a MEDIUM-1).
            let floor = self.difficulty.rules().starvation_floor;
            let creative = self.play_mode.is_creative();
            // T §6.1 — fed where the body stands, from this server's own Place table.
            let fed = self.body_fed(i);
            let sp = &mut self.players[i];
            sp.combat.tick_timers();
            crate::spawn_protection::tick(sp);
            if sp.server_simulated && sp.is_present_and_alive() {
                sp.combat.starvation_floor = floor;
                sp.combat.tick_metabolism(fed);
            }
            if creative && sp.server_simulated && sp.is_in_world() {
                sp.combat.keep_creative_whole();
            } else {
                sp.combat.leave_creative();
            }
            sp.interact_cooldown = sp.interact_cooldown.saturating_sub(1);
            sp.eat_cooldown = sp.eat_cooldown.saturating_sub(1);
            crate::window_ops::watch_table(sp, &self.world);
        }

        // MP-D2a — hostile melee and lava/fire contact on every joiner's
        // body, the same rules the client runs on its local players. A lent
        // world's mobs are the host's own: this is where they bite joiners.
        self.tick_player_hazards();

        // Entity health timers
        if self.runs(SimSystem::EntityHealth) {
            for (_id, health) in self.ecs.query_mut::<&mut crate::combat::Health>() {
                health.tick();
            }
        }

        // Lent deaths ran at the early host boundary, before its projectile
        // pass. Owned worlds keep this late, post-projectile boundary.
        if !self.lent && self.runs(SimSystem::DespawnDead) {
            self.despawn_dead_with_drops();
        }

        // MP-D2c-1 — last: a joiner who died this tick, by any path (a hit
        // landed above, its metabolism, a fall or its own report), is off
        // its mount before this tick's broadcast says where it is.
        self.end_dead_riders();
        // And last, for whatever moved a body in between: a step, a shove, a seat.
        self.hold_bodies_in_range();
        // The next logical tick settles the raise state again.
        self.shield_phase_done = false;
    }

    /// Off-hand release — one tick of every joiner's shield raise
    /// ([`ServerPlayer::tick_shield`]): the latch the inputs left, the window with
    /// its owed wear taken off. Once per logical tick, before the first damage phase
    /// that a shield can block, so a species hit, a hostile melee hit and a blast
    /// in the same tick all read the same raise count, and a release (the flag
    /// down) is already in force for all of them. A lent world runs it from its
    /// clock phase, ahead of the host's early machine beats; the tick runs it if
    /// nothing has this tick; a second call is a no-op.
    pub(crate) fn run_shield_phase(&mut self) {
        if self.shield_phase_done {
            return;
        }
        self.shield_phase_done = true;
        for sp in &mut self.players {
            sp.tick_shield();
        }
    }

    /// Nothing holds a body past the playable limit (the one `/tp` clamps to): it
    /// stops there as at a wall. Beyond it floats stop resolving blocks, its column
    /// nears `i32`'s edge and a checkpoint can't name it (Spec 01 §4.1.5). A
    /// coordinate that isn't a number (a comparison with the limit says nothing of it)
    /// goes back to the body's spawn, with that axis at rest.
    pub(crate) fn hold_bodies_in_range(&mut self) {
        let limit = crate::commands::builtins::tp::MAX_COORD;
        for sp in &mut self.players {
            let mut spawn = sp.spawn_pos.to_array();
            for c in &mut spawn {
                if !c.is_finite() {
                    *c = 0.0;
                }
            }
            sp.spawn_pos = glam::Vec3::from_array(spawn).clamp(glam::Vec3::splat(-limit), glam::Vec3::splat(limit));
            let spawn = sp.spawn_pos;
            let (pos, velocity) = (&mut sp.player.pos, &mut sp.player.velocity);
            for (at, speed, home) in [
                (&mut pos.x, &mut velocity.x, spawn.x),
                (&mut pos.y, &mut velocity.y, spawn.y),
                (&mut pos.z, &mut velocity.z, spawn.z),
            ] {
                if !at.is_finite() {
                    *at = home;
                    *speed = 0.0;
                } else if at.abs() > limit {
                    *at = at.clamp(-limit, limit);
                    *speed = 0.0;
                }
                if !speed.is_finite() {
                    *speed = 0.0;
                }
            }
            // Tier 3 S8g-2 (plan §8.4, M4) — the final rope check, after the tick's last body
            // write: a rope stretched past its slack, or anchored outside the wire domain, is let
            // go here, so every rope a broadcast carries holds `|anchor - hand| <= length + slack`.
            if sp.player.rope.is_some_and(|r| {
                crate::grapple::breaks(crate::grapple::stretch(sp.player.pos, &r)) || !crate::grapple::cell_in_domain(r.cell)
            }) {
                sp.player.cut_rope();
            }
        }
    }

    /// MP-D2c-1 — a rider's death ends its ride, whatever killed it: the
    /// seat empty (its client hears it through `own_riding`), the mount free,
    /// and the body down where it fell. Run at the end of every tick (and the
    /// seat follow ends a dead rider's ride too), so neither the follow nor a
    /// respawn ever pins a dead body back to the mount.
    pub fn end_dead_riders(&mut self) {
        for sp in &mut self.players {
            if sp.combat.dead && sp.riding.is_some() {
                sp.dismount(&mut self.ecs, &self.world, &self.registry);
            }
            // Tier 3 S8g-2 (plan §3.2) — a death this tick, by any path, fences the body before
            // this tick's broadcast (once: the step's dead branch may have already).
            sp.fence_death();
        }
    }

    /// Run `Player::tick` for every player flagged `server_simulated` using
    /// their most-recent `pending_intent` — Task 1d.
    ///
    /// Local (position-trusted) players are skipped: their position is
    /// authoritatively set from each `InputPacket` by `hosted_server.rs`.
    ///
    /// Anti-cheat seed: speed cap. If the intent-driven tick produces a
    /// horizontal displacement that exceeds `MAX_HORIZONTAL_PER_TICK`, the
    /// move is clamped to the cap and logged. Full spec 08 validation is a
    /// later task.
    fn tick_player_physics(&mut self) {
        // 21.78 b/s → 1.089 b/tick at 20 TPS, with 1.5× headroom. NOTE
        // (Task 15 audit, 2026-07-07): 21.78 is FLY_SPRINT_SPEED, not the
        // grounded SPRINT_SPEED (5.612 b/s → 0.2806 b/tick) this cap was
        // originally described as — so the gate is ~3.9× looser than a
        // grounded-sprint cap would be. Deliberately left as-is: tightening
        // it to SPRINT_SPEED-derived (≈0.42 b/tick) is a future
        // anti-cheat-tuning decision, not a typo fix — a corrected value
        // would need to account for the additive sprint-jump boost (bare
        // sprint-jump peaks ≈0.484 b/tick, Rubber-booted ≈0.597 — both over
        // 0.42) and for the Rubber Boots multiplier
        // (`armour::sprint_multiplier`, capped at 1.4 partly for this
        // reason). Creative flight legitimately reaches 1.089 b/tick, which
        // is presumably why the fly-sprint figure was used.
        const MAX_HORIZONTAL_PER_TICK: f32 = 1.089 * 1.5;

        self.refill_columns_round_simulated_players();

        for sp in &mut self.players {
            if !sp.server_simulated {
                continue;
            }
            if sp.combat.dead {
                // MP-A3 — a dead body runs no physics and keeps no backlog of
                // moves to replay the moment it respawns.
                sp.pending_intent = None;
                sp.intent_queue.clear();
                // Tier 3 S8g-2 (plan §3.2) — and the death is a body transition.
                sp.fence_death();
                continue;
            }
            // One step a tick, plus any banked on ticks that had nothing to
            // step (the inputs were late): a hitch catches up instead of
            // leaving its backlog standing as latency, and a flood still
            // moves one step a tick.
            // Saturating (S8g-2 fix round, review major 3): a restore refuses credit past the
            // bank, and this add can't overflow whatever reaches it.
            sp.step_credit = sp.step_credit.saturating_add(1).min(MAX_STEP_CREDIT);
            let mut steps = 0;
            while steps < MAX_INTENTS_PER_TICK && sp.step_credit > 0 {
                let Some(input) =
                    sp.pending_intent.take().or_else(|| sp.intent_queue.pop_front())
                else {
                    break;
                };
                steps += 1;
                sp.step_credit -= 1;
                // Whatever the step below does, this input's effect is now in
                // the server's state — acknowledge it (Spec 04 §5.3).
                sp.last_applied_input = sp.last_applied_input.max(input.seq);
                // MP-D2a — and the health change its client reported (C2a: a
                // loss only), in the same acknowledged step. A loss
                // that kills is NOT one its client knows about (it reports its
                // own deaths as `health <= 0`): the body was lower than the
                // client knew, a hit landed here still in flight to it. Its
                // `just_died` stays, so `HostedServer` sends `Died` (review
                // D2a HIGH-1).
                if sp.combat.apply_reported_change(input.health_delta) {
                    sp.dead_ticks = 0;
                    // A dead body takes no step and keeps no backlog (MP-A3).
                    sp.pending_intent = None;
                    sp.intent_queue.clear();
                    sp.fence_death();
                    break;
                }
                // MP-D2c-1 — seated, the input walks nothing: it steers the
                // mount (the latest one applied, right before entity
                // physics, `steer_seats`), and the body is pinned to the
                // seat after physics (`follow_seats`).
                if sp.riding.is_some() {
                    sp.seat_input = crate::riding::SeatInput::from_intent(&input.intent, input.yaw);
                    // Tier 3 S8b P3b — a fire edge waits for the seat's next steer (not lost to a
                    // later input that tick).
                    sp.seat_rope_down |= input.intent.grapple_fire;
                    continue;
                }
                let pre = sp.player.pos;
                // Server has no GPU camera; construct a throwaway one from the
                // look this input was simulated with on the client.
                // Aspect/FOV only matter for matrices we don't build.
                let mut cam = crate::camera::Camera::new(sp.player.pos, 1.0);
                cam.yaw = input.yaw;
                cam.pitch = input.pitch;
                let mut intent = input.intent;
                // Tier 3 S8g-2 (plan §4.3) — the rope edges as the server authorises them: a fire
                // only along a finite look and with a Grappling Hook in its copy's EFFECTIVE
                // off-hand (never the input's held fields, never believed); a rope out with no
                // hook there lets go. Riding (above) and death (above) never reach here, and
                // Spectator drops the rope in the step. Folds the window only when an edge or a
                // rope asks.
                authorise_grapple(sp, &mut intent, input.yaw, input.pitch);

                // Task 15 — `sp.player.sprint_boots_mult` stays at its
                // default (1.0, no bonus) here: `ServerPlayer` doesn't track
                // armour at all (same pre-existing BRIDGE as
                // reputation/pets/kill_counter above — armour lives on the
                // client's `PlayerSlot`). A remote player's Rubber Boots bonus
                // isn't applied server-side until that duplication collapses.
                sp.player.tick(&intent, &cam, &self.world, &self.registry, self.play_mode);

                // Speed cap, per step (horizontal only — y is gravity/jump
                // and legitimately exceeds this during a jump).
                let dx = sp.player.pos.x - pre.x;
                let dz = sp.player.pos.z - pre.z;
                let horizontal = (dx * dx + dz * dz).sqrt();
                if horizontal > MAX_HORIZONTAL_PER_TICK {
                    let scale = MAX_HORIZONTAL_PER_TICK / horizontal;
                    sp.player.pos.x = pre.x + dx * scale;
                    sp.player.pos.z = pre.z + dz * scale;
                    log::warn!(
                        "speed cap: clamped {horizontal:.3}→{MAX_HORIZONTAL_PER_TICK:.3} b/tick"
                    );
                }

                // No terrain, no step. Beyond the columns this server has
                // generated its world is empty air: a body stepping there
                // would fall out of the world — and the joiner's client, which
                // follows the server's position (Spec 04 §5.3), with it. The
                // edge of the server's terrain stops the body like a wall
                // instead — sideways only: its fall or jump carries on, so a
                // body pushing at the edge in mid-air comes down rather than
                // hanging there.
                // A backstop, not the plan: a LAN / online host refills ahead
                // of its joiners (`refill_columns_round_simulated_players`) and
                // the dedicated server streams round every player (Phase B1,
                // `stream_columns`, before this runs), so a body meets the edge
                // only when it outruns them — more players entering unloaded
                // columns in one tick than the per-tick budget, or a host's
                // refill budget spent.
                if !column_loaded(&self.loaded_columns, sp.player.pos) {
                    sp.player.pos.x = pre.x;
                    sp.player.pos.z = pre.z;
                    sp.player.velocity.x = 0.0;
                    sp.player.velocity.z = 0.0;
                }
            }
        }

        self.tick_player_survival();
    }

    /// MP-D2c-1 — the seat follow for every joiner the server seats, once a
    /// tick after entity physics and the cart roll (`riding::follow`): the
    /// body pinned to the seat, at rest, no fall accruing. A ride ends — the
    /// mount freed, the body set down (`riding::settle`) — when the cart
    /// parks, the mount is gone or dead, or the rider has died or left.
    /// Its client hears it through `own_riding`.
    fn follow_seats(&mut self) {
        for sp in &mut self.players {
            let Some(mount) = sp.riding else { continue };
            if sp.combat.dead {
                sp.dismount(&mut self.ecs, &self.world, &self.registry);
                continue;
            }
            if !sp.is_in_world() {
                sp.riding = None;
                crate::riding::unmount(&mut self.ecs, mount, &mut sp.ride);
                continue;
            }
            match crate::riding::follow(&self.ecs, mount, &mut sp.player) {
                crate::riding::Follow::Seated { .. } => {}
                crate::riding::Follow::Arrived { .. } | crate::riding::Follow::Gone => {
                    sp.dismount(&mut self.ecs, &self.world, &self.registry);
                }
            }
        }
    }

    /// Tier 3 S12a (D3, D11) — who rides each cart that entered the working arch's buffer after a full
    /// run-up this tick (`cart::tick_carts`), before the seat follow ends the ride at the park. A lent
    /// world's host seat (local seat 0) goes to its client through the outbox (`SimEvent::GateEntered`), to
    /// be acted on at its frame boundary, never inside this tick; a second screen seat is not the host and
    /// rides out nowhere (D3). A joiner's goes to `gate_rides`, for `HostedServer` to send only if the line
    /// names it. A cart nobody here rides (an owning `--no-lend` server's local shadow) is dropped.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn route_gate_entries(&mut self, entries: Vec<crate::cart::GateEntry>, local_seats: &[crate::sim_mobs::LocalSeat]) {
        for entry in entries {
            let keystone = entry.keystone;
            if let Some(seat) = local_seats.iter().find(|s| s.mount == entry.cart) {
                if self.lent && seat.slot == 0 {
                    self.sim_events.push(crate::sim_mobs::SimEvent::GateEntered { slot: seat.slot, keystone });
                }
            } else if let Some(slot) =
                self.players.iter().position(|sp| sp.server_simulated && sp.riding == Some(entry.cart))
            {
                self.gate_rides.push(crate::gates::GateRide { slot, keystone });
            }
        }
    }

    /// Follow the host's steered seats for this tick's contact queries. These
    /// are trusted body shadows, never server-simulated rides: the outbox
    /// returns ride state and dismounts to the local PlayerSlots themselves.
    fn follow_local_seats(&mut self, seats: Vec<crate::sim_mobs::LocalSeat>) {
        for seat in seats {
            let Some(sp) = self.players.get_mut(seat.slot).filter(|sp| !sp.server_simulated) else { continue };
            if seat.off.is_none() && !sp.combat.dead
                && matches!(crate::riding::follow(&self.ecs, seat.mount, &mut sp.player), crate::riding::Follow::Seated { .. })
            {
                sp.local_seated = true;
            } else {
                sp.local_seated = false;
                crate::riding::settle(&mut sp.player, &self.world, &self.registry);
            }
        }
    }

    /// MP-D2c-1 — seat joiner `i` on `mount` (checked: `riding::may_mount`,
    /// reach): `Ridden` on the mount, a fresh ride, held keys forgotten. The
    /// body is pinned to the seat at once, so this tick's broadcast already
    /// shows it seated.
    pub fn seat(&mut self, i: usize, mount: hecs::Entity) {
        let Some(sp) = self.players.get_mut(i) else { return };
        // Tier 3 S8g-2 (plan §3.2, §4.2) — taking a seat is a body transition: the rope goes
        // and no input queued before it fires after a dismount.
        sp.fence_body();
        sp.riding = Some(mount);
        sp.seat_input = crate::riding::SeatInput::default();
        sp.seat_rope_down = false;
        crate::riding::mount(&mut self.ecs, mount, &mut sp.ride);
        let _ = crate::riding::follow(&self.ecs, mount, &mut sp.player);
    }

    /// Generate the unloaded columns round each server-simulated body in the
    /// world — its own and the eight about it, nearest first across all
    /// bodies — at most [`Self::column_refill_per_tick`] a tick. So a joiner
    /// on a LAN / online host walks on into terrain the server never loaded
    /// (its loaded area is where hosting began, and the 3×3 at each joiner's
    /// spawn) instead of meeting an invisible wall. The 3×3 keeps at least a
    /// column's width of lead ahead of a body: over 14 ticks at fly-sprint,
    /// time enough at two columns a tick. Runs before the bodies step, so a
    /// step is never resolved against air that terrain then fills.
    /// Off (`0`) on the dedicated server, which streams round every player
    /// instead (Phase B1, `server_stream.rs`), and on a host that lends its
    /// world (D1), whose host client's streamer anchors on every joiner
    /// instead (`chunk_stream::client_stream_anchors`); so only an owning
    /// (`--no-lend`) host refills. Never two in one mode.
    fn refill_columns_round_simulated_players(&mut self) {
        let mut budget = self.column_refill_per_tick;
        if budget == 0 {
            return;
        }
        let cs = CHUNK_SIZE as i32;
        let mut wanted: Vec<(f32, i32, i32)> = Vec::new();
        for sp in &self.players {
            if !sp.server_simulated || !sp.is_present_and_alive() {
                continue;
            }
            let p = sp.player.pos;
            if !p.is_finite() {
                continue;
            }
            let cx = (p.x.floor() as i32).div_euclid(cs);
            let cz = (p.z.floor() as i32).div_euclid(cs);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let (x, z) = (cx + dx, cz + dz);
                    if self.loaded_columns.contains(&(x, z)) {
                        continue;
                    }
                    // Distance from the body to the column's nearest point.
                    let nx = p.x.clamp((x * cs) as f32, ((x + 1) * cs) as f32);
                    let nz = p.z.clamp((z * cs) as f32, ((z + 1) * cs) as f32);
                    wanted.push(((nx - p.x).hypot(nz - p.z), x, z));
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, x, z) in wanted {
            if budget == 0 {
                break;
            }
            if !self.loaded_columns.contains(&(x, z)) {
                self.ensure_column_loaded(x, z);
                budget -= 1;
            }
        }
    }

    /// W2 — fall damage + drowning for server-simulated (remote) players, via
    /// the same shared driver the client runs for local players
    /// (`survival::tick_player_survival`). Its own pass, so a tick with no
    /// queued intent (a dropped packet) still advances breath.
    fn tick_player_survival(&mut self) {
        // No starvation here: a joiner's metabolism runs in the combat pass
        // in `tick` (C2a).
        for sp in &mut self.players {
            if !sp.server_simulated {
                continue;
            }
            // A dead copy stays dead (MP-A3): the 40-tick revive BRIDGE is
            // gone. It waits for the joiner's explicit Respawn
            // (`Self::respawn_player`), no sooner than
            // `MIN_DEAD_TICKS_BEFORE_RESPAWN` after dying. The death's
            // `just_died` one-shot is left for `HostedServer` to turn into a
            // `PlayerEventType::Died`.
            if sp.combat.dead {
                sp.dead_ticks = sp.dead_ticks.saturating_add(1);
                continue;
            }
            sp.dead_ticks = 0;
            // Not in the world yet (join incomplete) or gone: nothing happens.
            if !sp.is_in_world() {
                continue;
            }
            crate::survival::tick_player_survival(
                &mut sp.player,
                &mut sp.combat,
                &self.world,
                self.play_mode,
            );
        }
    }

    /// D4 slice 3 — the bodies the species AI, pet follow and the Leads see
    /// (`sim_mobs::MobBodies`), by player slot: a joiner in the world (dead
    /// or alive, as a dead player's body stays listed) or a connected local
    /// slot (a lent world's host players, whose bodies their client synced
    /// before the window) at its body, any other slot
    /// `species_ai::ABSENT_PLAYER`; with each slot's look yaw, and the
    /// pet-owner key of every joiner in the world that has one.
    fn mob_bodies(&self) -> crate::sim_mobs::MobBodies {
        let mut bodies = crate::sim_mobs::MobBodies::default();
        for (slot, sp) in self.players.iter().enumerate() {
            let here = if sp.server_simulated { sp.is_in_world() } else { sp.connected };
            bodies.positions.push(if here { sp.player.pos } else { crate::species_ai::ABSENT_PLAYER });
            // A host's own (trusted) seats keep their rope in `trusted_rope` (synced from their
            // client); a server-simulated body's rope is its own.
            let rope = if sp.server_simulated { sp.player.rope } else { sp.trusted_rope };
            if here && let Some(rope) = rope {
                bodies.rope_cells.push(rope.cell);
            }
            bodies.yaws.push(sp.yaw);
            // Use the same live held-item projection as the avatar. Following
            // changes only movement; feeding still goes through the existing
            // interaction/consumption path.
            bodies.lure_items.push(if here && !sp.combat.dead {
                if !sp.server_simulated && let Some(selected) = sp.local_lure {
                    selected
                } else {
                    let (kind, id) = broadcast_held_ref(sp);
                    crate::protocol::ItemRef::from_wire(kind, id)
                }
            } else {
                crate::protocol::ItemRef::Empty
            });
            bodies.spawn_protected.push(
                (sp.server_simulated && crate::spawn_protection::shielded(sp))
                    || crate::places::boons::protects_body(&self.world.places, self.world.pace, sp.player.pos, self.tick_counter, sp.struck_hostile_tick),
            );
            if here && !sp.server_simulated {
                bodies.local_slots.push(slot);
            }
            if here
                && sp.server_simulated
                && let Some(key) = sp.pet_owner_key()
            {
                bodies.remote_owners.push((key, slot));
            }
        }
        bodies
    }

    /// D4 slice 3 — what the generic mob AI and the brigand pre-pass chase:
    /// every living body in the world, where mob AI may see it
    /// (`spawn_protection::targetable_pos`: a protected joiner is no target).
    /// A lent world's local slots are its host players, listed as their
    /// client always listed them (every connected seat, at its body).
    fn mob_targets(&self) -> (Vec<Vec3>, Vec<Vec3>) {
        self.players
            .iter()
            .filter(|sp| {
                if self.lent && !sp.server_simulated { sp.connected } else { sp.is_present_and_alive() }
            })
            .map(|sp| {
                // Prey keeps the pre-Place spawn-protection filter. A lent
                // host's own seats keep the real positions they already used.
                let visible = if self.lent && !sp.server_simulated {
                    sp.player.pos
                } else {
                    crate::spawn_protection::targetable_pos(sp)
                };
                let target = if crate::places::boons::recently_struck_hostile(self.tick_counter, sp.struck_hostile_tick) {
                    visible
                } else {
                    crate::places::boons::targetable_pos(&self.world.places, self.world.pace, visible)
                };
                (visible, target)
            })
            .unzip()
    }

    /// D4 slice 3 — whom Satoshi walks to when summoned: a lent world's
    /// first local player (slot 0, the host); nobody on a world the server
    /// owns.
    fn summon_anchor(&self) -> Option<Vec3> {
        self.players
            .first()
            .filter(|sp| self.lent && !sp.server_simulated && sp.connected)
            .map(|sp| sp.player.pos)
    }

    /// D4 slice 3 — deliver what one mob phase did (`sim_mobs::SimEvent`):
    /// a hit on a joiner lands on its server body now
    /// ([`Self::land_hit_on_joiner`]); a baby's joiner credit becomes a
    /// `Bred` event for each feeder ([`Self::queue_bred_event`]); a cell a
    /// mob changed is a block change every client hears of (and, through
    /// `take_lent_changes`, the host remeshes). On a lent world everything
    /// for its local players — their hits, every birth (its toast; the
    /// challenge only if theirs), alarms, seats — goes to the outbox for the
    /// host client; elsewhere a local slot's share is dropped (an owning
    /// `--no-lend` server's local slots are shadows of a client that runs
    /// its own copy).
    fn route_mob_events(&mut self, events: crate::sim_mobs::SimEvents) {
        use crate::sim_mobs::SimEvent;
        let mut events = events;
        for event in events.take() {
            match event {
                SimEvent::Hit { slot, damage, cause, knock, from } => {
                    if self.players.get(slot).is_some_and(|sp| sp.server_simulated) {
                        self.land_hit_on_joiner(slot, damage, cause, knock, Some(from));
                    } else if self.lent {
                        self.sim_events.push(SimEvent::Hit { slot, damage, cause, knock, from });
                    }
                }
                SimEvent::BabyBorn(mut baby) => {
                    for (slot, generation) in std::mem::take(&mut baby.joiners).into_iter().flatten() {
                        self.queue_bred_event(slot, generation, baby.kind);
                    }
                    if self.lent {
                        self.sim_events.push(SimEvent::BabyBorn(baby));
                    }
                }
                SimEvent::CellChanged { x, y, z, block } => {
                    let meta = self.world.meta_at(x, y, z);
                    self.pending_block_changes.push(crate::protocol::BlockChange::with_meta(x, y, z, block, meta));
                }
                other @ (SimEvent::ParrotAlarm { .. } | SimEvent::Departed { .. } | SimEvent::Seat(_) | SimEvent::HostileContacts { .. } | SimEvent::Deaths(_) | SimEvent::Machines(_) | SimEvent::GateEntered { .. }) => {
                    if self.lent {
                        self.sim_events.push(other);
                    }
                }
            }
        }
    }

    /// MP-D2a — the hits the world lands on every joiner's (server-simulated)
    /// body: hostile melee contact (`combat::hostile_melee_tick`, unless the
    /// difficulty keeps hostiles from attacking) and lava / fire contact
    /// (`survival::contact_hazard`), each soaked by the armour points the
    /// joiner's input reports. Flying modes are immune, as on the client;
    /// the dead and the absent are skipped. A lethal hit leaves the
    /// `just_died` one-shot for `HostedServer` to turn into a
    /// `PlayerEventType::Died`. Local slots are their client's own.
    fn tick_player_hazards(&mut self) {
        // D4 slice 3 — a lent world's local bodies: their client lands the
        // hostile contacts on its own `PlayerSlot` (its rules: creative,
        // difficulty, armour, i-frames, wear, the pets' revenge), found here,
        // after this tick's mob physics, as its own tick found them after its
        // physics.
        if self.lent {
            for (slot, sp) in self.players.iter().enumerate() {
                if sp.server_simulated || !sp.connected
                    || crate::places::boons::protects_body(&self.world.places, self.world.pace, sp.player.pos, self.tick_counter, sp.struck_hostile_tick)
                {
                    continue;
                }
                let contacts = crate::combat::hostiles_in_reach(&self.ecs, sp.player.pos, slot);
                if !contacts.is_empty() {
                    self.sim_events.push(crate::sim_mobs::SimEvent::HostileContacts { slot, contacts });
                }
            }
        }
        if self.play_mode.flies() {
            return;
        }
        let hostiles_attack = self.difficulty.rules().hostiles_attack;
        for (slot, sp) in self.players.iter_mut().enumerate() {
            if !sp.server_simulated || !sp.is_present_and_alive() {
                continue;
            }
            // MP-D2b — every hit that lands wears the joiner's armour once
            // (reported as `ArmourWorn`), the single-player rule
            // (`combat::tick_mob_attacks`, `take_damage_with_armour_from`).
            if hostiles_attack && !crate::spawn_protection::shielded(sp)
                && !crate::places::boons::protects_body(&self.world.places, self.world.pace, sp.player.pos, self.tick_counter, sp.struck_hostile_tick)
            {
                let pos = sp.player.pos;
                let mut shield = sp.shield_ctx();
                let landed = crate::combat::hostile_melee_tick(
                    &self.ecs,
                    slot,
                    pos,
                    &mut sp.player.velocity,
                    &mut sp.combat,
                    sp.armour_points,
                    self.difficulty,
                    &mut shield,
                );
                sp.settle_shield(shield);
                sp.armour_wear_hits = sp.armour_wear_hits.saturating_add(landed.len() as u8);
            }
            if let Some((raw, cause)) = crate::survival::contact_hazard(
                &self.world,
                sp.player.pos,
                self.tick_counter,
                self.play_mode,
            ) {
                let damage = crate::armour::damage_after_armour(raw, sp.armour_points);
                if sp.combat.take_damage_from(damage, cause) {
                    sp.armour_wear_hits = sp.armour_wear_hits.saturating_add(1);
                }
            }
        }
    }

    /// MP-D2b — a hit the world deals a joiner's body from outside this
    /// tick's own hazard pass: a species attack (bee sting, goat charge,
    /// shark bite) that a lent world's host client runs, a Nostrich's
    /// kick-back. `raw` damage, soaked by the armour the joiner reports and
    /// wearing it once if it lands (reported as `ArmourWorn`); `knock` added
    /// to the body's velocity. A lethal hit leaves the `just_died` one-shot
    /// for `HostedServer` to send as `DiedOf`, naming `cause`. Nothing for a
    /// local slot (its own client lands its hits), the dead or the absent, or
    /// in a flying mode. Returns whether the hit landed.
    pub fn land_hit_on_joiner(
        &mut self,
        slot: usize,
        raw: f32,
        cause: crate::survival::DamageCause,
        knock: Vec3,
        from: Option<Vec3>,
    ) -> bool {
        if self.play_mode.flies() {
            return false;
        }
        let Some(sp) = self.players.get_mut(slot) else {
            return false;
        };
        if !sp.server_simulated || !sp.is_present_and_alive() {
            return false;
        }
        if crate::places::boons::hostile_cause(cause)
            && (crate::spawn_protection::shielded(sp)
                || crate::places::boons::protects_body(&self.world.places, self.world.pace, sp.player.pos, self.tick_counter, sp.struck_hostile_tick))
        {
            return false;
        }
        // Off-hand release (slice 5) — a raised shield stops a hit that comes
        // from its front half: no damage, no knockback, no armour wear. A hit
        // with no attacker position (the Nostrich's kick-back, the player's own
        // swing) is never blocked.
        if let Some(from) = from {
            let mut shield = sp.shield_ctx();
            let blocked = sp.combat.shield_blocks(&mut shield, from, raw);
            sp.settle_shield(shield);
            if blocked {
                return false;
            }
        }
        let damage = crate::armour::damage_after_armour(raw, sp.armour_points);
        let landed = sp.combat.take_damage_from(damage, cause);
        if landed {
            sp.armour_wear_hits = sp.armour_wear_hits.saturating_add(1);
            sp.player.velocity += knock;
        }
        landed
    }

    pub(crate) fn record_joiner_hostile_strike(&mut self, attacker: crate::combat::Attacker) {
        if let crate::combat::Attacker::Remote { slot, generation } = attacker
            && self.is_joiner_of_gen(slot, generation)
        {
            self.players[slot].struck_hostile_tick = Some(self.tick_counter);
        }
    }

    /// Tier 3 S9-7 / S9-9 — the bodies the Raise reads: every player in the world by slot, a joiner with the attach
    /// generation of the connection holding the slot (a joined hold is bound to that visit).
    pub fn works_bodies(&self) -> Vec<crate::works::raise::SeatBody> {
        self.players
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.is_in_world())
            .map(|(seat, sp)| crate::works::raise::SeatBody {
                seat,
                feet: sp.player.pos,
                alive: sp.is_present_and_alive(),
                joined: sp.server_simulated.then_some(sp.attach_gen),
            })
            .collect()
    }

    /// Is `slot` held by the joiner connection of generation `generation` — the one
    /// a stamp names (review D2b MEDIUM-1)? A slot released and re-attached
    /// since holds another generation; a local slot is never a joiner.
    pub fn is_joiner_of_gen(&self, slot: usize, generation: u32) -> bool {
        self.players.get(slot).is_some_and(|sp| sp.server_simulated && sp.attach_gen == generation)
    }

    /// The living joiners' bodies, for a death sweep's nearest-player
    /// fallback (`combat::attribute_kill`, review D2b LOW-5).
    pub fn joiner_bodies(&self) -> Vec<crate::combat::JoinerBody> {
        self.players
            .iter()
            .enumerate()
            .filter(|(_, sp)| sp.server_simulated && sp.is_present_and_alive())
            .map(|(slot, sp)| crate::combat::JoinerBody {
                slot,
                generation: sp.attach_gen,
                pos: sp.player.pos,
            })
            .collect()
    }

    /// Review D2b MEDIUM-1 — forget what each joiner released since the last
    /// tick stamped on the world's mobs, so a later joiner given its slot
    /// inherits none of it: its hits become `Attacker::Departed` (the kill
    /// credits nobody and no bee chases it), its feeds likewise
    /// (`breeding::InLove::fed_by`), and a Bear, Hyena or bee it provoked
    /// calms down (they keep the slot itself). (A goat's charge needs no
    /// reset: it lands only on a body still within reach of the goat.) Run at
    /// the top of [`Self::tick`]: on
    /// a lending host that is inside the window, on the host's real ECS.
    pub fn forget_released_joiners(&mut self) {
        let released = std::mem::take(&mut self.released_joiners);
        Self::forget_released_in(&mut self.ecs, &released);
        // S9 merge review (major 1) — and its Raise holds go: no departed lease fills the cap of eight.
        crate::works::raise::release_departed(&mut self.world, &released);
    }

    /// The early lent death boundary borrows the actual ECS before the full
    /// lend window, so departures must be forgotten there too.
    pub(crate) fn forget_released_in(ecs: &mut hecs::World, released: &[(usize, u32)]) {
        use crate::combat::{Attacker, LastAttacker};
        if released.is_empty() {
            return;
        }
        let gone = |a: Attacker| {
            matches!(a, Attacker::Remote { slot, generation } if released.contains(&(slot, generation)))
        };
        for (_, la) in ecs.query_mut::<&mut LastAttacker>() {
            if gone(la.0) {
                la.0 = Attacker::Departed;
            }
        }
        for (_, love) in ecs.query_mut::<&mut crate::breeding::InLove>() {
            if love.fed_by.is_some_and(gone) {
                love.fed_by = Some(Attacker::Departed);
            }
        }
        // C3c-2 — a departed joiner's shots still in flight credit nobody.
        for (_, shot) in ecs.query_mut::<&mut crate::entity::ProjectileEntity>() {
            if let Some(shooter) = shot.owner.as_mut()
                && gone(shooter.who)
            {
                shooter.who = Attacker::Departed;
            }
        }
        let slot_gone = |pidx: usize| released.iter().any(|&(s, _)| s == pidx);
        for (_, bear) in ecs.query_mut::<&mut crate::bear_ai::BearData>() {
            if let crate::bear_ai::BearAiState::Aggro { attacker_pidx, .. } = bear.state
                && slot_gone(attacker_pidx)
            {
                bear.state = crate::bear_ai::BearAiState::Wander;
            }
        }
        for (_, hyena) in ecs.query_mut::<&mut crate::hyena_ai::HyenaData>() {
            if let crate::hyena_ai::HyenaAiState::Aggro { attacker_pidx, .. } = hyena.state
                && slot_gone(attacker_pidx)
            {
                hyena.state = crate::hyena_ai::HyenaAiState::Lazy;
            }
        }
        // An angry bee keeps its target's slot too, and stings whoever holds
        // it when its window closes, at any distance: it calms down.
        for (_, bee) in ecs.query_mut::<&mut crate::bee_ai::BeeData>() {
            if let crate::bee_ai::BeeAiState::Sting { target_id, .. } = bee.state
                && slot_gone(target_id as usize)
            {
                bee.state = crate::bee_ai::BeeAiState::Idle;
            }
        }
    }

    /// MP-D2b — credit joiner `slot` (connection generation `generation`) with
    /// killing a `kind` at `pos`: a `KillEvent` to that joiner alone after
    /// the tick (`tamed`: the victim was somebody's pet, which spares the
    /// killer the Nostrich's Vow; `nearest`: credited as the nearest living
    /// player, no player's hit). A slot that isn't a joiner, or is held by
    /// another connection than the one that earned the kill (review D2b
    /// MEDIUM-1), is ignored.
    #[cfg(test)]
    pub fn queue_kill_event(
        &mut self,
        slot: usize,
        generation: u32,
        kind: crate::mob::MobType,
        pos: Vec3,
        tamed: bool,
        nearest: bool,
    ) {
        let location = DeathLocation::from_world(&self.world, pos);
        self.queue_kill_event_at(slot, generation, kind, location, tamed, nearest);
    }

    pub(crate) fn queue_kill_event_at(
        &mut self,
        slot: usize,
        generation: u32,
        kind: crate::mob::MobType,
        location: DeathLocation,
        tamed: bool,
        nearest: bool,
    ) {
        if !self.is_joiner_of_gen(slot, generation) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.credit_personal_kill_in_village(slot, kind, location.village);
        let pos = location.position;
        let sp = &mut self.players[slot];
        // The wire effect also creates a Vow on the real client. That state
        // is outside the common record, even after an exact common ACK.
        if kind == crate::mob::MobType::Nostrich && !tamed {
            sp.progression_tracked = false;
        }
        sp.progression_credits = sp.progression_credits.saturating_add(1);
        self.pending_kill_events.push((
            slot,
            crate::protocol::KillEventPacket {
                victim: crate::entity_broadcast::wire_kind_for(kind),
                reason: if nearest {
                    crate::protocol::kill_reason::NEAREST
                } else {
                    crate::protocol::kill_reason::LAST_HIT
                },
                x: pos.x,
                y: pos.y,
                z: pos.z,
                victim_flags: if tamed { crate::protocol::entity_flags::TAMED } else { 0 },
            },
            generation,
        ));
    }

    /// Review D2b B2 — a `offspring` baby was born to an animal joiner `slot`
    /// (generation `generation`) fed: `PlayerEventType::Bred` to that joiner alone
    /// after the tick. Ignored like [`Self::queue_kill_event`].
    pub fn queue_bred_event(&mut self, slot: usize, generation: u32, offspring: crate::mob::MobType) {
        if !self.is_joiner_of_gen(slot, generation) {
            return;
        }
        self.pending_bred_events.push((slot, crate::entity_broadcast::wire_kind_for(offspring)));
    }

    /// A server-simulated player's client reports it died (MP-A3): its input
    /// carries zero health — starvation on Hard, anything its own sim ran. The
    /// server takes the death (only ever downward: a report of health coming
    /// BACK is never believed — only `respawn_player` revives). The
    /// `just_died` one-shot is consumed for a plain report. The hosted
    /// server's once-per-death inventory hook uses `death_handled` instead
    /// and sends one DiedOf and InventorySync for every death. The client
    /// ignores an old-life echo while Respawn is unanswered.
    ///
    /// One exception (review D2a HIGH-2): when the health changes this
    /// client reported earlier, still queued behind this report, would
    /// themselves take the body to zero, the death is theirs — a body
    /// reported at zero by `health_delta` — and goes through the one death
    /// path that tells the joiner: `just_died` stays and `Died` is sent.
    /// This report runs at receive time, ahead of those queued inputs, so
    /// without the check it would swallow the `Died` they owe. Returns
    /// whether this was a new death.
    pub fn report_player_death(&mut self, idx: usize) -> bool {
        let Some(sp) = self.players.get_mut(idx) else {
            return false;
        };
        if !sp.server_simulated || sp.combat.dead || self.play_mode.is_creative() {
            return false;
        }
        let queued_change: f32 = sp
            .pending_intent
            .iter()
            .chain(sp.intent_queue.iter())
            .map(|q| q.health_delta)
            .sum();
        let killed_by_reported_changes = sp.combat.health + queued_change <= 0.0;
        sp.combat.die(crate::survival::DamageCause::Generic);
        sp.capture_hearth_death(&self.world, self.tick_counter);
        if !killed_by_reported_changes {
            sp.combat.just_died = false;
        }
        sp.dead_ticks = 0;
        sp.pending_intent = None;
        sp.intent_queue.clear();
        true
    }

    /// The player chose Respawn (MP-A3, `PacketType::Respawn`). If the server
    /// holds them dead: full health, hunger and breath, standing in their
    /// spawn point's ground (`spawn_safety::safe_respawn_point`), at rest, no fall in
    /// progress and no stale moves queued. Returns where they now stand, or
    /// `None` (and changes nothing) for a living player — otherwise Respawn
    /// would be a free teleport home — and for one dead for fewer than
    /// [`MIN_DEAD_TICKS_BEFORE_RESPAWN`] ticks, which stops a client that
    /// reports zero health and asks at once from teleporting home at full
    /// health (its own resend covers an honest quick click). `may_load`: whether
    /// the rule may load the columns it reads (see the body).
    pub fn respawn_player(&mut self, idx: usize, may_load: bool) -> Option<Vec3> {
        let sp = self.players.get(idx)?;
        if !sp.combat.dead || sp.dead_ticks < MIN_DEAD_TICKS_BEFORE_RESPAWN {
            return None;
        }
        // The one respawn rule (`spawn_safety::safe_respawn_point`), shared
        // with the single-player respawn: on dry ground, loading what it reads
        // when `may_load`. The caller says so (`HostedServer` knows how this
        // server holds its world): an owning server loads; a lending host's
        // columns are its client's streamer's, and the server's own world
        // outside the lend window is an empty placeholder to generate nothing into.
        let asked = sp.spawn_pos;
        let hearth = sp.hearth_return.and_then(|choice| choice.cell(&self.world));
        let mut ctx = crate::spawn_safety::ServerRespawn { server: self, may_load };
        let hearth_spawn = if let Some(cell) = hearth {
            if !may_load && !crate::spawn_safety::hearth_columns(cell)
                .all(|col| ctx.server.loaded_columns.contains(&col))
            {
                return None;
            }
            crate::spawn_safety::hearth_respawn_point(&mut ctx, cell)
        } else {
            None
        };
        let spawn = if let Some(at) = hearth_spawn {
            at
        } else {
            // The old bed column gate still applies to a lent bed fallback.
            if !may_load && !ctx.server.loaded_columns.contains(&crate::chunk_stream::column_of(asked)) {
                return None;
            }
            crate::spawn_safety::safe_respawn_point(&mut ctx, asked)
        };
        let column = crate::chunk_stream::column_of(spawn);
        if may_load {
            let limit = crate::commands::builtins::tp::MAX_COORD;
            if spawn.is_finite() && spawn.abs().max_element() <= limit {
                self.ensure_column_loaded(column.0, column.1);
            }
        } else if !self.loaded_columns.contains(&column) {
            return None;
        }
        let sp = &mut self.players[idx];
        sp.hearth_return = None;
        sp.hearth_death_kept = None;
        if hearth_spawn.is_some() {
            sp.last_hearth_return_tick = Some(self.tick_counter);
        }
        // MP-D2c-1 — a respawn never keeps a seat (its death already ended
        // the ride, `end_dead_riders`; this is the backstop): the follow
        // must not pin the body back to the mount.
        if let Some(mount) = sp.riding.take() {
            crate::riding::unmount(&mut self.ecs, mount, &mut sp.ride);
        }
        sp.combat.respawn();
        crate::spawn_protection::arm(sp);
        sp.death_handled = false;
        sp.combat.just_died = false;
        sp.dead_ticks = 0;
        sp.player.pos = spawn;
        sp.player.velocity = Vec3::ZERO;
        sp.player.reset_fall();
        sp.pending_intent = None;
        sp.intent_queue.clear();
        // Tier 3 S8g-2 (plan §3.2) — the respawn (or hearth return) is a body transition, and the
        // next death fences again.
        sp.death_fenced = false;
        sp.fence_body();
        Some(spawn)
    }

    /// Load the column `(cx, cz)` — terrain, light, its fluid sources and
    /// fires — unless it is already loaded: `initial_load`'s generate-missing
    /// step, for a column needed after load (a joiner's spawn, the world
    /// spawn's 3x3, a LAN host's refill). The shared terrain step of the
    /// column streamers (`chunk_stream::ColumnSims::load_terrain`), so it
    /// restores an evicted column from the store rather than generating over
    /// it (Spec 02 §7.5).
    pub(crate) fn ensure_column_loaded(&mut self, cx: i32, cz: i32) {
        if self.loaded_columns.contains(&(cx, cz)) {
            return;
        }
        self.column_sims().load_terrain(cx, cz);
    }

    /// Save the world (all players' state).
    /// BRIDGE: ServerPlayer doesn't match PlayerSlot — save uses raw fields.
    /// When GameServer becomes truly authoritative, unify the save path.
    /// Native-only for now; the WASM single-player path still autosaves
    /// through the client's `web_save` module (IndexedDB). Once
    /// single-player routes through HostedServer on WASM we'll add a WASM
    /// branch here.
    /// Returns whether the save landed.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self) -> bool {
        let saved = self.try_save();
        self.report_save(&saved);
        saved.is_ok()
    }

    /// Log how a save went, whichever thread wrote it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn report_save(&self, saved: &Result<(), String>) {
        match saved {
            Ok(()) => {
                if self.too_big_logged.take().is_some() {
                    log::warn!("World '{}' fits again and saved; the save guard has stopped refusing it", self.world_name);
                }
                log::info!("Server saved world '{}'", self.world_name)
            }
            Err(e) if e.starts_with(crate::save_format::TOO_BIG_TO_SAVE) => {
                let now = std::time::Instant::now();
                if self.too_big_logged.get().is_none_or(|at| now.duration_since(at) >= TOO_BIG_LOG_EVERY) {
                    self.too_big_logged.set(Some(now));
                    log::error!(
                        "Server save of world '{}' REFUSED. {e}. Keep the server running. Preserve the last complete backup. \
                         Reverse recent additions only if safe. Every autosave retries. This warning repeats every {} minutes.",
                        self.world_name,
                        TOO_BIG_LOG_EVERY.as_secs() / 60
                    );
                }
            }
            Err(e) => log::error!("Server save of world '{}' FAILED: {e}", self.world_name),
        }
    }

    /// [`save`](Self::save), reporting failure instead of only logging it.
    ///
    /// First saves stage a complete set of chunks. Later saves use the same
    /// undo journal as the client, including removed sections. Joiners stage
    /// before any live file changes. The console exhibit list is best effort.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn try_save(&self) -> Result<(), String> {
        self.try_save_selected(self.selected_local_personal.as_ref())
    }

    /// A role cut explicitly selects remote authority; routine saves retain
    /// the unclaimed selected local record instead of saving a player shadow.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn try_save_selected(&self, local_personal: Option<&crate::personal_value::LocalPersonalSave>) -> Result<(), String> {
        self.try_save_returning(local_personal).map(|_| ())
    }

    /// [`Self::try_save_selected`], handing back the bytes of the `world.dat` it committed
    /// and the joiners' records it published, which the authority's persist builds its
    /// record set from instead of encoding them again.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn try_save_returning(&self, local_personal: Option<&crate::personal_value::LocalPersonalSave>) -> Result<(Vec<u8>, Vec<crate::joiner_stage::Row>), String> {
        self.try_save_sorted(local_personal).map_err(String::from)
    }

    /// [`Self::try_save`], `Err` only when the world on disk is as it was: a save that committed and then failed to
    /// publish or sync still holds whatever the caller asked to have saved ([`crate::save_failure::SaveFailure`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn save_landed(&self) -> Result<(), String> {
        crate::save_failure::SaveFailure::landed(self.try_save_sorted(self.selected_local_personal.as_ref()))
    }

    /// Everything a save does before it writes: the refusals, the record and its size
    /// guard, finishing an earlier save, then the joiners' records.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ready_save(&self, local_personal: Option<&crate::personal_value::LocalPersonalSave>) -> Result<ReadySave, String> {
        self.guard_gameplay_preparation_write(local_personal)?;
        let dir = crate::save::world_dir(&self.world_name);
        // A world saved by a newer build is never written (Spec 02 §8.4) — checked
        // before the first chunk, since chunks are written before `world.dat`.
        crate::save::refuse_write_over_newer_save(&dir)?;
        let saved_mobs = crate::save::tamed_mobs_to_saved(&self.ecs)?;
        // The save guard (Spec 02 §8.4, the save guard): a world.dat too big for this server's own
        // opener is refused before anything is touched, a first save's publish included.
        // The length here; the decode half runs once, in the writer (`write_first_save` or
        // `save_transaction::write`), on the save thread for a background save.
        let encoded = self.encode_world_dat(local_personal, saved_mobs)?;
        crate::save_format::check_world_dat_len(&encoded)?;
        // A committed first save cut short is published after death preflight.
        crate::save::finish_staged_first_save(&dir)?;
        self.settle_joiner_stage()?;
        let first_save = crate::save::is_first_save(&dir);

        // A joiner whose record can't be saved refuses the world save, before
        // anything is touched. The others stage below (Spec 02 §8.2.1).
        let joiner_rows = self.joiner_rows()?;
        Ok(ReadySave { dir, encoded, first_save, joiner_rows })
    }

    /// The save itself. An error says whether this save's `world.dat` committed.
    /// One being written by a thread of its own is waited for first, so this one
    /// knows every file that one wrote.
    #[cfg(not(target_arch = "wasm32"))]
    fn try_save_sorted(&self, local_personal: Option<&crate::personal_value::LocalPersonalSave>) -> Result<(Vec<u8>, Vec<crate::joiner_stage::Row>), crate::save_failure::SaveFailure> {
        self.finish_background_save();
        let ReadySave { dir, encoded, first_save, joiner_rows } = self.ready_save(local_personal)?;
        let mut stage = |bytes: &[u8]| {
            if joiner_rows.is_empty() { Ok(()) } else { crate::joiner_stage::stage(&dir, &joiner_rows, bytes) }
        };
        if first_save {
            // With no live generation to replace, stage before preparing chunks.
            stage(&encoded)?;
        }
        let committed = self.commit_world_files(&dir, &encoded, first_save, &mut stage);
        // Whichever way that went, the disk says whether this save's world.dat
        // committed, and so whether its sidecars publish or drop.
        let published = self.settle_joiner_stage();
        self.note_stored();
        if let Err(why) = committed.and(published) {
            return Err(crate::save_failure::SaveFailure::sorted(&dir, |held| held == encoded, why));
        }
        self.joiners_published();
        self.note_headroom(encoded.len() as u64);
        Ok((encoded, joiner_rows))
    }

    /// A persist binds what the disk holds after a save, however the meta came to change.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn note_stored(&self) {
        self.stored_records.note_meta(&self.world_name);
        self.stored_records.note_world_dat(&self.world_name);
        self.stored_records.note_handover(&self.world_name);
    }

    /// Warn once as a world comes near the most that can be saved.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn note_headroom(&self, bytes: u64) {
        let notice = crate::save_headroom::Notice::committed(bytes, crate::save_headroom::limit());
        if !self.near_limit_logged.replace(notice.is_some()) && let Some(notice) = notice {
            log::warn!("World '{}' saved. {} Keep a private backup of the whole world.", self.world_name, notice.message());
        }
    }

    /// `world.dat`'s bytes: the whole `WorldSave` this server would write, encoded. Pure: it
    /// reads this server and touches no file, so a save and the authority's record set
    /// (`authority_checkpoint::record_set`) make their bytes by this one function.
    /// `saved_mobs` is `save::tamed_mobs_to_saved`, which a save takes first for its
    /// refusal while a death is pending.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn encode_world_dat(
        &self,
        local_personal: Option<&crate::personal_value::LocalPersonalSave>,
        saved_mobs: Vec<crate::save::SavedTamedPet>,
    ) -> Result<Vec<u8>, String> {
        let player_saves: Vec<crate::save::PlayerSaveData> = self.players.iter().filter(|sp| !sp.server_simulated).map(|sp| {
            crate::save::PlayerSaveData {
                x: sp.player.pos.x,
                y: sp.player.pos.y,
                z: sp.player.pos.z,
                yaw: 0.0,
                pitch: 0.0,
                health: sp.combat.health,
                hotbar_slot: sp.hotbar_slot,
                inventory: crate::save::serialize_inventory_raw(&sp.inventory),
                // The server now tracks a bed spawn (`ServerPlayer::spawn_pos`,
                // set by `item_actions::serve_sleep`, C2a), but saving it
                // waits for the per-npub sidecar (Spec 05 §6.4.1): it is
                // per connection until then, so no spawn_pos is saved.
                spawn_pos: None,
                hunger: sp.combat.hunger,
                // Server-side ServerPlayer doesn't carry reputation either
                // (it's a PlayerSlot field on the client). Same BRIDGE; the
                // server-authoritative path will own this when the duplication
                // collapses.
                reputation: vec![],
                // Server-side ServerPlayer doesn't track pets either (same
                // BRIDGE — mob save isn't wired); persist empty for now.
                tamed_pets: vec![],
                // Server-side ServerPlayer doesn't track armour either
                // (same BRIDGE — armour lives on PlayerSlot on the
                // client). Persist empty until the duplication is collapsed.
                armour_slots: [None, None, None, None],
                // Server-side ServerPlayer also doesn't track kill_counter
                // or bounties_claimed — same BRIDGE. Persist empty.
                kill_counter: vec![],
                bounties_claimed: vec![],
            }
        }).collect();

        // Legacy single-player fields (`player_x/y/z`, health, hotbar, inventory)
        // default when there are no local players — a dedicated server has none,
        // and the `players` Vec is the real source of truth on load. Without this
        // the 0-player save path panics indexing `player_saves[0]` (gap G4).
        let p0_fallback = crate::save::PlayerSaveData {
            x: 0.5,
            y: 80.0,
            z: 0.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            hotbar_slot: 0,
            inventory: Vec::new(),
            spawn_pos: None,
            hunger: 20,
            reputation: vec![],
            tamed_pets: vec![],
            armour_slots: [None, None, None, None],
            kill_counter: vec![],
            bounties_claimed: vec![],
        };
        let p0 = player_saves.first().unwrap_or(&p0_fallback);
        let campfires: Vec<crate::save::SavedCampfire> = self
            .world
            .iter_campfires()
            .map(|((x, y, z), data)| crate::save::SavedCampfire {
                x, y, z, data: data.clone(),
            })
            .collect();
        let furnaces: Vec<crate::save::SavedFurnace> = self
            .world
            .iter_furnaces()
            .map(|((x, y, z), data)| crate::save::SavedFurnace {
                x, y, z, data: data.clone(),
            })
            .collect();
        let vendors: Vec<crate::save::SavedVendor> = self
            .world
            .iter_vendors()
            .map(|((x, y, z), data)| crate::save::SavedVendor {
                x, y, z, data: data.clone(),
            })
            .collect();
        let drying_racks: Vec<crate::save::SavedDryingRack> = self
            .world
            .drying_racks
            .iter()
            .map(|(&(x, y, z), data)| crate::save::SavedDryingRack {
                x, y, z, data: data.clone(),
            })
            .collect();
        let hives: Vec<crate::save::SavedHive> = self
            .world
            .iter_hives()
            .map(|((x, y, z), data)| crate::save::SavedHive {
                x, y, z, data: *data,
            })
            .collect();
        let dispensers: Vec<crate::save::SavedDispenser> = self
            .world
            .iter_dispensers()
            .map(|((x, y, z), d)| crate::save::SavedDispenser { x, y, z, data: d.clone() })
            .collect();
        let chests: Vec<crate::save::SavedChest> = self
            .world
            .iter_chests()
            .map(|((x, y, z), data)| crate::save::SavedChest {
                x, y, z, data: data.clone(),
            })
            .collect();
        let tip_jars: Vec<crate::save::SavedTipJar> = self
            .world
            .iter_tip_jars()
            .map(|((x, y, z), data)| crate::save::SavedTipJar {
                x, y, z, data: data.clone(),
            })
            .collect();
        let auctions: Vec<crate::save::SavedAuction> = self
            .world
            .iter_auctions()
            .map(|((x, y, z), data)| crate::save::SavedAuction {
                x, y, z, data: data.clone(),
            })
            .collect();
        // Spec 38 (Blueprint / Cyanotype) — Latent Print block-entities,
        // mirroring the auctions pattern.
        let latent_prints: Vec<crate::save::SavedLatentPrint> = self
            .world
            .iter_latent_prints()
            .map(|((x, y, z), data)| crate::save::SavedLatentPrint {
                x, y, z, data: data.clone(),
            })
            .collect();
        let construction_anchors: Vec<crate::save::SavedConstructionAnchor> = self
            .world
            .construction_anchors
            .iter()
            .map(|(&(x, y, z), data)| crate::save::SavedConstructionAnchor {
                x, y, z, data: crate::plan::anchor_for_save(&self.world, (x, y, z), data),
            })
            .collect();
        let architect_plaques: Vec<crate::save::SavedArchitectPlaque> = self
            .world
            .architect_plaques
            .iter()
            .map(|(&(x, y, z), chain)| crate::save::SavedArchitectPlaque {
                x, y, z, chain: chain.clone(),
            })
            .collect();
        let mut save = crate::save::WorldSave {
            seed: self.seed,
            player_x: p0.x,
            player_y: p0.y,
            player_z: p0.z,
            player_health: p0.health,
            hotbar_slot: p0.hotbar_slot,
            inventory: p0.inventory.clone(),
            players: player_saves,
            campfires,
            furnaces,
            vendors,
            drying_racks,
            hives,
            chests,
            tip_jars,
            auctions,
            latent_prints,
            plots: self.world.plots.clone(),
            market_hubs: self.world.market_hubs.clone(),
            construction_anchors,
            architect_plaques,
            village_anchors: self
                .world
                .village_anchors
                .iter()
                .map(|(&(gx, gz), &anchor)| crate::save::SavedVillageAnchor {
                    grid_x: gx, grid_z: gz, anchor,
                })
                .collect(),
            populated_villages: self.world.populated_villages.iter().copied().collect(),
            village_bells: self.world.village_bells.clone(),
            village_treasuries: self.world.village_treasuries.iter().map(|(&k, &v)| (k, v)).collect(),
            active_raids: self.world.active_raids.clone(),
            raid_scheduler: self.world.raid_scheduler.clone(),
            raid_kills: self
                .world
                .raid_kills
                .iter()
                .map(|(&(vid, pk), &c)| (vid, pk, c))
                .collect(),
            brigand_hideouts: self
                .world
                .brigand_hideouts
                .iter()
                .map(|(&(gx, gz), data)| crate::save::SavedHideout {
                    grid_x: gx, grid_z: gz, data: data.clone(),
                })
                .collect(),
            bounties: self.world.bounties.iter().map(|b| crate::save::SavedBounty {
                id: b.id, template_idx: b.template_idx, issued_tick: b.issued_tick,
            }).collect(),
            bounty_next_id: self.world.bounty_next_id,
            bounty_last_refresh_tick: self.world.bounty_last_refresh_tick,
            face_overlays: crate::save::face_overlays_to_saved(&self.world),
            face_blueprints: crate::save::face_blueprints_to_saved(&self.world),
            face_blueprint_blanks: crate::save::face_blueprint_blanks_to_saved(&self.world),
            workshop: self.world.workshop.clone(),
            // Rail freight Phase 1 — snapshot carts from THIS server's ECS (the
            // same one `cart::tick_carts` advances) so a saved cart resumes its
            // exact in-flight state on reload.
            carts: crate::save::carts_to_saved(&self.ecs),
            // Animals Wave 2 — persist tamed pets from this server's ECS.
            saved_mobs,
            // Satoshi onboarding — per-world guide state.
            satoshi: self.world.satoshi.clone(),
            dispensers,
            graves: self
                .world
                .iter_graves()
                .map(|((x, y, z), data)| crate::save::SavedGrave { x, y, z, data: data.clone() })
                .collect(),
            waypoints: self.world.waypoints.clone(),
            // Spec 48 (Electricity) — persist per-block meta + power-device state
            // from THIS server's world so circuits survive a server save/reload.
            block_meta: self
                .world
                .block_meta
                .iter()
                .map(|(&(x, y, z), &m)| (x, y, z, m))
                .collect(),
            crop_clocks: self
                .world
                .crop_clocks
                .iter()
                .map(|(&(x, y, z), &clock)| (x, y, z, clock.byte()))
                .collect(),
            power_devices: self
                .world
                .iter_power_devices()
                .map(|((x, y, z), data)| crate::save::SavedPowerDevice {
                    x,
                    y,
                    z,
                    data: data.clone(),
                })
                .collect(),
            signs: self
                .world
                .iter_signs()
                .map(|((x, y, z), data)| crate::save::SavedSign {
                    x,
                    y,
                    z,
                    data: data.clone(),
                })
                .collect(),
            item_frames: self
                .world
                .iter_item_frames()
                .map(|((x, y, z), data)| crate::save::SavedItemFrame {
                    x,
                    y,
                    z,
                    data: data.clone(),
                })
                .collect(),
            // Locked inventory slots are a client-side UI nicety; the dedicated
            // server has no single "player 0" UI state to persist.
            locked_slots: Vec::new(),
            hostile_acts: self.world.hostile_acts.acts().to_vec(),
            rigs: self.world.rigs.clone(),
            // #19 — index-aligned clip side table (see `WorldSave.rig_clips`).
            rig_clips: self.world.rigs.iter().map(|r| r.clip).collect(),
            local_personal: local_personal.cloned(),
            quest_world: crate::quest_npcs::capture(self.world.quest_scope, &self.ecs)?,
            worldgen_version: Some(self.world.generator.version()),
            authority_clock: Some(self.saved_clock()),
            block_authors: self.world.authors.to_saved(),
            region_use: self.world.use_record.to_saved(),
            plan_builds: self.world.plan_builds.to_saved(),
            plot_succession: self.world.plot_succession.to_saved(),
            site_boards: crate::site_board::to_saved(&self.world.site_boards),
            weather_clear_until: self.saved_clock().clear_hold_for_save(),
            player_offhands: None,
            places: crate::places_save::capture(&self.world),
            plan_keep: crate::plan_keep_save::capture(&self.world),
            plan_makers: crate::plan_tables::capture_makers(&self.world),
            plan_marks: crate::plan_tables::capture_marks(&self.world),
            gates: crate::gates::capture(&self.world),
            works: crate::works::save::capture(&self.world),
            sign_writers: crate::save::capture_sign_writers(&self.world),
            library_shelves: crate::works::library_shelf::save::capture(&self.world),
            exhibits: self.world.exhibits.clone(),
            composters: self
                .world
                .iter_composters()
                .map(|((x, y, z), data)| crate::save::SavedComposter { x, y, z, data: data.clone() })
                .collect(),
        };

        save.sort_unordered_rows();
        crate::save_format::encode_world_save(&save)
    }

    /// The chunks, then `world.dat`, then the exhibits file; see [`Self::try_save`].
    #[cfg(not(target_arch = "wasm32"))]
    fn commit_world_files(
        &self, dir: &std::path::Path, encoded: &[u8], first_save: bool, before_commit: &mut crate::save::BeforeCommit<'_>,
    ) -> Result<(), String> {
        if first_save {
            crate::save::write_first_save(
                dir, &self.world, encoded, crate::save::AtCommit::KeepAutosave, crate::save::ChunksToWrite::EveryHeldChunk,
            )?;
        } else {
            crate::save_transaction::write(
                dir, crate::save_transaction::Target::Dedicated, &self.world, encoded, None, before_commit,
            )?;
        }

        write_exhibits(dir, &self.world);
        Ok(())
    }
}

/// The exhibits file beside a server's `world.dat`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_exhibits(dir: &std::path::Path, world: &World) {
    // Creator-gallery (Spec 2026-06-19 §9) — write an `exhibits.json` sidecar
    // next to `world.dat` so the Operator Console (which can't decode the
    // bincode `world.dat`) can list the world's placed exhibits. Best-effort.
    let exhibits_path = dir.join("exhibits.json");
    match serde_json::to_vec_pretty(&world.exhibits) {
        Ok(json) => {
            if let Err(e) = crate::save::write_atomic(&exhibits_path, &json) {
                log::warn!("exhibits.json sidecar write failed ({}): {e}", exhibits_path.display());
            }
        }
        Err(e) => log::warn!("exhibits.json sidecar serialise failed ({}): {e}", exhibits_path.display()),
    }
}

/// C3c-2-fix (L1) — the label the use-roll key is derived under. Bump the
/// version to re-key every use roll (never reuse a label for another use).
const USE_SEED_LABEL: &[u8] = b"axenstax/use-seed/v1";

/// C3c-2-fix (L1) — the use-roll key: `HMAC-SHA256(pop_secret,
/// "axenstax/use-seed/v1")`. A sub-key of the Proof-of-Play secret, so the
/// secret itself only ever keys an HMAC (`proof_of_play`'s rolls and this
/// derivation) and never meets a non-cryptographic mixer whose output a
/// client sees part of (a bite's wait, a catch).
pub fn use_seed_key(pop_secret: &[u8; 32]) -> [u8; 32] {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(pop_secret).expect("HMAC accepts any key length");
    mac.update(USE_SEED_LABEL);
    let out = mac.finalize().into_bytes();
    let mut key = [0u8; 32];
    key.copy_from_slice(&out);
    key
}

/// C3c-2-fix (L1) — a use roll's seed under `key` ([`use_seed_key`]): the
/// first 8 bytes, as a little-endian u64, of `HMAC-SHA256(key, salt ‖ tick ‖
/// slot)`, each a little-endian u64. Pinned by a test vector.
pub fn use_seed_from(key: &[u8; 32], salt: u64, tick: u64, slot: u64) -> u64 {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(&salt.to_le_bytes());
    mac.update(&tick.to_le_bytes());
    mac.update(&slot.to_le_bytes());
    let out = mac.finalize().into_bytes();
    let mut first = [0u8; 8];
    first.copy_from_slice(&out[..8]);
    u64::from_le_bytes(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn lending_seats_lure_with_their_own_selection_without_copying_inventory() {
        use crate::{item::{Item, MaterialId}, protocol::ItemRef};
        let mut server = GameServer::new(2, "lures".to_string(), 42);
        let wheat = crate::inventory::item_to_ref(&Item::Material(MaterialId::Wheat));
        let potato = crate::inventory::item_to_ref(&Item::Material(MaterialId::Potato));
        for (seat, selected) in server.players.iter_mut().zip([wheat, potato]) {
            seat.connected = true;
            seat.server_simulated = false;
            seat.local_lure = Some(selected);
        }
        assert_eq!(server.mob_bodies().lure_items, [wheat, potato]);
        server.players[0].local_lure = Some(ItemRef::Empty);
        server.players[1].local_lure = Some(wheat);
        assert_eq!(server.mob_bodies().lure_items, [ItemRef::Empty, wheat]);
        server.players[1].connected = false;
        assert_eq!(server.mob_bodies().lure_items, [ItemRef::Empty; 2]);
    }

    /// S8b review fix 1 — a lending host's own seat keeps its rope in `trusted_rope`
    /// (its body's `player.rope` stays empty on the server), so the bodies the blimp
    /// hook reads must take it from there; a server-simulated body's from its own.
    #[test]
    fn a_host_seats_trusted_rope_is_a_rope_cell_for_the_blimp_hook() {
        let mut server = GameServer::new(2, "w".to_string(), 42);
        let rope = |x| crate::grapple::Rope { cell: glam::IVec3::new(x, 70, 0), face: 0, length: 4.0, taut: false };
        let host = &mut server.players[0];
        host.connected = true;
        host.server_simulated = false;
        host.player.rope = None;
        host.trusted_rope = Some(rope(1));
        let joiner = &mut server.players[1];
        joiner.connected = true;
        joiner.server_simulated = true;
        joiner.player.rope = Some(rope(2));
        joiner.trusted_rope = Some(rope(9));
        let cells = server.mob_bodies().rope_cells;
        assert!(cells.contains(&glam::IVec3::new(1, 70, 0)), "the host's trusted rope counts: {cells:?}");
        assert!(!cells.contains(&glam::IVec3::new(9, 70, 0)), "a joiner's stale trusted rope does not: {cells:?}");
        if server.players[1].is_in_world() {
            assert!(cells.contains(&glam::IVec3::new(2, 70, 0)), "a joiner's own rope counts: {cells:?}");
        }
    }

    /// Terrain T1 review S2: `initial_load` placed a player from a fixed y 80,
    /// inside any terrain solid at 80. It now scans down from the column's top.
    #[test]
    fn a_player_is_placed_on_top_of_terrain_taller_than_80() {
        let mut world = World::new();
        for y in 0..=150 {
            world.set_block(5, y, 5, block::STONE);
        }
        assert_eq!(terrain_stand_y(&world, 5, 5), 151.0, "on top, not inside");
        // Low terrain and a column with nothing keep their old answers.
        world.set_block(9, 40, 9, block::STONE);
        assert_eq!(terrain_stand_y(&world, 9, 9), 41.0);
        assert_eq!(terrain_stand_y(&world, 100, 100), 1.0);
    }

    /// C3c-2-fix (L1) — a use roll's seed is HMAC-SHA256 under a sub-key
    /// derived from the Proof-of-Play secret, never the secret itself in a
    /// non-cryptographic mixer: `k = HMAC-SHA256(pop_secret,
    /// "axenstax/use-seed/v1")`, then `HMAC-SHA256(k, salt ‖ tick ‖ slot)`
    /// (each a little-endian u64), its first 8 bytes as a little-endian u64.
    /// The vector was computed with Python's `hmac` module.
    #[test]
    fn a_use_seed_is_an_hmac_under_a_key_derived_from_the_pop_secret() {
        let secret = [7u8; 32];
        let k = use_seed_key(&secret);
        let hex: String = k.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "76a92b801ada80e383d9e70e7b0738b5548c6c69ac491071c6756f9b56de4e5b");
        assert_eq!(use_seed_from(&k, 0xB17E, 1234, 2), 0x605e_30b5_6604_154b);
        assert_eq!(use_seed_from(&k, 0xF1C7, 0, 0), 0xb856_5b62_9855_c052);
        let mut server = GameServer::new(0, "w".to_string(), 42);
        server.pop_secret = secret;
        server.tick_counter = 1234;
        assert_eq!(server.use_seed(2, 0xB17E), 0x605e_30b5_6604_154b, "the server's roll is the derivation");
        server.pop_secret = [8u8; 32];
        assert_ne!(server.use_seed(2, 0xB17E), 0x605e_30b5_6604_154b, "a new secret is a new key at once");
    }

    /// T0-7 — the dedicated-server save round-trips through tmp + rename and
    /// leaves no `.tmp` behind.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn server_save_is_atomic_and_round_trips() {
        let name = "__test_server_atomic_save_round_trip__";
        let dir = crate::save::world_dir(name);
        let _ = std::fs::remove_dir_all(&dir);

        let mut server = GameServer::new(1, name.to_string(), 42);
        server.world.set_block(3, 64, 5, crate::block::BEDROCK);
        server.try_save().expect("save succeeds");

        assert!(dir.join("world.dat").is_file());
        assert!(dir.join("exhibits.json").is_file());
        assert!(dir.join("chunks/0_4_0.chunk").is_file(), "the edited chunk was written");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .chain(std::fs::read_dir(dir.join("chunks")).unwrap())
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .map(|e| e.path())
            .collect();
        assert!(leftovers.is_empty(), "atomic writes leave no .tmp: {leftovers:?}");

        let mut server2 = GameServer::new(1, name.to_string(), 42);
        server2.initial_load().expect("the saved world loads");
        assert_eq!(server2.world.get_block(3, 64, 5), crate::block::BEDROCK, "block survives save/load");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A single failed write must preserve both sections and the previous world record.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn server_save_rolls_back_every_chunk_on_one_failure() {
        let _g = crate::save::WorldsRootGuard::new("server-atomic-chunk-failure");
        let name = "__test_server_atomic_save_chunk_failure__";
        let dir = crate::save::world_dir(name);
        let _ = std::fs::remove_dir_all(&dir);

        let mut server = GameServer::new(1, name.to_string(), 42);
        server.world.set_block(3, 64, 5, crate::block::BEDROCK);
        server.world.set_block(40, 64, 5, crate::block::BEDROCK); // chunk 2_4_0
        server.try_save().expect("first save succeeds");
        assert!(dir.join("chunks/2_4_0.chunk").is_file(), "second chunk written");

        // Inject a failure without permissions (works as root/CI): a directory
        // where a chunk's tmp file must go makes that write fail.
        std::fs::create_dir_all(dir.join("chunks/0_4_0.chunk.tmp")).unwrap();

        let before = fs_snapshot(&dir);
        fn fs_snapshot(dir: &std::path::Path) -> [Vec<u8>; 3] {
            ["world.dat", "chunks/0_4_0.chunk", "chunks/2_4_0.chunk"].map(|p| std::fs::read(dir.join(p)).unwrap())
        }
        server.world.set_block(3, 64, 5, crate::block::STONE);
        server.world.set_block(40, 64, 5, crate::block::STONE);
        let err = server.try_save().expect_err("a failed chunk write must fail the save");
        assert!(err.contains("0_4_0.chunk"), "error names the chunk path: {err}");
        assert_eq!(fs_snapshot(&dir), before);

        std::fs::create_dir(dir.join("chunks/2_4_0.chunk.tmp")).unwrap();
        assert!(server.try_save().is_err());
        assert_eq!(fs_snapshot(&dir), before);
        for name in ["0_4_0", "2_4_0"] {
            std::fs::remove_dir(dir.join(format!("chunks/{name}.chunk.tmp"))).unwrap();
        }
        server.try_save().unwrap();
        let after = fs_snapshot(&dir);
        assert_ne!(after[1], before[1]);
        assert_ne!(after[2], before[2]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 2026-10-06 — the dedicated server deletes a mined-out chunk's file,
    /// by the client's rule (Spec 02 §8.4): only a chunk this session read from
    /// disk or wrote, now all-air. It never deleted any, so a mined-out chunk
    /// came back after a restart.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn server_save_deletes_a_mined_out_chunk_it_read_or_wrote() {
        let _g = crate::save::WorldsRootGuard::new("server_mined_out");
        let dir = crate::save::world_dir("w");
        let mut server = GameServer::new(0, "w".to_string(), 42);
        server.world.set_block(3, 64, 5, crate::block::BEDROCK); // chunk 0_4_0
        server.world.set_block(40, 64, 5, crate::block::BEDROCK); // chunk 2_4_0
        server.try_save().expect("first save");
        assert!(dir.join("chunks/0_4_0.chunk").is_file());
        assert!(dir.join("chunks/2_4_0.chunk").is_file());

        // A restarted server reads the files back in (the load `initial_load`
        // runs, without its terrain generation), then 0_4_0 is mined out.
        let mut server = GameServer::new(0, "w".to_string(), 42);
        crate::save::load_world("w", &mut server.world).expect("the saved world loads");
        server.world.set_block(3, 64, 5, crate::block::AIR);
        // A chunk this session WROTE, then mined out.
        server.world.set_block(70, 64, 5, crate::block::BEDROCK); // chunk 4_4_0
        server.try_save().expect("save");
        assert!(dir.join("chunks/4_4_0.chunk").is_file());
        server.world.set_block(70, 64, 5, crate::block::AIR);
        // A chunk file this session never read stays: unknown data.
        let unknown = std::fs::read(dir.join("chunks/2_4_0.chunk")).unwrap();
        std::fs::write(dir.join("chunks/9_4_9.chunk"), &unknown).unwrap();
        server.world.set_block(9 * 16 + 1, 64, 9 * 16 + 1, crate::block::STONE);
        server.world.set_block(9 * 16 + 1, 64, 9 * 16 + 1, crate::block::AIR);
        server.try_save().expect("save");

        assert!(!dir.join("chunks/0_4_0.chunk").exists(), "read-in chunk, mined out: deleted");
        assert!(!dir.join("chunks/4_4_0.chunk").exists(), "written chunk, mined out: deleted");
        assert!(dir.join("chunks/2_4_0.chunk").is_file(), "a solid chunk stays");
        assert_eq!(std::fs::read(dir.join("chunks/9_4_9.chunk")).unwrap(), unknown, "unknown: kept");
        let mut back = crate::world::World::new();
        crate::save::load_world("w", &mut back).expect("reloads");
        assert_eq!(back.get_block(3, 64, 5), crate::block::AIR, "no resurrection after a restart");
    }

    /// Phase B1 × the save rules (Spec 02 §7.5 / §8.4) — what the dedicated
    /// streamer's stream-out leaves behind saves right: an evicted, edited
    /// column is written, never deleted; a chunk mined out while evicted is
    /// deleted (read or written this session, and `persist`); and a pristine
    /// column dropped on stream-out never costs its file — not even one this
    /// session wrote, and not when a write of air over the dropped column
    /// conjures an empty chunk there (not `persist`).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn server_save_writes_evicted_columns_and_never_deletes_a_dropped_columns_file() {
        let _g = crate::save::WorldsRootGuard::new("server_evicted_save");
        let dir = crate::save::world_dir("w");
        let chunk_file = |(cx, cy, cz): (i32, i32, i32)| dir.join(format!("chunks/{cx}_{cy}_{cz}.chunk"));
        let mut server = GameServer::new(0, "w".to_string(), 42);
        let (kept, mined, pristine) = ((2, 0), (4, 0), (6, 0));
        for (cx, cz) in [kept, mined, pristine] {
            server.ensure_column_loaded(cx, cz);
        }
        // High in the sky slice (cy 5), where world-gen leaves only air.
        let kept_cell = (kept.0 * 16 + 3, 90, 3);
        let mined_cell = (mined.0 * 16 + 3, 90, 3);
        server.world.set_block(kept_cell.0, kept_cell.1, kept_cell.2, block::GLASS);
        server.world.set_block(mined_cell.0, mined_cell.1, mined_cell.2, block::GLASS);
        server.try_save().expect("first save");
        let mined_key = (mined.0, 5, mined.1);
        assert!(chunk_file((kept.0, 5, kept.1)).is_file());
        assert!(chunk_file(mined_key).is_file());
        let pristine_files: Vec<_> = (0..=MAX_CHUNK_Y)
            .map(|cy| (pristine.0, cy, pristine.1))
            .filter(|k| chunk_file(*k).is_file())
            .map(|k| (k, std::fs::read(chunk_file(k)).unwrap()))
            .collect();
        assert!(!pristine_files.is_empty(), "the first save wrote the pristine column too");

        // Stream all three out, as the dedicated streamer does.
        for (cx, cz) in [kept, mined, pristine] {
            server.column_sims().stream_out(cx, cz);
        }
        assert!(server.world.is_column_evicted(kept.0, kept.1), "edited: kept in the store");
        assert!(server.world.is_column_evicted(mined.0, mined.1), "edited: kept in the store");
        assert!(!server.world.is_column_evicted(pristine.0, pristine.1), "pristine: dropped");
        assert!(!(0..=MAX_CHUNK_Y).any(|cy| server.world.has_chunk(pristine.0, cy, pristine.1)));
        // Mined out while evicted (the write goes through to the store)…
        server.world.set_block(mined_cell.0, mined_cell.1, mined_cell.2, block::AIR);
        // …and air written over the dropped column conjures an empty chunk on
        // top of a file this session wrote.
        let (pk, _) = &pristine_files[0];
        server.world.set_block(pristine.0 * 16 + 1, pk.1 * 16 + 1, pristine.1 * 16 + 1, block::AIR);
        let conjured = server.world.get_chunk(pk.0, pk.1, pk.2).expect("air over a dropped column conjures a chunk");
        assert!(conjured.is_empty() && !conjured.persist(), "empty, and not persist");
        server.try_save().expect("second save");

        assert!(chunk_file((kept.0, 5, kept.1)).is_file(), "an evicted edit is written, never deleted");
        assert!(!chunk_file(mined_key).exists(), "a chunk mined out while evicted is deleted");
        for (k, bytes) in &pristine_files {
            assert_eq!(&std::fs::read(chunk_file(*k)).unwrap(), bytes, "dropped column's file {k:?} kept");
        }
        let mut back = crate::world::World::new();
        crate::save::load_world("w", &mut back).expect("reloads");
        assert_eq!(back.get_block(kept_cell.0, kept_cell.1, kept_cell.2), block::GLASS);
        assert_eq!(back.get_block(mined_cell.0, mined_cell.1, mined_cell.2), block::AIR);
        assert!(back.has_chunk(pk.0, pk.1, pk.2), "the dropped column's chunk loads back");
    }

    /// #8 — `GameServer::new` must seed its `BiomeGenerator` from the seed it is
    /// given, NOT the old hardcoded 42. Without this the LAN-host server
    /// regenerates every world at seed 42 regardless of the world's real seed,
    /// so hosted terrain silently diverges from the (correctly-seeded) client.
    #[test]
    fn game_server_seeds_biome_gen_from_argument() {
        let server = GameServer::new(1, "seed_arg_test".to_string(), 12345);
        assert_eq!(
            server.biome_gen.seed, 12345,
            "GameServer must use the provided seed, not hardcoded 42"
        );
    }

    /// Finding #1 regression — the authoritative server must simulate lava.
    /// Before this fix `GameServer` had no lava system and never ticked it, so a
    /// lava source (world-gen pool or emptied bucket) sat static forever on any
    /// hosted/dedicated world. Drive real `tick()`s and confirm it flows.
    #[test]
    fn game_server_simulates_lava_flow() {
        let mut server = GameServer::new(1, "lava_tick".to_string(), 42);
        // A stone floor with a lava source floating one block above it, placed
        // straight onto the server world (no world-gen needed for the check).
        for x in -3..=3 {
            for z in -3..=3 {
                server.world.set_block(x, 60, z, crate::block::STONE);
            }
        }
        server.world.set_block(0, 64, 0, crate::block::LAVA);
        server.lava.add_source(0, 64, 0);
        assert_eq!(server.world.get_block(0, 63, 0), crate::block::AIR);

        // tick() runs fluids on a 4-tick cadence and lava crawls on top of that,
        // so give it plenty of server ticks.
        for _ in 0..120 {
            server.tick();
        }

        assert_eq!(
            server.world.get_block(0, 63, 0),
            crate::block::LAVA,
            "lava must pour downward under GameServer::tick (was static before)"
        );
    }

    /// The server must not just advance fluids internally — it must queue the
    /// moved cells as `BlockChange`s so remote clients see the flow. Without the
    /// broadcast the server sim was invisible until a full chunk resync.
    #[test]
    fn game_server_broadcasts_fluid_block_changes() {
        let mut server = GameServer::new(1, "lava_broadcast".to_string(), 42);
        for x in -3..=3 {
            for z in -3..=3 {
                server.world.set_block(x, 60, z, crate::block::STONE);
            }
        }
        server.world.set_block(0, 64, 0, crate::block::LAVA);
        server.lava.add_source(0, 64, 0);

        // Drive ticks; `pending_block_changes` accumulates (a bare GameServer
        // has no HostedServer draining it) so a flow delta must show up.
        let mut saw_lava_delta = false;
        for _ in 0..120 {
            server.tick();
            if server.pending_block_changes.iter().any(|bc| {
                bc.x == 0 && bc.y == 63 && bc.z == 0 && bc.new_block == crate::block::LAVA
            }) {
                saw_lava_delta = true;
                break;
            }
        }
        assert!(
            saw_lava_delta,
            "the lava that flowed down must be queued as a BlockChange for clients",
        );
    }

    /// Water depth levels (meta AUX) must ride the fluid delta broadcast —
    /// remote clients render the sloped surface and compute the same flow
    /// vector as the host only if `BlockChange.meta` carries the level.
    #[test]
    fn game_server_broadcasts_water_depth_meta() {
        let mut server = GameServer::new(1, "water_meta".to_string(), 42);
        for x in -10..=10 {
            for z in -10..=10 {
                server.world.set_block(x, 60, z, crate::block::STONE);
            }
        }
        server.world.set_block(0, 61, 0, crate::block::WATER);
        server.water.add_source(0, 61, 0);

        let mut saw_leveled_delta = false;
        for _ in 0..200 {
            server.tick();
            if server.pending_block_changes.iter().any(|bc| {
                bc.new_block == crate::block::WATER
                    && bc.y == 61
                    && crate::meta::aux(bc.meta) == 2
                    && (bc.x.abs() + bc.z.abs()) == 2
            }) {
                saw_leveled_delta = true;
                break;
            }
        }
        assert!(
            saw_leveled_delta,
            "a spread cell two blocks out must broadcast depth level 2 in BlockChange.meta",
        );
    }

    /// Fire must burn on the authoritative server (the lava lesson, d2f3b02d):
    /// a hosted/dedicated world's fire spreads into fuel and the consumed cells
    /// broadcast as BlockChanges.
    #[test]
    fn game_server_simulates_and_broadcasts_fire() {
        let mut server = GameServer::new(1, "fire_tick".to_string(), 42);
        for x in -3..=3 {
            for z in -3..=3 {
                server.world.set_block(x, 60, z, crate::block::STONE);
            }
        }
        server.world.set_block(1, 61, 0, crate::block::OAK_PLANKS);
        assert!(server.fire.ignite(&mut server.world, 0, 61, 0, 0, None));

        let mut planks_burned = false;
        let mut saw_fire_delta = false;
        for _ in 0..600 {
            server.tick();
            if server.world.get_block(1, 61, 0) == crate::block::FIRE {
                planks_burned = true;
            }
            if server
                .pending_block_changes
                .iter()
                .any(|bc| bc.new_block == crate::block::FIRE)
            {
                saw_fire_delta = true;
            }
            if planks_burned && saw_fire_delta {
                break;
            }
        }
        assert!(planks_burned, "server fire consumed the adjacent planks");
        assert!(saw_fire_delta, "fire spread broadcast as BlockChange");
    }

    /// T2-9 — the rules a joiner is sent are the ones the server runs, and
    /// they round-trip through a world meta unchanged.
    #[test]
    fn world_rules_mirror_the_live_server_state() {
        let mut server = GameServer::new(1, "rules_mirror".to_string(), 42);
        let mut meta = crate::save::WorldMeta::new("rules_mirror");
        meta.world_type = "flat".into();
        meta.ground = "water".into();
        meta.water_depth = 6;
        meta.time_lock = "night".into();
        meta.mobs_enabled = false;
        meta.keep_inventory = true;
        server.world.apply_meta_rules(&meta);
        server.fire_spread_enabled = false;
        server.explosives_enabled = false;
        meta.fire_spread_enabled = false;
        meta.explosives_enabled = false;
        assert_eq!(server.world_rules(), crate::protocol::WorldRules::from_meta(&meta));
    }

    /// T2-9 — a local player runs this build; a joiner's announced version is
    /// what decides a mismatch.
    #[test]
    fn worldgen_mismatch_reads_the_announced_version() {
        let mut sp = ServerPlayer::new(Vec3::ZERO);
        assert!(!sp.worldgen_mismatch());
        sp.worldgen_mismatch = true;
        assert!(sp.worldgen_mismatch());
    }

    /// `fire_spread_enabled = false` must protect blocks on the server too.
    #[test]
    fn game_server_fire_toggle_off_protects_fuel() {
        let mut server = GameServer::new(1, "fire_toggle".to_string(), 42);
        server.fire_spread_enabled = false;
        for x in -3..=3 {
            for z in -3..=3 {
                server.world.set_block(x, 60, z, crate::block::STONE);
            }
        }
        server.world.set_block(1, 61, 0, crate::block::OAK_PLANKS);
        assert!(server.fire.ignite(&mut server.world, 0, 61, 0, 0, None));
        for _ in 0..600 {
            server.tick();
        }
        assert_eq!(
            server.world.get_block(1, 61, 0),
            crate::block::OAK_PLANKS,
            "toggle off: fuel untouched"
        );
        assert_eq!(
            server.world.get_block(0, 61, 0),
            crate::block::AIR,
            "the flame still burnt out"
        );
    }

    // ─── Death-drops phase 2b: server-side pickup for server-simulated players ───

    /// Shared scaffolding: a 1-player server with a stone floor and a bone
    /// stack dropped exactly at the player. Caller flips flags then ticks.
    fn pickup_server_with_drop(stack: crate::item::ItemStack) -> GameServer {
        let mut server = GameServer::new(1, "pickup".to_string(), 42);
        for x in -3..=3 {
            for z in -3..=3 {
                server.world.set_block(x, 60, z, crate::block::STONE);
            }
        }
        let pos = Vec3::new(0.5, 61.0, 0.5);
        server.players[0].player.pos = pos;
        crate::entity::spawn_item(&mut server.ecs, pos, stack, 1);
        server
    }

    fn bone_count(server: &GameServer) -> u32 {
        server.players[0]
            .inventory
            .slots_iter()
            .flatten()
            .filter(|s| {
                matches!(
                    s.item,
                    crate::item::Item::Material(crate::item::MaterialId::Bone)
                )
            })
            .map(|s| s.count as u32)
            .sum()
    }

    /// The whole chain: `tick()` decays pickup_delay (tick_item_lifetimes),
    /// then grants the settled stack to a server-simulated player — onto
    /// `pending_item_grants` for the wire. C3a-fix-1 — and into the
    /// server-side inventory once the client says it took it: the grant is a
    /// window event (`HostedServer::grant_to_joiner` numbers it), so the pickup
    /// itself leaves the window alone.
    #[test]
    fn server_grants_dropped_item_to_server_simulated_player() {
        let mut server = pickup_server_with_drop(crate::item::ItemStack::new_material(
            crate::item::MaterialId::Bone,
            2,
        ));
        server.players[0].server_simulated = true;

        // Grants are per-tick data (cleared each tick), so watch every tick.
        let mut seen_grant: Option<(usize, crate::item::ItemStack)> = None;
        for _ in 0..(crate::entity::ITEM_PICKUP_DELAY_TICKS + 20) {
            server.tick();
            if let Some(g) = server.pending_item_grants.first() {
                seen_grant = Some(g.clone());
            }
        }

        assert_eq!(bone_count(&server), 0, "not before the client takes it (a window event)");
        let (idx, stack) = seen_grant.expect("a grant must be queued for the wire");
        assert_eq!(idx, 0);
        assert_eq!(stack.count, 2);
        let seq = crate::window_events::queue(&mut server.players[0], crate::window_events::WindowEvent::Grant(stack), 0);
        crate::window_events::apply_through(&mut server.players[0], seq, 0);
        assert_eq!(bone_count(&server), 2, "stack landed in the server-side inventory");
        assert_eq!(
            server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),
            0,
            "picked-up item despawned from the server ECS"
        );
    }

    /// Local (position-trusted) players pick up from their own client sim —
    /// the server granting too would double-count on a lent (D1) world.
    /// Their drops stay on the server floor.
    #[test]
    fn server_pickup_skips_local_position_trusted_players() {
        let mut server = pickup_server_with_drop(crate::item::ItemStack::new_material(
            crate::item::MaterialId::Bone,
            2,
        ));
        // players[0] keeps the default server_simulated = false.
        for _ in 0..(crate::entity::ITEM_PICKUP_DELAY_TICKS + 20) {
            server.tick();
            assert!(server.pending_item_grants.is_empty(), "no grant for a local player");
        }
        assert_eq!(bone_count(&server), 0);
        assert_eq!(
            server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),
            1,
            "item stays on the ground for the client sim to handle"
        );
    }

    /// Death-drops phase 3 (v61) — a tool drop IS granted now, at its true
    /// durability. Before the full-fidelity wire the drop sat on the server
    /// floor until lifetime expiry, because the `(kind, id)` pair collapsed it
    /// to a bare material tier.
    #[test]
    fn server_grants_a_tool_drop_with_durability_preserved() {
        use crate::crafting::{Tool, ToolMaterial, ToolType};
        let mut pick = Tool::new(ToolType::Pickaxe, ToolMaterial::Iron);
        pick.durability = 37;
        let mut server = pickup_server_with_drop(crate::item::ItemStack::new_tool(pick));
        server.players[0].server_simulated = true;

        let mut seen_grant: Option<(usize, crate::item::ItemStack)> = None;
        for _ in 0..(crate::entity::ITEM_PICKUP_DELAY_TICKS + 20) {
            server.tick();
            if let Some(g) = server.pending_item_grants.first() {
                seen_grant = Some(g.clone());
            }
        }

        let (idx, stack) = seen_grant.expect("a tool grant must be queued for the wire");
        assert_eq!(idx, 0);
        assert_eq!(
            stack.item,
            crate::item::Item::Tool(pick),
            "the half-worn pickaxe is granted as itself, not re-minted"
        );
        // C3a-fix-1 — as its window event, once the client has taken it.
        let seq = crate::window_events::queue(&mut server.players[0], crate::window_events::WindowEvent::Grant(stack), 0);
        crate::window_events::apply_through(&mut server.players[0], seq, 0);
        assert!(
            server.players[0]
                .inventory
                .slots_iter()
                .flatten()
                .any(|s| s.item == crate::item::Item::Tool(pick)),
            "and it lands in the server-side inventory too"
        );
        assert_eq!(
            server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),
            0,
            "picked-up tool despawned from the server ECS"
        );
    }

    /// Plans have no wire form (`plan::PlanData` is far too heavy for a
    /// per-tick broadcast) and stay floor-bound by design — no grant, no
    /// magnet, no despawn.
    #[test]
    fn server_pickup_never_grants_plans() {
        let mut server = pickup_server_with_drop(crate::item::ItemStack {
            item: crate::item::Item::Plan(Box::new(crate::plan::PlanData::debug_3x3_stone())),
            count: 1,
        });
        server.players[0].server_simulated = true;
        for _ in 0..(crate::entity::ITEM_PICKUP_DELAY_TICKS + 20) {
            server.tick();
            assert!(server.pending_item_grants.is_empty(), "plan must not be granted");
        }
        assert_eq!(
            server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),
            1,
            "floor-bound drop stays on the ground"
        );
    }

    /// A disconnected slot's `ServerPlayer` lingers (indexes stay stable for
    /// the transports array) — it must not hoover loot nobody can receive.
    #[test]
    fn server_pickup_skips_disconnected_players() {
        let mut server = pickup_server_with_drop(crate::item::ItemStack::new_material(
            crate::item::MaterialId::Bone,
            2,
        ));
        server.players[0].server_simulated = true;
        server.players[0].connected = false;
        for _ in 0..(crate::entity::ITEM_PICKUP_DELAY_TICKS + 20) {
            server.tick();
            assert!(server.pending_item_grants.is_empty());
        }
        assert_eq!(bone_count(&server), 0);
        assert_eq!(
            server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),
            1,
            "ghost slot leaves the drop for connected players"
        );
    }

    /// Server items age out — without `tick_item_lifetimes` in the server
    /// tick, drops in a hosted world accumulate forever.
    #[test]
    fn server_items_age_out_by_lifetime() {
        let mut server = pickup_server_with_drop(crate::item::ItemStack::new_material(
            crate::item::MaterialId::Bone,
            2,
        ));
        // Nobody eligible to pick it up.
        // Shrink the lifetime so the test doesn't tick 5 real minutes.
        for (_id, life) in server.ecs.query_mut::<&mut crate::entity::Lifetime>() {
            life.0 = 3;
        }
        for _ in 0..6 {
            server.tick();
        }
        assert_eq!(
            server.ecs.query::<&crate::entity::ItemEntity>().iter().count(),
            0,
            "expired drop despawns server-side"
        );
    }

    /// Headless benchmark — not a correctness test, a performance tripwire.
    /// Verify `GameServer::tick` can clear the 50 ms / 20 TPS budget on
    /// dev-profile with a single-player world. Threshold is conservative
    /// (well above median) so CI doesn't flake on slow hardware. Regressions
    /// tighten the threshold.
    /// Audit 2026-09-27: `pending_intent` was overwritten per packet, so two
    /// inputs bunched into one tick lost a movement step. Now both are
    /// simulated — and a flood still moves one step a tick.
    #[test]
    fn bunched_intents_are_all_simulated_one_per_tick() {
        let mut sp = ServerPlayer::new(Vec3::ZERO);
        let a = crate::player_intent::PlayerIntent { move_forward: 1.0, ..Default::default() };
        let b = crate::player_intent::PlayerIntent { move_forward: -1.0, ..Default::default() };
        sp.queue_intent(a.clone());
        sp.queue_intent(b.clone());
        assert_eq!(sp.pending_intent.as_ref().map(|i| i.intent.move_forward), Some(1.0));
        assert_eq!(sp.intent_queue.len(), 1);
        // A flood is bounded: oldest queued intents drop, the pending one stays.
        for _ in 0..MAX_QUEUED_INTENTS + 5 {
            sp.queue_intent(b.clone());
        }
        assert_eq!(sp.intent_queue.len(), MAX_QUEUED_INTENTS);
        assert_eq!(sp.pending_intent.as_ref().map(|i| i.intent.move_forward), Some(1.0));

        let mut server = GameServer::new(1, "intent-queue-test".into(), 42);
        server.players[0] = sp;
        server.players[0].server_simulated = true;
        server.tick_player_physics();
        assert!(server.players[0].pending_intent.is_none());
        assert_eq!(server.players[0].intent_queue.len(), MAX_QUEUED_INTENTS);
        server.tick_player_physics();
        assert_eq!(
            server.players[0].intent_queue.len(),
            MAX_QUEUED_INTENTS - 1,
            "exactly one intent is consumed per tick"
        );
    }

    /// A client frame hitch: nothing arrives for a few ticks, then the late
    /// inputs all at once. The ticks that had nothing to step bank their
    /// steps, and the backlog catches up (at most `MAX_INTENTS_PER_TICK` a
    /// tick) instead of overflowing the queue or standing in it as latency.
    #[test]
    fn a_hitch_catches_up_on_banked_steps_and_a_flood_still_steps_once_a_tick() {
        let mut server = GameServer::new(1, "intent-credit-test".into(), 42);
        server.players[0].server_simulated = true;
        let queue = |server: &mut GameServer, seq: u64| {
            server.players[0].queue_input(QueuedInput { seq, ..Default::default() });
        };
        for _ in 0..6 {
            server.tick_player_physics();
        }
        assert_eq!(server.players[0].step_credit, 6, "six empty ticks banked six steps");
        for seq in 1..=10 {
            queue(&mut server, seq);
        }
        server.tick_player_physics();
        assert_eq!(server.players[0].last_applied_input, 4, "four caught up this tick");
        server.tick_player_physics();
        assert_eq!(server.players[0].last_applied_input, 8, "and four more: 6 banked + 2 earned");
        server.tick_player_physics();
        assert_eq!(server.players[0].last_applied_input, 9, "the bank spent, one a tick");
        server.tick_player_physics();
        assert_eq!(server.players[0].last_applied_input, 10, "nothing lost");
        assert_eq!(server.players[0].step_credit, 0);

        // A flood (two inputs every tick) gains nothing: one step a tick.
        let mut seq = 10;
        for _ in 0..5 {
            for _ in 0..2 {
                seq += 1;
                queue(&mut server, seq);
            }
            server.tick_player_physics();
        }
        assert_eq!(server.players[0].last_applied_input, 15, "five ticks, five steps");
        assert_eq!(server.players[0].step_credit, 0);
        assert!(MAX_QUEUED_INTENTS >= 10, "room for one frame's catch-up (10 ticks)");
    }

    /// A LAN / online host generates the columns round its joiners' bodies,
    /// nearest first, at most `column_refill_per_tick` a tick in all.
    #[test]
    fn columns_round_simulated_bodies_load_nearest_first_two_a_tick() {
        let mut server = GameServer::new(2, "column-refill-test".into(), 42);
        let col = |p: Vec3| ((p.x.floor() as i32).div_euclid(16), (p.z.floor() as i32).div_euclid(16));
        let at = [Vec3::new(1000.5, 120.0, 8.5), Vec3::new(-1000.5, 120.0, 8.5)];
        for (sp, p) in server.players.iter_mut().zip(at) {
            sp.server_simulated = true;
            sp.player.pos = p;
            sp.player.flying = true;
        }
        server.play_mode = crate::play_mode::PlayMode::Creative;
        assert!(server.loaded_columns.is_empty());

        // Off (a dedicated server's default): nothing.
        server.tick_player_physics();
        assert!(server.loaded_columns.is_empty(), "a budget of 0 loads nothing");

        server.column_refill_per_tick = HOST_COLUMN_REFILL_PER_TICK;
        server.tick_player_physics();
        assert_eq!(server.loaded_columns.len(), 2, "two a tick, across all bodies");
        assert!(
            server.loaded_columns.contains(&col(at[0])) && server.loaded_columns.contains(&col(at[1])),
            "each body's own column first: {:?}",
            server.loaded_columns
        );
        for tick in 2..=9 {
            server.tick_player_physics();
            assert_eq!(server.loaded_columns.len(), 2 * tick);
        }
        server.tick_player_physics();
        assert_eq!(server.loaded_columns.len(), 18, "both 3x3s, then nothing more");
    }

    #[test]
    fn a_new_player_hears_nothing_until_a_verified_policy_raises_it() {
        let sp = ServerPlayer::new(Vec3::ZERO);
        assert_eq!(sp.comms.level, crate::comms::CommsLevel::Blocked);
    }

    #[test]
    fn tick_stays_under_budget() {
        // Create a minimal server with 1 player and pre-generated world.
        let mut server = GameServer::new(1, "bench".to_string(), 42);
        server.initial_load().expect("initial load");
        let player_count = server.player_count();
        assert_eq!(player_count, 1);

        // Warm-up — first tick pays JIT-style costs (allocator, cache fills).
        for _ in 0..20 {
            server.tick();
        }

        // Bench 200 ticks = 10 seconds of game time at 20 TPS.
        const TICK_COUNT: u32 = 200;
        let start = Instant::now();
        for _ in 0..TICK_COUNT {
            server.tick();
        }
        let total = start.elapsed();
        let per_tick_ms = total.as_micros() as f64 / (TICK_COUNT as f64 * 1000.0);

        eprintln!(
            "GameServer::tick bench — {TICK_COUNT} ticks in {total:?}, mean {per_tick_ms:.2} ms/tick"
        );

        // Threshold: 25 ms/tick mean (half the 50 ms budget). Dev-profile
        // build with opt-level=1 on modest hardware should clear this with
        // plenty of headroom on a 1-player world.
        assert!(
            per_tick_ms < 25.0,
            "mean tick time {per_tick_ms:.2} ms exceeds 25 ms budget"
        );
    }

    // ─── Task 2.1: held ItemRef resolution ───

    #[test]
    fn server_player_item_ref_reads_active_hotbar_slot() {
        use crate::crafting::{Tool, ToolMaterial, ToolType};
        use crate::item::{Item, ItemStack};
        use crate::protocol::ItemRef;
        let mut sp = ServerPlayer::new(Vec3::new(0.0, 0.0, 0.0));
        // Empty slot → Empty.
        assert_eq!(server_player_item_ref(&sp), ItemRef::Empty);
        // Iron tool in slot 3, select slot 3 → Tool(2).
        sp.inventory.set_slot(
            3,
            Some(ItemStack {
                item: Item::Tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron)),
                count: 1,
            }),
        );
        sp.hotbar_slot = 3;
        assert_eq!(server_player_item_ref(&sp), ItemRef::Tool(2));
        // Switch to an empty slot 0 → Empty again.
        sp.hotbar_slot = 0;
        assert_eq!(server_player_item_ref(&sp), ItemRef::Empty);
        // Block in slot 0.
        sp.inventory
            .set_slot(0, Some(ItemStack::new_block(42, 5)));
        assert_eq!(server_player_item_ref(&sp), ItemRef::Block(42));
    }

    #[test]
    fn broadcast_held_ref_source_depends_on_player_type() {
        use crate::item::ItemStack;
        use crate::protocol::{item_kind, ItemRef};
        let mut sp = ServerPlayer::new(Vec3::new(0.0, 0.0, 0.0));

        // Save-time inventory: block 42 in the active slot. The client-sent
        // ref carries a *different* live item (a tool) — what a remote player
        // actually holds after switching hotbar slots in-game.
        sp.inventory.set_slot(0, Some(ItemStack::new_block(42, 5)));
        sp.hotbar_slot = 0;
        let (live_kind, live_id) = ItemRef::Tool(2).to_wire();
        sp.held_kind = live_kind;
        sp.held_id = live_id;

        // Remote (server-simulated): trust the client-sent live ref, NOT the
        // stale save-time inventory. This is the regression fix.
        sp.server_simulated = true;
        assert_eq!(broadcast_held_ref(&sp), ItemRef::Tool(2).to_wire());

        // Local (position-trusted): the host's own inventory is live, so
        // resolve from the active hotbar slot (block 42), ignoring held_kind.
        sp.server_simulated = false;
        assert_eq!(broadcast_held_ref(&sp), ItemRef::Block(42).to_wire());

        // A remote player who has never sent input → Empty (EMPTY/0 default).
        let mut fresh = ServerPlayer::new(Vec3::new(0.0, 0.0, 0.0));
        fresh.server_simulated = true;
        assert_eq!(fresh.held_kind, item_kind::EMPTY);
        assert_eq!(broadcast_held_ref(&fresh), ItemRef::Empty.to_wire());
    }

    // ─── Task 2.2: anim_state + flags authoring ───

    #[test]
    fn player_anim_fields_jump_when_airborne() {
        use crate::protocol::player_flags as pf;
        // Airborne wins even if moving fast.
        let (anim, flags) = player_anim_fields(5.0, false, false, false);
        assert_eq!(anim, 2);
        assert_eq!(flags & pf::ON_GROUND, 0);
    }

    #[test]
    fn player_anim_fields_walk_when_moving_on_ground() {
        let (anim, _) = player_anim_fields(1.0, true, false, false);
        assert_eq!(anim, 1);
    }

    #[test]
    fn player_anim_fields_idle_when_still_on_ground() {
        let (anim, _) = player_anim_fields(0.0, true, false, false);
        assert_eq!(anim, 0);
        // Just-below-eps still idle.
        let (anim2, _) = player_anim_fields(0.04, true, false, false);
        assert_eq!(anim2, 0);
    }

    #[test]
    fn player_anim_fields_swinging_iff_acting() {
        use crate::protocol::player_flags as pf;
        let (_, flags_acting) = player_anim_fields(0.0, true, false, true);
        assert_ne!(flags_acting & pf::SWINGING, 0);
        let (_, flags_idle) = player_anim_fields(0.0, true, false, false);
        assert_eq!(flags_idle & pf::SWINGING, 0);
    }

    #[test]
    fn player_anim_fields_crouching_iff_sneak() {
        use crate::protocol::player_flags as pf;
        let (_, flags_sneak) = player_anim_fields(0.0, true, true, false);
        assert_ne!(flags_sneak & pf::CROUCHING, 0);
        let (_, flags_no) = player_anim_fields(0.0, true, false, false);
        assert_eq!(flags_no & pf::CROUCHING, 0);
    }

    #[test]
    fn player_anim_fields_crouch_is_never_an_anim_state() {
        use crate::protocol::player_flags as pf;
        // Idle + sneak: anim_state stays 0 (idle), crouch is a flag only.
        assert_eq!(player_anim_fields(0.0, true, true, false).0, 0);
        // Sneak while walking: anim_state is 1 (walk) AND the CROUCHING flag
        // is set — crouch combines with locomotion, never replaces it.
        let (s, f) = player_anim_fields(1.0, true, true, false);
        assert_eq!(s, 1);
        assert_ne!(f & pf::CROUCHING, 0);
    }

    #[test]
    fn player_anim_fields_on_ground_flag_tracks_on_ground() {
        use crate::protocol::player_flags as pf;
        let (_, grounded) = player_anim_fields(0.0, true, false, false);
        assert_ne!(grounded & pf::ON_GROUND, 0);
        let (_, airborne) = player_anim_fields(0.0, false, false, false);
        assert_eq!(airborne & pf::ON_GROUND, 0);
    }

    #[test]
    fn player_anim_fields_flags_combine() {
        use crate::protocol::player_flags as pf;
        // Walking + crouching + acting + on ground all at once.
        let (anim, flags) = player_anim_fields(1.0, true, true, true);
        assert_eq!(anim, 1);
        assert_ne!(flags & pf::SWINGING, 0);
        assert_ne!(flags & pf::CROUCHING, 0);
        assert_ne!(flags & pf::ON_GROUND, 0);
    }

    // ─── local sign-in identity (world chat §3.5) ───

    #[test]
    fn local_identity_decodes_a_real_pubkey() {
        let hex_key = "a".repeat(64);
        let got = super::local_identity_pubkey(Some(&hex_key)).expect("valid 32-byte hex");
        assert_eq!(got, [0xaa; 32]);
    }

    #[test]
    fn local_identity_is_none_when_not_signed_in() {
        assert!(super::local_identity_pubkey(None).is_none());
    }

    /// Strictness is the point: a half-parsed identity would be worse than no
    /// identity, because it would silently be somebody else's key.
    #[test]
    fn local_identity_rejects_anything_not_exactly_32_bytes_of_hex() {
        assert!(super::local_identity_pubkey(Some("")).is_none());
        assert!(super::local_identity_pubkey(Some(&"a".repeat(62))).is_none());
        assert!(super::local_identity_pubkey(Some(&"a".repeat(66))).is_none());
        assert!(super::local_identity_pubkey(Some(&"z".repeat(64))).is_none());
        assert!(super::local_identity_pubkey(Some("npub1abc")).is_none());
    }
}

#[cfg(test)]
mod armour_relay_tests {
    use super::*;
    use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot};
    use crate::item::{Item, ItemStack};
    use crate::protocol::{item_kind, HeldWire};

    #[test]
    fn a_joiners_armour_hand_is_relayed_as_it_was_sent() {
        let mut sp = ServerPlayer::new(Vec3::ZERO);
        sp.server_simulated = true;
        let sent = HeldWire::of(Some(&Item::Armour(ArmourItem::new(ArmourSlot::Chestplate, ArmourMaterial::Satori))));
        (sp.held_kind, sp.held_id, sp.held_tool) = (sent.kind, sent.id, sent.tool);
        let (main, _) = broadcast_held_wires(&sp);
        assert_eq!(main, sent);
        assert_eq!(main.kind, item_kind::ARMOUR);
        assert_eq!(main.armour(), Some((ArmourSlot::Chestplate, ArmourMaterial::Satori)));
    }

    #[test]
    fn a_hosts_own_armour_hand_is_resolved_from_its_inventory() {
        let mut sp = ServerPlayer::new(Vec3::ZERO);
        sp.server_simulated = false;
        sp.inventory.set_slot(2, Some(ItemStack::new_armour(ArmourSlot::Helmet, ArmourMaterial::Leather)));
        sp.hotbar_slot = 2;
        let (main, _) = broadcast_held_wires(&sp);
        assert_eq!(main.armour(), Some((ArmourSlot::Helmet, ArmourMaterial::Leather)));
        assert_eq!(broadcast_held_ref(&sp), (main.kind, main.id));
    }
}
