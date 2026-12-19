//! Carried items have their own nearest-sampled 32-texel tiles and hand-space meshes.
use std::{cell::RefCell, collections::HashMap, sync::OnceLock};

use glam::{Mat3, Vec3};
use image::RgbaImage;

use crate::{
    block::BlockRegistry,
    crafting::ToolType,
    inventory_art,
    item_model::{self, HeldItem, ItemLook},
    mesh::Vertex,
    protocol::ItemRef,
    viewmodel::HandSide,
};

const FLAG: u32 = 1 << 20;
const TILE: u32 = 32;
const COLUMNS: u32 = 32;
const WIDTH: u32 = TILE * COLUMNS;
const SURFACES: u32 = 15;
const BLOCK_START: u32 = inventory_art::SURFACE_START + SURFACES;
const SURFACE: u32 = FLAG | inventory_art::SURFACE_START;
pub(crate) const LINE_SURFACE: u32 = SURFACE + 6;
/// Surface indices by name, in the order of `SURFACES` in `game/textures/icons-src/handheld.py` (the baked
/// held atlas): pinned by `the_named_surfaces_match_the_baked_palette`.
const IRON: u32 = 2;
const GLASS: u32 = 11;
pub(crate) const SHIELD_PLANK: u32 = FLAG | (BLOCK_START + crate::block::TEX_OAK_PLANKS);

fn artwork() -> &'static RgbaImage {
    static IMAGE: OnceLock<RgbaImage> = OnceLock::new();
    IMAGE.get_or_init(|| {
        let mut page = image::load_from_memory(include_bytes!("../assets/icons/held-32.webp"))
            .expect("embedded handheld art")
            .into_rgba8();
        // Icons redrawn since the last full bake (`generate.py --patch`).
        crate::inventory_art::patch_held(&mut page, COLUMNS);
        page
    })
}

/// At hand distance a block face gets a bevel between differing texels and a small grain.
/// Higher-resolution packs contribute their own detail down to the carried resolution.
fn block_face(layer: &[u8]) -> RgbaImage {
    let side = crate::texture_registry::square_side(layer.len());
    let mut tile = RgbaImage::new(TILE, TILE);
    if side == 0 || layer.len() != (side * side * 4) as usize {
        return tile;
    }
    let pixel = |x: u32, y: u32| (4 * (y * side + x)) as usize;
    for (x, y, p) in tile.enumerate_pixels_mut() {
        let sx = x * side / TILE;
        let sy = y * side / TILE;
        let i = pixel(sx, sy);
        p.0.copy_from_slice(&layer[i..i + 4]);
        if side < TILE {
            let dx = if x.is_multiple_of(2) { -1 } else { 1 };
            let dy = if y.is_multiple_of(2) { -1 } else { 1 };
            let ax = pixel(sx.saturating_add_signed(dx).min(side - 1), sy);
            let ay = pixel(sx, sy.saturating_add_signed(dy).min(side - 1));
            let grain = ((x * 19 + y * 31 + x * y * 7) % 9) as i16 - 4;
            for c in 0..3 {
                let base = i16::from(layer[i + c]);
                let neighbour = |j: usize| {
                    if layer[j + 3] < 128 {
                        base
                    } else {
                        i16::from(layer[j + c])
                    }
                };
                p[c] = ((6 * base + neighbour(ax) + neighbour(ay)) / 8 + grain).clamp(0, 255) as u8;
            }
        }
    }
    tile
}

pub(crate) fn texture_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layers: &[Vec<u8>],
    appended: &[Vec<u8>],
) -> wgpu::TextureView {
    let height = (BLOCK_START + (layers.len() + appended.len()) as u32).div_ceil(COLUMNS) * TILE;
    let mut sheet = RgbaImage::new(WIDTH, height.max(artwork().height()));
    image::imageops::replace(&mut sheet, artwork(), 0, 0);
    for (i, layer) in layers.iter().chain(appended).enumerate() {
        let tile = BLOCK_START + i as u32;
        image::imageops::replace(
            &mut sheet,
            &block_face(layer),
            i64::from(tile % COLUMNS * TILE),
            i64::from(tile / COLUMNS * TILE),
        );
    }
    let size = wgpu::Extent3d {
        width: WIDTH,
        height: sheet.height(),
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("32-texel carried items"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        &sheet,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(WIDTH * 4),
            rows_per_image: Some(sheet.height()),
        },
        size,
    );
    tex.create_view(&Default::default())
}

