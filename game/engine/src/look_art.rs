//! The built-in look (The Look, Spec 03 §3.3): hand-drawn 16 x 16 tiles that replace
//! procedural layers by texture key when the block atlas is built, on every platform.
//!
//! The tiles live in `assets/look/blocks/<key>.png` and are compiled in, so the web build
//! carries them with no fetch. They are applied first, under any texture pack the player
//! picks, through the same [`crate::texture_registry::apply_pack_layers`] a pack uses.
//!
//! Seven tiles are variants of the three biggest surfaces (grass top, dirt, stone) and fill
//! layers 23 to 29, which were retired fillers. The shader picks one per block by a hash
//! of its position (`variant_layer` in `shader.wgsl`), so lawns and cliffs show no grid
//! and greedy meshing still merges whole fields. With the classic look the seven layers are
//! copies of their base tile (`texture_gen`), so nothing varies.
//!
//! "Classic look" (a graphics setting, `AXENSTAX_CLASSIC_LOOK=1` for tools) keeps today's
//! procedural tiles. BRIDGE: drop the classic look and its setting one release after the
//! new look ships.

use std::cell::Cell;

/// Every built-in tile: (texture key, PNG bytes).
pub const TILES: &[(&str, &[u8])] = &[
    ("blocks/acacia_leaves", include_bytes!("../assets/look/blocks/acacia_leaves.png")),
    ("blocks/acacia_log_side", include_bytes!("../assets/look/blocks/acacia_log_side.png")),
    ("blocks/acacia_log_top", include_bytes!("../assets/look/blocks/acacia_log_top.png")),
    ("blocks/acacia_planks", include_bytes!("../assets/look/blocks/acacia_planks.png")),
    ("blocks/bedrock", include_bytes!("../assets/look/blocks/bedrock.png")),
    ("blocks/birch_leaves", include_bytes!("../assets/look/blocks/birch_leaves.png")),
    ("blocks/birch_log_side", include_bytes!("../assets/look/blocks/birch_log_side.png")),
    ("blocks/birch_log_top", include_bytes!("../assets/look/blocks/birch_log_top.png")),
    ("blocks/birch_planks", include_bytes!("../assets/look/blocks/birch_planks.png")),
    ("blocks/brimstone", include_bytes!("../assets/look/blocks/brimstone.png")),
    ("blocks/brimstone_overlay_1", include_bytes!("../assets/look/blocks/brimstone_overlay_1.png")),
    ("blocks/brimstone_overlay_2", include_bytes!("../assets/look/blocks/brimstone_overlay_2.png")),
    ("blocks/brimstone_overlay_3", include_bytes!("../assets/look/blocks/brimstone_overlay_3.png")),
    ("blocks/brimstone_overlay_4", include_bytes!("../assets/look/blocks/brimstone_overlay_4.png")),
    ("blocks/buttercup", include_bytes!("../assets/look/blocks/buttercup.png")),
    ("blocks/buttercup_stage_0", include_bytes!("../assets/look/blocks/buttercup_stage_0.png")),
    ("blocks/buttercup_stage_1", include_bytes!("../assets/look/blocks/buttercup_stage_1.png")),
    ("blocks/buttercup_stage_2", include_bytes!("../assets/look/blocks/buttercup_stage_2.png")),
    ("blocks/campfire_lit_side", include_bytes!("../assets/look/blocks/campfire_lit_side.png")),
    ("blocks/campfire_lit_top", include_bytes!("../assets/look/blocks/campfire_lit_top.png")),
    ("blocks/campfire_unlit_side", include_bytes!("../assets/look/blocks/campfire_unlit_side.png")),
    ("blocks/campfire_unlit_top", include_bytes!("../assets/look/blocks/campfire_unlit_top.png")),
    ("blocks/carrot_stage_0", include_bytes!("../assets/look/blocks/carrot_stage_0.png")),
    ("blocks/carrot_stage_1", include_bytes!("../assets/look/blocks/carrot_stage_1.png")),
    ("blocks/carrot_stage_2", include_bytes!("../assets/look/blocks/carrot_stage_2.png")),
    ("blocks/carrot_stage_3", include_bytes!("../assets/look/blocks/carrot_stage_3.png")),
    ("blocks/chest_side", include_bytes!("../assets/look/blocks/chest_side.png")),
    ("blocks/chest_top", include_bytes!("../assets/look/blocks/chest_top.png")),
    ("blocks/coal_block", include_bytes!("../assets/look/blocks/coal_block.png")),
    ("blocks/coal_ore", include_bytes!("../assets/look/blocks/coal_ore.png")),
    ("blocks/coal_ore_overlay_1", include_bytes!("../assets/look/blocks/coal_ore_overlay_1.png")),
    ("blocks/coal_ore_overlay_2", include_bytes!("../assets/look/blocks/coal_ore_overlay_2.png")),
    ("blocks/coal_ore_overlay_3", include_bytes!("../assets/look/blocks/coal_ore_overlay_3.png")),
    ("blocks/coal_ore_overlay_4", include_bytes!("../assets/look/blocks/coal_ore_overlay_4.png")),
    ("blocks/cobblestone", include_bytes!("../assets/look/blocks/cobblestone.png")),
    ("blocks/copper_ore", include_bytes!("../assets/look/blocks/copper_ore.png")),
    ("blocks/copper_ore_overlay_1", include_bytes!("../assets/look/blocks/copper_ore_overlay_1.png")),
    ("blocks/copper_ore_overlay_2", include_bytes!("../assets/look/blocks/copper_ore_overlay_2.png")),
    ("blocks/copper_ore_overlay_3", include_bytes!("../assets/look/blocks/copper_ore_overlay_3.png")),
    ("blocks/copper_ore_overlay_4", include_bytes!("../assets/look/blocks/copper_ore_overlay_4.png")),
    ("blocks/corn_stage_0", include_bytes!("../assets/look/blocks/corn_stage_0.png")),
    ("blocks/corn_stage_1", include_bytes!("../assets/look/blocks/corn_stage_1.png")),
    ("blocks/corn_stage_2", include_bytes!("../assets/look/blocks/corn_stage_2.png")),
    ("blocks/corn_stage_3", include_bytes!("../assets/look/blocks/corn_stage_3.png")),
    ("blocks/cornflower", include_bytes!("../assets/look/blocks/cornflower.png")),
    ("blocks/cornflower_stage_0", include_bytes!("../assets/look/blocks/cornflower_stage_0.png")),
    ("blocks/cornflower_stage_1", include_bytes!("../assets/look/blocks/cornflower_stage_1.png")),
    ("blocks/cornflower_stage_2", include_bytes!("../assets/look/blocks/cornflower_stage_2.png")),
    ("blocks/cotton_plant", include_bytes!("../assets/look/blocks/cotton_plant.png")),
    ("blocks/cotton_stage_0", include_bytes!("../assets/look/blocks/cotton_stage_0.png")),
    ("blocks/cotton_stage_1", include_bytes!("../assets/look/blocks/cotton_stage_1.png")),
    ("blocks/cotton_stage_2", include_bytes!("../assets/look/blocks/cotton_stage_2.png")),
    ("blocks/cotton_stage_3", include_bytes!("../assets/look/blocks/cotton_stage_3.png")),
    ("blocks/crafting_table_top", include_bytes!("../assets/look/blocks/crafting_table_top.png")),
    ("blocks/dark_oak_leaves", include_bytes!("../assets/look/blocks/dark_oak_leaves.png")),
    ("blocks/dark_oak_log_side", include_bytes!("../assets/look/blocks/dark_oak_log_side.png")),
    ("blocks/dark_oak_log_top", include_bytes!("../assets/look/blocks/dark_oak_log_top.png")),
    ("blocks/dark_oak_planks", include_bytes!("../assets/look/blocks/dark_oak_planks.png")),
    ("blocks/deepslate_coal_ore", include_bytes!("../assets/look/blocks/deepslate_coal_ore.png")),
    ("blocks/deepslate_diamond_ore", include_bytes!("../assets/look/blocks/deepslate_diamond_ore.png")),
    ("blocks/deepslate_iron_ore", include_bytes!("../assets/look/blocks/deepslate_iron_ore.png")),
    ("blocks/diamond_block", include_bytes!("../assets/look/blocks/diamond_block.png")),
    ("blocks/diamond_ore", include_bytes!("../assets/look/blocks/diamond_ore.png")),
    ("blocks/diamond_ore_overlay_1", include_bytes!("../assets/look/blocks/diamond_ore_overlay_1.png")),
    ("blocks/diamond_ore_overlay_2", include_bytes!("../assets/look/blocks/diamond_ore_overlay_2.png")),
    ("blocks/diamond_ore_overlay_3", include_bytes!("../assets/look/blocks/diamond_ore_overlay_3.png")),
    ("blocks/diamond_ore_overlay_4", include_bytes!("../assets/look/blocks/diamond_ore_overlay_4.png")),
    ("blocks/dirt", include_bytes!("../assets/look/blocks/dirt.png")),
    ("blocks/dirt_b", include_bytes!("../assets/look/blocks/dirt_b.png")),
    ("blocks/dirt_c", include_bytes!("../assets/look/blocks/dirt_c.png")),
    ("blocks/field_poppy", include_bytes!("../assets/look/blocks/field_poppy.png")),
    ("blocks/field_poppy_stage_0", include_bytes!("../assets/look/blocks/field_poppy_stage_0.png")),
    ("blocks/field_poppy_stage_1", include_bytes!("../assets/look/blocks/field_poppy_stage_1.png")),
    ("blocks/field_poppy_stage_2", include_bytes!("../assets/look/blocks/field_poppy_stage_2.png")),
    ("blocks/furnace_side_lit", include_bytes!("../assets/look/blocks/furnace_side_lit.png")),
    ("blocks/furnace_side_unlit", include_bytes!("../assets/look/blocks/furnace_side_unlit.png")),
    ("blocks/furnace_top", include_bytes!("../assets/look/blocks/furnace_top.png")),
    ("blocks/glass", include_bytes!("../assets/look/blocks/glass.png")),
    ("blocks/grass_side", include_bytes!("../assets/look/blocks/grass_side.png")),
    ("blocks/grass_top", include_bytes!("../assets/look/blocks/grass_top.png")),
    ("blocks/grass_top_b", include_bytes!("../assets/look/blocks/grass_top_b.png")),
    ("blocks/grass_top_c", include_bytes!("../assets/look/blocks/grass_top_c.png")),
    ("blocks/grass_top_d", include_bytes!("../assets/look/blocks/grass_top_d.png")),
    ("blocks/gravel", include_bytes!("../assets/look/blocks/gravel.png")),
    ("blocks/hemp_plant", include_bytes!("../assets/look/blocks/hemp_plant.png")),
    ("blocks/hemp_stage_0", include_bytes!("../assets/look/blocks/hemp_stage_0.png")),
    ("blocks/hemp_stage_1", include_bytes!("../assets/look/blocks/hemp_stage_1.png")),
    ("blocks/hemp_stage_2", include_bytes!("../assets/look/blocks/hemp_stage_2.png")),
    ("blocks/hemp_stage_3", include_bytes!("../assets/look/blocks/hemp_stage_3.png")),
    ("blocks/iron_block", include_bytes!("../assets/look/blocks/iron_block.png")),
    ("blocks/iron_ore", include_bytes!("../assets/look/blocks/iron_ore.png")),
    ("blocks/iron_ore_overlay_1", include_bytes!("../assets/look/blocks/iron_ore_overlay_1.png")),
    ("blocks/iron_ore_overlay_2", include_bytes!("../assets/look/blocks/iron_ore_overlay_2.png")),
    ("blocks/iron_ore_overlay_3", include_bytes!("../assets/look/blocks/iron_ore_overlay_3.png")),
    ("blocks/iron_ore_overlay_4", include_bytes!("../assets/look/blocks/iron_ore_overlay_4.png")),
    ("blocks/jungle_leaves", include_bytes!("../assets/look/blocks/jungle_leaves.png")),
    ("blocks/jungle_log_side", include_bytes!("../assets/look/blocks/jungle_log_side.png")),
    ("blocks/jungle_log_top", include_bytes!("../assets/look/blocks/jungle_log_top.png")),
    ("blocks/jungle_planks", include_bytes!("../assets/look/blocks/jungle_planks.png")),
    ("blocks/ladder", include_bytes!("../assets/look/blocks/ladder.png")),
    ("blocks/magnesium_ore", include_bytes!("../assets/look/blocks/magnesium_ore.png")),
    ("blocks/magnesium_ore_overlay_1", include_bytes!("../assets/look/blocks/magnesium_ore_overlay_1.png")),
    ("blocks/magnesium_ore_overlay_2", include_bytes!("../assets/look/blocks/magnesium_ore_overlay_2.png")),
    ("blocks/magnesium_ore_overlay_3", include_bytes!("../assets/look/blocks/magnesium_ore_overlay_3.png")),
    ("blocks/magnesium_ore_overlay_4", include_bytes!("../assets/look/blocks/magnesium_ore_overlay_4.png")),
    ("blocks/nitre_ore", include_bytes!("../assets/look/blocks/nitre_ore.png")),
    ("blocks/nitre_ore_overlay_1", include_bytes!("../assets/look/blocks/nitre_ore_overlay_1.png")),
    ("blocks/nitre_ore_overlay_2", include_bytes!("../assets/look/blocks/nitre_ore_overlay_2.png")),
    ("blocks/nitre_ore_overlay_3", include_bytes!("../assets/look/blocks/nitre_ore_overlay_3.png")),
    ("blocks/nitre_ore_overlay_4", include_bytes!("../assets/look/blocks/nitre_ore_overlay_4.png")),
    ("blocks/oak_leaves", include_bytes!("../assets/look/blocks/oak_leaves.png")),
    ("blocks/oak_log_side", include_bytes!("../assets/look/blocks/oak_log_side.png")),
    ("blocks/oak_log_top", include_bytes!("../assets/look/blocks/oak_log_top.png")),
    ("blocks/oak_planks", include_bytes!("../assets/look/blocks/oak_planks.png")),
    ("blocks/papyrus_stage_0", include_bytes!("../assets/look/blocks/papyrus_stage_0.png")),
    ("blocks/papyrus_stage_1", include_bytes!("../assets/look/blocks/papyrus_stage_1.png")),
    ("blocks/papyrus_stage_2", include_bytes!("../assets/look/blocks/papyrus_stage_2.png")),
    ("blocks/papyrus_stage_3", include_bytes!("../assets/look/blocks/papyrus_stage_3.png")),
    ("blocks/potato_stage_0", include_bytes!("../assets/look/blocks/potato_stage_0.png")),
    ("blocks/potato_stage_1", include_bytes!("../assets/look/blocks/potato_stage_1.png")),
    ("blocks/potato_stage_2", include_bytes!("../assets/look/blocks/potato_stage_2.png")),
    ("blocks/potato_stage_3", include_bytes!("../assets/look/blocks/potato_stage_3.png")),
    ("blocks/pure_deepslate", include_bytes!("../assets/look/blocks/pure_deepslate.png")),
    ("blocks/pure_deepslate_fat", include_bytes!("../assets/look/blocks/pure_deepslate_fat.png")),
    ("blocks/pure_deepslate_healthy", include_bytes!("../assets/look/blocks/pure_deepslate_healthy.png")),
    ("blocks/pure_deepslate_thin", include_bytes!("../assets/look/blocks/pure_deepslate_thin.png")),
    ("blocks/rail_sleeper", include_bytes!("../assets/look/blocks/rail_sleeper.png")),
    ("blocks/rail_steel", include_bytes!("../assets/look/blocks/rail_steel.png")),
    ("blocks/rock_salt", include_bytes!("../assets/look/blocks/rock_salt.png")),
    ("blocks/rubber_leaves", include_bytes!("../assets/look/blocks/rubber_leaves.png")),
    ("blocks/rubber_log", include_bytes!("../assets/look/blocks/rubber_log.png")),
    ("blocks/rubber_log_tapped", include_bytes!("../assets/look/blocks/rubber_log_tapped.png")),
    ("blocks/rubber_planks", include_bytes!("../assets/look/blocks/rubber_planks.png")),
    ("blocks/salt_block", include_bytes!("../assets/look/blocks/salt_block.png")),
    ("blocks/salt_path_side", include_bytes!("../assets/look/blocks/salt_path_side.png")),
    ("blocks/salt_path_top", include_bytes!("../assets/look/blocks/salt_path_top.png")),
    ("blocks/sand", include_bytes!("../assets/look/blocks/sand.png")),
    ("blocks/sandstone", include_bytes!("../assets/look/blocks/sandstone.png")),
    ("blocks/sapling", include_bytes!("../assets/look/blocks/sapling.png")),
    ("blocks/snow", include_bytes!("../assets/look/blocks/snow.png")),
    ("blocks/spruce_leaves", include_bytes!("../assets/look/blocks/spruce_leaves.png")),
    ("blocks/spruce_log_side", include_bytes!("../assets/look/blocks/spruce_log_side.png")),
    ("blocks/spruce_log_top", include_bytes!("../assets/look/blocks/spruce_log_top.png")),
    ("blocks/spruce_planks", include_bytes!("../assets/look/blocks/spruce_planks.png")),
    ("blocks/stone", include_bytes!("../assets/look/blocks/stone.png")),
    ("blocks/stone_b", include_bytes!("../assets/look/blocks/stone_b.png")),
    ("blocks/stone_c", include_bytes!("../assets/look/blocks/stone_c.png")),
    ("blocks/tall_grass", include_bytes!("../assets/look/blocks/tall_grass.png")),
    ("blocks/tall_grass_b", include_bytes!("../assets/look/blocks/tall_grass_b.png")),
    ("blocks/tall_grass_c", include_bytes!("../assets/look/blocks/tall_grass_c.png")),
    ("blocks/tilled_soil", include_bytes!("../assets/look/blocks/tilled_soil.png")),
    ("blocks/torch", include_bytes!("../assets/look/blocks/torch.png")),
    ("blocks/track", include_bytes!("../assets/look/blocks/track.png")),
    ("blocks/water", include_bytes!("../assets/look/blocks/water.png")),
    ("blocks/wheat_stage_0", include_bytes!("../assets/look/blocks/wheat_stage_0.png")),
    ("blocks/wheat_stage_1", include_bytes!("../assets/look/blocks/wheat_stage_1.png")),
    ("blocks/wheat_stage_2", include_bytes!("../assets/look/blocks/wheat_stage_2.png")),
    ("blocks/wheat_stage_3", include_bytes!("../assets/look/blocks/wheat_stage_3.png")),
];

