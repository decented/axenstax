//! One item model for the item frame, the hand and the ground (Spec 03 §5.10).
//!
//! An item looks like the block it places, by the chunk mesher's own rule
//! ([`crate::mesh::render_class`]), so a block can't look one way in the world
//! and another as an item:
//! - a block the mesher draws as a full cube, a shaped block (stairs, buttons,
//!   plates, ...) and the campfire smoke keep the small cube they have always
//!   had ([`ItemLook::Cube`]);
//! - a block it draws as a cross billboard (crops, flowers, saplings, tall
//!   grass, ...), a flat rail or cable, or the torch pole is a flat extruded
//!   sprite of its inventory icon, the block's `tex_top` layer
//!   ([`ItemLook::Sprite`], Minecraft's item look): the front and back show
//!   the icon, the thickness is 1/16 of the width, and the edges are the
//!   1-texel border strips of the icon's opaque texels, merged into runs.
//!   Every sprite vertex carries [`crate::mesh::CUTOUT_FLAG`], and every
//!   sprite is drawn by a pipeline whose fragment entry is `fs_main_cutout`
//!   (the entity pipeline), which drops the icon's transparent texels. Every
//!   sprite icon has a transparent background;
//! - except the few cross-billboard blocks whose texture is a full tile of
//!   material with no background to cut away ([`FULL_TILE_BLOCKS`]): a sprite
//!   of them would be a square card, so they keep the small cube.
//!
//! A Plan keeps its parchment cube. Armour is its own small model
//! ([`crate::armour_model`]: held, and dropped on the ground), so a piece looks the
//! same in the hand, on the floor and worn. A dropped or framed material keeps its
//! cube; a material in the hand is a flat cut-out sprite of its icon when the
//! icon has a transparent background. A tool is a thin slab when
//! its type is unknown, and its own box model otherwise (`held_tool_model`, in
//! the hand only; a dropped tool is still its tier's cube).
//!
//! Users: the item frame (`mesh`, a sprite lies flat on the plate), the held
//! item (the first-person `viewmodel` and the third-person avatar hand in
//! `entity_model`) and the dropped item (`entity_model`, local and remote).
//! Each builder returns local-space geometry centred at the origin; the caller
//! places it.

use std::sync::OnceLock;

use glam::Vec3;

use crate::armour::{ArmourMaterial, ArmourSlot};
use crate::block::{BlockId, BlockRegistry};
use crate::crafting::{ToolMaterial, ToolType};
use crate::entity_model::{
    material_texture, push_textured_quad, tool_texture, TEX_ITEM_STICK,
};
use crate::item::{Item, MaterialId};
use crate::mesh::{RenderClass, Vertex, CUTOUT_FLAG};
use crate::protocol::{HeldWire, ItemRef};
use crate::viewmodel::HandSide;

/// What a hand holds, as the held-item mesh needs it: the wire `ItemRef`
/// (`item_to_ref`, which keeps a tool's tier and loses its type) plus the tool
/// type, so a held tool draws as its own shape ([`crate::held_tool_model`]).
/// `tool` is `Some` only for a tool whose type is known; `None` draws the
/// plain tier slab, never a guess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldItem {
    pub item: ItemRef,
    pub tool: Option<ToolType>,
    /// The armour piece held, if any: it has no `ItemRef` (that pair is also the
    /// possession claim, which has never named armour), so the hand says it here and
    /// the avatar wire says it as `item_kind::ARMOUR` (`HeldWire::armour`).
    pub armour: Option<(ArmourSlot, ArmourMaterial)>,
    /// A Plan is held (`item_kind::PLAN`): drawn as its parchment cube.
    pub plan: bool,
    /// The local print exposure. The avatar wire only identifies a carried Plan.
    pub plan_stage: u8,
    /// A Fishing Rod with its line cast out: drawn bare, the cast draws the
    /// line, float and hook (`fishing_view`). A local drawing choice, never on
    /// the wire; false for every other item.
    pub line_out: bool,
}

impl HeldItem {
    /// An empty hand.
    pub const EMPTY: HeldItem = HeldItem { item: ItemRef::Empty, tool: None, armour: None, plan: false, plan_stage: 4, line_out: false };

    /// A hand that holds `item`: the local player's, which knows the real type.
    pub fn of(item: &Item) -> Self {
        HeldItem {
            item: crate::inventory::item_to_ref(item),
            tool: match item {
                Item::Tool(t) => Some(t.tool_type),
                _ => None,
            },
            armour: match item {
                Item::Armour(a) => Some((a.slot, a.material)),
                _ => None,
            },
            plan: matches!(item, Item::Plan(_)),
            plan_stage: match item { Item::Plan(p) => crate::inventory_art::plan_stage(p.develop_state), _ => 4 },
            line_out: false,
        }
    }

    /// This hand with its rod's line cast out (or not): see [`HeldItem::line_out`].
    pub fn with_line_out(self, line_out: bool) -> Self {
        HeldItem { line_out, ..self }
    }

    /// A hand as a peer's avatar wire says it. `tool` is `None` for anything
    /// but a tool, and for a tool byte this build doesn't know (a newer peer).
    pub fn from_wire(w: HeldWire) -> Self {
        HeldItem { item: ItemRef::from_wire(w.kind, w.id), tool: w.tool_type(), armour: w.armour(), plan: w.is_plan(), plan_stage: 4, line_out: false }
    }

    pub fn is_empty(self) -> bool {
        matches!(self.item, ItemRef::Empty) && self.armour.is_none() && !self.plan
    }
}

/// A bare `ItemRef` is a hand without a known tool type.
impl From<ItemRef> for HeldItem {
    fn from(item: ItemRef) -> Self {
        HeldItem { item, tool: None, armour: None, plan: false, plan_stage: 4, line_out: false }
    }
}

/// How an item is drawn in a frame, in the hand and on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemLook {
    /// A small cube: the `top` layer on +Y, `bottom` on -Y, `side` on the four
    /// sides, each face the whole texture.
    Cube { top: u32, side: u32, bottom: u32 },
    /// A flat extruded sprite of one texture layer (the inventory icon).
    Sprite { layer: u32 },
    /// The hand lantern's small model (`lantern::held_mesh`, and `drop_mesh` on
    /// the ground): the same shell the placed block is drawn with.
    Lantern,
    /// An armour piece's small model ([`crate::armour_model::drop_mesh`] on the
    /// ground, `held_mesh` in the hand): boxes in flat colours of the material.
    Armour { slot: ArmourSlot, material: ArmourMaterial },
    /// pt1124 (0.2.43) — the Spyglass's small model (`held_tool_model`), lying on
    /// its side on the ground; the hand draws the same model upright.
    Spyglass,
}

/// A Plan as an item: a small parchment scroll cube, the Blueprint Paper top for
/// the parchment faces and the plaque side for the wood-rolled edges. On the
/// ground and in the hand.
const PLAN_LOOK: ItemLook = ItemLook::Cube {
    top: crate::block::TEX_BLUEPRINT_PAPER_TOP,
    side: crate::block::TEX_ARCHITECT_PLAQUE_SIDE,
    bottom: crate::block::TEX_BLUEPRINT_PAPER_TOP,
};

impl ItemLook {
    /// One texture on every face of the cube.
    pub const fn cube(tex: u32) -> ItemLook {
        ItemLook::Cube { top: tex, side: tex, bottom: tex }
    }
}

/// A sprite's thickness as a fraction of its width: one texel of its 16-texel
/// icon.
pub const SPRITE_DEPTH: f32 = 1.0 / 16.0;
/// Width of a sprite held in the hand (a held block is a 0.4 cube).
pub const HELD_SPRITE_WIDTH: f32 = 0.6;
/// Width of a material held in the hand as a sprite (a bread icon fills its whole
/// tile, so at the torch's 0.6 it would be a plate in front of the screen).
pub const HELD_MATERIAL_WIDTH: f32 = 0.45;
/// Width of a dropped sprite (a dropped block is a 0.2 cube).
pub const DROP_SPRITE_WIDTH: f32 = 0.4;
/// Width of a framed sprite: the half-cell square a framed block fills.
pub const FRAME_SPRITE_WIDTH: f32 = 0.5;