thread_local! {
    static CUTOUTS: RefCell<HashMap<(u32, usize), Vec<Vertex>>> = RefCell::new(HashMap::new());
}

fn cutout(tile: u32, width: f32, bites: usize) -> Vec<Vertex> {
    CUTOUTS.with_borrow_mut(|meshes| {
        meshes
            .entry((tile, bites))
            .or_insert_with(|| {
                let mut texels = Vec::new();
                let mut mask = [0u32; 32];
                for y in 0..TILE {
                    for x in 0..TILE {
                        if artwork().get_pixel(tile % COLUMNS * TILE + x, tile / COLUMNS * TILE + y)
                            [3]
                            >= 128
                        {
                            mask[y as usize] |= 1u32 << x;
                            texels.push((x as i32, y as i32));
                        }
                    }
                }
                let total = texels.len();
                for (i, &aim) in [9, 23, 16].iter().take(bites).enumerate() {
                    let Some(&(cx, cy)) =
                        texels.iter().min_by_key(|(x, y)| (x - aim).pow(2) + y * y)
                    else {
                        break;
                    };
                    texels
                        .sort_unstable_by_key(|&(x, y)| ((x - cx).pow(2) + (y - cy).pow(2), y, x));
                    let count = (total * [28, 27, 25][i] / 100).max(1).min(texels.len());
                    for (x, y) in texels.drain(..count) {
                        mask[y as usize] &= !(1u32 << x);
                    }
                }
                let opaque = |x: i32, y: i32| {
                    (0..32).contains(&x)
                        && (0..32).contains(&y)
                        && mask[y as usize] & (1u32 << x) != 0
                };
                item_model::triangles_of(
                    FLAG | tile,
                    &item_model::outline_quads(32, opaque, width, 0.105, bites == 0),
                )
            })
            .clone()
    })
}

fn surface_for(v: &Vertex, held: HeldItem) -> u32 {
    use crate::block::*;
    use crate::entity_model::*;
    if let Some((_, mat)) = held.armour {
        use crate::armour::ArmourMaterial::*;
        let palette = crate::armour_model::palette(mat);
        if v.tex_layer == palette.dark.layer && v.uv == palette.dark.uv() {
            return 8;
        }
        return match mat {
            Leather => 5,
            Iron => 2,
            Diamond => 3,
            Satori => 4,
            Chainmail => 1,
            Rubber => 8,
        };
    }
    match v.tex_layer {
        TEX_ITEM_STICK | TEX_ITEM_TOOL_WOOD | TEX_OAK_PLANKS => 0,
        TEX_ITEM_TOOL_STONE => 1,
        TEX_ITEM_TOOL_IRON | TEX_ITEM_IRON_INGOT => 2,
        TEX_ITEM_TOOL_DIAMOND => 3,
        TEX_ITEM_SATORI => 4,
        TEX_ITEM_LEATHER => 5,
        TEX_ITEM_STRING => LINE_SURFACE - SURFACE,
        TEX_CABLE_COPPER | TEX_COPPER_CHEST_SIDE | TEX_COPPER_CHEST_TOP => 7,
        TEX_ITEM_WOOL => 10,
        TEX_ITEM_RED_DYE => 14,
        TEX_GLASS => 11,
        _ => 8,
    }
}

fn skin_parts(mesh: &mut [Vertex], held: HeldItem) {
    for face in mesh.as_chunks_mut::<6>().0 {
        let layer = SURFACE + surface_for(&face[0], held);
        for (v, uv) in
            face.iter_mut()
                .zip([[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]])
        {
            v.tex_layer = layer;
            v.uv = uv;
        }
    }
}

