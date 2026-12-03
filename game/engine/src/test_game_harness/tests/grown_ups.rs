//! Tier 3 S10a (G4a, G4b-2): the grown-ups surfaces and the household's game-loop wiring in real
//! frames. Their rules and draw code are tested without a GPU (`admin_page_tests.rs`,
//! `hosting_panel_tests.rs`, `chat_rules_tests.rs`, `join_rules`); these drive the game's own
//! frame, where each surface reads the files, the signed-in persona and the world the game holds.
//!
//! Lobby and pause-menu frames go through `GameState::harness_frame` (the idle-frame cap would
//! otherwise skip their egui pass). The household files, the signed-in owner, the sign-in status
//! and the visit are process-wide: run these one at a time (`--test-threads=1`).
use super::*;
use crate::admin::{AdminPaths, Body, HouseholdStore, Request};
use crate::capability::{Capability, GrantScope, Limit};
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope};
use nostr::{Keys, ToBech32};
use std::time::{Duration, Instant};

const SAM: &str = "Sam";
const LOOK_ALIKE: &str = "S\u{0430}m";

/// The household files and the claim question's mark on this process's test data root.
fn clear_household() {
    let profile = crate::data_dir::profile_dir();
    for f in ["admin.json", "grants.json", "admin_session.json", "household.lock", "claim_question_asked"] {
        let _ = std::fs::remove_file(profile.join(f));
    }
    crate::persona_gate::take_pending_ask();
}

fn finish() {
    crate::native_signin::reset();
    crate::signet::native_signer::clear_owner();
    let _ = std::fs::remove_file(crate::signet::native_signer::session_path());
    clear_household();
}

/// Sign `me` in the way a QR pairing leaves it: a scoped play session on disk, and the owner bound
/// to that session (the household watch signs out a binding with no session behind it). Call it
/// after the game is created, so its start-up restore never dials the session's (made-up) signer.
fn sign_in_as(me: &nostr::PublicKey) {
    use crate::signet::native_signer as ns;
    let session = signet_nip46_client::PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
        scope: Some(ns::play_scope()),
    };
    // Review fix D-R25: as a sign-in writes it, the session records whose it is.
    ns::save_owned_session_to(&ns::session_path(), &session, &me.to_hex()).expect("write the session");
    ns::bind_owner_for_test(&me.to_hex());
}

fn contact(pubkey: [u8; 32], name: &str, tier: Tier) -> Contact {
    Contact {
        pubkey,
        display_name: Some(name.to_string()),
        tier,
        scope: Scope::Own,
        runtime_pubkey: None,
        added_via: AddedVia::Paste,
        added_at: 0,
        last_joined: None,
    }
}

/// Sign a fresh persona in and give it a Sam and a look-alike of Sam among its contacts; returns
/// the persona's key and theirs.
fn sign_in_knowing_two_sams() -> (nostr::PublicKey, [u8; 32], [u8; 32]) {
    isolate_saves();
    let (sam, other) = (Keys::generate().public_key().to_bytes(), Keys::generate().public_key().to_bytes());
    let me = Keys::generate().public_key();
    sign_in_as(&me);
    let path = crate::contacts::current_mirror_path().expect("a signed-in persona has a contacts mirror");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    crate::contacts::save_mirror(&path, &[contact(sam, SAM, Tier::Kin), contact(other, LOOK_ALIKE, Tier::Kith)])
        .expect("write the mirror");
    (me, sam, other)
}

/// Sign a fresh persona in (a player who is not an admin); returns its key.
fn sign_in_a_child() -> nostr::PublicKey {
    let child = Keys::generate().public_key();
    sign_in_as(&child);
    child
}

/// A computer an admin claimed, and the admin's phone that signs its records.
struct Grownup {
    store: HouseholdStore,
    install: String,
    admin: Keys,
    at: u64,
}

impl Grownup {
    fn claims_this_computer() -> Grownup {
        let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
        let install = store.install_id();
        let mut g = Grownup { store, install, admin: Keys::generate(), at: crate::keeps::unix_now() };
        g.sign(Body::AdminClaim { ask_each_time: false });
        g
    }

    /// Approve one of `who`'s contacts: `who` may play with them.
    fn approve_contact(&mut self, who: nostr::PublicKey, contact: [u8; 32]) -> nostr::EventId {
        let contact = nostr::PublicKey::from_slice(&contact).expect("a contact's key");
        self.sign(Body::Approve { subject: who, contact: Some(contact) })
    }

    fn sign(&mut self, body: Body) -> nostr::EventId {
        self.at += 1;
        // Built against the household as it stands, as the admin page builds it (a revoke of a
        // grant names its line; a limits record names the set it replaces).
        let request = self.store.household().request(&self.install, self.at, body);
        let ev = crate::admin::test_rig::sign_with(&self.admin, &request);
        let id = ev.id;
        self.store.add_record(ev).expect("the record is kept");
        id
    }

    /// "May play here": a yes for `who` (without one, the household watch signs a player who is
    /// not an admin out of an administered machine).
    fn approve(&mut self, who: nostr::PublicKey) -> nostr::EventId {
        self.sign(Body::Approve { subject: who, contact: None })
    }

    /// "Turn on" a whole-computer permission, always.
    fn turn_on(&mut self, cap: Capability) -> nostr::EventId {
        let body = crate::admin_page::grant_body(self.store.household(), None, cap, GrantScope::Standing)
            .expect("the page offers this line");
        self.sign(body)
    }

    /// Tick (or untick) one of `who`'s limits.
    fn toggle_limit(&mut self, who: nostr::PublicKey, limit: Limit) {
        let body = crate::admin_page::limits_toggled(self.store.household(), Some(who), limit);
        self.sign(body);
    }
}

fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

fn painted(state: &crate::GameState) -> Vec<String> {
    texts(&state.renderer.egui.last_shapes).into_iter().map(|(t, _)| t).collect()
}

fn shows(seen: &[String], want: &str) -> bool {
    seen.iter().any(|t| t.contains(want))
}

/// Run frames until every line in `want` is painted (or give up); the last frame's text.
fn frames_until(state: &mut crate::GameState, want: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..60 {
        state.harness_frame();
        seen = painted(state);
        if want.iter().all(|w| shows(&seen, w)) {
            break;
        }
    }
    seen
}

/// Run frames until `done` holds or `secs` of wall-clock time pass (the household watch looks at
/// the files every 500 ms, and its first look only records what it saw).
fn frames_for(state: &mut crate::GameState, secs: u64, mut done: impl FnMut(&crate::GameState) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        state.harness_frame();
        if done(state) {
            return true;
        }
    }
    false
}

/// Let the household watch take its first look (what it sees then is not a change).
fn settle_watch(state: &mut crate::GameState) {
    let until = Instant::now() + Duration::from_millis(700);
    while Instant::now() < until {
        state.harness_frame();
    }
}

/// Press and release the primary button on the painted text `label` (two frames).
fn click(state: &mut crate::GameState, label: &str) {
    let rect = texts(&state.renderer.egui.last_shapes)
        .into_iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r)
        .unwrap_or_else(|| panic!("{label:?} is painted: {:?}", painted(state)));
    let at = rect.center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    state.renderer.egui.headless_events.extend([egui::Event::PointerMoved(at), button(true)]);
    state.harness_frame();
    state.renderer.egui.headless_events.push(button(false));
    state.harness_frame();
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::default() }
}

