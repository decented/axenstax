//! Multi-player save/load round-trips. Locks in behaviour before the
//! single-player/HostedServer fork is collapsed: a 2-player save must
//! restore both players, a legacy single-player save must still load
//! into the first slot, and `GameServer::initial_load` must pick up N
//! players from disk.
//!
//! Tests write to `worlds/<unique-name>/` (relative to the engine manifest
//! dir) and clean up after themselves. Native-only — save_world is not
//! exposed as a sync API on WASM.

#![cfg(not(target_arch = "wasm32"))]

use glam::Vec3;

use crate::block::STONE;
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::ItemStack;
use crate::player_slot::PlayerSlot;
use crate::save::{self, PlayerSaveData, SavedSlot, WorldSave};
use crate::server::GameServer;
use crate::world::World;

/// Build a PlayerSlot with a handcrafted position, yaw, pitch, health,
/// hotbar slot, and a deterministic inventory (slot 0 filled, slot 5 tool).
fn make_slot(index: usize, pos: Vec3, yaw: f32, pitch: f32, health: f32) -> PlayerSlot {
    let mut slot = PlayerSlot::new(index, pos, 1.0);
    slot.camera.yaw = yaw;
    slot.camera.pitch = pitch;
    slot.combat.health = health;
    slot.hotbar_slot = 3;

    slot.inventory.set_slot(0, Some(ItemStack::new_block(STONE, 42)));
    slot.inventory.set_slot(
        5,
        Some(ItemStack::new_tool(Tool::new(
            ToolType::Pickaxe,
            ToolMaterial::Stone,
        ))),
    );
    slot
}

/// Remove any leftover world directory for this test name, in both the
/// before and after phases. Failure to clean is not fatal — the directory
/// may not exist.
fn scrub(name: &str) {
    let _ = save::delete_world(name);
}

#[test]
fn save_world_persists_two_players() {
    let name = "__test_save_two_players__";
    scrub(name);

    let world = World::new();
    let p1 = make_slot(0, Vec3::new(10.0, 80.0, 20.0), 1.5, -0.2, 18.0);
    let p2 = make_slot(1, Vec3::new(-30.0, 65.0, 5.0), -0.5, 0.1, 12.0);

    save::save_world(name, &world, &[p1, p2], 42, &[], &[], None, None).expect("save_world");

    let mut loaded_world = World::new();
    let (save, _chunk_count) = save::load_world(name, &mut loaded_world).expect("load_world");

    assert_eq!(save.players.len(), 2, "both players must be in the save");
    assert_eq!(save.players[0].x, 10.0);
    assert_eq!(save.players[0].y, 80.0);
    assert_eq!(save.players[0].z, 20.0);
    assert_eq!(save.players[0].yaw, 1.5);
    assert_eq!(save.players[0].health, 18.0);
    assert_eq!(save.players[0].hotbar_slot, 3);
    assert_eq!(save.players[1].x, -30.0);
    assert_eq!(save.players[1].y, 65.0);
    assert_eq!(save.players[1].z, 5.0);
    assert_eq!(save.players[1].health, 12.0);

    // Legacy top-level fields must mirror player 0 for backward compat.
    assert_eq!(save.player_x, 10.0);
    assert_eq!(save.player_health, 18.0);

    // Inventory content must survive the round-trip for both players.
    for p in &save.players {
        match &p.inventory[0] {
            SavedSlot::Block { block_id, count } => {
                assert_eq!(*block_id, STONE);
                assert_eq!(*count, 42);
            }
            _ => panic!("expected block in slot 0"),
        }
        match &p.inventory[5] {
            SavedSlot::Tool {
                tool_type,
                material,
                ..
            } => {
                assert_eq!(*tool_type, ToolType::Pickaxe);
                assert_eq!(*material, ToolMaterial::Stone);
            }
            _ => panic!("expected tool in slot 5"),
        }
    }

    scrub(name);
}

#[test]
fn armour_slots_round_trip_through_save_with_full_iron_set() {
    // Spec 28e — equipping a full Iron set on a player must survive
    // serialise + deserialise, with each piece's slot/material/durability
    // preserved.
    use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot, max_durability};

    let name = "__test_save_full_iron_armour__";
    scrub(name);

    let world = World::new();
    let mut p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    // Dirty up the Chestplate durability so the round-trip proves it's
    // exact-restored, not just material-restored.
    p1.armour_slots[ArmourSlot::Helmet as usize] =
        Some(ArmourItem::new(ArmourSlot::Helmet, ArmourMaterial::Iron));
    let mut chest = ArmourItem::new(ArmourSlot::Chestplate, ArmourMaterial::Iron);
    chest.durability = max_durability(ArmourSlot::Chestplate, ArmourMaterial::Iron) - 17;
    p1.armour_slots[ArmourSlot::Chestplate as usize] = Some(chest);
    p1.armour_slots[ArmourSlot::Leggings as usize] =
        Some(ArmourItem::new(ArmourSlot::Leggings, ArmourMaterial::Iron));
    p1.armour_slots[ArmourSlot::Boots as usize] =
        Some(ArmourItem::new(ArmourSlot::Boots, ArmourMaterial::Iron));

    save::save_world(name, &world, &[p1], 7, &[], &[], None, None).expect("save_world");

    let mut loaded_world = World::new();
    let (save, _chunks) = save::load_world(name, &mut loaded_world).expect("load_world");

    let p = &save.players[0];
    let restored = save::restore_armour_slots(&p.armour_slots);
    for slot in [
        ArmourSlot::Helmet, ArmourSlot::Chestplate,
        ArmourSlot::Leggings, ArmourSlot::Boots,
    ] {
        let piece = restored[slot as usize].as_ref()
            .unwrap_or_else(|| panic!("{:?} slot lost on save round-trip", slot));
        assert_eq!(piece.slot, slot);
        assert_eq!(piece.material, ArmourMaterial::Iron);
    }
    // Damaged chestplate durability must round-trip exactly.
    let restored_chest = restored[ArmourSlot::Chestplate as usize].as_ref().unwrap();
    let expected_dur = max_durability(ArmourSlot::Chestplate, ArmourMaterial::Iron) - 17;
    assert_eq!(restored_chest.durability, expected_dur);

    scrub(name);
}

