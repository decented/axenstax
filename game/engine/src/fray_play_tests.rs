//! "Host Game" over Fray, end to end on this machine: a `HostedServer` started
//! through `start_fray_host_with`, and a joiner that reaches it by the LAN
//! beacon or by room code (over Fray's in-process relay), then goes through the
//! game's own Signet challenge, signed over the Fray connection's binding, to a
//! joined player. The guest and wrong-origin cases pin that a Fray join is
//! admitted no more loosely than a LAN QUIC join was.

use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use decented_net::relay::FakeRelayHub;
use decented_net::{host, host_with_relay, join_invite_with_relay, join_lan, join_with_relay, lan_browse, Identity, Keys};

use super::*;
use crate::hosted_server::{FrayStart, HostWorld, HostedServer};
use crate::remote_client::{build_join_request_guest, ConnectionState, RemoteClient, SignDriverFn, SignedJoin};
use crate::transport::ClientTransport;
use crate::admin::test_rig::Rig;
use crate::admin::Body;
use crate::capability::{Capability, GrantScope};
use crate::comms::Tier;
use crate::contacts::Contact;
use crate::join_rules::{HostDoors, DOOR_SHUT};

const WAIT: Duration = Duration::from_secs(20);

/// AxeNStax's Fray settings on loopback: no relays or STUN, and a private
/// beacon port per test so the tests never hear each other.
fn test_cfg() -> NetConfig {
    let mut r = [0u8; 2];
    getrandom::fill(&mut r).expect("OS RNG");
    let mut cfg = net_config(std::env::temp_dir()).lan_only();
    cfg.lan_port = 30_000 + (u16::from_le_bytes(r) % 20_000);
    cfg
}

/// A world name nothing on disk has, so the owning server generates fresh
/// terrain and writes nothing.
fn world(tag: &str) -> String {
    let mut r = [0u8; 4];
    getrandom::fill(&mut r).expect("OS RNG");
    format!("fray-b2-{tag}-{}-{:08x}", std::process::id(), u32::from_le_bytes(r))
}

/// The host's household files and book (Tier 3 S10a: the room's doors read both at each join).
/// No admin, an empty book, until a test adds to them.
struct HostHouse {
    rig: Rig,
    host: Keys,
    book: Arc<Mutex<Vec<Contact>>>,
}

