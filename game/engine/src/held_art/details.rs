//! Fittings on hand-sized models. The grip of an upright item lies near
//! the bottom, leaving the working end clear of the knuckles.
use super::{SURFACE, Vec3, Vertex, item_model};

fn part(mesh: &mut Vec<Vertex>, centre: [f32; 3], size: [f32; 3], surface: u32) {
    let layer = SURFACE + surface;
    item_model::push_cuboid(
        mesh,
        Vec3::from(centre),
        Vec3::from(size),
        layer,
        layer,
        layer,
    );
}

pub(crate) fn book(signed: bool) -> Vec<Vertex> {
    let mut mesh = Vec::new();
    part(&mut mesh, [0., 0., 0.], [0.246, 0.312, 0.066], 10);
    for sign in [-1., 1.] {
        part(&mut mesh, [0., 0., sign * 0.04], [0.27, 0.33, 0.016], 5);
        for y in [-0.117, 0.117] {
            part(&mut mesh, [0.011, y, sign * 0.05], [0.196, 0.012, 0.005], 7);
        }
    }
    part(&mut mesh, [-0.122, 0., 0.], [0.037, 0.33, 0.104], 13);
    for y in [-0.128, -0.088, 0.088, 0.128] {
        part(&mut mesh, [-0.122, y, 0.], [0.042, 0.015, 0.11], 7);
    }
    part(&mut mesh, [0.12, 0., 0.], [0.042, 0.04, 0.105], 7);
    if signed {
        part(&mut mesh, [0.006, 0., 0.055], [0.064, 0.064, 0.016], 14);
        part(&mut mesh, [0.006, 0., 0.065], [0.032, 0.032, 0.009], 7);
    } else {
        part(&mut mesh, [0.006, 0.02, 0.05], [0.13, 0.06, 0.009], 10);
    }
    mesh
}

pub(super) fn torch() -> Vec<Vertex> {
    let mut mesh = Vec::new();
    let unit = item_model::HELD_SPRITE_WIDTH / 32.;
    let mut box_at = |x: f32, b: f32, t: f32, w: f32, d: f32, s| {
        part(
            &mut mesh,
            [x * unit, (b + t) * 0.5 * unit, 0.],
            [w * unit, (t - b) * unit, d * unit],
            s,
        );
    };
    box_at(0., -16., 5., 3., 3., 0);
    box_at(0., -15., -14., 3.5, 3.5, 5);
    box_at(0., 1., 6., 5., 5., 8);
    for y in [1., 3., 5.] {
        box_at(0., y, y + 1., 6., 6., 7);
    }
    box_at(0., 6., 10., 6., 5., 14);
    box_at(-0.5, 10., 12., 5., 4., 14);
    box_at(0., 6., 11., 4., 6., 9);
    box_at(0.5, 11., 14., 3., 3., 9);
    box_at(1., 14., 16., 1., 1., 9);
    box_at(-3., 10., 13., 1., 2., 9);
    box_at(0., 6., 9., 2., 7., 10);
    mesh
}