/// The off-hand rides the appended WorldSave field 63 (`player_offhands`): each
/// local player's off-hand comes back as saved, a tool keeps its wear, and a
/// player with none stays empty.
#[test]
fn offhand_round_trips_through_save_for_each_local_player() {
    let name = "__test_save_offhand_round_trip__";
    scrub(name);

    let world = World::new();
    let mut p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    let p2 = make_slot(1, Vec3::new(4.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    p1.offhand = Some(ItemStack::new_block(crate::block::TORCH, 23));
    let mut p3 = make_slot(2, Vec3::new(8.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    let mut worn = Tool::new(ToolType::Sword, ToolMaterial::Iron);
    worn.durability -= 11;
    p3.offhand = Some(ItemStack::new_tool(worn.clone()));

    save::save_world(name, &world, &[p1, p2, p3], 7, &[], &[], None, None).expect("save_world");

    let mut loaded_world = World::new();
    let (save, _chunks) = save::load_world(name, &mut loaded_world).expect("load_world");
    let col = save.player_offhands.as_ref();
    assert_eq!(save::restore_offhand(col, 0), Some(ItemStack::new_block(crate::block::TORCH, 23)));
    assert_eq!(save::restore_offhand(col, 1), None, "player 2 holds nothing in the off-hand");
    assert_eq!(save::restore_offhand(col, 2), Some(ItemStack::new_tool(worn)), "a tool's wear survives");
    assert_eq!(save::restore_offhand(col, 3), None, "a short column reads as empty");

    scrub(name);
}

/// A world nobody holds an off-hand item in writes `None` (one byte), and a
/// save written before the field loads every off-hand empty.
#[test]
fn old_saves_and_unused_offhands_load_empty() {
    let name = "__test_save_offhand_old__";
    scrub(name);

    let world = World::new();
    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 7, &[], &[], None, None).expect("save_world");
    let mut loaded_world = World::new();
    let (save, _chunks) = save::load_world(name, &mut loaded_world).expect("load_world");
    assert!(save.player_offhands.is_none(), "no off-hand item: the column is None");
    assert_eq!(save::restore_offhand(save.player_offhands.as_ref(), 0), None);
    scrub(name);

    // An old save (footer 70: 62 fields, no `player_offhands`): the field reads as absent.
    let mut file = crate::save::minimal_world_save_for_tests(3);
    file.player_offhands = Some(vec![SavedSlot::Block { block_id: crate::block::TORCH, count: 5 }]);
    let mut bytes = bincode::serialize(&file).unwrap();
    crate::save::strip_sign_writers(&mut bytes); // field 70 (Tier 3 books): an older writer had none
    let tail = bincode::serialize(&file.player_offhands).unwrap().len();
    bytes.truncate(bytes.len() - tail - 6); // and the absent Places, keep, two Plan table, lines and Works fields, one None byte each
    bytes.extend_from_slice(&crate::save_format::footer_bytes(70));
    let (old, ..) = crate::save::read_world_save_reporting(&bytes).expect("a footer-70 save opens");
    assert!(old.player_offhands.is_none());
    assert_eq!(save::restore_offhand(old.player_offhands.as_ref(), 0), None);
}

#[test]
fn legacy_single_player_save_synthesises_one_player_entry() {
    // A save with an empty `players` Vec (pre-multi-player format) must
    // still restore, using the top-level legacy fields as synthetic
    // player 0 data. This path is exercised in both chunk_stream.rs and
    // server.rs initial_load.
    let legacy = WorldSave {
        seed: 7,
        player_x: 4.0,
        player_y: 70.0,
        player_z: -2.0,
        player_health: 17.0,
        hotbar_slot: 1,
        inventory: vec![SavedSlot::Block {
            block_id: STONE,
            count: 8,
        }],
        players: vec![],
        campfires: vec![],
        furnaces: vec![],
        vendors: vec![],
        drying_racks: vec![],
        hives: vec![],
        chests: vec![],
        tip_jars: vec![],
        auctions: vec![],
        latent_prints: vec![],
        plots: vec![],
        market_hubs: vec![],
        construction_anchors: vec![],
        architect_plaques: vec![],
        village_anchors: vec![],
        populated_villages: vec![],
        village_bells: vec![],
        village_treasuries: vec![],
        active_raids: vec![],
        raid_scheduler: crate::raid::RaidScheduler::new(),
        raid_kills: vec![],
        brigand_hideouts: vec![],
        bounties: vec![],
        bounty_next_id: 0,
        bounty_last_refresh_tick: 0,
        face_overlays: vec![],
        face_blueprints: vec![],
        face_blueprint_blanks: vec![],
        workshop: Default::default(),
        carts: vec![],
        graves: vec![],
        waypoints: vec![],
        block_meta: vec![],
        power_devices: vec![],
        signs: vec![],
        item_frames: vec![],
        locked_slots: vec![],
        hostile_acts: vec![],
        rigs: vec![],
        exhibits: Vec::new(),
        composters: Vec::new(),
        saved_mobs: Vec::new(),
        satoshi: Default::default(),
        dispensers: Vec::new(),
        rig_clips: Vec::new(),
        local_personal: None,
        quest_world: None,
        worldgen_version: None,
        authority_clock: None,
        block_authors: None,
        region_use: None,
        plan_builds: None,
        plot_succession: None,
        site_boards: None,
        weather_clear_until: None,
        player_offhands: None,
        places: None,
        plan_keep: None,
        plan_makers: None,
        plan_marks: None,
        gates: None,
        works: None,
        sign_writers: Vec::new(),
        library_shelves: None,
        crop_clocks: Vec::new(),
    };

    // Round-trip via bincode to mimic the on-disk path. Defensive: a
    // pre-Wave-29 save (no drying_racks field) must also deserialise
    // cleanly via `#[serde(default)]`. The above struct construction
    // exercises the new-format path; the missing-field path is covered
    // by the bincode-version test elsewhere.
    let bytes = bincode::serialize(&legacy).expect("serialize");
    let decoded: WorldSave = bincode::deserialize(&bytes).expect("deserialize");

    let player_saves: Vec<PlayerSaveData> = if decoded.players.is_empty() {
        vec![PlayerSaveData {
            x: decoded.player_x,
            y: decoded.player_y,
            z: decoded.player_z,
            yaw: 0.0,
            pitch: 0.0,
            health: decoded.player_health,
            hotbar_slot: decoded.hotbar_slot,
            inventory: decoded.inventory.clone(),
            spawn_pos: None, // legacy-save fixture
            hunger: 20,
            reputation: vec![],
            tamed_pets: vec![],
            armour_slots: [None, None, None, None],
            kill_counter: vec![],
            bounties_claimed: vec![],
        }]
    } else {
        decoded.players.clone()
    };

    assert_eq!(player_saves.len(), 1);
    assert_eq!(player_saves[0].x, 4.0);
    assert_eq!(player_saves[0].health, 17.0);
    assert_eq!(player_saves[0].hotbar_slot, 1);
    assert_eq!(player_saves[0].inventory.len(), 1);
}

#[test]
fn grave_block_entity_round_trips_through_save() {
    // #47 — a grave's snapshotted inventory survives save+load, index-aligned,
    // and an old save with no `graves` field still loads (serde-default).
    use crate::item::ItemStack;

    let name = "__test_grave_round_trip__";
    scrub(name);

    let mut world = World::new();
    world.set_block(3, 64, 3, crate::block::GRAVE);
    let mut snapshot = vec![None; crate::grave::GRAVE_SLOTS];
    snapshot[0] = Some(ItemStack::new_block(crate::block::STONE, 42));
    snapshot[17] = Some(ItemStack::new_block(crate::block::DIRT, 9));
    // The off-hand is the grave's last slot (a 37th entry, same save layout).
    snapshot[crate::grave::GRAVE_OFFHAND_SLOT] =
        Some(ItemStack::new_tool(crate::crafting::Tool::new(crate::crafting::ToolType::Shield, crate::crafting::ToolMaterial::Wood)));
    world.insert_grave((3, 64, 3), crate::grave::GraveData::from_snapshot(snapshot, 555));

    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 99, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load_world");

    assert_eq!(loaded_save.graves.len(), 1, "grave persisted to the save");
    let g = loaded.grave_at((3, 64, 3)).expect("grave restored to world");
    assert_eq!(g.created_tick, 555);
    // Index-aligned: slot 0 = 42 stone, slot 17 = 9 dirt, slot 1 empty.
    assert_eq!(g.slots[0].as_ref().map(|s| s.count), Some(42));
    assert_eq!(g.slots[17].as_ref().map(|s| s.count), Some(9));
    assert!(g.slots[1].is_none());
    assert_eq!(g.slots.len(), crate::grave::GRAVE_SLOTS, "the 37-slot grave round-trips");
    assert!(
        matches!(
            g.slots[crate::grave::GRAVE_OFFHAND_SLOT].as_ref().map(|s| &s.item),
            Some(crate::item::Item::Tool(t)) if t.tool_type == crate::crafting::ToolType::Shield
        ),
        "the off-hand slot survived"
    );

    scrub(name);
}

#[test]
fn an_old_36_slot_grave_loads_from_a_save_and_reclaims() {
    // A grave saved before the off-hand joined it holds a 36-entry Vec: the
    // save stores a Vec, so the old shape still loads, with no format change.
    use crate::item::ItemStack;

    let name = "__test_grave_old_shape__";
    scrub(name);
    let mut world = World::new();
    world.set_block(3, 64, 3, crate::block::GRAVE);
    let mut old = vec![None; 36];
    old[2] = Some(ItemStack::new_block(crate::block::STONE, 12));
    world.insert_grave((3, 64, 3), crate::grave::GraveData { slots: old, created_tick: 7 });
    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 99, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    save::load_world(name, &mut loaded).expect("load_world");
    let mut g = loaded.grave_at((3, 64, 3)).expect("grave restored").clone();
    assert_eq!(g.slots.len(), 36, "the old shape is kept as saved");
    let mut inv = crate::inventory::Inventory::new();
    let mut off = None;
    assert!(g.restore_to_player(&mut inv, &mut off));
    assert_eq!(inv.slot(2).map(|s| s.count), Some(12));
    assert!(off.is_none());

    scrub(name);
}

#[test]
fn exhibits_authored_in_world_survive_save_reload() {
    // Creator Gallery (Spec 2026-06-19 §9, Phase 1c) — exhibits authored on the
    // live `World.exhibits` list (the effect of `/exhibit place`) are snapshotted
    // into the save and restored to a fresh world on load. Proves the whole 1c
    // chain end-to-end: runtime list → WorldSave snapshot → bincode → restore.
    use crate::exhibit::{Exhibit, Presentation};

    let name = "__test_exhibit_round_trip__";
    scrub(name);

    let mut world = World::new();
    world.exhibits.push(Exhibit {
        x: 1,
        y: 64,
        z: 1,
        presentation: Presentation::Wall,
        image_ref: "wall.png".to_string(),
        width: 2.0,
        height: 2.0,
        yaw: 0.0,
        label: "Wall One".to_string(),
        link: None,
        sku: None,
        price: None,
    });
    world.exhibits.push(Exhibit {
        x: 4,
        y: 65,
        z: -2,
        presentation: Presentation::Standing,
        image_ref: "stand.png".to_string(),
        width: 1.0,
        height: 3.0,
        yaw: 0.78,
        label: String::new(),
        link: None,
        sku: None,
        price: None,
    });

    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 7, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load_world");

    // The save carries both authored exhibits...
    assert_eq!(loaded_save.exhibits.len(), 2, "both exhibits snapshotted to save");
    // ...and they are restored onto the live world for rendering.
    assert_eq!(loaded.exhibits.len(), 2, "both exhibits restored to world");
    assert_eq!(loaded.exhibits[0].image_ref, "wall.png");
    assert_eq!(loaded.exhibits[0].presentation, Presentation::Wall);
    assert_eq!(loaded.exhibits[0].label, "Wall One");
    assert_eq!(loaded.exhibits[1].image_ref, "stand.png");
    assert_eq!(loaded.exhibits[1].presentation, Presentation::Standing);
    assert!((loaded.exhibits[1].yaw - 0.78).abs() < 1e-6);

    scrub(name);
}

#[test]
fn primed_keg_and_loaded_composter_survive_save_reload() {
    // Spec 49 (Explosives) — a primed Blasting Keg (fuse mid-burn, persisted via
    // the `power_devices` side-table because the keg is a PowerDevice) and a
    // loaded Composter (input + ageing progress, its own side-table) round-trip
    // through save → bincode → restore.
    let name = "__test_explosives_round_trip__";
    scrub(name);

    let mut world = World::new();
    // A primed keg: a BLASTING_KEG block + a PowerDevice with a half-burnt fuse.
    world.set_block(2, 64, 2, crate::block::BLASTING_KEG);
    let mut keg = crate::power::PowerDeviceData::new(
        crate::power::PowerDeviceKind::BlastingKeg,
        crate::meta::Facing::Up,
    );
    keg.charge = 47; // fuse mid-burn
    world.insert_power_device((2, 64, 2), keg);
    // A loaded composter: WheatSeeds in the input, some ageing progress.
    world.set_block(5, 64, 5, crate::block::COMPOSTER);
    let mut comp = crate::workstation::WorkstationState::new();
    comp.input = Some(crate::item::ItemStack::new_material(
        crate::item::MaterialId::WheatSeeds,
        3,
    ));
    comp.progress_ticks = 120;
    world.insert_composter((5, 64, 5), comp);

    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 7, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load_world");

    // The keg's fuse persisted via the power-device side-table.
    let keg_back = loaded
        .power_device_at((2, 64, 2))
        .expect("keg power device restored");
    assert_eq!(keg_back.kind, crate::power::PowerDeviceKind::BlastingKeg);
    assert_eq!(keg_back.charge, 47, "the half-burnt fuse persisted");

    // The composter's contents persisted via its own side-table.
    assert_eq!(loaded_save.composters.len(), 1, "composter snapshotted to save");
    let restored = loaded
        .composter_at((5, 64, 5))
        .expect("composter restored to world");
    assert_eq!(restored.progress_ticks, 120, "ageing progress persisted");
    let input = restored.input.as_ref().expect("input persisted");
    assert!(matches!(
        input.item,
        crate::item::Item::Material(crate::item::MaterialId::WheatSeeds)
    ));
    assert_eq!(input.count, 3);

    scrub(name);
}

#[test]
fn crop_clocks_keep_the_same_harvest_ticks_through_a_solo_save() {
    use crate::{block, growth};

    let _guard = save::WorldsRootGuard::new("crop-clocks");
    let mut world = World::new();
    let cells = [(-3, 70, 1), (1, 70, 1), (2, 70, 1)];
    for ((x, y, z), seed) in cells.into_iter().zip([block::CORN_STAGE_0, block::COTTON_STAGE_0, block::WHEAT_STAGE_0]) {
        world.set_block(x, y - 1, z, block::TILLED_SOIL);
        world.set_block(x, y, z, seed);
        world.set_sky_light_at(x, y, z, 15);
    }
    for pass in 1..=110 {
        growth::advance_crops(&mut world, pass * growth::FARM_SCAN_TICKS, cells);
    }
    let player = make_slot(0, Vec3::new(0.5, 70.0, 1.5), 0.0, 0.0, 20.0);
    save::save_world("field", &world, &[player], 99, &[], &[], None, None).expect("save");
    let mut loaded = World::new();
    let (snapshot, _) = save::load_world("field", &mut loaded).expect("reload");
    assert!(snapshot.block_meta.is_empty(), "no timers in visible metadata");
    let positions: Vec<_> = snapshot.crop_clocks.iter().map(|&(x, y, z, _)| (x, y, z)).collect();
    assert_eq!(positions, cells, "clock rows are in canonical order");
    assert_eq!(loaded.crop_clocks.len(), 3);
    assert_eq!(loaded.crop_clocks, world.crop_clocks);
    for (x, y, z) in cells {
        assert_eq!(loaded.meta_at(x, y, z), 0);
        loaded.set_sky_light_at(x, y, z, 15);
    }
    for pass in 111..=300 {
        let tick = pass * growth::FARM_SCAN_TICKS;
        assert_eq!(
            growth::advance_crops(&mut world, tick, cells),
            growth::advance_crops(&mut loaded, tick, cells),
            "different stage or timing at {tick}",
        );
    }
    assert!(loaded.crop_clocks.is_empty());
    assert_eq!(loaded.get_block(-3, 70, 1), block::CORN_STAGE_3);
}

#[test]
fn log_beams_and_unmarked_trunks_survive_reload() {
    use crate::block::{ACACIA_LOG, DARK_OAK_LOG, OAK_LOG, RUBBER_LOG};
    use crate::meta::LogAxis;

    let _guard = save::WorldsRootGuard::new("beam-axes");
    let mut world = World::new();
    let cases = [
        (-1, OAK_LOG, LogAxis::X.meta()), (0, ACACIA_LOG, LogAxis::Z.meta()),
        (15, DARK_OAK_LOG, 0), (16, RUBBER_LOG, LogAxis::X.meta()),
    ];
    for (x, block, m) in cases {
        world.set_block(x, 70, 5, block);
        world.set_meta((x, 70, 5), m);
    }
    let player = make_slot(0, Vec3::new(7.5, 70.0, 5.5), 0.0, 0.0, 20.0);
    save::save_world("beams", &world, &[player], 99, &[], &[], None, None).expect("save");
    let mut loaded = World::new();
    save::load_world("beams", &mut loaded).expect("reload");
    for (x, block, m) in cases {
        assert_eq!((loaded.get_block(x, 70, 5), loaded.meta_at(x, 70, 5)), (block, m));
    }
}

#[test]
fn furnace_front_survives_a_lit_save_and_extinguishing_after_reload() {
    use crate::block::{FURNACE, FURNACE_LIT};
    use crate::furnace::{FurnaceData, tick_all};
    use crate::item::MaterialId;
    use crate::meta::Facing;

    let _guard = save::WorldsRootGuard::new("furnace-front");
    let mut world = World::new();
    let cell = (5, 70, 5);
    let front = Facing::East.to_bits();
    world.set_block(5, 70, 5, FURNACE);
    world.set_meta(cell, front);
    world.insert_furnace(cell, FurnaceData {
        input: Some(ItemStack::new_material(MaterialId::Copper, 1)),
        fuel: Some(ItemStack::new_material(MaterialId::GreenLog, 1)),
        ..Default::default()
    });
    let lit = tick_all(&mut world);
    assert_eq!(lit.changes.len(), 1);
    assert_eq!((lit.changes[0].new_block, lit.changes[0].meta), (FURNACE_LIT, front));

    let player = make_slot(0, Vec3::new(7.5, 70.0, 5.5), 0.0, 0.0, 20.0);
    save::save_world("forge", &world, &[player], 99, &[], &[], None, None).expect("save");
    let mut loaded = World::new();
    save::load_world("forge", &mut loaded).expect("reload");
    assert_eq!((loaded.get_block(5, 70, 5), loaded.meta_at(5, 70, 5)), (FURNACE_LIT, front));
    loaded.furnace_at_mut(cell).expect("restored furnace").input = None;
    let unlit = tick_all(&mut loaded);
    assert_eq!(unlit.changes.len(), 1);
    assert_eq!((unlit.changes[0].new_block, unlit.changes[0].meta), (FURNACE, front));
    assert_eq!(loaded.meta_at(5, 70, 5), front);
}

#[test]
fn campfire_block_entity_round_trips_through_save() {
    // Wave 27 — campfire state survives save+load. Place a campfire,
    // fuel it, put a meat in slot 1, save, load, assert the state
    // matches.
    use crate::campfire::{CampfireData, CookSlot};
    use crate::item::MaterialId;

    let name = "__test_campfire_round_trip__";
    scrub(name);

    let mut world = World::new();
    world.set_block(5, 70, 5, crate::block::CAMPFIRE);
    let mut cf = CampfireData::default();
    cf.fuel_ticks = 1200; // 60 s of fuel = 1 log
    cf.slots[1] = CookSlot {
        item: Some(MaterialId::RawBeef),
        progress_ticks: 137,
    };
    world.insert_campfire((5, 70, 5), cf);

    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 99, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load_world");

    // Save includes the campfire.
    assert_eq!(loaded_save.campfires.len(), 1);
    let saved_cf = &loaded_save.campfires[0];
    assert_eq!((saved_cf.x, saved_cf.y, saved_cf.z), (5, 70, 5));
    assert_eq!(saved_cf.data.fuel_ticks, 1200);
    assert_eq!(saved_cf.data.slots[1].item, Some(MaterialId::RawBeef));
    assert_eq!(saved_cf.data.slots[1].progress_ticks, 137);

    // Loaded world's block_entities map has the campfire too — via
    // the Spec 20 Phase 2 variant-aware helper.
    let restored = loaded.campfire_at((5, 70, 5)).expect("restored cf");
    assert_eq!(restored.fuel_ticks, 1200);
    assert_eq!(restored.slots[1].item, Some(MaterialId::RawBeef));

    scrub(name);
}

#[test]
fn drying_rack_round_trips_through_save() {
    // Wave 29 — drying-rack state survives save+load. Mirrors the
    // campfire round-trip pattern: populate three slots at different
    // seasoning stages, save, load, assert exact match.
    use crate::drying_rack::{DryingRackData, LogSpecies, RackSlot, SEASON_TICKS};

    let name = "__test_drying_rack_round_trip__";
    scrub(name);

    let mut world = World::new();
    world.set_block(3, 70, 4, crate::block::DRYING_RACK);
    let mut rack = DryingRackData::default();
    rack.slots[0] = RackSlot { species: Some(LogSpecies::Oak), seasoning_ticks: 0 };
    rack.slots[2] = RackSlot { species: Some(LogSpecies::Oak), seasoning_ticks: SEASON_TICKS / 2 };
    rack.slots[5] = RackSlot { species: Some(LogSpecies::Oak), seasoning_ticks: SEASON_TICKS };
    world.drying_racks.insert((3, 70, 4), rack);

    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 21, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load_world");

    assert_eq!(loaded_save.drying_racks.len(), 1);
    let saved = &loaded_save.drying_racks[0];
    assert_eq!((saved.x, saved.y, saved.z), (3, 70, 4));
    assert!(saved.data.slots[0].species.is_some());
    assert_eq!(saved.data.slots[0].seasoning_ticks, 0);
    assert_eq!(saved.data.slots[2].seasoning_ticks, SEASON_TICKS / 2);
    assert!(saved.data.slots[5].is_mature());
    assert!(saved.data.slots[1].is_empty());

    let restored = loaded.drying_racks.get(&(3, 70, 4)).expect("restored rack");
    assert!(restored.slots[5].is_mature());
    assert_eq!(restored.slots[2].seasoning_ticks, SEASON_TICKS / 2);

    scrub(name);
}

#[test]
fn campfire_dupe_regression_break_clears_block_entities() {
    // Regression: post-2026-05-18 fix for the block-entity leak +
    // duplication exploit. The break path must clear `block_entities`
    // at the broken cell so a freshly-placed campfire starts with a
    // default `CampfireData`, NOT inherit the previous occupant's
    // fuel + cooked-meat slots.
    //
    // Pre-fix behaviour: cook 4 meats → break the (unlit) campfire →
    // place a new campfire on the same cell → empty-handed right-click
    // yielded the previous 4 cooked meats again. Repeatable dupe.
    //
    // This test exercises the World-side invariants directly: after
    // the break, block_entities must NOT contain the position. The
    // game_loop break paths (creative + survival) all now call
    // `world.block_entities.remove` on the broken cell.
    use crate::campfire::{CampfireData, CookSlot};
    use crate::item::MaterialId;

    let mut world = World::new();
    world.set_block(5, 70, 5, crate::block::CAMPFIRE);
    let mut cf = CampfireData::default();
    cf.fuel_ticks = 1200;
    cf.slots[0] = CookSlot {
        item: Some(MaterialId::CookedBeef),
        progress_ticks: crate::campfire::COOK_TICKS_PER_ITEM,
    };
    world.insert_campfire((5, 70, 5), cf);

    // Simulate a break — the patched break path runs both of these:
    world.set_block(5, 70, 5, crate::block::AIR);
    world.remove_block_entity((5, 70, 5));

    // Place a new campfire at the same cell.
    world.set_block(5, 70, 5, crate::block::CAMPFIRE_UNLIT);

    // The new campfire MUST NOT inherit any state from the old one.
    // The lazy-create paths in game_loop will materialise a fresh
    // CampfireData::default() on first interaction; until then the
    // entry is simply absent.
    assert!(
        world.block_entities.get(&(5, 70, 5)).is_none(),
        "block_entities must be empty after break — dupe regression"
    );
}

#[test]
fn campfire_mine_drop_normalises_to_unlit() {
    // Regression: breaking a lit campfire used to drop a CAMPFIRE
    // (lit) item via the default `new_block(other, 1)` arm. Placing
    // that item showed visible fire for one tick until the
    // no-fuel transition demoted it. Normalised to always drop
    // CAMPFIRE_UNLIT so the inventory icon is honest.
    let reg = crate::block::BlockRegistry::new();
    let drop_lit = reg.mine_drop(crate::block::CAMPFIRE);
    let drop_unlit = reg.mine_drop(crate::block::CAMPFIRE_UNLIT);
    match drop_lit.item {
        crate::item::Item::Block(id) => assert_eq!(id, crate::block::CAMPFIRE_UNLIT),
        _ => panic!("lit campfire must drop unlit block"),
    }
    match drop_unlit.item {
        crate::item::Item::Block(id) => assert_eq!(id, crate::block::CAMPFIRE_UNLIT),
        _ => panic!("unlit campfire must drop unlit block"),
    }
}

#[test]
fn legacy_save_without_campfires_loads_empty_block_entities() {
    // Bincode-positional plus #[serde(default)] means saves that
    // predate Wave 27 deserialise with campfires = [], and the loader
    // puts nothing in block_entities. Regression guard.
    let name = "__test_pre_campfire_save__";
    scrub(name);

    let world = World::new();
    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 1, &[], &[], None, None).expect("save");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load");

    assert!(loaded_save.campfires.is_empty());
    assert!(loaded.block_entities.is_empty());

    scrub(name);
}

#[test]
fn join_p3_then_p4_increases_slot_count() {
    // Data-model smoke test: the engine's player Vec + layout solver must
    // both accept up to 4 local players. (The actual press-A trigger is
    // unit-tested in `local_join::tests`.)
    let mut players: Vec<PlayerSlot> = vec![make_slot(
        0,
        Vec3::new(0.0, 80.0, 0.0),
        0.0,
        0.0,
        20.0,
    )];
    assert_eq!(crate::screen::compute_screen_layout(players.len(), 1920, 1080).len(), 1);

    players.push(make_slot(1, Vec3::new(3.0, 80.0, 0.0), 0.0, 0.0, 20.0));
    players.push(make_slot(2, Vec3::new(6.0, 80.0, 0.0), 0.0, 0.0, 20.0));
    assert_eq!(players.len(), 3);
    assert_eq!(crate::screen::compute_screen_layout(players.len(), 1920, 1080).len(), 3);

    players.push(make_slot(3, Vec3::new(9.0, 80.0, 0.0), 0.0, 0.0, 20.0));
    assert_eq!(players.len(), 4);
    assert_eq!(crate::screen::compute_screen_layout(players.len(), 1920, 1080).len(), 4);
}

#[test]
fn four_player_save_round_trip() {
    // Couch-co-op happy path: a 4-player world must round-trip through
    // save+load with all four players' positions, health, hotbar, and
    // inventory intact. `chunk_stream::initial_load` already loops
    // `while self.players.len() < player_saves.len()` so this is mostly
    // a verification test — but Phase 5 needs an automated guard so
    // future save-format changes don't silently drop P3/P4.
    let name = "__test_save_four_players__";
    scrub(name);

    let world = World::new();
    let p1 = make_slot(0, Vec3::new(100.0, 80.0, 50.0), 0.0, 0.0, 20.0);
    let p2 = make_slot(1, Vec3::new(103.0, 80.0, 50.0), 0.5, 0.1, 16.0);
    let p3 = make_slot(2, Vec3::new(106.0, 80.0, 50.0), -0.3, -0.2, 12.0);
    let p4 = make_slot(3, Vec3::new(109.0, 80.0, 50.0), 1.2, 0.05, 8.0);

    save::save_world(name, &world, &[p1, p2, p3, p4], 1234, &[], &[], None, None).expect("save_world");

    let mut loaded_world = World::new();
    let (save, _chunks) = save::load_world(name, &mut loaded_world).expect("load_world");

    assert_eq!(save.players.len(), 4, "all four players must round-trip");
    let expected_xs = [100.0, 103.0, 106.0, 109.0];
    let expected_hps = [20.0, 16.0, 12.0, 8.0];
    for (i, p) in save.players.iter().enumerate() {
        assert_eq!(p.x, expected_xs[i], "player {} x", i);
        assert_eq!(p.y, 80.0, "player {} y", i);
        assert_eq!(p.z, 50.0, "player {} z", i);
        assert_eq!(p.health, expected_hps[i], "player {} health", i);
        assert_eq!(p.hotbar_slot, 3, "player {} hotbar_slot", i);
        match &p.inventory[0] {
            SavedSlot::Block { block_id, count } => {
                assert_eq!(*block_id, STONE);
                assert_eq!(*count, 42);
            }
            _ => panic!("player {} slot 0 not a block", i),
        }
    }

    // Sanity-check the layout solver agrees that a 4-player save uses the
    // 2x2 quad layout (4 screens, no fallback).
    let screens = crate::screen::compute_screen_layout(save.players.len(), 1920, 1080);
    assert_eq!(screens.len(), 4);

    scrub(name);
}

#[test]
fn joining_a_fifth_player_is_a_no_op() {
    // The join helper short-circuits at the cap. Even if a press-table
    // claims every gamepad is connected and pressing A, a 5th seat must
    // not be granted.
    use crate::local_join::try_join_next_player;
    let always_pressed = |_idx: usize| Some((true, true));
    let decision = try_join_next_player(4, None, always_pressed, Vec3::ZERO);
    assert!(decision.is_none(), "5th player must not be admitted");

    // And the layout solver agrees — 5 falls back to a single viewport
    // (one player rendered, the others dropped) rather than crashing.
    let screens = crate::screen::compute_screen_layout(5, 1920, 1080);
    assert_eq!(screens.len(), 1);
}

#[test]
fn game_server_initial_load_restores_two_players() {
    // End-to-end check at the server authority: save a 2-player world
    // from the client side (PlayerSlots), then spin up a GameServer
    // with num_players=2 and let its initial_load() populate the
    // ServerPlayer positions/inventories from disk.
    let name = "__test_server_initial_load__";
    scrub(name);

    let world = World::new();
    let p1 = make_slot(0, Vec3::new(100.0, 81.0, 200.0), 0.0, 0.0, 20.0);
    let p2 = make_slot(1, Vec3::new(-50.0, 68.0, 11.0), 0.0, 0.0, 9.0);
    save::save_world(name, &world, &[p1, p2], 42, &[], &[], None, None).expect("save_world");

    let mut server = GameServer::new(2, name.to_string(), 42);
    server.initial_load().expect("initial load");

    assert_eq!(server.players.len(), 2);
    assert_eq!(server.players[0].player.pos, Vec3::new(100.0, 81.0, 200.0));
    assert_eq!(server.players[0].combat.health, 20.0);
    assert_eq!(server.players[0].hotbar_slot, 3);
    assert_eq!(server.players[1].player.pos, Vec3::new(-50.0, 68.0, 11.0));
    assert_eq!(server.players[1].combat.health, 9.0);

    // Inventory round-trip check: slot 0 should still hold 42 STONE for
    // both players after the server-side restore path.
    for p in &server.players {
        match p.inventory.slot(0).map(|s| &s.item) {
            Some(crate::item::Item::Block(id)) => assert_eq!(*id, STONE),
            _ => panic!("slot 0 not a stone block"),
        }
    }

    scrub(name);
}

#[test]
fn chest_save_load_preserves_27_slots() {
    // HP-2 — Chest block-entity state survives save+load. Verifies
    // (a) every slot index is preserved, (b) ItemStack contents
    // round-trip via bincode, (c) empty slots stay empty.
    use crate::chest::{ChestData, CHEST_SLOTS};
    use crate::item::MaterialId;

    let name = "__test_chest_round_trip__";
    scrub(name);

    let mut world = World::new();
    world.set_block(2, 70, 3, crate::block::CHEST);
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Bread, 5));
    chest.slots[13] = Some(ItemStack::new_block(crate::block::STONE, 17));
    chest.slots[26] = Some(ItemStack::new_material(MaterialId::IronIngot, 1));
    world.insert_chest((2, 70, 3), chest);

    let p1 = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 13, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    let (loaded_save, _) = save::load_world(name, &mut loaded).expect("load_world");

    assert_eq!(loaded_save.chests.len(), 1, "one chest saved");
    let saved = &loaded_save.chests[0];
    assert_eq!((saved.x, saved.y, saved.z), (2, 70, 3));
    assert_eq!(saved.data.slots.len(), CHEST_SLOTS);

    let restored = loaded.chest_at((2, 70, 3)).expect("chest restored");
    assert_eq!(restored.slots.len(), CHEST_SLOTS);
    assert_eq!(restored.slots[0].as_ref().unwrap().count, 5);
    match &restored.slots[0].as_ref().unwrap().item {
        crate::item::Item::Material(MaterialId::Bread) => {}
        other => panic!("bread expected at 0, got {other:?}"),
    }
    assert_eq!(restored.slots[13].as_ref().unwrap().count, 17);
    assert!(restored.slots[10].is_none(), "untouched slot stays empty");
    assert_eq!(restored.slots[26].as_ref().unwrap().count, 1);

    scrub(name);
}