/// Variant layers: (base layer, its variant layers). Mirrored in `shader.wgsl`.
pub const VARIANTS: &[(u32, &[u32])] = &[
    (crate::block::TEX_GRASS_TOP, &[23, 24, 25]),
    (crate::block::TEX_DIRT, &[26, 27]),
    (crate::block::TEX_STONE, &[28, 29]),
];

/// Ore overlays: (ore layer, first of its four overlay layers). The shader draws the
/// cell's stone variant, then one of the four overlays (by the cell hash) turned by a
/// quarter turn (also by the hash). The ore's own layer stays a whole tile for items,
/// icons and the map. Mirrored in `shader.wgsl` (`ore_overlay_first`).
pub const ORE_OVERLAYS: &[(u32, u32)] = &[
    (crate::block::TEX_COAL_ORE, 48),
    (crate::block::TEX_IRON_ORE, 52),
    (crate::block::TEX_COPPER_ORE, 56),
    (crate::block::TEX_DIAMOND_ORE, 60),
    (crate::block::TEX_NITRE_ORE, 89),
    (crate::block::TEX_MAGNESIUM_ORE, 150),
    (crate::block::TEX_BRIMSTONE, 201),
];
/// Tall grass tufts: (base layer, its two other drawn tufts). `vs_plant` in
/// `shader.wgsl` picks one per plant from the plant's cell.
pub const TALL_GRASS: (u32, [u32; 2]) = (crate::block::TEX_TALL_GRASS, [64, 65]);
/// Overlays per ore.
pub const ORE_OVERLAY_COUNT: u32 = 4;

