# 03 -- Rendering System

**Status**: Draft
**Date**: 2026-03-03
**Depends on**: ADR-002 (Tech Stack), Platform Overview (Visual Strategy)

> **As built, 15 December 2026.** Post-processing and HDR glow (§9) remain design targets. There is no HDR `Rgba16Float` target. Light is block and sky light per vertex: one value per face with the `smooth_light` switch off, one per face corner with it on (§4.3, built 15 December 2026). The `contact_shading` switch controls the corner shading in §4.4. The renderer draws the sky described in §6. The unused `smooth_lighting` setting was removed in October 2026. Old settings files still load because unknown keys are ignored.


---

## 0. Design Principles

1. **One codebase, two targets.** The renderer compiles to native (Vulkan/Metal/DX12 via wgpu) and to WASM+WebGPU for browsers. No `#[cfg]` forks in rendering logic except for capability queries and surface configuration.
2. **Resolution-agnostic.** Block textures are referenced by name, never by pixel coordinate. UV mapping is always normalised (0.0--1.0 within a texture slot). The atlas is rebuilt whenever a resource pack is loaded; no hardcoded tile sizes.
3. **Modest-hardware floor, high-end ceiling.** The renderer must sustain 60 fps on integrated GPUs (Intel UHD 630-class) at 8-chunk render distance. On discrete GPUs it should target 144+ fps at 16+ chunk render distance with post-processing enabled.
4. **Deterministic frame structure.** Every frame follows the same pass sequence. Optional passes are skipped, never reordered.

---

## 1. wgpu Pipeline Overview

### 1.1 Why wgpu

`wgpu` exposes a single API that maps to Vulkan, Metal, DX12, and WebGPU. This lets us write shaders in WGSL and pipeline configuration in Rust once. There is no OpenGL fallback -- the minimum requirement is a WebGPU-capable browser or a Vulkan/Metal/DX12-capable desktop GPU.

### 1.2 Device and Surface Initialisation

```text
Startup sequence:

1. Create wgpu::Instance (backends: all on native, WebGPU on WASM)
2. Request wgpu::Adapter (power_preference: LowPower | HighPerformance based on settings)
3. Query adapter.features() and adapter.limits()
4. Request wgpu::Device with required features + limits
5. Create wgpu::Surface from window handle (winit on native, canvas on web -- see 1.6 for canvas backing-store sizing on web)
6. Configure surface: format = surface.get_capabilities(&adapter).formats[0]
                       present_mode = Fifo (vsync) or Mailbox (uncapped)
                       alpha_mode = Auto
```

Feature detection drives capability tiers:

| Tier | Required Features | Effect |
|------|-------------------|--------|
| Base | (none beyond core) | No post-processing, no shadow maps, 2D texture atlas |
| Mid | `TEXTURE_BINDING_ARRAY` | Texture arrays for atlas |
| High | `TEXTURE_BINDING_ARRAY`, `MULTI_DRAW_INDIRECT` | Indirect draws, HDR glow, shadows |

The renderer queries features at startup and selects the highest available tier. All tiers share the same shader entry points; tier-dependent code paths are controlled via pipeline constants (WGSL `override` declarations) and bind group layouts.

### 1.3 Frame Structure

This diagram shows the tiered design. The live and headless renderers draw the sky at the end of the opaque world pass, before any transparent colour (§6).

```mermaid
flowchart TD
    A["Begin Frame"] --> B["Shadow Pass (Tier High only)"]
    B --> C["World Pass (opaque chunks)"]
    C --> D["Sky at clear depth"]
    D --> E["World Pass (transparent chunks, sorted back-to-front)"]
    E --> F["Entity Pass"]
    F --> G["Particle Pass"]
    G --> H["Post-Processing Pass (Tier Mid+)"]
    H --> I["UI Pass (screen-space overlay)"]
    I --> J["Present"]
```

Each pass is a separate `wgpu::RenderPass` or `wgpu::ComputePass` recorded into a single `wgpu::CommandEncoder` per frame. The encoder is submitted once at the end. Multiple command encoders are not used within a single frame to avoid implicit synchronisation costs.

### 1.4 Render Targets

| Target | Format | Size | Usage |
|--------|--------|------|-------|
| Surface texture | `Bgra8UnormSrgb` (preferred) | Window size | Final presentation |
| Depth buffer | `Depth32Float` | Window size | Depth testing, cleared to 1 (§6) |
| HDR colour buffer | `Rgba16Float` | Window size | World + entity rendering (Tier Mid+) |
| Shadow map | `Depth32Float` | 2048x2048 (configurable) | Directional sun shadow (Tier High) |

On Base tier, the world pass renders directly to the surface texture (no HDR intermediate), and no shadow map is allocated.

### 1.5 Bind Group Layout Convention

All shaders share a common bind group structure:

| Group | Slot | Contents | Update Frequency |
|-------|------|----------|-----------------|
| 0 | 0 | Camera uniform buffer (view, projection, view_proj, camera_pos, time) | Per frame |
| 0 | 1 | Lighting uniform buffer (sun_dir, sun_colour, ambient, sky_light_level, fog_start, fog_end, fog_colour) | Per frame |
| 1 | 0 | Block texture atlas (texture_2d_array or texture_2d) | Per resource pack load |
| 1 | 1 | Atlas sampler (linear + mip, clamp-to-edge per layer) | Per resource pack load |
| 2 | * | Per-pass bindings (shadow map, entity transforms, etc.) | Per pass |
| 3 | * | Per-draw bindings (chunk model matrix, etc.) | Per draw call |

This layout means groups 0 and 1 are bound once per frame and survive across passes.

### 1.5.1 Camera modes and the render-eye split

The `Camera` (`camera.rs`) carries a `CameraMode` (`FirstPerson` `|` `OverShoulder` `|`
`OrbitBehind`). The view matrix is built from a **render eye** that differs from the player's
true eye only in third-person: `render_eye = eye + (desired_pullback − eye) × collision_frac`,
where `desired_pullback` runs along the orbit direction (look ± free-look offset) scaled by the
active feel profile and the pitch→distance curve. `CameraUniform.camera_pos` and the fog/
frustum all track this render eye, so the frame is shaded from where it is actually viewed.
**Aim is never sourced from the render eye** — gameplay rays use the true eye + look direction
(Spec 05 §2.5). First-person → `render_eye == eye` and every camera path is byte-identical to a
classic FPS camera.

Render-only third-person refinements (none touch aim, none bump `PROTOCOL_VERSION`):
- **No-snap collision** — a `cast_ray_camera` from the eye toward the desired render eye clamps
  the pull-back before solid geometry, retracting fast and easing back out slowly (the
  "punch-in-never-returns" failure mode is the slow ease-out; a hard snap is avoided by
  rate-limiting both directions).
- **Per-block `camera_occlusion`** — derived from `solid`+`transparent` (`Squeeze` for opaque
  solids, `PassThrough` for see-through/non-solid), so the camera collides by *registry intent*,
  not the visual box (the Minecraft Glass-vs-Barrier fix). The raycast reads the
  client-obfuscated world; since buried ore and its stone replacement are both opaque solids,
  this leaks nothing about hidden ore.
- **Avatar fade-on-occlusion** — when collision pulls the camera in close, the self-avatar fades
  via a **screen-door dither** in `fs_avatar` (the per-vertex `light` channel carries the fade
  alpha; remote avatars + the viewmodel always pass 1.0). Dither keeps the opaque `REPLACE`
  pipeline — no alpha blending or depth sorting, WebGPU-safe. Toggleable (`GraphicsSettings.avatar_fade`).
- **Feel profiles + free-look + auto-recenter** — `CameraProfile` (Build/Combat/Neutral) scales
  distance + FOV + pitch curves; free-look moves a decoupled render-orbit offset (aim untouched)
  that velocity-gated auto-recenter eases back behind the player. All default to the Neutral
  no-op; values + enablement are tuned in the playtest.

Full design + phase ladder: `docs/foundations/2026-06-09-third-person-camera.md`.

### 1.6 WASM-Specific Considerations

- **Web bundle.** The browser requests WebGPU and uses WGSL. Keep the unused WebGL
  backend out of the taster through target-specific `egui-wgpu` features. The browser
  opens the local download page directly through `web_sys`. Keep the egui platform
  link opener and clipboard features with native clients, where the version link,
  More games and paste use them. Keep all
  image readers available in 0.5.4, including JPEG and WebP. The browser omits the
  unused AV1 encoder and Rayon. Skin export, wardrobe storage and postcards select
  the PNG encoder directly on all platforms. Native dependency defaults stay intact.
  `tools/smoke/bundle-size.mjs` measures the built bundle against the 5 MiB Brotli target.
- **During download.** At a window height of 540 CSS pixels or less the web loader keeps a smaller still mark above the wordmark and drops the tagline. Progress, status and the complete tip take priority. With the browser's reduced motion preference the mark is still and the indeterminate bar is striped. Oversized content scrolls. `npm run loading` in `tools/smoke` checks the actual tip deck in Chromium without hosting a game.
- **No threads in base WebGPU.** Chunk meshing runs on the main thread or via Web Workers posting `ArrayBuffer` back to the main thread. The mesh upload path is identical (`queue.write_buffer`) but the data arrives from a worker via `postMessage` with transferable buffers.
- **Memory pressure.** WASM heaps are typically limited to 2--4 GB. The renderer tracks total GPU buffer allocations and enforces a configurable ceiling (default 512 MB for WASM, 2 GB for native).
- **requestAnimationFrame.** On web the render loop is driven by `requestAnimationFrame` (capped at display refresh), not a spin loop.
- **Canvas backing store must be in physical pixels (CSS px × `devicePixelRatio`).** On web, the wgpu surface is configured from `window.inner_size()`, winit's `scale_factor()` *is* the browser `devicePixelRatio`, and egui's `pixels_per_point` is that same DPR -- all three operate in *physical* pixels. The canvas backing store (`canvas.width`/`canvas.height` DOM attributes, set explicitly because CSS `width:100%` alone leaves them at winit's 1×1 default) must therefore be sized `CSS_px × devicePixelRatio`, **not** the raw CSS px from `window.innerWidth/innerHeight`. If the DPR multiply is skipped, the surface/viewport end up at `1/DPR` scale and the scene renders into the top-left `1/DPR²` corner of the canvas (a quarter at DPR=2). This is invisible on desktop (DPR=1, where logical == physical) and only manifests on high-DPR displays -- typically mobile. The multiply must be applied in *every* path that sizes the canvas: initial sizing, the JS `resize` listener, and any post-async-init resync. winit's own `WindowEvent::Resized(size)` already carries a `PhysicalSize`, so paths driven by it need no further scaling. (Regression found on mobile Chrome and fixed 2026-06-06; see the WASM arms of `main.rs` `resumed`/`window_event`.)

### 1.7 Android Surface Lifecycle (2026-10-03)

Android destroys the native window whenever the activity is backgrounded, so the
wgpu surface built on it becomes invalid. Desktop and web never revoke a window.

- `App::suspended` (Android only) sets `Renderer.surface = None`. Focus loss,
  suspension and Android touch cancellation clear held gestures, pending taps,
  flight timing and look deltas. While there is no drawable surface the shell
  waits between the existing 250 ms destroy checks. A returning window or focus
  event restarts redraws.
- `AxenstaxActivity.gameWindowEdges` supplies an immutable snapshot of the window
  dimensions and four visible obstructions in physical pixels. Use the remaining
  insets after any surface cropping. `ui_safe_area::usable_surface` supplies both
  the touch dispatcher and egui. Only egui divides those insets by the display
  scale. A left cut-out moves the content origin. A right cut-out reduces width.
  The camera, weather and view effects still use the full drawing surface.
- `Renderer` retains the `wgpu::Instance` it was built from, and
  `Renderer::ensure_surface` rebuilds the surface **lazily at render time** at the
  top of both frame-acquire paths (`render()` and `render_menu_only()`), reusing
  the cached `config_format` / `present_mode` / view formats so every pipeline's
  format stays valid. It is a no-op off Android.
- Rebuild-on-`resumed` does **not** work: on a Pixel 8 winit's Android backend
  fired `resumed()` once at startup and never again across background/foreground
  cycles, and `App::resumed` returns early once `GameState` exists anyway.
- A missing surface must **never panic**. Both render paths return
  `SurfaceError::Transient` (skip the frame, retry next) instead of the old
  `.expect("render requires surface")`, which killed the event-loop thread the
  instant the app was backgrounded and looked like a permanent hang.
- Any new frame-acquire path must call `ensure_surface` and handle `None` the
  same way.

---

## 2. Chunk Meshing

Wooden fence posts draw a quarter-block upright in their own plank texture, with two rails per connected side. Adjacent fence posts and gates connect across wood species. The open space between rails leaves neighbouring faces visible. The local animal Lead uses lit rope segments from the handler or post to the animal.

**Grappling rope (Tier 3 S8g-1).** Every local seat with a rope out draws one in every local viewport's entity pass (`fishing_view::grapple_vertices`): twelve rope-textured segments (`TEX_ITEM_ROPE`, 0.05 thick) from the off-hand point (`eye - right * 0.32 + forward * 0.43 - 0.42 Y`, the Lead's hand point on the left) to the anchor, with a small iron box for the hook at the end, lit at the anchor. Taut it is straight; slack it sags by half the spare rope (at most 3). For the 4 ticks after a fire (`grapple::FLIGHT_TICKS`, `PlayerSlot::grapple_flight`) the rope reaches only part way, interpolated by the tick fraction: presentation only, the rope exists on the firing step. Peers' ropes are not drawn yet (S8g-2). The held hook (`held_tool_model`, `ToolType::GrapplingHook`) is a brass reel and trim with a rope coil, a steel shank and prongs. Its drop uses the same model.


### 2.1 Mesh Scope

A chunk is 16x16x16 blocks. Chunk columns are 16x256x16 (sixteen vertically stacked sub-chunks). Each sub-chunk has its own mesh. The term "chunk" in this section means a single 16x16x16 sub-chunk.

### 2.2 Face Emission Rules

For each block that has a visible model (air and invisible blocks are skipped), check each of the 6 cardinal faces:

1. **Interior face culling.** If the adjacent block in that direction is a fully opaque solid block, do not emit the face.
2. **Chunk boundary faces.** If the adjacent block is in a different sub-chunk, load the neighbouring sub-chunk's block data to perform the same test. If the neighbour sub-chunk is not loaded, emit the face (assume visible).
3. **Transparent block handling.** A solid + `transparent` block emits faces in the **transparent-solid mesh pass** (`mesh.rs::greedy_transparent_face`, #131), culling a face only where the neighbour is (1) a fully-opaque solid [hidden behind it] or (3) the **same** block type [glass-next-to-glass merge]. So glass shows against air / water / a different transparent type, but not against stone or more of its own kind. That geometry rides the `ChunkMeshes.transparent` bucket. Its fully opaque sampled texels first write depth without colour (`fs_solid_depth`, alpha ≥0.9999); cutout holes and partly translucent texels discard in that prepass. Its alpha-blended colour pass then uses `LessEqual` against that depth (`transparent_pipeline` + `fs_transparent`, texture's own alpha, no water tint), before water (§3). The same paired pipelines run in live and headless worlds. This fixes distant water painting over opaque leaf pixels while keeping holes, translucent glass and nearer water visible. `fs_transparent` lights with the same rule as terrain and plants (§4.7). Its separate sky vertex attribute had once been emitted correctly but ignored, clamping un-torched noon foliage to 0.08. Actual matched opaque/leaf GPU references cover day, night and torch-lit night. The additional depth draws count towards the actual draw-call/cull statistics; partial-alpha face ordering remains a separate rendering limit. The opaque greedy pass still `continue`s past `is_transparent` cells, and the non-solid small-cube pass still skips solids — the transparent pass is what catches them.

> **History (#130 → #131, 2026-06-22).** Before #131 there was **no pass for solid + transparent blocks at all** — the opaque greedy pass skipped `is_transparent` and the small-cube pass skipped solids, so such blocks emitted no geometry and rendered **invisible while still colliding**. This bit the five non-oak leaf species (`transparent: true` → invisible "leaves you bash through"); #130's stopgap made all leaves `transparent: false` (opaque) so they render via the greedy pass. **#131** built the transparent-solid pass above, which fixes the latent **glass** invisibility (glass = solid + transparent, alpha texture → renders see-through). **#131 fancy-leaf flip (shipped):** all six leaf species are back to `transparent: true` (solid, so still walkable-on) and their textures carry ~`LEAF_CUTOUT_PCT`% (20%) **cutout-alpha holes** (`texture_gen::gen_species_leaves`), so canopies render see-through via `fs_transparent`'s `alpha < 0.04` discard. The third-person camera passes through them automatically — `camera_occlusion::default_for(solid, transparent)` returns `PassThrough` for a transparent solid, no per-block exception needed. The pass culls leaf faces against same-type neighbours (rule 3), so a dense canopy shows its holed outer shell rather than every internal leaf face; a layered (no-same-type-cull) leaf look + cutout-density tuning are open feel-tweaks for a tester playtest.

> **AS-BUILT (Perf B2, 2026-10-24) -- "Leaves: Fast".** Setting
> `leaves_fast` (set by a preset: Potato and Low on, Medium/High/Ultra off; not
> part of preset equality, §9.2).
> `BlockRegistry::set_leaves_fast` is a render-only flag: the mesher asks
> `renders_transparent(id)` (`transparent` unless fast and the block is any
> leaf species) where it used to ask `is_transparent`, so every leaf takes the
> OPAQUE greedy pass (the #130 path) and its interior faces cull against any
> opaque neighbour, other species included. Light, physics, raycast and the
> third-person camera still read the authored `transparent` (a leaf stays
> see-through for light and walkable-through for the camera). The transparent
> depth pipeline draw is left alone: it is what keeps water from painting
> through glass and fancy canopies. Cutout holes: the opaque shader has nothing
> to discard to, so the mesher sets bit 16 on a fast leaf face's `tex_layer`
> (`mesh::LEAF_FILL_FLAG`, texture layers fit the low 16 bits; bit 17 is the
> item cutout, §7.5a) and `fs_main` masks it
> off, then replaces a texel with alpha < 0.5 by 0.6x the texture's smallest
> mip (the alpha-weighted average leaf colour when mipmaps are on, else the
> texel's own colour; a near-black result falls back to a dark green). No new
> texture layers. Toggling (`GameState::sync_mesh_settings`) flips the flag and
> queues every loaded section (opaque and transparent meshes both) on the
> dirty-mesh queue, so the rebuild spreads over the next frames.

#### 2.2a Seasonal crowns

In normal worlds the sunlit parts of natural birch, oak and dark oak crowns
change colour over eight days of world age. The first 24,000 simulation ticks
keep the original summer palette. Birch turns gold first (day 3), oak follows
in ochre (3½), then dark oak in copper (4). A cooler winter green (5½) gives
way to fresh spring growth (7) and the original summer (8). Each transition
eases in and out. This changes only colour. There is no gameplay signal here,
no change to growth, weather, harvests or block state.

- `canopy` takes the saved simulation tick modulo 192,000 before converting to
  floating point. All local eyes use the same three phases. A visitor uses the
  existing server state tick, starting in summer until the first snapshot.
  Later snapshots can advance the visual clock by up to 60 ticks apiece and
  cannot rewind it. Sun position, camera motion and time away from the game
  do not drive seasons. No new packets, save fields or simulation work.
- Both greedy paths separate the three kinds of crown from placed leaves
  in the merge key. Terrain layer bits 26–27 carry the species, zero for an
  unchanged face. Only faces with sky light above 7 qualify. A smooth ramp
  reaches full strength at 15, so deep shade and torch-lit interiors stay
  green. Light coming through an opening can still colour a natural crown.
  A hedge keeps its placed bit across a reload. Old sections without that
  history count as natural. A visitor receiving a changed leaf without its
  placement bit keeps the original colour until a full section arrives.
  This uses a temporary 512-byte mask only on affected sections.
- Workshop worlds and designs, other world types, conifers, tropical trees,
  crops, grass and items retain their colours. Atlas upload compares each
  leaf layer to the stock tile at the pack resolution. A custom or animated
  tile opts that species out, including on pack reload.
- Three spare components in the carried-light header (§4.7a) hold the phases.
  The shader shifts the stock speckle in linear RGB after fast-leaf hole fill
  and before normal lighting, bloom grading and fog. The transparent colour
  and depth passes both mask the layer index. Alpha and depth are unchanged.
  No additional passes, texture reads, vertex or uniform bytes, or seasonal
  remeshing. See the [grove comparisons](../testing/canopy.md).

### 2.3 Greedy Meshing

After determining which faces to emit, greedy meshing reduces quad count:

```text
For each face direction (e.g., +Y top faces):
  1. Build a 16x16 grid of "face descriptors" for this slice.
     Each occupied cell holds (block_id, block_light, sky_light, four_corner_counts).
  2. Greedily merge adjacent cells with identical descriptors into rectangular quads.
     Scan left-to-right, then extend downward.
  3. Emit one quad per merged rectangle.
```

Greedy merging typically reduces quad count by 60--80% compared to naive per-block-face emission for natural terrain.

The opaque pass merges cells only when their block ID, both light channels and all four
corner values match. Face direction fixes the texture for a given block ID, including
appearance overrides. The water and transparent passes keep their own merge keys.

### 2.3.1 Quad Winding Order (CRITICAL)

The render pipeline uses **CCW front-face** with **back-face culling**. All emitted quads MUST have their 4 vertices wound so that the cross product of edge01 × edge02 points in the face's outward normal direction.

**Correct winding for each face direction** (vertices 0-1-2-3, default triangles 0-1-2 and 0-2-3, alternate split in §4.4)

```text
Face    Normal  Vertex order (relative to quad origin at u,v with size w×h)
------  ------  -----------------------------------------------------------
+Y Top    +Y    (u, Y, v) → (u, Y, v+h) → (u+w, Y, v+h) → (u+w, Y, v)
-Y Bot    -Y    (u, Y, v) → (u+w, Y, v) → (u+w, Y, v+h) → (u, Y, v+h)
-Z North  -Z    (u+w, v, Z) → (u, v, Z) → (u, v+h, Z) → (u+w, v+h, Z)
+Z South  +Z    (u, v, Z) → (u+w, v, Z) → (u+w, v+h, Z) → (u, v+h, Z)
+X East   +X    (X, v, u+w) → (X, v, u) → (X, v+h, u) → (X, v+h, u+w)
-X West   -X    (X, v, u) → (X, v, u+w) → (X, v+h, u+w) → (X, v+h, u)
```

**Validation**: cross(vertex1 - vertex0, vertex2 - vertex0) must equal the face normal direction. If it points the wrong way, the face is back-face culled and invisible.

**Bug history**: The original prototype had Top/Bottom and East/West winding swapped, causing those faces to be culled. This was invisible on a flat world (top faces hidden = grey stone visible through grass) and only caught when terrain hills were added and side faces were missing.

### 2.4 Vertex Format

The shared `mesh::Vertex` layout takes 44 bytes on native and web. Corner shading
uses two spare bits in the existing layer word. The renderer needs no additional
vertex buffer, texture or bind group.

| Byte offset | Location | Format | Field |
|---|---|---|---|
| 0 | 0 | Float32x3 | World position |
| 12 | 1 | Float32x3 | Normal |
| 24 | 2 | Uint32 | `tex_layer`, with the texture in bits 0–15 and terrain occlusion in bits 24–25 |
| 28 | 3 | Float32x2 | Tiled UV |
| 36 | 4 | Float32 | Block light or emissive sentinel |
| 40 | 5 | Float32 | Sky light |

Bits 16–19 carry material flags. The avatar uses bits 20–23 for light (§4.2).
The vertex shader strips the corner count before sending the flat layer to
the fragment shader. Other producers start with zero occlusion.

### 2.5 Index Buffer

Each chunk mesh carries its own `u32` indices. A merged opaque quad always uses
four vertices and six indices. §4.4 chooses the diagonal without moving a vertex
or changing the UVs.

### 2.6 Dirty Flags and Rebuild Triggers

Each sub-chunk maintains a `mesh_dirty: bool` flag. The flag is set when:

- A block within the sub-chunk is placed or broken.
- A boundary edit affects a face neighbour. With Contact shading or Smooth lighting on,
  the one-cell neighbourhood also includes sections touching the edit along an edge or
  at a corner. At most seven other sections can sample a single edited cell for shading.
- Light values within the sub-chunk change.
- The resource pack changes (all chunks marked dirty).

Dirty chunks are added to a rebuild queue, prioritised by distance to the camera (nearest first).

### 2.7 Background Meshing

Chunk meshing is CPU-intensive and must not block the render thread.

**PARTIAL — bounded per-frame budget (Spec 39 Phase 7, A4, 2026-06-03).** Full
worker-pool/Web-Worker meshing (below) is not yet built. As an interim that
removes the *felt* stutter cheaply, mesh rebuilds are now drained at a per-frame
budget instead of all-at-once on the render thread. `GameState.dirty_mesh_chunks`
is a queue; `mark_chunk_dirty` enqueues; `process_dirty_meshes(budget)` (called
once per frame from `update_and_render`, `MESH_REBUILD_BUDGET = 8`) rebuilds up to
`budget` chunks nearest the player first. The two former synchronous storms now
queue instead: a torch place used to rebuild **27 chunks** in one frame
(`rebuild_chunks_for_lighting`) — it now spreads over ~3–4 frames; boundary
neighbours in `rebuild_chunk_at` also defer. **The edited block's own chunk still
rebuilds immediately** so the edit is visually instant; only neighbour/lighting
chunks lag a frame or two (light values are already correct, just the baked-in
mesh trails), which is imperceptible next to the old hard stall. Unloaded chunks
are dropped from the queue without a wasted upload.

**As-built, streaming batches (perf pass, 2026-10-23).** Column streaming
(`chunk_stream.rs`: `stream_chunks`, `step_load`, `finish_pushed_columns`) no
longer meshes column by column. Each frame's batch of columns is generated and
lit first, then meshed once through `stream_mesh::mesh_stream_batch`
(`plan_stream_meshes`, a pure planner):

- every section is built at most once per batch (previously a neighbour that
  loaded in the same batch was re-meshed each time one of its neighbours
  arrived: up to ~30 builds per column);
- all-air and absent sections are skipped (`build_chunk_meshes` also returns
  at once for an empty `Chunk`); a stale mesh at a section the push emptied is
  removed (`StreamMeshPlan::vacated`);
- in play (`MeshPolicy::STREAMING`) at most 18 of the batch's own sections are
  built in the frame it loads; the rest, and the already-loaded neighbours'
  seam sections, go onto `dirty_mesh_chunks` and drain nearest first under the
  existing `MESH_REBUILD_BUDGET`. When Contact shading or Smooth lighting is on,
  include diagonal columns. A discarded column also queues neighbouring opaque meshes. A corner
  can briefly retain its previous shading while the queue drains. Behind the
  loading screen (`MeshPolicy::LOADING`) everything is built inline.

The 4-columns-per-frame load budget (`STREAM_BUDGET`) is unchanged and remains
the outer bound. Off-thread meshing remains the larger, later win:


**Native (multi-threaded):**

```text
Main thread                     Worker pool (N threads, default = physical_cores - 2)
-----------                     -------------------------------------------------------
1. Drain dirty queue
2. For each dirty chunk:
   - Snapshot block data +
     neighbour boundary slices
   - Send snapshot to worker    --> 3. Worker builds vertex/index data in a Vec<u8>
                                    4. Worker sends completed mesh buffer back
5. Receive completed buffers    <--
6. Upload to GPU via
   queue.write_buffer()
```

The block data snapshot (step 2) is a copy of the 16x16x16 block array plus 6 boundary slices (each 16x16) from neighbours. This copy ensures workers never read shared mutable world state.

**WASM (Web Workers):**

Same architecture but workers are Web Workers. The snapshot is sent via `postMessage` with `Transferable` (the `ArrayBuffer` is moved, not copied). The completed mesh `ArrayBuffer` is transferred back the same way.

### 2.8 Mesh Upload

Completed mesh data is uploaded via `wgpu::Queue::write_buffer()`. Each sub-chunk owns a `wgpu::Buffer` for its vertex data. When a mesh is rebuilt:

- If the new mesh fits in the existing buffer, overwrite in place.
- If the new mesh is larger, drop the old buffer and allocate a new one.
- If the new mesh is significantly smaller (< 50% of allocated), reallocate to reclaim memory.

Buffer creation uses `wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST`.

**Dynamic per-frame buffers (Spec 39 Phase 2, 2026-06-03).** The same grow-only
reuse now applies to all per-frame CPU-generated geometry — entity models, remote
avatars, the first-person viewmodel + arm, the block-highlight + ghost wireframes,
and the block-break crack overlay. These previously called
`device.create_buffer_init` **every frame**, churning the GPU allocator (worst on
WASM/WebGPU). They now go through `renderer.rs::write_dynamic_vbuf`, which reuses
the existing buffer via `queue.write_buffer` when it is large enough and only
reallocates (with ~25% headroom + `COPY_DST`) when the data outgrows capacity.
The live vertex count is tracked separately, so leftover capacity is never drawn.
The **crosshair** buffer (a constant 12-vertex quad, but pixel-sized so it depends
on viewport dimensions) is cached per `(width, height)` in `Renderer.crosshair_cache`
and rebuilt only on resize — no more per-viewport per-frame allocation.

### 2.9 Draw Call Strategy

Chunks within the view frustum are sorted:

1. **Opaque chunks**: sorted front-to-back (for early-Z rejection).
2. **Transparent chunks**: sorted back-to-front (for correct alpha blending).

> **AS-BUILT (Perf B2, 2026-10-24).** Only (1) is built. `draw_order.rs`
> keeps, per player, a cached nearest-first list of the opaque section keys
> (squared distance to the section centre, ties by key). It is rebuilt only when
> the camera's section changes or the set of opaque meshes changes
> (`Renderer::chunk_mesh_epoch`, bumped when a key is added or removed, not when
> a mesh is replaced), never per frame; `render_world_viewport` walks that list
> (falling back to the map's order if the cache does not cover the meshes). The
> water and transparent-solid passes still iterate in hash order: they are not
> sorted back-to-front (partial-alpha ordering remains the known limit in §2.2).

Each chunk is one draw call: `render_pass.draw_indexed(0..index_count, 0, 0..1)`. With a 16-chunk render distance, the maximum number of opaque chunk draw calls is approximately `(16*2+1)^2 * 16 = ~17,424` sub-chunks visible in theory, but frustum culling and emptiness checks reduce this to typically 2,000--4,000. The target is under 5,000 draw calls per frame.

On Tier High, `MULTI_DRAW_INDIRECT` batches all opaque chunk draws into a single indirect draw call using a GPU-side buffer of `DrawIndexedIndirect` structs, reducing driver overhead to near zero.

### 2.10 Face-attachment decal pass

After the transparent chunk pass, a dedicated **face-attachment decal pass** renders
per-face overlays stored in `World.face_attachments`. Each attachment is a flat quad
inflated `e = 0.003` outward along the face normal (same technique as the block-break
crack overlay), alpha-blended, depth-tested without depth write — so the decal always
sits on the *room* side of the surface and is occluded by nearer terrain without
z-fighting. All six block faces are supported; a floor-top decal hangs flush on top of
the block, a ceiling decal hangs below, a wall decal sits on the face interior.

**Per-attachment-kind dispatch** (`mesh.rs::emit_face_decals`):

| `FaceAttachment` kind | Texture | Notes |
|-----------------------|---------|-------|
| `Wallpaper(block_id)` | The block's own texture layer | Décor / murals on any face |
| `BlueprintBlank` | `TEX_BLUEPRINT_PAPER_TOP` (cream) | Blank draughting paper laid on a floor |
| `Blueprint(plan)` — `Latent` | `TEX_BLUEPRINT_PAPER_TOP` (pale tint) | Captured plan awaiting sun-development |
| `Blueprint(plan)` — `Developed` | `TEX_CYANOTYPE_PRINT` (blue) | Finished blueprint; white-on-blue |

The develop-state colour transition (pale → blue) is driven by `plan::DevelopState`
carried inside the `FaceAttachment::Blueprint` payload. No geometry or vertex-format
change is needed between states — only the sampled texture layer changes.

**No collision, no physics.** Nothing in `physics.rs`, `player.rs`, or `raycast.rs`
reads `face_attachments`; it is render-only. Build height above a decal is the same as
build height above bare ground — this is the core guarantee of the paper-thin blueprint
system (Spec 05 §2.9).

**Persistence.** Attachment data is saved independently of chunk blocks; see
`save.rs::SavedFaceBlankPaper` / `SavedFaceBlueprint` / `SavedFaceOverlay`.

---

## 3. Texture Atlas System

### 3.1 Atlas Strategy: Texture Arrays (Preferred) vs Atlas Sheets

**Texture arrays** (`wgpu::TextureDimension::D2`, with `size.depth_or_array_layers > 1`) are the primary atlas strategy:

- Each block texture occupies one layer of a 2D texture array.
- All layers share the same resolution (e.g., 16x16, or 32x32, or 64x64 -- determined by the resource pack).
- UV coordinates are always (0.0--1.0) within a layer. No sub-rect UV calculations. No bleeding.
- The `texture_layer` vertex attribute selects the layer.

**Fallback: atlas sheet.** If `TEXTURE_BINDING_ARRAY` is not available (some older WebGPU implementations), a traditional 2D atlas sheet is used:

- Textures are packed into a single large texture (e.g., 256x256 for 16x16 tiles = 16x16 grid = 256 texture slots).
- UV coordinates are computed as `(tile_col * tile_size + local_u * tile_size) / atlas_width` etc.
- A half-texel inset is applied to UVs to prevent bleeding at tile boundaries.
- Mip-mapping is limited (lower mip levels cause cross-tile bleeding unless padding is added).

The renderer selects the strategy at startup based on feature detection.

### 3.2 Atlas Rebuild on Resource Pack Change

When a resource pack is loaded:

1. Scan the pack directory for all `textures/blocks/*.png` files.
2. Validate that all textures are square and share the same resolution. If mixed, scale to the pack's declared resolution.
3. Build a mapping: `block_name -> layer_index`.
4. Create a new `wgpu::Texture` (array or sheet) and upload all texture data.
5. Generate mipmaps (see 3.5).
6. Update the atlas bind group.
7. Mark all chunks as mesh-dirty (because `texture_layer` indices may have changed).

This is a relatively expensive operation (tens of milliseconds) and happens only on pack load, not per frame.

> **First concrete consumer — the Workshop override layer (Spec 40, Phase A, shipped 2026-06-04).**
> The per-asset appearance-override path (`override_registry.rs`) is the first real
> implementation of this §3.2 mechanism. Authored 16×16 reskins of existing
> blocks/mobs are **appended as extra layers** to the block texture array
> (`Renderer::rebuild_block_textures`, which regenerates the stock layers then
> uploads the override buffers at `texture_count() + i`), and an
> `(asset, face) → layer` map (built by `OverrideRegistry::rebuild_layers`,
> content-addressed so identical faces share a layer) is consulted at the two
> render seams **before** the asset's default texture: the block mesher
> (`mesh.rs::greedy_face`) and the entity vertex builder
> (`entity_model.rs::build_part_vertices`). Empty registry ⇒ no appended layers ⇒
> byte-identical render. On override change the caller re-meshes loaded chunks
> (step 7 above); entity faces resolve per-build so need no re-mesh.

### 3.3 Texture Slots for Plugin-Added Blocks

Plugins register block types with a texture name. During atlas rebuild, the atlas builder collects texture names from:

1. The base game's built-in block definitions.
2. All loaded plugins' block definitions.
3. The active resource pack's texture directory (which may override any of the above).

Layer indices are assigned in sorted-name order for determinism. The mapping is stored in a `HashMap<String, u8>` (or `u16` if more than 256 textures are needed). Plugins do not need to know their layer index; they reference textures by name, and the engine resolves the index at atlas build time.

### 3.3a The built-in look (AS BUILT 2026-12, The Look)

The block tiles players see by default are hand-drawn, not procedural. The style is
**Cider Hill**: apple-green turf drawn as low clumps, cinnamon earth, honey oak, worn grey
stone, with four tones per material (recess, body, plane, accent) and no single-pixel
noise. The owner and the tester chose it on 2026-12-15 from three directions rendered in
the engine, taking Sea Glass's cobblestone design (recoloured) and Sunprint's birch bark.
The style bible (palettes, drawing rules) is kept with the art sources in the private repo.

- **Where:** `assets/look/<key>.png` for any texture key (`blocks/`, `item/`, `entity/`,
  `decor/`, `paint/`; exact 16 x 16 RGBA; plants and items cut out, alpha 0 or 255), compiled
  in by `look_art::TILES` (include_bytes, so the web build carries them with no fetch). The
  list is generated, sorted, by `tools/look/list-tiles.py` (run it after adding art; a test
  fails if a file is not listed or names no layer). A key with no file keeps its
  procedural tile.
  `look_art::apply` lays them over the procedural set inside `texture_registry::base_textures`
  (native and web), before any texture pack, through the same `apply_pack_layers` a pack uses,
  so a pack still overrides any tile it names.
- **Variants:** grass top, dirt, stone, sand, gravel, snow, sandstone, pure deepslate and
  cobblestone have drawn variants (`blocks/grass_top_b..d`, `dirt_b..c`, `stone_b..c` in
  layers 23 to 29; `sand_b..c`, `gravel_b..c`, `snow_b`, `sandstone_b`, `pure_deepslate_b..c`,
  `cobblestone_b` in 546 to 554). Each family's variants are consecutive, so the shader's
  table is one small switch, `variant_run` (base layer to first variant and count), and
  `variant_layer` picks the base or one variant per block from a hash of the block's own cell
  (`floor(world_pos - normal * 0.5)`), so a field shows no repeat grid and greedy quads stay
  whole (no mesh or triangle cost). `look_art::VARIANTS` is the data; a test holds the
  shader's cases to it. Procedurally (classic look) each variant layer is a copy of its base
  tile, so nothing varies.
- **The full inventory (2026-12-15):** the atlas grew from 512 to 640 layers
  (`texture_gen::FULL_LAYER_START` 512, `FULL_LAYER_COUNT` 128; the JS pre-flight floor in
  `webgpu-check.js`, `webgpu-probe.js` and `auth.js` is 640; devices report 2048 on phones,
  browsers and desktops, and 128 more 16 x 16 layers are about 128 KB). Every block that
  borrowed another block's tile has its own: limestone, marble, granite and slate (their
  slabs, stairs and walls share them), hay bale and bone block (top and side), amethyst,
  obsidian, cobbled deepslate, lava, the worn path's top, sugarcane, sugar beet, beetroot,
  pumpkin and its stem, the berry bush, the blighted crop, a sapling per tree, the machines
  that drew planks, logs, furnace or iron (crafting table side, mill, oven, aging rack, bee
  hive, piston and sticky piston, village bell, hopper, Hearth, Bloomery, Gas Works, Stone
  Mill, Gate Arch, Commons Stone and Shelf, Keystone, Cornerstone), and per wood a door top,
  a door bottom and a trapdoor (`block::DOOR_TILES`; a door's upper half draws the top tile
  on every face, the lower half the bottom tile, `mesh::shaped_tex`). The piston's face is
  its top, as before. Layers 66, 72, 78, 104, 205 and 206 (retired fillers and the 104
  placeholder) were reused first, then 512 to 601, then 602 for the Great Works Ribbon
  (`blocks/ribbon`, a cut-out cross tile; it drew the red banner), then 603 to 610 for the
  Wind Turbine's rotor quarters (drawn by `turbine_art` in both looks, so not in
  `CLASSIC`) and 611 to 613 for the Sawmill's top and side and the Bloomery's top, then 614
  for the turbine's parked rotor (`blocks/wind_turbine_rotor_parked`, also drawn by
  `turbine_art` in both looks); 615 to 639 are free (`_free/<n>`, grey fillers). A player's pack made before these layers keeps
  its pictures meaning what they meant (`texture_registry::with_legacy_aliases`, native and
  web, never the built-in look): unless it names the new key, the Sawmill takes its
  `oak_log_top` and `oak_log_side`, the Bloomery's top its `furnace_top`, and its
  `blocks/windmill` and `windmill_turning` (the old rotor, a 16-unit picture on a 1.25-block
  quad, hub at unit 7.5) are laid into the 32-unit rotor at the same size round the same hub
  and split into its quarters; the same pictures still show the turbine as an item. Cut-out art (clear pixels) belongs only on cut-out,
  transparent and plant paths: on an opaque cube, shaped piece or mob box a clear pixel
  shows black, and `no_opaque_surface_draws_a_built_in_tile_with_clear_pixels` names any
  block or mob that would. New `TEX_*` constants are taken by key at compile time
  (`texture_registry::layer_of`), so they cannot drift from the key list. `look_art::CLASSIC`
  names each new key's old source: procedurally the new layer is that tile (a copy, or baked
  as the shader used to tint it, see the blight and deepslate in §7.5a), so the classic look
  is unchanged; in the built-in look a key with no file yet shows its source's drawn tile.
  The drift classes (§4.7d) keep the four stones and the worn path in the rock class, as
  when they drew stone and dirt.
- **Ores as overlays** (owner, 2026-12-15: "the ore has the same pattern"): coal, iron,
  copper, diamond, nitre, magnesium and brimstone are drawn as the cell's own stone variant
  plus one of four transparent nugget overlays, turned by quarter turns, both picked from the
  cell hash (`sample_block`, `ore_overlay_first` in `shader.wgsl`; `look_art::ORE_OVERLAYS`).
  Overlay layers: 48-63 (coal, iron, copper, diamond), 89-92 (nitre), 150-153 (magnesium),
  201-204 (brimstone), all former retired fillers; keys `blocks/<ore>_overlay_1..4`. The
  ore's own layer stays a whole tile for items, icons and the map. Procedurally (classic)
  each overlay is a copy of the opaque ore tile, so the classic look shows its plain ore.
  Deepslate ores use their drawn whole tiles without turning (no free layers for their own
  overlays; sharing the stone ores' overlays would break the classic look).
- **Classic look:** a graphics setting (`classic_look`, personal, off, not part of any
  preset; `AXENSTAX_CLASSIC_LOOK=1` for tools) keeps the procedural tiles. Switching rebuilds
  the atlas in place (`Renderer::rebuild_block_textures`); no chunk is re-meshed. BRIDGE:
  remove one release after the new look ships.
- **Water keeps its fixed colour** (§4.7b): the shader takes only the water tile's
  brightness, by the owner's 2026-12-10 ask for clear blue water.
- **Shading on top of the tiles** (second pass, 2026-12-15; in both looks, as it is shading):
  a slow colour drift over world x/z on plants, leaves, ground and rock (§4.7d), a warm sun
  and cool shade at the same noon luminance, golden at dawn and dusk (§4.7), and a height
  haze that fades far low ground sooner than far peaks, outdoors only (§5.5).
- **Judging changes:** the fixed picture set (`game_harness_look_shots`: Millrace start, a
  gorge stream, a forest edge, a torch-lit cave, a village at dusk, the Railway Station, a
  track yard with every track shape, at Potato and High) is shot before and after every look
  change. The same run (High only) shoots the galleries (`look_gallery.rs`): `gallery-1..N`
  (every registered block once, in id order, rows of 16 on a stone floor in open sky at
  noon, plants on soil, doors with both halves, fluids walled in glass), `crops` (every crop
  family's stages in order, one family a row), `mobs` (every mob still, facing +x, in
  stepped rows of eight seen from the side) and `items.png` (every `item/` layer at 4x with
  its key, drawn on the CPU), each with an `-index.txt` naming what stands where.

### 3.4 Animated Textures

Some blocks (water, lava, fire, portal) have animated textures. These are handled as follows:

- An animated texture is a vertical strip PNG: width = `tile_size`, height = `tile_size * frame_count`.
- A metadata file (`textures/blocks/water.png.mcmeta` or similar JSON sidecar) declares frame duration and optional per-frame durations.
- The atlas allocates one layer per animated texture (using the first frame).
- Each frame, the renderer updates the animated layers by copying the appropriate frame's pixel data into the texture layer via `queue.write_texture()`.
- With texture arrays, this is a single-layer update, not a full atlas rebuild.
- Animation tick is driven by game time, not wall clock, so animations pause when the game pauses.

Maximum animated textures: 32 (to bound per-frame upload cost). Each update at 16x16 is 1 KB; at 64x64 it is 16 KB. 32 animated textures at 64x64 = 512 KB/frame, well within budget.

> **Implemented 2026-06-18 (texture-pack P5).** A pack ships an animated texture
> as a vertical strip `<key>.png` (height = `frame_width · frame_count`) plus a
> `<key>.png.anim` JSON sidecar (`frame_time` ticks/frame, optional explicit
> `frames: [{index, time}]`, `interpolate` parsed but nearest-frame for v1). The
> pure core is `texture_anim.rs` (`AnimMeta::parse`, `frame_count`,
> `slice_vertical_strip`, `build_schedule`, `AnimatedTexture::frame_index_at`);
> the native pack loader is `texture_registry::collect_pack_animations(dir,
> atlas_res)` (slices + scales frames to the atlas resolution, frame 0 also
> seeds the static base layer via `decode_pack_dir`). The renderer retains the
> `block_texture` handle and runs `advance_animated_textures()` at the top of
> `render()`, uploading only the layers whose frame changed — one
> `write_texture` each, capped at `MAX_ANIMATED_TEXTURES = 32`. The animation
> clock is the world `tick_counter` (set per frame via `set_anim_clock`), so
> animation advances with simulation and **freezes when the game is paused**, as
> required above. WASM packs feed the same `AnimatedTexture`s via the P4 fetch
> path. A pack with no `.anim` sidecars supplies no animations.
>
> **Bounds (the 2026-12 security review, B5).** A pack's PNGs are decoded through `image_bounds` (at most 8192
> pixels wide, 320 MiB a decode, PNG, JPEG, WebP or GIF only; `decode_strip` lets an animated strip be up to
> `MAX_STRIP_FRAMES` (64) times 8192 tall, so an HD pack's strip such as 512 x 16384 animates instead of falling
> back to stock; a file taller than 8192 that is not an animated strip is skipped). The strip's frame count and frame memory are judged from its header before
> anything is sliced or scaled (`texture_registry::anim_frames_fit`): at most `MAX_ANIM_FRAMES = 64` frames, and at
> most `MAX_ANIM_FRAME_BYTES = 64 MiB` of frames at the atlas resolution across the pack. A strip past either is
> not animated (its texture keeps the first frame) and the pack still loads, so a bad pack can never stop the game
> launching.

**Working water wheels.** When any local eye comes within 28 blocks of a
turning Water Wheel, the stock 16×16 face at layer 507 animates. The same
live-block probe serves sound and captions (Spec 05). One paddle crosses
the face every 17 simulation ticks. Eight strokes take 6.8 s at 20 Hz,
matching the average pace of the audio loop. Starting audio later need
not align its first tap with a particular frame. The hub and rim stay fixed.

Two stock faces turn. The classic look's procedural face redraws its eight
paddles round the axle (17 positions, one a tick). The built-in look's face
(`look/blocks/water_wheel_turning.png`) is a different picture, so before
2026-12 it was taken for a pack's own face and never turned: the default look
had still paddles. Now `renderer::wheel` recognises it too and draws its wheel
in that tile's own four colours at each angle (a rim, four spokes with bright
paddle ends, a square hub), under the tile's water and inside its housing,
which stay put; four spokes repeat every quarter turn, so 34 positions, one a
tick, keep the same pace. Both sets are precomputed with the still face. A
step changes one layer and its mip chain once, shared across all views,
including more distant turning blocks. A paused clock holds the picture.
Leaving range, stopping the last nearby wheel or selecting Reduce motion
restores the still cue. The idle block (506) never changes. Any other turning
face, an animated replacement, a larger atlas tile or all 32 pack animation
slots in use leaves the pack in control.