#[test]
fn chest_break_drops_all_contents_via_cleanup() {
    // HP-2 — break drops contents. Driven through `cleanup_chest`
    // (the game_loop break path's bridge to spawn ItemEntities).
    use crate::chest::{cleanup_chest, ChestData};
    use crate::item::MaterialId;

    let mut world = World::new();
    world.set_block(7, 64, 7, crate::block::CHEST);
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Bread, 3));
    chest.slots[5] = Some(ItemStack::new_material(MaterialId::IronIngot, 2));
    chest.slots[10] = Some(ItemStack::new_block(crate::block::STONE, 16));
    world.insert_chest((7, 64, 7), chest);

    let spill = cleanup_chest(&mut world, 7, 64, 7);
    assert_eq!(spill.len(), 3, "three non-empty slots → three spill stacks");
    let total: u32 = spill.iter().map(|s| s.count as u32).sum();
    assert_eq!(total, 3 + 2 + 16);
    assert!(world.chest_at((7, 64, 7)).is_none(), "block-entity removed");
}

#[test]
fn flower_survives_save_load_as_a_plain_plant() {
    // A flower's block id round-trips through save/load (it's a normal block; the
    // micro_registry is NOT persisted). The wild flowers were micro-models from
    // June to December 2026 and are plain cross plants again: a world saved with
    // one loads and draws it as a plant billboard, with no model registered.
    let name = "__test_flower_micro_roundtrip__";
    scrub(name);
    let registry = crate::block::BlockRegistry::new();

    let mut world = World::new();
    world.set_block(2, 64, 2, crate::block::CORNFLOWER);
    let p = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p], 42, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    save::load_world(name, &mut loaded).expect("load_world");
    assert_eq!(
        loaded.get_block(2, 64, 2),
        crate::block::CORNFLOWER,
        "flower block id must survive save/load"
    );

    // Reload registers the built-in micro-models, exactly as client world init does.
    loaded.load_bundled_micro_models(&registry);
    // (2,64,2) lives in chunk (0,4,0).
    let meshes = crate::mesh::build_chunk_meshes(0, 4, 0, &loaded, &registry);
    assert!(meshes.micro_instances.is_empty(), "the reloaded flower is no micro-model");
    assert_eq!(meshes.plants.len(), 1, "the reloaded flower draws as one plant");
    assert_eq!(meshes.plants[0].tex_layer, crate::block::TEX_CORNFLOWER);
    scrub(name);
}