fn lobby() -> crate::GameState {
    let mut state = pollster::block_on(crate::GameState::new_headless(1280, 720));
    state.graphics.online_relays = Vec::new();
    let mut menu = crate::menu::MenuState::new();
    // A lobby page that draws at once (the home page waits for its opening).
    menu.go(crate::menu::LobbyPage::PlayTogether);
    state.mode = GameMode::Menu(Box::new(menu));
    state.contacts_dirty = true;
    state
}

fn notice(state: &crate::GameState) -> Option<String> {
    match &state.mode {
        GameMode::Menu(menu) => menu.notice.clone(),
        _ => None,
    }
}

fn toast(state: &crate::GameState) -> Option<String> {
    state.toast.as_ref().map(|(t, _)| t.clone())
}

// ─── The harness itself ──────────────────────────────────────────────────

/// The G4b-2 root cause, kept as a regression: a lobby frame with Settings open paints Settings'
/// own text (it used to read the last pass that ran: the lobby's, then a blank sizing pass).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_lobby_settings_paints_its_own_text() {
    isolate_saves();
    let mut state = lobby();
    let seen = frames_until(&mut state, &["Play together".to_string()]);
    assert!(shows(&seen, "Play together"), "the lobby page: {seen:?}");
    if let GameMode::Menu(menu) = &mut state.mode {
        menu.show_settings = true;
    }
    state.settings_panel.open = true;
    let want = ["Settings".to_string(), "Preset: ".to_string()];
    let seen = frames_until(&mut state, &want);
    for w in &want {
        assert!(shows(&seen, w), "lobby Settings in the real frame shows {w:?}: {seen:?}");
    }
    assert!(!shows(&seen, "Play together"), "the lobby page is not drawn under Settings: {seen:?}");
}

