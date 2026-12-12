//! A home host lends its actual world to the server only during ticks.
//! A paid take commits, but its reply never reaches the visitor.
use super::*;
use crate::{
    sim_lend::OwnedSimParts,
    world_open::{AutosavePolicy, OpenedFrom, OpenedWorld, open_world},
};
use std::fs;

fn start(owner: &Drawing, visitor: &Drawing) -> (Rig, OwnedSimParts, ClientModel) {
    let root = save::WorldsRootGuard::new("d2c2-lent-pack");
    let mut hs = tests::start_room_test_server("d2c2-lent-pack", 1);
    hs.server.prepare_signed_scope().unwrap();
    let mut host = OwnedSimParts::take_from(&mut hs);
    let (joiner, _) = connect_with(&mut hs, KEY, 17, |hs| host.lend_tick(hs));
    let sp = &mut hs.server.players[joiner.i];
    crate::window_events::apply_through(sp, joiner.applied, hs.server.tick_counter);
    sp.inventory = crate::inventory::Inventory::new();
    let pos = sp.player.pos + crate::camera::forward_from(sp.yaw, 0.0) * 1.5;
    let entity = crate::entity::spawn_mob(&mut host.ecs, crate::mob::MobType::Donkey, pos);
    {
        let mut animal = host.ecs.get::<&mut HorseData>(entity).unwrap();
        animal.keeper = Some(crate::horse_ai::SteedKeeper::LegacyLocal(0));
        animal.pack = Some(cargo(owner));
    }
    host.lend_tick(&mut hs);
    while joiner.client.try_recv_from_server().is_some() {}
    let target = ContainerTarget::Entity(
        host.ecs
            .get::<&crate::entity::ProtocolId>(entity)
            .unwrap()
            .0,
    );
    let mut rig = Rig {
        _root: root,
        hs,
        joiner,
        entity,
        target,
    };
    let model = bag(&mut rig, visitor);
    face_steed(
        &mut rig,
        host.ecs.get::<&crate::entity::Position>(entity).unwrap().0,
    );
    (rig, host, model)
}

fn send(
    rig: &mut Rig,
    host: &mut OwnedSimParts,
    model: &ClientModel,
    operation: PackOperation,
) -> ActionPacket {
    let w = &model.w;
    let held = w
        .inv
        .slots_iter()
        .flatten()
        .chain(w.offhand.iter())
        .chain(w.cursor.iter())
        .chain(w.grid.iter().flatten().flatten());
    on_client(KEY, || {
        crate::pack_client::retain_pack_holdings(held, &operation)
    })
    .unwrap();
    let packet = rig.press(model, operation);
    rig.joiner
        .client
        .send_to_server(&protocol::serialize_packet(
            protocol::PacketType::Action,
            &packet,
        ));
    host.lend_tick(&mut rig.hs);
    packet
}

fn act(
    rig: &mut Rig,
    host: &mut OwnedSimParts,
    model: &mut ClientModel,
    operation: PackOperation,
    fate: ActionFate,
) -> PackView {
    let packet = send(rig, host, model, operation);
    let heard = rig.heard();
    let result = on_client(KEY, || rig.absorb(model, heard)).unwrap();
    assert_eq!((result.action, result.fate), (packet.action, fate));
    rig.acknowledge(&result);
    host.lend_tick(&mut rig.hs);
    assert!(rig.hs.server.players[rig.joiner.i].pack_flight.is_none());
    result.view.unwrap()
}

fn stock(host: &OwnedSimParts, owner: &Drawing, carried: u8) {
    let animal = host.ecs.get::<&HorseData>(packed_steed(&host.ecs)).unwrap();
    check_pack(animal.pack.as_ref().unwrap(), carried, owner, true);
    let mut drops = host.ecs.query::<&crate::entity::ItemEntity>();
    check_items(drops.iter().map(|(_, item)| &item.stack), 0, None);
}