impl HostHouse {
    fn new() -> HostHouse {
        let mut r = [0u8; 4];
        getrandom::fill(&mut r).expect("OS RNG");
        HostHouse {
            rig: Rig::new(&format!("fray-house-{:08x}", u32::from_le_bytes(r))),
            host: Keys::generate(),
            book: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn doors(&self) -> HostDoors {
        HostDoors::at(self.rig.paths.clone(), Some(self.host.public_key().to_bytes()), self.book.clone())
    }

    /// `keys` becomes a friend in the host's book (Kith, the host's own row).
    fn befriend(&self, keys: &Keys) {
        let row = crate::join_rules::tests::friend(keys.public_key().to_bytes(), Tier::Kith);
        self.book.lock().unwrap().push(row);
    }
}

fn start_host(
    house: &HostHouse,
    open_room: impl FnOnce(decented_net::RoomInfo) -> decented_net::HostHandle,
) -> HostedServer {
    start_host_blocking(house, Vec::new(), open_room)
}

/// A host whose player has blocked `blocked` in Signet, listening.
fn start_host_blocking(
    house: &HostHouse,
    blocked: Vec<[u8; 32]>,
    open_room: impl FnOnce(decented_net::RoomInfo) -> decented_net::HostHandle,
) -> HostedServer {
    let mut server = start_unsettled(house, blocked, open_room);
    wait_ready(&mut server);
    server
}

/// The room as `start_fray_host_with` returns it: possibly still opening.
fn start_unsettled(
    house: &HostHouse,
    blocked: Vec<[u8; 32]>,
    open_room: impl FnOnce(decented_net::RoomInfo) -> decented_net::HostHandle,
) -> HostedServer {
    let Ok(server) =
        HostedServer::start_fray_host_with(1, world("host"), 7, 4, HostWorld::Owned, blocked, house.doors(), open_room)
    else {
        panic!("the Fray room starts");
    };
    server
}

/// Poll `server`'s room start until it is `Ready`.
fn wait_ready(server: &mut HostedServer) {
    let deadline = Instant::now() + WAIT;
    loop {
        match server.poll_fray_start() {
            FrayStart::Ready => return,
            FrayStart::Pending => {}
            FrayStart::Failed(why) => panic!("the room failed to start: {why}"),
        }
        assert!(Instant::now() < deadline, "the room never reported ready");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Dial `server`'s room straight at its LAN address and token.
fn dial_lan(server: &mut HostedServer, cfg: &NetConfig) -> FrayClientTransport {
    let handle = server.fray_room().unwrap().handle();
    let addr = handle.local_addr().expect("listening");
    let token = handle.lan_token();
    let dial = std::net::SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), addr.port());
    let join = PendingJoin::over(decented_net::join_addr(cfg, &Identity::ephemeral(), dial, &token), "dial".into());
    reach_host(server, join)
}

/// Tick the server while the join finds its host; the transport once it has.
fn reach_host(server: &mut HostedServer, mut join: PendingJoin) -> FrayClientTransport {
    let deadline = Instant::now() + WAIT;
    loop {
        server.tick();
        match join.poll() {
            JoinPoll::Waiting => {}
            JoinPoll::Connected(transport) => return transport,
            JoinPoll::Failed(why) => panic!("the join failed: {why}"),
        }
        assert!(Instant::now() < deadline, "the join never reached the host");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Tick both ends until the client's join is settled (joined or refused).
fn settle(server: &mut HostedServer, client: &mut RemoteClient) {
    let deadline = Instant::now() + WAIT;
    while matches!(client.state, ConnectionState::Connecting) {
        server.tick();
        client.poll();
        assert!(Instant::now() < deadline, "the join never settled");
        thread::sleep(Duration::from_millis(5));
    }
}

/// `ConnectionState` for a failure message (it is not `Debug`).
fn state_name(state: &ConnectionState) -> String {
    match state {
        ConnectionState::Disconnected => "disconnected".into(),
        ConnectionState::Connecting => "connecting".into(),
        ConnectionState::Connected { .. } => "connected".into(),
        ConnectionState::Failed(why) => format!("failed: {why}"),
    }
}

/// Signs the challenge with `keys`, as the bunker would, over the origin the
/// client built (or over `sign_over` instead), and records that origin.
fn driver(keys: Keys, seen: Arc<Mutex<Option<String>>>, sign_over: Option<String>) -> SignDriverFn {
    Box::new(move |nonce: String, origin: String| {
        *seen.lock().unwrap() = Some(origin.clone());
        let over = sign_over.unwrap_or(origin);
        let signed = pollster::block_on(crate::signet::native_signer::build_join_auth_event(&keys, &nonce, &over))
            .map(|auth_event| SignedJoin { auth_event, credential: None, send_check: None })
            .map_err(|e| format!("{e:?}"));
        let (tx, rx) = mpsc::channel();
        tx.send(signed).unwrap();
        rx
    })
}

/// Join over `transport` with a signed challenge and check the host seated
/// the signer, having verified it over this connection's binding.
fn signed_join_is_seated(server: &mut HostedServer, transport: FrayClientTransport, keys: Keys) {
    let binding = transport.channel_binding();
    assert!(binding.is_some(), "Fray gives the joiner the app's channel binding");
    let seen = Arc::new(Mutex::new(None));
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Joiner",
        driver(keys.clone(), seen.clone(), None),
        None,
    );
    settle(server, &mut client);
    assert!(client.is_connected(), "joined: {}", state_name(&client.state));
    assert_eq!(
        seen.lock().unwrap().as_deref(),
        Some(crate::signet::join_origin(binding).as_str()),
        "the challenge is signed over the Fray connection's exporter"
    );
    let pubkey = keys.public_key().to_bytes();
    assert!(
        server.server.players.iter().any(|p| p.verified_pubkey == Some(pubkey)),
        "the host verified the joiner's key"
    );
}

#[test]
fn the_play_config_uses_the_players_relays_only() {
    let relays = vec!["wss://relay.example.org".to_string()];
    let cfg = play_config(&relays);
    assert_eq!(cfg.relays, relays);
    assert!(!cfg.relay_fallback, "never Fray's built-in relays (red line 2)");
    assert_eq!(cfg.app_tag, "axenstax");
    let stun: Vec<String> = crate::nat::stun::STUN_SERVERS.iter().map(|s| s.to_string()).collect();
    assert_eq!(cfg.stun, stun);
}

#[test]
fn the_code_is_published_lan_only_or_still_going_out() {
    let s = Duration::from_secs(1);
    assert_eq!(code_status((0, 3), s), CodeStatus::Publishing);
    assert_eq!(code_status((2, 3), s), CodeStatus::Published { up: 2, total: 3 });
    assert_eq!(code_status((0, 0), s), CodeStatus::LanOnly { tried: 0 });
    assert_eq!(code_status((0, 3), PUBLISH_GRACE), CodeStatus::LanOnly { tried: 3 });
    // A relay that comes up late still publishes it.
    assert_eq!(code_status((1, 3), PUBLISH_GRACE * 4), CodeStatus::Published { up: 1, total: 3 });
}

#[test]
fn only_server_addresses_skip_the_code_join() {
    assert!(is_server_address("ws://192.0.2.2:6767"));
    assert!(is_server_address(" wss://play.example.org/ws"));
    assert!(is_server_address("axenstax://npub1xyz"));
    assert!(!is_server_address("KMT RWX"));
    assert!(!is_server_address("192.0.2.10:7700"));
}

#[test]
fn a_room_from_the_lan_list_joins_through_the_signet_challenge() {
    let cfg = test_cfg();
    let mut server = start_host(&HostHouse::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let code = server.fray_room().expect("a Fray room").handle().code().to_string();
    let mut browser = lan_browse(&cfg);
    let deadline = Instant::now() + WAIT;
    let room = loop {
        if let Some(room) = browser.poll().into_iter().find(|r| r.code == code) {
            break room;
        }
        assert!(Instant::now() < deadline, "the room's beacon was never heard");
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(room.max_players, 5, "the host and four joiners");
    assert_eq!(room.name, ROOM_NAME, "the beacon names no world");
    let join = PendingJoin::over(join_lan(&cfg, &Identity::ephemeral(), &room), room.name.clone());
    let transport = reach_host(&mut server, join);
    signed_join_is_seated(&mut server, transport, Keys::generate());
}

#[test]
/// Tier 3 S10a changed this test: the code door seats only a friend of the host, so the joiner
/// is put in the host's book first.
fn a_room_code_joins_through_the_signet_challenge() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let house = HostHouse::new();
    let mut server = start_host(&house, |room| host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client()))));
    let code = server.fray_room().expect("a Fray room").handle().code().to_string();
    let typed = decented_net::room::display_code(&code).to_lowercase();
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    let friend = Keys::generate();
    house.befriend(&friend);
    signed_join_is_seated(&mut server, transport, friend);
}

/// A code holder learns nothing that names the world before the Signet
/// challenge: the room Fray is asked to open, and the name it sends a joiner on
/// connecting, are the neutral one, not the world's folder name.
#[test]
fn a_code_holder_is_told_no_world_name_before_the_challenge() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let announced = Arc::new(Mutex::new(None));
    let seen = announced.clone();
    let server = start_host(&HostHouse::new(), |room| {
        *seen.lock().unwrap() = Some(room.name.clone());
        host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client())))
    });
    let folder = server.server_name.clone();
    assert!(folder.starts_with("fray-b2-"), "the game still knows the world as {folder}");
    assert_eq!(announced.lock().unwrap().as_deref(), Some(ROOM_NAME));

    let mut server = server;
    let code = server.fray_room().expect("a Fray room").handle().code().to_string();
    let typed = decented_net::room::display_code(&code);
    let handle = join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client()));
    let deadline = Instant::now() + WAIT;
    let told = loop {
        server.tick();
        match handle.poll() {
            Some(ClientEvent::Connected { host_name, .. }) => break host_name,
            Some(ClientEvent::Failed { reason, .. }) => panic!("the join failed: {reason}"),
            _ => {}
        }
        assert!(Instant::now() < deadline, "the join never connected");
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(told, ROOM_NAME);
    assert!(!told.contains(&folder), "the world's name must not reach a code holder: {told}");
}