/// Blocks the mesher draws as a cross billboard whose texture is a full tile
/// of material, with no background to cut away: rubber leaves, carpet, the
/// logic gate's relay plate and lava (which borrows the lit furnace's face).
/// A sprite of one would be a square card, so as items they keep the small
/// cube. Every other sprite's icon has a transparent background
/// (`every_sprite_icon_has_a_transparent_background`); a block whose icon gains
/// one should leave this list (`full_tile_blocks_have_no_background`).
pub const FULL_TILE_BLOCKS: [BlockId; 4] = [
    crate::block::RUBBER_LEAVES,
    crate::block::CARPET,
    crate::block::LOGIC_GATE,
    crate::block::LAVA,
];

/// The look of block `id` as an item: a sprite when the mesher draws the block
/// as a cross billboard, a flat rail or cable, or the torch (unless its
/// texture is a full tile, [`FULL_TILE_BLOCKS`]); otherwise the small cube with
/// the block's own top, side and bottom layers. An unknown id is the cube of
/// the registry's fallback, as before.
pub fn block_look(id: BlockId, registry: &BlockRegistry) -> ItemLook {
    let def = registry.get(id);
    // The hand lantern is a micro-model in the world: as an item it is that model
    // (held, dropped), not a cube of its full-tile layers.
    if id == crate::block::LANTERN && registry.is_known(id) {
        return ItemLook::Lantern;
    }
    let cube = ItemLook::Cube { top: def.tex_top, side: def.tex_side, bottom: def.tex_bottom };
    if !registry.is_known(id) || FULL_TILE_BLOCKS.contains(&id) {
        return cube;
    }
    // The Wind Turbine's side layer is the whole turbine front on, mast, foot and
    // rotor (`turbine_art::item_sprite`): dropped and framed it is that sprite; in
    // the hand and the inventory, the same design as an icon (`held_art`).
    if crate::block_shape::shape_of(id) == crate::block_shape::BlockShape::Turbine {
        return ItemLook::Sprite { layer: def.tex_side };
    }
    match crate::mesh::render_class(id, registry) {
        RenderClass::Cross | RenderClass::Flat | RenderClass::Torch => ItemLook::Sprite { layer: def.tex_top },
        RenderClass::None | RenderClass::Cube | RenderClass::Shaped | RenderClass::Smoke => cube,
    }
}

/// The look of an inventory `Item`: a dropped one (local `ItemEntity`s and a
/// server-broadcast item with a full payload) and a framed block.
pub fn item_look(item: &Item, registry: &BlockRegistry) -> ItemLook {
    match item {
        Item::Block(id) => block_look(*id, registry),
        Item::Material(mid) => ItemLook::cube(material_texture(*mid)),
        // pt1124 (0.2.43) — a dropped spyglass is its own model, not a tier cube.
        Item::Tool(t) if t.tool_type == crate::crafting::ToolType::Spyglass => ItemLook::Spyglass,
        Item::Tool(t) => ItemLook::cube(tool_texture(t.material)),
        // Spec 24 — a ground-dropped Plan: a small parchment scroll cube, the
        // Blueprint Paper top for the parchment faces and the plaque side for
        // the wood-rolled edges.
        Item::Plan(_) => PLAN_LOOK,
        // Spec 28e — ground-dropped armour: its own small model (`armour_model`),
        // the one the hand holds and the avatar wears.
        Item::Armour(a) => ItemLook::Armour { slot: a.slot, material: a.material },
        // Tier 3 books — a dropped book is the plain Book's cube.
        Item::Book(_) => ItemLook::cube(material_texture(crate::item::MaterialId::Book)),
    }
}

/// The look of a wire `ItemRef` (a server-broadcast drop without a full
/// payload). `None` = nothing sound to draw: an unknown or hostile block id
/// (the registry's AIR fallback would draw a ghost cube), an unknown material
/// or tool tier, `Empty`.
pub fn item_ref_look(item: ItemRef, registry: &BlockRegistry) -> Option<ItemLook> {
    match item {
        ItemRef::Block(id) if registry.is_known(id) => Some(block_look(id, registry)),
        ItemRef::Material(id) => MaterialId::try_from(id).ok().map(|m| ItemLook::cube(material_texture(m))),
        ItemRef::Tool(tier) => {
            let mat = match tier {
                0 => ToolMaterial::Wood,
                1 => ToolMaterial::Stone,
                2 => ToolMaterial::Iron,
                3 => ToolMaterial::Diamond,
                4 => ToolMaterial::Satori,
                _ => return None,
            };
            Some(ItemLook::cube(tool_texture(mat)))
        }
        _ => None,
    }
}

/// The tool material a wire tier names (`ItemRef::Tool(tier)`): tier 4 is
/// Satori, and so is any future tier this build doesn't know.
fn tier_material(tier: u16) -> ToolMaterial {
    match tier {
        0 => ToolMaterial::Wood,
        1 => ToolMaterial::Stone,
        2 => ToolMaterial::Iron,
        3 => ToolMaterial::Diamond,
        _ => ToolMaterial::Satori,
    }
}

/// Local-space mesh (about unit scale, the hand at the origin) for an item held
/// in the hand `side`, a triangle list. The caller moves it to the hand anchor
/// or the first-person viewmodel slot. A cuboid is centred on the hand, 6 faces
/// x 2 triangles x 3 vertices = **36 vertices**; a block sprite is
/// [`sprite_triangles`] centred on the origin (the pose puts it in the fist:
/// `hold_pose::HoldPose::Sprite`); a tool of a known type is its own
/// shape ([`crate::held_tool_model::tool_model`]), a tool of an unknown type
/// the plain slab of its tier.
pub fn held_item_mesh(held: HeldItem, registry: &BlockRegistry, side: HandSide) -> Vec<Vertex> {
    // Armour and a Plan have no `ItemRef`: the hand names them itself.
    if let Some((slot, material)) = held.armour {
        return crate::armour_model::held_mesh(slot, material);
    }
    if held.plan {
        let ItemLook::Cube { top, side: wall, bottom } = PLAN_LOOK else { return Vec::new() };
        let mut verts = Vec::with_capacity(36);
        push_cuboid(&mut verts, Vec3::ZERO, Vec3::splat(0.4), top, wall, bottom);
        return verts;
    }
    match held.item {
        ItemRef::Empty => Vec::new(),
        ItemRef::Block(id) => match block_look(id, registry) {
            // The hand lantern is drawn as its own small model, not a sprite.
            ItemLook::Lantern => crate::lantern::held_mesh(registry),
            // `block_look` never says armour (a block is never a piece); drawn anyway.
            ItemLook::Armour { slot, material } => crate::armour_model::held_mesh(slot, material),
            // `block_look` never says a spyglass (it is a tool); drawn anyway.
            ItemLook::Spyglass => crate::held_tool_model::tool_model_with(
                crate::crafting::ToolType::Spyglass,
                crate::crafting::ToolMaterial::Wood,
                side,
                false,
            ),
            // Centred on the origin: how it sits in the hand is `hold_pose`'s
            // (`HoldPose::Sprite` in third person, `viewmodel` in first).
            ItemLook::Sprite { layer } => sprite_triangles(layer, HELD_SPRITE_WIDTH),
            ItemLook::Cube { top, side: wall, bottom } => {
                let mut verts = Vec::with_capacity(36);
                push_cuboid(&mut verts, Vec3::ZERO, Vec3::splat(0.4), top, wall, bottom);
                verts
            }
        },
        ItemRef::Tool(tier) => {
            // Map the wire tier back to a ToolMaterial, then defer to the
            // authoritative texture lookup so a held tool always matches its
            // dropped-item icon (e.g. Satori has its own texture, not diamond).
            let mat = tier_material(tier);
            if let Some(tool) = held.tool {
                return crate::held_tool_model::tool_model_with(tool, mat, side, held.line_out);
            }
            let tex = tool_texture(mat);
            // Thin slab oriented along Y so it reads as a tool shaft when the
            // caller tilts it into the hand.
            let mut verts = Vec::with_capacity(36);
            push_cuboid(&mut verts, Vec3::ZERO, Vec3::new(0.12, 0.6, 0.12), tex, tex, tex);
            verts
        }
        ItemRef::Material(id) => {
            // ItemRef::Material carries the `MaterialId as u16` discriminant
            // index (see inventory::item_to_ref). Recover the MaterialId via
            // its TryFrom inverse and use the authoritative per-material item
            // texture. An unknown id (e.g. a newer peer's material this build
            // doesn't know) falls back to the stick icon.
            let tex = MaterialId::try_from(id).ok().map(material_texture).unwrap_or(TEX_ITEM_STICK);
            // A material whose icon has a transparent background is held as a
            // flat cut-out sprite, like a held torch (a cube of it would draw
            // the transparent texels as black). An icon with no background to
            // cut away keeps the small cube.
            if icon_has_clear_background(tex) {
                return sprite_triangles(tex, HELD_MATERIAL_WIDTH);
            }
            let mut verts = Vec::with_capacity(36);
            push_cuboid(&mut verts, Vec3::ZERO, Vec3::splat(0.3), tex, tex, tex);
            verts
        }
    }
}

