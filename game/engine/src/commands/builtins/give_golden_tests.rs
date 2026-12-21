//! Golden test for the `/give` vocabulary: every name `/give` accepts, and the
//! item it resolves to.
//!
//! The rows below were extracted by script from the match arms in `give.rs`
//! before they became name tables, so they say what `/give` did, not what the
//! tables now say. Expected values are written as constants, never computed
//! with the lookup under test. Cross-table shadowing is part of the contract
//! and is pinned as it was: a block wins over a tool, a bow-type tool and a
//! material, so `cable`, `copper_cable` and `nitre` give the BLOCK, and the
//! `CopperCable` material is reached only as `coppercable`.

use super::give::resolve_item;
use crate::block::{self, BlockId};
use crate::building_variants::{self, VShape};
use crate::crafting::{Tool, ToolMaterial, ToolType};
use crate::item::{Item, MaterialId};

enum Expect {
    Block(BlockId),
    /// (material row in `building_variants`, shape).
    Variant(usize, VShape),
    Tool(ToolType, ToolMaterial),
    Material(MaterialId),
    DebugPlan,
    HutPlan,
    StationPlan,
    BookAndQuill,
}

// GENERATED from the match arms of give.rs at the commit before the name tables were introduced.
// Pins every name `/give` accepted, and what it resolved to. Do not edit by hand: a changed row means
// `/give` changed behaviour.

