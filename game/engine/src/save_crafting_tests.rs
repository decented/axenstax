//! A save may land between two clicks, even if the player never closes the window.

use super::*;
use crate::block;
use crate::player_slot::PlayerSlot;
use crate::world_open::{AutosavePolicy, OpenedFrom, OpenedWorld, open_world};

fn seat(index: usize) -> PlayerSlot {
    PlayerSlot::new(index, glam::Vec3::new(0.5, 70.0, 2.5), 1.0)
}

fn private_plan() -> ItemStack {
    let mut plan = crate::plan::PlanData::debug_3x3_stone();
    plan.name = "The potting shed".into();
    ItemStack {
        item: Item::Plan(Box::new(plan)),
        count: 1,
    }
}

fn reopen(name: &str, expected: OpenedFrom) -> Box<WorldSave> {
    let mut world = World::new();
    let OpenedWorld::Loaded { save, from, .. } = open_world(name, &mut world, AutosavePolicy::Prefer).unwrap() else {
        panic!("lost the saved world")
    };
    assert_eq!(from, expected);
    assert_eq!(world.get_block(0, 70, 0), block::CRAFTING_TABLE);
    save
}

fn bag(slots: &[SavedSlot]) -> Inventory {
    let mut inv = Inventory::new();
    restore_inventory(&mut inv, slots);
    inv
}

fn leave_mid_click() {
    let mut world = World::new();
    world.set_block(0, 70, 0, block::CRAFTING_TABLE);
    let mut seats = vec![seat(0), seat(1)];
    let first = &mut seats[0];
    first
        .inventory
        .set_slot(5, Some(ItemStack::new_block(block::OAK_LOG, 60)));
    first
        .inventory
        .set_slot(3, Some(ItemStack::new_block(block::OAK_LOG, 9)));
    first.inventory.set_slot(4, Some(ItemStack::new_block(block::TORCH, 5)));
    first
        .crafting_ui
        .open_player_crafting(&first.inventory, &first.armour_slots, &first.offhand);
    assert!(first.crafting_ui.click_inventory_slot(3, &mut first.inventory, false));
    assert!(first.crafting_ui.click_grid_slot(0, 0, &mut first.inventory, false));
    assert!(first.crafting_ui.click_inventory_slot(4, &mut first.inventory, false));

    let second = &mut seats[1];
    // Leave no other copy of the Plan in the local body store.
    second.inventory = Inventory::new();
    second.inventory.set_slot(6, Some(ItemStack::new_block(block::DIRT, 7)));
    second.inventory.set_slot(7, Some(private_plan()));
    second.offhand = Some(ItemStack::new_block(block::TORCH, 3));
    second
        .crafting_ui
        .open_table_crafting([0, 70, 0], &second.inventory, &second.armour_slots, &second.offhand);
    assert!(second.crafting_ui.click_inventory_slot(6, &mut second.inventory, false));
    assert!(second.crafting_ui.click_grid_slot(2, 2, &mut second.inventory, false));
    assert!(second.crafting_ui.click_inventory_slot(7, &mut second.inventory, false));

    autosave_world("auto", &world, &seats, 42, &[], &[], None, None).unwrap();
    save_world_superseding_autosave("manual", &world, &seats, 42, &[], &[], None, None).unwrap();
    assert!(seats.iter().all(|s| s.crafting_ui.open));
    assert_eq!(seats[0].inventory.slot(5).unwrap().count, 60);
    assert_eq!(
        seats[0].crafting_ui.grid[0][0],
        Some(ItemStack::new_block(block::OAK_LOG, 9))
    );
    assert_eq!(
        seats[0].crafting_ui.cursor_item,
        Some(ItemStack::new_block(block::TORCH, 5))
    );
    assert_eq!(
        seats[0].crafting_ui.result,
        Some(ItemStack::new_block(block::OAK_PLANKS, 4))
    );
    assert_eq!(seats[1].inventory.free_slot_count(), 36);
    assert_eq!(
        seats[1].crafting_ui.grid[2][2],
        Some(ItemStack::new_block(block::DIRT, 7))
    );
    assert_eq!(seats[1].crafting_ui.cursor_item, Some(private_plan()));
    // Only this test's own child exits, without a Close, a clean quit or destructors.
    std::process::exit(43)
}

