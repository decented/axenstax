//! Tier 3 S10a G3b-2 (decision 12): the look-alike warning in real frames. The rule and each
//! surface's draw code are tested without a GPU in `look_alike_tests.rs`; these three drive the
//! game's own frame, where the surface is wired to the contacts the player really has (the
//! persona's mirror file on a temporary data root) and to the roster and snapshot the game holds.
use super::*;
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope};
use crate::transport::ServerTransport;
use nostr::{Keys, ToBech32};

const SAM: &str = "Sam";
const LOOK_ALIKE: &str = "S\u{0430}m";
/// The signed-in persona of these tests (an owner key bound for the test only).
const ME: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn isolate_data() {
    let tmp = std::env::temp_dir().join(format!("axenstax-harness-look-alike-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    // SAFETY: set before the data root is first read in this process, and only ever to this value.
    unsafe { std::env::set_var(crate::data_dir::DATA_DIR_ENV, &tmp) };
    isolate_saves();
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

/// Sign `ME` in for the test and write `book` as that persona's own contacts.
fn sign_in_with(book: &[Contact]) {
    crate::signet::native_signer::bind_owner_for_test(ME);
    let path = crate::contacts::current_mirror_path().expect("a signed-in persona has a contacts mirror");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    crate::contacts::save_mirror(&path, book).expect("write the mirror");
}

fn sign_out() {
    crate::signet::native_signer::clear_owner();
}

fn painted(state: &crate::GameState) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    state.renderer.egui.last_shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

fn npub_of(key: &[u8; 32]) -> String {
    nostr::PublicKey::from_slice(key).unwrap().to_bech32().unwrap()
}

fn warning(other: &[u8; 32]) -> String {
    crate::look_alike::sentence(SAM, other)
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_lobby_friends_column_calls_out_a_look_alike() {
    isolate_data();
    let (sam, other) = (Keys::generate().public_key().to_bytes(), Keys::generate().public_key().to_bytes());
    sign_in_with(&[contact(sam, SAM, Tier::Kin), contact(other, LOOK_ALIKE, Tier::Kith)]);
    let mut state = pollster::block_on(crate::GameState::new_headless(1280, 720));
    state.graphics.online_relays = Vec::new();
    let mut menu = crate::menu::MenuState::new();
    menu.go(crate::menu::LobbyPage::PlayTogether);
    state.mode = GameMode::Menu(Box::new(menu));
    state.contacts_dirty = true;
    let mut seen = Vec::new();
    for _ in 0..60 {
        state.update_and_render();
        seen = painted(&state);
        if seen.iter().any(|t| t.contains(&warning(&other))) {
            break;
        }
    }
    sign_out();
    assert!(seen.iter().any(|t| t.contains(&warning(&other))), "the Friends column in the real lobby frame: {seen:?}");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_in_world_inspector_and_the_operator_panel_call_out_a_look_alike() {
    isolate_data();
    let (sam, other) = (Keys::generate().public_key().to_bytes(), Keys::generate().public_key().to_bytes());
    sign_in_with(&[contact(sam, SAM, Tier::Kin)]);
    let name = format!("look-alike-{:?}", std::thread::current().id());
    let mut hg = HeadlessGame::boot_into_world(&name);
    // A joined world with a stranger called "Sаm" in the roster: the roster arrives the way the
    // server sends it (a player-event packet), through the real client.
    let (srv, client) = crate::transport::channel_pair();
    let mut rc = crate::remote_client::RemoteClient::from_transport(
        Box::new(client),
        crate::remote_client::build_join_request_guest("Me", 0),
        None,
    );
    let joined = crate::protocol::PlayerEventPacket {
        player_index: 5,
        event: crate::protocol::PlayerEventType::Joined { name: LOOK_ALIKE.into(), npub: npub_of(&other) },
        window_event: 0,
    };
    srv.send_to_client(&crate::protocol::serialize_packet(crate::protocol::PacketType::PlayerEvent, &joined));
    rc.poll();
    assert_eq!(rc.roster().len(), 1, "the roster holds the look-alike");
    hg.state.remote_client = Some(rc);
    // The operator's console, with the same person connected.
    hg.state.operator_snapshot = Some(crate::console_snapshot::ConsoleSnapshot {
        roster: vec![crate::console_snapshot::PlayerRow { npub: npub_of(&other), handle: LOOK_ALIKE.into(), connected_secs: 3 }],
        ..Default::default()
    });
    // Both windows start collapsed to a title bar: open them, as a player's click would.
    for title in ["player_inspect", "Operator Console"] {
        let ctx = hg.state.renderer.egui.ctx.clone();
        let mut open = egui::collapsing_header::CollapsingState::load_with_default_open(&ctx, egui::Id::new(title).with("collapsing"), false);
        open.set_open(true);
        open.store(&ctx);
    }
    let want = warning(&other);
    let mut seen = Vec::new();
    for _ in 0..40 {
        hg.frames(1);
        seen = painted(&hg.state);
        if seen.iter().filter(|t| t.contains(&want)).count() >= 2 {
            break;
        }
    }
    hg.state.remote_client = None;
    sign_out();
    let count = seen.iter().filter(|t| t.contains(&want)).count();
    assert!(count >= 2, "the inspector and the operator roster both warn in the real frame ({count}): {seen:?}");
}