#[test]
fn a_wrong_code_fails_in_the_lobby_with_fray_s_reason() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let mut join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), "KMTRW1", Box::new(hub.client())), "KMTRW1".into());
    let deadline = Instant::now() + WAIT;
    let why = loop {
        match join.poll() {
            JoinPoll::Failed(why) => break why,
            JoinPoll::Connected(_) => panic!("a bad code cannot connect"),
            JoinPoll::Waiting => {}
        }
        assert!(Instant::now() < deadline, "a bad code never failed");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(why.starts_with("Couldn't join KMTRW1"), "{why}");
    assert!(why.contains("isn't a valid room code"), "{why}");
}

/// Decision 3: a Fray room requires sign-in, as the LAN QUIC host did.
#[test]
fn a_guest_is_refused_by_a_fray_room() {
    let cfg = test_cfg();
    let mut server = start_host(&HostHouse::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let addr = server.fray_room().unwrap().handle().local_addr().expect("listening");
    let token = server.fray_room().unwrap().handle().lan_token();
    let dial = std::net::SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), addr.port());
    let join = PendingJoin::over(decented_net::join_addr(&cfg, &Identity::ephemeral(), dial, &token), "guest".into());
    let transport = reach_host(&mut server, join);
    let mut client = RemoteClient::from_transport(Box::new(transport), build_join_request_guest("Guest", 0), None);
    settle(&mut server, &mut client);
    let ConnectionState::Failed(why) = &client.state else {
        panic!("a guest must be refused: {}", state_name(&client.state));
    };
    assert!(why.contains("sign-in"), "{why}");
}

/// The binding is load-bearing: a challenge signed over another origin (here
/// the unbound one) is refused.
#[test]
fn a_join_signed_over_another_origin_is_refused() {
    let cfg = test_cfg();
    let mut server = start_host(&HostHouse::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let addr = server.fray_room().unwrap().handle().local_addr().expect("listening");
    let token = server.fray_room().unwrap().handle().lan_token();
    let dial = std::net::SocketAddr::new(std::net::Ipv4Addr::LOCALHOST.into(), addr.port());
    let join = PendingJoin::over(decented_net::join_addr(&cfg, &Identity::ephemeral(), dial, &token), "relayed".into());
    let transport = reach_host(&mut server, join);
    let seen = Arc::new(Mutex::new(None));
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Joiner",
        driver(Keys::generate(), seen, Some(crate::signet::join_origin(None))),
        None,
    );
    settle(&mut server, &mut client);
    assert!(matches!(client.state, ConnectionState::Failed(_)), "{}", state_name(&client.state));
    assert!(
        server.server.players.iter().skip(1).all(|p| p.verified_pubkey.is_none()),
        "no joiner was verified"
    );
}

/// S3: a join signed over one connection's binding, presented on another, is
/// refused: the origin is the connection's own exporter, so a signature cannot
/// be carried from one link to the next.
#[test]
fn a_join_signed_over_another_connections_binding_is_refused() {
    let cfg = test_cfg();
    let mut server = start_host(&HostHouse::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let first = dial_lan(&mut server, &cfg);
    let first_binding = first.channel_binding();
    signed_join_is_seated(&mut server, first, Keys::generate());

    let second = dial_lan(&mut server, &cfg);
    let second_binding = second.channel_binding();
    assert!(first_binding.is_some() && second_binding.is_some());
    assert_ne!(first_binding, second_binding, "each Fray connection has its own binding");
    let replayer = Keys::generate();
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(second),
        "Replayer",
        driver(replayer.clone(), Arc::new(Mutex::new(None)), Some(crate::signet::join_origin(first_binding))),
        None,
    );
    settle(&mut server, &mut client);
    assert!(matches!(client.state, ConnectionState::Failed(_)), "{}", state_name(&client.state));
    let replayer_key = replayer.public_key().to_bytes();
    assert!(
        server.server.players.iter().all(|p| p.verified_pubkey != Some(replayer_key)),
        "the replayed join was never seated"
    );

    // The same link still admits a join signed over its own binding.
    let third = dial_lan(&mut server, &cfg);
    signed_join_is_seated(&mut server, third, Keys::generate());
}