**Working wind turbines (2026-12).** The Wind Turbine (the Windmill before
2026-12; blocks 318 and 319) is a shaped block (`BlockShape::Turbine`,
`turbine_shape`), not a cube: a tall slim pale mast on a small dark foot up the
middle of the cell, a short nacelle near the top with a white nose, and a rotor
of three long cream blades with red tips in a vertical plane just in front of
it. In block pixels: the foot 5 wide, the mast 2.25 then 1.5 wide (and half a
pixel deeper front to back, 2.75 then 2, so side on it is not a sliver), the nacelle
4.5 long and 2 high, the hub at 14.25 and the blades about 11 long, so the
rotor stands about half a block above the cell and a few pixels past its sides
(it is drawn, not collided: the block still collides, stands, stacks and is
clicked as a whole cell). The body is five cuboids meshed by the shaped path
into the opaque terrain, each showing a plain window of the iron block's tile
(pale steel mast, mid steel nacelle, dark foot, white nose).

The rotor is one 32 x 32 cut-out picture (`turbine_art`) at one texel to a
block pixel, so the blades are drawn at the scale of the blocks round them. The
atlas keeps it as four 16 x 16 quarters with layers of their own,
`blocks/wind_turbine_rotor_0..3` (603 to 606, still) and
`blocks/wind_turbine_rotor_turning_0..3` (607 to 610), procedural in both looks
(no PNG). The mesher hangs each quarter on a quad facing out and one back to
back with it (eight quads, 32 vertices a turbine), leaving out the picture's
3-texel clear margin, in the chunk's cutout bucket: the real sky shows between
the blades, it depth tests like any cut-out, and from behind a player sees the
rotor's mirror image. Under a solid block (the cell straight above; a roof two
blocks up leaves the rotor in the open) the rotor would stand through that block
(`turbine_shape::rotor_shows`), so the turbine draws its **parked rotor** instead
(`turbine_shape::parked_quads`): the three blades folded down, the middle one
hanging straight in front of the mast and the outer two splayed a little and
swept back along its sides, cream with their red tips low, round a small steel
collar on the nose. It is one 16 x 16 tile of its own, layer 614
(`blocks/wind_turbine_rotor_parked`, `turbine_art::parked`: one 3 x 11 blade and
a 4 x 4 collar, at one texel to a block pixel), hung on eight quads (each blade
and the collar facing out and back to back), 32 vertices as before, and every
corner is inside the turbine's own cell, under its top. It never turns, so the
blade cycler below never writes it. Only the look changes: a roofed turbine
still turns nothing (`power::windmill_is_exposed`), and the 318/319 swap and
the power rules do not look at the rotor. A pack may draw the parked tile under
its key; a pack that draws only its own rotor keeps it in the open. A chunk's culling box reaches one block past its
16-block cube (`camera::chunk_cull_box`, `CHUNK_CULL_PAD`), so a rotor hanging
over a chunk's top or side is not culled while it is on screen. The blades are rasterised by coverage (a pixel is blade
when half of it is) with a spine down each blade made 4-connected, so a blade
never breaks into pixels that touch only at a corner: each has a straight
leading edge, a broad root, a pale-steel trailing edge and one unbroken red tip,
round a steel collar with a warm boss (`every_rotor_is_a_clean_cut_out_with_three_whole_blades`
holds every frame to one connected rotor and three red tips). The rotor looks
back at the player who placed it: the meta keeps the power device's facing (the
way the player looked, `placement_meta::device_facing`), carried by the 318/319
swap and by Plans; a turbine with no side facing faces south. `transparent`
(like every shaped solid) so light passes the mast; the wind and power rules are
unchanged.

The block's side layer (509 still, 510 turning, `blocks/windmill*`) is the whole
turbine front on, 16 x 16: rotor, two-pixel mast and dark steel foot
(`turbine_art::item_sprite`; turning, its blades a turn on and leaning). It is
the framed item (`item_model::block_look`) and the Trials cards'
picture (`trials_diorama::Shape::Turbine` draws it standing on its cell). The
inventory, hand and ground item show the same design as an icon (`icons-src/blocks.py`,
patched with `generate.py --patch 318 319`). The procedural tiles and the
built-in look's `blocks/windmill*.png` are the same pictures (a test holds the
PNGs to the painter). While anyone plays and Reduce motion is off, the four
turning rotor layers cycle 12 frames across a third of a turn, one every 2
simulation ticks (a whole turn in 3.6 s), written by `renderer::turbine` with
their mip chains: at most forty 16×16 writes a second, shared by every turning
turbine in every view, so the cost does not grow with the number of turbines or
change with the graphics preset. A paused clock holds the frame; Reduce motion
or leaving play restores the resting face (blades a twelfth of a turn on, each
tip trailing a pale wake). The still rotor never changes. A pack that draws any
turning rotor quarter differently, animates one of them, uses a larger atlas
tile or fills all 32 pack animation slots stays in control. A pack's own
`blocks/windmill*` picture is the turbine's item and card look.

### 3.5 Mip-Mapping Strategy

Mipmaps are generated at atlas build time:

- **Texture arrays**: standard `generate_mipmaps` via a compute shader or CPU-side downscale, per layer. Each layer has independent mipmaps, so no cross-texture bleeding.
- **Atlas sheet**: mipmaps are generated with `tile_size / 2` padding around each tile to prevent bleeding at lower mip levels. Alternatively, mip levels below the individual tile size are clamped (e.g., for 16x16 tiles, only mip level 0 is generated for the atlas sheet; the sampler uses `mip_lod_clamp` to prevent sampling below level 0).

Mip level count = `floor(log2(tile_size)) + 1`. For 16x16: 5 levels (16, 8, 4, 2, 1). For 64x64: 7 levels.

The sampler uses `FilterMode::Linear` for both min and mag, and `FilterMode::Linear` for mipmap interpolation (trilinear filtering).

> **As shipped (2026-09-06, Spec 39 A6 — `game/engine/src/mipmap.rs`).** The array
> path above is what exists; the sheet path does not. Two deliberate departures
> from this section: (1) **`mag_filter` stays `Nearest`** — trilinear
> magnification blurs the pixel art on the block you are standing next to, so
> only `min_filter` + `mipmap_filter` go Linear, and anisotropy is therefore not
> requested (wgpu needs all three filters Linear for `anisotropy_clamp > 1`).
> (2) The downscale is a **CPU** box filter, alpha-weighted and in linear space,
> so cut-out textures (leaves, glass, rails) don't bleed the colour of transparent
> texels — no compute shader, and the same code runs on WebGPU. The whole thing is
> behind the opt-in `mipmaps` Graphics dial; with it off the array is
> `mip_level_count: 1` and the sampler is Nearest throughout. See §9.4b.

> **Known issue (2026-11-12).** With mipmaps on, a small cube that shows only a
> window of its texture still minifies from the whole layer: at a distance the
> torch's flame-and-handle window (§4.7, Fixed 2026-11-12) blends in the dark
> background round it (Nearest mag, Linear min and mip). Not fixed; a cropped
> torch layer or a per-window mip clamp would cure it.

---

## 4. Lighting & Shadows

### 4.1 Light Value Model

Each block position stores two light values, each 0--15 (4 bits):

- **Sky light**: propagated downward from the sky. Full value (15) for blocks with unobstructed vertical path to the sky; attenuates by 1 per block of horizontal spread, and is reduced by opaque blocks.
- **Block light**: emitted by light-emitting blocks (torches, lava, glowstone). Propagates omnidirectionally, attenuating by 1 per block.

World simulation propagates the two levels. The terrain mesher samples both at the
cell just outside each visible face. With Smooth lighting off the levels are constant
across a merged quad. With it on each corner carries its own pair (§4.3).

### 4.2 Light Value Packing in Vertices

`mesh::Vertex` carries the two channels as separate `f32` attributes,
`light` (block light, location 4) and `sky_light` (location 5), each `level / 15`.
A `light` above 1.5 is the emissive sentinel (`Vertex::EMISSIVE`, 2.0).
Corner shading is a separate multiplier in §4.4. §4.7 gives the fragment rule.

**Non-terrain light consumers (2026-07-05, deferred-lists wave):** the sky/block split is
consumed by every visible surface, not just chunk meshes —
- **Entities** (mobs, dropped items, projectiles, carts, rigs) sample
  `World::light_channels_at` once per entity at build time (mid-body cell) and bake the
  two channels into their verts; the GlowSquid and Satoshi's amulet carry the emissive
  sentinel instead.
- **Player avatars** are lit by the same rule (§4.7), with the channels moved because
  their `light` channel is the fade-dither alpha:
  `entity_model::set_avatar_light(verts, (block, sky), sky_brightness)` puts sky already
  scaled by the day's brightness in `sky_light` (`fs_avatar` does not multiply it by
  `sun.w` again) and the block level, rounded to 0..15, in **bits 20..23 of
  `tex_layer`**. `fs_avatar` samples the skin layer from the low 16 bits
  (`AVATAR_LAYER_MASK` 0xFFFF; skin layers run 0..7, the last one the preview layer) and
  reads the level as `(tex_layer >> 20u) & 0xFu` (precedent: the fast-leaf flag in
  bit 16, §2.2). Only `avatar_pipeline` draws these verts. `push_skin_quad` defaults
  (`sky_light` 1.0, no block bits) give the sky term alone, so preview, thumbnail and
  Workshop avatar feeders render as before unless a call site dims them.
- **First-person viewmodel** (arm + held item) samples at the eye cell. Its camera
  uniform pins `sun.w` to 1.0, so the sky channel is scaled by the frame's sky
  brightness on the CPU: the arm through `set_avatar_light`, the held item as
  `(block, sky × sky_brightness)`.
- **Every feeder passes real channels.** Under §4.7 a final brightness in `light` with
  `sky_light` 0 renders as torchlight (warm, not sun-shaded, as bright at midnight as at
  noon). Rails and cables carry `(block, sky)` (they used to put `max(block, sky)` in the
  block channel), and the Workshop's block and mob working copies carry `(0, 1)` (lit like
  open ground).
- **Plant + micro instances** carry split channels (`PlantInstance.sky` attr 6,
  `MicroInstance.sky` attr 10) instead of the old combined bake-time snapshot; the
  small-cube and face-decal emitters bake both channels; emission always rides BLOCK.
- The `--shot-3p` harness includes a night-dim smoke (midnight frame must darken and the
  test avatar must stop reading bright).

### 4.3 Smooth Lighting (Per-Vertex Light Interpolation)

**As built, 15 December 2026** (`mesh/smooth_light.rs`). Smooth lighting bakes a
block-light and a sky-light value into each corner of an opaque terrain face, so
light fades into corners, under overhangs and at the foot of walls. The shader
already interpolates `light` and `sky_light` across a triangle, so there is no new
pass and no shader cost. It is local to the display like contact shading (§9.2).

`LightField` copies the section's light and the one-cell shell into an 18³ array in
the occlusion cache layout (§4.4), only when the setting is on. Shell cells read the
same chunks as `World::block_light_at` and `World::sky_light_at`, with the same
fallback for a missing section (block 0, sky 15), so a seam face reads the next
section's light exactly as the flat path does for the cell in front.

For each corner of a visible face, take the cell in front `o` and its two steps
`t1`, `t2` in the face plane towards that corner:

```text
samples = o, always
        + o+t1 if it is open, + o+t2 if it is open
        + o+t1+t2 if it is open and o+t1 or o+t2 is open
stored  = sum * 12 / count, per channel (an exact integer 0..180; 12 is the LCM of 1..4)
vertex  = stored / 180
```

"Open" is the occlusion cache's rule: a cell that would hide a cube face (classified
`Solid` or `Plain`) is left out of the mean, never counted as dark, so a wall does
not darken a floor that is fully lit beside it. When both sides are closed the
diagonal is left out too: light does not leak round a closed corner. A floor under
an overhang still darkens towards the wall because the sky light there is lower.

The four (block, sky) pairs are in the greedy merge key beside the contact counts,
so only cells with identical corner light merge; a uniformly lit area still merges
into one large quad and emits exactly the flat values (`v * 12 / 180 == v / 15` in
`f32`). The diagonal joins the brighter pair, judged by both effects:
`dark = 18 * count - max(block, sky)` per vertex (one contact step, a tenth off, is
weighed as about one and a half light levels), and `[0,1,3, 1,2,3]` is emitted when
`dark[0] + dark[2] > dark[1] + dark[3]`. With equal light this is the §4.4 rule.

Only the opaque greedy pass is smoothed. Water, transparent blocks (glass, cutout
leaves), shaped pieces, small cubes, plants, decals and micro-models keep one light
value per face or instance. With the setting off the mesher is byte for byte the flat
mesher (`smooth_light_off_is_byte_identical_to_the_flat_mesher` hashes a busy section
against values taken before smooth light existed).

Smooth lighting samples the sections touching an edit along an edge and at a corner,
as contact shading does, so `BlockRegistry::samples_neighbours` (contact shading OR
smooth lighting) decides the stream batch's diagonal columns, the seam remesh after an
edit, `/we` halos, falling-block seams, lent remeshes and the remesh of neighbours of
a discarded column (§2.6, §2.7).

**Review.** `mesh::smooth_light` tests cover the open field (cell values, same quad
count), the floor under an overhang, the closed corner, the section seam and the
byte-identical off path. The ignored `millrace_smooth_light_mesh_cost` test sits
beside the contact shading one (§4.4) and reports the same line for smooth light
alone against the flat mesher.

### 4.4 Ambient Occlusion (AO)

**Contact shading** softens inside corners where opaque terrain meets. It is local
to the display (§9.2). Nothing is written to world data or sent to another player.

`mesh/occlusion.rs` classifies a section and a one-cell shell into a temporary
18³ array shared by all six face passes. The centre and six adjacent slabs suffice
with shading off. Enabling shading adds the edges and corners, for at most 27
section lookups for occupancy. Missing sections are open. Evicted blocks follow
the ordinary read-through rule without restoring a column. Interior light samples
come straight from the current section. Seam samples keep the existing world light
fallbacks. An empty section returns before the cache is filled.

Only full opaque cubes cast and receive contact shading. Water, transparent blocks,
shaped pieces, micro-models and Workshop-hidden cells leave the samples open.
Fast leaves and light-emitting cubes can still hide an adjacent face but neither
cast nor receive contact shading. Disabled shading skips the corner samples.

For each visible face, take the eight neighbours around the centre of the outward
plane. For each corner, read its two sides and the diagonal in that plane.

```text
side_a, side_b, diagonal = 1 for a shading cube, 0 otherwise
count = 3 if both sides are occupied, else side_a + side_b + diagonal
contact = 1.0 - 0.1 * count
```

Counts 0, 1, 2 and 3 produce multipliers 1.0, 0.9, 0.8 and 0.7. The gentler curve
limits the loss of contrast in dim doorways. The vertex shader passes
`contact` for perspective-correct interpolation at output location 6. Plants
and micro-models explicitly supply 1.0. The fragment shader applies it after
the existing light calculation and before the emissive mix (§4.7).

Counts follow emitted vertex order on every face. Split along the brighter pair.
If `count[0] + count[2] > count[1] + count[3]`, emit `[0,1,3, 1,2,3]`.
Otherwise keep `[0,1,2, 0,2,3]`. Both splits preserve winding and UV orientation.
The four counts in the merge key keep a straight wall's shaded strip as one quad
when the block and lighting match.

**Review.** The `mesh::occlusion` tests cover winding, lighting, edit and eviction
seams and merge counts. Run the ignored `millrace_contact_shading_mesh_cost` test
alone in release mode. It compares the same lit 3×3 Millrace site with a loaded
border, reports medians of nine alternating CPU measurements and counts opaque
triangles and deferred stream builds. Review increases above 25% CPU per section
or 50% opaque triangles on this fixture. Timing varies by device and should be checked alongside
frame pacing on the route. The inline streaming budget stays fixed. For visual review
set `AXENSTAX_VALLEY_SHOTS` to a private output directory and run the ignored
`game_harness_millrace_contact_shading` test. Compare both views at the steps,
the bothy doorway and the fire after dark, including the legibility of the floor.

### 4.5 Day/Night Cycle

The sky light contribution is modulated by a global `sky_brightness` uniform (0.0--1.0) driven by the in-game time of day:

```wgsl
let effective_sky = sky_light * u_sky_brightness;
let effective_block = block_light;
let total_light = max(effective_sky, effective_block);

// Apply light curve (gamma-like)
let light_factor = pow(total_light, 1.4);

frag_colour = texture_colour * light_factor * ao_factor;
```

At midnight, `sky_brightness` drops to approximately 0.15 (moonlight), making torch-lit areas (block light) visually dominant.

> **As built (2026-11-12).** `sky_brightness` is `sun.w` from `camera::compute_sun`: 1.0 at
> noon, about 0.15 at sunset, 0.05 at midnight (its clamp), and up to 1.15 during a
> lightning flash. It scales the **sky channel only**; block light has no time input. There
> is no `pow` light curve. The maximum is taken per colour channel after each channel
> has been coloured and shaded, before contact shading. The formula is in
> §4.7, with the fix that made block light time-independent (Fixed 2026-11-12).

### 4.6 Dynamic Shadows (Tier High, Optional)

On Tier High, a single cascaded shadow map is rendered from the sun's direction:

- **Shadow pass**: render opaque chunk geometry into a `Depth32Float` texture from the sun's orthographic projection.
- **World pass**: sample the shadow map to determine whether a fragment is in shadow. Apply a `shadow_factor` (0.3 in shadow, 1.0 in light) to the sky light contribution only.
- **Cascade count**: 2 cascades (near: 0--32 blocks, far: 32--128 blocks). Each cascade is a 1024x1024 region of the 2048x2048 shadow map.
- **PCF softening**: 4-sample Percentage Closer Filtering for soft shadow edges.

Shadow mapping is off by default and enabled via a settings toggle. It is never available on Base tier or WASM targets (due to GPU memory and fill-rate constraints).

### 4.7 Light Blending in the Fragment Shader

As built, the terrain's `fs_main` never discards (a cut-out leaf texel in the opaque pass is
filled instead, §2.2; item sprites cut out in `fs_main_cutout`, §7.5a).

**As built: one light rule (`shader.wgsl` `world_light`, CPU twin and tests
`world_light.rs`, 2026-11-12).** Every lit world surface uses it: `fs_main` (chunk opaque,
micro-models) and `fs_main_cutout` (the same body, `shade_block`, plus the item-sprite
cutout: entities, the first-person held item, framed sprites; §7.5a), `fs_plant`, `fs_transparent`,
`fs_decal`, `fs_avatar`, and the block half of `fs_water`. With `n` the face normal,
`b = sun.w` (§4.5), `sun` the normalised sun direction, and the vertex channels `block`
(`Vertex.light`) and `sky` (`Vertex.sky_light`), each 0..1:

```text
sky_shade(n) = (0.12, 0.13, 0.18) + (0.2845, 0.2905, 0.3111)·b + key(sun)·b·max(n·sun, 0)·0.6
key(sun)     = mix((1.0508, 0.9773, 0.7776), (1.2077, 0.942, 0.6642), 1 − smoothstep(0.05, 0.35, sun.y))
               while the sun is the light; the moon's (1.0, 0.98, 0.9) at night (warm sun, below)
sky_term     = sky_shade(n) · clamp(sky·b, 0.08, 1)
block_term   = (1.0, 0.9, 0.7) · min(block, 1) · face(n)
face(n)      = top 1.0, bottom 0.5, north/south 0.8, east/west 0.6 (Minecraft's fixed shade);
               other normals mix these by the squares of their components; a zero normal is 1.0
light        = max(sky_term, block_term), per colour channel, branch-free
dominance    = clamp((luma(block_term) − luma(sky_shade(n))·clamp(sky·b, 0, 1)) / max(luma(block_term), 0.0001), 0, 1)
tone(t)      = mix(t, luma(t), 0.35 · dominance)                      (torch tone, below)
colour       = tone(texture) · light · contact → emissive mix → bloom grade → fog → user brightness
```

- **Torch tone (The Look, 2026-12-15).** Under a torch or lantern at dusk or night, saturated
  textures went acid green: the block term is a warm colour times a saturated green. Real
  firelight is warm and low in saturation, so where the block term outshines the sky's own
  light the texture colour is pulled towards its own luminance (`LUMA` = 0.2126, 0.7152,
  0.0722) tinted amber (`TORCH_AMBER` = 1.22, 0.98, 0.64, itself of luminance about 1, so
  brightness holds) before lighting: 45% (`TORCH_DESATURATE`) where block light is all there
  is, falling linearly to 0 where the sky's light is as bright, and 0 with no block light at
  all. Torchlit grass and stone now glow warm amber. (The first version, 35% towards plain
  grey, read milky mint-grey in blind round 3.) The sky side leaves out the 0.08 cave floor, so a covered
  torchlit room has the same tone at noon and midnight, and every face with no block light
  (daylight, moonlight, a dark cave) is exactly as before. `fs_main`/`fs_main_cutout`
  (`shade_block`), `fs_plant`, `fs_decal` and `fs_transparent` take it; `fs_water` (a fixed
  tint, §4.7b) and `fs_avatar` (skins) do not. Each call passes the same `carried_block(...)`
  as the rule (a pure call; its loop is empty unless someone carries a light).
