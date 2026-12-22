//! Floor pickups. Keep the full visual identity until the same model the
//! player sees in the hand has been selected. A tool tier alone cannot name
//! a tool, even though the old tier texture happens to depict a pickaxe.

use std::{cell::RefCell, collections::VecDeque};

use glam::{Mat3, Vec3};

use super::{EntityCull, apply_light_channels, entity_in_view};
use crate::{
    block::{self, BlockRegistry},
    crafting::ToolType,
    entity::{ItemEntity, Position},
    held_art, inventory,
    item_model::{self, HeldItem},
    mesh::Vertex,
    protocol::{ItemRef, WireItem},
    remote_entities::{RemoteItem, RemoteItems},
    viewmodel::HandSide,
};

/// Full tools and armour are authoritative. The shared pair names only
/// blocks and materials losslessly. Plans and authored books have no shared
/// ground representation, so this never tries to recover their contents.
fn remote_look(drop: &RemoteItem, registry: &BlockRegistry) -> Option<HeldItem> {
    if drop.full != WireItem::None {
        return inventory::item_from_wire_full(&drop.full)
            .as_ref()
            .map(HeldItem::of);
    }
    if matches!(drop.item, ItemRef::Tool(0..=4)) {
        return Some(drop.item.into());
    }
    let (kind, id) = drop.item.to_wire();
    inventory::item_from_ref(kind, id, registry)
        .as_ref()
        .map(HeldItem::of)
}

/// Build a foot-anchored model once. Spin around the object's centre,
/// not the grip (which is well towards the end of a long handle).
fn model(look: HeldItem, registry: &BlockRegistry) -> Vec<Vertex> {
    if look.item == ItemRef::Block(block::LANTERN) {
        let mut mesh = crate::lantern::drop_mesh(registry);
        for v in &mut mesh {
            v.position[1] += crate::lantern::DROP_HALF_HEIGHT;
        }
        return mesh;
    }
    if let ItemRef::Tool(tier) = look.item
        && look.tool.is_none()
    {
        // The legacy pair can identify a material but no particular implement.
        let layer = held_art::SURFACE + u32::from(tier);
        let mut mesh = Vec::new();
        item_model::push_cuboid(
            &mut mesh,
            Vec3::Y * 0.12,
            Vec3::new(0.075, 0.24, 0.075),
            layer,
            layer,
            layer,
        );
        return mesh;
    }

    let mut mesh = held_art::mesh(look, registry, HandSide::Right, 0);
    let telescope = look.tool == Some(ToolType::Spyglass);
    if telescope {
        for v in &mut mesh {
            let lay = |[x, y, z]: [f32; 3]| [y, -x, z];
            v.position = lay(v.position);
            v.normal = lay(v.normal);
        }
    }
    let (lo, hi) = mesh.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), vertex| {
            let p = Vec3::from(vertex.position);
            (lo.min(p), hi.max(p))
        },
    );
    let mut centre = (lo + hi) * 0.5;
    centre.y = lo.y;
    let span = (hi - lo).max_element();
    // Ordinary cubes keep their 0.2-block size. Thin silhouettes benefit
    // from a little more room to read, particularly against grass.
    let cube = matches!(look.item, ItemRef::Block(_))
        && mesh.len() == 36
        && (hi - lo).min_element() > 0.39;
    let scale = if telescope || cube {
        0.5
    } else {
        item_model::DROP_SPRITE_WIDTH / span.max(0.001)
    };
    for v in &mut mesh {
        v.position = ((Vec3::from(v.position) - centre) * scale).to_array();
    }
    mesh
}

type CachedModel = (HeldItem, Vec<Vertex>);
thread_local! {
    // Only immutable appearance data and atlas indices. Resource packs
    // replace pixels in the bound sheet, leaving these indices unchanged.
    static MODELS: RefCell<VecDeque<CachedModel>> = const { RefCell::new(VecDeque::new()) };
}

fn with_model(look: HeldItem, registry: &BlockRegistry, draw: impl FnOnce(&[Vertex])) {
    if let Some((slot, material)) = look.armour {
        return crate::armour_model::with_drop_mesh(slot, material, draw);
    }
    MODELS.with_borrow_mut(|cache| {
        if let Some((_, mesh)) = cache.iter().find(|(k, _)| *k == look) {
            return draw(mesh);
        }
        if cache.len() == 64 {
            cache.pop_front();
        }
        let mesh = model(look, registry);
        draw(&mesh);
        cache.push_back((look, mesh));
    });
}

/// A distant pile of harvested materials would otherwise emit thousands
/// of subpixel bevels per stack. Use the same cut-out artwork face-on.
/// The extra HUD page (including the book) is absent from the held atlas.
fn distant_material(look: HeldItem) -> Option<u32> {
    let ItemRef::Material(id) = look.item else {
        return None;
    };
    let tile = crate::inventory_art::tile(0x10000 + u32::from(id))?;
    (tile < crate::inventory_art::SURFACE_START)
        .then_some(held_art::FLAG | crate::mesh::CUTOUT_FLAG | tile)
}

