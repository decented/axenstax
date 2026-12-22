//! The built-in look (The Look, Spec 03 §3.3): hand-drawn 16 x 16 tiles that replace
//! procedural layers by texture key when the block atlas is built, on every platform.
//!
//! The tiles live in `assets/look/<key>.png` (any texture key: blocks, items, mobs, decor,
//! paint) and are compiled in, so the web build carries them with no fetch. They are
//! applied first, under any texture pack the player picks, through the same
//! [`crate::texture_registry::apply_pack_layers`] a pack uses. A key with no file keeps its
//! procedural tile.
//!
//! Some tiles are variants of the big surfaces (grass top, dirt, stone, sand, gravel, snow,
//! sandstone, pure deepslate, cobblestone; [`VARIANTS`]). The shader picks one per block by
//! a hash of its position (`variant_layer` in `shader.wgsl`), so fields and cliffs show no
//! grid and greedy meshing still merges whole fields. With the classic look the variant
//! layers are copies of their base tile (`texture_gen`), so nothing varies.
//!
//! The full inventory (2026-12-15, [`CLASSIC`]) gave every block that borrowed another
//! block's tile one of its own, in the same way: procedurally a copy of what it drew
//! before, and in the built-in look its drawn tile once the file is there.
//!
//! "Classic look" (a graphics setting, `AXENSTAX_CLASSIC_LOOK=1` for tools) keeps today's
//! procedural tiles. BRIDGE: drop the classic look and its setting one release after the
//! new look ships.

use std::cell::Cell;

mod tiles;
/// Every built-in tile: (texture key, PNG bytes), from `assets/look/<key>.png` (any
/// key path: `blocks/`, `item/`, `entity/`, `decor/`, `paint/`). The list is
/// generated, sorted, by `tools/look/list-tiles.py`; a test holds it to the files.
pub use tiles::TILES;

/// Variant layers: (base layer, its variant layers, which are consecutive). The
/// shader picks the base or one of its variants per block from the cell hash
/// (`variant_run` and `variant_layer` in `shader.wgsl`, which a test holds to this
/// table). Procedurally each variant is a copy of its base ([`CLASSIC`] for the
/// later ones), so the classic look shows no variation.
pub const VARIANTS: &[(u32, &[u32])] = {
    use crate::block::*;
    &[
        (TEX_GRASS_TOP, &[23, 24, 25]),
        (TEX_DIRT, &[26, 27]),
        (TEX_STONE, &[28, 29]),
        (TEX_SAND, &[TEX_SAND_B, TEX_SAND_C]),
        (TEX_GRAVEL, &[TEX_GRAVEL_B, TEX_GRAVEL_C]),
        (TEX_SNOW, &[TEX_SNOW_B]),
        (TEX_SANDSTONE, &[TEX_SANDSTONE_B]),
        (TEX_PURE_DEEPSLATE, &[TEX_PURE_DEEPSLATE_B, TEX_PURE_DEEPSLATE_C]),
        (TEX_COBBLESTONE, &[TEX_COBBLESTONE_B]),
    ]
};

/// How a [`CLASSIC`] layer is made from its source tile procedurally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classic {
    /// A plain copy.
    Copy,
    /// Darkened and a little cooler, as the shader darkened cobblestone into
    /// Cobbled Deepslate (`DEEPSLATE_SHADE`, in linear light) until the block had
    /// its own tile.
    Deepslate,
    /// Ash grey (the texel's luminance times 0.85, in linear light), as the
    /// shader greyed half-grown wheat into the Blighted Crop.
    Blight,
}

impl Classic {
    /// The procedural tile made from `source` (16 x 16 RGBA).
    pub fn bake(self, source: &[u8]) -> Vec<u8> {
        let shade = match self {
            Classic::Copy => return source.to_vec(),
            Classic::Deepslate => [0.42, 0.42, 0.47],
            Classic::Blight => [0.85; 3],
        };
        let mut out = source.to_vec();
        for px in out.as_chunks_mut::<4>().0 {
            let lin = [0, 1, 2].map(|c| srgb_to_linear(px[c]));
            let rgb = match self {
                Classic::Blight => [0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]; 3],
                _ => lin,
            };
            for c in 0..3 {
                px[c] = linear_to_srgb(rgb[c] * shade[c]);
            }
        }
        out
    }
}

