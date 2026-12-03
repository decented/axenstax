//! The material classes of a free placement (Tier 3 spec §6.2): which blocks a Place's plenty
//! of Wood, Stone or Iron waives. Pure: a block id in, a class out.
//!
//! The lists are fixed here and tested exhaustively against the block registry
//! (`every_block_is_classed_or_explicitly_left_out`): every id the registry knows is in exactly
//! one class, or in [`left_out`] with a one-word reason group, so a block added later fails that
//! test until somebody decides which it is.
//!
//! * **Wood**: every species log block (a tapped rubber log too), planks, and the stairs, slab,
//!   fence post, fence gate, door, trapdoor and ladder of the seven wood species.
//! * **Stone**: stone, cobblestone, and the stone and cobblestone building variants (bricks made of
//!   them would join the list; there is no such block yet). Gravel, sand and glass are left out:
//!   they are not what a Stone Mill makes.
//! * **Iron**: the iron-only list: the iron block, iron bars and rails (`TRACK`). (The spec also
//!   names an iron door; the engine has none.)
//! * **Never in a class**: any block with a block entity, every Works block and the hopper, so a
//!   container or a conduit is never free and never vanishes.
//!
//! Step C1 holds the lists only; the decision that uses them (`free_here`) is step C3's.

use super::boons::Material;
use super::protect::is_cell_keyed;
use crate::block::{self, BlockId};
use crate::building_variants::{self as bv, Family};

/// The class a block belongs to, if it belongs to one.
pub fn class_of(id: BlockId) -> Option<Material> {
    #[cfg(test)]
    if TEST_CLASSED.with(|c| c.get() == Some(id)) {
        return Some(Material::Stone);
    }
    if block::is_power_block(id) || is_cell_keyed(id) || id == block::HOPPER {
        return None;
    }
    if block::is_any_log_block(id)
        || block::is_any_planks(id)
        || block::is_fence_post(id)
        || id == block::LADDER
    {
        return Some(Material::Wood);
    }
    if let Some((material, _shape)) = bv::info(id) {
        return match material.family {
            Family::Wood => Some(Material::Wood),
            Family::Stone if material.base == block::STONE || material.base == block::COBBLESTONE => {
                Some(Material::Stone)
            }
            Family::Stone => None,
        };
    }
    match id {
        block::STONE | block::COBBLESTONE => Some(Material::Stone),
        block::IRON_BLOCK | block::IRON_BARS | crate::rail::TRACK => Some(Material::Iron),
        _ => None,
    }
}

