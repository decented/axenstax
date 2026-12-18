//! Tier 3 S6a step F3c — the plaque-window tests F3b left (local GPU): a real joined client's small
//! window, the Save As parent recheck at commit, no window drawing a licence, the hosting legs of the
//! routing test and the Spectator's window. Rigs from `plaque_window` (F3b).
use super::plaque_window::{
    boot, click_point, click_words, copies, design, look_at, open_seat_0, painted, paper, paper_count, plaque_ahead,
    shown_all, shown_at, unique,
};
use super::*;
use crate::action_identity::InventoryMode;
use crate::block;
use crate::item::{Item, ItemStack};
use crate::local_routing::LocalRouting;
use crate::plan::{ArchitectPlaqueData, DerivationLink, PlanData};
use crate::plan_ui::{JOINED_COPIES_ON_HOST, JOINED_KEPT_ON_HOST, PRESS_A, TAKE_A_COPY};
use crate::play_mode::PlayMode;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A client transport that forwards everything and records the type of each packet the client sends.
struct Tap {
    inner: crate::transport::ChannelClientTransport,
    sent: Arc<Mutex<Vec<String>>>,
}

impl crate::transport::ClientTransport for Tap {
    fn send_to_server(&self, data: &[u8]) {
        let kind = crate::protocol::deserialize_header(data).map(|(k, _)| format!("{k:?}")).unwrap_or_else(|| "?".into());
        self.sent.lock().unwrap().push(kind);
        self.inner.send_to_server(data)
    }
    fn try_recv_from_server(&self) -> Option<crate::transport::Packet> {
        self.inner.try_recv_from_server()
    }
}

/// `joined_window_client_mode` with the client's transport tapped, entered through the real joined-world
/// entry (`handover_test_adopt_joined_world`), on a cleared pad in both worlds.
fn joined_tapped(tag: &str, mode: InventoryMode) -> (HeadlessGame, crate::hosted_server::HostedServer, usize, Arc<Mutex<Vec<String>>>) {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world(&unique(tag));
    hg.state.set_play_mode(PlayMode::Survival);
    let mut server = crate::hosted_server::HostedServer::start(
        0,
        format!("{}-server-{}", unique(tag), std::process::id()),
        42,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
    )
    .expect("dedicated server starts");
    server.select_inventory_mode(mode).expect("the session mode, before joining");
    server.server.difficulty = crate::survival::Difficulty::Peaceful;
    let sent = Arc::new(Mutex::new(Vec::new()));
    let tap = Tap { inner: server.attach_test_remote(), sent: Arc::clone(&sent) };
    hg.state.remote_client = Some(crate::remote_client::RemoteClient::from_transport(
        Box::new(tap),
        crate::remote_client::build_join_request_guest("Looker", 0),
        None,
    ));
    for _ in 0..5 {
        harness_step(&mut server, &mut hg);
    }
    hg.state.handover_test_adopt_joined_world();
    assert!(hg.state.joined());
    let slot = server.server.players.len() - 1;
    hg.state.ecs.clear();
    clear_pad(&mut hg, Some(&mut server));
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    (hg, server, slot, sent)
}

fn histogram(sent: &Arc<Mutex<Vec<String>>>) -> BTreeMap<String, usize> {
    let mut h = BTreeMap::new();
    for k in sent.lock().unwrap().drain(..) {
        *h.entry(k).or_insert(0) += 1;
    }
    h
}

/// One logical step of the joined client and its server with the client's frame clock held: the last tick
/// is set ahead of now (an `Instant` difference saturates at zero) and the accumulator emptied, so the
/// frame runs no tick of its own and the step sends exactly the one input `harness_step` sends. `steps`
/// counts the steps driven.
fn still_step(server: &mut crate::hosted_server::HostedServer, hg: &mut HeadlessGame, steps: &mut u64) {
    hg.state.last_tick = web_time::Instant::now() + std::time::Duration::from_secs(3600);
    hg.state.tick_accumulator = std::time::Duration::ZERO;
    harness_step(server, hg);
    *steps += 1;
}

/// What a press in the window could change on the client: the bag, the window, the seats.
fn window_state(hg: &HeadlessGame) -> (Vec<Option<ItemStack>>, Option<(i32, i32, i32)>, bool, usize) {
    let p = &hg.state.players[0];
    (p.inventory.slots_iter().map(|s| s.cloned()).collect(), p.pending_plaque, p.plaque_press.is_some(), hg.state.players.len())
}

