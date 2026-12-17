//! Tier 3 S6b-2 fix F1 (independent review blocker 1) — a joined Mirror seat confirms a capture through the
//! production client path (`GameState::confirm_capture`): the Plan in its bag is marked, the ordered
//! `PlanMinted` parks the host's pending capture, and the client's file-form `Capture { mint_seq }` upload
//! follows it, so the host's maker row names the joiner's key. Spec 04 §4.2k, Spec 08 §9.0.4.
use super::*;
use crate::action_identity::InventoryMode;
use crate::authorship::AuthorKey;
use crate::play_mode::PlayMode;
use crate::plan_tables::Drew;
use crate::world::FaceAttachment;

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joined_capture_confirmed_credits_the_joiners_key_on_the_host() {
    isolate_saves();
    let tag = format!("joined-capture-credit-{}", std::process::id());
    let mut hg = HeadlessGame::boot_into_world(&tag);
    hg.state.set_play_mode(PlayMode::Survival);
    let mut server = crate::hosted_server::HostedServer::start(
        0,
        format!("{tag}-server"),
        42,
        0,
        crate::hosted_server::RemoteTransport::WebSocket { port: 0 },
    )
    .expect("dedicated server starts");
    server.select_inventory_mode(InventoryMode::Mirror).expect("the session mode, before joining");
    server.server.difficulty = crate::survival::Difficulty::Peaceful;
    server.server.world.plan_keep.set_role(crate::plan_keep::KeepRole::Keeps);
    hg.state.remote_client = Some(crate::remote_client::RemoteClient::from_transport(
        Box::new(server.attach_test_remote()),
        crate::remote_client::build_join_request_guest("Drawer", 0),
        None,
    ));
    for _ in 0..5 {
        harness_step(&mut server, &mut hg);
    }
    hg.state.handover_test_adopt_joined_world();
    assert!(hg.state.joined());
    let slot = server.server.players.len() - 1;
    // A signed joiner (the credit is a verified npub's): the key as the join verifier would have stored it.
    server.server.players[slot].verified_pubkey = Some([7; 32]);
    let key = Drew::Key(AuthorKey::Npub(crate::hosted_server::verified_npub(Some([7; 32])).expect("an npub")));
    hg.state.ecs.clear();
    let feet = clear_pad(&mut hg, Some(&mut server));
    for _ in 0..3 {
        harness_step(&mut server, &mut hg);
    }
    // The same paper patch with a small build on it, in both worlds, two east of the joiner.
    let floor = (feet[0] + 2, feet[1] - 1, feet[2]);
    for w in [&mut hg.state.world, &mut server.server.world] {
        for dx in 0..2 {
            w.set_block(floor.0 + dx, floor.1, floor.2, crate::block::STONE);
            w.set_face_attachment((floor.0 + dx, floor.1, floor.2), crate::mesh::Face::Top.index(), FaceAttachment::BlueprintBlank);
        }
        w.set_block(floor.0, floor.1 + 1, floor.2, crate::block::OAK_PLANKS);
    }
    let candidate = crate::plan::capture(&hg.state.world, floor, "survival").expect("a capture");
    let design = crate::plan_wash::design_hash(&candidate.data);
    hg.state.players[0].pending_capture =
        Some(crate::plan::PendingCapture { candidate, parent_match: None, mark_as_derivative: false });
    hg.state.confirm_capture(0);
    let held = hg.state.players[0]
        .inventory
        .slots_iter()
        .find_map(|s| match s.map(|s| &s.item) {
            Some(crate::item::Item::Plan(p)) if p.marker.is_none() => Some(p.clone()),
            _ => None,
        })
        .expect("the capture is in the bag");
    let mark = held.mark.expect("a joined capture is marked");
    assert_eq!(crate::plan_wash::design_hash(&held), design, "the mark is not in the design hash");
    for _ in 0..20 {
        harness_step(&mut server, &mut hg);
    }
    let maker = server.server.world.plan_tables.makers.get(&design).and_then(|r| r.drew.clone());
    assert_eq!(maker, Some(key), "the host's maker row names the joiner's key");
    let row = server.server.world.plan_tables.marks.get(&mark).expect("the host recorded the mark row");
    assert_eq!(row.design_hash, design);
    assert!(server.upload_seat_for_test(slot).is_none_or(|s| s.pending.is_empty()), "the pending capture was taken");
}