/// One pass over the two sources. Frustum and range checks use the actual
/// viewport camera, including split-screen and a detached Director camera.
pub(crate) fn append(
    out: &mut Vec<Vertex>,
    ecs: &hecs::World,
    remote: &RemoteItems,
    registry: &BlockRegistry,
    time_ticks: u32,
    camera: &EntityCull,
    light_at: impl Fn(Vec3) -> (f32, f32),
) {
    let seconds = time_ticks as f32 / 20.;
    let lift = Vec3::Y * (0.08 + (seconds * 2.).sin() * 0.06);
    let turn = Mat3::from_rotation_y(-seconds * 0.9);
    let visible = |pos: Vec3| {
        camera.eye.distance_squared(pos) >= 0.05
            && entity_in_view(camera, pos + Vec3::Y * 0.28, 0.5, false)
    };
    let mut draw = |pos: Vec3, look: HeldItem| {
        let start = out.len();
        let foot = pos + lift;
        if camera.eye.distance_squared(pos) > 24. * 24.
            && let Some(layer) = distant_material(look)
        {
            let radius = item_model::DROP_SPRITE_WIDTH * 0.5;
            let centre = foot + Vec3::Y * radius;
            let n = (camera.eye - centre).normalize();
            let right = Vec3::Y.cross(n).try_normalize().unwrap_or(Vec3::X);
            let up = n.cross(right) * radius;
            let r = right * radius;
            super::push_textured_quad(
                out,
                layer,
                n.into(),
                centre - r - up,
                centre + r - up,
                centre + r + up,
                centre - r + up,
            );
        } else {
            with_model(look, registry, |mesh| {
                out.extend(mesh.iter().copied().map(|mut v| {
                    v.position = (turn * Vec3::from(v.position) + foot).to_array();
                    v.normal = (turn * Vec3::from(v.normal)).to_array();
                    v
                }));
            });
        }
        apply_light_channels(&mut out[start..], light_at(pos));
    };
    for (_, (pos, item)) in ecs.query::<(&Position, &ItemEntity)>().iter() {
        if visible(pos.0) {
            draw(pos.0, HeldItem::of(&item.stack.item));
        }
    }
    if !remote.is_empty() {
        for drop in remote.iter() {
            if visible(drop.pos)
                && let Some(look) = remote_look(drop, registry)
            {
                draw(drop.pos, look);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        book::BookData,
        crafting::{Tool, ToolMaterial},
        inventory_explorer,
        item::{Item, ItemStack, MaterialId},
        protocol::{EntityKind, EntitySpawn},
    };

    fn camera() -> EntityCull {
        let proj = glam::Mat4::perspective_rh(1., 1., 0.1, 120.);
        EntityCull::for_camera([0., 0., 0., 1.], proj.to_cols_array_2d(), 6)
    }

    fn local(item: Item, registry: &BlockRegistry, z: f32, ticks: u32) -> Vec<Vertex> {
        let mut ecs = hecs::World::new();
        crate::entity::spawn_item(&mut ecs, Vec3::Z * z, ItemStack { item, count: 1 }, 0);
        let mut out = Vec::new();
        append(
            &mut out,
            &ecs,
            &RemoteItems::default(),
            registry,
            ticks,
            &camera(),
            |_| (0.3, 0.7),
        );
        out
    }

    fn joined(item: &Item, registry: &BlockRegistry) -> Vec<Vertex> {
        let (item_kind, item_id) = inventory::item_to_ref(item).to_wire();
        let mut remote = RemoteItems::default();
        remote.apply(
            &[EntitySpawn {
                id: 1,
                kind: EntityKind::Item,
                x: 0.,
                y: 0.4, // spawn_item's initial lift
                z: -2.,
                yaw: 0.,
                health: 0,
                item_kind,
                item_id,
                item_count: 1,
                full_item: inventory::item_to_wire_shared(item),
            }],
            &[],
            &[],
        );
        let mut out = Vec::new();
        append(
            &mut out,
            &hecs::World::new(),
            &remote,
            registry,
            0,
            &camera(),
            |_| (0.3, 0.7),
        );
        out
    }

    fn bounds(v: &[Vertex]) -> (Vec3, Vec3) {
        v.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), v| {
                let p = Vec3::from(v.position);
                (lo.min(p), hi.max(p))
            },
        )
    }

    #[test]
    fn every_inventory_drop_keeps_its_model_locally_and_when_joined() {
        let registry = BlockRegistry::new();
        for entry in inventory_explorer::enumerate_all_items(&registry) {
            let item = entry.item;
            let ground = local(item.clone(), &registry, -2., 0);
            let peer = joined(&item, &registry);
            assert!(!ground.is_empty(), "missing {}", entry.label);
            assert!(
                bytemuck::cast_slice::<_, u8>(&ground) == bytemuck::cast_slice::<_, u8>(&peer),
                "joined {} differs",
                entry.label
            );
            let (lo, hi) = bounds(&ground);
            assert!(
                (lo.y - 0.48).abs() < 0.001 && hi.y - lo.y <= 0.401,
                "height of {}: {lo}..{hi}",
                entry.label
            );
            let expected = match &item {
                Item::Armour(a) => crate::armour_model::drop_mesh(a.slot, a.material),
                Item::Block(block::LANTERN) => crate::lantern::drop_mesh(&registry),
                _ => held_art::mesh(HeldItem::of(&item), &registry, HandSide::Right, 0),
            };
            assert_eq!(ground.len(), expected.len(), "{}", entry.label);
            assert!(
                ground
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.tex_layer == b.tex_layer && a.uv == b.uv),
                "wrong surface on {}",
                entry.label
            );
            match item {
                Item::Block(block::STONE) => {
                    assert_eq!(ground.len(), 36);
                    assert!(((hi - lo) - Vec3::splat(0.2)).length() < 0.001);
                }
                Item::Block(block::TORCH | block::LANTERN) => {
                    let size = hi - lo;
                    assert!(
                        ground.len() > 108
                            && size.y > 0.3
                            && size.y > 1.3 * size.x
                            && size.y > 1.3 * size.z
                    );
                }
                Item::Tool(t) => {
                    assert!(
                        ground.len() > 36
                            && ground.iter().all(|v| v.tex_layer & held_art::FLAG != 0)
                    );
                    if t.tool_type == ToolType::Spyglass {
                        assert!(hi.y - lo.y < 0.2 && hi.x - lo.x > 0.25);
                    }
                }
                _ => {}
            }
        }
        MODELS.with_borrow(|cache| assert!(cache.len() <= 64));
    }

    #[test]
    fn tier_alone_never_claims_a_pickaxe_and_invalid_refs_do_not_draw() {
        let reg = BlockRegistry::new();
        let mut drop = RemoteItem {
            pos: Vec3::ZERO,
            item: ItemRef::Tool(2),
            full: WireItem::None,
            count: 1,
        };
        let marker = model(remote_look(&drop, &reg).unwrap(), &reg);
        assert!(marker.iter().all(|v| v.tex_layer == held_art::SURFACE + 2));
        for bad in [
            ItemRef::Empty,
            ItemRef::Tool(5),
            ItemRef::Material(u16::MAX),
            ItemRef::Block(u16::MAX),
        ] {
            drop.item = bad;
            assert_eq!(remote_look(&drop, &reg), None);
        }
        drop.item = ItemRef::Tool(2);
        drop.full = WireItem::Tool {
            tool_type: 255,
            material: 2,
            durability: 6,
        };
        assert_eq!(remote_look(&drop, &reg), None);
        let mut sword = Tool::new(ToolType::Sword, ToolMaterial::Iron);
        sword.durability = 37;
        let sword = Item::Tool(sword);
        drop.full = inventory::item_to_wire_shared(&sword);
        assert_eq!(remote_look(&drop, &reg), Some(HeldItem::of(&sword)));
    }

    #[test]
    fn private_drops_show_their_local_art_without_a_shared_payload() {
        let reg = BlockRegistry::new();
        for item in [
            Item::Plan(Box::new(crate::plan::PlanData::placeholder())),
            Item::Book(Box::new(BookData::stand_in(false))),
            Item::Book(Box::new(BookData::stand_in(true))),
        ] {
            let hand = held_art::mesh(HeldItem::of(&item), &reg, HandSide::Right, 0);
            let drop = local(item.clone(), &reg, -2., 0);
            assert!(!drop.is_empty() && drop.len() == hand.len());
            assert!(joined(&item, &reg).is_empty());
        }
    }

    #[test]
    fn moving_drops_use_the_viewport_and_sample_both_light_channels() {
        let reg = BlockRegistry::new();
        let food = Item::Material(MaterialId::Bread);
        let near = local(food.clone(), &reg, -3., 15);
        let far = local(food.clone(), &reg, -30., 15);
        assert!(near.len() > 36);
        assert_eq!(far.len(), 6);
        assert!(far.iter().all(|v| v.tex_layer == near[0].tex_layer));
        assert!(
            near.iter()
                .chain(&far)
                .all(|v| v.light == 0.3 && v.sky_light == 0.7)
        );
        assert!(bounds(&near).0.y > 0.53);
        assert!(local(food.clone(), &reg, 30., 0).is_empty());
        assert!(local(food, &reg, -200., 0).is_empty());
        assert!(local(Item::Material(MaterialId::Book), &reg, -30., 0).len() > 36);
    }
}