fn connected(hg: &HeadlessGame) -> bool {
    matches!(hg.state.remote_client.as_ref().map(|r| &r.state), Some(crate::remote_client::ConnectionState::Connected { .. }))
}

/// Decision 10 — a joined Strict seat's plaque window is the small one, on a player-built plaque and on a
/// village plaque the joiner generated itself: both lines, no button, no lineage. (Tier 3 S6b-1 B8: a Mirror
/// seat gets the button now, `game_harness_a_joined_mirror_seat_takes_a_copy_by_pointer_and_by_a`.)
/// Controller A and pointer presses where the button would stand change nothing on the client (the whole
/// window compared) and send no packet the idle window does not (the client's packets are tapped); the
/// server's copy of the joiner is untouched and the session stays. Close recaptures the cursor; so does
/// Escape (its `ClosePanel` arm, `close_topmost_ui_panel` then the recapture, as `lib.rs` runs it: the
/// key handler itself is not reachable from the harness).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joined_seats_plaque_window_is_the_small_one_and_sends_nothing() {
    for mode in [InventoryMode::Strict] {
        for village in [false, true] {
            let what = format!("{mode:?} village={village}");
            let (mut hg, mut server, slot, sent) = joined_tapped(&format!("joined-{mode:?}-{village}"), mode);
            assert_eq!(hg.state.world.plan_keep.role(), crate::plan_keep::KeepRole::Off, "{what}: a joined world keeps nothing");
            hg.state.gamepad.pad_for_test(0);
            let plan = design("Host Hall", 3);
            let (cell, _) = plaque_ahead(&mut hg, 0, &plan);
            for w in [&mut hg.state.world, &mut server.server.world] {
                w.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
                w.architect_plaques.insert(cell, ArchitectPlaqueData::from_plan(&plan));
                if village {
                    w.procgen_plaque_sources.insert(cell);
                }
            }
            hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
            server.server.players[slot].inventory.set_slot(5, Some(paper(2)));
            open_seat_0(&mut hg, cell);
            for _ in 0..3 {
                harness_step(&mut server, &mut hg);
            }
            assert!(shown_at(&hg, JOINED_KEPT_ON_HOST).is_some() && shown_at(&hg, JOINED_COPIES_ON_HOST).is_some(), "{what}: both lines");
            assert!(shown_at(&hg, TAKE_A_COPY).is_none() && shown_at(&hg, PRESS_A).is_none(), "{what}: no button");
            assert!(!painted(&hg).iter().any(|(t, _, _)| t == "Derivation chain:"), "{what}: never the lineage window");

            let before = window_state(&hg);
            let events = server.server.players[slot].window_events.last_number();
            let server_bag = server.server.players[slot].inventory.slots_iter().map(|s| s.cloned()).collect::<Vec<_>>();
            histogram(&sent);
            // Each measured step runs with the frame clock held (`still_step`): the frame runs no tick of its
            // own, so the step sends exactly its one input, and each window's expected input count is the
            // number of steps the test drives in it, counted here (review 3 of S6a, finding 7).
            let mut steps = 0u64;
            for _ in 0..9 {
                still_step(&mut server, &mut hg, &mut steps);
            }
            let idle = histogram(&sent);
            let idle_steps = std::mem::take(&mut steps);
            assert!(!idle.is_empty(), "{what}: the tap hears the client's idle traffic");

            // Where a button would stand: between the second line and Close, and the middle of the window.
            let line = shown_at(&hg, JOINED_COPIES_ON_HOST).unwrap();
            let close = shown_at(&hg, "Close").expect("Close");
            let gap = egui::pos2(line.center().x, (line.max.y + close.min.y) / 2.0);
            hg.state.gamepad.press_a_for_test(0);
            still_step(&mut server, &mut hg, &mut steps);
            hg.state.gamepad.release_a_for_test(0);
            still_step(&mut server, &mut hg, &mut steps);
            for at in [gap, line.center()] {
                for pressed in [None, Some(true), Some(false)] {
                    let mut ev = vec![egui::Event::PointerMoved(at)];
                    if let Some(pressed) = pressed {
                        ev.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
                    }
                    hg.state.renderer.egui.headless_events = ev;
                    still_step(&mut server, &mut hg, &mut steps);
                }
            }
            hg.state.renderer.egui.headless_events = vec![egui::Event::PointerGone];
            still_step(&mut server, &mut hg, &mut steps);
            let pressed = histogram(&sent);
            // Full counts, not only the types (review 2 of S6a): an extra packet of an idle type fails too.
            // One input per driven step, none extra (`still_step`; review 3: never the client's own input
            // counter, which an extra send would also move); every other type is counted exactly against the
            // idle window of the same nine steps.
            assert_eq!((idle_steps, steps), (9, 9), "{what}: nine steps in each window");
            let input = "ClientInput".to_string();
            assert_eq!(idle.get(&input).copied().unwrap_or(0) as u64, idle_steps, "{what}: idle: one input per step");
            assert_eq!(pressed.get(&input).copied().unwrap_or(0) as u64, steps, "{what}: pressed: one input per step, none extra");
            let others = |h: &BTreeMap<String, usize>| h.iter().filter(|(k, _)| **k != input).map(|(k, v)| (k.clone(), *v)).collect::<BTreeMap<_, _>>();
            assert_eq!(others(&pressed), others(&idle), "{what}: no packet beyond the idle traffic");
            assert_eq!(window_state(&hg), before, "{what}: A and the pointer changed nothing");
            for _ in 0..3 {
                harness_step(&mut server, &mut hg);
            }
            let sp = &server.server.players[slot];
            assert_eq!(sp.window_events.last_number(), events, "{what}: the server's window saw nothing");
            assert_eq!(sp.inventory.slots_iter().map(|s| s.cloned()).collect::<Vec<_>>(), server_bag, "{what}: nor its bag");
            assert!(connected(&hg), "{what}: the session stays");

            click_words(&mut hg, "Close", 0);
            assert_eq!(hg.state.players[0].pending_plaque, None, "{what}: Close closes");
            assert!(hg.state.input.cursor_captured, "{what}: Close recaptures the cursor");
            hg.state.players[0].hotbar_slot = 7;
            open_seat_0(&mut hg, cell);
            assert!(!hg.state.input.cursor_captured);
            assert!(hg.state.close_topmost_ui_panel(), "{what}: Escape closes the window");
            if !hg.state.p0_ui_modal_open() {
                hg.state.capture_cursor();
            }
            assert_eq!(hg.state.players[0].pending_plaque, None, "{what}: Escape closed it");
            assert!(hg.state.input.cursor_captured, "{what}: Escape recaptures the cursor");
            assert!(connected(&hg), "{what}: the session stays to the end");
        }
    }
}