// GameState's host writers see the host's pets, never the empty ECS the
// server has between ticks. The server supplies the live and departed rows.
fn write(hs: &HostedServer, host: &OwnedSimParts, auto: bool) -> Result<(), String> {
    let s = &hs.server;
    let local = crate::player_slot::PlayerSlot::new(0, s.players[0].player.pos, 1.0);
    let seats = std::slice::from_ref(&local);
    let pets = save::tamed_mobs_to_saved(&host.ecs)?;
    let carts = save::carts_to_saved(&host.ecs);
    let quest = crate::quest_npcs::capture(host.world.quest_scope, &host.ecs)?;
    let clock = s.saved_clock();
    let writer = if auto {
        save::autosave_world_with
    } else {
        save::save_world_superseding_autosave_with
    };
    s.save_with_joiners(
        || {
            save::check_world_save_size(
                &host.world,
                seats,
                42,
                &carts,
                &pets,
                quest.as_ref(),
                Some(&clock),
            )
        },
        |hook| {
            writer(
                &s.world_name,
                &host.world,
                seats,
                42,
                &carts,
                &pets,
                quest.as_ref(),
                Some(&clock),
                hook,
            )
        },
    )
}

fn rejected(client: &ChannelClientTransport) -> bool {
    let mut rejected = false;
    while let Some(bytes) = client.try_recv_from_server() {
        match protocol::deserialize_header(&bytes) {
            Some((protocol::PacketType::PackResult | protocol::PacketType::ActionReceipt, _)) => {
                panic!("the reply overtook the queued world changes")
            }
            Some((protocol::PacketType::JoinReject, payload)) => {
                let reject: protocol::JoinRejectPacket =
                    protocol::safe_deserialize(payload).unwrap();
                assert_eq!(
                    reject.reason,
                    crate::strict_admission::StrictTeardown::FellBehind.reason()
                );
                rejected = true;
            }
            _ => {}
        }
    }
    rejected
}

fn lost_take(
    rig: &mut Rig,
    host: &mut OwnedSimParts,
    model: &ClientModel,
    full: &PackView,
    owner: &Drawing,
    visitor: &Drawing,
) {
    let i = rig.joiner.i;
    let change =
        |n: i32| protocol::BlockChange::with_meta(n % 1000, 200, n / 1000, block::STONE, 0);
    // A real broadcast queue over the tick budget, then over its byte cap.
    let backlog: Vec<_> = (0..8_000).map(change).collect();
    rig.hs.outboxes[i].push_tick(0, &[], &[], &backlog, &[]);
    let take = send(rig, host, model, click(full, ContainerClick::TakeAll));
    assert!(!rejected(&rig.joiner.client));
    let sp = &rig.hs.server.players[i];
    assert_eq!(sp.pack_flight.unwrap().action, take.action);
    check_bag(&effective_window(sp), STOCK, Some((visitor, false)));
    check_bag(&model.w, 0, Some((visitor, true)));
    stock(host, owner, STOCK);

    let flood: Vec<_> = (8_000..200_000).map(change).collect();
    rig.hs.outboxes[i].push_tick(0, &[], &[], &flood, &[]);
    host.lend_tick(&mut rig.hs);
    assert!(rejected(&rig.joiner.client));
    assert!(rig.hs.slot_is_free(i));
    stock(host, owner, STOCK);
}

fn reopen(name: &str, owner: &Drawing, visitor: &Drawing, carried: u8, fallback: bool) {
    let mut hs = HostedServer::start_host(
        1,
        name.to_owned(),
        42,
        0,
        RemoteTransport::WebSocket { port: 0 },
        HostWorld::Lent,
    )
    .unwrap();
    let mut host = OwnedSimParts::take_from(&mut hs);
    let OpenedWorld::Loaded {
        save: data, from, ..
    } = open_world(name, &mut host.world, AutosavePolicy::Prefer).unwrap()
    else {
        panic!("missing host world");
    };
    if fallback {
        assert!(matches!(
            from,
            OpenedFrom::LastSaveAfterAutosaveFailed { .. }
        ));
    } else {
        assert_eq!(from, OpenedFrom::Autosave);
    }
    crate::steed_save::restore_pets(&mut host.ecs, &data.saved_mobs, true).unwrap();
    stock(&host, owner, carried);

    // Another player takes the old seat first. Neither private file travels.
    let (other, stranger) = connect_with(&mut hs, VIEWER, 23, |hs| host.lend_tick(hs));
    let (back, model) = connect_with(&mut hs, KEY, 24, |hs| host.lend_tick(hs));
    assert_ne!(other.i, back.i);
    check_bag(&stranger.w, 0, None);
    check_bag(&effective_window(&hs.server.players[other.i]), 0, None);
    check_bag(&model.w, carried, Some((visitor, true)));
    check_bag(
        &effective_window(&hs.server.players[back.i]),
        carried,
        Some((visitor, false)),
    );
    stock(&host, owner, carried);
    assert!(!plan_store::on_disk(marker(&visitor.0)));
    on_client(KEY, || assert!(!plan_store::on_disk(marker(&owner.0))));
}