// ─── The grown-ups page and the sign-in prompt (G4a, D-G4a-3 revised) ────

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_grown_ups_page_shows_an_ask_with_its_look_alike_and_check_words() {
    clear_household();
    let mut state = lobby();
    let (me, _sam, other) = sign_in_knowing_two_sams();
    // An admin claimed this computer (the persona signed in may play here); a persona called
    // "Sаm" asked to play here.
    let mut g = Grownup::claims_this_computer();
    g.approve(me);
    let subject = nostr::PublicKey::from_slice(&other).unwrap();
    let ask = Request::new(&g.install, crate::keeps::unix_now() + 1, Body::Approve { subject, contact: None });
    crate::persona_gate::ask(ask.clone());

    if let GameMode::Menu(menu) = &mut state.mode {
        menu.show_settings = true;
    }
    state.settings_panel.open = true;
    state.settings_panel.admin_open = true;
    state.settings_panel.admin.paired_for_test(g.admin.public_key());
    let look_alike = format!("{LOOK_ALIKE}: {}", crate::look_alike::sentence(SAM, &other));
    let want = [crate::admin_ui::WAITING.to_string(), ask.sentence(), look_alike.clone(), crate::admin_ui::REVIEW.to_string()];
    let seen = frames_until(&mut state, &want);
    for w in &want {
        assert!(shows(&seen, w), "the page in the real lobby frame shows {w:?}: {seen:?}");
    }

    // Review: the confirmation, with the look-alike line and the check words, before any signing.
    state.settings_panel.admin.show_ask(ask.clone());
    let want = [
        crate::admin_ui::CONFIRM_HEADING.to_string(),
        look_alike,
        format!("{}: {}", crate::admin_ui::CHECK_WORDS, ask.check_phrase()),
        crate::admin_ui::SIGN.to_string(),
    ];
    let seen = frames_until(&mut state, &want);
    state.settings_panel.admin.decline();
    finish();
    for w in &want {
        assert!(shows(&seen, w), "the confirmation shows {w:?}: {seen:?}");
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_sign_in_prompt_shows_the_asking_key_in_full_and_no_look_alike_line() {
    clear_household();
    // The lobby's book holds a Sam and a "Sаm": the prompt still compares nothing (a refused
    // persona carries no name), it shows the key and says to check it.
    let mut state = lobby();
    let (_me, _sam, other) = sign_in_knowing_two_sams();
    let subject = nostr::PublicKey::from_slice(&other).unwrap();
    let ask = Request::new("an-install", crate::keeps::unix_now(), Body::Approve { subject, contact: None });
    // The status first, so the dialog never starts a pairing of its own.
    crate::native_signin::show_needs_approval(ask.clone());

    if let GameMode::Menu(menu) = &mut state.mode {
        menu.dialog = crate::menu::MenuDialog::SignIn { paste_uri: String::new(), show_paste: false };
    }
    let npub = subject.to_bech32().unwrap();
    let want = [
        crate::persona_gate::NEEDS_YES.to_string(),
        ask.sentence(),
        npub.clone(),
        crate::persona_gate::CHECK_THIS_KEY.to_string(),
    ];
    let seen = frames_until(&mut state, &want);
    finish();
    for w in &want {
        assert!(shows(&seen, w), "the sign-in prompt shows {w:?}: {seen:?}");
    }
    assert!(seen.iter().any(|t| t == &npub), "the full npub is its own line: {seen:?}");
    let look_alike = crate::look_alike::sentence(SAM, &other);
    assert!(!shows(&seen, &look_alike), "no look-alike line on the sign-in prompt: {seen:?}");
}

// ─── The claim question (D-G4a-2) ────────────────────────────────────────

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_claim_question_is_asked_once_and_never_on_an_administered_machine_or_a_guest_seat() {
    isolate_saves();
    clear_household();
    let question = [crate::admin_ui::CLAIM_PROMPT.to_string(), crate::admin_ui::SET_UP.to_string(), crate::admin_ui::NOT_NOW.to_string()];
    let lobby_line = "Play together".to_string();

    // A guest seat (signed out) on a machine with no admin: the lobby, no question.
    let mut state = lobby();
    settle_watch(&mut state);
    let seen = painted(&state);
    assert!(shows(&seen, &lobby_line), "the lobby is drawn: {seen:?}");
    assert!(!shows(&seen, crate::admin_ui::CLAIM_PROMPT), "never asked of a guest seat: {seen:?}");

    // A sign-in on that machine: asked, in the lobby frame.
    sign_in_a_child();
    let seen = frames_until(&mut state, &question);
    for w in &question {
        assert!(shows(&seen, w), "the claim question shows {w:?}: {seen:?}");
    }
    // "Not now": the window goes and "asked" is recorded.
    click(&mut state, crate::admin_ui::NOT_NOW);
    let seen = frames_until(&mut state, &[lobby_line.clone()]);
    assert!(shows(&seen, &lobby_line) && !shows(&seen, crate::admin_ui::CLAIM_PROMPT), "answered, it goes: {seen:?}");
    assert!(crate::admin_page::claim_asked_path().exists(), "the answer is recorded");

    // The next game, the next sign-in: not asked again.
    crate::signet::native_signer::clear_owner();
    let mut state = lobby();
    sign_in_a_child();
    settle_watch(&mut state);
    let seen = painted(&state);
    assert!(shows(&seen, &lobby_line), "the lobby is drawn: {seen:?}");
    assert!(!shows(&seen, crate::admin_ui::CLAIM_PROMPT), "asked once only: {seen:?}");

    // Never answered, another game: "Set up" opens lobby Settings at the grown-ups page.
    crate::signet::native_signer::clear_owner();
    let _ = std::fs::remove_file(crate::admin_page::claim_asked_path());
    let mut state = lobby();
    sign_in_a_child();
    let seen = frames_until(&mut state, &question);
    assert!(shows(&seen, crate::admin_ui::SET_UP), "asked again until answered: {seen:?}");
    click(&mut state, crate::admin_ui::SET_UP);
    let settings = matches!(&state.mode, GameMode::Menu(m) if m.show_settings);
    assert!(settings && state.settings_panel.admin_open, "Set up opens the grown-ups page");
    assert!(crate::admin_page::claim_asked_path().exists(), "the answer is recorded");

    // An administered machine, never answered, a player with a yes who stays signed in: not asked.
    crate::signet::native_signer::clear_owner();
    let _ = std::fs::remove_file(crate::admin_page::claim_asked_path());
    let mut g = Grownup::claims_this_computer();
    let mut state = lobby();
    let child = sign_in_a_child();
    g.approve(child);
    settle_watch(&mut state);
    let seen = painted(&state);
    let owner = crate::save::current_owner_pubkey();
    finish();
    assert_eq!(owner, Some(child.to_hex()), "control: still signed in");
    assert!(shows(&seen, &lobby_line), "the lobby is drawn: {seen:?}");
    assert!(!shows(&seen, crate::admin_ui::CLAIM_PROMPT), "never asked on an administered machine: {seen:?}");
}

// ─── The hosting panel (§7.7, decision 14) ───────────────────────────────

/// A world this machine hosts online (a lending host, an online host on a fake relay).
fn hosting_online(name: &str) -> HeadlessGame {
    let mut hg = HeadlessGame::boot_into_world(name);
    let seed = hg.state.biome_gen.seed;
    let hs = crate::hosted_server::HostedServer::start_host(
        1,
        name.to_string(),
        seed,
        4,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
        crate::hosted_server::HostWorld::Lent,
    )
    .expect("the lending host starts");
    hg.state.hosted_server = Some(hs);
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    hg.state.online_host = Some(crate::online_host::tests::a_host(&hub, Vec::new()).0);
    hg
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_hosting_panel_shows_the_worlds_rules_and_its_chat_level_only_tightens() {
    use crate::comms::CommsLevel;
    use crate::hosting_panel as hp;
    isolate_saves();
    clear_household();
    let name = format!("grown-ups-hosting-{:?}", std::thread::current().id());
    let mut hg = hosting_online(&name);
    hg.state.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    let view = hg.state.hosted_server.as_ref().unwrap().hosting_view();
    assert_eq!(view.chat, CommsLevel::Anyone, "a new world starts with no tightening");
    let want: Vec<String> = [
        "Hosting online",
        hp::SIGN_IN,
        view.sign_in_text(),
        hp::ALLOW_LIST,
        &view.allow_text(),
        hp::BLOCK_LIST,
        &view.block_text(),
        hp::CHAT_LEVEL,
        hp::chat_text(CommsLevel::Anyone),
        hp::chat_text(CommsLevel::Approved),
        hp::chat_text(CommsLevel::Blocked),
        crate::lan_ui::STANDING_DEEDS_LABEL,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let seen = frames_until(&mut hg.state, &want);
    for w in &want {
        assert!(shows(&seen, w), "the pause menu's hosting panel shows {w:?}: {seen:?}");
    }
    assert!(!shows(&seen, hp::CLOSED), "an open world: {seen:?}");

    // "contacts only": the world's level tightens, the row says so, and only "no chat" is offered.
    click(&mut hg.state, hp::chat_text(CommsLevel::Approved));
    let level = hg.state.hosted_server.as_ref().unwrap().hosting_view().chat;
    assert_eq!(level, CommsLevel::Approved, "the click tightened the world's chat level");
    let seen = frames_until(&mut hg.state, &[hp::chat_text(CommsLevel::Approved).to_string()]);
    assert!(!shows(&seen, hp::chat_text(CommsLevel::Anyone)), "never offered looser: {seen:?}");
    assert!(shows(&seen, hp::chat_text(CommsLevel::Approved)) && shows(&seen, hp::chat_text(CommsLevel::Blocked)), "{seen:?}");

    // Closed to joiners: the page says so.
    hg.state.hosted_server.as_mut().unwrap().close_to_joiners();
    let seen = frames_until(&mut hg.state, &[hp::CLOSED.to_string()]);
    assert!(shows(&seen, hp::CLOSED), "the closed line: {seen:?}");
    hg.state.online_host = None;
}

// ─── The household in the game loop (G3a, G3b) ──────────────────────────

/// A joined world let in by `arm` (a connection the test holds the server end of).
fn joined(hg: &mut HeadlessGame, arm: crate::join_rules::Arm) -> crate::transport::ChannelServerTransport {
    let (srv, client) = crate::transport::channel_pair();
    hg.state.remote_client = Some(crate::remote_client::RemoteClient::from_transport(
        Box::new(client),
        crate::remote_client::build_join_request_guest("Me", 0),
        None,
    ));
    hg.state.remote_client.as_mut().unwrap().set_visit(arm, crate::signet::native_signer::generation());
    srv
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_revoke_mid_visit_leaves_the_world_with_the_plain_line() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-visit-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    let lan = g.turn_on(Capability::LanPlay);
    assert_eq!(crate::join_rules::gate(crate::join_rules::Arm::LanRoom), Ok(()), "the visit goes ahead");
    let _srv = joined(&mut hg, crate::join_rules::Arm::LanRoom);
    settle_watch(&mut hg.state);
    assert!(matches!(hg.state.mode, GameMode::Playing) && hg.state.remote_client.is_some(), "control: still visiting");

    g.sign(crate::admin_page::revoke_body(lan));
    let left = frames_for(&mut hg.state, 5, |s| matches!(s.mode, GameMode::Menu(_)));
    let (left_notice, client) = (notice(&hg.state), hg.state.remote_client.is_some());
    finish();
    assert!(left, "the revoke ends the visit");
    assert!(!client, "the connection is gone");
    assert_eq!(left_notice.as_deref(), Some(crate::join_rules::VISIT_ENDED), "with the plain line");
}

/// Press a lobby action the way the menu does, and draw until the frame has taken it.
fn act(state: &mut crate::GameState, action: crate::menu::MenuAction) {
    state.test_menu_action = Some(action);
    let deadline = Instant::now() + Duration::from_secs(30);
    while state.test_menu_action.is_some() {
        state.harness_frame();
        assert!(Instant::now() < deadline, "the lobby never took the action");
    }
}

/// A room in "Games on this network" at `silent`, a socket the test holds that never answers (so
/// a join to it stays connecting until QUIC gives up).
fn a_lan_room(silent: &std::net::UdpSocket) -> decented_net::LanRoom {
    decented_net::LanRoom {
        name: "Ivy's World".to_string(),
        code: "KMTRWX".to_string(),
        player_count: 1,
        max_players: 4,
        addr: silent.local_addr().expect("the silent socket's address"),
        token: "00".repeat(16),
    }
}

/// Review fix (D-R3): a LAN join started from the menu and still connecting is cancelled by the
/// revoke, with the plain line, and never becomes a world.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_revoke_cancels_a_lan_join_still_connecting() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    let lan = g.turn_on(Capability::LanPlay);
    settle_watch(&mut state);
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").expect("a socket that never answers");
    act(&mut state, crate::menu::MenuAction::JoinLanRoom(a_lan_room(&silent)));
    assert!(state.fray_join.is_some(), "control: the LAN join is connecting");

    g.sign(crate::admin_page::revoke_body(lan));
    // The watch looks on the very next frame (it runs before the join is polled), so the join
    // cannot have failed by itself first: a join to nobody gives up within a second.
    state.household_watch.look_next_tick();
    state.harness_frame();
    let (stopped, said, client) = (state.fray_join.is_none(), notice(&state), state.remote_client.is_some());
    finish();
    assert!(stopped, "the revoke cancels the join");
    assert!(!client, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::VISIT_ENDED), "with the plain line");
}

/// An online join still preparing keeps running through a household change that does not touch it,
/// and is cancelled when the limit "play in other people's worlds" is ticked. The host is an
/// approved contact, so the preparation is allowed to begin with; the first half would fail if
/// every household change cancelled it.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_limit_cancels_an_online_join_still_preparing() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let (child, sam, _look_alike) = sign_in_knowing_two_sams();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    g.approve_contact(child, sam);
    // The sign-in above is a change the game asks every join about (D-R13): taken before the
    // preparation starts, as a real one would be.
    settle_watch(&mut state);
    assert!(
        crate::join_rules::gate(crate::join_rules::Arm::OnlineHost { host: sam }).is_ok(),
        "control: this player may join a contact's world",
    );
    state.online_prep = Some(crate::online_prep::PendingPrep::still_running_for_test(
        crate::online_prep::OnlineIntent::Join {
            host_runtime: sam,
            chosen_host: sam,
            bearer: None,
            invite: None,
            display_name: "Ivy".to_string(),
            relays: Vec::new(),
            via_gate: false,
        },
    ).owned_by(Some(child.to_bytes()), crate::signet::native_signer::generation()));
    settle_watch(&mut state);
    assert!(state.online_prep.is_some(), "control: the join is still preparing");

    // A change that has nothing to do with this join: LAN play turned on.
    g.turn_on(Capability::LanPlay);
    settle_watch(&mut state);
    let kept = state.online_prep.is_some();
    assert!(kept, "an unrelated household change leaves the preparation running");

    g.toggle_limit(child, Limit::PlayOthersWorlds);
    let stopped = frames_for(&mut state, 5, |s| s.online_prep.is_none());
    let said = toast(&state);
    finish();
    assert!(stopped, "the limit cancels the join");
    assert_eq!(said.as_deref(), Some(crate::join_rules::VISIT_ENDED), "with the plain line");
}

/// Review fix (D-R5): withdrawing "may play here" signs the child out and ends the visit, even
/// though the computer lets anybody play on the network (a signed-out seat would pass).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_withdrawing_may_play_here_ends_the_visit_whatever_the_computer_allows() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-yes-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    let yes = g.approve(child);
    g.turn_on(Capability::LanPlay);
    let _srv = joined(&mut hg, crate::join_rules::Arm::LanRoom);
    settle_watch(&mut hg.state);
    assert!(matches!(hg.state.mode, GameMode::Playing) && hg.state.remote_client.is_some(), "control: still visiting");

    g.sign(crate::admin_page::revoke_body(yes));
    let left = frames_for(&mut hg.state, 5, |s| matches!(s.mode, GameMode::Menu(_)));
    let (signed_out, client) = (crate::save::current_owner_pubkey().is_none(), hg.state.remote_client.is_some());
    let said = notice(&hg.state);
    finish();
    assert!(signed_out, "control: the child is signed out");
    assert!(left, "the visit ends");
    assert!(!client, "the connection is gone");
    assert_eq!(said.as_deref(), Some(crate::join_rules::VISIT_ENDED), "with the plain line");
}