/// Why a block is in no class: a one-word reason group, or `None` when no arm names it (it is
/// classed, or nobody has decided yet, which the registry test refuses). Every arm names its blocks;
/// there is no catch-all. INDEPENDENT of [`class_of`] (review of C1, C3b): it never asks it, so an id
/// that is in a class AND in an arm here answers `Some` and reaches the registry test's `both` branch.
/// A block with a block entity takes precedence over the lists (Tier 3 spec §6.2): it is named by an
/// arm ("entity", "place" or "works"), never by a class.
pub fn left_out(id: BlockId) -> Option<&'static str> {
    use block::*;
    if id == HEARTH {
        return Some("place");
    }
    if is_cell_keyed(id) {
        return Some("works");
    }
    if is_power_block(id) {
        return Some("power");
    }
    if is_wallpaper(id) {
        return Some("decor");
    }
    if is_any_leaves(id) || is_sapling_block(id) {
        return Some("plant");
    }
    // The slabs, stairs and walls of the stones that are not stone or cobblestone are rock, each
    // family NAMED here: a new variant family is in no arm, so the registry test refuses it until
    // somebody decides, and never inherits "rock" through `bv::info`. A wood variant and the stone
    // and cobblestone ones are classed (`class_of`) and are named by no arm.
    // [D] (S3, review of C3b, 2026-11-18) — returned early for those named families ONLY: any other registered
    // variant (a door, a wood slab) falls through to the explicit id arms below, so an arm that names one is
    // reached and the walk's `both` branch sees it.
    if let Some((material, _shape)) = bv::info(id)
        && matches!(
            (material.family, material.base),
            (Family::Stone, SANDSTONE | GRANITE | MARBLE | LIMESTONE | SLATE | PURE_DEEPSLATE)
        )
    {
        return Some("rock");
    }
    #[cfg(test)]
    if TEST_ARM.with(|c| c.get() == Some(id)) {
        return Some("entity");
    }
    Some(match id {
        // Natural ground and snow.
        AIR | DIRT | GRASS | BEDROCK | SNOW | SNOW_LAYER | TILLED_SOIL | WORN_PATH | SALT_PATH => "terrain",
        SAND | GRAVEL => "loose",
        GLASS | GLASS_PANE => "glass",
        WATER | LAVA | FIRE => "fluid",
        // Stone-like blocks that are not stone or cobblestone.
        SANDSTONE | LIMESTONE | MARBLE | GRANITE | SLATE | OBSIDIAN | BONE_BLOCK | AMETHYST_BLOCK | ROCK_SALT
        | SALT_BLOCK | SALT_LICK | PURE_DEEPSLATE | PURE_DEEPSLATE_THIN | PURE_DEEPSLATE_HEALTHY
        | PURE_DEEPSLATE_FAT => "rock",
        // Main 0.2.42's Cobbled Deepslate (385): deepslate's rock, never a free Stone placement (the
        // Stone Mill makes cobblestone only), though crafting reads it as cobblestone.
        COBBLED_DEEPSLATE => "rock",
        // Ores and mineral storage blocks.
        COAL_ORE | IRON_ORE | DIAMOND_ORE | COPPER_ORE | MAGNESIUM_ORE | BRIMSTONE | NITRE_ORE
        | DEEPSLATE_COAL_ORE | DEEPSLATE_IRON_ORE | DEEPSLATE_DIAMOND_ORE | COAL_BLOCK | DIAMOND_BLOCK
        | SATORI_BLOCK => "ore",
        // Plants and crops, whole or growing.
        TALL_GRASS | SUGARCANE | PUMPKIN | HAY_BALE | BLIGHTED_CROP | CORNFLOWER | FIELD_POPPY | BUTTERCUP
        | COTTON_PLANT | HEMP_PLANT => "plant",
        WHEAT_STAGE_0..=WHEAT_STAGE_3
        | CARROT_STAGE_0..=CARROT_STAGE_3
        | POTATO_STAGE_0..=POTATO_STAGE_3
        | CORN_STAGE_0..=CORN_STAGE_3
        | PAPYRUS_STAGE_0..=PAPYRUS_STAGE_3
        | SUGAR_BEET_STAGE_0..=SUGAR_BEET_STAGE_3
        | BEETROOT_STAGE_0..=BEETROOT_STAGE_3
        | PUMPKIN_STEM_0..=PUMPKIN_STEM_4
        | BERRY_BUSH_0..=BERRY_BUSH_3
        | COTTON_STAGE_0..=COTTON_STAGE_3
        | HEMP_STAGE_0..=HEMP_STAGE_3
        | CORNFLOWER_STAGE_0..=CORNFLOWER_STAGE_2
        | FIELD_POPPY_STAGE_0..=FIELD_POPPY_STAGE_2
        | BUTTERCUP_STAGE_0..=BUTTERCUP_STAGE_2 => "plant",
        // Cloth, paper, lights and ornaments.
        BED | TORCH | LANTERN | SALT_LAMP | CARPET | TENT | PET_BED | CYANOTYPE_PRINT | TROPHY_WALL
        | BRIGAND_HIDEOUT_BANNER
        | BUNTING_WHITE..=BUNTING_MAGENTA
        | PAPER_LANTERN_WHITE..=PAPER_LANTERN_MAGENTA
        | KITE_WHITE..=KITE_MAGENTA
        | BANNER_WHITE..=BANNER_MAGENTA
        | SAIL_WHITE..=SAIL_MAGENTA => "decor",
        // A block with a block entity or per-cell state: a container, an oven, a shop, a sign, a frame, a
        // drying rack (its own state for each cell).
        CHEST | COPPER_CHEST | IRON_CHEST | DIAMOND_CHEST | SATORI_CHEST | GRAVE | FURNACE | FURNACE_LIT
        | CAMPFIRE | CAMPFIRE_UNLIT | CAMPFIRE_SMOKE | VENDOR_BLOCK | TIP_JAR | AUCTION_BLOCK | BAZAAR_BLOCK
        | LATENT_PRINT | DISPENSER | DROPPER | OAK_SIGN | ITEM_FRAME | COMPOSTER | BEE_HIVE | COMMONS_SHELF
        | DRYING_RACK => {
            "entity"
        }
        // Work stations and the blocks the world's people use.
        CRAFTING_TABLE | DRAFTING_TABLE | REPAIR_BENCH | MILL | OVEN | AGING_RACK => "station",
        VILLAGE_BELL | MARKET_BELL | PLOT_MARKER | COMMONS_STONE | BOUNTY_BOARD | BLUEPRINT_PAPER
        | CONSTRUCTION_ANCHOR | ARCHITECT_PLAQUE | SITE_BOARD | FEAST_TABLE | FEAST_MARKER
        // Tier 3 S12a: the Gate Arch (its line is a world table keyed by its cell, `World::gates`) and the
        // Signal Lamp beside its run-up.
        | GATE_ARCH | SIGNAL_LAMP
        // Tier 3 S9-1: a Ribbon is a thanks hung by the authority, never an item (the Foundation Stone, a
        // Keystone and the Work Plaque are keyed by their cell and answer "works" above).
        | RIBBON => "civic",
        PISTON | PISTON_HEAD | STICKY_PISTON => "machine",
        HOPPER => "conduit",
        _ => return None,
    })
}

