//! Campfire contents are changing entities. Reading each slot directly avoids
//! remeshing a chunk or keeping a second cooking clock for joined players.
use crate::{block, campfire, entity_model, mesh::Vertex, world::World};
use glam::Vec3;

pub(crate) fn append(out: &mut Vec<Vertex>, world: &World, camera: &entity_model::EntityCull) {
    for ((x, y, z), fire) in world.iter_campfires() {
        if fire.slots.iter().all(|slot| slot.item.is_none()) {
            continue;
        }
        let centre = Vec3::new(x as f32 + 0.5, y as f32 + 1.0, z as f32 + 0.5);
        if centre.distance_squared(camera.eye) > 24.0 * 24.0
            || !entity_model::entity_in_view(camera, centre, 0.75, false)
            || !matches!(
                world.get_block(x, y, z),
                block::CAMPFIRE | block::CAMPFIRE_UNLIT
            )
        {
            continue;
        }
        let light = world.light_channels_at(centre.x, centre.y + 0.1, centre.z);
        for (i, slot) in fire.slots.iter().enumerate() {
            let Some(raw) = slot.item else { continue };
            let Some(cooked) = campfire::cooked_variant(raw) else {
                continue;
            };
            // Whole seconds coincide with the remote block view's rounding.
            let step = match slot.progress_ticks {
                campfire::COOK_TICKS_PER_ITEM.. => 3,
                140.. => 2,
                60.. => 1,
                _ => 0,
            };
            let mut food = crate::held_art::food_mesh(raw, cooked, step);
            let bottom = food.iter().map(|v| v.position[2]).fold(0.0, f32::min);
            let origin = centre
                + Vec3::new(
                    if i & 1 == 0 { -0.24 } else { 0.24 },
                    0.003,
                    if i < 2 { -0.24 } else { 0.24 },
                );
            for v in &mut food {
                let [u, h, d] = v.position;
                v.position = (origin + Vec3::new(u, d - bottom, -h) * 0.45).to_array();
                let [a, b, c] = v.normal;
                v.normal = [a, c, -b];
            }
            entity_model::apply_light_channels(&mut food, light);
            out.extend(food);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{campfire::CookSlot, item::MaterialId::*};

    #[test]
    fn every_recipe_has_four_different_surfaces() {
        let mut recipes = 0;
        for &raw in crate::inventory_explorer::ALL_MATERIAL_IDS {
            let Some(cooked) = campfire::cooked_variant(raw) else {
                continue;
            };
            recipes += 1;
            let tiles = (0..4)
                .map(|step| {
                    let mesh = crate::held_art::food_mesh(raw, cooked, step);
                    assert!(!mesh.is_empty(), "{raw:?} step {step}");
                    mesh[0].tex_layer
                })
                .collect::<std::collections::HashSet<_>>();
            assert_eq!(tiles.len(), 4, "{raw:?}");
        }
        assert_eq!(recipes, 8);
    }

    #[test]
    fn mixed_slots_remain_in_place_when_a_neighbour_is_collected() {
        let mut w = World::new();
        let pos = (1, 5, 1);
        w.set_block(1, 5, 1, block::CAMPFIRE);
        let camera = entity_model::EntityCull::for_camera(
            [1.5, 7., 1.5, 1.],
            glam::Mat4::IDENTITY.to_cols_array_2d(),
            4,
        );
        let draw = |world: &World| {
            let mut mesh = Vec::new();
            append(&mut mesh, world, &camera);
            let mut quadrants = [None; 4];
            for v in mesh {
                let [x, y, z] = v.position;
                assert!(
                    (1.0..2.0).contains(&x) && (1.0..2.0).contains(&z) && (6.0..6.25).contains(&y)
                );
                let q = usize::from(x > 1.5) + 2 * usize::from(z > 1.5);
                quadrants[q].get_or_insert(v.tex_layer);
            }
            quadrants
        };
        let mut expected = [None; 4];
        for (i, (raw, ticks)) in [(RawBeef, 0), (Corn, 60), (RawFish, 199), (Potato, 200)]
            .into_iter()
            .enumerate()
        {
            w.campfire_at_mut_or_default(pos).slots[i] = CookSlot {
                item: Some(raw),
                progress_ticks: ticks,
            };
            expected[i] = Some(
                crate::held_art::food_mesh(raw, campfire::cooked_variant(raw).unwrap(), i as u8)[0]
                    .tex_layer,
            );
            assert_eq!(draw(&w), expected);
        }
        w.set_block(1, 5, 1, block::CAMPFIRE_UNLIT);
        assert_eq!(draw(&w), expected);
        for i in [3, 1, 0, 2] {
            w.campfire_at_mut_or_default(pos).slots[i] = CookSlot::default();
            expected[i] = None;
            assert_eq!(draw(&w), expected);
        }
    }
}