- **Warm sun, cool shade (The Look, 2026-12-15, second pass, revised after blind look
  round 4).** Sunlit faces lean warm and shaded faces lean gently cool, so form reads from
  colour as well as brightness, with noon no brighter or darker. `SUN_COLOUR` is (1.0, 0.93,
  0.74) scaled to the luminance of the old (1.0, 0.98, 0.9) (0.9785): (1.0508, 0.9773, 0.7776).
  `SKY_AMBIENT_DAY` is the neutral (0.29, 0.29, 0.30) moved three tenths of the way to
  (0.27, 0.29, 0.335), (0.284, 0.29, 0.3105), scaled to the neutral's luminance (0.2907):
  (0.2845, 0.2905, 0.3111). Every face takes the same ambient, leaves included. Only the hue of
  the two terms moves, so nothing gets darker. **The measured target** (CPU twin test
  `sunlit_grass_reads_warmer_than_before_and_shade_only_gently_cooler`), against the rule at
  a58ee336 (ambient (0.29, 0.29, 0.30), sun (1.0, 0.98, 0.9)), on grass in the open (sky 1)
  at the look harness's morning (9000) and noon (12000): the top face and the side face turned
  most to the sun are at least 4% redder over blue (measured: top +5.7% and +8.2%, sun side
  +6.6% and +5.0%), the luminance of each within 1% (it is unchanged); a face turned from
  the sun is at most 4% bluer over red (+3.3% and +3.7%). A low sun turns golden: its colour
  mixes towards `SUN_LOW` = (1.0, 0.78, 0.55) scaled to the sun's luminance, (1.2077, 0.942,
  0.6642), by `1 − smoothstep(0.05, 0.35, y)` of the unit light direction, so dawn and dusk
  faces glow without brightening. Night is untouched: while the moon is the light (the sign
  bit of the clarity in `cam_up.w`, `camera::Sky::apply`; the bit, so a clarity of −0 still
  counts) the key light is `MOON_COLOUR` (1.0, 0.98, 0.9), the old sun colour, never golden.
  The night ambient is unchanged. History: the ambient gain was (0.28, 0.29, 0.32) until
  earlier on 2026-12-15, when shade read blue, then the neutral (0.29, 0.29, 0.30). The first
  version of this pass set the sun at (1.0, 0.94, 0.78) and the ambient at the whole shift,
  (0.2716, 0.2917, 0.337), with leaves on a half-shift ambient of their own
  (`SKY_AMBIENT_DAY_LEAF`, `ambient_day`); a blind look round read it cooler than before,
  not warmer (lit grass less yellow, shaded stone and earth bluer), so the sun was warmed and
  the ambient shift cut for every face. (Even half the whole shift lets a face turned from the
  noon sun go 6% bluer over red, past the 4% allowed, hence three tenths.)

- **Contact.** `shade_block` multiplies by the interpolated corner factor (§4.4).
  The factor is 1 on all other surfaces and when the option is off.
- **Emissive.** A vertex with `light > 1.5` (`Vertex::EMISSIVE` = 2.0: a torch's own faces,
  Satoshi's amulet, the GlowSquid) draws `mix(lit, texture, 0.85)` in `fs_main`.
- **Sky-only and unlit terms before contact shading are unchanged** from the rule before 2026-11-12 (equal within
  float rounding). A `world_light` test pins this at times 12000, 19000 and 0.
- **`fs_avatar`** takes `sky_light` as already scaled by `b` and the block level from
  `tex_layer` bits 20..23 (§4.2).
- **`fs_water`** (since 2026-12-11, §4.7b): `WATER_COLOUR · ripple · light`, the full rule with
  both channels. (Until then: `texture · (0.3, 0.5, 0.9) · max((0.3 + 0.7·b)·0.08, block_term)`,
  which read no sky channel.)
- **`fs_decal`** uses the same rule as the wall under it. Wallpaper and blueprints therefore
  take the sun-and-ambient face shade too: in daylight they darken to match their wall,
  where they used to read brighter than it.
- **Feeder contract.** Every vertex carries its real `(block, sky)` (§4.2). Something lit
  like open ground passes `(0, 1)`.
- **Not built from the design above:** AO, shadows, the `pow` curve, and a `step`-picked
  light colour (a hard pick seams where the two channels cross; the per-channel max blends).
- **Tests** (`world_light`): block light gives the same colour at noon and midnight on all six
  faces at level 14; with no block light the rule equals the old one at 12000, 19000 and 0;
  a floor beside a torch shows at least 0.7 linear luma of its texture at midnight; the avatar
  bits round-trip; torchlit grass at dusk and midnight loses saturation, gains red on green and
  keeps its luma; the tone leaves every face with no block light, and a noon top face by a
  torch, untouched; a covered torchlit room has one tone at noon and midnight; noon luminance of
  `sky_shade` on all six faces is within 1% of the rule before the warm sun; at noon a face turned to
  the sun has red over blue and a shaded face blue over red, both further than before; lit
  grass at morning and noon is at least 4% redder over blue than at a58ee336 on the top and
  sun-facing side at the same luminance, and shade at most 4% bluer over red; a low sun's
  colour turns golden at constant luminance and the moon's never changes; a drift guard checks that
  `shader.wgsl` carries the same constants and tone, that four fragment paths call it, and
  that no fragment function keeps the old merged form.

**As built: carried light, the point lights and the light rule's one added input (off-hand
plan slice 4, 2026-11-13; Spec 05 §4.7).** A light a player holds in either hand lights the
world round them without touching the voxel light arrays. The camera uniform gains
`carried: [vec4; 9]` (`CameraUniform::carried`, 144 bytes; the uniform is 1360): element 0 holds
the count in `x` and the three seasonal phases in `yzw` (§2.2a).
Elements 1 to 8 hold up to **eight** lights as `(world x, y, z, level 0..15)`,
the nearest to the camera first (`carried_light::nearest`). Every uniform built by hand has
`CARRIED_LIGHTS_OFF` (count 0), and so does the viewmodel pass, whose `world_pos` is view
space: a first-person hand is lit on the CPU instead, its block channel raised to
`carried_light::viewmodel_block_level` before `set_avatar_light` and `apply_light_channels`:
the max of the voxel block level at the eye, the viewport's own selected carried lights (the very
list packed into its camera uniform, so another player's torch lights your arms and held item as it
lights the terrain beside them, evaluated at the eye by `world_light::carried_block`, the world's
rule) and your own hands (`viewmodel_level`, the brighter hand's level less 0.7 block). The one light rule gains one input before it
runs, in every fragment function that lights a world surface (`fs_main` through `shade_block`,
`fs_plant`, `fs_decal`, `fs_transparent`, `fs_avatar` and the block half of `fs_water`):

```text
carried(p)   = max over the lights of  max(level - |p - light|, 0) / 15      (one level per block)
block        = max(vertex block light, carried(p))
light        = max(sky_term, block_term(n, block))        (unchanged)
```

So terrain, mobs, avatars, dropped items and the first-person hand all take it, a surface already
lit brighter keeps its colour (a max, never a sum), and the emissive sentinel (> 1.5) still wins.
It is the same one rule: warm colour, the fixed per-face shade, no time input. `world_light::carried_block`
is the CPU twin and the drift guard checks the WGSL constants (`CARRIED_MAX` 8, `CARRIED_LEVELS` 15)
and that every call site goes through it. **Sources** (`carried_light.rs`): each hand that holds a
light is one light where that hand holds the item: the avatar's own hand anchor (`entity_model::avatar_hand_anchor`, the
classic arm: 0.375 out to its side, 0.70 up from the feet) carried about the shoulder by the item's
hold-pose lift, as the drawn item is (`entity_model::avatar_held_point`: a held torch's sprite arm
stands forward by `SPRITE_ARM_RAISE`, a hanging lantern's body is a handle's height below its fist;
the resting pose, so the light does not bob with the walk cycle; fixed 0.2.42, when the torch grip
moved forward and the light had stayed at the bare anchor 0.75 behind the drawn torch) placed by the avatar's own transform
(`entity_model::avatar_world_point`: the state's yaw plus the builder's quarter turn, then the feet; one
copy of that convention, which the held-item vertices use too), lowered with a crouching body, for every local slot and every peer's `PlayerState` (`held_*`, `off_*`: nothing new on the
wire); a block gives its `light_emission`, a Sparkler 12 and a Flare 15. **Cost and limits.** Per
fragment a count-guarded loop of at most eight distance tests (zero in the usual case); no remesh,
no BFS, no simulation effect; the uniform stays far under WebGPU's 64 KiB. There is no occlusion
and no facing test, so a carried light can glow faintly through a thin wall (accepted), and the
cap means a ninth, farther light is simply not drawn. The lantern's own look is §5.10.

> **Fixed 2026-11-12 (torch light).** At night a torch barely lit its surroundings, and the
> torch itself showed as a dark stick. There were four causes:
> 1. **Torch UV window.** The torch's small cube sampled its texture from the (0, 0) corner
>    (u 0..0.2, v 0..0.6), which in `texture_gen::gen_torch` is the dark background. It now
>    shows columns 7..9 of its art (`mesh.rs` `TORCH_UVS`): the sides run rows 3..16 from the
>    flame's tip to the handle's foot, the top shows the hot core (rows 4..6) and the bottom
>    the handle's foot (rows 14..16). Each window is inset 0.02 texel against bleed under
>    nearest sampling, and columns 6 and 9 (background beside the handle) are left out.
> 2. **Self-lit torch.** Its faces carry the emissive sentinel (`Vertex::EMISSIVE`), so the
>    flame keeps its colour at night and before the light pass reaches its cell. Sky light
>    still rides its own channel.
> 3. **Block light scaled by the sun.** The old rule merged the channels first,
>    `max(block, sky · sun.w)`, then multiplied the merged value by `sky_shade`. At midnight
>    that shade's luma is about 0.15, so a stone floor beside a torch showed about 0.13 of its
>    texture colour in linear terms. With its own time-independent term the same floor shows
>    about 0.79 (13/15 × luma(1.0, 0.9, 0.7)).
> 4. **Small-cube UVs.** Every small cube used the corner window, so other art-drawn small
>    cubes were wrong as well. A cuboid now takes one UV rect per face group (`mesh.rs`
>    `emit_cuboid` with `CubeUvs { top, bottom, x_sides, z_sides }`; `shaped_cuboid_uvs`
>    picks it per shape). A button and a pressure plate are `anchored`: each face shows the
>    part of the art under it, so the button shows its raised pad, the plate its bevel on all
>    four edges, and side art is the right way up. The lever's handle stub shows texels
>    7..9 × 7..9, which are wood (it showed the grey plate). A framed block in an item frame
>    shows its whole texture on every face; it had shown the top-left quarter, so a framed
>    torch was a black cube. Slabs, stairs, walls, doors, campfire smoke and the other tiling
>    textures keep the corner window bit for bit.
>
> Under the new rule, feeders that had put a final brightness in the block channel would
> have read as torchlight, so they now pass real channels: rails and cables, the first-person
> held item, the Workshop's working copies, the GlowSquid (now emissive) and avatars (§4.2).
> The regression tests are `test_integration/torch_render.rs` (the texels each small-cube
> face shows) and `world_light` (above).

**Known issues (2026-11-12).**
- ~~**`fs_water` reads no sky channel.**~~ Fixed 2026-12-11 (§4.7b): by day water was the 0.08
  floor times its tint, a near-black film at 65 % alpha that darkened the seabed instead of
  reading as water.
- **Particles** carry no split channels and dim by their own night factor (§7.6), which also
  dims torch-lit particles at night.
- **Measuring.** Textures and the render target are `Rgba8UnormSrgb`, so "fraction of
  texture colour" means linear values: decode a captured PNG to linear before comparing.
- **WebGPU (Dawn)** output can only be judged in a browser; `check.sh` opens none by default.

---

### 4.7b The water look (2026-12-11)

**Why.** Playtest 2026-12-10: water was too hard to see. The cause was `fs_water` reading no sky
channel (§4.7 known issues): open water by day was its texture × (0.3, 0.5, 0.9) × 0.08, near
black, drawn at alpha 0.65, so a lake read as a darkened seabed, not as blue water; and under
water the scene took a dark multiply (0.4, 0.6, 0.9) and a fog only some surfaces had (the water
surface seen from below, glass and the sky took none).

**As built.** The numbers live in one block of `shader.wgsl` ("The water look"); the CPU twin and
its tests are `water_look.rs`, which checks those lines word for word:

| Constant | Value | Meaning |
|---|---|---|
| `WATER_COLOUR` | linear (0.0497, 0.1812, 0.7758) | the surface colour: Minecraft's default water tint #3F76E4 |
| `WATER_TEX_LUMA` | 0.139 | the generated water texture's mean linear luminance |
| `WATER_ALPHA` | 0.72 | how much of what is behind the surface it hides |
| `UNDERWATER_FOG_COLOUR` | linear (0.02, 0.1, 0.35) | the fog when the camera is under water, by day |
| `UNDERWATER_FOG_START` / `_END` | 2 / 40 blocks | where it starts and where it is whole |
| `UNDERWATER_NIGHT` | 0.2 | the share of the day fog colour kept at night |
| `UNDERWATER_TINT` | (0.45, 0.7, 1.0) | the tint on everything seen from under water, before the fog |

- **Surface** (`fs_water`): `WATER_COLOUR · (luma(texel) / WATER_TEX_LUMA) · world_light(n, carried
  block, sky)`, then bloom grade, then fog, at `WATER_ALPHA`. The colour is the constant; the
  texture only ripples it (its luminance over its mean), so a resource-pack water texture, grey
  or blue, gives the same blue. It is lit by the one light rule (§4.7) with both channels, so it
  is a clear blue by day, dark at night and torch-lit by a torch. Over a sand seabed it reads
  blue with the sand showing through.
- **Fog above water**: the water's own nearer pair (`fog.zw`, §5.5) into `sky_horizon()`, as the
  land fades (it used to fade into a fixed pale blue).
- **Under water** (bit 0 of `camera_pos.w`, `VIEW_UNDERWATER`): every lit world surface (`fs_main`/`fs_main_cutout` through
  `shade_block`, `fs_plant`, `fs_avatar`, `fs_transparent`) goes through `world_fog`, and the water
  surface seen from below through `underwater_fog`: `mix(colour · UNDERWATER_TINT, fog colour,
  clamp((d − 2) / 38))`; the sky is the whole fog colour. So near things keep their colours with a
  blue cast and fade into one blue by 40 blocks.
- **Tests** (`water_look`): the texture constant matches the generated texture; noon water from
  above is blue first, then green, and more than 10× the old blue; the four side faces are blue;
  water over sand is blue and lets the sand through; the underwater fog is blue, thickens with
  distance and is whole at 40, and is never black at night; the shader carries the constants and
  has no old literal left. `world_light`'s drift guard checks the water takes the light rule.
- **Shots** (GPU harness, `#[ignore]`d): `test_game_harness/tests/water_shots.rs` builds a walled
  basin (shallow and deep halves, marker blocks on the floor) and shoots it at noon from above,
  from the shore, and from under the surface across and up (`WATER_SHOTS_OUT=<dir> cargo test
  --lib -- --ignored game_harness_water_shots`).
- **Not built:** depth-based absorption (deep water reads deeper only through the darker seabed
  under it), surface reflections, waves, the post-process waviness of §9.4, and biome water
  colours (one colour everywhere).

### 4.7c Lighthouse glass at night

`lighthouse_light::Scene` draws a steady warm band on the exposed outer glass faces of a raised
Lighthouse (Spec 05 §16.13). The projecting gallery can hide the Lantern itself from the road.
The light is brightest on the glass facing the viewer and falls away towards the roof and sill.
A missing pane has no light. An opaque shutter between lamp and pane cuts that pane's light.

- Use the viewport's render eye, frustum, current chunk draw range and terrain fog. Skip submerged eyes.
  A clear line from the eye to the front of the lamp room must stay in loaded columns. The glass must
  be present in a section with a transparent mesh. The existing depth-tested Signal Lamp pass occludes
  the faces against terrain. No HUD projection, particle setting, additional world light or terrain edits.
- Use the natural sky brightness for the effective world time, before lightning. The signal fades in
  from brightness 0.22 to 0.10 and holds steady through the night. Its strength fades from full at 17
  blocks to zero at 7 on approach, and falls to zero over the last 8 blocks of the Work's range.
  Multiply by the clear fraction of the view's ordinary terrain fog.
- Consider at most the four nearest candidate rooms per viewport for sight lines and glass, breaking
  ties by lamp cell. At most two sides face the eye, each seven panes across and four high. Reuse
  the per-viewport CPU and GPU buffers and draw all these faces in one batch. Clear the vertex list
  every frame, including by day, when joining and when changing worlds.
- `lighthouse_light::tests` checks the bundled Plans from the four roads, obstruction, loading, fog,
  the two sizes, daylight, live views and a native save round trip. The ignored
  `game_harness_lighthouse_shots` uses `AXENSTAX_LIGHTHOUSE_SHOTS` as an opt-in directory for a
  4:3 night and day comparison, including a pixel check in fog with particles off.

### 4.7d Colour drift by position (The Look, 2026-12-15)

Big fields read as one flat colour. A slow colour field over world x/z gives a meadow or a
forest broad patches, warmer here, cooler there, never a per-block speckle. It is shading,
not tiles, so the classic look keeps it. CPU twin and tests: `world_light/drift.rs`, which
checks the shader's lines word for word.

- **The field** (`drift` in `shader.wgsl`): value noise from integer hashing
  (`drift_hash`, the cell-hash multipliers on a 2-D lattice, -1..1 from the low 16 bits) on a
  48-block lattice (`DRIFT_CELL`), smoothstep bilinear, plus a second octave on 19 blocks
  (`DRIFT_CELL_FINE`, its own salt) at half weight, the sum divided by 1.5, so -1..1. It is read
  at the fragment's world x/z, so it never moves with the camera. **Zero-mean** (revised after
  blind look round 4, where the plain value noise averaged a little negative over the views
  and the field read cooler on the whole): a lattice point's value (`drift_value`) is the
  hash of its 2 x 2 block, negated on the block's odd diagonal (`(x ^ z) & 1`), so every row
  pair and column pair of a block cancels and a 512-block patch averages to zero within a
  hundredth of the field's range in both octaves.
- **Plants and leaves** (grass top and its variants, grass side, tall grass and its two tufts,
  every leaves layer: oak, rubber, birch, spruce, jungle, acacia, dark oak) gain
  `d · DRIFT_GREEN · texel.g`, `DRIFT_GREEN` = (0.045, 0.02, -0.02) (blue -0.035 until the
  round-4 revision): +d a warmer yellow-green,
  −d a cooler blue-green. Weighting by the texel's own green (as `canopy_colour` weights its
  season shift) keeps browns, the grass side's earth and flowers almost still. It goes on
  before the canopy season shift.
- **Ground and rock** (dirt and its variants, stone and its variants, sand, gravel, snow,
  sandstone) change brightness only, `· (1 + d · 0.04)` (`DRIFT_ROCK`), with the field read
  1000 blocks along x (`DRIFT_ROCK_OFFSET`) so rock and grass patches don't line up.
- **Everything else** is unchanged: planks, cobblestone and other built blocks, ore nuggets,
  water, items and avatars.
- **Where.** `drift_tint(texel, layer, xz)` runs in `sample_block` on the block's own texel,
  before an ore's nuggets are laid over it (an ore's stone is classed as stone, so it matches
  the stone round it and the nuggets stay as drawn), so `fs_main` and `fs_transparent` (fancy
  leaves) both take it; `fs_plant` takes it for tall grass. `fs_main_cutout` (items, entities)
  samples on its own and takes none. The Fast-leaves hole fill is not drifted.
- **Presets (15 December 2026).** On from Medium up, off on Potato and Low (the Colour drift
  setting, `GraphicsSettings::colour_drift`, §9.2; no menu switch). The phone A/B of the
  light-and-colour pass put the cost here: on a Pixel 8 at Low, 56.4 to 55.4 fps and late
  frames 6.3% to 7.4-9.2%; on a OnePlus 8T at Low, GPU busy 63% to 74%. The height haze
  (three smoothsteps) and the warm sun (constants) cost nothing measurable and stay on every
  preset. The flag rides in `camera_pos.w` as bit 1 (`camera::VIEW_COLOUR_DRIFT`; bit 0 is
  the under-water flag, `VIEW_UNDERWATER`), written as a whole number by
  `camera::view_flags` and read back with `u32(camera.camera_pos.w)`, so it needs no new
  binding. Off, `drift_tint` returns the texel at once on that uniform branch, so `fs_main`,
  `fs_transparent` and `fs_plant` run none of the hashes (not a multiply by zero). Paths that
  set no flags (menus, previews, the view-model pass) have it off.
- **Cost.** Branch-free within a draw where it is on: one field evaluation a fragment
  (eight integer hashes and three mixes), its x offset picked by class; the class is one
  bit-mask test for layers below 32 (`DRIFT_PLANT_LOW` 0x0380010C, `DRIFT_ROCK_LOW`
  0x3C007023) and five compares for the plant layers above. No texture reads or layers, and
  no uniform but the flag in `camera_pos.w`.
- **Tests** (`world_light::drift`): the hash averages to about 0 and the field stays in -1..1;
  each 2 x 2 block of lattice points sums to zero; the mean blue (and every channel) of a
  512-block grass patch, every block sampled, moves under 0.2% at six places from the origin
  to 40,000 blocks out;
  the mean colour of a 2048-block patch of grass, leaves and stone moves under 0.5% per
  channel; neighbouring blocks differ by under 0.5% in luminance and under 0.005 in any linear
  channel; blocks 48 apart can differ by more than 1.2 in drift (most of its -1..1 range); rock
  changes brightness only and other layers never drift; the classes equal the listed layers
  for every layer up to 1023, and every atlas key with "grass" or ending "_leaves" is a plant.

## 5. View Distance & LOD

### 5.1 Render Distance

Render distance is measured in chunks (16 blocks). The setting controls a radius around the camera.

**IMPLEMENTED (Spec 39, 2026-06-03).** Render distance is now a runtime dial on
the `GraphicsSettings` struct (`graphics_settings.rs`) — see §9. It was previously
a hardcoded `const RENDER_DISTANCE: i32 = 10` **duplicated** in `main.rs` and
`server.rs`; both consts were removed and unified into the single struct field
(client side reads `GameState.graphics.render_distance`; server side reads
`GameServer.render_distance`). The implemented preset distances are:

| Quality Preset | Render Distance (chunks) | Approx. Block Radius | Target Hardware |
|----------------|--------------------------|----------------------|-----------------|
| Potato | 4 | 64 | Weakest integrated GPU / WASM on low-end |
| Low | 5 | 80 | Integrated GPU / WASM |
| Medium | 7 | 112 | Mid-range |
| High | 10 | 160 | **Default — today's look.** Discrete GPU |
| Ultra | 14 | 224 | High-end discrete GPU |

Allowed dial range is 4–16 chunks (clamped on load). A frame-time-driven "auto"
mode (see 10.3) remains future work.

### 5.2 Frustum Culling

**IMPLEMENTED (Spec 39 Phase 2, 2026-06-03).** Before submitting a chunk for
drawing, its AABB (axis-aligned bounding box) is tested against the 6 planes of
the view frustum. Chunks entirely outside the frustum are skipped. This is a
CPU-side test performed per frame.

The frustum is computed from the view-projection matrix using the Gribb-Hartmann
plane extraction method, in `camera.rs`:

- `Frustum::from_view_proj(Mat4)` extracts the 6 inward-pointing planes via
  `Mat4::row(i)`. **wgpu/D3D clip convention** (`0 ≤ z ≤ w`, since the engine
  renders with `Mat4::perspective_rh`): the near plane is `row2`, not
  `row3 + row2` (the OpenGL form). Other planes are `row3 ± row{0,1}` and the
  far plane is `row3 − row2`.
- `frustum_contains_aabb(&planes, min, max)` is the pure test, using the
  "p-vertex" optimisation (tests only the AABB corner furthest along each plane
  normal). Conservative: never culls a partially-visible box. Unit-tested
  (front/behind/side/far/straddle + rotation).

Applied in `renderer.rs::render_world_viewport` to the **opaque chunk, instanced
plant, and water** draw loops (each chunk's AABB is its 16-block cube derived
from the `(cx,cy,cz)` map key). The per-player view-proj is cached CPU-side in
`PlayerGpuResources.last_view_proj` by `update_camera`. Per-frame draw/cull
counts (`DrawStats`) are surfaced in the **F3 overlay** ("Draws: N (culled M / T)")
— they drop sharply when the camera faces a wall, making the win visible.

> **AS-BUILT (Perf B2, 2026-10-24) -- round range and entity culling.**
> *Draw range.* `camera::chunk_in_draw_range` is a circle on column indices
> measured from the camera's column centre: a column is drawn when
> `dx^2 + dz^2 <= (render_distance + 1)^2` (`camera::column_in_round_range`,
> exact in `i64`; `i32::MAX` = no limit), in place of the old square (49 of 81
> columns at radius 4, about 72% at 10, tending to pi/4).
> *Streaming.* `chunk_stream::StreamAnchor` carries `round`. A client's OWN
> players anchor round at `round_load_columns(rd)`, which is the draw radius
> `rd + 1`: columns load when `dx^2 + dz^2 <= (rd + 1)^2`, so the draw circle
> always covers the load circle. (Review fix S1: at radius `rd` the nearest
> unloaded ground on a diagonal, seen from a column corner, was 45..236 blocks
> away against a fog end of 64..256, about half fogged. At `rd + 1` it is on
> the axes beyond the fog end and on a diagonal within about 7 blocks of it,
> at least 78% fogged; the test `the_load_and_draw_range_lie_beyond_the_fog_on_
> the_diagonals` pins both. The circle still loads about 14% fewer columns than
> the square at rd 10.) A column unloads past `(r + 1.5)^2`
> (`round_beyond_unload_reach`, in integers `4(dx^2 + dz^2) > (2r + 3)^2`); a
> column in that band is neither loaded nor let go. (Review fix S2: the first
> margin of one column was shorter than a diagonal step, sqrt 2, so pacing over
> a column corner unloaded and reloaded 2..8 columns each crossing; 1.5 covers
> a step in any of the eight directions, tested for every radius up to 24.)
> `begin_load`'s queue and the void-column repair scan use the same circle.
> Everything the server shapes stays square: a lent joiner's sim block and
> respawn ring, the dedicated server's streamer, and a JOINED client's own
> anchors (its pushed columns are the server's square, and
> `ChunkIntake::keeps_near_server_body` keeps its square `UNLOAD_HYSTERESIS`).
> The chunk push, interest radii and `entity_broadcast` radii are unchanged.
> *Entities.* `entity_model::build_entity_model_vertices_culled` skips a mob
> before any vertex is baked when its bounding sphere (hitbox-based, generous:
> `1.5 * max(width, height) + 2`) is wholly beyond the draw range
> (`(render_distance + 1) * 16` blocks from the RENDER camera,
> `EntityCull::for_camera`: the camera uniform's `camera_pos`, the point chunks
> are drawn from, not the player's head; review fix S6, so a Director camera
> flown to a far joiner still shows the mobs there) or wholly outside this
> viewport's frustum (`Frustum::contains_sphere`, per player, so split-screen
> viewports cull against their own cameras). Never culled: a ridden mount
> (`Ridden`), any mob within 4 blocks of the render camera, and the player's own avatar,
> the held viewmodel and remote-player avatars (they do not go through this
> builder). No setting. Carts, item entities and projectiles are not culled yet.

### 5.3 Occlusion Culling (Optional, Future)

For dense underground scenes, many chunks are occluded by terrain even though they are inside the frustum. Two strategies are considered for future implementation:

1. **Software rasterisation pre-pass.** Rasterise chunk bounding boxes on the CPU into a low-res (64x64) depth buffer. Skip chunks whose bounding boxes are fully behind existing depth. This is simple to implement and effective for caves.
2. **GPU occlusion queries.** Use `wgpu::Features::PIPELINE_STATISTICS_QUERY` (if available) to issue conditional rendering. Higher implementation complexity; deferred to a later milestone.

Neither occlusion culling strategy is required for the initial implementation. Frustum culling alone is sufficient for outdoor scenes.

### 5.4 Level of Detail (LOD)

LOD reduces mesh density for distant chunks:

| LOD Level | Distance (chunks) | Strategy |
|-----------|--------------------|----------|
| LOD 0 | 0--8 | Full greedy mesh (all details) |
| LOD 1 | 9--16 | Greedy mesh with 2x2x2 block merging (each LOD block = 2x2x2 real blocks, majority-vote block type) |
| LOD 2 | 17--24 | 4x4x4 block merging, no AO, flat lighting |
| LOD 3 | 25+ (future) | Impostor billboards or colour-only cubes (not in initial build) |

LOD meshes are generated by the same meshing pipeline but operate on a downsampled block grid. The LOD level is determined when the chunk enters the rebuild queue. If the camera moves significantly, chunks may be re-queued at a different LOD level.

#### 5.4.0 Shaped blocks — per-block sub-cuboid geometry (F1, 2026-06-19)

Slabs, stairs and the rest of the building-detail family render **authored sub-cuboids**
rather than a full cube. `block_shape::render_cuboids(shape, meta)` returns the `[0,1]³`
boxes for a block's shape + orientation (the *same* source as its collision boxes, Spec 05
§1.4 — geometry and physics never drift). The mesher excludes shaped blocks from the greedy
pass (`block_shape::is_shaped`, exactly as it excludes micro-models) and emits each box in
`emit_non_solid_blocks` via `emit_cuboid` (independent top / side / bottom
texture layers per box, and a UV window per face group, §4.7 Fixed 2026-11-12). Orientation is read from the meta byte (Spec 02), so two adjacent
slabs of different facing stay distinct. First shapes: `STONE_SLAB`, `STONE_STAIRS`. Design:
`docs/foundations/2026-06-16-building-detail-blocks.md`.

**Wave 2c (2026-06-19).** Shapes added: `Wall`, `Button`, `Lever`, `PressurePlate`, `Sign`,
`ItemFrame` (full family). Two render wrinkles beyond the meta-driven base:
- **Connecting shapes (`Wall`, `Pane`).** The byte passed to `render_cuboids` is NOT stored
  meta but a live `CONN_*` neighbour mask the mesh path computes via
  `World::connection_mask` (`block_shape::is_connecting` gates this). A wall draws a central
  post + a 13/16 arm per connected neighbour; a pane a thin post + arms. Because the mask is
  recomputed each rebuild and `rebuild_chunk_at` already marks seam-neighbour chunks dirty,
  connection visuals refresh when an adjacent block changes — no stored state.
- **Item frames.** After the plate cuboids, a *filled* frame emits one extra small cube
  (`block_shape::item_frame_item_cube`) textured with the framed **block's** faces; non-block
  items show only on the read-on-look HUD. The framed item is read from
  `World::item_frame_at` in the mesh pass. Sign text is likewise HUD-on-look for now (baked
  in-world glyph text is later polish).

#### 5.4.0a Track meshing — steel rails on wooden sleepers (2026-12-15)

Track (block 260) and the two cables (268, 269) are the `Flat` render class: the mesher works
out each cell's shape from its four same-level neighbours (`rail::neighbour_link_mask`) and
draws it per cell in `emit_non_solid_blocks`. Nothing is stored: a neighbour's change remeshes
the cell. The owner asked (2026-12-15) for track that reads as steel on sleepers, with every
bend, T and crossroads joining. Visual only: rail logic, carts, physics, the raycast slab,
block ids, meta, save and protocol are unchanged.

- **Cables** keep the flat look (`emit_connected_rail`): double-sided quads 0.07 above the
  floor, a 0.14-wide wire, an 8-quad ribbon round a bend, a solid copper layer (446, lit 447).
  A test pins their quad counts so the track's look never changes a cable.
- **Track** (`emit_track`, `emit_track_ramp` in `mesh.rs`) has no bed: the ground shows
  between the sleepers. Every piece is a solid bar with its top and long sides (no bottom; an
  end face only where the piece ends), wound outward for the back-face-culled opaque pass, lit
  with the cell's `(block, sky)` like the flat rails were.
  - **Sleepers:** 0.06 high from the floor, 0.80 long across the line, 0.16 wide along it,
    three a block (centres at 1/6, 1/2 and 5/6 along). Layer 444 `blocks/rail_sleeper`:
    rows 0-9 on the top (u along the sleeper's length), rows 10-15 on the sides.
  - **Rails:** on the sleepers (bottom 0.06, 0.07 high, 0.07 wide), centred 0.20 each side of
    the line. Layer 445 `blocks/rail_steel`: rows 0-5 on the top (u along the rail), rows
    6-15 on the sides.
  - **Shapes:** a straight or a line end is a straight line, its rails capped where the line
    stops (a lone track at both ends). A bend (two perpendicular neighbours) is an 8-segment
    arc per rail round the shared cell corner, with three sleepers at the same fractions of
    the arc, each turned to its normal; the middle one sits 0.002 lower so overlapping tops
    never share a plane. A T keeps its through line whole and curves the branch into both of
    its ends (the bends' arcs), branch pieces 0.002 lower; a branch sleeper whose centre is
    within 0.2 of a through sleeper's is dropped, and two branch sleepers that close merge
    into one between them (their mean direction). A crossroads lays the N-S line's sleepers
    only and runs the W-E rails over them, 0.002 higher (a level crossing).
  - **Ramp** (one track one block up and over, `rail::rail_ascend_dir`): the same sizes on a
    45 degree slope, every piece keeping its upright height (a sheared bar), so its rails meet
    the flat rail at the low edge and the next step's at the high edge exactly. Three sleepers
    tilt with the slope. The low end is capped only where no track meets it.
  - **Cost:** a straight is 42 triangles a block (the flat look drew 20: a double-sided bed
    and four double-sided arms); a bend is 126.
- **Tiles:** the built-in look draws `blocks/rail_steel`, `blocks/rail_sleeper` and
  `blocks/track` (373, the item icon) from `assets/look/blocks/` (§3.3a). The classic look's
  444 is plain dark-brown wood (`texture_gen::gen_rail_sleeper`) and its 445 a flat steel
  grey; 373 stays `gen_track`. Layer 448 (`blocks/rail_base`, the old bed) is no longer
  drawn and stays so later layers keep their indices.
- **Picture set:** `track-yard` (every shape on a levelled 24 x 24 patch of seed 42, from 10
  blocks up at 45 degrees) and `track-yard-close` (2.5 blocks up along a line into the
  crossroads) in `game_harness_look_shots`.

#### 5.4.1 Micro-models — the first concrete LOD consumer (IMPLEMENTED, owner-inbox #18, 2026-06-03)

The chunk-mesh LOD table above is still future work, but **micro-models** ship the
engine's first real LOD. A micro-model is a baked sub-voxel **shell**: a block (e.g.
a statue, an ornament or a special flower) can register a `MicroModelData` (occupied `8³` or `16³` micro-voxels), which
is baked **once per type** into a greedy-merged, interior-culled `ChunkMesh` (the same
two-phase merge as §2.3, run over the micro-grid — `micro_model::bake_micro_model`,
mirrored from `mesh::greedy_face`). Pipeline (full design:
`docs/foundations/2026-06-03-build-big-micro-models.md`):

- **Bake** (`micro_model.rs`): `MicroModelData → ChunkMesh` shell. A solid interior
  contributes zero triangles; a small model bakes to a few hundred tris, paid once per
  type. Colour is "paint-with-blocks" — each micro-voxel's face takes its source
  block's `tex_side` (built from near-solid `WALLPAPER_*` colours).
- **Built-in models** (`micro_model_assets.rs`) are one-offs only: today the hand
  lantern's two shells. Common plants are not micro-models: the three wild dye
  flowers (cornflower, field poppy, buttercup) were from June 2026 and became plain
  cross plants again on 2026-12-15 (their drawn tiles, the plant sway, instanced
  like tall grass). Block ids and meta did not change, so saved worlds load as
  before. Workshop and community models keep the whole path.
- **Override table** (`micro_model_registry.rs`, a `World` field `micro_registry`):
  `block_id → BakedMicroModel`. A registered block renders its shell instead of its
  default cube/cross — render-only, block id unchanged, so saves/inventory/crafting are
  untouched. The mesher routes registered blocks in `emit_non_solid_blocks` into
  `ChunkMeshes.micro_instances` (tagged by block id) instead of the billboard `plants`.
- **Instanced draw**: one shared baked geometry per type (`Renderer::micro_geo`,
  uploaded via `sync_micro_models`) + per-chunk-per-type instance buffers
  (`micro_meshes`); **one `draw_indexed` per (chunk, type)** — same cost class as the
  plant billboards, frustum-culled per chunk. `MicroInstance` is byte-identical to
  `PlantInstance` (instance attrs at vertex **locations 5-8**, since the shell `Vertex`
  occupies 0-4). Shader `vs_micro` keeps the shell's real per-vertex normal (3D
  directional shading) where `vs_plant` forces a flat up-normal; fragment reuses `fs_main`.
