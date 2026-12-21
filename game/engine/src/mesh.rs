//! Greedy meshing for chunk rendering.
//!
//! Spec 03 Section 2.3: Greedy meshing merges adjacent faces with identical attributes
//! into larger quads, reducing vertex count by 60-80% for natural terrain.
//!
//! Vertex format: position + normal + texture layer + UV (tiled for merged faces).

use crate::block::{self, BlockId, BlockRegistry, AIR, WATER};
use crate::chunk::{Chunk, CHUNK_SIZE};
use crate::world::World;

mod logs;
mod occlusion;
mod smooth_light;
mod torch_bracket;
use occlusion::{Corners, Neighbourhood};
use smooth_light::{CornerLight, LightField};

/// Vertex format for chunk meshes: position, normal, texture array
/// layer, UV, and **per-vertex light** (Spec 30, 0.0–1.0; 1.0 = fully
/// bright). The light value is sampled at mesh-build time from the
/// adjacent block's chunk light data; the fragment shader multiplies
/// the texture-lit colour by this factor so dark corners actually
/// darken, while bright areas (sky / near a torch) stay full.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Low 16 bits select the layer. Bits 24..25 are the occlusion count,
    /// 26..27 the seasonal leaf species (zero for unchanged colours).
    pub tex_layer: u32,
    pub uv: [f32; 2],
    /// Block-light channel (torch/lava/lamp), 0..=1 (+ the >1.5 emissive
    /// sentinel). The shader lights it warm, with a fixed per-face shade and
    /// no time input (Spec 03 §4.7, `world_light`). Every feeder passes the
    /// real block level here: a final brightness with `sky_light` 0 would
    /// render as torchlight (warm, unshaded, as bright at midnight as at noon).
    /// On the avatar pipeline this is the fade alpha instead.
    pub light: f32,
    /// Sky-light channel, 0..=1 — scaled by time-of-day in the shader
    /// (`sky * sun_brightness`) and shaded by the sun, so nights actually
    /// darken sky-lit faces while torch-light keeps working (P1, 2026-07-04).
    /// Something lit like open ground passes `(0.0, 1.0)`. On the avatar
    /// pipeline this is sky already scaled by the day's brightness.
    pub sky_light: f32,
}

impl Vertex {
    /// A builder's placeholder `light` (with `sky_light` 0) before the real
    /// channels are stamped on: entity parts get the sampled `(block, sky)`
    /// (`entity_model::apply_light_channels`), micro-model shells take their
    /// instance's light in `vs_micro`. Left unstamped it renders as full
    /// torchlight (Spec 03 §4.7), so no feeder may ship it as is.
    pub const FULL_BRIGHT: f32 = 1.0;

    /// Emissive sentinel for `light`: `fs_main` draws a vertex with
    /// `light > 1.5` mostly unlit, so a self-lit part (a torch, Satoshi's
    /// amulet, the GlowSquid) shows its own colour at night and in a dark hut.
    /// The same value as `entity_model::SATOSHI_GLOW_LIGHT`.
    pub const EMISSIVE: f32 = crate::entity_model::SATOSHI_GLOW_LIGHT;

    const ATTRIBS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        0 => Float32x3,  // position
        1 => Float32x3,  // normal
        2 => Uint32,     // tex_layer
        3 => Float32x2,  // uv
        4 => Float32,    // block light (avatar pipeline: fade alpha)
        5 => Float32,    // sky light
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// A built mesh ready for upload to GPU.
#[derive(Clone, Debug, Default)]
pub struct ChunkMesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// One instanced plant (flower / tall grass / crop / berry bush). The
/// renderer draws all of a chunk's plants with a single instanced draw of a
/// shared unit cross-billboard, so each plant costs this 32-byte record
/// instead of 8 baked vertices (~288 bytes) in the chunk mesh. `pos` is the
/// world-space min corner of the plant's AABB; `size` is `max - min`; the
/// unit cross (local coords in `[0,1]³`) is scaled by `size` and offset by
/// `pos` in the vertex shader, preserving the per-block footprint that
/// `non_solid_shape_for` gives each species.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PlantInstance {
    pub pos: [f32; 3],
    pub size: [f32; 3],
    pub tex_layer: u32,
    pub light: f32,
    /// Campaign N — sky-light channel (0..=1), split from `light` so the
    /// shader's light rule (Spec 03 §4.7) dims plants at night.
    pub sky: f32,
}

impl PlantInstance {
    const ATTRIBS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        // Continue location numbering after the unit-cross vertex (0,1).
        2 => Float32x3, // instance pos
        3 => Float32x3, // instance size
        4 => Uint32,    // tex_layer
        5 => Float32,   // block light
        6 => Float32,   // sky light
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// A placed micro-model instance (owner-inbox #18). Byte-identical to
/// `PlantInstance` (`pos` = host block min corner, `size` = host extent, usually
/// `[1,1,1]`; `tex_layer` is unused by the near micro shader but kept so the
/// Phase-D far-LOD can reuse the *plant* pipeline + this very buffer for a
/// billboard fallback; `light` is the placement light). The bake-time per-vertex
/// texture/normal live in the shared shell geometry, not here.
///
/// Its `layout()` puts the instance attrs at **locations 5-8**, because a micro
/// pipeline pairs this with the baked shell's full `Vertex` (locations 0-4) —
/// unlike the plant pipeline, whose `PlantGeoVertex` uses only 0-1 and so leaves
/// 2-5 free for `PlantInstance`. Same 32-byte layout as `PlantInstance`, so the
/// two buffers are interchangeable at the byte level.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MicroInstance {
    pub pos: [f32; 3],
    pub size: [f32; 3],
    pub tex_layer: u32,
    pub light: f32,
    /// Campaign N — sky-light channel (0..=1); see `PlantInstance.sky`.
    pub sky: f32,
}

impl MicroInstance {
    const ATTRIBS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        // After the baked shell `Vertex` (locations 0-5, incl. sky_light).
        6 => Float32x3, // instance pos
        7 => Float32x3, // instance size
        8 => Uint32,    // tex_layer (far-LOD billboard only; near uses the shell's)
        9 => Float32,   // placement block light
        10 => Float32,  // placement sky light
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// Group a chunk's micro-model instances by block type — one batch per distinct
/// type. The renderer uploads one GPU instance buffer per batch and issues one
/// instanced draw per batch, so the **batch count == the draw-call count** for
/// the chunk. Pure (no GPU) so it's unit-testable as a regression proxy for the
/// "one draw per micro-model type" cost guarantee (the doc's Phase-B acceptance).
pub fn group_micro_instances(
    instances: &[(BlockId, MicroInstance)],
) -> Vec<(BlockId, Vec<MicroInstance>)> {
    let mut by_type: ahash::AHashMap<BlockId, Vec<MicroInstance>> = ahash::AHashMap::new();
    for (block_id, inst) in instances {
        by_type.entry(*block_id).or_default().push(*inst);
    }
    by_type.into_iter().collect()
}

/// Per-particle GPU instance (2026-07-05 particle framework). Expanded into a
/// camera-facing quad by `vs_particle` using `CameraUniform.cam_right/cam_up`
/// (per-player → correct in split-screen). 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ParticleInstance {
    pub pos: [f32; 3],
    /// World-space half-extent of the billboard.
    pub size: f32,
    pub color: [f32; 4],
    pub tex_layer: u32,
    pub _pad: [u32; 3],
}

impl ParticleInstance {
    const ATTRIBS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        // Continue location numbering after the unit-quad vertex (0,1).
        2 => Float32x4, // pos.xyz + size in w
        3 => Float32x4, // color rgba
        4 => Uint32,    // tex_layer
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// The shared unit quad for particle billboards: local xy in [-0.5, 0.5],
/// z = 0, uv 0..1. Reuses [`PlantGeoVertex`] (local + uv) as the vertex type.
pub fn particle_unit_quad() -> (Vec<PlantGeoVertex>, Vec<u32>) {
    let verts = vec![
        PlantGeoVertex { local: [-0.5, -0.5, 0.0], uv: [0.0, 1.0] },
        PlantGeoVertex { local: [0.5, -0.5, 0.0], uv: [1.0, 1.0] },
        PlantGeoVertex { local: [0.5, 0.5, 0.0], uv: [1.0, 0.0] },
        PlantGeoVertex { local: [-0.5, 0.5, 0.0], uv: [0.0, 0.0] },
    ];
    (verts, vec![0, 1, 2, 0, 2, 3])
}

/// One vertex of the shared unit cross-billboard (local space `[0,1]³`).
/// Position + uv only; lighting/texture come from the per-instance data.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PlantGeoVertex {
    pub local: [f32; 3],
    pub uv: [f32; 2],
}

impl PlantGeoVertex {
    const ATTRIBS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![
        0 => Float32x3, // local position
        1 => Float32x2, // uv
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// The shared cross-billboard geometry: two perpendicular quads in local
/// `[0,1]³` space. Drawn with `cull_mode: None` so each quad shows from both
/// sides — a cross visible from every direction with just 8 verts / 12
/// indices, scaled + positioned per instance in the vertex shader.
pub fn plant_unit_cross() -> (Vec<PlantGeoVertex>, Vec<u32>) {
    let v = |x: f32, y: f32, z: f32, u: f32, w: f32| PlantGeoVertex {
        local: [x, y, z],
        uv: [u, w],
    };
    // uv (0,1)=bottom-left … (0,0)=top-left so the full texture maps once.
    let verts = vec![
        // Plane A: (0,0)→(1,1) diagonal.
        v(0.0, 0.0, 0.0, 0.0, 1.0),
        v(1.0, 0.0, 1.0, 1.0, 1.0),
        v(1.0, 1.0, 1.0, 1.0, 0.0),
        v(0.0, 1.0, 0.0, 0.0, 0.0),
        // Plane B: (0,1)→(1,0) diagonal.
        v(0.0, 0.0, 1.0, 0.0, 1.0),
        v(1.0, 0.0, 0.0, 1.0, 1.0),
        v(1.0, 1.0, 0.0, 1.0, 0.0),
        v(0.0, 1.0, 1.0, 0.0, 0.0),
    ];
    let indices = vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    (verts, indices)
}

/// Bit set in a vertex's `tex_layer` on a "Leaves: Fast" leaf face (Perf B2).
/// The shader (`fs_main`) masks it off the layer index and, where the leaf
/// texture is cut out (alpha < 0.5), draws a darkened leaf colour instead of the
/// hole. Texture layers are < 65536 (the low 16 bits), so the bit is clear of every real layer.
pub const LEAF_FILL_FLAG: u32 = 1 << 16;

/// Bit set in a vertex's `tex_layer` on every face of an item sprite
/// (`item_model`: a framed, held or dropped torch, flower, crop, rail, ...).
/// `fs_main_cutout` masks it off the layer index (like [`LEAF_FILL_FLAG`]) and
/// discards a texel whose full-size alpha is below 0.5, so a flat item shows
/// its silhouette, not the square it is painted on. Only item-sprite vertices
/// set it, and only pipelines whose fragment entry is `fs_main_cutout` draw
/// them: the entity pipeline (held and dropped items) and, for a framed
/// sprite, the chunk's own cutout bucket ([`ChunkMeshes::cutout`]). The
/// terrain's `fs_main` never discards. (Bits 20..23 carry an avatar's block
/// light, on the avatar pipeline only: `world_light::AVATAR_BLOCK_BITS`.)
pub const CUTOUT_FLAG: u32 = 1 << 17;

/// How the chunk mesher draws a block: the one rule `emit_non_solid_blocks`
/// branches on, which the item model reads too (`item_model::block_look`), so
/// an item looks like its block. A block with a placed micro-model (a
/// per-world registry) draws its baked shell instead, whatever its class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderClass {
    /// Nothing of its own in this pass: air, and water (the water mesh).
    None,
    /// A full cube from the greedy passes: opaque, or the transparent bucket
    /// (glass, leaves).
    Cube,
    /// A shaped block's authored sub-cuboids (`block_shape::shape_of` is not
    /// `FullCube`: slabs, stairs, buttons, plates, doors, the item frame, ...).
    Shaped,
    /// Flat auto-connecting rails and cables.
    Flat,
    /// The torch's small emissive pole.
    Torch,
    /// The campfire smoke column, a small cube.
    Smoke,
    /// An instanced cross billboard: crops, flowers, saplings, tall grass and
    /// every other non-solid transparent block.
    Cross,
}

/// The [`RenderClass`] of block `id`.
pub fn render_class(id: BlockId, registry: &BlockRegistry) -> RenderClass {
    if id == AIR || id == WATER {
        RenderClass::None
    } else if crate::block_shape::shape_of(id) != crate::block_shape::BlockShape::FullCube {
        RenderClass::Shaped
    } else if id == crate::rail::TRACK || id == block::CABLE || id == block::CABLE_LIT {
        RenderClass::Flat
    } else if registry.is_solid(id) || !registry.is_transparent(id) {
        RenderClass::Cube
    } else if id == block::TORCH {
        RenderClass::Torch
    } else if id == block::CAMPFIRE_SMOKE {
        RenderClass::Smoke
    } else {
        RenderClass::Cross
    }
}

/// Dual mesh output: opaque geometry + transparent water geometry, plus the
/// chunk's instanced plants (flowers/grass/crops — drawn as cross billboards
/// in a dedicated instanced pass rather than baked into `opaque`).
pub struct ChunkMeshes {
    pub opaque: ChunkMesh,
    pub water: ChunkMesh,
    /// #131 — solid + `transparent` blocks (glass, and future see-through
    /// leaves). The opaque greedy pass skips `is_transparent` cells and the
    /// small-cube pass skips solids, so without this bucket they emit no
    /// geometry and render invisible. Drawn in the alpha-blended, depth-read-only
    /// transparent pass alongside water (back-to-front), so glass shows as glass.
    pub transparent: ChunkMesh,
    /// Framed item sprites (`item_model`: a torch, a flower, a rail, ... lying
    /// on an item frame's plate), every vertex carrying [`CUTOUT_FLAG`]. Kept
    /// out of `opaque` so the terrain's fragment shader never has to discard;
    /// the renderer draws this bucket with the entity pipeline, whose
    /// `fs_main_cutout` cuts the transparent texels (`draw_cutout_sections`).
    /// Meshed with the chunk; empty in almost every section.
    pub cutout: ChunkMesh,
    pub plants: Vec<PlantInstance>,
    /// Owner-inbox #1/2/3 — wallpaper face-overlay decal quads for this chunk.
    /// One quad (6 verts) per painted face, drawn in a dedicated alpha-blended,
    /// depth-biased pass (the crack-overlay render technique). Rebuilt only on
    /// the chunk dirty gate, like `plants`.
    pub decals: Vec<Vertex>,
    /// Owner-inbox #18 — placed micro-models in this chunk, tagged by `block_id`
    /// so the renderer can draw one instanced batch per type against that type's
    /// shared baked shell geometry. A block routes here (instead of `plants`)
    /// when it has a registered micro-model (`World::micro_registry`).
    pub micro_instances: Vec<(BlockId, MicroInstance)>,
    /// Owner-inbox #18 Phase D — the far-LOD fallback billboard for each placed
    /// micro-model: the SAME cross-billboard the block would have had without a
    /// micro-model (inset species AABB from `non_solid_shape_for` + `tex_side`
    /// sprite), so distant flowers match their pre-#18 footprint instead of a
    /// full-block cross. Drawn (via the plant pipeline) only for chunks past the
    /// LOD threshold; near chunks draw `micro_instances` (the 3D shell) instead.
    pub micro_billboards: Vec<PlantInstance>,
}

/// The 6 face directions. `pub` so the block-interaction + storage layers can
/// map a raycast `face_normal` to a stable face index (Top=0 … West=5) for the
/// wallpaper face-overlay table (owner-inbox #1/2/3). The discriminant order is
/// load-bearing: `build_chunk_meshes` iterates `[Top,Bottom,North,South,East,West]`
/// and `index()` + the save format both depend on it — do not reorder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Top,    // +Y
    Bottom, // -Y
    North,  // -Z
    South,  // +Z
    East,   // +X
    West,   // -X
}

impl Face {
    /// Map an integer face normal (e.g. `RayHit.face_normal`) to its face.
    /// Returns `None` for the zero normal or any non-unit-axis normal.
    pub fn from_normal(n: [i32; 3]) -> Option<Face> {
        match n {
            [0, 1, 0] => Some(Face::Top),
            [0, -1, 0] => Some(Face::Bottom),
            [0, 0, -1] => Some(Face::North),
            [0, 0, 1] => Some(Face::South),
            [1, 0, 0] => Some(Face::East),
            [-1, 0, 0] => Some(Face::West),
            _ => None,
        }
    }

    /// Stable 0..6 index (Top=0, Bottom=1, North=2, South=3, East=4, West=5)
    /// used as the per-face slot in `World.face_attachments` and the save format.
    pub fn index(self) -> usize {
        match self {
            Face::Top => 0,
            Face::Bottom => 1,
            Face::North => 2,
            Face::South => 3,
            Face::East => 4,
            Face::West => 5,
        }
    }

    /// Inverse of `index()` — map a 0..6 slot back to its face.
    pub fn from_index(i: usize) -> Option<Face> {
        match i {
            0 => Some(Face::Top),
            1 => Some(Face::Bottom),
            2 => Some(Face::North),
            3 => Some(Face::South),
            4 => Some(Face::East),
            5 => Some(Face::West),
            _ => None,
        }
    }

    fn normal(&self) -> [f32; 3] {
        match self {
            Face::Top => [0.0, 1.0, 0.0],
            Face::Bottom => [0.0, -1.0, 0.0],
            Face::North => [0.0, 0.0, -1.0],
            Face::South => [0.0, 0.0, 1.0],
            Face::East => [1.0, 0.0, 0.0],
            Face::West => [-1.0, 0.0, 0.0],
        }
    }

    fn offset(&self) -> (i32, i32, i32) {
        match self {
            Face::Top => (0, 1, 0),
            Face::Bottom => (0, -1, 0),
            Face::North => (0, 0, -1),
            Face::South => (0, 0, 1),
            Face::East => (1, 0, 0),
            Face::West => (-1, 0, 0),
        }
    }
}

/// Build opaque + water meshes for a single sub-chunk.
pub fn build_chunk_meshes(
    cx: i32,
    cy: i32,
    cz: i32,
    world: &World,
    registry: &BlockRegistry,
) -> ChunkMeshes {
    let empty = || ChunkMesh { vertices: vec![], indices: vec![] };
    let chunk = match world.get_chunk(cx, cy, cz) {
        Some(c) => c,
        None => return ChunkMeshes { opaque: empty(), water: empty(), transparent: empty(), cutout: empty(), plants: vec![], decals: vec![], micro_instances: vec![], micro_billboards: vec![] },
    };
    // An all-air section has no geometry of any kind (every pass below reads
    // the section's own cells; decals need a solid block in it), and
    // `Chunk::is_empty` is O(1): skip ~25k cells x 6 faces of neighbour lookups.
    if chunk.is_empty() {
        return ChunkMeshes { opaque: empty(), water: empty(), transparent: empty(), cutout: empty(), plants: vec![], decals: vec![], micro_instances: vec![], micro_billboards: vec![] };
    }

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut cutout = empty();
    let mut plants = Vec::new();
    let mut micro_instances = Vec::new();
    let mut micro_billboards = Vec::new();

    let origin_x = cx * CHUNK_SIZE as i32;
    let origin_y = cy * CHUNK_SIZE as i32;
    let origin_z = cz * CHUNK_SIZE as i32;

    let neighbours = Neighbourhood::new(cx, cy, cz, world, registry);
    let lights = registry.smooth_light().then(|| LightField::new(cx, cy, cz, chunk, world));
    for face in [Face::Top, Face::Bottom, Face::North, Face::South, Face::East, Face::West] {
        greedy_face(
            chunk,
            &neighbours,
            lights.as_ref(),
            face,
            origin_x,
            origin_y,
            origin_z,
            world,
            registry,
            &mut vertices,
            &mut indices,
        );
    }

    // Spec 30 Phase A — small-cube emit path for non-solid + transparent
    // blocks (TORCH, TALL_GRASS, CAMPFIRE_SMOKE, future flowers/lanterns).
    // The greedy mesher above skips them entirely because they're flagged
    // `transparent=true`, so without this pass they'd be invisible.
    emit_non_solid_blocks(
        chunk,
        origin_x,
        origin_y,
        origin_z,
        world,
        registry,
        &mut vertices,
        &mut indices,
        &mut cutout,
        &mut plants,
        &mut micro_instances,
        &mut micro_billboards,
    );

    let opaque = ChunkMesh { vertices, indices };
    let water = build_water_mesh(chunk, origin_x, origin_y, origin_z, world, registry);
    // #131 — solid + transparent blocks (glass, …) in their own bucket.
    let transparent = build_transparent_mesh(chunk, origin_x, origin_y, origin_z, world, registry);

    // Owner-inbox #1/2/3 — wallpaper face overlays for blocks in this chunk.
    let mut decals = Vec::new();
    emit_face_decals(origin_x, origin_y, origin_z, world, registry, &mut decals);

    ChunkMeshes { opaque, water, transparent, cutout, plants, decals, micro_instances, micro_billboards }
}

/// A ladder panel's thickness (blocks).
const LADDER_THICK: f32 = 0.12;

/// Playtest 12-01 (owner) — a ladder's thin full-height panel, against the
/// wall its meta records (`support::ladder_wall_dir`); a ladder that recorded
/// none (world-gen, from before) keeps the old panel on the north side.
pub(crate) fn ladder_box(meta: u8) -> ([f32; 3], [f32; 3]) {
    let t = LADDER_THICK;
    match crate::support::ladder_wall_dir(meta) {
        Some((-1, _, _)) => ([0.0, 0.0, 0.0], [t, 1.0, 1.0]),
        Some((1, _, _)) => ([1.0 - t, 0.0, 0.0], [1.0, 1.0, 1.0]),
        Some((_, _, 1)) => ([0.0, 0.0, 1.0 - t], [1.0, 1.0, 1.0]),
        _ => ([0.0, 0.0, 0.0], [1.0, 1.0, t]),
    }
}