/// Emit a textured axis-aligned cuboid centred at `centre` with full size
/// `size` (so it spans `centre +/- size/2` on each axis). `tex_top`,
/// `tex_side`, `tex_bottom` are the texture array layers for the +Y face,
/// the four side faces, and the -Y face respectively. Faces are wound to
/// match the entity pass (`push_textured_quad`). Always emits 36 vertices.
pub(crate) fn push_cuboid(
    verts: &mut Vec<Vertex>,
    centre: Vec3,
    size: Vec3,
    tex_top: u32,
    tex_side: u32,
    tex_bottom: u32,
) {
    let h = size * 0.5;
    let c = [
        centre + Vec3::new(-h.x, -h.y, -h.z),
        centre + Vec3::new(h.x, -h.y, -h.z),
        centre + Vec3::new(h.x, h.y, -h.z),
        centre + Vec3::new(-h.x, h.y, -h.z),
        centre + Vec3::new(-h.x, -h.y, h.z),
        centre + Vec3::new(h.x, -h.y, h.z),
        centre + Vec3::new(h.x, h.y, h.z),
        centre + Vec3::new(-h.x, h.y, h.z),
    ];

    push_textured_quad(verts, tex_side, [1.0, 0.0, 0.0], c[1], c[5], c[6], c[2]); // +X
    push_textured_quad(verts, tex_side, [-1.0, 0.0, 0.0], c[4], c[0], c[3], c[7]); // -X
    push_textured_quad(verts, tex_top, [0.0, 1.0, 0.0], c[3], c[2], c[6], c[7]); // +Y
    push_textured_quad(verts, tex_bottom, [0.0, -1.0, 0.0], c[4], c[5], c[1], c[0]); // -Y
    push_textured_quad(verts, tex_side, [0.0, 0.0, 1.0], c[5], c[4], c[7], c[6]); // +Z
    push_textured_quad(verts, tex_side, [0.0, 0.0, -1.0], c[0], c[1], c[2], c[3]); // -Z
}

// ── The sprite ───────────────────────────────────────────────────────────────

/// One face of a sprite in its own space: the picture lies in the XY plane,
/// centred on the origin, +X to its right and +Y its top, the front facing +Z.
/// The corners wind counter-clockwise seen from the side `normal` points to
/// (the chunk pipeline culls back faces).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteQuad {
    pub corners: [Vec3; 4],
    pub uvs: [[f32; 2]; 4],
    pub normal: Vec3,
}

/// Texels along a side of an icon (the stock textures are 16x16).
const ICON: usize = 16;

/// How far (in texels) an edge strip's UVs are pulled in from its texel's
/// edges, so nearest sampling never reads the transparent texel beside it.
const EDGE_INSET: f32 = 0.02;

/// Opaque texels of an icon: bit `x` of `mask[y]` is texel (column `x`, row
/// `y`, row 0 at the top) with alpha >= 128, the cut `fs_main_cutout` makes.
pub(crate) type Mask = [u16; ICON];

/// Every texel opaque: a plain square card.
const SOLID: Mask = [0xFFFF; ICON];

fn mask_of(rgba: &[u8]) -> Mask {
    if rgba.len() != ICON * ICON * 4 {
        return SOLID;
    }
    let mut m = [0u16; ICON];
    for (y, row) in m.iter_mut().enumerate() {
        for x in 0..ICON {
            if rgba[(y * ICON + x) * 4 + 3] >= 128 {
                *row |= 1 << x;
            }
        }
    }
    m
}

/// Every stock texture layer's pixels (`texture_gen`, the set the GPU array
/// starts from), generated once and shared by the masks and the crumb colours.
fn stock_textures() -> &'static [Vec<u8>] {
    static TEXTURES: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    TEXTURES.get_or_init(crate::texture_gen::generate_textures)
}

/// The opaque texels of every stock texture layer, worked out once.
fn stock_masks() -> &'static [Mask] {
    static MASKS: OnceLock<Vec<Mask>> = OnceLock::new();
    MASKS.get_or_init(|| stock_textures().iter().map(|t| mask_of(t.as_slice())).collect())
}

/// The RGBA of texel (`x`, `y`) of stock layer `layer` (magenta for a layer or texel
/// that is not there): the flat colour a tool icon paints a box in.
pub(crate) fn layer_texel(layer: u32, x: u32, y: u32) -> [u8; 4] {
    let i = (y as usize * ICON + x as usize) * 4;
    stock_textures()
        .get(layer as usize)
        .and_then(|t| t.get(i..i + 4))
        .map(|p| [p[0], p[1], p[2], p[3]])
        .unwrap_or([255, 0, 255, 255])
}

/// The colour of texel (`x`, `y`) of stock layer `layer` as linear-free sRGB
/// floats, or `None` for a texel that is transparent, off the tile, or a layer
/// that is not a stock 16 x 16 icon (a pack's redraw keeps the stock colours
/// here: crumbs are presentation only).
pub(crate) fn texel_colour(layer: u32, x: usize, y: usize) -> Option<[f32; 3]> {
    let rgba = stock_textures().get(layer as usize)?;
    if rgba.len() != ICON * ICON * 4 || x >= ICON || y >= ICON {
        return None;
    }
    let i = (y * ICON + x) * 4;
    (rgba[i + 3] >= 128).then(|| [rgba[i] as f32 / 255.0, rgba[i + 1] as f32 / 255.0, rgba[i + 2] as f32 / 255.0])
}

/// The opaque texels of layer `layer`. A layer past the stock set (one a
/// Workshop design or a pack appends at run time) is a plain card; a pack that
/// redraws a stock layer keeps the stock outline, and the cutout bit on every
/// sprite face drops whatever of it the new art leaves transparent.
pub(crate) fn layer_mask(layer: u32) -> Mask {
    stock_masks().get(layer as usize).copied().unwrap_or(SOLID)
}

/// Whether the item `held` is held as a flat sprite (a billboard-class block or a
/// material whose icon has a transparent background): the caller that stands the
/// item upright in first person takes the sprite's hand offset out and lifts it.
pub fn held_is_sprite(held: ItemRef, registry: &BlockRegistry) -> bool {
    match held {
        ItemRef::Block(id) => matches!(block_look(id, registry), ItemLook::Sprite { .. }),
        ItemRef::Material(id) => MaterialId::try_from(id).is_ok(),
        _ => false,
    }
}

/// Whether layer `layer`'s icon has at least one transparent texel to cut away
/// (so a sprite of it is not a square card).
pub(crate) fn icon_has_clear_background(layer: u32) -> bool {
    layer_mask(layer).iter().any(|row| *row != 0xFFFF)
}