/// Review fix (D-R4): an online host still preparing when hosting is turned off is cancelled; it
/// never starts a world for others.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_turning_hosting_off_cancels_an_online_host_still_preparing() {
    isolate_saves();
    clear_household();
    // S11b (R19(1)): a Host preparation is the lobby's (one in a world is let go), so the lobby.
    let mut state = lobby();
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    let folder = format!("grown-ups-prep-{:?}", std::thread::current().id());
    state.online_prep = Some(
        crate::online_prep::PendingPrep::still_running_for_test(crate::online_prep::OnlineIntent::Host { folder })
            .owned_by(Some(child.to_bytes()), crate::signet::native_signer::generation()),
    );
    settle_watch(&mut state);
    assert!(state.online_prep.is_some(), "control: the host is still preparing");

    g.toggle_limit(child, Limit::HostForOthers);
    let stopped = frames_for(&mut state, 5, |s| s.online_prep.is_none());
    let said = toast(&state);
    finish();
    assert!(stopped, "turning hosting off cancels the preparation");
    assert_eq!(said.as_deref(), Some(crate::join_rules::NO_HOSTING), "with the verdict's line");
}

/// What an online preparation's worker hands back: a loopback socket and nothing else.
fn a_finished_prep() -> crate::online_prep::OnlinePrep {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").expect("a loopback socket");
    let punch_socket = socket.try_clone().expect("its clone");
    crate::online_prep::OnlinePrep {
        socket,
        punch_socket,
        candidates: Vec::new(),
        mapping: None,
        continuation: None,
        attestation: None,
    }
}

/// Review fix (D-R4): a host preparation that finishes after hosting was turned off (a change the
/// household watch had already taken) is asked again when it is committed, and starts nothing.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_prepared_host_is_asked_again_when_it_is_committed() {
    isolate_saves();
    clear_household();
    // S11b (R19(1)): a Host preparation is the lobby's (one in a world is let go), so the lobby.
    let mut state = lobby();
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    g.toggle_limit(child, Limit::HostForOthers);
    settle_watch(&mut state);
    let folder = format!("grown-ups-commit-{:?}", std::thread::current().id());
    state.online_prep = Some(
        crate::online_prep::PendingPrep::finished_for_test(crate::online_prep::OnlineIntent::Host { folder }, Ok(a_finished_prep()))
            .owned_by(Some(child.to_bytes()), crate::signet::native_signer::generation()),
    );
    let taken = frames_for(&mut state, 5, |s| s.online_prep.is_none());
    let (host, said) = (state.online_host.is_some(), toast(&state));
    finish();
    assert!(taken, "the finished preparation is taken");
    assert!(!host, "no online host starts");
    assert_eq!(said.as_deref(), Some(crate::join_rules::NO_HOSTING), "with the verdict's line");
}

/// Review fix (D-R3): a Fray join that reaches its host after a revoke the household watch had
/// already taken is asked again before its connection becomes a world.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_fray_join_is_asked_again_before_it_attaches() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    let lan = g.turn_on(Capability::LanPlay);
    g.sign(crate::admin_page::revoke_body(lan));
    settle_watch(&mut state);
    let (_srv, client) = crate::transport::channel_pair();
    state.attach_fray_join(crate::join_rules::Arm::LanRoom, crate::signet::native_signer::generation(), Box::new(client));
    let (joined, said) = (state.remote_client.is_some(), notice(&state));
    finish();
    assert!(!joined, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::VISIT_ENDED), "with the plain line");
}

