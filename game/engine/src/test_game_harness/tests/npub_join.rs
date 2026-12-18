//! A join by a server operator's npub through the real lobby frame (`game_loop::npub_join`): its answer
//! is acted on only after a lobby frame's input, never in a frame the lobby's 50 ms cap cut short, so a
//! Cancel always wins; while it looks for its server no other join starts; and a Gate Cancel that drops a
//! landed client drops the host it verified with it.
//!
//! No relay is configured and nothing is dialled: the lookup's answer is handed in by the test.
use super::*;
use crate::game_loop::npub_join::{self, Ctx};
use crate::menu::{MenuAction, MenuDialog};
use crate::server_resolve::ResolvedServer;

const ADDRESS: &str = "axenstax://npub1operator";

fn lobby() -> crate::GameState {
    let mut state = pollster::block_on(crate::GameState::new_headless(1280, 720));
    state.graphics.online_relays = Vec::new();
    state.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
    state
}

fn menu(state: &crate::GameState) -> &crate::menu::MenuState {
    let GameMode::Menu(menu) = &state.mode else { panic!("still in the lobby") };
    menu
}

fn menu_mut(state: &mut crate::GameState) -> &mut crate::menu::MenuState {
    let GameMode::Menu(menu) = &mut state.mode else { panic!("still in the lobby") };
    menu
}

type Answer = std::sync::mpsc::Sender<Result<ResolvedServer, String>>;

/// An attempt as the Join press starts one, its Connecting window up; the test holds its answer's sender.
fn looking(state: &mut crate::GameState) -> (u64, Answer) {
    let ctx = Ctx {
        operator_npub: "npub1operator".to_string(),
        address: ADDRESS.to_string(),
        arm: crate::join_rules::Arm::UnpinnedAddress,
        checked: crate::signet::native_signer::generation(),
    };
    let mut sender = None;
    let id = state.npub_join.start_with(ctx, web_time::Instant::now(), |tx, _| sender = Some(tx));
    menu_mut(state).dialog = MenuDialog::Connecting { attempt: id, name: "npub1operator".to_string() };
    (id, sender.expect("the spawn was handed the sender"))
}

/// A frame the lobby's cap cuts short: the last lobby frame was just now.
fn capped_frame(state: &mut crate::GameState) {
    state.last_menu_frame = Some(web_time::Instant::now());
    state.update_and_render();
}

/// The player does `action` in the lobby (the next full frame takes it).
fn act(state: &mut crate::GameState, action: MenuAction) {
    state.test_menu_action = Some(action);
    state.harness_frame();
    assert!(state.test_menu_action.is_none(), "the lobby took the press");
}

/// Independent re-review, blocker 1: the answer is read at a full frame, held through frames the cap cut
/// short (they handled no input), and a Cancel at the next full frame still wins. With no Cancel the answer
/// is acted on at a full frame only.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_a_capped_lobby_frame_never_acts_on_a_join_by_npub_answer() {
    let mut state = lobby();
    let failed = crate::lan_host::join_failure_notice(ADDRESS, "no relay answered");

    let (id, answer) = looking(&mut state);
    answer.send(Err("no relay answered".to_string())).unwrap();
    state.harness_frame();
    assert_eq!(state.npub_join.current(), Some(id), "read and held");
    for _ in 0..3 {
        capped_frame(&mut state);
        assert_eq!(state.npub_join.current(), Some(id), "a capped frame acts on nothing");
        assert!(matches!(menu(&state).dialog, MenuDialog::Connecting { attempt, .. } if attempt == id));
        assert!(menu(&state).notice.is_none(), "a capped frame says nothing");
    }
    // Cancel (the button closes the window, as Escape and Back do), then the next full frame.
    menu_mut(&mut state).dialog = MenuDialog::None;
    state.harness_frame();
    assert_eq!(state.npub_join.current(), None, "let go");
    assert!(menu(&state).notice.is_none(), "the Cancel won: nothing was acted on");
    assert!(state.remote_client.is_none() && state.pending_online_world.is_none());

    // No Cancel: the held answer is acted on at a full frame, after the capped ones.
    let (id, answer) = looking(&mut state);
    answer.send(Err("no relay answered".to_string())).unwrap();
    state.harness_frame();
    assert_eq!(state.npub_join.current(), Some(id));
    capped_frame(&mut state);
    assert!(menu(&state).notice.is_none(), "not in a capped frame");
    state.harness_frame();
    assert_eq!(state.npub_join.current(), None, "the attempt is over");
    assert_eq!(menu(&state).notice.as_deref(), Some(failed.as_str()), "the lobby says why");
    assert!(matches!(menu(&state).dialog, MenuDialog::None), "the window closed");

    // Leaving the lobby lets an attempt go at the top of the next frame, unread.
    let (_id, answer) = looking(&mut state);
    state.mode = GameMode::Paused { confirm_quit: false, confirm_creative: false };
    state.harness_frame();
    assert_eq!(state.npub_join.current(), None, "let go outside the lobby");
    assert!(answer.send(Err("late".to_string())).is_err(), "its late answer has nowhere to land");
}

/// Independent re-review, blocker 2: while a join by npub looks for its server, an address press and a
/// room-code press start nothing and say why; once it is let go, they start again.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_no_other_join_starts_while_a_join_by_npub_is_looking() {
    let mut state = lobby();
    let (id, _answer) = looking(&mut state);

    let address = "ws://127.0.0.1:9";
    act(&mut state, MenuAction::JoinGame(address.to_string()));
    assert!(state.remote_client.is_none(), "nothing dialled");
    assert_eq!(
        menu(&state).notice.as_deref(),
        Some(crate::lan_host::join_failure_notice(address, npub_join::ANOTHER_JOIN).as_str())
    );
    assert_eq!(state.npub_join.current(), Some(id), "the join by npub keeps its place");

    menu_mut(&mut state).notice = None;
    act(&mut state, MenuAction::JoinGame("KMT RWX".to_string()));
    assert!(state.fray_join.is_none(), "no room-code join started");
    assert_eq!(menu(&state).notice.as_deref(), Some(npub_join::ANOTHER_JOIN_LINE));
    assert_eq!(state.npub_join.current(), Some(id));

    // Let go (Cancel): a room code starts again.
    menu_mut(&mut state).dialog = MenuDialog::None;
    state.harness_frame();
    assert_eq!(state.npub_join.current(), None);
    act(&mut state, MenuAction::JoinGame("KMT RWX".to_string()));
    assert!(state.fray_join.take().is_some(), "the room-code join started");
}

/// Independent re-review, blocker 2: a Gate Cancel that drops a client (one a contact join landed this
/// frame) drops the host that client verified and its continuation, so no later join inherits them.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas — run: cargo test -- --ignored game_harness"]
fn game_harness_a_gate_cancel_drops_the_landed_hosts_identity() {
    let mut state = lobby();
    let (_server_end, client_end) = crate::transport::channel_pair();
    state.remote_client = Some(crate::remote_client::RemoteClient::from_transport(
        Box::new(client_end),
        crate::remote_client::build_join_request_guest("Rider", 0),
        None,
    ));
    state.set_joined_host([7; 32], [8; 32]);
    assert!(state.joined_host.is_some());
    state.travel_press = Some(crate::gate_travel_ui::TravelPress::Cancel);
    state.harness_frame();
    assert!(state.remote_client.is_none(), "the landed client is dropped");
    assert!(state.joined_host.is_none(), "and the host it verified");
    assert!(state.joined_continuation.is_none(), "and that host's continuation");
}
