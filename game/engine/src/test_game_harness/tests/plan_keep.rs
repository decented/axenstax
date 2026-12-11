//! Tier 3 S6a step F1a — the keep through the real game (local GPU): a plaque is bound on a standalone and a
//! `--solo-hosted` execution, a standalone session in a `--no-lend` process keeps as usual, and a
//! commission finished through the client's own caller binds its plaque.
use super::*;
use crate::block;
use crate::local_routing::LocalRouting;
use crate::plan::{CapturedCell, ConstructionAnchorData, PlanData};
use crate::plan_keep::KeepRole;
use crate::plan_wash::washed;

fn unique(tag: &str) -> String {
    format!("plan-keep-{tag}-{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_alphanumeric(), "-")
}

/// A design of three stone cells in a row, its own self link in its chain.
fn design(name: &str) -> PlanData {
    let mut p = PlanData::debug_3x3_stone();
    p.name = name.into();
    p.cells = (0..3).map(|rx| CapturedCell { rx, ry: 0, rz: 0, block_id: block::STONE, meta: 0 }).collect();
    (p.width, p.depth, p.height) = (3, 1, 1);
    p.derivation_chain = vec![crate::plan::DerivationLink {
        author_npub: String::new(),
        plan_name: name.into(),
        license: crate::plan::PlanLicense::default(),
        captured_at: 0,
        plan_hash: crate::plan::content_hash(&p),
    }];
    p
}

/// Start a creative build of `plan` beside player 0, run the game's own ticks until it finishes, and assert
/// its plaque copies the washed body.
fn build_and_copy(game: &mut HeadlessGame, plan: &PlanData, what: &str) {
    let at = game.state.players[0].player.pos.as_ivec3();
    let anchor = (at.x + 4, at.y + 3, at.z + 4);
    for x in 0..3 {
        game.state.world.set_block(anchor.0 + x, anchor.1, anchor.2, block::STONE);
    }
    game.state.world.construction_anchors.insert(
        anchor,
        ConstructionAnchorData {
            plan: plan.clone(),
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: Vec::new(),
            is_creative_build: true,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    for _ in 0..100 {
        if !game.state.world.construction_anchors.contains_key(&anchor) {
            break;
        }
        game.logical_ticks(4);
    }
    assert!(!game.state.world.construction_anchors.contains_key(&anchor), "{what}: the build finished");
    let cell = (anchor.0 + 1, anchor.1 + 1, anchor.2);
    assert_eq!(game.state.world.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE, "{what}: the plaque");
    let award = washed(plan);
    assert_eq!(game.state.world.plan_keep.binding(cell).map(|b| b.marker), Some(crate::plan::marker(&award)), "{what}");
    assert_eq!(crate::plan_copy::body_for(&mut game.state.world, cell), Ok(award), "{what}: the copy");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_plaque_is_bound_on_each_execution() {
    isolate_saves();
    for route in [LocalRouting::Standalone, LocalRouting::SoloHosted] {
        let mut game = HeadlessGame::boot_into_world_routed(&unique(&format!("{route:?}")), route);
        assert_eq!(game.state.world.plan_keep.role(), KeepRole::Keeps, "{route:?}");
        build_and_copy(&mut game, &design(&format!("Built {route:?}")), &format!("{route:?}"));
    }
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_standalone_session_in_a_process_with_the_flag_keeps_as_usual() {
    isolate_saves();
    let _flag = crate::hosted_server::NoLendForTest::on();
    let mut game = HeadlessGame::boot_into_world(&unique("flagged"));
    assert!(game.state.hosted_server.is_none(), "a standalone session");
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Keeps);
    build_and_copy(&mut game, &design("Flagged Standalone"), "standalone under --no-lend");
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_commissioned_build_binds_its_plaque() {
    isolate_saves();
    let mut game = HeadlessGame::boot_into_world(&unique("commission"));
    let at = game.state.players[0].player.pos;
    let site = [at.x as i32 + 3, at.y as i32 + 2, at.z as i32];
    let plan = design("Commissioned Here");
    crate::entity::spawn_mob(&mut game.state.ecs, crate::mob::MobType::Villager, glam::Vec3::new(site[0] as f32, site[1] as f32, site[2] as f32 + 0.5));
    let id = game.state.ecs.query::<&crate::entity::MobKind>().iter().map(|(id, _)| id).last().expect("a villager");
    let commission = crate::builder::BuilderCommission {
        plan: plan.clone(),
        anchor: site,
        rotations: 0,
        locked_materials: Vec::new(),
        fee_sats: 0,
        commissioner_npub: "local-player-0".into(),
        village_id: None,
        workstation: [site[0] - 1, site[1], site[2]],
        status: crate::builder::CommissionStatus::PathingToSite,
        created_tick: 0,
        status_entered_tick: 0,
    };
    let vc = crate::villager::VillagerComponent {
        profession: crate::villager::Profession::Builder,
        claimed_workstation: Some([site[0] - 1, site[1], site[2]]),
        commission: Some(commission),
        ..Default::default()
    };
    let _ = game.state.ecs.insert_one(id, vc);
    let before: std::collections::BTreeSet<_> = game.state.world.architect_plaques.keys().copied().collect();
    let mut cell = None;
    for _ in 0..600 {
        game.state.tick_builder_commissions();
        game.state.tick_counter += 1;
        cell = game.state.world.architect_plaques.keys().copied().find(|c| !before.contains(c));
        if cell.is_some() {
            break;
        }
    }
    let cell = cell.expect("the Builder finished");
    let award = washed(&plan);
    assert_eq!(crate::plan_copy::body_for(&mut game.state.world, cell), Ok(award));
}

/// `GameState::fix_keep_role` on a real joined client: its world keeps nothing (the world-side half is
/// `test_integration::plan_keep::a_joined_clients_world_keeps_nothing`).
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_joined_clients_keep_is_off() {
    isolate_saves();
    let (mut hg, _server, _slot) = joined_window_client_mode("plan-keep-joined", crate::action_identity::InventoryMode::Mirror);
    assert!(hg.state.joined());
    // The rig grafts a connection onto a booted world; enter the host's world through the real joined
    // entry (`enter_joined_world` → `apply_world_rules` → `fix_keep_role`), from its own JoinAccept.
    hg.state.handover_test_adopt_joined_world();
    assert_eq!(hg.state.world.plan_keep.role(), KeepRole::Off);
    assert!(hg.state.world.plan_keep.is_empty());
}

// ── Tier 3 S6a step F1b ─────────────────────────────────────────────

/// Step F1b — the admission is asked by the real `choose_auto_build` (the wiring the in-crate Budget tests,
/// which call `plan::start_admitted_build`, cannot see): with the share injected below one award, a Survival
/// seat's Auto start is refused with the keep's words, no anchor is made and the bag keeps its stone; with the
/// share back, the same start goes ahead and locks the stone.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_build_that_would_pass_the_keeps_share_cannot_start_and_locks_no_material() {
    isolate_saves();
    let mut game = HeadlessGame::boot_into_world(&unique("auto-full"));
    game.state.is_creative = false;
    let plan = design("Auto Wall");
    let at = game.state.players[0].player.pos.as_ivec3();
    let anchor = [at.x + 5, at.y + 3, at.z + 5];
    for x in 0..3 {
        game.state.world.set_block(anchor[0] + x, anchor[1], anchor[2], block::STONE);
        for y in 1..4 {
            game.state.world.set_block(anchor[0] + x, anchor[1] + y, anchor[2], block::AIR);
        }
    }
    let inv = &mut game.state.players[0].inventory;
    *inv = crate::inventory::Inventory::new();
    assert!(inv.add_item(crate::item::ItemStack::new_block(block::STONE, 3)).is_none());
    let quote = crate::plan::quote_rows(&crate::places::paid_cells(
        &game.state.world,
        &plan,
        (anchor[0], anchor[1], anchor[2]),
        0,
    ));
    let stone = |g: &HeadlessGame| crate::plan::inventory_block_count(&g.state.players[0].inventory, block::STONE);

    {
        let _share = crate::plan_keep::ShareForTest::set(1);
        game.state.players[0].pending_build_choice = Some((plan.clone(), anchor, 0, quote.clone()));
        game.state.choose_auto_build(0, &plan, anchor, 0);
        assert!(game.state.world.construction_anchors.is_empty(), "no anchor");
        assert_eq!(stone(&game), 3, "the bag keeps its stone");
        let toast = game.state.toast.as_ref().map(|t| t.0.clone());
        assert_eq!(toast.as_deref(), Some(crate::plan_keep::KeepRefusal::KeepFull.words()));
    }
    game.state.players[0].pending_build_choice = Some((plan.clone(), anchor, 0, quote));
    game.state.choose_auto_build(0, &plan, anchor, 0);
    assert!(game.state.world.construction_anchors.contains_key(&(anchor[0], anchor[1], anchor[2])), "it starts");
    assert_eq!(stone(&game), 0, "and locks its stone");
}

/// Step F1b (F1a left this branch untested) — `fix_keep_role`'s Asleep arm for the client world of a
/// two-world `--no-lend` host: attached as both real attach sites do (`hosted_server = Some(..)`, then
/// `fix_keep_role()`), the host's own world and its owning server's world both sleep. When hosting stops
/// (the world-exit teardown drops the server) the client world stays asleep: the role is fixed when a world
/// is entered, and only the next entry (here the lobby's real reopen) wakes it.
#[test]
#[ignore = "needs a GPU adapter holding the block atlas"]
fn game_harness_a_no_lend_hosts_own_world_sleeps_until_it_is_entered_again() {
    use crate::hosted_server::{HostWorld, HostedServer, RemoteTransport};
    isolate_saves();
    let _flag = crate::hosted_server::NoLendForTest::on();
    let name = unique("no-lend-host");
    let mut game = HeadlessGame::boot_into_world(&name);
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Keeps, "a standalone session keeps");
    let s = &mut game.state;
    let host = HostedServer::start_host(
        1,
        s.world_name.clone(),
        s.biome_gen.seed,
        0,
        RemoteTransport::WebSocket { port: 0 },
        HostWorld::Owned,
    )
    .expect("a --no-lend host");
    assert!(host.mirrors_host_plots(), "a two-world host");
    assert_eq!(host.server.world.plan_keep.role(), KeepRole::Asleep, "its owning server sleeps");
    s.hosted_server = Some(host);
    s.fix_keep_role();
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Asleep, "the host's own world sleeps");

    game.state.hosted_server = None;
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Asleep, "hosting stopped: still asleep");
    assert!(game.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    game.reopen_world(&name);
    assert!(game.state.hosted_server.is_none());
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Keeps, "entered again: it keeps");
}

/// The field 65 bytes in `name`'s `world.dat`.
fn keep_field(name: &str) -> Vec<u8> {
    let bytes = std::fs::read(crate::save::world_dir(name).join("world.dat")).expect("world.dat");
    bincode::serialize(&crate::save::read_world_save(&bytes).expect("reads").plan_keep).unwrap()
}

/// Tier 3 S6a F2b — `a_two_world_hosts_keep_sleeps` on the host client's own world (the owning server's
/// legs are `test_integration::plan_keep_save::a_two_world_hosts_keep_sleeps`): a world saved awake with a
/// bound plaque is entered, a real `--no-lend` host is started over it (the client world sleeps), and a
/// one-cell build, whose last stamp and plaque share a cell, is finished there by the game's own hosted
/// frames (`network_receive` included, the owning server ticked as the main loop ticks it): it gets its lineage
/// row and no binding on the host's world, the build reaches the owning server's world and nothing is bound
/// there, and the row stands after a reopen. The plaque bound before the session keeps its binding, no copy is taken, and the save
/// writes the keep back byte for byte.
#[test]
#[ignore = "the documented --no-lend split (CLAUDE.md BRIDGE, predates S6a): a build the host's own world finishes never reaches the owning server's second copy, and the next receive puts the host's plaque cell back to air; the in-crate owning-server leg covers S6a's rule; needs a GPU adapter"]
fn game_harness_a_two_world_hosts_keep_sleeps() {
    use crate::hosted_server::{HostWorld, HostedServer, RemoteTransport};
    isolate_saves();
    let _flag = crate::hosted_server::NoLendForTest::on();
    let name = unique("two-world-host");
    let mut game = HeadlessGame::boot_into_world(&name);
    let before_plan = design("Bound Before");
    build_and_copy(&mut game, &before_plan, "before the session");
    let at = game.state.players[0].player.pos.as_ivec3();
    let bound = (at.x + 4 + 1, at.y + 3 + 1, at.z + 4);
    assert!(game.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    let before = keep_field(&name);
    game.reopen_world(&name);
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Keeps);

    let s = &mut game.state;
    let host = HostedServer::start_host(1, s.world_name.clone(), s.biome_gen.seed, 0, RemoteTransport::WebSocket { port: 0 }, HostWorld::Owned)
        .expect("a --no-lend host");
    assert_eq!(host.server.world.plan_keep.role(), KeepRole::Asleep, "its owning server sleeps");
    s.hosted_server = Some(host);
    s.fix_keep_role();
    assert_eq!(game.state.world.plan_keep.role(), KeepRole::Asleep, "the host's own world sleeps");
    assert!(game.state.world.plan_keep.binding(bound).is_some(), "the plaque bound before the session keeps its binding");
    assert_eq!(crate::plan_copy::body_for(&mut game.state.world, bound), Err(crate::plan_copy::CopyRefusal::Asleep));

    // A one-cell build, finished by the game's own hosted ticks.
    let mut one = design("One Cell");
    one.cells.truncate(1);
    (one.width, one.depth, one.height) = (1, 1, 1);
    one.derivation_chain[0].plan_hash = crate::plan::content_hash(&one);
    let at = game.state.players[0].player.pos.as_ivec3();
    let anchor = (at.x - 6, at.y + 3, at.z - 6);
    game.state.world.set_block(anchor.0, anchor.1, anchor.2, block::STONE);
    game.state.world.construction_anchors.insert(
        anchor,
        ConstructionAnchorData {
            plan: one.clone(),
            rotations: 0,
            anchor,
            placed_index: 0,
            locked_materials: Vec::new(),
            is_creative_build: true,
            pace_divider: 1,
            pace_counter: 0,
            builder_credit: None,
        },
    );
    // The game's normal frame (`update_and_render`: `network_receive`, the client's ticks, the input send and
    // the owning server's tick, at the wall clock's rate), never a hand-made tick sequence (review of S6a,
    // the GPU twin's two gaps).
    let server_bindings = |g: &HeadlessGame| {
        let w = &g.state.hosted_server.as_ref().expect("still hosting").server.world;
        let mut v = w.plan_keep.bindings().collect::<Vec<_>>();
        v.sort_by_key(|(c, _)| *c);
        v
    };
    let bound_on_server = server_bindings(&game);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
    while game.state.world.construction_anchors.contains_key(&anchor) {
        assert!(std::time::Instant::now() < deadline, "the one-cell build never finished");
        game.frames(1);
    }
    let cell = (anchor.0, anchor.1 + 1, anchor.2);
    let on_server = |g: &HeadlessGame| g.state.hosted_server.as_ref().expect("still hosting").server.world.get_block(cell.0, cell.1, cell.2);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while on_server(&game) != block::ARCHITECT_PLAQUE && std::time::Instant::now() < deadline {
        game.frames(1);
    }
    let settle = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < settle {
        game.frames(1);
    }
    // The owning server's world: the build reached it, and nothing was bound there.
    let w = &game.state.world;
    let sw = &game.state.hosted_server.as_ref().expect("still hosting").server.world;
    // Asserted last (below), so every other leg is checked first: see the bug on the attribute.
    let reached = sw.get_block(cell.0, cell.1, cell.2);
    assert_eq!(sw.plan_keep.binding(cell), None, "the owning server bound nothing at the new plaque");
    assert_eq!(server_bindings(&game), bound_on_server, "nor anywhere else");
    assert_eq!(w.get_block(cell.0, cell.1, cell.2), block::ARCHITECT_PLAQUE, "its plaque");
    assert_eq!(w.architect_plaques.get(&cell).map(|r| &r.chain), Some(&one.derivation_chain), "the row, after the loopback drained");
    assert_eq!(w.plan_keep.binding(cell), None, "and no binding");
    assert!(w.plan_keep.binding(bound).is_some(), "the earlier binding stands");

    assert!(game.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    assert_eq!(keep_field(&name), before, "the keep is saved back byte for byte");
    game.reopen_world(&name);
    assert!(game.state.world.architect_plaques.contains_key(&cell), "the one-cell build's row after a reopen");
    assert_eq!(reached, block::ARCHITECT_PLAQUE, "the build reached the owning server");
}