/// Spec 30 Phase A — returns the per-block min/max offsets (each in
/// 0.0..=1.0 inside the block) for non-solid transparent blocks that
/// need bespoke geometry. Returns `None` for blocks that don't get
/// the small-cube treatment (AIR, water, etc.).
fn non_solid_shape_for(block_id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    match block_id {
        // Thin tall pole — narrow XZ, ~half block tall, base at y=0.
        block::TORCH => Some(([0.4, 0.0, 0.4], [0.6, 0.6, 0.6])),
        // Off-hand slice 4 — the hand lantern's footprint (far-LOD billboard and the
        // small-cube pass): the middle half of the cell, most of its height.
        block::LANTERN => Some(([0.25, 0.0, 0.25], [0.75, 0.8, 0.75])),
        // Wider but shorter — fills most of the X-Z footprint.
        block::TALL_GRASS => Some(([0.15, 0.0, 0.15], [0.85, 0.85, 0.85])),
        // Living world Tier 2 S8 — a blighted crop: stunted, half a block high
        // and narrow, so it never reads as a healthy plant of any stage.
        block::BLIGHTED_CROP => Some(([0.25, 0.0, 0.25], [0.75, 0.45, 0.75])),
        // Wild dye flowers (Spec 35). Bespoke shape so they don't fall
        // through to the catch-all default, which made them read as
        // chunky full-height cubes (playtest 2026-05-28: "the flowers
        // are too big"). Identical AABB across the three flowers — they
        // distinguish by colour/texture, not silhouette — clearly
        // narrower in XZ *and* shorter in Y than tall grass so they
        // read as individual stems.
        block::CORNFLOWER | block::FIELD_POPPY | block::BUTTERCUP =>
            Some(([0.30, 0.0, 0.30], [0.70, 0.65, 0.70])),
        // Spec 18 / 22 — smoke pillar. Near-full block with a slight
        // inset so neighbouring smoke cells don't z-fight at the seams
        // and the column reads as a hazy stack rather than a hard cube.
        block::CAMPFIRE_SMOKE => Some(([0.05, 0.0, 0.05], [0.95, 1.0, 0.95])),
        // P10 — Lava. A full-footprint fluid block, surface set slightly below
        // the top (0.9) so it reads as a pooled liquid rather than a hard cube.
        block::LAVA => Some(([0.0, 0.0, 0.0], [1.0, 0.9, 1.0])),
        // Fire (2026-07-04) — full-footprint flame, tongues reach ~0.7 high so
        // it reads as a fire on the block, not a burning cube.
        block::FIRE => Some(([0.0, 0.0, 0.0], [1.0, 0.7, 1.0])),
        // #30 — Ladder. A thin full-height panel; this is the one with no
        // recorded wall (the north side). The small-cube pass draws a placed
        // ladder against its wall by its meta (`ladder_box`, playtest 12-01).
        block::LADDER => Some(ladder_box(0)),
        // #30 — Carpet. Full XZ footprint, a thin (~1/16) decorative top layer
        // sitting at the floor; you walk on the block beneath it.
        block::CARPET => Some(([0.0, 0.0, 0.0], [1.0, 0.0625, 1.0])),
        // Default for every OTHER non-solid + transparent block — i.e. all
        // crops, flowers, fibre plants, saplings, etc. (2026-05-27 fix). The
        // caller has already filtered to non-solid + transparent + non-air/
        // water, so anything reaching here is a plant-like decoration that
        // should render as a near-full-height small cross-cube. Before this,
        // `None` skipped them → they were INVISIBLE in-game (the same class
        // of bug as the missing mob models): every crop (wheat/carrot/potato/
        // corn/papyrus), berry bush, and the new dye-flowers + fibre crops
        // were never emitted. This is the "future flowers/lanterns" hook the
        // Spec 30 small-cube path was built for.
        _ => Some(([0.12, 0.0, 0.12], [0.88, 1.0, 0.88])),
    }
}

/// Spec 22 Phase 7 — walk down from a CAMPFIRE_SMOKE cell to find the
/// source campfire (CAMPFIRE or CAMPFIRE_UNLIT) and read its
/// `raid_warning_active` flag. Returns `false` if no campfire is
/// reachable within [`crate::campfire::SMOKE_PILLAR_HEIGHT`] cells
/// below (orphan smoke after the campfire was broken — handle
/// defensively; `cleanup_campfire` normally clears these). Walk stops
/// at the first non-smoke, non-campfire cell so the lookup doesn't
/// leak into unrelated columns.
fn smoke_cell_warning_active(world: &World, wx: i32, wy: i32, wz: i32) -> bool {
    let max = crate::campfire::SMOKE_PILLAR_HEIGHT;
    for dy in 1..=max {
        let py = wy - dy;
        let b = world.get_block(wx, py, wz);
        if b == block::CAMPFIRE || b == block::CAMPFIRE_UNLIT {
            return world
                .campfire_at((wx, py, wz))
                .map(|cf| cf.raid_warning_active)
                .unwrap_or(false);
        }
        if b != block::CAMPFIRE_SMOKE {
            return false;
        }
    }
    false
}

/// Spec 22 Phase 7 — pick the texture layer for a CAMPFIRE_SMOKE cell
/// at (wx, wy, wz). Returns the warning-tinted layer when the source
/// campfire below has `raid_warning_active = true`, otherwise the
/// normal grey smoke layer.
fn campfire_smoke_tex_layer(world: &World, wx: i32, wy: i32, wz: i32) -> u32 {
    if smoke_cell_warning_active(world, wx, wy, wz) {
        block::TEX_CAMPFIRE_SMOKE_WARNING
    } else {
        block::TEX_CAMPFIRE_SMOKE
    }
}

/// Spec 30 Phase A — iterate the chunk and emit a small textured cube
/// for each TORCH / TALL_GRASS / CAMPFIRE_SMOKE / future non-solid
/// transparent block. Reads per-block light from the chunk so the
/// small cube respects the lighting BFS pass. `world` is consulted
/// for per-cell tint decisions (Spec 22 Phase 7 smoke red-shift —
/// walks down to the source campfire).
fn emit_non_solid_blocks(
    chunk: &Chunk,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    cutout: &mut ChunkMesh,
    plants: &mut Vec<PlantInstance>,
    micro_instances: &mut Vec<(BlockId, MicroInstance)>,
    micro_billboards: &mut Vec<PlantInstance>,
) {
    let cs = CHUNK_SIZE;
    for y in 0..cs {
        for z in 0..cs {
            for x in 0..cs {
                let block_id = chunk.get(x, y, z);
                if block_id == AIR || block_id == WATER {
                    continue;
                }
                // Spec 40 §5 — a render-hidden cell (blown up in the Workshop)
                // emits nothing here either, so transparent / micro-model origin
                // blocks vanish just like opaque ones do in the greedy pass.
                if world.is_render_hidden(
                    origin_x + x as i32,
                    origin_y + y as i32,
                    origin_z + z as i32,
                ) {
                    continue;
                }
                // Spec 40 Phase 4 / "Phase G" — a block (SOLID or non-solid) with a
                // registered micro-model renders its baked 3D shell (near) + a
                // billboard fallback (far). Solid blocks are skipped by the greedy
                // pass (above), so this is their only emit. A solid cell's own light
                // is 0 (solid blocks block light), so sample the brightest face
                // neighbour; non-solid cells keep their own propagated light.
                if world.micro_registry.contains(block_id) {
                    let (wx, wy, wz) = (origin_x + x as i32, origin_y + y as i32, origin_z + z as i32);
                    // Campaign N — split channels so the shader's night
                    // formula applies (emission joins BLOCK).
                    let (light_f, sky_f) =
                        split_cell_light(chunk, world, registry, block_id, (x, y, z), (wx, wy, wz));
                    let bx = wx as f32;
                    let by = wy as f32;
                    let bz = wz as f32;
                    let tex_layer = registry.tex_side(block_id); // far-LOD billboard tint only
                    // A lantern draws its standing or its hanging shell by its meta
                    // bit (`lantern::model_key`); every other block its own.
                    let model_key = if block_id == block::LANTERN {
                        crate::lantern::model_key(world.meta_at(wx, wy, wz))
                    } else {
                        block_id
                    };
                    micro_instances.push((
                        model_key,
                        MicroInstance { pos: [bx, by, bz], size: [1.0, 1.0, 1.0], tex_layer, light: light_f, sky: sky_f },
                    ));
                    // `non_solid_shape_for` is total (catch-all `_`), so the default
                    // is unreachable-by-construction — kept defensive. v1: a SOLID
                    // sculpt borrows the plant-footprint billboard for its far-LOD;
                    // a full-cube far-LOD billboard is deferred polish.
                    let (mn, mx) = non_solid_shape_for(block_id).unwrap_or(([0.1, 0.0, 0.1], [0.9, 1.0, 0.9]));
                    micro_billboards.push(PlantInstance {
                        pos: [bx + mn[0], by + mn[1], bz + mn[2]],
                        size: [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]],
                        tex_layer,
                        light: light_f,
                        sky: sky_f,
                    });
                    continue;
                }
                // F1 — a shaped block (slab/stairs/…) emits its authored
                // sub-cuboids with per-face textures. Handled BEFORE the
                // solid-skip below so it works whether solid or not. Light:
                // a solid cell's own light is 0, so sample the brightest
                // face-neighbour (same as a solid micro-model).
                // The branch is the block's render class (`render_class`, the
                // rule the item model shares).
                let class = render_class(block_id, registry);
                let shape = crate::block_shape::shape_of(block_id);
                if class == RenderClass::Shaped {
                    let (wx, wy, wz) =
                        (origin_x + x as i32, origin_y + y as i32, origin_z + z as i32);
                    // Campaign N — split channels (shared helper).
                    let (light_f, sky_f) =
                        split_cell_light(chunk, world, registry, block_id, (x, y, z), (wx, wy, wz));
                    // Connecting shapes (Wall, Pane) read a live neighbour mask;
                    // all other shapes read their stored meta byte.
                    let m = if crate::block_shape::is_connecting(shape) {
                        world.connection_mask(wx, wy, wz, shape, registry)
                    } else {
                        world.meta_at(wx, wy, wz)
                    };
                    let (obx, oby, obz) = (wx as f32, wy as f32, wz as f32);
                    let tex = shaped_tex(block_id, shape, m, registry);
                    for (index, cuboid) in
                        crate::block_shape::render_cuboids(shape, m).into_iter().enumerate()
                    {
                        let mn = [
                            obx + cuboid.min[0],
                            oby + cuboid.min[1],
                            obz + cuboid.min[2],
                        ];
                        let mx = [
                            obx + cuboid.max[0],
                            oby + cuboid.max[1],
                            obz + cuboid.max[2],
                        ];
                        let uvs = shaped_cuboid_uvs(shape, index, cuboid, mn, mx, m);
                        emit_cuboid(mn, mx, tex, &uvs, light_f, sky_f, vertices, indices);
                    }
                    // The Wind Turbine's rotor: a cut-out picture on quads in the
                    // cutout bucket, so the sky shows between the blades. Under a
                    // solid block (a roofed turbine, which turns nothing) the
                    // rotor would stand through it, so the parked rotor is drawn
                    // instead, its blades folded down inside the cell.
                    if shape == crate::block_shape::BlockShape::Turbine {
                        let facing = crate::meta::facing(m);
                        let (quads, layers) =
                            if crate::turbine_shape::rotor_shows(world.get_block(wx, wy + 1, wz), registry) {
                                (crate::turbine_shape::rotor_quads(facing), crate::turbine_shape::rotor_layers(block_id))
                            } else {
                                (crate::turbine_shape::parked_quads(facing), [crate::block::TEX_TURBINE_ROTOR_PARKED; 4])
                            };
                        emit_turbine_rotor(
                            [obx, oby, obz],
                            &quads,
                            layers,
                            light_f,
                            sky_f,
                            &mut cutout.vertices,
                            &mut cutout.indices,
                        );
                    }
                    // Wave 2c — a filled Item Frame draws its framed *block* item
                    // (non-block items show only on the read-on-look HUD) by the
                    // one item model (`item_model`): a cube item is the small cube
                    // off the plate, the whole texture on every face, like a held
                    // or dropped block; a sprite item (a torch, a flower, a rail,
                    // ...) lies flat on the plate, parallel to the wall, in the
                    // chunk's cutout bucket (`ChunkMeshes::cutout`), not here.
                    if shape == crate::block_shape::BlockShape::ItemFrame
                        && let Some(crate::item::Item::Block(fb)) = world
                            .item_frame_at((wx, wy, wz))
                            .and_then(|f| f.item.as_ref().map(|s| s.item.clone()))
                        {
                            let facing = crate::meta::facing(m);
                            match crate::item_model::block_look(fb, registry) {
                                crate::item_model::ItemLook::Sprite { layer } => emit_framed_sprite(
                                    [obx, oby, obz],
                                    facing,
                                    layer,
                                    light_f,
                                    sky_f,
                                    &mut cutout.vertices,
                                    &mut cutout.indices,
                                ),
                                // A framed lantern stays the small cube (of its glowing
                                // side layer on every face): the frame has no micro-model
                                // path. BRIDGE: draw its model on the plate, replace when
                                // item frames get a model look.
                                look @ (crate::item_model::ItemLook::Cube { .. } | crate::item_model::ItemLook::Lantern) => {
                                    let (top, side, bottom) = match look {
                                        crate::item_model::ItemLook::Cube { top, side, bottom } => (top, side, bottom),
                                        _ => {
                                            let glow = registry.tex_side(crate::block::LANTERN);
                                            (glow, glow, glow)
                                        }
                                    };
                                    let cube = crate::block_shape::item_frame_item_cube(facing);
                                    emit_cuboid(
                                        [obx + cube.min[0], oby + cube.min[1], obz + cube.min[2]],
                                        [obx + cube.max[0], oby + cube.max[1], obz + cube.max[2]],
                                        [top, side, bottom],
                                        &CubeUvs::WHOLE,
                                        light_f,
                                        sky_f,
                                        vertices,
                                        indices,
                                    );
                                }
                            }
                        }
                    continue;
                }
                // Rail freight + Electricity — auto-connecting rails and cables.
                // Shape derives live from same-family cardinal neighbours (like
                // Wall/Pane): straights, curved bends, T-junctions, crosses. Track
                // is steel rails on wooden sleepers (`emit_track`); cables stay
                // flat solid-colour wire. Carts unchanged.
                if class == RenderClass::Flat {
                    let (wx, wy, wz) =
                        (origin_x + x as i32, origin_y + y as i32, origin_z + z as i32);
                    // Both channels, so the shader's light rule shades and dims
                    // them like the floor they lie on (a merged max(block, sky)
                    // in the block channel would glow like torchlight at night).
                    let light_f = (
                        chunk.block_light_at(x, y, z) as f32 / 15.0,
                        chunk.sky_light_at(x, y, z) as f32 / 15.0,
                    );
                    let (fx, fy, fz) = (wx as f32, wy as f32, wz as f32);
                    if block_id == crate::rail::TRACK {
                        let is_track = |c: (i32, i32, i32)| world.get_block(c.0, c.1, c.2) == crate::rail::TRACK;
                        // A rail with a rail one block up-and-over ramps toward
                        // it (45° ascending / descending).
                        if let Some(dir) = crate::rail::rail_ascend_dir(is_track, (wx, wy, wz)) {
                            // The low end is capped only where no track meets it.
                            let cap_low = !is_track((wx - dir.0, wy, wz - dir.1));
                            emit_track_ramp(fx, fy, fz, dir, cap_low, light_f, vertices, indices);
                        } else {
                            let mask = crate::rail::neighbour_link_mask(world, wx, wy, wz, |b| {
                                b == crate::rail::TRACK
                            });
                            emit_track(fx, fy, fz, mask, light_f, vertices, indices);
                        }
                    } else {
                        // Cables stay flat: their vertical story is surface-mounting,
                        // not ramps.
                        let tex = if block_id == block::CABLE_LIT {
                            block::TEX_CABLE_COPPER_LIT
                        } else {
                            block::TEX_CABLE_COPPER
                        };
                        let mask = crate::rail::neighbour_link_mask(world, wx, wy, wz, |b| {
                            b == block::CABLE || b == block::CABLE_LIT
                        });
                        emit_connected_rail(fx, fy, fz, mask, &[0.0], 0.07, tex, light_f, vertices, indices);
                    }
                    continue;
                }
                // Only candidates: non-solid + transparent. Solid
                // transparent (e.g. glass) keeps the greedy path.
                if matches!(class, RenderClass::None | RenderClass::Cube) {
                    continue;
                }
                let shape = if block_id == block::LADDER {
                    Some(ladder_box(world.meta_at(origin_x + x as i32, origin_y + y as i32, origin_z + z as i32)))
                } else {
                    non_solid_shape_for(block_id)
                };
                let (min_off, max_off) = match shape {
                    Some(t) => t,
                    None => continue,
                };
                let bx = (origin_x + x as i32) as f32;
                let by = (origin_y + y as i32) as f32;
                let bz = (origin_z + z as i32) as f32;
                let mut max_off = max_off;
                if block_id == block::CORN_STAGE_3
                    && world.get_block(origin_x + x as i32, origin_y + y as i32 + 1, origin_z + z as i32) == AIR
                {
                    max_off[1] = crate::growth::RIPE_CORN_HEIGHT;
                }
                let min = [bx + min_off[0], by + min_off[1], bz + min_off[2]];
                let max = [bx + max_off[0], by + max_off[1], bz + max_off[2]];
                // Light: use the cell's own light. For emitters (torch)
                // this is the emission value; for tall grass etc. it's
                // whatever sky/block light propagated to that cell.
                // Emitters also get a min-floor so a torch's own faces
                // always show fully bright even before BFS runs.
                let bl = chunk.block_light_at(x, y, z);
                let sl = chunk.sky_light_at(x, y, z);
                let emission = registry.light_emission(block_id);
                // Campaign N — emission joins the BLOCK channel; sky rides its
                // own so the shader dims these at night.
                let light_f = (bl.max(emission) as f32) / 15.0;
                let sky_f = (sl as f32) / 15.0;
                // Spec 22 Phase 7 — smoke cells consult the source
                // campfire's raid_warning_active flag to pick the
                // red-tinted layer when a raid is incoming.
                let tex_layer = if block_id == block::CAMPFIRE_SMOKE {
                    campfire_smoke_tex_layer(
                        world,
                        origin_x + x as i32,
                        origin_y + y as i32,
                        origin_z + z as i32,
                    )
                } else {
                    registry.tex_side(block_id)
                };
                // Plants render as instanced cross billboards (collected
                // here, drawn in the renderer's dedicated plant pass); only
                // the genuinely volumetric non-solids (torch pole, smoke
                // column) keep the 6-faced small cube baked into the mesh.
                if class == RenderClass::Torch {
                    let meta = world.meta_at(origin_x + x as i32, origin_y + y as i32, origin_z + z as i32);
                    if torch_bracket::emit_wall_torch(meta, [bx, by, bz], light_f, sky_f, vertices, indices) {
                        continue;
                    }
                    // The torch is its own light: its faces carry the emissive
                    // sentinel, so `fs_main` draws its art mostly unlit, at night
                    // and before the BFS light reaches the cell. Sky still rides
                    // its own channel. Its faces show the flame and handle window.
                    emit_cuboid(
                        min,
                        max,
                        [tex_layer; 3],
                        &TORCH_UVS,
                        Vertex::EMISSIVE,
                        sky_f,
                        vertices,
                        indices,
                    );
                } else if class == RenderClass::Smoke {
                    emit_small_cube(min, max, tex_layer, light_f, sky_f, vertices, indices);
                } else {
                    plants.push(PlantInstance {
                        pos: min,
                        // Size from the raw offsets, not world-space min/max,
                        // so it's exact (no `+block_origin` rounding).
                        size: [
                            max_off[0] - min_off[0],
                            max_off[1] - min_off[1],
                            max_off[2] - min_off[2],
                        ],
                        tex_layer,
                        light: light_f,
                        sky: sky_f,
                    });
                }
            }
        }
    }
}

/// Owner-inbox #1/2/3 — emit one wallpaper decal quad per painted face whose
/// block lives in this chunk. Light is sampled from the cell ADJACENT to the
/// painted face (the room side) so the paper darkens in dim rooms instead of
/// glowing; `world.*_light_at` take world coords and resolve across chunk
/// boundaries (same idiom as `greedy_face`).
fn emit_face_decals(
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
    decals: &mut Vec<Vertex>,
) {
    // Fast path: most chunks (and whole worlds) have no painted faces, so skip
    // the map scan entirely. PERF: when overlays DO exist this still scans the
    // global overlay map once per chunk (O(total painted), filtered by chunk
    // AABB below) — fine at alpha scale (sparse + dirty-gated). If a base ever
    // carries tens of thousands of painted faces, add a chunk-keyed index of
    // painted positions (maintained in set/remove_face_attachment + restore_
    // face_overlays + World::clear) and iterate only this chunk's bucket here.
    if world.face_attachments.is_empty() {
        return;
    }
    let cs = CHUNK_SIZE as i32;
    for ((bx, by, bz), faces) in world.iter_face_attachments() {
        // Only blocks whose cell lives in THIS chunk.
        if bx < origin_x
            || bx >= origin_x + cs
            || by < origin_y
            || by >= origin_y + cs
            || bz < origin_z
            || bz >= origin_z + cs
        {
            continue;
        }
        // Defence-in-depth: don't paint a face whose block is gone. The break
        // path clears overlays on destroy, so this should not normally fire.
        if !registry.is_solid(world.get_block(bx, by, bz)) {
            continue;
        }
        for (face_idx, slot) in faces.iter().enumerate() {
            let Some(att) = slot else { continue };
            let Some(face) = Face::from_index(face_idx) else { continue };
            let (ox, oy, oz) = face.offset();
            let (ax, ay, az) = (bx + ox, by + oy, bz + oz);
            // Campaign N — two channels so wallpaper/blueprints dim at night.
            let light = world.block_light_at(ax, ay, az) as f32 / 15.0;
            let sky = world.sky_light_at(ax, ay, az) as f32 / 15.0;
            let tex_layer = match att {
                crate::world::FaceAttachment::Wallpaper(b) => registry.tex_side(*b),
                // Task C1 — render develop state via texture swap (no shader change).
                // Developed = blueprint-blue cyanotype; Latent = pale parchment.
                crate::world::FaceAttachment::Blueprint(plan) => {
                    if plan.develop_state.is_developed() {
                        crate::block::TEX_CYANOTYPE_PRINT
                    } else {
                        crate::block::TEX_BLUEPRINT_PAPER_TOP
                    }
                }
                // Laid blank cream draughting paper, pre-capture — cream top tex.
                crate::world::FaceAttachment::BlueprintBlank => {
                    crate::block::TEX_BLUEPRINT_PAPER_TOP
                }
            };
            emit_decal_quad(face, bx, by, bz, tex_layer, light, sky, decals);
        }
    }
}

