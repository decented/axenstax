//! Tier 3 S12a step J3b-2 — the Gate through the real GameState: the arch window, the ride out of the
//! player's own world (a cart rolled over the run-up by the real tick, the trigger taken at the frame
//! boundary, the saving leave, the Transit), the Travelling screen with its reason and Go back, and the way
//! home from a far host's arch (packet 84 from a real lending `HostedServer`).
//!
//! Stood in for (tests never reach the network): the preparation worker's router and STUN asks
//! (`GameState::test_prep`), the rendezvous relay (`test_relay`: an in-memory hub, with nobody answering for
//! the offline host), the rendezvous answer and the QUIC race (`OnlineJoin::answered_for_test`, a channel
//! transport bound to the far server), and the bunker (`test_join_keys`: the rider's local key, through the
//! real seat and send checks). Everything else is the game's own: the departure check, `leave_world`,
//! `start_online_prep`, `start_online_join`, `poll_online`'s Ready landing, `crossing_at_ready`,
//! `restore_signer`, the signed handshake, the far host's D6 check and D7 arrival, packet 84, `ride_home`
//! and the lobby's own reopen. The owner's two-host test covers what is stood in for.
//!
//! Process-wide state (the signed-in owner, the household files): run one at a time (`--test-threads=1`).
use super::*;
use crate::comms::Tier;
use crate::gate_travel::{self, Crossing};
use crate::gate_travel_ui::{self as ui, ArchPress};
use crate::gates::{self, Cell};
use crate::test_integration::gate_join::{build_arch, contact, known, persona_of, push, set_line, start_lent, OTHER, RIDER};
use nostr::Keys;
use std::time::{Duration, Instant};

#[path = "gate_custody.rs"]
mod custody;
#[path = "gate_station.rs"]
mod station;

/// The joiner's end of a channel that reports the connection's channel binding, as a QUIC connection does
/// (the join is signed over it).
pub(super) struct BoundClient {
    pub(super) inner: crate::transport::ChannelClientTransport,
    pub(super) binding: [u8; 32],
}

impl crate::transport::ClientTransport for BoundClient {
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

pub(super) fn rider_keys() -> Keys {
    Keys::new(nostr::SecretKey::from_slice(&RIDER).unwrap())
}

pub(super) fn clear_household() {
    let profile = crate::data_dir::profile_dir();
    for f in ["admin.json", "grants.json", "admin_session.json", "household.lock", "claim_question_asked"] {
        let _ = std::fs::remove_file(profile.join(f));
    }
}

/// Sign the rider in as a QR pairing leaves it (a play session on disk, the owner bound to it), and attest
/// this install's runtime key with the rider's persona, so a preparation needs no phone.
pub(super) fn sign_in_and_attest(keys: &Keys) {
    use crate::signet::native_signer as ns;
    let session = signet_nip46_client::PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
        scope: Some(ns::play_scope()),
    };
    ns::save_owned_session_to(&ns::session_path(), &session, &keys.public_key().to_hex()).expect("write the session");
    ns::bind_owner_for_test(&keys.public_key().to_hex());
    let runtime = crate::runtime_identity::load_or_mint_runtime(&crate::runtime_identity::runtime_key_path()).unwrap();
    let attestation = pollster::block_on(crate::runtime_identity::mint_player_attestation(
        keys,
        &runtime.public_key(),
        nostr::Timestamp::now(),
        1,
    ))
    .expect("an attestation");
    crate::runtime_identity::store_attestation(&crate::runtime_identity::attestation_path(), &attestation).unwrap();
}

pub(super) fn finish() {
    crate::native_signin::reset();
    crate::signet::native_signer::clear_owner();
    let _ = std::fs::remove_file(crate::signet::native_signer::session_path());
    let _ = std::fs::remove_file(crate::runtime_identity::attestation_path());
    clear_household();
}

/// The rider at home: their own world, signed in and attested, the far host a Kin contact with a runtime
/// key (pet name "a pet name"), an arch laid out above them, its line set through the arch window's press.
pub(super) struct Home {
    pub(super) hg: HeadlessGame,
    pub(super) keystone: Cell,
    pub(super) home: String,
    _worlds: crate::save::WorldsRootGuard,
}

pub(super) fn at_home(tag: &str) -> Home {
    let worlds = crate::save::WorldsRootGuard::new(tag);
    in_home(worlds, format!("gate-home-{tag}"))
}

fn in_home(worlds: crate::save::WorldsRootGuard, home: String) -> Home {
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&home);
    let keys = rider_keys();
    sign_in_and_attest(&keys);
    let mirror = crate::contacts::current_mirror_path().expect("a signed-in persona has a contacts mirror");
    std::fs::create_dir_all(mirror.parent().unwrap()).unwrap();
    crate::contacts::save_mirror(&mirror, &[contact(OTHER, Tier::Kin)]).expect("write the mirror");
    let at = hg.state.players[0].player.pos;
    let buffer = (at.x as i32 + 3, at.y as i32 + 30, at.z as i32);
    let keystone = build_arch(&mut hg.state.world, buffer);
    hg.state.press_arch(0, keystone, Some(ArchPress::Set(persona_of(OTHER))));
    assert_eq!(hg.state.world.gates.line_at(keystone).map(|l| l.destination), Some(persona_of(OTHER)), "the line is set");
    assert!(hg.state.host_lamp(keystone).is_ok(), "the lamp is green: {:?}", hg.state.host_lamp(keystone).err());
    Home { hg, keystone, home, _worlds: worlds }
}

/// The far host: a lending `HostedServer` whose own seat is the far host's persona (OTHER), with the rider
/// a Kin contact in its book and an arch at (30, 120, -13) whose line names the rider. Returns the keystone.
///
/// The seat is stamped by hand: `HostedServer::start_host` stamps local seat 0 with this process's signed-in
/// owner, and in this one process that is the rider (signed in at home), whereas on the far host's own
/// machine it is the far host. Left as the rider, the far host's own seat holds the rider's persona too.
pub(super) fn far_host(name: &str) -> (crate::hosted_server::HostedServer, crate::sim_lend::OwnedSimParts, Cell) {
    let (mut hs, mut host) = start_lent(name);
    hs.server.players[0].verified_pubkey = Some(persona_of(OTHER));
    let book = [contact(RIDER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, (30, 120, -13));
    set_line(&mut host.world, keystone, RIDER, &book);
    (hs, host, keystone)
}

/// The far server's seat for the joined rider: the one server-simulated body in the world holding the rider's
/// persona (never the far host's own local seat, nor a seat the rider has left).
fn joined_seat(hs: &crate::hosted_server::HostedServer) -> usize {
    let rider = persona_of(RIDER);
    let seats: Vec<usize> = (0..hs.server.players.len())
        .filter(|&i| {
            let p = &hs.server.players[i];
            p.server_simulated && p.is_in_world() && p.verified_pubkey == Some(rider)
        })
        .collect();
    assert_eq!(seats.len(), 1, "the far host seated the rider once: {seats:?}");
    assert_ne!(hs.server.players[0].verified_pubkey, Some(rider), "the far host's own seat is not the rider's");
    seats[0]
}

/// The crossing's whole outward leg, by the real GameState: the home run-up ridden, the saving leave, the
/// contact join as a Gate crossing answered over a channel bound with `binding`, and the arrival under the far
/// arch (client from its JoinAccept, and the far server's body). Returns the far server's seat for the rider.
fn cross_to_far(
    h: &mut Home,
    hub: &crate::rendezvous::relay_client::FakeRelayHub,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    far_keystone: Cell,
    binding: u8,
) -> usize {
    ride_out(h, hub);
    arrive_far(h, hs, host, far_keystone, binding)
}

/// The outward leg after the ride: the call answered over a channel bound with `binding`, and the arrival
/// under the far arch (client from its JoinAccept, and the far server's body). Returns the far server's seat.
fn arrive_far(
    h: &mut Home,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    far_keystone: Cell,
    binding: u8,
) -> usize {
    let slot = arrive_at(h, hs, host, far_keystone, binding, ("Far world", OTHER));
    assert!(h.hg.state.transit.is_some(), "the Transit waits for the way home");
    slot
}

/// The landing of any Gate crossing at the far host `hs` (named `far`: its world's name and its persona's
/// secret): the call answered over a channel bound with `binding`, and the arrival in the cart on the run-up of
/// the arch at `far_keystone` (client from its JoinAccept, and the far server's body). Returns the far seat.
fn arrive_at(
    h: &mut Home,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    far_keystone: Cell,
    binding: u8,
    far: (&str, [u8; 32]),
) -> usize {
    let far_buffer = gates::buffer_of(far_keystone);
    until(h, None, "the call goes out", |s| s.online_join.is_some());
    h.hg.state.test_join_keys = Some(rider_keys());
    let transport = BoundClient { inner: hs.attach_test_remote_with_binding(Some([binding; 32])), binding: [binding; 32] };
    let (join, _) = h.hg.state.online_join.as_mut().unwrap();
    assert!(join.via_gate(), "the call is a Gate crossing");
    join.answered_for_test(far.0, persona_of(far.1), Box::new(transport));
    until(h, Some((&mut *hs, &mut *host)), "the rider arrives in the far world", |s| {
        matches!(s.mode, GameMode::Playing)
            && s.remote_client.as_ref().is_some_and(|c| matches!(c.state, crate::remote_client::ConnectionState::Connected { .. }))
    });
    let slot = joined_seat(hs);
    // S12c (spec B §5.4) — the client starts where its JoinAccept put it, and the far server's body with it:
    // seated in a fresh cart two cells out on the far arch's run-up, which only a via_gate join admitted by the
    // line is given (D6, D7).
    let two_out = (far_buffer.0, far_buffer.1, far_buffer.2 - 2);
    let near = |p: glam::Vec3| (p.x.floor() as i32, p.z.floor() as i32) == (two_out.0, two_out.2) && (p.y - two_out.1 as f32).abs() < 1.5;
    let at = h.hg.state.players[0].player.pos;
    assert!(
        near(at),
        "in the arrival cart: a via_gate join, admitted by the line (D6, D7); at {at:?}, layout {} line {:?} spawn {:?}",
        gates::layout_valid(&host.world, far_keystone),
        gates::working_arch(&host.world).map(|(c, _)| c),
        hs.server.players[slot].spawn_pos,
    );
    let body = hs.server.players[slot].player.pos;
    // The far server ticked on while the client loaded, so its body has rolled on out along the run-up.
    let rolled_out = body.x.floor() as i32 == two_out.0 && body.z <= two_out.2 as f32 + 1.0 && (body.y - two_out.1 as f32).abs() < 1.5;
    assert!(rolled_out && hs.server.players[slot].riding.is_some(), "and the far server's body is seated, rolling out: {body:?}");
    for _ in 0..10 {
        host.lend_tick(hs);
        h.hg.state.harness_frame();
    }
    assert!(h.hg.state.crossing.is_none(), "the crossing arrived: no Travelling screen");
    slot
}

/// The way home: a cart left at the far run-up's start carries the rider's far seat through the far arch,
/// the far server tells the client (packet 84), and the world left is reopened locally, the Transit spent.
/// The far server then sees the rider gone.
fn ride_home_from_far(
    h: &mut Home,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    far_keystone: Cell,
    slot: usize,
) {
    send_far_cart(hs, host, far_keystone, slot);
    until(h, Some((&mut *hs, &mut *host)), "the way home reopens the world left", |s| {
        matches!(s.mode, GameMode::Playing) && s.remote_client.is_none() && s.world_name.starts_with("gate-home-")
    });
    reopened_home_locally(h, "the way home");
    for _ in 0..200 {
        if hs.remote_connections() == 0 {
            break;
        }
        host.lend_tick(hs);
    }
    assert_eq!(hs.remote_connections(), 0, "the far host saw the rider leave");
}

/// Seat the rider's far seat on a cart at the far run-up's first cell and send it towards the far arch.
fn send_far_cart(
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    far_keystone: Cell,
    slot: usize,
) -> hecs::Entity {
    let sp = &mut hs.server.players[slot];
    // S12c — off the arrival cart first (it rolled out of the arch with the rider in it, and holds them by the
    // lamp until a hop off).
    if let Some(arrived) = sp.riding.take() {
        crate::riding::unmount(&mut host.ecs, arrived, &mut sp.ride);
    }
    let id = send_cart(&mut host.ecs, &mut host.world, &mut sp.ride, far_keystone);
    sp.riding = Some(id);
    id
}

/// Seat the host's seat on a cart at the first run-up cell and send it towards the arch, in `world`/`ecs`.
fn send_cart(ecs: &mut hecs::World, world: &mut crate::world::World, ride: &mut crate::riding::RideState, keystone: Cell) -> hecs::Entity {
    let b = gates::buffer_of(keystone);
    let start = (b.0, b.1, b.2 - 16);
    // S12e — the cart parked at the run-up's start (an arrival cart rolls out there) is the one ridden; a fresh
    // cart only when none stands there (the game never stacks two carts on a cell).
    let parked = ecs
        .query::<(&crate::cart::CartData, Option<&crate::entity::Ridden>)>()
        .iter()
        .find(|(_, (c, r))| c.cell == start && c.speed <= 0.0 && r.is_none())
        .map(|(e, _)| e);
    let id = parked.unwrap_or_else(|| crate::cart::spawn_cart(ecs, start));
    assert_eq!(crate::cart::dispatch_cart(ecs, world, start, glam::Vec3::Z), Some(id), "the cart is sent");
    crate::riding::mount(ecs, id, ride);
    id
}

/// Ride the home arch's run-up by the real tick, with the network edges stood in for, until the trigger is
/// taken at a frame boundary (the ride out).
fn ride_out(h: &mut Home, hub: &crate::rendezvous::relay_client::FakeRelayHub) {
    let s = &mut h.hg.state;
    // Rail polish — off the arrival cart first (it holds its rider by the lamp until a hop off).
    if let Some(arrived) = s.players[0].riding.take() {
        crate::riding::unmount(&mut s.ecs, arrived, &mut s.players[0].ride);
    }
    let id = send_cart(&mut s.ecs, &mut s.world, &mut s.players[0].ride, h.keystone);
    s.players[0].riding = Some(id);
    s.test_prep = Some(Ok(finished_prep()));
    s.test_relay = Some(Box::new(hub.client()));
    for _ in 0..400 {
        // A plain local world rolls its carts in the client's tick; a lending host's server rolls them in
        // its lent tick (`SimEvent::GateEntered`): the tick as the main loop runs it in this session.
        let _ = h.hg.logical_ticks(1);
        if h.hg.state.gate_trigger.is_some() {
            break;
        }
    }
    assert!(h.hg.state.gate_trigger.is_some(), "the ride over the run-up triggers the line");
    h.hg.frames(1);
}

/// What an online preparation's worker hands back: a loopback socket and nothing else.
pub(super) fn finished_prep() -> crate::online_prep::OnlinePrep {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("a loopback socket");
    let punch_socket = socket.try_clone().expect("its clone");
    crate::online_prep::OnlinePrep { socket, punch_socket, candidates: Vec::new(), mapping: None, continuation: None, attestation: None }
}

fn texts(state: &crate::GameState) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    state.renderer.egui.last_shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

/// Draw frames until every line in `want` is painted; the last frame's text.
pub(super) fn painted_until(state: &mut crate::GameState, want: &[&str]) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..60 {
        state.harness_frame();
        seen = texts(state).into_iter().map(|(t, _)| t).collect();
        if want.iter().all(|w| seen.iter().any(|t| t.contains(w))) {
            break;
        }
    }
    seen
}