fn srgb_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// The full inventory (2026-12-15): (new key, the key whose tile its block drew
/// before, how the procedural tile is made from it). `texture_gen` makes every
/// one from its source, so the classic look is unchanged; the built-in look
/// draws a key from `assets/look/<key>.png` when the file exists, and until then
/// shows its source's built-in tile ([`apply`]), so nothing looks worse while
/// the art arrives.
#[rustfmt::skip]
pub const CLASSIC: &[(&str, &str, Classic)] = &[
    ("blocks/limestone", "blocks/stone", Classic::Copy),
    ("blocks/marble", "blocks/stone", Classic::Copy),
    ("blocks/granite", "blocks/stone", Classic::Copy),
    ("blocks/slate", "blocks/stone", Classic::Copy),
    ("blocks/hay_bale_top", "blocks/stone", Classic::Copy),
    ("blocks/hay_bale_side", "blocks/stone", Classic::Copy),
    ("blocks/bone_block_top", "blocks/stone", Classic::Copy),
    ("blocks/bone_block_side", "blocks/stone", Classic::Copy),
    ("blocks/amethyst_block", "blocks/stone", Classic::Copy),
    ("blocks/obsidian", "blocks/coal_block", Classic::Copy),
    ("blocks/cobbled_deepslate", "blocks/cobblestone", Classic::Deepslate),
    ("blocks/lava", "blocks/furnace_side_lit", Classic::Copy),
    ("blocks/worn_path_top", "blocks/dirt", Classic::Copy),
    ("blocks/sugarcane", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/sugar_beet_stage_0", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/sugar_beet_stage_1", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/sugar_beet_stage_2", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/sugar_beet_stage_3", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/beetroot_stage_0", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/beetroot_stage_1", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/beetroot_stage_2", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/beetroot_stage_3", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_top", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_side", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_stem_0", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_stem_1", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_stem_2", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_stem_3", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/pumpkin_stem_4", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/berry_bush_0", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/berry_bush_1", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/berry_bush_2", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/berry_bush_3", "blocks/wheat_stage_3", Classic::Copy),
    ("blocks/blighted_crop", "blocks/wheat_stage_2", Classic::Blight),
    ("blocks/sapling_birch", "blocks/sapling", Classic::Copy),
    ("blocks/sapling_spruce", "blocks/sapling", Classic::Copy),
    ("blocks/sapling_jungle", "blocks/sapling", Classic::Copy),
    ("blocks/sapling_acacia", "blocks/sapling", Classic::Copy),
    ("blocks/sapling_dark_oak", "blocks/sapling", Classic::Copy),
    ("blocks/sapling_rubber", "blocks/sapling", Classic::Copy),
    ("blocks/sand_b", "blocks/sand", Classic::Copy),
    ("blocks/sand_c", "blocks/sand", Classic::Copy),
    ("blocks/gravel_b", "blocks/gravel", Classic::Copy),
    ("blocks/gravel_c", "blocks/gravel", Classic::Copy),
    ("blocks/snow_b", "blocks/snow", Classic::Copy),
    ("blocks/sandstone_b", "blocks/sandstone", Classic::Copy),
    ("blocks/pure_deepslate_b", "blocks/pure_deepslate", Classic::Copy),
    ("blocks/pure_deepslate_c", "blocks/pure_deepslate", Classic::Copy),
    ("blocks/cobblestone_b", "blocks/cobblestone", Classic::Copy),
    ("blocks/crafting_table_side", "blocks/oak_planks", Classic::Copy),
    ("blocks/mill_top", "blocks/oak_planks", Classic::Copy),
    ("blocks/mill_side", "blocks/oak_planks", Classic::Copy),
    ("blocks/oven_top", "blocks/oak_planks", Classic::Copy),
    ("blocks/oven_front", "blocks/oak_planks", Classic::Copy),
    ("blocks/aging_rack", "blocks/oak_log_side", Classic::Copy),
    ("blocks/bee_hive_top", "blocks/oak_log_top", Classic::Copy),
    ("blocks/bee_hive_side", "blocks/oak_planks", Classic::Copy),
    ("blocks/piston_top", "blocks/oak_planks", Classic::Copy),
    ("blocks/piston_side", "blocks/iron_block", Classic::Copy),
    ("blocks/sticky_piston_top", "blocks/oak_planks", Classic::Copy),
    ("blocks/village_bell", "blocks/cobblestone", Classic::Copy),
    ("blocks/hopper_top", "blocks/furnace_top", Classic::Copy),
    ("blocks/hopper_side", "blocks/furnace_side_unlit", Classic::Copy),
    ("blocks/hearth_top", "blocks/furnace_top", Classic::Copy),
    ("blocks/hearth_side", "blocks/furnace_side_unlit", Classic::Copy),
    ("blocks/bloomery_side", "blocks/furnace_side_unlit", Classic::Copy),
    ("blocks/gas_works_side", "blocks/iron_block", Classic::Copy),
    ("blocks/stone_mill_top", "blocks/iron_block", Classic::Copy),
    ("blocks/stone_mill_side", "blocks/cobblestone", Classic::Copy),
    ("blocks/gate_arch", "blocks/cobblestone", Classic::Copy),
    ("blocks/commons_stone_top", "blocks/grass_top", Classic::Copy),
    ("blocks/commons_stone_side", "blocks/cobblestone", Classic::Copy),
    ("blocks/commons_shelf_side", "blocks/crafting_table_top", Classic::Copy),
    ("blocks/keystone", "blocks/sandstone", Classic::Copy),
    ("blocks/cornerstone_side", "blocks/stone", Classic::Copy),
    ("blocks/ribbon", "decor/banner/red", Classic::Copy),
    ("blocks/sawmill_top", "blocks/oak_log_top", Classic::Copy),
    ("blocks/sawmill_side", "blocks/oak_log_side", Classic::Copy),
    ("blocks/bloomery_top", "blocks/furnace_top", Classic::Copy),
    ("blocks/oak_door_top", "blocks/oak_planks", Classic::Copy),
    ("blocks/oak_door_bottom", "blocks/oak_planks", Classic::Copy),
    ("blocks/oak_trapdoor", "blocks/oak_planks", Classic::Copy),
    ("blocks/birch_door_top", "blocks/birch_planks", Classic::Copy),
    ("blocks/birch_door_bottom", "blocks/birch_planks", Classic::Copy),
    ("blocks/birch_trapdoor", "blocks/birch_planks", Classic::Copy),
    ("blocks/spruce_door_top", "blocks/spruce_planks", Classic::Copy),
    ("blocks/spruce_door_bottom", "blocks/spruce_planks", Classic::Copy),
    ("blocks/spruce_trapdoor", "blocks/spruce_planks", Classic::Copy),
    ("blocks/jungle_door_top", "blocks/jungle_planks", Classic::Copy),
    ("blocks/jungle_door_bottom", "blocks/jungle_planks", Classic::Copy),
    ("blocks/jungle_trapdoor", "blocks/jungle_planks", Classic::Copy),
    ("blocks/acacia_door_top", "blocks/acacia_planks", Classic::Copy),
    ("blocks/acacia_door_bottom", "blocks/acacia_planks", Classic::Copy),
    ("blocks/acacia_trapdoor", "blocks/acacia_planks", Classic::Copy),
    ("blocks/dark_oak_door_top", "blocks/dark_oak_planks", Classic::Copy),
    ("blocks/dark_oak_door_bottom", "blocks/dark_oak_planks", Classic::Copy),
    ("blocks/dark_oak_trapdoor", "blocks/dark_oak_planks", Classic::Copy),
    ("blocks/rubber_door_top", "blocks/rubber_planks", Classic::Copy),
    ("blocks/rubber_door_bottom", "blocks/rubber_planks", Classic::Copy),
    ("blocks/rubber_trapdoor", "blocks/rubber_planks", Classic::Copy),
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
    static CLASSIC_LOOK: Cell<bool> = const { Cell::new(false) };
}

/// Choose the classic look (true) or the built-in one. Returns whether it changed, so the
/// caller knows to rebuild the atlas.
pub fn set_classic(on: bool) -> bool {
    CLASSIC_LOOK.with(|c| c.replace(on) != on)
}

/// Whether the classic look is in use: the setting, or `AXENSTAX_CLASSIC_LOOK=1`.
pub fn classic() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("AXENSTAX_CLASSIC_LOOK").is_ok_and(|v| v == "1") {
        return true;
    }
    CLASSIC_LOOK.with(Cell::get)
}