/// The genuine footerless 32-field shape ends at bounty_last_refresh_tick,
/// before all three face tables. Encode the actual appended fields rather
/// than guessing their size; nested fixed tuples add no bincode length prefix.
fn pre_overlay_world_save_bytes(full: &WorldSave) -> Vec<u8> {
    assert_eq!(crate::save_format::WORLD_SAVE_FIELD_COUNT, 72, "re-find the appended suffix if another world field is added");
    assert!(full.face_overlays.is_empty() && full.face_blueprints.is_empty() && full.face_blueprint_blanks.is_empty());
    assert!(full.local_personal.is_none() && full.quest_world.is_none() && full.authority_clock.is_none() && full.block_authors.is_none() && full.region_use.is_none() && full.plan_builds.is_none() && full.plot_succession.is_none() && full.site_boards.is_none() && full.weather_clear_until.is_none() && full.player_offhands.is_none() && full.places.is_none() && full.plan_keep.is_none() && full.plan_makers.is_none() && full.plan_marks.is_none() && full.works.is_none() && full.sign_writers.is_empty() && full.library_shelves.is_none() && full.crop_clocks.is_empty());
    let suffix = bincode::serialize(&(
        (&full.face_overlays, &full.face_blueprints, &full.face_blueprint_blanks, &full.workshop, &full.carts, &full.graves, &full.waypoints, &full.block_meta),
        (&full.power_devices, &full.signs, &full.item_frames, &full.locked_slots, &full.hostile_acts, &full.rigs, &full.exhibits, &full.composters),
        (&full.saved_mobs, &full.satoshi, &full.dispensers, &full.rig_clips, &full.local_personal, &full.quest_world, &full.worldgen_version, &full.authority_clock, &full.block_authors, &full.region_use, &full.plan_builds, &full.plot_succession, &full.site_boards, &full.weather_clear_until, &full.player_offhands, &full.places),
        (&full.plan_keep, &full.plan_makers, &full.plan_marks, &full.gates, &full.works, &full.sign_writers, &full.library_shelves, &full.crop_clocks),
    )).expect("encode the actual appended suffix");
    let mut bytes = bincode::serialize(full).expect("serialize WorldSave");
    assert!(bytes.ends_with(&suffix), "the retained old fields must precede the exact appended suffix");
    bytes.truncate(bytes.len() - suffix.len());
    assert!(bytes.ends_with(&full.bounty_last_refresh_tick.to_le_bytes()), "the actual old body ends at its last historical field");
    let (decoded, partial) = save::read_world_save_reporting(&bytes).expect("the genuine pre-overlay body loads");
    assert!(!partial, "the fixture ends at a clean historical boundary");
    assert_eq!(decoded.bounty_last_refresh_tick, full.bounty_last_refresh_tick);
    assert_eq!(decoded.chests.len(), full.chests.len());
    assert!(decoded.face_overlays.is_empty() && decoded.face_blueprints.is_empty() && decoded.face_blueprint_blanks.is_empty());
    assert!(decoded.local_personal.is_none() && decoded.quest_world.is_none());
    bytes
}

