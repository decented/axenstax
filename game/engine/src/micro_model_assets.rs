//! Engine built-in micro-model assets: the one-off models the engine ships, as
//! opposed to community or Workshop models loaded from JSON (`micro_model_registry`).
//!
//! Today that is the hand lantern's standing and hanging shells (`lantern`). Micro-
//! models are for one-offs (statues, ornaments, a special flower); common plants stay
//! ordinary cross billboards with their drawn tile and the plant sway. The three wild
//! dye flowers (cornflower, field poppy, buttercup) were micro-models from June to
//! December 2026 and are plain plants again (the full inventory, 2026-12-15): their
//! block ids and meta are unchanged, so saved worlds load as before.

use crate::block::BlockRegistry;
use crate::micro_model_registry::MicroModelRegistry;

/// Register the engine's built-in micro-models. Called from
/// `World::load_bundled_micro_models` at client world init.
pub fn register_builtin_micro_models(reg: &mut MicroModelRegistry, blocks: &BlockRegistry) {
    // Off-hand slice 4 — the hand lantern's standing and hanging shells.
    crate::lantern::register_models(reg, blocks);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;

    #[test]
    fn register_builtins_adds_the_lantern_shells_and_no_flower() {
        let blocks = BlockRegistry::new();
        let mut reg = MicroModelRegistry::new();
        register_builtin_micro_models(&mut reg, &blocks);
        assert_eq!(reg.len(), 2, "the standing lantern and the hanging lantern");
        assert!(reg.contains(block::LANTERN));
        assert!(reg.contains(crate::lantern::HANGING_MODEL_KEY));
        for flower in [block::CORNFLOWER, block::FIELD_POPPY, block::BUTTERCUP] {
            assert!(!reg.contains(flower), "flower {flower} is a plain plant");
        }
    }

    #[test]
    fn the_wild_flowers_draw_as_swaying_cross_plants_with_their_own_tiles() {
        use crate::world::World;
        let blocks = BlockRegistry::new();
        let mut w = World::new();
        w.load_bundled_micro_models(&blocks);
        let flowers = [
            (block::CORNFLOWER, "blocks/cornflower"),
            (block::FIELD_POPPY, "blocks/field_poppy"),
            (block::BUTTERCUP, "blocks/buttercup"),
        ];
        for (i, &(id, _)) in flowers.iter().enumerate() {
            w.set_block(2 + 2 * i as i32, 3, 3, id);
        }
        let m = crate::mesh::build_chunk_meshes(0, 0, 0, &w, &blocks);
        assert!(m.micro_instances.is_empty(), "no flower draws a micro-model");
        assert_eq!(m.plants.len(), 3, "each flower is one plant billboard");
        for (id, key) in flowers {
            assert_eq!(crate::mesh::render_class(id, &blocks), crate::mesh::RenderClass::Cross);
            let layer = crate::texture_registry::texture_index(key).unwrap();
            assert_eq!(blocks.tex_side(id), layer, "{key}");
            assert!(m.plants.iter().any(|p| p.tex_layer == layer), "{key} is drawn");
        }
    }
}