/// A capture candidate over one fresh blank-paper tile two blocks east of seat 0, named `name`.
fn paper_capture(hg: &mut HeadlessGame, name: &str) -> crate::plan::PendingCapture {
    let feet = hg.state.players[0].player.pos.as_ivec3();
    let (x, y, z) = (feet.x + 2, feet.y - 1, feet.z + 2);
    hg.state.world.set_block(x, y, z, block::DIRT);
    hg.state.world.set_face_attachment((x, y, z), crate::mesh::Face::Top.index(), crate::world::FaceAttachment::BlueprintBlank);
    hg.state.world.set_block(x, y + 1, z, block::STONE);
    let mut candidate = crate::plan::capture(&hg.state.world, (x, y, z), "survival").expect("a capture");
    candidate.data.name = name.into();
    crate::plan::PendingCapture::begin(candidate, &hg.state.players[0].inventory)
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_full_bag_refuses_a_stamp_and_leaves_one_capture_for_later() {
    let mut hg = boot("full-stamp", LocalRouting::Standalone);
    let mut pending = paper_capture(&mut hg, "Roof");
    pending.parent_match = None;
    pending.mark_as_derivative = false;
    let pos = pending.candidate.tile_positions[0];
    let top = crate::mesh::Face::Top.index();
    for i in 0..36 {
        hg.state.players[0].inventory.set_slot(i, Some(ItemStack::new_block(block::STONE, 64)));
    }
    hg.state.players[0].pending_capture = Some(pending);
    hg.state.confirm_capture(0);
    assert!(hg.state.players[0].pending_capture.is_none());
    assert_eq!(hg.state.toast.as_ref().unwrap().0, crate::plan_mint::MAKE_ROOM_TOAST);
    assert!(copies(&hg, 0).is_empty());
    assert!(matches!(
        hg.state.world.face_attachment_at(pos, top),
        Some(crate::world::FaceAttachment::BlueprintBlank)
    ));

    hg.state.players[0].inventory.set_slot(35, None);
    let candidate = crate::plan::capture(&hg.state.world, pos, "survival").expect("the old paper survives");
    hg.state.players[0].pending_capture = Some(crate::plan::PendingCapture {
        candidate,
        parent_match: None,
        mark_as_derivative: false,
    });
    hg.state.confirm_capture(0);
    hg.state.confirm_capture(0);
    assert_eq!(copies(&hg, 0).len(), 1);
    assert_eq!(hg.state.world.face_attachment_at(pos, top), None);
    assert_eq!(hg.state.world.get_block(pos.0, pos.1, pos.2), block::DIRT);
}

fn committed(hg: &HeadlessGame, name: &str) -> PlanData {
    copies(hg, 0).into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("the capture «{name}» is in the bag"))
}