#[test]
fn d2c2_lent_pack_lost_take_retries_and_restores_only_the_chosen_generation() {
    let owner = Drawing::new(88, "Mill");
    let visitor = Drawing::new(89, "Byre");
    let (mut rig, mut host, mut model) = start(&owner, &visitor);
    let name = rig.hs.server.world_name.clone();
    let dir = save::world_dir(&name);
    let key = rig.hs.server.players[rig.joiner.i].verified_pubkey.unwrap();
    let sidecar = rig.hs.server.joiner_path(key);
    write(&rig.hs, &host, false).unwrap(); // manual: visitor 8, pack 3
    let before = act(
        &mut rig,
        &mut host,
        &mut model,
        PackOperation::Open,
        ActionFate::Accepted,
    );
    let plan = click(&before, ContainerClick::Deposit { slot: 7, all: true });
    assert_eq!(
        act(&mut rig, &mut host, &mut model, plan, ActionFate::Refused),
        before
    );
    check_bag(&model.w, CARRIED, Some((&visitor, true)));
    stock(&host, &owner, CARRIED);

    let deposit = click(&before, ContainerClick::Deposit { slot: 1, all: true });
    let full = act(
        &mut rig,
        &mut host,
        &mut model,
        deposit,
        ActionFate::Accepted,
    );
    stock(&host, &owner, 0);
    write(&rig.hs, &host, true).unwrap(); // autosave: visitor 0, pack 11
    let auto = dir.join("autosave/world.dat");
    let previous = (fs::read(&auto).unwrap(), fs::read(&sidecar).unwrap());

    // A prior successful store is now stale. The press is the last chance
    // to repair it as the result will never be installed on this device.
    on_client(KEY, || {
        let id = marker(&visitor.0);
        fs::remove_file(plan_store::root_for_test().join(hex::encode(id))).unwrap();
        assert!(plan_store::resolve(id).is_none());
    });
    lost_take(&mut rig, &mut host, &model, &full, &owner, &visitor);
    assert!(rig.hs.server.departures.waiting(key));
    CUT.set(Some(Cut::BeforeCommit));
    let refused = write(&rig.hs, &host, true);
    CUT.set(None);
    assert!(refused.unwrap_err().contains("cut short"));
    assert!(rig.hs.server.departures.waiting(key));
    assert_eq!(fs::read(&auto).unwrap(), previous.0);
    assert_eq!(fs::read(&sidecar).unwrap(), previous.1);

    // The retry commits visitor 11, pack 0. Lose the process during publish.
    CUT.set(Some(Cut::DuringPublish(1)));
    let interrupted = write(&rig.hs, &host, true);
    CUT.set(None);
    assert!(interrupted.unwrap_err().contains("cut short"));
    let Rig {
        _root, hs, joiner, ..
    } = rig;
    drop((hs, joiner, host, model));
    // Force a strictly later timestamp even on coarse filesystems.
    let newer = fs::metadata(dir.join("world.dat"))
        .unwrap()
        .modified()
        .unwrap()
        + std::time::Duration::from_secs(2);
    fs::OpenOptions::new()
        .write(true)
        .open(&auto)
        .unwrap()
        .set_modified(newer)
        .unwrap();
    reopen(&name, &owner, &visitor, STOCK, false);
    // No intervening save. Failure to read the autosave's chunks must roll
    // both halves back to the manual pair, even after two different autosaves.
    fs::create_dir_all(dir.join("autosave/chunks/9_9_9.chunk")).unwrap();
    reopen(&name, &owner, &visitor, CARRIED, true);
}