fn click(state: &mut crate::GameState, label: &str) {
    let at = texts(state)
        .into_iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{label:?} is painted: {:?}", texts(state)));
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::default() };
    state.renderer.egui.headless_events.extend([egui::Event::PointerMoved(at), button(true)]);
    state.harness_frame();
    state.renderer.egui.headless_events.push(button(false));
    state.harness_frame();
}

/// S11b G3b (session call on G2's question) — how long a Gate crossing's harness loop waits: bounded, and past
/// the test build's personal-state deadline (`personal_inbox::TEST_PERSONAL_DEADLINE`, 150 s), so under load the
/// crossing's own deadlines, not the harness's, decide. Was 90 s.
pub(super) const CROSSING_DEADLINE: Duration = Duration::from_secs(240);

/// Frames (and, once in a world, ticks and input) until `done`, or [`CROSSING_DEADLINE`].
fn until(h: &mut Home, mut far: Option<(&mut crate::hosted_server::HostedServer, &mut crate::sim_lend::OwnedSimParts)>, why: &str, done: impl Fn(&crate::GameState) -> bool) {
    let deadline = Instant::now() + CROSSING_DEADLINE;
    while !done(&h.hg.state) {
        step(h, far.as_mut().map(|(hs, host)| (&mut **hs, &mut **host)));
        if Instant::now() >= deadline {
            let s = &h.hg.state;
            let notice = match &s.mode { GameMode::Menu(m) => m.notice.clone(), _ => None };
            let remote = s.remote_client.as_ref().map(|c| match &c.state {
                crate::remote_client::ConnectionState::Failed(w) => format!("failed: {w}"),
                crate::remote_client::ConnectionState::Connecting => "connecting".into(),
                crate::remote_client::ConnectionState::Connected { .. } => "connected".into(),
                crate::remote_client::ConnectionState::Disconnected => "disconnected".into(),
            });
            panic!(
                "{why}: never happened (mode {:?}; crossing {:?}; toast {:?}; notice {notice:?}; remote {remote:?}; join {}; prep {}; pending {:?})",
                std::mem::discriminant(&s.mode), s.crossing, s.toast.as_ref().map(|t| &t.0), s.online_join.is_some(), s.online_prep.is_some(), s.pending_online_world
            );
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// One step of both machines: the far host's lent tick, the client's frame and, once joined, its tick and
/// input.
pub(super) fn step(h: &mut Home, far: Option<(&mut crate::hosted_server::HostedServer, &mut crate::sim_lend::OwnedSimParts)>) {
    if let Some((hs, host)) = far {
        host.lend_tick(hs);
    }
    h.hg.state.harness_frame();
    if matches!(h.hg.state.mode, GameMode::Playing) && h.hg.state.remote_client.is_some() {
        h.hg.ticks(1);
        h.hg.state.network_send_input();
    }
}

fn reopened_home_locally(h: &Home, why: &str) {
    let s = &h.hg.state;
    assert!(matches!(s.mode, GameMode::Playing), "{why}: playing");
    assert_eq!(s.world_name, h.home, "{why}: in the world left");
    assert!(s.remote_client.is_none(), "{why}: joined to nobody");
    assert!(s.hosted_server.is_none() && s.online_host.is_none(), "{why}: no listener, no invite (O-3 reversed)");
    assert!(s.transit.is_none() && s.crossing.is_none(), "{why}: the Transit is spent");
    assert_eq!(s.world.gates.line_at(h.keystone).map(|l| l.destination), Some(persona_of(OTHER)), "{why}: the home line is kept");
    // S12c (spec B §5.3) — the rider comes out of the home arch in a cart two cells out, rolling away.
    let cart = s.players[0].riding.unwrap_or_else(|| panic!("{why}: seated in a cart at the home arch"));
    let data = (*s.ecs.get::<&crate::cart::CartData>(cart).expect("a cart")).clone();
    let b = gates::buffer_of(h.keystone);
    assert!(data.cell.0 == b.0 && data.cell.1 == b.1 && data.cell.2 <= b.2 - 2, "{why}: on the run-up: {:?}", data.cell);
    assert!(data.speed > 0.0, "{why}: rolling");
    let lines = crate::home_lines::current_path().map(|p| crate::home_lines::home_at(&p, &persona_of(OTHER)));
    assert_eq!(lines, Some(None), "{why}: the home line on disk is spent");
}

/// D9, R-J3b1-4 — an eligible departure to a host who never answers: the cart rolled over the run-up, the
/// world saved and left, the Travelling screen while the call is out, then the world list with "The line
/// closed. Your world is saved." and the reason, on the Travelling screen (the lobby draws no toast), and
/// Go back reopens the world left, locally.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_an_eligible_departure_to_an_offline_host_lands_in_the_list_with_a_way_back() {
    let mut h = at_home("gate-offline");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    ride_out(&mut h, &hub);
    {
        let s = &h.hg.state;
        assert!(matches!(s.mode, GameMode::Menu(_)), "the world was left");
        assert!(crate::save::world_exists(&h.home), "and saved");
        assert_eq!(s.transit.as_ref().and_then(|t| t.home_world.as_deref()), Some(h.home.as_str()), "the Transit names the world left");
        assert!(matches!(s.crossing, Some(Crossing::Underway { .. })), "under way");
    }
    let seen = painted_until(&mut h.hg.state, &[ui::TRAVELLING, "Riding the line to a pet name."]);
    assert!(seen.iter().any(|t| t == ui::TRAVELLING), "the Travelling screen: {seen:?}");
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    assert!(h.hg.state.online_join.as_ref().unwrap().0.via_gate(), "the call is a Gate crossing");
    // Nobody answers on the hub: the answer's deadline, passed.
    h.hg.state.online_join.as_mut().unwrap().1 = Instant::now() - crate::online_join::ANSWER_TIMEOUT - Duration::from_secs(1);
    until(&mut h, None, "the crossing closes", |s| matches!(s.crossing, Some(Crossing::Closed { .. })));
    let Some(Crossing::Closed { why: Some(why) }) = h.hg.state.crossing.clone() else {
        panic!("closed with a reason: {:?}", h.hg.state.crossing)
    };
    let seen = painted_until(&mut h.hg.state, &[gate_travel::LINE_CLOSED, &why, ui::GO_BACK]);
    for want in [gate_travel::LINE_CLOSED, why.as_str(), ui::GO_BACK, ui::CLOSE] {
        assert!(seen.iter().any(|t| t.contains(want)), "the Travelling screen shows {want:?}: {seen:?}");
    }
    assert!(h.hg.state.transit.is_some(), "the Transit stands for Go back");
    click(&mut h.hg.state, ui::GO_BACK);
    until(&mut h, None, "Go back reopens the world left", |s| matches!(s.mode, GameMode::Playing));
    reopened_home_locally(&h, "Go back");
    finish();
}

/// D13 — the arch window from the host's seat: the host's Kin contact by pet name under "Set a line", a
/// stranger and a Ken contact not listed; a press sets the line (the far end by pet name, the lamp's line),
/// "Clear the line" clears it, Done closes the window.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_arch_window_sets_and_clears_a_line() {
    let mut h = at_home("gate-window");
    let mirror = crate::contacts::current_mirror_path().unwrap();
    let mut ken = contact([0x5C; 32], Tier::Ken);
    ken.display_name = Some("a Ken name".into());
    crate::contacts::save_mirror(&mirror, &[contact(OTHER, Tier::Kin), ken]).unwrap();
    let s = &mut h.hg.state;
    s.press_arch(0, h.keystone, Some(ArchPress::Clear));
    assert!(s.world.gates.line_at(h.keystone).is_none(), "cleared");
    s.mode = GameMode::Playing;
    // D13 — only the host's own seat opens the window; a second screen seat's Use falls through.
    assert!(s.arch_window_opens(0), "the host's seat, in its own world");
    assert!(!s.arch_window_opens(1), "a second screen seat does not open the arch window");
    s.open_arch_window(0, h.keystone);
    let seen = painted_until(s, &[ui::ARCH_TITLE, ui::NO_LINE_SET, ui::SET_A_LINE, "a pet name"]);
    for want in [ui::ARCH_TITLE, ui::NO_LINE_SET, ui::SET_A_LINE, "a pet name"] {
        assert!(seen.iter().any(|t| t.contains(want)), "the window shows {want:?}: {seen:?}");
    }
    assert!(!seen.iter().any(|t| t.contains("a Ken name")), "a Ken contact is not offered: {seen:?}");
    click(s, "a pet name");
    assert_eq!(s.world.gates.line_at(h.keystone).map(|l| l.destination), Some(persona_of(OTHER)), "the press set the line");
    let seen = painted_until(s, &["The line runs to a pet name.", ui::LAMP_GREEN, ui::CLEAR_THE_LINE]);
    for want in ["The line runs to a pet name.", ui::LAMP_GREEN, ui::CLEAR_THE_LINE] {
        assert!(seen.iter().any(|t| t.contains(want)), "the window shows {want:?}: {seen:?}");
    }
    click(s, ui::CLEAR_THE_LINE);
    assert!(s.world.gates.line_at(h.keystone).is_none(), "the press cleared the line");
    let _ = painted_until(s, &[ui::NO_LINE_SET]); // the window is laid out again without "Clear the line"
    click(s, "Done");
    assert!(s.players[0].open_arch.is_none(), "Done closed the window");
    finish();
}

/// D8, D9, D11, D1, D6, D7 — a real ride out and a real ride home: the rider's cart rolled over their own
/// run-up leaves the world (saved) and joins the far host by the checked contact join as a Gate crossing (the
/// far server seats them standing under its arch, which only a `via_gate` join is given); a cart left at the
/// far run-up's start carries them back through the far arch, the far server tells their client (packet 84),
/// and the world they left is reopened locally, the Transit spent.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_real_ride_out_and_a_real_ride_home() {
    let mut h = at_home("gate-real");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-real-far");
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3C);
    ride_home_from_far(&mut h, &mut hs, &mut host, far_keystone, slot);
    finish();
}

