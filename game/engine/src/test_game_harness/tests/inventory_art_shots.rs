//! Reproducible owner-review views of the inventory and carried axe.
use super::*;
use crate::{
    armour::{ArmourMaterial, ArmourSlot},
    block,
    crafting::{Tool, ToolMaterial, ToolType},
    item::{ItemStack, MaterialId},
};
use std::path::Path;

#[test]
#[ignore = "writes review PNGs and needs a GPU adapter"]
fn inventory_art_review_shots() {
    isolate_saves();
    let out = std::env::var("HUD_ART_SHOTS").expect("set HUD_ART_SHOTS to the output directory");
    let out = Path::new(&out);
    std::fs::create_dir_all(out).unwrap();
    let (w, h) = (1120, 720);
    let mut hg = HeadlessGame::boot_into_world_sized(
        "inventory-art-review",
        w,
        h,
        crate::local_routing::LocalRouting::Standalone,
    );
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    let textures = crate::texture_gen::generate_textures();
    let renderer = &mut hg.state.renderer;
    renderer
        .egui
        .upload_block_textures(&renderer.device, &renderer.queue, &textures, 16);
    renderer
        .egui
        .ctx
        .style_mut_of(egui::Theme::Dark, |s| s.animation_time = 0.0);
    let axe = ItemStack::new_tool(Tool::new(ToolType::Axe, ToolMaterial::Iron));
    let lantern = ItemStack::new_block(block::LANTERN, 1);
    let samples = [
        axe.clone(),
        ItemStack::new_block(block::GRASS, 32),
        ItemStack::new_block(block::HEARTH, 1),
        ItemStack::new_material(MaterialId::Bread, 6),
        ItemStack::new_material(MaterialId::Satori, 3),
        ItemStack::new_block(block::GATE_ARCH, 1),
        ItemStack::new_block(block::SAWMILL, 1),
        ItemStack::new_armour(ArmourSlot::Boots, ArmourMaterial::Leather),
        lantern.clone(),
        ItemStack::new_block(block::OAK_DOOR, 2),
        ItemStack::new_material(MaterialId::MilkBucket, 1),
        ItemStack::new_block(block::BLOOMERY, 1),
        ItemStack::new_block(block::SIGNAL_LAMP, 1),
        ItemStack::new_block(block::GAS_WORKS, 1),
        ItemStack::new_material(MaterialId::GreenLog, 8),
        ItemStack::new_material(MaterialId::IronIngot, 12),
        ItemStack::new_block(block::STONE_MILL, 1),
        ItemStack::new_material(MaterialId::CrabClaw, 2),
        ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Diamond)),
    ];
    let p = &mut hg.state.players[0];
    for (i, stack) in samples.iter().enumerate() {
        p.inventory.set_slot(i, Some(stack.clone()));
    }
    p.hotbar_slot = 0;
    p.offhand = Some(lantern.clone());
    let pos = p.player.pos;
    let ground = super::torch_diag::ground_y(
        &hg,
        pos.x.floor() as i32,
        pos.z.floor() as i32,
        pos.y as i32 + 14,
    );
    super::torch_diag::pose_eye(&mut hg, [pos.x, ground as f32 + 2.62, pos.z], 0., -0.18);
    super::torch_diag::set_time(&mut hg, 12000);
    hg.frames(3);
    let mut chest = crate::chest::ChestData::new();
    for (slot, stack) in chest.slots.iter_mut().zip(samples.iter().rev()) {
        *slot = Some(stack.clone());
    }
    let vp = crate::screen::ViewportRect::full(w, h);
    for view in ["survival", "inventory", "crafting", "chest"] {
        let s = &mut hg.state;
        let p = &s.players[0];
        let mut craft = crate::craft_ui::CraftingUi::new();
        if view == "crafting" {
            craft.open_table_crafting([0, 0, 0], &p.inventory, &p.armour_slots, &p.offhand);
            craft.grid[0][0] = Some(ItemStack::new_block(block::OAK_LOG, 1));
        } else {
            craft.open_player_crafting(&p.inventory, &p.armour_slots, &p.offhand);
        }
        let name = out.join(format!("{view}.png"));
        for _ in 0..3 {
            s.renderer
                .render_view_to_png(name.to_str().unwrap(), 0, |ctx, icons| {
                    let off = crate::hud_ui::OffhandBox::Holding(&lantern);
                    match view {
                        "survival" => crate::hud_ui::draw_hud(
                            ctx,
                            &vp,
                            0,
                            &p.inventory,
                            0,
                            off,
                            &s.registry,
                            icons,
                            15.,
                            20.,
                            13,
                            20,
                            4,
                            false,
                            false,
                            pos,
                            6000,
                            false,
                            None,
                            Default::default(),
                            crate::hud_ui::DebugReadout {
                                yaw: 0.,
                                biome: "Plains",
                                light: None,
                                wind: crate::wind::WindSample::CALM,
                            },
                        ),
                        "chest" => {
                            crate::chest_ui::show_chest_dialog(
                                ctx,
                                &chest,
                                &p.inventory,
                                (0, 0, 0),
                                0,
                                &vp,
                                &[],
                                None,
                                None,
                            );
                        }
                        _ => {
                            crate::craft_ui::draw_crafting_ui(
                                ctx,
                                &vp,
                                0,
                                &mut craft,
                                &p.inventory,
                                &p.armour_slots,
                                off,
                                &s.registry,
                                icons,
                            );
                        }
                    }
                });
        }
    }
    for (hand, left) in [("right", false), ("left", true)] {
        for (view, mode, yaw) in [
            ("first", crate::camera::CameraMode::FirstPerson, 2.55),
            ("third", crate::camera::CameraMode::OrbitBehind, 2.55),
            (
                "profile",
                crate::camera::CameraMode::OrbitBehind,
                if left { -1.75 } else { 1.75 },
            ),
        ] {
            let p = &mut hg.state.players[0];
            p.inventory.set_slot(0, (!left).then(|| axe.clone()));
            p.offhand = left.then(|| axe.clone());
            p.camera.mode = mode;
            p.camera.orbit_yaw_offset = yaw;
            hg.frames(3);
            let path = out.join(format!("axe-{view}-{hand}.png"));
            hg.state
                .renderer
                .render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
        }
    }
    // Tier 3 S8a: the held Gas Works (the station body with its glass dome and iron bands).
    let gas_works = ItemStack::new_block(block::GAS_WORKS, 1);
    for (view, mode, yaw) in [
        ("first", crate::camera::CameraMode::FirstPerson, 2.55),
        ("profile", crate::camera::CameraMode::OrbitBehind, 1.75),
    ] {
        let p = &mut hg.state.players[0];
        p.inventory.set_slot(0, Some(gas_works.clone()));
        p.offhand = None;
        p.camera.mode = mode;
        p.camera.orbit_yaw_offset = yaw;
        hg.frames(3);
        let path = out.join(format!("gas-works-held-{view}.png"));
        hg.state
            .renderer
            .render_view_to_png(path.to_str().unwrap(), 0, |_, _| {});
    }
}

