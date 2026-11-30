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
}
