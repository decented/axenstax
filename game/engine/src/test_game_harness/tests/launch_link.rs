//! A tapped `axenstax:` link through the real frame: held while the player is in a world (it is
//! never dropped out of it), and handled the first time they are back at the menu, by the same
//! Join Game arm a paste reaches (`keep_join.rs` covers that arm's own cases).
//!
//! The Android read is replaced by handing the link to `launch_links` as the JNI reader would.
use super::*;
use crate::keeps::{self, Invite};
use crate::launch_links::IntentRead;
use crate::menu::MenuDialog;
use crate::signet::native_signer::{cache_identity_to, clear_identity_at, clear_session_at, identity_path, save_session_to, session_path};

const HOST: [u8; 32] = [0xab; 32];
const SECRET: [u8; 32] = [0x01; 32];

/// Signed in (a cached npub and a stored session), removed when the test ends.
struct SignedIn;

impl SignedIn {
    fn new() -> Self {
        cache_identity_to(&identity_path(), &"1".repeat(64)).unwrap();
        crate::signet::native_signer::set_owner_pubkey(Some("1".repeat(64)));
        let _ = std::fs::create_dir_all(keeps_file().parent().unwrap());
        let stored = signet_nip46_client::PersistedSession {
            app_secret_key: "a".repeat(64),
            bunker_uri: "bunker://79dff8f82963424e0bb02708a22e44b4980893e3a4be0fa3cb60a43b946764e3?relay=wss://relay.example.org".to_string(),
            scope: None,
        };
        save_session_to(&session_path(), &stored).unwrap();
        SignedIn
    }
}

impl Drop for SignedIn {
    fn drop(&mut self) {
        crate::signet::native_signer::set_owner_pubkey(None);
        let _ = clear_identity_at(&identity_path());
        let _ = clear_session_at(&session_path());
        let _ = std::fs::remove_file(keeps_file());
    }
}

fn pump(state: &mut crate::GameState, frames: usize) {
    for _ in 0..frames {
        state.update_and_render();
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_a_tapped_keep_link_waits_for_the_menu_then_asks() {
    let _signed_in = SignedIn::new();
    let _ = std::fs::remove_file(keeps_file());
    let link = fray_keep::format_invite_link(keeps::LINK_PREFIX, &HOST, &SECRET);
    let mut state = pollster::block_on(crate::GameState::new_headless(1280, 720));
    state.graphics.online_relays = Vec::new();

    // In a world: the link arrives (the poll holds it) and nothing happens to the player.
    state.mode = GameMode::Playing;
    state.launch_links.poll(std::time::Instant::now(), || IntentRead::Link { text: link.clone(), consumed: true });
    assert!(state.launch_links.has_held());
    pump(&mut state, 5);
    assert!(matches!(state.mode, GameMode::Playing), "still in the world");
    assert!(state.launch_links.has_held(), "held, not dropped, while in a world");
    assert!(state.fray_join.is_none() && state.pending_keep.is_none(), "nothing dialled");

    // Paused is a world too.
    state.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    pump(&mut state, 3);
    assert!(state.launch_links.has_held(), "held while paused");

    // Back at the menu (a fresh menu, as leaving a world builds one) with a launch queued that
    // fires on the lobby's first frame (as the Workshop and Trial hops do). The link must not be
    // offered on that frame, when it would be lost or cancel the player's choice: the queued
    // launch (a no-op here) fires first, and the link is still held after it.
    state.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
    state.pending_menu_action = Some((crate::menu::MenuAction::None, std::time::Instant::now()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while state.pending_menu_action.is_some() {
        assert!(state.launch_links.has_held(), "held while the hop is queued");
        state.update_and_render();
        assert!(std::time::Instant::now() < deadline, "the queued launch never fired");
    }
    assert!(state.launch_links.has_held(), "held through the hop's own frame");

    // Nothing queued: the first frame that draws the menu hands the link to Join Game's arm. The
    // Keep is not saved, so it asks.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while state.launch_links.has_held() {
        state.update_and_render();
        assert!(std::time::Instant::now() < deadline, "the held link was never handled at the menu");
    }
    let GameMode::Menu(menu) = &state.mode else { panic!("still at the menu") };
    assert!(
        matches!(menu.dialog, MenuDialog::JoinKeep { invite } if invite == Invite { host_key: HOST, secret: SECRET }),
        "the first-time confirm is up"
    );
    assert!(state.fray_join.is_none(), "nothing dialled before Join");
}

/// The test persona's saved-Keeps file (Tier 3 S10: Keeps are per persona; the
/// persona is `"1" * 64`, published by the sign-in helper above).
fn keeps_file() -> std::path::PathBuf {
    crate::persona_store::Stores::persona_at(crate::data_dir::data_root(), [0x11; 32]).keeps().unwrap()
}
