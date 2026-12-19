//! The machine trials (Trials audit P1-8) through the real game: each launched the way the gallery's
//! Play launches it, then played to the end with real right-clicks on the arena and the real machine
//! phase. Two shortcuts, named where they are used: a lever is flipped through `power::interact_device`
//! (the function the click calls) and the Bloomery's coal goes into its chest without the chest window.
//! The last test drives the machine facts on a standalone game and on a lending host (`--solo-hosted`):
//! both reach `apply_machine_batch` and the running trial.
use super::*;
use crate::block;
use crate::item::{Item, ItemStack, MaterialId};
use crate::local_routing::LocalRouting;
use crate::scenario::{ChallengeEvent, Objective, WorksMachine};
use glam::Vec3;

fn play_from_lobby(hg: &mut HeadlessGame, token: &str) {
    let def = crate::scenario::named_builtin_def(token).unwrap();
    hg.state.arena_spawn = None;
    hg.state.pending_menu_action =
        Some((crate::menu::MenuAction::PlayScenario { def: Box::new(def) }, web_time::Instant::now()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    loop {
        hg.state.update_and_render();
        if matches!(hg.state.mode, GameMode::Playing) && hg.state.pending_menu_action.is_none() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never reached Playing");
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while hg.state.arena_spawn.is_none() && hg.state.scenario.as_ref().is_none_or(|s| s.def().arena.is_some()) {
        hg.frames(5);
        assert!(std::time::Instant::now() < deadline, "the trial never started");
    }
    hg.frames(5);
    assert!(hg.state.world.has_flat_floor(), "{token} is on a flat world");
}

/// The cell `d` away from the arena's origin (the spawn cell it was laid round).
fn at(hg: &HeadlessGame, d: [i32; 3]) -> [i32; 3] {
    let o = hg.state.arena_spawn.or(Some(hg.state.players[0].player.pos)).unwrap();
    [o.x.floor() as i32 + d[0], o.y.floor() as i32 + d[1], o.z.floor() as i32 + d[2]]
}

fn block_at(hg: &HeadlessGame, c: [i32; 3]) -> block::BlockId {
    hg.state.world.get_block(c[0], c[1], c[2])
}

/// Stand seat 0 with its feet at the arena offset `d`, still.
fn stand(hg: &mut HeadlessGame, d: [i32; 3]) {
    let c = at(hg, d);
    let p = &mut hg.state.players[0].player;
    p.pos = Vec3::new(c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5);
    p.velocity = Vec3::ZERO;
}

fn select(hg: &mut HeadlessGame, id: block::BlockId) {
    let slot = (0..9)
        .find(|i| hg.state.players[0].inventory.hotbar_slot(*i).is_some_and(|s| s.item.as_block() == Some(id)))
        .unwrap_or_else(|| panic!("block {id} is on the hotbar"));
    hg.state.players[0].hotbar_slot = slot;
}

/// Right-click the top face of the block under `cell`, holding `id`: the real place arm puts it in `cell`.
fn place_on_top(hg: &mut HeadlessGame, id: block::BlockId, cell: [i32; 3]) {
    select(hg, id);
    let eye = hg.state.players[0].player.eye_pos();
    let target = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 - 0.05, cell[2] as f32 + 0.5);
    let d = (target - eye).normalize();
    let cam = &mut hg.state.players[0].camera;
    cam.yaw = (-d.x).atan2(-d.z);
    cam.pitch = d.y.asin();
    right_click(hg);
    hg.frames(2);
    assert_eq!(block_at(hg, cell), id, "the click set block {id} at {cell:?}");
}

/// Flip the lever at `cell` (the function its right-click calls).
fn flip(hg: &mut HeadlessGame, cell: [i32; 3]) {
    let now = hg.state.tick_counter;
    assert!(crate::power::interact_device(&mut hg.state.world, (cell[0], cell[1], cell[2]), now).is_some(), "a lever at {cell:?}");
}

fn ended(hg: &HeadlessGame) -> bool {
    hg.state.scenario.as_ref().is_some_and(|s| s.is_ended())
}

fn step(hg: &HeadlessGame) -> Option<usize> {
    hg.state.scenario.as_ref().and_then(|s| s.current_step())
}

/// Tick until the trial ends, at most `n` ticks. Returns the ticks it took.
fn tick_until_ended(hg: &mut HeadlessGame, n: u32) -> u32 {
    for i in 0..n {
        if ended(hg) {
            return i;
        }
        hg.ticks(1);
    }
    assert!(ended(hg), "the trial did not end in {n} ticks");
    n
}

fn chest_count(hg: &HeadlessGame, c: [i32; 3], want: impl Fn(&Item) -> bool) -> u32 {
    hg.state.world.chest_at((c[0], c[1], c[2])).map_or(0, |chest| {
        chest.slots.iter().flatten().filter(|s| want(&s.item)).map(|s| u32::from(s.count)).sum()
    })
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_mill_yard_plays_to_the_end() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-mill-yard-home");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "mill-yard");
    let saw = at(&hg, [3, 1, 0]);
    place_on_top(&mut hg, block::SAWMILL, saw);
    assert_eq!(step(&hg), Some(1), "placing the Sawmill is the first step");
    let lever = at(&hg, [3, 1, 1]);
    place_on_top(&mut hg, block::LEVER, lever);
    flip(&mut hg, lever);
    let took = tick_until_ended(&mut hg, 900);
    assert!(took >= 500, "the first beat comes about thirty seconds after the power: {took} ticks");
    let chest = at(&hg, [3, -1, 0]);
    let planks = chest_count(&hg, chest, |i| matches!(i, Item::Block(b) if *b == block::OAK_PLANKS));
    assert_eq!(planks, 16, "a four-log oak makes sixteen planks in the chest under the hopper");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_stone_mill_plays_to_the_end() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-stone-mill-home");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "stone-mill");
    let mill = at(&hg, [3, 0, 0]);
    place_on_top(&mut hg, block::STONE_MILL, mill);
    let chest = at(&hg, [3, 1, 0]);
    place_on_top(&mut hg, block::CHEST, chest);
    // Beside the mill on the near side, where the ray to the stone does not cross the mill.
    let lever = at(&hg, [3, 0, 1]);
    place_on_top(&mut hg, block::LEVER, lever);
    flip(&mut hg, lever);
    tick_until_ended(&mut hg, 600);
    let cobble = chest_count(&hg, at(&hg, [3, 1, 0]), |i| matches!(i, Item::Block(b) if *b == block::COBBLESTONE));
    assert_eq!(cobble, 3, "three cobblestones end it");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_the_bloomery_plays_to_the_end() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-bloomery-home");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "bloomery");
    stand(&mut hg, [3, 0, -1]);
    let mill = at(&hg, [3, 0, -4]);
    place_on_top(&mut hg, block::STONE_MILL, mill);
    stand(&mut hg, [0, 0, 0]);
    let bloom = at(&hg, [4, 1, 2]);
    place_on_top(&mut hg, block::BLOOMERY, bloom);
    // The Bloomery's top is above eye height from the ground: step up to reach it, as a player would.
    stand(&mut hg, [1, 2, 2]);
    let fuel = at(&hg, [4, 2, 2]);
    place_on_top(&mut hg, block::CHEST, fuel);
    // From the far side of the post, so the ray to its top does not cross the Bloomery.
    stand(&mut hg, [7, 0, 2]);
    // The chest window is its own screen: the kit's coal goes straight in.
    let mut chest = hg.state.world.chest_at((fuel[0], fuel[1], fuel[2])).cloned().unwrap_or_else(crate::chest::ChestData::new);
    chest.slots[0] = Some(ItemStack::new_material(MaterialId::Coal, 4));
    hg.state.world.insert_chest((fuel[0], fuel[1], fuel[2]), chest);
    let lever = at(&hg, [5, 1, 2]);
    place_on_top(&mut hg, block::LEVER, lever);
    flip(&mut hg, lever);
    tick_until_ended(&mut hg, 700);
    let iron = chest_count(&hg, at(&hg, [4, -1, 2]), |i| matches!(i, Item::Material(MaterialId::IronIngot)));
    assert_eq!(iron, 1, "an ingot in the chest under the hopper");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_stand_back_raises_the_hut_by_itself() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-stand-back-home");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "stand-back");
    let plan = (0..9)
        .find_map(|i| match hg.state.players[0].inventory.hotbar_slot(i).map(|s| &s.item) {
            Some(Item::Plan(p)) => Some((**p).clone()),
            _ => None,
        })
        .expect("the kit's hut Plan");
    // The panel's "Build it automatically" calls this with the ghost's anchor (the floor cell).
    let anchor = at(&hg, [3, -1, 3]);
    hg.state.choose_auto_build(0, &plan, anchor, 0);
    assert!(hg.state.world.construction_anchors.contains_key(&(anchor[0], anchor[1], anchor[2])), "the build started");
    assert!(!ended(&hg));
    tick_until_ended(&mut hg, 20_000);
    assert!(!hg.state.world.construction_anchors.contains_key(&(anchor[0], anchor[1], anchor[2])), "the build finished");
}

#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_catch_the_wind_stalls_under_the_leaves_and_turns_above_them() {
    isolate_saves();
    let mut hg = HeadlessGame::boot_into_world("harness-wind-home");
    assert!(hg.state.leave_world(crate::world_exit::SaveChoice::Save, crate::world_exit::ExitTo::Lobby));
    play_from_lobby(&mut hg, "wind-turbine");
    // Under the leaves: placed, and still.
    let low = at(&hg, [2, 0, 2]);
    place_on_top(&mut hg, block::WINDMILL, low);
    assert_eq!(step(&hg), Some(1));
    hg.ticks(200);
    assert_eq!(block_at(&hg, low), block::WINDMILL, "no wind gets under the leaves");
    assert_eq!(step(&hg), Some(1), "it has not turned");
    // Above the treetops: a second turbine, set on the leaves.
    stand(&mut hg, [0, 8, 0]);
    let p = &mut hg.state.players[0];
    p.inventory.set_slot(0, Some(ItemStack::new_block(block::WINDMILL, 1)));
    let high = at(&hg, [3, 8, 2]);
    place_on_top(&mut hg, block::WINDMILL, high);
    hg.ticks(20);
    assert_eq!(block_at(&hg, high), block::WINDMILL_TURNING, "above the leaves it turns on a clear day");
    assert_eq!(step(&hg), Some(2), "the turbine turning is the second step");
    // Cable down through the leaves and along to the lamp.
    stand(&mut hg, [0, 0, 0]);
    let mut run: Vec<[i32; 3]> = (0..=7).rev().map(|y| [3, y, 2]).collect();
    run.extend([[3, 0, 1], [3, 0, 0], [4, 0, 0], [5, 0, 0]]);
    for d in run {
        let c = at(&hg, d);
        hg.state.world.set_block(c[0], c[1], c[2], block::CABLE);
        hg.state.world.mark_dirty((c[0], c[1], c[2]));
        hg.state.world.notify_neighbours((c[0], c[1], c[2]));
    }
    tick_until_ended(&mut hg, 100);
    assert_eq!(block_at(&hg, at(&hg, [6, 0, 0])), block::ELECTRIC_LAMP_LIT, "the arena's lamp lights");
}

/// The two machine facts reach a running trial on a standalone game and on a lending host alike.
#[test]
#[ignore = "needs a GPU adapter holding the 506-layer atlas (llvmpipe caps 256) — run: cargo test -- --ignored game_harness"]
fn game_harness_machine_facts_reach_the_trial_standalone_and_lending() {
    for routing in [LocalRouting::Standalone, LocalRouting::SoloHosted] {
        isolate_saves();
        let name = format!("harness-machine-facts-{routing:?}").to_lowercase();
        let _ = std::fs::remove_dir_all(crate::save::world_dir(&name));
        let mut hg = HeadlessGame::boot_into_world_routed(&name, routing);
        assert_eq!(hg.state.hosted_server.is_some(), routing == LocalRouting::SoloHosted);
        hg.state.ecs.clear();
        let feet = clear_pad(&mut hg, None);

        // PlanBuilt: a one-cell creative build beside the seat.
        let mut def = crate::scenario::named_builtin_def("stand-back").unwrap();
        def.kit.clear();
        hg.state.scenario = Some(crate::scenario::ScenarioState::new(def.clone()));
        let anchor = (feet[0] + 2, feet[1] - 1, feet[2] + 2);
        let mut plan = crate::plan::PlanData::debug_3x3_stone();
        plan.width = 1;
        plan.depth = 1;
        plan.cells.truncate(1);
        hg.state.world.construction_anchors.insert(
            anchor,
            crate::plan::ConstructionAnchorData {
                plan,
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
        for _ in 0..40 {
            if ended(&hg) {
                break;
            }
            hg.logical_ticks(1);
        }
        assert!(ended(&hg), "{routing:?}: a finished auto-build ends Stand Back");

        // WorksOutput: a powered Sawmill on the pad, due, with a chest below and a grove.
        def.objective = Objective::Action { event: ChallengeEvent::WorksOutput { kind: WorksMachine::Sawmill }, count: 1 };
        hg.state.scenario = Some(crate::scenario::ScenarioState::new(def));
        let w = &mut hg.state.world;
        let saw = (feet[0] - 2, feet[1] + 1, feet[2] - 2);
        w.set_block(saw.0, saw.1 - 1, saw.2, block::CHEST);
        w.set_block(saw.0, saw.1, saw.2, block::SAWMILL);
        w.insert_power_device(saw, crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Sawmill, crate::meta::Facing::North));
        crate::places::works::follow_block(w, saw, block::AIR, block::SAWMILL);
        let lever = (saw.0, saw.1 + 1, saw.2);
        w.set_block(lever.0, lever.1, lever.2, block::LEVER);
        let mut d = crate::power::PowerDeviceData::new(crate::power::PowerDeviceKind::Lever, crate::meta::Facing::North);
        d.on = true;
        w.insert_power_device(lever, d);
        for i in 0..4 {
            w.set_block(saw.0 - 2 + i, feet[1], saw.2 + 3, block::SAPLING_OAK);
        }
        let tree = (saw.0 + 2, feet[1], saw.2);
        w.set_block(tree.0, tree.1 - 1, tree.2, block::DIRT);
        for y in 0..3 {
            w.set_block(tree.0, tree.1 + y, tree.2, block::OAK_LOG);
        }
        let m = w.places.machines.get_mut(&saw).expect("a Works record");
        m.timer = crate::places::works::SAWMILL_PERIOD - crate::sim_clock::MACHINE_BEAT as u32;
        for _ in 0..12 {
            if ended(&hg) {
                break;
            }
            hg.logical_ticks(1);
        }
        assert!(ended(&hg), "{routing:?}: the Sawmill's committed beat ends the trial");
        assert_eq!(hg.state.world.get_block(tree.0, tree.1, tree.2), block::SAPLING_OAK, "{routing:?}: the tree was felled");
    }
}