/// Edges, joints and bindings on the instrument models. Their functional
/// anchors (string, cast line, lens and stamp handle) stay where the
/// animation expects them.
pub(super) fn fittings(mesh: &mut Vec<Vertex>, held: item_model::HeldItem, side: super::HandSide) {
    use crate::armour::ArmourSlot;
    use crate::crafting::ToolType::*;
    let mut add = |[x, y, z]: [f32; 3], size, layer| {
        part(mesh, [x * side.sign(), y, z], size, layer);
    };
    if let Some((slot, material)) = held.armour {
        let edging = match material {
            crate::armour::ArmourMaterial::Leather => 0,
            crate::armour::ArmourMaterial::Chainmail => 2,
            crate::armour::ArmourMaterial::Rubber => 5,
            _ => 7,
        };
        for sign in [-1., 1.] {
            match slot {
                ArmourSlot::Helmet => {
                    add([0.117 * sign, -0.056, 0.142], [0.033, 0.105, 0.016], 8);
                    add([0.117 * sign, 0., 0.151], [0.023, 0.024, 0.014], edging);
                }
                ArmourSlot::Chestplate => {
                    add([sign * 0.093, 0.037, 0.063], [0.019, 0.222, 0.014], 8);
                    add([sign * 0.093, 0.088, 0.073], [0.031, 0.026, 0.012], edging);
                    add([sign * 0.19, 0.07, 0.063], [0.095, 0.018, 0.012], edging);
                }
                ArmourSlot::Leggings => {
                    add([sign * 0.07, -0.1, 0.054], [0.122, 0.016, 0.018], 8);
                    add([sign * 0.025, 0.15, 0.067], [0.036, 0.039, 0.016], edging);
                }
                ArmourSlot::Boots => {
                    add([sign * 0.09, -0.102, 0.012], [0.134, 0.024, 0.226], 8);
                    for y in [0.024, 0.06] {
                        add([sign * 0.09, y, 0.018], [0.09, 0.014, 0.014], edging);
                    }
                }
            }
        }
        return;
    }
    let Some(tool) = held.tool else { return };
    match tool {
        Bow => {
            for sign in [-1., 1.] {
                add([0.06, sign * 0.063, 0.], [0.069, 0.018, 0.075], 7);
                add([-0.018, sign * 0.288, 0.], [0.061, 0.032, 0.066], 7);
            }
        }
        FishingRod => {
            add([0.065, -0.10, 0.], [0.048, 0.048, 0.092], 7);
            add([0.065, -0.10, 0.], [0.023, 0.023, 0.106], 8);
            for y in [0.09, 0.22, 0.30] {
                add([-(y - 0.02) * 0.158, y, 0.], [0.051, 0.014, 0.05], 7);
            }
        }
        Slingshot => {
            for sign in [-1., 1.] {
                add([0.104 * sign, 0.235, 0.], [0.066, 0.034, 0.066], 7);
            }
            for y in [-0.03, -0.08, -0.13, -0.18, -0.23] {
                add([0., y, 0.], [0.076, 0.032, 0.076], 5);
            }
        }
        Shears => {
            add([0., 0., 0.], [0.068, 0.07, 0.048], 8);
            add([0., 0., 0.], [0.041, 0.042, 0.06], 7);
        }
        FlintAndSteel => {
            add([-0.022, 0.175, 0.], [0.076, 0.046, 0.119], 1);
            add([0.027, 0.069, 0.], [0.092, 0.075, 0.12], 1);
            add([0., -0.2, 0.], [0.136, 0.058, 0.07], 5);
        }
        Eraser => {
            add([0., -0.061, 0.], [0.159, 0.04, 0.111], 5);
            add([0., 0.057, 0.], [0.159, 0.022, 0.111], 7);
            add([0., 0., 0.], [0.051, 0.052, 0.13], 8);
        }
        DraftingStamp => {
            add([0., -0.127, 0.], [0.302, 0.016, 0.302], 7);
            add([0., -0.045, 0.], [0.116, 0.039, 0.116], 5);
            add([0., 0.256, 0.], [0.105, 0.038, 0.105], 7);
            add([0., -0.178, 0.], [0.256, 0.016, 0.256], 8);
        }
        Spyglass => {
            for y in [0.02, 0.21, 0.246] {
                add([0., y, 0.], [0.14, 0.015, 0.14], 8);
            }
            add([0., -0.19, 0.], [0.111, 0.03, 0.111], 5);
        }
        GrapplingHook => {
            for y in [-0.147, -0.112, -0.077, -0.042] {
                add([0., y, 0.], [0.133, 0.025, 0.133], 9);
            }
            add([0., -0.23, 0.], [0.069, 0.07, 0.181], 8);
            add([0., 0.226, 0.], [0.078, 0.064, 0.078], 7);
        }
        Axe | Pickaxe | Shovel | Hoe | Scythe | Sword | Shield => unreachable!(),
    }
}