/// S12c (spec B §5.3) — the way home survives losing the Transit (as an app restart loses it): the ride out
/// wrote the home line to the persona's own `home_lines.json`; with the in-memory Transit gone, the ride
/// through the far arch still reopens the world left, puts the rider in a cart at the home arch, and spends
/// the line on disk.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_way_home_is_kept_on_disk() {
    let mut h = at_home("gate-disk");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-disk-far");
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3D);
    let path = crate::home_lines::current_path().expect("a signed-in persona's file");
    assert_eq!(crate::home_lines::home_at(&path, &persona_of(OTHER)).map(|l| l.world).as_deref(), Some(h.home.as_str()), "kept on disk");
    h.hg.state.transit = None;
    ride_home_from_far(&mut h, &mut hs, &mut host, far_keystone, slot);
    finish();
}

/// R2-N1, D8, D11 — home, away, home, away again: after a real ride out and a real ride home, the world
/// reopened LOCALLY (no hosted server: the plain local world owns the arch and rolls the cart) still rides
/// out: the second ride over the home run-up triggers, leaves the world saved and arrives under the far arch
/// again, with a fresh Transit naming the world left.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_home_away_home_away_again() {
    let mut h = at_home("gate-again");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-again-far");
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3C);
    ride_home_from_far(&mut h, &mut hs, &mut host, far_keystone, slot);
    assert!(h.hg.state.hosted_server.is_none(), "home again, as a plain local world: no authority to own the ride");
    assert!(h.hg.state.host_lamp(h.keystone).is_ok(), "the home lamp is green again: {:?}", h.hg.state.host_lamp(h.keystone).err());
    let again = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3D);
    assert_eq!(
        h.hg.state.transit.as_ref().and_then(|t| t.home_world.as_deref()),
        Some(h.home.as_str()),
        "away again, with a fresh Transit naming the world left"
    );
    assert!(hs.server.players[again].is_in_world(), "the far host seated the rider again");
    finish();
}

/// R2-14, D13, D6, D7 — a line set on a lending host admits the reciprocal join: the host (signed in, its
/// world lent to its own `HostedServer` every tick) sets a line through the arch window's press from its own
/// seat, its book pushed to the hosted world as the game pushes it; the rider the line names then joins by
/// Gate and is seated standing under the arch. The control: the same Gate join before the line was set is
/// refused with the line's reason.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_line_set_on_a_lending_host_admits_the_reciprocal_join() {
    let worlds = crate::save::WorldsRootGuard::new("gate-reciprocal");
    clear_household();
    let name = "gate-reciprocal-host";
    let mut hg = HeadlessGame::boot_into_world(name);
    let host_keys = Keys::new(nostr::SecretKey::from_slice(&OTHER).unwrap());
    sign_in_and_attest(&host_keys);
    let mirror = crate::contacts::current_mirror_path().expect("a signed-in persona has a contacts mirror");
    std::fs::create_dir_all(mirror.parent().unwrap()).unwrap();
    crate::contacts::save_mirror(&mirror, &[contact(RIDER, Tier::Kin)]).expect("write the mirror");
    // The host's start as the game makes it (`start_online_host_with`: a lending server, its access list and
    // its line contacts from the book), the network edges stood in for (a finished preparation, a fake relay).
    let identity = crate::runtime_identity::RuntimeIdentity::load().unwrap().expect("this install's runtime key");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let relay = hub.client();
    let folder = hg.state.world_name.clone();
    hg.state
        .start_online_host_with(
            folder,
            finished_prep(),
            crate::online_prep::HostInputs {
                identity,
                persona: persona_of(OTHER),
                relays: Vec::new(),
                book: vec![contact(RIDER, Tier::Kin)],
                blocked: Vec::new(),
                approvals: crate::online_admission::Approvals::NotNeeded,
                generation: crate::signet::native_signer::generation(),
            },
            move |_| Box::new(relay),
        )
        .expect("the online host starts");
    assert!(hg.state.hosted_server.as_ref().unwrap().lends_host_world(), "a lending host");
    assert_eq!(hg.state.hosted_server.as_ref().unwrap().server.players[0].verified_pubkey, Some(persona_of(OTHER)), "the host's own seat");
    let at = hg.state.players[0].player.pos;
    let buffer = (at.x as i32 + 3, at.y as i32 + 30, at.z as i32);
    let keystone = build_arch(&mut hg.state.world, buffer);
    hg.hosted_ticks(2);

    let gate_join = |hg: &mut HeadlessGame, binding: u8| {
        let client = hg.state.hosted_server.as_mut().unwrap().attach_test_remote_with_binding(Some([binding; 32]));
        crate::hosted_server::tests::send_signed_join_via(&client, RIDER, Some([binding; 32]), true);
        hg.hosted_ticks(1);
        crate::test_integration::gate_join::outcome(&client)
    };
    let (reason, _) = gate_join(&mut hg, 0x51).refused();
    assert_eq!(reason, gates::NO_LINE, "control: no line yet, the Gate join is refused");

    assert!(hg.state.arch_window_opens(0), "the host's seat opens the arch window on a lending host");
    hg.state.press_arch(0, keystone, Some(ArchPress::Set(persona_of(RIDER))));
    assert_eq!(hg.state.world.gates.line_at(keystone).map(|l| l.destination), Some(persona_of(RIDER)), "the press set the line");
    hg.hosted_ticks(2);
    let seated = gate_join(&mut hg, 0x52).seated();
    let spawn = seated.spawn();
    assert_eq!(
        (spawn.x.floor() as i32, spawn.y.round() as i32, spawn.z.floor() as i32),
        (buffer.0, buffer.1, buffer.2 - crate::gates::ARRIVAL_RUN_UP_CELL),
        "the rider the line names is seated, in the arrival cart two cells out on the run-up (D6, D7, S12c)"
    );
    let sp = &hg.state.hosted_server.as_ref().unwrap().server.players[seated.slot()];
    assert!(sp.riding.is_some(), "and the server's body rides that cart");
    let body = sp.player.pos;
    assert_eq!((body.x.floor() as i32, body.y.round() as i32), (buffer.0, buffer.1), "on the run-up");
    assert!(body.z.floor() as i32 <= buffer.2 - crate::gates::ARRIVAL_RUN_UP_CELL, "two cells out or rolled on: {body}");
    drop(hg);
    finish();
    drop(worlds);
}

// ── J3b-4: the GameState glue (R-J3b1-1), the window's press (J3b-2 mutation 9), a lending home (R2-N1) ──

/// A persona nobody's book holds.
const STRANGER: [u8; 32] = [0x6D; 32];
/// A third persona, a Kin contact of the far host only.
const THIRD: [u8; 32] = [0x6E; 32];

/// The rider's home, hosted online as the game starts it (`start_online_host_with`: its world lent to its own
/// `HostedServer` every tick, its book pushed), the network edges stood in for (a finished preparation, the
/// fake relay). Nobody joins it, so the lamp stays green (D10).
fn host_home_online(h: &mut Home, hub: &crate::rendezvous::relay_client::FakeRelayHub) {
    let identity = crate::runtime_identity::RuntimeIdentity::load().unwrap().expect("this install's runtime key");
    let relay = hub.client();
    let folder = h.hg.state.world_name.clone();
    h.hg.state
        .start_online_host_with(
            folder,
            finished_prep(),
            crate::online_prep::HostInputs {
                identity,
                persona: persona_of(RIDER),
                relays: Vec::new(),
                book: vec![contact(OTHER, Tier::Kin)],
                blocked: Vec::new(),
                approvals: crate::online_admission::Approvals::NotNeeded,
                generation: crate::signet::native_signer::generation(),
            },
            move |_| Box::new(relay),
        )
        .expect("the online host starts");
    let s = &h.hg.state;
    let hs = s.hosted_server.as_ref().expect("hosting");
    assert!(hs.lends_host_world(), "a lending host");
    assert_eq!(hs.server.players[0].verified_pubkey, Some(persona_of(RIDER)), "the host's own seat is the rider");
    assert_eq!(hs.remote_connections(), 0, "nobody has joined");
    assert!(s.online_host.is_some(), "listening online");
    assert!(s.host_lamp(h.keystone).is_ok(), "the lamp is green on the lending host: {:?}", s.host_lamp(h.keystone).err());
}