#[test]
fn load_world_recovers_block_entities_from_pre_overlay_save() {
    // Goal 3 / Task 1 — backward-compatible old-save load. A save written by an
    // OLDER engine (before `face_overlays` #33 was appended) is a byte-prefix of
    // the current WorldSave: it ends after `bounty_last_refresh_tick`. bincode is
    // positional + non-self-describing, so the current engine hits EOF on the
    // missing trailing field; the old all-or-nothing decode then fell through to
    // `LegacyWorldSave`, whose `upgrade()` hard-codes every block-entity Vec empty
    // — silently dropping chests (+ their items), plots, tip-jar escrow, etc. The
    // tolerant decode must instead recover everything the older save DID contain.
    use crate::chest::ChestData;
    use crate::item::MaterialId;

    let name = "__test_pre_overlay_block_entity_recovery__";
    scrub(name);

    // Build the real positional layout, then retain only the known fields
    // before all three face tables; no current footer is added to old data.
    let mut full: WorldSave = serde_json::from_str(
        r#"{ "seed": 7, "player_x": 1.0, "player_y": 64.0, "player_z": 1.0,
             "player_health": 20.0, "hotbar_slot": 0, "inventory": [] }"#,
    )
    .expect("build minimal WorldSave via serde defaults");
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Bread, 5));
    full.chests = vec![save::SavedChest {
        x: 2,
        y: 70,
        z: 3,
        data: chest,
    }];
    full.bounty_last_refresh_tick = 123;
    assert!(full.face_overlays.is_empty(), "precondition: no overlays");
    assert!(full.face_blueprints.is_empty(), "precondition: no blueprints");
    assert!(full.face_blueprint_blanks.is_empty(), "precondition: no blank papers");

    let bytes = pre_overlay_world_save_bytes(&full);

    // Write the crafted older bytes to the real save path; load via the real path.
    let dir = save::world_dir(name);
    std::fs::create_dir_all(&dir).expect("create world dir");
    std::fs::write(dir.join("world.dat"), &bytes).expect("write world.dat");

    let mut world = World::new();
    let (loaded, _chunks) = save::load_world(name, &mut world).expect("load_world");

    // The chest must survive — NOT be dropped by an EOF->LegacyWorldSave fallback
    // (legacy `upgrade()` hard-codes `chests = Vec::new()`).
    assert_eq!(
        loaded.chests.len(),
        1,
        "chest dropped — older save fell through to the lossy LegacyWorldSave path"
    );
    assert_eq!(
        (loaded.chests[0].x, loaded.chests[0].y, loaded.chests[0].z),
        (2, 70, 3)
    );
    let rehydrated = world
        .chest_at((2, 70, 3))
        .expect("chest not rehydrated into the world");
    assert_eq!(rehydrated.slots[0].as_ref().unwrap().count, 5);
    // The missing trailing fields default cleanly to empty — no error.
    assert!(loaded.face_overlays.is_empty());
    assert!(loaded.face_blueprints.is_empty());
    assert!(loaded.face_blueprint_blanks.is_empty());
    assert!(loaded.carts.is_empty());
    assert_eq!(loaded.bounty_last_refresh_tick, 123);
    assert!(loaded.local_personal.is_none());

    scrub(name);
}

#[test]
fn satoshi_state_round_trips_through_save() {
    // Satoshi's per-world progress + house origin must survive save/load. The
    // villager entity is re-derived on load; only this state persists.
    let mut full: WorldSave = serde_json::from_str(
        r#"{ "seed": 7, "player_x": 1.0, "player_y": 64.0, "player_z": 1.0,
             "player_health": 20.0, "hotbar_slot": 0, "inventory": [] }"#,
    )
    .expect("build minimal WorldSave");
    assert_eq!(
        full.satoshi,
        crate::satoshi::SatoshiState::default(),
        "a pre-Satoshi save defaults the field cleanly (serde default)"
    );
    full.satoshi = crate::satoshi::SatoshiState {
        home: Some([4, 65, 3]),
        has_greeted: true,
        has_gifted: true,
        schematic_gifted: true,
        waved_off: true,
        last_initiated_tick: 1234,
        enabled: true,
        no_site: None,
    };
    let bytes = bincode::serialize(&full).expect("serialize");
    let loaded = save::read_world_save(&bytes).expect("decode via the real tolerant path");
    assert_eq!(
        loaded.satoshi, full.satoshi,
        "Satoshi state survives the save round-trip intact"
    );
    assert_eq!(loaded.satoshi.home, Some([4, 65, 3]));
    assert!(loaded.satoshi.has_gifted && loaded.satoshi.schematic_gifted);
}

#[test]
fn load_autosave_recovers_block_entities_from_pre_overlay_save() {
    // Goal 3 / Task 1 — the tolerant decode (read_world_save) is wired into
    // load_autosave too, not only load_world. This independently locks that wiring: a
    // pre-overlay AUTOSAVE blob must recover its chest, not EOF->legacy-drop it. (A
    // full-format autosave — as the rehydration test uses — would NOT catch a
    // regression of this wiring, since full bytes decode under either decode path.)
    use crate::chest::ChestData;
    use crate::item::MaterialId;

    let name = "__test_pre_overlay_autosave_recovery__";
    scrub(name);

    // Same crafted pre-2026-06-03 byte stream as the load_world recovery test, written
    // to the autosave dir instead of the manual-save dir.
    let mut full: WorldSave = serde_json::from_str(
        r#"{ "seed": 7, "player_x": 1.0, "player_y": 64.0, "player_z": 1.0,
             "player_health": 20.0, "hotbar_slot": 0, "inventory": [] }"#,
    )
    .expect("build minimal WorldSave");
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Bread, 5));
    full.chests = vec![save::SavedChest {
        x: 2,
        y: 70,
        z: 3,
        data: chest,
    }];
    full.bounty_last_refresh_tick = 123;
    let bytes = pre_overlay_world_save_bytes(&full);

    let dir = save::world_dir(name).join("autosave");
    std::fs::create_dir_all(&dir).expect("create autosave dir");
    std::fs::write(dir.join("world.dat"), &bytes).expect("write autosave world.dat");

    let mut world = World::new();
    let (loaded, _chunks) = save::load_autosave(name, &mut world).expect("load_autosave");

    assert_eq!(
        loaded.chests.len(),
        1,
        "chest dropped on autosave tolerant decode — load_autosave not recovering older saves"
    );
    assert!(
        world.chest_at((2, 70, 3)).is_some(),
        "chest not rehydrated into the world via load_autosave"
    );
    assert_eq!(world.chest_at((2, 70, 3)).unwrap().slots[0].as_ref().unwrap().count, 5);
    assert_eq!(loaded.bounty_last_refresh_tick, 123);
    assert!(loaded.face_overlays.is_empty() && loaded.face_blueprints.is_empty() && loaded.face_blueprint_blanks.is_empty());
    assert!(loaded.local_personal.is_none());

    scrub(name);
}