/// Furniture and machines whose inventory silhouette is smaller than their
/// collision cube. Keep recognisable faces on their own block textures.
pub(super) fn furnishing(
    id: crate::block::BlockId,
    registry: &crate::block::BlockRegistry,
) -> Option<Vec<Vertex>> {
    use crate::block::*;
    let mut mesh = Vec::new();
    let def = registry.get(id);
    let tile = |layer| super::FLAG | (super::BLOCK_START + layer);
    let mut block = |centre: [f32; 3], size: [f32; 3]| {
        item_model::push_cuboid(
            &mut mesh,
            centre.into(),
            size.into(),
            tile(def.tex_top),
            tile(def.tex_side),
            tile(def.tex_bottom),
        )
    };
    match id {
        FURNACE | FURNACE_LIT => {
            block([0., 0., 0.], [0.36, 0.38, 0.36]);
            for v in &mut mesh {
                if v.normal[2] != 1. {
                    v.tex_layer = tile(def.tex_top);
                }
            }
            for y in [-0.18, 0.18] {
                part(&mut mesh, [0., y, 0.], [0.387, 0.036, 0.387], 1);
            }
        }
        CAMPFIRE | CAMPFIRE_UNLIT => {
            for sign in [-1., 1.] {
                part(
                    &mut mesh,
                    [0., -0.097, 0.103 * sign],
                    [0.43, 0.087, 0.096],
                    13,
                );
                part(&mut mesh, [0.103 * sign, -0.02, 0.], [0.096, 0.09, 0.43], 0);
                for end in [-1., 1.] {
                    part(
                        &mut mesh,
                        [0.103 * sign, -0.02, 0.216 * end],
                        [0.068, 0.065, 0.009],
                        5,
                    );
                }
            }
            if id == CAMPFIRE {
                part(&mut mesh, [0., 0.06, 0.], [0.193, 0.098, 0.168], 14);
                part(&mut mesh, [-0.041, 0.13, 0.], [0.074, 0.115, 0.095], 9);
                part(&mut mesh, [0.049, 0.105, 0.], [0.051, 0.15, 0.068], 9);
                part(&mut mesh, [0.022, 0.192, 0.], [0.034, 0.047, 0.052], 9);
            }
        }
        VILLAGE_BELL | MARKET_BELL => {
            let metal = if id == VILLAGE_BELL { 7 } else { 4 };
            for (y, w, h) in [
                (-0.107, 0.32, 0.042),
                (-0.07, 0.26, 0.04),
                (0., 0.23, 0.1),
                (0.07, 0.19, 0.04),
                (0.103, 0.14, 0.027),
            ] {
                part(&mut mesh, [0., y, 0.], [w, h, w], metal);
            }
            part(&mut mesh, [0., -0.14, 0.], [0.064, 0.063, 0.064], 8);
            for x in [-0.04, 0.04] {
                part(&mut mesh, [x, 0.138, 0.], [0.025, 0.062, 0.028], metal);
            }
            part(&mut mesh, [0., 0.18, 0.], [0.105, 0.027, 0.028], metal);
        }
        CHEST | IRON_CHEST | COPPER_CHEST | DIAMOND_CHEST | SATORI_CHEST => {
            block([0., -0.045, 0.], [0.396, 0.216, 0.32]);
            block([0., 0.112, 0.], [0.406, 0.088, 0.33]);
            part(&mut mesh, [0., 0.063, 0.], [0.399, 0.018, 0.323], 8);
            part(&mut mesh, [0., 0.055, 0.173], [0.06, 0.084, 0.035], 7);
            part(&mut mesh, [0., 0.053, 0.193], [0.018, 0.037, 0.01], 8);
        }
        BED | PET_BED | CRAFTING_TABLE | REPAIR_BENCH | DRAFTING_TABLE | FEAST_TABLE
        | AUCTION_BLOCK => {
            let bed = matches!(id, BED | PET_BED);
            let height = if bed { 0.135 } else { 0.233 };
            block([0., height * 0.5, 0.], [0.438, 0.086, 0.317]);
            for x in [-0.169, 0.169] {
                for z in [-0.123, 0.123] {
                    part(&mut mesh, [x, -0.025, z], [0.044, height, 0.044], 0);
                }
            }
            if id == BED {
                part(&mut mesh, [-0.138, 0.13, 0.], [0.121, 0.041, 0.241], 10);
            }
            if id == PET_BED {
                for z in [-0.145, 0.145] {
                    part(&mut mesh, [0., 0.135, z], [0.435, 0.065, 0.026], 0);
                }
            }
        }
        CARPET | LOGIC_GATE => {
            block([0., 0., 0.], [0.39, 0.049, 0.369]);
            let turn = glam::Mat3::from_rotation_x(-0.73);
            for v in &mut mesh {
                v.position = (turn * Vec3::from(v.position)).to_array();
                v.normal = (turn * Vec3::from(v.normal)).to_array();
            }
        }
        _ => return None,
    }
    Some(mesh)
}
