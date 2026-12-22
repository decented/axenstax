use super::*;

#[test]
fn all_inventory_entries_have_a_textured_hand_mesh() {
    let registry = BlockRegistry::new();
    let end = BLOCK_START + crate::texture_gen::texture_count();
    for entry in crate::inventory_explorer::enumerate_all_items(&registry) {
        let held = HeldItem::of(&entry.item);
        let vertices = mesh(held, &registry, HandSide::Right, 0);
        assert!(!vertices.is_empty(), "no hand mesh for {}", entry.label);
        assert!(
            vertices.iter().all(|v| v.tex_layer & FLAG != 0
                && (v.tex_layer & 0xffff) < end
                && v.uv.iter().all(|f| f.is_finite())
                && Vec3::from(v.position).is_finite()),
            "invalid hand surface on {}",
            entry.label
        );
    }
}

#[test]
fn books_show_the_cover_and_seal_without_sending_content() {
    use crate::{
        book::BookData,
        item::Item,
        protocol::{HeldWire, item_kind},
    };
    let reg = BlockRegistry::new();
    for signed in [false, true] {
        let mut data = BookData::stand_in(signed);
        data.pages.push("Local page".to_owned());
        if signed {
            data.title = Some("Local title".to_owned());
        }
        let book = Item::Book(Box::new(data));
        let wire = HeldWire::of(Some(&book));
        assert_eq!(
            wire,
            HeldWire {
                kind: item_kind::BOOK,
                id: u16::from(signed),
                tool: HeldWire::NO_TOOL
            }
        );
        assert_eq!(
            wire,
            HeldWire::of(Some(&Item::Book(Box::new(BookData::stand_in(signed)))))
        );
        assert_eq!(crate::inventory::item_to_ref(&book), ItemRef::Empty);
        let held = HeldItem::from_wire(wire);
        assert_eq!(held, HeldItem::of(&book));
        assert!(!held.is_empty());
        let cover = mesh(held, &reg, HandSide::Left, 0);
        assert_eq!(cover.iter().any(|v| v.tex_layer == SURFACE + 14), signed);
        assert!(HeldItem::from_wire(HeldWire { id: 2, ..wire }).is_empty());
    }
}

#[test]
fn actual_tools_are_stepped_and_keep_their_tier_and_working_length() {
    let reg = BlockRegistry::new();
    for (kind, tier) in crate::inventory_explorer::all_tool_combos() {
        let item = crate::item::Item::Tool(crate::crafting::Tool::new(kind, tier));
        for side in [HandSide::Left, HandSide::Right] {
            let v = mesh(HeldItem::of(&item), &reg, side, 0);
            assert!(v.len() >= 6 * 36, "{kind:?} lacks its fittings");
            if matches!(
                kind,
                ToolType::Pickaxe
                    | ToolType::Axe
                    | ToolType::Shovel
                    | ToolType::Sword
                    | ToolType::Hoe
                    | ToolType::Scythe
            ) {
                let mut heights = std::collections::BTreeSet::new();
                let mut reach = 0_f32;
                for vertex in v.iter().filter(|v| v.tex_layer == SURFACE + tier as u32) {
                    let p = Vec3::from(vertex.position);
                    reach = reach.max(p.length());
                    heights.insert((p.y * 1000.).round() as i32);
                }
                assert!(heights.len() >= 8, "{kind:?} {tier:?} lacks a stepped head");
                let min = if kind == ToolType::Sword { 0.82 } else { 0.65 };
                assert!(reach > min, "{kind:?} {tier:?} only reaches {reach}");
            }
        }
    }
}

#[test]
fn striking_heads_lead_the_handle_in_either_hand() {
    for side in [HandSide::Right, HandSide::Left] {
        for kind in [ToolType::Axe, ToolType::Pickaxe, ToolType::Hoe] {
            let tool = working_tool(kind, 2, side);
            let head = tool.iter().filter(|v| v.tex_layer == SURFACE + 2);
            let tip = head
                .clone()
                .map(|v| Vec3::from(v.position))
                .min_by(|a, b| a.z.total_cmp(&b.z))
                .unwrap();
            assert!(
                tip.z < -0.23 && tip.x.abs() < 0.14,
                "{side:?} {kind:?}: cutting end at {tip:?}"
            );
            if kind == ToolType::Pickaxe {
                let back = head.map(|v| v.position[2]).fold(f32::MIN, f32::max);
                assert!(
                    -tip.z > back + 0.07,
                    "{side:?}: pick and heel project equally far"
                );
            }
        }
    }
}