/// Steps of both machines until the cart `id` on the far host stops (parked), or [`CROSSING_DEADLINE`].
fn until_far_cart_stops(
    h: &mut Home,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    id: hecs::Entity,
) -> crate::cart::CartData {
    let deadline = Instant::now() + CROSSING_DEADLINE;
    let mut moved = false;
    loop {
        step(h, Some((&mut *hs, &mut *host)));
        let data = (*host.ecs.get::<&crate::cart::CartData>(id).expect("the far cart")).clone();
        moved |= data.speed > 0.0;
        if moved && data.speed <= 0.0 {
            return data;
        }
        assert!(Instant::now() < deadline, "the far cart never parked: {:?}", data.cell);
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// D13 (J3b-2 mutation 9) — the arch window's press goes through the one setter as the host's seat: a press
/// naming a Ken contact or a persona the book does not hold sets nothing, neither on an arch with no line
/// nor over the line already there; the control, a press naming the Kin contact, sets it.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_arch_window_press_sets_only_a_kin_or_kith_contact() {
    let mut h = at_home("gate-press");
    let mirror = crate::contacts::current_mirror_path().unwrap();
    crate::contacts::save_mirror(&mirror, &[contact(OTHER, Tier::Kin), contact([0x5C; 32], Tier::Ken)]).unwrap();
    let s = &mut h.hg.state;
    let line = |s: &crate::GameState| s.world.gates.line_at(h.keystone).map(|l| l.destination);
    for who in [persona_of([0x5C; 32]), persona_of(STRANGER)] {
        s.press_arch(0, h.keystone, Some(ArchPress::Set(who)));
        assert_eq!(line(s), Some(persona_of(OTHER)), "a press naming a Ken contact or a stranger leaves the line as it was");
    }
    s.press_arch(0, h.keystone, Some(ArchPress::Clear));
    assert_eq!(line(s), None, "cleared");
    for who in [persona_of([0x5C; 32]), persona_of(STRANGER)] {
        s.press_arch(0, h.keystone, Some(ArchPress::Set(who)));
        assert_eq!(line(s), None, "a press naming a Ken contact or a stranger sets no line");
    }
    s.press_arch(0, h.keystone, Some(ArchPress::Set(persona_of(OTHER))));
    assert_eq!(line(s), Some(persona_of(OTHER)), "control: the Kin contact's press sets it");
    finish();
}

/// D9, R-J3b1-2 — a ride out whose save fails keeps the rider home: still playing the same world, no Transit,
/// no Travelling screen, no preparation and no call; the trigger is spent. The control: with the save
/// mended, the next ride over the run-up leaves (saved) and starts the crossing.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_failed_save_keeps_the_rider_home_and_starts_no_join() {
    let mut h = at_home("gate-failsave");
    let design = custody::equip(&mut h);
    let goods = crate::save::serialize_inventory_raw(&h.hg.state.players[0].inventory);
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let meta_path = crate::save::world_dir(&h.home).join("world_meta.json");
    let good = std::fs::read(&meta_path).expect("the world has a meta");
    std::fs::write(&meta_path, b"{ torn").unwrap();
    ride_out(&mut h, &hub);
    h.hg.frames(3);
    {
        let s = &h.hg.state;
        assert!(matches!(s.mode, GameMode::Playing), "a save that fails ends nothing: the rider stays home");
        assert_eq!(s.world_name, h.home, "in the same world");
        assert!(s.live_world.is_some(), "still live");
        assert!(s.transit.is_none(), "no Transit");
        assert!(s.crossing.is_none(), "no Travelling screen");
        assert!(s.online_prep.is_none() && s.online_join.is_none(), "no preparation and no call");
        assert!(s.gate_trigger.is_none(), "the trigger is spent (the retry is the next ride)");
        assert_eq!(crate::save::serialize_inventory_raw(&s.players[0].inventory), goods);
        custody::check_mark(&s.world, &design);
    }
    std::fs::write(&meta_path, &good).unwrap();
    ride_out(&mut h, &hub);
    let s = &h.hg.state;
    assert!(matches!(s.mode, GameMode::Menu(_)), "control: with the save mended, the next ride leaves");
    assert_eq!(s.transit.as_ref().and_then(|t| t.home_world.as_deref()), Some(h.home.as_str()), "with a Transit naming the world left");
    assert!(s.online_prep.is_some() || s.online_join.is_some(), "and the crossing's preparation starts");
    let bytes = std::fs::read(crate::save::world_dir(&h.home).join("world.dat")).unwrap();
    assert_eq!(crate::save::read_world_save(&bytes).unwrap().players[0].inventory, goods);
    finish();
}

/// D8 — the way home never makes a world: the world left was removed while the rider was away, so the far
/// arch's ride says "Your world is in your world list." and nothing happens (still joined, no Load queued, no
/// world made).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_missing_home_world_is_never_created_fresh() {
    let mut h = at_home("gate-missing");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-missing-far");
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3C);
    std::fs::remove_dir_all(crate::save::world_dir(&h.home)).expect("remove the world left");
    assert!(!crate::save::world_exists(&h.home));
    send_far_cart(&mut hs, &mut host, far_keystone, slot);
    until(&mut h, Some((&mut hs, &mut host)), "the far arch's ride is told", |s| {
        s.toast.as_ref().is_some_and(|(t, _)| t == gate_travel::IN_YOUR_LIST)
    });
    for _ in 0..40 {
        step(&mut h, Some((&mut hs, &mut host)));
    }
    let s = &h.hg.state;
    assert!(matches!(s.mode, GameMode::Playing), "still playing the far world");
    assert!(
        s.remote_client.as_ref().is_some_and(|c| matches!(c.state, crate::remote_client::ConnectionState::Connected { .. })),
        "still joined to the far host"
    );
    assert!(s.pending_menu_action.is_none(), "no Load queued");
    assert!(!crate::save::world_exists(&h.home), "no world made in its place");
    finish();
}

/// D3, S12d — a joiner rides a line it may not ride on: the rider, joined to the far host, rides the far arch
/// while its line names somebody else (a Kin contact of the far host, not one of the rider's own). The cart
/// parks under the arch; the ride is told (S12d), and the rider's own check refuses it with its one line,
/// "You don't know anyone down this line.": no departure, still joined, the Transit (with its home world)
/// kept, and the joined client has no host lamp of its own there. The control: the line pointed back at the rider, the same ride
/// takes them home.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joiner_cannot_ride_a_line_out() {
    let mut h = at_home("gate-joiner");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-joiner-far");
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3C);
    let book = [contact(RIDER, Tier::Kin), contact(THIRD, Tier::Kin)];
    push(&mut hs, &book, known());
    set_line(&mut host.world, far_keystone, THIRD, &book);
    h.hg.state.toast = None;
    let id = send_far_cart(&mut hs, &mut host, far_keystone, slot);
    let parked = until_far_cart_stops(&mut h, &mut hs, &mut host, id);
    assert_eq!(parked.cell, gates::buffer_of(far_keystone), "control: the cart rode the run-up and parked under the far arch");
    for _ in 0..40 {
        step(&mut h, Some((&mut hs, &mut host)));
    }
    {
        let s = &h.hg.state;
        assert!(s.gate_trigger.is_none(), "no gate event reached the joiner");
        assert!(matches!(s.mode, GameMode::Playing) && s.pending_menu_action.is_none(), "nothing happened");
        assert!(
            s.remote_client.as_ref().is_some_and(|c| matches!(c.state, crate::remote_client::ConnectionState::Connected { .. })),
            "still joined"
        );
        assert!(s.transit.is_some(), "the Transit is kept for the way home");
        assert_eq!(s.toast.as_ref().map(|t| t.0.as_str()), Some(gate_travel::NOBODY_DOWN_THE_LINE), "the rider's own check says why");
        assert!(s.transit.as_ref().is_some_and(|t| t.home_world.is_some()), "the way home's Transit, untouched");
        assert!(matches!(s.host_lamp(far_keystone), Err(gate_travel::Refused::Off)), "a joined client has no lamp of its own there");
    }
    set_line(&mut host.world, far_keystone, RIDER, &book);
    ride_home_from_far(&mut h, &mut hs, &mut host, far_keystone, slot);
    finish();
}

/// R2-N1, D9, D11 — the ride out from a LENDING host: the rider hosts their world online (lent to its own
/// server, which rolls the carts and hands the ride to the host's client as `SimEvent::GateEntered`); the
/// ride over the run-up leaves the world saved, stops hosting (no server, no listener), and the crossing
/// arrives under the far arch.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_ride_out_from_a_lending_host() {
    let mut h = at_home("gate-lending");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    host_home_online(&mut h, &hub);
    let (mut hs, mut host, far_keystone) = far_host("gate-lending-far");
    ride_out(&mut h, &hub);
    {
        let s = &h.hg.state;
        assert!(matches!(s.mode, GameMode::Menu(_)), "the world was left");
        assert!(crate::save::world_exists(&h.home), "and saved");
        assert!(s.hosted_server.is_none() && s.online_host.is_none(), "hosting stopped with the leave");
        assert_eq!(s.transit.as_ref().and_then(|t| t.home_world.as_deref()), Some(h.home.as_str()), "the Transit names the world left");
        assert!(matches!(s.crossing, Some(Crossing::Underway { .. })), "under way");
    }
    arrive_far(&mut h, &mut hs, &mut host, far_keystone, 0x3E);
    finish();
}

/// D8 (O-3 reversed) — the way home reopens the world left WITHOUT hosting, even when it was hosted online
/// as the rider left it. First the Transit's check: a ride of the far arch while the Transit names another
/// far host says "Your world is in your world list." and nothing happens (still joined, no Load queued).
/// Then, the Transit as the crossing set it, the same ride reopens the world locally: no server, no
/// listener, no invite, and none started frames later.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_way_home_reopens_the_world_left_without_hosting() {
    let mut h = at_home("gate-wayhome");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    host_home_online(&mut h, &hub);
    let (mut hs, mut host, far_keystone) = far_host("gate-wayhome-far");
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x3F);
    h.hg.state.transit.as_mut().unwrap().far_host = persona_of(THIRD);
    send_far_cart(&mut hs, &mut host, far_keystone, slot);
    until(&mut h, Some((&mut hs, &mut host)), "the far arch's ride is told", |s| {
        s.toast.as_ref().is_some_and(|(t, _)| t == gate_travel::IN_YOUR_LIST)
    });
    {
        let s = &h.hg.state;
        assert!(s.pending_menu_action.is_none(), "a Transit naming another far host queues no Load");
        assert!(
            s.remote_client.as_ref().is_some_and(|c| matches!(c.state, crate::remote_client::ConnectionState::Connected { .. })),
            "still joined"
        );
    }
    h.hg.state.transit.as_mut().unwrap().far_host = persona_of(OTHER);
    ride_home_from_far(&mut h, &mut hs, &mut host, far_keystone, slot);
    for _ in 0..60 {
        h.hg.frames(1);
        let _ = h.hg.logical_ticks(1);
    }
    let s = &h.hg.state;
    assert!(s.hosted_server.is_none() && s.online_host.is_none(), "frames later, still not hosting");
    assert!(matches!(s.mode, GameMode::Playing) && s.world_name == h.home, "playing the world left");
    finish();
}

/// Player 0's view as drawn now, at the world point `p`: its pixel in a shot of the view.
fn pixel_at(hg: &mut HeadlessGame, p: [f32; 3], name: &str) -> [u8; 4] {
    let path = std::env::temp_dir().join(format!("axenstax-gate-lamp-{}-{name}.png", std::process::id())).display().to_string();
    for _ in 0..2 {
        hg.state.renderer.render_view_to_png(&path, 0, |_, _| {});
    }
    let img = image::open(&path).expect("the shot").to_rgba8();
    let _ = std::fs::remove_file(&path);
    let c = hg.state.renderer.player_gpu[0].last_view_proj * glam::Vec4::new(p[0], p[1], p[2], 1.0);
    assert!(c.w > 0.0, "{name}: the point is in front of the camera");
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (sx, sy) = ((c.x / c.w + 1.0) * 0.5 * w, (1.0 - c.y / c.w) * 0.5 * h);
    assert!((0.0..w).contains(&sx) && (0.0..h).contains(&sy), "{name}: the point is on screen at ({sx}, {sy})");
    img.get_pixel(sx as u32, sy as u32).0
}