/// Decision 1 (commit 70a94767, its commit-time half) — the matched slot is rechecked at Confirm: with the
/// Save As box ticked against a Master in slot 3, a capture confirmed while the Master is still there
/// inherits its chain (the control); a plaque copy swapped into slot 3 in the commit frame itself (no
/// redraw between, so the display recheck has not run) gives a capture with its own link only.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_plaque_copy_swapped_into_the_parents_slot_at_confirm_gives_no_parent() {
    // Signed in: a signed-out screen may not type a Plan's name (the test below).
    let _signed_in = crate::save::signed_in_as(Some(&nostr::Keys::generate().public_key().to_hex()));
    let mut hg = boot("save-as-commit", LocalRouting::Standalone);
    assert_eq!(hg.state.plan_name_refusal(), None, "this seat may name its Plans");
    let master = PlanData { name: "The Master".into(), is_master: true, ..design("The Master", 2) };
    let copy = crate::plan_wash::washed(&master);
    assert!(!copy.is_master && !copy.derivation_chain.is_empty(), "a plaque copy: no Master, with a lineage");
    hg.state.players[0].inventory.set_slot(3, Some(ItemStack { item: Item::Plan(Box::new(master.clone())), count: 1 }));

    hg.state.players[0].pending_capture = Some(paper_capture(&mut hg, "Leg Master"));
    hg.state.confirm_capture(0);
    let a = committed(&hg, "Leg Master");
    assert_eq!(a.derivation_chain.len(), master.derivation_chain.len() + 1, "a Master parent: its chain, then the capture's own link");
    assert_eq!(a.derivation_chain[0].plan_name, "The Master");

    hg.state.players[0].pending_capture = Some(paper_capture(&mut hg, "Leg Copy"));
    hg.state.players[0].inventory.set_slot(3, Some(ItemStack { item: Item::Plan(Box::new(copy.clone())), count: 1 }));
    hg.state.confirm_capture(0);
    let b = committed(&hg, "Leg Copy");
    assert_eq!(b.derivation_chain.len(), 1, "a copy in the slot at Confirm: no parent, the capture's own link only");
    let inherited = |l: &DerivationLink| copy.derivation_chain.iter().any(|c| c.plan_hash == l.plan_hash) || l.plan_name == "The Master";
    assert!(!b.derivation_chain.iter().any(inherited), "nothing of the copy's lineage");

    hg.state.players[0].inventory.set_slot(3, Some(ItemStack { item: Item::Plan(Box::new(master.clone())), count: 1 }));
    let mut pending = paper_capture(&mut hg, "Leg Substitution");
    assert_eq!(pending.parent_for_display(&hg.state.players[0].inventory).as_deref(), Some("The Master"));
    hg.state.players[0].pending_capture = Some(pending);
    let mut other = master.clone();
    other.derivation_chain[0].plan_name = "Wrong ancestry".into();
    assert_eq!(crate::plan::content_hash(&master), crate::plan::content_hash(&other));
    hg.state.players[0].inventory.set_slot(3, Some(ItemStack { item: Item::Plan(Box::new(other)), count: 1 }));
    hg.state.confirm_capture(0);
    let c = committed(&hg, "Leg Substitution");
    assert_eq!(c.derivation_chain.len(), 1, "another Master in the slot cannot supply its lineage");
    assert_eq!(c.derivation_chain[0].plan_name, c.name);
}