fn opaque(mask: &Mask, x: i32, y: i32) -> bool {
    (0..ICON as i32).contains(&x) && (0..ICON as i32).contains(&y) && (mask[y as usize] >> x) & 1 == 1
}

/// The runs `[start, end)` of consecutive `i` in `0..ICON` for which `on(i)`.
fn runs(size: usize, on: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for i in 0..=size {
        match (i < size && on(i), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// A quad wound counter-clockwise about `normal`: the corner order is
/// reversed if it isn't.
fn quad(corners: [Vec3; 4], uvs: [[f32; 2]; 4], normal: Vec3) -> SpriteQuad {
    let [a, b, c, d] = corners;
    if (b - a).cross(c - a).dot(normal) >= 0.0 {
        SpriteQuad { corners, uvs, normal }
    } else {
        SpriteQuad { corners: [a, d, c, b], uvs: [uvs[0], uvs[3], uvs[2], uvs[1]], normal }
    }
}

/// The faces of layer `layer`'s sprite, `width` across, in sprite space (see
/// [`SpriteQuad`]). The front and back show the whole icon; each edge is one
/// quad per run of opaque texels whose neighbour across that edge is
/// transparent (or off the icon), showing those texels' 1-texel strip across
/// the thickness. The back shows each texel behind its front twin, so seen
/// from behind the picture is mirrored, like a cut-out.
pub fn sprite_quads(layer: u32, width: f32) -> Vec<SpriteQuad> {
    sprite_quads_of(layer_mask(layer), width, SPRITE_DEPTH, true)
}

/// [`sprite_quads`] for an arbitrary `mask` of the icon's texels (a bitten
/// food) and a thickness of `depth` times the width. With `whole_faces` the
/// front and back are the whole icon (the cutout drops its clear texels, the
/// stock sprite); without it they are one quad per run of masked texels, so
/// texels the mask removed are not drawn at all.
pub(crate) fn sprite_quads_of(mask: Mask, width: f32, depth: f32, whole_faces: bool) -> Vec<SpriteQuad> {
    outline_quads(ICON, |x,y| opaque(&mask,x,y), width, depth, whole_faces)
}

/// Extrude a square texel mask with a shared, outward-wound front, back and rim.
pub(crate) fn outline_quads(size: usize, opaque: impl Fn(i32,i32)->bool, width: f32, depth: f32, whole_faces: bool) -> Vec<SpriteQuad> {
    let n = size as f32;
    let t = width / n; // one texel
    let h = width * 0.5;
    let d = width * depth * 0.5;
    // The left edge of column x and the top edge of row y, in sprite space.
    let xe = |x: usize| -h + x as f32 * t;
    let ye = |y: usize| h - y as f32 * t;
    // A texel span `lo..hi` (whole texels) as a UV span, pulled in a hair.
    let span = |lo: usize, hi: usize| ((lo as f32 + EDGE_INSET) / n, (hi as f32 - EDGE_INSET) / n);
    let v3 = Vec3::new;

    let mut quads = Vec::new();
    if whole_faces {
        quads.push(quad(
            [v3(-h, -h, d), v3(h, -h, d), v3(h, h, d), v3(-h, h, d)],
            [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            Vec3::Z,
        ));
        quads.push(quad(
            [v3(h, -h, -d), v3(-h, -h, -d), v3(-h, h, -d), v3(h, h, -d)],
            [[1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]],
            Vec3::NEG_Z,
        ));
    } else {
        // One front and one back quad per row-run of masked texels.
        for y in 0..size {
            for (x0, x1) in runs(size, |x| opaque(x as i32, y as i32)) {
                let (xl, xr, yt, yb) = (xe(x0), xe(x1), ye(y), ye(y + 1));
                let (ul, ur) = (x0 as f32 / n, x1 as f32 / n);
                let (vt, vb) = (y as f32 / n, (y + 1) as f32 / n);
                quads.push(quad(
                    [v3(xl, yb, d), v3(xr, yb, d), v3(xr, yt, d), v3(xl, yt, d)],
                    [[ul, vb], [ur, vb], [ur, vt], [ul, vt]],
                    Vec3::Z,
                ));
                quads.push(quad(
                    [v3(xr, yb, -d), v3(xl, yb, -d), v3(xl, yt, -d), v3(xr, yt, -d)],
                    [[ur, vb], [ul, vb], [ul, vt], [ur, vt]],
                    Vec3::NEG_Z,
                ));
            }
        }
    }
    for x in 0..size {
        let xi = x as i32;
        let (u0, u1) = span(x, x + 1);
        // Left edges (-X) of column x, then right edges (+X).
        for (dir, side_x) in [(-1, xe(x)), (1, xe(x + 1))] {
            for (y0, y1) in runs(size, |y| opaque(xi, y as i32) && !opaque(xi + dir, y as i32)) {
                let (vt, vb) = span(y0, y1);
                let (yt, yb) = (ye(y0), ye(y1));
                quads.push(quad(
                    [v3(side_x, yb, -d), v3(side_x, yb, d), v3(side_x, yt, d), v3(side_x, yt, -d)],
                    [[u0, vb], [u1, vb], [u1, vt], [u0, vt]],
                    Vec3::X * dir as f32,
                ));
            }
        }
    }
    for y in 0..size {
        let yi = y as i32;
        let (v0, v1) = span(y, y + 1);
        // Top edges (+Y) of row y, then bottom edges (-Y).
        for (dir, side_y) in [(-1, ye(y)), (1, ye(y + 1))] {
            for (x0, x1) in runs(size, |x| opaque(x as i32, yi) && !opaque(x as i32, yi + dir)) {
                let (ul, ur) = span(x0, x1);
                let (xl, xr) = (xe(x0), xe(x1));
                quads.push(quad(
                    [v3(xl, side_y, d), v3(xr, side_y, d), v3(xr, side_y, -d), v3(xl, side_y, -d)],
                    [[ul, v1], [ur, v1], [ur, v0], [ul, v0]],
                    // Row y - 1 is above row y: a top edge faces +Y.
                    Vec3::Y * -dir as f32,
                ));
            }
        }
    }
    quads
}

/// [`sprite_quads`] as a triangle list for the entity passes (held and
/// dropped items): every vertex on layer `layer` with [`CUTOUT_FLAG`] set and
/// the placeholder light the caller stamps.
pub fn sprite_triangles(layer: u32, width: f32) -> Vec<Vertex> {
    triangles_of(layer, &sprite_quads(layer, width))
}

/// A quad list as the entity passes' triangle list, on layer `layer` with
/// [`CUTOUT_FLAG`] set.
pub(crate) fn triangles_of(layer: u32, quads: &[SpriteQuad]) -> Vec<Vertex> {
    let mut verts = Vec::with_capacity(quads.len() * 6);
    for q in quads {
        for i in [0, 1, 2, 0, 2, 3] {
            verts.push(Vertex {
                position: q.corners[i].to_array(),
                normal: q.normal.to_array(),
                tex_layer: layer | CUTOUT_FLAG,
                uv: q.uvs[i],
                light: Vertex::FULL_BRIGHT,
                sky_light: 0.0,
            });
        }
    }
    verts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block;
    use crate::mesh::{self, build_chunk_meshes};
    use crate::protocol::ItemRef;
    use crate::world::World;

    fn test_registry() -> BlockRegistry {
        BlockRegistry::new()
    }

    #[test]
    fn empty_has_no_verts() {
        assert!(held_item_mesh(ItemRef::Empty.into(), &test_registry(), HandSide::Right).is_empty());
    }

    #[test]
    fn block_makes_a_cube() {
        assert_eq!(held_item_mesh(ItemRef::Block(1).into(), &test_registry(), HandSide::Right).len(), 36);
    }

    #[test]
    fn tool_makes_nonempty_slab() {
        assert_eq!(held_item_mesh(ItemRef::Tool(2).into(), &test_registry(), HandSide::Right).len(), 36);
    }

    #[test]
    fn satori_tier_falls_back_not_panics() {
        let _ = held_item_mesh(ItemRef::Tool(4).into(), &test_registry(), HandSide::Right);
    }

    #[test]
    fn a_held_material_is_a_nonempty_mesh() {
        assert!(!held_item_mesh(ItemRef::Material(0).into(), &test_registry(), HandSide::Right).is_empty());
    }

    #[test]
    fn no_held_material_draws_a_transparent_texel_as_opaque() {
        // A held material is either a cut-out sprite (every vertex carries the
        // cutout bit, so `fs_main_cutout` drops the icon's transparent texels,
        // and every edge strip samples an opaque texel) or, when its icon has no
        // background to cut away, a cube of a fully opaque icon.
        let reg = test_registry();
        let mut checked = 0;
        for id in 0..=u16::MAX {
            let Ok(m) = MaterialId::try_from(id) else { continue };
            let layer = material_texture(m);
            let mesh = held_item_mesh(ItemRef::Material(id).into(), &reg, HandSide::Right);
            assert!(!mesh.is_empty(), "{m:?} draws nothing");
            checked += 1;
            if icon_has_clear_background(layer) {
                assert!(mesh.iter().all(|v| v.tex_layer & CUTOUT_FLAG != 0 && v.tex_layer & !CUTOUT_FLAG == layer), "{m:?}: a held material with a clear background must be a cut-out sprite");
                let mask = layer_mask(layer);
                for tri in mesh.chunks_exact(3) {
                    let n = Vec3::from(tri[0].normal);
                    if n.z.abs() > 0.5 {
                        continue; // front and back show the whole icon; the cutout bit drops its clear texels
                    }
                    let uv = [0, 1, 2].map(|i| tri[i].uv).iter().fold([0.0f32; 2], |a, u| [a[0] + u[0] / 3.0, a[1] + u[1] / 3.0]);
                    let (x, y) = ((uv[0] * 16.0) as usize, (uv[1] * 16.0) as usize);
                    assert!((mask[y.min(15)] >> x.min(15)) & 1 == 1, "{m:?}: an edge strip samples transparent texel ({x}, {y})");
                }
            } else {
                assert!(layer_mask(layer).iter().all(|r| *r == 0xFFFF), "{m:?}: a cube of an icon with clear texels");
                assert_eq!(mesh.len(), 36);
            }
        }
        assert!(checked > 20, "the material table was not enumerated ({checked})");
    }

    #[test]
    fn bread_in_the_hand_is_a_flat_sprite_centred_on_the_hand() {
        let reg = test_registry();
        let bread = MaterialId::Bread as u16;
        assert!(held_is_sprite(ItemRef::Material(bread), &reg));
        let mesh = held_item_mesh(ItemRef::Material(bread).into(), &reg, HandSide::Right);
        let (min_x, max_x) = mesh.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v.position[0]), a.1.max(v.position[0])));
        assert!(min_x >= -HELD_MATERIAL_WIDTH / 2.0 - 0.01 && max_x <= HELD_MATERIAL_WIDTH / 2.0 + 0.01, "the mesh is centred on the hand: {min_x}..{max_x}");
        let thick = mesh.iter().map(|v| v.position[2].abs()).fold(0.0f32, f32::max);
        assert!(thick < 0.03, "a sprite is thin ({thick})");
    }

    #[test]
    fn tool_tier_uses_authoritative_texture() {
        // The in-hand tool texture must match the dropped-item lookup, so a
        // Satori tool (tier 4) is NOT the diamond layer. This guards against
        // the in-hand vs on-ground mismatch the review caught.
        assert_eq!(tool_texture(ToolMaterial::Satori), crate::block::TEX_ITEM_SATORI);
        assert_ne!(tool_texture(ToolMaterial::Satori), tool_texture(ToolMaterial::Diamond));
    }

    #[test]
    fn material_resolves_to_its_own_texture() {
        // A known non-stick material (Diamond) must resolve to its own item
        // texture, not the stick fallback — proving the u16 -> MaterialId
        // path is wired up rather than always returning the placeholder.
        let diamond_id = MaterialId::Diamond as u16;
        assert_eq!(
            MaterialId::try_from(diamond_id).map(material_texture),
            Ok(material_texture(MaterialId::Diamond))
        );
        assert_ne!(material_texture(MaterialId::Diamond), TEX_ITEM_STICK);
    }

    #[test]
    fn a_torch_is_a_sprite_and_stone_is_a_cube() {
        let reg = test_registry();
        assert_eq!(block_look(block::TORCH, &reg), ItemLook::Sprite { layer: reg.tex_top(block::TORCH) });
        assert_eq!(
            block_look(block::STONE, &reg),
            ItemLook::Cube {
                top: reg.tex_top(block::STONE),
                side: reg.tex_side(block::STONE),
                bottom: reg.tex_bottom(block::STONE),
            }
        );
        // The held stone is still the 36-vertex cube; the held torch is not.
        assert_eq!(held_item_mesh(ItemRef::Block(block::STONE).into(), &reg, HandSide::Right).len(), 36);
        let torch = held_item_mesh(ItemRef::Block(block::TORCH).into(), &reg, HandSide::Right);
        assert!(!torch.is_empty() && torch.len() != 36, "a held torch is a sprite, not a cube");
    }

    #[test]
    fn a_sprite_is_a_sixteenth_of_its_width_deep() {
        for width in [HELD_SPRITE_WIDTH, DROP_SPRITE_WIDTH, FRAME_SPRITE_WIDTH] {
            let quads = sprite_quads(block::TEX_TORCH, width);
            let mut lo = Vec3::splat(f32::MAX);
            let mut hi = Vec3::splat(f32::MIN);
            for p in quads.iter().flat_map(|q| q.corners) {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let size = hi - lo;
            assert!((size.x - width).abs() < 1e-6 && (size.y - width).abs() < 1e-6, "{width} across: {size}");
            assert!((size.z - width / 16.0).abs() < 1e-6, "{width} wide: depth {} is not 1/16 of it", size.z);
            assert!((lo + hi).length() < 1e-6, "centred on the origin: {lo} .. {hi}");
        }
    }

    /// Texel `(x, y)` of a texture layer.
    fn texel(tex: &[u8], x: usize, y: usize) -> [u8; 4] {
        let i = (y * 16 + x) * 4;
        [tex[i], tex[i + 1], tex[i + 2], tex[i + 3]]
    }

    #[test]
    fn a_torch_sprite_is_cut_from_its_opaque_texels() {
        let textures = crate::texture_gen::generate_textures();
        let tex = &textures[block::TEX_TORCH as usize];
        let quads = sprite_quads(block::TEX_TORCH, 1.0);
        // Front and back, and the merged edge runs round the flame and the
        // handle (12 quads by hand count), well below one quad per texel.
        assert!(quads.len() <= 16, "{} quads", quads.len());
        for q in &quads[2..] {
            // An edge strip stays inside opaque texels: every texel its UV
            // rect touches is opaque, so its colour is the torch's own.
            let (u0, u1) = q.uvs.iter().fold((f32::MAX, f32::MIN), |a, uv| (a.0.min(uv[0]), a.1.max(uv[0])));
            let (v0, v1) = q.uvs.iter().fold((f32::MAX, f32::MIN), |a, uv| (a.0.min(uv[1]), a.1.max(uv[1])));
            let cols = (u0 * 16.0).floor() as usize..=((u1 * 16.0).ceil() as usize - 1);
            let rows = (v0 * 16.0).floor() as usize..=((v1 * 16.0).ceil() as usize - 1);
            assert!(
                cols.clone().count() == 1 || rows.clone().count() == 1,
                "an edge strip is one texel across: cols {cols:?} rows {rows:?}"
            );
            for y in rows.clone() {
                for x in cols.clone() {
                    assert_eq!(texel(tex, x, y)[3], 255, "edge {:?} samples transparent texel ({x}, {y})", q.normal);
                }
            }
        }
    }

    #[test]
    fn sprite_faces_wind_outward() {
        // The chunk pipeline culls back faces: each triangle's winding (from
        // its positions) must face the way its normal says.
        let reg = test_registry();
        let verts = held_item_mesh(ItemRef::Block(block::TORCH).into(), &reg, HandSide::Right);
        assert!(verts.len().is_multiple_of(3));
        for tri in verts.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|v| Vec3::from(v.position));
            let n = Vec3::from(tri[0].normal);
            assert!((b - a).cross(c - a).dot(n) > 0.0, "a triangle winds against its normal {n}");
        }
    }

    #[test]
    fn only_sprite_vertices_carry_the_cutout_bit() {
        let reg = test_registry();
        let cut = |v: &Vertex| v.tex_layer & CUTOUT_FLAG != 0;
        // Held.
        let torch = held_item_mesh(ItemRef::Block(block::TORCH).into(), &reg, HandSide::Right);
        assert!(torch.iter().all(cut), "every held-torch vertex is cut out");
        assert_eq!(torch[0].tex_layer & 0xFFFF, block::TEX_TORCH);
        for item in [ItemRef::Block(block::STONE), ItemRef::Tool(2), ItemRef::Material(0)] {
            assert!(!held_item_mesh(item.into(), &reg, HandSide::Right).iter().any(cut), "{item:?} carries no cutout bit");
        }
        // Dropped.
        let mut ecs = hecs::World::new();
        crate::entity::spawn_item(&mut ecs, Vec3::new(0.0, 65.0, 0.0), crate::item::ItemStack::new_block(block::TORCH, 1), 0);
        let torch_drop = crate::entity_model::build_item_entity_vertices(&ecs, &reg, 0, Vec3::new(9.0, 70.0, 9.0), |_| (1.0, 0.0));
        assert!(!torch_drop.is_empty() && torch_drop.iter().all(cut), "a dropped torch is a cut-out sprite");
        let mut ecs = hecs::World::new();
        crate::entity::spawn_item(&mut ecs, Vec3::new(0.0, 65.0, 0.0), crate::item::ItemStack::new_block(block::STONE, 1), 0);
        let stone_drop = crate::entity_model::build_item_entity_vertices(&ecs, &reg, 0, Vec3::new(9.0, 70.0, 9.0), |_| (1.0, 0.0));
        assert_eq!(stone_drop.len(), 36, "a dropped stone block is still the drop cube");
        assert!(!stone_drop.iter().any(cut));
        // In the world: placed blocks never carry it, a framed stone neither;
        // a framed torch's sprite does.
        let mut w = World::new();
        for (i, id) in [block::TORCH, block::WHEAT_STAGE_3, block::STONE, block::GLASS, crate::rail::TRACK].into_iter().enumerate() {
            w.set_block(2 + 2 * i as i32, 3, 2, id);
        }
        let framed = |w: &mut World, at: (i32, i32, i32), id: BlockId| {
            w.set_block(at.0, at.1, at.2, block::ITEM_FRAME);
            w.set_meta(at, crate::meta::with_facing(0, crate::meta::Facing::South));
            let mut f = crate::item_frame::ItemFrameData::new();
            assert!(f.try_insert(crate::item::ItemStack::new_block(id, 1)));
            w.insert_item_frame(at, f);
        };
        framed(&mut w, (2, 6, 2), block::STONE);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert!(!m.opaque.vertices.iter().chain(&m.transparent.vertices).any(cut), "no placed block is cut out");
        assert!(m.cutout.vertices.is_empty(), "a framed stone is a cube, in the opaque pass");
        framed(&mut w, (6, 6, 2), block::TORCH);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert!(!m.opaque.vertices.iter().chain(&m.transparent.vertices).any(cut), "the terrain buckets never hold the bit");
        let flagged: Vec<&Vertex> = m.cutout.vertices.iter().filter(|&v| cut(v)).collect();
        assert_eq!(flagged.len(), m.cutout.vertices.len(), "the cutout bucket holds only cut-out vertices");
        assert_eq!(flagged.len(), 4 * sprite_quads(block::TEX_TORCH, FRAME_SPRITE_WIDTH).len(), "the framed torch's sprite");
        assert!(flagged.iter().all(|v| (6.0..=7.0).contains(&v.position[0]) && (6.0..=7.0).contains(&v.position[1])));
    }

    /// Whether the mesher draws one `id` at (5, 5, 5) as something an item
    /// shows as a sprite: a cross billboard, a flat cable (every face up), track
    /// (rails on sleepers, nothing else), or the torch's emissive pole.
    fn meshed_as_sprite(id: BlockId, reg: &BlockRegistry) -> bool {
        let mut w = World::new();
        w.set_block(0, 0, 0, block::AIR);
        w.set_block(5, 5, 5, id);
        let m = build_chunk_meshes(0, 0, 0, &w, reg);
        let o = &m.opaque.vertices;
        !m.plants.is_empty()
            || (!o.is_empty() && o.iter().all(|v| v.normal == [0.0, 1.0, 0.0]))
            || (!o.is_empty() && o.iter().all(|v| [block::TEX_RAIL_STEEL, block::TEX_RAIL_SLEEPER].contains(&v.tex_layer)))
            || o.iter().any(|v| v.light > 1.5)
    }

    #[test]
    fn every_block_item_follows_how_the_mesher_draws_its_block() {
        // The shape rule covers every registered id: the item is a sprite
        // exactly when the mesher draws the block as a billboard, a flat rail
        // or the torch, checked against what the mesher really emits.
        let reg = test_registry();
        let mut sprites = Vec::new();
        for id in 0..reg.len() as BlockId {
            let look = block_look(id, &reg);
            let class = mesh::render_class(id, &reg);
            let sprite = matches!(look, ItemLook::Sprite { .. });
            // The lantern is its own model as an item, whatever the mesher's class says.
            let full_tile = FULL_TILE_BLOCKS.contains(&id) || look == ItemLook::Lantern;
            // The Wind Turbine is shaped in the world, its whole picture as an item.
            let turbine = crate::block_shape::shape_of(id) == crate::block_shape::BlockShape::Turbine;
            assert_eq!(
                sprite,
                (meshed_as_sprite(id, &reg) && !full_tile) || turbine,
                "block {id} ({}) is {class:?}, item {look:?}",
                reg.get(id).name
            );
            if let ItemLook::Sprite { layer } = look {
                let icon = if turbine { reg.tex_side(id) } else { reg.tex_top(id) };
                assert_eq!(layer, icon, "a sprite shows the inventory icon");
                sprites.push(id);
            }
        }
        for id in [block::TORCH, block::TALL_GRASS, block::WHEAT_STAGE_3, block::CORNFLOWER, block::LADDER, crate::rail::TRACK, block::CABLE] {
            assert!(sprites.contains(&id), "block {id} ({}) is a sprite", reg.get(id).name);
        }
        for id in [block::STONE, block::GLASS, block::OAK_LEAVES, block::ITEM_FRAME, block::CAMPFIRE_SMOKE] {
            assert!(!sprites.contains(&id), "block {id} ({}) is a cube", reg.get(id).name);
        }
        // The full-tile exceptions are billboards in the world, cubes as items.
        for id in FULL_TILE_BLOCKS {
            assert!(meshed_as_sprite(id, &reg), "block {id} ({}) is a billboard in the world", reg.get(id).name);
            assert!(matches!(block_look(id, &reg), ItemLook::Cube { .. }), "block {id} ({}) is a cube item", reg.get(id).name);
        }
    }

    /// A dropped or framed Wind Turbine is the whole machine, not just its
    /// rotor: its sprite has the mast and foot under the blades.
    #[test]
    fn a_dropped_or_framed_turbine_is_the_whole_turbine() {
        let reg = test_registry();
        let layers = crate::texture_gen::generate_textures();
        for id in [block::WINDMILL, block::WINDMILL_TURNING] {
            let ItemLook::Sprite { layer } = block_look(id, &reg) else { panic!("block {id} is a sprite") };
            assert_eq!(item_look(&crate::item::Item::Block(id), &reg), ItemLook::Sprite { layer });
            let p = &layers[layer as usize];
            let opaque = |x: usize, y: usize| p[(y * 16 + x) * 4 + 3] == 255;
            assert!((5..11).all(|x| opaque(x, 15)), "block {id}: the foot");
            assert!((9..13).all(|y| opaque(7, y) && opaque(8, y)), "block {id}: the mast");
            assert!((0..3).any(|y| (0..16).any(|x| opaque(x, y))), "block {id}: the rotor on top");
            assert!(!crate::block::TEX_TURBINE_ROTOR.contains(&layer) && !crate::block::TEX_TURBINE_ROTOR_TURNING.contains(&layer));
        }
    }

    #[test]
    fn the_hand_lantern_is_its_model_everywhere_and_no_other_block_is() {
        let reg = test_registry();
        assert_eq!(block_look(block::LANTERN, &reg), ItemLook::Lantern);
        assert_eq!(item_look(&Item::Block(block::LANTERN), &reg), ItemLook::Lantern);
        assert_eq!(item_ref_look(ItemRef::Block(block::LANTERN), &reg), Some(ItemLook::Lantern));
        assert!(!FULL_TILE_BLOCKS.contains(&block::LANTERN));
        for id in 0..reg.len() as BlockId {
            if id != block::LANTERN {
                assert_ne!(block_look(id, &reg), ItemLook::Lantern, "block {id}");
            }
        }
    }

    /// Opaque texels of `mask`.
    fn opaque_count(mask: &Mask) -> u32 {
        mask.iter().map(|row| row.count_ones()).sum()
    }

    #[test]
    fn every_sprite_icon_has_a_transparent_background() {
        // Every block an item shows as a sprite samples an icon whose art
        // stands on a transparent background (cut out by `fs_main_cutout`), so
        // no sprite is a square card: some of the icon is art, at least an
        // eighth of it is transparent (the densest stock icon, a mature cotton
        // plant, is 42 texels of 256), and the transparency reaches the
        // icon's border, around the art, not only holes inside it.
        let reg = test_registry();
        let n = ICON as i32;
        let mut bad = Vec::new();
        for id in 0..reg.len() as BlockId {
            // Tier 3 S9-1 — a block that is never an item (the Ribbon) has no item look to show.
            if crate::works::never_an_item(id) {
                continue;
            }
            let ItemLook::Sprite { layer } = block_look(id, &reg) else { continue };
            let mask = layer_mask(layer);
            let art = opaque_count(&mask);
            let border_clear = (0..n)
                .flat_map(|i| (0..n).map(move |j| (i, j)))
                .filter(|&(x, y)| x == 0 || y == 0 || x == n - 1 || y == n - 1)
                .filter(|&(x, y)| !opaque(&mask, x, y))
                .count();
            if art == 0 || art > 224 || border_clear == 0 {
                bad.push((reg.get(id).name, art, border_clear));
            }
        }
        assert!(
            bad.is_empty(),
            "sprite icons without a transparent background (name, opaque texels of 256, clear border texels of 60): {bad:?}"
        );
    }

    #[test]
    fn full_tile_blocks_have_no_background() {
        // The cube exceptions are exactly the billboards whose texture has no
        // transparent texel: once one gains a background it should be a
        // sprite like the rest.
        let reg = test_registry();
        for id in FULL_TILE_BLOCKS {
            assert_eq!(layer_mask(reg.tex_top(id)), SOLID, "block {id} ({}) has a background now", reg.get(id).name);
        }
    }

    #[test]
    fn sprite_sizes_stay_bounded() {
        // Every sprite-class block's sprite, edges merged into runs, stays well
        // under one quad per texel.
        let reg = test_registry();
        let mut most = (0usize, 0 as BlockId);
        for id in 0..reg.len() as BlockId {
            if let ItemLook::Sprite { layer } = block_look(id, &reg) {
                let n = sprite_quads(layer, 1.0).len();
                if n > most.0 {
                    most = (n, id);
                }
            }
        }
        eprintln!("ITEMMODEL most quads: {} ({})", most.0, reg.get(most.1).name);
        assert!(most.0 <= 256, "{} quads for {}", most.0, reg.get(most.1).name);
    }

    #[test]
    fn a_layer_past_the_stock_set_is_a_plain_card() {
        let past = crate::texture_gen::texture_count() + 7;
        let quads = sprite_quads(past, 1.0);
        assert_eq!(quads.len(), 6, "front, back and the four border edges");
    }

    fn pos_set(v: &[Vertex]) -> Vec<[i32; 3]> {
        let mut p: Vec<[i32; 3]> = v.iter().map(|v| v.position.map(|c| (c * 1000.0).round() as i32)).collect();
        p.sort_unstable();
        p.dedup();
        p
    }

    #[test]
    fn a_remote_hand_names_its_tool_type_only_for_a_tool() {
        use crate::protocol::item_kind;
        let tool = |kind, tool| HeldItem::from_wire(HeldWire { kind, id: 2, tool }).tool;
        assert_eq!(tool(item_kind::TOOL, 0), Some(ToolType::Pickaxe));
        assert_eq!(tool(item_kind::TOOL, 2), Some(ToolType::Sword));
        // Not a tool (a default-built packet carries tool byte 0 beside an empty pair).
        assert_eq!(tool(item_kind::EMPTY, 0), None);
        assert_eq!(tool(item_kind::BLOCK, 0), None);
        assert_eq!(tool(item_kind::TOOL, HeldWire::NO_TOOL), None);
    }

    #[test]
    fn a_remote_tool_with_an_unknown_tool_byte_draws_the_plain_slab() {
        use crate::protocol::item_kind;
        let reg = test_registry();
        let slab = pos_set(&held_item_mesh(ItemRef::Tool(2).into(), &reg, HandSide::Right));
        // 13 is the Spyglass since pt1124 (0.2.43); 14 the Grappling Hook since Tier 3 S8g.
        for byte in [15u8, 99, 200, 254] {
            let held = HeldItem::from_wire(HeldWire { kind: item_kind::TOOL, id: 2, tool: byte });
            assert_eq!(held.tool, None, "byte {byte}");
            assert_eq!(pos_set(&held_item_mesh(held, &reg, HandSide::Right)), slab, "byte {byte} is the slab");
        }
        // And a known byte is not.
        let pick = HeldItem::from_wire(HeldWire { kind: item_kind::TOOL, id: 2, tool: 0 });
        assert_ne!(pos_set(&held_item_mesh(pick, &reg, HandSide::Right)), slab);
    }

    #[test]
    fn a_rod_with_its_line_out_loses_its_rig_and_nothing_else_does() {
        let reg = BlockRegistry::new();
        let rod = HeldItem::of(&Item::Tool(crate::crafting::Tool::new(ToolType::FishingRod, ToolMaterial::Wood)));
        assert!(!rod.line_out, "a held item is rigged until told otherwise");
        let (rigged, bare) = (held_item_mesh(rod, &reg, HandSide::Right), held_item_mesh(rod.with_line_out(true), &reg, HandSide::Right));
        assert_eq!(rigged.len() - bare.len(), 3 * 36);
        let sword = HeldItem::of(&Item::Tool(crate::crafting::Tool::new(ToolType::Sword, ToolMaterial::Iron)));
        assert_eq!(pos_set(&held_item_mesh(sword, &reg, HandSide::Right)), pos_set(&held_item_mesh(sword.with_line_out(true), &reg, HandSide::Right)));
        let torch = HeldItem::from(ItemRef::Block(crate::block::TORCH));
        assert_eq!(pos_set(&held_item_mesh(torch, &reg, HandSide::Left)), pos_set(&held_item_mesh(torch.with_line_out(true), &reg, HandSide::Left)));
    }

    #[test]
    fn the_local_players_tool_knows_its_type() {
        let sword = Item::Tool(crate::crafting::Tool::new(ToolType::Sword, ToolMaterial::Iron));
        let held = HeldItem::of(&sword);
        assert_eq!(held, HeldItem { item: ItemRef::Tool(2), tool: Some(ToolType::Sword), armour: None, plan: false, plan_stage: 4, line_out: false });
        let wire = HeldWire::of(Some(&sword));
        assert_eq!(HeldItem::from_wire(wire), held, "the local item and its wire form draw the same");
    }

    #[test]
    fn the_held_sprite_mesh_is_centred_on_the_hand_for_both_hands() {
        // No sideways offset: the pose (`hold_pose`) puts it in the fist.
        let reg = test_registry();
        for side in [HandSide::Right, HandSide::Left] {
            let v = held_item_mesh(ItemRef::Block(block::TORCH).into(), &reg, side);
            let n = v.len() as f32;
            let (cx, cy) = (v.iter().map(|v| v.position[0]).sum::<f32>() / n, v.iter().map(|v| v.position[1]).sum::<f32>() / n);
            assert!(cx.abs() < 0.1 && cy.abs() < 0.2, "{side:?}: centre ({cx}, {cy})");
            let (lo, hi) = (v.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min), v.iter().map(|v| v.position[0]).fold(f32::MIN, f32::max));
            assert!(lo < -0.01 && hi > 0.01 && hi <= HELD_SPRITE_WIDTH / 2.0 + 0.01, "{side:?}: x {lo}..{hi}");
        }
    }
}

