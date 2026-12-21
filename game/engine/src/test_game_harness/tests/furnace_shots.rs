//! The furnace screen on the GPU (ignored: needs a GPU adapter).
//!
//! `pt1124_furnace_shots` draws the open furnace screen over a live world view,
//! twice: an empty furnace above an inventory that holds ore, fuel and things the
//! furnace has no use for (bag and hotbar both), and a furnace part-way through a
//! smelt. It is the picture the owner asked for before and after the redesign:
//! the old screen showed no inventory at all.
//! The window size is `FU_SIZE` (`1280x720` by default); the folder `FU_SHOTS_OUT`.
//!
//! Run: FU_SHOTS_OUT=<dir> cargo test --lib -- --ignored --test-threads=1 --nocapture pt1124_furnace_shots
//! The block icons are uploaded as the windowed game does at start.
use super::*;
use crate::block;
use crate::furnace::FurnaceData;
use crate::item::{ItemStack, MaterialId};

#[test]
#[ignore = "needs a GPU adapter"]
fn pt1124_furnace_shots() {
    isolate_saves();
    let out = std::env::var("FU_SHOTS_OUT").unwrap_or_else(|_| {
        std::env::temp_dir().join(format!("axenstax-fu-shots-{}", std::process::id())).display().to_string()
    });
    std::fs::create_dir_all(&out).unwrap();
    let size = std::env::var("FU_SIZE").unwrap_or_else(|_| "1280x720".to_string());
    let (w, h) = size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .expect("FU_SIZE is <width>x<height>");
    let mut hg =
        HeadlessGame::boot_into_world_sized("harness-furnace-shots", w, h, crate::local_routing::LocalRouting::Standalone);
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    // The headless renderer skips the block-icon upload the windowed game makes
    // at start (`Renderer::new`), so without this every block and material in a
    // slot would draw as a bare count or a flat swatch.
    {
        let textures = crate::texture_gen::generate_textures();
        let r = &mut hg.state.renderer;
        r.egui.upload_block_textures(&r.device, &r.queue, &textures, 16);
    }
    hg.frames(2);

    // Ore and fuel in the bag, fuel on the hotbar, and things a furnace has no use for.
    {
        let inv = &mut hg.state.players[0].inventory;
        for i in 0..36 {
            inv.set_slot(i, None);
        }
        inv.set_slot(0, Some(ItemStack::new_material(MaterialId::Coal, 12)));
        inv.set_slot(1, Some(ItemStack::new_block(block::STONE, 40)));
        inv.set_slot(2, Some(ItemStack::new_material(MaterialId::Stick, 8)));
        inv.set_slot(11, Some(ItemStack::new_material(MaterialId::RawIron, 9)));
        inv.set_slot(12, Some(ItemStack::new_material(MaterialId::Copper, 4)));
        inv.set_slot(20, Some(ItemStack::new_block(block::OAK_PLANKS, 32)));
        inv.set_slot(21, Some(ItemStack::new_block(block::OAK_LOG, 6)));
        inv.set_slot(30, Some(ItemStack::new_block(block::DIRT, 64)));
    }
    let snap = |hg: &mut HeadlessGame, name: &str, data: &FurnaceData| {
        let path = format!("{out}/{name}.png");
        let st = &mut hg.state;
        let keys = st.input.bindings().clone();
        let registry = &st.registry;
        let inventory = &st.players[0].inventory;
        let vp = crate::screen::ViewportRect { x: 0, y: 0, width: w, height: h };
        // Twice: egui settles its sizing pass on the first.
        for _ in 0..2 {
            st.renderer.render_view_to_png(&path, 0, |ctx, egui| {
                let _ = crate::furnace_ui::draw_furnace_ui(ctx, &vp, 0, data, registry, egui, &keys, false, inventory);
            });
        }
        eprintln!("FUSHOT {path}");
    };

    snap(&mut hg, "furnace-empty", &FurnaceData::default());
    let mid_smelt = FurnaceData {
        input: Some(ItemStack::new_material(MaterialId::RawIron, 3)),
        fuel: Some(ItemStack::new_material(MaterialId::Coal, 2)),
        output: Some(ItemStack::new_material(MaterialId::IronIngot, 2)),
        smelt_progress: 80,
        smelt_total: 200,
        fuel_ticks_remaining: 2400,
        lit: true,
    };
    snap(&mut hg, "furnace-smelting", &mid_smelt);
}