/// Each strip starts with the HUD image, then shows the right and left hands in
/// first person, then the same hands from outside the avatar. Labels map to the
/// stable artwork keys so different materials and Plan stages remain identifiable.
#[test]
#[ignore = "writes the handheld catalogue and needs a GPU adapter"]
fn handheld_orientation_review_shots() {
    use crate::{camera::CameraMode, inventory_art::item_key, item::Item, plan::DevelopState};
    use std::io::Write;

    isolate_saves();
    let out = std::path::PathBuf::from(std::env::var_os("HAND_ORIENTATION_SHOTS").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let shot = out.join("scene.png");
    let mut labels = std::fs::File::create(out.join("catalogue.tsv")).unwrap();
    let mut hg = HeadlessGame::boot_into_world_sized(
        "inventory-art-review",
        800,
        540,
        crate::local_routing::LocalRouting::Standalone,
    );
    hg.state.set_play_mode(crate::play_mode::PlayMode::Survival);
    let pos = hg.state.players[0].player.pos;
    let ground = super::torch_diag::ground_y(
        &hg,
        pos.x.floor() as i32,
        pos.z.floor() as i32,
        pos.y as i32 + 14,
    );
    super::torch_diag::pose_eye(&mut hg, [pos.x, ground as f32 + 2.62, pos.z], 0., -0.18);
    super::torch_diag::set_time(&mut hg, 12000);
    hg.frames(3);

    let mut items: Vec<_> = crate::inventory_explorer::enumerate_all_items(&hg.state.registry)
        .into_iter()
        .map(|entry| (entry.item, entry.label))
        .collect();
    for stage in 0..5 {
        let mut plan = crate::satoshi::starter_hut_plan();
        plan.develop_state = if stage == 4 {
            DevelopState::Developed
        } else {
            DevelopState::Latent {
                exposure_ticks: stage * crate::plan::DEVELOP_THRESHOLD_TICKS.div_ceil(4),
            }
        };
        items.push((Item::Plan(Box::new(plan)), format!("Plan stage {stage}")));
    }
    let icon = crate::inventory_art::review_icons();
    for signed in [false, true] {
        let book = Item::Book(Box::new(crate::book::BookData::stand_in(signed)));
        items.push((book, if signed { "Written Book" } else { "Book and Quill" }.into()));
    }
    // Capture directional equipment first so individual tools can be reviewed during the run.
    items.sort_by_key(|(item, _)| (!matches!(item, Item::Tool(_)), item_key(item)));
    for (item, name) in items {
        let key = item_key(&item);
        // The material and writable book share a cover but are separate items.
        let file = if matches!(&item, Item::Book(b) if !b.is_signed()) {
            format!("{key:05x}-writable")
        } else {
            format!("{key:05x}")
        };
        let stack = ItemStack { item, count: 1 };
        let mut strip = image::RgbImage::from_pixel(4 * 260 + 128, 260, image::Rgb([20, 37, 40]));
        for (x, y, pixel) in icon(key).enumerate_pixels() {
            if pixel[3] > 127 {
                strip.put_pixel(16 + x, 82 + y, image::Rgb([pixel[0], pixel[1], pixel[2]]));
            }
        }
        for (column, (left, first)) in [(false, true), (true, true), (false, false), (true, false)]
            .into_iter()
            .enumerate()
        {
            let p = &mut hg.state.players[0];
            p.hotbar_slot = 0;
            p.inventory.set_slot(0, (!left).then(|| stack.clone()));
            p.offhand = left.then(|| stack.clone());
            p.camera.mode = if first {
                CameraMode::FirstPerson
            } else {
                CameraMode::OrbitBehind
            };
            p.camera.orbit_yaw_offset = if left { -1.80 } else { 1.80 };
            hg.frames(2);
            hg.state
                .renderer
                .render_view_to_png(shot.to_str().unwrap(), 0, |_, _| {});
            // Include the entire blade and the grip of tall tools.
            let (x, y, span) = if first {
                (if left { 0 } else { 400 }, 132, 400)
            } else {
                (270, 228, 260)
            };
            let crop = image::open(&shot)
                .unwrap()
                .crop_imm(x, y, span, span)
                .resize_exact(260, 260, image::imageops::FilterType::Triangle)
                .to_rgb8();
            image::imageops::replace(&mut strip, &crop, 128 + column as i64 * 260, 0);
        }
        strip.save(out.join(format!("{file}.png"))).unwrap();
        writeln!(labels, "{file}\t{name}").unwrap();
    }
    std::fs::remove_file(shot).unwrap();
}