/// A signed-out screen may not type a Plan's name: the capture dialog says so where the field would be, and
/// Confirm still puts the capture in the bag, under the name the game gives it.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_signed_out_capture_says_why_it_takes_no_name_and_is_kept() {
    let _signed_out = crate::save::signed_in_as(None);
    let mut hg = boot("capture-signed-out", LocalRouting::Standalone);
    hg.state.players[0].pending_capture = Some(paper_capture(&mut hg, "Typed Name"));
    hg.state.release_cursor();
    hg.frames(3);
    assert!(shown_at(&hg, crate::writing::WRITING_OFF_SHARED).is_some(), "{:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    assert!(shown_at(&hg, "Typed Name").is_none(), "no field to type in");
    click_words(&mut hg, "Confirm", 0);
    assert!(hg.state.players[0].pending_capture.is_none(), "confirmed");
    assert_eq!(copies(&hg, 0).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Plan: 1×1"], "one capture, its given name");
}

/// Decision 11's removals, as drawn: no licence label, picker or first-time licence screen.
const LICENCE_WORDS: [&str; 6] = ["CC-", "Rights Reserved", "Public Domain", "Licence:", "Pick a licence", "Your first Plan"];

fn no_licence(hg: &HeadlessGame, what: &str) {
    for (t, _, _) in painted(hg) {
        assert!(!LICENCE_WORDS.iter().any(|w| t.contains(w)), "{what}: a licence was drawn: {t:?}");
    }
}

/// Decision 11 — no window draws a licence. Inspect shows the Plan's three sizes and its block count and
/// no licence; a real two-link chain row shows the ancestor's own author (a distinct npub) beside that
/// row's tip control and no licence; with both the world's and the device's
/// `has_seen_license_onboarding` false, a first capture entered by a real Drafting Stamp right-click opens
/// the naming dialog at once (nothing to dismiss first), and it draws no licence either.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_no_window_draws_a_licence() {
    let mut hg = boot("licence", LocalRouting::Standalone);
    // Inspect.
    let mut sized = design("Sized", 5);
    (sized.width, sized.depth, sized.height) = (3, 2, 4);
    hg.state.players[0].inventory.set_slot(2, Some(ItemStack { item: Item::Plan(Box::new(sized)), count: 1 }));
    hg.state.players[0].pending_inspect = Some(2);
    hg.frames(3);
    no_licence(&hg, "Inspect");
    assert!(shown_at(&hg, "Footprint 3\u{00D7}2\u{00D7}4 \u{2022} 5 blocks").is_some(), "Inspect shows the sizes and the block count");
    hg.state.players[0].pending_inspect = None;
    hg.frames(2);

    // A real chain row, tips on.
    hg.state.sats_policy.bitcoin_enabled = true;
    hg.state.players[0].charter_allows_sats = true;
    let (ancestor, owner) = ("npub1ancestorqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq", "npub1ownerzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz");
    let plan = design("Hall", 3);
    let (cell, _) = plaque_ahead(&mut hg, 0, &plan);
    let link = |author: &str, name: &str| DerivationLink { author_npub: author.into(), plan_name: name.into(), ..plan.derivation_chain[0].clone() };
    hg.state.world.architect_plaques.insert(
        cell,
        ArchitectPlaqueData { chain: vec![link(ancestor, "Old Hall"), link(owner, "Hall")], ..ArchitectPlaqueData::from_plan(&plan) },
    );
    open_seat_0(&mut hg, cell);
    let shown_author = format!("{}\u{2026}", crate::display_text::short_author(ancestor, 12));
    assert_ne!(shown_author, format!("{}\u{2026}", crate::display_text::short_author(owner, 12)), "two distinct authors");
    let row = shown_at(&hg, &shown_author).expect("the ancestor's own author on its row");
    let tips = shown_all(&hg, "Tip 1 sat");
    assert!(tips.iter().any(|t| (t.center().y - row.center().y).abs() < row.height()), "beside that row's tip control: {tips:?} vs {row:?}");
    no_licence(&hg, "the chain row");
    click_words(&mut hg, "Close", 0);

    // The capture dialog, entered through the game driver, both onboarding flags false.
    hg.state.graphics.has_seen_license_onboarding = false;
    let mut meta = crate::save::load_world_meta(&hg.state.world_name);
    meta.has_seen_license_onboarding = false;
    crate::save::save_world_meta(&hg.state.world_name, &meta).expect("the world meta");
    let feet = hg.state.players[0].player.pos.as_ivec3();
    let (x, y, z) = (feet.x + 1, feet.y - 1, feet.z - 2);
    hg.state.world.set_face_attachment((x, y, z), crate::mesh::Face::Top.index(), crate::world::FaceAttachment::BlueprintBlank);
    hg.state.world.set_block(x, y + 1, z, block::STONE);
    let stamp = crate::crafting::Tool::new(crate::crafting::ToolType::DraftingStamp, crate::crafting::ToolMaterial::Iron);
    hg.state.players[0].inventory.set_slot(0, Some(ItemStack::new_tool(stamp)));
    hg.state.players[0].hotbar_slot = 0;
    look_at(&mut hg, 0, (x, y + 1, z));
    // The slot's old choice is not applied by the game's own capture driver (review of S6a, finding 11).
    hg.state.players[0].last_chosen_license = Some(crate::plan::PlanLicense::AllRightsReserved);
    right_click(&mut hg);
    let licence = hg.state.players[0].pending_capture.as_ref().map(|p| p.candidate.data.license);
    assert_eq!(licence, Some(crate::plan::PlanLicense::default()), "the Stamp opened a capture under the default licence");
    hg.frames(1);
    assert!(shown_at(&hg, "Name").is_some(), "the naming dialog, at once: {:?}", painted(&hg).iter().map(|p| &p.0).collect::<Vec<_>>());
    no_licence(&hg, "the capture dialog");
    assert_eq!(hg.state.players[0].pending_capture.as_ref().map(|p| p.candidate.data.license), Some(crate::plan::PlanLicense::default()), "still the default once drawn");
}