/// Run with FU_SHOTS_OUT=<dir> and the engine test arguments
/// --lib -- --ignored --test-threads=1 --nocapture game_harness_furnace_walkaround
/// Camera moves between views. The one hand-placed furnace stays put.
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "needs a GPU adapter holding the atlas"]
fn game_harness_furnace_walkaround() {
    use super::carried_light_shots::{hold, snap};
    use super::torch_diag::{place, pose_eye, set_time, settle};
    use crate::campfire::{CampfireData, COOK_TICKS_PER_ITEM};
    use crate::meta::Facing;
    use glam::Vec3;

    isolate_saves();
    let out = std::env::var("FU_SHOTS_OUT").unwrap_or_else(|_| {
        std::env::temp_dir().join(format!("axenstax-forge-{}", std::process::id())).display().to_string()
    });
    std::fs::create_dir_all(&out).unwrap();
    let mut hg = HeadlessGame::boot_into_world("harness-forge-walkaround");
    hg.state.set_play_mode(crate::play_mode::PlayMode::Creative);
    hg.state.difficulty = "peaceful".into();
    hg.state.players[0].player.flying = true;
    settle(&mut hg);
    hg.state.ecs.clear();
    let [x, y, z] = clear_pad(&mut hg, None);
    let base = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
    let look = |game: &mut HeadlessGame, eye: Vec3, target: Vec3| {
        pose_eye(game, (base + eye).to_array(), 0.0, 0.0);
        aim_at(game, base + target);
        game.tickless_frames(2);
    };
    let shoot = |game: &mut HeadlessGame, name: &str| {
        snap(game, &format!("{out}/{name}.png"));
        assert_eq!(game.state.world.meta_at(x, y, z), Facing::South.to_bits(), "{name}");
    };

    // Two wall torches on the north wall. Leave a path behind the furnace.
    for dx in -2..=2 {
        for dy in 0..3 {
            hg.state.world.set_block(x + dx, y + dy, z - 4, block::COBBLESTONE);
        }
    }
    for dx in [-1, 1] {
        hg.state.world.set_meta((x + dx, y + 1, z - 3), crate::support::torch_meta([0, 0, 1]).unwrap());
        place(&mut hg, x + dx, y + 1, z - 3, block::TORCH);
    }
    set_time(&mut hg, 12000);
    settle(&mut hg);
    let south = Vec3::new(0.0, 1.7, 2.0);
    hold(&mut hg, Some(ItemStack::new_block(block::FURNACE, 1)), None);
    look(&mut hg, south, Vec3::NEG_Y * 0.05);
    right_click(&mut hg);
    assert_eq!(hg.state.world.get_block(x, y, z), block::FURNACE);
    hold(&mut hg, None, None);
    look(&mut hg, south, Vec3::Y * 0.5);
    shoot(&mut hg, "forge-idle-front");

    hg.state.world.insert_furnace((x, y, z), FurnaceData {
        input: Some(ItemStack::new_material(MaterialId::Copper, 1)),
        fuel: Some(ItemStack::new_material(MaterialId::GreenLog, 1)),
        ..Default::default()
    });
    hg.ticks(4);
    assert_eq!(hg.state.world.get_block(x, y, z), block::FURNACE_LIT);
    for (name, side) in [("front", Vec3::Z), ("east", Vec3::X), ("back", Vec3::NEG_Z), ("west", Vec3::NEG_X)] {
        look(&mut hg, side * 2.0 + Vec3::Y * 1.7, Vec3::Y * 0.5);
        shoot(&mut hg, &format!("forge-lit-{name}"));
    }
    look(&mut hg, Vec3::new(0.1, 1.8, -2.1), Vec3::new(1.0, 1.5, -3.15));
    shoot(&mut hg, "forge-wall-bracket");
    hg.state.world.furnace_at_mut((x, y, z)).unwrap().input = None;
    hg.ticks(4);
    assert_eq!(hg.state.world.get_block(x, y, z), block::FURNACE);
    look(&mut hg, south, Vec3::Y * 0.5);
    shoot(&mut hg, "forge-extinguished-front");

    // Load each slot through the normal use action. Stagger progress for
    // the close-up, then take the cooked portion with an empty hand.
    let fire = (x + 2, y, z);
    place(&mut hg, fire.0, fire.1, fire.2, block::CAMPFIRE);
    hg.state.world.insert_campfire(fire, CampfireData { fuel_ticks: 1200, ..Default::default() });
    let eye = Vec3::new(2.0, 2.35, 1.15);
    let surface = Vec3::new(2.0, 0.95, 0.0);
    let foods = [MaterialId::RawFish, MaterialId::Corn, MaterialId::RawBeef, MaterialId::Carrot];
    for (i, food) in foods.into_iter().enumerate() {
        hold(&mut hg, Some(ItemStack::new_material(food, 1)), None);
        look(&mut hg, eye, surface);
        right_click(&mut hg);
        let cf = hg.state.world.campfire_at_mut(fire).unwrap();
        assert_eq!(cf.slots[i].item, Some(food));
        cf.slots[i].progress_ticks = [COOK_TICKS_PER_ITEM, 160, 80, 0][i];
        hold(&mut hg, None, None);
        look(&mut hg, eye, surface);
        shoot(&mut hg, &format!("forge-food-{}", i + 1));
    }
    // Compare the same portions from the same viewpoint at each stage.
    for (label, ticks) in [("raw", 0), ("warming", 60), ("browning", 140), ("ready", COOK_TICKS_PER_ITEM)] {
        for slot in &mut hg.state.world.campfire_at_mut(fire).unwrap().slots {
            slot.progress_ticks = ticks;
        }
        look(&mut hg, eye, surface);
        shoot(&mut hg, &format!("forge-food-{label}"));
    }
    for (slot, ticks) in hg.state.world.campfire_at_mut(fire).unwrap().slots.iter_mut()
        .zip([COOK_TICKS_PER_ITEM, 160, 80, 0]) {
        slot.progress_ticks = ticks;
    }
    // A real machine step completes a second portion in place.
    hg.state.world.campfire_at_mut(fire).unwrap().slots[1].progress_ticks = COOK_TICKS_PER_ITEM - 1;
    hg.ticks(4);
    assert_eq!(hg.state.world.campfire_at(fire).unwrap().slots[1].progress_ticks, COOK_TICKS_PER_ITEM);
    look(&mut hg, eye, surface);
    shoot(&mut hg, "forge-food-finished");
    look(&mut hg, Vec3::new(1.0, 2.3, 3.0), Vec3::new(1.0, 0.8, 0.0));
    shoot(&mut hg, "forge-workshop");
    look(&mut hg, eye, surface);
    right_click(&mut hg);
    let cf = hg.state.world.campfire_at(fire).unwrap();
    assert_eq!(cf.slots[0].item, None);
    assert!(cf.slots[1..].iter().all(|s| s.item.is_some()));
    look(&mut hg, eye, surface);
    shoot(&mut hg, "forge-food-collected");
}