/// M1: the player's Signet blocklist applies to Host Game as it does to the
/// online host: a blocked key that signs a valid challenge is refused, over a
/// room code or a LAN join, and an unblocked one is seated. Sign-in stays
/// required.
#[test]
fn a_blocked_key_is_refused_by_a_fray_room_and_an_unblocked_one_is_seated() {
    let blocked = Keys::generate();
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let house = HostHouse::new();
    let mut server = start_host_blocking(&house, vec![blocked.public_key().to_bytes()], |room| {
        host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client())))
    });
    let code = server.fray_room().expect("a Fray room").handle().code().to_string();
    let typed = decented_net::room::display_code(&code);

    // Over the room code.
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed.clone());
    let transport = reach_host(&mut server, join);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Blocked",
        driver(blocked.clone(), Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    let ConnectionState::Failed(why) = &client.state else {
        panic!("a blocked key must be refused: {}", state_name(&client.state));
    };
    assert!(why.contains("blocked"), "{why}");

    // Over the LAN address, with the same key.
    let transport = dial_lan(&mut server, &cfg);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Blocked",
        driver(blocked.clone(), Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    assert!(matches!(client.state, ConnectionState::Failed(_)), "{}", state_name(&client.state));
    let blocked_bytes = blocked.public_key().to_bytes();
    assert!(
        server.server.players.iter().all(|p| p.verified_pubkey != Some(blocked_bytes)),
        "the blocked key was never seated"
    );

    // A friend of the host is still seated, by code (Tier 3 S10a: the code door seats only the
    // host's book; a block wins over the book, see the start of this test).
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    let friend = Keys::generate();
    house.befriend(&friend);
    signed_join_is_seated(&mut server, transport, friend);
}

/// A block made while "Host Game" is running reaches the room through the
/// contacts-sync push, which has no online host to go through: the player is
/// removed, told why, and refused when they try to come back.
#[test]
fn a_block_during_host_game_removes_the_seated_player_and_stops_the_rejoin() {
    let cfg = test_cfg();
    let mut server = start_host(&HostHouse::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let keys = Keys::generate();
    let pubkey = keys.public_key().to_bytes();
    let transport = dial_lan(&mut server, &cfg);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Player",
        driver(keys.clone(), Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    assert!(client.is_connected(), "joined: {}", state_name(&client.state));

    let blocks = crate::contacts::SignetBlocks::Known(vec![pubkey]);
    crate::game_loop::push_book_to_hosted_world(None, Some(&mut server), &[], &blocks);
    server.tick();

    assert!(
        server.server.players.iter().all(|p| !(p.connected && p.verified_pubkey == Some(pubkey))),
        "the blocked player is out of the world"
    );

    let transport = dial_lan(&mut server, &cfg);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Player",
        driver(keys, Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    let ConnectionState::Failed(why) = &client.state else {
        panic!("a blocked key must be refused: {}", state_name(&client.state));
    };
    assert!(why.contains("blocked"), "{why}");
}

/// A Signet that can't be read has not lifted anybody's block: the room keeps
/// what it has, and the blocked player still can't come back.
#[test]
fn an_unreadable_signet_keeps_the_block_during_host_game() {
    let cfg = test_cfg();
    let mut server = start_host(&HostHouse::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let keys = Keys::generate();
    let pubkey = keys.public_key().to_bytes();
    let blocks = crate::contacts::SignetBlocks::Known(vec![pubkey]);
    crate::game_loop::push_book_to_hosted_world(None, Some(&mut server), &[], &blocks);
    server.tick();

    let unreadable = crate::contacts::SignetBlocks::Unreadable;
    crate::game_loop::push_book_to_hosted_world(None, Some(&mut server), &[], &unreadable);
    server.tick();

    let transport = dial_lan(&mut server, &cfg);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Player",
        driver(keys, Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    let ConnectionState::Failed(why) = &client.state else {
        panic!("a blocked key must stay refused: {}", state_name(&client.state));
    };
    assert!(why.contains("blocked"), "{why}");
}

/// S1: starting the room does not wait for it. It is `Pending` or `Ready`
/// straight after, and `poll_fray_start` settles it on a later frame.
#[test]
fn the_room_start_returns_at_once_and_settles_on_a_later_poll() {
    let cfg = test_cfg();
    // Time only what follows the room being opened: building the world is
    // slow in a debug build and is not the start's wait.
    let opened = Arc::new(Mutex::new(None));
    let mut server = start_unsettled(&HostHouse::new(), Vec::new(), {
        let (cfg, opened) = (cfg.clone(), opened.clone());
        move |room| {
            let handle = host(&cfg, &Identity::ephemeral(), room);
            *opened.lock().unwrap() = Some(Instant::now());
            handle
        }
    });
    let waited = opened.lock().unwrap().expect("the room was opened").elapsed();
    assert!(waited < Duration::from_secs(1), "the start waited {waited:?} for the room");
    assert!(server.fray_room().is_some(), "the room, and its code, exist at once");
    wait_ready(&mut server);
    assert_ne!(server.port, 0, "the listening port is noted once ready");
    assert_eq!(server.poll_fray_start(), FrayStart::Ready);
}

/// S1: a room that cannot start is reported by a later poll (not by the
/// start), and is closed.
#[test]
fn a_room_that_cannot_start_fails_on_a_later_poll() {
    let mut cfg = test_cfg();
    // A liveness pair Fray refuses.
    cfg.idle_timeout = Duration::from_secs(2);
    cfg.keep_alive = Duration::from_secs(3);
    let mut server = start_unsettled(&HostHouse::new(), Vec::new(), |room| host(&cfg, &Identity::ephemeral(), room));
    let deadline = Instant::now() + WAIT;
    let why = loop {
        match server.poll_fray_start() {
            FrayStart::Failed(why) => break why,
            FrayStart::Ready => panic!("a refused config cannot be ready"),
            FrayStart::Pending => {}
        }
        assert!(Instant::now() < deadline, "the failure never showed");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(why.contains("keep_alive"), "{why}");
    assert!(server.fray_room().is_none(), "the failed room is closed");
    // The server carries on with nobody able to join.
    for _ in 0..5 {
        server.tick();
    }
}

/// A Keep join by invite carries the host's proof with it: the key the signed welcome was
/// made with is the one the invite named, and the connected client can read it (a return
/// pass is believed only from that key). A code join carries it too.
#[test]
fn an_invite_and_a_code_join_both_hand_the_client_the_hosts_proven_key_and_name() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let house = HostHouse::new();
    let mut server = start_host(&house, |room| host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client()))));
    let secret = [0x5a; 32];
    let (host_key, code) = {
        let handle = server.fray_room().expect("a Fray room").handle();
        handle.add_invite(secret).expect("the room takes an invite");
        (handle.runtime_key().to_bytes(), handle.code().to_string())
    };

    let mut join = PendingJoin::over(
        join_invite_with_relay(&cfg, &Identity::ephemeral(), &secret, host_key, Box::new(hub.client())),
        crate::keeps::label(&host_key),
    );
    join.invite = true;
    let transport = reach_host(&mut server, join);
    let proven = transport.proven_host().expect("the invite join proved the host");
    assert_eq!(proven.key, host_key, "the key the invite named");
    assert_eq!(proven.name, ROOM_NAME, "the name Fray's welcome carries");
    // Tier 3 S10a: the invite door seats only a friend of the host.
    let keys = Keys::generate();
    house.befriend(&keys);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Joiner",
        driver(keys, Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    assert!(client.is_connected(), "joined: {}", state_name(&client.state));
    assert_eq!(client.proven_host(), Some(proven.clone()), "the client holds what the link proved");

    // By room code the proof is the same, so a pass can arrive after a code join.
    let typed = decented_net::room::display_code(&code);
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    assert_eq!(transport.proven_host(), Some(proven));
}

/// A Keep that turns an invite join away (a kick, before the join is seated) reads as the one
/// sentence a Keep that never answers does; every other join, and every other reason, keeps
/// its own words.
#[test]
fn a_kicked_invite_join_folds_into_the_one_unreachable_sentence() {
    let host_key = [0x5a; 32];
    let invite = PendingJoin { handle: None, label: crate::keeps::label(&host_key), invite: true, arm: crate::join_rules::Arm::Keep, generation: 0 };
    assert_eq!(invite.disconnected(DisconnectReason::Kicked), crate::keeps::UNREACHABLE);
    // Another reason on an invite join is not folded.
    assert_eq!(
        invite.disconnected(DisconnectReason::HostLeft),
        crate::lan_host::join_failure_notice("Keep 5a5a5a", "the host left")
    );
    // A code join that is kicked says so in its own words.
    let code = PendingJoin { handle: None, label: "KMT RWX".into(), invite: false, arm: crate::join_rules::Arm::RoomCode, generation: 0 };
    assert_eq!(code.disconnected(DisconnectReason::Kicked), crate::lan_host::join_failure_notice("KMT RWX", "the host turned us away"));
    assert_ne!(code.disconnected(DisconnectReason::Kicked), crate::keeps::UNREACHABLE);
}

/// A Keep that says why it let a joiner go is believed before the fold: both kinds of join show
/// its sentence, in the lobby's usual failure line.
#[test]
fn a_join_let_go_with_words_shows_the_hosts_sentence() {
    let said = "The Keep is too busy to open this world right now; try again later.";
    let invite = PendingJoin { handle: None, label: crate::keeps::label(&[0x5a; 32]), invite: true, arm: crate::join_rules::Arm::Keep, generation: 0 };
    assert_eq!(
        invite.disconnected(DisconnectReason::KickedWith(said.into())),
        crate::lan_host::join_failure_notice("Keep 5a5a5a", said)
    );
    let code = PendingJoin { handle: None, label: "KMT RWX".into(), invite: false, arm: crate::join_rules::Arm::RoomCode, generation: 0 };
    assert_eq!(
        code.disconnected(DisconnectReason::KickedWith(said.into())),
        crate::lan_host::join_failure_notice("KMT RWX", said)
    );
    assert_ne!(invite.disconnected(DisconnectReason::KickedWith(said.into())), crate::keeps::UNREACHABLE);
}

// ─── Tier 3 S10a (G3a): the room's doors ────────────────────────────────────

/// Join over `transport` signed by `keys`, and check the room turned it away with `words` and
/// never seated it.
fn refused_with(server: &mut HostedServer, transport: FrayClientTransport, keys: &Keys, words: &str) {
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Joiner",
        driver(keys.clone(), Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(server, &mut client);
    let ConnectionState::Failed(why) = &client.state else {
        panic!("the join must be refused: {}", state_name(&client.state));
    };
    assert!(why.contains(words), "{why}");
    let pk = keys.public_key().to_bytes();
    assert!(
        server.server.players.iter().all(|p| !(p.connected && p.verified_pubkey == Some(pk))),
        "the refused key was never seated"
    );
}

/// "Games on this network" on the household at `house`, asked by `me`.
fn lan_list_verdict(house: &mut HostHouse, me: Option<nostr::PublicKey>) -> Result<(), &'static str> {
    let here = crate::join_rules::Here::of(house.rig.store.household().clone(), me, Vec::new(), crate::admin::test_rig::now());
    crate::join_rules::verdict(crate::join_rules::Arm::LanRoom, &here)
}

/// Decision 16: the code door and a Fray invite door seat only a persona in the host's book (for
/// a host who is not an admin on a machine with one, approved), read at each join; a signed-in
/// stranger with the right code or the link gets nothing.
#[test]
fn a_room_code_or_link_admits_nobody_the_host_has_not_chosen() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let mut server = start_host(&house, |room| host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client()))));
    let secret = [0x3c; 32];
    let (host_key, code) = {
        let handle = server.fray_room().expect("a Fray room").handle();
        handle.add_invite(secret).expect("the room takes an invite");
        (handle.runtime_key().to_bytes(), handle.code().to_string())
    };
    let typed = decented_net::room::display_code(&code);
    let by_code = |server: &mut HostedServer| {
        let join = join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client()));
        reach_host(server, PendingJoin::over(join, typed.clone()))
    };
    let by_link = |server: &mut HostedServer| {
        let join = join_invite_with_relay(&cfg, &Identity::ephemeral(), &secret, host_key, Box::new(hub.client()));
        let mut join = PendingJoin::over(join, "link".into());
        join.invite = true;
        reach_host(server, join)
    };

    for transport in [by_code(&mut server), by_link(&mut server)] {
        refused_with(&mut server, transport, &Keys::generate(), DOOR_SHUT);
    }
    for transport in [by_code(&mut server), by_link(&mut server)] {
        let friend = Keys::generate();
        house.befriend(&friend);
        signed_join_is_seated(&mut server, transport, friend);
    }

    // The host is now a child on an administered machine: a friend counts once an admin has said
    // yes to them for this host, and the room reads that at the next join, not at its start.
    let admin = Keys::generate();
    house.rig.claim(&admin).unwrap();
    house.rig.add(&admin, Body::Approve { subject: house.host.public_key(), contact: None }).unwrap();
    let friend = Keys::generate();
    house.befriend(&friend);
    let transport = by_code(&mut server);
    refused_with(&mut server, transport, &friend, DOOR_SHUT);
    let contact = Some(friend.public_key());
    house.rig.add(&admin, Body::Approve { subject: house.host.public_key(), contact }).unwrap();
    let transport = by_code(&mut server);
    signed_join_is_seated(&mut server, transport, friend);
}

