//! The one body behind saved cargo, including a refused copy in another session.
use super::*;

/// The same local rule the host uses before sharing the world.
pub(super) fn local_cargo(host: &Drawing) -> ChestData {
    use crate::window::{ClickCtx, ClickResult, Station, WindowMut};
    let mut pack = ChestData::new();
    let mut bag = crate::inventory::Inventory::new();
    bag.set_slot(0, Some(host.stack(true)));
    let applied = crate::container_window::apply_container(
        &mut WindowMut {
            inv: &mut bag,
            armour: &mut [None; 4],
            offhand: &mut None,
            cursor: &mut None,
            grid: &mut Default::default(),
            container: Some(crate::container_window::ContainerMut::Chest(&mut pack)),
        },
        &ContainerClick::Deposit { slot: 0, all: true },
        &ClickCtx::new(false, Station::Player, glam::Vec3::ZERO, |_| block::AIR),
    );
    assert_eq!(applied.result, ClickResult::Done);
    assert!(bag.slot(0).is_none());
    pack
}

#[test]
fn d2c2_native_cargo_rechecks_the_body_and_exports_only_its_marker() {
    let _root = save::WorldsRootGuard::new("d2c2-held-cargo");
    let name = "private-cargo";
    let mut server = crate::server::GameServer::new(1, name.to_owned(), 31);
    server.world.set_block(4, 79, 4, block::STONE);
    server.try_save().unwrap();
    let path = save::world_dir(name).join("world.dat");
    let baseline = std::fs::read(&path).unwrap();

    let mut host = Drawing::new(80, "Private mill print");
    host.0.author_npub = crate::hosted_server::verified_npub(Some([49; 32])).unwrap();
    let id = marker(&host.0);
    let pack = local_cargo(&host);
    let steed = crate::entity::spawn_mob(
        &mut server.ecs,
        crate::mob::MobType::Mule,
        glam::Vec3::new(4.0, 80.0, 4.0),
    );
    {
        let mut data = server.ecs.get::<&mut HorseData>(steed).unwrap();
        data.keeper = Some(crate::horse_ai::SteedKeeper::LegacyLocal(0));
        data.pack = Some(pack);
    }

    // A previous successful store cannot stand in for today's file. The body
    // path is now a directory, so even an atomic repair cannot land.
    plan_store::remember_checked(&host.0, 0).unwrap();
    let file = plan_store::root_for_test().join(hex::encode(id));
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(server.try_save().is_err());
    assert_eq!(std::fs::read(&path).unwrap(), baseline);
    check_pack(
        server
            .ecs
            .get::<&HorseData>(steed)
            .unwrap()
            .pack
            .as_ref()
            .unwrap(),
        STOCK,
        &host,
        true,
    );
    std::fs::remove_dir(&file).unwrap();

    // Another pending take wrote the same file. A refused take's sweep
    // cannot now remove the only body behind a committed cargo marker.
    let (pin, wrote) = plan_store::pin_sent(&host.0).unwrap();
    assert_eq!(wrote, plan_store::Stored::Wrote);
    server.try_save().unwrap();
    assert!(plan_store::unpin(&pin, true));
    host.check(&plan_store::resolve(id).unwrap());
    assert!(plan_store::is_held(id));

    std::fs::write(&file, b"damaged").unwrap();
    server.try_save().unwrap();
    drop(server);
    host.check(&plan_store::resolve(id).unwrap());

    let mut world = crate::world::World::new();
    let (saved, _) = save::load_world(name, &mut world).unwrap();
    let archive = crate::world_archive::pack_world_for_export(
        &save::WorldMeta::new(name),
        saved,
        &world,
        &[],
    )
    .unwrap();
    on_client(VIEWER, || {
        let (_, shared, _) = crate::world_archive::unpack_world_for_import(
            &archive,
            &mut crate::world::World::new(),
        )
        .unwrap();
        let bytes = bincode::serialize(&shared).unwrap();
        for private in [&host.0.name, &host.0.author_npub] {
            assert!(
                !bytes
                    .windows(private.len())
                    .any(|part| part == private.as_bytes())
            );
        }
        let mut local = hecs::World::new();
        crate::steed_save::restore_pets(&mut local, &shared.saved_mobs, true).unwrap();
        let data = local.get::<&HorseData>(packed_steed(&local)).unwrap();
        check_pack(data.pack.as_ref().unwrap(), STOCK, &host, false);
        save::tamed_mobs_to_saved(&local).unwrap();
        assert!(!plan_store::on_disk(id));
        assert!(!plan_store::is_held(id));
    });
}

#[test]
fn d2c2_joined_pack_preflight_checks_actual_holdings_before_reserving_a_move() {
    let _root = save::WorldsRootGuard::new("d2c2-visitor-store");
    let visitor = Drawing::new(84, "Visitor's barn");
    let id = marker(&visitor.0);
    let stranger = Drawing::new(85, "Other design");
    let bundled = PlanData::debug_3x3_stone();
    let bundled_id = marker(&bundled);
    let held = [
        stranger.stack(false),
        ItemStack {
            item: Item::Plan(bundled),
            count: 1,
        },
        visitor.stack(true),
        visitor.stack(true),
    ];
    let check = |operation| crate::pack_client::retain_pack_holdings(held.iter(), &operation);
    let path = plan_store::root_for_test().join(hex::encode(id));

    plan_store::remember_checked(&visitor.0, 0).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    // The cache alone would accept this. A storage fault stops the press
    // and the real Plan stays here. After repair Close only remembers it.
    assert!(check(PackOperation::Open).is_err());
    assert_eq!(held[2], visitor.stack(true));
    assert!(!plan_store::is_held(id));
    std::fs::remove_dir(&path).unwrap();
    check(PackOperation::Close { incarnation: 1 }).unwrap();
    assert!(!plan_store::is_held(id));

    // A pending take in another game wrote this body. It has no grant.
    std::fs::remove_file(&path).unwrap();
    let (pin, stored) = plan_store::pin_sent(&visitor.0).unwrap();
    assert_eq!(stored, plan_store::Stored::Wrote);
    assert!(!plan_store::is_held(id));
    check(PackOperation::Open).unwrap();
    assert!(plan_store::unpin(&pin, true));
    assert!(plan_store::is_held(id));
    visitor.check(&plan_store::resolve(id).unwrap());

    #[cfg(not(windows))]
    {
        // Both the file and flag now exist. One check syncs the directory
        // twice. A duplicate read for the second copy would hit this fault.
        let fault = crate::fsync::tests::fail_directory_on_match(&plan_store::root_for_test(), 3);
        check(PackOperation::Open).unwrap();
        assert_eq!(fault.failures(), 0);
    }

    for missing in [false, true] {
        if missing {
            std::fs::remove_file(&path).unwrap();
        } else {
            std::fs::write(&path, b"broken").unwrap();
        }
        assert!(plan_store::resolve(id).is_none());
        check(PackOperation::Open).unwrap();
        visitor.check(&plan_store::resolve(id).unwrap());
    }
    for absent in [marker(&stranger.0), bundled_id] {
        assert!(!plan_store::file_present(absent));
        assert!(!plan_store::is_held(absent));
    }
}
