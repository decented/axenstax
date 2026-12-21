//! A full disk at every write boundary inside a save (Spec 02 §8.4, "A full disk"). The last save and the
//! autosave stay byte for byte, the player is told it is the disk, and a retry once there is room commits once.
use super::*;
use crate::{block, player_slot::PlayerSlot, save_failure::Cause, world::World};
use std::collections::BTreeMap;

const TARGETS: [Target; 4] = [Target::Manual, Target::Supersede, Target::Autosave, Target::Dedicated];
const SECTIONS: i32 = 3;

fn write_as(name: &str, w: &World, target: Target) -> Result<(), String> {
    let seats = &[PlayerSlot::new(0, glam::Vec3::new(0.0, 70.0, 0.0), 1.0)];
    match target {
        Target::Manual => save::save_world(name, w, seats, 51, &[], &[], None, None),
        Target::Supersede => save::save_world_superseding_autosave(name, w, seats, 51, &[], &[], None, None),
        Target::Autosave => save::autosave_world(name, w, seats, 51, &[], &[], None, None),
        Target::Dedicated => {
            let save = save::try_build_world_save(w, seats, 51, &[], &[], None, None)?;
            let encoded = crate::save_format::encode_world_save(&save)?;
            write(&save::world_dir(name), target, w, &encoded, None, &mut |_| Ok(()))
        }
    }
}

fn loaded(name: &str, target: Target) -> World {
    let mut back = World::new();
    if target == Target::Autosave {
        save::load_autosave(name, &mut back).unwrap();
    } else {
        save::load_world(name, &mut back).unwrap();
    }
    back
}

fn wide(w: &mut World, block: u16) {
    for i in 0..SECTIONS {
        w.set_block(i * 16 + 3, 65, 3, block);
    }
}