/// Decision 16, both doors: on a machine with an admin and no `LanPlay` line the room's LAN door
/// seats nobody (a friend of the host included) and "Games on this network" is refused; once the
/// admin turns the line on, both open at the next join.
#[test]
fn lan_play_is_off_on_an_administered_machine_until_its_line_is_on() {
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let admin = Keys::generate();
    house.rig.claim(&admin).unwrap();
    let mut server = start_host(&house, |room| host(&cfg, &Identity::ephemeral(), room));
    assert_eq!(lan_list_verdict(&mut house, Some(admin.public_key())), Err(crate::join_rules::NEEDS_TURN_ON));
    assert_eq!(lan_list_verdict(&mut house, None), Err(crate::join_rules::NEEDS_TURN_ON));
    let friend = Keys::generate();
    house.befriend(&friend);
    let transport = dial_lan(&mut server, &cfg);
    refused_with(&mut server, transport, &friend, DOOR_SHUT);

    house.rig.grant(&admin, None, Capability::LanPlay, GrantScope::Standing).unwrap();
    assert_eq!(lan_list_verdict(&mut house, Some(admin.public_key())), Ok(()));
    assert_eq!(lan_list_verdict(&mut house, None), Ok(()), "a line for the whole machine");
    let transport = dial_lan(&mut server, &cfg);
    signed_join_is_seated(&mut server, transport, friend);
}