/// Outer boss towards +Z, leather handgrip behind the boards on −Z.
fn shield() -> Vec<Vertex> {
    let mut mesh = Vec::new();
    let mut part = |centre: [f32; 3], size: [f32; 3], layer| {
        item_model::push_cuboid(&mut mesh, centre.into(), size.into(), layer, layer, layer);
    };
    for y in [-0.2325, -0.0775, 0.0775, 0.2325] {
        part([0., y, 0.], [0.46, 0.151, 0.06], SHIELD_PLANK);
    }
    for sign in [-1., 1.] {
        part([0., sign * 0.31, 0.], [0.52, 0.04, 0.08], SURFACE + 2);
        part([sign * 0.25, 0., 0.], [0.04, 0.58, 0.08], SURFACE + 2);
        part(
            [sign * 0.085, -0.16, -0.065],
            [0.035, 0.055, 0.08],
            SURFACE + 7,
        );
    }
    part([0., 0., 0.052], [0.14, 0.14, 0.06], SURFACE + 2);
    part([0., -0.16, -0.10], [0.20, 0.05, 0.035], SURFACE + 5);
    mesh
}

/// Bevel an outline towards a narrower central face. Mirroring swaps the winding
/// through the normal check, so either hand has a properly lit cutting edge.
fn bevel(
    mesh: &mut Vec<Vertex>,
    outline: &[[f32; 2]],
    thickness: f32,
    surface: u32,
    side: HandSide,
) {
    let centre = outline
        .iter()
        .map(|p| glam::Vec2::from(*p))
        .sum::<glam::Vec2>()
        / outline.len() as f32;
    let point = |p: [f32; 2], inset: f32, z: f32| {
        let p = glam::Vec2::from(p).lerp(centre, inset);
        Vec3::new(p.x * side.sign(), p.y, z)
    };
    let mut triangle = |mut p: [Vec3; 3], outward: Vec3| {
        let mut normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if normal.dot(outward) < 0. {
            p.swap(1, 2);
            normal = -normal;
        }
        for pos in p {
            mesh.push(Vertex {
                position: pos.to_array(),
                normal: normal.to_array(),
                tex_layer: SURFACE + surface,
                uv: [
                    (pos.x * 1.7 + 0.5).clamp(0., 1.),
                    (0.55 - pos.y * 1.4).clamp(0., 1.),
                ],
                light: Vertex::FULL_BRIGHT,
                sky_light: 0.,
            });
        }
    };
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        for sign in [-1., 1.] {
            let z = thickness * sign;
            let (aa, bb) = (point(a, 0.22, z), point(b, 0.22, z));
            let (ra, rb) = (point(a, 0., 0.), point(b, 0., 0.));
            let outward = Vec3::Z * sign;
            triangle([point(centre.to_array(), 0., z), aa, bb], outward);
            triangle([aa, ra, rb], outward);
            triangle([aa, rb, bb], outward);
        }
    }
}