/// Stand player 0's eye 2.5 blocks out from the lamp's +x face, looking at its centre, and draw the frames
/// the camera needs. Returns the face's centre.
fn look_at_lamp(hg: &mut HeadlessGame, lamp: Cell) -> [f32; 3] {
    let face = [lamp.0 as f32 + 1.0, lamp.1 as f32 + 0.5, lamp.2 as f32 + 0.5];
    let eye = [face[0] + 2.5, face[1] + 0.3, face[2]];
    let d = glam::Vec3::from_array(face) - glam::Vec3::from_array(eye);
    let (yaw, pitch) = ((-d.x).atan2(-d.z), d.y.atan2((d.x * d.x + d.z * d.z).sqrt()));
    // Frames with no tick in them: a tick moves the camera with the body (and a survival body posed in the
    // air falls), so the camera stays exactly where it was posed.
    for _ in 0..2 {
        super::torch_diag::pose_eye(hg, eye, yaw, pitch);
        hg.state.last_tick = web_time::Instant::now();
        hg.state.tick_accumulator = std::time::Duration::ZERO;
        hg.state.harness_frame();
    }
    let cam = hg.state.players[0].camera.position;
    // The frame sets the eye a little off the body's eye height (a fraction of a block); the shot projects
    // through the view it drew with, so only a body that fell or moved would matter.
    assert!((cam - glam::Vec3::from_array(eye)).length() < 0.25, "the camera is at {cam}, not near the posed eye {eye:?}");
    face
}

/// Look straight up from where seat 0 stands (a rider seated under the far arch sees its keystone overhead)
/// for up to `frames` frames with no tick in them: whether a hover line of a far arch was painted ("A line to
/// another world.", or S12d's joiner refusal "You don't know anyone down this line.").
fn hover_painted(h: &mut Home, frames: u32) -> bool {
    for _ in 0..frames {
        h.hg.state.players[0].camera.pitch = 1.5;
        h.hg.state.last_tick = web_time::Instant::now();
        h.hg.state.tick_accumulator = std::time::Duration::ZERO;
        h.hg.state.harness_frame();
        if texts(&h.hg.state)
            .iter()
            .any(|(t, _)| t.contains(crate::gate_lamp::A_LINE_ELSEWHERE) || t.contains(gate_travel::NOBODY_DOWN_THE_LINE))
        {
            return true;
        }
    }
    false
}

/// D5, R-J3b2-3, J4 (D2, D10, spec B §5.3) — the Signal Lamp is drawn per viewer, with no block light. In the
/// host's own world the working arch's lamp shows the departure check: GREEN while the host may ride out, RED
/// once it refuses (the line's contact gone from the book), and dark once the line is cleared; a coloured
/// glass over the block, told apart on screen (green over red, red over green, against the dark shot); the
/// lamp lights no block. Joined to the far host by the Gate, the rider's client draws what the far host tells
/// that viewer: `LitForYou` (green) while the line names the rider, `Lit` (amber) once it names somebody
/// else, and nothing once it is cleared; the hover line "A line to another world." is read at the arch only
/// while the line there is not the rider's.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_signal_lamp_is_drawn_per_viewer() {
    use crate::gate_lamp::Look;
    let mut h = at_home("gate-lamp");
    let lamp = match gates::lamp_cells(&h.hg.state.world, h.keystone)[..] {
        [one] => one,
        ref many => panic!("one lamp beside the run-up: {many:?}"),
    };
    h.hg.ticks(1);
    assert_eq!(h.hg.state.renderer.gate_lamps(0), &[(lamp, Look::Green)][..], "the host's own world, eligible: the lamp is green");
    assert_eq!(h.hg.state.world.block_light_at(lamp.0 + 1, lamp.1, lamp.2), 0, "and it lights no block (the air beside it)");
    h.hg.state.rebuild_chunks_for_lighting(lamp.0, lamp.1, lamp.2);
    super::torch_diag::settle(&mut h.hg);
    let face = look_at_lamp(&mut h.hg, lamp);
    let green = pixel_at(&mut h.hg, face, "green");
    // The line's contact leaves the book: the departure check refuses, so the lamp turns red (the files are
    // read again at once here; the game reads them every two seconds).
    let mirror = crate::contacts::current_mirror_path().expect("the rider's contacts mirror");
    crate::contacts::save_mirror(&mirror, &[]).expect("empty the mirror");
    // Two seconds on (the reads are kept, not dropped): the lamp looks at its files, sees the book changed,
    // and reads them again (m7; fix-1 mutation 16).
    h.hg.state.lamp_reads.as_mut().expect("the lamp read its files").look_older(crate::gate_travel_game::LOOK_EVERY);
    assert!(matches!(h.hg.state.host_lamp(h.keystone), Err(gate_travel::Refused::Red(_))), "the departure check refuses");
    h.hg.ticks(1);
    assert_eq!(h.hg.state.renderer.gate_lamps(0), &[(lamp, Look::Red)][..], "refused: the lamp is red");
    let face = look_at_lamp(&mut h.hg, lamp);
    let red = pixel_at(&mut h.hg, face, "red");
    h.hg.state.press_arch(0, h.keystone, Some(ArchPress::Clear));
    h.hg.ticks(1);
    assert!(h.hg.state.renderer.gate_lamps(0).is_empty(), "the line cleared: the lamp is dark");
    let face = look_at_lamp(&mut h.hg, lamp);
    let dark = pixel_at(&mut h.hg, face, "dark");
    let greener = |p: [u8; 4]| i32::from(p[1]) - i32::from(p[0]);
    assert!(greener(green) > greener(dark) + 20, "the green lamp is drawn green: green {green:?}, dark {dark:?}");
    assert!(-greener(red) > -greener(dark) + 20, "the red lamp is drawn red: red {red:?}, dark {dark:?}");
    // Back to the book and the line, and the ride out by it (posed in the air: stand on the floor again).
    crate::contacts::save_mirror(&mirror, &[contact(OTHER, Tier::Kin)]).expect("write the mirror");
    h.hg.state.lamp_reads = None;
    h.hg.state.players[0].player.flying = false;
    h.hg.state.press_arch(0, h.keystone, Some(ArchPress::Set(persona_of(OTHER))));
    assert!(h.hg.state.host_lamp(h.keystone).is_ok(), "the line is set again");
    assert_eq!(h.hg.state.gate_hover_line(h.keystone), None, "the host's own world shows no hover line");
    // m7 — no seat of this machine in sight of the lamp: nothing is read, and the lamp is not drawn (fix-1
    // mutation 19). Asked directly, with no tick, so nothing streams round the far-off body.
    let back = h.hg.state.players[0].player.pos;
    h.hg.state.players[0].player.pos = back + glam::Vec3::new(4000.0, 0.0, 0.0);
    h.hg.state.lamp_reads = None;
    assert!(h.hg.state.own_lamp_looks().is_empty(), "out of sight: the lamp is drawn dark");
    assert!(h.hg.state.lamp_reads.is_none(), "and nothing was read for it");
    h.hg.state.players[0].player.pos = back;
    assert_eq!(h.hg.state.own_lamp_looks().get(&h.keystone).copied(), Some(Look::Green), "back in sight: green again");

    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-lamp-far");
    let far_lamp = gates::lamp_cells(&host.world, far_keystone)[0];
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, far_keystone, 0x40);
    // S12c — the rider arrives in a cart rolling away from the arch; the hover line is read looking up from
    // under it, so the far server stands the rider back on the buffer (its forced dismount reaches the client).
    {
        let server = &mut hs.server;
        server.players[slot].dismount(&mut host.ecs, &host.world, &server.registry);
        let b = gates::buffer_of(far_keystone);
        server.players[slot].player.pos = glam::Vec3::new(b.0 as f32 + 0.5, b.1 as f32, b.2 as f32 + 0.5);
    }
    until(&mut h, Some((&mut hs, &mut host)), "the rider stands under the far arch", |s| {
        let b = gates::buffer_of(far_keystone);
        let p = s.players[0].player.pos;
        s.players[0].riding.is_none() && (p.x.floor() as i32, p.z.floor() as i32) == (b.0, b.2)
    });
    until(&mut h, Some((&mut hs, &mut host)), "the far lamp is lit for the rider", |s| {
        s.renderer.gate_lamps(0) == [(far_lamp, Look::Green)]
    });
    assert_eq!(h.hg.state.gate_hover_line(far_keystone), None, "the rider the line names is not told it runs elsewhere");
    assert!(!hover_painted(&mut h, 20), "and no hover line is painted at the arch overhead");
    let book = [contact(RIDER, Tier::Kin), contact(THIRD, Tier::Kin)];
    push(&mut hs, &book, known());
    set_line(&mut host.world, far_keystone, THIRD, &book);
    // S12d — a joined native client draws a line that does not name it green or red by its own check (amber
    // stays the web's): THIRD is no contact of the rider's own, so red, with the rider's refusal as its line.
    until(&mut h, Some((&mut hs, &mut host)), "the far lamp is lit, not for the rider", |s| {
        s.renderer.gate_lamps(0) == [(far_lamp, Look::Red)]
    });
    assert_eq!(h.hg.state.gate_hover_line(far_keystone), Some(gate_travel::NOBODY_DOWN_THE_LINE), "a visitor reads why it may not ride on");
    assert!(hover_painted(&mut h, 60), "the hover line is painted at the arch overhead (j4-11): {:?}", texts(&h.hg.state));
    gates::clear_line(&mut host.world, far_keystone).expect("the far host clears its line");
    until(&mut h, Some((&mut hs, &mut host)), "the far lamp is dark", |s| s.renderer.gate_lamps(0).is_empty());
    assert_eq!(h.hg.state.gate_hover_line(far_keystone), None, "no line: no hover line");
    finish();
}

/// m3 (D9) — Go back that can no longer go back says why where the player is: a crossing to a host who never
/// answers closes in the list; the world left is then deleted; Go back reopens nothing, the Travelling screen
/// goes, and the lobby's own notice (the lobby draws no toast) shows "Your world is in your world list."
/// many frames later. (A Transit that stops surviving, a sign-out or persona switch, is cleared by
/// `poll_online` first, so the screen is gone before Go back can be pressed.)
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_go_back_that_cannot_go_back_says_why_in_the_list() {
    let mut h = at_home("gate-no-way-back");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    ride_out(&mut h, &hub);
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    h.hg.state.online_join.as_mut().unwrap().1 = Instant::now() - crate::online_join::ANSWER_TIMEOUT - Duration::from_secs(1);
    until(&mut h, None, "the crossing closes", |s| matches!(s.crossing, Some(Crossing::Closed { .. })));
    let seen = painted_until(&mut h.hg.state, &[gate_travel::LINE_CLOSED, ui::GO_BACK]);
    assert!(seen.iter().any(|t| t == ui::GO_BACK), "Go back is offered: {seen:?}");
    assert!(!seen.iter().any(|t| t.contains(gate_travel::IN_YOUR_LIST)), "the control: not yet said: {seen:?}");
    std::fs::remove_dir_all(crate::save::world_dir(&h.home)).unwrap();
    assert!(!crate::save::world_exists(&h.home));
    click(&mut h.hg.state, ui::GO_BACK);
    for _ in 0..30 {
        h.hg.state.harness_frame();
    }
    let seen: Vec<String> = texts(&h.hg.state).into_iter().map(|(t, _)| t).collect();
    assert!(seen.iter().any(|t| t.contains(gate_travel::IN_YOUR_LIST)), "the lobby says where the world is: {seen:?}");
    let s = &h.hg.state;
    assert!(matches!(s.mode, GameMode::Menu(_)), "still in the list");
    assert!(s.crossing.is_none() && s.transit.is_none(), "the screen and the Transit are gone");
    assert!(s.pending_menu_action.is_none(), "nothing is opened");
    assert!(!crate::save::world_exists(&h.home), "no world is made fresh");
    finish();
}