- **Distance LOD** (Phase D): `camera::micro_chunk_is_near(view_proj, cx,cy,cz, dist)`
  selects per chunk by view-space forward distance (clip-`w` of the chunk centre). Within
  `Renderer::micro_lod_dist` (live = `render_distance × CHUNK_SIZE × 0.55`) the 3D shell
  draws; beyond it the chunk falls back to the cheap cross-billboard by reusing the plant
  pipeline + shared cross geometry + the same instance buffer. A pop-free cross-fade is
  deferred polish (the bloom is a touch larger as a billboard, only seen at distance).

First consumer: the three wild dye flowers (CORNFLOWER/FIELD_POPPY/BUTTERCUP) upgraded
from flat cross-billboards ("spaces in the centre") to 3D shells. The same primitive is
engine-generic for any décor block or community/Stash asset.

#### 5.4.2 Standard-skeleton rigs — authored animated assets (#19 foundation, 2026-06-19)

The animation transform already ships: `entity_model::build_part_vertices` rotates a
cuboid part about its `pivot` from a `PartPose`, and one walk sine drives the player
avatar + ~17 mob skeletons. **#19 makes the skeleton authored data and lets a rig inherit
a built-in animation set** (so casual authors never hand-keyframe). The Wave-4 foundation:
- **`skeleton.rs`** — `SkeletonPart` (a named, parentable superset of `ModelPart`),
  `Skeleton`, and the serialisable `RiggedModel`/`RiggedPart` an author builds (a standard
  skeleton + a baked #18 micro-model attached per named part). Five standard skeletons ship
  as data: **biped** (a verified transcription of `PLAYER_MODEL`), **quadruped**, **bird**,
  **fish**, **swaying-plant** (a parented segment chain). `SkeletonPart::to_model_part`
  bridges to the shipping renderer.
- **`anim_set.rs`** — `eval_anim_set(clip, t, part, is_swing) -> PartPose`, the generic,
  data-driven port of the inline walk/idle/attack/sway/jump arithmetic. A re-skinned biped
  walks with `PLAYER_MODEL`'s exact gait. `SkeletonKind::{swing_part, idle_clip}` map each
  skeleton's attack part + rest clip.

**Authoring + render BUILT 2026-06-19; shell attach + scale channel + clip picker BUILT 2026-09-06.**
`entity_model::build_rigged_vertices(rig, block_registry, micro_registry, pos, yaw, clip, t, light)`
poses each rigged part and plays the clip the author picked; rigs are world data (`World.rigs`),
persisted append-only via `WorldSave.rigs` (+ the index-aligned `WorldSave.rig_clips` side table).
The **Rig Studio** (`rig_studio_ui`, **Y** key) is the authoring UX: pick a skeleton, pick a motion
(**Walk / Idle / Bounce**), assign your held block to each named part, Spawn → a standing animated
rig in front of the player.

The touch layout (`rig_studio_ui/touch.rs`) uses the usable viewport inside
the display cut-out and system bars. **Close** and **Spawn** stay above a
scrolling list of motions, named parts and skeletons. In the local Bouncer
Trial, **Steps → Rig Studio** opens it (spec 05 §8b). Tapping a part assigns
the selected placeable block. With an empty hand the parts are disabled.
Spawn needs at least one assignment. Close and Android Back keep the draft
for a change of held block. Selecting another skeleton clears the parts.
The same editor state, clip picker and spawn action serve keyboard and
touch. A shortcut opened from Steps closes if that local Trial ends.

Each part renders one of two ways:

- **Shell (preferred).** If the part's assigned block has a **registered micro-model** (§ #18
  `MicroModelRegistry`), the part draws that block's **baked, interior-culled shell**. The shell is
  fitted **uniformly** into the skeleton part's `size` box — the tightest axis ratio wins, so the
  author's proportions survive and the shell never overflows the box — with its bounding box centred
  on the part's `origin`. The bake is **never** repeated per frame: `MicroModelRegistry::register`
  bakes once per `BlockId` and this path only reads the cached `ChunkMesh`, expanding its indices
  into the entity pipeline's plain triangle list (emitted vertex count == `mesh.indices.len()`).
  Normals are rotated with the pose so a swinging shell shades correctly.
- **Cuboid (fallback).** Any other block draws the original flat-textured box, so rigs authored
  before shell attach are unchanged.

Both paths pose through **one shared transform**, `entity_model::pose_points_about_pivot`:
squash/stretch the offsets-from-pivot (`PartPose.scale`, skipped when `[1,1,1]`) → rotate about the
pivot on X (`pose_x_rot`: the swing-arm override beats the walk cycle; a look-tracking part adds
`head_pitch`) → yaw about Y → translate. `build_part_vertices` uses the same helper, so a shell part
and a cuboid part move identically, and the identity-scale skip keeps every pre-Phase-C avatar/mob
emit byte-identical.

**Still open:** parent-chain composition for the segmented plant bend (parts pose independently
today), Phase D (animation-frame flipbook), an orbit preview, per-part pivot nudging. Design:
`docs/foundations/2026-06-03-dynamic-asset-authoring.md`.

### 5.5 Fog

Fog hides the render distance boundary and provides atmospheric depth:

```wgsl
fn fog(view_distance: f32, fog_start: f32, fog_end: f32) -> f32 {
    return clamp((view_distance - fog_start) / (fog_end - fog_start), 0.0, 1.0);
}
```

**IMPLEMENTED (Spec 39 Phase 6, 2026-06-03).** Fog distances are now a **uniform
derived from the live render distance**, fixing the disconnect bug: they were
hardcoded shader literals (`fog_start = 128`, `fog_end = 160`) that only
*coincidentally* matched render distance 10 — so the moment render distance became
a dial they would no longer track, producing hard chunk pop-in. The distances now
ride in `CameraUniform.fog` (a `vec4`): `xy` = terrain fog, `zw` = water fog. They
are computed each frame by `camera::fog_vec(render_distance)`:

- terrain `fog_end` = `render_distance * 16`, `fog_start` = `(render_distance − 2) * 16`
  (= `graphics_settings::fog_distances`).
- water fog is proportionally nearer (`×0.75` / `×0.875`), preserving the legacy
  96/140 pair at render distance 10.
- At render distance 10 this reproduces the old 128/160 (terrain) + 96/140 (water)
  exactly, so the default look is unchanged; at any other distance fog tracks the
  load edge (no pop-in).
- When the **fog dial is off**, all four distances are pushed to ~1e9 so nothing
  fades (clip at the far plane).

Applied in `fs_main`, `fs_plant`, `fs_avatar` (terrain `.xy`) and `fs_water`
(water `.zw`). The underwater fog (2/40 since 2026-12-11, §4.7b) is a constant, not
render-distance fog: it is a water visibility effect. Fog colour still matches the sky
brightness for seamless horizon blending.

**Height haze (The Look, 2026-12-15).** Distance fog alone fades a far valley and a far peak
alike. Aerial haze fades far, low ground into the fog colour sooner, so valleys read deep and
mountains stand out. In `world_fog`, on land only (never under water; the water surface keeps
its own `fog.zw` fog), and outdoors only (`sky` is the surface's own sky channel, 0..1):

```text
haze  = 0.22 · smoothstep(fog_start · 0.35, fog_end, d) · (1 − smoothstep(SEA + 4, SEA + 56, y))
             · smoothstep(0.3, 0.8, sky)
fog   = max(clamp((d − fog_start) / (fog_end − fog_start)), haze)
```

**Outdoors only** (revised after blind look round 4): in the first version (`HAZE_MAX` 0.35,
no sky factor) a cave's far end glowed pale blue-grey and competed with its torches, so the
haze now scales with `smoothstep(HAZE_SKY_FROM 0.3, HAZE_SKY_TO 0.8, sky)` and caves, rooms
and overhangs take none; `HAZE_MAX` fell to 0.22 at the same time. `world_fog(lit, pos, sky)`
takes the raw channel: `shade_block`, `fs_plant` and `fs_transparent` pass `in.sky_light`;
`fs_avatar`'s is scaled by the day on the CPU, so it passes
`min(sky_light / max(sun.w, 0.05), 1)`. The haze has no time input and the fog distances come
from the render distance alone, so it is the same share by day and at dusk (a dusk view can
still read hazier, because the horizon colour it mixes into is then bright against darker land).

`HAZE_MAX` 0.22, `HAZE_START` 0.35, `HAZE_LOW` 4, `HAZE_HIGH` 56, and `HAZE_SEA` 62, which is
`biome::SEA_LEVEL` (a test holds the two equal). It mixes into the same sky-graded
`sky_horizon()` as the land fog, so the haze matches the horizon. Its span is fog-based, so
fog off (both ends near 1e9) turns it off too. Every surface that fogs through `world_fog`
takes it: `fs_main`/`fs_main_cutout` (`shade_block`), `fs_plant`, `fs_transparent` and
`fs_avatar`; the clouds keep their own distance fade. At the High preset (128/160) the haze
starts 45 blocks out and reaches 0.22 at 160 on open ground at or below y 66, and none above
y 118. CPU twin and tests: `world_light/haze.rs` (low far ground fades sooner than a peak, near
and high ground take none, a sky channel at or below 0.3 takes none and the haze rises with
it, the haze line reads no time, fog off leaves it off, the shader lines match and the
underwater fog returns first).

### 5.5a Frame pacing & FPS cap (Spec 39 Phase 6, A3)

The render loop is decoupled from the 20 TPS sim and previously called
`request_redraw` unconditionally under `ControlFlow::Poll`, busy-spinning the CPU
on native. A software frame cap now sits at the top of `update_and_render`:
`FrameLimit::software_cap_interval` returns the per-frame budget for an explicit
cap (`Cap(30/60/120)`), and the native loop sleeps off any unused budget — which
yields the CPU and stops the spin. **VSync** is paced by the swapchain `present`
(`Renderer::set_present_mode` → `AutoVsync`); **Uncapped** maps to `AutoNoVsync`
with no software cap (deliberately unlimited); **Cap(n)** uses `AutoNoVsync` +
the software sleep. WASM is paced by `requestAnimationFrame` (the cap block is
native-only); a sub-rAF software cap on web is a later refinement.

---

### 5.10 Inventory icons

Inventory slots use original studio-lit artwork. Blocks show a three-quarter view with light from the upper left, a cool shadow on the right and a visible identifying face. A tool's cutting end, a garment's opening and a material's outline must read at 28 points on a small screen. Keep the shield's board, rim and boss visible. Wood species, tool tiers, armour materials, log seasoning and the five stages of a captured Plan each have distinct artwork.

The catalogue contains 384 blocks, 169 materials, 34 tool combinations, 21 armour combinations and five Plan appearances. The eight HUD marks are the three health states, three hunger states, the fed leaf and the armour badge. The lantern uses its block artwork. Slot frames use charcoal teal, with a brass rim and pointer for selection and a short brass line for the off-hand. Counts, focus rings, durability and armour points are drawn over the art.

**Authoring and regeneration**

1. Register the gameplay item and expose it to the inventory explorer. For a block or material add its stable numeric key and source name to `game/textures/icons-src/catalogue.txt`. Tools and armour use their type, slot and material discriminants. The Plan exposure comes from the instance.
2. Add an original SVG drawing recipe in `blocks.py`, `goods.py` or `motifs.py`, or a Blender model in `study/render_models.py`. The committed transparent model masters in `masters/` are the raster inputs. To refresh them, run Blender in background mode with `--python game/textures/icons-src/study/render_models.py -- <output-directory>` and copy the changed PNGs into `masters/`.
3. From the repository root run `python3 game/textures/icons-src/generate.py` with Pillow and CairoSVG installed. Commit the sources and the generated files in `game/engine/assets/icons/` together. The script packs 88-pixel drawings into 96-pixel cells with transparent gutters, writes the sorted key index and exports the separate 32-texel hand artwork.
   **Redrawing an icon: patch, don't rebake.** A page is one lossy WebP (quality 76), and the encoder makes whole-image choices (its segment map and token statistics), so re-encoding a page to change one icon moves every other icon on it: up to 37/255 on a texel when the Wind Turbine was redrawn (2026-12). Encoding with fewer whole-image choices did not cure it (one segment and method 2 still moved the neighbouring cells, and cost 30% more bytes), and lossless pages are three times the size, on a web bundle already over its target. So `generate.py --patch 318 319` (keys in decimal or `0x` hex) re-renders only those icons, plus any already patched, into two small lossless sheets, `inventory-patch.webp` and `held-32-patch.webp`, listed in `index.rs` as `PATCH_KEYS`, and leaves every page byte for byte as it was (the script checks the hashes). `inventory_art` and `held_art` lay the patch cells over their pages' cells as they load; `a_patch_changes_only_its_own_icons` holds every other texel of every page to the page as encoded. A full bake (`generate.py` or `--full`) is for new or removed keys: it re-encodes every page, folds the patches in, deletes the sheets, and prints each page's icons that moved more than 8/255.
4. Run the regression gate. `every_inventory_entry_and_hud_state_has_art` compares the registered explorer entries with the key index and checks every Plan and HUD state. The real GPU review fixture is `inventory_art_review_shots` and writes PNGs into `HUD_ART_SHOTS`.

The WebP pages are embedded in the executable. `inventory_art` premultiplies each page, uploads four mip levels and registers a linear minification, magnification and mip sampler with egui. `item_icon::paint_item_icon` draws the matching UV rectangle. Unknown keys and contexts without uploaded pages use the legacy painter. The chest and pack use the crafting slot painter, including the count and durability overlays. The world texture array retains its own sampler and layer budget.

## 6. Sky & Atmosphere

### 6.1 Drawing the sky

Live, postcard and headless views draw one oversized triangle per viewport
at the end of the first world pass. Use the same viewport and scissor as
terrain. Terrain uses `Less` against clear depth 1. After opaque terrain,
framed cutouts and the opaque texels of transparent solids, the sky draws
at clip Z = W = 1 with `Equal`, no depth write and no discard. This allows
early rejection behind solid blocks. Holes and partial glass still have a
background for the later colour passes. Water and particles draw afterwards.

The perspective view-projection rows give scaled right and up and unit
forward. Reconstruct rays at the triangle vertices and normalise after
interpolation. This works for zoom, split screens and free look even on
paths that supply default billboard axes. There is no extra texture,
binding, buffer, render pass or draw. The sky uses the same WGSL on web
and native.

`Renderer::update_camera` supplies the horizon in `CameraUniform.params.yzw`.
Zero RGB falls back to the existing brightness curve. The sky and land fog
use the same graded `sky_horizon()` and user brightness. The deeper blue
gradient fades to the exact fog colour at and below the horizon, where
all celestial detail disappears. A submerged eye returns the whole
underwater fog colour (§4.7b) before any celestial shading. Lightning keeps
its existing brightness and white wash, suppresses the new detail and
leaves a near-white sky white.

### 6.2 Sun, moon and stars

`camera::Sky` uses the effective world time, including day and night locks.
The old X component was proportional to the negative elevation, so the
light retraced its morning path in the afternoon. For a turn of 24,000
ticks with phase `t` in radians, use X = sin(t), Y = sin(t − π/2) /
√(1 + 0.58²), Z = 0.58 Y. The sun rises east (+X) at 6,000, crosses the
south at noon and sets west at 18,000. The moon is opposite. The visible
body lights the world. While both discs are lost in haze (absolute Y below
0.035), turn the light bearing through south to avoid an abrupt change on
walls. Keep the actual glow on the solar bearing throughout. The original
brightness curve and its 0.05 night floor, torch lighting and gameplay
checks are unchanged.

Billboard XYZ remain intact. `cam_right.w` carries the solar X component
and `cam_up.w` the clarity, positive by day and negative by night. Its
magnitude is zero for plain preview skies or full cover, plus 2.0 while
the cloud layer is on (§6.3). The vertex shader
recovers the signed height from the light's Y component. The two-degree
solar radius, soft gold halo and directional twilight glow share the same
ray. The faceted moon has a pale lit edge and a darker face, so the two
remain distinct without colour. Stars use a fixed hash on the sky's
stereographic projection with a pixel footprint for antialiasing. No
screen position, clock or camera translation enters the star pattern.

### 6.3 Cloud and cover

**The cloud layer (The Look, 2026-12-15).** With the **Clouds** setting on
(`GraphicsSettings::clouds`: Potato off, Low and up on, a file with no key
loads on, not part of preset equality) `fs_sky` draws blocky clouds. The
setting needs no new binding: `Sky::clouds` adds `CLOUDS_ON` (2.0) to the
magnitude of `cam_up.w`, keeping its day or night sign, and the shader
takes it back off (a magnitude of 1.5 or more means clouds). The game loop
sets it every frame from the live settings, so it changes with no reload.

- **Where.** A slab 4 blocks thick (`CLOUD_DEPTH`) whose underside is at
  world y 160 (`CLOUD_BASE`), or 40 blocks above the eye (`CLOUD_CLEARANCE`)
  if that is higher. A fixed height gives a walker and a climber real
  parallax and keeps the clouds about 100 blocks over sea-level ground; the
  clearance means a flyer never reaches them, so the sky pass only ever sees
  them from below. It is the sky pass, so clouds are always behind terrain.
- **Pattern.** Cells of 12 blocks (`CLOUD_CELL`). A cell is filled when the
  sum of its own hash and the hash of its 3 x 3 block of cells is under the
  threshold that fills the cover (the inverse of the sum of two uniforms),
  so about 28% of cells fill (`CLOUD_COVER`) and they gather into banks; each is drawn at
  85% (`CLOUD_OPACITY`) so a bank reads soft, not a stark sheet (blind round 3). The
  pattern drifts along +x at 0.6 blocks a second (`CLOUD_DRIFT`) by the
  shader clock (`bloom_origin.w`), which Reduce motion holds still.
- **Shape.** The ray walks up to 6 cells through the slab (a 2D cell walk
  from where it meets the underside to where it leaves the top), so a cloud
  shows its underside or a side face. Flat-shaded: sides the bright cream of
  a cloud top (#FAF5E6, a sunward side brightest, z sides a touch darker),
  undersides slightly darker (#E3E4DD); at dawn and dusk (the twilight
  weight) peach undersides (#F2B48C) and warm sides (#FBD9B5); dim and cool
  at night (down to about 0.06 to 0.1 of the day colour). Distance hazes a
  cloud into the horizon colour.
- **Far field.** A cell's projected height on screen is about
  `12 · ray.y² / height`; the layer fades out between 6 and 2 pixels of it
  (the pixel footprint `fs_sky` already takes), so far cells never alias,
  whatever the zoom, split or render scale.
- **Rain.** The weather value already in the uniform is the clarity
  (`Rain::sky_clarity`). As the cover rolls in, the cover rises towards
  80% (`CLOUD_COVER_WET`) and the faces turn grey; at full cover the layer
  fades into the overcast sky (clarity 0 draws the plain graded gradient, as
  before). The clouds are drawn after the cover fade, over the sun, moon and
  stars.
- **The banks.** The small still stepped banks below stay as the sky with
  Clouds off (Potato): the cloud layer replaces them when it is on.
- **Tests** (`camera::sky`): the setting rides in the clarity and keeps its
  sign; the shader carries the same constants; about a quarter of cells fill
  in fair weather and 80% in rain, and neighbouring cells agree more often
  than chance. `graphics_settings`: Clouds is off on Potato, on elsewhere and
  on for older files, and toggling it keeps the preset label.

Small stepped banks stand clear of one another in a low band of fair
daylight (with Clouds off). These and the stars are still, including with
Reduce motion. The sun and moon continue to follow the clock. The first frame uses the
world's actual rain window. Changes in cover fade the detail over two
seconds of presentation time, independently of shelter, audio and particle
settings. Full cover leaves the graded gradient under the existing weather
tint. The banks cast no shadows and have no effect on weather or wind.

`camera::sky` checks the full cycle, brightness and projection.
`rain::tests::sky_clarity` checks the transition with silent output.
The optional [Millrace sky views](../testing/millrace-walk.md#sky-from-the-quarry)
check the discs and stars against overcast controls.

### 6.4 Weather Effects

Weather shares the client particle pool and depth-tested billboard pass
(see “Particle framework” below). Every 0.15 s or so during rain, each local
eye emits 18 blue-white streaks on Full or 9 on Reduced. They start 7–13
blocks above the eye in a 24-block square and fall at 22 blocks/s. Ambient
snow in Snowy Tundra and Mountains has its own drifting flakes and samples
`surface_kill_y` at emission.

**Shelter.** Before each upload, `particles::ParticleSystem::tick_world`
checks the column over each streak's lower edge, including its first frame.
A drop disappears if the rain has ended or a roof cuts off the sky. This
catches tall ceilings above the emitter, new roofs above a falling drop
and thin roofs crossed in a slow frame. A sheltered player can still see
rain beyond a doorway. `rain::overhead` reads the existing column, skips
absent and empty sections and stops at the highest obstruction. Solids,
including glass, and fluids catch rain. Shaped blocks use their live
collision boxes, so an open trapdoor lets rain through its opening.

Each local player's eye gets the same column test at every detail level.
The HUD clips the overcast tint to that viewport and lightens it under cover.
On entering shelter, or when rain starts overhead, “Under cover” appears for
1.6 s even with sound muted. A submerged eye skips the cue. With particles
Off the fallback 70 screen-space streaks and “Rain” label appear only in
exposed views. With Reduce motion (§9.4a) every detail level uses a still
“Rain” label with three short marks outdoors. The tint and shelter cue
remain. Spec 05 §11.6 describes the corresponding sound.

---

## 7. Entity Rendering

**Animal presentation (2026-10-15).** `entity_model/animals.rs` supplies distinct
cat, fox, crab, reindeer, parrot, donkey and mule silhouettes through the normal
live entity mesh builder (also used by remote mobs). Cats have short muzzles and
raised tails; foxes have cream-tipped brushes; crabs have low shells, eight
walking legs, eye stalks and paired open pincers; reindeer have branched antlers;
parrots have folded wings, hooked beaks and stepped tail feathers; pack equines
have long ears, shorter legs, manes and switch tails. Existing body/head/limb
part indices remain in place for Workshop reskins; new details are appended.
The crab donor's ear and tail slots become its eye stalks and rear shell.
Facial textures on cats, foxes and equines appear on the front (-Z) only.

`texture_gen/animal_coats.rs` bakes their default markings into the existing
species coat slots: tabby stripes, fox cream trim, crab shell edging, reindeer
cream trim and bone-coloured antlers, equine pale muzzles and dark manes, and
parrot feather bands. `MobDef.color` supplies base coats. Small feline noses use
existing solid paint layers. Polar Bear now has smooth pale fur in its
existing six coat slots; Glow Squid retains its normalised donor tint. Texture
registry keys, layer addresses and the **511-layer** atlas remain
unchanged, including resource-pack overrides of the legacy `_tinted` keys.
Hitboxes, behaviour, wire/save formats, damage flashes, world lighting and baby
scale are unchanged; antlers, tails and ears are cosmetic extents.

**Full roster follow-up (2026-10-15).** `entity_model/roster/` adds ears, horns,
muzzles, tails, fleece locks, combs and joined feet to the farm animals; round
bear ears and broad muzzles; a grey wolf, spotted sandy hyena, chestnut horse
with mane and blaze, warm rabbit with pink inner ears, horned/bearded goat and
purple Nostrich. Bee wings extend sideways, with antennae and six small legs.
Squid and Glow Squid have eight animated arms, lateral eyes and mantle fins.
Fish and Shark face -Z, with connected tails trailing +Z; the shark also has
joined dorsal/pectoral fins, a pale belly, gills and a small mouth.

Villagers wear an apron; peddlers have a hood, scarf and travelling pack.
Brigands have dark hoods and face wraps; marauders have grey armour and helmets;
berserkers have broad red shoulders and a dark chest panel; knights have steel
armour, blue tabards, crests and a joined shield. These clothes and equipment
are cosmetic, not combat stats or new held-item behaviour. NPC facial textures
now point -Z to match AI movement. Cheek art has no duplicate eyes;
head crowns and rears use eye-free hair, hood or helmet materials. The cow
muzzle sits below its textured eyes, and the Nostrich neck is inset from the
chest plane to prevent coplanar flicker. Satoshi's cloak is behind him (+Z), his
amulet is on the front (-Z), and index 7 remains his only emissive part.

The original part slots retain their roles; additions follow the legacy slots.
Boots, cuffs, paws, pauldrons and the knight shield inherit their parent limb's
pivot and phase, so walking cannot separate them. Existing per-part Workshop
reskins apply in both the live mesh and mannequin. Shared solid paint materials
and the fine-grained sand surface
replace borrowed cow/sheep markings on species without dedicated coat slots.
All texture keys and layer addresses remain valid, with no pack migration or
new atlas layer; changing a cow/sheep texture in a resource pack now affects
only models still using that material. These defaults use existing paint and
neutral material keys; a pack overriding
sand also recolours the warm neutral surfaces. Species-specific per-part coats
can still be authored in Workshop.
The earlier seven bespoke models and their coat keys are unchanged.

The existing native `--screenshot` path accepts `--mob <species|satoshi>` for an
isolated grass-pad preview, with bounded `--angle`, `--zoom` (percentage), `--walk-tick`
and `--baby` controls. It spawns an in-memory entity and uses the live mesh
builder, camera, day/night shader and PNG readback; it never loads a saved world
or starts a simulation. Normal terrain/HUD screenshot defaults are unchanged.
Automated geometry, layer/pack and actual GPU captures support the visual pass;
live animal interaction acceptance is recorded separately in the player sheet.

#### Current Implementation (Step 9 — Prototype)

Entity rendering uses the chunk shader pipeline (same lighting, fog, textures) with a
separate `entity_pipeline` that has `cull_mode: None` (no back-face culling — needed
because yaw rotation flips winding on some faces).

Each mob is a list of `ModelPart` cuboids defined in `entity_model.rs`. Each part has:
origin, size, pivot, per-face texture layers (into the block texture array), animation
flag + phase. Models built as CPU-generated `Vertex` arrays each frame (same format as
chunk vertices: position, normal, tex_layer, uv).

18 procedural mob textures occupy layers 16-33 of the block texture array (generated
in `texture_gen.rs`). Walk animation rotates leg parts around pivots (X-axis, 2.5 Hz,
±0.4 rad). Yaw rotation from velocity direction.

Entities within 0.5 blocks of camera are culled. Damage flash overrides normals to
[0,1,0] for maximum brightness.

Render pass order: chunks → water → **entities** → block highlight → ghost
wireframe → crack overlay → first-person viewmodel → HUD (hotbar, hearts,
crosshair, menu overlay).

The production model format below will replace this when we need JSON-defined models,
texture sheets, and skeletal animation with bone transforms.

### 7.1 Entity Model Format

Entities (players, mobs, items) use a **block-based model format** inspired by Minecraft's entity model system:

- Models are defined as a hierarchy of **cuboid parts** (head, body, arm_left, arm_right, leg_left, leg_right for humanoids).
- Each part has: `origin`, `size` (in 1/16th-block units), `pivot` (rotation centre), `uv_offset` (into the entity texture sheet).
- Model definitions are JSON files in the resource pack: `models/entity/<entity_type>.json`.

```json
{
  "texture": "textures/entity/player.png",
  "texture_size": [64, 64],
  "bones": [
    {
      "name": "head",
      "pivot": [0, 24, 0],
      "cubes": [
        { "origin": [-4, 24, -4], "size": [8, 8, 8], "uv": [0, 0] }
      ]
    },
    {
      "name": "body",
      "pivot": [0, 24, 0],
      "cubes": [
        { "origin": [-4, 12, -2], "size": [8, 12, 4], "uv": [16, 16] }
      ]
    }
  ]
}
```

### 7.2 Entity Vertex Format

Entity vertices use the same 24-byte layout as chunk vertices but with UVs mapped to the entity's texture sheet rather than the block atlas. Entities use a separate bind group (group 2) that binds the entity texture array and a per-entity transform uniform.

### 7.3 Skeletal Animation

Each bone in the model hierarchy has a transform (translation + rotation). Animations are defined as keyframe tracks:

```json
{
  "walk": {
    "loop": true,
    "length": 1.0,
    "bones": {
      "leg_left":  { "rotation": [[0.0, [-30, 0, 0]], [0.5, [30, 0, 0]], [1.0, [-30, 0, 0]]] },
      "leg_right": { "rotation": [[0.0, [30, 0, 0]], [0.5, [-30, 0, 0]], [1.0, [30, 0, 0]]] },
      "arm_left":  { "rotation": [[0.0, [30, 0, 0]], [0.5, [-30, 0, 0]], [1.0, [30, 0, 0]]] },
      "arm_right": { "rotation": [[0.0, [-30, 0, 0]], [0.5, [30, 0, 0]], [1.0, [-30, 0, 0]]] }
    }
  }
}
```

Bone transforms are computed on the CPU each frame (per visible entity), composed into a flat array of `mat4x4<f32>`, and uploaded as a storage buffer. The vertex shader applies the bone transform:

```wgsl
@vertex
fn vs_entity(in: EntityVertex) -> EntityOutput {
    let bone_transform = u_bone_transforms[in.bone_index];
    let world_pos = u_entity_transform * bone_transform * vec4<f32>(in.position, 1.0);
    // ... project and output
}
```

### 7.4 Entity Draw Batching

Entities of the same type (same model + texture) are batched into a single draw call using instancing. The per-instance data (entity world transform, animation state) is stored in an instance buffer. Typical entity counts (< 200 visible) result in fewer than 30 draw calls for entities.

### 7.4a Player Avatars (Remote Players)

Remote players render as an **animated humanoid avatar** built from the same
block-based part model as mobs (`entity_model::player_model()` — head, body,
left arm, right arm, left leg, right leg). This replaced the earlier
placeholder stone "ghost box". The avatar mesh is assembled CPU-side each frame
by `entity_model::build_player_avatar_vertices`, driven entirely by the
authoritative `PlayerState` on the wire (see Spec 04 §4.2a):

- **Head pitch tracking** — the head part rotates to match the player's
  look-pitch (`PlayerState.pitch`), so you can see where a remote player is
  looking up/down.
- **Locomotion animation states** (`PlayerState.anim_state`): `0` idle, `1`
  walk, `2` jump. Walk drives the leg/arm swing cycle on the `animated` parts;
  idle holds neutral; jump holds a jump pose. (Crouch is **not** an anim_state —
  see flags below.)
- **Airborne legs trail the travel direction** (`entity_model::airborne_leg_angle`).
  At `anim_state == 2` both legs share one X angle, and the arms keep their lifted
  pose (-0.4). Sign convention: in the part builder a POSITIVE X angle swings a
  point below the pivot toward the avatar's FRONT (-Z in model space, world
  `(cos yaw, sin yaw)`), so the feet trail BEHIND the hips for a NEGATIVE angle.
  The angle is `-0.5 * clamp(forward_speed / 4.317, -1, 1)` rad, `forward_speed`
  being the horizontal velocity's component along the facing: travelling forwards
  puts the feet behind the hips, backwards puts them in front, sideways or
  standing leaves them straight (0). The wire carries no velocity, so the travel
  is the avatar's position change between game ticks
  (`entity_model::observed_travel`, per player index, only while `anim_state != 0`,
  reused within a tick, zero on a first sighting, a long gap or a teleport).
- **Crouch** — a transient flag (`player_flags::CROUCHING`) that applies a
  vertical dip to the whole avatar; it can combine with any locomotion state.
- **Right-arm swing on mine/place** — `player_flags::SWINGING` triggers an
  arm-swing arc via `entity_model::swing_angle` (`(1−t)·sin(πt)` profile,
  peaking at ~`0.58·SWING_PEAK`), overriding the walk cycle on the right arm.
- **Held item attached to the hand** — the avatar's equipped item (block, tool,
  or material from `PlayerState.held_kind`/`held_id`) is meshed by the shared
  `held_art::mesh` and anchored at the right hand, so other
  players see the correct item in hand.
  **The item follows its arm's effective angle:** each arm's X rotation is worked out
  once (the walk cycle, the airborne lift, the attack swing on the right arm, or
  `shield_pose::GUARD_ARM_ANGLE` while guarding; the override wins over the walk
  cycle) and both the arm part and that hand's item (main hand right, off-hand
  left) are turned about the arm's pivot by that one value. A lowered shield
  follows its forearm the same way; a raised one is placed by
  `shield_pose::avatar_transform`, which already includes the guard angle, so it
  is not turned again.

`held_art::mesh` (§7.5a) supplies both avatar hands and the first-person viewmodel. It resolves local items and wire appearances through `item_model::HeldItem`.

**Deferred / known gaps:**
- **A peer's fishing line and bobber are not drawn.** The water point of a cast and a
  "line out" flag are not on the wire (pt1124 draws only the local player's cast); a
  peer's rod keeps its baked line. Needs a protocol bump (Spec 05 "a cast line is
  drawn").
- **Name tags above avatars are not yet implemented.** A `SHOW_PLAYER_NAMETAGS`
  kill-switch + guarded TODO exist, but there is no in-world text/billboard
  facility (only the egui HUD), and the remote player's handle is not on the
  wire (`PlayerState` carries only `player_index`; the handle lives on
  `JoinRequestPacket`, never echoed in the state stream — see Spec 04 §4.2a).
  Deferred to a follow-up (likely alongside the spectator system, which also
  needs player identification). When built, the tag MUST show handle/npub,
  **never hex**.
- **No per-player skin tint** — all avatars use a single default skin; players
  are distinguished by position (and, later, name tags).

### 7.5 Item and Dropped Item Rendering

- **Held items / first-person viewmodel** (the LOCAL player's own hand): the
  local player sees their **right arm + the equipped 3D item model**, in the
  lower right of the screen (`viewmodel.rs`). This is *not* a flat textured
  quad — it is the same `player_model()` right-arm part plus the shared
  `held_art::mesh` (§7.4a, §7.5a), assembled in the arm's local space
  and transformed straight into VIEW space by `viewmodel::arm_transform`. It is
  rendered in a **depth-cleared pass drawn after the wire passes** (so the
  world's depth survives for the block-highlight outline) using an identity view
  matrix and a narrow-FOV projection (`viewmodel::viewmodel_projection`,
  `VIEWMODEL_FOV_Y` 55°, near 0.01, far 10) so the world camera's yaw/pitch
  never move the viewmodel.
  - **The slot (Minecraft-like, 2026-11-13).** The arm points away from the
    player, in toward the centre, like Minecraft's first-person arm: yawed
    `ARM_YAW_DEG` (35°) and pitched `ARM_PITCH_DEG` (91°, nearly along -z). The
    middle of its hand end (the fist) sits at `FIST_NDC` = (0.57, -0.63) of the
    viewport (lower-right quadrant), `SLOT_DEPTH` 1.57 units out at 16:9. Seen
    end-on the shoulder end is nearer the camera and well below and right of the
    fist, so it is off the screen (NDC about (1.3, -0.8) to (1.35, -1.35) at
    16:9); only the forearm and the fist show, entering from the right and bottom
    edges. A held tool, sprite (torch, sapling) or block stands **upright above
    the fist, leaning `ITEM_LEAN_DEG` (12°) in toward the centre**: a first-person
    adjustment made in `viewmodel::held_item_placement` (the item is turned back
    by the arm's rotation, lifted 0.15 to 0.2 above the fist; a sprite is centred
    on the hand, there is no sideways offset to take out), so `item_model` and the
    third-person hand are unchanged.
  - **The aspect rule.** The slot is a pure function of the viewport's aspect
    (`viewmodel::slot_depth`, `arm_slot`). The fist is placed from NDC, so it
    lands on the same spot of the screen at every aspect; but the model's size
    does not change with the aspect, so below 16:9 the slot moves deeper:
    `SLOT_DEPTH * (REF_ASPECT / aspect)^0.58` (1.57 at 16:9, 1.67 at 16:10, 1.86
    at 4:3, 3.07 at 9:16). That keeps the arm
    and a 0.6-wide sprite inside a phone-portrait viewport while the item stays
    a sixth of the screen tall or more. Wider than 16:9 keeps the 16:9 depth.
    The game loop passes the viewport's aspect to `build_viewmodel_vertices`
    and to `Renderer::update_viewmodel_camera`.
  - **Hand side and the off-hand (as built, 2026-11-13).** The slot takes a
    `HandSide`; the left hand is the same layout mirrored in x (the yaw, the lean
    and the x offset negate, the pitch does not), built from the LEFT arm part
    (`LEFT_ARM_INDEX` 2, its own skin rects) and mirrored translations and tilts,
    never a negative scale (that flips winding and normals). When the off-hand
    holds an item (`PlayerSlot.offhand`), `viewmodel::build_viewmodel_hands` adds
    the left arm and that item in the lower-left quadrant; an empty off-hand adds
    no vertices at all. The hands swing on their own timers: mining, attacking
    and a main-hand use swing the right (`local_swing`); a right-click that routes
    to the off-hand (`hands::use_hand` is `Hand::Off`; `hands::swing_hands`) swings
    the left only (`local_off_swing`). Both hands go through the same two uploads
    (skin verts, item verts). The layout tests (1) to (6) below run for both
    hands (the left's numbers are the right's with x negated), plus: with both
    hands full neither enters the centre +-5% box, the left item's centre is in
    the lower-left quadrant, and an empty off-hand yields no left vertices.
  - **The #15 guard.** #15 (2026-05) moved the first slot (+0.45, -0.32, -0.9)
    to (+0.58, -0.60, -0.9) because its shoulder sat near the centre and the
    upper arm read as "too far forward / in front of the face"; that slot
    overshot and put the fist and every held item below the bottom edge. The
    rule is: **the shoulder end of the arm never shows, and the fist and the item
    do.** `viewmodel::layout_tests` project the real vertices through
    `viewmodel_projection` at 16:9, 16:10, 4:3 and 9:16 (rest, bob 0, swing 0,
    classic and slim arm): (1) every vertex of a torch, every tool type (iron),
    stone block and oak sapling inside NDC +-0.98; (2) the item's on-screen box at least 12%
    of the viewport height (15% for the torch, tool and sapling) with its centre
    in the lower-right quadrant (x > 0.15, y < -0.15); (3) the four corners of
    the arm's hand end inside the viewport; (4) all four shoulder corners beyond
    the right or bottom edge (and a test shows this check fails for the pre-#15
    slot); (5) no arm or item triangle covers the centre +-5% of the viewport
    (+-0.10 NDC); (6) at the swing peak part of the item is still in view.
  - **Walk bob** — a sinusoidal sway (`viewmodel::BOB_AMP`) applied while
    walking, baked into the slot's y (and a quarter to x). Reduce motion
    sets just this offset to zero for both hands and the rod tip (§9.4a).
  - **Swing on use** — mine/place rotates the whole arm + item about the
    shoulder (the model's X) via `entity_model::swing_angle` (peak 0.70 rad), so
    the hand arcs up the screen and the item rises toward the vertical middle of
    the right half; at the peak it is still on screen.
  - **Empty hand** — just the bare arm/fist (no item mesh).
  - A `viewmodel::SHOW_VIEWMODEL` kill-switch disables the whole pass.
  - Feel knobs (the constants above, `BOB_AMP`, `SWING_PEAK`) were set from
    CPU projections and GPU shots (`game_harness_viewmodel_shots`, 1280x720 and
    720x1280); not yet played by the owner.
- **Dropped items** use miniature models (§7.5a). They spin about the vertical
  axis and bob gently above the ground.

### 7.5a The item model, the cutout bit and the grey blight (as built, 2026-11-12)

`item_model::block_look` classifies framed blocks and base geometry using the chunk mesher's render class. Cross billboards, flat rails and torches use the stock cutout in a frame. Full tiles and solid blocks use their world faces.

- **Floor pickups.** `entity_model::drops::append` draws local and server drops together. Tools keep both type and material. The old tier texture made every tool of a given tier look like a pickaxe. The drop now uses the complete unbitten, uncast right-hand model from `held_art::mesh`, including the torch's shaft, bindings and flame, shaped blocks, furniture, tools and the 32-texel relief of each material. Lanterns and armour retain their dedicated miniature models. A local Plan shows the print stage and a local written book shows its cover and seal. Neither is identified in the shared ground-item stream. A legacy tool tier alone gives a plain marker in that material. Invalid full payloads and unknown ids draw nothing.
- **Placement and cost.** Centre the model horizontally and lift its lowest point by `0.08 + 0.06 sin(2t)` blocks above the entity position, with `t` in seconds. Rotate positions and normals about Y by `−0.9t` radians. Ordinary cubes stay 0.2 blocks across and a detailed silhouette spans at most 0.4 blocks. Each viewport culls against its render camera before building vertices, samples both world light channels and appends directly to the entity buffer. A per-thread cache retains up to 64 drop models alongside the dedicated armour cache. Beyond 24 blocks, materials with a baked icon use one camera-facing cut-out quad of that same tile. Icons on the extra HUD page keep their models.

- **Carried items.** The first-person viewmodel and third-person avatars draw through `held_art::mesh`. The shader reads a separate 2D sheet at one texel per pixel-art step, with 32 × 32 texels per tile. Shaped blocks use their render cuboids centred in the palm. Panels show their broad faces, panes span two adjoining edges, and fittings shed their placed wall or floor offset. Short shoots sit above the knuckles. Full block faces take their colouring from the active resource pack, with finer grain and softened material boundaries at the stock resolution. The Hearth, Sawmill, Stone Mill, Bloomery, Gate Arch and Signal Lamp have individual miniature models. Materials, foliage and prints extrude the contour of their 32-texel artwork, including inner holes. A local Plan shows its development stage. The avatar wire identifies the Plan and uses the developed design.
- **Working tools.** The axe, pickaxe, hoe, sword and shovel have bevelled cutting profiles, timber shafts and wrapped grips. The axe and hoe rotate 67 degrees around the shaft. The pickaxe turns 72 degrees, with a longer tapered point towards the target and a shorter heel towards the player. In either hand the working end leads along local −Z. The shovel turns 23 degrees to show the scoop. In third person the forearm lifts 0.42 radians and the shaft crosses the palm, clearing the arm during a swing. Utility equipment, armour and shield boards use UV-mapped hand surfaces for wood, grain, binding, leather, glass or metal. Both camera views locate each tool by its handle. The bow rests on its central wrap with the string towards the player, the shears sit at the finger loops, and the drafting stamp hangs by its knob with its die down. A carried Plan uses the upright paper grip. The fishing line follows the transformed rod tip through the swing. The sighted spyglass and raised shield retain their dedicated poses. A remote tool without a type retains its tier-marker shape.
- **The Works blocks' textures (Tier 3 S3, step C1; redrawn 2026-12).** The Sawmill (382), Stone Mill (383) and
  Bloomery (384) are plain solid cubes with no model path, drawn as one family: a two-row steel band along the top
  with two copper bolts, a dark plinth along the bottom with two more, and the same dark steel shadows. Each has its
  own working face: the Sawmill an oak casing with end-grain corner posts, a toothed circular saw over a dark
  timber-feed slot, and on top two timber rails either side of a steel blade channel (`blocks/sawmill_side`,
  `blocks/sawmill_top`, 612 and 611; it drew the oak log until 2026-12, its bottom is still oak planks); the Stone
  Mill two ribbed grey rollers across its middle with cream chips in the bite, on dark blue-grey steel, and a
  recessed round feed opening on top; the Bloomery a brick furnace with an arched mouth (an ember ramp from red
  through orange to cream), a copper band and a dark ash drawer, and on top a coal-feed opening in brick
  (`blocks/bloomery_top`, 613; it drew the furnace's top). Procedurally (the classic look) the new keys copy the
  oak log and the furnace top (`look_art::CLASSIC`), as before.
- **The shield's look and poses (off-hand plan slice 5).** `ToolType::Shield` is a board of four
  planks with a grain texture with an
  iron rim round it and an iron boss on its +Z face, about 0.5 wide and 0.62 tall, centred on the
  origin: existing layers only (no layer of its own). The board lies in the
  model's X-Y plane and is symmetric, so both hands hold the same mesh; `shield_pose.rs` puts it
  where each view needs it.
  - *First person, lowered:* the leather grip and brass mounts face the holder, with the iron boss facing away.
    The palm meets the grip on the inside face (the layout specs run it for both hands at all four aspects). *Raised*
    (`shield_pose::raise_first_person`): the shield and the arm that holds it come in toward the
    middle of the view and up; the board is turned 18 degrees toward the centre and leans in 8, and
    the pair is shifted until the board's edge nearest the centre is 0.12 NDC from it and its middle
    is at -0.10 NDC high, so it covers the lower middle of the view (at least 30% of its height)
    and the crosshair's centre +-5% stays clear at every aspect. The shift is computed per aspect (a
    phone in portrait is narrow, so the same board is wider on screen); where the board is then
    shorter than 0.64 NDC on screen (a portrait view, where its outer edge is already at the screen
    edge and cannot grow wider) it is stretched taller about its middle, by at most 1.6x
    (`RAISED_MIN_HEIGHT_NDC`); the shift and the stretch are scaled by the raise's
    progress (`shield_ticks / RAISE_TICKS`), so the pose eases in over the five ticks. A raised
    shield swings no hand.
  - *Third person (the self-avatar and every peer),* in the avatar's model space (arms at +-X, the
    front toward -Z): **lowered**, worn on the outside of the forearm with the boss facing out;
    **raised** (the avatar's `GUARDING` flag, `player_flags` 0x10, with a shield in the hand
    `shield::guard_hand` names): that arm lifts forward about its shoulder by 1.25 rad
    (`shield_pose::GUARD_ARM_ANGLE`, over a swing) and the board stands in front of the hand,
    boss forward, at chest height, a little toward the body's centre line. The flag with no shield
    in either hand lifts nothing.
  - The shield in a slot uses the artwork described in §5.10.
- **The spyglass's look (pt1124, 0.2.43).** `ToolType::Spyglass` is a short brass telescope
  built like every tool (`held_tool_model`, boxes in flat colours, **no texture layer added**):
  standing along +Y, a dark eyepiece band at the bottom (`SPYGLASS_EYEPIECE_Y` = -0.305), a
  narrow draw tube, a trim ring, the wide barrel, the objective's rim and its glass on top
  (`SPYGLASS_OBJECTIVE_Y` = 0.32). Its colours are picked once by appearance, not by texel
  position (`spyglass_paints`: the nearest opaque texel to a target colour over the copper
  chest and copper cable tiles for the brass and the trim, the leather tile too for the band,
  the glass tile for the lens). The one model draws everywhere:
  - **In the hand**, the telescope uses the shared brass, trim, band and glass hand surfaces. Its slot uses the separate studio artwork in §5.10.
  - **On the ground** the hand model lies on its side at half size and moves like other pickups
    (`entity_model::drops`, local and full-payload server drops alike).
  - **Raised (third person)**: with the avatar's `SIGHTING` flag (`player_flags` 0x20) and a
    spyglass in a hand (the main hand's first), that arm comes up under the eye (1.85 rad
    forward, 0.40 rad in, the eating raise's shape: `spyglass::AVATAR_ARM_ANGLE`,
    `AVATAR_ARM_YAW`) and the spyglass lies along the look with its eyepiece at the eye on the
    hand's side, nodding with the head's pitch about the neck (`spyglass::avatar_transform`,
    0.85 of the held size). A look takes the place of a guard: `GUARDING` is not drawn with it.
  - **Looking (first person)**: the viewmodel hides (its buffers are cleared) and the lens
    covers the view (`hud_ui::paint_spyglass_lens`, drawn by `draw_spyglass_lens` on the
    viewport's egui Background layer, so the hotbar and hearts stay on top; explicit ring meshes,
    `spyglass_lens_rings`, because egui strokes a circle outside its radius): dark (8, 7, 6)
    outside a centred circle whose diameter is 0.84 of the viewport's shorter side, a soft
    shadow inside the rim, a 4 px brass rim with a thin dark outer line. The zoom is the
    camera's existing Zoom FOV (Spec 05 §3.4b). Third person draws no lens and no zoom.
- **Held materials and fishing gear.** Each material is an extruded 32-texel cutout 0.45 units wide. A carried torch is 0.6 units wide. The avatar grips these items by their foot. The fishing rod
  has a line hanging from its tip with a small red float and a hook below it, from
  the string, red-dye and iron tiles; with a line cast out (pt1124) the rod in hand
  is drawn bare (`tool_model_with(.., line_out)`, `HeldItem::line_out`, local only)
  and the line, a red-over-white bobber on the water and the fly-out are the cast's
  own, built by `fishing_view` into the viewport's entity vertices from the rod's
  tip (`held_tool_model::rod_tip_local`, carried through the avatar's hand transform
  in third person and the viewmodel placement in first); Spec 05 "a cast line is
  drawn".
- **The hand lantern's look (off-hand plan slice 4).** Block 380 is a micro-model (§7.5a's
  baked shells, `micro_model.rs`), painted from existing layers only: wallpaper-black for the
  frame, wallpaper-grey for the cap, wallpaper-yellow for the core, all flat paint layers. The
  registry holds two shells, the standing one under the block's own id and the hanging one
  (the body lifted a sixteenth on a two-sixteenth chain up to the top of the cell) under
  `lantern::HANGING_MODEL_KEY` (`0x8000 | 380`, never a block id); the mesher picks the key by
  the cell's meta bit (`lantern::model_key`) and the far-LOD billboard is the generic one, a
  half-cell footprint. In a hand (`item_model::held_item_mesh`, routed before `block_look`) it is the
  standing shell baked once, scaled 0.55 and centred on itself (about 0.45 tall), in the entity
  pass with no cut-out bit: a small model, not a sprite. A dropped one is the same model, smaller (`ItemLook::Lantern`, `lantern::DROP_SCALE` 0.45, about
  0.37 tall). It bobs and spins at the same height as the drop cube. Local and server drops share it. A framed one is still the small cube of its yellow side layer (BRIDGE: the frame has
  no model path yet). It adds no layer (a test pins `texture_count()`, 640 since §3.3a's full inventory).
- **The hand lantern's slot icon (pt1115).** A slot, the hotbar and the off-hand box draw a block's `tex_top` layer
  as its icon, and the lantern's top face is the opaque wallpaper-black lid fill, so its icon was a black square. One
  question now picks every slot's icon, `hud_icons::block_icon`: the lantern is a code-drawn icon
  (`hud_icons::lantern`: a bail over a grey cap, an iron frame round a lit yellow window, a base plate; no atlas layer),
  every other block its `tex_top` layer as before. The hotbar, the inventory window and its carried-item painter all go
  through `hud_icons::paint_block_icon`. An audit of every block's `tex_top` found no other block whose icon layer is
  one plain colour.
- **Shaped blocks' slot icons (pt1124).** A slab, stair, door, trapdoor, fence gate, wall or fence post used to show its
  base material's full tile, identical to the planks or stone it is made of. `hud_icons::block_icon` now returns
  `BlockIcon::Shaped { layer, shape }` for every block `block_shape::shape_of` reports as one of those six families
  (all 59 wood and stone variants of `building_variants`) and for the species fence posts (`block::is_fence_post`). The
  icon is the base layer's own pixels clipped to the shape (`hud_icons::icon_pieces`, unit-square rectangles; the
  texture is clipped, not squeezed): a slab the lower half, stairs the lower half plus an upper back step, a door a tall
  narrow panel with a handle, a trapdoor a thin lid with hinges, a gate two posts and two rails, a wall a tall post
  between low arms, a post a narrow post with rail stubs. A species fence post shows its **own species' planks** (the
  world builds every post from the oak layer and tints it; the icon does not need the tint). No texture layer, egui
  painting only. Panes, buttons, levers, plates, signs and snow layers still draw their face as a full tile.
- **How a held item is carried (`hold_pose.rs`, pt1115).** One hook, `hold_pose(HeldItem) -> HoldPose`
  (`Default`, `Shield`, `Hanging { handle }`, `Sprite`; it takes the block registry, which says what is a sprite), is asked by the third-person avatar (`entity_model`) and the first-person
  hands (`viewmodel`); it is keyed off the held item already on the avatar wire, so no packet, state field or save
  changes. The shield keeps its own poses (§5.10 "The shield"). The hand lantern is `Hanging` (handle height
  `lantern::HANDLE_HEIGHT`, 0.21): third person, its forearm lifts `HANGING_ARM_RAISE` (0.5 rad) on top of whatever
  the arm does (idle, walk, jump, swing), the hand carries it through that angle like any held item, but the item
  stays upright with its top bar at the fist and the body hanging below. First person, the item hangs from the fist
  (no lean) and the whole hand is raised `HANGING_FIST_RAISE_NDC` (0.30 of the half-view height) so the body is in view
  instead of off the bottom edge. A later hanging item (a pail, a bell) joins by returning `Hanging` with its own handle.
  **A sprite (a torch, a sapling, bread: `item_model::held_is_sprite`) is `Sprite`** (pt1124; the earlier fix put it
  0.25 to the outside of the fist, where in third person it floated beside the hand, in either hand): third person, the
  forearm lifts `SPRITE_ARM_RAISE` (1.06 rad: enough that even with the arm swung back in a walk the flame stands clear of the forearm) on top of whatever the arm does, the card stays upright (it does not tilt with
  the arm), centred on the fist's own column, with `SPRITE_GRIP_FRACTION` (a fifth) of its height under the fist
  (`hold_pose::sprite_grip_shift`) so the foot of a torch's stick pokes out under the hand and the flame stands
  clear in front of the forearm. The mesh is centred on the hand (`HELD_SPRITE_OFFSET` is gone); first person is
  unchanged (it never used the offset: it stands the centred card above the fist, the hand not raised).
- **Armour (as built, 2026-11-25; `armour_model.rs`).** One table of boxes per slot gives three looks that
  always agree. Colour is flat and needs no new texture layer (the array is full): each box face carries one texel of
  an existing item layer (the `held_tool_model` trick: the same uv on all four corners), and a material's three
  paints (plate, a darker trim, a lighter trim) are the opaque texels of a few item layers nearest its inventory
  swatch (`Item::color`; a test pins that they agree). **Worn:** boxes over the player's own parts, a fraction of the
  part's box on each axis pushed out by 0.03 to 0.06 (the clothes overlay is 0.03125 out on the head and 0.015625
  elsewhere, and a test pins that no plate face is within 0.01 of an overlay face, so nothing z-fights; fractions of the
  part, so the slim arm fits the same table). The helmet is a cap, back plate, cheek plates, brow and nose guard (the
  face stays open); the chestplate covers the torso and the upper arms with a shoulder cap each; the leggings both legs
  from the knee up, a darker band at each knee and a belt round the hips; the boots the feet and ankles. **Leggings
  read as two legs (playtest 2026-12-01, "chainmail leggings look like a long skirt"):** a box grows on every face, so
  each leg's plate and knee band stop short of the middle by a fraction of the leg (left leg `hi.x` 0.8 and 0.74,
  right leg `lo.x` 0.2 and 0.26), leaving their inner faces 0.02 off the centre line and a seam between the legs
  (before, both plates grew 0.03 across the centre and overlapped, and in one flat tone read as one tube); the belt
  grows 0.05 (it was 0.06, flaring past the plates: now 0.02 proud of them and 0.01 off the chestplate's 0.04, so no
  two faces share a plane), and the knee band (0.045) sits above the boots' cuff so it never shares a plane with a
  boot (`worn_leggings_leave_a_gap_between_the_legs`). Each box rides the part's own angle
  (`part_xrot`: the walk swing, the airborne lift, the attack swing, the guard, and the head's look pitch), then yaw,
  then the part's position, the transform the skin part is built with, so armour never lags a limb. It is emitted at
  the end of `build_player_avatar_vertices_travelling` into the held-item (entity pipeline) mesh, which is never
  faded: a body whose fade alpha is under 0.5 (the third-person camera pulled in) takes its armour off rather than
  leave plates floating across the view. The worn set (`SkinRenderOpts::worn`) comes from `PlayerSlot::worn_armour`
  (broken pieces are not drawn) for the local self-avatar (F5) and every local split-screen body. **Held:** a
  hand-sized model of the piece (`armour_model::held_mesh`, about 0.4 across, its open side toward the viewer) in
  first person, on the third-person hand of the own body and of every peer, through the ordinary hand placement
  (`HeldItem.armour`; a Plan is drawn as its extruded scroll, `HeldItem.plan`). **Dropped:** the same model
  at 0.7 scale (`armour_model::drop_mesh`, built once per slot and material and kept:
  `armour_model::with_drop_mesh`, whose vertices are appended turned and lifted straight into the viewport's
  buffer), bobbing and spinning like the drop cube; the old
  iron-ingot cube is gone. **Split-screen:** a seat's body is fitted to the same arm width in every viewport (`local_seats::seat_arm_model`: seat 0 wears its wardrobe's arms, the others are Classic), so a Slim player's plates are Slim in its own F5 view and in the other seat's. **Known gap (BRIDGE):** a REMOTE peer's worn armour is not drawn: it is not on the avatar
  wire (a field would be a protocol bump), so peers draw bare until `PlayerState` carries the worn set (Spec 04 §4.2a).