/// Decision 16: with no admin the LAN door and "Games on this network" are as before S10: any
/// signed-in player, contact or not.
#[test]
fn a_machine_with_no_admin_plays_on_the_local_network_as_before() {
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let mut server = start_host(&house, |room| host(&cfg, &Identity::ephemeral(), room));
    assert_eq!(lan_list_verdict(&mut house, Some(Keys::generate().public_key())), Ok(()));
    assert_eq!(lan_list_verdict(&mut house, None), Ok(()));
    let transport = dial_lan(&mut server, &cfg);
    signed_join_is_seated(&mut server, transport, Keys::generate());
}

/// Decision 5 and 16: where `LanPlay` is on, two children who are not each other's contacts
/// play on the local network (sign-in, not a contact), while the same joiner by room code is
/// still refused: the LAN is the one door that does not ask the book.
#[test]
fn two_signed_in_non_contacts_play_on_an_allowed_lan() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let admin = Keys::generate();
    house.rig.claim(&admin).unwrap();
    house.rig.add(&admin, Body::Approve { subject: house.host.public_key(), contact: None }).unwrap();
    let joiner = Keys::generate();
    house.rig.add(&admin, Body::Approve { subject: joiner.public_key(), contact: None }).unwrap();
    house.rig.grant(&admin, None, Capability::LanPlay, GrantScope::Standing).unwrap();
    let mut server = start_host(&house, |room| host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client()))));

    assert_eq!(lan_list_verdict(&mut house, Some(joiner.public_key())), Ok(()), "the joiner's side, an empty book");
    let typed = decented_net::room::display_code(server.fray_room().expect("a Fray room").handle().code());
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    refused_with(&mut server, transport, &joiner, DOOR_SHUT);
    let transport = dial_lan(&mut server, &cfg);
    signed_join_is_seated(&mut server, transport, joiner);
}