#[test]
fn unbound_windows_survive_process_exit_in_both_local_bags() {
    const ROOT: &str = "AXENSTAX_TEST_CRAFT_WINDOW_WRITER";
    if let Some(root) = std::env::var_os(ROOT) {
        let root = PathBuf::from(root);
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        assert!(
            root.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("axenstax-test-worlds-craft-window-")
        );
        return with_worlds_root(&root, leave_mid_click);
    }
    let _guard = WorldsRootGuard::new("craft-window");
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "save::crafting_tests::unbound_windows_survive_process_exit_in_both_local_bags",
            "--nocapture",
        ])
        .env(ROOT, worlds_root())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(43), "{output:?}");

    for (name, from) in [("auto", OpenedFrom::Autosave), ("manual", OpenedFrom::LastSave)] {
        let save = reopen(name, from);
        assert!(save.local_personal.is_none());
        assert_eq!(save.players.len(), 2);
        assert_eq!(save.inventory, save.players[0].inventory);
        let first = bag(&save.players[0].inventory);
        assert_eq!(
            first.free_slot_count(),
            33,
            "no crafted output until the player takes it"
        );
        assert_eq!(first.slot(5), Some(&ItemStack::new_block(block::OAK_LOG, 64)));
        assert_eq!(first.slot(0), Some(&ItemStack::new_block(block::OAK_LOG, 5)));
        assert_eq!(first.slot(1), Some(&ItemStack::new_block(block::TORCH, 5)));
        let second = bag(&save.players[1].inventory);
        assert_eq!(second.free_slot_count(), 34);
        assert_eq!(second.slot(0), Some(&ItemStack::new_block(block::DIRT, 7)));
        assert_eq!(second.slot(1), Some(&private_plan()));
        assert_eq!(
            restore_offhand(save.player_offhands.as_ref(), 1),
            Some(ItemStack::new_block(block::TORCH, 3))
        );
    }
}

#[test]
fn a_partial_close_refuses_every_writer_and_keeps_the_previous_autosave() {
    let _guard = WorldsRootGuard::new("craft-full");
    let name = "full";
    let mut world = World::new();
    world.set_block(0, 70, 0, block::CRAFTING_TABLE);
    let mut seats = vec![seat(0), seat(1)];
    // A refused Close can leave an outlying cell behind a hidden screen.
    seats[0].crafting_ui.grid[2][2] = Some(ItemStack::new_block(block::GLASS, 3));
    seats[1]
        .inventory
        .set_slot(0, Some(ItemStack::new_block(block::DIRT, 2)));
    autosave_world(name, &world, &seats, 42, &[], &[], None, None).unwrap();
    let dir = world_dir(name);
    let prior = fs::read(dir.join("autosave/world.dat")).unwrap();
    world.set_block(0, 70, 0, block::AIR);
    let s = &mut seats[1];
    for i in 0..crate::window::SLOTS {
        s.inventory.set_slot(
            i,
            Some(ItemStack::new_block(block::STONE, if i == 0 { 63 } else { 64 })),
        );
    }
    s.crafting_ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 2));
    let plan = private_plan();
    let Item::Plan(body) = &plan.item else { unreachable!() };
    let marker = crate::plan::marker(body);
    assert!(crate::plan_store::resolve(marker).is_none());
    s.crafting_ui.cursor_item = Some(plan);
    for result in [
        check_world_save_size(&world, &seats, 42, &[], &[], None, None),
        autosave_world(name, &world, &seats, 42, &[], &[], None, None),
        save_world_superseding_autosave(name, &world, &seats, 42, &[], &[], None, None),
    ] {
        assert!(result.unwrap_err().contains("Player 2"));
    }
    assert_eq!(seats[1].inventory.slot(0).unwrap().count, 63);
    assert_eq!(
        seats[1].crafting_ui.grid[0][0],
        Some(ItemStack::new_block(block::STONE, 2))
    );
    assert_eq!(seats[1].crafting_ui.cursor_item, Some(private_plan()));
    assert!(
        crate::plan_store::resolve(marker).is_none(),
        "a dry run must not write the Plan store"
    );
    assert_eq!(fs::read(dir.join("autosave/world.dat")).unwrap(), prior);
    assert!(!dir.join("world.dat").exists());
    let old = reopen(name, OpenedFrom::Autosave);
    assert_eq!(
        bag(&old.players[0].inventory).slot(0),
        Some(&ItemStack::new_block(block::GLASS, 3))
    );
    assert_eq!(
        bag(&old.players[1].inventory).slot(0),
        Some(&ItemStack::new_block(block::DIRT, 2))
    );

    // Free enough room, then let the very same session save again.
    seats[1].inventory.set_slot(1, None);
    seats[1].inventory.set_slot(2, None);
    save_world_superseding_autosave(name, &world, &seats, 42, &[], &[], None, None).unwrap();
    assert!(!dir.join("autosave/world.dat").exists());
    let mut back = World::new();
    let (save, _) = load_world(name, &mut back).unwrap();
    let recovered = bag(&save.players[1].inventory);
    assert_eq!(recovered.slot(0).unwrap().count, 64);
    assert_eq!(recovered.slot(1), Some(&ItemStack::new_block(block::STONE, 1)));
    assert_eq!(recovered.slot(2), Some(&private_plan()));
    assert_eq!(back.get_block(0, 70, 0), block::AIR);
}