- **The avatar's two hands.** `entity_model::build_player_avatar_vertices_with`
  holds the main-hand item (`held_*`) at the right arm's hand anchor and the
  off-hand item (`off_*`) at the left arm's (index 2), each through the same
  swing-about-the-pivot, yaw and translate; the left arm does not swing (a remote
  peer's off-hand use is not on the wire). The own F5 avatar and every remote
  avatar share the builder, so both show both hands.
- **The framed sprite** is the block's world texture
  (`tex_top`) as a flat picture 1/16 of its width thick (`SPRITE_DEPTH`). The
  front and back show the whole icon. Each edge is one quad per run of opaque
  texels whose neighbour across that edge is transparent, and it samples that
  1-texel strip, so the sides read as thin solid edges, not a squashed
  picture. The opaque texels come from the stock textures (`texture_gen`,
  alpha >= 128, worked out once). A layer past the stock set is a plain card.
  The framed torch is 12 quads and 0.5 blocks across. A held sprite's mesh is centred on
  the hand; the pose (`HoldPose::Sprite`, §5.10) grips it by the foot in the fist so a torch's art clears the
  forearm instead of hiding its flame in it; a held cube stays centred on the hand.
- **Eating (as built, pt1124; Spec 05 §6.4.2).** A food being eaten is drawn from its icon's texels minus the bitten
  texels. The hand mesh removes 28%, 27% and 25% of the original 32 × 32 mask on successive bites, starting at the top of the food and keeping the nearest texels to each bite together. Each remaining row run has a front and back, with a rim around the bitten contour. Crumbs are `ParticleSystem::burst_crumbs`, the colours read from the removed texels of the stock
  texture (`item_model::texel_colour`). First person the arm and item are moved together in view space
  (`eating::view_offset`); third person the avatar's eating arm angle is `eating::avatar_arm_angle` and its swing in
  across the body `eating::avatar_arm_yaw` (`SkinRenderOpts.eating`; Spec 05 §6.4.2), and the bitten mesh and the
  whole-item grip bounds are built once per food layer and bite stage and kept (`eating::eaten_item_mesh`,
  `eating::grip_bounds`: only the hand's transform changes between frames). A sprite food keeps `HoldPose::Sprite`'s grip measured on the whole
  (unbitten) item, so it does not shift in the fist as bites come off. Worn armour and eating ride the same
  avatar (`SkinRenderOpts` carries both). With no eat in progress every mesh is exactly what it was.
- **The cutout bit.** `mesh::CUTOUT_FLAG` is bit 17 of `Vertex.tex_layer` (bit
  16 is the fast-leaf fill, §2.2; bits 20..23 an avatar's block light, §4.2;
  texture layers fit the low 16 bits). Every sprite vertex sets it and nothing else does.
  Only the fragment entry **`fs_main_cutout`** reads it: it masks the layer to
  the low 16 bits and discards a texel whose alpha at mip level 0 is below 0.5
  (level 0, so a torch handle two texels wide doesn't average below the cut one
  mip down and vanish at a distance; the colour still comes from the mipmapped
  sample, taken first). `fs_main_cutout` and `fs_main` share one body
  (`shade_block`: leaf fill, light rule, emissive, fog), so they can't drift.
- **Terrain never discards (follow-up, 2026-11-12).** A fragment shader that
  may `discard` loses early depth testing on many GPUs, and costs much more on
  the tile-based GPUs of phones (Android is a target); terrain is most of a
  frame's fragments. So `fs_main`, the entry of `chunk_render_pipeline` (and
  of `micro_model_pipeline`), holds no `discard`, not even behind a branch.
  Only pipelines that draw item sprites use `fs_main_cutout`:
  `entity_render_pipeline` (both renderers), which draws held items (the
  first-person viewmodel and the third-person avatar hand), dropped items, and
  each chunk's framed sprites. Entity fragments are few, so the discard costs
  little there. Every other pipeline keeps its own entry. The test
  `renderer::shader_tests::terrain_never_discards_and_item_sprites_cut_out`
  reads the pipeline sites in `renderer.rs` (whitespace ignored) and walks
  `fs_main` and `shade_block` in naga's IR (with every function they call) for
  a `discard`.
- **The frame.** A framed sprite lies flat on the plate, centred and parallel
  to the wall, its back on the plate and its front facing out
  (`block_shape::item_frame_sprite`: upright on a wall, its top toward north
  on a floor or a ceiling). Its faces wind outward. It is meshed with the
  chunk, once, but into its own bucket, `ChunkMeshes::cutout`, never into
  `opaque`; the renderer keeps one `cutout_meshes` entry per section that has
  any and draws them in the world pass right after that viewport's opaque
  terrain, frustum-culled per section, with the entity pipeline
  (`draw_cutout_sections`). That pipeline already has the chunk's vertex
  layout, bind groups and depth state (write, `Less`), so depth stays right and
  no pipeline is added; it doesn't cull back faces, which only adds the
  sprite's back faces (they cut out the same texels and lie behind its front).
  A section with no framed sprite has no entry and costs nothing. A framed cube
  is unchanged (opaque bucket).
- **The torch texture** has an alpha-0 background that keeps its old dark
  colour (18, 14, 10). The placed torch samples only its art (`TORCH_UVS`), so
  it looks exactly as before, and the hotbar icon (egui blends alpha) now
  shows just the torch.
- **Every sprite icon has a transparent background** (follow-up, 2026-11-12).
  Five icons that were drawn on an opaque background now have an alpha-0
  background that keeps its colour: tall grass (its dark green), the
  construction anchor (its shadow), the track (the ballast between the ties),
  the cable (all but rows 5..=10) and the lit cable (all but rows 4..=12). The
  track and the cables are icon-only layers (placed rails and cables draw
  their own layers). Tall grass and the construction anchor are their placed
  billboards' layers too, so **placed tall grass now shows its blades only**
  (`fs_plant` cuts alpha), not two dark green squares, and the anchor shows
  its flag on its pole. Four billboards are a full tile of material with no
  background to cut away: rubber leaves, carpet, the logic gate and lava
  (which borrows the lit furnace's face). Their items keep the small cube
  (`item_model::FULL_TILE_BLOCKS`).
- **The grey blight and Cobbled Deepslate's shade (until 2026-12-15).** The
  Blighted Crop and Cobbled Deepslate had no layers of their own while the atlas
  was full at 512, so the shader greyed half-grown wheat (`GREY_FLAG`) and
  darkened cobblestone (`DARK_FLAG`) for them. Since the full inventory (§3.3a)
  each has its own tile (`blocks/blighted_crop`, `blocks/cobbled_deepslate`), the
  two flags, `mesh::layer_flags` and the tinted slot icon are gone, and bits 18
  and 19 of `tex_layer` are free. Procedurally the two tiles are baked from the
  old sources the way the shader did it (`look_art::Classic::Blight`: Rec. 709
  luminance times 0.85; `Classic::Deepslate`: times (0.42, 0.42, 0.47); both in
  linear light), so the classic look is the same picture, except that the blight
  is now greyed before the light, so torchlight warms it a little. The crop
  keeps its stunted size (0.5 wide, 0.45 high).
- **Tests.** `entity_model::drops` compares local and joined geometry across the inventory
  and checks the wire limits, lighting, culling and distant material artwork.
  `item_model` (every block id's look against what the mesher
  really emits, sprite depth, the cutout bit only on sprites, edge strips only
  on opaque texels, winding, every sprite icon at least an eighth transparent
  with a clear texel on its border,
  the full-tile list exactly the billboards with no transparent texel),
  `mesh` (a framed torch for all six facings, in the cutout bucket; no
  cut-out vertex in the opaque, transparent or water buckets; the grey flag; a
  drift guard on the shader's flag constants), `texture_gen` (the torch's alpha
  and the five new transparent backgrounds), `renderer::shader_tests` (above)
  and the GPU harness `game_harness_item_looks` (its log holds the numbers; it
  also shoots dropped and placed tall grass and a row of six dropped iron tools).
- **Known.** The busiest sprite is papyrus stage 2 at 170 quads. A pack that redraws a stock icon keeps the
  stock outline's edge geometry (the cutout drops whatever the new art leaves
  transparent). In first person (from 2026-11-13) the held item stands upright
  above the fist in the lower-right quadrant (§7.5, `viewmodel::held_item_placement`);
  before that the hand end of the arm sat below the screen edge and a held item
  was out of view. The third-person avatar grips it in the fist (`HoldPose::Sprite`, §5.10).

### 7.6 Particle System

Particles (block break fragments, torch sparks, bubble columns, critical hit stars) use a dedicated particle pass:

- Particles are **camera-facing quads** (billboards).
- Vertex data: position (f32x3), size (f32), colour (u8x4), life (f32) -- 24 bytes per particle.
- Particle simulation runs on the CPU. Particles are sorted back-to-front and rendered with alpha blending.
- Maximum particle count: 10,000. Particles beyond this limit are not spawned (oldest are culled).
- Particle textures are stored in the block atlas (they use block texture fragments for break particles) or in a small dedicated particle texture (8x8, 4 frames for generic particles).

> **Known issue (2026-11-12).** As built, a particle carries one colour premultiplied by its
> cell's light (`particles.rs`, floor 0.25), not the split `(block, sky)` channels of §4.2, and
> `fs_particle` multiplies by a night factor, `mix(0.35, 1.0, sun.w)`. So a torch-lit particle
> also dims at night, unlike a torch-lit surface (§4.7).

---

## 8. UI Rendering

### 8.0 UI Design Philosophy

**The 2D UI is modern, clean, and thematic — independent of the 16×16 block textures.**

The blocky aesthetic belongs to the 3D voxel world. The 2D interface (menus, HUD, inventory, chat) uses anti-aliased fonts, smooth panels, resolution-independent layouts, and proper DPI scaling. Industry precedent is clear: Hytale, Deep Rock Galactic, Veloren, and Vintage Story all use clean modern UI on top of blocky 3D worlds. Only 2D pixel-art games (Terraria, Stardew) use pixel-art UI, because their entire visual style is pixel art.

See Platform Overview Section 7.2 for the full design rationale and principles.

#### UI Styling Guidelines

The UI should feel like it belongs in the Axe'n'Stax world without being pixelated:

- **Colour palette**: Earthy tones — deep slate backgrounds (`#1a1d23`), warm highlights (`#d4a044`), muted stone borders (`#3a3a4a`). Gold accent for titles and important actions.
- **Typography**: Anti-aliased, variable-width fonts. Default: egui's built-in proportional font (or a custom font loaded from resource pack). No bitmap fonts for UI text.
- **Panels**: Rounded corners (2-4px radius), subtle shadows, semi-transparent backgrounds (`rgba(0,0,0,0.85)` for overlays).
- **Buttons**: Clear hover/active states with colour shifts, not just border changes. Accessible contrast ratios.
- **Inventory art.** Slots display the embedded, linearly filtered image pages in §5.10.
- **Moddability**: All UI colours, fonts, and layout spacing are defined as theme constants that resource packs can override. This is a first-class requirement, not a future enhancement.

### 8.1 Framework Choice: Immediate Mode (egui)

The UI is rendered using `egui` (via `egui-wgpu` and `egui-winit` integrations):

- **Rationale**: `egui` works on both native and WASM with the same API. It produces draw lists of textured triangles that are rendered via wgpu. It handles text layout, input, and widget logic. It is well-maintained and widely used in the Rust gamedev ecosystem.
- **Alternative considered**: fully custom retained-mode UI. Rejected for initial implementation due to development cost. Can be revisited if `egui` proves insufficient for complex UI (e.g., advanced inventory management).

**Integration crates:**

| Crate | Purpose |
|-------|---------|
| `egui` | Core: context, widgets, layout, fonts, input |
| `egui-wgpu` | Renders egui draw lists via wgpu render passes |
| `egui-winit` | Converts winit events into egui input events |

### 8.2 UI Render Pass

The UI pass is the last render pass before present. It renders on top of the 3D world and post-processing output:

```rust
// 1. Gather input from winit events (accumulated since last frame)
let raw_input = egui_state.take_egui_input(&window);

// 2. Run egui to build UI
let full_output = egui_ctx.run(raw_input, |ctx| {
    draw_hud(ctx, &game_state);
    draw_chat(ctx, &chat_state);
    if game_state.inventory_open {
        draw_inventory(ctx, &inventory);
    }
    if game_state.paused {
        draw_pause_menu(ctx);
    }
});

// 3. Handle platform output (cursor changes, clipboard, etc.)
egui_state.handle_platform_output(&window, full_output.platform_output);

// 4. Tessellate and render
let paint_jobs = egui_ctx.tessellate(full_output.shapes, full_output.pixels_per_point);
let screen_descriptor = egui_wgpu::ScreenDescriptor {
    size_in_pixels: [width, height],
    pixels_per_point: egui_ctx.pixels_per_point(),
};

// Upload texture deltas (font atlas changes, managed textures)
for (id, delta) in &full_output.textures_delta.set {
    egui_renderer.update_texture(&device, &queue, *id, delta);
}

// Prepare buffers before opening the HUD render pass.
let callbacks = egui_renderer.update_buffers(
    &device, &queue, &mut encoder, &paint_jobs, &screen_descriptor,
);
let mut render_pass = encoder.begin_render_pass(&hud_pass).forget_lifetime();
egui_renderer.render(&mut render_pass, &paint_jobs, &screen_descriptor);
drop(render_pass);

// Submit before destroying any image used by the recorded draws.
queue.submit(callbacks.into_iter().chain([encoder.finish()]));
for id in &full_output.textures_delta.free {
    egui_renderer.free_texture(id);
}
```

Gameplay, menus and offscreen UI share `EguiIntegration::paint_and_submit`.
The final frame of a Trial may still draw the postcard when its last handle is
released by **Try again** or **Back to Trials**. Recording the pass alone is
insufficient. Submit the draws before freeing those textures. The GPU check
`a_postcard_released_on_its_last_draw_is_painted_then_freed` reads back both a
cached image and an image created and released in one frame.

The postcard capture itself (`renderer/postcard_capture.rs`) draws the world once more,
into a 640 x 360 target, through its own camera (`postcard_view_proj`): the player's
projection read back from the cached view-projection (x and y scale and the two depth
terms), rebuilt 16:9 with the vertical lens widened about 15%, either over the player's
view or from an aimed eye at the trial's subject (`postcard::aim`). It writes that matrix
into the player's camera buffer for the capture pass and writes the player's own back
straight after the submit, so the frame is unchanged; other camera fields (fog, sky, the
bloom grid) stay the player's. The frustum for culling is built from the postcard matrix.

The `egui-wgpu` renderer handles font atlas management internally. Inventory and HUD artwork is registered as mipmapped native egui textures (§5.10).

**Crosshair exception:** The crosshair overlay continues to use the dedicated GPU crosshair pipeline (2px lines at screen centre). It is rendered before the egui pass. This avoids pulling a simple 12-vertex draw into egui's tessellation/texture pipeline.

### 8.3 UI Elements

| Element | Description | Always Visible | Renderer |
|---------|-------------|---------------|----------|
| Crosshair | Centre of screen, 2px lines | Yes (in-game) | GPU overlay (crosshair pipeline) |
| Hotbar | 9 inventory slots at bottom centre, with item icons | Yes (in-game) | egui |
| Health/hunger bars | Above hotbar, red hearts | Yes (survival mode) | egui |
| Vital counts | Free-slot + arrow counts, above the hotbar on the action side (#44) | Yes (survival mode) | egui |
| Block name label | Name of held item, above hotbar | Yes (in-game) | egui |
| Chat | Bottom-left when open. On touch the passive log sits above the movement stick | When active | egui |
| Debug overlay (F3) | FPS, position, **facing (compass + bearing), biome, light-at-target** (#44), chunk info, GPU stats | Toggle (F3 or Settings checkbox) | egui |
| Inventory | Grid of slots, drag-and-drop | Toggle (E key) | egui |
| Crafting UI | 2x2 or 3x3 grid with result slot | Toggle | egui |
| Pause menu | Centred overlay with buttons | Toggle (Esc) | egui |
| Main menu | World select, create/delete world | On launch | egui |
| Settings menu | Tabbed settings panels | Future | egui |
| Death screen | "You died!" with respawn button | On death | egui |

### 8.3.1 HUD & zoom QoL pass (#44)

The 2026-06-16 QoL pass (`docs/foundations/2026-06-15-hud-and-zoom-qol.md`) extended
the HUD through its existing seams — no parallel HUD, no bridge code:

- **Debug overlay (`hud_ui::draw_debug_overlay`)** now also shows **Facing** (8-point
  compass + standard bearing, `hud_ui::yaw_to_compass` / `yaw_to_bearing` — pure,
  unit-tested), **Biome** (`Biome::name()`), **Light** at the targeted block
  (`World::effective_light_at`), and a real **FPS** (`hud_ui::fps_from_frame_ms`
  from `PerfSamples.frame_ms_mean`). The biome/light lookups are computed at the
  call site only when the overlay is on (no per-frame cost when off). The new
  read-outs travel in a `hud_ui::DebugReadout` struct so `draw_hud` gained one
  parameter, not four.
- **Frame and tick timing** — on native and web, F3 shows mean and worst
  milliseconds over the last 300 playing frame intervals and 100 simulation
  ticks. `PlayTiming` starts afresh on entering or resuming play and on focus
  changes. Menu, loading and pause time stays out of the samples. F3 retains
  stalls of a second or longer even when the quality governor ignores them.
  The tick ends after the hosted server step, using the same elapsed time as
  the catch-up budget. The rolling windows are summarised only for F3.
  Pause can start a separate, local ten-minute measurement (§10.6).
- **Vital counts (`hud_ui::draw_vital_counts`)** — free inventory-slot count
  (`Inventory::free_slot_count`) and total arrows (`Inventory::arrow_count`, plain +
  Nostrich), above the hotbar on the action side, survival-only (mirrors the hearts/hunger
  Creative suppression). The free-slot colour warms green→amber→red as it fills.
  **Saturation outline deferred** — the food model (`PlayerCombat`) tracks no
  saturation value, so AppleSkin-style depletion has nothing to read; revisit when a
  saturation/effect system lands. The per-tool durability bar already shipped
  (hotbar slot overlay).
- **Hold-to-zoom (#44 P3)** — see §1.5.x camera notes: `Camera.zooming` swaps the
  base FOV to `Camera.zoom_fov` transiently in `effective_fov_y()`, render-only,
  bypassing the personal-FOV clamp and never mutating `fov_y`. Key **C** (keyboard,
  player 0) or the touch **Z** button; `zoom_fov` is a `GraphicsSettings` dial
  (`ZOOM_FOV_MIN..=ZOOM_FOV_MAX` = 15–45°, default `DEFAULT_ZOOM_FOV` = 20°), clamped
  separately from the 60–100° personal FOV.

### 8.3.2 Copperline visual treatment (2026-10-13)

The live native/web UI and headless previews share one style configuration in
`egui_integration::configure_style`. Screenshots previously used egui defaults
rather than the live dark treatment, so they could misrepresent panel contrast
and keyboard/controller focus. Both paths now use the same Deep Frontier,
raised teal surfaces, Stone text and Lantern focus outline; Android retains its
larger touch targets.

The lobby uses the supplied outlined wordmark, rasterised from
`brand/svg/axenstax-wordmark-dark.svg` by `brand/render-rasters.mjs --engine-only`
and cached per egui context. World-card description, version and last-played
metadata use the shared readable secondary text colour. Selection has a copper
outline and raised fill, whilst keyboard/controller focus remains Lantern.
Side columns share the Deep Frontier palette; the Stash address hint presents
the player-facing npub form. The empty world list displays the
existing mountain mark above its creation hint. Header controls wrap on narrow
screens. The spawn selector occupies its own row, constrains its width to the remaining
space and truncates its display text; previously it extended beyond a phone viewport and
expanded the card grid too. Card content subtracts the frame's actual padding
and stroke from its column width, so thicker selected outlines also stay within
the column. Existing world actions, capability gates and responsive side-column
breakpoints retain their behaviour.

Native in-world previews reuse `--screenshot [path]`. Optional `--hud` paints
`hud_ui::draw_hud` with the same managed block icons and survival layout as live
play; `--time <0..23999>` selects the existing sun/sky clock, and `--width` /
`--height` select a bounded viewport (320–3840 by 240–2160 pixels). The default
world-only preview retains its original camera, dimensions and sun. World and
menu captures share the existing egui paint and PNG readback paths; adding the
HUD loads the world colour target instead of clearing it to a menu backdrop.
These developer previews do not simulate play or prove input behaviour.
The optional HUD registers the live block atlas and settles egui's initial
invisible Area sizing pass with capture-only fades disabled before saving.

The survival HUD draws separate full, half and empty hearts and drumsticks from the artwork in §5.10. Hotbar
counts get a dark backplate, and the held-item name is centred from measured
text rather than an approximate character width. The free-slot/arrow label is
positioned from measured text widths/heights inside the viewport; shrink-to-fit
Areas with nested right-to-left layouts previously clipped the narrow label. The measured text-boundary regression covers narrow/desktop views with and
without arrows. Actual GPU depth controls cover opaque foliage, cutout holes,
translucent glass and water in front; they are ignored by the ordinary CPU-only
suite because they require the full block texture array and run with the local
`--ignored game_harness` gate. Slot, touch-target, status-row
and player input geometry remain unchanged. Native `--shot-3p` sets and restores
its actual night sky colour around the existing avatar night-dimming control.

The shared surface tones are:

| UI role | Hex | Use |
|---|---|---|
| Raised surface | `#15262A` | Cards and windows |
| Hovered surface | `#203437` | Hovered controls |
| Selected surface | `#273734` | Selected cards and controls |
| Surface boundary | `#394E4F` | Quiet panel and slot borders |
| Secondary text | `#A6B4B1` | Descriptions and metadata |

The hotbar uses translucent Deep Frontier slots and a Lantern outline for the
selected slot. Slot geometry, viewport clipping, touch hit targets, item icons
and survival status colours retain their existing rules.

### 8.3.3 Menus on a phone: touch scrolling, sliders, and the inventory fit (2026-11-14)

The 0.2.37 device test (OnePlus 8T, 2400 x 1080 at 3.0 pixels per point, so an **800 x 360 point**
screen) could not use the inventory, the pause menu or Settings. The headless tests had said they
fitted, for three reasons, and the rules below close each: they drew in egui's stock mouse-sized
style (a phone's rows are 44 points tall with 8 points between them, so what fitted on screen did
not on the phone); they scrolled with mouse-wheel events a phone never sends; and they ran at
640 x 360 and 914 x 411, not 800 x 360. The tests now apply `egui_integration::configure_style_for(ctx, true)`
and drive `egui_integration::touch_events` (the `Touch` event plus the emulated mouse that
egui-winit's `on_touch` emits), per context, with no global flag.

- **Touch drag scrolls every menu scroll area**, starting on a button or a label (egui hands the drag
  to the area behind a click-only widget). A tap still presses; a finger may slide up to 10 points
  during a tap (`max_click_dist`, set by the touch style; a mouse keeps egui's 6).
- **A slider takes only a mostly horizontal drag.** `menu::touch_slider` wraps `egui::Slider`: a touch
  that lands on one is undecided until it has moved 8 points; if it is then more vertical than
  horizontal the menu scrolls under the finger and the value is put back (nothing is reported
  changed, so nothing is saved); otherwise the slider follows the finger. A tap, which never moves
  that far, sets the slider where it landed when the finger lifts. Mouse input is untouched.
- **Settings on a phone** is a window 8 points from every screen edge (at most 760 wide) with a header
  row (title, and the pinned Back on the right) and one scroll area taking the rest of the height,
  in text 1.2 times larger and sliders 180 points wide (on a screen at least 560 wide; a portrait phone keeps stock text).
- **A desktop window scrolls too (2026-11-25).** Scrolling no longer depends on the compact gate. On a window 620 points or taller the Settings panel keeps its desktop layout (title, the dials, Back under them), but the dials sit in a scroll area no taller than the window less the panel's own chrome (`menu::settings_scroll_height`: 112 points of frame, title bar, gaps and Back, and 8 points from each edge, never under 120), so the whole panel is always inside the window and Back is always reachable; when the dials fit, the area shrinks to them and nothing scrolls. The pause menu's tall layout is the same: its body scrolls in what is left under the title (`menu::dialog_scroll_cap`, an 8-point margin), so a window just over 620 points tall no longer cuts off Resume or Switch to Creative. The Relays window (`relays_ui::draw_window`) scrolls on every platform, not only Android. The Controls section, 73 rows when opened, is inside the Settings scroll area. Tests: `settings_scrolls_and_keeps_back_reachable_on_a_desktop_window_of_every_size` (1280x640 up to 1920x1080), `a_desktop_window_just_over_the_compact_height_scrolls_the_pause_menu`.
- **Pause on a short, wide phone** uses two columns when the screen is
  under 540 points tall and at least 580 points wide. From 580 to 613
  points it trims margins and the gap to retain 260-point buttons. The
  left column pins Resume, Save, Save and Quit and Quit Without Saving.
  In a Trial it pins Resume, Try Again, Leave and Controls. The remaining
  controls, including Settings, scroll in the right column. A portrait
  phone pins the same actions above the scrolling area.
- **Touch and Back while a window is open (0.5.5).** A dispenser or
  dropper, repair bench, village bell, bounty board, tip jar, market hub,
  auction, bazaar or builder commission takes its seat out of world input.
  The touch controls stay hidden. Android Back and Escape dismiss one
  window and leave play running. For a joined dispenser or dropper the
  usual container tick closes the mirror and tells the host. A builder
  picking a site keeps the commission draft and uses the world controls.
  Back in the commission window discards that draft. A pack awaiting a
  close acknowledgement stays hidden. Handover still accounts for it
  and for a commission during site selection. Tests include
  `touch_back_dismisses_one_station_or_board_and_keeps_the_other_seat_free`,
  `game_harness_touch_back_releases_a_shared_dispenser_and_dropper` and
  `game_harness_a_joiner_cannot_open_an_economy_block`.
- **Repair Bench and Village Bell (0.5.5).** Use the same centred,
  seat-bounded panel as the inventory. Convert the physical viewport to
  points once and intersect it with the content area. Close stays in the
  header while the repair quote and action, or the list of houses and
  permitted tip actions, scroll. A blocked repair still has no action.
  House names and credits wrap inside the list. The existing tip visibility,
  eligibility and signed-author checks still apply. The touch tests
  `touch_repair_bench` and `touch_village_bell` cover short landscape,
  portrait and 4:3 screens.
- **The inventory grid fits without scrolling.** `craft_ui::viewport_points` intersects
  the seat’s view with egui’s usable area. `craft_ui_compact::plan_for_input` fits
  28 to 48 point slots with the crafting area above or beside the bag. Touch
  uses this layout even on large tablets. Tap to move a stack, hold for the
  secondary action. Mouse drag painting stays on the mouse path. The carried
  item stays inside its seat. Explore and Recipe Book each keep Back and
  search above scrolling results. Back returns to the grid. Only the grid
  shows the separate touch Close button.
- **Phone and tablet HUD in 0.5.5.** Start with the nine slots and the hand-swap
  box. The stick moves up if it cannot fit beside the box. Fit two action
  columns in the space to the right of slot nine. If 44 point buttons would
  cover the bar, move the group above the slots and counts. Inventory uses the
  top row when it will not fit beside the hotbar. Keep the minimap clear of
  View, Zoom and Grapple. The map disappears behind a dialogue or guide.
  Touch targets and paint share the same rectangles and safe origin. Health,
  hunger, breath and armour use their actual icon heights even under a 44 point
  minimum button style. An empty hand leaves the view clear.
- **Pause and crafting.** The pause panel shades the full usable play area
  on every frame so that the world name stays legible against bright sky.
  The chosen difficulty has a separate outline. Equipment slots show the
  shapes of the pieces they hold. Draw the result arrow from lines in both
  grid layouts and the recipe guide so it works without an arrow font.
- **Getting started.** Controls keeps Got it beside the title and shares its
  scroll area with the field guide. Narrow rows stack the action below its
  control. World creation and editing keep the main action and Cancel visible
  while their settings scroll. Your look keeps Back visible while actions,
  colours and skins scroll together. Back cancels a pending import first.
- **Containers and conversations.** Chests, packs, dispensers and furnaces fit
  nine columns within the seat. The contents scroll. Close remains reachable
  when the last row is visible. Villagers and Satoshi show a scrolling story
  and a separate row or column of actions. A late response respects Pause.
- "stays on this computer" and its neighbours now say "device" (the Stash hints, the pause
  menu's Stash line, the create-world dialog, the skin and port notes).

### 8.3.4 Device check fixes: toast, Plan window, pause menu (2026-12-11)

- **The desktop toast sits over the HUD's name row** (`hud_ui::draw_toast_box`, `toast_lift`: the name row's top from
  `hud_stack` plus 8 points), never on it. It was 134 points up, across the held item's name, so a Plan's refusal
  read "Foundation isn't! Railway Station : fill underneath". Test: `the_toast_never_covers_the_held_items_name`.
- **The Plan window fits its view** (`plan_ui::show_inspect_dialog`): placed in points (a phone draws 2 to 3
  pixels a point), centred on the seat's view, at most 560 wide, never taller than the view less 12 points each
  side; the footprint and the contents list scroll in what is left above the footer, so Close and Place in world
  are inside the frame and on screen (the frame is painted to the contents' real height). Before, the Railway
  Station's list ran out of a 1,028-pixel window and the buttons, drawn outside the frame, took no clicks. Test:
  `the_plan_windows_buttons_stay_inside_its_frame_and_the_screen` (1920 x 1028, 1280 x 720, two phones).
- **The pause menu's difficulty row is centred under its label** on every window (laid out at its measured
  width, `menu::difficulty_row_width`); on a desktop it started at the window's left edge. Test:
  `the_difficulty_buttons_are_centred_under_their_label`.
- **Plan and placement messages in 0.5.5.** A refusal takes priority over the
  first free placement note and then the held Plan hint. In a build preview
  the warning shares a card with the live quote. A long touch quote shows
  the block count. The choice panel lists all materials before the Auto
  button and keeps Cancel visible while scrolling. On
  desktop a Plan hint grows upwards from 6 points above the held name. On
  touch, messages use the gap between the controls and minimap, or start
  below the map on a narrow screen. The touch preview labels the three
  actions Turn, Build and Cancel. In a Trial the Steps button toggles a bounded,
  scrollable objective. Its height follows the usable gap between the map
  and thumb controls. In landscape even a 150-point centre column can
  carry the reader, so a small phone need not fit the text between the
  bottom of the map and the top of the action buttons. On overflow the opening view ends on a whole text row,
  with a persistent scroll thumb and a More steps cue until the last row.
  The touch Trials board offers swipe guidance and leaves keyboard hints to
  desktop. A narrow desktop badge allows three lines for the current task
  and only repeats a count when it measures a different thing (a step within
  a sequence). Race cards, Steps and launch messages invite a first time until
  a personal best exists, then name the fastest ghost. A rival is independent
  and a practice run offers neither a time to beat nor a ghost.
  A drag across its full width, even beside a short
  list of materials, scrolls the text and leaves the camera still. The touch
  Trial shows its full instructions in this card and its name without a repeated
  subtitle. There is no separate keyboard prompt or second introduction over
  it. With the card closed, the next task or race time occupies at most two
  lines in the same space as a touch hint. A notice, placement cost or held
  Plan takes precedence. The objective card itself carries the running clock
  when open. The view button and the minimap stay clear. Beside a counted
  task the fraction follows that task, including part-way through an ordered
  step. A single action in a sequence shows its step number. The Steps card
  distinguishes whole steps completed from progress within one action.
  The four-second "Step done!" message names the next task in words so it
  stays legible when a device cannot draw a tick.
  On touch the fallback rain streaks and tint show the weather without a
  word over the objective or cooking progress. On short landscape screens
  the held name moves towards the stick when its row would cover the
  target. Standard puts it left of the actual aim point and Left-handed
  puts it right, including with a cut-out on one edge. Long names shorten
  before the resting stick. The name keeps its
  central position when the screen has room, including on a 4:3 tablet.
  Aiming at a fire, machine or Gate Arch with a reading temporarily replaces
  the compact task in this space. Looking away restores the task. An open
  card, active Plan or urgent message keeps priority. A fire shows what to
  use with Place, the most advanced portion and an estimate of fuel left.
  A ready portion takes precedence even in a cold fire. Visitors waiting for
  the first fire record see only the control. Machine labels keep the same
  limits on what visitors can see. Desktop panels use the player's viewport
  in interface points at every display scale.
  A fresh touch launch of the bundled First Light or Quarry Run faces
  the first grass or stone block. Other arenas, resumed games and in-world
  overlays keep their own view. The player and terrain do not move.
- **Left-handed touch HUD.** The input layout for the pass also places the
  HUD within the usable screen rectangle. The stick, off-hand box, Pause,
  Chat, passive log and Steps move right. Actions, View, optional tools and
  minimap move left. Inventory follows its usual position to the other side.
  Plan hints and toasts use the corresponding gap, clearing both the minimap
  and the top row when the screen is narrow. Armour and free-slot counts
  change ends as whole groups. Keep labels and icon contents upright, north
  at the top of the map, and the hotbar, heart and hunger rows and objective
  card centred. Test both cut-out orientations, portrait and 4:3 displays
  with `touch_input::layout_tests` and the closed touch chat tests.
- **Plan drawings** in Inspect and on the Site Board use a bounded mesh
  of shaded cubes with the Plan's relative cell positions. Turn view uses
  the four quarter turns of the placement code. Layers shows one horizontal
  course from above, including its empty cells. Controls act only on the
  viewing seat's drawing. The price, placement orientation, block state,
  licence and lineage stay untouched. Up to 1,024 cells can be drawn.
  Inspect retains the text footprint for larger Plans or invalid geometry.
- **A joined seat's pause menu** reads "Joined world: the host saves it" under "Paused" (`menu::pause_world_line`):
  a joiner is not sent the world's name, and its local folder showed as "World: remote_game".
- **The hosting panel is part of the pause menu** (Spec B §7.7): the last thing in its scrolling part, so it
  covers no pause button, open or shut. The short, wide phone's scrolling column grows to 460 points to hold it.
  Tests: `the_hosting_panel_covers_no_pause_button_open_or_shut`, `the_first_tap_on_save_and_quit_while_hosting_saves`.

### 8.4 Resolution Independence

UI scaling is handled by `egui`'s `pixels_per_point` setting:

- On native: derived from the OS's DPI scaling factor (via `winit`).
- On WASM: derived from `window.devicePixelRatio`.
- User-adjustable "UI Scale" slider (0.75x to 2.0x) multiplies the base scaling factor.

All UI layout uses `egui` logical units, not pixels. The UI looks consistent regardless of display resolution. Anti-aliased text renders cleanly at all DPI levels.

### 8.5 Block Textures in UI

Inventory slots and crafting grids display block textures. These are extracted from the texture atlas at atlas build time and uploaded as `egui` managed textures via `egui_renderer.update_texture()`. Each block type gets one `egui::TextureId`. When the resource pack changes, these UI textures are rebuilt.

**Texture display in slots:** Block textures are displayed at their natural pixel resolution (16×16 for the default pack) within egui `Image` widgets. The nearest-neighbour filter preserves the pixel-art crispness of the block icon while the surrounding slot frame, text, and layout use smooth, modern rendering. This contrast is intentional — it visually connects the UI items to the in-world blocks.

For 3D block previews in the inventory (optional enhancement), a small offscreen render target (64×64 per block type) renders the block model at an isometric angle. These previews are cached and regenerated only on resource pack change.

**Trial card pictures (as built).** The Trials cards, hero view and the island's doorway cards paint a small isometric scene in egui (`trials_diorama`, `trials_diorama_ui`) from these same per-layer textures, so a card wears the look the world is drawn with (Cider Hill by default, `texture_registry::base_textures`). Cubes show their top, left and right faces (shade 255, 220, 188), with a light rim on the upper edges and a cool contact shadow, never black. Shaped blocks draw their real boxes (`block_shape::render_cuboids`, each face windowed into its tile); animals draw their own model parts face by face with the mob layers (`trials_diorama::figure`); items draw their inventory picture (`inventory_art::tile_image`); marks (glow, sparks, a fishing line, a flag and so on) are drawn shapes. No new texture layers are used. Elements are ordered back to front by a depth key in sixteenths of a block. `paint_diorama` returns false and draws nothing until every texture it needs is uploaded, so a card is never drawn as grey boxes (the caller may show a stand-in). The headless look harness uploads the same base textures (`test_game_harness/tests/trials_look_inventory.rs`), since `Renderer::new_headless` does not.

### 8.6 GPU Overlay Pipelines (Non-egui)

Three elements bypass egui and render directly via dedicated GPU pipelines for simplicity and performance:

1. **Crosshair**: 12 vertices (two perpendicular bars), drawn via the crosshair pipeline. No texture, no layout logic — just two coloured rectangles at screen centre.
2. **Block highlight wireframe**: World-space wireframe cube around the targeted block, drawn via the wire pipeline with depth testing.
3. **Block-break crack overlay** (Spec 05 §2.2, delivered 2026-05-24): World-space textured cube hugging the block the player is mining, showing the 10-stage crack progression. Drawn via a dedicated **crack pipeline** that reuses the chunk shader's `vs_main` + a `fs_crack` fragment (sampling the crack-stage layers `block::TEX_CRACK_BASE`..+10 from the shared block texture array) with **alpha blending**, `cull_mode: None`, and depth `{ write: false, compare: LessEqual, bias: constant -2 / slope -1 }` — identical depth handling to the wireframe so the overlay sits on the block surface without z-fighting and is occluded by nearer terrain. The cube is inflated ~0.003 outward. Stage selection is the pure `crafting::crack_stage`. The crack pass runs **after** the block-highlight + ghost wireframe passes and **before** the first-person viewmodel pass (which clears depth), so it depth-tests against valid world depth. Per-player buffer (`crack_buffer`), so split-screen renders each player's own cracks. The crack texture carries its own alpha and is rendered unlit, so cracks read identically in caves and daylight. *Deferred*: remote players' mining stages are not broadcast.

These elements have no text, no interaction, and no layout — egui adds overhead with no benefit for them.

---

## 9. Post-Processing

Post-processing is performed on Tier Mid and above. The world and entity passes render into the HDR colour buffer (`Rgba16Float`). The post-processing pass reads this buffer and writes to the surface texture.

### 9.1 Post-Processing Pipeline

```mermaid
flowchart LR
    A["HDR Colour Buffer"] --> B["Glow (optional)"]
    B --> C["Tone Mapping"]
    C --> D["Colour Grading / LUT (future)"]
    D --> E["Underwater Tint (conditional)"]
    E --> F["Damage Flash (conditional)"]
    F --> G["Output to Surface"]
```

The entire post-processing pipeline is a single full-screen triangle draw call with a fragment shader that reads the HDR buffer and applies effects sequentially.

### 9.2 Glow (HDR bloom)

> **Naming.** This section is the HDR glow post effect (a design target, not built; see the AS-BUILT note at the top). "Bloom" everywhere else in the specs (Spec 05 §14 and §16, and "Living-world bloom" below) means the Living World's place-bloom: how alive a region is. It is a different thing and shares nothing with this effect.

The glow is a multi-pass effect:

1. **Threshold pass**: extract bright regions (luminance > 1.0) from the HDR buffer into a half-resolution texture.
2. **Blur pass**: apply a two-pass Gaussian blur (horizontal then vertical) at half resolution. Repeat at quarter and eighth resolution for a wide glow (3 blur levels total).
3. **Composite**: additively blend the blurred bright regions back onto the HDR buffer during tone mapping.

The glow is controlled by a user setting (Off / Low / High). The glow intensity multiplier is 0.0 (off), 0.15 (low), or 0.3 (high).

On WASM/Base tier, the glow is disabled (no HDR buffer, no compute passes for blur).

### 9.3 Tone Mapping

The HDR buffer is tone-mapped to SDR (0.0--1.0) using the ACES filmic curve:

```wgsl
fn aces_tonemap(colour: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((colour * (a * colour + b)) / (colour * (c * colour + d) + e), vec3(0.0), vec3(1.0));
}
```

An exposure uniform (`u_exposure`, default 1.0) multiplies the HDR colour before tone mapping. Auto-exposure (averaging scene luminance to adjust exposure) is a future enhancement.

### 9.4 Conditional Effects

**Underwater tint** (design; as built there is no post-process pass: the tint and fog are in the
world fragment shaders, §4.7b): when the camera is submerged in water, the post-processing shader applies:
- A blue-green colour multiply: `colour *= vec3(0.2, 0.5, 0.7)`
- A subtle waviness distortion: UV offset by `sin(uv.y * 20.0 + time * 3.0) * 0.003`
- Reduced view distance (fog pulled in to 3 chunks)

**Damage flash**: when the player takes damage, a red vignette is overlaid for 0.3 seconds:
- `colour = mix(colour, vec3(0.8, 0.0, 0.0), vignette * damage_flash_intensity)`
- `damage_flash_intensity` decays from 0.3 to 0.0 linearly over 0.3 seconds.

### 9.5 Configuration

Post-processing effects are individually toggleable in the settings menu:

```text
[Graphics Settings]
  Post-Processing:    On / Off          (Off disables HDR buffer entirely)
  Glow (HDR bloom):   Off / Low / High
  Tone Mapping:       ACES / Reinhard / None
  Underwater Effects: On / Off
  Damage Flash:       On / Off
```

When post-processing is off, the world pass renders directly to the surface texture in `Bgra8UnormSrgb` format (no HDR intermediate).

---

## 10. Performance Budgets

### 10.1 Frame Rate Targets

| Scenario | Target | Hard Floor |
|----------|--------|------------|
| Native, discrete GPU, 16-chunk view | 144 fps | 60 fps |
| Native, integrated GPU, 8-chunk view | 60 fps | 30 fps |
| WASM, mid-range laptop, 8-chunk view | 60 fps | 30 fps |
| WASM, low-end device, 4-chunk view | 30 fps | 20 fps |

If the frame time exceeds the hard floor for 5 consecutive seconds, the engine logs a performance warning and (in "auto" quality mode) reduces render distance or disables post-processing.

### 10.2 Per-Frame Time Budget (16.6 ms target for 60 fps)

| Phase | Budget | Notes |
|-------|--------|-------|
| Game logic + input | 2 ms | Runs before rendering |
| Frustum culling + draw list | 0.5 ms | CPU |
| Mesh uploads (dirty chunks) | 1 ms | Max 4 chunk mesh uploads per frame |
| Shadow pass | 1.5 ms | Tier High only; skipped otherwise |
| World pass | 5 ms | GPU; depends on draw calls + fill rate |
| Entity pass | 1 ms | GPU |
| Sky + particles | 0.5 ms | GPU |
| Post-processing | 1.5 ms | Tier Mid+ only |
| UI pass | 1 ms | GPU + CPU (egui layout) |
| Present + buffer swap | 0.5 ms | Driver overhead |
| **Headroom** | **1.6 ms** | Safety margin |

> **As-built:** the "max 4 uploads" row is superseded by §2.7: the dirty-mesh
> queue drains 8 sections a frame, and a stream batch builds up to 18 of its own
> sections inline. A far column's over-budget sections share that queue with the
> neighbour seams, so at a render-distance boundary a few far sections can
> appear a dozen frames late (raise `MeshPolicy::STREAMING.now_budget` to 24 to
> make only the seams wait).

### 10.3 Dynamic Quality Scaling

The renderer maintains a rolling average of the last 60 frame times. If the average exceeds the target frame time:

1. Reduce render distance by 2 chunks (minimum: 4).
2. Disable bloom.
3. Disable shadows.
4. Reduce LOD distances (LOD 1 starts at 4 chunks instead of 8).

If the average is significantly below the target (< 50% of budget), quality is restored in reverse order. Changes are made at most once per second to avoid oscillation.

> **AS-BUILT (Perf B1, 2026-10-24) -- `quality_governor.rs`.** Setting
> `auto_quality` (default off; on after first-run detection; a checkbox in the
> graphics panel). Differences from the text above: it is a temporary *offset
> below the player's own values*, never written to the settings file and never
> above them; steps are render distance (2 chunks, to 4), then render scale
> (x0.8, x0.64, x0.5 of the player's value, floor `min(value, 0.5)`), then
> particles (Full, Reduced, Off); there is no bloom/shadow/LOD step. Rules:
> judged on the p90 of the last second of in-world frames, every 0.25 s;
> target frame time = the frame cap (the longest gap the cap schedules on this
> display, see N1 below), else 1/60 s; step down when p90 > 1.25x
> target for 3 s; step up when p90 <= 1.05x target for 10 s (Perf B2; was
> < 0.7x, which a vsync-pinned 60 Hz display can never reach; between the two:
> nothing); at most one step per second; the first 5 s after a world entry or
> reset are ignored. Anti-flap: a step down within 30 s of a step up doubles the
> next step-up hold (10 s, 20, 40 ... capped at 160 s). Changing a quality
> dial, preset or the toggle resets the offset (`Governor::rebase`); unrelated
> settings do not. ANY joined client skips the distance steps
> (`quality_governor::may_shrink_distance(joined)`; review fix X2): it announces
> the player's render distance in every input, so the server's push radius stays
> the player's, and a client that unloaded the ring between a lowered distance
> and that radius would be re-sent it every ~5 s. It keeps scale and particle
> steps. The host's own server radius and the distance a joiner announces stay
> the player's values. The settings panel
> shows a line such as "Auto quality is holding render distance 6 (set 10)"
> while it is holding below. Vsync (Perf B2): a 60 Hz display can never show a
> frame in under 16.7 ms, so the step-up rule is "p90 at or below 1.05x the
> target" rather than a margin below it; the anti-flap back-off above is what
> stops a machine that is genuinely too slow one notch up from bouncing (the
> attempts are 10, 20, 40, 80, then every 160 s). Tests: a vsync-pinned
> series recovers after a stall; a machine that holds 60 fps only below level 0
> settles within the back-off.
>
> *Slow display versus slow GPU (review fix S3).* A step down must lower the p90
> by at least 10% once the window has refilled (`INEFFECTIVE_GAIN`). If it does
> not, the step is undone (`Change::Reverted`, the level goes back up by one) and
> further steps down are held off for 30 s, doubling per revert up to 160 s (the
> anti-flap back-off constants). So a 24, 30 or 40 fps series that does not move
> with the quality dials (a 30 or 40 Hz panel, a browser throttled by Energy
> Saver or Low Power Mode) tries one step now and then and never walks to the
> floor; a genuinely GPU-bound series, where each step buys more than 10%,
> still steps down to the end. On native the target is also at least the
> display's period (`target_frame_time_for`, winit
> `MonitorHandle::refresh_rate_millihertz`, re-read every 2 s; a missing or
> absurd rate, outside 20..1000 Hz, changes nothing), so a 30 Hz panel is
> judged against 33 ms. The web build cannot read the rate; it estimates it
> (below) and otherwise relies on the revert rule alone.
>
> *A reverted step is skipped, not final (N2).* The first cut stopped at the
> first reverted step, so on a fill-bound machine (an integrated GPU at high
> resolution: a shorter distance barely changes the pixel work) the governor
> never reached the render-scale steps that would help. Now a reverted step is
> marked skipped for the rest of the world session (`Governor::skipped`, one bit
> per plan position; `level` counts the steps applied, which are the first
> `level` positions not skipped; `effective_skipping`) and, after the usual
> hold-off, the NEXT step of the plan is tried. The hold-off still doubles per
> revert (30 s, 60, 120, then 160), so a fill-bound machine reaches its scale
> steps after the distance steps have each been tried once. A skipped step is
> not retried; stepping back up undoes only applied steps; a reset (entering a
> world, or the player touching a quality dial) forgets the marks. A display
> pinned at 24, 30 or 40 fps therefore tries each step of the plan once over
> some minutes (every try undone) and then holds still, rather than probing
> forever. The first skipped distance step means a later distance step is
> applied as an absolute value (8 skipped, then 6 sets 6 directly).
>
> *Full window (S5).* The window is capped at 240 samples; `p90` waited for 0.75 s
> of them, so above about 320 fps the governor never judged anything and a level
> reached in a dense area stuck for the session. A window at its sample cap now
> counts as full.
>
> *Scale steps the budget swallows.* The plan skips a render-scale step that the
> pixel budget would swallow (`scale_cap` = `Renderer::budget_scale_cap`, the
> largest scale the budget allows on this surface; Medium on 4K draws at 0.50, so
> the 0.8 and 0.64 steps changed nothing for three seconds each). The settings
> note shows the scale actually drawn, e.g. "render scale 0.50 (was 0.70)".
>
> Web frame cap (review fix X1): `Cap(30/60)` is honoured on wasm against a
> DEADLINE (`graphics_settings::FrameCap`): a render goes ahead when
> `now >= next_due - min(2 ms, interval/8)`, then `next_due += interval`, and the
> deadline is re-anchored to now when more than one interval behind (a stall, a
> cap changed mid-run); a skipped rAF tick re-requests a redraw. So the average
> rate is the cap (or the display rate, if lower) on 60/75/90/100/120/144/165 Hz
> alike. The first cut measured time since the last rendered frame, which threw
> away the leftover of a skipped tick: Cap(60) ran at 37.5 fps on 75 Hz, 48 on
> 144 Hz, 55 on 165 Hz, and the governor then walked to its floor judging those
> frames. `GameMode::Loading` is exempt (`web_cap_interval`; the load drains a
> per-frame budget). Tested with a simulated rAF clock, with and without
> jitter. Native pacing is unchanged. Also: the brightness `pow` in
> `shader.wgsl` is skipped at 1.0.
>
> *The governor's target under a cap (N1).* The governor's `dt` is the gap
> between RENDERED frames, and a cap on a display whose period does not divide
> the cap interval renders them unevenly (Cap(60) on 75 Hz: 26.7 / 13.3 / 13.3 /
> 13.3 ms, p90 26.7 ms; on 165 Hz 18.2 / 24.2 ms). Judged against 16.7 ms, that
> read as a slow machine: the governor probed down, reverted, and repeated for
> the whole session. With a cap active the target for a frame gap is now the
> longest gap the cap itself schedules at the display's rate
> (`capped_frame_target`: `ceil(cap_interval / display_period) * display_period`,
> less the cap's own 2 ms slack in the ceiling): Cap(60) is 26.7 ms on 75 Hz,
> 20.8 ms on 144 Hz, 16.7 ms on 60 and 120 Hz, with the usual 1.25x down
> tolerance on top. Without a cap the target is as before (1/60 s, raised to the
> display's period). Native takes the period from winit
> (`target_frame_time_for_period`); the web estimates it from requestAnimationFrame
> (`RafPeriod`): every tick the frame cap sees, the skipped ones included (their
> handlers are cheap, so their intervals are the display's period), goes in; the
> estimate is the 20th percentile of the last 120 intervals, answered once 30 are
> in, and intervals over 20 ms (a hidden tab, a stall, or a frame slower than the
> display: rAF cannot fire during one) or under 2 ms are ignored. Until then, and
> for a display slower than 50 Hz, it falls back to the plain cap target and the
> revert rule. A machine slower than every tick produces no good samples, so it
> is never mistaken for a slow display. Limits: on a 75 Hz display under
> Cap(60) a GPU needing under 27 ms per frame (1.6x the cap interval) delivers
> the same gaps the cap schedules and is not seen as late; and where every rAF
> tick is consumed by a frame (no skipped ticks), a machine delivering more than
> 50 fps cannot be told from a display of that rate, so it is judged against its
> own pace (e.g. 100 Hz under Cap(120) with a 15 ms GPU). Tested natively with simulated capped frame series
> (60/75/90/100/120/144/165 Hz x Cap 30/60/120, +-1.5 ms jitter): never a step
> down while the GPU keeps up, a step down when it needs 1.5x the capped gap,
> and the same with the estimated period. Only the wiring (the tick hook before
> the cap, `GameState::raf_period`) is wasm-only and compiled by the trunk
> build.

### 10.4 GPU Memory Budget

| Resource | Estimated Size | Notes |
|----------|---------------|-------|
| Texture atlas (16x16, 256 textures) | 256 KB | 256 layers x 16x16 x 4 bytes |
| Texture atlas (64x64, 256 textures) | 4 MB | With mipmaps: ~5.3 MB |
| Chunk vertex buffers (2,000 chunks) | ~40 MB | ~20 KB average per sub-chunk mesh |
| Chunk index buffers (shared) | 768 KB | 128K quads x 6 indices x 2 bytes |
| HDR colour buffer (1080p) | 16 MB | 1920x1080 x 8 bytes |
| Depth buffer (1080p) | 8 MB | 1920x1080 x 4 bytes |
| Shadow map (2048x2048) | 16 MB | Depth32Float |
| Entity buffers | ~2 MB | 200 entities x ~10 KB each |
| UI textures (egui) | ~4 MB | Font atlas + UI images |
| Bloom buffers (3 levels) | ~12 MB | Half/quarter/eighth res, Rgba16Float |
| **Total (Tier High, 1080p, 64x64 textures)** | **~104 MB** | |
| **Total (Base, 1080p, 16x16 textures)** | **~50 MB** | |
| **WASM ceiling** | **512 MB** | Hard limit; includes CPU-side allocations |

### 10.5 Draw Call Targets

| Category | Target Max | Typical |
|----------|-----------|---------|
| Opaque chunks | 5,000 | 2,000--3,000 |
| Transparent chunks | 500 | 100--200 |
| Entities | 50 | 10--30 |
| Particles | 1 | 1 (instanced) |
| Sky | 1 | 1 |
| UI | 1--5 | 1--3 (egui batches well) |
| Post-processing | 1--4 | 1--4 (bloom passes) |
| **Total** | **~5,560** | **~2,200** |

On Tier High with indirect draws, opaque chunk draw calls collapse to 1.

### 10.6 Profiling Infrastructure

F3 shows rolling FPS, frame and tick times, draw calls and culled draws
(§8.3.1). **Pause → Performance** offers a separate measurement on desktop,
Android and web. The normal HUD stays unchanged. The page has pinned Back and
Start controls, a scrolling summary and a separate list of slow frames.
Android Back, Escape and controller B return one level.

**Start 10 min run** resumes play with a fresh clock. `play_timing::route`
uses the same elapsed times as F3. Each frame interval runs between successive
playing frames after pacing, including streaming and the intervening work.
Controls clamp their input separately and the governor can ignore a hitch.
The report keeps the entire interval. Each sample of a 20 Hz tick covers one
complete iteration of the catch-up loop, through input send, the locally hosted
simulation if present and the final reputation update. A joiner measures its
own ticks. The host measures the server's work. These are elapsed times on
the device. GPU timestamps, per-pass profiling and Tracy remain design goals.

The first complete frame interval reaching 600 s ends the run. An earlier
pause, focus loss, Android suspension, handover hold or timing reset leaves a
partial result and excludes the gap. **Complete** describes duration only.
The report shows elapsed seconds, counts of frames, ticks and ticks with a
local server, plus ticks per second for a complete run. It shows the last
physical screen and world target sizes, their width ratio and how often the
dimensions changed. The target uses the same rounded pixels as the offscreen
renderer, including the effects of pixel budgets and automatic quality.

P95 and P99 use the sample at one-based rank `ceil(n × p / 100)`. The view
rounds to 0.001 ms and shows the worst value too. Every interval **strictly
over 100 ms** has a row showing its frame number, start time within the run
and duration. The comparison precedes rounding. Clock precision depends on
the device and browser. No samples means no percentile.

Only Start allocates the two sample buffers, up to 240,000 frame intervals
and 16,000 ticks at eight bytes each. Reaching either cap early marks the run
partial. Opening the result in Pause collects at most 6,000 stalls, selects
ranks in place and releases the sample buffers. Only visible stall rows are
drawn. Starting again or leaving the world clears the result. No identifiers
enter it, and nothing is saved, logged or sent by the measurement.
See the [offline run card](../testing/performance-route.md).

### 10.7 WASM-Specific Performance Considerations

- **No multi-threading by default.** Chunk meshing happens on Web Workers, but the main thread must still upload meshes and run the render loop. Limit mesh uploads to 2 per frame on WASM (vs 4 on native).
- **Garbage collection interaction.** Large `ArrayBuffer` allocations may trigger GC. Use a pool of reusable `ArrayBuffer`s for mesh data transfer.
- **wgpu-on-web overhead.** `wgpu` on WASM calls through to the browser's WebGPU API via JS bindings. Each API call has a small overhead (~1 us). Minimise the number of API calls per frame by batching bind group changes and preferring fewer, larger draw calls.
- **Shader compilation.** On first load, WGSL shaders must be compiled by the browser's WebGPU implementation. Cache compiled pipelines via the browser's GPU pipeline cache (where supported). Display a loading indicator during initial shader compilation.

---

## 11. Resource Pack System

### 11.1 Pack Format

A resource pack is a directory (or `.zip` archive) with the following structure:

```text
my_resource_pack/
  pack.json                      -- Pack metadata
  textures/
    blocks/
      stone.png                  -- Block textures (square, power-of-two)
      dirt.png
      grass_top.png
      grass_side.png
      water.png                  -- Animated texture (vertical strip)
      water.png.anim             -- Animation metadata
    entity/
      player.png                 -- Entity texture sheets
      brigand.png
    particle/
      generic.png
    ui/
      widgets.png
      icons.png
  models/
    entity/
      player.json                -- Entity model definitions
      brigand.json
    block/
      torch.json                 -- Non-cube block models (future)
  sounds/                        -- Sound effects (future)
    blocks/
      stone_break.ogg
  shaders/                       -- Custom shader overrides (future, sandboxed)
    sky.wgsl
```

### 11.2 Pack Metadata (`pack.json`)

```json
{
  "name": "My Resource Pack",
  "description": "A high-resolution texture pack",
  "version": "1.0.0",
  "engine_version_min": "0.1.0",
  "texture_resolution": 32,
  "authors": ["Author Name"],
  "license": "CC-BY-4.0"
}
```

`texture_resolution` declares the expected base resolution of block textures. The engine uses this to validate textures on load and to configure the texture array dimensions.

### 11.3 Texture Resolution Rules

- All block textures in a pack must be the same resolution (square, power-of-two: 16, 32, 64, 128).
- If a texture does not match the declared resolution, it is scaled at load time (nearest-neighbour for upscaling from lower resolution to preserve pixel art; bilinear for downscaling).
- Animated textures must be `resolution` wide and `resolution * frame_count` tall.

### 11.4 Pack Layering and Override Rules

Multiple packs can be active simultaneously, layered in priority order:

```text
Priority (highest first):
  1. User-selected pack(s) (ordered by user preference)
  2. Server-suggested pack (if connected to a server)
  3. Built-in default pack (always present, cannot be removed)
```

For each texture name (e.g., `textures/blocks/stone.png`):
- The engine searches packs in priority order.
- The first pack containing that file wins.
- If no pack contains it, the built-in default is used.

This means a resource pack only needs to include the textures it wants to override. It does not need to be complete.

> **Implemented 2026-06-18 (texture-pack P1–P4d).** Native discovers packs in a
> `texturepacks/` folder (`pack.json` + `<key>.png`s) and a Graphics-settings
> picker hot-swaps them live. The **web/PWA** build fetches packs from the game
> site: `/static/packs/index.json` aggregates the available packs
> (`[{name, resolution, files}]`) and `/static/packs/<name>/<key>.png` serves
> each override; the WASM client (`texture_packs_web.rs` + `texturepacks.js`)
> fetches the declared files, decodes them in-WASM (`image` crate), and applies
> them through the same `apply_pack_layers` core as native, then rebuilds the
> atlas. Resolution agility (16/32/64/128, scale-on-load) and the single-active-
> pack model are shipped; full multi-pack priority layering and `.zip` archives
> are deferred (`docs/foundations/2026-06-18-texture-pack-authoring.md` §5).

### 11.5 Hot-Swapping at Runtime

Resource packs can be changed while the game is running:

1. User selects a new pack (or reorders pack priority) in the settings menu.
2. The engine triggers a full atlas rebuild (Section 3.2).
3. All chunk meshes are marked dirty and re-queued for meshing.
4. Entity textures and UI textures are reloaded.
5. A brief loading screen is shown during the rebuild (typically 0.5--2 seconds depending on pack resolution and texture count).

Hot-swapping does not require restarting the game or reconnecting to a server.

### 11.6 Server-Suggested Packs

When connecting to a multiplayer server, the server may suggest a resource pack:

1. Server sends a `ResourcePackSuggest` packet containing: pack URL, SHA-256 hash, pack size in bytes, and whether the pack is required.
2. The client checks its local cache for a pack matching the hash.
3. If not cached, the client downloads the pack from the URL (HTTPS only).
4. The client prompts the user: "This server suggests resource pack 'X'. [Accept] [Decline]". If the pack is marked `required`, declining disconnects the player.
5. On acceptance, the pack is loaded as the highest-priority pack (above user packs).
6. When disconnecting from the server, the server-suggested pack is removed and the user's previous pack configuration is restored.

### 11.7 Download and Caching

- Downloaded packs are stored in `<user_data_dir>/resource_pack_cache/`.
- Cache entries are keyed by SHA-256 hash, not by name (so different versions of the same pack coexist).
- Cache size limit: 500 MB (configurable). When exceeded, least-recently-used packs are evicted.
- Downloads show progress in the UI (percentage + speed).
- Partial downloads resume if the server supports HTTP Range requests.
- Integrity is verified by checking the SHA-256 hash after download; mismatches trigger re-download.

### 11.8 Plugin Texture Integration

Plugins that define new block types must include their textures in a plugin-specific resource pack directory:

```text
plugins/
  my_plugin/
    textures/
      blocks/
        my_custom_block.png
```

At load time, plugin textures are merged into the atlas alongside the active resource pack textures. User resource packs can override plugin textures using the same name (e.g., a resource pack containing `textures/blocks/my_custom_block.png` overrides the plugin's default).

---

## 12. Split-Screen Rendering

Split-screen allows two players to share a single window, each with their own viewport, camera, and HUD. The system is designed to be a first-class feature, not a bolt-on: every per-frame resource is either owned per-player or explicitly shared.

### 12.1 Screen Abstraction

The screen layout is computed from a set of small, composable types:

```rust
/// A pixel rectangle within the window framebuffer.
#[derive(Clone, Copy)]
pub struct ViewportRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What a given screen slot is showing.
pub enum ScreenContent {
    Player(usize),   // player index (0-based)
    Blank,           // reserved / unassigned
}

/// One logical screen slot (viewport + what it shows).
pub struct Screen {
    pub rect: ViewportRect,
    pub content: ScreenContent,
}

/// Compute the screen layout given the window size and the number of active players.
pub fn compute_screen_layout(window_width: u32, window_height: u32, player_count: usize) -> Vec<Screen>
```

`compute_screen_layout` returns one `Screen` per active player. For a single player it returns a single full-window viewport. For two players it returns two side-by-side half-width viewports (see 12.4).

The `ViewportRect` type is the bridge between the layout computation and the GPU calls that enforce the pixel boundary.

### 12.2 Per-Viewport Rendering

Each player's viewport is rendered by a free function:

```rust
pub fn render_world_viewport(
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    depth_view: &wgpu::TextureView,
    viewport: &ViewportRect,
    player_gpu: &PlayerGpuResources,
    shared: &SharedGpuResources,
    is_first_viewport: bool,
)
```

Inside the render pass, two GPU calls confine all drawing to the player's pixel region:

```rust
pass.set_viewport(
    viewport.x as f32,
    viewport.y as f32,
    viewport.width as f32,
    viewport.height as f32,
    0.0, 1.0,
);
pass.set_scissor_rect(viewport.x, viewport.y, viewport.width, viewport.height);
```

- `set_viewport` maps normalised device coordinates to the sub-region of the surface. Each player's camera produces NDC in [-1, 1] and these land in that player's half of the screen.
- `set_scissor_rect` prevents rasterised fragments from bleeding outside the viewport boundary. This is the hard pixel fence; `set_viewport` alone is not sufficient because geometry near the viewport edge can produce fragments slightly outside the NDC box.

The function renders the full pass sequence (opaque chunks, water, entities, block highlight, sky) for that player's camera. The depth buffer is shared across viewports (see 12.5).

### 12.3 Per-Player GPU Resources

Each active player owns a `PlayerGpuResources` struct:

```rust
pub struct PlayerGpuResources {
    /// Camera uniform buffer — view, projection, camera_pos, time.
    /// Updated every frame from that player's camera state.
    pub camera_buffer: wgpu::Buffer,

    /// Bind group binding the camera buffer (group 0 in the shader layout).
    pub camera_bind_group: wgpu::BindGroup,

    /// Entity vertex buffer for entities visible to this player's camera.
    /// Rebuilt each frame from the entity draw list after per-player frustum cull.
    pub entity_buffer: wgpu::Buffer,

    /// Wireframe vertex buffer for the targeted block highlight (this player's crosshair).
    pub wire_buffer: wgpu::Buffer,
}
```

The camera buffer is the critical isolation boundary. Each player has a different view matrix and projection matrix (their FOV is computed from half the window width), so their bind groups must differ.

**Shared resources** (owned once, referenced by all viewports):

```rust
pub struct SharedGpuResources {
    /// Chunk vertex/index buffers — one mesh per chunk, shared across all cameras.
    pub chunk_buffers: ChunkBufferMap,

    /// Water mesh buffers.
    pub water_buffers: WaterBufferMap,

    /// Render pipelines (chunk, water, entity, wire, sky, crosshair, egui).
    pub pipelines: Pipelines,

    /// Block texture array bind group (group 1).
    pub atlas_bind_group: wgpu::BindGroup,

    /// Depth texture and view — one depth buffer for the whole framebuffer.
    pub depth_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
}
```

Chunk meshes are geometry, not per-camera state. Both players see the same world, so sharing meshes is correct and cheap — chunk buffer memory does not scale with player count.

**GPU memory impact of split-screen**:

| Resource | Single player | Two players | Scaling factor |
|---|---|---|---|
| Camera buffer + bind group | 1x | 2x | linear with players |
| Entity buffer | 1x | 2x | linear with players |
| Wire buffer | 1x | 2x | linear with players |
| Chunk mesh buffers | 1x | 1x | shared |
| Water mesh buffers | 1x | 1x | shared |
| Texture atlas | 1x | 1x | shared |
| Depth buffer | 1x | 1x | shared (see 12.5) |
| **Approximate total** | 100% | ~101% | near-zero overhead |

### 12.4 Split-Screen Layout

**Two players: side-by-side (vertical divider)**

```
┌──────────────┬──────────────┐
│              │              │
│   Player 0   │   Player 1   │
│  (KB+Mouse)  │  (Gamepad)   │
│              │              │
└──────────────┴──────────────┘
```

Each viewport is `(window_width / 2) x window_height`. Player 0 occupies the left half, Player 1 the right half.

**Why not top/bottom (horizontal divider)?**

First-person 3D games are primarily interested in horizontal peripheral vision — the left and right edges of screen carry far more gameplay information than the top and bottom edges. A horizontal divider halves vertical FOV. In a first-person game this means the sky-to-ground sweep is dramatically compressed, terrain feels cramped, and long-range targets disappear above/below the split edge. The vertical divider preserves horizontal FOV at the cost of some lateral awareness, which is the far better trade-off for a voxel game.

Aspect ratio also matters: a 16:9 window split left-right produces two 8:9 viewports — almost square, which is workable. Split top-bottom produces two 16:4.5 viewports — extremely wide and short, which is terrible for first-person navigation.

### 12.5 Depth Buffer Sharing

One depth texture is allocated for the full framebuffer (window_width x window_height). The two viewport renders share it. A dedicated **fullscreen clear pass** runs before any viewport renders:

1. **Fullscreen clear pass** (no scissor rect): `LoadOp::Clear` on both colour (sky blue) and depth (1.0, far plane). This clears the entire framebuffer once.
2. **All viewport render passes** (Player 0, Player 1, ...): depth attachment `load: Load` — reads existing values without clearing.

Because viewports are geometrically disjoint pixel regions (left half vs right half), Player 1's depth reads will only encounter depth written by Player 1's own draws (or the clear value from the fullscreen pass). Player 0's depth values land in the left half of the texture; Player 1's in the right half. There is no interference.

This approach avoids allocating a separate depth texture per player, keeping depth memory at 1x regardless of player count.

**Correctness guarantee**: The scissor rect (12.2) prevents any viewport's draw calls from writing depth outside its own pixel region. Even in pathological cases (geometry that would normally project far off-screen), the scissor test discards all fragments outside the rect before they reach the depth buffer.

### 12.5.1 Split-Screen Rendering Pitfalls

These bugs were discovered during development and are documented here to prevent recurrence on any engine rebuild.

**StoreOp::Discard must NEVER be used on shared depth buffers.** The block highlight wireframe pass originally used `StoreOp::Discard` on the depth attachment. In split-screen, this discarded the *entire* shared depth buffer (not just the current viewport's region), causing the next viewport's render passes to read garbage depth and render nothing. `StoreOp::Discard` tells the GPU it may throw away the entire attachment contents — there is no per-region discard. All render passes that share a depth buffer must use `StoreOp::Store`.

**LoadOp::Clear affects the entire attachment, regardless of scissor rect.** Per the wgpu/Vulkan/WebGPU spec, `LoadOp::Clear` clears the *entire* attachment — the scissor rect has no effect on clear operations (scissor only affects fragment output). If the first viewport's render pass uses `LoadOp::Clear`, it wipes the second viewport's region too. The correct pattern is a single fullscreen clear pass followed by all viewports using `LoadOp::Load`.

**The correct multi-viewport clear pattern**:
1. One fullscreen clear pass (no scissor, `LoadOp::Clear` on colour and depth).
2. Per-viewport render passes: `LoadOp::Load` on both colour and depth, scissor rect set to viewport bounds.
3. All sub-passes within a viewport (opaque, water, entities, wireframe): `StoreOp::Store` on depth.

### 12.6 Per-Viewport HUD

Each player's HUD (hotbar, hearts, debug overlay, crafting UI) is rendered via egui within that player's viewport rect. The key constraint is that egui normally operates in window coordinates (pixels from top-left of window). To position HUD elements within a sub-viewport, all positions are offset by the viewport origin:

**Fixed-position HUD elements**: Use `egui::Area` with `fixed_pos` set to a position computed relative to the viewport rect:

```rust
// Example: place hotbar at bottom-centre of this player's viewport
let hotbar_x = viewport.x as f32 + viewport.width as f32 / 2.0 - HOTBAR_WIDTH / 2.0;
let hotbar_y = viewport.y as f32 + viewport.height as f32 - HOTBAR_HEIGHT - 8.0;
egui::Area::new(egui::Id::new(("hotbar", player_index)))
    .fixed_pos(egui::pos2(hotbar_x, hotbar_y))
    .show(ctx, |ui| { draw_hotbar(ui, &player_state); });
```

**Unique IDs per player**: egui uses string-based IDs to track widget state (hover, focus, drag). Every per-player widget must include the player index in its ID to prevent state collisions:

```rust
egui::Id::new(("hotbar", player_index))   // Player 0 and Player 1 get distinct IDs
egui::Id::new(("hearts", player_index))
egui::Id::new(("craft_ui", player_index))
```

Without unique IDs, one player opening their crafting UI would also open the other player's, because egui would treat them as the same widget.

**Clip rect**: After setting `fixed_pos`, set the egui clip rect to the viewport bounds to prevent any widget from drawing outside its half of the screen:

```rust
let clip = egui::Rect::from_min_size(
    egui::pos2(viewport.x as f32, viewport.y as f32),
    egui::vec2(viewport.width as f32, viewport.height as f32),
);
ui.set_clip_rect(clip);
```

### 12.7 Performance Characteristics

| Metric | Single player | Two players | Notes |
|---|---|---|---|
| Draw calls | ~2,200 typical | ~4,400 typical | Each viewport has its own draw list; chunks are drawn twice |
| Fragment count | ~N (full screen area) | ~N (each viewport is half area) | Total pixel work is the same |
| GPU memory | 100% | ~101% | Only per-player buffers duplicate |
| CPU (frustum cull) | 1x | 2x | Two cameras, two culls |
| Mesh uploads | 1x | 1x | Chunks uploaded once, shared |

**Draw calls ~2x** is the main cost. On Tier High with `MULTI_DRAW_INDIRECT`, this collapses back toward 1 indirect call per viewport, keeping driver overhead near zero.

**Fragment count ~1x**: each player's viewport covers half the window pixels, so fragment shader invocations per viewport are halved. The total across both viewports is approximately the same as single-player. Fill rate is not a split-screen penalty.

**The performance model favours split-screen**: the dominant cost (world meshing, chunk streaming, world simulation) is shared. Only the render layer duplicates, and only partially.

### 12.8 Future: Dual-Screen (Multi-Window)

A future enhancement supports two separate OS windows — one per player — each on a different monitor. This allows true dual-screen co-op without the viewport-splitting compromise.

**Implementation path**:

- `wgpu` supports multiple surfaces from the same device. Each window gets its own `wgpu::Surface`, `SurfaceTexture`, and `wgpu::TextureView`.
- The render loop acquires both surface textures, runs `render_world_viewport` for each into separate command encoders, and presents both.
- Each window has its own depth texture (same size as that window), eliminating the shared-depth-buffer arrangement.
- Input routing is unchanged: Player 0 still owns keyboard+mouse, Player 1 still owns gamepad. The second window is purely a display concern.
- `winit` 0.29+ supports creating multiple windows from the same event loop. Each `WindowId` is mapped to its player index.

The `compute_screen_layout` function returns a single full-window `Screen` for each window in this mode (no sub-viewports required).

### 12.9 Future: Companion Screen (RG35XX Handheld)

A planned companion screen concept turns a handheld device (specifically the Anbernic RG35XX or similar) into a second display + controller for Player 1:

**Concept**: The handheld connects over WiFi and displays a touch-optimised companion UI while the main TV/monitor shows the shared split-screen world view. The handheld acts simultaneously as a gamepad (its physical buttons map to Player 1's game input) and as a secondary display (showing contextual information).

**Four companion tabs** (swipeable on the handheld's touchscreen):

| Tab | Contents |
|---|---|
| Inventory | Player 1's full inventory grid and hotbar. Drag-to-move items, craft preview. |
| Map | Overhead chunk map centred on Player 1's position. Explored chunks rendered as a minimap. |
| Crafting | Full 3×3 crafting grid. Tap ingredients, see recipe suggestions. |
| Scanner | Points camera at screen; AR overlay identifies targeted block, shows hardness, drop table, coordinates. |

**Protocol**: The companion screen connects to a lightweight HTTP/WebSocket server running alongside the game engine. The server streams Player 1's inventory state and map data; the companion sends touch events back as inventory actions or crafting requests.

**Input routing**: Physical buttons on the RG35XX (D-pad, ABXY, shoulder buttons) are reported via USB HID (gamepad mode) or BT gamepad. The engine treats this exactly like any other gamepad — no special casing. The WiFi companion UI is additive: it shows information and accepts touch input, but physical buttons still do what they always do.

This concept is speculative and not in the current build. It is documented here to ensure the rendering and input abstractions remain compatible with the eventual implementation.

---

## Appendix A: Shader Uniform Structures

### Camera Uniform (Group 0, Binding 0)

```rust
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Clone, Copy)]
struct CameraUniform {
    view:       [f32; 16],   // mat4x4<f32>  (column-major)
    projection: [f32; 16],   // mat4x4<f32>
    view_proj:  [f32; 16],   // mat4x4<f32>
    camera_pos: [f32; 4],    // vec4<f32>  (w unused, padded for alignment)
    time:       f32,         // seconds since session start
    _pad:       [f32; 3],    // alignment padding to 16 bytes
}
// Total: 224 bytes
```

### Lighting Uniform (Group 0, Binding 1)

```rust
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Clone, Copy)]
struct LightingUniform {
    sun_direction:   [f32; 4],   // vec4<f32>  (w unused)
    sun_colour:      [f32; 4],   // vec4<f32>  (w = intensity)
    ambient_colour:  [f32; 4],   // vec4<f32>  (w = minimum light level)
    fog_colour:      [f32; 4],   // vec4<f32>  (w unused)
    fog_start:       f32,        // distance in blocks
    fog_end:         f32,        // distance in blocks
    sky_brightness:  f32,        // 0.0 (midnight) to 1.0 (noon)
    time_of_day:     f32,        // 0.0 to 1.0 (fraction of day cycle)
}
// Total: 80 bytes
```

### Chunk Push Constants (Per Draw)

```rust
#[repr(C)]
#[derive(bytemuck::Pod, bytemuck::Zeroable, Clone, Copy)]
struct ChunkPushConstants {
    chunk_origin: [f32; 3],  // World-space origin of the chunk
    _pad:         f32,
}
// Total: 16 bytes (within guaranteed push constant limit of 128 bytes)
```

---

## Appendix B: Full Render Frame Sequence (Pseudocode)

```rust
fn render_frame(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    surface: &wgpu::Surface,
    state: &GameState,
    renderer: &mut Renderer,
) {
    // 1. Update uniforms
    let camera_uniform = build_camera_uniform(&state.camera);
    let lighting_uniform = build_lighting_uniform(&state.world, &state.time);
    queue.write_buffer(&renderer.camera_buf, 0, bytemuck::bytes_of(&camera_uniform));
    queue.write_buffer(&renderer.lighting_buf, 0, bytemuck::bytes_of(&lighting_uniform));

    // 2. Upload completed mesh rebuilds (max 4 per frame)
    for mesh in renderer.mesh_rx.try_iter().take(4) {
        upload_chunk_mesh(device, queue, &mut renderer.chunk_buffers, mesh);
    }

    // 3. Update animated textures
    update_animated_textures(queue, &renderer.atlas, state.time.game_time);

    // 4. Build draw lists
    let frustum = Frustum::from_view_proj(&camera_uniform.view_proj);
    let (opaque_chunks, transparent_chunks) = build_chunk_draw_lists(
        &renderer.chunk_buffers,
        &frustum,
        &state.camera.position,
        state.settings.render_distance,
    );
    let entity_draws = build_entity_draw_list(&state.entities, &frustum);

    // 5. Acquire surface texture
    let surface_texture = surface.get_current_texture().unwrap();
    let surface_view = surface_texture.texture.create_view(&Default::default());

    // 6. Create command encoder
    let mut encoder = device.create_command_encoder(&Default::default());

    // 7. Shadow pass (Tier High only)
    if renderer.tier >= RenderTier::High && state.settings.shadows_enabled {
        render_shadow_pass(&mut encoder, &renderer, &opaque_chunks, &lighting_uniform);
    }

    // 8. World pass (opaque)
    let colour_target = if renderer.tier >= RenderTier::Mid {
        &renderer.hdr_view  // render to HDR buffer
    } else {
        &surface_view       // render directly to surface
    };
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world_opaque"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: colour_target,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(sky_clear_colour), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &renderer.depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&renderer.chunk_pipeline);
        pass.set_bind_group(0, &renderer.frame_bind_group, &[]);
        pass.set_bind_group(1, &renderer.atlas_bind_group, &[]);
        for chunk in &opaque_chunks {
            pass.set_push_constants(wgpu::ShaderStages::VERTEX, 0, bytemuck::bytes_of(&chunk.push_constants));
            pass.set_vertex_buffer(0, chunk.vertex_buffer.slice(..));
            pass.set_index_buffer(renderer.shared_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..chunk.index_count, 0, 0..1);
        }
        // 9. Finish this pass with the sky at clear depth 1 (§6).
        draw_sky(&mut pass, &renderer);
    }

    // 10. World pass (transparent, back-to-front)
    render_transparent_pass(&mut encoder, colour_target, &renderer.depth_view, &transparent_chunks, &renderer);

    // 11. Entity pass
    render_entity_pass(&mut encoder, colour_target, &renderer.depth_view, &entity_draws, &renderer);

    // 12. Particle pass
    render_particle_pass(&mut encoder, colour_target, &renderer.depth_view, &state.particles, &renderer);

    // 13. Post-processing (Tier Mid+)
    if renderer.tier >= RenderTier::Mid {
        render_post_processing(&mut encoder, &renderer.hdr_view, &surface_view, &renderer);
    }

    // 14. UI pass
    render_ui_pass(&mut encoder, &surface_view, &mut renderer.egui_renderer, &state.ui);

    // 15. Submit
    queue.submit(std::iter::once(encoder.finish()));
    surface_texture.present();
}
```

---

## Appendix C: Render Pipeline Diagram (Detailed)

```mermaid
flowchart TB
    subgraph CPU["CPU (Main Thread)"]
        INPUT["Input + Game Logic (2ms)"]
        CULL["Frustum Culling + Draw Lists (0.5ms)"]
        UPLOAD["Mesh Upload (max 4 chunks, 1ms)"]
        UNIFORMS["Update Uniforms"]
        ANIM_TEX["Update Animated Textures"]
        SUBMIT["Encode + Submit Command Buffer"]
    end

    subgraph WORKERS["Worker Threads / Web Workers"]
        MESH["Chunk Meshing (greedy merge)"]
        LIGHT["Light Propagation"]
    end

    subgraph GPU["GPU Passes"]
        SHADOW["Shadow Pass\n(Tier High)\n2048x2048 Depth"]
        WORLD_O["World Pass: Opaque\nfront-to-back\nHDR / Surface"]
        SKY_P["Sky draw\nprocedural sky\nclear depth 1"]
        WORLD_T["World Pass: Transparent\nback-to-front\nalpha blend"]
        ENTITY["Entity Pass\ninstanced draw"]
        PARTICLE["Particle Pass\nbillboarded quads"]
        POST["Post-Processing\nbloom + tonemap + effects"]
        UI["UI Pass\negui overlay"]
        PRESENT["Present"]
    end

    INPUT --> CULL --> UPLOAD --> UNIFORMS --> ANIM_TEX --> SUBMIT
    SUBMIT --> SHADOW --> WORLD_O --> SKY_P --> WORLD_T --> ENTITY --> PARTICLE --> POST --> UI --> PRESENT
    MESH --> UPLOAD
    LIGHT --> MESH
```

---

## Appendix D: Reverse-Z Depth Buffer

This appendix describes an alternative projection. The engine uses a finite
far plane, clears depth to 1 and draws the sky with `Equal` (§6). Switching
to reverse-Z would require changing the sky depth and clear together.

- **Depth clear value**: 0.0 (far plane), not 1.0.
- **Depth compare function**: `wgpu::CompareFunction::Greater` (closer fragments have larger Z).
- **Projection matrix**: maps near plane to Z=1.0 and far plane to Z=0.0. With `f32` depth, this provides sub-centimetre precision at 500+ block distances, eliminating Z-fighting.

The projection matrix for reverse-Z infinite far plane:

```rust
fn reverse_z_perspective(fov_y: f32, aspect: f32, z_near: f32) -> glam::Mat4 {
    let f = 1.0 / (fov_y / 2.0).tan();
    glam::Mat4::from_cols(
        glam::Vec4::new(f / aspect, 0.0, 0.0,  0.0),
        glam::Vec4::new(0.0,        f,   0.0,  0.0),
        glam::Vec4::new(0.0,        0.0, 0.0, -1.0),
        glam::Vec4::new(0.0,        0.0, z_near, 0.0),
    )
}
```

This maps depth to `z_near / view_distance`, giving near-infinite precision close to the camera and graceful falloff at distance. The far plane is effectively at infinity.

---

## 9. Graphics Settings (Spec 39)

**IMPLEMENTED (Phase 1, 2026-06-03).** `graphics_settings.rs` defines
`GraphicsSettings` — the engine-generic, per-device single source of truth for
all quality dials. It replaces the previously-hardcoded `RENDER_DISTANCE` consts
(and, as later phases land, the FOV / sensitivity / present-mode / fog literals).
Nothing in the struct is AxeNStax-specific; it lifts to any Decented voxel game.

### 9.1 The struct

| Dial | Type / range | Wires to |
|------|--------------|----------|
| `render_distance` | `i32`, 4–16 | chunk streaming (`chunk_stream.rs`) + server gen (`GameServer.render_distance`) + fog |
| `render_scale` | `f32`, 0.25–1.0 | offscreen render target + blit (Phase 5). Floor lowered from 0.5 in Perf B1 |
| `pixel_budget` | `Option<u32>` (serde default `None` = uncapped) | caps the world's physical pixel count: effective scale = `min(render_scale, sqrt(budget / (w*h)))`, applied on native and web (§9.4d); set by a preset, not part of preset equality (§9.2) |
| `leaves_fast` | `bool` (serde default `false`) | "Leaves: Fast": leaves render as opaque cubes with a shader cutout fill (§2.2); set by a preset, not part of preset equality (§9.2) |
| `contact_shading` | `bool` (missing key defaults to `false`) | Contact shading (§4.4), set when applying a preset (§9.2) |
| `smooth_light` | `bool` (missing key defaults to `true`) | Smooth lighting (§4.3), on in every preset, set when applying a preset (§9.2) |
| `colour_drift` | `bool` (missing key takes its derived preset's value; `Custom` counts as High) | Colour drift (§4.7d), off on Potato and Low, set when applying a preset (§9.2); no menu switch |
| `auto_quality` | `bool` (serde default `false`) | the runtime governor (§10.3); on after first-run detection |
| `fov_y` | `f32`, 60–100° | `Camera.fov_y` (personal pref) |
| `reduce_motion` | `bool`, default `false` | Steady hands, plants, weather and selected UI animations on this device (§9.4a) |
| `sound_captions` | `bool`, default `false` | Local captions for rain, the water wheel and delayed thunder (§9.4a and Spec 05 §11.6) |
| `large_guide_text` | `bool`, default `false` | Larger instructions in Controls, its Survival field guide and Steps (§9.4a and Spec 05 §11.10) |
| `mouse_sensitivity` | `f32` | mouse-look multiplier (personal pref) |
| `frame_limit` | `VSync` / `Uncapped` / `Cap(n)` | `PresentMode` + frame pacer (Phase 6) |
| `fog` | `bool` | fog uniform derived from render distance (Phase 6) |
| `mipmaps` | `bool` | block texture-array mip chain + mip filtering (§9.4b, A6). **Opt-in: off in every preset** |
| `particles` | `Off` / `Reduced` / `Full` | particle spawn rate |

### 9.2 Presets

Five presets (`Potato`/`Low`/`Medium`/`High`/`Ultra`) bundle the **quality**
dials. **High = today's values**, so the default look is unchanged. The preset
label is *derived* from the quality dials (no stored field to drift): touching a
quality dial that no longer matches a named preset reports `Custom`. **FOV and
mouse sensitivity are personal preferences excluded from preset detection** —
changing them never knocks you off a preset, and `apply_preset` preserves them.

| Preset | dist | scale | frame_limit | fog | mipmaps | particles | pixel budget | leaves fast | contact shading | smooth lighting | colour drift |
|--------|:----:|:-----:|-------------|:---:|:-------:|-----------|:------------:|:-----------:| :---: | :---: | :---: |
| Potato | 4 | 0.5 | Cap(30) | off | off | Off | 0.9 M | on | on | on | off |
| Low | 5 | 0.75 | Cap(60) | on | off | Reduced | 1.3 M | on | on | on | off |
| Medium | 7 | 1.0 | Cap(60) | on | off | Full | 2.1 M | off | on | on | on |
| **High** | **10** | **1.0** | **VSync** | **on** | **off** | **Full** | none | **off** | **on** | **on** | **on** |
| Ultra | 14 | 1.0 | Uncapped | on | off | Full | none | off | on | on | on |

Colour drift (§4.7d) is off on Potato and Low since 15 December 2026, by the brief's rule
that extras go only on the stronger presets. The phone A/B of the light-and-colour pass
found it was the pass's cost: on a Pixel 8 at Low the frame rate fell from 56.4 to 55.4 fps
and late frames rose from 6.3% to between 7.4% and 9.2%; on a OnePlus 8T at Low GPU busy
rose from 63% to 74%. It is set when a preset is applied and is not part of preset
equality. There is no menu switch, so the settings panel stays the size it is. A file with
no `colour_drift` key takes the value of the preset its other dials match, `Custom` counting
as High, so an old Low profile does not gain the cost.

Contact shading is on in every preset since 15 December 2026. Measured on a Pixel 8 and a
OnePlus 8T at Potato, it changed no frame time (p50, p95 and p99 equal to the build without
it) and added about 1.5 points of GPU busy on the OnePlus. A saved profile keeps its own
value until a preset is picked again.

**Settings → Contact shading** appears below **Leaves: Fast** on the home screen
and in ordinary Pause settings. A missing key keeps the previous unshaded look
even for a High profile. A fresh preset or selecting one again sets the value
in the table. Toggling it leaves the preset label unchanged. The automatic
quality governor leaves it alone. Switching the setting queues a single budgeted
rebuild for each loaded opaque mesh. A change to the leaf mode includes transparent
meshes too. The next world uses the selected setting from its first batch.

**Settings → Smooth lighting** sits directly below Contact shading and behaves the
same way (a budgeted rebuild of each loaded opaque mesh, no effect on the preset
label or the governor), except that it is on in every preset for now, Potato
included, and a file with no `smooth_light` key loads with it on. The dead
`smooth_lighting` key of files from before October 2026 is still ignored.

`pixel_budget` and `leaves_fast` are set when a preset is APPLIED (first run, or
the player picking it in settings; clicking the preset already shown applies it
again) and are NOT part of preset equality. The label is derived from the other
dials only, so toggling Leaves: Fast on Low keeps the label Low. A settings file
written before they existed (no key) loads with `pixel_budget = None` and
`leaves_fast = false` and keeps its preset label, so an existing player's
picture does not change at all: an old Low file is Low, uncapped, with the
cutout leaves it always had, until the player picks Low (then 1.3 M and fast
leaves). A file that has either key is taken as written, `null` included.
(Perf review, 2026-10-24; this replaces the first cut, where an old file took
its matched preset's budget and leaves.) `auto_quality` is not part of preset
equality and is `false` for an old file.

`mipmaps` is **off in every preset, High and Ultra included** (A6, 2026-09-06).
It is a *look* change at distance, not a cost dial, so it stays opt-in until a
human has watched the game with it on; keeping it off everywhere also preserves
the "High == today's values → default look unchanged" invariant and keeps a
fresh profile detecting as High.

### 9.3 Persistence

Per-device, not per-world. WASM: `localStorage` key `axenstax_gfx` (JSON, via
`web_sys::Storage`). Native uses `settings.json` under `data_dir::data_root()`
(serde-JSON). `GraphicsSettings::load()` falls back to the High default
when the store is absent or unparseable and clamps every dial into range; an
old/partial JSON file loads cleanly (`#[serde(default)]` fills missing fields
from the High default). `save()` is best-effort — a write failure never breaks
the game.

### 9.3a First-run defaults (AS-BUILT, Perf B1, 2026-10-24)

When **nothing has ever been persisted** (no `settings.json` / no
`axenstax_gfx` key) and there is a real window, `GameState::new` asks the pure
`graphics_settings::recommend_preset(device_type, is_touch, is_web)` for a
preset, builds the settings from it and sets `auto_quality = true`. The table
(first match wins):

| Adapter / platform | Preset |
|---|---|
| `DeviceType::Cpu` (software rasteriser) | Potato |
| touch device (Android; a browser reporting touch points) | Low |
| integrated GPU, web | Low |
| integrated GPU, native | Medium |
| discrete GPU | High |
| unknown (`Other`, usual in a browser) or virtual GPU | Medium |

An existing file (even an unparseable one) is never re-defaulted, and nothing
is written until the player changes something. Headless harness boots skip the
detection.

### 9.4d Pixel budget (AS-BUILT, Perf B1, 2026-10-24)

`graphics_settings::budgeted_scale(scale, budget, w, h)` =
`clamp(min(scale, sqrt(budget / (w*h))), 0.25, 1.0)` with `w*h` the surface in
**physical** pixels (so DPR counts). `Renderer` keeps the requested scale and
the budget (`set_render_scale`, `set_pixel_budget`) and recomputes the
effective scale on every `resize`. The canvas backing store on web is still
full DPR size; only the 3D world is rendered smaller (the UI and the blit stay
native). `render_scale` has no UI control for the budget: pick High or Ultra to
drop it.

### 9.4a Settings panel (IMPLEMENTED, Phase 4, 2026-06-03)

`menu.rs::draw_settings_panel` is the in-game Graphics panel, opened from the
pause menu via the `PAUSE_OPEN_SETTINGS` code (the button is labelled "Settings"; it said "Graphics" until the panel also held sound, chat text size and camera) and drawn in
place of the pause buttons while `GameState.settings_panel.open` (mirrors the
"Your look" skin panel). Preset buttons highlight the derived current preset;
sliders cover render distance / render scale / FOV / sensitivity; selectable rows
cover frame limit + particles; checkboxes cover fog + mipmaps. **Apply-on-change,
no reload:** a change calls `GameState::apply_graphics_settings` →
`sync_graphics_to_engine` (FOV → every player camera; render distance → hosted
server; present mode → `Renderer::set_present_mode`, VSync vs AutoNoVsync) then
persists. `sync_graphics_to_engine` also runs on world entry so a persisted file
applies without opening the panel; FOV is additionally re-applied every frame in
the camera build (covers dynamically-added split-screen players). The hardcoded
mouse-look `0.003` is replaced by `graphics.mouse_sensitivity`. Render scale
(offscreen target) is Phase 5; software FPS cap + fog uniform are Phase 6.

**Comfort controls.** Settings starts with Reduce motion, Sound captions and Large guide text.
Touch devices also have Left-handed controls. Trial Pause appends Settings
after Performance. It also offers the Sound sliders, mute and quality
selector described in Spec 05 §11.4. The full web settings panel includes
the optional offline audio download. Back or Escape returns to
the same Pause. A change applies on the next draw. Presets, the governor
and loading another world leave these per-device preferences alone. Each
defaults to off on a new device or a file missing the key. The settings
apply to all local viewports, including when joined.

**Large guide text** scales the reading text in Controls, the Survival
field guide and Steps by 1.4, rounded to whole points. The usual
15-point instructions become 21 points. Controls stacks the key and its
action on narrower screens and scrolls under a fixed dismiss button.
Steps uses the intersection of the first player's viewport and the
platform safe area in egui points. The touch card keeps its existing
rectangle, gesture region and editor buttons. The keyboard and pad card
fits complete rows of shaped text on each page, leaving its footer visible.
The page position stays in memory. The setting leaves the camera, render
scale, global UI scale, touch targets and chat's own text size alone.

**Sound captions** use a single stationary line of 15-point white text on
a dark backing. The painter clips to the seat’s usable area and takes no
input. On touch it clears the map, both lines of Trial text, the Steps
button and weather cues on either handed layout. On desktop it leaves
room for the middle of the screen and the corner map. On a split view
too narrow for a caption beside the Trial clock, the clock wins. A still
Rain badge or the desktop low-detail label takes the place of the outdoor
rain caption. On touch the moving streaks keep their short caption below
the first row of controls. “Under cover” remains a separate cue. Notices, Steps,
modals, held Plan instructions, mill and placement readings take priority.
Hidden captions still expire. See Spec 05 §11.6 for the listening rules.

**Reduce motion** affects the following animations.

- A working Water Wheel keeps its stationary spray and trailing paddles (§3.4).
- `viewmodel::walk_bob` returns zero. Deliberate swings, shielding, eating
  and casting keep their animation. A cart already pins the rider’s eye and
  clears velocity. Neither walking nor riding adds a camera shake to remove.
  Aim, look, camera collision, orbit, zoom and field of view are unchanged.
- `BloomPresent::sway_clock` holds plant sway at a single phase. The clock,
  colour grid, light, simulation, sound and weather continue. The particle
  pool drops live rain, snow, pollen and fireflies on enabling and admits
  none until disabled. It retains other effects such as smoke and chips.
  The 2D streak fallback also becomes still (§6.4). Lightning and hit
  flashes continue.
- The loading mark holds still while progress and tips advance. A fixed
  double outline replaces growth on the focused Trial or hovered album
  postcard. Scrolling, navigation, countdowns and game time are unchanged.

Check on a short landscape phone, a 4:3 tablet and a keyboard. Toggle from
Pause and walk the Millrace bank holding a rod, then cast and ride the
cart. Compare the same view and weather with sound muted and particles Off
and Full. Step inside the bothy. Change preset and relaunch to check the
box still holds. In a Trial verify the smaller panel opens and returns
without restarting the run.

### 9.4c Render scale (Phase 5) — IMPLEMENTED 2026-06-03 (follow-up)

**The biggest weak-GPU lever, now live.** When `render_scale < 1.0`, the world is
rendered into an offscreen colour+depth target at `render_scale ×` the surface
size, then a fullscreen-triangle **blit** (`vs_blit`/`fs_blit` in `shader.wgsl`,
linear filter) upscales it to the surface; the **UI still draws at native res** on
top, so text stays crisp. At `1.0×` the offscreen is dropped and the world draws
straight to the surface — **byte-identical to before**, zero blit cost.

`Renderer::set_render_scale` (re)creates the offscreen via `create_offscreen_target`,
driven by the dial through `sync_graphics_to_engine`; `resize` rebuilds it. Offscreen
and surface are both sRGB so the sample/store round-trip is colour-neutral (no gamma
shift); per-screen viewports are scaled into the offscreen's pixel space (split-screen
safe). Confirmed needed by the 2026-06-03 playtest — a potato laptop was only "just
about usable" at full res. Visual confirmation of the scaled path itself is a playtest
check (it only activates below 1.0×, and a GPU window can't run headlessly here).

### 9.4b A6 delivered (opt-in); A7 + A8 still deferred

**A6 — mipmaps (DELIVERED 2026-09-06, opt-in).** The `mipmaps` dial is live: it
now builds a mip chain for the block texture array and swaps the sampler, with no
restart and no re-mesh.

- **Chain generation is CPU-side at upload time** (`game/engine/src/mipmap.rs`),
  identical on native and wasm32/WebGPU — no blit pipeline, no
  `RENDER_ATTACHMENT` usage, so nothing about the texture's usage flags changes.
  Each array layer is an independent res×res image, so each gets its own chain
  (no cross-texture bleeding). Level count = `floor(log2(N)) + 1`
  (`mip_level_count_for`: 16 → 5, 32 → 6, 128 → 8), and `atlas_mip_levels`
  returns 1 when the dial is off **or** the atlas side isn't a power of two.
- **The 2×2 box filter is alpha-weighted and runs in linear space.** Block
  textures are cut-outs (leaves, glass, rails); a plain RGBA average drags the
  (usually black) colour of fully transparent texels into their neighbours and
  distant leaves turn to soot. Colour is therefore weighted by alpha, alpha is a
  plain mean, and an all-transparent 2×2 stays `[0,0,0,0]`. The atlas is
  `Rgba8UnormSrgb`, so bytes are decoded to linear, averaged, and re-encoded.
- **Sampler when the dial is on:** `mag_filter: Nearest`, `min_filter: Linear`,
  `mipmap_filter: Linear`, **no anisotropy**. wgpu rejects `anisotropy_clamp > 1`
  unless *all three* filters are Linear (`wgpu-core`
  `InvalidFilterModeWithAnisotropy`), and a Linear `mag_filter` blurs every block
  face you are standing next to — the wrong trade for a voxel game, so crisp
  magnification wins and anisotropy is dropped. When the dial is off the sampler
  is Nearest/Nearest/Nearest and the array is `mip_level_count: 1` — byte-for-byte
  today's behaviour.
- **Live toggle:** `Renderer::set_mipmaps(on, appended)` recreates the sampler,
  rebuilds the array through the same `rebuild_block_textures` path the Workshop /
  texture-pack hot-swap uses (so a reskin survives the toggle) and rebinds the
  texture bind group. It is driven from `sync_graphics_to_engine`, so the Graphics
  panel applies it on change. All three atlas-build paths (windowed constructor,
  headless constructor, runtime rebuild) go through one
  `create_block_texture_array` helper so they can't drift. Animated pack textures
  (§3.4) re-upload their whole chain per frame change, not just level 0.
- Per-face tint layers and the emissive `light` sentinel are **per-vertex**, not
  per-texture, so they are unaffected by the mip chain.
- Cost: ~33% more atlas VRAM and one CPU chain build per atlas rebuild (rare).
  Not verified on a real GPU — the distant look is the Phase 9 playtest call this
  item was always waiting on, which is exactly why it ships off by default.

Two Spec 39 items remain **not** delivered:

- **u16 indices + packed 24-byte vertex** (A7). VRAM/bandwidth win, but invasive
  across every shader's vertex input + the index format in every draw call — high
  regression risk for a non-headline gain. Deferred.
- **Distance LOD** (A8, §5.4). Large standalone effort; explicitly time-boxable.

The headline web wins (frustum culling, buffer reuse, frame pacing, bounded
meshing) + the headroom valve (settings panel + presets + persistence + **render
scale**) + the fog fix + water greedy-merge + **A6 mipmaps** are all delivered, so
the playtest can measure whether the remaining items are even needed (the F3
draw-call + frame numbers will say).

### 9.4 Fog derivation

`fog_distances(render_distance)` returns `(start, end)` in blocks:
`end = render_distance × 16`, `start = (render_distance − 2) × 16`. At the
historical default (render distance 10) this is `(128, 160)` — exactly the old
hardcoded `shader.wgsl` literals, so the look is unchanged, but now fog always
tracks the live render distance (fixing the pop-in bug when the dial moves; see
§5.5, wired in Phase 6).

## 10. Minimap & Map (#6 — JourneyMap parity)

**Module:** `minimap.rs` (pure core + cache), `hud_ui::draw_minimap`, `map_ui.rs` (full-screen), `waypoint.rs`. Full design: `docs/foundations/2026-06-16-minimap-waypoints-map.md`.

**Map data — per-chunk-column tile cache (`MinimapCache`).** A tile is a 16×16 grid of `MapCell { block, height }` — the topmost non-air block of each world column (and its Y). Tiles are built lazily on first sight and **persist** (explored terrain is map memory); near-player columns are rebuilt on a throttle. Surface scan = `World::highest_block(x,z)` → `minimap::topmost_map_block`. **No save bloat** — the cache is rebuilt from the world on load, never serialised.

**Rendering — one egui texture, not per-frame rects.** A cache refresh bakes the visible region into an RGBA buffer (`composite_rgba`) → a single egui `TextureHandle`. Relief shading compares each column's height to the column one block **north** (−Z): higher = brighter, lower = darker (`relief_shade` × `cell_colour`). Colours come from `BlockDef.color`.

**Conventions.** Minimap is **north-up** (+x = east = right, +z = south = down — matches screen coords); the heading arrow points along `(−sin yaw, −cos yaw)`. `project_to_map` is the shared world→map-pixel projection (minimap, full map, waypoint dots). Refresh is throttled (`MINIMAP_REFRESH_TICKS`, ~0.5s) and on chunk-column crossing; new tiles per refresh are capped so first-sight can't hitch a frame.

**Settings.** `GraphicsSettings.minimap_enabled` (default on) + `minimap_zoom` (blocks/pixel); personal prefs (excluded from preset detection), clamped on load.

**Full-screen map (`M` outside the Workshop).** `MapScreen { open, centre, bpp, texture, dirty }` — recomposited only when `dirty` (open/pan/zoom). Scroll-zoom, drag-pan, recentre, pin-centre, waypoint list (teleport-in-creative, remove). Gameplay input is frozen while open (same gate as chat). Player 0 / local only in v1; split-screen + gamepad/touch map nav = deferred.

**Waypoints.** `Waypoint { id, name, pos, colour, kind: Manual|Death }` persisted in `WorldSave.waypoints` (append-only serde-default). A local seat marks an ordinary death, including with keep-inventory. A joined client marks only the grave cell reported by the server. Death markers roll off at `MAX_DEATH_MARKERS`. The full-map UI and `/waypoint add|list|remove|tp` manage markers (`OpLevel::None`, with teleport for Creative only). See Spec 05.

## 13. Creator Gallery — Exhibit Rendering (Phase 1 delivered 2026-06-19)

Exhibits use a dedicated **painting pipeline** distinct from the 16×16 block
texture array: each artwork is a flat textured quad with its **own
native-resolution image** (group 2, bindings 2/3), so "low-res voxel walls + crisp
art side by side IS the aesthetic." It renders artist-authored `World.exhibits`
(Spec 02 §1.5; Spec 05 `/exhibit`).

> **The built-in Gallery was removed 2026-09-29.** The engine used to generate a
> fixed art maze (`gallery.rs`, `world_type "gallery"`, `/scenario gallery`) with
> 24 embedded paintings. It is now an **optional external world pack** — an
> ordinary `.axeworld` whose paintings + plaques are Wall exhibits with their
> images inside the archive, loaded via normal world import (native "Import
> world…", web "Restore from file"). No third-party art ships in the public repo.
> A save still marked `world_type "gallery"` loads as a plain flat world
> (`save::normalise_world_type`, logged, never a panic).

- **Wall exhibits** draw as opaque quads through the existing `painting_pipeline`
  (`fs_painting`), facing the authored `yaw`. `yaw` maps to an outward normal via
  `exhibit::yaw_to_normal(yaw) = [sin yaw, 0, cos yaw]` (yaw 0 → +Z) — the
  renderer is the source of truth for the yaw convention; the curation logic's
  `yaw_from_face` is its inverse so a wall piece faces the room. The quad hangs
  **flush**: `exhibit::wall_quad_center` pushes it from the anchor cell's centre
  back toward the wall until it sits `WALL_INSET` (0.03) off the face, bottom edge
  on the anchor's floor. (Before 2026-09-29 it floated at the cell centre, half a
  block off the wall — a bug against §5's "flush on a wall".)
- **Standing exhibits** are **Y-axis billboards**: a `BillboardQuad` keeps its
  anchor + size; `reorient_billboards(eye)` rewrites its four corners toward the
  viewer **once per frame** (`queue.write_buffer`, no realloc) using
  `exhibit::billboard_yaw(anchor, eye)` — horizontal only, so the piece stays
  upright when viewed from above and never tilts; a degenerate overhead eye holds
  yaw 0 (no NaN).
- **Transparency = alpha-test, not alpha-blend.** Standing PNG cut-outs draw
  through a sibling `painting_alpha_pipeline` whose `fs_painting_alpha` fragment
  `discard`s texels with `alpha < 0.5` (same mechanism as `fs_plant`/`fs_avatar`),
  in a sub-pass right after the opaque painting pass. No depth-sorting needed.
- **Artist-set size** is honoured exactly: the quad is built `(height, aspect)`
  with `aspect = width/height`, reproducing `width`×`height`.
- **Image load:** native decodes from `worlds/<name>/exhibits/<ref>` on disk and
  uploads directly; web fetches `/exhibits/<ref>` same-origin, decodes (alpha
  preserved), and hands pixels to the main loop via `exhibit_art_slot`. A missing
  image is skipped (that exhibit doesn't draw; the room still renders). The web
  fetch is `bridge_present`-guarded so the dedicated `:8443` page (no `/static`
  JS) degrades cleanly instead of crashing. Tex ids use `EXHIBIT_TEX_BASE`
  (1,000,000).

The genuinely machine-checkable maths (`billboard_yaw`/`yaw_to_normal`,
build-list selection, `yaw_from_face` reconciliation) has unit tests; the visual
truths (billboard facing, cut-out edge, on-screen size) are a playtest
(`docs/test-sheets/2026-06-19-creator-gallery-test-session-1.md`).

## Sky/block light split + night dimming — SHIPPED 2026-07-04 (gap-fill wave P1)

The terrain vertex now carries TWO light channels (`mesh::Vertex.light` = block
light, `.sky_light` = sky light; attribute 5). The greedy meshers (opaque,
transparent/glass, water) write real split values; `fs_main` combines them as
`max(block, sky * sun_dir.w)` — so **nights actually darken sky-lit terrain
while torch-light holds**, fixing "sky light is baked at gen; doesn't dim at
night". `sun_dir.w` (compute_sun brightness, night floor 0.15) already reached
the shader per-frame; no new uniforms. *(Superseded 2026-11-12: the merged value was still
multiplied by the sun-and-ambient shade, which scaled torchlight by the sun; the
one light rule in §4.7 keeps block light out of it.)*

Non-terrain paths (entity models, plant/micro instancing, rails/cables/torch
crosses and the other `non_solid` emitters) still pass a single combined value
in `light` with `sky_light = 0` — their look is UNCHANGED (they don't dim);
splitting them is a follow-up. *(Superseded: split on 2026-07-05, §4.2. Since
2026-11-12 a combined value with `sky_light` 0 would render as torchlight, so
the last such feeders were moved to real channels; the rule is §4.7.)* The micro-model instance attributes moved to
locations 6–9 (buffer 0 grew location 5). Emissive sentinel (light > 1.5)
unaffected.

## Particle framework — SHIPPED 2026-07-05

`particles.rs`: a budgeted CPU-simulated pool (per-frame real dt, clamped) →
ONE persistent GPU instance buffer (`write_buffer` prefix, draw `0..count`) →
camera-facing billboards expanded in `vs_particle` from the NEW
`CameraUniform.cam_right/cam_up` (per-player, so split-screen faces each eye).
Drawn in **Pass 1.6** (after water, before entities): alpha-blended, depth
READ-ONLY — terrain and water occlude particles, particles never occlude.
Strictly client-side visual (no protocol / save / server). Gated by
`GraphicsSettings.particles`: Off = inert (exposed views use 2D rain streaks
or the still label under Reduce motion),
Reduced = 512 pool + halved ambient rates, Full = 2048. Textures 453–456
(soft blob / spark / rain streak / chip — white masks tinted per instance).
Deterministic: every burst is a seed hash, no RNG. A naga parse test guards
`shader.wgsl` + `overlay.wgsl` at `cargo test` time (WGSL errors used to
surface only at first frame).

Live consumers (2026-07-05): block-break chips (tinted by `BlockDef.color`),
explosion debris + smoke + embers (`detonate_keg`), fire-cell smoke/embers
(budgeted, near camera), player water-entry splash (edge detect on the physics
`in_water` flag), **3D rain** (live shelter checks, §6.4),
ambient snowfall in SnowyTundra/Mountains, dispenser muzzle puffs,
sapling-growth green poofs. Follow-up pass (2026-07-05, same day): mob/item **splash** (ECS water-entry
edge map), **footstep dust** (block-coloured, while walking), block-break chips
now **sample the block's own texture** (mini block faces instead of flat tint),
and **lightning bolts + sky flash** (see Spec 05 thunderstorms). Tail pass (2026-07-05, third commit): **bee trails** (golden motes behind
bees near the camera), **campfire embers** (lit campfires sparkle; the smoke
pillar stays its own block system), **local-light tinting** (instances dim by
`effective_light_at` — cave particles no longer glow in the dark; sparks and
embers are exempt as visual light sources), and **wall collision** (particles
die entering solid cells — chips stop at walls, smoke dies at ceilings; the
`kill_y` floor plane remains for weather). The particle backlog is CLEAR.

## Living-world bloom: colour grade and grass sway — AS BUILT 2026-11-08 (slice S2)

`CameraUniform` (Rust `camera.rs`, WGSL `shader.wgsl`) gained two fields at the end:
`bloom_origin: vec4` (xy = world x/z of the grid's min corner, z = cell size 16, w = shader clock in seconds) and
`bloom_grid: array<vec4, 64>` (16 x 16 region levels, row-major in z then x, four per vec4; the 16-byte array stride is the
uniform-space layout, so no padding). The struct is now 1,264 bytes. `bloom_origin.z == 0` switches the whole feature off and
every non-game path (headless, skin preview, viewmodel) fills the neutral constants `BLOOM_ORIGIN_OFF` / `BLOOM_GRID_NEUTRAL`.
`overlay.wgsl` declares only the first two fields of the same buffer and is unaffected.
Filled per player viewport each frame by `bloom::present::fill_uniform` from `BloomField::grid_around(camera x, z)`.

`bloom_grade(colour, world_xz)` samples the grid bilinearly (cell centres, clamped edges; outside the grid it uses the camera
cell) and applies: level 0.45 to 0.75 unchanged; below 0.45 desaturate toward luminance (15% saturation at 0) with a cool cast;
above 0.75 up to +15% saturation with a warm lift. It runs on the lit colour before the fog mix in `fs_main`, `fs_plant`,
`fs_water` and `fs_transparent`; `sky_horizon()` (shared by sky and fog) is graded once by the camera's own cell. Avatars,
paintings and particles are not graded. `vs_plant` leans each plant's tip by `bloom_sway_amplitude(level)` using the clock;
solid terrain uses `vs_main` and never moves. **Sway from day one (The Look, 2026-12-15):** the amplitude is
`SWAY_BASE + (0.035 − SWAY_BASE)·smoothstep(0.3, 0.6, level) + 0.025·smoothstep(0.6, 1.0, level)` with `SWAY_BASE` = 0.012
blocks, so every plant sways a little from day one (0.012 at 0.3 and below), 0.035 at 0.6 and 0.06 at 1.0 as before, and
bloom still reads as more alive. It is no longer gated on the grid: with no grid bound `vs_plant` passes level 0 (the
baseline alone). Reduce motion still stops all sway: `BloomPresent::sway_clock` holds the clock at 0 and the plants stand
at one phase. (Until 2026-12-15 the amplitude was 0 at 0.3 and below and the sway ran only with a grid bound, so a new world
was still.) CPU twins of `grade`,
`sample_level` and `sway_amplitude` live in `bloom/present.rs` with tests. Visual check: `--screenshot out.png --bloom <level>`.

### 0.11.0 · Tools, Fire and Craftsmanship

First-person and avatar hands use the inventory silhouette as their reference. Materials use a 32-pixel grid with stepped edges and depth suited to the object. Tool handles pass through the grip. Long blades and broad digging heads must remain recognisable at rest and during a swing.

A campfire draws each occupied slot in its own fixed quadrant, within 24 blocks of the camera. The eight recipes share held food geometry. The tile changes at 60, 140 and 200 machine steps (12, 28 and 40 seconds of cooking). Fuel running out pauses the appearance. Collection removes only the corresponding model. Drawing reads the simulation or joined block view without advancing it.

Logs are full opaque cubes. The greedy merge key includes their axis so a row
of beams can share a quad while a crossing beam keeps its own grain. The stock
and Workshop faces turn together, a quarter turn about −Z for an X beam or
about +X for a Z beam. The two cut ends face along the axis. Bark V runs from
the positive end to the negative end with one tile per block, including on
top and underneath a horizontal beam. The world normals, winding and corner
lights stay on their original faces. Rubber and tapped rubber share the pale
birch end grain and keep their own bark.

A hand-placed furnace faces its placer on the dominant horizontal axis. A centred overhead placement uses the opposite of the look direction. The front opening alone changes to burning artwork. Wall torches have a metal bracket, socket and backplate attached to their existing support face. Floor torches and lanterns keep their ordinary models.


### 0.11.0 playtest details

The ten stock damage overlays extend the same cracks as the break progresses. Sample the full-resolution crack mask at oblique angles. Both stock torch designs animate the flame on the game clock, retaining the handle, bracket and steady lighting. Reduced motion restores the static image. Custom torch art and animation schedules take precedence. The birch bark keeps its markings on a whiter background. A low visor and inward brows distinguish the marauder from civilians.