#[cfg(test)]
mod armour_held_tests {
    use super::*;
    use crate::armour::{all_armour_combos, ArmourItem};
    use crate::protocol::PlayerState;

    fn armour(slot: ArmourSlot, material: ArmourMaterial) -> Item {
        Item::Armour(ArmourItem::new(slot, material))
    }

    fn avatar_holding(wire: HeldWire) -> PlayerState {
        PlayerState {
            player_index: 1, x: 0.0, y: 0.0, z: 0.0, yaw: 0.0, pitch: 0.0, health: 20.0,
            held_kind: wire.kind, held_id: wire.id, anim_state: 0, flags: 0, skin_key: 0,
            held_tool: wire.tool, off_kind: 0, off_id: 0, off_tool: HeldWire::NO_TOOL,
        }
    }

    #[test]
    fn every_armour_piece_in_a_hand_builds_a_model() {
        let reg = BlockRegistry::new();
        for (slot, material) in all_armour_combos() {
            let item = armour(slot, material);
            let local = HeldItem::of(&item);
            assert!(!local.is_empty(), "{slot:?} {material:?} is not an empty hand");
            for side in [HandSide::Right, HandSide::Left] {
                assert!(!held_item_mesh(local, &reg, side).is_empty(), "{slot:?} {material:?} {side:?}");
            }
            // The local item and its wire form draw the same.
            let wire = HeldWire::of(Some(&item));
            assert_eq!(HeldItem::from_wire(wire), local, "{slot:?} {material:?}");
            assert_eq!(
                held_item_mesh(HeldItem::from_wire(wire), &reg, HandSide::Right).len(),
                held_item_mesh(local, &reg, HandSide::Right).len()
            );
        }
    }