/// Tier 3 S10a (G3b-1, D-G2b-5): an admin turns "host for others" off while a friend is in the
/// host's world. At the household watch's next tick the world closes to joiners: the friend is
/// released, a book push in the same breath does not reopen it, and the friend's rejoin is
/// refused. The close is said once.
#[test]
fn a_revoke_while_hosting_closes_the_door_and_drops_joiners() {
    use crate::capability::Limit;
    use crate::game_loop::close_hosting_if_refused;
    use crate::join_rules::{Here, HOSTING_ENDED};
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    // The host is this machine's admin, so its own book needs nobody's yes at the code door.
    let host_keys = house.host.clone();
    house.rig.claim(&host_keys).unwrap();
    let mut server = start_host(&house, |room| {
        host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client())))
    });
    let code = server.fray_room().expect("a Fray room").handle().code().to_string();
    let typed = decented_net::room::display_code(&code);
    let friend = Keys::generate();
    let friend_pk = friend.public_key().to_bytes();
    house.befriend(&friend);
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed.clone());
    let transport = reach_host(&mut server, join);
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Friend",
        driver(friend.clone(), Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut client);
    assert!(client.is_connected(), "joined: {}", state_name(&client.state));
    let here = |house: &mut HostHouse| {
        let book = house.book.lock().unwrap().clone();
        Here::of(house.rig.store.household().clone(), Some(house.host.public_key()), book, crate::admin::test_rig::now())
    };

    assert_eq!(close_hosting_if_refused(&here(&mut house), false, false, Some(&mut server)), None, "nothing changed");
    // Control: with nothing closed, the friend stays in the world for a while. (This rig's client
    // never applies its personal state, so the host lets it go of its own accord after a few
    // seconds; the close must release it at once, by the closed door, well before that.)
    let wait = Instant::now() + Duration::from_secs(1);
    while Instant::now() < wait {
        server.tick();
        client.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(client.is_connected(), "still in: {}", state_name(&client.state));
    assert!(server.server.players.iter().any(|p| p.connected && p.verified_pubkey == Some(friend_pk)));
    let off = [Limit::HostForOthers].into_iter().collect();
    house.rig.add(&host_keys, Body::Limits { subject: None, off, guests: None }).unwrap();
    assert_eq!(close_hosting_if_refused(&here(&mut house), false, false, Some(&mut server)), Some(HOSTING_ENDED));
    server.tick();
    let deadline = Instant::now() + Duration::from_secs(1);
    while client.is_connected() && Instant::now() < deadline {
        server.tick();
        client.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        server.server.players.iter().all(|p| !(p.connected && p.verified_pubkey == Some(friend_pk))),
        "the friend is out of the world"
    );
    let ConnectionState::Failed(why) = &client.state else {
        panic!("the friend's client was let go: {}", state_name(&client.state));
    };
    assert!(why.contains(crate::join_rules::WORLD_CLOSED), "released by the closed world, with its own line: {why}");

    // The contacts sync pushes the book again: still closed.
    crate::game_loop::push_book_to_hosted_world(None, Some(&mut server), &[], &crate::contacts::SignetBlocks::Known(Vec::new()));
    server.tick();
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    let mut again = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Friend",
        driver(friend, Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(&mut server, &mut again);
    assert!(matches!(again.state, ConnectionState::Failed(_)), "the rejoin is refused: {}", state_name(&again.state));
    assert!(server.server.players.iter().all(|p| !(p.connected && p.verified_pubkey == Some(friend_pk))));
    assert_eq!(close_hosting_if_refused(&here(&mut house), false, false, Some(&mut server)), None, "said once");
}

/// Join over `transport` signed as `keys`, and keep the client (seated).
fn seat(server: &mut HostedServer, transport: FrayClientTransport, keys: &Keys) -> RemoteClient {
    let mut client = RemoteClient::connect_authed_on_transport(
        Box::new(transport),
        "Visitor",
        driver(keys.clone(), Arc::new(Mutex::new(None)), None),
        None,
    );
    settle(server, &mut client);
    assert!(client.is_connected(), "seated: {}", state_name(&client.state));
    client
}

/// Whether `keys` is seated in `server` now.
fn seated(server: &HostedServer, keys: &Keys) -> bool {
    let pk = keys.public_key().to_bytes();
    server.server.players.iter().any(|p| p.connected && p.verified_pubkey == Some(pk))
}

/// `client` was let go with the doors' one sentence (within a second: well before this rig's
/// client would be let go of its own accord).
fn let_go_by_the_door(server: &mut HostedServer, client: &mut RemoteClient) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while client.is_connected() && Instant::now() < deadline {
        server.tick();
        client.poll();
        thread::sleep(Duration::from_millis(5));
    }
    let ConnectionState::Failed(why) = &client.state else {
        panic!("the visitor's client was let go: {}", state_name(&client.state));
    };
    assert!(why.contains(DOOR_SHUT), "released by the door, with its line: {why}");
}