#[test]
fn legacy_multiplayer_save_with_empty_primary_inventory_falls_back_not_dropped() {
    // Goal 3 / Task 1 regression — found by the adversarial review of this branch.
    // A genuine pre-item-persistence (legacy) save with an EMPTY primary inventory +
    // a second player in the legacy `players` Vec must route to the LegacyWorldSave
    // fallback and preserve that player — NOT be silently decoded as a modern save
    // with players=[]. The first tolerant-decode version regressed this: the empty
    // primary inventory let the strict prefix read cleanly, then the misaligned legacy
    // `players` bytes hit a mid-field EOF that read_tail blanket-swallowed -> the whole
    // decode returned Ok with players dropped, never reaching the legacy fallback.
    use crate::block::STONE;

    // Test-local Serialize mirrors of the legacy wire shapes (the production legacy
    // structs are Deserialize-only). Field order/types MUST match save.rs:380-409.
    #[derive(serde::Serialize)]
    struct LegacySlotWire {
        block_id: u16,
        count: u8,
    }
    #[derive(serde::Serialize)]
    struct LegacyPlayerWire {
        x: f32,
        y: f32,
        z: f32,
        yaw: f32,
        pitch: f32,
        health: f32,
        hotbar_slot: usize,
        inventory: Vec<LegacySlotWire>,
    }
    #[derive(serde::Serialize)]
    struct LegacyWorldWire {
        seed: u32,
        player_x: f32,
        player_y: f32,
        player_z: f32,
        player_health: f32,
        hotbar_slot: usize,
        inventory: Vec<LegacySlotWire>,
        players: Vec<LegacyPlayerWire>,
    }

    let name = "__test_legacy_multiplayer_empty_primary_inv__";
    scrub(name);

    let legacy = LegacyWorldWire {
        seed: 11,
        player_x: 1.0,
        player_y: 64.0,
        player_z: 2.0,
        player_health: 20.0,
        hotbar_slot: 0,
        inventory: vec![], // EMPTY primary inventory — the aliasing trigger.
        players: vec![LegacyPlayerWire {
            x: 9.0,
            y: 65.0,
            z: 9.0,
            yaw: 0.5,
            pitch: -0.1,
            health: 14.0,
            hotbar_slot: 2,
            inventory: vec![LegacySlotWire {
                block_id: STONE,
                count: 4,
            }],
        }],
    };
    let bytes = bincode::serialize(&legacy).expect("serialize legacy stream");

    let dir = save::world_dir(name);
    std::fs::create_dir_all(&dir).expect("create world dir");
    std::fs::write(dir.join("world.dat"), &bytes).expect("write world.dat");

    let mut world = World::new();
    let (loaded, _chunks) = save::load_world(name, &mut world).expect("load_world");

    // The second player must survive via LegacyWorldSave::upgrade(), not be dropped.
    assert_eq!(
        loaded.players.len(),
        1,
        "legacy second player dropped — tolerant decode swallowed the misaligned EOF \
         instead of falling back to LegacyWorldSave"
    );
    assert_eq!(loaded.players[0].x, 9.0);
    assert_eq!(loaded.players[0].health, 14.0);
    assert_eq!(
        loaded.players[0].inventory.len(),
        1,
        "legacy player's inventory dropped"
    );

    scrub(name);
}

#[test]
fn autosave_rehydrates_overlay_chest_and_plot_into_world() {
    // Goal 3 / Task 2 — crash-recovery integrity. `load_autosave` previously
    // restored ONLY chunks, silently dropping every block-entity + overlay that
    // `autosave_world` had already written to disk. The shared
    // `apply_world_save_state` helper makes `load_autosave` rehydrate the world the
    // same way `load_world` does. Assert against the WORLD (not the returned
    // `WorldSave`): the bytes always round-tripped: the bug was that they were never
    // applied to the `&mut World`.
    use crate::chest::ChestData;
    use crate::item::MaterialId;
    use crate::plot::{PlotData, PlotOwner};
    use crate::world::FaceAttachment;

    let name = "__test_autosave_rehydrate_overlay_chest_plot__";
    scrub(name);

    let mut world = World::new();

    // A chest holding a known item.
    world.set_block(2, 70, 3, crate::block::CHEST);
    let mut chest = ChestData::new();
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Bread, 5));
    world.insert_chest((2, 70, 3), chest);

    // A plot owned by local player 0.
    world
        .plots
        .push(PlotData::from_marker(PlotOwner::LocalPlayer(0), 10, 64, -5));

    // A face-overlay (wallpaper) on face 0 of a block.
    world.set_face_attachment(
        (1, 2, 3),
        0,
        FaceAttachment::Wallpaper(crate::block::WALLPAPER_RED),
    );

    let p = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::autosave_world(name, &world, &[p], 42, &[], &[], None, None).expect("autosave_world");

    // Crash-recovery load. After the fix, the world is rehydrated — not just chunks.
    let mut loaded = World::new();
    save::load_autosave(name, &mut loaded).expect("load_autosave");

    let restored_chest = loaded
        .chest_at((2, 70, 3))
        .expect("chest dropped on autosave crash-recovery");
    assert_eq!(
        restored_chest.slots[0].as_ref().unwrap().count,
        5,
        "chest contents lost on autosave crash-recovery"
    );
    assert_eq!(loaded.plots.len(), 1, "plot dropped on autosave crash-recovery");
    assert!(
        matches!(loaded.plots[0].owner, PlotOwner::LocalPlayer(0)),
        "plot owner wrong after autosave crash-recovery"
    );
    assert!(
        matches!(loaded.face_attachment_at((1, 2, 3), 0), Some(FaceAttachment::Wallpaper(b)) if *b == crate::block::WALLPAPER_RED),
        "face overlay dropped on autosave crash-recovery"
    );

    scrub(name);
}

#[test]
fn raid_kills_leaderboard_survives_save_load() {
    // Goal 3 review follow-up — `raid_kills` was written on every save but restored
    // on NO load path (apply_world_save_state dropped it), so the per-(village,player)
    // raid-defender leaderboard reset to empty on every reload. It is now restored via
    // the shared helper (one fix repairs load_world + load_autosave + WASM at once).
    // VillageId = (i32, i32), PlayerKey = usize.
    let name = "__test_raid_kills_round_trip__";
    scrub(name);

    let mut world = World::new();
    world.raid_kills.insert(((3, 4), 0usize), 7u32);
    world.raid_kills.insert(((3, 4), 1usize), 2u32);
    world.raid_kills.insert(((-5, 9), 0usize), 11u32);

    let p = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p], 42, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    save::load_world(name, &mut loaded).expect("load_world");

    assert_eq!(loaded.raid_kills.len(), 3, "raid_kills dropped on load");
    assert_eq!(
        loaded.raid_kills.get(&((3, 4), 0)),
        Some(&7),
        "raid-kill total dropped on load"
    );
    assert_eq!(loaded.raid_kills.get(&((3, 4), 1)), Some(&2));
    assert_eq!(loaded.raid_kills.get(&((-5, 9), 0)), Some(&11));

    scrub(name);
}

#[test]
fn world_meta_world_override_round_trips_and_old_meta_loads_clean() {
    use crate::save::WorldMeta;
    // New field round-trips through the JSON encode/decode.
    let mut meta = WorldMeta::new("Test");
    meta.world_override = Some(vec![2, 7, 7, 7]); // a stand-in OverrideSet blob
    let json = serde_json::to_string(&meta).unwrap();
    let back: WorldMeta = serde_json::from_str(&json).unwrap();
    assert_eq!(back.world_override, Some(vec![2, 7, 7, 7]));

    // An OLD meta JSON (no world_override key) loads clean via #[serde(default)].
    let old = r#"{"display_name":"Old","description":"","game_mode":"survival","created_at":"","icon":null}"#;
    let loaded: WorldMeta = serde_json::from_str(old).unwrap();
    assert_eq!(loaded.world_override, None, "absent field defaults to None");
}

#[test]
fn cart_mid_line_survives_save_load_round_trip() {
    // Rail freight Phase 1 (Task 1.6) — a cart caught MID-LINE (non-trivial
    // state: a specific cell, a came_from history, progress between 0 and 1, a
    // live speed, and freight in its cargo) must round-trip through the real
    // production serialize (`save::save_world`) + tolerant decode
    // (`load_world` → `read_world_save`) with every CartData field intact.
    //
    // Carts are ECS entities, so the save snapshots them from a `hecs::World`
    // (via `carts_to_saved`) and the load re-spawns them with `spawn_cart_from`.
    // This test drives that exact path: build the `Vec<SavedCart>` from an ECS,
    // save, load, then re-spawn into a fresh ECS and assert the restored cart.
    use crate::cart::{self, CartData};
    use crate::chest::ChestData;
    use crate::item::MaterialId;

    let name = "__test_cart_mid_line_round_trip__";
    scrub(name);

    // Source ECS with a single cart frozen mid-cell, carrying freight.
    let mut src_ecs = hecs::World::new();
    let mut cargo = ChestData::new();
    cargo.slots[2] = Some(ItemStack::new_material(MaterialId::IronIngot, 6));
    cargo.slots[9] = Some(ItemStack::new_material(MaterialId::Bread, 3));
    let original = CartData {
        cell: (5, 64, 8),
        came_from: Some((4, 64, 8)),
        progress: 0.42,
        speed: cart::CART_SPEED,
        facing: 1.0,
        cargo,
        // CA1 — a non-default (Diamond) hull so this end-to-end disk round-trip
        // also proves the appended armour tier survives save → load → restore.
        hull: cart::Hull::Diamond,
        // CA4 — transient breach accumulator (`#[serde(skip)]`); not persisted,
        // restores to 0.0 regardless. Fresh cart has none.
        breach: 0.0,
        // Tier 3 S12a (D11) — the run-up count is ephemeral too.
        run_up: 0,
        was_ridden: false,
    };
    src_ecs.spawn((
        crate::entity::Position(cart::cell_centre(original.cell)),
        cart::CartEntity,
        original.clone(),
    ));

    // Snapshot exactly as every production save site does, then save+load via
    // the real disk path.
    let carts = save::carts_to_saved(&src_ecs);
    assert_eq!(carts.len(), 1, "one cart snapshotted from the source ECS");

    let world = World::new();
    let p = make_slot(0, Vec3::new(0.0, 80.0, 0.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p], 42, &carts, &[], None, None).expect("save_world");

    let mut loaded_world = World::new();
    let (loaded, _chunks) = save::load_world(name, &mut loaded_world).expect("load_world");

    // The cart survived the WorldSave round-trip.
    assert_eq!(loaded.carts.len(), 1, "cart dropped on save/load");

    // Restore it into a fresh ECS exactly as the load path does, then read it
    // back from that ECS (proving spawn_cart_from + the components round-trip).
    let mut dst_ecs = hecs::World::new();
    for s in &loaded.carts {
        cart::spawn_cart_from(&mut dst_ecs, s.data.clone());
    }
    let restored: CartData = dst_ecs
        .query::<&CartData>()
        .iter()
        .map(|(_, d)| d.clone())
        .next()
        .expect("restored cart present in the destination ECS");

    // Every load-bearing field survives.
    assert_eq!(restored.cell, original.cell, "cell must round-trip");
    assert_eq!(restored.came_from, original.came_from, "came_from must round-trip");
    assert!((restored.progress - original.progress).abs() < 1e-6, "progress must round-trip");
    assert!((restored.speed - original.speed).abs() < 1e-6, "speed must round-trip");
    assert!((restored.facing - original.facing).abs() < 1e-6, "facing must round-trip");
    // CA1 — the hull armour tier survives the disk round-trip.
    assert_eq!(restored.hull, original.hull, "hull tier must round-trip");
    // Cargo contents (count + which slots) survive.
    assert_eq!(restored.cargo.occupied(), 2, "both cargo stacks survive");
    assert_eq!(restored.cargo.slots[2].as_ref().unwrap().count, 6, "iron stack count");
    assert_eq!(restored.cargo.slots[9].as_ref().unwrap().count, 3, "bread stack count");

    // The re-spawned cart carries the marker + a Position anchor (so it renders
    // and so tick_carts will pick it up).
    let (_id, _) = dst_ecs.query::<&cart::CartEntity>().iter().next().expect("CartEntity marker");
    let pos = dst_ecs
        .query::<&crate::entity::Position>()
        .iter()
        .map(|(_, p)| p.0)
        .next()
        .expect("Position anchor present");
    assert_eq!(pos, cart::cell_centre(original.cell), "anchor seeded from the saved cell");

    scrub(name);
}