fn working_tool(kind: ToolType, tier: u16, side: HandSide) -> Vec<Vertex> {
    let mut mesh = Vec::new();
    let grip = if kind == ToolType::Sword {
        [-0.26, -0.10]
    } else {
        [-0.28, 0.27]
    };
    let mut timber = |x, y, w, h, surf| {
        item_model::push_cuboid(
            &mut mesh,
            Vec3::new(x, y, 0.),
            Vec3::new(w, h, w),
            SURFACE + surf,
            SURFACE + surf,
            SURFACE + surf,
        )
    };
    timber(
        0.,
        (grip[0] + grip[1]) * 0.5,
        0.052,
        grip[1] - grip[0],
        0u32,
    );
    for y in [-0.17, -0.14, -0.11] {
        timber(0., y, 0.059, 0.018, 5);
    }
    let profile: &[[f32; 2]] = match kind {
        ToolType::Axe => &[
            [-0.06, 0.29],
            [0.08, 0.29],
            [0.18, 0.335],
            [0.23, 0.30],
            [0.25, 0.22],
            [0.245, 0.15],
            [0.20, 0.065],
            [0.135, 0.13],
            [0.095, 0.185],
            [-0.06, 0.18],
        ],
        ToolType::Pickaxe => &[
            [-0.19, 0.16],
            [-0.18, 0.206],
            [-0.12, 0.255],
            [-0.065, 0.295],
            [0.09, 0.285],
            [0.21, 0.22],
            [0.278, 0.099],
            [0.15, 0.195],
            [0., 0.23],
            [-0.12, 0.198],
        ],
        ToolType::Hoe => &[
            [-0.04, 0.29],
            [0.185, 0.28],
            [0.235, 0.245],
            [0.22, 0.11],
            [0.177, 0.08],
            [0.158, 0.215],
            [-0.04, 0.23],
        ],
        ToolType::Shovel => &[
            [-0.03, 0.095],
            [-0.088, 0.16],
            [-0.094, 0.265],
            [-0.055, 0.315],
            [0., 0.345],
            [0.065, 0.305],
            [0.096, 0.25],
            [0.08, 0.15],
            [0.025, 0.095],
        ],
        ToolType::Sword => &[
            [-0.038, -0.09],
            [-0.052, 0.15],
            [-0.033, 0.275],
            [0., 0.35],
            [0.037, 0.245],
            [0.045, 0.035],
            [0.031, -0.09],
        ],
        _ => unreachable!(),
    };
    if kind == ToolType::Sword {
        item_model::push_cuboid(
            &mut mesh,
            Vec3::new(0., -0.095, 0.),
            Vec3::new(0.22, 0.035, 0.065),
            SURFACE + 7,
            SURFACE + 7,
            SURFACE + 7,
        );
    }
    bevel(&mut mesh, profile, 0.038, u32::from(tier.min(4)), side);
    // Both local camera and avatar face -Z. The bit leads the swing, with enough
    // cant left to see the cheek of the axe and the bevel along its edge.
    let yaw: f32 = match kind {
        ToolType::Pickaxe => 72.0,
        ToolType::Shovel => 23.0,
        _ => 67.0,
    };
    let rotation =
        Mat3::from_rotation_x(-0.16) * Mat3::from_rotation_y(side.sign() * yaw.to_radians());
    for v in &mut mesh {
        v.position = (rotation * Vec3::from(v.position)).to_array();
        v.normal = (rotation * Vec3::from(v.normal)).to_array();
    }
    mesh
}