/// Review fix (D-R13): the player's own sign-out in the lobby (which the household watch does not
/// see) cancels a LAN join still connecting, and says the sign-in changed.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_signing_out_in_the_lobby_cancels_a_lan_join_still_connecting() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    g.turn_on(Capability::LanPlay);
    settle_watch(&mut state);
    let silent = std::net::UdpSocket::bind("127.0.0.1:0").expect("a socket that never answers");
    act(&mut state, crate::menu::MenuAction::JoinLanRoom(a_lan_room(&silent)));
    assert!(state.fray_join.is_some(), "control: the LAN join is connecting");

    // The lobby's "Sign out": no household change at all.
    crate::native_signin::sign_out();
    // The very next frame, before a join to nobody can give up by itself.
    state.harness_frame();
    let (stopped, said, client) = (state.fray_join.is_none(), notice(&state), state.remote_client.is_some());
    finish();
    assert!(stopped, "signing out cancels the join");
    assert!(!client, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
}

/// Review fix (D-R13): a host checked for one sign-in is not built for another. The persona
/// signed in changes, or the same persona pairs again, after the verdict and before the host is
/// built: nothing is built and the sign-in line is the answer (not a later failure).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_host_whose_sign_in_changed_after_its_verdict_is_not_built() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-host-seat-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let server_before = hg.state.hosted_server.is_some();
    let mut outcomes = Vec::new();
    for same_key in [false, true] {
        // The child signed in when the host is checked (in the second round, again after the
        // first round's other persona), so the second round's change is the same key re-paired.
        sign_in_as(&child);
        let checked = crate::signet::native_signer::generation();
        if same_key {
            sign_in_as(&child);
        } else {
            sign_in_a_child();
        }
        assert_eq!(
            crate::save::current_owner_pubkey().as_deref() == Some(child.to_hex().as_str()),
            same_key,
            "control: the second round re-pairs the same key, the first signs another persona in",
        );
        let folder = hg.state.world_name.clone();
        let out = hg.state.start_online_host_with(
            folder,
            a_finished_prep(),
            crate::online_prep::HostInputs {
                identity: crate::runtime_identity::RuntimeIdentity::from_parts(Keys::generate(), None),
                persona: child.to_bytes(),
                relays: Vec::new(),
                book: Vec::new(),
                blocked: Vec::new(),
                approvals: crate::online_admission::Approvals::NotNeeded,
                generation: checked,
            },
            |_| panic!("no relay is started for a host that is not built"),
        );
        outcomes.push((out.err(), hg.state.hosted_server.is_some(), hg.state.online_host.is_some()));
    }
    finish();
    for (out, server, host) in outcomes {
        assert_eq!(out.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "refused with the sign-in line");
        assert_eq!(server, server_before, "no server is built");
        assert!(!host, "no online host");
    }
}

/// Review fix (D-R13): restoring the signer for a join can sign the seat out (the session on disk
/// is another pairing's). The admin's room-code join, allowed when it was checked, then stops: no
/// guest join request goes out (a guest seat on this computer would have been refused).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_restore_that_signs_the_admin_out_sends_no_guest_join() {
    use crate::signet::native_signer as ns;
    use crate::transport::ServerTransport;
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let g = Grownup::claims_this_computer();
    sign_in_as(&g.admin.public_key());
    let checked = crate::join_rules::checked(crate::join_rules::Arm::RoomCode).expect("control: the admin may join by code");
    assert!(crate::join_rules::gate(crate::join_rules::Arm::RoomCode).is_ok());
    // Another copy of the game paired someone else since.
    let theirs = signet_nip46_client::PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
        scope: Some(ns::play_scope()),
    };
    ns::save_session_to(&ns::session_path(), &theirs).expect("write the other session");
    let (srv, client) = crate::transport::channel_pair();
    state.attach_fray_join(crate::join_rules::Arm::RoomCode, checked, Box::new(client));
    let (signed_out, joined, said) =
        (crate::save::current_owner_pubkey().is_none(), state.remote_client.is_some(), notice(&state));
    let sent = srv.try_recv_from_client().is_some();
    finish();
    assert!(signed_out, "control: restoring the signer signed the admin out here");
    assert!(!sent, "no guest join request goes out");
    assert!(!joined, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
}

// ─── Review fixes D-R18 to D-R22: commits under the sign-in they were checked under ─────────

/// A finished preparation holding a router mapping that records how it is let go.
fn a_finished_prep_with_a_mapping() -> (crate::online_prep::OnlinePrep, std::sync::Arc<std::sync::Mutex<Option<&'static str>>>) {
    let (mapping, probe) = crate::nat::upnp::PortMapping::probe_for_test();
    let mut prep = a_finished_prep();
    prep.mapping = Some(mapping);
    (prep, probe)
}