#[test]
fn bow_string_sits_behind_the_gripped_stave_in_both_hands() {
    let reg = BlockRegistry::new();
    let item = crate::item::Item::Tool(crate::crafting::Tool::new(
        ToolType::Bow,
        crate::crafting::ToolMaterial::Wood,
    ));
    for side in [HandSide::Left, HandSide::Right] {
        let bow = mesh(HeldItem::of(&item), &reg, side, 0);
        let string: Vec<_> = bow.iter().filter(|v| v.tex_layer == LINE_SURFACE).collect();
        let wrap: Vec<_> = bow.iter().filter(|v| v.tex_layer == SURFACE + 5).collect();
        assert!(!wrap.is_empty() && !string.is_empty());
        let centre = wrap.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / wrap.len() as f32;
        assert!(centre.length() < 0.001, "{side:?}: handle at {centre:?}");
        assert!(
            string
                .iter()
                .all(|v| v.position[2] > 0.07 && v.position[0].abs() < 0.04)
        );
    }
}

#[test]
fn held_fittings_are_centred_and_present_their_working_face() {
    use crate::block::{BUTTON, GLASS_PANE, ITEM_FRAME, PRESSURE_PLATE};
    let reg = BlockRegistry::new();
    for id in [BUTTON, GLASS_PANE, ITEM_FRAME, PRESSURE_PLATE] {
        for side in [HandSide::Left, HandSide::Right] {
            let mesh = shaped_block(id, &reg, side);
            let (lo, hi) = mesh.iter().fold((Vec3::ONE, -Vec3::ONE), |(lo, hi), v| {
                let p = Vec3::from(v.position);
                (lo.min(p), hi.max(p))
            });
            assert!(
                (hi + lo).length() < 0.002,
                "{id}: held at its mounting offset"
            );
            if id != BUTTON {
                assert!(
                    hi.x - lo.x > 0.20 && hi.y - lo.y > 0.15,
                    "{id}: edge-on in the palm"
                );
            }
        }
    }
}

#[test]
fn the_shield_handle_faces_the_holder_and_the_boss_faces_out() {
    let reg = BlockRegistry::new();
    let item = crate::item::Item::Tool(crate::crafting::Tool::new(
        ToolType::Shield,
        crate::crafting::ToolMaterial::Wood,
    ));
    let held = HeldItem::of(&item);
    let depth = |v: &[Vertex], layer| {
        let mut n = 0;
        let z: f32 = v
            .iter()
            .filter(|v| v.tex_layer == layer)
            .map(|v| {
                n += 1;
                v.position[2]
            })
            .sum();
        assert!(n > 0);
        z / n as f32
    };
    let local = shield();
    assert!(depth(&local, SURFACE + 5) < depth(&local, SHIELD_PLANK) - 0.08);
    assert!(
        local
            .iter()
            .any(|v| v.tex_layer == SURFACE + 2 && v.position[2] > 0.075)
    );
    for side in [HandSide::Left, HandSide::Right] {
        let (_, first) = crate::viewmodel::build_viewmodel_vertices(
            side,
            held,
            0.,
            0.,
            0,
            &reg,
            crate::skin_uv::ArmModel::Classic,
            16. / 9.,
        );
        assert!(depth(&first, SURFACE + 5) > depth(&first, SHIELD_PLANK) + 0.08);
    }
}

/// The named surfaces are the baked palette's: the index of each name in `handheld.py`'s `SURFACES`.
#[test]
fn the_named_surfaces_match_the_baked_palette() {
    let src = include_str!("../../../textures/icons-src/handheld.py");
    let list = src
        .split("SURFACES = [")
        .nth(1)
        .and_then(|r| r.split(']').next())
        .expect("the palette list");
    let names: Vec<&str> = list
        .lines()
        .filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next())
        .collect();
    assert_eq!(names.len() as u32, SURFACES, "{names:?}");
    assert_eq!(names[IRON as usize], "iron");
    assert_eq!(names[GLASS as usize], "glass");
}