thread_local! {
    static CLASSIC: Cell<bool> = const { Cell::new(false) };
}

/// Choose the classic look (true) or the built-in one. Returns whether it changed, so the
/// caller knows to rebuild the atlas.
pub fn set_classic(on: bool) -> bool {
    CLASSIC.with(|c| c.replace(on) != on)
}

/// Whether the classic look is in use: the setting, or `AXENSTAX_CLASSIC_LOOK=1`.
pub fn classic() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("AXENSTAX_CLASSIC_LOOK").is_ok_and(|v| v == "1") {
        return true;
    }
    CLASSIC.with(Cell::get)
}

/// Decode every built-in tile. A tile that fails to decode is skipped with a warning
/// (a test proves none does).
pub fn decoded() -> Vec<crate::texture_registry::DecodedTexture> {
    TILES
        .iter()
        .filter_map(|&(key, png)| match image::load_from_memory(png) {
            Ok(img) => {
                let img = img.to_rgba8();
                let (width, height) = img.dimensions();
                Some(crate::texture_registry::DecodedTexture { key: key.to_string(), rgba: img.into_raw(), width, height })
            }
            Err(e) => {
                log::warn!("built-in look: {key} does not decode: {e}");
                None
            }
        })
        .collect()
}

/// Lay the built-in look over the procedural `layers` (16 x 16), unless the classic look
/// is chosen. Returns the number of layers replaced.
pub fn apply(layers: &mut [Vec<u8>]) -> usize {
    if classic() {
        return 0;
    }
    crate::texture_registry::apply_pack_layers(layers, &decoded())
}

#[cfg(test)]
mod tests;
