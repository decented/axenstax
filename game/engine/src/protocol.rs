//! Network protocol — packet types for client-server communication.
//!
//! All packets are serialized with bincode and prefixed with a 1-byte packet type tag.
//! Chunks are additionally compressed with LZ4.

use serde::{Deserialize, Serialize};

/// Packet type tag (first byte of every packet).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PacketType {
    /// Client → Server: player input this tick
    ClientInput = 1,
    /// Server → Client: world state update
    StateUpdate = 2,
    /// Server → Client: chunk data (reliable, ordered)
    ChunkData = 3,
    /// Server → Client: "this column is local" (v71, Phase B2b): the column is
    /// exactly as generation made it, so the joiner generates it itself. Rides
    /// the same ordered stream as `ChunkData` and is numbered with it (it
    /// counts towards `InputPacket.chunk_ack`). See [`ColumnLocalPacket`].
    ColumnLocal = 4,
    /// Client → Server: request to join
    JoinRequest = 10,
    /// Server → Client: join accepted with player info
    JoinAccept = 11,
    /// Server → Client: join rejected with reason
    JoinReject = 12,
    /// Client → Server: graceful disconnect
    Disconnect = 20,
    /// Server → Client: player joined/left notification
    PlayerEvent = 21,
    /// Both: keepalive ping
    Ping = 30,
    /// Both: keepalive pong
    Pong = 31,
    /// Server → Client: LAN broadcast discovery
    ServerAnnounce = 40,
    /// Server → Client: per-connection auth challenge nonce. Issued once on
    /// connect; the client signs the nonce inside the kind-21236 auth event
    /// it puts in `JoinRequestPacket`. Phase 3 of `docs/foundations/2026-04-20-engine-signet-auth.md`.
    Challenge = 50,
    /// Server → Client: live Operator Console snapshot, sent only to a connected
    /// player whose verified npub is the server operator (Spec B task 7).
    OperatorSnapshot = 51,
    /// Server → Client: suggested resource pack (Spec 03 §11.6). Sent once after
    /// join when the operator configures one; the client fetches + caches it by
    /// hash and (if accepted) loads it as the active pack. `required` packs
    /// disconnect a declining client.
    ResourcePackSuggest = 52,
    /// Server → Client: a stack the server picked up on this player's behalf
    /// (death-drops phase 2b). Sent only to the picking-up client, whose
    /// inventory is client-authoritative until the dual-sim rework — the
    /// server-side pickup despawns the item for everyone via the entity
    /// despawn broadcast, and this delivers the stack.
    InventoryGrant = 53,
    /// Client → Server: a chat line the player typed. Carries only what the
    /// client is entitled to assert — the text — never attribution (see
    /// `ChatDeliver`). World chat, Phase 2:
    /// `docs/foundations/2026-09-05-world-chat.md` §7.1.
    ///
    /// The web build's forbidden-symbol gate (`tools/smoke/forbidden-symbol.mjs`)
    /// greps the wasm bundle for the chat *payload struct names*
    /// (`ChatSayPacket`, `ChatDeliverPacket`) so that the implementation stays
    /// native-only — chat would make the web taster a service, which the spec
    /// forbids. This variant (and `ChatDeliver` below) is deliberately NOT
    /// `#[cfg]`-gated: `PacketType` is a wire-stable discriminant table shared
    /// by both targets, and letting its numbering differ per target invites a
    /// future mismatch. Its `Debug` string ("ChatSay") staying in the wasm
    /// bundle is fine and expected — do not "finish the job" by gating these
    /// variants or their `deserialize_header` arms.
    ChatSay = 54,
    /// Server → Client: one chat line, already evaluated against the
    /// world-chat tier rule for THIS recipient. Carries what the server has
    /// decided (attribution + kind) — a single symmetric packet would invite
    /// a client to assert its own `from` field. See the note on `ChatSay`
    /// above: this variant stays ungated on both targets.
    ChatDeliver = 55,
    /// Client → Server: the player right-clicked an interactable power device
    /// (Wind/Copper/Electricity wave, Task 2b). Carries the CELL and nothing
    /// else — what the interaction does is the host's decision, taken from the
    /// device it finds standing there. Autonomous sources (Windmill, Water
    /// Wheel, pressure plates, sensors) already reached the host through the
    /// server's own sim; a switch had no carrier at all, so a joiner's lever
    /// flipped only their own copy of the world.
    DeviceInteract = 56,
    /// Client → Server: the player chose Respawn on their death screen
    /// (protocol v67, MP-A3). Empty payload — it asserts the wish and nothing
    /// else: the server respawns the player only if IT holds them dead, at the
    /// spawn point IT holds, and answers with `PlayerEventType::Respawned`.
    /// Sent by a joiner only; a host's own players respawn in its client sim.
    /// A client re-sends it every 20 ticks until answered (the server's
    /// per-tick packet budget never drops it, but a request made inside the
    /// first 20 ticks of a death is ignored — see `Respawned`).
    Respawn = 57,
    /// Client → Server: the player swung at one of the server's entities
    /// (MP-D2b). Names the entity by its `ProtocolId` and claims the item in
    /// hand; the server decides everything else (alive, reach from its own
    /// body, cooldown, damage, knockback, kill credit) and answers with an
    /// `InteractOutcome`. Sent by a joiner only.
    EntityAttack = 58,
    /// Client → Server: a one-shot right-click interaction with one of the
    /// server's mobs (MP-D2b): feed, tame, shear, milk, lead on/off, sit
    /// toggle. Same shape of trust as `EntityAttack`; answered with an
    /// `InteractOutcome`. Mounting uses appended `Mount` (D2c-1); steed
    /// packs and villager quests remain deferred (D2c-2/-3).
    EntityInteract = 59,
    /// Server → Client: the server's decision on one `EntityAttack` or
    /// `EntityInteract` (MP-D2b), sent to that player alone. The client owns
    /// its inventory until phase C, so it takes the consumed items and wears
    /// its weapon ONLY on an accepted outcome; products ride `InventoryGrant`.
    InteractOutcome = 60,
    /// Server → Client: a mob this player killed has died (MP-D2b), sent to
    /// the killer alone, so its client's kill attribution (kill counters,
    /// challenges, the Nostrich's Vow, village reputation) runs for the kill.
    KillEvent = 61,
    /// Client → Server: an item action (C2a, [`ItemActionPacket`]) — eat the
    /// food in hand, sleep in a bed. The server decides (`item_actions`): it
    /// runs the joiner's hunger, so eating feeds and heals the body it holds,
    /// and a sleep sets the spawn point it respawns the joiner at. Answered
    /// with an `ItemActionOutcome`. Sent by a joiner only (web joiners
    /// included); a host's own players eat and sleep in its client sim.
    ItemAction = 62,
    /// Server → Client: the decision on one `ItemAction` (C2a), sent to that
    /// player alone. Like `InteractOutcome`, the client takes the food it
    /// claimed only on an accepted outcome.
    ItemActionOutcome = 63,
    /// Client → Server: one inventory-window op (C3a-2a, [`WindowOpPacket`]):
    /// a click the joiner's client applied to its window, or the screen it
    /// opened, or its auto-refill setting. The server applies the same rule
    /// (`window::apply`) to its copy of that joiner's window, in arrival
    /// order behind the client's edits, and compares digests (log-only).
    /// Never answered. Sent by a joiner only.
    WindowOp = 64,
    /// Server → Client: the answer to a joiner's `WireWindowOp::OpenContainer`
    /// (C3b-1, [`ContainerOpenedPacket`]): the server's real chest, dispenser,
    /// dropper or furnace at that cell, slot for slot, or why it can't open.
    ContainerOpened = 65,
    /// Server → Client: the server's values for some slots of the joiner's
    /// window (C3b-1, [`WindowSlotSetPacket`]): a correction after a container
    /// op whose result differed, or a push of what changed in the open
    /// container. Never a whole-window overwrite.
    WindowSlotSet = 66,
    /// Whole player window, applied as a numbered replacement.
    InventorySync = 67,
    /// One bounded action identity across every inventory/world mutation.
    Action = 68,
    /// Exact terminal fate plus the authoritative included event boundary.
    ActionReceipt = 69,
    /// Session-scoped prepare/describe/bundle/fence/ACK carriers.
    Recovery = 70,
    /// Client → Server: applied receipt metadata, independent of movement.
    AppliedActionAck = 71,
    /// Both ways, between a source host and ONE selected joiner only: an
    /// opaque bounded world-handover control frame (`handover::live::wire`).
    /// Integrated in v91 after the private handover v90 source checkpoint;
    /// C3d historically allocated tags 68–71 in its accepted v89 scope.
    Handover = 72,
    PersonalSync = 73,
    /// Server → Client: exact sequential pack result and canonical window.
    PackResult = 74,
    /// Server → Client: numbered live entity cargo view or session close.
    PackView = 75,
    QuestResult = 76,
    QuestView = 77,
    /// Server → Client only: a home Keep's return pass (`KeepPass`), sent to a player
    /// who joined by room code so that they can come back without it. Appended with no
    /// `PROTOCOL_VERSION` bump: a client that does not know the tag drops the packet
    /// (`deserialize_header` returns `None`, and the client's packet loop ignores it).
    /// A server never acts on one a client sends.
    KeepPass = 78,
    /// Server → Client only (protocol v100, living world Tier 2 S10): the regions
    /// whose built-together and lived-in numbers changed for this joiner
    /// (`region_people::RegionPeoplePacket`). Counts only: a place, how many
    /// distinct builders (at most 8) and `u` x 255, never a name or a key. Sent
    /// at most every 10 s, for regions the joiner has been pushed. A server
    /// never acts on one a client sends.
    RegionPeople = 79,
    /// Server → Client only (protocol v102, Tier 3 S1): the Places in this joiner's interest
    /// (`places_wire::PlaceStatePacket`): the first packet of every connection is a full snapshot,
    /// then changed-only views and `gone` entries, each packet numbered with the joiner's own
    /// delivery `seq`. Bits and a coarse step only, never a name, a key or a progress value. A
    /// server never acts on one a client sends.
    PlaceState = 80,
    /// Both ways (protocol v111, Tier 3 S6b-1): a joined seat reads the Plan behind an Architect
    /// Plaque. Client to server a `plan_body_wire::PlanBodyRequest` (a read number and the cell);
    /// server to client `plan_body_wire::PlanBodyReply` packets (a head, the body in exact chunks,
    /// or why not), to the reader only. The discriminant is on both targets; the payload types are
    /// native only (the web build has no joined play). Uploads (client to server bodies) are S6b-2.
    PlanBody = 81,
    /// Both ways (protocol v102, Tier 3 S1): the private Hearth window. Client to server a
    /// `hearth_wire::HearthRequest` (open, refresh or close the view of a Hearth, under the
    /// client's own incarnation of that view); server to client a `hearth_wire::HearthReply`
    /// (a body, or `None` for closed), sent to the player who opened it and to nobody else.
    HearthView = 82,
    /// Server → Client only (protocol v109, Tier 3 S12a): the lines in this joiner's pushed columns
    /// (`gates_wire::GateStatePacket`), the lamp per viewer and a `has_line` bit only: never a persona,
    /// a runtime key or a pet name (decision D5). The first packet of every connection is a full
    /// snapshot, then changed-only views and `gone` entries, numbered with the joiner's own `seq`. A
    /// server never acts on one a client sends.
    GateState = 83,
    /// Server → Client only (protocol v109, Tier 3 S12a, D11): this joiner's cart entered the buffer of
    /// the working arch whose line names it, after a full run-up (`gates_wire::GateEnteredPacket`, the
    /// keystone's cell and nothing else). Sent only to the rider, and only while its lamp there is
    /// `LitForYou` (D3, D5): a rider the line does not name hears nothing. A server never acts on one a
    /// client sends.
    GateEntered = 84,
    /// Both ways (protocol v113, Tier 3 S9-9; v111 on its branch): the private Great Works window, on the Hearth pattern.
    /// Client to server a `works_wire::WorkRequest` (open, refresh or close the view of a stone, a
    /// plaque or a Ribbon, under the client's fresh `opening`); server to client a
    /// `works_wire::WorkReply` (a body of labels only, at most 8 KiB, or `None` for closed), sent to
    /// the asker alone, reach-checked, refreshed at most once per 20 ticks per seat.
    WorkView = 85,
    /// Both ways (protocol v114, Tier 3 S6b-2): a joined Mirror seat 0 sends the host a Plan body in
    /// file form. Client to server a `plan_upload_wire::PlanUploadUp` (a head, exact chunks under the
    /// host's credit, or a cancel); server to client a `plan_upload_wire::PlanUploadDown` (an ack per
    /// chunk, a build quote, `Taken` for a capture, or why not), to the uploader only. The
    /// discriminant is on both targets; the payload types are native only.
    PlanUpload = 86,
}

/// The payload of [`PacketType::KeepPass`]: the Keep's runtime public key and the
/// secret of a return pass bound to the player. Fixed size: 64 bytes after the tag
/// (bincode writes each array as its bytes, with no length). The secret is a bearer
/// credential, so `Debug` never shows it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepPass {
    pub host_key: [u8; 32],
    pub secret: [u8; 32],
}

impl std::fmt::Debug for KeepPass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeepPass").field("host_key", &self.host_key).field("secret", &"<hidden>").finish()
    }
}

// ─── Handshake ───────────────────────────────────────────────

/// Longest `JoinRequestPacket::player_name` a host accepts, in BYTES (the host
/// compares `str::len`). The single source of truth: the host's join gate
/// ([`player_name_is_valid`]), its rejection text and the handshake test all
/// read this one constant.
pub const MAX_PLAYER_NAME_LEN: usize = 32;

/// Is `name` an acceptable `JoinRequestPacket::player_name`? At most
/// [`MAX_PLAYER_NAME_LEN`] bytes and no control characters (a terminal-escape
/// name must never reach a host's log or another player's screen). The name is
/// a display fallback only, so this is hygiene, not identity.
pub fn player_name_is_valid(name: &str) -> bool {
    name.len() <= MAX_PLAYER_NAME_LEN && !name.chars().any(|c| c.is_control())
}

/// What the host tells a joiner whose name failed [`player_name_is_valid`].
pub fn player_name_reject_reason() -> String {
    format!("Invalid player name (max {MAX_PLAYER_NAME_LEN} chars, no control chars)")
}

/// Client requests to join a server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRequestPacket {
    /// Protocol version (for compatibility checking)
    pub protocol_version: u32,
    /// Player display name — **display fallback only, NEVER a trusted identity
    /// source** (Phase 4, `docs/foundations/2026-04-20-engine-signet-auth.md`).
    /// Real identity is the verified `auth_event` pubkey + the handle from
    /// `handle_credential` (kind-31000 `display-name`). The server uses this field
    /// only for a guest join on an open (non-sign-in) server; a verified join
    /// derives the handle from the credential and ignores it.
    pub player_name: String,
    /// Signed kind-21236 auth event proving control of `auth_event.pubkey` and
    /// binding to the server-issued challenge nonce. `None` for a guest join;
    /// populated by an authenticated client (Phase 4). The server verifies it
    /// whenever present and rejects an absent one on a sign-in-required host.
    pub auth_event: Option<crate::signet::SignetAuthEventWire>,
    /// Optional kind-31000 handle credential (display-name binding). Same
    /// pubkey as `auth_event`; verified separately. `None` is allowed — a
    /// verified join with no credential is named from the host's contacts book,
    /// then the typed `player_name`, then a short npub (never hex).
    pub handle_credential: Option<crate::signet::SignetCredentialWire>,
    /// Skin reference the joining client announces: a `u64` content hash
    /// (`CosmeticDescriptor::skin_key`). `0` = default skin. The host copies this
    /// onto the new `ServerPlayer.skin_key`, which is then rebroadcast on every
    /// `PlayerState`. Carries only the REFERENCE — the skin bytes are delivered
    /// out-of-band (gated; no native upload source today, so native joins send
    /// `0`).
    pub skin_key: u64,
    /// Client-chosen challenge nonce (lowercase hex of 32 random bytes) for
    /// **server** authentication (Track 3). The server signs
    /// `challenge_msg(nonce, origin)` with its runtime key and returns the
    /// signature + attestation in `JoinAcceptPacket.server_identity`, letting a
    /// client that pinned an operator npub verify the server. Empty string = the
    /// client doesn't request server-identity proof (anonymous join, unchanged).
    pub client_nonce_hex: String,
    /// The joiner's own [`crate::world::worldgen_fingerprint`] (v65, gap-audit
    /// T2-9). A joiner regenerates the host's terrain locally, so the host
    /// records this on the player (`ServerPlayer::worldgen_mismatch`) to know
    /// whose terrain may differ from its own.
    #[serde(default)]
    pub worldgen_version: u32,
    /// WebSocket joins only (v66, Spec 04 §1.8.1): the normalised
    /// `host[:port]` the joiner actually dialled (`signet::ws_host::
    /// ws_url_host`). Its join auth event signs `axenstax-join:ws-host:<this>`,
    /// and the server re-normalises it, checks it against its `--public-host`
    /// list and signs its identity proof over the same origin. Empty on
    /// QUIC / in-process joins, where it is ignored. Untrusted: a lie only
    /// makes the signature (or the proof) fail.
    #[serde(default)]
    pub ws_host: String,
    /// The joiner's render distance in columns (v69, Phase B2a). The server
    /// pushes chunks out to `min(this, its own limit)` round the joiner's
    /// body (`chunk_push`). `0` = not said: the server's limit applies.
    /// Read once, at join.
    #[serde(default)]
    pub render_distance: u8,
    /// The joiner's [`crate::world::worldgen_fingerprint_for`] for every
    /// terrain generator it has other than v2 (v95; v2's is
    /// [`Self::worldgen_version`] above, unchanged). The joiner does not yet
    /// know the world's generator, so the host looks up its world's here
    /// (`hosted_server::joiner_worldgen_fingerprint`); a generator missing
    /// from the list reads as a mismatch (the host pushes real chunks).
    #[serde(default)]
    pub generator_fingerprints: Vec<GeneratorFingerprint>,
    /// v109 (Tier 3 S12a, D6): this join is a ride through a Gate Arch. A claim only: the host
    /// seats it only when the verified rider is one of its current Kin/Kith contacts and its
    /// working arch names that rider (`gates::line_for_rider`); anything else, a guest included,
    /// is refused with [`crate::gates::NO_LINE`], whatever the cause. A seated Gate join arrives
    /// standing under the arch (D7). It carries nothing else: no items, no other persona.
    /// `false` is a plain join, untouched.
    #[serde(default)]
    pub via_gate: bool,
    /// v118 (Tier 3 S12d, joiners ride out): with `via_gate`, the persona of the host whose world this
    /// joiner rode out of. A claim only: the far host seats it (a verified rider other than this persona,
    /// already let in by the door) only when one of its working arches names this persona and this
    /// persona is on its current line list; the arrival is at that arch. `None`: today's rule (the line
    /// must name the rider). APPEND-ONLY: stays last.
    #[serde(default)]
    pub arriving_from: Option<[u8; 32]>,
}

/// One terrain generator's fingerprint a joiner announces
/// (`JoinRequestPacket::generator_fingerprints`, v95).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratorFingerprint {
    /// `biome::Generator::version`.
    pub generator: u32,
    /// `world::worldgen_fingerprint_for` that generator.
    pub fingerprint: u32,
}

impl GeneratorFingerprint {
    /// This build's fingerprints for every generator after v2.
    pub fn ours() -> Vec<GeneratorFingerprint> {
        crate::biome::Generator::ALL
            .into_iter()
            .filter(|&g| g != crate::biome::Generator::V2)
            .map(|g| GeneratorFingerprint {
                generator: g.version(),
                fingerprint: crate::world::worldgen_fingerprint_for(g),
            })
            .collect()
    }
}

/// Server accepts a join request.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinAcceptPacket {
    /// Assigned player index on the server
    pub player_index: u32,
    /// World seed (for client-side terrain gen if needed)
    pub seed: u32,
    /// Spawn position
    pub spawn_x: f32,
    pub spawn_y: f32,
    pub spawn_z: f32,
    /// Current world time (for day/night sync)
    pub world_time: u32,
    /// Game mode (legacy projection — kept for consumers that only branch on
    /// creative; new consumers read `play_mode` below).
    pub is_creative: bool,
    /// Full play mode (Spec 05 §8). `is_creative` above is the derived
    /// projection kept for back-compat with consumers that only branch on
    /// creative; new consumers read `play_mode`.
    pub play_mode: crate::play_mode::PlayMode,
    /// Difficulty
    pub difficulty: String,
    /// Server-identity proof (Track 3): the operator-signed attestation + the
    /// runtime key's signature over the client's `client_nonce_hex`. `None` when
    /// the server is unprovisioned (anonymous) or the client sent no nonce. A
    /// client that pinned an operator npub verifies this and refuses on mismatch;
    /// a client with no pinned operator ignores it.
    pub server_identity: Option<ServerIdentityProof>,
    /// Creator-gallery exhibits (Spec 2026-06-19 §9) — the world's authored 2D art
    /// placements, sent on join so a remote/web client renders them (they are
    /// authored data, not procedural, so unlike the gallery they can't be
    /// regenerated client-side). APPEND-ONLY (bincode is positional): later
    /// fields go after it, never before. Empty for a normal world.
    #[serde(default)]
    pub exhibits: Vec<crate::exhibit::Exhibit>,
    /// The world's generation flags + rules (v65, gap-audit T2-9). A joiner
    /// applies them BEFORE it generates any terrain, so a flat or void world
    /// generates flat or void on the joiner too, and mobs / fire / explosives /
    /// keep-inventory / the day lock behave as on the host.
    #[serde(default)]
    pub world_rules: WorldRules,
    /// The host's [`crate::world::worldgen_fingerprint`] (v65). A joiner on a
    /// different version warns its player that terrain may look different.
    #[serde(default)]
    pub worldgen_version: u32,
    /// Phase B2b (v71): how far round its server body, in columns (Chebyshev),
    /// this joiner hears a verdict for every column — a push or a
    /// [`ColumnLocalPacket`] — capped further by its own render distance.
    /// Inside that it generates a column only on a "local" note; outside it,
    /// as before. `0` = this server sends no notes: it pushes everything in
    /// range (`--chunk-sync all`, another terrain generator, or a host that
    /// does not keep columns loaded round its joiners).
    #[serde(default)]
    pub chunk_note_radius: u8,
    /// Operator policy, immutable for this connection (Mirror is the bridge).
    pub inventory_mode: crate::action_identity::InventoryMode,
    /// Fresh random action namespace; reconnect never reuses an old suffix.
    pub action_session: [u8; 16],
    pub action_life: u32,
    /// A separate bounded initial snapshot follows the numbered join Replace.
    pub has_personal_state: bool,
    /// The world's terrain generator (v95; `biome::Generator::version`, the
    /// host world's `WorldMeta.worldgen_version`). The joiner builds its
    /// `BiomeGenerator` with it, and refuses the join when it does not have
    /// that generator (`remote_client::join_generator_refusal`).
    /// [`Self::worldgen_version`] is the host's fingerprint FOR this
    /// generator. APPEND-ONLY: stays last.
    pub generator: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalSnapshot {
    pub session: [u8; 16], pub life: u32, pub revision: u64, pub window_event: u32,
    pub context: crate::progression::GameplayContext, pub bytes: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalAck {
    pub session: [u8; 16], pub life: u32, pub revision: u64, pub window_event: u32,
    pub snapshot: [u8; 32],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersonalSyncPacket { Snapshot(PersonalSnapshot), Applied(PersonalAck) }

/// The rule + generation flags of a world that a joiner needs to generate and
/// behave like the host (v65, gap-audit T2-9). Exactly the `WorldMeta` fields
/// that change terrain output or gameplay rules; the seed, play mode,
/// difficulty and clock travel in their own `JoinAcceptPacket` fields.
/// `commands_enabled` is deliberately NOT carried: on a joiner it would also
/// gate the chat key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldRules {
    /// `WorldMeta.world_type`: `"normal"`, `"flat"`, `"testlab"`, ….
    pub world_type: String,
    /// `WorldMeta.ground`: the flat world's floor block.
    pub ground: String,
    /// `WorldMeta.water_depth`: water layers for `ground = "water"`.
    pub water_depth: u8,
    /// `WorldMeta.is_workshop`: the void Workshop preset.
    pub is_workshop: bool,
    /// `WorldMeta.time_lock`: `"cycle"`, `"day"` or `"night"`.
    pub time_lock: String,
    /// `WorldMeta.mobs_enabled`.
    pub mobs_enabled: bool,
    /// `WorldMeta.explosives_enabled` (Spec 49).
    pub explosives_enabled: bool,
    /// `WorldMeta.fire_spread_enabled`.
    pub fire_spread_enabled: bool,
    /// `WorldMeta.keep_inventory` (#47).
    pub keep_inventory: bool,
    /// `WorldMeta.pace` (Tier 3, T §2.2): 0 no turn, 1 Sprint, 2 Steady, 3 Saga.
    /// Appended last (v102). A joined client only predicts with it; a value above
    /// 3 refuses the join as malformed (`remote_client::join_pace_refusal`).
    pub pace: u8,
}

impl Default for WorldRules {
    /// A fresh world's rules (the `WorldMeta::new` defaults), with an explicit
    /// no-turn pace rather than a read of `WorldMeta::new` (T §2.2).
    fn default() -> Self {
        Self { pace: 0, ..Self::from_meta(&crate::save::WorldMeta::new("")) }
    }
}

impl WorldRules {
    /// The rules a saved world's meta records.
    pub fn from_meta(meta: &crate::save::WorldMeta) -> Self {
        Self {
            world_type: meta.world_type.clone(),
            ground: meta.ground.clone(),
            water_depth: meta.water_depth,
            is_workshop: meta.is_workshop,
            time_lock: meta.time_lock.clone(),
            mobs_enabled: meta.mobs_enabled,
            explosives_enabled: meta.explosives_enabled,
            fire_spread_enabled: meta.fire_spread_enabled,
            keep_inventory: meta.keep_inventory,
            pace: meta.pace,
        }
    }

    /// Write these rules into `meta` (the joiner builds its world meta from
    /// `JoinAcceptPacket` this way). Touches only the fields listed above.
    pub fn apply_to_meta(&self, meta: &mut crate::save::WorldMeta) {
        meta.world_type = self.world_type.clone();
        meta.ground = self.ground.clone();
        meta.water_depth = self.water_depth;
        meta.is_workshop = self.is_workshop;
        meta.time_lock = self.time_lock.clone();
        meta.mobs_enabled = self.mobs_enabled;
        meta.explosives_enabled = self.explosives_enabled;
        meta.fire_spread_enabled = self.fire_spread_enabled;
        meta.keep_inventory = self.keep_inventory;
        meta.pace = self.pace;
    }
}

/// Server → Client (inside `JoinAcceptPacket`): proof of the server's operator
/// identity. Cross-platform wire DTO (no crypto deps) — the native client
/// verifies it via `server_identity::verify_server_proof`; the WASM client can't
/// verify yet (nostr is native-only) and ignores it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerIdentityProof {
    /// The operator-signed attestation event, JSON-encoded.
    pub attestation_json: String,
    /// BIP-340 signature (64 bytes) by the runtime key over the client nonce.
    pub challenge_sig: Vec<u8>,
}

/// Server rejects a join request.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRejectPacket {
    pub reason: String,
}

/// Server → operator-player: a JSON-encoded `ConsoleSnapshot` (Spec B). Carrying
/// JSON (rather than a typed field) keeps the wire forward-compatible as the
/// snapshot grows, and avoids the engine depending on the console types here.
// Constructed by the operator-snapshot send + client route (Spec B owner-boundary
// follow-up B-7a); the wire shape + round-trip are tested now.
#[allow(dead_code)]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OperatorSnapshotPacket {
    pub snapshot_json: String,
}

/// Server → Client: a resource pack the server suggests (Spec 03 §11.6). The
/// client checks its hash-keyed cache, fetches `url` over HTTPS if absent,
/// verifies `sha256`, and prompts the player (Accept/Decline). A `required` pack
/// disconnects a declining player; otherwise declining keeps the current pack.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResourcePackSuggestPacket {
    /// Human-readable pack name for the prompt.
    pub name: String,
    /// HTTPS URL of the pack artifact (a `pack.json` index the client walks).
    pub url: String,
    /// Lowercase hex SHA-256 of the pack artifact, for cache key + integrity.
    pub sha256: String,
    /// Artifact size in bytes (for the prompt + cache accounting); 0 if unknown.
    pub size_bytes: u64,
    /// If true, declining disconnects the player (Spec 03 §11.6 step 4).
    pub required: bool,
}

/// Server → Client: a stack the server picked up on this player's behalf
/// (death-drops phase 2b, v58). The stack rides the same `ItemRef` wire
/// encoding as `EntitySpawn.item_kind`/`item_id` — which only round-trips
/// blocks and materials — plus, since v61, a trailing `full_item` carrying
/// the per-instance fidelity that pair loses (tool type/material/durability,
/// armour slot/material/durability). Plans stay
/// floor-bound on ordinary pickups; v87 creative gives carry a private marker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InventoryGrantPacket {
    /// `item_kind::*` discriminator (`BLOCK` or `MATERIAL` in practice).
    pub item_kind: u8,
    /// Block id / material discriminant per `ItemRef::to_wire`.
    pub item_id: u16,
    /// Units granted (partial pickups grant only what landed server-side).
    pub count: u8,
    /// Full-fidelity payload (v61). `WireItem::None` for blocks/materials,
    /// where the pair above is already lossless. When present it WINS over
    /// the pair on decode. Appended last; `serde(default)` documents the
    /// intent, but the join-time version gate is the real back-compat —
    /// bincode has no field-presence marker, so a v60 peer's shorter stream
    /// would mis-decode, not default.
    #[serde(default)]
    pub full_item: WireItem,
    /// v76 (C3a-fix-1) — the number of this grant as a window event: the
    /// server numbers every change it makes to a joiner's window (1, 2, 3…
    /// per connection) and applies it to its copy only once the client
    /// reports, in a later packet's `events_applied`, that it applied it
    /// too (`window_ops::WindowEvents`). Always non-zero on a grant.
    #[serde(default)]
    pub window_event: u32,
}

// ─── World chat (Phase 2) ───
//
// Native-only: the web build is the anonymous local taster (no sign-in, no
// server-authoritative attribution), so these payload structs must not exist
// in the wasm bundle at all — `tools/smoke/forbidden-symbol.mjs` greps for
// their names. The `PacketType::ChatSay`/`ChatDeliver` *discriminants* stay
// ungated on both targets (see the comment there); only the payload types and
// their users are native-only.

/// Client → Server: what a player typed. The text only — the server decides
/// who it reaches and what it's attributed to; a client-asserted `from`
/// field would be exactly the hole `ChatDeliver` exists to close.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatSayPacket {
    pub text: String,
}

/// Which conversation a delivered line belongs to. `Player` and `Room` render
/// with distinct HUD colours (a room line reads as "from outside the world");
/// `System` is a refusal/rate-limit/notice line, never delivered to anyone but
/// the player it's about.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatWireKind {
    Player,
    Room,
    System,
}

/// Server → Client: one chat line, already permitted for this specific
/// recipient (world-chat tier rule evaluated server-side, per recipient —
/// see `crate::comms`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatDeliverPacket {
    /// The speaker's verified pubkey — `None` only for a `System` line, which
    /// has no speaker.
    pub from_pubkey: Option<[u8; 32]>,
    /// Display fallback, server-chosen (the sender's `ServerPlayer.display_name`)
    /// — never the client's own assertion.
    pub from_name: String,
    pub text: String,
    pub kind: ChatWireKind,
    /// v116 (Tier 3 S17, owner decision 2026-12-08): whether this world's chat is shared with a room
    /// outside the game (`/room join`, world chat §4.6) at the moment the line was sent. Every line
    /// carries it, and the server sends a `System` line to everyone when a room is attached or removed
    /// and to each new joiner while one is attached, so a client always holds the current state.
    pub room_shared: bool,    /// v117 (guardian copy GC-2): the speaker's seat is copied to a grown-up (the server's
    /// `ServerPlayer.chat_copied` at the moment the line was sent, from the speaker's own client).
    /// The client draws the name mark beside the speaker's name. `false` for System and Room lines.
    pub from_copied: bool,
}

/// Server → Client: per-connection challenge nonce. Sent once immediately
/// after the transport is accepted, before the client builds its
/// `JoinRequestPacket`.
///
/// `nonce_hex` is the lowercase hex of 32 random bytes, matching the
/// `["challenge", <hex>]` tag the client puts on its kind-21236 auth event.
///
/// Phase 4: the client now consumes the nonce — an authenticated join waits for
/// this packet, signs `{nonce, origin}`, and sends the resulting `auth_event`
/// inside its `JoinRequestPacket`.
///
/// v63 (audit fix B): the packet carries NO origin. Until v62 the server sent
/// one and the client signed it verbatim, on the claim that a single-use nonce
/// made that safe. It did not: a malicious host could relay a real host's
/// challenge to a victim and join as them, or send a website origin plus that
/// site's CSRF challenge and get a valid web login signed. The client now builds
/// the origin from its own transport (`signet::join_origin` over the QUIC TLS
/// exporter) and the server recomputes it from its own; a relay sees two
/// different exporters and fails the check.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChallengePacket {
    pub nonce_hex: String,
}

// ─── Input (Client → Server, every tick, unreliable datagram) ───

/// Player input sent from client to server each tick.
/// This is the network-serialized version of PlayerIntent.
///
/// A joiner's position is the server's: the server simulates it from the
/// movement fields below, and the client predicts the same and reconciles
/// against `StateUpdatePacket.last_acked_input` (Spec 04 §5.3). Only a host's
/// own local (position-trusted) slots have `x/y/z` applied as sent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InputPacket {
    /// Client input sequence number: strictly increasing per session (the
    /// server drops replays), and what `last_acked_input` echoes back.
    pub tick: u64,
    /// The client's predicted position after this input. Applied only for
    /// position-trusted local slots; a joiner's is ignored (server-simulated).
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Look direction (absolute, not delta — server doesn't accumulate)
    pub yaw: f32,
    pub pitch: f32,
    /// Health as this client sees it. Applied as sent for a host's own local
    /// (position-trusted) slot. For a joiner the server's copy is the truth
    /// (MP-D2a): this field only reports a death the client's own sim caused
    /// (`<= 0`, MP-A3); its owned changes ride `health_delta`.
    pub health: f32,
    /// Currently held item (block ID or 0)
    ///
    /// Legacy block-only field, kept for back-compat with code that still
    /// reads a bare block id. The tool-capable wire form is the
    /// `held_kind`/`held_id` pair below, resolved client-side from the
    /// active hotbar slot's `Item` via `inventory::item_to_ref().to_wire()`.
    pub held_item: u16,
    /// Tool-capable held-item wire encoding (client-authoritative).
    /// `held_kind` is an `item_kind::*` discriminator, `held_id` the id
    /// within that kind. The server relays these straight onto the
    /// per-player broadcast for server-simulated (remote) players.
    pub held_kind: u8,
    pub held_id: u16,
    /// Movement (analog, -1.0 to 1.0)
    pub move_forward: f32,
    pub move_right: f32,
    /// Actions (booleans, packed as individual fields for clarity)
    pub sprint: bool,
    pub sneak: bool,
    pub jump: bool,
    pub toggle_flight: bool,
    pub break_block: bool,
    pub place_block: bool,
    pub toggle_inventory: bool,
    pub drop_item: bool,
    pub hotbar_slot: Option<u8>,
    /// Block changes this tick (placed or broken blocks)
    pub block_changes: Vec<BlockChange>,
    /// MP-D2a (v68) — the armour points this player is wearing
    /// (`PlayerSlot::total_armour_points`). A joiner's armour lives in its
    /// client-held inventory (CLAUDE.md known debt), so the server, which now
    /// lands mob and lava/fire hits on a joiner's body, is told how much of
    /// each hit armour soaks up. Client-asserted, like `held_kind`: a lying
    /// client could only claim armour it isn't wearing, and until D2a its
    /// health was wholly its own anyway. Ignored for a local slot.
    /// APPEND-ONLY with `health_delta` (bincode is positional). Like every
    /// earlier append, `serde(default)` here documents intent only: a v67
    /// peer's shorter packet would fail to decode, not default, and the
    /// join-time `PROTOCOL_VERSION` gate is the real back-compat (see
    /// `InventoryGrantPacket.full_item` and the test
    /// `state_update_from_a_shorter_older_peer_is_rejected_not_defaulted`).
    #[serde(default)]
    pub armour_points: u8,
    /// MP-D2a (v68) — the change this client made to its own health since its
    /// previous input. A joiner's health is the server's; the server adds this
    /// to its copy when it simulates the input, so the next `StateUpdate`
    /// acknowledging the input (`last_acked_input`) carries it. Fall,
    /// drowning, mob and lava/fire damage are NOT in it: the server applies
    /// those itself. C2a (v73) — and so are eating, regen, starvation, poison
    /// and the sleep heal (the server runs a joiner's metabolism and its item
    /// actions): the server takes a LOSS only, and a reported heal counts as
    /// zero (`server::sanitise_reported_health_change`); a heal the client
    /// shows itself (an op's `/heal` on its own view) does not stick. Zero
    /// from a local slot (its `health` is applied as sent). `serde(default)`:
    /// see `armour_points`.
    #[serde(default)]
    pub health_delta: f32,
    /// v69 (Phase B2a) — how many `ChunkData` packets this client has taken
    /// in since it joined, cumulative. The server's chunk-push credit window
    /// (`chunk_push`) counts a push as in flight until this passes it.
    #[serde(default)]
    pub chunk_ack: u32,
    /// v69 — columns this client let go of (unloaded, discarded), each with
    /// its `chunk_ack` count at that moment. The server takes them out of its
    /// sent-set so it stops sending their changes and pushes them again when
    /// they are back in range. A report is repeated in every input until the
    /// server has applied one that carried it (`last_acked_input`); `as_of`
    /// makes a repeat harmless. Bounded per packet
    /// ([`MAX_CHUNK_DROPS_PER_INPUT`]); the rest go in the next.
    #[serde(default)]
    pub chunk_drops: Vec<ChunkDrop>,
    /// v69 — this client's CURRENT render distance in columns (`0` = not
    /// said / unchanged). The server's chunk-push radius follows it
    /// (`min(this, server limit)`), so lowering it mid-session never leaves
    /// the server pushing columns the client unloads (B2a review MEDIUM-1).
    #[serde(default)]
    pub render_distance: u8,
    /// v71 (Phase B2b) — set once this client found a column it was told is
    /// local whose own generation (a scratch generation, not the column as
    /// it holds it: B2b fix HIGH-1) does not hash as the server's note said
    /// (`ColumnLocalPacket::hash`), then sent in EVERY input for the rest of
    /// the session: a sticky "push me everything" switch (repeating it makes
    /// it survive a lost or budget-dropped input; the server acts on the
    /// first and ignores the rest, and ignores it from a client it never
    /// sent a note). The server logs it as a determinism bug, pushes this
    /// client every column it had noted local and notes no more.
    #[serde(default)]
    pub column_mismatch: Option<ColumnMismatch>,
    /// v72 (C1) — the blocks this client MINED (its survival break arm)
    /// since its previous input, each with the tool it mined with. The
    /// server yields a joiner's break itself (`break_drops`,
    /// granted by `InventoryGrant`), and needs to tell a mined cell from the
    /// other edits that empty a cell (a bucket scoop, an Eraser, a Latent
    /// Print lifted, a piston or keg the client's own machines ran) and to
    /// know the tool: the `held_kind`/`held_id` pair carries no tool type,
    /// and is sampled after the strike wore the tool (the strike that breaks
    /// a pickaxe still yields). The tool is the client's word, like every held
    /// item (BRIDGE: possession check). One tag per mined edit, in the
    /// packet carrying that edit and never another (FU1, C1 verify N4: paired
    /// at the source, `RemoteClient::send_input`); the server gives a cell's
    /// tags, in order, to the edits of that cell that break it, each tag to
    /// one (`HostedServer::classify_joiner_edit`). The server reads at most
    /// [`MAX_MINED_PER_INPUT`], and the client never sends more: edits past
    /// the limit wait for its next input with their tags.
    #[serde(default)]
    pub mined: Vec<MinedBlock>,
    /// v76 (C3a-fix-1) — the highest server window event this client had
    /// applied when it made this input's edits (`window_ops::WindowEvents`):
    /// the server applies its own queued window events up to this number
    /// before it processes the edits, so its copy of the window sees them in
    /// the order the client did. A joined client applies no event while it
    /// holds edits it has not sent (`window_ops::WindowInbox`), so every edit
    /// of one input was made at this one count.
    #[serde(default)]
    pub events_applied: u32,
    /// v76 (C3a-fix-1, C-M1) — parallel to `block_changes`: the hotbar slot
    /// and held item ([`EditHand`]) each edit was made with, recorded when
    /// the edit was made. The server charges a placement to that slot,
    /// wears a break's tool there and classifies the edit by that hand; an
    /// edit past the end of this list (or with a slot of 9 or more) falls
    /// back to the input-level `hotbar_slot` and `held_kind`/`held_id`.
    #[serde(default)]
    pub edit_hands: Vec<EditHand>,
    /// v80 (C3c-1) — the block-edit USES among this input's edits (a bucket
    /// filled or emptied, a seed or reed planted, bone meal, fertiliser,
    /// salt, an Eraser, a rubber tap, a hoe, a door's top half), each with
    /// what it used ([`UseTag`]). The server mirrors each on its copy of the
    /// joiner's inventory by the rule the client ran (`use_edits`), log-only
    /// until C3d. A tag pairs with the LAST edit of its cell in this input:
    /// the client never sends an edit of a cell behind a tagged edit of that
    /// cell in one input (it waits, with its own tag, for the next), and it
    /// counts these tags with `mined`'s against one limit
    /// ([`MAX_MINED_PER_INPUT`], 16 in all; the server reads `mined` first,
    /// then use tags up to it).
    #[serde(default)]
    pub use_tags: Vec<UseTag>,
    /// v101 (off-hand plan, slice 2) — the held item's tool type
    /// ([`HeldWire::tool`]): the `held_kind`/`held_id` pair collapses a
    /// tool to its material tier. Client-asserted, relayed like `held_kind`.
    pub held_tool: u8,
    /// v101 — what this player holds in its off-hand, as the held item is
    /// encoded (`(item_kind, id, tool)`, [`HeldWire`]). Client-asserted and
    /// presentation only (drawing the left hand, a carried light): the
    /// server's possession shadow keeps its own off-hand.
    pub off_kind: u8,
    pub off_id: u16,
    pub off_tool: u8,
    /// v101 (off-hand plan, slice 5) — this player's shield is raised: the use
    /// button is held with a shield in either hand and nothing else to use it
    /// on (`hands::use_hand`). An APPENDED field of 101 (the version is not
    /// released), not a bump. Client-asserted: the server slows the body by it
    /// (the client predicts the same slow-down, `PlayerIntent::guarding`) and
    /// counts the raise itself; it protects only while the server's copy of the
    /// window holds a shield (`ServerPlayer::shield_guard`), so a lying client
    /// gains nothing a modified client could not claim already.
    pub shield_raised: bool,
    /// v103 (pt1124, 0.2.43) — this player is looking through a spyglass: a
    /// held right-click with a spyglass to raise (the shield's rule,
    /// `hands::raised_item`), or the Zoom key with a spyglass in either hand
    /// (`spyglass::look_frame`). APPENDED after `shield_raised`. Client-asserted
    /// and harmless: the server walks the body at sneak speed with no sprint by
    /// it (the client predicts the same, `PlayerIntent::sighting`) and relays it
    /// as `player_flags::SIGHTING`; it never protects and never acts. The zoom
    /// and the lens are the client's own.
    pub spyglass_raised: bool,
    /// v104 (Tier 3 S3, C5; appended, after `spyglass_raised` from v107) — parallel to `block_changes`: the client's FREE CLAIM for each
    /// edit (T §11.3). `true` says the client predicted this placement as free (its Place's `free`
    /// bits and the block's class, `places_client::free_here`) and took nothing for it. The server
    /// reads the claim only for a placement and decides itself: claimed free where the cell is free,
    /// it is free; claimed free where it is not, the edit is refused (`EditRefusal::NotFree`), never
    /// converted to paid; claimed paid, it is paid even where the cell is free. The claim for a break
    /// or a use is `false`, and a `true` on one is ignored. A list whose length differs from
    /// `block_changes` is malformed: every edit of the input is refused.
    pub edit_free: Vec<bool>,
    /// v111 (Tier 3 S8g-2) — fire the grappling hook on THIS input's movement step: the edge
    /// belongs to one step and replays with it (`prediction`), so it rides the movement input,
    /// as the shield's and spyglass's latches do, never an `ItemAction`. The server authorises
    /// it at the step (`GameServer::tick_player_physics`): only with a Grappling Hook in its
    /// copy's EFFECTIVE off-hand, never seated or dead, and only along a finite look. Appended.
    pub grapple_fire: bool,
    /// v111 (Tier 3 S8g-2) — let go of the rope on this input's step. Harmless on a body with no
    /// rope. Appended after `grapple_fire`.
    pub grapple_release: bool,
    /// v111 (Tier 3 S8g-2, fix round B1) — the body epoch this input was authored for: the
    /// `own_body.epoch` its client last heard (0 before any). The server never fires a hook for
    /// an input of another epoch (`hosted_server`, at intake): a shot authored before a death,
    /// respawn, seat, dismount or night in bed and arriving after it never attaches. Appended
    /// after `grapple_release`.
    pub body_epoch: u32,
    /// v117 (guardian copy GC-2): this seat's chat is copied to a grown-up now (the client's
    /// `guardian_copy.is_on()`, sent every input so it follows the copy turning on or off). Client
    /// asserted: it only ever adds the name mark, never hides one. Appended after `body_epoch`.
    pub chat_copied: bool,
}

impl InputPacket {
    /// Tier 3 S3 (C5) — every edit claimed paid: `edit_free` as long as `block_changes`, all `false`.
    /// For a sender that makes no free claim (a test's hand-built input): a list of any other length
    /// makes the input's edits malformed (`edit_free`).
    #[cfg(test)]
    pub fn with_paid_claims(mut self) -> Self {
        self.edit_free = vec![false; self.block_changes.len()];
        self
    }
}

/// v76 (C3a-fix-1) — one edit's hand ([`InputPacket::edit_hands`]): the
/// hotbar slot it was made at (below 9), then the held item's `ItemRef`
/// wire pair (`item_kind`, id), as `InputPacket.held_kind`/`held_id`
/// encode it. v101 (off-hand plan, slice 2) — then the hand
/// ([`crate::hands::Hand`]): `Off` says the edit was made with the
/// off-hand item (a torch placed while holding a pickaxe), and the pair is
/// that item; the slot is still the selected hotbar slot, which an
/// off-hand edit does not touch.
pub type EditHand = (u8, u8, u16, crate::hands::Hand);

/// On a stamped hotbar slot (0–8), this bit identifies a hand placement.
/// An unstamped edit still uses the input's legacy hand and slot rules.
pub const EDIT_HAND_PLACEMENT: u8 = 0x80;

/// A local column whose generation differed from the server's (v71, Phase
/// B2b): which one, the hash the server's note carried and the hash of the
/// client's own generation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnMismatch {
    pub cx: i32,
    pub cz: i32,
    /// `ColumnLocalPacket::hash`: the server's column, as generation makes it.
    pub server_hash: u32,
    /// The same hash over the client's own scratch generation of the column.
    pub client_hash: u32,
}

/// Most tags the server reads from one `InputPacket` — [`MinedBlock`]s and
/// (C3c-1, v80) [`UseTag`]s together, the mined ones first (a survival break
/// takes at least a tick and a use has an 8-tick cooldown, so one or two is
/// the norm) — its DoS guard. An honest client never sends more (it holds the
/// edits past the limit back for its next input, tags and all), so only a
/// modified client's extra tags are ever ignored.
pub const MAX_MINED_PER_INPUT: usize = 16;

/// C3c-1 (v80) — a block-edit use a joiner made ([`InputPacket::use_tags`]):
/// its cell (the edit's), the use's kind (`use_edits::UseKind`, a `u8`
/// on the wire, append-only), and the hand BEFORE the use, stamped where
/// the use was made (the edit's [`EditHand`] is stamped later, after the
/// use spent its item): the hotbar `slot`, the item it consumed (`used`,
/// count 1; `None` when it consumed nothing: a rubber tap, a hoe, an
/// Eraser, a door's top half) and the tool it wore (`tool`, a hoe's or an
/// Eraser's state before the use; `WireItem::None` otherwise).
///
/// C3c-1-fix (v82) — appends `unfit`: how many of the use's product the
/// client's bag could NOT take (its `add_item` leftover: 0 or 1; always 0 for
/// a use that makes nothing). A joined client spills nothing of its own; the
/// server spawns exactly `unfit` of the product as a real ground item at the
/// joiner and its copy adds `product − unfit` (`use_edits::settle`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseTag {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub kind: u8,
    pub slot: u8,
    pub used: WireSlot,
    pub tool: WireItem,
    pub unfit: u8,
    /// v101 (off-hand plan, slice 2) — the hand the use was made with:
    /// `Off` pays `used` from the off-hand first and wears `tool` there.
    pub hand: crate::hands::Hand,
}

/// C3c-1-fix (v82) — the server refused one of this client's use-tagged
/// edits ([`StateUpdatePacket::refused_uses`]): the edit's cell, the use's
/// kind (`use_edits::UseKind`, as [`UseTag::kind`]) and why, as an
/// `item_actions::ItemNote` code (`OutOfReach` for reach; `NotHere` for the
/// play mode, a plot, an economy block or bedrock; `None`, silent, for the
/// rest). The edit itself comes back as a plain block change (the send-back);
/// the honest client undoes its own use from its OWN record of it — the cost
/// it spent back, the product that landed taken back — never from this
/// notice's content (`use_edits::SentUses`).
///
/// Since v121 also a refused Foundation Stone or Keystone placement (`kind` 255,
/// `hosted_server::works_edit::PLACEMENT_NOTICE`, no use): there is nothing to undo, only the note to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusedUse {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub kind: u8,
    pub note: u8,
}

/// C3c-1 — the tag one edit travels with, client side and in the server's
/// edit queue: a break's [`MinedBlock`] or a use's [`UseTag`]. Never on the
/// wire as such: [`InputPacket`] carries the two kinds as two lists
/// (`mined`, `use_tags`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditTag {
    Mined(MinedBlock),
    Use(UseTag),
}

impl EditTag {
    pub fn mined(&self) -> Option<&MinedBlock> {
        match self {
            EditTag::Mined(m) => Some(m),
            EditTag::Use(_) => None,
        }
    }

    pub fn use_tag(&self) -> Option<&UseTag> {
        match self {
            EditTag::Use(u) => Some(u),
            EditTag::Mined(_) => None,
        }
    }
}

/// A block a joiner mined (v72, C1): its cell and the tool in hand for the
/// strike (`WireItem::Tool`, or `WireItem::None` for a bare hand or a
/// non-tool).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinedBlock {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub tool: WireItem,
}

/// Most [`ChunkDrop`]s one `InputPacket` carries (12 bytes each).
pub const MAX_CHUNK_DROPS_PER_INPUT: usize = 512;

/// A column a joiner discarded (v69, Phase B2a). `as_of` is its `chunk_ack`
/// count when it did: every `ChunkData` packet up to that count that touched
/// the column is gone from the client; anything pushed after it is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkDrop {
    pub cx: i32,
    pub cz: i32,
    pub as_of: u32,
}

// ─── State sync (Server → Client, every tick, unreliable datagram) ───

/// Bit flags carried in `PlayerState.flags` describing transient avatar state.
/// Wire-stable bit positions; append only.
pub mod player_flags {
    pub const SWINGING: u8 = 1;
    pub const CROUCHING: u8 = 2;
    pub const ON_GROUND: u8 = 4;
    /// v85 (MP-D2c-1) — on a mount or cart: the position is the seat the
    /// server (or, for a host's own seat, its client) pinned the body to.
    pub const SEATED: u8 = 8;
    /// v101 (off-hand plan, slice 5) — a shield is raised: peers draw the guard
    /// pose. The relayed raise, from the player's latest input flag (a flags bit,
    /// no layout change); presentation only.
    pub const GUARDING: u8 = 0x10;
    /// v103 (pt1124, 0.2.43) — looking through a spyglass: peers draw the arm
    /// raising it to the eye (the spyglass hand, the main hand's first). From the
    /// player's latest `InputPacket.spyglass_raised`; presentation only.
    pub const SIGHTING: u8 = 0x20;
}

/// Per-player state as seen by other clients.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerState {
    pub player_index: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub held_kind: u8,  // item_kind::*
    pub held_id: u16,   // id within kind
    pub anim_state: u8, // locomotion: 0 idle, 1 walk, 2 jump (crouch is player_flags::CROUCHING, can combine)
    pub flags: u8,      // bit0 swinging, bit1 crouching, bit2 on_ground
    /// Skin reference: a `u64` content hash of this player's skin
    /// (`CosmeticDescriptor::skin_key`). `0` = the bundled default skin
    /// (sentinel); any other value identifies a custom skin for matching/
    /// diffing. This carries only the REFERENCE — the skin bytes are delivered
    /// out-of-band (gated; no native upload source today, so native broadcasts
    /// currently send `0`). Foundation for a networked/Signet-verified skin path.
    pub skin_key: u64,
    /// v101 (off-hand plan, slice 2) — the held item's tool type
    /// ([`HeldWire::tool`]), so a remote avatar can draw each tool as itself.
    pub held_tool: u8,
    /// v101 — the off-hand item, as the held item is encoded ([`HeldWire`]).
    /// Presentation only: drawing the left hand and a carried light.
    pub off_kind: u8,
    pub off_id: u16,
    pub off_tool: u8,
}

/// v101 (off-hand plan, slice 2) — one hand's item as the avatar wire carries
/// it: the `ItemRef` pair (`item_kind`, id), plus the tool type byte the pair
/// loses (`inventory::tool_type_to_wire`, the full-fidelity item wire's own
/// append-only table), or [`HeldWire::NO_TOOL`] for anything but a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldWire {
    pub kind: u8,
    pub id: u16,
    pub tool: u8,
}

impl HeldWire {
    /// The tool byte of a hand that holds no tool.
    pub const NO_TOOL: u8 = u8::MAX;
    /// An empty hand.
    pub const EMPTY: HeldWire = HeldWire { kind: item_kind::EMPTY, id: 0, tool: HeldWire::NO_TOOL };

    /// The wire form of what a hand holds (`None`: empty).
    pub fn of(item: Option<&crate::item::Item>) -> Self {
        let Some(item) = item else { return Self::EMPTY };
        // An armour piece and a Plan are not in the `ItemRef` pair (it is the
        // possession claim too): the avatar says them with its own kinds.
        match item {
            crate::item::Item::Armour(piece) => {
                let (id, material) = crate::inventory::held_armour_to_wire(piece);
                return HeldWire { kind: item_kind::ARMOUR, id, tool: material };
            }
            // An avatar needs only the cover. Keep the same content-free
            // discriminator as WireStack and the same fixed hand layout.
            crate::item::Item::Book(b) => return HeldWire { kind: item_kind::BOOK, id: u16::from(b.is_signed()), tool: HeldWire::NO_TOOL },
            crate::item::Item::Plan(_) => return HeldWire { kind: item_kind::PLAN, id: 0, tool: HeldWire::NO_TOOL },
            _ => {}
        }
        let (kind, id) = crate::inventory::item_to_ref(item).to_wire();
        HeldWire { kind, id, tool: crate::inventory::held_tool_to_wire(item) }
    }

    /// The tool type this hand's tool byte names; `None` for a hand without
    /// a tool (whatever the byte), or a byte this build doesn't know (a newer peer: draw it as
    /// the plain tier slab, never guess).
    pub fn tool_type(self) -> Option<crate::crafting::ToolType> {
        // Only a hand that holds a tool says a type: a default-built packet
        // carries tool byte 0 (a pickaxe) beside an empty pair.
        if self.kind != item_kind::TOOL {
            return None;
        }
        crate::inventory::tool_type_from_held_wire(self.tool)
    }

    /// The armour piece this hand holds (`item_kind::ARMOUR`: the id is its slot,
    /// the tool byte its material); `None` for any other hand, and for a slot or
    /// material this build doesn't know (a newer peer: draw nothing).
    pub fn armour(self) -> Option<(crate::armour::ArmourSlot, crate::armour::ArmourMaterial)> {
        if self.kind != item_kind::ARMOUR {
            return None;
        }
        crate::inventory::held_armour_from_wire(self.id, self.tool)
    }

    /// Whether this hand holds a Plan (`item_kind::PLAN`, id 0).
    pub fn is_plan(self) -> bool {
        self.kind == item_kind::PLAN
    }
}

/// Item-kind discriminator for the tool-capable held-item wire encoding.
/// Wire-stable: never renumber, append only.
pub mod item_kind {
    pub const EMPTY: u8 = 0;
    pub const BLOCK: u8 = 1;
    pub const TOOL: u8 = 2;
    pub const MATERIAL: u8 = 3;
    /// C3b-1 — reserved for [`super::WireStack`]: a Plan (id 0). A Plan's
    /// body has no wire form (it can reach about 160 KB): a host's Plan in a
    /// shared container reaches a joiner as this kind and decodes to a
    /// body-less stand-in it can't take (`plan::PlanData::placeholder`).
    /// C3c-3a (v83) — the stack's `full_item` carries the Plan by reference
    /// ([`super::WireItem::Plan`]), which the server decodes to a marker
    /// placeholder where a joiner's own window names it
    /// (`inventory::PlanDecode::Marker`).
    pub const PLAN: u8 = 4;
    /// 2026-11-25 — an armour piece in a hand of the avatar wire
    /// (`PlayerState.held_kind` / `off_kind`, `InputPacket`): `id` is the slot
    /// (`inventory::armour_slot_to_wire`), the tool byte the material
    /// (`armour_material_to_wire`). No layout change: a peer that doesn't know
    /// the kind decodes it to `ItemRef::Empty` and draws an empty hand
    /// (`ItemRef::from_wire`'s `_` arm). It is presentation only: the server
    /// reads a relayed kind 4 or 5 as an empty hand for possession
    /// (`joiner_inventory::Hand::from_wire`), as armour and a Plan always were.
    pub const ARMOUR: u8 = 5;
    /// v119 (Tier 3 books) — on [`super::WireStack`] and [`super::HeldWire`]: a book, id 0 a Book and Quill, id 1
    /// a Written Book. Its pages and writer never cross the wire: it decodes to a body-less stand-in
    /// (`book::BookData::stand_in`) a joiner can neither read nor take out of a shared container,
    /// and it digests content-free (`window::digest_parts`), so the two copies of a window agree.
    pub const BOOK: u8 = 6;
}

/// A reference to an item held by a player, encoded on the wire as a
/// `(kind, id)` pair. `Empty` is canonical `(0, 0)`. This makes the held
/// item tool-capable instead of block-only.
// NOTE: intentionally NOT Serialize/Deserialize — the wire form is always the (held_kind: u8, held_id: u16) pair via to_wire/from_wire, never a bincode enum discriminant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemRef {
    Empty,
    Block(u16),
    Tool(u16),
    Material(u16),
}

impl ItemRef {
    /// Encode to the `(kind, id)` wire pair.
    pub fn to_wire(self) -> (u8, u16) {
        match self {
            ItemRef::Empty => (item_kind::EMPTY, 0),
            ItemRef::Block(id) => (item_kind::BLOCK, id),
            ItemRef::Tool(id) => (item_kind::TOOL, id),
            ItemRef::Material(id) => (item_kind::MATERIAL, id),
        }
    }

    /// Decode from a `(kind, id)` wire pair. Unknown kinds decode to `Empty`.
    pub fn from_wire(kind: u8, id: u16) -> Self {
        match kind {
            item_kind::BLOCK => ItemRef::Block(id),
            item_kind::TOOL => ItemRef::Tool(id),
            item_kind::MATERIAL => ItemRef::Material(id),
            _ => ItemRef::Empty,
        }
    }
}

/// Full-fidelity item payload (death-drops phase 3, v61). Rides alongside the
/// lossy `(item_kind, item_id)` pair on `EntitySpawn` and
/// `InventoryGrantPacket`, carrying the per-instance state the pair throws
/// away: a tool's type + material + remaining durability, and an armour
/// piece's slot + material + durability.
///
/// **Bincode-positional — append-only forever**, exactly like `EntityKind`.
/// `None` MUST stay variant 0 so a payload that carries no extra fidelity
/// (mobs, carts, block/material drops) encodes as the cheapest discriminant.
/// C3c-3a (v83) appends `Plan` (= 3): a Plan by reference, never
/// its body (which can reach about 160 KB).
///
/// The inner fields are plain `u8`s, not the gameplay enums, so a newer peer's
/// unknown tool type or armour tier decodes to "unrecognised" rather than a
/// bincode error. The u8 to enum mapping lives in
/// `inventory::item_to_wire_full` / `inventory::item_from_wire_full` as an
/// explicit match in both directions (no `as`-casts), and an unrecognised byte
/// refuses the whole item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireItem {
    /// No extra fidelity — fall back to the `(item_kind, item_id)` pair.
    #[default]
    None,
    Tool {
        tool_type: u8,
        material: u8,
        durability: u16,
    },
    Armour {
        slot: u8,
        material: u8,
        durability: u16,
    },
    /// C3c-3a (v83) — a Plan, by reference: its `plan::marker`
    /// (SHA-256 of the whole `PlanData`) and whether it is developed. Sent
    /// where a joiner's own window names a Plan (a use tag's `used`,
    /// [`ItemAction::PlanMinted`]; a request's held claim is never read as
    /// one, C3c-3-fix); the server decodes it to a
    /// marker placeholder (`plan::PlanData::marker_placeholder`,
    /// `inventory::plan_from_wire`). `inventory::item_from_wire_full` decodes
    /// it to nothing: a Plan's body never crosses the wire, so a host's Plan
    /// in a shared container, on the ground or in a frame is still the
    /// body-less stand-in (or nothing) it was.
    Plan {
        marker: [u8; 32],
        developed: bool,
    },
}

/// A block change in the world.
///
/// `meta` carries the per-block metadata byte (Spec 48 — facing/state/aux) so
/// directional and stateful blocks (levers, gates, powered rail, lamps) render
/// correctly on the client. `0` for every plain block — the common case.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockChange {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub new_block: u16,
    pub meta: u8,
}

impl BlockChange {
    /// A change carrying an explicit metadata byte.
    ///
    /// The ONLY constructor, on purpose. There used to be a `new` that filled
    /// in `meta: 0` for you, and every caller that reached for it was a caller
    /// that had not thought about the byte — which is how a joiner's Logic Gate
    /// ended up facing north on the host, and how the power sim's lit-twin
    /// swaps wiped a Windmill's facing for everyone. Callers that hold a
    /// `World` should not use this directly either: `game_loop::broadcast_change`
    /// (client) and `power::swap_and_broadcast` (sim) read the byte back off
    /// the world, which is the only way to be sure it is right. A literal `0` is
    /// correct for AIR and for a test fixture, and should be conspicuous
    /// anywhere else.
    pub fn with_meta(x: i32, y: i32, z: i32, new_block: u16, meta: u8) -> Self {
        BlockChange { x, y, z, new_block, meta }
    }
}

/// Client → Server: "I right-clicked the power device in this cell."
///
/// The sibling of a block change, and deliberately much thinner than one: a
/// block change asserts the resulting block AND its metadata byte, because the
/// client is the only one that knows what the player was holding. A device
/// interaction asserts nothing at all. The host looks up the device standing at
/// `pos`, decides what a right-click means for that kind (latch a Lever, pulse
/// a Button, wind a Hand Crank, rotate a Mirror) via the same
/// `power::interact_device` the single-player client calls, and broadcasts the
/// result on the normal block-change path. A client that lies can only ask for
/// a cell — never for an outcome.
///
/// 12 bytes on the wire; `safe_deserialize`'s `MAX_PACKET_SIZE` cap applies as
/// it does to every other packet. Fuelling a Steam Generator is NOT on this
/// packet: taking the fuel would have to come out of the server's copy of the
/// player's inventory, and remote inventories are still client-authoritative
/// (CLAUDE.md known debt). See `power::interact_device`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DeviceInteractPacket {
    /// The block cell the player right-clicked, in world coordinates.
    pub pos: (i32, i32, i32),
}

// ─── Joiners act on the server's entities (MP-D2b, v70) ───────

/// Client → Server: swing at the server entity `entity` (MP-D2b).
///
/// Everything here is the client's word, and the server believes only what it
/// cannot check yet: the item in hand (`held_*`, BRIDGE until phase C makes a
/// joiner's inventory server-authoritative). The target must exist and be
/// alive, its centre within `combat::ATTACK_REACH` +
/// `hosted_server::ATTACK_REACH_TOLERANCE` of the eye of the body the SERVER
/// holds, and the swing off the server's cooldown. A critical hit is the
/// server's call too (its body airborne), so the packet carries no crit flag.
/// Damage, knockback, the sweep and `LastAttacker` are `combat::strike`, the
/// code single-player runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EntityAttackPacket {
    /// Client request number, echoed in the `InteractOutcome`. Per
    /// connection, any value; the client matches its own pending list.
    pub seq: u32,
    /// The target's `ProtocolId` (from the entity diff).
    pub entity: u32,
    /// The held item, `ItemRef` wire pair + full fidelity (`WireItem`), as
    /// `InventoryGrantPacket` encodes it. Empty hand = `item_kind::EMPTY`.
    pub held_kind: u8,
    pub held_id: u16,
    pub held_full: WireItem,
    /// Sprinting: the extra knockback.
    pub sprint: bool,
    /// Sneaking: a deliberate hit on the player's own pet (no friendly-fire
    /// shield), as in single-player.
    pub sneak: bool,
    /// v76 (C3a-fix-1, C-L2) — the hotbar slot the weapon was in when the
    /// swing was made. The server wears its copy of the weapon there if that
    /// slot still holds it, else the first slot that does
    /// (`joiner_actions::where_now`) — the slot the client's own wear
    /// starts from.
    pub hotbar_slot: u8,
    /// v76 — the highest window event the client had applied when it sent
    /// this ([`InputPacket::events_applied`]).
    pub events_applied: u32,
}

/// What an [`EntityInteractPacket`] asks for (MP-D2b). Wire-stable, append
/// only. v85 (MP-D2c-1) appends `Mount`. Trading is not here (D2c-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InteractKind {
    /// The species' breeding food on an adult: love mode.
    Feed,
    /// Taming food (companion food, a Cat Treat, a Bone, Mixed Berries).
    Tame,
    /// Shears on a sheep.
    Shear,
    /// A bucket on a cow.
    Milk,
    /// A Lead on a passive mob.
    LeadAttach,
    /// Take a Lead off a tethered mob (it comes back via `InventoryGrant`).
    LeadDetach,
    /// Empty hand on the player's OWN pet: sit / follow (wolf, Nostrich) or
    /// the companion's command cycle.
    SitToggle,
    /// A Lead on the fence post at `post` (review D2b B3): the player's own
    /// leashed mob nearest the post (within 4 blocks) is tied to it instead,
    /// using the already attached Lead. Names no entity — the
    /// request's `entity` is ignored; the server picks the mob.
    LeadToPost { post: [i32; 3] },
    /// v85 (MP-D2c-1) — ride the request's `entity`: a rideable mob
    /// (`mob::is_rideable`) or a parked rail cart, which nobody rides, in
    /// reach. The server seats the joiner (`ServerPlayer::riding`) and steers
    /// the mount from its input each tick; `StateUpdatePacket.own_riding`
    /// says it is on. On a cart it is single-player's cart click: the cart is
    /// dispatched (the depot's freight aboard) and the joiner is seated only
    /// when its hand is empty. Takes nothing from the hand.
    Mount,
}

/// Client → Server: a one-shot right-click on the server mob `entity`
/// (MP-D2b). Validated like [`EntityAttackPacket`] (alive, reach from the
/// server's body, rate), then run through `mob_interact`, the functions
/// single-player's right-click runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntityInteractPacket {
    pub seq: u32,
    pub entity: u32,
    pub kind: InteractKind,
    /// The held item (see [`EntityAttackPacket::held_kind`]).
    pub held_kind: u8,
    pub held_id: u16,
    pub held_full: WireItem,
    /// The hotbar slot the item is in — echoed so a client can tell which
    /// stack an accepted outcome consumes from (the server does not read it).
    pub hotbar_slot: u8,
    /// Sneaking (the horse family's breeding feed is a sneak gesture).
    pub sneak: bool,
    /// v76 — the highest window event the client had applied when it sent
    /// this ([`InputPacket::events_applied`]).
    pub events_applied: u32,
    /// v101 (off-hand plan, slice 2) — the hand the held item is in. `Off`:
    /// `held_*` is the off-hand item, and what an accepted interaction owes
    /// is taken from the off-hand first (`joiner_actions::take_owed_search`).
    pub hand: crate::hands::Hand,
}

/// What an [`ItemActionPacket`] asks for (C2a; C2b `Craft` and `Drop`; v76
/// `GrantUnfit`; v79 `UseBlock`; v81 `Shoot`, `PlaceCart`, `Cast`, `Reel`;
/// v83 `PlanMinted`; v84 `Attach`, `Detach`; v86 `OpenGrave`; v87 `CreativeGive`;
/// v100 `SiteBoard`). Wire-stable, APPEND ONLY: Eat = 0,
/// Sleep = 1, Craft = 2, Drop = 3, GrantUnfit = 4, UseBlock = 5, Shoot = 6,
/// PlaceCart = 7, Cast = 8, Reel = 9, PlanMinted = 10, Attach = 11, Detach = 12,
/// OpenGrave = 13, CreativeGive = 14, SiteBoard = 15, Hearth = 16 (v103), PlanCopy = 17 (v111)
/// (pinned on the wire bytes by `item_action_packets_round_trip`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ItemAction {
    /// Eat one of the food in hotbar slot `hotbar_slot`. The held claim
    /// mirrors [`EntityInteractPacket`]'s (`held_kind` / `held_id` pair plus
    /// `held_full`): the food is the client's word until the shadow
    /// inventory is enforced (C3); the server takes it from its shadow.
    Eat { hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// Sleep in the bed at `bed`: the server checks the bed, its reach from
    /// the server body, the night and once a night, then sets the spawn point
    /// there and heals the body to full. It never skips the night.
    Sleep { bed: [i32; 3] },
    /// C2b (v74) — the client crafted once from this grid (row-major, as it
    /// stood BEFORE the craft consumed it), each cell an `(item_kind,
    /// item_id)` pair; `table` is the crafting table the 3×3 grid was opened
    /// from. **Unused since v75 (C3a-2a):** the craft is the window's result
    /// click, sent as a `WindowOp`. Kept because this enum is append-only; a
    /// v75 client never sends it, and a v75 server ignores it and tallies it
    /// (`PossessionTally::crafts_ignored`).
    Craft { grid: [(u8, u16); 9], table: Option<[i32; 3]> },
    /// C2b — the client Q-dropped one of the item in hotbar slot
    /// `hotbar_slot` (the held claim mirrors `Eat`'s). It spawned nothing
    /// itself: the server spawns the claimed item, full fidelity from
    /// `held_full`, as a real ground item everyone sees. Fire-and-forget,
    /// paced by the server's drop bucket (`item_actions::DropBucket`).
    Drop { hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// v76 (C3a-fix-1, D-M2) — `count` of the stack granted by window event
    /// `event` (an `InventoryGrant`) didn't fit the client's inventory. The
    /// client spills nothing itself: the server takes that part back out of
    /// its copy of the window and spawns it as a real ground item at the
    /// joiner's feet, which everyone can see and pick up. Never more than the
    /// grant gave (the server clamps it). Fire-and-forget (no outcome).
    GrantUnfit { event: u32, count: u8 },
    /// C3b-2 (v79) — right-click the composter, drying rack, campfire, item
    /// frame or bee hive at `cell` with what is in hotbar slot `hotbar_slot`
    /// (the held claim mirrors `Eat`'s). The server applies the shared rule
    /// (`block_use`) to its REAL block entity and answers with an
    /// `ItemActionOutcome`: what the hand pays (`consume_held`, or
    /// `wear_held` for shears) is a numbered window event, and what the
    /// player gains rides `InventoryGrant`s. The client changes nothing
    /// until then.
    UseBlock { cell: [i32; 3], hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// C3c-2 (v81) — shoot the bow or slingshot in hotbar slot `hotbar_slot`
    /// (the held claim mirrors `Eat`'s) along `yaw` / `pitch` (the client's
    /// camera), drawn for `charge` ticks (clamped to the weapon's maximum,
    /// `shot::launch`). The server spends one ammo by the shared search
    /// (`shot::ammo_for`, an owed take), wears the weapon (`wear_held`) and
    /// spawns the real projectile in ITS world, from ITS position for this
    /// player at eye height. The client spawns nothing: it sees the shot as
    /// the server's projectile (`remote_entities::RemoteProjectiles`).
    Shoot {
        weapon: ShotWeapon,
        hotbar_slot: u8,
        held_kind: u8,
        held_id: u16,
        held_full: WireItem,
        yaw: f32,
        pitch: f32,
        charge: u16,
    },
    /// C3c-2 (v81) — place the cart item in hotbar slot `hotbar_slot` on the
    /// rail at `cell`: the server checks the rail and ITS entities for a cart
    /// there (`cart::cart_here`), spawns the cart of the item's hull
    /// (`cart::cart_hull_for_item`) and takes the item (owed). The client
    /// spawns nothing: it sees the cart through the entity mirror.
    PlaceCart { cell: [i32; 3], hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// C3c-2 (v81) — cast the fishing rod in hotbar slot `hotbar_slot`: the
    /// server looks for water along the cast from ITS position and look for
    /// this player (`fishing::finds_water`), records the cast and draws the
    /// bite's wait on its own seed (`ItemActionOutcomePacket::bite_after`).
    Cast { hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// C3c-2 (v81) — reel the line in: after the server's bite, the server
    /// rolls the catch on its own seed (`fishing::roll_catch`) and grants it,
    /// and the rod wears (`wear_held`). Before the bite nothing is caught or
    /// spent; with no cast recorded it is refused.
    Reel { hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// C3c-3a (v83) — the client minted a Plan in its own
    /// window (it already holds it): `source` is `plan_mint::MintSource`
    /// (CaptureCommit = 0, CaptureArt = 1, a `u8`, append-only); `x, y, z`
    /// and `face` (`mesh::Face::index`) are the capture's clicked cell and
    /// face (a commit's stamped tile, Top); `hotbar_slot` is the hand the
    /// mint was made from; `spent` is what it took from that hand, read
    /// BEFORE the take (a `CaptureArt`'s one Blueprint Paper; `None` for a
    /// commit, whose paper was spent when it was laid); `plan` is the Plan
    /// minted, as [`WireItem::Plan`]. The server mirrors it on its copy of
    /// the joiner's window by the client's steps in the client's order (add
    /// the marker placeholder by `Inventory::add_item`, then the owed take
    /// of `spent`), log-only. Never answered (as `Drop`); it is routed and
    /// ordered as `Drop` is.
    PlanMinted {
        source: u8,
        x: i32,
        y: i32,
        z: i32,
        face: u8,
        hotbar_slot: u8,
        spent: WireSlot,
        plan: WireItem,
    },
    /// C3c-3b (v84) — paint the wallpaper, or lay the blank Blueprint Paper,
    /// in hotbar slot `hotbar_slot` (the held claim mirrors `UseBlock`'s) on
    /// face `face` (`mesh::Face::index`) of the block at `x, y, z`. The
    /// server judges it by the shared rule (`blueprint_attach::attach_rule`:
    /// a solid block, a bare face, blank paper on a Top face only) plus its
    /// body's reach and the plot rules, sets the attachment in ITS world and
    /// takes the item (an owed take; none in creative). Answered with an
    /// `ItemActionOutcome`; the client changes nothing itself and sees the
    /// attachment through `StateUpdatePacket::attachment_changes`.
    Attach { x: i32, y: i32, z: i32, face: u8, hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// C3c-3b (v84) — peel the wallpaper or blank paper off face `face` of
    /// the block at `x, y, z`. The server removes it from its world and
    /// grants what it recovers to (`blueprint_attach::recovered_item_for`,
    /// an `InventoryGrant`). A laid Blueprint is refused (C3c-3r). Claims
    /// nothing; answered with an `ItemActionOutcome`.
    Detach { x: i32, y: i32, z: i32, face: u8 },
    /// Retrieve a shared grave within server-body reach.
    OpenGrave { x: i32, y: i32, z: i32 },
    /// v87 — Explorer give, authorised only in server creative mode.
    CreativeGive { item: WireStack },
    /// v100 (living world Tier 2 S7) — an op on the Site Board at `pos`: add a
    /// job, tick or untick a task, take one off (`site_board::Op`; the jobs are
    /// numbers, never text). The server checks its body's reach and that the cell
    /// is a Site Board on ITS world, applies the one rule (`site_board::use_board`)
    /// and answers with an `ItemActionOutcome`; the board's new list reaches every
    /// client holding the chunk as a `BlockView::SiteBoard`. Anyone may do any op.
    /// Claims nothing from the hand.
    SiteBoard { pos: [i32; 3], op: crate::site_board::Op },
    /// v103 (Tier 3 S2, step B5a) — an op on the Hearth at `cell`: today only
    /// [`HearthOp::Welcome`], a person of the place welcoming the present guest `token`
    /// names (T §7.3, §11.3). The authority decides everything (`places::standing::welcome`:
    /// standing on, a standing Place's Hearth at `cell`, the asker a member within reach, the
    /// token in the guest list built now) and answers with an `ItemActionOutcome`; anything
    /// else is refused with the one note `ItemNote::NoSuchGuest`. Claims nothing from the
    /// hand, predicts nothing: the new membership shows with the next `HearthReply`.
    Hearth { cell: [i32; 3], op: crate::hearth_wire::HearthOp },
    /// v111 (Tier 3 S6b-1) — take a copy of the Plan behind the Architect Plaque at `cell`, spending
    /// the one-use offer the read numbered `read_seq` opened (packet 81, `plan_body_wire`). `marker`
    /// is the canonical unmarked copy's marker the head named, `free` the price the head quoted, and
    /// `hotbar_slot` the selected slot (the hand is always the main hand). The authority judges it
    /// against its own offer and world; a take with no live offer that matches is refused with
    /// `ItemNote::LookAgain` and pays nothing.
    PlanCopy { read_seq: u32, cell: [i32; 3], marker: [u8; 32], free: bool, hotbar_slot: u8 },
    /// v113 (Tier 3 S9-9, built as v111 on `tier3-s9`) — a joiner's op on the Great Work at the Foundation Stone `stone`
    /// (`works_wire::WorkItemOp`), from the window it opened under `opening` (packet 85). An op that
    /// names an `offer` is served only when `opening` and `offer` both match the seat's open view,
    /// else `ItemNote::LookAgain`. A `RaiseAgain` is refused `NotAgain`. Served by the same `works::`
    /// functions a local seat calls. Moves no item and predicts nothing, but for `BuildStage` (v121: it
    /// names the stone view's offer), whose price leaves the bag as a `PlanBuild`'s does. Index 18, after S6b-1's `PlanCopy` = 17 (it was 17, after `Hearth`
    /// = 16, on `tier3-s9`, and moved at the merge under protocol 113).
    Work { stone: [i32; 3], opening: u32, op: crate::works_wire::WorkItemOp },
    /// v114 (Tier 3 S6b-2) — start an auto-build of the Plan this seat uploaded on packet 86 under
    /// `upload_seq`, at `anchor` turned `rot` (0..=3), spending the one-use offer its `Ready` opened.
    /// `marker` is the admitted body's marker the `Ready` named, `quote` the
    /// `plan_upload_wire::quote_digest` of the rows it quoted (the press buys the price it was shown),
    /// `hotbar_slot` the selected slot. Fixed size: no rows travel. The authority rejudges everything
    /// and commits in one call; a press with no live matching offer is `ItemNote::LookAgain`.
    PlanBuild { upload_seq: u32, anchor: [i32; 3], rot: u8, marker: [u8; 32], hotbar_slot: u8, quote: [u8; 32] },
    /// v115 (Tier 3 S8b P1) — place the Blimp Envelope claimed from `hotbar_slot` as an empty blimp
    /// standing at `cell` (= 20). Judged as `PlaceCart` is: reach, play mode, plot and Place, the hull
    /// clear (`blimp::can_place`), and an owed take; an Envelope is never believed.
    PlaceBlimp { cell: [i32; 3], hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem },
    /// v120 — stop one Auto build (21). Only an open chest's single-use
    /// ticket travels back. The server owns both the lock and the chest.
    PlanStop { ticket: [u8; 16] },
}

/// C3c-2 (v81) — the weapon an [`ItemAction::Shoot`] fires. Wire-stable,
/// APPEND ONLY: Bow = 0, Slingshot = 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShotWeapon {
    /// An arrow (`MaterialId::Arrow`).
    Bow,
    /// A rubber ball (`MaterialId::RubberBall`).
    Slingshot,
}

/// Wire index of an [`ItemAction`] variant the server reads before decoding
/// (bincode writes it as a `u32` right after the packet's `seq`,
/// [`peek_item_action_variant`]). The order is Eat = 0, Sleep = 1, Craft = 2,
/// Drop = 3, GrantUnfit = 4 (v76), UseBlock = 5 (v79), Shoot = 6,
/// PlaceCart = 7, Cast = 8, Reel = 9 (v81), PlanMinted = 10 (v83), Attach = 11,
/// Detach = 12 (v84), OpenGrave = 13, CreativeGive = 14, SiteBoard = 15 (v100),
/// Hearth = 16 (v103), PlanCopy = 17 (v111), pinned by `item_action_packets_round_trip`.
pub mod item_action_variant {
    /// `ItemAction::Drop`, paced by the joiner's drop bucket.
    pub const DROP: u32 = 3;
}

/// C2b — the variant index of an `ItemActionPacket` payload without decoding
/// it ([`item_action_variant`]): the `u32` after the leading `seq`. `None`
/// when the payload is shorter than that.
pub fn peek_item_action_variant(payload: &[u8]) -> Option<u32> {
    payload.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Client → Server: one item action (C2a, `PacketType::ItemAction`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemActionPacket {
    /// The client's request number, echoed in the outcome. Shares its
    /// sequence with `EntityAttack` / `EntityInteract` (`joiner_actions`).
    /// A `Craft`, `Drop`, `GrantUnfit` or `PlanMinted` takes a number too,
    /// and is never answered.
    pub seq: u32,
    pub action: ItemAction,
    /// v76 — the highest window event the client had applied when it sent
    /// this ([`InputPacket::events_applied`]).
    pub events_applied: u32,
    /// v101 (off-hand plan, slice 2) — the hand the action's held item is
    /// in (one field for every variant: the variant bytes stay where
    /// `peek_item_action_variant` reads them). `Off`: the claim
    /// (`held_*`) is the off-hand item and what the action owes is taken
    /// from the off-hand first; `hotbar_slot` stays the selected slot. A
    /// `Shoot`'s ammo is searched off-hand first whatever the hand. Read
    /// only by the variants that claim a held item.
    pub hand: crate::hands::Hand,
}

/// One window op (C3a-2a, [`WindowOpPacket`]). Wire-stable, APPEND ONLY:
/// Click = 0, OpenPlayer = 1, OpenTable = 2, SetAutoRefill = 3, (C3b-1)
/// OpenContainer = 4, Container = 5 (pinned by `window_op_packets_round_trip`
/// and `container_packets_round_trip`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WireWindowOp {
    /// A click on the window (`window::WindowClick`, itself append-only):
    /// the server applies `window::apply` to its copy, at its station, from
    /// its body.
    Click(crate::window::WindowClick),
    /// The client opened its own 2×2 inventory screen (E): the server's
    /// station is the player's grid.
    OpenPlayer,
    /// The client opened the crafting table at `cell` (only while it is in
    /// reach, `window::table_in_reach`): the server's station is that table.
    OpenTable { cell: [i32; 3] },
    /// The client's auto-refill setting (`Inventory::auto_refill`), sent at
    /// join and whenever it changes: a placement refills the hotbar on both
    /// sides by the same rule.
    SetAutoRefill { on: bool },
    /// C3b-1 — the client right-clicked the container at `cell` (a chest of
    /// any tier, a dispenser or dropper, a furnace lit or not) and asks to
    /// open the server's real one. Nothing opens until the server answers
    /// with [`ContainerOpenedPacket`]; the window doesn't change.
    OpenContainer { cell: [i32; 3] },
    /// C3b-1 — a click on the open container's screen
    /// (`container_window::ContainerClick`, itself append-only): the client
    /// applied `container_window::apply_container` to its mirror and its
    /// window, and the server applies the same rule to the real container
    /// and its copy of the window. The digest covers the container.
    Container(crate::container_window::ContainerClick),
}

/// C3b-1 — the most slots one container shows: the largest chest tier
/// (`chest::ChestTier::Satori`, 8 rows of 9).
pub const MAX_CONTAINER_SLOTS: usize = 72;

/// C3b-1 — the most slots one [`WindowSlotSetPacket`] names (and one
/// container op reports touched): a whole container, the 36 slots, the 4
/// armour slots, (v101) the off-hand, the cursor and the 9 grid cells.
pub const MAX_WINDOW_SLOTS: usize = MAX_CONTAINER_SLOTS + 36 + 4 + 1 + 1 + 9;

/// C3b-1 — one slot of a joiner's window, as a correction or a push names
/// it, and as a container op reports it touched. Wire-stable, APPEND ONLY:
/// Inv = 0, Armour = 1, Cursor = 2, Grid = 3, Container = 4, (v101)
/// Offhand = 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WireWindowSlot {
    /// Inventory slot 0..36.
    Inv(u8),
    /// Armour slot `ArmourSlot as usize`, 0..4.
    Armour(u8),
    /// The stack on the cursor.
    Cursor,
    /// Crafting-grid cell `(row, col)`.
    Grid(u8, u8),
    /// Slot of the open container: a chest's index, or a furnace's input (0),
    /// fuel (1) and output (2).
    Container(u8),
    /// v101 (off-hand plan, slice 2) — the off-hand.
    Offhand,
}

/// C3b-1 — a full-fidelity stack on the wire: the `(item_kind, item_id)`
/// pair (`inventory::item_to_ref`), its count, and the tool/armour state the
/// pair loses (`WireItem`, which wins on decode, as `InventoryGrantPacket`'s
/// does). `item_kind::PLAN` is reserved for a Plan (C3c-3a: its `full_item`
/// is [`WireItem::Plan`], the Plan by marker).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireStack {
    pub item_kind: u8,
    pub item_id: u16,
    pub count: u8,
    pub full_item: WireItem,
}

/// C3b-1 — one window or container slot on the wire: empty, or a stack.
pub type WireSlot = Option<WireStack>;

/// A whole player window: all 36 inventory, 4 armour, cursor and 9 grid slots.
/// Auto-refill and hotbar selection are never replaced. The lock mask and
/// station it carries (v89) are applied only by a Strict session; a Mirror
/// client keeps its own locks and station (C3d run 7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InventorySyncPacket {
    pub window_event: u32,
    #[serde(deserialize_with = "bounded_slot_sets")]
    pub slots: Vec<(WireWindowSlot, WireSlot)>,
    /// v88 (OC) — the window's correction debt the replacement carries
    /// (`container_window::CorrectionDebt`), in live order: each item as a
    /// one-unit [`WireStack`] and the units owed of it. The client's debt
    /// becomes exactly this (empty after a death). At most [`MAX_SYNC_OWED`]
    /// entries, each at least one unit, a count of 1, no Plan, no two equal
    /// (more, or any other, doesn't decode).
    #[serde(deserialize_with = "bounded_owed")]
    pub owed: Vec<(WireStack, u32)>,
    /// v89 (C3d run 6) — the station the replaced window is at (`None`: the
    /// player's own 2×2; `Some(cell)`: a crafting table), which the digest
    /// covers. A Strict client adopts it; a screen its window no longer has
    /// is closed locally, with no `Close` sent. A Mirror client ignores it.
    pub station: Option<[i32; 3]>,
    /// v89 (C3d run 6) — the replaced window's lock mask (bit `i` = slot `i`
    /// locked, slots 0–35). A Strict client installs exactly it; a Mirror
    /// client keeps its own locks. A bit past 35 doesn't apply. Auto-refill
    /// stays each copy's own.
    pub locks: u64,
}

/// v88 (OC) — the most owed entries an [`InventorySyncPacket`] carries (and
/// a joiner save holds, `container_window::MAX_CARRIED_DEBT`).
pub const MAX_SYNC_OWED: usize = 256;


/// C3b-1 — a furnace's progress as its screen draws it (the bars), sent with
/// [`ContainerOpenedPacket`] and with each push while the furnace cooks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FurnaceView {
    pub smelt_progress: u32,
    pub smelt_total: u32,
    pub fuel_ticks_remaining: u32,
    pub lit: bool,
}

impl FurnaceView {
    /// The progress `furnace` shows.
    pub fn of(furnace: &crate::furnace::FurnaceData) -> Self {
        FurnaceView {
            smelt_progress: furnace.smelt_progress,
            smelt_total: furnace.smelt_total,
            fuel_ticks_remaining: furnace.fuel_ticks_remaining,
            lit: furnace.lit,
        }
    }

    /// Show this progress on a mirror `furnace` (its slots stay as they are).
    pub fn apply_to(self, furnace: &mut crate::furnace::FurnaceData) {
        furnace.smelt_progress = self.smelt_progress;
        furnace.smelt_total = self.smelt_total;
        furnace.fuel_ticks_remaining = self.fuel_ticks_remaining;
        furnace.lit = self.lit;
    }
}

/// C3b-1 — why a container didn't open for a joiner. Wire-stable, APPEND
/// ONLY: OutOfReach = 0, Protected = 1, NotAContainer = 2, NotInWorld = 3.
/// The client toasts "You can't open that here." for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpenRefusal {
    /// Beyond the block reach of the server's body
    /// (`item_actions::cell_in_reach`).
    OutOfReach,
    /// The world's play mode forbids it, or it stands in a plot the joiner
    /// doesn't own (`HostedServer::remote_may_touch`).
    Protected,
    /// The cell holds no chest, dispenser, dropper or furnace.
    NotAContainer,
    /// The joiner isn't in the world, or is dead.
    NotInWorld,
    /// C3d Strict (v89, run 5): the opened view doesn't fit the joiner's
    /// window-event budget right now. Nothing opened.
    TooLarge,
}

/// Server → Client (C3b-1, `PacketType::ContainerOpened`): the answer to
/// `WireWindowOp::OpenContainer`. Opened: `kind` and `slots` are the server's
/// real container at `cell` (a furnace's slots are input, fuel and output,
/// with `furnace` its progress), and the client's screen opens on a mirror of
/// them. Refused (`refused` set): `kind`, `slots` and `furnace` mean nothing,
/// and nothing opens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContainerOpenedPacket {
    pub cell: [i32; 3],
    pub kind: crate::container_window::ContainerKind,
    /// At most [`MAX_CONTAINER_SLOTS`] (more doesn't decode).
    #[serde(deserialize_with = "bounded_container_slots")]
    pub slots: Vec<WireSlot>,
    pub furnace: Option<FurnaceView>,
    pub refused: Option<OpenRefusal>,
    /// v78 (C3b-fix-a, C-M1) — an opened container is a numbered window
    /// event (`window_events`): the first container view the server sent,
    /// applied in arrival order with the other carriers and reported back
    /// in `events_applied`, so the server knows exactly which view each of
    /// the client's container ops was predicted on. 0 for a refusal.
    pub window_event: u32,
    /// v120 — only for this starter on a Mirror seat at an ordinary chest.
    pub plan_stops: crate::plan_stop::Offers,
}

/// C3b-1 — `WindowSlotSetPacket::reason` values.
pub mod slot_set_reason {
    /// A container op's result differed from the client's (someone else got
    /// there first, or the server refused it): the REAL values of the
    /// container slots it involved, and (v78) the player part as an item
    /// delta — the server's re-run of the op over the client's claimed pre-op
    /// player slots (`WindowOpPacket::claims`) and the real container, minus
    /// the client's own prediction over the view it predicted on (R − P), or
    /// for a refused op the prediction undone (−P). Never the server's
    /// drifted copy, and never a slot value.
    pub const CORRECTION: u8 = 0;
    /// What changed in the open container since the last push, made by
    /// anyone but this joiner's own ops: another player, a hopper, the
    /// furnace's cooking, a host's click on its lent world.
    pub const CHANGED: u8 = 1;
}

/// Server → Client (C3b-1, `PacketType::WindowSlotSet`): values for exactly
/// the named CONTAINER slots of the joiner's open container (§3 rule 7:
/// never a whole-window overwrite), and (v78) a correction's change to its
/// own window by item. It is a numbered window event, applied in arrival
/// order with the other window-event carriers (`window_events::WindowInbox`):
/// the client overwrites those container slots in its mirror and resolves
/// the item delta on its window as it is then; nothing is replayed, and a
/// later mismatch is corrected again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSlotSetPacket {
    /// The `op_seq` of the last window op from this client the server had
    /// applied when it sent this.
    pub op_seq_applied: u32,
    /// [`slot_set_reason`]: `CORRECTION` or `CHANGED`.
    pub reason: u8,
    /// Container slots (`WireWindowSlot::Container`) and their real values.
    /// v78 — a set never names a player slot (the client skips one). At
    /// most [`MAX_WINDOW_SLOTS`] (more doesn't decode).
    #[serde(deserialize_with = "bounded_slot_sets")]
    pub sets: Vec<(WireWindowSlot, WireSlot)>,
    /// The open furnace's progress, when the open container is a furnace.
    pub furnace: Option<FurnaceView>,
    /// v77 — the window event this is (`window_events`, as
    /// `InventoryGrantPacket::window_event`): the client applies it in
    /// arrival order with the other carriers and reports it in
    /// `events_applied`. v78 (C-M1) — every set is numbered, a push too: a
    /// container view the client's next op may be predicted on.
    pub window_event: u32,
    /// v78 (C3b-fix-a, C-H1) — a correction's player part, to take: each
    /// `(hint, stack)` is "take `stack.count` of `stack`'s item", from
    /// inventory slot `hint` first, then wherever it is
    /// (`joiner_actions::take_owed_window`); what can't be paid is owed
    /// against the next give of that item (`container_window::CorrectionDebt`).
    /// At most [`MAX_WINDOW_SLOTS`].
    #[serde(deserialize_with = "bounded_takes")]
    pub take: Vec<(u8, WireStack)>,
    /// v78 — a correction's player part, to give: each stack added
    /// (`Inventory::add_item`) after the takes, paying what is owed of its
    /// item first; what doesn't fit is reported back
    /// (`ItemAction::GrantUnfit` naming this event, one per give in order).
    /// At most [`MAX_WINDOW_SLOTS`].
    #[serde(deserialize_with = "bounded_gives")]
    pub give: Vec<WireStack>,
}

fn bounded_takes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(u8, WireStack)>, D::Error> {
    let take = Vec::<(u8, WireStack)>::deserialize(d)?;
    if take.len() > MAX_WINDOW_SLOTS {
        return Err(serde::de::Error::invalid_length(take.len(), &"at most 122 takes"));
    }
    Ok(take)
}

fn bounded_gives<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<WireStack>, D::Error> {
    let give = Vec::<WireStack>::deserialize(d)?;
    if give.len() > MAX_WINDOW_SLOTS {
        return Err(serde::de::Error::invalid_length(give.len(), &"at most 122 gives"));
    }
    Ok(give)
}

fn bounded_container_slots<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<WireSlot>, D::Error> {
    let slots = Vec::<WireSlot>::deserialize(d)?;
    if slots.len() > MAX_CONTAINER_SLOTS {
        return Err(serde::de::Error::invalid_length(slots.len(), &"at most 72 container slots"));
    }
    Ok(slots)
}

/// v88 (OC) — [`InventorySyncPacket::owed`]: refused whole past
/// [`MAX_SYNC_OWED`] entries, or with an entry of 0 units, a count other
/// than 1, a Plan (by kind or by its full item), or two equal entries. (Two
/// that decode to the same item are refused by the client's decode,
/// `CorrectionDebt::from_wire`.)
fn bounded_owed<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(WireStack, u32)>, D::Error> {
    let owed = Vec::<(WireStack, u32)>::deserialize(d)?;
    if owed.len() > MAX_SYNC_OWED {
        return Err(serde::de::Error::invalid_length(owed.len(), &"at most 256 owed entries"));
    }
    for (at, (stack, units)) in owed.iter().enumerate() {
        if *units == 0 || stack.count != 1 {
            return Err(serde::de::Error::custom("an owed entry must be one item and at least one unit"));
        }
        if stack.item_kind == item_kind::PLAN || matches!(stack.full_item, WireItem::Plan { .. }) {
            return Err(serde::de::Error::custom("an owed Plan"));
        }
        if owed[..at].iter().any(|(earlier, _)| earlier == stack) {
            return Err(serde::de::Error::custom("two equal owed entries"));
        }
    }
    Ok(owed)
}

fn bounded_slot_sets<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(WireWindowSlot, WireSlot)>, D::Error> {
    let sets = Vec::<(WireWindowSlot, WireSlot)>::deserialize(d)?;
    if sets.len() > MAX_WINDOW_SLOTS {
        return Err(serde::de::Error::invalid_length(sets.len(), &"at most 122 window slots"));
    }
    Ok(sets)
}

fn bounded_window_slots<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<WireWindowSlot>, D::Error> {
    let touched = Vec::<WireWindowSlot>::deserialize(d)?;
    if touched.len() > MAX_WINDOW_SLOTS {
        return Err(serde::de::Error::invalid_length(touched.len(), &"at most 122 touched slots"));
    }
    Ok(touched)
}

/// Client → Server: one window op (C3a-2a, `PacketType::WindowOp`). A joined
/// client sends one for every window transition it applies, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowOpPacket {
    /// 1, 2, 3… per connection (`RemoteClient`): which op this is.
    pub op_seq: u32,
    pub op: WireWindowOp,
    /// The client's window digest after applying the op
    /// (`window::digest`). The server compares its copy's (log-only).
    pub digest: u32,
    /// v76 (C3a-fix-1) — the highest server window event the client had
    /// applied when it applied this op: the server applies its queued
    /// events up to it first ([`InputPacket::events_applied`]).
    pub events_applied: u32,
    /// C3b-1 (v77) — for a `Container` op, the slots the client's own apply
    /// changed (`container_window::ContainerApplied::touched`); empty for
    /// every other op. A mismatched container op's correction covers the
    /// container slots among these as well as the ones the server's apply
    /// changed. At most [`MAX_WINDOW_SLOTS`].
    #[serde(deserialize_with = "bounded_window_slots")]
    pub touched: Vec<WireWindowSlot>,
    /// C3b-1 (v77) — for a `Container` op, the client's values BEFORE the op
    /// of the player slots it acts on (`container_window::claim_slots`: the
    /// ones it touched, the ones the click names, and all 36 for Restock,
    /// whose rule reads them all), at full fidelity; empty for every other
    /// op. The server re-runs the op over these slots and the REAL container
    /// (`window_ops::serve_op`), so a correction of a player slot is
    /// relative to the client's own state, never to the server's drifted
    /// copy. Believed while the mirror is log-only (C3d refuses), within a
    /// per-joiner bound (v78, C-L3). At most [`MAX_WINDOW_SLOTS`].
    #[serde(deserialize_with = "bounded_slot_sets")]
    pub claims: Vec<(WireWindowSlot, WireSlot)>,
    /// v78 (C3b-fix-a, A-L2/A-L3) — the client's own verdict on the op: its
    /// `window::ClickResult::ok()` (`true` for an op that isn't a click). The
    /// server crafts a `Result` (and fills by `Autofill`) only when its own
    /// rule accepts AND this is set, so its table slack never crafts what the
    /// client refused; and a refusal on both sides is told from a refusal on
    /// the server's alone by it, not by the digests.
    pub client_ok: bool,
}

/// Server → Client: the decision on one [`ItemActionPacket`] (C2a).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemActionOutcomePacket {
    /// The request's `seq`.
    pub seq: u32,
    /// It happened. A refused request changes nothing.
    pub accepted: bool,
    /// Items the client takes from what it claimed (accepted only): 1 for an
    /// eaten food, 0 for a sleep.
    pub consume_held: u8,
    /// Why it was refused (an `item_actions::ItemNote` code), 0 = nothing.
    /// Unknown codes are shown as nothing.
    pub note: u8,
    /// v76 (C3a-fix-1) — the window event this outcome's take is
    /// ([`InventoryGrantPacket::window_event`]); 0 when it changes nothing
    /// in the window (a refusal, a sleep).
    pub window_event: u32,
    /// v79 (C3b-2) — an accepted `UseBlock` wore the held tool once (shears
    /// on a hive) instead of taking it: `window_event` is that wear, applied
    /// where the tool now is (`joiner_actions::where_now`), as an accepted
    /// swing's. `false` for everything else. C3c-2 (v81) — also an accepted
    /// `Shoot` (the weapon), `Reel` that caught something (the rod), and
    /// flint and steel on an unlit campfire (`UseBlock`).
    pub wear_held: bool,
    /// v81 (C3c-2) — an accepted `Cast`: the ticks from now until the
    /// server's fish bites (`fishing::wait_ticks` on the server's seed). The
    /// client shows the bite that long after this arrives. 0 for everything
    /// else, and for a refusal.
    pub bite_after: u16,
}

/// Server → Client: the decision on one attack or interaction (MP-D2b).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InteractOutcomePacket {
    /// The request's `seq`.
    pub seq: u32,
    /// The request's entity.
    pub entity: u32,
    /// `None` = an `EntityAttack`'s outcome; otherwise the interaction's kind.
    pub kind: Option<InteractKind>,
    /// Attack: the swing was valid and spent (target alive and in reach, off
    /// cooldown) — the client wears its weapon, as single-player wears it on
    /// any swing that found a target, invulnerability frames or not.
    /// Interaction: it happened. A refused request changes nothing.
    pub accepted: bool,
    /// Items the client takes from the held stack (accepted only). A
    /// product (milk, the Lead back) rides `InventoryGrant`: a bucket→milk
    /// swap is `consume_held = 1` plus one grant.
    pub consume_held: u8,
    /// What to tell the player: a `mob_interact::InteractNote` code, 0 =
    /// nothing. Unknown codes are shown as nothing.
    pub note: u8,
    /// v76 (C3a-fix-1) — the window event this outcome is
    /// ([`InventoryGrantPacket::window_event`]): an accepted interaction's
    /// take, or an accepted swing's weapon wear; 0 when it changes nothing in
    /// the window (a refusal, nothing used, no tool in hand).
    pub window_event: u32,
}

/// Server → Client: a kill this player made (MP-D2b), to the killer alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KillEventPacket {
    /// The victim's species.
    pub victim: EntityKind,
    /// Why the kill was credited to this player: [`kill_reason`]. (A mob
    /// keeps no record of what dealt its last point of damage — a cow a
    /// joiner hit may die later in lava — so this names the credit rule,
    /// not the killing blow; review D2b LOW-6.)
    pub reason: u8,
    /// Where it died.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// [`entity_flags`] of the victim as it died (`TAMED`: it was somebody's
    /// pet — a tamed Nostrich's death does not bring the Vow).
    pub victim_flags: u8,
}

/// `KillEventPacket.reason` codes. Wire-stable, append only.
pub mod kill_reason {
    /// This player's hit was the last any player landed on it (a swing or
    /// its sweep), whatever finished it off.
    pub const LAST_HIT: u8 = 0;
    /// No player hit it: this player was the nearest living one (the
    /// single-player rule for environment, mob-on-mob and pet kills).
    pub const NEAREST: u8 = 1;
}

/// A death cause on the wire (`PlayerEventType::DiedOf`, MP-D2b): the
/// `survival::DamageCause` the death screen names. Wire-stable, append only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireDamageCause {
    #[default]
    Generic,
    Fall,
    Drowning,
    Starvation,
    Lava,
    Fire,
    Explosion,
    Mob(EntityKind),
}

/// Entity kind discriminator on the wire. Matches `MobKind` subset the engine
/// currently spawns. New kinds append; never renumber (wire-stable).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum EntityKind {
    // NOTE: discriminants 0/5/6/7/8/10/18 held the 7 retired fantasy-roster
    // mobs, excised in v39 (2026-05-24, BREAKING) for open-source cleanup.
    // The gaps are intentional — kept variants retain their original
    // discriminant so the wire value for surviving mobs is unchanged.
    Cow = 1,
    Chicken = 2,
    Pig = 3,
    Sheep = 4,
    Villager = 9,
    WanderingVillager = 11,
    Wolf = 12,
    Horse = 13,
    Rabbit = 14,
    Goat = 15,
    Bee = 16,
    Squid = 17,
    // Spec 28d.nostrich — purple ostrich, the Nostr mascot. Savanna
    // passive with retaliate-kick AI. Appended at id 19 (wire-stable).
    Nostrich = 19,
    // HP-2 (2026-05-22) — Forest/Taiga territorial omnivore. Appended at
    // id 20.
    Bear = 20,
    // HP-2 — Savanna pack hunter. Appended at id 21.
    Hyena = 21,
    // HP-3 (2026-05-23) — three new human-tier mob discriminants.
    // Brigand / Marauder / Berserker spawn out of Brigand Hideouts.
    Brigand = 22,
    Marauder = 23,
    Berserker = 24,
    // HP-4 (2026-05-23) — Knight, human village defender that replaces
    // the Iron Golem post-HP-6 cutover. Ships alongside the Golem in
    // HP-4 during the transition window.
    Knight = 25,
    // Rail freight Phase 1 (2026-06-10) — minecart. A track-driven entity,
    // NOT a mob (no MobKind, no AI). Broadcast so a cart renders on other
    // clients; carries the cart's lerped Position + `CartData.facing` yaw.
    // health is unused (carts aren't combat entities → wire health 0).
    Cart = 26,
    // Aquatic wave (2026-06-22) — three new ocean species, appended wire-stable.
    Fish = 27,
    Shark = 28,
    GlowSquid = 29,
    // Wild fauna wave (2026-06-22) — appended wire-stable.
    Fox = 30,
    PolarBear = 31,
    Reindeer = 32,
    // Companions wave (2026-06-22) — appended wire-stable.
    Cat = 33,
    Parrot = 34,
    // Logistics wave (2026-06-22) — appended wire-stable.
    Donkey = 35,
    Mule = 36,
    // Pets wave Task 13 (2026-07-06) — coastal Crab, appended wire-stable.
    Crab = 37,
    // Death-drops phase 2 (2026-07-11, v57) — a dropped-item entity
    // (server-side loot from death_drops.rs). Not a mob: no AI, no health;
    // the stack it carries rides EntitySpawn's item_* fields.
    Item = 38,
    // MP-A3 (2026-10-06, v67) — a projectile in flight (`ProjectileEntity`:
    // a dispenser's arrow on the dedicated server today). Not a mob: no AI,
    // no health. `yaw` is its flight heading; `EntityUpdate.state` is 0 for
    // an arrow, 1 for a blunt slingshot ball. Render-only on the joiner.
    Projectile = 39,
    // Tier 3 S8b P1 (v115) — the blimp (`MobType::Blimp`): a vehicle, no AI, no health. Appended.
    Blimp = 40,
}

/// Server → client: a new entity appeared. Sent in the tick the entity spawns.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntitySpawn {
    pub id: u32,
    pub kind: EntityKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub health: u16,
    /// Death-drops phase 2 (2026-07-11, v57) — the stack a `kind == Item`
    /// spawn carries, in the `ItemRef` wire encoding (`item_kind::*`
    /// discriminator + id) plus a count. All zero for mobs/carts.
    pub item_kind: u8,
    pub item_id: u16,
    pub item_count: u8,
    /// Death-drops phase 3 (2026-09-06, v61) — full-fidelity payload for a
    /// `kind == Item` spawn whose stack the `(item_kind, item_id)` pair can't
    /// express (tools, armour). `WireItem::None` for mobs, carts, and
    /// block/material drops. Appended last; see `InventoryGrantPacket.full_item`
    /// on why `serde(default)` is documentation, not back-compat.
    #[serde(default)]
    pub full_item: WireItem,
}

/// Bit flags carried in `EntityUpdate.flags` (MP-D2a, v68): the per-entity
/// render state a joiner's mirror draws. Wire-stable bit positions; append
/// only.
pub mod entity_flags {
    /// The mob's damage flash is showing (`combat::Health::is_flashing`).
    pub const HURT: u8 = 1;
    /// A juvenile (`breeding::Baby`) — drawn at the baby scale.
    pub const BABY: u8 = 2;
    /// Somebody's tamed pet or kept steed (`tameable::pet_owner_of`). A
    /// joiner reads it to offer the sit / follow command on an empty-hand
    /// right-click (D2b; the server checks the pet is the joiner's own).
    pub const TAMED: u8 = 4;
    /// Satoshi the guide (`satoshi::SatoshiMarker`) — a Villager drawn with
    /// his own hooded model.
    pub const SATOSHI: u8 = 8;
    /// MP-D2b (v70) — on a Lead (`tether::Tethered`): a right-click that
    /// isn't feeding, milking, shearing or companion food takes the Lead off,
    /// as in single-player.
    pub const TETHERED: u8 = 16;
    /// FU3 (FU1 verify N8, NO version bump) — a cow that can't be milked yet
    /// or a sheep whose wool is growing back (`mob_interact::product_ready`,
    /// on the server's clock). A joiner's bucket or shears on it is then no
    /// mob action (`remote_mobs::MirrorTarget::right_click_action`): the
    /// click goes on to the block — a bucket fills at water beside a cow just
    /// milked. 0 means ready OR unknown, so an older server (never sets it)
    /// and an older joiner (ignores it) behave as they did.
    pub const PRODUCT_NOT_READY: u8 = 32;
    /// v85 (MP-D2c-1) — somebody rides it (`entity::Ridden`): a steed or a
    /// cart. A second rider is refused; a joiner's click on a cart carrying
    /// one goes on to the track.
    pub const RIDDEN: u8 = 64;
    /// v91 (D2c-2) — this steed currently carries a real cargo pack.
    pub const PACK: u8 = 128;
}

/// Server → client: an existing entity's position/state changed.
///
/// **Changed-only (MP-D2a, v68):** sent when the entity's state differs from
/// the last update broadcast for it (position, velocity or yaw beyond a small
/// epsilon, or a `state`/`flags` change), and once when the entity enters a
/// client's interest radius (alongside its `EntitySpawn`). An entity that
/// sends nothing has not changed; the client keeps the last update it got.
/// `state` is an AI-state tag for animation (idle=0, wander=1, chase=2,
/// attack=3); for a projectile 0 = arrow, 1 = blunt ball.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EntityUpdate {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub state: u8,
    /// MP-D2a (v68) — velocity in blocks per tick (`entity::Velocity`), for
    /// the walk cycle and to smooth the motion between updates. Zero for an
    /// entity with no velocity (a cart). APPEND-ONLY with `flags`. The
    /// `serde(default)`s on these four document intent only — the join-time
    /// version gate is the real back-compat (see `InputPacket.armour_points`).
    #[serde(default)]
    pub vx: f32,
    #[serde(default)]
    pub vy: f32,
    #[serde(default)]
    pub vz: f32,
    /// MP-D2a (v68) — [`entity_flags`] bits.
    #[serde(default)]
    pub flags: u8,
    /// v101 (off-hand review 4, appended before any build: no version bump) —
    /// [`entity_flags2`] bits, the server's facts a joiner's hand rule needs and
    /// cannot see (breeding eligibility, whose pet this is). APPEND-ONLY, after
    /// `flags`. The `OWN_PET` bit is per recipient: it says the mob is the pet of
    /// the client the update is sent to.
    #[serde(default)]
    pub flags2: u8,
}

/// Bit flags carried in `EntityUpdate.flags2` (v101, appended): see
/// [`entity_flags`] for the first byte. Wire-stable bit positions; append only.
pub mod entity_flags2 {
    /// An adult that takes no breeding food now: already in love
    /// (`breeding::InLove`) or on its breeding cooldown (`breeding::BreedCooldown`).
    /// A baby says so with [`super::entity_flags::BABY`]. A joiner's feed request on it
    /// would be refused (`mob_interact::feed`), so wheat has no use on it.
    pub const BREED_BLOCKED: u8 = 1;
    /// A tamed mob that is THIS client's own pet (`tameable::pet_owner_of` equals
    /// the client's verified npub): the one an empty hand commands. Set per
    /// recipient, off for everyone else's pet.
    pub const OWN_PET: u8 = 2;
}

/// State update sent from server to client each tick.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StateUpdatePacket {
    /// Server tick number
    pub tick: u64,
    /// All player positions/states
    pub players: Vec<PlayerState>,
    /// Block changes since last ack
    pub block_changes: Vec<BlockChange>,
    /// World time
    pub world_time: u32,
    /// Highest client_seq (= InputPacket.tick) the server has consumed for
    /// the addressed client. Used by the client's prediction+replay loop to
    /// discard already-acked intents. Zero when no intent has been acked.
    pub last_acked_input: u64,
    /// Entities spawned this tick. Client inserts into its render-only ECS.
    pub entity_spawns: Vec<EntitySpawn>,
    /// Entities whose state changed this tick.
    pub entity_updates: Vec<EntityUpdate>,
    /// Entities removed this tick (by id).
    pub entity_despawns: Vec<u32>,
    /// Reserve richness in [0.0, 1.0] — the depth of the server's
    /// Deepslate Reserve relative to its target balance. Drives both
    /// the mining-rate multiplier (Spec 6 §7.2) and the in-world
    /// visual treatment of deepslate (Spec 16). `1.0` = at-or-above
    /// target ("fat"); `0.0` = empty (mining paused).
    pub reserve_richness: f32,
    /// Reserve target (sats). Informational — displayed in the
    /// Transparency Panel alongside richness.
    pub reserve_target_sats: u64,
    /// Reserve current balance (sats). Informational — displayed
    /// alongside richness so players can see how the gauge maps to
    /// the underlying pool. May trail the LNbits balance slightly
    /// (Spec 6 §7.2 syncs every 30 s).
    pub reserve_current_sats: u64,
    /// P9 weather sync (v59) — ticks remaining in the server's rain window,
    /// from `Weather::ticks_left`. A *duration*, not the server's absolute
    /// `rain_until`, so applying it is correct regardless of any offset
    /// between the server's and this client's `tick_counter`. APPEND-ONLY:
    /// must stay LAST alongside `storm_ticks_left` (bincode is positional).
    /// `#[serde(default)]` so a v58 peer's shorter packet still decodes —
    /// zero, which the client reads as clear weather (acceptable degrade).
    #[serde(default)]
    pub rain_ticks_left: u32,
    /// P9 weather sync (v59) — ticks remaining in the server's thunderstorm
    /// window (always `<= rain_ticks_left`'s implied end). See
    /// `rain_ticks_left` for the wire-compat rationale.
    #[serde(default)]
    pub storm_ticks_left: u32,
    /// C2a (v73) — the addressed client's OWN hunger as the server holds it:
    /// the server runs every joiner's metabolism, and the joined client
    /// writes this into its slot each update. Per client (the template is
    /// re-stamped per recipient, like `last_acked_input`); `0` for a host's
    /// local slot, whose hunger is its own client's. APPEND-ONLY: last.
    #[serde(default)]
    pub own_hunger: u8,
    /// C3b-2 (v79) — the render-relevant state of block entities in chunks
    /// this client has been sent, each time it changes (whoever changed it)
    /// and once after each push of its chunk ([`BlockEntityView`]). Reliable
    /// and in line with the block changes and chunk pushes (`state_outbox`),
    /// so a view always lands after the snapshot it updates. APPEND-ONLY:
    /// last.
    #[serde(default)]
    pub block_views: Vec<BlockEntityView>,
    /// C3c-1-fix (v82) — this client's use-tagged edits the server refused
    /// since the last packet ([`RefusedUse`]), each once, in line after the
    /// send-back of its cell (`state_outbox`, never repeated across the
    /// packets of a tick). Per client; a host's own seat gets none.
    /// APPEND-ONLY: last.
    #[serde(default)]
    pub refused_uses: Vec<RefusedUse>,
    /// C3c-3b (v84) — the face attachments that changed in chunks this
    /// client has been sent (wallpaper, blank paper and laid Blueprints, set,
    /// removed or developed, whoever changed them), each as it stands after
    /// the tick that changed it ([`AttachmentChange`]). Reliable and in line
    /// with the block changes and chunk pushes (`state_outbox`): a chunk
    /// pushed later carries its attachments in the push. Per client; a
    /// host's own seat gets none. APPEND-ONLY: last.
    #[serde(default)]
    pub attachment_changes: Vec<AttachmentChange>,
    /// v85 (MP-D2c-1) — the `ProtocolId` of the mount (steed or cart) the
    /// addressed client rides, as the server holds it (`None` on foot): the
    /// server seats a joiner, steers the mount from its input and ends the
    /// ride (its sneak or jump, a sinking Nostrich, a parked cart, the mount
    /// gone), so this is how the joiner learns it is on or off. Per client
    /// (re-stamped per recipient, like `own_hunger`); `None` for a host's
    /// local slot, whose seat is its own client's. APPEND-ONLY: last.
    #[serde(default)]
    pub own_riding: Option<u32>,
    /// v111 (Tier 3 S8g-2) — the addressed joiner's OWN server body beyond its position
    /// ([`OwnBody`]: the body epoch and where it starts, velocity, flags and rope), in every
    /// packet of the tick, so the joiner's prediction rebases on the whole body. Per client
    /// (re-stamped per recipient, like `own_riding`); `None` for a host's local seat (its body is
    /// its own client's). Read through `rope_wire::intake` only. APPEND-ONLY: after
    /// `own_riding`.
    pub own_body: Option<OwnBody>,
    /// v111 (Tier 3 S8g-2) — every player's rope as a cell and a face ([`PeerRope`]), drawn
    /// straight from that player's hand. In the FIRST packet of a tick only: `None` in a later
    /// one means unchanged, an empty list means none out. At most [`MAX_ROPE_ENTRIES`], refused
    /// before allocation past it. Presentation only. APPEND-ONLY: last.
    pub player_ropes: Option<crate::action_wire::BoundedList<PeerRope, MAX_ROPE_ENTRIES>>,
}

/// v111 (Tier 3 S8g-2) — the most peer ropes one `StateUpdate` names: the slot bound (slot
/// indices travel as `u8`).
pub const MAX_ROPE_ENTRIES: usize = 256;

/// v111 (Tier 3 S8g-2) — a rope as the wire carries it (`grapple::Rope`): the struck cell and
/// face (0..6), the length (`grapple::MIN_LEN..=grapple::MAX_LEN`) and whether it pulled.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RopeWire {
    pub cell: [i32; 3],
    pub face: u8,
    pub length: f32,
    pub taut: bool,
}

/// v111 (Tier 3 S8g-2) — the addressed joiner's own server body ([`StateUpdatePacket::own_body`]).
/// `epoch` counts the body's life and seat transitions (death, respawn, a seat taken or left),
/// and `epoch_from` is the first input sequence of this epoch: a client replays no input below
/// it. No fall distance: the server lands the joiner's falls itself.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnBody {
    pub epoch: u32,
    pub epoch_from: u64,
    pub velocity: [f32; 3],
    pub on_ground: bool,
    pub flying: bool,
    pub in_water: bool,
    pub rope: Option<RopeWire>,
}

/// v111 (Tier 3 S8g-2) — one player's rope as a peer draws it ([`StateUpdatePacket::player_ropes`]):
/// its roster index and the anchor's cell and face. 17 bytes on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRope {
    pub index: u32,
    pub cell: [i32; 3],
    pub face: u8,
}

/// C3c-3b (v84) — one face attachment as it now stands
/// ([`StateUpdatePacket::attachment_changes`]): the block at `x, y, z`, its
/// face `face` (`mesh::Face::index`, 0..6), and what is on it (`None`: bare
/// now). The client replaces whatever its copy holds on that face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentChange {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub face: u8,
    pub att: Option<PushedAttachment>,
}

// ─── Chunk data (Server → Client, reliable stream) ───

/// One chunk the server pushes to a joiner (Phase B2a, v69; Spec 04 §4.1).
/// A snapshot at its place in the client's ordered stream: the client
/// REPLACES whatever it holds there (its own generation included) and
/// applies every later block change on top.
///
/// A chunk whose side data does not fit one packet goes as several: the
/// first carries the blocks (and replaces the chunk and its side data); each
/// CONTINUATION (empty `compressed_blocks`) adds more side data to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChunkDataPacket {
    pub cx: i32,
    pub cy: i32,
    pub cz: i32,
    /// LZ4-compressed `Chunk::wire_bytes()` ([`compress_chunk`]) — 8192 bytes
    /// of u16 block IDs plus the 512-byte player-placed mask = 8704 bytes
    /// uncompressed (Spec 6 §2.2). An all-air chunk is sent too (about 50
    /// bytes): it is how a dug-out chunk reaches the client. EMPTY = a
    /// continuation packet (see the type docs).
    pub compressed_blocks: Vec<u8>,
    /// Per-block metadata in this chunk (`World.block_meta`: shape, facing,
    /// device latch, water depth), `(cell, meta)`, `cell` the chunk-local
    /// index `x + z*16 + y*256`. Zero entries are not sent.
    pub meta: Vec<(u16, u8)>,
    /// The render-visible block entities in this chunk — never a
    /// container's contents, an escrow or a plan.
    pub entities: Vec<PushedBlockEntity>,
    /// Face attachments (wallpaper, blueprints) in this chunk, render stubs.
    pub attachments: Vec<PushedFaceAttachment>,
}

/// "Column `(cx, cz)` is local" (v71, Phase B2b; Spec 04 §4.1 "Touched
/// columns"): every chunk of it is exactly what generation makes from the
/// world's seed and flags, so the joiner generates it itself instead of being
/// pushed it. A snapshot claim at its place in the ordered chunk stream, like
/// a push: block changes after it apply to the joiner's own generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnLocalPacket {
    pub cx: i32,
    pub cz: i32,
    /// `chunk_verdict::column_hash` of the column as generation makes it (its
    /// blocks and placed bits), taken from the scratch its `Untouched` verdict
    /// compared against and cached with that verdict — so it is the server's
    /// live column too, and the note hashes nothing. The joiner checks its
    /// own column against it, and on a difference its own scratch generation;
    /// only a generation that differs lets the column go and asks for
    /// everything to be pushed ([`InputPacket::column_mismatch`]).
    pub hash: u32,
}

/// A render-visible block entity in a pushed chunk (v69). `cell` as in
/// [`ChunkDataPacket::meta`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PushedBlockEntity {
    pub cell: u16,
    pub entity: PushedEntity,
}

/// What a joiner sees of a block entity (v69). APPEND-ONLY enum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PushedEntity {
    /// A sign's text (read on look; at most `sign::SIGN_MAX_CHARS`). v119: `player` is whether the
    /// words are a player's (or have no writer on record) rather than the game's, for the joiner's
    /// reading rule (`writing::Reader`); who wrote them is never sent.
    Sign { text: String, player: bool },
    /// An item frame's shown item, as the held-item `(kind, id)` pair plus
    /// [`WireItem`] fidelity (a framed plan shows as an empty frame), and
    /// its rotation.
    ItemFrame { item_kind: u8, item_id: u16, full_item: WireItem, rotation: u8 },
    /// A campfire's burn state (the lit/smoke pillar and the raid-warning
    /// smoke tint) — not what is cooking on it.
    Campfire { fuel_ticks: u32, smoke_ticks: u32, smoulder_ticks: u32, raid_warning: bool },
}

/// C3b-2 (v79) — which block entity a [`BlockEntityView`] shows.
/// Wire-stable, APPEND ONLY: ItemFrame = 0, Campfire = 1, DryingRack = 2,
/// Composter = 3, Hive = 4, SiteBoard = 5 (v100).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockViewKind {
    ItemFrame,
    Campfire,
    DryingRack,
    Composter,
    Hive,
    SiteBoard,
}

/// C3b-2 (v79) — what a joiner is shown of one block entity: only what its
/// block id and meta don't already carry (a campfire's lit flag is its block,
/// `CAMPFIRE` or `CAMPFIRE_UNLIT`; a frame's facing is its meta). Counters
/// that run every tick are carried to the second (`block_views::view_of`),
/// so a burning fire changes its view about once a second, not every tick.
/// Wire-stable, APPEND ONLY (same order as [`BlockViewKind`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockView {
    /// The framed item (the held-item pair plus [`WireItem`] fidelity; a
    /// framed Plan shows as an empty frame) and its rotation.
    ItemFrame { item_kind: u8, item_id: u16, full_item: WireItem, rotation: u8 },
    /// A campfire's fuel, smoke and smoulder left, its raid-warning tint, and
    /// what is on the fire (each slot's raw item and cooking progress).
    Campfire {
        fuel_ticks: u32,
        smoke_ticks: u32,
        smoulder_ticks: u32,
        raid_warning: bool,
        slots: [crate::campfire::CookSlot; crate::campfire::CAMPFIRE_SLOTS],
    },
    /// The logs on a drying rack and how far each has seasoned.
    DryingRack { slots: [crate::drying_rack::RackSlot; crate::drying_rack::RACK_SLOTS] },
    /// A composter's fill: what is ageing in it and what is ready.
    Composter { input: WireSlot, output: WireSlot },
    /// A hive's honey level, 0..=5.
    Hive { honey_level: u8 },
    /// v100 — a Site Board's job list as `(job number, done)` pairs, at most
    /// `site_board::MAX_TASKS`; an unknown job number is dropped on receipt.
    SiteBoard { tasks: Vec<(u8, bool)> },
}

impl BlockView {
    /// The kind this view shows.
    pub fn kind(&self) -> BlockViewKind {
        match self {
            BlockView::ItemFrame { .. } => BlockViewKind::ItemFrame,
            BlockView::Campfire { .. } => BlockViewKind::Campfire,
            BlockView::DryingRack { .. } => BlockViewKind::DryingRack,
            BlockView::Composter { .. } => BlockViewKind::Composter,
            BlockView::Hive { .. } => BlockViewKind::Hive,
            BlockView::SiteBoard { .. } => BlockViewKind::SiteBoard,
        }
    }
}

/// C3b-2 (v79) — one block entity's view, sent on
/// [`StateUpdatePacket::block_views`]. A client applies it only when `kind`
/// is `view`'s own kind (`block_views::apply_view`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockEntityView {
    pub cell: [i32; 3],
    pub kind: BlockViewKind,
    pub view: BlockView,
}

/// One face attachment in a pushed chunk (v69). `face` is
/// `mesh::Face::index` (0..6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PushedFaceAttachment {
    pub cell: u16,
    pub face: u8,
    pub attachment: PushedAttachment,
}

/// The render stub of a face attachment (v69). A blueprint travels as its
/// develop state only: the mesher reads nothing else, and the plan is the
/// host's. APPEND-ONLY enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PushedAttachment {
    Wallpaper(u16),
    BlueprintBlank,
    Blueprint { developed: bool },
}

// ─── Player events ───

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PlayerEventType {
    /// `name` is the display handle (verified credential name, disambiguated, or
    /// guest fallback). `npub` is the joiner's full verified npub (NIP-19 bech32)
    /// for the client's inspect view, or `""` for a guest / unverified join —
    /// the inspect view lets a specific person be verified beyond the grindable
    /// collision suffix (Phase 4).
    Joined { name: String, npub: String },
    Left,
    /// MP-A3 (v67) — the server's own sim killed this player's body (a fall,
    /// drowning): it now holds them dead — no physics, no pickups, no edits, no
    /// mob targeting — until they send `PacketType::Respawn`. Sent to that
    /// player ALONE (never broadcast); their own client enters its death
    /// screen. NOT sent for a death the joiner's input reported (its client
    /// already knows; an echo after a quick Respawn would kill it again).
    Died,
    /// MP-A3 (v67) — the server respawned this player at the spawn point it
    /// holds for them, after a `Respawn` it held them dead for at least
    /// `server::MIN_DEAD_TICKS_BEFORE_RESPAWN` ticks to honour. Sent to that
    /// player ALONE; their own client moves there (if the position is inside
    /// the join-spawn range).
    Respawned { x: f32, y: f32, z: f32, respawns: u32 },
    /// MP-D2b (v70) — `Died`, naming what killed the body (the mob's species,
    /// lava, a fall …) for the death screen and the client's own records.
    /// The server sends this instead of `Died`. Since v86 every death,
    /// including a client report, is announced once by the inventory hook.
    DiedOf {
        cause: WireDamageCause,
        /// Tier 3 S9-9 (v113) — the authority's word on this death: kept at a Hearth (the bag and the off-hand stay,
        /// no grave), by the footprint of a safe Place or the halo of a raised Great Work. The joined death screen
        /// reads it rather than its own view of the Places.
        kept_at_hearth: bool,
    },
    /// MP-D2b (v70) — `hits` hits the server landed on this player's body
    /// since the last report wear its armour, one durability per worn piece
    /// per hit (`PlayerSlot::wear_armour`, the single-player rule). Sent to
    /// that player alone, on the tick the hits land.
    ArmourWorn { hits: u8 },
    /// MP-D2b (v70, review B2) — a baby was born to an animal this player
    /// fed (`offspring` = its species), so its client fires the
    /// `BreedAnimals` challenge single-player fires for a breed. Sent to
    /// that player alone; a host's own players are credited by its client.
    Bred { offspring: EntityKind },
    /// Location of the real shared grave made for this death.
    GraveAt { x: i32, y: i32, z: i32 },
    /// v101 (off-hand plan, slice 5) — blocks the server's rule made with this
    /// joiner's raised shield since the last report cost `amount` durability
    /// (`1 + floor(damage)` per wearing block) on the shield that blocked: named by
    /// its `hand` (the main hand names hotbar slot `slot`) and the `durability` it
    /// had, so a swap in flight moves nothing (`shield::wear_blocking`). A window
    /// event, applied in the client's order like `ArmourWorn`, and the cue for the
    /// clack. Sent to that player alone.
    ShieldWorn { slot: u8, hand: crate::hands::Hand, durability: u16, amount: u16 },
    /// The server accepted this joiner's first free placement in the session.
    FreePlacement { block: crate::block::BlockId },
    /// v117 (guardian copy GC-2): this player's chat is (or is no longer) copied to a grown-up.
    /// Sent to everyone when it changes, and to a new joiner for every copied player present.
    /// Clients draw the name mark ("A grown-up can read this player's chat.") from it.
    ChatCopied { on: bool },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerEventPacket {
    pub player_index: u32,
    pub event: PlayerEventType,
    /// v76 (C3a-fix-1) — the window event an `ArmourWorn` (v101: or a `ShieldWorn`) is
    /// ([`InventoryGrantPacket::window_event`]); 0 for every other event.
    #[serde(default)]
    pub window_event: u32,
}

// ─── Discovery (LAN broadcast) ───

/// Broadcast by the server on UDP port 7705 every second for LAN discovery.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerAnnouncePacket {
    /// Magic bytes for identification
    pub magic: [u8; 4], // b"AXNS"
    /// Protocol version
    pub protocol_version: u32,
    /// Server port (QUIC)
    pub port: u16,
    /// World/server name
    pub server_name: String,
    /// Current player count
    pub player_count: u8,
    /// Max player count
    pub max_players: u8,
    /// Game mode (legacy projection — kept for consumers that only branch on
    /// creative; new consumers read `play_mode` below).
    pub is_creative: bool,
    /// Full play mode (Spec 05 §8). `is_creative` above is the derived
    /// projection kept for back-compat with consumers that only branch on
    /// creative; new consumers read `play_mode`.
    pub play_mode: crate::play_mode::PlayMode,
}

// ─── Serialization helpers ───

/// Current protocol version. Increment when packet formats change.
///
/// Version history:
/// - v1: initial client-authoritative position relay.
/// - v2 (2026-04-18): `StateUpdatePacket` gains entity spawns/updates/despawns
///   and `last_acked_input` for prediction reconciliation. Adding
///   `EntitySpawn`/`EntityUpdate` structs. See
///   `docs/superpowers/specs/2026-04-18-server-authority-extraction.md`.
/// - v3 (2026-05-03): `JoinRequestPacket` gains `auth_event` and
///   `handle_credential` (Option<SignetAuth*Wire>); new `ChallengePacket`
///   (tag 50) lands on connect. Bincode is positional, so even
///   `Some`/`None`-only adds need a version bump. Phase 3 of
///   `docs/foundations/2026-04-20-engine-signet-auth.md`. (Phase 4 / v48 turned
///   these fields on: a present `auth_event` is verified, absent is rejected on
///   a sign-in-required host.)
/// - v8 (2026-05-13): Wave 25 adds new BlockIds (PURE_DEEPSLATE +
///   3 deepslate ore variants + SATORI_BLOCK = ids 25..=29). Existing
///   clients without these registered would render unknown ids as AIR
///   (the registry fallback), producing voids in chunks that contain
///   deepslate. Bumping forces clean rejection of stale clients.
/// - v9 (2026-05-17): Spec 16 — `StateUpdatePacket` gains the Deepslate
///   Reserve snapshot fields (`reserve_richness: f32`,
///   `reserve_target_sats: u64`, `reserve_current_sats: u64`).
///   Bincode is positional so even appended fields need a version bump.
///   See `docs/foundations/2026-05-17-deepslate-reserve.md`.
/// - v10 (2026-05-17): Wave 26 farming begins — adds TILLED_SOIL = id 30.
///   Stale clients without the registry entry would render tilled soil
///   as AIR; bump forces clean rejection. See foundation
///   `2026-05-14-farming-system.md` Phase 2.
/// - v11 (2026-05-17): Wave 26 farming — adds 12 crop-stage blocks
///   (WHEAT_STAGE_0..3 + CARROT_STAGE_0..3 + POTATO_STAGE_0..3 =
///   ids 31..=42). Same registry-fallback rationale.
/// - v12 (2026-05-18): Wave 27 campfire — adds CAMPFIRE (id 43) and
///   CAMPFIRE_UNLIT (id 44). Same registry-fallback rationale. See
///   foundation `2026-05-18-campfire.md`.
/// - v13 (2026-05-18): Wave 28 campfire extensions — adds CAMPFIRE_SMOKE
///   (id 45) for the friend-signal pillar plus four corn-stage blocks
///   (CORN_STAGE_0..3 = ids 46..=49). See foundation
///   `2026-05-18-campfire-extensions.md`.
/// - v14 (2026-05-18): Spec 19 phase 2 — three new `EntityKind`
///   discriminants appended: `Villager = 9`, `IronGolem = 10`,
///   `WanderingVillager = 11`. Existing discriminants unchanged
///   (wire-stable promise). Also adds VILLAGE_BELL (id 50).
/// - v15 (2026-05-19): Wave 29 log seasoning — adds the DRYING_RACK
///   block (id 51), three new log materials (GreenLog / SeasonedLog /
///   KilnDriedLog appended to MaterialId), and the OAK_LOG mine-drop
///   switch from block to GreenLog material. The Drying Rack workstation
///   matures green logs into seasoned logs over ~5 real minutes per slot
///   when the block above is AIR. Per-rack state lives in a new
///   `WorldSave.drying_racks` field, serde-defaulted for back-compat.
///   See foundation `2026-05-19-log-seasoning.md`.
/// - v16 (2026-05-19): Spec 23 Papyrus Reed — adds 4 new block ids
///   (PAPYRUS_STAGE_0..3 = 52..=55), 2 new materials (PapyrusReed,
///   PapyrusSheet) appended to MaterialId, and the `is_paperish_slot`
///   crafting predicate. Same registry-fallback rationale as previous
///   block-id bumps. Foundation A of Build Schematics — unblocks Spec
///   24 (Blueprint Paper recipe consumes PapyrusSheet via the new predicate).
///   See foundation `2026-05-19-papyrus-reed.md`.
/// - v17 (2026-05-19): Spec 24 Build Schematics Core (Foundation B,
///   partial — Phases 2-4 + 13-14 delivered; UI Phases 5-12 deferred).
///   Adds 3 new block ids (BLUEPRINT_PAPER = 56, CONSTRUCTION_ANCHOR = 57,
///   ARCHITECT_PLAQUE = 58), a 4th Item variant (`Item::Plan(PlanData)`),
///   2 new SavedSlot variants in inventory persistence (Plan), and 2
///   new WorldSave fields (`construction_anchors`, `architect_plaques`).
///   Bincode is positional; appending the Item enum variant plus the
///   SavedSlot variant requires a wire bump. See foundation
///   `2026-05-19-build-schematics-core.md`.
/// - v18 (2026-05-20): Spec 24 Phases 5+7+9+10+11+12 + 2026-05-20
///   paper-economy & creative-vs-survival amendments. PlanData gains
///   `authored_in: String` (#[serde(default)] → "survival" for legacy
///   plans). ConstructionAnchorData gains `is_creative_build: bool`
///   (#[serde(default)] → false). ArchitectPlaqueData replaces the
///   `PlaqueChain = Vec<DerivationLink>` type alias with a struct
///   carrying `{ chain, authored_in }`. Blueprint Paper recipe yield 4 → 9
///   per PapyrusSheet (per-grade split per the amendment). WorldMeta
///   gains `has_seen_license_onboarding: bool` (#[serde(default)] →
///   false). All field additions are #[serde(default)] at-EOF so
///   pre-amendment saves load with conservative defaults — but the
///   wire bump signals the new shape for any peer that sees it.
/// - v19 (2026-05-21): Spec 28d chunk 3 — two new `EntityKind`
///   discriminants appended: `Horse = 13`, `Rabbit = 14`. Existing
///   discriminants unchanged (wire-stable promise). Also adds three
///   new MaterialId variants (RawRabbit, CookedRabbit, RabbitHide)
///   appended bincode-positionally. Live spawn deferred; the wire
///   shape is locked so future ECS spawn work doesn't need another
///   bump.
/// - v20 (2026-05-21): Spec 28d chunk 4 — `EntityKind::Goat = 15`
///   appended. Goat AI module ships with the same deferred-spawn
///   posture as horse/rabbit.
/// - v21 (2026-05-21): Spec 28d chunk 5 — `EntityKind::Bee = 16`
///   appended; also two new MaterialId variants (HoneyBottle, BeeStinger)
///   appended bincode-positionally. Bee AI is flight-bobbed wander
///   with sting-on-attack.
/// - v22 (2026-05-21): Spec 28d chunk 6 — `EntityKind::Squid = 17`
///   appended. Squid AI is aquatic drift (in WATER blocks) with
///   suffocation-on-air timer. Drops 1-3 InkSac (material already
///   reserved by 28c).
/// - v23 (2026-05-21): Spec 28d chunk 7 — a retired-roster EntityKind
///   (discriminant 18) + its drop MaterialId appended (both later excised
///   in v39); a ranged-attack AI module shipped alongside.
/// - v24 (2026-05-21): Spec 28d chunk 8 — `BEE_HIVE = 111` block ID +
///   new `BlockEntityData::Hive(HiveData)` variant + new `SavedHive`
///   WorldSave Vec. WorldSave format extends with `hives` Vec
///   (#[serde(default)] for legacy saves).
/// - v25 (2026-05-22): HP-2 — `EntityKind::Bear = 20` + `EntityKind::Hyena
///   = 21` appended (wire-stable). `CHEST = 112` block ID + new
///   `BlockEntityData::Chest(ChestData)` variant + `SavedChest` Vec
///   on WorldSave (#[serde(default)]).
/// - v26 (2026-05-23): HP-3 — three new `EntityKind` discriminants
///   appended (Brigand = 22, Marauder = 23, Berserker = 24). New
///   `BRIGAND_HIDEOUT_BANNER = 113` block ID (decorative gate marker
///   for worldgen-placed Brigand Hideouts; no block-entity). New
///   `WorldSave.brigand_hideouts: Vec<SavedHideout>` field
///   (#[serde(default)]). Wire-stable promise preserved — no renumber.
/// - v27 (2026-05-23): HP-4 — `EntityKind::Knight = 25` appended.
///   Knight reuses `AiState::GolemGuard` + a generalised
///   `tick_golem_combat`; no new state-tag discriminants. Ships
///   alongside the Iron Golem (HP-6 retires the golem).
/// - v28 (2026-05-23): HP-3 v2 — `TROPHY_WALL = 114` BlockId. Pure
///   decoration (no block-entity); crafted from a BrigandChieftainTrophy
///   plus 2 oak planks vertical. Bump forces clean rejection of stale
///   clients that wouldn't know the new id.
/// - v29 (2026-05-23): Salt feature — 5 new BlockIds (ROCK_SALT,
///   SALT_LICK, SALT_LAMP, SALT_BLOCK, SALT_PATH) at ids 115-119 +
///   Salt + 15 Cured/Seasoned MaterialIds appended. Save shape
///   unchanged (positional `u16` enum append for both blocks and
///   materials).
/// - v30 (2026-05-23): Rubber feature — 4 new BlockIds (RUBBER_LOG,
///   RUBBER_PLANKS, RUBBER_LEAVES, RUBBER_LOG_TAPPED) at ids 120-123
///   + Rubber/RubberSapling/RubberBall/CopperCable MaterialIds +
///     WoodSpecies::Rubber + ToolType::Slingshot + ToolType::Eraser +
///     ArmourMaterial::Rubber appended. All positional enum appends;
///     save shape unchanged.
///     v31 (2026-05-23): Mob Bounty Board (Spec 33) — BOUNTY_BOARD = 124,
///     MaterialId::BountyBoardItem, PayoutKind::BountyClaim, 3 new
///     WorldSave fields (bounties Vec, bounty_next_id, bounty_last_refresh_tick).
///     PlayerSlot.bounties_claimed map. Positional enum append.
///     v32 (2026-05-23): Tip Jar (Spec 34) — TIP_JAR = 125,
///     MaterialId::TipJarItem, PayoutKind::Tip,
///     BlockEntityData::TipJar(TipJarData) variant + WorldSave.tip_jars
///     Vec. PlayerSlot.open_tip_jar field. Positional enum appends.
///     v33 (2026-05-23): Tool Repair / Repair Bench (Spec 35) —
///     REPAIR_BENCH = 126, MaterialId::RepairBenchItem,
///     PayoutKind::RepairTax (the first sat SINK). Stateless block —
///     no block-entity / WorldSave field. Positional enum appends.
///     v34 (2026-05-23): Plot Ownership v1 (Spec 36) — PLOT_MARKER = 127,
///     MaterialId::PlotMarkerItem, WorldSave.plots Vec<PlotData>.
///     Also fixes a latent bug: BountyBoard/TipJar/RepairBench/
///     PlotMarker items are now in material_as_placeable_block (they
///     were uncraftable-into-placement before). Positional appends.
///     v35 (2026-05-23): Market Hubs v1 (Spec 37) — MARKET_BELL = 128,
///     MaterialId::MarketBellItem, WorldSave.market_hubs
///     Vec<MarketHubData>. Positional appends.
///     v36 (2026-05-23): Auctions v1 (Spec 38) — AUCTION_BLOCK = 129,
///     MaterialId::AuctionBlockItem, BlockEntityData::Auction(AuctionData)
///   + WorldSave.auctions Vec<SavedAuction>. Positional appends.
///     v37 (2026-05-23): Server Bazaar v1 (Spec 39) — BAZAAR_BLOCK = 130,
///     MaterialId::BazaarBlockItem, PayoutKind::BazaarSale. Stateless
///     (no block-entity / WorldSave field). Positional appends.
///     v38 (2026-05-24): Player avatars + viewmodel Phase 1 — PlayerState's
///     block-only `held_item: u16` replaced by tool-capable `held_kind: u8` +
///     `held_id: u16` (see `ItemRef`/`item_kind`), plus `anim_state: u8` and
///     `flags: u8` (see `player_flags`) for animated remote avatars.
///     v39 (2026-05-24): fantasy roster excised for open-source cleanup — removed
///     the 7 retired hostile-mob EntityKinds + 5 retired drop MaterialIds
///     (BREAKING, pre-launch). See docs/foundations/2026-05-24-fantasy-roster-excision.md.
///     v40 (2026-05-28): Spec 38 (Blueprint / Cyanotype) — `PlanData` gains
///     `develop_state: DevelopState` (Latent / Developed) with
///     `#[serde(default)]` returning `Developed` for forward-compat sketch
///     (bincode v1 cannot honour that on missing trailing bytes — old saves
///     containing captured plans won't load; accepted pre-launch). New
///     `LATENT_PRINT = 158` BlockId + `BlockEntityData::LatentPrint`
///     variant + `WorldSave.latent_prints: Vec<SavedLatentPrint>`. The
///     retired `Stick + PapyrusSheet → 9 Plan Tiles` recipe is replaced
///     by `Papyrus Sheet + Iron + Salt → 3 Blueprint Paper` (vertical
///     column). All positional enum appends. See
///     docs/foundations/2026-05-27-blueprint-cyanotype.md.
///     v41 (2026-05-28): Spec 40 (Bulk Vendor) — `VendorMode::Bulk` variant
///     appended after `SellPlanLicence`; `VendorData.lot_size: u32` field
///     added with `#[serde(default)]` returning 1. New
///     `VendorUiOutcome::OwnerSetLotSize(u32)`. The inline Sell/Buy/Barter
///     buy logic in `game_loop.rs` has been extracted into the pure
///     `vendor::try_buy(data, mode, policy, charter, buyer_inventory) ->
///   Result<BuyOutcome, BuyRefusal>` helper; `preview_refusal` moved
///     from `vendor_ui` to `vendor` (re-exported for back-compat). All
///     positional enum / field appends. See
///     docs/foundations/2026-05-23-bulk-vendor.md.
///     v42 (2026-06-02): player cosmetics Phase 3 — `JoinRequestPacket.skin_key: u64`
///     (client announces its skin reference on join) and `PlayerState.skin_key: u64`
///     (server broadcasts each player's skin reference every tick). Both appended
///     last; a `u64` content hash of the player's `CosmeticDescriptor` (0 = default).
///     Foundation for per-player skin delivery (the skin BYTES aren't networked yet;
///     renderers key off the per-player texture-array layer, not skin_key). All
///     positional trailing appends. See
///     docs/superpowers/plans/2026-06-02-player-cosmetics-phase-3.md.
///     v43 (2026-06-04): Blueprint column-capture — Drafting Stamp tool.
///     ToolType::DraftingStamp appended last (positional enum append, wire-stable).
///     No new BlockIds, MaterialIds, or WorldSave fields. Old saves load fine
///     because the new variant is never present in existing tool slots.
///     v44 (2026-06-09): `JoinAcceptPacket` and `ServerAnnouncePacket` gain
///     `play_mode: PlayMode` alongside the existing `is_creative: bool`.
///     `is_creative` is kept as a derived projection for back-compat; new
///     consumers read `play_mode` directly. Bincode is positional so the field
///     append requires a version bump.
///     v45 (2026-06-10): Rail freight Phase 1 — `EntityKind::Cart = 26` appended
///     (wire-stable; existing variants keep their discriminants). Carts are
///     track-driven entities, not mobs; the hosted server broadcasts them via
///     the same `EntitySpawn`/`EntityUpdate` path as mobs (lerped Position +
///     `CartData.facing` yaw, neutral health 0). Positional enum append.
///     v46 (2026-06-10): Craftable armoured carts CA1 — cart HULL tier. `CartData`
///     gains a trailing `hull: Hull` field (`Wood`/`Iron`/`Diamond`, default
///     `Wood`). This is a SAVE-SHAPE change only — `SavedCart` (nested in
///     `WorldSave.carts: Vec<SavedCart>`) changes its bincode layout, so the
///     version bumps to flag it. The WIRE is UNCHANGED: no consumer renders
///     broadcast carts yet, so `EntitySpawn`/`EntityUpdate` do NOT gain a hull
///     field. Pre-hull saves that already contain carts load with `carts == []`
///     (the `carts` tail decode now defaults on error — see
///     `save::deserialize_world_save_tolerant`); a fresh/parked cart is a wood
///     cart via `#[serde(default)]`. CA4 will read `Hull::hardness` for breaching.
///     v47: `JoinAccept` now carries the world's REAL seed instead of a hardcoded
///     42 (dedicated-server work, gap G3) — joiners previously generated mismatched
///     terrain. Wire layout is unchanged; the bump enforces the lockstep client
///     update via the existing protocol-version check.
///     v48: Phase 4 verified identity — `ChallengePacket` gains a trailing `origin`
///     (the value the client signs into its kind-21236 auth event); authenticated
///     clients now WAIT for the challenge, sign `{nonce, origin}`, then send a
///     JoinRequest carrying the signed `auth_event`. The server verifies a present
///     auth_event and rejects an absent one on a sign-in-required host.
///     `player_name` is a display fallback only — never a trusted identity source.
///     v49: Phase 4 inspect view — `PlayerEventType::Joined` gains a trailing
///     `npub` (the joiner's full NIP-19 npub, or `""` for a guest) so the client
///     can show a copyable inspect view to verify a specific person.
///     v50: Server-identity join proof (Track 3) — the join handshake carries the
///     server's identity proof so a pinned client verifies the operator.
///     v51: Spec 48 Electricity — `BlockChange` gains `meta: u8` + the chunk stream
///     carries sparse per-block metadata.
///     v52: Operator Console (Spec B) — `PacketType::OperatorSnapshot = 51` +
///     `OperatorSnapshotPacket { snapshot_json }`, server → an authenticated
///     operator-player only. Append-only; no existing packet shape changed.
///     v53: Texture packs (Spec 03 §11.6) — `PacketType::ResourcePackSuggest = 52`
///   + `ResourcePackSuggestPacket { name, url, sha256, size_bytes, required }`,
///     server → client after join when a pack is configured. Append-only; no
///     existing packet shape changed.
///     v54: Creator Gallery (Spec 2026-06-19 §9) — `JoinAcceptPacket` gains a final
///     `exhibits: Vec<Exhibit>` so a joining client renders the world's authored 2D
///     art (it's authored, not procedural like the gallery, so it must travel the
///     wire). Append-LAST + `#[serde(default)]`; no existing packet shape changed.
///     v55: Explosives (Spec 49) — new BlockIds (Brimstone/Nitre/Composter/Blasting
///     Keg/Plunger Detonator, 293..=297), MaterialIds (Saltpetre/BlackPowder,
///     156..=157), a Composter block-entity + a BlastingKeg PowerDevice kind. No
///     existing packet shape changed; the version gate rejects pre-explosives peers.
///     v56: Pets-debt-water wave (2026-07-06) — `EntityKind` gained `Crab = 37`
///     (and, over the same wave, Fish/Fox/Cat/Donkey/Mule earlier), broadcast by
///     `StateUpdatePacket.entity_spawns`. No existing packet shape changed; bumped
///     so an old client that doesn't know a new `EntityKind` discriminant gets a
///     clean version-gate rejection at join instead of a bincode decode error on
///     first broadcast of the new mob.
///     v57: Death-drops phase 2 (2026-07-11) — `EntityKind::Item = 38` + the
///     `item_kind`/`item_id`/`item_count` stack payload on `EntitySpawn`, so
///     server-side drops are visible to remote clients. Packet shape CHANGED
///     (`EntitySpawn` widened), hence the bump.
///     v58: Death-drops phase 2b (2026-07-11) — `PacketType::InventoryGrant = 53`
///     and `InventoryGrantPacket`, server → the picking-up client only,
///     delivering the stack a server-side pickup granted. Append-only; bumped
///     so an old client never receives an unknown packet tag.
///     v59: Weather sync (P9) — `StateUpdatePacket` gains a trailing
///     `rain_ticks_left: u32` + `storm_ticks_left: u32` (from
///     `Weather::ticks_left`) so a joined client's rain/lightning window
///     matches what the server (and its fire-dousing) actually simulates,
///     instead of every peer rolling its own private weather. Append-LAST +
///     `#[serde(default)]`; a v58 peer's packet still decodes (reads as
///     permanently clear — an acceptable degrade).
/// - v60 (2026-09-05): World chat Phase 2 — `PacketType::ChatSay = 54`
///   (client → server, the typed text only) and `PacketType::ChatDeliver = 55`
///   (server → client, one line already permitted for this recipient by the
///   world-chat tier rule: `from_pubkey`, server-chosen `from_name`, `text`,
///   `ChatWireKind`). Two types rather than one symmetric packet, because a
///   client must never be able to assert its own attribution. Append-only —
///   no existing packet shape changed; bumped so a pre-chat peer never
///   receives an unknown tag. See `docs/foundations/2026-09-05-world-chat.md`.
/// - v61 (2026-09-06): Death-drops phase 3, full-fidelity item wire — the new
///   `WireItem` enum rides as a trailing `full_item` on `EntitySpawn` and on
///   `InventoryGrantPacket`, carrying tool type/material/durability and armour
///   slot/material/durability. Server-side tool and armour drops are now
///   granted to (and rendered for) server-simulated players instead of sitting
///   on the floor until lifetime expiry. Packet shape CHANGED (two structs
///   widened), hence the bump. Plans stay floor-bound by design.
///   See `docs/foundations/2026-07-12-full-fidelity-item-wire.md`.
/// - v62 (2026-09-07): Wind, Copper & Electricity wave — `PacketType::
///   DeviceInteract = 56` + `DeviceInteractPacket { pos }`, client → server.
///   Until now nothing on the wire carried a device interaction, so a joiner's
///   lever/button/crank/mirror flipped only their own copy of the world while
///   the host — the authority for the power sim — never heard about it. The
///   host validates (joined, in reach, a toggle-class `PowerDevice` there),
///   applies the interaction with the same `power::interact_device` the
///   single-player client uses, and the resulting flips ride the existing
///   block-change broadcast. Append-only; bumped so a pre-v62 host never
///   receives an unknown tag.
/// - v63 (2026-09-27): join channel binding (audit fix B) — `ChallengePacket`
///   LOSES its `origin` field (packet shape CHANGED). The joiner signs an origin
///   it builds from its own transport (`signet::join_origin`: the QUIC TLS
///   exporter, or `axenstax-join:unbound`); the host recomputes it from its own
///   transport and requires an exact match.
/// - v64 (2026-09-28): QUIC game-packet framing (audit wave 1). Every game
///   packet now rides ONE reliable, ordered bidirectional stream per
///   connection as `u32 LE length + payload` (max 16 MiB), opened by the
///   client with a zero-length hello — no more QUIC datagrams. The server
///   closes a client with more than 8 MiB queued ("connection too slow").
///   No packet shape changed; the transport framing did, so a v63 peer can't
///   talk to a v64 one.
/// - (2026-10-06, NO bump — still v64) bounded StateUpdates (gap-audit T1-5,
///   T2-12): a tick's deltas may now span several `StateUpdate`s (each
///   repeats the snapshot fields; a remote client gets at most 48 KiB a tick,
///   the rest on later ticks), and the frame cap drops from 16 MiB to
///   `MAX_WIRE_PACKET_LEN` (tag + 64 KiB). No packet shape changed, and a v64
///   client already accumulated deltas across StateUpdates; frames between
///   the two caps could never decode anyway. See `state_outbox`.
/// - v65 (2026-10-06): join world flags (gap-audit T2-9). `JoinAcceptPacket`
///   gains trailing `world_rules: WorldRules` (world type, flat ground, water
///   depth, Workshop void, time lock, mobs, explosives, fire spread, keep
///   inventory) + `worldgen_version: u32`; `JoinRequestPacket` gains trailing
///   `worldgen_version: u32`. The joiner now waits for `JoinAccept` and builds
///   its world meta from it (seed + rules + spawn) before generating terrain.
///   A server that can't decode a JoinRequest still reads its leading
///   `protocol_version` ([`peek_protocol_version`]) so an older client gets
///   the mismatch reason instead of silence.
/// - v66 (2026-10-06): WebSocket join origin (Spec 08 §9.0.1 T-JOIN-RELAY,
///   WebSocket residual). `JoinRequestPacket` gains trailing `ws_host: String`
///   (the normalised `host[:port]` a WS joiner dialled). A WS join now signs
///   `axenstax-join:ws-host:<ws_host>` instead of `axenstax-join:unbound`; a
///   dedicated server with `--public-host` refuses any other host, and signs
///   its `JoinAccept` identity proof over the same origin. QUIC and in-process
///   joins are unchanged. Bumped because a v65 WS client signs `unbound`,
///   which a v66 server refuses — the version reason is clearer.
/// - v67 (2026-10-06, MP-A3): server-held death + server projectiles.
///   `PacketType::Respawn = 57` (C→S, empty), `PlayerEventType::Died` and
///   `PlayerEventType::Respawned { x, y, z }` (S→C), and
///   `EntityKind::Projectile = 39`, all appended. A dead joiner stays dead on
///   the server until it asks to respawn (the 40-tick revive BRIDGE is gone);
///   a dedicated server's dispenser arrows fly, hit and reach joiners.
/// - v68 (2026-10-07, MP-D2a): joiners see the server's mobs and are hurt by
///   them. `EntityUpdate` gains trailing `vx`/`vy`/`vz` + `flags`
///   ([`entity_flags`]: hurt flash, baby, tamed, Satoshi) and is sent
///   changed-only; entity events are filtered per client by an interest
///   radius around a joiner's body (`entity_broadcast`). `InputPacket` gains
///   trailing `armour_points` + `health_delta`: a joiner's health is the
///   server's (it lands mob and lava/fire hits server-side), and the client
///   reports only the changes it still owns (eating, regen, poison,
///   starvation). Packet shapes CHANGED, hence the bump.
/// - v69 (2026-10-07, Phase B2a): the server pushes chunks to joiners.
///   `ChunkDataPacket` (tag 3, until now decoded but never sent) gains its
///   side data (`meta`, render-visible `entities`, face `attachments`) and
///   continuation packets; `JoinRequestPacket` gains trailing
///   `render_distance: u8`; `InputPacket` gains trailing `chunk_ack: u32`
///   (the push's credit window), `chunk_drops: Vec<ChunkDrop>` (columns the
///   client let go of) and `render_distance: u8` (its current one). Server
///   block changes reach a joiner only for chunks it has been sent. See
///   `chunk_push` and Spec 04 §4.1.
/// - v70 (2026-10-07, MP-D2b): joiners act on the server's mobs. Appended:
///   `PacketType::EntityAttack = 58` and `EntityInteract = 59` (C→S: a swing
///   or a one-shot right-click — feed, tame, shear, milk, lead on/off, sit —
///   on an entity named by its `ProtocolId`, or `InteractKind::LeadToPost`, a
///   Lead on a fence post; the held item is the client's word),
///   `InteractOutcome = 60` (S→C, to the asker: accepted / items consumed / a
///   note code; the weapon wears only on an accepted swing) and `KillEvent =
///   61` (S→C, to the killer: species, why credited — `kill_reason` —,
///   position, flags); `PlayerEventType::DiedOf { cause }` (the death
///   screen's real cause), `ArmourWorn { hits }` (server-landed hits wear the
///   joiner's armour) and `Bred { offspring }` (a baby of an animal this
///   joiner fed); `entity_flags::TETHERED`. Kills and breeds a joiner makes
///   credit that joiner, never a host's player nor a later joiner in its slot.
/// - v71 (2026-10-07, Phase B2b): touched columns. A joiner whose terrain
///   generator matches the host's is pushed only the columns that differ from
///   generation; for every other column within its push radius the server
///   sends `PacketType::ColumnLocal = 4` ([`ColumnLocalPacket`]
///   `{ cx, cz, hash }`, the hash of the server's live column) in the same
///   ordered, numbered chunk stream, and the joiner generates it itself and
///   checks the hash. `JoinAcceptPacket` gains trailing `chunk_note_radius:
///   u8` (the server's push limit when it sends notes, `0` when it pushes
///   everything); `InputPacket` gains trailing `column_mismatch:
///   Option<ColumnMismatch>` (a sticky "push me everything" switch, set when
///   a local column's generation did not hash as the note said).
///   `--chunk-sync touched` is the default. See `chunk_verdict`, `chunk_push`
///   and Spec 04 §4.1.
/// - v72 (2026-10-07, C1): the server yields a joiner's breaks.
///   `InputPacket` gains trailing `mined: Vec<MinedBlock>` (after B2b's
///   `column_mismatch`: the cells its survival break arm mined, each with the
///   tool it mined with). The server computes the drop — crop, tool-tier mine
///   drop + bonus, Satori on the world's secret — and grants it by
///   `InventoryGrant`; a joined client no longer grants itself break drops.
///   Packet shape CHANGED, hence the bump.
/// - v73 (2026-10-07, C2a): a joiner's hunger, eating and sleep
///   are the server's. Appended: `PacketType::ItemAction = 62` (C→S,
///   [`ItemActionPacket`]: `Eat` with the held-food claim, or `Sleep` at a
///   bed) and `ItemActionOutcome = 63` (S→C, to the asker: accepted / items
///   consumed / a note code); `StateUpdatePacket` gains trailing
///   `own_hunger: u8` (the addressed client's hunger as the server holds
///   it). The server runs every joiner's metabolism and ignores a reported
///   heal (`InputPacket.health_delta` counts losses only).
///   FU3 (2026-10-07, NO bump — no shape change): `entity_flags::
///   PRODUCT_NOT_READY` (bit 32) on a mirrored cow or sheep whose milk or
///   wool isn't ready; 0 means ready or unknown, so either side may be older.
/// - v74 (2026-10-07, C2b): a joiner's crafting and Q-drops are mirrored on
///   the server.
///   `ItemAction` appends `Craft { grid, table }` (= 2) and `Drop` (= 3,
///   the held claim of `Eat`); both fire-and-forget (no outcome). The server
///   mirrors a craft on its shadow of the joiner's inventory and spawns a
///   Q-drop as a real ground item; a grant that doesn't fit the shadow
///   spills at the joiner's feet.
/// - v75 (2026-10-08, C3a-2a): the server mirrors a joiner's inventory window, click for
///   click. Appended: `PacketType::WindowOp = 64` (C→S, [`WindowOpPacket`]
///   `{ op_seq, op: WireWindowOp, digest }`: `Click(window::WindowClick)`,
///   `OpenPlayer`, `OpenTable { cell }`, `SetAutoRefill { on }`), never
///   answered. `window::WindowClick`, `window::WindowSlot` and
///   `crafting::CraftSlot` become wire data (append-only); a drag's slot
///   list is bounded at 45. The server applies the same `window::apply` to
///   its copy of the joiner's window (36 slots, armour, cursor, grid,
///   station), behind the client's edits, and tallies digest mismatches
///   (log-only). `ItemAction::Craft` (= 2) is unused: the craft is the
///   result click; a v75 server ignores it and tallies it.
/// - v76 (2026-10-08, C3a-fix-1): a joiner's window stays in lockstep. The server numbers every
///   change it makes to a joiner's window — a grant (a pickup's too), an
///   accepted request's owed take, an armour-wear hit, a swing's weapon wear —
///   as a window event (1, 2, 3… per connection), queues it, and applies it
///   to its copy only up to the count the client reports having applied.
///   S→C carriers gain trailing `window_event: u32` (0 = changes nothing):
///   `InventoryGrantPacket`, `InteractOutcomePacket`,
///   `ItemActionOutcomePacket`, `PlayerEventPacket` (for `ArmourWorn`). C→S
///   packets the server judges against the window gain trailing
///   `events_applied: u32`: `InputPacket` (then `edit_hands:
///   Vec<EditHand>`, each edit's own hotbar slot and hand),
///   `WindowOpPacket`, `ItemActionPacket`, `EntityInteractPacket` and
///   `EntityAttackPacket` (after a new `hotbar_slot: u8`, the swing's slot).
///   `ItemAction` appends `GrantUnfit { event, count }` (= 4): the part of a
///   grant that didn't fit the client comes back as a real ground item the
///   server spawns, never a client-local spill.
/// - v77 (2026-10-08, C3b-1): shared chests, dispensers and furnaces for
///   joiners. `WireWindowOp` appends `OpenContainer { cell }` (= 4) and
///   `Container(container_window::ContainerClick)` (= 5; Withdraw, Deposit,
///   Sort, DumpMatching, Restock, TakeAll, Furnace, append-only);
///   `WindowOpPacket` appends, after v76's `events_applied`, `touched:
///   Vec<WireWindowSlot>` (≤ 122, the slots a container op changed on the
///   client) and `claims: Vec<(WireWindowSlot, WireSlot)>` (≤ 122, the
///   client's pre-op values of the player slots a container op acts on).
///   Appended S→C: `ContainerOpened = 65` ([`ContainerOpenedPacket`] `{ cell,
///   kind, slots ≤ 72, furnace, refused }`) and `WindowSlotSet = 66`
///   ([`WindowSlotSetPacket`] `{ op_seq_applied, reason, sets ≤ 122,
///   furnace, window_event }`: a per-slot correction of a container op, or a
///   push of what changed in the open container — never a whole window; a
///   set that changes player slots is a numbered window event,
///   `window_event` ≠ 0). `item_kind::PLAN = 4` is reserved for a Plan
///   placeholder in a [`WireStack`]. A container op's window digest covers
///   the container.
/// - v78 (2026-10-08, C3b-fix-a):
///   container corrections that conserve items across container ops (a phantom
///   spent another way before its correction lands is tallied, not closed,
///   until C3d; Spec 04 §4.2g). Every
///   container view the server sends a joiner is a numbered window event:
///   [`ContainerOpenedPacket`] appends `window_event: u32` (0 for a
///   refusal), and every [`WindowSlotSetPacket`] (push or correction) is
///   numbered. A set names container slots only; a correction's player part
///   is an item delta, appended after `window_event`: `take: Vec<(u8,
///   WireStack)>` (≤ 122; take N of X, from a hint slot first) and `give:
///   Vec<WireStack>` (≤ 122; each give's unfit part comes back as
///   `ItemAction::GrantUnfit` naming the event, one per give in order).
///   [`WindowOpPacket`] appends `client_ok: bool` (the client's own
///   `ClickResult::ok()`).
/// - v79 (2026-10-08, C3b-2):
///   composters, drying racks, campfires, item frames and bee hives for
///   joiners. `ItemAction` appends `UseBlock { cell, hotbar_slot, held_kind,
///   held_id, held_full }` (= 5): a right-click on one of them, applied by
///   the server to its real block entity (`block_use`). [`ItemActionOutcomePacket`]
///   appends `wear_held: bool` (shears on a hive wear instead of being
///   taken). [`StateUpdatePacket`] appends `block_views:
///   Vec<BlockEntityView>` (`{ cell, kind, view }`: a frame's item and
///   rotation, a campfire's fuel, smoke, smoulder, raid tint and cooking
///   slots, a rack's logs, a composter's input and output, a hive's honey),
///   reliable and in line with the chunk pushes, sent whenever a view
///   changes and after each push of its chunk.
/// - v80 (2026-10-08, C3c-1): a joiner's block-edit uses are
///   mirrored. [`InputPacket`] appends, after v76's `edit_hands`,
///   `use_tags: Vec<UseTag>` ([`UseTag`] `{ x, y, z: i32, kind: u8, slot:
///   u8, used: WireSlot, tool: WireItem }`; `kind` is `use_edits::UseKind`,
///   append-only: BucketFill 0, BucketEmpty 1, Sow 2, PlantPapyrus 3,
///   GrowGrass 4, GrowCrop 5, Salt 6, Erase 7, TapRubber 8, Till 9,
///   DoorUpper 10; v83 HangPrint 11). A use tag pairs with the last edit of its cell in its
///   input, and counts with `mined` against [`MAX_MINED_PER_INPUT`] (16 in
///   all). The server runs the use's rule on its copy of the joiner's
///   inventory (take what it used, add what it made, wear its tool), log-only.
/// - v81 (2026-10-08, C3c-2): a joiner's
///   bow, slingshot, cart placement and fishing are requests the server runs.
///   `ItemAction` appends `Shoot { weapon: ShotWeapon, hotbar_slot,
///   held_kind, held_id, held_full, yaw, pitch, charge: u16 }` (= 6;
///   [`ShotWeapon`] Bow = 0, Slingshot = 1), `PlaceCart { cell, hotbar_slot,
///   held_kind, held_id, held_full }` (= 7), `Cast { hotbar_slot, held_kind,
///   held_id, held_full }` (= 8) and `Reel { … }` (= 9).
///   [`ItemActionOutcomePacket`] appends `bite_after: u16` (an accepted
///   cast's wait for the server's bite). Lighting an unlit campfire (a
///   stick's friction, flint and steel, the Magnesium Firestarter) is a
///   `UseBlock`. New `item_actions::ItemNote` codes 19..=26.
/// - v82 (2026-10-08, C3c-1-fix): a use's
///   overflow is the client's, and a refused use is undone. [`UseTag`]
///   appends `unfit: u8` (after `tool`): how many of the use's product the
///   client's bag could not take (0 or 1). The server spawns exactly that as
///   a real ground item at the joiner (a spawn its copy can't corroborate is
///   believed within the joiner's bound) and its copy adds the rest.
///   [`StateUpdatePacket`] appends `refused_uses: Vec<RefusedUse>` (after
///   `block_views`; [`RefusedUse`] `{ x, y, z: i32, kind: u8, note: u8 }`,
///   `note` an `item_actions::ItemNote` code): each use-tagged edit the
///   server refused, once, per client, in line after its send-back; the
///   client undoes the use from its own record.
/// - v83 (2026-10-08, C3c-3a): a joiner's Plans are tracked by
///   marker. [`WireItem`] appends `Plan { marker: [u8; 32], developed: bool }`
///   (= 3; `plan::marker`, SHA-256 of the whole `PlanData`): a Plan's
///   `full_item` in a [`WireStack`] (still `item_kind::PLAN`, id 0) and in
///   every `WireItem` field. `ItemAction` appends `PlanMinted { source: u8,
///   x, y, z: i32, face: u8, hotbar_slot: u8, spent: WireSlot, plan:
///   WireItem }` (= 10; `plan_mint::MintSource` CaptureCommit 0, CaptureArt
///   1), never answered. `use_edits::UseKind` appends `HangPrint` (= 11): a
///   developed Plan hung as a cyanotype print, its `used` the Plan. The
///   server holds a joiner's Plan as a marker placeholder
///   (`plan::PlanData::marker_placeholder`) and takes it by marker, log-only.
/// - v84 (2026-10-09, C3c-3b): face attachments live in the
///   server's world. `ItemAction` appends `Attach { x, y, z: i32, face: u8,
///   hotbar_slot, held_kind, held_id, held_full }` (= 11: paint wallpaper or
///   lay blank paper, answered) and `Detach { x, y, z: i32, face: u8 }`
///   (= 12: peel it, the recovered item granted). [`StateUpdatePacket`]
///   appends `attachment_changes: Vec<AttachmentChange>` (after
///   `refused_uses`; [`AttachmentChange`] `{ x, y, z: i32, face: u8, att:
///   Option<PushedAttachment> }`): every attachment change in a chunk the
///   client holds, reliable and in line. New `item_actions::ItemNote` codes
///   27..=28.
/// - v85 (2026-10-09, MP-D2c-1): riding runs on the server.
///   [`InteractKind`] appends `Mount` (= 8): a joiner rides a steed or a
///   parked cart by request; the server seats it, steers the mount from its
///   input each tick (the input's movement axes, yaw, sneak and held jump)
///   and pins its body to the seat. [`entity_flags`] appends `RIDDEN = 64`
///   (mobs and carts), [`player_flags`] `SEATED = 8`. [`StateUpdatePacket`]
///   appends `own_riding: Option<u32>` (after `attachment_changes`): the
///   addressed client's mount, server-driven. New
///   `mob_interact::InteractNote` code 18 (`MountTaken`).
/// - v86 (2026-10-09): server-owned joiner death, InventorySync (tag 67),
///   ItemAction::OpenGrave (= 13), PlayerEventType::GraveAt (= 7).
/// - v87 (2026-10-09): CreativeGive (= 14), per-npub joiner sync.
/// - v88 (2026-10-09, OC): [`InventorySyncPacket`] appends `owed` (after
///   `slots`): the correction debt the whole-window replacement carries, so a
///   joiner's unpaid correction debt survives a reconnect on both copies
///   (empty after a death).
/// - v89 (2026-10-13, C3d partial delivery accepted locally; no push): Action (68),
///   ActionReceipt (69), Recovery (70) and AppliedActionAck (71) metadata.
///   JoinAccept appends fixed inventory
///   mode, random128-bit action namespace and life. Recovery Describe is
///   paginated; world-stream receipt/fence application is distinct from
///   socket reception. Mirror remains default. Strict is PARTIAL / PARKED,
///   internally selected only; unsupported mutations fail closed. Canonical
///   recovery installation, durable-body release and suffix replay are pending.
/// - v90 (private handover source checkpoint): Handover 72, PersonalSync 73,
///   JoinAccept.has_personal_state and authoritative Respawned.respawns,
///   alongside the historically accepted C3d v89 metadata above.
/// - v91 (combined handover and D2c-2): integrates that personal continuation
///   and sequential unpredicted source-backed entity packs in both inventory
///   modes; PackResult 74, PackView 75, explicit PACK flag. Automated combined
///   regression gates passed; owner manual sessions remain separate.
/// - v92 (D2c-3 foundation): explicit common progression contexts, mandatory
///   empty initial personal Sync1, appended QuestResult76/QuestView77. Live
///   quest intent/request delivery is implemented in the following slice.
/// - v93 (Fray): native "Host Game" and its joins run on Fray (ALPN
///   `axenstax/…`, Fray's hello and LAN beacon) instead of plain QUIC on
///   7700/7705. Game packets and the join challenge are unchanged; the join
///   origin is Fray's TLS exporter under `EXPORTER-axenstax-join-v1`.
/// - v94 (building variants): new block ids 320..=372 (wood and stone
///   slabs, stairs, doors, trapdoors, fence gates and walls). No packet shape
///   changed. A client without them would render the ids as AIR (the registry
///   fallback), drawing voids and predicting walks through the shapes, and its
///   inventory window would drop the items, so bumping forces clean rejection
///   of stale clients.
/// - v95 (2026-10-23, terrain T1): the world is 256 blocks tall (sections
///   cy 0..=15; a pushed column is 16 chunks) and records its terrain
///   generator. [`JoinAcceptPacket`] appends `generator: u32` (after
///   `has_personal_state`): the world's generator, which the joiner builds
///   its terrain with; its `worldgen_version` is now the host's fingerprint
///   for that generator. [`JoinRequestPacket`] appends
///   `generator_fingerprints: Vec<GeneratorFingerprint>` (after
///   `render_distance`; `{ generator, fingerprint: u32 }`): the joiner's
///   fingerprint for every generator after v2 (v2's stays in
///   `worldgen_version`, the same value as before). A `ColumnLocal` hash
///   covers 16 chunks.
/// - v96 (D2c-3 ordered park): two append-only fixed handover `Frame`
///   variants, FreezeFence (13) and Parked (14). Consent drains the
///   recipient's normal receive and application up to the fence before it
///   parks and signs the Parked proof (Spec 04 "Wire 96 ordered park").
/// - v97 (2026-11-08, living world S3): **New block ids 373..=375** (Feast
///   Table, Feast Marker, Commons Stone) and two `ItemNote` codes
///   (`NeedsGuests` = 29, `NothingToShare` = 30). No packet shape changed. A
///   client without them resolves the ids to `AIR` (the registry fallback),
///   drawing voids where a table or marker stands, so the bump refuses it at
///   join. A Feast Marker's guest count rides `BlockChange.meta`.
/// - v98 (2026-11-09, living world Tier 2 S3): **New block id 376** (Worn
///   Path: grass walked over often, written by the authority as an ordinary
///   `BlockChange`). No packet shape changed. A client without it resolves the
///   id to `AIR` and would draw a hole in the grass, so the bump refuses it at
///   join. The use record itself (days, nights) is authority-side and never
///   on the wire.
/// - v99 (2026-11-09, living world Tier 2 S8): **New block id 377** (Blighted
///   Crop: a crop taken by blight, written by the authority as an ordinary
///   `BlockChange` whose `meta` is the index of the crop kind it came from). No
///   packet shape changed. A client without it resolves the id to `AIR` and
///   would show a hole in the field, so the bump refuses it at join.
/// - v100 (2026-11-09, living world Tier 2 S10): **New packet `RegionPeople`
///   (tag 79)**, server to client: for the regions a joiner has been pushed, how
///   many distinct people built there (at most 8) and `u` x 255, changed-only and
///   at most every 10 s (`region_people`). Counts only, never a name or key. A
///   client without it would draw a joined world's bloom without the
///   built-together and lived-in terms, so the bump refuses it at join.
/// - v100, also (2026-11-09, living world Tier 2 S6): **New block id 378** (Commons
///   Shelf: a chest-sized shared container). No packet shape changed: it opens,
///   updates and closes through the chest container packets
///   (`ContainerKind::Chest { tier: ChestTier::Shelf }`, the tier APPENDED after
///   Satori), and the authority's fill and looted byte rides `BlockChange.meta`
///   and the chunk push like any block's. A client without it resolves the id to
///   `AIR` and cannot read a `Shelf` tier, so the bump refuses it at join.
/// - v100, also (2026-11-09, living world Tier 2 S7): **New block id 379 (Site Board)**;
///   `ItemAction::SiteBoard { pos, op }` (= 15, appended: add a job, tick or
///   untick a task, take one off; the last two name the task by index and the
///   job the asker saw there, so a stale view is refused) and `BlockViewKind::SiteBoard` (= 5) /
///   `BlockView::SiteBoard { tasks }` (a board's job list as `(job number,
///   done)` pairs, sent on `StateUpdatePacket::block_views` and again after a
///   chunk push, so a late joiner is shown it). A client without them cannot
///   decode the new variants (and would show a hole for the id), so the bump
///   refuses it at join.
/// - v101 (2026-11-13, off-hand plan slice 2): **the off-hand reaches the
///   wire.** `WindowClick::Offhand { right }` (= 11) and
///   `WindowClick::SwapHands { slot }` (= 12, the F key) are appended, and
///   `WireWindowSlot::Offhand` (= 5) names the slot in corrections, pushes and
///   the join-time sync; the window digest hashes the off-hand after the
///   armour. Every use packet carries its hand (`hands::Hand`, Main = 0,
///   Off = 1): `ItemActionPacket.hand` and `EntityInteractPacket.hand`
///   (appended after `events_applied`), `EditHand` gains a fourth element and
///   `UseTag` appends `hand`. The avatar wire carries the tool type and the
///   off-hand: `InputPacket` and `PlayerState` append `held_tool`, `off_kind`,
///   `off_id`, `off_tool` ([`HeldWire`]). Every shape above changed, so a v100
///   peer cannot decode them; the bump refuses it at join.
/// - v102 (2026-11-25, 0.2.42): **meaning changes with no shape change.** A
///   furnace click's source (`WindowClick` on a furnace slot) is any inventory
///   slot (0..36, hotbar and bag) or `furnace::TAKE_BACK` (255, take Input or
///   Fuel back; Output ignores the source); v101 read only the hotbar and took
///   Input or Fuel back with an empty selected slot, so the two would predict
///   different moves and the server's correction would rebuild the wrong one.
///   New block id 385 (Cobbled Deepslate), with 381..=384 reserved in the
///   registry (never placed, granted or claimed as an item). `item_kind::ARMOUR`
///   (= 5) on the avatar wire's held item: presentation only, and a v101 server
///   would read it as `Hand::Other` in the possession fallback. A v101 peer
///   decodes every packet but disagrees on these meanings, so the bump refuses
///   it at join (`protocol_mismatch_reason`).
///
/// - Tier 3 dev v102 (2026-11-16, Tier 3 S1, the Places slice; journey-spec only, see v106): S1 (Tier 3 places):
///   `WorldRules.pace` (a `u8`, appended last: 0 no turn, 1 Sprint, 2 Steady, 3
///   Saga); packets 80 PlaceState and 82 HearthView and block 381 follow in the
///   same version. The wire shape of `WorldRules` changed, so a v101 peer cannot
///   decode a `JoinAccept`; the bump refuses it at join. A `pace` above 3 refuses
///   the join as malformed on the client.
///
///   Block 381, the Hearth (step 3 of the slice), is part of this same version: an
///   older peer would read the id as AIR. `EditRefusal::NotOfThisPlace` is host-internal
///   (a refused edit is sent back as any other is) and changes no packet.
///
///   Packet 80, `PlaceState` (step 5a), server to client: `PlaceStatePacket { seq, full,
///   places: Vec<PlaceView>, gone: Vec<PlaceGone> }` (at most 64 of each list per packet),
///   the Places in the joiner's interest. A `PlaceView` was 24 bincode bytes of bits and a
///   coarse step (29 from v105, below), never a name, a key or a progress value. The first packet of a connection
///   is the one full snapshot; then changed-only, each packet numbered with the joiner's own
///   `seq`. An older peer drops the unknown tag, but the bump refuses it at join first.
///
///   Packet 82, `HearthView` (step 5b), both ways: the private Hearth window, outside the typed
///   action queue (served on arrival in both inventory modes). Client to server
///   `HearthRequest { hearth, op: Open | Refresh | Close, incarnation }`, the incarnation
///   allocated by the client per view (1 for the first `Open` of a connection); server to client
///   `HearthReply { hearth, incarnation, view: Option<HearthViewBody> }`, `None` meaning closed.
///   A full body is about 3 KiB: at most 64 names and 16 guests, each name 32 bytes.
///
/// - Tier 3 dev v103 (2026-11-18, Tier 3 S2, the Welcome): `ItemAction::Hearth { cell, op }` (= 16,
///   appended) with `HearthOp::Welcome { token: GuestToken }` (appended after `Close`), the
///   member's Welcome of a present guest (T §7.3, §11.3); `ItemNote::NoSuchGuest` (33), the one
///   refusal ("That traveller isn't here now."). This is **S2's one bump**. A v102 peer cannot
///   decode the new variants, so the bump refuses it at join.
/// - Tier 3 dev v104 (2026-11-19, Tier 3 S3, C5, the free claim): `InputPacket.edit_free: Vec<bool>`, appended
///   after `shield_raised` and index-aligned to `block_changes` (T §11.3). A placement's claim that
///   it was predicted free; read by the server only for a placement. A length different from
///   `block_changes` makes the input's edits malformed (all refused). A v103 peer cannot decode the
///   longer input, so the bump refuses it at join. S3's other wire item is the Strict action's
///   `free` (`ActionIntent::Edit` and `DoorPlace`, appended), in this same version.
/// - Tier 3 dev v105 (2026-11-23, Tier 3 S5, the Bloomery and the Village stage): `PlaceView` (packet 80)
///   appends `asks: [u8; 3]` (the Place's current asks, 0 an empty slot) and `closed_asks: u16`
///   (bit N set while ask N, shown at the previous recount, is closed until the next one; never
///   saved). A view is 29 bincode bytes. `PlaceSent::plan` sends any view difference on the next
///   beat, so an ask-only change needs no new rule. This is S5's only wire change (block 384 rides
///   it; `ItemAction` is unchanged). A v104 peer cannot decode the longer view, so the bump refuses
///   it at join.
/// - v106 (2026-11-26, main 0.2.42 merged into Tier 3): Tier 3's dev versions 102 to 105 above
///   were numbered on the journey-spec branch while main released its own v102 (0.2.42) with a
///   different meaning. No released build holds the Tier 3 numbers, so the merged wire takes the
///   next number above both: main's v102 meanings (furnace click source, block 385, held
///   `item_kind::ARMOUR`) plus every Tier 3 wire addition (packets 80 and 82, `WorldRules.pace`,
///   `ItemAction::Hearth`, `ItemNote::NoSuchGuest` = 33, `InputPacket.edit_free`, the 29-byte
///   `PlaceView`), and blocks 381 to 384 are Tier 3's real blocks, not reserved stand-ins. Either
///   side's v102..v105 peer is refused at join.
/// - v103 (2026-11-26, 0.2.43, pt1124): **the Spyglass.** `ToolType::Spyglass`
///   is tool byte 13 in every item and on the avatar wire; `InputPacket`
///   appends `spyglass_raised: bool` (the look: the server walks the body at
///   sneak speed by it and relays it); `player_flags::SIGHTING` (0x20) is the
///   relayed raised pose. A v102 peer decodes neither the byte nor the field, so
///   the bump refuses it at join (`protocol_mismatch_reason`).
/// - v107 (2026-11-26, main 0.2.43 merged into Tier 3, 0.3.1): main released v103 (0.2.43, the
///   Spyglass) with the meanings below while Tier 3 held v106 (0.3.0, a local tester build).
///   The merged wire takes the next number above both: every v106 meaning plus main's v103
///   items. `InputPacket` keeps main's released order (`shield_raised`, then `spyglass_raised`),
///   and Tier 3's `edit_free` follows them. Main's v103 peer, and Tier 3's v106 peer, are
///   refused at join.
/// - v108 (2026-11-28, Tier 3 S11, the maker's mark key, T1 and T2): a `PlanData` of version 2
///   (`plan::MARKED_PLAN_VERSION`) appends `mark: Option<MarkKey>` (`plan_codec`), and a plaque
///   row's credit tag gains the values 2 and 3 (a mark follows). Every packet, pack and window
///   that carries an `Item::Plan` body can hold one, which a v107 peer cannot decode, so the bump
///   refuses it at join. A version-1 Plan and an unmarked plaque row encode exactly as in v107.
/// - v109 (2026-11-29, Tier 3 S12a, the Gate: S12a's one bump; its later steps extend it in place): blocks
///   386 (`GATE_ARCH`) and 387 (`SIGNAL_LAMP`), which a v108 peer would read as unknown; and packet 83,
///   `GateState`, server to client (`gates_wire::GateStatePacket { seq, full, arches, gone }`, at most 64
///   of each list per packet): the lines in the joiner's pushed columns, each a cell, a lamp
///   (`Dark | Lit | LitForYou`, per viewer: `LitForYou` only to the viewer whose verified persona the
///   working arch names while it is a current Kin/Kith contact of the host) and a `has_line` bit. Never
///   a persona, a runtime key or a pet name. The first packet of a connection is the one full snapshot,
///   then changed-only. `JoinRequestPacket` gains trailing `via_gate: bool` (D6): a Gate join, seated
///   only when the verified rider is a current Kin/Kith contact of the host and its working arch names
///   them, else refused with `gates::NO_LINE` (one sentence for every cause); seated, it arrives under
///   the arch (D7). Packet 84, `GateEntered`, server to client (`gates_wire::GateEnteredPacket { x, y,
///   z }`, the keystone): the joiner's cart entered the buffer of the working arch whose line names it
///   after a full run-up (D11), sent to that rider only and only while its lamp is `LitForYou`. A v108
///   peer is refused at join.
/// - v110 (2026-12-03, Tier 3 S8a, the Gas Works): block 388 (`GAS_WORKS`) and `PowerDeviceKind::GasWorks`
///   (bincode tag 18), which a v109 peer would read as unknown. No packet, field or `ItemAction` changes:
///   a joiner's Gas Works device is rebuilt from the block id (`chunk_intake`), and ask 12 and the Town
///   ride the existing `PlaceView` (packet 80, `asks`, `closed_asks` bit 12). The same build carries Tier 3
///   S8g-1's Grappling Hook (`ToolType::GrapplingHook`, appended variant, tool wire byte 14
///   `inventory::GRAPPLING_HOOK_WIRE`), which a v109 peer could not rebuild as an item; the rope itself is
///   not on the wire. A v109 peer is refused at join.
/// - v111 (2026-12-03, Tier 3 S6b-1, a joined seat takes a copy of a Plan): packet 81, `PlanBody`,
///   both ways (`plan_body_wire`: up `PlanBodyRequest { seq, cell }`; down `PlanBodyReply::Head {
///   seq, cell, marker, free, len, chunks }`, `Chunk { seq, index, bytes }` of exactly 16 384 bytes but
///   the last, or `None { seq, why }`); `ItemAction::PlanCopy { read_seq, cell, marker, free,
///   hotbar_slot }` (= 17, appended); `ItemNote::LookAgain` (34). A joined copy is the canonical
///   unmarked copy (`plan_copy::canonical_copy`). A v110 peer cannot decode the new variant, so the
///   bump refuses it at join.
/// - v112 (2026-12-05, Tier 3 S8g-2 merged above S6b-1's v111, the grappling hook for joined seats): `InputPacket` appends
///   `grapple_fire` and `grapple_release` (after `edit_free`), the step's two rope edges, which the
///   server authorises at the step from its copy's effective off-hand, then `body_epoch` (u32, the
///   `own_body.epoch` the input was authored for: a fire of another epoch is dropped at intake);
///   `StateUpdatePacket` appends
///   `own_body: Option<OwnBody>` (the addressed joiner's body epoch, the first input of that epoch,
///   velocity, ground, flight and water flags and rope, `RopeWire`) and
///   `player_ropes: Option<BoundedList<PeerRope, 256>>` (each rope as an index, a cell and a face,
///   in the first packet of a tick only). No packet tag, `ItemAction`, tool byte or block id. A v111
///   peer is refused at join (S8g-2 was built as 111 and renumbered at its merge).
/// - v113 (2026-12-07, Tier 3 S9 merged above S8g-2's v112; the S9 wire was v111 on `tier3-s9`, from S9-1 through
///   S9-9 and the S9-10a carry-in, and is renumbered here, the Great Works): blocks 389 to 392 (the Foundation Stone, shown as
///   the Cornerstone; the Keystone; the Work Plaque; the Ribbon), which a v110 peer would read as unknown. No
///   packet, field or `ItemAction` changes in S9-1: the joined Work window and its packet are S9-9's. Tier 3 S9-9
///   extends the same number in place (one bump for S9): `PlaceView`
///   appends `works: [Option<WorkView>; 4]` (`works_wire`, indexed by Work id − 1: the stone, a state code
///   Under way 0 / Raising 1 / Raised lesser 2 / Raised full 3, and per-viewer flags thanks-for-you 1, garlands 2,
///   you-garlanded 4, hand-ready 8; no name, key, count or progress; 33 bincode bytes with no Work, 47 with one).
///   Packet 85, `WorkView`, both ways: `WorkRequest { target: Stone | Plaque | Ribbon (cell), op: Open | Refresh
///   | Close, incarnation, opening: u32 }` (a fresh `opening` at every Open) and `WorkReply { target,
///   incarnation, opening, offer: u32, body: Option<WorkBody> }` (labels only, at most 8 KiB, only to the asker,
///   reach-checked, a refresh at most once per 20 ticks per seat, one open view per seat, `None` once when the
///   view can no longer stand; the client drops a reply whose `opening` is not its open window's). `ItemAction::Work
///   { stone, opening, op }` (= 18, after S6b-1's `PlanCopy` = 17; it was 17 on `tier3-s9`), ops append-only: `Pick(id)`,
///   `BuildStage`, `RaiseHold`, `RaiseLetGo`, `Thank { offer, to_slot, part }`, `ThankWork`, `HangRibbon { offer,
///   thanks_slot, cell, face }`, `RaiseAgain`. `ItemNote` 34 `LookAgain` (S6b-1's number and meaning), then 35
///   `NotYet`, 36 `NotAgain`, 37 `AlreadyThanked`, 38 `NoRibbonHere`, 39 `NoRoomToRecord`, 40 `SignInToHelp`, 41
///   `NotRaising`. A `Thank`, `ThankWork` or `HangRibbon` is judged on the seat's open Plaque view under `opening`
///   (`stone` is not read for them); `HangRibbon`'s `face` is 0..5 = +X, -X, +Y, -Y, +Z, -Z
///   (`works_wire::FACES`), the Ribbon going in the cell beside `cell` on that face. An offer also goes stale when
///   the Work row's revision moves (a wash, a restore, any change). A keyless joiner's `Thank` or `HangRibbon` is
///   `SignInToHelp`; its `ThankWork` gives one garland per visit (slot and attach generation). `PlayerEventType::DiedOf`
///   appends `kept_at_hearth: bool`, the authority's word on a joiner's death (kept by a safe footprint or, since
///   S9-9, a raised Work's halo, the rule every body now dies by); the joined death screen reads it over its own
///   view. Packet 80's interest also takes the source of every halo over a held column (one bucket per column). A
///   joined Plaque view stands within 12 blocks of the plaque (the Raise's reach, so the raising-day window a
///   joined client opens when a Work in view turns raised stands); other views keep container reach. The client's
///   packet-85 arm is native only. A v112 peer is refused at join.
///
/// v114 (Tier 3 S6b-2): packet 86 `PlanUpload` (a joined Mirror seat's Plan body in file form: up
///   `Head` 0, `Chunk` 1, `Cancel` 2; down `Ack` 0, `Ready` 1, `None` 2, `Taken` 3), `ItemAction::PlanBuild
///   { upload_seq, anchor, rot, marker, hotbar_slot, quote }` (= 19, fixed size: the quote travels as its
///   digest), `ItemNote` 42 to 45, packet 81's reply `MarkedHead` (= 3). A v113 peer is refused at join.
///
/// v115 (Tier 3 S8b P1): `EntityKind::Blimp` (= 40), `ItemAction::PlaceBlimp { cell, hotbar_slot, held_kind,
///   held_id, held_full }` (= 20), `MaterialId::BlimpEnvelope` (wire 169). A v114 peer is refused at join.
///
/// v116 (Tier 3 S17, room notice): `ChatDeliverPacket.room_shared` (appended bool: the world's chat is
///   shared with a room outside the game). A v115 peer is refused at join.
///
/// v117 (guardian copy GC-2, the name mark): `InputPacket.chat_copied` (appended bool),
///   `ChatDeliverPacket.from_copied` (appended bool), `PlayerEventType::ChatCopied { on }`. A v116 peer
///   is refused at join.
///
/// v118 (Tier 3 S12d, joiners ride out): `GateStatePacket.salt` (appended, the connection's random 32
///   bytes), `ArchView.dest_tag` (appended, SHA-256 of "axenstax-gate-tag-v1", the salt and the persona
///   the line names), `JoinRequestPacket.arriving_from` (appended `Option<[u8; 32]>`). Packet 84 now
///   also goes to a joiner for a full run-up ride into any working arch with a line, and appends `lamp`
///   (the rider's lamp) and `dest_tag` (the line's tag), both judged at the ride, so the client dispatches
///   from the ride and not from its last packet 83. A v117 peer is refused at join.
///
/// v119 (one bump for two lanes, Plans carry block state and Tier 3 books):
///   - Plans: a `PlanData` of version 3 (`plan::META_PLAN_VERSION`) appends
///     `cell_meta: Vec<u8>` after its `mark`, one state byte per cell (`plan_codec`, `plan_meta`), in every
///     packet that carries a Plan (an item in a window or a grant, packet 81's body, packet 86's upload). A
///     v118 peer would misread one, so it is refused at join. Plans with no state encode as before.
///   - Books: `item_kind::BOOK` (= 6, a Book and Quill or a Written Book as a body-less
///     stand-in: its pages never cross the wire), `MaterialId::Book` (wire 170), and
///     `PushedEntity::Sign.player` (appended bool: the sign's words are a player's, not the game's, for
///     the joiner's reading rule; the writer's key is never sent). A v118 peer is refused at join.
///
/// v120: HearthViewBody appends the stock and time cues, ContainerOpened appends two optional Auto stop
///   offers and ItemAction appends PlanStop (21). A v119 or earlier peer is refused at join.
///
/// v121: HearthViewBody appends the irrigation cue. Work id 4 is the Aqueduct in the fourth slot
///   of `PlaceView.works`, and id 3 (added before any release) the Library in the third.
///   A signed-in joiner begins and raises a Great Work: packet 85's `WorkBody::Stone` appends `choices`
///   (each Work id and why the asker may not choose it), `build` (the stage's button and its price as
///   `(block id, count)` rows) and `note`; `WorkItemOp::Pick` and `BuildStage` are served, and `BuildStage`
///   names the body's offer; a Foundation Stone or Keystone edit is accepted, or refused with a
///   `RefusedUse` of `kind` 255 carrying the reason; `ItemNote` 46 `SomeoneElseSets`, 47 `ClearSocket`.
///   A Library's shelf (Spec W §3.7a): packet 85 appends `WorkTarget::Shelf` and `WorkBody::Shelf`;
///   `WorkItemOp` appends `TakeDown` (8), naming a row of the body's offer; `PlanBodyRequest` appends
///   `shelf`, the design wanted; packet 86 appends `UploadPurpose::Leave`, `PlanUploadUp::Prove` and
///   `PlanUploadDown::Challenge`, and `UploadRefusal` 18 `Shelf`; `ItemNote` 48 `DrawingStays`,
///   49 `NotYourDrawing`, 50 `InAMoment`.
///   Peers through v120 lack the cue, the definition and these shapes and are refused at join.
/// v122 adds the Scythe (tool byte 15). A v121 peer cannot restore that stack.
pub const PROTOCOL_VERSION: u32 = 122;

/// The `protocol_version` of a JoinRequest payload that doesn't decode as this
/// build's `JoinRequestPacket` (an older or newer client's shape). It is the
/// packet's first field, a fixint `u32` LE, in every version. `None` when the
/// payload is shorter than that.
pub fn peek_protocol_version(payload: &[u8]) -> Option<u32> {
    payload.get(..4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The refusal a joiner on another protocol version is shown.
pub fn protocol_mismatch_reason(client: u32) -> String {
    format!("Protocol mismatch: client v{client}, server v{PROTOCOL_VERSION}")
}

/// Magic bytes for LAN discovery packets. `discovery.rs` hardcodes the same
/// `*b"AXNS"` literal directly (both writing and checking it) rather than
/// referencing this named constant, so this one has no consumer.
#[allow(dead_code)]
pub const ANNOUNCE_MAGIC: [u8; 4] = *b"AXNS";

/// LAN discovery broadcast port.
pub const DISCOVERY_PORT: u16 = 7705;

/// Game server QUIC port.
pub const SERVER_PORT: u16 = 7700;

/// Serialize a packet with a type tag prefix.
pub fn serialize_packet<T: Serialize>(packet_type: PacketType, payload: &T) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.push(packet_type as u8);
    let payload_bytes = bincode::serialize(payload).expect("serialization failed");
    buf.extend_from_slice(&payload_bytes);
    buf
}

/// Deserialize a packet, returning the type tag and remaining bytes.
pub fn deserialize_header(data: &[u8]) -> Option<(PacketType, &[u8])> {
    if data.is_empty() {
        return None;
    }
    let tag = match data[0] {
        1 => PacketType::ClientInput,
        2 => PacketType::StateUpdate,
        3 => PacketType::ChunkData,
        4 => PacketType::ColumnLocal,
        10 => PacketType::JoinRequest,
        11 => PacketType::JoinAccept,
        12 => PacketType::JoinReject,
        20 => PacketType::Disconnect,
        21 => PacketType::PlayerEvent,
        30 => PacketType::Ping,
        31 => PacketType::Pong,
        40 => PacketType::ServerAnnounce,
        50 => PacketType::Challenge,
        51 => PacketType::OperatorSnapshot,
        52 => PacketType::ResourcePackSuggest,
        53 => PacketType::InventoryGrant,
        54 => PacketType::ChatSay,
        55 => PacketType::ChatDeliver,
        56 => PacketType::DeviceInteract,
        57 => PacketType::Respawn,
        58 => PacketType::EntityAttack,
        59 => PacketType::EntityInteract,
        60 => PacketType::InteractOutcome,
        61 => PacketType::KillEvent,
        62 => PacketType::ItemAction,
        63 => PacketType::ItemActionOutcome,
        64 => PacketType::WindowOp,
        65 => PacketType::ContainerOpened,
        66 => PacketType::WindowSlotSet,
        67 => PacketType::InventorySync,
        68 => PacketType::Action,
        69 => PacketType::ActionReceipt,
        70 => PacketType::Recovery,
        71 => PacketType::AppliedActionAck,
        72 => PacketType::Handover,
        73 => PacketType::PersonalSync,
        74 => PacketType::PackResult,
        75 => PacketType::PackView,
        76 => PacketType::QuestResult,
        77 => PacketType::QuestView,
        78 => PacketType::KeepPass,
        79 => PacketType::RegionPeople,
        80 => PacketType::PlaceState,
        81 => PacketType::PlanBody,
        82 => PacketType::HearthView,
        83 => PacketType::GateState,
        84 => PacketType::GateEntered,
        85 => PacketType::WorkView,
        86 => PacketType::PlanUpload,
        _ => return None,
    };
    Some((tag, &data[1..]))
}

/// Maximum network packet payload size (64 KB). Bincode deserialization of
/// untrusted data is capped at this limit to prevent OOM from crafted length
/// prefixes on Vec/String fields.
pub const MAX_PACKET_SIZE: u64 = 65_536;

/// Largest whole game packet on the wire: the 1-byte type tag plus a payload
/// of at most [`MAX_PACKET_SIZE`]. Anything bigger can never decode (the
/// payload trips `safe_deserialize`'s limit), so it is also the transport
/// frame cap on both ends (`network::MAX_FRAME_LEN`, the WebSocket accept
/// config) — one number, so a receiver never buffers a frame it is bound to
/// throw away. Senders stay under it: `StateUpdate`s are split by
/// `state_outbox` (with headroom), and `RemoteClient::send_input` moves the
/// block changes that don't fit an input packet into the next one.
pub const MAX_WIRE_PACKET_LEN: usize = 1 + MAX_PACKET_SIZE as usize;

/// Safely deserialize a network packet payload with a size limit.
/// Prevents OOM attacks from malicious bincode length prefixes.
/// S11b G3b (H3) — through `bounded::decode`, so the limit is really kept (bincode 1.3's slice decode drops
/// it); the layout is `bincode::serialize`'s, and bytes after the packet are refused, as before.
pub fn safe_deserialize<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T, bincode::Error> {
    crate::bounded::decode(payload, MAX_PACKET_SIZE, crate::bounded::Trailing::Reject)
}

/// Compress block data with LZ4 for chunk transmission (the server's chunk
/// push, `chunk_push`). Measured over real saves and fresh terrain
/// (2026-10-07): a terrain chunk is about 2.3 KB (max about 4.4 KB), an
/// all-air one about 50 bytes.
pub fn compress_chunk(block_data: &[u8]) -> Vec<u8> {
    lz4_flex::compress_prepend_size(block_data)
}

/// Maximum expected uncompressed chunk size.
/// A 16x16x16 chunk is 8192 bytes of u16 block IDs + a 512-byte player-placed
/// mask = 8704 bytes (`Chunk::wire_bytes`). 16 KiB keeps ~2x headroom.
const MAX_CHUNK_DECOMPRESSED: usize = 16_384;

/// Decompress LZ4 chunk data with size limit to prevent decompression bombs.
/// Rejects payloads whose prepended size exceeds MAX_CHUNK_DECOMPRESSED.
pub fn decompress_chunk(compressed: &[u8]) -> Result<Vec<u8>, String> {
    // The prepended size is a little-endian u32 in the first 4 bytes.
    if compressed.len() >= 4 {
        let claimed_size = u32::from_le_bytes([
            compressed[0], compressed[1], compressed[2], compressed[3],
        ]) as usize;
        if claimed_size > MAX_CHUNK_DECOMPRESSED {
            return Err(format!(
                "LZ4 decompression bomb: claimed {claimed_size} > {MAX_CHUNK_DECOMPRESSED}"
            ));
        }
    }
    lz4_flex::decompress_size_prepended(compressed)
        .map_err(|e| format!("LZ4 decompress: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wire bump must touch the spec: Spec 04 states the version in force, and
    /// this fails the moment the constant and that sentence disagree.
    #[test]
    fn spec_04_states_the_current_protocol_version() {
        let spec = include_str!("../../../docs/spec/04-networking.md");
        let sentence = format!("The current wire version is `{PROTOCOL_VERSION}`");
        assert!(
            spec.contains(&sentence),
            "PROTOCOL_VERSION is {PROTOCOL_VERSION}: update the addendum at the top of \
             docs/spec/04-networking.md to say \"{sentence}\" (and log the bump)"
        );
    }

    #[test]
    fn item_ref_roundtrip() {
        use super::{ItemRef, item_kind};
        for r in [ItemRef::Empty, ItemRef::Block(42), ItemRef::Tool(2), ItemRef::Material(7)] {
            let (k, id) = r.to_wire();
            assert_eq!(ItemRef::from_wire(k, id), r);
        }
        assert_eq!(ItemRef::Empty.to_wire(), (0, 0));
        assert_eq!(item_kind::EMPTY, 0);
    }

    #[test]
    fn player_state_extended_roundtrip() {
        let p = PlayerState {
            player_index: 1,
            x: 1.0, y: 2.0, z: 3.0,
            yaw: 0.5, pitch: -0.2,
            health: 18.0,
            held_kind: item_kind::TOOL,
            held_id: 2,
            anim_state: 1,
            flags: 0b101,
            skin_key: 0xDEAD_BEEF_CAFE, held_tool: crate::protocol::HeldWire::NO_TOOL, off_id: 0, off_kind: 0, off_tool: crate::protocol::HeldWire::NO_TOOL,
        };
        let bytes = bincode::serialize(&p).unwrap();
        let back: PlayerState = safe_deserialize(&bytes).unwrap();
        assert_eq!(back.held_kind, item_kind::TOOL);
        assert_eq!(back.held_id, 2);
        assert_ne!(back.flags & player_flags::SWINGING, 0);
        assert_ne!(back.flags & player_flags::ON_GROUND, 0);
        assert_eq!(back.flags & player_flags::CROUCHING, 0); // not set in 0b101
        assert_eq!(back.anim_state, 1);
        assert_eq!(back.skin_key, 0xDEAD_BEEF_CAFE, "skin_key survives the bincode round-trip");
    }

    #[test]
    fn protocol_version_bumped() {
        // D2c-2 — v91, source-backed entity packs after handover's v90.
        // v92 — D2c-3 quest foundation; v93 — "Host Game" and its joins on Fray;
        // v94 — building variants, block ids 320..=372.
        // v95 — terrain T1: 256-block world, per-world terrain generator.
        // v96 — D2c-3 ordered park: FreezeFence (13) and Parked (14) frames.
        // v97 — living world S3: block ids 373..=375, two ItemNote codes.
        // v98 — living world Tier 2 S3: block id 376 (Worn Path), no packet change.
        // v99 — living world Tier 2 S8: block id 377 (Blighted Crop), no packet change.
        // v100 — living world Tier 2 S10: RegionPeople (79), a new packet.
        // v100 — living world Tier 2 S6: block id 378 (Commons Shelf), `ChestTier::Shelf`, no packet change.
        // v100 — living world Tier 2 S7: Site Board (379), ItemAction::SiteBoard, BlockView::SiteBoard.
        // v101 — off-hand plan slice 2: the hand on every use packet, WindowClick::Offhand (= 11) and SwapHands (= 12), WireWindowSlot::Offhand (= 5), the tool type and the off-hand on the avatar wire.
        // v102 — 0.2.42: furnace click source is any inventory slot or TAKE_BACK; block 385 (Cobbled Deepslate), 381..=384 reserved; held item kind ARMOUR = 5.
        // Tier 3 dev v102 — Tier 3 S1: `WorldRules.pace` (packets 80 and 82 and block 381 follow in the same version).
        // Tier 3 dev v103 — Tier 3 S2: `ItemAction::Hearth` (= 16), `HearthOp::Welcome`, `ItemNote::NoSuchGuest` (33).
        // Tier 3 dev v104 — Tier 3 S3: `InputPacket.edit_free`, appended.
        // v106 — main 0.2.42 merged into Tier 3: both sides' additions, above both numbers.
        // main v103 — 0.2.43: ToolType::Spyglass (tool byte 13), InputPacket.spyglass_raised, player_flags::SIGHTING (0x20).
        // v107 — main 0.2.43 merged into Tier 3: main's v103 above Tier 3's 106.
        // v108 — Tier 3 S11: a version-2 `PlanData` carries its mark key; the plaque tag gains 2 and 3.
        // v109 — Tier 3 S12a: blocks 386 and 387 (the Gate Arch and the Signal Lamp), packets 83 (GateState) and 84 (GateEntered).
        // v110 — Tier 3 S8a: block 388 (the Gas Works) and power device tag 18, no packet change.
        // v111 — Tier 3 S6b-1: packet 81 (PlanBody), ItemAction::PlanCopy (= 17), ItemNote::LookAgain (34).
        // v112 — Tier 3 S8g-2 (built as 111, renumbered at its merge above S6b-1): `InputPacket.grapple_fire`/`grapple_release`, `StateUpdatePacket.own_body`/`player_ropes`.
        // v113 — Tier 3 S9 (built as 111 on tier3-s9, renumbered at its merge above v112): blocks 389 to 392, packet 85 (WorkView), ItemAction::Work (= 18), ItemNote 35 to 41.
        // v114 — Tier 3 S6b-2: packet 86 (PlanUpload), ItemAction::PlanBuild (= 19), ItemNote 42 to 45, packet 81 MarkedHead (= 3).
        // v115 — Tier 3 S8b P1: EntityKind::Blimp (= 40), ItemAction::PlaceBlimp (= 20), MaterialId::BlimpEnvelope (169).
        // v116 — Tier 3 S17: ChatDeliverPacket.room_shared (the room notice).
        // v117 — guardian copy GC-2: InputPacket.chat_copied, ChatDeliverPacket.from_copied, PlayerEventType::ChatCopied.
        // v118 — Tier 3 S12d: GateStatePacket.salt, ArchView.dest_tag, JoinRequestPacket.arriving_from.
        // v119 — Plans carry block state (a version-3 PlanData appends cell_meta after its mark) and
        // Tier 3 books (item_kind::BOOK = 6, MaterialId::Book 170, PushedEntity::Sign.player).
        // v120 — Hearth and building changes.
        // v121 — the Aqueduct and the Hearth irrigation cue.
        assert_eq!(super::PROTOCOL_VERSION, 122);
    }

    #[test]
    fn inventory_grant_roundtrip() {
        // Death-drops phase 2b — server → client stack delivery when a
        // server-simulated player picks up a dropped item.
        let pkt = InventoryGrantPacket {
            item_kind: item_kind::MATERIAL,
            item_id: 4,
            count: 3,
            full_item: WireItem::None,
            window_event: 0x0102_0304,
        };
        let bytes = serialize_packet(PacketType::InventoryGrant, &pkt);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::InventoryGrant, "header tag 53 maps back");
        let back: InventoryGrantPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.item_kind, item_kind::MATERIAL);
        assert_eq!(back.item_id, 4);
        assert_eq!(back.count, 3);
        assert_eq!(back.full_item, WireItem::None);
        assert_eq!(back.window_event, 0x0102_0304, "v76 — the grant's window event survives");
    }

    #[test]
    fn wire_item_roundtrips_every_variant() {
        // Death-drops phase 3 — the full-fidelity payload must survive the
        // same bincode path the packets take, on both carriers.
        for w in [
            WireItem::None,
            WireItem::Tool { tool_type: 3, material: 2, durability: 37 },
            WireItem::Armour { slot: 1, material: 4, durability: 165 },
            // C3c-3a (v83) — a Plan by marker.
            WireItem::Plan { marker: [0x5A; 32], developed: true },
        ] {
            let pkt = InventoryGrantPacket {
                item_kind: item_kind::EMPTY,
                item_id: 0,
                count: 1,
                full_item: w,
                window_event: 1,
            };
            let bytes = serialize_packet(PacketType::InventoryGrant, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            let back: InventoryGrantPacket = safe_deserialize(payload).unwrap();
            assert_eq!(back.full_item, w, "grant carries {w:?} intact");

            let spawn = EntitySpawn {
                id: 9,
                kind: EntityKind::Item,
                x: 1.0,
                y: 2.0,
                z: 3.0,
                yaw: 0.0,
                health: 0,
                item_kind: item_kind::EMPTY,
                item_id: 0,
                item_count: 1,
                full_item: w,
            };
            let bytes = serialize_packet(PacketType::StateUpdate, &spawn);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            let back: EntitySpawn = safe_deserialize(payload).unwrap();
            assert_eq!(back.full_item, w, "spawn carries {w:?} intact");
        }
        // C3c-3a — `Plan` is variant 3 (after Armour), its marker's 32 bytes
        // then `developed`, ahead of the grant's trailing `window_event`.
        let pkt = InventoryGrantPacket {
            item_kind: item_kind::PLAN,
            item_id: 0,
            count: 1,
            full_item: WireItem::Plan { marker: [0x5A; 32], developed: true },
            window_event: 0,
        };
        let bytes = serialize_packet(PacketType::InventoryGrant, &pkt);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        let n = payload.len();
        assert_eq!(&payload[n - 41..n - 37], &3u32.to_le_bytes(), "Plan = 3");
        assert_eq!(&payload[n - 37..n - 5], &[0x5A; 32]);
        assert_eq!(payload[n - 5], 1, "developed");
    }

    #[test]
    fn wire_item_unknown_discriminant_is_an_error_not_a_panic() {
        // A NEWER peer's appended variant (v83 appended `Plan` = 3; 9 is
        // still unassigned) must fail the decode cleanly. The join-time version gate is what actually keeps
        // such a peer out; this pins that the decoder never panics if one
        // slips through.
        let pkt = InventoryGrantPacket {
            item_kind: item_kind::EMPTY,
            item_id: 0,
            count: 1,
            full_item: WireItem::None,
            window_event: 1,
        };
        let bytes = serialize_packet(PacketType::InventoryGrant, &pkt);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        let mut payload = payload.to_vec();
        // Overwrite the first byte of the trailing (fixint u32) variant index
        // with an unassigned discriminant.
        // v76 — `window_event` (a u32) follows `full_item` now.
        let n = payload.len();
        payload[n - 8] = 9;
        let back: Result<InventoryGrantPacket, _> = safe_deserialize(&payload);
        assert!(back.is_err(), "unknown WireItem discriminant must not decode");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn chat_say_roundtrip() {
        let pkt = ChatSayPacket { text: "hello world".to_string() };
        let bytes = serialize_packet(PacketType::ChatSay, &pkt);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::ChatSay, "header tag 54 maps back");
        let back: ChatSayPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.text, "hello world");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn chat_deliver_roundtrip() {
        let pkt = ChatDeliverPacket {
            from_pubkey: Some([0x42; 32]),
            from_name: "Builder".to_string(),
            text: "welcome!".to_string(),
            kind: ChatWireKind::Player,
            room_shared: false,
            from_copied: true,
        };
        let bytes = serialize_packet(PacketType::ChatDeliver, &pkt);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::ChatDeliver, "header tag 55 maps back");
        let back: ChatDeliverPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.from_pubkey, Some([0x42; 32]));
        assert_eq!(back.from_name, "Builder");
        assert_eq!(back.text, "welcome!");
        assert_eq!(back.kind, ChatWireKind::Player);
        assert!(!back.room_shared);
        assert!(back.from_copied, "the name mark round-trips");
    }

    /// A `System` line carries no speaker — `from_pubkey` must round-trip as
    /// `None` rather than some sentinel value.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn chat_deliver_system_line_has_no_speaker() {
        let pkt = ChatDeliverPacket {
            from_pubkey: None,
            from_name: "System".to_string(),
            text: "Chat needs a verified sign-in.".to_string(),
            kind: ChatWireKind::System,
            room_shared: true,
            from_copied: false,
        };
        let bytes = serialize_packet(PacketType::ChatDeliver, &pkt);
        let (_ptype, payload) = deserialize_header(&bytes).unwrap();
        let back: ChatDeliverPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.from_pubkey, None);
        assert_eq!(back.kind, ChatWireKind::System);
        assert!(back.room_shared, "the room flag round-trips");
        assert!(!back.from_copied);
    }

    #[test]
    fn device_interact_roundtrip() {
        // Negative and large coordinates both: `pos` is signed world space, and
        // a lever at x = -3000 must not come back as a lever somewhere else.
        for pos in [(0, 64, 0), (-3, 70, 12), (-3000, 5, 2_000_000)] {
            let pkt = DeviceInteractPacket { pos };
            let bytes = serialize_packet(PacketType::DeviceInteract, &pkt);
            assert_eq!(bytes.len(), 1 + 12, "tag + three i32s, nothing else");
            let (ptype, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(ptype, PacketType::DeviceInteract, "header tag 56 maps back");
            let back: DeviceInteractPacket = safe_deserialize(payload).unwrap();
            assert_eq!(back.pos, pos);
        }
    }

    #[test]
    fn device_interact_rejects_a_truncated_or_overlong_payload() {
        // Same posture as every other packet: a malformed body decodes to an
        // error the dispatch arm drops, never a partial interaction.
        let bytes = serialize_packet(
            PacketType::DeviceInteract,
            &DeviceInteractPacket { pos: (1, 2, 3) },
        );
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert!(
            safe_deserialize::<DeviceInteractPacket>(&payload[..payload.len() - 1]).is_err(),
            "a truncated body must not decode"
        );
        // Trailing junk is refused too — bincode's fixint decode is exact-size.
        let mut long = payload.to_vec();
        long.push(0xFF);
        assert!(
            safe_deserialize::<DeviceInteractPacket>(&long).is_err(),
            "trailing bytes must not decode"
        );
    }

    #[test]
    fn input_packet_roundtrip() {
        let pkt = InputPacket {
            tick: 42,
            x: 1.5, y: 80.0, z: -3.25,
            yaw: 0.5, pitch: -0.1,
            health: 18.0,
            held_item: 7,
            held_kind: item_kind::TOOL,
            held_id: 2,
            move_forward: 0.8, move_right: -0.3,
            sprint: true, sneak: false, jump: true, toggle_flight: false,
            break_block: false, place_block: true, toggle_inventory: false,
            drop_item: false,
            hotbar_slot: Some(4),
            block_changes: vec![BlockChange { x: 0, y: 64, z: 0, new_block: 3, meta: 0 }],
            armour_points: 11,
            health_delta: -1.5,
            chunk_ack: 77,
            chunk_drops: vec![ChunkDrop { cx: -3, cz: 9, as_of: 70 }],
            render_distance: 6,
            column_mismatch: Some(ColumnMismatch { cx: 1, cz: 2, server_hash: 3, client_hash: 4 }),
            mined: vec![MinedBlock {
                x: 0,
                y: 64,
                z: 0,
                tool: WireItem::Tool { tool_type: 0, material: 3, durability: 100 },
            }],
            events_applied: 12,
            edit_hands: vec![(4, item_kind::BLOCK, 3, crate::hands::Hand::Main)],
            use_tags: vec![UseTag {
                x: 0,
                y: 65,
                z: 0,
                kind: 2,
                slot: 4,
                used: Some(WireStack { item_kind: item_kind::MATERIAL, item_id: 9, count: 1, full_item: WireItem::None }),
                tool: WireItem::Tool { tool_type: 9, material: 1, durability: 50 },
                unfit: 1, hand: crate::hands::Hand::Main,
            }], held_tool: crate::protocol::HeldWire::NO_TOOL, off_id: 0, off_kind: 0, off_tool: crate::protocol::HeldWire::NO_TOOL,
            shield_raised: true,
            spyglass_raised: true,
            edit_free: vec![true],
            grapple_fire: true,
            grapple_release: false,
            body_epoch: 3,
            chat_copied: true,
        };
        let bytes = bincode::serialize(&pkt).unwrap();
        let back: InputPacket = safe_deserialize(&bytes).unwrap();
        // v104 (Tier 3 S3, C5) — the free claim of each edit survives the round trip.
        assert_eq!(back.edit_free, vec![true]);
        // v111 (Tier 3 S8g-2) — and so do the rope edges.
        assert_eq!((back.grapple_fire, back.grapple_release, back.body_epoch), (true, false, 3));
        // v117 (guardian copy GC-2) — and the copy flag.
        assert!(back.chat_copied);
        // C3c-1 (v80) — the use tags survive the round-trip.
        assert_eq!(back.use_tags, pkt.use_tags);
        assert_eq!(back.column_mismatch, pkt.column_mismatch);
        // C3a-fix-1 (v76) — the window-event count and each edit's hand.
        assert_eq!(back.events_applied, 12);
        assert_eq!(back.edit_hands, pkt.edit_hands);
        // C1 (v72) — the mined cells and their tools survive the round-trip.
        assert_eq!(back.mined, pkt.mined);
        assert_eq!(back.chunk_ack, 77);
        assert_eq!(back.render_distance, 6);
        assert_eq!(back.chunk_drops, pkt.chunk_drops);
        assert_eq!(back.tick, pkt.tick);
        // MP-D2a (v68) — the trailing vitals survive the round-trip.
        assert_eq!(back.armour_points, 11);
        assert_eq!(back.health_delta, -1.5);
        assert_eq!(back.hotbar_slot, pkt.hotbar_slot);
        // Tool-capable held ref survives the round-trip.
        assert_eq!(back.held_kind, item_kind::TOOL);
        assert_eq!(back.held_id, 2);
        // Legacy block-only field still preserved alongside the new pair.
        assert_eq!(back.held_item, 7);
        assert_eq!(back.block_changes.len(), 1);
        assert_eq!(back.block_changes[0].new_block, 3);
    }

    /// bincode 1 is positional, so `InputPacket`'s trailing fields must sit in
    /// the order each protocol bump appended them: D2a's vitals (v68), then
    /// B2a's chunk-push feedback (v69), then B2b's column-mismatch switch
    /// (v71), then C1's mined cells (v72). Pinned on the wire bytes, so a
    /// merge that reorders them fails here rather than on a live join.
    #[test]
    fn input_packet_trailing_fields_are_in_append_order() {
        let head = InputPacket { block_changes: Vec::new(), ..Default::default() };
        let pkt = InputPacket {
            armour_points: 0xA5,
            health_delta: 2.5,
            chunk_ack: 0x0102_0304,
            chunk_drops: vec![ChunkDrop { cx: -1, cz: 7, as_of: 9 }],
            render_distance: 0x5C,
            column_mismatch: Some(ColumnMismatch {
                cx: 3,
                cz: -4,
                server_hash: 0x1122_3344,
                client_hash: 0x5566_7788,
            }),
            mined: vec![MinedBlock { x: 3, y: -4, z: 5, tool: WireItem::None }],
            events_applied: 0x0A0B_0C0D,
            edit_hands: vec![(2, 0x11, 0x0304, crate::hands::Hand::Main)],
            use_tags: vec![UseTag {
                x: 6,
                y: -7,
                z: 8,
                kind: 0x0B,
                slot: 4,
                used: Some(WireStack { item_kind: 3, item_id: 0x0506, count: 1, full_item: WireItem::None }),
                tool: WireItem::None,
                unfit: 1, hand: crate::hands::Hand::Main,
            }],
            edit_free: vec![true],
            grapple_fire: true,
            grapple_release: false,
            body_epoch: 0x0708_090A,
            ..head.clone()
        };
        let base = bincode::serialize(&head).unwrap();
        let bytes = bincode::serialize(&pkt).unwrap();
        // v68 (MP-D2a): armour_points u8, health_delta f32.
        let mut tail = vec![0xA5];
        tail.extend_from_slice(&2.5f32.to_le_bytes());
        // v69 (B2a): chunk_ack u32, chunk_drops (u64 length + entries),
        // render_distance u8.
        tail.extend_from_slice(&0x0102_0304u32.to_le_bytes());
        tail.extend_from_slice(&1u64.to_le_bytes());
        for v in [-1i32, 7] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&9u32.to_le_bytes());
        tail.push(0x5C);
        // v71 (B2b): column_mismatch (`Some` tag + cx, cz, server_hash,
        // client_hash).
        tail.push(1);
        for v in [3i32, -4] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&0x1122_3344u32.to_le_bytes());
        tail.extend_from_slice(&0x5566_7788u32.to_le_bytes());
        // v72 (C1): mined (u64 length + entries: x, y, z i32, then the
        // WireItem's u32 variant tag — None = 0).
        tail.extend_from_slice(&1u64.to_le_bytes());
        for v in [3i32, -4, 5] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&0u32.to_le_bytes());
        // v76 (C3a-fix-1): events_applied u32, then edit_hands (u64 length +
        // entries: slot u8, held_kind u8, held_id u16).
        tail.extend_from_slice(&0x0A0B_0C0Du32.to_le_bytes());
        tail.extend_from_slice(&1u64.to_le_bytes());
        tail.extend_from_slice(&[2, 0x11]);
        tail.extend_from_slice(&0x0304u16.to_le_bytes());
        // v101: each edit's hand closes it (`Hand` is a u32 variant index, Main = 0).
        tail.extend_from_slice(&0u32.to_le_bytes());
        // v80 (C3c-1): use_tags (u64 length + entries: x, y, z i32, kind u8,
        // slot u8, used (`Some` tag, then item_kind u8, item_id u16, count
        // u8, full_item's u32 variant tag), tool's u32 variant tag, and
        // (v82) unfit u8).
        tail.extend_from_slice(&1u64.to_le_bytes());
        for v in [6i32, -7, 8] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&[0x0B, 4, 1, 3]);
        tail.extend_from_slice(&0x0506u16.to_le_bytes());
        tail.push(1);
        tail.extend_from_slice(&0u32.to_le_bytes());
        tail.extend_from_slice(&0u32.to_le_bytes());
        // v82 (C3c-1-fix): each use tag closes with `unfit` u8.
        tail.push(1);
        // v101: each use tag then carries its hand (Main = 0).
        tail.extend_from_slice(&0u32.to_le_bytes());
        // v101: held_tool u8, off_kind u8, off_id u16, off_tool u8 and then
        // shield_raised (a bool, one byte); v103: spyglass_raised (a bool) follows
        // (all zero in a default-built one).
        tail.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0]);
        // v104 (Tier 3 S3, C5): edit_free (u64 length + one byte a claim).
        tail.extend_from_slice(&1u64.to_le_bytes());
        tail.push(1);
        // v111 (Tier 3 S8g-2): grapple_fire, then grapple_release (a bool each), then the body
        // epoch (u32) close the packet.
        tail.extend_from_slice(&[1, 0]);
        tail.extend_from_slice(&0x0708_090Au32.to_le_bytes());
        // v117 (guardian copy GC-2): chat_copied (a bool) closes it.
        tail.push(0);
        // Everything before the appended fields is unchanged, and the
        // appended fields close the packet in append order (`None` is one
        // `0` byte).
        let prefix = bytes.len() - tail.len();
        assert_eq!(&bytes[prefix..], &tail[..]);
        assert_eq!(&bytes[..prefix], &base[..base.len() - (1 + 4 + 4 + 8 + 1 + 1 + 8 + 4 + 8 + 8 + 7 + 8 + 2 + 4 + 1)]);
    }

    #[test]
    fn state_update_roundtrip_with_v2_fields() {
        let pkt = StateUpdatePacket {
            tick: 100,
            players: vec![],
            block_changes: vec![],
            world_time: 6000,
            last_acked_input: 42,
            entity_spawns: vec![EntitySpawn {
                id: 7,
                kind: EntityKind::Brigand,
                x: 10.0, y: 64.0, z: 20.0,
                yaw: 0.0, health: 20,
                item_kind: 0, item_id: 0, item_count: 0,
                full_item: WireItem::None,
            }],
            entity_updates: vec![],
            entity_despawns: vec![3],
            reserve_richness: 0.75,
            reserve_target_sats: 60_000,
            reserve_current_sats: 45_230,
            rain_ticks_left: 900,
            storm_ticks_left: 300,
            own_hunger: 0,
            block_views: Vec::new(),
            refused_uses: Vec::new(),
            attachment_changes: Vec::new(),
            own_riding: None,
            own_body: None,
            player_ropes: None,
        };
        let bytes = bincode::serialize(&pkt).unwrap();
        let back: StateUpdatePacket = safe_deserialize(&bytes).unwrap();
        assert_eq!(back.last_acked_input, 42);
        assert_eq!(back.entity_spawns.len(), 1);
        assert_eq!(back.entity_spawns[0].id, 7);
        assert!(matches!(back.entity_spawns[0].kind, EntityKind::Brigand));
        assert_eq!(back.entity_despawns, vec![3]);
        assert!((back.reserve_richness - 0.75).abs() < 1e-6);
        assert_eq!(back.reserve_target_sats, 60_000);
        assert_eq!(back.reserve_current_sats, 45_230);
        assert_eq!(back.rain_ticks_left, 900);
        assert_eq!(back.storm_ticks_left, 300);
    }

    #[test]
    fn state_update_roundtrip_with_cart_entity() {
        // Rail freight Phase 1 (v45): a cart broadcasts as EntityKind::Cart with
        // its lerped Position + facing yaw, neutral health (0 — not a combat
        // entity). The spawn + a same-tick update must bincode-round-trip equal.
        let pkt = StateUpdatePacket {
            tick: 200,
            players: vec![],
            block_changes: vec![],
            world_time: 12_000,
            last_acked_input: 0,
            entity_spawns: vec![EntitySpawn {
                id: 9,
                kind: EntityKind::Cart,
                x: 5.5, y: 65.0, z: 12.5,
                yaw: 1.5707964, health: 0,
                item_kind: 0, item_id: 0, item_count: 0,
                full_item: WireItem::None,
            }],
            entity_updates: vec![EntityUpdate {
                id: 9,
                x: 6.5, y: 65.0, z: 12.5,
                yaw: 1.5707964, state: 0,
                ..Default::default()
            }],
            entity_despawns: vec![],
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
        let bytes = bincode::serialize(&pkt).unwrap();
        let back: StateUpdatePacket = safe_deserialize(&bytes).unwrap();
        assert_eq!(back.entity_spawns.len(), 1);
        assert_eq!(back.entity_spawns[0].id, 9);
        assert!(matches!(back.entity_spawns[0].kind, EntityKind::Cart));
        assert_eq!(back.entity_spawns[0].health, 0);
        assert!((back.entity_spawns[0].yaw - 1.5707964).abs() < 1e-6);
        assert_eq!(back.entity_updates.len(), 1);
        assert_eq!(back.entity_updates[0].id, 9);
        assert!((back.entity_updates[0].x - 6.5).abs() < 1e-6);
    }

    #[test]
    fn entity_update_carries_velocity_and_flags() {
        // MP-D2a (v68) — what a joiner's mirror needs to draw a mob: its
        // velocity (walk cycle, smoothing) and the render flags.
        let upd = EntityUpdate {
            id: 4,
            x: 1.0,
            y: 65.0,
            z: -3.0,
            yaw: 0.5,
            state: 2,
            vx: 0.12,
            vy: -0.08,
            vz: 0.0,
            flags: entity_flags::HURT | entity_flags::BABY,
            flags2: entity_flags2::BREED_BLOCKED | entity_flags2::OWN_PET,
        };
        let bytes = bincode::serialize(&upd).unwrap();
        // id + 4 f32 + state + 3 f32 + flags + flags2, fixint.
        assert_eq!(bytes.len(), 4 + 16 + 1 + 12 + 1 + 1);
        let back: EntityUpdate = safe_deserialize(&bytes).unwrap();
        assert_eq!(back, upd);
    }

    #[test]
    fn state_update_roundtrip_with_weather_fields() {
        // v59 — weather sync (P9). `rain_ticks_left`/`storm_ticks_left` are
        // ticks-REMAINING (a duration), not the server's absolute
        // `rain_until`/`storm_until`, and must survive the wire untouched.
        let pkt = StateUpdatePacket {
            tick: 5_000,
            players: vec![],
            block_changes: vec![],
            world_time: 6000,
            last_acked_input: 0,
            entity_spawns: vec![],
            entity_updates: vec![],
            entity_despawns: vec![],
            reserve_richness: 0.0,
            reserve_target_sats: 0,
            reserve_current_sats: 0,
            rain_ticks_left: 1_800,
            storm_ticks_left: 600,
            own_hunger: 0,
            block_views: Vec::new(),
            refused_uses: Vec::new(),
            attachment_changes: Vec::new(),
            own_riding: None,
            own_body: None,
            player_ropes: None,
        };
        let bytes = bincode::serialize(&pkt).unwrap();
        let back: StateUpdatePacket = safe_deserialize(&bytes).unwrap();
        assert_eq!(back.rain_ticks_left, 1_800);
        assert_eq!(back.storm_ticks_left, 600);
    }

    /// Pins the REAL (if surprising) behaviour of a v58 peer's shorter
    /// `StateUpdatePacket` (no `rain_ticks_left`/`storm_ticks_left` on the
    /// wire): it does NOT gracefully decode with zeros. `#[serde(default)]`
    /// is well-known to work for a self-describing format (JSON: a missing
    /// key is just absent from the map), but bincode 1 is positional —
    /// `Deserializer::deserialize_struct` hands the derived impl a
    /// `SeqAccess` whose `len` is the CURRENT struct's field count (13 here),
    /// not the byte stream's actual length. It always attempts to read all
    /// 13 slots and propagates the inner decode's `UnexpectedEof` the moment
    /// bytes run out, rather than reporting "no more elements" so the
    /// `#[serde(default)]` fallback can kick in. `save.rs`'s `read_tail` /
    /// `deserialize_world_save_tolerant` documents this EXACT gotcha for
    /// `WorldSave` ("`#[serde(default)]`, which is inert on this format") and
    /// works around it with a manual, EOF-tolerant field-by-field decode.
    ///
    /// Doing the same for `StateUpdatePacket` here would mean reimplementing
    /// `safe_deserialize`'s `MAX_PACKET_SIZE` guard by hand for a manual
    /// per-field cursor decode (that guard is exactly what stands between
    /// untrusted network bytes and a length-prefix OOM) — real, security-
    /// sensitive work, and not proportionate: `hosted_server.rs`'s
    /// `protocol_version` check (`req.protocol_version != PROTOCOL_VERSION`)
    /// rejects a mismatched JoinRequest before a `StateUpdatePacket` is EVER
    /// exchanged, so a v58-shaped one reaching a v59 decoder is unreachable
    /// in production today. `#[serde(default)]` is kept on the two fields
    /// anyway — consistent with every prior append (v53's `exhibits`, v49's
    /// `JoinRequestPacket` options, …), all of which carry this identical,
    /// pre-existing gap — and stands ready for a real tolerant-decode path
    /// (`read_tail`-style) if the version gate is ever relaxed.
    #[test]
    fn state_update_from_a_shorter_older_peer_is_rejected_not_defaulted() {
        #[derive(serde::Serialize)]
        struct OldStateUpdatePacket {
            tick: u64,
            players: Vec<PlayerState>,
            block_changes: Vec<BlockChange>,
            world_time: u32,
            last_acked_input: u64,
            entity_spawns: Vec<EntitySpawn>,
            entity_updates: Vec<EntityUpdate>,
            entity_despawns: Vec<u32>,
            reserve_richness: f32,
            reserve_target_sats: u64,
            reserve_current_sats: u64,
        }
        let old = OldStateUpdatePacket {
            tick: 42,
            players: vec![],
            block_changes: vec![],
            world_time: 9000,
            last_acked_input: 7,
            entity_spawns: vec![],
            entity_updates: vec![],
            entity_despawns: vec![],
            reserve_richness: 0.5,
            reserve_target_sats: 1000,
            reserve_current_sats: 500,
        };
        let bytes = bincode::serialize(&old).expect("encode v58 shape");
        let result: Result<StateUpdatePacket, _> = safe_deserialize(&bytes);
        assert!(
            result.is_err(),
            "a genuinely shorter v58 stream does NOT decode with zeros — it errors \
             (see doc comment: this is the same bincode limitation save.rs's \
             read_tail works around, and is unreachable in practice because the \
             protocol_version join-time gate rejects the mismatch first)"
        );
    }

    #[test]
    fn cart_entity_kind_wire_encoding_is_stable() {
        // FOOTGUN: bincode encodes an enum by its *ordinal index* (its position
        // in the `enum` body), NOT by the `#[repr(u8)]` discriminant value. The
        // retired-fantasy-mob gaps mean Cart's repr value (26) differs from its
        // wire byte. Cart is the LAST variant (the 20th counting from Cow), so
        // its bincode ordinal is 19. Appending keeps every earlier variant's
        // ordinal fixed — that is the wire-stable property we actually rely on.
        // Pin both ends so a re-order (which WOULD break the wire) is a
        // test-visible event.
        let cow = bincode::serialize(&EntityKind::Cow).unwrap();
        assert_eq!(cow[0], 0, "Cow is the first variant — bincode ordinal 0");
        let cart = bincode::serialize(&EntityKind::Cart).unwrap();
        assert_eq!(cart[0], 19, "Cart is the last variant — bincode ordinal 19");
        // And it round-trips back to Cart (identity, the real guarantee).
        let back: EntityKind = bincode::deserialize(&cart).unwrap();
        assert_eq!(back, EntityKind::Cart);
    }

    /// S11b G3b (H3) — a payload past `MAX_PACKET_SIZE` is refused, even when it is a well-formed value (the
    /// slice decode with the same limit decoded it); at the limit it decodes, and trailing bytes are refused.
    #[test]
    fn safe_deserialize_refuses_a_payload_past_the_packet_limit() {
        let at = vec![7u8; MAX_PACKET_SIZE as usize - 8];
        let bytes = bincode::serialize(&at).unwrap();
        assert_eq!(bytes.len() as u64, MAX_PACKET_SIZE);
        assert_eq!(safe_deserialize::<Vec<u8>>(&bytes).unwrap(), at, "at the limit");
        let past = vec![7u8; MAX_PACKET_SIZE as usize];
        assert!(safe_deserialize::<Vec<u8>>(&bincode::serialize(&past).unwrap()).is_err(), "past the limit");
        let mut trailing = bincode::serialize(&vec![1u8, 2]).unwrap();
        trailing.push(0);
        assert!(safe_deserialize::<Vec<u8>>(&trailing).is_err(), "trailing bytes refused, as before");
    }

    #[test]
    fn safe_deserialize_rejects_truncated() {
        // Deliberately a 2-byte payload — nowhere near a full InputPacket.
        let result: Result<InputPacket, _> = safe_deserialize(&[0, 1]);
        assert!(result.is_err(), "expected decode error on truncated payload");
    }

    /// 2026-12 security review (A9): the old test sent 160 zero bytes and a `u64::MAX` and asserted only an
    /// error, which could come from any field or from trailing bytes. This one patches the real length prefix
    /// of `block_changes` in a valid `InputPacket` and asserts the decoder's size limit is what stops it (with
    /// enough bytes behind it that running out of input cannot), with the unpatched bytes as a control.
    #[test]
    fn safe_deserialize_rejects_an_oversized_vec_length() {
        let change = BlockChange::with_meta(1, 2, 3, 4, 0);
        let one = InputPacket { block_changes: vec![change.clone()], ..Default::default() };
        let two = InputPacket { block_changes: vec![change.clone(), change], ..Default::default() };
        let (a, b) = (bincode::serialize(&one).unwrap(), bincode::serialize(&two).unwrap());
        assert!(safe_deserialize::<InputPacket>(&a).is_ok(), "the control decodes");
        // The first byte that differs is the low byte of the Vec's u64 length (1 against 2).
        let at = a.iter().zip(&b).position(|(x, y)| x != y).expect("the lengths differ");
        assert_eq!((a[at], b[at]), (1, 2));
        assert_eq!(&a[at + 1..at + 8], &[0; 7], "a little-endian u64 length");
        let mut patched = a[..at].to_vec();
        patched.extend_from_slice(&u64::MAX.to_le_bytes());
        patched.extend(std::iter::repeat_n(0u8, MAX_PACKET_SIZE as usize + 64));
        let err = safe_deserialize::<InputPacket>(&patched).expect_err("an oversized length is refused");
        assert!(matches!(*err, bincode::ErrorKind::SizeLimit), "the size limit stops it, not a short read: {err:?}");
    }

    #[test]
    fn decompress_chunk_rejects_bomb() {
        // Claimed size = 1 GB. Our cap is 16 KiB. Must reject without allocating.
        let mut bomb = (1_000_000_000u32).to_le_bytes().to_vec();
        bomb.extend_from_slice(&[0u8; 4]);
        let err = decompress_chunk(&bomb).unwrap_err();
        assert!(err.contains("bomb"), "error should mention bomb: {err}");
    }

    #[test]
    fn chunk_roundtrip() {
        let original = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let compressed = compress_chunk(&original);
        let back = decompress_chunk(&compressed).unwrap();
        assert_eq!(back, original);
    }

    #[test]
    fn protocol_version_pinned() {
        // Pinning the version so a casual bump is a test-visible event — force
        // the bumper to update this test and think about compat.
        // v51 (2026-06-17): Spec 48 Electricity — BlockChange gains `meta: u8`
        //   and the chunk stream carries sparse per-block metadata.
        // v52 (2026-06-17): Operator Console (Spec B) — PacketType::OperatorSnapshot
        //   = 51 + OperatorSnapshotPacket; server → operator-player only.
        // v53 (2026-06-19): Texture packs — ResourcePackSuggest = 52 + packet.
        // v54 (2026-06-19): Creator Gallery — JoinAcceptPacket gains a final
        //   `exhibits: Vec<Exhibit>` so a joining client renders authored 2D art.
        // v55 (2026-06-20): Explosives (Spec 49) — new block/material ids +
        //   Composter block-entity + BlastingKeg PowerDevice kind.
        // v56 (2026-07-06): Pets-debt-water wave — EntityKind gained Crab (and
        //   earlier Fish/Fox/Cat/Donkey/Mule); no packet shape changed.
        // v57 (2026-07-11): death-drops phase 2 — EntityKind::Item + the
        //   item_kind/item_id/item_count stack payload on EntitySpawn
        //   (packet shape CHANGED).
        // v58 (2026-07-11): death-drops phase 2b — PacketType::InventoryGrant
        //   (53) + InventoryGrantPacket, server → client stack delivery on
        //   remote pickup. Additive (no existing shape changed); bumped so an
        //   old client never sees an unknown packet tag.
        // v59 (2026-09-03): weather sync (P9) — StateUpdatePacket gains a
        //   trailing rain_ticks_left/storm_ticks_left pair so a joined
        //   client's rain window matches the server's. Additive
        //   (#[serde(default)], no existing shape changed).
        // v60 (2026-09-05): World chat Phase 2 — PacketType::ChatSay (54) +
        //   PacketType::ChatDeliver (55), plus their payload structs.
        //   Additive; no existing packet shape changed.
        // v61 (2026-09-06): death-drops phase 3 — WireItem full_item appended
        //   to EntitySpawn and InventoryGrantPacket, so tool/armour drops
        //   reach remote players with durability intact (packet shape
        //   CHANGED). Plans stay floor-bound.
        // v62 (2026-09-07): wind/copper/electricity — PacketType::
        //   DeviceInteract (56) + DeviceInteractPacket { pos }, client →
        //   server, so a joiner's lever/button/crank/mirror reaches the host
        //   that owns the power sim. Additive; no existing shape changed.
        // v63 (2026-09-27): join channel binding (audit fix B) —
        //   ChallengePacket LOSES its `origin` field (packet shape CHANGED).
        //   The joiner signs an origin it builds from its own transport's TLS
        //   exporter; the server recomputes it from its transport.
        // v64 (2026-09-28): QUIC game packets ride one reliable framed stream
        //   (u32 LE length + payload) instead of datagrams; 8 MiB outbound
        //   queue cap per QUIC client. No packet shape changed.
        // v65 (2026-10-06): JoinAccept gains world_rules + worldgen_version,
        //   JoinRequest gains worldgen_version (gap-audit T2-9).
        // v66 (2026-10-06): JoinRequest gains ws_host; a WS join signs
        //   `axenstax-join:ws-host:<host>` (T-JOIN-RELAY WebSocket residual).
        // v67 (2026-10-06, MP-A3): `PacketType::Respawn = 57` (C→S),
        //   `PlayerEventType::{Died, Respawned}` and `EntityKind::Projectile =
        //   39`, all appended — a dead joiner stays dead on the server until it
        //   asks, and server-side arrows reach joiners.
        // v68 (2026-10-07, MP-D2a): `EntityUpdate` gains velocity + flags and
        //   goes changed-only behind a per-client interest radius;
        //   `InputPacket` gains `armour_points` + `health_delta` (a joiner's
        //   health is the server's).
        // v69 (2026-10-07, B2a): chunk push — ChunkData side data +
        //   continuations, JoinRequest.render_distance, InputPacket.chunk_ack
        //   + chunk_drops + render_distance.
        // v70 (2026-10-07, MP-D2b): `EntityAttack = 58`, `EntityInteract =
        //   59` (`InteractKind::LeadToPost` included), `InteractOutcome = 60`,
        //   `KillEvent = 61`, `PlayerEventType::{DiedOf, ArmourWorn, Bred}`,
        //   `entity_flags::TETHERED` — joiners act on the server's mobs.
        // v71 (2026-10-07, B2b): touched columns — PacketType::ColumnLocal
        //   (tag 4, with the column's hash), JoinAccept.chunk_note_radius,
        //   InputPacket.column_mismatch.
        // v72 (2026-10-07, C1): `InputPacket.mined` — the server yields a
        //   joiner's breaks.
        // v73 (2026-10-07, C2a): `ItemAction = 62` (Eat, Sleep),
        //   `ItemActionOutcome = 63`, `StateUpdatePacket.own_hunger` — a
        //   joiner's hunger, eating and sleep are the server's.
        // v74 (2026-10-07, C2b):
        //   `ItemAction::Craft` (= 2) and `ItemAction::Drop` (= 3), both
        //   unanswered — a joiner's crafting and Q-drops are mirrored on the
        //   server.
        // v75 (2026-10-08, C3a-2a):
        //   `WindowOp = 64` (Click, OpenPlayer, OpenTable, SetAutoRefill) —
        //   the server mirrors a joiner's inventory window; `ItemAction::Craft`
        //   is unused.
        // v76 (2026-10-08, C3a-fix-1):
        //   trailing `window_event` on the four S→C carriers, `events_applied`
        //   on the five C→S packets judged against the window,
        //   `InputPacket.edit_hands`, `EntityAttackPacket.hotbar_slot`,
        //   `ItemAction::GrantUnfit` (= 4) — ordered server window events.
        // v77 (2026-10-08, C3b-1):
        //   `WireWindowOp::OpenContainer` (= 4) and `Container` (= 5),
        //   `WindowOpPacket.touched` and `.claims` (after `events_applied`),
        //   `ContainerOpened = 65`, `WindowSlotSet = 66` (trailing
        //   `window_event`) — shared chests, dispensers and furnaces.
        // v78 (2026-10-08, C3b-fix-a):
        //   `ContainerOpenedPacket.window_event`, `WindowSlotSetPacket.take`
        //   and `.give` (after `window_event`), `WindowOpPacket.client_ok`
        //   (after `claims`) — numbered container views, item-delta
        //   corrections.
        // v79 (2026-10-08, C3b-2):
        //   `ItemAction::UseBlock` (= 5), `ItemActionOutcomePacket.wear_held`
        //   (after `window_event`), `StateUpdatePacket.block_views` (after
        //   `own_hunger`) — composters, drying racks, campfires, item frames
        //   and hives for joiners.
        // v80 (2026-10-08, C3c-1):
        //   `InputPacket.use_tags` (after `edit_hands`) — a joiner's
        //   block-edit uses, mirrored on the server's copy of its inventory.
        // v81 (2026-10-08, C3c-2):
        //   `ItemAction::Shoot` (= 6), `PlaceCart` (= 7), `Cast` (= 8),
        //   `Reel` (= 9), `ItemActionOutcomePacket.bite_after` (after
        //   `wear_held`) — a joiner's bow, slingshot, carts and fishing run on
        //   the server.
        // v82 (2026-10-08, C3c-1-fix):
        //   `UseTag.unfit` (after `tool`), `StateUpdatePacket.refused_uses`
        //   (after `block_views`) — a use's overflow is the client's, and a
        //   refused use is undone on the joiner.
        // v83 (2026-10-08, C3c-3a):
        //   `WireItem::Plan` (= 3), `ItemAction::PlanMinted` (= 10),
        //   `UseKind::HangPrint` (= 11) — a joiner's Plans are tracked by
        //   marker on the server's copy of its inventory.
        // v84 (2026-10-09, C3c-3b):
        //   `ItemAction::Attach` (= 11), `ItemAction::Detach` (= 12),
        //   `StateUpdatePacket.attachment_changes` (after `refused_uses`) —
        //   face attachments live in the server's world and stream to joiners.
        // v85 (2026-10-09, MP-D2c-1):
        //   `InteractKind::Mount` (= 8), `entity_flags::RIDDEN` (64),
        //   `player_flags::SEATED` (8), `StateUpdatePacket.own_riding` (after
        //   `attachment_changes`) — riding runs on the server; joiners ride.
        // v86 (2026-10-09, death): numbered InventorySync (tag 67),
        //   OpenGrave (= 13) and GraveAt (= 7).
        // v87 (2026-10-09, Sidecar): CreativeGive (= 14).
        // v88 (2026-10-09, OC): `InventorySyncPacket.owed` (after `slots`).
        // v89 (C3d partial delivery accepted locally): Action (68), ActionReceipt (69),
        //   Recovery (70), AppliedActionAck (71); JoinAccept
        //   mode/namespace/life.
        // v92 (D2c-3 foundation): QuestResult (76), QuestView (77).
        // v93 (Fray): "Host Game" and its joins on Fray's transport.
        // v94 (building variants): new block ids 320..=372, no packet change.
        // v95 (terrain T1): 256-block world, JoinAccept.generator, JoinRequest.generator_fingerprints.
        // v96 (D2c-3 ordered park): handover FreezeFence (13) and Parked (14) frames.
        // v97 (living world S3): block ids 373..=375 and two ItemNote codes, no packet change.
        // v98 (living world Tier 2 S3): block id 376 (Worn Path), no packet change.
        // v99 (living world Tier 2 S8): block id 377 (Blighted Crop), no packet change.
        // v100 (living world Tier 2 S10): RegionPeople (79), a new packet.
        // v100 (living world Tier 2 S6): block id 378 (Commons Shelf), `ChestTier::Shelf`, no packet change.
        // v100 (living world Tier 2 S7): block id 379 (Site Board); ItemAction::SiteBoard (= 15); BlockView::SiteBoard (= 5).
        // v101 (off-hand review 4, appended before any build): `EntityUpdate.flags2` (`entity_flags2::BREED_BLOCKED`, `OWN_PET`).
        // v101 (off-hand plan slice 2): the hand on every use packet, WindowClick::Offhand (= 11) and SwapHands (= 12), WireWindowSlot::Offhand (= 5), the tool type and the off-hand on the avatar wire.
        // v102 (0.2.42): furnace click source is any inventory slot or TAKE_BACK; block 385, 381..=384 reserved; held item kind ARMOUR = 5.
        // Tier 3 dev v102 (Tier 3 S1, the Places slice): `WorldRules.pace`, appended last.
        // Tier 3 dev v103 (Tier 3 S2, the Welcome): `ItemAction::Hearth` (= 16), `HearthOp::Welcome`, `ItemNote::NoSuchGuest` (33).
        // Tier 3 dev v104 (Tier 3 S3, the free claim): `InputPacket.edit_free`, appended.
        // v106 — main 0.2.42 merged into Tier 3: both sides' additions, above both numbers.
        // main v103 (0.2.43): ToolType::Spyglass (tool byte 13), InputPacket.spyglass_raised, player_flags::SIGHTING (0x20).
        // v107 — main 0.2.43 merged into Tier 3: main's v103 above Tier 3's 106.
        // v108 — Tier 3 S11: a version-2 `PlanData` carries its mark key; the plaque tag gains 2 and 3.
        // v109 — Tier 3 S12a: blocks 386 and 387 (the Gate Arch and the Signal Lamp), packets 83 (GateState) and 84 (GateEntered).
        // v110 — Tier 3 S8a: block 388 (the Gas Works) and power device tag 18, no packet change.
        // v111 — Tier 3 S6b-1: packet 81 (PlanBody), ItemAction::PlanCopy (= 17), ItemNote::LookAgain (34).
        // v112 — Tier 3 S8g-2 (built as 111, renumbered at its merge above S6b-1): `InputPacket.grapple_fire`/`grapple_release`, `StateUpdatePacket.own_body`/`player_ropes`.
        // v113 — Tier 3 S9 (built as 111 on tier3-s9, renumbered at its merge above v112): blocks 389 to 392, packet 85 (WorkView), ItemAction::Work (= 18), ItemNote 35 to 41.
        // v114 — Tier 3 S6b-2: packet 86 (PlanUpload), ItemAction::PlanBuild (= 19), ItemNote 42 to 45, packet 81 MarkedHead (= 3).
        // v115 — Tier 3 S8b P1: EntityKind::Blimp (= 40), ItemAction::PlaceBlimp (= 20), MaterialId::BlimpEnvelope (169).
        // v116 — Tier 3 S17: ChatDeliverPacket.room_shared (the room notice).
        // v117 — guardian copy GC-2: InputPacket.chat_copied, ChatDeliverPacket.from_copied, PlayerEventType::ChatCopied.
        // v118 — Tier 3 S12d: GateStatePacket.salt, ArchView.dest_tag, JoinRequestPacket.arriving_from.
        // v119 — Plans carry block state (a version-3 PlanData appends cell_meta after its mark) and
        // Tier 3 books (item_kind::BOOK = 6, MaterialId::Book 170, PushedEntity::Sign.player).
        // v120 — Hearth and building changes.
        // v121 — the Aqueduct and the Hearth irrigation cue.
        assert_eq!(PROTOCOL_VERSION, 122);
    }

    fn sample_accept() -> JoinAcceptPacket {
        JoinAcceptPacket {
            player_index: 2,
            seed: 777,
            spawn_x: 1.5,
            spawn_y: 70.0,
            spawn_z: -3.5,
            world_time: 1234,
            is_creative: false,
            play_mode: crate::play_mode::PlayMode::Survival,
            difficulty: "hard".into(),
            server_identity: None,
            exhibits: Vec::new(),
            world_rules: WorldRules {
                world_type: "flat".into(),
                ground: "sand".into(),
                water_depth: 5,
                is_workshop: false,
                time_lock: "day".into(),
                mobs_enabled: false,
                explosives_enabled: false,
                fire_spread_enabled: false,
                keep_inventory: true,
                pace: 2,
            },
            worldgen_version: 9,
            chunk_note_radius: 0,
            inventory_mode: crate::action_identity::InventoryMode::Mirror,
            action_session: [7; 16],
            action_life: 0,
            has_personal_state: false,
            generator: crate::biome::Generator::V2.version(),
        }
    }

    #[test]
    fn join_accept_carries_world_rules_and_worldgen_version() {
        let acc = sample_accept();
        let bytes = serialize_packet(PacketType::JoinAccept, &acc);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::JoinAccept);
        let back: JoinAcceptPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.world_rules, acc.world_rules, "every rule flag survives the wire");
        assert_eq!(back.worldgen_version, 9);
        assert_eq!(back.seed, 777);
    }

    #[test]
    fn join_request_carries_worldgen_version() {
        let mut req = crate::remote_client::build_join_request_guest("Stax", 0);
        assert_eq!(
            req.worldgen_version,
            crate::world::worldgen_fingerprint(),
            "a joiner announces its own generator version"
        );
        req.worldgen_version = 41;
        let bytes = serialize_packet(PacketType::JoinRequest, &req);
        let (_ptype, payload) = deserialize_header(&bytes).unwrap();
        let back: JoinRequestPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.worldgen_version, 41);
    }

    #[test]
    fn an_older_join_request_still_yields_its_protocol_version() {
        // A v64 client's JoinRequest is one field shorter, so it no longer
        // decodes; the server must still read its version to explain why.
        #[derive(serde::Serialize)]
        struct V64JoinRequest {
            protocol_version: u32,
            player_name: String,
            auth_event: Option<crate::signet::SignetAuthEventWire>,
            handle_credential: Option<crate::signet::SignetCredentialWire>,
            skin_key: u64,
            client_nonce_hex: String,
        }
        let old = V64JoinRequest {
            protocol_version: 64,
            player_name: "Old".into(),
            auth_event: None,
            handle_credential: None,
            skin_key: 0,
            client_nonce_hex: String::new(),
        };
        let bytes = serialize_packet(PacketType::JoinRequest, &old);
        let (_ptype, payload) = deserialize_header(&bytes).unwrap();
        assert!(
            safe_deserialize::<JoinRequestPacket>(payload).is_err(),
            "the shorter shape does not decode (bincode is positional)"
        );
        assert_eq!(peek_protocol_version(payload), Some(64));
        assert_eq!(peek_protocol_version(&[1, 2]), None);
        assert_eq!(
            protocol_mismatch_reason(64),
            format!("Protocol mismatch: client v64, server v{PROTOCOL_VERSION}")
        );
    }

    #[test]
    fn world_rules_default_is_a_fresh_worlds_rules() {
        let r = WorldRules::default();
        assert_eq!(r.world_type, "normal");
        assert_eq!(r.time_lock, "cycle");
        assert!(r.mobs_enabled && r.explosives_enabled && r.fire_spread_enabled);
        assert!(!r.keep_inventory && !r.is_workshop);
    }

    #[test]
    fn world_rules_round_trip_through_a_world_meta() {
        let rules = sample_accept().world_rules;
        let mut meta = crate::save::WorldMeta::new("joined");
        rules.apply_to_meta(&mut meta);
        assert_eq!(WorldRules::from_meta(&meta), rules);
    }

    /// MP-D2b (v70) — the four appended packets keep their tags and shapes.
    #[test]
    fn joiner_action_packets_round_trip() {
        let attack = EntityAttackPacket {
            seq: 7,
            entity: 42,
            held_kind: item_kind::TOOL,
            held_id: 3,
            held_full: WireItem::Tool { tool_type: 1, material: 2, durability: 99 },
            sprint: true,
            sneak: false,
            hotbar_slot: 6,
            events_applied: 0x0102_0304,
        };
        let bytes = serialize_packet(PacketType::EntityAttack, &attack);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::EntityAttack);
        assert_eq!(safe_deserialize::<EntityAttackPacket>(payload).unwrap(), attack);
        // v76 (C3a-fix-1) — appended in order: hotbar_slot u8, then
        // events_applied u32, closing the packet.
        assert_eq!(&payload[payload.len() - 5..], &[6, 4, 3, 2, 1]);

        let interact = EntityInteractPacket {
            seq: 8,
            entity: 43,
            kind: InteractKind::SitToggle,
            held_kind: item_kind::EMPTY,
            held_id: 0,
            held_full: WireItem::None,
            hotbar_slot: 4,
            sneak: true,
            events_applied: 9, hand: crate::hands::Hand::Main,
        };
        let bytes = serialize_packet(PacketType::EntityInteract, &interact);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::EntityInteract);
        assert_eq!(safe_deserialize::<EntityInteractPacket>(payload).unwrap(), interact);
        // Review D2b B3 — the fence-post transfer carries its post.
        let to_post = EntityInteractPacket {
            kind: InteractKind::LeadToPost { post: [-3, 64, 1_000_000] },
            entity: 0,
            ..interact.clone()
        };
        let bytes = serialize_packet(PacketType::EntityInteract, &to_post);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<EntityInteractPacket>(payload).unwrap(), to_post);
        // v85 (MP-D2c-1) — `Mount` is appended: variant 8, after the
        // fence-post transfer (bincode's u32 tag, right after seq and entity).
        let mount = EntityInteractPacket { kind: InteractKind::Mount, ..interact.clone() };
        let bytes = serialize_packet(PacketType::EntityInteract, &mount);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(&payload[8..12], &8u32.to_le_bytes());
        assert_eq!(safe_deserialize::<EntityInteractPacket>(payload).unwrap(), mount);

        let outcome = InteractOutcomePacket {
            seq: 8,
            entity: 43,
            kind: Some(InteractKind::Milk),
            accepted: true,
            consume_held: 1,
            note: 2,
            window_event: 0x0A0B_0C0D,
        };
        let bytes = serialize_packet(PacketType::InteractOutcome, &outcome);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::InteractOutcome);
        assert_eq!(safe_deserialize::<InteractOutcomePacket>(payload).unwrap(), outcome);
        assert_eq!(&payload[payload.len() - 4..], &0x0A0B_0C0Du32.to_le_bytes(), "v76 window_event closes it");
        assert_eq!(safe_deserialize::<EntityInteractPacket>(
            deserialize_header(&serialize_packet(PacketType::EntityInteract, &interact)).unwrap().1
        ).unwrap().events_applied, 9);

        let kill = KillEventPacket {
            victim: EntityKind::Nostrich,
            reason: kill_reason::LAST_HIT,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            victim_flags: entity_flags::TAMED,
        };
        let bytes = serialize_packet(PacketType::KillEvent, &kill);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::KillEvent);
        assert_eq!(safe_deserialize::<KillEventPacket>(payload).unwrap(), kill);
        for (tag, t) in [
            (58u8, PacketType::EntityAttack),
            (59, PacketType::EntityInteract),
            (60, PacketType::InteractOutcome),
            (61, PacketType::KillEvent),
        ] {
            assert_eq!(t as u8, tag, "wire-stable tag");
        }
    }

    #[test]
    fn sidecar_creative_give_wire_is_appended_and_bounded() {
        for item in [
            WireStack { item_kind: item_kind::BLOCK, item_id: 3, count: 12, full_item: WireItem::None },
            WireStack { item_kind: item_kind::PLAN, item_id: 0, count: 1,
                full_item: WireItem::Plan { marker: [0x5A;32], developed: true } },
        ] {
            let request = ItemActionPacket { seq: 7, action: ItemAction::CreativeGive { item }, events_applied: 9, hand: crate::hands::Hand::Main };
            let wire = serialize_packet(PacketType::ItemAction, &request);
            assert!(wire.len() <= MAX_WIRE_PACKET_LEN);
            let (kind, payload) = deserialize_header(&wire).unwrap();
            assert_eq!(kind, PacketType::ItemAction);
            assert_eq!(&payload[4..8], &14u32.to_le_bytes());
            assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), request);
            assert!(safe_deserialize::<ItemActionPacket>(&payload[..payload.len()-1]).is_err());
            let mut oversized = payload.to_vec();
            oversized.resize(MAX_PACKET_SIZE as usize + 1, 0);
            assert!(safe_deserialize::<ItemActionPacket>(&oversized).is_err());
        }
    }

    /// C2a (v73) — the item-action request and its outcome keep their tags
    /// and shapes, and the `ItemAction` variants their wire order (append
    /// only: Eat = 0, Sleep = 1, C2b's Craft = 2 and Drop = 3, v76's
    /// GrantUnfit = 4).
    #[test]
    fn item_action_packets_round_trip() {
        let eat = ItemActionPacket {
            seq: 11,
            action: ItemAction::Eat {
                hotbar_slot: 3,
                held_kind: item_kind::MATERIAL,
                held_id: 17,
                held_full: WireItem::None,
            },
            events_applied: 0x0102_0304, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &eat);
        assert_eq!(bytes[0], 62, "wire-stable tag");
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::ItemAction);
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), eat);
        // The enum's variant index leads the action: Eat = 0.
        assert_eq!(&payload[4..8], &0u32.to_le_bytes());
        // v76 — events_applied, then (v101) the hand, close the packet (Main = 0).
        assert_eq!(&payload[payload.len() - 8..payload.len() - 4], &0x0102_0304u32.to_le_bytes());
        assert_eq!(&payload[payload.len() - 4..], &0u32.to_le_bytes());

        let sleep =
            ItemActionPacket { seq: 12, action: ItemAction::Sleep { bed: [-5, 70, 1_000_000] }, events_applied: 0, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &sleep);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), sleep);
        assert_eq!(&payload[4..8], &1u32.to_le_bytes(), "Sleep = 1");

        // C2b (v74) — Craft = 2 and Drop = 3, appended after Sleep.
        let mut grid = [(item_kind::EMPTY, 0u16); 9];
        grid[0] = (item_kind::MATERIAL, 3);
        grid[4] = (item_kind::BLOCK, 5);
        for table in [None, Some([7, 64, -9])] {
            let craft = ItemActionPacket { seq: 13, action: ItemAction::Craft { grid, table }, events_applied: 0, hand: crate::hands::Hand::Main };
            let bytes = serialize_packet(PacketType::ItemAction, &craft);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), craft);
            assert_eq!(&payload[4..8], &2u32.to_le_bytes(), "Craft = 2");
            assert_eq!(peek_item_action_variant(payload), Some(2));
        }
        let drop = ItemActionPacket {
            seq: 14,
            action: ItemAction::Drop {
                hotbar_slot: 8,
                held_kind: item_kind::TOOL,
                held_id: 2,
                held_full: WireItem::Tool { tool_type: 1, material: 2, durability: 77 },
            },
            events_applied: 0, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &drop);
        assert_eq!(bytes[0], 62, "still the ItemAction tag: no new PacketType");
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), drop);
        assert_eq!(&payload[4..8], &3u32.to_le_bytes(), "Drop = 3");
        assert_eq!(peek_item_action_variant(payload), Some(item_action_variant::DROP));
        assert_eq!(peek_item_action_variant(&payload[..7]), None, "too short to say");
        // v76 (C3a-fix-1) — GrantUnfit = 4, appended after Drop: the grant's
        // window event (u32), then the count (u8).
        let unfit = ItemActionPacket { seq: 15, action: ItemAction::GrantUnfit { event: 0x0506_0708, count: 9 }, events_applied: 3, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &unfit);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), unfit);
        assert_eq!(&payload[4..8], &4u32.to_le_bytes(), "GrantUnfit = 4");
        assert_eq!(&payload[8..12], &0x0506_0708u32.to_le_bytes());
        assert_eq!(payload[12], 9);
        assert_ne!(peek_item_action_variant(payload), Some(item_action_variant::DROP), "not paced as a drop");
        // v79 (C3b-2) — UseBlock = 5, appended after GrantUnfit: the cell,
        // then the held claim in `Eat`'s shape.
        let use_block = ItemActionPacket {
            seq: 16,
            action: ItemAction::UseBlock {
                cell: [-3, 64, 1_000_001],
                hotbar_slot: 7,
                held_kind: item_kind::TOOL,
                held_id: 1,
                held_full: WireItem::Tool { tool_type: 9, material: 2, durability: 40 },
            },
            events_applied: 6, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &use_block);
        assert_eq!(bytes[0], 62, "still the ItemAction tag: no new PacketType");
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), use_block);
        assert_eq!(&payload[4..8], &5u32.to_le_bytes(), "UseBlock = 5");
        assert_eq!(&payload[8..12], &(-3i32).to_le_bytes(), "the cell leads it");
        assert_ne!(peek_item_action_variant(payload), Some(item_action_variant::DROP), "not paced as a drop");
        // v81 (C3c-2) — Shoot = 6, PlaceCart = 7, Cast = 8, Reel = 9,
        // appended after UseBlock; ShotWeapon Bow = 0, Slingshot = 1.
        let claim = || (item_kind::TOOL, 3u16, WireItem::Tool { tool_type: 12, material: 0, durability: 300 });
        let (held_kind, held_id, held_full) = claim();
        let shoot = ItemActionPacket {
            seq: 17,
            action: ItemAction::Shoot {
                weapon: ShotWeapon::Slingshot,
                hotbar_slot: 4,
                held_kind,
                held_id,
                held_full,
                yaw: 1.25,
                pitch: -0.5,
                charge: 20,
            },
            events_applied: 7, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &shoot);
        assert_eq!(bytes[0], 62, "still the ItemAction tag: no new PacketType");
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), shoot);
        assert_eq!(&payload[4..8], &6u32.to_le_bytes(), "Shoot = 6");
        assert_eq!(&payload[8..12], &1u32.to_le_bytes(), "the weapon leads it: Slingshot = 1");
        assert_eq!(payload[12], 4, "then the hotbar slot");
        assert_ne!(peek_item_action_variant(payload), Some(item_action_variant::DROP), "not paced as a drop");
        let (held_kind, held_id, held_full) = claim();
        let bow = ItemAction::Shoot { weapon: ShotWeapon::Bow, hotbar_slot: 0, held_kind, held_id, held_full, yaw: 0.0, pitch: 0.0, charge: 0 };
        let bytes = serialize_packet(PacketType::ItemAction, &ItemActionPacket { seq: 18, action: bow, events_applied: 0, hand: crate::hands::Hand::Main });
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(&payload[8..12], &0u32.to_le_bytes(), "Bow = 0");
        let (held_kind, held_id, held_full) = claim();
        let cart = ItemActionPacket {
            seq: 19,
            action: ItemAction::PlaceCart { cell: [9, -64, 3], hotbar_slot: 2, held_kind, held_id, held_full },
            events_applied: 0, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &cart);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), cart);
        assert_eq!(&payload[4..8], &7u32.to_le_bytes(), "PlaceCart = 7");
        assert_eq!(&payload[8..12], &9i32.to_le_bytes(), "the cell leads it");
        for (n, action) in [
            (8u32, ItemAction::Cast { hotbar_slot: 5, held_kind: item_kind::TOOL, held_id: 1, held_full: WireItem::None }),
            (9, ItemAction::Reel { hotbar_slot: 5, held_kind: item_kind::TOOL, held_id: 1, held_full: WireItem::None }),
        ] {
            let pkt = ItemActionPacket { seq: 20, action, events_applied: 0, hand: crate::hands::Hand::Main };
            let bytes = serialize_packet(PacketType::ItemAction, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), pkt);
            assert_eq!(&payload[4..8], &n.to_le_bytes(), "Cast = 8, Reel = 9");
            assert_eq!(payload[8], 5, "the hotbar slot leads it");
        }
        // v83 (C3c-3a) — PlanMinted = 10, appended after Reel:
        // the source byte, the cell, the face, the hotbar slot, what it
        // spent (a WireSlot), then the Plan as `WireItem::Plan` (= 3: its
        // marker, then `developed`); never answered, never paced as a drop.
        let paper = WireStack { item_kind: item_kind::BLOCK, item_id: 56, count: 1, full_item: WireItem::None };
        let minted = ItemActionPacket {
            seq: 21,
            action: ItemAction::PlanMinted {
                source: 1,
                x: -7,
                y: 64,
                z: 1_000_002,
                face: 2,
                hotbar_slot: 4,
                spent: Some(paper),
                plan: WireItem::Plan { marker: [0xAB; 32], developed: false },
            },
            events_applied: 0x0A0B_0C0D, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &minted);
        assert_eq!(bytes[0], 62, "still the ItemAction tag: no new PacketType");
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), minted);
        assert_eq!(&payload[4..8], &10u32.to_le_bytes(), "PlanMinted = 10");
        assert_eq!(payload[8], 1, "the source leads it: CaptureArt = 1");
        assert_eq!(&payload[9..13], &(-7i32).to_le_bytes(), "then the cell");
        assert_eq!(&payload[17..21], &1_000_002i32.to_le_bytes());
        assert_eq!((payload[21], payload[22]), (2, 4), "the face, the hotbar slot");
        assert_eq!(payload[23], 1, "spent: Some");
        assert_eq!((payload[24], &payload[25..27], payload[27]), (item_kind::BLOCK, &56u16.to_le_bytes()[..], 1));
        assert_eq!(&payload[28..32], &0u32.to_le_bytes(), "the paper's full_item: None");
        assert_eq!(&payload[32..36], &3u32.to_le_bytes(), "the plan: WireItem::Plan = 3");
        assert_eq!(&payload[36..68], &[0xAB; 32], "its marker");
        assert_eq!(payload[68], 0, "not developed");
        assert_eq!(&payload[69..73], &0x0A0B_0C0Du32.to_le_bytes(), "events_applied");
        assert_eq!(&payload[73..], &0u32.to_le_bytes(), "and the hand (v101) closes it");
        assert_ne!(peek_item_action_variant(payload), Some(item_action_variant::DROP), "not paced as a drop");
        // v84 (C3c-3b) — Attach = 11 (the cell, the face, then the held
        // claim as `UseBlock`'s), Detach = 12 (the cell, the face).
        let attach = ItemActionPacket {
            seq: 22,
            action: ItemAction::Attach {
                x: 3,
                y: -64,
                z: 1_000_003,
                face: 5,
                hotbar_slot: 6,
                held_kind: item_kind::BLOCK,
                held_id: 0x0203,
                held_full: WireItem::None,
            },
            events_applied: 7, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &attach);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), attach);
        assert_eq!(&payload[4..8], &11u32.to_le_bytes(), "Attach = 11");
        assert_eq!(&payload[8..12], &3i32.to_le_bytes(), "the cell leads it");
        assert_eq!(&payload[12..16], &(-64i32).to_le_bytes());
        assert_eq!(&payload[16..20], &1_000_003i32.to_le_bytes());
        assert_eq!((payload[20], payload[21], payload[22]), (5, 6, item_kind::BLOCK), "the face, the hotbar slot, the held kind");
        assert_eq!(&payload[23..25], &0x0203u16.to_le_bytes(), "the held id");
        assert_eq!(&payload[25..29], &0u32.to_le_bytes(), "held_full: None");
        assert_eq!(&payload[29..33], &7u32.to_le_bytes(), "events_applied");
        assert_eq!(&payload[33..], &0u32.to_le_bytes(), "and the hand (v101) closes it");
        let detach = ItemActionPacket { seq: 23, action: ItemAction::Detach { x: -1, y: 2, z: -3, face: 0 }, events_applied: 8, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction, &detach);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), detach);
        assert_eq!(&payload[4..8], &12u32.to_le_bytes(), "Detach = 12");
        assert_eq!(&payload[8..12], &(-1i32).to_le_bytes(), "the cell");
        assert_eq!(&payload[16..20], &(-3i32).to_le_bytes());
        assert_eq!(payload[20], 0, "the face");
        assert_eq!(&payload[21..25], &8u32.to_le_bytes(), "events_applied");
        assert_eq!(&payload[25..], &0u32.to_le_bytes(), "and the hand (v101) closes it");
        // v100 (living world Tier 2 S7) — SiteBoard = 15: the cell, then the op
        // (Add = 0, Toggle = 1, Remove = 2, each a u32 index and a u8 argument).
        for (op, op_index, arg) in [
            (crate::site_board::Op::Add(7), 0u32, 7u8),
            (crate::site_board::Op::Toggle(2, 9), 1, 2),
            (crate::site_board::Op::Remove(0, 4), 2, 0),
        ] {
            let board = ItemActionPacket { seq: 24, action: ItemAction::SiteBoard { pos: [-5, 70, 1_000_001], op }, events_applied: 9, hand: crate::hands::Hand::Main };
            let bytes = serialize_packet(PacketType::ItemAction, &board);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), board);
            assert_eq!(&payload[4..8], &15u32.to_le_bytes(), "SiteBoard = 15");
            assert_eq!(&payload[8..12], &(-5i32).to_le_bytes(), "the cell");
            assert_eq!(&payload[12..16], &70i32.to_le_bytes());
            assert_eq!(&payload[16..20], &1_000_001i32.to_le_bytes());
            assert_eq!(&payload[20..24], &op_index.to_le_bytes(), "the op's index");
            assert_eq!(payload[24], arg, "its argument");
            let extra = usize::from(op_index != 0); // Toggle and Remove carry the job they name too.
            if extra == 1 {
                assert_eq!(payload[25], if op_index == 1 { 9 } else { 4 }, "the job the asker saw there");
            }
            assert_eq!(&payload[25 + extra..29 + extra], &9u32.to_le_bytes(), "events_applied");
            assert_eq!(&payload[29 + extra..], &0u32.to_le_bytes(), "and the hand (v101) closes it");
        }
        // v103 (Tier 3 S2) — Hearth = 16: the cell, then the op (`HearthOp::Welcome` = 3, appended
        // after Open = 0, Refresh = 1, Close = 2), then the token (`GuestToken::Seat` = 0,
        // `Joiner` = 1).
        for (token, variant, tail) in [
            (crate::hearth_wire::GuestToken::Seat { seat: 3 }, 0u32, vec![3u8]),
            (crate::hearth_wire::GuestToken::Joiner { slot: 2, generation: 7 }, 1, {
                let mut t = vec![2u8];
                t.extend_from_slice(&7u32.to_le_bytes());
                t
            }),
        ] {
            let hearth = ItemActionPacket {
                seq: 25,
                action: ItemAction::Hearth { cell: [-5, 70, 12], op: crate::hearth_wire::HearthOp::Welcome { token } },
                events_applied: 9,
                hand: crate::hands::Hand::Main,
            };
            let bytes = serialize_packet(PacketType::ItemAction, &hearth);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), hearth);
            assert_eq!(&payload[4..8], &16u32.to_le_bytes(), "Hearth = 16");
            assert_eq!(&payload[8..12], &(-5i32).to_le_bytes(), "the cell");
            assert_eq!(&payload[16..20], &12i32.to_le_bytes());
            assert_eq!(&payload[20..24], &3u32.to_le_bytes(), "HearthOp::Welcome = 3");
            assert_eq!(&payload[24..28], &variant.to_le_bytes(), "the token's variant");
            assert_eq!(&payload[28..28 + tail.len()], &tail[..], "the token");
            let end = 28 + tail.len();
            assert_eq!(&payload[end..end + 4], &9u32.to_le_bytes(), "events_applied");
            assert_eq!(&payload[end + 4..], &0u32.to_le_bytes(), "and the hand closes it");
        }
        // v111 (Tier 3 S6b-1) — PlanCopy = 17: the read it spends, the cell, the marker the head
        // named, the quoted price, the selected slot.
        let copy = ItemActionPacket {
            seq: 26,
            action: ItemAction::PlanCopy { read_seq: 0x0A0B_0C0D, cell: [-5, 70, 12], marker: [0x5a; 32], free: true, hotbar_slot: 4 },
            events_applied: 9,
            hand: crate::hands::Hand::Main,
        };
        let bytes = serialize_packet(PacketType::ItemAction, &copy);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), copy);
        assert_eq!(&payload[4..8], &17u32.to_le_bytes(), "PlanCopy = 17");
        assert_eq!(&payload[8..12], &0x0A0B_0C0Du32.to_le_bytes(), "the read it spends");
        assert_eq!(&payload[12..16], &(-5i32).to_le_bytes(), "the cell");
        assert_eq!(&payload[20..24], &12i32.to_le_bytes());
        assert_eq!(&payload[24..56], &[0x5a; 32], "the marker");
        assert_eq!(payload[56], 1, "free");
        assert_eq!(payload[57], 4, "the selected slot");
        assert_eq!(&payload[58..62], &9u32.to_le_bytes(), "events_applied");
        assert_eq!(&payload[62..], &0u32.to_le_bytes(), "and the hand closes it");
        // v113 (Tier 3 S9-9) — Work = 18, after PlanCopy = 17 (it was 17 on tier3-s9, built as v111).
        let work = ItemActionPacket {
            seq: 27,
            action: ItemAction::Work { stone: [1, 2, 3], opening: 7, op: crate::works_wire::WorkItemOp::RaiseHold },
            events_applied: 0,
            hand: crate::hands::Hand::Main,
        };
        let bytes = serialize_packet(PacketType::ItemAction, &work);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), work);
        assert_eq!(&payload[4..8], &18u32.to_le_bytes(), "Work = 18");
        assert_eq!(&payload[8..12], &1i32.to_le_bytes(), "the stone");
        assert_eq!(&payload[20..24], &7u32.to_le_bytes(), "the opening");
        assert_eq!(&payload[24..28], &2u32.to_le_bytes(), "WorkItemOp::RaiseHold = 2");
        // v114 (Tier 3 S6b-2) — PlanBuild = 19, fixed size: the upload, anchor, rot, marker, slot, quote digest.
        let build = ItemActionPacket {
            seq: 28,
            action: ItemAction::PlanBuild { upload_seq: 0x0102_0304, anchor: [-7, 64, 9], rot: 3, marker: [0x11; 32], hotbar_slot: 2, quote: [0x22; 32] },
            events_applied: 5,
            hand: crate::hands::Hand::Main,
        };
        let bytes = serialize_packet(PacketType::ItemAction, &build);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(payload).unwrap(), build);
        assert_eq!(&payload[4..8], &19u32.to_le_bytes(), "PlanBuild = 19");
        // v115 (Tier 3 S8b P1) — PlaceBlimp = 20: the foot cell, the slot and the held claim.
        let blimp = ItemActionPacket {
            seq: 29,
            action: ItemAction::PlaceBlimp { cell: [4, 70, -2], hotbar_slot: 3, held_kind: 2, held_id: 169, held_full: WireItem::None },
            events_applied: 0,
            hand: crate::hands::Hand::Main,
        };
        let bytes = serialize_packet(PacketType::ItemAction, &blimp);
        let (_, blimp_payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(blimp_payload).unwrap(), blimp);
        assert_eq!(&blimp_payload[4..8], &20u32.to_le_bytes(), "PlaceBlimp = 20");
        let stop = ItemActionPacket { action: ItemAction::PlanStop { ticket: [77; 16] }, ..blimp };
        let bytes = serialize_packet(PacketType::ItemAction, &stop);
        let (_, stop_payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<ItemActionPacket>(stop_payload).unwrap(), stop);
        assert_eq!(&stop_payload[4..8], &21u32.to_le_bytes(), "PlanStop = 21");
        assert_eq!(&stop_payload[8..24], &[77; 16]);
        assert_eq!(EntityKind::Blimp as u32, 40, "EntityKind::Blimp = 40");
        assert_eq!(&payload[8..12], &0x0102_0304u32.to_le_bytes(), "the upload");
        assert_eq!(&payload[12..16], &(-7i32).to_le_bytes(), "the anchor");
        assert_eq!(&payload[20..24], &9i32.to_le_bytes());
        assert_eq!(payload[24], 3, "rot");
        assert_eq!(&payload[25..57], &[0x11; 32], "the marker");
        assert_eq!(payload[57], 2, "the selected slot");
        assert_eq!(&payload[58..90], &[0x22; 32], "the quote digest");
        assert_eq!(&payload[90..94], &5u32.to_le_bytes(), "events_applied");
        assert_eq!(&payload[94..], &0u32.to_le_bytes(), "and the hand closes it");

        let outcome = ItemActionOutcomePacket {
            seq: 12,
            accepted: false,
            consume_held: 0,
            note: 5,
            window_event: 0x0102_0304,
            wear_held: true,
            bite_after: 0x0A0B,
        };
        let bytes = serialize_packet(PacketType::ItemActionOutcome, &outcome);
        assert_eq!(bytes[0], 63, "wire-stable tag");
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::ItemActionOutcome);
        assert_eq!(safe_deserialize::<ItemActionOutcomePacket>(payload).unwrap(), outcome);
        // v76's window_event, then (v79) wear_held, then (v81) bite_after
        // closes it.
        assert_eq!(&payload[payload.len() - 7..payload.len() - 3], &0x0102_0304u32.to_le_bytes(), "v76 window_event");
        assert_eq!(payload[payload.len() - 3], 1, "v79 wear_held");
        assert_eq!(&payload[payload.len() - 2..], &0x0A0Bu16.to_le_bytes(), "v81 bite_after closes it");
        for (tag, t) in [(62u8, PacketType::ItemAction), (63, PacketType::ItemActionOutcome)] {
            assert_eq!(t as u8, tag, "wire-stable tag");
            assert_eq!(deserialize_header(&[tag, 0]).map(|(p, _)| p), Some(t));
        }
    }

    /// C3b-2 (v79) — a `StateUpdate` carries block-entity views, last; every
    /// view round-trips, and the kinds' and views' variant orders are pinned
    /// on the wire bytes (both are append-only).
    #[test]
    fn block_entity_views_round_trip() {
        use crate::campfire::CookSlot;
        use crate::drying_rack::{LogSpecies, RackSlot};
        use crate::item::MaterialId;
        let mut cook: [CookSlot; crate::campfire::CAMPFIRE_SLOTS] = Default::default();
        cook[2] = CookSlot { item: Some(MaterialId::RawBeef), progress_ticks: 120 };
        let mut rack = [RackSlot::default(); crate::drying_rack::RACK_SLOTS];
        rack[0] = RackSlot { species: Some(LogSpecies::Oak), seasoning_ticks: 600 };
        let views = vec![
            BlockView::ItemFrame { item_kind: item_kind::BLOCK, item_id: 5, full_item: WireItem::None, rotation: 3 },
            BlockView::Campfire { fuel_ticks: 40, smoke_ticks: 0, smoulder_ticks: 600, raid_warning: true, slots: cook },
            BlockView::DryingRack { slots: rack },
            BlockView::Composter {
                input: Some(WireStack { item_kind: item_kind::MATERIAL, item_id: 3, count: 7, full_item: WireItem::None }),
                output: None,
            },
            BlockView::Hive { honey_level: 4 },
            BlockView::SiteBoard { tasks: vec![(3, true), (11, false)] },
        ];
        for (index, view) in views.into_iter().enumerate() {
            let v = BlockEntityView { cell: [1, -2, 3], kind: view.kind(), view };
            let bytes = bincode::serialize(&v).unwrap();
            assert_eq!(&bytes[12..16], &(index as u32).to_le_bytes(), "kind {index}, after the cell");
            assert_eq!(&bytes[16..20], &(index as u32).to_le_bytes(), "view {index}, after the kind");
            assert_eq!(bincode::deserialize::<BlockEntityView>(&bytes).unwrap(), v);
            let pkt = StateUpdatePacket {
                tick: 1,
                players: Vec::new(),
                block_changes: Vec::new(),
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
                own_hunger: 20,
                block_views: vec![v.clone()],
                refused_uses: Vec::new(),
                attachment_changes: Vec::new(),
                own_riding: None,
                own_body: None,
                player_ropes: None,
            };
            let bytes = serialize_packet(PacketType::StateUpdate, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            let back = safe_deserialize::<StateUpdatePacket>(payload).unwrap();
            assert_eq!(back.block_views, vec![v]);
            assert_eq!(back.own_hunger, 20, "own_hunger stays before the views");
        }
    }

    /// C3b-2-fix (L2) — `BlockView::Campfire` and `::DryingRack` carry the
    /// SAVE types `campfire::CookSlot` and `drying_rack::RackSlot` (and
    /// `MaterialId` / `LogSpecies` by serde index): a field added to either
    /// for save reasons would change the wire silently, and a round trip
    /// within one build can't see it. Pinned here on the full bytes — if this
    /// fails, the wire changed: bump `PROTOCOL_VERSION` (and the changelog).
    #[test]
    fn campfire_and_rack_views_are_pinned_on_the_full_bytes() {
        use crate::campfire::CookSlot;
        use crate::drying_rack::{LogSpecies, RackSlot};
        use crate::item::MaterialId;
        let le = |n: u32| n.to_le_bytes().to_vec();
        let cell: Vec<u8> = [le(1), (-2i32).to_le_bytes().to_vec(), le(3)].concat();

        let mut cook: [CookSlot; crate::campfire::CAMPFIRE_SLOTS] = Default::default();
        cook[2] = CookSlot { item: Some(MaterialId::RawBeef), progress_ticks: 120 };
        let fire = BlockEntityView {
            cell: [1, -2, 3],
            kind: BlockViewKind::Campfire,
            view: BlockView::Campfire { fuel_ticks: 40, smoke_ticks: 20, smoulder_ticks: 600, raid_warning: true, slots: cook },
        };
        let empty_cook = [vec![0u8], le(0)].concat(); // None, progress 0
        let want_fire: Vec<u8> = [
            cell.clone(),
            le(1), // kind: Campfire
            le(1), // view: Campfire
            le(40),
            le(20),
            le(600),
            vec![1], // raid_warning
            empty_cook.clone(),
            empty_cook.clone(),
            [vec![1u8], le(5), le(120)].concat(), // Some(RawBeef = MaterialId 5), 120 ticks
            empty_cook,
        ]
        .concat();
        assert_eq!(bincode::serialize(&fire).unwrap(), want_fire, "the campfire view's bytes changed: bump the protocol");

        let mut rack = [RackSlot::default(); crate::drying_rack::RACK_SLOTS];
        rack[0] = RackSlot { species: Some(LogSpecies::Oak), seasoning_ticks: 600 };
        let rack_view = BlockEntityView { cell: [1, -2, 3], kind: BlockViewKind::DryingRack, view: BlockView::DryingRack { slots: rack } };
        let mut want_rack: Vec<u8> = [cell, le(2), le(2), vec![1u8], le(0), le(600)].concat(); // Some(Oak = 0), 600 ticks
        for _ in 1..crate::drying_rack::RACK_SLOTS {
            want_rack.extend([vec![0u8], le(0)].concat());
        }
        assert_eq!(bincode::serialize(&rack_view).unwrap(), want_rack, "the rack view's bytes changed: bump the protocol");

        // And that is what a StateUpdate carries, after its other fields
        // (`block_views`: its length, then each view), with only v82's
        // `refused_uses` (empty: a u64 length 0) behind it.
        for (v, want) in [(fire, want_fire), (rack_view, want_rack)] {
            let pkt = StateUpdatePacket {
                tick: 1,
                players: Vec::new(),
                block_changes: Vec::new(),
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
                block_views: vec![v],
                refused_uses: Vec::new(),
                attachment_changes: Vec::new(),
                own_riding: None,
                own_body: None,
                player_ropes: None,
            };
            let bytes = serialize_packet(PacketType::StateUpdate, &pkt);
            // The view, then the empty `refused_uses` (v82) and
            // `attachment_changes` (v84), no `own_riding` (v85) and no `own_body` or `player_ropes` (v111) behind it.
            assert!(bytes.ends_with(
                &[1u64.to_le_bytes().to_vec(), want, 0u64.to_le_bytes().to_vec(), 0u64.to_le_bytes().to_vec(), vec![0, 0, 0]]
                    .concat()
            ));
        }
    }

    /// C3a-2a (v75) — `WindowOp = 64`: every `WireWindowOp` and every
    /// `WindowClick` round-trips, their variant order is pinned on the wire
    /// bytes (both enums are append-only), and a drag's slot list over 45
    /// doesn't decode.
    #[test]
    fn window_op_packets_round_trip() {
        use crate::crafting::CraftSlot;
        use crate::window::{WindowClick, WindowSlot, MAX_DRAG_SLOTS};
        let mut example = [[CraftSlot::Empty; 3]; 3];
        example[0][0] = CraftSlot::Block(5);
        example[1][1] = CraftSlot::Material(crate::item::MaterialId::Stick);
        let clicks = [
            WindowClick::Slot { slot: 35, right: true },
            WindowClick::Grid { row: 2, col: 1, right: false },
            WindowClick::Armour { slot: 3 },
            WindowClick::Result,
            WindowClick::Trash,
            WindowClick::DragDistribute { slots: vec![WindowSlot::Inv(9), WindowSlot::Grid(1, 2)] },
            WindowClick::DragGather { slots: vec![WindowSlot::Grid(0, 0)] },
            WindowClick::Sort,
            WindowClick::ToggleLock { slot: 4 },
            WindowClick::Autofill { example },
            WindowClick::Close,
        ];
        for (index, click) in clicks.into_iter().enumerate() {
            let pkt = WindowOpPacket {
                op_seq: 7,
                op: WireWindowOp::Click(click),
                digest: 0xDEAD_BEEF,
                events_applied: 0x0102_0304,
                touched: Vec::new(),
                claims: Vec::new(),
                client_ok: true,
            };
            let bytes = serialize_packet(PacketType::WindowOp, &pkt);
            assert_eq!(bytes[0], 64, "wire-stable tag");
            let (ptype, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(ptype, PacketType::WindowOp);
            assert_eq!(safe_deserialize::<WindowOpPacket>(payload).unwrap(), pkt);
            // op_seq (u32), then the op's variant (Click = 0), then the click's.
            assert_eq!(&payload[4..8], &0u32.to_le_bytes(), "Click = 0");
            assert_eq!(&payload[8..12], &(index as u32).to_le_bytes(), "WindowClick variant {index}");
            // v76 — digest, then events_applied; v77 — then `touched` and
            // `claims` (each an empty list: a u64 length of 0); v78 — then
            // `client_ok` (one byte) closes the packet. Append order: main's
            // fields first.
            let tail = &payload[payload.len() - 25..];
            assert_eq!(&tail[0..4], &0xDEAD_BEEFu32.to_le_bytes(), "digest");
            assert_eq!(&tail[4..8], &0x0102_0304u32.to_le_bytes(), "events_applied (v76)");
            assert_eq!(&tail[8..16], &0u64.to_le_bytes(), "touched (v77)");
            assert_eq!(&tail[16..24], &0u64.to_le_bytes(), "claims (v77)");
            assert_eq!(tail[24], 1, "client_ok (v78)");
        }
        let others = [
            (WireWindowOp::OpenPlayer, 1u32),
            (WireWindowOp::OpenTable { cell: [-3, 64, 1_000_000] }, 2),
            (WireWindowOp::SetAutoRefill { on: false }, 3),
        ];
        for (op, index) in others {
            let pkt = WindowOpPacket { op_seq: u32::MAX, op, digest: 1, events_applied: 0, touched: Vec::new(), claims: Vec::new(), client_ok: true };
            let bytes = serialize_packet(PacketType::WindowOp, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<WindowOpPacket>(payload).unwrap(), pkt);
            assert_eq!(&payload[4..8], &index.to_le_bytes(), "WireWindowOp variant {index}");
        }
        // WindowSlot: Inv = 0, Grid = 1.
        let grid = WindowOpPacket {
            op_seq: 1,
            op: WireWindowOp::Click(WindowClick::DragGather { slots: vec![WindowSlot::Grid(2, 0)] }),
            digest: 0,
            events_applied: 0,
            touched: Vec::new(),
            claims: Vec::new(),
            client_ok: true,
        };
        let bytes = serialize_packet(PacketType::WindowOp, &grid);
        // tag, op_seq, Click, DragGather, the list's u64 length, then Grid = 1.
        assert_eq!(&bytes[1 + 12 + 8..1 + 12 + 12], &1u32.to_le_bytes(), "WindowSlot::Grid = 1");
        // The drag bound: 45 decode, 46 don't.
        for (n, decodes) in [(MAX_DRAG_SLOTS, true), (MAX_DRAG_SLOTS + 1, false)] {
            let pkt = WindowOpPacket {
                op_seq: 1,
                op: WireWindowOp::Click(WindowClick::DragDistribute { slots: vec![WindowSlot::Inv(0); n] }),
                digest: 0,
                events_applied: 0,
                touched: Vec::new(),
                claims: Vec::new(),
                client_ok: true,
            };
            let bytes = serialize_packet(PacketType::WindowOp, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<WindowOpPacket>(payload).is_ok(), decodes, "{n} slots");
        }
        assert_eq!(PacketType::WindowOp as u8, 64);
        assert_eq!(deserialize_header(&[64, 0]).map(|(p, _)| p), Some(PacketType::WindowOp));
        // C3b-1 takes 65/66; server-owned death takes 67 (InventorySync);
        // Accepted C3d v89 uses 68–71; handover uses 72–73 and packs 74–75.
        assert_eq!(deserialize_header(&[68, 0]).map(|(p, _)| p), Some(PacketType::Action));
        assert_eq!(deserialize_header(&[69, 0]).map(|(p, _)| p), Some(PacketType::ActionReceipt));
        assert_eq!(deserialize_header(&[70, 0]).map(|(p, _)| p), Some(PacketType::Recovery));
        assert_eq!(deserialize_header(&[71, 0]).map(|(p, _)| p), Some(PacketType::AppliedActionAck));
        for (byte, tag) in [(72, PacketType::Handover), (73, PacketType::PersonalSync), (74, PacketType::PackResult), (75, PacketType::PackView), (76, PacketType::QuestResult), (77, PacketType::QuestView)] {
            assert_eq!(deserialize_header(&[byte, 0]).map(|(p, _)| p), Some(tag), "appended carrier {byte}");
        }
        assert_eq!(deserialize_header(&[78, 0]).map(|(p, _)| p), Some(PacketType::KeepPass), "the Keep's return pass");
        assert_eq!(deserialize_header(&[79, 0]).map(|(p, _)| p), Some(PacketType::RegionPeople), "the people terms (v100)");
        assert_eq!(deserialize_header(&[80, 0]).map(|(p, _)| p), Some(PacketType::PlaceState), "the Places (v102)");
        assert_eq!(deserialize_header(&[81, 0]).map(|(p, _)| p), Some(PacketType::PlanBody), "the Plan body (v111)");
        assert_eq!(deserialize_header(&[82, 0]).map(|(p, _)| p), Some(PacketType::HearthView), "the Hearth window (v102)");
        assert_eq!(deserialize_header(&[83, 0]).map(|(p, _)| p), Some(PacketType::GateState), "the lines (v109)");
        assert_eq!(deserialize_header(&[84, 0]).map(|(p, _)| p), Some(PacketType::GateEntered), "a ride through the Gate (v109)");
        assert_eq!(deserialize_header(&[85, 0]).map(|(p, _)| p), Some(PacketType::WorkView), "the Great Works window (v113, S9-9)");
        assert_eq!(deserialize_header(&[86, 0]).map(|(p, _)| p), Some(PacketType::PlanUpload), "the Plan upload (v114, S6b-2)");
        assert_eq!(deserialize_header(&[87, 0]), None, "no tag after the Plan upload");
    }

    /// The Keep's return pass (tag 78): 64 bytes after the tag, host key then secret, and
    /// `Debug` shows no secret. No `PROTOCOL_VERSION` bump goes with it.
    #[test]
    fn keep_pass_is_the_tag_then_the_host_key_then_the_secret_and_hides_its_secret() {
        let pass = KeepPass { host_key: [0x11; 32], secret: [0x9e; 32] };
        let bytes = serialize_packet(PacketType::KeepPass, &pass);
        assert_eq!(bytes.len(), 1 + 64);
        assert_eq!(bytes[0], 78);
        assert_eq!(&bytes[1..33], &[0x11; 32]);
        assert_eq!(&bytes[33..], &[0x9e; 32]);
        let (tag, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(tag, PacketType::KeepPass);
        assert_eq!(safe_deserialize::<KeepPass>(payload).unwrap(), pass);
        // Short or long is not a pass.
        assert!(safe_deserialize::<KeepPass>(&bytes[1..64]).is_err());
        let shown = format!("{pass:?} {pass:#?}");
        assert!(!shown.contains("158") && shown.contains("hidden"), "{shown}");
    }

    /// C3b-1 (v77) — shared containers on the wire: `OpenContainer` (= 4)
    /// and `Container` (= 5) ops with every `ContainerClick` (variant order
    /// pinned on the wire bytes), `WindowOpPacket.touched` and its bound,
    /// `ContainerOpened = 65` and `WindowSlotSet = 66` round trips with
    /// their bounds, `WireWindowSlot`, `ContainerKind`, `OpenRefusal`, the
    /// furnace's `SlotKind`/`ClickMode` order, and the Plan placeholder kind.
    #[test]
    fn container_packets_round_trip() {
        fn stone_claim() -> WireSlot {
            Some(WireStack { item_kind: item_kind::BLOCK, item_id: 1, count: 5, full_item: WireItem::None })
        }
        use crate::chest::ChestTier;
        use crate::container_window::{ContainerClick, ContainerKind};
        use crate::furnace::{ClickMode, SlotKind};
        let clicks = [
            ContainerClick::Withdraw { slot: 71, all: true },
            ContainerClick::Deposit { slot: 35, all: false },
            ContainerClick::Sort,
            ContainerClick::DumpMatching,
            ContainerClick::Restock,
            ContainerClick::TakeAll,
            ContainerClick::Furnace { kind: SlotKind::Fuel, mode: ClickMode::Stack, from: 8 },
        ];
        for (index, click) in clicks.into_iter().enumerate() {
            let pkt = WindowOpPacket {
                op_seq: 3,
                op: WireWindowOp::Container(click),
                digest: 9,
                events_applied: 3,
                touched: vec![WireWindowSlot::Inv(4), WireWindowSlot::Container(71)],
                claims: vec![(WireWindowSlot::Inv(4), None)],
                client_ok: true,
            };
            let bytes = serialize_packet(PacketType::WindowOp, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<WindowOpPacket>(payload).unwrap(), pkt);
            assert_eq!(&payload[4..8], &5u32.to_le_bytes(), "Container = 5");
            assert_eq!(&payload[8..12], &(index as u32).to_le_bytes(), "ContainerClick variant {index}");
        }
        let open = WindowOpPacket {
            op_seq: 1,
            op: WireWindowOp::OpenContainer { cell: [-5, 70, 9] },
            digest: 2,
            events_applied: 0,
            touched: Vec::new(),
            claims: Vec::new(),
            client_ok: true,
        };
        let bytes = serialize_packet(PacketType::WindowOp, &open);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<WindowOpPacket>(payload).unwrap(), open);
        assert_eq!(&payload[4..8], &4u32.to_le_bytes(), "OpenContainer = 4");
        // The furnace click's own enums: SlotKind Input/Fuel/Output = 0/1/2,
        // ClickMode Single/Stack = 0/1 (after the click's variant u32).
        let furnace = WindowOpPacket {
            op_seq: 1,
            op: WireWindowOp::Container(ContainerClick::Furnace { kind: SlotKind::Output, mode: ClickMode::Single, from: 0 }),
            digest: 0,
            events_applied: 0,
            touched: Vec::new(),
            claims: Vec::new(),
            client_ok: true,
        };
        let bytes = serialize_packet(PacketType::WindowOp, &furnace);
        assert_eq!(&bytes[1 + 12..1 + 16], &2u32.to_le_bytes(), "SlotKind::Output = 2");
        assert_eq!(&bytes[1 + 16..1 + 20], &0u32.to_le_bytes(), "ClickMode::Single = 0");
        // touched is bounded at 122.
        for (n, decodes) in [(MAX_WINDOW_SLOTS, true), (MAX_WINDOW_SLOTS + 1, false)] {
            let pkt = WindowOpPacket {
                op_seq: 1,
                op: WireWindowOp::Container(ContainerClick::Sort),
                digest: 0,
                events_applied: 0,
                touched: vec![WireWindowSlot::Cursor; n],
                claims: Vec::new(),
                client_ok: true,
            };
            let bytes = serialize_packet(PacketType::WindowOp, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<WindowOpPacket>(payload).is_ok(), decodes, "{n} touched");
        }
        // claims too.
        for (n, decodes) in [(MAX_WINDOW_SLOTS, true), (MAX_WINDOW_SLOTS + 1, false)] {
            let pkt = WindowOpPacket {
                op_seq: 1,
                op: WireWindowOp::Container(ContainerClick::Restock),
                digest: 0,
                events_applied: 0,
                touched: Vec::new(),
                claims: vec![(WireWindowSlot::Inv(0), stone_claim()); n],
                client_ok: true,
            };
            let bytes = serialize_packet(PacketType::WindowOp, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<WindowOpPacket>(payload).is_ok(), decodes, "{n} claims");
        }
        // The trailing order (v78): events_applied (v76), then touched, then
        // claims (v77), each list a u64 length then its items, then
        // client_ok (v78).
        let order = WindowOpPacket {
            op_seq: 1,
            op: WireWindowOp::Container(ContainerClick::Deposit { slot: 2, all: true }),
            digest: 0x0A0B_0C0D,
            events_applied: 0x0102_0304,
            touched: vec![WireWindowSlot::Inv(2)],
            claims: vec![(WireWindowSlot::Inv(2), None)],
            client_ok: false,
        };
        let bytes = bincode::serialize(&order).unwrap();
        let mut tail = Vec::new();
        tail.extend_from_slice(&0x0A0B_0C0Du32.to_le_bytes());
        tail.extend_from_slice(&0x0102_0304u32.to_le_bytes());
        tail.extend_from_slice(&1u64.to_le_bytes());
        tail.extend_from_slice(&0u32.to_le_bytes()); // WireWindowSlot::Inv
        tail.push(2);
        tail.extend_from_slice(&1u64.to_le_bytes());
        tail.extend_from_slice(&0u32.to_le_bytes()); // WireWindowSlot::Inv
        tail.push(2);
        tail.push(0); // None
        tail.push(0); // client_ok: false
        assert_eq!(&bytes[bytes.len() - tail.len()..], &tail[..], "digest, events_applied, touched, claims, client_ok");
        assert_eq!(MAX_WINDOW_SLOTS, 72 + 36 + 4 + 1 + 1 + 9, "v101 added the off-hand");

        // ContainerOpened = 65: every kind, a refusal, the slot bound.
        let stone = Some(WireStack { item_kind: item_kind::BLOCK, item_id: 1, count: 5, full_item: WireItem::None });
        let pick = Some(WireStack {
            item_kind: item_kind::TOOL,
            item_id: 2,
            count: 1,
            full_item: WireItem::Tool { tool_type: 0, material: 2, durability: 99 },
        });
        let plan = Some(WireStack { item_kind: item_kind::PLAN, item_id: 0, count: 1, full_item: WireItem::None });
        let kinds = [
            (ContainerKind::Chest { tier: ChestTier::Satori }, 0u32),
            (ContainerKind::Dispenser, 1),
            (ContainerKind::Dropper, 2),
            (ContainerKind::Furnace, 3),
        ];
        for (kind, index) in kinds {
            let pkt = ContainerOpenedPacket {
                cell: [1, 2, 3],
                kind,
                slots: vec![stone.clone(), None, pick.clone(), plan.clone()],
                furnace: Some(FurnaceView { smelt_progress: 40, smelt_total: 200, fuel_ticks_remaining: 1500, lit: true }),
                refused: None,
                window_event: 0x0102_0304,
                plan_stops: [Some(crate::plan_stop::Offer { anchor: [-4, 5, 6], ticket: [77; 16] }), None],
            };
            let bytes = serialize_packet(PacketType::ContainerOpened, &pkt);
            assert_eq!(bytes[0], 65, "wire-stable tag");
            let (ptype, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(ptype, PacketType::ContainerOpened);
            assert_eq!(safe_deserialize::<ContainerOpenedPacket>(payload).unwrap(), pkt);
            assert_eq!(&payload[12..16], &index.to_le_bytes(), "ContainerKind variant {index}");
            // v120 — two option tags, one anchor and one ticket follow the window event.
            let n = payload.len();
            assert_eq!(&payload[n - 34..n - 30], &0x0102_0304u32.to_le_bytes(), "window_event (v78)");
            assert_eq!(&payload[n - 17..n - 1], &[77; 16]);
        }
        for (refusal, index) in [
            (OpenRefusal::OutOfReach, 0u8),
            (OpenRefusal::Protected, 1),
            (OpenRefusal::NotAContainer, 2),
            (OpenRefusal::NotInWorld, 3),
            (OpenRefusal::TooLarge, 4),
        ] {
            let pkt = ContainerOpenedPacket {
                cell: [0, 0, 0],
                kind: ContainerKind::Dispenser,
                slots: Vec::new(),
                furnace: None,
                refused: Some(refusal),
                window_event: 0,
                plan_stops: [None; 2],
            };
            let bytes = serialize_packet(PacketType::ContainerOpened, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<ContainerOpenedPacket>(payload).unwrap(), pkt);
            // cell 12, kind 4, slots length 8, furnace None 1, Some 1, then the refusal.
            assert_eq!(&payload[26..30], &u32::from(index).to_le_bytes(), "OpenRefusal variant {index}");
        }
        for (n, decodes) in [(MAX_CONTAINER_SLOTS, true), (MAX_CONTAINER_SLOTS + 1, false)] {
            let pkt = ContainerOpenedPacket {
                cell: [0, 0, 0],
                kind: ContainerKind::Chest { tier: ChestTier::Wood },
                slots: vec![None; n],
                furnace: None,
                refused: None,
                window_event: 0,
                plan_stops: [None; 2],
            };
            let bytes = serialize_packet(PacketType::ContainerOpened, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<ContainerOpenedPacket>(payload).is_ok(), decodes, "{n} slots");
        }

        // WindowSlotSet = 66: every WireWindowSlot (Inv/Armour/Cursor/Grid/
        // Container = 0..4), both reasons, the bound.
        let slots = [
            (WireWindowSlot::Inv(35), 0u32),
            (WireWindowSlot::Armour(3), 1),
            (WireWindowSlot::Cursor, 2),
            (WireWindowSlot::Grid(2, 1), 3),
            (WireWindowSlot::Container(71), 4),
        ];
        for (at, index) in slots {
            let pkt = WindowSlotSetPacket {
                op_seq_applied: 12,
                reason: slot_set_reason::CORRECTION,
                sets: vec![(at, stone.clone())],
                furnace: None,
                window_event: 0,
                take: Vec::new(),
                give: Vec::new(),
            };
            let bytes = serialize_packet(PacketType::WindowSlotSet, &pkt);
            assert_eq!(bytes[0], 66, "wire-stable tag");
            let (ptype, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(ptype, PacketType::WindowSlotSet);
            assert_eq!(safe_deserialize::<WindowSlotSetPacket>(payload).unwrap(), pkt);
            // op_seq_applied 4, reason 1, the list's u64 length 8, then the slot.
            assert_eq!(&payload[13..17], &index.to_le_bytes(), "WireWindowSlot variant {index}");
        }
        assert_eq!((slot_set_reason::CORRECTION, slot_set_reason::CHANGED), (0, 1));
        let push = WindowSlotSetPacket {
            op_seq_applied: 0,
            reason: slot_set_reason::CHANGED,
            sets: vec![(WireWindowSlot::Container(0), None)],
            furnace: Some(FurnaceView::default()),
            window_event: 0,
            take: Vec::new(),
            give: Vec::new(),
        };
        let bytes = serialize_packet(PacketType::WindowSlotSet, &push);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<WindowSlotSetPacket>(payload).unwrap(), push);
        for (n, decodes) in [(MAX_WINDOW_SLOTS, true), (MAX_WINDOW_SLOTS + 1, false)] {
            let pkt = WindowSlotSetPacket {
                op_seq_applied: 0,
                reason: slot_set_reason::CHANGED,
                sets: vec![(WireWindowSlot::Cursor, None); n],
                furnace: None,
                window_event: 0,
                take: Vec::new(),
                give: Vec::new(),
            };
            let bytes = serialize_packet(PacketType::WindowSlotSet, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            assert_eq!(safe_deserialize::<WindowSlotSetPacket>(payload).is_ok(), decodes, "{n} sets");
        }
        // v77 — a set is a numbered window event: `window_event`; v78 —
        // then the correction's item delta, `take` (hint, stack) and `give`
        // (stacks), each a u64 length then its items, close the packet.
        let numbered = WindowSlotSetPacket {
            op_seq_applied: 9,
            reason: slot_set_reason::CORRECTION,
            sets: vec![(WireWindowSlot::Container(3), None)],
            furnace: None,
            window_event: 0x0102_0304,
            take: Vec::new(),
            give: Vec::new(),
        };
        let bytes = serialize_packet(PacketType::WindowSlotSet, &numbered);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<WindowSlotSetPacket>(payload).unwrap(), numbered);
        let tail = &payload[payload.len() - 20..];
        assert_eq!(&tail[0..4], &0x0102_0304u32.to_le_bytes(), "window_event (v77)");
        assert_eq!(&tail[4..12], &0u64.to_le_bytes(), "take (v78)");
        assert_eq!(&tail[12..20], &0u64.to_le_bytes(), "give (v78)");
        let delta = WindowSlotSetPacket {
            take: vec![(7, stone.clone().unwrap()), (0, pick.clone().unwrap())],
            give: vec![stone.clone().unwrap()],
            ..numbered.clone()
        };
        let bytes = serialize_packet(PacketType::WindowSlotSet, &delta);
        let (_, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<WindowSlotSetPacket>(payload).unwrap(), delta, "take N of X, give stacks");
        // Each list is bounded at 122.
        let one = stone.clone().unwrap();
        for (n, decodes) in [(MAX_WINDOW_SLOTS, true), (MAX_WINDOW_SLOTS + 1, false)] {
            let takes = WindowSlotSetPacket { take: vec![(0, one.clone()); n], ..numbered.clone() };
            let gives = WindowSlotSetPacket { give: vec![one.clone(); n], ..numbered.clone() };
            for pkt in [takes, gives] {
                let bytes = serialize_packet(PacketType::WindowSlotSet, &pkt);
                let (_, payload) = deserialize_header(&bytes).unwrap();
                assert_eq!(safe_deserialize::<WindowSlotSetPacket>(payload).is_ok(), decodes, "{n} deltas");
            }
        }
        assert_eq!(item_kind::PLAN, 4, "the reserved Plan placeholder kind");
        assert_eq!((PacketType::ContainerOpened as u8, PacketType::WindowSlotSet as u8), (65, 66));
    }

    /// bincode 1 is positional, so `StateUpdatePacket`'s trailing fields must
    /// sit in the order each bump appended them: P9's weather windows (v59),
    /// then C2a's `own_hunger` (v73), then C3b-2's `block_views` (v79), then
    /// C3c-1-fix's `refused_uses` (v82), then C3c-3b's `attachment_changes`
    /// (v84), then D2c-1's `own_riding` (v85), then S8g-2's `own_body` and
    /// `player_ropes` (v111). Pinned on the wire bytes.
    #[test]
    fn state_update_trailing_fields_are_in_append_order() {
        let pkt = StateUpdatePacket {
            tick: 1,
            players: vec![],
            block_changes: vec![],
            world_time: 2,
            last_acked_input: 3,
            entity_spawns: vec![],
            entity_updates: vec![],
            entity_despawns: vec![],
            reserve_richness: 0.0,
            reserve_target_sats: 0,
            reserve_current_sats: 0,
            rain_ticks_left: 0x0102_0304,
            storm_ticks_left: 0x0506_0708,
            own_hunger: 0x11,
            block_views: Vec::new(),
            refused_uses: vec![RefusedUse { x: 5, y: -6, z: 7, kind: 8, note: 10 }],
            attachment_changes: vec![
                AttachmentChange { x: -1, y: 2, z: 3, face: 4, att: Some(PushedAttachment::Wallpaper(0x0102)) },
                AttachmentChange { x: 9, y: 8, z: 7, face: 0, att: None },
            ],
            own_riding: Some(0x0A0B_0C0D),
            own_body: Some(OwnBody {
                epoch: 0x2122_2324,
                epoch_from: 0x3132_3334_3536_3738,
                velocity: [1.0, -2.0, 0.5],
                on_ground: true,
                flying: false,
                in_water: true,
                rope: Some(RopeWire { cell: [-7, 80, 9], face: 3, length: 12.5, taut: true }),
            }),
            player_ropes: Some(crate::action_wire::BoundedList::new(vec![PeerRope { index: 4, cell: [1, 2, 3], face: 5 }]).unwrap()),
        };
        let bytes = bincode::serialize(&pkt).unwrap();
        let mut tail = Vec::new();
        // v59 (P9): rain_ticks_left u32, storm_ticks_left u32.
        tail.extend_from_slice(&0x0102_0304u32.to_le_bytes());
        tail.extend_from_slice(&0x0506_0708u32.to_le_bytes());
        // v73 (C2a): own_hunger u8.
        tail.push(0x11);
        // v79 (C3b-2): block_views, an empty Vec (u64 length 0).
        tail.extend_from_slice(&0u64.to_le_bytes());
        // v82 (C3c-1-fix): refused_uses (u64 length + entries: x, y, z i32,
        // kind u8, note u8).
        tail.extend_from_slice(&1u64.to_le_bytes());
        for v in [5i32, -6, 7] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&[8, 10]);
        // v84 (C3c-3b): attachment_changes (u64 length + entries: x, y, z
        // i32, face u8, att an Option: 1 + the PushedAttachment's u32 tag
        // (+ a Wallpaper's u16), or 0).
        tail.extend_from_slice(&2u64.to_le_bytes());
        for v in [-1i32, 2, 3] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.push(4);
        tail.push(1);
        tail.extend_from_slice(&0u32.to_le_bytes());
        tail.extend_from_slice(&0x0102u16.to_le_bytes());
        for v in [9i32, 8, 7] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&[0, 0]);
        // v85 (D2c-1): own_riding, an Option: 1 + the u32.
        tail.push(1);
        tail.extend_from_slice(&0x0A0B_0C0Du32.to_le_bytes());
        // v111 (S8g-2): own_body, an Option: 1 + epoch u32, epoch_from u64, velocity 3 f32, the
        // three flags, then the rope (an Option: 1 + cell 3 i32, face u8, length f32, taut).
        tail.push(1);
        tail.extend_from_slice(&0x2122_2324u32.to_le_bytes());
        tail.extend_from_slice(&0x3132_3334_3536_3738u64.to_le_bytes());
        for v in [1.0f32, -2.0, 0.5] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.extend_from_slice(&[1, 0, 1, 1]);
        for v in [-7i32, 80, 9] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.push(3);
        tail.extend_from_slice(&12.5f32.to_le_bytes());
        tail.push(1);
        // ... and player_ropes, an Option: 1 + u64 length + entries (index u32, cell 3 i32, face u8).
        tail.push(1);
        tail.extend_from_slice(&1u64.to_le_bytes());
        for v in [4u32, 1, 2, 3] {
            tail.extend_from_slice(&v.to_le_bytes());
        }
        tail.push(5);
        assert_eq!(&bytes[bytes.len() - tail.len()..], &tail[..]);
        let back: StateUpdatePacket = safe_deserialize(&bytes).unwrap();
        assert_eq!(back.own_hunger, 0x11);
        assert_eq!(back.refused_uses, pkt.refused_uses);
        assert_eq!(back.attachment_changes, pkt.attachment_changes);
        assert_eq!(back.own_riding, Some(0x0A0B_0C0D));
        assert_eq!(back.own_body, pkt.own_body);
        assert_eq!(back.player_ropes, pkt.player_ropes);
    }

    #[test]
    fn respawn_request_and_life_events_round_trip() {
        let bytes = serialize_packet(PacketType::Respawn, &());
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::Respawn, "header tag 57 maps back");
        assert!(payload.is_empty(), "a Respawn request asserts nothing but the wish");
        for event in [
            PlayerEventType::Died,
            PlayerEventType::Respawned { x: 1.5, y: 70.0, z: -3.5, respawns: 1 },
            PlayerEventType::DiedOf { cause: WireDamageCause::Mob(EntityKind::Shark), kept_at_hearth: true },
            PlayerEventType::ArmourWorn { hits: 3 },
            PlayerEventType::Bred { offspring: EntityKind::Mule },
            PlayerEventType::ShieldWorn { slot: 3, hand: crate::hands::Hand::Off, durability: 300, amount: 11 },
        ] {
            let pkt = PlayerEventPacket { player_index: 4, event, window_event: 0x0102_0304 };
            let bytes = serialize_packet(PacketType::PlayerEvent, &pkt);
            let (_, payload) = deserialize_header(&bytes).unwrap();
            let back: PlayerEventPacket = safe_deserialize(payload).unwrap();
            assert_eq!(back.player_index, 4);
            assert_eq!(back.event, pkt.event);
            // v76 — the window event closes the packet.
            assert_eq!(back.window_event, 0x0102_0304);
            assert_eq!(&payload[payload.len() - 4..], &0x0102_0304u32.to_le_bytes());
        }
    }

    #[test]
    fn projectile_entity_kind_is_appended() {
        // Wire-stable: Item stays 38; Projectile takes the next value.
        assert_eq!(EntityKind::Item as u8, 38);
        assert_eq!(EntityKind::Projectile as u8, 39);
    }

    #[test]
    fn join_request_round_trip_with_no_auth_fields() {
        // v3 default for clients that haven't migrated: both Option<*> are None.
        let req = JoinRequestPacket {
            protocol_version: PROTOCOL_VERSION,
            player_name: "Stax".to_string(),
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
        let bytes = serialize_packet(PacketType::JoinRequest, &req);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::JoinRequest);
        let back: JoinRequestPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.protocol_version, PROTOCOL_VERSION);
        assert_eq!(back.player_name, "Stax");
        assert!(back.auth_event.is_none());
        assert!(back.handle_credential.is_none());
        assert_eq!(back.skin_key, 0, "default skin reference round-trips as 0");
    }

    #[test]
    fn resource_pack_suggest_round_trips() {
        let suggest = ResourcePackSuggestPacket {
            name: "Crisp 32".to_string(),
            url: "https://axenstax.app/static/packs/crisp32/pack.json".to_string(),
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".to_string(),
            size_bytes: 4096,
            required: true,
        };
        let bytes = serialize_packet(PacketType::ResourcePackSuggest, &suggest);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::ResourcePackSuggest, "tag 52 decodes");
        let back: ResourcePackSuggestPacket = safe_deserialize(payload).unwrap();
        assert_eq!(back, suggest, "all fields round-trip through bincode");
    }

    #[test]
    fn join_request_round_trip_with_auth_fields() {
        // Populated wire shape — proves the new fields bincode-survive
        // (incl. the Vec<u8> 64-byte signatures).
        use crate::signet::{SignetAuthEventWire, SignetCredentialWire};
        let auth = SignetAuthEventWire {
            pubkey: [0xaau8; 32],
            created_at: 1_700_000_000,
            kind: 21236,
            tags: vec![
                vec!["challenge".into(), "f".repeat(64)],
                vec!["origin".into(), "https://localhost:8094".into()],
            ],
            content: String::new(),
            id: [0xccu8; 32],
            sig: vec![0xdeu8; 64],
            from_np: false,
        };
        let cred = SignetCredentialWire {
            pubkey: [0xaau8; 32],
            created_at: 1_700_000_000,
            kind: 31000,
            tags: vec![vec!["display-name".into(), "Stax".into()]],
            content: String::new(),
            id: [0xddu8; 32],
            sig: vec![0xeeu8; 64],
        };
        let req = JoinRequestPacket {
            protocol_version: PROTOCOL_VERSION,
            player_name: "Stax".to_string(),
            auth_event: Some(auth.clone()),
            handle_credential: Some(cred.clone()),
            skin_key: 0x0123_4567_89AB_CDEF,
            client_nonce_hex: "abc123".to_string(),
            worldgen_version: crate::world::worldgen_fingerprint(),
            ws_host: "play.example.org:6767".to_string(),
            render_distance: 0,
            generator_fingerprints: crate::protocol::GeneratorFingerprint::ours(),
            via_gate: false,
            arriving_from: None,
        };
        let bytes = serialize_packet(PacketType::JoinRequest, &req);
        let (_ptype, payload) = deserialize_header(&bytes).unwrap();
        let back: JoinRequestPacket = safe_deserialize(payload).unwrap();
        let back_auth = back.auth_event.unwrap();
        assert_eq!(back_auth.pubkey, auth.pubkey);
        assert_eq!(back_auth.tags, auth.tags);
        assert_eq!(back_auth.sig, auth.sig);
        let back_cred = back.handle_credential.unwrap();
        assert_eq!(back_cred.tags, cred.tags);
        assert_eq!(back_cred.sig, cred.sig);
        assert_eq!(
            back.skin_key, 0x0123_4567_89AB_CDEF,
            "a populated skin reference survives the bincode round-trip"
        );
        assert_eq!(back.ws_host, "play.example.org:6767", "v66 dialled host round-trips");
    }

    #[test]
    fn challenge_packet_round_trip() {
        // v63: no `origin` — the client builds it from its own transport.
        let pkt = ChallengePacket {
            nonce_hex: "f".repeat(64),
        };
        let bytes = serialize_packet(PacketType::Challenge, &pkt);
        let (ptype, payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(ptype, PacketType::Challenge);
        let back: ChallengePacket = safe_deserialize(payload).unwrap();
        assert_eq!(back.nonce_hex.len(), 64);
    }

    #[test]
    fn deserialize_header_recognises_challenge_tag() {
        let payload = [50u8, 1, 2, 3];
        let (ptype, rest) = deserialize_header(&payload).unwrap();
        assert_eq!(ptype, PacketType::Challenge);
        assert_eq!(rest, &[1, 2, 3]);
    }

    #[test]
    fn deserialize_header_empty_returns_none() {
        assert!(deserialize_header(&[]).is_none());
    }

    #[test]
    fn deserialize_header_unknown_tag_returns_none() {
        // 99 is not in the PacketType enum.
        assert!(deserialize_header(&[99, 0, 0]).is_none());
        // 0 is also unmapped — packet types start at 1.
        assert!(deserialize_header(&[0, 1, 2]).is_none());
    }

    #[test]
    fn deserialize_header_strips_tag_and_keeps_payload() {
        let payload = [10u8, 0xde, 0xad, 0xbe, 0xef];
        let (ptype, rest) = deserialize_header(&payload).unwrap();
        assert_eq!(ptype, PacketType::JoinRequest);
        assert_eq!(rest, &[0xde, 0xad, 0xbe, 0xef]);
    }

    #[test]
    fn compress_decompress_roundtrip_beyond_4kib() {
        // Synthetic 8 KiB payload exercising the compressor above the 4 KiB
        // spec ask. (A real serialized sub-chunk is now 8704 bytes — 8192 block
        // bytes + the 512-byte placed mask — still well under the 16 KiB cap.)
        let mut payload = Vec::with_capacity(8192);
        for i in 0..4096u32 {
            let b = ((i % 16) as u16).to_le_bytes();
            payload.extend_from_slice(&b);
        }
        assert_eq!(payload.len(), 8192);

        let compressed = compress_chunk(&payload);
        let back = decompress_chunk(&compressed).expect("valid roundtrip");
        assert_eq!(back, payload);
    }
}

#[cfg(test)] mod death_wire_tests {
    use super::*;
    #[test] fn death_wire_tags_and_bounds_are_append_only() {
        let sync = InventorySyncPacket { window_event: 9, slots:vec![(WireWindowSlot::Inv(0),None)], owed: vec![], station: None, locks: 0 };
        let bytes = serialize_packet(PacketType::InventorySync,&sync);
        assert_eq!(bytes[0],67);
        let (_,payload) = deserialize_header(&bytes).unwrap();
        assert_eq!(safe_deserialize::<InventorySyncPacket>(payload).unwrap(),sync);
        let oversized = InventorySyncPacket { slots:vec![(WireWindowSlot::Cursor,None); MAX_WINDOW_SLOTS+1],..sync };
        assert!(safe_deserialize::<InventorySyncPacket>(&serialize_packet(PacketType::InventorySync,&oversized)[1..]).is_err());
        let open = ItemActionPacket { seq:3,action:ItemAction::OpenGrave { x:1,y:80,z:2 },events_applied:9, hand: crate::hands::Hand::Main };
        let bytes = serialize_packet(PacketType::ItemAction,&open);
        assert_eq!(peek_item_action_variant(&bytes[1..]),Some(13));
        let decoded:ItemActionPacket = safe_deserialize(&bytes[1..]).unwrap();
        assert_eq!(decoded.action,open.action);
        let grave = PlayerEventType::GraveAt { x:1,y:80,z:2 };
        let bytes = bincode::serialize(&grave).unwrap();
        assert_eq!(&bytes[..4],&7u32.to_le_bytes());
        assert_eq!(safe_deserialize::<PlayerEventType>(&bytes).unwrap(),grave);
    }
}

/// OC (v88) — `InventorySyncPacket.owed`: the correction debt a whole-window
/// replacement carries, after `slots`, bounded in the deserializer.
#[cfg(test)]
mod oc_wire_tests {
    use super::*;

    fn one(kind: u8, id: u16, full_item: WireItem) -> WireStack {
        WireStack { item_kind: kind, item_id: id, count: 1, full_item }
    }

    fn tool(durability: u16) -> WireStack {
        one(item_kind::TOOL, 2, WireItem::Tool { tool_type: 0, material: 2, durability })
    }

    fn round_trip(sync: &InventorySyncPacket) -> Result<InventorySyncPacket, bincode::Error> {
        let bytes = serialize_packet(PacketType::InventorySync, sync);
        assert_eq!(bytes[0], 67);
        safe_deserialize(&bytes[1..])
    }

    #[test]
    fn inventory_sync_v88_layout_appends_owed_after_slots() {
        let stone = one(item_kind::BLOCK, crate::block::STONE, WireItem::None);
        let sync = InventorySyncPacket {
            window_event: 9,
            slots: vec![(WireWindowSlot::Inv(0), None)],
            owed: vec![(stone, 70_000)],
            station: Some([1, -2, 3]),
            locks: 1 << 35,
        };
        let mut expect = vec![67];
        expect.extend(9u32.to_le_bytes());
        // slots: length, then `Inv` (variant 0) slot 0, empty.
        expect.extend(1u64.to_le_bytes());
        expect.extend(0u32.to_le_bytes());
        expect.extend([0, 0]);
        // owed: length, then the one-unit stack (kind, id, count, full item
        // `None` = variant 0) and its u32 units.
        expect.extend(1u64.to_le_bytes());
        expect.push(item_kind::BLOCK);
        expect.extend(crate::block::STONE.to_le_bytes());
        expect.push(1);
        expect.extend(0u32.to_le_bytes());
        expect.extend(70_000u32.to_le_bytes());
        // v89 (C3d run 6): station `Some` (1) and its cell, then the lock mask.
        expect.push(1);
        for v in [1i32, -2, 3] { expect.extend(v.to_le_bytes()); }
        expect.extend((1u64 << 35).to_le_bytes());
        assert_eq!(serialize_packet(PacketType::InventorySync, &sync), expect);
        assert_eq!(round_trip(&sync).unwrap(), sync);
    }

    #[test]
    fn inventory_sync_owed_bounds_refuse_the_whole_packet() {
        let base = InventorySyncPacket { window_event: 1, slots: vec![], owed: vec![], station: None, locks: 0 };
        let at_cap: Vec<(WireStack, u32)> = (1..=MAX_SYNC_OWED as u16).map(|d| (tool(d), 1)).collect();
        assert_eq!(MAX_SYNC_OWED, 256);
        assert!(round_trip(&InventorySyncPacket { owed: at_cap.clone(), ..base.clone() }).is_ok(), "256 is allowed");
        let mut over = at_cap;
        over.push((tool(257), 1));
        for (why, owed) in [
            ("257 entries", over),
            ("0 units", vec![(tool(1), 0)]),
            ("a count of 2", vec![(WireStack { count: 2, ..tool(1) }, 1)]),
            ("a Plan by kind", vec![(one(item_kind::PLAN, 0, WireItem::None), 1)]),
            ("a Plan by full item", vec![(one(item_kind::BLOCK, 1, WireItem::Plan { marker: [7; 32], developed: true }), 1)]),
            ("two equal entries", vec![(tool(5), 1), (tool(5), 2)]),
        ] {
            assert!(round_trip(&InventorySyncPacket { owed, ..base.clone() }).is_err(), "{why}");
        }
    }

    /// v101 (off-hand plan, slice 2) — the held-item wire carries the tool
    /// type: every `ToolType` survives `HeldWire`, and a hand that holds no
    /// tool says so. The exhaustive match fails to compile when a tool type
    /// is added, so the wire table (`inventory::tool_type_to_wire`, append
    /// only) can't be forgotten.
    #[test]
    fn the_held_item_wire_round_trips_the_tool_type_for_every_tool_type() {
        use crate::crafting::{Tool, ToolMaterial, ToolType as T};
        fn place(t: T) -> usize {
            match t {
                T::Pickaxe => 0,
                T::Axe => 1,
                T::Sword => 2,
                T::Shovel => 3,
                T::Bow => 4,
                T::Hoe => 5,
                T::FlintAndSteel => 6,
                T::Shears => 7,
                T::FishingRod => 8,
                T::Slingshot => 9,
                T::Eraser => 10,
                T::DraftingStamp => 11,
                T::Shield => 12,
                T::Spyglass => 13,
                T::GrapplingHook => 14,
                T::Scythe => 15,
            }
        }
        let all = [
            T::Pickaxe, T::Axe, T::Sword, T::Shovel, T::Bow, T::Hoe, T::FlintAndSteel,
            T::Shears, T::FishingRod, T::Slingshot, T::Eraser, T::DraftingStamp, T::Shield, T::Spyglass,
            T::GrapplingHook, T::Scythe,
        ];
        let mut seen = [false; 16];
        let mut bytes = std::collections::HashSet::new();
        for t in all {
            seen[place(t)] = true;
            for m in [ToolMaterial::Wood, ToolMaterial::Stone, ToolMaterial::Iron, ToolMaterial::Diamond, ToolMaterial::Satori] {
                let item = crate::item::Item::Tool(Tool::new(t, m));
                let wire = HeldWire::of(Some(&item));
                assert_eq!(wire.tool_type(), Some(t), "{t:?} {m:?}");
                assert_eq!((wire.kind, wire.id), crate::inventory::item_to_ref(&item).to_wire(), "the pair is the item's ref");
                assert_ne!(wire.tool, HeldWire::NO_TOOL);
                bytes.insert((t as usize, wire.tool));
                // The avatar wire carries it, in either hand.
                let state = PlayerState {
                    player_index: 1, x: 0.0, y: 0.0, z: 0.0, yaw: 0.0, pitch: 0.0, health: 20.0,
                    held_kind: wire.kind, held_id: wire.id, anim_state: 0, flags: 0, skin_key: 0,
                    held_tool: wire.tool, off_kind: wire.kind, off_id: wire.id, off_tool: wire.tool,
                };
                let back: PlayerState = safe_deserialize(&bincode::serialize(&state).unwrap()).unwrap();
                assert_eq!(HeldWire { kind: back.held_kind, id: back.held_id, tool: back.held_tool }.tool_type(), Some(t));
                assert_eq!(HeldWire { kind: back.off_kind, id: back.off_id, tool: back.off_tool }.tool_type(), Some(t));
            }
        }
        assert!(seen.iter().all(|s| *s), "every tool type is listed");
        assert_eq!(bytes.len(), 16, "one byte per type, whatever the material");
        // Not a tool: no tool byte. An empty hand: the empty pair.
        for item in [crate::item::Item::Block(crate::block::TORCH), crate::item::Item::Material(crate::item::MaterialId::Stick)] {
            let wire = HeldWire::of(Some(&item));
            assert_eq!((wire.tool, wire.tool_type()), (HeldWire::NO_TOOL, None), "{item:?}");
        }
        assert_eq!(HeldWire::of(None), HeldWire::EMPTY);
        assert_eq!(HeldWire::EMPTY.tool_type(), None);
        assert_eq!(HeldWire { kind: item_kind::EMPTY, id: 0, tool: 0 }.tool_type(), None, "a default-built input's zeroes name no tool");
        // A byte this build doesn't know (a newer peer's tool): the plain slab, never a guess.
        assert_eq!(HeldWire { kind: item_kind::TOOL, id: 1, tool: 200 }.tool_type(), None);
    }

    /// v101 — the client's input carries the tool type and the off-hand, and
    /// the hand of each edit, intact over the wire.
    #[test]
    fn the_input_packet_carries_the_off_hand_and_each_edits_hand() {
        use crate::hands::Hand;
        let torch = HeldWire::of(Some(&crate::item::Item::Block(crate::block::TORCH)));
        let pick = HeldWire::of(Some(&crate::item::Item::Tool(crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Iron))));
        let input = InputPacket {
            held_kind: pick.kind, held_id: pick.id, held_tool: pick.tool,
            off_kind: torch.kind, off_id: torch.id, off_tool: torch.tool,
            edit_hands: vec![(2, torch.kind, torch.id, Hand::Off), (2, pick.kind, pick.id, Hand::Main)],
            ..Default::default()
        };
        let back: InputPacket = safe_deserialize(&serialize_packet(PacketType::ClientInput, &input)[1..]).unwrap();
        assert_eq!(back.held_tool, pick.tool);
        assert_eq!((back.off_kind, back.off_id, back.off_tool), (torch.kind, torch.id, torch.tool));
        assert_eq!(back.edit_hands, input.edit_hands);
        assert_eq!(back.edit_hands[0].3, Hand::Off);
    }

    /// v101 (off-hand plan, slice 5) — `shield_raised` is the LAST field of the input
    /// (appended, protocol 101 is not released: no bump), and the relayed pose is the
    /// 0x10 bit of `PlayerState.flags`, with no change to the struct's layout.
    #[test]
    fn the_input_packet_appends_shield_raised_and_the_pose_is_a_flags_bit() {
        for raised in [true, false] {
            let input = InputPacket { shield_raised: raised, health: 20.0, ..Default::default() };
            let bytes = serialize_packet(PacketType::ClientInput, &input);
            let back: InputPacket = safe_deserialize(&bytes[1..]).unwrap();
            assert_eq!(back.shield_raised, raised);
            // v103 appends `spyglass_raised` after it, then v104's `edit_free` (an empty list, its u64
            // length), v111's two grapple edges and its body epoch (u32) close the packet, so the
            // flag is the byte before those fifteen.
            assert_eq!(bytes[bytes.len() - 17], raised as u8, "the flag follows off_tool");
            assert_eq!(&bytes[bytes.len() - 15..], &[0u8; 15], "an empty `edit_free`, two grapple edges, the epoch and chat_copied close the packet");
        }
        // The default (an input built with `..Default::default()`) is lowered.
        assert!(!InputPacket::default().shield_raised);
        // The guarding bit is distinct from the others and survives a PlayerState round trip.
        use player_flags as pf;
        assert_eq!(pf::GUARDING, 0x10);
        assert_eq!([pf::SWINGING, pf::CROUCHING, pf::ON_GROUND, pf::SEATED].iter().fold(0, |a, b| a | b) & pf::GUARDING, 0);
        let state = PlayerState {
            player_index: 2, x: 1.0, y: 64.0, z: 2.0, yaw: 0.5, pitch: 0.0, health: 20.0,
            held_kind: 0, held_id: 0, anim_state: 0, flags: pf::GUARDING | pf::ON_GROUND, skin_key: 0,
            held_tool: HeldWire::NO_TOOL, off_kind: 0, off_id: 0, off_tool: HeldWire::NO_TOOL,
        };
        let back: PlayerState = safe_deserialize(&bincode::serialize(&state).unwrap()).unwrap();
        assert_ne!(back.flags & pf::GUARDING, 0);
        assert_eq!(bincode::serialize(&state).unwrap().len(), bincode::serialize(&PlayerState { flags: 0, ..state.clone() }).unwrap().len(), "a flags bit changes no length");
    }

    /// v103 (pt1124, 0.2.43) — `spyglass_raised` is appended after `shield_raised` (main's last field;
    /// v107 keeps that order and Tier 3's `edit_free` follows), and
    /// the relayed look is the 0x20 bit of `PlayerState.flags` (no layout change).
    #[test]
    fn the_input_packet_appends_spyglass_raised_and_the_look_is_a_flags_bit() {
        for raised in [true, false] {
            let input = InputPacket { spyglass_raised: raised, shield_raised: !raised, health: 20.0, ..Default::default() };
            let bytes = serialize_packet(PacketType::ClientInput, &input);
            let back: InputPacket = safe_deserialize(&bytes[1..]).unwrap();
            assert_eq!((back.spyglass_raised, back.shield_raised), (raised, !raised));
            // v107: Tier 3's `edit_free` (an empty list, its u64 length) follows it, then v111's two
            // grapple edges and its body epoch close the packet.
            assert_eq!(bytes[bytes.len() - 16], raised as u8, "the flag is appended after shield_raised, before `edit_free`");
            assert_eq!(&bytes[bytes.len() - 15..], &[0u8; 15], "an empty `edit_free`, two grapple edges, the epoch and chat_copied close the packet");
        }
        assert!(!InputPacket::default().spyglass_raised);
        use player_flags as pf;
        assert_eq!(pf::SIGHTING, 0x20);
        assert_eq!([pf::SWINGING, pf::CROUCHING, pf::ON_GROUND, pf::SEATED, pf::GUARDING].iter().fold(0, |a, b| a | b) & pf::SIGHTING, 0);
        // The spyglass rides the held wire as tool byte 13, in either hand.
        let spy = crate::item::Item::Tool(crate::crafting::Tool::new(crate::crafting::ToolType::Spyglass, crate::crafting::ToolMaterial::Wood));
        let wire = HeldWire::of(Some(&spy));
        assert_eq!(wire.tool, 13);
        assert_eq!(wire.tool_type(), Some(crate::crafting::ToolType::Spyglass));
        // The full-fidelity item wire round-trips it (drops, grants, the window).
        let full = crate::inventory::item_to_wire_full(&spy);
        assert_eq!(crate::inventory::item_from_wire_full(&full), Some(spy));
    }

    /// v101 — the shield's wear report is the variant appended after `GraveAt`, so no
    /// older variant's tag moves.
    #[test]
    fn shield_worn_is_appended_after_the_last_player_event() {
        let tag = |e: &PlayerEventType| u32::from_le_bytes(bincode::serialize(e).unwrap()[..4].try_into().unwrap());
        let grave = tag(&PlayerEventType::GraveAt { x: 0, y: 0, z: 0 });
        let worn = tag(&PlayerEventType::ShieldWorn { slot: 0, hand: crate::hands::Hand::Main, durability: 1, amount: 1 });
        assert_eq!(worn, grave + 1);
        assert_eq!(tag(&PlayerEventType::ArmourWorn { hits: 1 }), 5, "the armour report keeps its place");
    }
}

#[cfg(test)]
mod armour_wire_tests {
    use super::*;
    use crate::armour::{all_armour_combos, ArmourItem};

    fn state(held: HeldWire, off: HeldWire) -> PlayerState {
        PlayerState {
            player_index: 1, x: 1.0, y: 2.0, z: 3.0, yaw: 0.5, pitch: 0.1, health: 20.0,
            held_kind: held.kind, held_id: held.id, anim_state: 0, flags: 0, skin_key: 0,
            held_tool: held.tool, off_kind: off.kind, off_id: off.id, off_tool: off.tool,
        }
    }

    #[test]
    fn an_armour_hand_survives_the_avatar_wire_in_either_hand() {
        for (slot, material) in all_armour_combos() {
            let item = crate::item::Item::Armour(ArmourItem::new(slot, material));
            let wire = HeldWire::of(Some(&item));
            assert_eq!(wire.kind, item_kind::ARMOUR);
            assert_eq!(wire.armour(), Some((slot, material)));
            assert_eq!(wire.tool_type(), None, "an armour byte is not a tool byte");
            assert!(!wire.is_plan());
            let sent = state(wire, wire);
            let back: PlayerState = safe_deserialize(&bincode::serialize(&sent).unwrap()).unwrap();
            assert_eq!(HeldWire { kind: back.held_kind, id: back.held_id, tool: back.held_tool }.armour(), Some((slot, material)));
            assert_eq!(HeldWire { kind: back.off_kind, id: back.off_id, tool: back.off_tool }.armour(), Some((slot, material)));
        }
    }

    #[test]
    fn the_armour_kind_changes_no_layout_and_an_older_peer_draws_an_empty_hand() {
        // No new field: a state holding armour is exactly as long as an empty one.
        let armoured = HeldWire::of(Some(&crate::item::Item::Armour(ArmourItem::new(
            crate::armour::ArmourSlot::Helmet,
            crate::armour::ArmourMaterial::Iron,
        ))));
        assert_eq!(
            bincode::serialize(&state(armoured, HeldWire::EMPTY)).unwrap().len(),
            bincode::serialize(&state(HeldWire::EMPTY, HeldWire::EMPTY)).unwrap().len(),
        );
        // What an older peer does with the byte (`ItemRef::from_wire`'s unknown arm).
        assert_eq!(ItemRef::from_wire(item_kind::ARMOUR, armoured.id), ItemRef::Empty);
        assert_eq!(item_kind::ARMOUR, 5, "append-only: never renumbered");
    }

    #[test]
    fn armour_and_a_plan_keep_the_possession_pair_empty() {
        let piece = crate::item::Item::Armour(ArmourItem::new(crate::armour::ArmourSlot::Boots, crate::armour::ArmourMaterial::Rubber));
        assert_eq!(crate::inventory::item_to_ref(&piece).to_wire(), (item_kind::EMPTY, 0));
        let plan = crate::item::Item::Plan(Box::new(crate::plan::PlanData::placeholder()));
        assert_eq!(crate::inventory::item_to_ref(&plan).to_wire(), (item_kind::EMPTY, 0));
        let wire = HeldWire::of(Some(&plan));
        assert_eq!((wire.kind, wire.id), (item_kind::PLAN, 0));
        assert!(wire.is_plan());
        assert_eq!(wire.armour(), None);
    }

    #[test]
    fn a_slot_or_material_this_build_does_not_know_names_no_armour() {
        assert_eq!(HeldWire { kind: item_kind::ARMOUR, id: 4, tool: 0 }.armour(), None);
        assert_eq!(HeldWire { kind: item_kind::ARMOUR, id: 0, tool: 6 }.armour(), None);
        assert_eq!(HeldWire { kind: item_kind::ARMOUR, id: 256, tool: 0 }.armour(), None);
        assert_eq!(HeldWire { kind: item_kind::TOOL, id: 0, tool: 0 }.armour(), None, "only the armour kind says armour");
    }
}