#[test]
fn bound_host_keeps_one_window_and_split_seat_keeps_its_own_bag() {
    let _guard = WorldsRootGuard::new("craft-bound");
    let mut world = World::new();
    world.set_block(0, 70, 0, block::CRAFTING_TABLE);
    let scope = [19; 16];
    world.quest_scope = Some(scope);
    let quests = crate::quest_npcs::QuestWorldSave { scope, npcs: vec![] };
    let mut seats = vec![seat(0), seat(1)];
    let host = &mut seats[0];
    host.personal_binding = Some(crate::progression::GameplayBinding::WorldLocal {
        scope,
        player: crate::progression::WorldPlayer::LegacyLocal(0),
    });
    host.crafting_ui.cursor_item = Some(private_plan());
    host.crafting_ui.grid[1][1] = Some(ItemStack::new_block(block::DIRT, 3));
    crate::handover::live::capture::remember_local0_plans(host).unwrap();
    seats[1].crafting_ui.cursor_item = Some(ItemStack::new_block(block::STONE, 4));
    save_world_superseding_autosave("bound", &world, &seats, 42, &[], &[], Some(&quests), None).unwrap();
    drop((seats, world));

    let save = reopen("bound", OpenedFrom::LastSave);
    assert_eq!(bag(&save.inventory).free_slot_count(), 36);
    assert_eq!(save.inventory, save.players[0].inventory);
    let selected = crate::gameplay_attachment::selected_world_local(
        save.local_personal.as_ref().unwrap(),
        save.quest_world.as_ref().map(|w| w.scope),
        None,
        Some(0),
    )
    .unwrap();
    let mut host = seat(0);
    crate::handover::live::personal_adapter::install(&selected, &mut host).unwrap();
    assert_eq!(host.inventory.free_slot_count(), 36);
    assert_eq!(host.crafting_ui.cursor_item, Some(private_plan()));
    assert_eq!(host.crafting_ui.grid[1][1], Some(ItemStack::new_block(block::DIRT, 3)));
    assert!(
        host.crafting_ui
            .close(&mut host.inventory, &mut host.armour_slots, &mut host.offhand)
    );
    assert_eq!(host.inventory.free_slot_count(), 34);
    assert_eq!(host.inventory.slot(0), Some(&ItemStack::new_block(block::DIRT, 3)));
    assert_eq!(host.inventory.slot(1), Some(&private_plan()));
    let second = bag(&save.players[1].inventory);
    assert_eq!(second.free_slot_count(), 35);
    assert_eq!(second.slot(0), Some(&ItemStack::new_block(block::STONE, 4)));
}