/// Pocket-size models of the Works. Their silhouette carries the job of each station.
fn station(id: crate::block::BlockId) -> Option<Vec<Vertex>> {
    use crate::block::{BLOOMERY, GAS_WORKS, GATE_ARCH, HEARTH, SAWMILL, SIGNAL_LAMP, STONE_MILL};
    if !matches!(
        id,
        BLOOMERY | GAS_WORKS | GATE_ARCH | HEARTH | SAWMILL | SIGNAL_LAMP | STONE_MILL
    ) {
        return None;
    }
    let mut model = Vec::new();
    let mut part = |centre: [f32; 3], size: [f32; 3], surface: u32| {
        let layer = SURFACE + surface;
        item_model::push_cuboid(&mut model, centre.into(), size.into(), layer, layer, layer);
    };
    match id {
        HEARTH | BLOOMERY | GAS_WORKS => {
            part([0., -0.13, 0.], [0.38, 0.10, 0.34], 1);
            for x in [-0.14, 0.14] {
                part([x, 0., 0.], [0.08, 0.20, 0.34], 1);
            }
            part([0., 0., 0.10], [0.24, 0.17, 0.09], 8);
            part([0., -0.057, -0.06], [0.16, 0.045, 0.13], 9);
            part([0., 0.102, 0.], [0.36, 0.07, 0.32], 1);
            if id == BLOOMERY {
                part([0., 0.17, 0.045], [0.18, 0.12, 0.16], 13);
                part([0., 0.235, 0.045], [0.20, 0.035, 0.18], 8);
            }
            // Tier 3 S8a — the Gas Works: the Bloomery's station under a stepped glass dome held by iron
            // bands, so the silhouette reads "a furnace that keeps something in". The dome is the glass surface
            // and the bands the iron one (the S8a diff review found wax and brass here).
            if id == GAS_WORKS {
                part([0., 0.17, 0.], [0.30, 0.10, 0.27], GLASS);
                part([0., 0.245, 0.], [0.22, 0.06, 0.20], GLASS);
                part([0., 0.29, 0.], [0.12, 0.035, 0.11], GLASS);
                part([0., 0.17, 0.], [0.32, 0.025, 0.29], IRON);
                for x in [-0.075, 0.075] {
                    part([x, 0.215, 0.], [0.022, 0.13, 0.23], IRON);
                }
                part([0., 0.32, 0.], [0.05, 0.03, 0.05], IRON);
            }
        }
        SAWMILL | STONE_MILL => {
            for x in [-0.14, 0.14] {
                for z in [-0.105, 0.105] {
                    part([x, -0.10, z], [0.055, 0.18, 0.055], 0);
                }
            }
            part([0., 0., 0.], [0.40, 0.075, 0.31], 0);
            if id == SAWMILL {
                let blade: Vec<_> = (0..36)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::TAU / 36.;
                        let r = if i % 3 == 0 { 0.13 } else { 0.108 };
                        [r * a.cos(), 0.043 + r * a.sin()]
                    })
                    .collect();
                bevel(&mut model, &blade, 0.014, 2, HandSide::Right);
            } else {
                for i in 0..3 {
                    let mut drum = Vec::new();
                    item_model::push_cuboid(
                        &mut drum,
                        Vec3::new(0., 0.072, 0.),
                        Vec3::new(0.25, 0.075, 0.14),
                        SURFACE + 1,
                        SURFACE + 1,
                        SURFACE + 1,
                    );
                    let turn = Mat3::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_3);
                    for v in &mut drum {
                        v.position = (turn * Vec3::from(v.position)).to_array();
                        v.normal = (turn * Vec3::from(v.normal)).to_array();
                    }
                    model.extend(drum);
                }
                item_model::push_cuboid(
                    &mut model,
                    Vec3::new(0.07, 0.13, 0.),
                    Vec3::new(0.19, 0.04, 0.038),
                    SURFACE + 7,
                    SURFACE + 7,
                    SURFACE + 7,
                );
            }
        }
        GATE_ARCH => {
            for x in [-0.145, 0.145] {
                part([x, -0.035, 0.], [0.085, 0.34, 0.13], 1);
                part([x, -0.18, 0.], [0.115, 0.05, 0.16], 1);
            }
            part([0., 0.145, 0.], [0.39, 0.088, 0.14], 1);
            part([0., 0.145, -0.065], [0.075, 0.11, 0.026], 7);
        }
        SIGNAL_LAMP => {
            part([0., -0.15, 0.], [0.27, 0.065, 0.25], 8);
            part([0., -0.08, 0.], [0.09, 0.13, 0.09], 7);
            part([0., 0.046, 0.], [0.22, 0.17, 0.21], 9);
            for x in [-0.107, 0.107] {
                for z in [-0.102, 0.102] {
                    part([x, 0.047, z], [0.024, 0.19, 0.024], 8);
                }
            }
            part([0., 0.15, 0.], [0.26, 0.045, 0.25], 8);
        }
        _ => unreachable!(),
    }
    Some(model)
}

/// A held fitting has no supporting wall or neighbours. Use its own centre,
/// and present panels as a piece of material that can be held in the palm.
fn shaped_block(
    id: crate::block::BlockId,
    registry: &BlockRegistry,
    side: HandSide,
) -> Vec<Vertex> {
    use crate::block_shape::{self, BlockShape::*};
    let shape = block_shape::shape_of(id);
    let meta = match shape {
        Pane | Wall | Fence => block_shape::CONN_W | block_shape::CONN_E,
        Door | Button | Lever | Sign | ItemFrame => {
            crate::meta::with_facing(0, crate::meta::Facing::South)
        }
        _ => 0,
    };
    let boxes = block_shape::render_cuboids(shape, meta);
    let (lo, hi) = boxes.iter().fold((Vec3::ONE, Vec3::ZERO), |(lo, hi), b| {
        (lo.min(b.min.into()), hi.max(b.max.into()))
    });
    let centre = (lo + hi) * 0.5;
    let scale = 0.4 / (hi - lo).max_element().clamp(0.55, 1.0);
    let pitch = match shape {
        PressurePlate | SnowLayer | Trapdoor => -0.72,
        _ => 0.0,
    };
    let turn = Mat3::from_rotation_y(side.sign() * 0.25) * Mat3::from_rotation_x(pitch);
    let def = registry.get(id);
    let mut vertices = Vec::new();
    for b in boxes {
        let (min, max) = (Vec3::from(b.min), Vec3::from(b.max));
        item_model::push_cuboid(
            &mut vertices,
            ((min + max) * 0.5 - centre) * scale,
            (max - min) * scale,
            def.tex_top,
            def.tex_side,
            def.tex_bottom,
        );
    }
    for v in &mut vertices {
        v.position = (turn * Vec3::from(v.position)).to_array();
        v.normal = (turn * Vec3::from(v.normal)).to_array();
    }
    vertices
}