    #[test]
    fn an_armour_piece_is_seen_in_first_person_and_on_the_third_person_hand() {
        let reg = BlockRegistry::new();
        let item = armour(ArmourSlot::Chestplate, ArmourMaterial::Diamond);
        let held = HeldItem::of(&item);
        let (_, first_person) = crate::viewmodel::build_viewmodel_vertices(
            HandSide::Right, held, 0.0, 0.0, 0, &reg, crate::skin_uv::ArmModel::Classic, 16.0 / 9.0,
        );
        assert!(!first_person.is_empty(), "a chestplate held in first person is drawn");
        let ps = avatar_holding(HeldWire::of(Some(&item)));
        let (_, third_person) = crate::entity_model::build_player_avatar_vertices(
            &ps, 0.0, 0, 0, 1.0, &reg, crate::skin_uv::ArmModel::Classic,
        );
        assert_eq!(
            third_person.len(),
            crate::armour_model::held_mesh(ArmourSlot::Chestplate, ArmourMaterial::Diamond).len(),
            "the avatar's hand carries the piece's model"
        );
        let bare = avatar_holding(HeldWire::EMPTY);
        let (_, nothing) = crate::entity_model::build_player_avatar_vertices(
            &bare, 0.0, 0, 0, 1.0, &reg, crate::skin_uv::ArmModel::Classic,
        );
        assert!(nothing.is_empty());
    }

