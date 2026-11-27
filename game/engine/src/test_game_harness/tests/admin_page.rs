//! Tier 3 S10a (G4a): the grown-ups page and the sign-in approval prompt in real frames. The page's
//! rules and draw code are tested without a GPU in `admin_page_tests.rs`; these drive the game's
//! own lobby frame, where the page is opened from Settings and both surfaces read the contacts the
//! signed-in player really has (the persona's mirror file) for the look-alike line (decision 12).
use super::*;
use crate::admin::{AdminPaths, Body, HouseholdStore, Request};
use crate::comms::Tier;
use crate::contacts::{AddedVia, Contact, Scope};
use nostr::Keys;

const SAM: &str = "Sam";
const LOOK_ALIKE: &str = "S\u{0430}m";
const ME: &str = "2222222222222222222222222222222222222222222222222222222222222222";

/// The household files on this process's test data root (shared by every GPU test in a run).
fn clear_household() {
    let profile = crate::data_dir::profile_dir();
    for f in ["admin.json", "grants.json", "admin_session.json", "household.lock"] {
        let _ = std::fs::remove_file(profile.join(f));
    }
    crate::persona_gate::take_pending_ask();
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

/// Sign `ME` in and give it a Sam and a look-alike of Sam among its contacts; returns their keys.
fn sign_in_knowing_two_sams() -> ([u8; 32], [u8; 32]) {
    isolate_saves();
    let (sam, other) = (Keys::generate().public_key().to_bytes(), Keys::generate().public_key().to_bytes());
    crate::signet::native_signer::bind_owner_for_test(ME);
    let path = crate::contacts::current_mirror_path().expect("a signed-in persona has a contacts mirror");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    crate::contacts::save_mirror(&path, &[contact(sam, SAM, Tier::Kin), contact(other, LOOK_ALIKE, Tier::Kith)])
        .expect("write the mirror");
    (sam, other)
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

/// Render lobby frames until every line in `want` is painted (or give up); the last frame's text.
fn frames_until(state: &mut crate::GameState, want: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..60 {
        state.update_and_render();
        seen = painted(state);
        if want.iter().all(|w| seen.iter().any(|t| t.contains(w.as_str()))) {
            break;
        }
    }
    seen
}

fn lobby() -> crate::GameState {
    let mut state = pollster::block_on(crate::GameState::new_headless(1280, 720));
    state.graphics.online_relays = Vec::new();
    state.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
    state.contacts_dirty = true;
    state
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_grown_ups_page_shows_an_ask_with_its_look_alike_and_check_words() {
    clear_household();
    let (_sam, other) = sign_in_knowing_two_sams();
    // An admin claimed this computer; a persona called "Sаm" asked to play here.
    let admin = Keys::generate();
    let mut store = HouseholdStore::open(AdminPaths::for_this_machine());
    let install = store.install_id();
    let claim = Request::new(&install, crate::keeps::unix_now(), Body::AdminClaim { ask_each_time: false });
    store.add_record(crate::admin::test_rig::sign_with(&admin, &claim)).expect("claimed");
    let subject = nostr::PublicKey::from_slice(&other).unwrap();
    let ask = Request::new(&install, crate::keeps::unix_now() + 1, Body::Approve { subject, contact: None });
    crate::persona_gate::ask(ask.clone());

    let mut state = lobby();
    if let GameMode::Menu(menu) = &mut state.mode {
        menu.show_settings = true;
    }
    state.settings_panel.admin_open = true;
    state.settings_panel.admin.paired_for_test(admin.public_key());
    let look_alike = format!("{LOOK_ALIKE}: {}", crate::look_alike::sentence(SAM, &other));
    let want = [crate::admin_ui::WAITING.to_string(), ask.sentence(), look_alike.clone(), crate::admin_ui::REVIEW.to_string()];
    let seen = frames_until(&mut state, &want);
    for w in &want {
        assert!(seen.iter().any(|t| t.contains(w.as_str())), "the page in the real lobby frame shows {w:?}: {seen:?}");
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
    clear_household();
    crate::signet::native_signer::clear_owner();
    for w in &want {
        assert!(seen.iter().any(|t| t.contains(w.as_str())), "the confirmation shows {w:?}: {seen:?}");
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_sign_in_prompt_shows_what_its_ask_asks_for() {
    clear_household();
    let (_sam, other) = sign_in_knowing_two_sams();
    let subject = nostr::PublicKey::from_slice(&other).unwrap();
    let ask = Request::new("an-install", crate::keeps::unix_now(), Body::Approve { subject, contact: None });
    crate::native_signin::show_needs_approval(ask.clone());

    let mut state = lobby();
    if let GameMode::Menu(menu) = &mut state.mode {
        menu.dialog = crate::menu::MenuDialog::SignIn { paste_uri: String::new(), show_paste: false };
    }
    let want = [
        crate::persona_gate::NEEDS_YES.to_string(),
        ask.sentence(),
        format!("{LOOK_ALIKE}: {}", crate::look_alike::sentence(SAM, &other)),
    ];
    let seen = frames_until(&mut state, &want);
    crate::native_signin::reset();
    crate::signet::native_signer::clear_owner();
    clear_household();
    for w in &want {
        assert!(seen.iter().any(|t| t.contains(w.as_str())), "the sign-in prompt shows {w:?}: {seen:?}");
    }
}
