# Spec 04 — Networking Protocol

**Status**: Draft
**Date**: 2026-03-03
**Addendum**: `_audit-2026-04-18.md` first established that `PROTOCOL_VERSION` had drifted ahead of this spec. **The current wire version is `122`** (the Scythe tool byte, following the Aqueduct and the Hearth irrigation cue, on top of v120, Hearth cues and Auto Stop in §§4.2g and 4.2k, on top of v119. In v119, Plans carry block state, a version-3 `PlanData` appends one state byte per cell after its `mark`; and Tier 3 books, `item_kind::BOOK` (6), material 170 `Book` and `PushedEntity::Sign.player`; see the v119 entry below; v118 was Tier 3 S12d, joiners ride out: `GateStatePacket.salt`, `ArchView.dest_tag` and `JoinRequestPacket.arriving_from`, see the v118 entry below; v117 was guardian copy GC-2, the name mark: `InputPacket.chat_copied`, `ChatDeliverPacket.from_copied` and `PlayerEventType::ChatCopied`, see the v117 entry below; v116 was Tier 3 S17, the room notice: `ChatDeliverPacket.room_shared`; v115 was Tier 3 S8b P1, on `tier3-s8b`: the blimp, `EntityKind::Blimp` (40), `ItemAction::PlaceBlimp` (20) and material 169 `BlimpEnvelope`; see the v115 entry below; v114 was Tier 3 S6b-2, on `tier3-s6b2`: packet 86 `PlanUpload`, a joined Mirror seat's Plan body in file form, up `Head`/`Chunk`/`Cancel`, down `Ack`/`Ready`/`None`/`Taken`; `ItemAction::PlanBuild` (19, fixed size, the quote as a digest); `ItemNote` 42 to 45; packet 81's `PlanBodyReply::MarkedHead` (3), a marked joined copy; see the v114 entry below and §4.2k; v113 was Tier 3 S9, the Great Works, built as 111 on `tier3-s9` and renumbered at its merge above S8g-2's v112: blocks 389 to 392, the Foundation Stone (shown as the Cornerstone), the Keystone, the Work Plaque and the Ribbon, which a v112 peer would read as unknown; S9-1 changed no packet, field or `ItemAction`, and S9-9 extended the same number in place with the joined Great Works wire: `PlaceView.works`, packet 85 `WorkView`, `ItemAction::Work` (18, after `PlanCopy` 17), `ItemNote` 35 to 41 (34 `LookAgain` shared with S6b-1), `DiedOf.kept_at_hearth` and halo interest, see the v113 entry below; a joined seat's placement of a Work Plaque or Ribbon is refused `Protected`, before Mirror settles or Strict stages it, with no grant, and of a Foundation Stone or Keystone was refused until v121; v112 was Tier 3 S8g-2, the grappling hook for joined seats: `InputPacket` appends `grapple_fire`, `grapple_release` and `body_epoch` (the body a fire was authored for; the server drops a fire of any other epoch), and `StateUpdatePacket` appends `own_body` (the joiner's own body epoch, velocity, flags and rope) and `player_ropes` (each rope as an index, a cell and a face, at most 256, first packet of a tick only); no packet tag, `ItemAction`, tool byte or block id; S8g-2 was built as 111 and renumbered at its merge; v111 was Tier 3 S6b-1: packet 81, `PlanBody`, both ways (a joined seat's read of the Plan behind an Architect Plaque: up `PlanBodyRequest { seq, cell }`, down `PlanBodyReply::Head`, exact 16 384-byte `Chunk`s, or `None { why }`), `ItemAction::PlanCopy` (17) and `ItemNote::LookAgain` (34); a joined copy is the canonical unmarked copy; v110 was Tier 3 S8a: block 388, the Gas Works, and `PowerDeviceKind::GasWorks`, bincode tag 18, which a v109 peer would read as unknown, and S8g-1's Grappling Hook, tool wire byte 14; no packet, field or `ItemAction` change: a joiner's device is rebuilt from the block id and ask 12 rides `PlaceView`; v109 was Tier 3 S12a: blocks 386 and 387, the Gate Arch and the Signal Lamp, packet 83, `GateState`, the per-viewer lamp and `has_line` bit of each line, packet 84, `GateEntered`, and the trailing `JoinRequest.via_gate`; v108 was Tier 3 S11: a version-2 `PlanData` carries its maker's mark key and a plaque row's credit tag gains the values 2 and 3; v107 was main 0.2.43 merged into Tier 3 for 0.3.1: both sides' additions, numbered above both; main's released v103 was 0.2.43: the Spyglass, tool byte 13, `InputPacket.spyglass_raised` and `player_flags::SIGHTING`; v106 was main 0.2.42 merged into Tier 3 for 0.3.0; Tier 3's dev v105 was S5, the Bloomery and the Village stage: `PlaceView.asks` and `PlaceView.closed_asks`; dev v104 was Tier 3 S3, the free claim: `InputPacket.edit_free`; dev v103 was Tier 3 S2, the Welcome: `ItemAction::Hearth`; dev v102 was Tier 3 S1, `WorldRules.pace`; main's released v102 was 0.2.42: furnace click source, block 385, held kind ARMOUR; v101 was off-hand plan slice 2: the off-hand for joiners; v100 was living world Tier 2 S10: the `RegionPeople` packet, tag 79; living world Tier 2 S6: block id 378, the Commons Shelf; living world Tier 2 S7: block id 379, the Site Board, `ItemAction::SiteBoard` and `BlockView::SiteBoard`; v99 was living world Tier 2 S8: block id 377, the Blighted Crop; v98 was living world Tier 2 S3: block id 376, the Worn Path; v97 was living world S3: block ids 373..=375; v96 was D2c-3 ordered park; the v89 C3d partial delivery was accepted locally on 2026-10-13, no push) (see the authoritative version-history comment in `game/engine/src/protocol.rs` for the per-version detail; this addendum logs the milestones, not every bump). The version bumps since v1:

- **v2** (2026-04-18): `StateUpdatePacket` gains `last_acked_input` for input-prediction reconciliation, plus `entity_spawns` / `entity_updates` / `entity_despawns` for server-authoritative entity sync. New structs `EntitySpawn`, `EntityUpdate`, `EntityKind`. `InputPacket` gains analog movement + discrete action flags. (Spec body below still describes v1 packet shapes — that's pending a fuller rewrite.)
- **v3** (2026-05-03): `JoinRequestPacket` gains `auth_event: Option<SignetAuthEventWire>` + `handle_credential: Option<SignetCredentialWire>`; new `ChallengePacket` (packet tag 50) lands on connect. Bincode is positional, so even `Option`-only adds force a version bump. Phase 3 of the engine-Signet-auth foundation. The verify path is gated behind `signet::USE_SIGNET_AUTH` (currently `false`), so the new fields ride alongside the old `player_name` BRIDGE — see §1.8.4. *(Superseded: `USE_SIGNET_AUTH` was retired at v49 on 2026-06-16; identity is policy-driven via `hosted_server::resolve_join_identity`. See §1.8.4 and Spec 08 §9.0.1.)*
- **v8** (2026-05-13): Wave 25 adds new `BlockId`s (`PURE_DEEPSLATE` + 3 deepslate ore variants + `SATORI_BLOCK` = ids 25..=29). Older clients without these registered would render unknown ids as `AIR` (registry fallback), producing voids in deepslate-bearing chunks; the bump forces clean rejection of stale clients. (The 3→8 jump is intentional — bumping past 4..7 was used as a "this is a content-bearing world-format change, not just protocol shape" signal.)
- **v9–v37** (2026-05-13…2026-05-23): a run of content/feature appends (block-registry waves, market hubs, auctions, server bazaar). All positional bincode appends. The authoritative per-version log is the `PROTOCOL_VERSION` history comment in `game/engine/src/protocol.rs`.
- **v38** (2026-05-24): Player avatars + first-person viewmodel. `PlayerState`'s block-only `held_item: u16` is replaced by a tool-capable `held_kind: u8` + `held_id: u16` pair (an `ItemRef` via `item_kind::{EMPTY,BLOCK,TOOL,MATERIAL}`), and gains `anim_state: u8` (locomotion: 0 idle / 1 walk / 2 jump) + `flags: u8` (`player_flags`: SWINGING=1, CROUCHING=2, ON_GROUND=4) so remote players render as animated humanoid avatars. `InputPacket` also gains `held_kind`/`held_id` so the client reports its own (client-authoritative) held item. See §4.2a.
- **v39** (2026-05-24): **Fantasy roster excised — breaking, pre-launch.** The hostile fantasy mob roster was removed from the engine entirely for open-source IP cleanliness. **7 `EntityKind` variants removed** (`Zombie`, `Skeleton`, `Spider`, `Creeper`, `Slime`, `WitherSkeleton`, `IronGolem`) — these are on the wire in `StateUpdatePacket.entity_spawns`, so dropping them shifts the serde/bincode ordinals of every later `EntityKind` variant → a breaking wire change, not an append. **5 `MaterialId` drop variants removed** (`RottenFlesh`, `SpiderEye`, `Slimeball`, `WitherSkull`, `Gunpowder`) — `MaterialId` is on the wire (and persisted in inventories), so this is also breaking and invalidates any old alpha save carrying those items. Kept on the roster: `Villager`, `Knight` (sole village defender), the `Brigand`/`Marauder`/`Berserker` bandit family, all animals, and `Arrow`/`Bone`/`Bonemeal`. Bones are re-sourced from livestock (Cow/Sheep/Pig). Entities are not persisted (alpha mob state is per-session), so the `EntityKind` removal causes no save loss. Accepted pre-launch (`project_alpha_launch_posture`). This **reverses** the HP-6 "keep retired variants forever for wire stability" decision (`docs/foundations/2026-05-23-historical-pivot-migration-cutover.md`). Design: `docs/foundations/2026-05-24-fantasy-roster-excision.md`.
- **v40–v51** (2026-05-24…2026-06-17): a further run of content/feature appends + the dedicated-server identity work — the authoritative per-version log is the `PROTOCOL_VERSION` history comment in `game/engine/src/protocol.rs`. Notable: **v51** (2026-06-17, Spec 48 Electricity) adds **`BlockChange.meta: u8`** — the per-block meta byte (facing / lit-state / powered-rail bit) now rides alongside `new_block` on the existing `StateUpdatePacket.block_changes` visual path, so power-state flips (lamp lit, cable energised, rail powered) reuse that channel. The `WorldSave` `block_meta`/`power_devices` shape change rides the same bump (Rail precedent). Design: `docs/foundations/2026-06-17-electricity-power-logic.md`.
- **Entity-sync semantics note (2026-07-12, NO wire change — still v58).** Two delivery guarantees were added on top of the v2 entity-sync channel. (1) **Late-joiner backfill**: `EntitySpawn` broadcasts once per entity (the server diff set is global), so at join-accept the server snapshots every already-broadcast entity (mobs, carts, items with stack payload) and prepends those spawns to *that client's* next `StateUpdatePacket` — merged, never a separate packet, preserving one-StateUpdate-per-tick-per-client. *(Superseded 2026-10-06, bounded StateUpdates below: the backfill now goes into that client's outbox ahead of the tick's diff, and a tick may span several StateUpdates — safe because of guarantee (2).)* (2) **Client-side delta accumulation**: `RemoteClient` accumulates `entity_spawns`/`entity_updates`/`entity_despawns` and `block_changes` across StateUpdates between frames instead of keeping only the newest packet — deltas are never last-write-wins (snapshot fields — player states, `world_time`, reserve — still are). Spec 05 §9.5 has the implementation note.
- **v59** (2026-09-03): **Weather sync (P9).** `StateUpdatePacket` gains a trailing `rain_ticks_left: u32` + `storm_ticks_left: u32` (the spec body below still describes pre-v2 packet shapes, per the note on v2 above — the authoritative field list is `StateUpdatePacket` in `game/engine/src/protocol.rs`). Fixes the pre-existing bug where a hosted/dedicated server rolled its own private weather formula (`weather::server_raining`, now deleted) that never matched what any client showed, and nothing about weather crossed the wire at all. `GameServer` now owns a `weather: Weather` field, advanced once per tick with the SAME `weather::advance` formula the client uses; the two new fields are `Weather::ticks_left(tick_counter)` — a *duration*, not the server's absolute `rain_until`/`storm_until`, so the sync is correct regardless of any tick-counter offset between server and client. Append-only, `#[serde(default)]`. **Wire-compat caveat (found while implementing this bump, applies retroactively to every prior append-only field in this file):** `#[serde(default)]` is well-known to work for a self-describing format (JSON — a missing key is just absent) but is **inert** against bincode 1's positional decode of a genuinely shorter stream: the derived `Deserialize`'s `SeqAccess` always attempts to read every field the CURRENT struct declares and propagates the inner decode's EOF the moment bytes run out, rather than reporting "no more elements" so the default can kick in (`game/engine/src/save.rs`'s `read_tail`/`deserialize_world_save_tolerant` documents and works around the identical gotcha for `WorldSave`). In practice this has never mattered for `StateUpdatePacket` (or any prior append) because `hosted_server.rs`'s `protocol_version` check rejects a version-mismatched `JoinRequest` before any `StateUpdatePacket` is ever exchanged — so a v58-shaped packet reaching a v59 decoder is unreachable in production. `#[serde(default)]` is kept for documentation/consistency and as a ready foundation for a real `read_tail`-style tolerant decode, should the version gate ever be relaxed to allow forward/backward-compatible peers.
- **v60** (2026-09-05): **World chat.** Two new `PacketType` variants, appended (never renumbered — discriminants are a wire-stable promise): `ChatSay = 54` (C→S, `{ text: String }`) and `ChatDeliver = 55` (S→C, `{ from_pubkey: Option<[u8; 32]>, from_name: String, text: String, kind: ChatWireKind }`, `ChatWireKind = Player | Room | System`). Two asymmetric packets rather than one symmetric one: `ChatSay` carries only what the client is entitled to assert — the text it typed — never who it is speaking as. `ChatDeliver` carries what the server has decided: attribution (`from_pubkey`/`from_name`, server-chosen, never client-asserted) and the line's kind. A single symmetric packet would invite a client to assert its own `from` field, which is exactly the hole this design closes. `ChatDeliver` is also never broadcast: the tier/level permission rule (`docs/foundations/2026-09-05-world-chat.md` §2.3) is evaluated **per recipient**, because the permission decision itself is per-recipient — a stranger and a kin standing next to each other can receive different deliveries of the same spoken line, or none. This is why chat does not join the existing "same bytes to everyone" broadcast queue (§4.2, `hosted_server.rs`'s `broadcasts` queue) — it is a loop over connected slots evaluating the rule and calling `send_to_client` only where it passes. Native only; `check.sh`'s forbidden-symbol gate fails the build if either symbol reaches the WASM bundle. Design: `docs/foundations/2026-09-05-world-chat.md`.
- **v61** (2026-09-06): **Full-fidelity item wire (death-drops phase 3, solo-queue wave).** A new `WireItem` enum rides as a trailing `full_item` field on `EntitySpawn` and on `InventoryGrantPacket`, carrying a tool's type/material/durability and an armour piece's slot/material/durability alongside the existing block/material id. Both packet shapes CHANGED (two structs widened), hence the bump rather than a pure append. Before it, a server-simulated player's tool and armour drops could not be described on the wire and sat on the floor until lifetime expiry; they are now granted to — and rendered for — that player like any other drop. Plans stay floor-bound by design. See `docs/foundations/2026-07-12-full-fidelity-item-wire.md`.
- **v62** (2026-09-07): **Device interactions on the wire (Wind/Copper/Electricity wave).** One new `PacketType` variant, appended: `DeviceInteract = 56` (C→S, `{ pos: (i32, i32, i32) }`). Until now nothing on the wire carried a *device interaction* at all: block placements and breaks travelled as `BlockChange`, and autonomous power sources (Wind Turbine, then called the Windmill; Water Wheel; pressure plates, sensors, a generator burning fuel) reached the host through the server's own sim — but a **switch** had no carrier, so a joiner's lever/button/crank/mirror flipped only their own copy of the world while the host, which owns the authoritative power sim, never heard about it. See §2.3 for the packet row and the authority model. Append-only; no existing packet shape changed.
- **v63** (2026-09-27): **Join channel binding (audit fix B).** `ChallengePacket` **loses** its `origin` field (packet shape CHANGED, v48 had added it). The joiner signs an origin it builds from its OWN transport (`signet::join_origin`: `axenstax-join:tls-exporter:<hex>` over the QUIC TLS exporter, or `axenstax-join:unbound`), and the host recomputes it from its own transport and requires an exact match. Closes the join-relay and web-login-oracle attacks. See §1.8.1 and Spec 08 §9.0.1.
- **v64** (2026-09-28): **QUIC game-packet framing (audit wave 1).** Every game packet, both ways, now rides ONE reliable, ordered QUIC bidirectional stream per connection, framed as `u32 LE length + payload` (max 16 MiB — lowered to `MAX_WIRE_PACKET_LEN` on 2026-10-06, see the next entry); the client opens it with a zero-length hello frame and the server accepts it within 10 s. QUIC datagrams are no longer used (they were MTU-capped and never retransmitted, so busy `StateUpdate`s and large `JoinAccept`s were silently lost). The server closes a QUIC client with more than `MAX_OUTBOUND_QUEUE_BYTES = 8 MiB` queued ("connection too slow"). No packet shape changed; the framing did, so v63 and v64 peers are incompatible. See "Game-packet framing" in the Phase 1 implementation notes.
- **Bounded StateUpdates (2026-10-06, gap-audit T1-5 + T2-12, NO wire change — still v64).** A tick's block changes and entity events no longer have to fit in one `StateUpdatePacket`: each joined client has an outbox (`state_outbox.rs`) that splits them across as many StateUpdates as needed, each at most `STATE_UPDATE_MAX_BYTES = 56 KiB` (measured, 8 KiB under the decode cap), and holds a remote client to `CLIENT_TICK_BUDGET_BYTES = 48 KiB` a tick (~1 MB/s), the rest following on later ticks in order. Every StateUpdate repeats the tick's snapshot fields. A backlog coalesces repeated edits to one cell (latest wins; never across a block that carries a block entity or other apply side effect); past `CLIENT_QUEUE_MAX_BYTES = 2 MiB` the queued block changes are dropped and their chunks recorded for resync (`HostedServer::take_chunk_resync_requests`, the Phase B seam). The transport frame cap drops from 16 MiB to `protocol::MAX_WIRE_PACKET_LEN` (1-byte tag + `MAX_PACKET_SIZE` 64 KiB) on QUIC and on the WebSocket accept side. Why no bump: no packet shape changed; a v64 client already accumulates deltas across StateUpdates (2026-07-12 note above), so several per tick decode and apply correctly; and a frame between the two caps could never pass `safe_deserialize`, so refusing it at the header only changes *when* it fails. See "Bounded StateUpdates" in the Phase 1 implementation notes.
- **v65** (2026-10-06): **Join world flags + worldgen version (gap-audit T2-9).** `JoinAcceptPacket` gains trailing `world_rules: WorldRules` (`world_type`, `ground`, `water_depth`, `is_workshop`, `time_lock`, `mobs_enabled`, `explosives_enabled`, `fire_spread_enabled`, `keep_inventory` — exactly the `WorldMeta` fields that change terrain output or gameplay rules; `commands_enabled` is deliberately not carried, it would also gate a joiner's chat key) + `worldgen_version: u32` (the host's `world::worldgen_fingerprint()`: since Phase B0 `WORLDGEN_VERSION` folded with the bundled plan registry's content hash, Spec 02 §5.2). `JoinRequestPacket` gains trailing `worldgen_version: u32` (the joiner's), stored on `ServerPlayer.client_worldgen_version` and read through `ServerPlayer::worldgen_mismatch()` (Phase B will push real chunks to such a client). **Joiner behaviour fixed with it:** before v65 the joiner never applied the `JoinAccept` seed or spawn — it entered `GameMode::Loading` at once and generated from a blank `WorldMeta::new` with a *random* seed (`RemoteClient::poll` only ran in Playing). Now the loading screen polls the client and does not run `begin_load` until `JoinAccept` arrives (`remote_client::join_gate`; refusal / lost link → lobby with the reason; no answer within `JOIN_ACCEPT_TIMEOUT_SECS = 90` → "The host didn't let us in. Try joining again."). It then builds the joined world's meta from the accept (`JoinedWorld::to_meta`: seed + rules, never saved), applies it (`apply_world_seed` + `World::apply_meta_rules` + the explosives / fire caches) and places player 0 at the accept's spawn (non-finite spawns are dropped; a finite spawn outside ±30,000,000 blocks horizontally or outside Y −64 … 160 is **refused** — `remote_client::join_spawn_refusal`, "The host sent a starting position outside the world…" — because chunk coordinates derived from it would overflow) before any column is generated. A different `worldgen_version` shows the toast "This world was made with a different version of the game. Some terrain may look different until you update." and logs a warning. A server that cannot decode a JoinRequest now reads its leading `protocol_version` (`protocol::peek_protocol_version`) and refuses it with the mismatch reason, so an older client no longer waits in silence.
- **v66** (2026-10-06): **WebSocket join origin (T-JOIN-RELAY WebSocket residual).** `JoinRequestPacket` gains a trailing `ws_host: String`: the normalised `host[:port]` a WebSocket joiner actually dialled (`signet::ws_host::ws_url_host`; empty on QUIC and in-process joins). A WS join now signs `axenstax-join:ws-host:<ws_host>` instead of `axenstax-join:unbound`. The server re-normalises the declared host, refuses it unless it is one of its public hosts (`--public-host`, `AXENSTAX_PUBLIC_HOST`, `AXENSTAX_DOMAIN`; an unconfigured server accepted any host until 2026-11-01, when having none became a refusal to boot), requires the auth event's origin to match exactly, and signs its `JoinAccept` identity proof over the same origin. Bumped because a v65 WS client signs `unbound`, which a v66 server refuses; the version reason is clearer. See §1.8.1 and Spec 08 §9.0.1.
- **v67** (2026-10-06, MP-A3): **Server projectiles + server-held death.** Three appends, no existing shape changed: `EntityKind::Projectile = 39` (a projectile in flight rides the ordinary entity spawn/update/despawn diff; `yaw` = flight heading, `EntityUpdate.state` 0 arrow / 1 blunt), `PacketType::Respawn = 57` (C→S, empty payload) and two `PlayerEventType` variants, `Died` and `Respawned { x, y, z }` (S→C). Before it a dedicated server's dispenser arrow was consumed, never flew, never hit and was never seen, and a joiner's server copy revived itself 40 ticks after death (the BRIDGE) and vacuumed up its own death drops while the joiner was still on the death screen. Bumped because a v66 peer can't decode the new variants. See §4.2b.
- **Joiner position truth (2026-10-06, MP step 1, NO wire change — still v67).** `StateUpdatePacket.last_acked_input` now carries the real sequence number of the last input the server applied for that client (was always `0`); each queued joiner input is simulated with its own look; the joiner predicts its own body and reconciles against the server's (snap beyond 1 block, camera glide below); a dedicated server spawns joiners on the surface instead of at `(0.5, 80, 0.5)`. Review fixes the same day: the prediction records under the sequence number the connection stamped on the wire (`RemoteClient::send_input` returns it; it counts from 1 per connection), a frame hitch catches up instead of losing steps, a LAN / online host generates terrain ahead of its joiners, a ride sends no movement, and a joiner cannot teleport itself. See §5.3.1.
- **Hosted mode: the host lends its world (2026-10-06, D1, NO wire change — still v67).** A LAN / online host's embedded server no longer keeps a second copy of the world: the host client lends it its `World` + ECS + fluid/fire/leaf systems for each tick (`sim_lend::LentSim`), so every joiner's `StateUpdate` is diffed from the host's real world and entities, and each shared sim system runs once (an ownership table + a per-world tally tripwire). The host's own edits are broadcast without the joiner budget/validation; `mirror_host_world_state` survives only on the `--no-lend` path. Review fixes the same day: the host client's streamer keeps every joiner's columns loaded (they anchor it at the server's sim distance), split-screen seats get server slots, and one owner per system per mode is pinned by a GPU-free table test. Why no bump: no packet shape changed, and a joiner cannot tell a lending host from an owning one except that what it is sent now matches what the host sees. `--no-lend` keeps the old owning server for one release. See "Hosted mode — the host lends its world" in the Phase 1 implementation notes.
- **v68** (2026-10-07, MP-D2a): **Joiners see the server's mobs and are hurt by them.** `EntityUpdate` gains trailing `vx`/`vy`/`vz` (blocks/tick) and `flags` (`protocol::entity_flags`: hurt flash, baby, tamed, Satoshi) and is now sent **changed-only**; every entity event is filtered **per client** by an interest radius round a joiner's body (`entity_broadcast`), which also replaces the late-joiner backfill. `InputPacket` gains trailing `armour_points: u8` and `health_delta: f32`: the server lands hostile melee and lava/fire contact on a joiner's body, and a joiner's health is the server's (its client reports only the changes it still owns). A joiner runs no mobs of its own and draws the server's from a render-only mirror (`remote_mobs`). Packet shapes changed, hence the bump. See §4.2c and §5.3.2.
- **v69** (2026-10-07, Phase B2a): **Chunk push.** The server sends joiners the world itself: `ChunkDataPacket` (tag 3 — decoded by clients since the first wire, never sent until now) gains its side data (`meta: Vec<(u16, u8)>`, render-visible `entities: Vec<PushedBlockEntity>`, face `attachments: Vec<PushedFaceAttachment>`) and continuation packets (empty `compressed_blocks`); `JoinRequestPacket` gains trailing `render_distance: u8`; `InputPacket` gains trailing `chunk_ack: u32` (cumulative chunk packets taken in — the push's credit window), `chunk_drops: Vec<ChunkDrop { cx, cz, as_of }>` (columns the client let go of) and `render_distance: u8` (its current render distance; `0` = unchanged). Server block changes now reach a joiner only for chunks it has been sent (its sent-set). Bumped because three packet shapes changed. See §4.1 "As built".
- **v70** (2026-10-07, MP-D2b): **Joiners act on the server's mobs.** Appended, no existing shape changed: `PacketType::EntityAttack = 58` and `EntityInteract = 59` (C→S: a swing, or a one-shot right-click — `InteractKind` feed, tame, shear, milk, Lead on, Lead off, sit toggle — on the entity named by its `ProtocolId`, or `LeadToPost { post }`, a Lead on a fence post; the held item is the client's word), `InteractOutcome = 60` (S→C, to the asker: accepted, items to take from the hand, a note code — 17 `NotOnThisServer` where the server doesn't simulate breeding, Leads or pets) and `KillEvent = 61` (S→C, to the killer alone: species, why it was credited — `kill_reason::LAST_HIT` / `NEAREST` — position, flags); `PlayerEventType::DiedOf { cause: WireDamageCause }` (sent instead of `Died`: the death screen's real cause), `ArmourWorn { hits }` (server-landed hits, keg blasts included, wear the joiner's armour) and `Bred { offspring }` (a baby born to an animal this joiner fed); `entity_flags::TETHERED = 16`. A joiner's kill or breed credits that joiner and never a host's player, nor a later joiner given its slot. Bumped because a v69 peer can't decode the new variants. See §4.2d.
- **v71** (2026-10-07, Phase B2b): **Touched columns.** A joiner whose terrain generator matches the host's is pushed only the columns that differ from generation; for every other column within its push radius the server sends `PacketType::ColumnLocal = 4` (`ColumnLocalPacket { cx, cz, hash }`, 13 bytes; `hash` = `chunk_verdict::column_hash` of the column as generation makes it, cached with its `Untouched` verdict, so also the server's live column) in the same ordered, numbered chunk stream (it counts towards `chunk_ack`), and the joiner generates that column itself and checks the hash. `JoinAcceptPacket` gains trailing `chunk_note_radius: u8`: the server's push limit when it sends notes, `0` when it pushes everything (`--chunk-sync all`, another generator, an owning `--no-lend` host). `InputPacket` gains trailing `column_mismatch: Option<ColumnMismatch { cx, cz, server_hash, client_hash }>`, a sticky "push me everything" switch (ignored from a joiner the server never sent a note). `--chunk-sync touched` is now the default. Bumped because packet shapes and a packet type were added. See §4.1 "Touched columns".
- **v72** (2026-10-07, C1): **The server yields a joiner's breaks.** `InputPacket` gains trailing `mined: Vec<MinedBlock>` (`MinedBlock { x, y, z: i32, tool: WireItem }`, at most `MAX_MINED_PER_INPUT = 16` read; appended after B2b's `column_mismatch`): the cells the client's survival break arm mined since its previous input, each with the tool it mined with. The server computes the drop by the client's own rules (`break_drops`: crop harvest, tool-tier mine drop + bonus, Satori on the world's Proof-of-Play secret) and grants it by `InventoryGrant`; a joined client no longer grants itself break drops. The server also keeps a shadow of each joiner's inventory with a log-only possession check on placements. Packet shape CHANGED, hence the bump. See §4.2e.
- **A client's packets past the per-tick budget wait; they are never dropped (2026-10-07, FU1, NO wire change — still v72).** The server used to read 10 of a client's packets a tick and discard the rest, so the swing or right-click a client made while catching up after a frame hitch (ten inputs a frame, then the action) was lost unanswered. Packets past the budget now wait in a per-client inbound queue for the next tick, in arrival order; only a client past the queue's hard bound (1024 packets or 8 MiB) is disconnected, with a reason. See §11.2a.
- **v73** (2026-10-07, C2a): **A joiner's hunger, eating and sleep are the server's.** Appended: `PacketType::ItemAction = 62` (C→S, `ItemActionPacket { seq, action: ItemAction }`, `ItemAction` = `Eat { hotbar_slot, held_kind, held_id, held_full }` | `Sleep { bed: [i32; 3] }`, append only — C2b adds `Craft` and `Drop`) and `ItemActionOutcome = 63` (S→C, to the asker: `{ seq, accepted, consume_held, note }`); `StateUpdatePacket` gains trailing `own_hunger: u8` (per client, like `last_acked_input`: the addressed joiner's hunger as the server holds it). The server runs every joiner's metabolism (the client's `PlayerCombat::tick_metabolism`, starvation floor from its own difficulty; Hard starvation is a server death, `DiedOf { Starvation }`); a joined client runs none of its own and eats and sleeps by request; `InputPacket.health_delta` counts **losses only** (a reported heal is zero; `MAX_REPORTED_HEAL_PER_INPUT` is gone). A joiner's sleep sets its server spawn point and heals it but never skips the night. Also (no wire change): a request's item claim ends when the server acknowledges the input sent after it, not after FU1's 10 s (FU verify N4). See §4.2f, §5.3.2.
- **The FU1 verify fixes (2026-10-07, FU3, NO wire change — still v73).** The inbound queue's hard bound is bytes only (8 MiB, each packet charged 64 bytes more): FU1's 1,024-packet bound disconnected every joiner after an honest host stall of about 51 s, because each joiner's bridge thread keeps queueing while the host's game thread is stopped. A client with more than 40 packets waiting is read 64 a tick (catch-up); entity requests and device interactions past their per-kind budgets wait instead of being skipped. Block edits past the 4-a-tick budget wait in a per-client edit queue (with their input's tags and hand) instead of being refused, up to a hard cap of 16,384. The server derives a joiner's campfire smoke itself (`campfire::on_block_edit`), so a campfire action is one edit, and a joiner runs no campfire sweep. A closed connection's slot is freed only after a fill that began after the close. A refused milk or shear skips every later mob arm of that click (it untied a leashed cow), and `entity_flags::PRODUCT_NOT_READY` (bit 32; 0 = ready or unknown, so no bump) lets a joiner's bucket or shears click on an animal that isn't ready go to the block. See §11.2a, §4.1, §4.2d.
- **v74** (2026-10-07, C2b): **A joiner's crafting and Q-drops are mirrored on the server.** `ItemAction` appends `Craft { grid: [(u8, u16); 9], table: Option<[i32; 3]> }` (= 2: the grid as it stood before the craft, row-major `item_to_ref` pairs; the crafting table the 3×3 grid was opened from) and `Drop { hotbar_slot, held_kind, held_id, held_full }` (= 3, `Eat`'s held claim). Both are fire-and-forget: `ItemActionPacket.seq` still moves on, no outcome is sent, no new `PacketType`. The server mirrors a craft on its shadow of the joiner's inventory (`item_actions::judge_craft`: a known recipe from blocks and materials, a recipe bigger than 2×2 only at a crafting table in block reach; one of each input taken, owed; the output added) and spawns a Q-drop as a real ground item thrown from the joiner's server body (full fidelity from `held_full`), paced by a per-joiner token bucket (2, refilled one per `DROP_INTERVAL_TICKS` = 4; a drop it can't pay for waits in the inbound queue). (C2b first spilled a grant that didn't fit the shadow; the C2b-fix reversed it: the `InventoryGrant` carries the whole stack and the overflow is tallied, §4.2e.) On the client, a Q-drop or a craft click that would spend an item a request in flight claims does nothing, and an owed outcome is paid from the 36 slots, then the crafting grid, then the cursor. `ServerPlayer.crafting_ui` (a dead BRIDGE) is gone. See §4.2f, §4.2e, §4.2d.
- **v75** (2026-10-08, C3a-2a): **The server mirrors a joiner's inventory window, click for click.** Appended: `PacketType::WindowOp = 64` (C→S, `WindowOpPacket { op_seq: u32, op: WireWindowOp, digest: u32 }`; `WireWindowOp` = `Click(window::WindowClick)` | `OpenPlayer` | `OpenTable { cell: [i32; 3] }` | `SetAutoRefill { on: bool }`, append only), never answered. `window::WindowClick` (Slot = 0 … Close = 10), `window::WindowSlot` and `crafting::CraftSlot` become wire data, append only; a drag's slot list over 45 doesn't decode. The client sends one op for every window transition it applies, with its window digest after it; the server applies the same `window::apply` to its copy of the joiner's window (36 slots, armour, cursor, craft grid, station) behind the client's edits, at most `MAX_WINDOW_OPS_PER_TICK` = 8 a tick (the rest wait), and tallies digest mismatches (log-only). `ItemAction::Craft` (= 2) is unused — the craft is the result click — and a v75 server ignores and tallies it. The server's owed payment searches its 36 slots, then its grid, then its cursor (the client's search); a server-landed hit wears its copy of the armour; an accepted swing wears the weapon where it now is (`joiner_actions::where_now`, shared). See §4.2g.
- **v76** (2026-10-08, C3a-fix-1): **A joiner's window stays in lockstep: ordered server window events, one ordered send path, per-edit hands.** The server numbers every change it makes to a joiner's window — a grant (a pickup's too), an accepted request's owed take (an eat, a D2b interaction), an armour-wear hit, a swing's weapon wear — as a window event (1, 2, 3… per connection), queues it and applies it to its copy only once the client reports it applied it too, so both sides apply it at the same point among the client's ops and edits (the content is the server's; only the order follows the client; no replay). Appended, in this order: `InventoryGrantPacket`, `InteractOutcomePacket`, `ItemActionOutcomePacket` and `PlayerEventPacket` gain trailing `window_event: u32` (0 = changes nothing; on `PlayerEvent` only `ArmourWorn` sets it); `InputPacket` gains trailing `events_applied: u32` then `edit_hands: Vec<(u8 slot, u8 held_kind, u16 held_id)>` (parallel to `block_changes`); `WindowOpPacket`, `ItemActionPacket` and `EntityInteractPacket` gain trailing `events_applied: u32`; `EntityAttackPacket` gains trailing `hotbar_slot: u8` then `events_applied: u32`; `ItemAction` appends `GrantUnfit { event: u32, count: u8 }` (= 4, fire-and-forget). `window::digest` now covers the session locks and the station. The client applies a grant's unfit part nowhere: it reports it (`GrantUnfit`) and the server spawns it as a real ground item at the joiner's feet. Pinned by `protocol::tests` (`input_packet_trailing_fields_are_in_append_order`, `joiner_action_packets_round_trip`, `item_action_packets_round_trip`, `window_op_packets_round_trip`, `respawn_request_and_life_events_round_trip`, `inventory_grant_roundtrip`). See §4.2g.
- **v77** (2026-10-08, C3b-1): **Shared chests, dispensers and furnaces for joiners.** `WireWindowOp` appends `OpenContainer { cell: [i32; 3] }` (= 4) and `Container(container_window::ContainerClick)` (= 5; `ContainerClick` = `Withdraw { slot, all }` 0, `Deposit { slot, all }` 1, `Sort` 2, `DumpMatching` 3, `Restock` 4, `TakeAll` 5, `Furnace { kind: furnace::SlotKind, mode: furnace::ClickMode, from }` 6 (`from` was the held hotbar slot, `hotbar`, until pt1124: now any inventory slot or `TAKE_BACK` = 255, same shape), append only; `SlotKind` Input/Fuel/Output = 0/1/2, `ClickMode` Single/Stack = 0/1). `WindowOpPacket` appends, after v76's `events_applied`, `touched: Vec<WireWindowSlot>` (≤ 122: the slots a container op changed on the client) then `claims: Vec<(WireWindowSlot, WireSlot)>` (≤ 122: the client's values before a container op of the player slots it acts on); both empty for every other op. Appended S→C: `ContainerOpened = 65` (`{ cell, kind: container_window::ContainerKind, slots: Vec<WireSlot> (≤ 72), furnace: Option<FurnaceView>, refused: Option<OpenRefusal> }`; `ContainerKind` = `Chest { tier }` 0, `Dispenser` 1, `Dropper` 2, `Furnace` 3; `OpenRefusal` = `OutOfReach` 0, `Protected` 1, `NotAContainer` 2, `NotInWorld` 3) and `WindowSlotSet = 66` (`{ op_seq_applied: u32, reason: u8 (Correction 0 | Changed 1), sets: Vec<(WireWindowSlot, WireSlot)> (≤ 122), furnace: Option<FurnaceView>, window_event: u32 }`; `WireWindowSlot` = `Inv(u8)` 0, `Armour(u8)` 1, `Cursor` 2, `Grid(u8, u8)` 3, `Container(u8)` 4; `window_event` ≠ 0 when the set changes player slots: a numbered window event, as v76's carriers). `WireSlot` = `Option<WireStack { item_kind, item_id, count, full_item: WireItem }>`; `item_kind::PLAN = 4` is reserved for a Plan placeholder. A container op's window digest covers the container. A player-slot correction is the op re-run over the client's claimed slots and the real container, never the server's drifted copy. Pinned by `protocol::tests` (`window_op_packets_round_trip`, `container_packets_round_trip`). See §4.2g.
- **v78** (2026-10-08, C3b-fix-a): **Container corrections that conserve items across container ops.** Every container view the server sends a joiner is a numbered window event: `ContainerOpenedPacket` appends `window_event: u32` (0 for a refusal), and every `WindowSlotSetPacket`, a push too, is numbered. A set names container slots only; a correction's player part is an item delta, appended after `window_event`: `take: Vec<(u8 hint, WireStack)>` (≤ 122: take `count` of the item, from inventory slot `hint` first, then wherever it is) and `give: Vec<WireStack>` (≤ 122: each added; the part that doesn't fit comes back as `ItemAction::GrantUnfit` naming the event, one report per give, in order). `WindowOpPacket` appends, after `claims`, `client_ok: bool` (the client's own `ClickResult::ok()`). Pinned by `protocol::tests` (`window_op_packets_round_trip`, `container_packets_round_trip`). See §4.2g "Shared containers". C3b-fix-c (no wire change and no protocol bump: it landed on v79, before any v78 or v79 build shipped): a correction's take also searches the armour slots and every owed take prefers an exact match (durability included) — since C3b-fix-e (landed on v80 with no wire change and no protocol bump, before any v80 build shipped), in every place it looks before one of its kind in any — a LOCKSTEP rule client and server share (`joiner_actions::take_owed_search`), so a build from before either change must not meet one from after it; the conservation invariant holds for container ops, not for a phantom spent another way inside the round trip (§4.2g).
- **v79** (2026-10-08, C3b-2): **Composters, drying racks, campfires, item frames and bee hives for joiners.** `ItemAction` appends `UseBlock { cell: [i32; 3], hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem }` (= 5; `Eat`'s held claim): a right-click on one of the five blocks, applied by the server to its REAL block entity by the shared rule (`block_use`) and answered with an `ItemActionOutcome`, which appends `wear_held: bool` after `window_event` (shears on a hive wear instead of being taken; the wear is the outcome's window event). `ItemNote` appends codes 9–18 (`OutOfReach`, `NotHere`, `NotThatBlock`, `NothingToTake`, `RackFull`, `NotReady`, `HiveEmpty`, `HiveNeedsTool`, `FireFull`, `InventoryFull` — the last single-player only). `StateUpdatePacket` appends `block_views: Vec<BlockEntityView { cell: [i32; 3], kind: BlockViewKind, view: BlockView }>` after `own_hunger` (`BlockViewKind` and `BlockView` append only: ItemFrame 0, Campfire 1, DryingRack 2, Composter 3, Hive 4): what joiners are shown of those blocks, reliable and in line with the chunk pushes, sent whenever a view changes (whoever changed it) and after each push of its chunk. No new `PacketType`. Pinned by `protocol::tests` (`item_action_packets_round_trip`, `block_entity_views_round_trip`, `state_update_trailing_fields_are_in_append_order`). See §4.2f "Block uses".
- **v80** (2026-10-08, C3c-1): **A joiner's block-edit uses are mirrored.** `InputPacket` appends, after v76's `edit_hands`, `use_tags: Vec<UseTag>` (`UseTag { x, y, z: i32, kind: u8, slot: u8, used: WireSlot, tool: WireItem }`; `kind` is `use_edits::UseKind`, append-only: BucketFill 0, BucketEmpty 1, Sow 2, PlantPapyrus 3, GrowGrass 4, GrowCrop 5, Salt 6, Erase 7, TapRubber 8, Till 9, DoorUpper 10): the uses among the input's edits, each with the hand BEFORE the use (its hotbar slot, one of what it consumed, the tool it wore). A use tag pairs with the LAST edit of its cell in its input, and counts with `mined` against one per-input limit (`MAX_MINED_PER_INPUT` = 16 in all; the server reads `mined` first, then use tags up to it). The server runs the use's rule on its copy of the joiner's inventory (log-only; `PossessionTally::use_mirrored` / `use_mismatch`). A door's top half now travels as its own edit (`DoorUpper`). Pinned by `protocol::tests` (`input_packet_trailing_fields_are_in_append_order`, `input_packet_roundtrip`) and `use_edits::tests::use_kind_wire_bytes_are_pinned`. See §4.2e "Block-edit uses".
- **v81** (2026-10-08, C3c-2): **A joiner's bow, slingshot, cart placement, fishing and campfire lighting run on the server.** `ItemAction` appends `Shoot { weapon: ShotWeapon, hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem, yaw: f32, pitch: f32, charge: u16 }` (= 6; `ShotWeapon` append-only: Bow 0, Slingshot 1), `PlaceCart { cell: [i32; 3], hotbar_slot, held_kind, held_id, held_full }` (= 7), `Cast { hotbar_slot, held_kind, held_id, held_full }` (= 8) and `Reel { hotbar_slot, held_kind, held_id, held_full }` (= 9). `ItemActionOutcome` appends `bite_after: u16` after `wear_held` (an accepted cast's wait for the server's bite; 0 otherwise). Lighting an unlit campfire (a stick's friction, flint and steel, the Magnesium Firestarter) is a campfire `UseBlock`, run by the lighting rule (`block_use::light_block`). `ItemNote` appends codes 19–26 (`NoAmmo`, `CartHere`, `NoWater`, `NothingBit`, `NoLine`, `NeedsFuel`, `FrictionNeedsFuel`, `NotDryEnough`). No new `PacketType`. Pinned by `protocol::tests::item_action_packets_round_trip` and `item_actions::tests::notes_round_trip_and_unknown_codes_read_as_nothing`. See §4.2f "Use requests".
- **v82** (2026-10-08, C3c-1-fix): **A use's overflow is the client's, and a refused use is undone.** `UseTag` appends `unfit: u8` after `tool`: how many of the use's product the client's bag could NOT take (its `add_item` leftover, 0 or 1; 0 for a use that makes nothing). The server spawns exactly that as a real ground item at the joiner (one its copy can't corroborate is believed, charged to the joiner's believed bound) and its copy adds the rest; what of that doesn't fit the copy is only counted. `StateUpdatePacket` appends `refused_uses: Vec<RefusedUse>` after `block_views` (`RefusedUse { x, y, z: i32, kind: u8, note: u8 }`; `kind` the `UseKind`, `note` an existing `ItemNote` code: `OutOfReach` for reach, `NotHere` for the play mode, a plot, an economy block or bedrock, `None` otherwise; no new code): each use-tagged edit the server refused, once, per client, in line after the tick's block changes (its send-back among them), never in the repeated template. The joined client undoes the use from its OWN record of it. No new `PacketType`. Pinned by `protocol::tests` (`input_packet_trailing_fields_are_in_append_order`, `state_update_trailing_fields_are_in_append_order`). See §4.2e "Block-edit uses".
- **v83** (2026-10-08, C3c-3a): **A joiner's Plans are tracked by marker.** `WireItem` appends `Plan { marker: [u8; 32], developed: bool }` (= 3): a Plan by reference, never its body — `marker` is `plan::marker`, SHA-256 of the bincode of the WHOLE `PlanData` (develop state, kind, derivation chain and authored-in included, unlike `plan::content_hash`). It is a Plan's `full_item` wherever a Plan is encoded (`inventory::item_to_wire_full`: a `WireStack` of `item_kind::PLAN` id 0, a use tag's `used`; since C3c-3-fix a request's held claim is never read as a Plan); `inventory::item_from_wire_full` decodes it to nothing (no body), so a host's Plan in a shared container, on the ground or in a frame shows exactly as before. `ItemAction` appends `PlanMinted { source: u8, x, y, z: i32, face: u8, hotbar_slot: u8, spent: WireSlot, plan: WireItem }` (= 10; `plan_mint::MintSource` append-only: CaptureCommit 0, CaptureArt 1): a Plan the joined client minted in its own window, never answered. `use_edits::UseKind` appends `HangPrint` (= 11): a developed Plan hung as a cyanotype print, its tag's `used` the Plan. The server holds a joiner's Plan as a marker placeholder (`plan::PlanData::marker_placeholder`, its `marker` a `#[serde(skip)]` field, so no saved or wire encoding of a `PlanData` changes) and takes it by marker; log-only (`PossessionTally::plan_minted` / `plan_mismatch`). No new `PacketType`. Pinned by `protocol::tests` (`item_action_packets_round_trip`, `wire_item_roundtrips_every_variant`), `use_edits::tests::use_kind_wire_bytes_are_pinned` and `plan_mint::tests::mint_source_wire_bytes_are_pinned`. See §4.2e "Block-edit uses" and §4.2f "Plans".
- **v84** (2026-10-09, C3c-3b): **Face attachments live in the server's world.** `ItemAction` appends `Attach { x, y, z: i32, face: u8, hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem }` (= 11: paint the wallpaper, or lay the blank Blueprint Paper, in hand on a face; the held claim is `UseBlock`'s, verbatim) and `Detach { x, y, z: i32, face: u8 }` (= 12: peel it), both answered with an `ItemActionOutcome`. `StateUpdatePacket` appends `attachment_changes: Vec<AttachmentChange>` after `refused_uses` (`AttachmentChange { x, y, z: i32, face: u8, att: Option<PushedAttachment> }`: a face as it now stands, `None` = bare): every attachment change in a chunk the client holds, whoever made it, reliable and in line with the block changes. New `item_actions::ItemNote` codes `FaceCovered` (27) and `NotAFloor` (28). No new `PacketType`. Pinned by `protocol::tests` (`item_action_packets_round_trip`, `state_update_trailing_fields_are_in_append_order`). See §4.2f "Face attachments".
- **v85** (2026-10-09, D2c-1): **Riding runs on the server.** `InteractKind::Mount` (= 8), `entity_flags::RIDDEN` (= 64), `player_flags::SEATED` (= 8), and appended `StateUpdatePacket.own_riding: Option<u32>` (the mount's ProtocolId). See §4.2h.
- **v86** (2026-10-09, death): server-owned joiner graves, `InventorySync` (tag 67, numbered whole player window), `ItemAction::OpenGrave` (= 13) and `PlayerEventType::GraveAt` (= 7). Joined clients create no private graves or fresh kits; the server supplies the deterministic fresh kit and death window. Requests and window ops remain refused through death replacement acknowledgement, including after respawn.
- **v87** (2026-10-09, Sidecar): `ItemAction::CreativeGive { item: WireStack }` (= 14), server-authorised private creative grants and per-npub joiner window restoration. No Plan body crosses the wire. See §4.2i.
- **v88** (2026-10-09, OC — the obligation carrier): `InventorySyncPacket` appends `owed: Vec<(WireStack, u32)>` after `slots`: the correction debt the whole-window replacement carries. A joiner's unpaid correction debt now survives a reconnect on both copies (the joiner save's v2 record carries it), and a death's replacement carries none. See §4.2i "Obligation carrier".
- **v89** (2026-10-13, C3d partial delivery accepted locally at `c280f41f`; no push): typed `Action` (68), exact `ActionReceipt` (69), session-scoped `Recovery` (70), and applied-result metadata `AppliedActionAck` (71). JoinAccept appends fixed inventory mode, random128-bit action namespace and life. Describe is counted Begin/pages/End with at most2048 cells per page and8192 overall. Receipts/fences enter the real world FIFO and wait behind carried chunks; socket receipt and movement ACK retire no action. Mirror remains default. Typed authoritative admission is wired for the supported classes documented in `Action` below. Strict is **PARTIAL / PARKED**, internally selectable only; the operator flag remains unexposed and there is no default flip. Remaining unsupported mutations fail closed before their effects. Canonical recovery installation, durable-body release and exact suffix replay remain pending; this acceptance does not complete Strict. Run 11 (2026-10-11) appends `old: (u16, u8)` (block id, meta: the cell as the client saw it) to `ActionIntent::Edit`, after `use_tag`. Run 5 (2026-10-10) appends `ActionFate::Superseded` (= 4, after `Accepted` 0, `Refused` 1, `NormalisedAcceptedNoop` 2, `CancelledNoop` 3) and `OpenRefusal::TooLarge` (= 4); pinned by `action_wire::tests::c3d_wire_fate_tags_append_superseded_last` and `protocol::tests`.
- **v94** (2026-10-24, building variants): **New block ids 320..=372.** Wood and stone slabs, stairs, doors, trapdoors, fence gates and walls take the ids after `WINDMILL_TURNING`. No packet shape changed. A client without them resolves the ids to `AIR` (the registry fallback): it draws voids, predicts walks through the shapes and drops the block items from its inventory window, so the bump refuses stale clients cleanly, as every earlier block-id batch did (v8, v10-v12, v16, v24, v28-v30). Versions v90-v93 (handover, combined packs, quest foundation, Fray) are logged only in the `PROTOCOL_VERSION` comment in `game/engine/src/protocol.rs`.
- **v95** (2026-10-23, terrain T1): the world is 256 blocks tall (a pushed column is 16 chunks) and records its terrain generator. `JoinAcceptPacket` appends `generator: u32`; `JoinRequestPacket` appends `generator_fingerprints: Vec<GeneratorFingerprint>`.
- **v96** (D2c-3 ordered park): two append-only fixed handover `Frame` variants, FreezeFence (13) and Parked (14). See "Wire 96 ordered park" below.
- **v97** (2026-11-08, living world S3): **New block ids 373..=375** (Feast Table, Feast Marker, Commons Stone) and two `ItemNote` codes, `NeedsGuests` (29) and `NothingToShare` (30). No packet shape changed. A client without them resolves the ids to `AIR` and would draw voids where a table or marker stands, so the bump refuses it at join. A Feast Marker's guest count rides `BlockChange.meta` (and the chunk push's `block_meta` rows for a late joiner). A joiner's feast is the ordinary `ItemAction::UseBlock` on a Feast Table, answered by the server, which gathers the guests from its present players (a lent host's own seats included) and its villagers, spawns each player guest's share as a ground item, turns the table into a marker and broadcasts the change; the pay is the whole stack in hand, believed within the existing believed-pay bound. Placing a Commons Stone over a Plot, or a Plot Marker over a Commons, is refused by `validate_block_edit` (`EditRefusal::Claimed`). See `docs/superpowers/specs/2026-11-08-living-world-tier1.md` §3, §4.
- **v97, appended (2026-11-09, living world Tier 2 S1; no bump)**: two more `ItemNote` codes, `NeedsFood` (31: a Feast Table used with a stack that is not food or holds fewer than four) and `FeastedToday` (32: the table's column has already feasted this world day). No packet shape changed. An older client reads an unknown note as nothing, so a refused feast is silent there; the feast itself is the server's decision either way. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §9.
- **v97, appended (2026-11-09, living world Tier 2 S2; no bump, no packet change)**: block authorship is authority-side and never on the wire. A joiner's edit is judged in `validate_block_edit`: inside a Commons footprint, changing a cell whose recorded author is someone else is refused with the host-internal `EditRefusal::SomeoneElsesBuild` (creative bypasses; an unrecorded author is free), and the authoritative block is sent back as for `ForeignPlot`, so the joiner learns the block but never who built it. A placement by a verified joiner is recorded under its npub in `apply_edit_world` (a guest's stays anonymous). `BlockChange` still carries no placed flag and no author, and the chunk push is unchanged. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §2.
- **v97/v98/v99, appended (2026-11-09, living world Tier 2 S5; no bump, no packet change)**: a verified joiner's Plot Marker is a claim on the authority. `validate_block_edit` refuses one whose footprint would overlap another owner's Plot (`EditRefusal::ForeignPlot`; a Commons overlap is `Claimed`, as before), in any play mode, and sends the authoritative block back; `apply_edit_world` registers an accepted one as `PlotData { owner: PlotOwner::Npub(npub), .. }` through `plot::register_claim`, and breaking the marker releases it. A guest's marker claims nothing. A Plot whose owner has been away 60 real days is passed on by `succession::phase` on the authority's tick, and the stone it writes rides `pending_block_changes` like any change; when each owner was last seen never leaves the machine. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §5.
- **v103 (2026-11-26, 0.2.43, pt1124): the Spyglass.** (1) `ToolType::Spyglass` is wire tool byte **13** (`inventory::tool_type_to_wire`, append-only; no new `item_kind`, no block id, so the save layout is unchanged: saves store the tool enum's variant index, appended last). (2) `InputPacket` appends `spyglass_raised: bool` after `shield_raised`, the last field: the player is looking through a spyglass (a held use button whose raise lifts a spyglass, or the Zoom key with one in either hand; Spec 05 §3.4b). Client-asserted, and checked before it shows: the server latches it (`ServerPlayer::sighting_latch`, hashed in `sim_digest`; the latch is left out of the authority checkpoint like `shield_latch`, but a queued input's look is kept, bit 11 of the input flag mask, no layout change) and builds the queued input's intent with it (`PlayerIntent::from_input_packet` sets `sighting`), so a joiner's server body walks at sneak speed with no sprint exactly as its client predicted; it never protects, and the same input's `last_acting` does not count the held use as a swing. (3) The relayed pose is **`PlayerState.flags` bit 0x20, `player_flags::SIGHTING`** (no layout change). `collect_player_state` sets the ONE pose `ServerPlayer::raised_pose` resolves (Spec 05 §3.4b): a look only with a spyglass in the selected slot or the off-hand of the server's copy, a guard only with a shield there, and when both claims hold the main hand's raise (`hands::raised_item`), so `SIGHTING` and `GUARDING` are never both set and a shield under a look never protects. A host's own seat sets it from `PlayerSlot::sighting`; peers draw the raised spyglass from it and the held `HeldWire::tool_type`, so no BRIDGE is needed for the pose. The zoom and the lens are the client's own. A v102 peer cannot decode tool byte 13 in an item or on the avatar wire, nor the appended input field, so mixed 102/103 sessions are refused at join (`JoinReject` with `protocol_mismatch_reason(102)`). Pinned by `test_integration::join_world::a_protocol_102_client_is_refused_cleanly`, `protocol::tests::the_input_packet_appends_spyglass_raised_and_the_look_is_a_flags_bit`, `input_packet_trailing_fields_are_in_append_order` and `the_held_item_wire_round_trips_the_tool_type_for_every_tool_type`.
- **v102 (2026-11-25, 0.2.42): meanings change, no packet shape changes.** (1) A furnace click's source is any inventory slot (0..36, hotbar and bag) or `furnace::TAKE_BACK` (255: take the Input or Fuel stack back; an Output click ignores the source); v101 accepted only a hotbar source and took Input or Fuel back when the selected hotbar slot was empty. (2) Block id 385 is Cobbled Deepslate, and 381..=384 are reserved in the registry: never placed, and never decoded as an item for a grant, a Creative give or a container claim (`inventory::item_from_ref`, under `stack_from_wire`). (3) `item_kind::ARMOUR` (= 5) is the avatar wire's held kind for an armour piece (presentation only). A v101 peer decodes every packet of v102 but would predict a different furnace move (the server's correction rebuilds the prediction with its own rule, so it would compute no correction and an item could be duplicated or lost), would fall through a Cobbled Deepslate floor and discard a granted one, and a v101 server reads kind 5 as `Hand::Other` in the possession fallback. Mixed 101/102 sessions are therefore refused at join, in both directions (the server compares `JoinRequest.protocol_version` for equality and answers `JoinReject` with `protocol_mismatch_reason(101)`; an online offer is refused by `online_host` the same way). Pinned by `test_integration::join_world::a_protocol_101_client_is_refused_cleanly`.
- **Tier 3 dev v102 (2026-11-16, living world Tier 3 S1, the Places slice): `WorldRules.pace`.** `WorldRules` (carried by `JoinAcceptPacket.world_rules`, v65) appends a last field `pace: u8`: the world's pace, 0 none (no turn), 1 Sprint, 2 Steady, 3 Saga (Tier 3 spec §2). The shape of `JoinAccept` changed, so a v101 peer cannot decode it and the bump refuses it at join. This is **S1's one bump**: packet 80 `PlaceState` (step 5a, below) and packet 82 `HearthView` (step 5b, below) are both in this version, and no later S1 step moved the number. **Block 381, the Hearth, is part of it** (step 3): an older peer would read the id as AIR. A joiner's Hearth edits are judged by the authority through `HostedServer::validate_block_edit` (`places_edit::judge`, the one function a local seat's placement and break arms ask too): placing one is a restore, a village's hearth or a founding, refused with the existing `EditRefusal::Claimed` for land and capacity ("This land is claimed.", "This place has a hearth.", "This world can't hold another place.") and with the appended, host-internal `EditRefusal::NotOfThisPlace` for a joiner with no verified key; breaking the Hearth a standing Place names follows the break rule (`EditRefusal::NotOfThisPlace`); a `FIRE` edit over any Hearth is `EditRefusal::Protected`. Nothing is added to the wire: a refused edit is sent back as any is (Mirror: the block; Strict: its stale refusal and window correction). `WorldRules::from_meta` reads it from the world's meta and `WorldRules::apply_to_meta` writes it into a joined client's local copy of the meta (a joined client decides nothing with it; it only predicts); `GameServer::world_rules` reads the live world's. `WorldRules::default` sets `pace: 0` explicitly. **A pace above 3 refuses the join as malformed** (`remote_client::join_pace_refusal`, "The host sent a malformed world description, so we didn't join. Try another game."), as a `world_meta.json` with one is refused as a world from a newer build (`WorldMeta::runnable`). Nothing on the wire can change a world's pace after it is made: `JoinAccept` is the only carrier. Pinned by `test_integration::pace_lint` (`an_unknown_pace_is_refused`, `no_command_can_write_the_pace`, `only_the_named_paths_write_the_pace`) and `protocol::tests::world_rules_round_trip_through_a_world_meta`. **Packet 80, `PlaceState` (tag 80, step 5a)**, server to client only. Payload `PlaceStatePacket { seq: u32, full: bool, places: Vec<PlaceView>, gone: Vec<PlaceGone> }`, at most 64 of each list per packet (a client reads no more). `PlaceView` was 24 bincode bytes then and is 29 since v105, which appends `asks` and `closed_asks` (the 24 bytes are `cx`, `cz`, `incarnation` 4 each, `hearth_y: i16` (`i16::MIN` for a Place with no Hearth), then `stage`, `village` (a village Place, not a Hearth-founded one), `alive`, `plentiful` (bit per rung, Food 1 to Air 16), `free` (Wood 1, Stone 2, Iron 4), `safe`, `fed`, `turning` (the lowest Turning rung, or 255), `step` (0 to 3, from `places::state::step_of`, 0 unless Turning) and `you_are_member`, one byte each); it names nobody, holds no key and no progress value, and a test destructures it exhaustively and pinned the 24 (it now pins the 29, see v105). `PlaceGone` is `cx`, `cz`, `incarnation`. The authority (`places_wire::PlaceSent::plan`, called from `HostedServer::tick` once per remote joiner after its outbox drains, so it runs once on a lending host, `--solo-hosted` and a dedicated server alike) tells a joiner the Places with at least one of their 81 columns among the columns it has been pushed (`ClientChunkPush::sent_columns`): the first packet of every connection is the one full snapshot (`full: true`, the rest `full: false`, 64 views each, consecutive `seq`), sent once the joiner holds a column; after it changed-only on the Places step's 20-tick beat, a change to `step` or `turning` alone at most once per 200 ticks per key; a told key whose Place is removed, forgotten or out of interest gets one `gone` under the incarnation it was told under. `seq` is per connection (1 for the first packet) and never reset. The client keeps what it is told in `places_client::RemotePlaces<PlaceView>` on its `RemoteClient` (the incarnation and `seq` per key, tombstones, the `floor`, held packets while it waits for the snapshot), by the rule of Tier 3 spec §11.3, and goes with the connection; `places_client::boons_at` / `safe_at` answer from it. A host's own seat reads the table itself and is sent none. A joined client predicts T §3.1's Hearth placement order from what it was told, before it takes an item (`places_client::hearth_placement_refusal`: a village that has a hearth, a Hearth-founded Place or an overlapped footprint refuses; open land refuses a joiner whose `JoinRequest` carried no `auth_event`); the authority's judgement and refusal (`EditRefusal::Claimed` / `NotOfThisPlace`) are unchanged. Pinned by `places_wire::tests` and `test_integration::places_state_joined`. **Packet 82, `HearthView` (tag 82, step 5b)**, both ways: the private Hearth window, outside the typed action queue (served on arrival in both inventory modes, like a chat line). Client to server `HearthRequest { hearth: [i32; 3], op: Open | Refresh | Close, incarnation: u64 }` with the incarnation allocated by the client per view (1 for the first `Open` of a connection); server to client `HearthReply { hearth, incarnation, view: Option<HearthViewBody> }`, `None` meaning closed, sent to the player who opened it and to nobody else. The body (`stage`, `alive`, `quiet_line`, five `(state, step)` materials, `asks`, `free`, the roll of at most 64 names with `more_members`, at most 16 guests each with a `GuestToken` (`Seat { seat }` or `Joiner { slot, generation }`), `you_are_member`, `may_welcome`) is about 3 KiB at its largest; every name is sanitised and at most 32 bytes. The server ignores a `Refresh` or `Close` that does not name the open view's Hearth and incarnation and an `Open` not above the highest taken, answers a `Refresh` at most once per 20 ticks, pushes a changed body at most once per 20 ticks, and sends `None` once when the view can no longer stand (out of reach, a dead body, the Hearth gone, no standing Place naming it); the client drops a reply that is not for its open view. Local seats build the same body with no packet (`places::standing::view_body`). Pinned by `hearth_wire::tests` and `test_integration::hearth_view_joined`.
- **Tier 3 dev v105 (2026-11-23, living world Tier 3 S5, the Bloomery and the Village stage): `PlaceView.asks` and `PlaceView.closed_asks`.** Packet 80's `PlaceView` appends `asks: [u8; 3]` (the Place's current asks as its last recount set them, ask ids, 0 an empty slot) and `closed_asks: u16` (bit N set while ask N, shown at the previous recount, is closed, until the next recount; session-only, never saved), so a view is 29 bincode bytes (pinned by `places_wire::tests::a_place_view_destructures_exhaustively_and_is_29_bytes`). `PlaceSent::plan` already sends any view difference on the next beat, so an ask-only change and the expiry of a tick reach a joiner on the next 20-tick beat with no new rule, and the first snapshot carries the ticks of the current recount. `ItemAction` is unchanged. A v104 peer cannot decode the longer view, so the bump refuses it at join.
- **Tier 3 dev v104 (2026-11-19, living world Tier 3 S3, the free claim, C5): `InputPacket.edit_free`.** `InputPacket` appends a last field `edit_free: Vec<bool>` after `shield_raised` (from v107, after main's `spyglass_raised`), index-aligned to `block_changes`: the client's claim that a placement was predicted free (Tier 3 spec §11.3). The server reads a claim only for a placement (an edit that is no break and no use) and decides itself: claimed free where the cell is free, it is free (nothing taken from the copy, the free bit set, no Built deed); claimed free where it is not, the edit is refused with the host-internal `EditRefusal::NotFree` and the real block sent back, never converted to paid; claimed paid, it is paid even where the cell is free. The claim for a break or a use is `false`, and a `true` on one is ignored. A list whose length differs from `block_changes` is malformed: every edit of the input is refused, with its use tags. A v103 peer cannot decode the longer input, so the bump refuses it at join. The Strict half of the claim rides this same version: `ActionIntent::Edit` and `ActionIntent::DoorPlace` append a last field `free: bool` (a positional bincode field, so a v103 action does not decode; actions and the journal are not saved across a restart). The server reads it only for a typed placement or door and decides once (a door once, from its bottom cell); claimed free where it is not free is refused through the existing Strict refusal path as a stale-world refusal (`refuse_strict_edit`, or `refuse_door` for the whole door), never converted to paid. Pinned by `action_wire::tests::c3d_wire_edit_layout_is_pinned` and `a_door_place_carries_its_free_claim_as_its_last_byte`. Pinned by `protocol::tests::input_packet_trailing_fields_are_in_append_order`.
  The high bit of a valid `EditHand` slot marks a Mirror hand placement. The authority uses the stamped hand to settle a paid placement whose destination changed in flight. The server sends the first accepted free placement only to its joiner as an appended `PlayerEventType::FreePlacement` carrying the block id.
- **Tier 3 dev v103 (2026-11-18, living world Tier 3 S2, the Welcome): `ItemAction::Hearth`.** `ItemAction` appends `Hearth { cell: [i32; 3], op: HearthOp }` (= 16, after `SiteBoard` = 15) and `HearthOp` (packet 82's request op) appends `Welcome { token: GuestToken }` (= 3, after `Open`, `Refresh`, `Close`); `ItemNote` appends `NoSuchGuest` (33). A member welcomes the present guest a `HearthViewBody.guests` row names: Mirror sends it as `ItemActionPacket` (62) and is answered by `ItemActionOutcome` (63); a Strict seat sends it as a typed `ActionIntent::Item` (`predicts_nothing`, served by `serve_strict_hearth`, a terminal `Accepted` or `Refused` row beside the same outcome, a replay getting the same terminal result). The authority decides everything (`places::standing::welcome`: standing on, a standing Place's Hearth at `cell`, the asker a member within the reach of a container open, the token in the guest list built now from the one guest rule, `places::standing::guests_of`) and refuses anything else with the one note `NoSuchGuest`, except that a Mirror member whose requests are blocked (dead, a death correction unacknowledged, or its window not yet initialised) is answered `NotNow` before the Welcome is judged, every other refusal being `NoSuchGuest` and the client showing the same note for both, shown in the Hearth window ("That traveller isn't here now."), never as a toast. A `HearthRequest` that carries `Welcome` is ignored: standing changes only by the typed action. A welcomed guest leaves the list, so every listed guest has a working button; no field of `HearthViewBody` changed. A v102 peer cannot decode the new variants, so the bump refuses it at join. This is **S2's one bump**. Pinned by `protocol::tests::item_action_packets_round_trip` and `test_integration::places_welcome`.
- **v106 (2026-11-26, main 0.2.42 merged into Tier 3): both sides, above both numbers.** Tier 3's dev v102 to v105 above were numbered on the journey-spec branch while main released its own v102 (0.2.42) with other meanings; no released build holds a Tier 3 number. The merged wire carries main's v102 meanings (furnace click source, block 385 Cobbled Deepslate, `item_kind::ARMOUR` = 5) and every Tier 3 addition (`WorldRules.pace`, packets 80 `PlaceState` and 82 `HearthView`, `ItemAction::Hearth`, `ItemNote::NoSuchGuest` = 33, `InputPacket.edit_free`, the 29-byte `PlaceView`). Blocks 381..=384 are Tier 3's real Hearth, Sawmill, Stone Mill and Bloomery, no longer reserved stand-ins (`block::is_reserved` is gone, so they decode as items again). A peer on main's v102 or on any Tier 3 dev version is refused at join (`protocol_mismatch_reason`).
- **v107 (2026-11-26, main 0.2.43 merged into Tier 3, 0.3.1): both sides, above both numbers.** Main released v103 (0.2.43, the Spyglass, above) while Tier 3 held v106 (0.3.0, a local tester build). The merged wire takes the next number above both: every v106 meaning plus main's v103 items (`ToolType::Spyglass` = tool byte 13, `InputPacket.spyglass_raised`, `player_flags::SIGHTING` = 0x20, the authority checkpoint's input flag bit 11). `InputPacket` keeps main's released order (`shield_raised`, then `spyglass_raised`), and Tier 3's `edit_free` follows them as the last field. No Tier 3 flag or checkpoint bit sat on 0x20 or bit 11, so nothing moved. The save format is unchanged (78): a 0.2.43 save (footer 73, a Spyglass stored as the tool enum's appended variant) loads. Main's v103 peer and Tier 3's v106 peer are refused at join with the readable reason.
- **v108 (2026-11-28, Tier 3 S11, the maker's mark key, T1 and T2).** A `PlanData` of version 2 (`plan::MARKED_PLAN_VERSION`) appends `mark: Option<MarkKey>` after `kind`, encoded only from that version (`plan_codec`), and a plaque row's last byte, once `builder_credit`'s `Option` tag, now also says whether a 32-byte mark key follows (0 none, 1 a credit, 2 a mark, 3 a credit then a mark). A version-1 Plan and an unmarked plaque row encode exactly as in v107. Every packet, pack and window that carries an `Item::Plan` body can hold a marked Plan, which a v107 peer cannot decode, so the bump refuses it at join. The save layout moves with it (revision 14, footer 79).
- **v109 (2026-11-29, Tier 3 S12a, the Gate).** One bump for the slice. Blocks 386 (`GATE_ARCH`) and 387 (`SIGNAL_LAMP`). Packet 83, `GateState`, server to client: per arch in the joiner's pushed columns, a cell, a lamp byte (`Dark`, `Lit`, `LitForYou`, per viewer: `LitForYou` goes only to the viewer whose verified persona the working arch names while it is a current Kin/Kith contact of the host) and a `has_line` bit, never a persona, runtime key or pet name; a full snapshot first, then changes, at most 64 arches a packet. `JoinRequestPacket` gains a trailing `via_gate: bool` (`serde(default)`): a Gate join is seated only when the verified rider is a current contact of the host and its working arch names the rider, else refused with one sentence, "There's no line from them to you.", before any slot, twin or sidecar change; a dedicated server or a `--no-lend` host refuses every one. Packet 84, `GateEntered`, server to client (the keystone cell): the joiner's cart entered the buffer of the working arch after a full run-up, sent to that rider only while the line names it. "Current" (S11b, S12a-04; G3a 2026-12-03) is the list the game loop last pushed narrowed to who the host's files count now (`HostedServer::current_line_contacts`: the book, the Signet blocks and the household's approvals, read at most once a tick and only when a lamp or a ride is judged), for the Gate join, packet 83's `LitForYou` and packet 84 alike: a revoke on disk not yet pushed takes effect at the next beat. The rendezvous Offer and Answer are unchanged. A v108 peer is refused at join. The save layout moves with it (revision 15, footer 83, field 68). Spec B §5 "As built (S12a)".
- **Tier 3 S8g-1 (2026-12-03, the Grappling Hook, local only): no wire of its own.** `ToolType::GrapplingHook` is tool wire byte **14** (`inventory::GRAPPLING_HOOK_WIRE`, append-only), riding S8a's v110 in the same unreleased build (named in v110's history entry in `protocol.rs`; a v109 peer could not rebuild a hook item). No `InputPacket` field: `PlayerIntent::from_input_packet` sets `grapple_fire` / `grapple_release` false, so no server body or joiner prediction holds a rope, and a joined client refuses to fire (Spec 05 §1.10). The online half (input bits, own-body echo, peer ropes, reach contract, checkpoint record) is S8g-2.
- **v112 (Tier 3 S8g-2, 2026-12-05, the grappling hook for joined seats; built as 111, renumbered at its merge above S6b-1's v111).** **Supported matrix:** Mirror joiners on lending hosts, dedicated servers and `--no-lend` hosts; Strict joiners on lending hosts and dedicated servers only. Strict on a `--no-lend` host is refused at selection and at admission, before any body exists (`HostedServer::select_inventory_mode`, `strict_unsupported_here`), and S8g-2 adds nothing for it; Strict has no operator flag and player text never names it. On a joined client only seat 0 has a server body, so a joined seat 1 and up keeps S8g-1's refusal.
  - **The wire.** `InputPacket` appends `grapple_fire: bool`, `grapple_release: bool` and `body_epoch: u32` (the last `own_body.epoch` the client heard; 0 before any). The edges belong to one movement step: `PlayerIntent::from_input_packet` maps them, the input queue carries them, and the client's replay record is the sent packet's own intent. They are not an `ItemAction`, so a Strict seat grapples through the movement input as it raises a shield. `StateUpdatePacket` appends `own_body: Option<OwnBody>` (per recipient, in every packet of the tick, about 40 bytes: `epoch`, `epoch_from`, `velocity`, `on_ground`, `flying`, `in_water`, `rope: Option<RopeWire { cell, face, length, taut }>`; no fall distance: the server lands a joiner's falls) and `player_ropes: Option<BoundedList<PeerRope { index, cell, face }, 256>>` (first packet of a tick only). `PlayerState` is unchanged, so cinematic replay v1 is unchanged.
  - **The echo.** `own_body` goes only to its owner (`None` for every other seat and for a host's own seats). The client reconciles against it (whole body: position, velocity, flags, rope); an echo whose body differs from the record at the acked input rebases and replays the inputs held after it; a gap after the ack adopts without replay; a missing base adopts once (a synthetic record).
  - **The epoch fence (server).** A death (once, `death_fenced`), a respawn (Hearth too), a seat, a dismount and an accepted sleep each move `body_epoch` and set `epoch_from` to one past the last input received; the rope is cut and every queued fire cleared. At intake a fire is kept only for the input's own `body_epoch` (`grapple::shot_for_body`): an older epoch is a body that has gone, a newer one a body the server never made. The client strips the fire of every held input authored for another body than the echo's, whatever its sequence, and replays the movement.
  - **The release fence (client).** Every let-go on joined seat 0 with a rope out (off-hand swap, the may-hold check, death, the `Respawned` cut, mount, sleep, world exit) sets `release_pending = Unsent`: while unsent, every reconcile result has its rope cut after the replay, so an echo arriving between the cut and its send never re-hangs. The next send carries `grapple_release` (`Sent(seq)`), which cuts the replayed rope just before input `seq` and never after a later fire; it clears when an echo acks `seq`. A dropped input's let-go rides the next input; a dropped fire does not.
  - **The hand check.** The server authorises each step from its copy's effective off-hand (never the input's held fields) and watches every commit that can change it (window ops, queued events, applies, Strict commits, Q-drops); a hook that left lets go and clears queued fires. A hook is never believed (`window_ops::never_believed`).
  - **The intake rule.** One function, `rope_wire::intake` after `rope_wire::decode_state`, runs on BOTH receive paths (`RemoteClient::poll` before an update becomes `latest_state`, and the host loopback, which a `--no-lend` host uses to draw its joiners' ropes). An invalid `own_body` (a face past 5, a length not finite or outside 1.0 to 26.0, a velocity not finite, a cell outside the wire domain: each horizontal coordinate within `MAX_COORD + 1`, `y` in the chunk range) skips the reconcile for that update, never the position-only path, and logs once; an absent one keeps today's position-only rule. One invalid peer entry (bad face, cell outside the domain, a duplicate index, an index not in that update's roster, an anchor more than 29.2 + 0.001 blocks from that player's broadcast feet) rejects the whole list for that update and clears the drawn ropes; so does an update that fails to decode. Block changes, views and entity deltas in the same update are taken as usual.
  - **The peer list.** Built once per tick, roster-wide (a position is already broadcast to everyone, so an anchor within 29.2 blocks of it adds nothing), skipping the disconnected and the dead, gated by the same predicate the receiver applies, after the server's last body write of the tick (`hold_bodies_in_range`). A host's own seats are sampled each tick (`sync_local_ropes`, seat 0 included, lending and owning). Absent from a packet means unchanged, an empty `Some` means none. It is charged to the 48 KiB tick budget and yields to a head packet that goes past it (Per-client budget, below); **under continuous chunk streaming, with such a head every tick, the list can wait several ticks, and peers show their last rope picture until then** (visual only; a peer rope moves nothing).
  - **Keep.** The authority checkpoint (schema 8) carries the rope, the body epoch, `epoch_from`, the death fence and the input flag bits 13 and 14; the `players` digest hashes them and every queued input's flag mask. A restore refuses (InvalidCheckpoint, never a panic) a slot no server could hold (`authority_checkpoint::players::held_by_a_server`, run on both ends at `take_state`): an `epoch_from` past `last_input_tick + 1`; a rope on a dead or fenced body, on a body the server doesn't step, with no hook in the copy's effective off-hand, or stretched past the break (`grapple::breaks`); and `step_credit` past `MAX_STEP_CREDIT` (the per-tick increment also saturates). Harness only: a returning player attaches with a fresh body and no rope. **Overflow in production** (fix round): a host stall that leaves more inputs waiting than the 12-entry queue holds evicts the oldest; an evicted fire is cancelled, never carried or applied late, and the client's prediction is corrected by the echo (pinned through the real intake and the real client: `grapple_joined::a_host_stall_that_evicts_a_queued_fire_cancels_it_and_the_client_converges`, GPU `game_harness_grapple_joined_host_stall_evicts_a_fire_and_the_client_converges`). What a burst leaves in the queue stands while the client sends one input a step (the step-credit rule, not the hook's).
- **v113 (2026-12-03 to 2026-12-07, Tier 3 S9, Great Works; built as v111 on branch `tier3-s9`, renumbered at its merge above S8g-2's v112).** One bump for the slice. S9-1: blocks 389 to 392 (the Foundation Stone, shown as the Cornerstone; the Keystone; the Work Plaque; the Ribbon), which a v112 peer would read as unknown. A joined placement of 389 or 390 was refused `EditRefusal::WorkLater` (until v121, below) and one of 391 or 392 is refused `Protected`, before Mirror settles or Strict stages it, with no grant; the wire item decoder refuses 391 and 392 as items. S9-9's wire is part of the same v113 bump (on the branch it extended v111 in place):
  - **`PlaceView.works: [Option<WorkView>; 4]`** appended to packet 80's view (`works_wire`; slot = Work id − 1): `WorkView { stone: [i32; 3], state: u8, flags: u8 }`, state Under way 0, Raising 1, Raised lesser 2, Raised full 3; per-viewer flags thanks-for-you 1, garlands 2, you-garlanded 4, hand-ready 8. No name, key, count or progress. 33 bincode bytes with no Work, 47 with one. Packet 80's interest also takes the source Place of every halo over a held column (`places::boons::halo_sources_at_column`, one bucket per column).
  - **Packet 85, `WorkView`, both ways**, on the Hearth view's pattern (packet 82): `WorkRequest { target: Stone | Plaque | Ribbon (cell), op: Open | Refresh | Close, incarnation, opening: u32 }`, with a fresh `opening` at every Open; `WorkReply { target, incarnation, opening, offer: u32, body: Option<WorkBody> }`, labels only, at most 8 KiB, only to the asker, reach-checked, a refresh at most once per 20 ticks per seat, one open view per seat, and `None` once when the view can no longer stand. The client drops a reply whose `opening` is not its open window's. A Plaque view stands within 12 blocks of the plaque (the Raise's reach), or with the viewer's feet within 12 blocks of its Work's stone (the raising-day reach, S9 merge review; the server allows one block of slack); the stone and Ribbon views keep container reach. The client's packet-85 arm is native only (`tools/smoke/forbidden-symbol.mjs` lists `WorkReply`).
  - **`ItemAction::Work { stone, opening, op }`**, index 18, after S6b-1's `PlanCopy` 17 (it was 17, after `Hearth` 16, on `tier3-s9`; moved at the merge). Ops, append-only (tags 0 to 7): `Pick(id)`, `BuildStage`, `RaiseHold`, `RaiseLetGo`, `Thank { offer, to_slot, part }`, `ThankWork`, `HangRibbon { offer, thanks_slot, cell, face }`, `RaiseAgain`. Served: `RaiseHold` (one hold per participant, bound to the connection's attach generation, lapsing 200 ticks after its last refresh; the client refreshes every 100), `RaiseLetGo`, and, judged on the seat's open Plaque view under `opening` (with `stone` not read), `Thank`, `ThankWork` and `HangRibbon` (`face` 0 to 5 = +X, −X, +Y, −Y, +Z, −Z; the Ribbon goes in the cell beside `cell` on that face). An offer goes stale when the keys behind its slots change or the Work row's revision moves (a wash, a restore, any change): `LookAgain`. `Pick` and `BuildStage` were refused `NotYet` until v121 (below). Refused: `RaiseAgain` (`NotAgain`). A keyless joiner's `Thank`, `HangRibbon` and `RaiseHold` are `SignInToHelp`; its `ThankWork` gives one garland per visit (slot and attach generation).
  - **`ItemNote`** 34 `LookAgain` (S6b-1's number and meaning, so the merge is one line), 35 `NotYet`, 36 `NotAgain`, 37 `AlreadyThanked`, 38 `NoRibbonHere`, 39 `NoRoomToRecord`, 40 `SignInToHelp`, 41 `NotRaising`.
  - **`PlayerEventType::DiedOf { cause, kept_at_hearth: bool }`**: the authority's word on a joiner's death (kept by a quiet-nights footprint or a raised Work's halo, the rule every body now dies by, `hearth_return::death_place`); a restored dead life sends its saved value. The joined death screen reads it over its own view.
  - **S9-10a carry-in (no wire change).** A `RaiseHold` whose server-side body is beyond 12 blocks of the stone is refused `OutOfReach` ("That's too far away.") and takes no place under the cap nor replaces the npub's hold; a plaque `WorkReply` body over 8 KiB keeps the last of the longer list (thanks received, or people to thank) and their slots for a later opening, so it is never sent over the cap; a joined plaque op refused `LookAgain` shows the toast "The plaque changed. Open it again."; a keyless joiner's own garland sets `FLAG_YOU_GARLANDED` in its `WorkView` (found by its slot and attach generation); a `Close` with a typed `Work` op still queued keeps the view until that op is judged; and a Place incarnation change under an open view closes it (one `None`).
  - **S9 merge review (no wire change).** A joiner's leave releases every Raise hold its connection took (`works::raise::release_departed`, at the leave when the world is the authority's and again at the top of the next tick), so a departed lease never counts toward the cap of 8; a Plaque view also stands within the Raise's reach of its Work's stone (above); a plaque body cut to 8 KiB turns a page with its `opening` (the cut list, labels and server slots together, rotated by what fitted; the same opening, the same page), so a reopening reaches what was left out; the joined `LookAgain` toast follows the op that was sent (`Asked::Work.plaque`, `WorkItemOp::at_plaque`), not what stands at the cell when it lands.
  A v112 peer is refused at join. The save layout moves in S9-2 (revision 17, footer 86, field 69 `works`). Spec W §8; the per-field detail is in `protocol.rs`'s version comment.
- **v115 (2026-12-08, Tier 3 S8b P1, on branch `tier3-s8b`, above v114).** The blimp: `EntityKind::Blimp` (40) in the entity diff and a joiner's mirror; `ItemAction::PlaceBlimp { cell, hotbar_slot, held_kind, held_id, held_full }` (20), a joiner placing an empty blimp from the Blimp Envelope (material 169, never believed, never for sats), served like `PlaceCart`; a punch on a grounded, unridden blimp gives the Envelope back. The save layout moves with it (revision 18, footer 87, the blimp pet row). A v114 peer is refused at join.
- **v116 (2026-12-08, Tier 3 S17, the room notice, above v115).** `ChatDeliverPacket` appends `room_shared: bool`: whether the world's chat is shared with a room outside the game (`/room join`, world-chat spec §4.6) when the line was sent. The server sends a `System` line to every seat when a room is attached or removed and to each joiner on join while one is attached, so every client holds the current state, and each client's chat panel shows "Chat here is shared with a room outside the game." while it is set (a small mark when the panel is closed, no dismiss). No packet tag, `ItemAction` or block id. A v115 peer is refused at join.
- **v117 (2026-12-08, guardian copy GC-2, the name mark, above v116).** `InputPacket` appends `chat_copied: bool` (the seat's `guardian_copy.is_on()`, sent on every input so it follows copy turning on or off; a host's own seat sends it over its loopback; client asserted, so it can only add a mark). The server keeps it as `ServerPlayer.chat_copied` (not saved), stamps it on the speaker's lines as the appended `ChatDeliverPacket.from_copied: bool` (false on System and Room lines), and sends `PlayerEventType::ChatCopied { on }` (appended variant) to every other seat when it changes and to a newcomer on join for each copied player present. Clients draw a small "grown-up" mark before that player's chat lines (hover: "A grown-up can read this player's chat.") and that line under the name in the Players window. No packet tag, `ItemAction` or block id. A v116 peer is refused at join.
- **v118 (2026-12-10, Tier 3 S12d, joiners ride out, above v117).** `GateStatePacket` appends `salt: [u8; 32]` (per connection, random, reset with the slot); `ArchView` appends `dest_tag: [u8; 32]` = SHA-256("axenstax-gate-tag-v1" || salt || the persona the line names), all zeros where no line is honoured; `JoinRequestPacket` appends `arriving_from: Option<[u8; 32]>` (with `via_gate`, the host whose world the joiner rode on out of; seated only where a working arch's line names it and it is on the current line list). Packet 84 now also goes to a joiner for a full run-up ride into any working arch with a line, and `GateEnteredPacket` appends `lamp: u8` (the rider's own lamp) and `dest_tag: [u8; 32]` (the line's tag under the connection's salt), both judged by the authority at the ride from the line and its current contacts: the client dispatches the way home, riding on or nothing from them, never from its last packet 83 (a beat old; S12d fix round 1). The tag can be tested against any guessed persona (stated limit, spec B §5 "As built (S12d)"). No packet tag, `ItemAction` or block id. A v117 peer is refused at join.
- **v119 (2026-12-11, one bump for two lanes above v118: Plans carry block state, and Tier 3 books).** Plans: A `PlanData` of version 3 (`plan::META_PLAN_VERSION`) appends `cell_meta: Vec<u8>` after its `mark`, one byte per cell in cell order, its length equal to the cells' (`plan_codec`); each byte is the cell's block state as `plan_meta::kept` keeps it from the world's meta byte (a stair's facing and upside-down bit, a slab's half, a door's facing, half, hinge and open bit, a gate's, trapdoor's, sign's, frame's, button's, lever's and bed's facing, a torch's or ladder's recorded wall, a hanging lantern, a piston's, dispenser's, dropper's or power device's facing, a snow layer's depth). A Plan is lifted to version 3 only when a cell has a state, so every Plan with none encodes exactly as in v118. Every packet that carries a Plan body (an `Item::Plan` in a window, a grant or a pack; packet 81's body; packet 86's upload) can hold one, which a v118 peer would misread, so the bump refuses it at join. Packet 81's and 86's bounds, the wash and soundness are unchanged in shape and now cover the state bytes (`plan_wash::is_sound` refuses a state a capture would not keep, or any state on a Plan below version 3). Books: A book (a Book and Quill or a Written Book, `Item::Book`) crosses the wire only as `item_kind::BOOK` (6) in a `WireStack`, id 0 unsigned or 1 signed, count 1, `full_item` `WireItem::None`: its pages, title and writer never travel. It decodes to a body-less stand-in (`book::BookData::stand_in`) wherever a Plan decodes to its placeholder, and to nothing where a Plan is refused (a correction's delta, a block view, a grant); it digests content-free (`window::digest_parts`, kind 6), so a joiner's mirror and the server's copy agree. In a shared container a book neither goes in nor comes out for a joiner (`ClickResult::PlanStays`), and the server's ground pickup leaves a book on the floor for a joiner. Material 170 (`MaterialId::Book`) is new. `PushedEntity::Sign` appends `player: bool`: whether a sign's words are a player's (or have no writer on record) rather than the game's, for the joiner's reading rule; the writer's key is never sent. A joined seat writes no sign and no book (no packet carries a sign's text or a book's pages from a joiner; the sign editor and the book window refuse with "Signs and books are written on the host's own screen."). A v118 peer is refused at join. The save layout moves with both (revision 19, footer 89; footer 88 was written only by the block-state lane's unreleased commits).
- **v120 (2026-12-12, Hearth cues and Auto Stop).** Packet 82 appends `stocked: bool` and `waiting_for_time: bool` to `HearthViewBody`. Packet 65 appends `plan_stops: [Option<Offer>; 2]` to `ContainerOpenedPacket`. Each offer is an anchor `[i32; 3]` and a single-use ticket `[u8; 16]`. `ItemAction` appends `PlanStop { ticket: [u8; 16] }` at index 21. No Plan, name or account details travel in a Stop. The common version check refuses peers on v119 or earlier at join. The handover fence and parked messages hash the new version.
- **v121 (2026-12-12, the Aqueduct).** Packet 82 adds one trailing `irrigated: bool` to `HearthViewBody`. The authority answers for the Hearth the seat has open. The flag says that a live work elsewhere reduces this Place's Food need. It carries no source, owner, position or contributor. It refreshes under the existing reach, incarnation, change and rate checks. The joiner never supplies it.
  - **Great Works from a joined seat (the same v121, not yet released).** What a place's people may do at a local seat, they may do joined, on a lending host or a dedicated server (Spec W §3.3, §3.4).
    - **Packet 85's stone body** is now `WorkBody::Stone { name, lines, choices, build, note }`: `choices`, at most one `WorkChoice { id, refusal }` a Work, `refusal` the line that says why its site will not do; `build`, an `Option<StageOffer { label, rows }>`, the stage's button words and what it locks as `(block, count)`, at most 32 kinds; and `note`, a refusal just given. A decoder refuses a row with a Work or a block this build does not know. Labels and blocks only: no key, name of a person, or count about one.
    - **`ItemAction::Work`**: `Pick(id)` is served against the open stone view under `opening`; `BuildStage` now carries `offer: u32` and is served against that view's offer, which is used once. Accepted, a `BuildStage` answers with the number of the `LockMaterials` window event that takes its blocks, as `PlanBuild` does. Refusals: `SignInToHelp` (no key), `LookAgain` (an old opening or offer, a changed site, price or stage; the view is sent again at once with the reason), `NeedsMaterials`, `NotNow`, `NoRoomForBuilder`, `NotHere` (a mode that cannot edit, and `BuildStage` from a Strict seat), `NotYet` (a `--no-lend` host).
    - **Bounds.** The server reads a stone's sites at an open, at most once in 20 ticks a seat whatever stones it opens, and the stage's price when a view is sent.
    - **Placing a Foundation Stone or a Keystone** is an ordinary edit. `EditRefusal::WorkLater` is gone; `SignIn`, `WorksAsleep` and `Socket(why)` take its place, judged before Mirror settles or Strict stages. A refused paid placement of either block in Mirror, whatever refused it, is handed back by `InventoryGrant` as a refused bed is (nothing when the server's copy does not hold one). The reason goes in `StateUpdate.refused_uses` as a `RefusedUse` of `kind` 255, which names no use: the client undoes nothing and shows the note.
    - **`ItemNote`** 46 `SomeoneElseSets`, 47 `ClearSocket`.
  - **A Library's shelf (the same v121).** Packet 85 appends `WorkTarget::Shelf` (3) and `WorkBody::Shelf`; `WorkItemOp::TakeDown` is tag 8; `PlanBodyRequest` (packet 81) appends `shelf: Option<[u8; 32]>`; packet 86 appends `UploadPurpose::Leave` (2), `PlanUploadUp::Prove` (3), `PlanUploadDown::Challenge` (4) and `UploadRefusal::Shelf` (18); `ItemNote` 48 to 50. Full rules in §4.2l.
  - Work id 4 uses slot 3 of the existing four-entry `PlaceView.works`. The Library (id 3, added to v121 before any release) uses slot 2, and its `WorkChoice` refusal in a world that does not stay on without its owner is an ordinary line. The Aqueduct uses the same packet 85 and placement rules as other Works. It adds no message kind, capability, directory, remote lookup or roster. Check the actual stone and current Place incarnation before showing a finished Work's guide.
  - Peers through v120 cannot decode the appended flag or identify the Aqueduct's plaque. Refuse them at the existing version check. The fixed handover fence and both parked messages include this version. Reproduce the prior values before a bump with `python3 tools/fixtures/park-goldens.py PREVIOUS PROPOSED`.
- **v114 (2026-12-07, Tier 3 S6b-2, on branch `tier3-s6b2`, above journey-spec's v113).** One bump for the slice: uploads, a joiner's auto-build, capture credit and marked joined copies. Native only (the web build joins nothing). A v113 peer is refused at join.
  - **Packet 86 `PlanUpload`, both ways** (`plan_upload_wire.rs`). Up, `PlanUploadUp`: `Head(UploadHead { seq, purpose, form_marker, len, chunks })` (0), `Chunk { seq, index, bytes }` (1), `Cancel { seq }` (2). `UploadPurpose` is `Build { anchor, rot, hotbar_slot }` (0) or `Capture { mint_seq }` (1). Pinned: a Build head is 64 payload bytes, a Capture head 54, a Cancel `[2,0,0,0,seq]`. **The head carries no marker of the held Plan** (no `held_marker`: a whole-Plan digest is title-derived); `form_marker` is the marker of the body in file form. Down, `PlanUploadDown`: `Ack { seq, index }` (0, 10 bytes), `Ready { seq, marker, rows }` (1, the build quote as `QuoteRows`: at most `MAX_QUOTE_ROWS` 512, refused before reading when the length says more, ids strictly rising, counts at least 1), `None { seq, why, detail }` (2, `UploadRefusal` 0 to 17; an unknown code reads as `NotNow`), `Taken { seq }` (3, a capture upload's end, whether or not a row was written). Packet 81's `CHUNK`, `MAX_BODY` and `MAX_CHUNKS` are shared.
  - **`ItemAction::PlanBuild` (19)** `{ upload_seq, anchor, rot, marker, hotbar_slot, quote }`, the quote as a 32-byte digest (`quote_digest`: SHA-256 over `axenstax-quote-v1` and the rows' bincode); fixed size, 98 payload bytes for every value.
  - **`ItemNote`** 42 `NeedsMaterials`, 43 `TooManyBuilds`, 44 `SignInToBuild`, 45 `NoRoomForBuilder`.
  - **Packet 81 `PlanBodyReply::MarkedHead`** (3, appended after `None`): the same fields as `Head`; its chunks carry a file-form `plan_file::Incoming` with the maker's mark and the vouched ancestors instead of the canonical unmarked body.
  - **`WindowEvent::LockMaterials { rows }`**: a numbered window event for a joined build's lock, applied by the client; on the host it is a no-op (`Effect::Viewed`).
  Full rules in §4.2k; the per-field detail is in `protocol.rs`'s version comment.
- **v101 (2026-11-13, off-hand plan slice 2): the off-hand reaches the wire.** Every shape below changed, so a v100 peer cannot decode them and the bump refuses it at join (its JoinRequest still decodes; the server answers `JoinReject` with `protocol_mismatch_reason(100)`).
  - **The hand on every use packet.** `hands::Hand` is serde (`Main` = 0, `Off` = 1, append-only) and is an explicit typed field, never an overloaded slot number: `ItemActionPacket.hand` and `EntityInteractPacket.hand` are appended after `events_applied` (one field per packet, so `peek_item_action_variant` and the pinned variant bytes are unchanged); `protocol::EditHand` becomes `(slot: u8, kind: u8, id: u16, hand: Hand)` (`InputPacket.edit_hands`); `UseTag` appends `hand`. `Off` says the held claim (`held_*`, the edit's pair, the tag's `used` and `tool`) is the OFF-HAND item: the hotbar slot stays the selected one, which an off-hand use leaves be. What the use owes is taken from that hand first (`joiner_actions::take_owed_search`, which then searches the 36 slots, the off-hand for a main-hand claim, the grid, the cursor and the armour as before); a placement is charged to the shadow's off-hand (`joiner_inventory::check_placement_hand`); a tool's wear lands in that hand. A bow or slingshot shot takes its ammo off-hand first whatever the weapon's hand (`shot::round_for`), as the local rule does. Block uses (`UseBlock`, a Feast, the Site Board, graves) and attacks and mining stay main-hand (`hands::block_takes_held_item`).
  - **The window.** `WireWindowSlot::Offhand` (= 5) names the slot in corrections, pushes and the join-time sync (`MAX_WINDOW_SLOTS` + 1); `WindowClick::Offhand { right }` (= 11, the inventory slot's click) and `WindowClick::SwapHands { slot }` (= 12, **F** and the HUD box: the selected hotbar slot, which must be below 9, trades with the off-hand) are appended after `Close` and applied by `window::apply` through `hands::click_offhand` / `hands::swap`, so a joiner's server copy swaps by the client's own rule and Mirror logs them like any click. The window digest hashes the off-hand after the armour. `ServerPlayer.offhand` is the possession shadow's copy; a pack window carries 51 places (`staged_window::PLAYER_PLACES`, the off-hand is place 50: `PackWindow` and `StrictRequests` sources are bounded by it) and a window event's `Take` and `WearWeapon` carry their hand. Possession stays as strict as the main hand's: the same log-only placement check and the same believed-units and believed-ammo bounds (an honest off-hand use draws on none; the off-hand's count is part of the held units).
  - **The avatar wire.** `InputPacket` and `PlayerState` append `held_tool`, `off_kind`, `off_id`, `off_tool` (`protocol::HeldWire { kind, id, tool }`, `HeldWire::of(item)`, `tool_type()`, `NO_TOOL` = 0xFF): the held item's tool type, which the `(kind, id)` pair collapses to a material tier, and the off-hand item as the held item is encoded. Client-asserted and presentation only (drawing the left hand, a carried light): the server relays them (`GameServer::collect_player_state`) and the possession shadow never reads them. `tool_type()` is `None` unless `kind` is `TOOL`, so a default-built packet's zeroes name no tool, and an unknown byte (a newer peer) reads as the plain tier slab.
  - **Persistence.** The joiner sidecar is v6 (`JoinerSave` appends `offhand: Slot`; v5 and older read with the off-hand empty, and a v5 or v4 record is still accepted in place by a local seat, `JoinerSave::is_current_bound_version`). A local seat's `WorldSave.local_personal` is a sidecar body too (built from the seat's own window by `joiner_save::capture_local`, never through a checkpoint seed: off-hand review B1, so a bound seat's off-hand survives a save and reload), so the canonical-version gates that read it accept v3 to v6 (`personal_value::LocalPersonalSave`, `personal_adapter::scan_bound_records`); a gate that stopped at v5 would refuse a world saved by this build as corrupt. The authority checkpoint schema is 7 (a joiner's window section carries the off-hand after the armour; an older record is refused, never misread). The checkpoint's records are written only by `GameServer::persist_authority`, which nothing outside tests calls yet (it is not wired into `--keep-world`), and `PackWindow` and the window events exist only on the wire and in memory, so no file on disk was written under the old shapes.
  - **Handover seeds (off-hand review B2; no wire or protocol change).** A frozen checkpoint's per-seat window seed was the v2 layout, which has no off-hand place, so a handover dropped every handed-over seat's off-hand item. `JoinerSave::encode_seed` now writes v2 byte for byte when the off-hand is empty (frozen checkpoints and their digests are unchanged; pinned field by field by `handover_checkpoint_an_empty_off_hand_seed_is_the_v2_layout_byte_for_byte`), and otherwise the off-hand seed (`joiner_save::JoinerSeedOffhand`, leading byte `0x82` = `SEED_OFFHAND`): v2's fields in v2's order, then `offhand`, with no import binding and no pose, as v2. Seed bytes sit above `0x80`, a range record versions never reach (a compile-time assert on `VERSION`), so no later record version can be read as a seed or a seed as a record. One predicate, `joiner_save::is_seed`, admits both at every seed gate: `bounded_decode::sidecar` before Ready (each layout strictly decoded by its own struct), `personal_adapter::read_personal` and `preflight`. An off-hand seed whose off-hand is empty is refused (v2 is that seed's one form), and a seed that would not read back to the whole window is an error, never a silent loss. The manifest's Sidecar member keeps `schema` 1. The recipient bootstraps each participant's v6 record from its seed, so the off-hand arrives in the same hand: the recipient's own seat through `personal_adapter::install`, the source's (a joiner there) through its sidecar and the join sync. The transfer copy's `world.dat` no longer carries field 63: `eligibility::neutralise` clears `player_offhands` with the other seat rows, and the import refuses a copy that still holds it (`validate_neutral`). Pinned by `handover_carries_each_participants_off_hand_in_its_own_seed` (the handover rig to Ready), `handover_checkpoint_admits_a_seed_that_carries_the_off_hand` and `personal_adapter::tests::a_seed_carries_the_off_hand_into_the_installed_seat`.
  - **Strict seats (BRIDGE).** A Strict seat's typed actions carry no hand yet: the client keeps the main hand on a Strict seat and the server tears down the typed action session when a Strict seat claims the off-hand (`ActionIntent::Edit`, `Item` or `Interact` with `Hand::Off`), rather than believe it. `// BRIDGE: off-hand use for Strict seats — replace when Strict seats get the off-hand use path`. The F swap and the slot click are window clicks and work on a Strict seat (staged and reserved like any click). A Strict seat's shot takes its round off-hand first on both copies, as every seat's does (off-hand review S1): the client claims `shot::round_for(weapon, off-hand)` and takes it with `joiner_actions::owed_hand` (`Off` for a shot), and the server stages `WindowEvent::Take { hand: Off, item: round_for(weapon, staged off-hand) }`, the rule Mirror's `serve_shoot` runs (`c3d_client_strict_shot_takes_off_hand_ammo_first_on_both_copies`).
  - **The shield (slice 5; appended to 101, no further bump: 101 is not released).** (1) `ToolType::Shield` is wire tool byte **12** (`inventory::tool_type_to_wire`, append-only; no new `item_kind`, and no block id, so the save layout stays at revision 9). (2) `InputPacket` appends `shield_raised: bool` after `off_tool`, the last field: the use button is held with a shield in a hand and nothing else to use it on (Spec 05 §3.4a). Client-asserted. The server (a) latches it (`ServerPlayer::shield_latch`, like `last_sneak`), (b) builds the body's intent with it (`PlayerIntent::from_input_packet` sets `guarding`, so a queued or replayed input simulates at sneak speed with no sprint on the server exactly as the client predicted), and (c) **counts the raise itself**, once per logical tick (`ServerPlayer::tick_shield`, run by `GameServer::run_shield_phase` before the first damage phase that can be blocked: from a lent world's clock phase, else from `GameServer::tick`; Spec 05 §3.4a "Tick order"), only while its copy of the joiner's window EFFECTIVELY holds a shield in either hand (`ServerPlayer::effective_shield`: the selected hotbar slot, then the off-hand, read with every owed wear taken off: the waiting `WearShield` events and this tick's unqueued blocks); a client's own count is never read, and a flag raised with no shield in the server's copy gives no protection and is logged once per connection. Protection is therefore never more than a modified client could claim anyway: it can only decline to be hit from the front while it really holds a shield. (3) The relayed pose is **`PlayerState.flags` bit 0x10, `player_flags::GUARDING`** (no layout change; peers draw the raised pose from it and the held `HeldWire::tool_type`). The same input's `last_acting` no longer counts the held use as a swing when the shield is raised. (4) The server's `tick_player_hazards` (hostile melee), the species-hit landing (`land_hit_on_joiner`, which takes the attacker position, `None` for a hit with none such as the Nostrich's kick-back) and the blast landing (`apply_joiner_blast_damage`) apply `shield::blocks`; a blocked hit does no damage or knockback and no armour wear. (5) Wear goes through the server's copy like armour wear: blocks since the last report accumulate in `ServerPlayer::shield_owed`, one `ShieldOwed { hand, durability, amount }` per wearing block naming the shield that blocked (hashed in `sim_digest` as the sum), and `HostedServer::queue_joiner_shield_wear` (run BEFORE `handle_joiner_deaths`, so a death in the blocking tick settles against the worn window) queues a numbered `WindowEvent::WearShield { slot, hand, durability, amount }` per block (applied to the server's copy when the client reports it applied its own, `shield::wear_blocking`, the one rule: the shield with exactly that durability wherever an F swap has put it, else by kind on the hand-aware resolution a swing's wear uses; it yields `Effect::Weapon`, so a Strict fold of a wear that finds no shield is refused, never a free `Wore`) and sends **`PlayerEventType::ShieldWorn { slot: u8, hand: Hand, durability: u16, amount: u16 }`**, appended after `GraveAt`, to that joiner alone, with the window event number in `PlayerEventPacket.window_event` (the client applies it in arrival order with the grants and armour wear, `WindowInbox`'s wear queue, and clacks). A broken shield is removed by the same wear on both copies.
  Pinned by `protocol::tests` (`the_held_item_wire_round_trips_the_tool_type_for_every_tool_type`, `the_input_packet_carries_the_off_hand_and_each_edits_hand`, `the_input_packet_appends_shield_raised_and_the_pose_is_a_flags_bit`, `shield_worn_is_appended_after_the_last_player_event`, `item_action_packets_round_trip`), `joiner_save::tests::the_sidecar_round_trips_the_off_hand_and_a_v5_sidecar_loads_it_empty`, `join_world::a_protocol_100_client_is_refused_cleanly` and the off-hand tests in `test_integration::window_ops`, `use_requests` and `joiner_inventory`. See Spec 05 §3.4.
- **v100 (2026-11-09, living world Tier 2 S7): the Site Board.** New block id 379 (`SITE_BOARD`, after the Commons Shelf at 378); `ItemAction::SiteBoard { pos: [i32; 3], op: site_board::Op }` appended as variant 15 (`Op` is `Add(job: u8)` = 0, `Toggle(index: u8, job: u8)` = 1, `Remove(index: u8, job: u8)` = 2; a job is a number from the fixed list, never text, and Toggle and Remove name the task by its index AND the job the asker saw there, so a stale view is refused instead of hitting another task); `BlockViewKind::SiteBoard` (= 5) and `BlockView::SiteBoard { tasks: Vec<(u8, bool)> }`. The authority (`HostedServer::serve_site_board`) requires a present, alive body, the cell within the server body's reach and a Site Board in ITS world, then runs the one rule `site_board::use_board` (the function a local seat calls too); anyone may do any op, so there is no plot or Commons gate and nothing is taken from the hand. It answers with an `ItemActionOutcome` (accepted, or `OutOfReach`, `NotThatBlock`, `NotNow`; a full board, a missing task and an unknown job are refused silently as `NothingToTake`), and the list itself reaches every client holding the chunk on `StateUpdatePacket::block_views`, which `block_views::ViewsSent` also sends again after any push of that chunk, so a joiner who arrives later is shown it with no extra side channel. A pushed chunk clears the joiner's lists inside it before the views come (`chunk_intake::clear_side_data`). The client applies a view only where its own world holds a Site Board at the cell, drops an unknown job number and cuts the list at 8. Ticking a task to done lifts the board's region once per board per world day through `World::note_feast` (two guests): that is the host client's or a dedicated server's bloom, not a joiner's. A client without the variants cannot decode them, so the bump refuses it at join. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §7.
- **v98** (2026-11-09, living world Tier 2 S3): **New block id 376** (Worn Path). No packet shape changed and no `ItemNote` code was added. A client without it resolves the id to `AIR` and would draw a hole in the grass, so the bump refuses it at join. A Worn Path is the authority's ordinary `BlockChange` (`GRASS` to `WORN_PATH`, meta 0), written once a cell takes 24 footfalls (`path_wear`): `GameServer::tick` runs `use_record::phase` (`SimSystem::UseRecord`, once per tick on every path, owned by the server on a lent world) over every present, living body in `players`, a lending host's own seats included (they are position-trusted and report no `on_ground`, so the server passes `true` for them and `path_wear::ground_cell` judges by their feet on the top face of the block under them). The change rides `pending_block_changes` to joiners (through the same chunk-push sent-set filter as every change) and to a lending host's screen. The use record (lived days, nights slept) is authority-side and never on the wire: a joiner sleeping in a bed sends the existing `ItemAction::Sleep`, and `serve_sleep` adds the night to the bed's region. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §3.
- **v99** (2026-11-09, living world Tier 2 S8): **New block id 377** (Blighted Crop). No packet shape changed and no `ItemNote` code was added. A client without it resolves the id to `AIR` and would show a hole in the field, so the bump refuses it at join. A blight is the authority's ordinary `BlockChange` (a crop id to `BLIGHTED_CROP`, `meta` = the index of the crop kind it came from), written by the shared growth pass (`growth::tick_growth` from `sim_machines::step`, so on the dedicated server, a lending host and the standalone path alike) and carried to joiners through `pending_block_changes` and the same chunk-push sent-set filter as crop growth; a late joiner gets the kind in the chunk push's `block_meta`. Nothing about a region's crop mix is sent: the monoculture count is the authority's alone. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §8.
- **v100** (2026-11-09, living world Tier 2 S10): **New packet `RegionPeople` (tag 79)**, server to client only. Payload `RegionPeoplePacket { regions: Vec<RegionPeople> }`, each `RegionPeople { cx: i32, cz: i32, builders: u8, use_u: u8 }` (10 bytes; fixint, `u64` length first, at most 512 regions per packet). `builders` is the number of distinct people who built in that chunk column, at most 8; `use_u` is bloom's lived-in term `u` times 255, rounded, with the 16-placed-blocks gate and the fade already applied. It carries counts only: no name, npub or author key ever goes on it (the entry type has no field that could hold one, and a test pins its size and shape). The authority (`region_people::PeopleSent::plan`, called from `HostedServer::tick` once per joiner after its outbox drains, so it runs once on a lending host and on a dedicated server alike) sends a joiner only regions the joiner has been pushed (`ClientChunkPush::has_sent_column`), only those whose numbers differ from what it last told that joiner, and at most once every 10 s (200 ticks) per joiner; a region that falls back to zero is told once. The values come from `World::authors_in_region` and `World::lived_in_term`, the functions the host's own bloom reads. The per-joiner "last told" map sits beside the joiner's chunk push and dies with the connection. A joined client keeps what it is told in a bounded runtime map (`region_people::RemotePeople`, not saved; a packet over 512 regions is ignored whole, and a column the client lets go of is forgotten) and its bloom uses it for `b` and `u` in place of the tables it does not keep. A host's own seat and single-player read their own tables. The packet is not `cfg`-gated: a web joiner on a guest-open server receives it too. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §10.
- **v100** (2026-11-09, living world Tier 2 S6): **New block id 378** (Commons Shelf). No packet shape changed and no `ItemNote` code was added. A client without it resolves the id to `AIR` and cannot read the new container tier, so the bump refuses it at join. The shelf is a chest on the wire: `ContainerKind::Chest { tier: ChestTier::Shelf }`, with `Shelf` APPENDED after `Satori` (it is the container tier's variant index, so the order is wire data), opened, shared, corrected and closed by the same container packets and window ops as any chest (C3b-1), 27 slots. Its fill and looted byte is the authority's ordinary `BlockChange.meta` (low seven bits fill 0..=127, top bit looted), written by the shared machine phase (`shelf::tick` from `sim_machines::step`) whenever it differs from the contents (so it follows a joiner's window ops, a seat's, a hopper's, a bear's or a blast within one machine beat), carried through `pending_block_changes` and the same chunk-push sent-set filter as any block, and a late joiner gets it in the chunk push's `block_meta`. Bloom on every client (joiners included) reads the byte from the blocks and meta it already holds, so the tended-shelf term needs no summary packet. See `docs/superpowers/specs/2026-11-09-living-world-tier2.md` §6.
- **v95** (2026-10-23, terrain T1): **A 256-block world with a per-world terrain generator** (Spec 02 §3.1, §5.2). Sections are `cy` 0..=15, so a pushed column is 16 chunks (the credit window `CHUNK_WINDOW_PACKETS` is 176, about eleven columns as before) and a `ColumnLocal` hash covers 16; a joiner leaves a pushed all-air chunk's section absent. `JoinAcceptPacket` appends `generator: u32` (after `has_personal_state`): the world's `biome::Generator` version, which the joiner builds its `BiomeGenerator` with (`JoinedWorld.generator` → `WorldMeta.worldgen_version`); a generator the joiner lacks refuses the join (`remote_client::join_generator_refusal`, never a fall-back). Its `worldgen_version` is now the host's `worldgen_fingerprint_for` that generator. `JoinRequestPacket` appends `generator_fingerprints: Vec<GeneratorFingerprint>` (after `render_distance`; `{ generator, fingerprint: u32 }`): the joiner's fingerprint for every generator after v2 — v2's stays in `worldgen_version`, **the same value as v65–v93**. The host compares the joiner's value for its world's generator (`hosted_server::joiner_worldgen_fingerprint`) and sets `ServerPlayer.worldgen_mismatch` (was `client_worldgen_version`); a generator the joiner didn't announce is a mismatch (it is pushed real chunks). A dedicated server takes the generator from its world meta (a fresh world is bootstrapped v3).
- **The Keep's return pass (2026-10-25, tag 78, NO wire version change — still v95).** `PacketType::KeepPass = 78`, server to client only, payload `KeepPass { host_key: [u8; 32], secret: [u8; 32] }` (65 bytes whole: the tag, then the Keep's public key, then the pass secret). A `--keep-world` server sends it reliably, once, to a player who joined by room code, after that player's `JoinAccept` (the Keep's `Pass` pipe frame, pipe protocol 2: `keep_pipe` module docs); it sends nothing for a peer that is not seated. Why no bump: a client that does not know tag 78 drops the packet (`deserialize_header` returns `None`; `RemoteClient`'s packet loop ignores what it cannot match), and a server never acts on a tag 78 a client sends. The secret is a bearer credential: it is never logged and `Debug` hides it. **The client's rule (native only, `keeps` module):** a pass is believed only when its `host_key` equals the host key the transport proved for the link (`ClientEvent::Connected`'s `host_pubkey`, kept on the transport and read by `RemoteClient`); with no proven key, or another key, it is dropped. At most 4 passes are accepted for the life of one connection to a Keep (taking them each frame does not reopen the count; the rest are dropped with one log line), a repeat is ignored, a log line names the key by its first six hex characters only, and the game drains them every frame (`RemoteClient::take_keep_passes`) into My Keeps (`keeps.json` beside `my_servers.json`, written by the shared `fray-keep` crate: at most 20 Keeps, mode 0600, replaced atomically). The web build never joins a Keep. A Keep's invite link, `axenstax://keep/<host key hex>/<secret hex>`, is read before any other `axenstax://` form (Join Game, the server-address and connect-string parsers, Add a friend), so it never reaches the WebSocket, npub or friend-invite paths; the first time a link's Keep is not in My Keeps, Join Game asks "Join this Keep?" before dialling, and a signed-out player is told to sign in first and nothing is dialled. My Keeps is listed under the text box of the Join Game dialog at every screen width (a "My Keeps" heading, then each Keep with its name, "N min ago", Join and Forget; hidden when there are none, scrolling when long), as well as in the friends column that only a wide window shows; a Join in the dialog closes it and dials with no confirm, like the column's, and Forget takes two taps in both. **Tapped links (Android, `launch_links` module):** the APK registers a VIEW filter for the `axenstax` scheme and its activity is a one-class `NativeActivity` subclass with `launchMode="singleTask"` that keeps the newest intent, so tapping an `axenstax:` link opens the game or, if it is running, comes forward without a restart. The engine reads `getIntent().getDataString()` over JNI about four times a second in every mode, consumes it (`setData(null)`, so it fires once) and holds the text (at most 4, oldest first) until the player is at the menu with no join in flight, no queued world hop (the Workshop, a Trial, an online world), no handover and no dialog open other than the Join Game or Add a friend boxes. The link last handed over is remembered and an exact repeat of it is dropped, and a restored activity (the process was killed and the task reopened) clears the old launch link, so a link never fires twice; the "Join this Keep?" confirm ignores Join for its first 0.7 s. A link tapped mid-game, paused or while loading, or at a cold start still on the splash, waits there; a player in a world is never taken out of it. A held Keep link is then handled as if pasted into Join Game (sign in first, the first-time confirm, or a saved Keep dials); `axenstax://invite/...` opens Add a friend and any other `axenstax://` text opens Join Game, with the text filled in and nothing dialled until the player taps Add or Join. Desktop registers no scheme: players paste.

**Depends on**: ADR-001 (Full Custom Engine), ADR-002 (Tech Stack)

> **AS-BUILT (audit 2026-10-04).** Sections 0-3, 4.1 and 10 below are the original design and read as if built; they are not. As shipped: the native transport is **QUIC (quinn)**, plus a **WebSocket** transport for the dedicated server; there is **no raw-UDP / Noise IK transport and no WebRTC** (the web build is an offline taster with no multiplayer). The wire version is a **`u32`** (`PROTOCOL_VERSION`; the current number is in the addendum above; C3d v89 partial delivery was accepted locally on 2026-10-13, no push; Strict remains PARTIAL / PARKED and Mirror remains default), not a `u16`. **The §4.1 chunk push is built (v69, Phase B2a; touched columns v71, Phase B2b) but not as designed below** — see §4.1 "As built": a joiner receives the world **seed, rule flags and spawn** in `JoinAccept` (v65) and builds its world from them; round its server body the server either pushes a column (`ChunkData`, when it differs from generation — or always, under `--chunk-sync all` or for a joiner with another generator), which replaces anything the joiner holds there, or tells it the column is local (`ColumnLocal`), and the joiner generates it itself; block deltas then arrive in `StateUpdate` for the chunks it has been sent or told are local. **NAT traversal (§1.7) is built** for online play by contact (`nat/`, `rendezvous/`, §1.9), but as player-run hole-punching over player-chosen Nostr relays, not the platform STUN/TURN relay described in §1.7. The matchmaker / platform-JWT auth path is retired (§9.2).

> **Server-side column streaming is built (Phase B1, 2026-10-06); the chunk push is built too (Phase B2a, 2026-10-07; only touched columns since Phase B2b, §4.1 "As built").** A dedicated server loads and unloads world columns around every connected player itself, within `--sim-distance` (default 8) — its own *simulation region*, so a server-simulated joiner stands on server terrain and edits are accepted anywhere a player goes (Spec 01 §4.1.2). The chunk push sends joiners what that region holds (§4.1 "As built"). LAN / online hosts do not stream server-side; their server keeps the `initial_load` region and generates the 3×3 round each joiner as it moves (§5.3.1) — never both in one mode.
>
> **Block deltas for columns a client does not hold (2026-10-06; filtered since B2a, 2026-10-07).** The server sends a joiner a block change only for a chunk in its sent-set (§4.1 "As built"); a change to a chunk not yet sent is dropped for that joiner, and the push delivers the chunk whole, with the change in it. A pushed column counts as loaded on the joiner. As a second line, a joiner still applies a change only to a column it holds, loaded or evicted (`chunk_stream::remote_change_is_loaded`), and drops the rest: applying one used to create a stray chunk that the joiner's own generation then skipped, leaving a 16³ hole. The LAN host's loopback (`--no-lend`) keeps these changes instead, because its world is the save of record: it generates the column, applies the change and evicts it (Spec 02 §7.5.1).

---

## 0. Design Principles

1. **Server-authoritative**: The server is the single source of truth for all game state. Clients predict locally for responsiveness but always yield to the server's canonical state.
2. **UDP-first**: All game-critical traffic uses unreliable datagrams as the base transport. Reliability is layered selectively where needed.
3. **Bandwidth-frugal**: The protocol is designed around egress cost being the dominant operational expense. Every byte must justify its existence.
4. **Transport-agnostic internals**: The server sees a unified `Transport` trait. Whether the underlying bytes arrive via raw UDP or WebRTC DataChannel is invisible to all game logic above the transport layer.
5. **Shard-scoped**: Each world instance is a standalone server process. There is no cross-shard game protocol — only platform-level coordination (matchmaking, identity) happens outside the shard.

---

## 1. Transport Layer

### 1.1 Dual Transport Architecture

Native clients communicate over raw UDP sockets. Web clients (WASM) cannot open raw UDP sockets, so they use WebRTC DataChannels configured for unordered, unreliable delivery — the closest browser-available primitive to raw UDP.

The server runs both listeners simultaneously:

```
                  +-----------------+
                  |   Game Server   |
                  |                 |
                  |  +-----------+  |
                  |  | Transport |  |
                  |  |   Trait   |  |
                  |  +-----+-----+  |
                  |        |        |
                  |  +-----+-----+  |
                  |  |           |   |
                  | UDP    WebRTC   |
                  | :7700  :7701   |
                  +-----------------+
```

#### Transport Trait (Rust)

```rust
/// A peer-agnostic transport handle. All game code operates on this.
pub trait Transport: Send + Sync {
    /// Send a packet to a connected peer.
    fn send(&self, peer: PeerId, data: &[u8]) -> Result<(), TransportError>;

    /// Receive the next inbound packet (non-blocking).
    fn recv(&self) -> Option<(PeerId, Vec<u8>)>;

    /// Disconnect a peer, sending a best-effort close notification.
    fn disconnect(&self, peer: PeerId, reason: DisconnectReason);

    /// Round-trip time estimate for a peer, in milliseconds.
    fn rtt_ms(&self, peer: PeerId) -> Option<u32>;

    /// Maximum payload size for a single packet to this peer.
    fn mtu(&self, peer: PeerId) -> u16;
}
```

`PeerId` is a server-local `u64` handle assigned on connection. It is not stable across reconnects.

### 1.2 UDP Transport (Native Clients)

- Server binds a single UDP socket on port `7700` (configurable).
- Clients send from an ephemeral port.
- The server maintains a `HashMap<SocketAddr, PeerId>` for demuxing inbound datagrams.
- MTU discovery uses PMTUD (Path MTU Discovery) with DF bit set. Fallback safe MTU: **1200 bytes** payload (fits in a 1280-byte IPv6 minimum MTU packet after headers).

### 1.3 WebRTC Transport (Web Clients)

- The server runs a lightweight WebRTC endpoint on port `7701` (configurable).
- Signalling uses a WebSocket on port `7702` (or shared with the game's HTTP health/info endpoint) to exchange SDP offers/answers and ICE candidates.
- A single DataChannel per connection is created with `ordered: false, maxRetransmits: 0` — this gives UDP-like semantics.
- SCTP-level reliability is disabled; the Axe'n'Stax reliability layer (Section 3) operates above this.
- DTLS encryption is mandatory and handled by the WebRTC stack.
- MTU for WebRTC DataChannels: **1200 bytes** payload (conservative; SCTP fragmentation exists but we avoid it to keep latency predictable).

#### Why not WebTransport?

WebTransport (HTTP/3 + QUIC datagrams) is an emerging alternative. The architecture supports adding a `WebTransportBackend` behind the `Transport` trait in the future. WebRTC is the implementation target because it has broad browser support today and provides the unordered/unreliable semantics we need.

### 1.3a WebSocket Transport (Alpha Dedicated Server)

The UDP + WebRTC design above is the destination. The **alpha self-hostable dedicated server** (`axenstax-engine --server`, shipped as a Docker image — see `tools/dedicated-server/`) uses a simpler **WebSocket** transport behind the same `Transport` trait, because one origin can serve *both* the browser PWA and the native client over TCP/WS with zero NAT/STUN/signalling machinery — which is what a person self-hosting on a home box or NAS actually wants. It coexists with (does not replace) the UDP/WebRTC path.

- **Native clients** connect directly to a plain WebSocket: **`ws://host:6767`**.
- **TLS front (as built, web rule G4b-1/D-G4d-1).** Caddy fronts a single HTTPS origin and reverse-proxies `/ws` to the engine: **`wss://host:8443/ws`** on a no-domain/LAN box (self-signed cert), or **`wss://host/ws`** on 443 when a real domain is configured (`AXENSTAX_DOMAIN` → ACME). It serves one static stub page at `/` (no script, no wasm): a browser at the server's address sees only "Join this server from the Axe'n'Stax desktop app." The web build joins no server, and the image ships no browser client (`index.dedicated.html` and `AXENSTAX_DEDICATED_WS` are gone and are forbidden names).
- **A pinned certificate (2026-12 security review, D12).** The native WebSocket client (`ws_transport::connect_ws`, every native `ws`/`wss` join) takes a `#cert=<64 hex>` fragment on a `wss://` address: the SHA-256 of the server's own certificate (DER). With it, that certificate and no other is accepted (`PinnedCert`: hostname and issuer are not checked, the handshake signatures are), so a no-domain box's self-signed `wss://host:8443/ws` front is reachable encrypted; a wrong pin, or none on a self-signed server, is refused, and a pin on `ws://` is refused before dialling. The fragment is not sent and does not change the join origin (`ws_url_host` strips it). Write it before any `#op=` pin: `wss://host:8443/ws#cert=<hex>#op=npub1...`.
- The game socket port is **configurable** via `--port` / `AXENSTAX_WS_PORT`; the default lives in `ws_transport::DEFAULT_WS_PORT`.
- **An allowlist is a mode, not a list that may be empty** (`access_policy::Allow`, 2026-11-01). `Allow::Open`: any identity the sign-in rule admits. `Allow::Only(set)`: guests refused and identities must be in the set, so an empty set admits nobody. Block always wins. On a dedicated server (`server_policy`) `whitelist.txt` existing or a non-blank `AXENSTAX_WHITELIST` means `Only` (the union of the valid entries; an invalid entry is skipped with a warning and never widens access), and neither means `Open`. Removing the last entry leaves the server closed, and turning the allowlist off means deleting the file (the `whitelist-off` admin command and the Console do that). Every source that can't be read refuses boot, and on the 5-second reload keeps its own last good value with one warning per distinct problem; only a file that doesn't exist counts as absent. Policy writes replace the file whole (`save::write_atomic_unique_tmp`: a temp name of the writer's own, so the engine and the console never share `<file>.tmp`, and the mode of the file replaced is kept), a read-modify-write stops on a failed read, and the engine's admin commands and the console each hold an exclusive `flock` on `<identity-dir>/.policy.lock` around theirs. `whitelist-off` is refused while `AXENSTAX_WHITELIST` is non-blank, because the variable keeps the allowlist on. The kick queue (`<identity-dir>/kick`) is taken by renaming it to `kick.taking`, so a kick written during a read is not lost. The operator snapshot carries `allowlist_on` beside `allowlist_count`, since an open server and one with an empty allowlist both list nobody.
- **A policy change reaches seated players** (2026-11-01). `HostedServer::set_access_policy` is the one way the policy changes. When it changes (and only then, so the 5-second reload is cheap) `enforce_access_policy` re-runs `decide_access` over every joiner past its handshake and releases those it now refuses with the ordinary teardown and the same reason a refused join gets: a block, a removal from the allowlist, `Only` tightening, or sign-in turning on for a seated guest. Local slots are not subject to it. On a lent world outside the lend window, or during a handover freeze, it waits for the next full tick and decides against the policy as it stands then. So a block made during a handover freeze applies when the freeze is released. It does not stop the handover: if the handover completes, the world passes on as agreed, and the new host starts from its own blocks.
- **Sign-in is required by default** (2026-10-06, owner decision O-7 #3; see Spec 08 §9.0.1). `server_policy`: the `<identity-dir>/require_signin` file wins (exactly `true` or `false` after trimming, any case; anything else refuses boot and, on the 5-second reload, keeps the last good value with one warning); else `require_signin = !allow_guests` (`--allow-guests` bare or `--allow-guests 1`, or `AXENSTAX_ALLOW_GUESTS=1`; `--allow-guests 0` / `=false` keeps sign-in required, and a non-boolean value refuses to boot). A server set up with the old Operator Console wizard (default "Anyone") already has a `require_signin` file reading `false` and so stays guest-open until the operator changes it — see Spec 08 §9.0.1 for how to check and switch. `--require-signin` / `AXENSTAX_REQUIRE_SIGNIN` are accepted, logged and ignored. A signed-in **native** client joins `ws://` / `axenstax://` **authenticated** (`game_loop::connect_websocket_native` → `RemoteClient::connect_websocket_authed`, signed by the restored bunker over the `axenstax-join:ws-host:<dialled host>` origin (v66) — WS has no channel binding, so relay protection depends on the server knowing its public address, §1.8.1); a signed-out one joins as a guest and is refused unless the server admits guests. A signed-out desktop client joins as a guest and needs a guest-open server; the web build joins no server at all.

#### Why port 6767

`6767` is in the IANA **registered/user range** (1024–49151), so it's unprivileged (no root to bind) and clear of the ephemeral range the OS hands to outbound sockets. It's clash-free with common services (it is deliberately **not** near Minecraft's `25565`), and it's memorable: on a phone keypad it loosely reads **STAX**, and `67`/`6-7` is a recognisable meme number — a small bit of identity, like Minecraft's 25565 became. The web origin stays on the conventional **8443** (self-signed LAN) / **443** (domain), because there a *unique* port is a liability — browsers, proxies, and firewalls expect standard HTTPS. The choice is intentionally low-stakes and may change; it is a default, not a protocol constant.

### 1.4 Encryption

| Transport | Encryption | Key Exchange |
|-----------|-----------|--------------|
| WebRTC DataChannel | DTLS 1.2+ (mandatory per WebRTC spec) | Built into WebRTC handshake |
| Raw UDP (Native) | Noise Protocol Framework (IK pattern) | Server static key published in server info; client ephemeral key per session |

#### Noise IK Handshake (Native UDP)

The Noise IK pattern allows the client to encrypt the first payload message (which contains the auth token), because the client already knows the server's static public key (obtained from the session directory or server info endpoint).

```
Client                              Server
  |                                    |
  |  -> e, es, s, ss [AuthRequest]     |   Noise IK message 1
  |                                    |
  |  <- e, ee, se [AuthResponse]       |   Noise IK message 2
  |                                    |
  |  [Noise transport phase begins]    |
  |  All subsequent packets encrypted  |
```

- Curve: `Curve25519`
- Cipher: `ChaChaPoly`
- Hash: `BLAKE2s`

The handshake completes in **1 RTT**. After the handshake, all packets are encrypted and authenticated with a 16-byte AEAD tag. The per-packet overhead is:

```
Noise transport message overhead:
  Nonce (implicit from counter): 0 bytes (counter-based)
  AEAD tag:                     16 bytes
  Total overhead per packet:    16 bytes
```

### 1.5 Connection Handshake

```mermaid
sequenceDiagram
    participant C as Client
    participant S as Server

    Note over C,S: Phase 1 — Transport Setup
    alt Native (UDP)
        C->>S: Noise IK Message 1 [AuthRequest]
        S->>C: Noise IK Message 2 [AuthResponse + SessionToken]
    else Web (WebRTC)
        C->>S: WebSocket: SDP Offer
        S->>C: WebSocket: SDP Answer + ICE
        Note over C,S: DTLS handshake (automatic)
        C->>S: DataChannel: AuthRequest
        S->>C: DataChannel: AuthResponse + SessionToken
    end

    Note over C,S: Phase 2 — Session Established
    C->>S: ClientReady (client capabilities, protocol version)
    S->>C: WorldInfo (seed, tick rate, world config)
    S->>C: PlayerState (position, inventory, health)
    S->>C: ChunkStream begins (prioritised by spawn position)

    Note over C,S: Phase 3 — Play
    C->>S: InputPackets (continuous)
    S->>C: StateUpdates (each tick)
```

### 1.6 Session Tokens

Upon successful authentication, the server issues a **session token**: a 32-byte random value. The client includes this token in reconnection attempts (Section 9.3). Tokens expire after **5 minutes** of disconnection.

Session tokens are never sent in plaintext — they are always inside the encrypted transport.

### 1.7 NAT Traversal (Personal-Tier Servers)

Personal-tier servers run on home networks behind NAT. Two strategies, tried in order:

1. **UPnP / NAT-PMP / PCP**: The server binary attempts automatic port mapping on startup. This works on most consumer routers.
2. **STUN + Relay Fallback**: If direct mapping fails, the server registers with a platform-operated STUN server to discover its public address. If the NAT is symmetric (no stable mapping), traffic routes through a lightweight TURN-like relay operated by the platform. The relay is bandwidth-capped per free-tier policy.

For web clients connecting to personal-tier servers, the WebRTC ICE negotiation handles NAT traversal natively using the same STUN/TURN infrastructure.

### 1.8 Player Identity (Signet Persona)

A player's network identity is **two cryptographic artefacts** — both signed by the same key, both carried in the join handshake:

| Artefact | Source | Purpose |
|---|---|---|
| **Persona pubkey** (`32-byte x-only`) | From the Signet persona keypair (`nsec-tree` derivation) on the player's Signet-app install | Stable identity. Ban key. Never changes. |
| **Handle credential** (`kind 31000` Nostr event) | Published by Signet-app when the user sets/edits their persona display name | Source-of-truth for the player's in-game handle. Can be superseded. |

The handle is **never client-asserted**. The server extracts it from the `display-name` tag of the signed kind-31000 credential and uses that value — whatever the client might say elsewhere is ignored.

#### 1.8.1 Join Handshake with Identity

The existing `JoinRequestPacket` (see §2.3) grows two additional fields alongside the current `protocol_version` + `player_name`:

```rust
pub struct JoinRequestPacket {
    pub protocol_version: u32,
    pub player_name: String,           // BRIDGE — see §1.8.4
    pub auth_event: SignetAuthEvent,   // signed kind-21236, challenge = server nonce
    pub handle_credential: Option<SignetCredential>,  // signed kind-31000
}
```

Server verification on receipt:

1. **Auth-event check**: verify the kind-21236 Schnorr signature against `auth_event.pubkey`. Check `challenge` matches the server's most recent per-client nonce (replay defence). Check `origin` equals `signet::join_origin(<this connection's channel binding>)`, which the server computes from its OWN transport. Reject on any failure.
   - **Join origin (protocol v63, audit fix B).** The origin is never sent by the server: `ChallengePacket` carries only `nonce_hex`. Client and server each build it from their own transport: `axenstax-join:tls-exporter:<64 lowercase hex>` where the hex is 32 bytes of the QUIC connection's TLS keying-material exporter (`quinn::Connection::export_keying_material`, label `EXPORTER-axenstax-join-v1`, empty context, computed once after the handshake: `network::channel_binding_of`), `axenstax-join:ws-host:<host[:port]>` over WebSocket (v66, next bullet), or `axenstax-join:unbound` on an in-process channel (`signet::client_join_origin` on the joiner). Both ends of one QUIC connection derive the same exporter even though certificate verification is skipped; a relaying host holds two TLS sessions with different exporters, so a signature it relays fails this check. The `axenstax-join:` scheme can never equal an `https://` web origin, so a join signature can never be replayed as a website login. An exporter failure yields `unbound` on that side, which then mismatches and fails closed. Before v63 the server supplied `https://localhost:<port>` and the client signed whatever it received; that was a signing oracle (see Spec 08 §9.0.1).
   - **WebSocket join origin (v66).** WS TLS terminates at the reverse proxy (Caddy), so there is no end-to-end binding on that transport. Instead a WS joiner binds its signature to the address it actually dialled: `axenstax-join:ws-host:<host[:port]>`, from the URL connected after any `axenstax://` or relay resolution (`ws_transport::connect_ws` reads it). It declares the same host in `JoinRequestPacket.ws_host`. **Normalisation** (`signet::ws_host`, one function both ends run): ASCII lowercase; internationalised names to punycode (via the `idna` crate already in the tree); one trailing dot stripped; the scheme's default port dropped (80 for `ws`, 443 for `wss`; the other scheme's default is kept); IPv6 in brackets in canonical form; `user@`, a path in the host, or a port outside 1–65535 refused. **Server check** (`hosted_server`, before identity resolution, for every WS join — guests included, because the identity proof is signed over it): re-normalise the declared host (never trust the client to have done it); if the host is not one of the server's public hosts, refuse with the generic `auth event origin mismatch: this server expects to be reached at its public address. Reconnect using the address its operator gave you.` (the refusal goes to an unauthenticated peer, so it never names a configured host; the joiner's dialled host and the configured list go to the server's own log, `ws_host::WsJoinRefusal`); otherwise the expected origin is `axenstax-join:ws-host:<host>` and the auth event's origin must equal it exactly (the existing strict check). An empty declared host is refused ("didn't say which address it connected to"). **A server with a WebSocket listener and no public host refuses to boot** and says what to set (2026-11-01; there is no override, and a LAN IP or `localhost` is a valid value), and `PublicHosts::admits` on an empty list refuses. Under the Docker image the entrypoint waits for an address instead, console up, since the wizard or dashboard can supply one. **Public hosts** (`server_main`): every `--public-host <name[:port]>` (repeatable; each may be a comma list), else `AXENSTAX_PUBLIC_HOST` (comma list), plus `AXENSTAX_DOMAIN` when set. An entry without a port admits only the default ports (80/443, which the origin omits), the server's own `ws_port` and 8443 (the Caddy front), so one domain is reached as `wss://d/ws`, `wss://d:8443/ws` and `ws://d:6767` but not on any other port; an entry with a port admits only that port, and `:80`/`:443` also admit a join that dialled the default port. **The scheme is not part of the origin**, so a `:443` (or port-less) entry also admits a plaintext `ws://d` join on port 80 and a `:80` entry also admits `wss://d`. **Non-unique entries** (RFC 1918, 100.64/10 CGNAT, loopback, link-local, IPv6 ULA, `.local`/`.lan`/`.home.arpa`/`.localhost`/`.internal`/`.home`/`.corp`/`.intranet` names, single-label names; `ws_host::is_globally_unique`) are accepted, because the dedicated server is WS-only and LAN joins must work, but a relay on the joiner's own network can hold the same address, so they are not relay-protected: the boot log warns `not relay-protected: <entry> is not unique to this server` for each (`ws_host::boot_messages`). A bad entry refuses to boot. The first `--public-host` / `AXENSTAX_PUBLIC_HOST` entry stays the advertised one (connect-string, Server Card). **Residual:** a server with no public host accepts any `ws-host` origin, so a relay can still replay there; it logs once at boot `WebSocket joins are not relay-protected: set --public-host (or AXENSTAX_PUBLIC_HOST) to the address players use to reach this server`. A relay on the same host name as the server is caught only when it uses a port the entry does not admit (a port-less entry admits 80/443/`ws_port`/8443), and a relay holding a non-unique entry's address on the victim's own network is not caught at all. In-process channel transports stay `unbound`. The web-login oracle is closed on every transport. Owner decision and threat row: Spec 08 §9.0.1 (T-JOIN-RELAY).
   - **Challenge shape.** The client only signs a `nonce_hex` of exactly 64 lowercase hex characters; anything else fails the join before the bunker is asked (defence in depth: the oracle is narrowed to the one shape a real host sends).
   - **Server-identity proof is channel-bound too (v63).** The `JoinAcceptPacket.server_identity` proof (Track 3, the pinned-operator `#op=` check) is the runtime key's signature over `challenge_msg(client_nonce, origin)` with `origin = "axenstax:server-identity:v1|" + join_origin(<own transport's binding>)` (`server_identity::proof::server_identity_origin`). The host builds it from its transport, the client verifies it over its own. Before v63 the origin was the bare constant, so a relaying host could forward a pinned client's nonce to the real host and hand the real proof back: the client showed "verified operator" while talking to the relay. Now the forwarded proof carries the other leg's exporter and fails (`BadChallengeSig`). **WebSocket (v66):** the proof is signed over `"axenstax:server-identity:v1|axenstax-join:ws-host:<host>"`, with the host the server accepted (the checked, re-normalised declared host) and the client's own dialled host. A server with public hosts only signs for its own address, so a relay M that forwards a pinned client's nonce gets a proof for H's address, which the client (who dialled M) refuses — this is why the public-host check applies to guest joins too. On a server with no public host, a relay that declares its own address still obtains a proof that verifies (the residual).
2. **Handle-credential check** (when present): verify the kind-31000 Schnorr signature against `handle_credential.pubkey`. **Must equal `auth_event.pubkey`** — this binds the handle to the identity that just authenticated. Extract the `display-name` tag value → that's the handle.
3. **Naming ladder (gap-audit T2-8, 2026-10-06; supersedes the old `"Player <short_pubkey>"` fallback — no hex is ever shown; amended 2026-12-02, Tier 3 S11b S12a-01, owner ruling R5).** `hosted_server::verified_display_label` picks the label a *verified* joiner is known by in the world, first usable wins: (a) the `display-name` of the joiner's signed kind-31000 credential (§1.8.1 step 2, already parsed — not re-parsed); (b) the typed `JoinRequest.player_name`, a **display fallback only, never trusted** — the generic `Player` the native client sends by default counts as "no name"; (c) a short npub, `npub1abcd…wxyz` (first and last four bech32 characters; it is the identity itself, so untagged). **The host's contacts-book name for a joiner is HOST-ONLY.** It is never a rung of this ladder: the label above is what every other player is told (the `Joined` event, chat, the roster, Place standing), so a pet name the host chose for a child must never reach another persona. The host's own panels may still show the book name through a host-local label (`friends_ui::connected_label`, by persona); before 2026-12-02 rung (a) was the host's book (`contacts::load_local_book`, read per verified join), which leaked that name to every other player. **Anti-impersonation rule: every self-asserted name — (a) or (b) — ALWAYS carries the short npub tag `-<npub suffix>` (4 bech32 characters), whether or not it collides with anyone, and every guest (no `auth_event`) ALWAYS carries ` (guest)`.** No two players therefore render identically — case, zero-width and lookalike tricks included — without any confusables table. The tag is a readable label, not a security boundary (four characters are grindable); the full npub is in the inspect view. Every candidate is sanitised (`sanitise_handle`: control, bidi and zero-width characters stripped, 32-character cap) first, and a name is refused (treated as absent) if it is empty, contains a run of 16+ hex digits, or starts like an npub (`npub1…`) — for guests too (a guest with such a name is plain `Player (guest)`). Two guests with the same name are numbered (`Sam (guest)`, `Sam (guest) 2`). The inspect view still shows the full copyable npub. Clients can attach a credential on a subsequent packet if the user sets a name post-join.

#### 1.8.2 Handle Staleness and Supersession

Kind-31000 credentials carry an `expires` tag (Signet-app sets a one-year default) and may be superseded by a newer credential signed by the same persona (`supersedes` tag points at the old credential's event ID). The server:

- Accepts a credential whose `expires_ts > now`.
- Rejects one that has expired — treat the player as "unnamed" or prompt a re-fetch.
- Does NOT walk the supersession chain on join — it trusts the client to send the newest credential they hold.
- (Post-alpha) May periodically re-query `wss://relay.trotters.cc` to pick up supersessions a client hasn't sent, invalidating cached handles if the credential was revoked.

#### 1.8.3 Ban Enforcement

Bans are keyed on **persona pubkey**, never on handle. A misbehaving player who renames themselves is still banned; a legitimate player who happens to pick a taken handle is not. The `ServerPlayer` record stores `pubkey` as primary key; `handle` is a presentational field derived from the current credential. A block or a removal from the allowlist also reaches a player already seated: `HostedServer::set_access_policy` re-runs the decision over every joiner past its handshake when the policy changes.

#### 1.8.4 Current State — BRIDGE (Phase 4 to remove)

> **SUPERSEDED (audit 2026-10-04).** Everything in this subsection describes the Phase 3 state. Phase 4 landed at protocol v49 (2026-06-16): `USE_SIGNET_AUTH` is retired, `player_name` is a display fallback only, and the verify path is policy-driven (`hosted_server::resolve_join_identity`). Kept for history; Spec 08 §9.0.1 is current.

`JoinRequestPacket.player_name: String` is still **client-asserted** on the wire. Phase 3 of `docs/foundations/2026-04-20-engine-signet-auth.md` (delivered 2026-05-03) added the new fields *alongside* `player_name` and bumped `PROTOCOL_VERSION` 2 → 3, but the verify path is gated on a compile-time `signet::USE_SIGNET_AUTH` const that ships at `false`. Today the server still uses `player_name` (bounded 32 bytes and control-char-stripped per the Batch A protocol hardening); the new fields arrive as `None` from every existing client and are ignored.

Current shape (Phase 3 — what's on `main`):

```rust
pub struct JoinRequestPacket {
    pub protocol_version: u32,
    pub player_name: String,                                    // BRIDGE — Phase 4 removes
    pub auth_event: Option<crate::signet::SignetAuthEventWire>, // None today
    pub handle_credential: Option<crate::signet::SignetCredentialWire>, // None today
}
```

Plus a new `ChallengePacket { nonce_hex: String }` (packet tag 50) — emitted server-side on every remote-connection accept so the client has a nonce to sign once the flag flips. The server-side `ChallengeTable` (30 s TTL, cap 128, single-use consume) and `verify_join_signet_auth` helper exist on `main` and are unit-tested; they're just unreachable.

Phase 4 (the BRIDGE removal) is:

```rust
// Phase 4 — flip USE_SIGNET_AUTH=true, then:
// - delete `player_name: String` field.
// - delete the 32-byte/control-char checks (now unreachable: §1.8.1 owns naming).
// - server derives `ServerPlayer.name` from the verified handle_credential.
// - PROTOCOL_VERSION 3 → 4 (real on-wire change, second bump in this rollout).
// Trigger: remote players go through Signet auth on connect, not just at
// website login. See docs/spec/08-security-anti-cheat.md §9.0.1.
//
// Held back for the tester multi-client playtest before flipping the flag.
```

#### 1.8.5 Open Questions

- **Server-fetched vs client-submitted credential**: `JoinRequest` above has the client attach the credential (fast, no server relay dep). Alternative: client sends only the pubkey and the server fetches kind-31000 from `wss://relay.trotters.cc` (single source of truth, handles revocation naturally). Hybrid (client sends, server async-revalidates) is a third option. Decision when multiplayer auth lands.
- ~~**Per-server challenge nonce lifetime**~~ — **resolved 2026-05-03**: 30 s TTL + cap-128 single-use table (`signet::ChallengeTable`). Re-issue for an existing connection key is permitted (covers reconnect inside the TTL window); new keys above cap are refused with a 429-equivalent log line.

#### 1.8.6 NP-fallback policy

Players whose auth event arrived via Signet's NP-fallback (signalled by `fromNP=true` on the redirect-back from `mysignet.app`) are signing with their real-name key rather than a persona. The server's `JoinRequest` handling must reject these auth events with a friendly error:

> "This server uses persona identities for player privacy. Open Signet, switch to a persona, and rejoin."

Rationale: persona-as-identity is a privacy invariant across the AxeNStax stack (see `docs/spec/08-security-anti-cheat.md §9.0.1`). Accepting NP auth events would leak real-name keys into chat, leaderboards, and cross-server activity. The rejection is advisory on the alpha request-access page (admins can still approve NP signups if they understand the tradeoff); it is hard-enforced at `JoinRequest` time.

Today this signal is only carried on the website's `/auth/callback` redirect (not in the `signet-verify` relay response). Once multiplayer auth routes through Signet on join, the corresponding `SignetAuthEvent` must gain a `fromNP` flag, and §1.8.1 verification must reject events with that flag set.

### 1.9 Online Play by Contact (peer-to-peer NAT traversal)

**Implemented 2026-09-06.** Design:
`docs/superpowers/specs/2026-09-06-online-play-by-contact-design.md`. This
supersedes §1.7's "platform-operated STUN server" and "TURN-like relay operated
by the platform" for personal-tier hosts: **AxeNStax operates neither.** STUN is
two public servers; there is no forwarder in this version, and when one exists it
is operator-run software, never ours (CLAUDE.md red line 2).

**Identity.** A player's address is their Signet persona npub. Signalling is
signed by a per-install **runtime key** the persona attests once — a kind-30420
event (`server_identity::attestation`) carrying the tag `role=player`; `role`
absent still means a server delegation. The attestation travels inside the
encrypted payload and is never published, so a relay cannot correlate a runtime
key to a person.

**Signalling.** Two ephemeral kinds, both NIP-44 sealed runtime-key to
runtime-key and `p`-tagged to the recipient:

| Kind | Name | Direction | Content |
|---|---|---|---|
| 20900 | `join-offer` | joiner → host | `Offer { v, session, persona, attestation, bearer?, protocol, candidates, sent_at }` |
| 20901 | `join-answer` | host → joiner | `Answer { v, session, persona, attestation, accepted, reason?, protocol, candidates, world_name, sent_at }` |

Verification, in order: outer signature; kind + decrypt + parse + `v == 1`;
attestation valid, `role=player`, and naming **the outer signer**; the payload's
`persona` equal to the attestation's signer; `sent_at` within ±120 s; `session`
unseen. Any failure is a silent drop. Since the 2026-12 security review: sealed
content over 16 KiB (`payload::MAX_SEALED_CONTENT`) is refused before it is
decrypted, and a `session` that is not exactly 32 lower-case hex characters (what
`new_session_id` makes) is refused before the replay guard remembers it, for
offers and answers alike. The host remembers an event id for its repeat filter
only once the event's signature holds, so a copy with a broken signature,
delivered first by one relay, cannot have the genuine copy dropped as a repeat.

**Relay sockets (2026-12 security review).** The rendezvous worker keeps one
socket per relay on one task. Each socket reads frames of at most 512 KiB and
holds at most 256 KiB unsent; every send to a relay must finish within 2 s, or
that socket is dropped and redialled with a growing backoff, so one relay that
stops reading cannot stop the others being read. The QR pairing wait
(`signet-nip46-client`) treats a refusal as non-final: anyone who can see the
app's `#p` filter can send one, so the wait goes on until the signer echoes the
secret or the timeout, which then reports the last refusal seen. A handover
continuation lookup skips a relay that runs into a limit of its own (more than
16 candidates, more than its 512 KiB share of the operation's 4 MiB, an oversized
frame) and keeps the others' answers. Join by operator npub
(`server_resolve_native`) gives each relay 3 s to connect and 5 s per query,
keeps at most 32 events a query, and ends the whole resolve by 10 s.

**Join by operator npub never holds the frame (2026-12 security review C7).**
Until then the press waited on the lookup's channel on the game thread, so the
window froze for up to 10 s. Now (`game_loop/npub_join.rs`, native only) the
press hands the lookup to one worker thread, which keeps its own one-thread
runtime for later lookups and runs one lookup at a time, and the game polls the
answer channel in every full lobby frame (`GameState::poll_npub_join`), after
that frame's input: after the menu's egui pass (the Cancel click), the
controller's Back (`pad::lobby_nav`) and the lobby's press, never at the top of
the frame, where the lobby's 50 ms frame cap (`last_menu_frame`) returns before
any input is read (independent re-review, blocker 1). Outside the lobby the
attempt is let go unread at the top of the frame.
Meanwhile the lobby shows a "Connecting…" window (`MenuDialog::Connecting`):
"Looking for <npub1…>'s server…", "This can take a few seconds." and Cancel. The
operator is named by a short npub only, never a contact-book name: a book name
can have come from a host (an invite's world name kept as the contact's name),
and the row does not say which. Cancel, Escape and a controller's Back close it
and leave the player on the lobby page they pressed Join on.

One join at a time across every way in: a join by npub, an address (`ws://`,
`wss://`, `axenstax://` URL), a room code, a LAN room or a Keep pressed while a
Fray join, an online join or preparation, a seat, a world waiting to be entered
or a join by npub is under way is refused after its own household and sign-in
checks and before anything is dialled ("Couldn't join <address>: something else
is still connecting. Try again once it has finished." for an address or npub;
"Something else is still connecting. Try again once it has finished." for a
room code, LAN room or Keep, whose link is never shown). A contact or invite
join (`start_online_prep`) keeps its own one-preparation-at-a-time rule. An
answer that arrives once one of
those has appeared, so this path never replaces another join's client. While
an attempt runs, a tapped link waits (`launch_links::Busy::online`), and the
modal window takes the lobby's input. A new attempt replaces the old one. The
window carries its attempt's id, and an attempt whose window is gone (or shows
another attempt) is dropped unread; dropping it drops the channel's receiver,
so a cancelled or replaced lookup's late answer has nowhere to land and can
never start a join, and sets the attempt's cancel flag, which the worker checks
every 50 ms: the lookup future is dropped with its relay sockets and the worker
moves on. (A DNS lookup tokio has handed to its blocking pool runs to its end
there; nothing waits for it.) An answer is never acted on in the frame it is
read: it is held and acted on at the next full lobby frame's poll, and only if
the window still shows that attempt, so a whole frame's input (an egui Cancel
click, a controller's Back, Escape) always comes between and a Cancel pressed
the frame an answer arrives wins; a frame the cap cut short acts on nothing. Besides the lookup's own 10 s, an attempt ends at `ATTEMPT_CAP` (12 s)
with "Couldn't join <address>: the server couldn't be found in time."; the
deadline is checked before an answer is read, so an answer read after it is not
taken. When the lookup's answer is acted on, everything after it is the old
path in the old order: the first endpoint, the join's arm asked again (D-R16),
the dial under the sign-in generation the press was checked under (D-R13,
D-R18), the visit's arm set on the client, My Servers written only on the
verified `JoinAccept`; the world is then entered as a join on the lobby's next
frame, as a Fray join is (`pending_online_world`; it is taken as that same
frame's landing, and no poll runs in a frame whose press opened a world). A failed lookup or a refusal
shows the same `join_failure_notice` line as before.

The dial itself never blocked (`ws_transport::connect_ws` connects on its own
thread), but it had no bound: a server that accepted TCP and never finished
the TLS or WebSocket upgrade held the join until the loading screen's 90 s
`JOIN_ACCEPT_TIMEOUT_SECS`. The client's DNS lookup, TCP connect, TLS and
upgrade now share `WS_CLIENT_CONNECT_TIMEOUT` (20 s, counted from the start of
the dial; longer than the server's 10 s `WS_HANDSHAKE_TIMEOUT`, whose clock
starts only once it holds the TCP connection, so a slow mobile or TLS link is
not cut off). Past it the transport closes and the loading screen says it could
not reach the host; the client thread shuts its runtime down without waiting
for a DNS lookup still on the blocking pool, so the close is seen at once. This
bound covers every native `ws://` / `wss://` join, not only joins by npub. The
loading screen's 90 s wait for `JoinAccept` (which covers a signer approving on
a phone) is unchanged and overlaps it.

**A Gate Cancel drops a landed client with its host.** The Travelling screen's
Cancel drops the joined client (`GameState::drop_remote_client`) and, with it,
the host that client verified (`joined_host`) and that host's continuation, as
letting a lobby join go already did; before, a Cancel taken the frame a contact
landed left the old host identity for a later join to inherit.

**The contact join's stream open is bounded.** After the connect race is won,
the client opens its game stream and writes the hello (`network::open_game_stream`).
That wait had no bound: a peer that finished the QUIC handshake but never granted
a stream (or credit for the hello) held the contact join in its connection phase
for ever (keep-alives kept the connection open), and with it the one-join-at-a-time
guard. It now ends at `STREAM_OPEN_TIMEOUT` (10 s, the wait the server gives the
same stream) with an error, which `OnlineJoin::poll` turns into its ordinary
"couldn't connect" failure; the other QUIC client path
(`network::connect_to_server_with`) shares the bound.

**Admission.** Contacts at Kin or Kith are admitted. A 16-byte invite bearer lets
one person into this hosted world until it expires: the first persona admitted with
it owns it, may present it again until `expires_at` so a dropped connection doesn't
lock them out, and any other persona presenting it gets the same silence as someone
with no invite. A call that is refused or explained (old build, full world) doesn't
use it up. It makes nobody a contact: no row is written on either side, in the book
or in the mirror (`profile/contacts.json`), and it grants nothing in any other world
or hosting session. In chat a guest is `Stranger`, the lowest tier `comms.rs` has, so
at the safe `Approved` default no line passes between a guest and anyone in either
direction. The owner's claim lives only in the `OnlineHost` and dies with it, like a
root host's bearer. A world handed to a new host is the one exception, see "World
handover": the bearer travels and its owner does not, so on the new host the first
persona to present it owns it there. **Ken does not admit** — it is
hear-only in `comms.rs` and is not a key to the house. Only `ProtocolMismatch`
and `Full` are ever answered; every other refusal is silence. The runtime
attestation is minted by the act of pressing **Host online** (one bunker tap);
an unattested-but-signed-in player can still press it, and only a signed-out
player sees it greyed out. The host's allowlist is **the host's own persona**
union contacts at Kin/Kith union the personas this session has admitted by
bearer (a session entry, written nowhere, not pruned at the bearer's `expires_at`:
expiry ends admission at the offer gate, and the entry ends with the hosting
session or a block), and it always reaches `HostedServer` as `Allow::Only`, never `Allow::Open`:
the QUIC socket can be dialled directly, past the relay offer gate, so this list
is the only thing that refuses a signed-in stranger who found the port, including
on a first-ever host with no contacts and nobody admitted yet.
A contact removed from the book, or downgraded below Kith, leaves
the allowlist and this session's admissions on the next book push and is removed
if seated; somebody a bearer let in stays for this session until blocked. A
Signet snapshot that has gone stale or been disconnected adds nobody, so a seated
friend who was only in the book through Signet is removed the same way, with the
allowlist reason, on the push that follows; they can come back once a sync has them
in the book again. A Signet block beats every source. If the Signet files can't be
read (a read error, or a damaged file set aside: `signet_contacts::SignetRead`), that
is not the same as having no Signet: a running host keeps the blocks it last applied,
the book has no Signet rows, and no new world can be hosted until the player reconnects
Signet (Disconnect clears the files; a new pairing replaces them; a sync replaces a
damaged snapshot). An explicit Disconnect or a revoked snapshot still lifts blocks at
once (D12). A world handed to a new host does not carry the
old host's blocks: blocks are the persona's Signet state, and the new host starts
from its own (`start_online_host` reads them before the first offer).
Pressing **Host online** on a world already hosted
online does not restart anything: it mints a fresh invite and copies the new link.
So does `/online copy` when the current link has already let somebody in; the Online
panel says so. A fresh invite retires the previous bearer for everyone it has not
admitted: its owner keeps it, in that link's own handover context, until it expires.
There is no way to revoke an issued invite before expiry beyond this, or to remove a
guest other than a Signet block.

**A new link and handover.** A guest who joined by a link can receive or follow a handover only
while that link's invitation is the host's current one: a handover is checked against the
invitation the guest joined on, and a new link changes it (a new invitation is a new lineage,
below). So after the host mints a new link for a second friend, the first friend's client declines
a handover proposal, and the host is told the other player may have joined on an earlier link.
Handing to the newest link's guest works. Whether a new link should change the invitation is an
open owner decision.

**Old mirror rows.** Builds before 2026-11-02 wrote `added_via: invite` rows at Kith,
on both sides, and on a visit relabelled a real contact's mirror row as an invite row.
`load_mirror` drops every such row and the next write leaves it off the disk. A
Signet contact is restored by its own snapshot row, whose tier and source a mirror
row can't change (`contacts::upsert`: an invite row raises, relabels and inserts
nothing, and Signet provenance outranks every other source). What is lost: a stored
runtime key on those rows, so that contact needs an invite link once more before
**Join** works, and a contact the player pasted and then visited, which can't be told
from an invite row and must be pasted again.

**Visits.** A join records `last_joined` and the host's runtime key only for a host
already in the book (`contacts::record_visit`), at `Stranger` under that row's own
source, so the visit grants no tier. A runtime key can only come from a verified
rendezvous and a Signet row never carries one, so a real contact's first invite join
is still what makes their **Join** button work. A host not in the book gets nothing
written.

**Reachability.** Candidates in priority order — `lan`, `v6`, `upnp`
(igd-next, 7200 s lease renewed hourly, released on stop), `stun` (RFC 5389
Binding Request; codec pinned to the RFC 5769 vectors) — all gathered on **one
already-bound UDP socket**, which is then handed to quinn
(`Endpoint::new(config, server_config, socket, runtime)`). Bind, UPnP mapping,
and STUN all run on a worker thread, never the frame thread; UPnP renewal and
removal likewise run off-thread against a pure schedule (retry 300 s, renew
3600 s, lease 7200 s). Both sides send 3 `AXNS-PUNCH` datagrams per candidate
100 ms apart, then the joiner races QUIC connects across all candidates
staggered 150 ms, first ALPN completion wins, 8 s deadline. **At most 8 of a
peer's candidate addresses are ever acted on** (`nat::candidates::parse_addrs`),
and never an unspecified, multicast or IPv4 broadcast address or port 0 (2026-12
security review), on both sides: the list arrives inside somebody else's ciphertext and both sides
send packets to every address in it, so an uncapped list would make either
machine a packet reflector. The STUN read loop carries an overall 1500 ms
deadline as well as a per-read timeout, so a continuous flood of junk cannot
stall preparation. A host runs at most 4 punch workers at once; an offer that
arrives while all four are busy stays queued for the next poll.

**LAN discovery is unaffected.** Hosting online does not switch the LAN
broadcaster off — a world hosted online is still announced on the local network,
so somebody in the same house joins it exactly as before, without an invite.
That announcement is LAN-local only, self-published, and reaches no directory
anybody operates, which is what keeps it inside CLAUDE.md red line 1.

**"Host Game" (Fray).** A Fray room has no allowlist (`Allow::Open`, sign-in required), and the contacts sync reaches it with no `OnlineHost` in the way: `game_loop::push_book_to_hosted_world` replaces its blocklist on every book push, so a Signet block takes effect at once and stops the player rejoining. An unreadable Signet keeps the room's blocks, and a room can't be started while it is unreadable (§1.9).

**The QUIC join is unchanged.** `ChallengePacket` → `JoinRequest` carrying the
persona-signed kind-21236 `auth_event` → `access_policy`. `PROTOCOL_VERSION` is
untouched; the `protocol` field in the offer exists only so a mismatch is
explained before a connect is attempted. `HostedServer.require_signin` stays
`true`, and the online host's allowlist is the host's own persona plus contacts
at Kin/Kith plus this session's bearer admissions.

**Relays — one list, the player's (2026-10-02).** The native app keeps a single
relay list, "Your relays" (`GraphicsSettings.online_relays`). Default:
`server_resolve::PUBLIC_DEFAULT_RELAYS` (`wss://relay.damus.io`, `wss://nos.lol`,
`wss://relay.primal.net`). **No AxeNStax-operated relay is a default anywhere**;
`relay.trotters.cc` is ours, and a player may add it, but the build never ships
it. The list is sanitised (wss-only, de-duplicated, at most 8, never empty), and
an untouched pre-launch list (trotters first) migrates to the public default on
load. Everything the app connects to on the player's behalf reads this list,
threaded in from settings rather than re-read in workers:

| Use | Relays |
|---|---|
| Rendezvous (kinds 20900/20901) | the whole list |
| Server Card / `axenstax://<npub>` resolution | the whole list |
| QR sign-in (`nostrconnect://`) | the first **3**, as repeated `relay=` params (keeps the QR scannable). mySignet reads every `relay=` in order and answers on the first it can reach, so the desktop listens on all three. |
| Signet contacts pairing (v2) | the **first** relay. The pairing URI carries exactly one `relay=`; Signet publishes its ack there. Later fetches use the relay the ack names. |
| Signed release feed (kind 30063) | the whole list. `tools/release/` publishes to the public defaults (plus trotters as an extra target). A player with no public relay left still gets the HTTPS update check; there is no hidden fallback relay. |

**There is no feedback relay set.** The game has no feedback channel (removed
2026-11-01); the fixed inbox relay set that `/bug`,
`/idea` and the status board used went with it, so every relay the native app
connects to comes from the player's own list.

The operator's NIP-46 pairing relay (`server_identity::DEFAULT_PAIR_RELAY`, also
the default admin-command relay) is the first public default, overridable with
`--pair-relay` / `AXENSTAX_PAIR_RELAY`.

The list is edited in `relays_ui` (native only): one row per relay with a remove
button (disabled on the last relay), an add field validated inline (wss://, no
duplicate, max 8), "Reset to defaults", and "Check" (a websocket connect per
relay, off the main thread, ~5 s timeout, ✓/✗ per row). It sits in its own
"Relays" section of the settings panel (opened from the pause menu, or from the
**Settings** button in the lobby header) and behind a "Relays" button on the
sign-in dialog, so relays can be chosen before signing in.
Changing the list while a sign-in QR is shown rebuilds the QR. The permanent
`test_integration::relay_defaults_lint` fails if any default or const relay list
names trotters; `world_room::FORBIDDEN_RELAY_HOST` (a prohibition) is the only
allow-listed entry.

**Not built here (deliberate):** relay/forwarder fallback, presence, web, voice,
NAT-PMP, Signet contacts import (waits upstream), multiple simultaneous hosted
worlds.

---

## 2. Packet Format

### 2.1 Packet Header

Every Axe'n'Stax packet (after transport-layer decryption) begins with a fixed 8-byte header:

```
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|         Sequence Number (16)          |    Ack Number (16)    |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|           Ack Bitfield (16)           | PktType(6) | Flags(2) |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

**Total header: 8 bytes.**

| Field | Bits | Description |
|-------|------|-------------|
| `sequence` | 16 | Sender's packet sequence number. Wraps at 65535. |
| `ack` | 16 | Most recent sequence number received from the remote peer. |
| `ack_bitfield` | 16 | Bitmask of the 16 packets preceding `ack`. Bit 0 = `ack - 1`, bit 15 = `ack - 16`. A set bit means that packet was received. |
| `pkt_type` | 6 | Packet type (up to 64 types). See Section 2.3. |
| `flags` | 2 | `0b01` = compressed payload, `0b10` = fragmented packet. |

Sequence number wrapping is handled with standard half-space comparison: `a > b` iff `(a - b) as i16 > 0` (treating the subtraction as signed 16-bit).

### 2.2 Payload Serialization

Payloads use **bitpacking** for frequently sent, latency-critical packets (entity state, input) and **bincode** for less frequent, structure-heavy packets (chunk data, inventory, chat).

| Packet Category | Serialization | Rationale |
|----------------|---------------|-----------|
| Entity state updates | Custom bitpacking | Minimum byte count per entity. Delta-encoded fields use variable-width integers. |
| Player input | Custom bitpacking | Fixed-size, sent every tick. 12 bytes typical. |
| Chunk data | bincode + LZ4 compression | Large payloads where compression ratio matters more than encode speed. |
| Chat, inventory, commands | bincode | Irregular, human-speed frequency. Simplicity over byte savings. |
| Protocol control (acks, keepalive) | Header-only | No payload needed. |

#### Bitpacked Entity State Example

A single entity position + rotation update, delta-encoded:

```
Bit layout (worst case 12 bytes, typical 4-8 bytes):
  [2]  presence_flags: which fields changed (pos_x, pos_y, pos_z, yaw, pitch, flags)
       0b00 = no change (skip), 0b01 = small delta, 0b10 = medium delta, 0b11 = full value
  Per changed field:
    Small delta:   [8]  signed 8-bit delta (1/256 block units = ~0.004 blocks)
    Medium delta: [16]  signed 16-bit delta (1/256 block units = ~256 blocks range)
    Full value:   [32]  absolute 32-bit fixed-point (enough for +-8 million blocks)
  [8]  yaw   (0-255 maps to 0-360 degrees, ~1.4 degree resolution)
  [8]  pitch (0-255 maps to -90 to +90 degrees)
```

### 2.3 Packet Types

| Value | Name | Direction | Reliability | Description |
|-------|------|-----------|-------------|-------------|
| 0x00 | `Keepalive` | Both | Unreliable | Empty payload. Keeps NAT mapping alive. Sent every 1s if no other traffic. |
| 0x01 | `AuthRequest` | C->S | Reliable | Authentication token + client info. |
| 0x02 | `AuthResponse` | S->C | Reliable | Session token + server info. |
| 0x03 | `ClientReady` | C->S | Reliable | Client capabilities, protocol version. |
| 0x04 | `WorldInfo` | S->C | Reliable | World configuration, seed, tick rate. |
| 0x05 | `Disconnect` | Both | Best-effort | Reason code. |
| 0x10 | `Input` | C->S | Unreliable | Player input for a single tick. As built: `PacketType::ClientInput` (`InputPacket`); its trailing appends in the version list above — v72 `mined`, v76 `events_applied` + `edit_hands`, v80 `use_tags`, v82 each `UseTag`'s `unfit`, v83 `UseKind::HangPrint` = 11 and a Plan's `used` as `WireItem::Plan` (§4.2e "Block-edit uses"). |
| 0x11 | `InputAck` | S->C | Unreliable | Server confirms processing of input up to sequence N. |
| 0x12 | `EntityState` | S->C | Unreliable | Batch of entity state updates. |
| 0x13 | `PlayerState` | S->C | Reliable | Full authoritative state for the player (position, health, inventory snapshot). |
| 0x14 | `BlockChange` | S->C | Reliable | Confirmed block mutations in the world. As built: `StateUpdatePacket.block_changes` (the server's world deltas, per client through `state_outbox`); v82 appends `refused_uses` beside them — the joiner's own use-tagged edits the server refused, each after its send-back (§4.2e "Block-edit uses"); v84 appends `attachment_changes` — the face attachments that changed in chunks the client holds (§4.2f "Face attachments"). |
| 0x15 | `BlockAction` | C->S | Reliable | Client requests a block placement/break. |
| 0x16 | `ChunkData` | S->C | Reliable | Compressed chunk payload. |
| 0x17 | `ChunkRequest` | C->S | Reliable | Client requests specific chunks (rare; server mostly pushes proactively). |
| 0x18 | `Chat` | Both | Reliable | Chat message. |
| 0x19 | `Inventory` | S->C | Reliable | Inventory delta or full sync. |
| 0x1A | `EntitySpawn` | S->C | Reliable | New entity enters client's interest area. |
| 0x1B | `EntityDespawn` | S->C | Reliable | Entity leaves client's interest area. |
| 0x1C | `SpectatorSnapshot` | S->C | Unreliable | Compressed snapshot for spectators (Section 8). |
| 0x20 | `Fragment` | Both | Varies | Fragment of a larger logical packet. |
| 0x30 | `ProtocolControl` | Both | Reliable | Version negotiation, capability exchange. |
| 0x31 | `Ping` | Both | Unreliable | RTT measurement (timestamp echo). |
| 0x32 | `TimeSync` | S->C | Unreliable | Server tick number + timestamp for clock synchronisation. |
| 0x38 | `DeviceInteract` | C->S | Reliable | Client asks the server to apply one right-click to the power device in a named cell: `{ pos: (i32, i32, i32) }`, 12 bytes. **Implemented tag** (`PacketType::DeviceInteract = 56`, protocol v62). |
| 0x39 | `Respawn` | C->S | Reliable | The joiner chose Respawn on its death screen. Empty payload — it asserts the wish only; the server respawns the player only if it holds them dead, at the spawn point it holds, and answers `PlayerEvent { Respawned { x, y, z } }`. **Implemented tag** (`PacketType::Respawn = 57`, protocol v67). See §4.2b. |
| 0x3A | `EntityAttack` | C->S | Reliable | A joiner swings at a server entity: `{ seq: u32, entity: u32, held_kind: u8, held_id: u16, held_full: WireItem, sprint, sneak, hotbar_slot: u8, events_applied: u32 }` (the last two v76: the swing's own slot, where the server's weapon wear starts, and the window events the client had applied). **Implemented tag** (`PacketType::EntityAttack = 58`, protocol v70). See §4.2d, §4.2g. |
| 0x3B | `EntityInteract` | C->S | Reliable | A joiner's one-shot right-click on a server mob — or, `InteractKind::LeadToPost { post: [i32; 3] }`, on a fence post (`entity` ignored): `{ seq, entity, kind: InteractKind, held_kind, held_id, held_full, hotbar_slot: u8, sneak, events_applied: u32 }` (`events_applied` v76). **Implemented tag** (`PacketType::EntityInteract = 59`, protocol v70). See §4.2d. |
| 0x3C | `InteractOutcome` | S->C | Reliable | The server's decision on one attack or interaction, to the asker alone: `{ seq, entity, kind: Option<InteractKind>, accepted, consume_held: u8, note: u8, window_event: u32 }` (`window_event` v76: the take or swing wear it is, 0 for none). **Implemented tag** (`PacketType::InteractOutcome = 60`, protocol v70). |
| 0x3D | `KillEvent` | S->C | Reliable | A kill credited to this player, to the killer alone: `{ victim: EntityKind, reason: u8, x, y, z, victim_flags: u8 }`; `reason` is a `kill_reason` code, `LAST_HIT` (0) or `NEAREST` (1). **Implemented tag** (`PacketType::KillEvent = 61`, protocol v70). |
| 0x3E | `ItemAction` | C->S | Reliable | A joiner's item action: `{ seq: u32, action: ItemAction }`, `ItemAction::Eat { hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem }`, `ItemAction::Sleep { bed: [i32; 3] }`, `ItemAction::Craft { grid: [(u8, u16); 9], table: Option<[i32; 3]> }` (unused since v75: ignored and tallied) , `ItemAction::Drop { hotbar_slot, held_kind, held_id, held_full }`, `ItemAction::GrantUnfit { event: u32, count: u8 }` (v76), `ItemAction::UseBlock { cell: [i32; 3], hotbar_slot: u8, held_kind: u8, held_id: u16, held_full: WireItem }` (v79), `ItemAction::Shoot { weapon: ShotWeapon, hotbar_slot, held_kind, held_id, held_full, yaw: f32, pitch: f32, charge: u16 }`, `ItemAction::PlaceCart { cell, hotbar_slot, held_kind, held_id, held_full }`, `ItemAction::Cast { hotbar_slot, held_kind, held_id, held_full }` or `ItemAction::Reel { … }` (v81), `ItemAction::PlanMinted { source: u8, x, y, z: i32, face: u8, hotbar_slot: u8, spent: WireSlot, plan: WireItem }` (v83), `ItemAction::Attach { x, y, z: i32, face: u8, hotbar_slot, held_kind, held_id, held_full }` or `ItemAction::Detach { x, y, z: i32, face: u8 }` (v84), `ItemAction::OpenGrave { x, y, z: i32 }` (v86), `ItemAction::CreativeGive { item: WireStack }` (v87) (append only: Eat=0, Sleep=1, Craft=2, Drop=3, GrantUnfit=4, UseBlock=5, Shoot=6, PlaceCart=7, Cast=8, Reel=9, PlanMinted=10, Attach=11, Detach=12, OpenGrave=13, CreativeGive=14); then `events_applied: u32` (v76). Shares its `seq` with `EntityAttack`/`EntityInteract`. Craft, Drop, GrantUnfit and PlanMinted are fire-and-forget (no outcome). **Implemented tag** (`PacketType::ItemAction = 62`, protocol v74; Eat and Sleep from v73, Craft and Drop from v74, GrantUnfit from v76, UseBlock from v79, Shoot, PlaceCart, Cast and Reel from v81, PlanMinted from v83, Attach and Detach from v84). See §4.2f. |
| 0x40 | `WindowOp` | C->S | Reliable | One inventory-window op a joiner's client applied: `{ op_seq: u32, op: WireWindowOp, digest: u32, events_applied: u32, touched: Vec<WireWindowSlot>, claims: Vec<(WireWindowSlot, WireSlot)>, client_ok: bool }` (`events_applied` v76; `touched` and `claims` v77, ≤ 122 each, in that order; `client_ok` v78, the client's own verdict), `WireWindowOp::Click(WindowClick)`, `OpenPlayer`, `OpenTable { cell: [i32; 3] }` or `SetAutoRefill { on: bool }` (append only: Click=0, OpenPlayer=1, OpenTable=2, SetAutoRefill=3; v77: OpenContainer { cell }=4, Container(ContainerClick)=5). Never answered, except an `OpenContainer` (by `ContainerOpened`) and a `Container` op that earns a correction (by a `WindowSlotSet`). **Implemented tag** (`PacketType::WindowOp = 64`, protocol v75). See §4.2g. |
| 0x41 | `ContainerOpened` | S->C | Reliable | The answer to a joiner's `OpenContainer`: `{ cell, kind: ContainerKind, slots: Vec<WireSlot> (≤ 72), furnace: Option<FurnaceView>, refused: Option<OpenRefusal>, window_event: u32, plan_stops: [Option<Offer>; 2] }` (`window_event` v78: an opened view is a numbered window event; 0 for a refusal). **Implemented tag** (`PacketType::ContainerOpened = 65`, protocol v77). See §4.2g. |
| 0x42 | `WindowSlotSet` | S->C | Reliable | Values for named container slots of a joiner's open container, and a correction's item delta: `{ op_seq_applied: u32, reason: u8, sets: Vec<(WireWindowSlot, WireSlot)> (≤ 122), furnace: Option<FurnaceView>, window_event: u32, take: Vec<(u8, WireStack)> (≤ 122), give: Vec<WireStack> (≤ 122) }` (`take` and `give` v78) — a correction of a container op, or a push of what changed in the open container. Never a whole window, never a player slot's value (v78). Every set is a numbered window event (v78; v77 numbered only a set of player slots). **Implemented tag** (`PacketType::WindowSlotSet = 66`, protocol v77). See §4.2g. |
| 0x43 | `InventorySync` | S->C | Reliable | `{ window_event: u32, slots: Vec<(WireWindowSlot, WireSlot)>, owed: Vec<(WireStack, u32)> }`, `slots` bounded by `MAX_WINDOW_SLOTS`. A numbered whole player-window replacement: 36 inventory, 4 armour, cursor, 9 grid slots, including explicit empty slots. Protocol v86. v88 (OC) appends `owed`: the correction debt the replacement carries, in live order, each item as a one-unit `WireStack` beside its `u32` units. The deserializer refuses the whole packet past `MAX_SYNC_OWED` (256) entries, or with a 0-unit entry, a count other than 1, a Plan (by kind or by full item), or two equal entries; a Sync the client can't read whole (refused by that deserializer, an entry that doesn't decode, or two that decode to one item) is a protocol error: nothing is applied and the client leaves with a reason (§4.2i).  **v89 (C3d run 6):** appends `station: Option<[i32; 3]>` (the table cell, `None` = the player's own 2×2) and `locks: u64` (bit i = slot i locked, slots 0–35; a higher bit is a protocol error). Every `Replace` (join, death, correction) carries both; a **Strict** client installs the lock mask and adopts the station (a table screen its window no longer has closes locally, no `Close` sent); a **Mirror** client keeps its own locks and station (run 7: Mirror unchanged), and so does a Mirror joiner's server copy when it applies the `Replace` (run 10, run-8 review LOW-D: a lock the player toggled before its client applied the join sync is served on the old base and must survive the `Replace`, as it did on `bdd4fe87`, whose `set_slot` never touched locks); auto-refill stays each copy's own. The server copy's `Replace` event carries the same send-time station snapshot as the packet (run 8, run-6 review LOW-2); in Strict its apply sets the copy's station to it, so a configuration op served on a base before the `Replace` (E pressed again within one round trip, a table opened in flight at death) is overwritten on both copies. A grid the `Replace` restores behind a closed screen is returned by a real `Close` at the next open, never discarded (run 8; Spec 05 "An open never discards grid items"). |
| 0x44 | `Action` | C->S | Reliable | C3d typed intent and `{ session: [u8;16], epoch: u32, seq: u64, life: u32, events_applied: u32 }`, maximum32 KiB. Identity is allocated before prediction. Wired in Strict (internally selected; Mirror the default): window `Click` (the server's shared `serve_op` transition staged on the raw window, result row reserved before the raw commit; a digest it doesn't reproduce, or a stack the marker projection can't carry exactly, is `Refused` with zero effect) and `Shoot` (Take and Wear reserved together, then the result row, before the one projectile). After every Strict commit the effective fold must prove zero: a breach tears the session down with a reason and is saved as it stands. Window configuration (`OpenPlayer`, `OpenTable` with the table grace, `SetAutoRefill`, which the client sends before any window action its digest covers) is staged on the raw window, digest-checked and committed after its result row. Shared containers (C3d, 2026-10-10): `OpenContainer` reserves the opened view as a numbered window event (count and owned bytes) and its result row before the container opens (a refused open is answered `OpenRefusal` with no effect and an Accepted row: the client predicted nothing); a container click runs the shared rule twice on the raw window, once on exactly the view the client predicted on (its digest must match, else `Refused`: no believed deposit, no durability swap, no claims) and once on the REAL container; the same effect commits both once, a contested slot (another player or machine changed a slot the click acts on, wholly or partly) is a terminal `NormalisedAcceptedNoop` with zero effect followed by the correction — a partial contest is whole-or-nothing (coordinator decision, 2026-10-10: conservative, the client corrects), never a partial commit; a push to a Strict joiner reserves its view first. A waiting container view counts its real bytes against the 2 MiB event budget, so it never blocks an unrelated reservation. A refused Autofill stages exactly the safe subset its client did (no change for `NeedsTable`, the grid and cursor returned for `Refused`). After every Strict commit, and at every staging, ONE predicate must hold: no correction debt, a `Complete` history, and every waiting Take payable. Edits on a Strict movement packet fail closed with a reason (never dropped silently). A numbered Take that a Strict copy applies short (at an action's boundary, an input's, the overdue valve or the cap) is an invariant breach, never log-only: the session is torn down through the one bridge with the obligation sentence (run 4). A Strict CLIENT that finds a legacy window op in its own flush (a reserving entry point was bypassed; the window may already show it) never discards it silently: no whole-window resync request exists, so it sends `Disconnect` and leaves the world with a plain sentence (`remote_client::STRICT_STRAY_CHANGE_REASON`; run 4). Window configuration touches no contents (run 4, run-3 review M1): it is staged independently of a waiting join or death replacement (the contents digest is not compared while one waits, and the obligation fold continues from the replacement's window, whose carried debt must be empty), and all of it (`SetAutoRefill`, `OpenPlayer`, `OpenTable`) is served while the player is dead or its death sync waits (run 5). **Stale-base and dead-body actions are superseded, not breaches (run 5, coordinator decision; run-4 review M1, LOW-1):** every other typed action that comes from a dead body, or whose base (`events_applied`) predates a whole-window `Replace` (the join or death sync) its client hadn't applied, gets the terminal `Superseded` fate and zero external effect — no window or container change, no projectile, no payment, no window event, no `ContainerOpened` — and is never torn down: the `Replace` overwrites what the client predicted on that base. This covers the `Close` a client sends when it dies with a chest open, any click or shot in flight at death, and a click, open or shot made before the join sync applies (tests in `hosted_server/c3d_superseded_tests.rs`). A stale base below a `Replace` the overdue valve already applied is superseded too (not `FellBehind`); any other unavailable base still is. **Every `Superseded` is corrected (run 6, coordinator rule after the run-5 review):** a stale base's correction is the `Replace` it predates; a dead body's action on a current base (after the death sync: Esc on the death screen with a crafting screen open, the table force-close after an early local Respawn) gets one fresh whole-window correction `Replace`, at most one outstanding per client. Configuration made before the latest `Replace` is served on the current copy without applying through its base, its digest skipped exactly then (run-5 LOW-2). In Strict, while the body is dead or a Respawn is unanswered, the client's crafting screen sends no `Close` (flicker only; the server rule is the guarantee). Since run 8 (run-6 review LOW-1) this is one gate inside `close_crafting` / `force_close_crafting` (and an open's return-the-grid `Close`), reached by Esc, E, the touch and gamepad pause and the table force-close; Esc on a frozen crafting screen pauses (Spec 05). Contest interleavings (run 5, run-3 review L4) are pinned with per-identity conservation over both windows, the chest, every grave and the ground: both joiners' withdrawals in one tick (one Accepted, one `NormalisedAcceptedNoop`), a deposit into a slot the other's push (still in flight) filled, and a chest broken between one joiner's commit and the other's click (`Refused`, nothing committed, the spill not repeated). **A container view counts what the client's mirror holds (run 5, run-4 review LOW-2):** the server's model of a Strict joiner's mirror (the opened view, every push, and `seen`) holds a Plan as its body-less placeholder (`container_window::strip_plan_body`; Plans stay in a shared container and digest content-free), never the real chest, so a host's large Plan costs the view its placeholder's bytes; a view that still doesn't fit the event budget is the open's typed refusal `OpenRefusal::TooLarge`, never a teardown, and conjures nothing: the open views a container whose block entity is still missing (a lazy chest) as the fresh one and creates it only after the view and the result row are reserved (run 11, `container_window::FreshContainer`; a push's view strips Plan bodies the same way, pinned by `c3d_strict_push_of_a_large_plan_counts_its_placeholder`); a Strict client sends its session-start auto-refill only once the join sync (event 1) is applied, otherwise with its first window action. Strict is selected only through `HostedServer::select_inventory_mode`, which refuses a `--no-lend` host (`StrictSelectError::NoLendHost`: its server mirrors the host's copy every tick, so a committed withdrawal would return to the chest); a dedicated server or a lending host may select it. Admission checks the same rule again (run 5, run-4 review LOW-4): an owning server that gained a local player after selecting Strict refuses a Strict join before `JoinAccept` with `StrictJoinRefusal::NoLendHost`'s plain sentence. The selector items carry `expect(dead_code)` while the operator flag remains unexposed; the locally accepted C3d partial delivery does not expose it or change the default. **What a refusal does (C3d run 12b, S1).** A refusal whose client prediction a `Replace` plus the cell send-back fully undoes is CORRECTED: a typed edit (every Drift), a personal click and a refused Autofill, a shot, `OpenPlayer`/`OpenTable`, and (run 14) `SetAutoRefill`: the `Replace` keeps each copy's refill setting, so the client, when its setting's `Refused` receipt retires (`RemoteClient::refill_refused`), sends the setting again on the corrected window (`CraftingUi::sync_auto_refill_joined`); since run 16 (run-14 review LOW-1) the client also sends it again as soon as a Strict whole-window `InventorySync` arrives while a `SetAutoRefill` is still unretired, so a click made between the `Replace` and its `Refused` receipt (held behind the chunk intake) is served on the corrected window instead of being refused a second time; the receipt then triggers no further resend when a later setting is already journaled. It commits nothing beyond its terminal `Refused` row, then one whole-window correction `Replace` goes to the LIVE player. That `Replace` takes no death flag (`death_replace` keeps meaning a death sync, which gates requests); the neutral "a correction waits" flag is `WindowEvents::replace_waiting`, and at most one waits. It is checked against the pending window events first (1024 events, 2 MiB; `window_events::strict_replace_fits` measures a `Replace` by its real owned heap: the boxed window, its Plan bodies and its carried debt). One that doesn't fit is never forced in: the connection is torn down (`FellBehind`). Run 13 (run-12 review LOW-1): its slot is reserved in the deque before it is measured (`window_events::reserve_strict_replace`), so queuing it can't grow the deque past 2 MiB and make the next honest action fall behind; both halves of the bound are pinned (`c3d_s1_correction_replace_past_the_pending_cap_tears_down`, `c3d_s1_correction_replace_past_the_byte_bound_tears_down`). A container `Correction` still waiting has no reservation measure, so a refusal's `Replace` beside it is a `FellBehind` teardown too (fail-closed). Run 13 (LOW-3; BRIDGE until S3 replay): at most 8 correction `Replace`s per seat in any 100 server ticks (`strict_admission::CorrectionRate`); the ninth is a `FellBehind` teardown naming the bound, with zero item effect. Run 14 (run-13 review LOW-3): a dead body's correction `Replace` shares that one per-seat bound and the reserved fit (`HostedServer::admit_correction_replace`), so a client that never respawns can't draw a whole-window sync per superseded action. Run 14 (LOW-5): every `FellBehind` teardown carries its own internal detail (logged; test builds record it and the tests assert it), the player reading the one sentence. Run 13 (LOW-2): a server window the marker projection can't carry (`StrictStageError::RawUnrepresentable`: its own raw window, or a waiting `Replace`'s) is refused, then torn down with its own sentence (`StrictTeardown::Unrepresentable`), since a `Replace` would ship the same window back; an unrepresentable result (an action's grant) is still a corrected refusal. **Still torn down**, committing nothing beyond the terminal row, through one bridge function, the player reading a plain sentence (`strict_admission::StrictTeardown`): a container open or click refusal and the contest (a `Replace` carries no container view), and a reservation at a cap (1024 pending events, 2 MiB, the unacknowledged result history). Each Strict seat counts its refusals as stale-world (a real Drift only, run 13: run-12 review LOW-5) or other (a rule, a mismatch, a typed `Unsupported` edit, a break that doesn't yield that way on the very cell the client saw; run 14, run-13 review LOW-4, decided: run 15, run-14 review LOW-2, revised: only a different block id in the server's cell makes that break stale-world, a meta-only difference is a rule refusal; the bucket follows the client's `old`, so a modified client can steer it, measurement only) in `strict_admission::RefusalTally`, logged in the departure line beside `PossessionTally` and never counted as cheating (Decision 19's measurement, Q15). Mirror never reaches any of it (every typed handler is gated on `strict_slot`), and a Mirror client fails closed on any recovery carrier (`RemoteClient::receive_recovery`). **Typed block edits (run 6):** a plain placement or a mined break is an `Edit` action, judged from the server copy of the joiner's window at the action's boundary, never from the claimed hand or `MinedBlock.tool`: a placement must be held in its historical hotbar slot (else `Refused`, zero effect: no block, no event, the predicted cell sent back); a break's drop tier is the tool in that slot (none = bare hand). The client predicts both (placement with auto-refill, the tool's wear), so their window half is staged and committed on the raw window exactly as a click is; only the break's yield is numbered (`Grant` events, reserved with their packets and the result row before the world changes). The world half is the same code Mirror runs. Untagged emptying edits are `Refused`; a typed creative, same-block, door-placing (a plain `Edit` naming a door: a door goes as one `DoorPlace`, Decision 20) or non-yielding edit is a server `Unsupported` refusal, corrected (Q11, below); only use-tagged edits still pause. **Drift first (run 10, run-9b review MEDIUM-1):** the server's `judge` (given `Received`: the cell's meta and the cell as its client saw it) runs the Decision 19 Drift check before the same-block and non-yielding checks. A client sends an edit typed only when its own world judged it Place or Break, so a received placement onto its own block, or a received mined edit onto its own result or onto a block that yields nothing (air, a fluid, fire), means the cell changed since the client acted: a leaf the server decayed, a block another player mined, a crop someone harvested. It is a Drift `Refused` (typed row, its cell sent back), never an `Untyped` pause; the client's own classification (`received = None`) is unchanged. **Drift is exact (run 11, run-10 review LOW-1, LOW-2):** the `Edit` carries the cell as its client saw it (`old`: block id and meta), and a different block id in the server's cell is Drift: gravel fallen into a mined leaf's cell, a crop replanted or grown a stage (stages are block ids), a door or another block in a placement's cell. **Ids only (run 12, after the run-11 review):** meta counts only for a block on `strict_edits::DRIFT_META_BLOCKS`, empty today (no Place or Break outcome reads the cell's meta, and meta the server changes without a broadcast, such as a leaf's, must never make an honest edit Drift; doors, typed in run 18, are not on it: a break's pair comes from the server's own meta; an open/closed bit never), and for a placement AIR and water are one replaceable class (no Drift between them). A typed crop harvest writes the server's own cell meta on its replacement, never the client's `change.meta` (Mirror still believes it: Spec 05). The `Edit` layout is pinned byte for byte (`action_wire::c3d_wire_edit_layout_is_pinned`). **Refusal correction (C3d run 12b, S1):** a refused `Edit` (every Drift included) no longer tears the session down: its send-back reaches the client, its `Refused` row is retained and ONE whole-window correction `Replace` puts the client's window back (`HostedServer::queue_live_correction_replace`). Every in-flight action after it has an older base, so it is `Superseded` with zero effect and its cell sent back (BRIDGE: the suffix is superseded, not replayed, Decision 16, until S3's recovery bundle and replay). A typed `Unsupported` edit (Q11: the server's cell or mode changed under the client) and a break whose yield can't be carried (Q12) are refusals too, corrected the same way. **Reach (run 10, MEDIUM-2):** an edit's reach bonus comes from the server copy of the edit's slot (a Reach Claw there gives +2.0), in both modes, never from the claimed hand. **The client half (run 9):** a Strict client's plain placement and mined break never ride the movement packet: the game loop's place and break arms (`GameState::take_for_placement`, `GameState::break_route`, `strict_edits.rs`) judge the edit on the client's own window with the server's rule (`strict_edits::judge`, shared) and, for a Place or Break, reserve ONE numbered `Edit` before anything is predicted (as a click is: the recipe holds the slot, the initial sources the window half changes and the digest of the window it predicts; the action's footprint is the cell), then predict with the same window halves the server stages on raw R (`place_window` = `take_placeable_from_hotbar`, auto-refill included; `break_window` = `use_tool_at`, a broken tool removed), then send. A break is reserved before its cell changes and its tool is worn there, not after. The placement's meta is one pure rule (`placement_meta::placement_meta`) computed before the reservation, and the place arm writes the same value (Mirror unchanged). A failed reservation changes nothing (the block isn't placed; the break restarts). `Edit` carries no wire digest: the client's prediction is pinned against the server's staging by a test (`c3d_client_edit_prediction_is_the_server_staging`: the recipe's digest equals the server copy's raw window right after it served the edit). Mirror goes through exactly the old path. The paused classes (creative, same-block, non-yielding manual break, use-tagged) still ride the movement packet in Strict and close the session until recovery lands; doors are typed since run 18 (`DoorPlace`, a door break as a Break `Edit`, `ToggleBlock`: see Doors below). **Run 9 (run-6 review LOW-3):** a `Superseded` `Edit` (a dead body's, or one on a stale base) also sends back its predicted cell and a door's pair (`send_back_refused_edit`), so it is corrected in the world as well as the window; every `Edit` result row (`Accepted`, `Refused`, `Superseded`) carries the edit's cell, and a door's pair, as its `cells` (Decision 12's server-known footprint). **Typed shot, client half (C3d run 13):** a Strict client's bow or slingshot shot is ONE typed `Action` (`ActionIntent::Item(Shoot)`), never the legacy `ItemAction` request: `GameState::send_shot` routes it through `strict_requests::route_shot`, which sends the session's auto-refill setting first (as before an edit), records the request in `joiner_actions` (its `seq` names the outcome; the in-flight ammo claim stays), then reserves the action BEFORE anything else changes (recipe: the weapon's hotbar slot, the weapon and the digest of the window it was made on; no cells) and sends it. Nothing is predicted: the ammo and the weapon's wear change only when the server's `ItemActionOutcome` (its numbered Take and Wear) arrives, applied through the same `joiner_actions` path as Mirror's. A shot the server's copy can't pay (`MissingPayment`: no ammo there) is a refusal, corrected by the live `Replace`, never a teardown. Mirror routes `ShotRoute::Legacy` and sends the legacy request byte for byte. Tests: `hosted_server/c3d_client_shot_tests.rs`. **A Mirror seat's deferred typed action is never overtaken (C3d run 23, run-22 review LOW-1):** while a Mirror seat's typed action (a door toggle past the item budget) waits in its server action queue, the inbound loop reads nothing more from that client this tick (`HostedServer::typed_action_waits`); the next tick serves it first, so a later input (an edit that breaks the door) never lands before the click. **Typed eat, creative give and power-device right-click (C3d run 24):** a Strict client's eat (`ItemAction::Eat`) and creative give (`ItemAction::CreativeGive`) are ONE typed `Action` each (`ActionIntent::Item`), routed by `strict_requests::route_item` from `GameState::send_eat_request` / `request_creative_give` (one `route_item_request`), and a right-click on a toggle-class power device is ONE `ActionIntent::Device { cell, hotbar_slot }` (`strict_requests::route_device`, no request record), each inside its `NoPrediction` bracket ("eat", "creative give", "device"); Mirror sends the legacy `ItemAction` / `DeviceInteract` byte for byte. None of the three predicts anything (the food goes and the body is fed by the server's answer — the client's eat cooldown only paces its clicks; a give lands by its numbered `InventoryGrant`; a device flips by the broadcast), so all three are in `predicts_nothing`, and an eat's or a give's refused receipt releases its request record. The server (`hosted_server/strict_item.rs`): an eat reads the food from the server copy's NAMED slot (slot ≥ 9, a claim that disagrees, or no food there → corrected `Rule`); Mirror's judge (`judge_eat`: not hungry, inside the eating cooldown) is a world fact — `ItemActionOutcome { accepted: false, note }` and a `Refused` row alone; else a `Take` of one from the named slot is staged and reserved with the result row before Mirror's meal (`item_actions::eat`, the cooldown). A give in a world that isn't Creative (`NotHere`; an operator can change the mode under the client) or into a bag with no room (`InventoryFull`; both copies agree and nothing was predicted, so a held give on a full bag never draws on the correction bound) is a world fact with its note; an unreadable stack or a Plan stack of more than one is a corrected `Rule`; else one `Grant` (a Plan as its private marker) is staged, reserved and sent numbered, then the outcome. A device right-click is refused as a world fact (no row correction) for Mirror's rules — play mode and plot (`remote_may_touch`), reach, no toggle-class device there — with the reach of the server copy's item in the named slot (a Reach Claw there counts; Mirror's DeviceInteract stays flat), else the shared `power::interact_device` runs on the server's world and its `Accepted` row carries the cell. A Strict seat that sends the legacy `DeviceInteract`, `ItemAction` or `EntityInteract` is still torn down with the `Untyped` reason (`c3d_client_strict_seat_sending_a_legacy_packet_is_refused`). **Run-24 review (C3d run 25):** a Strict creative give into a bag with room for only part of the stack grants what fits, as Mirror's `grant_to_joiner` lands what fits; the rest is not granted (only no room at all is the `InventoryFull` world fact). A Strict device right-click has Mirror's own per-tick limit (`MAX_DEVICE_INTERACTS_PER_TICK`, 2, the counter Mirror's `DeviceInteract` uses), not the item counter. A toggle-class device whose `power::interact_device` returns `None` (a kind added without its arm) refuses the right-click as a world fact, never panicking the host on a joiner's packet (`c3d_client_strict_device_without_an_interaction_is_refused_not_a_panic`). **Typed Q-drop and sleep (C3d run 25):** a Strict client's Q-drop is ONE typed `Action` (`ActionIntent::Item` carrying `ItemAction::Drop`, the claim read before the take), reserved by `strict_requests::route_drop` BEFORE the hand changes (recipe `DropRecipe { slot, digest-after, sources }`, no cells), then the predicted take (`Inventory::take_one_from_hotbar`), then the send; Mirror's legacy drop is unchanged. A drop is the one PREDICTED item action, so it is not in `predicts_nothing` and every refusal is corrected (one `Replace`). The server (`hosted_server/strict_drop.rs`) reads the server copy's NAMED slot: a slot ≥ 9, a claim that disagrees, an empty slot or a Plan (a joined client keeps a Plan, with a toast) is a corrected `Rule` refusal; the take is staged on the copy (`window_events::stage_strict_edit`, no numbered event: the client already made it), then the result row, then the copy committed, a drop-bucket token spent and the copy's real item (a tool whole, with its wear) thrown from the server's body. Mirror's bounded belief (the believed-units bound, `drop_believed`/`drop_refused`) is never reached from a Strict seat: the copy pays or the drop is refused. Pacing is Mirror's drop bucket by DEFERRAL: a typed drop at the queue head waits until the bucket holds a token, never refused for it (`c3d_client_strict_nine_quick_drops_wait_for_the_bucket_and_are_all_served`). A dead body's drop is superseded with a correction, as any predicted action. A Strict client's sleep is ONE typed `ActionIntent::Item` (`ItemAction::Sleep`) through `route_item` inside a `NoPrediction` "sleep" bracket: it claims and predicts nothing (the spawn is set by the accepted outcome), so `Sleep` is in `predicts_nothing`. The server (`serve_strict_sleep`) shows the night calendar the clock first, then Mirror's `judge_sleep` (no bed, out of reach, not night, slept tonight) → Mirror's outcome note and a `Refused` row, uncorrected; else the result row, then Mirror's `serve_sleep` (spawn at the bed, healed) and the accepted outcome; no window event. Tests: `hosted_server/c3d_drop_sleep_tests.rs`. **Typed entity interactions (C3d run 23):** a Strict client's feed, tame, shear, milk, Lead on, off or on a post, pet command and mount are ONE typed `Action` each (`ActionIntent::Interact`, the `EntityInteract` packet's body), never the legacy request, which tears a Strict seat down: `GameState::send_interaction` routes them through `strict_requests::route_interact` (refill setting, `joiner_actions` record, reservation with recipe `{ slot, digest }` and no cells, send) inside a `NoPrediction` "interaction" bracket; Mirror sends the legacy request byte for byte. Nothing is predicted, so `Interact` is in `predicts_nothing` and its refused/superseded receipt releases the request record (`unanswered_request`). The server (`hosted_server/strict_interact.rs`, `serve_strict_interact`) reads the item from the server copy's NAMED hotbar slot, never the claim: a slot ≥ 9 or a claim that disagrees is a corrected `Rule` refusal (one `Replace`). Then the pure world-fact gate, Mirror's rules read without changing anything (the target alive, in reach and ahead of the server's body, or a parked cart or a fence post within block reach; `NotOnThisServer` where the world runs no animal life; the joiner already riding; the interaction cooldown): a `Refused` row alone, uncorrected, with Mirror's `InteractOutcome { accepted: false, note }` beside it. Then the accepted cost from the pure table `mob_interact::accepted_cost` (Feed, Tame, LeadAttach, LeadToPost: take 1; Milk: take 1 + grant a milk bucket; LeadDetach: grant the Lead; Shear, SitToggle, Mount: nothing; pinned against the runs by `c3d_accepted_cost_is_pinned_against_the_runs`) is staged on the effective window as a numbered `Take` (from the named slot) and `Grant`s; a payment the window can't make, or a Shear whose named slot no longer holds shears of the same type and material once the pending events apply (a last-point pair worn out), is a corrected refusal; no other kind is refused for what a pending event did to the hand (run-23 review MEDIUM-1, run 24: a mount or a Lead removal right after a feed took the hand's last unit is served). A Strict mount on a steed or cart someone else rides is `MountTaken` before the cooldown is read, as Mirror answers (run-23 review LOW-3). The events and the result row are reserved, then Mirror's shared run (`run_joiner_interaction_with`, the server copy's item) decides and applies in one call: a refusal there (milk not ready, wool growing, not your pet, a mount taken, the food not wanted) abandons the reservation exactly and is the world-fact refusal above; an accepted run whose cost differs from the table is a fail-closed `FellBehind` pause. Accepted: the events commit, the `Accepted` row, Mirror's outcome naming the `Take` (0 when nothing is taken) and the grants. Tests: `hosted_server/c3d_interact_tests.rs`. **Typed entity attack (C3d run 15):** a Strict client's swing at a server mob is ONE typed `Action` (`ActionIntent::Attack`), never the legacy `EntityAttack` request: `GameState::send_entity_attack` routes it through `strict_requests::route_attack` (the refill setting first, the `joiner_actions` record, the reservation with recipe `{ slot, digest }` and no cells, then the send); nothing is predicted. The server (`hosted_server/strict_attack.rs`) takes the weapon from its own copy's item in the named hotbar slot (≥ 9 refuses, no fallback), never the claim: a claimed item that disagrees is a corrected `Rule` refusal, as a shot's is. Target, reach, facing, friendly fire and the swing schedule are the Mirror swing's rule, shared (`check_joiner_swing`); a swing it refuses has zero external effect (no damage, knockback, wear, schedule move or event) and, since run 16, is refused for a WORLD FACT the client could not know (out of reach or facing on the server's body, early on the swing schedule, a target gone or dead, its own pet without sneaking): its `Refused` receipt alone, no correction `Replace`, no tick of the correction bound and no suffix superseded, because the client predicted nothing for a swing (`ActionIntent::predicts_nothing`, the one table the server's `refuse_world_fact` requires, backed on the client by the observed `NoPrediction` guard; any other intent falls back to the corrected path). Such refusals are counted apart (`RefusalTally::world_fact`, "world fact (uncorrected)" in the departure line), never as a window mismatch, and still count against the per-tick item budget that limits typed swings (`MAX_ITEM_ACTIONS_PER_TICK`, 4, shared with shots; Mirror's swings use `MAX_ENTITY_REQUESTS_PER_TICK`, also 4). A swing from a dead body stays `Superseded` before the arm (zero effect, never torn down; a swing in flight at death predates the death sync and draws no further correction). A sword on its last point swung twice inside one round trip (the second made before the client applied the first's Wear, which broke it) names a weapon the server's effective window no longer holds: a corrected refusal (one `Replace`, numbered after the Wear, so both copies agree on the empty slot), never a teardown; the same for a bow or slingshot shot (run 16, run-15 review MEDIUM-3). A numbered `WearWeapon` resolves to the NAMED held slot when it holds the weapon's kind, and only otherwise to the single piece of that kind elsewhere (`joiner_actions::strict_wear_target`, one rule for swing and shot; run 16, run-15 review MEDIUM-1): a spare identical sword or bow in the bag never makes the wear ambiguous; it is ambiguous (fail-closed) only when the named slot doesn't hold the kind and several others do. A tool's wear is one numbered `WearWeapon`, reserved with the result row before the damage lands (`strike_joiner_swing`, shared with Mirror); a bare hand or a non-tool wears nothing. Caps tear down with zero effect, as a shot's. The answer is Mirror's `InteractOutcome` naming the Wear. Mirror is unchanged (damage from the claim, BRIDGE). Tests: `hosted_server/c3d_client_attack_tests.rs`. A typed attack or shot whose `Refused` or `Superseded` receipt retires on the client releases its `joiner_actions` record there (run 17, run-15 review LOW-2): no outcome will ever answer it, so a refused shot's ammo claim ends at once. **Run 17 (run-16 review LOW-1, LOW-2, decided):** a shot predicts nothing too, so it is in `ActionIntent::predicts_nothing` beside the attack, and a shot early on the server's shot schedule (beyond `SHOT_JITTER_TICKS`) is a world-fact refusal exactly like a swing's (its `Refused` receipt alone, no `Replace`); ammo or a bow missing from the server's copy, a claim that disagrees, a slot ≥ 9 or a non-finite aim stay corrected window-disagreement refusals. The table is backed by an observed guard: the game loop takes the joined window's digest before the swing and shot branches and checks it after them (`strict_requests::NoPrediction`, debug builds only — a release build computes no digest; a change is logged as an error and stops a debug build; the brackets' positions are pinned by `c3d_no_prediction_brackets_enclose_the_swing_and_the_shot` and the GPU bow test shows its bracket ran; the tests and the harness assertion that depend on the digests — `c3d_strict_no_prediction_guard_trips_on_a_predicted_swing_wear`, `..._on_a_predicted_shot` and the GPU bow test's bracket check — are `#[cfg(debug_assertions)]`, so `./check.sh --release` skips them rather than failing them, run-18 review M2), so a prediction added there can't ride the uncorrected path. **Known honest-client teardown until S3 replay:** a sword on its last point breaks on one swing, and before the client applies that Wear an identical-kind sword is granted into the freed slot; the next swing (claiming the old sword, which the server's raw copy still holds) passes the survivor check on the kind, but staging its Wear on raw and folding the pending Wear finds no unique piece (`AmbiguousWear`), so the seat is torn down (`FellBehind`, internal detail "Attack wear is ambiguous (AmbiguousWear)", zero effect), fail-closed by decision (`c3d_strict_last_point_sword_replaced_in_flight_by_an_identical_kind_is_a_known_teardown`; its no-grant twin is a corrected refusal). **Doors (C3d run 18, Decision 20):** on a Strict seat a door placement is ONE compound `ActionIntent::DoorPlace { bottom, facing, hotbar_slot }` (`strict_doors::place_door_joined` from `GameState::take_for_placement`, before the plain-edit route): the client reserves it with both halves as its cells and predicts one door taken (`place_window`, refill included) and both halves in its world; no `DoorUpper` coupon is sent. The server (`hosted_server/strict_door.rs`) requires TWO edit-budget credits before it runs (a door waits rather than running on the last credit; `DOOR_EDIT_CREDITS`), checks that the server copy's slot places a door (slot ≥ 9 refuses), derives both halves and their metas from the bottom and a horizontal facing (`strict_doors::door_halves`; a vertical or unknown facing refuses), checks reach and permission on the bottom from the server copy's slot (`validate_block_edit`) and permission without reach on the structurally derived top (`cell_permitted`: in the world, loaded, not bedrock, play mode, foreign plot, foreign economy block), takes ONE door, and commits both cells and one row (cells = both halves) together; any refusal has zero effect (no half, no cost). `DoorPlace` carries no `seen`, so a bottom that is no longer replaceable or a top that is no longer AIR is stale-world (an honest client sends it only after its own headroom check); every other refusal is a rule refusal. A door break is a typed `Edit` judged Break on the clicked half (`judge` no longer pauses an old door; a plain `Edit` placing a door stays a corrected `Unsupported`): it also takes two credits when the server's cell is a door, preflights the live matching pair's permission before anything (`live_door_pair`), and the shared `finish_edit_world` → `clear_door_pair` derives the pair and its attachments once (one door yielded). A door, fence gate or trapdoor click is a typed `ToggleBlock { cell, expected_block, hotbar_slot }` (a new send; on a Strict seat the refill setting first; `hotbar_slot` appended in run 19, v89 unreleased, pinned by `action_wire::tests::c3d_wire_toggle_block_carries_its_hotbar_slot`): the footprint (the primary, a door's other half, each horizontally adjacent door and its other half, at most 10 cells) is ONE shared rule (`strict_doors::toggle_footprint`/`toggle_metas`) the Mirror click, the Strict client's prediction and the server arm all call. Mirror keeps the as-built per-cell flip (`OpenRule::FlipEach`, byte-for-byte the old game-loop arm, pinned on nine layouts); a Strict seat uses the canonical bit derived once from the primary (`OpenRule::Canonical`): the two differ only where the footprint's halves already disagreed. The server preflights every footprint cell's permission (the whole click refuses if any companion is forbidden, e.g. the second door of a double door inside a foreign plot) and reach to the primary only, by an edit's rule with the server copy's item in the named slot (`validate_block_edit`: a Reach Claw there lengthens it; run 19, replacing run 18's bare-hand rule; slot ≥ 9 refuses); a different block id at the cell than `expected_block` is stale-world, anything else a rule refusal (run 15's rule). The meta changes are broadcast; the row carries the footprint; no window change, one item-action credit (`MAX_ITEM_ACTIONS_PER_TICK`). Door PLACEMENT and break refusals are corrected, NOT world-fact refusals: the client predicted the door (its halves, the door taken), so the affected cells are sent back as the server holds them and the `Refused` row is followed by one correction `Replace`. A refused TOGGLE (run 19, run-18 review M1, DECIDED) changes no window, so in both modes it is the `Refused` row plus a send-back of world cells only — the union of the server's footprint and every cell the client's own footprint could hold when it clicked a door (`strict_doors::toggle_sendback_cells`, at most 15) — with no `Replace` and no tick of the correction bound (Strict still tallies it); holding right-click on a refused door can't tear a seat down (`c3d_strict_held_toggle_in_a_foreign_plot_never_tears_down`). A superseded `DoorPlace` sends its halves back, a superseded `ToggleBlock` the same union, and a superseded toggle never queues a correction `Replace` in either mode (run 20, run-19 review LOW-2: a dead body's Strict toggle predicted no window; `c3d_strict_toggle_from_a_dead_body_costs_no_correction`). **Run 21 (run-18 review L3–L6):** a dead body's `DoorPlace` is superseded whole — both halves sent back, no door taken (`c3d_strict_door_place_from_a_dead_body_is_superseded_whole`). A Strict door break journals both cells the client predicts (the mined half and the pair derived from its own meta, `strict_doors::door_pair_cell`); the server's row carries its live pair (`edit_cells`), so journal and row hold the same union S3 recovery reads, and S3 takes that UNION as the action's footprint (`c3d_strict_door_break_journals_both_halves`). A joined client (Mirror and Strict) refuses a door whose top would stand above the world (`strict_doors::door_headroom_refused`, before the door is taken; before, `World::set_block` already wrote nothing above the world, so a Mirror client placed a bottom-only half door and sent a `DoorUpper` coupon for a cell outside it, and a Strict client's `DoorPlace` was refused `OutOfWorld` as a corrected `Rule` refusal, one correction per click (run-21 review LOW-1); the bound is `world::WORLD_HEIGHT`, never a literal, on the client and in the server's out-of-world checks (LOW-5), and the place arm's call is pinned by `c3d_game_loop_door_wiring_is_pinned` (LOW-2)); single-player keeps its AIR check alone. A `DoorPlace` on a creative world is refused as a `Rule` refusal, corrected, as every creative typed edit is (`judge`'s `Unsupported`; a creative client places its door untyped) — it used to be served and consume a door. A `DoorPlace` the server finds without room is counted stale-world by inference (an honest client sent it only with a replaceable bottom and AIR above), so a modified client can steer such refusals into that bucket — the same accepted, measurement-only steering as an `Edit`'s `old` (`RefusalTally` is not a cheating count); a top cell that became bedrock or a foreign economy block is reported `Rule`, since permission is checked before room. The game loop's door wiring is pinned by source position (`c3d_game_loop_door_wiring_is_pinned`: no `DoorUpper` coupon after a typed placement; `Canonical` on a Strict seat, `FlipEach` on a Mirror joiner). An ACCEPTED toggle also sends back the union less the footprint it broadcast (run 20, LOW-4: a door half or neighbour only the client's stale world held, flipped by its prediction, is put back; `c3d_accepted_toggle_puts_back_a_ghost_companion`); the union's neighbours are computed with checked arithmetic on the raw wire cell, so a crafted cell at the edge of `i32` can't panic a debug server (LOW-1). The held-click test is paced as the game loop paces it (a click every 8 ticks for 200 ticks, 25 refusals, no correction admitted; LOW-3). A joined client first checks what it can know (`strict_doors::toggle_preflight`: the play mode lets it toggle — every mode, run 20; the primary within an edit's reach with the held item) and shows a toast instead of sending or predicting; it does not check plots (it can't tell its own signed-in plots from others'). Doors are not on `DRIFT_META_BLOCKS`: a break's pair is derived from the server's own meta. The forbidden-companion case of a vertical pair (place or break) can't be constructed today (both halves share a column, and a door cell is no economy block), so the pinned forbidden-companion cases are an above-the-world top and a double-door toggle across a plot edge. Tests: `hosted_server/c3d_door_tests.rs`, `strict_doors::tests`. **Doors open for everyone (C3d run 19; run 18's Mirror finding fixed, the one sanctioned Mirror change):** before, a toggle was client-local in every mode (the click wrote its own world and sent nothing), so on Mirror and from a host the server and every other player kept the door as it was. Now a **Mirror joiner's** click is a typed `ToggleBlock` too (`strict_doors::reserve_toggle`, no refill setting: a Mirror seat keeps that on its own path), predicted locally by `FlipEach` exactly as before; the server (`HostedServer::serve_toggle`, the same arm as Strict, dispatched by `mirror_slot`: server-simulated and Mirror) applies the same `FlipEach` footprint to its world, validated with a joiner's block-edit checks except the play mode (run 20: `HostedServer::toggle_cell_permitted` on every cell — in the world, loaded, not bedrock, reach with the server copy's slot item on the primary only, the foreign plot and the economy owner; the play-mode rule is `strict_doors::toggle_mode_allows`, see below), broadcasts the cells to every player (and, lent, back to the host to remesh) and retires `Accepted`. A refusal sends the cells back as the server holds them (the joiner's door shuts again) and retires `Refused` with NO correction `Replace` (as Strict's now does; no Strict tally); a superseded Mirror toggle (a dead body only, run 20) sends its cells back with no `Replace` either. **A Mirror toggle is window-free (C3d run 20, run-19 review HIGH-1 and MEDIUM-1):** it reads and changes no window, so it neither checks nor moves the window boundary (no `FellBehind` teardown on its `events_applied`, no `apply_through`: the Mirror window order is exactly as before run 19, only the old paths apply events), and a live toggle whose base predates a whole-window `Replace` is SERVED, not superseded (nothing it predicted came from the window); and a Mirror seat's `Action` packet waits in its inbound queue while that joiner's legacy edits wait past the edit budget, as a FU4a request does (a door placed, then opened, is judged in that order). Known residue: a toggle already deferred on the item budget can still run after LATER edits; that touches the world only (a stale `expected_block` is refused and its cells sent back). Budgets shared (run-19 review LOW-5): Mirror toggles count against `MAX_ITEM_ACTIONS_PER_TICK` (4) with the seat's legacy `ItemAction`s (a busy tick can delay an `ItemAction` one tick; latency only), and a refused toggle's send-back (up to 15 cells) shares `MAX_SEND_BACKS_PER_CLIENT_PER_TICK` (64) with refused-edit send-backs (an unsent cell stays a ghost until it next changes). Run 21 (run-20 review LOW-1): an ACCEPTED door click costs send-backs too — its ghosts, the 15-cell union less the footprint it broadcast (at most 14: 13 beside a whole door, 14 when the server lacks the other half), sent every time even when the client already matches; they ride the shared broadcast, so every joiner hears them (about 15 cells × joiners in `StateUpdate` bytes per click), and four door clicks in one tick (the item budget) take about 56 of the 64, so a refused edit's send-back in the same tick can be skipped and stay a ghost until that cell next changes. Sending ghosts to the clicker alone is the open refinement. **A Mirror joiner's door click is never refused for its own unsent edits (run 22, replacing run 21's LOW-2 rule):** edits still waiting on the client (this frame's, an input carry-over, a queued request: `edits_unsent`) ride a later input, so a toggle sent at once would overtake them (a door placed a moment ago refused stale-world). The click is reserved and predicted (`FlipEach`) at once, exactly as on `bdd4fe87` where the door always opened on the clicker's screen, and the reserved `ToggleBlock` joins the client's ONE ordered queue (`remote_client::Request::Action`, `GameState::send_request`): sent now when nothing waits, else right after the input that carries the edits made before it (`take_queued_requests` / the order cut), never a second path. No toast, no lost click (`strict_doors::reserve_toggle_unsent`; test `game_harness_mirror_door_click_queues_behind_unsent_edits` drives a real carry-over and a queued request). Its header's `events_applied` is frozen at the click while the inbox waits; that is safe because a Mirror toggle is window-free on the server (HIGH-1). A click with no connection reserves an action that is never sent (the session is gone). The server's hold (MEDIUM-1) still covers edits already queued there. A toggle made before the client applies the join sync's whole-window `Replace` is served (`c3d_mirror_toggle_before_the_join_replace_is_applied_is_served`). Tests: `c3d_mirror_toggle_that_waits_past_a_window_boundary_move_is_served`, `c3d_mirror_toggle_made_before_a_replace_is_served`, `c3d_mirror_toggle_waits_behind_the_joiners_waiting_edits`. **A toggle is a use, not an edit (C3d run 20, coordinator 2026-10-12):** its play-mode rule is exactly the single-player toggle arm's, which has no play-mode gate (main `bdd4fe87`), so a joiner in Adventure (as in Minecraft's Adventure mode) and in Spectator opens and shuts doors, in both modes, and every player sees it; `strict_doors::toggle_mode_allows` is that one rule (exhaustive over `PlayMode`), asked by the client preflight and the server alike (run 19 had briefly refused Adventure/Spectator toggles as edits). Whether Spectator should toggle at all is an open owner question; it is kept as single-player has it. Tests: `c3d_mirror_adventure_joiner_opens_and_shuts_a_door`, `c3d_strict_adventure_joiner_opens_and_shuts_a_door`. A **host's** (and single-player's) click records each footprint cell's block and meta on its edits (`pending_block_changes`, `broadcast_change`), so a lending host's joiners hear it like any host edit (single-player discards them at the send). On a `--no-lend` host the owning server applies those meta-only edits through the local-slot path (no remote gates, the per-tick edit budget, a refused cell sent back to the host) — by reading, not tested (BRIDGE, deleted with the flag). Tests: `c3d_mirror_joiner_door_toggle_reaches_the_server` (un-ignored), `..._reaches_a_second_joiner`, `c3d_mirror_joiner_toggle_in_a_foreign_plot_is_sent_back`, `c3d_mirror_joiner_toggles_a_double_door_a_trapdoor_and_a_gate`, `c3d_strict_toggle_reach_uses_the_server_copys_slot_item`; GPU `game_harness_a_lending_hosts_door_toggle_reaches_a_joiner`, `game_harness_mirror_joiners_door_toggle_opens_the_servers_door`. **Accepted scope (2026-10-13, `c280f41f`):** entity interactions, eating, devices, creative gives, Q-drop and sleep are typed too (runs 23–25 above). Strict remains PARTIAL / PARKED. The eleven use-tagged edits, `GrantUnfit`, `UseBlock` (including campfire lighting), `PlaceCart`, `Cast`, `Reel`, `PlanMinted`, `Attach`, `Detach` and `OpenGrave` remain unsupported and fail closed before their effects; the hold intents have no client sender and a typed one closes with `Untyped`. Canonical recovery installation, durable-body release and suffix replay remain pending. Mirror remains the default; its shared door fixes are included in the local delivery. |
| 0x45 | `ActionReceipt` | S->C | Reliable | Exact action, terminal fate (`Accepted`, `Refused`, `NormalisedAcceptedNoop`, `CancelledNoop`, `Superseded`) and authoritative `included_events`. A coalescing barrier in the same world FIFO; retirement waits for actual prefix and event application. |
| 0x46 | `Recovery` | Both | Reliable | Session-scoped Prepare; counted Describe Begin/pages/End; frozen bundle Begin/pages/End/fence; Ack and death cancellation describe. Whole bundle2 MiB, page32 KiB; parsing never applies the world fence. Full recovery integration pending. |
| 0x47 | `AppliedActionAck` | C->S | Reliable | Session/epoch/life, terminal `through`, authoritative `included_events`. Sent after actual ordered receipt/world and event application. Releases only retained server result metadata and footprints; never settles window events. Current bounds must cover every removed result. Known superseded metadata is inert; foreign/future metadata fails closed. Supported dispatch and ordinary applied-result acknowledgement are included in the locally accepted partial delivery (2026-10-13); canonical recovery installation, durable-body release and exact suffix replay remain pending. Strict remains PARTIAL / PARKED and Mirror remains default. |
| 0x3F | `ItemActionOutcome` | S->C | Reliable | The server's decision on one item action, to the asker alone: `{ seq, accepted, consume_held: u8, note: u8, window_event: u32, wear_held: bool, bite_after: u16 }` (`item_actions::ItemNote`; `window_event` v76: an accepted eat's or block use's take, 0 for none; `wear_held` v79: an accepted block use wore the held tool — shears on a hive; v81 a shot's weapon, a catch's rod, flint and steel — as that window event; `bite_after` v81: an accepted cast's ticks until the server's bite). **Implemented tag** (`PacketType::ItemActionOutcome = 63`, protocol v73). |

> The tags above are the v1 design numbering; the implemented `PacketType`
> discriminants live in `game/engine/src/protocol.rs` and are the wire-stable
> ones. `DeviceInteract`, `Respawn`, the four MP-D2b packets
> (`EntityAttack` … `KillEvent`) and C2a's two (`ItemAction`,
> `ItemActionOutcome`) are listed at their **implemented** values because
> they were added after the engine existed.

**Authority model for `DeviceInteract`.** The packet asserts a cell and nothing
else. The host looks up the `PowerDevice` standing there, decides what a
right-click means for that kind (`power::interact_device` — the same function
the single-player client calls, so the two cannot drift), and the resulting
flips ride the ordinary `StateUpdatePacket.block_changes` broadcast back to
every client including the one that asked. Three gates, each dropping silently
as a block change does: the sender is a joined player; `pos` is inside the same
reach envelope block changes use (`hosted_server::block_change_within_reach`,
measured from the position the *server* holds for a server-simulated joiner);
and a **toggle-class** device is actually there (`power::is_toggle_class` —
Lever, Button, Plunger Detonator, Hand Crank, Mirror). A joined client applies
nothing locally, so the interaction is never double-applied; the host and
single-player take the local branch and never send the packet to themselves.
Fuelling a Steam Generator is deliberately **not** on this packet: taking the
unit would have to come out of the server's copy of that player's inventory,
and remote inventories are still client-authoritative — the server's copy is
a log-only shadow (§4.2e; CLAUDE.md known debt).

**What the broadcast does carry.** `World::apply_remote_block_change` is the one
place a client applies a broadcast block change — the joiner's loop and the
host's own consumption of its server's loopback both come through it — and it
does two things beyond writing the block id and its metadata byte. It folds a
Lever's latch bit out of the metadata and back into the `PowerDevice` standing
there (`power::sync_device_from_meta`; `hosted_server.rs` does the same for a
lever flip arriving as a same-kind meta-only change). And, keyed on the device
**kind** changing, it rebuilds the block-entity behind the cell: a broadcast that
replaces a power block with a non-power one drops the orphaned `PowerDevice`, and
one that puts a power block where this client had none registers it with the
facing off the metadata byte. That mirrors `hosted_server.rs`'s joiner-placement
arm exactly, including the key — a lit/unlit twin swap (generator, lamp, wheel,
turbine) is the same kind, so the device's fuel and charge survive it. Without the
removal a client kept a ghost source after the host broke a Lever, Wind Turbine or
Battery: its own sim held the run lit off a switch nobody could see and pushed
`CABLE_LIT` back up to the host.

**What is still NOT closed.** Every machine that has a copy of the world also
runs its own power sim (the dual-sim on CLAUDE.md's known-debt list), so the
broadcast has to be enough to re-derive device state locally — and for the
*device's own state* it only is for the Lever. A Button's momentary pulse, a Hand
Crank's `charge` and a Mirror's retroreflect-versus-turn distinction are **not**
in the metadata byte, so a joined client's own sim can still disagree about those
until something re-lights the region from the host. Two smaller residues sit
alongside: the kind-keyed rebuild above fires only when the block id actually
changes, so a broadcast that deletes a **Cable** (no block-entity, and therefore
no kind change) wakes nothing on the client — neighbouring lit cable stays lit
locally until the host's own follow-up `CABLE_LIT → CABLE` broadcasts arrive,
which they do, one per cell. And a broadcast that replaces a *non-power*
block-entity (a furnace, a chest) with plain air leaves that block-entity behind
on the client, exactly as it does on the server; nothing reads it, but nothing
collects it either. The authority model above is complete for *who decides*; it
is not yet complete for *who simulates*. The real fix is the one already
scheduled — stop running a second sim on the client.

### 2.4 Maximum Packet Size

- **Target MTU payload**: 1200 bytes (after transport headers, after encryption overhead).
- After Axe'n'Stax header (8 bytes), usable payload: **1192 bytes**.
- Packets that exceed 1192 bytes (primarily `ChunkData`) are **fragmented** at the application layer using the `Fragment` packet type (see Section 2.5).
- The server never sends IP-layer-fragmented packets. All fragmentation is application-managed.

### 2.5 Application-Layer Fragmentation

Large payloads (chunk data, full inventory sync) are split into fragments:

```
Fragment header (4 bytes, follows the standard 8-byte packet header):
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|     Fragment Group ID (16)    | Fragment Idx(6)| Total Frags(6)|
|                               |                | OrigType(4)   |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

| Field | Bits | Description |
|-------|------|-------------|
| `group_id` | 16 | Identifies which logical message these fragments belong to. |
| `fragment_idx` | 6 | This fragment's index (0-based). Max 63 fragments. |
| `total_fragments` | 6 | Total number of fragments in this group. |
| `original_type` | 4 | The packet type of the reassembled payload (allows dispatch before full reassembly is not attempted; reassembly completes first). |

Maximum reassembled payload: 63 fragments x 1180 bytes = **~72 KB**. This is sufficient for the largest chunk payloads.

Fragments of reliable messages inherit the reliability of the original packet type — each fragment is individually acked and retransmitted if lost.

### 2.6 Packet Compression

Payloads flagged with `compressed = 0b01` are compressed with **LZ4 (block mode)** before encryption.

Compression is applied selectively:

| Packet Type | Compressed | Rationale |
|-------------|-----------|-----------|
| `ChunkData` | Always | High compression ratio on voxel data (typical 4:1 to 10:1). |
| `EntityState` | Never | Already bitpacked to near-entropy. Compression overhead not justified for small packets. |
| `SpectatorSnapshot` | Always | Large aggregate payloads benefit. |
| `Inventory` | If > 64 bytes | Small deltas not worth the overhead. |
| Others | Never | Too small or too latency-sensitive. |

---

## 3. Reliability Layer

### 3.1 Reliability Classification

The protocol does **not** use TCP. Instead, it implements selective reliability on top of UDP/WebRTC unreliable datagrams using three delivery modes:

| Mode | Ordering | Retransmission | Use Cases |
|------|----------|----------------|-----------|
| **Unreliable** | None | None | Entity state, player input, keepalive, spectator snapshots |
| **Reliable Unordered** | None | Yes | Block changes, inventory updates, entity spawn/despawn, chat |
| **Reliable Ordered** | Per-channel | Yes | Authentication sequence, protocol control, chunk data stream |

### 3.2 Ack Mechanism

Every outbound packet includes the header fields `ack` and `ack_bitfield` (Section 2.1). These piggyback on all traffic — no dedicated ack packets are needed under normal conditions.

The ack bitfield covers 16 packets before `ack`. Combined with the `ack` field itself, each outbound packet acknowledges up to **17 recent packets** from the remote peer.

If no game data needs to be sent for more than **100ms**, a `Keepalive` packet is sent purely to carry ack information.

### 3.3 Retransmission

For reliable packets, the sender maintains an unacked buffer:

```rust
struct ReliableBuffer {
    /// Unacked packets, keyed by sequence number.
    pending: HashMap<u16, PendingPacket>,
}

struct PendingPacket {
    data: Vec<u8>,
    first_sent: Instant,
    last_sent: Instant,
    send_count: u8,
    channel: Option<u8>,  // For ordered channels
}
```

**Retransmission rules:**

1. A packet is considered lost if it has not been acked within `1.5 * SRTT` (smoothed round-trip time), **and** at least 3 subsequent packets to the same peer have been acked (fast retransmit).
2. If neither condition is met, retransmit after `2 * SRTT` (timeout retransmit).
3. Maximum retransmission attempts: **10**. After 10 failures, the connection is considered dead.
4. Retransmitted packets get a **new sequence number** (they are re-sent as new packets with the same payload). The old sequence entry is removed from the pending buffer.
5. SRTT is computed using Jacobson's algorithm: `SRTT = (1 - alpha) * SRTT + alpha * RTT_sample` with `alpha = 0.125`, `beta = 0.25` for RTT variance.

### 3.4 Ordered Channels

Reliable ordered delivery uses **logical channels** (0-255). Each channel maintains an independent sequence counter. Packets within a channel are delivered to the game logic in order; packets from different channels have no ordering relationship.

Predefined channels:

| Channel | Purpose |
|---------|---------|
| 0 | Connection lifecycle (auth, disconnect, protocol control) |
| 1 | Chunk data streaming |
| 2 | Block mutations |
| 3 | Inventory and player state |

The receiver buffers out-of-order packets per channel and delivers them once the gap is filled:

```rust
struct OrderedChannel {
    next_expected: u16,
    buffer: BTreeMap<u16, Vec<u8>>,  // Buffered future packets
}

impl OrderedChannel {
    fn receive(&mut self, seq: u16, data: Vec<u8>) -> Vec<Vec<u8>> {
        self.buffer.insert(seq, data);
        let mut delivered = Vec::new();
        while let Some(pkt) = self.buffer.remove(&self.next_expected) {
            delivered.push(pkt);
            self.next_expected = self.next_expected.wrapping_add(1);
        }
        delivered
    }
}
```

### 3.5 Flow Control

The sender limits in-flight reliable packets to a **congestion window** (`cwnd`):

- Initial `cwnd`: 32 packets.
- On successful ack: `cwnd += 1` (additive increase).
- On packet loss detection: `cwnd = cwnd / 2` (multiplicative decrease), minimum 4.
- This is a simplified AIMD scheme. It prevents the sender from overwhelming a slow or congested link.

---

## 4. State Synchronisation

### 4.1 Chunk Data Streaming

#### As built (v69, Phase B2a; v71, Phase B2b — 2026-10-07)

The design below (palette + RLE, view-direction priority, `ChunkRequest`) is **not** what shipped. What shipped: `chunk_push.rs` (server), `chunk_intake.rs` (joiner), `state_outbox.rs` (the shared queue). Chunks travel directly host → joiner on the game connection; nothing relays them (red line 2).

- **What a joiner is pushed.** Every chunk of every column within `R = min(render distance, server limit)` (Chebyshev, in columns) of the joiner's **server** body (§5.3: the authoritative position), all six `cy` of a column, nearest column first; the 3×3 round the body first of all — a column there that the server has not loaded holds back everything farther. The render distance is the joiner's **current** one: `JoinRequest.render_distance` gives the first, every `InputPacket.render_distance` the latest (`0` = unchanged; clamped to `RENDER_DISTANCE_MAX`, 16), and `R` follows it from the next tick. A column is planned **whole**: all its unsent chunks are queued together (the window and the tick's room are checked between columns, so the last column may pass them), so a joiner is never left holding half a column at the frontier. The server limit is how far it keeps columns loaded round a joiner: the dedicated server's `--sim-distance` (default 8), a host's joiner anchor `LENT_JOINER_SIM_DISTANCE` (8). Only loaded columns are pushed; an absent chunk in one goes as an explicit all-air chunk (about 50 bytes) — that is how a dug-out chunk reaches the joiner. `render_distance = 0` (not said) means the server limit. A join at the default is `17² × 6 = 1,734` chunks (rd 10 capped to 8); uncapped, rd 10 would be `21² × 6 = 2,646`.
- **Cost of a crossing.** A joiner that enters a new column is owed a row of columns, and they are encoded as its window allows, nearest first. The ten-guest hosted load (`docs/testing/hosted-soak.md`) times this apart from the rest of the tick and counts the chunks encoded. Measured 2026-12-13, pushing was a small part of even the slowest ticks: the bursts there came from the falling-block pass (Spec 05 §7.2, fixed). So there is no shared cache of encoded chunks and no cap on encoding beyond the window. The load also reports how long a walking joiner waits for a column after it comes into range.
- **Mode** (`--chunk-sync`, `AXENSTAX_CHUNK_SYNC`; `chunk_push::ChunkSync`), on the dedicated server and on a host (`--chunk-sync` on the game's command line): **`touched`** (the default since Phase B2b) pushes a column only when it differs from generation and sends a "local" note for the rest (see "Touched columns" below); `all` pushes every chunk in range (B2a). An unknown value is logged and the default kept. A joiner whose terrain generator differs from the host's (`ServerPlayer::worldgen_mismatch`) always gets everything, whatever the mode. So does every joiner of an **owning** (`--no-lend`) host: its server loads only round where hosting began and each joiner's 3×3 (§5.3.1), so a column in range might never be decided, and a joiner waiting for its verdict would show a hole there (`HostedServer::sends_notes`: notes need the dedicated server's streamer or a lending host's joiner anchors).
- **Touched columns** (Phase B2b; `chunk_verdict.rs`, server; `chunk_intake.rs`, joiner). **The verdict is per column** (`chunk_verdict::decide_column`): `Touched` if any chunk of the column differs from a scratch regeneration of that one column — blocks, the player-placed bits, and on the block cells `block_meta`, block entities (type, position and contents, compared as their serialized bytes: a looted worldgen chest is touched) and face attachments; light is excluded; an absent chunk equals an all-air one with no placed bit. The scratch is a fresh `World` with the server world's generation inputs (`World::generation_twin`: Workshop void, world type, flat floor, water depth) generating just that column with the server's own `BiomeGenerator`. Generation is order-independent and column-clipped (Phase B0, Spec 02 §5.2), so a fresh column matches; a feature that spilled across columns would read as a false `Touched` (safe: bandwidth only). **Measured 2026-10-07:** 0 of 405 columns false-touched on fresh worlds (5 seeds, the inner 9×9 of an 11×11 area generated nearest first, `chunk_verdict::tests::measure_verdicts`), and 0 of 169 columns round a joiner touched by a dedicated server's own simulation over 400 ticks (3 seeds; `test_integration::touched_columns::measure_touched_after_play`). A lending host's client-only systems (crops, campfires, hives, machines) were not measured: each column they write reads touched. **The cache is shared and monotonic** (`chunk_verdict::Verdicts` on `HostedServer`, one for every joiner, never persisted): a column with no verdict is compared once; any non-worldgen write marks it `Touched` for good. The `World` records the columns its setters edit (`World::track_edited_columns`, runtime-only, on for the world a hosted server pushes from and drained into the cache every tick): `set_block` and `set_placed` where they mark `persist`, `set_meta` on a change, every block-entity insert and removal, every `*_at_mut` block-entity accessor (a `&mut` handed out counts — conservative), and face-attachment set and removal; never `generate_column` (`worldgen_depth`), `insert_chunk` / `Chunk::from_wire_bytes`, or a save restore (`save::apply_world_save_state` runs under `World::without_edit_tracking`, so a column loaded from a save starts with no verdict and is compared once). The tick's broadcast block changes mark their columns too. A verdict survives the column's unload (its saved content cannot change while unloaded; a write-through to an evicted column still marks it). Raw writes to the side tables outside `World` (`block_entities.remove` beside a `set_block`, the `--no-lend` mirror) rely on the block change next to them. **Budget** (`chunk_verdict::VerdictBudget::for_server`): verdicts are computed lazily in `broadcast_state`, nearest first round each noted joiner's server body across all of them (ties rotate between joiners), only for loaded columns inside the push radius not yet sent whole — and, while a joiner's credit window is shut, only in its spawn ring. No new one starts once the budget's time has gone, and one always runs, so nothing starves. A **lending host** (its server tick runs in the host's own frame) allows 3 ms and at most 4 a tick (`LENDING_VERDICT_BUDGET`); a server that **does not lend** — the dedicated server, and a `--no-lend` host, which sends no notes anyway — has no frame to protect and allows 12 ms of its 50 ms tick and at most 16 (`OWNING_VERDICT_BUDGET`; B2b fix D2, after review MEDIUM-2; the count caps set from the release measurement below, B2b fix-2 N3). Time governs in both: each cap is what its time allows on a machine twice as fast. **Measured 2026-10-07 in a release build** (i5-1235U, 405 columns on 5 seeds, `chunk_verdict::tests::measure_check_costs`): **1.53 ms per verdict** on a fresh column (p95 1.75, max 1.82), and **1.94 ms** (p95 2.17, max 2.53) beside three side tables of 20,000 entries each, where `column_matches` probes every block cell of every chunk. A release build is no faster than the test profile's earlier 1.65 ms, because generation dominates. So a lending host's frame runs about 2 verdicts a tick (worst tick 3 ms plus one verdict, about 5.5 ms) and a dedicated server 7 to 8 (6 on a mature world; worst tick 12 ms plus one, 14.5 ms). The budget only paces how fast touched columns appear: the joiner shows its own generation meanwhile. A column with no verdict yet is neither pushed nor declared local; in the spawn ring it holds back everything farther, like an unloaded one. **Notes:** for each column within `R` the server sends either the column (pushed whole, as above) or a `ColumnLocal { cx, cz, hash }` note in the same ordered stream — the client's `interleave` orders it between the block changes around it — numbered and acknowledged like a push (it takes one credit-window slot). A note puts all six chunks of its column in the sent-set, so later changes to it reach the joiner, a drop report takes it out, and an overflow resync pushes the chunk. A column that becomes `Touched` while already local for a joiner is never pushed again for it: the change is sent as normal and lands on the joiner's own, identical, generation. **Fresh world, R = 5 (121 columns):** 121 notes, 1,089 bytes, against 1,539,170 bytes for `all` on the same world (`touched_columns::a_touched_mode_join_on_a_fresh_world_gets_notes_not_pushes`). **The joiner** learns the radius from `JoinAccept.chunk_note_radius` and centres it on its body as the server last reported it (the `JoinAccept` spawn until the first `StateUpdate`). **It generates its own terrain everywhere a single-player client would** — the streamer, the loading queue (`step_load`), the spawn-area pregeneration, the post-load void repair and the void heal — inside `R` too, before any verdict (B2b fix D1, 2026-10-07: the first build generated inside `R` only on a note, which left a void moat, rings 2..R, for 3.5-14 s on every join, teleport and first visit; review MEDIUM-2). **A note confirms a column:** one the joiner already generated is just marked local (it then counts among the columns it reports on letting go); one not generated yet is generated as usual. **A push replaces a column whole** (below), so a touched column can briefly show unedited terrain until its push lands — B2a's accepted behaviour. **A column generated before any verdict** (neither noted nor pushed) is not in the server's sent-set: on unload it is evicted or dropped like a single-player column and never reported; only noted or pushed columns are. Its loading screen still waits for the spawn 3×3 to be pushed whole or noted local (`ChunkIntake::decided`) — that is where a pristine flash would be at the player's feet — and generates a noted ring column on the spot. A block change for a column noted local that it has not generated yet generates the column first, through the full load path (`GameState::load_one_column`: restore-else-generate, light, water/lava/fire registration, wildlife, meshes), then applies — never a stray chunk (`ChunkIntake::generate_before`); so does a pushed chunk for such a column (B2b fix D3, review MEDIUM-1: an overflow resync pushes one chunk of a noted column with no change before it, and applied alone it left the column part-pushed and never generated, a 16×16 shaft of void with every later change to its other chunks conjuring a stray chunk; `ChunkIntake::generate_before_chunk`). A pushed column replaces whatever the joiner held there, its own generation included, every cy: the push carries all six chunks, an absent one as explicit air, so a local tree chunk above an area the server cleared is gone. **The column check** (B2b fix D4, review LOW-3; reworked by the B2b fix-review round, HIGH-1 and LOW-1..4). The fingerprint is static (`WORLDGEN_VERSION` + the bundled plan hash), so a generation that differs anyway would otherwise diverge silently, since a note is never overwritten by a push. **What the check catches:** a generation that differs from the server's for the same column inputs, run in isolation on both sides (a platform floating-point difference, e.g. an aarch64 Android joiner on an x86 host). **What it cannot catch:** a neighbour-order dependence, i.e. a column that generates differently with its neighbours present than alone. Both hashes it compares at the end are isolated generations (the server's scratch, the joiner's scratch confirmation), so such a column reads on the joiner as its own drift (held differs, scratch equals the note) and is kept without a word, and on the server it reads `Touched` and is never noted. Generation is order-independent and column-clipped by design (Spec 02 §5.2) and the verdict measurement found no case; the check is not a second guard for it. So each note carries `chunk_verdict::column_hash` of the column: SHA-256 over the six chunks' block arrays and player-placed masks (the `Chunk::wire_bytes` byte stream — each `u16` block, then each `u64` placed word, explicit little-endian — fed straight to the hasher by `Chunk::feed_wire_bytes`, no allocation), each after a presence byte, an absent chunk hashed as a bare one; light and side data are not in it; the first four bytes as a little-endian `u32`; pinned by `chunk_verdict::tests` (the allocation-free feed left the byte stream, and so every hash, unchanged). **The server hashes once a verdict, never a note:** `decide_column` hashes the scratch it already built and caches the hash with `Untouched` (`Verdicts::note_hash`). That is exact by construction — `Untouched` means live == scratch, and any edit since flips the verdict to `Touched` before a plan reads it — and it keeps a plan of up to 64 notes out of the lending host's frame. **The joiner's check is pending from the note.** It is queued once the joiner holds the column (`ChunkIntake::column_held`): at the note for a column already held, else on whichever path makes the column present — the streamer's stream-in (a restore from the evicted store included), the loading queue (`load_one_column`), both spawn-area pregenerations, the post-load void repair, and a column generated for a change or a pushed chunk. Queued checks run a few a frame (`ChunkIntake::run_checks` at the end of `apply_world_deltas`: `COLUMN_CHECKS_PER_FRAME = 16` column hashes in play, `LOADING_COLUMN_CHECKS_PER_FRAME = 128` on the loading screen, a scratch generation costing `SCRATCH_CHECK_COST = 63` more — **measured 2026-10-07 in a release build** (i5-1235U with SHA extensions, `chunk_verdict::tests::measure_check_costs`): one column hash **0.024 ms** (p95 0.029), one scratch generation and hash **1.52 ms** (p95 1.74), so a scratch is 63 hashes, and a CPU without SHA extensions hashes about ten times slower, where 63 over-charges, the safe side; so a frame in play does at most 15 hashes and one scratch, about 2 ms, and an R 8 area of 289 columns is checked in 18 frames, 0.3 s), except that a server block change for a column whose check is pending checks it first, synchronously, and so does a pushed chunk (an overflow resync) for one — **at most `FORCED_CHECKS_PER_FRAME = 8` distinct columns a frame in play, `LOADING_FORCED_CHECKS_PER_FRAME = 64` on the loading screen** (B2b fix-2 N3: before it the count was unbounded, and a lending host's snowfall pass in the second after a join, with up to about 289 checks pending, was one long frame). Since the 2026-12 security review (A5) a step that would generate a column first (a change, a pushed chunk or a view in a column noted local that the joiner does not hold) counts against the same cap, in ordinary streaming too and whether or not a mismatch was reported: a whole column load is the cost the cap bounds. When the cap is reached everything behind it in the stream, action receipts, rebase fences and pack and quest results included, waits for the next frame in order (fix round 2, R1-L8): a delay of a frame or a few, never a loss. `ChunkIntake::plan_deltas` lays the frame's stream out in order and lets through the steps up to the cap; the step that would force the next column's check, and every step after it, is carried to the next frame, in order (nothing overtakes a held step, so the stream's order is kept), and the first forced check of a frame always runs, so a held burst drains 8 a frame (289 columns in 36 frames, 0.6 s). Eight forced checks cost 0.2 ms typically and, only if every one found drift, about 12 ms; what they cost comes off the frame's queue budget. The count is conservative (a note earlier in the frame counts as pending), so a frame can hold a step it need not. A pushed chunk is checked before its packet counts (`ChunkIntake::check_before_chunk`, which brings an evicted copy back to check it): the push replaces what the column is checked by, and its pending entry is cleared only after that. So every noted column the joiner holds is checked before a server change or a push lands on it — except a copy sitting in the evicted store (an undecided speculative column the joiner edited, unloaded, then had noted), which a server change writes through to and which is checked when it comes back; the scratch confirmation below makes that order harmless, since a mismatch is judged on generation, not on the held copy. What lands after a check never re-runs it. **The check confirms a mismatch on a scratch generation** (`ChunkIntake::verify_local`): it hashes the column as held; on a match, done. On a difference it generates the column in scratch (`chunk_verdict::generated_column_hash`: `World::generation_twin` + `generate_column`, no world writes, no light, no registration) and hashes that, because the joiner may have written to its own copy since generating it — a joiner runs its own snowfall, fluids, fire, falling blocks and leaf decay (the dual-sim debt), its player's edits land on its world before they are sent, and a drifted copy survives an unload in the evicted store. **Scratch = note:** generation agrees and the difference is the joiner's own writes; the column is checked and kept as it stands (logged at debug; no switch, no warning, no report; `touched_columns::a_column_the_joiner_wrote_to_before_its_note_came_is_kept_without_a_switch`). **Scratch ≠ note:** a real generation difference. The joiner lets the column go (discarded and reported) and sets a sticky switch, `InputPacket.column_mismatch` (with the scratch generation's hash as `client_hash`), sent in every input for the rest of the session; from then on no column is checked — every pending check is cleared and the check is a no-op (B2b fix LOW-1), since the server pushes every noted column again. The server, on the first report from a joiner it has sent a note this session (`ClientChunkPush::noted_ever`; a report from one never noted — `all` mode, a push-only joiner — is ignored silently, B2b fix LOW-4: an honest client sets it only from a note; `touched_columns::a_mismatch_report_from_a_joiner_never_noted_changes_nothing`), logs the joiner, the column and both hashes with the shared fingerprint at warn (a determinism bug to report), puts that joiner in push-everything mode for the rest of its session (`ClientChunkPush::push_everything_from_now`; `HostedServer::sends_notes` is then false), and takes every column it has noted to that joiner out of the sent-set — all of them are suspect, not just the one — so the next plans push them whole, those inside `R` nearest first and the rest when back in range, and never held off. The switch is read before the input's drop reports, so the column the joiner let go of in the same input is pushed again at once. **A kept drifted column stays different from the server's** while the joiner holds it: its own writes stay on its copy (as they always did in a joined session's dual sim) and server changes keep landing on it. A local column is discarded when let go of, never kept evicted, so on return it is generated clean (or pushed, if touched meanwhile). A note for a column the joiner holds pushed chunks of is ignored (counted, not applied). A column noted local is let go of like a pushed one — on unload, and also when it was never generated before the joiner moved out of range (`ChunkIntake::local_not_loaded`), or it would stay "local" on the joiner while the server forgot it, and be generated on return before the server had decided it again. Pinned on a lending host too (`touched_columns::a_lending_host_notes_untouched_columns_and_its_own_edits_touch_them`): the host's own edit between two lend windows is tracked on its lent world and touches the column; a joiner that already holds it gets the change, a later joiner the push.
- **Payload** (`chunk_push::build_chunk_packets`). `compressed_blocks` = LZ4 (`compress_chunk`, `lz4_flex` size-prepended) of `Chunk::wire_bytes()` (u16 ids + the 512-byte player-placed mask, 8,704 bytes raw). Measured 2026-10-07: fresh terrain (4 seeds × 9×9 columns × 6) median about 2.3 KB, p95 about 4.0 KB, max about 4.4 KB per chunk; saved worlds (2,216 / 762 / 18 chunks) median 2.5 KB / 61 B / 61 B, max 4.3 KB / 3.2 KB / 507 B. Side data: the chunk's `block_meta` entries (`(cell, meta)`, `cell = x + z*16 + y*256` chunk-local), its render-visible block entities (sign text; item-frame item as the held-item `(kind, id)` pair + `WireItem`, rotation; campfire fuel / smoke / smoulder ticks and raid-warning tint), and its face attachments as render stubs (wallpaper block, blank blueprint, blueprint with its develop state only). **Never** a container's contents, an escrow, a vendor's stock, a grave or a plan. Not carried: drying racks, plots, rigs, waypoints and other world-level tables (exhibits ride `JoinAccept`). Side data belongs to a block, so only entries on a chunk's non-air cells are sent, and an all-air or absent chunk carries none (and costs no side-table lookup; the scans walk a table when it is smaller than the chunk's block count, else probe only the block cells — no per-chunk index, which the tables' many direct writers would let go stale). A chunk whose side data does not fit one packet (≤ `CHUNK_PACKET_MAX_BYTES`, 32 KiB — well under a tick's 48 KiB budget, so a chunk packet always fits after the tick's first packet) goes as several: the first carries the blocks, each continuation (empty `compressed_blocks`) more side data.
- **The sent-set and the filter.** A chunk is *sent* from the moment its push is queued. `broadcast_state` passes a joiner only block changes for chunks in its sent-set; a change to an unsent chunk is dropped for that joiner (the push carries it). Each tick a client's deltas are queued first and its new pushes after, from the world those deltas are already in: a change this tick to a chunk first pushed this tick is filtered and is in the snapshot; one to a chunk sent earlier rides after that chunk's snapshot. The host's own loopback slots are never filtered or pushed.
- **Pacing.** Pushes ride the client's outbox FIFO (§ "Bounded StateUpdates") as whole `ChunkData` packets in line with its deltas, inside its 48 KiB-a-tick budget, never first in a tick (the first packet carries the player positions); at most about one tick's budget is queued ahead (`QUEUE_AHEAD_BYTES`) plus the rest of the column that passed it (columns go whole), so the next tick's deltas wait behind at most that — a few ticks for a column heavy with side data, never a pile of chunks. **Nothing at the head of the queue can wedge it** (B2a review HIGH-1, 2026-10-07: a 45-56 KiB packet of a sign- or wallpaper-heavy chunk used to wait for room that never came, stalling every later delta and push for the session): when a chunk is next in line, the tick's first packet leaves it room — entity updates beyond the 8 KiB reserve take only what the chunk leaves — and a chunk that is at the head of the queue when the tick's drain starts always goes, even past the budget. So a tick sends at most the budget, or its first packet plus one chunk packet. A **credit window** bounds what is in flight: at most `CHUNK_WINDOW_PACKETS = 64` packets and `CHUNK_WINDOW_BYTES = 512 KiB` not yet acknowledged (checked between columns, so up to one column more); the client acknowledges cumulatively in every `InputPacket` (`chunk_ack`). The **spawn ring is pushed whatever the window** (review LOW-4): a loading joiner sends no input, so no acknowledgement, and a ring needing more than 64 packets (heavy side data) would otherwise have waited out the 30 s loading limit. The ring is 9 columns and moves only with the body, so this cannot flood a link; the transport's 8 MiB queue cap is the backstop. The server reads `chunk_ack`, `chunk_drops` and `render_distance` from every `InputPacket` it processes, before its finiteness and freshness checks. An input waiting past the read budget (10 packets a tick, or 64 while the client catches up; deferred, never discarded: §11.2a, FU1, FU3) has its `chunk_ack` and `chunk_drops` taken in the tick it arrives (review HIGH-2). The exception is an input carrying a column-mismatch switch the server has not acted on: it, and every input after it, waits its turn. Its `render_distance` is read when its turn comes. (FU1 verify N7, accepted: an early-taken drop can run ahead of an older waiting input's render-distance rise, which clears the hold-off, and cost one extra column push.) At about 2.3 KB a chunk a default join is about 4 MB and takes about 4 s at the budget.
- **Coalescing rule (the "Phase B rule").** A queued push is a snapshot at its place in line: no later change may be folded into a change queued before it. `ClientOutbox::push_chunk` removes the chunk's cells from the coalescing index, and entering backlog mode treats a queued push as a barrier for its cells. An overflow (past 2 MiB of block changes) drops the queued changes but keeps queued pushes (their bytes are not counted against the bound); the dropped changes' chunks are pushed again whole, before any new chunk (`take_chunk_resync_requests` → `ClientChunkPush::request_resync`) — those still inside `R`; one outside it leaves the sent-set and is pushed again with its column once that is back in range. A drop report cancels any pending resync of its column (review LOW-2: the client holds nothing newer to bring up to date).
- **Letting go.** When a joiner unloads a pushed column — or, since B2b, a column it was told is local — (beyond its render distance + 2) it discards it — chunks and side data, never into its evicted store — and reports it (`chunk_drops`, with its `chunk_ack` count then, so a drop older than a re-push cannot undo it). The report rides **every** input until the server has applied one that carried it — the joiner retires it once `StateUpdate.last_acked_input` reaches the first input that carried it (the stream is ordered and the server reads every input's reports, so by then it has read this one); `as_of` makes each repeat a no-op (review HIGH-2: a one-shot report lost to the packet budget left the server sending changes into a column the joiner had discarded, and never pushing it again). The server takes the column out of the sent-set: its changes stop, and it is pushed afresh when back in range. A column let go of while still inside `R` is **held off**: not pushed again until it has been outside `R` and come back (review MEDIUM-1), for at most `HELD_OFF_PLANS = 100` ticks (5 s), and never past a rise in the client's render distance (which clears every hold). **An honest joiner can drop inside `R`** (B2a verify NEW-1): before D2c-1, private cart rides left the server body at the start; the older text incorrectly described those as server cart rides. Server riding now moves the server body with its mount, so the push radius follows the ride. Two fixes: the joiner never unloads a pushed or local column within `render distance + 2` of its **server** body's column (`ChunkIntake::keeps_near_server_body`, centred on the body the last `StateUpdate` reported — the same position `OwnPrediction` reconciles against; unloading only, nothing is loaded or generated round it), so getting off finds them there; and the hold-off ends on its own, so a client that did let go (an older one, a render distance dropped and raised inside one server tick) gets them back within 5 s instead of holding a stale or void patch for good. The hold-off stays as defence in depth against a push → unload → drop → push churn (a stale render distance, a body that drifted from the server's, a hostile client) — bounded now, not stopped. Backstop: the server forgets chunks more than `max(R, render distance) + 2 + FORGET_SLACK (4)` columns from the body without a report (a client that holds one then has a stale copy until it comes back in range).
- **The sent-set dies with the connection**: it is reset whenever a slot is attached, joined or released.
- **Joiner intake** (`chunk_intake`, cross-platform). `RemoteClient` queues every `ChunkData` packet with the number of block changes that arrived before it — never trimmed (the old 256-packet cap dropped the rest silently); a server past `MAX_QUEUED_CHUNK_PACKETS = 4096` undrained packets ends the session with a reason. Each frame the packets are applied **in arrival order** between the block changes around them (`interleave`): the pushed chunk REPLACES whatever the joiner held (its own generation included; an evicted copy of the column is restored first so no write lands in the store), its side data replaces the chunk's side data, and its power blocks get their device entities (from block id + meta, as `apply_remote_block_change` does — read from the chunk's own cells, no world lookups). A column the joiner did not already hold is marked loaded only **once all six chunks are in** (review LOW-2/3: one pushed chunk used to mark a whole column loaded, and a column the push then never finished stayed a hole, exempt from the void heal); a server change to a pushed chunk of a part-pushed column still applies (`ChunkIntake::holds_chunk` — the server sends changes only for pushed chunks). A part-pushed column is never generated over by the streamer or `step_load` (the rest is on the way) and, if it leaves every streaming anchor's range before it completes, is let go like a loaded one. Every `ChunkData` packet received counts towards `chunk_ack` and `as_of`, one that does not decode included (`RemoteClient::undecodable_chunks`; review LOW-1 — the server numbered it). A chunk packet that arrives whole but whose blocks do not decode makes the joiner give up its **whole column** — discard it, drop its meshes and report it (B2a verify NEW-2): the server holds that chunk as sent, so ignoring it left the column part-pushed, never generated and never complete, for as long as the joiner stayed near it; reported, it is pushed again once the hold-off ends. A packet too damaged to say which chunk it is (a bincode failure) can only be counted. A `ColumnLocal` note that does not decode ends the session with a reason (`remote_client::HOST_BAD_WORLD_DATA`; B2b review LOW-1: its column is unknown, so it could be neither taken in nor let go of, and the server, holding the column as sent, would send nothing more for it; an honest server of the same version never sends one). A note in a session that expects none (`chunk_note_radius` 0: `all`, a push-only joiner) is counted and ignored, so a push-only joiner never generates a column on one (B2b review LOW-2). `clear_side_data` (a push replacing a chunk's side data) walks each table when it is smaller than a chunk, else probes the chunk's 4,096 cells: measured 0.15 ms a chunk with all three tables past 4,096 entries (test profile; `chunk_intake::tests::measure_clear_side_data`), so at most about 3 ms a tick at the push's pace, and only while a joiner streams in a heavily built area — left as is (B2a review LOW-6). Insertion is cheap and unbudgeted; the light pass, fluid/fire rescan and meshing of pushed columns run `PUSH_RELIGHT_PER_FRAME = 2` columns a frame (more on the loading screen). A pushed column is never void-healed, never regenerated by the streamer or the post-load repair, and never evicted. Physics stands on a pushed chunk from the moment it is applied; until its column is lit and meshed the previous mesh shows.
- **A joiner with another terrain generator generates nothing** (`GameState::joined_push_only`, set from `JoinAccept.worldgen_version`): no spawn-area pregeneration, no load queue, no streaming generation, no post-load repair. It shows only what the server pushes — every column within `R` — never its own wrong terrain.
- **Loading.** A joined session's loading screen waits until the server has pushed all six chunks of the 3×3 columns round the `JoinAccept` spawn (`GameState::join_ring_pending`, polling and applying pushes while it waits), or 30 s (`JOIN_RING_WAIT_LIMIT`, logged — the joiner then lands on its own generation, a push-only joiner on whatever has arrived, a touched-mode joiner on its own generation like any other, the notes and pushes catching up in play). In touched mode a ring column may be pushed whole or noted local (`ChunkIntake::decided`); the joiner already generated the ring itself (the spawn-area pregeneration), so a ring note queues the check of a column it holds against the note's hash (run within the loading screen's larger budget, `LOADING_COLUMN_CHECKS_PER_FRAME`), and one not yet held is generated on the spot. The ring goes outside the credit window, so it arrives with no acknowledgement however heavy it is.
- **Where the server reads the world.** Only inside `HostedServer::tick` (`broadcast_state`); on a lending host that is inside the lend window (`sim_lend::LentSim`), so the world pushed is the host client's own (pinned by `test_integration::chunk_push`).
- **Anti-X-ray is not applied.** `anti_xray.rs` stays unwired; its seam is `build_chunk_packets` (obfuscate buried ore in the bytes before `wire_bytes`). It only hides anything once the seed stops shipping to joiners — they regenerate natural ore from it (Spec 06 §2.2c) — which is an owner decision. Since B2b most columns never pass that seam at all: an untouched column comes from the joiner's own generation, from the seed, so obfuscation at the push could only ever reach touched columns.
- **Known limits.** The push radius is capped by the server limit (its sim distance round a joiner), not by the joiner's render distance. In the band between them, `(R, rd]`, a joiner sees its own generation, and **live edits there do not arrive** until the column is inside `R`: changes reach a joiner only for chunks it has been pushed or told are local (review LOW-5), so a host building 9-10 columns from a default joiner (rd 10, `R` 8) is invisible to it until it comes within 8, and then pops in. Phase B2b keeps `R = min(client render distance, server sim distance)`; the band closes only when view-distance-only column loading on the server lands (**B3**: the server loading columns for view only, beyond its sim distance, so it can decide and push them). In touched mode the band is the joiner's own generation, which is right for an untouched column and pristine for a touched one until it comes within `R`. A joiner whose generator differs from the host's (push-only) sees nothing at all beyond `R`, and its own prediction into a column not pushed yet meets void until the server corrects it. **Riding follows the server body (D2c-1).** Earlier wording described a joiner's private cart parking at the edge of its pushed area as a server cart ride; server carts were not rideable then. Mounting now runs on the server, whose push radius follows the rider's seat. A joiner's client-side gains from breaking a pushed blueprint stub (an empty plan) are the existing dual-inventory debt. A block change (or a lone pushed chunk) for a column noted local but not generated yet generates it synchronously, with no budget (`load_one_column`: generation, light, registration, meshing and the seams of four neighbours), so a large host edit right after a join could generate several columns in one frame and hitch; accepted (B2b review LOW-4), and rare now that the streamer generates such columns before their notes arrive. On a `--no-lend` host the push reads the server's own copy of the world, which lacks host edits made where that copy had no column loaded (the `--no-lend` BRIDGE): its joiners see the copy, not the host's world. Pushes and gameplay packets share one ordered stream: on a slow link the window (≤ 64 chunk packets) is the head-of-line delay gameplay packets can wait behind; a second stream for bulk data is the escape hatch if that bites.

#### As designed

The server proactively streams chunk data to clients based on proximity and view direction. Clients do not need to request chunks explicitly (though `ChunkRequest` exists as a fallback).

#### Priority Queue

The server maintains a per-player chunk send queue, prioritised by:

```
priority(chunk) = distance_score * 0.6
               + direction_score * 0.3
               + staleness_score * 0.1

distance_score:  1.0 / (1.0 + manhattan_distance_in_chunks)
direction_score: dot(normalize(chunk_center - player_pos), player_look_dir).max(0.0)
staleness_score: 1.0 if the chunk has never been sent; 0.0 otherwise
```

Chunks within a 2-chunk radius of the player have `priority = MAX` (always sent first).

#### Chunk Data Format

```
ChunkData payload:
  [32] chunk_x (i32)
  [32] chunk_y (i32)
  [32] chunk_z (i32)
  [16] data_length (u16, after compression)
  [8]  encoding (0 = raw, 1 = palette + RLE, 2 = palette + RLE + LZ4)
  [var] data (encoding-dependent)
```

**Encoding 2 (palette + RLE + LZ4)** is the default and most common:

1. Build a local palette of block IDs present in the chunk (typically 5-30 unique types).
2. Palette entries are encoded as `[16] global_block_id` values, preceded by `[8] palette_size`.
3. Block data is run-length encoded using palette indices (index width = `ceil(log2(palette_size))` bits).
4. The RLE stream is compressed with LZ4.

A typical 32x32x32 chunk (32,768 blocks) compresses to **200-800 bytes** for natural terrain, **50-150 bytes** for empty/uniform chunks.

```mermaid
sequenceDiagram
    participant C as Client
    participant S as Server

    Note over S: Player connects at position (100, 64, 200)
    Note over S: Server builds priority queue: closest chunks first

    S->>C: ChunkData (100, 64, 200) [player's chunk, highest priority]
    S->>C: ChunkData (101, 64, 200) [adjacent]
    S->>C: ChunkData (99, 64, 200) [adjacent]
    S->>C: ChunkData (100, 64, 201) [adjacent]
    Note over S: ... continues in priority order ...

    Note over C: Player moves east
    Note over S: Priority queue re-sorts: eastern chunks promoted

    S->>C: ChunkData (105, 64, 200) [now in view, high priority]
    S->>C: ChunkData (106, 64, 200) [coming into range]

    Note over S: Player looks up
    Note over S: Chunks above promoted in priority

    S->>C: ChunkData (100, 65, 200) [above player, now prioritised]
```

#### Streaming Throttle

Chunk streaming is rate-limited per player to stay within the bandwidth budget (Section 6):

- **Maximum chunk send rate**: 20 chunks/sec per player during initial load, 10 chunks/sec steady state.
- **Maximum chunk bandwidth**: 40 KB/s per player (out of the total ~80 KB/s downstream budget).
- When the chunk queue is empty (player is stationary with all visible chunks loaded), the bandwidth is available for entity updates.

### 4.2 Entity State Replication

The server replicates entity state (positions, rotations, animations, health, etc.) to clients each server tick.

#### Interest Management

A client only receives updates for entities within its **interest area**:

```
Interest area:
  - All entities within view_distance chunks (configurable, default 8 chunks = 256 blocks)
  - Priority tiers within the interest area:
      Tier 1 (every tick):   entities within 32 blocks
      Tier 2 (every 2 ticks): entities within 64 blocks
      Tier 3 (every 4 ticks): entities within 128 blocks
      Tier 4 (every 8 ticks): entities beyond 128 blocks
```

This reduces per-tick entity bandwidth roughly by half compared to updating everything every tick, while keeping nearby interactions responsive.

#### Entity State Packet

An `EntityState` packet contains a batch of entity updates:

```
EntityState payload:
  [16] server_tick (u16, wrapping)
  [8]  entity_count (u8, max 255 entities per packet)
  Per entity:
    [16] entity_id
    [var] bitpacked delta state (see Section 2.2)
```

#### Delta Compression

The server tracks, per client, the last acknowledged state for each entity (the **baseline**). Updates encode only the fields that changed since the baseline.

```rust
struct EntityBaseline {
    position: Vec3<i32>,  // Fixed-point, 1/256 block units
    yaw: u8,
    pitch: u8,
    animation: u8,
    health: u16,
    last_ack_tick: u16,
}
```

When the client acks a tick (via the normal ack mechanism on `EntityState` sequence numbers), the server advances that entity's baseline. If a client falls behind (fails to ack for > 1 second), the server sends a full-state resync for that entity.

### 4.2a Player State (Avatars + Held Item) — v38

Remote players are replicated via `PlayerState` (server→client, tag `0x13`),
which carries everything the receiving client needs to draw an **animated
humanoid avatar** (Spec 03 §7.4a) rather than a position-only box:

```rust
// player_flags: wire-stable bit positions, append only.
//   SWINGING = 1, CROUCHING = 2, ON_GROUND = 4

struct PlayerState {
    player_index: u32,
    x: f32, y: f32, z: f32,
    yaw: f32, pitch: f32,        // pitch drives avatar head tracking
    health: f32,
    held_kind: u8,               // item_kind::{EMPTY,BLOCK,TOOL,MATERIAL}
    held_id:   u16,              // id within that kind (an ItemRef on the wire)
    anim_state: u8,              // locomotion: 0 idle, 1 walk, 2 jump
    flags: u8,                   // player_flags bits (SWINGING/CROUCHING/ON_GROUND)
}
```

- **`held_kind`/`held_id`** encode an `ItemRef` (tool-capable: blocks, tools,
  and materials, not just block ids). This replaced the old block-only
  `held_item: u16`. The client maps the pair back to a mesh via
  `item_model::held_item_mesh` for the avatar's hand.
- **A held armour piece or Plan (2026-11-25, no layout change, no protocol bump).** `item_kind::ARMOUR = 5`
  names an armour piece in a hand of the avatar wire (`PlayerState.held_*`/`off_*`, `InputPacket.held_*`/`off_*`):
  `held_id` is the slot (`inventory::armour_slot_to_wire`: Helmet 0, Chestplate 1, Leggings 2, Boots 3) and the tool
  byte the material (`armour_material_to_wire`: Leather 0, Iron 1, Diamond 2, Satori 3, Chainmail 4, Rubber 5), read
  with `HeldWire::armour()`; a Plan is the existing `item_kind::PLAN` with id 0 (`HeldWire::is_plan()`). Both come only
  from `HeldWire::of`: `inventory::item_to_ref` still says `Empty` for them, because that pair is also the possession
  claim (`EntityAttack`, `ItemAction`, edit hands), which has never named them. A peer that doesn't know the kind
  decodes it to `ItemRef::Empty` (`from_wire`'s unknown arm) and draws an empty hand; an unknown slot or material byte
  draws nothing. Presentation only: the server relays the kind like any other, and possession reads kinds 4 and 5 as an
  empty hand (`joiner_inventory::Hand::from_wire`), as armour and a Plan always were. **Known gap:** a peer's WORN
  armour (the four slots on its body) is not on the wire; adding it means a trailing `PlayerState` field and a protocol
  bump, so it is a separate decision (Spec 03 §7.5a "Armour").
- **`anim_state`** is locomotion only: `0` idle, `1` walk, `2` jump. **Crouch is
  a flag, not a state** (`player_flags::CROUCHING`), so it can combine with any
  locomotion state.
- **`flags`** carry transient avatar state: `SWINGING` (mine/place arm swing),
  `CROUCHING` (crouch dip), `ON_GROUND`.

**Client→server (`InputPacket`)** also carries `held_kind`/`held_id`: the client
is authoritative over its own held item (it owns its inventory), so it reports
the live `ItemRef`. For **server-simulated (remote) players** the server relays
that ref straight onto the per-player `PlayerState` broadcast; for
**host-local players** the server reads from local inventory. (A legacy
block-only `held_item: u16` field is retained alongside for back-compat.)

**Known gaps:**
- **Host-local jump pose** — `InputPacket` has no `on_ground` signal, so a
  host-local player's own avatar (as seen by others) can't report jump and
  won't show the jump pose. Remote (server-simulated) players are fully
  correct. This is tied to the existing "single-player bypasses GameServer"
  technical debt.
- **No name-tag roster on the wire** — `PlayerState` carries only
  `player_index`; the handle/npub lives on `JoinRequestPacket` (§1.8) and is
  never echoed in the state stream. Rendering name tags (Spec 03 §7.4a, also
  needed by the spectator system) requires a new wire addition — an
  index→handle field (or a small roster packet). When added it MUST carry the
  handle/npub, never hex.

### 4.2b Server projectiles and server-held death (as built, protocol v67, MP-A3)

**Projectiles (D4 slice5, no wire change).** Projectile ownership is explicit
(`SimSystem::Projectiles`) and independent of the machine flag. Dedicated and
owning servers run `entity::tick_projectiles` after entity physics and before
item lifetimes, retaining their late death sweep. On a lending host (LAN,
online or opt-in `--solo-hosted`), `run_host_projectile_phase` borrows the actual
world/ECS at the original client post-death boundary; its token refuses a
second pass and the later full server tick skips it. Those kills retain their
next-early-boundary death/drop timing. Standalone/web use the same rules at
their original boundary. Projectiles hit mobs only; no player damage is added.
The lent ECS remains the one diffed for joiners, so they see the same flight.

The entity diff (`entity_broadcast::EntityBroadcast::diff`, §4.2c) gives each `ProjectileEntity` a `ProtocolId` on first sight
and broadcasts it as `EntityKind::Projectile = 39`: one `EntitySpawn`
(position; `yaw` = `(-vx).atan2(-vz)`, the heading the arrow renderer uses;
health and item fields zero), an `EntityUpdate` every tick of the flight
(`state` 0 arrow, 1 blunt slingshot ball), and — when a hit or the 100-tick
`Lifetime` removes it — exactly one despawn through the alive-set diff.
A joiner gets an in-flight projectile when it enters its interest radius (§4.2c), late joiners included. All of it rides the
per-client outbox (`state_outbox.rs`) like every other entity event. A joiner
holds them in `remote_entities::RemoteProjectiles` (render-only, never in its
ECS), points each one along its spawn yaw until the first update and then along
the motion between updates (which carries the gravity arc), and draws it with
the very arrow cuboid a local arrow uses (`entity_model::push_arrow`).

*Not closed:* a joiner's client still runs its own dispenser tick (dual-sim
debt). Chunks carry no block entities, so a server world's dispensers are inert
on the joiner and never double-fire — but a dispenser the joiner placed and
filled in its own copy would fire in both sims.

**Server-held death.** Death of a joined (server-simulated) player is a state
the server holds, entered two ways: its copy of the player dies (fall or
drowning in `tick_player_survival`; since v68 also mob melee and lava/fire
contact, §4.2c; since C2a starvation on Hard, §5.3.2), or the joiner's
`InputPacket.health` is `<= 0` (a death its own client caused — since C2a no
source in normal play: the last of them, starvation, is the server's). The
health report is
believed **only downward** (`GameServer::report_player_death`): a report of
health coming back never revives anyone. It is taken at the end of the packet
that carries it, so the edits riding in that packet — made while the player was
still alive — are applied first. When the server's OWN sim kills the body it
sends `PlayerEvent { player_index, Died }` to **that player alone** (never
broadcast) — that is how a joiner whose server copy died unseen reaches its
death screen (`OwnLifeEvent::Died` → `PlayerCombat::die`). Since v70 it sends
`DiedOf { cause }` instead, naming the body's recorded cause for the death
screen (§4.2c), and a client drops either while its own `Respawn` is
unanswered (§5.3.2, review D2a-verify N1). A client whose own sim reached the
death screen first (health 0 from the server's numbers, a moment before the
event) names no cause then; the `DiedOf` arriving after replaces that generic
line (`PlayerCombat::died_of`, review D2b LOW-7) — a cause already named
stays. A reported death is not
echoed: the reporting client already knows, and an echo landing after a quick
Respawn click (the pointer is freed on the button) would kill it a second time
while the server held it alive. While dead the body runs
no physics, keeps no queued moves, picks nothing up (its death drops stay on
the ground for others), is excluded from mob targeting and from pressure-plate
positions, and its moves, look, block edits and `DeviceInteract`s are ignored —
each refused edit is sent back so the joiner's ghost block un-places.
Nothing revives it on a timer: the 40-tick BRIDGE (`respawn_timer`) is
removed. The death screen's Respawn button respawns the joiner locally and
sends `PacketType::Respawn`; the server, if it holds them dead, respawns the
body (`GameServer::respawn_player`: full health, hunger and breath; in the
column of `ServerPlayer.spawn_pos` — the join spawn `JoinAccept` named — standing
on its first non-air block (`standing_spot`, the `initial_load` placement rule,
so a respawn never starts with a fall); at rest, fall reset, intents cleared)
and sends `PlayerEvent { Respawned { x, y, z } }` to **that player alone**, which
the joiner snaps to (refusing a position outside the join-spawn range, as it
does a `JoinAccept` spawn). A `Respawn` from a living player is ignored —
otherwise it would be a free teleport home — and so is one from a body dead for
fewer than `MIN_DEAD_TICKS_BEFORE_RESPAWN` (20) ticks (`ServerPlayer.dead_ticks`),
or a client could report health 0 and ask at once for a teleport home at full
health. A joiner who disconnects while dead is dropped as usual (slot freed, body
never revived). Not reconciliation: outside these two events the joiner still
owns its own position (S1, next).

**The Respawn request is reliable at the application layer.** Past a client's
10th packet in a tick the rest wait for the next tick (§11.2a, FU1); `Respawn`
and `Disconnect` are control packets and cost no budget, but they are read in
arrival order, never ahead of what the client sent before them (a Respawn read
ahead of the zero-health inputs queued before it would be undone by them). So a
flood can neither strand a joiner dead nor hold a leaver's seat for longer than
its queue takes to drain. A client whose `Respawn` has gone unanswered re-sends it every
`RESPAWN_RESEND_TICKS` (20 = the dead-time minimum, so an honest click inside the
first second lands on the resend), from `RemoteClient::send_input`, until its own
`Respawned` arrives; the resend stops on disconnect, when the client is dropped
on leaving the world, and when the player dies again (`cancel_respawn_resend`).

**A slot is not in the world until its join completes.** A remote slot exists
from the moment its transport attaches, but until the handshake finishes
(`ServerPlayer.awaiting_join`) its body takes no survival damage (drowning could
otherwise kill it inside the 600-tick pre-auth window), picks nothing up (the
grant would be dropped) and is no mob's target. When the handshake completes
`ServerPlayer::enter_world` resets its combat state — health, hunger, breath —
to full, so a slow join never arrives hurt or dead.

**The join spawn.** `HostedServer::join_spawn` is the single place a joiner's
spawn and respawn point is decided, and `JoinAccept` names `ServerPlayer.spawn_pos`
so the two cannot differ. On a server with a host client (LAN / online host) it
is beside the host's body, as ever; on a dedicated server it is
`GameServer::world_spawn()` — never another joiner's position (slot 0 there is a
stranger, and a respawn point taken from wherever they stood would be everyone's).
`world_spawn()` is the **computed surface spawn** (§5.3.1): the 3x3 columns round
the origin are generated first if not loaded, then the rule a fresh single-player
world places its player by (`chunk_stream::world_spawn_point`). It replaced the
fixed point in the air above the origin (`(0.5, 80, 0.5)`); `initial_load` keeps
that point only as the centre it starts loading from when there is no player.

### 4.2c Entity mirror and joiner damage (as built, protocol v68, MP-D2a)

A joiner sees the server's mobs and carts, and the server's mobs (and its lava
and fire) hurt the joiner's body. Before v68 a joiner rendered only dropped
items and projectiles, ran its **own** private mob world (spawning, AI, species
AI) and took hostile damage from those private mobs client-side; the server's
mobs chased joiners but never damaged anyone.

**Server feed (`entity_broadcast.rs`, `HostedServer::broadcast_state`).**
- `EntityBroadcast::diff` gives every mob, cart, dropped item and projectile a
  `ProtocolId` on first sight (stable for its life; on a lending host it lives
  on the host's ECS) and builds each one's current update. The `EntitySpawn`
  is built only for an entity entering some client's interest
  (`LiveEntity::spawn`, from the ECS the tick was diffed from), so a tick
  costs one update per entity plus one spawn per entrant — not a spawn (and,
  for a dropped item, a stack encode) per entity per tick.
- **Changed-only.** An `EntityUpdate` is sent only when it differs from the
  last update broadcast for that entity: position or velocity by more than
  `1e-3` (blocks, blocks/tick) on any axis, yaw by more than `1e-3` rad, or a
  new `state`/`flags`. The comparison is against the last update **sent**, so
  slow drift still crosses the epsilon. An idle herd costs nothing; a client
  keeps the last update it got. A budget-held update is never lost: the
  outbox keeps the newest unsent update per id (Bounded StateUpdates).
- **Interest (per client, `ClientInterest`).** A joiner (a server-simulated
  slot) hears about an entity once it is within **80 blocks** horizontally of
  its server-held body (`INTEREST_ENTER_RADIUS`) and is told it is gone past
  **96** (`INTEREST_LEAVE_RADIUS`; the gap stops a mob on the boundary
  flapping). Entering sends an `EntitySpawn` built from the entity's state
  **now** plus its current update; leaving sends a despawn. The host's own
  loopback slot (and any local slot) hears about everything. The set resets
  with the slot. **No backfill:** a late joiner's set starts empty, so every
  entity in range enters on its first broadcast, with its full payload (item
  stack, tool durability).
- **Re-entry under a backlog (`state_outbox`).** An id can now be spawned
  again (withdrawn past 96, back inside 80) while its withdrawal still waits
  in the client's outbox behind a block backlog. A re-entry spawn **cancels**
  that queued despawn (the client's spawn replaces any copy it holds), the
  outbox counts queued spawns per id, and an update is kept only for an id
  the client will hold once the queue drains (no despawn queued) and is sent
  only once no spawn for it is still queued — so it lands on the newest copy,
  never on the one a spawn then replaces (which would leave the new copy with
  no velocity or flags). On the client, `RemoteClient` keeps each
  `StateUpdate`'s entity deltas together (`remote_entities::EntityDeltas`) and
  `apply_entity_batches` applies them packet by packet, in arrival order: a
  despawn in one packet and the re-entry spawn in the next must not be folded
  into one list and applied spawn-first, despawn-last (the mob would vanish
  while the server counted it shown).
- **Wire (v68, appended):** `EntityUpdate.vx/vy/vz` and `flags`
  (`entity_flags`: `HURT = 1` — `Health::is_flashing`; `BABY = 2` —
  `breeding::Baby`; `TAMED = 4` — `tameable::pet_owner_of`, which a joiner
  reads to offer the sit / follow command (§4.2d); `SATOSHI = 8` —
  `SatoshiMarker`; since v70 `TETHERED = 16` — on a Lead, so a joiner's
  right-click takes it off, as in single-player; since FU3 (no bump)
  `PRODUCT_NOT_READY = 32` — a cow not ready to milk or a shorn sheep, §4.2d). These are what the entity
  renderer reads (position, velocity for the walk cycle, facing, hurt flash,
  baby scale, Satoshi's model); per-species tints are static per kind, so no
  genetics are sent. An update is now 35 bytes (was 21; 34 until the appended `flags2` byte, v101: `entity_flags2::BREED_BLOCKED = 1`, an adult in love or on its cooldown, and `OWN_PET = 2`, per recipient, the mob is this client's own pet by owner npub; both are what a joiner's hand rule reads, Spec 05 §3.4a).

**Joiner mirror (`remote_mobs.rs`, `network_receive`).** Mob and cart spawns
go into `RemoteMobs`, a **separate render-only `hecs::World`** — never the
client's sim ECS — holding only what the renderer reads (`Position`,
`Velocity`, `MobKind`, `Hitbox`, `MobAi.facing`, `Health` flash, `Baby`,
`SatoshiMarker`; a cart is a parked `CartData` with the wire facing). The
shared `build_entity_model_vertices` / `build_cart_vertices` draw it. Every
client system that simulates, damages, tames, breeds, rides, trades with or
attributes kills of mobs queries the sim ECS, so none of them can reach a
mirrored mob or trip over its missing components. Motion: each update starts a
one-tick glide from where the mob is drawn to the server's position, then
extrapolates along the wire velocity for at most 2 ticks. Items and
projectiles stay in `remote_entities` (unchanged).

**No private mob world.** While `remote_client.is_some()` (`GameState::joined`)
the client's spawn cycle, village / Satoshi / Knight / wanderer / hideout
spawners and raids do not run, and `remote_mobs::purge_private_mobs` removes
any mob that reaches the sim ECS anyway (the column scatter, a spawn egg, a
command) every frame and tick. With no mobs, the client's mob AI, species AI,
breeding, kill attribution and hostile damage have nothing to act on; the
hostile-melee pass is also gated off. The joiner's own drops, carts and
projectiles stay in its ECS.

**Interactions (MP-D2b, v70).** A joiner's swing and its one-shot
right-clicks on a mirrored mob go to the server, which decides them (§4.2d).
Riding a steed or server cart is a server request (D2c-1, §4.2h).
Steed packs use the sequential unpredicted entity-container path in the private
D2c-2 implementation (§4.2h.1, wire91; automated gates passed, owner session pending); villager quests stay refused with "Trading isn't
available in someone else's world yet." (D2c-3). The target is the mob under the **crosshair** (`RemoteMobs::ray_target`,
the ray from the eye within melee reach, clamped to the first solid block — a
block in front of the mob wins), never the melee swing's wide 60° cone, which
would catch a chicken at the player's feet or a cow beside the wall being
mined. A swing is sent only when it could land (off the client's attack
cooldown): that tick is a swing, not a break; between swings the held break
goes on, as single-player mining beside a mob does. A right-click is sent only
when what is in hand would do something to that mob in single-player
(`MirrorTarget::right_click_action`); anything else goes ahead with the item's
own use: eating (a server request since C2a, §4.2f), a bow (a server request
since C3c-2, §4.2f "Use requests"), a bucket at water, a block placed beside
a cow.

**Server-side damage on joiners (`GameServer::tick_player_hazards`).** After
the per-player combat timers, for every server-simulated body that is present,
alive and not in a flying mode:
- **Hostile melee** — `combat::hostile_melee_tick`, the rule the client runs on
  its local players through `tick_mob_attacks` (every `Hostile` mob within 1.5
  blocks horizontally and vertically overlapping hits for 3 × the difficulty
  scale, knockback away), skipped when the difficulty table says hostiles do
  not attack (Peaceful).
- **Lava / fire contact** — `survival::contact_hazard`, the client's rule
  (lava at the feet or head 2 HP, else fire 1 HP, every 10 ticks).
- **Keg blasts** — `explosion::apply_joiner_blast_damage`, the client's
  blast rule (distance falloff from `BLAST_RADIUS`, line-of-sight reduction),
  run wherever a keg goes off: a dedicated server's block machines, or a host
  client's keg sweep (`GameState::detonate_keg`, on its server's joiners,
  against the host's world). A joined client lands no blast on itself
  (`apply_blast_damage` returns early while joined), so a keg its own power
  sim also detonates is not counted twice.
- All three are reduced by `ServerPlayer.armour_points`, taken from the joiner's
  latest `InputPacket.armour_points` (client-asserted, like `held_kind`;
  armour lives in the client-held inventory). Since v70 every hit that lands
  (melee, contact, a species attack) counts in `ServerPlayer.armour_wear_hits`,
  and `HostedServer` sends `PlayerEvent::ArmourWorn { hits }` to that joiner
  the same tick; its client runs `PlayerSlot::wear_armour` once per hit — the
  single-player rule (one durability per worn piece per landed hit). A keg
  blast that lands wears it too (review D2b LOW-4), as a blast on a local
  player does (`PlayerSlot::take_damage_with_armour_from`).
- A lethal hit leaves `just_died`, which `HostedServer` turns into
  `PlayerEvent::DiedOf { cause }` (§4.2b; v70 — the `Died` it replaces carried
  no cause), naming the body's recorded `DamageCause` (the mob's species, lava,
  fire, a fall …): the joiner's death screen reads "Killed by a Brigand".
- On a lending host the mobs are the host's own (its client still runs their
  AI); this pass is where they bite joiners. Since v70 the host client's
  species AI sees every joiner too (`GameState::species_bodies`: its own
  players at their slots, each joiner at its server slot, an absent or dead
  joiner's slot at `species_ai::ABSENT_PLAYER`, far outside the world): a bee
  sting, goat charge or shark bite aimed at a joiner lands on its server body
  through `GameServer::land_hit_on_joiner` (armour-soaked, worn, a lethal one
  sends `DiedOf`), a Bear or Hyena a joiner provoked charges that joiner (and
  calms down when it leaves, §4.2d), a joiner's pet follows it and a Lead it
  fastened pulls toward it. A dedicated server runs no species AI at all
  (CLAUDE.md known debt, D4), so it refuses the interactions that need it
  (§4.2d).

### 4.2d Joiners act on the server's mobs (as built, protocol v70, MP-D2b)

A joiner fights the server's mobs and does the one-shot animal interactions on
them; the server decides every outcome, by the same code single-player runs,
and a kill credits the joiner who made it. Riding runs on the server since D2c-1 (§4.2h); packs are the private D2c-2 source draft (§4.2h.1), while villager quests remain D2c-3.

**The swing (`EntityAttack` → `HostedServer::handle_entity_attack`).** Read in
`process_inbound_packets`, before the tick (on a lending host the ECS is
already the host's). Refused — `InteractOutcome { accepted: false }`, nothing
changes — unless:
- the sender is a present, living joiner and the entity (looked up by
  `ProtocolId` now: it may have died since the client saw it) is a living
  mob whose centre is within `combat::ATTACK_REACH` (3) +
  `hosted_server::ATTACK_REACH_TOLERANCE` (1.5) blocks of the eye of the body
  the **server** holds (the round trip between where the client drew the mob
  and where the server has it, plus the body's own prediction error);
- the target is **ahead** of that body: `dot(look, to-target) >=
  JOINER_MIN_FACING_DOT` (0), the look being the server's copy of the
  joiner's camera (`camera::forward_from(yaw, pitch)`, from its latest
  input). Deliberately lenient — single-player's pick wants 60° (dot 0.5) —
  because the server's look can lag a quick turn by a round trip (review D2b
  LOW-2);
- it is not a parrot perched on someone's shoulder
  (`CompanionState::Perch`), which single-player's pick skips for every
  gesture (review D2b LOW-3). One request may name one: `SitToggle` with
  `sneak` and an empty hand, for the joiner's own parrot, which brings it down
  (playtest 2026-12-14; `HostedServer::joiner_perched`, no reach or look asked.
  No wire change: an older server refuses it);
- the swing is due on the server's schedule (`ServerPlayer::next_swing_tick`,
  review D2b LOW-2): a swing is taken up to `ATTACK_COOLDOWN_JITTER_TICKS` (3)
  early, and each accepted swing moves the schedule to
  `max(schedule, now) + ATTACK_COOLDOWN` (10). Swings the client spaced a full
  cooldown apart are never refused for arriving bunched, a second swing in one
  tick always is, and the long-run rate can't beat the client's (a fixed
  7-tick cooldown, before, let a modified client swing 43% faster); an idle
  client banks nothing;
- it isn't the joiner's own pet hit without sneaking (single-player's
  no-friendly-fire target pick).

An accepted swing lands through `combat::strike` — the melee rule
single-player's `player_attack` runs: damage from the claimed held item
(`Item::attack_damage`), ×1.5 if the **server's** body is airborne (the packet
carries no crit claim), knockback (plus sprint), the #23 sweep (sparing the
joiner's own pets unless sneaking), prey bolt, a Bear or Hyena provoked, and
`LastAttacker(Attacker::Remote { slot, generation })` (the slot and the
connection's generation, see "Kill attribution"). Then `combat::after_swing`,
the rest of single-player's melee arm: the joiner's own wolves rally onto the
target (never against its own pet), a deliberate sneak-hit on its own pet is
marked so the Pet Bed lets it stick, and a Nostrich kicks back at the joiner's
server body. The look direction for the sweep is the server's copy of the
joiner's camera. **Tool wear:** the outcome's `accepted` is the hit confirm —
the swing was valid and spent, which is when single-player wears the weapon
(any swing that found a target, invulnerability frames or not); the joiner
wears it then (`joiner_actions::apply_outcome`), never on a refused swing.

**One-shot interactions (`EntityInteract` → `handle_entity_interact`).** The
same target validation (reach, facing, no perched parrot), plus the server's
interaction cooldown (`INTERACT_COOLDOWN_TICKS` = 6: the client's 8-tick
right-click cooldown less jitter). Then `mob_interact::run` — the functions
single-player's right-click branches call — as the joiner
(`mob_interact::Actor`: its pet-owner key is its verified npub; a Lead it
fastens anchors to `TetherTarget::Player(slot)`; `who` is its
`Attacker::Remote { slot, generation }`):

| `InteractKind` | Rule (`mob_interact`) | Outcome |
|---|---|---|
| `Feed` | breeding food on an adult not a baby, not on cooldown, not in love (horse family only sneaking) → `InLove { fed_by: who }` | consume 1 |
| `Tame` | Bone on a wolf, Mixed Berries on a Nostrich, companion food / a Cat Treat on a companion — the species' tame roll; success leashes a wolf or Nostrich to its owner and drops `Scattered` | consume 1 (an already-tamed mob takes nothing) |
| `Shear` | shears on a sheep: 1–3 wool (+0–3 for a high-yield sheep) drop at the sheep as a world item | consume 0; the wool reaches the joiner by its pickup (`InventoryGrant`) |
| `Milk` | a bucket on a cow | consume 1 + an `InventoryGrant` of one milk bucket |
| `LeadAttach` | a Lead on a passive mob → `Tethered` to the joiner | consume 1 |
| `LeadDetach` | anything but a Lead on a tethered mob (anyone's) | consume 0 + an `InventoryGrant` of the Lead |
| `SitToggle` | empty hand on the joiner's **own** pet: wolf / Nostrich sit ↔ follow, a companion's command cycle | consume 0; someone else's pet: refused, "That's not your pet." |
| `LeadToPost { post }` (review D2b B3) | a Lead on the fence post at `post` (`mob_interact::lead_to_post`, single-player's Path B): the joiner's own leashed mob (`Tethered { Player(slot) }`) nearest the post, within `POST_TRANSFER_RADIUS` (4) blocks horizontally, is tied to the post. Names no entity (`entity` is ignored): validated as a block — the post within the block-edit reach of the server body's eye (`block_change_within_reach`, no item bonus), and a fence post in the server's world | move the existing Lead at zero cost, with an empty hand or a Lead selected. With no leashed mob of the joiner near the post the attempt is refused |

**What the server doesn't simulate is refused (review D2b MEDIUM-2; D4
slice 3).** Breeding, Leads and pets following, sitting and perching are the
server's on every world since D4 slice 3: `GameServer::tick` runs the shared
mob simulation (`sim_mobs`, Spec 01 §4.1.3) on the world it owns (dedicated,
`--no-lend`) or is lent (a host, `--solo-hosted`), so
`GameServer::animal_life_simulated` is set on every server
(`HostedServer::start_inner`) and a joiner's `Feed`, `Tame`, `LeadAttach`,
`SitToggle` and `LeadToPost` are served there, a dedicated server included. The
gate stays: a server with the flag clear refuses them
(`mob_interact::needs_animal_life`) with `InteractNote::NotOnThisServer`
("This server doesn't support that yet."), using and changing nothing — before
D2b they were accepted and charged with nothing ever coming of it. A tamed
pet's owner (its npub) is saved with the world (`save::tamed_mobs_to_saved`)
and restored on a dedicated server's restart (`steed_save::restore_pets`),
where its species AI walks it to that owner when they are back. `Shear`,
`Milk` and `LeadDetach` need nothing that runs over time and work everywhere.

**A Strict seat's interactions are typed (C3d run 23).** On a Strict seat
every kind above, and `Mount`, rides an `ActionIntent::Interact` (§3, 0x44):
the item is the server copy's in the named hotbar slot, never the claim (a
claim that disagrees is corrected); a world fact (the target gone or out of
reach, `NotOnThisServer`, the cooldown, a refusal by the run itself) is a
`Refused` receipt with the note on `InteractOutcome { accepted: false }` and
no correction, since the client predicts nothing for an interaction; the
cost is staged from `mob_interact::accepted_cost` before the run. Mirror is
unchanged.

**An animal that isn't ready (FU3, FU1 verify N8 — NO version bump).** The
mirror carries `entity_flags::PRODUCT_NOT_READY = 32` on a cow that can't be
milked yet or a sheep whose wool is growing back, set by the rule `Milk` and
`Shear` refuse by (`mob_interact::product_ready`, on the server's clock) and
cleared, in a changed-only update, when the product is back. A joiner's
`MirrorTarget::right_click_action` with a bucket on such a cow, or shears on
such a sheep, returns no mob action at all: no `EntityInteract` is sent and
no later mob arm runs (a tethered one is not untied), so the click goes on to
the block, as in single-player (where a refused milk or shear skips every
later mob arm of that click, FU3 N2, and the click reaches the block arms).
The bit's polarity (0 = ready or unknown) means an older server, which never
sets it, and an older joiner, which ignores it, both behave as before; within
a round trip of a milking the joiner may still ask and be refused. Tests:
`entity_broadcast::product_not_ready_marks_a_milked_cow_and_a_shorn_sheep`,
`remote_mobs::a_bucket_or_shears_on_an_animal_that_isnt_ready_goes_to_the_block`;
single-player:
`game_harness_a_refused_milk_leaves_a_tethered_cow_tied_and_reaches_the_block`.

**Pets.** A tame sets the pet's owner (`OwnershipData.owner_pubkey`) to the
joiner's verified npub (bech32, `ServerPlayer::pet_owner_key`); local seats
keep `"local-player-{slot}"`. The string field already held either shape, so
no owner enum changed (the economy owners' `LocalPlayer(pidx)` → `Npub`
convergence is separate debt). A **guest** (no verified npub) cannot tame:
refused with "Sign in to tame animals in someone else's world.", nothing
taken. Pet follow (`tick_wolf_companions`, `dispatch_companions`,
`dispatch_nostriches`) resolves an owner key through `tameable::OwnerBodies`:
a local key only through an actual local seat, a joiner's npub through the
server's npub → slot table, to that joiner's server body. A dedicated server
has no local seats: a saved `local-player-N` pet never follows or perches on
joiner N. The same rule holds if a lending host's former local seat number
is now occupied by a joiner. Wolves, companions and Nostriches share this
owner lookup; pets whose owner is absent wait for that owner.

**The held item is the client's word** (`// BRIDGE: possession check`, beside
the block-placement one): the server's copy of a joiner's inventory is only a
log-only shadow (§4.2e, C1), so a modified client can claim a sword or a bone
it doesn't hold. Everything
else — the target, its liveness, reach, facing, cooldowns, the outcome — is
the server's. The client owns its inventory too (`joiner_actions`; requests
are kept by `seq`, at most 64 outstanding, the bound never ending a live
claim, C3b-fix-e):
- it takes `consume_held` ONLY on an accepted outcome, and the outcome is
  **owed** (review D2b LOW-1): taken from the hotbar slot the request was made
  from if that slot still holds the item, otherwise from wherever the item now
  is (all 36 slots; a weapon's wear likewise, `Inventory::use_tool_at`). Only
  an item no longer in the inventory at all goes unpaid. Before, a stack
  dragged to another slot while the request was in flight was never charged,
  so a bucket could be kept AND earn its milk;
- an item can't be spent twice: a request that would use one
  (`joiner_actions::uses` — Feed, Tame, Milk, LeadAttach, LeadToPost) is sent
  only while the inventory holds more of it than the requests in flight
  already claim (`JoinerActions::can_afford`). One bucket can't milk two cows
  on a link slower than the 8-tick right-click cooldown. A request the server
  never answers stops claiming once a later one is answered: the server reads
  requests in the order sent and answers each at once on the same ordered
  stream, so it never will be (`JoinerActions::take` forgets every earlier
  entry still waiting). **A claim ends on the server's liveness, never on a
  clock (FU verify N4, C2a; supersedes FU1's 10 s `CLAIM_TIMEOUT`):** each
  request remembers the sequence number of the input sent after it
  (`RemoteClient::next_input_seq`), and its claim ends once a `StateUpdate`'s
  `last_acked_input` reaches that number (`JoinerActions::acknowledged`). The
  server reads a client's packets in order and answers a request the moment it
  reads it, before that tick's broadcast, so by then the answer has arrived or
  never will (one skipped over the entity-request budget) — the request no
  longer holds its item until some later request is answered (FU1, D2b verify
  N2). While the server is silent (a stalled host) the claim holds, however
  long: FU1's wall-clock expiry let one bucket milk cow A, the host stall past
  ten seconds, and the same bucket milk cow B, both then accepted — two milk
  buckets from one (N4; Feed, Tame and Lead alike). The entry stays, so an
  answer is still applied. Leaving the world forgets every claim
  (`JoinerActions::clear`, `world_exit`); every reconnect is a leave and a new
  join. Eating (§4.2f) claims its food the same way. **A queued request's
  claim lives until it is sent (C3b-fix-d, A-L1):** a request made while
  edits are unsent waits in the queue behind them (§4.2g "Requests wait
  behind unsent edits") and rides ahead of no input yet, so it is recorded
  with `joiner_actions::UNTIL_SENT` and no acknowledgement ends its claim;
  `flush_window_ops` rebases it as it goes out (`JoinerActions::rebase`, to
  `RemoteClient::next_input_seq` at the send: the input after it). Before,
  it claimed until the acknowledgement of the input after the one it was
  queued behind, which a carry-over longer than one input outlived: the
  acknowledgements it waited behind (applied as it went out) ended the claim
  before the server had read it, and a Q-drop of that same last bread passed
  `can_spend` — eaten and thrown. A request discarded unsent releases its
  claim at once (`JoinerActions::release`): the link closed while it was
  queued, even behind a carry-over (`RemoteClient::discard_queued_requests`),
  or there was no connection when it was made (`GameState::send_request`).
  This holds for every request that claims, C3b-2's `ItemAction::UseBlock`
  included. C3b-fix-e (L7) — the send path's two decisions (sent from the
  queue → rebased; discarded or no connection → released) are one unit-tested
  fn, `JoinerActions::settle` (`RequestFate`). **The 64-entry bound never ends
  a live claim (C3b-fix-e, L5; C3c-2-fix, L4):** a request that claims no item
  (a swing, a sleep, a shear, a cast, a reel, a Firestarter lighting) is
  recorded as NON-claiming; at 64 outstanding, `JoinerActions::record` forgets
  the oldest entry that claims nothing (its claim ended, or it never had
  one), else a sent one (its claim ends within a round trip), and only then
  the oldest; and `can_afford` refuses a new request — one that would claim an
  item, and since C3c-2-fix one that claims nothing too (a cast, a reel, a
  Firestarter lighting: recorded, it would end a queued claim just the same)
  — while every entry still claims, so that use does nothing locally, as when
  it can't be afforded. (A swing and a sleep still record without asking: at
  64 queued item claims, one of them can end the oldest; that needs about
  8.5 s of carry-over first.) Before, the 64th record popped the oldest whatever its state: a
  queued Eat waiting behind a long carry-over while the player kept swinging
  was forgotten, a Q-drop of its bread passed `can_spend`, and the server ate
  the bread AND dropped it. Pinned by `joiner_actions::tests` and, on the real
  client, the GPU harness
  (`game_harness_an_eat_queued_behind_a_long_carry_over_claims_its_bread_until_it_is_sent`,
  `game_harness_a_queued_request_discarded_unsent_releases_its_claim`). **The ordering this
  relies on (C2a verify L4):** every server-to-client packet shares ONE
  ordered stream (QUIC's single bi stream, a WebSocket, the channel
  transport), and the server sends an outcome inline while it reads the
  request, before the `StateUpdate` that acknowledges the input after it, so
  the outcome always arrives first. A move of `StateUpdate` onto an unreliable
  or separate channel would break it: the ack could overtake the outcome, the
  claim would end early, and a second request could spend the same item.
  Pinned by `joiner_hunger::an_outcome_arrives_before_the_state_update_…`.
- **What the client holds (C2b).** For both rules, the client's holdings are
  its 36 slots, then the crafting grid, then the cursor (the crafting UI holds
  items outside the 36 slots while it is open). An owed outcome is paid from
  the first of them that has the item, in that order
  (`joiner_actions::take_owed_held`; the request's slot first among the 36,
  then any slot, then the grid row-major, then the cursor; the grid's result
  is recomputed). Before C2b it searched the 36 slots only, so food or a
  bucket carried on the cursor (or laid in the grid) when its outcome landed
  went unpaid (D2b LOW-1 residual, C2a verify L6). `can_afford` counts the
  same holdings. Since C3a-2a the server holds the same window (§4.2g) and
  pays an accepted outcome from its copy by the same search
  (`joiner_actions::take_owed_window`: 36 slots, grid, cursor); the client's
  `take_owed_held` is that function plus a refresh of the result shown.
- **The claims gate (C2b).** A joined client's own uses respect the claims:
  a Q-drop, and a click on the crafting result, must not spend an item a
  request in flight needs. `JoinerActions::can_spend(item, n)`: after
  spending `n`, do the holdings still cover every pending claim on that
  item? The Q-drop is gated on the held unit; the result click on each
  ingredient it consumes (`may_craft`: one per non-empty cell, so two cells of
  wheat spend two). A gated action does nothing (no toast). Other local uses
  (a bucket filled at a source, seeds, bone meal…) are not gated yet.
Products ride `InventoryGrant`; a bucket → milk swap is "consume 1 + grant 1".
Since C1 the server's shadow of the joiner's inventory follows the same
accepted outcome: `consume_held` taken by the client's own owed rule
(`joiner_actions::take_owed`), then the products (§4.2e).
The note code (`mob_interact::InteractNote`, 17 = `NotOnThisServer` since the
review fixes) is shown with single-player's wording; the client fires the
challenge event single-player fires for the same interaction (`ShearOrMilk`,
`TameMob` — not for a Nostrich, as in single-player).

**Per-tick budget.** `EntityAttack` + `EntityInteract` share
`MAX_ENTITY_REQUESTS_PER_TICK` = 4 per client per tick (inside the general
10-packet budget, §11.2a); the rest are dropped unanswered. No honest client
reaches it (FU1): the ten packets read a tick span at most eleven of its ticks
(one input a tick, the actions between), where the 10-tick swing cooldown and
the 8-tick right-click cooldown allow two of each. A request past the general
budget is not dropped: it waits for the next tick.

**Kill attribution — one rule (`combat::attribute_kill`).** `LastAttacker`
names one of:
- `Attacker::Local(slot)` — a player of the client sim that owns the ECS;
- `Attacker::Remote { slot, generation }` — a joiner: its server slot and the
  generation of the connection holding it (`ServerPlayer::attach_gen`, a fresh
  number from `GameServer::next_attach_gen` on every remote attach; 0 for a
  local slot);
- `Attacker::Departed` — a joiner who has since left (below).

The slot is also the index the species AI's player list uses (a Bear's revenge
target, a bee's attacker), because a lending host's local slot `i` IS server
player `i`. `attribute_kill(attacker, pos, locals, joiners)` returns
`KillCredit::Local(i) | Remote { slot, generation, nearest } | Nobody`:
- a joiner's hit credits that joiner, always (never the nearest player, even
  if the joiner has died since);
- a departed joiner's hit credits **nobody** — its hit was still the last a
  player landed, so the death is not handed to whoever stands nearest;
- a local hit credits that player if alive;
- otherwise (no player's hit — lava, a fall, another mob, a pet wolf — or the
  hitter is dead) the nearest living player, as single-player always has: a
  local one or, since review D2b LOW-5, a joiner (`GameServer::joiner_bodies`:
  present, living joiners' server bodies), whichever stands nearer (a tie goes
  to the local player). Before, only local players were candidates, so a
  lending host's own player — at any distance — took the kill counter,
  `KillMob` and (for a wild Nostrich) the Vow for a death beside a joiner; a
  dedicated server credited nobody. This inherits single-player's unbounded
  "nearest living player" rule, Vow included.

**A slot's next occupant inherits nothing (review D2b MEDIUM-1).** Slots are
reused (the lowest freed remote slot), so a stamp naming only the slot would
credit whoever holds it later: a cow joiner A hit, dying after A left and B
was given A's slot, used to send B the kill — and for a wild Nostrich, the
Vow. Two guards:
- **Forget on release.** `release_slot` queues `(slot, generation)` on
  `GameServer::released_joiners`; the next `GameServer::tick` starts with
  `forget_released_joiners` (on a lending host that is inside the lend window,
  on the host's real ECS — a release can happen outside it, an operator kick):
  every `LastAttacker` and `InLove::fed_by` naming that connection becomes
  `Attacker::Departed` (no slot: it credits nobody, and a bee chases nobody),
  and a Bear or Hyena in `Aggro` against the slot, or a bee in `Sting`
  against it, calms down (`Wander` / `Lazy` / `Idle`; they store the slot
  itself, and a bee's sting lands on whoever holds the slot when its window
  closes, at any distance). A goat's charge needs no reset: it lands only on
  a body still within reach of the goat. The stamp is replaced, not removed:
  removed, the death would fall to the nearest-player fallback — on a lending
  host, the host's own player.
- **Generation check.** `GameServer::queue_kill_event` and `queue_bred_event`
  take the stamp's generation and drop it unless the slot is still held by
  that connection (`is_joiner_of_gen`) — covering the window between a release
  and the next tick, and any stamp the forget pass never saw.
A raider killed by a departed joiner counts the raid down and credits no
defender, like any joiner's kill (`Attacker::is_joiner`).

Where the sweep runs:
- **Lending host:** `GameServer::run_host_death_phase` borrows the actual host
  World/ECS at the early death boundary, before client projectiles. Shared
  `sim_death` rescues eligible pets, then drops and attributes real deaths
  once over slot-indexed trusted locals and generation-stamped joiners. Local
  notices drain immediately through `SimEvents::Deaths`/`credit_kill`; remote
  credit uses the existing personal/kill-event path. Colocated tame flags and
  cargo follow exact entity IDs. A rescue creates neither loot nor kill credit.
- **Dedicated server / `--no-lend`:** the same shared pass runs at the existing
  late post-projectile server boundary. Dedicated servers now rescue pets and
  decrement raid/hideout state too; they award no local defender contribution
  and add no joiner monetary settlement. `--no-lend` retains its separate client
  sweep for local credit; its server copy credits only remote players. Both
  copies forget departures, so slot reuse inherits no attacker or pet grudge.
- **Bounded death delivery:** 32 candidates per phase; reserve local batch and
  outbox slot by allocated capacity (16 KiB), plus remote worst-case fan-out
  (256 pending/16 KiB), before death/rescue/world/credit mutations. Full queues
  defer inert victims without dropping critical effects. Initial cull/rescue
  eligibility survives delay. Save/capture refuses unresolved deaths rather
  than reloading their pets/cargo alive; autosave remains due for retry.
  Pending-death host preparation refuses guests and signed joiners while it
  waits, then retries after drain. Its explicit runtime waiting marker is the
  only retry exception: ordinary preparation/disk errors remain latched.
- `HostedServer` sends each queued kill as `KillEvent` to the killer alone,
  after the tick, validating the queued connection generation again so a
  reused slot cannot receive its predecessor's effect. `KillEvent.reason`
  (review D2b LOW-6; it was `cause`, always
  `MELEE`, though a mob keeps no record of its killing blow) says why the kill
  was credited: `kill_reason::LAST_HIT` (0, this player's hit was the last a
  player landed) or `NEAREST` (1, the nearest-player fallback). The joiner's
  client runs `GameState::credit_kill` — the single attribution site's effects,
  extracted: the kill counter (bounties), the `KillMob` challenge, the smoke
  puff, the Nostrich's Vow (not for a `TAMED` victim) and the villager-kill
  reputation penalty.

**Breeding credit (review D2b B2).** A fed animal records its feeder
(`breeding::InLove::fed_by`, the `mob_interact::Actor::who` of the feed), and
`breeding::NewBaby` carries both parents' feeders. The breeding step
(`breeding::step`, run by the shared mob simulation `sim_mobs::breed` — in the
server's tick on every server since D4 slice 3) credits each baby
(`breeding::breed_credit`), and the server routes it: every
joiner who fed a parent gets one `PlayerEvent::Bred { offspring }` (v70,
appended; queued with the same generation check as a kill), on which its
client fires `BreedAnimals { offspring }`; the host client fires its own
`BreedAnimals` only when one of its players fed a parent (or a feeder is
unknown). A breed only joiners fed never completes the host's trial step.

Closed by C3c-2 (v81): a joiner's bow or slingshot shot is the server's
projectile, owned by the joiner (`entity::Shooter`, `Attacker::Remote`), so
it lands on the server's mobs and credits the joiner (§4.2f "Use requests").
Closed by D4 slice 3: a dedicated server runs species AI, breeding and Leads
(`sim_mobs` in `GameServer::tick`), so feeding, taming, Leads and pet commands
are served there (above).


### 4.2e A joiner's inventory: what the server computes (as built, protocol v72, C1; v74, C2b)

Inventory authority, merge 1 of 3 (owner O-7 #2: per-npub persistence saves
the SERVER's copy of a joiner's inventory, never a client-asserted snapshot,
so the server learns every gain and consume, smallest first). Applies to every
server-simulated player (joiners and guests); a host's own local slots are
unchanged (their client decides, as in single-player).

**Only a native joiner's edits reach the server.** What follows assumes the
joiner's client sends its edits and their `mined` tags, and only the native
client does: `game_loop`'s break arm queues them (`pending_block_changes`,
`pending_mined`) on native only. There is no web join path any more (the web
rule, G4b-1): the wasm "Join Game" arm, the kiosk auto-join and the browser's
WebSocket client are gone, and the dedicated server's Docker image ships only a
static stub page (D-G4d-1; `index.dedicated.html` and its
`AXENSTAX_DEDICATED_WS` auto-join were removed). A browser never joins, so no
browser joiner's edits or break drops reach this section; the earlier note about
browser guests keeping client-side break drops (Review C1 MEDIUM-2) is history.

**Break drops are the server's.** A joined client's survival break arm still
breaks the block in its own world and sends the `BlockChange`, and now tags
the cell in `InputPacket.mined` with the tool it mined with (`WireItem`,
sampled before the strike wore it — the strike that breaks a pickaxe still
yields). It takes nothing itself (`break_drops::take_yield`). When the server
accepts that edit it yields the break with the same functions the
single-player break arm runs (`break_drops::break_yield`), on its own world
as it stood before the edit:

- a harvested crop (`growth::crop_break`): its drops, the cell left as its
  replacement (air above the original soil for field crops, a regrowing root for mature papyrus);
- otherwise, when the tool's tier allows (`crafting::can_harvest`), the mine
  drop (`BlockRegistry::mine_drop_with_seed`) plus any bonus stack;
- a Satori (Spec 06 §2.2c), rolled on the WORLD's Proof-of-Play secret
  (`GameServer::pop_secret`: a dedicated server's from the world meta; a
  host's handed in from its client every tick) and the world's exposure map
  (`World::pop_exposure`, which travels with a host's lend); never from a
  player-placed block.

Seeded by the server's tick and the cell (`break_drops::drop_seed`). The
stacks go into the server's shadow of the joiner's inventory and to the
joiner by `InventoryGrant`, per connection, at once (not via
`pending_item_grants`, which `GameServer::tick` clears). The cell is then
natural again and its pure-deepslate neighbours start their exposure clock,
as after a client's own break.

Only a tagged cell is yielded: an edit that empties a cell untagged — a
bucket scoop, an Eraser on blueprint paper, a lifted Latent Print, a cell the
joiner's own pistons or kegs cleared — yields nothing (that is why the tag is
on the wire: the server can't tell them apart from a mined block, and the
`held_kind`/`held_id` pair carries no tool type). Only a cell whose break
yields anything is yielded: a tag on a water, lava, fire, smoke or empty cell yields
nothing (the shared break rules' `break_drops::yields_drops`, which
`joiner_inventory::minable` reads). Since 0.11.0 the Survival break gate and
the Mirror server both refuse mining water or lava. Emptying a fluid cell
requires a bucket fill judged legal or subject to the existing drift rule.
The joiner's live block and meta changes update both source sets used for
bucket aim without starting another spread. **A tag is its own
edit's, and yields once (FU1, C1 verify N4).** The client pairs each tag with
the edit its break made, at the source (`remote_client::pair_tags_with_edits`:
the last edit of its cell that tick that emptied it, else the last of its cell
— a harvest), carries the pair together (`input_carry_over`) and sends a tag
only in the packet carrying its edit — one tag per mined edit, no per-cell
merging. The server pairs each tag with its own edit as the input is read
(FU4a, FU3 verify L2: `edit_queue::EditGroup::new`): walking the edits in
order, an edit of a cell with a tag still unpaired takes that cell's next tag
if it empties the cell or harvests a crop there (judged from what the cell
holds by then: the input's own earlier edits of it, else the world). From then
on the tag goes where its edit goes — classified with it
(`HostedServer::classify_joiner_edit`: a `Break` yields; dug fire
yields nothing), refused with it, dropped with it at the edit queue's cap — and
is never "the cell's oldest unused tag" at processing time (FU1-FU3: a refused
crop harvest left its tag for a later edit of its cell, which then yielded the
crop). A later emptying edit of the same cell — an Eraser, a bucket, the
client's own piston, in that input or the next — never takes it, and a fill
never takes one, so a place-then-break (or break-then-place) of one cell in one
input consumes the placement and yields the break (FU1 item 3; a tagged fill
used to be unchecked). Until FU1 tags paired with edits by cell,
and a carried tag rode again beside any later edit of its cell. The client
holds back (to the next packet, in order) a tagged edit behind an untagged
edit of its own cell in the same packet, so an untagged emptying edit can
never take its tag. Tags live for one input on the server: a refused edit's
tag yields nothing and goes with the input. The server reads at most
`MAX_MINED_PER_INPUT` (16) tags from one input — its DoS guard. The client
never sends more: from the 17th tagged edit its edits wait for the next input,
tags and all, and an edit trimmed at the packet's byte cap takes its tag along
(`RemoteClient::send_input`, oldest first). The carry-over is lossless and
bounded by the edits' own cap (`INPUT_CARRY_OVER_MAX_CHANGES`: a tag is
dropped only with its edit), so only a modified client's extra tags are ever
ignored (review C1 LOW-3: 16 carried-over tags used to go out ahead of a new
one, which the server never read). An edit past the server's
4-per-tick edit budget waits for the next tick with its tag (FU3, §11.2a). A
refused edit (reach, plot, a dead joiner's) is sent back, tagged or not: the
block reappears on the client, nothing is yielded and no drop is lost (the
strike's tool wear, client-side, stays spent). A tagged edit that doesn't leave what the
server's yield would (the joiner's copy of the cell disagreed) yields nothing
and is counted unchecked. Creative yields nothing. Tool durability stays the
client's. Inventory full: the client is granted the whole yield whatever the SHADOW
holds, and what the shadow can't hold is tallied (C2b-fix, "Grant overflow"
below); what doesn't fit the CLIENT's inventory comes back as a real ground
item at its feet (C3a-fix-1, D-M2: `ItemAction::GrantUnfit`), as for every
grant.

**Every block a joiner puts into a cell is player-placed**, whatever the
edit was classified as below — a plain placement, a fill with a tool claimed
in hand, anything in creative — as the client's own placements always are (review C1 MEDIUM-1: only a plain
placement used to be flagged, so a modified client could refill a cell that
had just yielded a Satori by another accepted path and mine it again — the
roll is deterministic per cell and the cell's exposure entry stands — for a
Satori every two edits). The flag is set at the one point every accepted
joiner write goes through (`HostedServer`'s apply loop, right after
`set_block`), and only when the block changes (FU1, C1 verify N1: an accepted
edit that leaves the block as it was — a meta-only toggle of a generated
door, or a modified client "replacing" natural deepslate with itself — puts
nothing into the cell, and used to flag natural cells, killing their Satori
for everyone): a non-air block is player-placed; a break the server yielded
leaves the cell natural again (AIR, or a harvested crop's tilled soil), as
single-player's break arm does; any other emptying edit leaves it natural.
So a Satori, like any seed- or exposure-driven drop, rolls only on a natural
cell, on the server as in single-player (`break_drops::break_yield` gates on
`World::is_placed`; Spec 06 §2.2).

**The shadow** (`ServerPlayer.inventory`, `joiner_inventory`). Empty at attach
(the inventory the joiner arrived with is not on the wire), then fed:

| Change | Source | Shadow |
|---|---|---|
| Server-side pickup (mob loot, spilled containers, dispenser drops, a joiner's Q-drop) | `entity::tick_item_pickups_for`, decided on a scratch copy of the window with its waiting events applied | gains, as a window event (C3a-fix-1, §4.2g); the client gets the whole stack even if the shadow is full (overflow tallied when applied) |
| A break the joiner mined | `break_drops`, above | gains the yield |
| An accepted interaction's products (wool, a milk bucket, a Lead back) | D2b, §4.2d | gains |
| An accepted interaction's `consume_held` | D2b | takes, owed from wherever the item is (`joiner_actions::take_owed`, the client's own rule) |
| A plain block placement | the edit, classified below | takes one from the held hotbar slot on a match |
| An accepted `Eat` (C2a) | §4.2f | takes the food, owed |
| A window op (C3a-2a, `WindowOp`): a slot move, drag, sort, lock, trash, armour equip, the craft result click, a close returning the grid | §4.2g | the same `window::apply` the client ran, on the server's copy of the window (36 slots, armour, cursor, grid) |
| A server-landed hit (C3a-2a) | §4.2g | wears the server's copy of the armour (`window::wear_armour`) |
| An accepted swing (C3a-2b) | §4.2d, §4.2g | wears the weapon where it now is, from the swing's slot |
| A grant's unfit part the client reports (C3a-fix-1, `ItemAction::GrantUnfit`) | §4.2g | gives back what it holds of the grant beyond what the client kept (none in lockstep); the part becomes a real ground item |

Since C3a-fix-1 (v76) every row the server originates — a pickup, a yield,
a product, an owed take, armour and weapon wear — is a **window event**: the
server numbers and sends it but changes its copy only once the client reports
it applied it (`window_events`, §4.2g), so a click, an edit or a request the
client made before the event finds the server's copy as the client's was.
The rows the client originates (a placement, a window op, a Q-drop) apply in
the client's order already.
| A Q-drop (C2b, `ItemAction::Drop`) | §4.2f | takes the item, owed; the item becomes a real ground item |
| A block-edit use (C3c-1, v80: a bucket filled or emptied, a seed or reed planted, bone meal, fertiliser, salt, an Eraser, a rubber tap, a hoe) | the use edit and its `UseTag`, "Block-edit uses" below | takes what it used (owed, from the tag's slot first), wears its tool, adds its product less what the client's bag couldn't take (`add_item`); that part (`UseTag.unfit`, C3c-1-fix v82) is a real ground item; a refused use is undone on the client from its own record |

**Grant overflow (C2b, reversed by the C2b-fix, 2026-10-07; no wire change).**
`HostedServer::grant_to_joiner` (a break's yield, an interaction's products)
adds each stack to the shadow and sends the client the WHOLE stack by
`InventoryGrant`. What the shadow has no room for is tallied as
`PossessionTally::grant_overflow` and never spilled: the client holds it. C2b
first spilled the overflow at the server body's feet and granted only what
landed, on the premise that the shadow frees room; the C2b verify (M1) showed
it doesn't in ordinary play. The shadow holds MORE than the client after
container deposits, a worn-out tool (it vanishes on the client but keeps its
slot in the shadow), armour put on, bucket, seed and hoe consumes and a death
without retrieval, so it fills by drift, and a spill the joiner's body could
never pick up was a lost item. A joiner's **server pickups** follow the same
rule (`entity::tick_item_pickups_for`, `grant_unfit`): a ground item the
joiner stands on is granted whole and removed, what fits the shadow is added
(when the client reports the grant) and the rest tallied, so a drifted-full
shadow never leaves items on the floor.
**What the CLIENT can't hold (C3a-fix-1, C3a verify D-M2).** The client used
to spill it as a ground item only it saw (`remote_entities::
apply_inventory_grant`): with the shadow-full guard gone, a joiner whose
client was really full vacuumed other players' drops, mob loot and death
scatters into a private copy nobody else could take. Now the client spills
nothing: `apply_inventory_grant` returns the unfit count and the client sends
`ItemAction::GrantUnfit { event, count }` (the grant's window event, after
applying it). The server clamps the count to that grant (one report per
grant; a grant it can't name, or a count past the grant, gives nothing and is
tallied `unfit_clamped`), gives back what its copy holds of the grant beyond
what the client kept (`window_events::return_unfit`: none in lockstep, where
its own `add_item` left the same part out; the overflow the client confirmed
stops counting as `grant_overflow`), and spawns it at the server body's feet:
a real item everyone sees and anyone else can take. Since C3b-fix-b (B-M2) it
spawns only what came back: the grant's overflow (never landed; the pickup
took that item out of the world) plus what the copy gave up
(`take_owed_window`), `min(n, (count - landed) + taken)`; a gap (units that
moved on, say into a chest) spawns nothing and is tallied `unfit_unbacked`,
so a report cannot make items. Since C3b-fix-c (A-L4) the take back is the
one owed search with no hint, an exact match first
(`joiner_actions::take_owed_search`), and the stack spawned is the instance
it took (a worn tool comes back worn, never repaired); only the overflow,
which never landed, is the grant's own instance. The stack is thrown as the joiner's own
(`window_events::spawn_unfit`, `dropper = Some(joiner)`, the Q-drop pickup
delay), so it doesn't take it straight back where the server's copy has room
the client's lacks. That slows the honest-drift loop (pick up, refuse, throw
down) from ten ticks to the delay's thirty; it ends only when the server owns
the window (C3d). For `window_events::UNFIT_HOLD_TICKS` = 100 after a
report, that joiner's pickups follow its window (the effective window, waiting
events applied) instead of the whole-stack rule, so the item it just gave back
is not picked up, refused and respawned in a loop. Pinned by
`window_ops::a_full_joiner_leaves_a_drop_it_cannot_hold_as_a_real_item_at_its_feet`
(on a lending host: the item is in the host's world) and
`a_grant_unfit_claiming_more_than_its_grant_is_clamped`. A modified client
can still claim an unfit part it did hold and pick the spawned item up again:
the same fabrication class as a claimed Q-drop (BRIDGE: possession check,
closes at C3d), bounded by the grants it is sent.
BRIDGE: the whole stack is granted whatever the shadow holds — replace when
C3d makes the server inventory the truth (only what fits is taken).

**On a `--no-lend` host the host can't see or pick up a joiner's server drop**
(a Q-drop, C2b): the owning server's ECS is separate from the host client's,
and a local slot picks up only in its client sim. Not a regression: before
C2b the drop was joiner-local. (A lending host shares one ECS, so it sees and
picks up the drop; a dedicated server has no host.)

Everything else is still the client's alone, so the shadow drifts from the
client's inventory.

**Known shadow gaps — must close before C3 turns the check into
enforcement.** Every source where the shadow holds LESS than the client
(each would make an enforcing check refuse a legitimate placement or
interaction; several give placeable blocks — logs, wallpaper, item frames,
bought blocks):

- the inventory the joiner arrived with (not on the wire);
- client-side pickups of what its own client spilled (a bucket's or a
  purchase's overflow, a death scatter); a grant's overflow (above: the
  client holds what the shadow had no room for, so the shadow holds less).
  (What a joiner takes from chests, dispensers and furnaces left this list
  in C3b-1, §4.2g; from composters, drying racks, campfires, item frames
  and hives in C3b-2, §4.2f "Block uses": a beehive's honey and honeycomb,
  the composter's aged output — the "keg / aged output" this list used to
  name — an item frame's mount, a campfire's cooked pickup and a drying
  rack's withdraw are server-applied requests now);
- vendor, auction and market purchases; raid
  rewards; a pack unequip; armour taken off (fishing left this list in
  C3c-2: a catch is the server's roll and grant, §4.2f "Use requests");
- (face-attachment recovery on a break and the wallpaper peel closed in
  C3c-3b, §4.2f "Face attachments": a joiner's peel is a `Detach` whose item
  is granted, and its break's attachments are spilled once by the server as
  ground items; the joined client grants itself nothing);
- (drying-rack recovery on a break closed in C3b-2: a joiner's accepted
  break of a rack, an item frame or a composter spills what the SERVER's
  holds as ground items, `block_use::take_on_break`, and the joined client
  adds nothing of its view of it);
- slot layout: moving stacks between slots, the client's `auto_refill`
  setting and locked slots (the shadow always auto-refills and locks
  nothing), and a placement charged to the hotbar slot named in the input (a
  scroll after a placement within one send window charges the wrong slot).
  The check keys on the held slot, so layout drift alone mismatches.
  **Closed for the hotbar slot by C3a-fix-1 (v76, C3a verify C-M1):** C3a-2b
  kept the slot of the input that carried an edit (`EditGroup`), which fixed a
  placement waiting in the edit queue while a later input scrolled on, but not
  a scroll within one send window — the input goes out at the slot selected
  at the send. Now each edit carries the slot and hand it was made with
  (`InputPacket.edit_hands`, parallel to `block_changes`; the client stamps
  its unsent edits just before its hotbar selection changes and at the send,
  `window_ops::PendingEdits`), and `EditGroup` keeps them per edit:
  `classify`, `check_placement` and the break wear use the edit's own; an edit
  past the end of the list, or with a slot of 9 or more, falls back to the
  input's slot and hand (the latest input's slot if it names none). Pinned by
  `joiner_inventory::a_scroll_after_an_edit_in_one_send_window_charges_and_wears_the_edits_own_slot`.
  (Window ops mirror layout moves, locks and `auto_refill` since C3a-2a,
  §4.2g.) The hand is stamped after the edit, so the last of a stack placed
  reports an empty hand (classified as a placement all the same);
- (a bucket filled at a source, C1 verify N3, left this list in C3c-1: the
  fill is a tagged use and the shadow swaps the bucket too, "Block-edit uses"
  below; so do an Eraser's sheet and a rubber tap's rubber.)

**Tool wear (C3a-2b, log-only).** A joiner's accepted `Break` whose `mined`
tag names a tool wears that tool in the shadow, at the edit group's hotbar
slot, by the client's own rule (`Inventory::use_tool_at`,
`joiner_inventory::wear_tool`); a tool that wears out leaves the shadow, as on
the client, and the break still yields. A slot that doesn't hold a tool of the
same type and material wears nothing and counts a
`PossessionTally.wear_mismatch`. An accepted `EntityAttack` wears the held
weapon the same way, starting at the swing's own slot
(`EntityAttackPacket.hotbar_slot`, C3a-fix-1 C-L2; the latest input's if out
of range) — a select and a swing in one tick wear the same piece on both
sides. Since C3a-fix-1 the swing's wear is a window event (§4.2g): applied
when the client reports it wore its own. A break's wear (an edit) is applied
in the client's order already. The claimed tool still sets the drop tier and
the damage; enforcement is C3d.

**Tool wear the server never settles (C3a verify C-L1; known gaps).** The
client wears its tool at the break, but four paths reach no
`settle_joiner_edit`, so the server's copy of that tool ends up MORE durable
than the client's (log-only; the same direction as the gaps below):

- a refused edit (`validate_block_edit`: reach, plot or mode) returns before
  it settles;
- a group from an earlier life is sent back unsettled (the sent-back path can
  resync at C3d);
- queue truncation: an edit past the queue's bound is dropped;
- an unpaired `mined` tag: it becomes `Unchecked` and wears nothing.

The former gain/consume gaps are mirrored: eating (C2a), crafting and Q-drops (C2b), window ops (C3a), shared containers (C3b), uses and Plans by marker (C3c), death/graves and fresh kits (v86), and saved join windows/creative Explorer gives (v87, §4.2i). Bounded believed items and unresolved drift remain until C3d; persistence saves the server's effective window rather than accepting a client snapshot.

**Possession check — LOG-ONLY for one release.** An accepted edit that fills
an empty (or water) cell is a *plain placement* when the hand (the input's
`held_kind`/`held_id`) holds a block-item, or nothing (the last of a stack);
a block no item places (fluids, fire, smoke, crops, a piston arm) needs the
hand to hold exactly it. The server checks the shadow's held slot
(`hotbar_placeable_id`) places that block: a match consumes one
(`take_placeable_from_hotbar`, auto-refill included); a mismatch is counted
and logged (name, placed block, slot, what the shadow holds there) and
**never refused or corrected** — the shadow takes nothing. Each mismatch is a
`debug` line; at most one a minute per player is a `warn`, carrying the count
held back since (`MISMATCH_LOG_INTERVAL_TICKS`; review C1 LOW-6: the shadow
starts empty, so a building joiner mismatches on almost every placement this
release, and 20 builders made about four warnings a second). A non-block placement
that carries no use tag (flint and steel, a friction stick), a meta-only toggle and
anything in creative is counted unchecked; a use edit (C3c-1) is never a
placement, whatever the hand reads after it (below). An interaction outcome (or, C2a, an accepted eat) the
shadow can't pay is also a counted, logged mismatch. Counters per connection
(`ServerPlayer.possession`: breaks, matched, mismatched, unchecked); one
summary line (`info`) in the server log when the player leaves.

Why log-only: until crafting, containers and the arrival inventory reach the
server (C2/C3), refusing would refuse legitimate placements. The
`// BRIDGE: possession check` markers (block placement in
`validate_block_edit`, the mined tool and the hand in
`classify_joiner_edit`, `EntityAttack`, `EntityInteract`, `LeadToPost`, and
C2b's Q-drop in `spawn_joiner_drop`) stay until enforcement.

**Block-edit uses (C3c-1, protocol v80; log-only, like all of C3a–C3c).**
Every live right-click that changes one cell and the hand together is a
**use edit**: a bucket filled from a source (`BucketFill`) or emptied into
an air cell (`BucketEmpty`), a seed sown on tilled soil (`Sow`), a papyrus
reed planted (`PlantPapyrus`), bone meal on grass (`GrowGrass`), bone meal or
fertiliser on a growing crop (`GrowCrop`), salt (`Salt`), an Eraser on
blueprint paper (`Erase`), an empty bucket on a live rubber log
(`TapRubber`), a hoe on dirt or grass (`Till`), a door's top half
(`DoorUpper`), and (C3c-3a, v83) a developed Plan hung on a
wall as a cyanotype print (`HangPrint`). One `UseKind` per rule, not per
item (`use_edits.rs`).

- *The tag.* The client stamps a `UseTag` where the use is made, BEFORE it
  spends or wears anything (`GameState::use_tag`, `use_edits::tag`): the
  hotbar `slot`, `used` (one of the item the use consumes; `None` for a tap,
  a hoe, an Eraser, a door top) and `tool` (the hoe's or Eraser's state
  before the wear). The edit's own `EditHand` can't serve: it is stamped
  later, after the use spent its item, so the last bone meal reads as an
  empty hand. The tag rides beside its edit from the moment it is made
  (`window_ops::PendingEdits::push_use`, `RemoteClient::note_edit_uses`,
  the carry-over), never apart. C3c-1-fix (v82) — the arm sets `unfit` once
  its `add_item` has said how many of the product didn't fit (0 or 1;
  `GameState::push_use_edit`), and a joiner keeps its own record of the use
  (below, *Refused*).
- *Pairing.* The server pairs a use tag with the LAST edit of its cell in its
  input (`edit_queue::pair_use_tags`), before it pairs the `mined` tags among
  the rest (a mined tag never takes a use's edit, even a fill that empties the
  cell). For that to be unambiguous the client cuts its edits before any edit
  of a cell that follows a use-tagged edit of that cell in the same input
  (`remote_client::tag_cut`): a second use of one cell (a bucket emptied then
  filled again within one send window), the break of what a use just grew, a
  placement over water it just poured — each waits, with its tag, for the
  next input. (Stricter than "one use per cell per input": any later edit of
  the cell would take the use's tag.)
- *The shared limit.* Mined and use tags count against one per-input limit,
  `MAX_MINED_PER_INPUT` (16 in all): the 17th tagged edit waits for the next
  input with its tag (`tag_cut`); the server reads `mined` first, then use
  tags up to the limit; the edit queue keeps one tag per edit at most
  (`edit_queue::EditGroup`, `(u32, EditTag)`, about 40 B), so its memory bound
  was about 2.25 MB per client (`MAX_DEFERRED_EDITS`). C3c-3a (v83): a Plan's
  32-byte marker makes `WireItem` 36 B and a tag 92 B (a use tag holds two),
  so the worst-case bound is now about 3.1 MB (under 3.5 MB; the measured
  peak at the cap about 2.2 MB). The same inline marker (`PlanData.marker:
  Option<[u8; 32]>`, 33 B) also makes every in-memory `Item` and `ItemStack`
  bigger, in every inventory, container and ECS item: about 32 B each
  (estimated from the layout, not measured). No stated bound depends on it;
  `Option<Box<[u8; 32]>>` would cost 8 B (and `WireItem` would stop being
  `Copy`): the owner's "Box the marker?" call (C3c-3-fix, L4).
- *Order.* A use's product lands on the server's copy when its edit is
  processed (it rides the edit stream, not a window event), so a window op
  the client made BETWEEN two uses must reach the server between them: the
  send cuts its edits at the first window op (or queued request) still
  waiting (`RemoteClient::note_order_cut`, `window_ops::OpLog::first_stamp`);
  the edits made after it wait for the next input, and the op goes right
  after this one (`flush_window_ops`'s `take_before(first_carried_stamp)`).
  This closes the one exception C3a-fix-1's ordered send path had: an edit
  made after a queued request used to ride the input ahead of it.
- *The mirror.* For an accepted, tagged edit, `HostedServer::judge_joiner_use`
  reads the server's world BEFORE the edit lands (`use_edits::judge`: is
  `old → new` an outcome of this use's rule for what it used? Any member of
  the rule's outcome set is legal — bone meal one or two stages, never
  re-rolled; a fill needs a server-side source; a seed needs tilled soil under
  it, a reed water beside its base, a door top a door's BOTTOM half — never
  another top half (C3c-2-fix, F-L2); a tap a live log the server has not
  got on cooldown), and once the edit is in,
  `settle_joiner_use` applies the client's own steps to the copy
  (`use_edits::settle`): take one of `used` (`joiner_actions::take_owed`, the
  tag's slot first), wear `tool` in the tag's slot
  (`joiner_inventory::wear_tool`), add the rule's product (a filled bucket of
  the fluid the server's cell held, the empty bucket back, a Papyrus Sheet,
  one Rubber) with the client's `Inventory::add_item`, so in lockstep both
  sides land it in the same slot. A tap requires a Bucket in the slot (it is
  kept). The rubber tap stamps the SERVER's `tapped_rubber_logs` with the
  server's own tick (a log still on cooldown keeps its stamp), so the log
  regrows on the server's world (a lending host's clock is the server's).
- *One rubber clock (C3c-1-fix, L-2).* A joined client runs no rubber
  regrowth of its own (`tick_rubber_cooldowns` behind
  `remote_client.is_none()`); the server's driver (`GameServer::tick`,
  `rubber::restore_expired_taps`) queues each restore as a block change, so
  the tapper, every other joiner and a lending host's screen
  (`lent_sim_changes`) see the log regrow at the same moment, on the clock
  the server judges taps by.
- *Mismatches, log-only: the copy TRACKS the client (C3c-1-fix, L-1).* What
  isn't legal on the server's world is one of three verdicts
  (`use_edits::Verdict`). **Drift**: an outcome the rule makes for what was
  used, but not from the server's world as it stands — a source that
  flowed, a crop that grew, a cell another player changed, a log on the
  server's cooldown: the cost AND the product are mirrored (the product by
  the server's cell: a drifted fill whose cell holds no fluid any more has
  none, since the tag doesn't say which fluid). A no-cost kind (an Eraser, a
  tap, a hoe, a door's top half) checks nothing it used, so it is drift only
  where the server's `old` is the rule's input or its output (another player
  erased, tapped, tilled or hung a door there first; C3c-2-fix, F-L3,
  `use_edits::no_cost_drift`). **Impossible**: a combination the rule never
  makes (water poured from an empty bucket, salt "sown", an Eraser on stone,
  a tap on AIR): the cost is mirrored, no product. (A tap or a hoe that
  races another player's felling or digging finds AIR and is impossible
  too: the server keeps no record of who broke a cell. The edit still
  applies, log-only, and the copy gets no rubber.) **Unexplained**: the kind can't explain
  the edit at all (`use_edits::explains`: a `DoorUpper` or `Till` tag on an
  ordinary placement) — not a use: the edit falls back to its ordinary
  classification, so `check_placement` sees it. A kind byte this build
  doesn't know is unexplained too. Each is a `PossessionTally::use_mismatch`
  (one log line per kind per connection; counted in the leave summary beside
  `use_mirrored`), and the edit stands, with one exception: bone meal or
  fertiliser on a crop the server already holds at or past the stage sent
  (or bone meal on grass where tall grass already stands) leaves the
  server's cell as it is (applying it would set the crop BACK); the joiner
  gets the server's crop through the block diff it is already sent. That is
  not a refusal (no notice, no send-back, no undo): the cost stays spent on
  both sides. The mirror never makes an item from nothing: a use whose cost
  (or, for a tap, its bucket; for an Eraser, its tool) the copy can't pay
  adds no product.
- *Overflow: what the CLIENT says didn't fit (C3c-1-fix, M-2, v82).* A
  joined client spills nothing of a use's product its bag can't hold
  (`GameState::spill_use_leftover`; single-player (the web build joins no
  server) still drops it locally); its tag says how many
  (`UseTag.unfit`), and the server spawns exactly that as a real ground item
  at the joiner's feet, thrown as its own (`window_events::spawn_unfit`),
  whatever its copy holds; the copy adds `product − unfit` by `add_item`, and
  what of that doesn't fit the copy is only counted (`use_copy_overflow`),
  never spawned (the client holds it). So the world's items are conserved
  whichever way the copy has drifted: a copy FULLER than the client (a spend
  not mirrored) spawns nothing extra, and a copy EMPTIER than the client
  (empty at attach) no longer loses the client's overflow. An unfit spawn the
  copy can't corroborate — it couldn't pay the use's cost (empty at attach,
  or a modified client claiming a bucket it doesn't hold), or it had room
  for the product — is believed: 1 a unit charged to the joiner's believed
  bound (`BelievedBucket`, 64 deep, 4 a second; creative unbounded),
  tallied `use_unfit_believed`; past the bound nothing is spawned
  (`use_unfit_refused`). Only an unfit the copy also failed to fit after
  paying the cost spawns free. An honest full-bag joiner just after attach
  pays a few units of the bound (BRIDGE until `InventorySync` gives the copy
  what the joiner arrived with), and past the bound an honest full-bag use
  loses its product: per-unit believed deposits that have just drained the
  bound (a 64-stack deposited into a chest just after attach) leave nothing
  for the use's unfit, which is then neither on the client nor spawned
  (C3c-1-fix verify F-L4; narrow — the refill outpaces uses as soon as the
  deposits stop). A refused use spawns nothing. The Eraser's
  sheet: single-player still loses it on a full bag; a joiner's tag carries
  it as `unfit`, and the server spawns it.
- *Refused: told, and undone on the client (C3c-1-fix, M-4, v82).* A use
  edit the server refuses (reach, a plot, the play mode, an economy block,
  bedrock; a door's top half with no door below) is sent back unsettled —
  its copy untouched, nothing spawned for its `unfit` — and the joiner is
  TOLD: a `RefusedUse { x, y, z, kind, note }` in its next `StateUpdate`
  (`refused_uses`, queued per joiner by `HostedServer::refuse_use` and sent
  in line after the tick's block changes, so after the send-back; tallied
  `use_edit_refused`). `note` is an existing `ItemNote` (`EditRefusal::note`:
  `OutOfReach`, `NotHere`, or silent `None`). The honest client undoes the
  use from its OWN record (`use_edits::SentUses`, recorded where the use is
  made: the cost it spent, the product that LANDED, `product − unfit`),
  never from the notice: it takes the landed product back with the shared
  owed-take search, exact first (`take_owed_held`: the slots, the grid, the
  cursor), gives the cost back (to its own slot when that is empty or joins
  it), and shows the note's toast (`GameState::undo_refused_uses`). **The cost
  comes back only when the landed product came back in full (C3c-2-fix,
  F-M1).** A product already gone (emptied, dropped, deposited) is a
  shortfall, logged, and NOTHING is given back: the act that spent it may
  have been accepted (an empty of the filled bucket gives its bucket back on
  its own), so returning the cost too minted one (a refused fill emptied
  inside the notice's latency: a bucket a cycle, on an unmodified client).
  The client may end below the server's copy (a believed deposit or a
  Q-drop already made the product real), never above it. A frame's notices
  are undone NEWEST first (`use_edits::undo_refused`), which is exact for
  chained uses whose notices land together (a fill, then an empty of the
  bucket it filled, both refused, put the client back to its one bucket;
  oldest first it ended with a bucket and a water bucket). Joiners are never
  sent plots, so before this a tap, fill or erase in a foreign plot repeated
  with no limit; now each repeat is undone. *The record's hold.* The server
  acknowledges an input once it has simulated its movement, but its edits
  can wait in the edit queue past the per-tick edit budget (four), and a
  notice can wait behind chunk pushes in the client's outbox, so a refusal
  can arrive AFTER the acknowledgement of the input that carried the use:
  each record is kept `USE_RECORD_HOLD_INPUTS` (100 inputs, 5 s) past the
  input it could first ride (`RemoteClient::next_input_seq` when it was
  made; at most 64 records), refusals are applied before an update's
  acknowledgement lets records go, and a notice matches the NEWEST record of
  its cell and kind. With two DIFFERENT uses of one cell and kind in flight
  (a lava fill refused, then a water fill accepted there, or the same use
  from two slots) the wrong record can be undone: a swap (a lava bucket for
  a water bucket, or the wrong slot), never a mint, since the counts stay
  right (C3c-1-fix verify F-L5). Matching by the input the edit rode would
  need that seq on the wire (`RefusedUse`). Not undone: tool wear (the same bounded gap as a
  refused break's wear), and the edits of a joiner's earlier life or of a
  dead joiner, which are sent back with no notice (its inventory was not
  the one they spent). A creative joiner's uses are mirrored too: its arms
  spend a seed, a bucket or a hoe's durability in creative as in survival.
- *Doors.* A door is placed as two edits: the bottom half (a plain placement,
  which pays for the door) and then the top half, tagged `DoorUpper` (no cost,
  no gain), so the server and every other player see a whole door (before
  C3c-1 only the bottom half was sent). A door with no headroom, or a Plot
  Marker whose claim would overlap a foreign plot, is refused BEFORE the item
  is taken (Spec 05): nothing is taken, refunded or sent. **Doors break
  whole on every seat:** a joined client's two break arms predict both halves
  disappearing but send only the selected primary half (with its `mined` tag
  in survival; creative sends an untagged primary). Host/local broadcasts
  retain both halves. The server always removes an accepted primary's live
  matching pair and settles its attachments once. Two modified mined tags
  yield one door: the second sees AIR. A refused primary restores its live
  authoritative pair too through the existing 64-credit send-back budget,
  including dead, earlier-life and awaiting-Replace drains. Derivation uses
  server metadata only. Exhausted credits or a concurrently replaced non-door
  target cannot guarantee paired correction; C3d resynchronisation remains
  pending. `DoorUpper` still requires a bottom half; C3d also requires that
  bottom to have been placed by the same edit group.
  On a Strict seat (C3d run 18) a door is instead ONE typed `DoorPlace`,
  its break a typed `Edit` whose pair is derived once, and its toggle a
  typed `ToggleBlock` (see `0x44` `Action`, "Doors"). A door, gate or
  trapdoor TOGGLE is a typed `ToggleBlock` on a Mirror seat too (C3d run
  19): the server applies the same `FlipEach` footprint, validated as a
  joiner's block edit, and every player sees it; a host's toggle is
  recorded on its edits like any other (see `0x44`, "Doors open for
  everyone").
- *The cyanotype hang (C3c-3a, v83).* A developed Plan aimed at
  a wall face is hung: the AIR (or water) cell before the face becomes a
  `CYANOTYPE_PRINT` and the Plan is spent (in both modes; the print keeps no
  plan data). Its edit is a use edit tagged `HangPrint`, the tag stamped
  before the take, its `used` the Plan by marker (`WireItem::Plan`, see §4.2f
  "Plans"). The server decodes `used` to its marker placeholder
  (`inventory::PlanDecode::Marker`) and judges: legal when the Plan is
  developed, the new block is a print, the old cell AIR or water, and some
  horizontal neighbour of the cell is a wall (not AIR or a fluid) — the
  server sees only the cell, not the face the client aimed at, so "some
  side" is its nearest faithful form; a developed Plan where the server's
  cell has moved on is drift, a latent one impossible. `settle` takes the
  placeholder by marker (`joiner_actions::same_item`: the exact pass and the
  kind pass both match a Plan by marker), so with two Plans in the copy the
  hung one goes, wherever it is. The hang makes nothing (`unfit` 0). A
  refused hang is undone from the client's record, which keeps the REAL Plan
  it spent (`GameState::push_use_edit_costing`: a Plan's body is not on its
  tag), so the Plan comes back whole; the copy, which never applied it,
  keeps its placeholder. (C3c-3-fix, L3b: if the Plan's slot was refilled
  meanwhile and the bag is full, the undo never destroys the body: it goes
  on the cursor when that is empty, else into `SentUses`' small parked list,
  re-seated at the first free slot every frame and logged, and forgotten
  only when the session ends. The window digests drift until then, log-only.)
- *Not uses (C3c-2, C3c-3).* Lighting a campfire by friction, flint and steel
  or a Firestarter, the bow, the slingshot, carts and fishing are requests
  since C3c-2 (§4.2f "Use requests"); a Plan minted by a capture is a
  request since C3c-3a (§4.2f "Plans"); wallpaper, blank paper and their
  peel are requests since C3c-3b, and a capture commit's paper tiles leave
  the server's world with its mint (§4.2f "Face attachments"); a Plan laid
  flat, a laid Blueprint lifted, a latent print lifted and Plan Build are
  refused for joiners (C3c-3r). Flint on
  a flammable block (FIRE) and the hand-lit keg fuse are unreachable code
  (nested under the campfire arm) awaiting an owner call.

**Known limits (C1).**

- *The tool a break claims is the client's word* (`MinedBlock.tool`, under
  the possession BRIDGE): a modified client can claim a diamond pickaxe it
  doesn't hold, which unlocks every tier and the Satori roll. C3's planned
  enforcement covers placements only; the claimed tool needs its own check
  against the shadow.
- *No break-time check yet*: a tagged edit yields at the full edit budget
  (4 a tick), whatever `break_time_ticks(block, tool)` says. Both this and
  the tool claim go to C3 / anti-cheat.
- A tag on a fluid, fire, smoke or empty cell yields nothing (above).
- *Dedicated player isolation (v87)*: server-simulated players are saved in per-npub sidecars, excluded from `WorldSave.players` and legacy player 0 fields. Solo-opening/exporting a newly saved dedicated world no longer carries a joiner's inventory (§4.2i).

#### Plan and economy refusals (C3c-3r, 2026-10-08; no wire change)

The server cannot yet mirror a Plan (until C3c-3a, v83, it had no wire form; a Plan now rides as a marker, but only the capture-art mint, the capture-commit mint and the print hang are mirrored) or an economy block's private state, so a joined client (`GameState::joined()`) is refused these actions. Each refusal changes nothing on the client (no take, no world change, no sound, no edit or request sent) and shows a toast; the texts are constants in `remote_mobs` beside `JOINED_INTERACTION_TOAST`. Single-player and a host's own seats are unchanged.

| Action | Toast |
|---|---|
| Q on a held Plan (it used to be thrown into the client's own world and picked up again) | "A Plan stays with you here." |
| Laying a Latent Plan flat | "Lay Plans flat in your own worlds." |
| First-strike peel of a laid Blueprint attachment (the strike is spent; the block is not broken behind it) | "Only the one who laid it can lift it here." |
| Plan Build, Auto: **superseded by S6b-2 (v114, §4.2k)**. A signed-in Mirror seat now builds through packet 86 and `ItemAction::PlanBuild`; only a Strict seat is still refused ("Auto build isn't open to this seat here. Use Guided.", the panel stays open and Guided is unchanged), and a guest is told "Sign in to build in someone else's world." | (was "Auto build works in your own worlds. Use Guided here.") |
| Opening a vendor, tip jar, auction, market hub, bazaar, bounty board, repair bench or drafting table (commission), or clicking a Builder villager | "Shops and markets work in your own worlds for now." |
| (C3c-3-fix, M1) Fuelling a Steam Generator (the fuel went into a private power device in the client's copy and the real generator got nothing) | "Machines work in your own worlds for now." (`JOINED_MACHINE_TOAST`) |

Also for a joined client: its break arms recover no attachment at all (C3c-3b, replacing C3c-3r's keep-the-Blueprint rule: the server spills each one once and its stream takes them out of the client's copy, §4.2f "Face attachments"); the Latent-to-Developed sun tick (`tick_develop`, `tick_develop_attachments`) and the auction settlement sweep do not run on it (a render stub pushed as Latent would otherwise develop on its own clock, independent of the host's). Pinned by `test_integration::joiner_refusals` (source lint: each refused arm tests `joined()` before its first inventory or world change) and the `game_harness_a_joiner_cannot_*` / `game_harness_a_joiners_plan_is_not_dropped` GPU tests. Not changed here: the capture, hang and capture-commit arms (C3c-3a) and wallpaper and blank paper (C3c-3b, requests).

A sweep of `game_loop.rs` for other joined paths that take an item into a private block entity found only the Steam Generator (C3c-3-fix); the other fuel and item takes are already requests (campfire, composter, hive, drying rack, item frame: C3b-2, C3c-2), refused (economy blocks, above), or unreachable (the hand-lit keg fuse sits under the campfire arm, wears a tool and takes no item; local-mob Lead, feed, tame and pack arms need a mob in the joiner's own ECS, which it purges every tick).

### 4.2f Item actions (as built, protocol v73, C2a; v74, C2b; v79, C3b-2; v81, C3c-2; v83, C3c-3a; v84, C3c-3b)

A joiner's eating and sleeping are requests the server decides, because the
server runs the joiner's hunger and owns its health (§5.3.2). C2b adds
`Craft` and `Drop`, which the server mirrors and never answers: the client's
craft stands, and its Q-drop becomes a real server item. **C3a-2a (v75)
retires `Craft`**: the craft is the window's result click, a `WindowOp`
(§4.2g); a v75 server ignores an `ItemAction::Craft` and tallies it
(`PossessionTally::crafts_ignored`), still counted against the item-action
budget.

**Wire.** `PacketType::ItemAction = 62` (C→S): `ItemActionPacket { seq: u32,
action: ItemAction }`, with `ItemAction::Eat { hotbar_slot: u8, held_kind: u8,
held_id: u16, held_full: WireItem }` (the held-food claim, mirroring
`EntityInteractPacket`'s) or `ItemAction::Sleep { bed: [i32; 3] }`; C2b
appends `ItemAction::Craft { grid: [(u8, u16); 9], table: Option<[i32; 3]> }`
and `ItemAction::Drop { hotbar_slot: u8, held_kind: u8, held_id: u16,
held_full: WireItem }`; v76 appends `GrantUnfit { event: u32, count: u8 }`
(§4.2g) and v79 `UseBlock { cell, hotbar_slot, held_kind, held_id,
held_full }` ("Block uses" below); v81 appends `Shoot`, `PlaceCart`, `Cast`
and `Reel` ("Use requests" below); v83 appends `PlanMinted`
("Plans" below); v84 appends `Attach` and `Detach` ("Face attachments"
below). The enum is append only: Eat = 0, Sleep = 1, Craft = 2,
Drop = 3, GrantUnfit = 4, UseBlock = 5, Shoot = 6, PlaceCart = 7, Cast = 8,
Reel = 9, PlanMinted = 10, Attach = 11, Detach = 12
(`protocol::item_action_variant`, pinned on the wire bytes). `ItemActionOutcome = 63` (S→C, to the asker alone):
`{ seq, accepted, consume_held: u8, note: u8 }` (v76 appends `window_event:
u32`, v79 `wear_held: bool`, v81 `bite_after: u16`). The `seq` is shared with
`EntityAttack` / `EntityInteract` (one `JoinerActions` sequence), and the
client queues both kinds of outcome in one list in arrival order
(`remote_client::RequestOutcome`): answering a later request first would
forget an earlier one still waiting. Web joiners send both requests too.

**Budget.** Item actions have their own per-tick, per-client budget,
`MAX_ITEM_ACTIONS_PER_TICK = 4` (not `MAX_ENTITY_REQUESTS_PER_TICK`, whose
excess is dropped): one past it waits in the client's inbound queue for the
next tick, with everything sent after it (§11.2a) — never dropped, never
refused for budget. Every `Eat` and `Sleep` read is answered; a `Craft`,
`Drop` or (v83) `PlanMinted` is never answered (its `seq` still moves the
shared sequence on, `JoinerActions::unanswered`, and claims nothing). Crafts and drops count
against `MAX_ITEM_ACTIONS_PER_TICK` like any item action. A `Drop` is also
paced (below).

**Eat.** The client (its right-click with food in a hotbar slot) checks what
single-player checks — food in hand, hunger below max or health below max,
read from the server's copy (`own_hunger`, `health_sync`) — then claims the
food through `JoinerActions` (`Asked::Eat` uses one; `can_afford`; the claim
ends on the server's acknowledgement, §4.2d) and sends `Eat`. It eats, feeds
and heals nothing itself. **Eating is paced in ticks, one request at a time
(C2a verify M1):** it needs `PlayerSlot.eat_cooldown` (fixed ticks, counted
down in the fixed-tick `tick()`, never per frame) at zero, arms it to
`item_actions::EAT_COOLDOWN_TICKS` (16, 0.8 s) when it asks (and keeps
setting `place_cooldown` for the bite's length), and sends no new `Eat` while
an earlier one is still in flight (`JoinerActions::eat_in_flight`: its entry
still claims, so a request the server passed by does not block eating for
good). The server (`item_actions::serve_eat`)
refuses unless the body is a joiner's, in the world and alive (`NotNow`), its
eating cooldown is spent bar the jitter slack (`TooSoon`;
`ServerPlayer.eat_cooldown`, counted down each server tick; it accepts once
the cooldown is at most `EAT_JITTER_SLACK_TICKS` = 4, so two accepted eats
are at least 12 ticks apart), the claim is food (`Item::food_value`,
`NotFood`) and hunger or health is below max (`NotHungry`). Accepted: the
food is taken from the shadow inventory by the owed rule
(`joiner_actions::take_owed`; a shortfall is a counted, log-only possession
mismatch), and `item_actions::eat` — the function single-player's right-click
runs — heals and feeds the body by the food value and applies
`eat_poison_ticks` (0 today); the outcome says `consume_held = 1`. The client
then takes the food it claimed (owed, `joiner_actions::apply_item_outcome`)
and fires `ChallengeEvent::EatFood`; the new hunger and health arrive with
the next `StateUpdate`. Refused: nothing is taken, and the note's toast is
shown ("You're not hungry."), except `TooSoon`, which is silent (the client
paces itself, so it only follows arrival skew).

**Sleep.** The client sends `Sleep { bed }` for a right-clicked bed (the old
`world_exit::sleep_allowed` refusal is gone). The server
(`item_actions::serve_sleep`) refuses unless the body is a joiner's, in the
world and alive (`NotNow`), the cell holds a `BED` in the server's world
(`NotABed`), within the block reach of the server body's eye
(`hosted_server::block_change_within_reach`, no held-item bonus;
`BedTooFar`), it is night by the server's clock (`NotNight`) and the joiner
has not slept this night (`SleptTonight`). Night is ONE rule both sides call,
`item_actions::is_night`: sky brightness below 0.3 from
`camera::compute_sun(world.effective_world_time(world_time))` (day-locked
worlds never sleep, night-locked always may). Once a night: the server counts
nights at each dusk of its raw clock (`item_actions::NightCalendar`, observed
every tick after the clock advances, and again by the `Sleep` arm just before
it reads `tonight()` — idempotent for the same reading — because a lending
host sets the clock before inbound processing and a `/time` jump lands there
too, so the calendar can be one tick behind the clock (C2a verify L1); a host's sleep jumping the clock to
morning, or `/time`, just starts the next night at the next dusk; a
night-locked world counts its raw cycles) and marks the night on the player
(`ServerPlayer.slept_night`). Both are saved (the calendar with the world's clock,
Spec 02 §8.4; the mark in the joiner's record, §4.2i), so a second sleep in one
night is refused across a restart too. Accepted: the server sets
`ServerPlayer.spawn_pos` to the bed (`item_actions::bed_spawn`, on top of the
bed, centred), so a later `Respawn` stands the body there (`standing_spot`),
and heals the body to full, leaving hunger alone (as single-player does).
The client sets its own spawn point to the same spot and toasts "You feel
rested. Spawn point set."; a refusal toasts the note ("You can only sleep at
night.", "You've already slept tonight.", "That bed is too far away.").
**A joiner's sleep never skips the night**: the clock is the host client's
until D4 (`SimSystem::Clock`); a host's own sleep is unchanged and skips it
for everyone. The far-respawn column wait still holds: on a lent world the
host's streamer anchors a dead joiner's spawn column
(`lent_respawn_columns`); a server that owns its world loads that column
itself once the respawn is due (`handle_respawn`), since a bed can be far
from the join spawn's 3x3 and the dedicated streamer's anchors. The bed spawn
is persisted per npub with health and hunger (v87, §4.2i). The slept-tonight mark survives reconnects and, since format 60 and record v5, restarts (§4.2i).

**Known limits.** The server's eating cooldown is the client's 16 ticks less
a 4-tick jitter slack (arrival skew between two requests sent 16 ticks
apart can bring them 13 apart); a client that paces itself in ticks and keeps
one request in flight is never refused. A refusal that does happen is silent,
and the cooldown is a rate limit only: the food comes off the shadow
either way. The food an `Eat` claims is the client's word until the shadow is
enforced (C3).

**Craft (C2b; retired in v75 by C3a-2a, §4.2g — kept as the record of what
the window op replaced).** The 2×2 player grid and a crafting table's 3×3 grid both
craft at one site, the click on the result (`ClickTarget::ResultSlot`, the
window rule `WindowClick::Result` in `window::apply`, C3a-1; the recipe book
only fills the grid). On a joined client, before the click, the claims gate
(§4.2d, `may_craft`) may stop it; when the click actually crafted
(`ClickResult::Crafted`), the client sends `Craft` with the grid
as it was BEFORE the craft consumed it (`item_actions::craft_grid_wire`:
row-major `inventory::item_to_ref` pairs — ingredients are always blocks or
materials, so the pair is lossless) and `table`, the crafting table's cell
`open_table_crafting` recorded (`CraftingUi.table`; `None` for the 2×2
grid). Its own craft stands; nothing is undone. Single-player and a host's
seats are unchanged. The server (`item_actions::judge_craft`, then
`apply_craft` on the shadow, via `serve_craft`; `hosted_server` is glue) in
order: refuses unless the body is a joiner's, in the world and alive
(`NotNow`); decodes each cell (`item_from_ref`; anything but empty, a known
block or a material is `BadIngredient`); runs `crafting::match_recipe` — the
client's own matcher — (`NoRecipe`); and, when the recipe's trimmed bounding
box (`crafting::grid_bounds`) is bigger than 2×2, needs `table` to name a cell
holding `CRAFTING_TABLE` (`NeedsTable`, `NotATable`) within the server body's
block reach (`item_actions::cell_in_reach`, the rule a bed's sleep uses;
`TableTooFar`). Accepted: one of each non-empty cell's item is taken from the
shadow by the owed rule (`joiner_actions::take_owed`; a shortfall is a
counted, log-only possession mismatch), then the output is added (a tool at
full durability, `Tool::new`); an output that doesn't fit is counted, not
spilled, since the client already holds it. A refusal leaves the shadow
unchanged. `PossessionTally` counts crafts mirrored, refused per reason and
outputs that didn't fit, in the summary line logged when the player leaves.
*BRIDGE: `ItemAction::Craft` and its client send site are replaced when C3a
mirrors the craft grid as window state (the result click becomes a window
op); `judge_craft`'s rule (recipe, 2×2 vs table, table reach) carries over as
a standalone pure function.* Since C3a-1 (2026-10-07) the client's window
rules agree with it (Spec 05 §3.6): the player's 2×2 never crafts a recipe
bigger than 2×2 and "Fill from bag" refuses one there; a grid holding a tool,
armour piece or Plan crafts nothing; the result click re-matches the grid
rather than a cached result; and a table's screen closes once its cell is no
longer a crafting table or leaves `cell_in_reach` of the body. So an honest
joiner no longer meets `NeedsTable`, `BadIngredient`, a stale-result
`NoRecipe`, or a screen-left-open `NotATable`/`TableTooFar` (a Reach Claw
holder's screen closes at the server's reach, which has no Claw bonus).

**Drop (C2b).** Q (or D-pad down) drops one of the held hotbar item. It is
edge-triggered — one drop per press, winit key repeats ignored — so before
C2b a client had no drop interval at all. A joined client: not inside
`item_actions::DROP_INTERVAL_TICKS` (4) of its last drop
(`PlayerSlot.drop_ready_tick`), and not when the claims gate (§4.2d,
`can_spend(held, 1)`) says the unit is spoken for — either does nothing;
otherwise it removes the one item exactly as single-player does
(`take_one_from_hotbar`), spawns NOTHING itself, and sends `Drop` with the
claimed item at full fidelity. It sees the server's item as its ghost
(`remote_entities::RemoteItems`). A Plan's body has no wire form (since v83
only its marker, §4.2f "Plans") and keeps the local drop. Single-player and a host's seats are unchanged (a host already
drops into the shared, lent world). The server (`item_actions::serve_drop`,
glue `HostedServer::spawn_joiner_drop`) spawns the CLAIMED item, decoded from
`held_full` (the client's wear is nearer the truth than the shadow's), with
the client's own throw (`entity::q_drop_launch` + `spawn_thrown_item`) from
the server body's eye and look, `dropper` = the joiner's server slot (it
waits out `ITEM_DROP_PICKUP_DELAY_TICKS`, anyone else may take it at once).
It takes the item from the shadow by the owed rule; a shortfall is counted
and logged, and the item still spawns — the log-only rule of placements
until C3. Nothing spawns for a body not in the world or an empty claim; a
dead body's drop still spawns (the client took the item from its hand
before it heard of the death, so refusing would lose it). On a lent world
the item lands in the host's own ECS.

**Drop pacing.** Each joiner has a token bucket (`item_actions::DropBucket`,
on `ServerPlayer`): capacity 2, refilled one per `DROP_INTERVAL_TICKS`,
lazily from the server's tick. A `Drop` at the front of the client's inbound
queue that the bucket can't pay for waits there, with everything sent after
it — the same wait condition as an entity request past its budget
(`waits_for_kind_budget`, §11.2a) — and is never refused or dropped. An
honest client, spacing its drops by the same interval, waits only if more
than two arrive bunched.

**The client-time credit is honest (C3a-fix-2, D-M1).** While a client's
backlog is being replayed (more than ten packets waiting when the read
starts), each new `ClientInput` read credits the bucket a quarter token, so a
catch-up after a stall isn't slowed to real time. An input earns it only when
its tick advances past the last one credited (a replayed or stale input
earns nothing), and the total is capped at the server ticks the client was
silent: `DropBucket::note_inbound` counts, once a tick, that the client has
packets waiting, and the ticks between such ticks are the allowance each
credit spends. A tick on which the client's own Drop holds the head of its
queue still counts as waiting, not as silence. So a client that never goes
silent earns nothing, a standing backlog earns nothing, and a stall earns at
most the honest rate (one quarter token per silent tick). Before, a backlog of
cheap or replayed inputs earned up to 16 times the honest rate, and the
bucket was all that capped the fabricated Drop (the known C3 debt).

**The credit is not banked (C3b-fix-b, A-M1).** The allowance is the silence
just ended, no more: a new silence REPLACES it with the ticks since the
previous tick that had packets waiting (it was summed over the whole session,
so a client silent every other tick for an hour held ~36,000 and could then
run its Drops at the per-tick action budget, 16 times the honest rate, for
minutes). It is capped at `MAX_CREDITED_SILENCE_TICKS` = 60 (a three-second
stall), and the ticks server time already refilled during the silence
(`level(now)` less `level(last)`, 4 ticks a token) are taken off, since the
clock credited them once. Ticks that follow with no silence leave it alone, so
one catch-up spends it over the several ticks its backlog takes to read; a tick
with packets waiting that is not a catch-up forfeits what is left
(`DropBucket::note_not_catching_up`).

**Known limits (C2b).** A modified client can drop an item it doesn't hold,
and that item is then real for everyone (`// BRIDGE: possession check`);
likewise it could report a craft it never made, and the shadow mirrored it
(until C3a-2a: the result click now runs on the server's own grid, so a
craft the server's window can't make is refused there, tallied, and makes
nothing on the server). Both close with enforcement (C3). Crafting is not enforced: a refused craft is
only counted, and the client keeps what it made.

**Block uses (C3b-2, v79).** A joiner's right-click on a
**composter, drying rack, campfire, item frame or bee hive** is a request the
server applies to its REAL block entity — there is no private copy on a
joined client any more. `ItemAction::UseBlock { cell: [i32; 3], hotbar_slot:
u8, held_kind: u8, held_id: u16, held_full: WireItem }` (= 5; the held claim
is `Eat`'s). One rule per block, `block_use` (`use_composter`,
`use_drying_rack`, `use_campfire`, `use_item_frame`, `use_hive`, dispatched by
`use_block`, which runs the rule on the cell's state — a fresh one if the cell
has none — and keeps it only when the rule accepts: since C3b-2-fix (L7) a
refusal creates, marks and streams nothing; C3b-fix-e: a hive gets its empty
state when its block is placed instead, `World::set_block`, so the honey
sweep fills a re-placed one), and every path calls it:
single-player and a host's own seats from their right-click arms (behaviour
unchanged), the server for a joiner. Each rule returns what the hand pays (0 or 1 of the held
item, or shears' wear), what the player gains, and whether a smouldering
campfire relit — or the note that says why nothing happened:

| Block | Held | Effect (server's entity) | Pays | Gains |
|---|---|---|---|---|
| Composter | a compostable it takes | loads one | 1 | — |
| Composter | anything else / empty | collects the aged output | — | the output |
| Drying rack | a green log | hangs it (`RackFull` when full) | 1 | — |
| Drying rack | empty hand | takes down the first seasoned log (`NotReady` when none) | — | a seasoned log |
| Campfire | a fuel | burns it; a smouldering fire relights; leaves and green logs smoke | 1 | — |
| Campfire | raw food | cooks it in the first empty slot (`FireFull` when full) | 1 | — |
| Campfire | empty hand | takes the first cooked item off | — | it |
| Item frame | anything (empty frame) | mounts one | 1 | — |
| Item frame | anything (filled frame) | turns it a step | — | — |
| Hive | a bucket | scoops (needs honey: `HiveEmpty`) | 1 | a Honey Jar |
| Hive | shears | cuts (needs honey) | wear | 3 Honeycomb |

Lighting an unlit campfire (a stick's friction, flint and steel, the
Magnesium Firestarter) is a campfire use too since C3c-2, by its own rule
("Use requests" below). The joined client sends a campfire use
only with a fuel, raw food or an empty hand (a lighter on an unlit fire is a
lighting, sent by its own arms), and a rack use only with a green
log or an empty hand (anything else does nothing, as in single-player); it
sends nothing with a Plan in hand (a Plan never leaves its holder, C3 design
§5: "Put the Plan away first.").

*Server* (`HostedServer::serve_block_use`). Judged as a container open is
(`judge_block_use`): a body in the world and alive (`NotNow`), the cell holds
one of the five blocks (`NotThatBlock`), within reach of the server body by
the block-edit envelope with C3a-fix-2's server slack
(`container_window::container_in_server_reach`; `OutOfReach`), and the play
mode and plot rules let it touch the cell (`remote_may_touch`; `NotHere`).
Then the rule runs on the real entity. **Accepted:** the hand's cost is the
`ItemActionOutcome`'s window event (§4.2g) — the owed take of one
(`shadow_take_owed`, `WindowEvent::Take`, `consume_held` = 1; the one owed
search both sides share, an exact match first since C3b-fix-c), or shears' wear
(`WindowEvent::WearWeapon`, as an accepted swing's; `wear_held` = true) — and
the gain rides `InventoryGrant`s queued after it, so both copies of the window
apply them in the client's order. A relit campfire's block goes
`CAMPFIRE_UNLIT → CAMPFIRE` the way a joiner's own lighting edit lands
(broadcast, remeshed by a lending host, the smoke pillar raised from the
server's campfire, `relight_campfire` → `derive_campfire_edit`). On a lent
world an accepted use's cell is remeshed by the host's client
(`lent_edit_cells`, C3b-2-fix M3: the host draws a frame a joiner filled).
**The take is bounded (C3b-2-fix, M2):** before the rule's change is kept
(`block_use::use_block_admitted`), the pay is judged against the server's copy
of the joiner's window as it will be once its waiting events land
(`window_events::effective_window`, so an earlier request's pending take is
already off it; exact identity, as believed container deposits count). What
that copy can't cover is BELIEVED, charged to the same per-joiner bound as a
believed container deposit (`window_ops::believe_pay` → `BelievedBucket`: 64
units deep, refilled at 4 a second). A creative joiner's admission is
unbounded: its shortfall is not judged or charged at all, though the accepted
use still settles as everyone's does (the owed take of one, `consume_held` = 1,
from what its copy holds). **The one exception is a never-believed item**
(Tier 3 S8g-2, B3: a Grappling Hook, `window_ops::never_believed`): in Survival
and Creative alike it is never believed, so the copy must hold it
(`window_ops::pay_short`) or the use is refused with `NothingToTake` and
nothing changes: no claimed hook goes into a frame, and out again as a real
pickup, without one in hand. Otherwise a believed unit is tallied
`use_believed`, logged rate-limited, and not owed (no `Take` for that unit:
the copy never held it). Past the bound the use is refused with
`NothingToTake` (the existing code: the server takes nothing it can't
believe; silent, no wire change), tallied `use_refused`, and nothing changes.
So a modified client that claims an item it doesn't hold can make at most
64 + 4 a second of it by framing, composting or cooking and then breaking
the block, as through a shared container (BRIDGE until C3d, gate list).
**A use that only wears its tool is bounded too (C3c-1-fix, L-3):** a use
with nothing to pay that wears the claimed tool (shears on a hive) whose
copy holds no tool of that type and material anywhere an owed take looks
(`window_ops::believe_wear`, on the effective window; by type and material,
not exact identity, since durability drifts honestly) charges the same bound
1, tallied `use_believed`, and is refused past it (`NothingToTake`,
`use_refused`): a modified client claiming shears it doesn't hold harvests
until the bound refuses.
**Refused:** nothing changes (no entity is created, L7), the outcome carries
the note and no window event. **The joiner's room is not checked** (BRIDGE until C3d, as every
grant's): single-player leaves a seasoned log on the rack and cooked food on
the fire when they don't fit (`ItemNote::InventoryFull`, single-player only);
a joiner is given the whole gain, and what its client can't hold comes back
to the world as a ground item at its feet (`ItemAction::GrantUnfit`; only
what never landed or what the server's copy gives up, taken exact-first and
spawned as the instance taken, `window_events::return_unfit`, §4.2g).

*Client* (`GameState::send_block_use`). Claimed like an eat:
`Asked::UseBlock { cell, kind, claim }` with `claim = block_use::claim(kind,
held)` (1 for anything the rule could take — a compostable, a green log, a
fuel or raw food, anything for a frame, a bucket for a hive — or wear: shears
on a hive since C3b-2-fix L5, so two shears uses in flight on worn-out shears
can't both cut; 0 for an empty hand), so a use isn't sent while every one in
hand is claimed (one bucket can't scoop two hives on a slow link). **The
claim also holds the hand's other spends (C3b-2-fix, M1; C3c-1-fix, M-1):**
every arm of a joined client that spends a claimable item from the hand asks
`GameState::hand_may_spend` (`JoinerActions::can_spend`, as the Q-drop asks)
before taking it and does nothing while every one held is claimed: the place
arm, the seed and papyrus-reed arms, the crop-accelerator arm, the bucket fill
(`fill_bucket_at`: the click is claimed and does nothing), the bucket empty,
bone meal on grass and salt (a source lint,
`block_use::a_joined_hand_spends_nothing_a_block_use_in_flight_claims`, holds
every one of them to it). So a diamond block on its way into a frame can't
also be placed inside the round trip, and one bucket can't both scoop a hive
and fill from water (the server side of that race is C3d gate 1). The rubber
tap keeps its bucket and needs no gate. Nothing changes locally until
the outcome (`joiner_actions::apply_item_outcome` takes `consume_held` owed;
`apply_use_wear` wears the tool where it now is) and the grants arrive;
single-player's sound, toast and `CookAtCampfire` challenge then play
(`block_use_feedback`). A refusal toasts its note; a rack's "not ready yet"
adds its progress from the joiner's view of the rack. New notes (append-only
`ItemNote` codes): `OutOfReach` 9, `NotHere` 10, `NotThatBlock` 11,
`NothingToTake` 12 (silent, as single-player's click), `RackFull` 13,
`NotReady` 14, `HiveEmpty` 15, `HiveNeedsTool` 16, `FireFull` 17,
`InventoryFull` 18 (single-player only).

*Everyone sees the change* — **block views.** None of these changes is a
block edit, so before v79 no joiner saw one. Now every StateUpdate may carry
`block_views: Vec<BlockEntityView { cell, kind: BlockViewKind, view:
BlockView }>` (appended after `own_hunger`). A view carries only what the
block id and meta don't: an item frame's item (the held-item pair plus
`WireItem`; a framed Plan shows as empty) and rotation; a campfire's fuel,
smoke and smoulder left, its raid-warning tint and its four cooking slots
(lit is the block, `CAMPFIRE` / `CAMPFIRE_UNLIT`); a drying rack's eight
slots; a composter's input and output stacks; a hive's honey level.
Countdowns are carried to the second (fuel, smoke and smoulder rounded up, so
any fuel reads lit; cooking rounded down, so "cooked" is exact; seasoning to
1 %), so a burning fire changes its view about once a second, not every tick.
Once a tick, after the world's machines ran, the server takes every such view
(`block_views::views_in`) and each remote joiner's `ViewsSent` picks the ones
it hasn't been shown as they stand in chunks of its sent-set (pushed, or
noted local) — whoever changed them: a joiner's use, a host's click on its
lent world, another joiner, the server's own ticks — and once more after each
new push of the chunk (the push's render stubs carry only a frame's item and a
fire's burn state, and its install replaces the client's side data). They go
into that joiner's outbox **in line** after the tick's chunk pushes
(`ClientOutbox::push_views`, never coalesced, kept on overflow): a view sent
outside the FIFO could overtake a queued snapshot whose install would wipe
it. The client puts a packet's views in its world stream after the packet's
block changes (`chunk_intake::StreamItem::View`, not numbered, never
acknowledged) and applies each where it lands (`block_views::apply_view`; a
local column not generated yet is generated first, a column it doesn't hold
is skipped), remeshing a frame and a campfire whose raid tint changed. A
host's own seat shares the world and is sent none. Composter, rack and hive
views have no renderer yet (no mesh or HUD reads them); they are carried so a
joiner's world holds the server's state (and its rack toast its progress).

*Stale views are corrected (C3b-2-fix, M4).* A view describes state the
block's change can clear, so each side ties views to the block:
- **Client.** A received block change that takes a cell out of one of these
  five kinds drops the state that kind left there (the entity, or the
  drying-rack side-table entry; no spill — the server spilled its real one;
  `block_use::drop_left_state`, run by `World::apply_remote_block_change`; a
  lit/unlit campfire flip keeps the fire). `apply_view` skips a view whose
  kind isn't the block the client holds at the cell, so a view from tick T
  that lands after its block's break at T+k (a backlog packs several ticks
  into one `StateUpdate`, and a packet's views go after all its changes)
  puts nothing back on air. A push also clears the chunk's drying racks
  (`chunk_intake::clear_side_data`).
- **Server.** `views_in` takes a view only where the block stands as the
  view's kind (state an old save or a pre-fix host break left behind is
  never shown), and in `broadcast_state` each joiner's `ViewsSent` forgets
  every cell whose block change goes out to it that tick
  (`ViewsSent::forget`) — a refused edit's send-back included — so the view,
  as it stands, follows the change at once. A joiner's refused break of a
  filled frame gives it back the frame AND its item; a frame another player
  broke and re-placed is drawn empty.

*Cost (C3b-2 verify L3, no change).* `views_in` walks every block entity and
rack once a tick with any joiner attached, and `ViewsSent::take_changed` runs
per joiner (two map lookups, a compare and a `retain`, about 100 ns a view).
Campfires and hives are only ever player-placed: a kids' survival world holds
tens to a few hundred, so about 300 views and 4 joiners cost roughly 0.15 ms a
tick (0.3 % of 50 ms); 1,000 views and 8 joiners roughly 1 ms (2 %); a
10,000-frame wall roughly 10 ms (20 %), unrealistic. The fix when it matters:
a dirty-cell set written by the mutating accessors (`campfire_at_mut` already
notes edits; `drying_racks`, a raw `pub` map, must be wrapped first), with
`ahash` for `ViewsSent`; cheaper still, the full scan every 4th tick (views
are already rounded to 1 s) plus a scan on any tick that served a `UseBlock`
or queued a push.

*Breaking one.* A joiner's accepted break of a composter, drying rack, item
frame or hive spills what the SERVER's held (`spill_used_block` →
`block_use::take_on_break`: the framed item — the frame's "take" — the rack's
logs, the composter's input and output) as ground items everyone sees; a
campfire's cooking spills from `derive_campfire_edit` as before. The joined
client's break arms spill nothing of their own view of those blocks.
**One break rule for every seat (C3b-2-fix, L6):** single-player and a host's
own seats call the same `take_on_break` from their break arms (the frame's
item and a composter's contents drop at the block — new in single-player for
the composter — and a rack's logs go into the breaker's inventory), and a
joined client calls it on its own copy and drops what it returns. It always
removes the state (no stale entity for the next block placed there), and in
a creative world it discards a rack's logs, single-player's rule — a creative
joiner's server too.

*Joined-client sims off.* A joined client runs no composter sweep, honey
accumulation or drying-rack seasoning (`remote_client.is_none()` gates;
pinned by `test_integration::block_use::a_joined_client_runs_no_composter_hive_or_rack_sim`);
the campfire sweep was gated by FU3.

*Machine ownership (D4 slice5).* Dedicated campfires now cook/burn down and
place/clear smoke; drying racks season. Lending authorities run the same
`sim_machines` rules at the established early host boundary, once, and joined
clients run none. The four-tick machine cadence and server block views are
retained. Early machine results use `queue_host_broadcast` once, not client
edits or the power-transition challenge channel. The legacy `--no-lend`
separate-world/mirror limitations remain. No joined furnace policy/sats
consumer, dedicated village population or NPC commission lifecycle is enabled.
See Spec01 §4.1.1 for bounded delivery and remaining machine limits.

**Use requests (C3c-2, protocol v81; log-only for costs, like all
of C3a–C3c).** The non-edit local uses that still ran only in a joiner's own
world — the bow, the slingshot, placing a cart, fishing, and lighting an
unlit campfire — are requests on the "Block uses" template: each holds a
claim (`JoinerActions`), goes out through `send_request` (ordered behind
unsent edits, settled by `JoinerActions::settle`), and is answered by an
`ItemActionOutcome`; what the hand pays is a numbered window event (§4.2g)
and what it gains an `InventoryGrant`. Each use's decision is ONE pure rule
that single-player and a host's own seats call too: the shot (`shot`: the
ammo search `find_ammo` — the first Arrow / Rubber Ball stack in any of the
36 slots — and `launch`), the cart guard and hull (`cart::cart_here`,
`cart::cart_hull_for_item`), the cast's water ray and the catch
(`fishing::finds_water`, `wait_ticks`, `roll_catch`), the friction roll
(`campfire::friction_strikes`, 70 %) and the lighting conditions
(`block_use::light_campfire`: every gesture needs fuel, `campfire::can_ignite`).
**The joined client changes nothing locally for these**: no projectile or
cart in its own ECS, no ammo, cart, stick or wear spent, no catch rolled, no
fire lit, until the outcome. The server's random rolls use its own seed
(`GameServer::use_seed`: keyed by the world's Proof-of-Play secret, over the
server tick, the slot and a salt per roll), which no client can foresee.
C3c-2-fix (L1) — the seed is `HMAC-SHA256(k, salt ‖ tick ‖ slot)` (each a
little-endian u64; its first 8 bytes, little-endian) under a sub-key
`k = HMAC-SHA256(pop_secret, "axenstax/use-seed/v1")` (`server::use_seed_key`,
`use_seed_from`, pinned by a test vector), so the secret only ever keys an
HMAC; it used to go through splitmix64, which is no PRF, whose outputs a
client partly sees (a bite's wait, a catch).

| Use | Request | Server | Pays (window event) | Gains | Refusals |
|---|---|---|---|---|---|
| Bow / slingshot | `Shoot { weapon, held claim, yaw, pitch, charge }` (= 6) | spawns the projectile in ITS world from ITS position for that player at eye height (never a client origin), along the request's yaw/pitch, `charge` clamped to the weapon's maximum (`shot::launch`), owned by the joiner | one ammo (owed take; none for a believed unit), then the weapon's wear: TWO events in a row, the outcome carries the second's number (the client applies both with it; the server applies both when the client reports it) | — | `TooSoon` inside `shot::SHOT_COOLDOWN_TICKS` (8 game ticks, 0.4 s) less `SHOT_JITTER_TICKS` (3) — C3c-2-fix (M1): the one tick cadence every seat's arm and a joined client's sends keep (`PlayerSlot::shot_ready`), so an honest held button is never refused (tallied `shot_too_soon`); `NoAmmo` (silent) when the server's copy holds none and the believed-AMMO bound (C3c-2-fix M2: 16, then one every 4 s) can't pay; `NothingToTake` when the claim isn't the weapon, or (M2) the copy holds no weapon of its kind and the believed bound can't pay |
| Cart | `PlaceCart { cell, held claim }` (= 7) | the cell must be a `TRACK` in reach and allowed (`remote_may_touch`); the server's OWN entities are checked (`cart::cart_here`; a joined client's ECS holds no carts); spawns the cart of the item's hull | the cart (owed take) | — | `CartHere`, `NotThatBlock`, `OutOfReach`, `NotHere`, `NothingToTake` |
| Cast | `Cast { held claim }` (= 8) | water along the 24-step ray from ITS eye along ITS look for that player; records the cast (`ServerPlayer::fishing`, the bite tick) and draws the wait on its seed | — | `bite_after` | `NoWater`; `NothingToTake` when the claim isn't a rod, or (C3c-2-fix M2) the copy holds no rod of its kind and the believed bound can't pay |
| Reel | `Reel { held claim }` (= 9) | hooked when the server's bite tick has passed, less `fishing::REEL_SLACK_TICKS` (20, clock skew only — the client shows the bite `bite_after` after the outcome ARRIVES); a hooked line has no closing window (single-player's never had one); rolls the catch on its seed | the rod's wear | the catch (`grant_to_joiner`; an unfit part comes back as `GrantUnfit` and is spilled, never lost) | `NothingBit` before the bite (nothing caught or spent; the line comes in); `NoLine` (silent) with no cast; `NothingToTake` as a cast's (the line stays out) |
| Light (a campfire `UseBlock` on `CAMPFIRE_UNLIT` with a lighter) | `UseBlock` (= 5) | stick: friction after the client's 5 s hold, rolled 70 % on the server's seed; flint and steel; Magnesium Firestarter. The rule runs before the campfire's (a stick on an unlit fire is friction, never fuel); a lit fire's block goes `CAMPFIRE_UNLIT → CAMPFIRE` by `relight_campfire` → `derive_campfire_edit` (the one smoke-pillar source) | stick: one, hit or miss (`NotDryEnough` rides an ACCEPTED miss); flint: wear, also with no fuel (`NeedsFuel` rides that accepted outcome); Firestarter: nothing | — | `FrictionNeedsFuel` (stick kept), `NeedsFuel` (Firestarter); `NothingToTake` past the believed bound (a stick, flint, or — C3c-2-fix M2 — a Firestarter the copy doesn't hold) |

Pays are judged as a block use's are (C3b-2-fix M2): what the server's copy
of the window can't cover is believed within the joiner's bound
(`window_ops::believe_pay`) and past it refused. **C3c-2-fix (M2) — believed
shots and tools are bounded.** A shot's believed ammo is charged to its own,
smaller per-joiner bucket (`window_ops::BelievedAmmo`:
`BELIEVED_AMMO_UNITS` = 16 deep, a unit back every
`BELIEVED_AMMO_REFILL_TICKS` = 80 ticks), drained by shots alone, so the
2.5-a-second cadence can't outpace it (on the main bound, refilled at 4 a
second, a shooter never ran dry: unlimited real projectiles from no arrows);
past it `NoAmmo`, tallied `ammo_believed`. A tool a request wears or needs
that the copy holds no unit of — the `Shoot` weapon, the `Cast` / `Reel`
rod, the Firestarter of a `Light` — is charged 1 to the main bound
(`believe_wear` by type and material, `believe_pay` for the Firestarter;
tallied `tool_believed`), refused past it with the request's own note
(`NothingToTake`): the shears pattern of C3c-1-fix L-3. A shot looks at both
buckets before it charges either. The 4-units/s refill bounds spam, not ordinary shooting or fishing cadence.
BRIDGE until C3d takes the tool from the
server's held slot (C3 design doc, gate list). The requests count against
the existing per-tick item-action limit (`MAX_ITEM_ACTIONS_PER_TICK`); a
shot also against its weapon's cooldown on the server's schedule
(`ServerPlayer::next_shot_tick`, the swing's shape). Notes (append-only
`ItemNote` codes): `NoAmmo` 19 (silent, as single-player's bow with no arrow),
`CartHere` 20, `NoWater` 21, `NothingBit` 22, `NoLine` 23 (silent),
`NeedsFuel` 24, `FrictionNeedsFuel` 25, `NotDryEnough` 26; `TooSoon` 3 also
refuses a shot.

*Client.* `GameState::send_shot` (claims one AMMO: `Asked::Shoot { weapon,
material }` with `Pending.held` the ammo, the request's slot the weapon's;
C3c-2-fix (L3) and one unit of the weapon's WEAR — a shot goes only while the
bows or slingshots of that kind in the 36 slots have more uses left than the
shots in flight will wear, so a bow on its last use fires once and can't be
dropped while that shot is in flight; asked only when the shot is due on the
tick cadence, `PlayerSlot::shot_ready`, M1),
`send_place_cart` (`Asked::PlaceCart`, claims the cart), `send_fishing`
(`Asked::Cast` puts a line out waiting for the server's bite — `catch_at_tick`
unknown until the outcome, then now + `bite_after`; `Asked::Reel` takes the
line in at once; neither claims), and `send_light` (a campfire `UseBlock`
remembered as `Asked::Light { lighter }`, client-only, for the feedback;
claims the stick or flint and steel's wear, the Firestarter nothing). The
held-shot cooldown swallows right-click for 0.4 seconds rather than passing
through to another block use. The outcome's take and wear are applied by `joiner_actions::apply_item_outcome`
/ `apply_use_wear`; the catch arrives as a grant.

*A joiner's shot is a host's shot.* The server's projectile carries its
shooter (`entity::ProjectileEntity.owner: Option<Shooter { who: Attacker,
owner_key }>`): the same `tick_projectiles` flies it — on a dedicated or an
owning (`--no-lend`) server in `GameServer::tick` (wherever the server owns
its entities' physics), on a lending host in the host client's tick on the
lent world — with the same damage (no knockback), slingshot stun, kill credit
to the shooter (`LastAttacker(Remote)` → `KillEvent`), 1C no-friendly-fire
shield (the joiner's own pet key, its sneak read by slot: a lending host adds
its joiners' `ServerPlayer::last_sneak`, a server its players'), Bear/Hyena
provocation, and the same targets: blocks stop it and mobs take it; no
projectile ever hits a player (a body is no `MobKind` entity on any seat), so
neither a host's arrow nor a joiner's hurts another player, and none is
picked up. A departed joiner's shot in flight credits nobody
(`forget_released_joiners` rewrites its shooter to `Departed`). Joiners see
it through `remote_entities::RemoteProjectiles`. Pinned by
`test_integration::use_requests` and
`test_game_harness::game_harness_a_joiners_bow_cart_rod_and_flint_ask_the_server`.

*Known limits (C3c-2; C3c-2-fix).*
- *A re-cast picks a short wait (L2).* A cast is free and its outcome
  reveals `bite_after`, so a modified client can cast, read the wait, and
  cast again until it is near the minimum (`fishing::MIN_WAIT_TICKS`): about
  twice the catch rate (fish, bone or leather). A hooked line never closes
  (single-player's never did), but a catch still needs a `Reel`: no AFK
  auto-catch. For C3d's gate list.
- *The friction hold isn't enforced on the server (L7).* The five-second
  stick rub is the client's; a modified client can strike back to back, one
  stick each at 70 %. No item gain, only time. For C3d's gate list.
- *A cast is judged on the look of the input before it (L7).* `serve_cast`
  aims from the server body along `ServerPlayer::yaw` / `pitch` from the last
  input read, and requests are read ahead of the input sent with them (and
  the server body lags the client's), so an honest cast at the water's edge
  can be refused `NoWater` where the client saw water. `Shoot` carries its own
  yaw and pitch; `Cast` doesn't (a wire change to fix).

**Plans (C3c-3a, protocol v83; log-only, like all of
C3a–C3c).** A Plan's body can reach about 160 KB (the packet cap is 64 KiB),
so it never crosses the wire: a joiner's Plans are tracked BY MARKER
(C3 design §5).

- *The marker.* `plan::marker` = SHA-256 of the bincode of the WHOLE
  `PlanData`, every field included (develop state, kind, derivation chain,
  authored-in), so two Plans that behave or read differently never share
  one. (`plan::content_hash`, which leaves those four out, stays the
  Save-As / provenance hash.) On the wire a Plan is `WireItem::Plan {
  marker, developed }` (v83): a `WireStack` of `item_kind::PLAN` (id 0)
  carries it as `full_item`, as does a use tag's `used`. A request's
  held claim (`held_full`) is never read as one (C3c-3-fix, M2): see below.
- *The server's copy holds a marker placeholder*
  (`plan::PlanData::marker_placeholder`: a body-less "Plan" with the
  marker in a `#[serde(skip)]` field and the develop state), which moves
  under window clicks exactly as the client's Plan does (a Plan never
  stacks; it sorts in one bucket, stably) and digests like it. The server
  decodes a `WireItem::Plan` to it only where a joiner's OWN window names
  the Plan (`inventory::PlanDecode::Marker`: a use tag's `used`, a
  `PlanMinted`, `inventory::plan_from_wire`; NOT a request's held claim);
  shared-container views keep the body-less `PlanData::placeholder`
  (`PlanDecode::Placeholder`) and `PlanStays`; a correction's item delta, a
  block view and a grant refuse a Plan (`PlanDecode::Refuse`), and
  `item_from_wire_full` decodes it to nothing, so a client never holds a
  marker placeholder in its own window, and a ground or framed Plan shows
  as before. (C3c-3-fix, L2: a Plan in a SHARED view, a frame's item in a
  block view or a chunk push, a ground item in an entity spawn, rides
  `WireItem::None` through `inventory::item_to_wire_shared`, so no marker is
  hashed or sent for one: no joiner can use a Plan it sees in the world, and
  `views_in` runs every tick.) An owed take matches a Plan by marker
  (`joiner_actions::same_item`, both passes of `take_owed_search`). A
  placeholder is never spilled into the world, and never enters a shared
  container either: a request's held claim (`held_item_from_wire`) decodes a
  `WireItem::Plan` to an EMPTY hand, and `UseBlock` with a Plan claimed is
  refused whole (`NothingToTake`, nothing judged or taken), so a modified
  client cannot frame a marker placeholder (C3c-3-fix, M2; pinned by
  `test_integration::block_use::a_plan_claimed_on_an_item_frame_frames_nothing`).
- *Mints are reported* (`ItemAction::PlanMinted { source, x, y, z, face,
  hotbar_slot, spent, plan }` = 10, never answered): the joined client mints
  in its own window as single-player does, then sends it, routed exactly as
  a Q-drop's `Drop` (its own unanswered seq, `GameState::send_request`), so
  it reaches the server in the order it was made among the client's edits,
  window ops and requests. `source` (`plan_mint::MintSource`, append-only):
  `CaptureCommit` (0: the Drafting Stamp's capture confirmed,
  `GameState::confirm_capture`; `spent` `None` — its paper was spent when
  laid; `x, y, z` the stamped tile, `face` Top) and `CaptureArt` (1:
  Blueprint Paper on a wall, `plan::capture_art`; `spent` the one paper, read
  before the take; `x, y, z` the wall block, `face` the clicked face). The
  art capture asks `hand_may_spend` before it takes the paper: a paper a
  request in flight claims (an item frame's) pays nothing twice — nothing
  happens (pinned by the hand-spend lint, needle
  `.take_one_from_hotbar(hot_art)`). A mint that wouldn't fit the joined
  client's bag is refused BEFORE anything happens, with the toast "Make room
  for the Plan first" (`plan_mint::plan_fits`: a Plan never stacks, so any
  empty slot of the 36; a refused commit closes the dialog and leaves the
  tiles). Local seats now use the same full-bag refusal for both captures.
  No marker is sent on refusal. This changes no packet or authority rule.
- *The server mirrors the mint by the client's steps in the client's order*
  (`plan_mint::mirror_mint`, `HostedServer::mirror_joiner_mint`): the
  placeholder lands by `Inventory::add_item` (the first empty slot, where the
  client's Plan landed), THEN `spent` is taken by the owed search from the
  report's hotbar slot first — the order matters: an art capture that spends
  the last paper of a slot frees it only after the Plan has landed elsewhere,
  on both sides. Log-only: every report counts
  `PossessionTally::plan_minted`; a shortfall (the paper the copy doesn't
  hold, a placeholder with no room — dropped, never spilled — a report naming
  no Plan or an unknown source, and, since C3c-3-fix, a `spent` that is not
  its source's: an art capture naming no Blueprint Paper or another item, or
  a commit naming any spend, `plan_mint::spent_is_expected`) counts
  `plan_mismatch`, the first logged;
  the leave summary carries both. A reported mint is believed until C3d.
  Since C3c-3b a commit also spends its capture's paper in the server's
  world (§4.2f "Face attachments").
- *The hang* is a use edit (`UseKind::HangPrint`, §4.2e "Block-edit uses").
- *Not here.* Face attachments, wallpaper and blank paper, the server owning
  attachment removal and the capture commit's tiles (C3c-3b, "Face
  attachments" below); the joined refusals of a Plan's Q-drop, lay-flat, Blueprint peel and recovery, Plan
  Build (Auto) and the economy blocks (C3c-3r); Plan transfer between players (later). The local body store and join/death marker syncs are built (§4.2i).
- *Marker-safe persistence (v87).* The sidecar stores explicit markers/developed flags, independent of `SavedSlot::Plan` bodies. Dedicated saves exclude joiner rows so the placeholder's skipped marker is never lost through that legacy path (§4.2i).
- Pinned by `test_integration::use_edits` (the C3c-3a section),
  `plan_mint::tests`, `plan::tests` (the marker) and the GPU harness
  (`game_harness_a_joiners_art_capture_mints_a_plan_the_server_tracks_by_marker`,
  `…_capture_commit_mints_a_marker_and_a_full_bag_refuses_it`,
  `…_hung_print_takes_its_plan_by_marker`,
  `…_art_capture_waits_for_the_claim_on_its_paper`).

**Face attachments (C3c-3b, protocol v84).** Wallpaper, blank
Blueprint Paper and laid Blueprints (`World.face_attachments`) are owned by the
SERVER's world: a joiner changes them only by request, every change reaches
every joiner incrementally, and a break recovers an attachment exactly once.
With this, no joiner inventory change is unmirrored (C3 design §3 rule 7).

- *One change log* (`World::track_attachment_changes` /
  `take_attachment_changes`, runtime-only, `None` = not tracking, so
  single-player and a joined client keep nothing). Every attachment setter
  logs the face it changed — `set_face_attachment`, `remove_face_attachment`,
  `remove_face_attachments_at` — whoever calls it: a host's own click on a
  lent world, a joiner's request, the server's break spill, a keg blast,
  falling blocks, leaf decay, `tick_build` stamping, the plaque, the Eraser, a
  block placed over a cell. A laid Blueprint developing changes in place
  (`face_attachment_at_mut`), so `latent_print::tick_develop_attachments`
  logs only its Latent → Developed flip (the exposure count between draws
  nothing). Bounded like the table log: at most
  `MAX_ATTACHMENT_CHANGES_LOGGED = 4096` between takes, the oldest dropped.
- *One stream.* `HostedServer::drain_attachment_changes` takes the log in each
  tick in `broadcast_state` (the first take turns it on and drops what it
  held: a lending host's world keeps its log on after a server stops, and its
  solo-play changes are already in every push), dedupes it per face and reads
  what each face holds NOW (`chunk_push::pushed_attachment`: the render stub,
  a Blueprint as its develop state only) into `StateUpdatePacket.
  attachment_changes`. Gated per joiner by the same sent-set as block changes
  (`ClientChunkPush::has_sent`, queued counts; a chunk pushed later carries
  its attachments in the push); a host's own seat shares the world and is
  sent none. Reliable, in line, after the tick's block changes
  (`state_outbox::Delta::Attachment`; never coalesced, kept on overflow — an
  overflow's chunk resync lands after it and carries the face as it stands).
  On a lent world every drained cell is also handed to the host's client to
  remesh (`lent_edit_cells` via `take_lent_changes`: a joiner's attach or
  peel, a develop flip, a break's spill are not its own). The joined client
  queues each change in its world stream after the packet's block changes
  (`chunk_intake::StreamItem::Attachment`) and applies it like a block view —
  in a column it holds, after the snapshot it updates — as a render stub
  (`chunk_intake::apply_attachment_change`), then remeshes.
- *Attach* (`ItemAction::Attach { x, y, z, face, hotbar_slot, held_kind,
  held_id, held_full }` = 11). The joined client's wallpaper and blank-paper
  arms check the shared rule on their copy (`blueprint_attach::attach_rule`:
  a wallpaper or Blueprint Paper block in hand, a solid target, a bare face,
  blank paper on a Top face only) — where single-player would paint or lay
  — and send the request instead (`GameState::send_attach`), claiming the one
  block (`Asked::Attach`, as a cart); a second click on the same face while
  one is in flight sends nothing. Nothing changes on the client. The server
  (`HostedServer::serve_attach`) judges it as a block use (in the world and
  alive, `container_in_server_reach`, the play mode and plots:
  `remote_may_touch`, plus the existing economy-owner predicate) and by the SAME rule on its world, sets the attachment
  there (logged, so the painter sees it through the stream like everyone
  else) and takes the block as a cart is taken: an owed take (a window event
  the outcome carries), or believed within the joiner's bound
  (`window_ops::believe_pay`), refused past it (`NothingToTake`). A creative
  joiner pays nothing (`consume_held` 0, no event), as single-player's
  creative paint takes nothing. Refusals: `NotNow`, `NothingToTake` (not a
  wallpaper or paper; silent), `OutOfReach`, `NotHere`, `NotThatBlock` (not
  solid), `FaceCovered` (27, "That face is already covered."), `NotAFloor`
  (28, "Blank paper only lies flat on a floor."). An accepted one plays the
  place sound.
- *Detach* (`ItemAction::Detach { x, y, z, face }` = 12). The joined client's
  first-strike peel of a wallpaper or blank paper sends it
  (`GameState::send_detach`, once per press and per face in flight; claims
  nothing) and spends the strike (no break behind it); a laid Blueprint stays
  refused with C3c-3r's toast. The server (`serve_detach`) judges reach, play
  mode, plots and the existing economy-owner predicate, requires a solid
  underlying cell (AIR/water orphans refuse without gain), and wants wallpaper
  or blank paper on that face of ITS world
  (bare — someone peeled it first — or a Blueprint: `NothingToTake`, silent),
  removes it (logged) and grants what it recovers to
  (`blueprint_attach::recovered_item_for`, `grant_to_joiner`: an
  `InventoryGrant`, its unfit part spilled through `GrantUnfit`). An accepted
  one plays the break sound.
- *Breaks recover once* (`blueprint_attach::take_recoverable_attachments`,
  the one rule: every face's attachment removed — logged — and what each
  recovers to, in face order). Single-player's and a host's break arms put
  them in the breaker's inventory, overflow at the block, as before. The
  joined client's break arms recover nothing (its copy loses them through
  the stream). The server, for a server-simulated player's applied edit
  (`HostedServer::settle_edit_attachments`, beside `spill_used_block`): a
  break (`new` is AIR, not a use) spills each as a real ground item at the
  cell — a laid Blueprint as a ground Plan with the server's real body, which
  a joiner can't pick up and a host can; a use that clears the cell (the
  Eraser on a paper tile) and a block put where none stood (AIR, water) only
  remove them, as the client's own arms do; any other change leaves them.
- *The capture commit's paper.* A joined shared `plan::commit_capture_with_paper`
  builds the same Plan body/marker and inserts it without consuming local
  attachment copies; solo/host commits still consume paper immediately.
  Eraser and place-over clears likewise wait for authority when joined.
  On `PlanMinted { source: CaptureCommit }`, the server requires a live body
  and reachable stamped start, then discovers the complete same-Y connected
  blank-paper component with bounded bookkeeping (`checked_capture_tiles`).
  Its bounding box may span at most 32 cells per axis (up to 1,024 tiles).
  Every tile passes play-mode, plot and economy-owner permission before any
  removal: a wider or forbidden component spends nothing, never a clipped
  prefix. Accepted removals stream to every copy. The reported mint remains
  log-only: an empty/repeated or refused removal can still mirror a Plan until
  C3d gate 7 refuses it. Without a client footprint/version, adjacent changes
  between dialog and commit may alter the server's consumed component.
- *Develop on the server.* `GameServer::tick` runs `tick_develop` and
  `tick_develop_attachments` on its world (`SimSystem::Develop`, lent owner
  the server: on a lent world the host client skips it, one owner), on the
  world's effective time; each flip streams. A joined client runs none
  (C3c-3r).
- *Known limits.* A `--no-lend` host (BRIDGE) keeps its client's attachments
  in the client's own world: the server's copy and the joiners never see the
  host's own paint, and a joiner's request lands only in the server's copy.
  This can leave attachment divergence/orphans; the new solid peel guard
  refuses gains from non-solid orphans, but does not unify these two worlds.
  A Plan laid flat, a laid Blueprint lifted and Plan bodies on the server stay
  out (C3c-3r refusals; Plan transfer later).
- Pinned by `test_integration::attachments` (paint, lay, peel, a break's
  spill, a host's own changes, the sent-set gate, the commit's paper, the
  develop flip, single-player), `blueprint_attach::tests`, `world::tests`
  (the log), `latent_print::tests`, `chunk_intake::tests`,
  `state_outbox::tests`, `plan::tests`, `test_integration::joiner_refusals`
  (the break and develop gates) and the GPU harness
  (`game_harness_a_joiner_paints_lays_and_peels_by_request`,
  `…_break_grants_nothing_and_the_server_spills_its_attachments`,
  `…_capture_commit_mints_a_marker_and_a_full_bag_refuses_it`).

### 4.2g Window ops (as built, protocol v75, C3a-2a; v76, C3a-fix-1; v77, C3b-1)

The server holds each joiner's inventory window slot for slot and the client
predicts it with the same rules, the way Minecraft's window clicks work
(`docs/foundations/2026-10-07-c3-server-owned-inventory.md` §2). This phase
**mirrors** only: nothing is refused, no sync is sent, mismatches are tallied.

**The window.** On the client: the 36 slots (`PlayerSlot.inventory`, with its
locks and `auto_refill`), the four armour slots (`armour_slots`), and the
crafting screen's cursor, grid and station (`CraftingUi`). On the server, per
joiner (`ServerPlayer`): the shadow `inventory` is the 36 slots, plus `armour:
[Option<ArmourItem>; 4]`, `cursor`, `craft_grid` and `station:
window::Station` (`Player`, or `Table { cell }`). Both sides build a
`window::WindowMut` over them and call `window::apply` — one function — with a
`ClickCtx` built from their own body's eye and their own world's block at the
station's table cell (Spec 05 §3.6).

**Wire.** `PacketType::WindowOp = 64` (C→S): `WindowOpPacket { op_seq: u32,
op: WireWindowOp, digest: u32, events_applied: u32 }` (`events_applied` v76,
"Ordered window events" below). `WireWindowOp` (append only): `Click
(window::WindowClick)` = 0, `OpenPlayer` = 1, `OpenTable { cell: [i32; 3] }` =
2, `SetAutoRefill { on: bool }` = 3. `WindowClick` (append only, pinned by
`protocol::tests::window_op_packets_round_trip`): `Slot { slot, right }` = 0,
`Grid { row, col, right }` = 1, `Armour { slot }` = 2, `Result` = 3, `Trash` =
4, `DragDistribute { slots }` = 5, `DragGather { slots }` = 6, `Sort` = 7,
`ToggleLock { slot }` = 8, `Autofill { example: [[CraftSlot; 3]; 3] }` = 9,
`Close` = 10; indices are `usize` (bincode `u64`); `WindowSlot` = `Inv(usize)`
| `Grid(usize, usize)`; `CraftSlot` = `Empty` | `Block(u16)` |
`Material(MaterialId)` (serde index, append-only for saves already). A drag's
slot list over `window::MAX_DRAG_SLOTS` = 45 doesn't decode (and the rule
refuses one). `op_seq` counts 1, 2, 3… per connection
(`RemoteClient::send_window_op`). `digest` is the client's
`window::digest` AFTER applying the op: FNV-1a 32 over explicit
little-endian bytes — per slot a presence byte, then kind (Block 1, Tool 2,
Material 3, Armour 4, Plan 5), id (`u16`: block id; tool type << 8 | tier;
material id; armour slot << 8 | tier; 0 for a Plan), count and durability
(`u16`) — over the 36 slots, the four armour slots, the cursor and the nine
grid cells, then `auto_refill`; since C3a-fix-1 (B-L6) then the session locks
(a `u64` mask, bit `i` = slot `i`, little-endian) and the station (`Player`
= 0; `Table` = 1, then the cell's x, y, z as `i32`), digested at the station
AFTER the op on both sides (`window::station_after`: a close that returned
everything is back at `Player`), so a lock or a station that differs shows at
the op that made it differ. The hotbar selection is not in it.

**Client.** Every window transition `CraftingUi` applies is logged
(`window_ops::OpLog`) with the digest after it: each `apply_click` (slot,
grid, armour, result, trash, drag, sort, lock, autofill), each `close` (a
refused one too — the rule ran), `open_player_crafting` (`OpenPlayer`, E) and
`open_table_crafting` (`OpenTable`; a table opens only while
`window::table_in_reach` holds, the rule its screen closes by). The
auto-refill setting is logged as `SetAutoRefill` the first time an op is
logged in a session and whenever it differs from the last one logged —
ahead of the op it first applies to, with the digest before that op; a
change with no op after it goes at the end of the log. **One ordered send path
(C3a-fix-1, B-L1).** Each logged op and the first unsent edit of each input
are stamped from one client order clock (`window_ops::order_stamp`, a
per-thread counter; the unsent edits wait in `window_ops::PendingEdits`, which
`GameState::pending_block_changes` is). At the tick's `network_send_input`
the ops logged before the input's first edit go before the input
(`GameState::flush_ops_before_edits`, `OpLog::take_before`), and the rest
after it (`GameState::flush_window_ops`), so a placement then E reaches the
server as the edit, then `OpenPlayer`. A request sent mid-frame
(`EntityAttack`, `EntityInteract`, `ItemAction`, `DeviceInteract`) first sends
the ops logged before any unsent edit, so a Close then a Q-drop in one tick
reach the server as Close, Drop (the drop finds the stack the close put
back). Pinned on the real client by the GPU harness
(`game_harness_a_close_then_a_drop_in_one_tick_reach_the_server_in_order`,
`game_harness_a_placement_then_e_in_one_tick_reach_the_server_in_order`) and
the split by `window_ops::tests`. **Requests wait behind unsent edits (C3b-fix-b, B-M1, B-L2).** A request made
mid-frame while edits are unsent (this tick's, or a packet's overflow waiting
in `RemoteClient`'s carry-over) is not sent: it is queued with an order stamp
(`GameState::send_request`, `RemoteClient::queue_request`) and goes right
after the input that carries those edits, each after the ops logged before it
and before the ops logged after it (`flush_window_ops`). A request made with
no edit unsent goes at once, after the ops logged before it. The client's own
local effect (the Q-drop's take from the hotbar) stays where it is; only the
send moves. So a placement that emptied the slot and auto-refilled it, then
Q, reaches the server as the placement, then the drop: its 36 slots are the
client's (before, the drop overtook the edit, took the slot's last item with
no refill, and the placement then found nothing: the layouts split and stayed
split). A queued request's item claim lives until it is sent (C3b-fix-d,
A-L1; §4.2d). While edits still wait in the carry-over, the requests and ops
made after the first of them wait too. **Each edit keeps its own stamp
(C3b-fix-d, A-L3):** `PendingEdits` stamps every edit as it is made, the game
loop hands the stamps to `RemoteClient::note_edit_stamps` with the input (they
never go on the wire), and each stamp travels with its edit through trimming
and the tag hold-back, so the cut is the first WAITING edit's own stamp
(`first_carried_stamp`): a request or op made before it goes now
(`take_queued_requests` releases the queued requests stamped before the cut,
all of them when nothing is carried). So in one tick a placement at X (e1), a
Q-drop, then a tagged break of X (e2, held back behind the untagged placement
of its cell, §4.2e) reach the server as e1, the drop, e2: the client's order.
(The cut used to be the run's original first edit, e1's, so the drop waited
for e2.) **Known limit (A-L2), closed by C3c-1 (v80):** an edit made after a
queued request (or a window op still waiting) in the same input window used to
ride that input, ahead of the request (the input is one packet; the request
follows it); since C3c-1 the send cuts its edits at the first op or queued
request still waiting (`RemoteClient::note_order_cut`, §4.2e "Block-edit
uses"), so such an edit waits for the next input and the request goes between.
Before C3c-1, with auto-refill on, this changed only the
hotbar layout, never the counts: two dirt in hotbar slot 0 and 64 in the bag,
an earlier edit unsent, then Q on slot 0 (queued), then a placement from it.
The client's Q leaves one and its placement takes that one and refills the
slot from the bag (slot 64, bag empty); the server places first (two to one)
and the drop then empties the slot, with no refill (slot empty, bag 64). The
layouts agree again at C3d's sync. Pinned by
`test_integration::window_ops::a_q_drop_after_a_placement_leaves_the_servers_layout_the_clients`,
`remote_client::tests::a_request_behind_unsent_edits_goes_out_after_the_input_carrying_them`,
`remote_client::tests::a_request_made_between_a_sent_edit_and_a_held_one_goes_between_them`
and, on the real client, the GPU harness
(`game_harness_a_placement_then_q_in_one_tick_reach_the_server_in_order`).
A `GrantUnfit` is sent only when no edit waits. When not joined `flush_window_ops` drops every log
and forgets the setting (so a join always starts by sending it). Single-player, a host's own slots and a
split-screen seat send nothing. A rule refusal is still sent: the server runs
the same rule to the same refusal. The craft result click is gated by the
claims (`may_craft`, §4.2d) before it is applied; a gated click applies
nothing and sends nothing.

**Server.** `HostedServer::handle_window_op` → `window_ops::serve_op`: for a
joiner's body in the world, dead or alive (`item_actions::can_mirror` — the
client acted before it heard of its death; a local slot, a seat still joining
or one that left gets nothing applied), a `Click` is `window::apply` at the
server's station, from the server body's eye, reading the server's world (on
a lending host the lent, host's world); a `Close` that returned everything
resets the station to the player's grid (the client clears its screen's
table on the same close); `OpenPlayer` / `OpenTable` set the station;
`SetAutoRefill` sets the shadow's `auto_refill`. Then
`window_ops::note_served` compares digests: `PossessionTally.window_ops`
counts every op; unless the world is creative, a rule refusal (`Refused`,
`NeedsTable` — the window stays as the rule leaves it, as on the client) is
counted as `window_noop` when the client's own rule refused too (a Trash with
an empty cursor, a paint over a slot that won't take it, a Result with no
recipe — benign) and as `window_refused` when it didn't (the server refused
and the client did not: a table the client still sees, or a click a modified
client invented; C3a-fix-2, B-L4). C3b-fix-a (A-L3): the split reads the
client's own verdict, `WindowOpPacket.client_ok` (its `ClickResult::ok()`),
not the digests, which drift elsewhere in the window would split wrongly. `window_mismatch` counts digest mismatches, keeping the
first one's kind (`first_window_mismatch`, `window_ops::OpKind`; the first is
logged at info, the rest at debug; the leave summary prints them).
C3a-fix-1: before the op the server applies the window events the client had
applied ("Ordered window events" below); `op_seq` must be one past the last
(`WindowEvents::note_op_seq`: a gap — an op that never arrived or didn't
decode — is tallied `EventTally::ops_lost`; an old number moves nothing); and
the FIRST digest comparison after join is not tallied but recorded as the
baseline (`WindowEvents::baseline`, logged at info if it differs): it
compares the server-synced join window (§4.2i). Later comparisons tally as above. A creative joiner is mirrored but not tallied; its Explorer gives are server grants since v87. Nothing is refused, corrected or answered.

**The table verdict and drags (C3a-fix-2).** The server's table check is
kinder than the client's, so its verdict is a superset of an honest client's
(B-L2): the client keeps the exact rule (`window::table_in_reach`), but the
server's `ClickCtx` (`with_server_slack`) allows `SERVER_TABLE_REACH_SLACK` =
0.5 block more reach and, for `SERVER_TABLE_GRACE_TICKS` = 10 ticks after the
table's cell stops being a crafting table, a table that is gone. The server
counts that grace once a tick (`window_ops::watch_table`,
`ServerPlayer::table_gone_ticks`): the client acts on a world a few ticks
behind the server's, and a body is a little further from the table than the
client's eye after knockback. The grace never extends reach, and is for a table that was there
(C3b-fix-b, A-L1): an `OpenTable` at a cell that isn't a crafting table sets
`table_gone_ticks` past the grace from the start — **unless the table broke
just before the open reached the server (C3b-fix-d, A-L5).** The server
remembers every cell that stopped being a crafting table within the last
`SERVER_TABLE_GRACE_TICKS`, whoever broke it: `World::set_block` logs each
table removal on a world a server runs on (`World::take_tables_gone`,
`MAX_TABLES_GONE_LOGGED`; untracked, so empty, in single-player and on a
joiner), which the server takes into `GameServer::tables_gone`
(`window_ops::TablesGone`, at most `MAX_TABLES_GONE` cells, pruned as they
age) once a tick and at each `OpenTable`; its first take only drops what the
log already held (a lending host's world keeps logging after a server stops,
so it can hold tables broken in solo play). An `OpenTable` at a remembered cell
gets the grace that is left (`table_gone_ticks` = the ticks since it went), so
another player breaks a table, the joiner (whose world still shows it) opens
it inside the grace and crafts 3×3: accepted, no `window_refused` (before,
the server said `NeedsTable` and the craft diverged). A lending host's own
break goes straight into the lent world, and is logged the same way. Any
other cell that isn't a table still gets none. Pinned by
`window_ops::tests::a_table_that_goes_is_remembered_for_the_grace_then_forgotten`
and `test_integration::window_ops::an_open_at_a_table_that_just_broke_gets_the_grace_that_is_left`
(dedicated and lent), `…broke_longer_ago_than_the_grace_gets_none` and
`…an_open_at_a_cell_that_is_not_a_table_earns_no_grace`. C3b-fix-a (A-L2): the
slack makes the server kinder, never the decider of a craft the client
refused: a `Result` or `Autofill` click is applied only when the client's own
rule accepted it (`client_ok`), so a client whose forced close is stuck (a
full bag) and clicks Result just out of its reach crafts on neither side. A
drag is bounded
by the station's grid exactly as a click is (B-L3): at the player's 2×2 the
hidden row and column take nothing and give nothing
(`window::distribute_one`, `gather`).

**A forced close is paced (C3a-fix-2, B-M1).** The client closes a table's
screen when the table is gone or out of reach (`CraftingUi::force_close`).
The first attempt always goes, logged and sent as a `Close` op (a refused
close still moves what fits). A close that can't return everything is retried
at most once per tick, and only when the window's digest has changed since the
refusal; otherwise it would log a `Close` per frame (about 12 a tick at 240
fps, against the server's budget of 8) and hold the joiner's own inputs
behind them.

**Ordering and budget.** A `WindowOp` is a request (`is_request`): it waits
behind the same client's edits still waiting past the edit budget (FU4a,
`waits_for_kind_budget`), in arrival order, so a placement (and its
auto-refill) the client made before the op is applied first. At most
`MAX_WINDOW_OPS_PER_TICK` = 8 are read per client per tick; one past it waits
in the inbound queue with everything behind it (never dropped). A burst of 20
applies over three ticks (`test_integration::window_ops`). A closed
connection gets none of its queued requests answered (C3a-fix-2, B-L5): every
request kind — window ops, item actions, entity requests, device interactions
— is discarded at no read budget, so a leaver's backlog (a thousand window
ops is 125 ticks at 8 a tick) can't hold its slot; `reap_slots` frees it
within a few ticks.

**Shared rules beside the click.** The owed payment of an accepted
interaction or eat is `joiner_actions::take_owed_window` on both sides (36
slots — the request's slot first —, then the grid row-major, then the
cursor; since C3b-fix-c an exact match, durability included, wins over one
of its kind in each place, `joiner_actions::take_owed_search`, the one search
every owed take shares). A server-landed hit wears the server's copy of the armour by
`window::wear_armour` for the hits it drains from `armour_wear_hits` into one
`ArmourWorn`; the client wears its own with the same function on receipt; a
piece that breaks unequips on both. `InputPacket.armour_points` still sets
the damage (C3d flips it). An accepted swing wears the weapon where it now is
on both sides: the slot it was swung from (`EntityAttackPacket.hotbar_slot`
since v76, C-L2 — the server used the latest input's slot, and a select and a
swing in one tick wore different pieces of two alike) if it still holds it,
else the first of the 36 that does (`joiner_actions::where_now`), so a weapon
moved by a window op while the swing flew wears the same piece. Each of these
is a window event (below).

**Ordered window events (C3a-fix-1, v76; C3a verify B-H1).** The server
changes a joiner's window by itself four ways: a grant (a break's yield, an
interaction's product, a server pickup), an accepted request's owed take (an
`Eat`, a D2b interaction), an armour-wear hit (one `ArmourWorn`, any number of
hits) and an accepted swing's weapon wear. Before v76 it changed its copy at
once and the client changed its own when the packet arrived, so a window op
the client applied in between ran "op, then change" on the client and "change,
then op" on the server: a grant crossing a click landed in different slots, an
owed take crossing a split took from different stacks, an `ArmourWorn`
crossing an unequip wore different durabilities, and an honest joiner
mismatched steadily. Now:
- **The server numbers each** (`window_events::queue`: 1, 2, 3… per
  connection, `ServerPlayer::window_events`, fresh per attach) and sends the
  number on its carrier as `window_event`: `InventoryGrant` (one per stack),
  `InteractOutcome` (an accepted interaction's take, or an accepted swing's
  wear when a tool was in hand), `ItemActionOutcome` (an accepted eat's take;
  C3b-2, v79: an accepted block use's take, or shears' wear with
  `wear_held` set, §4.2f "Block uses") and the `ArmourWorn` `PlayerEvent`; 0
  when the packet changes nothing. A block use's take or wear is numbered
  before its gains, as an interaction's is. An
  interaction's take is numbered before its products, so the outcome precedes
  their grants on the wire, as the client applies them. A Q-drop is not an
  event: the client takes its item when it sends the drop and the server when
  it reads it — the same point in the client's order.
- **The client applies the carriers in arrival order** (`window_events::
  WindowInbox`, drained by `GameState::apply_window_inbox`: `RemoteClient`
  decodes them into one queue per kind, and the inbox merges them back by
  event number) and counts the highest it applied
  (`RemoteClient::note_window_event`). It applies none while it holds edits
  not yet sent (this tick's, or a packet's overflow waiting in `RemoteClient`):
  they wait in the inbox, with the `StateUpdate` acknowledgement that ends
  their requests' claims (joiner_actions N4), until just after the input
  carrying the edits goes out — so every edit of an input is made at the one
  count the input reports. Before applying them it sends the ops logged
  before them. (A request queued behind those edits, C3b-fix-b, counts as
  unsent too.) **A numbered carrier is never dropped** (C3b-fix-b, B-L1):
  the per-poll caps (16 own-life events, 256 outcomes, 256 grants) no longer
  apply to a carrier with `window_event != 0` — a skipped number would leave
  the server applying an event the client never did; only the transport's
  byte bound limits them. Unnumbered carriers keep the caps.
- **Every C→S packet the server judges against the window reports the
  count** (`events_applied`, stamped by `RemoteClient` as it sends):
  `InputPacket`, `WindowOpPacket`, `ItemActionPacket`, `EntityInteractPacket`
  and `EntityAttackPacket`. Before processing one, the server applies its
  queued events up to that count (`window_events::apply_through`); an input's
  count is applied when its edits are processed (`EditGroup::events_applied`:
  they may wait behind earlier edits), an input with no edits applies it only
  when no edits wait. The content is the server's; only the ORDER follows the
  client; there is no replay.
- **Effective window.** A decision the server makes at the time of an event
  reads the window with its waiting events applied
  (`window_events::effective_inventory`): today the pickup fit while a
  `GrantUnfit` hold lasts (the pass decides on a scratch copy and changes no
  window); C3d's refusals will read it too. Processing a client packet reads
  the plain window (the events past its count happened after it, for that
  client).
- **Safety valve and bound.** An event still waiting
  `window_events::EVENT_ACK_TIMEOUT_TICKS` = 200 ticks after it was sent is
  applied anyway (`apply_overdue`, every tick), and at most
  `MAX_PENDING_EVENTS` = 1,024 wait per joiner (past it the oldest is applied
  first); both are tallied `EventTally::forced`. A shortfall in a take is
  logged when the take is applied (`possession.mismatched`, as before); a
  grant's shadow overflow is tallied then too.
- **Tallies** (`window_events::EventTally`, in the leave summary beside the
  possession line): events sent, forced, ops lost, unfit units returned,
  unfit units clamped, and a baseline that differed.

Pinned at zero digest mismatches for an honest joiner with each crossing
staged under a 3-tick latency (`test_integration::window_ops`:
`a_grant_crossing_a_click_lands_in_the_same_slot_on_both_sides`,
`an_owed_take_crossing_a_split_takes_from_the_same_place_on_both_sides`,
`armour_wear_crossing_an_unequip_wears_the_same_on_both_sides`). This keeps a
joiner's own window in lockstep. Shared containers (C3b) converge differently:
several players' moves meet in one chest, so a mismatched op there is
corrected per slot (§4 of the C3 design).

**Known divergences (all tallied, none refused).** The client's local uses
(the block-edit uses are mirrored since C3c-1 and the bow, slingshot, carts,
fishing and campfire lighting are server requests since C3c-2; a Plan minted
by a capture or hung as a print is mirrored by marker since C3c-3a; face
attachments are the server's since C3c-3b), chests and other containers (C3b), its
death and fresh kit (server-owned since v86), saved join windows and creative Explorer gives (server-owned since v87). Remaining unexplained divergence is tallied for C3d. A
Plan the server's copy holds (minted or spent through C3c-3a's paths) is its
marker placeholder, which moves under the ops exactly as the client's Plan
does and digests like it (a Plan digests content-free); a client-held Plan
the copy never saw (one it arrived with, a `/give`, a peeled blueprint) is
still a slot the server sees as empty, so ops that move it are layout no-ops
there, and the digest counts that. The server's own changes (grants, owed takes, wear) no longer
race the ops: they apply in the client's order (above). A carrier the client
drops (its bounded queues: 256 grants or outcomes, 16 life events a poll) is
applied on the server when a later count passes it: a divergence, never
expected of an honest server. `InventorySync` is delivered at join and death (v86); mismatch-driven resync with replay remains C3d. (C3b-1's per-slot `WindowSlotSet`, below, is a
narrower carrier.)

#### Shared containers (as built, protocol v77, C3b-1; v78, C3b-fix-a)

A joiner opens the server's REAL chest (any tier), dispenser, dropper or
furnace, never a private copy. Every container click is mirrored with the
shared rules; when the real container changes the outcome (someone else got
there first, or the server refused), the server corrects the client by item
and sets just the container slots involved; others' changes to an open
container reach the joiner live. **Invariant (C3b-fix-a; scope corrected by
C3b-fix-c):** container ops never duplicate or lose a real item — two players
racing for one chest end with exactly the items it held, whatever container
ops either makes inside a correction's round trip — and (C3b-fix-e, C-M1)
whatever durability a joiner's tools and armour have drifted to: a piece
deposited at a durability the server's copy doesn't hold, while the copy's
own run deposits its own piece of that kind, is a swap (the container keeps
the deposited piece, the copy gives up its own). It does NOT cover a
phantom spent another way before its correction lands (placed, Q-dropped,
eaten, crafted, used, trashed): the server's copy holds the phantom until the
client applies the correction, and those spends are judged against that copy,
so they make a real item from it. The correction's take then falls short; the
shortfall is owed and tallied `correction_short` (C3b-fix-c, B-M1), and it
closes at C3d, which judges every spend against the effective window (see
Known limits below).

**One rule.** `container_window::apply_container(view, click, ctx)` is one
transition over a `window::WindowMut` whose `container` hook holds the open
container (`ContainerMut::Chest(&mut ChestData)` — a chest, or a dispenser's
or dropper's 9 slots — or `ContainerMut::Furnace(&mut FurnaceData)`, slots
input 0, fuel 1, output 2). It calls the existing pure rules
(`chest_ui::withdraw_chest_slot`, `deposit_to_chest`, `sort_chest`,
`dump_matching`, `restock_from_chest`, `take_all_where`;
`furnace::apply_slot_click`) and returns `ContainerApplied { result:
ClickResult, touched: Vec<WireWindowSlot> }` — the slots whose contents it
changed, found by fingerprint (`window::slot_print`, the digest's hash of one
slot). A click for the other kind, or with nothing open, is `Refused`. A
furnace click carries its own source slot, `from` (the server's latest input may
name an older one): any inventory slot 0..36, bag included (pt1124, 2026-11-25;
it was a hotbar slot 0..9 before, and an older server refuses a slot past 8), or
`furnace::TAKE_BACK` (255) to take an Input or Fuel slot's contents back; same
wire shape. Single-player and a host apply it to the real block entity
(the chest and furnace dialogs only draw and report clicks now); behaviour is
unchanged.

**Plans stay with their holder** (C3 design §5). In a shared container
(`ClickCtx::shared`: a joiner's mirror, or the server applying a joiner's op)
a Plan can't go in and can't come out: `ClickResult::PlanStays` on both sides
(the client toasts "Plans can't go in shared containers yet", or "…can't
leave…"), and Take all leaves a Plan where it is (Dump matching and Restock
never move one: a Plan never stacks). A host's Plan in a container reaches a
joiner as `item_kind::PLAN` (id 0), decoded as a body-less
`plan::PlanData::placeholder` (v83: the stack's `full_item` carries the
Plan's marker, which a container view ignores, `inventory::PlanDecode::Placeholder`); a Plan digests content-free, so the mirror and
the real one digest alike. A `WindowSlotSet` never sets a player slot (v78),
and a correction's item delta never carries a Plan, so a Plan its holder has
is never touched.

**Opening.** The joined client's right-click on a chest, dispenser/dropper
or furnace (`game_loop`) creates and opens nothing locally: if the cell is in
reach by the server's rule (`container_window::container_in_reach` =
`item_actions::cell_in_reach`, the block-edit envelope from the body's eye)
it logs `OpenContainer { cell }` as a window op; otherwise it toasts "You
can't open that here." The server (`HostedServer::open_joiner_container`)
opens it when the joiner is in the world and alive, the cell holds a
container (`ContainerKind::of_block`; a furnace lit or not), it is in reach of
the server body — with the server's slack, `container_window::
container_in_server_reach` (+`window::SERVER_TABLE_REACH_SLACK` = 0.5 block,
C3a-fix-2's table verdict), so an honest client's open near the edge isn't
refused — and the play mode and plot rules let the joiner touch it
(`remote_may_touch`); it creates the block entity if missing (a chest sized to
its tier), sets `ServerPlayer.open_container` (and its kind,
`container_sent: window_ops::ContainerViews::open_kind`), and answers
`ContainerOpened` with the slots (full-fidelity `WireStack`s) and the
furnace's progress. In v120 every answer ends with two optional Stop offers (§4.2k). v78: the opened view is a numbered window event
(`window_events::WindowEvent::ContainerView(ViewEvent::Opened)`, the
packet's `window_event`), like every view after it ("Views" below). A refusal carries
`OpenRefusal` and opens nothing (the client toasts). The client opens its
screen on the answer: a mirror (`PlayerSlot.shared_container:
container_window::SharedContainer`) and the matching `open_chest` /
`open_dispenser` / `open_furnace` naming the cell, so every "a screen is
open" check holds; the screen draws from the mirror (`GameState::
draw_shared_container`).

**Ops and claims.** A click predicts on the mirror and the window
(`CraftingUi::apply_container_click`, `shared`) and is logged as
`Container(click)` with the digest after it — `window::digest_with`, which
for a container op covers the container (a presence byte, kind, slot count,
each slot; a furnace's progress is not in it) — the slots it changed
(`WindowOpPacket.touched`) and its **claims** (`WindowOpPacket.claims`): the
client's values BEFORE the op, at full fidelity, of the player slots it acts
on (`container_window::claim_slots`: the ones it changed, the ones the click
names — a deposit's source, a furnace click's source slot — and all 36 for
Restock, whose rule reads every slot).

**Views (C3b-fix-a, C-M1).** Every container view the server sends a joiner
is a numbered window event: the opened container, every push and every
correction's container slots. On the server's own window such an event does
nothing; it only advances the count. The client applies it to its mirror in
order (the window inbox) and reports it in `events_applied` as usual. The
server keeps a model of the client's mirror (`ContainerViews::seen`: the
opened view, every view the client reported applied, and the client's own
predictions) and the views still waiting in the joiner's event queue (bounded
by `MAX_PENDING_EVENTS` and the 200-tick timeout); before a container op it
applies the views the op reports (`apply_through`), so it runs the client's
prediction on EXACTLY the view the client predicted on — no guess, no expiry
(the v77 two-view guess and `IN_FLIGHT_TICKS` are gone: C-M1, C-L2). What the
mirror will show once every view sent lands (`window_ops::latest_view`: the
model, then the waiting views) is what pushes and corrections diff against.
The model is cleared by the client's own close (in its order), never by the
server's: a client's mirror stays until it closes it.

The server (`window_ops::serve_op` → `serve_container`) first refuses an op
before the rule when no container is open, its cell no longer holds it (then
it is closed on the server), it is out of reach of the server body (with the
same slack), the client's mirror shows another container, or a claim counts
above its stack (C-L3: above its item's `max_stack()`, so a tool or armour
piece above one; `container_window::claims_fit_stacks`). Otherwise:
- **P, the client's prediction:** the op over a
  `container_window::ClaimedWindow` — the claimed player slots at their
  claimed values, every other inventory slot a blocker (a one-off tool:
  nothing merges into it, lands in it or is taken from it) — and the model of
  the mirror (above).
- **R, the shared truth:** the op over the claims LESS the phantom ledger
  (below) and the REAL container — first on a copy, so a deposit past the
  believed bound can be refused whole; then the real container takes R's
  result. **Believed deposits:** units R put in beyond what the server's copy
  of the window holds of that item are believed — the container receives them,
  and `PossessionTally::container_believed` counts the units (logged at the
  possession-check rate). BRIDGE until C3d, which refuses and corrects from
  the server's window: the same fabrication class as a claimed Q-drop. The
  honest case was a locally fished or filled item (a filled bucket is
  mirrored since C3c-1; a catch is the server's grant since C3c-2).
  **Bounded (C-L3):** each joiner has a believed-units bucket
  (`window_ops::BelievedBucket`: `BELIEVED_BUCKET_UNITS` = 64, refilled at
  `BELIEVED_REFILL_PER_SECOND` = 4); an op whose believed units it can't pay
  is refused (all or nothing) and corrected. Creative is unbounded (items are
  free there). **What counts as held (C3b-fix-c, B-M3):** only what the own
  take can pay — exactly the correction take's places (the 36 slots, the
  grid, the cursor and the armour slots), in the window as it will be once
  its waiting events land (`window_events::effective_window`: a waiting
  correction's take is already off it, so a phantom never counts as held),
  and by exact identity: a tool or armour piece counts only at its own
  durability. A claimed piece unlike any the copy holds (a fresh pickaxe
  while it holds a worn one, a chestplate of another durability than the one
  it wears) is believed — bounded and tallied — never paid by taking a
  different piece (which repaired a tool) or by a take that can't reach it
  (which minted armour silently). **Durability drift is a swap (C3b-fix-e,
  C-M1).** A joiner's client wore tools in uses the server's copy didn't
  mirror before C3c (the Eraser and hoe tilling until C3c-1; a bow or
  slingshot, flint and steel and a fishing rod until C3c-2), so its hoe can be at 90 on the client and 100 in the copy, in the
  same slot. When an op deposits such a piece believed (by `==`) and the
  copy's own run deposits its own piece of the same kind
  (`joiner_actions::same_item`) in the same op — one its give-back would
  hand back — the two pair one for one (`window_ops::durability_swaps`): the
  give-back drops the copy's unit, so the container keeps the claimed piece
  and the copy gives up its own. One hoe in the world, not two (before, the
  copy kept its fresh hoe while the chest held the client's: a silent extra
  item C3d would have made real). A swap still costs the believed bound (a
  modified client's "repair" stays bounded) and is tallied
  `PossessionTally::durability_swap`, never `container_believed`, so honest
  drift doesn't pollute C3d gate (2)'s counter. A believed piece with no
  such partner is believed exactly as before.
- **The server's own copy of the window (own)** applies the op as usual over
  a copy of the view the client predicted on: in lockstep exactly the
  client's prediction. Its digest — taken with the container as the client's
  mirror shows it after its own prediction — is compared with the client's
  (`note_served`), so `window_mismatch` measures per-joiner lockstep only
  (C-L4): a lost race no longer mismatches.

**The phantom ledger (C-H1).** While a correction is on its way (its event
number above the op's `events_applied`), what it will take back from the
client — its client delta's takes net of its gives, item by item
(`window_events::phantom`) — is debited from the claimed slots
(`ClaimedWindow::debit`: the owed search's order over CLAIMED slots only)
before R runs. An item the server already refused is never believed again:
a loser's phantom stack, deposited back inside the round trip, moves nothing
into the real chest. A correction the safety valve applied without the
client's word (`EVENT_ACK_TIMEOUT_TICKS`, tallied `forced`) stays in the
ledger until the client's `events_applied` passes it
(`WindowEvents::forced_corrections`, C3b-fix-c B-L6): its client still holds
the phantom, so an op made before it applied the correction, read after the
valve, is debited, not believed.

**Corrections, by item (C3b-fix-a, C-H1).** A correction is
`WindowSlotSet { reason: Correction, op_seq_applied: the op's seq }`, a
numbered window event (`window_events::WindowEvent::Correction`), sent at once
during inbound processing (ahead of the tick's grants) and counted as
`container_corrected`:
- **The client's change** is an item delta, never a slot value: R − P, item
  by item, from what the container lost in each run (the rules only move
  items between the container and the player: `container_window::
  player_gain`), split into stacks (`container_window::ItemDelta`): `take`
  ("take N of X", from the slot where its prediction put X first) and `give`
  ("give N of X"). The client resolves it on its window as it is when the
  correction lands (`CorrectionDebt::apply`: takes by
  `joiner_actions::take_correction`, gives by `Inventory::add_item`), so an
  op it made meanwhile keeps its effect. **The take's search (C3b-fix-c, a
  LOCKSTEP rule: both sides call the one `joiner_actions::take_owed_search`):**
  the hint slot (when it holds the item by kind), then the 36 slots, then the
  grid, then the cursor, then the armour slots; in each place an exact match
  (`==`, durability included) wins over one of its kind. So a phantom the
  player equipped inside the round trip is taken off (B-M1 scenario 2), and a
  phantom tool that left its hint slot is taken before the player's own tool
  of its kind (B-L1); the hint the server sends is the claimed slot holding
  the exact item first (`ClaimedWindow::slot_holding`). The other owed takes
  (an eat, a D2b use, a Q-drop, a `GrantUnfit`'s take back) keep their places
  — never armour — with the same exact-first rule. A take that finds nothing (the item
  had left the window: deposited back, say) is **owed**
  (`container_window::CorrectionDebt`, per session: `WindowInbox::debt` on the
  client, `WindowEvents::debt` for the server's copy, the same rule; since v88
  carried across a reconnect by the joiner save and the join's
  `InventorySync`, §4.2i "Obligation carrier") and the
  next correction give of that item pays it first, so the take and that op's
  own correction cancel whichever order they meet the window in. On the
  server's copy a take that falls short is tallied `correction_short` and
  logged like an owed take's shortfall (`window_events::note_correction_short`,
  C3b-fix-c B-M1): the visible sign of a phantom spent another way (Known
  limits). A give that
  doesn't fit is reported back (`ItemAction::GrantUnfit` naming the event, one
  report per give in order — a give that fit before it reported as 0) and the
  server spawns it as a ground item (`return_unfit`, which matches the
  event's gives in order). **What a give "landed" (C3b-fix-c, B-M2)** comes
  from the server's own unfit: per item, `server_unfit` = Σ (own give −
  settled), spent over the client's gives of that item in order, so each
  records `landed = count − min(server_unfit_left, count)` (a revert's,
  `landed = count`). Every other unit of an accepted op's give is one the
  server's copy holds, so a `GrantUnfit` for it is backed only by what
  `return_unfit` takes back from the copy (exact first, and the instance
  taken is what spawns); only the server's true overflow spawns without a
  take, and a claim beyond both is `unfit_unbacked`. A modified client
  claiming a give back from stale room (its view showed room the real chest
  no longer had) didn't fit spawns nothing.
- **The server's copy** applies its own change, R − own, by the same rule
  when the client reports the event — never the client's claimed values
  (C-M2) — less the believed units it never held (tallied, not owed). In
  lockstep that is the client's own delta at the same point among its ops.
  When nothing reaches the client (no delta, no container slot to set), the
  server's copy takes its change at once.
- **Container slots:** each container slot the op involved (the client's
  touched slots, either run's changes, the click's named slots) whose REAL
  value differs from what the client's mirror will show (`latest_view`), and
  a furnace's progress when it differs. Not on a digest mismatch alone.
- **A refused op (C-M2, C-L1)** never moved the server's copy or the real
  container. Its correction is the client's prediction undone, by item (−P),
  with NO server-side effect (`Correction::own` = `None`; an unfit give of it
  is backed only by what the server's copy still holds), plus the container
  slots it touched and named at their real values where the mirror would show
  otherwise, if that container still exists. A client with no view to undo
  (none was ever sent: a modified client) gets nothing; its claims never
  reach the server's copy. An op made before the client applied a revert ran
  on a prediction the server's copy never made: not a lockstep mismatch
  (`ContainerViews::revert_event`).

Creative joiners are corrected too (the container is everyone's). **Tallies
(C-L4):** `container_corrected`, `container_believed` and `container_refused`
are container convergence; `window_mismatch` (the C3d gate) is per-joiner
lockstep only — a container op refused before its rule is never a mismatch.

**Pushes.** Once a tick, after the world's machines ran
(`HostedServer::push_open_containers` → `window_ops::container_push`), each
joiner with a container open is sent `WindowSlotSet { reason: Changed }`,
numbered (v78), with the container slots that differ from what its mirror
will show (`latest_view`) and a furnace's `FurnaceView` when it differs:
another player's clicks, a hopper, the furnace cooking, a host's own clicks
on its lent world. A joiner's own clicks never come back as pushes (its
prediction is in the model). A container whose cell no longer holds it is
closed on the server (`open_container` cleared, no more pushes).

**Applying.** The client queues `ContainerOpened` and `WindowSlotSet` with the
request outcomes (`remote_client::RequestOutcome::ContainerOpened` /
`SlotSet`; numbered carriers are never dropped by the per-poll caps) into the
window inbox (`window_events::WindowInbox`, `GameState::apply_window_inbox`),
so they apply in arrival order with the other window-event carriers, at their
numbers' turns, and not while edits are unsent (the ops logged before go out
first, so each reports the views applied when it was made).
`container_window::apply_slot_set` overwrites exactly the named container
slots of the mirror, shows a furnace's progress, and resolves a correction's
item delta (above); nothing is replayed (a later mismatch is corrected
again). A container slot with no mirror open, a player slot named in a set,
and an undecodable stack are skipped.

**Closing.** `WindowClick::Close`, `OpenPlayer` and `OpenTable` close the
server's container. The client's screen closes when its `open_*` field stops
naming the mirror (Close button, E, Esc, the chest broken), the player dies or
leaves, or the cell leaves reach or changes kind (`SharedContainer::
still_open`, the server's rule; `GameState::tick_shared_container`, every
frame); the close is logged as `WindowClick::Close`
(`CraftingUi::close_container`: the grid and cursor it returns are empty
while a container is open).

**Breaking one.** A joined client that breaks a chest, dispenser, dropper or
furnace clears its own copy of the block entity without spilling it: the
server's spill of the real one (`spill_container_on_change`) is the only one,
so exactly one set of real items lands.

**Joined-client sims off.** A joined client runs no furnace sweep (FU4b kept
it for the private furnace UI, which now draws the server's furnace), no
hopper tick and no chest autocollect: the server, or the lending host, runs
the real ones. A joiner's furnace earns no Proof-of-Play trickle (Spec 06
§2.1).

**Loot chests.** A worldgen loot chest a joiner opens shows the server's
contents (c3-evidence-a G6): its own generated copy is never opened, so it
can't be looted privately. C3b-fix-a (C-L5): nor pulled from — a joined
client's Bulk vendor pulls no stock from an adjacent freight depot chest
(`game_loop`'s vendor open, gated on `!joined()`), since its chests are never
the real ones. Economy blocks are refused for joiners at C3d.

**Known limits.** Composters, drying racks, campfires, item frames and hives
are C3b-2; the steed pack and villager trade D2c; economy blocks are refused
from C3d. **A phantom spent another way inside the round trip (C3b-fix verify
B-M1, a C3d prerequisite).** The server's copy holds the phantom from the op
(its own run predicted the same withdrawal) until the client applies the
correction, and every spend that isn't a container op — a placement, a
Q-drop, an eat, a craft, a D2b use, a trash, an equip — is judged against
that copy, so a phantom spent that way inside the round trip becomes a real
item on both sides (a phantom equipped is the exception since C3b-fix-c: the
correction's take reaches armour). The correction's take then falls short:
the shortfall is owed (`CorrectionDebt`) and tallied `correction_short`. The
world comes out conserved only if a later correction give of that item pays
the debt and the phantom had become a real item; it is a net loss if the
phantom was destroyed (trashed), and a standing dupe if no later give of it
comes, the usual case. Honestly it needs a close-and-spend inside one round
trip (or a slow link); a modified client can stretch the window to the
200-tick valve by withholding acks (after which the forced correction still
counts in the phantom ledger, above). C3b-fix-e (L4): `correction_short` is
the NET shortfall — a later correction give that pays such a debt (a phantom
deposited back inside the round trip) takes what it paid off the tally again
(`window_events::note_correction_paid`, never below 0), so honest fast
looting leaves it at 0 and what stays counted is a shortfall nothing paid.
Closes at C3d, whose gate (1) judges every spend, correction
takes included, against `effective_inventory`. A refused op's revert is a
transient lockstep gap on the server's copy until the client applies it (ops
made in between are not tallied as mismatches). **Smaller known limits
(C3b-fix verify, LOW):**
- **B-L2, two debt ledgers fed by different deltas.** The client's
  `WindowInbox::debt` takes the client delta (R − P), the server's
  `WindowEvents::debt` takes own (R − own) and applies it at once when nothing
  reaches the client. Under drift a short take there leaves a server-only debt
  that later swallows a give only the server's copy sees. Lockstep is
  unaffected; the ledgers converge once C3c and C3d remove the drift.
- **B-L3, the believed bound refuses some honest play.** A `testlab` world's
  client-made kit (640+ units the server's copy never sees) and more than 64
  locally caught items are believed deposits: past 64 units (plus 4 a
  second) the deposit bounces back — reverted, nothing lost. An owner
  playtest in a testlab world shows `container_refused` and reverts that are
  not bugs. Fast shift-clicking a full chest is not affected (withdrawals are
  never believed).
- **B-L4, `client_ok` is self-reported.** A modified client can send `false`
  with every op and file all refusals as `window_noop`, hiding the
  `window_refused` signal. It gains nothing (the server still requires its
  own rule) and the tally is log-only.
- **B-L5, the debit can land on real units.** `ClaimedWindow::debit` takes
  the phantom from CLAIMED slots in claim order: if the phantom sits in an
  unclaimed slot and a claimed slot holds the player's real units of the same
  item, R refuses that real deposit and the correction gives it back. It
  conserves items; the player sees a deposit that looks refused.
- **A refused Autofill's reach residue (C3b-fix-c, B-M4).** A refused Autofill
  is re-run on the server with the table grace off but the half-block reach
  slack on (`ClickCtx::with_server_slack(false)`), so it moves what the
  client's refused one moved (the grid and cursor back to the bag). A client
  that refused for reach just inside that slack while the server's body is in
  reach still diverges (rare); a `Result` the client refused is still never
  crafted.
- **Exact before kind, everywhere (C3b-fix-e, closes C3b-fix-c verify L1).**
  Every owed take (`joiner_actions::take_owed_search`, a correction's take
  included) looks for the exact item (durability included) in the hint slot,
  the 36 slots, the grid, the cursor and the armour slots before it takes one
  of its kind anywhere, in that order both times. It used to match the hint
  slot by kind before any exact match, so a worn tool moved into the hint slot
  inside the round trip (an honest slip, or a modified client stretching the
  window by withholding acks) was taken instead of the fresh phantom: worn
  turned into fresh, the A-L4 repair class. Both sides call the one fn, so
  lockstep holds.
- **L2, honest durability drift can make the two sides take different
  instances.** The exact pass runs on each side's own window: a joiner whose
  own pickaxe is fresh in the server's copy but worn on its client (a use not
  mirrored until C3c) and sits in a lower slot than a fresh phantom of its
  kind sees the server's exact search take its own pickaxe while the
  client's takes the phantom. Counts hold on both sides; `window_mismatch`
  grows until C3c mirrors the wearing uses (the old by-kind search took the
  same slot on both sides, and repaired).
- **L3, an honest drifted give-back that doesn't fit is lost, not spawned
  (C3b-fix-c decision 4).** A `GrantUnfit` for a correction's give is backed
  only by what the server's copy can give up (`return_unfit`). A locally
  caught fish deposited into a chest the client's stale view showed room in
  comes back by the correction's give; if the client filled the vacated slot
  inside the round trip it reports the give unfit, and the server's copy,
  which never held the fish, backs none of it (`unfit_unbacked`): the fish are
  gone. Rare (the give usually lands where the deposit left room); for fish
  it ended with C3c-2: a catch is the server's grant, so the copy holds it. **`--no-lend`:** a `--no-lend` host
mirrors its own block entities over the server's each tick
(`HostedServer::mirror_host_world_state`, BRIDGE, deleted with the flag), so a
joiner's change to a container there is overwritten.

### 4.2h Server riding (D2c-1, protocol v85)

A joiner right-clicks a mirrored horse, donkey, mule, Nostrich or parked cart to request `EntityInteract(Mount)`. The server validates reach, rideability and availability; an occupied mount refuses with `MountTaken` (18). Riding needs no owner. D2c-2 keeping (2026-10-13): an accepted signed first mount keeps a wild steed by the verified npub and removes `Scattered`; a guest may ride without creating a persistent keeper. Later mounts preserve the keeper. Legacy local ownership never belongs to a joiner occupying that numerical connection slot. All own-pet protection, rescue and command helpers resolve the same Npub/LegacyLocal identity. The following private pack draft adds joined transport; villager quests remain deferred.

Every seat shares `riding.rs`: steering runs once per tick immediately before entity physics, after species AI and tethers. On a lent world the host applies joiner steering before its physics, using the input accepted in the previous server tick. Horses move along camera yaw axes at 0.3 blocks per tick and jump only on ground. Nostriches use `nostrich_ride::step` with dt 1/20; sneak dismounts below `DISMOUNT_SPEED`, otherwise drifts, and insufficient speed over water forces dismount. Cart jump hops off, and arrival at a parked stop ends a ride. Empty-hand dispatch seats the rider; freight dispatch with a non-empty hand does not seat or consume that hand.

After mount physics the server pins the rider's body to the shared seat. Seated players skip walking physics, speed caps, entity pushes and fall accumulation; melee and hazards still hurt them. Mount disappearance or death, rider death, respawn and disconnect release the seat and `Ridden`. Dismount settles the body on nearby ground. Only one rider may occupy a mount or cart. Other players receive the pinned body with `SEATED` and the occupied mount with `RIDDEN`; seated animation is zero (no separate sit pose yet). Each connection receives its own appended `own_riding: Option<u32>`; accepted mounts fire the client's `RideEntity` Trial action.

**The blimp seat (Tier 3 S8b, v115).** A blimp is `EntityKind::Blimp` (40) in the entity diff. It has no AI, so
`entity_broadcast` sends it from its own loop (before P2 a blimp was not broadcast at all). Its `EntityUpdate.state` is the
gas band, 0 to 4 (0 = low, then quarters), the `RIDDEN` flag marks an occupied seat, and its yaw follows its heading (0
when still). The joiner's mirror keeps the state (`remote_mobs::blimp_gas_band`) for the HUD gas bar; no shape change.
A joiner mounts by the same `EntityInteract(Mount)` and steers by the same seated input as any steed (`blimp::steer` on
the server). A joiner places a blimp by `ItemAction::PlaceBlimp { cell, hotbar_slot, held_kind, held_id, held_full }`
(20), served like `PlaceCart` (`hosted_server/blimp.rs`: present and alive, may edit, reach, may touch, the Envelope
claimed and never believed, `blimp::can_place`, the owed take). A punch on a grounded, unridden, unhooked blimp gives the
Envelope back. **Rope-down from the seat changes no wire:** a seated joiner's existing `InputPacket.grapple_fire` bit is
kept as `ServerPlayer.seat_rope_down` (not in the authority checkpoint); `steer_seats` takes it first, and on a blimp with
a hook in the effective off-hand the server unseats the joiner, fences the body and hangs it on a rope from the keel
(`blimp::rope_down`), sent down in `own_body` as any rope. On anything else the edge is dropped. The client does not
predict the climb-out. A blimp rope is the keel cell with the down face, so the rope's wire form is unchanged. Spec 05 §1.11.

#### 4.2h.1 Shared entity packs — wire91, automated gates passed

`ActionIntent::Pack` is appended at 12; `PackResult` and `PackView` use packet
tags 74 and 75 after handover 72/PersonalSync 73. `PACK` is entity flag 128, meaning
actual cargo presence independently of `TAMED`. An eligible kept, unpacked
Donkey/Mule receives an Equip request when the player holds a Chest; sneak
with an empty hand opens its existing pack. Otherwise the normal mount
precedence remains. The new requests are unpredicted in BOTH advertised
inventory modes; Mirror remains the default and global Strict recovery is
partial/parked.

A target is explicitly `Block(cell)` or `Entity(protocol_id)`. Runtime sessions
hold the resolved hecs generation, a monotonic open incarnation, current cargo
revision and the actual actor respawn generation. Entity position supplies
live reach and applicable plot/use policy, never a fabricated block-container
address. Any keeper permits access; keeping is persistence/own-pet identity,
not a new cargo ACL. Initial Open/Equip checks the current living target,
reach and facing; subsequent clicks use its current position/reach, live
validity, keeper, policy and revision. A lost generation, removal, death or
out-of-reach target closes its views. Adventure pack use remains available;
Spectator pack use refuses.

Equip consumes exactly one actual Chest from the named personal place. Clicks
run the existing shared wooden 27-slot container rule on the current authoritative
cargo and a marker projection of the raw personal window. Every earlier
numbered prefix is folded over both the original and staged window, including
actual grant fit, takes, wear, correction debt and per-place effects. Initial
source eligibility only decreases; later grants cannot fabricate an earlier
deposit source. A lifecycle Replace cannot prove source lineage for an old
attempt. Stale stock/body/boundary requests are exact zero-effect terminals
with a canonical result, rather than invoking unsupported global recovery or
tearing down an ordinary stock race. Empty removal rechecks actual emptiness
and returns one Chest or spills only its genuine unfit unit. Private Plan
bodies never travel in pack requests/results/views and cannot enter or leave
a shared pack; internal legacy cargo movement retains owned bodies.

The server reserves the complete canonical event and immutable response/receipt
before any external cargo effect, then rechecks actual generation, actor,
revision, before-image, live reach/policy and removal emptiness. The result
carries all 50 personal places, exact whole correction debt and optional 27
marker-only cargo places. Its `PackCanonical` event preserves unrelated
history, forced correction obligations and Mirror preferences; it does not
reuse lifecycle Replace cleanup. The existing retained action row re-sends
exact original bytes on a duplicate, never a fresh stock read or another
consumption/refund. Result intake sits in the actual world FIFO before its
receipt. The client holds window application until that intake, then applies
older prefix, canonical fence and later grants/wear in numbered order; physical
prediction/spending remains held until matching actual fence plus receipt
retirement. Close may hide the screen immediately while its operation waits.
A separate committed-flight guard lets movement and AppliedActionAck/control
remain readable. Ack validity is checked against retained rows before removal;
old/future/foreign tuples cannot free a current flight. Validated GrantUnfit
feedback from an earlier applied grant remains readable in both modes. During
a committed flight, only its original event/count metadata is retained,
bounded to 1024 entries and actual allocated bytes below 2 MiB. The exact ACK
applies the canonical window before that feedback returns the grant through
the existing once-only ledger; a pending snapshot cannot reinstall a returned
item. Other legacy inventory authorisations remain refused while held.

Pack requests/results/views carry the actual authoritative respawn count,
separately from the existing ActionHeader namespace. Only actual application
of authoritative `Respawned.respawns` advances the client count; duplicates and
old deliveries are inert. An old result decoded before death and taken in
after respawn may retire its terminal metadata but cannot reinstall its old
window or view. Counter exhaustion refuses a new lifecycle before mutation.

Decoded pack reservations survive transport/world FIFO/inbox ownership changes
until actual window application. Bounds are 1024 carried entries and 2 MiB;
accounting includes actual outer Vec/VecDeque capacities, boxed results,
complete nested WireStack storage and whole debt/correction/sync allocations.
PersonalSync body allocations count too while the window is held. Count/byte
exhaustion uses reasoned refusal/backpressure or the existing failed-data
session path, never silently drops a numbered state. Individual result/view
payloads are bounded to 32 KiB. Changed-only numbered cargo views contain no
per-joiner stock ledger. Local/host clicks mutate the same live ECS pack,
advance its revision and publish current views; rendering snapshots never
write back whole cargo.

**Carrier narrow fix (Tier 3, 2026-12, OWNER NOTES 19-22; no wire change,
protocol unchanged).** It fixes four reported symptoms and claims no provable
custody (see the CLAUDE.md known-debt entry for what stays open).
- **Install rule** (`pack_client::installs_canonical(mode, fate)`, the one
  decision both sides use; the client applies it in one step,
  `pack_client::install_result_window`, which both result paths and the
  two-sided test rigs call). Strict installs every current-life pack or quest
  result. Mirror installs only an `Accepted` one: a Mirror refusal
  (`Refused`, `Superseded`, a drifted Close) changes nothing in the client's
  bag, so client-only items stay and host-only items never appear (note 20a).
  A non-installing result still advances its numbered boundary, refreshes or
  clears its view, retires its exact receipt, and a refused quest still
  delivers its final Personal. The server records the decision on the queued
  `WindowEvent::PackCanonical { installs }` (in memory only, never encoded); a
  non-installing one changes no holding on the server's copy either. Mirror's
  toast for a refused `Updated` says the bags don't match and to rejoin if it
  keeps happening, since a drifted Mirror bag now stays drifted until rejoin or
  death.
- **The fence** (note 19). `WindowEvents::last_canonical` is the number of the
  last installed current-life `PackCanonical` the server's copy applied. A
  `GrantUnfit` for a grant numbered before it returns only overflow that never
  landed on the server's copy, never a landed unit: the install already gave
  that unit to the client. Without it, an unfit grant reported during a flight
  came back as bag 1 + floor 1.
- **Close skips the digest.** A Close moves no holding, so `prepare_pack_attempt`
  checks only its target and incarnation; a Close whose digest differs is
  answered `NormalisedAcceptedNoop` (`Done`): the server's session closes and a
  Mirror client installs nothing. A drifted player can always close a pack.
- **Configuration during the death sync** (note 20b). While `death_replace`
  waits, the server still discards every holding window op, but serves a lock
  toggle (`ToggleLock`) and `SetAutoRefill`: a Mirror copy keeps its own locks
  and refill across the `Replace` on both sides, so a dropped one left the
  digests apart and every later pack or quest press answered `Updated`. The
  station and the join-time default preferences are not covered (debt).
- **Refill held in flight** (note 22). The action in flight is judged with the
  preferences it was pressed with. A Settings change made while a pack or quest
  action flies is held locally and on the wire (`window_ops::refill_now`,
  `GameState::settle_held_auto_refill`). The settle runs right after each
  boundary a flight can retire at (world-delta intake, the window inbox, the
  personal inbox), so the value is in effect before the next simulation tick
  spends from the window, and a joined Mirror client logs and sends its
  `SetAutoRefill` there, before any later carrier request (each press settles
  again before reading its digest). Before, the flush sent `SetAutoRefill`
  mid-flight and the server released the seat; the first fix settled at the
  outgoing flush, which runs after the tick, so a placement in the retirement
  tick still used the old value (independent diff review, 2026-12-03). Strict's own press-before-config race stays
  with C3d.
- **Known gap (owner call O1, accepted):** the reverse overflow. If the client
  fits a grant that the server's copy overflows, the client keeps it and the
  overflow is still floored at ledger eviction or terminal settlement: two
  units, exactly as with no carrier at all (`remember_grant`). Only a per-unit
  custody ledger conserves it (shelved draft 2). Tests:
  `pack_tests::carrier::mirror_reverse_overflow_*`.

Steed3's appended marker-safe save carrier and keeper are §8.4 of Spec 02.
A native save publishes the kept pack and verified players’ effective windows
as one generation (Spec 02 §8.2.1), including a departure before the client
applied the committed answer. An interrupted save selects the previous pair
or finishes publishing the new pair. While the host is running, the next
verified admission of that player takes their pending window. A reused seat
inherits nothing. Guests have no such record.

The client may never see a committed answer. Before reserving a native pack
request other than Close, `pack_client::retain_pack_holdings` checks the
visitor's actual Plan files, even after an earlier successful write. It
checks each distinct complete non-bundled body in the bag, offhand, cursor
and crafting grid once per press under the existing store lock (Spec 02
§8.4). A missing or damaged file is repaired from the held Plan. The permanent
held flag prevents another refused take from sweeping it, even if this press
is later refused. The checks run sequentially with the existing 16 MiB
encoded limit per body. A storage failure stops the request before sending.
Markers, ungranted offers and use history alone gain no held flag.

Close can run from a tick and moves no goods. It defers the held Plan check
until the reply. The client recognises its own in-flight Close by the exact
action header. A hidden panel, a requested Close behind a pending click or
a reply without a view is insufficient. After decoding the whole window,
a Close that installs can move held bodies without disk access if every
body has a distinct destination matching its marker, development state and
stack count. Use history still requires its usual check. If any installing
pack result would lose a body, even on a marker swap after a successful
write, the client first checks its real files again. Failure stops installation
before changing the bag and follows the existing connection failure path.
This preserves the normal way out while storage is blocked. It cannot recover
a missing file on a later rejoin unless the player successfully saves the
body first. It does not solve marker-blind authority or pending history
that cannot be stored.

`hosted_server::pack_tests::custody` exercises a Mirror visitor’s deposit,
a second viewer’s stale take, a lost withdrawal reply and verified return
after restart. Take all leaves private Plans and books in the pack. A local
host can already hold a Plan there. Only its marker and development state
are saved in that slot or sent in views. Dedicated startup keeps the marker.
A client needs its own stored body to recover a private drawing and its mark.
The lent-host test loses an accepted Take all result to outbox eviction, fails
an autosave before commit and interrupts its retry during publication. A fresh
signed join recovers the matching pack and bag, including when a damaged
autosave forces a return to the manual save. These tests cover matching bags
and normal inventory capacity. The marker-blind
press digest, reverse overflow above and uncollected spills remain outside
that guarantee. The two-machine owner playtest is still needed. No operated
service, central collection, directory or age/identity input is introduced.

### 4.2i Joiner persistence and local Plan bodies (Sidecar, protocol v87)

A verified joiner has an operator-local `<world_dir>/joiners/<npub>.dat` file. Guests have no file. The current writer uses v6 (known v1/v2 migration preserves window/debt/history); see the personal continuation adapter below. This contains pseudonymous gameplay state only: the effective window (36 bag slots, four armour pieces, cursor and nine crafting cells), health, hunger, spawn point, a slept-night mark with the id of the calendar it counts in, and (v5) the body's position and look. The independent format started with version 1 (v87) and was written as version 2 from OC (v88; see "Obligation carrier" below) before the private v3 extension, using existing save item/armour forms for ordinary items and an explicit `{ marker, developed }` form for Plans. Reads are bounded to 64 KiB; dimensions, vitals, equipped armour positions and (v2) the owed list are validated. A corrupt, unreadable or unknown-version file is logged and treated as absent, retained intact, and protected from later leave/world-save overwrites for that run; since v88 the session it would have restored is obligation-incomplete (`Unreadable`).

After identity verification and any same-person reconnect eviction, the server checks the saved record and uses the pending departure for that identity if present. A refused admission leaves that departure intact. Only `JoinAccept` transfers custody to the new seat. The spawn point moves to the saved spawn, and the body to where it left if the record says (v5, below) and otherwise to the saved spawn, with velocity and fall state reset. Restored health/hunger follow `enter_world`, which otherwise resets them. The saved window is sent as numbered `InventorySync`, event 1, even when completely empty. A returning player gets the saved window rather than another kit. A first join uses the server-built Test Lab/Workshop kit; ordinary empty first joins need no replacement. Hotbar choice, locks and auto-refill remain client preferences. A saved dead player stays dead with its already-settled grave/window. After `JoinAccept`, a `DiedOf { Generic }` restore notification puts the fresh client into its death screen; it can explicitly respawn after the normal guard, without another death/grave pass.

When an admitted player disconnects, including authenticated replacement, the server retains the effective window and vitals in memory for that identity. The next dedicated save, host manual save or autosave stages departed and connected players together (Spec 02 §8.2.1). A fatal report before a same-poll departure is settled before capture. Death and departure finish outstanding ordered grants: fitted units remain in the window/grave, genuine unreturned overflow returns once to its surviving origin grave or falls to the ground. Retiring the ordinary 64-record grant ledger preserves genuine unfitted units and their event/grave origin until the same authoritative packet/grant/overdue boundary routes them. Waiting and recent grave origins use their combined bounded limits. Late `GrantUnfit` cannot return retired or old-life units again. Lending-host policy kicks outside a lend wait for the next authoritative tick so this settlement never writes into the empty server shadow.

`ItemAction::CreativeGive` is appended at variant 14. A joined Explorer give changes no local slots: the server checks its own creative mode, grants the requested item as a numbered private window event, and answers the request. Survival refuses. An optional Plan give carries only a marker and must have count 1; the client resolves its own body, and a full server bag refuses it. Ordinary Plan pickups and shared-container transfers remain refused; a private Plan overflow never becomes a ground transfer.

Each client remembers genuine Plan bodies at window entry, before a same-frame predictive spend, under its own `plan_store/<marker hex>`. Native writes are atomic, cached only after success, and retry a failed write; body reads are bounded to 16 MiB and verified against the requested marker. **Fix (C3d, 2026-10-10; run 4):** a native write now counts as stored only once it is durable — on Unix (Android included) the Plan-store directory is synced too; on Windows, where a directory handle can't be flushed, the file is fsynced and renamed with no directory sync (NTFS journals the rename; run 5 dropped run 4's `MoveFileExW` write-through call — **this Windows branch is uncompiled on the development host**, which can't build a Windows target) (Mirror and Strict alike: a failed sync is not cached, so the next store retries it); the 16 MiB store limit counts the body's ENCODED size exactly as main did (a body encoding to exactly 16 MiB is stored; the reservation adds nothing to it), never its allocated capacity, and Mirror's single-body store has no 64 MiB residency cap (that cap bounds Strict journal residency only). The anonymous offline web taster uses local IndexedDB with a synchronous body cache preloaded before engine boot. Mint/kit/sync bodies and built-in Plans are remembered/resolvable; stubs never overwrite bodies. Sync resolution tries the old window and retired prediction bodies, then the local store/built-ins. A body never held on that machine remains an honest marker stub and is logged. No login, cloud collection or Plan-body transfer is added.

Dedicated `world.dat` saves exclude server-simulated player rows and derive legacy player fields only from local rows, with a fresh empty fallback. Solo-opening a newly saved dedicated world therefore starts a fresh local player, rather than inheriting the first joiner's bag. Joiner files are not included in `.axeworld` export.

#### Obligation carrier (OC, protocol v88, joiner save v2)

Since 0.5.5, failure to read a verified player's initial record
refuses admission in Mirror as well as Strict, even before the version
byte. No replacement kit enters play and no seat is held for this
refusal. Repair the file and reopen the world. A previously admitted
player whose departure is still pending has an independent trusted
capture. If rereading their earlier record fails, keep the capture
and refuse the return or save until a fresh check succeeds
([Spec 02 §8.2.1](02-world-format.md#821-joiner-sidecars-commit-with-worlddat)).

A joiner's correction debt (`container_window::CorrectionDebt`: what a correction's take couldn't pay, owed against the next correction give of that item) used to be erased at reconnect: the v1 file held only the window, and the join's replacement reset both copies' debt, so a later give that should have paid it landed as a free item. Since v88 it is carried. Contract as built: `docs/architecture/2026-10-09-sidecar-obligation-carrier.md`.

- **Capture from one fold.** `window_events::effective_window_and_debt` folds the waiting events into the window AND the debt by the same rule (`effective_window` delegates to it). `JoinerSave::capture` takes both from that one fold, never the effective window with the raw debt (a waiting give that pays the debt would be counted twice).
- **v2 layout.** The v1 fields in v1's order, then `owed: Vec<{ item: SavedSlot, units: u32 }>` (the effective debt in live order; the item always one unit in the save's own item encoding, the units beside it) and `obligation_history: Complete | Incomplete(LegacyV1 | Overflow | Unreadable)`. The reader dispatches on the leading version byte and decodes that layout alone (fixint, 64 KiB limit, no trailing bytes): v1 into the retained v1 reader with its own version check, upgraded to empty debt and `Incomplete(LegacyV1)`; v2 as is. The writer always writes v2, and refuses to write bytes its own reader would refuse (the older save stays).
- **Bounds.** At most 256 owed entries (`MAX_CARRIED_DEBT` = `protocol::MAX_SYNC_OWED`), each at least one unit, never `Empty` or a Plan, the item exactly one unit, no two exactly equal items. A save that breaks any of them is unreadable as a whole (never truncated): the unreadable path above. A capture whose fold holds more than 256 entries writes the first 256 in live order and `Incomplete(Overflow)`, logging the npub and the count left out; the save never fails over it.
- **The join's replacement carries it.** `WindowEvent::Replace` carries the window and a `CorrectionDebt`, and sets each copy's debt to it; `InventorySync.owed` carries the same debt to the client, whose Sync apply installs exactly it. A join passes the restored save's debt (a fresh joiner its own, empty, effective debt); a death in a lively Hamlet or above passes its current folded debt (Tier 3 S4). Other deaths pass an empty debt, as in v86. The server sends only entries that decode back exactly on the client's registry (`CorrectionDebt::wire_safe`; a tool or armour piece at durability 0 or above its maximum, or an unregistered block, would not: a saved record can hold one, since a saved durability is restored raw); one it can't send is dropped from both copies and marks the session `Overflow`. A client that can't read the owed list whole treats the Sync as a protocol error and leaves the world with a reason (`HOST_BAD_WORLD_DATA`), applying neither window nor debt: a packet the bounded deserializer refuses ends the session in `RemoteClient::poll` (never silently dropped), and an entry that doesn't decode, or two that decode to one item, end it in the Sync apply.
- **Units never wrap.** A short take adds with checked arithmetic and saturates at `u32::MAX` on both copies (the shared rule); the server marks the session `Overflow`.
- **Obligation history** (`ServerPlayer::obligations`). Fresh per attach (`Complete`); it only becomes `Incomplete`, keeping the first cause: `LegacyV1` from a v1 save, `Unreadable` when the npub's save didn't load this run (`failed_joiner_reads`; its saves stay refused), `Overflow` where the server copy's live debt passes 256 entries or saturates (after each real apply: the numbered path and `apply_own_now`) or the join's sync leaves out an owed item that cannot be carried (the session is marked at these sites only). `Overflow` therefore also means "an owed item that cannot be carried was dropped". A capture does not mark the session: when its own fold passes 256 entries it writes `Overflow` into its record only. Every save the session writes records the session's history, so a session that began incomplete stays incomplete.
- **The predicate, provided, not consumed.** `JoinerSave::obligations_proven_zero()` (history `Complete`, nothing owed) and `ServerPlayer::obligations_proven_zero()` (session history `Complete`, effective debt empty; false for an unreadable save's session). C3d's Strict admission consumes it (v89 accepted locally, Strict not operator-selectable and Mirror the default bridge): in a Strict world the real join path checks the record `load_joiner` just read, before `JoinAccept` (`strict_admission::check`): no record is proven; an unreadable record, `Incomplete(LegacyV1)`, `Incomplete(Overflow)` or any owed entry is refused with a typed `StrictJoinRefusal` sentence as the `JoinReject` reason, the record's bytes untouched (no settlement, no write-off, no inference from slots). Mirror admission is unchanged. The handover's eligibility consumes it too. It means "no carried obligation", not "never had debt cleared": a death writes debt off. `JoinerSave::from_parts` builds a save with no debt and `Complete` for a window that never had any (a host's trusted local slot).

#### Position and the night mark across a restart (Keep slice 2a, joiner save v5)

Bug this fixed: a joiner who left anywhere came back at its spawn, and could sleep twice in one night across a restart, because the night mark was tied to a random per-run id.

- **v5 layout.** The v4 fields in v4's order, then `pose: Option<{ pos: [f32; 3], yaw: f32, pitch: f32 }>`. `None`: a record from v4 or before (the reader dispatches on the leading byte, and a v4 record is unchanged in meaning), a local seat's record, a dead body (it respawns at its spawn anyway) or a body that isn't finite. A non-finite pose in a file invalidates the record, as a non-finite spawn does. The 64 KiB bound stands (`oc_worst_case_save_and_sync_fit_their_caps`). Immutable checkpoint seeds stay v2 (or, for a seat whose off-hand holds an item, the off-hand seed of v101) and carry no position.
- **Placement on rejoin.** The body goes to the saved position if `spawn_safety::can_stand_exactly` passes exactly there, and otherwise to its saved spawn through `fix_up`, as a v4 record does. The check reads collision boxes, not whole cells, so a slab, a low stair step, a bottom trapdoor or a snow layer is a floor and a body within 0.3 of a ledge still stands: the body's box (0.6 wide, 1.8 tall, from the saved Y up) must touch no collision box and sit in no fluid or fire, and some box top under its footprint must be at its feet (within 0.05 below, or the landing slack above). It fails closed for a position that isn't finite, a column that isn't loaded, a spot inside a block, and one over a drop. It is a separate check from `stands_clear`, which `fix_up` and the world spawn keep using. It is not "`fix_up` left it alone", because `fix_up` leaves a spot in an unloaded column as it is. An owning server loads the columns round the spot first. A lending host doesn't load for a join, so a spot in a column the host hasn't loaded sends the joiner to its spawn: a joiner who left beyond the host's load radius (about 128 blocks at the default render distance of 7) lands at spawn. The host keeps no anchor for a rejoin, as it does for a dead joiner's respawn. A pose beyond the playable range (the `/tp` limit of 1,000,000 blocks on each axis) counts as no saved position. The saved spawn point itself is never moved. `JoinAccept.spawn_*` carries the body's spot, so the client starts there.
- **Look.** Yaw and pitch go back on the server's body only. `JoinAccept` has no look field and this slice changes no wire, so the client's camera starts at its own default and its next input sets the body's look.
- **The night mark.** A record's id (called `run_id` up to v4) now holds `GameServer::calendar_id`, not `run_id`. A saved clock restores the calendar and its id together, so the mark stands across a restart. A world with no saved clock starts a new id (`calendar_id` starts as the run's `run_id`), so a v4 record's mark is ignored there, as it always was. `run_id` itself stays per run. On a join, a mark past tonight is dropped: a record can be newer than the world beside it after a crash.
- **Mixed builds.** `PROTOCOL_VERSION` is unchanged, so two peers on a format 59 and a format 60 build agree on the wire. A handover between them is refused at the manifest check (an older recipient: "newer world schema") or at import (a newer recipient: the exact footer), not at connect. A world saved by a format 60 build does not open on an older build.
- **`server_tick` audit.** `HostedServer.server_tick` carries on from the restored `tick_counter` at its first tick (`continue_wire_tick`, from `GameServer::wire_tick_seed`), never moving backwards, values only with no wire change. Every use is safe with a large start: `StateUpdatePacket.tick` is a fixed-width `u64` that no client compares or reads back beyond storing the latest; `push_tick`'s `next_overflow_log = now + interval`; the chat limiter's `saturating_sub`; `is_multiple_of(40)`; the pre-auth age `saturating_sub(attached_tick)`, with attached slots moved by the same jump so a handshake in flight keeps its age; and the verdict round-robin's `server_tick as usize`, a modulo that only rotates a turn (and no joiners exist on the 32-bit web build).

The native transaction and staged sidecars recover the world and the saved bags together (Spec 02 §8.2.1). A disconnected player can lose unsaved changes on a crash, just as a connected player can. Errors are reported through the save outcome and log. Loose ground-item ECS entities, including genuine grant overflow outside the saved bag, are not durable across restart in the existing world format, even after a completed save. Disconnect does not force a world save.

### 4.2j A joined seat's Plan read and copy (as built, protocol v111, Tier 3 S6b-1)

A joined seat in the **Mirror** inventory mode may take a copy of the Plan behind an Architect Plaque on the host.
Native only (`plan_body_wire.rs`, `hosted_server/plan_body.rs`, `hosted_server/plan_take.rs`, `plan_copy_client.rs`,
`plan_take_client.rs`, `plan_take_game.rs`): the web build joins nothing. A Strict seat cannot (its read is answered
`NotNow`; a typed `PlanCopy` is refused as a world fact, `NotHere`).
Since S6b-2 (v114) a plaque whose kept Plan carries a mark row the host vouches for is copied **marked**, under packet 81's `MarkedHead`; see §4.2k. Everything below still holds for the unmarked copy.

**Packet 81 `PlanBody`, both ways.** Up: `PlanBodyRequest { seq: u32, cell: [i32; 3], shelf: Option<[u8; 32]> }`
(17 bytes at a plaque; 49 for a drawing on a Library's shelf, named by its design; protocol 121),
`PlanBodyAck { seq: u32, index: u16 }` (6 bytes), or `PlanBodyCancel { seq: u32 }` (4 bytes, fix round 2). The
server tells them apart by length alone (`safe_deserialize` refuses trailing bytes, so none decodes as another). Down: `PlanBodyReply::Head { seq, cell, marker, free, len,
chunks }`, then `Chunk { seq, index, bytes }`, or `None { seq, why }` (`NoBody`: `NotNow` 0, `Busy`, `OutOfReach`,
`NotThatBlock`, `NotKept`, `RefusedMark` 5, `Asleep`, `Changed`, `TooLarge`, `TimedOut`). The body is the
**canonical unmarked copy** (`plan_copy::canonical_copy`: the kept washed body, lineage rebuilt from its own design
hash, washed again; no mark, no marker, never a Master), bincode-encoded then raw-deflated. Every chunk but the last
is exactly `CHUNK` (16 384) bytes; `len <= MAX_BODY` (1 MiB, both deflated and inflated) and `chunks <= MAX_CHUNKS`
(64) are checked by the client before anything is allocated. The encoded size is bounded before the encoding is
built (`plan_wash::encoded_len`, review fix 6): a kept body within 1 MiB can have a canonical copy past it
(rebuilt lineage names can be longer), and that read is `TooLarge`.

**The server's read** (`handle_plan_body_request`). A read number not above the connection's last is dropped
without a word. Otherwise the seat's open offer is spent (any new read spends it, whatever it is answered), and the
read is refused at once, in order: not now (dead, Spectator, Strict, joiner requests blocked, handover frozen),
`Busy` (the read bucket empty, `READS_DEEP` 6 deep with one back every `READ_REFILL_TICKS` 200, or a read already in
flight), out of the container reach, not a plaque (`NotThatBlock`). Admitted reads wait in a FIFO;
`PREPARE_PER_TICK` (1) is prepared a tick, and only while the host's live bytes plus the new blob stay within
`HOST_BYTES_IN_FLIGHT` (2 MiB, by projection). Preparation refuses the keep not keeping (`Asleep`) or not binding a
body there (`NotKept`), a refused mark (the plaque's own or an ancestor's, `refused_marks::refuses_plaque`, from
the **current host's** `refused-marks.txt`, read at preparation, each tick while streaming and at the take; it does
not follow a handover: a promoted world reads its recipient's own list), and a copy past `MAX_BODY` (`TooLarge`).

**Sending** (`tick_plan_bodies`, after `server_tick += 1` and the broadcast). Each tick every live send and offer
is rechecked: the seat's connection (`attach_gen`) and life (`respawns`), alive and allowed, reach, the plaque, the
keep keeping and still binding the **source marker**, and the refused list. A plaque rebound to another kept body is
the same Plan only if that body's canonical copy has the quoted marker (then the send or offer goes on under the
new source); anything else stops it `Changed`. A new life ends a send or offer with `NotNow`; a new connection drops
it without a word. Chunks go at most `SEAT_CHUNKS_PER_TICK` (4) a seat and `HOST_CHUNKS_PER_TICK` (8) a host, and a
send not finished within `SEND_DEADLINE_TICKS` (600, 30 s) stops `TimedOut`.

**Backpressure: the credit window** (review fix 1, owner decision 2026-12-04; cumulative acks, fix round 2).
Each seat counts the chunk payload bytes sent and not yet acked, and sends the next chunk only while that count
plus the chunk stays within `PLAN_WINDOW_BYTES` (two chunks, 32 KiB). The 32 KiB is **chunk payload credit**: heads
and refusals are not counted in it; they are small extra frames (under 100 bytes each, one head per read and at most
one held refusal per seat). The client acks **every chunk on receipt** (fix round of the B4-B9 review), whatever
becomes of it: a chunk of a read it has dropped or stopped itself, or of no read, is acked too. The count is the
**connection's**, not the read's (`Seat::owed`, oldest first), and acks are **cumulative**: an ack naming a chunk
still owed on this connection frees that chunk and every chunk owed before it, so a lost or dropped ack is covered
by the next one and never stalls copying for the life of the connection. An ack that names no owed chunk (an
unknown read, repeated, for a chunk not sent) adds nothing, so the credit can never rise above what was sent. An ack
checks **order, not receipt**: a client can ack a chunk it has not yet received, but only one the host has sent, so
the bound still holds. A read that ends (a cancel, a refusal, the freeze, a new life, its last chunk) frees its bytes
in flight but not its chunks' credit: they may still sit in the transport's queue, so a new read waits until they
are acked. Only a new attachment (a new connection) starts afresh. **What the 32 KiB bounds** (fix round 3): the
chunk payload the host has *recorded as outstanding* on a connection (sent, not yet acked). It is a counter, not a
measure of the link's queue: since an ack checks order and not receipt, a client that acks ahead of what it has
received frees credit while those bytes may still sit in the queue, and heads and refusals carry no aggregate
payload charge at all (each is small, one head per read, reads limited by the seat's read bucket, at most one held
refusal per seat). For an honest client, which acks on receipt, the queued chunk payload stays within the window. A
seat that stops acking stalls only its own reads until each send's deadline; Plan bodies add no disconnect rule to
any transport. **Transport queue depth is a separate check**, made only where the transport reports its queue
(`ServerTransport::queued_bytes`: QUIC, WebSocket, and a Keep's pipe, which reports its one shared queue): there every
tag-81 frame (head, chunk, refusal) must also keep that queue within `QUEUE_HEADROOM` (256 KiB), and both checks must
pass. The in-process channel and Fray report nothing and are paced by the credit counter alone. Fray's link queue is
private to the fray crate and Fray closes a link past its own 8 MiB cutoff: nothing on the host measures that queue,
so a client acking ahead can let more Plan chunks into it than the window, and a link near the cutoff can be pushed
over by a Plan frame as by any other frame. A `HostHandle::queued_bytes` accessor there is later hardening and an
owner call, since it needs a commit to that repository. A refusal that does
not fit is held, one per seat, and only for the seat's **current** read: an older read's refusal never replaces it
(review fix 3). Each WebSocket frame holds its own charge on the queue count and gives it back when it is
dropped, wherever (taken by the writer, refused by a closed queue, or left in the queue when the writer fails), so a
send racing a failing writer leaves no charge behind (fix 4 and the fix round). No transport's disconnect behaviour changed.

Why two chunks: one round trip carries two chunks, so the largest body (64 chunks) takes 32 round trips, inside
the 30 s deadline for a round trip under about 900 ms, while a seat that never acks has at most 32 KiB of chunk
payload recorded outstanding (plus the small frames).

**A cancel** (fix round 2, fix round 3). A client that stops a read itself (the window closes or moves or is opened
again, the head check stops it, the read is stopped for a timeout, a sign-in change, or a new read replaces it), and
a client that drops a **verified** body without sending its take (the same causes, the take gate stopping it, or a
body that failed its check), sends `PlanBodyCancel { seq }`; a read the host refused, or a body handed to the take,
needs none. The host (`handle_plan_body_cancel`) drops that read's queued, prepared and live send, its offer and its
held refusal without a word. Chunks already sent stay owed until acked (the client acks them on arrival). A cancel
naming any other read does nothing. A cancel is best effort: it is dropped unsent when the link is not live (a new
connection starts afresh), and one that never arrives leaves at most the host's offer, which then goes at its
`OFFER_LIFE_TICKS` or by any of the offer's other ends.

**The handover freeze and Plan acks** (fix round 2, fix round 3). A Plan ack is never recipient work. Wherever the
freeze reads or checks a seat's inbound queue (entering the freeze, every fill of the precommit, the frozen fill,
the personal-applied pump, the park's fill, and each guest's fill), `absorb_plan_acks` first takes every Plan ack out
of that queue and applies it, so a late ack (a recipient or guest acking a chunk queued before the freeze) never
sits in the gameplay FIFO, never blocks the precommit or the settlement, and its credit still comes back. A cancel is
taken out the same way **unless the read request it cancels is still queued ahead of it**: then it stays behind that
request, in order (taking it out would apply it before its read exists, where it does nothing, and an aborted
handover would then serve the cancelled read). That request is recipient work anyway, so leaving its cancel behind
it blocks nothing more.

**The offer.** At the last chunk the seat gets a one-use offer `{ connection, life, read_seq, cell, canonical
marker, quoted price, issued tick }` that lives `OFFER_LIFE_TICKS` (600). It is rechecked each tick like a send,
and an offer quoted free is dropped once the copy costs paper there (`plan_free_here`: a Place's free Wood or a
Creative host). The handover freeze drops every queued, staged and live read, send, offer and held refusal (each
told `NotNow` once if its queue has room) but keeps each connection's last read number and read bucket, so an
aborted handover that resumes cannot reuse a read number or refill a bucket (fix 2). Nothing of a read or an offer
is saved.

**The take: `ItemAction::PlanCopy { read_seq, cell, marker, free, hotbar_slot }` (17).** The server
(`serve_plan_copy`): not now; the offer is **spent here, whatever the answer**; it must match the connection, life,
`read_seq`, cell, marker and life of the offer (else `ItemNote::LookAgain`, 34); reach (`OutOfReach`); the plaque,
the bound body and the refused list again, and the canonical marker again (`LookAgain`); room for one Plan
(`InventoryFull`); the price quoted against the offer's and the price now (`LookAgain`). Then the paper: in Mirror
`window_ops::believe_pay` (a paper the server's copy lacks is believed within the believed bound; past it,
`NothingToTake`). Accepted: a numbered `Take` of the paper at window event N (a `Take` of 0 when the paper was
believed or the copy is free, still numbered), the outcome (`consume_held` 1 when paid) at N, then an
`InventoryGrant` of `WireItem::Plan { marker, developed: true }` at N + 1. A refusal is unnumbered.

**The client.** One read per connection (`PlanReadClient`, held by `RemoteClient`). A press (seat 0's window,
pointer or A) opens it with one snapshot of the sign-in generation; a head must name the read and cell and be in
bounds. **The head is judged on arrival** (fix round 2), in the same poll and before any chunk that follows it:
before each poll the game hands the read the window's state now (`set_window`: a Blueprint Paper in the window, a
free bag slot), and if the host says paid and there is no paper ("You need Blueprint Paper") or the bag has no free
slot ("Make room for the Plan first") the read stops there, so none of its chunks is taken in. The same check runs
again each frame (`PlanReadClient::check_head`) until the body is checked. Every chunk is acked on receipt; each must
be the next at its exact length; the last is inflated and decoded under `MAX_BODY` **in memory** and must be the
canonical copy its head named (`plan::marker` equal and `is_canonical_copy`), else "This Plan was not kept here.". A
read writes nothing. It is dropped by the window closing or moving (every close path ends in
`PlayerSlot::close_plaque`) or being opened again (a read and its body belong to one opening of the window,
`PlayerSlot::plaque_opening`, which every open and close moves on), the seat's own death (`DiedOf`), a handover drain
or parked link, the connection ending and a sign-in change; it stops "Try again in a moment." with no word for
`CHUNK_GAP_TICKS` (200) or no verified body after `READ_TIMEOUT_TICKS` (600). Every stop of a read the host did not
refuse queues a cancel, sent with the next request or at the next frame's read work, whichever comes first
(`RemoteClient::send_plan_cancels`; dropped unsent when the link is not live, since a new connection starts
afresh). A verified body the take gate lets go (below) queues its cancel the same way.

**The take is decided at the end of the frame** (fix round 2). `plan_take_frame` runs after the frame's UI has been
drawn and its input handled (B, Escape and a pointer on Close all close the window first), just before the toast, so
a window closed in the very frame the last chunk arrives takes nothing: the opening number is checked then. A
verified body's take (`PlanTakes::try_take`) is sent only when, in that frame: the window is open at the plaque in
the opening the read was made in; the press's sign-in generation is current; the personal window is ready, no pack
action is held, nothing is unsent ahead of it (no edit, carried edit or queued request), and the ledger can afford
it (else it waits, at most the offer's life, then "Look again"); a paid copy finds a Blueprint Paper (else "You need
Blueprint Paper" at once) no claim spends; there is a free bag slot; and the body is on disk and **pinned as sent**
(`plan_store::pin_sent`, below). The take is then sent at once **inside the press's sign-in commit**
(`PlanTakes::dispatch`, `Checked::commit("plan copy take")`, which holds the publication lock): readiness is checked
again there, the window ops logged before it go first, then the take. It is never queued behind unsent edits, so no
deferred path (`flush_window_ops`) carries it; a sign-in published at the send, or readiness lost, sends nothing,
and the pin it made goes.

**The body on disk** (`plan_store`, fix round 2). The store folder holds `<marker>` body files, `<marker>.held`
marks and `<marker>.sent.<stamp>` pins, all changed under the store's file lock. `pin_sent` is the only durable write
of a take: under the lock the body is made sure of (`ensure_stored`: written if absent or if the file does not read
back as this body, and the folder synced **every time, also when the file was already there**, so a sync that failed
earlier is tried again before a paid take may go), then a pin is written and synced, then **the store folder's parent
is synced** (fix round 3: the folder's own entry must be durable too, so a store whose first creation's parent sync
failed, in this run or an earlier one, is never trusted; within a run, any folder the store created whose parent
sync failed stays owed and is synced again at the next use, `ensure_checked_dir`). Any failure answers "The Plan
could not be saved on this computer." and nothing is sent; a pin renamed into place whose sync then failed is
removed again (fix round 3), and a body file this call put in place is swept again at once unless something else
keeps it. Folders above the store's parent (the game's data folder and up) are made by the game at start and are
not synced here. A pin marks an **uncertain commit**: the take may have been paid for, so nothing
sweeps a pinned body, not a lapse, not the connection ending, not a world exit. A pin goes when:

- the take is refused (the pin goes, and the body file goes too if this take wrote it and no held mark or other pin
  keeps it, `sweep_unheld`);
- the take is accepted (the body is marked held, then the pin goes; if writing the held mark fails, the pair is kept
  and tried again each frame, the pin staying meanwhile, so the body is never treated as confirmed until the mark is
  written and synced);
- a Plan naming the marker is found in the bag (an inventory sync resolved it from the store,
  `plan_store::settle_present`: the body is held for good and its pins go);
- or the bound is reached: past `MAX_SENT_PINS` (8) pins, the oldest pin's body is marked held for good and that
  pin goes, so the bound never unlinks a body that might be paid for.

There is **no sweep on absence**: the client cannot tell which host's bag an inventory sync speaks for, so a Plan
missing from one bag proves nothing. A body pinned and never settled is kept until one of the four ends above; at
most eight such pins exist.

**The copy record.** The sent take keeps the verified body in memory. Its outcome is the record's whether or not
the ledger still holds the request: accepted, one paper is taken from the window as it is at event N
(`take_owed_held`), the folio gains an unmarked entry only under the press's sign-in
(`Checked::commit("plan copy folio")`), and the body is held as above; refused, the note's words, and the pin and
(perhaps) the body go as above. The Plan grant at N + 1 naming the record's marker is resolved from the record's body
(never a store lookup); one naming another marker at that event is dropped and counted applied. A refusal is
unnumbered and can be dropped at the receive cap (`MAX_UNNUMBERED_PER_POLL`), so a record that hears nothing for
`COPY_RECORD_TICKS` (1 200) **lapses** (Round 2 fix 4): it frees the window and keeps its body. Lapsed records never
lock out another take. **The late debit**: an accepted outcome is numbered and never dropped, so a lapsed record
still answers it when it comes late (fix round of the B4-B9 review): the paper is taken at its event and the grant at
N + 1 is the record's body. At most `MAX_LAPSED_RECORDS` (4) lapsed records are kept; past that the oldest is let
go, without unlinking anything (its pin stays). Should its acceptance still come, the ledger's own entry pays the
paper if it survives (`apply_item_outcome` covers `PlanCopy`); if neither the record nor the ledger entry is left,
only the host's copy of the window is right until the next inventory sync corrects the client's. Every record ends
with its connection (world exit, or a new connection number seen at the frame), so a later connection's grant is
never taken for it; a sent take's pin outlives its record.

**Revocation.** A refusal or a refused mark stops new chunks being queued; chunks already in a transport's queue
may still arrive and are dropped by the client (no open read names them).

### 4.2k Uploads, a joiner's auto-build, capture credit and marked joined copies (as built, protocol v114, Tier 3 S6b-2)

A signed-in joined seat in the **Mirror** inventory mode may auto-build a Plan in the host's world, may have a
capture it made credited to its maker, and takes a **marked** copy where the plaque's Plan is marked. Built on
branch `tier3-s6b2`, awaiting merge. Native only (`plan_upload_wire.rs`, `hosted_server/plan_upload.rs`,
`hosted_server/plan_upload_serve.rs`, `hosted_server/plan_build.rs`, `plan_upload_client.rs`,
`plan_build_client.rs`, `plan_build_panel.rs`): the web build joins nothing. A Strict seat does none of it: its
upload head is `NotNow`, its typed `PlanBuild` is a world-fact refusal `NotHere` (the seat stays; the panel says
"Auto build isn't open to this seat here. Use Guided."), and its capture is never credited.

**Packet 86, the upload** (wire in the v114 entry above). The body is `plan_keep::deflate(bincode(plan_file::Incoming))`
in **file form** (`plan_file::upload_body`, the same bytes as the encoder's `Incoming`): no title, author, link
names, licence or Master. Chunks are exactly `CHUNK` (16 384) bytes but the last, `len <= MAX_BODY` (1 MiB) and
`chunks <= MAX_CHUNKS` (64), all checked before anything is allocated. The client sends a chunk only under the
host's credit (`UPLOAD_WINDOW_CHUNKS`, 2; acks are cumulative), at most 4 a tick, and cancels on a new connection,
a link that is not live, a new start, its own deadline (900 ticks) or a panel close.

**The host's ingress.** Before decoding anything, each tag-86 frame passes a gate read from a bounded 8-byte prefix
(`plan_upload::peek`): at most `UPLOAD_FRAMES_PER_TICK` (6) frames, `HEADS_PER_TICK` (1) head and
`CHUNKS_PER_SEAT_TICK` (4) chunks a seat a tick, and `HOST_CHUNKS_PER_TICK` (24) a host (a chunk at the queue front
past it waits for the next tick). A head below the seat's `retired_floor` is dropped. A variant/seq mismatch is a
Malformed strike. **Strikes:** `TooLarge`, `Malformed`, `WrongMarker` and `NotFileForm` each count one; at
`STRIKES_TO_CLOSE` (3) the seat's uploads are closed for its connection (nothing more is decoded or answered).
Strikes, buckets and counts are memory only, per connection, never shown, sent or saved.

**A head, in order** (the first stop answers once): `NotNow` (dead, Spectator, Strict, joiner requests blocked,
handover frozen, a Capture with no live pending capture of that `mint_seq`); `SignIn` (16, no verified key);
`NoRoomForBuilder` (17, a full author table); then the seat's upload token (`UPLOADS_DEEP` 6, one back every 200
ticks), one live or queued upload a seat and the retained-bytes reservation (`Busy`); `TooLarge`, `Malformed`
(rot above 3, hotbar slot above 8) strikes; the anchor's bounds (|x|, |z| at most 30 000 000, 0 <= y < world
height) and reach from the server's body with the server copy's item at `hotbar_slot` (`OutOfReach`,
`build_anchor_within_reach`, the one rule the client also uses before it sends). Any head spends the seat's open
offer. A chunk must be the next index with the exact length (else a Malformed strike) and is acked only while the
reply fits the link's headroom; otherwise the upload is dropped with no reply. The host drops an upload not
finished in `UPLOAD_DEADLINE_TICKS` (600) with `TimedOut` (no strike). A Cancel of the live seq retires it with no
reply.

**Admission** (`ADMIT_PER_TICK`, 1): the seat's connection and life are rechecked (a mismatch is dropped without a
word), then NotNow again, a bounded inflate and decode (Malformed strike), the **explicit file-form check**
(`NotFileForm` strike: the host refuses a body that is not its own file form), the form marker (`WrongMarker`
strike), then `plan_file::admit` (`Unsound`, no strike; anything else a Malformed strike).

**Retained bytes.** `PlanUploads::charged` counts encoded bytes held: each live or queued upload's `len`, each offer's
`reserved` (`encoded_len` of the admitted Plan plus `QUOTE_ROW_CHARGE` 6 a quote row) and `PENDING_CHARGE` 32 a
pending capture, within `HOST_UPLOAD_BYTES` (4 MiB) at the head and again at the offer.

**Judging a Build** (`HostedServer::judge_build`, each step reads and holds nothing): NotNow, SignIn,
NoRoomForBuilder, rot and slot, reach; the refused marks, read now (the body's mark, its carried ancestors and the
world's row for the key, `plan_file::ancestry_refused`, from the current host's `refused-marks.txt`): `RefusedMark`;
the keep's share (`would_fit`): `KeepFull` or `DesignTooLong`; `footprint_columns` and `plaque_columns` (`None` is
Malformed); the height bounds including the plaque's top (`Placement`, detail 6); `validate_placement_for(Flat)`
(`Placement`, detail 1 VolumeOccupied, 2 NotFlat, 3 PlayerInside, 4 ChunksMissing, 5 BuildUnderway); the play mode
(a world not editable answers `ForeignPlot`); then `stamp_plot_refuses` on every footprint column **and the plaque's
column** (`ForeignPlot`, in Creative too, the stamp's rule). A Survival quote is the rows the build will lock, by
block id; a Creative quote is empty. A judged upload becomes a one-use offer for that connection and life
(`BUILD_OFFER_TICKS`, 600) and `Ready` goes back; a `Ready` that does not fit the reply headroom drops the offer.

**Serving `PlanBuild`** (one call judges and commits; nothing changes unless every step passes): a Strict seat is
`NotHere` (its own typed arm, the seat stays); NotNow; the offer is taken (spent, whatever follows) and must match
the connection, life, `upload_seq`, anchor, rot, hotbar slot, marker, quote digest and play mode (`LookAgain`
otherwise); `SignInToBuild` (44) for a guest; `NoRoomForBuilder` (45) when the author table cannot record the key
(`can_record`, checked before any debit); `NotNow` when the seat's record cannot be saved (`joiner_slot` is `Err`);
`TooManyBuilds` (43) at `BUILDS_PER_KEY` (2) anchors whose starter is the key; a full rejudge with the live keep
(`Kept::now` read at serve; any refusal is `LookAgain`, so a Plot claimed between `Ready` and the press is "Something
here changed. Look again."); then, in Survival, the probe (below), `NeedsMaterials` (42) when it fails. **Commit:**
the lock is taken from the **raw** copy first (`plan::lock_rows`), `WindowEvent::LockMaterials { rows }` is queued at
N, the mark row is merged (`merge_mark_row`, before the build so the plaque binds to it), `insert_build`, the starter
recorded, a crew granted where a local start would get one (§16.13 of Spec 05), and the outcome accepted with
`window_event` N (0 in Creative, where nothing is taken).

**The probe** (`window_events::fold_probe`): on a clone of the copy, lock the rows from the raw window first, then
fold every waiting window event over it in order with the same `apply_to` the effective window uses. The build is
`NeedsMaterials` when the lock is short, when any waiting event (a `Take`, a `Correction` take, wear) would then fall
further short than it already does, when a lock would need a `Grant` that is still waiting (owner call O-B19: retry
after the ack), and **while a whole-window install (`Replace`, or `PackCanonical` that installs) is waiting**,
because applying it after the raw debit would put the locked units back.

**The client's build record** (`plan_build_client::PlanBuildsClient`, at most `MAX_BUILD_RECORDS` 2). At send it
predicts the lock: `taken` is what `lock_rows` took from its bag (it takes what is there). At an accepted outcome it
takes `rows - taken`, unless the outcome's N is at or below the inbox's `canonical_frontier` (the number of the last
canonical window it installed: a Sync, or a `PackCanonical` with installs), in which case the installed window
already holds the lock and the record ends without applying. A `Correction` never moves the frontier. At a refusal
it gives `taken` back (a predicted unit that no longer fits is not spilled; the next canonical window restores it).
Records end with the connection (`end_connection`, also at world exit).

**The panel** (`plan_build_panel.rs`, seat 0 of a joined game). Auto runs Strict, guest and `may_build` (reach: "Move
closer to where it will stand."; a build already sent: "Your last build is still on its way.") before it sends
anything, then uploads; a `Ready` whose rows match the painted price sends `PlanBuild` in the same frame, any other
`Ready` is painted ("The price has changed. … Choose again.") and the next press sends it. Accepted closes the panel
with "Building «name»…"; a refusal leaves it open with the note's words (`UploadRefusal::words`; 16 and 17 read as
notes 44 and 45; the four strikes and `Unsound` read "The host couldn't read that Plan."). Every close cancels the
upload. Once accepted, a build belongs to the authority.

**Stop an Auto build (v120).** At each successful Mirror chest open, `HostedServer::offer_stops` replaces the seat's
offers. The server uses the verified starter key and offers unfinished ordinary Auto jobs in anchor order. It
keeps a fresh random ticket per job with the open chest cell, the connection and life of that player,
and a runtime generation allocated when recording the starter. Every new job, even the same design at the same anchor, gets a new generation. Tickets never enter
a save. A Strict seat, a keyless joiner, another person's job, a refused open, a Commons Shelf or any other kind
of container gives no offer. A Strict typed press receives `NotHere`.

The client sends only the chosen ticket via the ordered item request path. It predicts nothing. The server spends
a matching offer once, even on refusal. It rechecks the open cell and kind, living body, reach, Plot and mode,
starter, generation, ordinary chest and unfinished job. A stale offer gets `LookAgain`. A complete return that
would overflow the chest gets `InventoryFull`, with a chest-specific message. Neither changes the world.
Success removes the anchor and puts the unused paid blocks in that chest in one world operation (Spec 05 §16.13).
The outcome consumes nothing and the ordinary container push shows the result. A disconnect cannot lose a bag
receipt or leave one to replay. Reopening gives fresh offers for jobs still under way.

**After the start, unless stopped.** The build is world state on the authority, dedicated or lending: it continues, completes and
spills whether the starter is connected, has left or the world has moved. A Plot claimed after the start skips each
cell inside it that is not the starter's, and its item joins the leftovers. `complete_build` spills the leftovers at
the anchor (no bag is touched); an unpicked spill is an ordinary dropped item and is gone when the world closes
(owner call O-B21).

**Capture credit.** A joined capture's mint (`CaptureCommit`) runs `HostedServer::capture_and_take(i, cell,
mint_seq)` in this order: reach, alive and simulated; the capture's tiles with the Plot and economy rule; then, for
a signed-in non-Strict seat while the host has a scan left this tick (`CAPTURE_SCANS_PER_TICK` 2), the seat's scan
token (`CAPTURE_SCANS_DEEP` 4, one back every 200 ticks) and the host's scan are charged and the host captures the
same tiles itself (`plan::capture_from_tiles`, `design_hash`); then the paper is removed; a pending capture
(`mint_seq` and design hash, at most `PENDING_CAPTURES` 2 a seat, `PENDING_CAPTURE_TICKS` 1 200) is parked only if
the scan made a Plan. The client's Capture upload (`mint_seq`) is admitted as above and always answered `Taken`.
The credit needs the same connection and life, a verified key, the upload's design hash equal to the pending one, a
verified mark, the keep keeping, no refused mark, and `merge_mark_row` succeeding; then
`PlanTables::credit_maker(design, Drew::Key)`, which never overwrites a maker. Art captures are not credited.

**Marked joined copies (packet 81).** Where the plaque's kept body has a mark row the host vouches for,
`plan_copy::joined_copy` sends `Incoming { plan: file_form(..), mark, ancestors }` (the body carries no key) under a
`MarkedHead`; otherwise the canonical unmarked copy under `Head`, as in §4.2j. The offer is held by a
`JoinedCopyId { marker, mark, ancestry }`, and every recheck (a rebound plaque, a resigned or added row, a changed
ancestry) compares the id: any change is `Changed`. The receiver (`plan_copy::receive_marked`) checks **explicitly**
that the body is in file form, then `admit` (which verifies the mark against the recomputed design hash and puts the
key back), then that a mark is present and the marker equals the head's. A marked failure is `LookAgain`. A claim
naming a row that signed another design is refused (`ClaimRefusal::Failed`).

**Freeze.** At the handover freeze every live upload, offer and pending capture is retired, with one `NotNow` a seat
where it fits. Every fill (`absorb_plan_uploads`, at the top of `absorb_plan_acks`) extracts every tag-86 frame by
the bounded prefix: heads are retired (`retired_floor` raised), one `NotNow` a seat a fill, chunks and cancels
dropped, so nothing tag-86 stays queued. A `PlanBuild` queued in the freeze finds its offer gone: `LookAgain`.

**Durability.** The joined build's debit stays with the pending player record on disconnect. The next save
commits it with the anchor. A crash before that save restores the earlier pair, closing the O-B20 loss window
(Spec 02 §8.2.1). A refused row stops a lent world save before commit, including a row whose seat carries
`lock_unsaved` (memory only, set when the build starts and cleared on publication).

### 4.2l A Library's shelf from a joined seat (as built, protocol v121, Spec W §3.7a)

Extends packets 81, 85 and 86 and `ItemAction::Work`; no new tag. Native only on the joining side. Modules:
`hosted_server/works_shelf.rs`, `hosted_server/shelf_leave.rs`, `works/library_shelf/view.rs`,
`works_shelf_client.rs`, `works_shelf_native.rs`, `works_shelf_ui.rs`.

**Look (packet 85).** `WorkTarget::Shelf(cell)` (3), the cell of a raised Library's Work Plaque, opened, refreshed and
closed as a plaque's view is and within its reach. `WorkBody::Shelf { rows, free, quiet, room, may_leave, note }`: at
most 64 rows of `{ design: [u8; 32], name, after, yours }` in the order of the names, `free` what a copy costs this
asker, `quiet` and `room` lines, `may_leave` whether a drawing could be left now, `note` why this asker cannot. 64 full
rows fit the 8 KiB body uncut. No person, key, count of copies or order of arrival is sent. `yours` is the asker's own
right to take a drawing down, never whose it is.

**Copy (packet 81, `ItemAction::PlanCopy`).** `PlanBodyRequest` gains a trailing `shelf: Option<[u8; 32]>`: `None` reads
the plaque at `cell`, `Some(design)` that drawing on the shelf of the Library whose plaque is at `cell`. A request of
the old size does not decode. The read, window, offer, recheck and take are §4.2j's, with the shelf's body and price and
the recorded mark asked of the refused marks. The take rechecks that the Library stands, the place's price, the drawing
and the mark. The body's file form carries no licence, so the host's marker is of the body **as a Library copy** and the
client sets `PlanLicense::LibraryCopy` (it asked a shelf) before it compares.

**Leave (packet 86).** `UploadPurpose::Leave { plaque }` (2). The head is refused `SignIn` with no verified key,
`NoUploads` where this server does not save its own world, `OutOfReach` with no Library's shelf in reach; then it spends
a token as any head does, and the body goes up under §4.2k's caps and strikes. The host admits the file form, asks the
refused marks about the mark and its ancestry, judges it as its sender's Master (`library_shelf::proof::ask_to_leave`)
and answers `PlanUploadDown::Challenge { seq, proof }` (4). The client signs only a proof whose act is Leave and whose
design, mark and persona are the ones it sent, and answers `PlanUploadUp::Prove { seq, sig }` (3, 72 bytes). One
answer is heard for a challenge; one not answered in 200 ticks is forgotten (`Stale`). At the end of a tick, if at
least 20 ticks (`SHELF_SAVE_TICKS`), or twenty times as long as that save took if that is longer (`shelf_wait`), have passed since the last save any shelf asked for on this server, the host takes
the oldest answer (a signed drawing waits its turn and does not run out): verify, the mark's row, the drawing held back, `try_save`, then on the
shelf and `Taken { seq }`. A save that changed nothing on disk withdraws the drawing and the mark's row; one that committed and then failed counts as saved. A shelf's refusal is
`UploadRefusal::Shelf` (18) with `detail` a `ShelfRefusal` code (0 to 19, append only; 16 to 19 are this maker's half, the shelves' half of the share, two blocks in one spot, and room for marks; an older client reads an unknown code as "That didn't check out."). A new head, a cancel, a strike, a
death, a disconnect or a handover freeze drops a drawing not yet saved.

**Take down.** `WorkItemOp::TakeDown { offer, slot }` (tag 8) names a row of the open view's offer. The persona who left
the drawing, or a paired operator over a channel-bound join (§1.8), takes it down; anyone else hears
`NotYourDrawing` (49). A dedicated server takes WebSocket joins, which are not channel bound, so there today it is the
maker alone. It saves, so it costs an upload token and keeps the same 20 ticks from the last shelf save: with no token, or too soon,
it hears `InAMoment` (50), and a press too soon costs no token. A failed save puts
the drawing back: `DrawingStays` (48). On a lending host the host's client saves the world, so the drawing comes down at
once and goes into the next save, and leaving is refused.

**Strict, guests, second seats.** A Strict seat sees the rows and one line and is offered nothing; its reads and uploads
stay refused. A guest reads and takes copies. Only seat 0 of a visit has a view.

### 4.3 Block Mutations

When a block changes in the world (player action, game mechanic, explosion), the server sends a `BlockChange` packet:

```
BlockChange payload:
  [16] server_tick
  [8]  change_count
  Per change:
    [32] x (i32)
    [32] y (i32)
    [32] z (i32)
    [16] new_block_id
    [8]  flags (0x01 = client-predicted, i.e., this confirms a prediction)
```

Block changes are **reliable** — they must not be lost, as the client's chunk cache depends on applying them.

---

## 5. Client-Side Prediction

### 5.1 Overview

The client predicts the outcome of its own actions locally for immediate responsiveness, then reconciles with the server's authoritative result.

Two systems are predicted:

1. **Movement**: The client applies the same physics simulation as the server to its own input, showing the predicted position immediately.
2. **Block placement/breaking**: The client speculatively adds/removes blocks in its local chunk cache.

### 5.2 Movement Prediction

```mermaid
sequenceDiagram
    participant C as Client
    participant S as Server

    Note over C: Tick 100: Player presses W (forward)
    C->>C: Predict: apply physics, move to predicted_pos
    C->>S: Input(tick=100, keys=W, yaw=90)

    Note over C: Tick 101: Player still pressing W
    C->>C: Predict: continue forward
    C->>S: Input(tick=101, keys=W, yaw=90)

    Note over S: Server processes tick 100
    S->>C: EntityState(tick=100, player_pos=server_pos_100)

    Note over C: Client receives server state for tick 100
    C->>C: Compare server_pos_100 with predicted_pos_100
    alt Positions match (within tolerance)
        Note over C: No correction needed
    else Positions diverge
        Note over C: Rewind to tick 100 server state
        Note over C: Re-simulate ticks 101..current using buffered inputs
        Note over C: Smoothly blend visual position to corrected state
    end
```

#### Input Buffer

The client maintains a ring buffer of its recent inputs:

```rust
struct InputBuffer {
    inputs: VecDeque<TimestampedInput>,
    capacity: usize,  // 128 ticks = ~6.4 seconds at 20 ticks/sec
}

struct TimestampedInput {
    tick: u16,
    keys: u16,       // Bitfield of pressed keys
    yaw: u16,        // Fixed-point angle, 0-65535 -> 0-360 degrees
    pitch: i16,      // Fixed-point angle
    actions: u8,     // Primary/secondary action flags
}
```

Serialised `Input` packet payload: **12 bytes**.

The client sends its input packet every tick (50ms at 20 ticks/sec). Each input packet also includes the last 2 tick inputs as redundancy so the server can recover from a single dropped packet without waiting for retransmission:

```
Input payload:
  [16] current_tick
  [12 bytes] input for current_tick
  [12 bytes] input for current_tick - 1  (redundant)
  [12 bytes] input for current_tick - 2  (redundant)
Total: 38 bytes + 8 byte header = 46 bytes per input packet
```

### 5.3 Server Reconciliation

When the client receives an authoritative state update tagged with tick `T`:

1. Look up the predicted state for tick `T` in the local prediction history.
2. Compute the error: `error = server_state_T - predicted_state_T`.
3. If `|error| < threshold` (0.01 blocks for position): discard, prediction was correct.
4. If `|error| >= threshold`:
   a. Set the authoritative state at tick `T` as the new base.
   b. Re-simulate from tick `T+1` to the current client tick using the buffered inputs.
   c. The visual position is smoothly interpolated toward the corrected position over 100ms to avoid visual snapping.

#### 5.3.1 As built: joiner position truth (MP step 1, 2026-10-06 — NO wire change, still v67)

A joiner has **one** position: the one the server simulates from its inputs. Its client predicts the same and reconciles; nothing on the wire changed (`InputPacket.tick` and `StateUpdatePacket.last_acked_input` already existed — the ack was hard-coded `0` until now).

**Server** (`server.rs`, `hosted_server.rs`):

- Each joiner input is queued as a `QueuedInput { seq, yaw, pitch, intent }` — `seq` is `InputPacket.tick`, `intent` is `PlayerIntent::from_input_packet`, and the look is the one the client predicted that input with. `tick_player_physics` steps queued inputs with `Player::tick`, building its throwaway camera from the **input's own** yaw/pitch (until now it used the newest packet's, so two inputs bunched into one tick both moved along the later heading). `ServerPlayer.yaw/pitch` stay the newest, for the avatar broadcast.
- `ServerPlayer.last_applied_input` = the `seq` of the last input whose effect is in the server's state: set when physics consumes an input, and when a position-trusted local slot's input is applied. `broadcast_state` writes it per client into `last_acked_input`. It is not `last_input_tick` (highest *received*), which runs ahead while inputs wait in the queue. A dead joiner's ignored inputs are not acknowledged (the client's history is bounded; acks resume after Respawn).
- **Steps per tick — step credit.** `ServerPlayer.step_credit` gains one each server tick (capped at `MAX_STEP_CREDIT = 12`) and each input simulated spends one; a tick steps at most `MAX_INTENTS_PER_TICK = 4` inputs. A tick with nothing queued (the client's frame hitched, or the network bunched its packets) therefore banks its step, and when the late inputs arrive together they catch up at up to four a tick instead of standing in the queue as latency or overflowing it. Over any `n` ticks a body takes at most `n + 12` steps, each still held to the per-step speed cap (`MAX_HORIZONTAL_PER_TICK`, about 1.63 blocks): a client flooding inputs still moves one step a tick, and withholding inputs to bank steps buys a burst no longer than the time it stood still.
- The queue is bounded (one pending + `MAX_QUEUED_INTENTS = 12`, room for one client frame's catch-up — `game_loop` runs at most 10 ticks a frame — with spare; overflow drops the oldest). A dropped input's `toggle_flight` is carried (XOR) into the next queued one: flight state is not on the wire, so the client could never learn back a toggle the server lost. Inputs past the server's 10-packets-a-tick read budget are not lost (FU1, §11.2a): they wait for the next tick, in order, so a burst of more than ten (a network stall, two catch-up frames landing together) is still simulated input by input on the steps the stall banked, and the acknowledgement reaches the newest (tested: twelve at once, no correction). Remaining loss, by design: a body still takes at most `n + 12` steps in `n` ticks, so after a hitch longer than the 12 banked steps the queue overflows (oldest dropped) and the joiner is corrected (snap) once — movement only; the edits, health changes and chunk reports those inputs carry are all read, and so is every action packet.
- **Terrain ahead of a joiner (owning `--no-lend` LAN / online host; a lending host's client streamer anchors on its joiners instead — "Hosted mode — the host lends its world").** An owning host's `loaded_columns` is the area round where hosting began plus the 3×3 at each joiner's spawn, so its joiners used to meet an invisible wall at that area's edge. Before the bodies step each tick, `GameServer::refill_columns_round_simulated_players` generates (via `ensure_column_loaded`, the join-spawn path) the unloaded columns of the 3×3 round every server-simulated body in the world, nearest first across all bodies, at most `column_refill_per_tick` a tick in all — `HOST_COLUMN_REFILL_PER_TICK = 2` on an owning server with local players, `0` (off) on a lending host and on a dedicated server, which streams round every player instead (Phase B1, Spec 01 §4.1.2). A column is loaded through the streamers' shared terrain step (`ColumnSims::load_terrain`: restore-else-generate, light, fluid/fire; no wildlife on a host's server). The 3×3 keeps at least a column's width (16 blocks; 14+ ticks at fly-sprint) of lead, enough at two columns a tick. A column generated here is generated from the seed: edits the host made while the server had that column unloaded are not in it (they were refused as `Unloaded`).
- **Edge of the server's terrain (a backstop: a host refills and the dedicated server streams ahead of every body, so it is reached only when a body outruns them):** a step that would still end in a column outside `GameServer.loaded_columns` (the set edit validation already uses — a dedicated server's edge, or a host's refill budget spent) is refused **sideways only**: x/z position and x/z velocity revert, height and vertical speed stand, so the body stops at the edge like a wall but a jump or fall against it carries on (reverting y too left a joiner hanging in mid-air for as long as it pushed). Not "has a chunk": generating a column writes sparse chunks into its neighbours.

**Client** (`prediction.rs`, `OwnPrediction`; glue in `game_loop.rs` `network_send_input` / `network_receive`):

1. Every input sent is recorded (bounded, 128) as exactly what the server will simulate (`from_input_packet`, yaw, pitch) plus the body state after this client's step (position, velocity, `on_ground`, `flying`, `in_water`). **One counter:** the record's sequence number is the one `RemoteClient::send_input` stamped on the wire and returns (`OwnPrediction::send`); the connection counts from **1** (0 is the server's "nothing received" sentinel, `input_tick_is_fresh`) and restarts with each connection. `GameState.net_send_seq` (process-wide, never reset, also counting while hosting) only numbers the host's own loopback input — recording under it put every ack one off in a fresh process and matched none after an earlier host or join in the same process, so reconcile skipped for good. A sequence number not after the newest held one starts a new history (a new connection).
2. On each `StateUpdate` the client takes its **own** `PlayerState` — its position here (its health since v68: §5.3.2) — and `last_acked_input`. Older records are dropped. If `|server − recorded(ack)| ≤ 0.001` block the two agree and nothing changes.
3. Otherwise it rebases: position = the server's, the rest from its own record of that step (the server sends position only), then replays every unacknowledged input through `Player::tick` on its own world, rewriting the records as it goes (so the same update again agrees). If the replayed position is more than **1 block** from the predicted one it **snaps**; otherwise the body takes the corrected state at once and the difference becomes a camera-only offset that decays ×0.6 per tick (`slot.camera.position = eye_pos() + offset`). The physics body never holds a position part-way between two states, so a correction cannot embed it in a wall. Fall bookkeeping (`fall_distance`, `pending_landing`) is left alone so a replayed landing never hurts twice.
4. Measured in `test_integration/position_truth.rs` (real `HostedServer`, channel transport, arena built identically in both worlds): over walking, sprinting, jumping, walking into a wall, crouching along it, walking off a 5-block ledge and swimming, with zero and with three ticks of delivery latency, and with inputs bunched two per tick, the server and the prediction agree to **< 1e-4 block at every acknowledged input** and reconciliation corrects nothing. The same holds through a real `RemoteClient` (its own wire numbering, junk in the caller's `tick`) across two joins in one process — with the acks confirming records, not merely skipped — and through a client frame hitch that sends ten inputs at once. A server teleport of 5 blocks snaps; a 0.3-block nudge glides and settles.
5. **Riding (D2c-1).** The client sends its real movement axes, sneak and jump while seated. It acknowledges inputs without predicting its body, follows the mirrored mount's seat, and always snaps onto the server's body on dismount, replaying in-flight inputs even when the acknowledged seat agrees or its record is unavailable (including ack zero). The transition clears camera smoothing and infers footing without changing the server baseline, so a void dismount falls rather than jumping from a synthetic grounded seat. `own_riding` carries forced dismounts too. Server pushes follow the seated body (§4.2h).

Not reconciled / known divergence (each shows as a correction, which is the honest outcome):

- **Rubber Boots**: the server keeps no armour for a joiner (Phase C), so a joined client predicts with `sprint_boots_mult = 1.0` (BRIDGE in `game_loop.rs` `tick`) — joiners get no boots bonus until armour is server-side.
- Terrain the joiner's own world has and the server's lacks (or the reverse) until B2's chunk push.
- **Mob push-out and knockback** come from the server's mobs, on the server's body (`push_player_from_entities` and `hostile_melee_tick` in `GameServer::tick`); since D2a (v68) the joiner has no mobs of its own and does not predict either, so a shove or a hit's knockback shows as a correction.
- **Self-teleports are refused for a joiner.** A waypoint jump (map screen, creative) shows the toast "Teleporting isn't available when you've joined someone else's world yet." and `/waypoint tp` returns the same error (a joiner's commands run below op, `world_exit::local_command_op_level`; `/tp` is op-only already). A client-only jump would only be put back by the server; the server takes no teleport from a client yet.
- Velocity and flight are not on the wire. Open question: add an own-body block (velocity, flags) to the per-client `StateUpdate` if live two-machine tests show replay drift.

**Spawn**: one function, `HostedServer::join_spawn`, decides where a joiner starts (§4.2b) — beside the host's slot 0 (+3 on x) when the host has a local player — with the 3×3 columns round it generated if not loaded, since a host that walked far from where hosting began is outside the server's loaded area and a body cannot step there — otherwise (a dedicated server) the world's spawn point `GameServer::world_spawn`: the 3×3 columns round the origin are generated first if not loaded, then the same rule a fresh single-player world places its player by (`chunk_stream::world_spawn_point`: the fixed floor on flat/Workshop worlds, else `find_surface_spawn` round the origin). Replaces the fixed `(0.5, 80, 0.5)` sky spawn (the former `world_spawn()` BRIDGE), and every joiner on a dedicated server now starts there (not beside the first joiner). The server body and its `spawn_pos` start at that value, `JoinAccept` sends it, and the joiner places itself exactly there (any local spawn preference is cleared for a joined session).

**The host's own local slots are position-trusted by design, not debt**: a local slot is a player at the host's own machine, and the host *is* the authority's machine — simulating its input there buys no authority. Their `InputPacket.x/y/z` is applied as sent, and the host client never applies its own `PlayerState`.

**Loading screen**: while a signed join waits for the player's signer (a phone approving), the Loading screen shows "Waiting for your signer to approve…" under the bar (A2's join timeout is unchanged).

#### 5.3.2 As built: a joiner's own health and hunger (MP-D2a, protocol v68; C2a, v73)

A joiner's health is the server's, and every source that can change it is
either landed on the server-held body or reported by the client — never both.
Since C2a its hunger is the server's too, and every heal:

| Source | Who applies it to a joiner |
|---|---|
| Fall, drowning | Server (`tick_player_survival`, as before) |
| Hostile melee (`Hostile` contact), lava / fire contact | Server (`tick_player_hazards`, §4.2c) |
| Keg blast | Server (`explosion::apply_joiner_blast_damage`, §4.2c) |
| Hunger drain, natural regen, starvation, poison | Server (C2a): the joiner's metabolism, `PlayerCombat::tick_metabolism` in `GameServer::tick`; its hunger reaches it as `StateUpdatePacket.own_hunger` |
| Eating | Server (C2a): an `ItemAction::Eat` request, fed and healed on the server body (§4.2f) |
| Bee sting, goat charge, shark bite (species AI) | Server body, through `GameServer::land_hit_on_joiner`, from a lending host's client species AI (§4.2c, v70); a dedicated server runs no species AI (D4) |
| Nostrich kick-back | Server (`HostedServer::land_joiner_swing`, answering the joiner's own swing, §4.2d) |
| Sleeping | Server (C2a): an `ItemAction::Sleep` request — the server spawn point and a full heal, once a night; the night is not skipped (§4.2f) |
| Respawn | Server (`respawn_player`, full health and hunger, MP-A3); the client's own respawn reset is overwritten by it |
| `/kill`, `/heal` | Nobody: op-only, and a joiner is never op in someone else's world (`local_command_op_level`). Were one to run (command sync is not built), `/heal` heals only the joiner's own view: a reported heal counts as nothing (C2a), so it lasts until the input carrying it is acknowledged |

The server sends the result in the joiner's own `PlayerState.health`. The
joiner's client no longer applies the server's hits: it still runs
`survival::survival_hits` on its predicted body (breath, for the bubbles) but
drops the hits, and skips its own lava/fire, hostile and blast passes.

Whatever the joiner's client still changes on its own health rides
`InputPacket.health_delta` (its net change since the previous input); the
server adds it to its copy (clamped to max health; a loss takes no i-frames
and records no cause) when it **simulates** that input
(`tick_player_physics`), so the `StateUpdate` acknowledging the input
(`last_acked_input`) already contains it. **Since C2a the server takes a loss
only** (`server::sanitise_reported_health_change`): a reported heal, or a
non-finite value, counts as zero. Before C2a the client owned natural regen,
starvation, poison and eating and a heal was capped per input at
`MAX_REPORTED_HEAL_PER_INPUT` (the best food plus a regen pulse, 15 HP) —
deleted with C2a: every heal a joiner can make is now the server's (table
above), so none is believed. A loss is never capped. A dropped input's delta
is carried into the next queued one (like its flight toggle).

**Every client-side heal on a joined client, and where it lives now (C2a):**
regen and poison (`tick_metabolism`) and starvation run on the server (the
joined client runs only `tick_timers`); eating and the bed heal are requests
(§4.2f); the creative reset is `PlayerCombat::keep_creative_whole`, which the
server applies to a creative joiner's body too; the client's respawn reset is
the server's `Respawned` (and is never reported: a death resets the
bookkeeping); an op's `/heal` must not stick, and doesn't (above); a save's
health restored at load is set before the first send, so it is never reported
either.

**A verified reconnect restores gameplay state (v87).** Health, hunger and bed spawn are restored after `enter_world`; the body returns to where it left if a body can stand there, and the slept-tonight mark holds under the same calendar, across a restart too (§4.2i). Guests remain ephemeral (§4.2i).

**A reported loss that kills sends `Died`.** A client that computes its own
death reports it as `InputPacket.health <= 0` (below), never as a delta: its
pending change is zero while dead. So a delta only kills a body the server
holds **lower than its client knew** — a hit the server landed is still on its
way to the client (a zombie bite, then the client's own poison tick before
the bite's `StateUpdate` arrives). That death keeps its `just_died` one-shot
and `HostedServer` sends `Died` (`DiedOf` since v70, §4.2b); swallowing it left the joiner alive
on its own screen with every input dropped (review D2a HIGH-1). The same
race can make a non-lethal source (Normal's starvation, poison) the last
straw after a server hit — the death is the hit's and the report's together.

**The server runs every joiner's metabolism (C2a).** `GameServer::tick` runs
`PlayerCombat::tick_metabolism` — the pure method the client runs — for every
server-simulated body that is in the world and alive, with the starvation
floor from the server's own difficulty (`Difficulty::rules`, the client's
table: Easy 10 HP, Normal 1, Hard 0, Peaceful ½). Starvation on Hard kills the
body; that death is the server's and goes out as `DiedOf { Starvation }`, like
its other hazard deaths. In a creative world the body is kept whole every tick
(`PlayerCombat::keep_creative_whole`, the client's own creative rule, shared).
The joined client runs only `tick_timers` and writes `own_hunger` into its
slot on every `StateUpdate`. A **host's local slot** still runs `tick_timers`
only: it is health-trusted — its client runs its metabolism and writes the
health with every input, and its hunger is never sent, so a server-side drain
would starve the copy within minutes and, on Hard, kill it for good, after
which mob spawning and plate power stop seeing that player (review D2a
MEDIUM-1). Hunger is saved as before (`try_save` writes `combat.hunger`).

**Client bookkeeping (`health_sync::OwnHealth`, `network_send_input` /
`network_receive`):** each reported change is kept under the sequence number
its input went out with until acknowledged; the bar shows the server's value
plus the unacknowledged changes, plus anything changed since the last send
(a change made in frame-time input handling lands between a tick's send and
the next frame's apply). A server value below what the client showed flashes the
hurt vignette. A server value of **zero is never applied** and nothing changes
while the client is dead: the server's own deaths and revivals arrive as
`Died` / `Respawned` (§4.2b) — after a local Respawn the server still reports
the dead body's zero for a round trip, and taking it would make the next input
report a death and kill the respawned body. `Respawned` and a death reset the
bookkeeping, so a respawn's jump to full health is never reported as a heal.

**Zero is dead (review D2a HIGH-2).** A positive server value plus the
client's own unapplied losses can sum to zero (the race above, seen from the
client). `apply_server` then reports `died`, and the client enters its death
screen (`PlayerCombat::die`) rather than standing at 0 HP alive — a living
client never holds zero health, so the zero its next input reports is always
a death it knows. The server's copy dies too, consistent with the MP-A3 flow
(dead on the server until `PacketType::Respawn`): either from the in-flight
loss (with a `Died`) or from that zero-health report. That `Died` reaches a
client that already took the death. **A `Died` arriving while the client's own
`Respawn` is unanswered is dropped** (`RemoteClient::poll`, review D2a-verify
N1): the stream is ordered, and the server answers `Respawned` before it can
kill the new body, so any death before that answer is the previous life's —
taken, it would kill the quickly-respawned client a second time. A death after
`Respawned` is a new one and is taken. A client that missed the death (still
alive, no Respawn sent) takes it as before. **Server-side guard:** `report_player_death` runs when the packet is
received, ahead of the inputs still queued; when the health changes queued
behind it would themselves take the body to zero, the death is theirs — a
body reported at zero by `health_delta`. Since v86, the once-per-death hook
handles either report regardless of `just_died` and sends one `DiedOf` plus
InventorySync; the client's pending-respawn guard still drops old-life echoes.

Closed in v70 (MP-D2b): a server-side death names its cause (`DiedOf`), and
server-landed hits wear the joiner's armour (`ArmourWorn`, §4.2c). A death the
server records from a reported change (`health_delta`) names the last hit the
body took.

Closed in C2a (v73): a reported heal is no longer believed, and hunger is
server-side. Not closed: a modified client can still report armour it doesn't
wear (armour reduction is capped at 80%, `armour::damage_after_armour`), and
the food an `Eat` claims is its word until the shadow inventory is enforced
(C3; a shortfall is log-only) — closing those needs a server-side inventory.

### 5.4 Block Prediction

When the client sends a `BlockAction` (place or break):

1. The client immediately applies the change to its local chunk cache and renders it.
2. The client tags this prediction with the tick number.
3. When the server responds with a `BlockChange` that includes `flags = 0x01` (client-predicted), the client confirms its prediction.
4. If the server never confirms within 1 second, or sends a different block state for that position, the client **reverts** the prediction and applies the server's authoritative state.
5. If the server rejects the action (e.g., anti-cheat, out of range), it sends a `BlockChange` with the original block at that position, causing the client to revert.

### 5.5 High-Latency Handling

For players with RTT > 200ms:

- The input redundancy window is expanded to 4 ticks (from 2).
- The server applies input up to 200ms in the past without rejection (lag compensation window).
- The client increases its prediction buffer depth.
- Block placement uses **optimistic locking**: the client shows the placement immediately but renders a subtle visual indicator (e.g., slight transparency) until server confirmation.

---

## 6. Bandwidth Budget

### 6.1 Targets

| Direction | Target | Hard Limit |
|-----------|--------|------------|
| Server -> Client (downstream) | 50-80 KB/s steady state | 120 KB/s burst (initial chunk load) |
| Client -> Server (upstream) | 3-5 KB/s steady state | 10 KB/s burst |
| Server -> Spectator (downstream) | 5-15 KB/s steady state | 30 KB/s burst |

### 6.2 Downstream Budget Breakdown (per interactive player)

| Category | Budget | Packet Rate | Typical Size |
|----------|--------|-------------|--------------|
| Entity state updates | 15-25 KB/s | 20/sec (every tick) | 750-1250 bytes/tick |
| Chunk streaming | 20-40 KB/s | 10-20 chunks/sec | 200-800 bytes/chunk |
| Block changes | 1-5 KB/s | Bursty | 20 bytes/change |
| Player state | 0.5 KB/s | 2/sec | 250 bytes |
| Chat and UI | 0.5 KB/s | Sporadic | Variable |
| Protocol overhead | 2-5 KB/s | All packets | 8 bytes header + 16 bytes AEAD |
| **Total** | **~50-80 KB/s** | | |

### 6.3 Upstream Budget Breakdown (per interactive player)

| Category | Budget | Packet Rate | Typical Size |
|----------|--------|-------------|--------------|
| Input packets | 0.9 KB/s | 20/sec | 46 bytes |
| Block actions | 0.1-0.5 KB/s | Sporadic | 25 bytes |
| Chat | 0.1 KB/s | Sporadic | Variable |
| Chunk requests | Rare | Rare | 16 bytes |
| Protocol overhead | 1-2 KB/s | All packets | 8 bytes header + 16 bytes AEAD |
| **Total** | **~3-5 KB/s** | | |

### 6.4 Prioritisation

When the downstream budget is constrained (congestion, slow link), the server applies strict priority ordering:

```
Priority 1 (never dropped):  Player's own state corrections, block confirmations
Priority 2 (reduced rate):   Nearby entity updates (Tier 1-2)
Priority 3 (throttled):      Distant entity updates (Tier 3-4)
Priority 4 (deferred):       Chunk streaming (slowed, not dropped)
Priority 5 (dropped first):  Cosmetic updates (particle effects, ambient sounds)
```

### 6.5 Bandwidth Adaptation

The server monitors per-client packet loss and RTT to estimate link quality:

```rust
enum LinkQuality {
    Excellent,  // <2% loss, <50ms RTT  -> full bandwidth
    Good,       // <5% loss, <100ms RTT -> 90% bandwidth
    Fair,       // <10% loss, <200ms RTT -> 70% bandwidth
    Poor,       // <20% loss, <400ms RTT -> 50% bandwidth, reduce view distance
    Critical,   // >20% loss or >400ms RTT -> minimum viable (own state only)
}
```

When link quality degrades:

- Entity update frequency is reduced (skip Tier 3-4 updates).
- Chunk streaming rate is halved.
- View distance is reduced server-side (fewer entities in interest area).
- The client is notified of the reduced view distance so it can adjust rendering.

---

## 7. Tick Synchronisation

### 7.1 Server Tick Rate

- **Default tick rate**: 20 ticks per second (50ms per tick).
- This matches Minecraft's proven tick rate and provides a good balance between responsiveness and server cost.
- The tick rate is announced to clients in the `WorldInfo` packet and is fixed for the lifetime of a world instance.
- Future: support 30 ticks/sec for combat-focused servers (configurable per world).

### 7.2 Tick Numbering

- Server ticks are numbered with a wrapping `u16` counter (0-65535).
- At 20 ticks/sec, this wraps every ~54 minutes. Wrapping is handled identically to sequence number wrapping (signed half-space comparison).
- Every `EntityState` and `BlockChange` packet includes the server tick number, allowing clients to place updates in the correct temporal context.

### 7.3 Clock Synchronisation

The client needs to know the current server tick to correctly timestamp its input and perform prediction. Exact wall-clock sync is not required — only tick-level alignment.

#### TimeSync Protocol

```
TimeSync payload (Server -> Client):
  [16] server_tick (u16)
  [32] server_timestamp_ms (u32, milliseconds since server start, wrapping)
  [16] client_ping_seq (u16, echo of client's last Ping sequence number)
  [32] client_ping_timestamp_ms (u32, echo of client's timestamp from Ping)
```

Procedure:

1. The client sends a `Ping` packet containing its local timestamp every **500ms**.
2. The server responds with `TimeSync` echoing the client's timestamp and including the current server tick.
3. The client computes: `RTT = local_now - echoed_timestamp`. `one_way_delay = RTT / 2` (assumption: symmetric).
4. The client computes: `server_tick_now = echoed_server_tick + (one_way_delay / tick_duration)`.
5. The client maintains a smoothed `tick_offset` (difference between its local tick counter and the server's) using an exponential moving average over the last 8 samples.

This gives the client tick-level accuracy (+-1 tick) within a few seconds of connecting, which is sufficient for prediction and interpolation.

### 7.4 Client Interpolation

Clients render entities at a position **interpolated between the two most recent server states**, with a deliberate **interpolation delay** of 2-3 ticks (100-150ms at 20 ticks/sec):

```
Render time = current_server_tick - interpolation_buffer

For each entity:
  state_a = last state with tick <= render_time
  state_b = first state with tick > render_time
  t = (render_time - state_a.tick) / (state_b.tick - state_a.tick)
  rendered_position = lerp(state_a.position, state_b.position, t)
  rendered_rotation = slerp(state_a.rotation, state_b.rotation, t)
```

The interpolation buffer absorbs jitter. If a state update is missed (packet loss), the client **extrapolates** the last known velocity for up to 200ms before freezing the entity in place.

The player's own entity is **never interpolated** — it uses the predicted position from Section 5 for zero-latency responsiveness.

---

## 8. Spectator Protocol

### 8.1 Design Goals

Spectators are non-interactive observers. They must be dramatically cheaper than interactive players to support event scenarios with 500-10,000+ spectators. Target: **10x-20x more spectators per server than interactive players** at equal bandwidth cost.

### 8.2 Spectator Tiers

| Tier | Max Spectators | Update Rate | Data Fidelity | Bandwidth |
|------|---------------|-------------|---------------|-----------|
| **Close Spectator** | 50 | 10/sec | Full entity state, partial chunks | ~20 KB/s |
| **Standard Spectator** | 500 | 4/sec | Aggregated entity state, no chunks | ~8 KB/s |
| **Mass Spectator** | 10,000+ | 1/sec | Snapshot-only (keyframes) | ~3 KB/s |

The server assigns spectators to tiers based on total spectator count and server capacity.

### 8.3 Spectator Snapshot Format

Instead of per-entity delta updates, spectators receive **snapshots** — a compressed keyframe of visible state:

```
SpectatorSnapshot payload:
  [16] server_tick
  [8]  snapshot_type (0 = full, 1 = delta from previous snapshot)
  [16] region_x, region_z (which area of the world this covers)
  [8]  entity_count
  Per entity (simplified):
    [16] entity_id
    [32] x (absolute, fixed-point, reduced precision: 1/16 block)
    [32] z (absolute, fixed-point, reduced precision: 1/16 block)
    [16] y (absolute, reduced precision: 1/4 block)
    [8]  yaw (coarse: 16 directions)
    [8]  entity_type
    [8]  action_state (idle, walking, mining, etc.)
  [var] notable_events (block explosions, chat highlights, etc.)
```

Compared to interactive entity updates:
- Position precision reduced from 1/256 block to 1/16 block (saves ~40% per entity).
- No pitch, no animation blending, no per-tick deltas.
- Entities outside a defined "camera region" are culled entirely.

### 8.4 Spectator-Specific Optimisations

1. **No chunk streaming**: Spectators do not receive raw chunk data. The client renders a pre-baked low-LOD mesh or uses a cached world snapshot from the CDN.
2. **No input processing**: Server never reads input from spectators (saves per-tick CPU).
3. **Batched multicast**: For Standard and Mass tiers, the server computes **one** snapshot per tier per tick and sends the identical bytes to all spectators in that tier. This makes the per-spectator marginal CPU cost near zero — only the network send syscall scales.
4. **Spectator gateway**: For 1,000+ spectators, a dedicated **spectator relay** process sits between the game server and spectators. The game server sends one snapshot stream to the relay; the relay fans it out. This keeps the game server's network I/O bounded regardless of spectator count.

```
Game Server  --[1 stream]-->  Spectator Relay  --[N streams]--> Spectators
                               (separate process/container)
```

### 8.5 Spectator Bandwidth Model

For a 10,000-spectator event:

```
Game server egress to relay:     ~10 KB/s (single snapshot stream)
Relay egress (mass tier):        10,000 * 3 KB/s = ~30 MB/s
Relay egress (standard tier):      500 * 8 KB/s = ~4 MB/s

Total relay egress:              ~34 MB/s
Cost at $0.09/GB:               ~$0.003/sec = ~$10.80/hour
```

Compare to 10,000 interactive players at 80 KB/s each: 800 MB/s = ~$260/hour. The spectator model is **~24x cheaper**.

---

## 9. Connection Lifecycle

### 9.1 Full Lifecycle

```mermaid
stateDiagram-v2
    [*] --> Connecting: Client opens transport
    Connecting --> Authenticating: Transport established
    Authenticating --> Loading: Auth success
    Authenticating --> Disconnected: Auth failure
    Loading --> Playing: Essential chunks loaded
    Playing --> Disconnected: Client disconnect / timeout
    Playing --> Reconnecting: Connection lost (client-side)
    Reconnecting --> Loading: Session token valid
    Reconnecting --> Disconnected: Token expired / invalid
    Disconnected --> [*]
```

### 9.2 State Details

**Connecting** (0-2 seconds):
- Transport layer handshake (Noise IK for UDP, WebRTC signalling + DTLS for web).
- If handshake does not complete within 5 seconds, abort.

**Authenticating** (0-1 second):
- Client sends `AuthRequest` containing a server-local password for personal-tier. *(A platform-issued JWT from a session directory/matchmaker was in the original design and is retired; see below.)*
- **RETIRED (do not build):** the platform JWT / session-directory / matchmaker path is retired — AxeNStax operates no matchmaker, session directory or platform auth service (that would make it the operator of a regulated service). Worlds are self-hosted; discovery is LAN, opt-in self-published Nostr announce, or direct address; identity is a Signet-signed auth event verified by the host (see §1.8 / §1.9 and `docs/foundations/2026-04-20-engine-signet-auth.md`). Only the server-local-password case above is current design.
- Server validates the token, checks ban lists, checks capacity.
- Server responds with `AuthResponse` containing the session token and server configuration.
- If the server is full, the response includes a `ServerFull` reason code.

**Loading** (1-10 seconds):
- Client sends `ClientReady` (protocol version, render distance, capabilities).
- Server sends `WorldInfo`, `PlayerState`, and begins `ChunkData` streaming.
- The client signals readiness when it has loaded a minimum set of chunks (the 3x3x3 chunks surrounding the player, 27 chunks). The server tracks this implicitly by counting sent chunks.
- During Loading, the player's entity is not visible to other players.

**Playing**:
- Full bidirectional game traffic.
- The server sends `EntityState` every tick, `ChunkData` as needed, `BlockChange` on mutations.
- The client sends `Input` every tick, `BlockAction` on player actions, `Chat` on messages.

**Disconnected**:
- On graceful disconnect: client sends `Disconnect` packet, server removes player entity, persists state.
- On timeout: server detects no packets received for **10 seconds** (200 missed ticks). Server persists state and removes the player entity.
- Mid-action handling: if the player was in the middle of breaking a block, the action is cancelled. If an inventory transaction was in progress, it is rolled back. The server never commits a partial action.

### 9.3 Reconnection

If a client disconnects and reconnects within the session token's 5-minute validity window:

1. Client opens a new transport connection.
2. Client sends `AuthRequest` with the previous session token (instead of a platform JWT).
3. Server recognises the session token, restores the player to their last persisted state.
4. Server skips the full `WorldInfo` exchange and sends only a `PlayerState` resync.
5. Chunk streaming resumes — chunks the client already had are not re-sent (the server tracks the client's chunk cache state, and on reconnect it conservatively re-sends the immediate vicinity only).

If the session token has expired, the client must re-authenticate with a fresh platform JWT.

### 9.4 Graceful Shutdown

When the server is shutting down (maintenance, scaling down):

1. Server sends a `Disconnect` with reason `ServerShutdown` to all clients, including a redirect URL/address if the world is being migrated.
2. Server waits up to **5 seconds** for clients to acknowledge.
3. Server persists all world state.
4. Server closes all transport listeners.
5. Clients receiving `ServerShutdown` with a redirect attempt automatic reconnection to the new address.

### 9.5 Client Session Lifecycle (as built, 2026-09-28 — no wire change; review-W3 fixes same day)

The engine client leaves a world through exactly one function, `GameState::leave_world(SaveChoice, ExitTo)` (`game/engine/src/world_exit.rs`). Save & Quit, Quit without saving, the Trial Leave button, both end cards, the skin-paint hop to the Workshop, an in-world arena launch, the window-close button and a failed/closed joined connection all call it. It (1) saves only when the choice is Save and the live world is the player's own (`Local`) or an arena, never a joined one; (2) flushes the global wardrobe; (3) sends `Disconnect` and drops the `RemoteClient`, drops the `HostedServer`, and stops online hosting (rendezvous, UPnP lease, bearer) — on both targets, since a browser joiner also holds a `RemoteClient`; (4) clears the session overlays (scenario, Trial, remote players/items) and cancels anything queued to fire in the lobby (a queued arena launch, the skin-paint hop, the `/we` broadcast queue); (5) goes to `ExitTo::Lobby` or `ExitTo::Quit`. Only a Quit (pause-menu quit buttons, window close) dead-ends a showcase kiosk on its exit screen; the J-board arena hop, Leave Trial and the end cards return to the kiosk's lobby.

- **Save choices and the crash copy.** `Save` writes the world; `Discard` is the player's explicit "Quit without saving" and also drops the crash-recovery autosave; `Abandon` writes nothing and touches nothing. The autosave is cleared only once a save's `world.dat` has committed (Spec 02 §8.4: dropped at the commit point, and the client opens an autosave first only when it is newer than `world.dat`, so a stale one can't roll the fresh save back) or on `Discard` when nothing makes it precious (`world_exit::SessionSaves`) — never by a window close that saved nothing, a save that failed before its commit, or a dropped connection. Before this, the Trial and skin-paint exits left the hosted server and the joined client running into the next world, whose edits then crossed between the two.

- **Live world.** `GameState.live_world` is set at the Loading→Playing hand-off (`Local` / `Arena` / `Joined`) and cleared by every exit and by `reset_for_world_change`. The close button saves when it is `Local` or `Arena` and the mode is Playing/Paused (Satori Rush is a resumable arena; closing it used to throw the run away and delete its crash copy) — never from the lobby, mid-load, after a discard, or joined; otherwise it `Abandon`s.
- **A joined session is never persisted locally.** No autosave, no close-save, no Save, no ledger/genesis/difficulty meta writes, no replay snapshot; `begin_load` never reads a local save for it and the lobby's load block uses a blank `WorldMeta`, so an old `worlds/remote_game/` folder (written by earlier builds; left on disk) can never seed a join.
- **Joiner privilege.** Commands typed on a joined client dispatch at `OpLevel::None` (`/help` and other non-op commands work; `/give`, `/gamemode`, `/scenario`, `/trial` … are refused — `/trial` is op-only because a Race teleports and places beacons locally and a Challenge can grant a kit). The pause menu's Switch to Creative is hidden and refused in a joined world, and never writes a `remote_game` meta.
- **Session end.** `ClientTransport::is_closed` reports a link gone for good (QUIC/native WS: the bridge thread has returned; browser WS: `onclose`). `RemoteClient::poll` reads it before draining, so a host's last packet (a kick's `JoinReject` reason) wins; otherwise the session fails as "Disconnected from host" (or "Couldn't reach the host" before the join completed). Two things refine the otherwise: a host that said why it let the player go (Fray's `DisconnectReason::KickedWith`, kept by the Fray transport and read through `ClientTransport::close_text`) has its sentence shown instead, joining or in the world, and a link that closes while the join waits on the player's signer says "Your signer didn't approve in time; try again." when the host said nothing (a host's refusal of exactly "Join timed out" while the signer is awaited says it too; a current host sends that sentence itself). A join over Fray that ends before it is seated shows the host's sentence the same way; an invite join folds a plain kick into the one unreachable sentence but still shows a sentence the host gave. A Keep tells the player the world restarted, that it is too busy to open the world, that the world couldn't start, or that the signer didn't approve in time; an older Keep says nothing and the older words stand. The game loop then runs `leave_world(Discard, Lobby)` and shows the reason as a lobby banner (`MenuState.notice`). Server-side validation of joiner edits is separate.
- **Clock.** The host pushes its clock into its hosted server every tick (`hs.server.world_time = self.world_time`, like weather), so `/time`, `/time speed` and sleeping reach the server's mob spawning; joiners adopt `StateUpdate.world_time` every update, giving one shared day/night cycle.
- **Host-side region edits.** `/we` returns every changed cell; the host applies them to `hs.server.world` via `apply_remote_block_change` and queues the cells on `GameState.region_broadcast_queue` (not on `pending_block_changes`, whose per-tick budget of 4 and reach gate would drop a region). Each host tick drains at most `worldedit::REGION_BROADCAST_BATCH` (1024) of them, in order, into the server's broadcast list, valued from the server's world at send time — a single StateUpdate over `MAX_PACKET_SIZE` (64 KiB, ~4,300 cells) was silently dropped whole by every joiner, and reading the current value means a later edit to a queued cell is never undone. (Since 2026-10-06 every client's outbox splits and paces StateUpdates itself — "Bounded StateUpdates" below — so the batch is pacing, no longer the only protection.) `/killall` also clears the server's mob sim.
- **Split-screen.** A second local seat is refused while hosting or joined (only slot 0 sends input). A split-screen save loaded for hosting keeps its seats: the host's server grows a position-synced local slot for each on the first hosted tick (`HostedServer::sync_local_slots`; no input, no sign-in or chat of their own).
- **Skin-paint hop.** The hop to the Workshop now does a full `save_world` (it was `autosave_world`), so after it "Quit without saving" can no longer revert changes made before the hop.
- **JoinAccept clock.** A joiner adopts `JoinAccept.world_time` at once, so the sky doesn't jump on the first StateUpdate.
- **JoinAccept world (v65, T2-9).** The joiner's loading screen waits for `JoinAccept` (`GameState::await_joined_world` → `remote_client::join_gate`) and builds the joined world from it before `begin_load` generates a single column: seed → `biome_gen`, `world_rules` → `World::apply_meta_rules` + the explosives / fire-spread caches, spawn → player 0 (`GameState.pending_join_spawn`, consumed by `begin_load`, which pre-generates 5×5 columns around it and builds the load queue there). Play mode and difficulty still apply on the first Playing frame (`network_receive`). A `worldgen_version` other than ours toasts and logs (see the v65 entry).

---

## 10. Protocol Versioning

### 10.1 Version Number

The protocol version is a single integer (as built a `u32`, `PROTOCOL_VERSION`; originally specified as `u16`), starting at `1`. It is incremented whenever a breaking change is made to packet formats, header structure, or semantics.

### 10.2 Version Negotiation

Version negotiation occurs during the `ClientReady` / `WorldInfo` exchange:

```
ClientReady includes:
  [16] protocol_version_min (oldest version the client supports)
  [16] protocol_version_max (newest version the client supports)

WorldInfo includes:
  [16] protocol_version (the version selected by the server)
```

The server selects the highest version that both sides support. If there is no overlap, the server responds with `Disconnect` reason `IncompatibleProtocol`.

### 10.3 Backwards Compatibility Policy

- **Patch versions** (e.g., adding a new optional field to an existing packet that old clients can ignore): do not increment the protocol version. Use feature flags in `ClientReady` capabilities instead.
- **Minor breaking changes** (e.g., new required packet type): increment the protocol version. Servers should support the current and previous protocol version simultaneously for a transition period of at least **30 days**.
- **Major breaking changes** (e.g., header restructure): increment the protocol version. No backwards compatibility is guaranteed. Clients must update.

### 10.4 Feature Flags

The `ClientReady` packet includes a 64-bit feature flags bitfield:

```
Bit 0:  supports_spectator_mode
Bit 1:  supports_voice_proximity (future)
Bit 2:  supports_extended_block_ids (>65535 block types)
Bit 3:  supports_entity_animation_v2
Bits 4-63: reserved
```

The server uses these flags to conditionally enable features without requiring a protocol version bump.

---

## 11. Anti-DDoS and Security

### 11.1 Connection Cookies (Stateless Challenge-Response)

To prevent the server from allocating state for spoofed source addresses, the first packet exchange uses a stateless cookie:

```
Client -> Server:  ConnectionRequest (no state allocated on server)
Server -> Client:  ConnectionChallenge { cookie: HMAC(server_secret, client_addr, timestamp) }
Client -> Server:  ConnectionResponse { cookie, [begin Noise handshake] }
```

The server only allocates connection state after receiving a valid cookie, proving the client can receive packets at its claimed address. The cookie is valid for **10 seconds**.

The HMAC key rotates every 60 seconds (the server accepts cookies signed with the current or previous key).

### 11.2 Rate Limiting

| Layer | Limit | Action |
|-------|-------|--------|
| Per-IP packet rate | 100 packets/sec | Drop excess, no response |
| Per-IP new connection rate | 3 connections/sec | Drop excess, no response |
| Per-IP bandwidth | 50 KB/s inbound | Drop excess, no response |
| Per-connection packet rate | 40 packets/sec (clients should send ~20-25) | Warn, then disconnect |
| Per-connection reliable flood | 200 unacked reliable packets | Disconnect |
| Global new connection rate | 50 connections/sec (configurable) | Queue excess, respond with `ServerBusy` |

Rate limiting is applied **before** any decryption or packet parsing to minimise CPU cost of attack traffic.

### 11.2a As built: the per-client inbound budget (FU1 + FU3 + FU4a, 2026-10-07 — NO wire change)

The table above is the design. What the server actually bounds, per client per
tick (`HostedServer::process_inbound_packets`, `transport::InboundQueue`,
`edit_queue::EditQueue`):

- **Read budget: `MAX_PACKETS_PER_TICK` = 10 packets.** Every tick the server
  moves everything a client's transport has received to the back of that
  client's **inbound queue**, then processes at most ten from the front.
  **Packets past the budget are not dropped: they wait for the next tick, in
  arrival order.** Ten covers one frame of an honest client's catch-up after a
  frame hitch (`game_loop` runs at most 10 ticks a frame and banks the rest,
  sending one input per tick) — the case that used to lose the swing or
  right-click made during it, the 12th or 13th packet of the tick, dropped
  unanswered.
- **Catch-up (FU3, FU1 verify N1).** A client with more than
  `CATCH_UP_QUEUE_LEN` = 40 packets waiting after the fill (about two seconds
  of an honest client's traffic) is read `CATCH_UP_PACKETS_PER_TICK` = 64 that
  tick, chosen once per tick. A 55-second host stall (about 1,100 inputs)
  drains in under a second instead of about 6 s at ten a tick (FU4a: FU3
  said "two minutes"). Its stale movement is not simulated in bulk: S1 keeps
  the newest `MAX_QUEUED_INTENTS` inputs (the dropped ones' flight toggle and
  health change carried forward) and steps at most `MAX_INTENTS_PER_TICK` a
  tick on banked credit. The inputs it drops are acknowledged long after the
  client sent them, past its 128-input prediction history, so they reconcile
  as skipped: the joiner is corrected on the last tick or two of the
  catch-up, not input by input. The acknowledgement stays monotonic and never
  runs ahead of what arrived, and it catches up with the newest input once the
  server has ticks to spare — a lending host replays its missed ticks (its
  accumulator runs up to ten a frame) and banks the credit. (A server that
  did not replay them would keep up to `MAX_QUEUED_INTENTS` of a joiner's
  inputs waiting until a tick with nothing queued — S1's step cap, unchanged
  by the catch-up.) Test:
  `joiners_act::a_55_second_host_stall_keeps_the_joiner_and_answers_its_swing_once`.
  **Not at the edit cap (FU4a, FU3 verify M2):** a client whose edit queue is
  full (below) is read ten a tick however much waits — no honest client is
  there, and the catch-up multiplied what its flood cost the host.
- **Control packets** (`Respawn`, `Disconnect`) cost nothing against the
  budget, up to `FREE_CONTROL_PACKETS_PER_TICK` = 8 a tick (FU4a, FU3 verify
  L6; past it each costs one like any packet, so a burst of tiny control
  packets in one fill, about 129,000 of which fit the byte bound, is read
  over many ticks instead of one). So one at the front of the queue is read
  even when the budget is spent — but nothing is ever read out of order: a
  Respawn read ahead of the zero-health inputs queued before it would be
  undone by them (§4.2b). An honest client sends one `Respawn` every ~20
  ticks while dead. Test:
  `joiner_death::a_burst_of_respawns_takes_several_ticks_and_what_follows_it_is_read_in_order`.
- **Hard bound: `MAX_INBOUND_BYTES` = 8 MiB waiting** (the outbound queue's
  8 MiB, "Game-packet framing on QUIC"), each packet charged its length plus
  `INBOUND_ENTRY_OVERHEAD` = 64 bytes, so a flood of tiny packets reaches it
  too (about 120,000 empty ones). **Bytes only (FU3):** FU1's second bound,
  1,024 packets, disconnected every joiner after an honest host stall of
  about 51 s. The backlog is not only the client's doing: a lending host's
  server ticks inside the host's frame, while each joiner's QUIC bridge thread
  (`network::bridge_loop`) keeps reading — and ACKing, so the connection never
  idles and quinn's idle timeout never ends it — and pushes every frame into
  an unbounded channel. A host whose game thread stops (a long save, a loading
  screen, a debugger, possibly a minimised window) finds each joiner's whole
  stall there on the first tick after, and the fill takes it at once. A bare
  honest input is charged about 150 bytes (90 on the wire; pinned by the stall
  test), more with acknowledgements, drops and edits, so 8 MiB is a stall (or
  a joiner's own replayed freeze) of half an hour or more. The queue is filled
  packet by packet and stops reading the moment the bound is crossed; that
  client is disconnected (`release_slot` with `INBOUND_OVERFLOW_REASON`, shown
  to the player: "Disconnected: your game sent more than the server could keep
  up with.") and a warning is logged with the counts. Nothing else a client
  sends ends its connection.
- **Bounded work, bounded memory.** A tick processes at most ten packets per
  client (64 catching up) plus eight control packets; filling the queue costs
  at most the bound's worth of reads. The per-type budgets apply inside that and
  do not grow with the catch-up; **what is past one waits, with everything
  sent after it** (arrival order is kept):
  - **block edits: `MAX_BLOCK_CHANGES_PER_TICK` = 4, deferred (FU3, N3).**
    Edits past it wait in the client's edit queue (`edit_queue::EditQueue`),
    each kept with the rest of its input's edits, the hand its input reported
    and the life it was made in, and go first next tick, in arrival order;
    nothing is sent back for the budget. A placement is classified by the hand
    it was made with. Reach and plot rules are checked when the edit is
    processed (the body the server holds then).
    **Each edit owns its tag (FU4a, FU3 verify L2).** The input's `mined` tags
    are paired with their edits as the input is read (§4.2e,
    `edit_queue::EditGroup::new`), and a tag goes where its edit goes:
    processed, refused or dropped with it. A refused crop harvest takes its
    tag with it (FU3 spent a refused edit's tag only when it emptied the cell,
    and at the cap spent the cell's oldest tag, not the refused edit's own).
    **Dead, or an earlier life (FU4a, FU3 verify L1).** A joiner the server
    holds dead edits nothing: its waiting edits are sent back. Each waiting
    group is stamped with the joiner's life (`ServerPlayer::respawns`, bumped
    when a `Respawn` is answered), and a group from an earlier life is sent
    back, not applied. (Today the dead path already catches every such group,
    on the first tick the joiner is dead, twenty ticks before a Respawn can be
    answered; the stamp makes it hold whatever that timing becomes.)
    **The hard cap, `MAX_DEFERRED_EDITS` = 16,384 edits,** is one no honest
    client reaches: per client tick an honest player makes at most one break
    (survival's floor is one tick, `crafting::break_time_ticks`; creative's
    cooldown five) and one placement (held repeat every 10 ticks, a fresh
    click at once), each at most two cells (a door, a bed) — four edits a
    tick, 80 a second at the absolute ceiling, so the cap is a 3½-minute stall
    at that ceiling and hours of real building; the largest single action, a
    keg blast, is about 260 cells. **Past the cap an edit is dropped and
    nothing is sent back** (FU4a, FU3 verify M2: a volume refusal is no
    honest edit to undo, and FU3's send-back cost the host a world lookup and
    a broadcast per edit, 64 inputs a tick while catching up), with one
    warning until the queue next empties. It is dropped as the input is read,
    before its tag is paired. **Memory (FU4a, FU3 verify M1):** a capped
    input keeps only the edits that fit, in a buffer shrunk to them (FU3 kept
    each capped input's whole deserialized buffer, about 69 KB, for the four
    edits that fitted, so one modified joiner sending a full input a tick at
    the cap pinned about 280 MB). The worst case is the cap's edits (16 B
    each), as many group headers (72 B), a tag per edit at most (24 B) and
    the front group's processed slack (one input, about 4,370 edits): under
    2 MB of capacity per client (about 1.9 MB), plus the allocator's
    per-allocation overhead. FU3's "about 256 KiB" counted the edits alone.
    Tests:
    `joiner_inventory::edits_past_the_budget_wait_and_each_tag_yields_once`,
    `…::an_edit_past_the_edit_queues_cap_is_dropped_and_nothing_is_sent_back`,
    `…::a_refused_harvests_tag_goes_with_it_and_a_later_edit_of_its_cell_yields_nothing`,
    `joiner_authority::over_budget_edits_wait_and_apply_on_the_next_tick`,
    `joiner_death::edits_waiting_when_a_joiner_dies_never_land_even_after_it_respawns`,
    `…::a_waiting_edit_from_an_earlier_life_is_sent_back_not_applied`,
    `edit_queue::tests::the_queue_at_the_cap_stays_within_its_memory_bound`.
  - **Refused edits sent back: at most
    `MAX_SEND_BACKS_PER_CLIENT_PER_TICK` = 64 a tick (FU4a, FU3 verify M2),**
    on every path that sends one back: reach, plot, a dead joiner's arriving
    or waiting edits, an earlier life's. Each costs a world lookup and a
    broadcast to every joiner; past the cap the refused edit is dropped
    silently. An honest client has at most the four edits processed a tick
    refused, plus those of the input it sent as it died; only a joiner that
    dies with more than 64 edits waiting passes it, and those edits stay on
    its screen until their cells next change. Test:
    `joiner_inventory::a_dead_joiners_waiting_edits_send_back_at_most_64_in_a_tick`.
  - **Requests wait behind their own client's waiting edits (FU4a, FU3
    verify L1).** While a client has edits waiting, an `EntityAttack`,
    `EntityInteract`, `DeviceInteract` or `ItemAction` at the front of its
    queue waits too (the same wait as the per-kind budgets below): it was
    sent after those edits, so it must find them made — a lever placed then
    flipped, a fence post placed then a Lead tied to it, a bed placed then
    slept in. (FU3 read it at once, ahead of them: the flip found no lever.)
    `Respawn` and `Disconnect` don't wait. Test:
    `joiner_authority::a_flip_sent_after_a_lever_waiting_past_the_edit_budget_finds_the_lever`.
  - `DeviceInteract`: 2 a tick, deferred (FU3; FU1 skipped the excess).
  - `EntityAttack` + `EntityInteract`: 4 a tick (§4.2d), deferred (FU3; FU1
    skipped the excess, safe only at ten packets a tick — a catch-up's 64
    packets span about six swings and eight right-clicks).
  - `ItemAction` (eat, sleep — §4.2f, C2a): 4 a tick, deferred.
- **What waiting costs.** A deferred packet is read late, never lost: a
  joiner's position is acknowledged later (`last_acked_input`, §5.3.1 — the
  prediction holds up to 128 inputs and reconciles when the acknowledgement
  catches up), and a request is answered later; the client's claim on a
  request's item lasts until the server acknowledges the input sent after it,
  however late (§4.2d, N4).
  An input that waits still has its chunk acknowledgement and drop reports
  taken in the tick it arrives (B2a review HIGH-2: a backlog must not hold the
  push's window shut just after a hitch, when the joiner needs chunks most);
  both are cumulative and `as_of`-stamped, so taking them again in order when
  the input is processed changes nothing. Its render distance waits for its
  turn (a newer one read early would be undone by older inputs still queued),
  and so does all of an input carrying a column-mismatch switch the server has
  not acted on yet, and every input after it: in order the switch is read
  before the drops, so the column the joiner let go of is pushed again at once
  rather than held off (§4.1 "The column check").
- **A closed connection (FU3, N6).** A slot is freed only when its transport
  was already closed before that tick's fill and its queue is empty after it
  (`reap_slots`): a bridge hands over every frame before it marks the
  connection closed, so that fill took everything the client sent. A frame
  landing between a fill and the close is read the next tick
  (`joiner_death::a_frame_that_lands_after_the_fill_is_read_before_its_closed_slot_is_freed`);
  a dropped connection's slot is freed a tick later than before. The queues
  are emptied when the slot is released or reused; edits still waiting go
  with them, as on a `Disconnect`.
- **Open:** server-side action cooldowns (`next_swing_tick`,
  `INTERACT_COOLDOWN_TICKS`) count server ticks, so a catch-up that reads two
  of a client's actions a server tick apart can refuse the second (answered);
  a 64-packet catch-up reads more of them per tick than the 10-packet budget
  did. (The edit-budget "Open" bullet FU1 left is closed: FU3 defers edits.)

### 11.3 Amplification Prevention

The server must never send more data in response to an unauthenticated packet than was received. Specifically:

- `ConnectionChallenge` response (the only reply to an unauthenticated packet) is **64 bytes**, which is smaller than the minimum `ConnectionRequest` size of **68 bytes** (after padding).
- After authentication, amplification is bounded by the congestion window and flow control.

### 11.4 Packet Validation

All parsed packets undergo strict validation before processing:

```rust
fn validate_packet(header: &PacketHeader, payload: &[u8]) -> Result<(), PacketError> {
    // 1. Packet type must be in valid range
    if header.pkt_type > MAX_PACKET_TYPE { return Err(PacketError::InvalidType); }

    // 2. Payload size must be within bounds for this packet type
    let (min, max) = payload_size_bounds(header.pkt_type);
    if payload.len() < min || payload.len() > max { return Err(PacketError::InvalidSize); }

    // 3. Sequence number must be within reasonable window of last received
    //    (reject ancient or far-future sequence numbers)
    if !in_sequence_window(header.sequence, last_received_seq) {
        return Err(PacketError::OutOfWindow);
    }

    // 4. Fragment sanity: fragment_idx < total_fragments, total_fragments > 0
    if header.flags & FLAG_FRAGMENTED != 0 {
        // validate fragment header
    }

    Ok(())
}
```

### 11.5 Encryption as DDoS Mitigation

After the Noise/DTLS handshake, all packets are encrypted and authenticated with AEAD. Any packet that fails AEAD verification is silently dropped with zero processing. This means:

- Attackers cannot inject game commands without knowing the session keys.
- Reflected/amplified traffic from other services will fail AEAD checks instantly.
- The per-packet cost of rejecting garbage traffic is a single AEAD verify (~200ns on modern CPUs).

### 11.6 Shard-Level Isolation

Each world shard is a separate server process with its own socket. A DDoS targeting one world does not affect other worlds. The orchestration layer (Agones + platform) can:

- Detect shards under attack (anomalous inbound packet rate).
- Migrate the world to a new IP address.
- Place the shard behind a UDP proxy/scrubber.
- For personal-tier servers behind the relay, the relay absorbs attacks without exposing the home IP.

---

## Implementation Notes (Phase 1α PWA Alpha)

### WASM Alpha Auth (JS-owned)

**Status**: Active for Phase 1α. Supersedes the backend-polling design described in earlier drafts.

For the PWA alpha (Chromium-only, single-player, Signet login), the auth state machine runs in **JavaScript** — not in the WASM engine. The WASM module receives an already-validated pubkey via a `wasm-bindgen` setter (`set_pubkey(hex)`) called from JS before `run()` executes. `wasm_auth.rs` is a thin ~40-line shim that writes to `save::WASM_PUBKEY` (a `thread_local<RefCell<Option<String>>>`); it holds no state machine, no HTTP client, no QR texture code.

The JS side (`tools/website/static/auth.js`) handles:

- Cached pubkey read from `localStorage['axenstax_pubkey']` before any WASM fetch — a cached tester never sees the auth UI paint.
- Relay-mode auth via `signet-verify.waitForAuthResponse` (SDK from `forgesworn/signet-verify`, vendored as an IIFE at `tools/website/static/signet-verify.js`). Subscribes to `wss://relay.trotters.cc`, unwraps the NIP-17 gift-wrap, verifies the seal signature + rumor binding + origin tag + challenge.
- Same-device redirect mode: POST `/auth/challenge` for a server-stored challenge, redirect to `mysignet.app`, return via `/auth/callback` which mints an HMAC-signed fragment token. `auth.js` verifies the fragment with `/auth/verify-fragment` before caching.
- DOM-rendered QR via the `qrcode-generator` IIFE; no egui QR texture.

**What this means for the Section-1/2/3 transport layer**: the alpha is single-player. The QUIC / packet / reliability / prediction machinery is not on the critical path for alpha. WASM build must not regress any of it, but no change to transport design is implied here. Post-alpha multiplayer-over-web (WebRTC) is tracked separately.

**Build spec of record**: `docs/superpowers/specs/2026-04-18-pwa-alpha-phase-2.md`.

---

## Implementation Notes (Phase 1 LAN)

### Transport Choice: QUIC (quinn)

For Phase 1 LAN co-op, we chose QUIC (via the `quinn` crate, v0.11) over raw UDP + a hand-rolled reliability layer. The spec above describes the target architecture correctly — the design principles, Transport trait, packet types, state sync, and prediction all stand as written. QUIC is the Phase 1 *implementation* of the transport layer, not a change to the protocol design.

**Why QUIC over raw UDP for Phase 1 LAN:**

- **Multiplexed streams** — chunk data, chat, and inventory each get their own QUIC stream. No head-of-line blocking between independent data categories (chunk streaming does not stall behind a large inventory sync).
- **Unreliable datagrams (RFC 9221)** — QUIC datagrams provide the same semantics as raw UDP for entity state and player input, but within QUIC's encrypted, connection-oriented context. No custom reliability code needed for the unreliable path.
- **Mandatory TLS 1.3 encryption** — the Noise IK handshake specified in Section 1.4 is not needed on LAN. QUIC's built-in TLS 1.3 provides equivalent (stronger) security with zero implementation cost.
- **Built-in congestion control** — QUIC implements Cubic/BBR congestion control. The AIMD scheme specified in Section 3.5 is superseded on LAN and deferred to Phase 2+ if needed for WAN.
- **Production-grade crate** — `quinn` 0.11 is used in production by Cloudflare, Fastly, and others. No custom reliability bugs to chase down during early development.

See `docs/research/2026-04-01-lan-co-op-research.md` for the full transport comparison.

### Spec vs Implementation Mapping

| Spec 04 Feature | Phase 1 Implementation |
|---|---|
| Raw UDP transport (Section 1.1) | ONE reliable, ordered QUIC bidirectional stream per connection carrying every game packet (see "Game-packet framing" below). No datagrams. |
| Custom reliability layer (Section 3) | QUIC streams (reliable, ordered, built-in) |
| Noise IK encryption (Section 1.4) | QUIC/TLS 1.3 (equivalent security, zero implementation cost) |
| Ordered channels (Section 3.4) | QUIC stream multiplexing (each logical channel = one QUIC stream) |
| Custom packet header / Section 2.1 (8 bytes) | Simplified: 1-byte packet type tag + bincode payload |
| Bandwidth adaptation / AIMD (Section 3.5) | QUIC congestion control (Cubic/BBR) — not implemented at application layer |

### Module Layout

| Module | Responsibility |
|---|---|
| `transport.rs` | `ServerTransport` and `ClientTransport` traits; `ChannelTransport` for in-process testing |
| `network.rs` | `QuicServerTransport`, `QuicClientTransport`, self-signed certificate generation, QUIC endpoint setup |
| `protocol.rs` | Packet type enum, serialization (bincode), LZ4 compression |
| `discovery.rs` | UDP broadcast LAN server discovery on port 7705: `ServerBroadcaster` (host) and `ServerListener` (joiner; feeds the Join dialog's "Games on this network" list) |
| `lan_host.rs` | LAN-host helpers (native): the address a joiner types, the synchronous port bind, human wording for bind/join failures (T2-10) |
| `lan_ui.rs` | LAN-play egui: the "Games on this network" list and the pause-menu hosting panel (T2-10) |
| `hosted_server.rs` | Server thread combining `GameServer` + QUIC accept loop + LAN broadcast |

### LAN hosting and discovery UX (as built 2026-10-06, gap-audit T2-10; native only)

- **Bind first, fail loudly.** `HostedServer::start` on the QUIC LAN path now binds the UDP game port (`protocol::SERVER_PORT`, 7700) **synchronously** (`lan_host::bind_lan_socket`) and hands the socket to the accept thread (the same `prebound` path online play uses). Before this the bind happened inside the accept thread and a taken port was only a log line while the caller carried on as if hosting had worked. `start` now returns `Err` with a plain-English reason (port in use, permission denied, no network); the world card's **Host** button handler shows it as a toast and opens the world for solo play. That toast (and the "Hosting on your network…" one) is queued in `GameState::entry_toast` (`lan_host::EntryToast`) and delivered on the Loading → Playing transition, because the world reset clears `GameState::toast` and toasts only draw while Playing — a toast set at click time was never seen. The shared toast widget now wraps long messages. Error mapping: `lan_host::describe_bind_error`.
- **Where friends connect.** On a successful LAN host the toast names `ip:port` and the pause menu shows a **Hosting on your network** panel (`lan_ui::draw_host_panel`: address, Copy button, players present of capacity). The address comes from the kernel's routing table (`nat::candidates::local_outbound_v4`, a UDP `connect` that sends nothing), filtered and ordered private-first by `lan_host::lan_addresses_from`; **no external lookup**. Limit: that trick yields the one interface the OS would route LAN traffic from, so a multi-homed host shows one address; listing every interface needs an interface-enumeration dependency, not added. With no usable address the panel and toast say there is no network connection. The panel also holds the host's one choice, **Deeds to become of a place** (`standing_deeds`, 1 to 4, default 2; Tier 3 spec §7.2): runtime only, never saved or world state, written into the world's Place table each tick; an online host, which has no room code, gets a one-row panel of the same control (`lan_ui::draw_online_host_panel`). A dedicated server takes it as `--standing-deeds N` / `AXENSTAX_STANDING_DEEDS` (the command line wins; anything but a whole number from 1 to 4 refuses to start).
- **Games on this network.** The Join Game dialog opens a `ServerListener` (UDP 7705) while it is showing and drops it on close. Each announcement is parsed by the pure `discovery::parse_announcement`: the host comes from the UDP source address, the port from the packet (so an announcement cannot point a joiner at a third machine), the name is stripped of control, bidi and zero-width characters and capped at 64 characters, port 0 is refused, and the list is capped at 100 entries and expires after 5 s of silence. Rows show world, players-of-capacity and mode; a game that is **full** or built on a **different `PROTOCOL_VERSION`** is shown but disabled with the reason. Clicking a row joins that address through the normal `MenuAction::JoinGame` path (unchanged handshake, sign-in rules and `#op=` handling). If the discovery port is already bound by another copy of the game on the machine the dialog says so instead of showing a blank list.
- **Red line 1.** This is LAN broadcast only. There is no directory, relay, or internet discovery in this path and none may be added: a central browsable list of player-run games would make AxeNStax the platform. Anyone on the LAN can broadcast, so every announcement is untrusted text.
- **Join failures** (bad address, refused, timed out) now surface as a lobby notice instead of a log line.
- **Not covered:** the announced name is the world's folder name; the dedicated WebSocket server is reached by URL and is not announced; discovery uses broadcast (255.255.255.255) so a network that blocks it falls back to typing the address.

### Game-packet framing on QUIC (2026-09-28, audit fix, protocol v64)

**Bug:** every game packet, both ways, rode one QUIC *datagram* (`send_datagram`/`read_datagram`).
Datagrams are capped near the path MTU (~1200 bytes), never retransmitted, and `send_datagram`
fails with `TooLarge` on anything bigger — so a night-time `StateUpdate` (80 hostile mobs × ~21-byte
updates), the late-joiner backfill, and a `JoinAccept` carrying exhibits were dropped every time,
and small reliable packets (`Challenge`, `InventoryGrant`, `Disconnect`, `ChatDeliver`) could be lost
silently. The WebSocket dedicated server was unaffected, which is why live tests passed.

**Correct approach (`network.rs`):**
- All game packets ride **one reliable, ordered, bidirectional QUIC stream per connection**.
  Head-of-line blocking is accepted at co-op scale. The datagram path is gone.
- **Framing:** `u32` little-endian payload length, then the payload (the usual 1-byte type tag +
  bincode). Maximum frame `MAX_FRAME_LEN` — 16 MiB as shipped in v64, **since 2026-10-06
  `protocol::MAX_WIRE_PACKET_LEN` = 1 + 65,536 bytes** (see "Bounded StateUpdates"); a sender
  refuses anything bigger and closes, a receiver closes the connection on a bigger length prefix.
- **The client opens the stream** (`open_bi`) and immediately writes a **zero-length hello frame**
  (a QUIC stream is invisible to the peer until something is written). Both sides skip empty
  frames. The server `accept_bi`s with a 10 s budget; packets it queues before that (the join
  `Challenge`) wait in the channel.
- **Close:** when the game side drops its transport (slot freed), the bridge `finish()`es the stream,
  waits (≤ 2 s) for the peer to acknowledge — so a final `JoinReject` is delivered — then closes
  the connection. When the peer goes away, the server transport reports `is_closed()` and
  injects a synthetic `Disconnect`, mirroring the WebSocket bridge.

This is a wire-framing change — old and new builds cannot talk (protocol version bump at
integration).

### Slot lifecycle (2026-09-28, audit fix)

**Bugs:** the QUIC bridge never noticed a dropped connection; a rejected or never-authenticated
connection kept its `ServerPlayer` and its seat in `current_remote`; a kick only set a flag; every
connection ever made appended a permanent `ServerPlayer` + transport. A server filled up with ghosts
(broadcast as avatars, targeted by mobs, hoovering drops) until restart.

**Correct approach (`hosted_server.rs`):**
- `ServerTransport::is_closed()` — QUIC, WebSocket and the in-process channel all report a dead
  connection; `HostedServer::reap_slots` checks every tick after reading inbound packets.
- **One teardown**, `release_slot`, shared by a client `Disconnect`, a dead connection, a rejected
  join, the pre-auth timeout, a kick and a same-npub replacement: optional `JoinReject` with the
  reason, seat returned (`admission::release_seat`, saturating), challenge dropped, real transport
  replaced by `ClosedTransport` (dropping it closes the socket), `ServerPlayer.connected = false`,
  `Left` broadcast if the slot had joined. Idempotent. The server reserves room for
  256 live and pending verified remote players in total (Spec 02 §8.2.1). A refused
  capture keeps its disconnected seat until a successful retry.
- **Pre-auth timeout:** a slot that hasn't completed its join within `PRE_AUTH_TIMEOUT_TICKS`
  (60 s since 2026-12-11, was 30 s — the join challenge's TTL, `signet::challenge::DEFAULT_TTL_SECS`,
  not shorter, because a Signet join waits on a human approving on their phone) is freed with "Your signer didn't approve in time; try again." when the join
  challenge went out and no `JoinRequest` came (the slot was waiting for a signed request;
  `awaiting_join_request`), and with "Join timed out" when no challenge was sent. The sentence is
  `remote_client::SIGNER_DID_NOT_APPROVE`, the one the client uses; a client that is awaiting its
  signer and is told exactly "Join timed out" (an older host) shows it as the same sentence.
  **Device check 2026-12-11 (phones joining through a web signer).** Four joins in a row timed out: the
  signing request reached the signer about 20 s after the join asked for it, leaving seconds to approve.
  Cause: rust-nostr's NIP-46 client (`nostr-connect` 0.44) published each request with
  `RelayPool::send_event`, which waits for an `OK` from every relay of the session (10 s each) before
  reading the reply, and a join's signature is three requests in a row (`connect`, `get_public_key`,
  `sign_event`), so one relay that was down or refused (an HTTP 503) cost 10 s each. Fix: the vendored
  `signet-nip46-client` runs its own link (`link.rs`): the reply subscription is opened on every relay of
  the session first, each request goes to every relay at once with no wait for any `OK`, and the first
  valid reply from the signer on any relay is taken. The link uses no relay pool: each relay is its own lane with
  its own WebSocket per request, and the request goes out on a socket only after that socket answered the reply
  subscription's `REQ` with `EOSE` (the reply filter is `limit(0)`, so a reply sent before the subscription was
  active would be lost). Nothing is queued across sockets; a socket that drops takes its sends with it and the lane
  starts again on a new one; readiness is read from the lane's own socket, never from a buffer shared with other
  relays. Request ids are 128 random bits and a reply must carry exactly the id, so a captured earlier reply cannot
  answer a later request; a refused `connect` is retried alone. Third review (2026-12-11): a lane socket's unsent
  buffer is capped at 256 KiB and its frames and messages at 512 KiB (a relay that pings and never reads fails only
  its own socket); the lanes share the request's one task and each gives the others a turn every 32 frames
  (`FRAMES_PER_TURN`), because a flooding relay's buffered frames never made it wait and starved the healthy relay's
  answer until the timeout; a request that cannot be built (an oversized `sign_event`) fails at once with its own
  error before any socket opens. What the signer is asked to sign and the pairing's
  kinds are unchanged. The challenge TTL and the pre-auth wait are 60 s (the signer's own per-request
  wait), so a person has time to approve; a pre-auth slot is held up to 60 s. An older host still frees
  the slot at 30 s. Test: `signet::nip46_link_tests::a_join_is_signed_at_once_when_one_relay_hangs_and_one_refuses`.
- **Slot reuse:** `attach_remote_transport` takes the lowest freed remote slot before growing the
  vectors, so they are bounded by peak concurrency. Slot index = wire `player_index` while live.
- **One seat per verified npub:** on a channel-bound transport (QUIC) a verified join frees any
  other live slot holding the same npub (the old connection is told "joined again from another
  connection"). On an UNBOUND transport (WebSocket) a relayed signature can't be told from a real
  reconnect, so the newcomer is refused while the old slot is live instead of evicting it.
- **Outbound bound:** at most `MAX_OUTBOUND_QUEUE_BYTES = 8 MiB` queued per QUIC client. A joiner
  that stops reading its stream still ACKs, so it is never idle-closed; past the bound the server
  closes it ("connection too slow") and the reaper frees the slot. **The WebSocket transport holds
  the same bound (2026-12 security review, A1):** a send that would take a client's queue past
  8 MiB closes the connection, and the writer and reader tasks drop the socket at once (a writer
  blocked on a client that is not reading is not waited for), so every queued frame gives its
  charge back. After the game side lets go of a connection its writer has 10 s (`FLUSH_GRACE`) to
  flush before the socket is dropped. **A backed-up connection is held, not fed (fix round 2 of the
  2026-12 security review, R1-M4):** while a transport that reports its queue (QUIC, WebSocket, a
  Keep's pipe) has more than `state_outbox::TRANSPORT_HOLD_BYTES` (2 MiB, at most a quarter of the
  bound, checked at compile time) waiting, the client's outbox sends only that tick's own
  StateUpdate and keeps every deferrable packet (reliable deltas, chunk pushes, the spawn ring
  included) in its FIFO, in order, until the queue drains below it. The spawn ring is pushed
  whatever the credit window, so before this a sign-heavy spawn on a slow link queued past 8 MiB and
  an honest joiner was dropped mid-join (`chunk_push::a_slow_link_gets_a_heavy_spawn_ring_without_being_disconnected`).
  The hard bound still closes a client that does not read at all, since the per-tick StateUpdate keeps
  going. **A hold has an end (fix round 3, R3-M1):** a held client whose transport's unwritten bytes do
  not fall below their lowest since the hold began for `state_outbox::HOLD_STALL_TICKS` (600 ticks,
  30 s) is closed with "Your connection couldn't keep up with this world, so you've been disconnected.
  Try joining again." (`hosted_server::FELL_BEHIND_REASON`; `ClientOutbox::note_transport` returns
  `Link::Stalled`); a link that drains at all faster than the snapshots it is still sent makes a new
  lowest and is never closed by this (`chunk_push::a_slow_link_that_keeps_draining_is_never_closed`,
  75 s at 2 KB a tick). Before this a client that stopped reading on a link that takes only the
  snapshots was held for ever, its outbox growing. The outbox itself is bounded too: past
  `OUTBOX_DEFERRED_MAX_BYTES` (8 MiB) of everything but chunk pushes (bounded by the push's credit
  window), a remote outbox lets its whole queue go, queues nothing more, and the client is closed with
  the same words (`state_outbox::an_outbox_past_its_bound_lets_everything_go`). The block-change
  overflow pass (past `CLIENT_QUEUE_MAX_BYTES`) runs only once a tick's budget of block changes is
  queued, so a backlog of other deltas does not rescan the queue for every block change.
- **WebSocket liveness (fix round 3, R3-M1).** A WebSocket client gone without a close (lid shut,
  Wi-Fi dropped) used to hold its seat until TCP gave up, about 15 minutes, and a dedicated server
  refused that player's reconnect meanwhile (one seat per npub on an unbound transport, below). The
  server now pings every 5 s and closes a connection from which nothing (input, acknowledgement, pong)
  has come for 30 s (`ws_transport::WsLiveness`, the QUIC keep-alive and idle times). Frames written
  are not counted as a sign of life: a dead socket's kernel buffer takes them for minutes. A joined
  client sends an input every tick whatever its download is doing, and its socket task answers pings,
  so a slow link is not closed by this.
- **Seats are for players who joined (2026-12 security review, A3).** A connection still joining
  (from accept until its `JoinAccept`) holds no player seat: it waits in the accept loop's pending
  pool (`admission::pre_auth`: at most 32 at once, 4 from one address, an IPv6 address counted by
  its /64, and at most 8 from one /56 and 16 from one /48, so one subscriber's allocation cannot
  fill it), so silent sockets cannot keep a server full. The seat cap is checked as the join
  completes ("This world is full. Try again later."). Only a loopback peer is treated as a reverse
  proxy: the dedicated server image's Caddy front runs in the same container and proxies `/ws` to
  `127.0.0.1`, writing `X-Forwarded-For` itself, so the WebSocket accept loop counts that connection
  against the header's last entry. A LAN, container-network or other private peer is counted by its
  own address and its header is ignored (fix round 2, R1-M2), so a forged header cannot fill the pool
  or dodge the per-address cap. (Where a container runtime hides client addresses behind one
  private address, all clients share that address's 4 pending places.) The
  QUIC accept loop validates a source address with a Retry before it holds anything, so a forged
  Initial holds nothing. The 60 s pre-join limit (the player's signer) is unchanged. **A WebSocket
  connection the pool turns away is told why (fix round 3, L11):** the server finishes its upgrade and
  closes it with a close frame (code 1013, try again later) whose reason is the words: "Too many players
  are joining this server at once. Try again in a minute." (pool full) or "Too many players are joining
  from your network at once. Try again in a minute." (its address's four places taken;
  `admission::pre_auth::Refusal::words`). At most 8 are being told at once, each for at most 5 s; past
  that a refused connection is dropped unanswered. The native client hands a close frame's reason to the
  game as the server's refusal, so the join screen shows it. Nothing changes over QUIC. Operators: run any reverse proxy on loopback or with host networking,
  so the server sees each player's own address (`docs/operators/dedicated-server.md`).
- **Bridge inbound bound (2026-12 security review, A7):** each QUIC and WebSocket bridge charges
  what it hands the game thread (as the inbound queue charges it) and closes a connection that
  would take it past `MAX_BRIDGE_INBOUND_BYTES` (twice `MAX_INBOUND_BYTES`), so a flood during a
  host's stall is cut off at the bridge instead of growing memory until the stall ends. Frame bodies are read in chunks
  (no up-front whole-frame allocation off a bare header); a packet over the frame cap closes the
  connection rather than vanishing.
- **Kick** resolves the npub to every LIVE remote slot at the moment it lands
  (`kick::live_slots_for_pubkey`) and releases each through `release_slot`.
- **Accept loops never block on one peer:** the QUIC accept loop and the WebSocket accept loop both
  reserve the seat, then run each handshake / WebSocket upgrade in its own task with a 10 s
  timeout, handing the seat back on failure.

### Bounded StateUpdates (2026-10-06, gap-audit T1-5 + T2-12, no wire change)

**Bug:** `HostedServer::broadcast_state` put every block change and entity event of a tick into
ONE `StateUpdatePacket`. A `BlockChange` is 15 bytes, so anything over ~4,300 changes in a tick —
a crop field, a piston array, a `/we` edit, the server re-sending refused edits, a late-join
backfill on a busy world — made a packet over `MAX_PACKET_SIZE` (64 KiB), and every client's
`safe_deserialize` dropped it whole: the blocks, the spawns and despawns (permanently invisible or
ghost entities), and the player positions. Separately (T2-12) the transport accepted frames up to
16 MiB although nothing over 64 KiB + 1 could ever decode.

**Correct approach (`state_outbox.rs`, `hosted_server.rs`):**
- **One outbox per slot** (`HostedServer.outboxes`, parallel to `transports`; replaced on attach and
  on release, so nothing queued for one connection reaches the next). `broadcast_state` builds the
  tick's snapshot fields once (tick, players, world time, reserve, weather) and, per joined client,
  pushes its share of the tick's entity events (since v68 per-client: interest-filtered and
  changed-only, §4.2c — a late joiner's first share carries every entity in range, replacing the
  old backfill) and the tick's block changes into its outbox and sends whatever
  `drain_packets` returns.
- **Reliable deltas** — block changes, entity spawns, entity despawns — sit in one FIFO in server
  order, each with its exact bincode size. Within a tick, spawns go in before despawns, block
  changes after.
- **Entity updates are not queued.** They fold into a latest-per-id map (every tick overwrites), and
  an update is only sent for an entity whose spawn this client has already been sent (or is sent
  earlier in the same packet — the client applies spawns → updates → despawns): the client ignores
  updates for ids it doesn't know, so an update overtaking a queued spawn would be lost. The
  pending update is dropped when the despawn goes out. When updates alone exceed the budget, ids
  take turns (a rotating cursor), so every entity moves within a few ticks.
- **Measured, not estimated.** A packet's size is the measured size of the snapshot template plus
  each item's `bincode::serialized_size` (exact: bincode 1's fixed-int encoding is positional);
  debug builds assert it equals the serialized length. No StateUpdate exceeds
  `STATE_UPDATE_MAX_BYTES = 56 KiB` — 8 KiB under `MAX_WIRE_PACKET_LEN`.
- **Per-client budget.** A remote client is sent at most `CLIENT_TICK_BUDGET_BYTES = 48 KiB` a tick
  (whole packets, snapshot included — about 1 MB/s at 20 TPS, a burst ceiling well above §6.1's
  steady-state target), so normally ONE StateUpdate a tick; the excess waits. The first packet of
  a tick always goes (it carries player positions). `ENTITY_UPDATE_RESERVE_BYTES = 8 KiB` of the
  budget is offered to entity updates *before* the queue, so mobs keep moving on the joiner's
  screen while a block backlog drains. **The peer rope list (v112, Tier 3 S8g-2 plan §10)** rides
  the tick's first packet only and is charged to this budget like any other bytes: later packets
  keep their old base size, and on a busy tick the list (at most 8 + 256 × 17 = 4,360 bytes)
  displaces that many bytes of deltas to the next tick. This is a stated throughput trade-off:
  the tick still spends its whole budget and every delta still progresses, but a backlog fed at a
  rate between the old and the new service rate grows instead of draining. Beside a packet at the
  head of the queue that goes past the budget (a chunk push, a recovery carrier, a receipt or a
  pack result, below), the list **yields**: when the first packet with it plus that head packet
  would exceed 48 KiB, the first packet goes without it (absent reads as "unchanged") and the next
  tick without such a head carries it, so a tick that fitted in 48 KiB without the list still
  fits with it (`state_outbox::a_head_chunk_busy_tick_keeps_the_tick_budget_with_the_peer_list`:
  256 roster rows, a busy entity reserve, a 26 KiB head chunk). The host's unbudgeted loopback
  always carries it. Accepted limit (visual only): while chunks stream without a break, with such a
  head every tick, the list can wait several ticks, and peers show their last rope picture until a
  tick without one carries it.
- **Coalescing only under backlog.** Once a remote client's queued block changes exceed
  `COALESCE_BACKLOG_BYTES` (one tick's budget), a further change to a cell that already has a
  queued change overwrites it in place: latest value wins, the cell keeps its place in line, so a
  flickering cell can't starve behind the backlog. Entering backlog mode folds already-queued
  repeats the same way. Below the threshold the produced sequence is delivered exactly — the
  client's apply depends on the block it replaces (`World::apply_remote_block_change` re-registers
  a power device when the kind changes, resetting its state), so a same-cell sequence is not always
  equivalent to its last value. **Block-entity carve-out (2026-10-06 review):** the apply runs its
  side effects (power-device register/drop, container/economy entity drop, plot-marker release)
  only when it sees the block change, so `chest → air → chest` folded to `chest` would leave a
  joiner with the stale chest. A change is therefore never coalesced when either the queued change
  or the new one has `world::block_has_remote_apply_effects` set (composed from the apply's own
  predicates — `device_kind_for_block`, `mirrored_family`, `PLOT_MARKER`; extend it with any new
  side-effect branch in the apply). Such a change is appended as its own entry and the cell's
  coalescing index is repointed at it; plain blocks (stone, dirt, crops, water …) still fold, in
  `enter_coalesce_mode` as well as on push. **Phase B rule:** a chunk push is a snapshot at its
  place in the queue, so when one is queued that chunk's cells must be removed from the coalescing
  index — a newer change to one of them then appends after the snapshot rather than being folded
  ahead of it.
- **Overflow → resync.** Past `CLIENT_QUEUE_MAX_BYTES = 2 MiB` (~140,000 changes, ~43 ticks of
  budget) the queued block changes are dropped and their chunks (`(cx, cy, cz)`, `ChunkDataPacket`
  addressing) recorded in the client's resync set. Spawns and despawns are kept (bounded by the
  entity population, and the client needs them in order). **Phase B seam:**
  `HostedServer::take_chunk_resync_requests(slot)` returns and clears that set; the late-joiner
  chunk push should send each listed chunk whole, queued on the same outbox so changes queued after
  the overflow still apply on top of it. Until then the overflow is only logged (at most once per
  client per 5 s).
- **Local slots are unbudgeted.** The host's own loopback is an in-process channel — no wire to
  protect — so its outbox drains in full every tick (split under the cap; the host client decodes
  with `safe_deserialize` too), never coalesces and never overflows, and never produces resync
  requests nobody would serve.
- **Two queue bounds, two layers.** The outbox's 2 MiB bound is game-level: unsent *deltas*, which
  can be coalesced or turned into a chunk resync. `network::MAX_OUTBOUND_QUEUE_BYTES = 8 MiB` is
  transport-level: *serialized frames* the QUIC writer hasn't taken. With the budget the transport
  queue only grows when a client stops reading, and then it disconnects the client ("connection too
  slow") — still right, because a client that has stopped reading can't be helped by a resync.

**Frame cap (T2-12):** `protocol::MAX_WIRE_PACKET_LEN = 1 + MAX_PACKET_SIZE` is the one number:
`network::MAX_FRAME_LEN` on both QUIC ends, and the WebSocket server's `max_message_size` /
`max_frame_size` (tungstenite defaults were 64 MiB / 16 MiB). A receiver rejects an oversized
length prefix on the header (`network::frame_len`), before reading or buffering any body; the
connection closes. Because an over-cap packet now closes the connection instead of being sent and
silently undecodable, `RemoteClient::send_input` trims an input packet's block changes (oldest kept)
to fit — before this the host dropped the whole oversized input, position included. **The trimmed
tail is carried over (2026-10-06 review):** it used to be discarded, so the host never saw those
edits and could never refuse and un-ghost them on the sender (it sends back the real block for
every edit past `MAX_BLOCK_CHANGES_PER_TICK`, but only for one it has received). `send_input` now
keeps the trimmed remainder in a carry-over queue and puts it ahead of the next packet's own edits,
so a burst spreads over several packets in the order it was made. The queue is bounded at
`INPUT_CARRY_OVER_MAX_CHANGES = 16,384` (about 2 MB: each entry is a `PairedEdit`, a 16 B block change, its optional tag at about 88-92 B since C3c-3a, a 4 B hand and an 8 B order stamp, about 120 B; the early "~240 KB" counted the block changes alone); past that the oldest are dropped and logged.

**Tests:** `state_outbox` unit tests (budget, order, coalescing, update gating and fairness,
overflow) and `test_integration/state_budget.rs`, which drives a real join through
`HostedServer::tick`: a 10,000-change tick reaches a joiner whole over several ticks with every
packet under the cap and every tick under the budget; the host loopback gets it in one tick in
several capped packets; repeated edits to one cell arrive exactly when nothing is backlogged and
coalesce (latest wins) when it is (state_outbox unit tests also pin the block-entity carve-out end to end through `apply_remote_block_change`, and `remote_client` tests the input carry-over and its bound); 2,000 drops behind a block backlog arrive spawn-before-update-
before-despawn; an overflow empties the queue and every undelivered change's chunk is in the resync
set. `network` tests cover the forged-header rejection over real quinn.

**Still open:** `JoinAccept` is not bounded — a world whose exhibits serialize past 64 KiB now
closes the joiner's connection (before: a hang on an undecodable packet). The LAN host's own
client-side sim output (crops, pistons) reaches the server through the host's `InputPacket`, which
passes the same `MAX_BLOCK_CHANGES_PER_TICK` gate as a joiner's on an owning server (on a lent one it
is only broadcast); since FU3 a burst past it waits and applies over the next ticks (§11.2a).

### Host authority over joiner block edits (2026-09-28, audit fix)

**Bug:** the host applied a joiner's `BlockChange` after checking only registry id, bedrock, reach,
loaded column and height — no play mode, ownership or plot check — and the 4-edit budget reset
per packet (10 packets × 4 = 40 edits a tick). A joiner could edit an Adventure world, break the
host's vendor / tip jar / auction / plot marker, and build inside the host's plot.

**Correct approach:** every edit goes through `HostedServer::validate_block_edit` — well-formed,
in the world, loaded, not bedrock, in reach of the SERVER-held EYE position (feet + 1.62; margin
sqrt(3)/2 for centre-vs-face plus 0.5 lag slack, since the client ray-casts eye → face); and for a remote
(server-simulated) player also: the world's play mode can edit (not Adventure/Spectator); an
economy block (vendor, tip jar, auction, plot marker, market bell) only for the npub that owns it
(a `LocalPlayer(_)` owner is a seat on the host machine, never a joiner); not inside a plot the
joiner doesn't own (Spec 36 rule, creative bypasses; a joiner owns a plot only via
`PlotOwner::Npub`). A refused edit re-sends the authoritative block on the next `StateUpdate` so
the sender's local ghost is undone. The budget (`MAX_BLOCK_CHANGES_PER_TICK = 4`) is per client
per tick across all packets, refused edits included; edits over the budget used to be sent back like
any other refusal, and since FU3 (2026-10-07) they wait in the client's edit queue and go first next
tick, in order (§11.2a). `DeviceInteract` passes the same play-mode and plot gates as a block edit. Movement intents are queued (bounded to 3
behind the pending one, one simulated per tick), not overwritten, so jitter-bunched inputs don't
drop a step. A plot marker's owner breaking it releases the plot.

**Container and economy state is LIVE on the server (review 2026-09-28; mechanism replaced by D1,
2026-10-06).** The host's client world is where chests are filled, vendors stocked and plots
claimed; the server's copy used to be frozen at world load, so a joiner's break spilled stale
contents (and the host's break spilled twice) and the plot/economy gates missed anything placed or
claimed since. The 2026-09-28 fix mirrored those block-entities, plots and market hubs into the
server world every tick (`HostedServer::mirror_host_world_state`, a BRIDGE). **Superseded:** a
host now LENDS the server its one world (below), so the gates read and the spill empties the
host's own live entities — there is nothing to mirror. The mirror survives only on a `--no-lend`
host, called each tick on that path alone (D1 review fix 2: deleting it there brought back stale
spills — duplication — and the host dropping its live chest unspilled — loss); it goes with that
flag. **Exactly one
spill per container break:** a validated REMOTE break spills the live container into the host's
own ECS and drops any orphaned economy entity (`World::drop_orphaned_family_entity`); the host's
own break (pickaxe or keg blast) already spilled on its client and is only broadcast by a lending
server (an owning `--no-lend` server discards its copy). **Remaining gap (BRIDGE):** a place of an item the joiner doesn't hold is not
refused — since C1 the server checks it against its shadow of the joiner's
inventory, but log-only (§4.2e).

### Hosted mode — the host lends its world (D1, as built 2026-10-06; no wire change, v67)

**Bug class closed:** a LAN / online host ran two simulations of one world — its client's (what
the host sees) and its embedded `GameServer`'s (what joiners were sent), each with its own mobs,
fluids, fire, power and carts. They drifted from the first tick: joiners saw mobs the host never
had, power ping-ponged lit/unlit between the two, the host's own power changes were broadcast
twice, and every client-made state (chest contents, plots, vendors) needed a mirror.

**Correct approach:** one world, one simulation. `HostedServer::start_host` / `start_online` take
a `HostWorld`: `Lent` (default for a host client) or `Owned` (the dedicated server, and a host
started with `--no-lend`). A lending server loads only the meta rules and saved players
(`GameServer::initial_load_lent`); the host client's own load is the only world load, and it
refuses a damaged `world.dat` itself (leaving the world drops the server). Each tick:

1. the host client ticks (`GameState::tick`) and sends its input on the local channel;
2. `GameState::tick_hosted_server` opens the lend window —
   `LentSim::lend(hs, SimParts{world, ecs, water, lava, fire, leaf_decay, loaded_columns},
   HostClock{..}).tick()` (the clock in `HostClock` is a seed only since D4 slice 2) — an RAII guard that swaps the seven
   fields into `hs.server` and back on drop (panic-safe);
3. inside the window `HostedServer::tick` runs unchanged: accept, inbound packets (joiner edits
   validated against, and applied to, the host's world), `GameServer::tick`, the entity diff
   and `broadcast_state` — all on the host's world and ECS;
4. after it, the host remeshes what the server changed (`take_lent_changes`), replays the server's
   power events, and re-pins cart riders.

**Who runs what** is one table (`sim_lend::SimSystem::lent_owner`, Spec 01 §4.1.3): the server
runs the block/entity housekeeping (fluids, fire, leaf decay, falling blocks, spawning, power,
carts, item lifetimes, entity health timers, snowfall, rubber, salt lick, bounties, hideouts,
the active-tick total `ActiveTicks`, and since C3c-3b laid Blueprints developing, `Develop`;
since D4 slice 2 the clock and weather, below; since D4 slice 3 the mob simulation, below).
Since D4 slice 4 the authority also owns the early death phase (`run_host_death_phase`),
before projectiles; since D4 slice5 the authority also owns the explicit early
machine, hopper and post-death projectile phases. Their later window never
repeats them (Spec01 §4.1.1). A per-world tally (`World::sim_tally`) checked after every lent
tick (`SimTally::one_tick_faults`) catches a system that ran twice or not at all, and a
GPU-free predicate-table test pins one owner per world in every mode (lent host, owning host,
dedicated, single-player).

**The clock and weather are the server's (D4 slice 2, 2026-10-27; no wire change).** A lent
world's day clock, `tick_counter`, night calendar and weather window (with a trial's weather
lock) are the embedded server's, stepped once per logical tick by one shared implementation
(`sim_clock`, which standalone single-player and the dedicated server also call). The host
client asks for the phase at the point of its tick where it used to step its own counter
(`GameServer::run_clock_phase`, before the window, phase-token guarded — a second phase in one
logical tick is refused) and reads the result back; `GameServer::tick` in the window never steps
it again. `/time set|speed` and the local bed write the server's clock (`GameState::write_clock`);
the lend no longer copies the client's clock over it (the server adopts its host's once, and
again after a world change). Lightning is the server's: it rolls the strike, lands it round its
lowest-index body in the world (the host's slot 0 on a host; a dedicated server's lowest-index
joiner; an empty dedicated server throws none) in a loaded column, lights and relights the fire
and queues it for joiners; the host only presents the bolt after the window. Joiners still get
the window as ticks-left on every `StateUpdate` (unchanged) and roll their own presentation-only
bolts from it. Why no bump: no packet or save field changed. Spec 01 §4.1.3.
**Known gap (accepted, no wire event):** no strike event is on the wire, so a joiner sees the
server's fire appear with no bolt, and its own presentation-only bolts (rolled round its own eye
from the synced window, its own `tick_counter`) start no fire and do not match the server's. On a
dedicated server this is new (it threw no lightning before); on a lending host it is as before
D4 slice 2. Closing it means a strike event and a `PROTOCOL_VERSION` bump.

**The mob simulation is the server's (D4 slice 3, 2026-10-27; no wire change).** A lent world's
whole mob tick — the animals' products, a village's population, the brigand pre-pass, the generic
AI, breeding, wolf follow, every species' own AI, Leads, the seats' steering and entity physics —
runs once, inside the window, from the one implementation standalone single-player calls in its
own tick (`sim_mobs`); the host client runs none of it. Its seats' input reaches the server's
steering pass before physics (`GameServer::lent_local_seats`, handed over by the host client with
this tick's intent). What the mobs did to the host's own players (a species hit, the hostile
mobs in melee reach of its bodies, a birth, a parrot's alarm, a steered seat) comes back through
a typed outbox (`GameServer::sim_events`), drained straight after the window and landed by the
host client's own rules (armour, i-frames, wear, the pets' revenge). Local melee contacts use
the current steered seat position, with no server collision pass on trusted local bodies;
their hits land after the client's seat follow, so following the mount cannot erase the
hit's knockback. The local shadows are refreshed after effects and follow. A joiner's hits land on its
server body at once, and a feeding joiner's credit is its `PlayerEventType::Bred`, as before. The
generic AI's targets come from the server's player slots, through spawn protection
(`spawn_protection::targetable_pos`), so on a lending host a protected joiner is no target, and
no blast lands on it either (`explosion::apply_joiner_blast_damage`). The shark, hyena and bear
species overrides use protected, slot-indexed target positions too. Tier 3 S4
adds the authority's Place check to generic and hostile species targets and
to hostile hits. The 200-tick opening after a hostile strike is tracked on
the corresponding body. Pet follow and Leads retain the real positions.
A dedicated server runs the
same phases (not a village's population), so its joiners' animals breed, follow and obey Leads.
Why no bump: no packet or save field changed. Spec 01 §4.1.3.

**Columns round joiners (review fix 1).** The lent world is the only one the server simulates a
joiner on, so the host client's streamer anchors on every connected joiner's server body too
(`HostedServer::lent_joiner_columns` → `chunk_stream::client_stream_anchors`), at
`LENT_JOINER_SIM_DISTANCE` (the dedicated default, 8 columns) beside its own players at the render
distance; a column unloads only beyond every anchor's own radius + hysteresis. Before, a host who
walked more than rd + 2 columns from a joiner unloaded the joiner's ground: the body fell through
server air and the joiner's edits there were refused `Unloaded`. A lending server neither streams
nor refills (one column-loading story per mode, `hosted_server::assign_column_loading`), and
`join_spawn` generates nothing on it.

**Split-screen seats (review fix 3).** Hosting starts with one local slot and only seat 0 sends
input. `tick_hosted_server` hands every seat to `HostedServer::sync_local_slots`, which grows a
position-trusted local slot per extra seat on the first hosted tick (before any joiner is seated,
so `player_index` never shifts; a `NullServerTransport` stands behind it), follows them every
tick and takes a departed seat's slot out of the world — so plates, falling blocks and spawn
anchors on the lent world see every local player, and joiners see them.

**Local-slot edits** (the host's own, on the local channel) are already in the world and meshed:
a lending server broadcasts them and does nothing else — no `MAX_BLOCK_CHANGES_PER_TICK` budget,
reach, Unloaded gate or validation, and never a send-back. (Before, a host machine burst of more
than four changes a tick — pistons, a dispenser, a keg — had the excess sent back to the host,
reverting it through the loopback.) **Joiner edits** keep every gate in "Host authority over
joiner block edits" above.

**The host's loopback** `StateUpdate` no longer re-applies `block_changes` on a lending host: the
server made them in this very world, so `apply_remote_block_change` would find nothing to change
(and nothing would remesh), and re-applying could race a same-frame host edit. The cells come back
through `HostedServer::take_lent_changes` instead.

**Entities.** Joiners are diffed from the host's real ECS, so they see its villagers, fish, items
and projectiles — the population the host sees. `ProtocolId`s land on host entities (no save query
reads them); the first lend strips any an earlier server left (ids are per `HostedServer`).
**Load note:** the diffed population is the host's whole render distance, not the old server's
initial square; the per-client outbox (T1-5) bounds it, unmeasured under a full radius.

**By design, not debt:** the host's local slots stay position- and health-trusted (the host's
player on the host's machine); a joiner's edit is not relit on the host (it never was). Since
D2a (v68) the host's mobs bite joiners through the lent server's `tick_player_hazards` (§4.2c),
and a joiner hears only about the host's entities near it.

**`--no-lend`** (one release): the host's server owns a copy as before D1, fed the host's clock
and weather and kept live by `mirror_host_world_state` (a BRIDGE that goes with the flag); it
generates the 3×3 round each joiner (`column_refill_per_tick`) and its host loopback keeps the
generate-apply-evict path for a server change in a column the host client has not loaded.

**Opt-in single-player through the same window (D3, built 2026-10-26; NO wire change, default
NOT flipped).** `--solo-hosted` runs single-player through a lending `HostedServer` on
`RemoteTransport::None` (`HostedServer::start_solo`): the lend window, the tally and the one
fixed tick sequence above, with no network effect at all — no socket, pre-bind, LAN broadcaster,
accept thread, Fray / world room, identity, contacts or relay setup, and remote capacity 0
(refused at start). Seat 0 sends input on its local channel as a host's does; extra seats are
added by `sync_local_slots` behind a `NullServerTransport`. A local-only server is not
networked (`HostedServer::local_only`, `local_routing::SessionMode::LocalAuthority`), so world
chat keeps single-player's local echo, split-screen seats may join, and `/room` commands answer
"This world isn't hosted". It admits nobody, so the first-tick join-admission quest preparation
is skipped. Without the flag single-player runs no server (Spec 01 §4.1.3).

### What Is Deferred to Phase 2+

The following items from the main spec are explicitly out of scope for Phase 1 LAN and will be addressed when the target scenario demands them:

- **WebRTC transport** — required for browser/WASM multiplayer clients. Phase 1α PWA alpha is single-player only (see ADR-003), so WebRTC is deferred until browser multiplayer lands post-alpha.
- ~~**NAT traversal** — STUN, hole punching, and relay fallback (Section 1.7)~~ — **BUILT as online play by contact (§1.9; `nat/`, `rendezvous/`), without a platform relay.** LAN play does not need it.
- **Spectator protocol** — the full three-tier spectator system (Section 8); not required for two-player LAN co-op.
- **Anti-DDoS / connection cookies** — stateless challenge-response (Section 11.1); unnecessary on trusted LAN.
- **Application-layer bandwidth adaptation** — the `LinkQuality` enum and per-client throttling (Section 6.5); QUIC congestion control handles this at the transport layer on LAN.

### Implementation Pitfalls (Discovered During Development)

These bugs were found and fixed during Phase 1 implementation. They are documented here to prevent recurrence on any engine rebuild.

**1. Quinn endpoints MUST be created inside a tokio runtime.**

Quinn/QUIC internally uses tokio for I/O. Creating a `quinn::Endpoint` on the main/winit thread (which has no tokio runtime) causes a panic: "there is no reactor running, must be called from the context of a Tokio runtime." Both the server endpoint (`hosted_server.rs`) and the client endpoint (`network.rs`) must create their QUIC endpoints inside the spawned thread's tokio runtime (`#[tokio::main]` or `Runtime::new()`), not on the calling thread.

**2. QUIC runs over UDP — host firewall must allow port 7700/udp.**

QUIC is a UDP-based protocol. Firewalls that allow TCP by default (e.g., `ufw` on Ubuntu/Mint) will block QUIC. The host machine must explicitly open UDP port 7700: `sudo ufw allow 7700/udp`. This is a setup requirement for LAN hosting and must be documented in user-facing instructions.

**3. QUIC connections without data flow time out after ~30 seconds.**

Quinn's default idle timeout is ~30 seconds. If neither side sends data after the TLS handshake (e.g., during development before game data sync is implemented), the connection silently times out. Solutions: (a) send application-layer keepalive packets, (b) configure `idle_timeout` in `quinn::TransportConfig` to a longer value, or (c) ensure game data (chunk sync, player state) flows continuously once the connection is established.

**As built (2026-10-10, handover CP2 review H1):** both endpoint configs carry one
explicit `quinn::TransportConfig` from one constructor (`network::transport_config`,
`network::Liveness::DEFAULT`): `max_idle_timeout` 30 s and `keep_alive_interval`
5 s (well inside a third of the idle timeout, pinned by a unit test). quinn's
default (30 s idle, no keep-alive) closed every connection after 30 s of game
silence, and a world frozen for a handover, a paused joiner and a recipient
parked after Ready are all silent by design. A real-QUIC loopback test with a
shortened idle timeout holds a silent freeze past it, then cancels, and the guest
and the recipient both resume.

**4. Network connection handles must be stored in long-lived state.**

The `RemoteClient` struct (holding the QUIC connection) was initially created as a local variable inside the Join menu handler's `match` arm. When the match arm ended, the variable was dropped, and QUIC's Drop impl closed the connection instantly. Connection handles must be stored in `GameState` (e.g., `remote_client: Option<RemoteClient>`) so they live as long as the game session.

**5. A joined client's personal-state deadline is wall-clock; tests get a longer one (2026-12-03, Tier 3 S11b G2).**

A joined client that has not received and applied its first personal snapshot within
`personal_inbox::PERSONAL_DEADLINE` fails the join ("Personal state wasn't received and applied in time.",
`RemoteClient` connection state `Failed`). In release builds that is **30 s** (`RELEASE_PERSONAL_DEADLINE`,
pinned by `personal_inbox::tests::the_release_personal_deadline_is_thirty_seconds`). Under `cfg(test)` only it is
**150 s** (`TEST_PERSONAL_DEADLINE`): the GPU harness's Gate crossing tests (`test_game_harness/tests/gate_crossing.rs`)
run a far host and a joined client in one process, and on a loaded machine the first snapshot can take longer than
30 s of wall clock, which failed the join and flaked the test at its own 90 s `until`. Release behaviour is unchanged;
a test that wants the deadline itself must not assume 30 s.

---

## Appendix A: Packet Header Quick Reference

```
Byte 0-1:  Sequence Number    (u16, big-endian)
Byte 2-3:  Ack Number         (u16, big-endian)
Byte 4-5:  Ack Bitfield       (u16, big-endian)
Byte 6:    Packet Type        (upper 6 bits)
           Flags              (lower 2 bits: bit 0 = compressed, bit 1 = fragmented)
Byte 7:    Channel ID         (u8, 0 for unreliable/unordered; 1-255 for ordered channels)
```

Total: **8 bytes**. All multi-byte fields are big-endian (network byte order).

## Appendix B: Constants

| Constant | Value | Notes |
|----------|-------|-------|
| `DEFAULT_PORT_UDP` | 7700 | Native client game traffic |
| `DEFAULT_PORT_WEBRTC` | 7701 | WebRTC DTLS endpoint |
| `DEFAULT_PORT_SIGNALLING` | 7702 | WebSocket signalling for WebRTC |
| `TICK_RATE` | 20 Hz | 50ms per tick |
| `MAX_PAYLOAD_SIZE` | 1200 bytes | After transport headers |
| `HEADER_SIZE` | 8 bytes | Axe'n'Stax packet header |
| `MAX_USABLE_PAYLOAD` | 1192 bytes | `MAX_PAYLOAD_SIZE - HEADER_SIZE` |
| `MAX_FRAGMENTS` | 63 | Per fragment group |
| `MAX_REASSEMBLED_SIZE` | 74,340 bytes | `63 * 1180` |
| `SESSION_TOKEN_SIZE` | 32 bytes | Cryptographic random |
| `SESSION_TOKEN_EXPIRY` | 300 seconds | 5 minutes |
| `KEEPALIVE_INTERVAL` | 1000 ms | Sent if no other traffic |
| `TIMEOUT_DISCONNECT` | 10,000 ms | No packets received |
| `INTERPOLATION_BUFFER` | 2-3 ticks | 100-150ms at 20 Hz |
| `INPUT_REDUNDANCY` | 2 ticks | Duplicate past inputs in each packet |
| `COOKIE_HMAC_VALIDITY` | 10 seconds | Connection cookie lifetime |
| `COOKIE_KEY_ROTATION` | 60 seconds | HMAC key rotation interval |
| `MAX_RETRANSMISSIONS` | 10 | Before connection is declared dead |
| `INITIAL_CWND` | 32 packets | Congestion window starting size |
| `MIN_CWND` | 4 packets | Congestion window floor |
| `CHUNK_SIZE` | 32x32x32 | Blocks per chunk |
| `DEFAULT_VIEW_DISTANCE` | 8 chunks | 256 blocks |
| `PING_INTERVAL` | 500 ms | Clock sync ping frequency |

## Appendix C: Bandwidth Cost Model

For capacity planning, the per-player bandwidth cost at steady state:

```
Interactive player (downstream):
  Entity updates:  20 KB/s (average)
  Chunk streaming: 30 KB/s (moving player, lower when stationary)
  Block changes:    2 KB/s (active world)
  Overhead:         3 KB/s (headers, AEAD tags, keepalives)
  Total:          ~55 KB/s average, ~80 KB/s peak

Interactive player (upstream):
  Input:           0.9 KB/s
  Actions:         0.3 KB/s
  Overhead:        1.5 KB/s
  Total:          ~3 KB/s average, ~5 KB/s peak

Spectator (downstream, mass tier):
  Snapshots:       2 KB/s
  Events:          0.5 KB/s
  Overhead:        0.5 KB/s
  Total:          ~3 KB/s

Monthly cost per player-hour (at $0.09/GB egress):
  Interactive: 80 KB/s * 3600s = 288 MB/hour = ~$0.026/hour
  Spectator:    3 KB/s * 3600s = 10.8 MB/hour = ~$0.001/hour
```

---

*This specification will be implemented in phases. Phase 1 covers Sections 1-3 (transport, packets, reliability) and Section 9 (connection lifecycle). Phase 2 adds Sections 4-5 (state sync, prediction). Phase 3 adds Sections 7-8 (tick sync, spectator protocol). Security hardening (Section 11) is continuous from Phase 1 onward.*


### Server-owned joiner death (delivered, protocol v86)

After inbound reports and the simulation tick, earned pickup grants are queued
before one hook handles each in-world
server-simulated player's `combat.dead && !death_handled`. Entering the world
or respawning resets the marker. All death paths, including reported zero
health, send exactly one `DiedOf`. The hook closes the open container and reads
`effective_window`: waiting grants and takes are included.

Only the 36 inventory slots move into the real, ownerless shared grave; a
joiner's Plans stay in their slots because their bodies live on the client.
Armour, cursor and crafting grid stay. Keep-inventory keeps everything. Safe
grave cells must lie in a loaded column and contain AIR; no safe cell spills
real server item entities. `GraveAt { x, y, z: i32 }` (PlayerEvent variant 7,
event 0) reports the grave location. The shared-world GRAVE and AIR edits reach
joiners, including the lending host's own death and retrieval edits.

`InventorySync` (tag 67) follows as a numbered `WindowEvent::Replace`, behind
waiting events. It contains every player slot and sets both copies to the
carried correction debt. The death in a lively Hamlet or above carries the
currently folded debt and creates no grave (Tier 3 S4). Other deaths carry an
empty debt, and a join carries the debt from its saved window (§4.2i).
The joiner adds a map marker only on the authority's `GraveAt`. `GrantUnfit` for an event at or
before the latest Replace is ignored. The client applies each slot individually,
preserving locks, auto-refill and hotbar selection. Plan markers resolve to a
local body (same slot first, then the rest of the window), then the deterministic
built-in starter-hut Plan; an unknown marker stays a logged body-less stub.
A replacement retires earlier SentUses prediction records and parked costs, so
a refusal in a later poll cannot restore a pre-death cost into the new window.
Real Plan bodies from pending or parked hangs remain resolution candidates for
markers actually named by the authoritative sync; other old costs are never
re-seated. The joined client's death sweep creates only the local map marker and death
screen, with no inventory emptying, grave or scatter.

While dead, ItemAction, EntityAttack and EntityInteract have no side effects.
After the hook, requests and window ops remain refused through the death
Replace acknowledgement, including after respawn. Edit groups apply the reported acknowledgement before
checking the same barrier: stale post-respawn placements and use-tagged edits
are sent back, with RefusedUse undo notices for predicted uses. Window ops received before
the hook can still act on the earlier window; later deposits cannot duplicate
items from the grave. A stale `events_applied` never lifts this guard, even if
the event timeout has already applied the replacement on the server.

`ItemAction::OpenGrave { x, y, z: i32 }` (variant 13) retrieves any grave in
server-body reach. Only stacks that fit the effective inventory are removed
and granted; an unfit grant returns to a surviving grave, or spills if the grave
has gone. Plans in a host grave remain there. An emptied grave becomes AIR;
a partial retrieval answers with `ItemNote::InventoryFull`.

A fresh join's kit is built on the server by the same deterministic helper as
single-player: Test Lab kit and starter-hut Plan, Workshop Bellows, otherwise
empty. Non-empty kits arrive as the first InventorySync; a joined client builds
no kit itself. Sidecar loading is §4.2i (v87; the debt it carries, v88). `/keepinventory` changed
mid-session is not pushed to joiner clients; the server's flag governs death.

Q-drop previews both the effective window and its raw inventory owed take,
charging the larger shortfall once to the existing believed-units bound (64 +
4/s) before mutation or spawn. This fire-and-forget mirror consumes the raw
inventory only; a cursor, grid or unacknowledged grant cannot pay that raw take
and therefore costs belief even if the effective window holds it. A claim past
the bound spawns nothing, tallied `drop_refused`;
believed units are tallied `drop_believed`. C3d still removes this bounded belief.
The spyglass (v103) is one more item under it: within the bound a modified client
can drop a spyglass its copy does not hold, and past it an honest client whose copy
is short has already removed its spyglass and gets no correction. Nor does the
server consult a joiner's look (`sighting_latch`) when it takes its block edits or
attacks, so a modified client can mine or attack while its peers see it sighting.
Both are part of this C3 possession-check debt (Spec 05 §3.4b, known gaps).

### Multiplayer small-fix boundaries (2026-10-09, protocol unchanged v87)

Refused predicted-use undo previews its complete owed-product search on
cloned bag/grid/cursor holdings. A short search changes no real slot and gives
no cost back; full removal commits before the ordinary refund. Same-batch
reverse order remains, but exact cross-frame lineage, repeated cell/kind
notice attribution and retirement without an acceptance receipt remain OPEN
for C3d action identity/resynchronisation. No equality-based ancestor retry
consumes an independent real item returned by a later refusal. AIR Erase is
Impossible and mirrors no PapyrusSheet or real unfit spill; a race over a real
paper tile can still leave the losing client phantom until C3d replay.

Joined placement of Vendor Block, Tip Jar, Market Bell and Auction Block
keeps ordinary placement/payment but shows the existing own-world economy
notice instead of inviting unavailable setup. Returned full-bodied cursor
Plans use the normal no-hit-test icon/name painter once in playing UI,
including bag-closed and book-open views. Pointer/controller anchors stay in
the player's viewport, with a local fallback and clip; death, trial/scenario and blocking Controls screens
retain priority. Actually parked Plans remain distinct: freeing a slot alone
still does not invoke parked reseating, an OPEN C3d replay boundary.

Web local Plan storage keeps bodies synchronously usable while transactions
run. An aborted write receives two bounded retries (250 ms then 1 s), clearing
its dirty record only on successful completion; permanent failure logs that
only the in-memory body remains. It adds no network traffic or cookies and
makes no unconditional durability claim.

### World handover protocol core (native, dormant milestone)

At the native core milestone, the `handover` library defined a bounded
checkpoint-transfer protocol without gameplay packet allocation, lobby control,
automatic publication or host-activation hooks, leaving Protocol87 unchanged.
The live integration below supplies snapshot capture, consent, supported
personal progression/ownership conversion and recipient role restoration in
current protocol v91, incorporating the private handover v90 source checkpoint
and C3d's historically accepted v89 scope over OC's v88. Combined automated
acceptance passed; the two-machine owner session remains separate.
A joined render mirror is never a checkpoint source. Existing unsupported or
unknown personal state cannot be inferred empty or donated to recipient slot0.

The canonical root context is SHA256 of length-prefixed domain
`AxeNStax/handover/root-context/v1`, invite version2, runtime32, persona32,
expiry u64 and sorted/deduplicated decoded relay URLs (u32 counts/lengths,
big-endian). Validate a curve point and canonical npub, at most8 input relays,
each at most2048 UTF8 bytes and16384 aggregate, wss without credentials/fragment.
Cosmetic world names do not affect authority. Standard HKDF-SHA256 derives a
bearer-specific NIP44 recipient with distinct root/hop labels and bounded valid
secp scalar retry; no private runtime key is copied. Retired capability identity
also binds the root recipient public key, since context alone excludes bearer.

Application stored kind1099 carries a runtime-signed NIP44v2 encrypted setup
envelope. This is an application choice, not external registration/reservation.
Only one opaque recipient p tag is public; no persona, world, manifest, endpoint
or bearer tags. Runtime/time/cipher-size/route correlation remains observable.
Exact author, tags, id/signature and bounds precede decryption. Fixed ordered
binary certificate bytes are Base64 inside a strict versioned JSON envelope;
Ready acceptance and both persona attestations are bounded signed proofs.
Invitation runtime/prefix supplies delegation authority; existing attestation
allowed-kinds fields are not claimed to grant1099. Proofs bind the exact manifest,
transfer nonce, source/recipient, lineage, generation, epoch and expiry. At most
four committed hops are allowed; hand-back is a new epoch, not reuse of old
routing state. Conflicts fail closed. Restored unsigned prefix digests are only
rollback context; fresh crypto-verified root-to-current reconstruction is needed
for successor authority. Persisted prefix advancement cannot remove known entries
or clear conflict state. Fresh relay withholding cannot prove latest authority
or exclusive single-writer operation.

Prepared is inert and never routable/activating. Its matching publication OK and
independent stored readback precede terminal source retirement. Retirement stores
exact final Committed signed bytes plus manifest/phase/epoch/capability bindings,
with file fsync, rename and parent-directory fsync, before publication power is
returned. A retirement failure quarantines the source until resolved; after
durable retirement it never resumes the old authority. Receiver durable Ready
receipt precedes Prepared receipt; durable Activated receipt follows valid
Committed stored readback and precedes gameplay admission. Duplicate Commit is
idempotent and late Abort cannot delete an activated import. Records live outside
world/autosave restoration, key by transfer, and bind retired SOURCE epoch to
certificate DESTINATION epoch minus one and exact predecessor/runtime. An actual
verified later hand-back can create a new authority; its later retirement must
still close it. Corrupt/unreadable markers fail closed. Retirement/activation are
not a distributed lock or crash-backup guarantee.

Bounds are plaintext16KiB, ciphertext21936 characters, event24KiB, relay frame
32KiB before JSON parsing; each proof4KiB. A separate one-shot subscription has
no recent-since filter and shares a25s absolute deadline,128 candidates,16 per
relay,8 original relays,4 hops and4MiB received bytes across phases/hops. Invalid
frames consume the budget. Publication requires matching OK and exact independent
stored readback, not a queued send. These APIs are dormant unless explicitly
called; ordinary rendezvous subscriptions are untouched.

Manifest limits are2MiB encoded and8MiB resident member allocations,65536 members,
240-byte paths,4096 participants,64KiB per participant member and1024 exhibit
images of at most8MiB each. Only declared regular world metadata/data, numeric
chunk paths, canonical npub sidecars/companions and flat exhibit paths are allowed;
missing required world members, duplicates, traversal, unsupported schema or
absent participant agreement refuse. Full archive decoding/extraction and agreement
verification belong to the gated snapshot adapter. Transfer is at most128MiB
compressed/512MiB decompressed,16KiB direct chunks with at most four unacknowledged
chunks,300s absolute/15s progress deadlines, exact ordered offsets and final stream
hash. Partial write failure poisons the receiver; conflicting/expired duplicates
refuse. No archive data goes through relays. Markers cap64 records per kind and
256 directory entries; capacity exhaustion preserves prior records and fails
closed. Retired-capability checks precede contact shortcuts, including an expired
old link, because legacy contact admission otherwise ignores bearer expiry.

Handover marker files use a domain-separated, versioned envelope binding marker
kind, transfer/cache id and length-prefixed payload, followed by SHA256 of that
complete prefix. The64KiB limit includes framing/checksum and is checked before
allocation; payload limit is reduced by the fixed envelope overhead. Corruption,
wrong kind/id, unknown version and trailing bytes refuse with no raw legacy
fallback. This detects accidental damage, including lineage and Activated hash
changes; it does not authenticate records against the machine owner. Fresh
retirement requires private crypto-bound construction; decoded markers cannot
mint new retirement permits. Live startup integration must additionally reverify
actual encrypted certificate context using the local runtime/#p, not infer its
inner fields from an outer event signature.

The dormant native checkpoint I/O adapter streams a compatible known-member
USTAR+gzip archive to an owned file; it never constructs an archive-sized buffer
or reloads a second live simulation. It accepts only an explicitly frozen,
personally attributed transfer copy: no positional player rows, inventory or
locks; legacy position is positive zero on each axis, health20 and hotbar0.
Personal records must already preserve that removed state. Transfer metadata
contains no source Proof-of-Play secret, owner stamp, publication endpoint or
Stash opt-in, while retaining genesis, rules, authored data and gameplay history.
Current persisted/evicted chunks override old disk files; the existing evicted
snapshot wins over neighbour-generation spill, and current all-air removes the
old disk member. Required referenced exhibits cannot be skipped. Immutable checkpoint sidecars use explicit JoinerSavev2 seeds (or, for a seat whose off-hand holds an item, the off-hand seed: Spec 04 v101) and are strictly
decoded before Ready; ordinary canonical v1/v2 migration remains separate. A participant record `participants/<npub>.dat`
(schema1, `handover::personal`) is strictly decoded by both packer and importer:
domain-framed header binding participant key, lineage, checkpoint generation and
transfer id (the importer takes these from the authenticated MANIFEST and the
member path, never from the record); then sorted unique village reputation
entries (at most2048, score−100..100), sorted unique per-mob kill counts (at most
256 known kinds), sorted unique bounty claims (at most4096) and an optional
owner-only local restore (finite pose/yaw/pitch, hotbar0..8, 36-bit lock mask).
Each count is checked before allocation, the whole member is at most64KiB,
trailing bytes/unknown schema/flags refuse, and nothing is truncated, clamped or
reset. The kill-kind index is MobType's positional bincode discriminant, pinned
exactly as `PlayerSaveData.kill_counter` already is. Installing a record replaces
only that participant's reputation/kill/claim maps and calls no reward, claim or
payout routine. The record never embeds the manifest digest (the manifest hashes
the member, the certificate binds the manifest).

Admission precedes archive transfer/Ready: a bounded source-signed direct offer
binds the complete certificate, manifest and recipient's fresh expected challenge,
verified source Authority, root context, recipient runtime/persona and validity.
A digest or caller boolean cannot construct AdmittedManifest. The import uses
the core ordered receiver/deadlines, then verifies every actual member path,
regular type, length and digest, required exhibit cross-references, exact current
world.dat schema/footer and complete positional payload. It refuses unknown,
missing, duplicate, extra, traversal/link/device/GNU/PAX extension members and
trailing compressed content. USTAR paths obey the core240-byte cap; a single
filename exceeding USTAR's100-byte component field fails instead of emitting
unbounded extension headers. Existing permissive local legacy readers are
unchanged; legacy worlds must first be locally migrated to the current format.

Hard limits remain128MiB compressed/512MiB logical member bytes,65536 members,
2MiB manifest/8MiB retained manifest allocation,1024 images/eightMiB each and
64KiB per participant. I/O additionally bounds its member/path index at8MiB
before insertion, world.dat at64MiB input/128MiB conservative decoding budget,
metadata at2MiB input/16MiB decoding budget, sidecar at2MiB decoding budget and
nesting128. The focused serde adapter suppresses sequence/map allocation hints,
charges typed elements before decode at four times inline size plus128bytes,
and charges owned body/string copies; archive/file transfer uses16KiB buffers.
Tar header/padding inflation has a separate finite cap of logical limit plus
1024bytes per declared member plus1024bytes. Smaller caller limits use the same
actual I/O paths and cannot increase these maxima.

Imports are inactive wrappers outside ordinary world layout, with immutable
`received` evidence and separate `working` members. Hashes verify BEFORE the
receiver metadata transform; its new secret and verified recipient owner stamp
have an explicit transformv1 digest in a private durable receipt bound to the
original manifest/core/world/transfer and original admission evidence. Required
writes, file syncs, nested-directory syncs, atomic no-replace rename and parent
sync must succeed. Extraction flushes each received and working member, plus
the admission and manifest, through four workers with an eight-handle bounded
queue. The workers retain the original writable file handles and all join
before the receipt is created, directory syncing, rename or Ready. Archive and
receipt flushes remain synchronous; both complete durability scans and all
directory syncs remain. Any worker error or panic refuses completion, and
cleanup joins all workers before removing scratch, including cancellation,
failed thread creation and unwind. The observer's FileSync boundary remains
before the flush is submitted. Pre-rename cleanup removes only its own scratch folder;
post-rename uncertainty preserves the import for exact restart/retry and late
cleanup never deletes it. Native no-replace uses Linux renameat2 and Android SYS_renameat2 via the
existing syscall symbol (no API30 Bionic dependency on the API24 app),
macOS exclusive rename and Windows directory rename. CP21 (CP19 review MEDIUM-2): a
filesystem or kernel that rejects the no-replace flag (EINVAL/ENOSYS: NFS, FUSE without
rename2, ecryptfs-encrypted home folders, an old Android kernel; CP22, CP21 review
MEDIUM-2: ENOTSUP/EOPNOTSUPP too, which macOS `renamex_np(RENAME_EXCL)` answers on SMB/NFS
network homes and exFAT/FAT drives, per its man page, unverified on a Mac) falls back to checking the
target absent just before a plain rename (a residual race: `rename(2)` may replace an EMPTY
folder made in between, never a non-empty one or a file); any other error fails closed. One
helper serves the import and the world-list move (`handover::rename::no_replace`; test
`handover_rename_without_the_flag_falls_back_and_still_never_replaces`). Before CP21 every
receipt on such a filesystem refused before Ready after the whole transfer. These platform paths still require their own platform validation and
this milestone does not claim portable completed handover.

Bounded admission evidence retains only the signed offer, public root context,
challenge and recorded admission time, never a bearer/private/derived key.
Historical integrity recovery returns a distinct RecoveredCheckpoint with no
AdmittedManifest, Ready, Authority or activation permission. It rechecks genuine
signatures, manifest/member/receipt bindings and root-first-hop source authority;
subsequent-hop recovery requires a source Authority genuinely reconstructed by
the controller through the existing verified chain, otherwise fails closed.
Recorded admission time permits integrity inspection/local durability retry;
current expiry/authority/Commit must still be checked by the live controller.
Normal transfer retry requires a currently verified admission. At this core
milestone, live freeze, agreement/progression authority, the recipient personal
adapter, direct control, listener latch and gameplay callers remained unwired;
the live integration below now supplies these paths.

**Live source link and freeze (current protocol v91,
`PacketType::Handover = 72`).** The combined integration retains C3d's
historically accepted v89 tags 68–71. Strict remains partial and parked,
with Mirror the default. Automated combined gates passed; the two-machine
owner session remains pending.
A source host binds one control link to an exact authenticated seat for one
transfer: slot, attach generation and verified key, all re-checked at bind,
freeze and every send/read; a departed, reconnected or differently keyed seat
breaks the link. Control frames from any other seat are dropped. The link holds
only a weak lease on its session: a session dropped without an explicit abort
is released (the recipient sent Abort) at the top of the next
`HostedServer::tick`. While frozen, `HostedServer::tick` returns at once, so
there is no admission (queued accept hand-overs wait), inbound gameplay,
simulation, grants, overdue window-event valve, broadcast or LAN heartbeat. The
selected seat's control frames are read straight out of its queue; its other
packets stay queued in order, and other seats' packets stay in their
transports. Freezing tells every joined player `Notice { paused: true }` and a
release after a freeze tells them `Notice { paused: false }`; a paused client
sends no input. A pre-retirement release unfreezes; packets still waiting are
judged by the ordinary path once, only while the seat is still that exact live
seat (same generation, connection open, so its client sees the result); a
departed, reused or closed seat's queue is discarded, never replayed. The
window-event ack timeout counts server ticks, so a freeze cannot apply waiting
events. The source notices a closed recipient connection on the pump after the
one that drained its last frames.

**Eligibility at this base (refusals, original untouched).** Re-run in full at
the host action, at consent/freeze and at the frozen capture, from values the
caller re-reads each time (`source::Live`: the signed-in identity now and the
local seat count), never from what the host action captured. One local seat only
(split-screen seats have no proven identity). The source persona must be the
signed-in identity now AND the persona of the authority this machine holds
(`phase::Authority::persona`; root: the invitation's own `h=`), so a sign-in or
profile change cannot remap seat 0. Server-wide grants, kill and breeding events
must be delivered. Every connected signed seat other than the recipient needs
that player's agreement, which this version cannot request: refuse. The
session first refuses while departed player records still await a complete save.
It reads the world folder's `joiners/` at each boundary. Any record
other than the source's and recipient's refuses (agreement), so a player who
joins and leaves during the consent window refuses rather than being left out;
a file that is not `<npub>.dat` (half-written, unrecognised) refuses; more than
4096 refuses. A connected seat whose saved record was unreadable
(`failed_joiner_reads`) refuses. The recipient must be the exact seat (slot,
generation, key), alive, with a window that is quiescent (no unacknowledged or
valve-forced event, no correction debt, no death replacement, no retired
overflow: "inventory still settling") and progression tracked since a verified
signed admission on this attach (`ServerPlayer.progression_tracked`) with zero
server-queued kill credits (`progression_credits`) in the original default-only
foundation. The current-holder/common authority exception and its exact current
fence requirements are specified in the checkpoint37 section below; a readable
record alone never proves all credits portable. Obligations
use OC's predicates (v88): every connected joiner the checkpoint includes must
satisfy `ServerPlayer::obligations_proven_zero()` (a `Complete` session history
and an empty effective debt, so a session that began from a v1 or unreadable
record, or overflowed, refuses even with a settled window), and the recipient's
own record, captured at the frozen boundary and about to become host seat 0,
must satisfy `JoinerSave::obligations_proven_zero()` (no record is proven); a
trusted local seat has no debt machinery, so converting a record with owed units
would erase them. The source's own seat-0 record is written by OC's
`JoinerSave::from_parts` (empty owed, `Complete`). The caller
supplies the RAW WorldSave built from the frozen real seats, carts and kept mobs
by the same `save::build_world_save` the ordinary save uses (which returns
`None`, never panics, for no seats); the SESSION neutralises its copy: proven
source seat0 `LocalPlayer(0)` owners of vendors, tip jars, auctions, plots and
market hubs and `local-player-0` pet owners become the source npub; npub owners
stay; any other seat number, any auction bidder, raid contribution, killing
blow or raid kill row, a kept steed (`kept_by`) or a legacy row pet list
refuses. Positional player rows, legacy seat0 fields, the host's waypoints and
its Satoshi-guide state are stripped; player state travels in the source's own
sidecar and participant records. The packer independently refuses any
remaining seat-numbered owner, bidder, raid row, `local-player-` pet, kept
steed, waypoint or guide state.

**Live session to Ready (first live checkpoint; inert, recoverable).** The host
action (`handover::live::source::HostAction`: exact seat, captured signed-in
key, world name) and the recipient's consent (`RecipientConsent`, echoing the
exact transfer, world name and source npub it was shown) are typed values only
a caller acting on the player's own choice constructs; nothing accepts by
default or on a timer. Control frames (`live::wire::Frame`, bincode, at most the
ordinary 64KiB payload, text fields 8KiB, parts 16KiB, no trailing bytes) ride
the existing authenticated direct game connection, never a relay. The joined
`RemoteClient` routes Handover packets into a bounded inbox (32 frames,
256KiB) for its game loop, so the recipient keeps playing while it decides.
Order: Propose (transfer id, world name, source npub, the source's fresh
challenge, root invitation fields, lineage). Before any consent is shown the
recipient (`RecipientSession::propose`) checks the proposal against the host it
VERIFIED when it joined (`recipient::JoinedHost`: the persona from online
play's verified answer and the runtime it connected to): the root runtime and
persona must be that host's, the displayed source npub must be that persona's
npub, and the lineage must be the one the root derives
(`wire::root_lineage`, a domain-separated hash of the root context digest, so
a new invitation is a new lineage and no lineage is taken on the source's
word). A join that verified no host identity cannot receive a handover. A
Decline goes back over the joined connection and play continues. On consent the
session takes the joined connection out of the `RemoteClient`, which is parked
(it reads and sends nothing and is not treated as a lost session; leaving the
joined world cannot reach the link), and sends Accept (recipient runtime key,
its persona's player attestation, a runtime-signed acceptance over domain,
transfer, source challenge, world name and source npub, plus the recipient's
own fresh challenge). The source verifies the attestation persona equals the
seat's verified key, re-runs eligibility, then freezes. The frozen caller
supplies the sanitised transfer metadata, the raw save (above) and the source's
own seat0 sidecar (`live::capture::local0_sidecar`, the sidecar's own encoder,
markers only for private Plans) and participant record (`local0_progress`,
with pose, view, hotbar and lock mask).

The seed encoder is pure. Once the two current records settle, before packing
or disclosing the invitation bearer, the source checks its private Plans in
the bag, off-hand, cursor and crafting grid (`capture::hold_local0_plans`).
For each complete, non-bundled body, `plan_store::keep_held` rechecks the
local file under the store lock even when the cache is warm. It rewrites a
missing or damaged body and protects it from a refused take's clean-up. A
failure stops the handover, releases play and lets the host retry after
fixing storage. Files and permanent `.held` marks already made stay on this
device even on cancellation. Marker-only entries remain references. This
check provides no missing body for a reference and cannot check another
player's device. Private bodies and signing secrets stay out of the sidecar.

The session adds the recipient's sidecar and current participant record
from its server copy (the low-level empty fixture can use the default),
signs the source's own agreement with its runtime key over a distinct domain
(`source-agree/v1`: transfer, source challenge, world name, recipient npub),
binds both agreements' hashes (the recipient's is the hash of its signed
acceptance), packs, certifies (epoch = authority epoch+1, predecessor =
authority's committed hash, expiry clipped to the invitation) and sends the
manifest in parts, the signed offer bound to the recipient's challenge plus
the source agreement, then 16KiB chunks with at most four unacknowledged. The
recipient follows the first hop only (the invitation's own runtime/persona
offer); a later hop refuses until the verified chain lookup is wired. It
verifies the offer, the source agreement's signature by the certificate's
source runtime and content, and that the manifest's agreements are exactly
those two hashes, imports into a fresh non-overwriting inactive directory,
completes the durable checkpoint, binds a latched QUIC listener that refuses
every connection (a connecting client gets `CONNECTION_REFUSED`; no
broadcaster, relay subscription or admission path), signs Ready over the
SOURCE's challenge, persists the Ready receipt and only then sends Ready. The
source verifies Ready and stays frozen (Prepared/Commit/retirement are later
boundaries) and keeps reading: a recipient Abort after Ready releases it. The
source gives up and resumes if the recipient doesn't answer the proposal within
300s or goes 60s without a message while streaming. Gameplay packets that
reach the recipient's session before the freeze are parked (at most 4MiB). Any
refusal, Decline or Abort before retirement releases the freeze; the recipient
removes its own inactive checkpoint if it aborts before Ready and keeps it
after; a pre-Ready abort hands the connection and the parked gameplay back to
the joined client, which resumes in order (past the bound, the player rejoins).

**Game callers (`handover_game`, native).** The host action is the Online
panel's `Hand this world to …`, one row per present, authenticated seat
(`HostedServer::handover_seat`: connected, handshake done, server-simulated,
verified key, live attach generation); the click carries the drawn row's
`(slot, attach generation, key)`, which `begin_handover_with` compares with the
seat re-read at the click (a mismatch starts nothing and says the seat changed,
review L6), never a label or a remembered npub. Only a host that lends its one
world to its server can hand it over (`lends_host_world`; a `--no-lend` host,
whose joiners' block-use contents live only in the server's copy, is refused
with `copy::NO_LEND` at every boundary, review L3). Only an
online-hosted world can offer a handover: its root context is the live
invitation's `k`/`h`/`x`/`r` (`OnlineHost::root_context`, bearer excluded), the
runtime key is the one the host answers with, the lineage is
`root_lineage(root)` and the authority is the root's (epoch 0, so the first
checkpoint generation is 1). The transfer metadata is the saved meta with the
live world's `total_work` and `total_ticks` (review L4: the saved meta can be an
autosave behind), then sanitised. The snapshot world id is fresh per checkpoint
(worlds carry no UUID at this base). The signed-in identity is re-read at
every boundary. At the frozen capture the game supplies the RAW save built
exactly as a save would (`build_world_save` over the real lent `World`, ECS
carts and kept mobs, and the actual `PlayerSlot`s), the world's own `chunks/`
and `exhibits/` folders when present, and seat 0's sidecar and record from
the real seat 0 and the hosted server's run id. A joined client remembers the
host it verified (`GameState.joined_host`, set from online play's verified
answer persona and the runtime its answer was verified against; a LAN join
verifies none, so a proposal there is declined). Its game loop drains the
`RemoteClient` handover inbox every frame: a Propose becomes the consent
screen (copy in `handover::live::copy`, proposed and awaiting owner review:
world name, source npub, what comes across and what may not — loose drops,
things in flight, wild animals and monsters — that the copy is stored on this
machine, and that once the handover finishes the world appears in their world
list to play or host); a refused
or unverifiable proposal is answered with a Decline. Every Decline is typed
(`wire::DeclineReason`: `Player`, `Busy`, `UnverifiedHost`, `NotReady`,
`Invalid`) and the source shows the reason (`copy::host_declined`), never a
silent no. Handing over is online-hosted only in this feature version (a LAN
host gets `NEEDS_ONLINE`); a recipient whose join verified no host declines
`UnverifiedHost`, which the host shows as "can't check who is hosting — they
need to join through the online invite to receive this world". The handover
window, whenever it has something to click (consent or Cancel), joins the
cursor-release predicate (`GameState::cursor_must_be_free`, beside
`p0_ui_modal_open`, the death screen and the end card), so a recipient can
answer mid-play; in Playing it is interactable exactly when the cursor is free.
Its Accept and Decline arm 0.75 s after the window first shows
(`CONSENT_ARM`, review L7): an earlier click is ignored, so a click already
under way can't land on Accept. Since protocol96, Accept enters `Draining`:
the same normal `RemoteClient` retains its connection and UPnP lease while it
applies the ordered pre-freeze output. A fresh ephemeral UDP socket is reserved
for the later latched listener. Only the actual checked-fence park moves the
connection and lease into the recipient session (`RecipientSession::hold_lease`,
renewed by its pump). Leaving while still draining sends Abort through the
normal owner before teardown; after actual park, leaving the joined world
(`stop_online`) can't release a mapping
the parked link may rely on; it returns to the joined game if the link is
handed back, and is given back to the router when the session ends without
it (review L5). The control pump (`poll_handover`) runs every
frame in every mode next to `poll_online`, never from the game tick.
**As built since D2c3 (06676fd3; corrected here 2026-12-05, OLD-GPU-RED):**
leaving the joined world before `Prepared` cancels the handover. In
`Accepted`, `Receiving`, `Importing` and `Ready` the recipient's personal
control needs its joined client, so the next pump with no `RemoteClient`
aborts ("The joined participant left during handover.", sent to the source
as an Abort, which resumes). This replaced the earlier rule that a session
past actual park kept its connection and continued to Ready after the
joined world, `RemoteClient` and HUD were gone. From `Prepared` on, the wait
still outlives the world (below). An unanswered proposal is declined on
leave. Tested (`game_harness_handover_recipient_consents_while_joined_and_leaving_before_prepared_cancels`). A source handover is cancelled when the host leaves, before any save
and while the world and link still exist; the lobby then says so in its
`menu.notice` (a toast set in the world would never be drawn there). On a pre-Ready abort the
recipient's connection and waiting gameplay go back to the parked
`RemoteClient` (if it can't be resumed, the player leaves with a notice).

While a handover freezes this machine's world, or the host a client joined
has paused play (`Notice{paused}`), or its recipient is draining or a session
holds the client's connection (`handover_holds_play`): `GameState::tick` returns at once (no
simulation, local edits, grants, decay, raid credit or autosave), the frame
path produces no gameplay intents, `network_send_input` sends nothing, chat
commands are refused, `save_live_world` (every pause Save) refuses with "play
is paused for a handover; cancel it first" (Save & Quit and close-save leave the
world, which cancels the handover first and then saves), and `poll_online`
answers no online call (no admission). HUD dialogs and world settings (review
M-A): as a source freezes, before its capture, every HUD dialog that only points
at the world closes (`PlayerSlot::close_hud_dialogs_for_freeze`: chests,
furnaces, dispensers, packs, signs, vendors, bounty board, tip jar, repair bench,
market hub, auction, bazaar, plaque, bell, inspect, Plan capture, the inventory
explorer, villager and guide dialogue; the crafting screen stays open but gated,
since its grid and cursor items are part of the captured window). One central
gate in the per-screen HUD loop then holds every dialog still open while
`handover_holds_play` (a frozen source, a paused or parked joiner): it draws a
disabled pause notice in the dialog's place and runs none of its actions — no
container move, craft, sign edit, trade, bounty claim or payout, Plan mint or
creative give. The pause menu's world settings (difficulty,
creative switch, Try again, a split-screen player's leave; no Stash toggle is shown on native, Spec 02 §8) pass through
`handover_gate_pause_click` and are dropped with a notice while play is held.
A parked connection is not a connection for requests (`send_request` settles
them as unsent, never writing into the parked transport). A pre-Retired cancel
lifts the gate. The lent
tick's tripwire expects zero runs of every shared system while frozen. The
render keeps running and the handover window shows the status, Cancel, and
for joiners the paused banner. Releasing the freeze resets the tick timing so
no catch-up burst follows.

The frozen pack runs off the frame thread (review M-B): at the capture the
session copies the frozen cut into an owned `checkpoint::Snapshot` (loaded
chunks as their persisted bytes, bounded by the pack's chunk count and
logical-size limits; the neutralised save; the participant rows), then
`pack_snapshot` (disk chunks, exhibits, hashing, gzip) runs on a
`handover-pack` worker thread. The source stage is `Packing` meanwhile: the
frame renders, the control pump reads frames (a recipient Abort releases),
Cancel works, and every `HEARTBEAT_SECS` (5 s) a `Notice{paused}` keeps the
recipient's stall deadline fed. The worker's result carries a generation and
transfer id; the pump drains it every frame, even after an abort, and uses it
only if both match and the stage is still `Packing` (the generation fence).
Abort sets the worker's cancel flag (checked before every member) and bumps
the generation, so a cancelled or superseded pack's result is dropped and its
`PackedCheckpoint` removes its scratch; it can never be offered or sent (the
link is also released). A dropped session drops the receiver, so the worker's
result is dropped where it finishes. A worker that ends without a result (a
panic) is a refusal while the session still waits for it (`Packing` has no
stall deadline, so it must not wait forever): the source aborts and play
resumes. While frozen, every other seat's packets
move into its own bounded inbound queue without being processed; a seat that
overflows the bound is read no further and is disconnected at release by the
ordinary overflow kick (review L1). Stall deadlines (review L2): the source
times out a silent recipient at `STALL_SECS` (60 s) while streaming and after
Ready (`ReadyVerified`, until Prepared advances it); the recipient times out a
silent host at the same `STALL_SECS` in Accepted, Receiving and Ready. Before
Retired a timeout is an abort: play resumes on both sides.

The recipient's import runs off the frame thread too (review M1): when the
last byte arrives the session hands its `Import` to a `handover-import`
worker (stream finish, extract, tree sync, receipt verify, no-replace rename,
parent sync) and enters `Importing`; the frame, Cancel and the pump keep
running, and every `HEARTBEAT_SECS` the recipient sends `Notice{paused}`,
which the source accepts while `Streaming`. While streaming the source's
stall clock advances only on progress (CP3+4 review LOW-3, CP5 review
LOW-5): a new-data `Ack` (not a repeated one), `Ready`, and a `Notice` only
once every chunk is acknowledged (the recipient is importing); a repeated
Ack or an early Notice is no evidence the transfer moves, so a recipient
that sends only those times out at `STALL_SECS`. The total deadline still
bounds the import heartbeat. The worker's result carries a generation
and transfer id and is used only while `Importing` (the generation fence).
Cancelling stops the import at its next file boundary (its observer refuses);
the worker and the session decide under one lock who discards the inert
import, so a cancelled or superseded import never reaches Ready and leaves no
folder, Ready marker or inert marker. A worker that ends without a result is
a refusal and the session discards. The recipient reads waiting frames before
its stall check, and its stall clock restarts when the import finishes.

Remaining frozen-gate paths (review LOW-1/4/5): an overflowed guest's
transport is replaced by a closed one at once (its reader and connection
end; the leave and save still wait for release). The host-action rows are
egui widgets identified by the seat (slot, attach generation, key), so a
press on one seat's row cannot complete as a click on the seat that replaced
it; the click carries that row. The trial-complete and scenario end-card
"Try again" and every crafting-screen close (Esc, the topmost-panel close,
the pause key) go through `handover_blocks_world_action`: while play is held
they are dropped with the paused notice (crafting stays open; its grid and
cursor items move nowhere).

Housekeeping (CP3+4 review LOW-2/6/7): an overflowed guest whose release
comes outside the lend (a cancel from the frame's control pump) is kicked
inside the next lent tick (`deferred_overflow`, drained beside the deferred
operator kicks), so its leave settles grants, window and death on the
authoritative world before its record is saved. The source host keeps its
pointer (mouselook, break, place, attack) while the recipient decides, since
its world still runs; only from the freeze does the handover window free the
pointer (`handover_game::source_wants_pointer`), and in `Proposed` its
Cancel is reached through the pause menu. A source session dropped without
`abort` sets its pack's cancel flag. Orphaned `.handover-pack-*` scratch
(a crash while packing) is swept at native start-up and before every new
source session (`live::inert::sweep_pack_scratch`, at most 256 entries, only
that prefix, never a symlink). At process exit a recipient session's router
lease is given back within the same 1.5 s bound as the online host's own
(`HeldLease::give_back_within`), not on a detached thread.

Whole-operation deadline (P4): heartbeats keep the per-phase stall timers fed,
so both sides also hold one total deadline, `OPERATION_SECS` = 15 minutes,
from the recipient's consent (the source: the verified Accept that froze it)
to the recipient's Activated. Hitting it before Retired is an abort that
restores play on both sides (`copy::TOO_LONG*`); after Retired only exact
retry of the same Committed bytes or quarantine.

Stored setup certificates (P1): `stored::publish_readback` (EVENT, a
matching OK, then a fresh subscription that must return the exact bytes) and
`stored::readback` (the same fresh-subscription readback, for an already
verified event the caller did not publish: the recipient witnessing the
Committed before Activated) are the only producers of `StoredProof` (its
field and constructor are private to `stored.rs`, pinned by a source scan,
`handover_stored_proof_has_exactly_two_producers`); both talk
to a relay in the invitation's own `r` list (the players' "Your relays"),
never an AxeNStax relay, and carry encrypted setup certificates only.
Production accepts only `wss://` relays (`context::validate_relay_strict`,
compiled into every build and pinned by a unit test refusing `ws://`
loopback and plaintext); a test build additionally accepts the in-process
loopback relay fixture (`handover::relay_fixture`, `ws://127.0.0.1:<port>`),
which every stored-publication test uses. No test reaches a real relay.

Recipient readback constraints (coordinator ruling, CP6; CP5 review
MEDIUM-1): `readback` witnesses only a `Verified::Committed` (the core asks
the receiver for no Prepared witness: `Receiver::prepared` takes none), whose
core belongs to the root context being asked (context digest, root runtime,
persona and expiry), by exact event id equality; it opens a NEW subscription
on a relay that root names, charged to the caller's operation `Budget`,
after the event is known; never a cached or locally held copy, never a
publish connection's OK. A different stored event from the same author on
the same route, or no relay EVENT at all, is never a witness.
`VerifiedPrepared` and `VerifiedCommit` (both now defined in `crypto.rs`)
have private fields: only `crypto::open`/`open_candidates` construct them in
a production build (test builds have `VerifiedCommit::for_test` for the
certificate-prefix tests' synthetic commits). Phase tests mint every
`StoredProof` through the loopback relay, as production does.

Authority sidecar (D7, first slice; CP6). A world's handover authority state
lives in its own folder's `handover/` directory, a `MarkerStore` (temp file
0600, sync, rename, directory sync, injectable boundary failures): the
source's `retired-<transfer>.dat` is `phase::Retirement` (certificate core
with lineage, epoch and root context, the Prepared binding, the exact signed
Commit bytes, the retired root capabilities and, since CP9 (record v2), the
root's relay URLs), written by `phase::Source::retire`. Nothing secret is in
it: no bearer, no root secret, no key material. The relays are bound: with
the core's root runtime, persona and expiry they must hash to the core's
context digest, or the record doesn't decode. An undecodable record (a v1
record included; the format is unreleased) reads as unreadable and is still
refused. Beside it, once the Committed is proven stored, the resumer writes
`published-<transfer>.dat` ("Committed published": transfer and Commit hash,
deterministic so an exact retry lands the same bytes). No `WorldSave` field
is added. The open guard
(`live::authority::open_guard`) refuses on ANY retirement record there
(`RETIRED` if it decodes, `AUTHORITY_UNREADABLE` if not) and on an
unreadable directory (fail closed), never filtering by lineage (a new host
session re-mints its invitation). It is read-only (CP6 review LOW-5:
`symlink_metadata`, `read_dir` of at most 256 entries, a bounded read and a
decode; it never creates, writes or syncs). CP6 review M-1: it sits at the one
choke point `save::save_refusal_in` (`WorldSaveError::Retired`), which every
opener and writer passes through: `world_open_refusal` (lobby/open, online
host start, dedicated-server start), `refuse_write_over_newer_save`
(`save_world`, `write_world_folder`, the five-minute `autosave_world`,
`GameServer::try_save`) and `save_world_meta`; `load_world`, `load_autosave`,
`personal_adapter::checked_record` and `save_live_world` also check it directly. A
late save job therefore can't rewrite retired authority.

The late-save fence (CP14; `save_fence`). Every writer into a world's folder
but one runs synchronously on its caller's thread: the world save (`save_world`,
`write_world_folder`, the first save's staged chunks and their publication),
chunk files and chunk deletions, `save_world_meta`, `clear_autosave`, joiner sidecars (`joiner_stage`, with the
matching world save), the exit save (`save_live_world`, which also refuses a
frozen world itself), `GameServer::try_save`, and the damaged-file set-asides
a load makes (`quarantine_corrupt`, `keep_damaged_copy_once`,
`copy_damaged_aside`). The exception is the client's five-minute autosave with
its metadata and its joiners' sidecars, which writes on a thread of its own
(Spec 02 §8.4, 2026-12-14). `poll_handover` finishes one under way before every
pump while a handover is on, and `save_fence::raise` waits for the whole of it
before it takes the commit lock. So no save is in flight on another thread at
the freeze; the fence makes that structural.
`HostedServer::handover_freeze(world_dir)` raises a per-world fence before
the capture is taken; raising takes the commit lock, so a commit already
under way finishes first and the capture reflects the last save that landed.
The native undo journal and the private joiner recovery copies run on the
thread that saves (Spec 02 §§8.2.1 and 8.4). Publishing or retiring the journal,
restoring a previous file and selecting a joiner copy all respect the fence.
Every commit, including atomic renames, staged publication, chunk and
autosave deletions and set-asides, checks the fence under that lock
immediately before it commits. A fenced commit is
discarded (its temp file removed, one log line) and its save returns the
error. Writers also refuse early (`refuse_write_over_newer_save`,
`meta_write_blocked`), before any temp file or folder. The fence lifts only in
`handover_release` before retirement (an abort that unfreezes); a retired
link marks it retired and it never lifts in that process; the retirement
record keeps the world refused after a restart. CP15 (CP14 review MEDIUM-2):
deleting the world (`save::delete_world`) forgets its fence once the folder
is gone (`save_fence::forget`), so a new world made at the same folder name
in the same process saves (tested: retire, delete, recreate, the save lands). A HostedServer torn down while
frozen before retirement leaves the fence up for the process (fail closed)
until the session aborts: the game's server-gone path calls
`abort_without_server`, which lifts it after the abort record (CP14b).
No save writes under a world's `handover/`: the save's commit refuses a path
there (a world folder being a fenced folder, a child of the worlds root, or a
folder holding `world.dat` or `world_meta.json`). Tested: a save held at its
commit point across freeze and retirement is discarded (the retirement record
byte-identical, the world's files unchanged since the capture, the world still
refused); a frozen world's autosave is refused and lands after an abort.
Windows: the marker
and inert stores skip the directory fsync (a directory can't be opened as a
file there; the rename is NTFS-journaled, as for ordinary saves). CP15 (CP14
review HIGH-1): every re-sync of an EXISTING file (the identical-record
re-persist that `Resumer::adopt` runs before any publication, and a reused
stale temp) goes through `crate::fsync::sync_file`, which opens the file with
write access on Windows (no create, no truncate): `FlushFileBuffers` refuses a
read-only handle, so a read-only re-sync failed every time there and nothing
was ever published. Directory syncs go through `crate::fsync::sync_dir` (a
no-op on Windows). Plan-store checked directory creation and post-rename
durability also use this helper: a Unix failure remains mandatory, prevents
caching or release of the owned body, and permits a later retry. The Plan-store
Windows branch retains its file-sync/rename policy without directory sync.
A source-guard test pins that no `File::open` + `sync_all`
/ `sync_data` remains anywhere else in the engine. CP16 (CP15 review
HIGH-1): that guard missed an import's receipt, which opened each received
and working file read-only in one file and synced it in another, so on
Windows no import could ever complete. The import's re-syncs now go by
path through `crate::fsync::sync_file` (`checkpoint::import::sync_existing`,
after the regular-file check), a handle the code itself opened for writing
is synced through `crate::fsync::sync_written`, and a second guard pins
that no `sync_all(` / `sync_data(` call exists anywhere in the engine's
source outside `crate::fsync`. Those lines are not compiled or tested on
this Linux-only build. CP17 (CP16 review MEDIUM-1, LOW-4, LOW-6): that
second guard could be dodged through its own escape hatch
(`sync_written(&File::open(p)?)` was green, as were a spaced `.sync_all (`
and a basename-only exemption), so `sync_written` now takes
`crate::fsync::Written`, a handle only `crate::fsync::open_written` makes
(it forces write access onto the caller's options): a read-only handle no
longer compiles there (CP19, CP17 review LOW-2: `Written` has no
`DerefMut`, so its inner handle can't be swapped; a Windows caller's
`access_mode` could still narrow it, and none sets one). The guard bans `sync_all` / `sync_data` as an
identifier (any spacing, split lines, a path reference) everywhere but the
exact file `src/fsync.rs`. The ledger is opened through `open_written`
with read + write and NO `append` (CP19, CP17 review LOW-1: std's Windows
mapping drops the write access whenever `append` is set, so CP17's
`append` + `write` handle was still append-only there), and each write
seeks to the end first; the ledger's process-wide lock serialises writers
(Windows' `FlushFileBuffers` documents a write-access requirement;
unconfirmed on Windows itself). An import's re-sync by path goes through
`crate::fsync::sync_regular`, which opens without following a symlink
(the last path component only) and, on Unix, with `O_NONBLOCK`, refusing
the handle unless fstat says it is a regular file whose device and inode
are the checked path's (CP19, CP17 review LOW-9: a FIFO or another file
swapped in after the check is refused, never waited on; tested through a
test-only hook between the check and the open). On Windows there is no
identity check (std has no stable file-index API): the check-then-open race
is closed on Unix only.

Bearer, Prepared and retirement (CP7 slice A). `SourceConfig` carries the
bearer of the online host's LIVE invitation (`OnlineHost::live_bearer`, the
one `online_admission`'s `Accept(ByInvite)` checks; `live::bearer::Bearer`:
zeroed on drop, `Debug` redacted, no `Display`, no `Serialize` of its own:
serialised only inside `Frame::Bearer`, through `wire`'s private
`bearer_field` module, CP8 review LOW-4) and the source runtime's player attestation. No live
invitation (expired) refuses with `NO_LIVE_INVITE`; a world never saved
stops before disclosure (`NEVER_SAVED`). `verify_accept` returns the
recipient attestation it verified (H2); Prepared and Commit seal it as the
successor's. On the pump after Ready verified, the source seals the inert
Prepared to `crypto::recipient(root, bearer, None)`, sends `Frame::Bearer`
inside the authenticated direct session (the point of no return for the
bearer), then publishes Prepared and reads it back on a fenced
`handover-publish` worker (its own reactor; relays in the invitation's
order until one stores it; one `stored::Budget` for the operation, moved
back to the session after each publication). `publish_readback` refuses a
certificate of another root before any socket (CP6 review LOW-2). On the
stored witness the source sends the exact Prepared event (`Frame::Prepared`).
The recipient derives the key from the disclosed bearer and refuses
(`WRONG_BEARER`, import still inert and discarded) unless the event's `p`
route, decryption and core all match; it then persists Prepared, clears the
inert marker and only then sends `Frame::PreparedAck`: an event signed by
its runtime over `prepared_ack_content` (transfer, Prepared event hash and
a bearer possession proof, `wire::prepared_ack_proof` =
HKDF(bearer, C, "prepared-ack", Prepared hash); CP7 review LOW-2: the root
capability is computable from Prepared's public `p` tag and C, so it proves
nothing; CP8 review LOW-2: an ack the recipient's runtime signed with the
v1 capability, another bearer's proof or a proof over another Prepared hash
aborts, rotates and leaves the world unretired, each pinned by a test). The source verifies it (signer = recipient runtime, exact
content), re-runs every boundary check (identity, seats, authority persona,
saved records; also at disclosure, CP7 review LOW-3), seals the Commit locally, opens it under
the bearer's key, and durably retires (`phase::Source::retire` into
`<world>/handover/`) with the exact Commit bytes and the retained copy's
fresh id, before any final bytes escape. A retirement write error leaves
`RetirementUncertain` (frozen, quarantined). Heartbeats (`Notice`) go out in
Packing, ReadyVerified, Publishing, Prepared and Retired; the source's
stall clock restarts when it sends Prepared and on entering Streaming (CP6
review LOW-4). From Retired nothing resumes the source: Cancel, a late
Abort and every deadline (stall and the 15-minute cap) are ignored. At
Retired (or `RetirementUncertain`) the session marks the server's link
retired (`HostedServer::handover_mark_retired`, CP7 review HIGH-1): from
then on `handover_release` and `handover_reap` do nothing, so dropping the
session sends no Abort and lifts no freeze; only tearing the HostedServer
down ends it. Leaving the world or closing the window past retirement saves
nothing and touches nothing on disk (`SaveChoice::Abandon`, forced by
`leave_world`) and tears down the world, its HostedServer and the online
host; the Cancel arm ignores a click past retirement. The Committed
publication is not stopped by any of that: see "Committed publication"
below. The recipient stores the bearer durably before its ack and waits
for Committed in the background: see "Recipient: durable bearer and
activation" below (CP10, CP7 review HIGH-2). After
Prepared the recipient never deletes the import: any failure ends its
session `Quarantined` (import, markers and received world kept). An abort
after the bearer was disclosed but before Retired resumes play and rotates
the invitation: every caller that ends a source handover (Cancel, leaving,
the pump, including a pump that finds the HostedServer gone, CP8 review
LOW-1) goes through `GameState::end_source_handover`, which reads
`needs_invite_rotation` and calls `OnlineHost::rotate_bearer`. Only the
bearer changes: the expiry, relays and host fields stay, so the root
context and lineage are unchanged (CP7 review MEDIUM-1 + LOW-7); old invite
links stop admitting at once (no grace), and the toast says so. Tested
in the real game (CP12, the CP9 step 3 game test): Cancel in Publishing
and in Prepared ends the session, changes `live_bearer()`, the old invite
is refused and the new one admitted, and the root context is unchanged. Personas
the old bearer already admitted stay on this session's allowlist, so a seated
guest stays, but its owner loses it too: rotation drops every claim, because the
bearer may have left the machine. `mint_fresh_invite` (new
expiry) stays the UI's "new invite". The handover session's own copies are
zeroed: the bearer is wiped with `zeroize` on drop, and the buffers this
code owns that held it (the source's encode buffer, the host's packet
buffer in `HostedServer::handover_send`, CP8 review MEDIUM-A, and the
recipient's received packet) are zeroed after use (CP7 review LOW-1).
What crosses is the bearer and nothing about who used it. No admission, contact row or
session allowlist entry goes with a world: the new host starts from its own book
(`start_online_host`) with no guests. The owner of a claimed bearer does not cross
either, since carrying it needs a new field in `Frame::Bearer` and in the Prepared and
Activated records, so the first persona to present the bearer on a continued host owns
it there, and that claim lasts for that host's process.
Copies that remain in this process and are not wiped: the transport's
channel copy of each packet (`data.to_vec()`), its send queue and socket
buffers, the QUIC/TLS stack's plaintext and the serialiser's internal
buffers; the live invitation itself, held in memory by the online host
while it hosts (its bearer, and every invite link string made from it: the
Online panel, `/online` chat lines; a link copied to the OS clipboard sits
outside this process and can outlive it, for instance in clipboard history); and the HKDF state (the
extracted keys in `crypto::recipient` and `prepared_ack_proof`, and the
derived recipient keys); and, on the recipient, the payload buffers that
carried the bearer into its Prepared receipt and Activated record are
zeroed after the write, and so (CP14, CP10 review LOW-4) are the marker
store's encoded write buffer and every read of a record (`MarkerStore::read`
and the open guard's bounded read return `Zeroizing<Vec<u8>>`, the raw file
buffer included; CP16, CP14 review LOW-3: every such read, and the
comparison read of a stale temp, fills one `Zeroizing` buffer sized to the
file before the read starts and reads at most one byte more, so it never
reallocates (a freed partial copy) and a read that fails part-way is zeroed
too; a file that changed length under the read is refused; existence checks such as `Receiver::restart`'s and the
quarantine check use `MarkerStore::exists` and decode nothing); the kernel's
page cache is not. `handover/` and the marker folders are created 0700 (an
existing one is tightened) and every record is 0600. `save::fork_world`
never copies a world's top-level `handover/` (defence in depth). CP15 (CP14
review MEDIUM-1, decided: a refused world can't be forked): `fork_world`
refuses any world `save_refusal_in` refuses (retired, an import not yet
Activated, an unreadable handover record, a newer save), as loading and
export do, and the lobby's Fork is gated by `world_open_refusal` like Play
and Host (the card shows the refusal line). A fork of an Activated import is
a clean copy with no record and no bearer (tested; a retired world's fork is
refused and makes no folder). Host start from the imported world and the
retained copy are the next slices.

Committed publication (CP9). One background resumer per process
(`live::resumer::Resumer::global()`), owned by nothing a world owns:
leaving the world and dropping `GameState` never stop it. Quitting the
process does (a detached thread doesn't outlive `main`). Every way out goes
through one exit function, `GameState::exit_app` (CP12, CP10 review
MEDIUM-1): the window's close button, the lobby's Quit, Esc in the lobby and
the self-updater's Restart (the lobby's two are `MenuAction`s and the event
loop exits after the frame; none of them calls `process::exit`, whose only
remaining client uses are start-up failures: an unsupported GPU and a
failed verification run). It lets online
hosting go (the router-lease grace), closes the world as the close button
always did (`close_window`; a failed close-save keeps the window and runs no
grace), and only then, after `leave_world`'s last-chance hand-off, gives a
Committed publication in flight a bounded grace of at most 10 s
(`Resumer::finish_within`), waking any job sleeping out its backoff so it
attempts at once and never blocking longer. Only a source publication holds
the exit: with none in flight it returns at once, and a recipient's wait for
Committed never holds it (it can't finish before its source publishes, and
resumes at the next start). The updater relaunches only after the grace.
What isn't done then resumes at the next launch from the record (CP9 review
MEDIUM-2). Tests: the lobby's Quit reaches the exit function; the grace
returns at once for an import's wait and waits for a publication. At Retired (or `RetirementUncertain` whose record reads back, CP9 review
LOW-4) the source's pump hands it the publication
(`SourceSession::hand_publication`; handed only when the resumer took it or
already holds it, otherwise logged and retried at most once a second, with a
last try when the session ends; a panicking job leaves the job set through
a drop guard, CP9 review LOW-1); at start-up
(`native_boot_services` calls `Resumer::boot`, pinned by a test)
`Resumer::resume_all(worlds_root)` takes over every world whose
`handover/` holds a retirement record and no "Committed published" record
(bounded scan over the world folders as the world list sees them, a
symlinked folder included; `handover/` itself must be a real directory; it
never creates `handover/` and never opens a world). CP14 (CP10 review LOW-8): nothing is published from a record that is only
visible. `Resumer::adopt`, the one path both the live session's hand-off
and the start-up scan take, first re-persists the identical record (retirement or abort)
(`RetiredCommit::persist_again`: the digest must be the permit's, and
`persist` returns Ok only after the file and the directory are fsynced
again); if that fails nothing is taken over (the session retries, the scan
resumes it at the next start). This covers a `RetirementUncertain` record
that merely reads back and a record a crash left after its rename but
before the directory fsync, so "no retirement record" at a later boot means
no Committed was ever published (tested: a failed re-persist at start-up
publishes nothing; the next start-up publishes). An uncertain retirement
whose record never landed logs once, not every second; an already-published
record is handed silently; a recipient whose import is already Activated or
quarantined doesn't log its hand-off. CP13 (CP10 review
MEDIUM-2 + LOW-1): **the install-local handover ledger** decides which
records are this install's, not the runtime key. `handover::ledger::Ledger`
is one append-only file, `<data root>/handover/ledger` (0600; beside, never
inside, the imports folder, and outside every world, so a world zip can
never carry it). Each line is `v1 <transfer> <s|r> <ret|abt|rcp> <SHA-256 of
the record's exact payload bytes> <checksum>`: the transfer id, the role
(source or recipient), the record kind (retirement, abort or receipt), the
digest of exactly the bytes handed to `MarkerStore::persist` (what `read`
returns), and the first 8 bytes of the SHA-256 of the rest of the line. A
torn or damaged line is skipped and the rest are kept (an append after a
torn tail starts a new line first); reads are bounded (8,192 entries and
their bytes) and fail closed past the bound (nothing listed, appends
refused). The entry is appended and fsynced (plus a directory fsync when
the append created the file) BEFORE the record it authorises. The open ledger
handle holds an exclusive file lock through its bounds check, append and sync;
another game process cannot overwrite a pending entry with a stale end offset.
Contention and unsupported or failed locking refuse promptly, without appending
unlocked or waiting on the frame thread. The file keeps write access on Windows;
it uses no append-only handle. All retirement, abort and receipt appends share
this path, and the entry/byte bounds remain unchanged:
`phase::Source::retire` before the retirement record (a failed ledger write
fails the step as a failed persist does: `RetirementUncertain`, no record),
`phase::Receiver::prepared` before the Prepared receipt (no receipt, no
ack). The resumers (`resume_all`, `resume_imports`, and the in-session
`adopt`/`adopt_import`) act only on a record whose exact digest the ledger
lists for that transfer and role (`RetiredCommit::ledger_entry`,
`AwaitingCommit::ledger_entry`). The runtime key is no longer the adoption
gate, so a damaged or re-minted `runtime_key.json` strands nothing (tested:
a re-minted key still resumes a listed retirement and a listed receipt);
every event the recipient reads back is still signature-verified and bound
to the source runtime its receipt names. Any record the ledger doesn't list
(a world folder unpacked by hand into `worlds/` can carry one; the in-game
import never brings `handover/`) is logged, never contacts a relay, and the
world stays refused by the open guard; the world list shows one line for it
("\"<world>\" holds a handover record this device didn't make. It is
ignored, and the world stays closed.", or the incoming-world form; an
unlisted ABORT record, which the open guard ignores, says "A handover note
on this device can't be checked. It is ignored; the world is unaffected.",
CP14b, CP13b review LOW-5). This
covers LOW-1's plant, which a decode check alone could not: this install's
own real signed Commit with `core.context` recomputed for an attacker's
relays decodes, and is still never published (tested, against a second
loopback relay that hears nothing). A v1 or naively tampered record
doesn't decode, and is refused too. Both read the record through the world's `MarkerStore` into
a `phase::RetiredCommit`, the permit a restarted source publishes with: it
has no bearer, so it can't rebuild a `VerifiedCommit`; `RetiredCommit` is
built only by decoding a retirement record read through that store, and
carries the exact Commit bytes (checked to round-trip byte for byte), the
core, the root's public context rebuilt from the stored relays, and the
recipient key from the Commit's own signed `p` tag. `stored::publish_retired`
accepts it (the same root binding, route, signature and size checks as
`publish_readback`, then EVENT, matching OK and a fresh readback). Each
attempt has a fresh `stored::Budget` bound to the one root (25 s); CP9
review MEDIUM-1: attempt k starts at the root's relay k mod n and goes round
the others, and each relay's publish and readback get their own share of
the attempt (`Budget::share_deadline`, 25 s / n, at least 5 s), so a relay
that never answers can't hold it (tested with a black-holed first relay);
the first relay that witnesses the exact event by readback is the proof; then, in the same attempt, `stored::copy_retired` sends a
best-effort copy (EVENT and matching OK, no readback, never a proof) to each
other relay of the root, and the count is logged (not stored: the record
stays deterministic). Between attempts the resumer waits 5 s, doubling to a
300 s ceiling, and never gives up. Once proven it writes
`published-<transfer>.dat` durably (0600; temp, fsync, rename, directory
fsync) and drops that world. One rule reads it (CP9 review LOW-2): only a
record of this exact Commit counts; unreadable or mismatched reads as not
published and is rewritten (re-publishing identical bytes is safe),
including one that can't even be compared (empty, or over the 64 KiB
record limit): by exactly ONE fresh write per attempt, never a retry or
recursion inside the write, so the attempt backoff paces any next one
(CP11). A stale temporary file of any marker kind (partial, empty or
other bytes: it was never renamed, so nothing durable claims it) is
replaced, never jamming a write; it is compared only when its length is
exactly the record's, and that read is bounded by the record limit
(CP11); a temp path that isn't a regular file still refuses
(CP9 review LOW-3); CP16 (CP14 review LOW-2): a certain failure after the
temp exists and before its rename (write, fsync, the `TempSynced`
boundary, the rename) removes the temp (best effort, then a directory
fsync), so a retirement's signed Commit never lingers beside a world that
aborted, and the start-up step (`Resumer::boot`) first sweeps every
regular `*.tmp-*` from every world's and every import's `handover/`
(nothing renamed them, and no session of this process runs yet; CP17,
CP16 review LOW-3: a world or import whose handover lock another game
process holds is skipped, since its temps may be that live session's
records, and the lock is held here while sweeping); a world whose `handover/` has been deleted
meanwhile has nowhere to record it and is dropped after the proof. The open
guard still refuses the world after publication: retired is forever. The
resumer is a detached thread, which does not outlive `main`: a publication
cut short by quitting resumes at the next start from the record. Native
only (the whole `handover` module is). Tests: the real game leaving a
retired world (Save & Quit, then the close button) writes nothing, stops the
server and online host, sends no Abort, and the resumer still publishes the
exact bytes on the loopback relay fixture and lands the record; a restart
between Retired and the proof resumes from the start-up scan; failed
attempts back off and each had a fresh Budget.

Recipient: durable bearer and activation (CP10, CP7 review HIGH-2). The
recipient's records live in its import's own working world `handover/`
(`authority::dir(<imports>/handover-<world>-<transfer>/working)`, a 0600
`MarkerStore`: temp, fsync, rename, directory fsync), not in a shared
folder: Ready (written once the import is durable), the Prepared receipt,
the Activated record and a quarantine record. The import receipt checks
only manifest members, so this extra folder doesn't disturb it, and the
inert discard reads it there (a Prepared or Activated record refuses).
H3, as amended: the bearer is stored only in the imported world's
`handover/` records: the Prepared receipt, then the Activated record.
Every archive leaves it out: the handover pack and the `.axeworld`/cloud
export are allowlists built from the world state (meta, `world.dat`,
chunks, exhibits, participant records), never a folder walk (pinned by a
test that hands over a world whose own `handover/` holds another
bearer); the retained copy (next slice) must keep it out too. Order in
`on_prepared`: verify the bearer against Prepared, sign the ack, persist
the Prepared receipt v2 (`AxeNStax/handover/receiver-prepared/v2`: core,
Prepared hash, the exact Prepared event, the root's relays, the bearer;
on read the root is rebuilt from the relays with `now = 0` and must hash
to the core's context, the event must hash to the stored Prepared hash,
and the bearer must derive the key the event is routed to; a v1 receipt
no longer decodes, so it reads as unreadable), clear the inert marker,
and only then send `PreparedAck`. A failed write sends no ack and aborts
while the import is still inert, so the source never retires (pinned by a
test with a stale temporary record; the control that sends the ack first
retires the source with no durable bearer). From the ack the wait for
Committed is the persisted "awaiting Committed" state, the Prepared
receipt with no Activated or quarantine record: the stall, the 15-minute
cap and a closed link end nothing (the session stays `Prepared` and still
reads the link while it is open). The game's pump hands the wait to the
process's one resumer (`Resumer::adopt_import` at Prepared; handed only
when taken or already held, retried at most once a second). Every other end
of a session whose receipt is durable hands it too, once (CP12, CP10 review
LOW-2; `RecipientSession::hand_off_wait`): `abort` when not inert (a
protocol error read in the same batch as the Prepared frame, a Cancel), and
`end_recipient`, which every end of a recipient session goes through.
Leaving the joined world ends a `Prepared` session (`handover_on_leave` ->
`end_recipient`): the wait is handed over, the router lease goes back and
the link closes with it, and no Abort is sent (the ack has left); a session
before Prepared is cancelled by the leave (D2c3, above). Tested: leaving
while Prepared ends the session and the resumer still activates the import
on Committed. CP13 (CP12 review MEDIUM-1): the leave can close the link
before a slow source has read the ack, so a frozen source's
`HostedServer::handover_take_frames` drains the bound seat's queued
Handover frames BEFORE its liveness refusal (the transport guarantees
"closed => its last frame is in `rx`"). It does this only for exactly the
bound seat (same slot, attach generation and verified key, still
authenticated and not disconnected) whose transport alone has closed; a
broken link, a disconnect or a reconnect is refused first, and a closed
seat with nothing queued is refused as before. A verified, bearer-proven
`PreparedAck` read that way retires the world: the retirement re-check
(`eligibility::seats`) accepts that seat, and never another seat, a
reconnect, or a closed seat with no verified ack. Tested
(`game_harness_handover_recipient_leaving_before_the_source_reads_the_ack_still_activates`):
the recipient leaves at Prepared, the source is pumped only after the
leave, and it retires, publishes Committed and the import activates.
CP13 (D2, CP10 review MEDIUM-3): **the recipient's ack boundary.** The
session sets `ack_started` the moment the PreparedAck starts to leave
(after the receipt is durable and the inert marker is cleared). Before it,
the recipient may abort on its own; from it on, it never does, because the
source may already have retired: a Cancel, leave or failure (`abort`) hands
the wait to the resumer, never sends Abort and never quarantines, and only
the source's Committed (-> Activated) or Aborted (-> quarantine) ends the
wait. `hand_off_wait` is keyed on `ack_started`, not on the durable
receipt: a receipt with no ack attempt never hands off. Instead `abort`
quarantines it locally when the receipt may be on disk with the ack unsent
((A) it persisted and the inert clear failed; (B) its persist returned
`UncertainDurability`, so the receiver is still at Ready but the file
exists): the quarantine record is written first (`Receiver::quarantine`),
then the receipt and its bearer are removed (`MarkerStore::remove`, with a
directory fsync), so no resumer adopts it (`AwaitingCommit::read` is `None`
once quarantined; the receipt is removed rather than rewritten without the
bearer, which would only stop adoption by accident through the ledger
digest). This is safe because the source can't retire without the ack. If
the quarantine write fails, the receipt stays, and the source's published
Aborted ends it (CP13b, below). A recipient restarted with
only a receipt (no Activated, no quarantine) can't know whether its ack
left, so it only waits for the source's signal (the start-up scan adopts
it); it never quarantines on restart. A quarantined import is never
opened; the world list shows "This handover didn't finish. The world stays
with the sender." for each `quarantined-<transfer>.dat`. The existing sweep
(`inert::sweep`) discards a locally quarantined import at the next start
when its inert marker is still there (cases (A) and (B): the receipt is
gone, so `discard_inert_ready` no longer refuses); an import quarantined
after the ack by the source's live Abort has no inert marker (it was
cleared before the ack), so the sweep leaves it: it stays, closed, with its
status line. CP13b: a live Abort after the ack ends exactly like the
published Aborted (quarantine record, then the receipt and its bearer
removed). Tested: (A)
ends quarantined with the bearer gone and no adoption; a recipient Cancel
after the ack sends no Abort, quarantines nothing, and the import still
activates on Committed.

CP13b (D2 (C)/(D), CP12 review LOW-1): **the published Aborted** (provisional
protocol v90; the handover frame tag is unchanged). When the source aborts
after disclosing the bearer, for any reason (Cancel, a refusal, a stall, a
closed seat with no ack read, the liveness abort included, or a session
dropped without `abort`), it seals an Aborted over its sealed Prepared
(`crypto::seal_aborted`): the Committed envelope and kind exactly, with the
inner label `phase: 2` (Committed is `1`, Prepared `0`, so neither can be
read as the other), bound like Committed to the transfer and context (the
exact core) and to the Prepared hash, sealed at `core.issued_at` (CP15: sealed once, with the Prepared, before
the bearer leaves; see the pending abort record below). The
**abort record** (`aborted-<transfer>.dat`, `phase::AbortRecord`, label
`AxeNStax/handover/abort/v1`: core, Prepared hash, Aborted hash, the exact
signed Aborted bytes, the root's relays; nothing secret; it mirrors
retirement record v2) is written, its ledger entry (`abt`) appended and
fsynced first, BEFORE the source unfreezes. It never refuses the source's
own world (the open guard reads only `retired-*`). If it can't be written
the source unfreezes anyway (the world is the source's), logs it, and its
line adds "The cancellation couldn't be saved. The other player's game
will keep waiting for this handover until this game manages to save it; it
tries again each time it starts." (CP16, CP15 review MEDIUM-1: no promise
of the next start, since a save that keeps failing fails then too)
(CP15: the pending abort record below is still on disk, and the next start
promotes and publishes it) (`copy::ABORT_UNRECORDED`; CP14b, CP13b
review LOW-3: a recipient past its ack can't cancel, so it doesn't say it
can; the leave path's lobby notice is this composed line too,
`SourceSession::end_line`, CP13b review LOW-5); the live Abort still
carries the sealed Aborted. CP16 (CP14 review LOW-1): that line is said
only when no Aborted went out (no link, the send failed, or
`abort_without_server`); when the sealed Aborted was sent, the line is
"The cancellation couldn't be saved here, but it was sent. If it didn't
reach the other player, their game will keep waiting for this handover
until this game manages to save it; it tries again each time it starts."
(`copy::ABORT_UNRECORDED_SENT`). CP16 (CP15 review MEDIUM-1): before the
bearer can leave, `disclose` also checks the world's `handover/` for room
for every record the disclosed transfer may still need
(`MarkerStore::has_room`: one more pending abort, Retired, Aborted and
"published" record, each under the 64-per-kind cap, and three more
entries under the 256-entry folder cap); no room, or a folder that can't
be read, refuses the handover with nothing disclosed: "This world has no
room for another handover record, so the handover stopped. Nothing was
handed over. Play has resumed." (`copy::WORLD_RECORDS_FULL`). CP17 (CP16
review LOW-1): that alone did not cover an earlier transfer's pending
abort record still waiting for promotion (a promotion that failed at a
start-up), which is a future Aborted and "published" record too; the rule
(`MarkerStore::has_room_for_handover`, the one rule both checks use) now
reserves one more of each, and two more entries, for every pending record
already in the folder. So a disclosed transfer's abort record, and the
promotion of any pending record the folder held at disclosure, never
meets the cap. CP17 (LOW-2): the same rule also runs when the handover
begins (`SourceSession::begin`, same line), so a full world is refused
before it freezes and the whole world streams; the disclosure check stays
the authority, since the folder can change in between. Pinned by a unit
test at every edge (63/64 of each of the four kinds, 253/254 entries, a
pending record's reservation). Abort and "published" records are never removed, so one
world folder takes at most 64 handovers that got past disclosure (each
leaves one "published" record, 63 aborted ones plus the one that
retires it, or 64 aborted ones); the 65th is refused before disclosure.
A handover refused before disclosure leaves no record. CP15 review LOW-1:
the source phase is built before the pending record is written, so
nothing can fail between that write and the disclosure and leave an
orphan record behind. **Exclusivity:** one function
(`phase::write_terminal`, under one process-wide lock) writes either the
retirement record or the abort record of a transfer, and refuses when the
other exists or can't be read: `retire` refuses on an abort record (the
source stays aborted), and the post-disclosure abort refuses on a
retirement record (the source stays retired, `RetirementUncertain`: frozen,
published from its record). Whichever is durable first wins, so a
concurrent ack and abort can never both write. The abort record reads back
as the same publication permit as a retirement (`RetiredCommit::read_aborted`,
ledger kind `Abort`), and the same resumer publishes it with the same
rotation, backoff, readback proof and "published" record (payload label
`AxeNStax/handover/aborted-published/v1`); a session that aborts hands it
over when it ends (`end_source_handover`); CP14b (CP13b review LOW-1): a
session dropped without `abort` writes the record in `Drop` and hands it to
`Resumer::global()` in the same process (tested: the Aborted is published
with no restart and the recipient quarantines), and when the hosted server
has gone the game calls `SourceSession::abort_without_server` (the abort
record, no link to tell, and the world's late-save fence lifted) before
ending the session; `resume_all` scans both kinds at start-up,
ledger-listed only. The
live `Frame::Abort` carries the sealed Aborted after disclosure (`aborted`,
bounded by the event limit; `None` before). The recipient checks the live
one and the published one with ONE verification
(`AwaitingCommit::aborted`: the stored Prepared re-opened under the
bearer's key at `core.issued_at`, the candidate opened as an Aborted bound
to the exact core and the stored Prepared hash); an Abort without an
Aborted that verifies ends the session only and the wait stays with the
resumer. On a verified Aborted (live or read back): the quarantine record,
then the receipt and its bearer removed, and the wait drops. If one
readback yields both a valid Committed and a valid Aborted for one transfer,
Committed wins (a duplicate world is recoverable by hand, a lost one isn't):
it is logged and the world list shows "This world may now exist in two
places." (`copy::WORLD_IN_TWO_PLACES`, from the resumer's notices). CP15
(CP13b review LOW-4): "Committed wins" holds for the transfer, not one
relay's answer: a recipient attempt that proves an Aborted on one relay
finishes the round over the remaining relays (within the attempt's budget)
looking for a Committed, and only then quarantines; a Committed found later
in the round wins with the same log and line (tested: the Aborted on the
relay tried first and the Committed only on the next one activates).
CP15 (CP13b review LOW-6): the start-up scan decodes abort records one at a
time; one that can't be listed or decoded is logged and skipped
(`RetiredCommit::unreadable_aborts`; the world list shows "A handover note
on this device can't be checked. It is ignored; the world is
unaffected."), so a damaged old abort record never stops a later
retirement's publication (a damaged retirement record still fails closed).
Known limit (CP13b review LOW-6, open): abort and "published" records are
never removed, and each kind is capped at 64 per world. **A
Committed is accepted at any date:** the recipient opens it at
`core.issued_at`, never today's clock, so the source runtime key alone
authorises activation, however late it is read. Tested: (C) a crash between
the receipt and the ack and (D) a dropped link after a lost ack both end
with the source's abort record, its Aborted published by a restarted
source's start-up scan, and the recipient quarantined with the receipt
gone; a live Abort after the ack quarantines through the shared check, and
one carrying the source's Committed quarantines nothing; an abort racing a
retire leaves exactly one record; with both on the relay Committed wins
with the line; an Aborted of another transfer or over another Prepared is
ignored; a failed abort record still unfreezes, with the line.

CP15 (CP13b review LOW-3, coordinator 2026-10-11): **the pending abort
record.** A source killed after the bearer left and before any terminal
record used to leave nothing that said "disclosed": the world reopened at
the next start, no Aborted was ever sealed, and a recipient past its ack
waited without end. Now `disclose` seals the Aborted together with the
Prepared (same seal, `prepared` = the just-sealed Prepared, at
`core.issued_at`) and writes it as the **pending abort record**
(`pending-abort-<transfer>.dat`, the exact `phase::AbortRecord` bytes,
`phase::write_pending_abort`: its ledger line, kind `abt` over those exact
bytes, appended and fsynced first, then the file and the directory fsynced)
BEFORE `disclosed` is set and the bearer frame is sent. If it can't be
written nothing is disclosed: the handover stops with "The handover couldn't
be saved on this device, so it stopped. Nothing was handed over. Play has
resumed." (`copy::PENDING_ABORT_UNWRITTEN`), and a record that did land is
withdrawn. Every later abort of the session writes exactly that record as its
abort record (`record_abort` never re-seals), so the abort record's ledger
line is the pending one's (`write_terminal` appends a line only for a record
not yet listed: still 2 lines per handover, and the 2-entry headroom check is
unchanged). A durable terminal record (a clean retire, a clean abort, or a
promotion) REMOVES the pending record, inside `write_terminal`, only after
its own persist returned Ok (file and directory fsynced): removal rather than
a superseded record kept beside it, because each record kind is capped at 64
per world (kept pending records would end that world's later handovers), and
a removal needs no ledger line (the ledger lists what may be published). An
uncertain retirement keeps it. **At start-up**, before the scan and before
any world opens (`Resumer::resume_all`, run by `native_boot_services`), each
world's pending abort records are promoted (`phase::promote_pending_aborts`,
under the same process-wide lock): each is decoded on its own (one that
doesn't decode, or whose exact digest this install's ledger doesn't list, is
logged and ignored); one whose abort record exists is removed; otherwise it
is written as the abort record through the choke point (`write_terminal`), so
retire/abort exclusivity holds. **A pending abort record and a retirement
record: the retirement wins**, the pending record is discarded, and that is
logged. (CP17: "no retire can race a process that died" holds only for
one process; a second live process is fenced by the per-world handover
lock below.) The scan then publishes the promoted record through
`Resumer::adopt` (which re-persists it first), and the recipient past its
ack quarantines on it. The invitation needs no rotation step at start-up:
invitations live only in memory (`OnlineHost::start` mints a fresh bearer
each time), so the bearer a dead process disclosed admits nobody after the
restart. This is safe only because a Committed is never published without a
durable retirement record (CP14/CP14b: the session and the scan both
publish only through `adopt`'s `persist_again`): no retirement record means
no Committed left the machine. Tested: (a) a source killed after the
recipient's (lost) ack restarts, promotes, publishes the Aborted and the
recipient quarantines; (b) a pending abort record beside a retirement
record publishes only the Committed and leaves no abort record; (c) a
pending abort record that can't be written stops the handover with nothing
disclosed.

**The per-world handover lock (CP17, CP15 review LOW-3).** The process-wide
lock above orders one process's writers only, and nothing stopped a second
game process on the same computer (no single-instance lock exists): its
start-up would promote a LIVE handover's pending record, so the first
process's retire met an abort record (a live handover cancelled by a second
launch), or, if the two interleaved, both records and both events existed
and a recipient reading the Aborted first quarantined while the source
retired (the world usable nowhere). So a live handover holds an exclusive
advisory lock on `handover/.live` in the world's folder
(`live::world_lock`, the standard library's `File::try_lock`: `flock` on
Unix, `LockFileEx` on Windows): the source from just before its pending
abort record is written (taken before the room check, so `.live` is
counted; not taken: nothing is disclosed) until its retirement or abort
record is durable; the recipient from the moment its import folder
appears (CP19, CP18 review MEDIUM-2, DECIDED: the import worker takes it
right after the import's rename, and `finish` again before the Ready
record if the worker couldn't; it was taken only at the Prepared receipt
before, so another copy's inert sweep could discard an import at Ready)
until the import is Activated or quarantined. Not taken: nothing is
written and it aborts while inert. **The import's own lock (CP23, DECIDED
2026-10-13; CP19 review MEDIUM-1, CP22 review P-4).** The recipient's
import is covered from BEFORE it appears by a second lock: the sibling
file `<imports>/handover-<world>-<transfer>.lock`
(`world_lock::acquire_import`; 0600, `O_NOFOLLOW`, the same
`File::try_lock` rules: "would block" is held, any other error is no
lock, and the import stops before its rename and the session refuses with
`copy::NO_FILE_LOCKING`). It is never inside a folder that is renamed
while it is held (Windows can refuse to rename a folder with a file open
inside it; an earlier draft locked `working/handover/.live` in the scratch
folder before the rename and was dropped for that). CP24 (CP23 review
MEDIUM-1, DECIDED): the session takes it BEFORE it marks the import inert
(`inert::mark`), i.e. before the scratch folder exists, so the stream, the
rename and the receipt are all covered; it moves into the import worker
(whose take at `BeforeRename` is only a fallback) and back, and the
session holds it through Ready, the ack and Prepared; the resumer job that takes over the
wait holds it too, to Activated or quarantine. Within one process it is
never shared by a second `acquire_import`: a sweep in the same process as
the worker finds it held. `inert::discard` ALWAYS takes it before touching the
import or its scratch, making its file if it isn't there (CP24, CP23
review MEDIUM-1 + LOW-3, DECIDED; before, it made the file only for an
import its first look found, so an import renamed in between, or a scratch
mid-stream, was removed with no lock): held, skipped and logged once; any
other lock error (the file can't be opened or made), skipped and left for
the next sweep; only a file system with no file locking at all goes on
unlocked, since no recipient can hold one there (it refuses). Test
`handover_inert_discard_racing_a_just_renamed_import_deletes_nothing`. It
reads and removes the import's records as they are (no
marker directory is made or synced, CP22 review P-2), removes the whole
import, and removes the lock file last, still held; whoever locked the
unlinked file meanwhile sees it is no longer the file at that name
(device and inode, Unix only) and starts over. Unlinking the lock file is
always its holder's LAST act, after its import is gone, so an old holder
of an unlinked file protects nothing that a new holder of the new file
needs. **Windows (CP24, CP23 review MEDIUM-2, DECIDED):** an import
lock file is never deleted there (nor swept): without a device and inode
the "same file" check is by name only, so a file deleted under its holder
could let two processes hold two different files at the same name. The
empty file stays and the next holder locks that same file; each costs one
entry of the scan bound. Not compiled or run on Windows yet. The promotion and its leftover sweep
take it too (held: the 500 ms held retry), never creating its file, in
ONE try (CP24, CP23 review LOW-1: `world_lock::try_import_once`; the
lobby's main thread never waits, ~400 ms before, for another process's
lock; test `handover_promote_refuses_another_drive_a_held_lock_and_a_quarantine`), and
remove it after the import folder. A lock file whose import is gone is
removed by the inert sweep once its lock is free (`inert::sweep_stale_locks`),
never while held (a recipient about to rename its import in). Each import
now costs two entries of the imports folder's 256-entry scan bound. Under
its locks, before the receipt, the recipient also checks that the world's
own files are present (`world.dat` and every manifest member,
`DurableCheckpoint::world_files_present`), so a discard that won a gap is
never acknowledged into (tests
`handover_recipient_locks_its_import_before_it_appears`: another process's
sweep just before (lock held from `mark`) and just after the rename is
refused, CP24, CP23 review LOW-2, and
`handover_recipient_never_acks_into_an_import_missing_its_world_files`;
`handover_inert_import_lock_is_a_sibling_file_removed_after_its_import`).
Once promoted, the moved world is covered by its own `handover/.live`. The
lock registry is held only for the map check, the try-lock and the insert;
the stat and the open happen outside it (CP22 review P-1). The recipient's lock is
`world_lock::acquire_existing`, which never creates a missing world folder
(only `handover/` inside an existing one, one `create_dir`): a folder
another process removed stays removed and the recipient refuses with
`copy::IMPORT_VANISHED`. Before its receipt, under the lock, it also checks
the import is still the one Ready was recorded in (`LiveLock::still_at`:
the lock file at the path is the held one, same device and inode on Unix;
and the Ready record is still on disk, which an inert discard removes
first); otherwise it refuses while inert: no receipt, no ack, and the
source aborts as for any failure before the ack (test
`handover_recipient_never_acks_into_an_import_removed_at_ready`: another
process's sweep at Ready is skipped; a discard's leftovers get no ack). The resumer job that takes over the
recipient's wait shares the lock (within one process the guard is shared,
and the OS lock goes with the last holder). Another process: its start-up
promotion, publication scan, unfinished-record sweep and import waits skip
a world whose lock is held (logged once; the promotion and the sweep hold
the lock themselves while they work, so no handover starts under them); its
open guard (`authority::open_guard`, after the retired and still-arriving
refusals, read-only) refuses to open, host, fork or write the world with
"Another copy of the game on this device is handing this world over right
now. Try again once that has finished." (`copy::HANDOVER_ELSEWHERE`), and so
does a handover of it (`source::check`). The OS releases the lock when the
handle closes or the process dies, so a crash leaves no stale lock; `.live`
itself is never deleted (deleting a lock file under a holder lets two
processes lock two files) and is one of the folder's 256 entries. CP18
(CP17 review MEDIUM-1, DECIDED): only "would block" means held. Any other
lock error (a file system without file locking, e.g. NFS with no lock
daemon), or an existing regular `.live` that can't be opened, means "no
lock here": open, save, host and the start-up work go on as before the lock
(logged once per world), but a new handover refuses, on the source at
disclosure and on the recipient before its receipt, with
`copy::NO_FILE_LOCKING` ("This world's folder doesn't support the file
locking a handover needs…"); a world never becomes unopenable or
unsaveable because of the lock. A `.live` that exists and isn't a regular
file still counts as held. CP18 (CP17 review LOW-3): the probe takes a
shared lock (`try_lock_shared`) and lets go at once, so two probes never
collide while a live session's exclusive lock still blocks it. CP18 (CP17
review LOW-4): the registry is keyed by the canonical `handover/` path; no
thread sleeps while holding it; nothing drops a guard made from a registry entry while
holding it (the shared path's guards are returned, never dropped there; CP23, CP22 review MEDIUM-1: `held_here` and a releasing
guard count the holders instead; a temporary guard made there could be
the last one when its holder let go meanwhile, and its release would lock
the registry again on the same thread, hanging every lock user in the
process; test `handover_lock_held_here_survives_the_holder_letting_go_meanwhile`); a releasing guard lets go of its file
before its entry, and a present entry with no live guard counts as this
process (`acquire` retries, the probe answers "not elsewhere"); promotion
moves an import only when no holder in this process remains, so the
rename never meets this process's handle (Windows). CP18 (CP17 review
LOW-8): a recipient aborting while inert drops its own lock handle before
it deletes its import.
Native only. Tested with a real second process (the test binary
re-executed holding the lock): its promotion, publication, open and import
wait are skipped while it lives, and all go ahead once it is killed.

CP13b (CP13 review MEDIUM-1): the ledger's append
bound is its read bound (entry 8,193 is refused at append time, before its
record), so it holds about 4,000 handovers per install for its lifetime
(compaction is CP14). Before the bearer is disclosed, and before a recipient
writes its receipt, the ledger must read back with room for 2 more entries,
or the handover stops with "This device's handover record is full or can't
be read, so the handover stopped. Nothing was handed over." A ledger write
error at retire means the record certainly wasn't written: the source goes
back to Prepared and aborts (the live Abort and the abort-record rule), never
the `RetirementUncertain` freeze. CP14b (CP13b review LOW-3): so does every
persist error before the rename (`Io`: temp create, write or fsync, a full
disk the likely one; `Limit`) and a failed read of the abort record; only
`UncertainDurability` (after the rename) and an existing or unreadable
retirement record freeze as uncertain (tested: a fault before the rename
aborts, unfreezes, publishes the Aborted, and the world opens). CP13b (CP13 review LOW-1): a recipient's
Cancel after its ack says "Waiting for <npub> to finish. You can leave; the
game will keep checking.", never "cancelled". CP14b (CP13b review LOW-2): a
Cancel or failure past the ack ends the session the way leaving does
(`end_recipient` takes that branch on `Prepared` or `ack_started`): the
wait is the resumer's, the link is never handed back to the frozen host,
and the player leaves the joined world with the line in the lobby (tested).
CP16 (CP14 review LOW-5, decided): only while the wait goes on. Once a
verified Aborted has quarantined the import (the quarantine record is
proven on disk, `RecipientSession::import_quarantined`), the source has
already released its freeze, so the link goes back to the joined world
and the player keeps playing (GPU-tested); a quarantine check that can't
be read is not proof, and the player leaves. `wait_continues` itself still
counts an unreadable check as quarantined, so its status line fails toward
the less hopeful one (CP14 review LOW-6, accepted). A handover failure that
repeats every second (the hand-off of a publication whose record can't be
made durable, or read back) is logged at most once a minute per transfer
(`resumer::log_due`). The pump's quarantine arm shows the same waiting line while the wait goes
on, and the quarantine line only when a verified Aborted ended it (a
waiting line there would be false).

And
start-up (`native_boot_services`) calls `Resumer::resume_imports(<data>/handover/imports)`,
which takes over every import whose working world's `handover/` holds a
Prepared receipt and no Activated or quarantine record (bounded; creates
nothing), only for a receipt whose exact digest this install's handover
ledger lists (CP13, above). The
relay rotation, shares and exit grace above apply to it too. Both read the receipt through the store into a
`phase::AwaitingCommit`, never the session's memory. Each attempt has a
fresh `Budget`: relays in the root's order; on each, a lookup of the
bearer's route, the stored Prepared re-opened under the bearer's key and
each candidate opened as the Committed bound to it and to the core, then
an independent `stored::readback` of that exact event (the proof); then
the Activated record v2 (`AxeNStax/handover/activated/v2`: core,
Prepared hash, Committed hash, the bearer). The same backoff as the
source (5 s doubling to 300 s), never giving up; leaving the world,
closing the window and restarting never end it. Only the source's
Aborted (CP13b: live over the verified joined link or published, one
verification) ends it: the durable quarantine record, which the resumer
and the start-up scan skip, then the receipt removed. Expiry (CP11,
coordinator): the recipient verifies the Committed against the root and
attestations its Prepared receipt captured, never today's clock (the
source authorised the transfer before expiry and the recipient already
acked; CP10 review HIGH-1): `AwaitingCommit::committed` opens the
stored Prepared and every candidate at `core.issued_at`, the time the
receipt captured, where every time check passes exactly as at receipt
(`not_before == issued_at`; both events' `created_at` is `issued_at`;
`issued_at <= expires_at <= root expiry`; each attestation's
`valid_from <= issued_at <= expires_at <= valid_until`). The resumer's
clock is injectable (`Resumer::with_clock`) and is never a validity
bound there (it only feeds a log line). The receipt v2 already holds the
core, so there is no v3. A recipient resumed days after the
certificate, the root and both attestations expired activates when the
Committed arrives. While an
import awaits its Committed, the native world list shows a plain line
above the cards, "Waiting for <npub> to finish handing this world over"
(the source persona's npub; `resumer::awaiting_statuses`, the same
bounded, read-only scan as the start-up step). Reading an already Activated
import validates its record without re-persisting it: lobby status reads and
held-import retries perform no file or directory sync for that record. Explicit
`Receiver::restart` retains its durability check. The complete status traversal
opens existing marker directories without creating or syncing them, including
its retirement and damaged-abort scans. Adoption and publication still use
their existing directory and record durability checks. It is not a world card:
the import isn't under the worlds folder and can't be opened. There is
no "take over anyway" (it risks two live copies; an owner question).

**The wait never ends without the source's word (the 2026-12 security review, DECIDED, revised in its
second round).** The source retires its copy durably the moment it verifies the PreparedAck, so an import
still waiting is, in the normal case, the only copy left: giving up on it would lose the world. Only the
source's authenticated Aborted quarantines an import, as before. What the recipient may stop is the
checking:

- After `resumer::SLOW_AFTER_ATTEMPTS` attempts made while the game runs (2,016, about a week at the
  300 s ceiling), the job slows to one attempt an hour (`SLOW_DELAY`). The count is the attempts actually
  made in this run, never a wall clock or a file time, so every start begins at the usual cadence.
- The waiting line carries "Stop checking" (`resumer::LineAction::StopChecking`,
  `Resumer::stop_checking`). It writes `<imports>/parked-<transfer hex>` (empty; losing it only resumes
  the checking) and the job ends after its current attempt. The receipt and its bearer stay; nothing is
  quarantined. The line becomes "Waiting for <npub> to finish handing this world over. The game checks
  once each time it starts, or when you check again." with "Check again" (`LineAction::CheckAgain`,
  `Resumer::check_again`): one attempt with a fresh `Budget` (bounded), which activates the import if its
  Committed is found.
- A job's first attempt is always made, so a stopped import is still checked once at every start
  (`resume_imports`) and at every "Check again". The park file goes once the import is Activated or
  quarantined.
- The source names the relays, so the recipient's lookups never contact a relay on its own network
  (`context::private_relay_host`: loopback, RFC 1918, unique-local, 100.64/10, link-local, unspecified,
  broadcast, multicast, `localhost`, `.local`, `.lan`, `.internal`, `.home.arpa`). A proposal whose relays
  are all such hosts is refused before consent ("The host's handover only uses relays on a private
  network ... Nothing was handed over."). A public name that resolves to a private address is not caught.
  Fix round 3 (2026-12): the same rule (`context::only_private_relays`) holds for every recipient-side
  lookup: `continuation::lookup` skips a private relay and fails at once with
  `context::PRIVATE_RELAYS_ERROR` when every relay is private, so a joiner's invitation and every host
  start of a received world (`continuation::installed_world`) never contact one ("This world's handover
  can't be checked: its invitation's relays are on a private network."). The source refuses before the
  proposal goes out (`SourceSession::begin`, `copy::PRIVATE_RELAYS_SOURCE`). An import already waiting
  from an older build over only such relays gets no job (`Resumer::adopt_import` returns false, so it never
  retries for ever) and its world-list line is "This handover can't be checked: its relays are on a
  private network." with no Stop or Check again; the import stays as it is.

**The recipient opens the handed-over world (CP18, DECIDED).** Once the
import is Activated, `handover::live::promote::promote_activated_imports`
moves its `working` folder into the worlds folder with one `rename`, so it
lists as an ordinary world card, and Play, Host and Fork work on it as on a
world made here. It runs on the main thread only, at start-up (after the
resumer's boot step), on lobby entry and every lobby refresh, before the list is read;
never on the resumer's thread. CP20/CP21 (CP18 review MEDIUM-1): the lobby also
refreshes itself when a handover activates while it is up. `Receiver::activate`'s real
transition (its `Ok(true)`, never a restart or a status read that finds an import already
Activated; CP22, CP21 review MEDIUM-1) bumps a process-wide counter
(`promote::note_activated`); each lobby frame `MenuState::poll_handovers` asks
`promote::LobbyPoll`, and once per new activation promotes and re-lists IN PLACE
(the open dialog and page stay; the selection follows its folder name), also whenever the
waiting lines changed (CP21 review LOW-1: another process may have moved the world in).
An import skipped because its lock is still held (the session lets go a moment after
Activated) is retried every 500 ms while held; an import that stays unmoved for any other
reason (a twin, another drive, a failed move) costs nothing per frame and is tried again at
the next lobby entry, refresh or activation (test
`handover_promote_a_stuck_import_runs_no_pass_per_lobby_frame`). A player in the lobby sees the "Waiting for…" line
replaced by the world's card without leaving the lobby. An import is moved only when it holds an
Activated record, has no `quarantined-*` record, passes the open guard, and
no holder in this process (`world_lock::held_here`: the live session or the
resumer's wait, which read it at its old path) nor another process holds
its handover lock; otherwise it is left for the next refresh. The folder
name is the lobby's new-world naming (`save::slugify_folder_name` of the
world's display name) with the `_2`, `_3`, … collision rule, applied to the
"world" fallback too. CP19 (CP18 review MEDIUM-3 + LOW-1, DECIDED): a
reserved name counts as taken whether or not it exists
(`save::is_reserved_folder`, shared with `sanitize_folder_name`: the
Workshop's `the_workshop`, the joined-world `remote_game`, every Trial arena folder
(CP21, CP19 review HIGH-1: any name starting `exp-`, any case — `exp-<slug>` and KeepNew's
`exp-<slug>-<seed>`; a slug in that family moves out of it, "Exp-Hash-Dash" →
`exp_hash-dash`, via `save::off_arena_folder`, used by promotion, new worlds and the web-zip
import), and the Windows
device names `con`, `prn`, `aux`, `nul`, `com1`–`com9`, `lpt1`–`lpt9`, any
case, with or without an extension), so a world called "The Workshop" lands
in `the_workshop_2`; past `_99` the time-stamped fallback is checked too. Defence in
depth: a Trial never opens or wipes a folder carrying `handover/`
(`world_open::plan_arena_folder` refuses with `ARENA_HOLDS_A_HANDOVER` and the player stays
in the lobby; the lobby's own Delete still deletes such a world — it is the player's;
CP22, CP21 review LOW-4: the line covers a world handed over FROM the arena folder too;
CP24, CP22 review LOW-2: it no longer suggests deleting the world — a retired world is
refused before it (`copy::RETIRED`), so what it meets is the player's own received world
or one whose handover may still end Aborted, and deleting either could lose it). Known, not changed: a local
world made by an older build with a display name like "Exp-Lore" already lives in
`exp-lore`, and a Trial whose slug matches would still wipe it (pre-existing).
Folder families the game makes under the worlds folder (CP21 grep): `the_workshop`,
`remote_game`, `exp-*` arenas, the dedicated server's `.identity` (no slug starts with `.`).
Tests: `handover_promote_never_names_a_reserved_folder` ("Exp-Hash-Dash"),
`an_arena_is_planned_from_the_disk_and_planning_writes_nothing`.
The move never replaces a folder at the target, even an empty one
(`promote::rename_no_replace` → `handover::rename::no_replace`:
`renameat2(RENAME_NOREPLACE)` on Linux; on Windows a direct `MoveFileExW(from, to, 0)`
(CP22, CP19 review MEDIUM-3: std's `rename` would retry a folder target with a replacing
`FileRenameInfoEx` and replace an EMPTY folder; with no `MOVEFILE_REPLACE_EXISTING` the
move fails if anything is there; not run on Windows here);
other Unix, and a filesystem that rejects the flag (EINVAL/ENOSYS on Linux and Android,
ENOTSUP on macOS), re-check the
target just before `rename`, a residual race). CP22 (CP21 review LOW-5): that race can
replace only an EMPTY folder, so two imports or two promoters never clobber each other (their
sources are never empty). The larger cross-process exposure is elsewhere and the atomic path
has it too: another game process chooses a free folder at its New World click
(`sanitize_folder_name`) and writes it later with `create_dir_all`; a promotion landing in
between gets that world's files written into the handed-over folder (within one process it
can't happen: promotion runs only in the lobby, and creation leaves the lobby before it
writes). Known residual; the longer-term fix is for local world creation to claim its folder
with an exclusive `create_dir` at name choice. Tests:
`handover_promote_never_names_a_reserved_folder`,
`handover_promote_rename_never_replaces_a_folder`,
`handover_promote_a_world_named_the_workshop_gets_its_own_folder`. After the rename both parent folders are fsynced
(`crate::fsync::sync_dir`). Idempotent: the rename is atomic, every import
scan reads `working/handover/`, so a moved import vanishes from them all,
and an import whose Activated transfer already has a world in the worlds
folder is never moved again (tested with a twin copy). The moved world
keeps `handover/` with its Activated record (the guard passes it); a fork
carries no `handover/` (tested). CP19 (DECIDED): once the move is durable
(the rename, then both parent folders fsynced), the rest of the import
folder (`received/`, the archive, the manifest and admission) is removed;
the moved world keeps its own `handover/` with the Activated record and the
install ledger lives elsewhere, so nothing there is needed. A failed fsync
keeps it. A crash between the move and the removal leaves an import folder
with no `working`: every pass first sweeps such folders and removes one
only when a world in the worlds folder carries its transfer's Activated
record and passes the open guard (fsyncing both folders again first); an
import still receiving has no `working` either and is never touched
(tests: `handover_promote_removes_the_import_folder_only_once_the_move_is_durable`,
`handover_promote_removes_a_crashed_moves_leftovers_and_nothing_else`). A
hand-made twin (a `working` beside a world that already carries its
transfer) is still left alone. A
worlds folder on another drive (`AXENSTAX_WORLDS_DIR` elsewhere, the rename
fails with `CrossesDevices`) has no copy path: the import stays, and the
world list shows `copy::import_on_other_drive` ("Move one of them so both are on the
same drive"; CP20, CP18 review LOW-6: the line names no environment variable). CP20
(CP18 review LOW-2): an Activated import that stays put says why in the world list:
a damaged handover record (`copy::import_record_damaged`, the open guard refuses) or a
move that failed for another reason, retried at the next lobby entry or refresh
(`copy::import_not_moved_yet`: "…will try again when you come back to the world list"; CP22, CP21 review LOW-2); a hand-made twin of a world already moved in and a
quarantined import show no line (the twin is logged once and never moved or deleted;
the quarantine has the resumer's notice). Before
activation, and on quarantine, there is no card, as above. Tests:
`handover_promote_moves_an_activated_import_into_the_world_list_once`,
`handover_promote_refuses_another_drive_a_held_lock_and_a_quarantine`, and
the GPU harness `game_harness_handover_recipient_opens_and_hosts_the_activated_world_from_the_lobby`
(Activated → listed → opened by the lobby's own load path → hosted → a
joiner joins). The
open guard refuses the import until it is Activated,
whatever the inert marker says: any `ready-*`, `prepared-*` or
`quarantined-*` record of a transfer with no `activated-<same>.dat`
refuses (`NOT_ACTIVATED`), and an Activated record that doesn't decode
refuses (`AUTHORITY_UNREADABLE`). CP14 (CP10 review LOW-3): "decodes" means
the whole record, parsed read-only (`phase::activated_record_checks`): the
label, the core (bound to the transfer), the Prepared hash, the Commit hash,
the 16-byte bearer (its copy zeroed) and nothing after it; when the
transfer's receipt (`prepared-<t>.dat`) is readable the record must name its
Prepared, and a receipt that exists but doesn't decode refuses. The right
label over a truncated payload refuses (tested). `Receiver::activate` doesn't
look for a quarantine record; the guard fails closed on one instead
(`NOT_ACTIVATED`). `save_refusal_in` carries it to every open and save path. Once a second the live session looks for the
Activated record and moves to `Activated`; the game then ends the
session and leaves the joined world (the source retired its copy) with
"is yours now". Opening the imported world as host is the next slice.
Tests: a recipient restarted between the ack and the proof (everything
dropped; the source's and the recipient's start-up scans) ends Activated,
with the bearer in both records (0600) and the import refused until then;
the bearer reaches no archive or copy; the source's Abort after the ack
quarantines and nothing resumes it; a recipient resumed after the root
and attestations expired activates (records minted at t = 100 against
today's clock, and the restart test with a clock two days on); an `.axeworld` import never brings
`handover/` (the archive is an allowlist, and one crafted with
`handover/` entries lands without it).

Inert imports (P3): before writing any of the import the recipient durably
writes `<data>/handover/imports/inert-<transfer>.dat` (0600; temp, sync,
rename, directory sync) binding the transfer and snapshot world; Prepared
clears it. An abort or timeout before Prepared (including at Ready) removes
exactly that transfer's import: its `handover-<world>-<transfer>` directory,
any `.handover-receive-<transfer>-*` scratch, its Ready marker
(`MarkerStore::discard_inert_ready`, refused once a Prepared or Activated
marker exists), then the inert marker. After Prepared a failure quarantines
and deletes nothing; nothing Activated is ever deleted. A bounded sweep
(`live::inert::sweep`, at most 256 entries) discards marked imports with no
live session, at native start-up and before a new recipient session; an
unmarked directory is never touched.


### Personal continuation adapter — combined v91, automated gates passed

This source checkpoint adds `PersonalSync = 73`, the final
`JoinAccept.has_personal_state` field, and the final authoritative
`PlayerEventType::Respawned.respawns: u32` counter. The combined protocol is v91
(the handover-only API checkpoint was private v90); Handover stays tag72 and
C3d remains historically accepted v89 with Strict partial/parked and Mirror
the default. Focused actual loader, role-transition,
save/discard and three original-invitation transfer controls passed at their
recorded checkpoints. Actual initial client delivery in both orders and modes
also passed after correcting the skipped initial Replace. Complete combined
regression passed on `08e031b6231a9fbb9d6a7d25795a8f5470887000` (tree
`c663d5d37815787eecee0df3d9fcab9d7caf1930`): all 12 `./check.sh` categories,
6,525 native tests, all 112 ignored GPU controls and all 214 real-ecryptfs
handover controls on the same executable. Native test executable SHA-256 is
`02bc75515cdd564e7e54d22adca3ee4f701e0b1d392be5a7ef59b204d79b8ea0`.
The two-machine owner session remains pending. Optional website smoke and
11 ignored measurement/fixture-generation or live external controls were not
run. Earlier private checkpoint imports without the retained personal manifest
are refused;
this is not a compatibility promise for those source checkpoints.

The importer durably retains the exact bounded authenticated manifest in
`handover/personal-manifest.dat` before Ready. Activation's checked core and
that manifest select personal records by verified npub, lineage, generation,
transfer, member hash and admitted schema. Native loading installs the selected
recipient's full window, armour, vitals and schema1 progression; it does not
select positional player rows or donate the previous host's bag. A guest or
other identity receives no transferred personal record. Missing/corrupt expected
proof or current state refuses gameplay and preserves bytes.

The canonical `joiners/<npub>.dat` writer is v3, retaining the whole window,
correction debt and obligation history and adding bound schema1 progression.
Known v1/v2 dispatch explicitly and preserve their prior history/debt rules.
The whole file remains at most64KiB. Frozen transfer sidecars are explicit v2
seeds, and each new transfer captures current progression with its new context;
a previous mutable binding is not copied into the next seed. Combined v3 and
actual PersonalSync packet size are checked before freeze/retirement. Oversized
state refuses; nothing is truncated. Bootstrap atomically replaces the seed
once, confirms file/directory durability before gameplay, and never falls back
to a frozen seed when an existing v3 is corrupt. A later load seeing a complete
v3 retries durability rather than treating presence as proof of a durable rename.

Local primary/autosave authority is the exact selected WorldSave snapshot's
final `local_personal` field. This uses the same bounded canonical v3 codec and
commits with world/chest state. The first imported local snapshot gains a durable
personal baseline before play; explicit discard restores the matching primary
world and personal state. A selected snapshot refreshes the canonical mirror
before play. A dedicated local-to-remote role cut saves the actual current server
world with the local field cleared and removes old autosaves from live selection;
a native active owner cannot attach a second simultaneous remote body of the
same persona. Focused role/discard controls passed, including selected primary
and recovery-autosave state, future-dated autosave supersession and subsequent
native reopen. These paths also passed the final combined regression recorded above.

PersonalSync carries a bounded server-selected snapshot and an exact Applied
acknowledgement bound to action namespace, physical respawn generation, revision,
linked numbered window event and payload hash. Actual window/life application
precedes progression installation and Applied. Initial authorisation/prediction
is held before installation; polling and control traffic continue. The initial
whole-window Sync1 must actually apply successfully before progression can
install or its personal fence can advance the window frontier. If Personal2
arrives first, its bounded carriers wait; when Sync1 arrives it moves ahead of
those higher initial carriers in place, without changing their owned bytes or
remaining order. Replace-first may install its physical window while waiting
for the snapshot. A high frontier alone never proves this initial installation;
ordinary later window ordering and the parked Strict recovery remain unchanged.
The initial hold uses the existing aggregate count/owned-byte reservations.
Repeats are
inert, superseded acknowledgements cannot release a new snapshot, and queued
respawns are observed separately from actual application. The physical counter
reserves checked addition before any respawn mutation; exhaustion releases the
session and retains its record without wrapping. This does not change the
parked global Strict lifecycle.

Known schema1 maps are replaced without reward/claim/payout calls. Server updates
persist the live holder for later rejoin. The older schema1/v3 foundation did
not carry non-empty active quests, baselines or active local penalty/cooldown
state. The common schema2 holder carries these fields; checkpoint37 below
specifies the actual cut and current-fence settlement required before transfer.
Unsupported legacy state still refuses rather than being silently dropped. A verified
Plan body is restored unchanged only when its developed boolean matches the
saved marker stub; its latent exposure is never replaced by the stub's zero.

Freeze readiness includes typed action/request FIFO, deferred edits, retained
results/Applied fences, numbered window quiescence and exact PersonalSync
application. Focused actual typed/personal FIFO and applied-frontier controls
passed. Independent final review and the complete combined gate remain required
before acceptance.

The combined pack draft numbers each new PersonalSync snapshot with a genuine
no-window-change fence. Its full snapshot allocation and retained delivery
copy count against event bounds; the client retains body ownership in the
bounded personal inbox and orders fixed fence metadata with window carriers.
Progression applies and acknowledges only after that actual numbered window
frontier, including through a pack hold and actual physical-life application.
An exact accepted personal acknowledgement proves installation immediately,
but its bounded server frontier waits for older typed/action and edit queues
to settle. The automatic update pass then folds that acknowledged prefix;
a free control cannot move an older paced authorisation off its valid base.
This preserves the separate exact initial-install acknowledgement and current
snapshot quiescence semantics. The actual paced-authority control passed after
fixing the acknowledged-prefix deferral and in the final combined regression recorded above.


The adapter refuses generic `.axeworld`,
`.axeprofile`, export-to-folder and Fork for imported bound authority because
those formats omit activation proofs and participant files. This guard checks
retained proof/canonical bindings even after a dedicated role clears the local
snapshot field. Copying the complete world directory preserves those bytes;
export-to-folder is an archive fallback and is not a complete-directory backup.
Ordinary unbound worlds retain their existing export/Fork behaviour. A selected
bound local snapshot or current bound/corrupt-v3 canonical record without proof
refuses rather than creating a fresh bag. Selected primary/recovery world.dat
also confirms its own file/directory durability before local play.

An imported dedicated loader uses the existing recovery selection policy and
makes the remote role cut before exposing simulation or periodic/exit saves;
ordinary dedicated loading retains primary-only selection. The selected actual
server world, canonical personal state and superseded autosave become durable
in that order. Imported persisted pets use the same unchanged restore fold as
native loading before the cut saves them. Existing pet owner neutralisation and
positional kept-steed refusals remain in force; handover adds no pet schema
beyond the separate D2c-2 carrier.

Recipient consent also checks unsupported local quest/cooldown state and waits
for its unsent edits, window operations, queued requests and retained authority
receipts to settle before parking. Normal polling/flushing stays active while
consent waits. Initial PersonalSync installation and current state quiescence
have separate proofs: one exact bounded retained initial tuple can initialise
an attachment after a newer snapshot was issued but delayed. It cannot release
that newer pending snapshot, advance its current payload/window proof or permit
freeze. Only exact current Applied and the typed result/window fences do that.
Focused execution controls for these refinements passed. The original initial
client control exposed Personal2 application while Sync1 was still withheld;
the corrected actual four-case control passed, and an independently scoped
simulation-hold omission fails at its own physical tick assertion. Exact source
restoration returns the same executable bytes and green behaviour. These scoped
results also passed the final combined regression; they do not replace the owner playtest.


### Original invitation and retained copy — combined v91

The live continuation adapter performs a bounded stored-proof lookup before an
original-capability join or continued host preparation. All four hops share one
deadline, byte/candidate budget and the original user-selected relay set. Each
hop verifies its Prepared/Committed envelopes, exact predecessor and original
context; a known local public-digest prefix cannot roll back when a relay
withholds records. Prepared alone never routes, and conflicting commits refuse.
The checked final authority must match the world's exact Installed receipt; no
bearer is stored in the prefix cache. Encrypted setup Offer/Answer append an
optional exact root/capability/epoch/commit expectation. Capability mismatches
refuse before contact admission; an explicit contact call remains a separate
path. No game traffic, directory or operated service is added.

Repeated hosting or copying on a continued world preserves the immutable
original invitation fields. A disclosed abort makes that capability unavailable
instead of minting a hybrid invitation or inventing epoch0. Existing bounded
world-local Aborted/PendingAbort records, authenticated by their exact
install-local ledger entry and current Installed predecessor, preserve this
refusal across restart. The final host-start caller rechecks the actual selected
folder proof before constructing a server, refusing either direction of a
delete/recreate or ordinary/imported preparation mismatch. Local play and
explicit contact admission remain separate from that capability refusal.

A second packing worker prepares a distinct source-owned retained world before
Offer/irreversible retirement. It preserves genesis, authored history, Plans,
supported identity-bound personal state and source-own local snapshot, gives
the copy its own folder/world identity and fresh publication secret, and leaves
it inert. A compact source-signed personal provenance binds the exact retirement
payload, core, admitted manifest, copy identity and source attestation. The copy
contains no bearer or inherited Prepared/Activated authority. Exact ledger-owned
retirement durability permits non-overwriting promotion; failed release remains
inactive or retryable. The old original folder stays retired. A complete copied
world directory carries its checked personal provenance independently of the
origin installation's ledger. Mutable bound state wins after bootstrap.
Private inventory Plans also need that player's own `plan_store` backup
(Spec 02 §8.2.1). The [succession rehearsal](../testing/host-succession.md)
checks the retained and activated branches through separate restarts.
Retired original capabilities refuse before contact shortcuts, and the actual
local-owner identity cannot attach a simultaneous second remote body.

These adapters remain a reviewable private checkpoint. Actual original root
0→1, hand-back 2 and later retirement 2→3, retained native fault/retry and
representative assertion-failure/exact-restoration controls passed at their
recorded checkpoints. The final immutable combined native/GPU/WASM and
real-disk regression remains required before feature acceptance; cold lookup
tests and source inspection do not substitute for those actual callers.


Frozen source capture reads the existing regular native world_meta.json through
a 2MiB input/allocation bound and strict complete JSON parsing. Healthy pretty
JSON and known historical field defaults remain supported. Missing, torn or
unreadable metadata refuses the transfer with the source intact; capture never
uses display placeholders or torn-file recovery to fabricate history/genesis,
rules or scenario settings. Archive metadata still requires the exact compact
canonical sender codec, and ordinary local recovery is unchanged. Actual
GameState missing/torn refusal and malformed/healthy native parsing controls
passed. Restoring the unsafe metadata fallback failed at the actual refusal
assertion; exact source restoration returned green with the same executable
bytes. These controls also passed the final combined regression recorded above.


### D2c-3 common progression foundation (implementation checkpoint, not quest acceptance)

The quest worktree extends the existing canonical holder to explicit Imported,
WorldLocal and Guest bindings. Imported retains its authenticated transfer
context, manifest and core. WorldLocal binds a random durable 128-bit world
scope to a verified npub, or to a trusted local legacy seat; a folder name or
terrain seed is never the scope. Guest binds only the current random action
session and actual attachment generation, and canonical file reads/writes
refuse guest state. All three use the same bounded progression codec and the
existing window/debt carrier; no second player progression file is introduced.

The mutable writer is version4. Separate exact known1/2/3 readers preserve their
window, vitals, debt, obligation provenance and full known progression. The
historically delivered local wrapper is version3 only; its exact bytes remain
inside the selected old53-field/footer55 body until that body and its authority
are validated. Known Sidecar member schema1 still carries the unchanged version2
seed. Progression members explicitly admit authenticated schema1 or schema2,
with declared payload schema matching the manifest before conversion. Schema2
adds bounded quest identity, frozen exact non-Plan rewards, baselines and
remaining gameplay timers to the same maps. It does not invent earlier kill
history for an old window-only record.

Every attachment advertising personal authority receives an actual complete
InventorySync1, including an empty fresh signed or guest bag, before its numbered
personal fence. The actual physical initial-apply proof, held-prefix byte/count
limits, paced authorisation order, exact initial acknowledgement and latest
quiescence remain unchanged. A personal acknowledgement alone never releases a
Pack/Quest flight. The joined request adapter below builds on this foundation.

Lending-host scope preparation saves the actual GameState world and local seats
and confirms the primary file, its directory and parent directory before
external gameplay admission. A failed preparation restores the exact live
quest progress, clock, binding, world scope and local selection and leaves local
play available. The final failure preserves prior session-save flags and marks
the save failed, even if the ordinary writer had already reported success.
Each local host instance records
one actual preparation outcome. A refusal appears to the host and rejects new
attachments after their identity/policy checks; existing polling, control
acknowledgements and shared simulation continue. The explicit pending-death
preflight (D4 slice 4) temporarily refuses admission without attempting scope
preparation, then retries once its backlog drains. Ordinary preparation errors
remain latched; restarting hosting begins a fresh preparation attempt. Expired legacy decline timers do not block it. An
already validated Imported holder keeps its exact proof/context while an absent
independent world scope is saved; failure restores the old scope and holder.

An ordinary save may have renamed a proposed primary before a later error or
directory barrier fails. That actual selected primary remains on disk; failure
does not promise restoration of old primary bytes. Small private preparation
metadata retains only the directory/session, intended scope/holder identity and
validated actual selected hash, never another inventory, progression or timer
body. Manual save, actual autosave, server routine save and authority-changing
role/handover cuts refuse before effects while that preparation is unresolved.
No-op selected-owner admission checks remain reachable so an actual signed join
can retry the same pending operator scope. A pre-commit refusal with exact
unchanged predecessor bytes leaves no provisional commitment. A changed,
foreign or unreadable first-attempt selected authority stays refused and guarded
until checked reopen, rather than becoming a fresh default or overwrite target.

An explicit retry validates the same native signer/context, directory/session
and actual selected identity/hash before writing. It reuses the same proposed
scope and captures current live maps, holdings and honest elapsed gameplay;
the provisional selected progression is never installed over the live owner.
Persistent directory faults refuse repeated attempts at their own strict
barrier. Success clears the private metadata and updates the host's preparation
outcome only after the ordinary write and strict confirmation both pass. Entry
and exit clear only session metadata, preserving actual selected files and the
existing primary/autosave reopen rules. Existing bound scope shortcuts also
confirm the barrier without remigrating their timers or replacing their proof.

A lent server checks the actual selected scope against its borrowed world. A
native prepared outcome requires a valid actual selected local holder; the
server's dedicated selected-holder cache remains independent and is never
filled by copying the native body. A genuinely prepared operator scope with no
native holder uses the scope-only path and still confirms the strict barrier;
it creates no invented native readiness or holder. Dedicated preparation keeps
the exact existing selected-holder identity, including exact absence, and does
not assign scope ownership to the first signed requester. WorldLocal selected
holder and world scope must agree; Guest cannot own a local selected snapshot.
Imported keeps its independent authenticated proof context. These are source
checkpoint27 behaviours awaiting reviewed runtime verification, not full quest
acceptance or a default change.

Dedicated routine saves preserve an unclaimed selected local personal snapshot. A matching verified player can
change it to remote authority only after the canonical record is written; the
explicit role cut then clears the local selection and parks the superseded
autosave. Native reopen validates the selected snapshot's scope and player rather
than substituting a fresher remote mirror. Only when the selected snapshot explicitly
has no holder after a remote role cut can native play select the signed-in
player's current matching WorldLocal canonical record. Its durable world scope,
verified npub and complete zero-obligation provenance must match before a local
seat is installed. The selected baseline is durably written before gameplay;
corrupt, foreign, owed or incomplete records refuse without changing their bytes.
An older selected holder always wins over a newer canonical mirror. Generic
copies which omit canonical bound records refuse their omission. Existing imported proof/corruption guards
remain strict.

The extension allocates protocol92 and appended QuestResult76/QuestView77; the
complete Quest intent/request/UI and backed completion path remain under active
implementation. The prior accepted v91 pack/C3d bytes stay pinned. Mirror remains
default and global Strict recovery remains parked. The foundation's original
active-quest refusal is superseded only by the checked common-holder path below;
unsupported legacy state and incomplete current holders remain ineligible.

#### D2c-3 joined request checkpoint (unverified feature work)

Intent13 carries an unpredicted ordinary quest request. The server resolves the
actual current actor and original live villager, checks reach/facing/permission,
and freezes an offer for one dialogue incarnation. Accept/Decline/TurnIn name
that server-owned offer or accepted quest; no client reward is accepted. The
existing profession pools and reward amounts remain unchanged. Joined terms,
previews and payouts contain no monetary or raid/treasury contribution.

A completion stages only the ordered 36-slot material cost and admits its exact
source places through the same narrow pending-prefix backing rule used by packs,
in both inventory modes. It reserves the whole canonical cost event, genuine
reward Grants, LAST PersonalSync fence and immutable terminal result batch before
consuming the quest. QuestResult76 carries the cost-only window and the LAST
ordinal; QuestView77 refreshes a bounded dialogue without changing holdings.
The same Pack/Quest flight guards local mutation, while control and world FIFO
intake remain readable. Receipt retirement waits for actual LAST progression
installation; its exact personal acknowledgement precedes the receipt ACK.
A superseded quest tuple can prove its own flight without releasing a newer
personal delivery or handover fence.

Before the shared three-queue merge, numbered positions in each owned queue
are stably ordered by their actual event number. Event-0 metadata retains its
queue position, equal numbers retain arrival order, and ordering allocates no
scratch buffer. This places a cost carrier delivered through the world FIFO
before higher reward and personal/view metadata already held by the inbox.
Immediately before applying a numbered grant, the client checks the actual
applied window frontier. A grant at or below that frontier is inert, including
its overflow report and pickup audio; a repeated terminal batch cannot grant
twice. Legacy event-0 grants retain their existing behaviour. This uses the
existing frontier and adds no inventory ledger or retained history.

A current-life quest flight holds the same bounded inbox until its actual
world-FIFO cost carrier, every middle reward ordinal and exact LAST personal
marker are present, alongside the validated pending LAST progression body.
A higher view, LAST alone or reward alone cannot advance physical stock or
the applied frontier through an incomplete batch. The check scans already owned
carriers without another buffer or ledger. Once the actual prefix and personal
application prove completion, drained carriers are not required again. An old
flight superseded by an actually applied respawn does not wait for its discarded
old personal body: the existing actual current-life window/personal proof still
gates receipt retirement. Socket observation alone cannot supersede the life.

Reward origin is captured in the existing once-only applied-grant ledger. Genuine
unfit units return beside that exact giver's captured position, including after
the giver dies, moves or leaves interest. Ordinary grants preserve their existing
routing. Remaining gameplay timers use a runtime anchor on the same holder;
kill/decay/quest mutations and canonical saves project all remaining timers,
restore re-anchors without offline decay, and actual expiry is a discrete revision.

A remote death credit carries its position and optional village resolved from
that death sweep's actual world. On a lending host the authority's early death
phase borrows the actual World/ECS outside the full network window; its resolved village travels with
the credit instead of being looked up in the empty unborrowed server world.
An explicit absent village stays absent, without fallback. Owning server sweeps
resolve from their own actual world. The existing attachment-generation gate,
common-holder projection/revision/encode-before-commit checks and legacy kill
event/counter behaviour, including common-write errors, are unchanged. This
checkpoint changes no clock, proof, save or active-transfer eligibility rule.

This correction is source work awaiting bounded execution. Actual GameState
controls established separate ordering loss, duplicate reward and duplicate
overflow feedback failures before the narrow correction; its restored runtime
results remain pending.
Native portable-quest use and full original/retained active continuation are still
pending; both common-active handover refusal guards remain enabled. None of this
is final feature acceptance or a change to the Mirror default/global Strict scope.

(Superseded by the web rule, G4b-1: the web build joins no server, so the browser guest
transport this paragraph names is gone.) The browser guest transport used the same portable common-progression
inbox, real initial whole-window proof, bounded held-prefix accounting and exact
PersonalACK/receipt gate as native clients. Snapshot/acknowledgement layouts and
SHA256(snapshot bincode) bytes are unchanged. Browser play never gains native
sign-in, an identity file store or handover authority from this client adapter;
the public browser taster remains offline. The scoped WASM library type check
verifies portable compilation only, not actual browser gameplay.


### D2c-3 reputation day authority (checkpoint30 source, verification pending)

Reputation drifts one point toward zero per 24,000 accumulated **actual natural
solar units** at the active world-clock owner, rather than every 6000 logical
ticks or each visible phase rollover. Native nonjoined play counts its actual
`world_time_step`; an owning dedicated/no-lend server counts its actual +1
advance. Joined visual extrapolation has no reputation authority. `/time speed`
changes subsequent natural units; `/time set` and sleeping only relocate phase
and grant no decay. A lighting `time_lock` leaves natural raw clock advances
running. Existing raid/treasury numerical 6000 scheduling and gossip are unchanged.

A lending host consumes the same genuine native day for its local holders and
passes one private runtime stamped offer to the lending server run that was
already present at that advance. Only that run, owner and same complete fixed
tick may consume it once; duplicate, stale, foreign-owner or later/new-host
windows cannot replay a cached day. Connected in-world authoritative holders,
including dead bodies, are eligible at actual application; server inbound
admission and departure run before the server applies the event. Real current
Personal snapshots and physical/Applied frontiers still settle each mutation.
Offline holders receive neither events nor catch-up.

Event provenance is runtime-only. Temporary hosting, lending and failed leave
preserve the partial day. A true world reopen carries it on too: the authority
clock (tick, day clock and the partial reputation day) has been saved with the
world since format 60, so only the runtime owner is new, and saved scores and
honest remaining gameplay timers restore (corrected 2026-12-02; this text said
"a fresh partial day" until the `d2c3` reopen test was brought up to date). A
dedicated restart was not re-checked against this rule. No cyclic phase, new
record/protocol/save schema, or dedicated persisted clock parity is claimed.
No-lend keeps its existing owning-server+1 natural advance even when native
accelerated phase is mirrored; matching accelerated host/server clock ownership
remains D4. These source changes await reviewed exact runtime controls and do
not claim final quest/carry acceptance.


#### D2c-3 active common carry (checkpoint37 source, verification pending)

A carry cuts only the source's actual native seat0 and the chosen authenticated
recipient. Each SAME holder projects all accepted terms, cumulative baselines,
declines and penalty timers once at one aligned native/server logical tick.
Guest holders are neither projected nor persisted; their existing gameplay
clocks remain honest through freeze and abort. All in-world seats must first
settle their actual action/edit/result/window and current Personal delivery,
including guests. Outstanding Pack/Quest flights and unresolved selected-scope
preparation refuse. Scope/selected-directory confirmation happens before the
save fence; ordinary save cannot be used to prepare authority under that fence.

Both candidates, checked revisions, encoded records, map storage, numbered
remote fence, delivery tuple/hash and outgoing bytes are reserved before either
participant changes. Abandon leaves both holders, clocks, bindings and physical
places exact. Commit performs no fallible allocation or callback between the
participants, then anchors each SAME clock at the cut. A cut ticket retains only
provenance and fingerprints, never another gameplay/timer/body holder. The
preencoded output is sent only after the ticket is stored. If the projected
remote bytes are unchanged, actual full current Delivery/window proof avoids a
redundant fence, revision, packet or ACK; absent records and high scalar ACKs
cannot create that proof.

Capture, packing and disclosure wait for the exact current authenticated
session/life/revision/event/context/hash Applied and the authorised zero-effect
Personal window fold. Frozen control reads only the chosen seat's genuine
Applied/Handover traffic; late ordinary bytes block or abort in their original
FIFO. It performs no simulation, admission, edits, grants, general window flush
or save. Bounded retry/deadline uses control time, not the frozen gameplay clock.
Guest queues and the final closed-link PreparedAck/Committed paths keep their
existing ownership and release semantics.

At real recipient consent, a sealed binding moves the established transport.
Every-mode pumping, including Paused, uses the SAME Personal Inbox, WindowInbox
and live player slot. Joint admission reserves the actual snapshot plus its
zero-effect marker before either publishes; sealed metadata binds the same
move-stable Inbox origin, session/context/life/base and exact snapshot. Only a
consecutive current-life Personal-only prefix can apply. Decodes, replacement
maps, hashes, ACK storage and wire bytes are prepared before any prefix/body or
frontier is removed. Commit installs once and returns only that real Inbox's
ACKs to a typed held-link sink. No arbitrary scalar ACK, ordinary receipt
retirement into the parked placeholder or general window drain is permitted.
Queued send is not source settlement. Actual retained capacities and overlapping
staging, including GameState's carried FIFO metadata, remain within the existing
2MiB/1024-entry, eight-snapshot and parked 4MiB bounds. Abort preserves raw FIFO
replay ownership; Prepared/terminal durable waits do not depend on live gameplay
gates or a newly available transport.

Carry completeness belongs to the current holder/attachment. After the actual
generation check, a remote missing or failed common mutation monotonically
clears `progression_tracked`; missing alone leaves `personal_read_failed`
unchanged, while established decode/count/revision/encode failures retain their
existing sticky read-failed behaviour. Later success, installation, ACK or save
cannot upgrade this attachment. Legacy credit increments and one normal kill
event keep their existing error ordering. Stale generations remain inert.
An untamed Nostrich Vow is unsupported even when common credit and current ACK
succeed; LAST_HIT/NEAREST both refuse portability, with the existing tamed
exemption. Native lost bound credit/expiry/decay similarly marks a private
current-holder incomplete flag, preserving old maps and clock on failure and
never falling back to a second counter. Only the actual existing world/holder
reset or new construction clears it. These flags add no persistent schema,
marker or cross-process completeness promise; abort does not restore stale
pre-cut timers or clear incompleteness.

Source controls cover genuine original-link epochs0→1→2→3, retained Save/Discard,
complete-folder proof portability and fault retry, signed dedicated/native role
return, frozen-term completion costs/rewards/reputation once, and zero monetary
effects. A separate explicitly authored physical fixture covers nonempty private
Plan bodies and nested allocations across current cut/abort/retry and Prepared
close; it is not earned quest activity or transfer of another player's body.
All checkpoint37 source/runtime controls and the final combined gates remain
unexecuted at this source checkpoint. Mirror default, parked global Strict
recovery, D3 opt-in/default decisions and D4 simulation parity are unchanged.


### Wire 96 ordered park

This implementation corrects an ordering fault: consent previously parked the
recipient before ordinary output already in flight had applied, causing genuine
active-carry attempts to refuse before fresh current Personal settlement.
The full gate (`check.sh`, 13 of 13 checks) passed on the lane's merge commit
`55ff1625` on 2026-11-01 (see `docs/integrations/fray/2026-10-31-keep-authority-handoff.md`);
owner QA remains pending. Application 0.2.27 and save 59 are unchanged. Older protocol
peers are refused at join. Existing Notice, Personal and Prepared messages keep
their meanings.

Two append-only fixed Frame variants have discriminants 13 and 14. FreezeFence
contains transfer[16], nonce[16], authority digest[32], selected persona[32],
selected runtime[32] and the source-issued attach generation u32. Parked contains
transfer[16], nonce[16], fence digest[32] and signature[[u8;32];2]. Their tagged
logical sizes are 137 and 133 bytes. The existing bounded codec rejects trailing
bytes and malformed fields; each new wire's actual capacity must fit 512 bytes.
Both receivers check the actual incoming Vec allocation before the new phase
can accept the control; discarding a source packet's tag does not reduce that
allocation. Every draining carrier also passes the general wire-length bound
before header or payload decoding, with refusal retaining its actual raw owner.

Consent enters recipient Draining on the same normal owner; new gameplay stops,
while normal receive/application and generated retirement ACK/GrantUnfit sends
remain available. Source verifies consent and the live selected boundary, then
freezes the actual world, clocks and save fence and enters AwaitingParked. It
sends a fresh FreezeFence after its last ordinary output on that same ordered
connection. No current-holder commit or capture has happened at this point.

Each draining poll reads at most one total raw carrier, including replay,
control and malformed input. Another read needs a completed ordinary application
pass, and waits while ChunkIntake actually carries authoritative world steps.
The existing GameState network_receive/application runs once before the pause
return, including Paused; a frame-local flag skips its later invocation. Normal
cross-packet window and Personal retirement can progress before the fence. At
the fully checked fence, raw reading stops persistently across all later polls.
Subsequent transport bytes stay raw; post-fence replay is refused, never drained
merely to make the existing replay-empty park gate pass.

At that boundary, actual world application, local edits, WindowInbox, the SAME
Personal Inbox, action/pack/quest requests and physical life must be settled.
The normal owner then returns its genuine ParkedPersonalLink. Its installed
same-origin binding projects transfer, player index, namespace session, signed
GameplayContext, life and observed/applied life. Require installed ACK life ==
attachment life == observed/applied life. Guest, LegacyLocal and absent contexts
cannot prove a selected signed park. Imported contexts retain their existing
participant, lineage, generation and transfer values. No pointer, Arc address,
Personal revision or snapshot body becomes new application authority.

Canonical SHA-256 layouts in handover/live/park.rs use distinct versioned domains
ending in a zero byte, fixed arrays and little-endian integers. Authority binds
lineage, epoch, committed certificate, runtime, persona and expiry. The freeze
digest additionally binds protocol, transfer, nonce, selected persona/runtime
and source-issued generation. The signed park digest binds that reconstructed
fence, the actual attachment digest and the selected runtime/persona. Existing
runtime Schnorr APIs sign and verify the reconstructed digest, never a peer's
chosen digest. Source rechecks its actual live seat/generation, namespace,
BoundPersonal context, Delivery.current/last and physical life against the proof.
This ephemeral claim replaces neither fresh Personal ACK nor final PreparedAck.

Both new waits have absolute 60-second local deadlines and monotonic checks,
within the existing operation cap, checked before accepting a queued proof or
changing ownership. Recipient sign-in, physical life and connection remain live
checks while it has no held link. Each side's fixed phase metadata fits 512 bytes;
a 16 KiB new-control cap conservatively charges fixed preparation values and the
actual overlapping capacities and owners of both encoding/tagging Vecs. Existing
world/cache/transport and crypto runtime storage retain their separate limits;
this is not a whole-receiver memory bound.

The live SourceSession extracts at most 16 controls per pump, under one combined
oldest-first limit across its routed inbox and frozen raw FIFO. It reserves and
checks the actual outer Vec and selected fixed-control capacities before any
removal, with fixed preparation/owner sizes and two maximum outgoing buffers
reserved for a possible Accept transition inside that batch. Ordinary and
unselected control packets keep their original allocation and FIFO order. The
extractor scans the complete original bounded FIFO span by in-place rotation;
16 removals is not a 16-entry scan limit. The existing 8 MiB raw FIFO policy is
separate, and no second taken/kept container is allocated. Any routed or raw
control left after a park claim prevents fresh current preparation. The generic
direct HostedServer reader retains its old scope; this bounded reader belongs
to the live SourceSession and preserves final PreparedAck's close exception.

Before the first possible proof send, all fallible signing/encoding/capacity work
borrows the genuine returned link. Failure restores that exact transport with
honest empty replay, retains its actual lease and sends Abort through the normal
owner while clearing only this transfer's stop. Success installs the held link,
binding, socket, session and lease before sending. Afterwards delivery is
uncertain: existing held abort/replay and actual post-commit semantics apply.
Leaving during normal Draining cancels before normal ownership is torn down.

Verified park enters Frozen, whose fresh current preparation still requires a
bounded actual all-seat raw/typed/current precommit recheck. Earlier ordinary
obligations cause busy abort/resume BEFORE prepare_cut.commit; there is no broad
frozen gameplay or GrantUnfit processor. A fresh current Personal ACK still
precedes capture. Post-commit failures retain the actual cut. A closed link
cannot admit an early Parked proof through the existing final PreparedAck
closed-last-frame exception. There is no claim of global future transport
silence, or that still-raw guest input was already an accepted world mutation.

Fixed codec/crypto/life/capacity, normal-owner cancel/leave, deadline/close,
wrong-context/generation, sticky poll, pre-send restoration, post-fence replay and
precommit-busy controls accompany the source. Their execution, the original
three-epoch/retained/private-custody carry tails, focused regressions, WASM gates
and the final combined check.sh are still required. Source-session component
fixtures provide narrower evidence than actual GameState/UI/application tests.
No executed owed-GrantUnfit settlement is claimed; source ordering and generic
all-ordinary precommit refusal are the selected guarantee until a genuine owed
case is independently established.

Default-spawn native own-carrier continuation installs the selected saved spawn
and restores the selected record's optional `local.pos`, falling back to that
saved spawn when the local field is absent. Reaching the original quest giver
is ordinary play after restoration. Native acceptance controls reopen through
the actual queued menu flow and compare BOTH loaded body and spawn against
scalar inputs observed from the borrowed selected record at first Playing,
before any gameplay tick or movement. The observation retains only those
position fields and is consumed before play.

The same live original giver may then be approached through bounded native
input and physics before the existing range, actual RMB and dialogue checks.
Actual logical ticks and wall time bound the approach; genuine timer progress,
pickups and damage remain part of its outcome. Exact private contents are
checked before movement and again after the existing interaction assertions.
These acceptance refinements retain the full continuation tails and remain
subject to their actual execution and the final combined gate above.

### 0.11.0 multiplayer compatibility

Upgrade host and joiners together. Protocol 122 carries wooden and iron scythes as tool byte 15 in both the full stack and the held item. Protocol 121 peers get the version mismatch at join. The host sends the furnace's chosen facing with the existing block metadata. Every viewpoint uses that value. Each campfire's existing four slots carry progress rounded down to seconds, with completion exact. A visible book uses the existing book kind and signed flag. No pages or author data are needed for a held model.