/// Owner-inbox #1/2/3 — emit one wallpaper decal quad (two triangles) for the
/// given face of the block at (bx,by,bz). Per-face windings copied from
/// `build_crack_cube` (CCW, outward) so it shares the proven inflate (`e`) +
/// the renderer's negative depth bias for anti-z-fight. `light` baked per-vertex.
fn emit_decal_quad(
    face: Face,
    bx: i32,
    by: i32,
    bz: i32,
    tex_layer: u32,
    light: f32,
    sky: f32,
    decals: &mut Vec<Vertex>,
) {
    let e = 0.003_f32;
    let x0 = bx as f32 - e;
    let y0 = by as f32 - e;
    let z0 = bz as f32 - e;
    let x1 = bx as f32 + 1.0 + e;
    let y1 = by as f32 + 1.0 + e;
    let z1 = bz as f32 + 1.0 + e;
    let (corners, normal): ([[f32; 3]; 4], [f32; 3]) = match face {
        Face::Top => ([[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]], [0.0, 1.0, 0.0]),
        Face::Bottom => ([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]),
        Face::South => ([[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]], [0.0, 0.0, 1.0]),
        Face::North => ([[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]], [0.0, 0.0, -1.0]),
        Face::East => ([[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]], [1.0, 0.0, 0.0]),
        Face::West => ([[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], [-1.0, 0.0, 0.0]),
    };
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let mk = |i: usize| Vertex {
        position: corners[i],
        normal,
        tex_layer,
        uv: uvs[i],
        light,
        sky_light: sky,
    };
    decals.extend([mk(0), mk(1), mk(2), mk(0), mk(2), mk(3)]);
}

/// Campaign N — sample a cell's split `(block, sky)` light for a bake-time
/// snapshot: SOLID blocks (own cell light 0) take the brightest face-neighbour
/// per channel; non-solids take their own cell with emission folded into the
/// BLOCK channel. Shared by the micro-model and shaped-block emit paths.
fn split_cell_light(
    chunk: &Chunk,
    world: &World,
    registry: &BlockRegistry,
    block_id: BlockId,
    (x, y, z): (usize, usize, usize),
    (wx, wy, wz): (i32, i32, i32),
) -> (f32, f32) {
    let (bl, sl) = if registry.is_solid(block_id) {
        let (mut bb, mut bs) = (chunk.block_light_at(x, y, z), chunk.sky_light_at(x, y, z));
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            bb = bb.max(world.block_light_at(wx + dx, wy + dy, wz + dz));
            bs = bs.max(world.sky_light_at(wx + dx, wy + dy, wz + dz));
        }
        (bb, bs)
    } else {
        (
            chunk.block_light_at(x, y, z).max(registry.light_emission(block_id)),
            chunk.sky_light_at(x, y, z),
        )
    };
    ((bl as f32) / 15.0, (sl as f32) / 15.0)
}

/// A window of a block texture in UV space (0..1 spans the whole 16x16
/// texture). On a side face `u0`/`u1` are the u at its low and high edge (+X
/// on the Z faces, +Z on the X faces) and `v0`/`v1` the v at its top and
/// bottom edge; on the top and bottom faces u runs with +X and v with +Z.
#[derive(Clone, Copy, Debug, PartialEq)]
struct UvRect {
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
}

/// How far (in texels) an explicit texel window is pulled in from its texel
/// edges, so nearest sampling at a face's edge never bleeds into the texel
/// beside the window.
const UV_INSET_TEXELS: f32 = 0.02;

impl UvRect {
    /// The whole texture.
    const WHOLE: UvRect = UvRect { u0: 0.0, v0: 0.0, u1: 1.0, v1: 1.0 };

    /// Columns `x0..x1` by rows `y0..y1` of a 16x16 texture (half-open, as the
    /// loops in `texture_gen` draw them), inset by `UV_INSET_TEXELS`.
    const fn texels(x0: f32, y0: f32, x1: f32, y1: f32) -> UvRect {
        const SIDE: f32 = 16.0;
        UvRect {
            u0: (x0 + UV_INSET_TEXELS) / SIDE,
            v0: (y0 + UV_INSET_TEXELS) / SIDE,
            u1: (x1 - UV_INSET_TEXELS) / SIDE,
            v1: (y1 - UV_INSET_TEXELS) / SIDE,
        }
    }
}

/// The texture window each face of a cuboid shows: one for the top, one for
/// the bottom, one for both X faces and one for both Z faces.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CubeUvs {
    top: UvRect,
    bottom: UvRect,
    x_sides: UvRect,
    z_sides: UvRect,
    /// Playtest 12-01 (P3) — quarter turns of the top face's texture, counted
    /// as the bed's facing (`bed_top_turns`: North 0, East 1, South 2, West 3);
    /// 0 keeps "u with +X, v with +Z".
    top_turns: u8,
}

impl CubeUvs {
    /// The whole texture on every face (a framed block, like a held or dropped
    /// block item).
    const WHOLE: CubeUvs = CubeUvs::uniform(UvRect::WHOLE);

    /// The same window on every face.
    const fn uniform(r: UvRect) -> CubeUvs {
        CubeUvs { top: r, bottom: r, x_sides: r, z_sides: r, top_turns: 0 }
    }

    /// Each face shows the texture from its (0, 0) corner, one texture per
    /// block of extent: (0, 0)..(dx, dz) on the top and bottom, (0, 0)..(dx, dy)
    /// on the Z faces and (0, 0)..(dz, dy) on the X faces. Right for tiling
    /// material textures (slabs, stairs, walls, doors). Takes the WORLD
    /// min/max, as the small-cube path always has, so the UVs stay
    /// bit-identical at any coordinate.
    fn corner(min: [f32; 3], max: [f32; 3]) -> CubeUvs {
        let dx = max[0] - min[0];
        let dy = max[1] - min[1];
        let dz = max[2] - min[2];
        let flat = UvRect { u0: 0.0, v0: 0.0, u1: dx, v1: dz };
        CubeUvs {
            top: flat,
            bottom: flat,
            x_sides: UvRect { u0: 0.0, v0: 0.0, u1: dz, v1: dy },
            z_sides: UvRect { u0: 0.0, v0: 0.0, u1: dx, v1: dy },
            top_turns: 0,
        }
    }

    /// Each face shows the part of the texture under it when the texture is
    /// laid over the whole block (Minecraft's default): u = local x (local z
    /// on the X faces), v = local z on the top and bottom and 1 - local y on
    /// the sides, so a side's top edge samples the top of the texture. For art
    /// drawn as a whole block face (a button's pad, a plate's bevel). Takes the
    /// cuboid's BLOCK-LOCAL min/max, in 0..1.
    fn anchored(min: [f32; 3], max: [f32; 3]) -> CubeUvs {
        let flat = UvRect { u0: min[0], v0: min[2], u1: max[0], v1: max[2] };
        CubeUvs {
            top: flat,
            bottom: flat,
            x_sides: UvRect { u0: min[2], v0: 1.0 - max[1], u1: max[2], v1: 1.0 - min[1] },
            z_sides: UvRect { u0: min[0], v0: 1.0 - max[1], u1: max[0], v1: 1.0 - min[1] },
            top_turns: 0,
        }
    }
}

/// The torch shows its art, not the dark background round it
/// (`texture_gen::gen_torch`: the handle is columns 7..9 on rows 8..16, the
/// flame rows 3..8, the hot core columns 7..9 on rows 4..6). Two texels wide:
/// columns 6 and 9 are background beside the handle. Sides run from the
/// flame's tip to the handle's foot, the top shows the core, the bottom the
/// handle's foot.
const TORCH_UVS: CubeUvs = CubeUvs {
    top: UvRect::texels(7.0, 4.0, 9.0, 6.0),
    bottom: UvRect::texels(7.0, 14.0, 9.0, 16.0),
    x_sides: UvRect::texels(7.0, 3.0, 9.0, 16.0),
    z_sides: UvRect::texels(7.0, 3.0, 9.0, 16.0),
    top_turns: 0,
};

/// The lever's handle stub (box 1 of its `render_cuboids`) shows the middle
/// of the art's wooden diagonal (`texture_gen::gen_lever`: texels 7..9 by
/// 7..9 are all wood). The base keeps the corner window (grey plate).
const LEVER_HANDLE_UVS: CubeUvs = CubeUvs::uniform(UvRect::texels(7.0, 7.0, 9.0, 9.0));

/// The [top, side, bottom] layers of a shaped block's boxes. A door's two halves
/// are one block id: the upper half draws its `tex_top` (the door's top tile,
/// `block::DOOR_TILES`) on every face, the lower half its `tex_side` (the bottom
/// tile). Every other shape textures by face direction.
fn shaped_tex(id: BlockId, shape: crate::block_shape::BlockShape, m: u8, registry: &BlockRegistry) -> [u32; 3] {
    if shape == crate::block_shape::BlockShape::Door {
        let half = if crate::block_shape::door_is_top(m) { registry.tex_top(id) } else { registry.tex_side(id) };
        return [half; 3];
    }
    // The Wind Turbine's body is its steel (`tex_top`) all over; its rotor has
    // layers of its own (`turbine_shape::rotor_layers`, `emit_turbine_rotor`), and
    // its side layer is the whole turbine's picture, for items and cards.
    if shape == crate::block_shape::BlockShape::Turbine {
        return [registry.tex_top(id); 3];
    }
    [registry.tex_top(id), registry.tex_side(id), registry.tex_bottom(id)]
}

/// The texture window for box `index` of a shaped block's `render_cuboids`:
/// `local` is the box in block space, `min`/`max` the same box in world space.
fn shaped_cuboid_uvs(
    shape: crate::block_shape::BlockShape,
    index: usize,
    local: crate::block_shape::Aabb,
    min: [f32; 3],
    max: [f32; 3],
    m: u8,
) -> CubeUvs {
    use crate::block_shape::BlockShape;
    match (shape, index) {
        (BlockShape::Bed, _) => bed_uvs(m),
        // Art drawn as a whole block face: each face shows the part under it.
        (BlockShape::Button | BlockShape::PressurePlate, _) => {
            CubeUvs::anchored(local.min, local.max)
        }
        (BlockShape::Lever, 1) => LEVER_HANDLE_UVS,
        // Plain windows of the steel tile: pale mast, mid nacelle, white nose.
        (BlockShape::Turbine, i) => {
            let [x0, y0, x1, y1] = crate::turbine_shape::body_window(i);
            CubeUvs::uniform(UvRect::texels(x0, y0, x1, y1))
        }
        // Tiling material textures (slabs, stairs, walls, doors, the lever's
        // base, the item frame's plate, ...).
        _ => CubeUvs::corner(min, max),
    }
}

/// Playtest 12-01 (P3) — a bed cell's texture windows. The bed top tile (pillow
/// on rows 0..6, quilt, foot board on row 15) spans the whole two-cell bed: the
/// HEAD shows its upper half and the FOOT its lower half, both turned so the
/// tile's top edge (v = 0) lies at the head's outer end (`bed_top_turns`). The
/// sides show the whole side tile squashed to the mattress. A single bed shows
/// every tile whole, unturned: the old full-cube look.
fn bed_uvs(m: u8) -> CubeUvs {
    use crate::bed::BedPart;
    let (top, f) = match crate::bed::part(m) {
        BedPart::Single => return CubeUvs::WHOLE,
        BedPart::Head(f) => (UvRect { u0: 0.0, v0: 0.0, u1: 1.0, v1: 0.5 }, f),
        BedPart::Foot(f) => (UvRect { u0: 0.0, v0: 0.5, u1: 1.0, v1: 1.0 }, f),
    };
    CubeUvs { top, top_turns: bed_top_turns(f), ..CubeUvs::WHOLE }
}

/// The quarter turns of a bed top pointing `f` (`CubeUvs::top_turns`): North
/// needs none (v grows with +Z, away from a head on the north), East 1, South
/// 2, West 3.
fn bed_top_turns(f: crate::meta::Facing) -> u8 {
    match f {
        crate::meta::Facing::East => 1,
        crate::meta::Facing::South => 2,
        crate::meta::Facing::West => 3,
        _ => 0,
    }
}