/// m4 (D6, D9) — the far host's refusal through the real Travelling screen: the far line is cleared before
/// the ride, so the far host refuses the Gate join; the crossing closes on the Travelling screen with "The
/// line closed. Your world is saved.", the far host's "There's no line from them to you." and Go back, which
/// reopens the world left. The far host seats nobody as the rider, and while the crossing was under way
/// nothing but the refusal was taken as its reason (the join's own "Joined ..." toast never is).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_line_closed_at_the_far_end_says_so_on_the_travelling_screen() {
    let mut h = at_home("gate-far-no-line");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, far_keystone) = far_host("gate-far-no-line-far");
    assert_eq!(gates::clear_line(&mut host.world, far_keystone), Ok(true), "the far line is cleared");
    assert!(gates::working_arch(&host.world).is_none());
    ride_out(&mut h, &hub);
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    h.hg.state.test_join_keys = Some(rider_keys());
    let transport = BoundClient { inner: hs.attach_test_remote_with_binding(Some([0x4E; 32])), binding: [0x4E; 32] };
    let (join, _) = h.hg.state.online_join.as_mut().unwrap();
    assert!(join.via_gate(), "the call is a Gate crossing");
    join.answered_for_test("Far world", persona_of(OTHER), Box::new(transport));
    let mut said = Vec::new();
    let deadline = Instant::now() + CROSSING_DEADLINE;
    while !matches!(h.hg.state.crossing, Some(Crossing::Closed { .. })) {
        step(&mut h, Some((&mut hs, &mut host)));
        if let Some(Crossing::Underway { said: Some(why), .. }) = &h.hg.state.crossing {
            said.push(why.clone());
        }
        assert!(Instant::now() < deadline, "the crossing closes: {:?}", h.hg.state.crossing);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!said.iter().any(|w| w.starts_with("Joined")), "a join's success is no reason the line closed: {said:?}");
    assert_eq!(
        h.hg.state.crossing,
        Some(Crossing::Closed { why: Some(gates::NO_LINE.to_string()) }),
        "closed with the far host's refusal"
    );
    assert!(matches!(h.hg.state.mode, GameMode::Menu(_)), "in the list");
    let rider = persona_of(RIDER);
    assert!(
        (0..hs.server.players.len()).all(|i| !(hs.server.players[i].server_simulated && hs.server.players[i].verified_pubkey == Some(rider))),
        "the far host seated nobody as the rider"
    );
    let seen = painted_until(&mut h.hg.state, &[gate_travel::LINE_CLOSED, gates::NO_LINE, ui::GO_BACK]);
    for want in [gate_travel::LINE_CLOSED, gates::NO_LINE, ui::GO_BACK, ui::CLOSE] {
        assert!(seen.iter().any(|t| t.contains(want)), "the Travelling screen shows {want:?}: {seen:?}");
    }
    click(&mut h.hg.state, ui::GO_BACK);
    until(&mut h, None, "Go back reopens the world left", |s| matches!(s.mode, GameMode::Playing));
    reopened_home_locally(&h, "Go back");
    finish();
}

// ── S11b batch D: the client crossing (S12a-08, S12a-09, S12a-14) ──

/// Open `name` from the world list (the lobby's own Play: a queued `MenuAction::LoadWorld`) while a crossing
/// is under way, and pump frames until Playing. A far host that is slow to answer is not gone: a call still
/// out is kept inside its answer deadline meanwhile, so it can still be answered late.
fn open_from_the_list(h: &mut Home, name: &str) {
    assert!(matches!(h.hg.state.mode, GameMode::Menu(_)), "opened from the lobby");
    h.hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::LoadWorld(name.to_string(), crate::spawn_pref::SpawnPref::Default), web_time::Instant::now()));
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(h.hg.state.mode, GameMode::Playing) {
        if let Some((_, at)) = h.hg.state.online_join.as_mut() {
            *at = Instant::now();
        }
        h.hg.state.harness_frame();
        assert!(Instant::now() < deadline, "{name} never opened");
    }
}

/// The far host answers the crossing's call, if the call is still out: the rider's key stands in for the
/// bunker, and the answer comes over a channel bound with `binding` to the far server. Whether it was out.
fn answer_if_still_out(h: &mut Home, hs: &mut crate::hosted_server::HostedServer, binding: u8) -> bool {
    h.hg.state.test_join_keys = Some(rider_keys());
    let Some((join, at)) = h.hg.state.online_join.as_mut() else { return false };
    *at = Instant::now();
    let transport = BoundClient { inner: hs.attach_test_remote_with_binding(Some([binding; 32])), binding: [binding; 32] };
    join.answered_for_test("Far world", persona_of(OTHER), Box::new(transport));
    true
}

/// A block placed above seat 0 in the world being played (air before). Returns its cell.
fn build_above(h: &mut Home) -> (i32, i32, i32) {
    let at = h.hg.state.players[0].player.pos;
    let cell = (at.x.floor() as i32 + 2, at.y.floor() as i32 + 3, at.z.floor() as i32 + 2);
    assert_eq!(h.hg.state.world.get_block(cell.0, cell.1, cell.2), crate::block::AIR, "air there first");
    h.hg.state.world.set_block(cell.0, cell.1, cell.2, crate::block::STONE);
    cell
}

/// The world opened from the list is still the player's own: a saving leave writes it, and reopened it holds
/// what was built; no remote client was ever attached, and the crossing ended with its Transit.
fn the_world_opened_is_kept(h: &mut Home, name: &str, cell: (i32, i32, i32)) {
    assert!(h.hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby), "the leave saves");
    h.hg.reopen_world(name);
    assert_eq!(
        h.hg.state.world.get_block(cell.0, cell.1, cell.2),
        crate::block::STONE,
        "the world opened from the list kept what was built in it"
    );
    let s = &h.hg.state;
    assert!(s.remote_client.is_none() && s.online_join.is_none(), "no call and no remote client");
    assert!(s.crossing.is_none() && s.transit.is_none(), "the crossing ended with its Transit");
}

/// S11b, S12a-08 — a crossing answered late never lands in a world the player opened from the list under the
/// Travelling screen: opening it lets the call go (a join belongs to the lobby it was started from), so the
/// far host's late answer attaches nothing, and the world opened is saved on its saving leave.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_late_crossing_never_lands_in_another_world() {
    let mut h = at_home("gate-late");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, _) = far_host("gate-late-far");
    ride_out(&mut h, &hub);
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    let other = "gate-late-other";
    open_from_the_list(&mut h, other);
    let answered = answer_if_still_out(&mut h, &mut hs, 0x61);
    for _ in 0..120 {
        step(&mut h, Some((&mut hs, &mut host)));
    }
    let cell = build_above(&mut h);
    the_world_opened_is_kept(&mut h, other, cell);
    assert!(!answered, "the call went when the world was opened");
    finish();
}

/// S11b, S12a-08 — the far host's answer lands in the very frame the player opens a world from the list: the
/// player's press wins, and the client the landing attached is let go before the world opens.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_crossing_landing_as_a_world_is_opened_is_let_go() {
    let mut h = at_home("gate-same-frame");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, _) = far_host("gate-same-frame-far");
    ride_out(&mut h, &hub);
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    let other = "gate-same-frame-other";
    assert!(answer_if_still_out(&mut h, &mut hs, 0x62), "the call is out");
    h.hg.state.test_menu_action = Some(crate::menu::MenuAction::LoadWorld(other.to_string(), crate::spawn_pref::SpawnPref::Default));
    h.hg.state.harness_frame();
    assert!(h.hg.state.online_join.is_none(), "the answer was taken in that frame");
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(h.hg.state.mode, GameMode::Playing) {
        h.hg.state.harness_frame();
        assert!(Instant::now() < deadline, "{other} never opened");
    }
    assert_eq!(h.hg.state.world_name, other, "the world the player opened");
    for _ in 0..120 {
        step(&mut h, Some((&mut hs, &mut host)));
    }
    let cell = build_above(&mut h);
    the_world_opened_is_kept(&mut h, other, cell);
    finish();
}

/// S11b G2, S12a-08 (thread churn) — a world frame with no join, crossing or host under way lets nothing go, so
/// it starts no thread (`online_prep::retire` is never handed nothing), playing or paused.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_world_frame_with_nothing_in_flight_starts_no_thread() {
    let mut h = at_home("gate-no-churn");
    assert!(matches!(h.hg.state.mode, GameMode::Playing), "in the world");
    let before = crate::online_prep::retire_spawns();
    h.hg.frames(30);
    assert_eq!(crate::online_prep::retire_spawns(), before, "a playing frame started a thread to let go of nothing");
    h.hg.state.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    h.hg.frames(30);
    assert_eq!(crate::online_prep::retire_spawns(), before, "a paused frame started a thread to let go of nothing");
    finish();
}

/// Copy a world folder whole (a legacy save under another folder name).
fn copy_world(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_world(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// S11b G2, S12a-08 (the legacy folder) — a listed world folder named "remote_game" (a save written by a build
/// before 2026-09-28) is the player's own: opened from the list in the very frame a crossing lands, the press
/// wins and the landed client is let go, exactly as for any other name. The join is told by where the load
/// came from, never by its folder name.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_crossing_landing_as_a_legacy_remote_game_save_is_opened_is_let_go() {
    let mut h = at_home("gate-legacy");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, _) = far_host("gate-legacy-far");
    ride_out(&mut h, &hub);
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    let legacy = crate::remote_client::JOINED_WORLD_FOLDER;
    copy_world(&crate::save::world_dir(&h.home), &crate::save::world_dir(legacy));
    assert!(crate::save::list_world_entries().iter().any(|w| w.folder_name == legacy), "the legacy save is listed");
    assert!(answer_if_still_out(&mut h, &mut hs, 0x64), "the call is out");
    h.hg.state.test_menu_action = Some(crate::menu::MenuAction::LoadWorld(legacy.to_string(), crate::spawn_pref::SpawnPref::Default));
    h.hg.state.harness_frame();
    assert!(h.hg.state.online_join.is_none(), "the answer was taken in that frame");
    assert!(h.hg.state.remote_client.is_none(), "the client the landing attached was let go");
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(h.hg.state.mode, GameMode::Playing) {
        h.hg.state.harness_frame();
        assert!(Instant::now() < deadline, "{legacy} never opened");
    }
    assert_eq!(h.hg.state.world_name, legacy, "the world the player opened");
    assert!(h.hg.state.remote_client.is_none() && h.hg.state.persists_locally(), "opened as the player's own save");
    for _ in 0..120 {
        step(&mut h, Some((&mut hs, &mut host)));
    }
    let cell = build_above(&mut h);
    the_world_opened_is_kept(&mut h, legacy, cell);
    finish();
}

/// S11b, S12a-09 — the way home never makes a world, even when the world left goes after its check: Go back
/// is queued (the save is there), the folder is removed before the queued open runs, and the open is refused
/// with "Your world is in your world list." in the lobby: no live world, and no folder made again.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_way_home_never_makes_a_world_that_went_after_its_check() {
    let mut h = at_home("gate-vanish");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    ride_out(&mut h, &hub);
    until(&mut h, None, "the call goes out", |s| s.online_join.is_some());
    h.hg.state.travel_press = Some(ui::TravelPress::Cancel);
    h.hg.frames(1);
    assert!(h.hg.state.go_back_home(), "Go back is queued: the world is there at its check");
    let dir = crate::save::world_dir(&h.home);
    std::fs::remove_dir_all(&dir).expect("the world goes");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        h.hg.state.harness_frame();
        let s = &h.hg.state;
        let notice = match &s.mode {
            GameMode::Menu(m) => m.notice.clone(),
            _ => None,
        };
        if matches!(s.mode, GameMode::Playing) || notice.as_deref() == Some(gate_travel::IN_YOUR_LIST) {
            break;
        }
        assert!(Instant::now() < deadline, "the queued open never settled");
    }
    let s = &h.hg.state;
    assert!(s.live_world.is_none(), "no world is made");
    assert!(matches!(s.mode, GameMode::Menu(_)), "still in the lobby");
    assert!(!dir.exists(), "no folder made again");
    finish();
}