#[test]
fn cart_survives_full_game_server_save_load_and_keeps_rolling() {
    // Rail freight Phase 1 (Task 1.6) — end-to-end at the server authority: a cart
    // dispatched on real track is snapshotted by `GameServer::save()` from the
    // SAME ECS `tick_carts` advances, and a fresh `GameServer::initial_load()`
    // re-spawns it into ITS ECS — so the restored cart actually keeps rolling.
    // This is the regression that proves the save snapshots the ticked ECS and
    // the load restores into the ticked ECS (not two different ones).
    use crate::cart;
    use crate::rail;

    let name = "__test_cart_server_round_trip__";
    scrub(name);

    // First session: lay track, spawn + dispatch a cart, let it roll a few
    // cells (so it's mid-line with a real came_from + progress), then save.
    let saved_state = {
        let mut server = GameServer::new(1, name.to_string(), 42);
        for x in 0..6 {
            server.world.set_block(x, 64, 0, rail::TRACK);
        }
        let id = cart::spawn_cart(&mut server.ecs, (0, 64, 0));
        {
            let mut c = server.ecs.get::<&mut cart::CartData>(id).unwrap();
            c.speed = cart::CART_SPEED;
        }
        // Roll for a while — enough to leave the terminus and be mid-line.
        for _ in 0..30 {
            cart::tick_carts(&mut server.ecs, &mut server.world);
        }
        let mid: cart::CartData = (*server.ecs.get::<&cart::CartData>(id).unwrap()).clone();
        assert!(mid.cell.0 > 0, "cart left the start terminus before save");
        assert!(mid.speed > 0.0, "cart still rolling at save time");
        server.save();
        mid
    };

    // Second session: a brand-new server for the same world loads from disk and
    // must re-spawn the cart into its ECS at the saved state.
    let mut server2 = GameServer::new(1, name.to_string(), 42);
    server2.initial_load().expect("the saved world loads");

    let restored: cart::CartData = server2
        .ecs
        .query::<&cart::CartData>()
        .iter()
        .map(|(_, d)| d.clone())
        .next()
        .expect("cart not restored into the reloaded server's ECS");
    assert_eq!(restored.cell, saved_state.cell, "restored cart cell matches save");
    assert_eq!(restored.came_from, saved_state.came_from, "came_from matches");
    assert!((restored.progress - saved_state.progress).abs() < 1e-6, "progress matches");
    assert!((restored.speed - saved_state.speed).abs() < 1e-6, "speed matches");

    // The reloaded cart KEEPS ROLLING when the reloaded server ticks — the whole
    // point of persistence. The track was reloaded from disk too, so tick_carts
    // can read it.
    let before = restored.cell;
    // Generous tick budget: CART_SPEED ≈ 0.08 cells/tick, so reaching + parking
    // at the east terminus from mid-line takes well under 200 ticks. The point
    // is the reloaded cart MOVES under its own sim, then parks at the end.
    for _ in 0..200 {
        server2.tick(); // GameServer::tick() runs cart::tick_carts internally
    }
    let after: cart::CartData = server2
        .ecs
        .query::<&cart::CartData>()
        .iter()
        .map(|(_, d)| d.clone())
        .next()
        .expect("cart still present after ticking the reloaded server");
    assert_eq!(after.cell, (5, 64, 0), "reloaded cart rolled on to the east terminus");
    assert!(after.cell.0 >= before.0, "reloaded cart advanced (never went backwards)");
    assert_eq!(after.speed, 0.0, "parked at the terminus after rolling");

    scrub(name);
}

/// Spec 02 §7.5 — an edited column streamed out of range lives in the evicted
/// store and is still written by the next save; save → load keeps the edit.
/// (Pre-fix, `stream_chunks` dropped the column and the next save overwrote
/// its file with regenerated terrain once the player came back.)
#[test]
fn evicted_edited_column_is_saved_and_round_trips() {
    let name = "__test_evicted_column_save__";
    scrub(name);

    let bg = crate::biome::BiomeGenerator::new(11, crate::biome::Generator::V2);
    let mut world = World::new();
    world.generate_column(0, 0, &bg);
    world.generate_column(20, 0, &bg);
    // Edit a column far from the player, then stream it out.
    let (x, y, z) = (20 * 16 + 3, 50, 5);
    world.place_player_block(x, y, z, crate::block::GLASS);
    assert!(world.evict_column(20, 0), "edited column must be evicted, not dropped");
    assert!(!world.has_chunk(20, 3, 0));

    let p1 = make_slot(0, Vec3::new(8.0, 80.0, 8.0), 0.0, 0.0, 20.0);
    save::save_world(name, &world, &[p1], 11, &[], &[], None, None).expect("save_world");

    let mut loaded = World::new();
    save::load_world(name, &mut loaded).expect("load_world");
    assert_eq!(loaded.get_block(x, y, z), crate::block::GLASS, "edit survives save → load");
    assert!(loaded.is_placed(x, y, z));
    // Loaded chunks carry `persist`, so unloading them keeps them too.
    assert!(loaded.evict_column(20, 0));
    assert!(loaded.restore_column(20, 0));
    assert_eq!(loaded.get_block(x, y, z), crate::block::GLASS);

    scrub(name);
}

/// The 2026-12 security review, B3 and B4: a hand-made `world.dat` listing more player rows than a computer
/// seats, or more exhibits than a world keeps, is trimmed as it is read, on import and on every open, so the
/// world opens with at most 4 slots and the exhibit cap. A small archive: repeated rows compress well.
#[test]
fn a_world_listing_too_many_players_is_trimmed() {
    use crate::exhibit::{Exhibit, Presentation, MAX_EXHIBITS};
    let row = PlayerSaveData {
        x: 0.5, y: 80.0, z: 0.5, yaw: 0.0, pitch: 0.0, health: 20.0, hotbar_slot: 0, inventory: Vec::new(),
        spawn_pos: None, hunger: 20, reputation: vec![], tamed_pets: vec![], armour_slots: [None, None, None, None],
        kill_counter: vec![], bounties_claimed: vec![],
    };
    let exhibit = Exhibit {
        x: 0, y: 64, z: 0, presentation: Presentation::Wall, image_ref: "a.png".into(), width: 1.0, height: 1.0,
        yaw: 0.0, label: String::new(), link: None, sku: None, price: None,
    };
    for players in [5usize, 100_000] {
        let mut save = crate::world_archive::tests::minimal_world_save(1);
        save.players = vec![row.clone(); players];
        save.player_offhands = Some(vec![SavedSlot::Empty; players]);
        save.exhibits = vec![exhibit.clone(); MAX_EXHIBITS + 1];
        let blob = crate::world_archive::pack_world(&save::WorldMeta::new("crowded"), &save, &World::new(), &[])
            .expect("packs");
        let (_, back, _) = crate::world_archive::unpack_world_for_import(&blob, &mut World::new()).expect("imports");
        assert_eq!(back.players.len(), save::MAX_SAVED_PLAYERS, "{players} rows: at most the seats a computer has");
        assert_eq!(back.player_offhands.as_ref().map(Vec::len), Some(save::MAX_SAVED_PLAYERS));
        assert_eq!(back.exhibits.len(), MAX_EXHIBITS, "and at most the exhibit cap");
    }
}

/// The 2026-12 security review, E1 section 4: a construction anchor whose Plan the game could not have started
/// (255 a side, 100,000 cells: every tick would scan and sort them all) is dropped as a save is read, on import
/// and on every open; a sound anchor stays, and every shipped Plan is a sound anchor.
#[test]
fn an_anchor_whose_plan_is_not_sound_is_dropped_at_intake() {
    use crate::plan::{ConstructionAnchorData, PlanData};
    for plan in crate::plan_wash::shipped_plans() {
        assert!(crate::plan_wash::anchor_plan_is_sound(&plan, crate::plan_wash::blocks()), "{} builds", plan.name);
    }
    let anchor = |at: (i32, i32, i32), plan: PlanData| save::SavedConstructionAnchor {
        x: at.0, y: at.1, z: at.2,
        data: ConstructionAnchorData {
            plan, rotations: 0, anchor: at, placed_index: 0, locked_materials: vec![], is_creative_build: true,
            pace_divider: 1, pace_counter: 0, builder_credit: None,
        },
    };
    let sound = PlanData::debug_3x3_stone();
    let mut huge = sound.clone();
    (huge.width, huge.depth, huge.height) = (255, 255, 255);
    huge.cells = vec![sound.cells[0]; 100_000];
    let mut save = crate::world_archive::tests::minimal_world_save(1);
    save.construction_anchors = vec![anchor((0, 64, 0), sound), anchor((40, 64, 0), huge)];
    let blob = crate::world_archive::pack_world(&save::WorldMeta::new("sites"), &save, &World::new(), &[]).expect("packs");
    let (_, back, _) = crate::world_archive::unpack_world_for_import(&blob, &mut World::new()).expect("imports");
    assert_eq!(back.construction_anchors.len(), 1);
    assert_eq!(back.construction_anchors[0].x, 0, "the sound site stays");

    // Many sound sites: no more than `MAX_ANCHOR_CELLS` cells together are kept.
    let mut full = PlanData::debug_3x3_stone();
    (full.width, full.depth, full.height) = (32, 32, 32);
    full.cells = (0..32u8)
        .flat_map(|x| (0..32u8).flat_map(move |y| (0..32u8).map(move |z| (x, y, z))))
        .map(|(rx, ry, rz)| crate::plan::CapturedCell { rx, ry, rz, ..full.cells[0] })
        .collect();
    let mut many = crate::world_archive::tests::minimal_world_save(1);
    many.construction_anchors = (0..12).map(|i| anchor((i * 40, 64, 0), full.clone())).collect();
    save::cap_entry_rows(&mut many);
    assert_eq!(many.construction_anchors.len(), 12, "sound sites are kept as the save is read (an import keeps them)");
    let mut world = World::new();
    save::apply_world_save_state(&mut world, &many);
    assert_eq!(world.construction_anchors.len() * 32 * 32 * 32, save::MAX_ANCHOR_CELLS, "the first eight are restored");
}