/// Whether the mapping was given back (an explicit release, off the frame) within two seconds.
fn released(probe: &std::sync::Arc<std::sync::Mutex<Option<&'static str>>>) -> Option<&'static str> {
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        if let Some(how) = *probe.lock().unwrap() {
            return Some(how);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    *probe.lock().unwrap()
}

/// A persona with its secret (an attestation needs it) signed in, and this install's runtime
/// identity attested by it.
fn signed_in_and_attested() -> (Keys, crate::runtime_identity::RuntimeIdentity) {
    let persona = Keys::generate();
    sign_in_as(&persona.public_key());
    let runtime = Keys::generate();
    let attestation = pollster::block_on(crate::runtime_identity::mint_player_attestation(
        &persona,
        &runtime.public_key(),
        nostr::Timestamp::from(crate::keeps::unix_now()),
        1,
    ))
    .expect("an attestation");
    (persona, crate::runtime_identity::RuntimeIdentity::from_parts(runtime, Some(attestation)))
}

/// Review fix D-R18: an online host is built, then published only under the sign-in it was
/// checked under. The same key paired again while it is built (its relays are started mid-build)
/// tears it down: no server, no online host, the sign-in line, and the router's port given back
/// (D-R22). Control: built under an unchanged sign-in, it is published.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_host_re_paired_while_it_was_built_is_torn_down() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-host-built-{:?}", std::thread::current().id()));
    let server_before = hg.state.hosted_server.is_some();
    let mut outcomes = Vec::new();
    for re_pair in [true, false] {
        let (persona, identity) = signed_in_and_attested();
        let me = persona.public_key();
        let checked = crate::signet::native_signer::generation();
        let (prep, probe) = a_finished_prep_with_a_mapping();
        let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
        let relay = hub.client();
        let folder = hg.state.world_name.clone();
        let out = hg.state.start_online_host_with(
            folder,
            prep,
            crate::online_prep::HostInputs {
                identity,
                persona: me.to_bytes(),
                relays: Vec::new(),
                book: Vec::new(),
                blocked: Vec::new(),
                approvals: crate::online_admission::Approvals::NotNeeded,
                generation: checked,
            },
            move |_| {
                if re_pair {
                    sign_in_as(&me);
                }
                Box::new(relay)
            },
        );
        outcomes.push((re_pair, out.err(), hg.state.hosted_server.is_some(), hg.state.online_host.is_some(), released(&probe)));
        if let Some(host) = hg.state.online_host.take() {
            crate::online_prep::retire(Some(host));
        }
        hg.state.hosted_server = None;
        if let Some(lease) = hg.state.upnp_lease.take() {
            lease.release();
        }
    }
    finish();
    let (_, out, server, host, how) = &outcomes[0];
    assert_eq!(out.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "torn down with the sign-in line");
    assert_eq!(*server, server_before, "no server is kept");
    assert!(!host, "no online host is kept");
    assert_eq!(*how, Some("removed"), "the router's port is given back");
    let (_, out, server, host, _) = &outcomes[1];
    assert_eq!(out.as_deref(), None, "control: built under an unchanged sign-in, it starts");
    assert!(*server && *host, "control: the server and the online host are published");
}

/// Review fix D-R22: a refusal for the sign-in at the start of a host or a join, after the
/// preparation obtained a router mapping, gives the port back (an explicit release, not a drop).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_refusal_for_the_sign_in_gives_the_routers_port_back() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-port-back-{:?}", std::thread::current().id()));
    let (persona, identity) = signed_in_and_attested();
    let me = persona.public_key().to_bytes();
    let stale = crate::signet::native_signer::generation();
    sign_in_as(&persona.public_key());

    let (prep, host_probe) = a_finished_prep_with_a_mapping();
    let folder = hg.state.world_name.clone();
    let host = hg.state.start_online_host_with(
        folder,
        prep,
        crate::online_prep::HostInputs {
            identity,
            persona: me,
            relays: Vec::new(),
            book: Vec::new(),
            blocked: Vec::new(),
            approvals: crate::online_admission::Approvals::NotNeeded,
            generation: stale,
        },
        |_| panic!("no relay is started for a host that is not built"),
    );
    let host_released = released(&host_probe);

    let (prep, join_probe) = a_finished_prep_with_a_mapping();
    let join = hg.state.start_online_join([7; 32], [8; 32], None, "Ivy".to_string(), Vec::new(), prep, (Some(me), stale), false);
    let join_released = released(&join_probe);
    finish();
    assert_eq!(host.err().as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "the host is refused");
    assert_eq!(host_released, Some("removed"), "the host's port is given back");
    assert_eq!(join.err().as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "the join is refused");
    assert_eq!(join_released, Some("removed"), "the join's port is given back");
}

/// Review fix D-R18: a guest join request goes out only under the sign-in it was checked under. A
/// sign-in published after the join's last look, as the request is sent, sends nothing. Control:
/// with no sign-in published, the guest request goes out.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_sign_in_published_as_a_guest_join_goes_out_sends_nothing() {
    use crate::transport::ServerTransport;
    isolate_saves();
    clear_household();
    finish();
    let mut state = lobby();
    let mut outcomes = Vec::new();
    for publish in [true, false] {
        crate::signet::native_signer::clear_owner();
        let checked = crate::join_rules::checked(crate::join_rules::Arm::LanRoom).expect("control: a guest may join on the network");
        if publish {
            crate::signet::native_signer::NATIVE_OWNER
                .before_commit_for_test("guest join", || sign_in_as(&Keys::generate().public_key()));
        }
        let (srv, client) = crate::transport::channel_pair();
        state.attach_fray_join(crate::join_rules::Arm::LanRoom, checked, Box::new(client));
        outcomes.push((srv.try_recv_from_client().is_some(), state.remote_client.take().is_some(), notice(&state)));
    }
    finish();
    let (sent, joined, said) = &outcomes[0];
    assert!(!sent, "nothing sent");
    assert!(!joined, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
    let (sent, joined, _) = &outcomes[1];
    assert!(*sent && *joined, "control: an unchanged guest seat sends its request");
}

/// Review fix D-R19: a join whose checked seat had an owner never becomes a guest join. The play
/// session behind the owner is missing (`missing`) or unreadable at restore: nothing goes out, and
/// the join stops with the sign-in line.
fn a_lost_session_sends_no_guest_join(missing: bool) {
    use crate::signet::native_signer as ns;
    use crate::transport::ServerTransport;
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let g = Grownup::claims_this_computer();
    sign_in_as(&g.admin.public_key());
    let checked = crate::join_rules::checked(crate::join_rules::Arm::RoomCode).expect("control: the admin may join by code");
    if missing {
        std::fs::remove_file(ns::session_path()).expect("the session is removed");
    } else {
        std::fs::write(ns::session_path(), b"{ not a session").expect("the session is spoilt");
    }
    let (srv, client) = crate::transport::channel_pair();
    state.attach_fray_join(crate::join_rules::Arm::RoomCode, checked, Box::new(client));
    let (joined, said) = (state.remote_client.is_some(), notice(&state));
    let sent = srv.try_recv_from_client().is_some();
    finish();
    assert!(!sent, "no guest join request goes out");
    assert!(!joined, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_missing_session_at_restore_sends_no_guest_join() {
    a_lost_session_sends_no_guest_join(true);
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_an_unreadable_session_at_restore_sends_no_guest_join() {
    a_lost_session_sends_no_guest_join(false);
}

/// Review fix D-R20: a pairing that completes between a contact join's gate and the start of its
/// preparation (here the same key, re-paired) stops it: the preparation keeps the gate's
/// generation, finds it moved on, and no worker starts.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_pairing_between_a_contact_gate_and_its_preparation_stops_it() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let me = Keys::generate().public_key();
    sign_in_as(&me);
    let sam = Keys::generate().public_key().to_bytes();
    let path = crate::contacts::current_mirror_path().expect("a signed-in persona has a contacts mirror");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut row = contact(sam, SAM, Tier::Kin);
    row.runtime_pubkey = Some([9; 32]);
    crate::contacts::save_mirror(&path, &[row]).expect("write the mirror");
    settle_watch(&mut state);
    assert!(
        crate::join_rules::gate(crate::join_rules::Arm::OnlineHost { host: sam }).is_ok(),
        "control: this player may join their contact's world",
    );
    crate::signet::native_signer::NATIVE_OWNER.before_commit_for_test("online prep start", move || sign_in_as(&me));
    act(&mut state, crate::menu::MenuAction::JoinContact { persona_hex: hex::encode(sam), display_name: SAM.to_string() });
    let (preparing, said) = (state.online_prep.is_some(), toast(&state));
    state.online_prep = None;
    finish();
    assert!(!preparing, "the preparation stops");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
}

/// An online join that reached `Ready` with Sam's world: Sam is in `me`'s mirror (so the visit is
/// recorded on that row), the join was checked now, and the test holds the server end.
fn a_ready_join(me: [u8; 32], sam: [u8; 32]) -> (crate::game_loop::OnlineLanding, crate::transport::ChannelServerTransport) {
    let (srv, client) = crate::transport::channel_pair();
    let landing = crate::game_loop::OnlineLanding {
        checked: crate::signet::native_signer::generation(),
        persona: me,
        chosen_host: Some(sam),
        handed_over: false,
        world_name: "Sam's Hollow".to_string(),
        host_persona: sam,
        host_name: SAM.to_string(),
        contact: Some(contact(sam, SAM, Tier::Kin)),
        host_runtime: [9; 32],
        continuation: None,
        transport: Some(Box::new(client)),
        via_gate: false,
    };
    (landing, srv)
}

/// When `me` last joined Sam, as `me`'s own mirror says.
fn last_joined(me: &nostr::PublicKey, sam: &[u8; 32]) -> Option<u64> {
    let stores = crate::persona_store::Stores::persona_at(crate::data_dir::data_root(), me.to_bytes());
    let mirror = crate::contacts::load_mirror(&stores.contacts_mirror().expect("a persona's mirror"));
    crate::contacts::find(&mirror, sam).and_then(|c| c.last_joined)
}

/// Review fix D-R21: an online `Ready` join restores and checks its signer before the visit is
/// recorded. A restore that rejects the join (the session on disk is another pairing's) records no
/// visit. Control: a restore that finds the owner's session records it, in the checked persona's
/// mirror, and joins.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_restore_that_rejects_an_online_join_records_no_visit() {
    use crate::signet::native_signer as ns;
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let (me, sam, _) = sign_in_knowing_two_sams();
    settle_watch(&mut state);
    let theirs = signet_nip46_client::PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
        scope: Some(ns::play_scope()),
    };
    ns::save_session_to(&ns::session_path(), &theirs).expect("write the other session");
    let (landing, _srv) = a_ready_join(me.to_bytes(), sam);
    state.land_online_join(landing);
    let rejected = (last_joined(&me, &sam), state.remote_client.take().is_some(), toast(&state));

    sign_in_as(&me);
    settle_watch(&mut state);
    let (landing, _srv) = a_ready_join(me.to_bytes(), sam);
    state.land_online_join(landing);
    let control = (last_joined(&me, &sam), state.remote_client.take().is_some());
    finish();
    let (visit, joined, said) = rejected;
    assert_eq!(visit, None, "no visit recorded");
    assert!(!joined, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
    assert!(control.0.is_some() && control.1, "control: the owner's own session records the visit and joins");
}

/// A play session as a build from before review fix D-R25 wrote it (no persona key), bound to `me`
/// as startup binds a cached identity on a machine with no admin.
fn a_legacy_session_bound_to(me: &nostr::PublicKey) {
    use crate::signet::native_signer as ns;
    let session = signet_nip46_client::PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.example", Keys::generate().public_key().to_hex()),
        scope: Some(ns::play_scope()),
    };
    ns::save_session_to(&ns::session_path(), &session).expect("write the session");
    ns::bind_owner_for_test(&me.to_hex());
}