/// Review fix D-R6, the code door: an admin withdraws their yes to the host's friend while the
/// friend is already in the world. At the next household change the friend is asked again, by the
/// door they came in by, and let go; an unrelated change lets them stay.
#[test]
fn withdrawing_a_friends_approval_lets_a_seated_code_visitor_go() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let admin = Keys::generate();
    house.rig.claim(&admin).unwrap();
    let host_pk = house.host.public_key();
    house.rig.add(&admin, Body::Approve { subject: host_pk, contact: None }).unwrap();
    let friend = Keys::generate();
    house.befriend(&friend);
    let yes = house.rig.signed(&admin, Body::Approve { subject: host_pk, contact: Some(friend.public_key()) });
    let yes_id = yes.id;
    house.rig.store.add_record(yes).unwrap();
    let mut server = start_host(&house, |room| host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client()))));
    let typed = decented_net::room::display_code(server.fray_room().expect("a Fray room").handle().code());
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    let mut client = seat(&mut server, transport, &friend);

    // Control: a yes to somebody else changes nothing for the friend.
    house.rig.add(&admin, Body::Approve { subject: host_pk, contact: Some(Keys::generate().public_key()) }).unwrap();
    server.recheck_seated();
    assert!(seated(&server, &friend), "an unrelated change: the friend stays");

    house.rig.add(&admin, Body::Revoke { record: yes_id }).unwrap();
    server.recheck_seated();
    assert!(!seated(&server, &friend), "the friend is out of the world at once");
    let_go_by_the_door(&mut server, &mut client);
}

/// R3 (from R2b): a Signet contacts sync takes the friend out of the host's book while they are
/// seated by the code door. The push to the hosted world leaves the lists as they were, so only the
/// recheck at the push reaches them: they are let go by the door; a push that keeps them lets them
/// stay.
#[test]
fn a_contacts_sync_that_removes_a_friend_lets_a_seated_code_visitor_go() {
    let hub = FakeRelayHub::new();
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let admin = Keys::generate();
    house.rig.claim(&admin).unwrap();
    let host_pk = house.host.public_key();
    house.rig.add(&admin, Body::Approve { subject: host_pk, contact: None }).unwrap();
    let friend = Keys::generate();
    house.befriend(&friend);
    house.rig.add(&admin, Body::Approve { subject: host_pk, contact: Some(friend.public_key()) }).unwrap();
    let mut server = start_host(&house, |room| host_with_relay(&cfg, &Identity::ephemeral(), room, Some(Box::new(hub.client()))));
    let typed = decented_net::room::display_code(server.fray_room().expect("a Fray room").handle().code());
    let join = PendingJoin::over(join_with_relay(&cfg, &Identity::ephemeral(), &typed, Box::new(hub.client())), typed);
    let transport = reach_host(&mut server, join);
    let mut client = seat(&mut server, transport, &friend);
    let nobody_blocked = crate::contacts::SignetBlocks::Known(Vec::new());

    // Control: a sync that leaves the book as it was lets the friend stay.
    crate::game_loop::push_book_to_hosted_world(None, Some(&mut server), &[], &nobody_blocked);
    assert!(seated(&server, &friend), "an unchanged book: the friend stays");

    // The sync removes them from the book the door reads.
    house.book.lock().unwrap().clear();
    crate::game_loop::push_book_to_hosted_world(None, Some(&mut server), &[], &nobody_blocked);
    assert!(!seated(&server, &friend), "the friend is out of the world at once");
    let_go_by_the_door(&mut server, &mut client);
}

/// Review fix D-R6, the LAN door: an admin turns `LanPlay` off while a signed-in player who came in
/// over the LAN is in the world. At the next household change they are let go; an unrelated change
/// lets them stay.
#[test]
fn turning_lan_play_off_lets_a_seated_lan_visitor_go() {
    let cfg = test_cfg();
    let mut house = HostHouse::new();
    let admin = Keys::generate();
    house.rig.claim(&admin).unwrap();
    let line = house.rig.signed(
        &admin,
        Body::Grant { subject: None, capability: Capability::LanPlay, scope: GrantScope::Standing, expires: None },
    );
    let line_id = line.id;
    house.rig.store.add_record(line).unwrap();
    let mut server = start_host(&house, |room| host(&cfg, &Identity::ephemeral(), room));
    let neighbour = Keys::generate();
    let transport = dial_lan(&mut server, &cfg);
    let mut client = seat(&mut server, transport, &neighbour);

    // Control: a yes to somebody changes nothing at the LAN door.
    house.rig.add(&admin, Body::Approve { subject: Keys::generate().public_key(), contact: None }).unwrap();
    server.recheck_seated();
    assert!(seated(&server, &neighbour), "an unrelated change: the LAN visitor stays");

    house.rig.add(&admin, Body::Revoke { record: line_id }).unwrap();
    server.recheck_seated();
    assert!(!seated(&server, &neighbour), "the LAN visitor is out of the world at once");
    let_go_by_the_door(&mut server, &mut client);
}