/// The held Gas Works (S8a diff review, minor): above its Bloomery station the dome reads as glass held by
/// iron bands: only those two surfaces above it (no wax and no brass), and both present.
#[test]
fn the_held_gas_works_dome_is_glass_in_iron_bands() {
    let model = station(crate::block::GAS_WORKS).expect("a station model");
    // The station's top slab ends at y = 0.137; everything above it is the dome and its bands.
    let dome: Vec<_> = model.iter().filter(|v| v.position[1] > 0.14).collect();
    assert!(!dome.is_empty());
    assert!(
        dome.iter()
            .all(|v| v.tex_layer == SURFACE + GLASS || v.tex_layer == SURFACE + IRON),
        "only glass and iron above the station"
    );
    let glass = dome
        .iter()
        .filter(|v| v.tex_layer == SURFACE + GLASS)
        .count();
    let iron = dome
        .iter()
        .filter(|v| v.tex_layer == SURFACE + IRON)
        .count();
    assert!(
        glass > 0 && iron > 0,
        "a glass dome ({glass} vertices) in iron bands ({iron})"
    );
    // The Bloomery under the same station keeps its own top (not glass).
    let bloomery = station(crate::block::BLOOMERY).expect("a station model");
    assert!(bloomery.iter().all(|v| v.tex_layer != SURFACE + GLASS));
}

#[test]
fn a_plain_block_has_detail_between_its_original_texels() {
    let tile = block_face(&[170; 16 * 16 * 4]);
    assert_eq!(tile.dimensions(), (32, 32));
    assert_ne!(tile.get_pixel(0, 0), tile.get_pixel(1, 0));
}

#[test]
fn carried_furnaces_keep_a_single_opening_and_plans_show_each_exposure() {
    use crate::block;
    let registry = BlockRegistry::new();
    for id in [block::FURNACE, block::FURNACE_LIT] {
        let face = FLAG | (BLOCK_START + registry.get(id).tex_side);
        let model = mesh(ItemRef::Block(id).into(), &registry, HandSide::Right, 0);
        let front: Vec<_> = model.iter().filter(|v| v.tex_layer == face).collect();
        assert_eq!(front.len(), 6);
        assert!(front.iter().all(|v| v.normal == [0., 0., 1.]));
    }
    for plan_stage in 0..=4 {
        let plan = HeldItem {
            plan: true,
            plan_stage,
            ..HeldItem::EMPTY
        };
        let model = mesh(plan, &registry, HandSide::Left, 0);
        let tile = inventory_art::tile(0x40000 + u32::from(plan_stage)).unwrap();
        assert!(!model.is_empty() && model.iter().all(|v| v.tex_layer & 0xffff == tile));
    }
}

#[test]
fn non_cubic_placeables_keep_their_icon_contours_in_both_hands() {
    use crate::block::*;
    let registry = BlockRegistry::new();
    for id in [
        BLUEPRINT_PAPER,
        LATENT_PRINT,
        CYANOTYPE_PRINT,
        DRYING_RACK,
        AGING_RACK,
        COMMONS_SHELF,
        TENT,
        TROPHY_WALL,
        BOUNTY_BOARD,
        SITE_BOARD,
        PLOT_MARKER,
        ITEM_FRAME,
        IRON_BARS,
        ARCHITECT_PLAQUE,
        CAMPFIRE_SMOKE,
        GRAVE,
    ]
    .into_iter()
    .chain(WALLPAPER_WHITE..=WALLPAPER_LIGHT_GREY)
    .chain(WALLPAPER_BROWN..=WALLPAPER_MAGENTA)
    .chain(PAPER_LANTERN_WHITE..=PAPER_LANTERN_MAGENTA)
    .chain(BANNER_WHITE..=BANNER_MAGENTA)
    .chain(SAIL_WHITE..=SAIL_MAGENTA)
    {
        let tile = inventory_art::tile(u32::from(id)).unwrap();
        for side in [HandSide::Left, HandSide::Right] {
            let model = mesh(ItemRef::Block(id).into(), &registry, side, 0);
            assert!(
                model.len() > 36 && model.iter().all(|v| v.tex_layer & 0xffff == tile),
                "block {id}"
            );
        }
    }
}