/// Review fix D-R25 (c): a session file from before D-R25 still restores on a machine with no admin,
/// but what its signer signs is checked against the owner before it is kept. An attestation signed
/// by another persona (the session was paired for somebody else) writes nothing, clears that
/// session, signs this copy out and says the sign-in line.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_an_attestation_another_persona_signed_is_not_kept() {
    use crate::signet::native_signer as ns;
    isolate_saves();
    clear_household();
    // S11b (R19(1)): a Host preparation is the lobby's (one in a world is let go), so the lobby.
    let mut state = lobby();
    let me = Keys::generate().public_key();
    a_legacy_session_bound_to(&me);
    settle_watch(&mut state);
    assert_eq!(crate::save::current_owner_pubkey(), Some(me.to_hex()), "control: the legacy session restored");
    let theirs = Keys::generate();
    let ev = nostr::EventBuilder::new(nostr::Kind::Custom(30420), "").sign_with_keys(&theirs).unwrap();
    let mut prep = a_finished_prep();
    prep.attestation = Some(ev.clone());
    let folder = format!("grown-ups-wrong-signer-{:?}", std::thread::current().id());
    state.online_prep = Some(
        crate::online_prep::PendingPrep::finished_for_test(crate::online_prep::OnlineIntent::Host { folder }, Ok(prep))
            .owned_by(Some(me.to_bytes()), ns::generation()),
    );
    let taken = frames_for(&mut state, 5, |s| s.online_prep.is_none());
    let kept = std::fs::read_to_string(crate::runtime_identity::attestation_path()).is_ok_and(|s| s.contains(&ev.id.to_hex()));
    let (session_left, owner, host, said) =
        (ns::session_path().exists(), crate::save::current_owner_pubkey(), state.online_host.is_some(), toast(&state));
    finish();
    assert!(taken, "the finished preparation is taken");
    assert!(!kept, "no attestation is written");
    assert!(!host, "no online host starts");
    assert!(!session_left, "the session that signed as somebody else is cleared");
    assert_eq!(owner, None, "and this copy is signed out");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
}

/// Review fix D-R25 (c): at an online join's `Ready`, a session file from before D-R25 has not shown
/// its signer's key yet, so the visit is not recorded (the join goes on; its signature is checked at
/// the send). Control: a session that records the owner's key records the visit.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_session_that_never_named_its_persona_records_no_visit() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let (me, sam, _) = sign_in_knowing_two_sams();
    a_legacy_session_bound_to(&me);
    settle_watch(&mut state);
    let (landing, _srv) = a_ready_join(me.to_bytes(), sam);
    state.land_online_join(landing);
    let legacy = (last_joined(&me, &sam), state.remote_client.take().is_some());
    // The join is dropped before its world is entered: the world it staged goes with it (a landing is taken only
    // in the lobby it was started from, S12a-08).
    state.pending_online_world = None;

    sign_in_as(&me);
    settle_watch(&mut state);
    let (landing, _srv) = a_ready_join(me.to_bytes(), sam);
    state.land_online_join(landing);
    let control = (last_joined(&me, &sam), state.remote_client.take().is_some());
    finish();
    assert_eq!(legacy.0, None, "no visit recorded for a signer not yet known to be the owner");
    assert!(legacy.1, "the join goes on, to be checked at the signed send");
    assert!(control.0.is_some() && control.1, "control: a session that names the owner records the visit and joins");
}