/// S11b, S12a-14 — the occupancy glue: a guest who joins the hosted home after the lamp was drawn green turns
/// the ride out red at the frame boundary (`GameState::host_side` reads the live hosted world's connections):
/// "You're hosting. Others are here.", and the host stays home (no leave, no Transit, no crossing, no call).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_guest_who_joins_after_the_lamp_keeps_the_host_home() {
    let mut h = at_home("gate-guest-late");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    host_home_online(&mut h, &hub);
    let guest = h.hg.state.hosted_server.as_mut().unwrap().attach_test_remote_with_binding(Some([0x63; 32]));
    crate::hosted_server::tests::send_signed_join_via(&guest, OTHER, Some([0x63; 32]), false);
    h.hg.hosted_ticks(1);
    let _seated = crate::test_integration::gate_join::outcome(&guest).seated();
    assert_eq!(h.hg.state.hosted_server.as_ref().unwrap().remote_connections(), 1, "a guest is here");
    ride_out(&mut h, &hub);
    let s = &h.hg.state;
    assert_eq!(s.toast.as_ref().map(|t| t.0.as_str()), Some(gate_travel::HOSTING_OTHERS), "the ride says why");
    assert!(matches!(s.mode, GameMode::Playing) && s.world_name == h.home, "the host stays home");
    assert!(s.transit.is_none() && s.crossing.is_none(), "no Transit and no crossing");
    assert!(s.online_prep.is_none() && s.online_join.is_none(), "no call");
    drop(guest);
    finish();
}

/// S11b, S12a-14 (R19) — the occupancy glue for screen seats: a second screen seat seated in the home world
/// after the lamp was drawn green turns the ride out red at the frame boundary (`GameState::host_side` reads
/// the live seat count): "Your guests on this screen would be left behind.", and the rider stays home (no
/// leave, no Transit, no crossing, no call).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_screen_seat_that_joins_after_the_lamp_keeps_the_rider_home() {
    let mut h = at_home("gate-seat-late");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    assert!(h.hg.state.host_lamp(h.keystone).is_ok(), "the lamp is green with one seat");
    let p0 = h.hg.state.players[0].player.pos;
    assert_eq!(h.hg.state.add_local_seat(p0 + glam::Vec3::new(2.0, 0.0, 0.0)), 1, "a second seat joins");
    ride_out(&mut h, &hub);
    let s = &h.hg.state;
    assert_eq!(s.toast.as_ref().map(|t| t.0.as_str()), Some(gate_travel::SCREEN_GUESTS), "the ride says why");
    assert!(matches!(s.mode, GameMode::Playing) && s.world_name == h.home, "the rider stays home");
    assert_eq!(s.players.len(), 2, "with the seat beside them");
    assert!(s.transit.is_none() && s.crossing.is_none(), "no Transit and no crossing");
    assert!(s.online_prep.is_none() && s.online_join.is_none(), "no call");
    finish();
}

/// S11b (R19(1)) — the player at home leaves to the lobby and asks to host their world online: the lobby's
/// preparation, its relay stood in for. Returns the preparation's result sender when `later` (it finishes
/// when the test says so), else the preparation has already finished.
fn host_from_the_lobby(h: &mut Home, hub: &crate::rendezvous::relay_client::FakeRelayHub, later: bool) -> Option<std::sync::mpsc::Sender<Result<crate::online_prep::OnlinePrep, String>>> {
    assert!(h.hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby), "the leave saves");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !matches!(h.hg.state.mode, GameMode::Menu(_)) {
        h.hg.state.harness_frame();
        assert!(Instant::now() < deadline, "never reached the lobby");
    }
    let intent = crate::online_prep::OnlineIntent::Host { folder: h.home.clone() };
    let (prep, tx) = if later {
        let (prep, tx) = crate::online_prep::PendingPrep::finishing_later_for_test(intent);
        (prep, Some(tx))
    } else {
        (crate::online_prep::PendingPrep::finished_for_test(intent, Ok(finished_prep())), None)
    };
    h.hg.state.online_prep = Some(prep.owned_by(Some(persona_of(RIDER)), crate::signet::native_signer::generation()));
    h.hg.state.test_relay = Some(Box::new(hub.client()));
    tx
}

/// Nothing is hosted in or for the world opened from the list: no online host or preparation, no hosted world
/// staged, and the world being played is the one opened.
fn nothing_hosted_in(h: &Home, name: &str) {
    let s = &h.hg.state;
    assert!(s.online_host.is_none(), "no online host started under the world opened");
    assert!(s.online_prep.is_none(), "no preparation is left");
    assert!(s.pending_online_world.is_none(), "no hosted world staged");
    assert_eq!(s.world_name, name, "the world played is the one opened");
}

/// S11b (R19(1)) — a Host preparation the lobby started that finishes after the player opened another world
/// from the list never reaches `start_online_host`: it belongs to the lobby it was started from, as a join
/// does (S12a-08). Nothing is hosted, and the world opened is saved on its saving leave.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_host_prepared_after_another_world_opened_never_starts() {
    let mut h = at_home("host-late");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let tx = host_from_the_lobby(&mut h, &hub, true).expect("a preparation still under way");
    let other = "host-late-other";
    open_from_the_list(&mut h, other);
    let _ = tx.send(Ok(finished_prep()));
    for _ in 0..30 {
        step(&mut h, None);
    }
    nothing_hosted_in(&h, other);
    let cell = build_above(&mut h);
    the_world_opened_is_kept(&mut h, other, cell);
    finish();
}

/// S11b (R19(1)) — the Host preparation finishes in the very frame the player opens another world from the
/// list: the player's press wins, and the online host started for the lobby's world is let go before the
/// world opened opens.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_host_ready_as_a_world_is_opened_is_let_go() {
    let mut h = at_home("host-same-frame");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    assert!(host_from_the_lobby(&mut h, &hub, false).is_none());
    let other = "host-same-frame-other";
    h.hg.state.test_menu_action = Some(crate::menu::MenuAction::LoadWorld(other.to_string(), crate::spawn_pref::SpawnPref::Default));
    h.hg.state.harness_frame();
    assert!(h.hg.state.online_prep.is_none(), "the preparation was taken in that frame");
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(h.hg.state.mode, GameMode::Playing) {
        h.hg.state.harness_frame();
        assert!(Instant::now() < deadline, "{other} never opened");
    }
    for _ in 0..30 {
        step(&mut h, None);
    }
    nothing_hosted_in(&h, other);
    let cell = build_above(&mut h);
    the_world_opened_is_kept(&mut h, other, cell);
    finish();
}

/// S11b G3b (R19(1), Host Game path) — the Host preparation for the lobby's world finishes in the very frame the
/// player presses Host Game for another world. The press wins: the online host started for the lobby's world is let
/// go (compared against the world it hosts, before Host Game names the world opened), the hosted world is the
/// pressed world's Fray room, and the abandoned invitation never reaches the clipboard.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_host_ready_as_host_game_is_pressed_for_another_world_is_let_go() {
    let mut h = at_home("host-game-same-frame");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    assert!(host_from_the_lobby(&mut h, &hub, false).is_none());
    let other = "host-game-same-frame-other";
    h.hg.state.test_fray_loopback = true;
    h.hg.state.test_menu_action = Some(crate::menu::MenuAction::HostWorld(other.to_string()));
    h.hg.state.harness_frame();
    assert!(h.hg.state.online_prep.is_none(), "the preparation was taken in that frame");
    assert!(h.hg.state.online_host.is_none(), "the online host started for the lobby's world was let go");
    assert!(h.hg.state.test_copied.is_empty(), "the abandoned invitation never reached the clipboard: {:?}", h.hg.state.test_copied);
    let deadline = Instant::now() + Duration::from_secs(180);
    while !matches!(h.hg.state.mode, GameMode::Playing) {
        h.hg.state.harness_frame();
        assert!(Instant::now() < deadline, "{other} never opened");
    }
    for _ in 0..30 {
        step(&mut h, None);
    }
    nothing_hosted_in(&h, other);
    let s = &h.hg.state;
    assert!(s.hosted_server.as_ref().is_some_and(|server| server.fray_room().is_some()), "the world opened is hosted in its own Fray room");
    assert!(s.test_copied.is_empty(), "nothing was copied: {:?}", s.test_copied);
    finish();
}

/// The ride out's first half: the cart rolled over the run-up until the line's trigger is queued (the tick's cart
/// event), and NOT yet acted on: the frame that acts on it (`act_on_gate_trigger`) has not run.
fn queue_the_ride_out(h: &mut Home, hub: &crate::rendezvous::relay_client::FakeRelayHub) {
    let s = &mut h.hg.state;
    let id = send_cart(&mut s.ecs, &mut s.world, &mut s.players[0].ride, h.keystone);
    s.players[0].riding = Some(id);
    s.test_prep = Some(Ok(finished_prep()));
    s.test_relay = Some(Box::new(hub.client()));
    for _ in 0..400 {
        let _ = h.hg.logical_ticks(1);
        if h.hg.state.gate_trigger.is_some() {
            break;
        }
    }
    assert!(h.hg.state.gate_trigger.is_some(), "the ride over the run-up queues the line's trigger");
}

/// The rider stayed home with `why` said: no leave, no Transit, no crossing, no call.
fn kept_home(h: &Home, why: &str) {
    let s = &h.hg.state;
    assert_eq!(s.toast.as_ref().map(|t| t.0.as_str()), Some(why), "the ride says why");
    assert!(matches!(s.mode, GameMode::Playing) && s.world_name == h.home, "the rider stays home");
    assert!(s.transit.is_none() && s.crossing.is_none(), "no Transit and no crossing");
    assert!(s.online_prep.is_none() && s.online_join.is_none(), "no call");
}

/// S11b G2, S12a-14 — a guest who joins the hosted home between the queued cart event and the frame that acts
/// on it (the lamp green at the event) keeps the host home: departure asks the live hosted world again.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_guest_who_joins_between_the_cart_event_and_departure_keeps_the_host_home() {
    let mut h = at_home("gate-guest-between");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    host_home_online(&mut h, &hub);
    assert_eq!(h.hg.state.hosted_server.as_ref().unwrap().remote_connections(), 0, "nobody here yet");
    queue_the_ride_out(&mut h, &hub);
    assert!(h.hg.state.host_lamp(h.keystone).is_ok(), "the lamp is green at the cart event");
    let guest = h.hg.state.hosted_server.as_mut().unwrap().attach_test_remote_with_binding(Some([0x65; 32]));
    crate::hosted_server::tests::send_signed_join_via(&guest, OTHER, Some([0x65; 32]), false);
    h.hg.hosted_ticks(1);
    let _seated = crate::test_integration::gate_join::outcome(&guest).seated();
    assert_eq!(h.hg.state.hosted_server.as_ref().unwrap().remote_connections(), 1, "a guest is here");
    assert!(h.hg.state.gate_trigger.is_some(), "the trigger is still queued: departure has not run");
    h.hg.frames(1);
    kept_home(&h, gate_travel::HOSTING_OTHERS);
    drop(guest);
    finish();
}

