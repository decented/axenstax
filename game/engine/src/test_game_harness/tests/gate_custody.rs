//! Railway custody on a cold reopen of both ends. Only the profile files, world
//! roots and the test's expected observations survive the two old game instances.
use super::super::plan_maker;
use super::*;
use crate::hosted_server::HostedServer;
use crate::item::{Item, ItemStack};
use crate::save::{self, SavedSlot};
use crate::sim_lend::OwnedSimParts;
use crate::world::World;
use crate::{block, plan};

/// A real three-stone capture, with its maker's row in the world and time in
/// the sun advanced to development. The stack is small enough to count exactly.
pub(super) fn equip(h: &mut Home) -> plan::PlanData {
    h.hg.state.players[0].inventory.clear();
    let slot = plan_maker::capture_at_seat_0(&mut h.hg, 400);
    let mut design = plan_maker::held(&h.hg, slot);
    for _ in 0..plan::DEVELOP_THRESHOLD_TICKS {
        design.develop_state.advance_sun_tick();
    }
    assert!(design.develop_state.is_developed());
    let seat = &mut h.hg.state.players[0];
    seat.inventory.set_slot(
        slot,
        Some(ItemStack {
            item: Item::Plan(Box::new(design.clone())),
            count: 1,
        }),
    );
    seat.inventory
        .set_slot(7, Some(ItemStack::new_block(block::STONE, 17)));
    seat.hotbar_slot = 8;
    check_mark(&h.hg.state.world, &design);
    design
}

pub(super) fn check_mark(world: &World, design: &plan::PlanData) {
    let key = design.mark.expect("a marked Plan");
    let row = &world.plan_tables.marks[&key];
    let hash = crate::plan_wash::design_hash(design);
    assert_eq!(row.design_hash, hash);
    assert!(crate::plan_mark::verify_mark(&row.mark(key), &hash));
}

fn start_work(h: &mut Home, design: &plan::PlanData) -> (Cell, Cell) {
    let (x, y, z) = gates::buffer_of(h.keystone);
    let anchor = (x + 3, y - 1, z - 5);
    let chest = (x + 1, y, z - 2);
    let s = &mut h.hg.state;
    assert!(!s.is_creative);
    for dx in 0..3 {
        s.world
            .set_block(anchor.0 + dx, y - 1, anchor.2, block::STONE);
        s.world.set_block(anchor.0 + dx, y, anchor.2, block::AIR);
    }
    s.world.set_block(chest.0, chest.1, chest.2, block::CHEST);
    s.world.insert_chest(chest, crate::chest::ChestData::new());
    s.players[0].pending_build_choice =
        Some((design.clone(), anchor.into(), 0, vec![(block::STONE, 3)]));
    s.choose_auto_build(0, design, anchor.into(), 0);
    assert_eq!(s.players[0].inventory.slot(7).unwrap().count, 14);
    assert_eq!(
        plan::tick_build_reporting(&mut s.world, anchor)
            .placed
            .len(),
        2
    );
    (anchor, chest)
}

fn check_site(world: &World, anchor: Cell) {
    let (x, y, z) = anchor;
    let mut built = 0;
    for dx in 0..3 {
        match world.get_block(x + dx, y + 1, z) {
            block::STONE => {
                assert!(!world.is_free_cell(x + dx, y + 1, z));
                built += 1;
            }
            block::AIR => {}
            other => panic!("unexpected block at the site {other}"),
        }
    }
    assert_eq!(built, 2);
}

/// The lending host publishes the disconnected seat in the same save as
/// the far arch. No test helper writes a joiner record on its own.
fn save_far(hs: &HostedServer, host: &OwnedSimParts, away: &[SavedSlot]) {
    let _owner = save::signed_in_as(Some(&hex::encode(persona_of(OTHER))));
    let s = &hs.server;
    let seats = [crate::player_slot::PlayerSlot::new(
        0,
        s.players[0].player.pos,
        1.0,
    )];
    let quests = crate::quest_npcs::capture(host.world.quest_scope, &host.ecs).unwrap();
    let carts = save::carts_to_saved(&host.ecs);
    let pets = save::tamed_mobs_to_saved(&host.ecs).unwrap();
    s.save_with_joiners(
        || {
            save::check_world_save_size(
                &host.world,
                &seats,
                s.seed,
                &carts,
                &pets,
                quests.as_ref(),
                None,
            )
        },
        |hook| {
            save::save_world_superseding_autosave_with(
                &s.world_name,
                &host.world,
                &seats,
                s.seed,
                &carts,
                &pets,
                quests.as_ref(),
                None,
                hook,
            )
        },
    )
    .expect("save the far world with its departed rider");
    let bytes = std::fs::read(s.joiner_path(persona_of(RIDER))).unwrap();
    let window = crate::joiner_save::JoinerSave::decode(&bytes)
        .unwrap()
        .window()
        .unwrap();
    assert_eq!(save::serialize_inventory_raw(&window.inv), away);
}

