//! A joiner builds the host's world from `JoinAccept` (gap-audit T2-9,
//! protocol v65).
//!
//! The joiner regenerates the host's terrain locally, so it must generate
//! with the host's seed AND world flags. Before v65 `JoinAccept` carried only
//! the seed, and the joiner never applied even that: it generated from a
//! random-seed blank meta before the accept arrived. These tests drive a REAL
//! join through `HostedServer::tick` (channel transport, no sockets) and build
//! the joiner's world the way the loading screen does — `JoinedWorld::to_meta`
//! then `World::apply_meta_rules` + the meta's seed — and compare generated
//! columns block for block with the host's.

use crate::biome::BiomeGenerator;
use crate::chunk::CHUNK_SIZE;
use crate::hosted_server::{HostedServer, RemoteTransport};
use crate::protocol;
use crate::remote_client::{build_join_request_guest, JoinedWorld, RemoteClient};
use crate::transport::ClientTransport;
use crate::world::{worldgen_fingerprint, World, MAX_CHUNK_Y};

/// WebSocket + 0 remote slots: no accept thread, no sockets, and the open
/// join policy a guest JoinRequest needs. The world name must not exist on
/// disk, so `initial_load` generates fresh terrain and writes nothing.
fn start_open_server(world: &str, seed: u32) -> HostedServer {
    HostedServer::start(1, world.to_string(), seed, 0, RemoteTransport::WebSocket { port: 0 })
        .expect("hosted server starts")
}

/// Join as a guest and return what the loading screen would build from.
fn join(hs: &mut HostedServer) -> JoinedWorld {
    let client = hs.attach_test_remote();
    let mut rc = RemoteClient::from_transport(
        Box::new(client),
        build_join_request_guest("Joiner", 0),
        None,
    );
    hs.tick();
    rc.poll();
    rc.pending_joined_world.take().expect("the host's JoinAccept arrived")
}

/// The joiner's world, built as `GameState::enter_joined_world` builds it.
fn joiner_world(joined: &JoinedWorld) -> (World, BiomeGenerator) {
    let meta = joined.to_meta();
    let mut w = World::new();
    w.load_bundled_plans(); // as `GameState::new` does for every client world
    w.apply_meta_rules(&meta);
    (w, BiomeGenerator::new(meta.seed, meta.generator().expect("a known generator")))
}

fn host_generate(hs: &mut HostedServer, cx: i32, cz: i32) {
    let s = &mut hs.server;
    s.world.generate_column(cx, cz, &s.biome_gen);
}

fn assert_column_matches(host: &World, joiner: &World, cx: i32, cz: i32) {
    let cs = CHUNK_SIZE as i32;
    let mut solid = 0u32;
    for x in cx * cs..(cx + 1) * cs {
        for z in cz * cs..(cz + 1) * cs {
            for y in 0..(MAX_CHUNK_Y + 1) * cs {
                let (h, j) = (host.get_block(x, y, z), joiner.get_block(x, y, z));
                assert_eq!(h, j, "joiner's block at ({x},{y},{z}) differs from the host's");
                if h != crate::block::AIR {
                    solid += 1;
                }
            }
        }
    }
    assert!(solid > 0, "column ({cx},{cz}) generated nothing to compare");
}

#[test]
fn joiner_generates_the_hosts_normal_terrain() {
    let mut hs = start_open_server("t29-join-normal", 31_337);
    let joined = join(&mut hs);
    assert_eq!(joined.seed, 31_337, "the host's real seed");
    assert_eq!(joined.rules.world_type, "normal");
    assert_eq!(joined.worldgen_version, worldgen_fingerprint());

    let (mut jw, jbg) = joiner_world(&joined);
    // Columns far from both spawns, so neither side generated them yet.
    for (cx, cz) in [(37, -12), (38, -12)] {
        host_generate(&mut hs, cx, cz);
        jw.generate_column(cx, cz, &jbg);
        assert_column_matches(&hs.server.world, &jw, cx, cz);
    }
}