/// Decision 10 — `the_plaque_window_takes_a_copy_on_each_routing`'s two hosting legs. The owner's own seat
/// on a host lending to a real joiner gets the lineage window with its button (never the joined seat's
/// small one) and a click buys; a two-world (`--no-lend`) host's seat gets the lineage and the asleep line,
/// and no button.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_the_plaque_window_takes_a_copy_on_each_routing_on_a_hosting_machine() {
    use crate::hosted_server::{HostWorld, HostedServer, RemoteTransport};
    use crate::transport::ClientTransport as _;
    for lend in [true, false] {
        let what = if lend { "lending host" } else { "two-world host" };
        let mut hg = boot(&format!("hosting-{lend}"), LocalRouting::Standalone);
        let _flag = (!lend).then(crate::hosted_server::NoLendForTest::on);
        let s = &mut hg.state;
        let host = HostedServer::start_host(
            1,
            s.world_name.clone(),
            s.biome_gen.seed,
            0,
            RemoteTransport::WebSocket { port: 0 },
            if lend { HostWorld::Lent } else { HostWorld::Owned },
        )
        .expect("a host");
        s.hosted_server = Some(host);
        s.fix_keep_role();
        let guest = hg.state.hosted_server.as_mut().unwrap().attach_test_remote();
        let req = crate::remote_client::build_join_request_guest("Visitor", 0);
        guest.send_to_server(&crate::protocol::serialize_packet(crate::protocol::PacketType::JoinRequest, &req));
        let _ = hg.logical_ticks(8);
        assert!(hg.state.hosted_server.as_ref().unwrap().server.players.iter().any(|p| p.server_simulated), "{what}: a real joiner");
        assert!(!hg.state.joined());
        let plan = design(&format!("Hosted {lend}"), 3);
        let (cell, award) = plaque_ahead(&mut hg, 0, &plan);
        hg.state.world.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
        if lend {
            assert_eq!(hg.state.world.plan_keep.role(), crate::plan_keep::KeepRole::Keeps, "{what}: its world keeps");
            crate::plan_keep::install_built(&mut hg.state.world, cell, &plan);
        } else {
            assert_eq!(hg.state.world.plan_keep.role(), crate::plan_keep::KeepRole::Asleep, "{what}: its world sleeps");
        }
        hg.state.world.architect_plaques.insert(cell, ArchitectPlaqueData::from_plan(&plan));
        hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
        open_seat_0(&mut hg, cell);
        assert!(painted(&hg).iter().any(|(t, _, _)| t == "Derivation chain:"), "{what}: the lineage window");
        assert!(shown_at(&hg, JOINED_KEPT_ON_HOST).is_none(), "{what}: not the joined seat's small window");
        if lend {
            click_words(&mut hg, TAKE_A_COPY, 0);
            assert_eq!((paper_count(&hg, 0), copies(&hg, 0)), (1, vec![crate::plan_copy::handed_unmarked(&award)]), "{what}: one paper for one Plan");
        } else {
            assert!(shown_at(&hg, crate::plan_copy::CopyRefusal::Asleep.words()).is_some(), "{what}: the asleep line");
            assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "{what}: no button");
        }
        click_words(&mut hg, "Close", 0);
        assert!(hg.state.input.cursor_captured, "{what}: Close recaptures the cursor");
    }
}