/// S11b G2, S12a-14 (R19) — a second screen seat seated between the queued cart event and the frame that acts on
/// it keeps the rider home: departure asks the live seat count again.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_screen_seat_that_joins_between_the_cart_event_and_departure_keeps_the_rider_home() {
    let mut h = at_home("gate-seat-between");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    queue_the_ride_out(&mut h, &hub);
    assert!(h.hg.state.host_lamp(h.keystone).is_ok(), "the lamp is green at the cart event");
    let p0 = h.hg.state.players[0].player.pos;
    assert_eq!(h.hg.state.add_local_seat(p0 + glam::Vec3::new(2.0, 0.0, 0.0)), 1, "a second seat joins");
    assert!(h.hg.state.gate_trigger.is_some(), "the trigger is still queued: departure has not run");
    h.hg.frames(1);
    kept_home(&h, gate_travel::SCREEN_GUESTS);
    finish();
}

// ── S12f: a joiner rides on across three worlds (spec B §5, "As built (S12d)") ──

/// The third host's persona: the far host's Kin contact, and the rider's.
pub(super) const ONWARD: [u8; 32] = [0x6F; 32];

/// The third host C: a lending `HostedServer` whose own seat is ONWARD, with the rider and the far host B
/// (OTHER) Kin contacts in its book and its one arch, at the far arch's cell, naming B: the line a rider coming
/// on from B's world arrives by. Returns the keystone.
pub(super) fn onward_host(name: &str) -> (crate::hosted_server::HostedServer, crate::sim_lend::OwnedSimParts, Cell) {
    let (mut hs, mut host) = start_lent(name);
    hs.server.players[0].verified_pubkey = Some(persona_of(ONWARD));
    let book = [contact(RIDER, Tier::Kin), contact(OTHER, Tier::Kin)];
    push(&mut hs, &book, known());
    let keystone = build_arch(&mut host.world, (30, 120, -13));
    set_line(&mut host.world, keystone, OTHER, &book);
    (hs, host, keystone)
}

/// Steps of the joined client and the host it is joined to until the client has been told (packet 83) a line
/// at `keystone` whose tag is `dest`'s under the connection's salt: what its lamp and its ride check read.
fn until_told_line(
    h: &mut Home,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    keystone: Cell,
    dest: [u8; 32],
) {
    until(h, Some((&mut *hs, &mut *host)), "the joiner is told the line under its connection's salt", |s| {
        s.remote_client.as_ref().is_some_and(|c| {
            let g = c.remote_gates();
            g.salt() != [0; 32] && g.tag_at(keystone) == Some((g.salt(), crate::gates_wire::dest_tag(&g.salt(), &persona_of(dest))))
        })
    });
}

/// The joined rider's far seat on `hs` is sent over the run-up of the arch at `keystone` by a cart; steps
/// until its client holds the authority's word of the ride (packet 84, not yet acted on). Returns it, with
/// the connection's salt as the authority keeps it. The network edges of whatever crossing follows are stood
/// in for first (a finished preparation, the fake relay).
fn ride_far_arch(
    h: &mut Home,
    hub: &crate::rendezvous::relay_client::FakeRelayHub,
    hs: &mut crate::hosted_server::HostedServer,
    host: &mut crate::sim_lend::OwnedSimParts,
    keystone: Cell,
    slot: usize,
) -> (crate::gates_wire::GateEnteredPacket, [u8; 32]) {
    let salt = hs.gate_salt_for_test(slot);
    h.hg.state.test_prep = Some(Ok(finished_prep()));
    h.hg.state.test_relay = Some(Box::new(hub.client()));
    h.hg.state.toast = None;
    send_far_cart(hs, host, keystone, slot);
    let deadline = Instant::now() + CROSSING_DEADLINE;
    loop {
        step(h, Some((&mut *hs, &mut *host)));
        if let Some(told) = h.hg.state.remote_client.as_ref().and_then(|c| c.gate_entered_for_test()) {
            return (*told, salt);
        }
        assert!(Instant::now() < deadline, "the far host never told the ride");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Lent ticks of `hs` until the rider's connection there has gone.
fn rider_left(hs: &mut crate::hosted_server::HostedServer, host: &mut crate::sim_lend::OwnedSimParts, why: &str) {
    for _ in 0..200 {
        if hs.remote_connections() == 0 {
            break;
        }
        host.lend_tick(hs);
    }
    assert_eq!(hs.remote_connections(), 0, "{why}");
}

/// A ride on (S12d) as the joined client acts on it: the ordinary joined leave, a joiner's Transit (no home
/// world, came from `from`, to `to`), the Travelling screen, and a contact call to `to` as a Gate crossing.
fn rides_on(h: &mut Home, from: [u8; 32], to: [u8; 32]) {
    // Fix round 2 (R1-M3): the player is asked first, and nothing leaves before the press.
    until(h, None, "the rider is asked to ride on", |s| s.far_ride_ask.open().is_some());
    {
        let s = &h.hg.state;
        // Still joined, nothing called and nothing under way. A rider who rode out of its own world still has
        // that ride's Transit (its way home) here; what must not exist yet is the ride on's.
        assert!(
            s.remote_client.is_some()
                && s.online_join.is_none()
                && s.crossing.is_none()
                && s.transit.as_ref().is_none_or(|t| t.far_host != persona_of(to)),
            "nothing left before the press"
        );
    }
    std::thread::sleep(gate_travel::FAR_RIDE_ARM + Duration::from_millis(50));
    painted_until(&mut h.hg.state, &[gate_travel::RIDE_ON]);
    click(&mut h.hg.state, gate_travel::RIDE_ON);
    until(h, None, "the ride on calls the next host", |s| s.online_join.is_some());
    let s = &h.hg.state;
    assert!(s.remote_client.is_none() && matches!(s.mode, GameMode::Menu(_)), "the joined world was left");
    assert_ne!(s.toast.as_ref().map(|t| t.0.as_str()), Some(gate_travel::NOBODY_DOWN_THE_LINE), "the rider's own check let it ride");
    let t = s.transit.as_ref().expect("a joiner's Transit");
    assert_eq!((t.home_world.as_deref(), t.came_from, t.far_host), (None, Some(persona_of(from)), persona_of(to)), "a joiner's Transit");
    assert!(matches!(s.crossing, Some(Crossing::Underway { .. })), "under way");
    assert!(s.online_join.as_ref().is_some_and(|(j, _)| j.via_gate()), "a Gate crossing");
}

/// What a landed ride on leaves: joined to `to`, no Transit (a joiner's ends on landing), no Go back, and the
/// home line the first ride out wrote still on disk.
fn landed_on(h: &mut Home, to: [u8; 32]) {
    let path = crate::home_lines::current_path().expect("a signed-in persona's file");
    let s = &mut h.hg.state;
    assert_eq!(s.joined_host.as_ref().map(|j| j.persona), Some(persona_of(to)), "joined to the host the line named");
    assert!(s.transit.is_none(), "a joiner's Transit ends on landing");
    assert!(!s.go_back_home(), "a joiner has no Go back");
    assert_eq!(
        crate::home_lines::home_at(&path, &persona_of(OTHER)).map(|l| l.world).as_deref(),
        Some(h.home.as_str()),
        "the home line the ride out wrote survives the ride on"
    );
}

/// S12d (spec B §5, "As built (S12d)"), three worlds through the real GameState. The rider (host of world A)
/// rides out of A to B (OTHER) and stands in B. B retargets its line to C (ONWARD), a Kin contact of the
/// rider's: the rider's client is told the line by tag (packet 83) and draws the lamp green; the ride through
/// B's arch is told with the lamp `Lit` and the tag of C under the connection's salt (packet 84, judged at the
/// ride); the client leaves B by the ordinary leave and rides on, with a joiner's Transit (no home world, came
/// from B), and lands in C in the arrival cart of C's arch naming B (`arriving_from`), the Transit ended. The
/// way home as built: a joiner has no Go back, and coming back is the same rule the other way, so the ride
/// through C's arch (naming B) rides on to B, landing at B's arch naming C; then, B's line naming the rider
/// again, the ride through it is the way home from the home line kept on disk, reopening A locally.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joiner_rides_on_across_three_worlds() {
    let mut h = at_home("gate-three");
    // The rider's book: B and C, both Kin with a runtime key.
    let mirror = crate::contacts::current_mirror_path().expect("a contacts mirror");
    crate::contacts::save_mirror(&mirror, &[contact(OTHER, Tier::Kin), contact(ONWARD, Tier::Kin)]).expect("write the mirror");
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    let (mut hs, mut host, b_keystone) = far_host("gate-three-b");
    let b_book = [contact(RIDER, Tier::Kin), contact(ONWARD, Tier::Kin)];
    push(&mut hs, &b_book, known());
    let (mut cs, mut chost, c_keystone) = onward_host("gate-three-c");

    // 1. A's host rides out of A and stands in B.
    let slot = cross_to_far(&mut h, &hub, &mut hs, &mut host, b_keystone, 0x41);

    // 2. B's line now runs to C: told by tag, the lamp green for the rider.
    set_line(&mut host.world, b_keystone, ONWARD, &b_book);
    until_told_line(&mut h, &mut hs, &mut host, b_keystone, ONWARD);
    let looks = h.hg.state.joiner_lamp_looks();
    assert_eq!(looks.get(&b_keystone), Some(&crate::gate_lamp::Look::Green), "the joiner's lamp at B's arch: {looks:?}");
    let (told, salt) = ride_far_arch(&mut h, &hub, &mut hs, &mut host, b_keystone, slot);
    assert_eq!(told.keystone(), b_keystone, "the ride is told at B's arch");
    assert_eq!(told.lamp(), gates::Lamp::Lit, "a line not naming the rider, as judged at the ride");
    assert_eq!(told.dest_tag, crate::gates_wire::dest_tag(&salt, &persona_of(ONWARD)), "the tag of C under the connection's salt");
    rides_on(&mut h, OTHER, ONWARD);
    rider_left(&mut hs, &mut host, "B saw the rider leave");

    // 3. Landed in C, in the cart of C's arch naming B.
    let c_slot = arrive_at(&mut h, &mut cs, &mut chost, c_keystone, 0x42, ("Onward world", ONWARD));
    landed_on(&mut h, ONWARD);

    // 4. The way home as built: the same rule the other way, a ride on through C's arch naming B ...
    let (told, salt) = ride_far_arch(&mut h, &hub, &mut cs, &mut chost, c_keystone, c_slot);
    assert_eq!((told.keystone(), told.lamp()), (c_keystone, gates::Lamp::Lit), "C's line, not naming the rider");
    assert_eq!(told.dest_tag, crate::gates_wire::dest_tag(&salt, &persona_of(OTHER)), "the tag of B under C's salt");
    rides_on(&mut h, ONWARD, OTHER);
    rider_left(&mut cs, &mut chost, "C saw the rider leave");
    let b_again = arrive_at(&mut h, &mut hs, &mut host, b_keystone, 0x43, ("Far world", OTHER));
    landed_on(&mut h, OTHER);

    // ... and home from B by the line naming the rider: the home line on disk reopens A, locally.
    set_line(&mut host.world, b_keystone, RIDER, &b_book);
    let (told, _) = ride_far_arch(&mut h, &hub, &mut hs, &mut host, b_keystone, b_again);
    assert_eq!(told.lamp(), gates::Lamp::LitForYou, "the line names the rider: the way home");
    until(&mut h, Some((&mut hs, &mut host)), "the way home reopens the world left", |s| {
        matches!(s.mode, GameMode::Playing) && s.remote_client.is_none() && s.world_name.starts_with("gate-home-")
    });
    reopened_home_locally(&h, "home from the third world's round");
    rider_left(&mut hs, &mut host, "B saw the rider leave for home");
    finish();
}