#[test]
fn joiner_of_a_flat_world_generates_flat_not_biome_terrain() {
    let mut hs = start_open_server("t29-join-flat", 7);
    // A flat sand world with no mobs and keep-inventory, as `initial_load`
    // would have mirrored it from the host's meta.
    let mut meta = crate::save::WorldMeta::new("t29-join-flat");
    meta.world_type = "flat".into();
    meta.ground = "sand".into();
    meta.mobs_enabled = false;
    meta.keep_inventory = true;
    meta.fire_spread_enabled = false;
    hs.server.world.apply_meta_rules(&meta);
    hs.server.fire_spread_enabled = false;

    let joined = join(&mut hs);
    assert_eq!(joined.rules, protocol::WorldRules::from_meta(&meta), "every flag reaches the joiner");

    let (mut jw, jbg) = joiner_world(&joined);
    assert!(jw.has_flat_floor() && !jw.mobs_enabled && jw.keep_inventory);
    let (cx, cz) = (25, 25);
    host_generate(&mut hs, cx, cz);
    jw.generate_column(cx, cz, &jbg);
    assert_column_matches(&hs.server.world, &jw, cx, cz);
    let floor = crate::workshop::WORKSHOP_FLOOR_Y;
    let (x, z) = (cx * CHUNK_SIZE as i32 + 3, cz * CHUNK_SIZE as i32 + 3);
    assert_eq!(jw.get_block(x, floor, z), crate::block::SAND, "a flat sand floor");
    assert_eq!(jw.get_block(x, 0, z), crate::block::AIR, "no biome terrain under it");
}

#[test]
fn joiner_of_a_workshop_world_generates_the_void_preset() {
    let mut hs = start_open_server("t29-join-void", 7);
    hs.server.world.is_workshop = true;
    let joined = join(&mut hs);
    assert!(joined.rules.is_workshop);
    let (mut jw, jbg) = joiner_world(&joined);
    let (cx, cz) = (-30, 18);
    host_generate(&mut hs, cx, cz);
    jw.generate_column(cx, cz, &jbg);
    assert_column_matches(&hs.server.world, &jw, cx, cz);
}

#[test]
fn join_accept_spawn_is_where_the_host_placed_the_joiner() {
    let mut hs = start_open_server("t29-join-spawn", 7);
    let joined = join(&mut hs);
    let slot = hs.server.players.len() - 1;
    assert_eq!(joined.spawn, Some(hs.server.players[slot].player.pos));
}

#[test]
fn host_records_a_joiners_worldgen_version() {
    let mut hs = start_open_server("t29-join-wgv", 7);
    let client = hs.attach_test_remote();
    let mut req = build_join_request_guest("Older", 0);
    req.worldgen_version = worldgen_fingerprint() ^ 1;
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
    hs.tick();
    let slot = hs.server.players.len() - 1;
    assert!(hs.server.players[slot].worldgen_mismatch());
}

/// Terrain T1 (v95) — a host whose world meta records generator v3 (as a
/// dedicated server's freshly bootstrapped world does) sends it in
/// `JoinAccept`, with its fingerprint for v3; the joiner builds its terrain
/// with v3 and generates what the host does.
#[test]
fn joiner_of_a_v3_world_generates_with_v3() {
    let name = format!("t1-join-v3-{}", std::process::id());
    let mut meta = crate::save::WorldMeta::new(&name);
    meta.seed = 2026;
    // New worlds are v4 now; a v3 world (every world made before) still joins as v3.
    meta.worldgen_version = crate::biome::Generator::V3.version();
    crate::save::save_world_meta(&name, &meta).expect("meta written");
    let mut hs = start_open_server(&name, 2026);
    assert_eq!(hs.server.biome_gen.generator(), crate::biome::Generator::V3, "taken from the meta");
    assert_eq!(hs.server.world.generator, crate::biome::Generator::V3, "and kept through the world's open");

    let joined = join(&mut hs);
    assert_eq!(joined.generator, crate::biome::Generator::V3);
    assert_eq!(joined.worldgen_version, crate::world::worldgen_fingerprint_for(crate::biome::Generator::V3));
    assert_ne!(joined.worldgen_version, worldgen_fingerprint(), "v3 and v2 never agree by accident");
    assert!(joined.worldgen_mismatch_notice().is_none());
    let slot = hs.server.players.len() - 1;
    assert!(!hs.server.players[slot].worldgen_mismatch(), "same build: same v3 fingerprint");

    let (mut jw, jbg) = joiner_world(&joined);
    assert_eq!(jbg.generator(), crate::biome::Generator::V3);
    assert_eq!(jw.generator, crate::biome::Generator::V3);
    let (cx, cz) = (41, -9);
    host_generate(&mut hs, cx, cz);
    jw.generate_column(cx, cz, &jbg);
    assert_column_matches(&hs.server.world, &jw, cx, cz);
    let _ = crate::save::delete_world(&name);
}