/// Every file and folder under `dir` with its bytes: a refused save must not even make a folder.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = fs::read_dir(at) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = p.strip_prefix(root).unwrap().display().to_string();
            if p.is_dir() {
                out.insert(format!("{name}/"), Vec::new());
                walk(root, &p, out);
            } else {
                out.insert(name, fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn told(why: &str) {
    assert_eq!(Cause::of(why), Cause::DiskFull, "{why}");
    let toast = crate::world_exit::save_failed_toast(why);
    assert!(toast.contains("still open") && toast.contains("last save is safe"), "{toast}");
    assert!(toast.contains("Free some disk space"), "{toast}");
}

/// A world saved and autosaved as stone, then changed to glass in memory.
fn setup(name: &str) -> World {
    let mut w = World::new();
    wide(&mut w, block::STONE);
    write_as(name, &w, Target::Manual).unwrap();
    write_as(name, &w, Target::Autosave).unwrap();
    wide(&mut w, block::GLASS);
    w.total_ticks += 7;
    w
}

fn no_leftovers(root: &Path) {
    assert!(!pending(root).unwrap());
    assert!(!root.join(PREP).exists() && !root.join(UNDO).exists());
    for at in ["", "chunks", "autosave", "autosave/chunks"] {
        for e in fs::read_dir(root.join(at)).into_iter().flatten().flatten() {
            assert!(e.path().extension().is_none_or(|x| x != "tmp"), "{}", e.path().display());
        }
    }
}

#[test]
fn a_full_disk_at_each_write_boundary_leaves_the_last_save_alone_and_a_retry_commits_once() {
    for target in TARGETS {
        let mut boundaries = std::collections::BTreeSet::new();
        for nth in 1.. {
            assert!(nth < 400, "{target:?}: the save never ran out of boundaries");
            let _guard = save::WorldsRootGuard::new("disk-boundaries");
            let root = save::world_dir("w");
            let w = setup("w");
            let before = tree(&root);
            fsync::tests::inject_enospc(Some(nth));
            let result = write_as("w", &w, target);
            let Some(boundary) = fsync::tests::inject_enospc(None) else {
                result.unwrap();
                break;
            };
            boundaries.insert(boundary);
            told(&result.unwrap_err());
            if boundary == "directory sync" && !pending(&root).unwrap() && root.join(PREP).exists() {
                // Only the folder's last sync, after the commit rename, can leave the NEW generation live. The
                // next save finishes the cleanup, and changes nothing else: the whole tree is the retry's.
                let landed = tree(&root);
                write_as("w", &w, target).unwrap();
                no_leftovers(&root);
                let mut settled = landed;
                settled.retain(|k, _| !k.starts_with(PREP));
                let mut after = tree(&root);
                after.retain(|k, _| !k.starts_with(PREP));
                if target == Target::Supersede {
                    // Retiring the autosave comes after the commit; the retry is what finishes it.
                    settled.retain(|k, _| !k.starts_with("autosave"));
                    after.retain(|k, _| !k.starts_with("autosave"));
                }
                // The same files, byte for byte. The world record and its metadata carry the time they were
                // written, so those two are judged by what they load as, and no other file may differ.
                assert_eq!(after.keys().collect::<Vec<_>>(), settled.keys().collect::<Vec<_>>(), "{target:?} {nth}");
                let changed: Vec<_> = after.iter().filter(|(k, v)| settled[*k] != **v).map(|(k, _)| k.as_str()).collect();
                assert!(
                    changed.iter().all(|k| k.ends_with("world.dat") || *k == "world_meta.json"),
                    "{target:?} {nth}: the retry changed {changed:?}"
                );
                serde_json::from_slice::<serde_json::Value>(&after["world_meta.json"]).unwrap();
                assert_eq!(loaded("w", target).get_block(3, 65, 3), block::GLASS, "{target:?} {nth}");
                continue;
            }
            if pending(&root).unwrap() {
                // A failure while publishing the undo folder, or in the folder sync straight after it, leaves the
                // journal behind with nothing else changed: the next open or save puts the last save back
                // (Spec 02 §8.2.1). Every other failure before the commit rolls back on the spot.
                assert!(["rename", "directory sync"].contains(&boundary), "{target:?} {nth}: {boundary}");
                recover(&root).unwrap();
            }
            no_leftovers(&root);
            assert_eq!(tree(&root), before, "{target:?} {nth} ({boundary}): the last save changed");
            // The disk has room again: the retry commits, once.
            write_as("w", &w, target).unwrap();
            no_leftovers(&root);
            let back = loaded("w", target);
            for i in 0..SECTIONS {
                assert_eq!(back.get_block(i * 16 + 3, 65, 3), block::GLASS, "{target:?} {nth} section {i}");
            }
        }
        for boundary in ["create", "write", "sync", "rename", "directory sync"] {
            assert!(boundaries.contains(boundary), "{target:?}: no {boundary} boundary was tried: {boundaries:?}");
        }
    }
}

/// A split-screen save moves twelve paid planks and one marked Plan between
/// two packs, a chest and a build. One plank is the only block in its section.
/// Each reopen checks the actual client choice as well as the manual copy.
mod custody {
    use super::*;
    use crate::chest::ChestData;
    use crate::item::{Item, ItemStack};
    use crate::world_open::{AutosavePolicy, OpenedFrom, OpenedWorld, open_world};

    const CHEST: Key = (1, 65, 1);
    const SITE: [Key; 2] = [(2, 65, 1), (33, 81, 1)];

    fn contents(built: bool) -> (Vec<PlayerSlot>, ChestData) {
        let mut seats: Vec<_> = (0..2).map(|i| PlayerSlot::new(i, glam::Vec3::Y * 70.0, 1.0)).collect();
        // The save must carry the body. Do not seed the client's private Plan store.
        for seat in &mut seats {
            seat.inventory = crate::inventory::Inventory::new();
        }
        let mut chest = ChestData::new();
        let planks = |count| Some(ItemStack::new_block(block::OAK_PLANKS, count));
        let mut body = crate::plan::PlanData::debug_3x3_stone();
        body.set_mark(crate::plan_mark::MarkKey([37; 32]));
        let plan = Some(ItemStack { item: Item::Plan(Box::new(body)), count: 1 });
        if built {
            seats[0].inventory.set_slot(2, planks(4));
            seats[1].inventory.set_slot(3, planks(2));
            chest.slots[4] = planks(4);
            chest.slots[5] = plan;
        } else {
            seats[0].inventory.set_slot(2, planks(6));
            seats[1].inventory.set_slot(3, planks(3));
            seats[1].inventory.set_slot(7, plan);
            chest.slots[4] = planks(3);
        }
        (seats, chest)
    }

    fn arrange(world: &mut World, built: bool) -> Vec<PlayerSlot> {
        let (seats, chest) = contents(built);
        world.place_player_block(CHEST.0, CHEST.1, CHEST.2, block::CHEST);
        world.insert_chest(CHEST, chest);
        for (x, y, z) in SITE {
            if built {
                world.place_player_block(x, y, z, block::OAK_PLANKS);
            } else if world.get_block(x, y, z) != block::AIR {
                world.set_block(x, y, z, block::AIR);
                world.set_placed(x, y, z, false);
            }
        }
        seats
    }

    fn reopen(policy: AutosavePolicy, built: bool) -> (World, Vec<PlayerSlot>, OpenedFrom) {
        let mut world = World::new();
        let OpenedWorld::Loaded { save, from, .. } = open_world("w", &mut world, policy).unwrap() else {
            panic!("a saved world became new");
        };
        let (mut seats, chest) = contents(built);
        assert_eq!(save.players.len(), seats.len());
        for (i, seat) in seats.iter_mut().enumerate() {
            let mut pack = crate::inventory::Inventory::new();
            save::restore_inventory(&mut pack, &save.players[i].inventory);
            assert_eq!(pack.raw_slots(), seat.inventory.raw_slots(), "{from:?} seat {i}");
            assert_eq!(save::restore_offhand(save.player_offhands.as_ref(), i), None);
            seat.inventory = pack;
        }
        assert_eq!(world.get_block(CHEST.0, CHEST.1, CHEST.2), block::CHEST);
        assert_eq!(world.iter_chests().count(), 1);
        assert_eq!(world.chest_at(CHEST), Some(&chest), "{from:?}");
        for (x, y, z) in SITE {
            let expected = if built { block::OAK_PLANKS } else { block::AIR };
            assert_eq!(world.get_block(x, y, z), expected, "{from:?} at {x},{y},{z}");
            assert_eq!(world.is_placed(x, y, z), built);
            assert!(!world.is_free_cell(x, y, z));
        }
        (world, seats, from)
    }

    fn mined_autosave() -> (World, Vec<PlayerSlot>) {
        let mut world = World::new();
        let built = arrange(&mut world, true);
        save::save_world("w", &world, &built, 51, &[], &[], None, None).unwrap();
        let mined = arrange(&mut world, false);
        save::autosave_world("w", &world, &mined, 51, &[], &[], None, None).unwrap();
        let (world, seats, from) = reopen(AutosavePolicy::PreferKeepStale, false);
        assert_eq!(from, OpenedFrom::Autosave);
        (world, seats)
    }

    fn supersede(world: &World, seats: &[PlayerSlot]) -> Result<(), String> {
        save::save_world_superseding_autosave("w", world, seats, 51, &[], &[], None, None)
    }

    #[test]
    fn interrupted_saves_and_a_full_disk_during_undo_keep_both_packs_and_the_marked_plan_together() {
        let _guard = save::WorldsRootGuard::new("custody-undo");
        let (world, seats) = mined_autosave();
        let root = save::world_dir("w");
        let before = tree(&root);
        for cut in [Cut::Pinned, Cut::Prepared, Cut::Deleted, Cut::Replaced, Cut::Data, Cut::Meta, Cut::Committed] {
            CUT.set(Some(cut));
            let result = supersede(&world, &seats);
            CUT.set(None);
            assert!(result.unwrap_err().contains("interrupted"), "{cut:?}");
            if cut == Cut::Committed {
                assert!(!save::has_autosave("w"));
                assert_eq!(reopen(AutosavePolicy::PreferKeepStale, false).2, OpenedFrom::LastSave);
                continue;
            }
            if cut == Cut::Meta {
                // Undo itself can run out of room after both live records changed.
                fsync::tests::inject_enospc(Some(1));
                let result = open_world("w", &mut World::new(), AutosavePolicy::PreferKeepStale);
                assert!(fsync::tests::inject_enospc(None).is_some());
                assert_eq!(Cause::of(&result.unwrap_err()), Cause::DiskFull);
                assert!(pending(&root).unwrap());
            }
            assert_eq!(reopen(AutosavePolicy::PreferKeepStale, false).2, OpenedFrom::Autosave);
            assert_eq!(reopen(AutosavePolicy::Ignore, true).2, OpenedFrom::LastSave);
            assert_eq!(tree(&root), before, "{cut:?}");
        }
    }

    #[test]
    fn blocked_deletion_after_backup_refuses_open_until_the_journal_can_restore_the_section() {
        let _guard = save::WorldsRootGuard::new("custody-delete");
        let (world, seats) = mined_autosave();
        let root = save::world_dir("w");
        let before = tree(&root);
        let section = root.join("chunks/2_5_0.chunk");
        // Obstruct the actual unlink, after the old file is safe in the journal.
        let why = save::save_world_superseding_autosave_with("w", &world, &seats, 51, &[], &[], None, None, &mut |_| {
            assert!(pending(&root).unwrap());
            fs::remove_file(&section).unwrap();
            fs::create_dir(&section).unwrap();
            Ok(())
        }).unwrap_err();
        assert!(why.contains("2_5_0.chunk") && why.contains("Recovery pending"), "{why}");
        let error = open_world("w", &mut World::new(), AutosavePolicy::PreferKeepStale).unwrap_err();
        assert!(error.contains("2_5_0.chunk"), "{error}");
        assert!(pending(&root).unwrap());
        fs::remove_dir(&section).unwrap();
        let (world, seats, from) = reopen(AutosavePolicy::PreferKeepStale, false);
        assert_eq!(from, OpenedFrom::Autosave);
        assert_eq!(reopen(AutosavePolicy::Ignore, true).2, OpenedFrom::LastSave);
        assert_eq!(tree(&root), before);
        supersede(&world, &seats).unwrap();
        assert_eq!(reopen(AutosavePolicy::PreferKeepStale, false).2, OpenedFrom::LastSave);
    }

    fn damaged_generation() -> PathBuf {
        damaged_generation_with(|_| {})
    }

    fn damaged_generation_with(setup: impl FnOnce(&mut World)) -> PathBuf {
        damaged_with_seed(51, setup)
    }

    fn damaged_with_seed(seed: u32, setup: impl FnOnce(&mut World)) -> PathBuf {
        let root = save::world_dir("w");
        let mut world = World::new();
        let old = arrange(&mut world, false);
        setup(&mut world);
        save::save_world("w", &world, &old, seed, &[], &[], None, None).unwrap();
        save::autosave_world("w", &world, &old, seed, &[], &[], None, None).unwrap();
        // The manual generation adds a whole section after the autosave. The
        // older copy could never have recorded a removal for that coordinate.
        let later = arrange(&mut world, true);
        save::save_world("w", &world, &later, seed, &[], &[], None, None).unwrap();
        assert!(!root.join("autosave/chunks/2_5_0.chunk").exists());
        fs::write(root.join("world.dat"), b"\x01not a world save").unwrap();
        // Make the order unambiguous even on filesystems with coarse timestamps.
        let now = std::time::SystemTime::now();
        for (path, ago) in [("autosave/world.dat", 120), ("chunks/2_5_0.chunk", 60), ("world.dat", 30)] {
            let file = fs::File::options().write(true).open(root.join(path)).unwrap();
            file.set_modified(now - Duration::from_secs(ago)).unwrap();
        }

        root
    }

    // Keep the section decodable, the column loaded and the chest intact.
    // The one anonymous block at CELL now disagrees with autosave/world.dat.
    const CELL: Key = (6, 65, 6);

    fn refuse_wrong_cell(root: &Path, wrong: block::BlockId) {
        let path = root.join("autosave/chunks/0_4_0.chunk");
        let (mut chunk, free) = crate::chunk_record::decode(&fs::read(&path).unwrap()).unwrap();
        chunk.set(6, 1, 6, wrong);
        fs::write(path, crate::chunk_record::encode(&chunk, free.as_ref())).unwrap();
        let before = tree(root);
        let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
        assert!(why.contains("complete backup"), "{why}");
        assert_eq!(tree(root), before);
    }

    fn fuelled(world: &mut World, id: block::BlockId) {
        use crate::power::{PowerDeviceData, PowerDeviceKind, try_load_generator_fuel};
        let mut device = PowerDeviceData::new(PowerDeviceKind::SteamGenerator, crate::meta::Facing::Up);
        let coal = ItemStack::new_material(crate::item::MaterialId::Coal, 1);
        assert!(try_load_generator_fuel(&mut device, &coal));
        world.set_block(CELL.0, CELL.1, CELL.2, id);
        world.insert_power_device(CELL, device);
    }

    fn print(world: &mut World, legacy: bool) -> crate::plan::PlanData {
        let mut plan = crate::plan::PlanData::debug_3x3_stone();
        plan.set_mark(crate::plan_mark::MarkKey([91; 32]));
        if legacy {
            world.set_block(CELL.0, CELL.1, CELL.2, block::LATENT_PRINT);
            world.insert_latent_print(CELL, crate::latent_print::LatentPrintData::new(plan.clone()));
        } else {
            world.set_block(CELL.0, CELL.1, CELL.2, block::STONE);
            assert!(crate::blueprint_attach::lay_blueprint_on_floor(
                world, &block::BlockRegistry::new(), CELL, [0, 1, 0], plan.clone(),
            ));
        }
        plan
    }

    #[test]
    fn fallback_refuses_a_generator_whose_fuel_would_be_dropped() {
        for wrong in [block::STONE, block::BATTERY] {
            let _guard = save::WorldsRootGuard::new("custody-generator");
            let root = damaged_generation_with(|world| fuelled(world, block::STEAM_GENERATOR));
            refuse_wrong_cell(&root, wrong);
        }
    }

    #[test]
    fn fallback_refuses_a_legacy_plan_without_its_pickup_block() {
        let _guard = save::WorldsRootGuard::new("custody-print");
        let root = damaged_generation_with(|world| { print(world, true); });
        refuse_wrong_cell(&root, block::STONE);
    }

    #[test]
    fn fallback_refuses_a_face_plan_without_a_solid_floor() {
        let _guard = save::WorldsRootGuard::new("custody-blueprint");
        let root = damaged_generation_with(|world| { print(world, false); });
        refuse_wrong_cell(&root, block::WATER);
    }

    // Wild hive in terrain V4, seed 5. The original 0.9 save recorded
    // the hive contents but correctly omitted the pristine tree column.
    fn wild_hive_save() -> PathBuf {
        let mut meta = save::WorldMeta::new("w");
        meta.seed = 5;
        meta.worldgen_version = 4;
        save::save_world_meta("w", &meta).unwrap();
        damaged_with_seed(5, |world| {
            world.apply_meta_rules(&meta);
            world.insert_hive((196, 73, -226), crate::bee_hive::HiveData { bees_inside: 0, honey_level: 0 });
        })
    }

    #[test]
    fn fallback_keeps_a_wild_hive_in_an_unsaved_column_empty() {
        let _guard = save::WorldsRootGuard::new("custody-wild-hive");
        let root = wild_hive_save();
        let before = tree(&root);
        let terrain = crate::biome::BiomeGenerator::new(5, crate::biome::Generator::V4);
        let (mut world, _, from) = reopen(AutosavePolicy::PreferKeepStale, false);
        let OpenedFrom::AutosaveAfterLastSaveFailed { kept_as, .. } = from else { panic!("wrong generation") };
        assert_eq!(fs::read(root.join(&kept_as)).unwrap(), before["world.dat"]);
        let backup = root.join(format!("{kept_as}.chunks"));
        for file in ["0_4_0.chunk", "2_5_0.chunk"] {
            assert_eq!(fs::read(backup.join(file)).unwrap(), before[&format!("chunks/{file}")]);
        }
        // Load all eight neighbours first. The scratch check saw none.
        for cx in 11..=13 {
            for cz in -16..=-14 {
                if (cx, cz) != (12, -15) {
                    world.generate_column(cx, cz, &terrain);
                }
            }
        }
        assert!(!world.is_column_present_at(196, -226));
        crate::chunk_stream::load_column_blocks(&mut world, 12, -15, &terrain, false);
        assert_eq!(world.get_block(196, 73, -226), block::BEE_HIVE);
        let hive = world.hive_at((196, 73, -226)).unwrap();
        assert_eq!((hive.bees_inside, hive.honey_level), (0, 0));
        // Even an underground edit includes the pristine hive section.
        world.place_player_block(196, 8, -226, block::GLASS);
        assert!(world.saved_chunks().any(|(key, _)| key == (12, 4, -15)));
    }

    #[test]
    fn fallback_refuses_a_wild_hive_with_conflicting_saved_terrain() {
        for change in ["seed", "generator", "flat", "empty section"] {
            let _guard = save::WorldsRootGuard::new("custody-hive-terrain");
            let root = wild_hive_save();
            let file = root.join("world_meta.json");
            let mut meta = save::peek_world_meta("w").unwrap();
            match change {
                "seed" => meta.seed += 1,
                "generator" => meta.worldgen_version = 2,
                "flat" => meta.world_type = "flat".to_owned(),
                _ => fs::write(root.join("autosave/chunks/12_4_-15.chunk"), vec![0; crate::chunk_record::WIRE_LEN]).unwrap(),
            }
            fs::write(file, serde_json::to_vec(&meta).unwrap()).unwrap();
            let before = tree(&root);
            let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
            assert!(why.contains("hive"), "{change}: {why}");
            assert_eq!(tree(&root), before);
        }
    }

    #[test]
    fn fallback_still_refuses_a_contradicted_or_missing_built_hive() {
        for cell in [CELL, (90, 1, 90)] {
            let _guard = save::WorldsRootGuard::new("custody-built-hive");
            let root = damaged_generation_with(|world| {
                world.insert_hive(cell, crate::bee_hive::HiveData { bees_inside: 1, honey_level: 2 });
            });
            let before = tree(&root);
            let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
            assert!(why.contains("hive"), "{why}");
            assert_eq!(tree(&root), before);
        }
    }

    #[test]
    fn fallback_keeps_a_plan_laid_on_pristine_terrain_that_regenerates() {
        let _guard = save::WorldsRootGuard::new("custody-natural-floor");
        let terrain = crate::biome::BiomeGenerator::new(51, crate::biome::Generator::V2);
        let registry = block::BlockRegistry::new();
        let plan = crate::plan::PlanData::debug_3x3_stone();
        let mut floor = (86, 0, 86);
        damaged_generation_with(|world| {
            world.generate_column(5, 5, &terrain);
            floor.1 = (0..crate::world::WORLD_HEIGHT).rev()
                .find(|&y| world.is_solid(floor.0, y, floor.2, &registry)).unwrap();
            assert!(crate::blueprint_attach::lay_blueprint_on_floor(
                world, &registry, floor, [0, 1, 0], plan.clone(),
            ));
        });
        let (mut world, _, _) = reopen(AutosavePolicy::PreferKeepStale, false);
        assert!(!world.is_column_present_at(floor.0, floor.2));
        crate::chunk_stream::load_column_blocks(&mut world, 5, 5, &terrain, false);
        assert!(world.is_solid(floor.0, floor.1, floor.2, &registry));
        assert_eq!(crate::blueprint_attach::take_recoverable_attachments(&mut world, floor),
            vec![Item::Plan(Box::new(plan))]);
    }

    #[test]
    fn fallback_retains_generator_fuel_and_pickable_plans_after_another_save() {
        for legacy in [false, true] {
            let _guard = save::WorldsRootGuard::new("custody-print-intact");
            let mut expected = None;
            damaged_generation_with(|world| { expected = Some(print(world, legacy)); });
            let plan = expected.unwrap();
            let (world, seats, _) = reopen(AutosavePolicy::PreferKeepStale, false);
            supersede(&world, &seats).unwrap();
            let (mut world, _, from) = reopen(AutosavePolicy::Prefer, false);
            assert_eq!(from, OpenedFrom::LastSave);
            if legacy {
                assert_eq!(world.get_block(CELL.0, CELL.1, CELL.2), block::LATENT_PRINT);
                assert_eq!(world.latent_print_at(CELL).unwrap().plan_data, plan);
            } else {
                assert_eq!(world.get_block(CELL.0, CELL.1, CELL.2), block::STONE);
                let items = crate::blueprint_attach::take_recoverable_attachments(&mut world, CELL);
                assert_eq!(items, vec![Item::Plan(Box::new(plan))]);
                assert!(crate::blueprint_attach::take_recoverable_attachments(&mut world, CELL).is_empty());
            }
        }
        for id in [block::STEAM_GENERATOR, block::STEAM_GENERATOR_LIT] {
            let _guard = save::WorldsRootGuard::new("custody-generator-intact");
            damaged_generation_with(|world| fuelled(world, id));
            let (world, seats, _) = reopen(AutosavePolicy::PreferKeepStale, false);
            supersede(&world, &seats).unwrap();
            let (world, _, from) = reopen(AutosavePolicy::Prefer, false);
            assert_eq!(from, OpenedFrom::LastSave);
            let fuel = world.power_device_at(CELL).unwrap().fuel.as_ref().unwrap();
            assert_eq!(fuel.fuel, Some(ItemStack::new_material(crate::item::MaterialId::Coal, 1)));
        }
    }

    #[test]
    fn uncertain_or_incomplete_fallback_leaves_both_generations_alone() {
        for case in ["tie", "future", "broken", "missing", "chest", "healthy"] {
            let _guard = save::WorldsRootGuard::new("custody-uncertain");
            let root = damaged_generation();
            let section = root.join("chunks/2_5_0.chunk");
            let shared = root.join("autosave/chunks/0_4_0.chunk");
            match case {
                "tie" => {
                    let time = fs::metadata(root.join("autosave/world.dat")).unwrap().modified().unwrap();
                    fs::File::options().write(true).open(&section).unwrap().set_modified(time).unwrap();
                }
                "future" => fs::File::options().write(true).open(&section).unwrap()
                    .set_modified(std::time::SystemTime::now()).unwrap(),
                "broken" => fs::write(shared, b"torn").unwrap(),
                "missing" => fs::rename(root.join("autosave/chunks"), root.join("unavailable")).unwrap(),
                "chest" => fs::rename(shared, root.join("autosave/chunks/3_4_0.chunk")).unwrap(),
                "healthy" => {
                    let mut world = World::new();
                    let seats = arrange(&mut world, true);
                    save::save_world("w", &world, &seats, 51, &[], &[], None, None).unwrap();
                    let before = tree(&root);
                    assert_eq!(reopen(AutosavePolicy::PreferKeepStale, true).2, OpenedFrom::LastSave);
                    assert_eq!(tree(&root), before);
                    continue;
                }
                _ => unreachable!(),
            }
            let before = tree(&root);
            let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
            assert!(why.contains("complete backup"), "{case}: {why}");
            assert_eq!(tree(&root), before, "{case}");
        }
    }

    #[test]
    fn fallback_refuses_lost_players_authored_sections_and_unmatched_visitors() {
        for case in ["prefix", "authors", "joiners", "joiners.new", "copies"] {
            let _guard = save::WorldsRootGuard::new("custody-records");
            let root = damaged_generation();
            let auto = root.join("autosave/world.dat");
            let time = fs::metadata(&auto).unwrap().modified().unwrap();
            let mut save = save::read_world_save(&fs::read(&auto).unwrap()).unwrap();
            match case {
                "prefix" => {
                    // A torn current record can look exactly like a complete legacy save.
                    let prefix = bincode::serialize(&(save.seed, save.player_x, save.player_y,
                        save.player_z, save.player_health, save.hotbar_slot, save.inventory)).unwrap();
                    let (legacy, partial) = save::read_world_save_reporting(&prefix).unwrap();
                    assert!(!partial && legacy.players.is_empty() && legacy.chests.is_empty());
                    fs::write(&auto, prefix).unwrap();
                }
                "authors" => {
                    // The chest section is intact but the older record also needs
                    // the missing paid cell. A newer file alone cannot replace it.
                    save.block_authors = Some(crate::authorship::SavedAuthorship {
                        keys: vec![crate::authorship::AuthorKey::Local(0)],
                        chunks: vec![(2, 5, 0, vec![(crate::authorship::cell_of(33, 81, 1), 0)])],
                        starters: vec![],
                    });
                    fs::write(&auto, crate::save_format::encode_world_save(&save).unwrap()).unwrap();
                }
                "copies" => fs::write(root.join("autosave").join(joiner_stage::COPIES), b"unknown").unwrap(),
                _ => {
                    fs::create_dir_all(root.join(case)).unwrap();
                    fs::write(root.join(case).join("visitor.dat"), b"unmatched").unwrap();
                }
            }
            fs::File::options().write(true).open(&auto).unwrap().set_modified(time).unwrap();
            let before = tree(&root);
            let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
            assert!(why.contains("complete backup"), "{case}: {why}");
            assert_eq!(tree(&root), before, "{case}");
        }
    }

    #[test]
    fn fallback_failure_settling_after_isolation_preserves_recovery_guidance() {
        // With an inert preparation, every journal check resyncs the root.
        // Fail the first such check after the snapshot and isolation succeed.
        for nth in 1..=12 {
            let _guard = save::WorldsRootGuard::new("custody-finalise");
            let root = damaged_generation();
            fs::create_dir_all(root.join(PREP)).unwrap();
            let fault = fsync::tests::fail_directory_on_match(&root, nth);
            let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
            drop(fault);
            if !root.join("chunks/2_5_0.chunk").exists() {
                let note = crate::save_format::unopenable_message(&why);
                assert!(note.contains("Keep the entire world folder") && !note.contains("Nothing was changed"), "{note}");
                reopen(AutosavePolicy::PreferKeepStale, false);
                return;
            }
        }
        panic!("never reached the final journal check");
    }

    #[test]
    fn fallback_restarts_after_backup_and_after_isolation() {
        for at in ["", "chunks"] {
            let _guard = save::WorldsRootGuard::new("custody-cut");
            let root = damaged_generation();
            let original = tree(&root);
            let fault = fsync::tests::fail_directory_on_match(&root.join(at), 1);
            let why = open_world("w", &mut World::new(), AutosavePolicy::Prefer).unwrap_err();
            assert!(!crate::save_format::unopenable_message(&why).contains("Nothing was changed"));
            drop(fault);
            let section = "chunks/2_5_0.chunk";
            assert_eq!(root.join(section).exists(), at.is_empty());
            let preserved = tree(&root);
            for (key, data) in &original {
                if at.is_empty() || key != section {
                    assert_eq!(preserved.get(key), Some(data), "{key}");
                }
            }
            assert!(preserved.iter().any(|(n, b)| n.ends_with(".chunks/2_5_0.chunk") && b == &original[section]));
            let (world, seats, _) = reopen(AutosavePolicy::PreferKeepStale, false);
            supersede(&world, &seats).unwrap();
            assert_eq!(reopen(AutosavePolicy::PreferKeepStale, false).2, OpenedFrom::LastSave);
        }
    }

    #[test]
    fn older_autosave_does_not_resurrect_a_later_paid_section() {
        let _guard = save::WorldsRootGuard::new("custody-fallback");
        let root = damaged_generation();
        let original = tree(&root);
        let (world, seats, from) = reopen(AutosavePolicy::PreferKeepStale, false);
        let OpenedFrom::AutosaveAfterLastSaveFailed { kept_as, .. } = from else { panic!("wrong generation") };
        let backup = root.join(format!("{kept_as}.chunks"));
        assert!(!root.join("chunks/2_5_0.chunk").exists());
        assert_eq!(fs::read(root.join("chunks/0_4_0.chunk")).unwrap(), original["chunks/0_4_0.chunk"]);
        let before = tree(&root);
        let why = crate::save_format::with_world_dat_cap(1, || supersede(&world, &seats)).unwrap_err();
        assert!(why.starts_with(crate::save_format::TOO_BIG_TO_SAVE), "{why}");
        assert_eq!(tree(&root), before);
        supersede(&world, &seats).unwrap();
        assert!(!save::has_autosave("w"));
        assert_eq!(reopen(AutosavePolicy::PreferKeepStale, false).2, OpenedFrom::LastSave);
        let (world, seats, _) = reopen(AutosavePolicy::Prefer, false);
        supersede(&world, &seats).unwrap();
        reopen(AutosavePolicy::Prefer, false);
        for file in ["0_4_0.chunk", "2_5_0.chunk"] {
            assert_eq!(fs::read(backup.join(file)).unwrap(), original[&format!("chunks/{file}")]);
        }
    }
}
