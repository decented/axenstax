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
    p.cells = (0..3).map(|rx| CapturedCell { rx, ry: 0, rz: 0, block_id: block::STONE }).collect();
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