/// Terrain T1 (v95) — a world with no recorded generator (here: none on disk)
/// stays v2 for its host and its joiners.
#[test]
fn joiner_of_a_v2_world_generates_with_v2() {
    let mut hs = start_open_server(&format!("t1-join-v2-{}", std::process::id()), 7);
    assert_eq!(hs.server.biome_gen.generator(), crate::biome::Generator::V2);
    let joined = join(&mut hs);
    assert_eq!(joined.generator, crate::biome::Generator::V2);
    assert_eq!(joined.worldgen_version, worldgen_fingerprint(), "v2's fingerprint, as before v95");
    let (_, jbg) = joiner_world(&joined);
    assert_eq!(jbg.generator(), crate::biome::Generator::V2);
}

/// Terrain T1 (v95) — on a v3 world the host compares the joiner's v3
/// fingerprint, not its v2 one: a joiner that did not announce v3 is pushed
/// real chunks.
#[test]
fn a_joiner_without_the_worlds_generator_is_a_mismatch() {
    let mut hs = start_open_server(&format!("t1-join-nov3-{}", std::process::id()), 7);
    hs.server.biome_gen = BiomeGenerator::new(7, crate::biome::Generator::V3);
    let client = hs.attach_test_remote();
    let mut req = build_join_request_guest("NoV3", 0);
    req.generator_fingerprints.clear();
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
    hs.tick();
    let slot = hs.server.players.len() - 1;
    assert!(hs.server.players[slot].worldgen_mismatch());
}


#[test]
fn an_older_clients_join_request_gets_the_mismatch_reason_not_silence() {
    // A v64 JoinRequest lacks the trailing `worldgen_version`, so it no
    // longer decodes; before v65 that meant the client waited forever.
    #[derive(serde::Serialize)]
    struct V64JoinRequest {
        protocol_version: u32,
        player_name: String,
        auth_event: Option<crate::signet::SignetAuthEventWire>,
        handle_credential: Option<crate::signet::SignetCredentialWire>,
        skin_key: u64,
        client_nonce_hex: String,
    }
    let mut hs = start_open_server("t29-join-v64", 7);
    let client = hs.attach_test_remote();
    let old = V64JoinRequest {
        protocol_version: 64,
        player_name: "Old".into(),
        auth_event: None,
        handle_credential: None,
        skin_key: 0,
        client_nonce_hex: String::new(),
    };
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &old));
    hs.tick();
    let mut reason = None;
    while let Some(pkt) = client.try_recv_from_server() {
        if let Some((protocol::PacketType::JoinReject, payload)) = protocol::deserialize_header(&pkt)
            && let Ok(rej) = protocol::safe_deserialize::<protocol::JoinRejectPacket>(payload)
        {
            reason = Some(rej.reason);
        }
    }
    assert_eq!(reason, Some(protocol::protocol_mismatch_reason(64)));
}

/// v101 (off-hand plan, slice 2) — a protocol-100 client's JoinRequest still
/// decodes (the join packets did not change), so it is refused by the version
/// check with the readable reason, never left waiting and never let in to
/// misread the new use-packet shapes.
#[test]
fn a_protocol_100_client_is_refused_cleanly() {
    let mut hs = start_open_server("t101-join-v100", 7);
    let client = hs.attach_test_remote();
    let mut req = build_join_request_guest("OldBuild", 0);
    req.protocol_version = 100;
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
    hs.tick();
    let mut reason = None;
    let mut accepted = false;
    while let Some(pkt) = client.try_recv_from_server() {
        match protocol::deserialize_header(&pkt) {
            Some((protocol::PacketType::JoinReject, payload)) => {
                reason = protocol::safe_deserialize::<protocol::JoinRejectPacket>(payload).ok().map(|r| r.reason);
            }
            Some((protocol::PacketType::JoinAccept, _)) => accepted = true,
            _ => {}
        }
    }
    assert!(!accepted, "never let in");
    assert_eq!(reason, Some(protocol::protocol_mismatch_reason(100)));
    assert!(protocol::protocol_mismatch_reason(100).contains("100"), "and the reason names the version");
}