fn fresh_lobby() -> HeadlessGame {
    use crate::signet::native_signer as ns;
    ns::clear_owner();
    let (_, owner) = ns::load_owned_session_from(&ns::session_path())
        .unwrap()
        .unwrap();
    let owner = owner.expect("saved owner");
    assert_eq!(owner, persona_of(RIDER));
    ns::bind_owner_for_test(&hex::encode(owner));
    let mut state = pollster::block_on(crate::GameState::new_headless(1280, 720));
    state.mode = GameMode::Menu(Box::new(crate::menu::MenuState::new()));
    state.graphics.controls_card_seen = true;
    assert!(state.transit.is_none() && state.transit_line.is_none());
    HeadlessGame { state }
}

/// Call the contact from a new lobby. This time the ride home can only
/// recognise the station by its saved line, without an outward crossing.
fn rejoin(h: &mut Home, hs: &mut HostedServer, host: &mut OwnedSimParts) -> usize {
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    h.hg.state.test_prep = Some(Ok(finished_prep()));
    h.hg.state.test_relay = Some(Box::new(hub.client()));
    h.hg.state.test_menu_action = Some(crate::menu::MenuAction::JoinContact {
        persona_hex: hex::encode(persona_of(OTHER)),
        display_name: "a pet name".into(),
    });
    until(h, None, "plain contact call", |s| s.online_join.is_some());
    h.hg.state.test_join_keys = Some(rider_keys());
    let binding = [0xA2; 32];
    let transport = BoundClient {
        inner: hs.attach_test_remote_with_binding(Some(binding)),
        binding,
    };
    let (join, _) = h.hg.state.online_join.as_mut().unwrap();
    assert!(!join.via_gate());
    join.answered_for_test("Far world", persona_of(OTHER), Box::new(transport));
    until(h, Some((&mut *hs, host)), "the ordinary join lands", |s| {
        matches!(s.mode, GameMode::Playing)
            && s.remote_client.as_ref().is_some_and(|c| {
                matches!(
                    c.state,
                    crate::remote_client::ConnectionState::Connected { .. }
                )
            })
    });
    assert!(h.hg.state.transit.is_none());
    // The join's window reaches the bag a few frames after the connection is up (the client applies
    // its pending outcomes in its loop), so let it run as at every arrival (`arrive_at` settles too).
    for _ in 0..10 {
        step(h, Some((&mut *hs, &mut *host)));
    }
    joined_seat(hs)
}