/// `a_spectator_sees_the_lineage_and_cannot_take_a_copy_and_an_adventure_seat_can`, the drawn window: a
/// Spectator seat with paper sees the lineage and no button, and A buys nothing; an Adventure seat at the
/// same plaque gets the button and its click buys one for one paper. (The direct `take_local` with paper in
/// a free place is the in-crate half.)
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_spectators_plaque_window_has_no_button_and_an_adventure_seats_has() {
    let mut hg = boot("spectator", LocalRouting::Standalone);
    hg.state.gamepad.pad_for_test(0);
    let plan = design("Watched", 3);
    let (cell, award) = plaque_ahead(&mut hg, 0, &plan);
    hg.state.world.architect_plaques.insert(cell, ArchitectPlaqueData::from_plan(&plan));
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    hg.state.set_play_mode(PlayMode::Spectator);
    hg.state.players[0].pending_plaque = Some(cell);
    hg.frames(4);
    assert!(painted(&hg).iter().any(|(t, _, _)| t == "Derivation chain:"), "the Spectator sees the lineage");
    assert!(shown_at(&hg, TAKE_A_COPY).is_none(), "and no button");
    let bag = hg.state.players[0].inventory.slots_iter().map(|s| s.cloned()).collect::<Vec<_>>();
    super::plaque_window::tap_a(&mut hg, 0);
    assert_eq!(hg.state.players[0].inventory.slots_iter().map(|s| s.cloned()).collect::<Vec<_>>(), bag, "A buys nothing");
    hg.state.set_play_mode(PlayMode::Adventure);
    hg.state.players[0].pending_plaque = Some(cell);
    hg.frames(3);
    let at = shown_at(&hg, TAKE_A_COPY).expect("an Adventure seat gets the button").center();
    click_point(&mut hg, at);
    assert_eq!(copies(&hg, 0), vec![crate::plan_copy::handed_unmarked(&award)], "and its click buys one");
    assert_eq!(paper_count(&hg, 0), 1, "for one paper");
}

/// Tier 3 S6b-1 (B8, plan §5.1) — a joined Mirror seat 0's plaque window: the button and its price line (one
/// paper here); a pointer press reads the plaque from the host (packet 81), the verified copy is taken, one
/// paper is paid on both sides and the canonical copy lands in the bag; then the same by A on the seat's own
/// controller. A second take with no paper left stops at "You need Blueprint Paper" and pays nothing.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joined_mirror_seat_takes_a_copy_by_pointer_and_by_a() {
    let (mut hg, mut server, slot, sent) = joined_tapped("joined-mirror-take", InventoryMode::Mirror);
    hg.state.gamepad.pad_for_test(0);
    let plan = design("Host Hall", 3);
    let (cell, _) = plaque_ahead(&mut hg, 0, &plan);
    for w in [&mut hg.state.world, &mut server.server.world] {
        w.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
        w.architect_plaques.insert(cell, ArchitectPlaqueData::from_plan(&plan));
    }
    crate::plan_keep::install_built(&mut server.server.world, cell, &plan);
    let canonical = crate::plan_copy::canonical_copy(&crate::plan_wash::washed(&plan));
    hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
    server.server.players[slot].inventory.set_slot(5, Some(paper(2)));
    open_seat_0(&mut hg, cell);
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert!(shown_at(&hg, TAKE_A_COPY).is_some(), "the button");
    assert!(shown_at(&hg, crate::plan_copy::COSTS_ONE_PAPER).is_some(), "its price line");
    assert!(shown_at(&hg, JOINED_COPIES_ON_HOST).is_none(), "not the host-only line");
    histogram(&sent);
    click_words(&mut hg, TAKE_A_COPY, 0);
    let mut took = false;
    for _ in 0..80 {
        harness_step(&mut server, &mut hg);
        if !copies(&hg, 0).is_empty() {
            took = true;
            break;
        }
    }
    let h = histogram(&sent);
    assert!(h.get("PlanBody").copied().unwrap_or(0) >= 1, "the press read the plaque: {h:?}");
    assert!(took, "the copy landed");
    assert_eq!(copies(&hg, 0), vec![canonical.clone()], "the canonical copy");
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    assert_eq!(paper_count(&hg, 0), 1, "one paper paid here");
    let server_paper = |s: &crate::hosted_server::HostedServer| {
        crate::window_events::effective_inventory(&s.server.players[slot]).slots_iter().flatten().filter(|st| st.item == Item::Block(block::BLUEPRINT_PAPER)).map(|st| u32::from(st.count)).sum::<u32>()
    };
    assert_eq!(server_paper(&server), 1, "and on the host's copy");

    // By A, on the seat's own controller.
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    hg.state.gamepad.press_a_for_test(0);
    harness_step(&mut server, &mut hg);
    hg.state.gamepad.release_a_for_test(0);
    for _ in 0..80 {
        harness_step(&mut server, &mut hg);
        if copies(&hg, 0).len() == 2 {
            break;
        }
    }
    assert_eq!(copies(&hg, 0).len(), 2, "A took a second copy");
    assert_eq!(paper_count(&hg, 0), 0);

    // No paper left: the host says paid, so the flow stops at the head.
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    click_words(&mut hg, TAKE_A_COPY, 0);
    for _ in 0..40 {
        harness_step(&mut server, &mut hg);
    }
    assert_eq!(copies(&hg, 0).len(), 2, "nothing taken without paper");
    assert!(shown_at(&hg, crate::plan_copy::CopyRefusal::NoPaper.words()).is_some(), "the window says why");
    assert!(connected(&hg));
}