/// Review fix D-R18: the visit is written only under the sign-in the join was checked under. The
/// same key paired again after the join's last look, as the visit is written, writes nothing and
/// stops the join.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_sign_in_published_as_a_visit_is_recorded_writes_nothing() {
    isolate_saves();
    clear_household();
    let mut state = lobby();
    let (me, sam, _) = sign_in_knowing_two_sams();
    settle_watch(&mut state);
    let (landing, _srv) = a_ready_join(me.to_bytes(), sam);
    crate::signet::native_signer::NATIVE_OWNER.before_commit_for_test("visit record", move || sign_in_as(&me));
    state.land_online_join(landing);
    let (visit, joined, said) = (last_joined(&me, &sam), state.remote_client.take().is_some(), toast(&state));
    finish();
    assert_eq!(visit, None, "nothing written");
    assert!(!joined, "no world is joined");
    assert_eq!(said.as_deref(), Some(crate::join_rules::SIGN_IN_CHANGED), "with the sign-in line");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_revoke_while_hosting_online_stops_answering() {
    isolate_saves();
    clear_household();
    let mut hg = hosting_online(&format!("grown-ups-host-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    settle_watch(&mut hg.state);
    assert!(hg.state.online_host.is_some(), "control: hosting online");
    assert!(hg.state.hosted_server.as_ref().unwrap().accepts_joiners(), "control: a world hosted for others");
    assert_eq!(crate::save::current_owner_pubkey(), Some(child.to_hex()), "control: still signed in");
    assert!(!hg.state.hosted_server.as_ref().unwrap().is_closed_to_joiners(), "control: open to joiners");

    g.toggle_limit(child, Limit::HostForOthers);
    let stopped = frames_for(&mut hg.state, 5, |s| s.online_host.is_none());
    let closed = hg.state.hosted_server.as_ref().is_some_and(|s| s.is_closed_to_joiners());
    let said = toast(&hg.state);
    finish();
    assert!(stopped, "the online host stops answering");
    assert!(closed, "the world closes to joiners");
    assert_eq!(said.as_deref(), Some(crate::join_rules::HOSTING_ENDED));
}

/// Open the chat line, type `line` and press Enter until the line is taken (the chat closes on a
/// submit, sent or refused).
fn say(state: &mut crate::GameState, line: &str) {
    state.chat.open_with_prefix("");
    state.harness_frame();
    state.chat.input = line.to_string();
    for _ in 0..5 {
        // Focus the line again before each press (the chat asks for focus once, when it opens).
        state.chat.focus_pending = true;
        state.harness_frame();
        state.renderer.egui.headless_events.push(key(egui::Key::Enter));
        state.harness_frame();
        if !state.chat.open {
            break;
        }
    }
    assert!(!state.chat.open, "{line:?} was submitted (input left: {:?})", state.chat.input);
}

/// The chat lines the test's server end received since the last call.
fn chat_sent(srv: &crate::transport::ChannelServerTransport) -> Vec<String> {
    use crate::transport::ServerTransport;
    let mut out = Vec::new();
    while let Some(pkt) = srv.try_recv_from_client() {
        if let Some((crate::protocol::PacketType::ChatSay, body)) = crate::protocol::deserialize_header(&pkt) {
            let say: crate::protocol::ChatSayPacket = crate::protocol::safe_deserialize(body).expect("a chat packet");
            out.push(say.text);
        }
    }
    out
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_typed_chat_refused_shows_the_line_and_sends_nothing() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-chat-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    // The visit's own way in stays open throughout (the household watch asks it again on each
    // change).
    g.turn_on(Capability::LanPlay);
    let srv = joined(&mut hg, crate::join_rules::Arm::LanRoom);
    hg.state.remote_client.as_mut().unwrap().seat_for_test(1);
    hg.ui_frames(2);
    let _ = chat_sent(&srv);

    // Control: with typed chat allowed, the line goes out.
    say(&mut hg.state, "hello there");
    assert_eq!(chat_sent(&srv), ["hello there"], "control: an allowed line is sent");

    g.toggle_limit(child, Limit::TypedChat);
    say(&mut hg.state, "second line");
    let sent = chat_sent(&srv);
    let log: Vec<String> = hg.state.chat.log.iter().map(|l| l.text.clone()).collect();
    finish();
    assert!(sent.is_empty(), "a refused line is never sent: {sent:?}");
    assert!(log.iter().any(|l| l == crate::chat_rules::CHAT_OFF), "the player is told why: {log:?}");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_second_seat_hides_the_chat_log() {
    use crate::commands::ChatLine;
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-seats-{:?}", std::thread::current().id()));
    sign_in_a_child();
    hg.ui_frames(2);
    hg.state.chat.push_log(ChatLine::echo("said before".to_string(), hg.state.tick_counter));
    hg.state.chat.push_log(ChatLine::system("a notice".to_string(), hg.state.tick_counter));
    hg.state.chat.push_history("typed before".to_string());
    hg.state.chat.input = "a draft".to_string();
    hg.ui_frames(2);
    let has = |s: &crate::GameState, t: &str| s.chat.log.iter().any(|l| l.text == t);
    assert!(has(&hg.state, "said before"), "control: one seat keeps the history");
    assert_eq!(hg.state.chat.history, ["typed before"], "control: and the recall");

    let spawn = hg.state.players[0].player.pos;
    hg.state.add_local_seat(spawn);
    hg.ui_frames(2);
    let (said, notice) = (has(&hg.state, "said before"), has(&hg.state, "a notice"));
    let (recall, draft) = (hg.state.chat.history.clone(), hg.state.chat.input.clone());
    finish();
    assert!(!said, "a second seat hides what was said before");
    assert!(notice, "system notices stay");
    assert!(recall.is_empty() && draft.is_empty(), "and forgets what was typed: {recall:?} {draft:?}");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_grownup_panel_is_hidden_and_its_switch_greyed_under_the_limit() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-panel-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    hg.state.show_debug = true;
    hg.state.graphics.grownup_panel = true;
    settle_watch(&mut hg.state);
    assert_eq!(crate::save::current_owner_pubkey(), Some(child.to_hex()), "control: still signed in");
    let seen = painted(&hg.state);
    assert!(shows(&seen, crate::tally_ui::PANEL_SENTENCE), "control: the panel shows with F3: {seen:?}");

    g.toggle_limit(child, Limit::GrownUpPanel);
    let hidden = frames_for(&mut hg.state, 5, |s| {
        let seen = painted(s);
        shows(&seen, "XYZ:") && !shows(&seen, crate::tally_ui::PANEL_SENTENCE)
    });
    let seen = painted(&hg.state);
    assert!(hidden, "the F3 overlay shows without the panel: {seen:?}");

    // The pause menu's Settings: the switch is greyed and says why.
    hg.state.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    hg.state.settings_panel.open = true;
    let seen = frames_until(&mut hg.state, &[crate::menu::GROWNUP_LOCKED.to_string()]);
    finish();
    assert!(shows(&seen, crate::menu::GROWNUP_LOCKED), "the greyed switch says why: {seen:?}");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_barred_seat_keeps_the_grownup_panel_off_the_whole_screen() {
    isolate_saves();
    clear_household();
    let mut hg = HeadlessGame::boot_into_world(&format!("grown-ups-panel-seats-{:?}", std::thread::current().id()));
    let child = sign_in_a_child();
    let mut g = Grownup::claims_this_computer();
    g.approve(child);
    hg.state.show_debug = true;
    hg.state.graphics.grownup_panel = true;
    let spawn = hg.state.players[0].player.pos;
    hg.state.add_local_seat(spawn);
    settle_watch(&mut hg.state);
    let seen = painted(&hg.state);
    assert!(shows(&seen, crate::tally_ui::PANEL_SENTENCE), "control: with no limit the panel shows: {seen:?}");

    // The limit names the child, who is seat 0. Seat 1 takes the machine-wide limits, which allow
    // the panel; the whole screen still shows none.
    g.toggle_limit(child, Limit::GrownUpPanel);
    let hidden = frames_for(&mut hg.state, 5, |s| {
        let seen = painted(s);
        shows(&seen, "XYZ:") && !shows(&seen, crate::tally_ui::PANEL_SENTENCE)
    });
    // Let a few more frames pass: a viewport that drew it late would show here.
    hg.ui_frames(3);
    let seen = painted(&hg.state);
    finish();
    assert!(hidden, "the F3 overlay shows without the panel: {seen:?}");
    assert!(!shows(&seen, crate::tally_ui::PANEL_SENTENCE), "no seat shows the panel: {seen:?}");
}