    #[test]
    fn dropped_armour_is_its_own_model_not_an_iron_ingot_cube() {
        let reg = BlockRegistry::new();
        for (slot, material) in all_armour_combos() {
            assert_eq!(item_look(&armour(slot, material), &reg), ItemLook::Armour { slot, material });
        }
        // Not the legacy pair either: that is the possession claim, which names no armour.
        assert_eq!(crate::inventory::item_to_ref(&armour(ArmourSlot::Boots, ArmourMaterial::Iron)), ItemRef::Empty);
    }

    /// pt1124 (0.2.43) — a dropped spyglass is its own model; any other tool keeps its cube.
    #[test]
    fn a_dropped_spyglass_is_its_own_model_not_a_tier_cube() {
        let reg = BlockRegistry::new();
        let spy = Item::Tool(crate::crafting::Tool::new(crate::crafting::ToolType::Spyglass, ToolMaterial::Wood));
        assert_eq!(item_look(&spy, &reg), ItemLook::Spyglass);
        let pick = Item::Tool(crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, ToolMaterial::Wood));
        assert!(matches!(item_look(&pick, &reg), ItemLook::Cube { .. }));
        // The ground model is the hand's model, laid down.
        let mut ecs = hecs::World::new();
        crate::entity::spawn_item(&mut ecs, glam::Vec3::new(5.0, 10.0, 5.0), crate::item::ItemStack::new_tool(crate::crafting::Tool::new(crate::crafting::ToolType::Spyglass, ToolMaterial::Wood)), 0);
        let v = crate::entity_model::build_item_entity_vertices(&ecs, &reg, 0, glam::Vec3::new(50.0, 10.0, 50.0), |_| (1.0, 0.0));
        let hand = crate::held_tool_model::tool_model_with(crate::crafting::ToolType::Spyglass, ToolMaterial::Wood, crate::viewmodel::HandSide::Right, false);
        assert_eq!(v.len(), hand.len());
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v.position[1]), a.1.max(v.position[1])));
        assert!(lo > 10.0 && hi - lo < 0.2, "it lies on its side above the ground ({lo}..{hi})");
    }

    #[test]
    fn a_held_plan_is_its_parchment_cube() {
        let reg = BlockRegistry::new();
        let plan = Item::Plan(Box::new(crate::plan::PlanData::placeholder()));
        let held = HeldItem::of(&plan);
        assert!(!held.is_empty());
        assert_eq!(held_item_mesh(held, &reg, HandSide::Right).len(), 36);
        assert_eq!(HeldItem::from_wire(HeldWire::of(Some(&plan))), held);
        assert_eq!(item_look(&plan, &reg), PLAN_LOOK);
    }

    #[test]
    fn a_newer_peers_unknown_armour_draws_an_empty_hand() {
        let reg = BlockRegistry::new();
        for wire in [
            HeldWire { kind: crate::protocol::item_kind::ARMOUR, id: 99, tool: 0 },
            HeldWire { kind: crate::protocol::item_kind::ARMOUR, id: 0, tool: 200 },
            HeldWire { kind: crate::protocol::item_kind::ARMOUR, id: 300, tool: 0 },
        ] {
            let held = HeldItem::from_wire(wire);
            assert!(held.is_empty(), "{wire:?}");
            assert!(held_item_mesh(held, &reg, HandSide::Right).is_empty());
        }
    }
}