#[test]
#[ignore = "needs a GPU adapter holding the block atlas, run signed fixtures one at a time"]
fn game_harness_railway_restart_keeps_paid_stone_and_the_mark_in_the_second_import() {
    let worlds = save::WorldsRootGuard::new("gate-custody");
    let name = "gate-home-custody";
    let mut meta = save::WorldMeta::new(name);
    meta.seed = 51;
    let bytes = crate::world_archive::pack_world(
        &meta,
        &save::minimal_world_save_for_tests(51),
        &World::new(),
        &[],
    )
    .unwrap();
    let (first, _) = crate::native_world_io::import_profile_world(&bytes, name).unwrap();
    let (copy, renamed) = crate::native_world_io::import_profile_world(&bytes, name).unwrap();
    assert!(renamed && first != copy);
    let read = |world: &str| std::fs::read(save::world_dir(world).join("world.dat")).unwrap();
    let untouched = read(&first);
    let mut h = in_home(worlds, copy);
    let design = equip(&mut h);
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    queue_the_ride_out(&mut h, &hub);
    // Pin the first paid beat immediately before the frame that takes the
    // trigger. The second beat must not run while the world is closed.
    let (anchor, chest) = start_work(&mut h, &design);
    let goods = save::serialize_inventory_raw(&h.hg.state.players[0].inventory);
    h.hg.frames(1);
    let departure = read(&h.home);
    let saved = save::read_world_save(&departure).unwrap();
    assert_eq!(saved.players[0].inventory, goods);
    let job = saved
        .construction_anchors
        .iter()
        .find(|a| (a.x, a.y, a.z) == anchor)
        .unwrap();
    let lock = vec![ItemStack::new_block(block::STONE, 1)];
    assert_eq!(job.data.locked_materials, lock);

    let tag = "gate-custody-far";
    let (mut hs, mut host, far) = {
        let _owner = save::signed_in_as(Some(&hex::encode(persona_of(OTHER))));
        far_host(tag)
    };
    let slot = arrive_far(&mut h, &mut hs, &mut host, far, 0xA1);
    let bag = |h: &Home| save::serialize_inventory_raw(&h.hg.state.players[0].inventory);
    let far_bag = |hs: &HostedServer, slot: usize| {
        save::serialize_inventory_raw(&crate::window_events::effective_inventory(
            &hs.server.players[slot],
        ))
    };
    let initial = bag(&h);
    assert!(!initial.iter().any(|s| matches!(
        s,
        SavedSlot::Plan { .. }
            | SavedSlot::Block {
                block_id: block::STONE,
                ..
            }
    )));
    assert_eq!(far_bag(&hs, slot), initial);
    // A grant can retire an earlier grant and spill its overflow. Give
    // the host its real world for that operation, just as on a live tick.
    let clock = host.clock;
    crate::sim_lend::LentSim::lend(&mut hs, host.parts(), clock)
        .grant_to_joiner(slot, [ItemStack::new_block(block::OBSIDIAN, 13)]);
    // Let the cart park so the returning rider can use the same cart after
    // the restart. A grant can still be awaiting an acknowledgement here.
    let cart = hs.server.players[slot].riding.unwrap();
    let grant = SavedSlot::Block {
        block_id: block::OBSIDIAN,
        count: 13,
    };
    for _ in 0..400 {
        step(&mut h, Some((&mut hs, &mut host)));
        if host.ecs.get::<&crate::cart::CartData>(cart).unwrap().speed <= 0.0
            && bag(&h).contains(&grant)
        {
            break;
        }
    }
    assert_eq!(
        host.ecs.get::<&crate::cart::CartData>(cart).unwrap().speed,
        0.0
    );
    let away = bag(&h);
    assert!(away.contains(&grant));
    assert_eq!(far_bag(&hs, slot), away);
    let Home {
        hg,
        keystone,
        home,
        _worlds,
    } = h;
    drop(hg);
    rider_left(&mut hs, &mut host, "rider shut down");
    save_far(&hs, &host, &away);
    drop((hs, host, hub));

    let (mut hs, mut host) = {
        let _owner = save::signed_in_as(Some(&hex::encode(persona_of(OTHER))));
        start_lent(tag)
    };
    hs.server.players[0].verified_pubkey = Some(persona_of(OTHER));
    push(&mut hs, &[contact(RIDER, Tier::Kin)], known());
    assert_eq!(
        host.world.gates.line_at(far).unwrap().destination,
        persona_of(RIDER)
    );
    let mut h = Home {
        hg: fresh_lobby(),
        keystone,
        home,
        _worlds,
    };
    let path = crate::home_lines::current_path().unwrap();
    assert_eq!(
        crate::home_lines::home_at(&path, &persona_of(OTHER))
            .unwrap()
            .world,
        h.home
    );
    let slot = rejoin(&mut h, &mut hs, &mut host);
    assert_eq!(bag(&h), away);
    assert_eq!(far_bag(&hs, slot), away);
    assert_eq!(read(&h.home), departure);
    ride_home_from_far(&mut h, &mut hs, &mut host, far, slot);
    assert_eq!(bag(&h), goods);
    let s = &mut h.hg.state;
    check_mark(&s.world, &design);
    check_site(&s.world, anchor);
    assert_eq!(s.world.construction_anchors[&anchor].locked_materials, lock);
    assert_eq!(s.world.chest_at(chest).unwrap().occupied(), 0);
    s.players[0].open_chest = Some(chest);
    let job = s.local_stop_choices(0, chest)[0];
    s.stop_local_job(0, chest, job);
    s.stop_local_job(0, chest, job);
    s.players[0].open_chest = None;
    assert!(!s.world.construction_anchors.contains_key(&anchor));
    check_site(&s.world, anchor);
    s.save_live_world().unwrap();
    let saved = save::read_world_save(&read(&h.home)).unwrap();
    assert_eq!(saved.players[0].inventory, goods);
    assert!(saved.construction_anchors.is_empty());
    let returns = &saved
        .chests
        .iter()
        .find(|c| (c.x, c.y, c.z) == chest)
        .unwrap()
        .data;
    assert_eq!(returns.occupied(), 1);
    assert_eq!(
        returns.slots[0],
        Some(ItemStack::new_block(block::STONE, 1))
    );
    assert_eq!(read(&first), untouched);
    finish();
}
