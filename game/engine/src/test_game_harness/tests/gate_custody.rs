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

/// Leave one of the rider's thirteen blocks with the host. Only the joined
/// window may make this transfer, so the world and the visitor record must
/// agree after both the restart and the final departure.
fn deposit_one(
    h: &mut Home,
    hs: &mut HostedServer,
    host: &mut OwnedSimParts,
    cell: Cell,
    slot: usize,
) {
    use crate::container_window::{ContainerClick, ContainerData};
    use crate::handover_game::TestHudClick;
    use winit::keyboard::KeyCode;

    // The riding input path cannot use a chest. Hop off the parked arrival
    // cart through normal input before asking to open the station's chest.
    let rider = joined_seat(hs);
    assert!(hs.server.players[rider].seated());
    assert!(h.hg.state.players[0].seated());
    h.hg.state.input.key_pressed(KeyCode::Space);
    until(
        h,
        Some((&mut *hs, &mut *host)),
        "the rider hops off the parked cart",
        |s| !s.players[0].seated(),
    );
    h.hg.state.input.key_released(KeyCode::Space);
    assert!(!hs.server.players[rider].seated());
    until(
        h,
        Some((&mut *hs, &mut *host)),
        "the rider can open the station chest",
        |s| {
            s.remote_client.as_ref().is_some_and(|c| c.personal_ready())
                && s.world.get_block(cell.0, cell.1, cell.2) == block::CHEST
                && crate::container_window::container_in_reach(
                    s.players[0].player.eye_pos(),
                    cell.into(),
                )
        },
    );
    assert!(crate::container_window::container_in_server_reach(
        hs.server.players[rider].player.eye_pos(),
        cell.into(),
    ));
    h.hg.state.request_shared_open(0, cell.into());
    until(
        h,
        Some((&mut *hs, &mut *host)),
        "the host opens the station chest",
        |s| s.players[0].open_chest == Some(cell) && s.players[0].shared_container.is_some(),
    );
    // Let the host apply the numbered open event before the HUD click. The
    // real chest and the acknowledged view must both name this station.
    for _ in 0..40 {
        step(h, Some((&mut *hs, &mut *host)));
        if hs.server.players[rider]
            .container_sent
            .seen
            .as_ref()
            .is_some_and(|v| v.cell == <[i32; 3]>::from(cell))
        {
            break;
        }
    }
    assert_eq!(hs.server.players[rider].open_container, Some(cell.into()));
    assert_eq!(
        hs.server.players[rider]
            .container_sent
            .seen
            .as_ref()
            .map(|v| v.cell),
        Some(cell.into()),
        "the host received the rider's acknowledgement of the opened view"
    );
    assert_eq!(h.hg.state.players[0].open_chest, Some(cell));
    assert_eq!(
        h.hg.state.players[0].inventory.slot(slot),
        Some(&ItemStack::new_block(block::OBSIDIAN, 13))
    );
    assert_eq!(
        hs.server.players[rider].inventory.slot(slot),
        Some(&ItemStack::new_block(block::OBSIDIAN, 13)),
        "the host has folded the original grant before the click"
    );
    let refused_before = hs.server.players[rider].possession.container_refused;
    let believed_before = hs.server.players[rider].possession.container_believed;
    h.hg.state.test_hud_click = Some(TestHudClick::Chest(ContainerClick::Deposit {
        slot,
        all: false,
    }));
    for _ in 0..40 {
        step(h, Some((&mut *hs, &mut *host)));
        if host.world.chest_at(cell).unwrap().occupied() > 0
            && matches!(h.hg.state.players[0].shared_container.as_ref().map(|v| &v.contents),
                Some(ContainerData::Chest(c)) if c.occupied() == 1)
        {
            break;
        }
    }
    assert!(
        h.hg.state.test_hud_click.is_none(),
        "the joined chest HUD consumed the deposit click"
    );
    assert_eq!(
        hs.server.players[rider].possession.container_refused, refused_before,
        "the host accepted the joined deposit"
    );
    assert_eq!(
        hs.server.players[rider].possession.container_believed, believed_before,
        "the host paid the deposit out of the acknowledged grant"
    );
    check_deposit(&host.world, cell, "after the joined deposit");
    let Some(ContainerData::Chest(mirror)) = h.hg.state.players[0]
        .shared_container
        .as_ref()
        .map(|m| &m.contents)
    else {
        panic!("the joined chest stays open through the deposit");
    };
    assert_eq!(mirror, host.world.chest_at(cell).unwrap());
    h.hg.state.players[0].open_chest = None;
    for _ in 0..40 {
        step(h, Some((&mut *hs, &mut *host)));
        if hs.server.players[rider].open_container.is_none() {
            break;
        }
    }
    assert!(h.hg.state.players[0].shared_container.is_none());
    assert_eq!(hs.server.players[rider].open_container, None);
}