pub(crate) fn mesh(
    held: HeldItem,
    registry: &BlockRegistry,
    side: HandSide,
    bites: usize,
) -> Vec<Vertex> {
    if held.tool == Some(ToolType::Shield) {
        return shield();
    }
    if let (
        ItemRef::Tool(tier),
        Some(
            kind @ (ToolType::Axe
            | ToolType::Pickaxe
            | ToolType::Sword
            | ToolType::Shovel
            | ToolType::Hoe),
        ),
    ) = (held.item, held.tool)
    {
        return working_tool(kind, tier, side);
    }
    if let ItemRef::Block(id) = held.item
        && let Some(model) = station(id)
    {
        return model;
    }
    let sprite = if held.plan {
        Some((0x40000 + u32::from(held.plan_stage), 0.40))
    } else {
        match held.item {
            ItemRef::Material(id) => {
                Some((0x10000 + u32::from(id), item_model::HELD_MATERIAL_WIDTH))
            }
            ItemRef::Block(id)
                if matches!(
                    item_model::block_look(id, registry),
                    ItemLook::Sprite { .. }
                ) =>
            {
                Some((u32::from(id), item_model::HELD_SPRITE_WIDTH))
            }
            _ => None,
        }
    };
    if let Some((tile, width)) = sprite.and_then(|(k, w)| inventory_art::tile(k).map(|t| (t, w))) {
        return cutout(tile, width, bites.min(crate::eating::BITES));
    }
    let mut vertices = if let ItemRef::Block(id) = held.item
        && crate::block_shape::is_shaped(id)
    {
        shaped_block(id, registry, side)
    } else if bites > 0 {
        crate::eating::eaten_item_mesh(held, registry, side, bites)
    } else {
        item_model::held_item_mesh(held, registry, side)
    };
    if held.tool.is_some() || held.armour.is_some() {
        skin_parts(&mut vertices, held);
        if held.tool == Some(ToolType::Bow) {
            // The stave faces the target and its string is behind the wrapped handle.
            let grip = Vec3::new(0.06 * side.sign(), 0., 0.);
            let turn = Mat3::from_rotation_y(side.sign() * 80_f32.to_radians());
            for v in &mut vertices {
                v.position = (turn * (Vec3::from(v.position) - grip)).to_array();
                v.normal = (turn * Vec3::from(v.normal)).to_array();
            }
        }
    } else {
        for v in &mut vertices {
            v.tex_layer = (v.tex_layer & !0xffff) | FLAG | (BLOCK_START + (v.tex_layer & 0xffff));
        }
    }
    vertices
}

#[cfg(test)]
mod tests {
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
            let centre =
                wrap.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / wrap.len() as f32;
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
        let src = include_str!("../../textures/icons-src/handheld.py");
        let list = src.split("SURFACES = [").nth(1).and_then(|r| r.split(']').next()).expect("the palette list");
        let names: Vec<&str> = list.lines().filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next()).collect();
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
        assert!(dome.iter().all(|v| v.tex_layer == SURFACE + GLASS || v.tex_layer == SURFACE + IRON), "only glass and iron above the station");
        let glass = dome.iter().filter(|v| v.tex_layer == SURFACE + GLASS).count();
        let iron = dome.iter().filter(|v| v.tex_layer == SURFACE + IRON).count();
        assert!(glass > 0 && iron > 0, "a glass dome ({glass} vertices) in iron bands ({iron})");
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
}