#[cfg(test)]
thread_local! {
    /// A test's block that the explicit id arms name as well (this thread's alone): the stand-in for a future arm
    /// that names a registered variant such as `OAK_DOOR`, which the registry has none of today.
    static TEST_ARM: std::cell::Cell<Option<BlockId>> = const { std::cell::Cell::new(None) };
    /// A test's block that `class_of` answers `Stone` for as well as its own lists (this thread's alone), so
    /// an id that is both classed and left out is observable: the registry has none.
    static TEST_CLASSED: std::cell::Cell<Option<BlockId>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{BlockRegistry, WoodSpecies, ALL_WOOD_SPECIES};

    fn index_of(s: WoodSpecies) -> usize {
        ALL_WOOD_SPECIES.iter().position(|x| *x == s).expect("a listed species")
    }

    /// The registry walk: every id the registry knows is in exactly one class or is explicitly left
    /// out with a reason. A block added later fails here until it is classed.
    #[test]
    fn every_block_is_classed_or_explicitly_left_out() {
        let (undecided, both) = registry_walk();
        assert!(undecided.is_empty(), "blocks in no class and not left out: {undecided:?}");
        assert!(both.is_empty(), "blocks both classed and left out: {both:?}");
    }

    /// The walk the test above makes: the ids in no class and no arm, and the ids in both.
    fn registry_walk() -> (Vec<(BlockId, &'static str)>, Vec<(BlockId, &'static str)>) {
        let reg = BlockRegistry::new();
        let mut undecided = Vec::new();
        let mut both = Vec::new();
        for id in 0..reg.len() as BlockId {
            match (class_of(id).is_some(), left_out(id)) {
                (true, None) => {}
                (false, Some(reason)) => assert!(!reason.is_empty() && !reason.contains(' '), "one word, block {id}"),
                (false, None) => undecided.push((id, reg.get(id).name)),
                (true, Some(_)) => both.push((id, reg.get(id).name)),
            }
        }
        (undecided, both)
    }

    /// Review of C1 (C3b): `left_out` never asks `class_of`, so a block that is in a class AND named by an arm
    /// reaches the walk's `both` branch. The registry has none, so one is made: sandstone, which the rock arm
    /// names, is classed too (the thread's `TEST_CLASSED` seam). Fails if `left_out` returns `None` for a
    /// classed block, which is what calling `class_of` first did.
    #[test]
    fn a_block_in_a_class_and_in_an_arm_reaches_the_both_branch() {
        TEST_CLASSED.with(|c| c.set(Some(block::SANDSTONE)));
        let (undecided, both) = registry_walk();
        TEST_CLASSED.with(|c| c.set(None));
        assert!(undecided.is_empty());
        assert_eq!(both.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![block::SANDSTONE]);
    }

    /// [D] (S3, review of C3b, 2026-11-18): the same overlap through a REGISTERED VARIANT that no stone family
    /// names. `OAK_DOOR` is a `bv::info` variant: `left_out` must let it reach the explicit id arms (here the
    /// test's `TEST_ARM`), not answer `None` at the variant branch. Classed too (`TEST_CLASSED`), it is in
    /// both.
    #[test]
    fn a_registered_variant_in_a_class_and_in_an_arm_reaches_the_both_branch() {
        assert!(bv::info(block::OAK_DOOR).is_some(), "OAK_DOOR is a registered variant");
        TEST_CLASSED.with(|c| c.set(Some(block::OAK_DOOR)));
        TEST_ARM.with(|c| c.set(Some(block::OAK_DOOR)));
        let (undecided, both) = registry_walk();
        TEST_CLASSED.with(|c| c.set(None));
        TEST_ARM.with(|c| c.set(None));
        assert!(undecided.is_empty());
        assert_eq!(both.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![block::OAK_DOOR]);
    }

    /// Review of C1 (C3b): the excluded stone variant families are named, the hearth's reason is "place",
    /// a Works block's is "works" and a drying rack (per-cell state) is "entity", not a station.
    #[test]
    fn the_excluded_families_and_reasons_are_named() {
        for base in [block::SANDSTONE, block::GRANITE, block::MARBLE, block::LIMESTONE, block::SLATE, block::PURE_DEEPSLATE] {
            for shape in bv::STONE_SHAPES {
                let id = bv::id_for_base(base, shape).expect("a variant of every stone base");
                assert_eq!((class_of(id), left_out(id)), (None, Some("rock")), "base {base} {shape:?}");
            }
        }
        assert_eq!(left_out(block::HEARTH), Some("place"));
        assert_eq!(left_out(block::SAWMILL), Some("works"));
        assert_eq!(left_out(block::STONE_MILL), Some("works"));
        assert_eq!(left_out(block::BLOOMERY), Some("works"));
        assert_eq!(left_out(block::GAS_WORKS), Some("works"));
        assert_eq!(left_out(block::DRYING_RACK), Some("entity"));
        assert_eq!(left_out(block::OAK_SIGN), Some("entity"), "an entity block is never classed, whatever a list says");
    }

    /// The left-out list names a block only when the registry knows it (no stale ids).
    #[test]
    fn nothing_beyond_the_registry_is_classed() {
        let reg = BlockRegistry::new();
        let past = reg.len() as BlockId;
        for id in past..past + 8 {
            assert!(class_of(id).is_none() && left_out(id).is_none(), "id {id} is not a block");
        }
    }

    #[test]
    fn wood_is_the_seven_species_of_every_listed_shape() {
        for &species in ALL_WOOD_SPECIES {
            assert_eq!(class_of(block::log_block_for(species)), Some(Material::Wood), "{species:?} log");
            assert_eq!(class_of(block::planks_block_for(species)), Some(Material::Wood), "{species:?} planks");
            for shape in bv::WOOD_SHAPES {
                let id = bv::id_of(index_of(species), shape).expect("every wood species has the shape");
                assert_eq!(class_of(id), Some(Material::Wood), "{species:?} {shape:?}");
            }
        }
        assert_eq!(class_of(block::RUBBER_LOG_TAPPED), Some(Material::Wood), "a tapped rubber log is wood");
        for post in [
            block::FENCE_POST,
            block::BIRCH_FENCE_POST,
            block::SPRUCE_FENCE_POST,
            block::JUNGLE_FENCE_POST,
            block::ACACIA_FENCE_POST,
            block::DARK_OAK_FENCE_POST,
            block::RUBBER_FENCE_POST,
        ] {
            assert_eq!(class_of(post), Some(Material::Wood), "fence post {post}");
        }
        assert_eq!(class_of(block::LADDER), Some(Material::Wood));
        assert_eq!(class_of(block::OAK_DOOR), Some(Material::Wood), "a door that predates the variant table");
        assert!(class_of(block::OAK_LEAVES).is_none(), "leaves are not wood");
    }

    #[test]
    fn stone_is_stone_and_cobblestone_and_their_variants_and_leaves_gravel_sand_and_glass_out() {
        assert_eq!(class_of(block::STONE), Some(Material::Stone));
        assert_eq!(class_of(block::COBBLESTONE), Some(Material::Stone));
        assert_eq!(class_of(block::STONE_SLAB), Some(Material::Stone));
        assert_eq!(class_of(block::STONE_STAIRS), Some(Material::Stone));
        assert_eq!(class_of(block::COBBLESTONE_WALL), Some(Material::Stone));
        for shape in bv::STONE_SHAPES {
            for (mat, name) in [(bv::STONE, "stone"), (bv::COBBLESTONE, "cobblestone")] {
                let id = bv::id_of(mat, shape).expect("both have every stone shape");
                assert_eq!(class_of(id), Some(Material::Stone), "{name} {shape:?}");
            }
        }
        for out in [block::GRAVEL, block::SAND, block::GLASS, block::GLASS_PANE] {
            assert!(class_of(out).is_none(), "{out} is left out of the stone class");
        }
        // The other stones keep to the rock group: a sandstone slab is not stone.
        let sandstone_slab = bv::id_of(9, bv::VShape::Slab).expect("a sandstone slab");
        assert_eq!(bv::info(sandstone_slab).map(|(m, _)| m.key), Some("sandstone"));
        assert!(class_of(sandstone_slab).is_none());
        assert_eq!(left_out(sandstone_slab), Some("rock"));
        assert!(class_of(block::SANDSTONE).is_none() && class_of(block::GRANITE).is_none());
    }

    #[test]
    fn iron_is_the_iron_only_list() {
        for id in [block::IRON_BLOCK, block::IRON_BARS, crate::rail::TRACK] {
            assert_eq!(class_of(id), Some(Material::Iron), "block {id}");
        }
        for id in [block::IRON_ORE, block::IRON_CHEST, block::DEEPSLATE_IRON_ORE] {
            assert!(class_of(id).is_none(), "block {id} is not iron-only");
        }
    }

    #[test]
    fn a_block_with_an_entity_a_works_block_and_the_hopper_are_never_in_a_class() {
        for id in [
            block::CHEST,
            block::IRON_CHEST,
            block::FURNACE,
            block::FURNACE_LIT,
            block::GRAVE,
            block::OAK_SIGN,
            block::ITEM_FRAME,
            block::COMPOSTER,
            block::DISPENSER,
            block::DROPPER,
            block::LEVER,
            block::ELECTRIC_LAMP,
            block::BLASTING_KEG,
            block::HOPPER,
            block::HEARTH,
            block::SAWMILL,
            block::STONE_MILL,
            block::BLOOMERY,
            block::GAS_WORKS,
        ] {
            assert!(class_of(id).is_none(), "block {id} is never in a class");
        }
        assert_eq!(left_out(block::SAWMILL), Some("works"));
        assert_eq!(left_out(block::STONE_MILL), Some("works"));
        assert_eq!(left_out(block::BLOOMERY), Some("works"));
        assert_eq!(left_out(block::GAS_WORKS), Some("works"));
        assert_eq!(left_out(block::HOPPER), Some("conduit"));
        assert_eq!(left_out(block::CHEST), Some("entity"));
    }

    /// Every power block is left out of the classes, because a power device is a block entity.
    #[test]
    fn no_power_block_is_ever_classed() {
        for id in 0..BlockRegistry::new().len() as BlockId {
            if block::is_power_block(id) {
                assert!(class_of(id).is_none(), "power block {id} is classed");
            }
        }
    }
}