fn check_deposit(world: &World, cell: Cell, when: &str) {
    let chest = world.chest_at(cell).expect("the far station chest");
    assert_eq!(chest.occupied(), 1, "{when}: one occupied station slot");
    assert_eq!(
        chest.slots[0],
        Some(ItemStack::new_block(block::OBSIDIAN, 1)),
        "{when}: the station holds exactly the one deposited block"
    );
}

fn saved_chest(saved: &save::WorldSave, cell: Cell) -> &crate::chest::ChestData {
    let mut rows = saved.chests.iter().filter(|c| (c.x, c.y, c.z) == cell);
    let chest = &rows.next().expect("saved chest").data;
    assert!(rows.next().is_none(), "duplicate saved chest at {cell:?}");
    chest
}

/// The lending host publishes the disconnected seat in the same save as
/// the far arch. No test helper writes a joiner record on its own.
fn save_far(hs: &HostedServer, host: &OwnedSimParts, station: Cell, away: &[SavedSlot]) {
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
    assert!(!s.departures.pending());
    let world = std::fs::read(save::world_dir(&s.world_name).join("world.dat")).unwrap();
    let saved = save::read_world_save(&world).unwrap();
    assert_eq!(
        saved_chest(&saved, station),
        host.world.chest_at(station).unwrap()
    );
    let bytes = std::fs::read(s.joiner_path(persona_of(RIDER))).unwrap();
    let window = crate::joiner_save::JoinerSave::decode(&bytes)
        .unwrap()
        .window()
        .unwrap();
    assert_eq!(save::serialize_inventory_raw(&window.inv), away);
    assert!(window.offhand.is_none() && window.cursor.is_none());
    assert!(window.grid.iter().flatten().all(Option::is_none));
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

/// Both calls use the lobby's ordinary contact join, without a fresh
/// outward crossing. Only the saved line can identify the way home.
fn call_contact(h: &mut Home, hs: &mut HostedServer, binding: u8) {
    let hub = crate::rendezvous::relay_client::FakeRelayHub::new();
    h.hg.state.test_prep = Some(Ok(finished_prep()));
    h.hg.state.test_relay = Some(Box::new(hub.client()));
    h.hg.state.test_menu_action = Some(crate::menu::MenuAction::JoinContact {
        persona_hex: hex::encode(persona_of(OTHER)),
        display_name: "a pet name".into(),
    });
    until(h, None, "plain contact call", |s| s.online_join.is_some());
    h.hg.state.test_join_keys = Some(rider_keys());
    let binding = [binding; 32];
    let transport = BoundClient {
        inner: hs.attach_test_remote_with_binding(Some(binding)),
        binding,
    };
    let (join, _) = h.hg.state.online_join.as_mut().unwrap();
    assert!(!join.via_gate());
    join.answered_for_test("Far world", persona_of(OTHER), Box::new(transport));
}

/// Refuse the signed rider after restoring their record but before handing
/// it to a seat. Retry in this very lobby, without resetting either end.
fn refuse_rejoin(h: &mut Home, hs: &mut HostedServer, host: &mut OwnedSimParts) {
    use crate::hosted_server::gate_join::REFUSE_BEFORE_ACCEPT;

    let record = hs.server.joiner_path(persona_of(RIDER));
    let before = std::fs::read(&record).unwrap();
    call_contact(h, hs, 0xA2);
    REFUSE_BEFORE_ACCEPT.set(true);
    until(
        h,
        Some((&mut *hs, host)),
        "the refused rider reaches the lobby",
        |s| {
            !REFUSE_BEFORE_ACCEPT.get()
                && matches!(s.mode, GameMode::Menu(_))
                && s.remote_client.is_none()
        },
    );
    let GameMode::Menu(menu) = &h.hg.state.mode else {
        unreachable!()
    };
    assert_eq!(
        menu.notice.as_deref(),
        Some("refused before the accept (test)")
    );
    assert_eq!(hs.remote_connections(), 0);
    assert!(!hs.server.departures.pending(), "no phantom departure");
    assert_eq!(
        std::fs::read(record).unwrap(),
        before,
        "the visitor record is intact"
    );
}

fn rejoin(h: &mut Home, hs: &mut HostedServer, host: &mut OwnedSimParts) -> usize {
    call_contact(h, hs, 0xA3);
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
    host_home_online(&mut h, &hub);
    queue_the_ride_out(&mut h, &hub);
    // Pin the first paid beat immediately before the frame that takes the
    // trigger. The second beat must not run while the world is closed.
    let (anchor, chest) = start_work(&mut h, &design);
    let goods = save::serialize_inventory_raw(&h.hg.state.players[0].inventory);
    assert_eq!(
        goods
            .iter()
            .filter(|s| !matches!(s, SavedSlot::Empty))
            .count(),
        2
    );
    assert!(goods.contains(&SavedSlot::Plan {
        data: design.clone()
    }));
    assert!(goods.contains(&SavedSlot::Block {
        block_id: block::STONE,
        count: 14
    }));
    h.hg.frames(1);
    assert!(h.hg.state.hosted_server.is_none() && h.hg.state.online_host.is_none());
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
    assert_eq!(job.data.plan, design);
    assert_eq!(job.data.placed_index, 2);
    assert_eq!(saved_chest(&saved, chest).occupied(), 0);

    let tag = "gate-custody-far";
    let (mut hs, mut host, far) = {
        let _owner = save::signed_in_as(Some(&hex::encode(persona_of(OTHER))));
        far_host(tag)
    };
    // Within reach but outside the depot. Dispatch loads adjacent chests into the cart.
    let (x, y, z) = gates::buffer_of(far);
    let station = (x - 2, y, z - 16);
    assert!(!crate::rail::h_neighbours((x, y, z - 16)).contains(&station));
    host.world
        .set_block(station.0, station.1, station.2, block::CHEST);
    host.world
        .insert_chest(station, crate::chest::ChestData::new());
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
    let granted = bag(&h);
    let in_bag = granted
        .iter()
        .position(|s| s == &grant)
        .expect("the grant arrived");
    let mut away = initial;
    assert_eq!(away[in_bag], SavedSlot::Empty);
    away[in_bag] = grant;
    assert_eq!(granted, away);
    assert_eq!(far_bag(&hs, slot), away);
    deposit_one(&mut h, &mut hs, &mut host, station, in_bag);
    away[in_bag] = SavedSlot::Block {
        block_id: block::OBSIDIAN,
        count: 12,
    };
    assert_eq!(bag(&h), away);
    assert_eq!(far_bag(&hs, slot), away);
    let Home {
        hg,
        keystone,
        home,
        _worlds,
    } = h;
    drop(hg);
    rider_left(&mut hs, &mut host, "rider shut down");
    save_far(&hs, &host, station, &away);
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
    check_deposit(&host.world, station, "after reopening the host");
    refuse_rejoin(&mut h, &mut hs, &mut host);
    assert_eq!(read(&h.home), departure);
    assert_eq!(read(&first), untouched);
    assert_eq!(
        crate::home_lines::home_at(&path, &persona_of(OTHER))
            .unwrap()
            .world,
        h.home
    );
    check_deposit(&host.world, station, "after the late join refusal");
    let slot = rejoin(&mut h, &mut hs, &mut host);
    assert_eq!(bag(&h), away);
    assert_eq!(far_bag(&hs, slot), away);
    assert_eq!(read(&h.home), departure);
    check_deposit(&host.world, station, "after the retried join");
    ride_home_from_far(&mut h, &mut hs, &mut host, far, slot);
    assert_eq!(bag(&h), goods);
    check_deposit(&host.world, station, "after the ride home");
    assert!(hs.server.departures.waiting(persona_of(RIDER)));
    save_far(&hs, &host, station, &away);
    let s = &mut h.hg.state;
    check_mark(&s.world, &design);
    check_site(&s.world, anchor);
    assert_eq!(s.world.construction_anchors[&anchor].locked_materials, lock);
    assert_eq!(s.world.construction_anchors[&anchor].plan, design);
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
    let returns = saved_chest(&saved, chest);
    assert_eq!(returns.occupied(), 1);
    assert_eq!(
        returns.slots[0],
        Some(ItemStack::new_block(block::STONE, 1))
    );
    assert_eq!(read(&first), untouched);
    finish();
}