/// The 2026-12 security review (F-L1, R2-L1): the restore counts only the sites it keeps, so a small site after
/// one past the bound is still restored; a site past it is set aside and its paid materials are put down at its
/// anchor on the first machine sweep, never lost; and every start refuses a build that would take the world's
/// sites past the bound, so the game never writes a site its restore sets aside.
#[test]
fn sites_past_the_bound_put_their_materials_down_and_no_start_passes_it() {
    use crate::item::ItemStack;
    use crate::plan::{ConstructionAnchorData, PlanData};
    let anchor = |at: (i32, i32, i32), plan: PlanData, lock: Vec<ItemStack>| save::SavedConstructionAnchor {
        x: at.0, y: at.1, z: at.2,
        data: ConstructionAnchorData {
            plan, rotations: 0, anchor: at, placed_index: 0, is_creative_build: lock.is_empty(), locked_materials: lock,
            pace_divider: 1, pace_counter: 0, builder_credit: None,
        },
    };
    let small = PlanData::debug_3x3_stone();
    let mut full = small.clone();
    (full.width, full.depth, full.height) = (32, 32, 32);
    full.cells = (0..32u8)
        .flat_map(|x| (0..32u8).flat_map(move |y| (0..32u8).map(move |z| (x, y, z))))
        .map(|(rx, ry, rz)| crate::plan::CapturedCell { rx, ry, rz, ..small.cells[0] })
        .collect();
    let paid = vec![ItemStack::new_block(crate::block::STONE, 64), ItemStack::new_block(crate::block::OAK_PLANKS, 9)];
    let mut save = crate::world_archive::tests::minimal_world_save(1);
    save.construction_anchors = (0..8).map(|i| anchor((i * 40, 64, 0), full.clone(), vec![])).collect();
    save.construction_anchors.push(anchor((400, 64, 0), full.clone(), paid.clone()));
    save.construction_anchors.push(anchor((440, 64, 0), small.clone(), vec![]));
    let mut world = World::new();
    save::apply_world_save_state(&mut world, &save);
    assert_eq!(world.construction_anchors.len(), 8, "no room for the small one either: eight full sites fill the bound");

    let mut save = crate::world_archive::tests::minimal_world_save(1);
    // Seven full sites and a small one leave room for another small one, not for a full one.
    save.construction_anchors = (0..7).map(|i| anchor((i * 40, 64, 0), full.clone(), vec![])).collect();
    save.construction_anchors.push(anchor((400, 64, 0), small.clone(), vec![]));
    save.construction_anchors.push(anchor((440, 64, 0), full.clone(), paid.clone()));
    save.construction_anchors.push(anchor((480, 64, 0), small.clone(), vec![]));
    let mut world = World::new();
    save::apply_world_save_state(&mut world, &save);
    assert!(world.construction_anchors.contains_key(&(480, 64, 0)), "a small site after the one set aside is kept");
    assert!(!world.construction_anchors.contains_key(&(440, 64, 0)));
    assert_eq!(world.site_spills, vec![((440, 64, 0), paid.clone())]);

    // The first sweep puts the set-aside site's materials down at its anchor, once.
    let mut ecs = hecs::World::new();
    crate::plan::drain_site_spills(&mut world, &mut ecs);
    let mut down: Vec<(crate::block::BlockId, u32)> = ecs
        .query::<&crate::entity::ItemEntity>()
        .iter()
        .filter_map(|(_, e)| match e.stack.item { crate::item::Item::Block(b) => Some((b, u32::from(e.stack.count))), _ => None })
        .collect();
    down.sort();
    let mut want = vec![(crate::block::STONE, 64), (crate::block::OAK_PLANKS, 9)];
    want.sort();
    assert_eq!(down, want, "the paid materials, at the anchor");
    assert!(world.site_spills.is_empty());
    crate::plan::drain_site_spills(&mut world, &mut ecs);
    assert_eq!(ecs.query::<&crate::entity::ItemEntity>().iter().count(), 2, "spilled once");

    // A start past the bound is refused, with nothing taken.
    let mut w = World::new();
    for i in 0..8 {
        w.construction_anchors.insert((i * 40, 64, 0), anchor((i * 40, 64, 0), full.clone(), vec![]).data);
    }
    for x in 0..4 {
        for z in 0..4 {
            w.set_block(x + 1000, 60, z, crate::block::DIRT);
        }
    }
    let reg = crate::block::BlockRegistry::new();
    let mut bag = crate::inventory::Inventory::new();
    let refused = crate::plan::start_build_for(
        &mut w, &reg, "creative", small.clone(), 0, (1000, 60, 0), &mut bag, &[(100, 100, 100)], crate::plan::PlacementRule::Flat,
    );
    assert_eq!(refused, Err(crate::plan::BuildStartError::SitesFull));
    assert_eq!(w.construction_anchors.len(), 8);
    assert_eq!(crate::plan::BuildStartError::SitesFull.keep_words(), Some(crate::plan::SITES_FULL));
    w.construction_anchors.remove(&(0, 64, 0));
    assert!(crate::plan::start_build_for(
        &mut w, &reg, "creative", small, 0, (1000, 60, 0), &mut bag, &[(100, 100, 100)], crate::plan::PlacementRule::Flat,
    )
    .is_ok(), "with room again it starts");
}

/// The 2026-12 security review: a `world.dat` of empty chest slots (one byte each in the file, a 24-byte slot
/// in memory, charged at the world budget's rate of two, so 48 bytes each) is refused once its decode passes the allocation budget, on open and on import, instead of
/// decoding to gigabytes. The budget is lowered on this thread so the test builds megabytes, not a gigabyte.
#[test]
fn a_world_of_empty_chest_slots_is_refused_within_the_decode_budget() {
    let chest = |slots: usize| save::SavedChest {
        x: 0, y: 64, z: 0,
        data: crate::chest::ChestData { slots: vec![None; slots], tier: crate::chest::ChestTier::Wood },
    };
    save::set_world_decode_resident_for_test(16 * 1024 * 1024);
    let mut ordinary = crate::world_archive::tests::minimal_world_save(1);
    ordinary.chests = vec![chest(27); 100];
    let bytes = crate::save_format::encode_world_save(&ordinary).unwrap();
    assert!(save::read_world_save(&bytes).is_ok(), "control: an ordinary world decodes within the budget");

    let mut flooded = crate::world_archive::tests::minimal_world_save(1);
    flooded.chests = vec![chest(600_000)];
    let bytes = crate::save_format::encode_world_save(&flooded).unwrap();
    assert!(bytes.len() < 1024 * 1024, "the file itself is small: {}", bytes.len());
    assert!(save::read_world_save(&bytes).is_err(), "past the budget, the decode stops");
    let blob = crate::world_archive::pack_world(&save::WorldMeta::new("flood"), &flooded, &World::new(), &[]).unwrap();
    let why = crate::world_archive::unpack_world_for_import(&blob, &mut World::new()).err().expect("the import refuses it");
    assert_eq!(why, crate::save_format::TOO_BIG_TO_OPEN, "too big, never \"damaged\"");
    save::set_world_decode_resident_for_test(save::WORLD_DECODE_RESIDENT);
}

/// The 2026-12 security review: a container with more slots than the game makes is cut to its size as the
/// save is read, so no live container carries a slot index past one byte into the window wire.
#[test]
fn a_container_with_more_slots_than_the_game_makes_is_cut() {
    let mut s = crate::world_archive::tests::minimal_world_save(1);
    s.chests = vec![save::SavedChest {
        x: 0, y: 64, z: 0,
        data: crate::chest::ChestData { slots: vec![None; 300], tier: crate::chest::ChestTier::Iron },
    }];
    s.dispensers = vec![save::SavedDispenser {
        x: 1, y: 64, z: 0,
        data: crate::dispenser::DispenserData {
            chest: crate::chest::ChestData { slots: vec![None; 50], tier: crate::chest::ChestTier::Wood },
            on: false,
        },
    }];
    s.graves = vec![save::SavedGrave {
        x: 2, y: 64, z: 0,
        data: crate::grave::GraveData { slots: vec![None; 400], created_tick: 0 },
    }];
    let back = save::read_world_save(&crate::save_format::encode_world_save(&s).unwrap()).unwrap();
    assert_eq!(back.chests[0].data.slots.len(), crate::chest::ChestTier::Iron.slots());
    assert_eq!(back.dispensers[0].data.chest.slots.len(), crate::dispenser::DISPENSER_SLOTS);
    assert_eq!(back.graves[0].data.slots.len(), crate::grave::GRAVE_SLOTS);
}

#[test]
fn generated_crop_clock_reloads_before_the_first_stage_change() {
    use crate::{block, growth};
    let _guard = save::WorldsRootGuard::new("generated-crop-clock");
    let mut world = World::new();
    let cell = (5, 70, -1);
    world.with_worldgen(|w| {
        w.set_block(5, 69, -1, block::TILLED_SOIL);
        w.set_block(5, 70, -1, block::WHEAT_STAGE_0);
    });
    world.set_sky_light_at(5, 70, -1, 15);
    for pass in 1..=4 {
        assert!(growth::advance_crops(&mut world, pass * growth::FARM_SCAN_TICKS, [cell]).is_empty());
    }
    let player = make_slot(0, Vec3::new(0.5, 70.0, 1.5), 0.0, 0.0, 20.0);
    save::save_world("generated", &world, &[player], 99, &[], &[], None, None).expect("save");
    let mut loaded = World::new();
    save::load_world("generated", &mut loaded).expect("reload");
    assert_eq!(loaded.get_block(5, 70, -1), block::WHEAT_STAGE_0);
    assert_eq!(loaded.crop_clocks[&cell], world.crop_clocks[&cell]);
}