/// Fix round 2 (recheck) — the same-frame Close race: the copy's last chunk arrives in the very frame the seat
/// closes its window, by B and by the pointer's Close. The take is decided after the frame's input is handled,
/// so nothing is taken and no paper is paid on either side.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joined_window_closed_in_the_frame_its_copy_arrives_takes_nothing() {
    for by_b in [true, false] {
        let what = if by_b { "B" } else { "pointer Close" };
        let (mut hg, mut server, slot, sent) = joined_tapped(&format!("joined-close-race-{by_b}"), InventoryMode::Mirror);
        hg.state.gamepad.pad_for_test(0);
        let plan = design(&format!("Race {by_b}"), 3);
        let (cell, _) = plaque_ahead(&mut hg, 0, &plan);
        for w in [&mut hg.state.world, &mut server.server.world] {
            w.set_block(cell.0, cell.1, cell.2, block::ARCHITECT_PLAQUE);
            w.architect_plaques.insert(cell, ArchitectPlaqueData::from_plan(&plan));
        }
        crate::plan_keep::install_built(&mut server.server.world, cell, &plan);
        hg.state.players[0].inventory.set_slot(5, Some(paper(2)));
        server.server.players[slot].inventory.set_slot(5, Some(paper(2)));
        open_seat_0(&mut hg, cell);
        for _ in 0..3 {
            harness_step(&mut server, &mut hg);
        }
        let close = shown_at(&hg, "Close").expect("the window's Close").center();
        click_words(&mut hg, TAKE_A_COPY, 0);
        if !by_b {
            // The pointer moves to Close and goes down; it comes up (the click) in the frame the copy arrives.
            super::plaque_window::pointer(&mut hg, close, None);
            super::plaque_window::pointer(&mut hg, close, Some(true));
        }
        histogram(&sent);
        for _ in 0..6 {
            server.tick();
        }
        assert!(server.plan_offer(slot).is_some(), "{what}: the whole copy is on its way");
        if by_b {
            hg.state.gamepad.press_b_for_test(0);
            hg.frames(1);
        } else {
            super::plaque_window::pointer(&mut hg, close, Some(false));
        }
        assert_eq!(hg.state.players[0].pending_plaque, None, "{what}: the window closed in that frame");
        for _ in 0..10 {
            harness_step(&mut server, &mut hg);
        }
        let h = histogram(&sent);
        assert_eq!(h.get("ItemAction").copied().unwrap_or(0), 0, "{what}: no take was sent: {h:?}");
        assert!(copies(&hg, 0).is_empty(), "{what}: nothing taken");
        assert_eq!(paper_count(&hg, 0), 2, "{what}: no paper paid here");
        let server_paper = crate::window_events::effective_inventory(&server.server.players[slot])
            .slots_iter()
            .flatten()
            .filter(|st| st.item == Item::Block(block::BLUEPRINT_PAPER))
            .map(|st| u32::from(st.count))
            .sum::<u32>();
        assert_eq!(server_paper, 2, "{what}: nor on the host's copy");
    }
}