const GOLDEN: &[(&str, Expect)] = &[
    ("stone", Expect::Block(block::STONE)),
    ("dirt", Expect::Block(block::DIRT)),
    ("grass", Expect::Block(block::GRASS)),
    ("bedrock", Expect::Block(block::BEDROCK)),
    ("sand", Expect::Block(block::SAND)),
    ("water", Expect::Block(block::WATER)),
    ("lava", Expect::Block(block::LAVA)),
    ("oak_log", Expect::Block(block::OAK_LOG)),
    ("log", Expect::Block(block::OAK_LOG)),
    ("oak_leaves", Expect::Block(block::OAK_LEAVES)),
    ("leaves", Expect::Block(block::OAK_LEAVES)),
    ("oak_planks", Expect::Block(block::OAK_PLANKS)),
    ("planks", Expect::Block(block::OAK_PLANKS)),
    ("cobblestone", Expect::Block(block::COBBLESTONE)),
    ("cobble", Expect::Block(block::COBBLESTONE)),
    ("gravel", Expect::Block(block::GRAVEL)),
    ("sandstone", Expect::Block(block::SANDSTONE)),
    ("snow", Expect::Block(block::SNOW)),
    ("crafting_table", Expect::Block(block::CRAFTING_TABLE)),
    ("workbench", Expect::Block(block::CRAFTING_TABLE)),
    ("bed", Expect::Block(block::BED)),
    ("coal_ore", Expect::Block(block::COAL_ORE)),
    ("iron_ore", Expect::Block(block::IRON_ORE)),
    ("diamond_ore", Expect::Block(block::DIAMOND_ORE)),
    ("copper_ore", Expect::Block(block::COPPER_ORE)),
    ("copper", Expect::Block(block::COPPER_ORE)),
    ("glass", Expect::Block(block::GLASS)),
    ("coal_block", Expect::Block(block::COAL_BLOCK)),
    ("coalblock", Expect::Block(block::COAL_BLOCK)),
    ("iron_block", Expect::Block(block::IRON_BLOCK)),
    ("ironblock", Expect::Block(block::IRON_BLOCK)),
    ("diamond_block", Expect::Block(block::DIAMOND_BLOCK)),
    ("diamondblock", Expect::Block(block::DIAMOND_BLOCK)),
    ("torch", Expect::Block(block::TORCH)),
    ("chest", Expect::Block(block::CHEST)),
    ("track", Expect::Block(crate::rail::TRACK)),
    ("rail", Expect::Block(crate::rail::TRACK)),
    ("tall_grass", Expect::Block(block::TALL_GRASS)),
    ("tallgrass", Expect::Block(block::TALL_GRASS)),
    ("tilled_soil", Expect::Block(block::TILLED_SOIL)),
    ("tilledsoil", Expect::Block(block::TILLED_SOIL)),
    ("farmland", Expect::Block(block::TILLED_SOIL)),
    ("wheat_stage_0", Expect::Block(block::WHEAT_STAGE_0)),
    ("wheat_sprout", Expect::Block(block::WHEAT_STAGE_0)),
    ("wheat_stage_1", Expect::Block(block::WHEAT_STAGE_1)),
    ("wheat_stage_2", Expect::Block(block::WHEAT_STAGE_2)),
    ("wheat_stage_3", Expect::Block(block::WHEAT_STAGE_3)),
    ("wheat_mature", Expect::Block(block::WHEAT_STAGE_3)),
    ("carrot_stage_0", Expect::Block(block::CARROT_STAGE_0)),
    ("carrot_sprout", Expect::Block(block::CARROT_STAGE_0)),
    ("carrot_stage_1", Expect::Block(block::CARROT_STAGE_1)),
    ("carrot_stage_2", Expect::Block(block::CARROT_STAGE_2)),
    ("carrot_stage_3", Expect::Block(block::CARROT_STAGE_3)),
    ("carrot_mature", Expect::Block(block::CARROT_STAGE_3)),
    ("potato_stage_0", Expect::Block(block::POTATO_STAGE_0)),
    ("potato_sprout", Expect::Block(block::POTATO_STAGE_0)),
    ("potato_stage_1", Expect::Block(block::POTATO_STAGE_1)),
    ("potato_stage_2", Expect::Block(block::POTATO_STAGE_2)),
    ("potato_stage_3", Expect::Block(block::POTATO_STAGE_3)),
    ("potato_mature", Expect::Block(block::POTATO_STAGE_3)),
    ("campfire", Expect::Block(block::CAMPFIRE_UNLIT)),
    ("camp_fire", Expect::Block(block::CAMPFIRE_UNLIT)),
    ("campfire_unlit", Expect::Block(block::CAMPFIRE_UNLIT)),
    ("campfire_lit", Expect::Block(block::CAMPFIRE)),
    ("lit_campfire", Expect::Block(block::CAMPFIRE)),
    ("campfire_smoke", Expect::Block(block::CAMPFIRE_SMOKE)),
    ("smoke", Expect::Block(block::CAMPFIRE_SMOKE)),
    ("corn_stage_0", Expect::Block(block::CORN_STAGE_0)),
    ("corn_sprout", Expect::Block(block::CORN_STAGE_0)),
    ("corn_stage_1", Expect::Block(block::CORN_STAGE_1)),
    ("corn_stage_2", Expect::Block(block::CORN_STAGE_2)),
    ("corn_stage_3", Expect::Block(block::CORN_STAGE_3)),
    ("corn_mature", Expect::Block(block::CORN_STAGE_3)),
    ("drying_rack", Expect::Block(block::DRYING_RACK)),
    ("dryingrack", Expect::Block(block::DRYING_RACK)),
    ("rack", Expect::Block(block::DRYING_RACK)),
    ("papyrus_stage_0", Expect::Block(block::PAPYRUS_STAGE_0)),
    ("papyrus_sprout", Expect::Block(block::PAPYRUS_STAGE_0)),
    ("papyrus_stage_1", Expect::Block(block::PAPYRUS_STAGE_1)),
    ("papyrus_stage_2", Expect::Block(block::PAPYRUS_STAGE_2)),
    ("papyrus_stage_3", Expect::Block(block::PAPYRUS_STAGE_3)),
    ("papyrus_mature", Expect::Block(block::PAPYRUS_STAGE_3)),
    ("blueprint_paper", Expect::Block(block::BLUEPRINT_PAPER)),
    ("tile", Expect::Block(block::BLUEPRINT_PAPER)),
    ("plan_scroll", Expect::Block(block::BLUEPRINT_PAPER)),
    ("scroll", Expect::Block(block::BLUEPRINT_PAPER)),
    ("construction_anchor", Expect::Block(block::CONSTRUCTION_ANCHOR)),
    ("anchor", Expect::Block(block::CONSTRUCTION_ANCHOR)),
    ("foundation_stone", Expect::Block(block::CONSTRUCTION_ANCHOR)),
    ("architect_plaque", Expect::Block(block::ARCHITECT_PLAQUE)),
    ("plaque", Expect::Block(block::ARCHITECT_PLAQUE)),
    ("masons_mark", Expect::Block(block::ARCHITECT_PLAQUE)),
    ("mark", Expect::Block(block::ARCHITECT_PLAQUE)),
    ("hay_bale", Expect::Block(block::HAY_BALE)),
    ("hay_rick", Expect::Block(block::HAY_BALE)),
    ("hay", Expect::Block(block::HAY_BALE)),
    ("bone_block", Expect::Block(block::BONE_BLOCK)),
    ("bone_cairn", Expect::Block(block::BONE_BLOCK)),
    ("amethyst_block", Expect::Block(block::AMETHYST_BLOCK)),
    ("amethyst_cluster", Expect::Block(block::AMETHYST_BLOCK)),
    ("amethyst", Expect::Block(block::AMETHYST_BLOCK)),
    ("sugarcane", Expect::Block(block::SUGARCANE)),
    ("sugar_cane", Expect::Block(block::SUGARCANE)),
    ("cane", Expect::Block(block::SUGARCANE)),
    ("vendor_block", Expect::Block(block::VENDOR_BLOCK)),
    ("market_stall", Expect::Block(block::VENDOR_BLOCK)),
    ("stall", Expect::Block(block::VENDOR_BLOCK)),
    ("drafting_table", Expect::Block(block::DRAFTING_TABLE)),
    ("drafting_bench", Expect::Block(block::DRAFTING_TABLE)),
    ("drafting", Expect::Block(block::DRAFTING_TABLE)),
    ("rock_salt", Expect::Block(block::ROCK_SALT)),
    ("rocksalt", Expect::Block(block::ROCK_SALT)),
    ("salt_ore", Expect::Block(block::ROCK_SALT)),
    ("salt_lick", Expect::Block(block::SALT_LICK)),
    ("saltlick", Expect::Block(block::SALT_LICK)),
    ("salt_lamp", Expect::Block(block::SALT_LAMP)),
    ("saltlamp", Expect::Block(block::SALT_LAMP)),
    ("salt_block", Expect::Block(block::SALT_BLOCK)),
    ("saltblock", Expect::Block(block::SALT_BLOCK)),
    ("salt_path", Expect::Block(block::SALT_PATH)),
    ("saltpath", Expect::Block(block::SALT_PATH)),
    ("rubber_log", Expect::Block(block::RUBBER_LOG)),
    ("rubberlog", Expect::Block(block::RUBBER_LOG)),
    ("rubber_planks", Expect::Block(block::RUBBER_PLANKS)),
    ("rubberplanks", Expect::Block(block::RUBBER_PLANKS)),
    ("rubber_leaves", Expect::Block(block::RUBBER_LEAVES)),
    ("rubberleaves", Expect::Block(block::RUBBER_LEAVES)),
    ("rubber_log_tapped", Expect::Block(block::RUBBER_LOG_TAPPED)),
    ("rubberlogtapped", Expect::Block(block::RUBBER_LOG_TAPPED)),
    ("tapped_log", Expect::Block(block::RUBBER_LOG_TAPPED)),
    ("fence_post", Expect::Block(block::FENCE_POST)),
    ("fencepost", Expect::Block(block::FENCE_POST)),
    ("fence", Expect::Block(block::FENCE_POST)),
    ("post", Expect::Block(block::FENCE_POST)),
    ("oak_fence_post", Expect::Block(block::OAK_FENCE_POST)),
    ("oakfencepost", Expect::Block(block::OAK_FENCE_POST)),
    ("birch_fence_post", Expect::Block(block::BIRCH_FENCE_POST)),
    ("birchfencepost", Expect::Block(block::BIRCH_FENCE_POST)),
    ("spruce_fence_post", Expect::Block(block::SPRUCE_FENCE_POST)),
    ("sprucefencepost", Expect::Block(block::SPRUCE_FENCE_POST)),
    ("jungle_fence_post", Expect::Block(block::JUNGLE_FENCE_POST)),
    ("junglefencepost", Expect::Block(block::JUNGLE_FENCE_POST)),
    ("acacia_fence_post", Expect::Block(block::ACACIA_FENCE_POST)),
    ("acaciafencepost", Expect::Block(block::ACACIA_FENCE_POST)),
    ("dark_oak_fence_post", Expect::Block(block::DARK_OAK_FENCE_POST)),
    ("darkoakfencepost", Expect::Block(block::DARK_OAK_FENCE_POST)),
    ("rubber_fence_post", Expect::Block(block::RUBBER_FENCE_POST)),
    ("rubberfencepost", Expect::Block(block::RUBBER_FENCE_POST)),
    ("tent", Expect::Block(block::TENT)),
    ("cyanotype_print", Expect::Block(block::CYANOTYPE_PRINT)),
    ("cyanotypeprint", Expect::Block(block::CYANOTYPE_PRINT)),
    ("cyanotype", Expect::Block(block::CYANOTYPE_PRINT)),
    ("print", Expect::Block(block::CYANOTYPE_PRINT)),
    ("cable", Expect::Block(block::CABLE)),
    ("wire", Expect::Block(block::CABLE)),
    ("copper_cable", Expect::Block(block::CABLE)),
    ("lamp", Expect::Block(block::ELECTRIC_LAMP)),
    ("electric_lamp", Expect::Block(block::ELECTRIC_LAMP)),
    ("electriclamp", Expect::Block(block::ELECTRIC_LAMP)),
    ("lever", Expect::Block(block::LEVER)),
    ("button", Expect::Block(block::BUTTON)),
    ("pressure_plate", Expect::Block(block::PRESSURE_PLATE)),
    ("pressureplate", Expect::Block(block::PRESSURE_PLATE)),
    ("plate", Expect::Block(block::PRESSURE_PLATE)),
    ("logic_gate", Expect::Block(block::LOGIC_GATE)),
    ("logicgate", Expect::Block(block::LOGIC_GATE)),
    ("gate", Expect::Block(block::LOGIC_GATE)),
    ("hand_crank", Expect::Block(block::HAND_CRANK)),
    ("handcrank", Expect::Block(block::HAND_CRANK)),
    ("crank", Expect::Block(block::HAND_CRANK)),
    ("steam_generator", Expect::Block(block::STEAM_GENERATOR)),
    ("steamgenerator", Expect::Block(block::STEAM_GENERATOR)),
    ("generator", Expect::Block(block::STEAM_GENERATOR)),
    ("battery", Expect::Block(block::BATTERY)),
    ("accumulator", Expect::Block(block::BATTERY)),
    ("water_wheel", Expect::Block(block::WATER_WHEEL)),
    ("waterwheel", Expect::Block(block::WATER_WHEEL)),
    ("wheel", Expect::Block(block::WATER_WHEEL)),
    ("wind_turbine", Expect::Block(block::WINDMILL)),
    ("windturbine", Expect::Block(block::WINDMILL)),
    ("turbine", Expect::Block(block::WINDMILL)),
    ("windmill", Expect::Block(block::WINDMILL)),
    ("wind_mill", Expect::Block(block::WINDMILL)),
    ("beam_sensor", Expect::Block(block::BEAM_SENSOR)),
    ("beamsensor", Expect::Block(block::BEAM_SENSOR)),
    ("beam", Expect::Block(block::BEAM_SENSOR)),
    ("mirror", Expect::Block(block::MIRROR)),
    ("motion_sensor", Expect::Block(block::MOTION_SENSOR)),
    ("motionsensor", Expect::Block(block::MOTION_SENSOR)),
    ("motion", Expect::Block(block::MOTION_SENSOR)),
    ("brimstone", Expect::Block(block::BRIMSTONE)),
    ("sulphur_ore", Expect::Block(block::BRIMSTONE)),
    ("sulfur_ore", Expect::Block(block::BRIMSTONE)),
    ("nitre_ore", Expect::Block(block::NITRE_ORE)),
    ("niter_ore", Expect::Block(block::NITRE_ORE)),
    ("nitre", Expect::Block(block::NITRE_ORE)),
    ("composter", Expect::Block(block::COMPOSTER)),
    ("blasting_keg", Expect::Block(block::BLASTING_KEG)),
    ("keg", Expect::Block(block::BLASTING_KEG)),
    ("explosive_keg", Expect::Block(block::BLASTING_KEG)),
    ("plunger_detonator", Expect::Block(block::PLUNGER_DETONATOR)),
    ("plunger", Expect::Block(block::PLUNGER_DETONATOR)),
    ("detonator", Expect::Block(block::PLUNGER_DETONATOR)),
    ("stone_slab", Expect::Block(block::STONE_SLAB)),
    ("slab", Expect::Block(block::STONE_SLAB)),
    ("stone_stairs", Expect::Block(block::STONE_STAIRS)),
    ("stairs", Expect::Block(block::STONE_STAIRS)),
    ("oak_fence_gate", Expect::Block(block::OAK_FENCE_GATE)),
    ("fence_gate", Expect::Block(block::OAK_FENCE_GATE)),
    ("oak_trapdoor", Expect::Block(block::OAK_TRAPDOOR)),
    ("trapdoor", Expect::Block(block::OAK_TRAPDOOR)),
    ("glass_pane", Expect::Block(block::GLASS_PANE)),
    ("pane", Expect::Block(block::GLASS_PANE)),
    ("iron_bars", Expect::Block(block::IRON_BARS)),
    ("bars", Expect::Block(block::IRON_BARS)),
    ("oak_door", Expect::Block(block::OAK_DOOR)),
    ("door", Expect::Block(block::OAK_DOOR)),
    ("cobblestone_wall", Expect::Block(block::COBBLESTONE_WALL)),
    ("cobble_wall", Expect::Block(block::COBBLESTONE_WALL)),
    ("wall", Expect::Block(block::COBBLESTONE_WALL)),
    ("oak_sign", Expect::Block(block::OAK_SIGN)),
    ("sign", Expect::Block(block::OAK_SIGN)),
    ("item_frame", Expect::Block(block::ITEM_FRAME)),
    ("frame", Expect::Block(block::ITEM_FRAME)),
    ("feast_table", Expect::Block(block::FEAST_TABLE)),
    ("feasttable", Expect::Block(block::FEAST_TABLE)),
    ("feast", Expect::Block(block::FEAST_TABLE)),
    ("commons_stone", Expect::Block(block::COMMONS_STONE)),
    ("commonsstone", Expect::Block(block::COMMONS_STONE)),
    ("commons", Expect::Block(block::COMMONS_STONE)),
    ("commons_shelf", Expect::Block(block::COMMONS_SHELF)),
    ("commonsshelf", Expect::Block(block::COMMONS_SHELF)),
    ("shelf", Expect::Block(block::COMMONS_SHELF)),
    ("site_board", Expect::Block(block::SITE_BOARD)),
    ("siteboard", Expect::Block(block::SITE_BOARD)),
    ("hearth", Expect::Block(block::HEARTH)),
    ("sawmill", Expect::Block(block::SAWMILL)),
    ("stone_mill", Expect::Block(block::STONE_MILL)),
    ("stonemill", Expect::Block(block::STONE_MILL)),
    ("bloomery", Expect::Block(block::BLOOMERY)),
    ("gas_works", Expect::Block(block::GAS_WORKS)),
    ("gasworks", Expect::Block(block::GAS_WORKS)),
    ("cornerstone", Expect::Block(block::WORK_STONE)),
    ("work_stone", Expect::Block(block::WORK_STONE)),
    ("keystone", Expect::Block(block::WORK_KEYSTONE)),
    ("work_keystone", Expect::Block(block::WORK_KEYSTONE)),
    ("gate_arch", Expect::Block(block::GATE_ARCH)),
    ("arch", Expect::Block(block::GATE_ARCH)),
    ("signal_lamp", Expect::Block(block::SIGNAL_LAMP)),
    ("furnace", Expect::Block(block::FURNACE)),
    ("furnace_lit", Expect::Block(block::FURNACE_LIT)),
    ("lit_furnace", Expect::Block(block::FURNACE_LIT)),
    ("piston", Expect::Block(block::PISTON)),
    ("sticky_piston", Expect::Block(block::STICKY_PISTON)),
    ("stickypiston", Expect::Block(block::STICKY_PISTON)),
    ("oak_slab", Expect::Variant(0, VShape::Slab)),
    ("oak_stairs", Expect::Variant(0, VShape::Stairs)),
    ("oak_gate", Expect::Variant(0, VShape::FenceGate)),
    ("birch_slab", Expect::Variant(1, VShape::Slab)),
    ("birch_stairs", Expect::Variant(1, VShape::Stairs)),
    ("birch_door", Expect::Variant(1, VShape::Door)),
    ("birch_trapdoor", Expect::Variant(1, VShape::Trapdoor)),
    ("birch_fence_gate", Expect::Variant(1, VShape::FenceGate)),
    ("birch_gate", Expect::Variant(1, VShape::FenceGate)),
    ("spruce_slab", Expect::Variant(2, VShape::Slab)),
    ("spruce_stairs", Expect::Variant(2, VShape::Stairs)),
    ("spruce_door", Expect::Variant(2, VShape::Door)),
    ("spruce_trapdoor", Expect::Variant(2, VShape::Trapdoor)),
    ("spruce_fence_gate", Expect::Variant(2, VShape::FenceGate)),
    ("spruce_gate", Expect::Variant(2, VShape::FenceGate)),
    ("jungle_slab", Expect::Variant(3, VShape::Slab)),
    ("jungle_stairs", Expect::Variant(3, VShape::Stairs)),
    ("jungle_door", Expect::Variant(3, VShape::Door)),
    ("jungle_trapdoor", Expect::Variant(3, VShape::Trapdoor)),
    ("jungle_fence_gate", Expect::Variant(3, VShape::FenceGate)),
    ("jungle_gate", Expect::Variant(3, VShape::FenceGate)),
    ("acacia_slab", Expect::Variant(4, VShape::Slab)),
    ("acacia_stairs", Expect::Variant(4, VShape::Stairs)),
    ("acacia_door", Expect::Variant(4, VShape::Door)),
    ("acacia_trapdoor", Expect::Variant(4, VShape::Trapdoor)),
    ("acacia_fence_gate", Expect::Variant(4, VShape::FenceGate)),
    ("acacia_gate", Expect::Variant(4, VShape::FenceGate)),
    ("dark_oak_slab", Expect::Variant(5, VShape::Slab)),
    ("dark_oak_stairs", Expect::Variant(5, VShape::Stairs)),
    ("dark_oak_door", Expect::Variant(5, VShape::Door)),
    ("dark_oak_trapdoor", Expect::Variant(5, VShape::Trapdoor)),
    ("dark_oak_fence_gate", Expect::Variant(5, VShape::FenceGate)),
    ("dark_oak_gate", Expect::Variant(5, VShape::FenceGate)),
    ("rubber_slab", Expect::Variant(6, VShape::Slab)),
    ("rubber_stairs", Expect::Variant(6, VShape::Stairs)),
    ("rubber_door", Expect::Variant(6, VShape::Door)),
    ("rubber_trapdoor", Expect::Variant(6, VShape::Trapdoor)),
    ("rubber_fence_gate", Expect::Variant(6, VShape::FenceGate)),
    ("rubber_gate", Expect::Variant(6, VShape::FenceGate)),
    ("stone_wall", Expect::Variant(7, VShape::Wall)),
    ("cobblestone_slab", Expect::Variant(8, VShape::Slab)),
    ("cobblestone_stairs", Expect::Variant(8, VShape::Stairs)),
    ("sandstone_slab", Expect::Variant(9, VShape::Slab)),
    ("sandstone_stairs", Expect::Variant(9, VShape::Stairs)),
    ("sandstone_wall", Expect::Variant(9, VShape::Wall)),
    ("granite_slab", Expect::Variant(10, VShape::Slab)),
    ("granite_stairs", Expect::Variant(10, VShape::Stairs)),
    ("granite_wall", Expect::Variant(10, VShape::Wall)),
    ("marble_slab", Expect::Variant(11, VShape::Slab)),
    ("marble_stairs", Expect::Variant(11, VShape::Stairs)),
    ("marble_wall", Expect::Variant(11, VShape::Wall)),
    ("limestone_slab", Expect::Variant(12, VShape::Slab)),
    ("limestone_stairs", Expect::Variant(12, VShape::Stairs)),
    ("limestone_wall", Expect::Variant(12, VShape::Wall)),
    ("slate_slab", Expect::Variant(13, VShape::Slab)),
    ("slate_stairs", Expect::Variant(13, VShape::Stairs)),
    ("slate_wall", Expect::Variant(13, VShape::Wall)),
    ("deepslate_slab", Expect::Variant(14, VShape::Slab)),
    ("deepslate_stairs", Expect::Variant(14, VShape::Stairs)),
    ("deepslate_wall", Expect::Variant(14, VShape::Wall)),
    ("wood_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Wood)),
    ("wood_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Wood)),
    ("wood_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Wood)),
    ("wood_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Wood)),
    ("wood_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Wood)),
    ("wood_scythe", Expect::Tool(ToolType::Scythe, ToolMaterial::Wood)),
    ("wooden_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Wood)),
    ("wooden_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Wood)),
    ("wooden_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Wood)),
    ("wooden_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Wood)),
    ("wooden_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Wood)),
    ("wooden_scythe", Expect::Tool(ToolType::Scythe, ToolMaterial::Wood)),
    ("stone_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Stone)),
    ("stone_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Stone)),
    ("stone_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Stone)),
    ("stone_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Stone)),
    ("stone_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Stone)),
    ("iron_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Iron)),
    ("iron_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Iron)),
    ("iron_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Iron)),
    ("iron_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Iron)),
    ("iron_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Iron)),
    ("iron_scythe", Expect::Tool(ToolType::Scythe, ToolMaterial::Iron)),
    ("diamond_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Diamond)),
    ("diamond_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Diamond)),
    ("diamond_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Diamond)),
    ("diamond_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Diamond)),
    ("diamond_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Diamond)),
    ("satori_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Satori)),
    ("satori_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Satori)),
    ("satori_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Satori)),
    ("satori_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Satori)),
    ("satori_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Satori)),
    ("orange_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Satori)),
    ("orange_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Satori)),
    ("orange_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Satori)),
    ("orange_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Satori)),
    ("orange_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Satori)),
    ("orange_gem_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Satori)),
    ("orange_gem_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Satori)),
    ("orange_gem_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Satori)),
    ("orange_gem_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Satori)),
    ("orange_gem_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Satori)),
    ("orangegem_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Satori)),
    ("orangegem_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Satori)),
    ("orangegem_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Satori)),
    ("orangegem_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Satori)),
    ("orangegem_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Satori)),
    ("gem_pickaxe", Expect::Tool(ToolType::Pickaxe, ToolMaterial::Satori)),
    ("gem_axe", Expect::Tool(ToolType::Axe, ToolMaterial::Satori)),
    ("gem_sword", Expect::Tool(ToolType::Sword, ToolMaterial::Satori)),
    ("gem_shovel", Expect::Tool(ToolType::Shovel, ToolMaterial::Satori)),
    ("gem_hoe", Expect::Tool(ToolType::Hoe, ToolMaterial::Satori)),
    ("bow", Expect::Tool(ToolType::Bow, ToolMaterial::Wood)),
    ("flint_and_steel", Expect::Tool(ToolType::FlintAndSteel, ToolMaterial::Iron)),
    ("flintandsteel", Expect::Tool(ToolType::FlintAndSteel, ToolMaterial::Iron)),
    ("lighter", Expect::Tool(ToolType::FlintAndSteel, ToolMaterial::Iron)),
    ("slingshot", Expect::Tool(ToolType::Slingshot, ToolMaterial::Wood)),
    ("sling", Expect::Tool(ToolType::Slingshot, ToolMaterial::Wood)),
    ("shield", Expect::Tool(ToolType::Shield, ToolMaterial::Wood)),
    ("spyglass", Expect::Tool(ToolType::Spyglass, ToolMaterial::Wood)),
    ("telescope", Expect::Tool(ToolType::Spyglass, ToolMaterial::Wood)),
    ("grappling_hook", Expect::Tool(ToolType::GrapplingHook, ToolMaterial::Wood)),
    ("grapple", Expect::Tool(ToolType::GrapplingHook, ToolMaterial::Wood)),
    ("eraser", Expect::Tool(ToolType::Eraser, ToolMaterial::Wood)),
    ("rubber_eraser", Expect::Tool(ToolType::Eraser, ToolMaterial::Wood)),
    ("drafting_stamp", Expect::Tool(ToolType::DraftingStamp, ToolMaterial::Wood)),
    ("stamp", Expect::Tool(ToolType::DraftingStamp, ToolMaterial::Wood)),
    ("fishing_rod", Expect::Tool(ToolType::FishingRod, ToolMaterial::Wood)),
    ("fishingrod", Expect::Tool(ToolType::FishingRod, ToolMaterial::Wood)),
    ("rod", Expect::Tool(ToolType::FishingRod, ToolMaterial::Wood)),
    ("shears", Expect::Tool(ToolType::Shears, ToolMaterial::Iron)),
    ("bellows", Expect::Material(MaterialId::Bellows)),
    ("sulphur", Expect::Material(MaterialId::Sulphur)),
    ("sulfur", Expect::Material(MaterialId::Sulphur)),
    ("saltpetre", Expect::Material(MaterialId::Saltpetre)),
    ("saltpeter", Expect::Material(MaterialId::Saltpetre)),
    ("niter", Expect::Material(MaterialId::Saltpetre)),
    ("black_powder", Expect::Material(MaterialId::BlackPowder)),
    ("blackpowder", Expect::Material(MaterialId::BlackPowder)),
    ("gunpowder", Expect::Material(MaterialId::BlackPowder)),
    ("compost", Expect::Material(MaterialId::Compost)),
    ("magnesium", Expect::Material(MaterialId::Magnesium)),
    ("fertiliser", Expect::Material(MaterialId::Fertiliser)),
    ("fertilizer", Expect::Material(MaterialId::Fertiliser)),
    ("sparkler", Expect::Material(MaterialId::Sparkler)),
    ("flare", Expect::Material(MaterialId::Flare)),
    ("magnesium_firestarter", Expect::Material(MaterialId::MagnesiumFirestarter)),
    ("firestarter", Expect::Material(MaterialId::MagnesiumFirestarter)),
    ("fire_starter", Expect::Material(MaterialId::MagnesiumFirestarter)),
    ("bucket", Expect::Material(MaterialId::Bucket)),
    ("empty_bucket", Expect::Material(MaterialId::Bucket)),
    ("water_bucket", Expect::Material(MaterialId::WaterBucket)),
    ("waterbucket", Expect::Material(MaterialId::WaterBucket)),
    ("lava_bucket", Expect::Material(MaterialId::LavaBucket)),
    ("lavabucket", Expect::Material(MaterialId::LavaBucket)),
    ("stick", Expect::Material(MaterialId::Stick)),
    ("leather", Expect::Material(MaterialId::Leather)),
    ("feather", Expect::Material(MaterialId::Feather)),
    ("wool", Expect::Material(MaterialId::Wool)),
    ("bone", Expect::Material(MaterialId::Bone)),
    ("raw_beef", Expect::Material(MaterialId::RawBeef)),
    ("rawbeef", Expect::Material(MaterialId::RawBeef)),
    ("beef", Expect::Material(MaterialId::RawBeef)),
    ("raw_porkchop", Expect::Material(MaterialId::RawPorkchop)),
    ("rawporkchop", Expect::Material(MaterialId::RawPorkchop)),
    ("porkchop", Expect::Material(MaterialId::RawPorkchop)),
    ("raw_chicken", Expect::Material(MaterialId::RawChicken)),
    ("rawchicken", Expect::Material(MaterialId::RawChicken)),
    ("raw_mutton", Expect::Material(MaterialId::RawMutton)),
    ("rawmutton", Expect::Material(MaterialId::RawMutton)),
    ("mutton", Expect::Material(MaterialId::RawMutton)),
    ("raw_fish", Expect::Material(MaterialId::RawFish)),
    ("rawfish", Expect::Material(MaterialId::RawFish)),
    ("berries", Expect::Material(MaterialId::Berries)),
    ("berry", Expect::Material(MaterialId::Berries)),
    ("string", Expect::Material(MaterialId::String)),
    ("bonemeal", Expect::Material(MaterialId::Bonemeal)),
    ("bone_meal", Expect::Material(MaterialId::Bonemeal)),
    ("honey_bottle", Expect::Material(MaterialId::HoneyBottle)),
    ("honeybottle", Expect::Material(MaterialId::HoneyBottle)),
    ("honey_jar", Expect::Material(MaterialId::HoneyBottle)),
    ("honeyjar", Expect::Material(MaterialId::HoneyBottle)),
    ("coal", Expect::Material(MaterialId::Coal)),
    ("raw_iron", Expect::Material(MaterialId::RawIron)),
    ("rawiron", Expect::Material(MaterialId::RawIron)),
    ("iron", Expect::Material(MaterialId::RawIron)),
    ("diamond", Expect::Material(MaterialId::Diamond)),
    ("iron_ingot", Expect::Material(MaterialId::IronIngot)),
    ("ironingot", Expect::Material(MaterialId::IronIngot)),
    ("ingot", Expect::Material(MaterialId::IronIngot)),
    ("raw_copper", Expect::Material(MaterialId::Copper)),
    ("rawcopper", Expect::Material(MaterialId::Copper)),
    ("copper_ingot", Expect::Material(MaterialId::CopperIngot)),
    ("copperingot", Expect::Material(MaterialId::CopperIngot)),
    ("cooked_beef", Expect::Material(MaterialId::CookedBeef)),
    ("cookedbeef", Expect::Material(MaterialId::CookedBeef)),
    ("steak", Expect::Material(MaterialId::CookedBeef)),
    ("cooked_porkchop", Expect::Material(MaterialId::CookedPorkchop)),
    ("cookedporkchop", Expect::Material(MaterialId::CookedPorkchop)),
    ("cooked_pork", Expect::Material(MaterialId::CookedPorkchop)),
    ("cooked_chicken", Expect::Material(MaterialId::CookedChicken)),
    ("cookedchicken", Expect::Material(MaterialId::CookedChicken)),
    ("cooked_mutton", Expect::Material(MaterialId::CookedMutton)),
    ("cookedmutton", Expect::Material(MaterialId::CookedMutton)),
    ("arrow", Expect::Material(MaterialId::Arrow)),
    ("arrows", Expect::Material(MaterialId::Arrow)),
    ("satori", Expect::Material(MaterialId::Satori)),
    ("orange_gem", Expect::Material(MaterialId::Satori)),
    ("orangegem", Expect::Material(MaterialId::Satori)),
    ("gem", Expect::Material(MaterialId::Satori)),
    ("wheat", Expect::Material(MaterialId::Wheat)),
    ("wheat_seeds", Expect::Material(MaterialId::WheatSeeds)),
    ("wheatseeds", Expect::Material(MaterialId::WheatSeeds)),
    ("seeds", Expect::Material(MaterialId::WheatSeeds)),
    ("bread", Expect::Material(MaterialId::Bread)),
    ("carrot", Expect::Material(MaterialId::Carrot)),
    ("potato", Expect::Material(MaterialId::Potato)),
    ("flint", Expect::Material(MaterialId::Flint)),
    ("corn", Expect::Material(MaterialId::Corn)),
    ("corn_seeds", Expect::Material(MaterialId::CornSeeds)),
    ("cornseeds", Expect::Material(MaterialId::CornSeeds)),
    ("baked_corn", Expect::Material(MaterialId::BakedCorn)),
    ("bakedcorn", Expect::Material(MaterialId::BakedCorn)),
    ("corn_on_the_cob", Expect::Material(MaterialId::BakedCorn)),
    ("corn_on_cob", Expect::Material(MaterialId::BakedCorn)),
    ("baked_potato", Expect::Material(MaterialId::BakedPotato)),
    ("bakedpotato", Expect::Material(MaterialId::BakedPotato)),
    ("baked_carrot", Expect::Material(MaterialId::BakedCarrot)),
    ("bakedcarrot", Expect::Material(MaterialId::BakedCarrot)),
    ("green_log", Expect::Material(MaterialId::GreenLog)),
    ("greenlog", Expect::Material(MaterialId::GreenLog)),
    ("seasoned_log", Expect::Material(MaterialId::SeasonedLog)),
    ("seasonedlog", Expect::Material(MaterialId::SeasonedLog)),
    ("kiln_dried_log", Expect::Material(MaterialId::KilnDriedLog)),
    ("kilndriedlog", Expect::Material(MaterialId::KilnDriedLog)),
    ("kiln_log", Expect::Material(MaterialId::KilnDriedLog)),
    ("kilnlog", Expect::Material(MaterialId::KilnDriedLog)),
    ("papyrus_reed", Expect::Material(MaterialId::PapyrusReed)),
    ("papyrus", Expect::Material(MaterialId::PapyrusReed)),
    ("reed", Expect::Material(MaterialId::PapyrusReed)),
    ("papyrus_sheet", Expect::Material(MaterialId::PapyrusSheet)),
    ("papyrussheet", Expect::Material(MaterialId::PapyrusSheet)),
    ("papyrus_paper", Expect::Material(MaterialId::PapyrusSheet)),
    ("paper", Expect::Material(MaterialId::PapyrusSheet)),
    ("salt", Expect::Material(MaterialId::Salt)),
    ("salt_cured_beef", Expect::Material(MaterialId::SaltCuredBeef)),
    ("saltcuredbeef", Expect::Material(MaterialId::SaltCuredBeef)),
    ("cured_beef", Expect::Material(MaterialId::SaltCuredBeef)),
    ("salt_cured_porkchop", Expect::Material(MaterialId::SaltCuredPorkchop)),
    ("saltcuredporkchop", Expect::Material(MaterialId::SaltCuredPorkchop)),
    ("cured_pork", Expect::Material(MaterialId::SaltCuredPorkchop)),
    ("salt_cured_mutton", Expect::Material(MaterialId::SaltCuredMutton)),
    ("saltcuredmutton", Expect::Material(MaterialId::SaltCuredMutton)),
    ("cured_mutton", Expect::Material(MaterialId::SaltCuredMutton)),
    ("salt_cured_chicken", Expect::Material(MaterialId::SaltCuredChicken)),
    ("saltcuredchicken", Expect::Material(MaterialId::SaltCuredChicken)),
    ("cured_chicken", Expect::Material(MaterialId::SaltCuredChicken)),
    ("salt_cured_rabbit", Expect::Material(MaterialId::SaltCuredRabbit)),
    ("saltcuredrabbit", Expect::Material(MaterialId::SaltCuredRabbit)),
    ("cured_rabbit", Expect::Material(MaterialId::SaltCuredRabbit)),
    ("salt_cured_nostrich_meat", Expect::Material(MaterialId::SaltCuredNostrichMeat)),
    ("saltcurednostrichmeat", Expect::Material(MaterialId::SaltCuredNostrichMeat)),
    ("cured_nostrich", Expect::Material(MaterialId::SaltCuredNostrichMeat)),
    ("seasoned_bread", Expect::Material(MaterialId::SeasonedBread)),
    ("seasonedbread", Expect::Material(MaterialId::SeasonedBread)),
    ("seasoned_baked_potato", Expect::Material(MaterialId::SeasonedBakedPotato)),
    ("seasonedbakedpotato", Expect::Material(MaterialId::SeasonedBakedPotato)),
    ("seasoned_potato", Expect::Material(MaterialId::SeasonedBakedPotato)),
    ("seasoned_baked_carrot", Expect::Material(MaterialId::SeasonedBakedCarrot)),
    ("seasonedbakedcarrot", Expect::Material(MaterialId::SeasonedBakedCarrot)),
    ("seasoned_carrot", Expect::Material(MaterialId::SeasonedBakedCarrot)),
    ("seasoned_baked_corn", Expect::Material(MaterialId::SeasonedBakedCorn)),
    ("seasonedbakedcorn", Expect::Material(MaterialId::SeasonedBakedCorn)),
    ("seasoned_corn", Expect::Material(MaterialId::SeasonedBakedCorn)),
    ("seasoned_cooked_beef", Expect::Material(MaterialId::SeasonedCookedBeef)),
    ("seasonedcookedbeef", Expect::Material(MaterialId::SeasonedCookedBeef)),
    ("seasoned_beef", Expect::Material(MaterialId::SeasonedCookedBeef)),
    ("seasoned_cooked_porkchop", Expect::Material(MaterialId::SeasonedCookedPorkchop)),
    ("seasonedcookedporkchop", Expect::Material(MaterialId::SeasonedCookedPorkchop)),
    ("seasoned_pork", Expect::Material(MaterialId::SeasonedCookedPorkchop)),
    ("seasoned_cooked_mutton", Expect::Material(MaterialId::SeasonedCookedMutton)),
    ("seasonedcookedmutton", Expect::Material(MaterialId::SeasonedCookedMutton)),
    ("seasoned_cooked_chicken", Expect::Material(MaterialId::SeasonedCookedChicken)),
    ("seasonedcookedchicken", Expect::Material(MaterialId::SeasonedCookedChicken)),
    ("seasoned_cooked_rabbit", Expect::Material(MaterialId::SeasonedCookedRabbit)),
    ("seasonedcookedrabbit", Expect::Material(MaterialId::SeasonedCookedRabbit)),
    ("rubber", Expect::Material(MaterialId::Rubber)),
    ("latex", Expect::Material(MaterialId::Rubber)),
    ("rubber_sapling", Expect::Material(MaterialId::RubberSapling)),
    ("rubbersapling", Expect::Material(MaterialId::RubberSapling)),
    ("oak_sapling", Expect::Material(MaterialId::OakSapling)),
    ("oaksapling", Expect::Material(MaterialId::OakSapling)),
    ("birch_sapling", Expect::Material(MaterialId::BirchSapling)),
    ("birchsapling", Expect::Material(MaterialId::BirchSapling)),
    ("spruce_sapling", Expect::Material(MaterialId::SpruceSapling)),
    ("sprucesapling", Expect::Material(MaterialId::SpruceSapling)),
    ("jungle_sapling", Expect::Material(MaterialId::JungleSapling)),
    ("junglesapling", Expect::Material(MaterialId::JungleSapling)),
    ("acacia_sapling", Expect::Material(MaterialId::AcaciaSapling)),
    ("acaciasapling", Expect::Material(MaterialId::AcaciaSapling)),
    ("dark_oak_sapling", Expect::Material(MaterialId::DarkOakSapling)),
    ("darkoaksapling", Expect::Material(MaterialId::DarkOakSapling)),
    ("lead", Expect::Material(MaterialId::Lead)),
    ("leash", Expect::Material(MaterialId::Lead)),
    ("rubber_ball", Expect::Material(MaterialId::RubberBall)),
    ("rubberball", Expect::Material(MaterialId::RubberBall)),
    ("ball", Expect::Material(MaterialId::RubberBall)),
    ("coppercable", Expect::Material(MaterialId::CopperCable)),
    ("bounty_board", Expect::Material(MaterialId::BountyBoardItem)),
    ("bountyboard", Expect::Material(MaterialId::BountyBoardItem)),
    ("board", Expect::Material(MaterialId::BountyBoardItem)),
    ("tip_jar", Expect::Material(MaterialId::TipJarItem)),
    ("tipjar", Expect::Material(MaterialId::TipJarItem)),
    ("jar", Expect::Material(MaterialId::TipJarItem)),
    ("repair_bench", Expect::Material(MaterialId::RepairBenchItem)),
    ("repairbench", Expect::Material(MaterialId::RepairBenchItem)),
    ("anvil", Expect::Material(MaterialId::RepairBenchItem)),
    ("plot_marker", Expect::Material(MaterialId::PlotMarkerItem)),
    ("plotmarker", Expect::Material(MaterialId::PlotMarkerItem)),
    ("plot", Expect::Material(MaterialId::PlotMarkerItem)),
    ("claim", Expect::Material(MaterialId::PlotMarkerItem)),
    ("market_bell", Expect::Material(MaterialId::MarketBellItem)),
    ("marketbell", Expect::Material(MaterialId::MarketBellItem)),
    ("market", Expect::Material(MaterialId::MarketBellItem)),
    ("auction_block", Expect::Material(MaterialId::AuctionBlockItem)),
    ("auctionblock", Expect::Material(MaterialId::AuctionBlockItem)),
    ("auction", Expect::Material(MaterialId::AuctionBlockItem)),
    ("bazaar", Expect::Material(MaterialId::BazaarBlockItem)),
    ("bazaar_block", Expect::Material(MaterialId::BazaarBlockItem)),
    ("merchant", Expect::Material(MaterialId::BazaarBlockItem)),
    ("wood_cart", Expect::Material(MaterialId::WoodCart)),
    ("woodcart", Expect::Material(MaterialId::WoodCart)),
    ("cart", Expect::Material(MaterialId::WoodCart)),
    ("iron_cart", Expect::Material(MaterialId::IronCart)),
    ("ironcart", Expect::Material(MaterialId::IronCart)),
    ("diamond_cart", Expect::Material(MaterialId::DiamondCart)),
    ("diamondcart", Expect::Material(MaterialId::DiamondCart)),
    ("cornflower_seeds", Expect::Material(MaterialId::CornflowerSeeds)),
    ("cornflowerseeds", Expect::Material(MaterialId::CornflowerSeeds)),
    ("field_poppy_seeds", Expect::Material(MaterialId::FieldPoppySeeds)),
    ("fieldpoppyseeds", Expect::Material(MaterialId::FieldPoppySeeds)),
    ("poppy_seeds", Expect::Material(MaterialId::FieldPoppySeeds)),
    ("poppyseeds", Expect::Material(MaterialId::FieldPoppySeeds)),
    ("buttercup_seeds", Expect::Material(MaterialId::ButtercupSeeds)),
    ("buttercupseeds", Expect::Material(MaterialId::ButtercupSeeds)),
    ("red_dye", Expect::Material(MaterialId::RedDye)),
    ("reddye", Expect::Material(MaterialId::RedDye)),
    ("yellow_dye", Expect::Material(MaterialId::YellowDye)),
    ("yellowdye", Expect::Material(MaterialId::YellowDye)),
    ("blue_dye", Expect::Material(MaterialId::BlueDye)),
    ("bluedye", Expect::Material(MaterialId::BlueDye)),
    ("white_dye", Expect::Material(MaterialId::WhiteDye)),
    ("whitedye", Expect::Material(MaterialId::WhiteDye)),
    ("black_dye", Expect::Material(MaterialId::BlackDye)),
    ("blackdye", Expect::Material(MaterialId::BlackDye)),
    ("green_dye", Expect::Material(MaterialId::GreenDye)),
    ("greendye", Expect::Material(MaterialId::GreenDye)),
    ("orange_dye", Expect::Material(MaterialId::OrangeDye)),
    ("orangedye", Expect::Material(MaterialId::OrangeDye)),
    ("purple_dye", Expect::Material(MaterialId::PurpleDye)),
    ("purpledye", Expect::Material(MaterialId::PurpleDye)),
    ("pink_dye", Expect::Material(MaterialId::PinkDye)),
    ("pinkdye", Expect::Material(MaterialId::PinkDye)),
    ("lime_dye", Expect::Material(MaterialId::LimeDye)),
    ("limedye", Expect::Material(MaterialId::LimeDye)),
    ("light_blue_dye", Expect::Material(MaterialId::LightBlueDye)),
    ("lightbluedye", Expect::Material(MaterialId::LightBlueDye)),
    ("grey_dye", Expect::Material(MaterialId::GreyDye)),
    ("greydye", Expect::Material(MaterialId::GreyDye)),
    ("gray_dye", Expect::Material(MaterialId::GreyDye)),
    ("graydye", Expect::Material(MaterialId::GreyDye)),
    ("light_grey_dye", Expect::Material(MaterialId::LightGreyDye)),
    ("lightgreydye", Expect::Material(MaterialId::LightGreyDye)),
    ("light_gray_dye", Expect::Material(MaterialId::LightGreyDye)),
    ("cyan_dye", Expect::Material(MaterialId::CyanDye)),
    ("cyandye", Expect::Material(MaterialId::CyanDye)),
    ("magenta_dye", Expect::Material(MaterialId::MagentaDye)),
    ("magentadye", Expect::Material(MaterialId::MagentaDye)),
    ("brown_dye", Expect::Material(MaterialId::BrownDye)),
    ("browndye", Expect::Material(MaterialId::BrownDye)),
    ("debug_plan", Expect::DebugPlan),
    ("plan", Expect::DebugPlan),
    ("test_plan", Expect::DebugPlan),
    ("hut_plan", Expect::HutPlan),
    ("house_plan", Expect::HutPlan),
    ("small_house", Expect::HutPlan),
    ("station_plan", Expect::StationPlan),
    ("railway_station", Expect::StationPlan),
    ("book", Expect::Material(MaterialId::Book)),
    ("book_and_quill", Expect::BookAndQuill),
    ("book_quill", Expect::BookAndQuill),
    ("writable_book", Expect::BookAndQuill),
];

fn want(e: &Expect) -> Item {
    match e {
        Expect::Block(id) => Item::Block(*id),
        Expect::Variant(m, s) => Item::Block(building_variants::id_of(*m, *s).expect("variant id")),
        Expect::Tool(t, m) => Item::Tool(Tool::new(*t, *m)),
        Expect::Material(m) => Item::Material(*m),
        Expect::DebugPlan => Item::Plan(Box::new(crate::plan::PlanData::debug_3x3_stone())),
        Expect::HutPlan => Item::Plan(Box::new(crate::plan::PlanData::small_hut())),
        Expect::StationPlan => Item::Plan(Box::new(crate::station_plan::railway_station_plan())),
        Expect::BookAndQuill => Item::Book(Box::new(crate::book::BookData::blank())),
    }
}

#[test]
fn golden_every_accepted_give_name_still_resolves_to_the_same_item() {
    assert!(GOLDEN.len() > 600, "the golden list lost rows");
    for (name, expect) in GOLDEN {
        let got = resolve_item(name, 1).unwrap_or_else(|e| panic!("'{name}' stopped resolving: {e}"));
        assert_eq!(got.item, want(expect), "'{name}' resolves to a different item");
        assert_eq!(got.count, 1, "'{name}' count");
    }
}

#[test]
fn golden_names_are_unique_so_the_rows_do_not_hide_each_other() {
    let mut seen = std::collections::HashSet::new();
    for (name, _) in GOLDEN {
        assert!(seen.insert(*name), "duplicate golden row '{name}'");
    }
}

#[test]
fn golden_spelling_is_normalised_and_unknown_names_still_fail() {
    // Case and hyphens are folded before lookup.
    for (typed, canon) in [("STONE", "stone"), ("Oak-Log", "oak_log"), ("Wooden-Pickaxe", "wooden_pickaxe")] {
        assert_eq!(resolve_item(typed, 1).unwrap().item, resolve_item(canon, 1).unwrap().item);
    }
    for bad in ["", "nonsense", "stone_pickaxe_extra", "wooden_", "_pickaxe", "air", "iron_stairs", "oak_wall", "stone_scythe", "diamond_scythe", "satori_scythe"] {
        assert!(resolve_item(bad, 1).is_err(), "'{bad}' should not resolve");
    }
}

#[test]
fn golden_count_goes_to_stackables_and_is_ignored_for_tools_and_plans() {
    assert_eq!(resolve_item("stone", 7).unwrap().count, 7);
    assert_eq!(resolve_item("coal", 3).unwrap().count, 3);
    assert_eq!(resolve_item("stone", 0).unwrap().count, 1, "count 0 becomes 1");
    assert_eq!(resolve_item("iron_axe", 9).unwrap().count, 1);
    assert_eq!(resolve_item("bow", 9).unwrap().count, 1);
    assert_eq!(resolve_item("hut_plan", 9).unwrap().count, 1);
    assert_eq!(resolve_item("book_and_quill", 9).unwrap().count, 1, "a Book and Quill does not stack");
    // A block named like a material wins (checked first).
    assert!(matches!(resolve_item("copper", 1).unwrap().item, Item::Block(id) if id == block::COPPER_ORE));
}

// ---- The suggestion list (`item_names`) ----------------------------------------------------

use super::give::{block_names, item_names};
use super::give_names::CATALOGUE;

/// Blocks `/give` can give that Tab deliberately does not offer.
const NOT_SUGGESTED_BLOCKS: &[BlockId] = &[block::CAMPFIRE_SMOKE];

#[test]
fn every_suggested_name_resolves_to_an_item_nothing_else_is_suggested_for() {
    let names = item_names();
    assert!(names.len() > 300, "only {} names", names.len());
    let mut sorted = names.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(names, &sorted[..], "item_names() must be sorted and duplicate-free");

    let mut seen: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
    for (name, item) in CATALOGUE.iter() {
        let got = resolve_item(name, 1).unwrap_or_else(|e| panic!("suggested '{name}' does not resolve: {e}"));
        assert_eq!(&got.item, item, "'{name}' gives a different item than the list says");
        // The round trip: the item's canonical name is this entry, so two
        // different suggestions never give the same item.
        if let Some(other) = seen.insert(format!("{item:?}"), name) {
            panic!("'{other}' and '{name}' are both suggested for the same item");
        }
    }
    assert_eq!(CATALOGUE.len(), names.len());
}

#[test]
fn everything_give_can_give_is_suggested_unless_excluded_on_purpose() {
    let suggested: Vec<&Item> = CATALOGUE.iter().map(|(_, item)| item).collect();
    for (name, expect) in GOLDEN {
        let item = want(expect);
        if matches!(item, Item::Block(id) if NOT_SUGGESTED_BLOCKS.contains(&id)) {
            continue;
        }
        assert!(suggested.contains(&&item), "'{name}' gives an item no suggested name gives");
    }
    // The excluded ones still work when typed, they are just not offered.
    for id in NOT_SUGGESTED_BLOCKS {
        assert!(resolve_item("campfire_smoke", 1).is_ok());
        assert!(!CATALOGUE.iter().any(|(_, item)| *item == Item::Block(*id)));
    }
    assert!(!item_names().iter().any(|n| n == "air"), "air is not giveable");
}

#[test]
fn canonical_spellings_are_suggested_and_aliases_are_not() {
    let has = |n: &str| item_names().iter().any(|x| x == n);
    // Tools: wooden_*, not wood_*; every material x kind.
    for mat in ["wooden", "stone", "iron", "diamond", "satori"] {
        for kind in ["pickaxe", "axe", "sword", "shovel", "hoe"] {
            assert!(has(&format!("{mat}_{kind}")), "{mat}_{kind}");
        }
    }
    assert!(has("wooden_scythe") && has("iron_scythe"));
    for impossible in ["stone_scythe", "diamond_scythe", "satori_scythe"] {
        assert!(!has(impossible));
    }
    for alias in ["wood_pickaxe", "wood_scythe", "gem_pickaxe", "orange_gem_hoe", "log", "cobble", "workbench"] {
        assert!(!has(alias), "alias '{alias}' should not be suggested");
        assert!(resolve_item(alias, 1).is_ok(), "alias '{alias}' must keep working");
    }
    for canon in ["oak_log", "cobblestone", "crafting_table", "torch", "spruce_stairs", "granite_wall",
                  "dark_oak_door", "bow", "satori", "hut_plan", "debug_plan", "station_plan", "book", "book_and_quill"] {
        assert!(has(canon), "{canon}");
    }
    // `copper_cable` is a block alias of `cable`; the MATERIAL is reached as
    // `coppercable`, so that is the spelling suggested for it.
    assert!(has("cable") && has("coppercable") && !has("copper_cable"));
}

#[test]
fn the_canonical_names_not_offered_under_their_own_spelling_are_exactly_these() {
    use super::give_names::{BLOCK_NAMES, BOW_NAMES, MATERIAL_NAMES};
    let rows = BLOCK_NAMES
        .iter()
        .map(|(names, _)| *names)
        .chain(MATERIAL_NAMES.iter().map(|(names, _)| *names))
        .chain(BOW_NAMES.iter().map(|(names, _)| *names));
    let mut missing: Vec<&str> = rows
        .map(|names| names[0])
        .filter(|canonical| !item_names().iter().any(|n| n == canonical))
        .collect();
    missing.sort();
    assert_eq!(
        missing,
        [
            // Left out on purpose (NOT_SUGGESTED).
            "campfire_smoke",
            // The block `cable` shadows this material row's canonical name;
            // the material is offered as `coppercable`.
            "copper_cable",
            // The same block as `fence_post`, which comes first.
            "oak_fence_post",
        ]
    );
}

#[test]
fn block_names_is_the_placeable_subset() {
    let blocks = block_names();
    assert!(blocks.iter().any(|n| n == "torch") && blocks.iter().any(|n| n == "spruce_stairs"));
    assert!(!blocks.iter().any(|n| n == "wooden_pickaxe" || n == "bow" || n == "coal"));
    for name in blocks {
        assert!(item_names().contains(name));
        assert!(matches!(resolve_item(name, 1).unwrap().item, Item::Block(_)), "{name}");
    }
}

/// The Wind Turbine was called the Windmill until 2026-12. Both names (and the
/// display names) must give the same block, so old kits, scenario JSON, saved
/// commands and new typing all agree; the new name is the one suggested.
#[test]
fn wind_turbine_and_windmill_name_the_same_block() {
    let reg = crate::block::BlockRegistry::new();
    let item = resolve_item("wind_turbine", 1).unwrap().item;
    assert_eq!(item, Item::Block(block::WINDMILL));
    for name in ["windmill", "Windmill", "Wind Turbine", "wind turbine", "turbine", "wind_mill"] {
        assert_eq!(resolve_item(name, 1).unwrap().item, item, "{name}");
    }
    assert_eq!(item.name(&reg), "Wind Turbine");
    assert_eq!(Item::Block(block::WINDMILL_TURNING).name(&reg), "Wind Turbine Turning");
    assert_eq!(resolve_item("Wind Turbine Turning", 1).unwrap().item, Item::Block(block::WINDMILL_TURNING));
    let has = |n: &str| item_names().iter().any(|x| x == n);
    assert!(has("wind_turbine") && !has("windmill"), "the new name is the one offered");
}