/// v102 (0.2.42) — a protocol-101 client decodes every packet of this build
/// but reads a furnace click's source, block 385 and held kind 5 differently,
/// so it is refused at join with the readable reason, never let in. v106 (main
/// 0.2.42 merged into Tier 3) keeps the refusal.
#[test]
fn a_protocol_101_client_is_refused_cleanly() {
    assert!(protocol::PROTOCOL_VERSION > 101);
    assert_refused_at_join(101);
}

/// v107 (main 0.2.43 merged into Tier 3, 0.3.1) — a peer on main's released v102 (0.2.42) or
/// v103 (0.2.43, the spyglass), on a Tier 3 dev version (102 to 105), or on Tier 3's v106 (0.3.0)
/// reads the wire differently (Tier 3's packets and fields, main's meanings, or no Spyglass and
/// no `InputPacket.spyglass_raised`), so each is refused at join with the readable reason.
#[test]
fn main_0_2_43_and_tier3_0_3_0_clients_are_refused_cleanly() {
    assert_eq!(protocol::PROTOCOL_VERSION, 122);
    // 107 (0.3.1) too: it cannot decode a marked Plan (Tier 3 S11's v108); and 108, which reads blocks 386
    // and 387 as unknown and has no packet 83 (Tier 3 S12a's v109); and 109, which reads block 388 and power
    // device tag 18 as unknown (Tier 3 S8a's v110); and 110, which has no packet 81, PlanCopy or LookAgain
    // (Tier 3 S6b-1's v111); and 111, which has no rope edges on an input and no
    // own_body or player_ropes on a state update (Tier 3 S8g-2's v112); and 112, which reads blocks 389 to 392
    // as unknown and has no packet 85 or ItemAction::Work (Tier 3 S9's v113, built as 111); and 113, which has no
    // packet 86, ItemAction::PlanBuild or notes 42 to 45 (Tier 3 S6b-2's v114); and 114, which has no blimp
    // (EntityKind 40, ItemAction::PlaceBlimp, material 169: Tier 3 S8b's v115); and 115, whose chat lines
    // carry no room flag (Tier 3 S17's v116); and 116, whose inputs and chat lines carry no copy flag
    // (guardian copy GC-2's v117); and 117, whose lines carry no salt or tag and whose joins say nowhere they
    // came from (Tier 3 S12d's v118); and 118, which cannot decode a Plan carrying block state (v119).
    // The v119 tester builds lack either the Plan and book changes or the Hearth cues and Stop offers.
    // A v120 client lacks the irrigation cue and the fourth Work definition.
    // A v121 client cannot decode a scythe in an inventory.
    for old in [102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121] {
        assert_refused_at_join(old);
    }
}

fn assert_refused_at_join(old: u32) {
    let mut hs = start_open_server(&format!("t107-join-v{old}"), 7);
    let client = hs.attach_test_remote();
    let mut req = build_join_request_guest("OldBuild", 0);
    req.protocol_version = old;
    client.send_to_server(&protocol::serialize_packet(protocol::PacketType::JoinRequest, &req));
    hs.tick();
    let mut reason = None;
    let mut accepted = false;
    while let Some(pkt) = client.try_recv_from_server() {
        match protocol::deserialize_header(&pkt) {
            Some((protocol::PacketType::JoinReject, payload)) => {
                reason = protocol::safe_deserialize::<protocol::JoinRejectPacket>(payload).ok().map(|r| r.reason);
            }
            Some((protocol::PacketType::JoinAccept, _)) => accepted = true,
            _ => {}
        }
    }
    assert!(!accepted, "v{old}: never let in");
    assert_eq!(reason, Some(protocol::protocol_mismatch_reason(old)), "v{old}");
}

/// v103 (pt1124, 0.2.43) — a protocol-102 client cannot decode a Spyglass (tool
/// byte 13) in an item or on the avatar wire, nor the appended
/// `InputPacket.spyglass_raised`, so it is refused at join with the readable
/// reason, never let in.
#[test]
fn a_protocol_102_client_is_refused_cleanly() {
    assert_refused_at_join(102);
}