/// Decode every built-in tile. A tile that fails to decode is skipped with a warning
/// (a test proves none does).
pub fn decoded() -> Vec<crate::texture_registry::DecodedTexture> {
    TILES
        .iter()
        .filter_map(|&(key, png)| match image::load_from_memory(png) {
            Ok(img) => {
                let mut img = img.to_rgba8();
                if key == "blocks/birch_log_side" {
                    // Cool only the pale bark. Preserve the dark lenticels,
                    // the pixel pattern, end grain and user-supplied packs.
                    for pixel in img.pixels_mut() {
                        if pixel[1] >= 135 {
                            let white = pixel[0].saturating_add(12);
                            pixel[0] = white;
                            pixel[1] = white;
                            pixel[2] = white.saturating_sub(3);
                        }
                    }
                }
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
    let n = crate::texture_registry::apply_pack_layers(layers, &decoded());
    // A full-inventory key with no tile yet shows its source's built-in tile (made
    // the way its procedural tile is), not the procedural one, so a block whose art
    // has not arrived looks as it did in this look before.
    for &(key, source, how) in CLASSIC {
        if TILES.iter().any(|&(k, _)| k == key) || !TILES.iter().any(|&(k, _)| k == source) {
            continue;
        }
        let (Some(to), Some(from)) =
            (crate::texture_registry::texture_index(key), crate::texture_registry::texture_index(source))
        else {
            continue;
        };
        if let (Some(t), Some(f)) = (layers.get(to as usize), layers.get(from as usize))
            && t.len() == f.len()
        {
            layers[to as usize] = how.bake(&layers[from as usize]);
        }
    }
    n
}

#[cfg(test)]
mod tests;