/// Emit a 6-faced cuboid with the given world-space min/max, textured
/// `tex = [top, side, bottom]`, each face showing its window of `uvs`.
/// Winding matches `emit_quad` for consistent culling. UV orientation: top and
/// bottom u with +X, v with +Z; Z faces u with +X; X faces u with +Z; a side's
/// `v0` is its top edge. The rect's values go straight into the corners.
#[allow(clippy::too_many_arguments)]
fn emit_cuboid(
    min: [f32; 3],
    max: [f32; 3],
    tex: [u32; 3],
    uvs: &CubeUvs,
    light: f32,
    sky: f32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let [tex_top, tex_side, tex_bottom] = tex;

    let mut emit_face =
        |corners: [[f32; 3]; 4], face_uvs: [[f32; 2]; 4], normal: [f32; 3], tex_layer: u32| {
            let base = vertices.len() as u32;
            for i in 0..4 {
                vertices.push(Vertex {
                    position: corners[i],
                    normal,
                    tex_layer,
                    uv: face_uvs[i],
                    light,
                    sky_light: sky,
                });
            }
            indices.push(base);
            indices.push(base + 1);
            indices.push(base + 2);
            indices.push(base);
            indices.push(base + 2);
            indices.push(base + 3);
        };

    // Top (+Y). A turned top (a bed's) hands each corner the UV `top_turns`
    // corners further round, a proper rotation of the texture (never a mirror).
    let r = uvs.top;
    let top = [[r.u0, r.v0], [r.u0, r.v1], [r.u1, r.v1], [r.u1, r.v0]];
    let k = usize::from(uvs.top_turns % 4);
    emit_face(
        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        [top[k], top[(k + 1) % 4], top[(k + 2) % 4], top[(k + 3) % 4]],
        [0.0, 1.0, 0.0],
        tex_top,
    );
    // Bottom (-Y)
    let r = uvs.bottom;
    emit_face(
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        [[r.u0, r.v0], [r.u1, r.v0], [r.u1, r.v1], [r.u0, r.v1]],
        [0.0, -1.0, 0.0],
        tex_bottom,
    );
    // North (-Z)
    let r = uvs.z_sides;
    emit_face(
        [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
        [[r.u1, r.v1], [r.u0, r.v1], [r.u0, r.v0], [r.u1, r.v0]],
        [0.0, 0.0, -1.0],
        tex_side,
    );
    // South (+Z)
    emit_face(
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [[r.u0, r.v1], [r.u1, r.v1], [r.u1, r.v0], [r.u0, r.v0]],
        [0.0, 0.0, 1.0],
        tex_side,
    );
    // East (+X)
    let r = uvs.x_sides;
    emit_face(
        [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
        [[r.u1, r.v1], [r.u0, r.v1], [r.u0, r.v0], [r.u1, r.v0]],
        [1.0, 0.0, 0.0],
        tex_side,
    );
    // West (-X)
    emit_face(
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        [[r.u0, r.v1], [r.u1, r.v1], [r.u1, r.v0], [r.u0, r.v0]],
        [-1.0, 0.0, 0.0],
        tex_side,
    );
}

/// Emit a 6-faced small cube with the given world-space min/max, one texture
/// on every face, shown from its (0, 0) corner (`CubeUvs::corner`). Used for
/// the campfire smoke column. Winding matches `emit_quad`.
fn emit_small_cube(
    min: [f32; 3],
    max: [f32; 3],
    tex_layer: u32,
    light: f32,
    sky: f32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    emit_cuboid(
        min,
        max,
        [tex_layer; 3],
        &CubeUvs::corner(min, max),
        light,
        sky,
        vertices,
        indices,
    );
}

/// A framed sprite item (`item_model`): the sprite lies flat on the item
/// frame's plate in the cell whose min corner is `cell`, centred, parallel to
/// the wall, its front facing out (`block_shape::item_frame_sprite`). Every
/// vertex carries [`CUTOUT_FLAG`] and the frame cell's light; the caller puts
/// it in the chunk's cutout bucket. Four vertices and two triangles per face,
/// each wound to face out (counter-clockwise seen from its normal's side).
fn emit_framed_sprite(
    cell: [f32; 3],
    facing: crate::meta::Facing,
    layer: u32,
    light: f32,
    sky: f32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use glam::Vec3;
    let width = crate::item_model::FRAME_SPRITE_WIDTH;
    let place = crate::block_shape::item_frame_sprite(facing, width * crate::item_model::SPRITE_DEPTH);
    let [right, up, out] = [place.right, place.up, place.out].map(Vec3::from_array);
    let centre = Vec3::from_array(cell) + Vec3::from_array(place.centre);
    // Sprite space (x right, y up, z out of the picture) to the cell's axes;
    // a rotation (right x up = out), so the windings keep facing out.
    let to_cell = |p: Vec3| right * p.x + up * p.y + out * p.z;
    for q in crate::item_model::sprite_quads(layer, width) {
        let base = vertices.len() as u32;
        let normal = to_cell(q.normal).to_array();
        for (corner, uv) in q.corners.iter().zip(q.uvs) {
            vertices.push(Vertex {
                position: (centre + to_cell(*corner)).to_array(),
                normal,
                tex_layer: layer | CUTOUT_FLAG,
                uv,
                light,
                sky_light: sky,
            });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The Wind Turbine's rotor (`turbine_shape::rotor_quads`, or its parked rotor
/// `parked_quads`) in the cell whose min corner is `cell`: each quad's quarter of
/// `layers` cut out ([`CUTOUT_FLAG`]), lit by the turbine cell's light, for the
/// chunk's cutout bucket.
fn emit_turbine_rotor(
    cell: [f32; 3],
    quads: &[crate::turbine_shape::RotorQuad],
    layers: [u32; 4],
    light: f32,
    sky: f32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    for q in quads {
        let base = vertices.len() as u32;
        for (corner, uv) in q.corners.iter().zip(q.uvs) {
            vertices.push(Vertex {
                position: [cell[0] + corner[0], cell[1] + corner[1], cell[2] + corner[2]],
                normal: q.normal,
                tex_layer: layers[q.quarter] | CUTOUT_FLAG,
                uv,
                light,
                sky_light: sky,
            });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

// --- Cable connecting-arms geometry (v2) --------------------------------------
// Clean flat wire drawn from a centre toward each connected neighbour. All
// pieces are flat, double-sided quads at a small height (visible from any angle,
// no back-face-cull surprises). Straights/T/cross/stub are axis-aligned bars;
// corners are a curved ribbon. Colour comes from a solid texture layer. Track
// used these too until it became rails on sleepers (`emit_track`, below).
const RAIL_Y: f32 = 0.07; // height above the cell floor

/// One flat, double-sided quad from four XZ corners (world space), up normal.
/// `light` is the cell's `(block, sky)` channels, each 0..=1.
fn emit_flat_quad(
    c: [[f32; 3]; 4],
    tex_layer: u32,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let base = vertices.len() as u32;
    let uvs = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
    for i in 0..4 {
        vertices.push(Vertex {
            position: c[i],
            normal: [0.0, 1.0, 0.0],
            tex_layer,
            uv: uvs[i],
            light: light.0,
            sky_light: light.1,
        });
    }
    // front + back windings so the floor ribbon shows from above and below.
    indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
}

/// A curved wire ribbon: a fan of flat quads following an arc of radius `r`
/// (centre `cx,cz` local to the cell), half-width `hw`, sweeping `a0`→`a1` deg.
#[allow(clippy::too_many_arguments)]
fn emit_ribbon_arc(
    bx: f32, bz: f32, y: f32,
    cx: f32, cz: f32, r: f32, hw: f32,
    a0: f32, a1: f32,
    tex: u32, light: (f32, f32),
    vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>,
) {
    let steps = ARC_STEPS;
    let pt = |rr: f32, a_deg: f32| {
        let a = a_deg.to_radians();
        [bx + cx + rr * a.cos(), y, bz + cz + rr * a.sin()]
    };
    let (mut po, mut pi) = (pt(r + hw, a0), pt(r - hw, a0));
    for k in 1..=steps {
        let a = a0 + (a1 - a0) * (k as f32) / (steps as f32);
        let (co, ci) = (pt(r + hw, a), pt(r - hw, a));
        emit_flat_quad([po, co, ci, pi], tex, light, vertices, indices);
        po = co;
        pi = ci;
    }
}

/// The arcs a bend sweeps, as (centre x, centre z, from deg, to deg): the
/// centre is the shared cell corner, and the sweep lands on the straight
/// line's offsets at each edge. `None` unless `mask` is exactly two
/// perpendicular neighbours.
fn bend_arc(n: bool, s: bool, w: bool, e: bool) -> Option<(f32, f32, f32, f32)> {
    match (n, s, w, e) {
        (true, false, false, true) => Some((1.0, 0.0, 180.0, 90.0)),
        (true, false, true, false) => Some((0.0, 0.0, 0.0, 90.0)),
        (false, true, false, true) => Some((1.0, 1.0, 270.0, 180.0)),
        (false, true, true, false) => Some((0.0, 1.0, 270.0, 360.0)),
        _ => None,
    }
}

/// The two arcs a T's branch curves along into each end of its through line
/// (the same arcs as the bends). `straight_ns`: the through line runs N-S.
fn t_branch_arcs(straight_ns: bool, n: bool, e: bool) -> [(f32, f32, f32, f32); 2] {
    if straight_ns {
        if e {
            [(1.0, 0.0, 180.0, 90.0), (1.0, 1.0, 270.0, 180.0)] // E->N, E->S
        } else {
            [(0.0, 0.0, 0.0, 90.0), (0.0, 1.0, 270.0, 360.0)] // W->N, W->S
        }
    } else if n {
        [(1.0, 0.0, 180.0, 90.0), (0.0, 0.0, 0.0, 90.0)] // N->E, N->W
    } else {
        [(1.0, 1.0, 270.0, 180.0), (0.0, 1.0, 270.0, 360.0)] // S->E, S->W
    }
}

/// Emit a cable cell from its neighbour mask. `offsets` are the perpendicular
/// wire offsets from the centreline (a cable: `[0.0]`); `hw` is the wire's
/// half-width.
#[allow(clippy::too_many_arguments)]
fn emit_connected_rail(
    bx: f32, by: f32, bz: f32,
    mask: u8,
    offsets: &[f32], hw: f32,
    tex: u32, light: (f32, f32),
    vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>,
) {
    use crate::block_shape::{CONN_E, CONN_N, CONN_S, CONN_W};
    let y = by + RAIL_Y;
    let (n, s, w, e) = (
        mask & CONN_N != 0, mask & CONN_S != 0,
        mask & CONN_W != 0, mask & CONN_E != 0,
    );
    let count = [n, s, w, e].iter().filter(|b| **b).count();

    let rect = |x0: f32, z0: f32, x1: f32, z1: f32, v: &mut Vec<Vertex>, i: &mut Vec<u32>| {
        emit_flat_quad(
            [[bx + x0, y, bz + z0], [bx + x0, y, bz + z1], [bx + x1, y, bz + z1], [bx + x1, y, bz + z0]],
            tex, light, v, i,
        );
    };

    // Corner: exactly two perpendicular neighbours -> curved ribbon per wire.
    if let Some((cx, cz, a0, a1)) = bend_arc(n, s, w, e) {
        for &off in offsets {
            emit_ribbon_arc(bx, bz, y, cx, cz, 0.5 + off, hw, a0, a1, tex, light, vertices, indices);
        }
        return;
    }

    // Lone piece (0 neighbours) or a dead-end (1 neighbour): a FULL straight bar
    // along the axis, so the run ends flush at the block edge — no half-tile
    // stub. A single E/W neighbour runs east-west; otherwise (N/S or none)
    // north-south.
    if count <= 1 {
        let along_ew = e || w;
        for &off in offsets {
            let c = 0.5 + off;
            if along_ew {
                rect(0.0, c - hw, 1.0, c + hw, vertices, indices);
            } else {
                rect(c - hw, 0.0, c + hw, 1.0, vertices, indices);
            }
        }
        return;
    }

    // T-junction (3 neighbours): the present opposite pair is the straight
    // through-line; the lone perpendicular branch curves into it BOTH ways (a
    // symmetric turnout) rather than meeting it at a square stub.
    if count == 3 {
        let straight_ns = n && s;
        for &off in offsets {
            let c = 0.5 + off;
            if straight_ns {
                rect(c - hw, 0.0, c + hw, 1.0, vertices, indices);
            } else {
                rect(0.0, c - hw, 1.0, c + hw, vertices, indices);
            }
        }
        for (cx, cz, a0, a1) in t_branch_arcs(straight_ns, n, e) {
            for &off in offsets {
                emit_ribbon_arc(bx, bz, y, cx, cz, 0.5 + off, hw, a0, a1, tex, light, vertices, indices);
            }
        }
        return;
    }

    // Straight (2 opposite) or cross (4-way): a bar from centre to each
    // connected edge. (2-opposite arms meet into a full straight; 4 make a +.)
    for &off in offsets {
        let c = 0.5 + off;
        if n { rect(c - hw, 0.0, c + hw, 0.5 + hw, vertices, indices); }
        if s { rect(c - hw, 0.5 - hw, c + hw, 1.0, vertices, indices); }
        if w { rect(0.0, c - hw, 0.5 + hw, c + hw, vertices, indices); }
        if e { rect(0.5 - hw, c - hw, 1.0, c + hw, vertices, indices); }
    }
}

// --- Track: steel rails on wooden sleepers (2026-12-15) -----------------------
// Every piece is a solid bar (top and long sides, no bottom; end faces only
// where the piece ends), wound outward for the back-face-culled opaque pass.
// No bed: the ground shows between the sleepers. Spec 03 "Track meshing".
/// Each of the two rails is offset ± this from the line's centre.
const RAIL_GAP: f32 = 0.20;
/// Segments in a quarter-circle bend (each rail segment is one bar).
const ARC_STEPS: usize = 8;
/// A sleeper's height from the floor (the rails sit on it).
const SLEEPER_H: f32 = 0.06;
/// Half a sleeper's length, across the line (0.80 long).
const SLEEPER_HALF_LEN: f32 = 0.40;
/// Half a sleeper's width, along the line (0.16 wide).
const SLEEPER_HALF_W: f32 = 0.08;
/// Sleeper centres along one block of line, as fractions of its length.
const SLEEPER_AT: [f32; 3] = [1.0 / 6.0, 0.5, 5.0 / 6.0];
/// A T's branch sleeper is dropped when its centre is this close to a through
/// sleeper's.
const SLEEPER_CLEAR: f32 = 0.2;
/// A rail's height and half-width.
const TRACK_RAIL_H: f32 = 0.07;
const TRACK_RAIL_HW: f32 = 0.035;
/// Pieces that overlap another (a branch's, a bend's middle sleeper, the
/// crossing line's rails) sit this far off its height, so no two overlapping
/// tops share a plane and flicker.
const TRACK_NUDGE: f32 = 0.002;

/// Which rows of a 16-row tile a bar's faces show (as 0..1 fractions): `top`
/// on the top face (u along the bar), `side` on the sides and ends, the first
/// value at the top edge.
#[derive(Clone, Copy)]
struct BarUv {
    top: (f32, f32),
    side: (f32, f32),
}
/// `blocks/rail_steel`: rows 0-5 the rail head, rows 6-15 the web and foot.
const RAIL_UV: BarUv = BarUv { top: (0.0, 6.0 / 16.0), side: (6.0 / 16.0, 1.0) };
/// `blocks/rail_sleeper`: rows 0-9 the sleeper's top, rows 10-15 its sides.
const SLEEPER_UV: BarUv = BarUv { top: (0.0, 10.0 / 16.0), side: (10.0 / 16.0, 1.0) };

/// A bar's cross-section at one end: bottom-left, bottom-right, top-right,
/// top-left (left is `-s`). `p` is the bottom centre, `s` the unit across
/// direction in XZ, `hw` the half-width, `h` the height. `rise` lifts the right
/// side and drops the left (a section across a slope).
fn bar_section(p: [f32; 3], s: [f32; 2], hw: f32, h: f32, rise: f32) -> [[f32; 3]; 4] {
    let l = [p[0] - s[0] * hw, p[1] - rise, p[2] - s[1] * hw];
    let r = [p[0] + s[0] * hw, p[1] + rise, p[2] + s[1] * hw];
    [l, r, [r[0], r[1] + h, r[2]], [l[0], l[1] + h, l[2]]]
}

/// One face of a bar, wound so it faces away from the bar's `centre`.
fn emit_bar_face(
    c: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
    centre: glam::Vec3,
    tex: u32,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    use glam::Vec3;
    let p = c.map(Vec3::from);
    let mut n = (p[1] - p[0]).cross(p[2] - p[0]);
    let out = (p[0] + p[1] + p[2] + p[3]) * 0.25 - centre;
    let flip = n.dot(out) < 0.0;
    if flip {
        n = -n;
    }
    let normal = n.normalize_or_zero().to_array();
    let base = vertices.len() as u32;
    for i in 0..4 {
        vertices.push(Vertex { position: c[i], normal, tex_layer: tex, uv: uv[i], light: light.0, sky_light: light.1 });
    }
    if flip {
        indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
    } else {
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// A solid bar between two cross-sections (`bar_section`): the top and the two
/// long sides always, the end at `a` or `b` when `caps` says so, never the
/// bottom. `u` runs along the bar from `a` to `b`.
#[allow(clippy::too_many_arguments)]
fn emit_bar(
    a: [[f32; 3]; 4],
    b: [[f32; 3]; 4],
    u: (f32, f32),
    caps: (bool, bool),
    uv: BarUv,
    tex: u32,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let centre = a.iter().chain(b.iter()).map(|&p| glam::Vec3::from(p)).sum::<glam::Vec3>() / 8.0;
    let [abl, abr, atr, atl] = a;
    let [bbl, bbr, btr, btl] = b;
    let (t0, t1) = uv.top;
    let (s0, s1) = uv.side;
    let mut face = |c: [[f32; 3]; 4], q: [[f32; 2]; 4]| emit_bar_face(c, q, centre, tex, light, vertices, indices);
    face([atl, btl, btr, atr], [[u.0, t0], [u.1, t0], [u.1, t1], [u.0, t1]]);
    let side = [[u.0, s0], [u.1, s0], [u.1, s1], [u.0, s1]];
    face([atl, btl, bbl, abl], side);
    face([atr, btr, bbr, abr], side);
    let end = [[0.0, s0], [1.0, s0], [1.0, s1], [0.0, s1]];
    if caps.0 {
        face([atl, atr, abr, abl], end);
    }
    if caps.1 {
        face([btl, btr, bbr, bbl], end);
    }
}

/// One sleeper: centred at `c` (its bottom), long axis `along` (unit, XZ),
/// bottom `drop` below the floor height in `c`.
fn emit_sleeper(c: [f32; 3], along: [f32; 2], drop: f32, light: (f32, f32), vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let across = [-along[1], along[0]];
    let y = c[1] - drop;
    let end = |k: f32| [c[0] + along[0] * k, y, c[2] + along[1] * k];
    emit_bar(
        bar_section(end(-SLEEPER_HALF_LEN), across, SLEEPER_HALF_W, SLEEPER_H, 0.0),
        bar_section(end(SLEEPER_HALF_LEN), across, SLEEPER_HALF_W, SLEEPER_H, 0.0),
        (0.0, 1.0),
        (true, true),
        SLEEPER_UV,
        block::TEX_RAIL_SLEEPER,
        light,
        vertices,
        indices,
    );
}

/// A straight line of track across the cell: N-S when `ns`, else W-E. Rails
/// end with a face at the north/west edge when `caps.0`, the south/east edge
/// when `caps.1`; they sit `lift` above the sleepers' tops. Its three sleepers
/// only when `sleepers`.
#[allow(clippy::too_many_arguments)]
fn emit_track_line(
    bx: f32, by: f32, bz: f32,
    ns: bool,
    caps: (bool, bool),
    lift: f32,
    sleepers: bool,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>,
) {
    // `along` and `across` in XZ; a point at `t` along and `o` across.
    let (along, across) = if ns { ([0.0, 1.0], [1.0, 0.0]) } else { ([1.0, 0.0], [0.0, 1.0]) };
    let at = |t: f32, o: f32, y: f32| {
        [
            bx + 0.5 + along[0] * (t - 0.5) + across[0] * o,
            y,
            bz + 0.5 + along[1] * (t - 0.5) + across[1] * o,
        ]
    };
    let ry = by + SLEEPER_H + lift;
    for off in [-RAIL_GAP, RAIL_GAP] {
        emit_bar(
            bar_section(at(0.0, off, ry), across, TRACK_RAIL_HW, TRACK_RAIL_H, 0.0),
            bar_section(at(1.0, off, ry), across, TRACK_RAIL_HW, TRACK_RAIL_H, 0.0),
            (0.0, 1.0),
            caps,
            RAIL_UV,
            block::TEX_RAIL_STEEL,
            light,
            vertices,
            indices,
        );
    }
    if sleepers {
        for t in SLEEPER_AT {
            emit_sleeper(at(t, 0.0, by), across, 0.0, light, vertices, indices);
        }
    }
}

/// The two rails of a quarter bend round the cell corner `(cx, cz)`, sweeping
/// `a0`→`a1` degrees, `drop` below the straight rails.
#[allow(clippy::too_many_arguments)]
fn emit_track_arc_rails(
    bx: f32, by: f32, bz: f32,
    (cx, cz, a0, a1): (f32, f32, f32, f32),
    drop: f32,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>,
) {
    let y = by + SLEEPER_H - drop;
    for off in [-RAIL_GAP, RAIL_GAP] {
        let r = 0.5 + off;
        let section = |k: usize| {
            let a = (a0 + (a1 - a0) * k as f32 / ARC_STEPS as f32).to_radians();
            let radial = [a.cos(), a.sin()];
            bar_section([bx + cx + r * radial[0], y, bz + cz + r * radial[1]], radial, TRACK_RAIL_HW, TRACK_RAIL_H, 0.0)
        };
        for k in 0..ARC_STEPS {
            let u = (k as f32 / ARC_STEPS as f32, (k + 1) as f32 / ARC_STEPS as f32);
            emit_bar(section(k), section(k + 1), u, (false, false), RAIL_UV, block::TEX_RAIL_STEEL, light, vertices, indices);
        }
    }
}

/// A bend's sleepers, local to the cell: (centre x, centre z, long axis), at
/// the straight's spacing along the arc's centre line, each turned to the arc's
/// normal.
fn arc_sleepers((cx, cz, a0, a1): (f32, f32, f32, f32)) -> [([f32; 2], [f32; 2]); 3] {
    SLEEPER_AT.map(|f| {
        let a = (a0 + (a1 - a0) * f).to_radians();
        let radial = [a.cos(), a.sin()];
        ([cx + 0.5 * radial[0], cz + 0.5 * radial[1]], radial)
    })
}

/// Track (block 260) from its neighbour mask: steel rails on wooden sleepers.
/// A straight or a line end is a straight line (rails capped where the line
/// stops); a bend is an 8-segment arc per rail with three sleepers fanned along
/// it; a T keeps its through line whole and curves the branch into both ends;
/// a cross lays the N-S line's sleepers and runs the W-E rails over them.
fn emit_track(
    bx: f32, by: f32, bz: f32,
    mask: u8,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>,
) {
    use crate::block_shape::{CONN_E, CONN_N, CONN_S, CONN_W};
    let (n, s, w, e) = (mask & CONN_N != 0, mask & CONN_S != 0, mask & CONN_W != 0, mask & CONN_E != 0);
    let count = [n, s, w, e].iter().filter(|b| **b).count();
    let sleeper_at = |p: [f32; 2], along: [f32; 2], drop: f32, v: &mut Vec<Vertex>, i: &mut Vec<u32>| {
        emit_sleeper([bx + p[0], by, bz + p[1]], along, drop, light, v, i);
    };

    if let Some(arc) = bend_arc(n, s, w, e) {
        emit_track_arc_rails(bx, by, bz, arc, 0.0, light, vertices, indices);
        // Neighbouring bend sleepers overlap near the inner rail: the middle
        // one sits a nudge lower so their tops never share a plane. The edge
        // sleepers' inner ends reach a little over the cell edge, into a
        // neighbouring bend's (a loop of four): those sit two nudges lower in
        // every other cell, so the two never share a plane either.
        let checker = ((bx + bz) as i64).rem_euclid(2) as f32;
        for (k, (p, along)) in arc_sleepers(arc).into_iter().enumerate() {
            let drop = if k == 1 { TRACK_NUDGE } else { checker * 2.0 * TRACK_NUDGE };
            sleeper_at(p, along, drop, vertices, indices);
        }
        return;
    }

    match count {
        // A lone track or a line end: a straight, the rails capped where the
        // line stops. A single W/E neighbour runs W-E; otherwise N-S.
        0 | 1 => {
            let ns = !(w || e);
            let caps = if ns { (!n, !s) } else { (!w, !e) };
            emit_track_line(bx, by, bz, ns, caps, 0.0, true, light, vertices, indices);
        }
        // A T: the through line whole, the branch curving into both of its
        // ends, a nudge lower. A branch sleeper is dropped where it would sit on
        // a through sleeper; two branch sleepers that meet become one, between
        // them.
        3 => {
            let straight_ns = n && s;
            emit_track_line(bx, by, bz, straight_ns, (false, false), 0.0, true, light, vertices, indices);
            let through: Vec<[f32; 2]> = SLEEPER_AT
                .iter()
                .map(|&t| if straight_ns { [0.5, t] } else { [t, 0.5] })
                .collect();
            let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < SLEEPER_CLEAR;
            let mut branch: Vec<([f32; 2], [f32; 2])> = Vec::new();
            for arc in t_branch_arcs(straight_ns, n, e) {
                emit_track_arc_rails(bx, by, bz, arc, TRACK_NUDGE, light, vertices, indices);
                for (p, along) in arc_sleepers(arc) {
                    if through.iter().any(|&q| near(p, q)) {
                        continue;
                    }
                    if let Some(kept) = branch.iter_mut().find(|(q, _)| near(p, *q)) {
                        // Merge: the midpoint, the mean of the two long axes
                        // (taken as lines, so a reversed axis still averages).
                        let sign = if kept.1[0] * along[0] + kept.1[1] * along[1] < 0.0 { -1.0 } else { 1.0 };
                        let m = [kept.1[0] + sign * along[0], kept.1[1] + sign * along[1]];
                        let len = m[0].hypot(m[1]).max(f32::EPSILON);
                        *kept = ([(kept.0[0] + p[0]) * 0.5, (kept.0[1] + p[1]) * 0.5], [m[0] / len, m[1] / len]);
                    } else {
                        branch.push((p, along));
                    }
                }
            }
            for (p, along) in branch {
                sleeper_at(p, along, TRACK_NUDGE, vertices, indices);
            }
        }
        // A cross: the N-S line with its sleepers, the W-E rails riding over
        // them a nudge higher (a level crossing). A straight (two opposite
        // neighbours) is the same line alone.
        _ => {
            emit_track_line(bx, by, bz, n || s, (false, false), 0.0, true, light, vertices, indices);
            if count == 4 {
                emit_track_line(bx, by, bz, false, (false, false), TRACK_NUDGE, false, light, vertices, indices);
            }
        }
    }
}

/// A 45° ascending track: rails and sleepers rise from the low `-dir` edge
/// (this cell's floor) to the high `+dir` edge (one block higher), so the rails
/// meet the flat rail at the bottom and the next step's rail at the top
/// exactly. Each piece keeps its upright height on the slope (a sheared bar),
/// three sleepers tilted with it. `cap_low` ends the rails at the low edge
/// (no track there). `dir` is the up-slope direction `(dx, dz)`.
#[allow(clippy::too_many_arguments)]
fn emit_track_ramp(
    bx: f32, by: f32, bz: f32,
    dir: (i32, i32),
    cap_low: bool,
    light: (f32, f32),
    vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>,
) {
    let along = [dir.0 as f32, dir.1 as f32];
    let across = [-along[1], along[0]];
    // A point `t` up the slope (0 the low edge, 1 the high one), `o` across,
    // `y` above the slope's floor line.
    let at = |t: f32, o: f32, y: f32| {
        [
            bx + 0.5 + along[0] * (t - 0.5) + across[0] * o,
            by + t + y,
            bz + 0.5 + along[1] * (t - 0.5) + across[1] * o,
        ]
    };
    for off in [-RAIL_GAP, RAIL_GAP] {
        emit_bar(
            bar_section(at(0.0, off, SLEEPER_H), across, TRACK_RAIL_HW, TRACK_RAIL_H, 0.0),
            bar_section(at(1.0, off, SLEEPER_H), across, TRACK_RAIL_HW, TRACK_RAIL_H, 0.0),
            (0.0, 1.0),
            (cap_low, false),
            RAIL_UV,
            block::TEX_RAIL_STEEL,
            light,
            vertices,
            indices,
        );
    }
    // Sleepers run across the slope; their width climbs with it (`rise`).
    for t in SLEEPER_AT {
        let end = |k: f32| at(t, k, 0.0);
        emit_bar(
            bar_section(end(-SLEEPER_HALF_LEN), along, SLEEPER_HALF_W, SLEEPER_H, SLEEPER_HALF_W),
            bar_section(end(SLEEPER_HALF_LEN), along, SLEEPER_HALF_W, SLEEPER_H, SLEEPER_HALF_W),
            (0.0, 1.0),
            (true, true),
            SLEEPER_UV,
            block::TEX_RAIL_SLEEPER,
            light,
            vertices,
            indices,
        );
    }
}

/// Build mesh for water blocks only.
/// Emits faces where the adjacent block is AIR (not other water, not solid).
fn build_water_mesh(
    chunk: &Chunk,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
) -> ChunkMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Spec 39 A5 — greedy-merge water faces, the same way opaque blocks merge.
    // A flat 16×16 lake surface was 256 quads; merging makes it 1. Faces only
    // emit against AIR (unchanged rule) and merge across equal light.
    for face in [Face::Top, Face::Bottom, Face::North, Face::South, Face::East, Face::West] {
        greedy_water_face(
            chunk, face, origin_x, origin_y, origin_z, world, registry,
            &mut vertices, &mut indices,
        );
    }

    ChunkMesh { vertices, indices }
}

/// Greedy-merge one face direction of the water in a chunk (Spec 39 A5). Mirrors
/// [`greedy_face`] but with the water rule: a face exists only where the water
/// cell's neighbour in the face direction is AIR. The mask keys on light alone
/// (the block is always WATER), so cells merge across equal light, exactly like
/// the opaque mesher — producing identical geometry to the old per-cell version,
/// just with far fewer quads.
#[allow(clippy::too_many_arguments)]
fn greedy_water_face(
    chunk: &Chunk,
    face: Face,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let normal = face.normal();
    let (dx, dy, dz) = face.offset();
    let cs = CHUNK_SIZE;

    for layer in 0..cs {
        // mask[v][u] = Some((light, height_key)) where a water face is visible
        // (neighbour AIR). height_key is the cell's depth level (0..=7) when
        // the cell is the top of its column, or FULL_COLUMN when more water
        // sits above it (the column continues — render the full cell). Depth
        // is in the merge key, so a merged rect is height-uniform; worldgen
        // oceans are all level 0 and keep merging into single quads.
        const FULL_COLUMN: u8 = 8;
        let mut mask: [[Option<(u8, u8, u8)>; CHUNK_SIZE]; CHUNK_SIZE] =
            [[None; CHUNK_SIZE]; CHUNK_SIZE];

        for (v, row) in mask.iter_mut().enumerate() {
            for (u, cell) in row.iter_mut().enumerate() {
                let (lx, ly, lz) = face_local_to_xyz(face, layer, u, v);
                if chunk.get(lx, ly, lz) != WATER {
                    continue;
                }
                let cell_wx = origin_x + lx as i32;
                let cell_wy = origin_y + ly as i32;
                let cell_wz = origin_z + lz as i32;
                let wx = cell_wx + dx;
                let wy = cell_wy + dy;
                let wz = cell_wz + dz;
                if world.get_block(wx, wy, wz) == AIR {
                    // Spec 30 — water is transparent; light reads from the
                    // air-side cell where the face is visible.
                    let bl = world.block_light_at(wx, wy, wz);
                    let sl = world.sky_light_at(wx, wy, wz);
                    let hkey = match face {
                        Face::Bottom => FULL_COLUMN,
                        _ => {
                            if world.get_block(cell_wx, cell_wy + 1, cell_wz) == WATER {
                                FULL_COLUMN
                            } else {
                                crate::water::level_at(world, cell_wx, cell_wy, cell_wz)
                            }
                        }
                    };
                    *cell = Some((bl, sl, hkey));
                } else if world.get_block(wx, wy, wz) == WATER
                    && !matches!(face, Face::Top | Face::Bottom)
                {
                    // Step-side strips (2026-07-06, Task 16): where two
                    // surface cells of different flow level meet, the taller
                    // cell's exposed band [neighbour_surface, my_surface] was
                    // previously unmeshed (faces only emitted against AIR —
                    // the "accepted for v1" seam). Emit it per-cell — pair-
                    // specific heights defeat greedy merging, and shorelines
                    // are sparse, so this bypasses the mask/merge path and
                    // emits directly.
                    let my_full = world.get_block(cell_wx, cell_wy + 1, cell_wz) == WATER;
                    let nb_full = world.get_block(wx, wy + 1, wz) == WATER;
                    if !my_full {
                        let my_surf = crate::water::water_surface_height(crate::water::level_at(
                            world, cell_wx, cell_wy, cell_wz,
                        ));
                        let nb_surf = if nb_full {
                            1.0
                        } else {
                            crate::water::water_surface_height(crate::water::level_at(
                                world, wx, wy, wz,
                            ))
                        };
                        if my_surf > nb_surf + 0.001 {
                            let bl = world.block_light_at(wx, wy, wz);
                            let sl = world.sky_light_at(wx, wy, wz);
                            emit_side_strip(
                                face,
                                layer,
                                u,
                                v,
                                origin_x as f32,
                                origin_y as f32,
                                origin_z as f32,
                                registry.tex_side(WATER),
                                normal,
                                bl as f32 / 15.0,
                                sl as f32 / 15.0,
                                nb_surf,
                                my_surf,
                                vertices,
                                indices,
                            );
                        }
                    }
                }
            }
        }

        let mut visited = [[false; CHUNK_SIZE]; CHUNK_SIZE];

        for v in 0..cs {
            for u in 0..cs {
                if visited[v][u] || mask[v][u].is_none() {
                    continue;
                }
                let entry = mask[v][u];

                // Extend width along u, then height along v (rectangular merge).
                let mut w = 1;
                while u + w < cs && !visited[v][u + w] && mask[v][u + w] == entry {
                    w += 1;
                }
                let mut h = 1;
                'outer: while v + h < cs {
                    for du in 0..w {
                        if visited[v + h][u + du] || mask[v + h][u + du] != entry {
                            break 'outer;
                        }
                    }
                    h += 1;
                }
                for dv in 0..h {
                    for du in 0..w {
                        visited[v + dv][u + du] = true;
                    }
                }

                let tex_layer = match face {
                    Face::Top => registry.tex_top(WATER),
                    Face::Bottom => registry.tex_bottom(WATER),
                    _ => registry.tex_side(WATER),
                };
                let (bl, sl, hkey) = entry.unwrap();
                let (bl_f, sl_f) = (bl as f32 / 15.0, sl as f32 / 15.0);
                // Depth level → lowered surface; a continued column (or a
                // bottom face) renders the full cell. Where two flow cells of
                // different level touch, the taller one's exposed step-side
                // band is meshed separately (Task 16) in the mask-build loop
                // above via `emit_side_strip` — see the comment there.
                let surface_frac = if hkey == FULL_COLUMN {
                    1.0
                } else {
                    crate::water::water_surface_height(hkey)
                };
                emit_quad_frac(
                    face, layer, u, v, w, h,
                    origin_x as f32, origin_y as f32, origin_z as f32,
                    tex_layer, normal, bl_f, sl_f, surface_frac, Corners::default(), vertices, indices,
                );
            }
        }
    }
}

/// Build the solid + `transparent` block mesh for a chunk (#131): glass and any
/// other block flagged `solid: true, transparent: true`. Drawn in the alpha-
/// blended transparent pass. See [`greedy_transparent_face`] for the rule.
fn build_transparent_mesh(
    chunk: &Chunk,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
) -> ChunkMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for face in [Face::Top, Face::Bottom, Face::North, Face::South, Face::East, Face::West] {
        greedy_transparent_face(
            chunk, face, origin_x, origin_y, origin_z, world, registry,
            &mut vertices, &mut indices,
        );
    }
    ChunkMesh { vertices, indices }
}

/// Greedy-merge one face of the SOLID + `transparent` blocks in a chunk (#131).
/// Implements Spec 03 §2.2 rule 1 + rule 3 for transparent solids: a face is
/// emitted UNLESS the neighbour is (1) a fully-opaque solid [hidden behind it]
/// or (3) the SAME block type [the glass-next-to-glass merge]. So a glass cube
/// shows against air / water / a different transparent block, but not where it
/// abuts stone or more of its own kind. Shaped (panes/slabs), micro-model and
/// render-hidden cells render via their own paths and are skipped here. The mask
/// also separates planted decoration from seasonally coloured foliage.
#[allow(clippy::too_many_arguments)]
fn greedy_transparent_face(
    chunk: &Chunk,
    face: Face,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let normal = face.normal();
    let (dx, dy, dz) = face.offset();
    let cs = CHUNK_SIZE;

    for layer in 0..cs {
        let mut mask = [[None; CHUNK_SIZE]; CHUNK_SIZE];

        for (v, row) in mask.iter_mut().enumerate() {
            for (u, cell) in row.iter_mut().enumerate() {
                let (lx, ly, lz) = face_local_to_xyz(face, layer, u, v);
                let block = chunk.get(lx, ly, lz);
                let cwx = origin_x + lx as i32;
                let cwy = origin_y + ly as i32;
                let cwz = origin_z + lz as i32;
                if block == AIR
                    || !(registry.is_solid(block) && registry.renders_transparent(block))
                    || crate::block_shape::is_shaped(block)
                    || world.micro_registry.contains(block)
                    || world.is_render_hidden(cwx, cwy, cwz)
                {
                    continue;
                }
                let wx = origin_x + lx as i32 + dx;
                let wy = origin_y + ly as i32 + dy;
                let wz = origin_z + lz as i32 + dz;
                let adj = world.get_block(wx, wy, wz);
                let same_type = adj == block;
                let occludes = registry.is_solid(adj)
                    && !registry.renders_transparent(adj)
                    && !world.is_render_hidden(wx, wy, wz);
                if !same_type && !occludes {
                    let bl = world.block_light_at(wx, wy, wz);
                    let sl = world.sky_light_at(wx, wy, wz);
                    let canopy = crate::canopy::tag(block, sl, chunk, (lx, ly, lz));
                    *cell = Some((block, bl, sl, canopy));
                }
            }
        }

        let mut visited = [[false; CHUNK_SIZE]; CHUNK_SIZE];
        for v in 0..cs {
            for u in 0..cs {
                if visited[v][u] || mask[v][u].is_none() {
                    continue;
                }
                let entry = mask[v][u];
                let mut w = 1;
                while u + w < cs && !visited[v][u + w] && mask[v][u + w] == entry {
                    w += 1;
                }
                let mut h = 1;
                'outer: while v + h < cs {
                    for du in 0..w {
                        if visited[v + h][u + du] || mask[v + h][u + du] != entry {
                            break 'outer;
                        }
                    }
                    h += 1;
                }
                for dv in 0..h {
                    for du in 0..w {
                        visited[v + dv][u + du] = true;
                    }
                }
                let (block, bl, sl, canopy) = entry.unwrap();
                // A Workshop leaf design owns its colour in both detail modes.
                let paint = if crate::canopy::species(block) != 0 {
                    world.override_registry.block_face_layer(block, face.index() as u8)
                } else {
                    None
                };
                let tex_layer = paint.unwrap_or_else(|| {
                    let layer = match face {
                        Face::Top => registry.tex_top(block),
                        Face::Bottom => registry.tex_bottom(block),
                        _ => registry.tex_side(block),
                    };
                    layer | crate::canopy::layer_bits(canopy)
                });
                let (bl_f, sl_f) = (bl as f32 / 15.0, sl as f32 / 15.0);
                emit_quad(
                    face, layer, u, v, w, h,
                    origin_x as f32, origin_y as f32, origin_z as f32,
                    tex_layer, normal, bl_f, sl_f, Corners::default(), vertices, indices,
                );
            }
        }
    }
}

/// Greedy meshing for one face direction across the entire chunk.
/// `lights` is present when smooth light is on (Spec 03 §4.3).
fn greedy_face(
    chunk: &Chunk,
    neighbours: &Neighbourhood,
    lights: Option<&LightField>,
    face: Face,
    origin_x: i32,
    origin_y: i32,
    origin_z: i32,
    world: &World,
    registry: &BlockRegistry,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let normal = face.normal();
    let (dx, dy, dz) = face.offset();
    let cs = CHUNK_SIZE;

    for layer in 0..cs {
        // Preserve the two independent light channels and the full corner
        // pattern in the merge key. Only the outward layer needs a light
        // lookup across a section boundary (including the open-sky fallback).
        let at_seam = match face {
            Face::Top | Face::South | Face::East => layer + 1 == cs,
            Face::Bottom | Face::North | Face::West => layer == 0,
        };
        let mut mask = [[None; CHUNK_SIZE]; CHUNK_SIZE];
        for (v, row) in mask.iter_mut().enumerate() {
            for (u, cell) in row.iter_mut().enumerate() {
                let (lx, ly, lz) = face_local_to_xyz(face, layer, u, v);
                let Some(corners) = neighbours.face(lx, ly, lz, face) else {
                    continue;
                };
                let (x, y, z) = (lx as i32 + dx, ly as i32 + dy, lz as i32 + dz);
                let (bl, sl) = if at_seam {
                    let (wx, wy, wz) = (origin_x + x, origin_y + y, origin_z + z);
                    (world.block_light_at(wx, wy, wz), world.sky_light_at(wx, wy, wz))
                } else {
                    let (x, y, z) = (x as usize, y as usize, z as usize);
                    (chunk.block_light_at(x, y, z), chunk.sky_light_at(x, y, z))
                };
                let block = chunk.get(lx, ly, lz);
                let canopy = crate::canopy::tag(block, sl, chunk, (lx, ly, lz));
                // Only cells with the same four corner lights merge. A
                // uniform area still merges into one large quad.
                let smooth = lights.map_or(CornerLight::default(), |l| l.corners(neighbours, lx, ly, lz, face));
                // The side tile contains the furnace opening. Only the stored
                // front gets that tile, even in a row of identical furnaces.
                // Keep the casing in the merge key so a front never spans it.
                let casing = matches!(block, block::FURNACE | block::FURNACE_LIT) && dy == 0 && {
                    let meta = world.meta_at(origin_x + lx as i32, origin_y + ly as i32, origin_z + lz as i32);
                    let front = match crate::meta::facing(meta) {
                        // Earlier saves and generated furnaces have no stamp.
                        crate::meta::Facing::Down | crate::meta::Facing::Up => crate::meta::Facing::North,
                        side => side,
                    };
                    front.offset() != (dx, dy, dz)
                };
                // Even a pair of bark faces using the same tile cannot
                // merge across a change in grain direction.
                let axis = if block::is_any_log_block(block) {
                    crate::meta::LogAxis::from_meta(world.meta_at(
                        origin_x + lx as i32, origin_y + ly as i32, origin_z + lz as i32,
                    ))
                } else {
                    crate::meta::LogAxis::Y
                };
                *cell = Some((block, bl, sl, corners, smooth, canopy, casing, axis));
            }
        }

        let mut visited = [[false; CHUNK_SIZE]; CHUNK_SIZE];

        for v in 0..cs {
            for u in 0..cs {
                if visited[v][u] {
                    continue;
                }
                let entry = mask[v][u];
                let Some((block, bl, sl, corners, smooth, canopy, casing, axis)) = entry else {
                    continue;
                };

                let mut w = 1;
                while u + w < cs && !visited[v][u + w] && mask[v][u + w] == entry {
                    w += 1;
                }

                let mut h = 1;
                'outer: while v + h < cs {
                    for du in 0..w {
                        if visited[v + h][u + du] || mask[v + h][u + du] != entry {
                            break 'outer;
                        }
                    }
                    h += 1;
                }

                for dv in 0..h {
                    for du in 0..w {
                        visited[v + dv][u + du] = true;
                    }
                }

                // Get texture layer for this face direction. Spec 40 (The
                // Workshop): consult the per-asset appearance override layer
                // FIRST — a registered reskin replaces the default texture for
                // every instance of this block. Falls through to the default
                // top/bottom/side texture when unoverridden (byte-identical).
                // Workshop faces turn with the timber. Occlusion, normals
                // and light still refer to the actual world face.
                let source = logs::source_face(axis, face);
                let tex_layer = world
                    .override_registry
                    .block_face_layer(block, source.index() as u8)
                    .unwrap_or_else(|| {
                        let layer = match source {
                            Face::Top => registry.tex_top(block),
                            Face::Bottom => registry.tex_bottom(block),
                            _ if casing => registry.tex_top(block),
                            _ => registry.tex_side(block),
                        };
                        layer | crate::canopy::layer_bits(canopy)
                    });

                // "Leaves: Fast" — the leaf texture's cutout holes have no
                // transparent pass to show through, so flag the quad and the
                // shader fills them with the leaf's own (darkened) colour.
                let tex_layer = if registry.is_fast_leaf(block) {
                    tex_layer | LEAF_FILL_FLAG
                } else {
                    tex_layer
                };

                let (ox, oy, oz) = (origin_x as f32, origin_y as f32, origin_z as f32);
                if lights.is_some() {
                    emit_quad_lit(
                        face, layer, u, v, w, h, ox, oy, oz, tex_layer, normal,
                        std::array::from_fn(|i| smooth.channels(i)), 1.0, corners,
                        smooth.flip_diagonal(corners), vertices, indices,
                    );
                } else {
                    let (bl_f, sl_f) = (bl as f32 / 15.0, sl as f32 / 15.0);
                    emit_quad(
                        face, layer, u, v, w, h, ox, oy, oz,
                        tex_layer, normal, bl_f, sl_f, corners, vertices, indices,
                    );
                }
                if axis != crate::meta::LogAxis::Y {
                    let start = vertices.len() - 4;
                    logs::orient_uvs(axis, face, w, h, &mut vertices[start..]);
                }
            }
        }
    }
}

/// Map face-local coordinates (layer, u, v) to chunk-local (x, y, z).
fn face_local_to_xyz(face: Face, layer: usize, u: usize, v: usize) -> (usize, usize, usize) {
    match face {
        Face::Top | Face::Bottom => (u, layer, v),
        Face::North | Face::South => (u, v, layer),
        Face::East | Face::West => (layer, v, u),
    }
}

/// Emit a quad (two triangles) for a greedy-merged face with texture UVs.
fn emit_quad(
    face: Face,
    layer: usize,
    u: usize,
    v: usize,
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    oz: f32,
    tex_layer: u32,
    normal: [f32; 3],
    block_light: f32,
    sky_light: f32,
    shading: Corners,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    emit_quad_frac(
        face, layer, u, v, w, h, ox, oy, oz, tex_layer, normal, block_light, sky_light, 1.0, shading,
        vertices, indices,
    );
}

/// [`emit_quad`] with a vertical surface fraction (water depth levels): the
/// TOP plane sits at `layer + surface_frac` instead of `layer + 1`, and side
/// faces stop at the same reduced surface. `surface_frac == 1.0` is byte-
/// identical to the plain quad. Only the water mesher passes < 1.0; a merged
/// water rect is level-uniform (level is in the merge key), and a partial-
/// height side quad is always one cell tall (a water cell with water above it
/// keys as full-height instead).
#[allow(clippy::too_many_arguments)]
fn emit_quad_frac(
    face: Face,
    layer: usize,
    u: usize,
    v: usize,
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    oz: f32,
    tex_layer: u32,
    normal: [f32; 3],
    block_light: f32,
    sky_light: f32,
    surface_frac: f32,
    shading: Corners,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    emit_quad_lit(
        face, layer, u, v, w, h, ox, oy, oz, tex_layer, normal, [(block_light, sky_light); 4],
        surface_frac, shading, shading.flip_diagonal(), vertices, indices,
    );
}

/// [`emit_quad_frac`] with a (block, sky) light pair per vertex, in emitted
/// order, and the diagonal chosen by the caller (`flip` joins vertices 1
/// and 3). Smooth light (Spec 03 §4.3) is the only caller with unequal pairs.
fn emit_quad_lit(
    face: Face,
    layer: usize,
    u: usize,
    v: usize,
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    oz: f32,
    tex_layer: u32,
    normal: [f32; 3],
    lights: [(f32, f32); 4],
    surface_frac: f32,
    shading: Corners,
    flip: bool,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let base_idx = vertices.len() as u32;

    let offset = match face {
        Face::Top => surface_frac,
        Face::South | Face::East => 1.0,
        Face::Bottom | Face::North | Face::West => 0.0,
    };

    let (u_f, v_f, w_f, layer_f) = (u as f32, v as f32, w as f32, layer as f32 + offset);
    // Side faces rise `h` cells minus the missing sliver of the top cell.
    let h_f = match face {
        Face::Top | Face::Bottom => h as f32,
        _ => h as f32 - 1.0 + surface_frac,
    };

    let corners: [[f32; 3]; 4] = match face {
        Face::Top => [
            [ox + u_f, oy + layer_f, oz + v_f],
            [ox + u_f, oy + layer_f, oz + v_f + h_f],
            [ox + u_f + w_f, oy + layer_f, oz + v_f + h_f],
            [ox + u_f + w_f, oy + layer_f, oz + v_f],
        ],
        Face::Bottom => [
            [ox + u_f, oy + layer_f, oz + v_f],
            [ox + u_f + w_f, oy + layer_f, oz + v_f],
            [ox + u_f + w_f, oy + layer_f, oz + v_f + h_f],
            [ox + u_f, oy + layer_f, oz + v_f + h_f],
        ],
        Face::North => [
            [ox + u_f + w_f, oy + v_f, oz + layer_f],
            [ox + u_f, oy + v_f, oz + layer_f],
            [ox + u_f, oy + v_f + h_f, oz + layer_f],
            [ox + u_f + w_f, oy + v_f + h_f, oz + layer_f],
        ],
        Face::South => [
            [ox + u_f, oy + v_f, oz + layer_f],
            [ox + u_f + w_f, oy + v_f, oz + layer_f],
            [ox + u_f + w_f, oy + v_f + h_f, oz + layer_f],
            [ox + u_f, oy + v_f + h_f, oz + layer_f],
        ],
        Face::East => [
            [ox + layer_f, oy + v_f, oz + u_f + w_f],
            [ox + layer_f, oy + v_f, oz + u_f],
            [ox + layer_f, oy + v_f + h_f, oz + u_f],
            [ox + layer_f, oy + v_f + h_f, oz + u_f + w_f],
        ],
        Face::West => [
            [ox + layer_f, oy + v_f, oz + u_f],
            [ox + layer_f, oy + v_f, oz + u_f + w_f],
            [ox + layer_f, oy + v_f + h_f, oz + u_f + w_f],
            [ox + layer_f, oy + v_f + h_f, oz + u_f],
        ],
    };

    // UV corners: V=0 at top of face (high Y) for side faces,
    // simple (0,0)→(w,h) mapping for top/bottom.
    let uvs: [[f32; 2]; 4] = match face {
        Face::Top => [
            [0.0, 0.0], [0.0, h_f], [w_f, h_f], [w_f, 0.0],
        ],
        Face::Bottom => [
            [0.0, 0.0], [w_f, 0.0], [w_f, h_f], [0.0, h_f],
        ],
        Face::North | Face::East => [
            [w_f, h_f], [0.0, h_f], [0.0, 0.0], [w_f, 0.0],
        ],
        Face::South | Face::West => [
            [0.0, h_f], [w_f, h_f], [w_f, 0.0], [0.0, 0.0],
        ],
    };

    for i in 0..4 {
        vertices.push(Vertex {
            position: corners[i],
            normal,
            tex_layer: tex_layer | shading.layer_bits(i),
            uv: uvs[i],
            light: lights[i].0,
            sky_light: lights[i].1,
        });
    }

    // Preserve vertex order (and therefore the face's UV orientation).
    let [a, b, c, d] = [base_idx, base_idx + 1, base_idx + 2, base_idx + 3];
    if flip {
        indices.extend_from_slice(&[a, b, d, b, c, d]);
    } else {
        indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
}

/// Emit a 1-cell-wide vertical strip on a side face (North/South/East/West
/// only), spanning `[layer's cell + y_lo_frac, layer's cell + y_hi_frac]` in
/// world Y — a *floating* band `emit_quad_frac` can't produce, since that
/// helper always anchors the bottom of a side quad to the cell floor.
///
/// Task 16 (2026-07-06): fills the water step-side seam — where two adjacent
/// water cells have different flow levels, the taller cell's exposed vertical
/// band toward its shorter neighbour was previously left unmeshed. The corner
/// order/winding for each face is copied verbatim from `emit_quad_frac`'s
/// side-face arm, only substituting the two Y coordinates for `y_lo`/`y_hi` —
/// this keeps winding consistent with the surrounding faces so the strip
/// isn't back-face culled.
#[allow(clippy::too_many_arguments)]
fn emit_side_strip(
    face: Face,
    layer: usize,
    u: usize,
    v: usize,
    ox: f32,
    oy: f32,
    oz: f32,
    tex_layer: u32,
    normal: [f32; 3],
    block_light: f32,
    sky_light: f32,
    y_lo_frac: f32,
    y_hi_frac: f32,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let base_idx = vertices.len() as u32;

    let offset = match face {
        Face::South | Face::East => 1.0,
        Face::North | Face::West => 0.0,
        _ => unreachable!("emit_side_strip is for side faces only"),
    };

    let u_f = u as f32;
    let w_f = 1.0;
    let layer_f = layer as f32 + offset;
    let y_lo = oy + v as f32 + y_lo_frac;
    let y_hi = oy + v as f32 + y_hi_frac;
    let h_f = y_hi_frac - y_lo_frac;

    let corners: [[f32; 3]; 4] = match face {
        Face::North => [
            [ox + u_f + w_f, y_lo, oz + layer_f],
            [ox + u_f, y_lo, oz + layer_f],
            [ox + u_f, y_hi, oz + layer_f],
            [ox + u_f + w_f, y_hi, oz + layer_f],
        ],
        Face::South => [
            [ox + u_f, y_lo, oz + layer_f],
            [ox + u_f + w_f, y_lo, oz + layer_f],
            [ox + u_f + w_f, y_hi, oz + layer_f],
            [ox + u_f, y_hi, oz + layer_f],
        ],
        Face::East => [
            [ox + layer_f, y_lo, oz + u_f + w_f],
            [ox + layer_f, y_lo, oz + u_f],
            [ox + layer_f, y_hi, oz + u_f],
            [ox + layer_f, y_hi, oz + u_f + w_f],
        ],
        Face::West => [
            [ox + layer_f, y_lo, oz + u_f],
            [ox + layer_f, y_lo, oz + u_f + w_f],
            [ox + layer_f, y_hi, oz + u_f + w_f],
            [ox + layer_f, y_hi, oz + u_f],
        ],
        _ => unreachable!("emit_side_strip is for side faces only"),
    };

    let uvs: [[f32; 2]; 4] = match face {
        Face::North | Face::East => [[w_f, h_f], [0.0, h_f], [0.0, 0.0], [w_f, 0.0]],
        Face::South | Face::West => [[0.0, h_f], [w_f, h_f], [w_f, 0.0], [0.0, 0.0]],
        _ => unreachable!("emit_side_strip is for side faces only"),
    };

    for i in 0..4 {
        vertices.push(Vertex {
            position: corners[i],
            normal,
            tex_layer,
            uv: uvs[i],
            light: block_light,
            sky_light,
        });
    }

    indices.push(base_idx);
    indices.push(base_idx + 1);
    indices.push(base_idx + 2);
    indices.push(base_idx);
    indices.push(base_idx + 2);
    indices.push(base_idx + 3);
}

#[cfg(test)]
mod tests {
    /// Playtest 12-01 (owner): a ladder's panel stands against the wall it was
    /// placed on; a ladder from before (meta 0) keeps the old north panel.
    #[test]
    fn a_ladder_panel_stands_against_its_wall() {
        let north = glam::Vec3::new(0.0, 0.0, -1.0);
        let stamp = |face: [i32; 3]| crate::placement_meta::placement_meta(crate::block::LADDER, face, north).expect("stamps");
        // Clicked the east face of a wall to the west: the panel is on x 0.
        let (mn, mx) = super::ladder_box(stamp([1, 0, 0]));
        assert!(mn[0] == 0.0 && mx[0] <= 0.15 && mn[2] == 0.0 && mx[2] == 1.0, "west wall: {mn:?} {mx:?}");
        let (mn, mx) = super::ladder_box(stamp([-1, 0, 0]));
        assert!(mn[0] >= 0.85 && mx[0] == 1.0 && mn[2] == 0.0 && mx[2] == 1.0, "east wall: {mn:?} {mx:?}");
        let (mn, mx) = super::ladder_box(stamp([0, 0, 1]));
        assert!(mn[2] == 0.0 && mx[2] <= 0.15 && mn[0] == 0.0 && mx[0] == 1.0, "north wall: {mn:?} {mx:?}");
        let (mn, mx) = super::ladder_box(stamp([0, 0, -1]));
        assert!(mn[2] >= 0.85 && mx[2] == 1.0 && mn[0] == 0.0 && mx[0] == 1.0, "south wall: {mn:?} {mx:?}");
        assert_eq!(super::ladder_box(0), ([0.0, 0.0, 0.0], [1.0, 1.0, 0.12]), "a ladder from before");
        for m in [0, stamp([1, 0, 0])] {
            let (mn, mx) = super::ladder_box(m);
            assert!(mn[1] == 0.0 && mx[1] == 1.0, "full height");
        }
    }

    use super::*;
    use crate::block::{self, BlockRegistry};
    use crate::world::World;

    #[test]
    fn furnace_front_faces_the_placer_once_and_only_the_front_lights() {
        use crate::meta::Facing;
        use glam::Vec3;
        let reg = BlockRegistry::new();
        let cell = [-8, 20, 24];
        let centre = Vec3::new(-7.5, 20.5, 24.5);
        for (position, front) in [
            (centre + Vec3::NEG_X, Facing::West),
            (centre + Vec3::X, Facing::East),
            (centre + Vec3::Z, Facing::South),
            (centre + Vec3::NEG_Z, Facing::North),
            (centre + Vec3::Y * 3.0, Facing::East), // centred, looking west
        ] {
            let mut world = World::new();
            let stamp = crate::placement_meta::placement_meta_in(
                &world, &reg, block::FURNACE, cell, [0, 1, 0], Vec3::NEG_X, position,
            ).expect("a furnace always stamps its front");
            assert_eq!(stamp, front.to_bits());
            world.set_meta(cell.into(), stamp);
            let (dx, _, dz) = front.offset();
            for id in [block::FURNACE, block::FURNACE_LIT, block::FURNACE] {
                world.set_block(cell[0], cell[1], cell[2], id);
                let mesh = build_chunk_meshes(-1, 1, 1, &world, &reg).opaque;
                assert_eq!(mesh.vertices.len(), 24);
                let mut opening = 0;
                for v in mesh.vertices {
                    let expected = if v.normal == [dx as f32, 0.0, dz as f32] {
                        opening += 1;
                        reg.tex_side(id)
                    } else {
                        block::TEX_FURNACE_TOP
                    };
                    assert_eq!(v.tex_layer & 0xffff, expected, "{front:?}, normal {:?}", v.normal);
                }
                assert_eq!(opening, 4);
            }
        }
    }

    #[test]
    fn furnace_front_does_not_merge_across_a_neighbouring_casing() {
        let reg = BlockRegistry::new();
        let mut world = World::new();
        // Unmarked legacy furnace (north) beside a new south-facing one.
        for x in [5, 6] { world.set_block(x, 4, 5, block::FURNACE_LIT); }
        world.set_meta((6, 4, 5), crate::meta::Facing::South.to_bits());
        let mesh = build_chunk_meshes(0, 0, 0, &world, &reg).opaque;
        let openings: Vec<_> = mesh.vertices.iter()
            .filter(|v| v.tex_layer & 0xffff == block::TEX_FURNACE_SIDE_LIT)
            .collect();
        assert_eq!(openings.len(), 8);
        for (nz, x) in [(-1.0, 5.0), (1.0, 6.0)] {
            assert_eq!(openings.iter().filter(|v| v.normal[2] == nz && (x..=x + 1.0).contains(&v.position[0])).count(), 4);
        }
    }

    /// Playtest 12-01 (P3) — a two-cell bed is a 9/16 mattress whose top tile
    /// runs from the head's outer end (v = 0, the pillow) to the foot's (v = 1),
    /// whichever way it points; a part-less bed keeps its full cube, unturned.
    #[test]
    fn a_bed_top_runs_from_its_head_whichever_way_it_points() {
        use crate::meta::Facing;
        let reg = BlockRegistry::new();
        for f in [Facing::North, Facing::South, Facing::West, Facing::East] {
            let mut w = World::new();
            let foot = [8, 4, 8];
            let head = crate::bed::placed_head(foot, crate::bed::foot_meta(f)).unwrap();
            w.set_block(foot[0], foot[1], foot[2], block::BED);
            w.set_meta((foot[0], foot[1], foot[2]), crate::bed::foot_meta(f));
            w.set_block(head[0], head[1], head[2], block::BED);
            w.set_meta((head[0], head[1], head[2]), crate::bed::head_meta(f));
            let m = build_chunk_meshes(0, 0, 0, &w, &reg);
            let tops: Vec<_> = m.opaque.vertices.iter()
                .filter(|v| v.tex_layer == block::TEX_BED_TOP && v.normal == [0.0, 1.0, 0.0])
                .collect();
            assert_eq!(tops.len(), 8, "{f:?}: two top faces");
            let (dx, _, dz) = f.offset();
            // The head's outer end along the bed's axis, in world units.
            let end = (head[0] as f32 + 0.5 + dx as f32 * 0.5) * dx as f32 + (head[2] as f32 + 0.5 + dz as f32 * 0.5) * dz as f32;
            for v in tops {
                assert!((v.position[1] - (4.0 + crate::block_shape::BED_HEIGHT)).abs() < 1e-5, "{f:?}: a 9/16 mattress");
                let along = end - (v.position[0] * dx as f32 + v.position[2] * dz as f32);
                assert!((v.uv[1] - along / 2.0).abs() < 1e-5, "{f:?}: v {} at {:?}, {along} from the head's end", v.uv[1], v.position);
                assert!(v.uv[0] == 0.0 || v.uv[0] == 1.0, "{f:?}: the tile's width across the bed");
            }
        }
        // A bed from before (meta 0): a full cube, the whole tile, as before.
        let mut w = World::new();
        w.set_block(8, 4, 8, block::BED);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        let tops: Vec<_> = m.opaque.vertices.iter().filter(|v| v.tex_layer == block::TEX_BED_TOP).collect();
        assert_eq!(tops.len(), 4);
        for v in tops {
            assert_eq!(v.position[1], 5.0, "a full cube");
            assert_eq!([v.uv[0], v.uv[1]], [v.position[0] - 8.0, v.position[2] - 8.0], "u with +X, v with +Z: unturned");
        }
    }

    /// pt1124 — Cobbled Deepslate draws its own tile on every face (until
    /// 2026-12-15 the cobblestone layer darkened by a shader flag); cobblestone
    /// beside it draws cobblestone, and the two never merge into one quad.
    #[test]
    fn cobbled_deepslate_draws_its_own_tile() {
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(2, 2, 2, block::COBBLED_DEEPSLATE);
        w.set_block(3, 2, 2, block::COBBLESTONE);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        let count = |l: u32| m.opaque.vertices.iter().filter(|v| v.tex_layer == l).count();
        assert_eq!(
            (count(block::TEX_COBBLED_DEEPSLATE), count(block::TEX_COBBLESTONE)),
            (20, 20),
            "five faces each, the shared face hidden"
        );
        match crate::item_model::block_look(block::COBBLED_DEEPSLATE, &reg) {
            crate::item_model::ItemLook::Cube { top, side, bottom } => {
                assert!([top, side, bottom].iter().all(|&l| l == block::TEX_COBBLED_DEEPSLATE));
            }
            other => panic!("a cube item, got {other:?}"),
        }
    }

    #[test]
    fn plant_instances_carry_split_light_channels() {
        // Campaign N (2026-07-05) — plants still freeze a bake-time light
        // snapshot, but now in TWO channels, so the shader's light rule
        // (Spec 03 §4.7) dims them at night like terrain.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(3, 3, 3, block::TALL_GRASS);
        w.set_block_light_at(3, 3, 3, 12);
        w.set_sky_light_at(3, 3, 3, 15);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert_eq!(m.plants.len(), 1, "one grass = one plant instance");
        assert!((m.plants[0].light - 12.0 / 15.0).abs() < 1e-6, "block channel");
        assert!((m.plants[0].sky - 1.0).abs() < 1e-6, "sky channel");
    }

    #[test]
    fn torch_small_cube_splits_emission_from_sky() {
        // The torch pole is its own light: its BLOCK channel carries the
        // emissive sentinel (fs_main draws it mostly unlit, so the flame shows
        // its colour at night and before the BFS light reaches it), and the
        // sky contribution still rides the sky channel.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(5, 3, 5, block::TORCH);
        w.set_sky_light_at(5, 3, 5, 15);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert!(!m.opaque.vertices.is_empty(), "torch pole small cube emitted");
        for v in &m.opaque.vertices {
            assert!(v.light > 1.5, "the torch's faces carry the emissive sentinel, got {}", v.light);
            assert_eq!(v.light, Vertex::EMISSIVE, "the sentinel is Vertex::EMISSIVE");
            assert!((v.sky_light - 1.0).abs() < 1e-6, "sky rides its own channel");
        }
    }

    #[test]
    fn water_depth_level_lowers_rendered_surface() {
        // A flow cell at level 4 renders its top face at the reduced surface
        // height, not the full cell top.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(2, 2, 2, block::WATER);
        w.set_meta((2, 2, 2), crate::meta::with_aux(0, 4));
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        let max_y = m
            .water
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        let expected = 2.0 + crate::water::water_surface_height(4);
        assert!(
            (max_y - expected).abs() < 1e-5,
            "level-4 water surface at {expected}, got {max_y}"
        );
    }

    #[test]
    fn uniform_water_sheet_still_greedy_merges() {
        // Worldgen oceans are all level 0 (no meta) — the depth key must not
        // break the one-quad-per-face merge (Spec 39 A5 perf guarantee).
        let reg = BlockRegistry::new();
        let mut w = World::new();
        for x in 0..16 {
            for z in 0..16 {
                w.set_block(x, 2, z, block::WATER);
            }
        }
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        // 1 top + 1 bottom + 4 side quads = 6 quads = 24 vertices.
        assert_eq!(m.water.vertices.len(), 24, "sheet merges into 6 quads");
        // And the merged top sits at the source surface height (8/9).
        let max_y = m
            .water
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::MIN, f32::max);
        let expected = 2.0 + crate::water::water_surface_height(0);
        assert!((max_y - expected).abs() < 1e-5, "ocean surface at {expected}, got {max_y}");
    }

    #[test]
    fn submerged_water_column_renders_full_cells() {
        // A cell with water above it keys FULL_COLUMN: its exposed side face
        // spans the whole cell so the column has no horizontal slits.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(3, 2, 3, block::WATER);
        w.set_block(3, 3, 3, block::WATER); // column of two; lower is submerged
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        // The lower cell's side faces must reach y=3.0 exactly (full cell) —
        // i.e. some side vertex sits at 3.0 (the seam), and the top of the
        // whole column is the upper cell's reduced surface.
        let ys: Vec<f32> = m.water.vertices.iter().map(|v| v.position[1]).collect();
        assert!(
            ys.iter().any(|&y| (y - 3.0).abs() < 1e-5),
            "lower cell renders full height to the seam: {ys:?}"
        );
        let max_y = ys.iter().copied().fold(f32::MIN, f32::max);
        let expected = 3.0 + crate::water::water_surface_height(0);
        assert!((max_y - expected).abs() < 1e-5, "column top at {expected}, got {max_y}");
    }

    /// Vertices of the water mesh that sit on the given X boundary plane and
    /// carry the East face normal (+X) — isolates a step-side strip quad from
    /// unrelated top/bottom-face vertices that happen to share the same X.
    fn east_strip_ys(m: &ChunkMesh, boundary_x: f32) -> Vec<f32> {
        m.vertices
            .iter()
            .filter(|v| {
                (v.position[0] - boundary_x).abs() < 1e-4
                    && (v.normal[0] - 1.0).abs() < 1e-4
                    && v.normal[1].abs() < 1e-4
                    && v.normal[2].abs() < 1e-4
            })
            .map(|v| v.position[1])
            .collect()
    }

    #[test]
    fn water_step_between_levels_emits_side_strip() {
        // Task 16 — Cell A level 2 (surface ~0.667) beside cell B level 5
        // (surface ~0.333) on the +X side: A's East face toward B must now
        // emit a strip covering the exposed band [B's surface, A's surface].
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(2, 2, 2, block::WATER);
        w.set_meta((2, 2, 2), crate::meta::with_aux(0, 2));
        w.set_block(3, 2, 2, block::WATER);
        w.set_meta((3, 2, 2), crate::meta::with_aux(0, 5));
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);

        let ys = east_strip_ys(&m.water, 3.0);
        assert!(!ys.is_empty(), "expected a step-side strip quad at the A/B boundary");
        let min_y = ys.iter().copied().fold(f32::MAX, f32::min);
        let max_y = ys.iter().copied().fold(f32::MIN, f32::max);
        let expected_lo = 2.0 + crate::water::water_surface_height(5);
        let expected_hi = 2.0 + crate::water::water_surface_height(2);
        assert!((min_y - expected_lo).abs() < 0.01, "strip bottom at {expected_lo}, got {min_y}");
        assert!((max_y - expected_hi).abs() < 0.01, "strip top at {expected_hi}, got {max_y}");
    }

    #[test]
    fn water_equal_levels_emit_no_side_strip() {
        // Same two-cell setup, but both cells share level 2 — no step, so no
        // strip should appear at the boundary (vertex count is unaffected by
        // the new feature; equal-level water still merges/faces as before).
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(2, 2, 2, block::WATER);
        w.set_meta((2, 2, 2), crate::meta::with_aux(0, 2));
        w.set_block(3, 2, 2, block::WATER);
        w.set_meta((3, 2, 2), crate::meta::with_aux(0, 2));
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);

        assert!(
            east_strip_ys(&m.water, 3.0).is_empty(),
            "equal levels must not emit a step-side strip"
        );
    }

    #[test]
    fn water_neighbour_full_column_emits_no_side_strip() {
        // Cell A level 2 beside cell B, but B has water above it (FULL_COLUMN
        // — B is submerged, not the top of its column). B's effective surface
        // is the full cell height, so there is no exposed band toward A and no
        // strip should be emitted.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(2, 2, 2, block::WATER);
        w.set_meta((2, 2, 2), crate::meta::with_aux(0, 2));
        w.set_block(3, 2, 2, block::WATER);
        w.set_meta((3, 2, 2), crate::meta::with_aux(0, 5));
        w.set_block(3, 3, 2, block::WATER); // water above B -> B is FULL_COLUMN
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);

        assert!(
            east_strip_ys(&m.water, 3.0).is_empty(),
            "a full-column neighbour must not emit a step-side strip"
        );
    }

    #[test]
    fn glass_emits_into_transparent_bucket_with_rule1_and_rule3_culling() {
        // #131 — solid+transparent blocks (glass) must emit into the NEW
        // transparent bucket (never the opaque mesh), culling against opaque
        // neighbours (rule 1) and same-type neighbours (rule 3).
        let reg = BlockRegistry::new();

        // Lone glass cube in air → all 6 faces, none mergeable → 24 verts.
        let mut w = World::new();
        w.set_block(2, 2, 2, block::GLASS);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert_eq!(m.transparent.vertices.len(), 24, "lone glass emits 6 faces");
        assert!(m.opaque.vertices.is_empty(), "glass must NOT be in the opaque mesh");

        // Glass with a STONE neighbour on +X → that face hides (rule 1) → 5 faces.
        let mut w2 = World::new();
        w2.set_block(2, 2, 2, block::GLASS);
        w2.set_block(3, 2, 2, block::STONE);
        let m2 = build_chunk_meshes(0, 0, 0, &w2, &reg);
        assert_eq!(m2.transparent.vertices.len(), 20, "glass face vs opaque stone is culled");

        // Two adjacent glass → the shared faces cull (rule 3); the outer shell is
        // all that remains (fewer verts than two independent cubes = 48).
        let mut w3 = World::new();
        w3.set_block(2, 2, 2, block::GLASS);
        w3.set_block(3, 2, 2, block::GLASS);
        let m3 = build_chunk_meshes(0, 0, 0, &w3, &reg);
        assert!(
            (24..48).contains(&m3.transparent.vertices.len()),
            "glass-glass shared faces culled, outer shell kept: got {}",
            m3.transparent.vertices.len()
        );
    }

    /// Perf B2 — "Leaves: Fast": leaf faces go to the OPAQUE mesh (flagged for
    /// the shader's cutout fill), the transparent pass is empty of them, and
    /// leaf-leaf interior faces are culled like any opaque block's.
    #[test]
    fn leaves_fast_puts_leaf_faces_in_the_opaque_mesh_and_culls_interior_faces() {
        let leaf_cube = |reg: &BlockRegistry, id| {
            let mut w = World::new();
            for x in 2..5 {
                for y in 2..5 {
                    for z in 2..5 {
                        w.set_block(x, y, z, id);
                    }
                }
            }
            build_chunk_meshes(0, 0, 0, &w, reg)
        };
        let leaf_layer = |m: &ChunkMesh| -> Vec<u32> {
            m.vertices.iter().map(|v| v.tex_layer).collect()
        };

        // Default (fancy): leaves ride the transparent bucket, nothing opaque.
        let fancy = BlockRegistry::new();
        let m = leaf_cube(&fancy, block::OAK_LEAVES);
        assert!(m.opaque.vertices.is_empty(), "fancy leaves are not opaque");
        assert!(!m.transparent.vertices.is_empty());
        assert!(leaf_layer(&m.transparent).iter().all(|&l| l & LEAF_FILL_FLAG == 0));

        // Fast: the 3x3x3 cube's six exposed sides merge to six quads (24 verts),
        // all in the opaque mesh, every one flagged and on the leaf texture.
        let mut fast = BlockRegistry::new();
        fast.set_leaves_fast(true);
        let m = leaf_cube(&fast, block::OAK_LEAVES);
        assert!(m.transparent.vertices.is_empty(), "no leaf in the transparent pass");
        assert_eq!(m.opaque.vertices.len(), 24, "interior faces culled, sides merged");
        for l in leaf_layer(&m.opaque) {
            assert_ne!(l & LEAF_FILL_FLAG, 0, "flagged for the shader fill");
            assert_eq!(l & !LEAF_FILL_FLAG, block::TEX_OAK_LEAVES);
        }

        // Every species is a fast leaf; a different species next to it culls too.
        for id in [
            block::OAK_LEAVES, block::BIRCH_LEAVES, block::SPRUCE_LEAVES,
            block::JUNGLE_LEAVES, block::ACACIA_LEAVES, block::DARK_OAK_LEAVES,
            block::RUBBER_LEAVES,
        ] {
            let mut w = World::new();
            w.set_block(2, 2, 2, id);
            let m = build_chunk_meshes(0, 0, 0, &w, &fast);
            assert_eq!(m.opaque.vertices.len(), 24, "lone fast leaf {id}: six faces");
            assert!(m.transparent.vertices.is_empty());
        }
        let mut w = World::new();
        w.set_block(2, 2, 2, block::OAK_LEAVES);
        w.set_block(3, 2, 2, block::BIRCH_LEAVES);
        let m = build_chunk_meshes(0, 0, 0, &w, &fast);
        assert_eq!(m.opaque.vertices.len(), 40, "two leaves: shared faces culled (10 faces)");

        // Only leaves change: stone is untouched and not flagged, and a stone
        // face against a fast leaf is hidden (the leaf is now an occluder).
        let mut w = World::new();
        w.set_block(2, 2, 2, block::STONE);
        w.set_block(3, 2, 2, block::OAK_LEAVES);
        let m = build_chunk_meshes(0, 0, 0, &w, &fast);
        assert_eq!(m.opaque.vertices.len(), 40, "stone + leaf share one hidden face pair");
        let flagged = m.opaque.vertices.iter().filter(|v| v.tex_layer & LEAF_FILL_FLAG != 0).count();
        assert_eq!(flagged, 20, "five leaf faces flagged, the stone's five are not");
        let mut w = World::new();
        w.set_block(2, 2, 2, block::STONE);
        w.set_block(3, 2, 2, block::OAK_LEAVES);
        let fancy_m = build_chunk_meshes(0, 0, 0, &w, &fancy);
        assert_eq!(fancy_m.opaque.vertices.len(), 24, "fancy: the stone keeps its face toward a leaf");

        // Glass next to a fast leaf is culled against it (it is opaque now).
        let mut w = World::new();
        w.set_block(2, 2, 2, block::GLASS);
        w.set_block(3, 2, 2, block::OAK_LEAVES);
        let m = build_chunk_meshes(0, 0, 0, &w, &fast);
        assert_eq!(m.transparent.vertices.len(), 20);

        // Gameplay still reads the authored flag.
        assert!(fast.is_transparent(block::OAK_LEAVES), "light/camera/physics unchanged");
        assert!(fast.is_solid(block::OAK_LEAVES));
        assert!(!fast.renders_transparent(block::OAK_LEAVES));
        assert!(fast.renders_transparent(block::GLASS), "glass is not a leaf");
        assert!(fast.renders_transparent(block::AIR));
    }

    fn empty_world_with_chunk() -> (World, BlockRegistry) {
        let mut world = World::new();
        // Ensure chunk (0,0,0) is allocated so build_chunk_meshes doesn't bail.
        world.set_block(0, 0, 0, block::AIR);
        let registry = BlockRegistry::new();
        (world, registry)
    }

    fn single_voxel_micro() -> crate::micro_model::MicroModelData {
        crate::micro_model::MicroModelData {
            version: crate::micro_model::MICRO_MODEL_VERSION,
            scale: 8,
            voxels: vec![crate::micro_model::MicroVoxel {
                mx: 0, my: 0, mz: 0, block_id: block::STONE,
            }],
            author_npub: String::new(),
            derivation_chain: Vec::new(),
        }
    }

    #[test]
    fn render_hidden_block_emits_no_faces() {
        // Spec 40 §5 (2026-06-18) — a render-hidden cell (a block blown up in
        // the Workshop) meshes as if it were AIR, so its original texture can't
        // show through the inflated copy. Hiding is render-only: the block data
        // is untouched (still STONE), only the mesh omits it.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(1, 1, 1, block::STONE);
        let visible = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            !visible.opaque.vertices.is_empty(),
            "a lone stone block should emit faces when not hidden"
        );

        world.render_hidden.insert((1, 1, 1));
        let hidden = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            hidden.opaque.vertices.is_empty(),
            "a render-hidden block must emit no opaque faces"
        );
        // Data is untouched — raycast / charge / collapse / save still see it.
        assert_eq!(world.get_block(1, 1, 1), block::STONE);

        // Un-hiding restores the faces (the collapse/pin path).
        world.render_hidden.remove(&(1, 1, 1));
        let restored = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert_eq!(
            restored.opaque.vertices.len(),
            visible.opaque.vertices.len(),
            "restoring visibility re-emits exactly the original faces"
        );
    }

    #[test]
    fn registered_block_routes_to_micro_not_plants() {
        // Owner-inbox #18 — a block with a registered micro-model is collected
        // into `micro_instances` (drawn as an instanced shell), NOT into `plants`
        // (the cross-billboard). CORNFLOWER is non-solid+transparent so it reaches
        // emit_non_solid_blocks; registering an override flips its render path.
        let (mut world, registry) = empty_world_with_chunk();
        world
            .micro_registry
            .register(block::CORNFLOWER, single_voxel_micro(), &registry);
        world.set_block(1, 1, 1, block::CORNFLOWER);

        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert_eq!(meshes.micro_instances.len(), 1, "registered flower → micro path");
        assert_eq!(meshes.micro_instances[0].0, block::CORNFLOWER);
        assert!(
            meshes.plants.is_empty(),
            "a registered micro-model must NOT stay in the normal plant billboard list"
        );
        // Phase D far-LOD: the block's ORIGINAL inset billboard is emitted separately
        // (the flower's species AABB, ~0.4 wide — NOT a full-block 1.0 cross).
        assert_eq!(meshes.micro_billboards.len(), 1, "far-LOD billboard emitted");
        let bw = meshes.micro_billboards[0].size[0];
        assert!((bw - 0.4).abs() < 1e-5, "far billboard width {bw} should be the inset 0.4, not 1.0");
    }

    #[test]
    fn a_lantern_routes_to_its_standing_or_hanging_shell_by_its_meta_bit_and_lights_its_cell() {
        // Off-hand slice 4 — one block id, two registered shells: the meta bit the
        // placement stamped picks the key the instance is batched under.
        let (mut world, registry) = empty_world_with_chunk();
        crate::lantern::register_models(&mut world.micro_registry, &registry);
        world.set_block(1, 1, 1, block::LANTERN);
        world.set_meta((1, 1, 1), crate::lantern::placement_meta([0, 1, 0]));
        world.set_block(5, 5, 5, block::LANTERN);
        world.set_meta((5, 5, 5), crate::lantern::placement_meta([0, -1, 0]));
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert_eq!(meshes.micro_instances.len(), 2);
        let key_at = |p: [f32; 3]| meshes.micro_instances.iter().find(|(_, i)| i.pos == p).map(|(k, _)| *k);
        assert_eq!(key_at([1.0, 1.0, 1.0]), Some(block::LANTERN), "on top of a block: the standing shell");
        assert_eq!(key_at([5.0, 5.0, 5.0]), Some(crate::lantern::HANGING_MODEL_KEY), "under a block: the hanging shell");
        assert!(meshes.plants.is_empty(), "a lantern is a shell, not a plant billboard");
        assert_eq!(meshes.micro_billboards.len(), 2, "each has a far-LOD footprint");
        let bw = meshes.micro_billboards[0].size[0];
        assert!((bw - 0.5).abs() < 1e-5, "the lantern's footprint is the middle half: {bw}");
    }

    #[test]
    fn group_micro_instances_one_batch_per_type() {
        // CPU-side proxy for the "one instanced draw per micro-model type per
        // chunk" guarantee: the renderer makes one buffer + one draw per batch.
        let mi = |tl: u32| MicroInstance { pos: [0.0; 3], size: [1.0; 3], tex_layer: tl, light: 1.0, sky: 1.0 };
        let insts = vec![
            (131u16, mi(1)), (131, mi(1)), (132, mi(2)), (131, mi(1)), (132, mi(2)),
        ];
        let groups = group_micro_instances(&insts);
        assert_eq!(groups.len(), 2, "one batch per distinct block type");
        let mut counts: Vec<usize> = groups.iter().map(|(_, v)| v.len()).collect();
        counts.sort_unstable();
        assert_eq!(counts, vec![2, 3]);
        // a single-type chunk → exactly one batch == one draw call
        let one = group_micro_instances(&[(131, mi(1)), (131, mi(1))]);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].1.len(), 2);
        // empty → no batches
        assert!(group_micro_instances(&[]).is_empty());
    }

    #[test]
    fn block_appearance_override_retextures_solid_faces() {
        // Spec 40 (The Workshop) Phase A — a registered per-asset appearance
        // override re-textures EVERY face of that block id at the mesher seam,
        // while leaving a block id with no override byte-identical.
        use crate::override_registry::AuthoredFaces;
        let base = crate::texture_gen::texture_count();

        let (mut world, registry) = empty_world_with_chunk();
        // A lone solid block: all 6 faces border air, so all 6 are emitted.
        world.set_block(1, 1, 1, block::STONE);

        // Baseline: no override → every face uses a default stone layer, all of
        // which are below `texture_count()` (the appended-override region).
        let before = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            !before.opaque.vertices.is_empty(),
            "lone stone block should emit faces"
        );
        assert!(
            before.opaque.vertices.iter().all(|v| v.tex_layer < base),
            "unoverridden block must use stock layers (< texture_count())"
        );

        // Register a uniform reskin of STONE. Solid ⇒ all six faces dedup to one
        // appended layer at exactly `base` (= texture_count()).
        world.override_registry.add_block_design(
            block::STONE,
            crate::override_registry::NamedDesign {
                id: 0,
                name: "test".into(),
                faces: Some(AuthoredFaces::solid([200, 40, 40, 255])),
                micro_model: None,
                author_npub: String::new(),
                derivation_chain: vec![],
            },
            base,
        );
        assert_eq!(world.override_registry.appended_len(), 1);

        let after = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            after.opaque.vertices.iter().all(|v| v.tex_layer == base),
            "every stone face must now emit the override layer ({base})"
        );

        // A DIFFERENT block id stays on its stock layers — overrides are per-asset.
        world.set_block(2, 1, 1, block::DIRT);
        let mixed = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            mixed.opaque.vertices.iter().any(|v| v.tex_layer < base),
            "the unoverridden dirt block must still use a stock layer"
        );
        assert!(
            mixed.opaque.vertices.iter().any(|v| v.tex_layer == base),
            "the overridden stone block must still use the override layer"
        );
    }

    #[test]
    fn unregistered_flower_routes_to_plants() {
        // With no registered override, the flower keeps its existing cross-billboard
        // path — micro-models are strictly opt-in per block id.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(1, 1, 1, block::CORNFLOWER);

        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(meshes.micro_instances.is_empty(), "no override registered");
        assert_eq!(meshes.plants.len(), 1, "unregistered flower stays a billboard");
    }

    #[test]
    fn bundled_models_leave_the_wild_flowers_as_billboards() {
        // The built-in micro-models are one-offs (the lantern): a placed wild
        // flower stays an ordinary swaying cross billboard after world init.
        let (mut world, registry) = empty_world_with_chunk();
        world.load_bundled_micro_models(&registry);
        world.set_block(1, 1, 1, block::CORNFLOWER);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(meshes.micro_instances.is_empty(), "no flower model");
        assert_eq!(meshes.plants.len(), 1, "the flower is a plant billboard");
    }

    #[test]
    fn solid_block_with_micro_model_routes_to_micro_path() {
        // Spec 40 Phase 4 / "Phase G" — a SOLID block with a registered
        // micro-model is skipped by the greedy pass and emitted through the
        // micro-instance path (near shell + far billboard), exactly like the
        // non-solid flowers above. Without this hook a Workshop sculpt of stone
        // (the common target) had NO visual effect.
        use crate::micro_model::{MicroModelData, MicroVoxel, MICRO_MODEL_VERSION, MICRO_SCALE_8};
        let (mut world, reg) = empty_world_with_chunk();
        // Two solid STONE blocks side by side in chunk (0,0,0). With an override
        // registered, both should leave the greedy pass empty.
        world.set_block(0, 0, 0, block::STONE);
        world.set_block(1, 0, 0, block::STONE);
        let model = MicroModelData {
            version: MICRO_MODEL_VERSION,
            scale: MICRO_SCALE_8,
            voxels: vec![MicroVoxel { mx: 0, my: 0, mz: 0, block_id: block::WALLPAPER_RED }],
            author_npub: String::new(),
            derivation_chain: Vec::new(),
        };
        world.micro_registry.register(block::STONE, model, &reg);

        let meshes = build_chunk_meshes(0, 0, 0, &world, &reg);
        assert_eq!(meshes.micro_instances.len(), 2, "both solid stone → micro instances");
        assert!(meshes.micro_instances.iter().all(|(b, _)| *b == block::STONE));
        assert!(meshes.opaque.vertices.is_empty(), "registered solid block is not greedy-meshed");
        assert_eq!(meshes.micro_billboards.len(), 2, "far-LOD fallback present");
    }

    #[test]
    fn face_from_normal_and_index_round_trip() {
        // Owner-inbox #1/2/3 — each unit face normal maps to its Face, and
        // index() is the stable 0..6 slot the overlay table + save format use.
        let cases = [
            ([0, 1, 0], Face::Top, 0usize),
            ([0, -1, 0], Face::Bottom, 1),
            ([0, 0, -1], Face::North, 2),
            ([0, 0, 1], Face::South, 3),
            ([1, 0, 0], Face::East, 4),
            ([-1, 0, 0], Face::West, 5),
        ];
        for (normal, face, idx) in cases {
            assert_eq!(Face::from_normal(normal), Some(face), "normal {normal:?}");
            assert_eq!(face.index(), idx, "index of {face:?}");
            assert_eq!(Face::from_index(idx), Some(face), "from_index {idx}");
        }
        // Zero / non-unit normals have no face.
        assert!(Face::from_normal([0, 0, 0]).is_none());
        assert!(Face::from_normal([1, 1, 0]).is_none());
        assert!(Face::from_normal([2, 0, 0]).is_none());
        assert!(Face::from_index(6).is_none());
    }

    #[test]
    fn painted_face_emits_one_decal_quad() {
        // Owner-inbox #1/2/3 — a painted face produces exactly one decal quad
        // (6 verts) carrying the wallpaper texture layer + the face normal; an
        // unpainted chunk produces none.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(2, 2, 2, block::STONE);
        world.set_face_attachment(
            (2, 2, 2),
            Face::Top.index(),
            crate::world::FaceAttachment::Wallpaper(block::WALLPAPER_RED),
        );
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert_eq!(meshes.decals.len(), 6, "one painted face = one quad = 6 verts");
        let want_layer = registry.tex_side(block::WALLPAPER_RED);
        for v in &meshes.decals {
            assert_eq!(v.tex_layer, want_layer, "decal samples the wallpaper layer");
            assert_eq!(v.normal, [0.0, 1.0, 0.0], "Top face normal");
        }

        let (world2, registry2) = empty_world_with_chunk();
        assert!(
            build_chunk_meshes(0, 0, 0, &world2, &registry2).decals.is_empty(),
            "no overlays => no decals"
        );
    }

    #[test]
    fn torch_in_otherwise_empty_chunk_emits_geometry() {
        // Spec 30 Phase A — torches are flagged transparent + non-solid;
        // the greedy mesher skipped them, leaving placed torches invisible.
        // After this fix a chunk containing a TORCH produces non-empty
        // geometry via the small-cube non-greedy emit path.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(5, 5, 5, block::TORCH);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            !meshes.opaque.vertices.is_empty(),
            "TORCH at (5,5,5) should produce mesh geometry, got 0 vertices",
        );
    }

    #[test]
    fn water_surface_greedy_merges_into_few_quads() {
        // Spec 39 A5 — a full 16×16 water layer with air above used to emit one
        // quad per face (256 top quads = 1024 verts). Greedy merging collapses
        // the flat surface to a handful of quads.
        let (mut world, registry) = empty_world_with_chunk();
        for x in 0..16 {
            for z in 0..16 {
                world.set_block(x, 0, z, block::WATER);
            }
        }
        let m = build_chunk_meshes(0, 0, 0, &world, &registry);
        let verts = m.water.vertices.len();
        assert!(verts > 0, "water layer should emit geometry");
        // Per-cell would be ≥ 1024 verts for the top face alone; greedy gives the
        // top + bottom + 4 edge strips ≈ 6 quads = 24 verts. Well under 256.
        assert!(
            verts < 256,
            "greedy water merge should be far below the per-cell count, got {verts}",
        );
    }

    #[test]
    fn tall_grass_in_otherwise_empty_chunk_emits_geometry() {
        // Spec 30 Phase A — TALL_GRASS (transparent + non-solid) must render.
        // Since 2026-05-30 it renders as an instanced plant rather than baked
        // chunk geometry, so it shows up in `plants`, not `opaque`.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(3, 4, 7, block::TALL_GRASS);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert_eq!(
            meshes.plants.len(),
            1,
            "TALL_GRASS at (3,4,7) should produce one plant instance",
        );
    }

    #[test]
    fn plants_are_instanced_not_baked() {
        // 2026-05-30 lag fix ("too many flowers = lots of lag"): plant blocks
        // become 32-byte instances drawn against a shared unit cross, instead
        // of baking 8 verts each into the chunk mesh. The instance carries the
        // block's world-min corner, its AABB size, texture layer and light.
        // Volumetric non-solids (torch, smoke) stay baked cubes.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(5, 6, 5, block::TALL_GRASS);
        let m = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(m.opaque.vertices.is_empty(), "plant must not bake into opaque mesh");
        assert_eq!(m.plants.len(), 1, "one plant instance expected");
        let p = m.plants[0];
        let (min, max) = non_solid_shape_for(block::TALL_GRASS).unwrap();
        assert_eq!(p.pos, [5.0 + min[0], 6.0 + min[1], 5.0 + min[2]], "instance world-min corner");
        assert_eq!(
            p.size,
            [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
            "instance size = AABB extent",
        );

        let (mut world2, registry2) = empty_world_with_chunk();
        world2.set_block(5, 5, 5, block::TORCH);
        let mt = build_chunk_meshes(0, 0, 0, &world2, &registry2);
        assert_eq!(mt.opaque.vertices.len(), 24, "torch stays a 6-faced baked cube");
        assert!(mt.plants.is_empty(), "torch is not a plant instance");
    }

    #[test]
    fn connected_cable_geometry_scales_with_connections() {
        // Cables keep the flat wire: a straight (N+S) is two double-sided arm
        // quads, a bend eight ribbon quads, a cross four arms, a T the through
        // bar plus two branch ribbons. Pinned so the track's new look never
        // changes a cable.
        use crate::block_shape::{CONN_E, CONN_N, CONN_S, CONN_W};
        let count = |mask: u8, offsets: &[f32]| {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            super::emit_connected_rail(0.0, 0.0, 0.0, mask, offsets, 0.07, 0, (0.0, 1.0), &mut v, &mut i);
            assert_eq!(i.len(), v.len() * 3, "every wire quad is double-sided");
            assert!(v.iter().all(|p| p.position[1] == super::RAIL_Y && p.normal == [0.0, 1.0, 0.0]), "flat at RAIL_Y");
            v.len()
        };
        let wire = &[0.0];
        assert_eq!(count(CONN_N | CONN_S, wire), 2 * 4, "straight: two arms");
        assert_eq!(count(CONN_N | CONN_E, wire), 8 * 4, "bend: an 8-quad ribbon");
        assert_eq!(count(CONN_N | CONN_S | CONN_E | CONN_W, wire), 4 * 4, "cross: four arms");
        assert_eq!(count(CONN_N | CONN_S | CONN_E, wire), (1 + 2 * 8) * 4, "T: through bar + two ribbons");
        assert_eq!(count(0, wire), 4, "lone: one full bar");
        assert_eq!(count(CONN_E, wire), 4, "end: one full bar");
        // Two offsets draw two wires.
        assert_eq!(count(CONN_N | CONN_S, &[-0.2, 0.2]), 2 * count(CONN_N | CONN_S, wire));
    }

    /// The opaque triangles track emits for one cell of `mask`.
    fn track_tris(mask: u8) -> (Vec<super::Vertex>, Vec<u32>) {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        super::emit_track(0.0, 0.0, 0.0, mask, (0.0, 1.0), &mut v, &mut i);
        (v, i)
    }

    #[test]
    fn track_is_rails_on_sleepers_with_no_bed() {
        use crate::block_shape::{CONN_N, CONN_S};
        let (v, i) = track_tris(CONN_N | CONN_S);
        // 3 sleepers x (top + 4 sides) + 2 rails x (top + 2 long sides), single-sided.
        assert_eq!(i.len() / 3, (3 * 5 + 2 * 3) * 2, "a straight: 42 triangles");
        assert_eq!(v.len(), (3 * 5 + 2 * 3) * 4);
        let layers: std::collections::BTreeSet<u32> = v.iter().map(|p| p.tex_layer).collect();
        assert_eq!(layers, std::collections::BTreeSet::from([block::TEX_RAIL_SLEEPER, block::TEX_RAIL_STEEL]), "no bed layer");
        let ys = |layer: u32| {
            let it = v.iter().filter(|p| p.tex_layer == layer).map(|p| p.position[1]);
            (it.clone().fold(f32::MAX, f32::min), it.fold(f32::MIN, f32::max))
        };
        let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
        let (lo, hi) = ys(block::TEX_RAIL_SLEEPER);
        assert!(close(lo, 0.0) && close(hi, super::SLEEPER_H), "sleepers stand 0.06 from the floor: {lo}..{hi}");
        let (lo, hi) = ys(block::TEX_RAIL_STEEL);
        assert!(close(lo, 0.06) && close(hi, 0.13), "rails sit on the sleepers, 0.07 high: {lo}..{hi}");
        // Rails 0.07 wide at x = 0.5 ± 0.2; sleepers 0.8 long across, 0.16 wide along.
        let xs: Vec<f32> = v.iter().filter(|p| p.tex_layer == block::TEX_RAIL_STEEL).map(|p| p.position[0]).collect();
        for want in [0.265, 0.335, 0.665, 0.735] {
            assert!(xs.iter().any(|&x| close(x, want)), "a rail edge at x = {want}");
        }
        assert!(xs.iter().all(|&x| [0.265, 0.335, 0.665, 0.735].iter().any(|&w| close(x, w))));
        let sl: Vec<[f32; 3]> = v.iter().filter(|p| p.tex_layer == block::TEX_RAIL_SLEEPER).map(|p| p.position).collect();
        assert!(sl.iter().all(|p| close(p[0], 0.1) || close(p[0], 0.9)), "sleepers run x 0.1..0.9");
        for c in super::SLEEPER_AT {
            assert!(sl.iter().any(|p| close(p[2], c - 0.08)) && sl.iter().any(|p| close(p[2], c + 0.08)), "a sleeper at z = {c}");
        }
    }

    #[test]
    fn track_faces_point_outward_for_the_culled_pass() {
        // The opaque pass culls back faces: every triangle's winding must agree
        // with its normal, and no face points down (no bottoms).
        let check = |v: &[super::Vertex], i: &[u32], what: &str| {
            for t in i.chunks(3) {
                let p = |k: usize| glam::Vec3::from(v[t[k] as usize].position);
                let n = glam::Vec3::from(v[t[0] as usize].normal);
                let w = (p(1) - p(0)).cross(p(2) - p(0));
                assert!(w.dot(n) > 0.0, "{what}: a triangle is wound against its normal");
                assert!(n.y > -0.01, "{what}: no bottom faces");
            }
        };
        for mask in 0..16u8 {
            let (v, i) = track_tris(mask);
            check(&v, &i, &format!("mask {mask}"));
        }
        for dir in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for cap in [false, true] {
                let (mut v, mut i) = (Vec::new(), Vec::new());
                super::emit_track_ramp(0.0, 0.0, 0.0, dir, cap, (0.0, 1.0), &mut v, &mut i);
                check(&v, &i, &format!("ramp {dir:?}"));
                // The rails meet the flat rail at the low edge and the next step's at the high one.
                let rail = v.iter().filter(|p| p.tex_layer == block::TEX_RAIL_STEEL);
                let lo = rail.clone().map(|p| p.position[1]).fold(f32::MAX, f32::min);
                let hi = rail.map(|p| p.position[1]).fold(f32::MIN, f32::max);
                assert!((lo - 0.06).abs() < 1e-5 && (hi - 1.13).abs() < 1e-5, "ramp rails {lo}..{hi}");
            }
        }
    }

    #[test]
    fn track_shapes_join_and_end_where_they_should() {
        use crate::block_shape::{CONN_E, CONN_N, CONN_S, CONN_W};
        let tris = |mask: u8| track_tris(mask).1.len() / 3;
        let sleepers = |mask: u8| {
            let (v, _) = track_tris(mask);
            v.iter().filter(|p| p.tex_layer == block::TEX_RAIL_SLEEPER).count() / (5 * 4)
        };
        let straight = tris(CONN_N | CONN_S);
        // A line end caps its rails (two more faces); a lone piece both ends.
        assert_eq!(tris(CONN_N), straight + 2 * 2);
        assert_eq!(tris(CONN_E), straight + 2 * 2);
        assert_eq!(tris(0), straight + 4 * 2);
        // Bends: 8 segments x 3 faces per rail, three sleepers.
        for bend in [CONN_N | CONN_E, CONN_N | CONN_W, CONN_S | CONN_E, CONN_S | CONN_W] {
            assert_eq!(tris(bend), (2 * 8 * 3 + 3 * 5) * 2, "bend {bend}");
            assert_eq!(sleepers(bend), 3);
        }
        // A T: the through line's three sleepers plus the branch's that stay
        // clear of them; a cross: the N-S line's three only.
        for t in [CONN_N | CONN_S | CONN_E, CONN_N | CONN_S | CONN_W, CONN_W | CONN_E | CONN_N, CONN_W | CONN_E | CONN_S] {
            let n = sleepers(t);
            assert!((4..=6).contains(&n), "T {t}: {n} sleepers");
            assert!(tris(t) >= straight + 2 * 2 * 8 * 3 * 2, "T {t}: the through line and two branch arcs");
        }
        assert_eq!(sleepers(CONN_N | CONN_S | CONN_E | CONN_W), 3);
        assert_eq!(tris(CONN_N | CONN_S | CONN_E | CONN_W), straight + 2 * 3 * 2, "cross: two more rails");
        // Bends stay inside the cell, but for the inner ends of the two edge
        // sleepers, which reach a little over the edge near the inside corner.
        for bend in [CONN_N | CONN_E, CONN_N | CONN_W, CONN_S | CONN_E, CONN_S | CONN_W] {
            let (v, _) = track_tris(bend);
            let inside = |c: f32| (-0.06..=1.06).contains(&c);
            assert!(v.iter().all(|p| inside(p.position[0]) && inside(p.position[2])), "bend {bend}");
            let mut rails = v.iter().filter(|p| p.tex_layer == block::TEX_RAIL_STEEL);
            assert!(rails.all(|p| (-1e-4..=1.0001).contains(&p.position[0]) && (-1e-4..=1.0001).contains(&p.position[2])));
        }
    }

    #[test]
    fn a_straight_run_costs_42_triangles_a_block() {
        // Sixteen blocks of straight track in a chunk: 42 triangles a block
        // (the flat look drew 20: a double-sided bed and four double-sided arms),
        // plus the two capped ends.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        for z in 0..16 {
            w.set_block(4, 2, z, crate::rail::TRACK);
        }
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        let tris = m.opaque.indices.len() / 3 + m.transparent.indices.len() / 3 + m.cutout.indices.len() / 3;
        assert_eq!(tris, 16 * 42 + 2 * 2 * 2, "16 blocks, the rails capped at both ends");
    }

    #[test]
    fn plant_unit_cross_is_two_quads() {
        // The shared instanced geometry: 8 verts / 12 indices (two quads,
        // single-sided — the plant pipeline uses cull_mode None so each shows
        // from both faces). Local coords stay within the unit cube.
        let (verts, indices) = plant_unit_cross();
        assert_eq!(verts.len(), 8);
        assert_eq!(indices.len(), 12);
        for v in &verts {
            for c in v.local {
                assert!((0.0..=1.0).contains(&c), "local coord {c} out of unit cube");
            }
        }
    }

    #[test]
    fn empty_chunk_emits_no_geometry() {
        // Sanity baseline — an all-air chunk produces no opaque mesh.
        let (world, registry) = empty_world_with_chunk();
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(meshes.opaque.vertices.is_empty());
    }

    #[test]
    fn crops_and_plants_emit_geometry() {
        // 2026-05-27 fix — every non-solid transparent block (crops,
        // flowers, fibre plants) must render via the small-cube path, not
        // be silently skipped. Regression guard against the invisible-plant
        // bug that also hid every existing crop.
        for b in [
            block::WHEAT_STAGE_0,
            block::CARROT_STAGE_3,
            block::PAPYRUS_STAGE_3,
            block::BERRY_BUSH_3,
            block::CORNFLOWER,
            block::COTTON_PLANT,
            block::COTTON_STAGE_2,
            block::HEMP_STAGE_3,
            block::BLIGHTED_CROP,
        ] {
            let (mut world, registry) = empty_world_with_chunk();
            world.set_block(5, 5, 5, b);
            let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
            assert!(
                !meshes.plants.is_empty(),
                "block {b} should render as a plant instance, got none",
            );
        }
    }

    #[test]
    fn wild_flowers_have_compact_shape() {
        // 2026-05-28 — wild flowers (CORNFLOWER/FIELD_POPPY/BUTTERCUP)
        // were falling through `non_solid_shape_for` to the catch-all
        // default `([0.12, 0.0, 0.12], [0.88, 1.0, 0.88])` — a 0.76×1.0×0.76
        // cube *wider and taller* than TALL_GRASS. Playtest feedback
        // (2026-05-28): "the flowers are too big." This test pins the
        // bespoke flower AABB: clearly narrower in X/Z and shorter in Y
        // than tall grass, so they read as individual stems rather than
        // chunky cubes.
        let (_, tg_max) = non_solid_shape_for(block::TALL_GRASS).unwrap();
        let (tg_min, _) = non_solid_shape_for(block::TALL_GRASS).unwrap();
        let tg_height = tg_max[1] - tg_min[1];
        let tg_xz = tg_max[0] - tg_min[0];

        for plant in [block::CORNFLOWER, block::FIELD_POPPY, block::BUTTERCUP] {
            let (min, max) = non_solid_shape_for(plant)
                .unwrap_or_else(|| panic!("plant {plant} missing shape"));
            let height = max[1] - min[1];
            let xz = max[0] - min[0];
            assert!(
                xz < tg_xz,
                "plant {plant} XZ footprint {xz} must be narrower than \
                 TALL_GRASS {tg_xz} (flowers are stems, not bushes)",
            );
            assert!(
                height < tg_height,
                "plant {plant} height {height} must be shorter than \
                 TALL_GRASS {tg_height} (flowers are low to the ground)",
            );
            // Sanity — still rooted at the ground (min Y = 0).
            assert_eq!(
                min[1], 0.0,
                "plant {plant} must sit on the floor of the cell",
            );
            // Sanity — square footprint, centred (min X == min Z, max X == max Z).
            assert_eq!(min[0], min[2], "plant {plant} XZ footprint not square");
            assert_eq!(max[0], max[2], "plant {plant} XZ footprint not square");
        }
    }

    /// Spec 22 Phase 7 — helper that returns true iff any vertex in
    /// the supplied mesh references the warning-tinted smoke layer.
    /// Used by the red-shift tests to confirm the per-cell texture
    /// pick actually changed.
    fn mesh_uses_warning_smoke(mesh: &ChunkMesh) -> bool {
        mesh.vertices
            .iter()
            .any(|v| v.tex_layer == block::TEX_CAMPFIRE_SMOKE_WARNING)
    }

    /// Spec 22 Phase 7 — same idea for the grey-smoke layer.
    fn mesh_uses_normal_smoke(mesh: &ChunkMesh) -> bool {
        mesh.vertices
            .iter()
            .any(|v| v.tex_layer == block::TEX_CAMPFIRE_SMOKE)
    }

    /// Set up a campfire at (cx, cy, cz) with a single smoke cell
    /// directly above. Useful for the red-shift unit tests.
    fn world_with_smoke_pillar(
        cx: i32,
        cy: i32,
        cz: i32,
        warning: bool,
    ) -> (World, BlockRegistry) {
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(cx, cy, cz, block::CAMPFIRE);
        let mut cf = crate::campfire::CampfireData::default();
        cf.raid_warning_active = warning;
        world.insert_campfire((cx, cy, cz), cf);
        world.set_block(cx, cy + 1, cz, block::CAMPFIRE_SMOKE);
        (world, registry)
    }

    #[test]
    fn smoke_above_warning_campfire_emits_warning_layer() {
        // Spec 22 Phase 7 — when the source campfire has
        // raid_warning_active = true, the smoke cell's mesh face uses
        // TEX_CAMPFIRE_SMOKE_WARNING, not the grey layer.
        let (world, registry) = world_with_smoke_pillar(5, 5, 5, true);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            mesh_uses_warning_smoke(&meshes.opaque),
            "smoke above a warning campfire must use the warning texture layer ({})",
            block::TEX_CAMPFIRE_SMOKE_WARNING,
        );
        assert!(
            !mesh_uses_normal_smoke(&meshes.opaque),
            "warning state must NOT also emit grey-smoke faces (would dilute the signal)",
        );
    }

    #[test]
    fn smoke_above_normal_campfire_emits_grey_layer() {
        // Spec 22 Phase 7 — baseline: a campfire without the warning
        // flag produces the regular grey smoke.
        let (world, registry) = world_with_smoke_pillar(5, 5, 5, false);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            mesh_uses_normal_smoke(&meshes.opaque),
            "smoke above a non-warning campfire must use the grey texture layer ({})",
            block::TEX_CAMPFIRE_SMOKE,
        );
        assert!(
            !mesh_uses_warning_smoke(&meshes.opaque),
            "non-warning state must NOT emit red-tinted faces",
        );
    }

    #[test]
    fn orphan_smoke_cell_falls_back_to_grey() {
        // Spec 22 Phase 7 — defensive case. An orphan smoke cell with
        // no campfire underneath (e.g. raced cleanup) must not panic
        // and must default to the normal grey layer.
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(5, 5, 5, block::CAMPFIRE_SMOKE);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            mesh_uses_normal_smoke(&meshes.opaque),
            "orphan smoke cell must emit grey-layer faces, got {:?}",
            meshes
                .opaque
                .vertices
                .iter()
                .map(|v| v.tex_layer)
                .collect::<Vec<_>>(),
        );
        assert!(
            !mesh_uses_warning_smoke(&meshes.opaque),
            "orphan smoke cell must NOT default to the warning layer",
        );
    }

    #[test]
    fn smoke_walk_terminates_above_pillar_height() {
        // Spec 22 Phase 7 — a smoke cell more than SMOKE_PILLAR_HEIGHT
        // cells above any campfire shouldn't find the campfire (walk
        // is bounded) and falls back to grey. Guards against a stray
        // floating smoke block adopting a far-below campfire's flag.
        let (mut world, registry) = empty_world_with_chunk();
        // Warning-active campfire well below the smoke cell.
        world.set_block(5, 1, 5, block::CAMPFIRE);
        let mut cf = crate::campfire::CampfireData::default();
        cf.raid_warning_active = true;
        world.insert_campfire((5, 1, 5), cf);
        // Smoke cell SMOKE_PILLAR_HEIGHT + 2 cells above the campfire,
        // with air in between (so the column-walk hits AIR and bails
        // before reaching the campfire).
        let smoke_y = 1 + crate::campfire::SMOKE_PILLAR_HEIGHT + 2;
        world.set_block(5, smoke_y, 5, block::CAMPFIRE_SMOKE);
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(
            mesh_uses_normal_smoke(&meshes.opaque),
            "far-floating smoke must NOT pick up a distant campfire's warning flag",
        );
        assert!(!mesh_uses_warning_smoke(&meshes.opaque));
    }

    #[test]
    fn developed_blueprint_attachment_emits_cyanotype_decal() {
        // Task C1 — a developed blueprint face-attachment must emit a decal quad
        // using TEX_CYANOTYPE_PRINT (the blueprint-blue texture layer).
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(0, 0, 0, block::DIRT);
        let mut plan = crate::plan::PlanData::debug_3x3_stone();
        plan.develop_state = crate::plan::DevelopState::Developed;
        world.set_face_attachment(
            (0, 0, 0),
            Face::Top.index(),
            crate::world::FaceAttachment::Blueprint(Box::new(plan)),
        );
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(!meshes.decals.is_empty(), "developed blueprint emits a decal");
        assert!(
            meshes.decals.iter().all(|v| v.tex_layer == block::TEX_CYANOTYPE_PRINT),
            "developed blueprint decal uses the cyanotype-blue texture layer",
        );
    }

    #[test]
    fn latent_blueprint_attachment_emits_pale_decal() {
        // Task C1 — a latent (still-developing) blueprint face-attachment must emit
        // a decal quad using TEX_BLUEPRINT_PAPER_TOP (the pale parchment layer).
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(0, 0, 0, block::DIRT);
        let mut plan = crate::plan::PlanData::debug_3x3_stone();
        plan.develop_state = crate::plan::DevelopState::Latent { exposure_ticks: 0 };
        world.set_face_attachment(
            (0, 0, 0),
            Face::Top.index(),
            crate::world::FaceAttachment::Blueprint(Box::new(plan)),
        );
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(!meshes.decals.is_empty(), "latent blueprint emits a decal");
        assert!(
            meshes.decals.iter().all(|v| v.tex_layer == block::TEX_BLUEPRINT_PAPER_TOP),
            "latent blueprint decal uses the pale blueprint-paper texture layer",
        );
    }

    #[test]
    fn blank_blueprint_attachment_emits_cream_decal() {
        // Task R1 — a laid blank cream draughting-paper face-attachment (pre-capture,
        // no plan yet) must emit a decal quad using TEX_BLUEPRINT_PAPER_TOP (cream).
        let (mut world, registry) = empty_world_with_chunk();
        world.set_block(0, 0, 0, block::DIRT);
        world.set_face_attachment(
            (0, 0, 0),
            Face::Top.index(),
            crate::world::FaceAttachment::BlueprintBlank,
        );
        let meshes = build_chunk_meshes(0, 0, 0, &world, &registry);
        assert!(!meshes.decals.is_empty(), "blank draughting paper emits a decal");
        assert!(
            meshes.decals.iter().all(|v| v.tex_layer == block::TEX_BLUEPRINT_PAPER_TOP),
            "blank draughting-paper decal uses the cream blueprint-paper texture layer",
        );
    }

    #[test]
    fn the_blighted_crop_draws_its_own_grey_tile_and_wheat_does_not() {
        // Living world Tier 2: the Blighted Crop draws its own tile (procedurally
        // half-grown wheat in ash grey); healthy wheat draws wheat. It keeps its
        // half size.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        w.set_block(3, 3, 3, block::BLIGHTED_CROP);
        w.set_block(6, 3, 3, block::WHEAT_STAGE_2);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert_eq!(m.plants.len(), 2, "two plant instances");
        let at = |x: f32| *m.plants.iter().find(|p| p.pos[0].floor() == x).expect("a plant there");
        let (blight, wheat) = (at(3.0), at(6.0));
        assert_eq!(blight.tex_layer, block::TEX_BLIGHTED_CROP, "the Blighted Crop's own tile");
        assert_eq!(wheat.tex_layer, block::TEX_WHEAT_STAGE_2, "healthy wheat is not greyed");
        assert!(
            (blight.size[0] - 0.5).abs() < 1e-6 && (blight.size[1] - 0.45).abs() < 1e-6,
            "still stunted, 0.5 wide and 0.45 high: {:?}",
            blight.size
        );
    }

    #[test]
    fn a_framed_torch_lies_flat_on_the_plate_facing_out() {
        // For every way a frame can face: the torch's sprite stays in the
        // frame's cell, lies 1/16 of its width deep with its back on the
        // plate, each triangle winds (from its positions, in index order) the
        // way its normal says, so a back-face-culled pass would keep the faces
        // that look out, its front faces out of the wall, and its
        // picture stands upright on a wall (top toward north on a floor or
        // ceiling).
        use crate::meta::Facing;
        use glam::Vec3;
        let reg = BlockRegistry::new();
        let at = (5, 5, 5);
        let width = crate::item_model::FRAME_SPRITE_WIDTH;
        for (facing, out, top) in [
            (Facing::South, Vec3::Z, Vec3::Y),
            (Facing::North, Vec3::NEG_Z, Vec3::Y),
            (Facing::East, Vec3::X, Vec3::Y),
            (Facing::West, Vec3::NEG_X, Vec3::Y),
            (Facing::Up, Vec3::Y, Vec3::NEG_Z),
            (Facing::Down, Vec3::NEG_Y, Vec3::NEG_Z),
        ] {
            let mut w = World::new();
            w.set_block(at.0, at.1, at.2, block::ITEM_FRAME);
            w.set_meta(at, crate::meta::with_facing(0, facing));
            let mut frame = crate::item_frame::ItemFrameData::new();
            assert!(frame.try_insert(crate::item::ItemStack::new_block(block::TORCH, 1)));
            w.insert_item_frame(at, frame);
            let m = build_chunk_meshes(0, 0, 0, &w, &reg);
            let local = |v: &Vertex| Vec3::from_array(v.position) - Vec3::new(5.0, 5.0, 5.0);
            // Distance from the wall, the cell face opposite `out`.
            let off = |p: Vec3| (p - Vec3::splat(0.5)).dot(out) + 0.5;
            let (mut lo, mut hi, mut front) = (f32::MAX, f32::MIN, Vec::new());
            assert!(!m.cutout.indices.is_empty(), "{facing:?}: the framed torch is in the cutout bucket");
            for tri in m.cutout.indices.chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| m.cutout.vertices[i as usize]);
                assert_ne!(a.tex_layer & CUTOUT_FLAG, 0, "{facing:?}: every cutout vertex carries the bit");
                assert_eq!(a.tex_layer & !CUTOUT_FLAG, block::TEX_TORCH, "{facing:?}: the torch icon");
                let [pa, pb, pc] = [&a, &b, &c].map(local);
                for p in [pa, pb, pc] {
                    assert!(p.min_element() >= -1e-5 && p.max_element() <= 1.0 + 1e-5, "{facing:?}: {p} leaves the cell");
                    lo = lo.min(off(p));
                    hi = hi.max(off(p));
                }
                let n = Vec3::from_array(a.normal);
                let wind = (pb - pa).cross(pc - pa);
                assert!(wind.dot(n) > 0.0, "{facing:?}: a triangle winds against its normal {n}");
                if wind.normalize().dot(out) > 0.999 {
                    front.extend([a, b, c]);
                }
            }
            assert!((lo - 0.0625).abs() < 1e-5, "{facing:?}: the back lies on the plate, {lo} from the wall");
            assert!((hi - lo - width / 16.0).abs() < 1e-5, "{facing:?}: {} deep, not 1/16 of {width}", hi - lo);
            assert!(!front.is_empty(), "{facing:?}: a face looks out of the wall");
            // The front face's top edge (v = 0) lies a whole width toward `top`
            // from its bottom edge (v = 1).
            let picture: Vec<Vertex> = front.iter().copied().filter(|v| (off(local(v)) - hi).abs() < 1e-5).collect();
            let along = |v_edge: f32| -> Vec<f32> {
                picture.iter().filter(|v| (v.uv[1] - v_edge).abs() < 1e-6).map(|v| local(v).dot(top)).collect()
            };
            let (top_edge, bottom_edge) = (along(0.0), along(1.0));
            assert!(!top_edge.is_empty() && !bottom_edge.is_empty(), "{facing:?}: the front shows the whole icon");
            let lowest_top = top_edge.iter().copied().fold(f32::MAX, f32::min);
            let highest_bottom = bottom_edge.iter().copied().fold(f32::MIN, f32::max);
            assert!(
                (lowest_top - highest_bottom - width).abs() < 1e-5,
                "{facing:?}: the picture is upright ({lowest_top} over {highest_bottom} along {top})"
            );
        }
    }

    #[test]
    fn framed_sprites_are_meshed_apart_from_the_terrain() {
        // The terrain buckets (drawn by `fs_main`, which never discards) never
        // hold a cut-out vertex; the cutout bucket holds only cut-out vertices,
        // and only a framed sprite puts any there.
        let reg = BlockRegistry::new();
        let mut w = World::new();
        for (i, id) in [block::TORCH, block::STONE, block::GLASS, block::OAK_LEAVES, block::WHEAT_STAGE_3, crate::rail::TRACK, block::WATER]
            .into_iter()
            .enumerate()
        {
            w.set_block(1 + 2 * i as i32, 2, 1, id);
        }
        let frame = |w: &mut World, at: (i32, i32, i32), id: BlockId| {
            w.set_block(at.0, at.1, at.2, block::ITEM_FRAME);
            w.set_meta(at, crate::meta::with_facing(0, crate::meta::Facing::South));
            let mut f = crate::item_frame::ItemFrameData::new();
            assert!(f.try_insert(crate::item::ItemStack::new_block(id, 1)));
            w.insert_item_frame(at, f);
        };
        frame(&mut w, (3, 6, 3), block::STONE);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        assert!(m.cutout.vertices.is_empty() && m.cutout.indices.is_empty(), "no framed sprite, no cutout geometry");
        frame(&mut w, (7, 6, 3), block::TORCH);
        frame(&mut w, (9, 6, 3), block::CORNFLOWER);
        let m = build_chunk_meshes(0, 0, 0, &w, &reg);
        for (name, bucket) in [("opaque", &m.opaque), ("transparent", &m.transparent), ("water", &m.water)] {
            assert!(!bucket.vertices.is_empty(), "the scene has {name} geometry");
            assert!(bucket.vertices.iter().all(|v| v.tex_layer & CUTOUT_FLAG == 0), "the {name} bucket holds no cut-out vertex");
        }
        assert!(m.decals.iter().all(|v| v.tex_layer & CUTOUT_FLAG == 0));
        assert!(!m.cutout.vertices.is_empty(), "the framed torch and cornflower are in the cutout bucket");
        assert!(m.cutout.vertices.iter().all(|v| v.tex_layer & CUTOUT_FLAG != 0), "every cutout vertex carries the bit");
        assert!(m.cutout.indices.iter().all(|&i| (i as usize) < m.cutout.vertices.len()));
        let layers: std::collections::BTreeSet<u32> = m.cutout.vertices.iter().map(|v| v.tex_layer & !CUTOUT_FLAG).collect();
        assert_eq!(layers.len(), 2, "two framed sprites: {layers:?}");
    }

    #[test]
    fn the_shader_reads_the_same_flag_bits() {
        // fs_main / fs_main_cutout / fs_plant test these bits; they must be the
        // mesher's.
        let src = include_str!("shader.wgsl");
        for (name, bit) in [("LEAF_FILL_FLAG", LEAF_FILL_FLAG), ("CUTOUT_FLAG", CUTOUT_FLAG)] {
            let want = format!("const {name}: u32 = {bit:#x}u;");
            assert!(src.contains(&want), "shader.wgsl must declare `{want}`");
        }
    }
}
